use super::CyclesPanel;
use crate::icons::{fluent_icon, FluentIcon};
use crate::panels::dialogs::open_confirm_delete_dialog;
use crate::panels::job_ui::{open_job_brief_dialog, status_badge, status_dot, JobSummary};
use crate::panels::ExplorerAction;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::component::{Sizable, Theme};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use resume_tailor_core::Action;

impl CyclesPanel {
    pub(super) fn render_job_list(
        &self,
        pulse_name: &str,
        jobs: Vec<JobSummary>,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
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

        for (j_idx, job) in jobs.into_iter().enumerate() {
            let p_open = pulse_name.to_string();
            let h_open = job.handle.clone();
            let p_cl = pulse_name.to_string();
            let h_cl = job.handle.clone();
            let p_jd = pulse_name.to_string();
            let h_jd = job.handle.clone();
            let p_hist = pulse_name.to_string();
            let h_hist = job.handle.clone();
            let p_dup = pulse_name.to_string();
            let h_dup = job.handle.clone();
            let p_del = pulse_name.to_string();
            let h_del = job.handle.clone();

            let display_name = job.display_name().to_string();
            let subtitle = job.subtitle();
            let snap_count = job.snap_count;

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
                                    .child(status_dot(job.status, theme))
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
                                    .min_w_0()
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .text_xs()
                                    .text_color(theme.muted_foreground)
                                    .child(format!("{subtitle}  ·  {}", job.handle)),
                            )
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
                            })),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .flex_shrink_0()
                            .gap_1p5()
                            .child(div().mr_1().child(status_badge(job.status, theme)))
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
                                        .child(fluent_icon(FluentIcon::History, theme.foreground))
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
                                    .id(ElementId::Name(format!("cycle-job-dup-{j_idx}").into()))
                                    .p_1()
                                    .rounded_sm()
                                    .bg(theme.muted)
                                    .cursor_pointer()
                                    .child(fluent_icon(FluentIcon::Copy, theme.muted_foreground))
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
                                    .id(ElementId::Name(format!("cycle-job-del-{j_idx}").into()))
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
                                            format!("Delete job \"{h_del}\" from \"{p_del}\"?"),
                                            "This will permanently remove the job, its cover letter, JD, and snapshots.",
                                            "Delete Job",
                                            window,
                                            cx,
                                            move |_, cx| {
                                                {
                                                    let mut guard = state.lock().unwrap();
                                                    let _ = guard.apply_action(Action::DeleteJob {
                                                        pulse: p_del.clone(),
                                                        handle: h_del.clone(),
                                                    });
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
            .id("cycles-jobs-scroll")
            .flex_1()
            .min_h_0()
            .w_full()
            .min_w_0()
            .child(job_rows.w_full().min_w_0())
            .overflow_y_scrollbar()
    }
}
