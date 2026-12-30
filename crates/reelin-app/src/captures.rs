//! `--menu` : ouvre l'app directement sur un écran, pour le regarder ou le capturer. Rien ici ne
//! change les données.

use crate::app::{FiltrePistes, Onglet, ReelinApp};
use crate::screens::ajouter::Moyen;
use crate::screens::connexions::Service;
use crate::screens::pilotage::Vue;
use crate::screens::reglages;
use gpui_kit::{Context, Window};
use reelin_socle::app::Session;
use reelin_socle::screens::billing::{Dialog, ProjTab, View};

/// Change la session de la facturation ouverte.
fn session(app: &ReelinApp, cx: &mut Context<ReelinApp>, f: impl FnOnce(&mut Session)) {
    if let Some(c) = &app.cleis {
        c.update(cx, |a, _| {
            if let Some(s) = a.session() {
                f(s);
            }
        });
    }
}

/// Le devis le plus long, le plus parlant à regarder.
fn devis(app: &mut ReelinApp, cx: &mut Context<ReelinApp>, f: impl FnOnce(&mut Session)) {
    let mut id = None;
    session(app, cx, |s| {
        id = reelin_socle::billing::quotes(s)
            .into_iter()
            .max_by_key(|q| q.lines.len())
            .map(|q| q.id);
        f(s);
    });
    if let Some(id) = id {
        app.voir_liste(View::Quote(id), cx);
    }
}

/// Le dossier où l'agenda compte le plus de temps, sur un de ses onglets.
fn dossier(app: &mut ReelinApp, onglet: ProjTab, cx: &mut Context<ReelinApp>) {
    let mut page = None;
    session(app, cx, |s| {
        use reelin_socle::billing as b;
        page = b::projects(s)
            .into_iter()
            .map(|p| p.page)
            .max_by_key(|p| b::work_of(s, *p).iter().map(|w| w.minutes).sum::<i64>());
        s.billing.ui.proj_tab = onglet;
    });
    if let Some(p) = page {
        app.voir_liste(View::Project(p), cx);
    }
}

/// Un dialogue sur le dossier de `dossier`.
fn dialogue(
    app: &mut ReelinApp,
    quoi: fn(cleis_core::PageId) -> Dialog,
    cx: &mut Context<ReelinApp>,
) {
    dossier(app, ProjTab::Overview, cx);
    session(app, cx, |s| {
        if let View::Project(p) = s.billing.ui.view {
            s.billing.ui.dialog = Some(quoi(p));
        }
    });
}

pub fn ouvrir(
    app: &mut ReelinApp,
    menu: Option<&str>,
    piste: Option<String>,
    window: &mut Window,
    cx: &mut Context<ReelinApp>,
) {
    if matches!(app.onglet, Onglet::Prospection | Onglet::Journee) {
        let premiere = || {
            app.base
                .pistes
                .values()
                .filter(|l| l.statut == reelin_core::Statut::Connectee)
                .min_by_key(|l| l.cree)
                .map(|l| l.id.clone())
        };
        let piste = piste.or_else(|| {
            matches!(menu, Some("fiche" | "courriel"))
                .then(premiere)
                .flatten()
        });
        if let Some(p) = piste {
            app.ouvrir_piste(&p, window, cx);
        }
    }
    let Some(menu) = menu else { return };
    match menu {
        "trouver" => app.filtre_pistes = FiltrePistes::Trouver,
        "equipe" => app.filtre_pistes = FiltrePistes::Equipe,
        "relations" => app.filtre_pistes = FiltrePistes::Relations,
        "relation" => {
            if let Some(v) = app.relations(cx).first() {
                app.filtre_pistes = FiltrePistes::Relation(v.societe.clone());
            }
        }
        "raconter" => app.dialogue_raconter(window, cx),
        "recits" => {
            app.dialogue_raconter(window, cx);
            app.relire_recits(
                r#"{"relations":[
                {"societe":"Verrerie Solane","type":"client","ressenti":"bonne","projets":4,"dernier":"2026-10","connue_de":["moi"],"note":"Fidèle"},
                {"societe":"Papeterie Ormes","type":"client","projets":2,"connue_de":["Nora","moi"]},
                {"societe":"Forge Exemple","ressenti":"difficile","dernier":"2024","note":"Paie en retard"}]}"#,
                window,
                cx,
            );
        }
        "pistes" => app.filtre_pistes = FiltrePistes::Toutes,
        "ajouter-ia" => app.ajouter_prospects(Moyen::Ia, window, cx),
        "ajouter-main" => app.ajouter_prospects(Moyen::Main, window, cx),
        "ajouter-contacts" => app.ajouter_prospects(Moyen::Contacts, window, cx),
        "ajouter-linkedin" => app.ajouter_prospects(Moyen::LinkedIn, window, cx),
        "ajouter-tableau" => app.ajouter_prospects(Moyen::Tableau, window, cx),
        "objectif" => app.dialogue_objectif(window, cx),
        "palette" => app.ouvrir_palette(window, cx),
        "exports" => app.exports.ouvert = true,
        "tresorerie" => app.pilotage.vue = Vue::Tresorerie,
        "par-marque" => app.pilotage.vue = Vue::Marques,
        "par-client" => app.pilotage.vue = Vue::Clients,
        "reglages" => app.dialogue_reglages(window, cx),
        "courriel" => {
            if let Some(p) = app.piste.clone() {
                app.dialogue_courriel(&p, window, cx);
            }
        }
        "regles" => app.ouvrir_page_reglages(reglages::REGLES, window, cx),
        "connexions" => app.ouvrir_page_reglages(reglages::CONNEXIONS, window, cx),
        "mes-connexions" => app.ouvrir_page_reglages(reglages::MES_CONNEXIONS, window, cx),
        "ia" => app.ouvrir_connexion(Service::Ia, window, cx),
        "plateforme" => app.ouvrir_connexion(Service::Factures, window, cx),
        "compta" => app.ouvrir_connexion(Service::Compta, window, cx),
        "entreprises" => app.ouvrir_page_reglages(reglages::ORGANISATIONS, window, cx),
        "habillage" => app.ouvrir_page_reglages(reglages::HABILLAGE, window, cx),
        "droits" => app.ouvrir_page_reglages(reglages::DROITS, window, cx),
        "sauvegarde" => app.ouvrir_page_reglages(reglages::SAUVEGARDE, window, cx),
        "mon-profil" => app.ouvrir_page_reglages(reglages::PROFIL, window, cx),
        "journal" => app.ouvrir_page_reglages(reglages::JOURNAL, window, cx),
        "exercice" => app.ouvrir_page_reglages(reglages::EXERCICE, window, cx),
        "boite-mail" => app.ouvrir_connexion(Service::Boite, window, cx),
        "reglages-facturation" => app.ouvrir_page_reglages("Billing", window, cx),
        "ajouter-organisation" => app.ajouter_organisation(window, cx),
        "menu-entreprise" => app.menu_entreprise = true,
        "nouveau-dossier" => app.dialogue_nouveau_dossier(None, window, cx),
        "liste-devis" => app.voir_liste(View::Quotes, cx),
        "liste-achats" => app.voir_liste(View::Purchases, cx),
        "liste-commandes" => app.voir_liste(View::Orders, cx),
        "modeles" => app.voir_liste(View::Modeles, cx),
        "factures-recues" => app.voir_liste(View::Recues, cx),
        "couts" => app.voir_liste(View::Costs, cx),
        "catalogue" => app.voir_liste(View::Rates, cx),
        "catalogue-fiche" => {
            app.voir_liste(View::Rates, cx);
            session(app, cx, |s| {
                s.billing.ui.cat_choix = Some("trn".into());
                s.billing.ui.cat_fiche = Some("edit".into());
            });
        }
        "catalogue-echange" => app.voir_liste(View::CatEchange, cx),
        "devis" => devis(app, cx, |_| {}),
        "devis-cote" => devis(app, cx, |s| s.billing.ui.cote_a_cote = true),
        "devis-apercu" => devis(app, cx, |s| s.billing.ui.preview = true),
        "dossier" => dossier(app, ProjTab::Overview, cx),
        "dossier-fusion" => {
            app.voir_liste(
                View::Projects(reelin_socle::screens::billing::Pick::All),
                cx,
            );
            session(app, cx, |s| {
                use reelin_socle::screens::bill_fusion::empechement;
                let libre = reelin_socle::billing::projects(s)
                    .into_iter()
                    .find(|p| empechement(s, p.page).is_none());
                s.billing.ui.dialog = libre.map(|p| Dialog::Fusion(p.page, None));
            });
        }
        "dossier-journal" => dialogue(app, Dialog::Journal, cx),
        "dossier-suite" => {
            dossier(app, ProjTab::Overview, cx);
            let mut page = None;
            session(app, cx, |s| {
                if let View::Project(p) = s.billing.ui.view {
                    page = Some(p.to_string());
                }
            });
            if let Some(p) = page {
                app.dialogue_suite(&p, window, cx);
            }
        }
        "devis-entete" => {
            devis(app, cx, |_| ());
            session(app, cx, |s| {
                if let View::Quote(id) = s.billing.ui.view {
                    s.billing.ui.dialog = Some(Dialog::Entete(id));
                }
            });
        }
        "facture-societe" => {
            app.voir_liste(View::Invoices, cx);
            session(app, cx, |s| {
                use reelin_socle::billing as b;
                // Le bac à sable n'a que des factures émises : un acompte neuf, en brouillon.
                let q = b::quotes(s)
                    .iter()
                    .find(|q| q.project.is_some())
                    .map(|q| q.id);
                let f = q
                    .and_then(|q| reelin_socle::screens::bill_facturer::acompte(s, q).ok())
                    .and(s.billing.ui.invoice);
                s.billing.ui.dialog = f.map(|id| Dialog::AutreSociete(id, None));
            });
        }
        "facturer-lignes" => {
            app.voir_liste(View::Invoices, cx);
            session(app, cx, |s| {
                use reelin_core::facturation::QuoteStatus::Signed;
                let q = reelin_socle::billing::quotes(s)
                    .into_iter()
                    .filter(|q| q.status == Signed)
                    .max_by_key(|q| q.lines.len())
                    .map(|q| q.id);
                s.billing.ui.dialog = q.map(Dialog::ParLignes);
            });
        }
        "relancer" => {
            app.voir_liste(View::Invoices, cx);
            session(app, cx, |s| {
                let f = reelin_socle::screens::bill_relance::a_relancer(s)
                    .first()
                    .map(|x| (x.facture.id, x.niveau));
                s.billing.ui.dialog = f.map(|(id, n)| Dialog::Relance(id, n));
            });
        }
        "dossier-temps" => dossier(app, ProjTab::Time, cx),
        "dossier-achats" => dossier(app, ProjTab::Purchases, cx),
        "anciens" | "anciens-import" | "pilotage-passe" | "pilotage-activites"
        | "pilotage-controle" => {
            if let Some(vue) = match menu {
                "pilotage-passe" => Some(Vue::Ensemble),
                "pilotage-activites" => Some(Vue::Activites),
                "pilotage-controle" => Some(Vue::Controle),
                _ => None,
            } {
                app.pilotage.vue = vue;
                app.pilotage.annees = crate::pilotage::Annees {
                    exercice: Some(2023),
                    compare: Some(2021),
                };
            } else {
                app.voir_liste(View::Anciens, cx);
            }
            let f = std::env::temp_dir().join("anciens-exemple.txt");
            let ecrit = std::fs::write(&f, reelin_core::anciens_exemple::exemple(400));
            if let (Ok(()), Some(c)) = (ecrit, app.cleis.clone()) {
                c.update(cx, |a, cx| {
                    let r = (a.session())
                        .and_then(|s| reelin_socle::anciens::demander(s))
                        .and_then(|d| reelin_socle::anciens::preparer(d, &f).ok());
                    let Some(r) = r else { return };
                    if menu != "anciens-import" {
                        if let Some(s) = a.session() {
                            let _ = reelin_socle::anciens::ecrire(s, r);
                        }
                    } else {
                        a.bill_anciens_maj(cx, |u| u.reprise = Some(r));
                    }
                });
            }
        }
        "cachet" => {
            dossier(app, ProjTab::Purchases, cx);
            if let Some(c) = app.cleis.clone() {
                c.update(cx, |a, cx| {
                    let page = a.session().and_then(|s| match s.billing.ui.view {
                        View::Project(p) => Some(p),
                        _ => None,
                    });
                    a.bill_cachet(None, page, cx)
                });
            }
        }
        "note-frais" => {
            dossier(app, ProjTab::Purchases, cx);
            if let Some(c) = app.cleis.clone() {
                c.update(cx, |a, cx| {
                    let id = a.session().and_then(|s| {
                        reelin_socle::billing::purchases(s)
                            .into_iter()
                            .filter(|p| p.frais.is_some())
                            .max_by_key(|p| p.excl)
                            .map(|p| p.id)
                    });
                    a.bill_frais(id, None, cx)
                });
            }
        }
        _ => {}
    }
}
