use rmcp::model::{Resource, Skill, SkillFrontmatter, SkillResource, SkillResources};
use std::sync::OnceLock;

/// A bundled Resume Tailor guidance manual (parsed from Markdown with YAML frontmatter).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Manual {
    pub name: String,
    pub description: String,
    pub body: String,
    /// Full normalized Markdown document including YAML frontmatter (served as `SKILL.md`).
    pub raw: String,
    pub chars: usize,
}

impl Manual {
    /// Canonical SEP-2640 resource URI for this skill's `SKILL.md`.
    pub fn skill_uri(&self) -> String {
        format!("skill://{}/SKILL.md", self.name)
    }

    /// Build a validated SEP-2640 [`Skill`] manifest with SHA-256 digest and byte size.
    pub fn to_skill(&self) -> Skill {
        let uri = self.skill_uri();
        let file = SkillResource::from_bytes(uri.clone(), self.raw.as_bytes());
        Skill::new(
            uri,
            SkillFrontmatter::new(self.name.clone(), self.description.clone()),
            SkillResources::Files(vec![file]),
        )
    }

    /// Build the MCP [`Resource`] entry corresponding to this skill's `SKILL.md`.
    pub fn to_resource(&self) -> Resource {
        let mut res = Resource::new(self.skill_uri(), self.name.clone());
        res.title = Some(self.name.clone());
        res.description = Some(self.description.clone());
        res.mime_type = Some("text/markdown".to_string());
        res.size = Some(self.raw.len() as u64);
        res
    }
}

const RAW_MANUALS: &[&str] = &[
    include_str!("../manuals/cover-letter.md"),
    include_str!("../manuals/resume-tailor.md"),
    include_str!("../manuals/skill-brainstorm.md"),
    include_str!("../manuals/answer-sheet.md"),
    include_str!("../manuals/writing-skill.md"),
];

/// Minimal frontmatter parser (no external dependency): expects
/// `---\nname: ...\ndescription: ...\n---\n<body>`.
/// The `description` field may span multiple indented continuation lines.
pub fn parse_manual(raw: &str) -> Manual {
    let normalized = raw.replace("\r\n", "\n");
    let Some(rest) = normalized.strip_prefix("---\n") else {
        let body = normalized.trim().to_string();
        let chars = body.chars().count();
        return Manual {
            name: String::new(),
            description: String::new(),
            body,
            raw: normalized,
            chars,
        };
    };

    let Some(end_idx) = rest.find("\n---") else {
        let body = normalized.trim().to_string();
        let chars = body.chars().count();
        return Manual {
            name: String::new(),
            description: String::new(),
            body,
            raw: normalized,
            chars,
        };
    };

    let header = &rest[..end_idx];
    let after_fence = &rest[end_idx + 4..];
    let body_raw = after_fence.strip_prefix('\n').unwrap_or(after_fence);

    let mut name = String::new();
    let mut desc_lines: Vec<String> = Vec::new();
    let mut in_desc = false;

    for line in header.lines() {
        if let Some(val) = line.strip_prefix("name:") {
            name = val.trim().to_string();
            in_desc = false;
            continue;
        }
        if let Some(val) = line.strip_prefix("description:") {
            let trimmed = val.trim();
            if !trimmed.is_empty() {
                desc_lines.push(trimmed.to_string());
            }
            in_desc = true;
            continue;
        }
        if in_desc && (line.starts_with(' ') || line.starts_with('\t')) && !line.trim().is_empty() {
            desc_lines.push(line.trim().to_string());
            continue;
        }
        in_desc = false;
    }

    let body = body_raw.trim().to_string();
    let chars = body.chars().count();
    Manual {
        name,
        description: desc_lines.join(" "),
        body,
        raw: normalized,
        chars,
    }
}

/// All bundled manuals in deterministic order.
pub fn manuals() -> &'static [Manual] {
    static CACHE: OnceLock<Vec<Manual>> = OnceLock::new();
    CACHE.get_or_init(|| RAW_MANUALS.iter().map(|raw| parse_manual(raw)).collect())
}

/// Exact-name lookup (trimmed); returns `None` for empty or unknown names.
pub fn get_manual(name: &str) -> Option<&'static Manual> {
    let clean = name.trim();
    if clean.is_empty() {
        return None;
    }
    manuals().iter().find(|m| m.name == clean)
}

/// Lookup a bundled manual by its SEP-2640 `skill://<name>/SKILL.md` URI.
pub fn get_manual_by_skill_uri(uri: &str) -> Option<&'static Manual> {
    let clean = uri.trim();
    manuals().iter().find(|m| m.skill_uri() == clean)
}

/// Compact `name: description` bullet list suitable for MCP server instructions.
pub fn manual_index() -> String {
    manuals()
        .iter()
        .map(|m| format!("- {}: {}", m.name, m.description))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Comma-separated list of available manual names for error messages.
pub fn available_manual_names() -> String {
    manuals()
        .iter()
        .map(|m| m.name.as_str())
        .collect::<Vec<_>>()
        .join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_bundled_manuals_parse_with_non_empty_metadata_and_body() {
        let all = manuals();
        assert_eq!(all.len(), 5);
        let expected = [
            "cover-letter-writer",
            "resume-tailor-system",
            "skill-brainstorm",
            "resume-answer-sheet",
            "humanizer",
        ];
        for name in expected {
            let m = get_manual(name).unwrap_or_else(|| panic!("missing manual: {name}"));
            assert_eq!(m.name, name);
            assert!(!m.description.is_empty(), "empty description for {name}");
            assert!(!m.body.is_empty(), "empty body for {name}");
            assert_eq!(m.chars, m.body.chars().count());
        }
    }

    #[test]
    fn get_manual_trims_whitespace_and_rejects_unknown() {
        assert_eq!(
            get_manual("  humanizer \n").map(|m| m.name.as_str()),
            Some("humanizer")
        );
        assert!(get_manual("").is_none());
        assert!(get_manual("   ").is_none());
        assert!(get_manual("nonexistent-manual").is_none());
    }

    #[test]
    fn parse_manual_handles_multiline_description_and_crlf() {
        let raw = "---\r\nname: demo\r\ndescription: Line one.\r\n  Line two.\r\n---\r\n# Hello\r\nBody";
        let m = parse_manual(raw);
        assert_eq!(m.name, "demo");
        assert_eq!(m.description, "Line one. Line two.");
        assert_eq!(m.body, "# Hello\nBody");
        assert_eq!(m.chars, "# Hello\nBody".chars().count());
    }

    #[test]
    fn manual_index_lists_every_manual() {
        let idx = manual_index();
        for m in manuals() {
            assert!(idx.contains(&format!("- {}: ", m.name)));
        }
    }

    #[test]
    fn all_bundled_manuals_convert_to_valid_sep_2640_skills() {
        for m in manuals() {
            let skill = m.to_skill();
            assert_eq!(skill.uri, format!("skill://{}/SKILL.md", m.name));
            skill
                .validate()
                .unwrap_or_else(|e| panic!("invalid skill {}: {e:?}", m.name));
            assert_eq!(
                get_manual_by_skill_uri(&skill.uri).map(|x| x.name.as_str()),
                Some(m.name.as_str())
            );
            let res = m.to_resource();
            assert_eq!(res.uri, skill.uri);
            assert_eq!(res.mime_type.as_deref(), Some("text/markdown"));
        }
        assert!(get_manual_by_skill_uri("skill://nonexistent/SKILL.md").is_none());
    }
}
