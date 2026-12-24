use crate::atomic::write_atomic;
use crate::error::StoreError;
use crate::templates::{StoredTemplate, TemplateKind, TemplateStore};
use crate::workspace::WorkspaceStore;
use chrono::{DateTime, Utc};
use resume_tailor_core::{
    apply, generate_slug_id, resolve_letter, resolve_resume, Action, BuiltinSection, CustomItem,
    Education, EffectiveResume, Experience, ItemId, LayoutPatch, Letter, LetterStylePatch, Master,
    NewItem, PaperSize, Posting, Project, Scope, SectionId, SectionPatch, SkillGroup, Snapshot,
    Status, Workspace,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::Path;

pub const JOB_ARCHIVE_FORMAT: &str = "resume-tailor-job-archive";
pub const JOB_ARCHIVE_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JobArchiveLetterStyle {
    pub template: String,
    pub accent: String,
    pub font: Option<String>,
    pub density: f32,
    pub paper: PaperSize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JobArchiveAttachment {
    pub filename: String,
    pub data_base64: String,
}

/// Complete, self-contained archive of a single tailored job:
/// resolved resume content, layout & style, cover letter, JD, snapshots, attachments,
/// and any custom templates referenced.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JobArchive {
    pub format: String,
    pub schema_version: u32,
    pub exported_at: DateTime<Utc>,
    pub pulse_hint: String,
    pub handle: String,
    pub posting: Posting,
    pub status: Status,
    #[serde(default)]
    pub jd: String,
    pub letter: Letter,
    pub snapshots: Vec<Snapshot>,
    pub effective_resume: EffectiveResume,
    pub letter_style: JobArchiveLetterStyle,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_resume_template: Option<StoredTemplate>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_letter_template: Option<StoredTemplate>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attachments: Vec<JobArchiveAttachment>,
}

/// Export an individual job from the workspace into a self-contained `JobArchive`.
pub fn export_job_archive(
    ws: &Workspace,
    store: &WorkspaceStore,
    template_store: Option<&TemplateStore>,
    pulse: &str,
    handle: &str,
) -> Result<JobArchive, StoreError> {
    let job = ws
        .jobs
        .get(&(pulse.to_string(), handle.to_string()))
        .ok_or_else(|| StoreError::InvalidArchive(format!("job not found: {pulse}/{handle}")))?;
    let pulse_ref = ws.pulses.get(pulse);
    let now = Utc::now();
    let eff_resume = resolve_resume(&ws.master, pulse_ref, Some(job));
    let eff_letter = resolve_letter(&ws.master, pulse_ref, job, now);

    let custom_resume_template = template_store.and_then(|ts| {
        ts.get(&eff_resume.style.template.value)
            .ok()
            .filter(|t| t.meta.kind == TemplateKind::Resume)
    });
    let custom_letter_template = template_store.and_then(|ts| {
        ts.get(&eff_letter.style.template.value)
            .ok()
            .filter(|t| t.meta.kind == TemplateKind::Letter)
    });

    let mut attachments = Vec::new();
    for att_path in store.list_attachments(pulse, handle).unwrap_or_default() {
        if let Some(fname) = att_path.file_name().and_then(|n| n.to_str()) {
            if let Ok(bytes) = std::fs::read(&att_path) {
                attachments.push(JobArchiveAttachment {
                    filename: fname.to_string(),
                    data_base64: base64_encode(&bytes),
                });
            }
        }
    }

    Ok(JobArchive {
        format: JOB_ARCHIVE_FORMAT.to_string(),
        schema_version: JOB_ARCHIVE_SCHEMA_VERSION,
        exported_at: now,
        pulse_hint: pulse.to_string(),
        handle: handle.to_string(),
        posting: job.posting.clone(),
        status: job.status,
        jd: job.jd.clone(),
        letter: job.letter.clone(),
        snapshots: job.snapshots.clone(),
        effective_resume: eff_resume,
        letter_style: JobArchiveLetterStyle {
            template: eff_letter.style.template.value,
            accent: eff_letter.style.accent.value,
            font: eff_letter.style.font.value,
            density: eff_letter.style.density.value,
            paper: eff_letter.style.paper.value,
        },
        custom_resume_template,
        custom_letter_template,
        attachments,
    })
}

pub fn write_job_archive(archive: &JobArchive, path: &Path) -> Result<(), StoreError> {
    let json = serde_json::to_string_pretty(archive).map_err(|source| StoreError::Json {
        path: path.to_path_buf(),
        source,
    })?;
    write_atomic(path, json.as_bytes())?;
    Ok(())
}

pub fn read_job_archive(path: &Path) -> Result<JobArchive, StoreError> {
    let raw = std::fs::read(path).map_err(|source| StoreError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    parse_job_archive(&raw)
}

pub fn is_job_archive_bytes(bytes: &[u8]) -> bool {
    let Ok(val) = serde_json::from_slice::<serde_json::Value>(bytes) else {
        return false;
    };
    val.get("format").and_then(|v| v.as_str()) == Some(JOB_ARCHIVE_FORMAT)
}

pub fn parse_job_archive(bytes: &[u8]) -> Result<JobArchive, StoreError> {
    let archive: JobArchive = serde_json::from_slice(bytes)
        .map_err(|e| StoreError::InvalidArchive(format!("invalid job archive JSON: {e}")))?;
    if archive.format != JOB_ARCHIVE_FORMAT {
        return Err(StoreError::InvalidArchive(format!(
            "not a job archive (format = '{}')",
            archive.format
        )));
    }
    Ok(archive)
}

// ---------------------------------------------------------------------------
// Matching & reconciliation against Master Resume (per-section 1-to-1)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AutoMatchKind {
    Exact,
    SameHeading,
}

#[derive(Debug, Clone)]
pub struct MatchedArchiveEntry {
    pub section_id: SectionId,
    pub archive_item_id: String,
    pub master_item_id: ItemId,
    pub kind: AutoMatchKind,
}

#[derive(Debug, Clone)]
pub struct UnmatchedArchiveEntry {
    pub section_id: SectionId,
    pub section_title: String,
    pub archive_item_id: String,
    pub heading: String,
    pub subtitle: String,
    pub preview: String,
    pub fields: BTreeMap<String, String>,
    pub visible: bool,
}

#[derive(Debug, Clone)]
pub struct MasterEntryCandidate {
    pub section_id: SectionId,
    pub item_id: ItemId,
    pub heading: String,
    pub subtitle: String,
}

#[derive(Debug, Clone)]
pub struct JobImportPlan {
    pub auto_matched: Vec<MatchedArchiveEntry>,
    pub unmatched: Vec<UnmatchedArchiveEntry>,
    /// Unclaimed master entries grouped by section, available for the user to match against.
    pub available_master_by_section: BTreeMap<SectionId, Vec<MasterEntryCandidate>>,
}

impl JobImportPlan {
    pub fn exact_match_count(&self) -> usize {
        self.auto_matched
            .iter()
            .filter(|m| m.kind == AutoMatchKind::Exact)
            .count()
    }

    pub fn heading_match_count(&self) -> usize {
        self.auto_matched
            .iter()
            .filter(|m| m.kind == AutoMatchKind::SameHeading)
            .count()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImportEntryDecision {
    /// Map this imported entry as an override of an existing master entry in the same section.
    MatchMaster(ItemId),
    /// Add this entry to master with `hidden_by_default = true` and enable it on the imported job.
    NewEntry,
}

#[derive(Debug, Clone)]
pub struct JobImportReport {
    pub pulse: String,
    pub handle: String,
    pub exact_matches: usize,
    pub overridden_matches: usize,
    pub new_master_entries: usize,
    pub warnings: Vec<String>,
}

/// Analyze an archive's entries against `master` within each section:
/// 1. Exact field match -> auto-matched (no override).
/// 2. Same normalized heading -> auto-matched as override.
/// 3. Remaining entries -> returned in `plan.unmatched` for user reconciliation.
///
/// Enforces 1-to-1 bijection within each section: once a master entry is claimed,
/// no other archive entry in that section can match it.
pub fn plan_job_archive_import(master: &Master, archive: &JobArchive) -> JobImportPlan {
    let mut auto_matched = Vec::new();
    let mut unmatched = Vec::new();
    let mut available_master_by_section: BTreeMap<SectionId, Vec<MasterEntryCandidate>> =
        BTreeMap::new();

    for sec in &archive.effective_resume.sections {
        if sec.id == SectionId::builtin(BuiltinSection::Summary) {
            continue;
        }
        let master_items = master_section_items(master, &sec.id);
        let mut claimed_master: HashSet<String> = HashSet::new();
        let mut resolved_indices: HashSet<usize> = HashSet::new();

        // Pass 1: exact field match within this section.
        for (idx, arch_item) in sec.items.iter().enumerate() {
            let arch_fields = resolved_item_fields(arch_item);
            if let Some((m_id, _)) = master_items.iter().find(|(m_id, m_fields)| {
                !claimed_master.contains(m_id) && fields_equal(&arch_fields, m_fields)
            }) {
                claimed_master.insert(m_id.clone());
                resolved_indices.insert(idx);
                auto_matched.push(MatchedArchiveEntry {
                    section_id: sec.id.clone(),
                    archive_item_id: arch_item.id.clone(),
                    master_item_id: m_id.clone(),
                    kind: AutoMatchKind::Exact,
                });
            }
        }

        // Pass 2: same normalized heading within this section.
        for (idx, arch_item) in sec.items.iter().enumerate() {
            if resolved_indices.contains(&idx) {
                continue;
            }
            let arch_fields = resolved_item_fields(arch_item);
            let arch_heading = norm_heading(&entry_heading(&sec.id, &arch_fields));
            if !arch_heading.is_empty() {
                if let Some((m_id, _)) = master_items.iter().find(|(m_id, m_fields)| {
                    !claimed_master.contains(m_id)
                        && norm_heading(&entry_heading(&sec.id, m_fields)) == arch_heading
                }) {
                    claimed_master.insert(m_id.clone());
                    resolved_indices.insert(idx);
                    auto_matched.push(MatchedArchiveEntry {
                        section_id: sec.id.clone(),
                        archive_item_id: arch_item.id.clone(),
                        master_item_id: m_id.clone(),
                        kind: AutoMatchKind::SameHeading,
                    });
                }
            }
        }

        // Pass 3: collect remaining unmatched archive entries for user review.
        for (idx, arch_item) in sec.items.iter().enumerate() {
            if resolved_indices.contains(&idx) {
                continue;
            }
            let arch_fields = resolved_item_fields(arch_item);
            let heading = entry_heading(&sec.id, &arch_fields);
            let subtitle = entry_subtitle(&sec.id, &arch_fields);
            let preview = entry_preview(&arch_fields);
            unmatched.push(UnmatchedArchiveEntry {
                section_id: sec.id.clone(),
                section_title: sec.title.value.clone(),
                archive_item_id: arch_item.id.clone(),
                heading: if heading.is_empty() {
                    arch_item.id.clone()
                } else {
                    heading
                },
                subtitle,
                preview,
                fields: arch_fields,
                visible: arch_item.visible,
            });
        }

        // Remaining unclaimed master entries in this section are candidates for user matching.
        let candidates: Vec<MasterEntryCandidate> = master_items
            .into_iter()
            .filter(|(m_id, _)| !claimed_master.contains(m_id))
            .map(|(m_id, m_fields)| {
                let heading = entry_heading(&sec.id, &m_fields);
                let subtitle = entry_subtitle(&sec.id, &m_fields);
                MasterEntryCandidate {
                    section_id: sec.id.clone(),
                    item_id: m_id.clone(),
                    heading: if heading.is_empty() { m_id } else { heading },
                    subtitle,
                }
            })
            .collect();
        available_master_by_section.insert(sec.id.clone(), candidates);
    }

    JobImportPlan {
        auto_matched,
        unmatched,
        available_master_by_section,
    }
}

/// Apply a reconciled `JobArchive` import into `ws` and persist to `store`.
///
/// - Enforces strict per-section 1-to-1 bijection between archive entries and master entries.
/// - Matched entries with identical fields produce zero overrides.
/// - Matched entries with differing fields write job-level overrides only on changed fields.
/// - New entries are added to `ws.master` with `hidden_by_default = true` and enabled on the job.
/// - Missing themes/fonts fall back cleanly to built-in defaults (`"compact"` / `"classic"`, `None`).
#[allow(clippy::too_many_arguments)]
pub fn apply_job_archive_import(
    ws: &mut Workspace,
    store: &WorkspaceStore,
    archive: &JobArchive,
    plan: &JobImportPlan,
    target_pulse: &str,
    decisions: &HashMap<(SectionId, String), ImportEntryDecision>,
    available_resume_templates: &HashSet<String>,
    available_letter_templates: &HashSet<String>,
    available_fonts: &HashSet<String>,
) -> Result<JobImportReport, StoreError> {
    let mut warnings = Vec::new();

    // 1. Validate strict 1-to-1 bijection within each section before mutating anything.
    let mut claimed_per_section: BTreeMap<SectionId, HashSet<ItemId>> = BTreeMap::new();
    let mut resolution_map: HashMap<(SectionId, String), ImportEntryDecision> = HashMap::new();

    for m in &plan.auto_matched {
        let set = claimed_per_section.entry(m.section_id.clone()).or_default();
        if !set.insert(m.master_item_id.clone()) {
            return Err(StoreError::InvalidArchive(format!(
                "duplicate master entry match '{}' in section '{}'",
                m.master_item_id, m.section_id.0
            )));
        }
        resolution_map.insert(
            (m.section_id.clone(), m.archive_item_id.clone()),
            ImportEntryDecision::MatchMaster(m.master_item_id.clone()),
        );
    }

    for u in &plan.unmatched {
        let key = (u.section_id.clone(), u.archive_item_id.clone());
        let decision = decisions
            .get(&key)
            .cloned()
            .unwrap_or(ImportEntryDecision::NewEntry);
        if let ImportEntryDecision::MatchMaster(ref master_id) = decision {
            let valid_in_section = master_section_items(&ws.master, &u.section_id)
                .iter()
                .any(|(id, _)| id == master_id);
            if !valid_in_section {
                return Err(StoreError::InvalidArchive(format!(
                    "master entry '{master_id}' does not belong to section '{}'",
                    u.section_id.0
                )));
            }
            let set = claimed_per_section.entry(u.section_id.clone()).or_default();
            if !set.insert(master_id.clone()) {
                return Err(StoreError::InvalidArchive(format!(
                    "master entry '{master_id}' in section '{}' cannot be overridden by multiple imported entries",
                    u.section_id.0
                )));
            }
        }
        resolution_map.insert(key, decision);
    }

    // 2. Ensure target pulse exists & choose a unique job handle.
    let pulse_name = if target_pulse.trim().is_empty() {
        if archive.pulse_hint.trim().is_empty() {
            "Imported".to_string()
        } else {
            archive.pulse_hint.clone()
        }
    } else {
        target_pulse.trim().to_string()
    };
    if !ws.pulses.contains_key(&pulse_name) {
        let _ = apply(
            ws,
            Action::CreatePulse {
                name: pulse_name.clone(),
            },
        );
    }

    let handle = unique_job_handle(ws, &pulse_name, &archive.handle);

    // 3. Ensure any custom sections in the archive exist in master.
    for sec in &archive.effective_resume.sections {
        if sec.id.as_builtin().is_none()
            && !ws.master.custom_sections.iter().any(|c| c.id == sec.id)
        {
            let _ = apply(
                ws,
                Action::AddCustomSection {
                    id: sec.id.clone(),
                    title: sec.title.value.clone(),
                },
            );
        }
    }

    // 4. Create the job in workspace.
    apply(
        ws,
        Action::CreateJob {
            pulse: pulse_name.clone(),
            handle: handle.clone(),
            posting: archive.posting.clone(),
        },
    )
    .map_err(|e| StoreError::InvalidArchive(e.to_string()))?;

    let scope = Scope::Job {
        pulse: pulse_name.clone(),
        handle: handle.clone(),
    };

    // 5. Reconcile each section's items (new entries -> master hidden_by_default + enabled on job;
    //    matched entries -> diff fields and write overrides only when different).
    let mut exact_matches = 0usize;
    let mut overridden_matches = 0usize;
    let mut new_master_entries = 0usize;

    let mut section_order: Vec<SectionId> = Vec::new();
    let mut new_item_ids_for_job: Vec<ItemId> = Vec::new();

    for sec in &archive.effective_resume.sections {
        section_order.push(sec.id.clone());

        // Apply section settings (title, visible, direction).
        let _ = apply(
            ws,
            Action::SetSectionSettings {
                scope: scope.clone(),
                section_id: sec.id.clone(),
                patch: SectionPatch {
                    title: Some(Some(sec.title.value.clone())),
                    visible: Some(sec.visible.value),
                    direction: Some(sec.direction.value),
                },
            },
        );

        if sec.id == SectionId::builtin(BuiltinSection::Summary) {
            continue;
        }

        let mut mapped_item_order: Vec<ItemId> = Vec::new();
        let mut visible_ids: Vec<ItemId> = Vec::new();
        let mut hidden_ids: Vec<ItemId> = Vec::new();
        let mut touched_master_ids: HashSet<ItemId> = HashSet::new();

        for arch_item in &sec.items {
            let arch_fields = resolved_item_fields(arch_item);
            let decision = resolution_map
                .get(&(sec.id.clone(), arch_item.id.clone()))
                .cloned()
                .unwrap_or(ImportEntryDecision::NewEntry);

            let target_id = match decision {
                ImportEntryDecision::MatchMaster(master_id) => {
                    let master_fields = master_section_items(&ws.master, &sec.id)
                        .into_iter()
                        .find(|(id, _)| id == &master_id)
                        .map(|(_, f)| f)
                        .unwrap_or_default();

                    let mut any_diff = false;
                    for (field, val) in &arch_fields {
                        if master_fields.get(field).map(String::as_str) != Some(val.as_str()) {
                            any_diff = true;
                            let _ = apply(
                                ws,
                                Action::SetItemField {
                                    scope: scope.clone(),
                                    item_id: master_id.clone(),
                                    field: field.clone(),
                                    value: val.clone(),
                                },
                            );
                        }
                    }
                    if any_diff {
                        overridden_matches += 1;
                    } else {
                        exact_matches += 1;
                    }
                    master_id
                }
                ImportEntryDecision::NewEntry => {
                    let existing_ids = all_master_ids(&ws.master);
                    let hint = entry_heading(&sec.id, &arch_fields);
                    let new_id = generate_slug_id(
                        if hint.is_empty() {
                            &arch_item.id
                        } else {
                            &hint
                        },
                        &existing_ids,
                    );
                    let new_item = build_new_item(&sec.id, new_id.clone(), &arch_fields);
                    apply(
                        ws,
                        Action::AddItem {
                            item: new_item,
                            // Rule: place new entry in master resume with OFF, enabled in imported job!
                            hidden_by_default: true,
                        },
                    )
                    .map_err(|e| StoreError::InvalidArchive(e.to_string()))?;
                    new_master_entries += 1;
                    new_item_ids_for_job.push(new_id.clone());
                    new_id
                }
            };

            touched_master_ids.insert(target_id.clone());
            mapped_item_order.push(target_id.clone());
            if arch_item.visible {
                visible_ids.push(target_id);
            } else {
                hidden_ids.push(target_id);
            }
        }

        // Any existing master items in this section that were NOT in the archive should be hidden
        // on the imported job so the imported job renders faithfully.
        for (m_id, _) in master_section_items(&ws.master, &sec.id) {
            if !touched_master_ids.contains(&m_id) {
                hidden_ids.push(m_id);
            }
        }

        if !visible_ids.is_empty() {
            let _ = apply(
                ws,
                Action::ShowItems {
                    scope: scope.clone(),
                    item_ids: visible_ids,
                },
            );
        }
        if !hidden_ids.is_empty() {
            let _ = apply(
                ws,
                Action::HideItems {
                    scope: scope.clone(),
                    item_ids: hidden_ids,
                },
            );
        }
        if !mapped_item_order.is_empty() {
            let _ = apply(
                ws,
                Action::SetItemOrder {
                    scope: scope.clone(),
                    section_id: sec.id.clone(),
                    item_ids: mapped_item_order,
                },
            );
        }
    }

    if !section_order.is_empty() {
        let _ = apply(
            ws,
            Action::SetSectionOrder {
                scope: scope.clone(),
                section_ids: section_order,
            },
        );
    }

    // 6. Apply resume header (title & summary).
    let _ = apply(
        ws,
        Action::SetResumeHeader {
            scope: scope.clone(),
            title: Some(Some(archive.effective_resume.title.value.clone())),
            summary: Some(Some(archive.effective_resume.summary.value.clone())),
        },
    );

    // 7. Apply resume theme/layout style with fallback when template or font is unavailable.
    let eff_style = &archive.effective_resume.style;
    let resume_template = if available_resume_templates.contains(&eff_style.template.value) {
        eff_style.template.value.clone()
    } else {
        warnings.push(format!(
            "Resume template '{}' not found; fell back to 'compact'.",
            eff_style.template.value
        ));
        "compact".to_string()
    };
    let resume_font = resolve_available_font(
        eff_style.font.value.as_deref(),
        available_fonts,
        "resume",
        &mut warnings,
    );
    let _ = apply(
        ws,
        Action::SetLayoutStyle {
            scope: scope.clone(),
            patch: LayoutPatch {
                template: Some(resume_template),
                accent: Some(eff_style.accent.value.clone()),
                font: resume_font.map(Some),
                columns: Some(eff_style.columns.value),
                density: Some(eff_style.density.value),
                paper: Some(eff_style.paper.value),
                ..Default::default()
            },
        },
    );

    // 8. Restore status, JD, cover letter content, and snapshots before applying fallback letter style.
    if let Some(job) = ws.jobs.get_mut(&(pulse_name.clone(), handle.clone())) {
        job.status = archive.status;
        job.jd = archive.jd.clone();
        job.letter = archive.letter.clone();
        job.letter.style = Default::default();
        job.snapshots = archive.snapshots.clone();
    }

    // 9. Apply cover letter style with fallback when template or font is unavailable.
    let letter_template = if available_letter_templates.contains(&archive.letter_style.template) {
        archive.letter_style.template.clone()
    } else {
        warnings.push(format!(
            "Letter template '{}' not found; fell back to 'classic'.",
            archive.letter_style.template
        ));
        "classic".to_string()
    };
    let letter_font = resolve_available_font(
        archive.letter_style.font.as_deref(),
        available_fonts,
        "letter",
        &mut warnings,
    );
    let _ = apply(
        ws,
        Action::SetLetterStyle {
            scope: scope.clone(),
            patch: LetterStylePatch {
                template: Some(letter_template),
                accent: Some(archive.letter_style.accent.clone()),
                font: letter_font.map(Some),
                density: Some(archive.letter_style.density),
                paper: Some(archive.letter_style.paper),
            },
        },
    );

    // Persist workspace + attachments.
    store.save_workspace(ws)?;
    for att in &archive.attachments {
        if let Some(bytes) = base64_decode(&att.data_base64) {
            let dest = store
                .job_dir(&pulse_name, &handle)
                .join(crate::workspace::ATTACHMENTS_DIR)
                .join(&att.filename);
            let _ = write_atomic(&dest, &bytes);
        }
    }

    Ok(JobImportReport {
        pulse: pulse_name,
        handle,
        exact_matches,
        overridden_matches,
        new_master_entries,
        warnings,
    })
}

// ---------------------------------------------------------------------------
// Internal helpers
// ---------------------------------------------------------------------------

fn resolve_available_font(
    font: Option<&str>,
    available_fonts: &HashSet<String>,
    kind_label: &str,
    warnings: &mut Vec<String>,
) -> Option<String> {
    let raw = font?.trim();
    if raw.is_empty() {
        return None;
    }
    if matches!(raw, "sans" | "serif" | "mono") {
        return Some(raw.to_string());
    }
    if available_fonts.contains(&raw.to_lowercase()) {
        return Some(raw.to_string());
    }
    warnings.push(format!(
        "Font '{raw}' for {kind_label} not found; fell back to template default."
    ));
    None
}

fn unique_job_handle(ws: &Workspace, pulse: &str, preferred: &str) -> String {
    let base = if preferred.trim().is_empty() {
        "imported-job"
    } else {
        preferred.trim()
    };
    if !ws.jobs.contains_key(&(pulse.to_string(), base.to_string())) {
        return base.to_string();
    }
    let mut n = 2usize;
    loop {
        let candidate = format!("{base}-{n}");
        if !ws
            .jobs
            .contains_key(&(pulse.to_string(), candidate.clone()))
        {
            return candidate;
        }
        n += 1;
    }
}

fn resolved_item_fields(item: &resume_tailor_core::EffectiveItem) -> BTreeMap<String, String> {
    item.fields
        .iter()
        .map(|(k, v)| (k.clone(), v.value.clone()))
        .collect()
}

fn fields_equal(a: &BTreeMap<String, String>, b: &BTreeMap<String, String>) -> bool {
    let keys: BTreeSet<&String> = a.keys().chain(b.keys()).collect();
    keys.into_iter().all(|k| {
        let va = a.get(k).map(|s| s.trim()).unwrap_or("");
        let vb = b.get(k).map(|s| s.trim()).unwrap_or("");
        va == vb
    })
}

fn norm_heading(s: &str) -> String {
    s.trim().to_lowercase()
}

fn entry_heading(sec: &SectionId, fields: &BTreeMap<String, String>) -> String {
    let get = |k: &str| fields.get(k).map(|s| s.trim()).unwrap_or("");
    match sec.as_builtin() {
        Some(BuiltinSection::Experience) => {
            let role = get("role");
            let company = get("company");
            match (role.is_empty(), company.is_empty()) {
                (false, false) => format!("{role} @ {company}"),
                (false, true) => role.to_string(),
                (true, false) => company.to_string(),
                (true, true) => String::new(),
            }
        }
        Some(BuiltinSection::Projects) => get("name").to_string(),
        Some(BuiltinSection::Education) => {
            let school = get("school");
            let degree = get("degree");
            if !school.is_empty() && !degree.is_empty() {
                format!("{school} — {degree}")
            } else if !school.is_empty() {
                school.to_string()
            } else {
                degree.to_string()
            }
        }
        Some(BuiltinSection::Skills) => get("category").to_string(),
        _ => get("heading").to_string(),
    }
}

fn entry_subtitle(sec: &SectionId, fields: &BTreeMap<String, String>) -> String {
    let get = |k: &str| fields.get(k).map(|s| s.trim()).unwrap_or("");
    match sec.as_builtin() {
        Some(BuiltinSection::Experience) => {
            let dates = format_dates(get("start_date"), get("end_date"), get("current") == "true");
            let loc = get("location");
            join_nonempty(&[loc, &dates], " · ")
        }
        Some(BuiltinSection::Projects) => {
            let dates = format_dates(get("start_date"), get("end_date"), false);
            join_nonempty(&[get("tech"), &dates], " · ")
        }
        Some(BuiltinSection::Education) => {
            let dates = format_dates(get("start_date"), get("end_date"), false);
            join_nonempty(&[get("field"), &dates], " · ")
        }
        Some(BuiltinSection::Skills) => get("items").chars().take(80).collect(),
        _ => join_nonempty(&[get("sub"), get("dates")], " · "),
    }
}

fn entry_preview(fields: &BTreeMap<String, String>) -> String {
    for k in ["bullets", "details", "body", "items"] {
        if let Some(v) = fields.get(k) {
            let one_line = v
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .take(2)
                .collect::<Vec<_>>()
                .join(" ");
            if !one_line.is_empty() {
                return one_line.chars().take(120).collect();
            }
        }
    }
    String::new()
}

fn format_dates(start: &str, end: &str, current: bool) -> String {
    let e = if current { "Present" } else { end };
    match (start.is_empty(), e.is_empty()) {
        (false, false) => format!("{start} – {e}"),
        (false, true) => start.to_string(),
        (true, false) => e.to_string(),
        (true, true) => String::new(),
    }
}

fn join_nonempty(parts: &[&str], sep: &str) -> String {
    parts
        .iter()
        .copied()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(sep)
}

fn master_section_items(
    master: &Master,
    sec: &SectionId,
) -> Vec<(ItemId, BTreeMap<String, String>)> {
    match sec.as_builtin() {
        Some(BuiltinSection::Experience) => master
            .experience
            .iter()
            .map(|e| {
                let mut m = BTreeMap::new();
                m.insert("role".into(), e.role.clone());
                m.insert("company".into(), e.company.clone());
                m.insert("location".into(), e.location.clone());
                m.insert("start_date".into(), e.start_date.clone());
                m.insert("end_date".into(), e.end_date.clone());
                m.insert("current".into(), e.current.to_string());
                m.insert("bullets".into(), e.bullets.clone());
                (e.id.clone(), m)
            })
            .collect(),
        Some(BuiltinSection::Projects) => master
            .projects
            .iter()
            .map(|p| {
                let mut m = BTreeMap::new();
                m.insert("name".into(), p.name.clone());
                m.insert("link".into(), p.link.clone());
                m.insert("tech".into(), p.tech.clone());
                m.insert("start_date".into(), p.start_date.clone());
                m.insert("end_date".into(), p.end_date.clone());
                m.insert("bullets".into(), p.bullets.clone());
                (p.id.clone(), m)
            })
            .collect(),
        Some(BuiltinSection::Education) => master
            .education
            .iter()
            .map(|e| {
                let mut m = BTreeMap::new();
                m.insert("school".into(), e.school.clone());
                m.insert("degree".into(), e.degree.clone());
                m.insert("field".into(), e.field.clone());
                m.insert("start_date".into(), e.start_date.clone());
                m.insert("end_date".into(), e.end_date.clone());
                m.insert("gpa".into(), e.gpa.clone());
                m.insert("details".into(), e.details.clone());
                (e.id.clone(), m)
            })
            .collect(),
        Some(BuiltinSection::Skills) => master
            .skills
            .iter()
            .map(|s| {
                let mut m = BTreeMap::new();
                m.insert("category".into(), s.category.clone());
                m.insert("items".into(), s.items.clone());
                (s.id.clone(), m)
            })
            .collect(),
        Some(BuiltinSection::Summary) => Vec::new(),
        None => master
            .custom_sections
            .iter()
            .find(|c| &c.id == sec)
            .map(|c| {
                c.items
                    .iter()
                    .map(|it| {
                        let mut m = BTreeMap::new();
                        m.insert("heading".into(), it.heading.clone());
                        m.insert("sub".into(), it.sub.clone());
                        m.insert("dates".into(), it.dates.clone());
                        m.insert("body".into(), it.body.clone());
                        (it.id.clone(), m)
                    })
                    .collect()
            })
            .unwrap_or_default(),
    }
}

fn all_master_ids(master: &Master) -> HashSet<String> {
    let mut set = HashSet::new();
    for x in &master.experience {
        set.insert(x.id.clone());
    }
    for x in &master.projects {
        set.insert(x.id.clone());
    }
    for x in &master.education {
        set.insert(x.id.clone());
    }
    for x in &master.skills {
        set.insert(x.id.clone());
    }
    for c in &master.custom_sections {
        for x in &c.items {
            set.insert(x.id.clone());
        }
    }
    set
}

fn build_new_item(sec: &SectionId, id: ItemId, fields: &BTreeMap<String, String>) -> NewItem {
    let s = |k: &str| fields.get(k).cloned().unwrap_or_default();
    match sec.as_builtin() {
        Some(BuiltinSection::Experience) => NewItem::Experience(Experience {
            id,
            role: s("role"),
            company: s("company"),
            location: s("location"),
            start_date: s("start_date"),
            end_date: s("end_date"),
            current: s("current") == "true",
            bullets: s("bullets"),
        }),
        Some(BuiltinSection::Projects) => NewItem::Project(Project {
            id,
            name: s("name"),
            link: s("link"),
            tech: s("tech"),
            start_date: s("start_date"),
            end_date: s("end_date"),
            bullets: s("bullets"),
        }),
        Some(BuiltinSection::Education) => NewItem::Education(Education {
            id,
            school: s("school"),
            degree: s("degree"),
            field: s("field"),
            start_date: s("start_date"),
            end_date: s("end_date"),
            pursuing: fields.get("pursuing").is_some_and(|v| v == "true"),
            gpa: s("gpa"),
            details: s("details"),
        }),
        Some(BuiltinSection::Skills) => NewItem::SkillGroup(SkillGroup {
            id,
            category: s("category"),
            items: s("items"),
        }),
        _ => NewItem::Custom {
            section_id: sec.clone(),
            item: CustomItem {
                id,
                heading: s("heading"),
                sub: s("sub"),
                dates: s("dates"),
                body: s("body"),
            },
        },
    }
}

// Minimal dependency-free base64 encode/decode for attachments in `crates/store`.
const B64_CHARS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn base64_encode(input: &[u8]) -> String {
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(B64_CHARS[((n >> 18) & 63) as usize] as char);
        out.push(B64_CHARS[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 {
            B64_CHARS[((n >> 6) & 63) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            B64_CHARS[(n & 63) as usize] as char
        } else {
            '='
        });
    }
    out
}

fn base64_decode(input: &str) -> Option<Vec<u8>> {
    let mut vals = Vec::with_capacity(input.len());
    for b in input.bytes() {
        if b.is_ascii_whitespace() {
            continue;
        }
        if b == b'=' {
            vals.push(255u8);
            continue;
        }
        let v = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        vals.push(v);
    }
    if !vals.len().is_multiple_of(4) {
        return None;
    }
    let mut out = Vec::with_capacity(vals.len() / 4 * 3);
    for chunk in vals.chunks(4) {
        let (a, b, c, d) = (chunk[0], chunk[1], chunk[2], chunk[3]);
        if a == 255 || b == 255 {
            return None;
        }
        out.push((a << 2) | (b >> 4));
        if c != 255 {
            out.push((b << 4) | (c >> 2));
            if d != 255 {
                out.push((c << 6) | d);
            }
        }
    }
    Some(out)
}
