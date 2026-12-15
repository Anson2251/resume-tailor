use crate::icons::{fluent_icon, FluentIcon};
use crate::panels::PreviewTarget;
use crate::state::SharedAppState;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::dock::{BasePanel, Panel, PanelEvent};
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::component::{ActiveTheme, Sizable};
use gpui_kit::*;
use resume_tailor_core::{Action, TemplateProvenance};

/// Snapshot History panel for one job (shows all Finalised immutable snapshots with Preview, Export PDF, and Restore).
pub struct HistoryPanel {
    focus_handle: FocusHandle,
    state: SharedAppState,
    pulse: String,
    handle: String,
    status_msg: Option<String>,
    on_preview: Box<dyn Fn(PreviewTarget, &mut Window, &mut App) + 'static>,
}

impl HistoryPanel {
    pub fn new(
        state: SharedAppState,
        pulse: String,
        handle: String,
        on_preview: impl Fn(PreviewTarget, &mut Window, &mut App) + 'static,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            focus_handle: cx.focus_handle(),
            state,
            pulse,
            handle,
            status_msg: None,
            on_preview: Box::new(on_preview),
        }
    }
}

impl EventEmitter<PanelEvent> for HistoryPanel {}

impl Focusable for HistoryPanel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl BasePanel for HistoryPanel {
    fn panel_name(&self) -> &'static str {
        "HistoryPanel"
    }
}

impl Panel for HistoryPanel {
    fn title(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        format!("History: {}/{}", self.pulse, self.handle)
    }

    fn tab_name(&self, _: &App) -> Option<SharedString> {
        Some(format!("History: {}", self.handle).into())
    }

    fn inner_padding(&self, _: &App) -> bool {
        false
    }
}

impl Render for HistoryPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let snapshots = {
            let guard = self.state.lock().unwrap();
            guard
                .workspace
                .jobs
                .get(&(self.pulse.clone(), self.handle.clone()))
                .map(|j| j.snapshots.clone())
                .unwrap_or_default()
        };

        let mut list = div().flex().flex_col().gap_2().p_4();
        if let Some(msg) = &self.status_msg {
            list = list.child(
                div()
                    .px_3()
                    .py_1()
                    .rounded_md()
                    .bg(theme.secondary)
                    .text_xs()
                    .text_color(theme.primary)
                    .child(msg.clone()),
            );
        }

        if snapshots.is_empty() {
            list = list.child(
                div()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child("No finalised snapshots yet. Click 'Finalise Snapshot' in the job editor to capture an immutable version."),
            );
        } else {
            for (idx, snap) in snapshots.iter().enumerate().rev() {
                let snap_id = snap.id;
                let pulse_prev = self.pulse.clone();
                let handle_prev = self.handle.clone();
                let pulse_exp = self.pulse.clone();
                let handle_exp = self.handle.clone();
                let pulse_res = self.pulse.clone();
                let handle_res = self.handle.clone();
                let tpl_desc = match &snap.resume_template {
                    TemplateProvenance::Builtin { name, .. } => format!("built-in:{name}"),
                    TemplateProvenance::Custom { name, .. } => format!("custom:{name} (embedded)"),
                };

                list = list.child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .p_3()
                        .rounded_md()
                        .bg(theme.group_box)
                        .border_1()
                        .border_color(theme.border)
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .child(
                                    div()
                                        .text_sm()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child(
                                            snap.label
                                                .clone()
                                                .unwrap_or_else(|| format!("Snapshot #{}", idx + 1)),
                                        ),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(theme.muted_foreground)
                                        .child(format!(
                                            "{} · {}",
                                            snap.created_at.format("%Y-%m-%d %H:%M UTC"),
                                            tpl_desc
                                        )),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_1()
                                .child(
                                    Button::new(ElementId::Name(format!("prev-snap-{idx}").into()))
                                        .ghost()
                                        .xsmall()
                                        .tooltip("Preview Snapshot")
                                        .child(fluent_icon(
                                            FluentIcon::DocumentPdf,
                                            theme.primary,
                                        ))
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            (this.on_preview)(
                                                PreviewTarget::Snapshot {
                                                    pulse: pulse_prev.clone(),
                                                    handle: handle_prev.clone(),
                                                    snapshot_id: snap_id,
                                                    is_letter: false,
                                                },
                                                window,
                                                cx,
                                            );
                                        })),
                                )
                                .child(
                                    Button::new(ElementId::Name(format!("exp-snap-{idx}").into()))
                                        .ghost()
                                        .xsmall()
                                        .tooltip("Export Snapshot PDF")
                                        .child(fluent_icon(
                                            FluentIcon::ArrowDownload,
                                            theme.secondary_foreground,
                                        ))
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            let exported = {
                                                let guard = this.state.lock().unwrap();
                                                guard
                                                    .workspace
                                                    .jobs
                                                    .get(&(pulse_exp.clone(), handle_exp.clone()))
                                                    .and_then(|j| {
                                                        j.snapshots.iter().find(|s| s.id == snap_id)
                                                    })
                                                    .map(|s| {
                                                        let ov = match &s.resume_template {
                                                            TemplateProvenance::Custom {
                                                                source,
                                                                ..
                                                            } => Some((
                                                                source.as_str(),
                                                                s.resume_template.clone(),
                                                            )),
                                                            TemplateProvenance::Builtin { .. } => {
                                                                None
                                                            }
                                                        };
                                                        match guard
                                                            .engine
                                                            .compile_resume(&s.resume, ov)
                                                        {
                                                            Ok(pdf) => {
                                                                let out = guard
                                                                    .store
                                                                    .job_dir(
                                                                        &pulse_exp,
                                                                        &handle_exp,
                                                                    )
                                                                    .join(format!(
                                                                        "resume-{}.pdf",
                                                                        s.created_at
                                                                            .format("%Y%m%d-%H%M")
                                                                    ));
                                                                match resume_tailor_store::atomic::write_atomic(
                                                                    &out,
                                                                    &pdf.bytes,
                                                                ) {
                                                                    Ok(()) => {
                                                                        Ok((out, pdf.page_count))
                                                                    }
                                                                    Err(e) => Err(e.to_string()),
                                                                }
                                                            }
                                                            Err(e) => Err(e.to_string()),
                                                        }
                                                    })
                                            };
                                            match exported {
                                                Some(Ok((out, page_count))) => {
                                                    this.status_msg = Some(format!(
                                                        "Exported {}",
                                                        out.display()
                                                    ));
                                                    crate::panels::dialogs::handle_pdf_exported(
                                                        out, page_count, window, cx,
                                                    );
                                                }
                                                Some(Err(e)) => {
                                                    this.status_msg =
                                                        Some(format!("Export failed: {e}"));
                                                }
                                                None => {}
                                            }
                                            cx.notify();
                                        })),
                                )
                                .child(
                                    Button::new(ElementId::Name(
                                        format!("restore-snap-{idx}").into(),
                                    ))
                                    .ghost()
                                    .xsmall()
                                    .tooltip("Restore Snapshot to Draft")
                                    .child(fluent_icon(
                                        FluentIcon::ArrowUndo,
                                        theme.secondary_foreground,
                                    ))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        let mut guard = this.state.lock().unwrap();
                                        let _ = guard.apply_action(Action::RestoreSnapshot {
                                            pulse: pulse_res.clone(),
                                            handle: handle_res.clone(),
                                            snapshot_id: snap_id,
                                        });
                                        this.status_msg = Some("Snapshot restored to draft.".into());
                                        cx.notify();
                                    })),
                                ),
                        ),
                );
            }
        }

        div()
            .id("history-panel-root")
            .size_full()
            .bg(theme.background)
            .text_color(theme.foreground)
            .child(list)
            .overflow_y_scrollbar()
    }
}
