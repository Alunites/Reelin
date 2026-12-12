//! The menu bar of macOS (04/12/2026, user's request): what a Mac app offers there, by the
//! platform's conventions. Cleis: About, Settings… ⌘,, Check for Updates…, Services, Hide,
//! Hide Others, Show All, Quit. File: New, Lock. Edit: what text boxes do (⌘Z, ⌘C, ⌘V…
//! reach them through it). View: the tabs. Window: Minimize, Zoom. Help: the project's page.
//! Installed on macOS only; elsewhere the window draws its own bar.

use crate::app::{CleisApp, Tab};
use crate::i18n::tr;
use gpui_kit::component::input::{Copy, Cut, Paste, Redo, SelectAll, Undo};
use gpui_kit::{
    AnyWindowHandle, App, Entity, KeyBinding, Menu, MenuItem, OsAction, SystemMenuType,
};

gpui_kit::actions!(
    cleis,
    [
        About,
        OpenSettings,
        CheckUpdates,
        Hide,
        HideOthers,
        ShowAll,
        Quit,
        NewThing,
        Lock,
        ShowVault,
        ShowCalendar,
        ShowLibrary,
        ShowContacts,
        ShowHealth,
        Minimize,
        Zoom,
        Help,
    ]
);

/// The menus, their keys and what they do.
pub fn install(cx: &mut App, view: Entity<CleisApp>, window: AnyWindowHandle) {
    cx.bind_keys([
        KeyBinding::new("cmd-,", OpenSettings, None),
        KeyBinding::new("cmd-q", Quit, None),
        KeyBinding::new("cmd-h", Hide, None),
        KeyBinding::new("alt-cmd-h", HideOthers, None),
        KeyBinding::new("cmd-m", Minimize, None),
    ]);
    // An action of the app's own, with its window.
    fn on<A: gpui_kit::Action>(
        cx: &mut App,
        view: &Entity<CleisApp>,
        window: AnyWindowHandle,
        f: fn(&mut CleisApp, &mut gpui_kit::Window, &mut gpui_kit::Context<CleisApp>),
    ) {
        let view = view.clone();
        cx.on_action(move |_: &A, cx: &mut App| {
            let view = view.clone();
            let _ = window.update(cx, |_, w, cx| {
                w.activate_window();
                view.update(cx, |app, cx| f(app, w, cx));
            });
        });
    }
    fn tab(app: &mut CleisApp, t: Tab, cx: &mut gpui_kit::Context<CleisApp>) {
        app.open_tab(t, None, cx);
    }
    on::<About>(cx, &view, window, |app, _, cx| {
        tab(app, Tab::Settings, cx);
        if let Some(s) = app.session() {
            s.settings_page = "Preferences";
        }
    });
    on::<OpenSettings>(cx, &view, window, |app, _, cx| tab(app, Tab::Settings, cx));
    on::<CheckUpdates>(cx, &view, window, |app, _, cx| {
        tab(app, Tab::Settings, cx);
        if let Some(s) = app.session() {
            s.settings_page = "Preferences";
        }
        app.check_update(true, cx);
    });
    on::<NewThing>(cx, &view, window, |app, w, cx| {
        match app.session().map(|s| s.tab) {
            Some(Tab::Contacts) => app.new_contact(w, cx),
            Some(Tab::Calendar) => {
                app.open_new_on(crate::screens::agenda::FormKind::Event, None, w, cx)
            }
            Some(Tab::Library) => app.library_new(w, cx),
            _ => app.new_entry(w, cx),
        }
    });
    on::<Lock>(cx, &view, window, |app, w, cx| app.lock(w, cx));
    on::<ShowVault>(cx, &view, window, |app, _, cx| tab(app, Tab::Vault, cx));
    on::<ShowCalendar>(cx, &view, window, |app, _, cx| tab(app, Tab::Calendar, cx));
    on::<ShowLibrary>(cx, &view, window, |app, _, cx| tab(app, Tab::Library, cx));
    on::<ShowContacts>(cx, &view, window, |app, _, cx| tab(app, Tab::Contacts, cx));
    on::<ShowHealth>(cx, &view, window, |app, _, cx| tab(app, Tab::Health, cx));
    on::<Minimize>(cx, &view, window, |_, w, _| w.minimize_window());
    on::<Zoom>(cx, &view, window, |_, w, _| w.zoom_window());
    cx.on_action(|_: &Hide, cx: &mut App| cx.hide());
    cx.on_action(|_: &HideOthers, cx: &mut App| cx.hide_other_apps());
    cx.on_action(|_: &ShowAll, cx: &mut App| cx.unhide_other_apps());
    cx.on_action(|_: &Quit, cx: &mut App| cx.quit());
    cx.on_action(|_: &Help, cx: &mut App| cx.open_url("https://github.com/matv-studio/Cleis"));
    cx.set_menus(menus());
}

pub fn menus() -> Vec<Menu> {
    vec![
        Menu::new("Cleis").items([
            MenuItem::action(tr("About Cleis"), About),
            MenuItem::separator(),
            MenuItem::action(tr("Settings…"), OpenSettings),
            MenuItem::action(tr("Check for Updates…"), CheckUpdates),
            MenuItem::separator(),
            MenuItem::os_submenu(tr("Services"), SystemMenuType::Services),
            MenuItem::separator(),
            MenuItem::action(tr("Hide Cleis"), Hide),
            MenuItem::action(tr("Hide Others"), HideOthers),
            MenuItem::action(tr("Show All"), ShowAll),
            MenuItem::separator(),
            MenuItem::action(tr("Quit Cleis"), Quit),
        ]),
        Menu::new(tr("File")).items([
            MenuItem::action(tr("New"), NewThing),
            MenuItem::separator(),
            MenuItem::action(tr("Lock"), Lock),
        ]),
        // The Edit menu's own name (the button "Edit" says Modifier in French).
        Menu::new(if crate::i18n::is_french() {
            "Édition"
        } else {
            "Edit"
        })
        .items([
            MenuItem::os_action(tr("Undo"), Undo, OsAction::Undo),
            MenuItem::os_action(tr("Redo"), Redo, OsAction::Redo),
            MenuItem::separator(),
            MenuItem::os_action(tr("Cut"), Cut, OsAction::Cut),
            MenuItem::os_action(tr("Copy"), Copy, OsAction::Copy),
            MenuItem::os_action(tr("Paste"), Paste, OsAction::Paste),
            MenuItem::os_action(tr("Select All"), SelectAll, OsAction::SelectAll),
        ]),
        Menu::new(tr("View")).items([
            MenuItem::action(tr("Vault"), ShowVault),
            MenuItem::action(tr("Library"), ShowLibrary),
            MenuItem::action(tr("Calendar"), ShowCalendar),
            MenuItem::action(tr("Contacts"), ShowContacts),
            MenuItem::action(tr("Health"), ShowHealth),
        ]),
        Menu::new(tr("Window")).items([
            MenuItem::action(tr("Minimize"), Minimize),
            MenuItem::action(tr("Zoom"), Zoom),
        ]),
        Menu::new(tr("Help")).items([MenuItem::action(tr("Cleis on GitHub"), Help)]),
    ]
}

#[cfg(test)]
mod tests {
    #[test]
    fn menus_as_on_a_mac() {
        let m = super::menus();
        let names: Vec<String> = m.iter().map(|m| m.name.to_string()).collect();
        assert_eq!(names, ["Cleis", "File", "Edit", "View", "Window", "Help"]);
        // Settings… and Quit in the app's menu, as macOS expects.
        assert!(m[0].items.len() >= 10);
    }
}
