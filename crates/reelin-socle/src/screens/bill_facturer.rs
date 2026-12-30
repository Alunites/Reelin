//! Reelin (30/12/2026) : facturer un devis. Acompte, pourcentage libre, lignes choisies, solde ;
//! ce qui reste est toujours calculé sur les factures déjà faites, brouillons compris. Les règles
//! sont dans `reelin_core::facturer`.

use super::bill_devis::Choix;
use super::billing::{Dialog, View, field_box, row_of};
use crate::app::{Session, SocleApp};
use crate::billing::{self as b, VersCleis, VersReelin};
use crate::i18n::tr;
use crate::theme::*;
use crate::ui::{W_MEDIUM, tick_box, tip};
use cleis_core::PageId;
use gpui_kit::TestSupportExt;
use gpui_kit::prelude::*;
use gpui_kit::{App, Context, Div, SharedString, Window, div, px};
use reelin_core::facturation::*;
use reelin_core::facturer::{self, DELAIS, Delai, LigneAFacturer};
use std::collections::BTreeMap;

fn argent(s: &Session, q: &Quote, v: i64) -> String {
    b::exact(v, &super::bill_devis::devise_de(s, q.id))
}

/// Les devis du dossier qu'on peut encore facturer.
fn facturables(s: &Session, page: PageId) -> Vec<&Quote> {
    let v: Vec<&Quote> = b::quotes(s)
        .into_iter()
        .filter(|q| q.project == Some(page.r()))
        .collect();
    facturer::facturables(&v, &b::toutes_factures(s))
}

// ------------------------------------------------------------------ le menu

/// Ce qui se facture sur un dossier, devis par devis.
pub fn menu(s: &Session, page: PageId) -> Vec<Choix> {
    let devis = facturables(s, page);
    let plusieurs = devis.len() > 1;
    let mut v: Vec<Choix> = vec![];
    for q in devis {
        let suite = if plusieurs {
            format!(" · {}", q.number)
        } else {
            String::new()
        };
        let mut un = |k: &str, nom: String| {
            v.push((
                format!("{k}:{}", q.id),
                format!("{nom}{suite}"),
                Some("receipt"),
                false,
            ))
        };
        let factures = b::toutes_factures(s);
        if q.deposit > 0 && facturer::deja_facture(q, &factures, true) == 0 {
            un("acompte", format!("Acompte {} %", q.deposit));
        }
        un("pourcent", "Un pourcentage…".into());
        un("lignes", "Des lignes…".into());
        un(
            "solde",
            format!(
                "Solde de {}",
                argent(s, q, facturer::reste(q, &factures, true))
            ),
        );
    }
    v.push((
        "vide".into(),
        "Facture vide".to_owned(),
        Some("file"),
        false,
    ));
    v
}

impl SocleApp {
    pub fn bill_facturer_choix(&mut self, page: PageId, k: &str, cx: &mut Context<Self>) {
        let (quoi, id) = k.split_once(':').unwrap_or((k, ""));
        let id: Option<DocId> = id.parse().ok();
        match (quoi, id) {
            ("pourcent", Some(id)) => self.bill_ouvrir_facturer(Dialog::Pourcentage(id), cx),
            ("lignes", Some(id)) => self.bill_ouvrir_facturer(Dialog::ParLignes(id), cx),
            ("acompte", Some(id)) => self.billing_do(cx, |s| acompte(s, id)),
            ("solde", Some(id)) => self.billing_do(cx, |s| solde(s, id)),
            _ => self.billing_do(cx, |s| vide(s, page)),
        }
    }

    pub fn bill_ouvrir_facturer(&mut self, d: Dialog, cx: &mut Context<Self>) {
        if let Some(s) = self.session() {
            s.billing
                .ui
                .boxes
                .map
                .retain(|k, _| !k.starts_with("dlg.fac."));
        }
        self.bill_dialog(Some(d), cx);
    }

    /// « Convertir en facture » : l'acompte et le solde en brouillons ou, si une partie du devis
    /// est déjà facturée, le solde de ce qui reste.
    pub fn bill_convert(&mut self, id: DocId, cx: &mut Context<Self>) {
        self.billing_do(cx, |s| {
            let q = devis(s, id)?;
            if q.project.is_none() {
                return Err(tr("Give the quote a project first").to_owned());
            }
            let entame = facturer::deja_facture(&q, &b::toutes_factures(s), true) != 0;
            if entame || q.deposit == 0 {
                return solde(s, id);
            }
            let dep = Invoice {
                kind: InvoiceKind::Deposit(q.deposit),
                lines: lignes_acompte(&q),
                ..brouillon(s, &q)
            };
            let bal = Invoice {
                kind: InvoiceKind::Balance,
                lines: balance_after(&q, &dep.lines, tr("Less the deposit")),
                ..brouillon(s, &q)
            };
            let premier = dep.id;
            b::save_all(
                s,
                |s, ws| {
                    b::also(s, ws, dep)?;
                    b::also(s, ws, bal)
                },
                &crate::trf!("Quote {}", q.number),
            )?;
            montrer(s, premier);
            Ok(())
        });
    }
}

// ------------------------------------------------------------------ les brouillons

fn devis(s: &Session, id: DocId) -> Result<Quote, String> {
    b::quote(s, id)
        .cloned()
        .ok_or_else(|| "Ce devis n'existe plus".to_owned())
}

/// Une facture en brouillon au client et aux conditions du devis, sans ligne.
fn brouillon(s: &Session, q: &Quote) -> Invoice {
    let jour = super::commun::today();
    let mut i = Invoice {
        id: doc_id(),
        space: q.space,
        title: q.title.clone(),
        quote: Some(q.id),
        project: q.project,
        client: q.client.clone(),
        date: jour,
        operation: q.operation,
        vat_on_debits: q.vat_on_debits,
        devise: q.devise.clone(),
        cours: q.cours,
        langue: q.langue.clone(),
        created: cleis_core::now(),
        ..Default::default()
    };
    // Le délai du client peut avoir changé depuis le devis.
    i.client.delai = b::conditions(s, q.client.contact.c()).delai;
    i.due = i.echeance(&b::settings(s), jour);
    i
}

fn montrer(s: &mut Session, id: DocId) {
    s.billing.ui.view = View::Invoices;
    s.billing.ui.invoice = Some(id);
}

/// Enregistre un brouillon, s'il reste assez à facturer sur le devis, puis l'ouvre.
fn garder(s: &mut Session, q: &Quote, i: Invoice) -> Result<(), String> {
    let reste = facturer::reste(q, &b::toutes_factures(s), true);
    let demande: i64 = i.lines.iter().map(Line::amount).sum();
    if demande <= 0 || reste <= 0 {
        return Err(if reste <= 0 {
            format!("Le devis {} est déjà entièrement facturé", q.number)
        } else {
            "Rien à facturer".to_owned()
        });
    }
    // Les arrondis par taux de TVA laissent quelques centimes.
    if demande - reste >= 100 {
        return Err(format!(
            "Il ne reste que {} HT à facturer sur le devis {}",
            argent(s, q, reste),
            q.number
        ));
    }
    let id = i.id;
    b::save(s, i, tr("New invoice"))?;
    montrer(s, id);
    Ok(())
}

fn lignes_acompte(q: &Quote) -> Vec<Line> {
    deposit_lines(
        q,
        q.deposit,
        &crate::trf!("Deposit {} % — quote {}", q.deposit, q.number),
    )
}

pub fn acompte(s: &mut Session, id: DocId) -> Result<(), String> {
    let q = devis(s, id)?;
    let i = Invoice {
        kind: InvoiceKind::Deposit(q.deposit),
        lines: lignes_acompte(&q),
        ..brouillon(s, &q)
    };
    garder(s, &q, i)
}

fn solde(s: &mut Session, id: DocId) -> Result<(), String> {
    let q = devis(s, id)?;
    let factures = b::toutes_factures(s);
    let entame = facturer::deja_facture(&q, &factures, true) != 0;
    let i = Invoice {
        kind: if entame {
            InvoiceKind::Balance
        } else {
            InvoiceKind::Full
        },
        lines: balance_lines(&q, &factures, tr("Less invoiced before")),
        ..brouillon(s, &q)
    };
    garder(s, &q, i)
}

/// Une facture vide sur le dossier, à part de ses devis : le client et la devise du devis, ou le
/// client du dossier.
pub fn vide(s: &mut Session, page: PageId) -> Result<(), String> {
    let Some(sp) = b::space(s) else {
        return Ok(());
    };
    let devis: Vec<&Quote> = b::quotes(s)
        .into_iter()
        .filter(|q| q.project == Some(page.r()))
        .collect();
    let q = main_quote(&devis).cloned().unwrap_or_else(|| {
        let client = b::projects(s)
            .into_iter()
            .find(|p| p.page == page)
            .and_then(|p| p.client);
        Quote {
            space: sp.r(),
            title: b::project_name(s, Some(page)),
            project: Some(page.r()),
            client: b::party_of(s, client),
            vat_on_debits: b::settings(s).vat_on_debits,
            ..Default::default()
        }
    });
    let i = Invoice {
        quote: None,
        ..brouillon(s, &q)
    };
    let id = i.id;
    b::save(s, i, tr("New invoice"))?;
    montrer(s, id);
    Ok(())
}

// ------------------------------------------------------------------ un pourcentage

fn nombre(s: &Session, k: &str, cx: &App) -> Result<Option<u32>, String> {
    let v = s.billing.ui.text(k, cx);
    let v = v.trim().trim_end_matches('%').trim();
    if v.is_empty() {
        return Ok(None);
    }
    v.parse::<u32>()
        .ok()
        .filter(|n| (1..=100).contains(n))
        .map(Some)
        .ok_or_else(|| "Un pourcentage entier, de 1 à 100".to_owned())
}

const PCT: &str = "dlg.fac.pct";

pub fn pourcentage(s: &mut Session, id: DocId, cx: &App) -> Result<(), String> {
    let q = devis(s, id)?;
    let Some(pct) = nombre(s, PCT, cx)? else {
        return Err("Indiquez un pourcentage du devis".to_owned());
    };
    let i = Invoice {
        kind: InvoiceKind::Step(pct),
        lines: deposit_lines(&q, pct, &format!("{pct} % du devis {}", q.number)),
        ..brouillon(s, &q)
    };
    garder(s, &q, i)
}

fn mot(t: &Tokens, x: String) -> Div {
    div().text_size(TEXT_SM).text_color(t.text_muted).child(x)
}

pub fn corps_pourcentage(s: &Session, id: DocId, t: &Tokens, cx: &App) -> Option<Div> {
    let q = b::quote(s, id)?;
    let total = q.totals().excl;
    let reste = facturer::reste(q, &b::toutes_factures(s), true);
    let part = nombre(s, PCT, cx).ok().flatten().map(|p| {
        deposit_lines(q, p, "")
            .iter()
            .map(Line::amount)
            .sum::<i64>()
    });
    Some(
        div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(mot(
                t,
                format!(
                    "Reste {} HT sur {}",
                    argent(s, q, reste),
                    argent(s, q, total)
                ),
            ))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(div().w(px(90.)).child(field_box(s, PCT, "", "30", t, true)))
                    .child("% du devis")
                    .child(div().flex_1())
                    .children(part.map(|p| {
                        div()
                            .font_weight(W_MEDIUM)
                            .when(p - reste >= 100, |d| d.text_color(t.danger_text))
                            .child(format!("{} HT", argent(s, q, p)))
                    })),
            ),
    )
}

// ------------------------------------------------------------------ des lignes choisies

fn cle(l: &str) -> String {
    format!("dlg.fac.l.{l}")
}

/// La part de cette ligne encore à facturer, en pour cent de son total.
fn part_libre(l: &LigneAFacturer) -> u32 {
    if l.total == 0 || l.reste() * l.total.signum() <= 0 {
        return 0;
    }
    (l.reste() * 100 / l.total).clamp(0, 100) as u32
}

/// Ce qui est tapé, ligne par ligne.
fn choix(
    s: &Session,
    lignes: &[LigneAFacturer],
    cx: &App,
) -> Result<BTreeMap<String, u32>, String> {
    let mut out = BTreeMap::new();
    for l in lignes {
        let Some(p) = nombre(s, &cle(&l.id), cx)? else {
            continue;
        };
        if p > part_libre(l) {
            return Err(format!(
                "« {} » : il ne reste que {} % à facturer",
                l.description,
                part_libre(l)
            ));
        }
        out.insert(l.id.clone(), p);
    }
    Ok(out)
}

pub fn par_lignes(s: &mut Session, id: DocId, cx: &App) -> Result<(), String> {
    let q = devis(s, id)?;
    let dispo = facturer::lignes_a_facturer(&q, &b::toutes_factures(s));
    let c = choix(s, &dispo, cx)?;
    if c.is_empty() {
        return Err("Choisissez au moins une ligne".to_owned());
    }
    let lines = facturer::lignes_choisies(&q, &c);
    let i = Invoice {
        kind: InvoiceKind::Step(facturer::part(&q, &lines)),
        lines,
        ..brouillon(s, &q)
    };
    garder(s, &q, i)
}

/// Un clic sur une ligne la prend en entier, ou la retire.
fn basculer(app: &mut SocleApp, k: &str, plein: u32, w: &mut Window, cx: &mut Context<SocleApp>) {
    let Some(input) = app
        .session()
        .and_then(|s| s.billing.ui.boxes.map.get(k).map(|x| x.input.clone()))
    else {
        return;
    };
    input.update(cx, |i, cx| {
        let v = if i.value().trim().is_empty() {
            plein.to_string()
        } else {
            String::new()
        };
        i.set_value(v, w, cx)
    });
    cx.notify();
}

pub fn corps_lignes(s: &Session, id: DocId, t: &Tokens, cx: &mut Context<SocleApp>) -> Option<Div> {
    let q = b::quote(s, id)?;
    let factures = b::toutes_factures(s);
    let dispo = facturer::lignes_a_facturer(q, &factures);
    let reste = facturer::reste(q, &factures, true);
    let mut liste = div().flex().flex_col();
    let mut section = String::new();
    for l in &dispo {
        if l.section != section {
            section = l.section.clone();
            liste = liste.child(
                div()
                    .mt(px(8.))
                    .px(px(8.))
                    .text_size(TEXT_SM)
                    .text_color(t.text_muted)
                    .child(section.clone()),
            );
        }
        let (k, libre) = (cle(&l.id), part_libre(l));
        let pris = libre > 0 && !s.billing.ui.text(&k, cx).trim().is_empty();
        let clic = k.clone();
        liste = liste.child(
            row_of(format!("fac-{}", l.id), t, false)
                .px(px(8.))
                .gap(px(10.))
                .child(
                    div()
                        .id(SharedString::from(format!("fac-c-{}", l.id)))
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .when(libre > 0, |d| d.cursor_pointer())
                        .when(libre == 0, |d| d.text_color(t.text_faint))
                        .child(tick_box(t, pris || libre == 0))
                        .child(div().min_w_0().truncate().child(l.description.clone()))
                        .when(l.deja != 0, |d| {
                            d.tooltip(tip(format!("Déjà facturé : {}", argent(s, q, l.deja))))
                        })
                        .on_click(cx.listener(move |this, _, w, cx| {
                            if libre > 0 {
                                basculer(this, &clic, libre, w, cx)
                            }
                        }))
                        .test_support(),
                )
                .child(
                    div()
                        .w(px(110.))
                        .flex_none()
                        .flex()
                        .justify_end()
                        .child(argent(s, q, l.total)),
                )
                .child(div().w(px(84.)).flex_none().map(|d| {
                    if libre == 0 {
                        d.text_size(TEXT_SM)
                            .text_color(t.text_faint)
                            .child("Facturée")
                    } else {
                        d.child(field_box(s, k, "", "%", t, true))
                    }
                })),
        );
    }
    let total = choix(s, &dispo, cx).map(|c| {
        facturer::lignes_choisies(q, &c)
            .iter()
            .map(Line::amount)
            .sum::<i64>()
    });
    Some(
        div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(mot(
                t,
                "Cliquez une ligne pour la facturer, ou tapez la part livrée en %. Les remises du devis suivent."
                    .to_owned(),
            ))
            .child(
                div()
                    .id("fac-liste")
                    .max_h(px(360.))
                    .overflow_y_scroll()
                    .child(liste),
            )
            .child(
                div()
                    .flex()
                    .justify_between()
                    .child(mot(
                        t,
                        format!("Reste {} HT sur le devis", argent(s, q, reste)),
                    ))
                    .child(match total {
                        Ok(v) => div()
                            .id("fac-total")
                            .font_weight(W_MEDIUM)
                            .when(v - reste >= 100, |d| d.text_color(t.danger_text))
                            .child(format!("{} HT", argent(s, q, v)))
                            .test_support()
                            .into_any_element(),
                        Err(e) => div()
                            .text_size(TEXT_SM)
                            .text_color(t.danger_text)
                            .child(e)
                            .into_any_element(),
                    }),
            ),
    )
}

// ------------------------------------------------------------------ avant d'émettre

/// Ce qui empêche d'émettre. Un dépassement du devis se confirme par un second clic ; un avoir
/// plus grand que sa facture ne s'émet pas.
pub fn verifier(s: &mut Session, inv: &Invoice) -> Result<(), String> {
    if inv.lines.iter().all(|l| l.amount() == 0) {
        return Err(tr("The invoice has no amount").to_owned());
    }
    if super::bill_devis::tva_changee(s, &inv.client) {
        return Err(super::bill_docs::TVA_CHANGEE.to_owned());
    }
    if let Some(trop) = facturer::avoir_en_trop(inv, &b::toutes_factures(s)) {
        return Err(format!(
            "Cet avoir dépasse sa facture de {} TTC",
            b::exact(trop, &super::bill_devis::devise_de(s, inv.id))
        ));
    }
    if let Some(d) = depasse(s, inv)
        && s.billing.ui.depasse != Some(inv.id)
    {
        s.billing.ui.depasse = Some(inv.id);
        return Err(format!("{d}. Cliquez encore pour l'émettre quand même."));
    }
    s.billing.ui.depasse = None;
    Ok(())
}

fn depasse(s: &Session, inv: &Invoice) -> Option<String> {
    let q = b::quote(s, inv.quote?)?;
    let trop = facturer::depassement(inv, q, &b::toutes_factures(s))?;
    Some(format!(
        "Cette facture dépasse le devis {} de {} HT",
        q.number,
        argent(s, q, trop)
    ))
}

/// Le dépassement, montré sur le brouillon avant l'émission.
pub fn alerte(s: &Session, inv: &Invoice, t: &Tokens) -> Option<impl IntoElement> {
    let d = depasse(s, inv)?;
    Some(
        div()
            .id("binv-depasse")
            .text_size(TEXT_SM)
            .text_color(t.warning_text)
            .child(d)
            .test_support(),
    )
}

// ------------------------------------------------------------------ le délai de paiement

/// Les délais proposés, le défaut d'abord ; un délai hors liste reste montré.
pub fn delais(choisi: Option<Delai>, defaut: String) -> Vec<Choix> {
    let mut v: Vec<Choix> = vec![(String::new(), defaut, None, choisi.is_none())];
    v.extend(
        DELAIS
            .iter()
            .copied()
            .chain(choisi.filter(|d| !DELAIS.contains(d)))
            .map(|d| (d.cle(), d.nom(), None, choisi == Some(d))),
    );
    v
}

pub fn delais_facture(s: &Session, id: DocId) -> Vec<Choix> {
    let Some(i) = b::invoice(s, id) else {
        return vec![];
    };
    let (d, qui) = match i.client.delai {
        Some(d) => (d, "le client"),
        None => (b::settings(s).delai(), "l'entreprise"),
    };
    delais(i.delai, format!("Comme {qui} · {}", d.nom()))
}

pub fn delai_montre(s: &Session, i: &Invoice) -> String {
    let d = i.delai_propre().unwrap_or(b::settings(s).delai());
    format!(
        "{} · {}",
        d.nom(),
        b::full_day(i.echeance(&b::settings(s), i.date))
    )
}

pub fn regler_delai(s: &mut Session, id: DocId, k: &str) -> Result<(), String> {
    let Some(mut i) = b::invoice(s, id).filter(|i| !i.issued()).cloned() else {
        return Err(tr("An issued invoice is corrected by a credit note").to_owned());
    };
    i.delai = Delai::de_cle(k);
    i.due = i.echeance(&b::settings(s), i.date);
    let quoi = crate::trf!("Invoice {}", i.number);
    b::save(s, i, &quoi)
}
