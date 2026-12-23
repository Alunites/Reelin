//! L'organisation hors du disque (L-11) contre un vrai `seamline-server` sur 127.0.0.1. Un poste
//! qui la rejoint la garde en mémoire : son fichier ne tient rien d'elle, un nouveau lancement la
//! reprend du serveur. Un poste qui la tient dans son fichier (comme Reelin 0.7.7) la quitte :
//! effacée du fichier, relue en mémoire. Données fictives.

use gpui_kit::test::TestWindowExt;
use gpui_kit::{
    AppContext, Bounds, Entity, Point, TestAppContext, WindowBounds, WindowHandle, WindowOptions,
    base::Root, px, size,
};
use reelin_socle::app::{Phase, SocleApp};
use reelin_socle::hors_disque::Etape;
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

/// Un serveur dans son fil et son exécuteur ; rend son adresse et le premier code d'invitation.
fn serveur(dir: PathBuf) -> (String, String) {
    let code = seamline_server::App::init(&dir, "Exemple Studio", &[]).unwrap();
    let app = seamline_server::App::open(&dir).unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let rt = tokio::runtime::Runtime::new().unwrap();
        rt.block_on(async move {
            let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            tx.send(l.local_addr().unwrap().to_string()).unwrap();
            seamline_server::serve(app, l, std::future::pending())
                .await
                .unwrap();
        });
    });
    (rx.recv().unwrap(), code)
}

/// Des tours de synchronisation jusqu'à ce qu'il ne reste rien à faire avec le serveur.
fn synchroniser(cx: &mut TestAppContext, app: &Entity<SocleApp>) {
    for _ in 0..8 {
        app.update(cx, |a, cx| a.org_sync(None, cx));
        cx.run_until_parked();
    }
}

fn session<R>(
    cx: &mut TestAppContext,
    app: &Entity<SocleApp>,
    f: impl FnOnce(&reelin_socle::app::Session) -> R,
) -> R {
    app.read_with(cx, |a, _| match &a.phase {
        Phase::Main(s) => f(s),
        _ => panic!("coffre fermé"),
    })
}

/// Espaces et fiches de l'organisation dans le fichier du poste.
fn sur_disque(chemin: &Path) -> i64 {
    let c = rusqlite::Connection::open(chemin).unwrap();
    c.query_row(
        "SELECT (SELECT count(*) FROM spaces WHERE org IS NOT NULL)
              + (SELECT count(*) FROM records r JOIN spaces s ON s.id = r.space WHERE s.org IS NOT NULL)",
        [],
        |r| r.get::<_, i64>(0),
    )
    .unwrap()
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
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(400));
    cx.run_until_parked();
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

fn noms(cx: &mut TestAppContext, app: &Entity<SocleApp>) -> Vec<String> {
    session(cx, app, |s| {
        s.vault
            .entries()
            .unwrap()
            .iter()
            .map(|e| e.name.clone())
            .collect()
    })
}

fn ecrire(cx: &mut TestAppContext, app: &Entity<SocleApp>, espace: cleis_core::SpaceId, nom: &str) {
    app.update(cx, |a, cx| {
        if let Phase::Main(s) = &mut a.phase {
            s.vault
                .put_entry(&cleis_core::Entry::new(espace, nom))
                .unwrap();
        }
        cx.notify();
    });
}

#[gpui_kit::test]
fn organisation_hors_du_disque(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let (addr, code) = serveur(dir.path().join("srv"));
    let chemin = dir.path().join("reelin.cleis");
    let (h, app) = ouvrir(cx, &chemin);
    cx.run_until_parked();
    premier_lancement(cx, h, &app, &addr, &code);
    let cle = session(cx, &app, |s| s.org.as_ref().unwrap().m.key());

    // Poste qui rejoint : l'organisation en mémoire dès le premier tour.
    synchroniser(cx, &app);
    session(cx, &app, |s| {
        assert!(s.vault.is_volatile_org(&cle), "en mémoire");
        assert!(s.hors_disque.is_none(), "rien à déplacer");
    });
    let espace = app
        .update(cx, |a, cx| {
            a.org_new_contacts_space("Général".into(), false, cx)
        })
        .expect("l'espace de l'organisation");
    synchroniser(cx, &app);
    ecrire(cx, &app, espace, "Exemple Hébergement");
    synchroniser(cx, &app);
    session(cx, &app, |s| {
        assert!(!s.vault.org_has_dirty(&cle).unwrap(), "envoyée au serveur");
    });
    assert!(noms(cx, &app).iter().any(|n| n == "Exemple Hébergement"));
    assert_eq!(sur_disque(&chemin), 0, "rien d'elle dans le fichier");

    // Nouveau lancement : rien ici, tout revient du serveur.
    cx.update(|cx| cx.update_window(h.into(), |_, w, _| w.remove_window()))
        .unwrap();
    cx.run_until_parked();
    let (h, app) = ouvrir(cx, &chemin);
    cx.run_until_parked();
    unlock(cx, h, &app);
    synchroniser(cx, &app);
    assert!(
        noms(cx, &app).iter().any(|n| n == "Exemple Hébergement"),
        "relue du serveur"
    );
    assert_eq!(sur_disque(&chemin), 0);

    // Poste de Reelin 0.7.7 : l'organisation dans le fichier, tirée en entier à chaque tour.
    cx.update(|cx| cx.update_window(h.into(), |_, w, _| w.remove_window()))
        .unwrap();
    cx.run_until_parked();
    let (h, app) = ouvrir(cx, &chemin);
    cx.run_until_parked();
    unlock(cx, h, &app);
    app.update(cx, |a, _| {
        if let Phase::Main(s) = &mut a.phase {
            assert!(!s.vault.is_volatile_org(&cle), "pas encore de tour");
            // Un espace de l'organisation gardé dans le fichier par la version d'avant.
            let mut ancien = s.spaces[0].clone();
            ancien.id = cleis_core::SpaceId::new();
            ancien.name = "Ancien".into();
            s.vault.create_org_space(&cle, ancien).unwrap();
        }
    });
    assert!(
        sur_disque(&chemin) > 0,
        "l'organisation est dans le fichier"
    );
    app.update(cx, |a, cx| a.org_sync(None, cx));
    cx.run_until_parked();
    session(cx, &app, |s| {
        let h = s.hors_disque.as_ref().expect("le passage noté");
        assert_eq!(h.etape, Etape::Relecture, "effacée du fichier, relue");
        assert!(s.vault.is_volatile_org(&cle));
    });
    assert_eq!(sur_disque(&chemin), 0, "plus rien d'elle dans le fichier");
    synchroniser(cx, &app);
    session(cx, &app, |s| {
        assert_eq!(s.hors_disque.as_ref().unwrap().etape, Etape::Fini);
    });
    let vus = noms(cx, &app);
    assert!(vus.iter().any(|n| n == "Exemple Hébergement"), "{vus:?}");
    ecrire(cx, &app, espace, "Exemple Domaine");
    synchroniser(cx, &app);
    session(cx, &app, |s| {
        assert!(!s.vault.org_has_dirty(&cle).unwrap(), "envoyée");
    });
    assert_eq!(sur_disque(&chemin), 0);
}

/// Le fichier des changements non envoyés, à côté du coffre.
fn attente(chemin: &Path, cle: &str) -> PathBuf {
    PathBuf::from(format!("{}.attente-{cle}.json", chemin.display()))
}

/// Une modification faite puis l'app fermée avant l'envoi : elle repart à l'ouverture suivante.
#[gpui_kit::test]
fn changement_non_envoye_garde(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let (addr, code) = serveur(dir.path().join("srv"));
    let chemin = dir.path().join("reelin.cleis");
    let (h, app) = ouvrir(cx, &chemin);
    cx.run_until_parked();
    premier_lancement(cx, h, &app, &addr, &code);
    synchroniser(cx, &app);
    let cle = session(cx, &app, |s| s.org.as_ref().unwrap().m.key());
    let espace = app
        .update(cx, |a, cx| {
            a.org_new_contacts_space("Général".into(), false, cx)
        })
        .expect("l'espace de l'organisation");
    synchroniser(cx, &app);
    let f = attente(&chemin, &cle);
    app.update(cx, |a, _| a.garder_attente());
    assert!(!f.exists(), "tout est chez le serveur");

    ecrire(cx, &app, espace, "Exemple Coupure");
    session(cx, &app, |s| {
        assert_eq!(reelin_socle::attente::combien(s), 1)
    });
    app.update(cx, |a, _| a.garder_attente());
    let garde = std::fs::read_to_string(&f).expect("gardé à côté du coffre");
    assert!(
        !garde.contains("Coupure"),
        "scellé, illisible sur le disque"
    );
    cx.update(|cx| cx.update_window(h.into(), |_, w, _| w.remove_window()))
        .unwrap();
    cx.run_until_parked();

    let (h, app) = ouvrir(cx, &chemin);
    cx.run_until_parked();
    unlock(cx, h, &app);
    synchroniser(cx, &app);
    assert!(
        noms(cx, &app).iter().any(|n| n == "Exemple Coupure"),
        "parti à l'ouverture suivante, puis relu"
    );
    app.update(cx, |a, _| a.garder_attente());
    assert!(!f.exists(), "plus rien en attente");
}
