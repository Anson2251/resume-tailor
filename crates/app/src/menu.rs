use gpui_kit::component::input::{Copy, Cut, Paste, Redo, SelectAll, Undo};
use gpui_kit::*;

gpui_kit::actions!(
    resume_tailor,
    [
        About,
        Licenses,
        Quit,
        Hide,
        HideOthers,
        ShowAll,
        NewJob,
        NewPulse,
        OpenWorkspace,
        ImportArchive,
        ImportJobArchive,
        OpenMaster,
        ShowPulses,
        ShowNotes,
        ShowTemplates,
        CloseWindow,
        Minimize,
        ToggleFullScreen,
    ]
);

/// Register global keybindings, app-level actions, and the native OS menu bar.
pub fn init_os_menu(cx: &mut App) {
    cx.on_action(|_: &Quit, cx| cx.quit());
    cx.on_action(|_: &Hide, cx| cx.hide());
    cx.on_action(|_: &HideOthers, cx| cx.hide_other_apps());
    cx.on_action(|_: &ShowAll, cx| cx.unhide_other_apps());

    cx.bind_keys([
        KeyBinding::new("secondary-q", Quit, None),
        KeyBinding::new("cmd-h", Hide, None),
        KeyBinding::new("alt-cmd-h", HideOthers, None),
        KeyBinding::new("secondary-n", NewJob, None),
        KeyBinding::new("secondary-shift-n", NewPulse, None),
        KeyBinding::new("secondary-o", OpenWorkspace, None),
        KeyBinding::new("secondary-i", ImportArchive, None),
        KeyBinding::new("secondary-shift-i", ImportJobArchive, None),
        KeyBinding::new("secondary-1", OpenMaster, None),
        KeyBinding::new("secondary-2", ShowPulses, None),
        KeyBinding::new("secondary-3", ShowNotes, None),
        KeyBinding::new("secondary-4", ShowTemplates, None),
        KeyBinding::new("secondary-w", CloseWindow, None),
        KeyBinding::new("secondary-m", Minimize, None),
        #[cfg(target_os = "macos")]
        KeyBinding::new("ctrl-cmd-f", ToggleFullScreen, None),
        #[cfg(not(target_os = "macos"))]
        KeyBinding::new("f11", ToggleFullScreen, None),
    ]);

    cx.set_menus(vec![
        Menu::new("Resume Tailor").items([
            MenuItem::action("About Resume Tailor", About),
            MenuItem::action("Licenses & Notices…", Licenses),
            MenuItem::separator(),
            MenuItem::os_submenu("Services", SystemMenuType::Services),
            MenuItem::separator(),
            MenuItem::action("Hide Resume Tailor", Hide),
            MenuItem::action("Hide Others", HideOthers),
            MenuItem::action("Show All", ShowAll),
            MenuItem::separator(),
            MenuItem::action("Quit Resume Tailor", Quit),
        ]),
        Menu::new("File").items([
            MenuItem::action("New Job…", NewJob),
            MenuItem::action("New Pulse…", NewPulse),
            MenuItem::separator(),
            MenuItem::action("Open Workspace…", OpenWorkspace),
            MenuItem::action("Import Archive (.zip / .json)…", ImportArchive),
            MenuItem::action("Import Job Archive (.rtjob.json)…", ImportJobArchive),
            MenuItem::separator(),
            MenuItem::action("Close Window", CloseWindow),
        ]),
        Menu::new("Edit").items([
            MenuItem::os_action("Undo", Undo, OsAction::Undo),
            MenuItem::os_action("Redo", Redo, OsAction::Redo),
            MenuItem::separator(),
            MenuItem::os_action("Cut", Cut, OsAction::Cut),
            MenuItem::os_action("Copy", Copy, OsAction::Copy),
            MenuItem::os_action("Paste", Paste, OsAction::Paste),
            MenuItem::os_action("Select All", SelectAll, OsAction::SelectAll),
        ]),
        Menu::new("View").items([
            MenuItem::action("Master Resume", OpenMaster),
            MenuItem::action("Pulses", ShowPulses),
            MenuItem::action("Notes", ShowNotes),
            MenuItem::action("Templates", ShowTemplates),
            MenuItem::separator(),
            MenuItem::action("Toggle Full Screen", ToggleFullScreen),
        ]),
        Menu::new("Window").items([MenuItem::action("Minimize", Minimize)]),
    ]);
}
