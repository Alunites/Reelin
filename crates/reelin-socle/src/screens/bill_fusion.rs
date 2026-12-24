//! Reelin (D-05) : deux dossiers créés pour la même affaire. Le doublon rejoint l'autre avec ses
//! pièces ; son numéro est retiré, jamais redonné.

use super::billing::{Dialog, row_of};
use crate::app::{Session, SocleApp};
use crate::billing::{self as b, VersReelin};
use crate::theme::*;
use cleis_core::PageId;
use gpui_kit::TestSupportExt;
use gpui_kit::prelude::*;
use gpui_kit::{Context, Div, SharedString, div, px};
use reelin_core::droits::Droit;
use reelin_core::facturation::ProjectBill;

/// Pourquoi ce dossier ne peut pas en rejoindre un autre.
pub fn empechement(s: &Session, double: PageId) -> Option<&'static str> {
    if b::invoices(s)
        .iter()
        .any(|i| i.issued() && i.project == Some(double.r()))
    {
        return Some(
            "Ce dossier a une facture émise, qui ne change plus : partez de l'autre dossier.",
        );
    }
    if !b::temps_de(s, double).is_empty() {
        return Some("Le temps de ce dossier est déjà validé : partez de l'autre dossier.");
    }
    None
}

/// `double` rejoint `garde` : devis, brouillons, achats et commandes suivent, d'un seul geste.
/// Le temps du calendrier suit tout seul (`agenda_de`).
pub fn fusionner(s: &mut Session, double: PageId, garde: PageId) -> Result<(), String> {
    b::exiger(s, &[Droit::CreerDossier])?;
    if let Some(e) = empechement(s, double) {
        return Err(e.into());
    }
    if double == garde || b::fusion_de(s, garde).is_some() {
        return Err("Choisissez un autre dossier.".into());
    }
    let numero = |s: &Session, p| {
        b::project_no(s, p)
            .map(|n| n.to_string())
            .unwrap_or_default()
    };
    let quoi = format!("Dossier {} dans {}", numero(s, double), numero(s, garde));
    let (de, vers) = (Some(double.r()), Some(garde.r()));
    let espace = b::space(s).ok_or("Pas d'espace Facturation")?;
    let devis: Vec<_> = b::quotes(s)
        .into_iter()
        .filter(|x| x.project == de)
        .cloned()
        .collect();
    let factures: Vec<_> = b::invoices(s)
        .into_iter()
        .filter(|x| x.project == de)
        .cloned()
        .collect();
    let achats: Vec<_> = b::purchases(s)
        .into_iter()
        .filter(|x| x.project == de)
        .cloned()
        .collect();
    let commandes: Vec<_> = b::commandes(s)
        .into_iter()
        .filter(|x| x.projet == de)
        .cloned()
        .collect();
    // Ce qui avait déjà rejoint le doublon le suit.
    let mut fiches: Vec<ProjectBill> = s
        .billing
        .projects
        .iter()
        .filter(|p| p.fusion == de)
        .cloned()
        .collect();
    fiches.push(
        b::project_bill(s, double)
            .cloned()
            .unwrap_or_else(|| ProjectBill {
                page: double.r(),
                space: espace.r(),
                ..Default::default()
            }),
    );
    b::save_all(
        s,
        |s, ws| {
            for mut x in devis {
                x.project = vers;
                b::also(s, ws, x)?;
            }
            for mut x in factures {
                x.project = vers;
                b::also(s, ws, x)?;
            }
            for mut x in achats {
                x.project = vers;
                b::also(s, ws, x)?;
            }
            for mut x in commandes {
                x.projet = vers;
                b::also(s, ws, x)?;
            }
            for mut x in fiches {
                x.fusion = vers;
                b::also(s, ws, x)?;
            }
            Ok(())
        },
        &quoi,
    )
}

/// Le choix du dossier gardé : ceux du même client d'abord.
pub fn corps(
    s: &Session,
    double: PageId,
    garde: Option<PageId>,
    t: &Tokens,
    cx: &mut Context<SocleApp>,
) -> Div {
    let note = |x: &'static str| div().text_size(TEXT_SM).text_color(t.text_muted).child(x);
    let d = div().flex().flex_col().gap(px(10.));
    if let Some(e) = empechement(s, double) {
        return d.child(note(e));
    }
    let mut v = b::projects(s);
    let client = v.iter().find(|p| p.page == double).and_then(|p| p.client);
    v.retain(|p| p.page != double);
    v.sort_by_key(|p| {
        (
            client.is_none() || p.client != client,
            std::cmp::Reverse(p.no.clone()),
        )
    });
    let mut liste = div().flex().flex_col();
    for p in v {
        let page = p.page;
        liste = liste.child(
            row_of(format!("fusion-{page}"), t, garde == Some(page))
                .px(px(8.))
                .gap(px(10.))
                .cursor_pointer()
                .child(div().w(px(52.)).flex_none().child(p.no.clone()))
                .child(div().flex_1().min_w_0().truncate().child(p.name.clone()))
                .child(
                    div()
                        .text_color(t.text_muted)
                        .child(b::contact_name(s, p.client)),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.bill_dialog(Some(Dialog::Fusion(double, Some(page))), cx)
                }))
                .test_support(),
        );
    }
    d.child(note(
        "Ses devis, achats, commandes et temps passent dans le dossier choisi. Son numéro est \
         retiré et ne sera jamais redonné.",
    ))
    .child(
        div()
            .id(SharedString::from("fusion-liste"))
            .max_h(px(300.))
            .overflow_y_scroll()
            .child(liste),
    )
}

impl SocleApp {
    pub fn bill_fusionner(
        &mut self,
        double: PageId,
        garde: Option<PageId>,
        cx: &mut Context<Self>,
    ) {
        if self
            .session()
            .is_some_and(|s| empechement(s, double).is_some())
        {
            return self.bill_dialog(None, cx);
        }
        let Some(garde) = garde else {
            return self.toast("Choisissez le dossier à garder", cx);
        };
        let mut fait = false;
        self.billing_do(cx, |s| {
            fusionner(s, double, garde)?;
            fait = true;
            Ok(())
        });
        if fait {
            self.bill_dialog(None, cx);
            self.bill_go(super::billing::View::Project(garde), cx);
            self.toast("Dossiers fusionnés. Ctrl+Z pour revenir", cx);
        }
    }
}
