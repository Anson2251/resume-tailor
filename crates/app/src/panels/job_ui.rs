use crate::panels::ExplorerAction;
use crate::state::SharedAppState;
use chrono::{DateTime, Utc};
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::dialog::DialogFooter;
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::component::{ActiveTheme, Sizable, Theme, WindowExt as _};
use gpui_kit::*;
use resume_tailor_core::{Scope, Status, Workspace};
use std::rc::Rc;

/// Compact, sorted snapshot of a job's metadata shared by Explorer, Cycles list, and Kanban views.
#[derive(Debug, Clone)]
pub struct JobSummary {
    pub pulse: String,
    pub handle: String,
    pub name: String,
    pub company: String,
    pub role: String,
    pub posting_id: Option<String>,
    pub status: Status,
    pub snap_count: usize,
    pub sort_time: DateTime<Utc>,
}

impl JobSummary {
    pub fn display_name(&self) -> &str {
        if self.name.is_empty() {
            &self.handle
        } else {
            &self.name
        }
    }

    pub fn subtitle(&self) -> String {
        match (self.company.is_empty(), self.role.is_empty()) {
            (false, false) => format!("{} · {}", self.company, self.role),
            (false, true) => self.company.clone(),
            (true, false) => self.role.clone(),
            (true, true) => self.handle.clone(),
        }
    }
}

/// Return all jobs belonging to `pulse`, sorted newest-first by `Job::sort_timestamp()`,
/// breaking ties alphabetically by `handle`.
pub fn jobs_for_pulse(ws: &Workspace, pulse: &str) -> Vec<JobSummary> {
    let mut rows: Vec<JobSummary> = ws
        .jobs
        .iter()
        .filter(|((p, _), _)| p == pulse)
        .map(|((p, h), j)| JobSummary {
            pulse: p.clone(),
            handle: h.clone(),
            name: j.name.clone(),
            company: j.posting.company.clone(),
            role: j.posting.role.clone(),
            posting_id: j.posting.posting_id.clone(),
            status: j.status,
            snap_count: j.snapshots.len(),
            sort_time: j.sort_timestamp(),
        })
        .collect();
    rows.sort_by(|a, b| {
        b.sort_time
            .cmp(&a.sort_time)
            .then_with(|| a.handle.cmp(&b.handle))
    });
    rows
}

/// Consistent theme color for a job `Status` across all panels.
pub fn status_color(status: Status, theme: &Theme) -> Hsla {
    match status {
        Status::Draft => theme.muted_foreground,
        Status::Applied => theme.info,
        Status::Interviewing => theme.warning,
        Status::Offer => theme.success,
        Status::Rejected => theme.danger,
        Status::Withdrawn => theme.muted_foreground,
    }
}

/// Small circular color indicator for a job `Status`.
pub fn status_dot(status: Status, theme: &Theme) -> Div {
    div()
        .w(px(8.0))
        .h(px(8.0))
        .flex_shrink_0()
        .rounded_full()
        .bg(status_color(status, theme))
}

/// Compact pill badge displaying a job `Status` label.
pub fn status_badge(status: Status, theme: &Theme) -> Div {
    div()
        .flex_shrink_0()
        .px_1p5()
        .py_0p5()
        .rounded_sm()
        .bg(theme.muted)
        .text_xs()
        .text_color(theme.muted_foreground)
        .child(status.label())
}

/// Opens a compact confirmation dialog showing a brief summary of a job before opening it.
pub fn open_job_brief_dialog(
    state: SharedAppState,
    pulse: String,
    handle: String,
    window: &mut Window,
    cx: &mut App,
    on_action: impl Fn(ExplorerAction, &mut Window, &mut App) + 'static,
) {
    let snapshot = {
        let guard = state.lock().unwrap();
        let Some(job) = guard.workspace.jobs.get(&(pulse.clone(), handle.clone())) else {
            return;
        };
        let jd_trimmed = job.jd.trim();
        let jd_preview = if jd_trimmed.is_empty() {
            None
        } else {
            let mut chars = jd_trimmed.chars();
            let snippet: String = chars.by_ref().take(600).collect();
            let truncated = chars.next().is_some();
            Some(if truncated {
                format!("{snippet}…")
            } else {
                snippet
            })
        };
        (
            if job.name.is_empty() {
                handle.clone()
            } else {
                job.name.clone()
            },
            job.status,
            job.posting.company.clone(),
            job.posting.role.clone(),
            job.posting.board.clone(),
            job.posting.posting_id.clone(),
            job.posting.url.clone(),
            job.snapshots.len(),
            !job.letter.body.trim().is_empty(),
            !job.additional.body.trim().is_empty(),
            jd_preview,
        )
    };

    let (
        display_name,
        status,
        company,
        role,
        board,
        posting_id,
        url,
        snap_count,
        has_letter,
        has_additional,
        jd_preview,
    ) = snapshot;

    let on_action = Rc::new(on_action);
    let open_cb = on_action.clone();
    let cl_cb = on_action.clone();
    let jd_cb = on_action.clone();
    let hist_cb = on_action.clone();

    let p_open = pulse.clone();
    let h_open = handle.clone();
    let p_cl = pulse.clone();
    let h_cl = handle.clone();
    let p_jd = pulse.clone();
    let h_jd = handle.clone();
    let p_hist = pulse.clone();
    let h_hist = handle.clone();

    let commit_open: Rc<dyn Fn(&mut Window, &mut App)> =
        Rc::new(move |window: &mut Window, cx: &mut App| {
            window.close_dialog(cx);
            open_cb(
                ExplorerAction::OpenEditor(Scope::Job {
                    pulse: p_open.clone(),
                    handle: h_open.clone(),
                }),
                window,
                cx,
            );
        });
    let commit_ok = commit_open.clone();

    window.open_dialog(cx, move |dialog, _window, cx| {
        let theme = cx.theme().clone();
        let commit_btn = commit_open.clone();
        let commit_enter = commit_ok.clone();
        let cl_cb = cl_cb.clone();
        let jd_cb = jd_cb.clone();
        let hist_cb = hist_cb.clone();
        let p_cl = p_cl.clone();
        let h_cl = h_cl.clone();
        let p_jd = p_jd.clone();
        let h_jd = h_jd.clone();
        let p_hist = p_hist.clone();
        let h_hist = h_hist.clone();

        let mut meta_rows = div().flex().flex_col().gap_1().text_xs();
        let row = |label: &'static str, value: String, theme: &Theme| {
            div()
                .flex()
                .items_start()
                .gap_2()
                .min_w_0()
                .child(
                    div()
                        .w(px(76.0))
                        .flex_shrink_0()
                        .text_color(theme.muted_foreground)
                        .child(label),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .text_color(theme.foreground)
                        .child(value),
                )
        };

        if !company.is_empty() {
            meta_rows = meta_rows.child(row("Company", company.clone(), &theme));
        }
        if !role.is_empty() {
            meta_rows = meta_rows.child(row("Role", role.clone(), &theme));
        }
        if let Some(ref b) = board.as_deref().filter(|s| !s.is_empty()) {
            meta_rows = meta_rows.child(row("Board", (*b).to_string(), &theme));
        }
        if let Some(ref pid) = posting_id.as_deref().filter(|s| !s.is_empty()) {
            meta_rows = meta_rows.child(row("Posting ID", (*pid).to_string(), &theme));
        }
        if let Some(ref u) = url.as_deref().filter(|s| !s.is_empty()) {
            meta_rows = meta_rows.child(row("URL", (*u).to_string(), &theme));
        }

        let docs_summary = format!(
            "{snap_count} snapshot{} · Letter: {} · Additional: {}",
            if snap_count == 1 { "" } else { "s" },
            if has_letter { "Yes" } else { "No" },
            if has_additional { "Yes" } else { "No" },
        );

        let body = div()
            .py_1()
            .flex()
            .flex_col()
            .gap_3()
            .min_w_0()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(status_dot(status, &theme))
                            .child(status_badge(status, &theme)),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(format!("{pulse}  ·  {handle}")),
                    ),
            )
            .child(meta_rows)
            .child(
                div()
                    .px_2p5()
                    .py_1p5()
                    .rounded_sm()
                    .bg(theme.muted)
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(docs_summary),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.muted_foreground)
                            .child("Job Description"),
                    )
                    .child(
                        div()
                            .id("job-brief-jd-preview")
                            .max_h(px(180.0))
                            .p_2p5()
                            .rounded_sm()
                            .border_1()
                            .border_color(theme.border)
                            .bg(theme.sidebar)
                            .text_xs()
                            .text_color(if jd_preview.is_some() {
                                theme.foreground
                            } else {
                                theme.muted_foreground
                            })
                            .child(
                                jd_preview
                                    .clone()
                                    .unwrap_or_else(|| "No job description saved yet.".to_string()),
                            )
                            .overflow_y_scrollbar(),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1p5()
                    .child(
                        Button::new("job-brief-open-cl")
                            .ghost()
                            .xsmall()
                            .label("Cover Letter")
                            .on_click(move |_, window, cx| {
                                window.close_dialog(cx);
                                cl_cb(
                                    ExplorerAction::OpenLetter {
                                        pulse: p_cl.clone(),
                                        handle: h_cl.clone(),
                                    },
                                    window,
                                    cx,
                                );
                            }),
                    )
                    .child(
                        Button::new("job-brief-open-jd")
                            .ghost()
                            .xsmall()
                            .label("JD")
                            .on_click(move |_, window, cx| {
                                window.close_dialog(cx);
                                jd_cb(
                                    ExplorerAction::OpenJd {
                                        pulse: p_jd.clone(),
                                        handle: h_jd.clone(),
                                    },
                                    window,
                                    cx,
                                );
                            }),
                    )
                    .child(
                        Button::new("job-brief-open-hist")
                            .ghost()
                            .xsmall()
                            .label(format!("History ({snap_count})"))
                            .on_click(move |_, window, cx| {
                                window.close_dialog(cx);
                                hist_cb(
                                    ExplorerAction::OpenHistory {
                                        pulse: p_hist.clone(),
                                        handle: h_hist.clone(),
                                    },
                                    window,
                                    cx,
                                );
                            }),
                    ),
            );

        dialog
            .title(display_name.clone())
            .w(px(500.0))
            .child(body)
            .on_ok(move |_, window, cx| {
                commit_enter(window, cx);
                true
            })
            .footer(
                DialogFooter::new()
                    .child(
                        Button::new("job-brief-cancel")
                            .label("Cancel")
                            .on_click(|_, window, cx| window.close_dialog(cx)),
                    )
                    .child(
                        Button::new("job-brief-confirm-open")
                            .primary()
                            .label("Open Job")
                            .on_click(move |_, window, cx| commit_btn(window, cx)),
                    ),
            )
    });
}
