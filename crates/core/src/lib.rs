pub mod actions;
pub mod error;
pub mod ids;
pub mod model;
pub mod order;
pub mod resolve;
pub mod search;

pub use actions::{apply, compute_item_field_impact, find_item_section, Action, ApplyOutcome, ImpactReport, NewItem};
pub use error::CoreError;
pub use ids::{generate_slug_id, BuiltinSection, ItemId, Scope, SectionId};
pub use model::*;
pub use order::{apply_move, compact_order, resolve_order, MovePosition};
pub use resolve::{
    compose_re_line, default_credential_line, resolve_additional, resolve_hidden_items,
    resolve_item_order, resolve_letter, resolve_resume, resolve_section_order, Annotated,
    EffectiveAdditional, EffectiveItem, EffectiveLetter, EffectiveLetterStyle, EffectiveResume,
    EffectiveSection, EffectiveStyle, ValueSource,
};
pub use search::{
    collect_search_documents, excerpt_for, find_ranges, job_to_document, master_to_document,
    normalize_query, search_corpus, search_documents, search_workspace, FieldHit, MetaField,
    SearchDocKind, SearchDocument, SearchDocumentField, SearchHit, SearchTarget,
    WorkspaceSearchResult,
};
