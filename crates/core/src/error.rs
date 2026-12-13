use thiserror::Error;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum CoreError {
    #[error("pulse not found: {0}")]
    PulseNotFound(String),

    #[error("job not found: {pulse}/{handle}")]
    JobNotFound { pulse: String, handle: String },

    #[error("job already exists: {pulse}/{handle}")]
    JobAlreadyExists { pulse: String, handle: String },

    #[error("pulse already exists: {0}")]
    PulseAlreadyExists(String),

    #[error("section not found: {0}")]
    SectionNotFound(String),

    #[error("item not found: {0}")]
    ItemNotFound(String),

    #[error("item '{item_id}' does not belong to section '{section}'")]
    ItemWrongSection { item_id: String, section: String },

    #[error("unknown field '{field}' for item '{item_id}'")]
    UnknownField { item_id: String, field: String },

    #[error("snapshot not found: {0}")]
    SnapshotNotFound(String),

    #[error("invalid move target: anchor '{0}' not found in list")]
    MoveAnchorNotFound(String),

    #[error("stale revision: expected {expected}, found {actual}")]
    StaleRevision { expected: u64, actual: u64 },

    #[error("invalid action: {0}")]
    InvalidAction(String),
}
