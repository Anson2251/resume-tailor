use crate::atomic::write_atomic;
use crate::error::StoreError;
use crate::workspace::WorkspaceStore;
use chrono::{DateTime, TimeZone, Utc};
use flate2::read::DeflateDecoder;
use resume_tailor_core::{
    compact_order, generate_slug_id, Columns, Contact, CustomItem, CustomSection, DateMode,
    Education, Experience, Flow, JdSource, JdSourceKind, Job, LayoutPatch, Letter,
    LetterStylePatch, Master, Note, PaperSize, Posting, Project, Pulse, Recipient, SectionId,
    SectionPatch, SectionProps, SkillGroup, Status, Tailoring, Workspace,
};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::io::Read;
use std::path::Path;

/// Summary of an imported legacy Vue/Electron `.zip` or `.json` archive.
#[derive(Debug, Clone)]
pub struct LegacyImportReport {
    pub pulse_name: String,
    pub job_count: usize,
    pub note_count: usize,
    pub attachment_count: usize,
}

/// Extracted attachment from `jd/<pdfRefId>` inside a legacy `.zip` archive.
#[derive(Debug, Clone)]
pub struct ImportedAttachment {
    pub pulse: String,
    pub handle: String,
    pub filename: String,
    pub bytes: Vec<u8>,
}

// ---------------------------------------------------------------------------
// Minimal ZIP reader (Store + Deflate via flate2, central-directory based)
// ---------------------------------------------------------------------------

const ZIP_LOCAL_SIG: u32 = 0x0403_4b50;
const ZIP_CD_SIG: u32 = 0x0201_4b50;
const ZIP_EOCD_SIG: u32 = 0x0605_4b50;

fn read_u16_le(buf: &[u8], off: usize) -> Option<u16> {
    let bytes: [u8; 2] = buf.get(off..off + 2)?.try_into().ok()?;
    Some(u16::from_le_bytes(bytes))
}

fn read_u32_le(buf: &[u8], off: usize) -> Option<u32> {
    let bytes: [u8; 4] = buf.get(off..off + 4)?.try_into().ok()?;
    Some(u32::from_le_bytes(bytes))
}

pub fn is_zip_bytes(data: &[u8]) -> bool {
    data.len() >= 4 && read_u32_le(data, 0) == Some(ZIP_LOCAL_SIG)
}

/// Read all file entries from a standard ZIP archive (supports Store and Deflate).
pub fn read_zip_entries(data: &[u8]) -> Result<BTreeMap<String, Vec<u8>>, StoreError> {
    if data.len() < 22 {
        return Err(StoreError::InvalidArchive("zip archive too short".into()));
    }
    // Locate End of Central Directory (EOCD) scanning backwards (max comment 65535 bytes).
    let min_pos = data.len().saturating_sub(22 + 65_535);
    let mut eocd_pos = None;
    for pos in (min_pos..=data.len() - 22).rev() {
        if read_u32_le(data, pos) == Some(ZIP_EOCD_SIG) {
            eocd_pos = Some(pos);
            break;
        }
    }
    let eocd = eocd_pos
        .ok_or_else(|| StoreError::InvalidArchive("zip EOCD signature not found".into()))?;

    let entry_count = read_u16_le(data, eocd + 10)
        .ok_or_else(|| StoreError::InvalidArchive("truncated zip EOCD".into()))?
        as usize;
    let cd_offset = read_u32_le(data, eocd + 16)
        .ok_or_else(|| StoreError::InvalidArchive("truncated zip EOCD offset".into()))?
        as usize;

    let mut entries = BTreeMap::new();
    let mut pos = cd_offset;

    for _ in 0..entry_count {
        if read_u32_le(data, pos) != Some(ZIP_CD_SIG) {
            return Err(StoreError::InvalidArchive(
                "invalid zip central directory header".into(),
            ));
        }
        let method = read_u16_le(data, pos + 10).unwrap_or(0);
        let comp_size = read_u32_le(data, pos + 20).unwrap_or(0) as usize;
        let name_len = read_u16_le(data, pos + 28).unwrap_or(0) as usize;
        let extra_len = read_u16_le(data, pos + 30).unwrap_or(0) as usize;
        let comment_len = read_u16_le(data, pos + 32).unwrap_or(0) as usize;
        let local_off = read_u32_le(data, pos + 42).unwrap_or(0) as usize;

        let name_bytes = data
            .get(pos + 46..pos + 46 + name_len)
            .ok_or_else(|| StoreError::InvalidArchive("truncated zip entry name".into()))?;
        let name = String::from_utf8_lossy(name_bytes).to_string();

        pos += 46 + name_len + extra_len + comment_len;

        if name.ends_with('/') {
            continue;
        }

        if read_u32_le(data, local_off) != Some(ZIP_LOCAL_SIG) {
            return Err(StoreError::InvalidArchive(
                "invalid zip local file header".into(),
            ));
        }
        let lh_name_len = read_u16_le(data, local_off + 26).unwrap_or(0) as usize;
        let lh_extra_len = read_u16_le(data, local_off + 28).unwrap_or(0) as usize;
        let data_start = local_off + 30 + lh_name_len + lh_extra_len;
        let comp_slice = data
            .get(data_start..data_start + comp_size)
            .ok_or_else(|| StoreError::InvalidArchive("truncated zip entry payload".into()))?;

        let raw = match method {
            0 => comp_slice.to_vec(),
            8 => {
                let mut decoder = DeflateDecoder::new(comp_slice);
                let mut out = Vec::new();
                decoder.read_to_end(&mut out).map_err(|e| {
                    StoreError::InvalidArchive(format!("zip deflate decode failed for {name}: {e}"))
                })?;
                out
            }
            other => {
                return Err(StoreError::InvalidArchive(format!(
                    "unsupported zip compression method {other} for {name}"
                )));
            }
        };
        entries.insert(name, raw);
    }

    Ok(entries)
}

// ---------------------------------------------------------------------------
// Markdown -> Typst markup converter for legacy rich-text fields
// ---------------------------------------------------------------------------

/// Convert lightweight Vue-app Markdown (`**bold**`, `*italic*`, `[label](url)`) to Typst markup,
/// escaping stray `$`, `@`, and `#` characters so imported text compiles cleanly.
pub fn markdown_to_typst(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 16);
    let chars: Vec<char> = input.chars().collect();
    let len = chars.len();
    let mut i = 0;

    while i < len {
        // Markdown link: [label](url)
        if chars[i] == '[' {
            if let Some((label, url, next_i)) = parse_md_link(&chars, i) {
                let escaped_url = url.replace('\\', "\\\\").replace('"', "\\\"");
                let converted_label = markdown_to_typst(&label);
                out.push_str(&format!("#link(\"{escaped_url}\")[{converted_label}]"));
                i = next_i;
                continue;
            }
        }

        // Markdown bold: **...** -> *...*
        if chars[i] == '*' && i + 1 < len && chars[i + 1] == '*' {
            if let Some(close) = find_double_star(&chars, i + 2) {
                let inner: String = chars[i + 2..close].iter().collect();
                out.push('*');
                out.push_str(&markdown_to_typst(&inner));
                out.push('*');
                i = close + 2;
                continue;
            }
        }

        // Markdown single-star italic: *...* -> _..._ (avoid bullet-start `* `)
        if chars[i] == '*'
            && i + 1 < len
            && chars[i + 1] != ' '
            && chars[i + 1] != '*'
        {
            if let Some(close) = find_single_star(&chars, i + 1) {
                let inner: String = chars[i + 1..close].iter().collect();
                out.push('_');
                out.push_str(&markdown_to_typst(&inner));
                out.push('_');
                i = close + 1;
                continue;
            }
        }

        // Escape stray Typst syntax triggers in prose
        match chars[i] {
            '$' => out.push_str("\\$"),
            '@' => out.push_str("\\@"),
            '#' => out.push_str("\\#"),
            '<' => out.push_str("\\<"),
            '>' => out.push_str("\\>"),
            c => out.push(c),
        }
        i += 1;
    }

    out
}

fn find_double_star(chars: &[char], start: usize) -> Option<usize> {
    let mut j = start;
    while j + 1 < chars.len() {
        if chars[j] == '\n' {
            return None;
        }
        if chars[j] == '*' && chars[j + 1] == '*' && j > start {
            return Some(j);
        }
        j += 1;
    }
    None
}

fn find_single_star(chars: &[char], start: usize) -> Option<usize> {
    let mut j = start;
    while j < chars.len() {
        if chars[j] == '\n' {
            return None;
        }
        if chars[j] == '*' && j > start && chars[j - 1] != ' ' {
            return Some(j);
        }
        j += 1;
    }
    None
}

fn parse_md_link(chars: &[char], start: usize) -> Option<(String, String, usize)> {
    let mut j = start + 1;
    while j < chars.len() && chars[j] != ']' && chars[j] != '\n' {
        j += 1;
    }
    if j >= chars.len() || chars[j] != ']' || j + 1 >= chars.len() || chars[j + 1] != '(' {
        return None;
    }
    let label: String = chars[start + 1..j].iter().collect();
    let mut k = j + 2;
    while k < chars.len() && chars[k] != ')' && chars[k] != '\n' {
        k += 1;
    }
    if k >= chars.len() || chars[k] != ')' {
        return None;
    }
    let url: String = chars[j + 2..k].iter().collect();
    if url.trim().is_empty() {
        return None;
    }
    Some((label, url, k + 1))
}

// ---------------------------------------------------------------------------
// Legacy Vue/Electron JSON schema (WorkspaceV3 + v1/v2 profiles fallback)
// ---------------------------------------------------------------------------

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct LegacyWorkspace {
    master: LegacyMaster,
    jobs: Vec<LegacyJob>,
    profiles: Vec<LegacyJob>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct LegacyMaster {
    contact: LegacyContact,
    experience: Vec<LegacyExperience>,
    projects: Vec<LegacyProject>,
    education: Vec<LegacyEducation>,
    skills: Vec<LegacySkillGroup>,
    custom_sections: Vec<LegacyCustomSection>,
    notes: Vec<LegacyNote>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct LegacyContact {
    full_name: String,
    email: String,
    phone: String,
    location: String,
    website: String,
    linkedin: String,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct LegacyExperience {
    id: String,
    role: String,
    company: String,
    location: String,
    start_date: String,
    end_date: String,
    current: bool,
    bullets: String,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct LegacyProject {
    id: String,
    name: String,
    link: String,
    tech: String,
    start_date: String,
    end_date: String,
    bullets: String,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct LegacyEducation {
    id: String,
    school: String,
    degree: String,
    field: String,
    start_date: String,
    end_date: String,
    gpa: String,
    details: String,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct LegacySkillGroup {
    id: String,
    category: String,
    items: String,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct LegacyCustomItem {
    id: String,
    heading: String,
    sub: String,
    dates: String,
    body: String,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct LegacyCustomSection {
    id: String,
    title: String,
    items: Vec<LegacyCustomItem>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct LegacyNote {
    id: String,
    title: String,
    body: String,
    updated_at: i64,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct LegacySectionEntry {
    id: String,
    title: String,
    visible: Option<bool>,
    direction: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct LegacyProfileView {
    experience: Vec<String>,
    projects: Vec<String>,
    education: Vec<String>,
    skills: Vec<String>,
    custom: BTreeMap<String, Vec<String>>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct LegacyCoverLetter {
    recipient_title: String,
    recipient_address: String,
    job_title: String,
    posting_number: String,
    show_re_line: Option<bool>,
    body: String,
    signoff: String,
    date_mode: String,
    date_custom: String,
    credential_line: String,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct LegacyJdSource {
    source_kind: String,
    filename: String,
    extracted_at: String,
    pdf_ref_id: String,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct LegacyJob {
    id: String,
    name: String,
    master: bool,
    kind: String,
    template: String,
    accent: String,
    columns: Option<u8>,
    density: Option<f32>,
    paper_size: Option<String>,
    font: Option<String>,
    title: String,
    summary: String,
    sections: Vec<LegacySectionEntry>,
    view: LegacyProfileView,
    overrides: BTreeMap<String, BTreeMap<String, serde_json::Value>>,
    company: String,
    job_title_target: String,
    job_description: String,
    job_url: String,
    letter: Option<LegacyCoverLetter>,
    letter_template: Option<String>,
    letter_accent: Option<String>,
    letter_font: Option<String>,
    letter_density: Option<f32>,
    letter_paper_size: Option<String>,
    jd_source: Option<LegacyJdSource>,
}

fn parse_paper(raw: Option<&str>) -> PaperSize {
    match raw.map(|s| s.to_ascii_lowercase()).as_deref() {
        Some("a4") => PaperSize::A4,
        _ => PaperSize::Letter,
    }
}

fn parse_columns(raw: Option<u8>) -> Columns {
    match raw {
        Some(2) => Columns::Two,
        _ => Columns::One,
    }
}

fn parse_flow(raw: Option<&str>) -> Flow {
    match raw {
        Some("row") => Flow::Row,
        _ => Flow::Col,
    }
}

fn map_legacy_field_key(key: &str) -> String {
    match key {
        "startDate" => "start_date".into(),
        "endDate" => "end_date".into(),
        other => other.to_string(),
    }
}

fn is_rich_field(key: &str) -> bool {
    matches!(key, "bullets" | "details" | "body" | "summary")
}

fn all_master_item_ids(master: &Master) -> Vec<(SectionId, Vec<String>)> {
    let mut out = vec![
        (
            SectionId::from("experience"),
            master.experience.iter().map(|i| i.id.clone()).collect(),
        ),
        (
            SectionId::from("projects"),
            master.projects.iter().map(|i| i.id.clone()).collect(),
        ),
        (
            SectionId::from("education"),
            master.education.iter().map(|i| i.id.clone()).collect(),
        ),
        (
            SectionId::from("skills"),
            master.skills.iter().map(|i| i.id.clone()).collect(),
        ),
    ];
    for cs in &master.custom_sections {
        out.push((
            cs.id.clone(),
            cs.items.iter().map(|i| i.id.clone()).collect(),
        ));
    }
    out
}

fn view_ids_for_section<'a>(view: &'a LegacyProfileView, sec_id: &SectionId) -> &'a [String] {
    match sec_id.0.as_str() {
        "experience" => &view.experience,
        "projects" => &view.projects,
        "education" => &view.education,
        "skills" => &view.skills,
        other => view.custom.get(other).map(Vec::as_slice).unwrap_or(&[]),
    }
}

/// Parse a legacy `.zip` archive (or bare legacy `.json`) into a Rust `Workspace` + extracted JD PDF attachments.
pub fn parse_legacy_archive(
    bytes: &[u8],
    pulse_name: &str,
) -> Result<(Workspace, Vec<ImportedAttachment>, LegacyImportReport), StoreError> {
    let (workspace_json, blobs): (Vec<u8>, BTreeMap<String, Vec<u8>>) = if is_zip_bytes(bytes) {
        let mut entries = read_zip_entries(bytes)?;
        let ws_raw = entries
            .remove("workspace.json")
            .ok_or_else(|| StoreError::InvalidArchive("zip missing workspace.json".into()))?;
        let mut blobs = BTreeMap::new();
        for (name, data) in entries {
            if let Some(rest) = name.strip_prefix("jd/") {
                if !rest.is_empty() {
                    blobs.insert(rest.to_string(), data);
                }
            }
        }
        (ws_raw, blobs)
    } else {
        (bytes.to_vec(), BTreeMap::new())
    };

    let legacy: LegacyWorkspace = serde_json::from_slice(&workspace_json)
        .map_err(|e| StoreError::InvalidArchive(format!("invalid workspace.json: {e}")))?;

    let mut ws = Workspace::default();

    // 1. Master content
    ws.master.contact = Contact {
        full_name: legacy.master.contact.full_name,
        email: legacy.master.contact.email,
        phone: legacy.master.contact.phone,
        location: legacy.master.contact.location,
        website: legacy.master.contact.website,
        linkedin: legacy.master.contact.linkedin,
        custom_fields: Vec::new(),
    };
    ws.master.experience = legacy
        .master
        .experience
        .into_iter()
        .map(|e| Experience {
            id: e.id,
            role: e.role,
            company: e.company,
            location: e.location,
            start_date: e.start_date,
            end_date: e.end_date,
            current: e.current,
            bullets: markdown_to_typst(&e.bullets),
        })
        .collect();
    ws.master.projects = legacy
        .master
        .projects
        .into_iter()
        .map(|p| Project {
            id: p.id,
            name: p.name,
            link: p.link,
            tech: p.tech,
            start_date: p.start_date,
            end_date: p.end_date,
            bullets: markdown_to_typst(&p.bullets),
        })
        .collect();
    ws.master.education = legacy
        .master
        .education
        .into_iter()
        .map(|e| Education {
            id: e.id,
            school: e.school,
            degree: e.degree,
            field: e.field,
            start_date: e.start_date,
            end_date: e.end_date,
            pursuing: false,
            gpa: e.gpa,
            details: markdown_to_typst(&e.details),
        })
        .collect();
    ws.master.skills = legacy
        .master
        .skills
        .into_iter()
        .map(|s| SkillGroup {
            id: s.id,
            category: s.category,
            items: s.items,
        })
        .collect();
    ws.master.custom_sections = legacy
        .master
        .custom_sections
        .into_iter()
        .map(|cs| CustomSection {
            id: SectionId(cs.id),
            title: cs.title,
            items: cs
                .items
                .into_iter()
                .map(|it| CustomItem {
                    id: it.id,
                    heading: it.heading,
                    sub: it.sub,
                    dates: it.dates,
                    body: markdown_to_typst(&it.body),
                })
                .collect(),
        })
        .collect();

    // 2. Shared notes
    let mut existing_notes = HashSet::new();
    for n in legacy.master.notes {
        let id = if n.id.trim().is_empty() {
            generate_slug_id(&n.title, &existing_notes)
        } else {
            generate_slug_id(&n.id, &existing_notes)
        };
        existing_notes.insert(id.clone());
        let updated_at = Utc
            .timestamp_millis_opt(n.updated_at)
            .single()
            .unwrap_or_else(Utc::now);
        ws.notes.insert(
            id.clone(),
            Note {
                id,
                title: n.title,
                body: n.body,
                updated_at,
            },
        );
    }

    let entries_raw = if !legacy.jobs.is_empty() {
        legacy.jobs
    } else {
        legacy.profiles
    };

    let (master_profiles, job_profiles): (Vec<LegacyJob>, Vec<LegacyJob>) = entries_raw
        .into_iter()
        .partition(|j| j.kind == "master" || j.master);

    // 3. Master layout & defaults from master profile
    let master_sections_ids = all_master_item_ids(&ws.master);
    if let Some(mp) = master_profiles.into_iter().next() {
        if !mp.title.trim().is_empty() {
            ws.master.default_title = mp.title;
        }
        if !mp.summary.trim().is_empty() {
            ws.master.default_summary = markdown_to_typst(&mp.summary);
        }
        if !mp.template.trim().is_empty() {
            ws.master.layout.template = mp.template;
        }
        if !mp.accent.trim().is_empty() {
            ws.master.layout.accent = mp.accent;
        }
        ws.master.layout.font = mp.font.filter(|f| !f.trim().is_empty());
        ws.master.layout.columns = parse_columns(mp.columns);
        if let Some(d) = mp.density {
            ws.master.layout.density = d;
        }
        ws.master.layout.paper = parse_paper(mp.paper_size.as_deref());

        if !mp.sections.is_empty() {
            ws.master.layout.section_order =
                mp.sections.iter().map(|s| SectionId(s.id.clone())).collect();
            for s in &mp.sections {
                ws.master.layout.section_settings.insert(
                    SectionId(s.id.clone()),
                    SectionProps {
                        title: if s.title.is_empty() {
                            None
                        } else {
                            Some(s.title.clone())
                        },
                        visible: s.visible.unwrap_or(true),
                        direction: parse_flow(s.direction.as_deref()),
                    },
                );
            }
        }

        for (sec_id, all_ids) in &master_sections_ids {
            let shown = view_ids_for_section(&mp.view, sec_id);
            if !shown.is_empty() {
                ws.master
                    .layout
                    .item_order
                    .insert(sec_id.clone(), shown.to_vec());
                let shown_set: HashSet<&str> = shown.iter().map(String::as_str).collect();
                let mut hidden_set = BTreeSet::new();
                for id in all_ids {
                    if !shown_set.contains(id.as_str()) {
                        hidden_set.insert(id.clone());
                    }
                }
                if !hidden_set.is_empty() {
                    ws.master.layout.hidden.insert(sec_id.clone(), hidden_set);
                }
            }
        }
    }

    // 4. Target pulse & jobs
    let pulse_name = pulse_name.trim().to_string();
    let pulse_name = if pulse_name.is_empty() {
        "Imported".to_string()
    } else {
        pulse_name
    };
    ws.pulses
        .insert(pulse_name.clone(), Pulse::new(pulse_name.clone()));

    let mut used_handles = HashSet::new();
    let mut attachments = Vec::new();

    for lj in job_profiles {
        let letter_ref = lj.letter.as_ref();
        let posting_number = letter_ref
            .map(|l| l.posting_number.trim().to_string())
            .filter(|s| !s.is_empty());
        let role = if !lj.job_title_target.trim().is_empty() {
            lj.job_title_target.trim().to_string()
        } else if let Some(l) = letter_ref.filter(|l| !l.job_title.trim().is_empty()) {
            l.job_title.trim().to_string()
        } else {
            lj.title.trim().to_string()
        };
        let company = lj.company.trim().to_string();

        let seed = if let Some(ref pid) = posting_number {
            pid.clone()
        } else if !company.is_empty() && !role.is_empty() {
            format!("{company}-{role}")
        } else if !lj.name.trim().is_empty() {
            lj.name.trim().to_string()
        } else {
            format!("job-{}", used_handles.len() + 1)
        };
        let handle = generate_slug_id(&seed, &used_handles);
        used_handles.insert(handle.clone());

        let recipient = letter_ref.and_then(|l| {
            if l.recipient_title.trim().is_empty() && l.recipient_address.trim().is_empty() {
                None
            } else {
                Some(Recipient {
                    name_or_title: l.recipient_title.clone(),
                    address: l.recipient_address.clone(),
                })
            }
        });

        let jd_source = lj.jd_source.as_ref().map(|js| {
            let source_kind = match js.source_kind.as_str() {
                "pasted" => JdSourceKind::Pasted,
                "import" => JdSourceKind::Import,
                _ => JdSourceKind::Pdf,
            };
            let extracted_at = DateTime::parse_from_rfc3339(&js.extracted_at)
                .map(|dt| dt.with_timezone(&Utc))
                .unwrap_or_else(|_| Utc::now());
            JdSource {
                source_kind,
                filename: js.filename.clone(),
                extracted_at,
            }
        });

        // Match JD PDF blob from zip (`jd/<pdfRefId>`)
        if let Some(ref js) = lj.jd_source {
            if !js.pdf_ref_id.is_empty() {
                if let Some(pdf_bytes) = blobs.get(&js.pdf_ref_id) {
                    let filename = if js.filename.trim().is_empty() {
                        format!("{}.pdf", js.pdf_ref_id)
                    } else {
                        Path::new(&js.filename)
                            .file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or("jd.pdf")
                            .to_string()
                    };
                    attachments.push(ImportedAttachment {
                        pulse: pulse_name.clone(),
                        handle: handle.clone(),
                        filename,
                        bytes: pdf_bytes.clone(),
                    });
                }
            }
        }

        let posting = Posting {
            company: company.clone(),
            role: role.clone(),
            board: None,
            posting_id: posting_number,
            url: if lj.job_url.trim().is_empty() {
                None
            } else {
                Some(lj.job_url.trim().to_string())
            },
            recipient,
            jd_source,
        };

        let mut job = Job::new(handle.clone(), posting);
        if !lj.name.trim().is_empty() {
            job.name = lj.name.trim().to_string();
        }
        job.status = Status::Draft;
        job.jd = lj.job_description;

        // Tailoring
        let converted_summary = markdown_to_typst(&lj.summary);
        job.tailoring = Tailoring {
            title: if lj.title.trim().is_empty() || lj.title == ws.master.default_title {
                None
            } else {
                Some(lj.title)
            },
            summary: if converted_summary.trim().is_empty()
                || converted_summary == ws.master.default_summary
            {
                None
            } else {
                Some(converted_summary)
            },
            credential_line: letter_ref
                .map(|l| l.credential_line.trim().to_string())
                .filter(|s| !s.is_empty()),
        };

        // Layout patch (diff against master)
        let mut lp = LayoutPatch::default();
        if !lj.template.trim().is_empty() && lj.template != ws.master.layout.template {
            lp.template = Some(lj.template);
        }
        if !lj.accent.trim().is_empty() && lj.accent != ws.master.layout.accent {
            lp.accent = Some(lj.accent);
        }
        let job_font = lj.font.filter(|f| !f.trim().is_empty());
        if job_font != ws.master.layout.font {
            lp.font = Some(job_font);
        }
        let job_cols = parse_columns(lj.columns);
        if job_cols != ws.master.layout.columns {
            lp.columns = Some(job_cols);
        }
        if let Some(d) = lj.density {
            if (d - ws.master.layout.density).abs() > 0.001 {
                lp.density = Some(d);
            }
        }
        if lj.paper_size.is_some() {
            let job_paper = parse_paper(lj.paper_size.as_deref());
            if job_paper != ws.master.layout.paper {
                lp.paper = Some(job_paper);
            }
        }

        if !lj.sections.is_empty() {
            let job_sec_order: Vec<SectionId> =
                lj.sections.iter().map(|s| SectionId(s.id.clone())).collect();
            if let Some(compacted) = compact_order(&job_sec_order, &ws.master.layout.section_order) {
                lp.section_order = Some(compacted);
            }
            for s in &lj.sections {
                let sec_key = SectionId(s.id.clone());
                let m_set = ws.master.layout.section_settings.get(&sec_key);
                let vis = s.visible.unwrap_or(true);
                let dir = parse_flow(s.direction.as_deref());
                let mut sp = SectionPatch::default();
                if m_set.map(|m| m.visible).unwrap_or(true) != vis {
                    sp.visible = Some(vis);
                }
                if m_set.map(|m| m.direction).unwrap_or(Flow::Col) != dir {
                    sp.direction = Some(dir);
                }
                if !s.title.is_empty()
                    && m_set.and_then(|m| m.title.as_deref()) != Some(s.title.as_str())
                {
                    sp.title = Some(Some(s.title.clone()));
                }
                if !sp.is_empty() {
                    lp.section_settings.insert(sec_key, sp);
                }
            }
        }

        // Per-section item ordering & visibility diffs
        for (sec_id, all_ids) in &master_sections_ids {
            let shown = view_ids_for_section(&lj.view, sec_id);
            let has_view = !shown.is_empty();
            if has_view {
                let base_order = ws
                    .master
                    .layout
                    .item_order
                    .get(sec_id)
                    .map(Vec::as_slice)
                    .unwrap_or(all_ids.as_slice());
                if let Some(compacted) = compact_order(shown, base_order) {
                    lp.item_order.insert(sec_id.clone(), compacted);
                }
                let shown_set: HashSet<&str> = shown.iter().map(String::as_str).collect();
                let master_hidden = ws.master.layout.hidden.get(sec_id);
                let mut sec_show = BTreeSet::new();
                let mut sec_hide = BTreeSet::new();
                for id in all_ids {
                    let hidden_in_master = master_hidden.is_some_and(|h| h.contains(id));
                    let shown_in_job = shown_set.contains(id.as_str());
                    if hidden_in_master && shown_in_job {
                        sec_show.insert(id.clone());
                    } else if !hidden_in_master && !shown_in_job {
                        sec_hide.insert(id.clone());
                    }
                }
                if !sec_show.is_empty() {
                    lp.show.insert(sec_id.clone(), sec_show);
                }
                if !sec_hide.is_empty() {
                    lp.hide.insert(sec_id.clone(), sec_hide);
                }
            }
        }
        job.layout = lp;

        // Per-item overrides (camelCase -> snake_case + Markdown -> Typst)
        for (item_id, fields) in lj.overrides {
            let mut patch: BTreeMap<String, String> = BTreeMap::new();
            for (k, v) in fields {
                let snake = map_legacy_field_key(&k);
                let val_str = match v {
                    serde_json::Value::String(s) => {
                        if is_rich_field(&snake) {
                            markdown_to_typst(&s)
                        } else {
                            s
                        }
                    }
                    serde_json::Value::Bool(b) => b.to_string(),
                    serde_json::Value::Number(n) => n.to_string(),
                    _ => continue,
                };
                patch.insert(snake, val_str);
            }
            if !patch.is_empty() {
                job.overrides.items.insert(item_id, patch);
            }
        }

        // Cover letter + independent letter style
        let mut lsp = LetterStylePatch::default();
        if let Some(t) = lj.letter_template.filter(|s| !s.trim().is_empty()) {
            lsp.template = Some(t);
        }
        if let Some(a) = lj.letter_accent.filter(|s| !s.trim().is_empty()) {
            lsp.accent = Some(a);
        }
        if let Some(f) = lj.letter_font {
            lsp.font = Some(if f.trim().is_empty() { None } else { Some(f) });
        }
        if let Some(d) = lj.letter_density {
            lsp.density = Some(d);
        }
        if lj.letter_paper_size.is_some() {
            lsp.paper = Some(parse_paper(lj.letter_paper_size.as_deref()));
        }

        if let Some(l) = lj.letter {
            let date = if l.date_mode == "custom" && !l.date_custom.trim().is_empty() {
                DateMode::Custom {
                    value: l.date_custom,
                }
            } else {
                DateMode::Auto
            };
            job.letter = Letter {
                body: markdown_to_typst(&l.body),
                signoff: if l.signoff.trim().is_empty() {
                    None
                } else {
                    Some(l.signoff)
                },
                date,
                show_re_line: l.show_re_line,
                style: lsp,
            };
        } else {
            job.letter.style = lsp;
        }

        ws.jobs.insert((pulse_name.clone(), handle), job);
    }

    let report = LegacyImportReport {
        pulse_name,
        job_count: ws.jobs.len(),
        note_count: ws.notes.len(),
        attachment_count: attachments.len(),
    };
    Ok((ws, attachments, report))
}

/// Import a legacy `.zip` or `.json` archive file, replacing `workspace` and persisting
/// all TOML/Markdown/Typst files and extracted JD PDF attachments via `store`.
pub fn import_legacy_archive_into_store(
    archive_path: &Path,
    store: &WorkspaceStore,
    pulse_name: &str,
) -> Result<(Workspace, LegacyImportReport), StoreError> {
    let bytes = std::fs::read(archive_path).map_err(|source| StoreError::Io {
        path: archive_path.to_path_buf(),
        source,
    })?;
    let (ws, attachments, report) = parse_legacy_archive(&bytes, pulse_name)?;
    store.save_workspace(&ws)?;
    for att in attachments {
        let dest = store
            .job_dir(&att.pulse, &att.handle)
            .join("attachments")
            .join(&att.filename);
        write_atomic(&dest, &att.bytes)?;
    }
    Ok((ws, report))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markdown_to_typst_converts_bold_italic_links_and_escapes() {
        let md = "- Cut latency by **45%** and saved $100k via [Rust](https://rust-lang.org)\n- Contact a@b.com for *fast* tools";
        let typ = markdown_to_typst(md);
        assert_eq!(
            typ,
            "- Cut latency by *45%* and saved \\$100k via #link(\"https://rust-lang.org\")[Rust]\n- Contact a\\@b.com for _fast_ tools"
        );
    }
}
