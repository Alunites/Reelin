//! La semaine qui vient, en haut de Ma journée : relances, dossiers, factures à payer et
//! rendez-vous du calendrier, sur cinq jours travaillés.

use crate::app::ReelinApp;
use crate::kit::clic;
use cleis_core::PageId;
use gpui_kit::prelude::*;
use gpui_kit::{Context, Div, Hsla, SharedString, div, px};
use reelin_core::facturation::DocId;
use reelin_core::rules::{Action, a_venir, civil, jours_a_venir};
use reelin_socle::app::{Phase, Session};
use reelin_socle::billing as b;
use reelin_socle::theme::*;
use reelin_socle::ui::{W_MEDIUM, tip};

/// Lignes montrées par jour.
const LIGNES: usize = 4;

#[derive(Clone)]
enum Vers {
    Piste(String),
    Dossier(PageId),
    Achat(DocId),
    Rien,
}

struct Prevu {
    couleur: Hsla,
    texte: String,
    aide: String,
    vers: Vers,
}

fn nom_du_jour(j: i64) -> String {
    const JOURS: [&str; 7] = ["lun.", "mar.", "mer.", "jeu.", "ven.", "sam.", "dim."];
    format!("{} {}", JOURS[(j + 3).rem_euclid(7) as usize], civil(j).2)
}

/// Les rendez-vous de la personne et ses factures à payer, rangés par jour.
fn du_coffre(s: &Session, semaine: &[i64], t: &Tokens, cases: &mut [Vec<Prevu>]) {
    let moi = b::me(s);
    for (i, jour) in semaine.iter().enumerate() {
        let mut rdv: Vec<_> = s
            .travail
            .events
            .iter()
            .filter(|e| e.on(*jour) && moi.is_none_or(|m| e.involves(m)))
            .collect();
        rdv.sort_by_key(|e| e.start);
        cases[i].extend(rdv.into_iter().map(|e| {
            let heure = e
                .start
                .map(|m| format!("{} h {:02} · ", m / 60, m % 60))
                .unwrap_or_default();
            Prevu {
                couleur: t.accent_text,
                texte: format!("{heure}{}", e.title),
                aide: format!("Rendez-vous : {}", e.title),
                vers: e.page.map_or(Vers::Rien, Vers::Dossier),
            }
        }));
    }
    if !b::peut(s, reelin_core::droits::Droit::Achats) {
        return;
    }
    for p in b::purchases(s).into_iter().filter(|p| p.due()) {
        let Some(e) = p.echeance.filter(|e| *e > semaine[0]) else {
            continue;
        };
        if let Some(c) = cases.get_mut(semaine.partition_point(|j| *j < e)) {
            c.push(Prevu {
                couleur: t.warning_text,
                texte: p.supplier_name.clone(),
                aide: format!("À payer : {}", b::whole(p.excl + p.vat, "EUR")),
                vers: Vers::Achat(p.id),
            });
        }
    }
}

/// Rien quand la semaine est vide.
pub fn frise(app: &ReelinApp, t: &Tokens, cx: &mut Context<ReelinApp>) -> Option<Div> {
    let semaine = jours_a_venir(reelin_core::rules::jours(&app.aujourdhui)?, 5);
    let mut cases: Vec<Vec<Prevu>> = semaine.iter().map(|_| vec![]).collect();
    if let Some(Phase::Main(s)) = app.cleis.as_ref().map(|c| &c.read(cx).phase) {
        du_coffre(s, &semaine, t, &mut cases);
    }
    for (i, a) in a_venir(&app.base, &semaine, Some(app.base.qui())) {
        let prevu = match a {
            Action::Piste { piste, .. } => {
                let l = &app.base.pistes[&piste];
                let nom = app
                    .base
                    .personnes
                    .get(&l.personne)
                    .map(|p| p.nom_complet())
                    .unwrap_or_default();
                Prevu {
                    couleur: t.success_text,
                    aide: format!("{} : {nom}", l.action),
                    texte: nom,
                    vers: Vers::Piste(piste),
                }
            }
            Action::Dossier { dossier, .. } => {
                let d = &app.base.dossiers[&dossier];
                Prevu {
                    couleur: t.text_muted,
                    texte: format!("{} · {}", d.numero, d.titre),
                    aide: d.action.clone(),
                    vers: crate::clients::page(&dossier).map_or(Vers::Rien, Vers::Dossier),
                }
            }
        };
        cases[i].push(prevu);
    }
    if cases.iter().all(Vec::is_empty) {
        return None;
    }
    let mut rang = div()
        .mx(px(24.))
        .mb(px(16.))
        .border_1()
        .border_color(t.line)
        .rounded(RADIUS_LG)
        .overflow_hidden()
        .flex();
    for (i, (jour, case)) in semaine.iter().zip(cases).enumerate() {
        let n = case.len();
        // Aujourd'hui se lit dessous : sa colonne ne sert qu'aux rendez-vous.
        if i == 0 && n == 0 {
            continue;
        }
        let mut col = div()
            .id(SharedString::from(format!("sem-{i}")))
            .flex_1()
            .min_w_0()
            .min_h(px(92.))
            .p(px(10.))
            .flex()
            .flex_col()
            .gap(px(4.))
            .when(i > 0, |d| d.border_l_1().border_color(t.line))
            .child(
                div()
                    .text_size(TEXT_XS)
                    .font_weight(W_MEDIUM)
                    .text_color(if i == 0 { t.accent_text } else { t.text_muted })
                    .child(if i == 0 {
                        "Aujourd'hui".to_owned()
                    } else {
                        nom_du_jour(*jour)
                    }),
            );
        for (k, p) in case.into_iter().take(LIGNES).enumerate() {
            let ligne = div()
                .id(SharedString::from(format!("sem-{i}-{k}")))
                .flex()
                .items_center()
                .gap(px(6.))
                .text_size(TEXT_SM)
                .child(div().size(px(6.)).flex_none().rounded_full().bg(p.couleur))
                .child(div().min_w_0().truncate().child(p.texte))
                .tooltip(tip(p.aide));
            col = col.child(match p.vers {
                Vers::Rien => ligne.into_any_element(),
                vers => clic(
                    ligne.hover(|d| d.text_color(t.accent_text)),
                    cx,
                    move |this, window, cx| match &vers {
                        Vers::Piste(id) => {
                            this.garder_message(cx);
                            this.ouvrir_piste(id, window, cx);
                        }
                        Vers::Dossier(p) => {
                            this.voir_liste(reelin_socle::screens::billing::View::Project(*p), cx)
                        }
                        Vers::Achat(id) => this.voir_achat(*id, cx),
                        Vers::Rien => {}
                    },
                )
                .into_any_element(),
            });
        }
        if n > LIGNES {
            col = col.child(
                div()
                    .text_size(TEXT_XS)
                    .text_color(t.text_faint)
                    .child(format!("+ {}", n - LIGNES)),
            );
        }
        rang = rang.child(col);
    }
    Some(rang)
}
