//! Reelin (S3) : le journal des modifications, celui d'un dossier (menu « ⋯ ») ou celui de
//! l'entreprise (Réglages, administrateurs). Il répond à « qu'est-ce qui a changé sur ce
//! devis ? », jamais à « qu'a fait cette personne ? » : aucun tri ni total par personne.

use crate::app::Session;
use crate::billing::{self as b, VersCleis};
use crate::theme::*;
use cleis_core::PageId;
use gpui_kit::prelude::*;
use gpui_kit::{Div, FontWeight, div, px};

use reelin_core::journal::{Geste, Trace};

const FORT: FontWeight = FontWeight::MEDIUM;

/// Les `max` dernières modifications, groupées par jour.
pub fn lignes(s: &Session, dossier: Option<PageId>, max: usize, t: &Tokens) -> Div {
    let v = b::journal(s, dossier);
    let mut out = div().flex().flex_col().gap(px(10.));
    if v.is_empty() {
        return out.child(
            div()
                .text_color(t.text_muted)
                .child("Aucune modification pour l'instant"),
        );
    }
    let mut jour = None;
    for x in v.iter().take(max) {
        let (j, h) = crate::screens::commun::jour_et_heure(x.updated);
        if jour != Some(j) {
            jour = Some(j);
            out = out.child(
                div()
                    .text_size(TEXT_SM)
                    .text_color(t.text_muted)
                    .child(super::billing::jour_fr(j)),
            );
        }
        out = out.child(trace(s, x, &h, t));
    }
    out.when(v.len() > max, |d| {
        d.child(
            div()
                .text_size(TEXT_SM)
                .text_color(t.text_faint)
                .child(format!("{} plus anciennes", v.len() - max)),
        )
    })
}

fn trace(s: &Session, x: &Trace, heure: &str, t: &Tokens) -> Div {
    let qui = x
        .par
        .map(|m| b::member(s, m.c()).0)
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| "Reelin".into());
    let geste = match x.geste {
        Geste::Cree => "ajout",
        Geste::Modifie => "",
        Geste::Efface => "effacement",
    };
    let mut d = div().flex().flex_col().gap(px(2.)).child(
        div()
            .flex()
            .gap(px(8.))
            .child(
                div()
                    .w(px(58.))
                    .flex_none()
                    .text_color(t.text_faint)
                    .child(heure.to_owned()),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .font_weight(FORT)
                    .child(x.quoi.clone()),
            )
            .when(!geste.is_empty(), |d| {
                d.child(
                    div()
                        .text_color(match x.geste {
                            Geste::Efface => t.danger_text,
                            _ => t.text_muted,
                        })
                        .child(geste),
                )
            })
            .child(div().text_color(t.text_muted).child(qui)),
    );
    for c in &x.champs {
        let texte = match c.avant.is_empty() {
            true => format!("{} : {}", c.nom, c.apres),
            false if c.apres.is_empty() => format!("{} : {} → vide", c.nom, c.avant),
            false => format!("{} : {} → {}", c.nom, c.avant, c.apres),
        };
        d = d.child(
            div()
                .pl(px(66.))
                .text_size(TEXT_SM)
                .text_color(t.text_muted)
                .child(texte),
        );
    }
    d
}
