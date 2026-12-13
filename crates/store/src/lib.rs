pub mod atomic;
pub mod error;
pub mod legacy_import;
pub mod templates;
pub mod workspace;

pub use error::StoreError;
pub use legacy_import::{
    import_legacy_archive_into_store, markdown_to_typst, parse_legacy_archive, read_zip_entries,
    ImportedAttachment, LegacyImportReport,
};
pub use templates::{parse_template_header, StoredTemplate, TemplateKind, TemplateMeta, TemplateStore};
pub use workspace::{
    WorkspaceConfig, WorkspaceStore, ATTACHMENTS_DIR, JD_FILE, JOB_FILE, LETTER_FILE, MASTER_FILE,
    NOTES_DIR, PULSE_FILE, SNAPSHOTS_DIR, WORKSPACE_CONFIG_FILE,
};
