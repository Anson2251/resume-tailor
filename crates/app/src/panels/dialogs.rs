use crate::state::SharedAppState;
use chrono::Utc;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::dialog::DialogFooter;
use gpui_kit::component::input::{Input, InputEvent, InputState, Textarea, TextareaState};
use gpui_kit::component::{ActiveTheme, WindowExt as _};
use gpui_kit::*;
use resume_tailor_core::{
    compute_item_field_impact, generate_slug_id, Action, JdSource, JdSourceKind, Posting,
};
use std::cell::Cell;
use std::collections::HashSet;
use std::rc::Rc;

/// Opens a modal dialog prompting for a new cycle (pulse) name.
pub fn open_new_cycle_dialog(
    state: SharedAppState,
    window: &mut Window,
    cx: &mut App,
    on_created: impl Fn(String, &mut Window, &mut App) + 'static,
) {
    let default_name = {
        let guard = state.lock().unwrap();
        format!("Cycle {}", guard.workspace.pulses.len() + 1)
    };
    let input = cx.new(|cx| InputState::new(window, cx).placeholder(default_name.clone()));
    let initial_focus = Cell::new(true);
    let on_created = Rc::new(on_created);

    let commit: Rc<dyn Fn(&mut Window, &mut App)> = Rc::new({
        let input = input.clone();
        let state = state.clone();
        let default_name = default_name.clone();
        let on_created = on_created.clone();
        move |window: &mut Window, cx: &mut App| {
            let raw = input.read(cx).value().trim().to_string();
            let name = if raw.is_empty() {
                default_name.clone()
            } else {
                raw
            };
            {
                let mut guard = state.lock().unwrap();
                let _ = guard.apply_action(Action::CreatePulse { name: name.clone() });
            }
            window.close_dialog(cx);
            on_created(name, window, cx);
        }
    });

    let commit_enter = commit.clone();
    window
        .subscribe(&input, cx, move |_, ev: &InputEvent, window, cx| {
            if matches!(ev, InputEvent::PressEnter { .. }) {
                commit_enter(window, cx);
            }
        })
        .detach();

    let commit_ok = commit.clone();
    window.open_dialog(cx, move |dialog, window, cx| {
        if initial_focus.replace(false) {
            input.focus_handle(cx).focus(window, cx);
        }
        let commit_btn = commit_ok.clone();
        let commit_confirm = commit_ok.clone();
        dialog
            .title("New Pulse")
            .w(px(380.0))
            .child(div().py_2().child(Input::new(&input)))
            .on_ok(move |_, window, cx| {
                commit_confirm(window, cx);
                true
            })
            .footer(
                DialogFooter::new()
                    .child(
                        Button::new("cancel-new-cycle")
                            .label("Cancel")
                            .on_click(|_, window, cx| window.close_dialog(cx)),
                    )
                    .child(
                        Button::new("confirm-new-cycle")
                            .primary()
                            .label("Create")
                            .on_click(move |_, window, cx| commit_btn(window, cx)),
                    ),
            )
    });
}
/// Opens a modal dialog prompting to rename an existing cycle (pulse).
pub fn open_rename_cycle_dialog(
    state: SharedAppState,
    old_name: String,
    window: &mut Window,
    cx: &mut App,
    on_renamed: impl Fn(String, &mut Window, &mut App) + 'static,
) {
    let input = cx.new(|cx| {
        InputState::new(window, cx)
            .default_value(old_name.clone())
            .placeholder("Pulse name")
    });
    let initial_focus = Cell::new(true);
    let on_renamed = Rc::new(on_renamed);

    let commit: Rc<dyn Fn(&mut Window, &mut App)> = Rc::new({
        let input = input.clone();
        let state = state.clone();
        let old_name = old_name.clone();
        let on_renamed = on_renamed.clone();
        move |window: &mut Window, cx: &mut App| {
            let new_name = input.read(cx).value().trim().to_string();
            if !new_name.is_empty() && new_name != old_name {
                let mut guard = state.lock().unwrap();
                let _ = guard.apply_action(Action::RenamePulse {
                    old_name: old_name.clone(),
                    new_name: new_name.clone(),
                });
                drop(guard);
                window.close_dialog(cx);
                on_renamed(new_name, window, cx);
            } else {
                window.close_dialog(cx);
            }
        }
    });

    let commit_enter = commit.clone();
    window
        .subscribe(&input, cx, move |_, ev: &InputEvent, window, cx| {
            if matches!(ev, InputEvent::PressEnter { .. }) {
                commit_enter(window, cx);
            }
        })
        .detach();

    let commit_ok = commit.clone();
    window.open_dialog(cx, move |dialog, window, cx| {
        if initial_focus.replace(false) {
            input.focus_handle(cx).focus(window, cx);
        }
        let commit_btn = commit_ok.clone();
        let commit_confirm = commit_ok.clone();
        dialog
            .title("Rename Pulse")
            .w(px(380.0))
            .child(div().py_2().child(Input::new(&input)))
            .on_ok(move |_, window, cx| {
                commit_confirm(window, cx);
                true
            })
            .footer(
                DialogFooter::new()
                    .child(
                        Button::new("cancel-rename-cycle")
                            .label("Cancel")
                            .on_click(|_, window, cx| window.close_dialog(cx)),
                    )
                    .child(
                        Button::new("confirm-rename-cycle")
                            .primary()
                            .label("Save")
                            .on_click(move |_, window, cx| commit_btn(window, cx)),
                    ),
            )
    });
}
/// Opens the New Job modal dialog (Company, Role, Posting number, Posting URL, optional JD text).
pub fn open_new_job_dialog(
    state: SharedAppState,
    pulse: String,
    window: &mut Window,
    cx: &mut App,
    on_created: impl Fn(String, String, &mut Window, &mut App) + 'static,
) {
    let company_input = cx.new(|cx| InputState::new(window, cx).placeholder("Acme Inc."));
    let role_input = cx.new(|cx| InputState::new(window, cx).placeholder("Frontend Engineer"));
    let posting_id_input =
        cx.new(|cx| InputState::new(window, cx).placeholder("Optional (e.g. 493075)"));
    let url_input = cx.new(|cx| InputState::new(window, cx).placeholder("https://... (optional)"));
    let jd_input = cx.new(|cx| {
        TextareaState::new(window, cx)
            .auto_grow(5, 10)
            .placeholder("Optional — paste the posting body here, or attach later in the JD pane.")
    });

    let initial_focus = Cell::new(true);
    let on_created = Rc::new(on_created);

    let commit: Rc<dyn Fn(&mut Window, &mut App)> = Rc::new({
        let company_input = company_input.clone();
        let role_input = role_input.clone();
        let posting_id_input = posting_id_input.clone();
        let url_input = url_input.clone();
        let jd_input = jd_input.clone();
        let state = state.clone();
        let pulse = pulse.clone();
        let on_created = on_created.clone();
        move |window: &mut Window, cx: &mut App| {
            let company = company_input.read(cx).value().trim().to_string();
            let role = role_input.read(cx).value().trim().to_string();
            let posting_id_raw = posting_id_input.read(cx).value().trim().to_string();
            let url_raw = url_input.read(cx).value().trim().to_string();
            let jd_text = jd_input.read(cx).value().trim().to_string();

            let posting_id = if posting_id_raw.is_empty() {
                None
            } else {
                Some(posting_id_raw.clone())
            };
            let url = if url_raw.is_empty() {
                None
            } else {
                Some(url_raw)
            };

            let handle = {
                let mut guard = state.lock().unwrap();
                let existing: HashSet<String> = guard
                    .workspace
                    .jobs
                    .keys()
                    .filter(|(p, _)| p == &pulse)
                    .map(|(_, h)| h.clone())
                    .collect();

                let seed = if let Some(ref pid) = posting_id {
                    pid.clone()
                } else if !company.is_empty() && !role.is_empty() {
                    format!("{company}-{role}")
                } else if !company.is_empty() {
                    company.clone()
                } else if !role.is_empty() {
                    role.clone()
                } else {
                    format!("job-{}", existing.len() + 1)
                };
                let handle = generate_slug_id(&seed, &existing);

                let jd_source = if jd_text.is_empty() {
                    None
                } else {
                    Some(JdSource {
                        source_kind: JdSourceKind::Pasted,
                        filename: "(pasted text)".into(),
                        extracted_at: Utc::now(),
                    })
                };

                let _ = guard.apply_action(Action::CreateJob {
                    pulse: pulse.clone(),
                    handle: handle.clone(),
                    posting: Posting {
                        company,
                        role,
                        board: None,
                        posting_id,
                        url,
                        recipient: None,
                        jd_source,
                    },
                });

                if !jd_text.is_empty() {
                    if let Some(job) = guard
                        .workspace
                        .jobs
                        .get_mut(&(pulse.clone(), handle.clone()))
                    {
                        job.jd = jd_text;
                        job.revision += 1;
                        let cloned = job.clone();
                        let _ = guard.store.save_job(&pulse, &cloned);
                        guard.version += 1;
                    }
                }
                handle
            };

            window.close_dialog(cx);
            on_created(pulse.clone(), handle, window, cx);
        }
    });

    let commit_ok = commit.clone();
    window.open_dialog(cx, move |dialog, window, cx| {
        if initial_focus.replace(false) {
            company_input.focus_handle(cx).focus(window, cx);
        }
        let theme = cx.theme().clone();
        let commit_btn = commit_ok.clone();
        let commit_confirm = commit_ok.clone();

        let field = |label: &'static str, control: AnyElement| {
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme.foreground)
                        .child(label),
                )
                .child(control)
        };

        dialog
            .title(format!("New Job · {pulse}"))
            .w(px(500.0))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .py_2()
                    .child(field("Company", Input::new(&company_input).into_any_element()))
                    .child(field("Role", Input::new(&role_input).into_any_element()))
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .child(div().flex_1().child(field(
                                "Posting number",
                                Input::new(&posting_id_input).into_any_element(),
                            )))
                            .child(div().flex_1().child(field(
                                "Posting URL",
                                Input::new(&url_input).into_any_element(),
                            ))),
                    )
                    .child(field(
                        "Job description (optional)",
                        Textarea::new(&jd_input).into_any_element(),
                    )),
            )
            .on_ok(move |_, window, cx| {
                commit_confirm(window, cx);
                true
            })
            .footer(
                DialogFooter::new()
                    .child(
                        Button::new("cancel-new-job")
                            .label("Cancel")
                            .on_click(|_, window, cx| window.close_dialog(cx)),
                    )
                    .child(
                        Button::new("confirm-new-job")
                            .primary()
                            .label("Create job")
                            .on_click(move |_, window, cx| commit_btn(window, cx)),
                    ),
            )
    });
}

/// Confirmation dialog before promoting a job's item field overrides to Master.
/// Shows which fields will be promoted and how many other jobs inherit them.
#[allow(clippy::too_many_arguments)]
pub fn open_apply_to_master_dialog(
    state: SharedAppState,
    pulse: String,
    handle: String,
    item_id: String,
    item_label: String,
    fields: Vec<String>,
    window: &mut Window,
    cx: &mut App,
    on_confirmed: impl Fn(&mut Window, &mut App) + 'static,
) {
    let inheriting_other_jobs = {
        let guard = state.lock().unwrap();
        let mut set: HashSet<(String, String)> = HashSet::new();
        for f in &fields {
            let report = compute_item_field_impact(&guard.workspace, &item_id, f);
            for (p, h) in report.inheriting_jobs {
                if p != pulse || h != handle {
                    set.insert((p, h));
                }
            }
        }
        set.len()
    };

    let fields_display = fields.join(", ");
    let impact_line = if inheriting_other_jobs == 0 {
        "No other jobs currently inherit these fields.".to_string()
    } else if inheriting_other_jobs == 1 {
        "1 other job inherits these fields and will also be updated.".to_string()
    } else {
        format!("{inheriting_other_jobs} other jobs inherit these fields and will also be updated.")
    };

    let on_confirmed = Rc::new(on_confirmed);
    let commit: Rc<dyn Fn(&mut Window, &mut App)> = Rc::new({
        let state = state.clone();
        let pulse = pulse.clone();
        let handle = handle.clone();
        let item_id = item_id.clone();
        let fields = fields.clone();
        let on_confirmed = on_confirmed.clone();
        move |window: &mut Window, cx: &mut App| {
            {
                let mut guard = state.lock().unwrap();
                for f in &fields {
                    let _ = guard.apply_action(Action::PromoteOverrideToMaster {
                        pulse: pulse.clone(),
                        handle: handle.clone(),
                        item_id: item_id.clone(),
                        field: f.clone(),
                    });
                }
            }
            window.close_dialog(cx);
            on_confirmed(window, cx);
        }
    });

    let commit_ok = commit.clone();
    window.open_dialog(cx, move |dialog, _window, cx| {
        let theme = cx.theme().clone();
        let commit_btn = commit_ok.clone();
        let commit_confirm = commit_ok.clone();
        dialog
            .title("Apply Changes to Master?")
            .w(px(420.0))
            .child(
                div()
                    .py_2()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .text_sm()
                    .text_color(theme.foreground)
                    .child(format!(
                        "Promote your edits on \"{item_label}\" ({fields_display}) to the Master resume?"
                    ))
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(impact_line.clone()),
                    ),
            )
            .on_ok(move |_, window, cx| {
                commit_confirm(window, cx);
                true
            })
            .footer(
                DialogFooter::new()
                    .child(
                        Button::new("cancel-apply-master")
                            .label("Cancel")
                            .on_click(|_, window, cx| window.close_dialog(cx)),
                    )
                    .child(
                        Button::new("confirm-apply-master")
                            .primary()
                            .label("Apply to Master")
                            .on_click(move |_, window, cx| commit_btn(window, cx)),
                    ),
            )
    });
}

/// Confirmation dialog before discarding a job's item overrides and reverting to Master.
#[allow(clippy::too_many_arguments)]
pub fn open_use_master_dialog(
    state: SharedAppState,
    pulse: String,
    handle: String,
    item_id: String,
    item_label: String,
    fields: Vec<String>,
    window: &mut Window,
    cx: &mut App,
    on_confirmed: impl Fn(&mut Window, &mut App) + 'static,
) {
    let fields_display = fields.join(", ");
    let on_confirmed = Rc::new(on_confirmed);
    let commit: Rc<dyn Fn(&mut Window, &mut App)> = Rc::new({
        let state = state.clone();
        let pulse = pulse.clone();
        let handle = handle.clone();
        let item_id = item_id.clone();
        let on_confirmed = on_confirmed.clone();
        move |window: &mut Window, cx: &mut App| {
            {
                let mut guard = state.lock().unwrap();
                let _ = guard.apply_action(Action::ResetItemField {
                    pulse: pulse.clone(),
                    handle: handle.clone(),
                    item_id: item_id.clone(),
                    field: None,
                });
            }
            window.close_dialog(cx);
            on_confirmed(window, cx);
        }
    });

    let commit_ok = commit.clone();
    window.open_dialog(cx, move |dialog, _window, cx| {
        let theme = cx.theme().clone();
        let commit_btn = commit_ok.clone();
        let commit_confirm = commit_ok.clone();
        dialog
            .title("Revert to Master?")
            .w(px(420.0))
            .child(
                div()
                    .py_2()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .text_sm()
                    .text_color(theme.foreground)
                    .child(format!(
                        "Discard your job-specific edits on \"{item_label}\" ({fields_display}) and inherit from Master?"
                    ))
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child("This cannot be undone."),
                    ),
            )
            .on_ok(move |_, window, cx| {
                commit_confirm(window, cx);
                true
            })
            .footer(
                DialogFooter::new()
                    .child(
                        Button::new("cancel-use-master")
                            .label("Cancel")
                            .on_click(|_, window, cx| window.close_dialog(cx)),
                    )
                    .child(
                        Button::new("confirm-use-master")
                            .danger()
                            .label("Use Master")
                            .on_click(move |_, window, cx| commit_btn(window, cx)),
                    ),
            )
    });
}
