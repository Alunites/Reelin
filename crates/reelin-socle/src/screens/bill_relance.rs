//! Relancer une facture impayée (F8) : un texte proposé et modifiable, à copier ou à ouvrir dans
//! sa messagerie. Reelin n'envoie rien lui-même ; la relance est notée à l'historique.

use super::billing::Dialog;
use crate::app::{Session, SocleApp};
use crate::billing::{self as b, VersReelin};
use crate::theme::*;
use crate::ui::*;
use gpui_kit::TestSupportExt;
use gpui_kit::component::input::Textarea;
use gpui_kit::prelude::*;
use gpui_kit::{ClipboardItem, Context, Div, SharedString, div, px};
use reelin_core::courriel;
use reelin_core::facturation::{DocId, Invoice};
use reelin_core::relance::{self, Niveau, Relance};

/// Les relances d'une facture, dans l'ordre.
pub fn de(s: &Session, id: DocId) -> Vec<&Relance> {
    let mut v: Vec<_> = b::relances(s).filter(|r| r.facture == id).collect();
    v.sort_by_key(|r| (r.jour, r.niveau));
    v
}

/// Une facture à relancer aujourd'hui.
pub struct ARelancer<'a> {
    pub facture: &'a Invoice,
    pub retard: i64,
    pub reste: i64,
    pub niveau: Niveau,
}

/// Les factures à relancer aujourd'hui, la plus en retard d'abord. Une facture contestée attend.
pub fn a_relancer(s: &Session) -> Vec<ARelancer<'_>> {
    use reelin_core::facturation::InvoiceState;
    let (avoirs, jour) = (b::avoirs(s), super::commun::today());
    let mut v: Vec<_> = b::invoices(s)
        .into_iter()
        .filter(|i| i.state() != InvoiceState::Disputed)
        .filter_map(|i| {
            let retard = avoirs.retard(i, jour)?;
            let d = relance::derniere(b::relances(s), i.id);
            relance::a_relancer(Some(retard), d, jour).then(|| ARelancer {
                facture: i,
                retard,
                reste: avoirs.reste(i),
                niveau: relance::niveau(d),
            })
        })
        .collect();
    v.sort_by_key(|x| std::cmp::Reverse(x.retard));
    v
}

/// L'objet et le texte proposés, dans la langue de la facture.
pub fn texte(s: &Session, id: DocId, n: Niveau) -> Option<(String, String)> {
    let i = b::invoice(s, id)?;
    let st = b::settings(s);
    let langue = if i.langue.is_empty() {
        st.doc_language.clone()
    } else {
        i.langue.clone()
    };
    let _langue = crate::i18n::scoped(&langue);
    let jour = super::commun::today();
    let personne = i.client.person.split(" · ").next().unwrap_or_default();
    Some(relance::texte(
        n,
        &relance::Faits {
            numero: &i.number,
            date: i.date,
            echeance: i.due,
            retard: (jour - i.due).max(0),
            reste: &crate::format::money_cents(
                b::avoirs(s).reste(i),
                &super::bill_devis::devise_de(s, id),
            ),
            entamee: i.paid() > 0,
            personne,
            emetteur: &st.legal_name,
            penalites: &b::doc_default(&st.penalties),
            anglais: langue == "en",
        },
    ))
}

pub fn corps(
    s: &Session,
    id: DocId,
    n: Niveau,
    t: &Tokens,
    cx: &mut Context<SocleApp>,
) -> Option<Div> {
    let (objet, _) = texte(s, id, n)?;
    let rang = Niveau::TOUS.iter().position(|x| *x == n).unwrap_or(0);
    let choix = Niveau::TOUS
        .into_iter()
        .map(|x| {
            seg_option(
                SharedString::from(format!("relance-{}", x as usize)),
                t,
                x == n,
            )
            .child(x.nom())
            .on_click(cx.listener(move |this, _, _, cx| {
                // Le texte du nouveau niveau remplace celui affiché.
                if let Some(s) = this.session() {
                    s.billing.ui.zone = None;
                }
                this.bill_dialog(Some(Dialog::Relance(id, x)), cx)
            }))
            .test_support()
            .into_any_element()
        })
        .collect();
    let vers = super::bill_docs::send_defaults(s, id)
        .map(|x| x.0)
        .unwrap_or_default();
    Some(
        div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(div().flex().child(slide_seg("relance", t, rang, choix)))
            .child(
                div()
                    .text_size(TEXT_SM)
                    .text_color(t.text_muted)
                    .child(if vers.is_empty() {
                        "Aucune adresse e-mail sur la facture".to_owned()
                    } else {
                        format!("À {vers}")
                    }),
            )
            .child(div().font_weight(W_MEDIUM).child(objet))
            .children(s.billing.ui.zone.as_ref().map(Textarea::new))
            .child(
                div().flex().child(
                    button("relance-copier", t, BtnKind::Default, true)
                        .child(icon("copy", 12., t.text_muted))
                        .child("Copier le texte")
                        .tooltip(tip("Copie le texte et note la relance"))
                        .on_click(
                            cx.listener(move |this, _, _, cx| this.bill_relancer(id, n, false, cx)),
                        )
                        .test_support(),
                ),
            ),
    )
}

impl SocleApp {
    /// Ouvre la relance d'une facture, au niveau qui suit la dernière.
    pub fn bill_ouvrir_relance(&mut self, id: DocId, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        s.billing.ui.zone = None;
        let n = relance::niveau(relance::derniere(b::relances(s), id));
        self.bill_dialog(Some(Dialog::Relance(id, n)), cx);
    }

    /// Donne le texte relu (à la messagerie ou au presse-papiers) et note la relance.
    pub fn bill_relancer(&mut self, id: DocId, n: Niveau, e_mail: bool, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let (Some((objet, _)), Some(zone), Some(sp)) =
            (texte(s, id, n), s.billing.ui.zone.clone(), b::space(s))
        else {
            return;
        };
        let corps = zone.read(cx).value().to_string();
        let vers = super::bill_docs::send_defaults(s, id)
            .map(|x| x.0)
            .unwrap_or_default();
        // Organisation d'essai (D-60) : aucun brouillon vers un vrai destinataire.
        let essai = s.essai;
        let quoi = format!("Relance {}", b::invoice(s, id).map_or("", |i| &i.number));
        let r = Relance {
            id: uuid::Uuid::new_v4().to_string(),
            space: sp.r(),
            facture: id,
            jour: super::commun::today(),
            niveau: n,
            par: b::me(s).r(),
            updated: 0,
        };
        if let Err(e) = b::save(s, r, &quoi) {
            return self.toast(e, cx);
        }
        s.billing.ui.dialog = None;
        s.billing.ui.zone = None;
        if e_mail && !essai {
            let (lien, long) = courriel::lien(&courriel::Brouillon {
                adresse: vers,
                objet,
                corps: corps.clone(),
            });
            if long {
                cx.write_to_clipboard(ClipboardItem::new_string(corps));
            }
            cx.open_url(&lien);
            self.toast(
                if long {
                    "Relance notée ; texte copié, à coller dans votre messagerie"
                } else {
                    "Relance notée, à envoyer depuis votre messagerie"
                },
                cx,
            );
        } else {
            cx.write_to_clipboard(ClipboardItem::new_string(corps));
            self.toast(
                if essai && e_mail {
                    "Organisation d'essai : texte copié, aucun e-mail ouvert"
                } else {
                    "Relance notée, texte copié"
                },
                cx,
            );
        }
        self.billing_saved(cx);
    }
}
