pub mod atomic;
pub mod error;
pub mod job_archive;
pub mod legacy_import;
pub mod templates;
pub mod workspace;

pub use error::StoreError;
pub use job_archive::{
    apply_job_archive_import, export_job_archive, is_job_archive_bytes, parse_job_archive,
    plan_job_archive_import, read_job_archive, write_job_archive, AutoMatchKind,
    ImportEntryDecision, JobArchive, JobArchiveAttachment, JobArchiveLetterStyle, JobImportPlan,
    JobImportReport, MasterEntryCandidate, MatchedArchiveEntry, UnmatchedArchiveEntry,
    JOB_ARCHIVE_FORMAT, JOB_ARCHIVE_SCHEMA_VERSION,
};
pub use legacy_import::{
    import_legacy_archive_into_store, markdown_to_typst, parse_legacy_archive, read_zip_entries,
    ImportedAttachment, LegacyImportReport,
};
pub use templates::{parse_template_header, StoredTemplate, TemplateKind, TemplateMeta, TemplateStore};
pub use workspace::{
    WorkspaceConfig, WorkspaceStore, ATTACHMENTS_DIR, JD_FILE, JOB_FILE, LETTER_FILE, MASTER_FILE,
    NOTES_DIR, PULSE_FILE, SNAPSHOTS_DIR, WORKSPACE_CONFIG_FILE,
};
