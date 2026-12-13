//! La barre de menus du Mac, sur le modèle de Cleis (socle, `mac_menu.rs`) : Reelin, Fichier,
//! Édition, Affichage, Fenêtre, Aide. Raccourcis habituels : Cmd , (Préférences), Cmd Q, Cmd H.

use crate::app::{Onglet, ReelinApp};
use gpui_kit::component::input::{Copy, Cut, Paste, Redo, SelectAll, Undo};
use gpui_kit::{
    AnyWindowHandle, App, Context, Entity, KeyBinding, Menu, MenuItem, OsAction, SystemMenuType,
    Window,
};

gpui_kit::actions!(
    reelin,
    [
        About,
        Preferences,
        CheckUpdates,
        Hide,
        HideOthers,
        ShowAll,
        Quit,
        NewLead,
        NewDossier,
        PasteProposals,
        ImportFile,
        ExportLeads,
        ShowDay,
        ShowProspection,
        ShowContacts,
        ShowDossiers,
        ShowSales,
        ShowPurchases,
        ShowDashboard,
        Minimize,
        Zoom,
        Help,
    ]
);

pub fn install(cx: &mut App, view: Entity<ReelinApp>, window: AnyWindowHandle) {
    cx.bind_keys([
        KeyBinding::new("cmd-,", Preferences, None),
        KeyBinding::new("cmd-q", Quit, None),
        KeyBinding::new("cmd-h", Hide, None),
        KeyBinding::new("alt-cmd-h", HideOthers, None),
        KeyBinding::new("cmd-m", Minimize, None),
        KeyBinding::new("cmd-n", NewLead, None),
        KeyBinding::new("shift-cmd-n", NewDossier, None),
        KeyBinding::new("cmd-1", ShowDay, None),
        KeyBinding::new("cmd-2", ShowProspection, None),
        KeyBinding::new("cmd-3", ShowContacts, None),
        KeyBinding::new("cmd-4", ShowDossiers, None),
    ]);
    fn on<A: gpui_kit::Action>(
        cx: &mut App,
        view: &Entity<ReelinApp>,
        window: AnyWindowHandle,
        f: fn(&mut ReelinApp, &mut Window, &mut Context<ReelinApp>),
    ) {
        let view = view.clone();
        cx.on_action(move |_: &A, cx: &mut App| {
            let view = view.clone();
            let _ = window.update(cx, |_, w, cx| {
                w.activate_window();
                view.update(cx, |app, cx| {
                    f(app, w, cx);
                    cx.notify();
                });
            });
        });
    }
    on::<Preferences>(cx, &view, window, |app, w, cx| app.dialogue_reglages(w, cx));
    on::<About>(cx, &view, window, |app, w, cx| app.a_propos(w, cx));
    on::<CheckUpdates>(cx, &view, window, |app, _, cx| app.rechercher_version(cx));
    on::<NewLead>(cx, &view, window, |app, w, cx| {
        app.dialogue_nouvelle_piste(w, cx)
    });
    on::<NewDossier>(cx, &view, window, |app, w, cx| {
        app.dialogue_nouveau_dossier(None, w, cx)
    });
    on::<PasteProposals>(cx, &view, window, |app, w, cx| app.dialogue_coller(w, cx));
    on::<ImportFile>(cx, &view, window, |app, w, cx| {
        app.dialogue_coller(w, cx);
        crate::screens::dialogues::choisir_fichier(cx);
    });
    on::<ExportLeads>(cx, &view, window, |_, _, cx| {
        crate::export::choisir_et_exporter(cx)
    });
    fn aller(app: &mut ReelinApp, o: Onglet, cx: &mut Context<ReelinApp>) {
        app.garder_message(cx);
        app.onglet = o;
        app.vue_facturation(cx);
    }
    on::<ShowDay>(cx, &view, window, |app, _, cx| {
        aller(app, Onglet::Journee, cx)
    });
    on::<ShowProspection>(cx, &view, window, |app, _, cx| {
        aller(app, Onglet::Prospection, cx)
    });
    on::<ShowContacts>(cx, &view, window, |app, _, cx| {
        aller(app, Onglet::Contacts, cx)
    });
    on::<ShowDossiers>(cx, &view, window, |app, _, cx| {
        aller(app, Onglet::Dossiers, cx)
    });
    on::<ShowSales>(cx, &view, window, |app, _, cx| {
        app.voir_liste(reelin_socle::screens::billing::View::Quotes, cx)
    });
    on::<ShowPurchases>(cx, &view, window, |app, _, cx| {
        app.voir_liste(reelin_socle::screens::billing::View::Purchases, cx)
    });
    on::<ShowDashboard>(cx, &view, window, |app, _, cx| {
        aller(app, Onglet::Pilotage, cx)
    });
    on::<Minimize>(cx, &view, window, |_, w, _| w.minimize_window());
    on::<Zoom>(cx, &view, window, |_, w, _| w.zoom_window());
    cx.on_action(|_: &Hide, cx: &mut App| cx.hide());
    cx.on_action(|_: &HideOthers, cx: &mut App| cx.hide_other_apps());
    cx.on_action(|_: &ShowAll, cx: &mut App| cx.unhide_other_apps());
    cx.on_action(|_: &Quit, cx: &mut App| cx.quit());
    cx.on_action(|_: &Help, cx: &mut App| cx.open_url("https://github.com/Alunites/Reelin"));
    cx.set_menus(menus());
}

pub fn menus() -> Vec<Menu> {
    vec![
        Menu::new("Reelin").items([
            MenuItem::action("À propos de Reelin", About),
            MenuItem::separator(),
            MenuItem::action("Préférences…", Preferences),
            MenuItem::action("Rechercher une mise à jour…", CheckUpdates),
            MenuItem::separator(),
            MenuItem::os_submenu("Services", SystemMenuType::Services),
            MenuItem::separator(),
            MenuItem::action("Masquer Reelin", Hide),
            MenuItem::action("Masquer les autres", HideOthers),
            MenuItem::action("Tout afficher", ShowAll),
            MenuItem::separator(),
            MenuItem::action("Quitter Reelin", Quit),
        ]),
        Menu::new("Fichier").items([
            MenuItem::action("Nouvelle piste", NewLead),
            MenuItem::action("Nouveau dossier", NewDossier),
            MenuItem::separator(),
            MenuItem::action("Coller des propositions…", PasteProposals),
            MenuItem::action("Importer un fichier Excel ou CSV…", ImportFile),
            MenuItem::action("Exporter les pistes…", ExportLeads),
        ]),
        Menu::new("Édition").items([
            MenuItem::os_action("Annuler", Undo, OsAction::Undo),
            MenuItem::os_action("Rétablir", Redo, OsAction::Redo),
            MenuItem::separator(),
            MenuItem::os_action("Couper", Cut, OsAction::Cut),
            MenuItem::os_action("Copier", Copy, OsAction::Copy),
            MenuItem::os_action("Coller", Paste, OsAction::Paste),
            MenuItem::os_action("Tout sélectionner", SelectAll, OsAction::SelectAll),
        ]),
        Menu::new("Affichage").items([
            MenuItem::action("Ma journée", ShowDay),
            MenuItem::action("Prospection", ShowProspection),
            MenuItem::action("Contacts", ShowContacts),
            MenuItem::action("Dossiers", ShowDossiers),
            MenuItem::separator(),
            MenuItem::action("Devis", ShowSales),
            MenuItem::action("Achats", ShowPurchases),
            MenuItem::action("Pilotage", ShowDashboard),
        ]),
        Menu::new("Fenêtre").items([
            MenuItem::action("Placer dans le Dock", Minimize),
            MenuItem::action("Réduire / agrandir", Zoom),
        ]),
        Menu::new("Aide").items([MenuItem::action("Reelin sur GitHub", Help)]),
    ]
}

#[cfg(test)]
mod tests {
    #[test]
    fn menus_du_mac() {
        let m = super::menus();
        let noms: Vec<String> = m.iter().map(|m| m.name.to_string()).collect();
        assert_eq!(
            noms,
            [
                "Reelin",
                "Fichier",
                "Édition",
                "Affichage",
                "Fenêtre",
                "Aide"
            ]
        );
        assert!(m[0].items.len() >= 9);
    }
}
