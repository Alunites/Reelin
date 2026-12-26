//! Reelin (L-47) : un devis en brouillon se range dans un projet de son client. Celui d'un autre
//! client se choisit exprès, et changer de client détache le devis d'un projet qui n'est pas le
//! sien : jamais un devis de l'un dans le projet de l'autre par mégarde.

use super::billing::{Dialog, row_of};
use crate::app::{Session, SocleApp};
use crate::billing::{self as b, Project, VersCleis, VersReelin};
use crate::theme::*;
use cleis_core::text::fold;
use cleis_core::{ContactId, PageId};
use gpui_kit::TestSupportExt;
use gpui_kit::prelude::*;
use gpui_kit::{Context, Div, SharedString, div, px};
use reelin_core::facturation::{DocId, Quote, QuoteStatus};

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
