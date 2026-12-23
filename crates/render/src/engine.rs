use crate::builtins::{get_builtin_template, SHARED_LIB_TYP};
use crate::error::{Diagnostic, RenderError};
use crate::markdown::markdown_to_typst;
use crate::rasterizer::{PageCrop, RenderedPage, RenderedTile};
use crate::world::VirtualWorld;
use resume_tailor_core::{
    Columns, Contact, EffectiveAdditional, EffectiveLetter, EffectiveResume, Flow, PaperSize,
    Posting, TemplateProvenance,
};
use resume_tailor_store::{TemplateKind, TemplateStore};
use serde::Serialize;
use std::collections::BTreeMap;
use std::sync::Arc;
use typst::diag::SourceDiagnostic;
use typst::layout::{Abs, Frame, Page, PagedDocument, Point, Size};
use typst::World;
use typst_pdf::PdfOptions;

#[derive(Debug, Clone)]
pub struct FieldDiagnostic {
    pub item_id: Option<String>,
    pub field: String,
    pub diagnostic: Diagnostic,
}

#[derive(Debug, Clone)]
pub struct CompiledPdf {
    pub bytes: Vec<u8>,
    pub page_count: usize,
    pub field_errors: Vec<FieldDiagnostic>,
    pub template_provenance: TemplateProvenance,
    pub warnings: Vec<String>,
}

/// Direct-from-Typst rasterized preview pages (skips PDF encoding/decoding),
/// plus the compiled `PagedDocument` handle for fast on-demand hi-res viewport crop rendering.
#[derive(Clone)]
pub struct CompiledPreview {
    pub doc: Arc<PagedDocument>,
    pub pages: Vec<RenderedPage>,
    pub field_errors: Vec<FieldDiagnostic>,
    pub template_provenance: TemplateProvenance,
    pub warnings: Vec<String>,
}

impl CompiledPreview {
    /// Render only a cropped viewport sub-rectangle of a page at high resolution (`pixel_per_pt`)
    /// without recompiling Typst.
    pub fn render_crop(&self, crop: PageCrop, pixel_per_pt: f32) -> Option<RenderedTile> {
        let page = self.doc.pages.get(crop.page_index)?;
        let scale = pixel_per_pt.clamp(0.5, 8.0);
        let mut cropped_frame = Frame::soft(Size::new(
            Abs::pt(crop.w_pt as f64),
            Abs::pt(crop.h_pt as f64),
        ));
        cropped_frame.push_frame(
            Point::new(Abs::pt(-(crop.x_pt as f64)), Abs::pt(-(crop.y_pt as f64))),
            page.frame.clone(),
        );
        let cropped_page = Page {
            frame: cropped_frame,
            fill: page.fill.clone(),
            numbering: None,
            supplement: page.supplement.clone(),
            number: page.number,
        };
        let pixmap = typst_render::render(&cropped_page, scale);
        let width = pixmap.width();
        let height = pixmap.height();
        let rgba = premul_to_opaque_white_rgba(pixmap.take());
        Some(RenderedTile {
            crop,
            width,
            height,
            rgba,
        })
    }
}

// ---------------------------------------------------------------------------
// Clean JSON DTOs passed to Typst templates (`/data.json`)
// ---------------------------------------------------------------------------

#[derive(Serialize)]
struct ResumeTemplateInput {
    contact: Contact,
    title: String,
    summary: String,
    sections: Vec<SectionInput>,
}

#[derive(Serialize)]
struct SectionInput {
    id: String,
    title: String,
    visible: bool,
    direction: &'static str,
    items: Vec<ItemInput>,
}

#[derive(Serialize)]
struct ItemInput {
    id: String,
    visible: bool,
    fields: BTreeMap<String, String>,
}

#[derive(Serialize)]
struct ResumeStyleInput {
    accent: String,
    font: Option<String>,
    columns: &'static str,
    density: f32,
    paper: &'static str,
}

#[derive(Serialize)]
struct LetterTemplateInput {
    sender: Contact,
    posting: Posting,
    credential_line: String,
    re_line: String,
    date_display: String,
    body: String,
    signoff: String,
    show_re_line: bool,
}

#[derive(Serialize)]
struct LetterStyleInput {
    accent: String,
    font: Option<String>,
    density: f32,
    paper: &'static str,
}

#[derive(Serialize)]
struct AdditionalTemplateInput {
    sender: Contact,
    posting: Posting,
    heading: String,
    date_display: String,
}

#[derive(Serialize)]
struct DocumentMetaInput {
    title: String,
    author: String,
    subject: String,
}

#[derive(Serialize)]
struct CombinedPayload<D, S> {
    data: D,
    style: S,
    meta: DocumentMetaInput,
}

const RESUME_MAIN_TYP: &str = r#"#import "/template.typ": render
#let payload = json("/data.json")
#set document(
  title: if payload.meta.title != "" { payload.meta.title } else { none },
  author: if payload.meta.author != "" { payload.meta.author } else { () },
  description: if payload.meta.subject != "" { payload.meta.subject } else { none },
)
#render(payload.data, payload.style)
"#;

const ADDITIONAL_MAIN_TYP: &str = r#"#import "/template.typ": render
#let payload = json("/data.json")
#set document(
  title: if payload.meta.title != "" { payload.meta.title } else { none },
  author: if payload.meta.author != "" { payload.meta.author } else { () },
  description: if payload.meta.subject != "" { payload.meta.subject } else { none },
)
#render(payload.data, payload.style, include "/body.typ")
"#;

/// Compiles resolved resumes and cover letters to PDF bytes using sandboxed native Typst.
pub struct RenderEngine {
    user_templates: Option<TemplateStore>,
}

impl RenderEngine {
    pub fn new(user_templates: Option<TemplateStore>) -> Self {
        Self { user_templates }
    }

    /// Resolve a template by name: app-level user templates first, then built-ins, then default fallback.
    pub fn resolve_template(
        &self,
        kind: TemplateKind,
        name: &str,
    ) -> (String, TemplateProvenance, Option<String>) {
        if let Some(store) = &self.user_templates {
            if let Ok(tpl) = store.get(name) {
                if tpl.meta.kind == kind {
                    let prov = TemplateProvenance::Custom {
                        name: tpl.meta.id,
                        api_version: tpl.meta.api_version,
                        source: tpl.source.clone(),
                    };
                    return (tpl.source, prov, None);
                }
            }
        }

        if let Some(tpl) = get_builtin_template(kind, name) {
            let prov = TemplateProvenance::Builtin {
                name: tpl.meta.id,
                api_version: tpl.meta.api_version,
            };
            return (tpl.source, prov, None);
        }

        // Missing template -> fall back to default with a visible warning.
        let fallback_id = match kind {
            TemplateKind::Resume => "compact",
            TemplateKind::Letter => "classic",
            TemplateKind::Additional => "plain",
        };
        let tpl = get_builtin_template(kind, fallback_id).expect("default builtin must exist");
        let prov = TemplateProvenance::Builtin {
            name: tpl.meta.id,
            api_version: tpl.meta.api_version,
        };
        let warn = format!("Template '{name}' not found; fell back to '{fallback_id}'.");
        (tpl.source, prov, Some(warn))
    }

    /// Convert a Markdown rich-text field to Typst markup and validate it in isolation.
    pub fn validate_field(text: &str) -> Vec<Diagnostic> {
        if text.trim().is_empty() {
            return Vec::new();
        }
        let typst_markup = markdown_to_typst(text);
        let world = VirtualWorld::new(typst_markup);
        let output = typst::compile::<PagedDocument>(&world);
        match output.output {
            Ok(_) => Vec::new(),
            Err(errs) => errs
                .iter()
                .map(|d| map_diagnostic(&world, d))
                .collect(),
        }
    }

    /// Compile an `EffectiveResume` to PDF bytes (using a specific template source or resolving by name).
    pub fn compile_resume(
        &self,
        resume: &EffectiveResume,
        override_template: Option<(&str, TemplateProvenance)>,
    ) -> Result<CompiledPdf, RenderError> {
        let mut warnings = Vec::new();
        let (tpl_src, provenance) = match override_template {
            Some((src, prov)) => (src.to_string(), prov),
            None => {
                let (src, prov, warn) =
                    self.resolve_template(TemplateKind::Resume, &resume.style.template.value);
                if let Some(w) = warn {
                    warnings.push(w);
                }
                (src, prov)
            }
        };

        let mut field_errors = Vec::new();
        let payload = build_resume_payload(resume, &mut field_errors);
        let (bytes, page_count) = compile_with_template(&tpl_src, &payload)?;
        Ok(CompiledPdf {
            bytes,
            page_count,
            field_errors,
            template_provenance: provenance,
            warnings,
        })
    }

    /// Compile and directly rasterize an `EffectiveResume` to RGBA8 pages via `typst-render`
    /// at the given `pixel_per_pt` scale (e.g. `zoom * window.scale_factor()`).
    pub fn render_resume_preview(
        &self,
        resume: &EffectiveResume,
        override_template: Option<(&str, TemplateProvenance)>,
        pixel_per_pt: f32,
    ) -> Result<CompiledPreview, RenderError> {
        let mut warnings = Vec::new();
        let (tpl_src, provenance) = match override_template {
            Some((src, prov)) => (src.to_string(), prov),
            None => {
                let (src, prov, warn) =
                    self.resolve_template(TemplateKind::Resume, &resume.style.template.value);
                if let Some(w) = warn {
                    warnings.push(w);
                }
                (src, prov)
            }
        };

        let mut field_errors = Vec::new();
        let payload = build_resume_payload(resume, &mut field_errors);
        let doc = Arc::new(compile_doc_with_template(&tpl_src, &payload)?);
        let pages = render_doc_pages(&doc, pixel_per_pt);
        Ok(CompiledPreview {
            doc,
            pages,
            field_errors,
            template_provenance: provenance,
            warnings,
        })
    }

    /// Compile an `EffectiveLetter` to PDF bytes.
    pub fn compile_letter(
        &self,
        letter: &EffectiveLetter,
        override_template: Option<(&str, TemplateProvenance)>,
    ) -> Result<CompiledPdf, RenderError> {
        let mut warnings = Vec::new();
        let (tpl_src, provenance) = match override_template {
            Some((src, prov)) => (src.to_string(), prov),
            None => {
                let (src, prov, warn) =
                    self.resolve_template(TemplateKind::Letter, &letter.style.template.value);
                if let Some(w) = warn {
                    warnings.push(w);
                }
                (src, prov)
            }
        };

        let mut field_errors = Vec::new();
        let payload = build_letter_payload(letter, &mut field_errors);
        let (bytes, page_count) = compile_with_template(&tpl_src, &payload)?;
        Ok(CompiledPdf {
            bytes,
            page_count,
            field_errors,
            template_provenance: provenance,
            warnings,
        })
    }

    /// Compile and directly rasterize an `EffectiveLetter` to RGBA8 pages via `typst-render`
    /// at the given `pixel_per_pt` scale (e.g. `zoom * window.scale_factor()`).
    pub fn render_letter_preview(
        &self,
        letter: &EffectiveLetter,
        override_template: Option<(&str, TemplateProvenance)>,
        pixel_per_pt: f32,
    ) -> Result<CompiledPreview, RenderError> {
        let mut warnings = Vec::new();
        let (tpl_src, provenance) = match override_template {
            Some((src, prov)) => (src.to_string(), prov),
            None => {
                let (src, prov, warn) =
                    self.resolve_template(TemplateKind::Letter, &letter.style.template.value);
                if let Some(w) = warn {
                    warnings.push(w);
                }
                (src, prov)
            }
        };

        let mut field_errors = Vec::new();
        let payload = build_letter_payload(letter, &mut field_errors);
        let doc = Arc::new(compile_doc_with_template(&tpl_src, &payload)?);
        let pages = render_doc_pages(&doc, pixel_per_pt);
        Ok(CompiledPreview {
            doc,
            pages,
            field_errors,
            template_provenance: provenance,
            warnings,
        })
    }

    /// Compile an `EffectiveAdditional` document (raw Typst body) to PDF bytes.
    pub fn compile_additional(
        &self,
        additional: &EffectiveAdditional,
        override_template: Option<(&str, TemplateProvenance)>,
    ) -> Result<CompiledPdf, RenderError> {
        let mut warnings = Vec::new();
        let (tpl_src, provenance) = match override_template {
            Some((src, prov)) => (src.to_string(), prov),
            None => {
                let (src, prov, warn) =
                    self.resolve_template(TemplateKind::Additional, "plain");
                if let Some(w) = warn {
                    warnings.push(w);
                }
                (src, prov)
            }
        };

        let payload = build_additional_payload(additional);
        let doc = compile_additional_doc(&tpl_src, &payload, &additional.body)?;
        let page_count = doc.pages.len();
        let bytes = typst_pdf::pdf(&doc, &PdfOptions::default()).map_err(|errs| {
            RenderError::PdfExport(
                errs.iter()
                    .map(|d| Diagnostic {
                        message: d.message.to_string(),
                        hints: d.hints.iter().map(|h| h.to_string()).collect(),
                        file: None,
                        line: None,
                    })
                    .collect(),
            )
        })?;
        Ok(CompiledPdf {
            bytes,
            page_count,
            field_errors: Vec::new(),
            template_provenance: provenance,
            warnings,
        })
    }

    /// Compile and directly rasterize an `EffectiveAdditional` document to RGBA8 pages.
    pub fn render_additional_preview(
        &self,
        additional: &EffectiveAdditional,
        override_template: Option<(&str, TemplateProvenance)>,
        pixel_per_pt: f32,
    ) -> Result<CompiledPreview, RenderError> {
        let mut warnings = Vec::new();
        let (tpl_src, provenance) = match override_template {
            Some((src, prov)) => (src.to_string(), prov),
            None => {
                let (src, prov, warn) =
                    self.resolve_template(TemplateKind::Additional, "plain");
                if let Some(w) = warn {
                    warnings.push(w);
                }
                (src, prov)
            }
        };

        let payload = build_additional_payload(additional);
        let doc = Arc::new(compile_additional_doc(&tpl_src, &payload, &additional.body)?);
        let pages = render_doc_pages(&doc, pixel_per_pt);
        Ok(CompiledPreview {
            doc,
            pages,
            field_errors: Vec::new(),
            template_provenance: provenance,
            warnings,
        })
    }

    /// Validate a user-pasted template against both an empty resume and a populated sample.
    pub fn validate_resume_template(
        &self,
        source: &str,
        sample: &EffectiveResume,
        empty: &EffectiveResume,
    ) -> Result<(), RenderError> {
        let prov = TemplateProvenance::Custom {
            name: "validation".into(),
            api_version: 1,
            source: source.into(),
        };
        self.compile_resume(empty, Some((source, prov.clone())))?;
        self.compile_resume(sample, Some((source, prov)))?;
        Ok(())
    }
}

fn is_rich_markup_field(field: &str) -> bool {
    matches!(field, "bullets" | "details" | "items" | "body")
}

/// Convert a Markdown field to Typst markup and evaluate it in isolation; if compilation
/// somehow fails, record the diagnostic and return a safe fallback error badge so the rest
/// of the document still renders.
fn sanitize_markup_field(
    item_id: Option<&str>,
    field: &str,
    raw_markdown: &str,
    errors: &mut Vec<FieldDiagnostic>,
) -> String {
    if raw_markdown.trim().is_empty() {
        return String::new();
    }
    let converted = markdown_to_typst(raw_markdown);
    let world = VirtualWorld::new(converted.clone());
    let output = typst::compile::<PagedDocument>(&world);
    match output.output {
        Ok(_) => converted,
        Err(errs) => {
            for d in errs {
                errors.push(FieldDiagnostic {
                    item_id: item_id.map(ToString::to_string),
                    field: field.to_string(),
                    diagnostic: map_diagnostic(&world, &d),
                });
            }
            format!(
                "#text(fill: rgb(\"#b91c1c\"), weight: \"bold\")[\\[Markup error in {field}\\]]"
            )
        }
    }
}

fn join_endash(left: &str, right: &str) -> String {
    match (left.trim().is_empty(), right.trim().is_empty()) {
        (true, true) => String::new(),
        (false, true) => left.trim().to_string(),
        (true, false) => right.trim().to_string(),
        (false, false) => format!("{} \u{2013} {}", left.trim(), right.trim()),
    }
}

fn build_resume_payload(
    resume: &EffectiveResume,
    field_errors: &mut Vec<FieldDiagnostic>,
) -> CombinedPayload<ResumeTemplateInput, ResumeStyleInput> {
    let summary = sanitize_markup_field(None, "summary", &resume.summary.value, field_errors);

    let mut sections = Vec::with_capacity(resume.sections.len());
    for sec in &resume.sections {
        let mut items = Vec::with_capacity(sec.items.len());
        for item in &sec.items {
            let mut fields = BTreeMap::new();
            for (k, ann) in &item.fields {
                let val = if is_rich_markup_field(k) {
                    sanitize_markup_field(Some(&item.id), k, &ann.value, field_errors)
                } else {
                    ann.value.clone()
                };
                fields.insert(k.clone(), val);
            }
            items.push(ItemInput {
                id: item.id.clone(),
                visible: item.visible,
                fields,
            });
        }
        sections.push(SectionInput {
            id: sec.id.0.clone(),
            title: sec.title.value.clone(),
            visible: sec.visible.value,
            direction: match sec.direction.value {
                Flow::Col => "col",
                Flow::Row => "row",
            },
            items,
        });
    }

    CombinedPayload {
        data: ResumeTemplateInput {
            contact: resume.contact.clone(),
            title: resume.title.value.clone(),
            summary,
            sections,
        },
        style: ResumeStyleInput {
            accent: resume.style.accent.value.clone(),
            font: resume.style.font.value.clone(),
            columns: match resume.style.columns.value {
                Columns::One => "1",
                Columns::Two => "2",
            },
            density: resume.style.density.value,
            paper: match resume.style.paper.value {
                PaperSize::A4 => "a4",
                PaperSize::Letter => "letter",
            },
        },
        meta: DocumentMetaInput {
            title: join_endash(&resume.contact.full_name, "Resume"),
            author: resume.contact.full_name.trim().to_string(),
            subject: resume.title.value.trim().to_string(),
        },
    }
}

fn build_letter_payload(
    letter: &EffectiveLetter,
    field_errors: &mut Vec<FieldDiagnostic>,
) -> CombinedPayload<LetterTemplateInput, LetterStyleInput> {
    let body = sanitize_markup_field(None, "letter.body", &letter.body, field_errors);

    CombinedPayload {
        data: LetterTemplateInput {
            sender: letter.sender.clone(),
            posting: letter.posting.clone(),
            credential_line: letter.credential_line.value.clone(),
            re_line: letter.re_line.clone(),
            date_display: letter.date_display.clone(),
            body,
            signoff: letter.signoff.value.clone(),
            show_re_line: letter.show_re_line.value,
        },
        style: LetterStyleInput {
            accent: letter.style.accent.value.clone(),
            font: letter.style.font.value.clone(),
            density: letter.style.density.value,
            paper: match letter.style.paper.value {
                PaperSize::A4 => "a4",
                PaperSize::Letter => "letter",
            },
        },
        meta: DocumentMetaInput {
            title: join_endash(&letter.sender.full_name, "Cover Letter"),
            author: letter.sender.full_name.trim().to_string(),
            subject: if !letter.re_line.trim().is_empty() {
                letter.re_line.trim().to_string()
            } else {
                join_endash(&letter.posting.company, &letter.posting.role)
            },
        },
    }
}

fn build_additional_payload(
    additional: &EffectiveAdditional,
) -> CombinedPayload<AdditionalTemplateInput, LetterStyleInput> {
    CombinedPayload {
        data: AdditionalTemplateInput {
            sender: additional.sender.clone(),
            posting: additional.posting.clone(),
            heading: additional.heading.clone(),
            date_display: additional.date_display.clone(),
        },
        style: LetterStyleInput {
            accent: additional.style.accent.value.clone(),
            font: additional.style.font.value.clone(),
            density: additional.style.density.value,
            paper: match additional.style.paper.value {
                PaperSize::A4 => "a4",
                PaperSize::Letter => "letter",
            },
        },
        meta: {
            let doc_heading = if additional.heading.trim().is_empty() {
                "Additional Materials"
            } else {
                additional.heading.trim()
            };
            let posting_label = join_endash(&additional.posting.company, &additional.posting.role);
            DocumentMetaInput {
                title: join_endash(&additional.sender.full_name, doc_heading),
                author: additional.sender.full_name.trim().to_string(),
                subject: if !posting_label.is_empty() {
                    posting_label
                } else {
                    doc_heading.to_string()
                },
            }
        },
    }
}

fn compile_additional_doc<T: Serialize>(
    template_source: &str,
    payload: &T,
    body_source: &str,
) -> Result<PagedDocument, RenderError> {
    let json_bytes = serde_json::to_vec(payload)?;
    let world = VirtualWorld::new(ADDITIONAL_MAIN_TYP.to_string())
        .with_source("/lib.typ", SHARED_LIB_TYP.to_string())
        .with_source("/template.typ", template_source.to_string())
        .with_source("/body.typ", body_source.to_string())
        .with_bytes("/data.json", json_bytes);

    let output = typst::compile::<PagedDocument>(&world);
    output.output.map_err(|errs| {
        RenderError::Compile(errs.iter().map(|d| map_diagnostic(&world, d)).collect())
    })
}

fn compile_doc_with_template<T: Serialize>(
    template_source: &str,
    payload: &T,
) -> Result<PagedDocument, RenderError> {
    let json_bytes = serde_json::to_vec(payload)?;
    let world = VirtualWorld::new(RESUME_MAIN_TYP.to_string())
        .with_source("/lib.typ", SHARED_LIB_TYP.to_string())
        .with_source("/template.typ", template_source.to_string())
        .with_bytes("/data.json", json_bytes);

    let output = typst::compile::<PagedDocument>(&world);
    output.output.map_err(|errs| {
        RenderError::Compile(errs.iter().map(|d| map_diagnostic(&world, d)).collect())
    })
}

fn premul_to_opaque_white_rgba(mut rgba: Vec<u8>) -> Vec<u8> {
    // tiny_skia outputs premultiplied RGBA; composite over opaque white for straight RGBA8.
    for px in rgba.chunks_exact_mut(4) {
        let a = px[3];
        if a == 0 {
            px[0] = 255;
            px[1] = 255;
            px[2] = 255;
            px[3] = 255;
        } else if a < 255 {
            let bg = 255u16 - a as u16;
            px[0] = (px[0] as u16 + bg).min(255) as u8;
            px[1] = (px[1] as u16 + bg).min(255) as u8;
            px[2] = (px[2] as u16 + bg).min(255) as u8;
            px[3] = 255;
        }
    }
    rgba
}

fn render_doc_pages(doc: &PagedDocument, pixel_per_pt: f32) -> Vec<RenderedPage> {
    let scale = pixel_per_pt.clamp(0.5, 8.0);
    doc.pages
        .iter()
        .enumerate()
        .map(|(page_index, page)| {
            let width_pt = page.frame.width().to_pt() as f32;
            let height_pt = page.frame.height().to_pt() as f32;
            let pixmap = typst_render::render(page, scale);
            let width = pixmap.width();
            let height = pixmap.height();
            let rgba = premul_to_opaque_white_rgba(pixmap.take());
            RenderedPage {
                page_index,
                width,
                height,
                width_pt,
                height_pt,
                rgba,
            }
        })
        .collect()
}

fn compile_with_template<T: Serialize>(
    template_source: &str,
    payload: &T,
) -> Result<(Vec<u8>, usize), RenderError> {
    let doc = compile_doc_with_template(template_source, payload)?;
    let page_count = doc.pages.len();
    let pdf_bytes = typst_pdf::pdf(&doc, &PdfOptions::default()).map_err(|errs| {
        RenderError::PdfExport(errs.iter().map(|d| Diagnostic {
            message: d.message.to_string(),
            hints: d.hints.iter().map(|h| h.to_string()).collect(),
            file: None,
            line: None,
        }).collect())
    })?;

    Ok((pdf_bytes, page_count))
}

fn map_diagnostic(world: &VirtualWorld, d: &SourceDiagnostic) -> Diagnostic {
    let (file, line) = d
        .span
        .id()
        .map(|id| {
            let path = id.vpath().as_rootless_path().display().to_string();
            let line = world
                .source(id)
                .ok()
                .and_then(|s| s.range(d.span))
                .and_then(|r| world.resolve_line(id, r.start));
            (Some(path), line)
        })
        .unwrap_or((None, None));

    Diagnostic {
        message: d.message.to_string(),
        hints: d.hints.iter().map(|h| h.to_string()).collect(),
        file,
        line,
    }
}
