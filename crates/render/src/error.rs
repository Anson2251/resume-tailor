use thiserror::Error;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub message: String,
    pub hints: Vec<String>,
    pub file: Option<String>,
    pub line: Option<usize>,
}

#[derive(Debug, Error)]
pub enum RenderError {
    #[error("template not found: {0}")]
    TemplateNotFound(String),

    #[error("serialization failed: {0}")]
    Serialize(#[from] serde_json::Error),

    #[error("typst compile failed with {} error(s)", .0.len())]
    Compile(Vec<Diagnostic>),

    #[error("pdf export failed with {} error(s)", .0.len())]
    PdfExport(Vec<Diagnostic>),

    #[error("rasterizer error: {0}")]
    Rasterize(String),
}
