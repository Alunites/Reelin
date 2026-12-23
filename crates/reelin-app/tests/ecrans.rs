//! Les écrans, cliqués pour de vrai dans le bac à sable de démonstration.

use gpui_kit::test::TestWindowExt;
use gpui_kit::{
    AnyWindowHandle, AppContext, Bounds, Entity, Point, TestAppContext, WindowBounds,
    WindowOptions, px, size,
};
use reelin_app::app::{Ouverture, ReelinApp};

fn ouvrir(onglet: &str, cx: &mut TestAppContext) -> (AnyWindowHandle, Entity<ReelinApp>) {
    let ouverture = Ouverture {
        demo: true,
        onglet: Some(onglet.into()),
        ..Default::default()
    };
    let (h, app) = cx.update(|cx| {
        gpui_kit::init(cx);
        cx.set_reduce_motion(true);
        reelin_socle::theme::apply(&reelin_socle::theme::Appearance::default(), cx);
        let opts = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds {
                origin: Point::default(),
                size: size(px(1440.), px(1400.)),
            })),
            ..Default::default()
        };
        gpui_kit::open_window(opts, cx, move |window, cx| {
            cx.new(|cx| ReelinApp::new(ouverture, window, cx))
        })
        .expect("fenêtre")
    });
    cx.run_until_parked();
    (h, app)
}

fn cliquer(h: AnyWindowHandle, id: &'static str, cx: &mut TestAppContext) {
    cx.update_window(h, |_, w, cx| {
        w.render_frame(cx);

        w.click(id, cx);
    })
    .unwrap();
    cx.run_until_parked();
}

/// Colonne de Dossiers : « Côté client » et « Côté fournisseurs », repliés par défaut, s'ouvrent
/// et se referment au clic (retour du 22/12/2026).
#[gpui_kit::test]
fn les_familles_se_deplient(cx: &mut TestAppContext) {
    let (h, _) = ouvrir("dossiers", cx);
    for (titre, ligne) in [
        ("bill-g-client", "bill-invoices"),
        ("bill-g-fourn", "bill-purchases"),
    ] {
        for ouvert in [false, true, false] {
            cx.update_window(h, |_, w, cx| {
                w.render_frame(cx);
                assert_eq!(w.try_find(ligne).is_some(), ouvert, "{titre}");
                w.click(titre, cx);
            })
            .unwrap();
            cx.run_until_parked();
            // La famille qui se replie reste dessinée le temps de son mouvement.
            std::thread::sleep(std::time::Duration::from_millis(400));
        }
    }
}

/// Un tableau importé de bout en bout : lu, complété d'une question, entré, puis annulé.
#[gpui_kit::test]
fn un_tableau_s_importe_et_s_annule(cx: &mut TestAppContext) {
    let (h, app) = ouvrir("prospection", cx);
    let chemin = std::env::temp_dir().join(format!("reelin-ecran-{}.csv", std::process::id()));
    std::fs::write(
        &chemin,
        "Prénom;Nom;Société;Statut\nIris;Valmont;Maison Test;À contacter\nNoé;Tessier;Maison Test;Vu au café\n",
    )
    .unwrap();
    let avant = app.read_with(cx, |a, _| a.base.pistes.len());
    cliquer(h, "coller", cx);
    cx.executor().allow_parking();
    app.update(cx, |a, cx| {
        reelin_app::screens::importer::ouvrir_fichier(a, chemin.clone(), cx)
    });
    cx.run_until_parked();
    let marque = app.read_with(cx, |a, _| a.base.marques.keys().next().cloned().unwrap());
    let question: &'static str = format!("imp-m-0-{marque}").leak();
    cliquer(h, question, cx);
    cliquer(h, "imp-s-0-EnDiscussion", cx);
    cliquer(h, "imp-ok", cx);
    app.read_with(cx, |a, _| assert_eq!(a.base.pistes.len(), avant + 2));
    cliquer(h, "imp-defaire", cx);
    app.read_with(cx, |a, _| {
        assert_eq!(a.base.pistes.len(), avant);
        assert!(a.dialogue.is_none());
    });
    let _ = std::fs::remove_file(chemin);
}
