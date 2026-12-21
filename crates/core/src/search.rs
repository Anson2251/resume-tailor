use crate::ids::BuiltinSection;
use crate::model::{Job, Master, Pulse, Workspace};
use crate::resolve::{resolve_resume, EffectiveItem};
use std::ops::Range;

const EXCERPT_FULL_MAX_CHARS: usize = 280;
const EXCERPT_WINDOW_CHARS: usize = 260;
const EXCERPT_BEFORE_CHARS: usize = 90;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchDocKind {
    Profile,
    Note,
}

/// Destination opened when the user selects a search hit or a specific excerpt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SearchTarget {
    Master {
        section_id: Option<String>,
        item_id: Option<String>,
    },
    JobResume {
        pulse: String,
        handle: String,
        section_id: Option<String>,
        item_id: Option<String>,
    },
    JobLetter {
        pulse: String,
        handle: String,
    },
    JobJd {
        pulse: String,
        handle: String,
    },
    Note {
        id: String,
    },
}

/// One searchable field inside a document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchDocumentField {
    pub key: String,
    pub label: String,
    pub value: String,
    pub target: Option<SearchTarget>,
}

/// One flattened searchable document (a resume profile or a workspace note).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchDocument {
    pub kind: SearchDocKind,
    pub id: String,
    pub title: String,
    pub subtitle: String,
    pub default_target: SearchTarget,
    /// Structured metadata shown as labeled rows on profile cards; all non-empty entries appear.
    pub meta_fields: Vec<SearchDocumentField>,
    /// Long-form content fields; only matching entries appear as excerpt blocks.
    pub fields: Vec<SearchDocumentField>,
}

/// A structured metadata value (profile name, company, role, …) with optional highlight ranges.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MetaField {
    pub key: String,
    pub label: String,
    pub text: String,
    /// UTF-8 byte ranges into `text` for matched spans (empty when unmatched).
    pub highlights: Vec<Range<usize>>,
    pub match_count: usize,
}

/// A matching long-form content field rendered as a highlighted excerpt block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldHit {
    pub key: String,
    pub label: String,
    pub text: String,
    /// UTF-8 byte ranges into `text` for matched spans.
    pub highlights: Vec<Range<usize>>,
    pub match_count: usize,
    pub truncated_before: bool,
    pub truncated_after: bool,
    pub target: Option<SearchTarget>,
}

/// A document (profile or note) that matched the current query.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchHit {
    pub kind: SearchDocKind,
    pub id: String,
    pub title: String,
    pub subtitle: String,
    pub total_matches: usize,
    pub default_target: SearchTarget,
    pub meta: Vec<MetaField>,
    pub fields: Vec<FieldHit>,
}

/// Partitioned search results matching the legacy All / Profiles / Notes tabs.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WorkspaceSearchResult {
    pub all: Vec<SearchHit>,
    pub profiles: Vec<SearchHit>,
    pub notes: Vec<SearchHit>,
}

/// Lowercase query with all Unicode whitespace stripped.
pub fn normalize_query(query: &str) -> String {
    query
        .chars()
        .filter(|ch| !ch.is_whitespace())
        .flat_map(char::to_lowercase)
        .collect()
}

/// Normalized haystack (lowercased, whitespace stripped) plus a per-byte mapping
/// back to the original UTF-8 byte range `(orig_start, orig_end)`.
fn normalize_with_map(text: &str) -> (String, Vec<(usize, usize)>) {
    let mut norm = String::with_capacity(text.len());
    let mut map = Vec::with_capacity(text.len());
    for (byte_idx, ch) in text.char_indices() {
        if ch.is_whitespace() {
            continue;
        }
        let orig_end = byte_idx + ch.len_utf8();
        for lower in ch.to_lowercase() {
            let mut buf = [0u8; 4];
            let encoded = lower.encode_utf8(&mut buf);
            norm.push_str(encoded);
            for _ in 0..encoded.len() {
                map.push((byte_idx, orig_end));
            }
        }
    }
    (norm, map)
}

/// Find all non-overlapping match ranges (UTF-8 byte coords in `text`) for a normalized query.
pub fn find_ranges(text: &str, norm_query: &str) -> Vec<Range<usize>> {
    if norm_query.is_empty() || text.is_empty() {
        return Vec::new();
    }
    let (norm, map) = normalize_with_map(text);
    if norm.is_empty() {
        return Vec::new();
    }
    let qlen = norm_query.len();
    let mut ranges = Vec::new();
    let mut from = 0;
    while from + qlen <= norm.len() {
        let Some(rel) = norm[from..].find(norm_query) else {
            break;
        };
        let at = from + rel;
        let start = map[at].0;
        let end = map[at + qlen - 1].1;
        ranges.push(start..end);
        from = at + qlen;
    }
    ranges
}

fn byte_index_at_char(text: &str, char_idx: usize) -> usize {
    text.char_indices()
        .nth(char_idx)
        .map_or(text.len(), |(b, _)| b)
}

fn char_index_at_byte(text: &str, byte_idx: usize) -> usize {
    text[..byte_idx.min(text.len())].chars().count()
}

/// Build one excerpt (context window around the first hit) for a matching field value.
pub fn excerpt_for(text: &str, norm_query: &str) -> Option<FieldHit> {
    let ranges = find_ranges(text, norm_query);
    if ranges.is_empty() {
        return None;
    }
    let total_chars = text.chars().count();
    let (start_byte, end_byte) = if total_chars > EXCERPT_FULL_MAX_CHARS {
        let first_hit_char = char_index_at_byte(text, ranges[0].start);
        let mut start_char = first_hit_char.saturating_sub(EXCERPT_BEFORE_CHARS);
        if start_char + EXCERPT_WINDOW_CHARS > total_chars {
            start_char = total_chars.saturating_sub(EXCERPT_WINDOW_CHARS);
        }
        let end_char = (start_char + EXCERPT_WINDOW_CHARS).min(total_chars);
        (
            byte_index_at_char(text, start_char),
            byte_index_at_char(text, end_char),
        )
    } else {
        (0, text.len())
    };

    let excerpt = text[start_byte..end_byte].to_string();
    let highlights: Vec<Range<usize>> = ranges
        .iter()
        .filter(|r| r.end > start_byte && r.start < end_byte)
        .map(|r| {
            let s = r.start.max(start_byte) - start_byte;
            let e = r.end.min(end_byte) - start_byte;
            s..e
        })
        .filter(|r| r.start < r.end)
        .collect();

    Some(FieldHit {
        key: String::new(),
        label: String::new(),
        text: excerpt,
        highlights,
        match_count: ranges.len(),
        truncated_before: start_byte > 0,
        truncated_after: end_byte < text.len(),
        target: None,
    })
}

/// Search pre-built documents; hits are sorted by total matches descending, then title ascending.
pub fn search_documents(docs: &[SearchDocument], query: &str) -> Vec<SearchHit> {
    let nq = normalize_query(query);
    if nq.is_empty() {
        return Vec::new();
    }

    let mut hits = Vec::new();
    for doc in docs {
        let mut total = 0usize;
        let mut meta = Vec::new();
        for field in &doc.meta_fields {
            if field.value.trim().is_empty() {
                continue;
            }
            let ranges = find_ranges(&field.value, &nq);
            let count = ranges.len();
            total += count;
            meta.push(MetaField {
                key: field.key.clone(),
                label: field.label.clone(),
                text: field.value.clone(),
                highlights: ranges,
                match_count: count,
            });
        }

        let mut fields = Vec::new();
        for field in &doc.fields {
            if field.value.trim().is_empty() {
                continue;
            }
            let Some(mut excerpt) = excerpt_for(&field.value, &nq) else {
                continue;
            };
            total += excerpt.match_count;
            excerpt.key = field.key.clone();
            excerpt.label = field.label.clone();
            excerpt.target = field.target.clone();
            fields.push(excerpt);
        }

        if !fields.is_empty() || meta.iter().any(|m| m.match_count > 0) {
            fields.sort_by(|a, b| b.match_count.cmp(&a.match_count));
            hits.push(SearchHit {
                kind: doc.kind,
                id: doc.id.clone(),
                title: doc.title.clone(),
                subtitle: doc.subtitle.clone(),
                total_matches: total,
                default_target: doc.default_target.clone(),
                meta,
                fields,
            });
        }
    }

    hits.sort_by(|a, b| {
        b.total_matches
            .cmp(&a.total_matches)
            .then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase()))
    });
    hits
}

/// Partition document hits into `all`, `profiles`, and `notes`.
pub fn search_corpus(docs: &[SearchDocument], query: &str) -> WorkspaceSearchResult {
    let all = search_documents(docs, query);
    let profiles = all
        .iter()
        .filter(|h| h.kind == SearchDocKind::Profile)
        .cloned()
        .collect();
    let notes = all
        .iter()
        .filter(|h| h.kind == SearchDocKind::Note)
        .cloned()
        .collect();
    WorkspaceSearchResult {
        all,
        profiles,
        notes,
    }
}

fn push_non_empty(
    out: &mut Vec<SearchDocumentField>,
    key: impl Into<String>,
    label: impl Into<String>,
    value: impl Into<String>,
    target: Option<SearchTarget>,
) {
    let value = value.into();
    if !value.trim().is_empty() {
        out.push(SearchDocumentField {
            key: key.into(),
            label: label.into(),
            value,
            target,
        });
    }
}

fn join_non_empty<'a>(parts: impl IntoIterator<Item = &'a str>, sep: &str) -> String {
    parts
        .into_iter()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(sep)
}

fn item_field<'a>(item: &'a EffectiveItem, key: &str) -> &'a str {
    item.fields.get(key).map_or("", |a| a.value.as_str())
}

fn push_resume_fields(
    out: &mut Vec<SearchDocumentField>,
    master: &Master,
    pulse: Option<&Pulse>,
    job: Option<&Job>,
    make_target: &dyn Fn(Option<String>, Option<String>) -> SearchTarget,
    include_hidden: bool,
) {
    let eff = resolve_resume(master, pulse, job);
    let mut contact_parts: Vec<&str> = vec![
        &eff.contact.full_name,
        &eff.contact.email,
        &eff.contact.phone,
        &eff.contact.location,
        &eff.contact.website,
        &eff.contact.linkedin,
    ];
    for cf in &eff.contact.custom_fields {
        contact_parts.push(&cf.name);
        contact_parts.push(&cf.value);
    }
    let contact = join_non_empty(contact_parts, "\n");
    push_non_empty(
        out,
        "contact",
        "Contact",
        contact,
        Some(make_target(None, None)),
    );

    if !eff.summary.value.trim().is_empty() {
        push_non_empty(
            out,
            "summary",
            "Summary",
            eff.summary.value.clone(),
            Some(make_target(Some("summary".into()), None)),
        );
    }

    for section in &eff.sections {
        if !include_hidden && !section.visible.value {
            continue;
        }
        let sec_id = section.id.as_str().to_string();
        for item in &section.items {
            if !include_hidden && !item.visible {
                continue;
            }
            let item_id = item.id.as_str().to_string();
            let target = Some(make_target(Some(sec_id.clone()), Some(item_id.clone())));
            match section.id.as_builtin() {
                Some(BuiltinSection::Summary) => {}
                Some(BuiltinSection::Experience) => {
                    let role = item_field(item, "role");
                    let company = item_field(item, "company");
                    let dates = join_non_empty(
                        [item_field(item, "start_date"), item_field(item, "end_date")],
                        " – ",
                    );
                    let value = join_non_empty(
                        [
                            role,
                            company,
                            item_field(item, "location"),
                            &dates,
                            item_field(item, "bullets"),
                        ],
                        "\n",
                    );
                    let role_lbl = if role.trim().is_empty() { "Role" } else { role };
                    let co_lbl = if company.trim().is_empty() {
                        "Company"
                    } else {
                        company
                    };
                    push_non_empty(
                        out,
                        format!("exp:{item_id}"),
                        format!("Experience · {role_lbl} @ {co_lbl}"),
                        value,
                        target,
                    );
                }
                Some(BuiltinSection::Projects) => {
                    let name = item_field(item, "name");
                    let dates = join_non_empty(
                        [item_field(item, "start_date"), item_field(item, "end_date")],
                        " – ",
                    );
                    let value = join_non_empty(
                        [
                            name,
                            item_field(item, "link"),
                            item_field(item, "tech"),
                            &dates,
                            item_field(item, "bullets"),
                        ],
                        "\n",
                    );
                    let name_lbl = if name.trim().is_empty() {
                        "Untitled"
                    } else {
                        name
                    };
                    push_non_empty(
                        out,
                        format!("proj:{item_id}"),
                        format!("Project · {name_lbl}"),
                        value,
                        target,
                    );
                }
                Some(BuiltinSection::Education) => {
                    let school = item_field(item, "school");
                    let degree_field = join_non_empty(
                        [item_field(item, "degree"), item_field(item, "field")],
                        " · ",
                    );
                    let gpa_raw = item_field(item, "gpa").trim();
                    let gpa = if gpa_raw.is_empty() {
                        String::new()
                    } else {
                        format!("GPA {gpa_raw}")
                    };
                    let dates = join_non_empty(
                        [item_field(item, "start_date"), item_field(item, "end_date")],
                        " – ",
                    );
                    let value = join_non_empty(
                        [
                            school,
                            &degree_field,
                            &gpa,
                            &dates,
                            item_field(item, "details"),
                        ],
                        "\n",
                    );
                    let school_lbl = if school.trim().is_empty() {
                        "School"
                    } else {
                        school
                    };
                    push_non_empty(
                        out,
                        format!("edu:{item_id}"),
                        format!("Education · {school_lbl}"),
                        value,
                        target,
                    );
                }
                Some(BuiltinSection::Skills) => {
                    let cat = item_field(item, "category");
                    let items_str = item_field(item, "items");
                    let value = join_non_empty([cat, items_str], ": ");
                    let cat_lbl = if cat.trim().is_empty() { "Group" } else { cat };
                    push_non_empty(
                        out,
                        format!("skill:{item_id}"),
                        format!("Skills · {cat_lbl}"),
                        value,
                        target,
                    );
                }
                None => {
                    let heading = item_field(item, "heading");
                    let value = join_non_empty(
                        [
                            heading,
                            item_field(item, "sub"),
                            item_field(item, "dates"),
                            item_field(item, "body"),
                        ],
                        "\n",
                    );
                    let sec_lbl = if section.title.value.trim().is_empty() {
                        "Section"
                    } else {
                        section.title.value.as_str()
                    };
                    let head_lbl = if heading.trim().is_empty() {
                        "Item"
                    } else {
                        heading
                    };
                    push_non_empty(
                        out,
                        format!("custom:{item_id}"),
                        format!("{sec_lbl} · {head_lbl}"),
                        value,
                        target,
                    );
                }
            }
        }
    }
}

/// Convert the workspace's Master resume into a searchable document.
pub fn master_to_document(master: &Master) -> SearchDocument {
    let mut meta_fields = Vec::new();
    push_non_empty(&mut meta_fields, "name", "Profile name", "Master Resume", None);
    push_non_empty(
        &mut meta_fields,
        "headline",
        "Headline",
        master.default_title.clone(),
        None,
    );

    let mut fields = Vec::new();
    push_resume_fields(
        &mut fields,
        master,
        None,
        None,
        &|section_id, item_id| SearchTarget::Master {
            section_id,
            item_id,
        },
        true,
    );

    SearchDocument {
        kind: SearchDocKind::Profile,
        id: "master".into(),
        title: "Master Resume".into(),
        subtitle: "Master profile · shared content".into(),
        default_target: SearchTarget::Master {
            section_id: None,
            item_id: None,
        },
        meta_fields,
        fields,
    }
}

/// Flatten one job (metadata + JD + cover letter + tailored visible resume content) into a search document.
pub fn job_to_document(
    pulse_name: &str,
    job: &Job,
    master: &Master,
    pulse: Option<&Pulse>,
) -> SearchDocument {
    let title = if !job.posting.company.trim().is_empty() {
        let role = if !job.posting.role.trim().is_empty() {
            job.posting.role.trim()
        } else {
            job.name.trim()
        };
        format!("{} — {}", job.posting.company.trim(), role)
    } else if !job.name.trim().is_empty() {
        job.name.trim().to_string()
    } else {
        job.handle.clone()
    };
    let subtitle = format!("Job profile · {pulse_name}");
    let default_target = SearchTarget::JobResume {
        pulse: pulse_name.to_string(),
        handle: job.handle.clone(),
        section_id: None,
        item_id: None,
    };

    let mut meta_fields = Vec::new();
    push_non_empty(&mut meta_fields, "name", "Profile name", &job.name, None);
    push_non_empty(&mut meta_fields, "pulse", "Pulse", pulse_name, None);
    push_non_empty(
        &mut meta_fields,
        "company",
        "Company",
        &job.posting.company,
        None,
    );
    push_non_empty(
        &mut meta_fields,
        "role",
        "Target role",
        &job.posting.role,
        None,
    );
    if let Some(headline) = &job.tailoring.title {
        push_non_empty(&mut meta_fields, "headline", "Headline", headline, None);
    } else {
        push_non_empty(
            &mut meta_fields,
            "headline",
            "Headline",
            &master.default_title,
            None,
        );
    }
    if let Some(pid) = &job.posting.posting_id {
        push_non_empty(&mut meta_fields, "postingId", "Posting ID", pid, None);
    }
    if let Some(board) = &job.posting.board {
        push_non_empty(&mut meta_fields, "board", "Board", board, None);
    }

    let mut fields = Vec::new();
    let jd_target = Some(SearchTarget::JobJd {
        pulse: pulse_name.to_string(),
        handle: job.handle.clone(),
    });
    let letter_target = Some(SearchTarget::JobLetter {
        pulse: pulse_name.to_string(),
        handle: job.handle.clone(),
    });

    push_non_empty(&mut fields, "jd", "Job description", &job.jd, jd_target.clone());
    if let Some(url) = &job.posting.url {
        push_non_empty(&mut fields, "url", "Job URL", url, jd_target);
    }

    push_non_empty(
        &mut fields,
        "letterBody",
        "Cover letter",
        &job.letter.body,
        letter_target.clone(),
    );
    let recipient_header = job
        .posting
        .recipient
        .as_ref()
        .map(|r| join_non_empty([r.name_or_title.as_str(), r.address.as_str()], "\n"))
        .unwrap_or_default();
    let posting_id_str = job.posting.posting_id.as_deref().unwrap_or("");
    let letter_header = join_non_empty(
        [
            recipient_header.as_str(),
            job.posting.role.as_str(),
            posting_id_str,
        ],
        "\n",
    );
    push_non_empty(
        &mut fields,
        "letterHeader",
        "Letter header",
        letter_header,
        letter_target.clone(),
    );
    let letter_signoff = join_non_empty(
        [
            job.letter.signoff.as_deref().unwrap_or(""),
            job.tailoring.credential_line.as_deref().unwrap_or(""),
        ],
        "\n",
    );
    push_non_empty(
        &mut fields,
        "letterSignoff",
        "Letter sign-off",
        letter_signoff,
        letter_target,
    );

    let pulse_owned = pulse_name.to_string();
    let handle_owned = job.handle.clone();
    push_resume_fields(
        &mut fields,
        master,
        pulse,
        Some(job),
        &|section_id, item_id| SearchTarget::JobResume {
            pulse: pulse_owned.clone(),
            handle: handle_owned.clone(),
            section_id,
            item_id,
        },
        false,
    );

    SearchDocument {
        kind: SearchDocKind::Profile,
        id: format!("{pulse_name}/{}", job.handle),
        title,
        subtitle,
        default_target,
        meta_fields,
        fields,
    }
}

/// Build the full searchable corpus for a workspace: Master + all Jobs + all Notes.
pub fn collect_search_documents(workspace: &Workspace) -> Vec<SearchDocument> {
    let mut docs = Vec::with_capacity(1 + workspace.jobs.len() + workspace.notes.len());
    docs.push(master_to_document(&workspace.master));

    for ((pulse_name, _handle), job) in &workspace.jobs {
        let pulse = workspace.pulses.get(pulse_name);
        docs.push(job_to_document(pulse_name, job, &workspace.master, pulse));
    }

    for note in workspace.notes.values() {
        let mut fields = Vec::new();
        let target = Some(SearchTarget::Note {
            id: note.id.clone(),
        });
        push_non_empty(&mut fields, "title", "Title", &note.title, target.clone());
        push_non_empty(&mut fields, "body", "Body", &note.body, target);
        if fields.is_empty() {
            continue;
        }
        let title = if note.title.trim().is_empty() {
            "Untitled note".to_string()
        } else {
            note.title.trim().to_string()
        };
        docs.push(SearchDocument {
            kind: SearchDocKind::Note,
            id: note.id.clone(),
            title,
            subtitle: "Shared note".into(),
            default_target: SearchTarget::Note {
                id: note.id.clone(),
            },
            meta_fields: Vec::new(),
            fields,
        });
    }

    docs
}

/// Search across Master, job profiles, and shared notes (case- and whitespace-insensitive).
pub fn search_workspace(workspace: &Workspace, query: &str) -> WorkspaceSearchResult {
    let docs = collect_search_documents(workspace);
    search_corpus(&docs, query)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Experience, Note, Posting};
    use chrono::Utc;

    #[test]
    fn normalize_query_ignores_case_and_whitespace() {
        assert_eq!(normalize_query("  FrontEnd  Engineer "), "frontendengineer");
        assert_eq!(normalize_query("RUST\n\t2024"), "rust2024");
        assert_eq!(normalize_query("   "), "");
    }

    #[test]
    fn find_ranges_matches_across_whitespace_and_case() {
        let haystack = "Senior Frontend Engineer";
        let ranges = find_ranges(haystack, &normalize_query("frontendengineer"));
        assert_eq!(ranges.len(), 1);
        assert_eq!(&haystack[ranges[0].clone()], "Frontend Engineer");

        assert_eq!(find_ranges("Vue 3 and VUE", &normalize_query("vue")).len(), 2);

        let spaced = "a  b\tc\nd";
        let r = find_ranges(spaced, &normalize_query("abcd"));
        assert_eq!(r, vec![0..8]);

        assert!(find_ranges("hello", "").is_empty());
        assert!(find_ranges("hello", &normalize_query("   ")).is_empty());
    }

    #[test]
    fn find_ranges_handles_unicode_safely() {
        let text = "Développeur  Rust — Montréal · café";
        let ranges = find_ranges(text, &normalize_query("montréal"));
        assert_eq!(ranges.len(), 1);
        assert_eq!(&text[ranges[0].clone()], "Montréal");
        for r in &ranges {
            assert!(text.is_char_boundary(r.start));
            assert!(text.is_char_boundary(r.end));
        }

        let wide = "İstanbul city";
        let r2 = find_ranges(wide, &normalize_query("istanbul"));
        assert!(r2.iter().all(|r| wide.is_char_boundary(r.start) && wide.is_char_boundary(r.end)));
    }

    #[test]
    fn excerpt_for_highlights_short_and_windows_long_text() {
        let short = "Vue and React, Vue again";
        let hit = excerpt_for(short, &normalize_query("vue")).unwrap();
        assert_eq!(hit.match_count, 2);
        assert_eq!(hit.text, short);
        assert!(!hit.truncated_before);
        assert!(!hit.truncated_after);
        let matched: Vec<&str> = hit
            .highlights
            .iter()
            .map(|r| &hit.text[r.clone()])
            .collect();
        assert_eq!(matched, vec!["Vue", "Vue"]);

        let long = format!("{}needle{}", "x ".repeat(200), " y".repeat(200));
        let long_hit = excerpt_for(&long, &normalize_query("needle")).unwrap();
        assert_eq!(long_hit.match_count, 1);
        assert!(long_hit.truncated_before);
        assert!(long_hit.truncated_after);
        assert!(long_hit.text.contains("needle"));
        assert_eq!(&long_hit.text[long_hit.highlights[0].clone()], "needle");
    }

    #[test]
    fn search_documents_sorts_by_matches_and_separates_meta() {
        let docs = vec![
            SearchDocument {
                kind: SearchDocKind::Note,
                id: "once".into(),
                title: "b".into(),
                subtitle: String::new(),
                default_target: SearchTarget::Note { id: "once".into() },
                meta_fields: Vec::new(),
                fields: vec![SearchDocumentField {
                    key: "body".into(),
                    label: "Body".into(),
                    value: "rust here".into(),
                    target: None,
                }],
            },
            SearchDocument {
                kind: SearchDocKind::Note,
                id: "twice".into(),
                title: "a".into(),
                subtitle: String::new(),
                default_target: SearchTarget::Note { id: "twice".into() },
                meta_fields: Vec::new(),
                fields: vec![SearchDocumentField {
                    key: "body".into(),
                    label: "Body".into(),
                    value: "rust and rust".into(),
                    target: None,
                }],
            },
        ];
        let hits = search_documents(&docs, "rust");
        let ids: Vec<&str> = hits.iter().map(|h| h.id.as_str()).collect();
        assert_eq!(ids, vec!["twice", "once"]);

        let profile_docs = vec![SearchDocument {
            kind: SearchDocKind::Profile,
            id: "p1".into(),
            title: "Acme Corp — Frontend Engineer".into(),
            subtitle: "Job profile".into(),
            default_target: SearchTarget::JobResume {
                pulse: "Cycle 1".into(),
                handle: "acme".into(),
                section_id: None,
                item_id: None,
            },
            meta_fields: vec![
                SearchDocumentField {
                    key: "company".into(),
                    label: "Company".into(),
                    value: "Acme Corp".into(),
                    target: None,
                },
                SearchDocumentField {
                    key: "role".into(),
                    label: "Target role".into(),
                    value: "Frontend Engineer".into(),
                    target: None,
                },
            ],
            fields: vec![SearchDocumentField {
                key: "summary".into(),
                label: "Summary".into(),
                value: "Built dashboards".into(),
                target: None,
            }],
        }];
        let p_hits = search_documents(&profile_docs, "acme");
        assert_eq!(p_hits.len(), 1);
        assert!(p_hits[0].fields.is_empty());
        assert_eq!(p_hits[0].meta.len(), 2);
        assert_eq!(p_hits[0].meta[0].match_count, 1);
        assert_eq!(
            &p_hits[0].meta[0].text[p_hits[0].meta[0].highlights[0].clone()],
            "Acme"
        );
        assert_eq!(p_hits[0].meta[1].match_count, 0);
        assert!(p_hits[0].meta[1].highlights.is_empty());
    }

    #[test]
    fn search_workspace_finds_master_jobs_and_notes() {
        let mut ws = Workspace::default();
        ws.master.experience.push(Experience {
            id: "exp-1".into(),
            role: "Systems Engineer".into(),
            company: "CoreLabs".into(),
            location: "Remote".into(),
            start_date: "2022".into(),
            end_date: "Present".into(),
            current: true,
            bullets: "- Built low-latency GPUI tools in Rust".into(),
        });
        ws.pulses
            .insert("Cycle 1".into(), Pulse::new("Cycle 1"));

        let mut job = Job::new(
            "acme",
            Posting {
                company: "Acme Corp".into(),
                role: "Rust Engineer".into(),
                ..Posting::default()
            },
        );
        job.jd = "Looking for GPUI desktop experience.".into();
        ws.jobs.insert(("Cycle 1".into(), "acme".into()), job);

        ws.notes.insert(
            "n1".into(),
            Note {
                id: "n1".into(),
                title: "UI Notes".into(),
                body: "GPUI command palette notes".into(),
                updated_at: Utc::now(),
            },
        );
        ws.notes.insert(
            "n2".into(),
            Note {
                id: "n2".into(),
                title: "Other".into(),
                body: "Nothing relevant".into(),
                updated_at: Utc::now(),
            },
        );

        let res = search_workspace(&ws, "gpui");
        assert!(res.profiles.iter().any(|p| p.id == "master"));
        assert!(res.profiles.iter().any(|p| p.id == "Cycle 1/acme"));
        assert_eq!(res.notes.len(), 1);
        assert_eq!(res.notes[0].id, "n1");
    }

    #[test]
    fn job_search_skips_hidden_items_but_master_includes_them() {
        let mut ws = Workspace::default();
        let hidden_id = "exp-hidden".to_string();
        ws.master.experience.push(Experience {
            id: hidden_id.clone(),
            role: "Secret Role".into(),
            company: "Stealth".into(),
            location: String::new(),
            start_date: String::new(),
            end_date: String::new(),
            current: false,
            bullets: "- Worked on ZorkEngine".into(),
        });
        ws.pulses.insert("C1".into(), Pulse::new("C1"));
        let mut job = Job::new(
            "visible-only",
            Posting {
                company: "Visible Co".into(),
                role: "Dev".into(),
                ..Posting::default()
            },
        );
        job.layout
            .hide
            .entry(crate::ids::SectionId::builtin(BuiltinSection::Experience))
            .or_default()
            .insert(hidden_id);
        ws.jobs.insert(("C1".into(), "visible-only".into()), job);

        let res = search_workspace(&ws, "zorkengine");
        assert!(res.profiles.iter().any(|p| p.id == "master"));
        assert!(!res.profiles.iter().any(|p| p.id == "C1/visible-only"));
    }
}
