//! Reelin (L-47) : un devis en brouillon se range dans un projet de son client. Celui d'un autre
//! client se choisit exprès, et changer de client détache le devis d'un projet qui n'est pas le
//! sien : jamais un devis de l'un dans le projet de l'autre par mégarde.
//!
//! Une facture garde le client de son devis ou de son projet ; une autre société la reçoit
//! seulement si on le demande (L-48).

use super::billing::{Dialog, field_box, query, row_of};
use crate::app::{Session, SocleApp};
use crate::billing::{self as b, Project, VersCleis, VersReelin};
use crate::theme::*;
use crate::ui::{icon, tip};
use cleis_core::text::fold;
use cleis_core::{ContactId, PageId};
use gpui_kit::TestSupportExt;
use gpui_kit::prelude::*;
use gpui_kit::{Context, Div, SharedString, div, px};
use reelin_core::facturation::{DocId, Invoice, InvoiceKind, Quote, QuoteStatus};

/// La même société : le même contact, ou une personne et son entreprise.
fn meme_client(s: &Session, a: ContactId, c: ContactId) -> bool {
    let societe = |id: ContactId| {
        let x = s.contacts.iter().find(|x| x.id == id)?;
        let nom = if x.company.trim().is_empty() {
            fold(&x.display_name())
        } else {
            fold(&x.company)
        };
        Some(nom.trim().to_owned()).filter(|n| !n.is_empty())
    };
    a == c || societe(a).is_some_and(|n| societe(c) == Some(n))
}

/// Ce projet est celui d'un autre client. Sans client d'un côté ou de l'autre, on ne sait pas.
pub fn d_un_autre(s: &Session, p: &Project, client: Option<ContactId>) -> bool {
    match (p.client, client) {
        (Some(a), Some(c)) => !meme_client(s, a, c),
        _ => false,
    }
}

/// Le projet du devis, s'il est celui d'un autre client.
pub fn projet_etranger(s: &Session, q: &Quote, client: Option<ContactId>) -> Option<Project> {
    let page = q.project.c()?;
    b::projects(s)
        .into_iter()
        .find(|p| p.page == page)
        .filter(|p| d_un_autre(s, p, client))
}

/// Un collègue a pu l'envoyer pendant qu'on choisissait.
fn brouillon(s: &Session, id: DocId) -> Result<Quote, String> {
    b::quote(s, id)
        .filter(|q| q.status == QuoteStatus::Draft)
        .cloned()
        .ok_or_else(|| "Ce devis n'est plus un brouillon".to_owned())
}

/// Range le devis ; sans client, il prend celui du projet.
pub fn ranger(s: &mut Session, id: DocId, page: Option<PageId>) -> Result<(), String> {
    let mut q = brouillon(s, id)?;
    q.project = page.r();
    if q.client.contact.is_none()
        && let Some(c) = b::projects(s)
            .into_iter()
            .find(|p| Some(p.page) == page)
            .and_then(|p| p.client)
    {
        super::bill_devis::poser_client(s, &mut q, Some(c));
    }
    let w = crate::trf!("Quote {}", q.number);
    b::save(s, q, &w)
}

/// Ce nouveau client n'est pas celui du projet. Reprendre le même client (ses prix, sa TVA) ne
/// défait pas un projet choisi exprès.
pub fn a_detacher(s: &Session, id: DocId, c: Option<ContactId>) -> bool {
    b::quote(s, id).is_some_and(|q| q.client.contact.c() != c && projet_etranger(s, q, c).is_some())
}

/// Change le client ; un projet qui n'est pas le sien est détaché, en une seule annulation.
pub fn changer_client(s: &mut Session, id: DocId, c: Option<ContactId>) -> Result<(), String> {
    let mut q = brouillon(s, id)?;
    if a_detacher(s, id, c) {
        q.project = None;
    }
    super::bill_devis::poser_client(s, &mut q, c);
    let w = crate::trf!("Quote {}", q.number);
    b::save(s, q, &w)
}

/// Les projets des autres clients, chacun avec le nom du sien.
pub fn corps_autre(
    s: &Session,
    id: DocId,
    choisi: Option<PageId>,
    t: &Tokens,
    cx: &mut Context<SocleApp>,
) -> Option<Div> {
    let q = b::quote(s, id)?;
    let client = q.client.contact.c();
    let mut v = b::projects(s);
    v.retain(|p| d_un_autre(s, p, client));
    v.sort_by_key(|p| std::cmp::Reverse(p.no.clone()));
    let mut liste = div().flex().flex_col();
    for p in v {
        let page = p.page;
        liste = liste.child(
            row_of(format!("autre-{page}"), t, choisi == Some(page))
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
                    this.bill_dialog(Some(Dialog::AutreProjet(id, Some(page))), cx)
                }))
                .test_support(),
        );
    }
    Some(
        div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(
                div()
                    .text_size(TEXT_SM)
                    .text_color(t.text_muted)
                    .child(format!(
                        "Le devis reste au nom de {}, mais compte dans ce projet.",
                        q.client.shown_name()
                    )),
            )
            .child(
                div()
                    .id(SharedString::from("autre-liste"))
                    .max_h(px(300.))
                    .overflow_y_scroll()
                    .child(liste),
            ),
    )
}

pub fn corps_client(s: &Session, id: DocId, c: ContactId, t: &Tokens) -> Option<Div> {
    let p = projet_etranger(s, b::quote(s, id)?, Some(c))?;
    Some(div().text_color(t.text_muted).child(format!(
        "Le projet « {} » est celui de {}. Le devis passera à {} et sortira de ce projet.",
        p.name,
        b::contact_name(s, p.client),
        b::contact_name(s, Some(c)),
    )))
}

// ------------------------------------------------------------------ le client d'une facture

/// D'où vient le client d'une facture : son devis, son projet, ou la facture qu'un avoir corrige.
pub struct Origine {
    pub client: Option<ContactId>,
    /// « Client du devis D-12 ».
    pub quoi: String,
}

pub fn origine(s: &Session, i: &Invoice) -> Option<Origine> {
    if let InvoiceKind::Credit(f) = i.kind {
        let numero = b::invoice(s, f).map(|f| f.number.clone());
        return Some(Origine {
            client: i.client.contact.c(),
            quoi: format!("Client de la facture {}", numero.unwrap_or_default()),
        });
    }
    if let Some(q) = i.quote.and_then(|q| b::quote(s, q)) {
        return Some(Origine {
            client: q.client.contact.c(),
            quoi: format!("Client du devis {}", q.number),
        });
    }
    let page = i.project.c()?;
    let p = b::projects(s).into_iter().find(|p| p.page == page)?;
    Some(Origine {
        client: Some(p.client?),
        quoi: format!("Client du projet « {} »", p.name),
    })
}

/// Le client de cette facture ne se choisit pas dans une liste (L-48).
pub fn client_verrouille(s: &Session, i: &Invoice) -> Option<Origine> {
    if i.client.shown_name().is_empty() {
        return None;
    }
    origine(s, i)
}

/// Une autre société que celle du devis ou du projet peut payer ; jamais pour un avoir.
pub fn autre_societe_possible(s: &Session, i: &Invoice) -> bool {
    !i.issued() && !i.is_credit() && client_verrouille(s, i).is_some()
}

fn facture_modifiable(s: &Session, id: DocId) -> Result<Invoice, String> {
    let i = b::invoice(s, id)
        .cloned()
        .ok_or_else(|| "Cette facture n'existe plus".to_owned())?;
    if i.issued() {
        return Err(crate::i18n::tr("An issued invoice is corrected by a credit note").to_owned());
    }
    Ok(i)
}

fn poser_client_facture(
    s: &mut Session,
    mut i: Invoice,
    c: Option<ContactId>,
) -> Result<(), String> {
    let avant = std::mem::replace(&mut i.client, b::party_of(s, c));
    if avant.contact == i.client.contact {
        i.client.person = avant.person;
        i.client.person_email = avant.person_email;
        i.client.purchase_order = avant.purchase_order;
    }
    reelin_core::devises::suivre_regime(
        &mut i.lines,
        avant.regime,
        &i.client,
        b::settings(s).charged_rate(),
    );
    let w = crate::trf!("Invoice {}", i.number);
    b::save(s, i, &w)
}

/// Le choix dans la liste : seulement une facture sans devis ni projet qui donne le client.
pub fn choisir_client(s: &mut Session, id: DocId, c: Option<ContactId>) -> Result<(), String> {
    let i = facture_modifiable(s, id)?;
    if let Some(o) = client_verrouille(s, &i) {
        return Err(format!("{} : il ne change pas ici", o.quoi));
    }
    poser_client_facture(s, i, c)
}

/// Exprès : la facture garde son devis et son projet, une autre société la reçoit.
pub fn facturer_a(s: &mut Session, id: DocId, c: ContactId) -> Result<(), String> {
    let i = facture_modifiable(s, id)?;
    if !autre_societe_possible(s, &i) {
        return Err("Le client de cette facture ne change pas".to_owned());
    }
    poser_client_facture(s, i, Some(c))
}

/// La TVA du client a changé depuis : la facture reprend celle de sa fiche.
pub fn reprendre_tva(s: &mut Session, id: DocId) -> Result<(), String> {
    let i = facture_modifiable(s, id)?;
    let c = i.client.contact.c();
    poser_client_facture(s, i, c)
}

/// Les sociétés à qui facturer : celle du devis ou du projet d'abord, puis les clients.
pub fn corps_societe(
    s: &Session,
    id: DocId,
    choisie: Option<ContactId>,
    t: &Tokens,
    cx: &mut Context<SocleApp>,
) -> Option<Div> {
    let i = b::invoice(s, id)?;
    let o = origine(s, i)?;
    let cherche = query(s, "societe", cx);
    let mut v: Vec<(ContactId, String)> = b::clients(s)
        .into_iter()
        .chain(s.contacts.iter().map(|c| c.id))
        .map(|c| (c, b::contact_name(s, Some(c))))
        .collect();
    let mut vus = std::collections::HashSet::new();
    v.retain(|(c, nom)| {
        Some(*c) != i.client.contact.c() && fold(nom).contains(&cherche) && vus.insert(*c)
    });
    v.sort_by_key(|(c, _)| Some(*c) != o.client);
    let mut liste = div().flex().flex_col();
    for (c, nom) in v {
        liste = liste.child(
            row_of(format!("societe-{c}"), t, choisie == Some(c))
                .px(px(8.))
                .gap(px(10.))
                .cursor_pointer()
                .child(div().flex_1().min_w_0().truncate().child(nom))
                .when(Some(c) == o.client, |d| {
                    d.child(div().text_color(t.text_muted).child(o.quoi.clone()))
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.bill_dialog(Some(Dialog::AutreSociete(id, Some(c))), cx)
                }))
                .test_support(),
        );
    }
    let mot = match choisie {
        Some(c) => format!(
            "La facture sera au nom de {}. Elle reste liée au même dossier.",
            b::contact_name(s, Some(c))
        ),
        None => format!(
            "Aujourd'hui au nom de {}. Qui doit la recevoir ?",
            i.client.shown_name()
        ),
    };
    Some(
        div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(div().text_size(TEXT_SM).text_color(t.text_muted).child(mot))
            .child(field_box(s, "s.societe", "", "Chercher", t, false))
            .child(
                div()
                    .id(SharedString::from("societe-liste"))
                    // Fixe : la fenêtre ne bouge pas pendant la recherche.
                    .h(px(300.))
                    .overflow_y_scroll()
                    .child(liste),
            ),
    )
}

/// Le client d'une facture liée : son nom, un cadenas, et d'où il vient.
pub fn client_fixe(s: &Session, i: &Invoice, o: &Origine, t: &Tokens) -> Div {
    let autre = o.client.is_some() && o.client != i.client.contact.c();
    div()
        .flex()
        .flex_col()
        .gap(px(2.))
        .child(
            div()
                .id("binv-client-fixe")
                .h(CONTROL_MD)
                .flex()
                .items_center()
                .gap(px(6.))
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .child(i.client.shown_name().to_owned()),
                )
                .child(icon("lock", 12., t.text_faint))
                .tooltip(tip(o.quoi.clone()))
                .test_support(),
        )
        .when(autre, |d| {
            d.child(
                div()
                    .id("binv-autre-societe")
                    .text_size(TEXT_SM)
                    .text_color(t.warning_text)
                    .child(format!("Au lieu de {}", b::contact_name(s, o.client)))
                    .tooltip(tip(o.quoi.clone()))
                    .test_support(),
            )
        })
}
