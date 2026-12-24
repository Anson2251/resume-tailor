use crate::icons::{fluent_icon, FluentIcon};
use crate::panels::dialogs::{
    open_confirm_delete_dialog, open_new_cycle_dialog, open_new_job_dialog,
    open_rename_cycle_dialog,
};
use crate::panels::ExplorerAction;
use crate::state::SharedAppState;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::component::{ActiveTheme, Sizable};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use resume_tailor_core::{Action, Scope, Status};

/// Full-window Cycles CRUD manager (Pulse list on the left, Job list on the right).
pub struct CyclesPanel {
    focus_handle: FocusHandle,
    state: SharedAppState,
    selected_pulse: Option<String>,
    filter_input: Entity<InputState>,
    on_action: Box<dyn Fn(ExplorerAction, &mut Window, &mut App) + 'static>,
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

        let (pulses, jobs_for_selected) = {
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

            let jobs: Vec<(String, String, String, String, Status, usize)> =
                if let Some(ref ap) = active_pulse {
                    let mut rows: Vec<(
                        chrono::DateTime<chrono::Utc>,
                        String,
                        String,
                        String,
                        String,
                        Status,
                        usize,
                    )> = guard
                        .workspace
                        .jobs
                        .iter()
                        .filter(|((p, _), _)| p == ap)
                        .map(|((_, h), j)| {
                            (
                                j.sort_timestamp(),
                                h.clone(),
                                j.name.clone(),
                                j.posting.company.clone(),
                                j.posting.role.clone(),
                                j.status,
                                j.snapshots.len(),
                            )
                        })
                        .collect();
                    rows.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
                    rows.into_iter()
                        .map(|(_, h, name, company, role, status, snaps)| {
                            (h, name, company, role, status, snaps)
                        })
                        .collect()
                } else {
                    Vec::new()
                };

            (pulses, (active_pulse, jobs))
        };

        let (active_pulse, jobs) = jobs_for_selected;
        if self.selected_pulse != active_pulse {
            self.selected_pulse = active_pulse.clone();
        }

        // Left column: Pulse list with Rename & Delete CRUD actions
        let mut pulse_list = div().flex().flex_col().gap_1().p_2();
        for (idx, (pulse_name, count)) in pulses.iter().enumerate() {
            let is_selected = active_pulse.as_deref() == Some(pulse_name.as_str());
            let name_click = pulse_name.clone();
            let name_del = pulse_name.clone();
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
                        d.bg(theme.list_active).text_color(theme.foreground)
                    })
                    .when(!is_selected, |d| {
                        d.text_color(theme.sidebar_foreground)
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
                            .child({
                                let job_count = *count;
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
                                                    }
                                                    cx.notify();
                                                });
                                            },
                                        );
                                    }))
                            }),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.selected_pulse = Some(name_click.clone());
                        cx.notify();
                    })),
            );
        }

        let left_col = div()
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
            );

        // Right column: Job list for the selected pulse
        let right_col = if let Some(pulse_name) = active_pulse {
            let pulse_for_add = pulse_name.clone();
            let pulse_for_ren = pulse_name.clone();
            let mut job_rows = div().flex().flex_col().gap_2().p_4();

            if jobs.is_empty() {
                job_rows = job_rows.child(
                    div()
                        .p_6()
                        .rounded_md()
                        .border_1()
                        .border_color(theme.border)
                        .text_sm()
                        .text_color(theme.muted_foreground)
                        .child("No jobs in this pulse yet. Add one above."),
                );
            }

            for (j_idx, (handle, name, company, role, status, snap_count)) in
                jobs.into_iter().enumerate()
            {
                let status_color = match status {
                    Status::Draft => theme.muted_foreground,
                    Status::Applied => theme.info,
                    Status::Interviewing => theme.warning,
                    Status::Offer => theme.success,
                    Status::Rejected => theme.danger,
                    Status::Withdrawn => theme.muted_foreground,
                };
                let status_label = match status {
                    Status::Draft => "Draft",
                    Status::Applied => "Applied",
                    Status::Interviewing => "Interviewing",
                    Status::Offer => "Offer",
                    Status::Rejected => "Rejected",
                    Status::Withdrawn => "Withdrawn",
                };

                let p_open = pulse_name.clone();
                let h_open = handle.clone();
                let p_cl = pulse_name.clone();
                let h_cl = handle.clone();
                let p_jd = pulse_name.clone();
                let h_jd = handle.clone();
                let p_hist = pulse_name.clone();
                let h_hist = handle.clone();
                let p_dup = pulse_name.clone();
                let h_dup = handle.clone();
                let p_del = pulse_name.clone();
                let h_del = handle.clone();

                let subtitle = match (company.is_empty(), role.is_empty()) {
                    (false, false) => format!("{company} · {role}"),
                    (false, true) => company,
                    (true, false) => role,
                    (true, true) => handle.clone(),
                };

                job_rows = job_rows.child(
                    div()
                        .id(ElementId::Name(format!("cycle-job-row-{j_idx}").into()))
                        .w_full()
                        .min_w_0()
                        .overflow_hidden()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_3()
                        .px_4()
                        .py_3()
                        .rounded_md()
                        .bg(theme.background)
                        .hover(|s| s.bg(theme.list_hover))
                        .border_1()
                        .border_color(theme.border)
                        .child(
                            div()
                                .id(ElementId::Name(format!("cycle-job-open-{j_idx}").into()))
                                .flex_1()
                                .min_w_0()
                                .overflow_hidden()
                                .flex()
                                .flex_col()
                                .gap_0p5()
                                .cursor_pointer()
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_2()
                                        .min_w_0()
                                        .child(
                                            div()
                                                .w(px(8.0))
                                                .h(px(8.0))
                                                .flex_shrink_0()
                                                .rounded_full()
                                                .bg(status_color),
                                        )
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .overflow_hidden()
                                                .whitespace_nowrap()
                                                .text_ellipsis()
                                                .text_sm()
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(theme.foreground)
                                                .child(if name.is_empty() {
                                                    handle.clone()
                                                } else {
                                                    name
                                                }),
                                        )
                                        .child(
                                            div()
                                                .flex_shrink_0()
                                                .px_1p5()
                                                .py_0p5()
                                                .rounded_sm()
                                                .bg(theme.muted)
                                                .text_xs()
                                                .text_color(theme.muted_foreground)
                                                .child(status_label),
                                        ),
                                )
                                .child(
                                    div()
                                        .min_w_0()
                                        .overflow_hidden()
                                        .whitespace_nowrap()
                                        .text_ellipsis()
                                        .text_xs()
                                        .text_color(theme.muted_foreground)
                                        .child(format!("{subtitle}  ·  {handle}")),
                                )
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    (this.on_action)(
                                        ExplorerAction::OpenEditor(Scope::Job {
                                            pulse: p_open.clone(),
                                            handle: h_open.clone(),
                                        }),
                                        window,
                                        cx,
                                    );
                                })),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .flex_shrink_0()
                                .gap_1p5()
                                .child(
                                    Button::new(ElementId::Name(
                                        format!("cycle-job-cl-{j_idx}").into(),
                                    ))
                                    .ghost()
                                    .xsmall()
                                    .tooltip("Cover Letter")
                                    .child(fluent_icon(FluentIcon::Mail, theme.foreground))
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        (this.on_action)(
                                            ExplorerAction::OpenLetter {
                                                pulse: p_cl.clone(),
                                                handle: h_cl.clone(),
                                            },
                                            window,
                                            cx,
                                        );
                                    })),
                                )
                                .child(
                                    Button::new(ElementId::Name(
                                        format!("cycle-job-jd-{j_idx}").into(),
                                    ))
                                    .ghost()
                                    .xsmall()
                                    .tooltip("Job Description")
                                    .child(fluent_icon(FluentIcon::Briefcase, theme.foreground))
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        (this.on_action)(
                                            ExplorerAction::OpenJd {
                                                pulse: p_jd.clone(),
                                                handle: h_jd.clone(),
                                            },
                                            window,
                                            cx,
                                        );
                                    })),
                                )
                                .child(
                                    Button::new(ElementId::Name(
                                        format!("cycle-job-hist-{j_idx}").into(),
                                    ))
                                    .ghost()
                                    .xsmall()
                                    .tooltip(format!("History ({snap_count})"))
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap_0p5()
                                            .child(fluent_icon(
                                                FluentIcon::History,
                                                theme.foreground,
                                            ))
                                            .when(snap_count > 0, |d| {
                                                d.child(
                                                    div()
                                                        .text_xs()
                                                        .text_color(theme.muted_foreground)
                                                        .child(format!("{snap_count}")),
                                                )
                                            }),
                                    )
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                            (this.on_action)(
                                                ExplorerAction::OpenHistory {
                                                    pulse: p_hist.clone(),
                                                    handle: h_hist.clone(),
                                                },
                                                window,
                                                cx,
                                            );
                                        })),
                                )
                                .child(
                                    div()
                                        .id(ElementId::Name(
                                            format!("cycle-job-dup-{j_idx}").into(),
                                        ))
                                        .p_1()
                                        .rounded_sm()
                                        .bg(theme.muted)
                                        .cursor_pointer()
                                        .child(fluent_icon(
                                            FluentIcon::Copy,
                                            theme.muted_foreground,
                                        ))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            let mut guard = this.state.lock().unwrap();
                                            let target = format!("{h_dup}-copy");
                                            let _ = guard.apply_action(Action::DuplicateJob {
                                                source_pulse: p_dup.clone(),
                                                source_handle: h_dup.clone(),
                                                target_pulse: p_dup.clone(),
                                                target_handle: target,
                                            });
                                            cx.notify();
                                        })),
                                )
                                .child(
                                    div()
                                        .id(ElementId::Name(
                                            format!("cycle-job-del-{j_idx}").into(),
                                        ))
                                        .p_1()
                                        .rounded_sm()
                                        .bg(theme.muted)
                                        .cursor_pointer()
                                        .child(fluent_icon(FluentIcon::Delete, theme.danger))
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            let state = this.state.clone();
                                            let p_del = p_del.clone();
                                            let h_del = h_del.clone();
                                            let weak_self = cx.entity().downgrade();
                                            open_confirm_delete_dialog(
                                                "Delete Job?",
                                                format!(
                                                    "Delete job \"{h_del}\" from \"{p_del}\"?"
                                                ),
                                                "This will permanently remove the job, its cover letter, JD, and snapshots.",
                                                "Delete Job",
                                                window,
                                                cx,
                                                move |_, cx| {
                                                    {
                                                        let mut guard = state.lock().unwrap();
                                                        let _ = guard.apply_action(
                                                            Action::DeleteJob {
                                                                pulse: p_del.clone(),
                                                                handle: h_del.clone(),
                                                            },
                                                        );
                                                    }
                                                    let _ = weak_self.update(cx, |_, cx| {
                                                        cx.notify();
                                                    });
                                                },
                                            );
                                        })),
                                ),
                        ),
                );
            }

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
                                .child(fluent_icon(FluentIcon::Add, theme.primary_foreground))
                                .child("Job")
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.open_new_job_dialog(pulse_for_add.clone(), window, cx);
                                })),
                        ),
                )
                .child(
                    div()
                        .id("cycles-jobs-scroll")
                        .flex_1()
                        .min_h_0()
                        .w_full()
                        .min_w_0()
                        .child(job_rows.w_full().min_w_0())
                        .overflow_y_scrollbar(),
                )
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
