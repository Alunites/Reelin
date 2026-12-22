//! Colonne de Dossiers : « Côté client » et « Côté fournisseurs », repliés par défaut, s'ouvrent
//! et se referment au clic (retour du 22/12/2026). Bac à sable de démonstration.

use gpui_kit::test::TestWindowExt;
use gpui_kit::{AppContext, Bounds, Point, TestAppContext, WindowBounds, WindowOptions, px, size};
use reelin_app::app::{Ouverture, ReelinApp};

#[gpui_kit::test]
fn les_familles_se_deplient(cx: &mut TestAppContext) {
    let h = cx.update(|cx| {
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
        let ouverture = Ouverture {
            demo: true,
            onglet: Some("dossiers".into()),
            ..Default::default()
        };
        gpui_kit::open_window(opts, cx, move |window, cx| {
            cx.new(|cx| ReelinApp::new(ouverture, window, cx))
        })
        .expect("fenêtre")
        .0
    });
    cx.run_until_parked();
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
