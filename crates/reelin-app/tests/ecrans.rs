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
    cliquer(h, "p-toutes", cx);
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

fn ecrire_dans(
    h: AnyWindowHandle,
    champ: &Entity<gpui_kit::component::input::InputState>,
    texte: &'static str,
    cx: &mut TestAppContext,
) {
    cx.update_window(h, |_, w, cx| {
        champ.update(cx, |s, cx| s.set_value(texte, w, cx));
    })
    .unwrap();
    cx.run_until_parked();
}

/// Un objectif fixé à soi, montré dans « Mon tableau », ajusté puis terminé.
#[gpui_kit::test]
fn un_objectif_se_fixe_et_se_termine(cx: &mut TestAppContext) {
    let (h, app) = ouvrir("prospection", cx);
    let avant: Vec<String> = app.read_with(cx, |a, _| a.base.objectifs.keys().cloned().collect());
    cliquer(h, "mt-objectif", cx);
    cliquer(h, "ob-creer", cx);
    let id = app.read_with(cx, |a, _| {
        assert!(a.dialogue.is_none());
        let neufs: Vec<_> = a
            .base
            .objectifs
            .values()
            .filter(|o| !avant.contains(&o.id))
            .collect();
        assert_eq!(neufs.len(), 1);
        assert!(neufs[0].a_soi() && neufs[0].nombre == 30);
        neufs[0].id.clone()
    });
    cliquer(h, format!("ob-ajuster-{id}").leak(), cx);
    cliquer(h, "ob-clore", cx);
    app.read_with(cx, |a, _| assert!(a.base.objectifs[&id].clos.is_some()));
}

/// La fiche ouverte n'écrase pas ce qu'un collègue ou une IA vient d'y mettre, et le montre.
#[gpui_kit::test]
fn la_fiche_ouverte_suit_les_changements(cx: &mut TestAppContext) {
    let (h, app) = ouvrir("prospection", cx);
    cliquer(h, "p-toutes", cx);
    let id = app.read_with(cx, |a, _| a.base.pistes.keys().next().cloned().unwrap());
    cx.update_window(h, |_, w, cx| {
        app.update(cx, |a, cx| a.ouvrir_piste(&id, w, cx));
        w.render_frame(cx);
    })
    .unwrap();
    // Ailleurs : un message. Ici : seulement l'action.
    app.update(cx, |a, _| {
        let mut l = a.base.pistes[&id].clone();
        l.message = "Écrit ailleurs".into();
        a.base.modifier_piste(l, 1).unwrap();
    });
    let action = app.read_with(cx, |a, _| a.fiche.as_ref().unwrap().action.clone());
    ecrire_dans(h, &action, "Rappeler jeudi", cx);
    app.update(cx, |a, cx| a.garder_message(cx));
    cx.update_window(h, |_, w, cx| w.render_frame(cx)).unwrap();
    cx.run_until_parked();
    app.read_with(cx, |a, cx| {
        let l = &a.base.pistes[&id];
        assert_eq!(l.message, "Écrit ailleurs");
        assert_eq!(l.action, "Rappeler jeudi");
        let montre = a.message.as_ref().unwrap().1.read(cx).value().to_string();
        assert_eq!(montre, "Écrit ailleurs");
    });
}

/// Une clé posée dans les réglages, puis les droits et l'ordre des IA.
#[gpui_kit::test]
fn une_ia_se_relie_et_se_retire(cx: &mut TestAppContext) {
    let (h, app) = ouvrir("prospection", cx);
    cx.update_window(h, |_, w, cx| {
        app.update(cx, |a, cx| {
            a.ouvrir_page_reglages(reelin_app::screens::reglages::IA, w, cx)
        });
        w.render_frame(cx);
    })
    .unwrap();
    cx.run_until_parked();
    // Reliée par le moteur : « Relier et tester » appellerait le vrai service.
    let id = app.update(cx, |a, cx| {
        let b = reelin_core::ia::Branchement {
            nom: "Claude".into(),
            modele: reelin_core::ia::MODELES[0].id.into(),
            plafond: 5_000,
            ..Default::default()
        };
        let admin = a.facturation_admin(cx);
        a.base
            .relier_ia(admin, b, "sk-ant-valeur-fictive-pour-essai", 1)
            .unwrap()
    });
    cliquer(h, "dr-mcp", cx);
    cliquer(h, "dr-pl-20", cx);
    app.read_with(cx, |a, _| {
        assert!(a.base.droits.mcp);
        assert_eq!(a.base.droits.plafond_personne, 2_000);
    });
    cliquer(h, format!("ia-regler-{id}").leak(), cx);
    cliquer(h, "ia-retirer", cx);
    app.read_with(cx, |a, _| {
        assert!(a.base.droits.ias.is_empty() && a.base.cles.is_empty());
    });
}

/// Une réponse d'IA relue : un contact gardé devient une piste à vérifier.
#[gpui_kit::test]
fn une_recherche_se_trie(cx: &mut TestAppContext) {
    use reelin_core::ia::{ContactTrouve, Criteres, Proposition, Recherche, SocieteTrouvee, Sort};
    let (h, app) = ouvrir("prospection", cx);
    let (id, avant) = app.update(cx, |a, _| {
        let marque = a.base.marques.keys().next().cloned().unwrap();
        let r = Recherche {
            titre: "Essai".into(),
            criteres: Criteres {
                marque,
                ..Default::default()
            },
            ..Default::default()
        };
        let id = a.base.ouvrir_recherche(r, 1);
        a.base.recherches.get_mut(&id).unwrap().propositions = vec![Proposition {
            societe: SocieteTrouvee {
                nom: "Maison Neuve Test".into(),
                pourquoi: "Ouvre un atelier".into(),
                ..Default::default()
            },
            contacts: vec![ContactTrouve {
                prenom: "Iris".into(),
                nom: "Valmont".into(),
                poste: "Responsable".into(),
                priorite: "A".into(),
                ..Default::default()
            }],
            cherchee: true,
            sort: Sort::Garde,
        }];
        (id, a.base.pistes.len())
    });
    cliquer(h, "p-trouver", cx);
    cliquer(h, format!("tr-{id}").leak(), cx);
    cliquer(h, "tr-oui-0", cx);
    app.read_with(cx, |a, _| {
        assert_eq!(a.base.pistes.len(), avant + 1);
        assert!(a.base.pistes.values().any(|l| l.a_verifier));
    });
}
