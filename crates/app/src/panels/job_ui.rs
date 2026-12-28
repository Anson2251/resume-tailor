use chrono::{DateTime, Utc};
use gpui_kit::component::Theme;
use gpui_kit::*;
use resume_tailor_core::{Status, Workspace};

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
