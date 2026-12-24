use crate::atomic::{read_json, read_toml, write_atomic, write_json_atomic, write_toml_atomic};
use crate::error::StoreError;
use chrono::{DateTime, Utc};
use resume_tailor_core::{
    AdditionalMaterials, DateMode, Job, LayoutPatch, Letter, LetterStylePatch, Master, Note,
    Overrides, Posting, Pulse, Snapshot, Status, Tailoring, Workspace, DEFAULT_ADDITIONAL_HEADING,
    SCHEMA_VERSION,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use uuid::Uuid;

pub const WORKSPACE_CONFIG_FILE: &str = "resume-tailor.toml";
pub const MASTER_FILE: &str = "master.toml";
pub const PULSE_FILE: &str = "pulse.toml";
pub const JOB_FILE: &str = "job.toml";
pub const JD_FILE: &str = "jd.md";
pub const LETTER_FILE: &str = "letter.md";
pub const LEGACY_LETTER_FILE: &str = "letter.typ";
pub const ADDITIONAL_FILE: &str = "additional.typ";
pub const NOTES_DIR: &str = "notes";
pub const SNAPSHOTS_DIR: &str = "snapshots";
pub const ATTACHMENTS_DIR: &str = "attachments";

/// Workspace-level configuration stored in `resume-tailor.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceConfig {
    pub schema_version: u32,
    pub resume_output_name: String,
    pub letter_output_name: String,
    #[serde(default = "default_additional_output_name")]
    pub additional_output_name: String,
}

fn default_additional_output_name() -> String {
    "additional-materials.pdf".to_string()
}

impl Default for WorkspaceConfig {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            resume_output_name: "resume.pdf".to_string(),
            letter_output_name: "cover-letter.pdf".to_string(),
            additional_output_name: default_additional_output_name(),
        }
    }
}

/// On-disk TOML shape for `job.toml` (`jd.md`, `letter.md`, and `snapshots/*.json` live in sibling files).
#[derive(Debug, Clone, Serialize, Deserialize)]
struct JobFile {
    schema_version: u32,
    id: Uuid,
    name: String,
    revision: u64,
    status: Status,
    posting: Posting,
    #[serde(default)]
    layout: LayoutPatch,
    #[serde(default)]
    overrides: Overrides,
    #[serde(default)]
    tailoring: Tailoring,
    #[serde(default)]
    letter: LetterMeta,
    #[serde(default)]
    additional: AdditionalMeta,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    created_at: Option<DateTime<Utc>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    updated_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct AdditionalMeta {
    #[serde(default = "default_additional_heading")]
    heading: String,
}

fn default_additional_heading() -> String {
    DEFAULT_ADDITIONAL_HEADING.to_string()
}

impl Default for AdditionalMeta {
    fn default() -> Self {
        Self {
            heading: default_additional_heading(),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct LetterMeta {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    signoff: Option<String>,
    #[serde(default)]
    date: DateMode,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    show_re_line: Option<bool>,
    #[serde(default)]
    style: LetterStylePatch,
}

impl JobFile {
    fn from_job(job: &Job) -> Self {
        Self {
            schema_version: job.schema_version,
            id: job.id,
            name: job.name.clone(),
            revision: job.revision,
            status: job.status,
            posting: job.posting.clone(),
            layout: job.layout.clone(),
            overrides: job.overrides.clone(),
            tailoring: job.tailoring.clone(),
            letter: LetterMeta {
                signoff: job.letter.signoff.clone(),
                date: job.letter.date.clone(),
                show_re_line: job.letter.show_re_line,
                style: job.letter.style.clone(),
            },
            additional: AdditionalMeta {
                heading: job.additional.heading.clone(),
            },
            created_at: job.created_at,
            updated_at: job.updated_at,
        }
    }

    fn into_job(
        self,
        handle: String,
        jd: String,
        letter_body: String,
        additional_body: String,
        snapshots: Vec<Snapshot>,
        fallback_created_at: Option<DateTime<Utc>>,
        fallback_updated_at: Option<DateTime<Utc>>,
    ) -> Job {
        let updated_at = self.updated_at.or(fallback_updated_at);
        let created_at = self.created_at.or(fallback_created_at).or(updated_at);
        Job {
            schema_version: self.schema_version,
            id: self.id,
            handle,
            name: self.name,
            revision: self.revision,
            status: self.status,
            posting: self.posting,
            jd,
            layout: self.layout,
            overrides: self.overrides,
            tailoring: self.tailoring,
            letter: Letter {
                body: letter_body,
                signoff: self.letter.signoff,
                date: self.letter.date,
                show_re_line: self.letter.show_re_line,
                style: self.letter.style,
            },
            additional: AdditionalMaterials {
                heading: self.additional.heading,
                body: additional_body,
            },
            snapshots,
            created_at,
            updated_at,
        }
    }
}

/// File-backed workspace store rooted at a user-opened directory (e.g. `~/Documents/UWaterloo/COOP`).
#[derive(Debug, Clone)]
pub struct WorkspaceStore {
    root: PathBuf,
}

impl WorkspaceStore {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn config_path(&self) -> PathBuf {
        self.root.join(WORKSPACE_CONFIG_FILE)
    }

    pub fn master_path(&self) -> PathBuf {
        self.root.join(MASTER_FILE)
    }

    pub fn notes_dir(&self) -> PathBuf {
        self.root.join(NOTES_DIR)
    }

    pub fn pulse_dir(&self, pulse: &str) -> PathBuf {
        self.root.join(pulse)
    }

    pub fn job_dir(&self, pulse: &str, handle: &str) -> PathBuf {
        self.root.join(pulse).join(handle)
    }

    /// Initialize a new workspace directory (`resume-tailor.toml` and `master.toml` if absent).
    pub fn init(&self) -> Result<(WorkspaceConfig, Workspace), StoreError> {
        fs::create_dir_all(&self.root).map_err(|source| StoreError::Io {
            path: self.root.clone(),
            source,
        })?;

        let config = if self.config_path().exists() {
            read_toml(&self.config_path())?
        } else {
            let cfg = WorkspaceConfig::default();
            write_toml_atomic(&self.config_path(), &cfg)?;
            cfg
        };

        if !self.master_path().exists() {
            write_toml_atomic(&self.master_path(), &Master::default())?;
        }

        let ws = self.load_workspace()?;
        Ok((config, ws))
    }

    /// Load the entire workspace from disk (fixed depth: workspace -> pulse -> job).
    pub fn load_workspace(&self) -> Result<Workspace, StoreError> {
        let master: Master = if self.master_path().exists() {
            read_toml(&self.master_path())?
        } else {
            Master::default()
        };

        let notes = self.load_notes()?;
        let mut pulses = BTreeMap::new();
        let mut jobs = BTreeMap::new();

        if self.root.exists() {
            let entries = fs::read_dir(&self.root).map_err(|source| StoreError::Io {
                path: self.root.clone(),
                source,
            })?;

            for entry in entries {
                let entry = entry.map_err(|source| StoreError::Io {
                    path: self.root.clone(),
                    source,
                })?;
                let path = entry.path();
                if !path.is_dir() {
                    continue;
                }
                let Some(dir_name) = path.file_name().and_then(|n| n.to_str()) else {
                    continue;
                };
                if dir_name.starts_with('.') || dir_name == NOTES_DIR {
                    continue;
                }

                let pulse_toml = path.join(PULSE_FILE);
                let mut found_jobs = Vec::new();

                // Discover jobs inside this potential pulse directory.
                if let Ok(sub_entries) = fs::read_dir(&path) {
                    for sub in sub_entries.flatten() {
                        let job_path = sub.path();
                        if !job_path.is_dir() {
                            continue;
                        }
                        let job_toml = job_path.join(JOB_FILE);
                        if !job_toml.exists() {
                            continue;
                        }
                        let Some(handle) = job_path.file_name().and_then(|n| n.to_str()) else {
                            continue;
                        };
                        let job = self.load_job_dir(&job_path, handle.to_string())?;
                        found_jobs.push((handle.to_string(), job));
                    }
                }

                // A directory is a pulse if it has `pulse.toml` OR at least one managed job folder.
                if pulse_toml.exists() {
                    let mut pulse: Pulse = read_toml(&pulse_toml)?;
                    pulse.name = dir_name.to_string();
                    pulses.insert(dir_name.to_string(), pulse);
                } else if !found_jobs.is_empty() {
                    pulses.insert(dir_name.to_string(), Pulse::new(dir_name));
                }

                for (handle, job) in found_jobs {
                    jobs.insert((dir_name.to_string(), handle), job);
                }
            }
        }

        Ok(Workspace {
            master,
            pulses,
            jobs,
            notes,
        })
    }

    /// Save the full workspace state atomically to disk.
    pub fn save_workspace(&self, ws: &Workspace) -> Result<(), StoreError> {
        if !self.config_path().exists() {
            write_toml_atomic(&self.config_path(), &WorkspaceConfig::default())?;
        }
        self.save_master(&ws.master)?;

        for note in ws.notes.values() {
            self.save_note(note)?;
        }

        for pulse in ws.pulses.values() {
            self.save_pulse(pulse)?;
        }

        for ((pulse_name, _), job) in &ws.jobs {
            self.save_job(pulse_name, job)?;
        }
        Ok(())
    }

    pub fn save_master(&self, master: &Master) -> Result<(), StoreError> {
        write_toml_atomic(&self.master_path(), master)
    }

    pub fn save_pulse(&self, pulse: &Pulse) -> Result<(), StoreError> {
        let dir = self.pulse_dir(&pulse.name);
        fs::create_dir_all(&dir).map_err(|source| StoreError::Io {
            path: dir.clone(),
            source,
        })?;
        write_toml_atomic(&dir.join(PULSE_FILE), pulse)
    }

    pub fn save_job(&self, pulse_name: &str, job: &Job) -> Result<(), StoreError> {
        let dir = self.job_dir(pulse_name, &job.handle);
        fs::create_dir_all(&dir).map_err(|source| StoreError::Io {
            path: dir.clone(),
            source,
        })?;

        write_toml_atomic(&dir.join(JOB_FILE), &JobFile::from_job(job))?;
        write_atomic(&dir.join(JD_FILE), job.jd.as_bytes())?;
        write_atomic(&dir.join(LETTER_FILE), job.letter.body.as_bytes())?;
        if !job.additional.body.is_empty() || dir.join(ADDITIONAL_FILE).exists() {
            write_atomic(&dir.join(ADDITIONAL_FILE), job.additional.body.as_bytes())?;
        }
        let legacy_letter = dir.join(LEGACY_LETTER_FILE);
        if legacy_letter.exists() {
            let _ = fs::remove_file(&legacy_letter);
        }

        if !job.snapshots.is_empty() {
            let snap_dir = dir.join(SNAPSHOTS_DIR);
            fs::create_dir_all(&snap_dir).map_err(|source| StoreError::Io {
                path: snap_dir.clone(),
                source,
            })?;
            for snap in &job.snapshots {
                let fname = snapshot_filename(snap);
                let path = snap_dir.join(fname);
                if !path.exists() {
                    write_json_atomic(&path, snap)?;
                }
            }
        }
        Ok(())
    }

    /// Adopt an existing manual folder (e.g. `Cycle 2/493075`) as a managed job without touching existing files.
    pub fn init_job_in_place(
        &self,
        pulse_name: &str,
        handle: &str,
        posting: Posting,
    ) -> Result<Job, StoreError> {
        let dir = self.job_dir(pulse_name, handle);
        fs::create_dir_all(&dir).map_err(|source| StoreError::Io {
            path: dir.clone(),
            source,
        })?;

        let job_toml = dir.join(JOB_FILE);
        if job_toml.exists() {
            return self.load_job_dir(&dir, handle.to_string());
        }

        let job = Job::new(handle, posting);
        write_toml_atomic(&job_toml, &JobFile::from_job(&job))?;
        if !dir.join(JD_FILE).exists() {
            write_atomic(&dir.join(JD_FILE), b"")?;
        }
        if !dir.join(LETTER_FILE).exists() && !dir.join(LEGACY_LETTER_FILE).exists() {
            write_atomic(&dir.join(LETTER_FILE), b"")?;
        }
        Ok(job)
    }

    /// List existing non-managed files in a job folder (including `attachments/`), useful for adopted folders.
    pub fn list_attachments(&self, pulse_name: &str, handle: &str) -> Result<Vec<PathBuf>, StoreError> {
        let dir = self.job_dir(pulse_name, handle);
        let mut results = Vec::new();
        if !dir.exists() {
            return Ok(results);
        }

        let managed = [
            JOB_FILE,
            JD_FILE,
            LETTER_FILE,
            LEGACY_LETTER_FILE,
            ADDITIONAL_FILE,
            SNAPSHOTS_DIR,
            ATTACHMENTS_DIR,
        ];
        for entry in fs::read_dir(&dir).map_err(|source| StoreError::Io {
            path: dir.clone(),
            source,
        })? {
            let entry = entry.map_err(|source| StoreError::Io {
                path: dir.clone(),
                source,
            })?;
            let path = entry.path();
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            if name.starts_with('.') || name.starts_with("~$") || managed.contains(&name) {
                continue;
            }
            if path.is_file() {
                results.push(path);
            }
        }

        let att_dir = dir.join(ATTACHMENTS_DIR);
        if att_dir.is_dir() {
            for entry in fs::read_dir(&att_dir).map_err(|source| StoreError::Io {
                path: att_dir.clone(),
                source,
            })? {
                let entry = entry.map_err(|source| StoreError::Io {
                    path: att_dir.clone(),
                    source,
                })?;
                if entry.path().is_file() {
                    results.push(entry.path());
                }
            }
        }

        results.sort();
        Ok(results)
    }

    pub fn save_note(&self, note: &Note) -> Result<(), StoreError> {
        let dir = self.notes_dir();
        fs::create_dir_all(&dir).map_err(|source| StoreError::Io {
            path: dir.clone(),
            source,
        })?;
        let content = format!("# {}\n\n{}", note.title.trim(), note.body);
        write_atomic(&dir.join(format!("{}.md", note.id)), content.as_bytes())
    }

    pub fn delete_note(&self, note_id: &str) -> Result<(), StoreError> {
        let path = self.notes_dir().join(format!("{note_id}.md"));
        if path.exists() {
            fs::remove_file(&path).map_err(|source| StoreError::Io { path, source })?;
        }
        Ok(())
    }

    fn load_notes(&self) -> Result<BTreeMap<String, Note>, StoreError> {
        let mut notes = BTreeMap::new();
        let dir = self.notes_dir();
        if !dir.is_dir() {
            return Ok(notes);
        }

        for entry in fs::read_dir(&dir).map_err(|source| StoreError::Io {
            path: dir.clone(),
            source,
        })? {
            let entry = entry.map_err(|source| StoreError::Io {
                path: dir.clone(),
                source,
            })?;
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("md") {
                continue;
            }
            let Some(id) = path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            let raw = fs::read_to_string(&path).map_err(|source| StoreError::Io {
                path: path.clone(),
                source,
            })?;
            let (title, body) = parse_note_markdown(id, &raw);
            let updated_at = fs::metadata(&path)
                .ok()
                .and_then(|m| m.modified().ok())
                .map(DateTime::<Utc>::from)
                .unwrap_or_else(Utc::now);

            notes.insert(
                id.to_string(),
                Note {
                    id: id.to_string(),
                    title,
                    body,
                    updated_at,
                },
            );
        }

        Ok(notes)
    }

    fn load_job_dir(&self, dir: &Path, handle: String) -> Result<Job, StoreError> {
        let job_toml = dir.join(JOB_FILE);
        let job_file: JobFile = read_toml(&job_toml)?;
        let jd = read_optional_string(&dir.join(JD_FILE))?;
        let letter_path = dir.join(LETTER_FILE);
        let letter_body = if letter_path.exists() {
            read_optional_string(&letter_path)?
        } else {
            read_optional_string(&dir.join(LEGACY_LETTER_FILE))?
        };
        let additional_body = read_optional_string(&dir.join(ADDITIONAL_FILE))?;
        let snapshots = load_snapshots(&dir.join(SNAPSHOTS_DIR))?;

        let fallback_updated_at = [
            job_toml.clone(),
            dir.join(JD_FILE),
            letter_path,
            dir.join(LEGACY_LETTER_FILE),
            dir.join(ADDITIONAL_FILE),
            dir.to_path_buf(),
        ]
        .iter()
        .filter_map(|p| fs::metadata(p).ok()?.modified().ok())
        .map(DateTime::<Utc>::from)
        .max();
        let fallback_created_at = fs::metadata(&job_toml)
            .ok()
            .and_then(|m| m.created().ok())
            .map(DateTime::<Utc>::from);

        Ok(job_file.into_job(
            handle,
            jd,
            letter_body,
            additional_body,
            snapshots,
            fallback_created_at,
            fallback_updated_at,
        ))
    }
}

fn read_optional_string(path: &Path) -> Result<String, StoreError> {
    if !path.exists() {
        return Ok(String::new());
    }
    fs::read_to_string(path).map_err(|source| StoreError::Io {
        path: path.to_path_buf(),
        source,
    })
}

fn snapshot_filename(snap: &Snapshot) -> String {
    let ts = snap.created_at.format("%Y%m%dT%H%M%SZ");
    format!("{ts}-{}.json", snap.id)
}

fn load_snapshots(dir: &Path) -> Result<Vec<Snapshot>, StoreError> {
    let mut snaps = Vec::new();
    if !dir.is_dir() {
        return Ok(snaps);
    }
    for entry in fs::read_dir(dir).map_err(|source| StoreError::Io {
        path: dir.to_path_buf(),
        source,
    })? {
        let entry = entry.map_err(|source| StoreError::Io {
            path: dir.to_path_buf(),
            source,
        })?;
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        snaps.push(read_json(&path)?);
    }
    snaps.sort_by_key(|s: &Snapshot| s.created_at);
    Ok(snaps)
}

fn parse_note_markdown(fallback_id: &str, raw: &str) -> (String, String) {
    let mut lines = raw.lines();
    if let Some(first) = lines.next() {
        if let Some(heading) = first.strip_prefix("# ") {
            let rest: String = lines.collect::<Vec<_>>().join("\n");
            let body = rest.strip_prefix('\n').unwrap_or(&rest).to_string();
            return (heading.trim().to_string(), body);
        }
    }
    (fallback_id.to_string(), raw.to_string())
}
