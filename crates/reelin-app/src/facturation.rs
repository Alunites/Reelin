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
    forced: Option<reelin_socle::theme::Mode>,
    window: &mut Window,
    cx: &mut Context<V>,
) -> anyhow::Result<Entity<CleisApp>> {
    let path = chemin(demo);
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d)?;
    }
    // Démonstration : toujours un coffre neuf. Le fichier porte le numéro du processus, et un
    // numéro déjà servi rouvrirait le coffre d'une ancienne démonstration (14/12/2026).
    if demo {
        for ext in ["", "-wal", "-shm", ".device"] {
            let mut f = path.clone().into_os_string();
            f.push(ext);
            let _ = std::fs::remove_file(f);
        }
    }
    let neuf = !path.exists();
    if neuf {
        reelin_socle::demo::create(&path)?;
    }
    let vault = cleis_store::LockedVault::open(&path)?.unlock(reelin_socle::demo::PASSWORD)?;
    let p = path.clone();
    let app = cx.new(|cx| {
        let mut app = CleisApp::new(p, forced, window, cx);
        // Comme la démonstration de Cleis : ni raccourcis du système, ni remplissage, ni mise à jour.
        app.demo = true;
        app.nom_reel = !demo;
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
            // Le bac à sable (D-47) : son nom, et cet ordinateur seul parmi les appareils (le jeu
            // de Cleis en invente d'autres : « MAC-LEA », « PC-STUDIO »…).
            let nom_poste = if demo {
                "MAC-LEA · macOS 15".to_owned()
            } else {
                format!(
                    "{} · {}",
                    reelin_socle::org::computer_name(),
                    reelin_socle::org::os_name()
                )
            };
            if let Some(o) = s.org.as_mut() {
                o.m.name = "Bac à sable".into();
                if let Some(st) = o.state.as_mut() {
                    st.org.name = "Bac à sable".into();
                }
                o.ui.devices = Some(vec![cleis_core::org::DeviceView {
                    device: nom_poste,
                    last_active: cleis_core::now(),
                    remembered_until: None,
                    current: true,
                }]);
            }
            if !demo {
                let moi = reelin_socle::screens::devices::this_device(&path);
                for d in s.vault.devices().unwrap_or_default() {
                    if d.id != moi {
                        let _ = s.vault.purge_device(&d.id);
                    }
                }
            }
            if neuf {
                reelin_socle::demo::library(s);
                reelin_socle::demo::billing(s);
            } else {
                reelin_socle::reelin::rattacher_facturation(s);
                reelin_socle::billing::reload(s);
            }
            s.tab = Tab::Billing;
        }
        app.load_library();
        // Le violet de la charte des apps internes tant qu'aucune couleur n'est choisie ; le
        // thème et l'accent des Réglages s'appliquent à tout Reelin.
        app.update_prefs(
            |p| {
                if p.accent.is_none() {
                    p.accent = Some("#494a6a".into());
                }
            },
            cx,
        );
        app
    });
    Ok(app)
}

/// Le vrai coffre de ce poste (D-55) : à mot de passe, il rejoint l'organisation sur le serveur
/// Seamline. Premier lancement : l'écran d'accueil de Cleis, l'option « organisation » choisie
/// (mot de passe du coffre, adresse du serveur et code d'invitation) ; ensuite : l'écran
/// d'ouverture. Ni données fictives, ni raccourcis du système, ni remplissage.
pub fn ouvrir_reel<V: 'static>(
    forced: Option<reelin_socle::theme::Mode>,
    window: &mut Window,
    cx: &mut Context<V>,
) -> anyhow::Result<Entity<CleisApp>> {
    let path = crate::entreprise::chemin_reel();
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d)?;
    }
    let existe = path.exists();
    let app = cx.new(|cx| {
        let mut app = CleisApp::new(path, forced, window, cx);
        app.embedded = true;
        app.nom_reel = true;
        app.no_shortcuts = true;
        app.autofill.dry_run = Some(vec![]);
        // Les mises à jour sont celles de Reelin.
        app.update.enabled = false;
        reelin_socle::i18n::set_language("fr");
        if existe {
            app.show_unlock(window, cx);
        } else {
            app.show_welcome(window, cx);
            app.welcome_choose(reelin_socle::screens::welcome::Start::Org, window, cx);
        }
        app
    });
    Ok(app)
}

/// À l'ouverture du vrai coffre : l'anglais des préférences de Cleis remplacé par le français,
/// le violet de la charte tant qu'aucune couleur n'est choisie, l'onglet de la facturation.
pub fn apres_ouverture_reelle(app: &mut CleisApp, cx: &mut Context<CleisApp>) {
    reelin_socle::i18n::set_language("fr");
    if let Some(s) = app.session() {
        s.prefs.language = "fr".into();
        s.tab = Tab::Billing;
    }
    app.load_library();
    app.update_prefs(
        |p| {
            if p.accent.is_none() {
                p.accent = Some("#494a6a".into());
            }
            p.language = "fr".into();
        },
        cx,
    );
}

/// Les dialogues de la session (clé de récupération, organisation, dossiers, PIN), posés par
/// Reelin au-dessus de sa scène (D-55).
pub fn dialogues(
    cleis: &Entity<CleisApp>,
    window: &mut Window,
    cx: &mut gpui_kit::App,
) -> Vec<AnyElement> {
    cleis.update(cx, |app, cx| {
        let t = app.tokens(cx).clone();
        match app.session() {
            Some(s) => reelin_socle::screens::main::reelin_dialogs(s, &t, window, cx),
            None => vec![],
        }
    })
}

/// Le voyant de connexion au serveur de Cleis (vert : synchronisé, orange : serveur non joint,
/// gris : connexion en cours ; un clic relance la synchronisation), pour la barre de Reelin.
pub fn voyant(cleis: &Entity<CleisApp>, cx: &mut gpui_kit::App) -> Option<AnyElement> {
    cleis.update(cx, |app, cx| {
        let t = app.tokens(cx).clone();
        let s = app.session()?;
        s.org.as_ref()?;
        Some(reelin_socle::screens::main::sync_status(s, &t, cx).into_any_element())
    })
}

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
