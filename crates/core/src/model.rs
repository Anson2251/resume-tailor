use crate::ids::{BuiltinSection, ItemId, SectionId};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use uuid::Uuid;

pub const SCHEMA_VERSION: u32 = 1;

// ---------------------------------------------------------------------------
// Style / layout enums
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Flow {
    Col,
    Row,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Columns {
    #[serde(rename = "1")]
    One,
    #[serde(rename = "2")]
    Two,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PaperSize {
    A4,
    Letter,
}

// ---------------------------------------------------------------------------
// Master content
// ---------------------------------------------------------------------------

/// Maximum number of optional user-defined custom fields in `Contact`.
pub const MAX_CONTACT_CUSTOM_FIELDS: usize = 4;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContactCustomField {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub value: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Contact {
    pub full_name: String,
    pub email: String,
    pub phone: String,
    pub location: String,
    pub website: String,
    pub linkedin: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub custom_fields: Vec<ContactCustomField>,
}

/// Partial update to `Master.contact`: `None` leaves a field unchanged, `Some` sets it
/// (an empty string clears it). `custom_fields: Some(list)` replaces the whole list.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContactPatch {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub full_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phone: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub website: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub linkedin: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_fields: Option<Vec<ContactCustomField>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Experience {
    pub id: ItemId,
    pub role: String,
    pub company: String,
    pub location: String,
    pub start_date: String,
    pub end_date: String,
    pub current: bool,
    /// Typst markup string.
    pub bullets: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Project {
    pub id: ItemId,
    pub name: String,
    pub link: String,
    pub tech: String,
    pub start_date: String,
    pub end_date: String,
    /// Typst markup string.
    pub bullets: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Education {
    pub id: ItemId,
    pub school: String,
    pub degree: String,
    pub field: String,
    pub start_date: String,
    pub end_date: String,
    #[serde(default)]
    pub pursuing: bool,
    pub gpa: String,
    /// Typst markup string.
    pub details: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillGroup {
    pub id: ItemId,
    pub category: String,
    /// Typst markup string.
    pub items: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomItem {
    pub id: ItemId,
    pub heading: String,
    pub sub: String,
    pub dates: String,
    /// Typst markup string.
    pub body: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomSection {
    pub id: SectionId,
    pub title: String,
    pub items: Vec<CustomItem>,
}

/// Shared workspace note (`notes/*.md`), never exported to PDF.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Note {
    pub id: String,
    pub title: String,
    pub body: String,
    pub updated_at: DateTime<Utc>,
}

// ---------------------------------------------------------------------------
// Layered Layout & Letter Style
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SectionProps {
    pub title: Option<String>,
    pub visible: bool,
    pub direction: Flow,
}

impl Default for SectionProps {
    fn default() -> Self {
        Self {
            title: None,
            visible: true,
            direction: Flow::Col,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SectionPatch {
    /// `Some(None)` resets custom title to template default; `Some(Some(t))` sets it; `None` inherits.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<Option<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visible: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub direction: Option<Flow>,
}

impl SectionPatch {
    pub fn is_empty(&self) -> bool {
        self.title.is_none() && self.visible.is_none() && self.direction.is_none()
    }
}

/// Full default layout stored in Master.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Layout {
    pub template: String,
    pub accent: String,
    /// `None` means "use the template's default font".
    pub font: Option<String>,
    pub columns: Columns,
    pub density: f32,
    pub paper: PaperSize,
    pub section_order: Vec<SectionId>,
    #[serde(default)]
    pub section_settings: BTreeMap<SectionId, SectionProps>,
    #[serde(default)]
    pub item_order: BTreeMap<SectionId, Vec<ItemId>>,
    /// Items hidden by default across all jobs unless explicitly `show`n.
    #[serde(default)]
    pub hidden: BTreeMap<SectionId, BTreeSet<ItemId>>,
}

impl Default for Layout {
    fn default() -> Self {
        Self {
            template: "compact".to_string(),
            accent: "#1e3a5f".to_string(),
            font: None,
            columns: Columns::One,
            density: 1.0,
            paper: PaperSize::Letter,
            section_order: BuiltinSection::ALL
                .into_iter()
                .map(SectionId::from)
                .collect(),
            section_settings: BTreeMap::new(),
            item_order: BTreeMap::new(),
            hidden: BTreeMap::new(),
        }
    }
}

/// Sparse layout overrides stored in Pulse and Job.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct LayoutPatch {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub template: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font: Option<Option<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub columns: Option<Columns>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub density: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paper: Option<PaperSize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub section_order: Option<Vec<SectionId>>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub section_settings: BTreeMap<SectionId, SectionPatch>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub item_order: BTreeMap<SectionId, Vec<ItemId>>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub hide: BTreeMap<SectionId, BTreeSet<ItemId>>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub show: BTreeMap<SectionId, BTreeSet<ItemId>>,
}

impl LayoutPatch {
    pub fn is_empty(&self) -> bool {
        self.template.is_none()
            && self.accent.is_none()
            && self.font.is_none()
            && self.columns.is_none()
            && self.density.is_none()
            && self.paper.is_none()
            && self.section_order.is_none()
            && self.section_settings.is_empty()
            && self.item_order.is_empty()
            && self.hide.is_empty()
            && self.show.is_empty()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LetterDefaults {
    pub template: String,
    pub accent: String,
    pub font: Option<String>,
    pub density: f32,
    pub paper: PaperSize,
    pub signoff: String,
    pub show_re_line: bool,
}

impl Default for LetterDefaults {
    fn default() -> Self {
        Self {
            template: "classic".to_string(),
            accent: "#1e3a5f".to_string(),
            font: None,
            density: 1.0,
            paper: PaperSize::Letter,
            signoff: "Sincerely,".to_string(),
            show_re_line: true,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct LetterStylePatch {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub template: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font: Option<Option<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub density: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paper: Option<PaperSize>,
}

// ---------------------------------------------------------------------------
// Master
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Master {
    pub schema_version: u32,
    pub id: Uuid,
    pub revision: u64,
    pub contact: Contact,
    pub default_title: String,
    /// Typst markup string.
    pub default_summary: String,
    pub experience: Vec<Experience>,
    pub projects: Vec<Project>,
    pub education: Vec<Education>,
    pub skills: Vec<SkillGroup>,
    pub custom_sections: Vec<CustomSection>,
    pub layout: Layout,
    pub letter_defaults: LetterDefaults,
}

impl Default for Master {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            id: Uuid::new_v4(),
            revision: 1,
            contact: Contact::default(),
            default_title: String::new(),
            default_summary: String::new(),
            experience: Vec::new(),
            projects: Vec::new(),
            education: Vec::new(),
            skills: Vec::new(),
            custom_sections: Vec::new(),
            layout: Layout::default(),
            letter_defaults: LetterDefaults::default(),
        }
    }
}

// ---------------------------------------------------------------------------
// Pulse
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Pulse {
    pub schema_version: u32,
    pub id: Uuid,
    pub name: String,
    pub revision: u64,
    #[serde(default)]
    pub layout: LayoutPatch,
    #[serde(default)]
    pub letter_style: LetterStylePatch,
}

impl Pulse {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            id: Uuid::new_v4(),
            name: name.into(),
            revision: 1,
            layout: LayoutPatch::default(),
            letter_style: LetterStylePatch::default(),
        }
    }
}

// ---------------------------------------------------------------------------
// Job, Posting, Tailoring, Letter, Overrides, Snapshots
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    #[default]
    Draft,
    Applied,
    Interviewing,
    Offer,
    Rejected,
    Withdrawn,
}

impl Status {
    pub const ALL: [Status; 6] = [
        Status::Draft,
        Status::Applied,
        Status::Interviewing,
        Status::Offer,
        Status::Rejected,
        Status::Withdrawn,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Status::Draft => "Draft",
            Status::Applied => "Applied",
            Status::Interviewing => "Interviewing",
            Status::Offer => "Offer",
            Status::Rejected => "Rejected",
            Status::Withdrawn => "Withdrawn",
        }
    }

    pub fn next(self) -> Status {
        match self {
            Status::Draft => Status::Applied,
            Status::Applied => Status::Interviewing,
            Status::Interviewing => Status::Offer,
            Status::Offer => Status::Rejected,
            Status::Rejected => Status::Withdrawn,
            Status::Withdrawn => Status::Draft,
        }
    }

    pub fn is_closed(self) -> bool {
        matches!(self, Status::Rejected | Status::Withdrawn)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Recipient {
    pub name_or_title: String,
    pub address: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JdSourceKind {
    Pdf,
    Pasted,
    Import,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JdSource {
    pub source_kind: JdSourceKind,
    pub filename: String,
    pub extracted_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Posting {
    pub company: String,
    pub role: String,
    pub board: Option<String>,
    pub posting_id: Option<String>,
    pub url: Option<String>,
    pub recipient: Option<Recipient>,
    pub jd_source: Option<JdSource>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tailoring {
    pub title: Option<String>,
    pub summary: Option<String>,
    /// Optional override for the letter credential line (otherwise derived from master education).
    pub credential_line: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum DateMode {
    #[default]
    Auto,
    Custom { value: String },
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Letter {
    /// Markdown body (persisted in `letter.md`).
    pub body: String,
    pub signoff: Option<String>,
    pub date: DateMode,
    pub show_re_line: Option<bool>,
    #[serde(default)]
    pub style: LetterStylePatch,
}

pub const DEFAULT_ADDITIONAL_HEADING: &str = "Additional Materials";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdditionalMaterials {
    #[serde(default = "default_additional_heading")]
    pub heading: String,
    /// Raw Typst markup body (persisted in `additional.typ`).
    #[serde(default)]
    pub body: String,
}

fn default_additional_heading() -> String {
    DEFAULT_ADDITIONAL_HEADING.to_string()
}

impl Default for AdditionalMaterials {
    fn default() -> Self {
        Self {
            heading: default_additional_heading(),
            body: String::new(),
        }
    }
}

/// Copy-on-write whole-field overrides keyed by stable ItemId.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Overrides {
    #[serde(default)]
    pub items: BTreeMap<ItemId, BTreeMap<String, String>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Job {
    pub schema_version: u32,
    pub id: Uuid,
    pub handle: String,
    pub name: String,
    pub revision: u64,
    pub status: Status,
    pub posting: Posting,
    /// Job description text (persisted in `jd.md`).
    pub jd: String,
    #[serde(default)]
    pub layout: LayoutPatch,
    #[serde(default)]
    pub overrides: Overrides,
    #[serde(default)]
    pub tailoring: Tailoring,
    #[serde(default)]
    pub letter: Letter,
    #[serde(default)]
    pub additional: AdditionalMaterials,
    #[serde(default)]
    pub snapshots: Vec<Snapshot>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_at: Option<DateTime<Utc>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<DateTime<Utc>>,
}

impl Job {
    fn compute_name(handle: &str, posting: &Posting) -> String {
        let company = posting.company.trim();
        let role = posting.role.trim();
        if !role.is_empty() && !company.is_empty() {
            format!("{company} — {role}")
        } else if !role.is_empty() {
            role.to_string()
        } else if !company.is_empty() {
            company.to_string()
        } else {
            handle.to_string()
        }
    }

    /// Recompute `self.name` from `posting.company` and `posting.role` (falling back to `handle`).
    pub fn refresh_name(&mut self) {
        self.name = Self::compute_name(&self.handle, &self.posting);
    }

    pub fn new(handle: impl Into<String>, posting: Posting) -> Self {
        let handle = handle.into();
        let name = Self::compute_name(&handle, &posting);
        let now = Utc::now();

        Self {
            schema_version: SCHEMA_VERSION,
            id: Uuid::new_v4(),
            handle,
            name,
            revision: 1,
            status: Status::Draft,
            posting,
            jd: String::new(),
            layout: LayoutPatch::default(),
            overrides: Overrides::default(),
            tailoring: Tailoring::default(),
            letter: Letter::default(),
            additional: AdditionalMaterials::default(),
            snapshots: Vec::new(),
            created_at: Some(now),
            updated_at: Some(now),
        }
    }

    /// Bump revision and record the current UTC timestamp as `updated_at`.
    pub fn touch(&mut self) {
        let now = Utc::now();
        self.revision += 1;
        if self.created_at.is_none() {
            self.created_at = Some(now);
        }
        self.updated_at = Some(now);
    }

    /// Effective timestamp used to sort jobs newest-first.
    pub fn sort_timestamp(&self) -> DateTime<Utc> {
        self.updated_at
            .or(self.created_at)
            .unwrap_or(DateTime::<Utc>::UNIX_EPOCH)
    }
}

/// Template provenance stored inside a finalised snapshot so the exact PDF can be reconstructed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TemplateProvenance {
    Builtin { name: String, api_version: u32 },
    Custom { name: String, api_version: u32, source: String },
}

/// Immutable snapshot created by clicking Finalise.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Snapshot {
    pub id: Uuid,
    pub created_at: DateTime<Utc>,
    pub label: Option<String>,
    pub resume: crate::resolve::EffectiveResume,
    pub letter: crate::resolve::EffectiveLetter,
    pub resume_template: TemplateProvenance,
    pub letter_template: TemplateProvenance,
}

/// Full in-memory workspace state (single-owner inside the GUI process or tests).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Workspace {
    pub master: Master,
    pub pulses: BTreeMap<String, Pulse>,
    /// Keyed by `(pulse_name, job_handle)`.
    pub jobs: BTreeMap<(String, String), Job>,
    pub notes: BTreeMap<String, Note>,
}
