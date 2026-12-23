//! La connexion de Reelin à son entreprise (plan `memoire/plan-connexion.md`, L-11) : la seule
//! porte entre Reelin et le serveur. Elle ouvre l'entreprise (le bac à sable, gardé sur le poste
//! et sans serveur ; ou une entreprise rejointe sur son serveur, dont rien ne reste sur le poste),
//! dit où en est la connexion (`Etat`), quels onglets la règle de l'organisation verrouille, et
//! relance le serveur. Le reste de Reelin ne regarde que cet état.

use crate::app::Onglet;
use crate::entreprise::Lieu;
use cleis_core::org::AccessWith;
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, Entity, Window, div, px};
use reelin_socle::app::{Phase, SocleApp, Tab};
use reelin_socle::hors_disque::{Etape, HorsDisque};
use reelin_socle::i18n::tr_dynamic;
use reelin_socle::ui::{self, NoDrag};
use std::path::PathBuf;

/// Où en est la connexion à l'entreprise.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Etat {
    /// Le bac à sable : sur le poste, sans serveur, jamais verrouillé.
    BacASable,
    /// L'entreprise de ce poste pas encore ouverte : accueil (la rejoindre) ou mot de passe.
    AOuvrir,
    /// Ouverte ici, première lecture du serveur en cours.
    Connexion,
    /// Le serveur n'a pas répondu et rien n'est encore lu (`erreur` : sa raison ; `essai_dans` :
    /// secondes avant le prochain essai).
    Injoignable { erreur: String, essai_dans: i64 },
    /// Trop d'essais du code : un administrateur doit débloquer l'accès.
    Bloquee,
    /// Ouverte ; `verrou` : la règle de l'organisation demande son code (onglets fermés selon
    /// `verrouille`).
    Ouverte { verrou: bool },
}

/// L'état de la connexion de l'entreprise ouverte dans `cleis`.
pub fn etat(lieu: Lieu, cleis: &Entity<SocleApp>, cx: &gpui_kit::App) -> Etat {
    if lieu == Lieu::Essai {
        return Etat::BacASable;
    }
    let Phase::Main(s) = &cleis.read(cx).phase else {
        return Etat::AOuvrir;
    };
    let Some(o) = s.org.as_ref() else {
        return Etat::Ouverte { verrou: false };
    };
    if o.pin.as_ref().is_some_and(|p| p.locked) {
        return Etat::Bloquee;
    }
    if o.state.is_none() {
        // Le serveur demande le code avant de rien donner : tout est fermé derrière la carte.
        if o.pin.is_some() {
            return Etat::Ouverte { verrou: true };
        }
        return match &o.error {
            Some(e) => {
                let depuis = o.last_attempt.map_or(0, |t| cleis_core::now() - t);
                Etat::Injoignable {
                    erreur: e.clone(),
                    essai_dans: (reelin_socle::org::SYNC_EVERY_SECS - depuis).max(0),
                }
            }
            None => Etat::Connexion,
        };
    }
    Etat::Ouverte {
        verrou: o.pin.is_some() || o.offline_locked,
    }
}

/// La partie de la règle de l'organisation (`LockParts` de Seamline, commune à Cleis et Reelin)
/// qui ferme un onglet de Reelin (maquette « DeverrouillageOnglets », validée le 21/12).
pub fn partie(o: Onglet) -> &'static str {
    match o {
        Onglet::Dossiers | Onglet::Pilotage => "billing",
        Onglet::Contacts | Onglet::Prospection => "contacts",
        Onglet::Journee => "calendar",
    }
}

/// Si l'onglet `o` est fermé maintenant par la règle de l'organisation. Avant toute lecture du
/// serveur, tout est fermé derrière la carte.
pub fn verrouille(cleis: &Entity<SocleApp>, o: Onglet, cx: &gpui_kit::App) -> bool {
    let Phase::Main(s) = &cleis.read(cx).phase else {
        return false;
    };
    let Some(org) = s.org.as_ref() else {
        return false;
    };
    if org.pin.is_some() && org.state.is_none() {
        return true;
    }
    org.closes(partie(o))
}

/// Les onglets fermés en ce moment (pour le texte de la carte).
pub fn onglets_verrouilles(cleis: &Entity<SocleApp>, cx: &gpui_kit::App) -> Vec<Onglet> {
    Onglet::TOUS
        .into_iter()
        .filter(|o| verrouille(cleis, *o, cx))
        .collect()
}

/// Comment le code est demandé (PIN, mot de passe, Touch ID ou Windows Hello).
pub fn demande(cleis: &Entity<SocleApp>, cx: &gpui_kit::App) -> Option<AccessWith> {
    let Phase::Main(s) = &cleis.read(cx).phase else {
        return None;
    };
    s.org.as_ref()?.pin.as_ref().map(|p| p.with)
}

/// Le passage de ce poste sur le serveur, tant que sa carte est à montrer.
pub fn passage(cleis: &Entity<SocleApp>, cx: &gpui_kit::App) -> Option<HorsDisque> {
    let Phase::Main(s) = &cleis.read(cx).phase else {
        return None;
    };
    s.hors_disque.clone().filter(|h| !h.ferme)
}

/// Ferme la carte du passage (le passage, lui, continue s'il n'est pas fini).
pub fn fermer_passage(cleis: &Entity<SocleApp>, cx: &mut gpui_kit::App) {
    cleis.update(cx, |a, cx| {
        if let Some(h) = a.session().and_then(|s| s.hors_disque.as_mut()) {
            h.ferme = true;
        }
        cx.notify();
    });
}

/// Si le passage est fini (la carte se ferme alors d'un clic, sans rien attendre).
pub fn passage_fini(h: &HorsDisque) -> bool {
    h.etape == Etape::Fini
}

/// Relance tout de suite la connexion au serveur.
pub fn reessayer(cleis: &Entity<SocleApp>, cx: &mut gpui_kit::App) {
    cleis.update(cx, |a, cx| {
        if let Some(o) = a.session().and_then(|s| s.org.as_mut()) {
            o.busy = false;
        }
        a.org_sync(None, cx);
        cx.notify();
    });
}

/// La carte du code de l'organisation (celle du socle : PIN, mot de passe, Touch ID ou Windows
/// Hello), pour un onglet verrouillé ; ses cases sont faites ici, au dessin.
pub fn carte_code(
    cleis: &Entity<SocleApp>,
    window: &mut Window,
    cx: &mut gpui_kit::App,
) -> Option<AnyElement> {
    cleis.update(cx, |app, cx| {
        let key = app.session()?.org.as_ref()?.m.key();
        if let Some(s) = app.session() {
            s.org_card = Some(key);
            s.tab = Tab::Billing;
        }
        app.ensure_org_inputs(window, cx);
        let t = app.tokens(cx).clone();
        let s = app.session()?;
        let o = s.org.as_ref()?;
        o.pin.as_ref()?;
        Some(reelin_socle::screens::org::pin_card(o, &t, window, cx).into_any_element())
    })
}

/// Plus d'onglet verrouillé : la carte ne nomme plus l'organisation.
pub fn oublier_carte(cleis: &Entity<SocleApp>, cx: &mut gpui_kit::App) {
    cleis.update(cx, |app, _| {
        if let Some(s) = app.session()
            && s.org_card.is_some()
        {
            s.org_card = None;
        }
    });
}

fn chemin(demo: bool) -> PathBuf {
    if demo {
        // Un coffre par ouverture : deux démonstrations du même processus (les essais) ne se
        // marchent pas dessus.
        static OUVERTURES: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = OUVERTURES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        return std::env::temp_dir().join(format!(
            "reelin-facturation-{}-{n}.cleis",
            std::process::id()
        ));
    }
    directories::ProjectDirs::from("fr", "Alunites", "Reelin")
        .map(|d| d.data_dir().join("reelin-facturation-test.cleis"))
        .unwrap_or_else(|| std::env::temp_dir().join("reelin-facturation-test.cleis"))
}

/// Ouvre la facturation de Cleis dans une entité à elle, que Reelin dessine dans ses onglets.
pub fn ouvrir_bac_a_sable<V: 'static>(
    demo: bool,
    forced: Option<reelin_socle::theme::Mode>,
    window: &mut Window,
    cx: &mut Context<V>,
) -> anyhow::Result<Entity<SocleApp>> {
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
        let mut app = SocleApp::new(p, forced, window, cx);
        // Comme la démonstration de Cleis : ni raccourcis du système, ni mise à jour.
        app.demo = true;
        app.nom_reel = !demo;
        app.no_shortcuts = true;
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
                reelin_socle::demo::projects(s);
                reelin_socle::demo::billing(s);
            } else {
                reelin_socle::reelin::rattacher_facturation(s);
                reelin_socle::billing::reload(s);
            }
            s.tab = Tab::Billing;
        }
        app.load_pages();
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
/// (mot de passe du coffre, adresse du serveur et code d'invitation) ; organisation ajoutée
/// depuis les Réglages : le mot de passe habituel seulement ; ensuite : l'écran d'ouverture. Ni données fictives, ni raccourcis du système, ni remplissage.
pub fn ouvrir_entreprise<V: 'static>(
    forced: Option<reelin_socle::theme::Mode>,
    window: &mut Window,
    cx: &mut Context<V>,
) -> anyhow::Result<Entity<SocleApp>> {
    let path = crate::entreprise::chemin_reel();
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d)?;
    }
    let existe = path.exists();
    let app = cx.new(|cx| {
        let mut app = SocleApp::new(path, forced, window, cx);
        app.embedded = true;
        app.nom_reel = true;
        app.no_shortcuts = true;
        // Les mises à jour sont celles de Reelin.
        app.update.enabled = false;
        reelin_socle::i18n::set_language("fr");
        if existe {
            app.show_unlock(window, cx);
        } else if let Some(a) = crate::entreprise::attente(&crate::entreprise::coffre_actif()) {
            app.show_welcome_for(
                reelin_socle::screens::org::JoinAsk {
                    org: a.organisation,
                    address: a.adresse,
                    code: a.code,
                    name: a.nom,
                    email: a.email,
                },
                a.habituel.as_deref().map(crate::entreprise::chemin_coffre),
                window,
                cx,
            );
        } else {
            app.show_welcome(window, cx);
        }
        app
    });
    Ok(app)
}

/// À l'ouverture du vrai coffre : l'anglais des préférences de Cleis remplacé par le français,
/// le violet de la charte tant qu'aucune couleur n'est choisie, l'onglet de la facturation.
pub fn apres_ouverture(app: &mut SocleApp, cx: &mut Context<SocleApp>) {
    reelin_socle::i18n::set_language("fr");
    if let Some(s) = app.session() {
        s.prefs.language = "fr".into();
        s.tab = Tab::Billing;
    }
    app.load_pages();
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
    cleis: &Entity<SocleApp>,
    window: &mut Window,
    cx: &mut gpui_kit::App,
) -> Vec<AnyElement> {
    use reelin_socle::screens::{folders, org, pin, security, trash};
    use reelin_socle::ui::dialog_in;
    cleis.update(cx, |app, cx| {
        let t = app.tokens(cx).clone();
        let Some(s) = app.session() else {
            return vec![];
        };
        let confirmer = s.confirm.as_ref().map(|c| trash::dialog(c, &t, cx));
        let securite = s
            .security
            .dialog
            .as_ref()
            .map(|d| security::dialog(d, &t, cx));
        [
            confirmer.map(|d| dialog_in("dlg-confirm", d).into_any_element()),
            securite.map(|d| dialog_in("dlg-security", d).into_any_element()),
            org::dialog(s, &t, cx).map(|d| dialog_in("dlg-org", d).into_any_element()),
            folders::dialog(s, &t, cx).map(|d| dialog_in("dlg-folder", d).into_any_element()),
            pin::setup_dialog(s, &t, window, cx).map(|d| d.into_any_element()),
        ]
        .into_iter()
        .flatten()
        .collect()
    })
}

/// Le voyant de connexion au serveur de Cleis (vert : synchronisé, orange : serveur non joint,
/// gris : connexion en cours ; un clic relance la synchronisation), pour la barre de Reelin.
pub fn voyant(
    cleis: &Entity<SocleApp>,
    illisibles: usize,
    cx: &mut gpui_kit::App,
) -> Option<AnyElement> {
    cleis.update(cx, |app, cx| {
        let t = app.tokens(cx).clone();
        let o = app.session()?.org.as_ref()?;
        let adresse = &o.m.address;
        let (couleur, texte) = if o.busy && o.local.last_ok.is_none() {
            (t.text_faint, format!("Connexion à {adresse}"))
        } else if o.error.is_some() || o.offline_locked {
            let raison = o.error.as_ref().map(|e| tr_dynamic(e));
            let raison = raison.map(|e| format!(" : {e}")).unwrap_or_default();
            (t.warning_text, format!("{adresse} non joint{raison}"))
        } else {
            let quand = o.local.last_ok.map_or(String::new(), |ts| {
                let il_y_a = reelin_socle::format::when(ts, cleis_core::now());
                format!(" · {il_y_a}")
            });
            (t.success_text, format!("Synchronisé avec {adresse}{quand}"))
        };
        let s = app.session()?;
        let mut texte = texte;
        let mut couleur = couleur;
        match reelin_socle::attente::combien(s) {
            0 => {}
            1 => texte.push_str(" · 1 changement non envoyé, gardé sur ce poste"),
            n => texte.push_str(&format!(
                " · {n} changements non envoyés, gardés sur ce poste"
            )),
        }
        let illisibles = s.billing.illisibles.len() + illisibles;
        if illisibles > 0 {
            couleur = t.warning_text;
            texte.push_str(&format!(
                " · {illisibles} fiche(s) d'une version plus récente : mettez Reelin à jour"
            ));
        }
        Some(
            div()
                .id("sync-status")
                .no_drag()
                .size(px(20.))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .tooltip(ui::tip(texte))
                .on_click(cx.listener(|this, _, _, cx| this.org_sync(None, cx)))
                .child(div().size(px(6.)).rounded_full().bg(couleur))
                .into_any_element(),
        )
    })
}
