use super::CyclesPanel;
use crate::icons::{fluent_icon, FluentIcon};
use crate::panels::dialogs::open_confirm_delete_dialog;
use crate::panels::job_ui::{open_job_brief_dialog, status_dot, JobSummary};
use crate::panels::ExplorerAction;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::menu::{ContextMenuExt, PopupMenuItem};
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::component::{ActiveTheme, Sizable, Theme};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use resume_tailor_core::{Action, Status};

#[derive(Clone)]
struct DragJobs {
    pulse: String,
    handles: Vec<String>,
    label: String,
}

struct JobDragGhost {
    label: String,
}

impl Render for JobDragGhost {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        div()
            .px_3()
            .py_1p5()
            .rounded_md()
            .bg(theme.popover)
            .border_1()
            .border_color(theme.drag_border)
            .text_xs()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(theme.popover_foreground)
            .shadow_md()
            .child(self.label.clone())
    }
}

impl CyclesPanel {
    pub(super) fn render_job_board(
        &self,
        pulse_name: &str,
        jobs: Vec<JobSummary>,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let visible_statuses: Vec<Status> = Status::ALL
            .into_iter()
            .filter(|st| self.show_closed || !st.is_closed())
            .collect();

        let mut columns_row = div()
            .h_full()
            .flex()
            .flex_row()
            .items_stretch()
            .gap_3()
            .p_4();

        for (col_idx, col_status) in visible_statuses.into_iter().enumerate() {
            let col_jobs: Vec<JobSummary> = jobs
                .iter()
                .filter(|j| j.status == col_status)
                .cloned()
                .collect();
            let count = col_jobs.len();

            let mut cards = div().flex().flex_col().gap_2().p_2();
            if col_jobs.is_empty() {
                cards = cards.child(
                    div()
                        .px_3()
                        .py_4()
                        .rounded_sm()
                        .border_1()
                        .border_dashed()
                        .border_color(theme.border)
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child("Drop a job here"),
                );
            }

            for (c_idx, job) in col_jobs.into_iter().enumerate() {
                let p_open = pulse_name.to_string();
                let h_open = job.handle.clone();
                let p_cl = pulse_name.to_string();
                let h_cl = job.handle.clone();
                let p_jd = pulse_name.to_string();
                let h_jd = job.handle.clone();
                let p_hist = pulse_name.to_string();
                let h_hist = job.handle.clone();
                let p_del = pulse_name.to_string();
                let h_del = job.handle.clone();
                let p_menu = pulse_name.to_string();
                let menu_state = self.state.clone();
                let menu_weak = cx.entity().downgrade();

                let display_name = job.display_name().to_string();
                let subtitle = job.subtitle();
                let snap_count = job.snap_count;
                let current_status = job.status;
                let is_selected = self.selected_jobs.contains(&job.handle);
                let h_check = job.handle.clone();

                let move_handles: Vec<String> = if is_selected && self.selected_jobs.len() > 1 {
                    self.selected_jobs.iter().cloned().collect()
                } else {
                    vec![job.handle.clone()]
                };
                let drag_label = if move_handles.len() > 1 {
                    format!("{} jobs", move_handles.len())
                } else {
                    display_name.clone()
                };
                let drag_payload = DragJobs {
                    pulse: pulse_name.to_string(),
                    handles: move_handles.clone(),
                    label: drag_label,
                };
                let menu_is_bulk = move_handles.len() > 1;
                let menu_handles = move_handles;

                let card = div()
                    .id(ElementId::Name(
                        format!("kanban-card-{col_idx}-{c_idx}").into(),
                    ))
                    .w_full()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .p_3()
                    .rounded_md()
                    .bg(if is_selected {
                        theme.list_active
                    } else {
                        theme.background
                    })
                    .hover(|s| {
                        if is_selected {
                            s
                        } else {
                            s.bg(theme.list_hover)
                        }
                    })
                    .border_1()
                    .border_color(if is_selected {
                        theme.list_active_border
                    } else {
                        theme.border
                    })
                    .cursor_grab()
                    .on_drag(drag_payload, |drag, _, _, cx| {
                        let label = drag.label.clone();
                        cx.new(|_| JobDragGhost { label })
                    })
                    .on_click(cx.listener(move |this, _, window, cx| {
                        let state = this.state.clone();
                        let weak_self = cx.entity().downgrade();
                        open_job_brief_dialog(
                            state,
                            p_open.clone(),
                            h_open.clone(),
                            window,
                            cx,
                            move |action, window, cx| {
                                let _ = weak_self.update(cx, |this, cx| {
                                    (this.on_action)(action, window, cx);
                                });
                            },
                        );
                    }))
                    .context_menu(move |menu, _window, _cx| {
                        let mut menu = menu;
                        for target in Status::ALL {
                            if !menu_is_bulk && target == current_status {
                                continue;
                            }
                            let p = p_menu.clone();
                            let handles = menu_handles.clone();
                            let state = menu_state.clone();
                            let weak = menu_weak.clone();
                            let item_label = if menu_is_bulk {
                                format!("Move {} selected to {}", handles.len(), target.label())
                            } else {
                                format!("Move to {}", target.label())
                            };
                            menu = menu.item(PopupMenuItem::new(item_label).on_click(
                                move |_, _, cx| {
                                    {
                                        let mut guard = state.lock().unwrap();
                                        for h in &handles {
                                            let _ = guard.apply_action(Action::SetStatus {
                                                pulse: p.clone(),
                                                handle: h.clone(),
                                                status: target,
                                            });
                                        }
                                    }
                                    let _ = weak.update(cx, |this, cx| {
                                        if menu_is_bulk {
                                            this.selected_jobs.clear();
                                        }
                                        cx.notify();
                                    });
                                },
                            ));
                        }
                        menu
                    })
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_0p5()
                            .min_w_0()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .min_w_0()
                                    .child(
                                        div()
                                            .id(ElementId::Name(
                                                format!("kanban-check-{col_idx}-{c_idx}").into(),
                                            ))
                                            .size(px(15.0))
                                            .flex_shrink_0()
                                            .rounded(px(3.0))
                                            .border_1()
                                            .border_color(if is_selected {
                                                theme.primary
                                            } else {
                                                theme.input
                                            })
                                            .bg(if is_selected {
                                                theme.primary
                                            } else {
                                                theme.background
                                            })
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .text_xs()
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(theme.primary_foreground)
                                            .cursor_pointer()
                                            .when(is_selected, |d| d.child("✓"))
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                cx.stop_propagation();
                                                if !this.selected_jobs.remove(&h_check) {
                                                    this.selected_jobs.insert(h_check.clone());
                                                }
                                                cx.notify();
                                            })),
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
                                            .child(display_name),
                                    ),
                            )
                            .child(
                                div()
                                    .pl(px(23.0))
                                    .min_w_0()
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .text_xs()
                                    .text_color(theme.muted_foreground)
                                    .child(subtitle),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_1()
                            .min_w_0()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .text_xs()
                                    .text_color(theme.muted_foreground)
                                    .child(job.handle),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .flex_shrink_0()
                                    .gap_0p5()
                                    .child(
                                        Button::new(ElementId::Name(
                                            format!("kanban-cl-{col_idx}-{c_idx}").into(),
                                        ))
                                        .ghost()
                                        .xsmall()
                                        .tooltip("Cover Letter")
                                        .child(fluent_icon(FluentIcon::Mail, theme.foreground))
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            cx.stop_propagation();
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
                                            format!("kanban-jd-{col_idx}-{c_idx}").into(),
                                        ))
                                        .ghost()
                                        .xsmall()
                                        .tooltip("Job Description")
                                        .child(fluent_icon(
                                            FluentIcon::Briefcase,
                                            theme.foreground,
                                        ))
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            cx.stop_propagation();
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
                                            format!("kanban-hist-{col_idx}-{c_idx}").into(),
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
                                            cx.stop_propagation();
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
                                        Button::new(ElementId::Name(
                                            format!("kanban-del-{col_idx}-{c_idx}").into(),
                                        ))
                                        .ghost()
                                        .xsmall()
                                        .tooltip("Delete Job")
                                        .child(fluent_icon(FluentIcon::Delete, theme.danger))
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            cx.stop_propagation();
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

                cards = cards.child(card);
            }

            let pulse_drop = pulse_name.to_string();
            let drag_border = theme.drag_border;
            let column = div()
                .id(ElementId::Name(format!("kanban-col-{col_idx}").into()))
                .w(px(252.0))
                .flex_shrink_0()
                .h_full()
                .flex()
                .flex_col()
                .rounded_md()
                .bg(theme.sidebar)
                .border_1()
                .border_color(theme.border)
                .drag_over::<DragJobs>(move |style, _, _, _| {
                    style.border_2().border_color(drag_border)
                })
                .on_drop(cx.listener(move |this, drag: &DragJobs, _, cx| {
                    if drag.pulse == pulse_drop && !drag.handles.is_empty() {
                        let mut changed = false;
                        {
                            let mut guard = this.state.lock().unwrap();
                            for handle in &drag.handles {
                                let already_there = guard
                                    .workspace
                                    .jobs
                                    .get(&(drag.pulse.clone(), handle.clone()))
                                    .is_some_and(|j| j.status == col_status);
                                if already_there {
                                    continue;
                                }
                                if guard
                                    .apply_action(Action::SetStatus {
                                        pulse: drag.pulse.clone(),
                                        handle: handle.clone(),
                                        status: col_status,
                                    })
                                    .is_ok()
                                {
                                    changed = true;
                                }
                            }
                        }
                        if drag.handles.len() > 1 {
                            this.selected_jobs.clear();
                        }
                        if changed || drag.handles.len() > 1 {
                            cx.notify();
                        }
                    }
                }))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .px_3()
                        .py_2p5()
                        .border_b_1()
                        .border_color(theme.border)
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(status_dot(col_status, theme))
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(theme.foreground)
                                        .child(col_status.label()),
                                ),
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
                        .id(ElementId::Name(
                            format!("kanban-col-scroll-{col_idx}").into(),
                        ))
                        .flex_1()
                        .min_h_0()
                        .child(cards)
                        .overflow_y_scrollbar(),
                );

            columns_row = columns_row.child(column);
        }

        div()
            .id("cycles-board-scroll")
            .flex_1()
            .min_h_0()
            .min_w_0()
            .w_full()
            .child(columns_row)
            .overflow_x_scrollbar()
    }
}
