//! Prospection : les pistes en colonnes par étape, ou en liste ; la fiche s'ouvre à droite.

use crate::app::{FiltrePistes, ReelinApp};
use crate::kit::{self, clic};
use gpui_kit::component::input::Input;
use gpui_kit::prelude::*;
use gpui_kit::{Context, Div, SharedString, Window, div, px};
use reelin_core::rules::{clients_dormants, date_courte};
use reelin_core::{Piste, Statut};
use reelin_socle::theme::*;
use reelin_socle::ui::{self, BtnKind, Tone, W_MEDIUM};

pub fn render(
    app: &mut ReelinApp,
    t: &Tokens,
    window: &mut Window,
    cx: &mut Context<ReelinApp>,
) -> Div {
    let ouvertes = app
        .base
        .pistes
        .values()
        .filter(|l| l.statut.ouverte())
        .count();
    let miennes = app
        .base
        .pistes
        .values()
        .filter(|l| {
            l.statut.ouverte()
                && app
                    .base
                    .qui()
                    .est(&l.responsable, l.responsable_id.as_deref())
        })
        .count();
    let dormants = clients_dormants(&app.base, &app.aujourdhui);
    let opposees = app
        .base
        .personnes
        .values()
        .filter(|p| p.opposee.is_some())
        .count();

    let mut side = kit::sidebar(t);
    let items: Vec<(String, FiltrePistes, String, usize)> = vec![
        (
            "p-toutes".into(),
            FiltrePistes::Toutes,
            "Toutes les pistes".into(),
            ouvertes,
        ),
        (
            "p-miennes".into(),
            FiltrePistes::Miennes,
            "Mes pistes".into(),
            miennes,
        ),
        (
            "p-dormants".into(),
            FiltrePistes::Dormants,
            "Clients dormants".into(),
            dormants.len(),
        ),
        (
            "p-opposees".into(),
            FiltrePistes::Opposees,
            "Ne plus contacter".into(),
            opposees,
        ),
    ];
    for (id, f, label, n) in items {
        let active = app.filtre_pistes == f;
        let item = kit::side_item(id, t, label, Some(n.to_string()), None, active);
        side = side.child(clic(item, cx, move |this, _, _| {
            this.filtre_pistes = f.clone()
        }));
    }
    side = side.child(kit::side_title(t, "Marques"));
    let marques: Vec<_> = app.base.marques.values().cloned().collect();
    for m in &marques {
        let n = app
            .base
            .pistes
            .values()
            .filter(|l| l.statut.ouverte() && l.marque == m.id)
            .count();
        let f = FiltrePistes::Marque(m.id.clone());
        let active = app.filtre_pistes == f;
        let item = kit::side_item(
            format!("p-m-{}", m.id),
            t,
            m.nom.clone(),
            Some(n.to_string()),
            None,
            active,
        );
        side = side.child(clic(item, cx, move |this, _, _| {
            this.filtre_pistes = f.clone()
        }));
    }

    let titre = match &app.filtre_pistes {
        FiltrePistes::Toutes => "Toutes les pistes".to_owned(),
        FiltrePistes::Miennes => "Mes pistes".to_owned(),
        FiltrePistes::Marque(m) => app.base.nom_marque(m),
        FiltrePistes::Dormants => "Clients dormants".to_owned(),
        FiltrePistes::Opposees => "Ne plus contacter".to_owned(),
    };
    let pistes: Vec<Piste> = app
        .base
        .pistes
        .values()
        .filter(|l| app.piste_visible(l, cx))
        .cloned()
        .collect();
    let visibles = pistes.iter().filter(|l| l.statut.ouverte()).count();

    let vue = div()
        .flex()
        .gap(px(2.))
        .p(px(2.))
        .rounded(RADIUS_MD)
        .bg(t.surface_active)
        .child(clic(
            toggle("v-col", t, "Colonnes", app.colonnes),
            cx,
            |this, _, _| this.colonnes = true,
        ))
        .child(clic(
            toggle("v-list", t, "Liste", !app.colonnes),
            cx,
            |this, _, _| this.colonnes = false,
        ));
    let header = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(8.))
        .px(px(20.))
        .pt(px(16.))
        .pb(px(12.))
        .child(kit::heading(t, titre))
        .child(ui::chip(
            t,
            Tone::Neutral,
            format!("{visibles} pistes"),
            false,
        ))
        .child(vue)
        .child(div().w(px(170.)).child(Input::new(&app.recherche)))
        .child(div().flex_1())
        .child(
            clic(
                ui::icon_button("p-export", t, "download", false),
                cx,
                |_, _, cx| crate::export::choisir_et_exporter(cx),
            )
            .tooltip(ui::tip("Exporter les pistes en Excel ou en CSV")),
        )
        .child(
            clic(
                crate::app::bouton("coller", t, BtnKind::Default, "Propositions"),
                cx,
                |this, window, cx| this.dialogue_coller(window, cx),
            )
            .tooltip(ui::tip(
                "Bloc préparé par un LLM : chaque proposition est relue avant d'entrer",
            )),
        )
        .child(clic(
            crate::app::bouton("p-new", t, BtnKind::Primary, "Nouvelle piste"),
            cx,
            |this, window, cx| this.dialogue_nouvelle_piste(window, cx),
        ));

    let corps: gpui_kit::AnyElement = match app.filtre_pistes {
        FiltrePistes::Dormants => liste_societes(app, t, &dormants).into_any_element(),
        FiltrePistes::Opposees => liste_opposees(app, t).into_any_element(),
        _ if app.colonnes => colonnes(app, t, &pistes, cx).into_any_element(),
        _ => liste(app, t, &pistes, cx).into_any_element(),
    };
    let center = div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .child(header)
        .child(div().flex_1().min_h_0().flex().flex_col().child(corps));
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

fn toggle(id: &'static str, t: &Tokens, label: &str, on: bool) -> gpui_kit::Stateful<Div> {
    div()
        .id(id)
        .h(px(24.))
        .px(px(10.))
        .flex()
        .items_center()
        .rounded(RADIUS_SM)
        .text_size(TEXT_SM)
        .font_weight(W_MEDIUM)
        .text_color(if on { t.text } else { t.text_muted })
        .when(on, |d| d.bg(t.surface_raised))
        .child(label.to_owned())
}

fn carte(app: &ReelinApp, t: &Tokens, l: &Piste, cx: &mut Context<ReelinApp>) -> impl IntoElement {
    let p = app.base.personnes.get(&l.personne);
    let societe = p.and_then(|p| p.societe.as_deref());
    let selected = app.piste.as_deref() == Some(l.id.as_str());
    let retard = l
        .echeance
        .as_ref()
        .filter(|e| e.as_str() <= app.aujourdhui.as_str())
        .is_some();
    let id = l.id.clone();
    let el = div()
        .id(SharedString::from(format!("c-{}", l.id)))
        .p(px(10.))
        .flex()
        .flex_col()
        .gap(px(6.))
        .rounded(RADIUS_LG)
        .border_1()
        .border_color(if selected { t.focus } else { t.line })
        .bg(if selected {
            t.surface_raised
        } else {
            t.surface
        })
        .hover(|d| d.border_color(t.line_strong))
        .child(
            div()
                .font_weight(W_MEDIUM)
                .truncate()
                .child(p.map(|p| p.nom_complet()).unwrap_or_default()),
        )
        .child(
            div()
                .text_size(TEXT_SM)
                .text_color(t.text_muted)
                .truncate()
                .child(format!(
                    "{} · {}",
                    p.map(|p| p.poste.clone()).unwrap_or_default(),
                    app.base.nom_societe(societe)
                )),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .child(ui::chip(t, Tone::Neutral, l.responsable.clone(), false))
                .when(!l.message.trim().is_empty(), |d| {
                    d.child(ui::chip(t, Tone::Auto, "message prêt", false))
                })
                .child(div().flex_1())
                .when_some(l.echeance.clone(), |d, e| {
                    d.child(
                        div()
                            .text_size(TEXT_XS)
                            .text_color(if retard { t.warning_text } else { t.text_muted })
                            .child(date_courte(&e, app.annee)),
                    )
                }),
        );
    clic(el, cx, move |this, window, cx| {
        this.garder_message(cx);
        this.ouvrir_piste(&id, window, cx);
    })
}

fn colonnes(
    app: &ReelinApp,
    t: &Tokens,
    pistes: &[Piste],
    cx: &mut Context<ReelinApp>,
) -> impl IntoElement {
    let mut row = div()
        .id("colonnes")
        .flex_1()
        .min_h_0()
        .flex()
        .gap(px(12.))
        .px(px(20.))
        .pb(px(20.))
        .overflow_x_scroll();
    for s in Statut::COLONNES {
        let mut cartes: Vec<&Piste> = pistes.iter().filter(|l| l.statut == s).collect();
        cartes.sort_by(|a, b| a.echeance.cmp(&b.echeance).then(b.modifie.cmp(&a.modifie)));
        let n = cartes.len();
        let mut col = div()
            .id(SharedString::from(format!("col-{s:?}")))
            .flex_none()
            .w(px(232.))
            .h_full()
            .flex()
            .flex_col()
            .gap(px(6.))
            .overflow_y_scroll()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .h(px(28.))
                    .px(px(4.))
                    .text_size(TEXT_SM)
                    .font_weight(W_MEDIUM)
                    .text_color(t.text_muted)
                    .child(s.libelle())
                    .child(div().flex_1())
                    .child(
                        div()
                            .text_size(TEXT_XS)
                            .text_color(t.text_faint)
                            .child(n.to_string()),
                    ),
            );
        for l in cartes.into_iter().take(60) {
            col = col.child(carte(app, t, l, cx));
        }
        row = row.child(col);
    }
    row
}

fn liste(
    app: &ReelinApp,
    t: &Tokens,
    pistes: &[Piste],
    cx: &mut Context<ReelinApp>,
) -> impl IntoElement {
    let mut v: Vec<&Piste> = pistes.iter().collect();
    v.sort_by(|a, b| a.statut.cmp(&b.statut).then(a.echeance.cmp(&b.echeance)));
    let entete = div()
        .flex()
        .items_center()
        .gap(px(12.))
        .h(px(32.))
        .px(px(14.))
        .bg(t.surface_active)
        .text_size(TEXT_XS)
        .font_weight(W_MEDIUM)
        .text_color(t.text_muted)
        .child(div().w(px(200.)).child("Personne"))
        .child(div().w(px(180.)).child("Société"))
        .child(div().w(px(120.)).child("Marque"))
        .child(div().w(px(110.)).child("Étape"))
        .child(div().w(px(100.)).child("Responsable"))
        .child(div().flex_1().child("Prochaine action"));
    let mut corps = div()
        .id("liste-pistes")
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .flex()
        .flex_col();
    for l in v {
        let p = app.base.personnes.get(&l.personne);
        let m = app.base.marques.get(&l.marque);
        let selected = app.piste.as_deref() == Some(l.id.as_str());
        let id = l.id.clone();
        let el =
            div()
                .id(SharedString::from(format!("l-{}", l.id)))
                .flex()
                .items_center()
                .gap(px(12.))
                .h(px(36.))
                .px(px(14.))
                .border_b_1()
                .border_color(t.line)
                .when(selected, |d| d.bg(t.selection))
                .when(!selected, |d| d.hover(|s| s.bg(t.surface_hover)))
                .child(
                    div()
                        .w(px(200.))
                        .truncate()
                        .child(p.map(|p| p.nom_complet()).unwrap_or_default()),
                )
                .child(
                    div()
                        .w(px(180.))
                        .truncate()
                        .text_color(t.text_muted)
                        .child(app.base.nom_societe(p.and_then(|p| p.societe.as_deref()))),
                )
                .child(
                    div()
                        .w(px(120.))
                        .when_some(m, |d, m| d.child(kit::brand_chip(t, &m.nom, &m.couleur))),
                )
                .child(div().w(px(110.)).child(l.statut.libelle()))
                .child(
                    div()
                        .w(px(100.))
                        .text_color(t.text_muted)
                        .child(l.responsable.clone()),
                )
                .child(div().flex_1().truncate().text_color(t.text_muted).child(
                    match &l.echeance {
                        Some(e) => format!("{}, {}", l.action, date_courte(e, app.annee)),
                        None => l.action.clone(),
                    },
                ));
        corps = corps.child(clic(el, cx, move |this, window, cx| {
            this.garder_message(cx);
            this.ouvrir_piste(&id, window, cx);
        }));
    }
    div()
        .flex_1()
        .min_h_0()
        .mx(px(20.))
        .mb(px(20.))
        .border_1()
        .border_color(t.line)
        .rounded(RADIUS_LG)
        .overflow_hidden()
        .flex()
        .flex_col()
        .child(entete)
        .child(corps)
}

fn liste_societes(app: &ReelinApp, t: &Tokens, ids: &[String]) -> impl IntoElement {
    let mut col = div().px(px(20.)).flex().flex_col().gap(px(6.));
    if ids.is_empty() {
        col = col.child(kit::faint(
            t,
            format!(
                "Aucun client sans affaire depuis {} jours.",
                app.base.reglages.dormant_jours
            ),
        ));
    }
    for id in ids {
        if let Some(s) = app.base.societes.get(id) {
            col = col.child(
                div()
                    .p(px(10.))
                    .rounded(RADIUS_LG)
                    .border_1()
                    .border_color(t.line)
                    .child(div().font_weight(W_MEDIUM).child(s.nom.clone()))
                    .child(kit::faint(t, format!("{} · {}", s.ville, s.secteur))),
            );
        }
    }
    col
}

fn liste_opposees(app: &ReelinApp, t: &Tokens) -> impl IntoElement {
    let mut col = div().px(px(20.)).flex().flex_col().gap(px(6.));
    for p in app.base.personnes.values().filter(|p| p.opposee.is_some()) {
        col = col.child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .p(px(10.))
                .rounded(RADIUS_LG)
                .border_1()
                .border_color(t.line)
                .child(div().font_weight(W_MEDIUM).child(p.nom_complet()))
                .child(kit::faint(t, app.base.nom_societe(p.societe.as_deref())))
                .child(div().flex_1())
                .child(ui::chip(t, Tone::Danger, "Définitif", false)),
        );
    }
    col
}
