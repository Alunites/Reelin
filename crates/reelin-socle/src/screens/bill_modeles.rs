//! Reelin : les modèles de devis, sous-page du catalogue. Un modèle se fait d'un devis (menu
//! « … ») et sert à en commencer d'autres, aux prix du jour.

use super::billing::*;
use crate::app::{Session, SocleApp};
use crate::billing as b;
use crate::billing::VersCleis;
use crate::theme::*;
use crate::ui::*;
use gpui_kit::TestSupportExt;
use gpui_kit::prelude::*;
use gpui_kit::{Context, Div, div, px};
use reelin_core::facturation::DocId;
use reelin_core::modeles::ModeleDevis;

pub fn page(s: &Session, t: &Tokens, cx: &mut Context<SocleApp>) -> Div {
    let cur = b::settings(s).currency;
    let cols = [FILL, num(110.), num(130.), col(110.), col(200.)];
    let mut list = div().flex().flex_col().child(head_row(
        t,
        &cols,
        &["Nom", "Prestations", "Total HT", "Créé le", ""],
    ));
    let modeles = b::modeles(s);
    let vide = modeles.is_empty();
    for m in modeles {
        let (id, id2) = (m.id.clone(), m.id.clone());
        list = list.child(
            row_of(format!("mod-{id}"), t, false)
                .h(px(40.))
                .child(cell(
                    cols[0],
                    div().flex_1().child(bare_box(
                        s,
                        format!("mod.{id}.nom"),
                        &m.nom,
                        "Nom du modèle",
                        t,
                    )),
                ))
                .child(cell(cols[1], m.prestations().to_string()))
                .child(cell(cols[2], b::whole(m.totals().excl, &cur)))
                .child(cell(
                    cols[3],
                    div()
                        .text_color(t.text_muted)
                        .child(b::short_day(m.cree / 86_400)),
                ))
                .child(cell(
                    cols[4],
                    div()
                        .flex()
                        .gap(px(6.))
                        .child(
                            button(format!("mod-devis-{id}"), t, BtnKind::Default, true)
                                .child(icon("plus", 12., t.text_muted))
                                .child("Nouveau devis")
                                .tooltip(tip("Un devis à ces lignes, aux prix du catalogue"))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.bill_devis_du_modele(&id, cx)
                                }))
                                .test_support(),
                        )
                        .child(
                            icon_button(format!("mod-suppr-{id2}"), t, "trash", false)
                                .tooltip(tip("Supprimer le modèle"))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.bill_supprimer_modele(&id2, cx)
                                }))
                                .test_support(),
                        ),
                ))
                .test_support(),
        );
    }
    if vide {
        list = list.child(
            div()
                .p(px(16.))
                .text_color(t.text_faint)
                .child("Aucun modèle. Dans un devis, menu « … », Enregistrer comme modèle."),
        );
    }
    div()
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .child(toolbar(t, title(t, "Modèles de devis"), div(), cx))
        .child(crate::scroll::area(
            "bill-modeles",
            &s.scrolls,
            div()
                .id("bill-modeles")
                .flex_1()
                .overflow_y_scroll()
                .p(px(12.))
                .child(list),
            t,
            cx,
        ))
}

/// Le nom du modèle, changé dans sa case.
pub fn commit(s: &mut Session, id: &str, v: &str) -> Result<(), String> {
    let v = v.trim();
    let Some(mut m) = trouve(s, id) else {
        return Ok(());
    };
    if v.is_empty() {
        s.billing.ui.refresh_boxes();
        return Err("Un modèle garde un nom".into());
    }
    m.nom = v.to_owned();
    b::save(s, m, &format!("Modèle {v}"))
}

fn trouve(s: &Session, id: &str) -> Option<ModeleDevis> {
    b::modeles(s).into_iter().find(|m| m.id == id).cloned()
}

/// Verse un modèle dans un devis ; rend ce qu'il y a à dire des prix.
fn remplir(s: &Session, m: &ModeleDevis, q: &mut reelin_core::facturation::Quote) -> String {
    let n = m.remplir(
        q,
        &crate::catalogue::catalogue(s),
        &b::rates(s),
        b::settings(s).charged_rate(),
        || uuid::Uuid::now_v7().to_string(),
    );
    match n {
        0 => format!("Modèle « {} »", m.nom),
        1 => format!("Modèle « {} » : 1 prix mis à jour", m.nom),
        n => format!("Modèle « {} » : {n} prix mis à jour", m.nom),
    }
}

impl SocleApp {
    /// Garde un devis comme modèle, puis ouvre la liste, son nom prêt à être changé.
    pub fn bill_modele_depuis(&mut self, id: DocId, cx: &mut Context<Self>) {
        let mut fait = false;
        self.billing_do(cx, |s| {
            let Some(q) = b::quote(s, id) else {
                return Ok(());
            };
            let nom = [q.title.trim(), q.objet.trim(), q.number.trim()]
                .into_iter()
                .find(|n| !n.is_empty())
                .unwrap_or("Modèle")
                .to_owned();
            let ident = uuid::Uuid::now_v7().to_string();
            let m = ModeleDevis::du_devis(q, ident.clone(), nom.clone(), cleis_core::now());
            if m.prestations() == 0 {
                return Err("Ce devis n'a pas encore de prestation à garder".into());
            }
            s.billing.ui.focus_box = Some(format!("mod.{ident}.nom"));
            fait = true;
            b::save(s, m, &format!("Modèle {nom}"))
        });
        if fait {
            self.bill_go(View::Modeles, cx);
        }
    }

    pub fn bill_supprimer_modele(&mut self, id: &str, cx: &mut Context<Self>) {
        self.billing_do(cx, |s| {
            let Some(m) = trouve(s, id) else {
                return Ok(());
            };
            b::remove::<ModeleDevis>(s, &m.id, m.space.c(), &format!("Modèle {}", m.nom))
        });
        self.toast("Modèle supprimé ; Ctrl+Z le remet", cx);
    }

    pub fn bill_devis_du_modele(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(m) = self.session().and_then(|s| trouve(s, id)) else {
            return;
        };
        self.bill_new_quote_with(None, vec![], cx, move |app, q, cx| {
            app.bill_verser_modele(q, &m, false, cx);
            app.bill_go(View::Quote(q), cx);
        });
    }

    /// Remplit un devis encore vide. `pas` : un pas d'annulation à lui.
    fn bill_verser_modele(
        &mut self,
        devis: DocId,
        m: &ModeleDevis,
        pas: bool,
        cx: &mut Context<Self>,
    ) {
        let mut dit = None;
        self.billing_do(cx, |s| {
            let Some(mut q) = b::quote(s, devis).cloned() else {
                return Ok(());
            };
            if !q.lines.is_empty() {
                return Ok(());
            }
            dit = Some(remplir(s, m, &mut q));
            if pas {
                let quoi = format!("Devis {}", q.number);
                b::save(s, q, &quoi)
            } else {
                b::write(s, q)
            }
        });
        if let Some(d) = dit {
            self.toast(d, cx);
        }
    }

    pub fn bill_partir_du_modele(&mut self, devis: DocId, id: &str, cx: &mut Context<Self>) {
        if let Some(m) = self.session().and_then(|s| trouve(s, id)) {
            self.bill_verser_modele(devis, &m, true, cx);
        }
    }
}
