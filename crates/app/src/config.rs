use resume_tailor_core::Scope;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{OnceLock, RwLock};

/// What to do after exporting a PDF from the desktop UI.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RevealExportedPdf {
    /// Ask the user whether to reveal the exported PDF (with a "Don't ask me next time" option).
    #[default]
    Ask,
    /// Always reveal the exported PDF in Finder / File Explorer without asking.
    Always,
    /// Never reveal automatically and don't ask.
    Never,
}

/// Serializable representation of an open workbench center tab.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SavedTab {
    ResumeEditor { scope: Scope },
    ResumePreview { scope: Scope },
    LetterEditor { pulse: String, handle: String },
    LetterPreview { pulse: String, handle: String },
    AdditionalEditor { pulse: String, handle: String },
    AdditionalPreview { pulse: String, handle: String },
    Jd { pulse: String, handle: String },
    History { pulse: String, handle: String },
    PdfFile { path: PathBuf },
}

/// Per-workspace UI session persisted on close and restored on startup.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceSession {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_pulse: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub open_tabs: Vec<SavedTab>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_tab: Option<SavedTab>,
}

/// Application-wide persistent preferences stored in `<app_data_dir>/config.toml`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppConfig {
    #[serde(default)]
    pub reveal_exported_pdf: RevealExportedPdf,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub sessions: BTreeMap<String, WorkspaceSession>,
}

static CONFIG: OnceLock<RwLock<AppConfig>> = OnceLock::new();

fn store_slot() -> &'static RwLock<AppConfig> {
    CONFIG.get_or_init(|| RwLock::new(load_from_disk(&config_path())))
}

/// Initialize the global singleton app config from disk. Safe to call once at startup.
pub fn init() {
    let _ = store_slot();
}

/// Return a snapshot of the current global app config.
pub fn get() -> AppConfig {
    store_slot().read().unwrap().clone()
}

/// Mutate the global app config in memory and atomically persist it to `<app_data_dir>/config.toml`.
pub fn update(f: impl FnOnce(&mut AppConfig)) -> Result<(), String> {
    let snapshot = {
        let mut guard = store_slot().write().unwrap();
        f(&mut guard);
        guard.clone()
    };
    save_to_disk(&config_path(), &snapshot)
}

/// Stable map key for a workspace directory.
pub fn workspace_session_key(dir: &Path) -> String {
    std::fs::canonicalize(dir)
        .unwrap_or_else(|_| dir.to_path_buf())
        .to_string_lossy()
        .into_owned()
}

/// Load the last saved session for `workspace_dir` (empty default if none).
pub fn get_workspace_session(workspace_dir: &Path) -> WorkspaceSession {
    let key = workspace_session_key(workspace_dir);
    get().sessions.get(&key).cloned().unwrap_or_default()
}

/// Persist the session for `workspace_dir` to `<app_data_dir>/config.toml`.
pub fn save_workspace_session(
    workspace_dir: &Path,
    session: WorkspaceSession,
) -> Result<(), String> {
    let key = workspace_session_key(workspace_dir);
    update(|cfg| {
        cfg.sessions.insert(key, session);
    })
}

/// Per-OS application data directory for Resume Tailor:
/// - macOS: `~/Library/Application Support/resume-tailor`
/// - Windows: `%APPDATA%\resume-tailor`
/// - Linux/Unix: `$XDG_DATA_HOME/resume-tailor` or `~/.local/share/resume-tailor`
pub fn app_data_dir() -> PathBuf {
    #[cfg(target_os = "macos")]
    {
        if let Some(home) = env_non_empty("HOME") {
            return PathBuf::from(home)
                .join("Library")
                .join("Application Support")
                .join("resume-tailor");
        }
    }

    #[cfg(target_os = "windows")]
    {
        if let Some(appdata) = env_non_empty("APPDATA") {
            return PathBuf::from(appdata).join("resume-tailor");
        }
        if let Some(profile) = env_non_empty("USERPROFILE") {
            return PathBuf::from(profile)
                .join("AppData")
                .join("Roaming")
                .join("resume-tailor");
        }
    }

    #[cfg(all(not(target_os = "macos"), not(target_os = "windows")))]
    {
        if let Some(xdg) = env_non_empty("XDG_DATA_HOME") {
            return PathBuf::from(xdg).join("resume-tailor");
        }
        if let Some(home) = env_non_empty("HOME") {
            return PathBuf::from(home)
                .join(".local")
                .join("share")
                .join("resume-tailor");
        }
    }

    std::env::temp_dir().join("resume-tailor")
}

/// Path to the persistent app configuration file (`<app_data_dir>/config.toml`).
pub fn config_path() -> PathBuf {
    app_data_dir().join("config.toml")
}

/// Human-readable name of the platform's file manager.
pub fn file_manager_name() -> &'static str {
    #[cfg(target_os = "macos")]
    {
        "Finder"
    }
    #[cfg(target_os = "windows")]
    {
        "File Explorer"
    }
    #[cfg(all(not(target_os = "macos"), not(target_os = "windows")))]
    {
        "File Manager"
    }
}

/// Reveal `path` in the OS file manager (selecting the file on macOS and Windows, or opening
/// its parent directory on Linux/Unix).
pub fn reveal_in_file_manager(path: &Path) {
    #[cfg(target_os = "macos")]
    {
        let _ = Command::new("open").arg("-R").arg(path).spawn();
    }

    #[cfg(target_os = "windows")]
    {
        let _ = Command::new("explorer")
            .arg(format!("/select,{}", path.display()))
            .spawn();
    }

    #[cfg(all(not(target_os = "macos"), not(target_os = "windows")))]
    {
        let target = path.parent().unwrap_or(path);
        let _ = Command::new("xdg-open").arg(target).spawn();
    }
}

fn env_non_empty(key: &str) -> Option<String> {
    std::env::var(key).ok().filter(|v| !v.trim().is_empty())
}

fn load_from_disk(path: &Path) -> AppConfig {
    match std::fs::read_to_string(path) {
        Ok(raw) => toml::from_str(&raw).unwrap_or_default(),
        Err(_) => AppConfig::default(),
    }
}

fn save_to_disk(path: &Path, cfg: &AppConfig) -> Result<(), String> {
    resume_tailor_store::atomic::write_toml_atomic(path, cfg).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_roundtrips_through_toml_and_defaults_on_missing() {
        let dir = std::env::temp_dir().join(format!("rt-cfg-test-{}", uuid::Uuid::new_v4()));
        let path = dir.join("config.toml");

        assert_eq!(load_from_disk(&path), AppConfig::default());

        let updated = AppConfig {
            reveal_exported_pdf: RevealExportedPdf::Always,
            sessions: BTreeMap::from([(
                "/tmp/my-workspace".to_string(),
                WorkspaceSession {
                    active_pulse: Some("Cycle 2".to_string()),
                    open_tabs: vec![
                        SavedTab::ResumeEditor {
                            scope: Scope::Job {
                                pulse: "Cycle 2".into(),
                                handle: "acme".into(),
                            },
                        },
                        SavedTab::AdditionalEditor {
                            pulse: "Cycle 2".into(),
                            handle: "acme".into(),
                        },
                        SavedTab::ResumePreview {
                            scope: Scope::Job {
                                pulse: "Cycle 2".into(),
                                handle: "acme".into(),
                            },
                        },
                    ],
                    active_tab: Some(SavedTab::AdditionalEditor {
                        pulse: "Cycle 2".into(),
                        handle: "acme".into(),
                    }),
                },
            )]),
        };
        save_to_disk(&path, &updated).unwrap();
        assert_eq!(load_from_disk(&path), updated);

        let never = AppConfig {
            reveal_exported_pdf: RevealExportedPdf::Never,
            sessions: BTreeMap::new(),
        };
        save_to_disk(&path, &never).unwrap();
        assert_eq!(load_from_disk(&path), never);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn app_data_dir_ends_with_resume_tailor() {
        let dir = app_data_dir();
        assert_eq!(
            dir.file_name().and_then(|s| s.to_str()),
            Some("resume-tailor")
        );
    }
}
