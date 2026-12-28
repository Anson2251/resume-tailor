use crate::icons::{fluent_icon, FluentIcon};
use crate::panels::dialogs::{
    open_apply_to_master_dialog, open_confirm_delete_dialog, open_new_custom_section_dialog,
    open_rename_custom_section_dialog, open_use_master_dialog,
};
use crate::panels::PreviewTarget;
use crate::state::{tool_display_name, McpFocusTarget, SharedAppState};
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::dock::{BasePanel, Panel, PanelEvent};
use gpui_kit::component::input::{Input, InputEvent, InputState, Textarea, TextareaState};
use gpui_kit::component::scroll::Scrollbar;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{ActiveTheme, Sizable, Theme};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use resume_tailor_core::{
    generate_slug_id, resolve_resume, Action, BuiltinSection, ContactCustomField, CustomItem,
    Education, Experience, MovePosition, NewItem, Project, Scope, SectionId, SectionPatch,
    SkillGroup, TemplateProvenance, ValueSource, MAX_CONTACT_CUSTOM_FIELDS,
};
use resume_tailor_store::TemplateKind;
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

#[derive(Clone, Copy, PartialEq, Eq)]
enum RowSticky {
    None,
    Header(usize),
    Item(usize),
}

#[derive(Clone)]
enum FormRow {
    StatusBanner(String),
    Contact,
    Summary,
    SectionHeader {
        section_index: usize,
    },
    Item {
        section_index: usize,
        item_id: String,
        row_index: usize,
    },
    AddCustomSection,
}

#[derive(Clone)]
struct DragItem {
    section_id: SectionId,
    item_id: String,
    label: String,
}

struct DragGhost {
    label: String,
}

impl Render for DragGhost {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        div()
            .px_3()
            .py_1()
            .rounded_md()
            .bg(theme.popover)
            .border_1()
            .border_color(theme.drag_border)
            .text_xs()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(theme.popover_foreground)
            .shadow_md()
            .child(self.label.clone())
    }
}

/// Editor tab panel for `Scope::Master` or `Scope::Job { pulse, handle }`,
/// mirroring the polished Vue `ResumeForm.vue` + `RepeatableList.vue` UX.
pub struct DocumentEditorPanel {
    focus_handle: FocusHandle,
    state: SharedAppState,
    scope: Scope,
    title_label: String,
    status_msg: Option<String>,
    synced_version: u64,
    inputs: HashMap<String, Entity<InputState>>,
    textareas: HashMap<String, Entity<TextareaState>>,
    list_state: ListState,
    last_row_keys: Vec<String>,
    row_sticky_map: Rc<RefCell<Vec<RowSticky>>>,
    sticky_section: Rc<Cell<Option<usize>>>,
    pending_reveal_row_key: Option<String>,
    pending_scroll_exact: bool,
    pending_reveal_defer: bool,
    pending_focus_input_key: Option<String>,
    on_open_preview: Option<Box<dyn Fn(PreviewTarget, &mut Window, &mut App) + 'static>>,
    _subs: Vec<Subscription>,
}

impl DocumentEditorPanel {
    pub fn new(
        state: SharedAppState,
        scope: Scope,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let title_label = match &scope {
            Scope::Master => "Master Resume".to_string(),
            Scope::Pulse { pulse } => format!("Pulse: {pulse}"),
            Scope::Job { pulse, handle } => format!("{pulse} / {handle}"),
        };
        let row_sticky_map = Rc::new(RefCell::new(Vec::new()));
        let sticky_section = Rc::new(Cell::new(None));
        let list_state = ListState::new(0, ListAlignment::Top, px(360.0));
        list_state.set_scroll_handler(cx.listener(|this, ev: &ListScrollEvent, _, cx| {
            // Do NOT call `this.list_state.logical_scroll_top()` here — GPUI holds a mutable
            // borrow on `ListState`'s internal `RefCell` while invoking the scroll handler.
            let top_kind = this
                .row_sticky_map
                .borrow()
                .get(ev.visible_range.start)
                .copied();
            let needs_notify = match top_kind {
                Some(RowSticky::Item(s_idx)) => this.sticky_section.get() != Some(s_idx),
                Some(RowSticky::Header(_)) => true,
                Some(RowSticky::None) | None => this.sticky_section.get().is_some(),
            };
            if needs_notify {
                cx.notify();
            }
        }));
        let mut this = Self {
            focus_handle: cx.focus_handle(),
            state,
            scope,
            title_label,
            status_msg: None,
            synced_version: 0,
            inputs: HashMap::new(),
            textareas: HashMap::new(),
            list_state,
            last_row_keys: Vec::new(),
            row_sticky_map,
            sticky_section,
            pending_reveal_row_key: None,
            pending_scroll_exact: false,
            pending_reveal_defer: false,
            pending_focus_input_key: None,
            on_open_preview: None,
            _subs: Vec::new(),
        };
        this.ensure_inputs_synced(window, cx);
        this
    }

    pub fn with_on_open_preview(
        mut self,
        cb: impl Fn(PreviewTarget, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_open_preview = Some(Box::new(cb));
        self
    }

    fn compute_sticky_section(&self) -> Option<usize> {
        let top = self.list_state.logical_scroll_top();
        let map = self.row_sticky_map.borrow();
        match map.get(top.item_ix).copied()? {
            RowSticky::Item(s_idx) => Some(s_idx),
            RowSticky::Header(s_idx) if top.offset_in_item > px(2.0) => Some(s_idx),
            _ => None,
        }
    }

    /// Scroll the virtualized form directly to a specific item or section (used by Follow LLM).
    /// Always defers the scroll until `render()` finishes syncing & splicing `list_state` so it
    /// works reliably on newly opened tabs and immediately after adds/reorders.
    pub fn reveal_target(
        &mut self,
        item_id: Option<&str>,
        section_id: Option<&str>,
        cx: &mut Context<Self>,
    ) {
        let key = if let Some(id) = item_id {
            Some(format!("item:{id}"))
        } else if let Some(sec) = section_id {
            match sec {
                "summary" => Some("summary".to_string()),
                "contact" => Some("contact".to_string()),
                other => Some(format!("sec:{other}")),
            }
        } else {
            None
        };
        if let Some(k) = key {
            self.pending_reveal_row_key = Some(k);
            self.pending_scroll_exact = true;
            cx.notify();
        }
    }

    fn is_master(&self) -> bool {
        matches!(self.scope, Scope::Master)
    }

    /// Lazily construct `InputState` / `TextareaState` entities for every visible field,
    /// and re-sync values if an external mutation (e.g. `resume-tailor mcp` or Restore) changed `state.version`.
    fn ensure_inputs_synced(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (ver, eff) = {
            let guard = self.state.lock().unwrap();
            if guard.version == self.synced_version && !self.inputs.is_empty() {
                return;
            }
            let eff = match &self.scope {
                Scope::Master => resolve_resume(&guard.workspace.master, None, None),
                Scope::Pulse { pulse } => resolve_resume(
                    &guard.workspace.master,
                    guard.workspace.pulses.get(pulse),
                    None,
                ),
                Scope::Job { pulse, handle } => resolve_resume(
                    &guard.workspace.master,
                    guard.workspace.pulses.get(pulse),
                    guard
                        .workspace
                        .jobs
                        .get(&(pulse.clone(), handle.clone())),
                ),
            };
            (guard.version, eff)
        };
        self.synced_version = ver;

        // 1. Contact fields (shared on every profile)
        let contact_fields = [
            ("contact.full_name", eff.contact.full_name.clone(), "Bob Smith"),
            ("contact.email", eff.contact.email.clone(), "you@example.com"),
            ("contact.phone", eff.contact.phone.clone(), "+1 519-555-0100"),
            ("contact.location", eff.contact.location.clone(), "Waterloo, ON"),
            ("contact.website", eff.contact.website.clone(), "your-site.dev"),
            ("contact.linkedin", eff.contact.linkedin.clone(), "linkedin.com/in/username"),
        ];
        for (key, val, placeholder) in contact_fields {
            let k = key.to_string();
            self.bind_input(key, &val, placeholder, window, cx, move |st, new_val| {
                match k.as_str() {
                    "contact.full_name" => st.workspace.master.contact.full_name = new_val,
                    "contact.email" => st.workspace.master.contact.email = new_val,
                    "contact.phone" => st.workspace.master.contact.phone = new_val,
                    "contact.location" => st.workspace.master.contact.location = new_val,
                    "contact.website" => st.workspace.master.contact.website = new_val,
                    "contact.linkedin" => st.workspace.master.contact.linkedin = new_val,
                    _ => {}
                }
                st.workspace.master.revision += 1;
                let _ = st.store.save_master(&st.workspace.master);
                st.version += 1;
            });
        }

        // 1b. Optional custom contact fields (up to MAX_CONTACT_CUSTOM_FIELDS)
        let custom_count = eff
            .contact
            .custom_fields
            .len()
            .min(MAX_CONTACT_CUSTOM_FIELDS);
        for idx in 0..custom_count {
            let cf = &eff.contact.custom_fields[idx];
            let name_key = format!("contact.custom.{idx}.name");
            let val_key = format!("contact.custom.{idx}.value");
            self.bind_input(
                &name_key,
                &cf.name,
                "Label (e.g. GitHub)",
                window,
                cx,
                move |st, new_val| {
                    if let Some(entry) = st.workspace.master.contact.custom_fields.get_mut(idx) {
                        entry.name = new_val;
                        st.workspace.master.revision += 1;
                        let _ = st.store.save_master(&st.workspace.master);
                        st.version += 1;
                    }
                },
            );
            self.bind_input(
                &val_key,
                &cf.value,
                "Value (e.g. github.com/user)",
                window,
                cx,
                move |st, new_val| {
                    if let Some(entry) = st.workspace.master.contact.custom_fields.get_mut(idx) {
                        entry.value = new_val;
                        st.workspace.master.revision += 1;
                        let _ = st.store.save_master(&st.workspace.master);
                        st.version += 1;
                    }
                },
            );
        }

        // 2. Tailoring: title & summary
        let scope_title = self.scope.clone();
        self.bind_input(
            "tailoring.title",
            &eff.title.value,
            "Software Engineering Intern",
            window,
            cx,
            move |st, new_val| {
                match &scope_title {
                    Scope::Master => {
                        st.workspace.master.default_title = new_val;
                        st.workspace.master.revision += 1;
                        let _ = st.store.save_master(&st.workspace.master);
                    }
                    Scope::Job { pulse, handle } => {
                        let master_def = st.workspace.master.default_title.clone();
                        if let Some(j) = st
                            .workspace
                            .jobs
                            .get_mut(&(pulse.clone(), handle.clone()))
                        {
                            j.tailoring.title = if new_val == master_def {
                                None
                            } else {
                                Some(new_val)
                            };
                            j.revision += 1;
                            let _ = st.store.save_job(pulse, j);
                        }
                    }
                    Scope::Pulse { .. } => {}
                }
                st.version += 1;
            },
        );

        let scope_sum = self.scope.clone();
        self.bind_textarea(
            "tailoring.summary",
            &eff.summary.value,
            "**Systems engineer** building fast Rust tools...\n\n- Shipped PDF pipeline",
            3,
            8,
            window,
            cx,
            move |st, new_val| {
                match &scope_sum {
                    Scope::Master => {
                        st.workspace.master.default_summary = new_val;
                        st.workspace.master.revision += 1;
                        let _ = st.store.save_master(&st.workspace.master);
                    }
                    Scope::Job { pulse, handle } => {
                        let master_def = st.workspace.master.default_summary.clone();
                        if let Some(j) = st
                            .workspace
                            .jobs
                            .get_mut(&(pulse.clone(), handle.clone()))
                        {
                            j.tailoring.summary = if new_val == master_def {
                                None
                            } else {
                                Some(new_val)
                            };
                            j.revision += 1;
                            let _ = st.store.save_job(pulse, j);
                        }
                    }
                    Scope::Pulse { .. } => {}
                }
                st.version += 1;
            },
        );

        // 3. Repeatable section item fields
        for sec in &eff.sections {
            for item in &sec.items {
                for (field, ann) in &item.fields {
                    if field == "current" || field == "pursuing" {
                        continue;
                    }
                    let key = format!("item.{}.{}", item.id, field);
                    let item_id = item.id.clone();
                    let field_name = field.clone();
                    let scope = self.scope.clone();

                    if is_multiline_field(field) {
                        let placeholder = match field.as_str() {
                            "bullets" => "- Built *high-throughput* service in Rust\n- Reduced p99 latency by *42%*",
                            "details" => "- Dean's Honours List · Relevant coursework...",
                            "items" => "Rust, TypeScript, C++, Python, SQL",
                            _ => "Details (Markdown)...",
                        };
                        self.bind_textarea(
                            &key,
                            &ann.value,
                            placeholder,
                            3,
                            10,
                            window,
                            cx,
                            move |st, new_val| {
                                let _ = st.apply_action(Action::SetItemField {
                                    scope: scope.clone(),
                                    item_id: item_id.clone(),
                                    field: field_name.clone(),
                                    value: new_val,
                                });
                            },
                        );
                    } else {
                        self.bind_input(
                            &key,
                            &ann.value,
                            field_label(field),
                            window,
                            cx,
                            move |st, new_val| {
                                let _ = st.apply_action(Action::SetItemField {
                                    scope: scope.clone(),
                                    item_id: item_id.clone(),
                                    field: field_name.clone(),
                                    value: new_val,
                                });
                            },
                        );
                    }
                }
            }
        }
    }

    fn bind_input<F>(
        &mut self,
        key: &str,
        value: &str,
        placeholder: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
        on_change: F,
    ) where
        F: Fn(&mut crate::state::AppState, String) + 'static,
    {
        if let Some(existing) = self.inputs.get(key) {
            if existing.read(cx).value().as_ref() != value {
                let val_str = value.to_string();
                existing.update(cx, |st, cx| {
                    st.set_value(val_str, window, cx);
                });
            }
            return;
        }
        let val_owned = value.to_string();
        let ph_owned = placeholder.to_string();
        let entity = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(val_owned)
                .placeholder(ph_owned)
        });
        let sub = cx.subscribe_in(&entity, window, move |this, state, event: &InputEvent, _, cx| {
            if matches!(event, InputEvent::Change) {
                let new_val = state.read(cx).value().to_string();
                let mut guard = this.state.lock().unwrap();
                on_change(&mut guard, new_val);
                this.synced_version = guard.version;
                cx.notify();
            }
        });
        self._subs.push(sub);
        self.inputs.insert(key.to_string(), entity);
    }

    #[allow(clippy::too_many_arguments)]
    fn bind_textarea<F>(
        &mut self,
        key: &str,
        value: &str,
        placeholder: &str,
        min_rows: usize,
        max_rows: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
        on_change: F,
    ) where
        F: Fn(&mut crate::state::AppState, String) + 'static,
    {
        if let Some(existing) = self.textareas.get(key) {
            if existing.read(cx).value().as_ref() != value {
                let val_str = value.to_string();
                existing.update(cx, |st, cx| {
                    st.set_value(val_str, window, cx);
                });
            }
            return;
        }
        let val_owned = value.to_string();
        let ph_owned = placeholder.to_string();
        let entity = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(min_rows, max_rows)
                .default_value(val_owned)
                .placeholder(ph_owned)
        });
        let sub = cx.subscribe_in(&entity, window, move |this, state, event: &InputEvent, _, cx| {
            if matches!(event, InputEvent::Change) {
                let new_val = state.read(cx).value().to_string();
                let mut guard = this.state.lock().unwrap();
                on_change(&mut guard, new_val);
                this.synced_version = guard.version;
                cx.notify();
            }
        });
        self._subs.push(sub);
        self.textareas.insert(key.to_string(), entity);
    }

    fn render_labeled_input(&self, theme: &Theme, label: &str, key: &str, overridden: bool) -> Div {
        let mut col = div().flex().flex_col().gap_1().flex_1().min_w_0().child(
            div()
                .flex()
                .items_center()
                .gap_1()
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme.foreground)
                        .child(label.to_string()),
                )
                .when(overridden, |d| {
                    d.child(
                        div()
                            .px_1()
                            .rounded_sm()
                            .bg(theme.warning.opacity(0.18))
                            .text_xs()
                            .text_color(theme.warning)
                            .child("edited"),
                    )
                }),
        );
        if let Some(state) = self.inputs.get(key) {
            col = col.child(Input::new(state));
        }
        col
    }

    fn render_labeled_textarea(&self, theme: &Theme, label: &str, key: &str, overridden: bool) -> Div {
        let mut col = div().flex().flex_col().gap_1().w_full().child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(theme.foreground)
                                .child(label.to_string()),
                        )
                        .when(overridden, |d| {
                            d.child(
                                div()
                                    .px_1()
                                    .rounded_sm()
                                    .bg(theme.warning.opacity(0.18))
                                    .text_xs()
                                    .text_color(theme.warning)
                                    .child("edited"),
                            )
                        }),
                ),
        );
        if let Some(state) = self.textareas.get(key) {
            col = col.child(Textarea::new(state));
        }
        col
    }
}

impl EventEmitter<PanelEvent> for DocumentEditorPanel {}

impl Focusable for DocumentEditorPanel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl BasePanel for DocumentEditorPanel {
    fn panel_name(&self) -> &'static str {
        "DocumentEditorPanel"
    }
}

impl Panel for DocumentEditorPanel {
    fn title(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.title_label.clone()
    }

    fn tab_name(&self, _: &App) -> Option<SharedString> {
        Some(self.title_label.clone().into())
    }

    fn inner_padding(&self, _: &App) -> bool {
        false
    }
}

impl Render for DocumentEditorPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.ensure_inputs_synced(window, cx);
        let theme = cx.theme().clone();

        let (eff, is_job, job_status) = {
            let guard = self.state.lock().unwrap();
            match &self.scope {
                Scope::Master => (
                    resolve_resume(&guard.workspace.master, None, None),
                    false,
                    None,
                ),
                Scope::Pulse { pulse } => (
                    resolve_resume(
                        &guard.workspace.master,
                        guard.workspace.pulses.get(pulse),
                        None,
                    ),
                    false,
                    None,
                ),
                Scope::Job { pulse, handle } => {
                    let job = guard
                        .workspace
                        .jobs
                        .get(&(pulse.clone(), handle.clone()));
                    let status = job.map(|j| j.status);
                    (
                        resolve_resume(
                            &guard.workspace.master,
                            guard.workspace.pulses.get(pulse),
                            job,
                        ),
                        true,
                        status,
                    )
                }
            }
        };

        let scope_for_fin = self.scope.clone();
        let scope_for_exp = self.scope.clone();
        let scope_status = self.scope.clone();

        // Top action bar
        let (header_title, header_meta) = match &self.scope {
            Scope::Master => (
                self.title_label.clone(),
                format!(
                    "Template: {} ({:?}) · Paper: {:?}",
                    eff.style.template.value, eff.style.template.source, eff.style.paper.value
                ),
            ),
            Scope::Pulse { .. } => (
                self.title_label.clone(),
                format!(
                    "Template: {} ({:?}) · Paper: {:?}",
                    eff.style.template.value, eff.style.template.source, eff.style.paper.value
                ),
            ),
            Scope::Job { pulse, handle } => {
                let job_display = {
                    let guard = self.state.lock().unwrap();
                    guard
                        .workspace
                        .jobs
                        .get(&(pulse.clone(), handle.clone()))
                        .map(|j| {
                            if !j.name.is_empty() {
                                j.name.clone()
                            } else {
                                handle.clone()
                            }
                        })
                        .unwrap_or_else(|| handle.clone())
                };
                (
                    job_display,
                    format!(
                        "{pulse} / {handle} · Template: {} ({:?}) · Paper: {:?}",
                        eff.style.template.value, eff.style.template.source, eff.style.paper.value
                    ),
                )
            }
        };

        let mut header_bar = div()
            .w_full()
            .flex()
            .items_center()
            .justify_between()
            .gap_2()
            .min_w_0()
            .overflow_hidden()
            .px_4()
            .py_2()
            .bg(theme.tab_bar)
            .border_b_1()
            .border_color(theme.border)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .text_sm()
                            .font_weight(FontWeight::BOLD)
                            .child(header_title),
                    )
                    .child(
                        div()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(header_meta),
                    ),
            );

        if is_job {
            header_bar = header_bar.child(
                div()
                    .flex()
                    .items_center()
                    .flex_shrink_0()
                    .gap_2()
                    .when_some(job_status, |d, st| {
                        let next_st = st.next();
                        d.child(
                            div()
                                .id("job-status-cycle")
                                .px_2()
                                .py_1()
                                .rounded_md()
                                .bg(theme.primary.opacity(0.15))
                                .text_color(theme.primary)
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .cursor_pointer()
                                .child(st.label())
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if let Scope::Job { pulse, handle } = &scope_status {
                                        let mut guard = this.state.lock().unwrap();
                                        let _ = guard.apply_action(Action::SetStatus {
                                            pulse: pulse.clone(),
                                            handle: handle.clone(),
                                            status: next_st,
                                        });
                                        cx.notify();
                                    }
                                })),
                        )
                    })
                    .child(
                        Button::new("btn-finalise")
                            .primary()
                            .small()
                            .tooltip("Finalise Snapshot")
                            .child(fluent_icon(
                                FluentIcon::CheckmarkCircle,
                                theme.primary_foreground,
                            ))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Scope::Job { pulse, handle } = &scope_for_fin {
                                    let mut guard = this.state.lock().unwrap();
                                    let now = chrono::Utc::now();
                                    let job_ref = guard
                                        .workspace
                                        .jobs
                                        .get(&(pulse.clone(), handle.clone()))
                                        .cloned();
                                    if let Some(j) = job_ref {
                                        let eff_r = resolve_resume(
                                            &guard.workspace.master,
                                            guard.workspace.pulses.get(pulse),
                                            Some(&j),
                                        );
                                        let (_, r_prov, _) = guard.engine.resolve_template(
                                            TemplateKind::Resume,
                                            &eff_r.style.template.value,
                                        );
                                        let l_prov = TemplateProvenance::Builtin {
                                            name: "classic".into(),
                                            api_version: 1,
                                        };
                                        match guard.apply_action(Action::FinaliseJob {
                                            pulse: pulse.clone(),
                                            handle: handle.clone(),
                                            label: Some(format!(
                                                "Snapshot {}",
                                                now.format("%Y-%m-%d %H:%M")
                                            )),
                                            resume_template: r_prov,
                                            letter_template: l_prov,
                                            now,
                                        }) {
                                            Ok(_) => {
                                                this.status_msg = Some("Snapshot saved to History!".into());
                                            }
                                            Err(e) => {
                                                this.status_msg = Some(format!("Error: {e}"));
                                            }
                                        }
                                    }
                                    cx.notify();
                                }
                            })),
                    )
                    .child(
                        Button::new("btn-open-resume-pdf")
                            .ghost()
                            .small()
                            .tooltip("Resume PDF")
                            .child(fluent_icon(
                                FluentIcon::DocumentPdf,
                                theme.secondary_foreground,
                            ))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                if let Some(cb) = &this.on_open_preview {
                                    cb(PreviewTarget::Resume(scope_for_exp.clone()), window, cx);
                                }
                            })),
                    )
                    .child(
                        Button::new("btn-export-job-archive")
                            .ghost()
                            .small()
                            .tooltip("Export Job Archive (.rtjob.json)")
                            .child(fluent_icon(
                                FluentIcon::ArrowUpload,
                                theme.secondary_foreground,
                            ))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let Scope::Job { pulse, handle } = this.scope.clone() else {
                                    return;
                                };
                                let default_dir = {
                                    let guard = this.state.lock().unwrap();
                                    guard.store.root().to_path_buf()
                                };
                                let suggested = format!("{handle}.rtjob.json");
                                let rx = cx.prompt_for_new_path(&default_dir, Some(&suggested));
                                let state = this.state.clone();
                                cx.spawn(async move |view, cx| {
                                    let Ok(Ok(Some(dest_path))) = rx.await else {
                                        return;
                                    };
                                    let export_res = {
                                        let guard = state.lock().unwrap();
                                        resume_tailor_store::export_job_archive(
                                            &guard.workspace,
                                            &guard.store,
                                            Some(&guard.template_store),
                                            &pulse,
                                            &handle,
                                        )
                                    };
                                    let write_res = match export_res {
                                        Ok(archive) => {
                                            let path_clone = dest_path.clone();
                                            cx.background_executor()
                                                .spawn(async move {
                                                    resume_tailor_store::write_job_archive(
                                                        &archive,
                                                        &path_clone,
                                                    )
                                                })
                                                .await
                                        }
                                        Err(e) => Err(e),
                                    };
                                    let _ = view.update(cx, |this, cx| {
                                        match write_res {
                                            Ok(()) => {
                                                this.status_msg = Some(format!(
                                                    "Exported job archive to {}",
                                                    dest_path.display()
                                                ));
                                            }
                                            Err(e) => {
                                                this.status_msg = Some(format!(
                                                    "Export job archive failed: {e}"
                                                ));
                                            }
                                        }
                                        cx.notify();
                                    });
                                })
                                .detach();
                            })),
                    ),
            );
        }

        // Flatten the form into virtualized rows so GPUI only lays out & paints visible cards.
        let eff_rc = Rc::new(eff);
        let mut rows: Vec<FormRow> = Vec::new();
        if let Some(msg) = &self.status_msg {
            rows.push(FormRow::StatusBanner(msg.clone()));
        }
        rows.push(FormRow::Contact);
        for (s_idx, sec) in eff_rc.sections.iter().enumerate() {
            if sec.id == SectionId::builtin(BuiltinSection::Summary) {
                rows.push(FormRow::Summary);
                continue;
            }
            rows.push(FormRow::SectionHeader {
                section_index: s_idx,
            });
            // Shown items first, hidden items below (matching RepeatableList.vue)
            for (i_idx, item) in sec
                .items
                .iter()
                .filter(|i| i.visible)
                .chain(sec.items.iter().filter(|i| !i.visible))
                .enumerate()
            {
                rows.push(FormRow::Item {
                    section_index: s_idx,
                    item_id: item.id.clone(),
                    row_index: i_idx,
                });
            }
        }
        rows.push(FormRow::AddCustomSection);

        {
            let mut map = self.row_sticky_map.borrow_mut();
            map.clear();
            map.extend(rows.iter().map(|r| match r {
                FormRow::SectionHeader { section_index } => RowSticky::Header(*section_index),
                FormRow::Item { section_index, .. } => RowSticky::Item(*section_index),
                _ => RowSticky::None,
            }));
        }

        let new_keys: Vec<String> = rows
            .iter()
            .map(|r| match r {
                FormRow::StatusBanner(_) => "status-banner".to_string(),
                FormRow::Contact => "contact".to_string(),
                FormRow::Summary => "summary".to_string(),
                FormRow::SectionHeader { section_index } => eff_rc
                    .sections
                    .get(*section_index)
                    .map(|s| format!("sec:{}", s.id.0))
                    .unwrap_or_else(|| format!("sec:{section_index}")),
                FormRow::Item { item_id, .. } => format!("item:{item_id}"),
                FormRow::AddCustomSection => "add-custom-section".to_string(),
            })
            .collect();

        let mut did_splice = false;
        if new_keys != self.last_row_keys {
            let old_len = self.last_row_keys.len();
            let new_len = new_keys.len();
            let mut prefix = 0;
            while prefix < old_len && prefix < new_len && self.last_row_keys[prefix] == new_keys[prefix] {
                prefix += 1;
            }
            let mut suffix = 0;
            while suffix < (old_len - prefix)
                && suffix < (new_len - prefix)
                && self.last_row_keys[old_len - 1 - suffix] == new_keys[new_len - 1 - suffix]
            {
                suffix += 1;
            }
            let old_end = old_len - suffix;
            let inserted = new_len - prefix - suffix;
            self.list_state.splice(prefix..old_end, inserted);
            self.last_row_keys = new_keys;
            did_splice = true;
        }

        if self.pending_reveal_defer || (did_splice && self.pending_reveal_row_key.is_some()) {
            self.pending_reveal_defer = false;
            let weak = cx.entity().downgrade();
            window.on_next_frame(move |_, cx| {
                let _ = weak.update(cx, |_, cx| cx.notify());
            });
        } else {
            if let Some(target_key) = self.pending_reveal_row_key.take() {
                let exact = std::mem::take(&mut self.pending_scroll_exact);
                let is_item = target_key.starts_with("item:");
                if let Some(ix) = self
                    .last_row_keys
                    .iter()
                    .position(|k| k == &target_key)
                {
                    if exact {
                        self.list_state.scroll_to(ListOffset {
                            item_ix: ix,
                            offset_in_item: px(0.0),
                        });
                        if is_item {
                            // Leave room above the entry so the sticky section header doesn't overlap it.
                            self.list_state.scroll_by(px(-72.0));
                        }
                    } else {
                        self.list_state.scroll_to_reveal_item(ix);
                        if is_item {
                            let top = self.list_state.logical_scroll_top();
                            if top.item_ix == ix && top.offset_in_item <= px(2.0) {
                                self.list_state.scroll_by(px(-72.0));
                            }
                        }
                    }
                }
            }
            if let Some(focus_key) = self.pending_focus_input_key.take() {
                if let Some(inp) = self.inputs.get(&focus_key) {
                    inp.update(cx, |s, cx| s.focus(window, cx));
                }
            }
        }

        // Derive live LLM edit highlight from AppState so it highlights the edited card
        // whenever the LLM is actively tailoring this scope (even when Follow mode is off).
        let active_llm_highlight: Option<(String, String)> = {
            let guard = self.state.lock().unwrap();
            guard
                .mcp_status
                .as_ref()
                .filter(|s| s.is_active())
                .and_then(|s| match (&self.scope, s.target.as_ref()?) {
                    (
                        Scope::Master,
                        McpFocusTarget::Master {
                            item_id,
                            section_id,
                            field,
                        },
                    ) => {
                        let key = item_id
                            .as_ref()
                            .map(|id| format!("item:{id}"))
                            .or_else(|| {
                                section_id.as_deref().map(|sec| match sec {
                                    "summary" => "summary".to_string(),
                                    "contact" => "contact".to_string(),
                                    other => format!("sec:{other}"),
                                })
                            })?;
                        let badge = match field {
                            Some(f) => format!("LLM · {f}"),
                            None => format!("LLM · {}", tool_display_name(&s.last_tool)),
                        };
                        Some((key, badge))
                    }
                    (
                        Scope::Job {
                            pulse: p1,
                            handle: h1,
                        },
                        McpFocusTarget::JobResume {
                            pulse: p2,
                            handle: h2,
                            item_id,
                            section_id,
                            field,
                        },
                    ) if p1 == p2 && h1 == h2 => {
                        let key = item_id
                            .as_ref()
                            .map(|id| format!("item:{id}"))
                            .or_else(|| {
                                section_id.as_deref().map(|sec| match sec {
                                    "summary" => "summary".to_string(),
                                    "contact" => "contact".to_string(),
                                    other => format!("sec:{other}"),
                                })
                            })?;
                        let badge = match field {
                            Some(f) => format!("LLM · {f}"),
                            None => format!("LLM · {}", tool_display_name(&s.last_tool)),
                        };
                        Some((key, badge))
                    }
                    _ => None,
                })
        };
        let row_keys_rc = Rc::new(self.last_row_keys.clone());
        let accent_ring = theme.primary;
        let accent_fg = theme.primary_foreground;

        let rows_rc = Rc::new(rows);
        let eff_for_list = eff_rc.clone();
        let weak_self = cx.entity().downgrade();
        let virtual_form = list(self.list_state.clone(), move |ix, _window, cx| {
            let Some(view) = weak_self.upgrade() else {
                return div().into_any_element();
            };
            let Some(row) = rows_rc.get(ix) else {
                return div().into_any_element();
            };
            let is_first = ix == 0;
            let highlight_badge = active_llm_highlight
                .as_ref()
                .filter(|(hk, _)| row_keys_rc.get(ix).map(String::as_str) == Some(hk.as_str()))
                .map(|(_, badge)| badge.clone());
            let row_el = view.update(cx, |this, cx| this.render_form_row(row, &eff_for_list, cx));
            div()
                .w_full()
                .px_4()
                .when(is_first, |d| d.pt_4())
                .pb_3()
                .child(
                    div()
                        .w_full()
                        .min_w_0()
                        .max_w(px(760.0))
                        .when_some(highlight_badge, |d, badge| {
                            d.relative()
                                .rounded(px(8.0))
                                .border_2()
                                .border_color(accent_ring)
                                .bg(accent_ring.opacity(0.05))
                                .child(
                                    div()
                                        .px_2()
                                        .py_0p5()
                                        .bg(accent_ring)
                                        .text_xs()
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(accent_fg)
                                        .child(badge),
                                )
                        })
                        .child(row_el),
                )
                .into_any_element()
        })
        .flex_1()
        .w_full();

        let active_sticky = self
            .compute_sticky_section()
            .filter(|&idx| idx < eff_rc.sections.len());
        self.sticky_section.set(active_sticky);
        let sticky_overlay = active_sticky.map(|s_idx| {
            div()
                .absolute()
                .top_0()
                .left_0()
                .right_0()
                .bg(theme.background)
                .border_b_1()
                .border_color(theme.border)
                .shadow_xs()
                .px_4()
                .py_2()
                .child(
                    div()
                        .w_full()
                        .min_w_0()
                        .max_w(px(760.0))
                        .child(self.render_section_header(s_idx, &eff_rc, "sticky-sec", cx)),
                )
        });

        div()
            .id("editor-panel-root")
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.background)
            .text_color(theme.foreground)
            .child(header_bar)
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .child(virtual_form.size_full())
                    .when_some(sticky_overlay, |d, overlay| d.child(overlay))
                    .child(Scrollbar::vertical(&self.list_state)),
            )
    }
}

impl DocumentEditorPanel {
    fn render_section_header(
        &self,
        s_idx: usize,
        eff: &resume_tailor_core::EffectiveResume,
        id_prefix: &str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme().clone();
        let Some(sec) = eff.sections.get(s_idx) else {
            return div().into_any_element();
        };
        let shown_count = sec.items.iter().filter(|i| i.visible).count();
        let total_count = sec.items.len();
        let prev_sec = s_idx.checked_sub(1).map(|i| eff.sections[i].id.clone());
        let next_sec = eff.sections.get(s_idx + 1).map(|s| s.id.clone());
        let sec_id_up = sec.id.clone();
        let sec_id_dn = sec.id.clone();
        let sec_id_vis = sec.id.clone();
        let sec_id_del = sec.id.clone();
        let sec_id_add = sec.id.clone();
        let sec_id_rename = sec.id.clone();
        let sec_title_rename = sec.title.value.clone();
        let scope_up = self.scope.clone();
        let scope_dn = self.scope.clone();
        let scope_sec_vis = self.scope.clone();
        let scope_sec_rename = self.scope.clone();
        let sec_visible = sec.visible.value;
        let is_custom_sec = sec.id.as_builtin().is_none();

        div()
            .id(ElementId::Name(format!("{id_prefix}-card-{s_idx}").into()))
            .px_4()
            .py_2p5()
            .rounded_xl()
            .bg(theme.group_box)
            .border_1()
            .border_color(theme.border)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .min_w_0()
                    .w_full()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .child(
                                div()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .text_xs()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(theme.muted_foreground)
                                    .child(sec.title.value.to_uppercase()),
                            )
                            .when(is_custom_sec, |d| {
                                d.child(
                                    div().flex_shrink_0().child(
                                        Button::new(ElementId::Name(
                                            format!("{id_prefix}-rename-{s_idx}").into(),
                                        ))
                                        .ghost()
                                        .xsmall()
                                        .tooltip("Rename section")
                                        .child(fluent_icon(
                                            FluentIcon::Edit,
                                            theme.muted_foreground,
                                        ))
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            let weak_self = cx.entity().downgrade();
                                            open_rename_custom_section_dialog(
                                                this.state.clone(),
                                                scope_sec_rename.clone(),
                                                sec_id_rename.clone(),
                                                sec_title_rename.clone(),
                                                window,
                                                cx,
                                                move |_, cx| {
                                                    let _ = weak_self.update(cx, |_, cx| {
                                                        cx.notify();
                                                    });
                                                },
                                            );
                                        })),
                                    ),
                                )
                            })
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .text_xs()
                                    .text_color(theme.muted_foreground)
                                    .child(format!("{shown_count}/{total_count}")),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .flex_shrink_0()
                            .gap_1p5()
                            .child(
                                Switch::new(ElementId::Name(
                                    format!("{id_prefix}-vis-{s_idx}").into(),
                                ))
                                .small()
                                .checked(sec_visible)
                                .on_click(cx.listener(move |this, checked: &bool, _, cx| {
                                    let mut guard = this.state.lock().unwrap();
                                    let _ = guard.apply_action(Action::SetSectionSettings {
                                        scope: scope_sec_vis.clone(),
                                        section_id: sec_id_vis.clone(),
                                        patch: SectionPatch {
                                            visible: Some(*checked),
                                            ..Default::default()
                                        },
                                    });
                                    cx.notify();
                                })),
                            )
                            .child({
                                let can_up = prev_sec.is_some();
                                div()
                                    .id(ElementId::Name(format!("{id_prefix}-up-{s_idx}").into()))
                                    .px_2()
                                    .py_0p5()
                                    .rounded_sm()
                                    .bg(theme.secondary)
                                    .text_xs()
                                    .when(can_up, |d| d.cursor_pointer())
                                    .when(!can_up, |d| d.opacity(0.35).cursor_default())
                                    .child(fluent_icon(
                                        FluentIcon::ArrowUp,
                                        if can_up {
                                            theme.secondary_foreground
                                        } else {
                                            theme.muted_foreground
                                        },
                                    ))
                                    .when_some(prev_sec, |d, prev_id| {
                                        d.on_click(cx.listener(move |this, _, _, cx| {
                                            let mut guard = this.state.lock().unwrap();
                                            let _ = guard.apply_action(Action::MoveSection {
                                                scope: scope_up.clone(),
                                                section_id: sec_id_up.clone(),
                                                position: MovePosition::Before(prev_id.clone()),
                                            });
                                            cx.notify();
                                        }))
                                    })
                            })
                            .child({
                                let can_dn = next_sec.is_some();
                                div()
                                    .id(ElementId::Name(format!("{id_prefix}-dn-{s_idx}").into()))
                                    .px_2()
                                    .py_0p5()
                                    .rounded_sm()
                                    .bg(theme.secondary)
                                    .text_xs()
                                    .when(can_dn, |d| d.cursor_pointer())
                                    .when(!can_dn, |d| d.opacity(0.35).cursor_default())
                                    .child(fluent_icon(
                                        FluentIcon::ArrowDown,
                                        if can_dn {
                                            theme.secondary_foreground
                                        } else {
                                            theme.muted_foreground
                                        },
                                    ))
                                    .when_some(next_sec, |d, next_id| {
                                        d.on_click(cx.listener(move |this, _, _, cx| {
                                            let mut guard = this.state.lock().unwrap();
                                            let _ = guard.apply_action(Action::MoveSection {
                                                scope: scope_dn.clone(),
                                                section_id: sec_id_dn.clone(),
                                                position: MovePosition::After(next_id.clone()),
                                            });
                                            cx.notify();
                                        }))
                                    })
                            })
                            .child(
                                Button::new(ElementId::Name(
                                    format!("{id_prefix}-add-{s_idx}").into(),
                                ))
                                .primary()
                                .xsmall()
                                .tooltip("Add entry")
                                .child(fluent_icon(FluentIcon::Add, theme.primary_foreground))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let mut guard = this.state.lock().unwrap();
                                    let mut existing = HashSet::new();
                                    for x in &guard.workspace.master.experience {
                                        existing.insert(x.id.clone());
                                    }
                                    for x in &guard.workspace.master.projects {
                                        existing.insert(x.id.clone());
                                    }
                                    for x in &guard.workspace.master.education {
                                        existing.insert(x.id.clone());
                                    }
                                    for x in &guard.workspace.master.skills {
                                        existing.insert(x.id.clone());
                                    }
                                    for cs in &guard.workspace.master.custom_sections {
                                        for x in &cs.items {
                                            existing.insert(x.id.clone());
                                        }
                                    }
                                    let new_item = match sec_id_add.as_builtin() {
                                        Some(BuiltinSection::Experience) => {
                                            NewItem::Experience(Experience {
                                                id: generate_slug_id("exp", &existing),
                                                role: "New Role".into(),
                                                company: "Company".into(),
                                                location: String::new(),
                                                start_date: String::new(),
                                                end_date: String::new(),
                                                current: false,
                                                bullets: "- ".into(),
                                            })
                                        }
                                        Some(BuiltinSection::Projects) => {
                                            NewItem::Project(Project {
                                                id: generate_slug_id("proj", &existing),
                                                name: "New Project".into(),
                                                link: String::new(),
                                                tech: String::new(),
                                                start_date: String::new(),
                                                end_date: String::new(),
                                                bullets: "- ".into(),
                                            })
                                        }
                                        Some(BuiltinSection::Education) => {
                                            NewItem::Education(Education {
                                                id: generate_slug_id("edu", &existing),
                                                school: "University".into(),
                                                degree: String::new(),
                                                field: String::new(),
                                                start_date: String::new(),
                                                end_date: String::new(),
                                                pursuing: false,
                                                gpa: String::new(),
                                                details: String::new(),
                                            })
                                        }
                                        Some(BuiltinSection::Skills) => {
                                            NewItem::SkillGroup(SkillGroup {
                                                id: generate_slug_id("sk", &existing),
                                                category: "Category".into(),
                                                items: String::new(),
                                            })
                                        }
                                        _ => NewItem::Custom {
                                            section_id: sec_id_add.clone(),
                                            item: CustomItem {
                                                id: generate_slug_id("custom", &existing),
                                                heading: "New Entry".into(),
                                                sub: String::new(),
                                                dates: String::new(),
                                                body: String::new(),
                                            },
                                        },
                                    };
                                    let first_field = match sec_id_add.as_builtin() {
                                        Some(BuiltinSection::Experience) => "role",
                                        Some(BuiltinSection::Projects) => "name",
                                        Some(BuiltinSection::Education) => "school",
                                        Some(BuiltinSection::Skills) => "category",
                                        _ => "heading",
                                    };
                                    let new_id = new_item.id().to_string();
                                    let _ = guard.apply_action(Action::AddItem {
                                        item: new_item,
                                        hidden_by_default: false,
                                    });
                                    drop(guard);
                                    this.pending_reveal_row_key = Some(format!("item:{new_id}"));
                                    this.pending_reveal_defer = true;
                                    this.pending_focus_input_key =
                                        Some(format!("item.{new_id}.{first_field}"));
                                    cx.notify();
                                })),
                            )
                            .when(is_custom_sec, |d| {
                                let sec_title_del = sec.title.value.clone();
                                d.child(
                                    div()
                                        .id(ElementId::Name(
                                            format!("{id_prefix}-del-{s_idx}").into(),
                                        ))
                                        .px_1p5()
                                        .py_0p5()
                                        .rounded_sm()
                                        .bg(theme.danger.opacity(0.15))
                                        .cursor_pointer()
                                        .child(fluent_icon(FluentIcon::Delete, theme.danger))
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            let state = this.state.clone();
                                            let sec_id_del = sec_id_del.clone();
                                            let weak_self = cx.entity().downgrade();
                                            open_confirm_delete_dialog(
                                                "Delete Custom Section?",
                                                format!(
                                                    "Delete custom section \"{sec_title_del}\"?"
                                                ),
                                                "This will permanently remove the section and all of its entries across Master Resume and all jobs.",
                                                "Delete Section",
                                                window,
                                                cx,
                                                move |_, cx| {
                                                    {
                                                        let mut guard = state.lock().unwrap();
                                                        let _ = guard.apply_action(
                                                            Action::RemoveCustomSection {
                                                                section_id: sec_id_del.clone(),
                                                            },
                                                        );
                                                    }
                                                    let _ = weak_self.update(cx, |_, cx| {
                                                        cx.notify();
                                                    });
                                                },
                                            );
                                        })),
                                )
                            }),
                    ),
            )
            .into_any_element()
    }

    fn render_form_row(
        &self,
        row: &FormRow,
        eff: &resume_tailor_core::EffectiveResume,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme().clone();
        match row {
            FormRow::StatusBanner(msg) => div()
                .px_3()
                .py_1()
                .rounded_md()
                .bg(theme.secondary)
                .text_xs()
                .text_color(theme.primary)
                .child(msg.clone())
                .into_any_element(),

            FormRow::Contact => {
                let custom_count = eff
                    .contact
                    .custom_fields
                    .len()
                    .min(MAX_CONTACT_CUSTOM_FIELDS);
                let can_add_custom = custom_count < MAX_CONTACT_CUSTOM_FIELDS;

                let mut custom_block = div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .pt_2()
                    .border_t_1()
                    .border_color(theme.border)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme.muted_foreground)
                                    .child(format!(
                                        "Custom fields ({custom_count}/{MAX_CONTACT_CUSTOM_FIELDS}, renders as Name: Value)"
                                    )),
                            )
                            .when(can_add_custom, |d| {
                                d.child(
                                    div()
                                        .id("contact-add-custom-field")
                                        .px_2()
                                        .py_0p5()
                                        .rounded_sm()
                                        .bg(theme.secondary)
                                        .text_color(theme.secondary_foreground)
                                        .text_xs()
                                        .flex()
                                        .items_center()
                                        .gap_1()
                                        .cursor_pointer()
                                        .child(fluent_icon(
                                            FluentIcon::Add,
                                            theme.secondary_foreground,
                                        ))
                                        .child("Field")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            {
                                                let mut guard = this.state.lock().unwrap();
                                                if guard.workspace.master.contact.custom_fields.len()
                                                    < MAX_CONTACT_CUSTOM_FIELDS
                                                {
                                                    guard
                                                        .workspace
                                                        .master
                                                        .contact
                                                        .custom_fields
                                                        .push(ContactCustomField::default());
                                                    guard.workspace.master.revision += 1;
                                                    let _ = guard
                                                        .store
                                                        .save_master(&guard.workspace.master);
                                                    guard.version += 1;
                                                }
                                            }
                                            cx.notify();
                                        })),
                                )
                            }),
                    );

                for idx in 0..custom_count {
                    let name_key = format!("contact.custom.{idx}.name");
                    let val_key = format!("contact.custom.{idx}.value");
                    custom_block = custom_block.child(
                        div()
                            .flex()
                            .items_end()
                            .gap_2()
                            .child(div().w(px(150.0)).child(self.render_labeled_input(
                                &theme,
                                "Name",
                                &name_key,
                                false,
                            )))
                            .child(div().flex_1().child(self.render_labeled_input(
                                &theme,
                                "Value",
                                &val_key,
                                false,
                            )))
                            .child(
                                Button::new(ElementId::Name(
                                    format!("contact-del-custom-{idx}").into(),
                                ))
                                .ghost()
                                .tooltip("Remove field")
                                .child(fluent_icon(
                                    FluentIcon::Dismiss,
                                    theme.muted_foreground,
                                ))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    let state = this.state.clone();
                                    let field_label = {
                                        let guard = state.lock().unwrap();
                                        guard
                                            .workspace
                                            .master
                                            .contact
                                            .custom_fields
                                            .get(idx)
                                            .map(|f| {
                                                if !f.name.trim().is_empty() {
                                                    f.name.clone()
                                                } else if !f.value.trim().is_empty() {
                                                    f.value.clone()
                                                } else {
                                                    format!("Field #{}", idx + 1)
                                                }
                                            })
                                            .unwrap_or_else(|| format!("Field #{}", idx + 1))
                                    };
                                    let weak_self = cx.entity().downgrade();
                                    open_confirm_delete_dialog(
                                        "Remove Contact Field?",
                                        format!("Remove custom contact field \"{field_label}\"?"),
                                        "This removes the field from your Master Resume contact header. This cannot be undone.",
                                        "Remove Field",
                                        window,
                                        cx,
                                        move |_, cx| {
                                            {
                                                let mut guard = state.lock().unwrap();
                                                if idx
                                                    < guard
                                                        .workspace
                                                        .master
                                                        .contact
                                                        .custom_fields
                                                        .len()
                                                {
                                                    guard
                                                        .workspace
                                                        .master
                                                        .contact
                                                        .custom_fields
                                                        .remove(idx);
                                                    guard.workspace.master.revision += 1;
                                                    let _ = guard
                                                        .store
                                                        .save_master(&guard.workspace.master);
                                                    guard.version += 1;
                                                }
                                            }
                                            let _ = weak_self.update(cx, |_, cx| {
                                                cx.notify();
                                            });
                                        },
                                    );
                                })),
                            ),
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
                    .child(
                        div()
                            .flex()
                            .items_baseline()
                            .justify_between()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(theme.muted_foreground)
                                    .child("CONTACT INFORMATION"),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme.muted_foreground)
                                    .child("shared on every job"),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .gap_3()
                            .child(self.render_labeled_input(
                                &theme,
                                "Full name",
                                "contact.full_name",
                                false,
                            ))
                            .child(self.render_labeled_input(&theme, "Email", "contact.email", false)),
                    )
                    .child(
                        div()
                            .flex()
                            .gap_3()
                            .child(self.render_labeled_input(&theme, "Phone", "contact.phone", false))
                            .child(self.render_labeled_input(
                                &theme,
                                "Location",
                                "contact.location",
                                false,
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .gap_3()
                            .child(self.render_labeled_input(
                                &theme,
                                "Website",
                                "contact.website",
                                false,
                            ))
                            .child(self.render_labeled_input(
                                &theme,
                                "LinkedIn",
                                "contact.linkedin",
                                false,
                            )),
                    )
                    .child(custom_block)
                    .into_any_element()
            }

            FormRow::Summary => {
                let subtitle = if self.is_master() {
                    "master default · inherited by jobs unless tailored".to_string()
                } else {
                    format!("tailored on {}", self.title_label)
                };
                div()
                    .w_full()
                    .min_w_0()
                    .overflow_hidden()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .p_4()
                    .rounded_xl()
                    .bg(theme.group_box)
                    .border_1()
                    .border_color(theme.primary.opacity(0.45))
                    .child(
                        div()
                            .w_full()
                            .min_w_0()
                            .flex()
                            .items_baseline()
                            .justify_between()
                            .gap_2()
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .text_xs()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(theme.primary)
                                    .child("TAILORING & SUMMARY"),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .text_right()
                                    .text_xs()
                                    .text_color(theme.primary)
                                    .child(subtitle),
                            ),
                    )
                    .child(self.render_labeled_input(
                        &theme,
                        "Job title",
                        "tailoring.title",
                        eff.title.source == ValueSource::Job,
                    ))
                    .child(self.render_labeled_textarea(
                        &theme,
                        "Professional summary",
                        "tailoring.summary",
                        eff.summary.source == ValueSource::Job,
                    ))
                    .into_any_element()
            }

            FormRow::SectionHeader { section_index } => {
                self.render_section_header(*section_index, eff, "sec", cx)
            }

            FormRow::Item {
                section_index,
                item_id,
                row_index,
            } => {
                let s_idx = *section_index;
                let i_idx = *row_index;
                let Some(sec) = eff.sections.get(s_idx) else {
                    return div().into_any_element();
                };
                let Some(item) = sec.items.iter().find(|it| &it.id == item_id) else {
                    return div().into_any_element();
                };

                let visible_ids: Vec<String> = sec
                    .items
                    .iter()
                    .filter(|i| i.visible)
                    .map(|i| i.id.clone())
                    .collect();

                let heading = item_heading(item);
                let overridden_fields: Vec<String> = item
                    .fields
                    .iter()
                    .filter(|(_, a)| a.source == ValueSource::Job)
                    .map(|(k, _)| k.clone())
                    .collect();
                let has_override = !overridden_fields.is_empty();

                let vis_pos = visible_ids.iter().position(|id| id == &item.id);
                let prev_item = vis_pos
                    .and_then(|p| p.checked_sub(1))
                    .map(|p| visible_ids[p].clone());
                let next_item = vis_pos.and_then(|p| visible_ids.get(p + 1).cloned());

                let scope_up_it = self.scope.clone();
                let scope_dn_it = self.scope.clone();
                let scope_drop_it = self.scope.clone();
                let scope_vis = self.scope.clone();
                let scope_apply = self.scope.clone();
                let scope_reset = self.scope.clone();
                let id_up = item.id.clone();
                let id_dn = item.id.clone();
                let id_drop = item.id.clone();
                let id_vis = item.id.clone();
                let id_apply = item.id.clone();
                let id_reset = item.id.clone();
                let id_del = item.id.clone();
                let sec_for_drop = sec.id.clone();
                let ov_fields_apply = overridden_fields.clone();
                let drag_item_payload = DragItem {
                    section_id: sec.id.clone(),
                    item_id: item.id.clone(),
                    label: heading.clone(),
                };

                let mut item_card = div()
                    .id(ElementId::Name(format!("it-card-{s_idx}-{i_idx}").into()))
                    .flex()
                    .flex_col()
                    .gap_2()
                    .p_3()
                    .rounded_lg()
                    .bg(if has_override {
                        theme.warning.opacity(0.08)
                    } else if item.visible {
                        theme.background
                    } else {
                        theme.muted
                    })
                    .border_1()
                    .border_color(if has_override {
                        theme.warning
                    } else {
                        theme.border
                    })
                    .drag_over::<DragItem>({
                        let drag_border = theme.drag_border;
                        move |style, _, _, _| style.border_t_2().border_color(drag_border)
                    })
                    .on_drop(cx.listener(move |this, drag: &DragItem, _, cx| {
                        if drag.section_id == sec_for_drop && drag.item_id != id_drop {
                            let mut guard = this.state.lock().unwrap();
                            let _ = guard.apply_action(Action::MoveItem {
                                scope: scope_drop_it.clone(),
                                item_id: drag.item_id.clone(),
                                position: MovePosition::Before(id_drop.clone()),
                            });
                            cx.notify();
                        }
                    }));

                let mut item_controls = div()
                    .flex()
                    .items_center()
                    .flex_shrink_0()
                    .gap_1()
                    .when(has_override && !self.is_master(), |d| {
                        let fields_apply = ov_fields_apply.clone();
                        let fields_reset = ov_fields_apply.clone();
                        let scope_a = scope_apply.clone();
                        let id_a = id_apply.clone();
                        let label_a = heading.clone();
                        let scope_r = scope_reset.clone();
                        let id_r = id_reset.clone();
                        let label_r = heading.clone();
                        d.child(
                            Button::new(ElementId::Name(
                                format!("it-apply-{s_idx}-{i_idx}").into(),
                            ))
                            .ghost()
                            .xsmall()
                            .tooltip("Apply to master")
                            .child(fluent_icon(FluentIcon::ArrowUpload, theme.warning))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                if let Scope::Job { pulse, handle } = &scope_a {
                                    let weak = cx.entity().downgrade();
                                    open_apply_to_master_dialog(
                                        this.state.clone(),
                                        pulse.clone(),
                                        handle.clone(),
                                        id_a.clone(),
                                        label_a.clone(),
                                        fields_apply.clone(),
                                        window,
                                        cx,
                                        move |_, cx| {
                                            let _ = weak.update(cx, |panel, cx| {
                                                panel.status_msg =
                                                    Some("Applied changes to master".into());
                                                cx.notify();
                                            });
                                        },
                                    );
                                }
                            })),
                        )
                        .child(
                            Button::new(ElementId::Name(
                                format!("it-reset-{s_idx}-{i_idx}").into(),
                            ))
                            .ghost()
                            .xsmall()
                            .tooltip("Use master")
                            .child(fluent_icon(
                                FluentIcon::ArrowUndo,
                                theme.secondary_foreground,
                            ))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                if let Scope::Job { pulse, handle } = &scope_r {
                                    let weak = cx.entity().downgrade();
                                    open_use_master_dialog(
                                        this.state.clone(),
                                        pulse.clone(),
                                        handle.clone(),
                                        id_r.clone(),
                                        label_r.clone(),
                                        fields_reset.clone(),
                                        window,
                                        cx,
                                        move |_, cx| {
                                            let _ = weak.update(cx, |_, cx| {
                                                cx.notify();
                                            });
                                        },
                                    );
                                }
                            })),
                        )
                    })
                    .child({
                        let can_up = prev_item.is_some();
                        div()
                            .id(ElementId::Name(format!("it-up-{s_idx}-{i_idx}").into()))
                            .px_1p5()
                            .py_0p5()
                            .rounded_sm()
                            .bg(theme.secondary)
                            .text_xs()
                            .when(can_up, |d| d.cursor_pointer())
                            .when(!can_up, |d| d.opacity(0.35).cursor_default())
                            .child(fluent_icon(
                                FluentIcon::ArrowUp,
                                if can_up {
                                    theme.secondary_foreground
                                } else {
                                    theme.muted_foreground
                                },
                            ))
                            .when_some(prev_item, |d, prev_id| {
                                d.on_click(cx.listener(move |this, _, _, cx| {
                                    let mut guard = this.state.lock().unwrap();
                                    let _ = guard.apply_action(Action::MoveItem {
                                        scope: scope_up_it.clone(),
                                        item_id: id_up.clone(),
                                        position: MovePosition::Before(prev_id.clone()),
                                    });
                                    cx.notify();
                                }))
                            })
                    })
                    .child({
                        let can_dn = next_item.is_some();
                        div()
                            .id(ElementId::Name(format!("it-dn-{s_idx}-{i_idx}").into()))
                            .px_1p5()
                            .py_0p5()
                            .rounded_sm()
                            .bg(theme.secondary)
                            .text_xs()
                            .when(can_dn, |d| d.cursor_pointer())
                            .when(!can_dn, |d| d.opacity(0.35).cursor_default())
                            .child(fluent_icon(
                                FluentIcon::ArrowDown,
                                if can_dn {
                                    theme.secondary_foreground
                                } else {
                                    theme.muted_foreground
                                },
                            ))
                            .when_some(next_item, |d, next_id| {
                                d.on_click(cx.listener(move |this, _, _, cx| {
                                    let mut guard = this.state.lock().unwrap();
                                    let _ = guard.apply_action(Action::MoveItem {
                                        scope: scope_dn_it.clone(),
                                        item_id: id_dn.clone(),
                                        position: MovePosition::After(next_id.clone()),
                                    });
                                    cx.notify();
                                }))
                            })
                    })
                    .child(
                        Switch::new(ElementId::Name(format!("it-vis-{s_idx}-{i_idx}").into()))
                            .small()
                            .checked(item.visible)
                            .on_click(cx.listener(move |this, checked: &bool, _, cx| {
                                let mut guard = this.state.lock().unwrap();
                                let action = if *checked {
                                    Action::ShowItems {
                                        scope: scope_vis.clone(),
                                        item_ids: vec![id_vis.clone()],
                                    }
                                } else {
                                    Action::HideItems {
                                        scope: scope_vis.clone(),
                                        item_ids: vec![id_vis.clone()],
                                    }
                                };
                                let _ = guard.apply_action(action);
                                cx.notify();
                            })),
                    );

                if self.is_master() {
                    let del_label = heading.clone();
                    item_controls = item_controls.child(
                        div()
                            .id(ElementId::Name(format!("it-del-{s_idx}-{i_idx}").into()))
                            .px_1p5()
                            .py_0p5()
                            .rounded_sm()
                            .bg(theme.danger.opacity(0.15))
                            .text_xs()
                            .cursor_pointer()
                            .child(fluent_icon(FluentIcon::Dismiss, theme.danger))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                let state = this.state.clone();
                                let id_del = id_del.clone();
                                let weak_self = cx.entity().downgrade();
                                open_confirm_delete_dialog(
                                    "Delete Entry?",
                                    format!("Delete \"{del_label}\"?"),
                                    "This will permanently remove this entry from Master Resume and all jobs. This cannot be undone.",
                                    "Delete Entry",
                                    window,
                                    cx,
                                    move |_, cx| {
                                        {
                                            let mut guard = state.lock().unwrap();
                                            let _ = guard.apply_action(Action::RemoveItem {
                                                item_id: id_del.clone(),
                                            });
                                        }
                                        let _ = weak_self.update(cx, |_, cx| {
                                            cx.notify();
                                        });
                                    },
                                );
                            })),
                    );
                }

                let drag_handle = div()
                    .id(ElementId::Name(format!("it-drag-{s_idx}-{i_idx}").into()))
                    .px_1()
                    .py_0p5()
                    .rounded_sm()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(fluent_icon(
                        FluentIcon::ReorderDots,
                        theme.muted_foreground,
                    ))
                    .when(item.visible, |d| {
                        d.cursor_grab().on_drag(drag_item_payload, |drag, _, _, cx| {
                            let label = drag.label.clone();
                            cx.new(|_| DragGhost { label })
                        })
                    });

                item_card = item_card.child(
                    div()
                        .w_full()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .min_w_0()
                        .overflow_hidden()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .overflow_hidden()
                                .flex()
                                .items_center()
                                .gap_1p5()
                                .child(drag_handle)
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .overflow_hidden()
                                        .whitespace_nowrap()
                                        .text_ellipsis()
                                        .text_xs()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(if item.visible {
                                            theme.foreground
                                        } else {
                                            theme.muted_foreground
                                        })
                                        .child(heading),
                                )
                                .when(!item.visible, |d| {
                                    d.child(
                                        div()
                                            .flex_shrink_0()
                                            .text_xs()
                                            .text_color(theme.muted_foreground)
                                            .child("hidden"),
                                    )
                                }),
                        )
                        .child(item_controls),
                );

                // Section-specific 2-column field grid + multiline Typst body (mirrors ResumeForm.vue!)
                if item.visible {
                    let ov = |f: &str| {
                        item.fields
                            .get(f)
                            .is_some_and(|a| a.source == ValueSource::Job)
                    };
                    let k = |f: &str| format!("item.{}.{}", item.id, f);

                    match sec.id.as_builtin() {
                        Some(BuiltinSection::Experience) => {
                            let is_current = item
                                .fields
                                .get("current")
                                .is_some_and(|a| a.value == "true");
                            let scope_curr = self.scope.clone();
                            let id_curr = item.id.clone();
                            item_card = item_card
                                .child(
                                    div()
                                        .flex()
                                        .gap_3()
                                        .child(self.render_labeled_input(
                                            &theme,
                                            "Role",
                                            &k("role"),
                                            ov("role"),
                                        ))
                                        .child(self.render_labeled_input(
                                            &theme,
                                            "Company",
                                            &k("company"),
                                            ov("company"),
                                        )),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .items_end()
                                        .gap_3()
                                        .child(self.render_labeled_input(
                                            &theme,
                                            "Location",
                                            &k("location"),
                                            ov("location"),
                                        ))
                                        .child(self.render_labeled_input(
                                            &theme,
                                            "Start date",
                                            &k("start_date"),
                                            ov("start_date"),
                                        ))
                                        .child(self.render_labeled_input(
                                            &theme,
                                            "End date",
                                            &k("end_date"),
                                            ov("end_date"),
                                        ))
                                        .child(
                                            Switch::new(ElementId::Name(
                                                format!("it-curr-{s_idx}-{i_idx}").into(),
                                            ))
                                            .checked(is_current)
                                            .small()
                                            .label("Current")
                                            .on_click(cx.listener(
                                                move |this, checked: &bool, _, cx| {
                                                    let mut guard = this.state.lock().unwrap();
                                                    let _ = guard.apply_action(
                                                        Action::SetItemField {
                                                            scope: scope_curr.clone(),
                                                            item_id: id_curr.clone(),
                                                            field: "current".into(),
                                                            value: checked.to_string(),
                                                        },
                                                    );
                                                    cx.notify();
                                                },
                                            )),
                                        ),
                                )
                                .child(self.render_labeled_textarea(
                                    &theme,
                                    "Achievements",
                                    &k("bullets"),
                                    ov("bullets"),
                                ));
                        }
                        Some(BuiltinSection::Projects) => {
                            item_card = item_card
                                .child(
                                    div()
                                        .flex()
                                        .gap_3()
                                        .child(self.render_labeled_input(
                                            &theme,
                                            "Project name",
                                            &k("name"),
                                            ov("name"),
                                        ))
                                        .child(self.render_labeled_input(
                                            &theme,
                                            "Tech stack",
                                            &k("tech"),
                                            ov("tech"),
                                        )),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .gap_3()
                                        .child(self.render_labeled_input(
                                            &theme,
                                            "Link",
                                            &k("link"),
                                            ov("link"),
                                        ))
                                        .child(self.render_labeled_input(
                                            &theme,
                                            "Start date",
                                            &k("start_date"),
                                            ov("start_date"),
                                        ))
                                        .child(self.render_labeled_input(
                                            &theme,
                                            "End date",
                                            &k("end_date"),
                                            ov("end_date"),
                                        )),
                                )
                                .child(self.render_labeled_textarea(
                                    &theme,
                                    "Highlights",
                                    &k("bullets"),
                                    ov("bullets"),
                                ));
                        }
                        Some(BuiltinSection::Education) => {
                            let is_pursuing = item
                                .fields
                                .get("pursuing")
                                .is_some_and(|a| a.value == "true");
                            let scope_purs = self.scope.clone();
                            let id_purs = item.id.clone();

                            item_card = item_card
                                .child(
                                    div()
                                        .flex()
                                        .gap_3()
                                        .child(self.render_labeled_input(
                                            &theme,
                                            "School",
                                            &k("school"),
                                            ov("school"),
                                        ))
                                        .child(self.render_labeled_input(
                                            &theme,
                                            "Degree",
                                            &k("degree"),
                                            ov("degree"),
                                        )),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .gap_3()
                                        .child(self.render_labeled_input(
                                            &theme,
                                            "Field of study",
                                            &k("field"),
                                            ov("field"),
                                        ))
                                        .child(self.render_labeled_input(
                                            &theme,
                                            "GPA",
                                            &k("gpa"),
                                            ov("gpa"),
                                        ))
                                        .child(self.render_labeled_input(
                                            &theme,
                                            "Start",
                                            &k("start_date"),
                                            ov("start_date"),
                                        ))
                                        .child(self.render_labeled_input(
                                            &theme,
                                            "End",
                                            &k("end_date"),
                                            ov("end_date"),
                                        )),
                                )
                                .child(
                                    div()
                                        .id(ElementId::Name(
                                            format!("it-purs-{s_idx}-{i_idx}").into(),
                                        ))
                                        .flex()
                                        .items_center()
                                        .gap_2()
                                        .cursor_pointer()
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            let next = !is_pursuing;
                                            let mut guard = this.state.lock().unwrap();
                                            let _ = guard.apply_action(Action::SetItemField {
                                                scope: scope_purs.clone(),
                                                item_id: id_purs.clone(),
                                                field: "pursuing".into(),
                                                value: next.to_string(),
                                            });
                                            cx.notify();
                                        }))
                                        .child(
                                            div()
                                                .size(px(15.0))
                                                .rounded(px(3.0))
                                                .border_1()
                                                .border_color(if is_pursuing {
                                                    theme.primary
                                                } else {
                                                    theme.input
                                                })
                                                .bg(if is_pursuing {
                                                    theme.primary
                                                } else {
                                                    theme.background
                                                })
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .text_xs()
                                                .font_weight(FontWeight::BOLD)
                                                .text_color(theme.primary_foreground)
                                                .when(is_pursuing, |d| d.child("✓")),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(theme.foreground)
                                                .child("Pursuing (not yet obtained)"),
                                        ),
                                )
                                .child(self.render_labeled_textarea(
                                    &theme,
                                    "Details",
                                    &k("details"),
                                    ov("details"),
                                ));
                        }
                        Some(BuiltinSection::Skills) => {
                            item_card = item_card
                                .child(self.render_labeled_input(
                                    &theme,
                                    "Category",
                                    &k("category"),
                                    ov("category"),
                                ))
                                .child(self.render_labeled_textarea(
                                    &theme,
                                    "Items",
                                    &k("items"),
                                    ov("items"),
                                ));
                        }
                        _ => {
                            item_card = item_card
                                .child(
                                    div()
                                        .flex()
                                        .gap_3()
                                        .child(self.render_labeled_input(
                                            &theme,
                                            "Heading",
                                            &k("heading"),
                                            ov("heading"),
                                        ))
                                        .child(self.render_labeled_input(
                                            &theme,
                                            "Subtitle",
                                            &k("sub"),
                                            ov("sub"),
                                        ))
                                        .child(self.render_labeled_input(
                                            &theme,
                                            "Dates",
                                            &k("dates"),
                                            ov("dates"),
                                        )),
                                )
                                .child(self.render_labeled_textarea(
                                    &theme,
                                    "Body",
                                    &k("body"),
                                    ov("body"),
                                ));
                        }
                    }
                }

                item_card.into_any_element()
            }

            FormRow::AddCustomSection => div()
                .id("btn-add-custom-sec")
                .px_3()
                .py_2()
                .rounded_lg()
                .border_1()
                .border_color(theme.border)
                .bg(theme.group_box)
                .flex()
                .items_center()
                .justify_center()
                .gap_1p5()
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme.foreground)
                .cursor_pointer()
                .child(fluent_icon(FluentIcon::Add, theme.foreground))
                .child("Custom Section")
                .on_click(cx.listener(|this, _, window, cx| {
                    let weak_self = cx.entity().downgrade();
                    open_new_custom_section_dialog(this.state.clone(), window, cx, move |_, cx| {
                        let _ = weak_self.update(cx, |_, cx| {
                            cx.notify();
                        });
                    });
                }))
                .into_any_element(),
        }
    }
}

fn is_multiline_field(field: &str) -> bool {
    matches!(field, "bullets" | "details" | "items" | "body")
}

fn field_label(field: &str) -> &'static str {
    match field {
        "role" => "Role",
        "company" => "Company",
        "location" => "Location",
        "start_date" => "Start date",
        "end_date" => "End date",
        "name" => "Project name",
        "link" => "Link",
        "tech" => "Tech stack",
        "school" => "School",
        "degree" => "Degree",
        "field" => "Field of study",
        "gpa" => "GPA",
        "pursuing" => "Pursuing",
        "category" => "Category",
        "heading" => "Heading",
        "sub" => "Subtitle",
        "dates" => "Dates",
        _ => "Value",
    }
}

fn item_heading(item: &resume_tailor_core::EffectiveItem) -> String {
    let f = |k: &str| {
        item.fields
            .get(k)
            .map(|a| a.value.trim())
            .filter(|s| !s.is_empty())
    };
    if let Some(role) = f("role") {
        return match f("company") {
            Some(c) => format!("{role} @ {c}"),
            None => role.to_string(),
        };
    }
    if let Some(name) = f("name") {
        return name.to_string();
    }
    if let Some(school) = f("school") {
        return match f("degree") {
            Some(d) => format!("{school} — {d}"),
            None => school.to_string(),
        };
    }
    if let Some(cat) = f("category") {
        return cat.to_string();
    }
    if let Some(h) = f("heading") {
        return h.to_string();
    }
    item.id.clone()
}
