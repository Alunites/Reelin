//! Les écrans, cliqués pour de vrai dans le bac à sable de démonstration.

use gpui_kit::test::TestWindowExt;
use gpui_kit::{
    AnyWindowHandle, AppContext, Bounds, Entity, Point, TestAppContext, WindowBounds,
    WindowOptions, px, size,
};
use reelin_app::app::{Ouverture, ReelinApp};

fn ouvrir(onglet: &str, cx: &mut TestAppContext) -> (AnyWindowHandle, Entity<ReelinApp>) {
    ouvrir_sur(onglet, None, cx)
}

fn ouvrir_sur(
    onglet: &str,
    menu: Option<&str>,
    cx: &mut TestAppContext,
) -> (AnyWindowHandle, Entity<ReelinApp>) {
    let ouverture = Ouverture {
        demo: true,
        onglet: Some(onglet.into()),
        menu: menu.map(Into::into),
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
    cliquer(h, "p-new", cx);
    cliquer(h, "aj-Tableau", cx);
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
    let (menu, clore, retirer): (&'static str, &'static str, &'static str) = (
        format!("ob-menu-{id}").leak(),
        format!("ob-clore-{id}").leak(),
        format!("ob-supprimer-{id}").leak(),
    );
    cliquer(h, menu, cx);
    cliquer(h, clore, cx);
    app.update(cx, |a, cx| {
        let mut o = a.base.objectifs[&id].clone();
        assert!(o.clos.take().is_some());
        a.base.objectifs.insert(id.clone(), o);
        cx.notify();
    });
    cliquer(h, menu, cx);
    cliquer(h, retirer, cx);
    app.read_with(cx, |a, _| assert!(!a.base.objectifs.contains_key(&id)));
}

/// Une seule porte pour les prospects : un profil collé remplit les cases, un contact connu
/// s'ajoute, la date se choisit dans le calendrier.
#[gpui_kit::test]
fn des_prospects_s_ajoutent(cx: &mut TestAppContext) {
    use reelin_core::Statut;
    let (h, app) = ouvrir("prospection", cx);
    let avant = app.read_with(cx, |a, _| a.base.pistes.len());
    cliquer(h, "mt-ajouter", cx);
    cliquer(h, "aj-LinkedIn", cx);
    cx.update_window(h, |_, w, cx| {
        let st = app.read(cx).texte_profil().unwrap();
        st.update(cx, |s, cx| s.focus(w, cx));
        w.render_frame(cx);
        w.input(
            "Ondine Tessier\nDirectrice de la communication chez Maison Test\n",
            cx,
        );
    })
    .unwrap();
    cx.run_until_parked();
    cliquer(h, "aj-e-EnDiscussion", cx);
    cliquer(h, "cal-aj-date", cx);
    app.read_with(cx, |a, _| assert!(a.calendrier.is_some()));
    cliquer(h, "cal-next", cx);
    let mois = app.read_with(cx, |a, _| {
        let j = a.aujourdhui.clone();
        let (an, m): (i32, u32) = (j[..4].parse().unwrap(), j[5..7].parse().unwrap());
        // La date proposée est dans une semaine : le mois d'après la suit.
        let d = reelin_core::rules::dans(&j, 7);
        let m = if d[5..7] == j[5..7] { m } else { m + 1 };
        let (an, m) = reelin_socle::screens::calendar::decaler((an, m), 1);
        format!("{an}-{m:02}-15")
    });
    cliquer(h, format!("cal-{mois}").leak(), cx);
    cliquer(h, "dlg-ok", cx);
    app.read_with(cx, |a, _| {
        assert!(a.dialogue.is_none(), "la piste est créée");
        let l = &a.base.pistes[a.piste.as_ref().unwrap()];
        assert_eq!(l.statut, Statut::EnDiscussion);
        assert_eq!(
            (l.source.as_str(), l.action.as_str()),
            ("LinkedIn", "Rappeler")
        );
        assert_eq!(l.echeance.as_deref(), Some(mois.as_str()));
        assert_eq!(a.base.nom_personne(&l.personne), "Ondine TESSIER");
        assert_eq!(a.base.pistes.len(), avant + 1);
    });
    // Un contact sans piste ouverte.
    let id = app.update(cx, |a, _| {
        let p = reelin_core::Personne {
            prenom: "Aa".into(),
            nom: "Premier".into(),
            ..Default::default()
        };
        a.base.enregistrer_personne(p, 1).unwrap()
    });
    cliquer(h, "fiche-retour", cx);
    cliquer(h, "mt-ajouter", cx);
    cliquer(h, "aj-Contacts", cx);
    cliquer(h, format!("aj-c-{id}").leak(), cx);
    cliquer(h, "dlg-ok", cx);
    app.read_with(cx, |a, _| {
        assert!(a.base.piste_ouverte(&id).is_some_and(|l| l.lot.is_some()));
    });
}

/// Sans clé, l'IA simulée du bac à sable fait tout le parcours : sociétés, contacts, sans dépense.
#[gpui_kit::test]
fn la_recherche_s_essaie_sans_cle(cx: &mut TestAppContext) {
    let (h, app) = ouvrir("prospection", cx);
    cliquer(h, "mt-ajouter", cx);
    cliquer(h, "aj-Ia", cx);
    cliquer(h, "tr-simuler", cx);
    cliquer(h, "ob-chercher", cx);
    cx.executor()
        .advance_clock(std::time::Duration::from_secs(2));
    cx.run_until_parked();
    app.read_with(cx, |a, _| {
        let r = a.base.recherches.values().next().expect("une recherche");
        assert_eq!(r.propositions.len(), 4);
        assert_eq!(a.base.ma_depense(&a.aujourdhui), 0);
    });
}

/// Une fiche contact d'un téléphone : une personne remplit les cases.
#[test]
fn une_carte_de_visite_se_lit() {
    let chemin = std::env::temp_dir().join(format!("reelin-carte-{}.vcf", std::process::id()));
    std::fs::write(
        &chemin,
        "BEGIN:VCARD\r\nVERSION:3.0\r\nN:Mercier;Anton;;;\r\nFN:Anton Mercier\r\nORG:Domaine Test\r\nTITLE:Directeur\r\nTEL;TYPE=CELL:+33 6 39 98 00 01\r\nEMAIL:anton@example.com\r\nEND:VCARD\r\n",
    )
    .unwrap();
    let v = reelin_app::import::lire_carte(&chemin).unwrap();
    assert_eq!(v.len(), 1);
    assert_eq!(
        [
            &v[0].prenom,
            &v[0].nom,
            &v[0].societe,
            &v[0].poste,
            &v[0].email
        ]
        .map(String::as_str),
        [
            "Anton",
            "MERCIER",
            "Domaine Test",
            "Directeur",
            "anton@example.com"
        ]
    );
    std::fs::write(&chemin, "rien").unwrap();
    assert!(reelin_app::import::lire_carte(&chemin).is_err());
    let _ = std::fs::remove_file(chemin);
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
            a.ouvrir_connexion(reelin_app::screens::connexions::Service::Ia, w, cx)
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
    cliquer(h, format!("ia-regler-{id}").leak(), cx);
    cliquer(h, "ia-retirer", cx);
    app.read_with(cx, |a, _| {
        assert!(a.base.droits.ias.is_empty() && a.base.cles.is_empty());
    });
    // Les droits de prospection sont avec les profils, en bas de la page.
    cx.update_window(h, |_, w, cx| {
        app.update(cx, |a, cx| {
            a.ouvrir_page_reglages(reelin_app::screens::reglages::DROITS, w, cx)
        });
        w.render_frame(cx);
        let s = app.read(cx).session(cx).unwrap();
        s.scrolls.handle("settings-body").scroll_to_bottom();
        w.render_frame(cx);
    })
    .unwrap();
    cliquer(h, "dr-mcp", cx);
    cliquer(h, "dr-pl-20", cx);
    app.read_with(cx, |a, _| {
        assert!(a.base.droits.mcp);
        assert_eq!(a.base.droits.plafond_personne, 2_000);
    });
}

/// Connexions : chaque service ouvre son panneau, qui se ferme par la croix, à côté ou par Échap ;
/// les raccourcis mènent à l'écran de l'import ou de l'export.
#[gpui_kit::test]
fn les_connexions_se_reglent_a_un_seul_endroit(cx: &mut TestAppContext) {
    use reelin_app::app::Onglet;
    use reelin_app::screens::connexions::{Etat, Service, ligne};
    let (h, app) = ouvrir_sur("prospection", Some("connexions"), cx);
    app.read_with(cx, |a, cx| {
        let etat = |x| ligne(a, x, cx).etat;
        assert_eq!(etat(Service::Courriel), Etat::AVenir);
        assert_eq!(etat(Service::Boite), Etat::Simulee);
        assert_eq!(etat(Service::Compta), Etat::ParFichier);
        assert_eq!(etat(Service::Ia), Etat::ARegler);
        assert!(ligne(a, Service::Compta, cx).quand.is_empty());
    });
    let visible = |id: &'static str, cx: &mut TestAppContext| {
        cx.update_window(h, |_, w, cx| {
            w.render_frame(cx);
            w.try_find(id).is_some()
        })
        .unwrap()
    };
    for (bouton, dedans) in [
        ("cx-courriel", "cx-corps"),
        ("cx-boite", "mbox-connect"),
        ("cx-factures", "bset-plateforme"),
        ("cx-compta", "cx-x-factures"),
        ("cx-paie", "cx-x-temps"),
        ("cx-ia", "ia-relier"),
    ] {
        cliquer(h, bouton, cx);
        assert!(visible(dedans, cx), "{bouton}");
        cliquer(h, "cx-fermer", cx);
        assert!(!visible("cx-corps", cx), "{bouton}");
    }
    cliquer(h, "cx-ia", cx);
    app.update(cx, |a, cx| assert!(a.echap(cx)));
    assert!(!visible("cx-corps", cx));
    // La facturation renvoie ici.
    cx.update_window(h, |_, w, cx| {
        app.update(cx, |a, cx| a.ouvrir_page_reglages("Billing", w, cx));
        w.render_frame(cx);
        let s = app.read(cx).session(cx).unwrap();
        s.scrolls.handle("settings-body").scroll_to_bottom();
        w.render_frame(cx);
    })
    .unwrap();
    cliquer(h, "bset-connexion", cx);
    assert!(visible("bset-plateforme", cx));
    cliquer(h, "cx-fermer", cx);
    // Un export préparé s'ouvre dans Pilotage.
    cliquer(h, "cx-compta", cx);
    cliquer(h, "cx-x-achats", cx);
    app.read_with(cx, |a, _| {
        assert!(a.reglages.is_none() && a.exports.ouvert);
        assert_eq!(a.onglet, Onglet::Pilotage);
        assert_eq!(
            a.exports.modele.contenu,
            reelin_core::export::Contenu::Achats
        );
        assert!(a.exports.modele.justificatifs);
    });
    for (raccourci, onglet) in [
        ("cx-i-prospects", Onglet::Prospection),
        ("cx-i-contacts", Onglet::Contacts),
        ("cx-i-tarifs", Onglet::Dossiers),
        ("cx-e-dossiers", Onglet::Pilotage),
        ("cx-e-tarifs", Onglet::Dossiers),
    ] {
        cx.update_window(h, |_, w, cx| {
            app.update(cx, |a, cx| {
                a.dialogue = None;
                a.ouvrir_page_reglages(reelin_app::screens::reglages::CONNEXIONS, w, cx)
            });
        })
        .unwrap();
        cliquer(h, raccourci, cx);
        app.read_with(cx, |a, _| assert_eq!(a.onglet, onglet, "{raccourci}"));
    }
}

/// « Mes connexions » : son application Claude, et ce que l'entreprise a relié, sans réglage.
#[gpui_kit::test]
fn mes_connexions_ne_reglent_pas_l_entreprise(cx: &mut TestAppContext) {
    let (h, app) = ouvrir_sur("prospection", Some("mes-connexions"), cx);
    app.update(cx, |a, _| a.base.droits.mcp = true);
    cx.update_window(h, |_, w, cx| {
        w.render_frame(cx);
        assert!(w.try_find("mcp-relier").is_some());
        assert!(w.try_find("cx-ia").is_none() && w.try_find("rg-premium").is_none());
    })
    .unwrap();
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

/// Lit la session de la facturation.
fn session_mut<R>(
    app: &Entity<ReelinApp>,
    cx: &mut TestAppContext,
    f: impl FnOnce(&mut reelin_socle::app::Session) -> R,
) -> R {
    let cleis = app.read_with(cx, |a, _| a.cleis.clone().unwrap());
    cleis.update(cx, |a, _| f(a.session().unwrap()))
}

fn session<R>(
    app: &Entity<ReelinApp>,
    cx: &mut TestAppContext,
    f: impl FnOnce(&reelin_socle::app::Session) -> R,
) -> R {
    app.read_with(cx, |a, cx| {
        match &a.cleis.as_ref().unwrap().read(cx).phase {
            reelin_socle::app::Phase::Main(s) => f(s),
            _ => panic!("facturation fermée"),
        }
    })
}

/// Un devis à la remise trop forte demande l'accord d'un responsable, arrive dans Ma journée, et
/// l'accord donné, il peut partir ; son objectif de coût se fige à l'envoi (L-05, L-12).
#[gpui_kit::test]
fn un_devis_demande_un_accord(cx: &mut TestAppContext) {
    use reelin_core::facturation::QuoteStatus;
    use reelin_socle::billing as b;
    let (h, app) = ouvrir_sur("dossiers", Some("devis"), cx);
    let id = session(&app, cx, |s| match s.billing.ui.view {
        reelin_socle::screens::billing::View::Quote(id) => id,
        v => panic!("{v:?}"),
    });
    let socle = app.read_with(cx, |a, _| a.cleis.clone().unwrap());
    socle.update(cx, |a, cx| {
        a.billing_do(cx, |s| {
            let mut q = b::quote(s, id).unwrap().clone();
            q.remise = 3_000;
            b::save(s, q, "essai")
        });
        a.bill_accord(id, false, cx);
    });
    session(&app, cx, |s| {
        let v = reelin_app::facturation::attentes(s);
        assert!(
            matches!(&v[..], [reelin_app::facturation::Attente::Accord { devis, .. }, ..] if *devis == id)
        );
    });
    cliquer(h, "bq-accord", cx);
    session(&app, cx, |s| {
        assert!(b::quote(s, id).unwrap().accord.as_ref().unwrap().donne);
        assert!(
            !reelin_app::facturation::attentes(s)
                .iter()
                .any(|a| matches!(a, reelin_app::facturation::Attente::Accord { .. }))
        );
    });
    socle.update(cx, |a, cx| a.bill_quote_status(id, QuoteStatus::Sent, cx));
    session(&app, cx, |s| {
        let q = b::quote(s, id).unwrap();
        assert_eq!(q.status, QuoteStatus::Sent);
        assert!(q.estimation.fige.is_some());
    });
}

/// Le temps proposé par l'agenda s'ajuste d'une demi-journée et se valide (L-13).
#[gpui_kit::test]
fn le_temps_se_valide(cx: &mut TestAppContext) {
    use reelin_socle::billing::{self as b, VersCleis};
    let (h, app) = ouvrir_sur("dossiers", Some("dossier-temps"), cx);
    let (page, l, mad) = session(&app, cx, |s| {
        let reelin_socle::screens::billing::View::Project(p) = s.billing.ui.view else {
            panic!("un dossier ouvert");
        };
        (
            p,
            reelin_socle::couts::lignes(s, p)[0].clone(),
            b::settings(s).minutes_a_day(),
        )
    });
    assert!(l.a_valider());
    let m = l.membre.c();
    cliquer(h, format!("pj-temps-{m}-plus").leak(), cx);
    cliquer(h, format!("pj-temps-ok-{m}").leak(), cx);
    session(&app, cx, |s| {
        let v = reelin_socle::couts::lignes(s, page);
        let v = v.iter().find(|x| x.membre == l.membre).unwrap();
        assert_eq!(v.valide, Some(l.agenda + mad / 2));
        assert!(!v.a_valider());
        let compte: i64 = b::work_of(s, page)
            .iter()
            .filter(|w| w.member == Some(l.membre))
            .map(|w| w.minutes)
            .sum();
        assert_eq!(compte, l.agenda + mad / 2, "le temps validé compte");
    });
}

/// Chaque contenu s'exporte en Excel et en CSV ; un modèle se garde (L-15).
#[gpui_kit::test]
fn les_exports_s_ecrivent(cx: &mut TestAppContext) {
    use reelin_core::export::{Contenu, Modele};
    let (h, app) = ouvrir_sur("pilotage", Some("exports"), cx);
    let dir = std::env::temp_dir().join(format!("reelin-exports-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for contenu in Contenu::TOUS {
        for ext in ["xlsx", "csv"] {
            let m = Modele {
                contenu,
                justificatifs: true,
                ..Default::default()
            };
            let f = dir.join(format!("{contenu:?}.{ext}"));
            let base = app.read_with(cx, |a, _| a.base.modeles.len());
            assert_eq!(base, 0);
            let n = app.read_with(cx, |a, cx| {
                let reelin_socle::app::Phase::Main(s) = &a.cleis.as_ref().unwrap().read(cx).phase
                else {
                    panic!("facturation fermée");
                };
                reelin_app::export_facturation::ecrire(s, &a.base, &m, &f).unwrap();
                reelin_app::export_facturation::calculer(s, &a.base, &m)
                    .lignes
                    .len()
            });
            assert!(n > 0, "{contenu:?}");
            let lu = &reelin_app::import::lire_fichier(&f).unwrap()[0];
            assert_eq!(lu.lignes.len(), n + 1, "{contenu:?} {ext}");
        }
    }
    let _ = std::fs::remove_dir_all(dir);
    cliquer(h, "ex-c-Achats", cx);
    let nom = app.read_with(cx, |a, _| a.exports.nom.clone());
    ecrire_dans(h, &nom, "Achats du mois", cx);
    cliquer(h, "ex-garder", cx);
    app.read_with(cx, |a, _| {
        let m = a.base.modeles.values().next().unwrap();
        assert_eq!(
            (m.nom.as_str(), m.contenu),
            ("Achats du mois", Contenu::Achats)
        );
    });
}

fn cmd(touche: &str) -> String {
    let m = if cfg!(target_os = "macos") {
        "cmd"
    } else {
        "ctrl"
    };
    format!("{m}-{touche}")
}

/// Ctrl+Z, Ctrl+Maj+Z et Échap au clavier ; un message s'efface seul.
#[gpui_kit::test]
fn annuler_fermer_et_messages(cx: &mut TestAppContext) {
    use reelin_socle::billing as b;
    let (h, app) = ouvrir_sur("dossiers", Some("devis"), cx);
    cx.update(|cx| reelin_app::menu::install(cx, app.clone(), h));
    let id = session(&app, cx, |s| match s.billing.ui.view {
        reelin_socle::screens::billing::View::Quote(id) => id,
        v => panic!("{v:?}"),
    });
    let remise = |app: &Entity<ReelinApp>, cx: &mut TestAppContext| {
        session(app, cx, |s| b::quote(s, id).unwrap().remise)
    };
    let avant = remise(&app, cx);
    let socle = app.read_with(cx, |a, _| a.cleis.clone().unwrap());
    socle.update(cx, |a, cx| {
        a.billing_do(cx, |s| {
            let mut q = b::quote(s, id).unwrap().clone();
            q.remise = avant + 500;
            b::save(s, q, "essai")
        })
    });
    let touche = |k: &str, cx: &mut TestAppContext| {
        cx.simulate_keystrokes(h, k);
        cx.run_until_parked();
    };
    touche(&cmd("z"), cx);
    assert_eq!(remise(&app, cx), avant, "annulé");
    assert!(app.read_with(cx, |a, _| a.toast_vu.is_some()));
    cx.executor()
        .advance_clock(std::time::Duration::from_secs(9));
    cx.run_until_parked();
    assert!(
        app.read_with(cx, |a, _| a.toast_vu.is_none()),
        "effacé seul"
    );
    touche(&cmd("shift-z"), cx);
    assert_eq!(remise(&app, cx), avant + 500, "refait");

    app.update(cx, |a, cx| {
        a.menu_entreprise = true;
        cx.notify();
    });
    touche("escape", cx);
    assert!(!app.read_with(cx, |a, _| a.menu_entreprise));
    touche(&cmd("n"), cx);
    assert!(app.read_with(cx, |a, _| a.dialogue.is_some()));
    touche("escape", cx);
    assert!(app.read_with(cx, |a, _| a.dialogue.is_none()));
}

/// Un contact mis à la corbeille revient avec Ctrl+Z.
#[gpui_kit::test]
fn annuler_dans_les_contacts(cx: &mut TestAppContext) {
    let (h, app) = ouvrir("contacts", cx);
    cx.update(|cx| reelin_app::menu::install(cx, app.clone(), h));
    let n = session(&app, cx, |s| s.contacts.len());
    let id = session(&app, cx, |s| s.contacts[0].id);
    let socle = app.read_with(cx, |a, _| a.cleis.clone().unwrap());
    socle.update(cx, |a, cx| {
        a.session().unwrap().picked_contacts.insert(id);
        a.picked_trash(cx);
    });
    assert_eq!(session(&app, cx, |s| s.contacts.len()), n - 1);
    cx.simulate_keystrokes(h, &cmd("z"));
    cx.run_until_parked();
    session(&app, cx, |s| {
        assert_eq!(s.contacts.len(), n);
        assert!(s.contact_trash.iter().all(|c| c.id != id));
    });
}

/// Un gros import ne ralentit pas « Ma journée » : elle se montre par morceaux.
#[gpui_kit::test]
fn une_longue_journee_se_montre_par_morceaux(cx: &mut TestAppContext) {
    use reelin_core::importation::{Depart, Ligne, ouvrir_piste};
    let (h, app) = ouvrir("journee", cx);
    app.update(cx, |a, cx| {
        let marque = a.base.marques.keys().next().unwrap().clone();
        for i in 0..70 {
            let l = Ligne {
                nom: format!("ESSAI {i}"),
                ..Default::default()
            };
            let jour = a.aujourdhui.clone();
            ouvrir_piste(&mut a.base, &l, marque.clone(), &Depart::inviter(&jour), 1).unwrap();
        }
        cx.notify();
    });
    cx.run_until_parked();
    let suite = |cx: &mut TestAppContext| {
        cx.update_window(h, |_, w, cx| {
            w.render_frame(cx);
            w.try_find("j-suite").is_some()
        })
        .unwrap()
    };
    assert!(suite(cx));
    // Sous le bas de la fenêtre : on avance d'un morceau comme le ferait le clic.
    app.update(cx, |a, cx| {
        a.jour_pistes += reelin_app::screens::journee::PISTES;
        cx.notify();
    });
    cx.run_until_parked();
    assert!(!suite(cx));
}

/// « Créer un dossier » ouvre sa fenêtre au premier clic, et Échap la ferme.
#[gpui_kit::test]
fn creer_un_dossier_s_ouvre_au_clic(cx: &mut TestAppContext) {
    let (h, app) = ouvrir("dossiers", cx);
    cx.update(|cx| reelin_app::menu::install(cx, app.clone(), h));
    cliquer(h, "reelin-new-dossier", cx);
    assert!(app.read_with(cx, |a, _| a.dialogue.is_some()));
    cx.simulate_keystrokes(h, "escape");
    cx.run_until_parked();
    assert!(app.read_with(cx, |a, _| a.dialogue.is_none()));
}

/// Les consignes de prospection : un administrateur les écrit, les autres les lisent.
#[gpui_kit::test]
fn les_consignes_sont_aux_administrateurs(cx: &mut TestAppContext) {
    let (h, app) = ouvrir_sur("journee", Some("regles"), cx);
    let bouton = |cx: &mut TestAppContext| {
        cx.update_window(h, |_, w, cx| {
            w.render_frame(cx);
            assert!(w.try_find("rr-communes").is_some());
            w.try_find("rr-ok").is_some()
        })
        .unwrap()
    };
    assert!(bouton(cx));
    let socle = app.read_with(cx, |a, _| a.cleis.clone().unwrap());
    socle.update(cx, |a, cx| {
        let reelin_socle::app::Phase::Main(s) = &mut a.phase else {
            panic!("facturation fermée");
        };
        let org = s.org.as_mut().unwrap();
        org.state.as_mut().unwrap().me.role = "lecture".into();
        cx.notify();
    });
    assert!(!app.update(cx, |a, cx| a.facturation_admin(cx)));
    app.update(cx, |_, cx| cx.notify());
    assert!(!bouton(cx));
}

/// Un devis gardé comme modèle remplit un devis neuf ; tout s'annule.
#[gpui_kit::test]
fn un_modele_remplit_un_devis(cx: &mut TestAppContext) {
    use reelin_socle::billing as b;
    use reelin_socle::screens::billing::View;
    let (h, app) = ouvrir_sur("dossiers", Some("devis"), cx);
    let socle = app.read_with(cx, |a, _| a.cleis.clone().unwrap());
    let vue = |cx: &mut TestAppContext| session(&app, cx, |s| s.billing.ui.view);
    let View::Quote(id) = vue(cx) else {
        panic!("pas de devis ouvert");
    };
    socle.update(cx, |a, cx| a.bill_modele_depuis(id, cx));
    cx.run_until_parked();
    assert!(matches!(vue(cx), View::Modeles));
    let modele = session(&app, cx, |s| {
        assert_eq!(b::modeles(s).len(), 1);
        b::modeles(s)[0].clone()
    });
    cliquer(h, format!("mod-devis-{}", modele.id).leak(), cx);
    let View::Quote(neuf) = vue(cx) else {
        panic!("le devis ne s'est pas ouvert");
    };
    assert_ne!(neuf, id);
    session(&app, cx, |s| {
        let q = b::quote(s, neuf).unwrap();
        assert_eq!(q.lines.len(), modele.lines.len());
        assert!(q.client.contact.is_none());
    });
    socle.update(cx, |a, cx| a.bill_supprimer_modele(&modele.id, cx));
    assert!(session(&app, cx, |s| b::modeles(s).is_empty()));
    socle.update(cx, |a, cx| {
        a.billing_undo(false, cx);
    });
    assert_eq!(session(&app, cx, |s| b::modeles(s).len()), 1);
}

/// Une facture émise que l'on peut confier à la plateforme simulée.
fn facture_a_confier(
    app: &Entity<ReelinApp>,
    cx: &mut TestAppContext,
) -> reelin_core::facturation::DocId {
    use reelin_core::electronique as el;
    use reelin_socle::billing as b;
    let id = session(app, cx, |s| {
        b::invoices(s)
            .into_iter()
            .find(|i| i.issued() && !i.is_credit() && el::circuit(i) == el::Circuit::Facture)
            .map(|i| i.id)
            .expect("une facture à une entreprise française")
    });
    let socle = app.read_with(cx, |a, _| a.cleis.clone().unwrap());
    socle.update(cx, |a, cx| {
        a.bill_go(reelin_socle::screens::billing::View::Invoices, cx);
        a.billing_do(cx, |s| {
            s.billing.ui.invoice = Some(id);
            Ok(())
        });
    });
    cx.run_until_parked();
    id
}

/// La réponse se perd : Reelin demande d'abord si la facture est arrivée, et ne l'envoie pas une
/// seconde fois.
#[gpui_kit::test]
fn une_coupure_n_envoie_pas_deux_fois(cx: &mut TestAppContext) {
    use reelin_core::electronique::Etape;
    use reelin_socle::billing as b;
    let (h, app) = ouvrir("dossiers", cx);
    let id = facture_a_confier(&app, cx);
    cliquer(h, "el-issue-3", cx);
    cliquer(h, "el-confier", cx);
    let envoi = |cx: &mut TestAppContext| session(&app, cx, |s| b::envoi(s, id).cloned().unwrap());
    let e = envoi(cx);
    assert_eq!((e.etape, e.tentatives), (Etape::Demande, 1));
    assert!(!e.erreur.is_empty() && e.flux.is_empty());
    cliquer(h, "el-reessayer", cx);
    let e = envoi(cx);
    assert_eq!((e.etape, e.tentatives), (Etape::Confie, 1));
    assert!(e.flux.starts_with("essai-") && e.erreur.is_empty());
    // Confiée une fois, elle ne repart plus.
    let socle = app.read_with(cx, |a, _| a.cleis.clone().unwrap());
    socle.update(cx, |a, cx| a.bill_confier(id, cx));
    cx.run_until_parked();
    assert_eq!(envoi(cx).flux, e.flux);
}

/// Les statuts arrivent de la plateforme, dans l'ordre et une seule fois.
#[gpui_kit::test]
fn les_statuts_se_suivent(cx: &mut TestAppContext) {
    use reelin_core::electronique::{Envoi, Etape, Statut};
    use reelin_socle::billing as b;
    let (_, app) = ouvrir("dossiers", cx);
    let id = facture_a_confier(&app, cx);
    let socle = app.read_with(cx, |a, _| a.cleis.clone().unwrap());
    let il_y_a_une_minute = chrono::Utc::now().timestamp() - 60;
    socle.update(cx, |a, cx| {
        a.billing_do(cx, |s| {
            let mut e = Envoi::nouveau(b::invoice(s, id).unwrap(), "Plateforme simulée", 1);
            e.etape = Etape::Confie;
            e.flux = format!("essai-{il_y_a_une_minute}-1");
            b::write(s, e)
        });
        a.bill_suivre(cx);
    });
    for _ in 0..3 {
        cx.run_until_parked();
        cx.executor()
            .advance_clock(std::time::Duration::from_secs(30));
    }
    cx.run_until_parked();
    session(&app, cx, |s| {
        let e = b::envoi(s, id).unwrap();
        let codes: Vec<Statut> = e.historique.iter().map(|x| x.statut).collect();
        assert_eq!(
            codes,
            [
                Statut::DEPOSEE,
                Statut::RECUE,
                Statut::MISE_A_DISPOSITION,
                Statut::REFUSEE
            ]
        );
        assert_eq!(e.historique[3].motif, "TVA erronée");
        assert!(e.a_traiter());
    });
}

/// Les factures reçues : relevées une fois, acceptées sur leur commande (un seul pas
/// d'annulation), refusées avec un motif.
#[gpui_kit::test]
fn les_factures_recues_se_verifient(cx: &mut TestAppContext) {
    use reelin_core::commandes::Statut as Etat;
    use reelin_core::electronique::{Statut, Tri};
    use reelin_core::facturation::DocId;
    use reelin_socle::billing as b;
    let (h, app) = ouvrir("dossiers", cx);
    let socle = app.read_with(cx, |a, _| a.cleis.clone().unwrap());
    socle.update(cx, |a, cx| {
        a.billing_do(cx, |s| {
            let espace = b::invoices(s)[0].space;
            let projet = b::projects(s)[0].page;
            let c = reelin_core::commandes::Commande {
                id: "essai-bc".into(),
                space: espace,
                projet: Some(reelin_core::ids::PageId(projet.0)),
                numero: "BC-2026-0901".into(),
                fournisseur_nom: "Fournisseur Test".into(),
                objet: "Tournage".into(),
                ht: 120_000,
                tva: 2_000,
                statut: Etat::Envoyee,
                ..Default::default()
            };
            b::save(s, c, "essai")
        });
    });
    app.update(cx, |a, cx| {
        a.voir_liste(reelin_socle::screens::billing::View::Recues, cx)
    });
    cliquer(h, "recues-relever", cx);
    let recues = |cx: &mut TestAppContext| session(&app, cx, |s| s.billing.recues.to_vec());
    let n = recues(cx).len();
    assert!(n >= 2, "{n}");
    cliquer(h, "recues-relever", cx);
    assert_eq!(recues(cx).len(), n);

    let r = recues(cx)
        .into_iter()
        .find(|r| r.lue.commande == "BC-2026-0901")
        .expect("la facture de la commande");
    assert_eq!((r.lue.ht, r.lue.tva), (120_000, 24_000));
    let id: DocId = r.id.parse().unwrap();
    let achats = session(&app, cx, |s| b::purchases(s).len());
    cliquer(h, format!("recue-{}", r.id).leak(), cx);
    cliquer(h, "recue-accepter", cx);
    session(&app, cx, |s| {
        let r = b::recue(s, id).unwrap();
        assert_eq!(r.tri, Tri::Acceptee);
        let achat = b::purchase(s, r.achat.unwrap()).unwrap();
        assert_eq!((achat.excl, achat.vat), (120_000, 24_000));
        assert!(achat.project.is_some() && achat.file.is_some());
        let c = s
            .billing
            .orders
            .iter()
            .find(|c| c.id == "essai-bc")
            .unwrap();
        assert_eq!((c.statut, c.achat), (Etat::Facturee, r.achat));
    });
    socle.update(cx, |a, cx| {
        a.billing_undo(false, cx);
    });
    session(&app, cx, |s| {
        assert_eq!(b::recue(s, id).unwrap().tri, Tri::AVerifier);
        assert_eq!(b::purchases(s).len(), achats);
        assert_eq!(
            s.billing
                .orders
                .iter()
                .find(|c| c.id == "essai-bc")
                .unwrap()
                .statut,
            Etat::Envoyee
        );
    });

    cliquer(h, "recue-refuser", cx);
    cliquer(h, "bpick-0", cx);
    cx.run_until_parked();
    session(&app, cx, |s| {
        let r = b::recue(s, id).unwrap();
        assert_eq!(r.tri, Tri::Refusee);
        let e = r.historique.last().unwrap();
        assert_eq!((e.statut, e.a_transmettre), (Statut::REFUSEE, false));
        assert_eq!(e.motif, "TVA erronée");
    });
    socle.update(cx, |a, cx| {
        a.billing_undo(true, cx);
    });
    assert_eq!(
        session(&app, cx, |s| b::recue(s, id).unwrap().tri),
        Tri::Refusee
    );
}

/// Le bon de commande : refusé tant qu'il manque l'essentiel, sans IBAN ni XML de facture.
#[gpui_kit::test]
fn le_bon_de_commande_s_imprime(cx: &mut TestAppContext) {
    use reelin_core::commandes::Commande;
    use reelin_socle::screens::bill_docs::pdf_commande;
    let (_, app) = ouvrir("dossiers", cx);
    session(&app, cx, |s| {
        let mut c = Commande {
            id: "essai-bc".into(),
            numero: "BC-2026-0901".into(),
            objet: "Tournage, deux jours".into(),
            date: 20_810,
            livraison: Some(20_840),
            ht: 120_000,
            tva: 2_000,
            ..Default::default()
        };
        assert!(pdf_commande(s, &c).unwrap_err().contains("fournisseur"));
        c.fournisseur_nom = "Fournisseur Test".into();
        let (nom, pdf) = pdf_commande(s, &c).unwrap();
        assert_eq!(nom, "BC-2026-0901.pdf");
        assert!(pdf.starts_with(b"%PDF"));
        assert!(reelin_socle::bill_pdf::factur_x_of(&pdf).is_none());
        if let Some(ou) = std::env::var_os("REELIN_VOIR") {
            std::fs::write(ou, &pdf).unwrap();
        }
    });
}

/// Dans une vraie organisation, aucune plateforme n'est reliée : rien ne se confie, et le statut
/// lu dans Sage se note à la main, puis s'annule.
#[gpui_kit::test]
fn sans_plateforme_le_statut_se_note(cx: &mut TestAppContext) {
    use reelin_core::electronique::{Origine, Statut};
    use reelin_socle::billing as b;
    let (h, app) = ouvrir("dossiers", cx);
    let id = facture_a_confier(&app, cx);
    let socle = app.read_with(cx, |a, _| a.cleis.clone().unwrap());
    socle.update(cx, |a, cx| {
        a.session().unwrap().essai = false;
        cx.notify();
    });
    cx.update_window(h, |_, w, cx| {
        w.render_frame(cx);
        assert!(w.try_find("el-confier").is_none());
    })
    .unwrap();
    socle.update(cx, |a, cx| a.bill_confier(id, cx));
    assert!(session(&app, cx, |s| b::envoi(s, id).is_none()));
    // La plateforme choisie donne sa marche à suivre, et son nom au statut noté.
    use reelin_socle::screens::billing::Field;
    let marche = |cx: &mut TestAppContext| {
        cx.update_window(h, |_, w, cx| {
            w.render_frame(cx);
            w.try_find("el-marche").is_some()
        })
        .unwrap()
    };
    assert!(!marche(cx));
    cx.update_window(h, |_, w, cx| {
        socle.update(cx, |a, cx| {
            a.bill_choose(Field::Plateforme, "b2brouter".into(), w, cx)
        })
    })
    .unwrap();
    cx.run_until_parked();
    assert_eq!(
        session(&app, cx, |s| b::settings(s).plateforme),
        "b2brouter"
    );
    assert!(marche(cx));
    cliquer(h, "el-noter", cx);
    cliquer(h, "bpick-0", cx);
    session(&app, cx, |s| {
        let e = b::envoi(s, id).unwrap();
        assert!(e.plateforme.is_empty());
        let x = &e.historique[0];
        assert_eq!((x.statut, x.origine), (Statut::DEPOSEE, Origine::Main));
        assert!(!x.a_transmettre);
        assert_eq!(x.lu_sur, "B2Brouter");
    });
    socle.update(cx, |a, cx| {
        a.billing_undo(false, cx);
    });
    assert!(session(&app, cx, |s| b::envoi(s, id).is_none()));
}

/// Une facture émise est figée : son PDF reste celui de l'émission quand les mentions changent,
/// et Ctrl+Z ne défait pas ce qu'un collègue a changé depuis.
#[gpui_kit::test]
fn une_facture_emise_ne_change_plus(cx: &mut TestAppContext) {
    use reelin_core::facturation::{Invoice, Line, Payment, doc_id};
    use reelin_socle::billing as b;
    use reelin_socle::screens::bill_docs::pdf_of;
    let (_, app) = ouvrir("dossiers", cx);
    let socle = app.read_with(cx, |a, _| a.cleis.clone().unwrap());
    let id = doc_id();
    let pdf = |cx: &mut TestAppContext| session(&app, cx, |s| pdf_of(s, id).unwrap());
    socle.update(cx, |a, cx| {
        a.billing_do(cx, |s| {
            let modele = b::invoices(s)[0].clone();
            let i = Invoice {
                id,
                number: String::new(),
                steps: vec![],
                payments: vec![],
                quote: None,
                lines: vec![Line {
                    description: "Affiche".into(),
                    qty: 1_000,
                    price: 50_000,
                    vat: 2_000,
                    ..Default::default()
                }],
                ..modele
            };
            b::save(s, i, "essai")
        });
        a.bill_issue(id, cx);
    });
    let emis = pdf(cx);
    socle.update(cx, |a, cx| {
        a.billing_do(cx, |s| {
            let mut st = b::settings(s);
            st.legal_name = "Autre Nom SAS".into();
            b::save(s, st, "mentions")?;
            let mut i = b::invoice(s, id).unwrap().clone();
            i.title = "Réécrite".into();
            assert!(
                b::write(s, i).is_err(),
                "une facture émise ne se réécrit pas"
            );
            Ok(())
        });
    });
    assert!(emis == pdf(cx), "le PDF envoyé reste le même");

    // Un paiement noté ici, puis un autre par un collègue : Ctrl+Z refuse.
    let payer = |cents| {
        move |s: &mut reelin_socle::app::Session| {
            let mut i = b::invoice(s, id).unwrap().clone();
            i.payments.push(Payment {
                cents,
                ..Default::default()
            });
            i
        }
    };
    socle.update(cx, |a, cx| {
        a.billing_do(cx, |s| {
            let i = payer(100)(s);
            b::save(s, i, "paiement")
        });
        a.billing_do(cx, |s| {
            let i = payer(200)(s);
            b::write(s, i)
        });
        a.billing_undo(false, cx);
    });
    assert_eq!(
        session(&app, cx, |s| b::invoice(s, id).unwrap().paid()),
        300
    );
}

/// Un devis ouvert puis quitté sans rien y écrire ne reste pas ; avec un objet, il reste.
#[gpui_kit::test]
fn un_devis_vide_s_efface(cx: &mut TestAppContext) {
    use reelin_socle::billing as b;
    use reelin_socle::screens::billing::View;
    let (_, app) = ouvrir("dossiers", cx);
    let cleis = app.read_with(cx, |a, _| a.cleis.clone().unwrap());
    let devis = |cx: &mut TestAppContext| session(&app, cx, |s| b::quotes(s).len());
    let avant = devis(cx);
    for (objet, reste) in [("", 0), ("Captation du colloque", 1)] {
        let dossier = session(&app, cx, |s| b::projects(s)[0].page);
        cleis.update(cx, |a, cx| a.bill_new_quote(Some(dossier), cx));
        cx.run_until_parked();
        assert_eq!(devis(cx), avant + 1);
        cleis.update(cx, |a, _| {
            let s = a.session().unwrap();
            let View::Quote(id) = s.billing.ui.view else {
                panic!("le devis s'ouvre")
            };
            let mut q = b::quote(s, id).unwrap().clone();
            q.objet = objet.into();
            b::save(s, q, "essai").unwrap();
        });
        cleis.update(cx, |a, cx| a.bill_go(View::Quotes, cx));
        cx.executor()
            .advance_clock(std::time::Duration::from_secs(2));
        cx.run_until_parked();
        assert_eq!(devis(cx), avant + reste, "objet « {objet} »");
    }
}

/// « Aller à… » : quelques lettres mènent à une société, puis Entrée ouvre sa fiche.
#[gpui_kit::test]
fn aller_a_une_societe(cx: &mut TestAppContext) {
    let (h, app) = ouvrir("journee", cx);
    cx.update(|cx| reelin_app::menu::install(cx, app.clone(), h));
    cx.simulate_keystrokes(h, &cmd("k"));
    cx.run_until_parked();
    let nom = app.read_with(cx, |a, _| {
        assert!(a.palette.is_some());
        a.base.societes.values().next().unwrap().nom.clone()
    });
    cx.update_window(h, |_, w, cx| w.input(&nom, cx)).unwrap();
    cx.run_until_parked();
    let vus = app.read_with(cx, |a, cx| a.chercher_partout(&nom, cx));
    assert_eq!(vus[0].titre, nom);
    cx.simulate_keystrokes(h, "enter");
    cx.run_until_parked();
    app.read_with(cx, |a, _| {
        assert!(a.palette.is_none());
        assert_eq!(a.onglet, reelin_app::app::Onglet::Contacts);
    });
    cliquer(h, "suivi-exclure", cx);
    cliquer(h, "dlg-ok", cx);
    let exclue = app.read_with(cx, |a, _| {
        a.base
            .societes
            .values()
            .find(|s| s.nom == nom)
            .unwrap()
            .exclue
            .clone()
    });
    assert!(exclue.is_some());
    cliquer(h, "suivi-reprendre", cx);
    assert!(app.read_with(cx, |a, _| {
        a.base.societes.values().all(|s| s.exclue.is_none())
    }));
}

/// Cmd+Z défait un changement d'étape ; la raison d'une perte se choisit d'un clic.
#[gpui_kit::test]
fn la_prospection_s_annule(cx: &mut TestAppContext) {
    use reelin_core::Statut;
    let (h, app) = ouvrir_sur("prospection", Some("fiche"), cx);
    cx.update(|cx| reelin_app::menu::install(cx, app.clone(), h));
    let id = app.read_with(cx, |a, _| a.piste.clone().unwrap());
    let lire = |cx: &mut TestAppContext| {
        app.read_with(cx, |a, _| {
            let l = &a.base.pistes[&id];
            (l.statut, l.motif.clone())
        })
    };
    let avant = lire(cx);
    cliquer(h, "st-Perdue", cx);
    cliquer(h, "motif-0", cx);
    assert_eq!(lire(cx), (Statut::Perdue, "Prix".to_owned()));
    for _ in 0..2 {
        cx.simulate_keystrokes(h, &cmd("z"));
        cx.run_until_parked();
    }
    assert_eq!(lire(cx), avant);
    cx.simulate_keystrokes(h, &cmd("shift-z"));
    cx.run_until_parked();
    assert_eq!(lire(cx).0, Statut::Perdue);
}

/// L-25 : le devis signé rend la société cliente et passe le dossier en production ; la suite du
/// dossier se prévoit depuis sa page.
#[gpui_kit::test]
fn un_devis_signe_fait_un_client(cx: &mut TestAppContext) {
    use reelin_socle::billing as b;
    let (h, app) = ouvrir("dossiers", cx);
    let socle = app.read_with(cx, |a, _| a.cleis.clone().unwrap());
    let (devis, societe, dossier) = app.update(cx, |a, cx| {
        let s = a.session(cx).unwrap();
        let q = b::quotes(s)
            .into_iter()
            .find(|q| {
                q.status != reelin_core::facturation::QuoteStatus::Signed
                    && q.project.is_some_and(|p| {
                        a.base.dossiers.contains_key(&p.to_string())
                            && b::projects(s).iter().any(|x| x.page.0 == p.0 && !x.done)
                    })
            })
            .unwrap();
        let so = a.base.societes.values().find(|s| !s.client).unwrap();
        (q.id, so.id.clone(), q.project.unwrap().to_string())
    });
    app.update(cx, |a, _| {
        let mut d = a.base.dossiers[&dossier].clone();
        d.etape = reelin_core::Etape::AvantVente;
        a.base.modifier_dossier(d, 1).unwrap();
    });
    let contact = reelin_app::contacts::id_contact(&societe).unwrap();
    socle.update(cx, |a, cx| {
        a.billing_do(cx, |s| {
            let mut q = b::quote(s, devis).unwrap().clone();
            q.client = b::party_of(s, Some(contact));
            q.status = reelin_core::facturation::QuoteStatus::Signed;
            b::save(s, q, "signé")
        })
    });
    cx.run_until_parked();
    app.read_with(cx, |a, _| {
        assert!(a.base.societes[&societe].client);
        assert_eq!(
            a.base.dossiers[&dossier].etape,
            reelin_core::Etape::Production
        );
    });
    app.update(cx, |a, cx| {
        let page = reelin_app::clients::page(&dossier).unwrap();
        a.voir_liste(reelin_socle::screens::billing::View::Project(page), cx)
    });
    cx.run_until_parked();
    cliquer(h, "bill-project-suite", cx);
    cliquer(h, "su-etape-1", cx);
    cliquer(h, "dlg-ok", cx);
    app.read_with(cx, |a, _| {
        assert_eq!(
            a.base.dossiers[&dossier].etape,
            reelin_core::Etape::AppelOffres
        )
    });
}

/// P6 : des pistes cochées dans la liste changent d'étape ensemble. C16 : une personne effacée
/// ne revient pas avec Cmd+Z.
#[gpui_kit::test]
fn plusieurs_pistes_d_un_coup(cx: &mut TestAppContext) {
    let (h, app) = ouvrir_sur("prospection", Some("pistes"), cx);
    cx.update(|cx| reelin_app::menu::install(cx, app.clone(), h));
    cliquer(h, "v-list", cx);
    cliquer(h, "lot-toutes", cx);
    let n = app.read_with(cx, |a, _| a.choisies.len());
    assert!(n > 1);
    cliquer(h, "lot-modifier", cx);
    cliquer(h, "lo-etape-3", cx);
    cliquer(h, "dlg-ok", cx);
    let voulu = reelin_core::Statut::TOUS[3];
    let combien = |cx: &mut TestAppContext| {
        app.read_with(cx, |a, _| {
            a.base.pistes.values().filter(|l| l.statut == voulu).count()
        })
    };
    assert!(combien(cx) > 1);
    let p = app.update(cx, |a, cx| {
        let p = a.base.pistes.values().next().unwrap().personne.clone();
        a.effacer_personnes(std::slice::from_ref(&p), cx);
        p
    });
    cx.run_until_parked();
    cx.simulate_keystrokes(h, &cmd("z"));
    cx.run_until_parked();
    assert!(!app.read_with(cx, |a, _| a.base.personnes.contains_key(&p)));
    session(&app, cx, |s| {
        assert!(s.contacts.iter().all(|c| c.id.to_string() != p))
    });
}

/// La saisie au clavier d'un devis (D-52), le déplacement guidé (D-67), la devise (D-64) et
/// l'accord-cadre d'un client (D-69).
#[gpui_kit::test]
fn un_devis_se_tape_et_suit_son_client(cx: &mut TestAppContext) {
    use reelin_core::facturation::{LineKind, Quote, QuoteStatus, Unit};
    use reelin_socle::billing as b;
    use reelin_socle::screens::billing::{Field, View};
    let (h, app) = ouvrir("dossiers", cx);
    let cleis = app.read_with(cx, |a, _| a.cleis.clone().unwrap());
    // Un brouillon vide pour un client connu, et une activité à la journée, sans option.
    let (id, client, activite) = cleis.update(cx, |a, cx| {
        let s = a.session().unwrap();
        let client = b::clients(s)[0];
        let cat = reelin_socle::catalogue::catalogue(s);
        let activite = b::rates(s)
            .activities
            .into_iter()
            .find(|x| {
                x.unit == Unit::Day
                    && x.price() > 0
                    && cat
                        .fiche(&x.id)
                        .is_none_or(|f| f.options.is_empty() && !f.archivee)
            })
            .unwrap();
        let modele = b::quotes(s)[0].clone();
        let q = Quote {
            id: reelin_core::facturation::doc_id(),
            number: "D-ESSAI".into(),
            status: QuoteStatus::Draft,
            lines: vec![],
            client: b::party_of(s, Some(client)),
            deplacement: None,
            ..modele
        };
        let id = q.id;
        b::save(s, q, "essai").unwrap();
        a.bill_go(View::Quote(id), cx);
        a.bill_add_line(id, "text".into(), cx);
        (id, client, activite)
    });
    cx.run_until_parked();
    for _ in 0..3 {
        cx.update_window(h, |_, w, cx| w.render_frame(cx)).unwrap();
        cx.run_until_parked();
    }
    let devis = |cx: &mut TestAppContext| {
        cleis.update(cx, |a, _| {
            b::quote(a.session().unwrap(), id).unwrap().clone()
        })
    };
    // Le nom tapé propose l'activité ; Entrée la prend, la quantité suit.
    cx.update_window(h, |_, w, cx| w.input(&activite.name, cx))
        .unwrap();
    cx.run_until_parked();
    cx.update_window(h, |_, w, cx| {
        w.render_frame(cx);
        assert!(w.try_find("bl-suggestions").is_some());
    })
    .unwrap();
    cx.simulate_keystrokes(h, "enter");
    cx.run_until_parked();
    let q = devis(cx);
    assert_eq!(q.lines.len(), 1);
    assert_eq!(q.lines[0].kind, LineKind::Activity(activite.id.clone()));
    let prix = q.lines[0].price;
    for _ in 0..3 {
        cx.update_window(h, |_, w, cx| w.render_frame(cx)).unwrap();
        cx.run_until_parked();
    }
    cx.update_window(h, |_, w, cx| w.input("3", cx)).unwrap();
    cx.simulate_keystrokes(h, "enter");
    cx.run_until_parked();
    let q = devis(cx);
    assert_eq!(q.lines[0].qty, 3000);
    assert_eq!(q.lines.len(), 2, "une ligne neuve attend la suite");
    for _ in 0..3 {
        cx.update_window(h, |_, w, cx| w.render_frame(cx)).unwrap();
        cx.run_until_parked();
    }
    // Entrée sur la ligne vide : la saisie est finie.
    cx.simulate_keystrokes(h, "enter");
    cx.run_until_parked();
    assert_eq!(devis(cx).lines.len(), 1);
    // Le déplacement : une personne, trois jours, au prix coûtant.
    cliquer(h, "bl-dep", cx);
    cliquer(h, "dep-veille", cx);
    cliquer(h, "bill-dlg-ok", cx);
    let q = devis(cx);
    let d = q.deplacement.clone().unwrap();
    assert_eq!((d.personnes, d.jours, d.veille), (1, 3, true));
    assert_eq!(d.lignes.len(), 3);
    assert!(q.lines.iter().filter(|l| l.provision).count() == 3);
    // Un accord-cadre, puis le client choisi à nouveau : son prix.
    cleis.update(cx, |a, _| {
        let s = a.session().unwrap();
        reelin_socle::catalogue::changer_accords(s, &activite.id, |v| {
            v.push(reelin_core::catalogue::PrixAccord {
                client: Some(b::VersReelin::r(client)),
                prix: prix - 100,
                ..Default::default()
            })
        })
        .unwrap();
    });
    let choisir = |f: Field, k: &str, cx: &mut TestAppContext| {
        cx.update_window(h, |_, w, cx| {
            cleis.update(cx, |a, cx| a.bill_choose(f, k.to_owned(), w, cx))
        })
        .unwrap();
        cx.run_until_parked();
    };
    choisir(Field::QuoteClient(id), &client.to_string(), cx);
    let q = devis(cx);
    assert!(q.lines[0].accord || q.lines[1].accord);
    let total = q.totaux_eur().excl;
    // Le client passe au Royaume-Uni et en livres : TVA à 0, mention, prix convertis.
    use reelin_socle::screens::bill_devis::Volet;
    choisir(Field::Client(client, Volet::Pays), "GB", cx);
    choisir(Field::Client(client, Volet::Devise), "GBP", cx);
    cx.update_window(h, |_, w, cx| {
        cleis.update(cx, |a, cx| {
            a.bill_commit(&format!("q.{id}.cours"), "0,8".into(), w, cx)
        })
    })
    .unwrap();
    let q = devis(cx);
    assert_eq!((q.devise(), q.cours), ("GBP", 8_000));
    assert!(q.totals().vat_total() == 0 && q.totals().excl < total);
    assert!((q.totaux_eur().excl - total).abs() < 20);
    let (nom, pdf) = cleis.update(cx, |a, _| {
        reelin_socle::screens::bill_docs::pdf_of(a.session().unwrap(), id).unwrap()
    });
    assert!(nom.ends_with(".pdf") && !pdf.is_empty());
    cliquer(h, "bq-devise", cx);
}

/// Retour du 24/12/2026 : le descriptif écrit dans le catalogue arrive sous la ligne du devis, dans
/// sa langue ; celui d'une ligne s'ouvre d'un bouton, sans clic droit, et n'est jamais écrasé.
#[gpui_kit::test]
fn le_descriptif_du_catalogue_arrive_dans_le_devis(cx: &mut TestAppContext) {
    use reelin_core::facturation::{LineKind, Quote, QuoteStatus};
    use reelin_socle::billing as b;
    use reelin_socle::screens::billing::View;
    const TEXTE: &str = "Caméra légère, optiques de base,\ntrépied et stabilisateur";
    let (h, app) = ouvrir("dossiers", cx);
    let cleis = app.read_with(cx, |a, _| a.cleis.clone().unwrap());
    let dessiner = |cx: &mut TestAppContext| {
        for _ in 0..3 {
            cx.update_window(h, |_, w, cx| w.render_frame(cx)).unwrap();
            cx.run_until_parked();
        }
    };
    // Dans la fiche du catalogue, le descriptif s'écrit en grand.
    let activite = cleis.update(cx, |a, cx| {
        let s = a.session().unwrap();
        let cat = reelin_socle::catalogue::catalogue(s);
        let x = b::rates(s)
            .activities
            .into_iter()
            .find(|x| {
                cat.fiche(&x.id)
                    .is_none_or(|f| f.options.is_empty() && f.texte.is_empty() && !f.archivee)
            })
            .unwrap();
        a.bill_go(View::Rates, cx);
        let s = a.session().unwrap();
        s.billing.ui.cat_fiche = Some(x.id.clone());
        cx.notify();
        x
    });
    dessiner(cx);
    cliquer(h, "cat-descriptif", cx);
    dessiner(cx);
    cx.update_window(h, |_, w, cx| w.input(TEXTE, cx)).unwrap();
    cx.run_until_parked();
    cliquer(h, "bill-dlg-ok", cx);
    let ids = cleis.update(cx, |a, cx| {
        let s = a.session().unwrap();
        let mut cat = reelin_socle::catalogue::catalogue(s);
        assert_eq!(cat.fiche(&activite.id).unwrap().texte, TEXTE);
        cat.fiche_mut(&activite.id).texte_en = "Light camera kit".into();
        reelin_socle::catalogue::enregistrer(s, cat, "essai").unwrap();
        let modele = b::quotes(s)[0].clone();
        ["", "en"].map(|langue| {
            let q = Quote {
                id: reelin_core::facturation::doc_id(),
                number: format!("D-ESSAI-{langue}"),
                status: QuoteStatus::Draft,
                langue: langue.into(),
                lines: vec![],
                deplacement: None,
                ..modele.clone()
            };
            let id = q.id;
            b::save(a.session().unwrap(), q, "essai").unwrap();
            a.bill_add_line(id, activite.id.clone(), cx);
            a.bill_add_line(id, "text".into(), cx);
            id
        })
    });
    cx.run_until_parked();
    let lignes = |id, cx: &mut TestAppContext| {
        cleis.update(cx, |a, _| {
            b::quote(a.session().unwrap(), id).unwrap().lines.clone()
        })
    };
    let de_l_activite = |id, cx: &mut TestAppContext| {
        lignes(id, cx)
            .into_iter()
            .find(|l| matches!(l.kind, LineKind::Activity(_)))
            .unwrap()
            .texte
    };
    assert_eq!(de_l_activite(ids[0], cx), TEXTE);
    assert_eq!(de_l_activite(ids[1], cx), "Light camera kit");
    // Une ligne sans descriptif a son bouton ; le texte écrit reste si la ligne devient une activité.
    let rang = lignes(ids[0], cx).len() - 1;
    cleis.update(cx, |a, cx| a.bill_go(View::Quote(ids[0]), cx));
    dessiner(cx);
    cliquer(h, format!("bl-descr-{rang}").leak(), cx);
    dessiner(cx);
    cx.update_window(h, |_, w, cx| w.input("Écrit à la main", cx))
        .unwrap();
    cx.run_until_parked();
    cliquer(h, "bill-dlg-ok", cx);
    assert_eq!(lignes(ids[0], cx)[rang].texte, "Écrit à la main");
    cleis.update(cx, |a, cx| {
        let s = a.session().unwrap();
        s.billing.ui.focus_box = Some(format!("q.{}.l.{rang}.desc", ids[0]));
        cx.notify();
    });
    dessiner(cx);
    cx.update_window(h, |_, w, cx| w.input(&activite.name, cx))
        .unwrap();
    dessiner(cx);
    cx.simulate_keystrokes(h, "enter");
    cx.run_until_parked();
    let l = lignes(ids[0], cx)[rang].clone();
    assert_eq!(l.kind, LineKind::Activity(activite.id.clone()));
    assert_eq!(l.texte, "Écrit à la main");
}

/// Une note de frais : saisie en TTC, TVA de l'hôtel, justificatif rangé, validation, liste des
/// frais à rembourser, puis l'écart avec la provision refacturé une seule fois.
#[gpui_kit::test]
fn une_note_de_frais_de_bout_en_bout(cx: &mut TestAppContext) {
    use reelin_core::facturation::PurchaseStatus;
    use reelin_socle::billing::{self as b, VersReelin};
    let (h, app) = ouvrir_sur("dossiers", Some("dossier"), cx);
    let page = session(&app, cx, |s| {
        let reelin_socle::screens::billing::View::Project(p) = s.billing.ui.view else {
            panic!("un dossier ouvert");
        };
        p
    });
    cliquer(h, "bp-new-expense", cx);
    let champ = |k: &str, cx: &mut TestAppContext| {
        let k = format!("dlg.fr.{k}");
        for _ in 0..3 {
            cx.update_window(h, |_, w, cx| w.render_frame(cx)).unwrap();
            cx.run_until_parked();
        }
        session(&app, cx, |s| s.billing.ui.boxes.map[&k].input.clone())
    };
    let c = champ("fournisseur", cx);
    ecrire_dans(h, &c, "Hôtel du Port", cx);
    cliquer(h, "frais-categorie", cx);
    cliquer(h, "bpick-0", cx);
    let c = champ("l.0.libelle", cx);
    ecrire_dans(h, &c, "Chambre", cx);
    let c = champ("l.0.montant", cx);
    ecrire_dans(h, &c, "110", cx);
    cliquer(h, "frais-l-plus", cx);
    let c = champ("l.1.libelle", cx);
    ecrire_dans(h, &c, "Petit-déjeuner", cx);
    let c = champ("l.1.montant", cx);
    ecrire_dans(h, &c, "14", cx);
    let f = std::env::temp_dir().join(format!("reelin-frais-{}.pdf", std::process::id()));
    std::fs::write(&f, b"%PDF-1.4 essai").unwrap();
    let cleis = app.read_with(cx, |a, _| a.cleis.clone().unwrap());
    cleis.update(cx, |a, cx| a.bill_frais_fichier(f.clone(), cx));
    std::fs::remove_file(&f).unwrap();
    cx.run_until_parked();
    cliquer(h, "bill-dlg-ok", cx);
    let note = |cx: &mut TestAppContext| {
        session(&app, cx, |s| {
            b::purchases(s)
                .into_iter()
                .find(|p| p.supplier_name == "Hôtel du Port")
                .cloned()
                .expect("la note est écrite")
        })
    };
    let p = note(cx);
    assert_eq!((p.excl, p.vat), (12_273, 127), "petit-déjeuner seul");
    assert_eq!(p.description, "Chambre, Petit-déjeuner");
    assert_eq!(p.project, Some(page.r()));
    assert_eq!(
        p.file.as_ref().unwrap().1.split('.').next_back(),
        Some("pdf")
    );
    cleis.update(cx, |a, cx| {
        a.bill_purchase_status(p.id, PurchaseStatus::Approved, cx)
    });
    let p = note(cx);
    assert!(reelin_core::frais::rembourse_a(&p).is_some());
    // Modifiée après validation : à revalider.
    cleis.update(cx, |a, cx| a.bill_frais(Some(p.id), None, cx));
    cx.run_until_parked();
    let c = champ("l.0.montant", cx);
    ecrire_dans(h, &c, "120", cx);
    cliquer(h, "bill-dlg-ok", cx);
    assert_eq!(note(cx).status, PurchaseStatus::Received);
}

#[gpui_kit::test]
fn le_pilotage_se_regle_et_ouvre_ses_dossiers(cx: &mut TestAppContext) {
    let (h, app) = ouvrir("pilotage", cx);
    let objectif = |cx: &mut TestAppContext| {
        app.read_with(cx, |a, _| {
            a.base
                .reglages
                .objectifs
                .values()
                .copied()
                .max()
                .unwrap_or(0)
        })
    };
    let avant = objectif(cx);
    cliquer(h, "pl-obj-2-false", cx);
    let champ = app.read_with(cx, |a, _| a.pilotage.champ().expect("la case est ouverte"));
    ecrire_dans(h, &champ, "88 000", cx);
    cx.simulate_keystrokes(h, "enter");
    cx.run_until_parked();
    assert_ne!(avant, 8_800_000);
    assert_eq!(objectif(cx), 8_800_000);
    // Un groupe ouvre ses dossiers, et seulement eux.
    cliquer(h, "pl-clients", cx);
    cliquer(h, "pl-groupe-0", cx);
    let choisis = session(&app, cx, |s| s.billing.ui.choisis.clone());
    assert!(!choisis.expect("un choix").1.is_empty());
    cliquer(h, "bill-choisis", cx);
    assert!(session(&app, cx, |s| s.billing.ui.choisis.is_none()));
}

/// Les profils mis en service, puis Reelin vu par qui n'a pas de profil : les onglets, les écritures.
#[gpui_kit::test]
fn un_profil_ferme_ce_qu_il_ne_donne_pas(cx: &mut TestAppContext) {
    use reelin_app::app::Onglet;
    use reelin_core::droits::Droit;
    use reelin_socle::billing as b;
    let (h, app) = ouvrir("dossiers", cx);
    cx.update_window(h, |_, w, cx| {
        app.update(cx, |a, cx| {
            a.ouvrir_page_reglages(reelin_app::screens::reglages::DROITS, w, cx)
        });
        w.render_frame(cx);
    })
    .unwrap();
    cliquer(h, "pr-service", cx);
    cliquer(h, "pr-studio-VoirDossiers", cx);
    app.read_with(cx, |a, _| {
        let m = a
            .base
            .profils
            .profils
            .iter()
            .find(|p| p.id == "studio")
            .unwrap();
        assert!(m.droits.contains(&Droit::VoirDossiers));
    });
    cliquer(h, "pr-nom-studio", cx);
    cliquer(h, "pr-essayer", cx);
    app.read_with(cx, |a, cx| {
        assert!(!a.facturation_admin(cx) && a.vrai_admin(cx));
        assert!(a.onglet_permis(Onglet::Dossiers, cx) && !a.onglet_permis(Onglet::Pilotage, cx));
        assert!(!a.droit(Droit::Devis, cx));
    });
    let refus = app.update(cx, |a, cx| {
        a.cleis.as_ref().unwrap().update(cx, |c, _| {
            let s = c.session().unwrap();
            let q = b::quotes(s)[0].clone();
            let avant = q.title.clone();
            let mut change = q.clone();
            change.title = "Autre titre".into();
            let r = b::save(s, change, "essai");
            assert_eq!(b::quote(s, q.id).unwrap().title, avant);
            r
        })
    });
    assert!(refus.unwrap_err().contains("devis"));
    cliquer(h, "pr-revenir", cx);
    app.read_with(cx, |a, cx| assert!(a.droit(Droit::Devis, cx)));
}

/// Une entreprise sauvegardée, abîmée, puis reprise : tout revient, rien ne se double.
#[gpui_kit::test]
fn une_sauvegarde_rend_ce_qui_manque(cx: &mut TestAppContext) {
    use reelin_app::archive;
    use reelin_socle::billing as b;
    let (h, app) = ouvrir("dossiers", cx);
    let page = |cx: &mut TestAppContext| {
        cx.update_window(h, |_, w, cx| {
            app.update(cx, |a, cx| {
                a.ouvrir_page_reglages(reelin_app::screens::reglages::SAUVEGARDE, w, cx)
            });
            w.render_frame(cx);
        })
        .unwrap();
    };
    let prendre = |cx: &mut TestAppContext| {
        app.read_with(cx, |a, cx| {
            let c = a.cleis.as_ref().unwrap().read(cx);
            let reelin_socle::app::Phase::Main(s) = &c.phase else {
                panic!("fermé")
            };
            archive::exporter(s, &a.base, "Bac à sable", 1)
        })
    };
    page(cx);
    let avant = prendre(cx);
    // Un devis et une piste disparaissent.
    let piste = app.update(cx, |a, cx| {
        a.cleis.as_ref().unwrap().update(cx, |c, _| {
            let s = c.session().unwrap();
            let q = b::quotes(s)
                .into_iter()
                .find(|q| q.invoices.is_empty())
                .unwrap()
                .clone();
            b::remove::<reelin_core::facturation::Quote>(
                s,
                &q.id.to_string(),
                serde_json::from_value(serde_json::to_value(q.space).unwrap()).unwrap(),
                "essai",
            )
            .unwrap();
        });
        let id = a.base.pistes.keys().next().unwrap().clone();
        a.base.pistes.remove(&id);
        id
    });
    app.update(cx, |a, cx| a.montrer_archive(&avant, cx));
    cliquer(h, "sv-ajouter", cx);
    app.read_with(cx, |a, _| assert!(a.base.pistes.contains_key(&piste)));
    // L'effacement du devis, lui, reste au journal.
    let sans_journal = |mut a: reelin_core::archive::Archive| {
        a.fiches.retain(|f| f.sorte != "r.journal");
        a
    };
    let (avant_, apres) = (sans_journal(avant.clone()), sans_journal(prendre(cx)));
    assert_eq!(avant_.fiches.len(), apres.fiches.len());
    let ecarts: Vec<_> = reelin_core::archive::ecarts(&avant_, &apres)
        .into_iter()
        .filter(|e| !e.starts_with("différente bquote"))
        .collect();
    assert_eq!(ecarts, Vec::<String>::new());
    // Reprise une seconde fois : rien à ajouter.
    page(cx);
    app.update(cx, |a, cx| a.montrer_archive(&avant, cx));
    app.read_with(cx, |a, cx| {
        let c = a.cleis.as_ref().unwrap().read(cx);
        let reelin_socle::app::Phase::Main(s) = &c.phase else {
            panic!("fermé")
        };
        let ici = archive::toutes_les_fiches(s, &a.base, "", 1);
        assert!(
            reelin_core::archive::reprise(&avant, &ici)
                .fiches
                .is_empty()
        );
    });
}

/// Ma journée propose la relance ; le texte relu est copié et la relance notée, une seule fois.
#[gpui_kit::test]
fn une_facture_en_retard_se_relance(cx: &mut TestAppContext) {
    use reelin_core::relance::Niveau;
    use reelin_socle::billing as b;
    use reelin_socle::screens::bill_relance::a_relancer;
    let (h, app) = ouvrir("journee", cx);
    let id = session(&app, cx, |s| {
        let v = a_relancer(s);
        assert!(v.iter().all(|x| x.niveau == Niveau::Rappel));
        v.first().expect("une facture en retard").facture.id
    });
    let ligne: &'static str = Box::leak(format!("jr-{id}").into_boxed_str());
    cliquer(h, ligne, cx);
    cx.run_until_parked();
    let zone = session(&app, cx, |s| s.billing.ui.zone.clone().expect("le texte"));
    cx.update_window(h, |_, w, cx| {
        zone.update(cx, |z, cx| {
            assert!(z.value().contains("reste à régler"));
            z.set_value("Relu. Bien à vous.", w, cx)
        });
    })
    .unwrap();
    cliquer(h, "relance-copier", cx);
    session(&app, cx, |s| {
        let v: Vec<_> = b::relances(s).collect();
        assert_eq!(v.len(), 1);
        assert_eq!((v[0].facture, v[0].niveau), (id, Niveau::Rappel));
        assert!(a_relancer(s).iter().all(|x| x.facture.id != id));
    });
    let copie = cx.read_from_clipboard().and_then(|c| c.text()).unwrap();
    assert!(copie.contains("Bien à vous."), "{copie}");
    // La suivante monte d'un cran.
    cliquer(h, "binv-relancer", cx);
    session(&app, cx, |s| {
        assert_eq!(
            s.billing.ui.dialog,
            Some(reelin_socle::screens::billing::Dialog::Relance(
                id,
                Niveau::Ferme
            ))
        )
    });
}

#[gpui_kit::test]
fn la_tresorerie_part_du_solde_saisi(cx: &mut TestAppContext) {
    use reelin_socle::billing as b;
    let (h, app) = ouvrir("pilotage", cx);
    cliquer(h, "pl-tresorerie", cx);
    cliquer(h, "tr-solde", cx);
    let champ = app.read_with(cx, |a, _| {
        a.pilotage.tresorerie.saisie.as_ref().unwrap().champ()
    });
    ecrire_dans(h, &champ, "12 500", cx);
    cx.simulate_keystrokes(h, "enter");
    cx.run_until_parked();
    session(&app, cx, |s| {
        assert_eq!(b::cout_interne(s).unwrap().solde, Some(1_250_000));
        let v = reelin_app::screens::tresorerie::attendus(s);
        assert!(v.iter().any(|x| x.cents > 0) && v.iter().any(|x| x.cents < 0));
    });
    cliquer(h, "tr-mois-1", cx);
}

/// Tant que l'organisation n'est pas en service (D-59), aucun numéro n'est donné.
#[gpui_kit::test]
fn aucun_numero_avant_la_mise_en_service(cx: &mut TestAppContext) {
    use reelin_socle::billing as b;
    let (_, app) = ouvrir("dossiers", cx);
    let essai = |en_test: bool, cx: &mut TestAppContext| {
        let cleis = app.read_with(cx, |a, _| a.cleis.clone().unwrap());
        cleis.update(cx, |a, cx| {
            a.session().unwrap().billing.ui.en_test = en_test;
            let brouillon = b::invoices(a.session().unwrap())
                .iter()
                .find(|i| !i.issued())
                .map(|i| i.id);
            let avant = b::quotes(a.session().unwrap()).len();
            a.bill_new_quote_with(None, vec![], cx, |_, _, _| {});
            if let Some(id) = brouillon {
                a.bill_issue(id, cx);
                assert_ne!(
                    b::invoice(a.session().unwrap(), id).unwrap().issued(),
                    en_test
                );
            }
            b::quotes(a.session().unwrap()).len() - avant
        })
    };
    assert_eq!(essai(true, cx), 0);
    assert_eq!(essai(false, cx), 1);
    // Le bac à sable n'est jamais bloqué.
    app.read_with(cx, |a, cx| assert!(!a.en_test(cx)));
    let v = app.update(cx, |a, cx| {
        a.cleis
            .clone()
            .unwrap()
            .update(cx, |c, _| reelin_socle::reelin::prochains_numeros(c, 6000))
    });
    assert_eq!(v.len(), 5);
    assert!(v[2].1.starts_with("F-"));
}

/// Un devis envoyé qui change laisse une trace, lisible depuis le dossier (S3).
#[gpui_kit::test]
fn un_changement_se_lit_au_journal(cx: &mut TestAppContext) {
    use reelin_socle::billing as b;
    let (_, app) = ouvrir("dossiers", cx);
    let cleis = app.read_with(cx, |a, _| a.cleis.clone().unwrap());
    cleis.update(cx, |a, cx| {
        let s = a.session().unwrap();
        let avant = b::journal(s, None).len();
        let mut q = b::quotes(s)
            .into_iter()
            .find(|q| q.status == reelin_core::facturation::QuoteStatus::Sent)
            .unwrap()
            .clone();
        q.remise += 500;
        let page = q.project.map(b::VersCleis::c);
        b::save(s, q, "essai").unwrap();
        let v = b::journal(s, page);
        assert!(v[0].champs.iter().any(|c| c.nom == "Remise"));
        assert_eq!(b::journal(s, None).len(), avant + 1);
        // Ctrl+Z dans l'heure : il n'y a plus rien à lire.
        assert!(a.billing_undo(false, cx));
        let s = a.session().unwrap();
        assert_eq!(b::journal(s, None).len(), avant);
    });
}

/// Une sorte de fiche ajoutée à la facturation doit partir dans la sauvegarde.
#[test]
fn la_sauvegarde_n_oublie_aucune_sorte() {
    let lues = include_str!("../../reelin-socle/src/billing.rs")
        .lines()
        .filter(|l| l.starts_with("    load::<"))
        .count();
    let sauvees = include_str!("../src/archive.rs")
        .lines()
        .filter(|l| l.starts_with("    fiches(&mut a, &bi."))
        .count();
    assert!(lues > 10);
    assert_eq!(lues, sauvees);
}

/// Un doublon rejoint l'autre dossier avec ses pièces ; son numéro reste pris (D-05).
#[gpui_kit::test]
fn un_doublon_rejoint_l_autre_dossier(cx: &mut TestAppContext) {
    use reelin_socle::billing as b;
    use reelin_socle::screens::bill_fusion::{empechement, fusionner};
    let (_, app) = ouvrir("dossiers", cx);
    let cleis = app.read_with(cx, |a, _| a.cleis.clone().unwrap());
    cleis.update(cx, |a, cx| {
        let haut = reelin_socle::reelin::plus_haut_numero(a).unwrap();
        let s = a.session().unwrap();
        let v = b::projects(s);
        // Le site : un devis signé, un achat, une commande, aucune facture.
        let double = v.iter().find(|p| p.no == "5725").unwrap().page;
        let garde = v.iter().find(|p| p.no == "5649").unwrap().page;
        let facture = v.iter().find(|p| p.no == "5702").unwrap().page;
        assert!(empechement(s, facture).is_some());
        assert!(fusionner(s, facture, garde).is_err());
        let avant = b::figures_of(s, double);
        fusionner(s, double, garde).unwrap();
        assert_eq!(b::projects(s).len(), v.len() - 1);
        let apres = b::figures_of(s, garde);
        assert_eq!(
            (apres.quoted, apres.purchases),
            (avant.quoted, avant.purchases)
        );
        assert_eq!(reelin_socle::commandes::engage(s, double), 0);
        // Le plus haut numéro, fusionné à son tour, n'est pas redonné.
        let dernier = v.iter().max_by_key(|p| p.no.clone()).unwrap().page;
        if empechement(s, dernier).is_none() {
            fusionner(s, dernier, garde).unwrap();
        }
        assert_eq!(reelin_socle::reelin::plus_haut_numero(a), Some(haut));
        assert!(a.billing_undo(false, cx));
    });
}

/// Deux postes fusionnent les mêmes dossiers en sens contraire, puis un devis arrive sur le doublon.
#[gpui_kit::test]
fn des_fusions_croisees_gardent_un_dossier(cx: &mut TestAppContext) {
    use reelin_core::droits::Droit;
    use reelin_core::facturation::ProjectBill;
    use reelin_socle::billing::{self as b, VersReelin};
    use reelin_socle::screens::bill_fusion::fusionner;
    let (_, app) = ouvrir("dossiers", cx);
    session_mut(&app, cx, |s| {
        let v = b::projects(s);
        let page = |no: &str| v.iter().find(|p| p.no == no).unwrap().page;
        let (x, y) = (page("5725"), page("5649"));
        let devis = |s: &reelin_socle::app::Session, p: cleis_core::PageId| {
            (b::quotes(s).iter())
                .filter(|q| q.project == Some(p.r()))
                .count()
        };
        let (nx, ny) = (devis(s, x), devis(s, y));
        assert!(nx > 0);
        // Un profil qui ne touche pas aux achats : rien ne bouge, pas même le devis.
        let mut droits = Droit::sans_profil();
        droits.remove(&Droit::Achats);
        s.billing.ui.droits = Some(droits);
        let pas = s.billing.undo.len();
        assert!(fusionner(s, x, y).is_err());
        assert_eq!((devis(s, x), devis(s, y)), (nx, ny));
        assert_eq!((b::projects(s).len(), s.billing.undo.len()), (v.len(), pas));
        s.billing.ui.droits = None;
        for (de, vers) in [(x, y), (y, x)] {
            let space = b::space(s).unwrap();
            let p = b::project_bill(s, de).cloned().unwrap_or(ProjectBill {
                page: de.r(),
                space: space.r(),
                ..Default::default()
            });
            let fusion = Some(vers.r());
            b::write(s, ProjectBill { fusion, ..p }).unwrap();
        }
        // Un seul reste, le même partout, avec toutes les pièces.
        let reste = x.min(y);
        assert_eq!(b::projects(s).len(), v.len() - 1);
        assert!(b::projects(s).iter().any(|p| p.page == reste));
        b::rattacher(s);
        assert_eq!(devis(s, reste), nx + ny);
    });
}

/// Un périmètre : on n'y voit et n'y écrit que ses dossiers, et les numéros restent ceux de tous.
#[gpui_kit::test]
fn un_perimetre_ferme_les_autres_dossiers(cx: &mut TestAppContext) {
    use reelin_core::droits::Droit;
    use reelin_socle::billing::{self as b, VersCleis};
    let (_, app) = ouvrir("dossiers", cx);
    session_mut(&app, cx, |s| {
        let tous = b::projects(s).len();
        let numero = |s: &reelin_socle::app::Session| b::next_quote_number(s, 20_800);
        let avant = numero(s);
        let ici = b::quotes(s).iter().find_map(|q| q.project.c()).unwrap();
        let ailleurs = (b::quotes(s).into_iter())
            .find(|q| q.project.c().is_some_and(|p| p != ici))
            .unwrap()
            .clone();
        s.billing.ui.droits = Some(Droit::tous().collect());
        s.billing.ui.perimetre = Some([ici].into());
        assert!(tous > 1);
        assert_eq!(b::projects(s).len(), 1);
        assert!(b::quotes(s).iter().all(|q| q.project.c() == Some(ici)));
        assert!(b::invoices(s).iter().all(|i| i.project.c() == Some(ici)));
        assert!(b::quote(s, ailleurs.id).is_none());
        assert_eq!(
            numero(s),
            avant,
            "le numéro compte les devis qu'on ne voit pas"
        );
        // Ni changer un devis d'ailleurs, ni y envoyer un des siens.
        assert!(b::write(s, ailleurs.clone()).is_err());
        let mut mien = b::quotes(s)[0].clone();
        mien.title = "Changé".into();
        b::write(s, mien.clone()).unwrap();
        mien.project = ailleurs.project;
        assert!(b::write(s, mien).is_err());
    });
}

/// Émettre et noter un paiement sont deux droits.
#[gpui_kit::test]
fn noter_un_paiement_est_un_droit_a_part(cx: &mut TestAppContext) {
    use reelin_core::droits::Droit;
    use reelin_socle::billing as b;
    use reelin_socle::screens::bill_docs::record_payment;
    let (_, app) = ouvrir("dossiers", cx);
    session_mut(&app, cx, |s| {
        let id = b::invoices(s).iter().find(|i| i.issued()).unwrap().id;
        for (droit, passe) in [(Droit::Facturer, false), (Droit::Paiements, true)] {
            s.billing.ui.droits = Some([droit].into());
            let r = record_payment(s, id, 100, 20_800, String::new());
            assert_eq!(r.is_ok(), passe, "{droit:?}");
        }
    });
}

/// Ce que chacun voit se choisit sous son profil.
#[gpui_kit::test]
fn le_perimetre_se_choisit(cx: &mut TestAppContext) {
    let (h, app) = ouvrir("dossiers", cx);
    let page = |cx: &mut TestAppContext| {
        cx.update_window(h, |_, w, cx| {
            app.update(cx, |a, cx| {
                a.ouvrir_page_reglages(reelin_app::screens::reglages::DROITS, w, cx)
            });
            w.render_frame(cx);
            let s = app.read(cx).session(cx).unwrap();
            s.scrolls.handle("settings-body").scroll_to_bottom();
            w.render_frame(cx);
        })
        .unwrap();
    };
    page(cx);
    app.update(cx, |a, cx| a.regler_profils(|_| {}, cx));
    page(cx);
    let marque = app.read_with(cx, |a, _| a.base.marques.keys().next().unwrap().clone());
    cliquer(h, "pr-p0-chef-de-pole", cx);
    cliquer(h, "pr-vu-0", cx);
    cliquer(h, format!("pr-m-{marque}").leak(), cx);
    app.read_with(cx, |a, _| {
        assert!(a.base.profils.perimetres[0].marques.contains(&marque));
    });
    cliquer(h, "pr-tout", cx);
    app.read_with(cx, |a, _| assert!(a.base.profils.perimetres.is_empty()));
}

/// Un profil sans les factures ne les trouve ni dans les exports ni dans la trésorerie.
#[gpui_kit::test]
fn les_exports_suivent_les_droits(cx: &mut TestAppContext) {
    use reelin_app::export_facturation::calculer;
    use reelin_core::droits::Droit;
    use reelin_core::export::{Contenu, Modele};
    let (_, app) = ouvrir("pilotage", cx);
    for voit in [true, false] {
        let mut droits = Droit::sans_profil();
        droits.remove(&Droit::Achats);
        droits.remove(&Droit::Facturer);
        if voit {
            droits.insert(Droit::VoirFactures);
        }
        session_mut(&app, cx, |s| s.billing.ui.droits = Some(droits));
        app.read_with(cx, |a, cx| {
            let s = a.session(cx).unwrap();
            for contenu in Contenu::TOUS {
                let t = calculer(
                    s,
                    &a.base,
                    &Modele {
                        contenu,
                        ..Default::default()
                    },
                );
                let ferme = matches!(contenu, Contenu::Factures | Contenu::Achats) && !voit;
                assert_eq!(t.titres.is_empty(), ferme, "{contenu:?}");
            }
        });
    }
}

/// L'en-tête du devis se compose dans sa fenêtre ; une rubrique vide ne s'imprime pas.
#[gpui_kit::test]
fn la_fiche_projet_compose_l_en_tete(cx: &mut TestAppContext) {
    use reelin_socle::billing as b;
    use reelin_socle::screens::billing::Dialog;
    let (h, app) = ouvrir_sur("dossiers", Some("devis"), cx);
    let id = session(&app, cx, |s| match s.billing.ui.view {
        reelin_socle::screens::billing::View::Quote(id) => id,
        v => panic!("{v:?}"),
    });
    let avant = session(&app, cx, |s| b::quote(s, id).unwrap().introduction.clone());
    cliquer(h, "bq-entete", cx);
    assert!(session(&app, cx, |s| s.billing.ui.dialog
        == Some(Dialog::Entete(id))));
    cliquer(h, "bq-rubriques", cx);
    let zone = session(&app, cx, |s| s.billing.ui.zone.clone().unwrap());
    let texte = zone.read_with(cx, |z, _| z.value().to_string());
    assert!(texte.contains("Livrables : ") && texte.contains("Langues : "));
    cliquer(h, "bill-dlg-ok", cx);
    let apres = session(&app, cx, |s| b::quote(s, id).unwrap().introduction.clone());
    assert_eq!(apres, avant);
}

/// Le client en tête d'un dossier mène à tous ses dossiers.
#[gpui_kit::test]
fn le_client_mene_a_tous_ses_dossiers(cx: &mut TestAppContext) {
    use reelin_socle::billing as b;
    let (h, app) = ouvrir_sur("dossiers", Some("dossier"), cx);
    cliquer(h, "bp-client", cx);
    session(&app, cx, |s| {
        let (nom, pages) = s.billing.ui.choisis.clone().expect("une liste réduite");
        for p in b::projects(s) {
            assert_eq!(
                pages.contains(&p.page),
                b::contact_name(s, p.client) == nom,
                "{}",
                p.name
            );
        }
    });
}

/// Retour du 25/12/2026 : les dossiers du catalogue se voient au centre et se replient ; un tri par
/// prix rend une liste d'un seul tenant, et une activité ajoutée déplie son dossier.
#[gpui_kit::test]
fn le_catalogue_se_range_par_dossier_au_centre(cx: &mut TestAppContext) {
    use reelin_socle::screens::billing::View;
    let (h, app) = ouvrir("dossiers", cx);
    let cleis = app.read_with(cx, |a, _| a.cleis.clone().unwrap());
    let (dossier, activite) = cleis.update(cx, |a, cx| {
        a.bill_go(View::Rates, cx);
        let s = a.session().unwrap();
        let cat = reelin_socle::catalogue::catalogue(s);
        // Le premier dossier : son titre est en haut de la liste.
        let d = cat.arbre()[0].0.id.clone();
        let x = reelin_socle::billing::rates(s)
            .activities
            .into_iter()
            .find(|x| {
                cat.fiche(&x.id)
                    .is_some_and(|f| f.dossier.as_ref() == Some(&d) && !f.archivee)
            })
            .unwrap();
        (d, x.id)
    });
    let id = |s: String| -> &'static str { Box::leak(s.into_boxed_str()) };
    let titre = id(format!("cat-t-{dossier}"));
    let ligne = id(format!("cat-l-{activite}"));
    let voit = |quoi: &'static str, cx: &mut TestAppContext| {
        cx.update_window(h, |_, w, cx| {
            w.render_frame(cx);
            w.try_find(quoi).is_some()
        })
        .unwrap()
    };
    assert!(voit(titre, cx) && voit(ligne, cx));
    cliquer(h, titre, cx);
    assert!(voit(titre, cx) && !voit(ligne, cx));
    // Trié par prix : plus de titres, tout se voit ; trié par nom, le repli est retrouvé.
    cliquer(h, "cat-tri-prix", cx);
    assert!(!voit(titre, cx) && voit(ligne, cx));
    cliquer(h, "cat-tri-nom", cx);
    assert!(voit(titre, cx) && !voit(ligne, cx));
    // Un sens, l'autre, puis l'ordre du catalogue.
    for tri in [Some(("nom", true)), None] {
        cliquer(h, "cat-tri-nom", cx);
        cleis.update(cx, |a, _| {
            assert_eq!(a.session().unwrap().billing.ui.cat_tri, tri);
        });
    }
    // Une activité ajoutée dans ce dossier le déplie.
    cleis.update(cx, |a, cx| {
        a.session().unwrap().billing.ui.cat_choix = Some(dossier.clone());
        a.cat_nouvelle_activite(cx);
        a.session().unwrap().billing.ui.cat_choix = None;
        cx.notify();
    });
    assert!(voit(titre, cx) && voit(ligne, cx));
    // Rangée à la main : la nouvelle passe devant, un pas de Ctrl+Z la remet.
    cleis.update(cx, |a, cx| {
        let ordre = |a: &mut reelin_socle::app::SocleApp| {
            let s = a.session().unwrap();
            let (r, c) = (
                reelin_socle::billing::rates(s),
                reelin_socle::catalogue::catalogue(s),
            );
            let mut v = r
                .activities
                .iter()
                .filter(|x| !c.archivee(&x.id))
                .collect::<Vec<_>>();
            c.ordonner(&mut v);
            v.iter().map(|x| x.id.clone()).collect::<Vec<_>>()
        };
        let avant = ordre(a);
        let neuve = a.session().unwrap().billing.ui.cat_fiche.clone().unwrap();
        a.cat_ranger(vec![neuve.clone()], avant[0].clone(), false, cx);
        assert_eq!(ordre(a)[0], neuve);
        a.billing_undo(false, cx);
        assert_eq!(ordre(a), avant);
    });
}

/// « Écrire un mail » (25/12/2026) : le modèle de la marque est rempli ; en organisation d'essai
/// rien ne s'ouvre, le texte est copié ; l'envoi n'entre au suivi qu'une fois confirmé.
#[gpui_kit::test]
fn ecrire_un_mail_depuis_une_piste(cx: &mut TestAppContext) {
    use reelin_core::courriel::Modele;
    let (h, app) = ouvrir("prospection", cx);
    let piste = cx
        .update_window(h, |_, w, cx| {
            app.update(cx, |a, cx| {
                let l = a
                    .base
                    .pistes
                    .values()
                    .find(|l| {
                        l.statut == reelin_core::Statut::Connectee
                            && a.base.personnes[&l.personne].opposee.is_none()
                    })
                    .unwrap()
                    .clone();
                let mut p = a.base.personnes[&l.personne].clone();
                p.email = "essai@exemple.fr".into();
                a.base.enregistrer_personne(p, 1).unwrap();
                a.base.regles.courriels.insert(
                    l.marque.clone(),
                    vec![Modele {
                        nom: "Premier contact".into(),
                        objet: "Pour {société}".into(),
                        corps: "Bonjour {prénom}".into(),
                    }],
                );
                a.ouvrir_piste(&l.id, w, cx);
                l.id
            })
        })
        .unwrap();
    let mails = |cx: &mut TestAppContext| {
        app.read_with(cx, |a, _| {
            a.base
                .echanges
                .values()
                .filter(|e| e.piste.as_deref() == Some(&piste) && e.courriel.is_some())
                .count()
        })
    };
    cliquer(h, "ecrire-mail", cx);
    cliquer(h, "cr-m-0", cx);
    cliquer(h, "dlg-ok", cx);
    let copie = cx
        .update(|cx| cx.read_from_clipboard())
        .and_then(|c| c.text())
        .unwrap();
    assert!(
        copie.starts_with("Bonjour ") && !copie.contains('{'),
        "{copie}"
    );
    assert_eq!(mails(cx), 0);
    cliquer(h, "cr-pas-encore", cx);
    assert_eq!(mails(cx), 0);
    cliquer(h, "dlg-ok", cx);
    cliquer(h, "cr-noter", cx);
    assert_eq!(mails(cx), 1);
    app.read_with(cx, |a, _| assert!(a.dialogue.is_none()));
}

/// Les modèles d'e-mails se règlent marque par marque, dans « Consignes et règles ».
#[gpui_kit::test]
fn les_modeles_d_e_mails_se_reglent(cx: &mut TestAppContext) {
    let (h, app) = ouvrir_sur("prospection", Some("regles"), cx);
    cliquer(h, "mm-exemples", cx);
    cliquer(h, "mm-ajouter", cx);
    cliquer(h, "mm-x-0", cx);
    cliquer(h, "rr-ok", cx);
    app.read_with(cx, |a, _| {
        let v = &a.base.regles.courriels[""];
        assert_eq!(v.len(), 1, "la case vide n'est pas gardée");
        assert_eq!(v[0].nom, "Relance");
    });
}

/// En organisation d'essai, la page de la boîte mail dit que rien n'en sort ni n'y entre.
#[gpui_kit::test]
fn la_boite_mail_est_bloquee_en_essai(cx: &mut TestAppContext) {
    let (h, _) = ouvrir_sur("prospection", Some("boite-mail"), cx);
    cx.update_window(h, |_, w, cx| {
        w.render_frame(cx);
        assert!(w.try_find("mbox-essai").is_some());
        assert!(w.try_find("mbox-connect").is_some());
    })
    .unwrap();
}

/// Une relation à reprendre : reportée depuis Ma journée, réglée sur sa page, puis un mail à une
/// personne sans piste en ouvre une, seulement quand l'envoi est noté.
#[gpui_kit::test]
fn une_relation_se_reprend(cx: &mut TestAppContext) {
    use reelin_core::relations::Ressenti;
    let (h, app) = ouvrir("journee", cx);
    let id = app.read_with(cx, |a, cx| {
        let v = a.relations(cx);
        let r = v.iter().find(|r| r.nom == "Verrerie Solane").unwrap();
        assert!(r.a_reprendre && r.contact.is_some());
        r.societe.clone()
    });
    let sur = |x: &str| -> &'static str { format!("{x}{id}").leak() };
    let relation = |cx: &mut TestAppContext| {
        app.read_with(cx, |a, _| a.base.societes[&id].relation.clone().unwrap())
    };
    cliquer(h, "j-relations", cx);
    cliquer(h, sur("rel-tard-"), cx);
    cliquer(h, sur("rel-mois-"), cx);
    assert!(relation(cx).pas_avant.is_some());
    cx.update_window(h, |_, w, cx| {
        w.render_frame(cx);
        assert!(
            w.try_find(sur("rel-tard-")).is_none(),
            "sortie de la journée"
        );
    })
    .unwrap();
    app.update(cx, |a, cx| a.ouvrir_relation(&id, cx));
    cliquer(h, "rel-prop-oui", cx);
    assert!(relation(cx).pas_avant.is_none());
    cliquer(h, "rel-r-1", cx);
    assert_eq!(relation(cx).ressenti, Some(Ressenti::Correcte));
    cliquer(h, "rel-rappel", cx);
    cliquer(h, "ra-m-5", cx);
    cliquer(h, "dlg-ok", cx);
    assert!(relation(cx).rappels.is_empty(), "il faut un titre");
    cx.simulate_input(h, "Portes ouvertes");
    cliquer(h, "dlg-ok", cx);
    assert_eq!(relation(cx).rappels[0].mois, 5);
    cliquer(h, "rel-rappel-x-0", cx);
    assert!(relation(cx).rappels.is_empty());

    let pistes = |cx: &mut TestAppContext| app.read_with(cx, |a, _| a.base.pistes.len());
    let avant = pistes(cx);
    cliquer(h, sur("rel-ecrire-"), cx);
    cliquer(h, "dlg-annuler", cx);
    assert_eq!(pistes(cx), avant, "rien n'entre sans envoi");
    app.update(cx, |a, _| {
        a.base.regles.courriels.insert(
            String::new(),
            vec![reelin_core::courriel::Modele {
                nom: "Reprise".into(),
                objet: "Des nouvelles".into(),
                corps: "Bonjour {prénom}".into(),
            }],
        );
    });
    cliquer(h, sur("rel-ecrire-"), cx);
    cliquer(h, "cr-m-0", cx);
    cliquer(h, "dlg-ok", cx);
    assert_eq!(pistes(cx), avant, "pas encore noté");
    cliquer(h, "cr-noter", cx);
    assert_eq!(pistes(cx), avant + 1);
    app.read_with(cx, |a, cx| {
        let v = a.relations(cx);
        let r = v.iter().find(|r| r.societe == id).unwrap();
        assert_eq!(r.etat, Some(reelin_core::relations::Etat::Chaud));
        assert!(!r.a_reprendre);
    });
}

/// « Racontez vos relations » : copier, coller la réponse, corriger, enregistrer, tout annuler.
#[gpui_kit::test]
fn des_relations_se_racontent(cx: &mut TestAppContext) {
    use reelin_app::app::Dialogue;
    let (h, app) = ouvrir("prospection", cx);
    cx.update(|cx| reelin_app::menu::install(cx, app.clone(), h));
    let avant = app.read_with(cx, |a, _| a.base.societes.len());
    cliquer(h, "p-relations", cx);
    cliquer(h, "rl-clients", cx);
    cliquer(h, "rl-raconter", cx);
    let poser = |texte: &'static str, reponse: bool, cx: &mut TestAppContext| {
        cx.update_window(h, |_, w, cx| {
            let champ = app.read_with(cx, |a, _| match &a.dialogue {
                Some(Dialogue::Raconter(ui)) if reponse => ui.reponse.clone(),
                Some(Dialogue::Raconter(ui)) => ui.texte.clone(),
                _ => panic!("fenêtre fermée"),
            });
            champ.update(cx, |s, cx| s.set_value(texte, w, cx));
        })
        .unwrap();
        cx.run_until_parked();
    };
    poser("Forge Exemple : top, cinq projets", false, cx);
    cliquer(h, "dlg-ok", cx);
    let copie = cx
        .update(|cx| cx.read_from_clipboard())
        .and_then(|c| c.text())
        .unwrap();
    assert!(copie.contains("Forge Exemple : top") && copie.contains("N'invente rien"));
    poser("Je n'ai pas compris", true, cx);
    cliquer(h, "dlg-ok", cx);
    poser(
        r#"{"relations":[{"societe":"Forge Exemple","type":"client","ressenti":"bonne","projets":5,"dernier":null,"connue_de":["moi"],"note":""},{"societe":"Quai Exemple","type":null}]}"#,
        true,
        cx,
    );
    cliquer(h, "dlg-ok", cx);
    let dernier = app.read_with(cx, |a, _| match &a.dialogue {
        Some(Dialogue::Raconter(ui)) => {
            assert_eq!(ui.lignes.len(), 2);
            ui.lignes[0].dernier.clone()
        }
        _ => panic!("fenêtre fermée"),
    });
    cliquer(h, "rc-r-1-2", cx);
    ecrire_dans(h, &dernier, "l'autre jour", cx);
    cliquer(h, "dlg-ok", cx);
    assert!(
        app.read_with(cx, |a, _| a.dialogue.is_some()),
        "date illisible"
    );
    ecrire_dans(h, &dernier, "2024", cx);
    cliquer(h, "dlg-ok", cx);
    app.read_with(cx, |a, cx| {
        assert!(a.dialogue.is_none());
        assert_eq!(a.base.societes.len(), avant + 2);
        let v = a.relations(cx);
        let r = v.iter().find(|r| r.nom == "Forge Exemple").unwrap();
        assert!(r.client && r.a_reprendre && r.projets == 5);
        assert!(
            v.iter()
                .any(|r| r.nom == "Quai Exemple" && r.etat.is_none())
        );
    });
    cx.simulate_keystrokes(h, &cmd("z"));
    cx.run_until_parked();
    app.read_with(cx, |a, _| {
        assert_eq!(a.base.societes.len(), avant, "tout d'un coup")
    });
}

/// Un devis ne passe pas par mégarde dans le projet d'un autre client : la liste montre ceux du
/// sien, l'autre se choisit exprès, et changer de client détache le devis (L-47).
#[gpui_kit::test]
fn un_devis_reste_chez_son_client(cx: &mut TestAppContext) {
    use reelin_core::facturation::{Quote, QuoteStatus};
    use reelin_socle::billing::{self as b, VersCleis, VersReelin};
    use reelin_socle::screens::billing::{Field, View, options};
    let (h, app) = ouvrir("dossiers", cx);
    let cleis = app.read_with(cx, |a, _| a.cleis.clone().unwrap());
    let (id, a, z) = cleis.update(cx, |x, cx| {
        let s = x.session().unwrap();
        let v: Vec<_> = b::projects(s)
            .into_iter()
            .filter(|p| p.client.is_some())
            .collect();
        let a = v[0].clone();
        let z = v.iter().find(|p| p.client != a.client).unwrap().clone();
        let q = Quote {
            id: reelin_core::facturation::doc_id(),
            number: "D-ESSAI".into(),
            status: QuoteStatus::Draft,
            client: b::party_of(s, a.client),
            project: Some(a.page.r()),
            ..b::quotes(s)[0].clone()
        };
        let id = q.id;
        b::save(s, q, "essai").unwrap();
        x.bill_go(View::Quote(id), cx);
        (id, a, z)
    });
    let etat = |cx: &mut TestAppContext| {
        session(&app, cx, |s| {
            let q = b::quote(s, id).unwrap();
            (q.client.contact.c(), q.project.c())
        })
    };
    let choisir = |f: Field, k: String, cx: &mut TestAppContext| {
        cx.update_window(h, |_, w, cx| {
            cleis.update(cx, |x, cx| x.bill_choose(f, k, w, cx))
        })
        .unwrap();
        cx.run_until_parked();
    };
    let cles = |cx: &mut TestAppContext| -> Vec<String> {
        session(&app, cx, |s| {
            options(s, Field::QuoteProject(id))
                .into_iter()
                .map(|o| o.0)
                .collect()
        })
    };
    let v = cles(cx);
    assert!(v.contains(&a.page.to_string()) && !v.contains(&z.page.to_string()));
    assert_eq!(v.last().unwrap(), "autre");

    // Exprès : rien ne bouge avant d'avoir choisi puis confirmé.
    choisir(Field::QuoteProject(id), "autre".into(), cx);
    cliquer(h, "bill-dlg-ok", cx);
    assert_eq!(etat(cx), (a.client, Some(a.page)));
    cliquer(h, format!("autre-{}", z.page).leak(), cx);
    cliquer(h, "bill-dlg-ok", cx);
    assert_eq!(etat(cx), (a.client, Some(z.page)));
    cx.update_window(h, |_, w, cx| {
        w.render_frame(cx);
        assert!(w.try_find("bq-autre-client").is_some());
    })
    .unwrap();
    // Reprendre le même client ne défait pas ce choix.
    choisir(Field::QuoteClient(id), a.client.unwrap().to_string(), cx);
    assert_eq!(etat(cx), (a.client, Some(z.page)));

    // Un autre client : une question, et le devis quitte le projet s'il change vraiment.
    choisir(Field::QuoteProject(id), a.page.to_string(), cx);
    choisir(Field::QuoteClient(id), z.client.unwrap().to_string(), cx);
    assert_eq!(etat(cx), (a.client, Some(a.page)));
    cliquer(h, "bill-dlg-cancel", cx);
    assert_eq!(etat(cx), (a.client, Some(a.page)));
    choisir(Field::QuoteClient(id), z.client.unwrap().to_string(), cx);
    cliquer(h, "bill-dlg-ok", cx);
    assert_eq!(etat(cx), (z.client, None));

    // Sans client, tous les projets se proposent, et le devis prend le client du sien.
    session_mut(&app, cx, |s| {
        let mut q = b::quote(s, id).unwrap().clone();
        q.client = Default::default();
        b::save(s, q, "essai").unwrap();
    });
    let v = cles(cx);
    assert!(v.contains(&a.page.to_string()) && v.contains(&z.page.to_string()));
    choisir(Field::QuoteProject(id), a.page.to_string(), cx);
    assert_eq!(etat(cx), (a.client, Some(a.page)));
}

/// Le client d'une facture vient de son devis ou de son projet et ne change pas dans une liste ;
/// une autre société se demande, jamais pour un avoir (L-48).
#[gpui_kit::test]
fn une_facture_garde_le_client_de_son_devis(cx: &mut TestAppContext) {
    use reelin_core::devises::RegimeTva;
    use reelin_core::facturation::{Invoice, InvoiceKind, Party, doc_id};
    use reelin_socle::billing::{self as b, VersCleis, VersReelin};
    use reelin_socle::screens::billing::{Dialog, Field, View};
    let (h, app) = ouvrir("dossiers", cx);
    let cleis = app.read_with(cx, |a, _| a.cleis.clone().unwrap());
    let poser = |i: Invoice, cx: &mut TestAppContext| {
        let id = i.id;
        cleis.update(cx, |x, cx| {
            let s = x.session().unwrap();
            b::save(s, i, "essai").unwrap();
            s.billing.ui.invoice = Some(id);
            x.bill_go(View::Invoices, cx);
        });
        cx.run_until_parked();
        id
    };
    let (devis, a, z, projet) = session(&app, cx, |s| {
        let q = b::quotes(s)
            .into_iter()
            .find(|q| q.client.contact.is_some() && !q.lines.is_empty())
            .unwrap()
            .clone();
        let a = q.client.contact.c().unwrap();
        let autres: Vec<_> = b::projects(s)
            .into_iter()
            .filter(|p| p.client.is_some_and(|c| c != a))
            .collect();
        (q, a, autres[0].client.unwrap(), autres[0].page)
    });
    let modele = Invoice {
        space: devis.space,
        quote: Some(devis.id),
        project: devis.project,
        client: devis.client.clone(),
        lines: devis.lines.clone(),
        ..Default::default()
    };
    let client = |id, cx: &mut TestAppContext| {
        session(&app, cx, |s| b::invoice(s, id).unwrap().client.contact.c())
    };
    let choisir = |id, c: cleis_core::ContactId, cx: &mut TestAppContext| {
        cx.update_window(h, |_, w, cx| {
            cleis.update(cx, |x, cx| {
                x.bill_choose(Field::InvoiceClient(id), c.to_string(), w, cx)
            })
        })
        .unwrap();
        cx.run_until_parked();
    };
    let voit = |quoi: &'static str, cx: &mut TestAppContext| {
        cx.update_window(h, |_, w, cx| {
            w.render_frame(cx);
            w.try_find(quoi).is_some()
        })
        .unwrap()
    };

    // Du devis : pas de liste, et un choix forcé ne passe pas.
    let id = poser(
        Invoice {
            id: doc_id(),
            ..modele.clone()
        },
        cx,
    );
    assert!(voit("binv-client-fixe", cx) && !voit("binv-client", cx));
    choisir(id, z, cx);
    assert_eq!(client(id, cx), Some(a));

    // Une autre société, exprès : rien avant d'avoir choisi, le devis et le projet restent.
    cliquer(h, "binv-more", cx);
    cliquer(h, "binvm-societe", cx);
    cliquer(h, "bill-dlg-ok", cx);
    assert_eq!(client(id, cx), Some(a));
    cliquer(h, format!("societe-{z}").leak(), cx);
    cliquer(h, "bill-dlg-ok", cx);
    session(&app, cx, |s| {
        let i = b::invoice(s, id).unwrap();
        assert_eq!(i.client.contact.c(), Some(z));
        assert_eq!((i.quote, i.project), (Some(devis.id), devis.project));
        assert!(s.billing.ui.dialog.is_none());
    });
    assert!(voit("binv-autre-societe", cx));

    // La TVA de la fiche a changé : elle se reprend, le bon de commande reste.
    let mut vieux: Party = devis.client.clone();
    vieux.purchase_order = "BC-7".into();
    vieux.regime = if vieux.regime == RegimeTva::France {
        RegimeTva::Hors
    } else {
        RegimeTva::France
    };
    let id = poser(
        Invoice {
            id: doc_id(),
            client: vieux,
            ..modele.clone()
        },
        cx,
    );
    cliquer(h, "binv-more", cx);
    cliquer(h, "binvm-tva", cx);
    session(&app, cx, |s| {
        let c = &b::invoice(s, id).unwrap().client;
        assert_eq!(c.regime, b::party_of(s, Some(a)).regime);
        assert_eq!(c.purchase_order, "BC-7");
    });

    // Un avoir : ni liste, ni autre société.
    let id = poser(
        Invoice {
            id: doc_id(),
            kind: InvoiceKind::Credit(id),
            ..modele.clone()
        },
        cx,
    );
    assert!(voit("binv-client-fixe", cx));
    cliquer(h, "binv-more", cx);
    assert!(voit("binvm-delete", cx) && !voit("binvm-societe", cx));
    session_mut(&app, cx, |s| {
        s.billing.ui.menu = None;
        s.billing.ui.dialog = Some(Dialog::AutreSociete(id, Some(z)));
    });
    cliquer(h, "bill-dlg-ok", cx);
    assert_eq!(client(id, cx), Some(a));
    session_mut(&app, cx, |s| s.billing.ui.dialog = None);

    // D'un projet sans devis : le client du projet. Sans devis ni projet : au choix.
    let id = poser(
        Invoice {
            id: doc_id(),
            quote: None,
            project: Some(projet.r()),
            client: session(&app, cx, |s| b::party_of(s, Some(z))),
            ..modele.clone()
        },
        cx,
    );
    assert!(voit("binv-client-fixe", cx));
    choisir(id, a, cx);
    assert_eq!(client(id, cx), Some(z));
    let id = poser(
        Invoice {
            id: doc_id(),
            quote: None,
            project: None,
            client: Default::default(),
            ..modele
        },
        cx,
    );
    assert!(voit("binv-client", cx));
    choisir(id, a, cx);
    choisir(id, z, cx);
    assert_eq!(client(id, cx), Some(z));
}

/// Un devis signé se facture par lignes, puis pour le solde ; rien ne dépasse le devis sans un
/// second clic, et un avoir ne rend jamais plus que sa facture.
#[gpui_kit::test]
fn un_devis_se_facture_par_lignes(cx: &mut TestAppContext) {
    use reelin_core::facturation::{InvoiceKind, Line, Quote, QuoteStatus, Unit, doc_id};
    use reelin_core::facturer::{self, Delai};
    use reelin_socle::billing::{self as b, VersCleis};
    use reelin_socle::screens::billing::{Dialog, Field};
    let (h, app) = ouvrir("dossiers", cx);
    let cleis = app.read_with(cx, |a, _| a.cleis.clone().unwrap());
    let ligne = |id: &str, prix: i64| Line {
        id: id.into(),
        description: id.into(),
        unit: Unit::Flat,
        qty: 1000,
        price: prix,
        vat: 2000,
        ..Default::default()
    };
    let (id, page) = cleis.update(cx, |x, _| {
        let s = x.session().unwrap();
        let modele = b::quotes(s)
            .into_iter()
            .find(|q| q.client.contact.is_some() && q.project.is_some())
            .unwrap()
            .clone();
        let q = Quote {
            id: doc_id(),
            number: "D-ESSAI".into(),
            status: QuoteStatus::Signed,
            signed: Some(1),
            deposit: 0,
            devise: String::new(),
            cours: 0,
            lines: vec![ligne("tournage", 400_000), ligne("montage", 600_000)],
            ..modele
        };
        let r = (q.id, q.project.c().unwrap());
        b::save(s, q, "essai").unwrap();
        r
    });
    let choisir = |f: Field, k: String, cx: &mut TestAppContext| {
        cx.update_window(h, |_, w, cx| {
            cleis.update(cx, |x, cx| x.bill_choose(f, k, w, cx))
        })
        .unwrap();
        cx.run_until_parked();
    };
    let ouverte = |cx: &mut TestAppContext| {
        session(&app, cx, |s| {
            b::invoice(s, s.billing.ui.invoice.unwrap())
                .unwrap()
                .clone()
        })
    };

    // Une ligne cliquée : elle est facturée en entier.
    choisir(Field::NewInvoice(page), format!("lignes:{id}"), cx);
    cliquer(h, "fac-c-tournage", cx);
    cliquer(h, "bill-dlg-ok", cx);
    let f = ouverte(cx);
    assert_eq!(
        (f.totals().excl, &f.kind),
        (400_000, &InvoiceKind::Step(40))
    );
    assert_eq!(f.lines[0].du_devis, "tournage");

    // Un délai choisi sur la facture reste à l'émission.
    choisir(Field::DelaiFacture(f.id), "45f".into(), cx);
    cliquer(h, "binv-issue", cx);
    let f = ouverte(cx);
    assert!(f.issued());
    let d = Delai {
        jours: 45,
        fin_de_mois: true,
    };
    assert_eq!(f.due, d.echeance(f.date));

    // La ligne facturée ne se reprend pas ; le solde demande le reste, une seule fois.
    choisir(Field::NewInvoice(page), format!("lignes:{id}"), cx);
    cliquer(h, "fac-c-tournage", cx);
    cliquer(h, "bill-dlg-ok", cx);
    session(&app, cx, |s| {
        assert!(matches!(s.billing.ui.dialog, Some(Dialog::ParLignes(_))))
    });
    cliquer(h, "bill-dlg-cancel", cx);
    cleis.update(cx, |x, cx| x.bill_convert(id, cx));
    cx.run_until_parked();
    let mut solde = ouverte(cx);
    assert_eq!(
        (solde.totals().excl, &solde.kind),
        (600_000, &InvoiceKind::Balance)
    );
    cleis.update(cx, |x, cx| x.bill_convert(id, cx));
    cx.run_until_parked();
    assert_eq!(ouverte(cx).id, solde.id, "plus rien à facturer");

    // Trop : annoncé, puis émis au second clic.
    solde.lines.push(ligne("trop", 50_000));
    cleis.update(cx, |x, _| {
        b::save(x.session().unwrap(), solde.clone(), "essai").unwrap()
    });
    cliquer(h, "binv-issue", cx);
    assert!(!ouverte(cx).issued());
    cliquer(h, "binv-issue", cx);
    assert!(ouverte(cx).issued());

    // Un avoir plus grand que sa facture ne s'émet pas ; juste, il rend le reste à facturer.
    cliquer(h, "binv-credit", cx);
    let mut avoir = ouverte(cx);
    let juste = avoir.lines.clone();
    avoir.lines.push(ligne("trop", -1_000));
    cleis.update(cx, |x, _| {
        b::save(x.session().unwrap(), avoir.clone(), "essai").unwrap()
    });
    cliquer(h, "binv-issue", cx);
    cliquer(h, "binv-issue", cx);
    assert!(!ouverte(cx).issued());
    avoir.lines = juste;
    cleis.update(cx, |x, _| {
        b::save(x.session().unwrap(), avoir, "essai").unwrap()
    });
    cliquer(h, "binv-issue", cx);
    assert!(ouverte(cx).issued());
    session(&app, cx, |s| {
        let q = b::quote(s, id).unwrap();
        assert_eq!(facturer::reste(q, &b::toutes_factures(s), true), 600_000);
    });
}

/// On tape le cachet d'un intermittent, le dossier porte ce qu'il coûte à l'entreprise ; qui ne
/// voit pas les coûts ne voit pas le cachet.
#[gpui_kit::test]
fn un_cachet_donne_son_cout(cx: &mut TestAppContext) {
    use reelin_core::droits::Droit;
    use reelin_core::facturation::Who;
    use reelin_socle::billing::{self as b, VersReelin};
    use reelin_socle::screens::bill_cachet;
    let (h, app) = ouvrir("dossiers", cx);
    let cleis = app.read_with(cx, |a, _| a.cleis.clone().unwrap());
    let page = session(&app, cx, |s| b::projects(s)[0].page);
    let ecrire = |k: &str, v: &'static str, cx: &mut TestAppContext| {
        let champ = session(&app, cx, |s| {
            s.billing.ui.boxes.map[&format!("dlg.ca.{k}")].input.clone()
        });
        ecrire_dans(h, &champ, v, cx);
    };
    cleis.update(cx, |x, cx| x.bill_cachet(None, Some(page), cx));
    cx.run_until_parked();
    cx.update_window(h, |_, w, cx| w.render_frame(cx)).unwrap();
    // Sans nom ni cachet, rien ne s'enregistre.
    cliquer(h, "bill-dlg-ok", cx);
    session(&app, cx, |s| assert!(s.billing.ui.dialog.is_some()));
    ecrire("nom", "Camille Exemple", cx);
    ecrire("brut", "300", cx);
    ecrire("jours", "2", cx);
    cliquer(h, "bill-dlg-ok", cx);
    let p = session(&app, cx, |s| {
        assert!(s.billing.ui.dialog.is_none());
        let v = b::purchases(s);
        v.into_iter().find(|p| p.cachet.is_some()).unwrap().clone()
    });
    assert_eq!((p.excl, p.vat, p.project), (102_000, 0, Some(page.r())));
    assert_eq!(p.supplier_name, "Camille Exemple");

    // Un coefficient réglé vaut pour les cachets suivants, pas pour celui-ci.
    cleis.update(cx, |x, _| {
        let s = x.session().unwrap();
        assert!(bill_cachet::commit_coef(s, "0", "17").is_err());
        bill_cachet::commit_coef(s, "0", "1,8").unwrap();
        assert_eq!(b::purchase(s, p.id).unwrap().excl, 102_000);
        // Le journal ne dit pas les montants.
        let t = b::journal(s, Some(page));
        let t = t.iter().find(|t| t.fiche == p.id.to_string()).unwrap();
        assert!(t.champs.iter().all(|c| c.nom != "Montant HT"));
    });

    // Sans le droit de voir les coûts : ni le cachet, ni le bouton.
    cleis.update(cx, |x, _| {
        let s = x.session().unwrap();
        s.billing.ui.droits = Some([Droit::VoirDossiers, Droit::Achats].into());
        let mut r = b::rates(s);
        r.visibility.margins = Who::Admins;
        b::write(s, r).unwrap();
        assert!(b::purchase(s, p.id).is_none());
        assert!(!bill_cachet::permis(s, page));
    });
}

/// L'export de l'ancien logiciel : contrôlé d'abord, écrit ensuite, relu sans rien réécrire ; les
/// coûts ne se montrent qu'à qui y a droit.
#[gpui_kit::test]
fn les_anciens_dossiers_se_reprennent(cx: &mut TestAppContext) {
    use reelin_core::anciens_exemple::exemple;
    use reelin_core::droits::Droit;
    use reelin_socle::anciens as an;
    use reelin_socle::screens::billing::View;
    let (h, app) = ouvrir("dossiers", cx);
    let cleis = app.read_with(cx, |a, _| a.cleis.clone().unwrap());
    let d = tempfile::tempdir().unwrap();
    let f = d.path().join("export.txt");
    let lire = |texte: String, cx: &mut TestAppContext| {
        std::fs::write(&f, texte).unwrap();
        cx.executor().allow_parking();
        cleis.update(cx, |x, cx| x.bill_anciens_lire(f.clone(), cx));
        cx.run_until_parked();
    };
    app.update(cx, |a, cx| a.voir_liste(View::Anciens, cx));
    cliquer(h, "bill-anciens", cx);

    // Une ligne abîmée : rien ne s'importe.
    lire(exemple(130) + "ligne\tcourte\n", cx);
    session(&app, cx, |s| {
        let r = s.billing.ui.anciens.reprise.as_ref().unwrap();
        assert_eq!(r.erreurs.len(), 1);
        assert!(s.billing.anciens.is_empty());
    });

    lire(exemple(130), cx);
    session(&app, cx, |s| {
        let r = s.billing.ui.anciens.reprise.as_ref().unwrap();
        assert_eq!((r.plan.nouveaux.len(), r.plan.inchanges), (130, 0));
        assert!(s.billing.anciens.is_empty(), "rien avant « Importer »");
    });
    cliquer(h, "an-ok", cx);
    session(&app, cx, |s| {
        assert_eq!(an::anciens(s).len(), 130);
        assert_eq!(s.billing.undo.last().unwrap().records.len(), 3);
    });

    // Le numéro suivant tient compte de l'historique, même pour qui ne le voit pas.
    session_mut(&app, cx, |s| {
        s.billing.ui.droits = Some(Default::default());
        assert!(an::anciens(s).is_empty());
        assert_eq!(an::plus_haut_numero(s), Some(2629));
        s.billing.ui.droits = None;
    });

    // Le même fichier, relu : rien à écrire.
    lire(exemple(130), cx);
    session(&app, cx, |s| {
        let r = s.billing.ui.anciens.reprise.as_ref().unwrap();
        assert_eq!((r.plan.inchanges, r.plan.changes.len()), (130, 0));
    });
    cliquer(h, "an-annuler", cx);

    // Un dossier s'ouvre ; sans le droit, ses achats n'y sont pas.
    cliquer(h, "an-2629", cx);
    cx.update_window(h, |_, w, cx| w.render_frame(cx)).unwrap();
    session_mut(&app, cx, |s| {
        assert_eq!(s.billing.ui.anciens.ouvert, Some(2629));
        assert!(an::voit_couts(s));
        s.billing.ui.droits = Some([Droit::VoirDossiers].into());
        assert!(!an::voit_couts(s) && an::voit(s) && !an::reprend(s));
        s.billing.ui.droits = Some([Droit::VoirDossiers, Droit::MargesAnciens].into());
        assert!(an::voit_couts(s));
        s.billing.ui.perimetre = Some(Default::default());
        assert!(an::anciens(s).is_empty(), "limité à des dossiers choisis");
        s.billing.ui.perimetre = None;
        s.billing.ui.droits = None;
    });
    // L'import s'annule d'un bloc.
    cleis.update(cx, |x, cx| assert!(x.billing_undo(false, cx)));
    session(&app, cx, |s| assert!(an::anciens(s).is_empty()));
}

/// Le Pilotage d'un exercice passé, comparé à un autre ; ses activités se rattachent au catalogue.
#[gpui_kit::test]
fn le_pilotage_montre_les_annees_passees(cx: &mut TestAppContext) {
    use reelin_app::screens::pilotage::Vue;
    use reelin_core::pilotage::Annees;
    let (h, app) = ouvrir("pilotage", cx);
    // Sans historique : l'exercice d'aujourd'hui se compare à celui d'avant.
    cliquer(h, "pl-n1", cx);
    cliquer(h, "pl-Comparer-1", cx);
    let annees = app.read_with(cx, |a, _| a.pilotage.annees);
    assert!(annees.compare.is_some() && annees.exercice.is_none());

    let (h, app) = ouvrir_sur("pilotage", Some("pilotage-activites"), cx);
    app.read_with(cx, |a, cx| {
        let s = a.session(cx).unwrap();
        assert_eq!(reelin_socle::anciens::resumes(s).len(), 400);
    });
    // Un groupe qui n'est pas au catalogue compte avec son premier dossier ; les deux premiers
    // y sont déjà, sous le même nom.
    let rattaches = |cx: &mut TestAppContext| {
        app.read_with(cx, |a, _| a.base.reglages.activites_anciennes.len())
    };
    cliquer(h, "pl-rat-2", cx);
    cliquer(h, "pl-rat-2-0", cx);
    assert!(app.read_with(cx, |a, _| a.onglet == reelin_app::app::Onglet::Pilotage));
    assert_eq!(rattaches(cx), 1);
    // Un client mène à ses anciens dossiers.
    cliquer(h, "pl-clients", cx);
    cliquer(h, "pl-groupe-0", cx);
    session(&app, cx, |s| {
        let (_, v) = s.billing.ui.anciens.choisis.as_ref().expect("un choix");
        assert!(!v.is_empty());
    });
    // Le contrôle, puis un autre exercice.
    app.update(cx, |a, _| {
        a.onglet = reelin_app::app::Onglet::Pilotage;
        a.pilotage.vue = Vue::Controle;
    });
    cliquer(h, "pl-ajustements", cx);
    assert!(app.read_with(cx, |a, _| a.base.reglages.ajustements));
    cliquer(h, "pl-exercices", cx);
    cliquer(h, "pl-Exercice-1", cx);
    let annees = app.read_with(cx, |a, _| a.pilotage.annees);
    assert_ne!(annees, Annees::default());
}
