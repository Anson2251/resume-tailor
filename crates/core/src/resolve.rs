use crate::ids::{BuiltinSection, ItemId, SectionId};
use crate::model::{
    Columns, Contact, CustomItem, DateMode, Education, Experience, Flow, Job, Layout, LayoutPatch,
    LetterDefaults, LetterStylePatch, Master, PaperSize, Posting, Project, Pulse, SectionProps,
    SkillGroup,
};
use crate::order::resolve_order;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Tracks which layer supplied a resolved value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ValueSource {
    Master,
    Pulse,
    Job,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Annotated<T> {
    pub value: T,
    pub source: ValueSource,
}

impl<T> Annotated<T> {
    pub fn new(value: T, source: ValueSource) -> Self {
        Self { value, source }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EffectiveStyle {
    pub template: Annotated<String>,
    pub accent: Annotated<String>,
    pub font: Annotated<Option<String>>,
    pub columns: Annotated<Columns>,
    pub density: Annotated<f32>,
    pub paper: Annotated<PaperSize>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EffectiveLetterStyle {
    pub template: Annotated<String>,
    pub accent: Annotated<String>,
    pub font: Annotated<Option<String>>,
    pub density: Annotated<f32>,
    pub paper: Annotated<PaperSize>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EffectiveItem {
    pub id: ItemId,
    pub visible: bool,
    pub fields: BTreeMap<String, Annotated<String>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EffectiveSection {
    pub id: SectionId,
    pub title: Annotated<String>,
    pub visible: Annotated<bool>,
    pub direction: Annotated<Flow>,
    /// All items in resolved order (both visible and hidden; consumers filter by `item.visible`).
    pub items: Vec<EffectiveItem>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EffectiveResume {
    pub contact: Contact,
    pub title: Annotated<String>,
    pub summary: Annotated<String>,
    pub style: EffectiveStyle,
    pub sections: Vec<EffectiveSection>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EffectiveLetter {
    pub sender: Contact,
    pub posting: Posting,
    pub credential_line: Annotated<String>,
    pub re_line: String,
    pub date_display: String,
    pub body: String,
    pub signoff: Annotated<String>,
    pub show_re_line: Annotated<bool>,
    pub style: EffectiveLetterStyle,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EffectiveAdditional {
    pub sender: Contact,
    pub posting: Posting,
    pub heading: String,
    /// Raw Typst markup body.
    pub body: String,
    pub date_display: String,
    pub style: EffectiveStyle,
}

/// Canonical list of all sections that exist in `master` (built-in + custom).
pub fn master_section_order(master: &Master) -> Vec<SectionId> {
    let mut all: Vec<SectionId> = BuiltinSection::ALL
        .into_iter()
        .map(SectionId::from)
        .collect();
    for custom in &master.custom_sections {
        if !all.contains(&custom.id) {
            all.push(custom.id.clone());
        }
    }
    resolve_order(&all, Some(&master.layout.section_order))
}

/// Canonical list of all item IDs in a section in `master` (array order with master.layout.item_order applied).
pub fn master_item_order(master: &Master, section: &SectionId) -> Vec<ItemId> {
    let raw: Vec<ItemId> = match section.as_builtin() {
        Some(BuiltinSection::Summary) => Vec::new(),
        Some(BuiltinSection::Education) => master.education.iter().map(|e| e.id.clone()).collect(),
        Some(BuiltinSection::Experience) => {
            master.experience.iter().map(|e| e.id.clone()).collect()
        }
        Some(BuiltinSection::Projects) => master.projects.iter().map(|p| p.id.clone()).collect(),
        Some(BuiltinSection::Skills) => master.skills.iter().map(|s| s.id.clone()).collect(),
        None => master
            .custom_sections
            .iter()
            .find(|c| &c.id == section)
            .map(|c| c.items.iter().map(|i| i.id.clone()).collect())
            .unwrap_or_default(),
    };
    resolve_order(&raw, master.layout.item_order.get(section).map(Vec::as_slice))
}

/// Effective section order across master -> pulse? -> job?.
pub fn resolve_section_order(
    master: &Master,
    pulse: Option<&Pulse>,
    job: Option<&Job>,
) -> Vec<SectionId> {
    let base = master_section_order(master);
    let after_pulse = match pulse {
        Some(p) => resolve_order(&base, p.layout.section_order.as_deref()),
        None => base,
    };
    match job {
        Some(j) => resolve_order(&after_pulse, j.layout.section_order.as_deref()),
        None => after_pulse,
    }
}

/// Effective item order for one section across master -> pulse? -> job?.
pub fn resolve_item_order(
    master: &Master,
    pulse: Option<&Pulse>,
    job: Option<&Job>,
    section: &SectionId,
) -> Vec<ItemId> {
    let base = master_item_order(master, section);
    let after_pulse = match pulse {
        Some(p) => resolve_order(&base, p.layout.item_order.get(section).map(Vec::as_slice)),
        None => base,
    };
    match job {
        Some(j) => resolve_order(
            &after_pulse,
            j.layout.item_order.get(section).map(Vec::as_slice),
        ),
        None => after_pulse,
    }
}

/// Effective hidden set for one section across master -> pulse? -> job?.
pub fn resolve_hidden_items(
    master: &Master,
    pulse: Option<&Pulse>,
    job: Option<&Job>,
    section: &SectionId,
) -> BTreeSet<ItemId> {
    let mut hidden = master
        .layout
        .hidden
        .get(section)
        .cloned()
        .unwrap_or_default();

    for patch in [pulse.map(|p| &p.layout), job.map(|j| &j.layout)]
        .into_iter()
        .flatten()
    {
        if let Some(to_hide) = patch.hide.get(section) {
            for id in to_hide {
                hidden.insert(id.clone());
            }
        }
        if let Some(to_show) = patch.show.get(section) {
            for id in to_show {
                hidden.remove(id);
            }
        }
    }

    hidden
}

fn layer_val<T: Clone>(
    base: T,
    pulse: Option<T>,
    job: Option<T>,
) -> Annotated<T> {
    if let Some(v) = job {
        Annotated::new(v, ValueSource::Job)
    } else if let Some(v) = pulse {
        Annotated::new(v, ValueSource::Pulse)
    } else {
        Annotated::new(base, ValueSource::Master)
    }
}

fn resolve_style(
    base: &Layout,
    pulse: Option<&LayoutPatch>,
    job: Option<&LayoutPatch>,
) -> EffectiveStyle {
    EffectiveStyle {
        template: layer_val(
            base.template.clone(),
            pulse.and_then(|p| p.template.clone()),
            job.and_then(|j| j.template.clone()),
        ),
        accent: layer_val(
            base.accent.clone(),
            pulse.and_then(|p| p.accent.clone()),
            job.and_then(|j| j.accent.clone()),
        ),
        font: layer_val(
            base.font.clone(),
            pulse.and_then(|p| p.font.clone()),
            job.and_then(|j| j.font.clone()),
        ),
        columns: layer_val(
            base.columns,
            pulse.and_then(|p| p.columns),
            job.and_then(|j| j.columns),
        ),
        density: layer_val(
            base.density,
            pulse.and_then(|p| p.density),
            job.and_then(|j| j.density),
        ),
        paper: layer_val(
            base.paper,
            pulse.and_then(|p| p.paper),
            job.and_then(|j| j.paper),
        ),
    }
}

fn resolve_letter_style(
    base: &LetterDefaults,
    pulse: Option<&LetterStylePatch>,
    job: Option<&LetterStylePatch>,
) -> EffectiveLetterStyle {
    EffectiveLetterStyle {
        template: layer_val(
            base.template.clone(),
            pulse.and_then(|p| p.template.clone()),
            job.and_then(|j| j.template.clone()),
        ),
        accent: layer_val(
            base.accent.clone(),
            pulse.and_then(|p| p.accent.clone()),
            job.and_then(|j| j.accent.clone()),
        ),
        font: layer_val(
            base.font.clone(),
            pulse.and_then(|p| p.font.clone()),
            job.and_then(|j| j.font.clone()),
        ),
        density: layer_val(
            base.density,
            pulse.and_then(|p| p.density),
            job.and_then(|j| j.density),
        ),
        paper: layer_val(
            base.paper,
            pulse.and_then(|p| p.paper),
            job.and_then(|j| j.paper),
        ),
    }
}

fn default_section_title(master: &Master, section: &SectionId) -> String {
    if let Some(b) = section.as_builtin() {
        b.default_title().to_string()
    } else {
        master
            .custom_sections
            .iter()
            .find(|c| &c.id == section)
            .map(|c| c.title.clone())
            .unwrap_or_else(|| section.0.clone())
    }
}

fn resolve_section_props(
    master: &Master,
    pulse: Option<&Pulse>,
    job: Option<&Job>,
    section: &SectionId,
) -> (Annotated<String>, Annotated<bool>, Annotated<Flow>) {
    let base_props = master
        .layout
        .section_settings
        .get(section)
        .cloned()
        .unwrap_or_else(SectionProps::default);
    let fallback_title = default_section_title(master, section);
    let base_title = base_props
        .title
        .clone()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| fallback_title.clone());

    let p_patch = pulse.and_then(|p| p.layout.section_settings.get(section));
    let j_patch = job.and_then(|j| j.layout.section_settings.get(section));

    let title = if let Some(Some(t)) = j_patch.and_then(|p| p.title.as_ref()) {
        Annotated::new(
            if t.is_empty() { fallback_title.clone() } else { t.clone() },
            ValueSource::Job,
        )
    } else if j_patch.and_then(|p| p.title.as_ref()).is_some() {
        Annotated::new(fallback_title.clone(), ValueSource::Job)
    } else if let Some(Some(t)) = p_patch.and_then(|p| p.title.as_ref()) {
        Annotated::new(
            if t.is_empty() { fallback_title.clone() } else { t.clone() },
            ValueSource::Pulse,
        )
    } else if p_patch.and_then(|p| p.title.as_ref()).is_some() {
        Annotated::new(fallback_title.clone(), ValueSource::Pulse)
    } else {
        Annotated::new(base_title, ValueSource::Master)
    };

    let visible = layer_val(
        base_props.visible,
        p_patch.and_then(|p| p.visible),
        j_patch.and_then(|p| p.visible),
    );
    let direction = layer_val(
        base_props.direction,
        p_patch.and_then(|p| p.direction),
        j_patch.and_then(|p| p.direction),
    );

    (title, visible, direction)
}

fn fields_from_experience(e: &Experience) -> BTreeMap<String, String> {
    BTreeMap::from([
        ("role".into(), e.role.clone()),
        ("company".into(), e.company.clone()),
        ("location".into(), e.location.clone()),
        ("start_date".into(), e.start_date.clone()),
        ("end_date".into(), e.end_date.clone()),
        ("current".into(), e.current.to_string()),
        ("bullets".into(), e.bullets.clone()),
    ])
}

fn fields_from_project(p: &Project) -> BTreeMap<String, String> {
    BTreeMap::from([
        ("name".into(), p.name.clone()),
        ("link".into(), p.link.clone()),
        ("tech".into(), p.tech.clone()),
        ("start_date".into(), p.start_date.clone()),
        ("end_date".into(), p.end_date.clone()),
        ("bullets".into(), p.bullets.clone()),
    ])
}

fn fields_from_education(e: &Education) -> BTreeMap<String, String> {
    BTreeMap::from([
        ("school".into(), e.school.clone()),
        ("degree".into(), e.degree.clone()),
        ("field".into(), e.field.clone()),
        ("start_date".into(), e.start_date.clone()),
        ("end_date".into(), e.end_date.clone()),
        ("pursuing".into(), e.pursuing.to_string()),
        ("gpa".into(), e.gpa.clone()),
        ("details".into(), e.details.clone()),
    ])
}

fn fields_from_skill(s: &SkillGroup) -> BTreeMap<String, String> {
    BTreeMap::from([
        ("category".into(), s.category.clone()),
        ("items".into(), s.items.clone()),
    ])
}

fn fields_from_custom(c: &CustomItem) -> BTreeMap<String, String> {
    BTreeMap::from([
        ("heading".into(), c.heading.clone()),
        ("sub".into(), c.sub.clone()),
        ("dates".into(), c.dates.clone()),
        ("body".into(), c.body.clone()),
    ])
}

pub(crate) fn master_item_fields(master: &Master, section: &SectionId, id: &str) -> Option<BTreeMap<String, String>> {
    match section.as_builtin() {
        Some(BuiltinSection::Summary) => None,
        Some(BuiltinSection::Experience) => master
            .experience
            .iter()
            .find(|i| i.id == id)
            .map(fields_from_experience),
        Some(BuiltinSection::Projects) => master
            .projects
            .iter()
            .find(|i| i.id == id)
            .map(fields_from_project),
        Some(BuiltinSection::Education) => master
            .education
            .iter()
            .find(|i| i.id == id)
            .map(fields_from_education),
        Some(BuiltinSection::Skills) => master
            .skills
            .iter()
            .find(|i| i.id == id)
            .map(fields_from_skill),
        None => master
            .custom_sections
            .iter()
            .find(|c| &c.id == section)
            .and_then(|c| c.items.iter().find(|i| i.id == id))
            .map(fields_from_custom),
    }
}

/// Pure layered resolver: `master ⊕ pulse? ⊕ job? -> EffectiveResume`.
pub fn resolve_resume(
    master: &Master,
    pulse: Option<&Pulse>,
    job: Option<&Job>,
) -> EffectiveResume {
    let title = match job.and_then(|j| j.tailoring.title.clone()) {
        Some(v) => Annotated::new(v, ValueSource::Job),
        None => Annotated::new(master.default_title.clone(), ValueSource::Master),
    };
    let summary = match job.and_then(|j| j.tailoring.summary.clone()) {
        Some(v) => Annotated::new(v, ValueSource::Job),
        None => Annotated::new(master.default_summary.clone(), ValueSource::Master),
    };

    let style = resolve_style(
        &master.layout,
        pulse.map(|p| &p.layout),
        job.map(|j| &j.layout),
    );

    let ordered_sections = resolve_section_order(master, pulse, job);
    let mut sections = Vec::with_capacity(ordered_sections.len());

    for sec_id in ordered_sections {
        let (sec_title, sec_visible, sec_dir) = resolve_section_props(master, pulse, job, &sec_id);
        let ordered_items = resolve_item_order(master, pulse, job, &sec_id);
        let hidden = resolve_hidden_items(master, pulse, job, &sec_id);

        let mut items = Vec::with_capacity(ordered_items.len());
        for item_id in ordered_items {
            let Some(base_fields) = master_item_fields(master, &sec_id, &item_id) else {
                continue;
            };
            let item_overrides = job.and_then(|j| j.overrides.items.get(&item_id));
            let mut fields = BTreeMap::new();
            for (k, base_val) in base_fields {
                if let Some(ov) = item_overrides.and_then(|m| m.get(&k)) {
                    fields.insert(k, Annotated::new(ov.clone(), ValueSource::Job));
                } else {
                    fields.insert(k, Annotated::new(base_val, ValueSource::Master));
                }
            }
            items.push(EffectiveItem {
                visible: !hidden.contains(&item_id),
                id: item_id,
                fields,
            });
        }

        sections.push(EffectiveSection {
            id: sec_id,
            title: sec_title,
            visible: sec_visible,
            direction: sec_dir,
            items,
        });
    }

    EffectiveResume {
        contact: master.contact.clone(),
        title,
        summary,
        style,
        sections,
    }
}

/// Derive the default credential line from the first visible education entry in resolved order.
pub fn default_credential_line(master: &Master, pulse: Option<&Pulse>, job: Option<&Job>) -> String {
    let edu_sec = SectionId::builtin(BuiltinSection::Education);
    let order = resolve_item_order(master, pulse, job, &edu_sec);
    let hidden = resolve_hidden_items(master, pulse, job, &edu_sec);

    let first_edu = order
        .into_iter()
        .find(|id| !hidden.contains(id))
        .and_then(|id| master.education.iter().find(|e| e.id == id));

    let Some(edu) = first_edu else {
        return String::new();
    };
    let degree = edu.degree.trim();
    let school = edu.school.trim();
    match (degree.is_empty(), school.is_empty()) {
        (true, true) => String::new(),
        (true, false) => school.to_string(),
        (false, true) if edu.pursuing => format!("{degree} Candidate"),
        (false, false) if edu.pursuing => format!("{degree} Candidate | {school}"),
        (false, true) => degree.to_string(),
        (false, false) => format!("{degree} | {school}"),
    }
}

/// Compute `Re: <role> (Posting <id>)` from job posting facts and show_re_line flag.
pub fn compose_re_line(posting: &Posting, show_re_line: bool) -> String {
    if !show_re_line {
        return String::new();
    }
    let role = posting.role.trim();
    if role.is_empty() {
        return String::new();
    }
    match posting.posting_id.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(pid) => format!("Re: {role} (Posting {pid})"),
        None => format!("Re: {role}"),
    }
}

/// Pure layered resolver for a job's cover letter.
pub fn resolve_letter(
    master: &Master,
    pulse: Option<&Pulse>,
    job: &Job,
    now: DateTime<Utc>,
) -> EffectiveLetter {
    let style = resolve_letter_style(
        &master.letter_defaults,
        pulse.map(|p| &p.letter_style),
        Some(&job.letter.style),
    );
    let signoff = match &job.letter.signoff {
        Some(s) => Annotated::new(s.clone(), ValueSource::Job),
        None => Annotated::new(master.letter_defaults.signoff.clone(), ValueSource::Master),
    };
    let show_re_line = match job.letter.show_re_line {
        Some(v) => Annotated::new(v, ValueSource::Job),
        None => Annotated::new(master.letter_defaults.show_re_line, ValueSource::Master),
    };
    let credential_line = match &job.tailoring.credential_line {
        Some(c) => Annotated::new(c.clone(), ValueSource::Job),
        None => Annotated::new(
            default_credential_line(master, pulse, Some(job)),
            ValueSource::Master,
        ),
    };
    let re_line = compose_re_line(&job.posting, show_re_line.value);
    let date_display = match &job.letter.date {
        DateMode::Auto => now.format("%B %-d, %Y").to_string(),
        DateMode::Custom { value } => value.trim().to_string(),
    };

    EffectiveLetter {
        sender: master.contact.clone(),
        posting: job.posting.clone(),
        credential_line,
        re_line,
        date_display,
        body: job.letter.body.clone(),
        signoff,
        show_re_line,
        style,
    }
}

/// Pure layered resolver for a job's additional materials document.
/// Inherits the job's effective resume accent color/density/paper and the cover letter's font.
pub fn resolve_additional(
    master: &Master,
    pulse: Option<&Pulse>,
    job: &Job,
    now: DateTime<Utc>,
) -> EffectiveAdditional {
    let mut style = resolve_style(
        &master.layout,
        pulse.map(|p| &p.layout),
        Some(&job.layout),
    );
    let letter_style = resolve_letter_style(
        &master.letter_defaults,
        pulse.map(|p| &p.letter_style),
        Some(&job.letter.style),
    );
    style.font = letter_style.font;
    let heading = job.additional.heading.trim().to_string();
    let date_display = now.format("%B %-d, %Y").to_string();

    EffectiveAdditional {
        sender: master.contact.clone(),
        posting: job.posting.clone(),
        heading,
        body: job.additional.body.clone(),
        date_display,
        style,
    }
}
