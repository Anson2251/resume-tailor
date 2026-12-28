use crate::icons::{fluent_icon, FluentIcon};
use crate::state::SharedAppState;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::dock::{BasePanel, Panel, PanelEvent};
use gpui_kit::component::input::{Input, InputEvent, InputState, Textarea, TextareaState};
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::component::text::TextView;
use gpui_kit::component::{ActiveTheme, Sizable};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum JdViewMode {
    Preview,
    Edit,
}

/// Job Description (`jd.md`) & Job Metadata tab — drag next to Resume or Cover Letter for bi-panel reading!
pub struct JdPanel {
    focus_handle: FocusHandle,
    state: SharedAppState,
    pulse: String,
    handle: String,
    synced_version: u64,
    view_mode: JdViewMode,
    show_metadata: bool,
    company_input: Entity<InputState>,
    role_input: Entity<InputState>,
    posting_id_input: Entity<InputState>,
    url_input: Entity<InputState>,
    jd_input: Entity<TextareaState>,
    status_msg: Option<(String, bool)>,
    _subs: Vec<Subscription>,
}

impl JdPanel {
    pub fn new(
        state: SharedAppState,
        pulse: String,
        handle: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let (ver, posting, jd_text) = {
            let guard = state.lock().unwrap();
            let job = guard.workspace.jobs.get(&(pulse.clone(), handle.clone()));
            let posting = job.map(|j| j.posting.clone()).unwrap_or_default();
            let text = job.map(|j| j.jd.clone()).unwrap_or_default();
            (guard.version, posting, text)
        };

        let initial_mode = if jd_text.trim().is_empty() {
            JdViewMode::Edit
        } else {
            JdViewMode::Preview
        };

        let company_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(posting.company)
                .placeholder("Acme Inc.")
        });
        let role_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(posting.role)
                .placeholder("Frontend Engineer")
        });
        let posting_id_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(posting.posting_id.unwrap_or_default())
                .placeholder("Optional (e.g. 493075)")
        });
        let url_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(posting.url.unwrap_or_default())
                .placeholder("https://... (optional)")
        });
        let jd_input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .default_value(jd_text)
                .placeholder("Paste the job description here (saved to jd.md)...")
        });

        let mut subs = Vec::new();

        subs.push(cx.subscribe_in(
            &company_input,
            window,
            |this, st, ev: &InputEvent, _, cx| {
                if matches!(ev, InputEvent::Change) {
                    let val = st.read(cx).value().to_string();
                    this.update_job_field(cx, |j| {
                        j.posting.company = val;
                        j.refresh_name();
                    });
                }
            },
        ));
        subs.push(cx.subscribe_in(
            &role_input,
            window,
            |this, st, ev: &InputEvent, _, cx| {
                if matches!(ev, InputEvent::Change) {
                    let val = st.read(cx).value().to_string();
                    this.update_job_field(cx, |j| {
                        j.posting.role = val;
                        j.refresh_name();
                    });
                }
            },
        ));
        subs.push(cx.subscribe_in(
            &posting_id_input,
            window,
            |this, st, ev: &InputEvent, _, cx| {
                if matches!(ev, InputEvent::Change) {
                    let trimmed = st.read(cx).value().trim().to_string();
                    this.update_job_field(cx, |j| {
                        j.posting.posting_id = (!trimmed.is_empty()).then_some(trimmed);
                    });
                }
            },
        ));
        subs.push(cx.subscribe_in(
            &url_input,
            window,
            |this, st, ev: &InputEvent, _, cx| {
                if matches!(ev, InputEvent::Change) {
                    let trimmed = st.read(cx).value().trim().to_string();
                    this.update_job_field(cx, |j| {
                        j.posting.url = (!trimmed.is_empty()).then_some(trimmed);
                    });
                }
            },
        ));
        subs.push(cx.subscribe_in(
            &jd_input,
            window,
            |this, st, ev: &InputEvent, _, cx| {
                if matches!(ev, InputEvent::Change) {
                    let val = st.read(cx).value().to_string();
                    this.update_job_field(cx, |j| j.jd = val);
                }
            },
        ));

        Self {
            focus_handle: cx.focus_handle(),
            state,
            pulse,
            handle,
            synced_version: ver,
            view_mode: initial_mode,
            show_metadata: true,
            company_input,
            role_input,
            posting_id_input,
            url_input,
            jd_input,
            status_msg: None,
            _subs: subs,
        }
    }

    fn update_job_field(
        &mut self,
        cx: &mut Context<Self>,
        mutate: impl FnOnce(&mut resume_tailor_core::Job),
    ) {
        let mut guard = self.state.lock().unwrap();
        if let Some(j) = guard
            .workspace
            .jobs
            .get_mut(&(self.pulse.clone(), self.handle.clone()))
        {
            mutate(j);
            j.touch();
            let cloned = j.clone();
            let _ = guard.store.save_job(&self.pulse, &cloned);
            guard.version += 1;
            self.synced_version = guard.version;
        }
        cx.notify();
    }

    fn trigger_import_jd_pdf(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Select Job Description PDF".into()),
        });
        let state = self.state.clone();
        let pulse = self.pulse.clone();
        let handle = self.handle.clone();
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = rx.await else {
                return;
            };
            let Some(src_path) = paths.into_iter().next() else {
                return;
            };

            let job_dir = {
                let guard = state.lock().unwrap();
                guard.store.job_dir(&pulse, &handle)
            };

            let result: Result<(String, String), String> = cx
                .background_executor()
                .spawn(async move {
                    let bytes = std::fs::read(&src_path)
                        .map_err(|e| format!("Failed to read PDF: {e}"))?;
                    let extracted = resume_tailor_render::extract_pdf_text(&bytes)
                        .map_err(|e| format!("Failed to extract PDF text: {e}"))?;
                    let filename = src_path
                        .file_name()
                        .and_then(|n| n.to_str())
                        .filter(|n| !n.trim().is_empty())
                        .map(String::from)
                        .unwrap_or_else(|| "jd.pdf".to_string());
                    let dest_path = job_dir.join(&filename);
                    resume_tailor_store::atomic::write_atomic(&dest_path, &bytes)
                        .map_err(|e| format!("Failed to copy PDF to job folder: {e}"))?;
                    Ok((extracted, filename))
                })
                .await;

            let _ = this.update_in(cx, |view, window, cx| {
                match result {
                    Ok((extracted, filename)) => {
                        view.update_job_field(cx, |j| j.jd = extracted.clone());
                        view.jd_input.update(cx, |st, cx| {
                            st.set_value(extracted, window, cx);
                        });
                        view.status_msg = Some((
                            format!("Imported JD text and copied {filename} to job folder."),
                            false,
                        ));
                    }
                    Err(err) => {
                        view.status_msg = Some((err, true));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn sync_if_external_change(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (ver, posting, text) = {
            let guard = self.state.lock().unwrap();
            if guard.version == self.synced_version {
                return;
            }
            let job = guard
                .workspace
                .jobs
                .get(&(self.pulse.clone(), self.handle.clone()));
            let posting = job.map(|j| j.posting.clone()).unwrap_or_default();
            let text = job.map(|j| j.jd.clone()).unwrap_or_default();
            (guard.version, posting, text)
        };
        self.synced_version = ver;
        if self.company_input.read(cx).value().as_ref() != posting.company {
            self.company_input.update(cx, |st, cx| {
                st.set_value(posting.company, window, cx);
            });
        }
        if self.role_input.read(cx).value().as_ref() != posting.role {
            self.role_input.update(cx, |st, cx| {
                st.set_value(posting.role, window, cx);
            });
        }
        let pid = posting.posting_id.unwrap_or_default();
        if self.posting_id_input.read(cx).value().as_ref() != pid {
            self.posting_id_input.update(cx, |st, cx| {
                st.set_value(pid, window, cx);
            });
        }
        let url = posting.url.unwrap_or_default();
        if self.url_input.read(cx).value().as_ref() != url {
            self.url_input.update(cx, |st, cx| {
                st.set_value(url, window, cx);
            });
        }
        if self.jd_input.read(cx).value().as_ref() != text {
            self.jd_input.update(cx, |st, cx| {
                st.set_value(text, window, cx);
            });
        }
    }
}

impl EventEmitter<PanelEvent> for JdPanel {}

impl Focusable for JdPanel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl BasePanel for JdPanel {
    fn panel_name(&self) -> &'static str {
        "JdPanel"
    }
}

impl Panel for JdPanel {
    fn title(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        format!("JD: {}/{}", self.pulse, self.handle)
    }

    fn tab_name(&self, _: &App) -> Option<SharedString> {
        Some(format!("JD: {}", self.handle).into())
    }

    fn inner_padding(&self, _: &App) -> bool {
        false
    }
}

impl Render for JdPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync_if_external_change(window, cx);
        let theme = cx.theme().clone();
        let view_mode = self.view_mode;
        let show_metadata = self.show_metadata;
        let jd_text = self.jd_input.read(cx).value().to_string();
        let job_name = {
            let guard = self.state.lock().unwrap();
            guard
                .workspace
                .jobs
                .get(&(self.pulse.clone(), self.handle.clone()))
                .map(|j| j.name.clone())
                .filter(|n| !n.is_empty())
        };
        let header_title = match job_name {
            Some(name) => format!("JD — {name}"),
            None => format!("JD — {}/{}", self.pulse, self.handle),
        };

        let field_cell = |label: &'static str, input: &Entity<InputState>| {
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(label),
                )
                .child(Input::new(input).small())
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
                    .id("jd-mode-preview")
                    .px_2()
                    .py_0p5()
                    .rounded_sm()
                    .text_xs()
                    .cursor_pointer()
                    .when(view_mode == JdViewMode::Preview, |d| {
                        d.bg(theme.background)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.foreground)
                    })
                    .when(view_mode != JdViewMode::Preview, |d| {
                        d.text_color(theme.muted_foreground)
                    })
                    .child("Preview")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.view_mode = JdViewMode::Preview;
                        cx.notify();
                    })),
            )
            .child(
                div()
                    .id("jd-mode-edit")
                    .px_2()
                    .py_0p5()
                    .rounded_sm()
                    .text_xs()
                    .cursor_pointer()
                    .when(view_mode == JdViewMode::Edit, |d| {
                        d.bg(theme.background)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.foreground)
                    })
                    .when(view_mode != JdViewMode::Edit, |d| {
                        d.text_color(theme.muted_foreground)
                    })
                    .child("Edit")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.view_mode = JdViewMode::Edit;
                        cx.notify();
                    })),
            );

        div()
            .id("jd-panel-root")
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.background)
            .text_color(theme.foreground)
            .child(
                div()
                    .flex_shrink_0()
                    .px_4()
                    .py_2()
                    .bg(theme.tab_bar)
                    .border_b_1()
                    .border_color(theme.border)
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
                            .text_sm()
                            .font_weight(FontWeight::BOLD)
                            .child(header_title),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                Button::new("btn-toggle-jd-meta")
                                    .ghost()
                                    .small()
                                    .tooltip("Show or hide posting metadata")
                                    .child(if show_metadata {
                                        "Hide details"
                                    } else {
                                        "Details"
                                    })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.show_metadata = !this.show_metadata;
                                        cx.notify();
                                    })),
                            )
                            .child(mode_toggle)
                            .child(
                                Button::new("btn-import-jd-pdf")
                                    .ghost()
                                    .small()
                                    .tooltip("Import JD from PDF and copy PDF to job folder")
                                    .child(fluent_icon(
                                        FluentIcon::DocumentPdf,
                                        theme.secondary_foreground,
                                    ))
                                    .child("Import PDF")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.trigger_import_jd_pdf(window, cx);
                                    })),
                            ),
                    ),
            )
            .when_some(self.status_msg.clone(), |d, (msg, is_err)| {
                d.child(
                    div()
                        .flex_shrink_0()
                        .px_4()
                        .py_1p5()
                        .border_b_1()
                        .border_color(theme.border)
                        .bg(if is_err {
                            theme.danger.opacity(0.1)
                        } else {
                            theme.secondary
                        })
                        .text_xs()
                        .text_color(if is_err {
                            theme.danger
                        } else {
                            theme.primary
                        })
                        .child(msg),
                )
            })
            .when(show_metadata, |d| {
                d.child(
                    div()
                        .flex_shrink_0()
                        .px_4()
                        .py_3()
                        .border_b_1()
                        .border_color(theme.border)
                        .bg(theme.group_box)
                        .flex()
                        .flex_col()
                        .gap_2()
                        .child(
                            div()
                                .flex()
                                .gap_3()
                                .child(field_cell("Company", &self.company_input))
                                .child(field_cell("Role", &self.role_input)),
                        )
                        .child(
                            div()
                                .flex()
                                .gap_3()
                                .child(field_cell("Posting ID", &self.posting_id_input))
                                .child(field_cell("Posting URL", &self.url_input)),
                        ),
                )
            })
            .child(match view_mode {
                JdViewMode::Preview => div()
                    .id("jd-preview-scroll")
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .p_5()
                    .child(if jd_text.trim().is_empty() {
                        div()
                            .text_sm()
                            .text_color(theme.muted_foreground)
                            .child("No job description saved yet. Switch to Edit or Import PDF.")
                            .into_any_element()
                    } else {
                        TextView::markdown("jd-panel-md-preview", jd_text)
                            .selectable(true)
                            .into_any_element()
                    })
                    .overflow_y_scrollbar()
                    .into_any_element(),
                JdViewMode::Edit => div()
                    .id("jd-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .p_4()
                    .child(Textarea::new(&self.jd_input).h_full())
                    .into_any_element(),
            })
    }
}
