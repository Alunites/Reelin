//! Ma journée : ce qui est à faire aujourd'hui ou en retard, rangé par sorte.

use crate::app::{FiltreJour, ReelinApp, maintenant};
use crate::kit::{self, clic};
use gpui_kit::prelude::*;
use gpui_kit::{Context, Div, SharedString, Window, div, px};
use reelin_core::money::{euros, totaux};
use reelin_core::rules::{Action, actions_du_jour, date_courte};
use reelin_socle::theme::*;
use reelin_socle::ui::{self, Tone, W_MEDIUM};

pub fn render(
    app: &mut ReelinApp,
    t: &Tokens,
    window: &mut Window,
    cx: &mut Context<ReelinApp>,
) -> Div {
    let moi = app.base.moi.clone();
    let actions = actions_du_jour(&app.base, &app.aujourdhui, Some(&moi));
    let n = |f: &dyn Fn(&Action) -> bool| actions.iter().filter(|a| f(a)).count();
    let n_pistes = n(&|a| matches!(a, Action::Piste { .. }));
    let n_devis = n(&|a| matches!(a, Action::Devis { .. }));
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
            actions.len(),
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
            "j-devis",
            FiltreJour::Devis,
            "Devis à relancer",
            n_devis,
            false,
        ),
        (
            "j-dossiers",
            FiltreJour::Dossiers,
            "Dossiers",
            n_dossiers,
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
        side = side.child(clic(item, cx, move |this, _, _| this.filtre_jour = f));
    }
    // Objectif de la semaine : pistes passées « Invitée » ou plus loin cette semaine.
    let semaine = maintenant() - 7 * 86_400_000;
    let faites = app
        .base
        .echanges
        .values()
        .filter(|e| e.auteur == moi && e.modifie >= semaine && e.texte.starts_with("Statut"))
        .count();
    let objectif = 40usize;
    side = side.child(div().flex_1()).child(
        div()
            .id("objectif")
            .tooltip(ui::tip("Objectif de la semaine : pistes avancées"))
            .p(px(10.))
            .border_t_1()
            .border_color(t.line)
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(
                div()
                    .flex()
                    .justify_between()
                    .text_size(TEXT_SM)
                    .text_color(t.text_muted)
                    .child("Objectif semaine")
                    .child(
                        div()
                            .text_color(t.text)
                            .child(format!("{faites} / {objectif}")),
                    ),
            )
            .child(
                div().h(px(4.)).rounded(px(2.)).bg(t.surface_active).child(
                    div()
                        .h(px(4.))
                        .rounded(px(2.))
                        .bg(t.success_text)
                        .w(gpui_kit::relative(
                            (faites as f32 / objectif as f32).min(1.),
                        )),
                ),
            ),
    );

    let filtre = app.filtre_jour;
    let garde = |a: &Action| match filtre {
        FiltreJour::Tout => true,
        FiltreJour::Pistes => matches!(a, Action::Piste { .. }),
        FiltreJour::Devis => matches!(a, Action::Devis { .. }),
        FiltreJour::Dossiers => matches!(a, Action::Dossier { .. }),
        FiltreJour::Retard => {
            matches!(a, Action::Piste { retard, .. } | Action::Dossier { retard, .. } if *retard > 0)
        }
    };
    let pistes: Vec<&Action> = actions
        .iter()
        .filter(|a| garde(a) && matches!(a, Action::Piste { .. }))
        .collect();
    let devis: Vec<&Action> = actions
        .iter()
        .filter(|a| garde(a) && matches!(a, Action::Devis { .. }))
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
        for a in &pistes {
            let Action::Piste { piste, retard } = a else {
                continue;
            };
            liste = liste.child(ligne_piste(app, t, piste, *retard, cx));
        }
    }
    if !devis.is_empty() {
        vide = false;
        liste = liste.child(groupe(t, "Devis à relancer", "", devis.len()));
        for a in &devis {
            let Action::Devis { devis, jours } = a else {
                continue;
            };
            let Some(d) = app.base.devis.get(devis) else {
                continue;
            };
            let dossier = app.base.dossiers.get(&d.dossier);
            let titre = dossier
                .map(|x| format!("{} · {}", x.numero, x.titre))
                .unwrap_or_default();
            let societe = dossier
                .map(|x| app.base.nom_societe(x.societe.as_deref()))
                .unwrap_or_default();
            let did = d.dossier.clone();
            let row = div()
                .id(SharedString::from(format!("jd-{devis}")))
                .child(rangee(
                    t,
                    titre,
                    societe,
                    euros(totaux(d).ht) + " HT",
                    format!("{} · envoyé il y a {jours} jours", d.numero),
                    Tone::Neutral,
                ));
            liste = liste.child(clic(row, cx, move |this, _, _| {
                this.onglet = crate::app::Onglet::Dossiers;
                this.dossier = Some(did.clone());
            }));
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
            liste = liste.child(clic(row, cx, move |this, _, _| {
                this.onglet = crate::app::Onglet::Dossiers;
                this.dossier = Some(did.clone());
            }));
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
                    format!("{} actions", actions.len()),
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
                .child(clic(
                    crate::app::bouton("j-new", t, ui::BtnKind::Primary, "Nouvelle piste"),
                    cx,
                    |this, window, cx| this.dialogue_nouvelle_piste(window, cx),
                )),
        )
        .child(
            div()
                .id("journee-scroll")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .child(liste),
        );

    let mut row = div().size_full().flex().child(side).child(center);
    if let Some(p) = app.piste.clone()
        && app.base.pistes.contains_key(&p)
    {
        row = row.child(super::fiche_piste::panel(app, t, &p, true, window, cx));
    }
    row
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
                .w(px(280.))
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
        .child(div().w(px(150.)).flex_none().child(valeur))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_color(detail_color)
                .child(detail),
        )
}

fn ligne_piste(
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
        format!(
            "{} · « {} »",
            l.action,
            l.message.chars().take(70).collect::<String>()
        )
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
