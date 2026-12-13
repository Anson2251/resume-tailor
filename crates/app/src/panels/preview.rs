use crate::icons::{fluent_icon, FluentIcon};
use crate::previewer::{
    PdfPreviewer, PdfSource, PreviewerEvent, TypstPreviewer, TypstRenderOutput, TypstSource,
};
use crate::state::SharedAppState;
use chrono::Utc;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::dock::{BasePanel, Panel, PanelEvent};
use gpui_kit::component::popover::Popover;
use gpui_kit::component::select::{SearchableVec, Select, SelectEvent, SelectItem, SelectState};
use gpui_kit::component::slider::{Slider, SliderEvent, SliderState};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{ActiveTheme, IndexPath, Sizable};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use resume_tailor_core::{
    resolve_letter, resolve_resume, Action, BuiltinSection, Columns, Flow, LayoutPatch,
    LetterStylePatch, MovePosition, PaperSize, Scope, SectionId, SectionPatch, TemplateProvenance,
};
use resume_tailor_render::list_builtin_templates;
use resume_tailor_store::TemplateKind;
use std::path::PathBuf;
use std::sync::Arc;
use uuid::Uuid;

/// What a `PdfPreviewPanel` tab renders.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum PreviewTarget {
    Resume(Scope),
    Letter {
        pulse: String,
        handle: String,
    },
    Snapshot {
        pulse: String,
        handle: String,
        snapshot_id: Uuid,
        is_letter: bool,
    },
    PdfFile(PathBuf),
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct SelectOption {
    value: String,
    label: SharedString,
}

impl SelectOption {
    fn new(value: impl Into<String>, label: impl Into<SharedString>) -> Self {
        Self {
            value: value.into(),
            label: label.into(),
        }
    }
}

impl SelectItem for SelectOption {
    type Value = String;

    fn title(&self) -> SharedString {
        self.label.clone()
    }

    fn value(&self) -> &Self::Value {
        &self.value
    }
}

fn columns_options() -> SearchableVec<SelectOption> {
    SearchableVec::new(vec![
        SelectOption::new("1", "1 Column"),
        SelectOption::new("2", "2 Columns"),
    ])
}

fn font_options() -> SearchableVec<SelectOption> {
    SearchableVec::new(vec![
        SelectOption::new("", "Template default"),
        SelectOption::new("sans", "Sans-serif (Liberation Sans)"),
        SelectOption::new("serif", "Serif (New Computer Modern)"),
        SelectOption::new("mono", "Monospace (DejaVu Sans Mono)"),
    ])
}

fn paper_options() -> SearchableVec<SelectOption> {
    SearchableVec::new(vec![
        SelectOption::new("letter", "US Letter"),
        SelectOption::new("a4", "A4"),
    ])
}

enum PreviewViewer {
    Typst(Entity<TypstPreviewer>),
    Pdf(Entity<PdfPreviewer>),
}

/// Dockable Preview panel wrapping either `TypstPreviewer` (for resumes, letters, snapshots)
/// or `PdfPreviewer` (for external `.pdf` attachments), plus Style & Sections popovers.
pub struct PdfPreviewPanel {
    focus_handle: FocusHandle,
    state: SharedAppState,
    target: PreviewTarget,
    title_label: String,
    viewer: PreviewViewer,
    pushed_version: u64,
    zoom: f32,
    page_count: usize,
    template_select: Entity<SelectState<SearchableVec<SelectOption>>>,
    columns_select: Entity<SelectState<SearchableVec<SelectOption>>>,
    font_select: Entity<SelectState<SearchableVec<SelectOption>>>,
    paper_select: Entity<SelectState<SearchableVec<SelectOption>>>,
    density_slider: Entity<SliderState>,
    synced_controls_version: u64,
    _subs: Vec<Subscription>,
}

impl PdfPreviewPanel {
    pub fn new(
        state: SharedAppState,
        target: PreviewTarget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let title_label = match &target {
            PreviewTarget::Resume(Scope::Master) => "Preview: Master".to_string(),
            PreviewTarget::Resume(Scope::Pulse { pulse }) => format!("Preview: {pulse}"),
            PreviewTarget::Resume(Scope::Job { pulse, handle }) => {
                format!("Preview: {pulse}/{handle}")
            }
            PreviewTarget::Letter { pulse, handle } => format!("Letter PDF: {pulse}/{handle}"),
            PreviewTarget::Snapshot {
                handle, is_letter, ..
            } => {
                if *is_letter {
                    format!("Snapshot Letter: {handle}")
                } else {
                    format!("Snapshot Resume: {handle}")
                }
            }
            PreviewTarget::PdfFile(path) => path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("PDF")
                .to_string(),
        };

        let initial_style = compute_style_snapshot(&state, &target);
        let initial_version = match &target {
            PreviewTarget::PdfFile(_) => 1,
            _ => state.lock().unwrap().version,
        };

        let tpl_items: Vec<SelectOption> = initial_style
            .as_ref()
            .map(|s| {
                s.templates
                    .iter()
                    .map(|(id, name)| SelectOption::new(id.clone(), name.clone()))
                    .collect()
            })
            .unwrap_or_default();
        let tpl_idx = initial_style.as_ref().and_then(|s| {
            tpl_items
                .iter()
                .position(|o| o.value == s.template)
                .map(IndexPath::new)
        });
        let template_select = cx.new(|cx| {
            SelectState::new(SearchableVec::new(tpl_items), tpl_idx, window, cx)
        });

        let col_idx = initial_style.as_ref().and_then(|s| {
            s.columns.map(|c| match c {
                Columns::One => IndexPath::new(0),
                Columns::Two => IndexPath::new(1),
            })
        });
        let columns_select =
            cx.new(|cx| SelectState::new(columns_options(), col_idx, window, cx));

        let font_idx = initial_style.as_ref().map(|s| match s.font.as_deref() {
            Some("sans") => IndexPath::new(1),
            Some("serif") => IndexPath::new(2),
            Some("mono") => IndexPath::new(3),
            _ => IndexPath::new(0),
        });
        let font_select = cx.new(|cx| SelectState::new(font_options(), font_idx, window, cx));

        let paper_idx = initial_style.as_ref().map(|s| match s.paper {
            PaperSize::Letter => IndexPath::new(0),
            PaperSize::A4 => IndexPath::new(1),
        });
        let paper_select = cx.new(|cx| SelectState::new(paper_options(), paper_idx, window, cx));

        let initial_density = initial_style.as_ref().map(|s| s.density).unwrap_or(1.0);
        let density_slider = cx.new(|_| {
            SliderState::new()
                .min(0.75)
                .max(1.25)
                .step(0.02)
                .default_value(initial_density)
        });

        let sub_tpl = cx.subscribe(
            &template_select,
            |this: &mut Self, _, ev: &SelectEvent<SearchableVec<SelectOption>>, cx| {
                let SelectEvent::Confirm(Some(tpl_id)) = ev else {
                    return;
                };
                if let Some(info) = this.style_snapshot() {
                    if info.template == *tpl_id {
                        return;
                    }
                    {
                        let mut guard = this.state.lock().unwrap();
                        if info.is_letter {
                            let _ = guard.apply_action(Action::SetLetterStyle {
                                scope: info.scope,
                                patch: LetterStylePatch {
                                    template: Some(tpl_id.clone()),
                                    ..Default::default()
                                },
                            });
                        } else {
                            let _ = guard.apply_action(Action::SetLayoutStyle {
                                scope: info.scope,
                                patch: LayoutPatch {
                                    template: Some(tpl_id.clone()),
                                    ..Default::default()
                                },
                            });
                        }
                    }
                    this.invalidate(cx);
                    cx.notify();
                }
            },
        );

        let sub_cols = cx.subscribe(
            &columns_select,
            |this: &mut Self, _, ev: &SelectEvent<SearchableVec<SelectOption>>, cx| {
                let SelectEvent::Confirm(Some(val)) = ev else {
                    return;
                };
                let cols = if val == "2" {
                    Columns::Two
                } else {
                    Columns::One
                };
                if let Some(info) = this.style_snapshot() {
                    if info.is_letter || info.columns == Some(cols) {
                        return;
                    }
                    {
                        let mut guard = this.state.lock().unwrap();
                        let _ = guard.apply_action(Action::SetLayoutStyle {
                            scope: info.scope,
                            patch: LayoutPatch {
                                columns: Some(cols),
                                ..Default::default()
                            },
                        });
                    }
                    this.invalidate(cx);
                    cx.notify();
                }
            },
        );

        let sub_font = cx.subscribe(
            &font_select,
            |this: &mut Self, _, ev: &SelectEvent<SearchableVec<SelectOption>>, cx| {
                let SelectEvent::Confirm(Some(val)) = ev else {
                    return;
                };
                let next_font = if val.is_empty() {
                    None
                } else {
                    Some(val.clone())
                };
                if let Some(info) = this.style_snapshot() {
                    if info.font == next_font {
                        return;
                    }
                    {
                        let mut guard = this.state.lock().unwrap();
                        if info.is_letter {
                            let _ = guard.apply_action(Action::SetLetterStyle {
                                scope: info.scope,
                                patch: LetterStylePatch {
                                    font: Some(next_font),
                                    ..Default::default()
                                },
                            });
                        } else {
                            let _ = guard.apply_action(Action::SetLayoutStyle {
                                scope: info.scope,
                                patch: LayoutPatch {
                                    font: Some(next_font),
                                    ..Default::default()
                                },
                            });
                        }
                    }
                    this.invalidate(cx);
                    cx.notify();
                }
            },
        );

        let sub_paper = cx.subscribe(
            &paper_select,
            |this: &mut Self, _, ev: &SelectEvent<SearchableVec<SelectOption>>, cx| {
                let SelectEvent::Confirm(Some(val)) = ev else {
                    return;
                };
                let paper = if val == "a4" {
                    PaperSize::A4
                } else {
                    PaperSize::Letter
                };
                if let Some(info) = this.style_snapshot() {
                    if info.paper == paper {
                        return;
                    }
                    {
                        let mut guard = this.state.lock().unwrap();
                        if info.is_letter {
                            let _ = guard.apply_action(Action::SetLetterStyle {
                                scope: info.scope,
                                patch: LetterStylePatch {
                                    paper: Some(paper),
                                    ..Default::default()
                                },
                            });
                        } else {
                            let _ = guard.apply_action(Action::SetLayoutStyle {
                                scope: info.scope,
                                patch: LayoutPatch {
                                    paper: Some(paper),
                                    ..Default::default()
                                },
                            });
                        }
                    }
                    this.invalidate(cx);
                    cx.notify();
                }
            },
        );

        let sub_density = cx.subscribe(&density_slider, |this: &mut Self, _, ev: &SliderEvent, cx| {
            let SliderEvent::Change(val) = ev else {
                return;
            };
            let next = (val.end() * 100.0).round() / 100.0;
            let info = this.style_snapshot();
            if let Some(info) = info {
                {
                    let mut guard = this.state.lock().unwrap();
                    if info.is_letter {
                        let _ = guard.apply_action(Action::SetLetterStyle {
                            scope: info.scope,
                            patch: LetterStylePatch {
                                density: Some(next),
                                ..Default::default()
                            },
                        });
                    } else {
                        let _ = guard.apply_action(Action::SetLayoutStyle {
                            scope: info.scope,
                            patch: LayoutPatch {
                                density: Some(next),
                                ..Default::default()
                            },
                        });
                    }
                }
                this.invalidate(cx);
                cx.notify();
            }
        });

        let (viewer, viewer_sub) = match &target {
            PreviewTarget::PdfFile(path) => {
                let p = path.clone();
                let ent = cx.new(|cx| {
                    let mut v = PdfPreviewer::new();
                    v.set_source(PdfSource::File(p), true, cx);
                    v
                });
                let sub = cx.subscribe(&ent, |this: &mut Self, _, ev: &PreviewerEvent, cx| {
                    this.handle_previewer_event(ev, cx);
                });
                (PreviewViewer::Pdf(ent), sub)
            }
            _ => {
                let ent = cx.new(|_| TypstPreviewer::new());
                let sub = cx.subscribe(&ent, |this: &mut Self, _, ev: &PreviewerEvent, cx| {
                    this.handle_previewer_event(ev, cx);
                });
                (PreviewViewer::Typst(ent), sub)
            }
        };

        let mut this = Self {
            focus_handle: cx.focus_handle(),
            state,
            target,
            title_label,
            viewer,
            pushed_version: u64::MAX,
            zoom: 1.0,
            page_count: 0,
            template_select,
            columns_select,
            font_select,
            paper_select,
            density_slider,
            synced_controls_version: initial_version,
            _subs: vec![
                sub_tpl,
                sub_cols,
                sub_font,
                sub_paper,
                sub_density,
                viewer_sub,
            ],
        };
        this.sync_viewer_source(true, cx);
        this
    }

    fn handle_previewer_event(&mut self, ev: &PreviewerEvent, cx: &mut Context<Self>) {
        match ev {
            PreviewerEvent::ZoomChanged(z) => {
                self.zoom = *z;
            }
            PreviewerEvent::RenderFinished { page_count, .. } => {
                self.page_count = *page_count;
            }
        }
        cx.notify();
    }

    /// Force the underlying previewer to re-render on the next frame.
    pub fn invalidate(&mut self, cx: &mut Context<Self>) {
        self.pushed_version = u64::MAX;
        if let PreviewViewer::Typst(ent) = &self.viewer {
            ent.update(cx, |v, cx| v.invalidate(false, cx));
        }
    }

    /// Push the latest Typst source revision into `TypstPreviewer` when `AppState.version` changes.
    fn sync_viewer_source(&mut self, immediate: bool, cx: &mut Context<Self>) {
        let PreviewViewer::Typst(ent) = &self.viewer else {
            return;
        };
        let current_ver = self.state.lock().unwrap().version;
        if self.pushed_version == current_ver {
            return;
        }
        self.pushed_version = current_ver;
        let state = self.state.clone();
        let target = self.target.clone();
        let source = TypstSource {
            revision: current_ver,
            render: Arc::new(move |pixel_per_pt| {
                render_typst_target(state.clone(), target.clone(), pixel_per_pt)
            }),
        };
        ent.update(cx, |v, cx| v.set_source(source, immediate, cx));
    }

    fn is_loading(&self, cx: &App) -> bool {
        match &self.viewer {
            PreviewViewer::Typst(ent) => ent.read(cx).is_loading(),
            PreviewViewer::Pdf(ent) => ent.read(cx).is_loading(),
        }
    }

    fn set_viewer_zoom(&mut self, next: f32, cx: &mut Context<Self>) {
        match &self.viewer {
            PreviewViewer::Typst(ent) => {
                ent.update(cx, |v, cx| v.set_zoom(next, cx));
                self.zoom = ent.read(cx).zoom();
            }
            PreviewViewer::Pdf(ent) => {
                ent.update(cx, |v, cx| v.set_zoom(next, cx));
                self.zoom = ent.read(cx).zoom();
            }
        }
        cx.notify();
    }

    fn reset_viewer(&mut self, cx: &mut Context<Self>) {
        match &self.viewer {
            PreviewViewer::Typst(ent) => ent.update(cx, |v, cx| v.reset_view(cx)),
            PreviewViewer::Pdf(ent) => ent.update(cx, |v, cx| v.reset_view(cx)),
        }
    }

    fn style_snapshot(&self) -> Option<EditableStyleInfo> {
        compute_style_snapshot(&self.state, &self.target)
    }

    fn sync_controls_if_needed(&mut self, info: &EditableStyleInfo, window: &mut Window, cx: &mut Context<Self>) {
        let cur_ver = self.state.lock().unwrap().version;
        if self.synced_controls_version == cur_ver {
            return;
        }
        self.synced_controls_version = cur_ver;

        let tpl_items: Vec<SelectOption> = info
            .templates
            .iter()
            .map(|(id, name)| SelectOption::new(id.clone(), name.clone()))
            .collect();
        self.template_select.update(cx, |sel, cx| {
            sel.set_items(SearchableVec::new(tpl_items), window, cx);
            sel.set_selected_value(&info.template, window, cx);
        });
        if let Some(cols) = info.columns {
            let col_val = match cols {
                Columns::One => "1".to_string(),
                Columns::Two => "2".to_string(),
            };
            self.columns_select.update(cx, |sel, cx| {
                sel.set_selected_value(&col_val, window, cx);
            });
        }
        let font_val = info.font.clone().unwrap_or_default();
        self.font_select.update(cx, |sel, cx| {
            sel.set_selected_value(&font_val, window, cx);
        });
        let paper_val = match info.paper {
            PaperSize::Letter => "letter".to_string(),
            PaperSize::A4 => "a4".to_string(),
        };
        self.paper_select.update(cx, |sel, cx| {
            sel.set_selected_value(&paper_val, window, cx);
        });
    }
}

fn compute_style_snapshot(state: &SharedAppState, target: &PreviewTarget) -> Option<EditableStyleInfo> {
    let guard = state.lock().unwrap();
    match target {
        PreviewTarget::Resume(scope) => {
            let eff = match scope {
                Scope::Master => resolve_resume(&guard.workspace.master, None, None),
                Scope::Pulse { pulse } => resolve_resume(
                    &guard.workspace.master,
                    guard.workspace.pulses.get(pulse),
                    None,
                ),
                Scope::Job { pulse, handle } => resolve_resume(
                    &guard.workspace.master,
                    guard.workspace.pulses.get(pulse),
                    guard
                        .workspace
                        .jobs
                        .get(&(pulse.clone(), handle.clone())),
                ),
            };
            let mut tpls: Vec<(String, String)> = list_builtin_templates(TemplateKind::Resume)
                .into_iter()
                .map(|m| (m.id, m.name))
                .collect();
            if let Ok(user_tpls) = guard.template_store.list() {
                for m in user_tpls {
                    if m.kind == TemplateKind::Resume {
                        tpls.push((m.id, m.name));
                    }
                }
            }
            let sections: Vec<SectionSnapshot> = eff
                .sections
                .iter()
                .map(|s| SectionSnapshot {
                    id: s.id.clone(),
                    title: s.title.value.clone(),
                    visible: s.visible.value,
                    direction: s.direction.value,
                    is_summary: s.id.as_builtin() == Some(BuiltinSection::Summary),
                })
                .collect();
            Some(EditableStyleInfo {
                scope: scope.clone(),
                is_letter: false,
                template: eff.style.template.value,
                accent: eff.style.accent.value,
                font: eff.style.font.value,
                columns: Some(eff.style.columns.value),
                density: eff.style.density.value,
                paper: eff.style.paper.value,
                templates: tpls,
                sections,
            })
        }
        PreviewTarget::Letter { pulse, handle } => {
            let job = guard
                .workspace
                .jobs
                .get(&(pulse.clone(), handle.clone()))?;
            let eff = resolve_letter(
                &guard.workspace.master,
                guard.workspace.pulses.get(pulse),
                job,
                Utc::now(),
            );
            let mut tpls: Vec<(String, String)> = list_builtin_templates(TemplateKind::Letter)
                .into_iter()
                .map(|m| (m.id, m.name))
                .collect();
            if let Ok(user_tpls) = guard.template_store.list() {
                for m in user_tpls {
                    if m.kind == TemplateKind::Letter {
                        tpls.push((m.id, m.name));
                    }
                }
            }
            Some(EditableStyleInfo {
                scope: Scope::Job {
                    pulse: pulse.clone(),
                    handle: handle.clone(),
                },
                is_letter: true,
                template: eff.style.template.value,
                accent: eff.style.accent.value,
                font: eff.style.font.value,
                columns: None,
                density: eff.style.density.value,
                paper: eff.style.paper.value,
                templates: tpls,
                sections: Vec::new(),
            })
        }
        PreviewTarget::Snapshot { .. } | PreviewTarget::PdfFile(_) => None,
    }
}

/// Runs entirely on GPUI's background thread pool (via `TypstPreviewer`).
fn render_typst_target(
    state: SharedAppState,
    target: PreviewTarget,
    pixel_per_pt: f32,
) -> Result<TypstRenderOutput, String> {
    enum CompileInput {
        Resume(
            resume_tailor_core::EffectiveResume,
            Option<(String, TemplateProvenance)>,
        ),
        Letter(
            resume_tailor_core::EffectiveLetter,
            Option<(String, TemplateProvenance)>,
        ),
    }

    let (template_store, input) = {
        let guard = state.lock().unwrap();
        let tstore = guard.template_store.clone();
        let inp = match &target {
            PreviewTarget::Resume(scope) => {
                let eff = match scope {
                    Scope::Master => resolve_resume(&guard.workspace.master, None, None),
                    Scope::Pulse { pulse } => resolve_resume(
                        &guard.workspace.master,
                        guard.workspace.pulses.get(pulse),
                        None,
                    ),
                    Scope::Job { pulse, handle } => resolve_resume(
                        &guard.workspace.master,
                        guard.workspace.pulses.get(pulse),
                        guard
                            .workspace
                            .jobs
                            .get(&(pulse.clone(), handle.clone())),
                    ),
                };
                CompileInput::Resume(eff, None)
            }
            PreviewTarget::Letter { pulse, handle } => {
                let Some(job) = guard
                    .workspace
                    .jobs
                    .get(&(pulse.clone(), handle.clone()))
                else {
                    return Err("Job not found".into());
                };
                let eff = resolve_letter(
                    &guard.workspace.master,
                    guard.workspace.pulses.get(pulse),
                    job,
                    Utc::now(),
                );
                CompileInput::Letter(eff, None)
            }
            PreviewTarget::Snapshot {
                pulse,
                handle,
                snapshot_id,
                is_letter,
            } => {
                let Some(snap) = guard
                    .workspace
                    .jobs
                    .get(&(pulse.clone(), handle.clone()))
                    .and_then(|j| j.snapshots.iter().find(|s| &s.id == snapshot_id))
                else {
                    return Err("Snapshot not found".into());
                };
                if *is_letter {
                    let ov = match &snap.letter_template {
                        TemplateProvenance::Custom { source, .. } => {
                            Some((source.clone(), snap.letter_template.clone()))
                        }
                        TemplateProvenance::Builtin { .. } => None,
                    };
                    CompileInput::Letter(snap.letter.clone(), ov)
                } else {
                    let ov = match &snap.resume_template {
                        TemplateProvenance::Custom { source, .. } => {
                            Some((source.clone(), snap.resume_template.clone()))
                        }
                        TemplateProvenance::Builtin { .. } => None,
                    };
                    CompileInput::Resume(snap.resume.clone(), ov)
                }
            }
            PreviewTarget::PdfFile(_) => return Err("PdfFile uses PdfPreviewer".into()),
        };
        (tstore, inp)
    };

    let engine = resume_tailor_render::RenderEngine::new(Some(template_store));
    let preview = match input {
        CompileInput::Resume(eff, ov) => {
            let ov_ref = ov.as_ref().map(|(s, p)| (s.as_str(), p.clone()));
            engine.render_resume_preview(&eff, ov_ref, pixel_per_pt)
        }
        CompileInput::Letter(eff, ov) => {
            let ov_ref = ov.as_ref().map(|(s, p)| (s.as_str(), p.clone()));
            engine.render_letter_preview(&eff, ov_ref, pixel_per_pt)
        }
    }
    .map_err(|e| e.to_string())?;

    let field_errors: Vec<String> = preview
        .field_errors
        .iter()
        .map(|fe| {
            format!(
                "{}.{}: {}",
                fe.item_id.as_deref().unwrap_or("doc"),
                fe.field,
                fe.diagnostic.message
            )
        })
        .collect();

    Ok(TypstRenderOutput {
        preview,
        field_errors,
    })
}

#[derive(Clone)]
struct SectionSnapshot {
    id: SectionId,
    title: String,
    visible: bool,
    direction: Flow,
    is_summary: bool,
}

#[derive(Clone)]
struct EditableStyleInfo {
    scope: Scope,
    is_letter: bool,
    template: String,
    accent: String,
    font: Option<String>,
    columns: Option<Columns>,
    density: f32,
    paper: PaperSize,
    templates: Vec<(String, String)>,
    sections: Vec<SectionSnapshot>,
}

impl EventEmitter<PanelEvent> for PdfPreviewPanel {}

impl Focusable for PdfPreviewPanel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl BasePanel for PdfPreviewPanel {
    fn panel_name(&self) -> &'static str {
        "PdfPreviewPanel"
    }
}

impl Panel for PdfPreviewPanel {
    fn title(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.title_label.clone()
    }

    fn tab_name(&self, _: &App) -> Option<SharedString> {
        Some(self.title_label.clone().into())
    }

    fn inner_padding(&self, _: &App) -> bool {
        false
    }
}

impl Render for PdfPreviewPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync_viewer_source(false, cx);
        let theme = cx.theme().clone();
        let style_info = self.style_snapshot();
        let self_entity = cx.entity().clone();

        // Top toolbar (old popover UX: Template popover, Columns toggle, Style popover, Zoom controls)
        let mut left_controls = div().flex().items_center().gap_2();

        if let Some(info) = style_info {
            self.sync_controls_if_needed(&info, window, cx);

            let cur_tpl_name = info
                .templates
                .iter()
                .find(|(id, _)| id == &info.template)
                .map(|(_, n)| n.clone())
                .unwrap_or_else(|| info.template.clone());

            // Unified Style & Layout Popover (Select dropdowns + Accent swatches + Density slider)
            let st_style = self.state.clone();
            let ent_style = self_entity.clone();
            let style_info_pop = info.clone();
            let template_select = self.template_select.clone();
            let columns_select = self.columns_select.clone();
            let font_select = self.font_select.clone();
            let paper_select = self.paper_select.clone();
            let density_slider = self.density_slider.clone();

            left_controls = left_controls.child(
                Popover::new("preview-style-popover")
                    .trigger(
                        Button::new("btn-style-trigger")
                            .small()
                            .label(format!("Style · {cur_tpl_name}")),
                    )
                    .content(move |_, _, cx| {
                        let t = cx.theme().clone();

                        // Accent swatches
                        let accents = [
                            "#1e3a5f", "#0f766e", "#1d4ed8", "#7c3aed", "#b91c1c", "#334155",
                        ];
                        let mut swatch_row = div().flex().items_center().gap_2();
                        for (idx, hex) in accents.iter().enumerate() {
                            let hex_str = (*hex).to_string();
                            let parsed = u32::from_str_radix(&hex[1..], 16).unwrap_or(0x1e3a5f);
                            let active = style_info_pop.accent.eq_ignore_ascii_case(hex);
                            let st = st_style.clone();
                            let ent = ent_style.clone();
                            let scope = style_info_pop.scope.clone();
                            let is_letter = style_info_pop.is_letter;
                            swatch_row = swatch_row.child(
                                div()
                                    .id(ElementId::Name(format!("pop-acc-{idx}").into()))
                                    .w(px(20.0))
                                    .h(px(20.0))
                                    .rounded_full()
                                    .bg(rgb(parsed))
                                    .cursor_pointer()
                                    .when(active, |d| d.border_2().border_color(t.foreground))
                                    .on_click(move |_, _, cx| {
                                        {
                                            let mut guard = st.lock().unwrap();
                                            if is_letter {
                                                let _ = guard.apply_action(Action::SetLetterStyle {
                                                    scope: scope.clone(),
                                                    patch: LetterStylePatch {
                                                        accent: Some(hex_str.clone()),
                                                        ..Default::default()
                                                    },
                                                });
                                            } else {
                                                let _ = guard.apply_action(Action::SetLayoutStyle {
                                                    scope: scope.clone(),
                                                    patch: LayoutPatch {
                                                        accent: Some(hex_str.clone()),
                                                        ..Default::default()
                                                    },
                                                });
                                            }
                                        }
                                        ent.update(cx, |panel, cx| {
                                            panel.invalidate(cx);
                                            cx.notify();
                                        });
                                    }),
                            );
                        }

                        // Density slider (gated by 50ms debounce)
                        let cur_d = style_info_pop.density;
                        let density_row = div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(t.muted_foreground)
                                            .child("DENSITY"),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(t.popover_foreground)
                                            .child(format!("{:.0}%", cur_d * 100.0)),
                                    ),
                            )
                            .child(Slider::new(&density_slider));

                        div()
                            .w(px(260.0))
                            .flex()
                            .flex_col()
                            .gap_3()
                            .p_2()
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap_1()
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(t.muted_foreground)
                                            .child("TEMPLATE"),
                                    )
                                    .child(Select::new(&template_select).small()),
                            )
                            .when(style_info_pop.columns.is_some(), |d| {
                                d.child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap_1()
                                        .child(
                                            div()
                                                .text_xs()
                                                .font_weight(FontWeight::BOLD)
                                                .text_color(t.muted_foreground)
                                                .child("COLUMNS"),
                                        )
                                        .child(Select::new(&columns_select).small()),
                                )
                            })
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap_1p5()
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(t.muted_foreground)
                                            .child("ACCENT COLOR"),
                                    )
                                    .child(swatch_row),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap_1()
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(t.muted_foreground)
                                            .child("FONT"),
                                    )
                                    .child(Select::new(&font_select).small()),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap_1()
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(t.muted_foreground)
                                            .child("PAPER SIZE"),
                                    )
                                    .child(Select::new(&paper_select).small()),
                            )
                            .child(density_row)
                    }),
            );

            // Per-section layout popover (visibility, reorder, and 1-col / 2-col per section)
            if !info.is_letter && !info.sections.is_empty() {
                let vis_count = info.sections.iter().filter(|s| s.visible).count();
                let total_count = info.sections.len();
                let st_secs = self.state.clone();
                let ent_secs = self_entity.clone();
                let scope_secs = info.scope.clone();
                let secs_list = info.sections.clone();

                left_controls = left_controls.child(
                    Popover::new("preview-sections-popover")
                        .trigger(
                            Button::new("btn-sections-trigger")
                                .small()
                                .label(format!("Sections · {vis_count}/{total_count}")),
                        )
                        .content(move |_, _, cx| {
                            let t = cx.theme().clone();
                            let mut list = div()
                                .w(px(290.0))
                                .flex()
                                .flex_col()
                                .gap_1p5()
                                .p_2()
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(t.muted_foreground)
                                        .child("SECTIONS & COLUMNS"),
                                );

                            for (idx, sec) in secs_list.iter().enumerate() {
                                let sec_id_vis = sec.id.clone();
                                let sec_id_flow = sec.id.clone();
                                let sec_id_up = sec.id.clone();
                                let sec_id_dn = sec.id.clone();
                                let prev_id = if idx > 0 {
                                    Some(secs_list[idx - 1].id.clone())
                                } else {
                                    None
                                };
                                let next_id = if idx + 1 < secs_list.len() {
                                    Some(secs_list[idx + 1].id.clone())
                                } else {
                                    None
                                };
                                let is_two_col = sec.direction == Flow::Row;
                                let next_flow = if is_two_col { Flow::Col } else { Flow::Row };
                                let st_v = st_secs.clone();
                                let ent_v = ent_secs.clone();
                                let sc_v = scope_secs.clone();
                                let st_f = st_secs.clone();
                                let ent_f = ent_secs.clone();
                                let sc_f = scope_secs.clone();

                                let row = div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap_2()
                                    .px_2()
                                    .py_1()
                                    .rounded_md()
                                    .bg(t.secondary.opacity(0.45))
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap_2()
                                            .min_w_0()
                                            .flex_1()
                                            .child(
                                                Switch::new(ElementId::Name(
                                                    format!("pop-sec-vis-{idx}").into(),
                                                ))
                                                .small()
                                                .checked(sec.visible)
                                                .on_click(move |checked: &bool, _, cx| {
                                                    {
                                                        let mut guard = st_v.lock().unwrap();
                                                        let _ = guard.apply_action(
                                                            Action::SetSectionSettings {
                                                                scope: sc_v.clone(),
                                                                section_id: sec_id_vis.clone(),
                                                                patch: SectionPatch {
                                                                    visible: Some(*checked),
                                                                    ..Default::default()
                                                                },
                                                            },
                                                        );
                                                    }
                                                    ent_v.update(cx, |panel, cx| {
                                                        panel.invalidate(cx);
                                                        cx.notify();
                                                    });
                                                }),
                                            )
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .font_weight(FontWeight::MEDIUM)
                                                    .text_color(if sec.visible {
                                                        t.popover_foreground
                                                    } else {
                                                        t.muted_foreground
                                                    })
                                                    .truncate()
                                                    .child(sec.title.clone()),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap_1()
                                            .when(!sec.is_summary, |d| {
                                                d.child(
                                                    div()
                                                        .id(ElementId::Name(
                                                            format!("pop-sec-flow-{idx}").into(),
                                                        ))
                                                        .px_1p5()
                                                        .py_0p5()
                                                        .rounded_sm()
                                                        .bg(if is_two_col {
                                                            t.primary
                                                        } else {
                                                            t.secondary
                                                        })
                                                        .text_color(if is_two_col {
                                                            t.primary_foreground
                                                        } else {
                                                            t.secondary_foreground
                                                        })
                                                        .text_xs()
                                                        .cursor_pointer()
                                                        .child(if is_two_col { "2 Col" } else { "1 Col" })
                                                        .on_click(move |_, _, cx| {
                                                            {
                                                                let mut guard = st_f.lock().unwrap();
                                                                let _ = guard.apply_action(
                                                                    Action::SetSectionSettings {
                                                                        scope: sc_f.clone(),
                                                                        section_id: sec_id_flow
                                                                            .clone(),
                                                                        patch: SectionPatch {
                                                                            direction: Some(
                                                                                next_flow,
                                                                            ),
                                                                            ..Default::default()
                                                                        },
                                                                    },
                                                                );
                                                            }
                                                            ent_f.update(cx, |panel, cx| {
                                                                panel.invalidate(cx);
                                                                cx.notify();
                                                            });
                                                        }),
                                                )
                                            })
                                            .when_some(prev_id, |d, target_id| {
                                                let st_u = st_secs.clone();
                                                let ent_u = ent_secs.clone();
                                                let sc_u = scope_secs.clone();
                                                d.child(
                                                    div()
                                                        .id(ElementId::Name(
                                                            format!("pop-sec-up-{idx}").into(),
                                                        ))
                                                        .px_1()
                                                        .py_0p5()
                                                        .rounded_sm()
                                                        .bg(t.secondary)
                                                        .text_color(t.secondary_foreground)
                                                        .text_xs()
                                                        .cursor_pointer()
                                                        .child("↑")
                                                        .on_click(move |_, _, cx| {
                                                            {
                                                                let mut guard = st_u.lock().unwrap();
                                                                let _ = guard.apply_action(
                                                                    Action::MoveSection {
                                                                        scope: sc_u.clone(),
                                                                        section_id: sec_id_up
                                                                            .clone(),
                                                                        position:
                                                                            MovePosition::Before(
                                                                                target_id.clone(),
                                                                            ),
                                                                    },
                                                                );
                                                            }
                                                            ent_u.update(cx, |panel, cx| {
                                                                panel.invalidate(cx);
                                                                cx.notify();
                                                            });
                                                        }),
                                                )
                                            })
                                            .when_some(next_id, |d, target_id| {
                                                let st_d = st_secs.clone();
                                                let ent_d = ent_secs.clone();
                                                let sc_d = scope_secs.clone();
                                                d.child(
                                                    div()
                                                        .id(ElementId::Name(
                                                            format!("pop-sec-dn-{idx}").into(),
                                                        ))
                                                        .px_1()
                                                        .py_0p5()
                                                        .rounded_sm()
                                                        .bg(t.secondary)
                                                        .text_color(t.secondary_foreground)
                                                        .text_xs()
                                                        .cursor_pointer()
                                                        .child("↓")
                                                        .on_click(move |_, _, cx| {
                                                            {
                                                                let mut guard = st_d.lock().unwrap();
                                                                let _ = guard.apply_action(
                                                                    Action::MoveSection {
                                                                        scope: sc_d.clone(),
                                                                        section_id: sec_id_dn
                                                                            .clone(),
                                                                        position:
                                                                            MovePosition::After(
                                                                                target_id.clone(),
                                                                            ),
                                                                    },
                                                                );
                                                            }
                                                            ent_d.update(cx, |panel, cx| {
                                                                panel.invalidate(cx);
                                                                cx.notify();
                                                            });
                                                        }),
                                                )
                                            }),
                                    );
                                list = list.child(row);
                            }

                            list
                        }),
                );
            }
        }

        // Right toolbar controls: Page count + Zoom controls (- / 100% / +) + compiling spinner
        let is_compiling = self.is_loading(cx);
        let right_controls = div()
            .flex()
            .items_center()
            .gap_1p5()
            .child(
                div()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(format!("{}p", self.page_count)),
            )
            .child(
                Button::new("zoom-out-btn")
                    .ghost()
                    .xsmall()
                    .tooltip("Zoom Out")
                    .child(fluent_icon(
                        FluentIcon::Subtract,
                        theme.secondary_foreground,
                    ))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.set_viewer_zoom(this.zoom - 0.1, cx);
                    })),
            )
            .child(
                div()
                    .id("zoom-reset-btn")
                    .px_2()
                    .py_0p5()
                    .rounded_sm()
                    .bg(theme.secondary)
                    .text_color(theme.secondary_foreground)
                    .text_xs()
                    .cursor_pointer()
                    .child(format!("{}%", (self.zoom * 100.0).round() as i32))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.reset_viewer(cx);
                    })),
            )
            .child(
                Button::new("zoom-in-btn")
                    .ghost()
                    .xsmall()
                    .tooltip("Zoom In")
                    .child(fluent_icon(FluentIcon::Add, theme.secondary_foreground))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.set_viewer_zoom(this.zoom + 0.1, cx);
                    })),
            )
            .child(
                div()
                    .w(px(16.0))
                    .h(px(16.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .when(is_compiling, |d| {
                        d.child(Spinner::new().xsmall().color(theme.muted_foreground))
                    }),
            );

        let toolbar = div()
            .flex()
            .items_center()
            .justify_between()
            .gap_2()
            .px_3()
            .py_1p5()
            .bg(theme.tab_bar)
            .border_b_1()
            .border_color(theme.border)
            .child(left_controls)
            .child(right_controls);

        let viewer_el: AnyElement = match &self.viewer {
            PreviewViewer::Typst(ent) => ent.clone().into_any_element(),
            PreviewViewer::Pdf(ent) => ent.clone().into_any_element(),
        };

        div()
            .id("pdf-preview-root")
            .size_full()
            .min_w_0()
            .min_h_0()
            .overflow_hidden()
            .flex()
            .flex_col()
            .bg(theme.muted)
            .text_color(theme.foreground)
            .child(toolbar)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .min_h_0()
                    .overflow_hidden()
                    .size_full()
                    .child(viewer_el),
            )
    }
}
