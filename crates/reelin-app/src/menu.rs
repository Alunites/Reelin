//! Les raccourcis du clavier (Cmd sur Mac, Ctrl ailleurs), et la barre de menus du Mac, sur le
//! modèle de Cleis : Reelin, Fichier, Édition, Affichage, Fenêtre, Aide.
//!
//! Annuler, Rétablir et Échap passent d'abord par la case où l'on écrit ; sans case, ou si elle
//! n'en a rien fait, ils arrivent ici.

use crate::app::{Onglet, ReelinApp};
use crate::screens::ajouter::Moyen;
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
        Search,
        GoTo,
        Close,
    ]
);

/// Cmd sur Mac, Ctrl ailleurs.
macro_rules! touche {
    ($t:literal) => {
        if cfg!(target_os = "macos") {
            concat!("cmd-", $t)
        } else {
            concat!("ctrl-", $t)
        }
    };
}

pub fn install(cx: &mut App, view: Entity<ReelinApp>, window: AnyWindowHandle) {
    cx.bind_keys([
        KeyBinding::new(touche!(","), Preferences, None),
        KeyBinding::new(touche!("n"), NewLead, None),
        KeyBinding::new(touche!("shift-n"), NewDossier, None),
        KeyBinding::new(touche!("f"), Search, None),
        KeyBinding::new(touche!("k"), GoTo, None),
        KeyBinding::new(touche!("1"), ShowDay, None),
        KeyBinding::new(touche!("2"), ShowProspection, None),
        KeyBinding::new(touche!("3"), ShowContacts, None),
        KeyBinding::new(touche!("4"), ShowDossiers, None),
        KeyBinding::new(touche!("5"), ShowDashboard, None),
        KeyBinding::new(touche!("z"), Undo, None),
        KeyBinding::new(touche!("shift-z"), Redo, None),
        KeyBinding::new("escape", Close, None),
    ]);
    if cfg!(target_os = "macos") {
        cx.bind_keys([
            KeyBinding::new("cmd-q", Quit, None),
            KeyBinding::new("cmd-h", Hide, None),
            KeyBinding::new("alt-cmd-h", HideOthers, None),
            KeyBinding::new("cmd-m", Minimize, None),
        ]);
    } else {
        cx.bind_keys([KeyBinding::new("ctrl-y", Redo, None)]);
    }
    fn on<A: gpui_kit::Action>(
        cx: &mut App,
        view: &Entity<ReelinApp>,
        window: AnyWindowHandle,
        f: fn(&mut ReelinApp, &mut Window, &mut Context<ReelinApp>),
    ) {
        let view = view.clone();
        cx.on_action(move |_: &A, cx: &mut App| {
            let view = view.clone();
            // Au clavier, la fenêtre est déjà prise : juste après.
            cx.defer(move |cx| {
                let _ = window.update(cx, |_, w, cx| {
                    w.activate_window();
                    view.update(cx, |app, cx| {
                        f(app, w, cx);
                        cx.notify();
                    });
                });
            });
        });
    }
    on::<Preferences>(cx, &view, window, |app, w, cx| app.dialogue_reglages(w, cx));
    on::<About>(cx, &view, window, |app, w, cx| app.a_propos(w, cx));
    on::<CheckUpdates>(cx, &view, window, |app, _, cx| app.rechercher_version(cx));
    on::<NewLead>(cx, &view, window, |app, w, cx| {
        if app.ouvert(Onglet::Prospection, cx) {
            app.ajouter_prospects(Moyen::Main, w, cx)
        }
    });
    on::<NewDossier>(cx, &view, window, |app, w, cx| {
        if app.ouvert(Onglet::Dossiers, cx) {
            app.dialogue_nouveau_dossier(None, w, cx)
        }
    });
    on::<PasteProposals>(cx, &view, window, |app, w, cx| {
        if app.ouvert(Onglet::Prospection, cx) {
            app.ajouter_prospects(Moyen::Tableau, w, cx)
        }
    });
    on::<ImportFile>(cx, &view, window, |app, w, cx| {
        if app.ouvert(Onglet::Prospection, cx) {
            app.ajouter_prospects(Moyen::Tableau, w, cx);
            crate::screens::importer::choisir_fichier(cx);
        }
    });
    on::<ExportLeads>(cx, &view, window, |app, _, cx| {
        if app.ouvert(Onglet::Prospection, cx) {
            crate::export::choisir_et_exporter(app, cx)
        }
    });
    on::<Undo>(cx, &view, window, |app, _, cx| app.annuler(false, cx));
    on::<Redo>(cx, &view, window, |app, _, cx| app.annuler(true, cx));
    on::<GoTo>(cx, &view, window, |app, w, cx| app.ouvrir_palette(w, cx));
    on::<Search>(cx, &view, window, |app, w, cx| app.vers_recherche(w, cx));
    // Rien à fermer : la touche continue vers ce qui l'attend (un nom en cours d'écriture…).
    let v = view.clone();
    cx.on_action(move |_: &Close, cx: &mut App| {
        if !v.update(cx, |app, cx| app.echap(cx)) {
            cx.propagate();
        }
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
    if cfg!(target_os = "macos") {
        cx.set_menus(menus());
    }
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
            MenuItem::separator(),
            MenuItem::action("Rechercher", Search),
            MenuItem::action("Aller à…", GoTo),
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
