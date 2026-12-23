use crate::icons::{fluent_icon, FluentIcon};
use crate::panels::PreviewTarget;
use crate::state::SharedAppState;
use chrono::Utc;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::dock::{BasePanel, Panel, PanelEvent};
use gpui_kit::component::input::{Input, InputEvent, InputState, Textarea, TextareaState};
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::component::{ActiveTheme, Sizable, Theme};
use gpui_kit::*;
use resume_tailor_core::{resolve_additional, ValueSource, DEFAULT_ADDITIONAL_HEADING};

/// Formal plain Typst additional materials editor (for portfolios or extra JD requirements).
pub struct AdditionalMaterialsPanel {
    focus_handle: FocusHandle,
    state: SharedAppState,
    pulse: String,
    handle: String,
    status_msg: Option<String>,
    synced_version: u64,
    heading_input: Entity<InputState>,
    body_input: Entity<TextareaState>,
    on_open_preview: Option<Box<dyn Fn(PreviewTarget, &mut Window, &mut App) + 'static>>,
    _subs: Vec<Subscription>,
}

impl AdditionalMaterialsPanel {
    pub fn new(
        state: SharedAppState,
        pulse: String,
        handle: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let (ver, heading, body) = {
            let guard = state.lock().unwrap();
            let (h, b) = guard
                .workspace
                .jobs
                .get(&(pulse.clone(), handle.clone()))
                .map(|j| (j.additional.heading.clone(), j.additional.body.clone()))
                .unwrap_or_else(|| (DEFAULT_ADDITIONAL_HEADING.to_string(), String::new()));
            (guard.version, h, b)
        };

        let heading_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(heading)
                .placeholder(DEFAULT_ADDITIONAL_HEADING)
        });
        let body_input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(14, 34)
                .default_value(body)
                .placeholder("Write plain Typst markup here (e.g. = Portfolio, #table(...), links)...")
        });

        let mut subs = Vec::new();
        subs.push(cx.subscribe_in(
            &heading_input,
            window,
            |this, _, ev: &InputEvent, _, cx| {
                if matches!(ev, InputEvent::Change) {
                    this.commit(cx);
                }
            },
        ));
        subs.push(cx.subscribe_in(
            &body_input,
            window,
            |this, _, ev: &InputEvent, _, cx| {
                if matches!(ev, InputEvent::Change) {
                    this.commit(cx);
                }
            },
        ));

        Self {
            focus_handle: cx.focus_handle(),
            state,
            pulse,
            handle,
            status_msg: None,
            synced_version: ver,
            heading_input,
            body_input,
            on_open_preview: None,
            _subs: subs,
        }
    }

    pub fn with_on_open_preview(
        mut self,
        cb: impl Fn(PreviewTarget, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_open_preview = Some(Box::new(cb));
        self
    }

    fn commit(&mut self, cx: &mut Context<Self>) {
        let heading = self.heading_input.read(cx).value().to_string();
        let body = self.body_input.read(cx).value().to_string();

        let mut guard = self.state.lock().unwrap();
        let key = (self.pulse.clone(), self.handle.clone());
        let saved_job = if let Some(job) = guard.workspace.jobs.get_mut(&key) {
            job.additional.heading = heading;
            job.additional.body = body;
            job.revision += 1;
            Some(job.clone())
        } else {
            None
        };
        if let Some(job) = saved_job {
            let _ = guard.store.save_job(&self.pulse, &job);
            guard.version += 1;
            self.synced_version = guard.version;
        }
    }

    fn sync_if_external_change(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (ver, heading, body) = {
            let guard = self.state.lock().unwrap();
            if guard.version == self.synced_version {
                return;
            }
            let (h, b) = guard
                .workspace
                .jobs
                .get(&(self.pulse.clone(), self.handle.clone()))
                .map(|j| (j.additional.heading.clone(), j.additional.body.clone()))
                .unwrap_or_default();
            (guard.version, h, b)
        };
        self.synced_version = ver;
        if self.heading_input.read(cx).value().as_ref() != heading {
            self.heading_input.update(cx, |st, cx| {
                st.set_value(heading, window, cx);
            });
        }
        if self.body_input.read(cx).value().as_ref() != body {
            self.body_input.update(cx, |st, cx| {
                st.set_value(body, window, cx);
            });
        }
    }
}

impl EventEmitter<PanelEvent> for AdditionalMaterialsPanel {}

impl Focusable for AdditionalMaterialsPanel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl BasePanel for AdditionalMaterialsPanel {
    fn panel_name(&self) -> &'static str {
        "AdditionalMaterialsPanel"
    }
}

impl Panel for AdditionalMaterialsPanel {
    fn title(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        format!("Additional: {}/{}", self.pulse, self.handle)
    }

    fn tab_name(&self, _: &App) -> Option<SharedString> {
        Some(format!("Additional: {}", self.handle).into())
    }

    fn inner_padding(&self, _: &App) -> bool {
        false
    }
}

impl Render for AdditionalMaterialsPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync_if_external_change(window, cx);
        let theme = cx.theme().clone();

        let (accent_hex, accent_source) = {
            let guard = self.state.lock().unwrap();
            if let Some(j) = guard
                .workspace
                .jobs
                .get(&(self.pulse.clone(), self.handle.clone()))
            {
                let eff = resolve_additional(
                    &guard.workspace.master,
                    guard.workspace.pulses.get(&self.pulse),
                    j,
                    Utc::now(),
                );
                let src = match eff.style.accent.source {
                    ValueSource::Master => "master",
                    ValueSource::Pulse => "pulse",
                    ValueSource::Job => "job",
                };
                (eff.style.accent.value, src)
            } else {
                ("#1e3a5f".to_string(), "master")
            }
        };

        let accent_color = parse_hex_rgba(&accent_hex);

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
                    .child(format!(
                        "Additional Materials — {}/{}",
                        self.pulse, self.handle
                    )),
            )
            .child(
                Button::new("btn-open-additional-pdf")
                    .ghost()
                    .small()
                    .tooltip("Additional Materials PDF")
                    .child(fluent_icon(
                        FluentIcon::DocumentPdf,
                        theme.secondary_foreground,
                    ))
                    .on_click(cx.listener(|this, _, window, cx| {
                        if let Some(cb) = &this.on_open_preview {
                            cb(
                                PreviewTarget::Additional {
                                    pulse: this.pulse.clone(),
                                    handle: this.handle.clone(),
                                },
                                window,
                                cx,
                            );
                        }
                    })),
            );

        let mut cards = div().flex().flex_col().gap_4().p_4().max_w(px(760.0));

        if let Some(msg) = &self.status_msg {
            cards = cards.child(
                div()
                    .px_3()
                    .py_2()
                    .rounded_md()
                    .bg(theme.secondary)
                    .text_xs()
                    .child(msg.clone()),
            );
        }

        cards = cards
            .child(
                card_shell(
                    &theme,
                    "DOCUMENT HEADER",
                    Some("Saved in job.toml · Accent from resume, font from cover letter"),
                )
                .child(field_row(
                    &theme,
                    "Heading",
                    Input::new(&self.heading_input).small(),
                ))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child("Inherited accent:")
                        .child(
                            div()
                                .w(px(12.0))
                                .h(px(12.0))
                                .rounded(px(3.0))
                                .border_1()
                                .border_color(theme.border)
                                .bg(accent_color),
                        )
                        .child(format!("{accent_hex} (from {accent_source})")),
                ),
            )
            .child(
                card_shell(&theme, "CONTENT (TYPST)", Some("additional.typ")).child(
                    Textarea::new(&self.body_input)
                        .small()
                        .font_family("DejaVu Sans Mono"),
                ),
            );

        div()
            .id("additional-panel-root")
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.background)
            .text_color(theme.foreground)
            .child(header)
            .child(
                div()
                    .id("additional-scroll")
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

fn parse_hex_rgba(hex: &str) -> Hsla {
    let s = hex.trim().trim_start_matches('#');
    if s.len() == 6 {
        if let Ok(v) = u32::from_str_radix(s, 16) {
            return rgb(v).into();
        }
    }
    rgb(0x1e3a5f).into()
}
