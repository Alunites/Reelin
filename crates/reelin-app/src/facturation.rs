//! La facturation de Cleis (lot 70, D-245), reprise telle quelle : ses écrans, ses données et ses
//! règles tournent dans Reelin (D-32). Dossiers, devis, factures, avoirs, Factur-X, achats,
//! catalogue, taux, coûts, marges et relances viennent du socle de Reelin (`crates/reelin-socle`), repris de Cleis et maintenu ici.
//!
//! Version de test : un coffre de Cleis rempli du jeu de démonstration de Cleis (données fictives),
//! gardé sur ce poste d'une ouverture à l'autre. Le branchement au serveur remplacera ce coffre.

use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, Entity, Window, div};
use reelin_socle::app::{CleisApp, Tab};
use reelin_socle::screens::billing::View;
use std::path::PathBuf;

fn chemin(demo: bool) -> PathBuf {
    if demo {
        return std::env::temp_dir()
            .join(format!("reelin-facturation-{}.cleis", std::process::id()));
    }
    directories::ProjectDirs::from("fr", "Alunites", "Reelin")
        .map(|d| d.data_dir().join("reelin-facturation-test.cleis"))
        .unwrap_or_else(|| std::env::temp_dir().join("reelin-facturation-test.cleis"))
}

/// Ouvre la facturation de Cleis dans une entité à elle, que Reelin dessine dans ses onglets.
pub fn ouvrir<V: 'static>(
    demo: bool,
    mode: reelin_socle::theme::Mode,
    window: &mut Window,
    cx: &mut Context<V>,
) -> anyhow::Result<Entity<CleisApp>> {
    let path = chemin(demo);
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d)?;
    }
    let neuf = !path.exists();
    if neuf {
        reelin_socle::demo::create(&path)?;
    }
    let vault = cleis_store::LockedVault::open(&path)?.unlock(reelin_socle::demo::PASSWORD)?;
    let p = path.clone();
    let app = cx.new(|cx| {
        let mut app = CleisApp::new(p, Some(mode), window, cx);
        // Comme la démonstration de Cleis : ni raccourcis du système, ni remplissage, ni mise à jour.
        app.demo = true;
        app.no_shortcuts = true;
        app.autofill.dry_run = Some(vec![]);
        app.update.enabled = false;
        app.enter(vault, window, cx);
        // Cleis prend la langue de ses préférences à l'ouverture : Reelin est en français.
        reelin_socle::i18n::set_language("fr");
        if let Some(s) = app.session() {
            s.prefs.language = "fr".into();
            // L'organisation de démonstration (en mémoire) ; les espaces Facturation et
            // Admins, eux, restent dans le coffre après la première ouverture.
            reelin_socle::demo::org(s);
            if neuf {
                reelin_socle::demo::library(s);
                reelin_socle::demo::billing(s);
            } else {
                reelin_socle::billing::reload(s);
            }
            s.tab = Tab::Billing;
        }
        app.load_library();
        app
    });
    Ok(app)
}

/// Une vue de la facturation de Cleis, dessinée dans la scène de Reelin.
pub fn vue(cleis: &Entity<CleisApp>, window: &mut Window, cx: &mut gpui_kit::App) -> AnyElement {
    cleis.update(cx, |app, cx| {
        // Les réglages de facturation sont une page des Réglages de Cleis : montrés ici.
        let reglages = app
            .session()
            .is_some_and(|s| s.tab == Tab::Settings && s.settings_page == "Billing");
        if !reglages && let Some(s) = app.session() {
            s.tab = Tab::Billing;
        }
        app.ensure_billing(window, cx);
        let t = app.tokens(cx).clone();
        let Some(s) = app.session() else {
            return div().into_any_element();
        };
        let page = if reglages {
            div()
                .size_full()
                .flex()
                .flex_col()
                .child(
                    div().px(gpui_kit::px(24.)).pt(gpui_kit::px(16.)).child(
                        reelin_socle::ui::button(
                            "bill-retour",
                            &t,
                            reelin_socle::ui::BtnKind::Ghost,
                            false,
                        )
                        .child("‹ Facturation")
                        .on_click(cx.listener(|app, _, _, cx| {
                            if let Some(s) = app.session() {
                                s.tab = Tab::Billing;
                            }
                            cx.notify();
                        })),
                    ),
                )
                .child(
                    div()
                        .id("bill-reglages")
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .child(reelin_socle::screens::bill_rates::settings_page(s, &t, cx)),
                )
                .into_any_element()
        } else {
            reelin_socle::screens::billing::page(s, &t, window, cx).into_any_element()
        };
        let dialog = reelin_socle::screens::billing::dialog(s, &t, cx);
        if !s.billing.ui.boxes.want.borrow().is_empty() {
            cx.notify();
        }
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

/// Le bouton principal de la vue ouverte (comme dans la barre du haut de Cleis).
pub fn bouton_principal(
    cleis: &Entity<CleisApp>,
    cx: &mut gpui_kit::App,
) -> Option<(&'static str, &'static str)> {
    cleis.update(cx, |app, _| {
        let s = app.session()?;
        reelin_socle::billing::space(s)?;
        match s.billing.ui.view {
            View::Projects(_) | View::Project(_) | View::Overview => {
                Some(("reelin-new-dossier", "Nouveau dossier"))
            }
            View::Quotes | View::Quote(_) => Some(("bill-new-quote", "Nouveau devis")),
            View::Invoices => Some(("bill-new-invoice-top", "Nouvelle facture")),
            View::Purchases => Some(("bill-new-purchase", "Nouvel achat")),
            _ => None,
        }
    })
}
