//! Ma journée : ce qui est à faire aujourd'hui ou en retard, rangé par sorte.

use crate::app::{FiltreJour, ReelinApp};
use crate::facturation::{Attente, attentes};
use crate::kit::{self, clic};
use gpui_kit::prelude::*;
use gpui_kit::{Context, Div, SharedString, Window, div, px};
use reelin_core::relations::du_jour;
use reelin_core::rules::{Action, actions_du_jour, date_courte};
use reelin_socle::theme::*;
use reelin_socle::ui::{self, Tone, W_MEDIUM};

/// Pistes montrées d'un coup : une journée en contient rarement plus, un gros import si.
pub const PISTES: usize = 50;

pub fn render(
    app: &mut ReelinApp,
    t: &Tokens,
    window: &mut Window,
    cx: &mut Context<ReelinApp>,
) -> Div {
    let actions = actions_du_jour(&app.base, &app.aujourdhui, Some(app.base.qui()));
    let attentes = match app.cleis.as_ref().map(|c| &c.read(cx).phase) {
        Some(reelin_socle::app::Phase::Main(s)) => attentes(s),
        _ => vec![],
    };
    // La prospection a son verrou : fermée, ses relations ne se montrent pas ici.
    let relations = if app.ouvert(crate::app::Onglet::Prospection, cx) {
        app.relations(cx)
    } else {
        vec![]
    };
    let relations = du_jour(&relations, app.base.qui());
    let n = |f: &dyn Fn(&Action) -> bool| actions.iter().filter(|a| f(a)).count();
    let n_pistes = n(&|a| matches!(a, Action::Piste { .. }));
    let n_dossiers = n(&|a| matches!(a, Action::Dossier { .. }));
    let n_retard = n(
        &|a| matches!(a, Action::Piste { retard, .. } | Action::Dossier { retard, .. } if *retard > 0),
    );

    let mut side = kit::sidebar(t);
    for (id, f, label, count, warn) in [
        (
            "j-tout",
            FiltreJour::Tout,
            "Tout aujourd'hui",
            actions.len() + attentes.len() + relations.len(),
            false,
        ),
        (
            "j-pistes",
            FiltreJour::Pistes,
            "Prospection",
            n_pistes,
            false,
        ),
        (
            "j-dossiers",
            FiltreJour::Dossiers,
            "Dossiers",
            n_dossiers + attentes.len(),
            false,
        ),
        (
            "j-relations",
            FiltreJour::Relations,
            "Relations",
            relations.len(),
            false,
        ),
        ("j-retard", FiltreJour::Retard, "En retard", n_retard, true),
    ] {
        let item = kit::side_item(
            id,
            t,
            label,
            Some(count.to_string()),
            (warn && count > 0).then_some(t.warning_text),
            app.filtre_jour == f,
        );
        side = side.child(clic(item, cx, move |this, _, _| {
            this.filtre_jour = f;
            this.jour_pistes = PISTES;
        }));
    }
    side = side
        .child(div().flex_1())
        .children(super::objectifs::rappel(app, t, cx));

    let filtre = app.filtre_jour;
    let garde = |a: &Action| match filtre {
        FiltreJour::Tout => true,
        FiltreJour::Pistes => matches!(a, Action::Piste { .. }),
        FiltreJour::Dossiers => matches!(a, Action::Dossier { .. }),
        FiltreJour::Relations => false,
        FiltreJour::Retard => {
            matches!(a, Action::Piste { retard, .. } | Action::Dossier { retard, .. } if *retard > 0)
        }
    };
    let pistes: Vec<&Action> = actions
        .iter()
        .filter(|a| garde(a) && matches!(a, Action::Piste { .. }))
        .collect();
    let dossiers: Vec<&Action> = actions
        .iter()
        .filter(|a| garde(a) && matches!(a, Action::Dossier { .. }))
        .collect();

    let mut liste = div()
        .m(px(24.))
        .mt_0()
        .border_1()
        .border_color(t.line)
        .rounded(RADIUS_LG)
        .overflow_hidden()
        .flex()
        .flex_col();
    let mut vide = true;
    if !pistes.is_empty() {
        vide = false;
        liste = liste.child(groupe(
            t,
            "Prospection",
            "message prêt à relire",
            pistes.len(),
        ));
        for a in pistes.iter().take(app.jour_pistes) {
            let Action::Piste { piste, retard } = a else {
                continue;
            };
            liste = liste.child(ligne_piste(app, t, piste, *retard, cx));
        }
        let reste = pistes.len().saturating_sub(app.jour_pistes);
        if reste > 0 {
            let suite = div()
                .id("j-suite")
                .px(px(16.))
                .py(px(10.))
                .border_t_1()
                .border_color(t.line)
                .text_color(t.text_muted)
                .hover(|d| d.bg(t.surface_hover))
                .child(format!("Montrer la suite ({reste})"));
            liste = liste.child(clic(suite, cx, |this, _, _| this.jour_pistes += PISTES));
        }
    }
    if !dossiers.is_empty() {
        vide = false;
        liste = liste.child(groupe(t, "Dossiers", "", dossiers.len()));
        for a in &dossiers {
            let Action::Dossier { dossier, retard } = a else {
                continue;
            };
            let Some(d) = app.base.dossiers.get(dossier) else {
                continue;
            };
            let did = d.id.clone();
            let quand = if *retard > 0 {
                format!("{} · en retard de {retard} j", d.action)
            } else {
                format!("{} · aujourd'hui", d.action)
            };
            let row = div()
                .id(SharedString::from(format!("jo-{dossier}")))
                .child(rangee(
                    t,
                    format!("{} · {}", d.numero, d.titre),
                    app.base.nom_societe(d.societe.as_deref()),
                    format!("{} %", d.probabilite),
                    quand,
                    if *retard > 0 {
                        Tone::Warn
                    } else {
                        Tone::Neutral
                    },
                ));
            liste = liste.child(clic(row, cx, move |this, _, cx| {
                this.onglet = crate::app::Onglet::Dossiers;
                if let (Some(c), Ok(page)) = (this.cleis.clone(), did.parse::<uuid::Uuid>()) {
                    crate::facturation::aller(
                        &c,
                        reelin_socle::screens::billing::View::Project(cleis_core::PageId(page)),
                        cx,
                    );
                }
            }));
        }
    }
    if matches!(filtre, FiltreJour::Tout | FiltreJour::Dossiers) {
        for titre in ["À valider", "Factures à relancer", "Factures à payer"] {
            let v: Vec<_> = attentes
                .iter()
                .filter(|a| titre_attente(a) == titre)
                .collect();
            if v.is_empty() {
                continue;
            }
            vide = false;
            liste = liste.child(groupe(t, titre, "", v.len()));
            for a in v {
                liste = liste.child(ligne_attente(t, a, cx));
            }
        }
    }
    if !relations.is_empty() && matches!(filtre, FiltreJour::Tout | FiltreJour::Relations) {
        vide = false;
        liste = liste.child(groupe(
            t,
            "Relations à reprendre",
            "les plus utiles d'abord",
            relations.len(),
        ));
        for v in &relations {
            liste = liste.child(super::relations::ligne_journee(app, v, t, cx));
        }
    }
    if vide {
        liste = liste.child(
            div()
                .p(px(32.))
                .flex()
                .justify_center()
                .text_color(t.text_muted)
                .child("Rien à faire pour l'instant."),
        );
    }

    // O3 : ce qui est lancé sans prochaine action, une ligne et pas une alarme.
    let (p, d) = reelin_core::rules::sans_suite(&app.base, Some(app.base.qui()));
    let oubli = p.len() + d.len();
    let sans_suite = (oubli > 0 && filtre == FiltreJour::Tout).then(|| {
        let texte = if oubli > 1 {
            format!("{oubli} affaires en cours sans suite prévue")
        } else {
            "1 affaire en cours sans suite prévue".to_owned()
        };
        div().flex().px(px(24.)).pb(px(24.)).child(clic(
            crate::app::bouton("j-sans-suite", t, ui::BtnKind::Ghost, &texte),
            cx,
            |this, _, cx| {
                this.montrer(crate::app::FiltrePistes::SansSuite, cx);
                this.onglet = crate::app::Onglet::Prospection;
            },
        ))
    });

    let semaine = (filtre == FiltreJour::Tout)
        .then(|| super::semaine::frise(app, t, cx))
        .flatten();
    let jour = date_courte(&app.aujourdhui, app.annee);
    let center = div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(12.))
                .px(px(24.))
                .pt(px(20.))
                .pb(px(16.))
                .child(kit::heading(t, format!("Aujourd'hui, {jour}")))
                .child(ui::chip(
                    t,
                    Tone::Neutral,
                    format!(
                        "{} actions",
                        actions.len() + attentes.len() + relations.len()
                    ),
                    false,
                ))
                .when(n_retard > 0, |d| {
                    d.child(ui::chip(
                        t,
                        Tone::Warn,
                        format!("{n_retard} en retard"),
                        false,
                    ))
                })
                .child(div().flex_1())
                .child(super::prospection::bouton_ajouter("j-new", t, cx)),
        )
        .child(
            div()
                .id("journee-scroll")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .children(semaine)
                .child(liste)
                .children(sans_suite),
        );

    let row = div().size_full().flex().child(side);
    match app
        .piste
        .clone()
        .filter(|p| app.base.pistes.contains_key(p))
    {
        Some(p) if app.fiche.is_some() => {
            row.child(super::fiche_piste::centre(app, t, &p, window, cx))
        }
        _ => row.child(center),
    }
}

fn titre_attente(a: &Attente) -> &'static str {
    match a {
        Attente::Accord { .. } | Attente::Temps { .. } => "À valider",
        Attente::Relance { .. } => "Factures à relancer",
        Attente::APayer { .. } => "Factures à payer",
    }
}

/// Ce qui attend la personne : le clic l'ouvre là où cela se règle.
fn ligne_attente(t: &Tokens, a: &Attente, cx: &mut Context<ReelinApp>) -> impl IntoElement + use<> {
    use reelin_socle::screens::billing::View;
    match a {
        Attente::Accord {
            devis,
            titre,
            client,
            raison,
        } => {
            let id = *devis;
            let row = div()
                .id(SharedString::from(format!("ja-{id}")))
                .child(rangee(
                    t,
                    titre.clone(),
                    client.clone(),
                    "Accord demandé".into(),
                    raison.clone(),
                    Tone::Warn,
                ));
            clic(row, cx, move |this, _, cx| {
                this.voir_liste(View::Quote(id), cx)
            })
            .into_any_element()
        }
        Attente::Temps {
            dossier,
            titre,
            client,
            personnes,
        } => {
            let page = *dossier;
            let row = div()
                .id(SharedString::from(format!("jt-{page}")))
                .child(rangee(
                    t,
                    titre.clone(),
                    client.clone(),
                    "Temps à valider".into(),
                    format!(
                        "Dossier terminé · {personnes} personne{}",
                        if *personnes > 1 { "s" } else { "" }
                    ),
                    Tone::Neutral,
                ));
            clic(row, cx, move |this, _, cx| {
                this.onglet = crate::app::Onglet::Dossiers;
                if let Some(c) = this.cleis.clone() {
                    crate::facturation::aller_au_temps(&c, page, cx);
                }
            })
            .into_any_element()
        }
        Attente::Relance {
            facture,
            numero,
            client,
            reste,
            retard,
            niveau,
        } => {
            let id = *facture;
            let row = div()
                .id(SharedString::from(format!("jr-{id}")))
                .child(rangee(
                    t,
                    client.clone(),
                    numero.clone(),
                    reste.clone(),
                    format!("{} · {retard} j de retard", niveau.nom()),
                    Tone::Warn,
                ));
            clic(row, cx, move |this, _, cx| {
                this.voir_liste(View::Invoices, cx);
                if let Some(c) = this.cleis.clone() {
                    c.update(cx, |a, cx| {
                        if let Some(s) = a.session() {
                            s.billing.ui.invoice = Some(id);
                        }
                        a.bill_ouvrir_relance(id, cx);
                    });
                }
            })
            .into_any_element()
        }
        Attente::APayer {
            achat,
            fournisseur,
            numero,
            montant,
            dans,
        } => {
            let id = *achat;
            let (detail, ton) = match dans {
                0 => ("À payer aujourd'hui".to_owned(), Tone::Warn),
                d if *d < 0 => (format!("Échue depuis {} j", -d), Tone::Warn),
                d => (format!("À payer dans {d} j"), Tone::Neutral),
            };
            let row = div()
                .id(SharedString::from(format!("jy-{id}")))
                .child(rangee(
                    t,
                    fournisseur.clone(),
                    numero.clone(),
                    montant.clone(),
                    detail,
                    ton,
                ));
            clic(row, cx, move |this, _, cx| this.voir_achat(id, cx)).into_any_element()
        }
    }
}

fn groupe(t: &Tokens, titre: &str, sous: &str, n: usize) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(6.))
        .h(px(34.))
        .px(px(14.))
        .bg(t.surface_active)
        .font_weight(W_MEDIUM)
        .child(titre.to_owned())
        .child(
            div()
                .text_size(TEXT_XS)
                .text_color(t.text_muted)
                .child(sous.to_owned()),
        )
        .child(div().flex_1())
        .child(
            div()
                .text_size(TEXT_XS)
                .text_color(t.text_muted)
                .child(n.to_string()),
        )
}

/// Une rangée : titre et sous-titre, valeur, détail.
fn rangee(
    t: &Tokens,
    titre: String,
    sous: String,
    valeur: String,
    detail: String,
    ton: Tone,
) -> Div {
    let detail_color = match ton {
        Tone::Warn => t.warning_text,
        Tone::Danger => t.danger_text,
        _ => t.text_muted,
    };
    div()
        .flex()
        .items_center()
        .gap(px(12.))
        .h(px(48.))
        .px(px(14.))
        .border_b_1()
        .border_color(t.line)
        .hover(|d| d.bg(t.surface_hover))
        .child(
            div()
                .w(px(220.))
                .flex_none()
                .min_w_0()
                .flex()
                .flex_col()
                .child(div().font_weight(W_MEDIUM).truncate().child(titre))
                .child(
                    div()
                        .text_size(TEXT_SM)
                        .text_color(t.text_muted)
                        .truncate()
                        .child(sous),
                ),
        )
        .child(div().w(px(200.)).flex_none().truncate().child(valeur))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_color(detail_color)
                .child(detail),
        )
}

pub fn ligne_piste(
    app: &ReelinApp,
    t: &Tokens,
    piste: &str,
    retard: i64,
    cx: &mut Context<ReelinApp>,
) -> impl IntoElement {
    let l = &app.base.pistes[piste];
    let p = app.base.personnes.get(&l.personne);
    let m = app.base.marques.get(&l.marque);
    let societe = p.and_then(|p| p.societe.as_deref());
    let selected = app.piste.as_deref() == Some(piste);
    let quand = if retard > 0 {
        format!("prévue il y a {retard} j")
    } else {
        "aujourd'hui".into()
    };
    let detail = if l.message.trim().is_empty() {
        format!("{} · {quand}", l.action)
    } else {
        format!("{} · « {} »", l.action, extrait(&l.message, 70))
    };
    let id = piste.to_owned();
    let row = div()
        .id(SharedString::from(format!("jp-{piste}")))
        .flex()
        .items_center()
        .gap(px(12.))
        .h(px(48.))
        .px(px(14.))
        .border_b_1()
        .border_color(t.line)
        .when(selected, |d| d.bg(t.selection))
        .when(!selected, |d| d.hover(|s| s.bg(t.surface_hover)))
        .child(
            div()
                .w(px(220.))
                .flex_none()
                .flex()
                .flex_col()
                .child(
                    div()
                        .font_weight(W_MEDIUM)
                        .truncate()
                        .child(p.map(|p| p.nom_complet()).unwrap_or_default()),
                )
                .child(
                    div()
                        .text_size(TEXT_SM)
                        .text_color(if retard > 0 {
                            t.warning_text
                        } else {
                            t.text_muted
                        })
                        .truncate()
                        .child(if retard > 0 {
                            quand.clone()
                        } else {
                            p.map(|p| p.poste.clone()).unwrap_or_default()
                        }),
                ),
        )
        .child(
            div()
                .w(px(200.))
                .flex_none()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(div().truncate().child(app.base.nom_societe(societe)))
                .when_some(m, |d, m| {
                    d.child(div().flex().child(kit::brand_chip(t, &m.nom, &m.couleur)))
                }),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_color(t.text_muted)
                .child(detail),
        );
    clic(row, cx, move |this, window, cx| {
        this.garder_message(cx);
        this.ouvrir_piste(&id, window, cx);
    })
}

/// Le début d'un texte, coupé entre deux mots.
fn extrait(texte: &str, max: usize) -> String {
    let texte = texte.split_whitespace().collect::<Vec<_>>().join(" ");
    let Some((fin, _)) = texte.char_indices().nth(max) else {
        return texte;
    };
    let debut = &texte[..fin];
    let debut = debut.rsplit_once(' ').map_or(debut, |(d, _)| d);
    format!("{}…", debut.trim_end_matches([',', ';', ':', ' ']))
}
