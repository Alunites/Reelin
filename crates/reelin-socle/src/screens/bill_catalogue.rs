//! Reelin : Tarifs et coûts, le catalogue des activités (D-43, D-44, maquettes du 13/12/2026).
//!
//! Sous-page de Dossiers (navigation B) : sa colonne donne « ‹ Dossiers », l'arbre des dossiers
//! d'activités, puis les réglages de facturation. La page montre la liste (recherche, tri, prix
//! modifiables sur place, sélection et actions en lot) et la fiche de l'activité ouverte.

use super::billing::*;
use super::contacts::side_item;
use crate::app::{CleisApp, Session};
use crate::billing as b;
use crate::catalogue::{self as k, ARCHIVES, Catalogue, DossierCat};
use crate::theme::*;
use crate::ui::*;
use cleis_core::billing::{Activity, Unit, uid};
use gpui_kit::TestSupportExt;
use gpui_kit::prelude::*;
use gpui_kit::{Context, Div, SharedString, Stateful, Window, div, px};

/// La colonne de la sous-page : retour, catalogue, réglages de facturation.
pub fn sidebar(s: &Session, t: &Tokens, cx: &mut Context<CleisApp>) -> Stateful<Div> {
    let v = s.billing.ui.view;
    let choix = s.billing.ui.cat_choix.clone();
    let r = b::rates(s);
    let c = k::catalogue(s);
    let admin = b::is_admin(s);
    let sur_catalogue = v == View::Rates;
    let total = r.activities.iter().filter(|a| !c.archivee(&a.id)).count();
    let archivees = r.activities.iter().filter(|a| c.archivee(&a.id)).count();
    let choisir = |ch: Option<String>| {
        move |this: &mut CleisApp,
              _: &gpui_kit::ClickEvent,
              window: &mut Window,
              cx: &mut Context<CleisApp>| {
            this.bill_focus(window, cx);
            if let Some(s) = this.session() {
                s.billing.ui.cat_choix = ch.clone();
                s.billing.ui.cat_sel.clear();
            }
            this.bill_go(View::Rates, cx)
        }
    };
    let mut liste = div()
        .id("cat-side-list")
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .gap(px(2.))
        .child(
            side_item("cat-retour", t, Some("chevronL"), "Dossiers", None, false)
                .tooltip(tip("Revenir aux dossiers"))
                .on_click(cx.listener(|this, _, window, cx| {
                    this.bill_focus(window, cx);
                    this.bill_go(View::Projects(Pick::All), cx)
                }))
                .test_support(),
        )
        .child(div().h(px(6.)))
        .child(section_titre(t, "Catalogue"))
        .child(
            side_item(
                "cat-tout",
                t,
                Some("tag"),
                "Toutes les activités",
                Some(total),
                sur_catalogue && choix.is_none(),
            )
            .on_click(cx.listener(choisir(None)))
            .test_support(),
        );
    for (d, sous) in c.arbre() {
        let n = k::compte(&r, &c, &d.id);
        let on = sur_catalogue && choix.as_deref() == Some(d.id.as_str());
        // Les sous-dossiers ne se montrent que sous le dossier choisi (des centaines d'activités).
        if sous {
            let parent = d.parent.as_deref();
            let visible = choix.as_deref().is_some_and(|x| {
                Some(x) == parent || c.dossier(x).and_then(|y| y.parent.as_deref()) == parent
            });
            if !visible {
                continue;
            }
        }
        liste = liste.child(
            div().when(sous, |e| e.pl(px(18.))).child(
                side_item(
                    SharedString::from(format!("cat-d-{}", d.id)),
                    t,
                    Some("folder"),
                    d.nom.clone(),
                    Some(n),
                    on,
                )
                .on_click(cx.listener(choisir(Some(d.id.clone()))))
                .test_support(),
            ),
        );
    }
    if admin {
        liste = liste.child(
            div()
                .id("cat-nouveau-dossier")
                .h(CONTROL_MD)
                .px(px(8.))
                .flex()
                .items_center()
                .gap(px(8.))
                .rounded(RADIUS_MD)
                .cursor_pointer()
                .text_color(t.text_faint)
                .hover(|d| d.bg(t.surface_hover).text_color(t.text_muted))
                .child(icon("plus", 16., t.text_faint))
                .child("Nouveau dossier")
                .on_click(cx.listener(|this, _, _, cx| this.cat_nouveau_dossier(None, cx)))
                .test_support(),
        );
    }
    liste = liste.child(
        side_item(
            "cat-archives",
            t,
            Some("archive"),
            "Archivées",
            Some(archivees),
            sur_catalogue && choix.as_deref() == Some(ARCHIVES),
        )
        .tooltip(tip("Retirées du catalogue, gardées pour les anciens devis"))
        .on_click(cx.listener(choisir(Some(ARCHIVES.to_owned()))))
        .test_support(),
    );
    if admin {
        liste = liste
            .child(div().h(px(6.)))
            .child(
                div()
                    .id("cat-titre-reglages")
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .child(section_titre(t, "Réglages de facturation"))
                    .child(icon("lock", 12., t.text_faint))
                    .tooltip(tip("Visible avec le droit Facturation")),
            )
            .child(
                side_item(
                    "cat-couts",
                    t,
                    Some("users"),
                    "Coût des personnes",
                    None,
                    v == View::Costs,
                )
                .on_click(cx.listener(|this, _, window, cx| {
                    this.bill_focus(window, cx);
                    this.bill_go(View::Costs, cx)
                }))
                .test_support(),
            )
            .child(
                side_item(
                    "cat-modeles",
                    t,
                    Some("file"),
                    "Modèles de devis",
                    None,
                    false,
                )
                .opacity(0.5)
                .tooltip(tip("Prévu : maquette à valider")),
            )
            .child(
                side_item(
                    "cat-habillage",
                    t,
                    Some("palette"),
                    "Habillage des marques",
                    None,
                    false,
                )
                .opacity(0.5)
                .tooltip(tip("Prévu : maquette à valider")),
            )
            .child(
                side_item(
                    "cat-entreprise",
                    t,
                    Some("gear"),
                    "Entreprise et mentions",
                    None,
                    false,
                )
                .tooltip(tip(
                    "Raison sociale, SIREN, TVA, numérotation, paiement, banque",
                ))
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Some(s) = this.session() {
                        s.tab = crate::app::Tab::Settings;
                        s.settings_page = "Billing";
                    }
                    cx.notify();
                }))
                .test_support(),
            );
    }
    div()
        .id("billing-sidebar")
        .w(crate::ui::panel_width(s, "billing-side", SIDEBAR_W))
        .flex_none()
        .h_full()
        .map(|d| crate::ui::side_bg(d, "billing", s, t))
        .border_r_1()
        .border_color(t.line)
        .p(px(8.))
        .flex()
        .flex_col()
        .child(liste)
}

fn section_titre(t: &Tokens, s: &str) -> Div {
    div()
        .px(px(8.))
        .pt(px(8.))
        .pb(px(2.))
        .text_size(TEXT_XS)
        .font_weight(W_MEDIUM)
        .text_color(t.text_faint)
        .child(s.to_owned())
}

/// Les colonnes de la liste : (clé de tri, largeur, titre, info-bulle).
const COLS: [(&str, Col, &str, &str); 8] = [
    ("", col(34.), "", ""),
    ("code", col(104.), "Code", ""),
    ("nom", FILL, "Activité", ""),
    ("unite", col(76.), "Unité", ""),
    (
        "prix",
        num(124.),
        "Prix HT",
        "Prix de vente par unité ; un devis garde le prix du jour où la ligne est ajoutée",
    ),
    (
        "cout",
        num(100.),
        "Coût",
        "Coût de revient par unité, visible avec le droit Facturation",
    ),
    ("marge", num(70.), "Marge", ""),
    ("marques", col(86.), "Marques", ""),
];

fn unite(u: Unit) -> &'static str {
    match u {
        Unit::Day => "Jour",
        Unit::Hour => "Heure",
        Unit::Flat => "Forfait",
    }
}

/// La page du catalogue.
pub fn page(s: &Session, t: &Tokens, cx: &mut Context<CleisApp>) -> Div {
    let ui = &s.billing.ui;
    let cur = b::settings(s).currency;
    let admin = b::is_admin(s);
    let r = b::rates(s);
    let c = k::catalogue(s);
    let choix = ui.cat_choix.clone();
    let q = query(s, "cat", cx);
    let mut acts = k::montrees(&r, &c, choix.as_deref(), &q);
    let (cle, desc) = ui.cat_tri.unwrap_or(("nom", false));
    acts.sort_by(|a, z| {
        let fa = c.fiche(&a.id);
        let fz = c.fiche(&z.id);
        let o = match cle {
            "code" => fa
                .map(|f| f.code.as_str())
                .unwrap_or("")
                .cmp(fz.map(|f| f.code.as_str()).unwrap_or("")),
            "prix" => k::prix(a).cmp(&k::prix(z)),
            "cout" => fa.and_then(|f| f.cout).cmp(&fz.and_then(|f| f.cout)),
            "marge" => k::marge(k::prix(a), fa.and_then(|f| f.cout))
                .cmp(&k::marge(k::prix(z), fz.and_then(|f| f.cout))),
            "unite" => unite(a.unit).cmp(unite(z.unit)),
            _ => cleis_core::text::fold(&a.name).cmp(&cleis_core::text::fold(&z.name)),
        };
        if desc { o.reverse() } else { o }
    });
    let titre: String = match choix.as_deref() {
        None => "Toutes les activités".into(),
        Some(ARCHIVES) => "Archivées".into(),
        Some(d) => c.chemin(Some(d)),
    };
    let dossier_choisi = choix
        .as_deref()
        .filter(|d| *d != ARCHIVES)
        .and_then(|d| c.dossier(d))
        .cloned();
    let sel = ui.cat_sel.clone();
    let tous_coches = !acts.is_empty() && acts.iter().all(|a| sel.contains(&a.id));

    // En-tête : nom du dossier (modifiable), nombre, actions sur le dossier.
    let mut tete = div()
        .px(px(16.))
        .pt(px(12.))
        .flex()
        .items_center()
        .gap(px(10.))
        .child(match (&dossier_choisi, admin) {
            (Some(d), true) => div()
                .w(px(260.))
                .text_size(TEXT_LG)
                .font_weight(W_STRONG)
                .child(bare_box(
                    s,
                    format!("catd.{}.nom", d.id),
                    &d.nom,
                    "Nom du dossier",
                    t,
                ))
                .into_any_element(),
            _ => div()
                .text_size(TEXT_LG)
                .font_weight(W_STRONG)
                .child(titre.clone())
                .into_any_element(),
        })
        .child(div().text_color(t.text_faint).child(format!(
            "{} activité{}",
            acts.len(),
            if acts.len() > 1 { "s" } else { "" }
        )))
        .child(div().flex_1());
    if let (Some(d), true) = (&dossier_choisi, admin) {
        if d.parent.is_none() {
            let id = d.id.clone();
            tete = tete.child(
                button("cat-sous-dossier", t, BtnKind::Ghost, true)
                    .child(icon("plus", 14., t.text_muted))
                    .child("Sous-dossier")
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.cat_nouveau_dossier(Some(id.clone()), cx)
                    }))
                    .test_support(),
            );
        }
        let id = d.id.clone();
        tete = tete.child(
            icon_button("cat-suppr-dossier", t, "trash", true)
                .tooltip(tip(
                    "Supprimer le dossier ; ses activités remontent d'un niveau",
                ))
                .on_click(
                    cx.listener(move |this, _, _, cx| this.cat_supprimer_dossier(id.clone(), cx)),
                )
                .test_support(),
        );
    }

    let outils = div()
        .px(px(16.))
        .py(px(8.))
        .flex()
        .items_center()
        .gap(px(8.))
        .when(admin && choix.as_deref() != Some(ARCHIVES), |d| {
            d.child(
                button("cat-nouvelle", t, BtnKind::Primary, false)
                    .child(icon("plus", 14., t.primary_ink))
                    .child("Activité")
                    .on_click(cx.listener(|this, _, _, cx| this.cat_nouvelle_activite(cx)))
                    .test_support(),
            )
        })
        .child(search(s, "cat", "Nom, code, texte du devis", t, cx));

    // Barre de sélection : actions en lot.
    let barre = (!sel.is_empty() && admin).then(|| {
        let archives = choix.as_deref() == Some(ARCHIVES);
        div()
            .mx(px(16.))
            .mb(px(8.))
            .h(px(36.))
            .px(px(12.))
            .rounded(RADIUS_MD)
            .bg(t.accent_soft)
            .flex()
            .items_center()
            .gap(px(6.))
            .child(
                div()
                    .font_weight(W_MEDIUM)
                    .mr(px(6.))
                    .child(format!("{} sélectionnée{}", sel.len(), if sel.len() > 1 { "s" } else { "" })),
            )
            .child(
                div()
                    .relative()
                    .child(
                        button("cat-deplacer", t, BtnKind::Ghost, true)
                            .child(icon("folder", 14., t.text_muted))
                            .child("Déplacer")
                            .on_click(cx.listener(|this, _, _, cx| this.bill_menu(Menu::CatMove(false), cx)))
                            .test_support(),
                    )
                    .when(ui.menu == Some(Menu::CatMove(false)), |d| d.child(menu_dossiers(&c, false, t, cx))),
            )
            .child(
                div()
                    .relative()
                    .child(
                        button("cat-prix", t, BtnKind::Ghost, true)
                            .child(icon("euro", 14., t.text_muted))
                            .child("Modifier les prix")
                            .tooltip(tip("Hausse ou baisse en pour cent, arrondie à l'euro ; notée dans l'historique"))
                            .on_click(cx.listener(|this, _, _, cx| this.bill_menu(Menu::CatPrice, cx)))
                            .test_support(),
                    )
                    .when(ui.menu == Some(Menu::CatPrice), |d| d.child(menu_prix(s, t, cx))),
            )
            .child(
                button("cat-archiver", t, BtnKind::Ghost, true)
                    .child(icon("archive", 14., t.text_muted))
                    .child(if archives { "Restaurer" } else { "Archiver" })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let ids = this.session().map(|s| s.billing.ui.cat_sel.clone()).unwrap_or_default();
                        this.cat_archiver(ids, !archives, cx)
                    }))
                    .test_support(),
            )
            .child(div().flex_1())
            .child(
                icon_button("cat-deselect", t, "x", true)
                    .tooltip(tip("Tout désélectionner"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(s) = this.session() {
                            s.billing.ui.cat_sel.clear();
                        }
                        cx.notify();
                    }))
                    .test_support(),
            )
    });

    // La liste.
    let mut tete_liste = div()
        .h(px(32.))
        .flex()
        .items_center()
        .border_b_1()
        .border_color(t.line)
        .text_size(TEXT_SM)
        .text_color(t.text_muted);
    for (cle_col, cc, nom, aide) in COLS {
        if cle_col == "cout" && !admin {
            continue;
        }
        if cle_col.is_empty() {
            let ids: Vec<String> = acts.iter().map(|a| a.id.clone()).collect();
            tete_liste = tete_liste.child(cell(
                cc,
                div()
                    .id("cat-tout-cocher")
                    .child(tick_box(t, tous_coches))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(s) = this.session() {
                            let sel = &mut s.billing.ui.cat_sel;
                            if tous_coches {
                                sel.retain(|x| !ids.contains(x));
                            } else {
                                for i in &ids {
                                    if !sel.contains(i) {
                                        sel.push(i.clone());
                                    }
                                }
                            }
                        }
                        cx.notify();
                    }))
                    .test_support(),
            ));
            continue;
        }
        let on = cle == cle_col;
        let fleche = if on {
            if desc { " ↓" } else { " ↑" }
        } else {
            ""
        };
        let triable = cle_col != "marques";
        tete_liste = tete_liste.child(cell(
            cc,
            div()
                .id(SharedString::from(format!("cat-tri-{cle_col}")))
                .when(triable, |d| {
                    d.cursor_pointer().hover(|d| d.text_color(t.text))
                })
                .when(on, |d| d.text_color(t.text))
                .when(!aide.is_empty(), |d| d.tooltip(tip(aide)))
                // Aligné sur le texte des cases modifiables.
                .when(admin && matches!(cle_col, "code" | "nom" | "cout"), |d| {
                    d.pl(px(10.))
                })
                .child(format!("{nom}{fleche}"))
                .when(triable, |d| {
                    d.on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(s) = this.session() {
                            let (k0, d0) = s.billing.ui.cat_tri.unwrap_or(("nom", false));
                            s.billing.ui.cat_tri = Some((
                                cle_col,
                                if k0 == cle_col {
                                    !d0
                                } else {
                                    matches!(cle_col, "prix" | "cout" | "marge")
                                },
                            ));
                        }
                        cx.notify();
                    }))
                })
                .test_support(),
        ));
    }
    let mut lignes = div().flex().flex_col().child(tete_liste);
    for a in &acts {
        let f = c.fiche(&a.id);
        let p = k::prix(a);
        let cout = f.and_then(|f| f.cout);
        let ouverte = ui.cat_fiche.as_deref() == Some(a.id.as_str());
        let coche = sel.contains(&a.id);
        let id = a.id.clone();
        let id2 = a.id.clone();
        let modif = f
            .and_then(|f| f.historique.first())
            .filter(|h| cleis_core::now() - h.quand < 30 * 86_400);
        let mut l = div()
            .id(SharedString::from(format!("cat-l-{}", a.id)))
            .h(px(38.))
            .flex()
            .items_center()
            .border_b_1()
            .border_color(t.line)
            .cursor_pointer()
            .when(ouverte, |d| d.bg(t.accent_soft))
            .when(!ouverte, |d| d.hover(|d| d.bg(t.surface_hover)))
            .on_click(cx.listener(move |this, _, _, cx| {
                if let Some(s) = this.session() {
                    s.billing.ui.cat_fiche = Some(id.clone());
                }
                cx.notify();
            }))
            .child(cell(
                COLS[0].1,
                div()
                    .id(SharedString::from(format!("cat-c-{}", a.id)))
                    .child(tick_box(t, coche))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        if let Some(s) = this.session() {
                            let sel = &mut s.billing.ui.cat_sel;
                            match sel.iter().position(|x| *x == id2) {
                                Some(i) => {
                                    sel.remove(i);
                                }
                                None => sel.push(id2.clone()),
                            }
                        }
                        cx.notify();
                    }))
                    .test_support(),
            ))
            .child(cell(
                COLS[1].1,
                div().w_full().text_color(t.text_muted).child(if admin {
                    bare_box(
                        s,
                        format!("cat.{}.code", a.id),
                        f.map(|f| f.code.as_str()).unwrap_or(""),
                        "—",
                        t,
                    )
                } else {
                    div()
                        .child(f.map(|f| f.code.clone()).unwrap_or_default())
                        .into_any_element()
                }),
            ))
            .child(cell(
                COLS[2].1,
                // Nom, et son dossier en dessous quand la liste mêle plusieurs dossiers.
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .font_weight(W_MEDIUM)
                            .child(if admin {
                                bare_box(s, format!("cat.{}.nom", a.id), &a.name, "Activité", t)
                            } else {
                                div().child(a.name.clone()).into_any_element()
                            }),
                    )
                    .when(choix.is_none() || choix.as_deref() == Some(ARCHIVES), |d| {
                        d.child(
                            div()
                                .when(admin, |d| d.pl(px(10.)))
                                .mt(px(-4.))
                                .text_size(TEXT_XS)
                                .text_color(t.text_faint)
                                .child(c.chemin(f.and_then(|f| f.dossier.as_deref()))),
                        )
                    }),
            ))
            .child(cell(
                COLS[3].1,
                div().text_color(t.text_muted).child(unite(a.unit)),
            ))
            .child(cell(
                COLS[4].1,
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .justify_end()
                    .gap(px(6.))
                    .when_some(modif, |d, h| {
                        d.child(
                            div()
                                .id(SharedString::from(format!("cat-h-{}", a.id)))
                                .child(icon("clock", 12., t.warning_text))
                                .tooltip(tip(format!(
                                    "Prix changé le {} ({} avant)",
                                    b::short_day(h.quand.div_euclid(86_400)),
                                    h.avant
                                        .map(|v| b::whole(v, &cur))
                                        .unwrap_or_else(|| "—".into())
                                ))),
                        )
                    })
                    .child(div().w(px(90.)).child(if admin {
                        field_box(
                            s,
                            format!("cat.{}.prix", a.id),
                            &p.map(|v| b::whole(v, &cur)).unwrap_or_default(),
                            "—",
                            t,
                            true,
                        )
                    } else {
                        div()
                            .child(p.map(|v| b::whole(v, &cur)).unwrap_or_default())
                            .into_any_element()
                    })),
            ));
        if admin {
            l = l.child(cell(
                COLS[5].1,
                div().w_full().text_color(t.text_muted).child(bare_box(
                    s,
                    format!("cat.{}.cout", a.id),
                    &cout.map(|v| b::whole(v, &cur)).unwrap_or_default(),
                    "—",
                    t,
                )),
            ));
        }
        let mg = k::marge(p, cout);
        l = l
            .child(cell(
                COLS[6].1,
                div()
                    .text_color(match mg {
                        Some(m) if m < 0 => t.danger_text,
                        Some(_) => t.success_text,
                        None => t.text_faint,
                    })
                    .child(mg.map(|m| format!("{m} %")).unwrap_or_else(|| "—".into())),
            ))
            .child(cell(
                COLS[7].1,
                points_marques(s, f.map(|f| f.marques.as_slice()).unwrap_or(&[]), t),
            ));
        lignes = lignes.child(l.test_support());
    }
    if acts.is_empty() {
        lignes = lignes.child(
            div()
                .p(px(24.))
                .text_color(t.text_faint)
                .child(if q.is_empty() {
                    "Aucune activité ici"
                } else {
                    "Aucune activité trouvée"
                }),
        );
    }

    let liste = div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .child(tete)
        .child(outils)
        .children(barre)
        .child(crate::scroll::area(
            "cat-liste",
            &s.scrolls,
            div()
                .id("cat-liste")
                .flex_1()
                .overflow_y_scroll()
                .px(px(16.))
                .pb(px(16.))
                .child(lignes),
            t,
            cx,
        ));

    let fiche = ui
        .cat_fiche
        .as_deref()
        .and_then(|id| r.activities.iter().find(|a| a.id == id))
        .map(|a| panneau(s, a, &c, t, cx));
    // Le panneau garde sa place, vide tant qu'aucune activité n'est ouverte : la liste ne bouge
    // pas sous la souris quand on clique une case.
    let fiche = fiche.unwrap_or_else(|| {
        div()
            .id("cat-fiche-vide")
            .w(px(340.))
            .flex_none()
            .h_full()
            .border_l_1()
            .border_color(t.line)
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(8.))
            .text_color(t.text_faint)
            .child(icon("tag", 20., t.text_faint))
            .child("Aucune activité ouverte")
    });
    div().flex_1().min_h_0().flex().child(liste).child(fiche)
}

/// Les points de couleur des marques d'une activité (toutes : aucun point).
fn points_marques(s: &Session, noms: &[String], t: &Tokens) -> Div {
    let mut d = div().flex().gap(px(4.));
    for (n, coul) in &s.billing.ui.marques {
        if noms.contains(n) {
            d = d.child(div().size(px(8.)).rounded(px(4.)).bg(*coul));
        }
    }
    if noms.is_empty() {
        d = d.child(
            div()
                .text_size(TEXT_XS)
                .text_color(t.text_faint)
                .child("Toutes"),
        );
    }
    d
}

/// Choisir un dossier : pour la sélection (`fiche` faux) ou pour l'activité ouverte.
fn menu_dossiers(
    c: &Catalogue,
    fiche: bool,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> gpui_kit::AnyElement {
    let mut m = menu_box(t)
        .id("cat-menu-dossiers")
        .min_w(px(220.))
        .max_h(px(360.))
        .overflow_y_scroll();
    let mut cibles: Vec<(Option<String>, String, bool)> =
        vec![(None, "Sans dossier".into(), false)];
    for (d, sous) in c.arbre() {
        cibles.push((Some(d.id.clone()), d.nom.clone(), sous));
    }
    for (i, (id, nom, sous)) in cibles.into_iter().enumerate() {
        m = m.child(
            menu_item(
                SharedString::from(format!("cat-md-{i}")),
                t,
                Some("folder"),
                nom,
                false,
            )
            .when(sous, |d| d.pl(px(26.)))
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                let ids = this
                    .session()
                    .map(|s| {
                        if fiche {
                            s.billing.ui.cat_fiche.clone().into_iter().collect()
                        } else {
                            s.billing.ui.cat_sel.clone()
                        }
                    })
                    .unwrap_or_default();
                this.cat_deplacer(ids, id.clone(), cx)
            }))
            .test_support(),
        );
    }
    popup_below_left(drop_in(m.test_support()), CONTROL_SM).into_any_element()
}

/// Hausse ou baisse des prix de la sélection.
fn menu_prix(s: &Session, t: &Tokens, cx: &mut Context<CleisApp>) -> gpui_kit::AnyElement {
    let mut rapides = div().flex().flex_wrap().gap(px(6.));
    for p in [-10i64, -5, 2, 3, 5, 10] {
        rapides = rapides.child(
            button(
                SharedString::from(format!("cat-pct-{p}")),
                t,
                BtnKind::Default,
                true,
            )
            .child(format!("{}{p} %", if p > 0 { "+" } else { "" }))
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.cat_ajuster(p, cx)
            }))
            .test_support(),
        );
    }
    let m = menu_box(t)
        .id("cat-menu-prix")
        .w(px(280.))
        .p(px(10.))
        .flex()
        .flex_col()
        .gap(px(10.))
        .child(
            div()
                .text_size(TEXT_SM)
                .text_color(t.text_muted)
                .child("Appliquer aux activités cochées"),
        )
        .child(rapides)
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(
                    div()
                        .w(px(90.))
                        .child(field_box(s, "dlg.cat.pct", "", "± %", t, true)),
                )
                .child(
                    button("cat-pct-ok", t, BtnKind::Primary, true)
                        .child("Appliquer")
                        .on_click(cx.listener(|this, _, _, cx| {
                            cx.stop_propagation();
                            let v = this
                                .session()
                                .map(|s| s.billing.ui.text("dlg.cat.pct", cx))
                                .unwrap_or_default();
                            match v
                                .trim()
                                .trim_end_matches('%')
                                .trim()
                                .replace(',', ".")
                                .parse::<f64>()
                            {
                                Ok(p) => this.cat_ajuster(p.round() as i64, cx),
                                Err(_) => {
                                    this.toast("Un pour cent, par exemple 4 ou -5".to_owned(), cx)
                                }
                            }
                        }))
                        .test_support(),
                ),
        );
    popup_below_left(drop_in(m.test_support()), CONTROL_SM).into_any_element()
}

/// La fiche de l'activité ouverte.
fn panneau(
    s: &Session,
    a: &Activity,
    c: &Catalogue,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> Stateful<Div> {
    let cur = b::settings(s).currency;
    let admin = b::is_admin(s);
    let f = c.fiche(&a.id).cloned().unwrap_or_default();
    let id = a.id.clone();
    let label = |l: &'static str| {
        div()
            .text_size(TEXT_XS)
            .font_weight(W_MEDIUM)
            .text_color(t.text_faint)
            .child(l)
    };
    let champ = |l: &'static str, cle: &str, v: String, ph: &'static str, droite: bool| {
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(label(l))
            .child(if admin {
                field_box(s, format!("catf.{}.{cle}", a.id), &v, ph, t, droite)
            } else {
                div()
                    .h(CONTROL_SM)
                    .flex()
                    .items_center()
                    .child(if v.is_empty() { "—".to_owned() } else { v })
                    .into_any_element()
            })
    };
    let money = |v: Option<i64>| v.map(|x| b::whole(x, &cur)).unwrap_or_default();
    // Vendue au jour, à l'heure, au forfait.
    let unites = [
        (Unit::Day, "Au jour"),
        (Unit::Hour, "À l'heure"),
        (Unit::Flat, "Au forfait"),
    ];
    let sel_u = unites.iter().position(|(u, _)| *u == a.unit).unwrap_or(0);
    let seg = crate::ui::slide_seg(
        "cat-unite",
        t,
        sel_u,
        unites
            .iter()
            .enumerate()
            .map(|(n, (u, l))| {
                let u = *u;
                let id = id.clone();
                crate::ui::seg_option(SharedString::from(format!("cat-u-{n}")), t, n == sel_u)
                    .px(px(10.))
                    .child(*l)
                    .when(admin, |d| {
                        d.on_click(
                            cx.listener(move |this, _, _, cx| this.cat_unite(id.clone(), u, cx)),
                        )
                    })
                    .test_support()
                    .into_any_element()
            })
            .collect(),
    );
    let prix = k::prix(a);
    let mg = k::marge(prix, f.cout);
    let mut marques = div().flex().flex_wrap().gap(px(6.));
    for (n, coul) in &s.billing.ui.marques {
        let on = f.marques.contains(n);
        let nom = n.clone();
        let id = id.clone();
        marques = marques.child(
            div()
                .id(SharedString::from(format!("cat-m-{n}")))
                .h(px(24.))
                .px(px(8.))
                .rounded(RADIUS_SM)
                .border_1()
                .border_color(if on { t.accent_text } else { t.line })
                .when(on, |d| d.bg(t.accent_soft))
                .flex()
                .items_center()
                .gap(px(6.))
                .text_size(TEXT_SM)
                .text_color(if on { t.text } else { t.text_muted })
                .child(div().size(px(6.)).rounded(px(3.)).bg(*coul))
                .child(n.clone())
                .when(admin, |d| {
                    d.cursor_pointer()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.cat_marque(id.clone(), nom.clone(), cx)
                        }))
                })
                .test_support(),
        );
    }
    let mut hist = div().flex().flex_col();
    for h in f.historique.iter().take(6) {
        hist = hist.child(
            div()
                .h(px(26.))
                .flex()
                .items_center()
                .gap(px(8.))
                .text_size(TEXT_SM)
                .child(
                    div()
                        .w(px(70.))
                        .text_color(t.text_faint)
                        .child(b::short_day(h.quand.div_euclid(86_400))),
                )
                .child(div().flex_1().child(match h.avant {
                    Some(v) => format!("{} → {}", b::whole(v, &cur), money(h.apres)),
                    None => format!("Prix fixé à {}", money(h.apres)),
                }))
                .child(div().text_color(t.text_faint).child(h.qui.clone())),
        );
    }
    if f.historique.is_empty() {
        hist = hist.child(
            div()
                .text_size(TEXT_SM)
                .text_color(t.text_faint)
                .child("Aucun changement noté"),
        );
    }
    let archivee = f.archivee;
    let dossier = c.chemin(f.dossier.as_deref());
    let menu_ouvert = s.billing.ui.menu == Some(Menu::CatMove(true));
    div()
        .id("cat-fiche")
        .w(px(340.))
        .flex_none()
        .h_full()
        .border_l_1()
        .border_color(t.line)
        .bg(t.surface)
        .overflow_y_scroll()
        .p(px(16.))
        .flex()
        .flex_col()
        .gap(px(12.))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .text_size(TEXT_LG)
                                .font_weight(W_STRONG)
                                .child(a.name.clone()),
                        )
                        .child(div().text_size(TEXT_XS).text_color(t.text_faint).child(
                            match (f.code.is_empty(), dossier.is_empty()) {
                                (false, false) => format!("{} · {}", f.code, dossier),
                                (false, true) => f.code.clone(),
                                (true, false) => dossier.clone(),
                                _ => String::new(),
                            },
                        )),
                )
                .child(
                    icon_button("cat-fermer", t, "x", true)
                        .tooltip(tip("Fermer"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(s) = this.session() {
                                s.billing.ui.cat_fiche = None;
                            }
                            cx.notify();
                        }))
                        .test_support(),
                ),
        )
        .child(
            div()
                .flex()
                .gap(px(8.))
                .child(div().flex_1().min_w_0().child(champ(
                    "Nom",
                    "nom",
                    a.name.clone(),
                    "Activité",
                    false,
                )))
                .child(div().w(px(110.)).flex_none().child(champ(
                    "Code",
                    "code",
                    f.code.clone(),
                    "—",
                    false,
                ))),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(label("Dossier"))
                .child(
                    div()
                        .relative()
                        .child(
                            button("cat-fiche-dossier", t, BtnKind::Default, true)
                                .child(icon("folder", 14., t.text_muted))
                                .child(if dossier.is_empty() {
                                    "Sans dossier".to_owned()
                                } else {
                                    dossier.clone()
                                })
                                .when(admin, |d| {
                                    d.on_click(cx.listener(|this, _, _, cx| {
                                        this.bill_menu(Menu::CatMove(true), cx)
                                    }))
                                })
                                .test_support(),
                        )
                        .when(menu_ouvert, |d| d.child(menu_dossiers(c, true, t, cx))),
                ),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(label("Vendue"))
                .child(div().flex().child(seg)),
        )
        .child(
            div()
                .flex()
                .gap(px(8.))
                .child(div().flex_1().min_w_0().child(champ(
                    "Prix jour HT",
                    "day",
                    money(a.day),
                    "—",
                    true,
                )))
                .child(div().flex_1().min_w_0().child(champ(
                    "Prix heure HT",
                    "hour",
                    money(a.hour),
                    "—",
                    true,
                )))
                .when(a.unit == Unit::Flat, |d| {
                    d.child(div().flex_1().min_w_0().child(champ(
                        "Forfait HT",
                        "flat",
                        money(a.flat),
                        "—",
                        true,
                    )))
                }),
        )
        .when(admin, |d| {
            d.child(
                div()
                    .flex()
                    .gap(px(8.))
                    .items_end()
                    .child(div().flex_1().min_w_0().child(champ(
                        "Coût par unité",
                        "cout",
                        money(f.cout),
                        "—",
                        true,
                    )))
                    .child(
                        div()
                            .id("cat-marge")
                            .flex_1()
                            .h(CONTROL_SM)
                            .flex()
                            .items_center()
                            .justify_end()
                            .gap(px(6.))
                            .text_color(match mg {
                                Some(m) if m < 0 => t.danger_text,
                                Some(_) => t.success_text,
                                None => t.text_faint,
                            })
                            .tooltip(tip("Prix moins coût, sur le prix"))
                            .child(
                                div()
                                    .text_size(TEXT_XS)
                                    .text_color(t.text_faint)
                                    .child("Marge"),
                            )
                            .child(match (prix, f.cout, mg) {
                                (Some(p), Some(cc), Some(m)) => {
                                    format!("{} · {m} %", b::whole(p - cc, &cur))
                                }
                                _ => "—".into(),
                            }),
                    ),
            )
        })
        .child(champ(
            "Section du devis",
            "section",
            a.section.clone(),
            "Titre de section",
            false,
        ))
        .child(champ(
            "Texte sur le devis",
            "texte",
            f.texte.clone(),
            "Repris sous la ligne",
            false,
        ))
        .child(
            div()
                .id("cat-marques")
                .flex()
                .flex_col()
                .gap(px(6.))
                .child(label("Marques"))
                .tooltip(tip("Aucune cochée : proposée pour toutes les marques"))
                .child(marques),
        )
        .child(
            div()
                .pt(px(8.))
                .border_t_1()
                .border_color(t.line)
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(
                    div()
                        .id("cat-hist-titre")
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .child(icon("clock", 12., t.text_faint))
                        .child(label("Historique des prix"))
                        .tooltip(tip(
                            "Un devis garde le prix du jour où la ligne a été ajoutée",
                        )),
                )
                .child(hist),
        )
        .when(admin, |d| {
            let id1 = id.clone();
            let id2 = id.clone();
            d.child(
                div()
                    .flex()
                    .gap(px(8.))
                    .child(
                        button("cat-dupliquer", t, BtnKind::Default, true)
                            .child(icon("copy", 14., t.text_muted))
                            .child("Dupliquer")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.cat_dupliquer(id1.clone(), cx)
                            }))
                            .test_support(),
                    )
                    .child(
                        button("cat-archiver-une", t, BtnKind::Default, true)
                            .child(icon("archive", 14., t.text_muted))
                            .child(if archivee { "Restaurer" } else { "Archiver" })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.cat_archiver(vec![id2.clone()], !archivee, cx)
                            }))
                            .test_support(),
                    ),
            )
        })
}

impl CleisApp {
    pub fn cat_nouvelle_activite(&mut self, cx: &mut Context<Self>) {
        let id = uid();
        let id2 = id.clone();
        self.billing_do(cx, move |s| {
            let dossier = s.billing.ui.cat_choix.clone().filter(|d| d != ARCHIVES);
            let mut r = b::rates(s);
            r.activities.push(Activity {
                id: id.clone(),
                name: "Nouvelle activité".into(),
                unit: Unit::Day,
                ..Default::default()
            });
            let mut c = k::catalogue(s);
            c.fiche_mut(&id).dossier = dossier;
            b::save_all(
                s,
                |s, ws| {
                    ws.push(b::was::<cleis_core::billing::Rates>(s, "main", r.space));
                    b::write(s, r)?;
                    ws.push(b::was::<Catalogue>(s, "main", c.space));
                    b::write(s, c)
                },
                "Nouvelle activité",
            )
        });
        if let Some(s) = self.session() {
            s.billing.ui.cat_fiche = Some(id2);
        }
        cx.notify();
    }

    pub fn cat_nouveau_dossier(&mut self, parent: Option<String>, cx: &mut Context<Self>) {
        let id = uid();
        let id2 = id.clone();
        self.billing_do(cx, move |s| {
            let mut c = k::catalogue(s);
            c.dossiers.push(DossierCat {
                id,
                nom: if parent.is_some() {
                    "Nouveau sous-dossier"
                } else {
                    "Nouveau dossier"
                }
                .into(),
                parent,
            });
            k::enregistrer(s, c, "Nouveau dossier")
        });
        if let Some(s) = self.session() {
            s.billing.ui.cat_choix = Some(id2);
            s.billing.ui.cat_sel.clear();
        }
        self.bill_go(View::Rates, cx);
    }

    /// Supprime un dossier : ses activités et sous-dossiers remontent d'un niveau.
    pub fn cat_supprimer_dossier(&mut self, id: String, cx: &mut Context<Self>) {
        let mut parent = None;
        self.billing_do(cx, |s| {
            let mut c = k::catalogue(s);
            let Some(d) = c.dossier(&id).cloned() else {
                return Ok(());
            };
            parent = d.parent.clone();
            for x in c
                .dossiers
                .iter_mut()
                .filter(|x| x.parent.as_deref() == Some(id.as_str()))
            {
                x.parent = d.parent.clone();
            }
            for f in c
                .fiches
                .iter_mut()
                .filter(|f| f.dossier.as_deref() == Some(id.as_str()))
            {
                f.dossier = d.parent.clone();
            }
            c.dossiers.retain(|x| x.id != id);
            k::enregistrer(s, c, &d.nom)
        });
        if let Some(s) = self.session() {
            s.billing.ui.cat_choix = parent;
        }
        cx.notify();
    }

    pub fn cat_deplacer(
        &mut self,
        ids: Vec<String>,
        dossier: Option<String>,
        cx: &mut Context<Self>,
    ) {
        self.billing_do(cx, |s| {
            let mut c = k::catalogue(s);
            for i in &ids {
                c.fiche_mut(i).dossier = dossier.clone();
            }
            s.billing.ui.menu = None;
            k::enregistrer(s, c, "Déplacement")
        });
    }

    pub fn cat_archiver(&mut self, ids: Vec<String>, archiver: bool, cx: &mut Context<Self>) {
        self.billing_do(cx, |s| {
            let mut c = k::catalogue(s);
            for i in &ids {
                c.fiche_mut(i).archivee = archiver;
            }
            s.billing.ui.cat_sel.clear();
            if s.billing
                .ui
                .cat_fiche
                .as_ref()
                .is_some_and(|f| ids.contains(f))
            {
                s.billing.ui.cat_fiche = None;
            }
            k::enregistrer(
                s,
                c,
                if archiver {
                    "Archivage"
                } else {
                    "Restauration"
                },
            )
        });
    }

    pub fn cat_ajuster(&mut self, pct: i64, cx: &mut Context<Self>) {
        self.billing_do(cx, |s| {
            let ids = s.billing.ui.cat_sel.clone();
            s.billing.ui.menu = None;
            if ids.is_empty() || pct == 0 {
                return Ok(());
            }
            k::ajuster(s, &ids, pct)
        });
        if let Some(s) = self.session() {
            s.billing.ui.refresh_boxes();
        }
    }

    pub fn cat_unite(&mut self, id: String, u: Unit, cx: &mut Context<Self>) {
        self.billing_do(cx, |s| {
            let mut r = b::rates(s);
            let Some(a) = r.activities.iter_mut().find(|a| a.id == id) else {
                return Ok(());
            };
            if a.unit == u {
                return Ok(());
            }
            a.unit = u;
            if u == Unit::Flat && a.flat.is_none() {
                a.flat = a.day;
            }
            let n = a.name.clone();
            b::save(s, r, &n)
        });
    }

    pub fn cat_marque(&mut self, id: String, nom: String, cx: &mut Context<Self>) {
        self.billing_do(cx, |s| {
            let mut c = k::catalogue(s);
            let f = c.fiche_mut(&id);
            match f.marques.iter().position(|m| *m == nom) {
                Some(i) => {
                    f.marques.remove(i);
                }
                None => f.marques.push(nom.clone()),
            }
            k::enregistrer(s, c, &nom)
        });
    }

    pub fn cat_dupliquer(&mut self, id: String, cx: &mut Context<Self>) {
        let neuf = uid();
        let neuf2 = neuf.clone();
        self.billing_do(cx, |s| {
            let mut r = b::rates(s);
            let Some(a) = r.activities.iter().find(|a| a.id == id).cloned() else {
                return Ok(());
            };
            r.activities.push(Activity {
                id: neuf.clone(),
                name: format!("{} (copie)", a.name),
                ..a
            });
            let mut c = k::catalogue(s);
            let mut f = c.fiche(&id).cloned().unwrap_or_default();
            f.id = neuf.clone();
            f.historique.clear();
            f.archivee = false;
            if !f.code.is_empty() {
                f.code.push_str("-2");
            }
            c.fiches.push(f);
            b::save_all(
                s,
                |s, ws| {
                    ws.push(b::was::<cleis_core::billing::Rates>(s, "main", r.space));
                    b::write(s, r)?;
                    ws.push(b::was::<Catalogue>(s, "main", c.space));
                    b::write(s, c)
                },
                "Copie d'une activité",
            )
        });
        if let Some(s) = self.session() {
            s.billing.ui.cat_fiche = Some(neuf2);
        }
        cx.notify();
    }
}
