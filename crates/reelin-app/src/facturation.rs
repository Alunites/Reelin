//! La facturation de Cleis (lot 70, D-245), reprise telle quelle : ses écrans, ses données et ses
//! règles tournent dans Reelin (D-32). Dossiers, devis, factures, avoirs, Factur-X, achats,
//! catalogue, taux, coûts, marges et relances viennent du socle de Reelin (`crates/reelin-socle`), repris de Cleis et maintenu ici.
//!
//! L'ouverture de l'entreprise (bac à sable ou serveur) est dans `connexion`.

use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Entity, Window, div};
use reelin_socle::app::{CleisApp, Tab};
use reelin_socle::screens::billing::View;

/// Une vue de la facturation de Cleis, dessinée dans la scène de Reelin.
pub fn vue(cleis: &Entity<CleisApp>, window: &mut Window, cx: &mut gpui_kit::App) -> AnyElement {
    cleis.update(cx, |app, cx| {
        if let Some(s) = app.session() {
            s.tab = Tab::Billing;
        }
        app.ensure_billing(window, cx);
        let t = app.tokens(cx).clone();
        let Some(s) = app.session() else {
            return div().into_any_element();
        };
        let page = reelin_socle::screens::billing::page(s, &t, window, cx).into_any_element();
        let dialog = reelin_socle::screens::billing::dialog(s, &t, cx);
        if !s.billing.ui.boxes.want.borrow().is_empty() {
            cx.notify();
        }
        // Les menus du clic droit de Cleis (lignes de la facturation, dossiers du catalogue).
        let dehors = reelin_socle::screens::ctx::outside(s, cx);
        let menu = reelin_socle::screens::ctx::render(s, &t, window, cx);
        div()
            .size_full()
            .relative()
            .flex()
            .child(page)
            .children(dialog)
            .children(dehors)
            .children(menu)
            .into_any_element()
    })
}

/// L'écran Contacts de Cleis dans Reelin (D-38) : dossiers de contacts (Prospection compris),
/// étiquettes, types, colonnes, import, doublons.
pub fn contacts(
    cleis: &Entity<CleisApp>,
    window: &mut Window,
    cx: &mut gpui_kit::App,
) -> AnyElement {
    cleis.update(cx, |app, cx| {
        if let Some(s) = app.session() {
            s.tab = Tab::Contacts;
        }
        app.ensure_contact_editor(window, cx);
        app.ensure_org_inputs(window, cx);
        app.ensure_addresses(cx);
        let t = app.tokens(cx).clone();
        let Some(s) = app.session() else {
            return div().into_any_element();
        };
        let page = reelin_socle::screens::contacts::page(s, &t, window, cx).into_any_element();
        let dehors = reelin_socle::screens::ctx::outside(s, cx);
        let menu = reelin_socle::screens::ctx::render(s, &t, window, cx);
        div()
            .size_full()
            .relative()
            .flex()
            .child(page)
            .children(dehors)
            .children(menu)
            .into_any_element()
    })
}

/// Les Réglages de Cleis dans Reelin (D-38) : sa navigation et ses pages, sans ce qui ne sert
/// pas à Reelin, avec la page Prospection (`corps`) et la carte des versions de Reelin.
pub fn reglages(
    cleis: &Entity<CleisApp>,
    corps: Option<AnyElement>,
    versions: gpui_kit::Div,
    window: &mut Window,
    cx: &mut gpui_kit::App,
) -> AnyElement {
    cleis.update(cx, |app, cx| {
        if let Some(s) = app.session() {
            s.tab = Tab::Settings;
        }
        app.ensure_billing(window, cx);
        let t = app.tokens(cx).clone();
        let reelin_socle::app::Phase::Main(s) = &app.phase else {
            return div().into_any_element();
        };
        let extra = reelin_socle::screens::settings::ReelinExtra {
            group: "Reelin".into(),
            pages: vec![
                ("user", crate::screens::reglages::PROFIL),
                ("target", crate::screens::reglages::PAGE),
                ("palette", crate::screens::reglages::MARQUES),
                ("image", crate::screens::reglages::HABILLAGE),
                ("calendar", crate::screens::reglages::EXERCICE),
                ("building", crate::screens::reglages::ENTREPRISES),
            ],
            body: corps,
        };
        let page = reelin_socle::screens::settings::reelin_page(
            extra,
            s,
            &app.autofill,
            &app.path,
            &app.cloud_hosts,
            Some(versions),
            &t,
            window,
            cx,
        );
        let dialog = reelin_socle::screens::billing::dialog(s, &t, cx);
        div()
            .size_full()
            .relative()
            .flex()
            .child(page)
            .children(dialog)
            .into_any_element()
    })
}

/// Change de vue de la facturation (onglet de Reelin choisi).
pub fn aller(cleis: &Entity<CleisApp>, view: View, cx: &mut gpui_kit::App) {
    cleis.update(cx, |app, cx| {
        if let Some(s) = app.session() {
            s.tab = Tab::Billing;
            s.billing.ui.view = view;
        }
        cx.notify();
    });
}
