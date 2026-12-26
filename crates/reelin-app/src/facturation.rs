//! La facturation de Cleis (lot 70, D-245), reprise telle quelle : ses écrans, ses données et ses
//! règles tournent dans Reelin (D-32). Dossiers, devis, factures, avoirs, Factur-X, achats,
//! catalogue, taux, coûts, marges et relances viennent du socle de Reelin (`crates/reelin-socle`), repris de Cleis et maintenu ici.
//!
//! L'ouverture de l'entreprise (bac à sable ou serveur) est dans `connexion`.

use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Entity, Window, div};
use reelin_socle::app::{SocleApp, Tab};
use reelin_socle::screens::billing::View;

/// Ce que la fenêtre de Cleis fait autour de ses écrans et que Reelin, qui dessine sa propre
/// fenêtre, refait autour de chaque écran du socle : le bord d'un panneau lâché garde sa
/// largeur, celui d'une colonne aussi (lâché n'importe où), et le défilement au clic du milieu
/// suit la souris, s'arrête au premier clic et se relâche avec le bouton.
fn cadre(
    app: &mut SocleApp,
    page: AnyElement,
    cx: &mut gpui_kit::Context<SocleApp>,
) -> gpui_kit::Div {
    if !cx.has_active_drag()
        && matches!(&app.phase, reelin_socle::app::Phase::Main(s) if s.panel_drag.is_some())
    {
        app.end_panel_resize(cx);
    }
    let t = app.tokens(cx).clone();
    let ancre = app
        .autoscroll
        .as_ref()
        .map(|a| reelin_socle::scroll::anchor(a, &t).into_any_element());
    div()
        .size_full()
        .relative()
        .flex()
        .on_mouse_move(
            cx.listener(|this, e: &gpui_kit::MouseMoveEvent, _, _| {
                this.autoscroll_move(e.position)
            }),
        )
        .capture_any_mouse_down(cx.listener(|this, _, _, cx| {
            if this.stop_autoscroll(cx) {
                cx.stop_propagation();
            }
        }))
        .on_mouse_up(
            gpui_kit::MouseButton::Middle,
            cx.listener(|this, _, _, cx| this.autoscroll_release(cx)),
        )
        .on_drop(
            cx.listener(|this, _: &reelin_socle::screens::dnd::ColResize, _, cx| {
                this.end_resize(cx)
            }),
        )
        // La page garde la largeur du cadre : un contenu large ne la pousse pas hors de la fenêtre.
        .child(
            div()
                .flex_1()
                .min_w_0()
                .h_full()
                .flex()
                .flex_col()
                .child(page),
        )
        .children(ancre)
}

/// Une vue de la facturation de Cleis, dessinée dans la scène de Reelin.
pub fn vue(cleis: &Entity<SocleApp>, window: &mut Window, cx: &mut gpui_kit::App) -> AnyElement {
    cleis.update(cx, |app, cx| {
        if let Some(s) = app.session() {
            s.tab = Tab::Billing;
        }
        app.ensure_billing(window, cx);
        let t = app.tokens(cx).clone();
        let Some(s) = app.session() else {
            return div().into_any_element();
        };
        let page = reelin_socle::screens::billing::page(s, &t, cx).into_any_element();
        let dialog = reelin_socle::screens::billing::dialog(s, &t, cx);
        if !s.billing.ui.boxes.want.borrow().is_empty() {
            cx.notify();
        }
        // Les menus du clic droit de Cleis (lignes de la facturation, dossiers du catalogue).
        let dehors = reelin_socle::screens::ctx::outside(s, cx);
        let menu = reelin_socle::screens::ctx::render(s, &t, window, cx);
        cadre(app, page, cx)
            .children(dialog)
            .children(dehors)
            .children(menu)
            .into_any_element()
    })
}

/// L'écran Contacts de Cleis dans Reelin (D-38) : dossiers de contacts (Prospection compris),
/// étiquettes, types, colonnes, import, doublons.
pub fn contacts(
    cleis: &Entity<SocleApp>,
    suivi: reelin_socle::reelin::SuiviContact,
    window: &mut Window,
    cx: &mut gpui_kit::App,
) -> AnyElement {
    cleis.update(cx, |app, cx| {
        if let Some(s) = app.session() {
            s.tab = Tab::Contacts;
            s.contacts_ui.suivi = suivi;
        }
        app.ensure_contact_editor(window, cx);
        app.ensure_org_inputs(window, cx);
        app.ensure_addresses(cx);
        // Fusionner et corriger : les domaines des adresses e-mail vérifiés une fois.
        app.ensure_mail_check(cx);
        // « Mes contacts » verrouillés : les cases de la carte qui les rouvre.
        app.ensure_part_unlock(window, cx);
        let t = app.tokens(cx).clone();
        let Some(s) = app.session() else {
            return div().into_any_element();
        };
        let page = reelin_socle::screens::contacts::page(s, &t, window, cx).into_any_element();
        let dehors = reelin_socle::screens::ctx::outside(s, cx);
        let menu = reelin_socle::screens::ctx::render(s, &t, window, cx);
        cadre(app, page, cx)
            .children(dehors)
            .children(menu)
            .into_any_element()
    })
}

/// Les Réglages de Cleis dans Reelin (D-38) : sa navigation et ses pages, sans ce qui ne sert
/// pas à Reelin, avec la page de Reelin (`corps`), le panneau d'une
/// connexion et la carte des versions de Reelin.
pub fn reglages(
    cleis: &Entity<SocleApp>,
    corps: Option<AnyElement>,
    panneau: Option<AnyElement>,
    versions: gpui_kit::Div,
    admin: bool,
    window: &mut Window,
    cx: &mut gpui_kit::App,
) -> AnyElement {
    cleis.update(cx, |app, cx| {
        if let Some(s) = app.session() {
            s.tab = Tab::Settings;
        }
        // Les cases que les pages des Réglages demandent, faites comme dans la fenêtre de Cleis :
        // facturation, organisation (membres, règles), adresses du serveur, envoi, roue des
        // couleurs de l'apparence.
        app.ensure_billing(window, cx);
        app.ensure_org_inputs(window, cx);
        app.ensure_addresses(cx);
        app.ensure_sending(window, cx);
        app.ensure_wheel_input(window, cx);
        // Mon compte verrouillé avec « Mes contacts » : les cases de la carte qui le rouvre.
        app.ensure_part_unlock(window, cx);
        let t = app.tokens(cx).clone();
        let reelin_socle::app::Phase::Main(s) = &app.phase else {
            return div().into_any_element();
        };
        let mut pages = vec![
            ("target", crate::screens::reglages::PAGE),
            ("book", crate::screens::reglages::REGLES),
        ];
        if admin {
            pages.push(("link", crate::screens::reglages::CONNEXIONS));
        }
        if reelin_socle::billing::peut(s, reelin_core::droits::Droit::Marques) {
            pages.extend([
                ("palette", crate::screens::reglages::MARQUES),
                ("image", crate::screens::reglages::HABILLAGE),
                ("calendar", crate::screens::reglages::EXERCICE),
            ]);
        }
        if admin {
            pages.push(("shield", crate::screens::reglages::DROITS));
            pages.push(("clock", crate::screens::reglages::JOURNAL));
            pages.push(("download", crate::screens::reglages::SAUVEGARDE));
        }
        let extra = reelin_socle::screens::settings::ReelinExtra {
            // Maquette « Réglages » du 22/12.
            account: vec![
                ("user", crate::screens::reglages::PROFIL),
                ("link", crate::screens::reglages::MES_CONNEXIONS),
            ],
            group: "Reelin".into(),
            pages,
            bottom: vec![
                ("building", crate::screens::reglages::ORGANISATIONS),
                ("plus", crate::screens::reglages::AJOUTER),
            ],
            body: corps,
        };
        let page = reelin_socle::screens::settings::reelin_page(
            extra,
            s,
            &app.path,
            Some(versions),
            &t,
            window,
            cx,
        );
        let dialog = reelin_socle::screens::billing::dialog(s, &t, cx);
        // Réglages › Serveur : la mise à jour du serveur de l'organisation, en panneau.
        let mise_a_jour = reelin_socle::screens::sending::update_panel(s, &t, cx);
        cadre(app, page.into_any_element(), cx)
            .children(panneau)
            .children(dialog)
            .children(mise_a_jour)
            .into_any_element()
    })
}

/// Change de vue de la facturation (onglet de Reelin choisi).
pub fn aller(cleis: &Entity<SocleApp>, view: View, cx: &mut gpui_kit::App) {
    cleis.update(cx, |app, cx| {
        if app.bill_vue_fermee(view, cx) {
            return;
        }
        if let Some(s) = app.session() {
            s.tab = Tab::Billing;
            s.billing.ui.view = view;
        }
        cx.notify();
    });
}

/// Ce que la facturation attend de la personne connectée, montré dans Ma journée.
pub enum Attente {
    /// Un devis dont l'accord est demandé à un responsable (L-05, L-07).
    Accord {
        devis: reelin_core::facturation::DocId,
        titre: String,
        client: String,
        raison: String,
    },
    /// Le temps d'un dossier terminé, à valider (L-13).
    Temps {
        dossier: cleis_core::PageId,
        titre: String,
        client: String,
        personnes: usize,
    },
    /// Une facture impayée à relancer (F8).
    Relance {
        facture: reelin_core::facturation::DocId,
        numero: String,
        client: String,
        reste: String,
        retard: i64,
        niveau: reelin_core::relance::Niveau,
    },
    /// Une facture fournisseur dont l'échéance approche.
    APayer {
        achat: reelin_core::facturation::DocId,
        fournisseur: String,
        numero: String,
        montant: String,
        /// Jours avant l'échéance (négatif : passée).
        dans: i64,
    },
}

/// Une facture fournisseur est rappelée cette semaine-là.
const RAPPEL_ACHAT: i64 = 7;

/// Les devis à accorder (administrateurs), les factures à relancer et à payer (selon les droits),
/// puis le temps à valider des dossiers terminés : le sien, ou celui de l'équipe pour qui en est
/// responsable.
pub fn attentes(s: &reelin_socle::app::Session) -> Vec<Attente> {
    use reelin_core::{droits::Droit, marges};
    use reelin_socle::billing::{self as b, VersCleis};
    let mut v = vec![];
    if b::is_admin(s) {
        let (c, r) = (reelin_socle::catalogue::catalogue(s), b::rates(s));
        for q in b::quotes(s) {
            if !marges::en_attente(q, &c, &r) {
                continue;
            }
            v.push(Attente::Accord {
                devis: q.id,
                titre: format!("{} · {}", q.number, q.title),
                client: q.client.shown_name().to_owned(),
                raison: marges::a_accorder(q, &c, &r)
                    .into_iter()
                    .map(|e| e.texte)
                    .collect::<Vec<_>>()
                    .join(" ; "),
            });
        }
    }
    if b::peut(s, Droit::Facturer) {
        for x in reelin_socle::screens::bill_relance::a_relancer(s) {
            v.push(Attente::Relance {
                facture: x.facture.id,
                numero: x.facture.number.clone(),
                client: x.facture.client.shown_name().to_owned(),
                reste: b::whole(x.facture.eur(x.reste), "EUR"),
                retard: x.retard,
                niveau: x.niveau,
            });
        }
    }
    if b::peut(s, Droit::Achats) {
        let jour = reelin_socle::screens::commun::today();
        let mut a: Vec<_> = b::purchases(s)
            .into_iter()
            .filter(|p| p.due())
            .filter_map(|p| Some((p.echeance? - jour, p)))
            .filter(|(dans, _)| *dans <= RAPPEL_ACHAT)
            .collect();
        a.sort_by_key(|(dans, _)| *dans);
        v.extend(a.into_iter().map(|(dans, p)| Attente::APayer {
            achat: p.id,
            fournisseur: p.supplier_name.clone(),
            numero: p.number.clone(),
            montant: b::whole(p.excl + p.vat, "EUR"),
            dans,
        }));
    }
    let moi = b::me(s);
    if moi.is_none() {
        return v;
    }
    for p in b::projects(s).into_iter().filter(|p| p.done) {
        let responsable = b::lead_of(s, &p) == moi;
        let personnes = reelin_socle::couts::lignes(s, p.page)
            .iter()
            .filter(|l| l.a_valider() && (responsable || Some(l.membre.c()) == moi))
            .count();
        if personnes > 0 {
            v.push(Attente::Temps {
                dossier: p.page,
                client: b::contact_name(s, p.client),
                titre: if p.no.is_empty() {
                    p.name
                } else {
                    format!("{} · {}", p.no, p.name)
                },
                personnes,
            });
        }
    }
    v
}

/// Ouvre le dossier sur son temps.
pub fn aller_au_temps(
    cleis: &Entity<SocleApp>,
    dossier: cleis_core::PageId,
    cx: &mut gpui_kit::App,
) {
    aller(cleis, View::Project(dossier), cx);
    cleis.update(cx, |app, _| {
        if let Some(s) = app.session() {
            s.billing.ui.proj_tab = reelin_socle::screens::billing::ProjTab::Time;
        }
    });
}
