use crate::state::SharedAppState;
use chrono::Utc;
use gpui_kit::component::dock::{BasePanel, Panel, PanelEvent};
use gpui_kit::component::input::{Input, InputEvent, InputState, Textarea, TextareaState};
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{ActiveTheme, Sizable, Theme};
use gpui_kit::*;
use resume_tailor_core::{default_credential_line, resolve_letter, DateMode, Recipient};

/// Cover letter form tab mirroring `CoverLetterForm.vue`, mapped cleanly to `Posting` + `Letter`.
pub struct CoverLetterPanel {
    focus_handle: FocusHandle,
    state: SharedAppState,
    pulse: String,
    handle: String,
    status_msg: Option<String>,
    synced_version: u64,
    recipient_title: Entity<InputState>,
    recipient_address: Entity<TextareaState>,
    role_input: Entity<InputState>,
    posting_id_input: Entity<InputState>,
    body_input: Entity<TextareaState>,
    signoff_input: Entity<InputState>,
    credential_input: Entity<InputState>,
    date_custom_input: Entity<InputState>,
    _subs: Vec<Subscription>,
}

impl CoverLetterPanel {
    pub fn new(
        state: SharedAppState,
        pulse: String,
        handle: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let (ver, job, cred_placeholder) = {
            let guard = state.lock().unwrap();
            let job = guard
                .workspace
                .jobs
                .get(&(pulse.clone(), handle.clone()))
                .cloned();
            let cred_ph = default_credential_line(
                &guard.workspace.master,
                guard.workspace.pulses.get(&pulse),
                job.as_ref(),
            );
            (guard.version, job, cred_ph)
        };

        let (rec_title, rec_addr, role, pid, body, signoff, cred, date_custom) =
            if let Some(j) = &job {
                let rt = j
                    .posting
                    .recipient
                    .as_ref()
                    .map(|r| r.name_or_title.clone())
                    .unwrap_or_default();
                let ra = j
                    .posting
                    .recipient
                    .as_ref()
                    .map(|r| r.address.clone())
                    .unwrap_or_default();
                let dc = match &j.letter.date {
                    DateMode::Custom { value } => value.clone(),
                    DateMode::Auto => String::new(),
                };
                (
                    rt,
                    ra,
                    j.posting.role.clone(),
                    j.posting.posting_id.clone().unwrap_or_default(),
                    j.letter.body.clone(),
                    j.letter.signoff.clone().unwrap_or_default(),
                    j.tailoring.credential_line.clone().unwrap_or_default(),
                    dc,
                )
            } else {
                Default::default()
            };

        let recipient_title = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(rec_title)
                .placeholder("Hiring Team")
        });
        let recipient_address = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(2, 4)
                .default_value(rec_addr)
                .placeholder("Company street, city...")
        });
        let role_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(role)
                .placeholder("Target role (used in Re: line)")
        });
        let posting_id_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(pid)
                .placeholder("493075")
        });
        let body_input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(10, 24)
                .default_value(body)
                .placeholder("Write your cover letter here (Markdown)...")
        });
        let signoff_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(signoff)
                .placeholder("Sincerely,")
        });
        let credential_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(cred)
                .placeholder(if cred_placeholder.is_empty() {
                    "e.g. BCS Candidate | University of Waterloo".to_string()
                } else {
                    cred_placeholder
                })
        });
        let date_custom_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(date_custom)
                .placeholder("December 12, 2026")
        });

        let mut subs = Vec::new();

        macro_rules! bind_job_field {
            ($entity:expr, $setter:expr) => {{
                let sub = cx.subscribe_in(
                    &$entity,
                    window,
                    |this: &mut Self, st, ev: &InputEvent, _, cx| {
                        if matches!(ev, InputEvent::Change) {
                            let val = st.read(cx).value().to_string();
                            let mut guard = this.state.lock().unwrap();
                            if let Some(j) = guard
                                .workspace
                                .jobs
                                .get_mut(&(this.pulse.clone(), this.handle.clone()))
                            {
                                ($setter)(j, val);
                                j.revision += 1;
                                let cloned = j.clone();
                                let _ = guard.store.save_job(&this.pulse, &cloned);
                                guard.version += 1;
                                this.synced_version = guard.version;
                            }
                            cx.notify();
                        }
                    },
                );
                subs.push(sub);
            }};
        }

        bind_job_field!(recipient_title, |j: &mut resume_tailor_core::Job, val| {
            let rec = j.posting.recipient.get_or_insert_with(Recipient::default);
            rec.name_or_title = val;
        });
        bind_job_field!(recipient_address, |j: &mut resume_tailor_core::Job, val| {
            let rec = j.posting.recipient.get_or_insert_with(Recipient::default);
            rec.address = val;
        });
        bind_job_field!(role_input, |j: &mut resume_tailor_core::Job, val| {
            j.posting.role = val;
        });
        bind_job_field!(posting_id_input, |j: &mut resume_tailor_core::Job, val: String| {
            j.posting.posting_id = if val.trim().is_empty() { None } else { Some(val) };
        });
        bind_job_field!(body_input, |j: &mut resume_tailor_core::Job, val| {
            j.letter.body = val;
        });
        bind_job_field!(signoff_input, |j: &mut resume_tailor_core::Job, val: String| {
            j.letter.signoff = if val.trim().is_empty() { None } else { Some(val) };
        });
        bind_job_field!(credential_input, |j: &mut resume_tailor_core::Job, val: String| {
            j.tailoring.credential_line = if val.trim().is_empty() { None } else { Some(val) };
        });
        bind_job_field!(date_custom_input, |j: &mut resume_tailor_core::Job, val: String| {
            j.letter.date = if val.trim().is_empty() {
                DateMode::Auto
            } else {
                DateMode::Custom { value: val }
            };
        });

        Self {
            focus_handle: cx.focus_handle(),
            state,
            pulse,
            handle,
            status_msg: None,
            synced_version: ver,
            recipient_title,
            recipient_address,
            role_input,
            posting_id_input,
            body_input,
            signoff_input,
            credential_input,
            date_custom_input,
            _subs: subs,
        }
    }

    fn sync_if_external_change(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (ver, body) = {
            let guard = self.state.lock().unwrap();
            if guard.version == self.synced_version {
                return;
            }
            let body = guard
                .workspace
                .jobs
                .get(&(self.pulse.clone(), self.handle.clone()))
                .map(|j| j.letter.body.clone())
                .unwrap_or_default();
            (guard.version, body)
        };
        self.synced_version = ver;
        if self.body_input.read(cx).value().as_ref() != body {
            self.body_input.update(cx, |st, cx| {
                st.set_value(body, window, cx);
            });
        }
    }
}

impl EventEmitter<PanelEvent> for CoverLetterPanel {}

impl Focusable for CoverLetterPanel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl BasePanel for CoverLetterPanel {
    fn panel_name(&self) -> &'static str {
        "CoverLetterPanel"
    }
}

impl Panel for CoverLetterPanel {
    fn title(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        format!("Letter: {}/{}", self.pulse, self.handle)
    }

    fn tab_name(&self, _: &App) -> Option<SharedString> {
        Some(format!("Letter: {}", self.handle).into())
    }

    fn inner_padding(&self, _: &App) -> bool {
        false
    }
}

impl Render for CoverLetterPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync_if_external_change(window, cx);
        let theme = cx.theme().clone();

        let (sender_name, show_re, re_preview) = {
            let guard = self.state.lock().unwrap();
            let sender = guard.workspace.master.contact.full_name.clone();
            if let Some(j) = guard
                .workspace
                .jobs
                .get(&(self.pulse.clone(), self.handle.clone()))
            {
                let eff = resolve_letter(
                    &guard.workspace.master,
                    guard.workspace.pulses.get(&self.pulse),
                    j,
                    Utc::now(),
                );
                (sender, eff.show_re_line.value, eff.re_line)
            } else {
                (sender, true, String::new())
            }
        };

        let header = div()
            .flex()
            .items_center()
            .justify_between()
            .px_4()
            .py_2()
            .bg(theme.tab_bar)
            .border_b_1()
            .border_color(theme.border)
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::BOLD)
                    .child(format!("Cover Letter — {}/{}", self.pulse, self.handle)),
            )
            .child(
                div()
                    .id("btn-export-letter-pdf")
                    .px_3()
                    .py_1()
                    .rounded_md()
                    .bg(theme.primary)
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(theme.primary_foreground)
                    .cursor_pointer()
                    .child("Export Cover Letter PDF")
                    .on_click(cx.listener(|this, _, window, cx| {
                        let exported = {
                            let guard = this.state.lock().unwrap();
                            guard
                                .workspace
                                .jobs
                                .get(&(this.pulse.clone(), this.handle.clone()))
                                .map(|j| {
                                    let eff = resolve_letter(
                                        &guard.workspace.master,
                                        guard.workspace.pulses.get(&this.pulse),
                                        j,
                                        Utc::now(),
                                    );
                                    match guard.engine.compile_letter(&eff, None) {
                                        Ok(pdf) => {
                                            let out = guard
                                                .store
                                                .job_dir(&this.pulse, &this.handle)
                                                .join("cover-letter.pdf");
                                            match resume_tailor_store::atomic::write_atomic(
                                                &out,
                                                &pdf.bytes,
                                            ) {
                                                Ok(()) => Ok((out, pdf.page_count)),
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
                                    "Exported {} ({} page(s))",
                                    out.display(),
                                    page_count
                                ));
                                crate::panels::dialogs::handle_pdf_exported(
                                    out, page_count, window, cx,
                                );
                            }
                            Some(Err(e)) => {
                                this.status_msg = Some(format!("Export failed: {e}"));
                            }
                            None => {}
                        }
                        cx.notify();
                    })),
            );

        let mut cards = div().flex().flex_col().gap_4().p_4().max_w(px(720.0));

        if let Some(msg) = &self.status_msg {
            cards = cards.child(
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

        // Card 1: Recipient (lives on job.posting.recipient)
        cards = cards.child(
            card_shell(&theme, "RECIPIENT", Some("stored on job posting"))
                .child(field_row(&theme, "Hiring division / recipient", Input::new(&self.recipient_title)))
                .child(field_row(&theme, "Address", Textarea::new(&self.recipient_address))),
        );

        // Card 2: Subject / Re: line (lives on job.posting)
        cards = cards.child(
            card_shell(&theme, "SUBJECT", Some(&re_preview))
                .child(
                    div()
                        .flex()
                        .gap_3()
                        .child(field_row(&theme, "Job title", Input::new(&self.role_input)).flex_1())
                        .child(
                            field_row(&theme, "Posting number", Input::new(&self.posting_id_input))
                                .w(px(180.0)),
                        ),
                )
                .child(
                    Switch::new("toggle-re-line")
                        .checked(show_re)
                        .small()
                        .label("Show “Re:” subject line")
                        .on_click(cx.listener(|this, checked: &bool, _, cx| {
                            let mut guard = this.state.lock().unwrap();
                            if let Some(j) = guard
                                .workspace
                                .jobs
                                .get_mut(&(this.pulse.clone(), this.handle.clone()))
                            {
                                j.letter.show_re_line = Some(*checked);
                                j.revision += 1;
                                let cloned = j.clone();
                                let _ = guard.store.save_job(&this.pulse, &cloned);
                                guard.version += 1;
                            }
                            cx.notify();
                        })),
                ),
        );

        // Card 3: Letter body (Markdown)
        cards = cards.child(
            card_shell(&theme, "LETTER BODY", Some("Markdown · letter.md"))
                .child(Textarea::new(&self.body_input)),
        );

        // Card 4: Signature & date
        cards = cards.child(
            card_shell(&theme, "SIGNATURE & DATE", None)
                .child(
                    div()
                        .flex()
                        .gap_3()
                        .child(field_row(&theme, "Sign-off", Input::new(&self.signoff_input)).flex_1())
                        .child(
                            field_row(
                                &theme,
                                "Custom date (leave blank for today)",
                                Input::new(&self.date_custom_input),
                            )
                            .flex_1(),
                        ),
                )
                .child(field_row(
                    &theme,
                    "Credential line (blank = derived from Master education)",
                    Input::new(&self.credential_input),
                ))
                .child(
                    div()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(format!(
                            "Signed as {} — edit contact info in the Resume form.",
                            if sender_name.is_empty() {
                                "your master name"
                            } else {
                                &sender_name
                            }
                        )),
                ),
        );

        div()
            .id("letter-panel-root")
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.background)
            .text_color(theme.foreground)
            .child(header)
            .child(
                div()
                    .id("letter-scroll")
                    .flex_1()
                    .min_h_0()
                    .child(cards)
                    .overflow_y_scrollbar(),
            )
    }
}

fn card_shell(theme: &Theme, title: &str, subtitle: Option<&str>) -> Div {
    let mut header = div().flex().items_baseline().justify_between().child(
        div()
            .text_xs()
            .font_weight(FontWeight::BOLD)
            .text_color(theme.muted_foreground)
            .child(title.to_string()),
    );
    if let Some(sub) = subtitle.filter(|s| !s.is_empty()) {
        header = header.child(
            div()
                .text_xs()
                .text_color(theme.muted_foreground)
                .child(sub.to_string()),
        );
    }
    div()
        .flex()
        .flex_col()
        .gap_3()
        .p_4()
        .rounded_xl()
        .bg(theme.group_box)
        .border_1()
        .border_color(theme.border)
        .child(header)
}

fn field_row(theme: &Theme, label: &str, control: impl IntoElement) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_1()
        .child(
            div()
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme.foreground)
                .child(label.to_string()),
        )
        .child(control)
}
