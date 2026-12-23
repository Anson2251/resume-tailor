use crate::icons::{fluent_icon, FluentIcon};
use crate::panels::dialogs::open_confirm_delete_dialog;
use crate::previewer::{PreviewerEvent, TypstPreviewer, TypstRenderOutput, TypstSource};
use crate::state::{sample_showcase_data, SharedAppState};
use chrono::Utc;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::dock::{BasePanel, Panel, PanelEvent};
use gpui_kit::component::input::{Input, InputEvent, InputState, Textarea, TextareaState};
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{ActiveTheme, Sizable, Theme};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use resume_tailor_core::{resolve_letter, resolve_resume, TemplateProvenance};
use resume_tailor_render::{get_builtin_template, list_builtin_templates};
use resume_tailor_store::{TemplateKind, TemplateMeta};
use std::sync::Arc;
use uuid::Uuid;

const DEFAULT_NEW_TEMPLATE_BODY: &str = r#"#import "/lib.typ": *

#let render(data, style) = {
  let accent = parse-accent(style.accent)
  set page(paper: resolve-paper(style.paper), margin: 0.55in)
  set text(font: resolve-font(style.font, "Liberation Sans"), size: 9.8pt * style.density)

  text(size: 1.8em, weight: "bold", fill: accent)[#data.contact.full_name]
  if data.title != "" { linebreak(); text(fill: luma(80))[#data.title] }
  v(0.6em)

  let heading-fn(title) = block(sticky: true, above: 0.7em, below: 0.35em)[
    #text(weight: "bold", fill: accent)[#upper(title)]
    #v(-0.4em)
    #line(length: 100%, stroke: 0.5pt + accent.lighten(50%))
  ]
  render-sections(data, accent, heading-fn, compact: true)
}
"#;

#[derive(Clone, PartialEq, Eq)]
struct SelectedTemplate {
    id: String,
    builtin: bool,
    kind: TemplateKind,
}

/// 3-column App-Level Templates Manager:
/// Left = Template list | Middle (narrow) = Metadata + Code (auto-saved) | Right = Live PDF preview.
pub struct TemplatesPanel {
    focus_handle: FocusHandle,
    state: SharedAppState,
    selected: SelectedTemplate,
    name_input: Entity<InputState>,
    desc_input: Entity<InputState>,
    code_input: Entity<TextareaState>,
    previewer: Entity<TypstPreviewer>,
    preview_rev: u64,
    preview_zoom: f32,
    preview_page_count: usize,
    compile_error: Option<String>,
    save_indicator: String,
    suppress_autosave: bool,
    _subs: Vec<Subscription>,
}

impl TemplatesPanel {
    pub fn new(state: SharedAppState, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let initial = SelectedTemplate {
            id: "compact".into(),
            builtin: true,
            kind: TemplateKind::Resume,
        };

        let name_input = cx.new(|cx| InputState::new(window, cx).placeholder("Template name"));
        let desc_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Short description (optional)"));
        let code_input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .placeholder("Paste Typst template code implementing #let render(data, style) = ...")
        });

        let mut subs = Vec::new();
        for inp in [&name_input, &desc_input] {
            let sub = cx.subscribe_in(inp, window, |this: &mut Self, _, ev: &InputEvent, _, cx| {
                if matches!(ev, InputEvent::Change) && !this.suppress_autosave {
                    this.autosave_and_preview(cx);
                }
            });
            subs.push(sub);
        }
        let code_sub =
            cx.subscribe_in(&code_input, window, |this: &mut Self, _, ev: &InputEvent, _, cx| {
                if matches!(ev, InputEvent::Change) && !this.suppress_autosave {
                    this.autosave_and_preview(cx);
                }
            });
        subs.push(code_sub);

        let previewer = cx.new(|_| TypstPreviewer::new());
        let prev_sub = cx.subscribe(&previewer, |this: &mut Self, _, ev: &PreviewerEvent, cx| {
            match ev {
                PreviewerEvent::ZoomChanged(z) => {
                    this.preview_zoom = *z;
                }
                PreviewerEvent::RenderFinished { page_count, error } => {
                    this.preview_page_count = *page_count;
                    this.compile_error = error.clone();
                }
            }
            cx.notify();
        });
        subs.push(prev_sub);

        let mut this = Self {
            focus_handle: cx.focus_handle(),
            state,
            selected: initial.clone(),
            name_input,
            desc_input,
            code_input,
            previewer,
            preview_rev: 0,
            preview_zoom: 1.0,
            preview_page_count: 0,
            compile_error: None,
            save_indicator: "Built-in (read-only)".into(),
            suppress_autosave: false,
            _subs: subs,
        };
        this.load_selected(initial, window, cx);
        this
    }

    fn load_selected(&mut self, sel: SelectedTemplate, window: &mut Window, cx: &mut Context<Self>) {
        let loaded = if sel.builtin {
            get_builtin_template(sel.kind, &sel.id)
        } else {
            let guard = self.state.lock().unwrap();
            guard.template_store.get(&sel.id).ok()
        };

        let Some(tpl) = loaded else {
            return;
        };

        self.selected = SelectedTemplate {
            id: tpl.meta.id.clone(),
            builtin: tpl.meta.builtin,
            kind: tpl.meta.kind,
        };
        let body = strip_header_comments(&tpl.source);

        self.suppress_autosave = true;
        let name = tpl.meta.name.clone();
        let desc = tpl.meta.description.clone();
        self.name_input
            .update(cx, |st, cx| st.set_value(name, window, cx));
        self.desc_input
            .update(cx, |st, cx| st.set_value(desc, window, cx));
        self.code_input
            .update(cx, |st, cx| st.set_value(body, window, cx));
        self.suppress_autosave = false;

        self.save_indicator = if tpl.meta.builtin {
            "Built-in (read-only)".into()
        } else {
            "Saved".into()
        };
        self.push_preview_source(tpl.source, true, cx);
    }

    fn compose_source(&self, cx: &App) -> String {
        let name = self.name_input.read(cx).value().to_string();
        let desc = self.desc_input.read(cx).value().to_string();
        let body = self.code_input.read(cx).value().to_string();
        let kind_str = match self.selected.kind {
            TemplateKind::Resume => "resume",
            TemplateKind::Letter => "letter",
            TemplateKind::Additional => "additional",
        };
        let mut out = format!(
            "// @name: {}\n// @kind: {}\n// @api: 1\n",
            if name.trim().is_empty() {
                "Untitled"
            } else {
                name.trim()
            },
            kind_str
        );
        if !desc.trim().is_empty() {
            out.push_str(&format!("// @description: {}\n", desc.trim()));
        }
        out.push_str(&body);
        out
    }

    fn autosave_and_preview(&mut self, cx: &mut Context<Self>) {
        let full_source = self.compose_source(cx);
        if !self.selected.builtin {
            let mut guard = self.state.lock().unwrap();
            match guard.template_store.save(&self.selected.id, &full_source) {
                Ok(_) => {
                    guard.version += 1;
                    self.save_indicator = "Auto-saved".into();
                }
                Err(e) => {
                    self.save_indicator = format!("Save error: {e}");
                }
            }
        }
        self.push_preview_source(full_source, false, cx);
    }

    /// Deliver updated template source into the pure `TypstPreviewer`.
    fn push_preview_source(&mut self, full_source: String, immediate: bool, cx: &mut Context<Self>) {
        self.preview_rev = self.preview_rev.wrapping_add(1);
        let rev = self.preview_rev;
        let state = self.state.clone();
        let tpl_id = self.selected.id.clone();
        let tpl_kind = self.selected.kind;

        let source = TypstSource {
            revision: rev,
            render: Arc::new(move |pixel_per_pt| {
                compile_template_preview(
                    state.clone(),
                    tpl_id.clone(),
                    tpl_kind,
                    full_source.clone(),
                    pixel_per_pt,
                )
            }),
        };
        self.previewer.update(cx, |p, cx| {
            p.set_source(source, immediate, cx);
        });
        cx.notify();
    }

    fn create_user_template(
        &mut self,
        name: &str,
        kind: TemplateKind,
        description: &str,
        body: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let new_id = Uuid::new_v4().to_string();
        let kind_str = match kind {
            TemplateKind::Resume => "resume",
            TemplateKind::Letter => "letter",
            TemplateKind::Additional => "additional",
        };
        let mut source = format!("// @name: {name}\n// @kind: {kind_str}\n// @api: 1\n");
        if !description.trim().is_empty() {
            source.push_str(&format!("// @description: {}\n", description.trim()));
        }
        source.push_str(body);

        {
            let mut guard = self.state.lock().unwrap();
            let _ = guard.template_store.save(&new_id, &source);
            guard.version += 1;
        }
        self.load_selected(
            SelectedTemplate {
                id: new_id,
                builtin: false,
                kind,
            },
            window,
            cx,
        );
    }
}

impl EventEmitter<PanelEvent> for TemplatesPanel {}

impl Focusable for TemplatesPanel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl BasePanel for TemplatesPanel {
    fn panel_name(&self) -> &'static str {
        "TemplatesPanel"
    }
}

impl Panel for TemplatesPanel {
    fn title(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        "Templates"
    }

    fn tab_name(&self, _: &App) -> Option<SharedString> {
        Some("Templates".into())
    }
}

impl Render for TemplatesPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let builtin_resume = list_builtin_templates(TemplateKind::Resume);
        let builtin_letter = list_builtin_templates(TemplateKind::Letter);
        let user_templates: Vec<TemplateMeta> = {
            let guard = self.state.lock().unwrap();
            guard.template_store.list().unwrap_or_default()
        };

        // 1. LEFT COLUMN: Template list (220px)
        let mut left_list = div()
            .w(px(220.0))
            .h_full()
            .flex()
            .flex_col()
            .bg(theme.sidebar)
            .border_r_1()
            .border_color(theme.border)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px_3()
                    .py_2()
                    .border_b_1()
                    .border_color(theme.border)
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::BOLD)
                            .text_color(theme.muted_foreground)
                            .child("TEMPLATES"),
                    )
                    .child(
                        div()
                            .id("tpl-new-btn")
                            .px_2()
                            .py_0p5()
                            .rounded_sm()
                            .bg(theme.primary)
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.primary_foreground)
                            .flex()
                            .items_center()
                            .gap_1()
                            .cursor_pointer()
                            .child(fluent_icon(FluentIcon::Add, theme.primary_foreground))
                            .child("New")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.create_user_template(
                                    "Untitled Template",
                                    TemplateKind::Resume,
                                    "",
                                    DEFAULT_NEW_TEMPLATE_BODY,
                                    window,
                                    cx,
                                );
                            })),
                    ),
            );

        let mut list_body = div().flex().flex_col().gap_1().p_2();

        list_body = list_body.child(section_heading(&theme, "CUSTOM"));
        if user_templates.is_empty() {
            list_body = list_body.child(
                div()
                    .px_2()
                    .py_1()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child("None yet"),
            );
        }
        for (idx, meta) in user_templates.iter().enumerate() {
            let active = !self.selected.builtin && self.selected.id == meta.id;
            let sel = SelectedTemplate {
                id: meta.id.clone(),
                builtin: false,
                kind: meta.kind,
            };
            list_body = list_body.child(template_row(
                &theme,
                format!("tpl-user-{idx}"),
                &meta.name,
                meta.kind,
                active,
                cx.listener(move |this, _, window, cx| {
                    this.load_selected(sel.clone(), window, cx);
                }),
            ));
        }

        list_body = list_body.child(section_heading(&theme, "BUILT-IN RESUME"));
        for (idx, meta) in builtin_resume.iter().enumerate() {
            let active = self.selected.builtin
                && self.selected.kind == TemplateKind::Resume
                && self.selected.id == meta.id;
            let sel = SelectedTemplate {
                id: meta.id.clone(),
                builtin: true,
                kind: TemplateKind::Resume,
            };
            list_body = list_body.child(template_row(
                &theme,
                format!("tpl-bi-r-{idx}"),
                &meta.name,
                meta.kind,
                active,
                cx.listener(move |this, _, window, cx| {
                    this.load_selected(sel.clone(), window, cx);
                }),
            ));
        }

        list_body = list_body.child(section_heading(&theme, "BUILT-IN LETTER"));
        for (idx, meta) in builtin_letter.iter().enumerate() {
            let active = self.selected.builtin
                && self.selected.kind == TemplateKind::Letter
                && self.selected.id == meta.id;
            let sel = SelectedTemplate {
                id: meta.id.clone(),
                builtin: true,
                kind: TemplateKind::Letter,
            };
            list_body = list_body.child(template_row(
                &theme,
                format!("tpl-bi-l-{idx}"),
                &meta.name,
                meta.kind,
                active,
                cx.listener(move |this, _, window, cx| {
                    this.load_selected(sel.clone(), window, cx);
                }),
            ));
        }

        left_list = left_list.child(
            div()
                .id("tpl-list-scroll")
                .flex_1()
                .min_h_0()
                .child(list_body)
                .overflow_y_scrollbar(),
        );

        // 2. MIDDLE COLUMN: Narrow metadata + code editor (380px)
        let is_builtin = self.selected.builtin;
        let current_kind = self.selected.kind;
        let current_id = self.selected.id.clone();

        let mut mid_header_actions = div().flex().items_center().gap_2();
        if is_builtin {
            mid_header_actions = mid_header_actions.child(
                div()
                    .id("tpl-duplicate-btn")
                    .px_2()
                    .py_1()
                    .rounded_sm()
                    .bg(theme.secondary)
                    .border_1()
                    .border_color(theme.border)
                    .text_xs()
                    .text_color(theme.secondary_foreground)
                    .flex()
                    .items_center()
                    .gap_1()
                    .cursor_pointer()
                    .child(fluent_icon(FluentIcon::Copy, theme.secondary_foreground))
                    .child("Duplicate to Edit")
                    .on_click(cx.listener(|this, _, window, cx| {
                        let base_name = this.name_input.read(cx).value().to_string();
                        let desc = this.desc_input.read(cx).value().to_string();
                        let body = this.code_input.read(cx).value().to_string();
                        let kind = this.selected.kind;
                        this.create_user_template(
                            &format!("{base_name} Copy"),
                            kind,
                            &desc,
                            &body,
                            window,
                            cx,
                        );
                    })),
            );
        } else {
            let del_id = current_id.clone();
            mid_header_actions = mid_header_actions.child(
                div()
                    .id("tpl-delete-btn")
                    .px_2()
                    .py_1()
                    .rounded_sm()
                    .bg(theme.danger)
                    .text_xs()
                    .text_color(theme.danger_foreground)
                    .flex()
                    .items_center()
                    .gap_1()
                    .cursor_pointer()
                    .child(fluent_icon(FluentIcon::Delete, theme.danger_foreground))
                    .child("Delete")
                    .on_click(cx.listener(move |this, _, window, cx| {
                        let state = this.state.clone();
                        let del_id = del_id.clone();
                        let weak_self = cx.entity().downgrade();
                        open_confirm_delete_dialog(
                            "Delete Template?",
                            format!("Delete custom template \"{del_id}\"?"),
                            "Jobs referencing this template will fall back to the default template. This cannot be undone.",
                            "Delete Template",
                            window,
                            cx,
                            move |window, cx| {
                                {
                                    let mut guard = state.lock().unwrap();
                                    let _ = guard.template_store.delete(&del_id);
                                    guard.version += 1;
                                }
                                let _ = weak_self.update(cx, |view, cx| {
                                    view.load_selected(
                                        SelectedTemplate {
                                            id: "compact".into(),
                                            builtin: true,
                                            kind: TemplateKind::Resume,
                                        },
                                        window,
                                        cx,
                                    );
                                });
                            },
                        );
                    })),
            );
        }

        let mut middle_col = div()
            .w(px(380.0))
            .h_full()
            .flex()
            .flex_col()
            .bg(theme.background)
            .border_r_1()
            .border_color(theme.border)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px_3()
                    .py_2()
                    .bg(theme.tab_bar)
                    .border_b_1()
                    .border_color(theme.border)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .w(px(8.0))
                                    .h(px(8.0))
                                    .rounded_full()
                                    .bg(if self.compile_error.is_some() {
                                        theme.danger
                                    } else {
                                        theme.success
                                    }),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme.muted_foreground)
                                    .child(self.save_indicator.clone()),
                            ),
                    )
                    .child(mid_header_actions),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .p_3()
                    .border_b_1()
                    .border_color(theme.border)
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(theme.muted_foreground)
                                    .child("Name"),
                            )
                            .child(Input::new(&self.name_input).disabled(is_builtin)),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(
                                div()
                                    .flex()
                                    .gap_1()
                                    .child(
                                        div()
                                            .id("tpl-kind-resume")
                                            .px_2()
                                            .py_0p5()
                                            .rounded_sm()
                                            .bg(if current_kind == TemplateKind::Resume {
                                                theme.primary
                                            } else {
                                                theme.secondary
                                            })
                                            .text_color(if current_kind == TemplateKind::Resume {
                                                theme.primary_foreground
                                            } else {
                                                theme.secondary_foreground
                                            })
                                            .text_xs()
                                            .when(!is_builtin, |d| {
                                                d.cursor_pointer().on_click(cx.listener(
                                                    |this, _, _, cx| {
                                                        this.selected.kind = TemplateKind::Resume;
                                                        this.autosave_and_preview(cx);
                                                    },
                                                ))
                                            })
                                            .child("Resume"),
                                    )
                                    .child(
                                        div()
                                            .id("tpl-kind-letter")
                                            .px_2()
                                            .py_0p5()
                                            .rounded_sm()
                                            .bg(if current_kind == TemplateKind::Letter {
                                                theme.primary
                                            } else {
                                                theme.secondary
                                            })
                                            .text_color(if current_kind == TemplateKind::Letter {
                                                theme.primary_foreground
                                            } else {
                                                theme.secondary_foreground
                                            })
                                            .text_xs()
                                            .when(!is_builtin, |d| {
                                                d.cursor_pointer().on_click(cx.listener(
                                                    |this, _, _, cx| {
                                                        this.selected.kind = TemplateKind::Letter;
                                                        this.autosave_and_preview(cx);
                                                    },
                                                ))
                                            })
                                            .child("Letter"),
                                    ),
                            ),
                    )
                    .child(Input::new(&self.desc_input).disabled(is_builtin)),
            );

        if let Some(err) = &self.compile_error {
            middle_col = middle_col.child(
                div()
                    .mx_3()
                    .mt_2()
                    .p_2()
                    .rounded_md()
                    .bg(theme.danger.opacity(0.15))
                    .border_1()
                    .border_color(theme.danger)
                    .text_xs()
                    .text_color(theme.danger)
                    .child(err.clone()),
            );
        }

        middle_col = middle_col.child(
            div()
                .id("tpl-code-scroll")
                .flex_1()
                .min_h_0()
                .w_full()
                .overflow_hidden()
                .p_3()
                .child(Textarea::new(&self.code_input).h_full().disabled(is_builtin)),
        );

        // 3. RIGHT COLUMN: General TypstPreviewer (pan, zoom, 50ms debounced background typst-render)
        let is_rendering = self.previewer.read(cx).is_loading();
        let preview_toolbar = div()
            .flex()
            .items_center()
            .justify_between()
            .px_3()
            .py_1p5()
            .bg(theme.tab_bar)
            .border_b_1()
            .border_color(theme.border)
            .child(
                div()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(format!("Live preview · {}p", self.preview_page_count)),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1p5()
                    .child(
                        Button::new("tpl-zoom-out")
                            .ghost()
                            .xsmall()
                            .tooltip("Zoom Out")
                            .child(fluent_icon(
                                FluentIcon::Subtract,
                                theme.secondary_foreground,
                            ))
                            .on_click(cx.listener(|this, _, _, cx| {
                                let next = this.preview_zoom - 0.1;
                                this.previewer.update(cx, |p, cx| p.set_zoom(next, cx));
                                this.preview_zoom = this.previewer.read(cx).zoom();
                                cx.notify();
                            })),
                    )
                    .child(
                        div()
                            .id("tpl-zoom-reset")
                            .px_1p5()
                            .py_0p5()
                            .rounded_sm()
                            .text_xs()
                            .text_color(theme.foreground)
                            .cursor_pointer()
                            .child(format!("{}%", (self.preview_zoom * 100.0).round() as i32))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.previewer.update(cx, |p, cx| p.reset_view(cx));
                            })),
                    )
                    .child(
                        Button::new("tpl-zoom-in")
                            .ghost()
                            .xsmall()
                            .tooltip("Zoom In")
                            .child(fluent_icon(FluentIcon::Add, theme.secondary_foreground))
                            .on_click(cx.listener(|this, _, _, cx| {
                                let next = this.preview_zoom + 0.1;
                                this.previewer.update(cx, |p, cx| p.set_zoom(next, cx));
                                this.preview_zoom = this.previewer.read(cx).zoom();
                                cx.notify();
                            })),
                    )
                    .child(
                        div()
                            .w(px(16.0))
                            .h(px(16.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .when(is_rendering, |d| {
                                d.child(Spinner::new().xsmall().color(theme.muted_foreground))
                            }),
                    ),
            );

        let right_preview = div()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .h_full()
            .overflow_hidden()
            .flex()
            .flex_col()
            .bg(theme.muted)
            .child(preview_toolbar)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .min_h_0()
                    .overflow_hidden()
                    .size_full()
                    .child(self.previewer.clone()),
            );

        div()
            .id("templates-panel-root")
            .size_full()
            .flex()
            .flex_row()
            .bg(theme.background)
            .text_color(theme.foreground)
            .child(left_list)
            .child(middle_col)
            .child(right_preview)
    }
}

fn section_heading(theme: &Theme, label: &str) -> Div {
    div()
        .mt_2()
        .px_2()
        .text_xs()
        .font_weight(FontWeight::BOLD)
        .text_color(theme.muted_foreground)
        .child(label.to_string())
}

fn template_row(
    theme: &Theme,
    id: String,
    name: &str,
    kind: TemplateKind,
    active: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let badge = match kind {
        TemplateKind::Resume => "R",
        TemplateKind::Letter => "L",
        TemplateKind::Additional => "A",
    };
    div()
        .id(ElementId::Name(id.into()))
        .flex()
        .items_center()
        .justify_between()
        .px_2()
        .py_1p5()
        .rounded_md()
        .cursor_pointer()
        .when(active, |d| {
            d.bg(theme.list_active)
                .border_1()
                .border_color(theme.list_active_border)
        })
        .on_click(on_click)
        .child(
            div()
                .text_xs()
                .font_weight(if active {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::NORMAL
                })
                .text_color(theme.foreground)
                .child(name.to_string()),
        )
        .child(
            div()
                .px_1()
                .rounded_sm()
                .bg(theme.secondary)
                .text_xs()
                .text_color(theme.secondary_foreground)
                .child(badge),
        )
}

fn compile_template_preview(
    state: SharedAppState,
    tpl_id: String,
    kind: TemplateKind,
    full_source: String,
    pixel_per_pt: f32,
) -> Result<TypstRenderOutput, String> {
    let tstore = {
        let guard = state.lock().unwrap();
        guard.template_store.clone()
    };
    let (master, sample_job) = sample_showcase_data();
    let engine = resume_tailor_render::RenderEngine::new(Some(tstore));
    let prov = TemplateProvenance::Custom {
        name: tpl_id,
        api_version: 1,
        source: full_source.clone(),
    };
    let preview = match kind {
        TemplateKind::Resume => {
            let eff = resolve_resume(&master, None, None);
            engine.render_resume_preview(&eff, Some((&full_source, prov)), pixel_per_pt)
        }
        TemplateKind::Letter => {
            let eff = resolve_letter(&master, None, &sample_job, Utc::now());
            engine.render_letter_preview(&eff, Some((&full_source, prov)), pixel_per_pt)
        }
        TemplateKind::Additional => {
            let eff = resume_tailor_core::resolve_additional(
                &master,
                None,
                &sample_job,
                Utc::now(),
            );
            engine.render_additional_preview(&eff, Some((&full_source, prov)), pixel_per_pt)
        }
    }
    .map_err(|e| e.to_string())?;

    Ok(TypstRenderOutput {
        preview,
        field_errors: Vec::new(),
    })
}

fn strip_header_comments(source: &str) -> String {
    let mut lines = source.lines().peekable();
    while let Some(line) = lines.peek() {
        let t = line.trim();
        if t.is_empty() || t.starts_with("// @") {
            lines.next();
        } else {
            break;
        }
    }
    lines.collect::<Vec<_>>().join("\n")
}
