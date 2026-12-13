use crate::state::SharedAppState;
use gpui_kit::component::dock::{BasePanel, Panel, PanelEvent};
use gpui_kit::component::input::{InputEvent, Textarea, TextareaState};
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::component::ActiveTheme;
use gpui_kit::*;

/// Job Description (`jd.md`) tab — drag next to Resume or Cover Letter for bi-panel reading!
pub struct JdPanel {
    focus_handle: FocusHandle,
    state: SharedAppState,
    pulse: String,
    handle: String,
    synced_version: u64,
    jd_input: Entity<TextareaState>,
    _sub: Subscription,
}

impl JdPanel {
    pub fn new(
        state: SharedAppState,
        pulse: String,
        handle: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let (ver, jd_text) = {
            let guard = state.lock().unwrap();
            let text = guard
                .workspace
                .jobs
                .get(&(pulse.clone(), handle.clone()))
                .map(|j| j.jd.clone())
                .unwrap_or_default();
            (guard.version, text)
        };

        let jd_input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(16, 40)
                .default_value(jd_text)
                .placeholder("Paste the job description here (saved to jd.md)...")
        });

        let sub = cx.subscribe_in(&jd_input, window, |this, st, ev: &InputEvent, _, cx| {
            if matches!(ev, InputEvent::Change) {
                let val = st.read(cx).value().to_string();
                let mut guard = this.state.lock().unwrap();
                if let Some(j) = guard
                    .workspace
                    .jobs
                    .get_mut(&(this.pulse.clone(), this.handle.clone()))
                {
                    j.jd = val;
                    j.revision += 1;
                    let cloned = j.clone();
                    let _ = guard.store.save_job(&this.pulse, &cloned);
                    guard.version += 1;
                    this.synced_version = guard.version;
                }
                cx.notify();
            }
        });

        Self {
            focus_handle: cx.focus_handle(),
            state,
            pulse,
            handle,
            synced_version: ver,
            jd_input,
            _sub: sub,
        }
    }

    fn sync_if_external_change(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (ver, text) = {
            let guard = self.state.lock().unwrap();
            if guard.version == self.synced_version {
                return;
            }
            let text = guard
                .workspace
                .jobs
                .get(&(self.pulse.clone(), self.handle.clone()))
                .map(|j| j.jd.clone())
                .unwrap_or_default();
            (guard.version, text)
        };
        self.synced_version = ver;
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
        let theme = cx.theme();

        div()
            .id("jd-panel-root")
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.background)
            .text_color(theme.foreground)
            .child(
                div()
                    .px_4()
                    .py_2()
                    .bg(theme.tab_bar)
                    .border_b_1()
                    .border_color(theme.border)
                    .text_sm()
                    .font_weight(FontWeight::BOLD)
                    .child(format!("Job Description (jd.md) — {}/{}", self.pulse, self.handle)),
            )
            .child(
                div()
                    .id("jd-scroll")
                    .flex_1()
                    .min_h_0()
                    .p_4()
                    .child(Textarea::new(&self.jd_input))
                    .overflow_y_scrollbar(),
            )
    }
}
