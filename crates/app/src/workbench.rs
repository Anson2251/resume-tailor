use crate::config::{self, SavedTab, WorkspaceSession};
use crate::icons::{fluent_icon, FluentIcon};
use crate::menu::{
    About, CloseWindow, ImportArchive, ImportJobArchive, Licenses, Minimize, NewJob, NewPulse,
    OpenMaster, OpenWorkspace, Search, ShowNotes, ShowPulses, ShowTemplates, ToggleFullScreen,
};
use crate::panels::dialogs::{
    open_about_dialog, open_job_import_reconcile_dialog, open_licenses_dialog,
    open_new_cycle_dialog, open_new_job_dialog,
};
use crate::panels::{
    open_search_dialog, AdditionalMaterialsPanel, CoverLetterPanel, CyclesPanel,
    DocumentEditorPanel, ExplorerAction, ExplorerPanel, HistoryPanel, JdPanel, NotesPanel,
    OutlineJump, OutlinePanel, PdfPreviewPanel, PreviewTarget, SearchDialogBody, TemplatesPanel,
};
use crate::state::{tool_display_name, McpFocusTarget, SharedAppState};
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::dock::{
    BasePanelView, DockArea, DockLayout, DockPlacement, DockSkin, PanelHandle, PanelId, PanelStyle,
};
use gpui_kit::component::list::ListItem;
use gpui_kit::component::popover::Popover;
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::component::{ActiveTheme, Sizable, WindowExt as _};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use resume_tailor_core::{Scope, SearchTarget};
use resume_tailor_mcp::ActivityEvent;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

#[derive(Debug, Clone, PartialEq, Eq)]
enum WorkbenchTab {
    Pulse(String),
    Cycles,
    Notes,
    Templates,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum TabKey {
    Editor(Scope),
    Preview(PreviewTarget),
    Letter { pulse: String, handle: String },
    Additional { pulse: String, handle: String },
    Jd { pulse: String, handle: String },
    History { pulse: String, handle: String },
}

impl TabKey {
    fn to_saved(&self) -> Option<SavedTab> {
        match self {
            TabKey::Editor(scope) => Some(SavedTab::ResumeEditor {
                scope: scope.clone(),
            }),
            TabKey::Preview(PreviewTarget::Resume(scope)) => Some(SavedTab::ResumePreview {
                scope: scope.clone(),
            }),
            TabKey::Preview(PreviewTarget::Letter { pulse, handle }) => {
                Some(SavedTab::LetterPreview {
                    pulse: pulse.clone(),
                    handle: handle.clone(),
                })
            }
            TabKey::Preview(PreviewTarget::Additional { pulse, handle }) => {
                Some(SavedTab::AdditionalPreview {
                    pulse: pulse.clone(),
                    handle: handle.clone(),
                })
            }
            TabKey::Preview(PreviewTarget::PdfFile(path)) => Some(SavedTab::PdfFile {
                path: path.clone(),
            }),
            TabKey::Preview(PreviewTarget::Snapshot { .. }) => None,
            TabKey::Letter { pulse, handle } => Some(SavedTab::LetterEditor {
                pulse: pulse.clone(),
                handle: handle.clone(),
            }),
            TabKey::Additional { pulse, handle } => Some(SavedTab::AdditionalEditor {
                pulse: pulse.clone(),
                handle: handle.clone(),
            }),
            TabKey::Jd { pulse, handle } => Some(SavedTab::Jd {
                pulse: pulse.clone(),
                handle: handle.clone(),
            }),
            TabKey::History { pulse, handle } => Some(SavedTab::History {
                pulse: pulse.clone(),
                handle: handle.clone(),
            }),
        }
    }

    fn from_saved(saved: &SavedTab) -> Self {
        match saved {
            SavedTab::ResumeEditor { scope } => TabKey::Editor(scope.clone()),
            SavedTab::ResumePreview { scope } => {
                TabKey::Preview(PreviewTarget::Resume(scope.clone()))
            }
            SavedTab::LetterEditor { pulse, handle } => TabKey::Letter {
                pulse: pulse.clone(),
                handle: handle.clone(),
            },
            SavedTab::LetterPreview { pulse, handle } => {
                TabKey::Preview(PreviewTarget::Letter {
                    pulse: pulse.clone(),
                    handle: handle.clone(),
                })
            }
            SavedTab::AdditionalEditor { pulse, handle } => TabKey::Additional {
                pulse: pulse.clone(),
                handle: handle.clone(),
            },
            SavedTab::AdditionalPreview { pulse, handle } => {
                TabKey::Preview(PreviewTarget::Additional {
                    pulse: pulse.clone(),
                    handle: handle.clone(),
                })
            }
            SavedTab::Jd { pulse, handle } => TabKey::Jd {
                pulse: pulse.clone(),
                handle: handle.clone(),
            },
            SavedTab::History { pulse, handle } => TabKey::History {
                pulse: pulse.clone(),
                handle: handle.clone(),
            },
            SavedTab::PdfFile { path } => TabKey::Preview(PreviewTarget::PdfFile(path.clone())),
        }
    }

    fn focus_scope(&self) -> Option<Scope> {
        match self {
            TabKey::Editor(s) | TabKey::Preview(PreviewTarget::Resume(s)) => Some(s.clone()),
            TabKey::Letter { pulse, handle }
            | TabKey::Additional { pulse, handle }
            | TabKey::Jd { pulse, handle }
            | TabKey::History { pulse, handle }
            | TabKey::Preview(PreviewTarget::Letter { pulse, handle })
            | TabKey::Preview(PreviewTarget::Additional { pulse, handle })
            | TabKey::Preview(PreviewTarget::Snapshot { pulse, handle, .. }) => Some(Scope::Job {
                pulse: pulse.clone(),
                handle: handle.clone(),
            }),
            TabKey::Preview(PreviewTarget::PdfFile(_)) => None,
        }
    }

    fn is_preview(&self) -> bool {
        matches!(self, TabKey::Preview(_))
    }
}

fn saved_tab_exists(tab: &SavedTab, ws: &resume_tailor_core::Workspace) -> bool {
    let scope_ok = |scope: &Scope| match scope {
        Scope::Master => true,
        Scope::Pulse { pulse } => ws.pulses.contains_key(pulse),
        Scope::Job { pulse, handle } => ws.jobs.contains_key(&(pulse.clone(), handle.clone())),
    };
    match tab {
        SavedTab::ResumeEditor { scope } | SavedTab::ResumePreview { scope } => scope_ok(scope),
        SavedTab::LetterEditor { pulse, handle }
        | SavedTab::LetterPreview { pulse, handle }
        | SavedTab::AdditionalEditor { pulse, handle }
        | SavedTab::AdditionalPreview { pulse, handle }
        | SavedTab::Jd { pulse, handle }
        | SavedTab::History { pulse, handle } => {
            ws.jobs.contains_key(&(pulse.clone(), handle.clone()))
        }
        SavedTab::PdfFile { path } => path.is_file(),
    }
}

/// Root VS Code / IDE-style workbench window hosting the leftmost tab rail
/// (one tab per Cycle/Pulse + Cycles CRUD + Notes + Templates), the `DockArea` workbench,
/// full-window Cycles/Notes/Templates views, and embedded `IpcServer`.
pub struct WorkbenchView {
    focus_handle: FocusHandle,
    state: SharedAppState,
    active_tab: WorkbenchTab,
    dock_area: Entity<DockArea>,
    open_tabs: HashMap<TabKey, PanelId>,
    tab_order: Vec<TabKey>,
    last_focused_tab: Option<TabKey>,
    editor_entities: HashMap<Scope, WeakEntity<DocumentEditorPanel>>,
    preview_entities: HashMap<PreviewTarget, WeakEntity<PdfPreviewPanel>>,
    explorer: Entity<ExplorerPanel>,
    outline: Entity<OutlinePanel>,
    cycles_panel: Entity<CyclesPanel>,
    notes_panel: Entity<NotesPanel>,
    templates_panel: Entity<TemplatesPanel>,
    _dock_skin: Rc<DockSkin>,
    _focus_subs: Vec<Subscription>,
    mcp_connected: bool,
    http_display: Option<String>,
    workspace_dir: PathBuf,
    workspace_display: String,
    last_seen_version: u64,
    last_seen_mcp_seq: u64,
    last_mcp_active: bool,
    follow_llm: bool,
    last_followed_seq: u64,
    search_dialog: Option<WeakEntity<SearchDialogBody>>,
    last_search_query: String,
}

impl WorkbenchView {
    pub fn new(
        state: SharedAppState,
        workspace_dir: PathBuf,
        mcp_connected: bool,
        http_display: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let (dock_area, dock_skin) = DockSkin::dock_area("resume-tailor-dock", Some(1), window, cx);
        dock_skin.set_panel_style(PanelStyle::TabBar, cx);
        dock_skin.set_close_button_visible(true, cx);

        let saved_session = config::get_workspace_session(&workspace_dir);

        let (initial_pulse, restored_tabs, restored_active_tab) = {
            let guard = state.lock().unwrap();
            let ws = &guard.workspace;
            let pulse = saved_session
                .active_pulse
                .as_ref()
                .filter(|p| ws.pulses.contains_key(*p))
                .cloned()
                .or_else(|| ws.pulses.keys().next().cloned());

            let mut seen = HashSet::new();
            let mut valid_tabs: Vec<TabKey> = Vec::new();
            for st in &saved_session.open_tabs {
                if saved_tab_exists(st, ws) {
                    let key = TabKey::from_saved(st);
                    if seen.insert(key.clone()) {
                        valid_tabs.push(key);
                    }
                }
            }
            let active = saved_session
                .active_tab
                .as_ref()
                .filter(|st| saved_tab_exists(st, ws))
                .map(TabKey::from_saved)
                .filter(|k| seen.contains(k));
            (pulse, valid_tabs, active)
        };

        let weak_self_explorer = cx.entity().downgrade();
        let explorer = cx.new(|cx| {
            ExplorerPanel::new(
                state.clone(),
                initial_pulse.clone(),
                move |action, window, cx| {
                    let _ = weak_self_explorer.update(cx, |this, cx| {
                        this.handle_explorer_action(action, window, cx);
                    });
                },
                window,
                cx,
            )
        });

        let weak_self_cycles = cx.entity().downgrade();
        let cycles_panel = cx.new(|cx| {
            CyclesPanel::new(
                state.clone(),
                move |action, window, cx| {
                    let _ = weak_self_cycles.update(cx, |this, cx| {
                        this.handle_explorer_action(action, window, cx);
                    });
                },
                window,
                cx,
            )
        });

        let notes_panel = cx.new(|cx| NotesPanel::new(state.clone(), window, cx));
        let templates_panel = cx.new(|cx| TemplatesPanel::new(state.clone(), window, cx));

        // Initial bi-panel workbench layout:
        // Left dock = Jobs (Master Resume + jobs in active cycle)
        // Center = Restored open tabs (or default Master + first job | Live Typst PDF Preview)
        let initial_job_scope = {
            let guard = state.lock().unwrap();
            let newest_in = |pulse_filter: Option<&str>| {
                guard
                    .workspace
                    .jobs
                    .iter()
                    .filter(|((p, _), _)| pulse_filter.is_none_or(|ap| p == ap))
                    .max_by(|((_, h1), j1), ((_, h2), j2)| {
                        j1.sort_timestamp()
                            .cmp(&j2.sort_timestamp())
                            .then_with(|| h2.cmp(h1))
                    })
                    .map(|((p, h), _)| Scope::Job {
                        pulse: p.clone(),
                        handle: h.clone(),
                    })
            };
            initial_pulse
                .as_deref()
                .and_then(|ap| newest_in(Some(ap)))
                .or_else(|| newest_in(None))
                .unwrap_or(Scope::Master)
        };

        let tabs_to_open: Vec<TabKey> = if !restored_tabs.is_empty() {
            restored_tabs
        } else {
            let mut defaults = vec![TabKey::Editor(Scope::Master)];
            if initial_job_scope != Scope::Master {
                defaults.push(TabKey::Editor(initial_job_scope.clone()));
            }
            defaults.push(TabKey::Preview(PreviewTarget::Resume(
                initial_job_scope.clone(),
            )));
            defaults
        };

        let initial_focus_scope = restored_active_tab
            .as_ref()
            .and_then(TabKey::focus_scope)
            .or_else(|| tabs_to_open.iter().find_map(TabKey::focus_scope))
            .unwrap_or_else(|| initial_job_scope.clone());

        if let Scope::Job {
            ref pulse,
            ref handle,
        } = initial_focus_scope
        {
            explorer.update(cx, |e, cx| {
                e.set_active_job(Some((pulse.clone(), handle.clone())), cx);
            });
        }

        let weak_self_outline = cx.entity().downgrade();
        let outline = cx.new(|cx| {
            OutlinePanel::new(
                state.clone(),
                initial_focus_scope.clone(),
                move |jump, window, cx| {
                    let _ = weak_self_outline.update(cx, |this, cx| {
                        this.handle_outline_jump(jump, window, cx);
                    });
                },
                cx,
            )
        });

        let left_layout = DockLayout::tabs()
            .panel_view(Arc::new(PanelHandle::new(explorer.clone())), cx)
            .panel_view(Arc::new(PanelHandle::new(outline.clone())), cx);

        let mut focus_subs: Vec<Subscription> = Vec::new();
        let mut open_tabs = HashMap::new();
        let mut tab_order: Vec<TabKey> = Vec::new();
        let mut editor_entities: HashMap<Scope, WeakEntity<DocumentEditorPanel>> = HashMap::new();
        let mut preview_entities: HashMap<PreviewTarget, WeakEntity<PdfPreviewPanel>> =
            HashMap::new();
        let mut left_panels: Vec<Arc<dyn BasePanelView>> = Vec::new();
        let mut right_panels: Vec<Arc<dyn BasePanelView>> = Vec::new();

        for key in tabs_to_open {
            let key_for_focus = key.clone();
            let focus_scope = key.focus_scope();
            let st = state.clone();
            let (panel_id, panel_handle, fh): (PanelId, Arc<dyn BasePanelView>, FocusHandle) =
                match key.clone() {
                    TabKey::Editor(scope) => {
                        let weak_prev = cx.entity().downgrade();
                        let panel = cx.new(|cx| {
                            DocumentEditorPanel::new(st, scope.clone(), window, cx)
                                .with_on_open_preview(move |target, window, cx| {
                                    let _ = weak_prev.update(cx, |this, cx| {
                                        this.handle_explorer_action(
                                            ExplorerAction::OpenPreview(target),
                                            window,
                                            cx,
                                        );
                                    });
                                })
                        });
                        editor_entities.insert(scope, panel.downgrade());
                        let fh = Focusable::focus_handle(&panel, cx);
                        (
                            PanelId::from(panel.entity_id()),
                            Arc::new(PanelHandle::new(panel)),
                            fh,
                        )
                    }
                    TabKey::Preview(target) => {
                        let panel = cx.new(|cx| {
                            PdfPreviewPanel::new(st, target.clone(), window, cx)
                        });
                        preview_entities.insert(target, panel.downgrade());
                        let fh = Focusable::focus_handle(&panel, cx);
                        (
                            PanelId::from(panel.entity_id()),
                            Arc::new(PanelHandle::new(panel)),
                            fh,
                        )
                    }
                    TabKey::Letter { pulse, handle } => {
                        let weak_prev = cx.entity().downgrade();
                        let panel = cx.new(|cx| {
                            CoverLetterPanel::new(st, pulse, handle, window, cx)
                                .with_on_open_preview(move |target, window, cx| {
                                    let _ = weak_prev.update(cx, |this, cx| {
                                        this.handle_explorer_action(
                                            ExplorerAction::OpenPreview(target),
                                            window,
                                            cx,
                                        );
                                    });
                                })
                        });
                        let fh = Focusable::focus_handle(&panel, cx);
                        (
                            PanelId::from(panel.entity_id()),
                            Arc::new(PanelHandle::new(panel)),
                            fh,
                        )
                    }
                    TabKey::Additional { pulse, handle } => {
                        let weak_prev = cx.entity().downgrade();
                        let panel = cx.new(|cx| {
                            AdditionalMaterialsPanel::new(st, pulse, handle, window, cx)
                                .with_on_open_preview(move |target, window, cx| {
                                    let _ = weak_prev.update(cx, |this, cx| {
                                        this.handle_explorer_action(
                                            ExplorerAction::OpenPreview(target),
                                            window,
                                            cx,
                                        );
                                    });
                                })
                        });
                        let fh = Focusable::focus_handle(&panel, cx);
                        (
                            PanelId::from(panel.entity_id()),
                            Arc::new(PanelHandle::new(panel)),
                            fh,
                        )
                    }
                    TabKey::Jd { pulse, handle } => {
                        let panel = cx.new(|cx| JdPanel::new(st, pulse, handle, window, cx));
                        let fh = Focusable::focus_handle(&panel, cx);
                        (
                            PanelId::from(panel.entity_id()),
                            Arc::new(PanelHandle::new(panel)),
                            fh,
                        )
                    }
                    TabKey::History { pulse, handle } => {
                        let weak_self = cx.entity().downgrade();
                        let panel = cx.new(|cx| {
                            HistoryPanel::new(
                                st,
                                pulse,
                                handle,
                                move |target, window, cx| {
                                    let _ = weak_self.update(cx, |this, cx| {
                                        this.handle_explorer_action(
                                            ExplorerAction::OpenPreview(target),
                                            window,
                                            cx,
                                        );
                                    });
                                },
                                cx,
                            )
                        });
                        let fh = Focusable::focus_handle(&panel, cx);
                        (
                            PanelId::from(panel.entity_id()),
                            Arc::new(PanelHandle::new(panel)),
                            fh,
                        )
                    }
                };

            focus_subs.push(cx.on_focus_in(&fh, window, move |this, _, cx| {
                this.last_focused_tab = Some(key_for_focus.clone());
                if let Some(ref sc) = focus_scope {
                    this.set_outline_scope(sc.clone(), cx);
                }
            }));

            open_tabs.insert(key.clone(), panel_id);
            tab_order.push(key.clone());
            if key.is_preview() {
                right_panels.push(panel_handle);
            } else {
                left_panels.push(panel_handle);
            }
        }

        let center_layout = match (left_panels.is_empty(), right_panels.is_empty()) {
            (false, false) => {
                let mut left_tabs = DockLayout::tabs();
                for p in left_panels {
                    left_tabs = left_tabs.panel_view(p, cx);
                }
                let mut right_tabs = DockLayout::tabs();
                for p in right_panels {
                    right_tabs = right_tabs.panel_view(p, cx);
                }
                DockLayout::h_split()
                    .child(left_tabs, None)
                    .child(right_tabs, None)
            }
            (false, true) => {
                let mut left_tabs = DockLayout::tabs();
                for p in left_panels {
                    left_tabs = left_tabs.panel_view(p, cx);
                }
                left_tabs
            }
            (true, false) => {
                let mut right_tabs = DockLayout::tabs();
                for p in right_panels {
                    right_tabs = right_tabs.panel_view(p, cx);
                }
                right_tabs
            }
            (true, true) => DockLayout::tabs(),
        };

        let restore_select_id = restored_active_tab
            .as_ref()
            .and_then(|k| open_tabs.get(k).copied());

        dock_area.update(cx, |area, cx| {
            area.set_dock(DockPlacement::Left, left_layout, window, cx);
            area.set_dock_size(DockPlacement::Left, px(260.0), window, cx);
            area.set_center(center_layout, window, cx);
            if let Some(pid) = restore_select_id {
                area.select_panel(pid, window, cx);
            }
        });

        // Save open tabs and active pulse whenever the window closes or the app quits.
        let weak_close = cx.entity().downgrade();
        window.on_window_should_close(cx, move |_, cx| {
            let _ = weak_close.update(cx, |this, cx| {
                this.save_session(cx);
            });
            true
        });
        focus_subs.push(cx.on_app_quit(|this, cx| {
            this.save_session(cx);
            async {}
        }));

        // Lightweight background poll so external `resume-tailor mcp` tool calls refresh GPUI live.
        let state_poll = state.clone();
        cx.spawn(async move |this, cx| loop {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(250))
                .await;
            let (ver, mcp_seq, mcp_active) = {
                let guard = state_poll.lock().unwrap();
                let seq = guard.mcp_status.as_ref().map_or(0, |s| s.seq);
                let active = guard.mcp_status.as_ref().is_some_and(|s| s.is_active());
                (guard.version, seq, active)
            };
            let alive = this.update(cx, |view, cx| {
                if view.last_seen_version != ver
                    || view.last_seen_mcp_seq != mcp_seq
                    || view.last_mcp_active != mcp_active
                {
                    let version_changed = view.last_seen_version != ver;
                    view.last_seen_version = ver;
                    view.last_seen_mcp_seq = mcp_seq;
                    view.last_mcp_active = mcp_active;
                    if version_changed {
                        for weak in view.editor_entities.values() {
                            let _ = weak.update(cx, |_, cx| cx.notify());
                        }
                        for weak in view.preview_entities.values() {
                            let _ = weak.update(cx, |_, cx| cx.notify());
                        }
                        view.outline.update(cx, |_, cx| cx.notify());
                    }
                    cx.notify();
                }
            });
            if alive.is_err() {
                break;
            }
        })
        .detach();

        let active_tab = initial_pulse
            .map(WorkbenchTab::Pulse)
            .unwrap_or(WorkbenchTab::Notes);

        let focus_handle = cx.focus_handle();
        focus_handle.focus(window, cx);

        let last_focused_tab = restored_active_tab.or_else(|| tab_order.first().cloned());

        Self {
            focus_handle,
            state,
            active_tab,
            dock_area,
            open_tabs,
            tab_order,
            last_focused_tab,
            editor_entities,
            preview_entities,
            explorer,
            outline,
            cycles_panel,
            notes_panel,
            templates_panel,
            _dock_skin: dock_skin,
            _focus_subs: focus_subs,
            mcp_connected,
            http_display,
            workspace_display: workspace_dir.display().to_string(),
            workspace_dir,
            last_seen_version: 1,
            last_seen_mcp_seq: 0,
            last_mcp_active: false,
            follow_llm: false,
            last_followed_seq: 0,
            search_dialog: None,
            last_search_query: String::new(),
        }
    }

    fn save_session(&mut self, cx: &App) {
        let dock = self.dock_area.read(cx);
        let mut live_keys: Vec<TabKey> = Vec::new();
        let mut saved_tabs: Vec<SavedTab> = Vec::new();
        for key in &self.tab_order {
            if let Some(&pid) = self.open_tabs.get(key) {
                if dock.panel(pid).is_some() {
                    live_keys.push(key.clone());
                    if let Some(st) = key.to_saved() {
                        saved_tabs.push(st);
                    }
                }
            }
        }
        self.tab_order = live_keys;
        self.open_tabs.retain(|_, pid| dock.panel(*pid).is_some());

        let active_pulse = match &self.active_tab {
            WorkbenchTab::Pulse(p) => Some(p.clone()),
            _ => self.explorer.read(cx).active_pulse().map(ToString::to_string),
        };
        let active_tab = self
            .last_focused_tab
            .as_ref()
            .filter(|k| self.open_tabs.contains_key(*k))
            .and_then(TabKey::to_saved);

        let _ = config::save_workspace_session(
            &self.workspace_dir,
            WorkspaceSession {
                active_pulse,
                open_tabs: saved_tabs,
                active_tab,
            },
        );
    }

    fn select_pulse(&mut self, pulse: String, cx: &mut Context<Self>) {
        self.active_tab = WorkbenchTab::Pulse(pulse.clone());
        let explorer = self.explorer.clone();
        cx.defer(move |cx| {
            explorer.update(cx, |exp, cx| {
                exp.set_active_pulse(Some(pulse), cx);
            });
        });
        cx.notify();
    }

    fn trigger_open_workspace(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Select Resume Tailor workspace folder".into()),
        });
        let state = self.state.clone();
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = rx.await else {
                return;
            };
            let Some(dir) = paths.into_iter().next() else {
                return;
            };
            let dir_display = dir.display().to_string();
            let dir_for_session = dir.clone();
            let store = resume_tailor_store::WorkspaceStore::new(dir);
            let loaded = cx
                .background_executor()
                .spawn(async move { store.init().map(|(_, ws)| (store, ws)) })
                .await;

            let _ = this.update(cx, |view, cx| {
                match loaded {
                    Ok((store, ws)) => {
                        view.save_session(cx);
                        let saved = config::get_workspace_session(&dir_for_session);
                        let first_pulse = saved
                            .active_pulse
                            .filter(|p| ws.pulses.contains_key(p))
                            .or_else(|| ws.pulses.keys().next().cloned());
                        {
                            let mut guard = state.lock().unwrap();
                            guard.store = store;
                            guard.workspace = ws;
                            guard.version += 1;
                            guard.activity_log.push(resume_tailor_mcp::ActivityEvent {
                                tool: "open_workspace".into(),
                                summary: format!("Opened workspace: {dir_display}"),
                                ok: true,
                                arguments: None,
                                error: None,
                            });
                        }
                        view.workspace_dir = dir_for_session;
                        view.workspace_display = dir_display;
                        if let Some(p) = first_pulse {
                            view.select_pulse(p, cx);
                        } else {
                            view.active_tab = WorkbenchTab::Cycles;
                        }
                    }
                    Err(e) => {
                        let mut guard = state.lock().unwrap();
                        guard.activity_log.push(resume_tailor_mcp::ActivityEvent {
                            tool: "open_workspace".into(),
                            summary: "Open workspace".into(),
                            ok: false,
                            arguments: None,
                            error: Some(e.to_string()),
                        });
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn trigger_import_archive(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Import Resume Tailor archive (.zip, .json, or .rtjob.json)".into()),
        });
        let state = self.state.clone();
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = rx.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };

            let is_job_archive = cx
                .background_executor()
                .spawn({
                    let p = path.clone();
                    async move {
                        std::fs::read(&p)
                            .map(|b| resume_tailor_store::is_job_archive_bytes(&b))
                            .unwrap_or(false)
                    }
                })
                .await;

            if is_job_archive {
                let _ = this.update_in(cx, |view, window, cx| {
                    view.import_job_archive_from_path(path, window, cx);
                });
                return;
            }

            let store = {
                let guard = state.lock().unwrap();
                guard.store.clone()
            };
            let res = cx
                .background_executor()
                .spawn(async move {
                    resume_tailor_store::import_legacy_archive_into_store(&path, &store, "Imported")
                })
                .await;

            let _ = this.update(cx, |view, cx| {
                match res {
                    Ok((ws, report)) => {
                        let summary = format!(
                            "Imported {} jobs, {} notes, {} PDFs into {}",
                            report.job_count,
                            report.note_count,
                            report.attachment_count,
                            report.pulse_name
                        );
                        {
                            let mut guard = view.state.lock().unwrap();
                            guard.workspace = ws;
                            guard.version += 1;
                            guard.activity_log.push(resume_tailor_mcp::ActivityEvent {
                                tool: "import".into(),
                                summary,
                                ok: true,
                                arguments: None,
                                error: None,
                            });
                        }
                        view.select_pulse(report.pulse_name, cx);
                    }
                    Err(e) => {
                        let mut guard = view.state.lock().unwrap();
                        guard.activity_log.push(resume_tailor_mcp::ActivityEvent {
                            tool: "import".into(),
                            summary: "Import archive".into(),
                            ok: false,
                            arguments: None,
                            error: Some(e.to_string()),
                        });
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn trigger_import_job_archive(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Import Job Archive (.rtjob.json)".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = rx.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            let _ = this.update_in(cx, |view, window, cx| {
                view.import_job_archive_from_path(path, window, cx);
            });
        })
        .detach();
    }

    fn import_job_archive_from_path(
        &mut self,
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let state = self.state.clone();
        let selected_pulse = match &self.active_tab {
            WorkbenchTab::Pulse(name) => Some(name.clone()),
            _ => None,
        };
        cx.spawn_in(window, async move |this, cx| {
            let parsed = cx
                .background_executor()
                .spawn(async move { resume_tailor_store::read_job_archive(&path) })
                .await;

            let archive = match parsed {
                Ok(a) => a,
                Err(e) => {
                    let _ = this.update(cx, |view, cx| {
                        let mut guard = view.state.lock().unwrap();
                        guard.activity_log.push(resume_tailor_mcp::ActivityEvent {
                            tool: "import_job_archive".into(),
                            summary: "Import job archive".into(),
                            ok: false,
                            arguments: None,
                            error: Some(e.to_string()),
                        });
                        cx.notify();
                    });
                    return;
                }
            };

            let _ = this.update_in(cx, |view, window, cx| {
                let target_pulse = selected_pulse
                    .clone()
                    .filter(|p| !p.trim().is_empty())
                    .or_else(|| {
                        if !archive.pulse_hint.trim().is_empty() {
                            Some(archive.pulse_hint.clone())
                        } else {
                            None
                        }
                    })
                    .unwrap_or_else(|| "Imported".to_string());

                let (plan, avail_resume_tpls, avail_letter_tpls) = {
                    let guard = state.lock().unwrap();
                    let plan = resume_tailor_store::plan_job_archive_import(
                        &guard.workspace.master,
                        &archive,
                    );
                    let mut r_tpls: HashSet<String> = resume_tailor_render::list_builtin_templates(
                        resume_tailor_store::TemplateKind::Resume,
                    )
                    .into_iter()
                    .map(|t| t.id)
                    .collect();
                    let mut l_tpls: HashSet<String> = resume_tailor_render::list_builtin_templates(
                        resume_tailor_store::TemplateKind::Letter,
                    )
                    .into_iter()
                    .map(|t| t.id)
                    .collect();
                    if let Ok(user_tpls) = guard.template_store.list() {
                        for t in user_tpls {
                            match t.kind {
                                resume_tailor_store::TemplateKind::Resume => {
                                    r_tpls.insert(t.id);
                                }
                                resume_tailor_store::TemplateKind::Letter => {
                                    l_tpls.insert(t.id);
                                }
                                resume_tailor_store::TemplateKind::Additional => {}
                            }
                        }
                    }
                    (plan, r_tpls, l_tpls)
                };
                let avail_fonts = resume_tailor_render::bundled_font_families();

                if plan.unmatched.is_empty() {
                    let empty_decisions = HashMap::new();
                    let res = {
                        let mut guard = state.lock().unwrap();
                        let store = guard.store.clone();
                        let res = resume_tailor_store::apply_job_archive_import(
                            &mut guard.workspace,
                            &store,
                            &archive,
                            &plan,
                            &target_pulse,
                            &empty_decisions,
                            &avail_resume_tpls,
                            &avail_letter_tpls,
                            &avail_fonts,
                        );
                        match &res {
                            Ok(report) => {
                                guard.version += 1;
                                guard.activity_log.push(resume_tailor_mcp::ActivityEvent {
                                    tool: "import_job_archive".into(),
                                    summary: format!(
                                        "Imported job {}/{} ({} exact, {} override)",
                                        report.pulse,
                                        report.handle,
                                        report.exact_matches,
                                        report.overridden_matches
                                    ),
                                    ok: true,
                                    arguments: None,
                                    error: None,
                                });
                            }
                            Err(e) => {
                                guard.activity_log.push(resume_tailor_mcp::ActivityEvent {
                                    tool: "import_job_archive".into(),
                                    summary: "Import job archive".into(),
                                    ok: false,
                                    arguments: None,
                                    error: Some(e.to_string()),
                                });
                            }
                        }
                        res
                    };
                    if let Ok(report) = res {
                        view.select_pulse(report.pulse.clone(), cx);
                        view.handle_explorer_action(
                            ExplorerAction::OpenEditor(Scope::Job {
                                pulse: report.pulse,
                                handle: report.handle,
                            }),
                            window,
                            cx,
                        );
                    }
                    cx.notify();
                } else {
                    let weak_self = cx.entity().downgrade();
                    open_job_import_reconcile_dialog(
                        state.clone(),
                        archive,
                        plan,
                        target_pulse,
                        avail_resume_tpls,
                        avail_letter_tpls,
                        avail_fonts,
                        window,
                        cx,
                        move |report, window, cx| {
                            let _ = weak_self.update(cx, |view, cx| {
                                view.select_pulse(report.pulse.clone(), cx);
                                view.handle_explorer_action(
                                    ExplorerAction::OpenEditor(Scope::Job {
                                        pulse: report.pulse,
                                        handle: report.handle,
                                    }),
                                    window,
                                    cx,
                                );
                                cx.notify();
                            });
                        },
                    );
                }
            });
        })
        .detach();
    }

    fn open_or_focus_tab(
        &mut self,
        key: TabKey,
        window: &mut Window,
        cx: &mut Context<Self>,
        build: impl FnOnce(&mut Window, &mut Context<Self>) -> (PanelId, Arc<dyn BasePanelView>),
    ) {
        if let Some(&panel_id) = self.open_tabs.get(&key) {
            if let Some(existing) = self.dock_area.read(cx).panel(panel_id).cloned() {
                self.last_focused_tab = Some(key);
                self.dock_area.update(cx, |area, cx| {
                    area.select_panel(panel_id, window, cx);
                });
                existing.focus_handle(cx).focus(window, cx);
                cx.notify();
                return;
            }
            self.open_tabs.remove(&key);
            self.tab_order.retain(|k| k != &key);
        }

        let (panel_id, handle) = build(window, cx);
        self.open_tabs.insert(key.clone(), panel_id);
        if !self.tab_order.contains(&key) {
            self.tab_order.push(key.clone());
        }
        self.last_focused_tab = Some(key);
        self.dock_area.update(cx, |area, cx| {
            area.add_panel_view(handle, DockPlacement::Center, None, window, cx);
        });
        cx.notify();
    }

    fn handle_explorer_action(
        &mut self,
        action: ExplorerAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let st = self.state.clone();
        match action {
            ExplorerAction::OpenEditor(scope) => {
                if let Scope::Job { ref pulse, .. } = scope {
                    self.select_pulse(pulse.clone(), cx);
                }
                self.set_outline_scope(scope.clone(), cx);
                let mut created_weak: Option<WeakEntity<DocumentEditorPanel>> = None;
                let mut created_focus: Option<FocusHandle> = None;
                let scope_for_map = scope.clone();
                let weak_self_ed_prev = cx.entity().downgrade();
                self.open_or_focus_tab(TabKey::Editor(scope.clone()), window, cx, |window, cx| {
                    let panel = cx.new(|cx| {
                        DocumentEditorPanel::new(st, scope, window, cx).with_on_open_preview(
                            move |target, window, cx| {
                                let _ = weak_self_ed_prev.update(cx, |this, cx| {
                                    this.handle_explorer_action(
                                        ExplorerAction::OpenPreview(target),
                                        window,
                                        cx,
                                    );
                                });
                            },
                        )
                    });
                    created_weak = Some(panel.downgrade());
                    created_focus = Some(Focusable::focus_handle(&panel, cx));
                    (PanelId::from(panel.entity_id()), Arc::new(PanelHandle::new(panel)))
                });
                if let Some(weak) = created_weak {
                    self.editor_entities.insert(scope_for_map.clone(), weak);
                }
                if let Some(fh) = created_focus {
                    let key_for_focus = TabKey::Editor(scope_for_map.clone());
                    self._focus_subs.push(cx.on_focus_in(
                        &fh,
                        window,
                        move |this, _, cx| {
                            this.last_focused_tab = Some(key_for_focus.clone());
                            this.set_outline_scope(scope_for_map.clone(), cx);
                        },
                    ));
                }
            }
            ExplorerAction::OpenPreview(target) => {
                let target_for_map = target.clone();
                let focus_scope = match &target {
                    PreviewTarget::Resume(s) => Some(s.clone()),
                    PreviewTarget::Letter { pulse, handle }
                    | PreviewTarget::Additional { pulse, handle }
                    | PreviewTarget::Snapshot { pulse, handle, .. } => Some(Scope::Job {
                        pulse: pulse.clone(),
                        handle: handle.clone(),
                    }),
                    PreviewTarget::PdfFile(_) => None,
                };
                if let Some(ref s) = focus_scope {
                    self.set_outline_scope(s.clone(), cx);
                }
                let mut created_weak: Option<WeakEntity<PdfPreviewPanel>> = None;
                let mut created_focus: Option<FocusHandle> = None;
                self.open_or_focus_tab(TabKey::Preview(target.clone()), window, cx, |window, cx| {
                    let panel = cx.new(|cx| PdfPreviewPanel::new(st, target, window, cx));
                    created_weak = Some(panel.downgrade());
                    created_focus = Some(Focusable::focus_handle(&panel, cx));
                    (PanelId::from(panel.entity_id()), Arc::new(PanelHandle::new(panel)))
                });
                if let Some(weak) = created_weak {
                    self.preview_entities.insert(target_for_map.clone(), weak);
                }
                if let Some(fh) = created_focus {
                    let key_for_focus = TabKey::Preview(target_for_map);
                    self._focus_subs.push(cx.on_focus_in(
                        &fh,
                        window,
                        move |this, _, cx| {
                            this.last_focused_tab = Some(key_for_focus.clone());
                            if let Some(ref sc) = focus_scope {
                                this.set_outline_scope(sc.clone(), cx);
                            }
                        },
                    ));
                }
            }
            ExplorerAction::OpenLetter {
                pulse,
                handle: job_handle,
            } => {
                self.select_pulse(pulse.clone(), cx);
                let focus_scope = Scope::Job {
                    pulse: pulse.clone(),
                    handle: job_handle.clone(),
                };
                self.set_outline_scope(focus_scope.clone(), cx);
                let key = TabKey::Letter {
                    pulse: pulse.clone(),
                    handle: job_handle.clone(),
                };
                let key_for_focus = key.clone();
                let mut created_focus: Option<FocusHandle> = None;
                let weak_self_let_prev = cx.entity().downgrade();
                self.open_or_focus_tab(key, window, cx, |window, cx| {
                    let panel = cx.new(|cx| {
                        CoverLetterPanel::new(st, pulse, job_handle, window, cx)
                            .with_on_open_preview(move |target, window, cx| {
                                let _ = weak_self_let_prev.update(cx, |this, cx| {
                                    this.handle_explorer_action(
                                        ExplorerAction::OpenPreview(target),
                                        window,
                                        cx,
                                    );
                                });
                            })
                    });
                    created_focus = Some(Focusable::focus_handle(&panel, cx));
                    (PanelId::from(panel.entity_id()), Arc::new(PanelHandle::new(panel)))
                });
                if let Some(fh) = created_focus {
                    self._focus_subs.push(cx.on_focus_in(
                        &fh,
                        window,
                        move |this, _, cx| {
                            this.last_focused_tab = Some(key_for_focus.clone());
                            this.set_outline_scope(focus_scope.clone(), cx);
                        },
                    ));
                }
            }
            ExplorerAction::OpenAdditional {
                pulse,
                handle: job_handle,
            } => {
                self.select_pulse(pulse.clone(), cx);
                let focus_scope = Scope::Job {
                    pulse: pulse.clone(),
                    handle: job_handle.clone(),
                };
                self.set_outline_scope(focus_scope.clone(), cx);
                let key = TabKey::Additional {
                    pulse: pulse.clone(),
                    handle: job_handle.clone(),
                };
                let key_for_focus = key.clone();
                let mut created_focus: Option<FocusHandle> = None;
                let weak_self_add_prev = cx.entity().downgrade();
                self.open_or_focus_tab(key, window, cx, |window, cx| {
                    let panel = cx.new(|cx| {
                        AdditionalMaterialsPanel::new(st, pulse, job_handle, window, cx)
                            .with_on_open_preview(move |target, window, cx| {
                                let _ = weak_self_add_prev.update(cx, |this, cx| {
                                    this.handle_explorer_action(
                                        ExplorerAction::OpenPreview(target),
                                        window,
                                        cx,
                                    );
                                });
                            })
                    });
                    created_focus = Some(Focusable::focus_handle(&panel, cx));
                    (PanelId::from(panel.entity_id()), Arc::new(PanelHandle::new(panel)))
                });
                if let Some(fh) = created_focus {
                    self._focus_subs.push(cx.on_focus_in(
                        &fh,
                        window,
                        move |this, _, cx| {
                            this.last_focused_tab = Some(key_for_focus.clone());
                            this.set_outline_scope(focus_scope.clone(), cx);
                        },
                    ));
                }
            }
            ExplorerAction::OpenJd {
                pulse,
                handle: job_handle,
            } => {
                self.select_pulse(pulse.clone(), cx);
                let focus_scope = Scope::Job {
                    pulse: pulse.clone(),
                    handle: job_handle.clone(),
                };
                self.set_outline_scope(focus_scope.clone(), cx);
                let key = TabKey::Jd {
                    pulse: pulse.clone(),
                    handle: job_handle.clone(),
                };
                let key_for_focus = key.clone();
                let mut created_focus: Option<FocusHandle> = None;
                self.open_or_focus_tab(key, window, cx, |window, cx| {
                    let panel = cx.new(|cx| JdPanel::new(st, pulse, job_handle, window, cx));
                    created_focus = Some(Focusable::focus_handle(&panel, cx));
                    (PanelId::from(panel.entity_id()), Arc::new(PanelHandle::new(panel)))
                });
                if let Some(fh) = created_focus {
                    self._focus_subs.push(cx.on_focus_in(
                        &fh,
                        window,
                        move |this, _, cx| {
                            this.last_focused_tab = Some(key_for_focus.clone());
                            this.set_outline_scope(focus_scope.clone(), cx);
                        },
                    ));
                }
            }
            ExplorerAction::OpenHistory {
                pulse,
                handle: job_handle,
            } => {
                self.select_pulse(pulse.clone(), cx);
                let key = TabKey::History {
                    pulse: pulse.clone(),
                    handle: job_handle.clone(),
                };
                self.open_or_focus_tab(key, window, cx, |_, cx| {
                    let weak_self = cx.entity().downgrade();
                    let panel = cx.new(|cx| {
                        HistoryPanel::new(
                            st,
                            pulse,
                            job_handle,
                            move |target, window, cx| {
                                let _ = weak_self.update(cx, |this, cx| {
                                    this.handle_explorer_action(
                                        ExplorerAction::OpenPreview(target),
                                        window,
                                        cx,
                                    );
                                });
                            },
                            cx,
                        )
                    });
                    (PanelId::from(panel.entity_id()), Arc::new(PanelHandle::new(panel)))
                });
            }
        }
    }

    fn set_outline_scope(&mut self, scope: Scope, cx: &mut Context<Self>) {
        let active_job = match &scope {
            Scope::Job { pulse, handle } => Some((pulse.clone(), handle.clone())),
            Scope::Master | Scope::Pulse { .. } => None,
        };
        let explorer = self.explorer.clone();
        cx.defer(move |cx| {
            explorer.update(cx, |e, cx| {
                e.set_active_job(active_job, cx);
            });
        });
        self.outline.update(cx, |o, cx| {
            o.set_scope(scope, cx);
        });
    }

    fn handle_outline_jump(
        &mut self,
        jump: OutlineJump,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.handle_explorer_action(ExplorerAction::OpenEditor(jump.scope.clone()), window, cx);
        if let Some(weak) = self.editor_entities.get(&jump.scope) {
            if let Some(ed) = weak.upgrade() {
                ed.update(cx, |panel, cx| {
                    panel.reveal_target(jump.item_id.as_deref(), jump.section_id.as_deref(), cx);
                });
            }
        }
    }

    fn jump_to_mcp_target(
        &mut self,
        target: McpFocusTarget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match target {
            McpFocusTarget::Master {
                item_id,
                section_id,
                ..
            } => {
                // Ensure the workbench dock is visible if currently on Notes/Templates/Cycles.
                if !matches!(self.active_tab, WorkbenchTab::Pulse(_)) {
                    let first_pulse = self
                        .state
                        .lock()
                        .unwrap()
                        .workspace
                        .pulses
                        .keys()
                        .next()
                        .cloned();
                    if let Some(p) = first_pulse {
                        self.select_pulse(p, cx);
                    }
                }
                self.handle_explorer_action(
                    ExplorerAction::OpenEditor(Scope::Master),
                    window,
                    cx,
                );
                if let Some(weak) = self.editor_entities.get(&Scope::Master) {
                    if let Some(ed) = weak.upgrade() {
                        ed.update(cx, |panel, cx| {
                            panel.reveal_target(item_id.as_deref(), section_id.as_deref(), cx);
                        });
                    }
                }
            }
            McpFocusTarget::JobResume {
                pulse,
                handle,
                item_id,
                section_id,
                ..
            } => {
                let scope = Scope::Job { pulse, handle };
                self.handle_explorer_action(
                    ExplorerAction::OpenEditor(scope.clone()),
                    window,
                    cx,
                );
                if let Some(weak) = self.editor_entities.get(&scope) {
                    if let Some(ed) = weak.upgrade() {
                        ed.update(cx, |panel, cx| {
                            panel.reveal_target(item_id.as_deref(), section_id.as_deref(), cx);
                        });
                    }
                }
            }
            McpFocusTarget::JobLetter { pulse, handle } => {
                self.handle_explorer_action(
                    ExplorerAction::OpenLetter { pulse, handle },
                    window,
                    cx,
                );
            }
            McpFocusTarget::JobAdditional { pulse, handle } => {
                self.handle_explorer_action(
                    ExplorerAction::OpenAdditional { pulse, handle },
                    window,
                    cx,
                );
            }
            McpFocusTarget::JobJd { pulse, handle } => {
                self.handle_explorer_action(ExplorerAction::OpenJd { pulse, handle }, window, cx);
            }
            McpFocusTarget::Notes => {
                self.active_tab = WorkbenchTab::Notes;
                cx.notify();
            }
            McpFocusTarget::Templates => {
                self.active_tab = WorkbenchTab::Templates;
                cx.notify();
            }
            McpFocusTarget::Pulse { pulse } => {
                self.select_pulse(pulse, cx);
            }
        }
    }

    fn open_global_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if window.has_active_dialog(cx) {
            if let Some(weak) = &self.search_dialog {
                if let Some(body) = weak.upgrade() {
                    let fh = body.read(cx).query_focus_handle(cx);
                    fh.focus(window, cx);
                    return;
                }
            }
        }
        let weak_query = cx.entity().downgrade();
        let weak_select = cx.entity().downgrade();
        let weak_close = cx.entity().downgrade();
        let dialog_weak = open_search_dialog(
            self.state.clone(),
            self.last_search_query.clone(),
            window,
            cx,
            move |q, cx| {
                let _ = weak_query.update(cx, |view, _| {
                    view.last_search_query = q;
                });
            },
            move |target, window, cx| {
                let _ = weak_select.update(cx, |view, cx| {
                    view.search_dialog = None;
                    view.jump_to_search_target(target, window, cx);
                });
            },
            move |_, cx| {
                let _ = weak_close.update(cx, |view, _| {
                    view.search_dialog = None;
                });
            },
        );
        self.search_dialog = Some(dialog_weak);
    }

    fn jump_to_search_target(
        &mut self,
        target: SearchTarget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match target {
            SearchTarget::Master {
                section_id,
                item_id,
            } => {
                if !matches!(self.active_tab, WorkbenchTab::Pulse(_)) {
                    let first_pulse = self
                        .state
                        .lock()
                        .unwrap()
                        .workspace
                        .pulses
                        .keys()
                        .next()
                        .cloned();
                    if let Some(p) = first_pulse {
                        self.select_pulse(p, cx);
                    }
                }
                self.handle_explorer_action(
                    ExplorerAction::OpenEditor(Scope::Master),
                    window,
                    cx,
                );
                if item_id.is_some() || section_id.is_some() {
                    if let Some(weak) = self.editor_entities.get(&Scope::Master) {
                        if let Some(ed) = weak.upgrade() {
                            ed.update(cx, |panel, cx| {
                                panel.reveal_target(
                                    item_id.as_deref(),
                                    section_id.as_deref(),
                                    cx,
                                );
                            });
                        }
                    }
                }
            }
            SearchTarget::JobResume {
                pulse,
                handle,
                section_id,
                item_id,
            } => {
                let scope = Scope::Job { pulse, handle };
                self.handle_explorer_action(
                    ExplorerAction::OpenEditor(scope.clone()),
                    window,
                    cx,
                );
                if item_id.is_some() || section_id.is_some() {
                    if let Some(weak) = self.editor_entities.get(&scope) {
                        if let Some(ed) = weak.upgrade() {
                            ed.update(cx, |panel, cx| {
                                panel.reveal_target(
                                    item_id.as_deref(),
                                    section_id.as_deref(),
                                    cx,
                                );
                            });
                        }
                    }
                }
            }
            SearchTarget::JobLetter { pulse, handle } => {
                self.handle_explorer_action(
                    ExplorerAction::OpenLetter { pulse, handle },
                    window,
                    cx,
                );
            }
            SearchTarget::JobJd { pulse, handle } => {
                self.handle_explorer_action(
                    ExplorerAction::OpenJd { pulse, handle },
                    window,
                    cx,
                );
            }
            SearchTarget::Note { id } => {
                self.active_tab = WorkbenchTab::Notes;
                self.notes_panel.update(cx, |panel, cx| {
                    panel.open_note(id, window, cx);
                });
                cx.notify();
            }
        }
    }
}

impl Render for WorkbenchView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let (pulses, recent_activity, mcp_status) = {
            let guard = self.state.lock().unwrap();
            let pulses: Vec<String> = guard.workspace.pulses.keys().cloned().collect();
            let recent: Vec<ActivityEvent> = guard
                .activity_log
                .iter()
                .rev()
                .take(6)
                .cloned()
                .collect();
            let status = guard.mcp_status.clone();
            (pulses, recent, status)
        };

        // When Follow mode is enabled, automatically track the LLM's latest focus target.
        if self.follow_llm {
            if let Some(status) = &mcp_status {
                if status.seq != self.last_followed_seq {
                    self.last_followed_seq = status.seq;
                    if let Some(target) = status.target.clone() {
                        let weak_self = cx.entity().downgrade();
                        window.defer(cx, move |window, cx| {
                            let _ = weak_self.update(cx, |view, cx| {
                                view.jump_to_mcp_target(target, window, cx);
                            });
                        });
                    }
                }
            }
        }

        // Scrollable top section: one tab per Cycle/Pulse + "+ Cycle" button
        let mut cycles_col = div()
            .w_full()
            .flex()
            .flex_col()
            .items_center()
            .py_2()
            .gap_1();

        for (idx, pulse_name) in pulses.iter().enumerate() {
            let active = matches!(&self.active_tab, WorkbenchTab::Pulse(p) if p == pulse_name);
            let icon_color = if active {
                theme.foreground
            } else {
                theme.muted_foreground
            };
            let pulse_click = pulse_name.clone();
            cycles_col = cycles_col.child(
                div()
                    .id(ElementId::Name(format!("nav-pulse-{idx}").into()))
                    .w(px(64.0))
                    .px_1()
                    .py_2()
                    .rounded_sm()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap_1()
                    .cursor_pointer()
                    .when(active, |d| {
                        d.bg(theme.list_active)
                            .border_1()
                            .border_color(theme.list_active_border)
                            .text_color(theme.foreground)
                    })
                    .when(!active, |d| {
                        d.border_1()
                            .border_color(theme.transparent)
                            .text_color(theme.muted_foreground)
                    })
                    .child(fluent_icon(FluentIcon::Document, icon_color))
                    .child(
                        div()
                            .w_full()
                            .text_xs()
                            .text_center()
                            .truncate()
                            .child(pulse_name.clone()),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.select_pulse(pulse_click.clone(), cx);
                    })),
            );
        }

        cycles_col = cycles_col.child(
            div()
                .id("nav-add-cycle")
                .w(px(64.0))
                .py_1p5()
                .rounded_sm()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap_0p5()
                .cursor_pointer()
                .text_color(theme.muted_foreground)
                .child(fluent_icon(FluentIcon::Add, theme.muted_foreground))
                .child(div().text_xs().child("Pulse"))
                .on_click(cx.listener(|this, _, window, cx| {
                    let weak_self = cx.entity().downgrade();
                    open_new_cycle_dialog(this.state.clone(), window, cx, move |name, _, cx| {
                        let _ = weak_self.update(cx, |view, cx| {
                            view.select_pulse(name, cx);
                        });
                    });
                })),
        );

        // Fixed bottom section outside the scroll area: Cycles / Notes / Templates
        let mut bottom_tabs = div()
            .w_full()
            .flex_shrink_0()
            .flex()
            .flex_col()
            .items_center()
            .py_2()
            .gap_1()
            .border_t_1()
            .border_color(theme.border);

        let shared_tabs = [
            (WorkbenchTab::Cycles, "Pulses", FluentIcon::List),
            (WorkbenchTab::Notes, "Notes", FluentIcon::Edit),
            (WorkbenchTab::Templates, "Templates", FluentIcon::Shapes),
        ];
        for (tab, label, icon) in shared_tabs {
            let active = self.active_tab == tab;
            let icon_color = if active {
                theme.foreground
            } else {
                theme.muted_foreground
            };
            bottom_tabs = bottom_tabs.child(
                div()
                    .id(ElementId::Name(format!("nav-tab-{label}").into()))
                    .w(px(64.0))
                    .py_2()
                    .rounded_sm()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap_1()
                    .cursor_pointer()
                    .when(active, |d| {
                        d.bg(theme.list_active)
                            .border_1()
                            .border_color(theme.list_active_border)
                            .text_color(theme.foreground)
                    })
                    .when(!active, |d| {
                        d.border_1()
                            .border_color(theme.transparent)
                            .text_color(theme.muted_foreground)
                    })
                    .child(fluent_icon(icon, icon_color))
                    .child(div().text_xs().child(label))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.active_tab = tab.clone();
                        cx.notify();
                    })),
            );
        }

        let nav_rail = div()
            .w(px(72.0))
            .h_full()
            .flex()
            .flex_col()
            .bg(theme.tab_bar)
            .border_r_1()
            .border_color(theme.border)
            .child(
                div()
                    .id("nav-rail-cycles-scroll")
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .child(cycles_col)
                    .overflow_y_scrollbar(),
            )
            .child(bottom_tabs);

        let main_content: AnyElement = match self.active_tab {
            WorkbenchTab::Pulse(_) => self.dock_area.clone().into_any_element(),
            WorkbenchTab::Cycles => self.cycles_panel.clone().into_any_element(),
            WorkbenchTab::Notes => self.notes_panel.clone().into_any_element(),
            WorkbenchTab::Templates => self.templates_panel.clone().into_any_element(),
        };

        div()
            .id("workbench-root")
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(|_, _: &About, window, cx| {
                open_about_dialog(window, cx);
            }))
            .on_action(cx.listener(|_, _: &Licenses, window, cx| {
                open_licenses_dialog(window, cx);
            }))
            .on_action(cx.listener(|this, _: &NewPulse, window, cx| {
                let weak_self = cx.entity().downgrade();
                open_new_cycle_dialog(this.state.clone(), window, cx, move |name, _, cx| {
                    let _ = weak_self.update(cx, |view, cx| {
                        view.select_pulse(name, cx);
                    });
                });
            }))
            .on_action(cx.listener(|this, _: &NewJob, window, cx| {
                let target_pulse = match &this.active_tab {
                    WorkbenchTab::Pulse(p) => Some(p.clone()),
                    _ => this.state.lock().unwrap().workspace.pulses.keys().next().cloned(),
                };
                if let Some(pulse) = target_pulse {
                    let weak_self = cx.entity().downgrade();
                    open_new_job_dialog(
                        this.state.clone(),
                        pulse,
                        window,
                        cx,
                        move |pulse, handle, window, cx| {
                            let _ = weak_self.update(cx, |view, cx| {
                                view.handle_explorer_action(
                                    ExplorerAction::OpenEditor(Scope::Job { pulse, handle }),
                                    window,
                                    cx,
                                );
                            });
                        },
                    );
                } else {
                    let weak_self = cx.entity().downgrade();
                    open_new_cycle_dialog(this.state.clone(), window, cx, move |name, _, cx| {
                        let _ = weak_self.update(cx, |view, cx| {
                            view.select_pulse(name, cx);
                        });
                    });
                }
            }))
            .on_action(cx.listener(|this, _: &OpenWorkspace, _, cx| {
                this.trigger_open_workspace(cx);
            }))
            .on_action(cx.listener(|this, _: &ImportArchive, window, cx| {
                this.trigger_import_archive(window, cx);
            }))
            .on_action(cx.listener(|this, _: &ImportJobArchive, window, cx| {
                this.trigger_import_job_archive(window, cx);
            }))
            .on_action(cx.listener(|this, _: &Search, window, cx| {
                this.open_global_search(window, cx);
            }))
            .on_action(cx.listener(|this, _: &OpenMaster, window, cx| {
                let pulse = this.state.lock().unwrap().workspace.pulses.keys().next().cloned();
                if let Some(p) = pulse {
                    this.select_pulse(p, cx);
                }
                this.handle_explorer_action(ExplorerAction::OpenEditor(Scope::Master), window, cx);
            }))
            .on_action(cx.listener(|this, _: &ShowPulses, _, cx| {
                this.active_tab = WorkbenchTab::Cycles;
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &ShowNotes, _, cx| {
                this.active_tab = WorkbenchTab::Notes;
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &ShowTemplates, _, cx| {
                this.active_tab = WorkbenchTab::Templates;
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &CloseWindow, window, cx| {
                this.save_session(cx);
                window.remove_window();
            }))
            .on_action(cx.listener(|_, _: &Minimize, window, _| {
                window.minimize_window();
            }))
            .on_action(cx.listener(|_, _: &ToggleFullScreen, window, _| {
                window.toggle_fullscreen();
            }))
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.background)
            .text_color(theme.foreground)
            .child(
                div()
                    .flex_1()
                    .w_full()
                    .min_h_0()
                    .flex()
                    .child(nav_rail)
                    .child(div().flex_1().h_full().min_w_0().child(main_content)),
            )
            .child(
                div()
                    .h(px(26.0))
                    .px_3()
                    .flex()
                    .items_center()
                    .justify_between()
                    .bg(theme.tab_bar)
                    .border_t_1()
                    .border_color(theme.border)
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .child(format!("Workspace: {}", self.workspace_display)),
                    )
                    .child({
                        let mcp_running = self.mcp_connected;
                        let http_url = self.http_display.clone();
                        let activity = recent_activity;
                        let icon_color = if mcp_running {
                            theme.foreground
                        } else {
                            theme.muted_foreground
                        };

                        let mut right_bar = div().flex().items_center().gap_2();

                        if let Some(status) = &mcp_status {
                            let is_active = status.is_active();
                            let dot_color = if is_active {
                                theme.success
                            } else {
                                theme.muted_foreground.opacity(0.5)
                            };
                            let status_text = if is_active {
                                format!(
                                    "Tailoring: {} ({})",
                                    status.label,
                                    tool_display_name(&status.last_tool)
                                )
                            } else {
                                format!("Last: {}", status.label)
                            };

                            right_bar = right_bar.child(
                                div()
                                    .flex()
                                    .items_center()
                                    .max_w(px(280.0))
                                    .overflow_hidden()
                                    .gap_1p5()
                                    .px_2()
                                    .py_0p5()
                                    .rounded_full()
                                    .bg(if is_active {
                                        theme.success.opacity(0.12)
                                    } else {
                                        theme.muted.opacity(0.6)
                                    })
                                    .child(
                                        div()
                                            .w(px(6.0))
                                            .h(px(6.0))
                                            .flex_shrink_0()
                                            .rounded_full()
                                            .bg(dot_color),
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .overflow_hidden()
                                            .whitespace_nowrap()
                                            .text_ellipsis()
                                            .text_color(if is_active {
                                                theme.foreground
                                            } else {
                                                theme.muted_foreground
                                            })
                                            .child(status_text),
                                    ),
                            );

                            if let Some(target) = status.target.clone() {
                                let seq = status.seq;
                                let following = self.follow_llm;
                                let btn = if following {
                                    Button::new("btn-follow-llm")
                                        .primary()
                                        .xsmall()
                                        .label("Following")
                                } else {
                                    Button::new("btn-follow-llm")
                                        .ghost()
                                        .xsmall()
                                        .label("Follow")
                                };
                                right_bar = right_bar.child(btn.on_click(cx.listener(
                                    move |this, _, window, cx| {
                                        this.follow_llm = !this.follow_llm;
                                        if this.follow_llm {
                                            this.last_followed_seq = seq;
                                            this.jump_to_mcp_target(target.clone(), window, cx);
                                        }
                                        cx.notify();
                                    },
                                )));
                            }
                        }

                        right_bar = right_bar.child(
                            Button::new("btn-global-search")
                                .ghost()
                                .xsmall()
                                .tooltip(if cfg!(target_os = "macos") {
                                    "Search notes & profiles (⌘K)"
                                } else {
                                    "Search notes & profiles (Ctrl+K)"
                                })
                                .child(fluent_icon(FluentIcon::Search, theme.muted_foreground))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.open_global_search(window, cx);
                                })),
                        );

                        right_bar.child(
                            Popover::new("status-mcp-popover")
                            .anchor(Anchor::BottomRight)
                            .trigger(
                                Button::new("btn-mcp-status")
                                    .ghost()
                                    .xsmall()
                                    .tooltip(if mcp_running {
                                        "MCP Server (Running)"
                                    } else {
                                        "MCP Server (Offline)"
                                    })
                                    .child(fluent_icon(FluentIcon::Plug, icon_color)),
                            )
                            .content(move |_, _, cx| {
                                let t = cx.theme().clone();
                                let http_url_copy = http_url.clone();
                                let exe_path = std::env::current_exe()
                                    .ok()
                                    .map(|p| p.display().to_string())
                                    .unwrap_or_else(|| "resume-tailor".to_string());
                                let stdio_display = format!("{exe_path} mcp");
                                let stdio_config_json = serde_json::to_string_pretty(
                                    &serde_json::json!({
                                        "mcpServers": {
                                            "resume-tailor": {
                                                "command": exe_path,
                                                "args": ["mcp"]
                                            }
                                        }
                                    }),
                                )
                                .unwrap_or_else(|_| stdio_display.clone());

                                let mut card = div()
                                    .w(px(340.0))
                                    .flex()
                                    .flex_col()
                                    .gap_3()
                                    .p_1()
                                    .text_xs()
                                    .text_color(t.popover_foreground);

                                // Header
                                card = card.child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap_1p5()
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_sm()
                                                .child(fluent_icon(
                                                    FluentIcon::Plug,
                                                    t.popover_foreground,
                                                ))
                                                .child("MCP Server"),
                                        )
                                        .child(
                                            div()
                                                .px_2()
                                                .py_0p5()
                                                .rounded_full()
                                                .bg(if mcp_running {
                                                    t.success.opacity(0.15)
                                                } else {
                                                    t.muted
                                                })
                                                .text_color(if mcp_running {
                                                    t.success
                                                } else {
                                                    t.muted_foreground
                                                })
                                                .child(if mcp_running {
                                                    "Running"
                                                } else {
                                                    "Offline"
                                                }),
                                        ),
                                );

                                // Streamable HTTP endpoint
                                let mut http_row = div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap_2()
                                    .px_2()
                                    .py_1()
                                    .rounded(px(6.0))
                                    .bg(t.muted)
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .overflow_hidden()
                                            .whitespace_nowrap()
                                            .text_color(t.foreground)
                                            .child(
                                                http_url
                                                    .clone()
                                                    .unwrap_or_else(|| "Disabled".into()),
                                            ),
                                    );
                                if let Some(url_to_copy) = http_url_copy {
                                    http_row = http_row.child(
                                        Button::new("btn-copy-mcp-http")
                                            .ghost()
                                            .xsmall()
                                            .child(fluent_icon(
                                                FluentIcon::Copy,
                                                t.muted_foreground,
                                            ))
                                            .on_click(move |_, _, cx| {
                                                cx.write_to_clipboard(ClipboardItem::new_string(
                                                    url_to_copy.clone(),
                                                ));
                                            }),
                                    );
                                }
                                card = card.child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap_1()
                                        .child(
                                            div()
                                                .text_color(t.muted_foreground)
                                                .child("Streamable HTTP"),
                                        )
                                        .child(http_row),
                                );

                                // Stdio MCP client config (copies ready-to-paste JSON)
                                card = card.child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap_1()
                                        .child(
                                            div()
                                                .text_color(t.muted_foreground)
                                                .child("Stdio MCP Config (JSON)"),
                                        )
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .justify_between()
                                                .gap_2()
                                                .px_2()
                                                .py_1()
                                                .rounded(px(6.0))
                                                .bg(t.muted)
                                                .child(
                                                    div()
                                                        .flex_1()
                                                        .min_w_0()
                                                        .overflow_hidden()
                                                        .whitespace_nowrap()
                                                        .text_ellipsis()
                                                        .font_family(t.mono_font_family.clone())
                                                        .text_color(t.foreground)
                                                        .child(stdio_display.clone()),
                                                )
                                                .child(
                                                    Button::new("btn-copy-mcp-stdio")
                                                        .ghost()
                                                        .xsmall()
                                                        .tooltip("Copy stdio MCP JSON config")
                                                        .child(fluent_icon(
                                                            FluentIcon::Copy,
                                                            t.muted_foreground,
                                                        ))
                                                        .on_click(move |_, _, cx| {
                                                            cx.write_to_clipboard(
                                                                ClipboardItem::new_string(
                                                                    stdio_config_json.clone(),
                                                                ),
                                                            );
                                                        }),
                                                ),
                                        ),
                                );

                                // Recent activity list
                                let mut activity_box = div()
                                    .flex()
                                    .flex_col()
                                    .gap_1p5()
                                    .pt_1()
                                    .border_t_1()
                                    .border_color(t.border)
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .justify_between()
                                            .child(
                                                div()
                                                    .text_color(t.muted_foreground)
                                                    .child("Recent Activity"),
                                            )
                                            .when(!activity.is_empty(), |d| {
                                                d.child(
                                                    div()
                                                        .text_color(t.muted_foreground)
                                                        .child(format!("{}", activity.len())),
                                                )
                                            }),
                                    );
                                if activity.is_empty() {
                                    activity_box = activity_box.child(
                                        div()
                                            .px_2()
                                            .py_2()
                                            .rounded(px(6.0))
                                            .bg(t.muted.opacity(0.5))
                                            .text_color(t.muted_foreground)
                                            .child("Idle — waiting for MCP client"),
                                    );
                                } else {
                                    let mut list_container = div()
                                        .flex()
                                        .flex_col()
                                        .rounded(px(6.0))
                                        .border_1()
                                        .border_color(t.border)
                                        .overflow_hidden();
                                    for (idx, item) in activity.iter().enumerate() {
                                        let ok = item.ok;
                                        let dot_color = if ok { t.success } else { t.danger };
                                        let tool_name = tool_display_name(&item.tool).into_owned();
                                        let summary = item.summary.clone();
                                        let detail_tool = format!(
                                            "{} ({})",
                                            tool_display_name(&item.tool),
                                            item.tool
                                        );
                                        let detail_summary = item.summary.clone();
                                        let detail_args = item.arguments.clone();
                                        let detail_err = item.error.clone();

                                        let row = ListItem::new(ElementId::Name(
                                            format!("mcp-activity-item-{idx}").into(),
                                        ))
                                        .px_2()
                                        .py_0p5()
                                        .when(idx > 0, |d| {
                                            d.border_t_1().border_color(t.border)
                                        })
                                        .when(!ok, |d| d.bg(t.danger.opacity(0.12)))
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap_1p5()
                                                .min_w_0()
                                                .text_xs()
                                                .child(
                                                    div()
                                                        .w(px(6.0))
                                                        .h(px(6.0))
                                                        .flex_shrink_0()
                                                        .rounded_full()
                                                        .bg(dot_color),
                                                )
                                                .child(
                                                    div()
                                                        .flex_shrink_0()
                                                        .font_weight(FontWeight::MEDIUM)
                                                        .text_color(t.foreground)
                                                        .child(tool_name),
                                                )
                                                .when(!summary.is_empty(), |d| {
                                                    d.child(
                                                        div()
                                                            .flex_1()
                                                            .min_w_0()
                                                            .overflow_hidden()
                                                            .whitespace_nowrap()
                                                            .text_color(t.muted_foreground)
                                                            .child(format!("· {summary}")),
                                                    )
                                                }),
                                        );

                                        let row_with_popover = Popover::new(ElementId::Name(
                                            format!("mcp-activity-detail-{idx}").into(),
                                        ))
                                        .anchor(Anchor::RightCenter)
                                        .trigger(row)
                                        .content(move |_, _, cx| {
                                            let pt = cx.theme().clone();
                                            let copy_payload = serde_json::to_string_pretty(
                                                &serde_json::json!({
                                                    "tool": detail_tool,
                                                    "ok": ok,
                                                    "target": detail_summary,
                                                    "arguments": detail_args.as_deref().and_then(|s| serde_json::from_str::<serde_json::Value>(s).ok()),
                                                    "error": detail_err,
                                                }),
                                            )
                                            .unwrap_or_default();

                                            let mut detail = div()
                                                .w(px(320.0))
                                                .flex()
                                                .flex_col()
                                                .gap_2()
                                                .p_1()
                                                .text_xs()
                                                .text_color(pt.popover_foreground)
                                                .child(
                                                    div()
                                                        .flex()
                                                        .items_center()
                                                        .justify_between()
                                                        .gap_2()
                                                        .child(
                                                            div()
                                                                .flex()
                                                                .items_center()
                                                                .gap_1p5()
                                                                .font_weight(FontWeight::SEMIBOLD)
                                                                .child(
                                                                    div()
                                                                        .w(px(6.0))
                                                                        .h(px(6.0))
                                                                        .rounded_full()
                                                                        .bg(if ok {
                                                                            pt.success
                                                                        } else {
                                                                            pt.danger
                                                                        }),
                                                                )
                                                                .child(detail_tool.clone()),
                                                        )
                                                        .child(
                                                            Button::new(ElementId::Name(
                                                                format!(
                                                                    "btn-copy-mcp-act-{idx}"
                                                                )
                                                                .into(),
                                                            ))
                                                            .ghost()
                                                            .xsmall()
                                                            .child(fluent_icon(
                                                                FluentIcon::Copy,
                                                                pt.muted_foreground,
                                                            ))
                                                            .on_click(move |_, _, cx| {
                                                                cx.write_to_clipboard(
                                                                    ClipboardItem::new_string(
                                                                        copy_payload.clone(),
                                                                    ),
                                                                );
                                                            }),
                                                        ),
                                                );

                                            if let Some(err_msg) = &detail_err {
                                                detail = detail.child(
                                                    div()
                                                        .flex()
                                                        .flex_col()
                                                        .gap_1()
                                                        .child(
                                                            div()
                                                                .text_color(pt.danger)
                                                                .font_weight(FontWeight::MEDIUM)
                                                                .child("Error"),
                                                        )
                                                        .child(
                                                            div()
                                                                .px_2()
                                                                .py_1p5()
                                                                .rounded(px(6.0))
                                                                .bg(pt.danger.opacity(0.12))
                                                                .text_color(pt.danger)
                                                                .child(err_msg.clone()),
                                                        ),
                                                );
                                            }

                                            if let Some(args_str) = &detail_args {
                                                detail = detail.child(
                                                    div()
                                                        .flex()
                                                        .flex_col()
                                                        .gap_1()
                                                        .child(
                                                            div()
                                                                .text_color(pt.muted_foreground)
                                                                .child("Arguments"),
                                                        )
                                                        .child(
                                                            div()
                                                                .px_2()
                                                                .py_1p5()
                                                                .max_h(px(220.0))
                                                                .overflow_hidden()
                                                                .rounded(px(6.0))
                                                                .bg(pt.muted)
                                                                .text_color(pt.foreground)
                                                                .child(args_str.clone()),
                                                        ),
                                                );
                                            }

                                            detail
                                        });

                                        list_container = list_container.child(row_with_popover);
                                    }
                                    activity_box = activity_box.child(list_container);
                                }
                                card.child(activity_box)
                            }),
                        )
                    }),
            )
    }
}
