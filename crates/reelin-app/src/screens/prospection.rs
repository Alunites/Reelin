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

    let reserve = app.base.pistes.values().filter(|l| l.en_reserve()).count();
    let a_verifier = app.base.pistes.values().filter(|l| l.a_verifier).count();

    let mut side = kit::sidebar(t);
    for (id, f, nom) in [
        ("p-tableau", FiltrePistes::MonTableau, "Mon tableau"),
        ("p-trouver", FiltrePistes::Trouver, "Trouver"),
        ("p-equipe", FiltrePistes::Equipe, "Équipe"),
    ] {
        let attend = (f == FiltrePistes::Trouver && app.ia.occupee()).then(|| "…".to_owned());
        let item = kit::side_item(id, t, nom, attend, None, app.filtre_pistes == f);
        side = side.child(clic(item, cx, move |this, _, cx| {
            this.montrer(f.clone(), cx)
        }));
    }
    side = side.child(kit::side_title(t, "Pistes"));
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
            "p-reserve".into(),
            FiltrePistes::Reserve,
            "En réserve".into(),
            reserve,
        ),
        (
            "p-verifier".into(),
            FiltrePistes::AVerifier,
            "À vérifier".into(),
            a_verifier,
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
        // Ces deux-là ne se montrent que s'il y a de quoi faire.
        if n == 0 && !active && matches!(f, FiltrePistes::Reserve | FiltrePistes::AVerifier) {
            continue;
        }
        let item = kit::side_item(id, t, label, Some(n.to_string()), None, active);
        side = side.child(clic(item, cx, move |this, _, cx| {
            this.montrer(f.clone(), cx)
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
        side = side.child(clic(item, cx, move |this, _, cx| {
            this.montrer(f.clone(), cx)
        }));
    }

    let ouverte = app
        .piste
        .clone()
        .filter(|p| app.fiche.is_some() && app.base.pistes.contains_key(p));
    let centre = match (ouverte, &app.filtre_pistes) {
        (Some(p), _) => super::fiche_piste::centre(app, t, &p, window, cx).into_any_element(),
        (_, FiltrePistes::MonTableau) => super::objectifs::tableau(app, t, cx).into_any_element(),
        (_, FiltrePistes::Equipe) => super::objectifs::equipe(app, t, cx).into_any_element(),
        (_, FiltrePistes::Trouver) => super::trouver::render(app, t, window, cx).into_any_element(),
        _ => pistes(app, t, &dormants, cx).into_any_element(),
    };
    div().size_full().flex().child(side).child(
        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .children(super::trouver::ajouts(app, t, cx))
            .children(super::trouver::secours(app, t, cx))
            .child(div().flex_1().min_h_0().flex().child(centre)),
    )
}

/// Les pistes du filtre choisi, en colonnes ou en liste.
fn pistes(app: &ReelinApp, t: &Tokens, dormants: &[String], cx: &mut Context<ReelinApp>) -> Div {
    let titre = match &app.filtre_pistes {
        FiltrePistes::Ajouts(_) => "Ajouts de l'IA".to_owned(),
        FiltrePistes::MonTableau
        | FiltrePistes::Trouver
        | FiltrePistes::Equipe
        | FiltrePistes::Toutes => "Toutes les pistes".to_owned(),
        FiltrePistes::Miennes => "Mes pistes".to_owned(),
        FiltrePistes::Marque(m) => app.base.nom_marque(m),
        FiltrePistes::Reserve => "En réserve".to_owned(),
        FiltrePistes::AVerifier => "À vérifier".to_owned(),
        FiltrePistes::Dormants => "Clients dormants".to_owned(),
        FiltrePistes::Opposees => "Ne plus contacter".to_owned(),
    };
    let pistes: Vec<&Piste> = app
        .base
        .pistes
        .values()
        .filter(|l| app.piste_visible(l, cx))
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
                |app, _, cx| crate::export::choisir_et_exporter(app, cx),
            )
            .tooltip(ui::tip("Exporter les pistes en Excel ou en CSV")),
        )
        .child(
            clic(
                crate::app::bouton("coller", t, BtnKind::Default, "Importer"),
                cx,
                |this, window, cx| this.dialogue_import(window, cx),
            )
            .tooltip(ui::tip(
                "Un tableau Excel ou CSV, ou un bloc préparé par une IA ; tout est relu avant d'entrer",
            )),
        )
        .child(clic(
            crate::app::bouton("p-new", t, BtnKind::Primary, "Nouvelle piste"),
            cx,
            |this, window, cx| this.dialogue_nouvelle_piste(window, cx),
        ));

    let corps: gpui_kit::AnyElement = match app.filtre_pistes {
        FiltrePistes::Dormants => liste_societes(app, t, dormants).into_any_element(),
        FiltrePistes::Opposees => liste_opposees(app, t).into_any_element(),
        _ if app.colonnes => colonnes(&pistes, t, cx).into_any_element(),
        _ => liste(&pistes, t, cx).into_any_element(),
    };
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .child(header)
        .children(repartir(app, t, cx))
        .child(div().flex_1().min_h_0().flex().flex_col().child(corps))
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
                .when(l.a_verifier, |d| {
                    d.child(ui::chip(t, Tone::Warn, "à vérifier", false))
                })
                .when(!l.a_verifier && !l.message.trim().is_empty(), |d| {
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

/// Une liste dont seules les lignes à l'écran sont dessinées : des centaines de pistes importées
/// restent fluides.
fn defilante(
    id: String,
    ids: Vec<String>,
    dessin: fn(&ReelinApp, &Tokens, &Piste, &mut Context<ReelinApp>) -> gpui_kit::AnyElement,
    cx: &mut Context<ReelinApp>,
) -> impl IntoElement {
    gpui_kit::uniform_list(
        SharedString::from(id),
        ids.len(),
        cx.processor(
            move |this: &mut ReelinApp, vus: std::ops::Range<usize>, _, cx| {
                let Some(t) = this.cleis.as_ref().map(|c| c.read(cx).tokens(cx).clone()) else {
                    return vec![];
                };
                vus.filter_map(|i| this.base.pistes.get(ids.get(i)?))
                    .map(|l| dessin(this, &t, l, cx))
                    .collect()
            },
        ),
    )
    .flex_1()
}

fn colonnes(pistes: &[&Piste], t: &Tokens, cx: &mut Context<ReelinApp>) -> impl IntoElement {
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
        let mut cartes: Vec<&&Piste> = pistes.iter().filter(|l| l.statut == s).collect();
        // Sans date en dernier : la réserve ne passe pas devant ce qui est prévu.
        cartes.sort_by(|a, b| {
            let cle = |l: &Piste| (l.echeance.is_none(), l.echeance.clone());
            cle(a).cmp(&cle(b)).then(b.modifie.cmp(&a.modifie))
        });
        let ids: Vec<String> = cartes.iter().map(|l| l.id.clone()).collect();
        row = row.child(
            div()
                .flex_none()
                .w(px(232.))
                .h_full()
                .flex()
                .flex_col()
                .gap(px(6.))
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
                                .child(ids.len().to_string()),
                        ),
                )
                .child(defilante(
                    format!("col-{s:?}"),
                    ids,
                    |app, t, l, cx| {
                        div()
                            .id(SharedString::from(format!("cc-{}", l.id)))
                            .w_full()
                            .pb(px(6.))
                            .child(carte(app, t, l, cx))
                            .into_any_element()
                    },
                    cx,
                )),
        );
    }
    row
}

fn liste(pistes: &[&Piste], t: &Tokens, cx: &mut Context<ReelinApp>) -> impl IntoElement {
    let mut v: Vec<&&Piste> = pistes.iter().collect();
    v.sort_by(|a, b| {
        let cle = |l: &Piste| (l.statut, l.echeance.is_none(), l.echeance.clone());
        cle(a).cmp(&cle(b))
    });
    let ids = v.iter().map(|l| l.id.clone()).collect();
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
        .child(defilante("liste-pistes".into(), ids, rangee, cx))
}

fn rangee(
    app: &ReelinApp,
    t: &Tokens,
    l: &Piste,
    cx: &mut Context<ReelinApp>,
) -> gpui_kit::AnyElement {
    let p = app.base.personnes.get(&l.personne);
    let m = app.base.marques.get(&l.marque);
    let selected = app.piste.as_deref() == Some(l.id.as_str());
    let id = l.id.clone();
    let el = div()
        .id(SharedString::from(format!("l-{}", l.id)))
        .w_full()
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
        .child(
            div()
                .flex_1()
                .truncate()
                .text_color(t.text_muted)
                .child(match &l.echeance {
                    Some(e) => format!("{}, {}", l.action, date_courte(e, app.annee)),
                    None => l.action.clone(),
                }),
        );
    clic(el, cx, move |this, window, cx| {
        this.garder_message(cx);
        this.ouvrir_piste(&id, window, cx);
    })
    .into_any_element()
}

/// Répartir sa réserve sur les jours ouvrés à venir, au rythme choisi.
fn repartir(app: &ReelinApp, t: &Tokens, cx: &mut Context<ReelinApp>) -> Option<Div> {
    let qui = app.base.qui();
    let ids: Vec<String> = app
        .base
        .pistes
        .values()
        .filter(|l| l.en_reserve() && qui.est(&l.responsable, l.responsable_id.as_deref()))
        .map(|l| l.id.clone())
        .collect();
    if app.filtre_pistes != FiltrePistes::Reserve || ids.is_empty() {
        return None;
    }
    let mut d = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(6.))
        .px(px(20.))
        .pb(px(12.))
        .child(kit::faint(
            t,
            format!("Répartir les {} miennes, par jour ouvré :", ids.len()),
        ));
    for n in [5usize, 10, 20] {
        let ids = ids.clone();
        d = d.child(clic(
            crate::app::bouton(
                ["rep-5", "rep-10", "rep-20"][n / 10],
                t,
                BtnKind::Default,
                &n.to_string(),
            ),
            cx,
            move |this, _, cx| {
                let jour = this.aujourdhui.clone();
                let r = reelin_core::importation::programmer(
                    &mut this.base,
                    ids.clone(),
                    n,
                    &jour,
                    crate::app::maintenant(),
                );
                if let Ok(faites) = &r {
                    this.toast = Some(format!("{faites} pistes réparties, {n} par jour ouvré"));
                }
                this.apres(r.map(|_| ()), cx);
            },
        ));
    }
    // Sans priorité : l'IA peut trier d'après le poste et la société, sans aucun nom.
    for m in app.base.marques.keys() {
        let pistes = app.base.demande_tri(m);
        let demande = reelin_core::ia::Demande::Tri {
            marque: m.clone(),
            pistes: pistes.clone(),
        };
        if pistes.is_empty() || !app.base.droits.chercher(qui) {
            continue;
        }
        let Some(prix) = app.prix(&demande) else {
            break;
        };
        let suite = crate::ia::Suite::Tri(pistes.clone());
        let texte = if app.ia.attend(&suite) {
            "Tri en cours…".to_owned()
        } else {
            format!(
                "{} : trier {} · {prix}",
                app.base.nom_marque(m),
                pistes.len()
            )
        };
        d = d.child(
            clic(
                ui::button(SharedString::from(format!("tri-{m}")), t, BtnKind::Ghost, true)
                    .child(texte),
                cx,
                move |this, _, cx| this.demander(&demande, suite.clone(), cx),
            )
            .tooltip(ui::tip(
                "L'IA propose A, B ou C d'après le poste et la société ; aucun nom de personne n'est envoyé",
            )),
        );
    }
    Some(d)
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
