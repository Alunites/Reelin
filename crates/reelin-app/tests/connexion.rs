//! La connexion de Reelin à son entreprise (`reelin_app::connexion`, maquettes du 21/12) contre
//! un vrai `seamline-server` sur 127.0.0.1 : entreprise ouverte, onglets fermés par la règle de
//! l'organisation selon leur partie, serveur arrêté au lancement suivant (carte « Serveur
//! injoignable », rien sur le poste). Données fictives.

use gpui_kit::test::TestWindowExt;
use gpui_kit::{
    AppContext, Bounds, Entity, Point, TestAppContext, WindowBounds, WindowHandle, WindowOptions,
    base::Root, px, size,
};
use reelin_app::app::Onglet;
use reelin_app::connexion::{self, Etat};
use reelin_app::entreprise::Lieu;
use reelin_socle::app::{Phase, SocleApp};
use std::path::{Path, PathBuf};

const MOT_DE_PASSE: &str = "correct horse battery staple";

fn ouvrir(cx: &mut TestAppContext, chemin: &Path) -> (WindowHandle<Root>, Entity<SocleApp>) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        cx.set_reduce_motion(true);
        reelin_socle::theme::apply(&reelin_socle::theme::Appearance::default(), cx);
        let opts = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds {
                origin: Point::default(),
                size: size(px(1440.), px(2000.)),
            })),
            ..Default::default()
        };
        let chemin = chemin.to_owned();
        let (w, app) = gpui_kit::open_window(opts, cx, move |window, cx| {
            cx.new(|cx| {
                let mut a = SocleApp::new(chemin, None, window, cx);
                a.no_shortcuts = true;
                a
            })
        })
        .expect("fenêtre");
        (w.downcast::<Root>().expect("racine"), app)
    })
}
fn agir(
    cx: &mut TestAppContext,
    h: WindowHandle<Root>,
    f: impl FnOnce(&mut gpui_kit::Window, &mut gpui_kit::App),
) {
    cx.update_window(h.into(), |_, w, cx| f(w, cx)).unwrap();
    cx.run_until_parked();
}

/// Un serveur dans son fil ; rend son adresse, le premier code d'invitation et de quoi l'arrêter.
fn serveur(dir: PathBuf) -> (String, String, tokio::sync::oneshot::Sender<()>) {
    let code = seamline_server::App::init(&dir, "Exemple Studio", &[]).unwrap();
    let app = seamline_server::App::open(&dir).unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    let (stop, arret) = tokio::sync::oneshot::channel::<()>();
    std::thread::spawn(move || {
        let rt = tokio::runtime::Runtime::new().unwrap();
        rt.block_on(async move {
            let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            tx.send(l.local_addr().unwrap().to_string()).unwrap();
            seamline_server::serve(app, l, async {
                let _ = arret.await;
            })
            .await
            .unwrap();
        });
    });
    (rx.recv().unwrap(), code, stop)
}

/// L'invitation est lue une fois la frappe arrêtée : attend la réponse du serveur, vrai, et donc
/// plus ou moins rapide selon la charge du poste.
fn lire_invitation(cx: &mut TestAppContext, h: WindowHandle<Root>, champ: &'static str) {
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(400));
    for _ in 0..200 {
        cx.run_until_parked();
        let la = cx
            .update_window(h.into(), |_, w, cx| {
                w.render_frame(cx);
                w.try_find(champ).is_some()
            })
            .unwrap();
        if la {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    panic!("invitation sans réponse");
}

fn synchroniser(cx: &mut TestAppContext, app: &Entity<SocleApp>) {
    for _ in 0..8 {
        app.update(cx, |a, cx| a.org_sync(None, cx));
        cx.run_until_parked();
    }
}
fn premier_lancement(
    cx: &mut TestAppContext,
    h: WindowHandle<Root>,
    app: &Entity<SocleApp>,
    addr: &str,
    code: &str,
) {
    agir(cx, h, |w, cx| w.click("org-server", cx));
    agir(cx, h, |w, cx| {
        w.click("org-address", cx);
        w.input(addr, cx);
        w.click("org-code", cx);
        w.input(code, cx);
    });
    // L'invitation est lue une fois la frappe arrêtée.
    lire_invitation(cx, h, "org-name");
    agir(cx, h, |w, cx| {
        w.click("org-name", cx);
        w.input("Léa Martin", cx);
        w.click("org-email", cx);
        w.input("lea@example-studio.com", cx);
    });
    agir(cx, h, |w, cx| {
        w.click("new-password", cx);
        w.input(MOT_DE_PASSE, cx);
        w.click("confirm-password", cx);
        w.input(MOT_DE_PASSE, cx);
        w.click("create", cx);
    });
    // La clé de récupération est proposée une fois ; Reelin dessine ce dialogue, l'essai le ferme.
    app.update(cx, |a, cx| {
        let s = a.session().expect("coffre ouvert");
        assert!(matches!(
            s.security.dialog,
            Some(reelin_socle::screens::security::SecDialog::RecoveryKey(_))
        ));
        s.security.dialog = None;
        cx.notify();
    });
    cx.run_until_parked();
}
fn unlock(cx: &mut TestAppContext, h: WindowHandle<Root>, app: &Entity<SocleApp>) {
    agir(cx, h, |w, cx| {
        w.click("master-password", cx);
        w.input(MOT_DE_PASSE, cx);
        w.click("unlock", cx);
    });
    // L'empreinte du mot de passe (Argon2id) se calcule en fond.
    for _ in 0..200 {
        cx.run_until_parked();
        if app.read_with(cx, |a, _| matches!(a.phase, Phase::Main(_))) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    panic!("coffre resté fermé");
}

fn etat(cx: &mut TestAppContext, app: &Entity<SocleApp>) -> Etat {
    cx.read(|cx| connexion::etat(Lieu::Reel, app, cx))
}

fn fermes(cx: &mut TestAppContext, app: &Entity<SocleApp>) -> Vec<Onglet> {
    cx.read(|cx| connexion::onglets_verrouilles(app, cx))
}

#[gpui_kit::test]
fn connexion_a_l_entreprise(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let (addr, code, stop) = serveur(dir.path().join("srv"));
    let chemin = dir.path().join("reelin.cleis");
    let (h, app) = ouvrir(cx, &chemin);
    cx.run_until_parked();
    assert_eq!(etat(cx, &app), Etat::AOuvrir);
    premier_lancement(cx, h, &app, &addr, &code);
    synchroniser(cx, &app);
    assert_eq!(etat(cx, &app), Etat::Ouverte { verrou: false });
    assert!(fermes(cx, &app).is_empty());

    // La règle de l'organisation ferme la facturation seulement : Dossiers et Pilotage.
    app.update(cx, |a, cx| {
        if let Phase::Main(s) = &mut a.phase
            && let Some(o) = s.org.as_mut()
        {
            o.pin = Some(reelin_socle::org::PinPrompt::new(6));
            o.local.lock_parts = Some(cleis_core::org::LockParts {
                vault: false,
                library: false,
                contacts: false,
                calendar: false,
                mail: false,
                billing: true,
            });
        }
        cx.notify();
    });
    assert_eq!(etat(cx, &app), Etat::Ouverte { verrou: true });
    assert_eq!(fermes(cx, &app), vec![Onglet::Dossiers, Onglet::Pilotage]);
    // La carte du code (celle du socle) se dessine pour un onglet fermé.
    agir(cx, h, |w, cx| {
        assert!(connexion::carte_code(&app, w, cx).is_some());
    });
    // Toute l'organisation fermée (règle sans onglets choisis).
    app.update(cx, |a, _| {
        if let Phase::Main(s) = &mut a.phase
            && let Some(o) = s.org.as_mut()
        {
            o.local.lock_parts = None;
        }
    });
    assert_eq!(fermes(cx, &app).len(), Onglet::TOUS.len());
    app.update(cx, |a, _| {
        if let Phase::Main(s) = &mut a.phase
            && let Some(o) = s.org.as_mut()
        {
            o.pin = None;
        }
    });
    assert!(fermes(cx, &app).is_empty());

    // Lancement suivant, serveur arrêté : rien n'est lu, carte « Serveur injoignable ».
    let _ = stop.send(());
    std::thread::sleep(std::time::Duration::from_millis(200));
    let (h2, app2) = ouvrir(cx, &chemin);
    cx.run_until_parked();
    assert_eq!(etat(cx, &app2), Etat::AOuvrir);
    unlock(cx, h2, &app2);
    app2.update(cx, |a, cx| a.org_sync(None, cx));
    cx.run_until_parked();
    match etat(cx, &app2) {
        Etat::Injoignable { essai_dans, .. } => assert!((0..=30).contains(&essai_dans)),
        e => panic!("attendu : serveur injoignable, reçu {e:?}"),
    }
    // Un poste qui n'avait rien sur le disque n'a pas de passage à montrer.
    assert!(cx.read(|cx| connexion::passage(&app2, cx)).is_none());
}

/// Une deuxième organisation, ajoutée depuis les Réglages : son serveur et son code déjà connus,
/// seul le mot de passe habituel est demandé, et il ouvre aussi le nouveau coffre.
#[gpui_kit::test]
fn organisation_ajoutee(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let (addr, code, _stop) = serveur(dir.path().join("srv"));
    let habituel = dir.path().join("reelin.cleis");
    let (h, app) = ouvrir(cx, &habituel);
    cx.run_until_parked();
    premier_lancement(cx, h, &app, &addr, &code);

    let (addr2, code2, _stop2) = serveur(dir.path().join("srv2"));
    let ajoute = dir.path().join("reelin-2.cleis");
    let (h2, app2) = ouvrir(cx, &ajoute);
    cx.run_until_parked();
    agir(cx, h2, |w, cx| {
        app2.update(cx, |a, cx| {
            a.show_welcome_for(
                reelin_socle::screens::org::JoinAsk {
                    org: "Exemple Studio".into(),
                    address: addr2.clone(),
                    code: code2,
                    name: "Léa Martin".into(),
                    email: "lea@example-studio.com".into(),
                },
                Some(habituel.clone()),
                w,
                cx,
            )
        });
    });
    lire_invitation(cx, h2, "usual-password");

    // Un autre mot de passe que celui du poste : refusé, aucun coffre créé.
    let essayer = |cx: &mut TestAppContext, mot: &str| {
        app2.update(cx, |a, _| {
            if let Phase::Welcome(w) = &mut a.phase {
                w.error = None;
            }
        });
        agir(cx, h2, |w, cx| {
            app2.update(cx, |a, cx| {
                if let Phase::Welcome(p) = &mut a.phase {
                    p.password.update(cx, |i, cx| i.set_value("", w, cx));
                }
            });
            w.click("usual-password", cx);
            w.input(mot, cx);
            w.click("open-added", cx);
        });
        for _ in 0..200 {
            cx.run_until_parked();
            let attend = app2.read_with(
                cx,
                |a, _| matches!(&a.phase, Phase::Welcome(w) if w.busy || w.error.is_none()),
            );
            if !attend {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        panic!("ouverture sans réponse");
    };
    essayer(cx, "un autre mot de passe");
    app2.read_with(cx, |a, _| match &a.phase {
        Phase::Welcome(w) => assert!(w.error.is_some()),
        _ => panic!("ouvert avec un mauvais mot de passe"),
    });
    assert!(!ajoute.exists());

    essayer(cx, MOT_DE_PASSE);
    app2.update(cx, |a, _| {
        let s = a.session().expect("coffre ouvert");
        let o = s.org.as_ref().expect("organisation rejointe");
        assert_eq!(o.m.address, addr2);
    });
    let (h3, app3) = ouvrir(cx, &ajoute);
    cx.run_until_parked();
    unlock(cx, h3, &app3);
}

#[test]
fn parties_des_onglets() {
    assert_eq!(connexion::partie(Onglet::Dossiers), "billing");
    assert_eq!(connexion::partie(Onglet::Pilotage), "billing");
    assert_eq!(connexion::partie(Onglet::Contacts), "contacts");
    assert_eq!(connexion::partie(Onglet::Prospection), "contacts");
    assert_eq!(connexion::partie(Onglet::Journee), "calendar");
}
