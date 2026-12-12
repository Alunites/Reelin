//! Contacts : les sociétés et leurs personnes (prospects compris, D-04).

use crate::app::ReelinApp;
use crate::kit::{self, clic};
use gpui_kit::component::input::Input;
use gpui_kit::prelude::*;
use gpui_kit::{Context, Div, SharedString, Window, div, px};
use reelin_socle::theme::*;
use reelin_socle::ui::{self, Tone, W_MEDIUM};

pub fn render(
    app: &mut ReelinApp,
    t: &Tokens,
    _window: &mut Window,
    cx: &mut Context<ReelinApp>,
) -> Div {
    let q = app.recherche.read(cx).value().to_lowercase();
    let mut societes: Vec<_> = app.base.societes.values().cloned().collect();
    societes.sort_by_key(|a| a.nom.to_lowercase());
    let side = kit::sidebar(t)
        .child(kit::side_item(
            "c-toutes",
            t,
            "Toutes les sociétés",
            Some(societes.len().to_string()),
            None,
            true,
        ))
        .child(kit::side_item(
            "c-clients",
            t,
            "Clients",
            Some(societes.iter().filter(|s| s.client).count().to_string()),
            None,
            false,
        ))
        .child(kit::side_item(
            "c-personnes",
            t,
            "Personnes",
            Some(app.base.personnes.len().to_string()),
            None,
            false,
        ));
    let mut liste = div()
        .id("contacts-liste")
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .gap(px(10.))
        .px(px(24.))
        .pb(px(24.));
    for s in societes {
        let personnes: Vec<_> = app
            .base
            .personnes
            .values()
            .filter(|p| p.societe.as_deref() == Some(s.id.as_str()))
            .filter(|p| {
                q.trim().is_empty()
                    || format!("{} {} {}", s.nom, p.nom_complet(), p.poste)
                        .to_lowercase()
                        .contains(q.trim())
            })
            .cloned()
            .collect();
        if personnes.is_empty() && !(q.trim().is_empty() || s.nom.to_lowercase().contains(q.trim()))
        {
            continue;
        }
        let mut bloc = div()
            .border_1()
            .border_color(t.line)
            .rounded(RADIUS_LG)
            .overflow_hidden()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .px(px(14.))
                    .h(px(40.))
                    .bg(t.surface_active)
                    .child(div().font_weight(W_MEDIUM).child(s.nom.clone()))
                    .child(kit::faint(
                        t,
                        [s.ville.as_str(), s.secteur.as_str()]
                            .into_iter()
                            .filter(|x| !x.is_empty())
                            .collect::<Vec<_>>()
                            .join(" · "),
                    ))
                    .child(div().flex_1())
                    .when(s.client, |d| {
                        d.child(ui::chip(t, Tone::Ok, "Client", false))
                    }),
            );
        for p in personnes {
            let piste = app
                .base
                .pistes
                .values()
                .filter(|l| l.personne == p.id)
                .max_by_key(|l| l.modifie)
                .cloned();
            let pid = piste.as_ref().map(|l| l.id.clone());
            let row = div()
                .id(SharedString::from(format!("cp-{}", p.id)))
                .flex()
                .items_center()
                .gap(px(12.))
                .h(px(36.))
                .px(px(14.))
                .border_t_1()
                .border_color(t.line)
                .hover(|d| d.bg(t.surface_hover))
                .child(div().w(px(220.)).truncate().child(p.nom_complet()))
                .child(
                    div()
                        .w(px(220.))
                        .truncate()
                        .text_color(t.text_muted)
                        .child(p.poste.clone()),
                )
                .child(
                    div()
                        .flex_1()
                        .truncate()
                        .text_color(t.text_muted)
                        .child(p.email.clone()),
                )
                .when_some(piste.clone(), |d, l| {
                    let m = app.base.marques.get(&l.marque).cloned().unwrap_or_default();
                    d.child(kit::brand_chip(t, &m.nom, &m.couleur))
                        .child(ui::chip(t, Tone::Neutral, l.statut.libelle(), false))
                })
                .when(p.opposee.is_some(), |d| {
                    d.child(ui::chip(t, Tone::Danger, "Ne plus contacter", false))
                });
            bloc = bloc.child(clic(row, cx, move |this, window, cx| {
                if let Some(id) = &pid {
                    this.onglet = crate::app::Onglet::Prospection;
                    this.filtre_pistes = crate::app::FiltrePistes::Toutes;
                    this.ouvrir_piste(id, window, cx);
                }
            }));
        }
        liste = liste.child(bloc);
    }
    div().size_full().flex().child(side).child(
        div()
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
                    .child(kit::heading(t, "Contacts"))
                    .child(div().w(px(240.)).child(Input::new(&app.recherche))),
            )
            .child(liste),
    )
}
