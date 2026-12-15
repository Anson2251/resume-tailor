use crate::config;
use crate::icons::{fluent_icon, FluentIcon};
use crate::panels::dialogs::{
    open_confirm_delete_dialog, open_new_job_dialog, open_rename_file_dialog,
};
use crate::panels::PreviewTarget;
use crate::state::SharedAppState;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::dock::{BasePanel, Panel, PanelEvent};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::menu::{ContextMenuExt, PopupMenuItem};
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::component::{ActiveTheme, Sizable};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use resume_tailor_core::{Action, Scope, Status};

/// Emitted when the user clicks a document in the left workspace explorer.
#[derive(Debug, Clone)]
pub enum ExplorerAction {
    OpenEditor(Scope),
    OpenPreview(PreviewTarget),
    OpenLetter { pulse: String, handle: String },
    OpenJd { pulse: String, handle: String },
    OpenHistory { pulse: String, handle: String },
}

pub struct ExplorerPanel {
    focus_handle: FocusHandle,
    state: SharedAppState,
    active_pulse: Option<String>,
    filter_input: Entity<InputState>,
    on_action: Box<dyn Fn(ExplorerAction, &mut Window, &mut App) + 'static>,
    _subs: Vec<Subscription>,
}

impl ExplorerPanel {
    pub fn new(
        state: SharedAppState,
        active_pulse: Option<String>,
        on_action: impl Fn(ExplorerAction, &mut Window, &mut App) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let filter_input = cx.new(|cx| InputState::new(window, cx).placeholder("Filter jobs..."));

        let sub = cx.subscribe_in(&filter_input, window, |_, _, ev: &InputEvent, _, cx| {
            if matches!(ev, InputEvent::Change) {
                cx.notify();
            }
        });

        Self {
            focus_handle: cx.focus_handle(),
            state,
            active_pulse,
            filter_input,
            on_action: Box::new(on_action),
            _subs: vec![sub],
        }
    }

    pub fn set_active_pulse(&mut self, pulse: Option<String>, cx: &mut Context<Self>) {
        if self.active_pulse != pulse {
            self.active_pulse = pulse;
            cx.notify();
        }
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

impl EventEmitter<PanelEvent> for ExplorerPanel {}

impl Focusable for ExplorerPanel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl BasePanel for ExplorerPanel {
    fn panel_name(&self) -> &'static str {
        "ExplorerPanel"
    }

    fn closable(&self, _: &App) -> bool {
        false
    }
}

impl Panel for ExplorerPanel {
    fn title(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        "Jobs"
    }

    fn tab_name(&self, _: &App) -> Option<SharedString> {
        Some("Jobs".into())
    }
}

impl Render for ExplorerPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let query = self.filter_input.read(cx).value().to_lowercase();

        struct JobRowInfo {
            pulse: String,
            handle: String,
            company: String,
            role: String,
            posting_id: Option<String>,
            status: Status,
            snap_count: usize,
            pdfs: Vec<std::path::PathBuf>,
        }

        let (active_pulse, jobs) = {
            let guard = self.state.lock().unwrap();
            let active_pulse = self
                .active_pulse
                .as_ref()
                .filter(|p| guard.workspace.pulses.contains_key(*p))
                .cloned()
                .or_else(|| guard.workspace.pulses.keys().next().cloned());

            let jobs: Vec<JobRowInfo> = if let Some(ref ap) = active_pulse {
                guard
                    .workspace
                    .jobs
                    .iter()
                    .filter(|((p, _), _)| p == ap)
                    .map(|((p, h), j)| {
                        let pdfs: Vec<std::path::PathBuf> = guard
                            .store
                            .list_attachments(p, h)
                            .unwrap_or_default()
                            .into_iter()
                            .filter(|path| {
                                path.extension()
                                    .and_then(|e| e.to_str())
                                    .is_some_and(|e| e.eq_ignore_ascii_case("pdf"))
                            })
                            .collect();
                        JobRowInfo {
                            pulse: p.clone(),
                            handle: h.clone(),
                            company: j.posting.company.clone(),
                            role: j.posting.role.clone(),
                            posting_id: j.posting.posting_id.clone(),
                            status: j.status,
                            snap_count: j.snapshots.len(),
                            pdfs,
                        }
                    })
                    .collect()
            } else {
                Vec::new()
            };
            (active_pulse, jobs)
        };

        if self.active_pulse != active_pulse {
            self.active_pulse = active_pulse.clone();
        }

        let mut pinned_header = div()
            .w_full()
            .min_w_0()
            .flex_shrink_0()
            .flex()
            .flex_col()
            .gap_2()
            .px_3()
            .pt_3()
            .pb_2()
            .border_b_1()
            .border_color(theme.border)
            .child(Input::new(&self.filter_input))
            .child(
                div()
                    .mt_1()
                    .text_xs()
                    .font_weight(FontWeight::BOLD)
                    .text_color(theme.muted_foreground)
                    .child("MASTER"),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px_2()
                    .py_1()
                    .rounded_sm()
                    .bg(theme.secondary)
                    .child(
                        div()
                            .id("open-master-ed")
                            .flex()
                            .items_center()
                            .gap_1p5()
                            .text_xs()
                            .text_color(theme.secondary_foreground)
                            .cursor_pointer()
                            .child(fluent_icon(
                                FluentIcon::Document,
                                theme.secondary_foreground,
                            ))
                            .child("Master Resume")
                            .on_click(cx.listener(|this, _, window, cx| {
                                (this.on_action)(ExplorerAction::OpenEditor(Scope::Master), window, cx);
                            })),
                    )
                    .child(
                        Button::new("open-master-prev")
                            .ghost()
                            .xsmall()
                            .tooltip("Preview Master Resume PDF")
                            .child(fluent_icon(FluentIcon::DocumentPdf, theme.foreground))
                            .on_click(cx.listener(|this, _, window, cx| {
                                (this.on_action)(
                                    ExplorerAction::OpenPreview(PreviewTarget::Resume(Scope::Master)),
                                    window,
                                    cx,
                                );
                            })),
                    ),
            );

        let mut tree = div()
            .w_full()
            .min_w_0()
            .overflow_hidden()
            .flex()
            .flex_col()
            .gap_2()
            .p_3();

        if let Some(pulse) = active_pulse {
            let p_idx = 0usize;
            let pulse_for_add = pulse.clone();
            pinned_header = pinned_header.child(
                div()
                    .mt_2()
                    .w_full()
                    .min_w_0()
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
                            .font_weight(FontWeight::BOLD)
                            .text_color(theme.muted_foreground)
                            .child(format!("JOBS · {}", pulse.to_uppercase())),
                    )
                    .child(
                        div()
                            .id("pulse-add-job")
                            .flex_shrink_0()
                            .px_1p5()
                            .py_0p5()
                            .rounded_sm()
                            .bg(theme.primary)
                            .text_color(theme.primary_foreground)
                            .text_xs()
                            .flex()
                            .items_center()
                            .gap_0p5()
                            .cursor_pointer()
                            .child(fluent_icon(
                                FluentIcon::Add,
                                theme.primary_foreground,
                            ))
                            .child("Job")
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.open_new_job_dialog(pulse_for_add.clone(), window, cx);
                            })),
                    ),
            );

            for (j_idx, job) in jobs
                .iter()
                .filter(|j| {
                    query.is_empty()
                        || j.role.to_lowercase().contains(&query)
                        || j.company.to_lowercase().contains(&query)
                        || j.handle.to_lowercase().contains(&query)
                        || j.posting_id
                            .as_deref()
                            .is_some_and(|pid| pid.to_lowercase().contains(&query))
                })
                .enumerate()
            {
                let jp = &job.pulse;
                let handle = &job.handle;
                let status = job.status;
                let snap_count = job.snap_count;
                let pdfs = &job.pdfs;

                let position_label = if job.role.trim().is_empty() {
                    handle.clone()
                } else {
                    job.role.clone()
                };
                let description_label = match (
                    job.company.trim().is_empty(),
                    job.posting_id.as_deref().map(str::trim).filter(|s| !s.is_empty()),
                ) {
                    (false, Some(pid)) => format!("{} ({pid})", job.company.trim()),
                    (false, None) => job.company.trim().to_string(),
                    (true, Some(pid)) => format!("({pid})"),
                    (true, None) => String::new(),
                };

                let scope_ed = Scope::Job {
                    pulse: jp.clone(),
                    handle: handle.clone(),
                };
                let scope_prev = scope_ed.clone();
                let l_pulse = jp.clone();
                let l_handle = handle.clone();
                let lp_pulse = jp.clone();
                let lp_handle = handle.clone();
                let jd_pulse = jp.clone();
                let jd_handle = handle.clone();
                let h_pulse = jp.clone();
                let h_handle = handle.clone();
                let dup_pulse = jp.clone();
                let dup_handle = handle.clone();
                let del_pulse = jp.clone();
                let del_handle = handle.clone();

                let status_color = match status {
                    Status::Draft => theme.muted_foreground,
                    Status::Applied => theme.primary,
                    Status::Interviewing => theme.warning,
                    Status::Offer => theme.success,
                    Status::Rejected | Status::Withdrawn => theme.danger,
                };

                tree = tree.child(
                    div()
                        .w_full()
                        .min_w_0()
                        .overflow_hidden()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .px_2()
                        .py_1p5()
                        .rounded_sm()
                        .bg(theme.background)
                        .hover(|s| s.bg(theme.list_hover))
                        .border_1()
                        .border_color(theme.border)
                        .child(
                            div()
                                .w_full()
                                .min_w_0()
                                .flex()
                                .items_start()
                                .justify_between()
                                .gap_1()
                                .child(
                                    div()
                                        .id(ElementId::Name(
                                            format!("job-ed-{p_idx}-{j_idx}").into(),
                                        ))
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
                                                .min_w_0()
                                                .gap_1p5()
                                                .text_xs()
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(theme.foreground)
                                                .child(
                                                    div()
                                                        .w(px(6.0))
                                                        .h(px(6.0))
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
                                                        .child(position_label),
                                                ),
                                        )
                                        .when(!description_label.is_empty(), |d| {
                                            d.child(
                                                div()
                                                    .pl(px(12.0))
                                                    .min_w_0()
                                                    .overflow_hidden()
                                                    .whitespace_nowrap()
                                                    .text_ellipsis()
                                                    .text_xs()
                                                    .text_color(theme.muted_foreground)
                                                    .child(description_label),
                                            )
                                        })
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            (this.on_action)(
                                                ExplorerAction::OpenEditor(scope_ed.clone()),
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
                                        .gap_0p5()
                                        .child(
                                            div()
                                                .id(ElementId::Name(
                                                    format!("job-dup-{p_idx}-{j_idx}").into(),
                                                ))
                                                .p_0p5()
                                                .rounded_sm()
                                                .cursor_pointer()
                                                .child(fluent_icon(
                                                    FluentIcon::Copy,
                                                    theme.muted_foreground,
                                                ))
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    let mut guard = this.state.lock().unwrap();
                                                    let copy_handle = format!("{dup_handle}-copy");
                                                    let _ = guard.apply_action(Action::DuplicateJob {
                                                        source_pulse: dup_pulse.clone(),
                                                        source_handle: dup_handle.clone(),
                                                        target_pulse: dup_pulse.clone(),
                                                        target_handle: copy_handle,
                                                    });
                                                    cx.notify();
                                                })),
                                        )
                                        .child(
                                            div()
                                                .id(ElementId::Name(
                                                    format!("job-del-{p_idx}-{j_idx}").into(),
                                                ))
                                                .p_0p5()
                                                .rounded_sm()
                                                .cursor_pointer()
                                                .child(fluent_icon(
                                                    FluentIcon::Dismiss,
                                                    theme.danger,
                                                ))
                                                .on_click(cx.listener(move |this, _, window, cx| {
                                                    let state = this.state.clone();
                                                    let del_pulse = del_pulse.clone();
                                                    let del_handle = del_handle.clone();
                                                    let weak_self = cx.entity().downgrade();
                                                    open_confirm_delete_dialog(
                                                        "Delete Job?",
                                                        format!(
                                                            "Delete job \"{del_handle}\" from \"{del_pulse}\"?"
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
                                                                        pulse: del_pulse.clone(),
                                                                        handle: del_handle.clone(),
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
                        )
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap_0p5()
                                .child(
                                    Button::new(ElementId::Name(
                                        format!("job-prev-{p_idx}-{j_idx}").into(),
                                    ))
                                    .ghost()
                                    .xsmall()
                                    .tooltip("Resume PDF")
                                    .child(fluent_icon(
                                        FluentIcon::DocumentPdf,
                                        theme.secondary_foreground,
                                    ))
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        (this.on_action)(
                                            ExplorerAction::OpenPreview(PreviewTarget::Resume(
                                                scope_prev.clone(),
                                            )),
                                            window,
                                            cx,
                                        );
                                    })),
                                )
                                .child(
                                    Button::new(ElementId::Name(
                                        format!("job-let-{p_idx}-{j_idx}").into(),
                                    ))
                                    .ghost()
                                    .xsmall()
                                    .tooltip("Cover Letter")
                                    .child(fluent_icon(
                                        FluentIcon::Mail,
                                        theme.secondary_foreground,
                                    ))
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        (this.on_action)(
                                            ExplorerAction::OpenLetter {
                                                pulse: l_pulse.clone(),
                                                handle: l_handle.clone(),
                                            },
                                            window,
                                            cx,
                                        );
                                    })),
                                )
                                .child(
                                    Button::new(ElementId::Name(
                                        format!("job-clpdf-{p_idx}-{j_idx}").into(),
                                    ))
                                    .ghost()
                                    .xsmall()
                                    .tooltip("Cover Letter PDF")
                                    .child(fluent_icon(
                                        FluentIcon::MailRead,
                                        theme.secondary_foreground,
                                    ))
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        (this.on_action)(
                                            ExplorerAction::OpenPreview(PreviewTarget::Letter {
                                                pulse: lp_pulse.clone(),
                                                handle: lp_handle.clone(),
                                            }),
                                            window,
                                            cx,
                                        );
                                    })),
                                )
                                .child(
                                    Button::new(ElementId::Name(
                                        format!("job-jd-{p_idx}-{j_idx}").into(),
                                    ))
                                    .ghost()
                                    .xsmall()
                                    .tooltip("Job Description")
                                    .child(fluent_icon(
                                        FluentIcon::Briefcase,
                                        theme.secondary_foreground,
                                    ))
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        (this.on_action)(
                                            ExplorerAction::OpenJd {
                                                pulse: jd_pulse.clone(),
                                                handle: jd_handle.clone(),
                                            },
                                            window,
                                            cx,
                                        );
                                    })),
                                )
                                .child(
                                    Button::new(ElementId::Name(
                                        format!("job-hist-{p_idx}-{j_idx}").into(),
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
                                                theme.secondary_foreground,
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
                                                pulse: h_pulse.clone(),
                                                handle: h_handle.clone(),
                                            },
                                            window,
                                            cx,
                                        );
                                    })),
                                )
                                .children(pdfs.iter().enumerate().map(|(a_idx, pdf_path)| {
                                    let p = pdf_path.clone();
                                    let p_rename = pdf_path.clone();
                                    let p_reveal = pdf_path.clone();
                                    let p_del = pdf_path.clone();
                                    let add_pulse = jp.clone();
                                    let add_handle = handle.clone();
                                    let add_state = self.state.clone();
                                    let weak_add = cx.entity().downgrade();
                                    let weak_rename = cx.entity().downgrade();
                                    let weak_del = cx.entity().downgrade();
                                    let fname = pdf_path
                                        .file_name()
                                        .and_then(|n| n.to_str())
                                        .unwrap_or("file.pdf")
                                        .to_string();
                                    let fname_del = fname.clone();
                                    let reveal_label =
                                        format!("Reveal in {}", config::file_manager_name());
                                    div()
                                        .id(ElementId::Name(
                                            format!("job-att-{p_idx}-{j_idx}-{a_idx}").into(),
                                        ))
                                        .px_1()
                                        .rounded_sm()
                                        .bg(theme.muted)
                                        .text_color(theme.muted_foreground)
                                        .text_xs()
                                        .cursor_pointer()
                                        .child(fname)
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            (this.on_action)(
                                                ExplorerAction::OpenPreview(
                                                    PreviewTarget::PdfFile(p.clone()),
                                                ),
                                                window,
                                                cx,
                                            );
                                        }))
                                        .context_menu(move |menu, _window, _cx| {
                                            let p_rename = p_rename.clone();
                                            let p_reveal = p_reveal.clone();
                                            let p_del = p_del.clone();
                                            let add_pulse = add_pulse.clone();
                                            let add_handle = add_handle.clone();
                                            let add_state = add_state.clone();
                                            let weak_add = weak_add.clone();
                                            let weak_rename = weak_rename.clone();
                                            let weak_del = weak_del.clone();
                                            let fname_del = fname_del.clone();
                                            let reveal_label = reveal_label.clone();
                                            menu.item(PopupMenuItem::new("Add File...").on_click(
                                                move |_, _, cx| {
                                                    let rx = cx.prompt_for_paths(PathPromptOptions {
                                                        files: true,
                                                        directories: false,
                                                        multiple: true,
                                                        prompt: Some(
                                                            "Add file(s) to job folder".into(),
                                                        ),
                                                    });
                                                    let job_dir = {
                                                        let guard = add_state.lock().unwrap();
                                                        guard
                                                            .store
                                                            .job_dir(&add_pulse, &add_handle)
                                                    };
                                                    let weak = weak_add.clone();
                                                    cx.spawn(async move |cx| {
                                                        let Ok(Ok(Some(paths))) = rx.await else {
                                                            return;
                                                        };
                                                        let copied = cx
                                                            .background_executor()
                                                            .spawn(async move {
                                                                let mut any = false;
                                                                for src in paths {
                                                                    let Some(name) = src
                                                                        .file_name()
                                                                        .and_then(|n| n.to_str())
                                                                        .filter(|n| !n.trim().is_empty())
                                                                    else {
                                                                        continue;
                                                                    };
                                                                    if let Ok(bytes) =
                                                                        std::fs::read(&src)
                                                                    {
                                                                        let dest =
                                                                            job_dir.join(name);
                                                                        if resume_tailor_store::atomic::write_atomic(
                                                                            &dest, &bytes,
                                                                        )
                                                                        .is_ok()
                                                                        {
                                                                            any = true;
                                                                        }
                                                                    }
                                                                }
                                                                any
                                                            })
                                                            .await;
                                                        if copied {
                                                            let _ = cx.update(|cx| {
                                                                let _ = weak.update(cx, |_, cx| {
                                                                    cx.notify();
                                                                });
                                                            });
                                                        }
                                                    })
                                                    .detach();
                                                },
                                            ))
                                            .item(PopupMenuItem::new("Rename...").on_click(
                                                move |_, window, cx| {
                                                    let weak = weak_rename.clone();
                                                    open_rename_file_dialog(
                                                        p_rename.clone(),
                                                        window,
                                                        cx,
                                                        move |_, _, cx| {
                                                            let _ = weak.update(cx, |_, cx| {
                                                                cx.notify();
                                                            });
                                                        },
                                                    );
                                                },
                                            ))
                                            .item(
                                                PopupMenuItem::new(reveal_label).on_click(
                                                    move |_, _, _| {
                                                        config::reveal_in_file_manager(&p_reveal);
                                                    },
                                                ),
                                            )
                                            .separator()
                                            .item(
                                                PopupMenuItem::element(move |_window, cx| {
                                                    div()
                                                        .text_color(cx.theme().danger)
                                                        .child("Delete...")
                                                })
                                                .on_click(move |_, window, cx| {
                                                    let p_del = p_del.clone();
                                                    let weak = weak_del.clone();
                                                    open_confirm_delete_dialog(
                                                        "Delete File?",
                                                        format!("Delete \"{fname_del}\"?"),
                                                        "This will permanently delete the file from disk.",
                                                        "Delete",
                                                        window,
                                                        cx,
                                                        move |_, cx| {
                                                            let _ = std::fs::remove_file(&p_del);
                                                            let _ = weak.update(cx, |_, cx| {
                                                                cx.notify();
                                                            });
                                                        },
                                                    );
                                                },
                                            ))
                                        })
                                })),
                        ),
                );
            }
        }

        div()
            .id("explorer-root")
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.sidebar)
            .text_color(theme.sidebar_foreground)
            .child(pinned_header)
            .child(
                div()
                    .id("explorer-jobs-scroll")
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .min_w_0()
                    .child(tree)
                    .overflow_y_scrollbar(),
            )
    }
}
