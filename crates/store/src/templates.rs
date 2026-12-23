use crate::atomic::write_atomic;
use crate::error::StoreError;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TemplateKind {
    Resume,
    Letter,
    Additional,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TemplateMeta {
    pub id: String,
    pub name: String,
    pub kind: TemplateKind,
    pub api_version: u32,
    pub description: String,
    pub builtin: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredTemplate {
    pub meta: TemplateMeta,
    pub source: String,
}

/// App-level user template directory (`~/.config/resume-tailor/templates/*.typ`).
#[derive(Debug, Clone)]
pub struct TemplateStore {
    dir: PathBuf,
}

impl TemplateStore {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// List all user-defined `.typ` templates in the app-level templates directory.
    pub fn list(&self) -> Result<Vec<TemplateMeta>, StoreError> {
        let mut list = Vec::new();
        if !self.dir.is_dir() {
            return Ok(list);
        }
        for entry in fs::read_dir(&self.dir).map_err(|source| StoreError::Io {
            path: self.dir.clone(),
            source,
        })? {
            let entry = entry.map_err(|source| StoreError::Io {
                path: self.dir.clone(),
                source,
            })?;
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("typ") {
                continue;
            }
            let Some(id) = path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            let source = fs::read_to_string(&path).map_err(|source| StoreError::Io {
                path: path.clone(),
                source,
            })?;
            list.push(parse_template_header(id, &source, false));
        }
        list.sort_by(|a, b| a.id.cmp(&b.id));
        Ok(list)
    }

    pub fn get(&self, id: &str) -> Result<StoredTemplate, StoreError> {
        validate_template_id(id)?;
        let path = self.dir.join(format!("{id}.typ"));
        if !path.exists() {
            return Err(StoreError::TemplateNotFound(id.to_string()));
        }
        let source = fs::read_to_string(&path).map_err(|source| StoreError::Io {
            path: path.clone(),
            source,
        })?;
        let meta = parse_template_header(id, &source, false);
        Ok(StoredTemplate { meta, source })
    }

    pub fn save(&self, id: &str, source: &str) -> Result<TemplateMeta, StoreError> {
        validate_template_id(id)?;
        let path = self.dir.join(format!("{id}.typ"));
        write_atomic(&path, source.as_bytes())?;
        Ok(parse_template_header(id, source, false))
    }

    pub fn delete(&self, id: &str) -> Result<(), StoreError> {
        validate_template_id(id)?;
        let path = self.dir.join(format!("{id}.typ"));
        if !path.exists() {
            return Err(StoreError::TemplateNotFound(id.to_string()));
        }
        fs::remove_file(&path).map_err(|source| StoreError::Io { path, source })
    }
}

fn validate_template_id(id: &str) -> Result<(), StoreError> {
    if id.is_empty()
        || !id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err(StoreError::InvalidTemplateName(id.to_string()));
    }
    Ok(())
}

/// Parse leading `// @key: value` metadata comments from a `.typ` template file.
pub fn parse_template_header(id: &str, source: &str, builtin: bool) -> TemplateMeta {
    let mut name = id.to_string();
    let mut kind = TemplateKind::Resume;
    let mut api_version = 1u32;
    let mut description = String::new();

    for line in source.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Some(comment) = trimmed.strip_prefix("//") else {
            break;
        };
        let comment = comment.trim();
        if let Some(rest) = comment.strip_prefix('@') {
            if let Some((k, v)) = rest.split_once(':') {
                let v = v.trim();
                match k.trim() {
                    "name" if !v.is_empty() => name = v.to_string(),
                    "kind" => {
                        if v.eq_ignore_ascii_case("letter") {
                            kind = TemplateKind::Letter;
                        } else if v.eq_ignore_ascii_case("additional") {
                            kind = TemplateKind::Additional;
                        } else if v.eq_ignore_ascii_case("resume") {
                            kind = TemplateKind::Resume;
                        }
                    }
                    "api" => {
                        if let Ok(parsed) = v.parse::<u32>() {
                            api_version = parsed;
                        }
                    }
                    "description" => description = v.to_string(),
                    _ => {}
                }
            }
        }
    }

    TemplateMeta {
        id: id.to_string(),
        name,
        kind,
        api_version,
        description,
        builtin,
    }
}
