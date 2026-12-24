use crate::error::CoreError;
use crate::ids::{BuiltinSection, ItemId, Scope, SectionId};
use crate::model::{
    ContactPatch, CustomItem, CustomSection, Education, Experience, Job, LayoutPatch,
    LetterStylePatch, Master, Posting, Project, Pulse, SectionPatch, SkillGroup, Snapshot, Status,
    TemplateProvenance, Workspace, MAX_CONTACT_CUSTOM_FIELDS,
};
use crate::order::{apply_move, compact_order, resolve_order, MovePosition};
use crate::resolve::{
    master_item_order, master_section_order, resolve_hidden_items, resolve_item_order,
    resolve_letter, resolve_resume, resolve_section_order,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Which jobs are affected by a master-level item field edit.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImpactReport {
    /// Jobs that inherit this field and will change.
    pub inheriting_jobs: Vec<(String, String)>,
    /// Jobs that override this field and will remain unchanged.
    pub overriding_jobs: Vec<(String, String)>,
}

/// Content item payload for `Action::AddItem`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "section", rename_all = "snake_case")]
pub enum NewItem {
    Experience(Experience),
    Project(Project),
    Education(Education),
    SkillGroup(SkillGroup),
    Custom { section_id: SectionId, item: CustomItem },
}

impl NewItem {
    pub fn section_id(&self) -> SectionId {
        match self {
            NewItem::Experience(_) => SectionId::builtin(BuiltinSection::Experience),
            NewItem::Project(_) => SectionId::builtin(BuiltinSection::Projects),
            NewItem::Education(_) => SectionId::builtin(BuiltinSection::Education),
            NewItem::SkillGroup(_) => SectionId::builtin(BuiltinSection::Skills),
            NewItem::Custom { section_id, .. } => section_id.clone(),
        }
    }

    pub fn id(&self) -> &str {
        match self {
            NewItem::Experience(x) => &x.id,
            NewItem::Project(x) => &x.id,
            NewItem::Education(x) => &x.id,
            NewItem::SkillGroup(x) => &x.id,
            NewItem::Custom { item, .. } => &item.id,
        }
    }
}

/// Pure state transitions shared by the GPUI app and `resume-tailor mcp`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Action {
    CreatePulse {
        name: String,
    },
    RenamePulse {
        old_name: String,
        new_name: String,
    },
    DeletePulse {
        name: String,
    },
    CreateJob {
        pulse: String,
        handle: String,
        posting: Posting,
    },
    DuplicateJob {
        source_pulse: String,
        source_handle: String,
        target_pulse: String,
        target_handle: String,
    },
    AddItem {
        item: NewItem,
        /// When true, adds the item to `master.layout.hidden` so it stays hidden
        /// everywhere until explicitly `show`n on a specific job or pulse.
        hidden_by_default: bool,
    },
    RemoveItem {
        item_id: ItemId,
    },
    AddCustomSection {
        id: SectionId,
        title: String,
    },
    RemoveCustomSection {
        section_id: SectionId,
    },
    SetLayoutStyle {
        scope: Scope,
        patch: LayoutPatch,
    },
    SetLetterStyle {
        scope: Scope,
        patch: LetterStylePatch,
    },
    DeleteJob {
        pulse: String,
        handle: String,
    },
    /// Set a field on an item. On `Scope::Job`, writes an override (or drops it if equal to master).
    /// On `Scope::Master`, mutates master directly.
    SetItemField {
        scope: Scope,
        item_id: ItemId,
        field: String,
        value: String,
    },
    /// Set or reset the resume's `title` and/or `summary` at `Scope::Master` or `Scope::Job`.
    /// For each field: `None` leaves it unchanged, `Some(Some(v))` sets it (dropping a job override
    /// automatically if it equals master), and `Some(None)` resets a job override to inherit from
    /// master (or clears the field on master).
    SetResumeHeader {
        scope: Scope,
        title: Option<Option<String>>,
        summary: Option<Option<String>>,
    },
    /// Set or clear fields on the Master contact header. Contact is shared by every resume and
    /// letter (there are no pulse/job overrides).
    SetContact {
        patch: ContactPatch,
    },
    /// "Use master" — drops a job's override for one field (or all fields of an item if `field` is None).
    ResetItemField {
        pulse: String,
        handle: String,
        item_id: ItemId,
        field: Option<String>,
    },
    /// "Apply to master" — promotes a job's field override to master and clears the redundant job override.
    PromoteOverrideToMaster {
        pulse: String,
        handle: String,
        item_id: ItemId,
        field: String,
    },
    MoveItem {
        scope: Scope,
        item_id: ItemId,
        position: MovePosition<ItemId>,
    },
    SetItemOrder {
        scope: Scope,
        section_id: SectionId,
        item_ids: Vec<ItemId>,
    },
    ResetItemOrder {
        scope: Scope,
        section_id: SectionId,
    },
    MoveSection {
        scope: Scope,
        section_id: SectionId,
        position: MovePosition<SectionId>,
    },
    SetSectionOrder {
        scope: Scope,
        section_ids: Vec<SectionId>,
    },
    ResetSectionOrder {
        scope: Scope,
    },
    ShowItems {
        scope: Scope,
        item_ids: Vec<ItemId>,
    },
    HideItems {
        scope: Scope,
        item_ids: Vec<ItemId>,
    },
    SetSectionSettings {
        scope: Scope,
        section_id: SectionId,
        patch: SectionPatch,
    },
    SetStatus {
        pulse: String,
        handle: String,
        status: Status,
    },
    SetAdditional {
        pulse: String,
        handle: String,
        heading: Option<String>,
        body: Option<String>,
    },
    FinaliseJob {
        pulse: String,
        handle: String,
        label: Option<String>,
        resume_template: TemplateProvenance,
        letter_template: TemplateProvenance,
        now: DateTime<Utc>,
    },
    RestoreSnapshot {
        pulse: String,
        handle: String,
        snapshot_id: Uuid,
    },
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ApplyOutcome {
    pub impact: Option<ImpactReport>,
    pub snapshot_id: Option<Uuid>,
}

/// Find which section owns `item_id` in master.
pub fn find_item_section(master: &Master, item_id: &str) -> Option<SectionId> {
    if master.experience.iter().any(|x| x.id == item_id) {
        return Some(SectionId::builtin(BuiltinSection::Experience));
    }
    if master.projects.iter().any(|x| x.id == item_id) {
        return Some(SectionId::builtin(BuiltinSection::Projects));
    }
    if master.education.iter().any(|x| x.id == item_id) {
        return Some(SectionId::builtin(BuiltinSection::Education));
    }
    if master.skills.iter().any(|x| x.id == item_id) {
        return Some(SectionId::builtin(BuiltinSection::Skills));
    }
    for custom in &master.custom_sections {
        if custom.items.iter().any(|x| x.id == item_id) {
            return Some(custom.id.clone());
        }
    }
    None
}

/// Compute which jobs inherit vs. override `(item_id, field)` before a master edit.
pub fn compute_item_field_impact(ws: &Workspace, item_id: &str, field: &str) -> ImpactReport {
    let mut report = ImpactReport::default();
    for ((pulse, handle), job) in &ws.jobs {
        let is_overridden = job
            .overrides
            .items
            .get(item_id)
            .is_some_and(|m| m.contains_key(field));
        if is_overridden {
            report.overriding_jobs.push((pulse.clone(), handle.clone()));
        } else {
            report.inheriting_jobs.push((pulse.clone(), handle.clone()));
        }
    }
    report
}

fn get_master_field(master: &Master, item_id: &str, field: &str) -> Result<String, CoreError> {
    let sec = find_item_section(master, item_id)
        .ok_or_else(|| CoreError::ItemNotFound(item_id.to_string()))?;
    let fields = crate::resolve::master_item_fields(master, &sec, item_id)
        .ok_or_else(|| CoreError::ItemNotFound(item_id.to_string()))?;
    fields
        .get(field)
        .cloned()
        .ok_or_else(|| CoreError::UnknownField {
            item_id: item_id.to_string(),
            field: field.to_string(),
        })
}

fn set_master_field_inner(
    master: &mut Master,
    item_id: &str,
    field: &str,
    value: String,
) -> Result<(), CoreError> {
    if let Some(e) = master.experience.iter_mut().find(|x| x.id == item_id) {
        match field {
            "role" => e.role = value,
            "company" => e.company = value,
            "location" => e.location = value,
            "start_date" => e.start_date = value,
            "end_date" => e.end_date = value,
            "current" => e.current = value == "true",
            "bullets" => e.bullets = value,
            _ => return Err(CoreError::UnknownField { item_id: item_id.into(), field: field.into() }),
        }
        master.revision += 1;
        return Ok(());
    }
    if let Some(p) = master.projects.iter_mut().find(|x| x.id == item_id) {
        match field {
            "name" => p.name = value,
            "link" => p.link = value,
            "tech" => p.tech = value,
            "start_date" => p.start_date = value,
            "end_date" => p.end_date = value,
            "bullets" => p.bullets = value,
            _ => return Err(CoreError::UnknownField { item_id: item_id.into(), field: field.into() }),
        }
        master.revision += 1;
        return Ok(());
    }
    if let Some(e) = master.education.iter_mut().find(|x| x.id == item_id) {
        match field {
            "school" => e.school = value,
            "degree" => e.degree = value,
            "field" => e.field = value,
            "start_date" => e.start_date = value,
            "end_date" => e.end_date = value,
            "pursuing" => e.pursuing = value == "true",
            "gpa" => e.gpa = value,
            "details" => e.details = value,
            _ => return Err(CoreError::UnknownField { item_id: item_id.into(), field: field.into() }),
        }
        master.revision += 1;
        return Ok(());
    }
    if let Some(s) = master.skills.iter_mut().find(|x| x.id == item_id) {
        match field {
            "category" => s.category = value,
            "items" => s.items = value,
            _ => return Err(CoreError::UnknownField { item_id: item_id.into(), field: field.into() }),
        }
        master.revision += 1;
        return Ok(());
    }
    for custom in &mut master.custom_sections {
        if let Some(c) = custom.items.iter_mut().find(|x| x.id == item_id) {
            match field {
                "heading" => c.heading = value,
                "sub" => c.sub = value,
                "dates" => c.dates = value,
                "body" => c.body = value,
                _ => return Err(CoreError::UnknownField { item_id: item_id.into(), field: field.into() }),
            }
            master.revision += 1;
            return Ok(());
        }
    }
    Err(CoreError::ItemNotFound(item_id.to_string()))
}

fn prune_item_from_patch(patch: &mut LayoutPatch, item_id: &str) {
    patch.item_order.retain(|_, list| {
        list.retain(|id| id != item_id);
        !list.is_empty()
    });
    patch.hide.retain(|_, set| {
        set.remove(item_id);
        !set.is_empty()
    });
    patch.show.retain(|_, set| {
        set.remove(item_id);
        !set.is_empty()
    });
}

fn write_item_order_for_scope(
    ws: &mut Workspace,
    scope: &Scope,
    section_id: &SectionId,
    target: &[ItemId],
) -> Result<(), CoreError> {
    match scope {
        Scope::Master => {
            let raw_array_order: Vec<ItemId> = match section_id.as_builtin() {
                Some(BuiltinSection::Education) => ws.master.education.iter().map(|e| e.id.clone()).collect(),
                Some(BuiltinSection::Experience) => ws.master.experience.iter().map(|e| e.id.clone()).collect(),
                Some(BuiltinSection::Projects) => ws.master.projects.iter().map(|p| p.id.clone()).collect(),
                Some(BuiltinSection::Skills) => ws.master.skills.iter().map(|s| s.id.clone()).collect(),
                Some(BuiltinSection::Summary) => Vec::new(),
                None => ws
                    .master
                    .custom_sections
                    .iter()
                    .find(|c| &c.id == section_id)
                    .map(|c| c.items.iter().map(|i| i.id.clone()).collect())
                    .ok_or_else(|| CoreError::SectionNotFound(section_id.to_string()))?,
            };
            match compact_order(&raw_array_order, target) {
                Some(prefix) => {
                    ws.master.layout.item_order.insert(section_id.clone(), prefix);
                }
                None => {
                    ws.master.layout.item_order.remove(section_id);
                }
            }
            ws.master.revision += 1;
            Ok(())
        }
        Scope::Pulse { pulse } => {
            let inherited = master_item_order(&ws.master, section_id);
            let p = ws
                .pulses
                .get_mut(pulse)
                .ok_or_else(|| CoreError::PulseNotFound(pulse.clone()))?;
            match compact_order(&inherited, target) {
                Some(prefix) => {
                    p.layout.item_order.insert(section_id.clone(), prefix);
                }
                None => {
                    p.layout.item_order.remove(section_id);
                }
            }
            p.revision += 1;
            Ok(())
        }
        Scope::Job { pulse, handle } => {
            let inherited = resolve_item_order(&ws.master, ws.pulses.get(pulse), None, section_id);
            let j = ws
                .jobs
                .get_mut(&(pulse.clone(), handle.clone()))
                .ok_or_else(|| CoreError::JobNotFound {
                    pulse: pulse.clone(),
                    handle: handle.clone(),
                })?;
            match compact_order(&inherited, target) {
                Some(prefix) => {
                    j.layout.item_order.insert(section_id.clone(), prefix);
                }
                None => {
                    j.layout.item_order.remove(section_id);
                }
            }
            j.touch();
            Ok(())
        }
    }
}

fn write_section_order_for_scope(
    ws: &mut Workspace,
    scope: &Scope,
    target: &[SectionId],
) -> Result<(), CoreError> {
    match scope {
        Scope::Master => {
            ws.master.layout.section_order = target.to_vec();
            ws.master.revision += 1;
            Ok(())
        }
        Scope::Pulse { pulse } => {
            let inherited = master_section_order(&ws.master);
            let p = ws
                .pulses
                .get_mut(pulse)
                .ok_or_else(|| CoreError::PulseNotFound(pulse.clone()))?;
            p.layout.section_order = compact_order(&inherited, target);
            p.revision += 1;
            Ok(())
        }
        Scope::Job { pulse, handle } => {
            let inherited = resolve_section_order(&ws.master, ws.pulses.get(pulse), None);
            let j = ws
                .jobs
                .get_mut(&(pulse.clone(), handle.clone()))
                .ok_or_else(|| CoreError::JobNotFound {
                    pulse: pulse.clone(),
                    handle: handle.clone(),
                })?;
            j.layout.section_order = compact_order(&inherited, target);
            j.touch();
            Ok(())
        }
    }
}

/// Apply one pure action to the workspace state.
pub fn apply(ws: &mut Workspace, action: Action) -> Result<ApplyOutcome, CoreError> {
    match action {
        Action::CreatePulse { name } => {
            if ws.pulses.contains_key(&name) {
                return Err(CoreError::PulseAlreadyExists(name));
            }
            ws.pulses.insert(name.clone(), Pulse::new(name));
            Ok(ApplyOutcome::default())
        }

        Action::RenamePulse { old_name, new_name } => {
            let trimmed = new_name.trim().to_string();
            if trimmed.is_empty() || old_name == trimmed {
                return Ok(ApplyOutcome::default());
            }
            if !ws.pulses.contains_key(&old_name) {
                return Err(CoreError::PulseNotFound(old_name));
            }
            if ws.pulses.contains_key(&trimmed) {
                return Err(CoreError::PulseAlreadyExists(trimmed));
            }
            if let Some(mut pulse) = ws.pulses.remove(&old_name) {
                pulse.name = trimmed.clone();
                ws.pulses.insert(trimmed.clone(), pulse);
            }
            let moving_keys: Vec<(String, String)> = ws
                .jobs
                .keys()
                .filter(|(p, _)| p == &old_name)
                .cloned()
                .collect();
            for (p, h) in moving_keys {
                if let Some(job) = ws.jobs.remove(&(p, h.clone())) {
                    ws.jobs.insert((trimmed.clone(), h), job);
                }
            }
            Ok(ApplyOutcome::default())
        }

        Action::DeletePulse { name } => {
            if ws.pulses.remove(&name).is_none() {
                return Err(CoreError::PulseNotFound(name));
            }
            ws.jobs.retain(|(p, _), _| p != &name);
            Ok(ApplyOutcome::default())
        }

        Action::CreateJob {
            pulse,
            handle,
            posting,
        } => {
            if !ws.pulses.contains_key(&pulse) {
                return Err(CoreError::PulseNotFound(pulse));
            }
            let key = (pulse.clone(), handle.clone());
            if ws.jobs.contains_key(&key) {
                return Err(CoreError::JobAlreadyExists { pulse, handle });
            }
            // Fresh job has empty layout patch and empty overrides: inherits everything live.
            ws.jobs.insert(key, Job::new(handle, posting));
            Ok(ApplyOutcome::default())
        }

        Action::DuplicateJob {
            source_pulse,
            source_handle,
            target_pulse,
            target_handle,
        } => {
            if !ws.pulses.contains_key(&target_pulse) {
                return Err(CoreError::PulseNotFound(target_pulse));
            }
            let target_key = (target_pulse.clone(), target_handle.clone());
            if ws.jobs.contains_key(&target_key) {
                return Err(CoreError::JobAlreadyExists {
                    pulse: target_pulse,
                    handle: target_handle,
                });
            }
            let source = ws
                .jobs
                .get(&(source_pulse.clone(), source_handle.clone()))
                .ok_or(CoreError::JobNotFound {
                    pulse: source_pulse,
                    handle: source_handle,
                })?
                .clone();

            let now = Utc::now();
            let mut copy = source;
            copy.id = Uuid::new_v4();
            copy.handle = target_handle;
            copy.revision = 1;
            copy.status = Status::Draft;
            copy.snapshots.clear();
            copy.created_at = Some(now);
            copy.updated_at = Some(now);
            ws.jobs.insert(target_key, copy);
            Ok(ApplyOutcome::default())
        }

        Action::AddItem {
            item,
            hidden_by_default,
        } => {
            let sec = item.section_id();
            let id = item.id().to_string();
            match item {
                NewItem::Experience(x) => ws.master.experience.push(x),
                NewItem::Project(x) => ws.master.projects.push(x),
                NewItem::Education(x) => ws.master.education.push(x),
                NewItem::SkillGroup(x) => ws.master.skills.push(x),
                NewItem::Custom { section_id, item } => {
                    let cs = ws
                        .master
                        .custom_sections
                        .iter_mut()
                        .find(|c| c.id == section_id)
                        .ok_or_else(|| CoreError::SectionNotFound(section_id.to_string()))?;
                    cs.items.push(item);
                }
            }
            if hidden_by_default {
                ws.master.layout.hidden.entry(sec).or_default().insert(id);
            }
            ws.master.revision += 1;
            Ok(ApplyOutcome::default())
        }

        Action::RemoveItem { item_id } => {
            let _sec = find_item_section(&ws.master, &item_id)
                .ok_or_else(|| CoreError::ItemNotFound(item_id.clone()))?;
            ws.master.experience.retain(|x| x.id != item_id);
            ws.master.projects.retain(|x| x.id != item_id);
            ws.master.education.retain(|x| x.id != item_id);
            ws.master.skills.retain(|x| x.id != item_id);
            for cs in &mut ws.master.custom_sections {
                cs.items.retain(|x| x.id != item_id);
            }
            ws.master.layout.item_order.retain(|_, list| {
                list.retain(|id| id != &item_id);
                !list.is_empty()
            });
            ws.master.layout.hidden.retain(|_, set| {
                set.remove(&item_id);
                !set.is_empty()
            });
            ws.master.revision += 1;

            // Prune from every pulse and job in the same transaction.
            for pulse in ws.pulses.values_mut() {
                prune_item_from_patch(&mut pulse.layout, &item_id);
            }
            for job in ws.jobs.values_mut() {
                prune_item_from_patch(&mut job.layout, &item_id);
                job.overrides.items.remove(&item_id);
            }
            Ok(ApplyOutcome::default())
        }

        Action::AddCustomSection { id, title } => {
            if !ws.master.custom_sections.iter().any(|c| c.id == id) {
                ws.master.custom_sections.push(CustomSection {
                    id: id.clone(),
                    title,
                    items: Vec::new(),
                });
                if !ws.master.layout.section_order.contains(&id) {
                    ws.master.layout.section_order.push(id);
                }
                ws.master.revision += 1;
            }
            Ok(ApplyOutcome::default())
        }

        Action::RemoveCustomSection { section_id } => {
            let removed_ids: Vec<ItemId> = ws
                .master
                .custom_sections
                .iter()
                .find(|c| c.id == section_id)
                .map(|c| c.items.iter().map(|i| i.id.clone()).collect())
                .unwrap_or_default();
            ws.master.custom_sections.retain(|c| c.id != section_id);
            ws.master.layout.section_order.retain(|s| s != &section_id);
            ws.master.layout.section_settings.remove(&section_id);
            ws.master.layout.item_order.remove(&section_id);
            ws.master.layout.hidden.remove(&section_id);
            ws.master.revision += 1;

            for pulse in ws.pulses.values_mut() {
                if let Some(ord) = &mut pulse.layout.section_order {
                    ord.retain(|s| s != &section_id);
                }
                pulse.layout.section_settings.remove(&section_id);
                pulse.layout.item_order.remove(&section_id);
                pulse.layout.hide.remove(&section_id);
                pulse.layout.show.remove(&section_id);
            }
            for job in ws.jobs.values_mut() {
                if let Some(ord) = &mut job.layout.section_order {
                    ord.retain(|s| s != &section_id);
                }
                job.layout.section_settings.remove(&section_id);
                job.layout.item_order.remove(&section_id);
                job.layout.hide.remove(&section_id);
                job.layout.show.remove(&section_id);
                for id in &removed_ids {
                    job.overrides.items.remove(id);
                }
            }
            Ok(ApplyOutcome::default())
        }

        Action::SetLayoutStyle { scope, patch } => {
            match scope {
                Scope::Master => {
                    if let Some(t) = patch.template {
                        ws.master.layout.template = t;
                    }
                    if let Some(a) = patch.accent {
                        ws.master.layout.accent = a;
                    }
                    if let Some(f) = patch.font {
                        ws.master.layout.font = f;
                    }
                    if let Some(c) = patch.columns {
                        ws.master.layout.columns = c;
                    }
                    if let Some(d) = patch.density {
                        ws.master.layout.density = d;
                    }
                    if let Some(p) = patch.paper {
                        ws.master.layout.paper = p;
                    }
                    ws.master.revision += 1;
                }
                Scope::Pulse { pulse } => {
                    let p = ws
                        .pulses
                        .get_mut(&pulse)
                        .ok_or(CoreError::PulseNotFound(pulse))?;
                    merge_style_patch(&mut p.layout, patch);
                    p.revision += 1;
                }
                Scope::Job { pulse, handle } => {
                    let j = ws
                        .jobs
                        .get_mut(&(pulse.clone(), handle.clone()))
                        .ok_or(CoreError::JobNotFound { pulse, handle })?;
                    merge_style_patch(&mut j.layout, patch);
                    j.touch();
                }
            }
            Ok(ApplyOutcome::default())
        }

        Action::SetLetterStyle { scope, patch } => {
            match scope {
                Scope::Master => {
                    if let Some(t) = patch.template {
                        ws.master.letter_defaults.template = t;
                    }
                    if let Some(a) = patch.accent {
                        ws.master.letter_defaults.accent = a;
                    }
                    if let Some(f) = patch.font {
                        ws.master.letter_defaults.font = f;
                    }
                    if let Some(d) = patch.density {
                        ws.master.letter_defaults.density = d;
                    }
                    if let Some(p) = patch.paper {
                        ws.master.letter_defaults.paper = p;
                    }
                    ws.master.revision += 1;
                }
                Scope::Pulse { pulse } => {
                    let p = ws
                        .pulses
                        .get_mut(&pulse)
                        .ok_or(CoreError::PulseNotFound(pulse))?;
                    merge_letter_style_patch(&mut p.letter_style, patch);
                    p.revision += 1;
                }
                Scope::Job { pulse, handle } => {
                    let j = ws
                        .jobs
                        .get_mut(&(pulse.clone(), handle.clone()))
                        .ok_or(CoreError::JobNotFound { pulse, handle })?;
                    merge_letter_style_patch(&mut j.letter.style, patch);
                    j.touch();
                }
            }
            Ok(ApplyOutcome::default())
        }

        Action::DeleteJob { pulse, handle } => {
            ws.jobs
                .remove(&(pulse.clone(), handle.clone()))
                .ok_or(CoreError::JobNotFound { pulse, handle })?;
            Ok(ApplyOutcome::default())
        }

        Action::SetItemField {
            scope,
            item_id,
            field,
            value,
        } => match scope {
            Scope::Master => {
                let impact = compute_item_field_impact(ws, &item_id, &field);
                set_master_field_inner(&mut ws.master, &item_id, &field, value)?;
                Ok(ApplyOutcome {
                    impact: Some(impact),
                    snapshot_id: None,
                })
            }
            Scope::Pulse { .. } => Err(CoreError::UnknownField { item_id, field }),
            Scope::Job { pulse, handle } => {
                let master_val = get_master_field(&ws.master, &item_id, &field)?;
                let job = ws
                    .jobs
                    .get_mut(&(pulse.clone(), handle.clone()))
                    .ok_or(CoreError::JobNotFound { pulse, handle })?;

                if value == master_val {
                    // Setting back to master drops the override automatically.
                    if let Some(fields) = job.overrides.items.get_mut(&item_id) {
                        fields.remove(&field);
                        if fields.is_empty() {
                            job.overrides.items.remove(&item_id);
                        }
                    }
                } else {
                    job.overrides
                        .items
                        .entry(item_id)
                        .or_default()
                        .insert(field, value);
                }
                job.touch();
                Ok(ApplyOutcome::default())
            }
        },

        Action::SetResumeHeader {
            scope,
            title,
            summary,
        } => match scope {
            Scope::Master => {
                if let Some(t) = title {
                    ws.master.default_title = t.unwrap_or_default();
                }
                if let Some(s) = summary {
                    ws.master.default_summary = s.unwrap_or_default();
                }
                ws.master.revision += 1;
                Ok(ApplyOutcome::default())
            }
            Scope::Pulse { .. } => Err(CoreError::InvalidAction(
                "resume title and summary can only be set at master or job scope".into(),
            )),
            Scope::Job { pulse, handle } => {
                let master_title = ws.master.default_title.clone();
                let master_summary = ws.master.default_summary.clone();
                let job = ws
                    .jobs
                    .get_mut(&(pulse.clone(), handle.clone()))
                    .ok_or(CoreError::JobNotFound { pulse, handle })?;
                if let Some(t) = title {
                    job.tailoring.title = match t {
                        Some(v) if v != master_title => Some(v),
                        _ => None,
                    };
                }
                if let Some(s) = summary {
                    job.tailoring.summary = match s {
                        Some(v) if v != master_summary => Some(v),
                        _ => None,
                    };
                }
                job.touch();
                Ok(ApplyOutcome::default())
            }
        },

        Action::SetContact { patch } => {
            if patch == ContactPatch::default() {
                return Ok(ApplyOutcome::default());
            }
            if let Some(fields) = &patch.custom_fields {
                if fields.len() > MAX_CONTACT_CUSTOM_FIELDS {
                    return Err(CoreError::InvalidAction(format!(
                        "contact supports at most {MAX_CONTACT_CUSTOM_FIELDS} custom fields (got {})",
                        fields.len()
                    )));
                }
            }
            let contact = &mut ws.master.contact;
            if let Some(v) = patch.full_name {
                contact.full_name = v;
            }
            if let Some(v) = patch.email {
                contact.email = v;
            }
            if let Some(v) = patch.phone {
                contact.phone = v;
            }
            if let Some(v) = patch.location {
                contact.location = v;
            }
            if let Some(v) = patch.website {
                contact.website = v;
            }
            if let Some(v) = patch.linkedin {
                contact.linkedin = v;
            }
            if let Some(fields) = patch.custom_fields {
                contact.custom_fields = fields;
            }
            ws.master.revision += 1;
            Ok(ApplyOutcome::default())
        }

        Action::ResetItemField {
            pulse,
            handle,
            item_id,
            field,
        } => {
            let job = ws
                .jobs
                .get_mut(&(pulse.clone(), handle.clone()))
                .ok_or(CoreError::JobNotFound { pulse, handle })?;
            match field {
                Some(f) => {
                    if let Some(fields) = job.overrides.items.get_mut(&item_id) {
                        fields.remove(&f);
                        if fields.is_empty() {
                            job.overrides.items.remove(&item_id);
                        }
                    }
                }
                None => {
                    job.overrides.items.remove(&item_id);
                }
            }
            job.touch();
            Ok(ApplyOutcome::default())
        }

        Action::PromoteOverrideToMaster {
            pulse,
            handle,
            item_id,
            field,
        } => {
            let override_val = ws
                .jobs
                .get(&(pulse.clone(), handle.clone()))
                .ok_or_else(|| CoreError::JobNotFound {
                    pulse: pulse.clone(),
                    handle: handle.clone(),
                })?
                .overrides
                .items
                .get(&item_id)
                .and_then(|m| m.get(&field))
                .cloned();

            let Some(val) = override_val else {
                return Ok(ApplyOutcome::default());
            };

            let impact = compute_item_field_impact(ws, &item_id, &field);
            set_master_field_inner(&mut ws.master, &item_id, &field, val)?;

            // Drop the now-redundant override on the source job (and any other job whose override matches the new master value).
            let new_master = get_master_field(&ws.master, &item_id, &field)?;
            for job in ws.jobs.values_mut() {
                if let Some(fields) = job.overrides.items.get_mut(&item_id) {
                    if fields.get(&field).is_some_and(|v| v == &new_master) {
                        fields.remove(&field);
                        if fields.is_empty() {
                            job.overrides.items.remove(&item_id);
                        }
                        job.touch();
                    }
                }
            }
            Ok(ApplyOutcome {
                impact: Some(impact),
                snapshot_id: None,
            })
        }

        Action::MoveItem {
            scope,
            item_id,
            position,
        } => {
            let sec = find_item_section(&ws.master, &item_id)
                .ok_or_else(|| CoreError::ItemNotFound(item_id.clone()))?;
            let current = match &scope {
                Scope::Master => master_item_order(&ws.master, &sec),
                Scope::Pulse { pulse } => {
                    let p = ws
                        .pulses
                        .get(pulse)
                        .ok_or_else(|| CoreError::PulseNotFound(pulse.clone()))?;
                    resolve_item_order(&ws.master, Some(p), None, &sec)
                }
                Scope::Job { pulse, handle } => {
                    let p = ws.pulses.get(pulse);
                    let j = ws
                        .jobs
                        .get(&(pulse.clone(), handle.clone()))
                        .ok_or_else(|| CoreError::JobNotFound {
                            pulse: pulse.clone(),
                            handle: handle.clone(),
                        })?;
                    resolve_item_order(&ws.master, p, Some(j), &sec)
                }
            };
            let next = apply_move(&current, &item_id, &position)?;
            write_item_order_for_scope(ws, &scope, &sec, &next)?;
            Ok(ApplyOutcome::default())
        }

        Action::SetItemOrder {
            scope,
            section_id,
            item_ids,
        } => {
            let inherited = match &scope {
                Scope::Master => master_item_order(&ws.master, &section_id),
                Scope::Pulse { pulse } => {
                    if !ws.pulses.contains_key(pulse) {
                        return Err(CoreError::PulseNotFound(pulse.clone()));
                    }
                    master_item_order(&ws.master, &section_id)
                }
                Scope::Job { pulse, handle } => {
                    if !ws.jobs.contains_key(&(pulse.clone(), handle.clone())) {
                        return Err(CoreError::JobNotFound {
                            pulse: pulse.clone(),
                            handle: handle.clone(),
                        });
                    }
                    resolve_item_order(&ws.master, ws.pulses.get(pulse), None, &section_id)
                }
            };
            let target = resolve_order(&inherited, Some(&item_ids));
            write_item_order_for_scope(ws, &scope, &section_id, &target)?;
            Ok(ApplyOutcome::default())
        }

        Action::ResetItemOrder { scope, section_id } => {
            match scope {
                Scope::Master => {
                    ws.master.layout.item_order.remove(&section_id);
                    ws.master.revision += 1;
                }
                Scope::Pulse { pulse } => {
                    let p = ws
                        .pulses
                        .get_mut(&pulse)
                        .ok_or(CoreError::PulseNotFound(pulse))?;
                    p.layout.item_order.remove(&section_id);
                    p.revision += 1;
                }
                Scope::Job { pulse, handle } => {
                    let j = ws
                        .jobs
                        .get_mut(&(pulse.clone(), handle.clone()))
                        .ok_or(CoreError::JobNotFound { pulse, handle })?;
                    j.layout.item_order.remove(&section_id);
                    j.touch();
                }
            }
            Ok(ApplyOutcome::default())
        }

        Action::MoveSection {
            scope,
            section_id,
            position,
        } => {
            let current = match &scope {
                Scope::Master => master_section_order(&ws.master),
                Scope::Pulse { pulse } => {
                    let p = ws
                        .pulses
                        .get(pulse)
                        .ok_or_else(|| CoreError::PulseNotFound(pulse.clone()))?;
                    resolve_section_order(&ws.master, Some(p), None)
                }
                Scope::Job { pulse, handle } => {
                    let p = ws.pulses.get(pulse);
                    let j = ws
                        .jobs
                        .get(&(pulse.clone(), handle.clone()))
                        .ok_or_else(|| CoreError::JobNotFound {
                            pulse: pulse.clone(),
                            handle: handle.clone(),
                        })?;
                    resolve_section_order(&ws.master, p, Some(j))
                }
            };
            let next = apply_move(&current, &section_id, &position)?;
            write_section_order_for_scope(ws, &scope, &next)?;
            Ok(ApplyOutcome::default())
        }

        Action::SetSectionOrder { scope, section_ids } => {
            let inherited = match &scope {
                Scope::Master => master_section_order(&ws.master),
                Scope::Pulse { pulse } => {
                    if !ws.pulses.contains_key(pulse) {
                        return Err(CoreError::PulseNotFound(pulse.clone()));
                    }
                    master_section_order(&ws.master)
                }
                Scope::Job { pulse, handle } => {
                    if !ws.jobs.contains_key(&(pulse.clone(), handle.clone())) {
                        return Err(CoreError::JobNotFound {
                            pulse: pulse.clone(),
                            handle: handle.clone(),
                        });
                    }
                    resolve_section_order(&ws.master, ws.pulses.get(pulse), None)
                }
            };
            let target = resolve_order(&inherited, Some(&section_ids));
            write_section_order_for_scope(ws, &scope, &target)?;
            Ok(ApplyOutcome::default())
        }

        Action::ResetSectionOrder { scope } => {
            match scope {
                Scope::Master => {
                    ws.master.layout.section_order = BuiltinSection::ALL
                        .into_iter()
                        .map(SectionId::from)
                        .collect();
                    ws.master.revision += 1;
                }
                Scope::Pulse { pulse } => {
                    let p = ws
                        .pulses
                        .get_mut(&pulse)
                        .ok_or(CoreError::PulseNotFound(pulse))?;
                    p.layout.section_order = None;
                    p.revision += 1;
                }
                Scope::Job { pulse, handle } => {
                    let j = ws
                        .jobs
                        .get_mut(&(pulse.clone(), handle.clone()))
                        .ok_or(CoreError::JobNotFound { pulse, handle })?;
                    j.layout.section_order = None;
                    j.touch();
                }
            }
            Ok(ApplyOutcome::default())
        }

        Action::ShowItems { scope, item_ids } => {
            for item_id in item_ids {
                let sec = find_item_section(&ws.master, &item_id)
                    .ok_or_else(|| CoreError::ItemNotFound(item_id.clone()))?;
                match &scope {
                    Scope::Master => {
                        if let Some(set) = ws.master.layout.hidden.get_mut(&sec) {
                            set.remove(&item_id);
                            if set.is_empty() {
                                ws.master.layout.hidden.remove(&sec);
                            }
                        }
                        ws.master.revision += 1;
                    }
                    Scope::Pulse { pulse } => {
                        let inherited_hidden = ws
                            .master
                            .layout
                            .hidden
                            .get(&sec)
                            .is_some_and(|s| s.contains(&item_id));
                        let p = ws
                            .pulses
                            .get_mut(pulse)
                            .ok_or_else(|| CoreError::PulseNotFound(pulse.clone()))?;
                        if let Some(h) = p.layout.hide.get_mut(&sec) {
                            h.remove(&item_id);
                            if h.is_empty() {
                                p.layout.hide.remove(&sec);
                            }
                        }
                        if inherited_hidden {
                            p.layout.show.entry(sec).or_default().insert(item_id);
                        }
                        p.revision += 1;
                    }
                    Scope::Job { pulse, handle } => {
                        let inherited_hidden =
                            resolve_hidden_items(&ws.master, ws.pulses.get(pulse), None, &sec)
                                .contains(&item_id);
                        let j = ws
                            .jobs
                            .get_mut(&(pulse.clone(), handle.clone()))
                            .ok_or_else(|| CoreError::JobNotFound {
                                pulse: pulse.clone(),
                                handle: handle.clone(),
                            })?;
                        if let Some(h) = j.layout.hide.get_mut(&sec) {
                            h.remove(&item_id);
                            if h.is_empty() {
                                j.layout.hide.remove(&sec);
                            }
                        }
                        if inherited_hidden {
                            j.layout.show.entry(sec).or_default().insert(item_id);
                        }
                        j.touch();
                    }
                }
            }
            Ok(ApplyOutcome::default())
        }

        Action::HideItems { scope, item_ids } => {
            for item_id in item_ids {
                let sec = find_item_section(&ws.master, &item_id)
                    .ok_or_else(|| CoreError::ItemNotFound(item_id.clone()))?;
                match &scope {
                    Scope::Master => {
                        ws.master.layout.hidden.entry(sec).or_default().insert(item_id);
                        ws.master.revision += 1;
                    }
                    Scope::Pulse { pulse } => {
                        let inherited_hidden = ws
                            .master
                            .layout
                            .hidden
                            .get(&sec)
                            .is_some_and(|s| s.contains(&item_id));
                        let p = ws
                            .pulses
                            .get_mut(pulse)
                            .ok_or_else(|| CoreError::PulseNotFound(pulse.clone()))?;
                        if let Some(s) = p.layout.show.get_mut(&sec) {
                            s.remove(&item_id);
                            if s.is_empty() {
                                p.layout.show.remove(&sec);
                            }
                        }
                        if !inherited_hidden {
                            p.layout.hide.entry(sec).or_default().insert(item_id);
                        }
                        p.revision += 1;
                    }
                    Scope::Job { pulse, handle } => {
                        let inherited_hidden =
                            resolve_hidden_items(&ws.master, ws.pulses.get(pulse), None, &sec)
                                .contains(&item_id);
                        let j = ws
                            .jobs
                            .get_mut(&(pulse.clone(), handle.clone()))
                            .ok_or_else(|| CoreError::JobNotFound {
                                pulse: pulse.clone(),
                                handle: handle.clone(),
                            })?;
                        if let Some(s) = j.layout.show.get_mut(&sec) {
                            s.remove(&item_id);
                            if s.is_empty() {
                                j.layout.show.remove(&sec);
                            }
                        }
                        if !inherited_hidden {
                            j.layout.hide.entry(sec).or_default().insert(item_id);
                        }
                        j.touch();
                    }
                }
            }
            Ok(ApplyOutcome::default())
        }

        Action::SetSectionSettings {
            scope,
            section_id,
            patch,
        } => {
            match scope {
                Scope::Master => {
                    let entry = ws.master.layout.section_settings.entry(section_id).or_default();
                    if let Some(t) = patch.title {
                        entry.title = t;
                    }
                    if let Some(v) = patch.visible {
                        entry.visible = v;
                    }
                    if let Some(d) = patch.direction {
                        entry.direction = d;
                    }
                    ws.master.revision += 1;
                }
                Scope::Pulse { pulse } => {
                    let p = ws
                        .pulses
                        .get_mut(&pulse)
                        .ok_or(CoreError::PulseNotFound(pulse))?;
                    merge_section_patch(&mut p.layout, section_id, patch);
                    p.revision += 1;
                }
                Scope::Job { pulse, handle } => {
                    let j = ws
                        .jobs
                        .get_mut(&(pulse.clone(), handle.clone()))
                        .ok_or(CoreError::JobNotFound { pulse, handle })?;
                    merge_section_patch(&mut j.layout, section_id, patch);
                    j.touch();
                }
            }
            Ok(ApplyOutcome::default())
        }

        Action::SetStatus {
            pulse,
            handle,
            status,
        } => {
            let j = ws
                .jobs
                .get_mut(&(pulse.clone(), handle.clone()))
                .ok_or(CoreError::JobNotFound { pulse, handle })?;
            j.status = status;
            j.touch();
            Ok(ApplyOutcome::default())
        }

        Action::FinaliseJob {
            pulse,
            handle,
            label,
            resume_template,
            letter_template,
            now,
        } => {
            let pulse_ref = ws.pulses.get(&pulse);
            let job_ref = ws
                .jobs
                .get(&(pulse.clone(), handle.clone()))
                .ok_or_else(|| CoreError::JobNotFound {
                    pulse: pulse.clone(),
                    handle: handle.clone(),
                })?;

            let resume = resolve_resume(&ws.master, pulse_ref, Some(job_ref));
            let letter = resolve_letter(&ws.master, pulse_ref, job_ref, now);
            let snap_id = Uuid::new_v4();
            let snapshot = Snapshot {
                id: snap_id,
                created_at: now,
                label,
                resume,
                letter,
                resume_template,
                letter_template,
            };

            let job_mut = ws.jobs.get_mut(&(pulse, handle)).unwrap();
            job_mut.snapshots.push(snapshot);
            job_mut.touch();
            Ok(ApplyOutcome {
                impact: None,
                snapshot_id: Some(snap_id),
            })
        }

        Action::RestoreSnapshot {
            pulse,
            handle,
            snapshot_id,
        } => {
            let job = ws
                .jobs
                .get(&(pulse.clone(), handle.clone()))
                .ok_or_else(|| CoreError::JobNotFound {
                    pulse: pulse.clone(),
                    handle: handle.clone(),
                })?;
            let snap = job
                .snapshots
                .iter()
                .find(|s| s.id == snapshot_id)
                .ok_or_else(|| CoreError::SnapshotNotFound(snapshot_id.to_string()))?
                .clone();

            // Restore tailoring + letter body + item overrides that differ from current master.
            let master = &ws.master;
            let job_mut = ws.jobs.get_mut(&(pulse, handle)).unwrap();
            job_mut.tailoring.title = if snap.resume.title.value == master.default_title {
                None
            } else {
                Some(snap.resume.title.value.clone())
            };
            job_mut.tailoring.summary = if snap.resume.summary.value == master.default_summary {
                None
            } else {
                Some(snap.resume.summary.value.clone())
            };
            job_mut.letter.body = snap.letter.body.clone();

            job_mut.overrides.items.clear();
            for sec in &snap.resume.sections {
                for item in &sec.items {
                    if let Some(base_fields) =
                        crate::resolve::master_item_fields(master, &sec.id, &item.id)
                    {
                        for (k, ann) in &item.fields {
                            if base_fields.get(k).is_some_and(|b| b != &ann.value) {
                                job_mut
                                    .overrides
                                    .items
                                    .entry(item.id.clone())
                                    .or_default()
                                    .insert(k.clone(), ann.value.clone());
                            }
                        }
                    }
                }
            }
            job_mut.touch();
            Ok(ApplyOutcome::default())
        }

        Action::SetAdditional {
            pulse,
            handle,
            heading,
            body,
        } => {
            let job = ws
                .jobs
                .get_mut(&(pulse.clone(), handle.clone()))
                .ok_or(CoreError::JobNotFound { pulse, handle })?;
            if let Some(h) = heading {
                job.additional.heading = h;
            }
            if let Some(b) = body {
                job.additional.body = b;
            }
            job.touch();
            Ok(ApplyOutcome::default())
        }
    }
}

fn merge_section_patch(layout: &mut LayoutPatch, section_id: SectionId, patch: SectionPatch) {
    let entry = layout.section_settings.entry(section_id.clone()).or_default();
    if patch.title.is_some() {
        entry.title = patch.title;
    }
    if patch.visible.is_some() {
        entry.visible = patch.visible;
    }
    if patch.direction.is_some() {
        entry.direction = patch.direction;
    }
    if entry.is_empty() {
        layout.section_settings.remove(&section_id);
    }
}

fn merge_style_patch(dst: &mut LayoutPatch, src: LayoutPatch) {
    if src.template.is_some() {
        dst.template = src.template;
    }
    if src.accent.is_some() {
        dst.accent = src.accent;
    }
    if src.font.is_some() {
        dst.font = src.font;
    }
    if src.columns.is_some() {
        dst.columns = src.columns;
    }
    if src.density.is_some() {
        dst.density = src.density;
    }
    if src.paper.is_some() {
        dst.paper = src.paper;
    }
}

fn merge_letter_style_patch(dst: &mut LetterStylePatch, src: LetterStylePatch) {
    if src.template.is_some() {
        dst.template = src.template;
    }
    if src.accent.is_some() {
        dst.accent = src.accent;
    }
    if src.font.is_some() {
        dst.font = src.font;
    }
    if src.density.is_some() {
        dst.density = src.density;
    }
    if src.paper.is_some() {
        dst.paper = src.paper;
    }
}
