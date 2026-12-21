use crate::icons::{fluent_icon, FluentIcon};
use crate::state::SharedAppState;
use chrono::Utc;
use gpui_kit::component::dock::{BasePanel, Panel, PanelEvent};
use gpui_kit::component::input::{Input, InputEvent, InputState, Textarea, TextareaState};
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::component::ActiveTheme;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use resume_tailor_core::{generate_slug_id, Note};
use std::collections::HashSet;

/// Shared Workspace Notes tab (`notes/*.md`, shared across all jobs, never exported to PDF).
pub struct NotesPanel {
    focus_handle: FocusHandle,
    state: SharedAppState,
    selected_id: Option<String>,
    title_input: Entity<InputState>,
    body_input: Entity<TextareaState>,
    suppress_autosave: bool,
    _subs: Vec<Subscription>,
}

impl NotesPanel {
    pub fn new(state: SharedAppState, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let initial_id = {
            let guard = state.lock().unwrap();
            guard.workspace.notes.keys().next().cloned()
        };

        let title_input = cx.new(|cx| InputState::new(window, cx).placeholder("Note title"));
        let body_input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(18, 48)
                .placeholder("Write shared notes, project stories, metrics, or prep notes...")
        });

        let mut subs = Vec::new();
        let sub_t =
            cx.subscribe_in(&title_input, window, |this: &mut Self, _, ev: &InputEvent, _, cx| {
                if matches!(ev, InputEvent::Change) && !this.suppress_autosave {
                    this.autosave(cx);
                }
            });
        let sub_b =
            cx.subscribe_in(&body_input, window, |this: &mut Self, _, ev: &InputEvent, _, cx| {
                if matches!(ev, InputEvent::Change) && !this.suppress_autosave {
                    this.autosave(cx);
                }
            });
        subs.push(sub_t);
        subs.push(sub_b);

        let mut this = Self {
            focus_handle: cx.focus_handle(),
            state,
            selected_id: None,
            title_input,
            body_input,
            suppress_autosave: false,
            _subs: subs,
        };
        if let Some(id) = initial_id {
            this.select_note(id, window, cx);
        }
        this
    }

    pub fn open_note(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        self.select_note(id, window, cx);
    }

    fn select_note(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        let note = {
            let guard = self.state.lock().unwrap();
            guard.workspace.notes.get(&id).cloned()
        };
        let Some(note) = note else {
            return;
        };
        self.selected_id = Some(id);
        self.suppress_autosave = true;
        self.title_input
            .update(cx, |st, cx| st.set_value(note.title, window, cx));
        self.body_input
            .update(cx, |st, cx| st.set_value(note.body, window, cx));
        self.suppress_autosave = false;
        cx.notify();
    }

    fn autosave(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.selected_id.clone() else {
            return;
        };
        let title = self.title_input.read(cx).value().to_string();
        let body = self.body_input.read(cx).value().to_string();
        let note = Note {
            id: id.clone(),
            title: if title.trim().is_empty() {
                id.clone()
            } else {
                title
            },
            body,
            updated_at: Utc::now(),
        };
        let mut guard = self.state.lock().unwrap();
        let _ = guard.store.save_note(&note);
        guard.workspace.notes.insert(id, note);
        guard.version += 1;
        cx.notify();
    }

    fn create_note(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let new_id = {
            let mut guard = self.state.lock().unwrap();
            let existing: HashSet<String> = guard.workspace.notes.keys().cloned().collect();
            let id = generate_slug_id("note", &existing);
            let note = Note {
                id: id.clone(),
                title: "Untitled Note".into(),
                body: String::new(),
                updated_at: Utc::now(),
            };
            let _ = guard.store.save_note(&note);
            guard.workspace.notes.insert(id.clone(), note);
            guard.version += 1;
            id
        };
        self.select_note(new_id, window, cx);
    }
}

impl EventEmitter<PanelEvent> for NotesPanel {}

impl Focusable for NotesPanel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl BasePanel for NotesPanel {
    fn panel_name(&self) -> &'static str {
        "NotesPanel"
    }
}

impl Panel for NotesPanel {
    fn title(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        "Shared Notes"
    }

    fn tab_name(&self, _: &App) -> Option<SharedString> {
        Some("Notes".into())
    }
}

impl Render for NotesPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let notes: Vec<(String, String)> = {
            let guard = self.state.lock().unwrap();
            guard
                .workspace
                .notes
                .values()
                .map(|n| (n.id.clone(), n.title.clone()))
                .collect()
        };

        let mut list_items = div().flex().flex_col().gap_1().p_2();
        for (idx, (id, title)) in notes.iter().enumerate() {
            let active = self.selected_id.as_deref() == Some(id.as_str());
            let id_click = id.clone();
            list_items = list_items.child(
                div()
                    .id(ElementId::Name(format!("note-row-{idx}").into()))
                    .px_2()
                    .py_1p5()
                    .rounded_md()
                    .cursor_pointer()
                    .text_xs()
                    .text_color(theme.foreground)
                    .when(active, |d| {
                        d.bg(theme.list_active)
                            .border_1()
                            .border_color(theme.list_active_border)
                            .font_weight(FontWeight::SEMIBOLD)
                    })
                    .child(title.clone())
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.select_note(id_click.clone(), window, cx);
                    })),
            );
        }

        let left = div()
            .w(px(220.0))
            .h_full()
            .flex()
            .flex_col()
            .bg(theme.sidebar)
            .border_r_1()
            .border_color(theme.border)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px_3()
                    .py_2()
                    .border_b_1()
                    .border_color(theme.border)
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::BOLD)
                            .text_color(theme.muted_foreground)
                            .child("SHARED NOTES"),
                    )
                    .child(
                        div()
                            .id("note-new-btn")
                            .px_2()
                            .py_0p5()
                            .rounded_sm()
                            .bg(theme.primary)
                            .text_color(theme.primary_foreground)
                            .text_xs()
                            .flex()
                            .items_center()
                            .gap_1()
                            .cursor_pointer()
                            .child(fluent_icon(FluentIcon::Add, theme.primary_foreground))
                            .child("New")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.create_note(window, cx);
                            })),
                    ),
            )
            .child(
                div()
                    .id("notes-list-scroll")
                    .flex_1()
                    .min_h_0()
                    .child(list_items)
                    .overflow_y_scrollbar(),
            );

        let right = if let Some(sel_id) = self.selected_id.clone() {
            div()
                .flex_1()
                .h_full()
                .flex()
                .flex_col()
                .bg(theme.background)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_3()
                        .px_4()
                        .py_2()
                        .bg(theme.tab_bar)
                        .border_b_1()
                        .border_color(theme.border)
                        .child(div().flex_1().child(Input::new(&self.title_input)))
                        .child(
                            div()
                                .id("note-del-btn")
                                .px_2()
                                .py_1()
                                .rounded_sm()
                                .bg(theme.danger)
                                .text_color(theme.danger_foreground)
                                .text_xs()
                                .flex()
                                .items_center()
                                .gap_1()
                                .cursor_pointer()
                                .child(fluent_icon(
                                    FluentIcon::Delete,
                                    theme.danger_foreground,
                                ))
                                .child("Delete")
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    let next_id = {
                                        let mut guard = this.state.lock().unwrap();
                                        let _ = guard.store.delete_note(&sel_id);
                                        guard.workspace.notes.remove(&sel_id);
                                        guard.version += 1;
                                        guard.workspace.notes.keys().next().cloned()
                                    };
                                    this.selected_id = None;
                                    if let Some(nid) = next_id {
                                        this.select_note(nid, window, cx);
                                    } else {
                                        cx.notify();
                                    }
                                })),
                        ),
                )
                .child(
                    div()
                        .id("note-body-scroll")
                        .flex_1()
                        .min_h_0()
                        .p_4()
                        .child(Textarea::new(&self.body_input))
                        .overflow_y_scrollbar(),
                )
        } else {
            div()
                .flex_1()
                .h_full()
                .flex()
                .items_center()
                .justify_center()
                .text_xs()
                .text_color(theme.muted_foreground)
                .child("Select or create a shared note.")
        };

        div()
            .id("notes-panel-root")
            .size_full()
            .flex()
            .flex_row()
            .bg(theme.background)
            .text_color(theme.foreground)
            .child(left)
            .child(right)
    }
}
