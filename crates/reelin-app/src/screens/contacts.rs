//! Contacts : les sociétés et leurs personnes (prospects compris), filtrées et triées ; une
//! société se modifie d'un clic sur son nom, une personne ouvre sa fiche de piste.

use crate::app::{FiltreContacts, ReelinApp, TriContacts};
use crate::kit::{self, clic};
use gpui_kit::component::input::Input;
use gpui_kit::prelude::*;
use gpui_kit::{Context, Div, SharedString, Window, div, px};
use reelin_socle::theme::*;
use reelin_socle::ui::{self, BtnKind, Tone, W_MEDIUM};

pub fn render(
    app: &mut ReelinApp,
    t: &Tokens,
    _window: &mut Window,
    cx: &mut Context<ReelinApp>,
) -> Div {
    let fold = cleis_core::text::fold;
    let q = fold(app.recherche.read(cx).value().trim());
    let tous: Vec<reelin_core::Societe> = app.base.societes.values().cloned().collect();
    let n_clients = tous.iter().filter(|s| s.client).count();
    let mut side = kit::sidebar(t);
    for (id, f, lib, n) in [
        (
            "c-toutes",
            FiltreContacts::Toutes,
            "Toutes les sociétés",
            tous.len(),
        ),
        ("c-clients", FiltreContacts::Clients, "Clients", n_clients),
        (
            "c-prospects",
            FiltreContacts::Prospects,
            "Prospects",
            tous.len() - n_clients,
        ),
    ] {
        let item = kit::side_item(
            id,
            t,
            lib,
            Some(n.to_string()),
            None,
            app.filtre_contacts == f,
        );
        side = side.child(clic(item, cx, move |this, _, _| this.filtre_contacts = f));
    }
    side = side.child(kit::side_title(t, "Trier par"));
    for (id, tri, lib) in [
        ("t-nom", TriContacts::Nom, "Nom"),
        ("t-ville", TriContacts::Ville, "Ville"),
        ("t-secteur", TriContacts::Secteur, "Secteur"),
        ("t-recents", TriContacts::Recents, "Modifiées récemment"),
    ] {
        let item = kit::side_item(id, t, lib, None, None, app.tri_contacts == tri);
        side = side.child(clic(item, cx, move |this, _, _| this.tri_contacts = tri));
    }

    let mut societes: Vec<reelin_core::Societe> = tous
        .into_iter()
        .filter(|s| match app.filtre_contacts {
            FiltreContacts::Toutes => true,
            FiltreContacts::Clients => s.client,
            FiltreContacts::Prospects => !s.client,
        })
        .collect();
    match app.tri_contacts {
        TriContacts::Nom => societes.sort_by_key(|s| fold(&s.nom)),
        TriContacts::Ville => societes.sort_by_key(|s| (fold(&s.ville), fold(&s.nom))),
        TriContacts::Secteur => societes.sort_by_key(|s| (fold(&s.secteur), fold(&s.nom))),
        TriContacts::Recents => societes.sort_by_key(|s| std::cmp::Reverse(s.modifie)),
    }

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
    let mut n_montrees = 0;
    for s in societes {
        let texte_s = fold(&format!("{} {} {}", s.nom, s.ville, s.secteur));
        let personnes: Vec<reelin_core::Personne> = app
            .base
            .personnes
            .values()
            .filter(|p| p.societe.as_deref() == Some(s.id.as_str()))
            .filter(|p| {
                q.is_empty()
                    || texte_s.contains(&q)
                    || fold(&format!("{} {} {}", p.nom_complet(), p.poste, p.email)).contains(&q)
            })
            .cloned()
            .collect();
        if !q.is_empty() && personnes.is_empty() && !texte_s.contains(&q) {
            continue;
        }
        n_montrees += 1;
        let sid = s.id.clone();
        let entete = div()
            .id(SharedString::from(format!("cs-{}", s.id)))
            .flex()
            .items_center()
            .gap(px(8.))
            .px(px(14.))
            .h(px(40.))
            .bg(t.surface_active)
            .hover(|d| d.bg(t.surface_hover))
            .tooltip(ui::tip("Modifier la société"))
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
            .when(!s.siren.is_empty(), |d| {
                d.child(kit::faint(t, format!("SIREN {}", s.siren)))
            })
            .child(ui::chip(
                t,
                if s.client { Tone::Ok } else { Tone::Neutral },
                if s.client { "Client" } else { "Prospect" },
                false,
            ));
        let mut bloc = div()
            .flex_shrink_0()
            .border_1()
            .border_color(t.line)
            .rounded(RADIUS_LG)
            .overflow_hidden()
            .child(clic(entete, cx, move |this, window, cx| {
                this.dialogue_societe(&sid, window, cx)
            }));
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
    if n_montrees == 0 {
        liste = liste.child(kit::faint(t, "Aucune société ne correspond."));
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
                    .child(ui::chip(
                        t,
                        Tone::Neutral,
                        format!("{n_montrees} sociétés"),
                        false,
                    ))
                    .child(div().w(px(240.)).child(Input::new(&app.recherche)))
                    .child(div().flex_1())
                    .child(
                        clic(
                            crate::app::bouton("c-import", t, BtnKind::Default, "Importer"),
                            cx,
                            |this, window, cx| {
                                this.dialogue_coller(window, cx);
                                crate::screens::dialogues::choisir_fichier(cx);
                            },
                        )
                        .tooltip(ui::tip(
                            "Fichier Excel ou CSV : chaque personne est relue avant d'entrer",
                        )),
                    )
                    .child(
                        clic(
                            crate::app::bouton("c-export", t, BtnKind::Default, "Exporter"),
                            cx,
                            |_, _, cx| crate::export::choisir_et_exporter(cx),
                        )
                        .tooltip(ui::tip("Les pistes et leurs personnes, en Excel ou en CSV")),
                    )
                    .child(clic(
                        crate::app::bouton("c-new", t, BtnKind::Primary, "Nouvelle piste"),
                        cx,
                        |this, window, cx| this.dialogue_nouvelle_piste(window, cx),
                    )),
            )
            .child(liste),
    )
}
