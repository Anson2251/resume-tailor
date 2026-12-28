mod board;
mod list;

use crate::icons::{fluent_icon, FluentIcon};
use crate::panels::dialogs::{
    open_confirm_delete_dialog, open_new_cycle_dialog, open_new_job_dialog,
    open_rename_cycle_dialog,
};
use crate::panels::job_ui::{jobs_for_pulse, JobSummary};
use crate::panels::ExplorerAction;
use crate::state::SharedAppState;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::component::ActiveTheme;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use resume_tailor_core::{Action, Scope};
use std::collections::HashSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CyclesViewMode {
    List,
    Board,
}

/// Full-window Cycles manager (Pulse list on the left, jobs for the selected pulse on the right).
pub struct CyclesPanel {
    focus_handle: FocusHandle,
    pub(super) state: SharedAppState,
    selected_pulse: Option<String>,
    view_mode: CyclesViewMode,
    pub(super) show_closed: bool,
    pub(super) selected_jobs: HashSet<String>,
    filter_input: Entity<InputState>,
    pub(super) on_action: Box<dyn Fn(ExplorerAction, &mut Window, &mut App) + 'static>,
    _subs: Vec<Subscription>,
}

impl CyclesPanel {
    pub fn new(
        state: SharedAppState,
        on_action: impl Fn(ExplorerAction, &mut Window, &mut App) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let initial_pulse = {
            let guard = state.lock().unwrap();
            guard.workspace.pulses.keys().next().cloned()
        };
        let filter_input = cx.new(|cx| InputState::new(window, cx).placeholder("Filter pulses..."));
        let sub = cx.subscribe_in(&filter_input, window, |_, _, ev: &InputEvent, _, cx| {
            if matches!(ev, InputEvent::Change) {
                cx.notify();
            }
        });

        Self {
            focus_handle: cx.focus_handle(),
            state,
            selected_pulse: initial_pulse,
            view_mode: CyclesViewMode::List,
            show_closed: true,
            selected_jobs: HashSet::new(),
            filter_input,
            on_action: Box::new(on_action),
            _subs: vec![sub],
        }
    }

    fn open_new_cycle_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let weak_self = cx.entity().downgrade();
        open_new_cycle_dialog(self.state.clone(), window, cx, move |name, _, cx| {
            let _ = weak_self.update(cx, |this, cx| {
                this.selected_pulse = Some(name);
                cx.notify();
            });
        });
    }

    fn open_rename_cycle_dialog(
        &mut self,
        old_name: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let weak_self = cx.entity().downgrade();
        open_rename_cycle_dialog(
            self.state.clone(),
            old_name,
            window,
            cx,
            move |new_name, _, cx| {
                let _ = weak_self.update(cx, |this, cx| {
                    this.selected_pulse = Some(new_name);
                    cx.notify();
                });
            },
        );
    }

    fn open_new_job_dialog(&mut self, pulse: String, window: &mut Window, cx: &mut Context<Self>) {
        let weak_self = cx.entity().downgrade();
        open_new_job_dialog(
            self.state.clone(),
            pulse,
            window,
            cx,
            move |pulse, handle, window, cx| {
                let _ = weak_self.update(cx, |this, cx| {
                    (this.on_action)(
                        ExplorerAction::OpenEditor(Scope::Job { pulse, handle }),
                        window,
                        cx,
                    );
                    cx.notify();
                });
            },
        );
    }

    fn render_pulse_sidebar(
        &self,
        pulses: &[(String, usize)],
        active_pulse: Option<&str>,
        theme: &gpui_kit::component::Theme,
        cx: &mut Context<Self>,
    ) -> Div {
        let mut pulse_list = div().flex().flex_col().gap_1().p_2();
        for (idx, (pulse_name, count)) in pulses.iter().enumerate() {
            let is_selected = active_pulse == Some(pulse_name.as_str());
            let name_click = pulse_name.clone();
            let name_del = pulse_name.clone();
            let job_count = *count;
            pulse_list = pulse_list.child(
                div()
                    .id(ElementId::Name(format!("cycle-pulse-{idx}").into()))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_1()
                    .px_2p5()
                    .py_2()
                    .rounded_sm()
                    .cursor_pointer()
                    .when(is_selected, |d| {
                        d.bg(theme.list_active)
                            .border_1()
                            .border_color(theme.list_active_border)
                            .text_color(theme.foreground)
                    })
                    .when(!is_selected, |d| {
                        d.border_1()
                            .border_color(theme.transparent)
                            .text_color(theme.sidebar_foreground)
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .items_center()
                            .gap_1p5()
                            .child(
                                div()
                                    .truncate()
                                    .text_sm()
                                    .font_weight(if is_selected {
                                        FontWeight::SEMIBOLD
                                    } else {
                                        FontWeight::NORMAL
                                    })
                                    .child(pulse_name.clone()),
                            )
                            .child(
                                div()
                                    .px_1p5()
                                    .py_0p5()
                                    .rounded_sm()
                                    .bg(theme.secondary)
                                    .text_xs()
                                    .text_color(theme.muted_foreground)
                                    .child(format!("{count}")),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1()
                            .child(
                                div()
                                    .id(ElementId::Name(format!("cycle-delete-{idx}").into()))
                                    .p_0p5()
                                    .rounded_sm()
                                    .cursor_pointer()
                                    .child(fluent_icon(FluentIcon::Delete, theme.danger))
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        cx.stop_propagation();
                                        let state = this.state.clone();
                                        let name_del = name_del.clone();
                                        let weak_self = cx.entity().downgrade();
                                        let detail = if job_count > 0 {
                                            format!(
                                                "This will permanently delete this pulse and its {job_count} job(s). This cannot be undone."
                                            )
                                        } else {
                                            "This cannot be undone.".to_string()
                                        };
                                        open_confirm_delete_dialog(
                                            "Delete Pulse?",
                                            format!("Delete pulse \"{name_del}\"?"),
                                            detail,
                                            "Delete Pulse",
                                            window,
                                            cx,
                                            move |_, cx| {
                                                {
                                                    let mut guard = state.lock().unwrap();
                                                    let _ = guard.apply_action(
                                                        Action::DeletePulse {
                                                            name: name_del.clone(),
                                                        },
                                                    );
                                                }
                                                let _ = weak_self.update(cx, |view, cx| {
                                                    if view.selected_pulse.as_deref()
                                                        == Some(name_del.as_str())
                                                    {
                                                        view.selected_pulse = None;
                                                        view.selected_jobs.clear();
                                                    }
                                                    cx.notify();
                                                });
                                            },
                                        );
                                    })),
                            ),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if this.selected_pulse.as_deref() != Some(name_click.as_str()) {
                            this.selected_jobs.clear();
                        }
                        this.selected_pulse = Some(name_click.clone());
                        cx.notify();
                    })),
            );
        }

        div()
            .w(px(260.0))
            .h_full()
            .flex()
            .flex_col()
            .bg(theme.sidebar)
            .border_r_1()
            .border_color(theme.border)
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
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(theme.sidebar_foreground)
                                    .child("Pulses"),
                            )
                            .child(
                                div()
                                    .id("cycles-add-pulse")
                                    .px_2()
                                    .py_1()
                                    .rounded_sm()
                                    .bg(theme.primary)
                                    .text_color(theme.primary_foreground)
                                    .text_xs()
                                    .flex()
                                    .items_center()
                                    .gap_1()
                                    .cursor_pointer()
                                    .child(fluent_icon(FluentIcon::Add, theme.primary_foreground))
                                    .child("New")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.open_new_cycle_dialog(window, cx);
                                    })),
                            ),
                    )
                    .child(Input::new(&self.filter_input)),
            )
            .child(
                div()
                    .id("cycles-pulse-scroll")
                    .flex_1()
                    .min_h_0()
                    .child(pulse_list)
                    .overflow_y_scrollbar(),
            )
    }
}

impl Focusable for CyclesPanel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for CyclesPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let query = self.filter_input.read(cx).value().to_lowercase();

        let (pulses, active_pulse, jobs): (Vec<(String, usize)>, Option<String>, Vec<JobSummary>) = {
            let guard = self.state.lock().unwrap();
            let pulses: Vec<(String, usize)> = guard
                .workspace
                .pulses
                .keys()
                .filter(|p| query.is_empty() || p.to_lowercase().contains(&query))
                .map(|p| {
                    let count = guard
                        .workspace
                        .jobs
                        .keys()
                        .filter(|(jp, _)| jp == p)
                        .count();
                    (p.clone(), count)
                })
                .collect();

            let active_pulse = self
                .selected_pulse
                .as_ref()
                .filter(|p| guard.workspace.pulses.contains_key(*p))
                .cloned()
                .or_else(|| pulses.first().map(|(p, _)| p.clone()));

            let jobs = active_pulse
                .as_deref()
                .map(|ap| jobs_for_pulse(&guard.workspace, ap))
                .unwrap_or_default();

            (pulses, active_pulse, jobs)
        };

        if self.selected_pulse != active_pulse {
            self.selected_pulse = active_pulse.clone();
            self.selected_jobs.clear();
        }
        // Drop any selected handles that no longer exist in the active pulse.
        if !self.selected_jobs.is_empty() {
            let valid: HashSet<&str> = jobs.iter().map(|j| j.handle.as_str()).collect();
            self.selected_jobs.retain(|h| valid.contains(h.as_str()));
        }

        let left_col = self.render_pulse_sidebar(&pulses, active_pulse.as_deref(), &theme, cx);

        let right_col = if let Some(pulse_name) = active_pulse {
            let pulse_for_add = pulse_name.clone();
            let pulse_for_ren = pulse_name.clone();
            let closed_count = jobs.iter().filter(|j| j.status.is_closed()).count();
            let selected_count = self.selected_jobs.len();
            let view_mode = self.view_mode;
            let show_closed = self.show_closed;

            let body = match view_mode {
                CyclesViewMode::List => self
                    .render_job_list(&pulse_name, jobs, &theme, cx)
                    .into_any_element(),
                CyclesViewMode::Board => self
                    .render_job_board(&pulse_name, jobs, &theme, cx)
                    .into_any_element(),
            };

            let mode_toggle = div()
                .flex()
                .items_center()
                .p_0p5()
                .rounded_sm()
                .bg(theme.muted)
                .border_1()
                .border_color(theme.border)
                .child(
                    div()
                        .id("cycles-view-list")
                        .px_2()
                        .py_1()
                        .rounded_sm()
                        .text_xs()
                        .cursor_pointer()
                        .when(view_mode == CyclesViewMode::List, |d| {
                            d.bg(theme.background)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme.foreground)
                        })
                        .when(view_mode != CyclesViewMode::List, |d| {
                            d.text_color(theme.muted_foreground)
                        })
                        .child("List")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.view_mode = CyclesViewMode::List;
                            cx.notify();
                        })),
                )
                .child(
                    div()
                        .id("cycles-view-board")
                        .px_2()
                        .py_1()
                        .rounded_sm()
                        .text_xs()
                        .cursor_pointer()
                        .when(view_mode == CyclesViewMode::Board, |d| {
                            d.bg(theme.background)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme.foreground)
                        })
                        .when(view_mode != CyclesViewMode::Board, |d| {
                            d.text_color(theme.muted_foreground)
                        })
                        .child("Board")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.view_mode = CyclesViewMode::Board;
                            cx.notify();
                        })),
                );

            div()
                .flex_1()
                .min_w_0()
                .h_full()
                .overflow_hidden()
                .flex()
                .flex_col()
                .bg(theme.background)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_3()
                        .px_4()
                        .py_3()
                        .border_b_1()
                        .border_color(theme.border)
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    div()
                                        .text_base()
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(theme.foreground)
                                        .child(pulse_name),
                                )
                                .child(
                                    div()
                                        .id("cycles-rename-active")
                                        .p_1()
                                        .rounded_sm()
                                        .cursor_pointer()
                                        .child(fluent_icon(
                                            FluentIcon::Edit,
                                            theme.muted_foreground,
                                        ))
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            this.open_rename_cycle_dialog(
                                                pulse_for_ren.clone(),
                                                window,
                                                cx,
                                            );
                                        })),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .when(view_mode == CyclesViewMode::Board && selected_count > 0, |d| {
                                    d.child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap_1p5()
                                            .px_2()
                                            .py_1()
                                            .rounded_sm()
                                            .border_1()
                                            .border_color(theme.primary.opacity(0.4))
                                            .bg(theme.primary.opacity(0.1))
                                            .text_xs()
                                            .text_color(theme.primary)
                                            .child(format!("{selected_count} selected"))
                                            .child(
                                                div()
                                                    .id("cycles-clear-selection")
                                                    .cursor_pointer()
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .child("Clear")
                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                        this.selected_jobs.clear();
                                                        cx.notify();
                                                    })),
                                            ),
                                    )
                                })
                                .when(view_mode == CyclesViewMode::Board, |d| {
                                    d.child(
                                        div()
                                            .id("cycles-toggle-closed")
                                            .px_2()
                                            .py_1()
                                            .rounded_sm()
                                            .border_1()
                                            .border_color(theme.border)
                                            .bg(if show_closed {
                                                theme.secondary
                                            } else {
                                                theme.background
                                            })
                                            .text_xs()
                                            .text_color(theme.muted_foreground)
                                            .cursor_pointer()
                                            .child(if show_closed {
                                                format!("Hide closed ({closed_count})")
                                            } else {
                                                format!("Show closed ({closed_count})")
                                            })
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.show_closed = !this.show_closed;
                                                cx.notify();
                                            })),
                                    )
                                })
                                .child(mode_toggle)
                                .child(
                                    div()
                                        .id("cycles-add-job")
                                        .px_2p5()
                                        .py_1p5()
                                        .rounded_sm()
                                        .bg(theme.primary)
                                        .text_color(theme.primary_foreground)
                                        .text_xs()
                                        .flex()
                                        .items_center()
                                        .gap_1()
                                        .cursor_pointer()
                                        .child(fluent_icon(
                                            FluentIcon::Add,
                                            theme.primary_foreground,
                                        ))
                                        .child("Job")
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            this.open_new_job_dialog(
                                                pulse_for_add.clone(),
                                                window,
                                                cx,
                                            );
                                        })),
                                ),
                        ),
                )
                .child(body)
        } else {
            div()
                .flex_1()
                .h_full()
                .flex()
                .items_center()
                .justify_center()
                .bg(theme.background)
                .text_sm()
                .text_color(theme.muted_foreground)
                .child("Create a pulse on the left to start organizing jobs.")
        };

        div()
            .id("cycles-panel-root")
            .size_full()
            .flex()
            .bg(theme.background)
            .text_color(theme.foreground)
            .child(left_col)
            .child(right_col)
    }
}
