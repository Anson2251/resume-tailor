use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fmt;

/// Stable short identifier for a content item inside Master (e.g. `acme-backend-intern`).
pub type ItemId = String;

/// Built-in or user-created section identifier.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BuiltinSection {
    Summary,
    Education,
    Experience,
    Projects,
    Skills,
}

impl BuiltinSection {
    pub const ALL: [BuiltinSection; 5] = [
        BuiltinSection::Summary,
        BuiltinSection::Education,
        BuiltinSection::Experience,
        BuiltinSection::Projects,
        BuiltinSection::Skills,
    ];

    pub fn as_str(&self) -> &'static str {
        match self {
            BuiltinSection::Summary => "summary",
            BuiltinSection::Education => "education",
            BuiltinSection::Experience => "experience",
            BuiltinSection::Projects => "projects",
            BuiltinSection::Skills => "skills",
        }
    }

    pub fn default_title(&self) -> &'static str {
        match self {
            BuiltinSection::Summary => "Summary",
            BuiltinSection::Education => "Education",
            BuiltinSection::Experience => "Experience",
            BuiltinSection::Projects => "Projects",
            BuiltinSection::Skills => "Skills",
        }
    }
}

/// Section ID serialized as a plain string (`"experience"`, `"education"`, or custom id).
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SectionId(pub String);

impl SectionId {
    pub fn builtin(s: BuiltinSection) -> Self {
        Self(s.as_str().to_string())
    }

    pub fn custom(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn as_builtin(&self) -> Option<BuiltinSection> {
        match self.0.as_str() {
            "summary" => Some(BuiltinSection::Summary),
            "education" => Some(BuiltinSection::Education),
            "experience" => Some(BuiltinSection::Experience),
            "projects" => Some(BuiltinSection::Projects),
            "skills" => Some(BuiltinSection::Skills),
            _ => None,
        }
    }
}

impl fmt::Display for SectionId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl From<BuiltinSection> for SectionId {
    fn from(s: BuiltinSection) -> Self {
        Self::builtin(s)
    }
}

impl From<&str> for SectionId {
    fn from(s: &str) -> Self {
        Self(s.to_string())
    }
}

/// Explicit target scope for writes (no implicit "active job").
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Scope {
    Master,
    Pulse { pulse: String },
    Job { pulse: String, handle: String },
}

/// Generate a collision-free, agent-friendly slug ID from a human label.
pub fn generate_slug_id(hint: &str, existing: &HashSet<String>) -> String {
    let base: String = hint
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect::<String>()
        .split('-')
        .filter(|s| !s.is_empty())
        .take(4)
        .collect::<Vec<_>>()
        .join("-");

    let base = if base.is_empty() {
        "item".to_string()
    } else {
        base
    };

    if !existing.contains(&base) {
        return base;
    }

    for n in 2u32.. {
        let candidate = format!("{base}-{n}");
        if !existing.contains(&candidate) {
            return candidate;
        }
    }
    unreachable!()
}
