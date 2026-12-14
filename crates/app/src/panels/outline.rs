use crate::state::SharedAppState;
use gpui_kit::component::dock::{BasePanel, Panel, PanelEvent};
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::component::ActiveTheme;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use resume_tailor_core::{resolve_resume, BuiltinSection, EffectiveItem, Scope, SectionId, ValueSource};
use std::rc::Rc;

/// Navigation request emitted when the user clicks a section or entry in the Outline outline.
#[derive(Debug, Clone)]
pub struct OutlineJump {
    pub scope: Scope,
    pub item_id: Option<String>,
    pub section_id: Option<String>,
}

/// Left-dock "Outline" tab showing a live navigable outline of the currently focused resume.
pub struct OutlinePanel {
    focus_handle: FocusHandle,
    state: SharedAppState,
    scope: Scope,
    on_jump: Rc<dyn Fn(OutlineJump, &mut Window, &mut App) + 'static>,
}

impl OutlinePanel {
    pub fn new(
        state: SharedAppState,
        initial_scope: Scope,
        on_jump: impl Fn(OutlineJump, &mut Window, &mut App) + 'static,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            focus_handle: cx.focus_handle(),
            state,
            scope: initial_scope,
            on_jump: Rc::new(on_jump),
        }
    }

    pub fn set_scope(&mut self, scope: Scope, cx: &mut Context<Self>) {
        if self.scope != scope {
            self.scope = scope;
            cx.notify();
        }
    }
}

fn item_outline_label(sec_id: &SectionId, item: &EffectiveItem) -> String {
    let get = |k: &str| {
        item.fields
            .get(k)
            .map(|f| f.value.trim())
            .unwrap_or_default()
    };
    let raw = match sec_id.as_builtin() {
        Some(BuiltinSection::Experience) => {
            let role = get("role");
            let comp = get("company");
            match (role.is_empty(), comp.is_empty()) {
                (false, false) => format!("{role} — {comp}"),
                (false, true) => role.to_string(),
                (true, false) => comp.to_string(),
                (true, true) => String::new(),
            }
        }
        Some(BuiltinSection::Projects) => get("name").to_string(),
        Some(BuiltinSection::Education) => {
            let school = get("school");
            let degree = get("degree");
            match (school.is_empty(), degree.is_empty()) {
                (false, false) => format!("{school} — {degree}"),
                (false, true) => school.to_string(),
                (true, false) => degree.to_string(),
                (true, true) => String::new(),
            }
        }
        Some(BuiltinSection::Skills) => get("category").to_string(),
        _ => get("heading").to_string(),
    };
    if raw.is_empty() {
        "(Untitled)".to_string()
    } else {
        raw
    }
}

impl EventEmitter<PanelEvent> for OutlinePanel {}

impl Focusable for OutlinePanel {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl BasePanel for OutlinePanel {
    fn panel_name(&self) -> &'static str {
        "Outline"
    }

    fn closable(&self, _cx: &App) -> bool {
        false
    }
}

impl Panel for OutlinePanel {
    fn title(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        "Outline"
    }

    fn inner_padding(&self, _cx: &App) -> bool {
        false
    }
}

impl Render for OutlinePanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let scope = self.scope.clone();

        let (scope_title, scope_subtitle, eff) = {
            let guard = self.state.lock().unwrap();
            match &scope {
                Scope::Master => (
                    "Master Resume".to_string(),
                    None,
                    resolve_resume(&guard.workspace.master, None, None),
                ),
                Scope::Pulse { pulse } => (
                    format!("Pulse: {pulse}"),
                    None,
                    resolve_resume(
                        &guard.workspace.master,
                        guard.workspace.pulses.get(pulse),
                        None,
                    ),
                ),
                Scope::Job { pulse, handle } => {
                    let job = guard.workspace.jobs.get(&(pulse.clone(), handle.clone()));
                    let title = job
                        .map(|j| {
                            let c = j.posting.company.trim();
                            let r = j.posting.role.trim();
                            match (c.is_empty(), r.is_empty()) {
                                (false, false) => format!("{c} — {r}"),
                                (false, true) => c.to_string(),
                                (true, false) => r.to_string(),
                                (true, true) => handle.clone(),
                            }
                        })
                        .unwrap_or_else(|| handle.clone());
                    let eff = resolve_resume(
                        &guard.workspace.master,
                        guard.workspace.pulses.get(pulse),
                        job,
                    );
                    (title, Some(format!("{pulse} / {handle}")), eff)
                }
            }
        };

        let is_job = matches!(scope, Scope::Job { .. });

        let mut list = div().flex().flex_col().gap_0p5().p_2();

        // Contact row
        let sc_contact = scope.clone();
        let on_jump_contact = self.on_jump.clone();
        list = list.child(
            div()
                .id("outline-contact")
                .px_2()
                .py_1()
                .rounded_md()
                .cursor_pointer()
                .hover(|s| s.bg(theme.list_hover))
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.foreground)
                        .child("CONTACT"),
                )
                .on_click(move |_, window, cx| {
                    on_jump_contact(
                        OutlineJump {
                            scope: sc_contact.clone(),
                            item_id: None,
                            section_id: Some("contact".to_string()),
                        },
                        window,
                        cx,
                    );
                }),
        );

        for (s_idx, sec) in eff.sections.iter().enumerate() {
            let sec_visible = sec.visible.value;
            let is_summary = sec.id == SectionId::builtin(BuiltinSection::Summary);
            let shown_count = sec.items.iter().filter(|i| i.visible).count();
            let total_count = sec.items.len();

            let sc_sec = scope.clone();
            let on_jump_sec = self.on_jump.clone();
            let sec_target_id = if is_summary {
                "summary".to_string()
            } else {
                sec.id.0.clone()
            };

            list = list.child(
                div()
                    .id(ElementId::Name(format!("outline-sec-{s_idx}").into()))
                    .mt_1()
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .cursor_pointer()
                    .hover(|s| s.bg(theme.list_hover))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(if sec_visible {
                                theme.foreground
                            } else {
                                theme.muted_foreground
                            })
                            .when(!sec_visible, |d| d.opacity(0.6))
                            .child(sec.title.value.to_uppercase()),
                    )
                    .when(!is_summary, |d| {
                        d.child(
                            div()
                                .flex_shrink_0()
                                .text_xs()
                                .text_color(theme.muted_foreground)
                                .child(format!("{shown_count}/{total_count}")),
                        )
                    })
                    .when(is_summary && !sec_visible, |d| {
                        d.child(
                            div()
                                .flex_shrink_0()
                                .text_xs()
                                .text_color(theme.muted_foreground)
                                .child("off"),
                        )
                    })
                    .on_click(move |_, window, cx| {
                        on_jump_sec(
                            OutlineJump {
                                scope: sc_sec.clone(),
                                item_id: None,
                                section_id: Some(sec_target_id.clone()),
                            },
                            window,
                            cx,
                        );
                    }),
            );

            if is_summary {
                continue;
            }

            // Shown items first, then hidden items (matching editor form order)
            for (i_idx, item) in sec
                .items
                .iter()
                .filter(|i| i.visible)
                .chain(sec.items.iter().filter(|i| !i.visible))
                .enumerate()
            {
                let label = item_outline_label(&sec.id, item);
                let has_override = is_job
                    && item
                        .fields
                        .values()
                        .any(|f| f.source == ValueSource::Job);
                let sc_item = scope.clone();
                let on_jump_item = self.on_jump.clone();
                let item_id = item.id.clone();

                list = list.child(
                    div()
                        .id(ElementId::Name(
                            format!("outline-item-{s_idx}-{i_idx}").into(),
                        ))
                        .pl_5()
                        .pr_2()
                        .py_0p5()
                        .rounded_sm()
                        .cursor_pointer()
                        .hover(|s| s.bg(theme.list_hover))
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_1p5()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .text_xs()
                                .text_color(if item.visible && sec_visible {
                                    theme.foreground
                                } else {
                                    theme.muted_foreground
                                })
                                .when(!item.visible || !sec_visible, |d| d.opacity(0.55))
                                .child(label),
                        )
                        .when(has_override, |d| {
                            d.child(
                                div()
                                    .flex_shrink_0()
                                    .w(px(6.0))
                                    .h(px(6.0))
                                    .rounded_full()
                                    .bg(theme.warning),
                            )
                        })
                        .on_click(move |_, window, cx| {
                            on_jump_item(
                                OutlineJump {
                                    scope: sc_item.clone(),
                                    item_id: Some(item_id.clone()),
                                    section_id: None,
                                },
                                window,
                                cx,
                            );
                        }),
                );
            }
        }

        div()
            .id("outline-panel-root")
            .track_focus(&self.focus_handle)
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.sidebar)
            .text_color(theme.sidebar_foreground)
            .child(
                div()
                    .flex_shrink_0()
                    .px_3()
                    .py_2()
                    .border_b_1()
                    .border_color(theme.border)
                    .flex()
                    .flex_col()
                    .gap_0p5()
                    .child(
                        div()
                            .w_full()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.foreground)
                            .child(scope_title),
                    )
                    .when_some(scope_subtitle, |d, sub| {
                        d.child(
                            div()
                                .w_full()
                                .min_w_0()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .text_xs()
                                .text_color(theme.muted_foreground)
                                .child(sub),
                        )
                    }),
            )
            .child(div().flex_1().min_h_0().overflow_y_scrollbar().child(list))
    }
}
