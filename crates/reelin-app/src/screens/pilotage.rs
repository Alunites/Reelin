//! Pilotage (D-40, D-41, maquette validée le 13/12/2026) : exercice et quadrimestres, chiffre
//! d'affaires facturé, en cours et probable, par marque, objectifs.

use crate::app::{Onglet, ReelinApp};
use crate::kit::{self, clic};
use crate::pilotage::{Chiffres, Exercice, calculer, nom_mois, periode};
use gpui_kit::prelude::*;
use gpui_kit::{Context, Div, Hsla, SharedString, Window, div, px};
use reelin_socle::screens::billing::{Bought, Liste, View};
use reelin_socle::theme::*;
use reelin_socle::ui::{self, W_MEDIUM, W_STRONG};

/// « 152,6 k€ ».
fn keur(c: i64) -> String {
    let k = c as f64 / 100_000.;
    let s = format!("{k:.1}").replace('.', ",");
    format!("{} k€", s.trim_end_matches(",0"))
}

fn eur(c: i64) -> String {
    reelin_socle::billing::whole(c, "EUR")
}

pub fn render(
    app: &mut ReelinApp,
    t: &Tokens,
    _window: &mut Window,
    cx: &mut Context<ReelinApp>,
) -> Div {
    let jour = reelin_socle::screens::commun::today();
    let p = app.pilotage_periode;
    let (c, droit) = match app.cleis.as_ref().map(|c| &c.read(cx).phase) {
        Some(reelin_socle::app::Phase::Main(s)) => (
            calculer(s, &app.base, jour, p),
            reelin_socle::billing::is_admin(s),
        ),
        _ => (Chiffres::default(), false),
    };
    let ex = c
        .exercice
        .unwrap_or_else(|| Exercice::de(jour, app.base.reglages.debut_exercice));
    let per = periode(p);
    let n1 = app.pilotage_n1;

    // Colonne de gauche.
    let mut side = kit::sidebar(t)
        .child(clic(
            kit::side_item(
                "pl-vue",
                t,
                "Vue d'ensemble",
                None,
                None,
                !app.exports.ouvert,
            ),
            cx,
            |this, _, _| this.exports.ouvert = false,
        ))
        .child(clic(
            kit::side_item("pl-marges", t, "Marges par dossier", None, None, false),
            cx,
            |this, _, cx| this.voir_liste(View::Projects(Default::default()), cx),
        ))
        .child(clic(
            kit::side_item("pl-exports", t, "Exports", None, None, app.exports.ouvert),
            cx,
            |this, _, _| this.exports.ouvert = true,
        ));
    if droit {
        side = side
            .child(kit::side_title(t, "Trésorerie"))
            .child(clic(
                kit::side_item(
                    "pl-encaisser",
                    t,
                    "À encaisser",
                    Some(keur(c.a_encaisser)),
                    None,
                    false,
                ),
                cx,
                |this, _, cx| this.voir_liste_filtree(View::Invoices, Liste::AEncaisser, None, cx),
            ))
            .child(clic(
                kit::side_item("pl-payer", t, "À payer", Some(keur(c.a_payer)), None, false),
                cx,
                |this, _, cx| {
                    this.voir_liste_filtree(
                        View::Purchases,
                        Liste::Tout,
                        Some(Bought::Approved),
                        cx,
                    )
                },
            ))
            .child(
                kit::side_item("pl-rappro", t, "Rapprochements", None, None, false)
                    .opacity(0.5)
                    .tooltip(ui::tip("Fonction prévue : relevés bancaires et factures")),
            );
    }
    side = side.child(div().flex_1()).child(
        clic(
            kit::side_item("pl-exercice", t, "Exercice et objectifs", None, None, false).tooltip(
                ui::tip("Début d'exercice et objectifs par quadrimestre (administrateurs)"),
            ),
            cx,
            |this, window, cx| this.dialogue_reglages(window, cx),
        )
        .when(!droit, |d| d.opacity(0.5)),
    );

    if app.exports.ouvert {
        return div()
            .size_full()
            .flex()
            .child(side)
            .child(super::exports::centre(app, t, cx));
    }

    // En-tête : exercice, période, comparaison.
    let mut choix = div()
        .flex()
        .gap(px(2.))
        .p(px(2.))
        .bg(t.bg)
        .border_1()
        .border_color(t.line_strong)
        .rounded(RADIUS_MD);
    for (i, nom) in ["Exercice", "Q1", "Q2", "Q3"].into_iter().enumerate() {
        let i = i as u8;
        let (de, a) = periode(i);
        let aide = format!(
            "{} à {}",
            nom_mois(((ex.mois - 1 + de as u32) % 12) + 1),
            nom_mois(((ex.mois - 1 + a as u32 - 1) % 12) + 1)
        );
        let on = p == i;
        choix = choix.child(clic(
            div()
                .id(SharedString::from(format!("pl-per-{i}")))
                .h(px(22.))
                .px(px(12.))
                .flex()
                .items_center()
                .rounded(RADIUS_SM)
                .text_color(if on { t.text } else { t.text_muted })
                .when(on, |d| d.bg(t.surface_active))
                .tooltip(ui::tip(aide))
                .child(nom),
            cx,
            move |this, _, _| this.pilotage_periode = i,
        ));
    }
    let tete = div()
        .flex()
        .items_center()
        .gap(px(12.))
        .child(kit::heading(t, format!("Exercice {}", ex.nom())))
        .child(kit::faint(
            t,
            format!(
                "1er {} {} au {}",
                nom_mois(ex.mois),
                ex.annee,
                reelin_socle::billing::short_day(ex.fin())
            ),
        ))
        .child(div().flex_1())
        .child(div().flex().child(choix))
        .child(clic(
            crate::app::bouton(
                "pl-n1",
                t,
                if n1 {
                    ui::BtnKind::Primary
                } else {
                    ui::BtnKind::Default
                },
                "Comparer à N-1",
            ),
            cx,
            |this, _, _| this.pilotage_n1 = !this.pilotage_n1,
        ));

    // Indicateurs.
    let f = Chiffres::somme(&c.facture, per);
    let e = Chiffres::somme(&c.en_cours, per);
    let pr = Chiffres::somme(&c.probable, per);
    let f1 = Chiffres::somme(&c.facture_n1, per);
    let objectif: Option<i64> = {
        let qs: Vec<usize> = match p {
            0 => vec![1, 2, 3],
            q => vec![q as usize],
        };
        let v: Vec<i64> = qs
            .iter()
            .filter_map(|q| app.base.reglages.objectifs.get(&ex.cle(*q)).copied())
            .collect();
        (!v.is_empty()).then(|| v.iter().sum())
    };
    let evol = if f1 > 0 {
        let d = (f - f1) * 100 / f1;
        format!(
            "N-1 : {} · {}{d} %",
            keur(f1),
            if d >= 0 { "+" } else { "" }
        )
    } else {
        "N-1 : aucun".to_owned()
    };
    let mut kpis: Vec<(&str, String, String, Hsla, &str)> = vec![
        (
            "Facturé",
            keur(f),
            if n1 {
                evol
            } else {
                "HT, sur la période".into()
            },
            t.text,
            "Factures émises, avoirs déduits",
        ),
        (
            "En cours",
            keur(e),
            "Devis signés à facturer".into(),
            t.text,
            "Signé, pas encore facturé",
        ),
        (
            "Prévisionnel",
            keur(f + e + pr),
            match objectif {
                Some(o) => format!(
                    "Objectif {} · {} %",
                    keur(o),
                    if o > 0 { (f + e + pr) * 100 / o } else { 0 }
                ),
                None => "Pas d'objectif fixé".into(),
            },
            t.text,
            "Facturé, en cours et probable (devis envoyés × probabilité)",
        ),
        (
            "Marge réelle",
            c.marge_reelle.map(keur).unwrap_or_else(|| "—".into()),
            "Dossiers soldés".into(),
            t.success_text,
            "Le facturé moins les achats et le temps interne, des dossiers entièrement facturés",
        ),
    ];
    if droit {
        kpis.push((
            "À encaisser",
            keur(c.a_encaisser),
            if c.en_retard > 0 {
                format!("dont {} en retard", eur(c.en_retard))
            } else {
                "Rien en retard".into()
            },
            if c.en_retard > 0 {
                t.warning_text
            } else {
                t.text
            },
            "Visible avec le droit Facturation",
        ));
        kpis.push((
            "À payer",
            keur(c.a_payer),
            if c.nb_a_payer > 1 {
                format!("{} factures fournisseurs", c.nb_a_payer)
            } else {
                format!("{} facture fournisseur", c.nb_a_payer)
            },
            t.text,
            "Visible avec le droit Facturation",
        ));
    }
    let mut cartes = div().flex().gap(px(10.));
    for (i, (nom, v, sous, couleur, aide)) in kpis.into_iter().enumerate() {
        cartes = cartes.child(
            div()
                .id(SharedString::from(format!("pl-kpi-{i}")))
                .flex_1()
                .min_w_0()
                .p(px(12.))
                .flex()
                .flex_col()
                .gap(px(4.))
                .rounded(RADIUS_LG)
                .border_1()
                .border_color(t.line)
                .bg(t.surface_raised)
                .tooltip(ui::tip(aide))
                .child(
                    div()
                        .text_size(TEXT_XS)
                        .font_weight(W_MEDIUM)
                        .text_color(t.text_muted)
                        .child(nom),
                )
                .child(
                    div()
                        .text_size(TEXT_XL)
                        .font_weight(W_STRONG)
                        .text_color(couleur)
                        .child(v),
                )
                .child(
                    div()
                        .text_size(TEXT_XS)
                        .text_color(t.text_faint)
                        .truncate()
                        .child(sous),
                ),
        );
    }

    // Graphique mois par mois.
    let haut = 200.;
    let max = (0..12)
        .map(|m| {
            (c.facture[m] + c.en_cours[m] + c.probable[m]).max(if n1 { c.facture_n1[m] } else { 0 })
        })
        .max()
        .unwrap_or(0)
        .max(1) as f32;
    let h = |v: i64| (v.max(0) as f32 / max * haut).max(0.);
    let ce_mois = ex.mois_de(jour);
    let mut barres = div()
        .h(px(haut))
        .flex()
        .items_end()
        .gap(px(10.))
        .border_b_1()
        .border_color(t.line_strong);
    let mut noms = div().flex().gap(px(10.));
    for m in 0..12usize {
        let dans = m >= per.0 && m < per.1;
        let mois = ((ex.mois - 1 + m as u32) % 12) + 1;
        let aide = format!(
            "{} : facturé {}, en cours {}, probable {}{}",
            nom_mois(mois),
            eur(c.facture[m]),
            eur(c.en_cours[m]),
            eur(c.probable[m]),
            if n1 {
                format!(" · N-1 {}", eur(c.facture_n1[m]))
            } else {
                String::new()
            }
        );
        let pile = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .justify_end()
            .child(
                div()
                    .h(px(h(c.probable[m])))
                    .border_1()
                    .border_dashed()
                    .border_color(t.accent_text)
                    .rounded_t(px(3.)),
            )
            .child(div().h(px(h(c.en_cours[m]))).bg(t.accent_soft))
            .child(div().h(px(h(c.facture[m]))).bg(t.primary));
        barres = barres.child(
            div()
                .id(SharedString::from(format!("pl-mois-{m}")))
                .flex_1()
                .h_full()
                .flex()
                .items_end()
                .gap(px(2.))
                .when(!dans, |d| d.opacity(0.3))
                .tooltip(ui::tip(aide))
                .child(pile)
                .when(n1, |d| {
                    d.child(
                        div()
                            .w(px(4.))
                            .h(px(h(c.facture_n1[m])))
                            .bg(t.text_faint)
                            .rounded_t(px(2.)),
                    )
                }),
        );
        noms = noms.child(
            div()
                .flex_1()
                .text_size(TEXT_XS)
                .text_color(if ce_mois == Some(m) {
                    t.text
                } else {
                    t.text_faint
                })
                .flex()
                .justify_center()
                .child(nom_mois(mois)),
        );
    }
    let legende = |couleur: Div, nom: &str| {
        div()
            .flex()
            .items_center()
            .gap(px(6.))
            .text_size(TEXT_XS)
            .text_color(t.text_muted)
            .child(couleur.size(px(10.)).rounded(px(2.)))
            .child(nom.to_owned())
    };
    let graphique = div()
        .flex_1()
        .min_w_0()
        .p(px(16.))
        .flex()
        .flex_col()
        .gap(px(12.))
        .rounded(RADIUS_LG)
        .border_1()
        .border_color(t.line)
        .bg(t.surface_raised)
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(14.))
                .child(
                    div()
                        .flex_1()
                        .text_size(TEXT_LG)
                        .font_weight(W_MEDIUM)
                        .child("Chiffre d'affaires et prévisionnel"),
                )
                .child(legende(div().bg(t.primary), "Facturé"))
                .child(legende(div().bg(t.accent_soft), "En cours"))
                .child(legende(
                    div().border_1().border_dashed().border_color(t.accent_text),
                    "Probable",
                ))
                .when(n1, |d| {
                    d.child(legende(div().bg(t.text_faint), "Facturé N-1"))
                }),
        )
        .child(barres)
        .child(noms);

    // Par marque.
    let total: i64 = c.marques.iter().map(|m| m.ca).sum();
    let plus = c.marques.first().map(|m| m.ca).unwrap_or(1).max(1);
    let mut marques = div()
        .w(px(320.))
        .flex_none()
        .p(px(16.))
        .flex()
        .flex_col()
        .gap(px(12.))
        .rounded(RADIUS_LG)
        .border_1()
        .border_color(t.line)
        .bg(t.surface_raised)
        .child(
            div()
                .text_size(TEXT_LG)
                .font_weight(W_MEDIUM)
                .child("Par marque"),
        );
    if c.marques.is_empty() {
        marques = marques.child(kit::faint(t, "Rien sur la période"));
    }
    for m in &c.marques {
        let col = kit::brand_color(t, &m.couleur);
        let part = if total > 0 { m.ca * 100 / total } else { 0 };
        marques = marques.child(
            div()
                .flex()
                .flex_col()
                .gap(px(6.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(div().size(px(8.)).rounded(px(4.)).bg(col))
                        .child(div().flex_1().font_weight(W_MEDIUM).child(m.nom.clone()))
                        .child(eur(m.ca))
                        .child(
                            div()
                                .w(px(36.))
                                .flex()
                                .justify_end()
                                .text_size(TEXT_XS)
                                .text_color(t.text_faint)
                                .child(format!("{part} %")),
                        ),
                )
                .child(
                    div().h(px(4.)).rounded(px(2.)).bg(t.bg).child(
                        div()
                            .h(px(4.))
                            .rounded(px(2.))
                            .bg(col)
                            .w(gpui_kit::relative(m.ca.max(0) as f32 / plus as f32)),
                    ),
                ),
        );
    }

    // Quadrimestres et objectifs.
    let cols = [
        None,
        Some(110.),
        Some(110.),
        Some(120.),
        Some(110.),
        Some(130.),
    ];
    let cell = |w: Option<f32>, el: Div, droite: bool| {
        let d = match w {
            Some(w) => div().w(px(w)).flex_none(),
            None => div().flex_1().min_w_0(),
        };
        d.flex().when(droite, |d| d.justify_end()).child(el)
    };
    let mut table = div()
        .p(px(12.))
        .px(px(16.))
        .rounded(RADIUS_LG)
        .border_1()
        .border_color(t.line)
        .bg(t.surface_raised)
        .flex()
        .flex_col();
    let mut ent = div()
        .h(px(30.))
        .flex()
        .items_center()
        .text_size(TEXT_XS)
        .text_color(t.text_muted)
        .font_weight(W_MEDIUM)
        .border_b_1()
        .border_color(t.line);
    for (i, n) in [
        "Quadrimestre",
        "Objectif",
        "Facturé",
        "En cours",
        "Probable",
        "Écart à l'objectif",
    ]
    .into_iter()
    .enumerate()
    {
        ent = ent.child(cell(cols[i], div().child(n), i > 0));
    }
    table = table.child(ent);
    for q in 1..=3usize {
        let (de, a) = periode(q as u8);
        let (fq, eq, pq) = (
            Chiffres::somme(&c.facture, (de, a)),
            Chiffres::somme(&c.en_cours, (de, a)),
            Chiffres::somme(&c.probable, (de, a)),
        );
        let obj = app.base.reglages.objectifs.get(&ex.cle(q)).copied();
        let ecart = obj.map(|o| fq + eq + pq - o);
        let nom = format!(
            "Q{q} · {} à {}",
            nom_mois(((ex.mois - 1 + de as u32) % 12) + 1),
            nom_mois(((ex.mois - 1 + a as u32 - 1) % 12) + 1)
        );
        table = table.child(
            div()
                .h(px(32.))
                .flex()
                .items_center()
                .border_b_1()
                .border_color(t.line)
                .child(cell(cols[0], div().font_weight(W_MEDIUM).child(nom), false))
                .child(cell(
                    cols[1],
                    div()
                        .text_color(t.text_muted)
                        .child(obj.map(eur).unwrap_or_else(|| "—".into())),
                    true,
                ))
                .child(cell(cols[2], div().child(eur(fq)), true))
                .child(cell(cols[3], div().child(eur(eq)), true))
                .child(cell(
                    cols[4],
                    div().text_color(t.text_muted).child(eur(pq)),
                    true,
                ))
                .child(cell(
                    cols[5],
                    div()
                        .text_color(match ecart {
                            Some(x) if x >= 0 => t.success_text,
                            Some(_) => t.warning_text,
                            None => t.text_faint,
                        })
                        .child(match ecart {
                            Some(x) => format!("{}{}", if x > 0 { "+" } else { "" }, eur(x)),
                            None => "—".into(),
                        }),
                    true,
                )),
        );
    }

    let prospection = app.ouvert(Onglet::Prospection, cx).then(|| {
        let (m0, m1) = per;
        let de = ex.jour_du_mois(m0 as u32);
        let a = ex.jour_du_mois(m1 as u32) - 1;
        let devis = app
            .session(cx)
            .map(reelin_socle::billing::quotes)
            .unwrap_or_default();
        parcours(&reelin_core::parcours::calculer(&app.base, devis, de, a), t)
    });

    div().size_full().flex().child(side).child(
        div()
            .id("pilotage")
            .flex_1()
            .min_w_0()
            .overflow_y_scroll()
            .p(px(20.))
            .px(px(24.))
            .flex()
            .flex_col()
            .gap(px(14.))
            .child(tete)
            .child(cartes)
            .child(div().flex().gap(px(12.)).child(graphique).child(marques))
            .child(table)
            .children(prospection),
    )
}

/// Ce que devient la prospection sur la période (T1, T2) : l'ensemble, jamais une personne.
fn parcours(p: &reelin_core::parcours::Parcours, t: &Tokens) -> Div {
    use reelin_core::parcours::ETAPES;
    let bloc = |titre: &'static str| {
        div()
            .p(px(16.))
            .flex()
            .flex_col()
            .gap(px(10.))
            .rounded(RADIUS_LG)
            .border_1()
            .border_color(t.line)
            .bg(t.surface_raised)
            .child(div().text_size(TEXT_LG).font_weight(W_MEDIUM).child(titre))
    };
    let barre = |nom: SharedString, part: usize, valeur: String| {
        div()
            .flex()
            .items_center()
            .gap(px(10.))
            .child(div().w(px(130.)).flex_none().truncate().child(nom))
            .child(
                div()
                    .flex_1()
                    .h(px(8.))
                    .rounded_full()
                    .bg(t.surface_active)
                    .child(
                        div()
                            .h_full()
                            .rounded_full()
                            .bg(t.primary)
                            .w(gpui_kit::relative(part.min(100) as f32 / 100.)),
                    ),
            )
            .child(
                div()
                    .w(px(90.))
                    .flex_none()
                    .flex()
                    .justify_end()
                    .text_size(TEXT_SM)
                    .text_color(t.text_muted)
                    .child(valeur),
            )
    };
    let mut gauche = bloc("De la prise de contact à la signature")
        .flex_1()
        .min_w_0();
    if p.etapes[0] == 0 {
        gauche = gauche.child(kit::faint(t, "Aucune prise de contact sur la période"));
    } else {
        for (i, nom) in ETAPES.into_iter().enumerate() {
            let part = p.part(i, 0).unwrap_or(0);
            let v = if i == 0 {
                p.etapes[0].to_string()
            } else {
                format!("{} · {part} %", p.etapes[i])
            };
            gauche = gauche.child(barre(nom.into(), part, v));
        }
    }
    let mut droite = bloc("Devis décidés").w(px(320.)).flex_none();
    droite = match p.signature() {
        Some(s) => droite
            .child(
                div()
                    .flex()
                    .items_end()
                    .gap(px(8.))
                    .child(
                        div()
                            .text_size(px(24.))
                            .font_weight(W_STRONG)
                            .child(format!("{s} %")),
                    )
                    .child(kit::faint(
                        t,
                        format!("signés, {} sur {}", p.signes, p.decides),
                    )),
            )
            .child(kit::faint(
                t,
                format!("{} signés sur {}", eur(p.signes_ht), eur(p.decides_ht)),
            )),
        None => droite.child(kit::faint(t, "Aucun devis signé ou refusé sur la période")),
    };
    let total: usize = p.motifs.iter().map(|m| m.1).sum();
    if total > 0 {
        droite = droite.child(kit::label(t, "Pourquoi une affaire s'arrête"));
        for (nom, n) in p.motifs.iter().take(6) {
            let part = (n * 100).checked_div(total).unwrap_or(0);
            droite = droite.child(barre(nom.clone().into(), part, n.to_string()));
        }
    }
    div().flex().gap(px(12.)).child(gauche).child(droite)
}

impl ReelinApp {
    /// Droit Facturation dans la session Cleis (administrateur de l'espace Facturation).
    pub fn facturation_admin(&self, cx: &Context<Self>) -> bool {
        match self.cleis.as_ref().map(|c| &c.read(cx).phase) {
            Some(reelin_socle::app::Phase::Main(s)) => reelin_socle::billing::is_admin(s),
            _ => false,
        }
    }

    /// Une liste filtrée de Dossiers (depuis le Pilotage).
    pub fn voir_liste_filtree(
        &mut self,
        v: View,
        l: Liste,
        bt: Option<Bought>,
        cx: &mut Context<Self>,
    ) {
        self.voir_liste(v, cx);
        if let Some(c) = &self.cleis {
            c.update(cx, |a, _| {
                if let Some(s) = a.session() {
                    s.billing.ui.liste = l;
                    if let Some(bt) = bt {
                        s.billing.ui.bought = bt;
                    }
                }
            });
        }
        self.onglet = Onglet::Dossiers;
    }
}
