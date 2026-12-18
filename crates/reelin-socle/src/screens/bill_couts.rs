//! Reelin : Coût des personnes (décision privée D-50, maquette du 14/12/2026).
//!
//! Les personnes de la facturation (nom, métiers), leur statut, leur base et le coût par jour
//! qui en découle ; les métiers et leur coût de référence ; les coefficients employeur.

use super::billing::*;
use crate::app::{CleisApp, Session};
use crate::billing as b;
use crate::catalogue as k;
use crate::couts::{self as c, Statut};
use crate::theme::*;
use crate::ui::*;
use gpui_kit::TestSupportExt;
use gpui_kit::prelude::*;
use gpui_kit::{Context, Div, SharedString, div, px};

/// Simulateur officiel du coût d'une embauche (service-public.fr).
const SIMULATEUR: &str = "https://entreprendre.service-public.gouv.fr/vosdroits/R43860";

fn titre(t: &Tokens, s: &'static str) -> Div {
    div()
        .text_size(TEXT_XS)
        .font_weight(W_MEDIUM)
        .text_color(t.text_faint)
        .child(s)
}

fn carte(t: &Tokens) -> Div {
    div()
        .p(px(14.))
        .rounded(RADIUS_LG)
        .border_1()
        .border_color(t.line)
        .bg(t.surface)
        .flex()
        .flex_col()
        .gap(px(8.))
}

pub fn page(s: &Session, t: &Tokens, cx: &mut Context<CleisApp>) -> Div {
    let cur = b::settings(s).currency;
    let r = b::rates(s);
    let cat = k::catalogue(s);
    let couts = c::couts(s);
    let costs = b::costs(s).filter(|_| b::sees_costs(s));
    let edit = b::is_admin(s) && b::admin_space(s).is_some();
    let choisie = s.billing.ui.cout_sel.clone();
    let money = |v: Option<i64>| v.map(|x| b::exact(x, &cur)).unwrap_or_else(|| "—".into());

    // Personnes.
    let cols = [FILL, FILL, col(170.), num(150.), num(70.), num(100.)];
    let mut personnes = div().flex().flex_col().child(head_row(
        t,
        &cols,
        &[
            "Personne",
            "Métiers",
            "Statut",
            "Base",
            "Coeff.",
            "Coût jour",
        ],
    ));
    let people = costs.as_ref().map(|c| c.people.clone()).unwrap_or_default();
    for (i, p) in people.iter().enumerate() {
        let base = couts.base(&p.id);
        let st = base
            .map(|b| b.statut)
            .unwrap_or_else(|| c::statut_de(p.kind));
        let on = choisie.as_deref() == Some(p.id.as_str());
        let metiers = p
            .activities
            .iter()
            .filter_map(|a| r.activity(a).map(|a| a.name.clone()))
            .collect::<Vec<_>>()
            .join(", ");
        let base_txt = match base.and_then(|b| b.montant) {
            Some(m) => format!("{} {}", b::exact(m, &cur), st.base()),
            None => "—".into(),
        };
        let coef = if base.and_then(|b| b.montant).is_some() {
            c::ecrire_coef(couts.coef(st))
        } else {
            "—".into()
        };
        let id = p.id.clone();
        personnes = personnes.child(
            div()
                .id(SharedString::from(format!("cout-p-{i}")))
                .h(px(36.))
                .flex()
                .items_center()
                .border_b_1()
                .border_color(t.line)
                .cursor_pointer()
                .when(on, |d| d.bg(t.accent_soft))
                .when(!on, |d| d.hover(|d| d.bg(t.surface_hover)))
                .when(edit, |d| {
                    d.on_mouse_down(
                        gpui_kit::MouseButton::Right,
                        on_right(BillTarget::Cost(i), cx),
                    )
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(s) = this.session() {
                        s.billing.ui.cout_sel = Some(id.clone());
                    }
                    cx.notify();
                }))
                .child(cell(
                    cols[0],
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .font_weight(W_MEDIUM)
                        .child(avatar(t, &crate::org::initials(&p.name), 20.))
                        .child(if p.name.is_empty() {
                            "Choisir une personne".to_owned()
                        } else {
                            p.name.clone()
                        }),
                ))
                .child(cell(cols[1], div().text_color(t.text_muted).child(metiers)))
                .child(cell(
                    cols[2],
                    chip(
                        t,
                        match st {
                            Statut::Salarie => Tone::Ok,
                            Statut::Independant => Tone::Warn,
                            _ => Tone::Set,
                        },
                        st.libelle(),
                        false,
                    ),
                ))
                .child(cell(cols[3], div().child(base_txt)))
                .child(cell(cols[4], div().text_color(t.text_muted).child(coef)))
                .child(cell(
                    cols[5],
                    div().font_weight(W_STRONG).child(money(p.per_day)),
                ))
                .test_support(),
        );
    }

    // Métiers : les activités que font ces personnes, avec leur coût de référence.
    let mcols = [FILL, num(160.), num(100.)];
    let mut metiers = div().flex().flex_col().child(head_row(
        t,
        &mcols,
        &["Métier", "Coût de référence", "Personnes"],
    ));
    for a in r.activities.iter().filter(|a| !cat.archivee(&a.id)) {
        let n = people
            .iter()
            .filter(|p| p.activities.contains(&a.id))
            .count();
        if n == 0 {
            continue;
        }
        metiers = metiers.child(
            div()
                .h(px(34.))
                .flex()
                .items_center()
                .border_b_1()
                .border_color(t.line)
                .child(cell(
                    mcols[0],
                    div().font_weight(W_MEDIUM).child(a.name.clone()),
                ))
                .child(cell(
                    mcols[1],
                    div().child(money(cat.fiche(&a.id).and_then(|f| f.cout))),
                ))
                .child(cell(
                    mcols[2],
                    div().text_color(t.text_muted).child(n.to_string()),
                )),
        );
    }

    let gauche = div()
        .flex()
        .flex_col()
        .gap(px(8.))
        .flex_1()
        .min_w_0()
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(titre(t, "Personnes"))
                .child(div().flex_1())
                .when(edit, |d| {
                    d.child(
                        button("cout-ajouter", t, BtnKind::Primary, true)
                            .child(icon("plus", 14., t.primary_ink))
                            .child("Personne")
                            .on_click(cx.listener(|this, _, _, cx| this.bill_add_cost(cx)))
                            .test_support(),
                    )
                }),
        )
        .child(personnes)
        .child(div().h(px(10.)))
        .child(
            div()
                .id("cout-metiers-titre")
                .child(titre(t, "Métiers"))
                .tooltip(tip("Coût de référence d'un métier (activité du catalogue), quand la personne n'est pas encore choisie")),
        )
        .child(metiers);

    // Droite : la personne choisie, puis les coefficients.
    let mut droite = div().w(px(320.)).flex_none().flex().flex_col().gap(px(12.));
    if let Some((i, p)) = people
        .iter()
        .enumerate()
        .find(|(_, p)| choisie.as_deref() == Some(p.id.as_str()))
    {
        let base = couts.base(&p.id);
        let st = base
            .map(|b| b.statut)
            .unwrap_or_else(|| c::statut_de(p.kind));
        let montant = base
            .and_then(|b| b.montant)
            .map(|m| b::exact(m, &cur))
            .unwrap_or_default();
        let metiers = p
            .activities
            .iter()
            .filter_map(|a| r.activity(a).map(|a| a.name.clone()))
            .collect::<Vec<_>>()
            .join(", ");
        let kb = format!("pc.{}.base", p.id);
        let km = format!("cost.{i}.activities");
        droite = droite.child(
            carte(t)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(avatar(t, &crate::org::initials(&p.name), 22.))
                        .child(div().flex_1().min_w_0().child(if edit {
                            select(format!("cout-qui-{i}"), s, t, p.name.clone(), Field::CostPerson(i), cx)
                        } else {
                            div().font_weight(W_STRONG).child(p.name.clone()).into_any_element()
                        })),
                )
                .child(titre(t, "Statut"))
                .child(if edit {
                    select(format!("cout-statut-{i}"), s, t, st.libelle().to_owned(), Field::CoutStatut(i), cx)
                } else {
                    div().child(st.libelle()).into_any_element()
                })
                .child(
                    div()
                        .id("cout-base-titre")
                        .child(titre(t, "Base"))
                        .tooltip(tip(match st {
                            Statut::Salarie => "Salaire brut annuel ; coût par jour : brut × coefficient ÷ jours travaillés",
                            Statut::Independant => "Facture HT par jour",
                            _ => "Cachet ou salaire brut ; coût : brut × coefficient du statut",
                        })),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(div().w(px(150.)).child(if edit {
                            super::bill_catalogue::a_valider_case(s, kb.clone(), field_box(s, kb, &montant, "—", t, true), t, cx)
                                .into_any_element()
                        } else {
                            div().child(montant.clone()).into_any_element()
                        }))
                        .child(div().text_color(t.text_faint).child(st.base()))
                        .child(div().flex_1())
                        .child(div().text_size(TEXT_XS).text_color(t.text_faint).child("Coût"))
                        .child(div().font_weight(W_STRONG).child(money(p.per_day))),
                )
                .child(
                    div()
                        .id("cout-metiers-p")
                        .child(titre(t, "Métiers"))
                        .tooltip(tip("Activités du catalogue, séparées par des virgules")),
                )
                .child(if edit {
                    field_box(s, km, &metiers, "Activités, par leur nom", t, false)
                } else {
                    div().child(metiers).into_any_element()
                }),
        );
    }
    let mut coefs = carte(t).child(
        div()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(
                div()
                    .flex_1()
                    .font_weight(W_STRONG)
                    .child("Coefficients employeur"),
            )
            .child(
                div()
                    .w(px(110.))
                    .text_size(TEXT_XS)
                    .text_color(t.text_faint)
                    .child("Saisi"),
            )
            .child(
                div()
                    .id("coef-paie")
                    .w(px(44.))
                    .text_size(TEXT_XS)
                    .text_color(t.text_faint)
                    .child("Paie")
                    .tooltip(tip("Coefficient mesuré dans l'export de la paie (prévu)")),
            ),
    );
    for st in Statut::TOUS {
        let kc = format!("coef.{}", st.rang());
        coefs = coefs.child(
            div()
                .min_h(px(36.))
                .flex()
                .items_center()
                .gap(px(8.))
                .border_b_1()
                .border_color(t.line)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(st.libelle())
                        .child(
                            div()
                                .text_size(TEXT_XS)
                                .text_color(t.text_faint)
                                .child(st.detail()),
                        ),
                )
                .child(div().w(px(110.)).child(if edit {
                    super::bill_catalogue::a_valider_case(
                        s,
                        kc.clone(),
                        field_box(s, kc, &c::ecrire_coef(couts.coef(st)), "×1,00", t, true),
                        t,
                        cx,
                    )
                    .into_any_element()
                } else {
                    div()
                        .child(c::ecrire_coef(couts.coef(st)))
                        .into_any_element()
                }))
                .child(div().w(px(44.)).text_color(t.text_faint).child("—")),
        );
    }
    coefs = coefs.child(
        div()
            .pt(px(4.))
            .flex()
            .items_center()
            .gap(px(6.))
            .text_size(TEXT_XS)
            .text_color(t.text_faint)
            .child(icon("clock", 12., t.text_faint))
            .child(div().flex_1().child(match couts.date() {
                Some(j) => format!(
                    "Saisis le {} · à revoir chaque 1er janvier",
                    b::short_day(j)
                ),
                None => "Valeurs proposées, à valider".to_owned(),
            }))
            .child(
                div()
                    .id("coef-simulateur")
                    .text_color(t.accent_text)
                    .cursor_pointer()
                    .child("Simulateur officiel")
                    .tooltip(tip("Coût d'une embauche, sur service-public.gouv.fr"))
                    .on_click(|_, _, cx| cx.open_url(SIMULATEUR))
                    .test_support(),
            ),
    );
    droite = droite.child(coefs);

    div()
        .size_full()
        .flex()
        .flex_col()
        .gap(px(12.))
        .p(px(16.))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .child(div().text_size(TEXT_LG).font_weight(W_STRONG).child("Coût des personnes"))
                .child(div().flex_1())
                .child(
                    div()
                        .id("cout-paie")
                        .opacity(0.5)
                        .child(
                            button("cout-importer-paie", t, BtnKind::Ghost, true)
                                .child(icon("download", 14., t.text_muted))
                                .child("Importer la paie"),
                        )
                        .tooltip(tip("Prévu : export du logiciel de paie, coût réel par personne et par dossier")),
                ),
        )
        .child(match &costs {
            None => div()
                .text_color(t.text_faint)
                .child("Réservé aux administrateurs de la facturation")
                .into_any_element(),
            Some(_) => div()
                .flex_1()
                .min_h_0()
                .flex()
                .gap(px(16.))
                .child(gauche)
                .child(droite)
                .into_any_element(),
        })
}
