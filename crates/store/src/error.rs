use std::path::PathBuf;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum StoreError {
    #[error("I/O error at {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("TOML parse error in {path}: {source}")]
    TomlDe {
        path: PathBuf,
        #[source]
        source: toml::de::Error,
    },

    #[error("TOML serialize error for {path}: {source}")]
    TomlSer {
        path: PathBuf,
        #[source]
        source: toml::ser::Error,
    },

    #[error("JSON error in {path}: {source}")]
    Json {
        path: PathBuf,
        #[source]
        source: serde_json::Error,
    },

    #[error("invalid template name: {0}")]
    InvalidTemplateName(String),

    #[error("template not found: {0}")]
    TemplateNotFound(String),

    #[error("invalid archive: {0}")]
    InvalidArchive(String),
}
