use std::sync::OnceLock;

/// A bundled Resume Tailor guidance manual (parsed from Markdown with YAML frontmatter).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Manual {
    pub name: String,
    pub description: String,
    pub body: String,
    pub chars: usize,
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
}
