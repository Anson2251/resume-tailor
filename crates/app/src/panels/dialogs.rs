use crate::config::{self, RevealExportedPdf};
use crate::icons::{fluent_icon, FluentIcon, APP_ICON_ASSET_PATH};
use crate::state::SharedAppState;
use chrono::Utc;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::dialog::DialogFooter;
use gpui_kit::component::input::{Input, InputEvent, InputState, Textarea, TextareaState};
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::component::select::{SearchableVec, Select, SelectEvent, SelectItem, SelectState};
use gpui_kit::component::{ActiveTheme, IndexPath, Sizable, WindowExt as _};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use resume_tailor_core::{
    compute_item_field_impact, generate_slug_id, Action, BuiltinSection, ItemId, JdSource,
    JdSourceKind, Posting, Scope, SectionId, SectionPatch,
};
use resume_tailor_store::{
    apply_job_archive_import, AutoMatchKind, ImportEntryDecision, JobArchive, JobImportPlan,
    JobImportReport,
};
use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

/// Opens the About Resume Tailor modal dialog displaying app icon, Cargo version, and built git SHA.
pub fn open_about_dialog(window: &mut Window, cx: &mut App) {
    let version = env!("CARGO_PKG_VERSION");
    let git_sha = env!("APP_GIT_SHA");
    let git_sha_full = env!("APP_GIT_SHA_FULL");
    let copy_info = format!("Resume Tailor v{version} ({git_sha_full})");

    window.open_dialog(cx, move |dialog, _window, cx| {
        let theme = cx.theme().clone();
        let copy_text = copy_info.clone();
        dialog
            .title("About")
            .w(px(480.0))
            .child(
                div()
                    .py_2()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_3()
                            .child(
                                img(APP_ICON_ASSET_PATH)
                                    .size(px(48.0))
                                    .rounded(px(10.0))
                                    .flex_shrink_0(),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap_0p5()
                                    .min_w_0()
                                    .child(
                                        div()
                                            .text_base()
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(theme.foreground)
                                            .child("Resume Tailor"),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(theme.muted_foreground)
                                            .child("Local-first resume and cover letter tailoring workbench"),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .p_3()
                            .rounded_md()
                            .bg(theme.muted)
                            .flex()
                            .flex_col()
                            .gap_1p5()
                            .text_xs()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .child(
                                        div()
                                            .text_color(theme.muted_foreground)
                                            .child("Version"),
                                    )
                                    .child(
                                        div()
                                            .font_family(theme.mono_font_family.clone())
                                            .text_color(theme.foreground)
                                            .child(format!("v{version}")),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .child(
                                        div()
                                            .text_color(theme.muted_foreground)
                                            .child("Commit"),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap_1()
                                            .child(
                                                div()
                                                    .font_family(theme.mono_font_family.clone())
                                                    .text_color(theme.foreground)
                                                    .child(git_sha),
                                            )
                                            .child(
                                                Button::new("about-copy-sha")
                                                    .ghost()
                                                    .xsmall()
                                                    .tooltip("Copy full commit SHA")
                                                    .child(fluent_icon(
                                                        FluentIcon::Copy,
                                                        theme.muted_foreground,
                                                    ))
                                                    .on_click(move |_, _, cx| {
                                                        cx.write_to_clipboard(
                                                            ClipboardItem::new_string(
                                                                git_sha_full.to_string(),
                                                            ),
                                                        );
                                                    }),
                                            ),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .child(
                                        div()
                                            .text_color(theme.muted_foreground)
                                            .child("Repository"),
                                    )
                                    .child(
                                        div()
                                            .id("about-github-link")
                                            .flex()
                                            .items_center()
                                            .gap_1p5()
                                            .text_color(theme.primary)
                                            .cursor_pointer()
                                            .hover(|s| s.underline())
                                            .child(fluent_icon(FluentIcon::GitHub, theme.primary))
                                            .child("Anson2251/resume-tailor")
                                            .on_click(|_, _, cx| {
                                                cx.open_url(
                                                    "https://github.com/Anson2251/resume-tailor",
                                                );
                                            }),
                                    ),
                            ),
                    ),
            )
            .footer(
                DialogFooter::new()
                    .child(
                        Button::new("about-licenses")
                            .label("Licenses…")
                            .on_click(|_, window, cx| {
                                window.close_dialog(cx);
                                open_licenses_dialog(window, cx);
                            }),
                    )
                    .child(
                        Button::new("about-copy-version")
                            .label("Copy Version")
                            .on_click(move |_, _, cx| {
                                cx.write_to_clipboard(ClipboardItem::new_string(copy_text.clone()));
                            }),
                    )
                    .child(
                        Button::new("about-close")
                            .primary()
                            .label("OK")
                            .on_click(|_, window, cx| window.close_dialog(cx)),
                    ),
            )
    });
}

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

/// Opens a generic destructive confirmation dialog (e.g. delete job, pulse, or template).
pub fn open_confirm_delete_dialog(
    title: impl Into<SharedString>,
    message: impl Into<SharedString>,
    detail: impl Into<SharedString>,
    confirm_label: impl Into<SharedString>,
    window: &mut Window,
    cx: &mut App,
    on_confirmed: impl Fn(&mut Window, &mut App) + 'static,
) {
    let title: SharedString = title.into();
    let message: SharedString = message.into();
    let detail: SharedString = detail.into();
    let confirm_label: SharedString = confirm_label.into();
    let on_confirmed = Rc::new(on_confirmed);

    let commit: Rc<dyn Fn(&mut Window, &mut App)> = Rc::new(move |window: &mut Window, cx: &mut App| {
        window.close_dialog(cx);
        on_confirmed(window, cx);
    });

    let commit_ok = commit.clone();
    window.open_dialog(cx, move |dialog, _window, cx| {
        let theme = cx.theme().clone();
        let commit_btn = commit_ok.clone();
        let commit_confirm = commit_ok.clone();
        let msg = message.clone();
        let det = detail.clone();
        let confirm_lbl = confirm_label.clone();
        dialog
            .title(title.clone())
            .w(px(420.0))
            .child(
                div()
                    .py_2()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .text_sm()
                    .text_color(theme.foreground)
                    .child(msg)
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(det),
                    ),
            )
            .on_ok(move |_, window, cx| {
                commit_confirm(window, cx);
                true
            })
            .footer(
                DialogFooter::new()
                    .child(
                        Button::new("cancel-confirm-delete")
                            .label("Cancel")
                            .on_click(|_, window, cx| window.close_dialog(cx)),
                    )
                    .child(
                        Button::new("confirm-delete-action")
                            .danger()
                            .label(confirm_lbl)
                            .on_click(move |_, window, cx| commit_btn(window, cx)),
                    ),
            )
    });
}

/// Opens a modal dialog prompting for a new custom section name.
pub fn open_new_custom_section_dialog(
    state: SharedAppState,
    window: &mut Window,
    cx: &mut App,
    on_created: impl Fn(&mut Window, &mut App) + 'static,
) {
    let default_title = {
        let guard = state.lock().unwrap();
        format!("Custom Section {}", guard.workspace.master.custom_sections.len() + 1)
    };
    let input = cx.new(|cx| {
        InputState::new(window, cx).placeholder("e.g. Publications, Awards, Certifications")
    });
    let initial_focus = Cell::new(true);
    let on_created = Rc::new(on_created);

    let commit: Rc<dyn Fn(&mut Window, &mut App)> = Rc::new({
        let input = input.clone();
        let state = state.clone();
        let default_title = default_title.clone();
        let on_created = on_created.clone();
        move |window: &mut Window, cx: &mut App| {
            let raw = input.read(cx).value().trim().to_string();
            let title = if raw.is_empty() {
                default_title.clone()
            } else {
                raw
            };
            {
                let mut guard = state.lock().unwrap();
                let existing: HashSet<String> = guard
                    .workspace
                    .master
                    .custom_sections
                    .iter()
                    .map(|c| c.id.0.clone())
                    .collect();
                let slug = generate_slug_id(&title, &existing);
                let id = if slug.is_empty() {
                    generate_slug_id("custom-section", &existing)
                } else {
                    slug
                };
                let _ = guard.apply_action(Action::AddCustomSection {
                    id: SectionId::custom(id),
                    title,
                });
            }
            window.close_dialog(cx);
            on_created(window, cx);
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
            input.update(cx, |s, cx| s.focus(window, cx));
        }
        let commit_btn = commit_ok.clone();
        let commit_confirm = commit_ok.clone();
        dialog
            .title("New Custom Section")
            .w(px(400.0))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .py_2()
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child("Section name"),
                    )
                    .child(Input::new(&input)),
            )
            .on_ok(move |_, window, cx| {
                commit_confirm(window, cx);
                true
            })
            .footer(
                DialogFooter::new()
                    .child(
                        Button::new("cancel-new-custom-sec")
                            .label("Cancel")
                            .on_click(|_, window, cx| window.close_dialog(cx)),
                    )
                    .child(
                        Button::new("create-new-custom-sec")
                            .primary()
                            .label("Create")
                            .on_click(move |_, window, cx| commit_btn(window, cx)),
                    ),
            )
    });
}

/// Opens a modal dialog to rename a custom section.
pub fn open_rename_custom_section_dialog(
    state: SharedAppState,
    scope: Scope,
    section_id: SectionId,
    current_title: String,
    window: &mut Window,
    cx: &mut App,
    on_renamed: impl Fn(&mut Window, &mut App) + 'static,
) {
    let input = cx.new(|cx| {
        InputState::new(window, cx)
            .default_value(current_title.clone())
            .placeholder("Section name")
    });
    let initial_focus = Cell::new(true);
    let on_renamed = Rc::new(on_renamed);

    let commit: Rc<dyn Fn(&mut Window, &mut App)> = Rc::new({
        let input = input.clone();
        let state = state.clone();
        let scope = scope.clone();
        let section_id = section_id.clone();
        let on_renamed = on_renamed.clone();
        move |window: &mut Window, cx: &mut App| {
            let title = input.read(cx).value().trim().to_string();
            if title.is_empty() {
                return;
            }
            {
                let mut guard = state.lock().unwrap();
                let _ = guard.apply_action(Action::SetSectionSettings {
                    scope: scope.clone(),
                    section_id: section_id.clone(),
                    patch: SectionPatch {
                        title: Some(Some(title)),
                        ..Default::default()
                    },
                });
            }
            window.close_dialog(cx);
            on_renamed(window, cx);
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
            input.update(cx, |s, cx| s.focus(window, cx));
        }
        let commit_btn = commit_ok.clone();
        let commit_confirm = commit_ok.clone();
        dialog
            .title("Rename Custom Section")
            .w(px(400.0))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .py_2()
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child("Section name"),
                    )
                    .child(Input::new(&input)),
            )
            .on_ok(move |_, window, cx| {
                commit_confirm(window, cx);
                true
            })
            .footer(
                DialogFooter::new()
                    .child(
                        Button::new("cancel-rename-custom-sec")
                            .label("Cancel")
                            .on_click(|_, window, cx| window.close_dialog(cx)),
                    )
                    .child(
                        Button::new("save-rename-custom-sec")
                            .primary()
                            .label("Save")
                            .on_click(move |_, window, cx| commit_btn(window, cx)),
                    ),
            )
    });
}

const NEW_ENTRY_VALUE: &str = "__new__";

#[derive(Debug, Clone, PartialEq, Eq)]
struct ReconcileOption {
    value: String,
    label: SharedString,
}

impl ReconcileOption {
    fn new(value: impl Into<String>, label: impl Into<SharedString>) -> Self {
        Self {
            value: value.into(),
            label: label.into(),
        }
    }
}

impl SelectItem for ReconcileOption {
    type Value = String;

    fn title(&self) -> SharedString {
        self.label.clone()
    }

    fn value(&self) -> &Self::Value {
        &self.value
    }

    fn matches(&self, query: &str) -> bool {
        let q = query.trim().to_lowercase();
        if q.is_empty() {
            return true;
        }
        self.label.to_lowercase().contains(&q)
    }
}

fn section_badge_label(section_id: &SectionId) -> String {
    match section_id.as_builtin() {
        Some(BuiltinSection::Experience) => "Experience".into(),
        Some(BuiltinSection::Education) => "Education".into(),
        Some(BuiltinSection::Projects) => "Projects".into(),
        Some(BuiltinSection::Skills) => "Skills".into(),
        Some(BuiltinSection::Summary) => "Summary".into(),
        None => format!("Custom: {}", section_id.as_str()),
    }
}

struct JobImportReconcileBody {
    job_title_line: String,
    exact_count: usize,
    same_heading_count: usize,
    plan: JobImportPlan,
    decisions: Vec<ImportEntryDecision>,
    selects: Vec<Entity<SelectState<SearchableVec<ReconcileOption>>>>,
    _subs: Vec<Subscription>,
    error_msg: Option<String>,
}

impl JobImportReconcileBody {
    fn new(
        archive: &JobArchive,
        plan: JobImportPlan,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let exact_count = plan
            .auto_matched
            .iter()
            .filter(|m| m.kind == AutoMatchKind::Exact)
            .count();
        let same_heading_count = plan
            .auto_matched
            .iter()
            .filter(|m| m.kind == AutoMatchKind::SameHeading)
            .count();
        let job_title_line = if archive.posting.company.is_empty() && archive.posting.role.is_empty()
        {
            archive.handle.clone()
        } else if archive.posting.company.is_empty() {
            format!("{} ({})", archive.posting.role, archive.handle)
        } else if archive.posting.role.is_empty() {
            format!("{} ({})", archive.posting.company, archive.handle)
        } else {
            format!(
                "{} — {} ({})",
                archive.posting.company, archive.posting.role, archive.handle
            )
        };

        let decisions = vec![ImportEntryDecision::NewEntry; plan.unmatched.len()];
        let mut selects = Vec::with_capacity(plan.unmatched.len());
        let mut subs = Vec::with_capacity(plan.unmatched.len());

        for (idx, entry) in plan.unmatched.iter().enumerate() {
            let options = Self::options_for_row(&plan, &decisions, idx);
            let sel = cx.new(|cx| {
                SelectState::new(
                    SearchableVec::new(options),
                    Some(IndexPath::new(0)),
                    window,
                    cx,
                )
                .searchable(true)
            });
            let row_section = entry.section_id.clone();
            let sub = cx.subscribe_in(
                &sel,
                window,
                move |this: &mut Self,
                      _,
                      ev: &SelectEvent<SearchableVec<ReconcileOption>>,
                      window,
                      cx| {
                    let SelectEvent::Confirm(Some(val)) = ev else {
                        return;
                    };
                    this.decisions[idx] = if val == NEW_ENTRY_VALUE {
                        ImportEntryDecision::NewEntry
                    } else {
                        ImportEntryDecision::MatchMaster(val.clone())
                    };
                    this.error_msg = None;
                    this.refresh_section_selects(&row_section, idx, window, cx);
                    cx.notify();
                },
            );
            selects.push(sel);
            subs.push(sub);
        }

        Self {
            job_title_line,
            exact_count,
            same_heading_count,
            plan,
            decisions,
            selects,
            _subs: subs,
            error_msg: None,
        }
    }

    fn options_for_row(
        plan: &JobImportPlan,
        decisions: &[ImportEntryDecision],
        row_idx: usize,
    ) -> Vec<ReconcileOption> {
        let entry = &plan.unmatched[row_idx];
        let mut claimed_by_others: HashSet<&ItemId> = HashSet::new();
        for (other_idx, other_entry) in plan.unmatched.iter().enumerate() {
            if other_idx == row_idx || other_entry.section_id != entry.section_id {
                continue;
            }
            if let ImportEntryDecision::MatchMaster(ref mid) = decisions[other_idx] {
                claimed_by_others.insert(mid);
            }
        }

        let mut opts = vec![ReconcileOption::new(
            NEW_ENTRY_VALUE,
            "New entry (add to master, hidden)",
        )];
        if let Some(cands) = plan.available_master_by_section.get(&entry.section_id) {
            for cand in cands {
                if claimed_by_others.contains(&cand.item_id) {
                    continue;
                }
                let label = if cand.subtitle.is_empty() {
                    cand.heading.clone()
                } else {
                    format!("{} — {}", cand.heading, cand.subtitle)
                };
                opts.push(ReconcileOption::new(cand.item_id.clone(), label));
            }
        }
        opts
    }

    fn refresh_section_selects(
        &mut self,
        section_id: &SectionId,
        changed_idx: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        for other_idx in 0..self.plan.unmatched.len() {
            if other_idx == changed_idx || &self.plan.unmatched[other_idx].section_id != section_id
            {
                continue;
            }
            let opts = Self::options_for_row(&self.plan, &self.decisions, other_idx);
            let current_val = match &self.decisions[other_idx] {
                ImportEntryDecision::NewEntry => NEW_ENTRY_VALUE.to_string(),
                ImportEntryDecision::MatchMaster(id) => id.clone(),
            };
            self.selects[other_idx].update(cx, |sel, cx| {
                sel.set_items(SearchableVec::new(opts), window, cx);
                sel.set_selected_value(&current_val, window, cx);
            });
        }
    }

    fn decisions_map(&self) -> HashMap<(SectionId, String), ImportEntryDecision> {
        self.plan
            .unmatched
            .iter()
            .zip(self.decisions.iter())
            .map(|(entry, dec)| {
                (
                    (entry.section_id.clone(), entry.archive_item_id.clone()),
                    dec.clone(),
                )
            })
            .collect()
    }
}

impl Render for JobImportReconcileBody {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();

        let mut rows = div().flex().flex_col();
        for (idx, entry) in self.plan.unmatched.iter().enumerate() {
            let badge = section_badge_label(&entry.section_id);
            let mut left = div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .min_w_0()
                        .child(
                            div()
                                .flex_shrink_0()
                                .px(px(6.0))
                                .py(px(1.0))
                                .rounded(px(4.0))
                                .bg(theme.muted)
                                .text_xs()
                                .text_color(theme.muted_foreground)
                                .child(badge),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .overflow_hidden()
                                .text_ellipsis()
                                .whitespace_nowrap()
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme.foreground)
                                .child(if entry.heading.is_empty() {
                                    "(Untitled entry)".to_string()
                                } else {
                                    entry.heading.clone()
                                }),
                        ),
                );
            if !entry.subtitle.is_empty() {
                left = left.child(
                    div()
                        .w_full()
                        .min_w_0()
                        .overflow_hidden()
                        .text_ellipsis()
                        .whitespace_nowrap()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(entry.subtitle.clone()),
                );
            }
            if !entry.preview.is_empty() {
                left = left.child(
                    div()
                        .w_full()
                        .min_w_0()
                        .overflow_hidden()
                        .text_ellipsis()
                        .whitespace_nowrap()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(entry.preview.clone()),
                );
            }

            rows = rows.child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .px_3()
                    .py_2()
                    .when(idx > 0, |d| d.border_t_1().border_color(theme.border))
                    .child(left)
                    .child(
                        div()
                            .w(px(280.0))
                            .flex_shrink_0()
                            .child(Select::new(&self.selects[idx]).small()),
                    ),
            );
        }

        let mut root = div()
            .flex()
            .flex_col()
            .gap_3()
            .py_1()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.foreground)
                            .child(self.job_title_line.clone()),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(format!(
                                "Auto-matched: {} exact, {} same heading (as override). {} unmatched entry(ies) need reconciliation.",
                                self.exact_count,
                                self.same_heading_count,
                                self.plan.unmatched.len()
                            )),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .border_1()
                    .border_color(theme.border)
                    .rounded(px(6.0))
                    .overflow_hidden()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_3()
                            .px_3()
                            .py(px(6.0))
                            .bg(theme.muted)
                            .border_b_1()
                            .border_color(theme.border)
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.muted_foreground)
                            .child(div().flex_1().min_w_0().child("Imported Entry"))
                            .child(
                                div()
                                    .w(px(280.0))
                                    .flex_shrink_0()
                                    .child("Match Master Entry / New"),
                            ),
                    )
                    .child(div().max_h(px(360.0)).overflow_y_scrollbar().child(rows)),
            );

        if let Some(err) = &self.error_msg {
            root = root.child(
                div()
                    .text_xs()
                    .text_color(theme.danger)
                    .child(err.clone()),
            );
        }

        root
    }
}

/// Opens a two-column reconciliation modal when an imported job archive contains entries
/// whose headings do not match any entry in the current Master Resume.
#[allow(clippy::too_many_arguments)]
pub fn open_job_import_reconcile_dialog(
    state: SharedAppState,
    archive: JobArchive,
    plan: JobImportPlan,
    target_pulse: String,
    available_resume_templates: HashSet<String>,
    available_letter_templates: HashSet<String>,
    available_fonts: HashSet<String>,
    window: &mut Window,
    cx: &mut App,
    on_imported: impl Fn(JobImportReport, &mut Window, &mut App) + 'static,
) {
    let body = cx.new(|cx| JobImportReconcileBody::new(&archive, plan.clone(), window, cx));
    let on_imported = Rc::new(on_imported);

    let commit: Rc<dyn Fn(&mut Window, &mut App)> = Rc::new({
        let state = state.clone();
        let body = body.clone();
        let archive = archive.clone();
        let plan = plan.clone();
        let target_pulse = target_pulse.clone();
        let available_resume_templates = available_resume_templates.clone();
        let available_letter_templates = available_letter_templates.clone();
        let available_fonts = available_fonts.clone();
        let on_imported = on_imported.clone();
        move |window: &mut Window, cx: &mut App| {
            let decisions = body.read(cx).decisions_map();
            let result = {
                let mut guard = state.lock().unwrap();
                let store = guard.store.clone();
                let res = apply_job_archive_import(
                    &mut guard.workspace,
                    &store,
                    &archive,
                    &plan,
                    &target_pulse,
                    &decisions,
                    &available_resume_templates,
                    &available_letter_templates,
                    &available_fonts,
                );
                if let Ok(ref report) = res {
                    guard.version += 1;
                    let summary = format!(
                        "Imported job {}/{} ({} exact, {} override, {} new)",
                        report.pulse,
                        report.handle,
                        report.exact_matches,
                        report.overridden_matches,
                        report.new_master_entries
                    );
                    guard.activity_log.push(resume_tailor_mcp::ActivityEvent {
                        tool: "import_job_archive".into(),
                        summary,
                        ok: true,
                        arguments: None,
                        error: None,
                    });
                }
                res
            };
            match result {
                Ok(report) => {
                    window.close_dialog(cx);
                    on_imported(report, window, cx);
                }
                Err(e) => {
                    body.update(cx, |b, cx| {
                        b.error_msg = Some(e.to_string());
                        cx.notify();
                    });
                }
            }
        }
    });

    let commit_ok = commit.clone();
    window.open_dialog(cx, move |dialog, _window, _cx| {
        let commit_btn = commit_ok.clone();
        let commit_confirm = commit_ok.clone();
        dialog
            .title("Reconcile Imported Job Entries")
            .w(px(740.0))
            .child(body.clone())
            .on_ok(move |_, window, cx| {
                commit_confirm(window, cx);
                false
            })
            .footer(
                DialogFooter::new()
                    .child(
                        Button::new("cancel-job-import")
                            .label("Cancel")
                            .on_click(|_, window, cx| window.close_dialog(cx)),
                    )
                    .child(
                        Button::new("confirm-job-import")
                            .primary()
                            .label("Import Job")
                            .on_click(move |_, window, cx| commit_btn(window, cx)),
                    ),
            )
    });
}

struct RevealPdfDialogBody {
    filename: String,
    full_path: String,
    page_count: usize,
    file_manager: &'static str,
    dont_ask_again: bool,
}

impl Render for RevealPdfDialogBody {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let checked = self.dont_ask_again;
        let pages_label = if self.page_count == 1 {
            "1 page".to_string()
        } else {
            format!("{} pages", self.page_count)
        };

        div()
            .py_2()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .text_sm()
                    .text_color(theme.foreground)
                    .child(format!(
                        "Saved \"{}\" ({}). Reveal it in {}?",
                        self.filename, pages_label, self.file_manager
                    )),
            )
            .child(
                div()
                    .px_2p5()
                    .py_1p5()
                    .rounded_md()
                    .bg(theme.muted)
                    .text_xs()
                    .font_family(theme.mono_font_family.clone())
                    .text_color(theme.muted_foreground)
                    .overflow_hidden()
                    .child(self.full_path.clone()),
            )
            .child(
                div()
                    .id("reveal-pdf-dont-ask-checkbox")
                    .pt_1()
                    .flex()
                    .items_center()
                    .gap_2()
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.dont_ask_again = !this.dont_ask_again;
                        cx.notify();
                    }))
                    .child(
                        div()
                            .size(px(15.0))
                            .rounded(px(3.0))
                            .border_1()
                            .border_color(if checked { theme.primary } else { theme.input })
                            .bg(if checked {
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
                            .when(checked, |d| d.child("✓")),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme.foreground)
                            .child("Don't ask me next time"),
                    ),
            )
    }
}

/// Handle post-export reveal behavior according to the global app config:
/// - `Always`: reveal immediately in Finder / File Explorer.
/// - `Never`: do nothing.
/// - `Ask`: open a confirmation dialog with a "Don't ask me next time" checkbox.
pub fn handle_pdf_exported(
    path: std::path::PathBuf,
    page_count: usize,
    window: &mut Window,
    cx: &mut App,
) {
    match config::get().reveal_exported_pdf {
        RevealExportedPdf::Always => config::reveal_in_file_manager(&path),
        RevealExportedPdf::Never => {}
        RevealExportedPdf::Ask => open_reveal_exported_pdf_dialog(path, page_count, window, cx),
    }
}

/// Ask whether to reveal an exported PDF in Finder / File Explorer, with a
/// "Don't ask me next time" checkbox persisted to `<app_data_dir>/config.toml`.
pub fn open_reveal_exported_pdf_dialog(
    path: std::path::PathBuf,
    page_count: usize,
    window: &mut Window,
    cx: &mut App,
) {
    let filename = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("document.pdf")
        .to_string();
    let full_path = path.display().to_string();
    let file_manager = config::file_manager_name();

    let body = cx.new(|_| RevealPdfDialogBody {
        filename,
        full_path,
        page_count,
        file_manager,
        dont_ask_again: false,
    });

    let finish_reveal: Rc<dyn Fn(&mut Window, &mut App)> = Rc::new({
        let body = body.clone();
        let path = path.clone();
        move |window: &mut Window, cx: &mut App| {
            let dont_ask = body.read(cx).dont_ask_again;
            if dont_ask {
                let _ = config::update(|c| c.reveal_exported_pdf = RevealExportedPdf::Always);
            }
            window.close_dialog(cx);
            config::reveal_in_file_manager(&path);
        }
    });

    let finish_dismiss: Rc<dyn Fn(&mut Window, &mut App)> = Rc::new({
        let body = body.clone();
        move |window: &mut Window, cx: &mut App| {
            let dont_ask = body.read(cx).dont_ask_again;
            if dont_ask {
                let _ = config::update(|c| c.reveal_exported_pdf = RevealExportedPdf::Never);
            }
            window.close_dialog(cx);
        }
    });

    let reveal_label = format!("Reveal in {file_manager}");
    let reveal_btn = finish_reveal.clone();
    let reveal_ok = finish_reveal.clone();
    let dismiss_btn = finish_dismiss.clone();

    window.open_dialog(cx, move |dialog, _window, _cx| {
        let reveal_btn = reveal_btn.clone();
        let reveal_ok = reveal_ok.clone();
        let dismiss_btn = dismiss_btn.clone();
        let reveal_label = reveal_label.clone();
        dialog
            .title("PDF Exported")
            .w(px(440.0))
            .child(body.clone())
            .on_ok(move |_, window, cx| {
                reveal_ok(window, cx);
                true
            })
            .footer(
                DialogFooter::new()
                    .child(
                        Button::new("dismiss-reveal-pdf")
                            .label("Not Now")
                            .on_click(move |_, window, cx| dismiss_btn(window, cx)),
                    )
                    .child(
                        Button::new("confirm-reveal-pdf")
                            .primary()
                            .label(reveal_label)
                            .on_click(move |_, window, cx| reveal_btn(window, cx)),
                    ),
            )
    });
}

struct RenameFileDialogBody {
    input: Entity<InputState>,
    error_msg: Option<String>,
}

impl Render for RenameFileDialogBody {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        div()
            .py_2()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child("New file name"),
            )
            .child(Input::new(&self.input))
            .when_some(self.error_msg.clone(), |d, err| {
                d.child(div().text_xs().text_color(theme.danger).child(err))
            })
    }
}

/// Modal dialog to rename a file in place within its parent directory.
pub fn open_rename_file_dialog(
    path: std::path::PathBuf,
    window: &mut Window,
    cx: &mut App,
    on_renamed: impl Fn(std::path::PathBuf, &mut Window, &mut App) + 'static,
) {
    let current_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_string();

    let input = cx.new(|cx| {
        let mut st = InputState::new(window, cx).placeholder("file.pdf");
        st.set_value(current_name.clone(), window, cx);
        st
    });
    let body = cx.new(|_| RenameFileDialogBody {
        input: input.clone(),
        error_msg: None,
    });

    let on_renamed = Rc::new(on_renamed);
    let commit: Rc<dyn Fn(&mut Window, &mut App)> = Rc::new({
        let input = input.clone();
        let body = body.clone();
        let path = path.clone();
        let current_name = current_name.clone();
        let on_renamed = on_renamed.clone();
        move |window: &mut Window, cx: &mut App| {
            let raw = input.read(cx).value().trim().to_string();
            let err = if raw.is_empty() {
                Some("File name cannot be empty.".to_string())
            } else if raw.contains('/') || raw.contains('\\') || raw == "." || raw == ".." {
                Some("File name cannot contain path separators.".to_string())
            } else if raw == current_name {
                window.close_dialog(cx);
                return;
            } else {
                let Some(parent) = path.parent() else {
                    return;
                };
                let dest = parent.join(&raw);
                if dest.exists() {
                    Some(format!("A file named \"{raw}\" already exists."))
                } else {
                    match std::fs::rename(&path, &dest) {
                        Ok(()) => {
                            window.close_dialog(cx);
                            on_renamed(dest, window, cx);
                            return;
                        }
                        Err(e) => Some(format!("Rename failed: {e}")),
                    }
                }
            };
            if let Some(msg) = err {
                body.update(cx, |b, cx| {
                    b.error_msg = Some(msg);
                    cx.notify();
                });
            }
        }
    });

    let commit_btn = commit.clone();
    let commit_ok = commit.clone();
    window.open_dialog(cx, move |dialog, _window, _cx| {
        let commit_btn = commit_btn.clone();
        let commit_ok = commit_ok.clone();
        dialog
            .title("Rename File")
            .w(px(400.0))
            .child(body.clone())
            .on_ok(move |_, window, cx| {
                commit_ok(window, cx);
                false
            })
            .footer(
                DialogFooter::new()
                    .child(
                        Button::new("cancel-rename-file")
                            .label("Cancel")
                            .on_click(|_, window, cx| window.close_dialog(cx)),
                    )
                    .child(
                        Button::new("confirm-rename-file")
                            .primary()
                            .label("Rename")
                            .on_click(move |_, window, cx| commit_btn(window, cx)),
                    ),
            )
    });
}

const AGPL_V3_NOTICES: &str = r"Resume Tailor
Copyright (C) 2026 Heyan Zhu and Resume Tailor contributors

This program is free software: you can redistribute it and/or modify
it under the terms of the GNU Affero General Public License as published by
the Free Software Foundation, either version 3 of the License, or
(at your option) any later version.

This program is distributed in the hope that it will be useful,
but WITHOUT ANY WARRANTY; without even the implied warranty of
MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
GNU Affero General Public License for more details.

You should have received a copy of the GNU Affero General Public License
along with this program.  If not, see <https://www.gnu.org/licenses/>.";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LicensesTab {
    AppLicense,
    FontLicenses,
}

struct LicensesDialogBody {
    active_tab: LicensesTab,
    selected_font: usize,
}

impl LicensesDialogBody {
    fn current_text(&self) -> &'static str {
        match self.active_tab {
            LicensesTab::AppLicense => AGPL_V3_NOTICES,
            LicensesTab::FontLicenses => {
                let fonts = resume_tailor_render::bundled_font_licenses();
                fonts
                    .get(self.selected_font)
                    .or_else(|| fonts.first())
                    .map(|f| f.text)
                    .unwrap_or("")
            }
        }
    }
}

impl Render for LicensesDialogBody {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let fonts = resume_tailor_render::bundled_font_licenses();
        let tab = self.active_tab;
        let selected_font = self.selected_font.min(fonts.len().saturating_sub(1));

        let tab_button = |id: &'static str, label: &'static str, target: LicensesTab| {
            let active = tab == target;
            div()
                .id(id)
                .px_3()
                .py_1p5()
                .rounded_md()
                .text_xs()
                .font_weight(if active {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::MEDIUM
                })
                .bg(if active {
                    theme.primary
                } else {
                    theme.muted
                })
                .text_color(if active {
                    theme.primary_foreground
                } else {
                    theme.muted_foreground
                })
                .cursor_pointer()
                .child(label)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.active_tab = target;
                    cx.notify();
                }))
        };

        let mut content = div()
            .py_2()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(tab_button(
                        "licenses-tab-gpl",
                        "License (AGPL-3.0)",
                        LicensesTab::AppLicense,
                    ))
                    .child(tab_button(
                        "licenses-tab-fonts",
                        "Font Licenses",
                        LicensesTab::FontLicenses,
                    )),
            );

        match tab {
            LicensesTab::AppLicense => {
                content = content
                    .child(
                        div()
                            .id("gpl-license-scroll")
                            .h(px(380.0))
                            .w_full()
                            .p_3()
                            .rounded_md()
                            .border_1()
                            .border_color(theme.border)
                            .bg(theme.background)
                            .overflow_y_scrollbar()
                            .child(
                                div()
                                    .text_xs()
                                    .font_family(theme.mono_font_family.clone())
                                    .text_color(theme.foreground)
                                    .child(AGPL_V3_NOTICES),
                            ),
                    );
            }
            LicensesTab::FontLicenses => {
                let current = &fonts[selected_font];
                content = content
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap_1p5()
                            .children(fonts.iter().enumerate().map(|(idx, f)| {
                                let is_sel = idx == selected_font;
                                div()
                                    .id(ElementId::Name(format!("font-lic-tab-{idx}").into()))
                                    .px_2()
                                    .py_1()
                                    .rounded_sm()
                                    .border_1()
                                    .border_color(if is_sel {
                                        theme.primary
                                    } else {
                                        theme.border
                                    })
                                    .bg(if is_sel {
                                        theme.primary.opacity(0.14)
                                    } else {
                                        theme.background
                                    })
                                    .text_xs()
                                    .text_color(if is_sel {
                                        theme.foreground
                                    } else {
                                        theme.muted_foreground
                                    })
                                    .cursor_pointer()
                                    .child(f.family)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.selected_font = idx;
                                        cx.notify();
                                    }))
                            })),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .text_xs()
                            .child(
                                div()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme.foreground)
                                    .child(current.family),
                            )
                            .child(
                                div()
                                    .font_family(theme.mono_font_family.clone())
                                    .text_color(theme.muted_foreground)
                                    .child(current.spdx),
                            ),
                    )
                    .child(
                        div()
                            .id("font-license-scroll")
                            .h(px(320.0))
                            .w_full()
                            .p_3()
                            .rounded_md()
                            .border_1()
                            .border_color(theme.border)
                            .bg(theme.background)
                            .overflow_y_scrollbar()
                            .child(
                                div()
                                    .text_xs()
                                    .font_family(theme.mono_font_family.clone())
                                    .text_color(theme.foreground)
                                    .child(current.text),
                            ),
                    );
            }
        }

        content
    }
}

/// Opens the tabbed Licenses & Legal Notices modal dialog (GNU AGPL v3 + bundled font licenses).
pub fn open_licenses_dialog(window: &mut Window, cx: &mut App) {
    let body = cx.new(|_| LicensesDialogBody {
        active_tab: LicensesTab::AppLicense,
        selected_font: 0,
    });
    let body_copy = body.clone();

    window.open_dialog(cx, move |dialog, _window, _cx| {
        let body_copy = body_copy.clone();
        dialog
            .title("Licenses & Notices")
            .w(px(680.0))
            .child(body.clone())
            .footer(
                DialogFooter::new()
                    .child(
                        Button::new("licenses-copy-text")
                            .label("Copy License Text")
                            .on_click(move |_, _, cx| {
                                let text = body_copy.read(cx).current_text();
                                cx.write_to_clipboard(ClipboardItem::new_string(text.to_string()));
                            }),
                    )
                    .child(
                        Button::new("licenses-close")
                            .primary()
                            .label("Close")
                            .on_click(|_, window, cx| window.close_dialog(cx)),
                    ),
            )
    });
}
