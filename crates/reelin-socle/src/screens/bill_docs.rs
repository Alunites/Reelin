//! Billing's documents: quotes and their forecast (70c), invoices, credit notes and their
//! history (70d), purchases received or typed (70e), and what is done with them (PDF,
//! Factur-X, e-mail from the account signed in, payments).

use super::billing::*;
use crate::app::{Session, SocleApp};
use crate::billing as b;
use crate::billing::{VersCleis, VersReelin};
use crate::i18n::tr;
use crate::theme::*;
use crate::ui::*;
use cleis_core::PageId;
use gpui_kit::TestSupportExt;
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, Div, ExternalPaths, SharedString, Window, div, px};
use reelin_core::droits::Droit;
use reelin_core::facturation as rf;
use reelin_core::facturation::*;
use reelin_core::marges;

// ------------------------------------------------------------------ changes

/// Une remise ou un prix hors des règles demande l'accord d'un responsable avant que le devis
/// parte (L-05, L-07). Un responsable qui l'envoie lui-même donne le sien.
fn laisser_partir(s: &Session, q: &mut Quote) -> Result<(), String> {
    b::exiger(s, &[Droit::EnvoyerDevis])?;
    if q.status != QuoteStatus::Draft {
        return Ok(());
    }
    if q.etrangere() && q.cours <= 0 {
        return Err(format!("Tapez le cours de l'euro en {}", q.devise()));
    }
    let (c, r) = (crate::catalogue::catalogue(s), b::rates(s));
    let v = marges::a_accorder(q, &c, &r);
    if v.is_empty() {
        return Ok(());
    }
    if !b::is_admin(s) {
        return Err(format!(
            "Accord d'un responsable nécessaire : {}",
            v.iter()
                .map(|e| e.texte.as_str())
                .collect::<Vec<_>>()
                .join(" ; ")
        ));
    }
    marges::accorder(
        q,
        &c,
        &r,
        true,
        &crate::catalogue::qui(s),
        cleis_core::now(),
    );
    Ok(())
}

/// Le devis change d'état ; son objectif de coût se fige quand il part.
fn changer_etat(s: &Session, q: &mut Quote, st: QuoteStatus) {
    let (c, r) = (crate::catalogue::catalogue(s), b::rates(s));
    marges::changer_etat(q, st, &c, &r, cleis_core::now());
    // Le jour d'ici, pas celui de Greenwich.
    q.signed = q.signed.map(|_| super::commun::today());
}

/// L'option choisie pour une ligne d'activité : son prix, et son nom à la suite de l'activité.
pub fn choisir_option(s: &mut Session, id: DocId, rang: usize, option: &str) -> Result<(), String> {
    let (c, r) = (crate::catalogue::catalogue(s), b::rates(s));
    let habit = super::bill_devis::habiller(s, id);
    let changer = |lines: &mut Vec<Line>| {
        let Some(l) = lines.get_mut(rang) else { return };
        let LineKind::Activity(a) = &l.kind else {
            return;
        };
        let (Some(a), Some(o)) = (r.activity(a), c.fiche(a).and_then(|f| f.option(option))) else {
            return;
        };
        l.description = nom_avec_option(&a.name, &o.nom);
        l.variante = o.nom.clone();
        l.price = o.prix;
        l.vat = b::settings(s).charged_rate();
        let mut v = vec![l.clone()];
        habit(&mut v);
        if let Some(n) = v.pop() {
            *l = n;
        }
    };
    if let Some(mut q) = b::quote(s, id).cloned() {
        changer(&mut q.lines);
        let what = crate::trf!("Quote {}", q.number);
        return b::save(s, q, &what);
    }
    if let Some(mut i) = b::invoice(s, id).cloned().filter(|i| !i.issued()) {
        changer(&mut i.lines);
        let what = crate::trf!("Invoice {}", i.number);
        return b::save(s, i, &what);
    }
    Ok(())
}

fn nom_avec_option(activite: &str, option: &str) -> String {
    if option.is_empty() {
        activite.to_owned()
    } else {
        format!("{activite} · {option}")
    }
}

/// Une activité du catalogue prête à entrer dans un devis, aux prix du jour, en euros.
pub fn ligne_activite(s: &Session, id: &str, option: &str) -> Option<Line> {
    let (c, r) = (crate::catalogue::catalogue(s), b::rates(s));
    let a = r.activity(id)?;
    let f = c.fiche(id);
    let option = f.and_then(|f| f.option(option));
    let nom = option.map(|o| o.nom.clone()).unwrap_or_default();
    Some(Line {
        id: uid(),
        kind: LineKind::Activity(a.id.clone()),
        description: nom_avec_option(&a.name, &nom),
        variante: nom,
        unit: a.unit,
        qty: 1000,
        price: option.map_or(a.price(), |o| o.prix),
        vat: b::settings(s).charged_rate(),
        provision: f.is_some_and(|f| f.provision),
        texte: f.map(|f| f.texte.clone()).unwrap_or_default(),
        ..Default::default()
    })
}

const TVA_CHANGEE: &str =
    "La TVA de ce client a changé : dans le menu ··· de la facture, « Reprendre la TVA du client »";

/// Dans le choix d'une ligne, une activité et son option : `<activité>␟<option>`.
const OPTION: char = '\u{1f}';

/// An invoice's new state (70d), noted in its history.
pub fn set_state(s: &mut Session, id: DocId, st: InvoiceState, note: String) -> Result<(), String> {
    let Some(mut inv) = b::invoice(s, id).cloned() else {
        return Ok(());
    };
    if !inv.issued() {
        return Err(tr("Issue the invoice first").to_owned());
    }
    inv.steps.push(Step {
        state: st,
        at: cleis_core::now(),
        note,
    });
    let what = crate::trf!("Invoice {}", inv.number);
    b::save(s, inv, &what)
}

/// A payment recorded; paid in full, the invoice is cashed.
pub fn record_payment(
    s: &mut Session,
    id: DocId,
    cents: i64,
    day: i64,
    note: String,
) -> Result<(), String> {
    let Some(mut inv) = b::invoice(s, id).cloned() else {
        return Ok(());
    };
    if !inv.issued() {
        return Err(tr("Issue the invoice first").to_owned());
    }
    inv.payments.push(Payment { day, cents, note });
    let credite = b::avoirs(s).credite(&inv);
    if inv.paid() + credite >= inv.totals().incl && inv.state() != InvoiceState::Cashed {
        inv.steps.push(Step {
            state: InvoiceState::Cashed,
            at: cleis_core::now(),
            note: tr("payment recorded").to_owned(),
        });
    }
    let what = crate::trf!("Invoice {}", inv.number);
    b::save(s, inv, &what)
}

/// Le titre d'un devis et son objet en dessous (L-20) : ce qui distingue deux devis d'un dossier.
pub fn titre_et_objet(q: &Quote, t: &Tokens) -> Div {
    let ligne = || div().overflow_hidden().text_ellipsis().whitespace_nowrap();
    let objet = q.objet.trim();
    div()
        .min_w_0()
        .flex()
        .flex_col()
        .child(ligne().child(q.title.clone()))
        .when(!objet.is_empty(), |d| {
            d.child(
                ligne()
                    .text_size(TEXT_XS)
                    .text_color(t.text_muted)
                    .child(objet.to_owned()),
            )
        })
}

/// Deletes a draft quote or invoice, or a purchase (an issued invoice is never deleted).
pub fn delete_doc(s: &mut Session, id: DocId) -> Result<(), String> {
    let sp = b::space(s).unwrap_or_default();
    if let Some(q) = b::quote(s, id) {
        let what = crate::trf!("Quote {}", q.number);
        if b::invoices(s).iter().any(|i| i.quote == Some(id)) {
            return Err("Ce devis a des factures : il ne se supprime pas".into());
        }
        if s.billing.ui.view == View::Quote(id) {
            s.billing.ui.view = View::Quotes;
        }
        return b::remove::<Quote>(s, &id.to_string(), sp, &what);
    }
    if let Some(i) = b::invoice(s, id) {
        if i.issued() {
            return Err(tr("An issued invoice is corrected by a credit note").to_owned());
        }
        // Son numéro est peut-être déjà donné par le serveur (D-57, A6).
        if !reelin_core::numerotation::supprimable(i, b::emission(s, id)) {
            return Err(tr("The invoice is being numbered").to_owned());
        }
        let what = crate::trf!("Invoice {}", i.number);
        s.billing.ui.invoice = None;
        return b::remove::<Invoice>(s, &id.to_string(), sp, &what);
    }
    if let Some(p) = b::purchase(s, id) {
        let what = p.supplier_name.clone();
        s.billing.ui.purchase = None;
        return b::remove::<Purchase>(s, &id.to_string(), sp, &what);
    }
    Ok(())
}

/// An invoice of a project (its quote's deposit, a step, the balance, or blank).
pub fn new_invoice_for(s: &mut Session, page: PageId, what: &str) -> Result<Option<DocId>, String> {
    let Some(sp) = b::space(s) else {
        return Ok(None);
    };
    let st = b::settings(s);
    let f = b::figures_of(s, page);
    let quote = f.quote.and_then(|q| b::quote(s, q)).cloned();
    let today = super::commun::today();
    let client = quote.as_ref().map(|q| q.client.clone()).unwrap_or_else(|| {
        let c = b::projects(s)
            .into_iter()
            .find(|p| p.page == page)
            .and_then(|p| p.client);
        b::party_of(s, c)
    });
    let (kind, lines) = match (what, &quote) {
        ("deposit", Some(q)) => (
            InvoiceKind::Deposit(q.deposit),
            deposit_lines(
                q,
                q.deposit,
                &crate::trf!("Deposit {} % — quote {}", q.deposit, q.number),
            ),
        ),
        ("step", Some(q)) => (
            InvoiceKind::Step(30),
            deposit_lines(q, 30, &crate::trf!("Step 30 % — quote {}", q.number)),
        ),
        ("balance", Some(q)) => {
            let before: Vec<&Invoice> = b::invoices(s)
                .into_iter()
                .filter(|i| i.quote == Some(q.id))
                .collect();
            (
                InvoiceKind::Balance,
                balance_lines(q, &before, tr("Less invoiced before")),
            )
        }
        _ => (InvoiceKind::Full, vec![]),
    };
    let inv = Invoice {
        id: doc_id(),
        space: sp.r(),
        number: String::new(),
        kind,
        title: quote
            .as_ref()
            .map(|q| q.title.clone())
            .unwrap_or_else(|| b::project_name(s, Some(page))),
        quote: quote.as_ref().map(|q| q.id),
        project: Some(page.r()),
        client,
        date: today,
        due: today + i64::from(st.payment_days),
        lines,
        operation: quote.as_ref().map(|q| q.operation).unwrap_or_default(),
        vat_on_debits: quote
            .as_ref()
            .map(|q| q.vat_on_debits)
            .unwrap_or(st.vat_on_debits),
        devise: quote.as_ref().map(|q| q.devise.clone()).unwrap_or_default(),
        cours: quote.as_ref().map(|q| q.cours).unwrap_or_default(),
        langue: quote.as_ref().map(|q| q.langue.clone()).unwrap_or_default(),
        steps: vec![],
        pdf: None,
        payments: vec![],
        sent_to: String::new(),
        notes: String::new(),
        rebilled: vec![],
        created: cleis_core::now(),
        updated: 0,
    };
    let id = inv.id;
    b::save(s, inv, tr("New invoice"))?;
    Ok(Some(id))
}

/// The address and the subject of a document sent by e-mail.
pub fn send_defaults(s: &Session, id: DocId) -> Option<(String, String)> {
    let st = b::settings(s);
    let _lang = crate::i18n::scoped(&st.doc_language);
    let co = st.legal_name;
    if let Some(q) = b::quote(s, id) {
        let to = if q.client.person_email.is_empty() {
            q.client.email.clone()
        } else {
            q.client.person_email.clone()
        };
        return Some((to, crate::trf!("Quote {} — {}", q.number, co)));
    }
    let i = b::invoice(s, id)?;
    let to = if i.client.person_email.is_empty() {
        i.client.email.clone()
    } else {
        i.client.person_email.clone()
    };
    let what = if i.is_credit() {
        tr("Credit note")
    } else {
        tr("Invoice")
    };
    Some((to, format!("{what} {} — {co}", i.number)))
}

pub fn purchase_chip(t: &Tokens, st: PurchaseStatus) -> Div {
    let tone = match st {
        PurchaseStatus::Received => Tone::Warn,
        PurchaseStatus::Approved => Tone::Set,
        PurchaseStatus::Disputed => Tone::Danger,
        PurchaseStatus::Paid => Tone::Ok,
    };
    chip(t, tone, crate::i18n::tr_owned(st.label()), false)
}

/// The supplier found among the contacts by name.
pub fn reconnaitre_fournisseur(s: &Session, p: &mut Purchase) {
    let key = cleis_core::text::fold(&p.supplier_name);
    let trouve = s
        .contacts
        .iter()
        .find(|c| {
            !key.is_empty()
                && (cleis_core::text::fold(&c.display_name()) == key
                    || c.billing
                        .as_ref()
                        .is_some_and(|b| cleis_core::text::fold(&b.legal_name) == key))
        })
        .map(|c| c.id);
    p.supplier = trouve.r();
    if trouve.is_some_and(|c| b::freelancers(s).contains(&c)) {
        p.category = "Freelance".into();
    }
}

/// Un fichier scellé dans l'espace Facturation ; rend son identifiant et son nom.
pub fn ranger_fichier(
    s: &Session,
    sp: cleis_core::SpaceId,
    name: &str,
    bytes: &[u8],
) -> Result<(String, String), String> {
    let file = PageId::new();
    ranger_fichier_sous(s, sp, file, bytes)?;
    Ok((file.to_string(), name.to_owned()))
}

/// Le même, sous un identifiant déjà connu (archive reprise).
pub fn ranger_fichier_sous(
    s: &Session,
    sp: cleis_core::SpaceId,
    file: PageId,
    bytes: &[u8],
) -> Result<(), String> {
    let key = s.vault.blob_key(sp).map_err(|e| e.to_string())?;
    for (n, chunk) in bytes.chunks(cleis_core::library::CHUNK).enumerate() {
        let sealed = key.seal(file, n as u32, chunk).map_err(|e| e.to_string())?;
        s.vault
            .put_sealed_blob(sp, file, n as u32, &sealed)
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

impl SocleApp {
    /// A new quote (from Billing's "New quote", a project's menu).
    pub fn bill_new_quote(&mut self, project: Option<PageId>, cx: &mut Context<Self>) {
        self.bill_new_quote_with(project, vec![], cx, |app, id, cx| {
            app.bill_go(View::Quote(id), cx)
        });
    }

    /// A new quote, then `then` with its id. In an organization its number comes from the
    /// server's counter (D-57, A6), so the quote is written when the number arrives.
    pub fn bill_new_quote_with(
        &mut self,
        project: Option<PageId>,
        lines: Vec<Line>,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, DocId, &mut Context<Self>) + 'static,
    ) {
        if self.bill_refuse(&[Droit::Devis], cx) {
            return;
        }
        let Some(s) = self.session() else {
            return;
        };
        let today = super::commun::today();
        let st = b::settings(s);
        let tirage = reelin_core::numerotation::Tirage::de(
            reelin_core::numerotation::Piece::Devis,
            &st.quote_pattern,
            today,
            b::tous_devis(s).iter().map(|q| q.number.as_str()),
        );
        let local = b::next_quote_number(s, today);
        self.reelin_tirer_numero(
            tirage,
            local,
            move |app, number, cx| {
                if let Some(id) = app.bill_write_new_quote(project, lines, number, today, cx) {
                    then(app, id, cx);
                }
            },
            cx,
        );
    }

    fn bill_write_new_quote(
        &mut self,
        project: Option<PageId>,
        lines: Vec<Line>,
        number: String,
        today: i64,
        cx: &mut Context<Self>,
    ) -> Option<DocId> {
        let s = self.session()?;
        let sp = b::space(s)?;
        let st = b::settings(s);
        let client = project
            .and_then(|pg| b::projects(s).into_iter().find(|p| p.page == pg))
            .and_then(|p| p.client);
        let neuf = lines.is_empty();
        let mut q = Quote {
            id: doc_id(),
            space: sp.r(),
            number,
            title: b::project_name(s, project),
            project: project.r(),
            date: today,
            valid_days: st.quote_valid_days,
            lines,
            status: QuoteStatus::Draft,
            deposit: st.deposit,
            operation: Operation::Services,
            vat_on_debits: st.vat_on_debits,
            payment: st.payment_terms.clone(),
            created: cleis_core::now(),
            ..Default::default()
        };
        if neuf {
            super::bill_devis::poser_client(s, &mut q, client);
        } else {
            q.client = b::party_of(s, client);
        }
        let id = q.id;
        let what = crate::trf!("Quote {}", q.number);
        let r = b::save(s, q, &what);
        if let Err(e) = r {
            self.toast(e, cx);
            return None;
        }
        self.billing_saved(cx);
        Some(id)
    }

    pub fn bill_duplicate_quote(&mut self, id: DocId, cx: &mut Context<Self>) {
        let Some(q) = self.session().and_then(|s| b::quote(s, id).cloned()) else {
            return;
        };
        let mut lines = q.lines.clone();
        let mut deplacement = q.deplacement.clone();
        for l in &mut lines {
            let id = uid();
            // Le déplacement guidé suit ses lignes.
            if let Some(d) = &mut deplacement {
                for x in d.lignes.iter_mut().filter(|x| **x == l.id) {
                    x.clone_from(&id);
                }
            }
            l.id = id;
        }
        self.bill_new_quote_with(q.project.c(), lines, cx, move |app, new, cx| {
            app.billing_do(cx, |s| {
                let Some(mut n) = b::quote(s, new).cloned() else {
                    return Ok(());
                };
                n.client = q.client.clone();
                n.title = q.title.clone();
                n.objet = q.objet.clone();
                n.introduction = q.introduction.clone();
                n.remise = q.remise;
                n.payment = q.payment.clone();
                n.notes = q.notes.clone();
                n.operation = q.operation;
                n.deposit = q.deposit;
                n.devise = q.devise.clone();
                n.cours = q.cours;
                n.langue = q.langue.clone();
                n.deplacement = deplacement;
                // Les accords-cadres du jour, pas ceux du devis d'origine.
                reelin_core::catalogue::suivre_accords(
                    &mut n,
                    &crate::catalogue::catalogue(s),
                    &b::rates(s),
                );
                b::write(s, n)
            });
            app.bill_go(View::Quote(new), cx);
        });
    }

    pub fn bill_quote_status(&mut self, id: DocId, st: QuoteStatus, cx: &mut Context<Self>) {
        self.billing_do(cx, |s| {
            let Some(mut q) = b::quote(s, id).cloned() else {
                return Ok(());
            };
            if matches!(st, QuoteStatus::Sent | QuoteStatus::Signed) {
                laisser_partir(s, &mut q)?;
            }
            changer_etat(s, &mut q, st);
            let what = crate::trf!("Quote {}", q.number);
            b::save(s, q, &what)
        });
    }

    /// Le profil ne permet pas ce geste : le dit, et rend vrai. À demander avant de tirer un
    /// numéro au serveur, qui serait perdu.
    pub fn bill_refuse(&mut self, un_de: &[Droit], cx: &mut Context<Self>) -> bool {
        let Some(e) = self.session().and_then(|s| b::exiger(s, un_de).err()) else {
            return false;
        };
        self.toast(e, cx);
        true
    }

    /// Un devis qui attend l'accord d'un responsable ne sort pas : le dit, et rend vrai.
    pub fn bill_retenu(&mut self, id: DocId, cx: &mut Context<Self>) -> bool {
        let Some(e) = self.session().and_then(|s| {
            let mut q = b::quote(s, id)?.clone();
            laisser_partir(s, &mut q).err()
        }) else {
            return false;
        };
        self.toast(e, cx);
        true
    }

    /// Demande l'accord d'un responsable sur un devis, ou le donne (L-05, L-07).
    pub fn bill_accord(&mut self, id: DocId, donne: bool, cx: &mut Context<Self>) {
        self.billing_do(cx, |s| {
            let Some(mut q) = b::quote(s, id).cloned() else {
                return Ok(());
            };
            if donne && !b::is_admin(s) {
                return Err("Un responsable donne l'accord".into());
            }
            let (c, r) = (crate::catalogue::catalogue(s), b::rates(s));
            marges::accorder(
                &mut q,
                &c,
                &r,
                donne,
                &crate::catalogue::qui(s),
                cleis_core::now(),
            );
            let what = crate::trf!("Quote {}", q.number);
            b::save(s, q, &what)
        });
    }

    /// Convert to invoice (70c): the deposit's invoice and the balance's, as drafts.
    pub fn bill_convert(&mut self, id: DocId, cx: &mut Context<Self>) {
        let mut first = None;
        self.billing_do(cx, |s| {
            let Some(q) = b::quote(s, id).cloned() else {
                return Ok(());
            };
            let Some(page) = q.project else {
                return Err(tr("Give the quote a project first").to_owned());
            };
            let what = crate::trf!("Quote {}", q.number);
            b::save_all(
                s,
                |s, ws| {
                    let st = b::settings(s);
                    let today = super::commun::today();
                    let base = Invoice {
                        space: q.space,
                        title: q.title.clone(),
                        quote: Some(q.id),
                        project: Some(page),
                        client: q.client.clone(),
                        date: today,
                        due: today + i64::from(st.payment_days),
                        operation: q.operation,
                        vat_on_debits: q.vat_on_debits,
                        devise: q.devise.clone(),
                        cours: q.cours,
                        langue: q.langue.clone(),
                        created: cleis_core::now(),
                        ..Default::default()
                    };
                    let mut acompte = vec![];
                    if q.deposit > 0 {
                        let dl = deposit_lines(
                            &q,
                            q.deposit,
                            &crate::trf!("Deposit {} % — quote {}", q.deposit, q.number),
                        );
                        acompte = dl.clone();
                        let dep = Invoice {
                            id: doc_id(),
                            kind: InvoiceKind::Deposit(q.deposit),
                            lines: dl,
                            ..base.clone()
                        };
                        first = Some(dep.id);
                        b::also(s, ws, dep)?;
                    }
                    let bal = Invoice {
                        id: doc_id(),
                        kind: if q.deposit > 0 {
                            InvoiceKind::Balance
                        } else {
                            InvoiceKind::Full
                        },
                        // Remises et options comptées comme au devis.
                        lines: balance_after(&q, &acompte, tr("Less the deposit")),
                        ..base
                    };
                    first = first.or(Some(bal.id));
                    b::also(s, ws, bal)
                },
                &what,
            )
        });
        if let (Some(s), Some(f)) = (self.session(), first) {
            s.billing.ui.invoice = Some(f);
        }
        self.bill_go(View::Invoices, cx);
    }

    /// Issues a draft invoice: numbered in sequence, locked (70d). Dans une organisation, le
    /// numéro vient du compteur du serveur, en deux temps (D-57, A6) : l'émission est notée,
    /// puis le numéro demandé ; une coupure laisse l'émission en attente, reprise ensuite.
    pub fn bill_issue(&mut self, id: DocId, cx: &mut Context<Self>) {
        if self.bill_refuse(&[Droit::Facturer], cx) {
            return;
        }
        if self.reelin_sans_numero(cx) {
            return;
        }
        if !self.reelin_en_organisation() {
            self.bill_issue_local(id, cx);
            return;
        }
        let today = super::commun::today();
        let mut suite = None;
        self.billing_do(cx, |s| {
            let Some(inv) = b::invoice(s, id).cloned() else {
                return Ok(());
            };
            if inv.issued() {
                return Ok(());
            }
            if inv.lines.iter().all(|l| l.amount() == 0) {
                return Err(tr("The invoice has no amount").to_owned());
            }
            if super::bill_devis::tva_changee(s, &inv.client) {
                return Err(TVA_CHANGEE.to_owned());
            }
            let st = b::settings(s);
            let deja = b::emission(s, id).cloned();
            let e = reelin_core::numerotation::preparer(
                &inv,
                &st,
                today,
                cleis_core::now(),
                b::toutes_factures(s),
                deja.as_ref(),
            )
            .map_err(|r| r.to_string())?;
            if deja.is_none() {
                b::ecrire_emission(s, e.clone())?;
            }
            suite = Some(e);
            Ok(())
        });
        if let Some(e) = suite {
            match e.numero {
                // Numéro déjà reçu, facture pas encore écrite : on finit.
                Some(n) => self.bill_finir_emission(e, n, cx),
                None => self.bill_numeroter(e, cx),
            }
        }
    }

    /// Le numéro n'est demandé qu'une fois la facture et son émission chez le serveur : si ce
    /// poste s'arrête juste après, un autre finit l'émission et le numéro n'est pas perdu.
    fn bill_numeroter(&mut self, e: reelin_core::numerotation::Emission, cx: &mut Context<Self>) {
        self.garder_attente();
        let Some(s) = self.session() else { return };
        if crate::attente::combien(s) == 0 {
            self.bill_demander_numero(e, cx);
            return;
        }
        s.billing.a_numeroter.retain(|x| x.facture != e.facture);
        s.billing.a_numeroter.push(e);
        match s.org.as_mut() {
            Some(o) if o.busy => o.again = true,
            _ => self.org_sync(None, cx),
        }
    }

    /// Après un tour de synchronisation : les numéros des factures bien arrivées.
    pub fn bill_apres_envoi(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        if s.billing.a_numeroter.is_empty() {
            return;
        }
        if s.org.as_ref().is_none_or(|o| o.error.is_some()) {
            self.toast(
                tr("Invoice not numbered yet: the server does not answer"),
                cx,
            );
            return;
        }
        if crate::attente::combien(s) > 0 {
            if let Some(o) = s.org.as_mut() {
                o.again = true;
            }
            return;
        }
        for e in std::mem::take(&mut s.billing.a_numeroter) {
            self.bill_demander_numero(e, cx);
        }
    }

    /// Demande au serveur le numéro d'une émission, avec sa clé (la même à chaque tentative).
    pub fn bill_demander_numero(
        &mut self,
        e: reelin_core::numerotation::Emission,
        cx: &mut Context<Self>,
    ) {
        if self.org_conn().is_none() {
            self.toast(
                tr("Invoice not numbered yet: the server does not answer"),
                cx,
            );
            return;
        }
        // Clé de reprise (S-06 de Seamline) : l'identifiant de la facture. Redemandé après une
        // coupure, ou depuis un autre poste, le serveur rend le même numéro : ni trou ni doublon.
        let req = cleis_core::org::NextNumber {
            name: e.compteur.clone(),
            floor: e.plancher,
            key: Some(e.cle.clone()),
        };
        self.org_request::<_, cleis_core::org::NumberReply>(
            "/v1/counter",
            req,
            move |app, r, cx| match r {
                Ok(n) if n.value > 0 && n.value <= i64::from(u32::MAX) => {
                    app.bill_finir_emission(e, n.value as u32, cx)
                }
                Ok(_) => app.toast(
                    tr("Invoice not numbered yet: the server does not answer"),
                    cx,
                ),
                Err(m) => {
                    if let Some(s) = app.session() {
                        let _ = b::ecrire_emission(s, e.tentative(cleis_core::now()));
                    }
                    app.toast(crate::trf!("Invoice not numbered yet: {}", m), cx);
                    app.billing_saved(cx);
                }
            },
            cx,
        );
    }

    /// Le numéro reçu : la facture est émise (numéro, date de l'émission, échéance), son
    /// émission notée, les achats refacturés marqués. Si la facture a été émise entre-temps
    /// ailleurs, le numéro reçu est noté comme orphelin.
    pub fn bill_finir_emission(
        &mut self,
        e: reelin_core::numerotation::Emission,
        n: u32,
        cx: &mut Context<Self>,
    ) {
        self.billing_do(cx, |s| {
            let now = cleis_core::now();
            let e = e.tentative(now).avec_numero(n, now);
            let Some(mut inv) = b::invoice(s, e.facture).cloned() else {
                return b::ecrire_emission(s, e);
            };
            if inv.issued() {
                return b::ecrire_emission(s, e);
            }
            // The client as it is now, kept with the invoice.
            inv.client = super::bill_devis::client_du_jour(s, &inv.client);
            let st = b::settings(s);
            let numero = e.numero.unwrap_or(n);
            let mut inv = reelin_core::numerotation::numeroter(&inv, &st, &e, numero, now)
                .map_err(|r| r.to_string())?;
            let id = inv.id;
            let what = crate::trf!("Invoice {}", inv.number);
            let rebilled: Vec<DocId> = inv
                .lines
                .iter()
                .filter_map(|l| match l.kind {
                    LineKind::Purchase(Some(p)) => Some(p),
                    _ => None,
                })
                .collect();
            inv.rebilled = rebilled.clone();
            b::save_all(
                s,
                |s, ws| {
                    for p in &rebilled {
                        if let Some(mut pu) = b::purchase(s, *p).cloned() {
                            pu.rebilled_on = Some(id);
                            b::also(s, ws, pu)?;
                        }
                    }
                    b::also(s, ws, inv)?;
                    b::also(s, ws, e)
                },
                &what,
            )?;
            geler_pdf(s, id)
        });
    }

    /// Reprend les émissions restées en attente (réseau coupé, app fermée), une fois par
    /// ouverture de la facturation.
    pub fn bill_reprendre_emissions(&mut self, cx: &mut Context<Self>) {
        if !self.reelin_en_organisation() {
            return;
        }
        let Some(s) = self.session() else { return };
        // Quelqu'un qui peut émettre s'en chargera.
        if !b::peut(s, Droit::Facturer) {
            return;
        }
        let en_test = s.billing.ui.en_test;
        if std::mem::replace(&mut s.billing.repris, true) {
            return;
        }
        let attente: Vec<reelin_core::numerotation::Emission> = s
            .billing
            .emissions
            .iter()
            .filter(|e| b::invoice(s, e.facture).is_some_and(|i| !i.issued()))
            .cloned()
            .collect();
        for e in attente {
            match e.numero {
                Some(n) => self.bill_finir_emission(e, n, cx),
                // Remise en test entre-temps : aucun numéro n'est tiré.
                None if en_test => {}
                None => self.bill_demander_numero(e, cx),
            }
        }
    }

    /// Bac à sable (un seul poste) : numéro calculé ici, comme avant (70d).
    fn bill_issue_local(&mut self, id: DocId, cx: &mut Context<Self>) {
        self.billing_do(cx, |s| {
            let Some(mut inv) = b::invoice(s, id).cloned() else {
                return Ok(());
            };
            if inv.issued() {
                return Ok(());
            }
            if inv.lines.iter().all(|l| l.amount() == 0) {
                return Err(tr("The invoice has no amount").to_owned());
            }
            if super::bill_devis::tva_changee(s, &inv.client) {
                return Err(TVA_CHANGEE.to_owned());
            }
            let st = b::settings(s);
            let today = super::commun::today();
            // The client as it is now, kept with the invoice.
            inv.client = super::bill_devis::client_du_jour(s, &inv.client);
            inv.number = b::next_invoice_number(s, today, inv.is_credit());
            inv.date = today;
            inv.due = today + i64::from(st.payment_days);
            inv.steps.push(Step {
                state: InvoiceState::Issued,
                at: cleis_core::now(),
                note: String::new(),
            });
            let what = crate::trf!("Invoice {}", inv.number);
            // The purchases rebilled on it are marked.
            let rebilled: Vec<DocId> = inv
                .lines
                .iter()
                .filter_map(|l| match l.kind {
                    LineKind::Purchase(Some(p)) => Some(p),
                    _ => None,
                })
                .collect();
            inv.rebilled = rebilled.clone();
            b::save_all(
                s,
                |s, ws| {
                    for p in &rebilled {
                        if let Some(mut pu) = b::purchase(s, *p).cloned() {
                            pu.rebilled_on = Some(id);
                            b::also(s, ws, pu)?;
                        }
                    }
                    b::also(s, ws, inv)
                },
                &what,
            )?;
            geler_pdf(s, id)
        });
    }

    /// A credit note for an issued invoice, as a draft (70d: an invoice is never deleted).
    pub fn bill_credit(&mut self, id: DocId, cx: &mut Context<Self>) {
        if self.bill_refuse(&[Droit::Facturer], cx) {
            return;
        }
        let mut made = None;
        self.billing_do(cx, |s| {
            let Some(inv) = b::invoice(s, id).cloned() else {
                return Ok(());
            };
            let today = super::commun::today();
            let c = Invoice {
                id: doc_id(),
                space: inv.space,
                number: String::new(),
                kind: InvoiceKind::Credit(inv.id),
                title: crate::trf!("Credit note for {}", inv.number),
                quote: inv.quote,
                project: inv.project,
                client: inv.client.clone(),
                date: today,
                due: today,
                lines: credit_lines(&inv),
                operation: inv.operation,
                vat_on_debits: inv.vat_on_debits,
                devise: inv.devise.clone(),
                cours: inv.cours,
                langue: inv.langue.clone(),
                created: cleis_core::now(),
                ..Default::default()
            };
            made = Some(c.id);
            b::save(s, c, tr("Credit note"))
        });
        if let (Some(s), Some(m)) = (self.session(), made) {
            s.billing.ui.invoice = Some(m);
        }
        self.bill_go(View::Invoices, cx);
    }

    /// The PDF of a quote, or an invoice's Factur-X: saved where the user chooses (tests keep it
    /// in `last_pdf`). Reelin sets `no_shortcuts` for all its vaults: it no longer means "keep
    /// it in memory" (18/12/2026, the PDF button did nothing in Reelin).
    pub fn bill_pdf(&mut self, id: DocId, cx: &mut Context<Self>) {
        if self.bill_retenu(id, cx) {
            return;
        }
        if self.bill_pdf_a_lire(id, cx, move |app, cx| app.bill_pdf(id, cx)) {
            return;
        }
        let Some((name, pdf)) = self.session().and_then(|s| pdf_of(s, id)) else {
            return;
        };
        self.bill_enregistrer_pdf(name, pdf, cx);
    }

    /// Le PDF rangé d'une facture émise est encore sur le serveur : il est lu, puis `puis`. Rend
    /// faux quand il n'y a rien à attendre.
    pub fn bill_pdf_a_lire(
        &mut self,
        id: DocId,
        cx: &mut Context<Self>,
        puis: impl FnOnce(&mut Self, &mut Context<Self>) + 'static,
    ) -> bool {
        let Some(s) = self.session() else {
            return false;
        };
        let absents = pdf_absent(s, id);
        let Some(space) = b::space(s).filter(|_| !absents.is_empty()) else {
            return false;
        };
        self.lire_morceaux(space, absents, cx, puis);
        true
    }

    /// « Enregistrer sous ».
    pub fn bill_enregistrer_pdf(&mut self, name: String, pdf: Vec<u8>, cx: &mut Context<Self>) {
        if cfg!(test) {
            if let Some(s) = self.session() {
                s.billing.ui.last_pdf = Some((name, pdf));
            }
            self.toast(tr("PDF made"), cx);
            return;
        }
        let dir = directories::UserDirs::new()
            .and_then(|d| d.download_dir().map(|p| p.to_owned()))
            .unwrap_or_else(std::env::temp_dir);
        let rx = cx.prompt_for_new_path(&dir, Some(&name));
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(path))) = rx.await {
                let r = std::fs::write(&path, pdf);
                this.update(cx, |this, cx| {
                    let msg = match r {
                        Ok(()) => crate::trf!(
                            "{} saved",
                            path.file_name()
                                .map(|n| n.to_string_lossy().into_owned())
                                .unwrap_or_default()
                        ),
                        Err(e) => crate::trf!("Not saved: {}", e),
                    };
                    this.toast(msg, cx);
                })
                .ok();
            }
        })
        .detach();
    }

    /// Sends a quote or an invoice by e-mail, its PDF attached, from the account signed in in
    /// Settings › Server (Microsoft work account: Graph's sendMail).
    pub fn bill_send(
        &mut self,
        id: DocId,
        to: String,
        subject: String,
        body: String,
        cx: &mut Context<Self>,
    ) {
        if self.bill_retenu(id, cx) {
            return;
        }
        let Some(s) = self.session() else { return };
        // Reelin, entreprise d'essai (D-60) : rien ne part vers l'extérieur.
        if s.essai {
            self.toast("Organisation d'essai : aucun envoi", cx);
            return;
        }
        let body = match s.billing.ui.signature.trim() {
            "" => body,
            g => format!("{}\n\n{g}", body.trim_end()),
        };
        let Some(m) = crate::mailbox::of_shown(s) else {
            self.toast(tr("Sign in with a work account in Settings › Server"), cx);
            return;
        };
        if m.service != cleis_core::mailbox::Service::Outlook {
            self.toast(tr("Sending needs a Microsoft work account"), cx);
            return;
        }
        if to.trim().is_empty() {
            self.toast(tr("No address to send to"), cx);
            return;
        }
        if !pdf_absent(s, id).is_empty() {
            self.bill_pdf_a_lire(id, cx, move |app, cx| {
                app.bill_send(id, to, subject, body, cx)
            });
            return;
        }
        let Some((name, pdf)) = pdf_of(s, id) else {
            return;
        };
        s.billing.ui.sending = true;
        let e = self.cloud_hosts.of(crate::cloud::Cloud::Microsoft).clone();
        let task = cx.background_spawn(async move {
            send_mail(m, &e, &to, &subject, &body, &name, &pdf).map(|()| to)
        });
        cx.spawn(async move |this, cx| {
            let r = task.await;
            this.update(cx, |this, cx| {
                if let Some(s) = this.session() {
                    s.billing.ui.sending = false;
                }
                match r {
                    Ok(to) => {
                        this.billing_do(cx, |s| {
                            if let Some(mut q) = b::quote(s, id).cloned() {
                                if q.status == QuoteStatus::Draft {
                                    laisser_partir(s, &mut q)?;
                                    changer_etat(s, &mut q, QuoteStatus::Sent);
                                }
                                q.sent = Some(cleis_core::now());
                                let what = crate::trf!("Quote {}", q.number);
                                return b::save(s, q, &what);
                            }
                            if let Some(mut i) = b::invoice(s, id).cloned() {
                                i.sent_to = to.clone();
                                i.steps.push(Step {
                                    state: InvoiceState::Sent,
                                    at: cleis_core::now(),
                                    note: to.clone(),
                                });
                                let what = crate::trf!("Invoice {}", i.number);
                                return b::save(s, i, &what);
                            }
                            Ok(())
                        });
                        this.toast(crate::trf!("Sent to {}", to), cx);
                    }
                    Err(e) => this.toast(e, cx),
                }
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    pub fn bill_new_purchase(&mut self, project: Option<PageId>, cx: &mut Context<Self>) {
        let mut made = None;
        self.billing_do(cx, |s| {
            let Some(sp) = b::space(s) else { return Ok(()) };
            let p = Purchase {
                id: doc_id(),
                space: sp.r(),
                date: super::commun::today(),
                project: project.r(),
                category: "Freelance".into(),
                status: PurchaseStatus::Received,
                created: cleis_core::now(),
                ..Default::default()
            };
            made = Some(p.id);
            b::save(s, p, tr("New purchase"))
        });
        if let Some(s) = self.session() {
            s.billing.ui.purchase = made;
            s.billing.ui.bought = Bought::ToCheck;
        }
        self.bill_go(View::Purchases, cx);
    }

    pub fn bill_purchase_status(&mut self, id: DocId, st: PurchaseStatus, cx: &mut Context<Self>) {
        self.billing_do(cx, |s| {
            let Some(mut p) = b::purchase(s, id).cloned() else {
                return Ok(());
            };
            // Une note payée par l'entreprise n'a personne à rembourser.
            p.status = match (&p.frais, st) {
                (Some(f), PurchaseStatus::Approved) if f.paye_par.is_none() => PurchaseStatus::Paid,
                _ => st,
            };
            let what = p.supplier_name.clone();
            b::save(s, p, &what)
        });
    }

    /// Purchases from files: a Factur-X PDF or its XML filled in, any other file kept with a
    /// purchase to type in (70e).
    pub fn bill_add_files(&mut self, paths: Vec<std::path::PathBuf>, cx: &mut Context<Self>) {
        let mut last = None;
        for path in paths {
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let bytes = match crate::pieces::lire(&path) {
                Ok(b) => b,
                Err(e) => {
                    self.toast(format!("{name} : {e}"), cx);
                    continue;
                }
            };
            last = self.bill_add_file(name, bytes, cx).or(last);
        }
        if let Some(s) = self.session() {
            s.billing.ui.purchase = last;
            s.billing.ui.bought = Bought::ToCheck;
        }
        self.bill_go(View::Purchases, cx);
    }

    pub fn bill_add_file(
        &mut self,
        name: String,
        bytes: Vec<u8>,
        cx: &mut Context<Self>,
    ) -> Option<DocId> {
        let mut made = None;
        self.billing_do(cx, |s| {
            let Some(sp) = b::space(s) else { return Ok(()) };
            let mut p = crate::bill_pdf::factur_x_of(&bytes)
                .and_then(|x| reelin_core::electronique::lire_facture(&x).ok())
                .map(|l| l.achat(doc_id()))
                .unwrap_or_else(|| Purchase {
                    id: doc_id(),
                    date: super::commun::today(),
                    ..Default::default()
                });
            p.space = sp.r();
            p.status = PurchaseStatus::Received;
            p.created = cleis_core::now();
            reconnaitre_fournisseur(s, &mut p);
            p.file = Some(ranger_fichier(s, sp, &name, &bytes)?);
            made = Some(p.id);
            let what = if p.supplier_name.is_empty() {
                name.clone()
            } else {
                p.supplier_name.clone()
            };
            b::save(s, p, &what)
        });
        made
    }

    pub fn bill_choose_files(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(gpui_kit::PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some(tr("Add purchases").into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await {
                this.update(cx, |this, cx| this.bill_add_files(paths, cx))
                    .ok();
            }
        })
        .detach();
    }

    /// Opens a purchase's file with the computer's application.
    pub fn bill_purchase_file(&mut self, id: DocId, cx: &mut Context<Self>) {
        let p = self.session().and_then(|s| b::purchase(s, id).cloned());
        if let Some((space, f)) = p.and_then(|p| Some((p.space.c(), p.file?))) {
            self.bill_ouvrir_fichier(space, f, cx);
        }
    }

    /// Ouvre un fichier scellé dans l'espace `space` (identifiant, nom).
    pub fn bill_ouvrir_fichier(
        &mut self,
        space: cleis_core::SpaceId,
        (id, name): (String, String),
        cx: &mut Context<Self>,
    ) {
        let Some(s) = self.session() else { return };
        let Ok(file) = serde_json::from_str::<PageId>(&format!("\"{id}\"")) else {
            return;
        };
        let Ok(key) = s.vault.blob_key(space) else {
            return;
        };
        // L-11 : organisation en mémoire, les octets du fichier sont restés sur le serveur ;
        // lus maintenant, puis le fichier rouvert.
        let absents = crate::org::morceaux_absents(s, file);
        if !absents.is_empty() {
            self.lire_morceaux(space, absents, cx, move |app, cx| {
                app.bill_ouvrir_fichier(space, (id, name), cx)
            });
            return;
        }
        let mut out = vec![];
        let mut n = 0;
        while let Ok(Some((_, sealed))) = s.vault.sealed_blob(file, n) {
            match key.open(file, n, &sealed) {
                Ok(plain) => out.extend(plain),
                Err(_) => break,
            }
            n += 1;
        }
        if out.is_empty() {
            self.toast(tr("The file has not arrived yet"), cx);
            return;
        }
        // Un programme déguisé en justificatif ne se lance pas d'un clic : il s'enregistre.
        if !crate::pieces::ouvrable(&name) {
            self.bill_enregistrer_pdf(crate::pieces::nom_sur(&name), out, cx);
            return;
        }
        match crate::pieces::poser(&id, &name, &out) {
            Ok(path) if !self.no_shortcuts => cx.open_with_system(&path),
            Ok(_) => {}
            Err(e) => self.toast(crate::trf!("Not saved: {}", e), cx),
        }
    }

    // ---- lines

    fn bill_lines(
        &mut self,
        id: DocId,
        cx: &mut Context<Self>,
        f: impl FnOnce(&mut Vec<Line>, &Settings, &Rates),
    ) {
        self.billing_do(cx, |s| {
            let st = b::settings(s);
            let r = b::rates(s);
            if let Some(mut q) = b::quote(s, id).cloned() {
                f(&mut q.lines, &st, &r);
                let what = crate::trf!("Quote {}", q.number);
                return b::save(s, q, &what);
            }
            if let Some(mut i) = b::invoice(s, id).cloned() {
                if i.issued() {
                    return Err(tr("An issued invoice is corrected by a credit note").to_owned());
                }
                f(&mut i.lines, &st, &r);
                let what = crate::trf!("Invoice {}", i.number);
                return b::save(s, i, &what);
            }
            Ok(())
        });
    }

    pub fn bill_line_move(&mut self, id: DocId, i: usize, by: isize, cx: &mut Context<Self>) {
        self.bill_lines(id, cx, |l, _, _| {
            let j = i as isize + by;
            if i < l.len() && j >= 0 && (j as usize) < l.len() {
                l.swap(i, j as usize);
            }
        });
    }
    /// La ligne `from` posée à la place `to` (glisser-déposer, Alt+↑ et Alt+↓ ; 19/12/2026).
    /// Rend la nouvelle place de la ligne (une section emmène ses lignes : `deplacer`).
    pub fn bill_line_move_to(
        &mut self,
        id: DocId,
        from: usize,
        to: usize,
        cx: &mut Context<Self>,
    ) -> usize {
        if from == to {
            return from;
        }
        let pos = std::cell::Cell::new(from);
        self.bill_lines(id, cx, |l, _, _| {
            pos.set(reelin_core::facturation::deplacer(l, from, to));
        });
        pos.get()
    }

    /// Alt (ou Ctrl) + ↑ / ↓ dans une ligne du devis : la ligne monte ou descend, et la saisie
    /// la suit (sa description reçoit le focus à sa nouvelle place). Une section passe avant ou
    /// après la section voisine, avec ses lignes.
    #[allow(clippy::too_many_arguments)]
    fn bill_line_key(
        &mut self,
        id: DocId,
        key: &str,
        i: usize,
        n: usize,
        ev: &gpui_kit::KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let m = &ev.keystroke.modifiers;
        let touche = ev.keystroke.key.as_str();
        if m.secondary(cx) && !m.alt && !m.shift && touche == "d" {
            self.bill_line_dup(id, i, cx);
            return true;
        }
        if !m.modified() {
            return self.bill_saisie_touche(id, key, (i, n), touche, window, cx);
        }
        if !(m.alt || m.control) || m.shift {
            return false;
        }
        let fin = self
            .session()
            .and_then(|s| {
                b::quote(s, id)
                    .map(|q| q.lines.clone())
                    .or_else(|| b::invoice(s, id).map(|f| f.lines.clone()))
            })
            .map(|l| reelin_core::facturation::fin_section(&l, i))
            .unwrap_or(i + 1);
        let j = match ev.keystroke.key.as_str() {
            "up" if i > 0 => i - 1,
            "down" if fin < n => fin,
            "up" | "down" => return true,
            _ => return false,
        };
        let j = self.bill_line_move_to(id, i, j, cx);
        let k = format!("{key}.{id}.l.{j}.desc");
        if let Some(input) = self
            .session()
            .and_then(|s| s.billing.ui.boxes.map.get(&k).map(|b| b.input.clone()))
        {
            input.update(cx, |st, cx| st.focus(window, cx));
        }
        true
    }

    /// Reelin (maquette « DevisEditeur2 ») : une bascule d'une ligne (offerte, sous-section, en
    /// option, total seul, saut de page, sans sous-total).
    pub fn bill_line_set(
        &mut self,
        id: DocId,
        i: usize,
        f: impl FnOnce(&mut Line) + 'static,
        cx: &mut Context<Self>,
    ) {
        self.bill_lines(id, cx, |l, _, _| {
            if let Some(x) = l.get_mut(i) {
                f(x);
            }
        });
    }

    /// Choisit la section dont le panneau s'ouvre à droite (aucune : le panneau se ferme).
    pub fn bill_section_choisir(
        &mut self,
        id: DocId,
        ligne: Option<String>,
        cx: &mut Context<Self>,
    ) {
        if let Some(s) = self.session() {
            s.billing.ui.section = ligne.map(|l| (id, l));
        }
        cx.notify();
    }

    pub fn bill_line_dup(&mut self, id: DocId, i: usize, cx: &mut Context<Self>) {
        self.bill_lines(id, cx, |l, _, _| {
            if let Some(x) = l.get(i).cloned() {
                l.insert(i + 1, Line { id: uid(), ..x });
            }
        });
    }
    pub fn bill_line_delete(&mut self, id: DocId, i: usize, cx: &mut Context<Self>) {
        self.bill_lines(id, cx, |l, _, _| {
            if i < l.len() {
                l.remove(i);
            }
        });
    }

    /// A line added from the picker (70c): an activity, a flat rate, the purchases to rebill,
    /// a text line, a section, a note.
    pub fn bill_add_line(&mut self, id: DocId, what: String, cx: &mut Context<Self>) {
        let rebill: Vec<(DocId, String, i64)> = self
            .session()
            .map(|s| {
                let project = b::quote(s, id)
                    .and_then(|q| q.project)
                    .or_else(|| b::invoice(s, id).and_then(|i| i.project));
                b::purchases(s)
                    .into_iter()
                    .filter(|p| {
                        p.rebill
                            && p.rebilled_on.is_none()
                            && p.project.is_some()
                            && p.project == project
                    })
                    .map(|p| {
                        (
                            p.id,
                            format!("{} — {}", p.supplier_name, p.description),
                            reelin_core::frais::prix_refacture(p),
                        )
                    })
                    .collect()
            })
            .unwrap_or_default();
        if let Some(s) = self.session() {
            s.billing.ui.menu = None;
            s.billing.ui.boxes.map.remove(&format!("add.{id}"));
        }
        // L'option choisie, s'il y en a une (L-09).
        let (what, option) = match what.split_once(OPTION) {
            Some((a, o)) => (a.to_owned(), o.to_owned()),
            None => (what, String::new()),
        };
        let cat = self
            .session()
            .map(|s| crate::catalogue::catalogue(s))
            .unwrap_or_default();
        // D-65 : la section d'une activité est son dossier du catalogue.
        let section = cat.section_de(&what);
        let Some(s) = self.session() else { return };
        let habit = super::bill_devis::habiller(s, id);
        let activite = ligne_activite(s, &what, &option);
        let cle = if b::quote(s, id).is_some() { "q" } else { "i" };
        // Une ligne à taper prend le clavier.
        if matches!(what.as_str(), "section" | "sous-section" | "note" | "text") {
            let n = b::quote(s, id)
                .map(|q| q.lines.len())
                .or_else(|| b::invoice(s, id).map(|i| i.lines.len()))
                .unwrap_or(0);
            s.billing.ui.focus_box = Some(format!("{cle}.{id}.l.{n}.desc"));
        }
        let mut empty_rebill = false;
        self.bill_lines(id, cx, |l, st, r| {
            let vat = st.charged_rate();
            let avant: std::collections::BTreeSet<String> =
                l.iter().map(|l| l.id.clone()).collect();
            match what.as_str() {
                "section" => l.push(Line {
                    id: uid(),
                    kind: LineKind::Section,
                    description: tr("Section").to_owned(),
                    ..Default::default()
                }),
                "sous-section" => l.push(Line {
                    id: uid(),
                    kind: LineKind::Section,
                    description: "Sous-section".to_owned(),
                    sous: true,
                    ..Default::default()
                }),
                "note" => l.push(Line {
                    id: uid(),
                    kind: LineKind::Note,
                    description: String::new(),
                    ..Default::default()
                }),
                "text" => l.push(Line {
                    id: uid(),
                    kind: LineKind::Text,
                    unit: Unit::Flat,
                    qty: 1000,
                    vat,
                    ..Default::default()
                }),
                "rebill" => {
                    empty_rebill = rebill.is_empty();
                    for (p, d, excl) in &rebill {
                        l.push(Line {
                            id: uid(),
                            kind: LineKind::Purchase(Some(*p)),
                            description: d.clone(),
                            unit: Unit::Flat,
                            qty: 1000,
                            price: *excl,
                            vat,
                            ..Default::default()
                        });
                    }
                }
                a => {
                    if let (Some(a), Some(line)) = (r.activity(a), activite) {
                        // Sous la section de son dossier du catalogue (D-65) ; une activité
                        // d'avant, sans dossier, garde sa section de la facturation.
                        let section = section.clone().or_else(|| {
                            (!a.section.is_empty()).then(|| (String::new(), a.section.clone()))
                        });
                        reelin_core::facturation::ranger_activite(
                            l,
                            line,
                            section.as_ref().map(|(o, n)| (o.as_str(), n.as_str())),
                        );
                    }
                }
            }
            // Prix, TVA et langue de la pièce, sur les seules lignes ajoutées.
            let rangs: Vec<usize> = (0..l.len())
                .filter(|&i| !avant.contains(&l[i].id))
                .collect();
            let mut neuves: Vec<Line> = rangs.iter().map(|&i| l[i].clone()).collect();
            habit(&mut neuves);
            for (i, n) in rangs.into_iter().zip(neuves) {
                l[i] = n;
            }
        });
        if empty_rebill {
            self.toast(tr("No purchase to rebill on this project"), cx);
        }
    }

    pub fn bill_doc_flag(&mut self, id: DocId, f: &'static str, cx: &mut Context<Self>) {
        self.billing_do(cx, |s| {
            if let Some(mut q) = b::quote(s, id).cloned() {
                match f {
                    "debits" => q.vat_on_debits = !q.vat_on_debits,
                    "goods" => q.operation = Operation::Goods,
                    "services" => q.operation = Operation::Services,
                    "both" => q.operation = Operation::Both,
                    _ => {}
                }
                let what = crate::trf!("Quote {}", q.number);
                return b::save(s, q, &what);
            }
            if let Some(mut i) = b::invoice(s, id).cloned() {
                if i.issued() {
                    return Err(tr("An issued invoice is corrected by a credit note").to_owned());
                }
                match f {
                    "debits" => i.vat_on_debits = !i.vat_on_debits,
                    "goods" => i.operation = Operation::Goods,
                    "services" => i.operation = Operation::Services,
                    "both" => i.operation = Operation::Both,
                    _ => {}
                }
                let what = crate::trf!("Invoice {}", i.number);
                return b::save(s, i, &what);
            }
            if let Some(mut p) = b::purchase(s, id).cloned() {
                if f == "rebill" {
                    p.rebill = !p.rebill;
                }
                let what = p.supplier_name.clone();
                return b::save(s, p, &what);
            }
            Ok(())
        });
    }
}

/// Graph's sendMail with the PDF attached; the token renewed for Mail.Send.
fn send_mail(
    m: cleis_core::mailbox::Mailbox,
    e: &crate::cloud::Endpoints,
    to: &str,
    subject: &str,
    body: &str,
    name: &str,
    pdf: &[u8],
) -> Result<(), String> {
    let g =
        crate::cloud::refresh_scoped(e, &m.refresh, "offline_access Mail.Send Mail.Send.Shared")
            .map_err(|_| {
                tr("Sign in again in Settings › Server to allow sending e-mail").to_owned()
            })?;
    let msg = serde_json::json!({
        "message": {
            "subject": subject,
            "body": { "contentType": "Text", "content": body },
            "toRecipients": to.split([',', ';']).map(str::trim).filter(|a| !a.is_empty()).map(|a| serde_json::json!({ "emailAddress": { "address": a } })).collect::<Vec<_>>(),
            "attachments": [{
                "@odata.type": "#microsoft.graph.fileAttachment",
                "name": name,
                "contentType": "application/pdf",
                "contentBytes": data_encoding::BASE64.encode(pdf),
            }],
        },
        "saveToSentItems": true,
    });
    let api = m.api.trim_end_matches('/');
    crate::cloud::graph(
        "POST",
        &format!("{api}{}/sendMail", m.base()),
        &g.token,
        Some(&msg),
    )
    .map(|_| ())
}

/// A document's file name and PDF (an invoice's carries its Factur-X).
///
/// Une facture émise rend le PDF rangé à son émission, au bit près.
pub fn pdf_of(s: &Session, id: DocId) -> Option<(String, Vec<u8>)> {
    if let Some((fichier, nom)) = b::invoice(s, id).and_then(|i| i.pdf.clone()) {
        let lu = lire_fichier(s, b::space(s)?, &fichier)?;
        return Some((nom, lu));
    }
    match rendu(s, id, false)? {
        Rendu::Pdf(name, pdf) => Some((name, pdf)),
        Rendu::Pages(..) => None,
    }
}

/// Range le PDF d'une facture qui vient d'être émise : l'habillage, les mentions ou les CGV
/// peuvent changer ensuite, la facture envoyée reste celle-là.
fn geler_pdf(s: &mut Session, id: DocId) -> Result<(), String> {
    let Some(mut inv) = b::invoice(s, id)
        .filter(|i| i.issued() && i.pdf.is_none())
        .cloned()
    else {
        return Ok(());
    };
    let (Some(sp), Some((nom, octets))) = (b::space(s), pdf_of(s, id)) else {
        return Ok(());
    };
    inv.pdf = Some(ranger_fichier(s, sp, &nom, &octets)?);
    b::write(s, inv)
}

/// Les morceaux du PDF rangé d'une facture restés sur le serveur (L-11).
pub fn pdf_absent(s: &Session, id: DocId) -> Vec<String> {
    b::invoice(s, id)
        .and_then(|i| i.pdf.as_ref())
        .and_then(|(f, _)| serde_json::from_str::<PageId>(&format!("\"{f}\"")).ok())
        .map(|f| crate::org::morceaux_absents(s, f))
        .unwrap_or_default()
}

/// Un fichier scellé de l'espace `sp`, ouvert ; `None` s'il n'est pas (tout) arrivé.
pub fn lire_fichier(s: &Session, sp: cleis_core::SpaceId, id: &str) -> Option<Vec<u8>> {
    let file = serde_json::from_str::<PageId>(&format!("\"{id}\"")).ok()?;
    let key = s.vault.blob_key(sp).ok()?;
    let mut octets = vec![];
    let mut n = 0;
    while let Ok(Some((_, scelle))) = s.vault.sealed_blob(file, n) {
        octets.extend(key.open(file, n, &scelle).ok()?);
        n += 1;
    }
    (!octets.is_empty()).then_some(octets)
}

/// The pages of a quote or an invoice, as its PDF draws them (the preview, 18/12/2026).
pub fn pages_of(s: &Session, id: DocId) -> Option<Apercu> {
    match rendu(s, id, true)? {
        Rendu::Pages(p) => Some(p),
        Rendu::Pdf(..) => None,
    }
}

/// Les pages d'un document et les fichiers de police de sa marque.
pub type Apercu = (
    reelin_docs::facture::Pages,
    [Option<std::sync::Arc<[u8]>>; 2],
);

enum Rendu {
    Pdf(String, Vec<u8>),
    Pages(Apercu),
}

/// L'habillage du dossier d'une pièce, sinon celui d'Alunites.
fn habit_de(s: &Session, project: Option<reelin_core::ids::PageId>) -> Option<&Habillage> {
    let ui = &s.billing.ui;
    project
        .and_then(|p| ui.habillages.get(&p.0.to_string()))
        .or(ui.habillage_defaut.as_ref())
}

/// Reelin : l'habillage d'un document de `project`, en français ou en anglais.
fn en_tete<'a>(
    s: &'a Session,
    st: &Settings,
    project: Option<reelin_core::ids::PageId>,
) -> Option<crate::bill_pdf::EnTete<'a>> {
    let h = habit_de(s, project)?;
    let fr = st.doc_language != "en";
    let dossier = match (h.dossier.is_empty(), h.responsable.is_empty(), fr) {
        (true, _, _) => String::new(),
        (false, true, true) => format!("Dossier {}", h.dossier),
        (false, true, false) => format!("Project {}", h.dossier),
        (false, false, true) => format!("Dossier {} · Responsable : {}", h.dossier, h.responsable),
        (false, false, false) => format!("Project {} · Manager: {}", h.dossier, h.responsable),
    };
    let forme = match (st.legal_form.is_empty(), st.capital.is_empty(), fr) {
        (true, true, _) => String::new(),
        (false, true, _) => st.legal_form.clone(),
        (true, false, true) => format!("Capital de {}", st.capital),
        (true, false, false) => format!("Capital {}", st.capital),
        (false, false, true) => format!("{} au capital de {}", st.legal_form, st.capital),
        (false, false, false) => format!("{} with a capital of {}", st.legal_form, st.capital),
    };
    let adresse = st
        .address
        .split('\n')
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join(", ");
    let legal = [
        st.legal_name.clone(),
        forme,
        match (st.siren.is_empty(), st.rcs.is_empty()) {
            (true, _) => String::new(),
            (false, true) => format!("SIREN {}", st.siren),
            (false, false) => format!("SIREN {} · RCS {}", st.siren, st.rcs),
        },
        if st.vat_number.is_empty() {
            String::new()
        } else {
            format!("{} {}", if fr { "TVA" } else { "VAT" }, st.vat_number)
        },
        adresse,
    ]
    .into_iter()
    .filter(|x| !x.is_empty())
    .collect::<Vec<_>>()
    .join(" · ");
    let pied = [h.mention.as_str(), h.pied.as_str()]
        .into_iter()
        .filter(|x| !x.is_empty())
        .collect::<Vec<_>>()
        .join(" · ");
    Some(crate::bill_pdf::EnTete {
        logo: h.logo.clone(),
        polices: [h.polices[0].as_deref(), h.polices[1].as_deref()],
        mention: &h.mention,
        couleur: h.couleur,
        dossier,
        pied,
        legal,
        cgv: &h.cgv,
        emetteur: if fr { "Émetteur" } else { "Issuer" }.into(),
        cgv_titre: if fr {
            "Conditions générales de vente"
        } else {
            "Terms and conditions"
        }
        .into(),
        marque_de: marque_de(st, &h.marque, fr),
        capital: match (st.legal_form.is_empty(), st.capital.is_empty(), fr) {
            (_, true, _) => String::new(),
            (true, false, true) => format!("Capital de {}", st.capital),
            (true, false, false) => format!("Capital {}", st.capital),
            (false, false, true) => format!("{} au capital de {}", st.legal_form, st.capital),
            (false, false, false) => {
                format!("{} with a capital of {}", st.legal_form, st.capital)
            }
        },
        rcs: if st.rcs.is_empty() {
            String::new()
        } else {
            format!("RCS {}", st.rcs)
        },
    })
}

/// Maquette « PdfMentions » : « Superficiel est une marque d'Alunites SAS » (la marque n'est
/// pas une personne morale : c'est la société qui facture). Vide sans marque.
pub fn marque_de(st: &Settings, marque: &str, fr: bool) -> String {
    let marque = marque.trim();
    if marque.is_empty() || st.legal_name.trim().is_empty() {
        return String::new();
    }
    let nom = st.legal_name.trim();
    let societe = if st.legal_form.is_empty() || nom.ends_with(st.legal_form.trim()) {
        nom.to_owned()
    } else {
        format!("{nom} {}", st.legal_form.trim())
    };
    if fr {
        let de = if societe
            .chars()
            .next()
            .is_some_and(|c| "AEIOUYÉÈÊÀÂaeiouyéèêàâ".contains(c))
        {
            "d'"
        } else {
            "de "
        };
        format!("{marque} est une marque {de}{societe}")
    } else {
        format!("{marque} is a brand of {societe}")
    }
}

/// Ce qu'une pièce imprime ; les mots, les montants et les quantités suivent sa langue.
pub struct Piece<'a> {
    pub titre: String,
    pub numero: &'a str,
    pub date: String,
    /// « Échéance le … », « Livraison attendue le … » ; vide : rien.
    pub quand: String,
    pub societe: &'a Settings,
    pub tiers: &'a Party,
    /// « Client », « Fournisseur ».
    pub tiers_titre: &'a str,
    pub lignes: &'a [Line],
    pub notes: &'a str,
    pub mentions: Vec<String>,
    pub en_tete: Option<crate::bill_pdf::EnTete<'a>>,
    pub remise: u32,
    pub objet: &'a str,
    pub introduction: &'a str,
}

impl Piece<'_> {
    /// Donne la pièce mise en page à `f`.
    fn imprimer<R>(self, f: impl FnOnce(&crate::bill_pdf::Printed) -> R) -> R {
        let cur = self.societe.currency.as_str();
        let unit = |u: Unit| {
            tr(match u {
                Unit::Day => "day",
                Unit::Hour => "hour",
                Unit::Flat => "flat",
            })
            .to_owned()
        };
        f(&crate::bill_pdf::Printed {
            title: self.titre,
            number: self.numero,
            date: self.date,
            when: self.quand,
            company: self.societe,
            client: self.tiers,
            lines: self.lignes,
            labels: crate::bill_pdf::Labels {
                client: self.tiers_titre.to_owned(),
                description: tr("Description").to_owned(),
                unit: tr("Unit").to_owned(),
                qty: tr("Qty").to_owned(),
                price: tr("Unit price").to_owned(),
                discount: tr("Discount").to_owned(),
                total: tr("Total excl. VAT").to_owned(),
                excl: tr("Total excl. VAT").to_owned(),
                vat: tr("VAT").to_owned(),
                incl: tr("Total incl. VAT").to_owned(),
                page: tr("Page").to_owned(),
                siren: "SIREN".into(),
                vat_number: tr("VAT number").to_owned(),
                iban: "IBAN".into(),
                remise: tr("Discount on the quote").to_owned(),
                apres_remise: tr("Total excl. VAT after discount").to_owned(),
                options: tr("Options not included").to_owned(),
                offert: tr("Free line").to_owned(),
                sous_total: tr("Subtotal").to_owned(),
                en_option: tr("optional").to_owned(),
                excl_court: tr("excl. VAT").to_owned(),
            },
            notes: self.notes,
            mentions: self.mentions,
            currency: cur,
            money: &|c| crate::format::money_cents(c, cur),
            qty: &b::qty_text,
            unit: &unit,
            pct: &b::pct_text,
            en_tete: self.en_tete,
            remise: self.remise,
            objet: self.objet,
            introduction: self.introduction,
        })
    }

    pub fn pdf(self, jointe: Option<reelin_docs::facture::Jointe>) -> Vec<u8> {
        self.imprimer(|p| crate::bill_pdf::document(p, jointe))
    }
}

/// Reelin, organisation d'essai (D-60) : le document le dit, sur le titre et dans les mentions.
fn titre_piece(essai: bool, t: &str) -> String {
    if essai {
        format!("{t} · ESSAI")
    } else {
        t.to_owned()
    }
}
fn mentions_essai(essai: bool) -> Vec<String> {
    essai
        .then(|| "Document d'essai, sans valeur".to_owned())
        .into_iter()
        .collect()
}

/// Les lignes telles qu'elles s'impriment : une provision le dit (D-67).
fn a_imprimer(lignes: &[Line]) -> Vec<Line> {
    lignes
        .iter()
        .cloned()
        .map(|mut l| {
            if l.provision {
                l.description = format!("{} ({})", l.description, tr("provisional"));
            }
            l
        })
        .collect()
}

/// Les mentions qui tiennent au client et à la devise (D-64, D-67).
fn mentions_piece(
    m: &mut Vec<String>,
    st: &Settings,
    (p, op): (&Party, Operation),
    lignes: &[Line],
    (devise, cours, tva_eur): (&str, i64, i64),
) {
    let en = st.doc_language == "en";
    if st.regime != Regime::Franchise {
        let x = if en {
            p.regime.mention_anglaise(op, &p.mention_tva)
        } else {
            p.regime.mention(op, &p.mention_tva)
        };
        m.extend((!x.is_empty()).then_some(x));
    }
    if devise != "EUR" && cours > 0 {
        let c = reelin_core::devises::cours_fr(cours);
        m.push(crate::trf!("Exchange rate: 1 € = {} {}", c, devise));
        if tva_eur != 0 {
            m.push(crate::trf!(
                "VAT in euros: {}",
                crate::format::money_cents(tva_eur, "EUR")
            ));
        }
    }
    if lignes.iter().any(|l| l.provision) {
        m.push(tr("Provisions are adjusted on receipts if the difference is significant").into());
    }
}

fn rendu(s: &Session, id: DocId, pages: bool) -> Option<Rendu> {
    let mut st = b::settings(s);
    st.currency = super::bill_devis::devise_de(s, id);
    let langue = b::quote(s, id)
        .map(|q| q.langue.clone())
        .or_else(|| b::invoice(s, id).map(|i| i.langue.clone()))
        .unwrap_or_default();
    if !langue.is_empty() {
        st.doc_language = langue;
    }
    // Written in the documents' language, whatever the interface's (11/12/2026).
    let _lang = crate::i18n::scoped(&st.doc_language);
    st.payment_terms = b::doc_default(&st.payment_terms);
    st.penalties = b::doc_default(&st.penalties);
    let st = st;
    let mut m = mentions_essai(s.essai);
    if st.regime == Regime::Franchise {
        m.push(tr("VAT not applicable, art. 293 B of the CGI").to_owned());
    }
    let projet = b::quote(s, id)
        .map(|q| q.project)
        .or_else(|| b::invoice(s, id).map(|i| i.project))
        .flatten();
    let rendre = |p: Piece, numero: &str, jointe: Option<reelin_docs::facture::Jointe>| {
        if pages {
            let polices = habit_de(s, projet)
                .map(|h| h.polices.clone())
                .unwrap_or_default();
            Rendu::Pages((p.imprimer(crate::bill_pdf::pages), polices))
        } else {
            Rendu::Pdf(format!("{numero}.pdf"), p.pdf(jointe))
        }
    };
    if let Some(q) = b::quote(s, id) {
        m.push(b::operation_mention(q.operation));
        mentions_piece(
            &mut m,
            &st,
            (&q.client, q.operation),
            &q.lines,
            (q.devise(), q.cours, q.totaux_eur().vat_total()),
        );
        let lignes = a_imprimer(&q.lines);
        if q.deposit > 0 {
            m.push(crate::trf!("Deposit on signature: {} %", q.deposit));
        }
        if !q.payment.is_empty() {
            m.push(crate::trf!("Payment: {}", q.payment));
        }
        let p = Piece {
            titre: titre_piece(s.essai, tr("Quote")),
            numero: &q.number,
            date: b::full_day(q.date),
            quand: crate::trf!(
                "Valid until {}",
                b::full_day(q.date + i64::from(q.valid_days))
            ),
            societe: &st,
            tiers: &q.client,
            tiers_titre: tr("Client"),
            lignes: &lignes,
            notes: &q.notes,
            mentions: m,
            en_tete: en_tete(s, &st, q.project),
            remise: q.remise,
            objet: &q.objet,
            introduction: &q.introduction,
        };
        return Some(rendre(p, &q.number, None));
    }
    let i = b::invoice(s, id)?;
    m.push(b::operation_mention(i.operation));
    mentions_piece(
        &mut m,
        &st,
        (&i.client, i.operation),
        &i.lines,
        (i.devise(), i.cours, i.totaux_eur().vat_total()),
    );
    let lignes = a_imprimer(&i.lines);
    if i.vat_on_debits {
        m.push(tr("Option for paying VAT on debits").to_owned());
    }
    m.push(crate::trf!(
        "Payment: {} — due {}",
        st.payment_terms,
        b::full_day(i.due)
    ));
    m.push(crate::trf!("Late penalties: {}", st.penalties));
    if !st.escompte.is_empty() {
        m.push(st.escompte.clone());
    }
    let corrige = corrigee(s, i);
    if let Some(o) = corrige {
        m.push(crate::trf!("Corrects invoice {}", o.number));
    }
    if !i.client.purchase_order.is_empty() {
        m.push(crate::trf!("Purchase order: {}", i.client.purchase_order));
    }
    let numero = if i.number.is_empty() {
        tr("Draft")
    } else {
        &i.number
    };
    let p = Piece {
        titre: titre_piece(
            s.essai,
            match i.kind {
                InvoiceKind::Credit(_) => tr("Credit note"),
                InvoiceKind::Deposit(_) => tr("Deposit invoice"),
                _ => tr("Invoice"),
            },
        ),
        numero,
        date: b::full_day(i.date),
        quand: if i.is_credit() {
            String::new()
        } else {
            crate::trf!("Due {}", b::full_day(i.due))
        },
        societe: &st,
        tiers: &i.client,
        tiers_titre: tr("Client"),
        lignes: &lignes,
        notes: &i.notes,
        mentions: m,
        en_tete: en_tete(s, &st, i.project),
        remise: 0,
        objet: "",
        introduction: "",
    };
    Some(rendre(
        p,
        numero,
        i.issued().then_some((
            i,
            &st,
            corrige,
            habit_de(s, i.project).map_or("", |h| &h.marque),
        )),
    ))
}

/// La facture qu'un avoir corrige.
pub fn corrigee<'a>(s: &'a Session, i: &Invoice) -> Option<&'a Invoice> {
    match i.kind {
        InvoiceKind::Credit(of) => b::invoice(s, of),
        _ => None,
    }
}

/// Le bon de commande à envoyer au fournisseur : sans IBAN ni conditions de vente, qui ne
/// concernent que les clients. Refusé tant qu'il manque l'essentiel.
pub fn pdf_commande(
    s: &Session,
    c: &crate::commandes::Commande,
) -> Result<(String, Vec<u8>), String> {
    for (vide, quoi) in [
        (c.fournisseur_nom.trim().is_empty(), "le fournisseur"),
        (c.objet.trim().is_empty(), "l'objet"),
        (c.ht == 0, "le montant"),
    ] {
        if vide {
            return Err(format!("Indiquez d'abord {quoi} de la commande"));
        }
    }
    let st = Settings {
        iban: String::new(),
        bic: String::new(),
        doc_language: "fr".into(),
        ..b::settings(s)
    };
    let _lang = crate::i18n::scoped("fr");
    let mut tiers = b::party_of(s, c.fournisseur.c());
    tiers.name = c.fournisseur_nom.clone();
    let ligne = Line {
        id: c.id.clone(),
        kind: LineKind::Text,
        description: c.objet.clone(),
        unit: Unit::Flat,
        qty: 1000,
        price: c.ht,
        vat: c.tva,
        ..Default::default()
    };
    let mut mentions = mentions_essai(s.essai);
    mentions.push(format!("Rappelez le numéro {} sur votre facture", c.numero));
    if !st.siren.is_empty() {
        mentions.push(format!(
            "Facture à adresser à {}, SIREN {}",
            st.legal_name, st.siren
        ));
    }
    let pdf = Piece {
        titre: titre_piece(s.essai, "Bon de commande"),
        numero: &c.numero,
        date: b::full_day(c.date),
        quand: c
            .livraison
            .map(|j| format!("Livraison attendue le {}", b::full_day(j)))
            .unwrap_or_default(),
        societe: &st,
        tiers: &tiers,
        tiers_titre: "Fournisseur",
        lignes: &[ligne],
        notes: "",
        mentions,
        en_tete: en_tete(s, &st, c.projet).map(|e| crate::bill_pdf::EnTete { cgv: "", ..e }),
        remise: 0,
        objet: "",
        introduction: "",
    }
    .pdf(None);
    Ok((format!("{}.pdf", c.numero), pdf))
}

// ------------------------------------------------------------------ quotes (70c)

pub fn quotes(s: &Session, t: &Tokens, cx: &mut Context<SocleApp>) -> Div {
    let q = query(s, "quotes", cx);
    let liste = s.billing.ui.liste;
    let mut qs: Vec<&Quote> = b::quotes(s)
        .into_iter()
        .filter(|x| liste.garde_devis(x))
        .filter(|x| {
            q.is_empty()
                || cleis_core::text::fold(&x.number).contains(&q)
                || cleis_core::text::fold(&x.title).contains(&q)
                || cleis_core::text::fold(x.client.shown_name()).contains(&q)
        })
        .collect();
    qs.sort_by_key(|x| std::cmp::Reverse((x.date, x.created)));
    let cols = [
        col(140.),
        FILL,
        col(180.),
        col(100.),
        col(110.),
        num(120.),
        num(120.),
    ];
    let mut list = div().flex().flex_col().child(head_row(
        t,
        &cols,
        &[
            "Number",
            "Title",
            "Client",
            "Date",
            "Status",
            "Excl. VAT",
            "Incl. VAT",
        ],
    ));
    for x in &qs {
        let id = x.id;
        let tt = x.totals();
        list = list.child(
            row_of(format!("bill-quote-{id}"), t, false)
                .when(!x.objet.trim().is_empty(), |d| d.h(px(46.)))
                .on_mouse_down(
                    gpui_kit::MouseButton::Right,
                    on_right(BillTarget::Quote(id), cx),
                )
                .child(cell(
                    cols[0],
                    div().font_weight(W_MEDIUM).child(x.number.clone()),
                ))
                .child(cell(cols[1], titre_et_objet(x, t)))
                .child(cell(
                    cols[2],
                    div()
                        .text_color(t.text_muted)
                        .child(x.client.shown_name().to_owned()),
                ))
                .child(cell(
                    cols[3],
                    div().text_color(t.text_muted).child(b::short_day(x.date)),
                ))
                .child(cell(cols[4], super::bill_projects::quote_chip(t, x.status)))
                .child(cell(
                    cols[5],
                    b::whole(tt.excl, &super::bill_devis::devise_de(s, id)),
                ))
                .child(cell(
                    cols[6],
                    div()
                        .text_color(t.text_muted)
                        .child(b::whole(tt.incl, &super::bill_devis::devise_de(s, id))),
                ))
                .on_click(cx.listener(move |this, _, _, cx| this.bill_go(View::Quote(id), cx)))
                .test_support(),
        );
    }
    if qs.is_empty() {
        list = list.child(
            div()
                .p(px(16.))
                .text_color(t.text_faint)
                .child(tr("No quote yet")),
        );
    }
    div()
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .child(toolbar(
            t,
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(super::billing::bouton_creer(
                    "bill-new-quote",
                    "Nouveau devis",
                    t,
                    cx,
                ))
                .child(search(s, "quotes", "Search quotes", t, cx)),
            div(),
            cx,
        ))
        .child(crate::scroll::area(
            "bill-quotes",
            &s.scrolls,
            div()
                .id("bill-quotes")
                .flex_1()
                .overflow_y_scroll()
                .p(px(12.))
                .child(list),
            t,
            cx,
        ))
}

/// A document's lines: editable boxes, or the text as printed.
/// Une ligne du devis ou de la facture glissée par sa poignée (19/12/2026).
pub struct LigneGlissee {
    pub doc: DocId,
    pub from: usize,
    pub nom: SharedString,
}

fn lines_table(
    s: &Session,
    id: DocId,
    lines: &[Line],
    key: &str,
    edit: bool,
    t: &Tokens,
    cx: &mut Context<SocleApp>,
) -> Div {
    let cur = super::bill_devis::devise_de(s, id);
    // Une facture s'ouvre à côté de sa liste : colonnes plus serrées, et les chiffres passent
    // sous la description, d'un bloc, quand la place manque pour la lire en entier.
    let etroit = key == "i";
    let cols = if etroit {
        [FILL, col(96.), num(50.), num(98.), num(64.), num(110.)]
    } else {
        [FILL, col(96.), num(84.), num(120.), num(84.), num(130.)]
    };
    let ranger =
        |ligne: gpui_kit::Stateful<Div>, description: Div, large: f32, chiffres: Vec<Div>| {
            if etroit {
                let w: f32 = cols.iter().filter_map(|c| c.w).sum();
                ligne.flex_wrap().child(description.min_w(px(large))).child(
                    div()
                        .flex()
                        .items_center()
                        .flex_none()
                        .w(px(w))
                        .ml_auto()
                        .children(chiffres),
                )
            } else {
                ligne.child(description).children(chiffres)
            }
        };
    let titres = [
        "Description",
        "Unit",
        "Qty",
        "Unit price",
        "Discount",
        "Total excl. VAT",
    ];
    let mut noms = cols
        .iter()
        .zip(titres)
        .map(|(c, n)| cell(*c, crate::i18n::tr_owned(n)));
    let description = noms.next().expect("six colonnes");
    let mut d = div().flex().flex_col().child(ranger(
        div()
            .id("bl-tete")
            .min_h(px(32.))
            .flex()
            .items_center()
            .border_b_1()
            .border_color(t.line)
            .text_size(TEXT_SM)
            .text_color(t.text_muted),
        description,
        140.,
        noms.collect(),
    ));
    let n = lines.len();
    let accent = t.focus;
    // Reelin (maquette « DevisEditeur2 », 19/12/2026) : les lignes d'une section repliée sont
    // cachées dans l'éditeur (pas dans le PDF) ; les lignes sont en retrait sous leur section.
    let replie = |l: &Line| {
        s.prefs
            .folded_sections
            .contains(&format!("devis-replie:{}", l.id))
    };
    let mut cache = vec![false; n];
    let mut en_option = vec![false; n];
    for (k, l) in lines.iter().enumerate() {
        if l.kind == LineKind::Section {
            let fin = rf::fin_section(lines, k);
            if replie(l) {
                cache[k + 1..fin].iter_mut().for_each(|c| *c = true);
            }
            if l.option {
                en_option[k..fin].iter_mut().for_each(|c| *c = true);
            }
        }
    }
    let (cat, tarifs) = (crate::catalogue::catalogue(s), b::rates(s));
    let choisie = s
        .billing
        .ui
        .section
        .as_ref()
        .filter(|(d, _)| *d == id)
        .map(|(_, l)| l.clone());
    for (i, l) in lines.iter().enumerate() {
        if cache[i] {
            continue;
        }
        let retrait = px(match rf::section_de(lines, i).map(|k| lines[k].sous) {
            _ if l.kind == LineKind::Section => {
                if l.sous {
                    16.
                } else {
                    0.
                }
            }
            Some(true) => 32.,
            Some(false) => 16.,
            None => 0.,
        });
        let gris = en_option[i];
        let k = |f: &str| format!("{key}.{id}.l.{i}.{f}");
        let rowid = SharedString::from(format!("bl-{i}"));
        let cle = key.to_owned();
        let base = div()
            .id(rowid)
            .flex()
            .items_center()
            .min_h(px(34.))
            .border_b_1()
            .border_color(t.line)
            .group("bline")
            .on_mouse_down(
                gpui_kit::MouseButton::Right,
                on_right(BillTarget::Line(id, i), cx),
            )
            // 19/12/2026 : déplacer une ligne sans passer par le clic droit.
            .when(edit, |d| {
                d.capture_key_down(cx.listener(
                    move |this, ev: &gpui_kit::KeyDownEvent, window, cx| {
                        if this.bill_line_key(id, &cle, i, n, ev, window, cx) {
                            cx.stop_propagation();
                        }
                    },
                ))
                .drag_over::<LigneGlissee>(move |d, g, _, _| {
                    if g.from == i {
                        d
                    } else if g.from > i {
                        d.border_t_2().border_color(accent)
                    } else {
                        d.border_b_2().border_color(accent)
                    }
                })
                .on_drop(cx.listener(move |this, g: &LigneGlissee, _, cx| {
                    cx.stop_propagation();
                    if g.doc == id {
                        this.bill_line_move_to(id, g.from, i, cx);
                    }
                }))
            });
        let nom: SharedString = if l.description.trim().is_empty() {
            "Ligne".into()
        } else {
            l.description.clone().into()
        };
        let ghost_t = t.clone();
        let grip = div()
            .id(SharedString::from(format!("bl-grip-{i}")))
            .w(px(14.))
            .flex_none()
            .invisible()
            .group_hover("bline", |d| d.visible())
            .when(edit, |d| d.cursor_grab())
            .child(icon("grip", 12., t.text_faint))
            .tooltip(tip(if edit {
                "Glisser pour déplacer · Alt+↑ / Alt+↓ · clic droit : dupliquer, supprimer"
            } else {
                tr("Right click: move, duplicate, delete")
            }))
            .when(edit, |d| {
                d.on_drag(
                    LigneGlissee {
                        doc: id,
                        from: i,
                        nom,
                    },
                    move |g, _, _, cx| {
                        let (l, tt) = (g.nom.clone(), ghost_t.clone());
                        cx.new(|_| super::dnd::TabGhost(l, tt))
                    },
                )
            });
        let ouvrir_zone = {
            let app = cx.entity().downgrade();
            move |_: &gpui_kit::ClickEvent, _: &mut Window, cx: &mut gpui_kit::App| {
                cx.stop_propagation();
                app.update(cx, |this, cx| {
                    this.bill_dialog(Some(Dialog::Descriptif(id, i)), cx)
                })
                .ok();
            }
        };
        // Toujours en entier : dans une case d'une ligne, un texte long serait coupé.
        let descriptif = |decalage: f32| -> Option<AnyElement> {
            (!l.texte.is_empty()).then(|| {
                div()
                    .id(SharedString::from(format!("bl-texte-{i}")))
                    .pl(retrait + px(decalage))
                    .pr(px(8.))
                    .pb(px(6.))
                    .text_size(TEXT_SM)
                    .text_color(t.text_muted)
                    .whitespace_normal()
                    .when(edit, |d| {
                        d.cursor_pointer()
                            .tooltip(tip("Modifier le descriptif"))
                            .on_click(ouvrir_zone.clone())
                    })
                    .child(l.texte.clone())
                    .into_any_element()
            })
        };
        match l.kind {
            LineKind::Section => {
                if l.saut {
                    d = d.child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .py(px(6.))
                            .text_size(TEXT_XS)
                            .text_color(t.text_faint)
                            .child(
                                div()
                                    .flex_1()
                                    .h(px(1.))
                                    .border_t_1()
                                    .border_dashed()
                                    .border_color(t.line_strong),
                            )
                            .child(tr("Page break"))
                            .child(
                                div()
                                    .flex_1()
                                    .h(px(1.))
                                    .border_t_1()
                                    .border_dashed()
                                    .border_color(t.line_strong),
                            ),
                    );
                }
                let ouverte = !replie(l);
                let cle_repli = format!("devis-replie:{}", l.id);
                let chevron = div()
                    .id(SharedString::from(format!("bl-chev-{i}")))
                    .flex_none()
                    .w(px(16.))
                    .h(px(20.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .rounded(RADIUS_SM)
                    .hover(|e| e.bg(t.surface_hover))
                    .child(icon(
                        if ouverte { "chevron" } else { "chevronR" },
                        12.,
                        t.text_muted,
                    ))
                    .tooltip(tip(if ouverte {
                        "Replier la section"
                    } else {
                        "Déplier la section"
                    }))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        let k = cle_repli.clone();
                        this.update_prefs(
                            |p| {
                                if !p.folded_sections.remove(&k) {
                                    p.folded_sections.insert(k);
                                }
                            },
                            cx,
                        );
                    }));
                let badge = |txt: &'static str| {
                    div()
                        .flex_none()
                        .px(px(6.))
                        .rounded(RADIUS_SM)
                        .bg(t.chrome)
                        .border_1()
                        .border_color(t.line)
                        .text_size(TEXT_XS)
                        .text_color(t.text_muted)
                        .child(tr(txt))
                };
                let est_choisie = choisie.as_deref() == Some(l.id.as_str());
                let ligne_id = l.id.clone();
                let titre = div()
                    .flex_1()
                    .min_w_0()
                    .font_weight(W_STRONG)
                    .when(!l.sous, |d| d.text_size(TEXT_LG))
                    .child(if edit {
                        bare_box(s, k("desc"), &l.description, "Section", t)
                    } else {
                        l.description.clone().into_any_element()
                    });
                d = d.child(
                    base.pt(px(if l.sous { 2. } else { 8. }))
                        .when(est_choisie, |d| d.bg(t.chrome))
                        .when(edit, |d| {
                            d.on_mouse_down(
                                gpui_kit::MouseButton::Left,
                                cx.listener(move |this, _, _, cx| {
                                    this.bill_section_choisir(id, Some(ligne_id.clone()), cx)
                                }),
                            )
                        })
                        .child(grip)
                        .child(chevron)
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .pl(retrait)
                                .pr(px(8.))
                                .flex()
                                .items_center()
                                .gap(px(8.))
                                .child(titre)
                                .when(l.option, |d| d.child(badge("Optional section")))
                                .when(l.total_seul, |d| d.child(badge("Total only")))
                                .when(l.discount > 0, |d| {
                                    d.child(
                                        div()
                                            .flex_none()
                                            .text_size(TEXT_XS)
                                            .text_color(t.text_muted)
                                            .child(format!("− {}", b::pct_text(l.discount))),
                                    )
                                }),
                        )
                        .when(!l.sans_sous_total, |d| {
                            d.child(cell(
                                cols[5],
                                div()
                                    .font_weight(W_STRONG)
                                    .child(crate::format::money_cents(
                                        rf::sous_total(lines, i),
                                        &cur,
                                    )),
                            ))
                        }),
                );
                if let Some(x) = descriptif(30.) {
                    d = d.child(x);
                }
            }
            LineKind::Note => {
                d = d.child(
                    base.child(grip).child(cell(
                        FILL,
                        div()
                            .pl(retrait)
                            .text_color(t.text_muted)
                            .w_full()
                            .child(if edit {
                                bare_box(s, k("desc"), &l.description, "Note", t)
                            } else {
                                l.description.clone().into_any_element()
                            }),
                    )),
                );
            }
            _ => {
                let unit_label = crate::i18n::tr_owned(l.unit.label());
                let unit: AnyElement = if edit {
                    div()
                        .w_full()
                        .child(select_bare(
                            format!("bl-unit-{i}"),
                            s,
                            t,
                            unit_label,
                            Field::LineUnit(id, i),
                            cx,
                        ))
                        .into_any_element()
                } else {
                    div()
                        .text_color(t.text_muted)
                        .child(unit_label)
                        .into_any_element()
                };
                let val = |f: &str, v: String, ph: &'static str| -> AnyElement {
                    if edit {
                        div()
                            .w_full()
                            .flex()
                            .justify_end()
                            .child(num_box(s, k(f), &v, ph, t))
                            .into_any_element()
                    } else {
                        div().child(v).into_any_element()
                    }
                };
                // D-72 et L-01 (21/12/2026) : une ligne d'activité garde le nom et le prix du
                // catalogue ; on change d'activité, d'option, de quantité ou de remise. Un prix
                // encadré se change (L-07).
                let fiche = match &l.kind {
                    LineKind::Activity(a) => cat.fiche(a),
                    _ => None,
                };
                let activite = matches!(l.kind, LineKind::Activity(_));
                let prix_fixe = l.accord || activite && !fiche.is_some_and(|f| f.encadree());
                let options = edit && fiche.is_some_and(|f| !f.options.is_empty());
                // D-66 : le code de l'activité, à côté de son nom.
                let code = fiche.map(|f| f.code.clone()).filter(|c| !c.is_empty());
                let etiquette = |idk: &str, txt: &'static str, aide: String| {
                    div()
                        .id(SharedString::from(format!("{idk}-{i}")))
                        .flex_none()
                        .px(px(6.))
                        .rounded(RADIUS_SM)
                        .bg(t.set_bg)
                        .text_size(TEXT_XS)
                        .text_color(t.set_text)
                        .child(txt)
                        .tooltip(tip(aide))
                };
                let accord = l.accord.then(|| {
                    let prix = match &l.kind {
                        LineKind::Activity(a) => tarifs.activity(a).map_or(0, |a| a.price()),
                        _ => 0,
                    };
                    etiquette(
                        "bl-accord",
                        "Accord-cadre",
                        format!(
                            "Prix convenu avec ce client · catalogue : {}",
                            b::exact(prix, "EUR")
                        ),
                    )
                });
                let provision = l.provision.then(|| {
                    etiquette(
                        "bl-provision",
                        "Provision",
                        "Ajustée sur justificatifs".to_owned(),
                    )
                });
                let total: AnyElement = if l.offert {
                    div()
                        .font_weight(W_MEDIUM)
                        .text_color(t.primary)
                        .child(tr("Free line"))
                        .into_any_element()
                } else {
                    div()
                        .font_weight(W_MEDIUM)
                        .child(crate::format::money_cents(l.amount(), &cur))
                        .into_any_element()
                };
                let description = cell(
                    cols[0],
                    div()
                        .w_full()
                        .relative()
                        .pl(retrait)
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .whitespace_normal()
                        .child(div().flex_1().min_w_0().child(if options {
                            select_bare(
                                format!("bl-option-{i}"),
                                s,
                                t,
                                l.description.clone(),
                                Field::LineOption(id, i),
                                cx,
                            )
                        } else if edit && !activite {
                            bare_box(s, k("desc"), &l.description, "Description", t)
                        } else {
                            l.description.clone().into_any_element()
                        }))
                        .children(accord)
                        .children(provision)
                        .children(
                            edit.then(|| {
                                super::bill_devis::menu_suggestions(s, id, i, &k("desc"), t, cx)
                            })
                            .flatten(),
                        )
                        .when_some(code, |d, c| {
                            d.child(
                                div()
                                    .flex_none()
                                    .text_size(TEXT_XS)
                                    .text_color(t.text_faint)
                                    .child(c),
                            )
                        })
                        .when(edit && l.texte.is_empty(), |d| {
                            d.child(
                                icon_button(
                                    SharedString::from(format!("bl-descr-{i}")),
                                    t,
                                    "text",
                                    true,
                                )
                                .tooltip(tip("Ajouter un descriptif"))
                                .on_click(ouvrir_zone.clone())
                                .test_support(),
                            )
                        }),
                )
                .whitespace_normal();
                // Largeur approchée du texte, plus les marges et, en saisie, le bouton.
                let (lettre, marge) = if edit { (7., 90.) } else { (6.6, 40.) };
                let large =
                    (l.description.chars().count() as f32 * lettre + marge).clamp(140., 460.);
                let chiffres = vec![
                    cell(cols[1], unit),
                    cell(cols[2], val("qty", b::qty_text(l.qty), "1")),
                    cell(
                        cols[3],
                        if prix_fixe {
                            // L-01 : le prix d'une activité est celui du catalogue.
                            div()
                                    .w_full()
                                    .flex()
                                    .justify_end()
                                    .child(crate::format::money_cents(l.price, &cur))
                                    .id(SharedString::from(format!("prix-fige-{}", l.id)))
                                    .tooltip(tip(tr("Catalogue price: change the quantity, a discount or the activity")))
                                    .into_any_element()
                        } else {
                            val("price", crate::format::money_cents(l.price, &cur), "0")
                        },
                    ),
                    cell(
                        cols[4],
                        val(
                            "discount",
                            if l.discount > 0 {
                                b::pct_text(l.discount)
                            } else {
                                "—".into()
                            },
                            "—",
                        ),
                    ),
                    cell(cols[5], total),
                ];
                d = d.child(ranger(
                    base.when(gris, |d| d.text_color(t.text_muted)).child(grip),
                    description,
                    large,
                    chiffres,
                ));
                if let Some(x) = descriptif(24.) {
                    d = d.child(x);
                }
            }
        }
    }
    if edit {
        let open = s.billing.ui.menu == Some(Menu::AddLine(id));
        let ajout = |idk: &str, ico: &'static str, txt: &'static str, what: &'static str| {
            button(
                SharedString::from(format!("bl-{idk}-{key}")),
                t,
                BtnKind::Ghost,
                true,
            )
            .child(icon(ico, 14., t.text_muted))
            .child(tr(txt))
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.bill_add_line(id, what.to_owned(), cx)
            }))
        };
        d = d.child(
            div()
                .relative()
                .pt(px(8.))
                .flex()
                .flex_wrap()
                .gap(px(4.))
                .child(
                    button(
                        SharedString::from(format!("bl-add-{key}")),
                        t,
                        BtnKind::Ghost,
                        true,
                    )
                    .child(icon("plus", 14., t.text_muted))
                    .child(tr("Add a line"))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.bill_menu(Menu::AddLine(id), cx)
                    }))
                    .test_support(),
                )
                .child(ajout("sec", "heading", "Section", "section"))
                .child(ajout("ssec", "heading", "Sub-section", "sous-section"))
                .child(ajout("txt", "text", "Text line", "text"))
                .when(key == "q", |d| {
                    d.child(
                        button("bl-dep", t, BtnKind::Ghost, true)
                            .child(icon("car", 14., t.text_muted))
                            .child("Déplacement")
                            .tooltip(tip("Trajet, repas et logement, calculés sur l'équipe"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.bill_deplacement(id, cx)
                            }))
                            .test_support(),
                    )
                })
                .when(open, |d| d.child(add_menu(s, id, t, cx))),
        );
    }
    d
}

/// The line picker (70c): typed text filters the activities.
fn add_menu(s: &Session, id: DocId, t: &Tokens, cx: &mut Context<SocleApp>) -> AnyElement {
    let cur = b::settings(s).currency;
    let q = cleis_core::text::fold(s.billing.ui.text(&format!("add.{id}"), cx).trim());
    let r = b::rates(s);
    let price = |a: &Activity| {
        let mut v = vec![];
        if let Some(d) = a.day.filter(|_| a.unit != Unit::Flat) {
            v.push(crate::trf!("{} / day", b::exact(d, &cur)));
        }
        if let Some(h) = a.hour {
            v.push(crate::trf!("{} / h", b::exact(h, &cur)));
        }
        if a.unit == Unit::Flat {
            v.push(crate::trf!("{} flat", b::exact(a.price(), &cur)));
        }
        v.join(" · ")
    };
    let row = |idk: String,
               ico: &str,
               label: String,
               right: String,
               what: String,
               cx: &mut Context<SocleApp>| {
        menu_item(SharedString::from(idk), t, Some(ico), label, false)
            .child(div().flex_1())
            .child(
                div()
                    .text_size(TEXT_SM)
                    .text_color(t.text_muted)
                    .child(right),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.bill_add_line(id, what.clone(), cx)
            }))
            .test_support()
    };
    // Reelin (D-43) : les activités archivées ne se proposent plus ; le code se cherche aussi.
    let cat = crate::catalogue::catalogue(s);
    let matches = |a: &Activity| {
        let f = cat.fiche(&a.id);
        !f.is_some_and(|f| f.archivee)
            && (q.is_empty()
                || cleis_core::text::fold(&a.name).contains(&q)
                || f.is_some_and(|f| cleis_core::text::fold(&f.code).contains(&q)))
    };
    // Une activité, ou une ligne par option (L-09).
    let rangees = |a: &Activity, cx: &mut Context<SocleApp>| {
        let options = cat.fiche(&a.id).map(|f| f.options.clone());
        let options = options.unwrap_or_default();
        if options.is_empty() {
            return vec![row(
                format!("bla-{}", a.id),
                act_icon(Some(a)),
                a.name.clone(),
                price(a),
                a.id.clone(),
                cx,
            )];
        }
        options
            .iter()
            .enumerate()
            .map(|(n, o)| {
                row(
                    format!("bla-{}-{n}", a.id),
                    act_icon(Some(a)),
                    nom_avec_option(&a.name, &o.nom),
                    b::exact(o.prix, &cur),
                    format!("{}{OPTION}{}", a.id, o.nom),
                    cx,
                )
            })
            .collect()
    };
    let mut m = menu_box(t)
        .id("bill-add-menu")
        .w(px(330.))
        .max_h(px(420.))
        .overflow_y_scroll()
        .occlude()
        .child(div().p(px(4.)).child(field_box(
            s,
            format!("add.{id}"),
            "",
            "Search activities",
            t,
            false,
        )));
    // Dans l'ordre du catalogue.
    let mut rangees_cat: Vec<&Activity> = r.activities.iter().filter(|a| matches(a)).collect();
    cat.ordonner(&mut rangees_cat);
    let (flats, acts): (Vec<&Activity>, Vec<&Activity>) =
        rangees_cat.into_iter().partition(|a| a.unit == Unit::Flat);
    if !acts.is_empty() {
        m = m.child(
            div()
                .px(px(8.))
                .pt(px(6.))
                .text_size(TEXT_XS)
                .text_color(t.text_muted)
                .child(tr("Activities")),
        );
        for a in acts {
            m = m.children(rangees(a, cx));
        }
    }
    if !flats.is_empty() {
        m = m.child(
            div()
                .px(px(8.))
                .pt(px(6.))
                .text_size(TEXT_XS)
                .text_color(t.text_muted)
                .child(tr("Flat rates")),
        );
        for a in flats {
            m = m.children(rangees(a, cx));
        }
    }
    m = m
        .child(div().h(px(1.)).my(px(4.)).bg(t.line))
        .child(row(
            "bla-rebill".into(),
            "cart",
            tr("Purchase to rebill…").to_owned(),
            String::new(),
            "rebill".into(),
            cx,
        ))
        .child(row(
            "bla-text".into(),
            "text",
            tr("Text line").to_owned(),
            String::new(),
            "text".into(),
            cx,
        ))
        .child(row(
            "bla-section".into(),
            "heading",
            tr("Section").to_owned(),
            String::new(),
            "section".into(),
            cx,
        ))
        .child(row(
            "bla-note".into(),
            "note",
            tr("Note").to_owned(),
            String::new(),
            "note".into(),
            cx,
        ));
    popup_below_left(drop_in(m.test_support()), CONTROL_SM).into_any_element()
}

/// Reelin (maquette « DevisEditeur2 », 19/12/2026) : le panneau d'une section du devis.
fn panneau_section(
    s: &Session,
    id: DocId,
    lines: &[Line],
    i: usize,
    t: &Tokens,
    cx: &mut Context<SocleApp>,
) -> Div {
    let l = &lines[i];
    let cur = super::bill_devis::devise_de(s, id);
    let k = |f: &str| format!("q.{id}.l.{i}.{f}");
    let bascule = |idk: &'static str,
                   txt: &'static str,
                   astuce: &'static str,
                   on: bool,
                   f: fn(&mut Line),
                   cx: &mut Context<SocleApp>| {
        div()
            .id(SharedString::from(format!("bsec-{idk}")))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(8.))
            .cursor_pointer()
            .child(tr(txt))
            .child(switch(SharedString::from(format!("bsec-{idk}-s")), t, on))
            .tooltip(tip(astuce))
            .on_click(cx.listener(move |this, _, _, cx| this.bill_line_set(id, i, f, cx)))
            .test_support()
    };
    let montrer = segmented(
        "bsec-montrer",
        t,
        &["The detail", "Total only"],
        l.total_seul as usize,
    );
    let catalogue = (!l.origine.is_empty())
        .then(|| {
            crate::catalogue::catalogue(s)
                .dossier(&l.origine)
                .map(|d| d.nom.clone())
        })
        .flatten();
    div()
        .flex()
        .flex_col()
        .gap(px(14.))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .font_weight(W_MEDIUM)
                .child(icon("heading", 14., t.text_muted))
                .child(div().flex_1().min_w_0().truncate().child(format!(
                    "{} « {} »",
                    tr(if l.sous { "Sub-section" } else { "Section" }),
                    l.description
                )))
                .child(
                    div()
                        .id("bsec-fermer")
                        .cursor_pointer()
                        .rounded(RADIUS_SM)
                        .hover(|e| e.bg(t.surface_hover))
                        .child(icon("x", 14., t.text_muted))
                        .tooltip(tip("Fermer"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.bill_section_choisir(id, None, cx)
                        })),
                ),
        )
        .child(field(
            t,
            "Shown to the client",
            div()
                .id("bsec-montrer-zone")
                .child(montrer)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.bill_line_set(id, i, |l| l.total_seul = !l.total_seul, cx)
                })),
        ))
        .child(field(
            t,
            "Description",
            div()
                .border_1()
                .border_color(t.line_strong)
                .rounded(RADIUS_MD)
                .px(px(6.))
                .py(px(4.))
                .child(bare_box(
                    s,
                    k("texte"),
                    &l.texte,
                    "Printed under the title",
                    t,
                )),
        ))
        .child(bascule(
            "sous-total",
            "Subtotal",
            "Le sous-total de la section, imprimé à droite de son titre",
            !l.sans_sous_total,
            |l| l.sans_sous_total = !l.sans_sous_total,
            cx,
        ))
        .child(bascule(
            "option",
            "Optional, not in the total",
            "Le client voit la section et son prix, hors du total du devis",
            l.option,
            |l| l.option = !l.option,
            cx,
        ))
        .child(bascule(
            "saut",
            "Page break before",
            "La section commence une nouvelle page du PDF",
            l.saut,
            |l| l.saut = !l.saut,
            cx,
        ))
        .child(bascule(
            "sous",
            "Sub-section",
            "Un titre de second niveau, dans la section qui la précède",
            l.sous,
            |l| l.sous = !l.sous,
            cx,
        ))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(8.))
                .child(tr("Discount on the section"))
                .child(div().w(px(70.)).child(field_box(
                    s,
                    k("discount"),
                    &if l.discount > 0 {
                        b::pct_text(l.discount)
                    } else {
                        String::new()
                    },
                    "—",
                    t,
                    true,
                ))),
        )
        .child(
            div()
                .flex()
                .justify_between()
                .text_color(t.text_muted)
                .child(tr("Subtotal"))
                .child(
                    div()
                        .text_color(t.text)
                        .font_weight(W_MEDIUM)
                        .child(crate::format::money_cents(rf::sous_total(lines, i), &cur)),
                ),
        )
        .when_some(catalogue, |d, c| {
            d.child(
                div()
                    .flex()
                    .justify_between()
                    .text_color(t.text_muted)
                    .child(tr("Catalogue folder"))
                    .child(div().text_color(t.text).child(c)),
            )
        })
        .child(div().h(px(1.)).bg(t.line))
        .child(
            div()
                .flex()
                .gap(px(6.))
                .child(
                    button("bsec-up", t, BtnKind::Ghost, true)
                        .child(icon("arrowU", 14., t.text_muted))
                        .tooltip(tip("Monter, avec ses lignes (Alt+↑)"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if i > 0 {
                                this.bill_line_move_to(id, i, i - 1, cx);
                            }
                        })),
                )
                .child(
                    button("bsec-down", t, BtnKind::Ghost, true)
                        .child(icon("arrowD", 14., t.text_muted))
                        .tooltip(tip("Descendre, avec ses lignes (Alt+↓)"))
                        .on_click({
                            let fin = rf::fin_section(lines, i);
                            let n = lines.len();
                            cx.listener(move |this, _, _, cx| {
                                if fin < n {
                                    this.bill_line_move_to(id, i, fin, cx);
                                }
                            })
                        }),
                )
                .child(div().flex_1())
                .child(
                    button("bsec-del", t, BtnKind::Ghost, true)
                        .child(icon("trash", 14., t.danger_text))
                        .tooltip(tip("Supprimer le titre ; ses lignes restent"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.bill_section_choisir(id, None, cx);
                            this.bill_line_delete(id, i, cx)
                        })),
                ),
        )
}

/// `remise` : la remise commerciale du devis, et la clé de sa case quand elle se modifie.
fn totals_block(
    s: &Session,
    cur: &str,
    lines: &[Line],
    deposit: Option<u32>,
    remise: (u32, Option<String>),
    t: &Tokens,
) -> Div {
    let tt = totals_remise(lines, remise.0);
    let row = |l: String, v: String| {
        div()
            .flex()
            .justify_between()
            .gap(px(40.))
            .text_color(t.text_muted)
            .child(l)
            .child(div().text_color(t.text).child(v))
    };
    let mut d = div().w(px(300.)).flex().flex_col().gap(px(6.)).child(row(
        tr("Total excl. VAT").to_owned(),
        crate::format::money_cents(tt.excl + tt.remise, cur),
    ));
    // Reelin (maquette « DevisEditeur2 ») : la remise commerciale, modifiable dans le devis.
    match &remise.1 {
        Some(cle) => {
            d = d.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(12.))
                    .text_color(t.text_muted)
                    .child(tr("Discount on the quote"))
                    .child(div().w(px(56.)).child(field_box(
                        s,
                        cle.clone(),
                        &if remise.0 > 0 {
                            b::pct_text(remise.0)
                        } else {
                            String::new()
                        },
                        "—",
                        t,
                        true,
                    )))
                    .child(div().flex_1())
                    .child(div().text_color(t.text).child(if tt.remise != 0 {
                        format!("− {}", crate::format::money_cents(tt.remise, cur))
                    } else {
                        String::new()
                    })),
            );
        }
        None if tt.remise != 0 => {
            d = d.child(row(
                format!("{} {}", tr("Discount on the quote"), b::pct_text(remise.0)),
                format!("− {}", crate::format::money_cents(tt.remise, cur)),
            ));
        }
        None => {}
    }
    if tt.remise != 0 {
        d = d.child(row(
            tr("Total excl. VAT after discount").to_owned(),
            crate::format::money_cents(tt.excl, cur),
        ));
    }
    for (r, _, v) in &tt.vat {
        d = d.child(row(
            format!("{} {}", tr("VAT"), b::pct_text(*r)),
            crate::format::money_cents(*v, cur),
        ));
    }
    d = d.child(
        div()
            .id("bill-total-incl")
            .flex()
            .justify_between()
            .font_weight(W_STRONG)
            .text_size(TEXT_LG)
            .child(tr("Total incl. VAT"))
            .child(crate::format::money_cents(tt.incl, cur))
            .test_support(),
    );
    if tt.options != 0 {
        d = d.child(
            div()
                .flex()
                .justify_between()
                .text_size(TEXT_SM)
                .text_color(t.text_muted)
                .child(tr("Options not included"))
                .child(format!(
                    "{} {}",
                    crate::format::money_cents(tt.options, cur),
                    tr("excl. VAT")
                )),
        );
    }
    if let Some(p) = deposit.filter(|p| *p > 0) {
        d = d.child(
            div()
                .flex()
                .justify_between()
                .text_size(TEXT_SM)
                .text_color(t.text_muted)
                .child(crate::trf!("Deposit on signature {} %", p))
                .child(crate::format::money_cents(
                    tt.incl * i64::from(p) / 100,
                    cur,
                )),
        );
    }
    d
}

/// La personne connectée voit-elle l'objectif et la marge de ce devis ?
fn voit_objectif(s: &Session, q: &Quote) -> bool {
    match q.project {
        Some(p) => b::sees_margin(s, p.c()),
        None => b::peut(s, Droit::Marges) || b::rates(s).visibility.margins != Who::Admins,
    }
}

/// L'objectif de coût du devis, jamais imprimé (L-12) : ce que chaque ligne doit coûter au plus,
/// et la marge prévue qui en découle. Chaque montant se précise, même après l'envoi.
fn objectif_devis(s: &Session, q: &Quote, t: &Tokens) -> Div {
    let cur = b::settings(s).currency;
    let (c, r) = (crate::catalogue::catalogue(s), b::rates(s));
    let faible = |x: String| div().text_size(TEXT_SM).text_color(t.text_muted).child(x);
    let mut panel = div().flex().flex_col().gap(px(8.)).child(
        div()
            .flex()
            .items_center()
            .gap(px(6.))
            .font_weight(W_MEDIUM)
            .child(icon("pie", 14., t.text_muted))
            .child("Objectif de coût")
            .child(div().flex_1())
            .child(
                div()
                    .id("bill-objectif-lock")
                    .child(icon("lock", 12., t.text_faint))
                    .tooltip(tip("Jamais imprimé ni envoyé")),
            ),
    );
    let objectifs = marges::objectifs(q, &c, &r);
    if objectifs.is_empty() {
        return panel.child(faible("Ajoutez une ligne au devis".into()));
    }
    for o in &objectifs {
        let l = &q.lines[o.rang];
        let origine = match o.origine {
            marges::Origine::Precise => "Précisé".to_owned(),
            marges::Origine::Catalogue => "Coût du catalogue".to_owned(),
            marges::Origine::Part(p) => format!("{p} % du prix"),
        };
        panel = panel.child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .overflow_hidden()
                                .text_ellipsis()
                                .whitespace_nowrap()
                                .child(l.description.clone()),
                        )
                        .child(faible(origine)),
                )
                .child(div().w(px(96.)).flex_none().child(field_box(
                    s,
                    format!("q.{}.o.{}", q.id, o.rang),
                    &b::exact(o.cout, &cur),
                    "Calculé",
                    t,
                    true,
                ))),
        );
    }
    let vendu = q.totaux_eur().excl;
    let vise: i64 = objectifs.iter().map(|o| o.cout).sum();
    let marge = vendu - vise;
    let pct = if vendu > 0 { marge * 100 / vendu } else { 0 };
    let ligne = |id: &'static str, l: &str, v: String, c: gpui_kit::Hsla| {
        div()
            .id(id)
            .flex()
            .justify_between()
            .text_color(t.text_muted)
            .child(l.to_owned())
            .child(div().font_weight(W_MEDIUM).text_color(c).child(v))
            .test_support()
    };
    panel = panel
        .child(div().h(px(1.)).bg(t.line))
        .child(ligne("bo-vendu", "Devis HT", b::whole(vendu, &cur), t.text))
        .child(ligne("bo-vise", "Objectif", b::whole(vise, &cur), t.text))
        .child(ligne(
            "bo-marge",
            "Marge prévue",
            format!("{} · {pct} %", b::whole(marge, &cur)),
            if marge < 0 {
                t.danger_text
            } else {
                t.success_text
            },
        ));
    if !q.estimation.corrections.is_empty() {
        panel = panel.child(
            div()
                .text_size(TEXT_XS)
                .font_weight(W_MEDIUM)
                .text_color(t.text_faint)
                .child("Corrigé après l'envoi"),
        );
        for x in q.estimation.corrections.iter().rev().take(6) {
            panel = panel.child(faible(format!(
                "{} · {} : {} → {}{}",
                b::short_day(x.quand.div_euclid(86_400)),
                x.ligne,
                b::exact(x.avant, &cur),
                b::exact(x.apres, &cur),
                if x.qui.is_empty() {
                    String::new()
                } else {
                    format!(" ({})", x.qui)
                }
            )));
        }
    }
    panel
}

/// Ce qui attend l'accord d'un responsable sur ce devis, ou l'accord donné.
fn accord_devis(s: &Session, q: &Quote, t: &Tokens, cx: &mut Context<SocleApp>) -> Option<Div> {
    let id = q.id;
    let (c, r) = (crate::catalogue::catalogue(s), b::rates(s));
    let v = if q.status == QuoteStatus::Draft {
        marges::a_accorder(q, &c, &r)
    } else {
        vec![]
    };
    let par = |a: &marges::Accord| {
        let jour = b::short_day(a.quand.div_euclid(86_400));
        if a.qui.is_empty() {
            jour
        } else {
            format!("{}, {jour}", a.qui)
        }
    };
    if v.is_empty() {
        // L'accord reste dit tant qu'il couvre un écart du devis.
        let a = q
            .accord
            .as_ref()
            .filter(|a| a.donne && !a.ecarts.is_empty())?;
        return Some(
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .text_size(TEXT_SM)
                .text_color(t.success_text)
                .child(icon("check", 13., t.success_text))
                .child(format!("Accord donné · {}", par(a))),
        );
    }
    let demande = q.accord.as_ref().filter(|a| !a.donne);
    let mut d = div()
        .p(px(10.))
        .rounded(RADIUS_MD)
        .bg(t.warning_bg)
        .flex()
        .flex_col()
        .gap(px(6.))
        .child(
            div()
                .font_weight(W_MEDIUM)
                .text_color(t.warning_text)
                .child(match demande {
                    Some(a) => format!("Accord demandé · {}", par(a)),
                    None => "Accord d'un responsable nécessaire".to_owned(),
                }),
        );
    for e in v {
        d = d.child(div().text_size(TEXT_SM).child(e.texte));
    }
    let admin = b::is_admin(s);
    Some(d.when(admin || demande.is_none(), |d| {
        d.child(
            div().flex().child(
                button("bq-accord", t, BtnKind::Default, true)
                    .child(if admin {
                        "Donner l'accord"
                    } else {
                        "Demander l'accord"
                    })
                    .on_click(cx.listener(move |this, _, _, cx| this.bill_accord(id, admin, cx)))
                    .test_support(),
            ),
        )
    }))
}

/// The mentions of a quote or a draft invoice (70c): operation, VAT on debits, terms.
#[allow(clippy::too_many_arguments)]
fn mentions(
    id: DocId,
    op: Operation,
    debits: bool,
    edit: bool,
    extra: Div,
    t: &Tokens,
    cx: &mut Context<SocleApp>,
) -> Div {
    let sel = match op {
        Operation::Goods => 0,
        Operation::Services => 1,
        Operation::Both => 2,
    };
    let seg = |k: &'static str, label: &str, on: bool, cx: &mut Context<SocleApp>| {
        crate::ui::seg_option(SharedString::from(format!("bm-op-{k}")), t, on)
            .px(px(8.))
            .child(crate::i18n::tr_owned(label))
            .when(edit, |d| {
                d.on_click(cx.listener(move |this, _, _, cx| this.bill_doc_flag(id, k, cx)))
            })
            .test_support()
            .into_any_element()
    };
    let row = |l: &str, el: AnyElement| {
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(8.))
            .min_h(px(28.))
            .child(
                div()
                    .text_color(t.text_muted)
                    .child(crate::i18n::tr_owned(l)),
            )
            .child(el)
    };
    div()
        .flex()
        .flex_col()
        .gap(px(6.))
        .child(div().font_weight(W_MEDIUM).child(tr("Mentions")))
        .child(row(
            "Operation",
            div()
                .flex()
                .child(crate::ui::slide_seg(
                    "bm-op",
                    t,
                    sel,
                    vec![
                        seg("goods", "Goods", sel == 0, cx),
                        seg("services", "Services", sel == 1, cx),
                        seg("both", "Both", sel == 2, cx),
                    ],
                ))
                .into_any_element(),
        ))
        .child(row(
            "VAT on debits",
            switch("bm-debits", t, debits)
                .when(edit, |d| {
                    d.on_click(
                        cx.listener(move |this, _, _, cx| this.bill_doc_flag(id, "debits", cx)),
                    )
                })
                .test_support()
                .into_any_element(),
        ))
        .child(extra)
}

pub fn quote_page(s: &Session, id: DocId, t: &Tokens, cx: &mut Context<SocleApp>) -> Div {
    let Some(q) = b::quote(s, id) else {
        return div()
            .p(px(24.))
            .text_color(t.text_faint)
            .child(tr("This quote no longer exists"));
    };
    let edit = q.status == QuoteStatus::Draft && !s.billing.ui.preview;
    let k = |f: &str| format!("q.{id}.{f}");
    let more_open = s.billing.ui.menu == Some(Menu::More(id));
    let actions = div()
        .flex()
        .items_center()
        .gap(px(6.))
        // Maquette « EditeurDevis » (validée le 18/12/2026) : Édition, Côte à côte, Aperçu.
        .child({
            let mode = if s.billing.ui.preview {
                2
            } else if s.billing.ui.cote_a_cote {
                1
            } else {
                0
            };
            crate::ui::slide_seg(
                "bq-mode",
                t,
                mode,
                ["Édition", "Côte à côte", "Aperçu"]
                    .iter()
                    .enumerate()
                    .map(|(n, l)| {
                        crate::ui::seg_option(
                            SharedString::from(format!("bq-mode-{n}")),
                            t,
                            mode == n,
                        )
                        .child(*l)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(s) = this.session() {
                                s.billing.ui.preview = n == 2;
                                s.billing.ui.cote_a_cote = n == 1;
                            }
                            cx.notify();
                        }))
                        .into_any_element()
                    })
                    .collect(),
            )
        })
        .child(
            button("bq-pdf", t, BtnKind::Default, false)
                .child(icon("download", 14., t.text_muted))
                .child(tr("PDF"))
                .on_click(cx.listener(move |this, _, _, cx| this.bill_pdf(id, cx)))
                .test_support(),
        )
        .child(
            button("bq-send", t, BtnKind::Default, false)
                .child(icon("send", 14., t.text_muted))
                .child(tr("Send"))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if !this.bill_retenu(id, cx) {
                        this.bill_dialog(Some(Dialog::Send(id)), cx)
                    }
                }))
                .test_support(),
        )
        .when(
            matches!(q.status, QuoteStatus::Draft | QuoteStatus::Sent),
            |d| {
                d.child(
                    button("bq-sign", t, BtnKind::Default, false)
                        .child(icon("check", 14., t.text_muted))
                        .child(tr("Mark signed"))
                        .tooltip(tip(tr("Its days become the project's sold days")))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.bill_quote_status(id, QuoteStatus::Signed, cx)
                        }))
                        .test_support(),
                )
            },
        )
        .when(q.status == QuoteStatus::Signed, |d| {
            d.child(
                button("bq-convert", t, BtnKind::Primary, false)
                    .child(icon("receipt", 14., t.primary_ink))
                    .child(tr("Convert to invoice"))
                    .tooltip(tip(tr(
                        "The deposit's invoice and the balance's, as drafts",
                    )))
                    .on_click(cx.listener(move |this, _, _, cx| this.bill_convert(id, cx)))
                    .test_support(),
            )
        })
        .child(
            div()
                .relative()
                .child(
                    icon_button("bq-more", t, "more", false)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.bill_menu(Menu::More(id), cx)
                        }))
                        .test_support(),
                )
                .when(more_open, |d| d.child(quote_more(q, t, cx))),
        );
    let top = div()
        .h(px(48.))
        .flex_none()
        .flex()
        .items_center()
        .gap(px(8.))
        .px(px(12.))
        .border_b_1()
        .border_color(t.line)
        .child(super::main::sidebar_toggle(
            "billing-sidebar-toggle",
            "billing",
            t,
            cx,
        ))
        .child(
            div()
                .id("bq-crumb")
                .cursor_pointer()
                .text_color(t.text_muted)
                .hover(|d| d.text_color(t.text))
                .child(tr("Quotes"))
                .on_click(cx.listener(|this, _, _, cx| this.bill_go(View::Quotes, cx)))
                .test_support(),
        )
        .child(icon("chevronR", 12., t.text_faint))
        .child(
            div()
                .text_color(t.text_muted)
                .child(b::project_name(s, q.project.c())),
        )
        .child(super::bill_projects::quote_chip(t, q.status))
        .child(div().flex_1())
        .child(actions);
    let label = |l: &str| {
        div()
            .text_size(TEXT_SM)
            .text_color(t.text_muted)
            .child(crate::i18n::tr_owned(l))
    };
    let client = div()
        .flex_1()
        .flex()
        .flex_col()
        .gap(px(2.))
        .child(label("Client"))
        .child(if edit {
            select(
                "bq-client",
                s,
                t,
                if q.client.shown_name().is_empty() {
                    tr("Choose a client").to_owned()
                } else {
                    q.client.shown_name().to_owned()
                },
                Field::QuoteClient(id),
                cx,
            )
        } else {
            div()
                .font_weight(W_MEDIUM)
                .child(q.client.shown_name().to_owned())
                .into_any_element()
        })
        .when(
            !q.client.siren.is_empty() || !q.client.vat_number.is_empty(),
            |d| {
                d.child(
                    div()
                        .text_size(TEXT_SM)
                        .text_color(t.text_muted)
                        .child(format!(
                            "SIREN {} · {} {}",
                            q.client.siren,
                            tr("VAT"),
                            q.client.vat_number
                        )),
                )
            },
        )
        .when(!q.client.address.is_empty(), |d| {
            d.child(
                div()
                    .text_size(TEXT_SM)
                    .text_color(t.text_muted)
                    .child(crate::trf!("Billing: {}", q.client.address)),
            )
        })
        .when(
            q.client.contact.is_some()
                && q.client.siren.is_empty()
                && !q.client.legal_name.is_empty(),
            |d| {
                d.child(
                    div()
                        .text_size(TEXT_SM)
                        .text_color(t.warning_text)
                        .child(tr("No SIREN: add it in Contacts › Billing")),
                )
            },
        );
    let contact = div()
        .flex_1()
        .flex()
        .flex_col()
        .gap(px(2.))
        .child(label("Contact"))
        .child(if edit {
            field_box(s, k("person"), &q.client.person, "Name · role", t, false)
        } else {
            div().child(q.client.person.clone()).into_any_element()
        })
        .child(if edit {
            field_box(
                s,
                k("person_email"),
                &q.client.person_email,
                "name@example-client.com",
                t,
                false,
            )
        } else {
            div()
                .text_color(t.text_muted)
                .child(q.client.person_email.clone())
                .into_any_element()
        });
    let project = div()
        .flex_1()
        .flex()
        .flex_col()
        .gap(px(2.))
        .child(label("Project"))
        .child(if edit {
            select(
                "bq-project",
                s,
                t,
                if q.project.is_none() {
                    tr("No project").to_owned()
                } else {
                    b::project_name(s, q.project.c())
                },
                Field::QuoteProject(id),
                cx,
            )
        } else {
            div()
                .font_weight(W_MEDIUM)
                .child(b::project_name(s, q.project.c()))
                .into_any_element()
        })
        .child(
            div()
                .text_size(TEXT_SM)
                .text_color(t.text_muted)
                .child(crate::trf!(
                    "Operation: {}",
                    crate::i18n::tr_owned(q.operation.label()).to_lowercase()
                )),
        )
        .children(
            super::bill_rangement::projet_etranger(s, q, q.client.contact.c()).map(|p| {
                div()
                    .id("bq-autre-client")
                    .text_size(TEXT_SM)
                    .text_color(t.warning_text)
                    .child(format!("Projet de {}", b::contact_name(s, p.client)))
                    .tooltip(tip("Ce projet n'est pas celui du client du devis"))
                    .test_support()
            }),
        );
    let doc = div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(px(18.))
        .child(
            div()
                .flex()
                .items_baseline()
                .gap(px(12.))
                .child(
                    div()
                        .id("bq-title")
                        .text_size(TEXT_XL)
                        .font_weight(W_STRONG)
                        .child(crate::trf!("Quote {}", q.number))
                        .test_support(),
                )
                .child(div().text_color(t.text_muted).child(format!(
                    "{} · valable {} jours",
                    b::short_day(q.date),
                    q.valid_days
                ))),
        )
        .child(
            div()
                .flex()
                .gap(px(24.))
                .child(client)
                .child(contact)
                .child(project),
        )
        .child(
            // Reelin (maquette « DevisEditeur2 ») : l'objet et l'introduction, imprimés sous
            // le client.
            div()
                .flex()
                .flex_col()
                .gap(px(6.))
                .child(label("Quote subject"))
                .child(div().font_weight(W_MEDIUM).child(if edit {
                    field_box(s, k("objet"), &q.objet, "Subject of the quote", t, false)
                } else {
                    div().child(q.objet.clone()).into_any_element()
                }))
                .child(if edit {
                    let vide = q.introduction.trim().is_empty();
                    div()
                        .id("bq-entete")
                        .px(px(8.))
                        .py(px(6.))
                        .rounded(RADIUS_MD)
                        .border_1()
                        .border_color(t.line)
                        .cursor_pointer()
                        .hover(|d| d.bg(t.surface_hover))
                        .whitespace_normal()
                        .text_color(if vide { t.text_faint } else { t.text })
                        .child(if vide {
                            "En-tête : livrables, durée, dates, lieux…".to_owned()
                        } else {
                            q.introduction.clone()
                        })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.bill_dialog(Some(Dialog::Entete(id)), cx)
                        }))
                        .test_support()
                        .into_any_element()
                } else {
                    div()
                        .text_color(t.text_muted)
                        .whitespace_normal()
                        .child(q.introduction.clone())
                        .into_any_element()
                }),
        )
        .children(
            edit.then(|| super::bill_devis::bandeau_deplacement(q, t, cx))
                .flatten(),
        )
        .child(lines_table(s, id, &q.lines, "q", edit, t, cx))
        .when(
            edit && q.lines.is_empty() && !b::modeles(s).is_empty(),
            |d| {
                d.child(div().w(px(260.)).child(select(
                    "bq-modele",
                    s,
                    t,
                    "Partir d'un modèle".to_owned(),
                    Field::ModeleDevis(id),
                    cx,
                )))
            },
        )
        .child(div().flex().justify_end().child(totals_block(
            s,
            &super::bill_devis::devise_de(s, id),
            &q.lines,
            Some(q.deposit),
            (q.remise, edit.then(|| k("remise"))),
            t,
        )))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(label("Notes"))
                .child(if edit {
                    field_box(
                        s,
                        k("notes"),
                        &q.notes,
                        "Printed under the totals",
                        t,
                        false,
                    )
                } else {
                    div().child(q.notes.clone()).into_any_element()
                }),
        );
    // Prévision, mentions, paiement, acompte, validité : à droite en Édition ; sous la page en
    // Côte à côte.
    let side = div()
        .flex()
        .flex_col()
        .gap(px(14.))
        .when(!s.billing.ui.preview, |d| {
            d.children(accord_devis(s, q, t, cx))
                .when(voit_objectif(s, q), |d| {
                    d.child(objectif_devis(s, q, t))
                        .child(div().h(px(1.)).bg(t.line))
                })
                .child(super::bill_devis::carte_devis(s, q, edit, t, cx))
                .child(div().h(px(1.)).bg(t.line))
                .child(mentions(
                    id,
                    q.operation,
                    q.vat_on_debits,
                    edit,
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(6.))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(px(8.))
                                .child(div().text_color(t.text_muted).child(tr("Payment")))
                                .child(div().w(px(150.)).child(if edit {
                                    field_box(
                                        s,
                                        k("payment"),
                                        &q.payment,
                                        "30 days, transfer",
                                        t,
                                        true,
                                    )
                                } else {
                                    div().child(q.payment.clone()).into_any_element()
                                })),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(px(8.))
                                .child(div().text_color(t.text_muted).child(tr("Deposit")))
                                .child(div().w(px(80.)).child(if edit {
                                    field_box(
                                        s,
                                        k("deposit"),
                                        &format!("{} %", q.deposit),
                                        "30 %",
                                        t,
                                        true,
                                    )
                                } else {
                                    div().child(format!("{} %", q.deposit)).into_any_element()
                                })),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(px(8.))
                                .child(div().text_color(t.text_muted).child(tr("Valid (days)")))
                                .child(div().w(px(80.)).child(if edit {
                                    field_box(
                                        s,
                                        k("valid"),
                                        &q.valid_days.to_string(),
                                        "30",
                                        t,
                                        true,
                                    )
                                } else {
                                    div().child(q.valid_days.to_string()).into_any_element()
                                })),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(px(8.))
                                .child(div().text_color(t.text_muted).child(tr("Delivery address")))
                                .child(div().text_color(t.text_muted).child(
                                    if q.client.delivery.is_empty() {
                                        tr("Same as billing").to_owned()
                                    } else {
                                        q.client.delivery.clone()
                                    },
                                )),
                        ),
                    t,
                    cx,
                ))
        });
    // Reelin (maquette « DevisEditeur2 ») : une section choisie ouvre son panneau à la place.
    let section_ouverte = s
        .billing
        .ui
        .section
        .as_ref()
        .filter(|(d, _)| *d == id && edit)
        .and_then(|(_, l)| q.lines.iter().position(|x| &x.id == l))
        .filter(|&i| q.lines[i].kind == LineKind::Section);
    let side = match section_ouverte {
        Some(i) => div().child(panneau_section(s, id, &q.lines, i, t, cx)),
        None => side,
    };
    // Aperçu seul : la page au centre, plus grande ; côte à côte : le devis et sa page.
    if s.billing.ui.preview {
        return div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(top)
            .child(crate::scroll::area(
                "bill-quote-apercu",
                &s.scrolls,
                div()
                    .id("bill-quote-apercu")
                    .flex_1()
                    .overflow_y_scroll()
                    .bg(t.chrome)
                    .py(px(16.))
                    .flex()
                    .justify_center()
                    .child(super::bill_apercu::panneau(s, id, 680., t, cx)),
                t,
                cx,
            ));
    }
    let droite = if !s.billing.ui.cote_a_cote {
        div()
            .w(px(300.))
            .flex_none()
            .h_full()
            .flex()
            .flex_col()
            .border_l_1()
            .border_color(t.line)
            .child(crate::scroll::area(
                "bill-quote-side",
                &s.scrolls,
                div()
                    .id("bill-quote-side")
                    .overflow_y_scroll()
                    .p(px(14.))
                    .child(side),
                t,
                cx,
            ))
            .into_any_element()
    } else {
        crate::scroll::area(
            "bill-quote-cote",
            &s.scrolls,
            div()
                .id("bill-quote-cote")
                .w(px(520.))
                .flex_none()
                .h_full()
                .overflow_y_scroll()
                .border_l_1()
                .border_color(t.line)
                .bg(t.chrome)
                .py(px(12.))
                .flex()
                .flex_col()
                .items_center()
                .gap(px(14.))
                .child(super::bill_apercu::panneau(s, id, 476., t, cx))
                .child(
                    div()
                        .w(px(476.))
                        .p(px(14.))
                        .rounded(RADIUS_LG)
                        .bg(t.bg)
                        .border_1()
                        .border_color(t.line)
                        .child(side),
                ),
            t,
            cx,
        )
        .into_any_element()
    };
    let motif = pourquoi_refuse(q, t, cx);
    div()
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .child(top)
        .children(motif)
        .child(
            div()
                .flex_1()
                .min_h_0()
                .flex()
                .child(crate::scroll::area(
                    "bill-quote",
                    &s.scrolls,
                    div()
                        .id("bill-quote")
                        .flex_1()
                        .overflow_y_scroll()
                        .p(px(24.))
                        .child(doc),
                    t,
                    cx,
                ))
                .child(droite),
        )
}

/// O6 : pourquoi le client a refusé, d'un clic et sans obligation. Lu dans Pilotage.
fn pourquoi_refuse(q: &Quote, t: &Tokens, cx: &mut Context<SocleApp>) -> Option<Div> {
    if q.status != QuoteStatus::Refused {
        return None;
    }
    let id = q.id;
    let mut r = div()
        .px(px(16.))
        .py(px(8.))
        .flex_none()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(6.))
        .border_b_1()
        .border_color(t.line)
        .child(div().text_color(t.text_muted).child("Pourquoi ?"));
    for (i, m) in reelin_core::MOTIFS.into_iter().enumerate() {
        let on = q.motif == m;
        r = r.child(
            button(
                SharedString::from(format!("bq-motif-{i}")),
                t,
                if on {
                    BtnKind::Primary
                } else {
                    BtnKind::Default
                },
                true,
            )
            .child(m)
            .on_click(cx.listener(move |this, _, _, cx| {
                this.billing_do(cx, |s| {
                    let Some(mut q) = b::quote(s, id).cloned() else {
                        return Ok(());
                    };
                    q.motif = if q.motif == m { "" } else { m }.to_owned();
                    let what = crate::trf!("Quote {}", q.number);
                    b::save(s, q, &what)
                });
            }))
            .test_support(),
        );
    }
    Some(r)
}

fn quote_more(q: &Quote, t: &Tokens, cx: &mut Context<SocleApp>) -> AnyElement {
    let id = q.id;
    let mut m = menu_box(t).id("bq-more-menu").min_w(px(200.)).occlude();
    let item = |idk: &'static str, ico: &'static str, label: &str, danger: bool| {
        menu_item(idk, t, Some(ico), crate::i18n::tr_owned(label), danger)
    };
    m = m.child(
        item("bqm-dup", "copy", "Duplicate", false)
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.bill_duplicate_quote(id, cx)
            }))
            .test_support(),
    );
    m = m.child(
        item("bqm-modele", "file", "Enregistrer comme modèle", false)
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.bill_modele_depuis(id, cx)
            }))
            .test_support(),
    );
    if q.status != QuoteStatus::Draft {
        m = m.child(
            item("bqm-draft", "undo", "Back to draft", false)
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.bill_quote_status(id, QuoteStatus::Draft, cx)
                }))
                .test_support(),
        );
    }
    if q.status != QuoteStatus::Refused {
        m = m.child(
            item("bqm-refused", "x", "Mark refused", false)
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.bill_quote_status(id, QuoteStatus::Refused, cx)
                }))
                .test_support(),
        );
    }
    if q.status == QuoteStatus::Draft {
        m = m.child(
            item("bqm-sent", "send", "Mark sent", false)
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.bill_quote_status(id, QuoteStatus::Sent, cx)
                }))
                .test_support(),
        );
    }
    m = m.child(div().h(px(1.)).my(px(4.)).bg(t.line)).child(
        item("bqm-delete", "trash", "Delete", true)
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.bill_dialog(Some(Dialog::Delete(id)), cx)
            }))
            .test_support(),
    );
    popup_below(drop_in(m.test_support()), CONTROL_MD).into_any_element()
}

// ------------------------------------------------------------------ invoices (70d)

pub fn invoices(s: &Session, t: &Tokens, cx: &mut Context<SocleApp>) -> Div {
    let today = super::commun::today();
    let q = query(s, "invoices", cx);
    let liste = s.billing.ui.liste;
    let mut list: Vec<&Invoice> = b::invoices(s)
        .into_iter()
        .filter(|i| liste.garde_facture(i, today))
        .filter(|i| {
            q.is_empty()
                || cleis_core::text::fold(&i.number).contains(&q)
                || cleis_core::text::fold(i.client.shown_name()).contains(&q)
                || cleis_core::text::fold(&i.title).contains(&q)
        })
        .collect();
    // Drafts first, then the newest numbers.
    list.sort_by_key(|i| (i.issued(), std::cmp::Reverse((i.date, i.number.clone()))));
    let sel = s
        .billing
        .ui
        .invoice
        .filter(|id| list.iter().any(|i| i.id == *id))
        .or(list.first().map(|i| i.id));
    let cols = [col(106.), FILL, num(82.), col(142.)];
    // Liste étroite : le numéro et le montant restent entiers, le client se resserre.
    let case = |n: usize, el: AnyElement| {
        let c = cell(cols[n], el);
        match n {
            0 | 2 => c.flex_shrink_0(),
            1 => c.min_w(px(90.)),
            _ => c,
        }
    };
    let titres = ["Number", "Client", "Incl. VAT", "Status"];
    let mut rows = div().flex().flex_col().child(
        div()
            .h(px(32.))
            .flex()
            .items_center()
            .border_b_1()
            .border_color(t.line)
            .text_size(TEXT_SM)
            .text_color(t.text_muted)
            .children(
                titres
                    .into_iter()
                    .enumerate()
                    .map(|(n, x)| case(n, tr(x).into_any_element())),
            ),
    );
    let avoirs = b::avoirs(s);
    for i in &list {
        let id = i.id;
        rows = rows.child(
            row_of(format!("bill-inv-{id}"), t, sel == Some(id))
                .h(px(40.))
                .on_mouse_down(
                    gpui_kit::MouseButton::Right,
                    on_right(BillTarget::Invoice(id), cx),
                )
                .child(case(
                    0,
                    (if i.number.is_empty() {
                        div().text_color(t.text_muted).child(tr("Draft"))
                    } else {
                        div().child(i.number.clone())
                    })
                    .into_any_element(),
                ))
                .child(case(
                    1,
                    (div()
                        .flex()
                        .flex_col()
                        .min_w_0()
                        .child(
                            div()
                                .overflow_hidden()
                                .text_ellipsis()
                                .child(i.client.shown_name().to_owned()),
                        )
                        .child(
                            div()
                                .text_size(TEXT_XS)
                                .text_color(t.text_muted)
                                .overflow_hidden()
                                .text_ellipsis()
                                .child(format!(
                                    "{} · {}",
                                    b::project_name(s, i.project.c()),
                                    super::bill_projects::invoice_label(i).to_lowercase()
                                )),
                        ))
                    .into_any_element(),
                ))
                .child(case(
                    2,
                    (b::whole(i.totals().incl, &super::bill_devis::devise_de(s, id)))
                        .into_any_element(),
                ))
                .child(case(
                    3,
                    (div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .child(state_chip(t, i, &avoirs, today))
                        .when(b::envoi(s, id).is_some_and(|e| e.a_traiter()), |d| {
                            d.child(
                                div()
                                    .id(SharedString::from(format!("inv-el-{id}")))
                                    .child(icon("warn", 13., t.danger_text))
                                    .tooltip(tip("Facture électronique à reprendre")),
                            )
                        }))
                    .into_any_element(),
                ))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.bill_focus(window, cx);
                    if let Some(s) = this.session() {
                        s.billing.ui.invoice = Some(id);
                    }
                    cx.notify();
                }))
                .test_support(),
        );
    }
    if list.is_empty() {
        rows = rows.child(
            div()
                .p(px(16.))
                .text_color(t.text_faint)
                .child(tr("No invoice yet")),
        );
    }
    let left = div()
        // Cède de la place à la facture ouverte, jusqu'à rester lisible.
        .w(px(540.))
        .min_w(px(400.))
        .map(|mut d| {
            d.style().flex_shrink = Some(10.);
            d
        })
        .h_full()
        .border_r_1()
        .border_color(t.line)
        .flex()
        .flex_col()
        .child(toolbar(
            t,
            div()
                .min_w_0()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(super::billing::bouton_creer(
                    "bill-new-invoice-top",
                    "Nouvelle facture",
                    t,
                    cx,
                ))
                .child(search(s, "invoices", "Search invoices", t, cx)),
            div(),
            cx,
        ))
        .child(crate::scroll::area(
            "bill-invoices",
            &s.scrolls,
            div()
                .id("bill-invoices")
                .flex_1()
                .overflow_y_scroll()
                .p(px(12.))
                .child(rows),
            t,
            cx,
        ));
    let right: AnyElement = match sel.and_then(|id| b::invoice(s, id)) {
        Some(i) => crate::ui::panel_in(format!("binv-{}", i.id), invoice_detail(s, i, t, cx))
            .into_any_element(),
        None => div().flex_1().into_any_element(),
    };
    div().flex_1().min_h_0().flex().child(left).child(
        div()
            .flex()
            .flex_1()
            .flex_basis(px(670.))
            .flex_shrink_1()
            .min_w_0()
            .h_full()
            .child(right),
    )
}

fn invoice_detail(s: &Session, i: &Invoice, t: &Tokens, cx: &mut Context<SocleApp>) -> Div {
    let avoirs = b::avoirs(s);
    let st = b::settings(s);
    let cur = super::bill_devis::devise_de(s, i.id);
    let today = super::commun::today();
    let id = i.id;
    let more_open = s.billing.ui.menu == Some(Menu::More(id));
    let state_open = s.billing.ui.menu == Some(Menu::Pick(Field::InvoiceState(id)));
    let head = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(10.))
        .child(
            div()
                .id("binv-number")
                .text_size(TEXT_XL)
                .font_weight(W_STRONG)
                .child(if i.number.is_empty() {
                    tr("Draft invoice").to_owned()
                } else {
                    i.number.clone()
                })
                .test_support(),
        )
        .child(state_chip(t, i, &avoirs, today))
        .child(div().flex_1())
        .when(!i.issued(), |d| {
            d.child(
                button("binv-issue", t, BtnKind::Primary, false)
                    .child(icon("check", 14., t.primary_ink))
                    .child(tr("Issue"))
                    .tooltip(tip(tr("Numbered in sequence, then never changed")))
                    .on_click(cx.listener(move |this, _, _, cx| this.bill_issue(id, cx)))
                    .test_support(),
            )
        })
        .when(i.issued(), |d| {
            d.child(
                button("binv-facturx", t, BtnKind::Default, false)
                    .child(icon("download", 14., t.text_muted))
                    .child(tr("Factur-X"))
                    .tooltip(tip(tr("PDF/A-3 with its EN 16931 XML")))
                    .on_click(cx.listener(move |this, _, _, cx| this.bill_pdf(id, cx)))
                    .test_support(),
            )
            .child(
                button("binv-send", t, BtnKind::Default, false)
                    .child(icon("send", 14., t.text_muted))
                    .child(tr("Send"))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.bill_dialog(Some(Dialog::Send(id)), cx)
                    }))
                    .test_support(),
            )
            .when(!i.is_credit(), |d| {
                d.child(
                    button("binv-credit", t, BtnKind::Default, false)
                        .child(icon("undo", 14., t.text_muted))
                        .child(tr("Credit note"))
                        .on_click(cx.listener(move |this, _, _, cx| this.bill_credit(id, cx)))
                        .test_support(),
                )
            })
        })
        .child(
            div()
                .relative()
                .child(
                    icon_button("binv-more", t, "more", false)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.bill_menu(Menu::More(id), cx)
                        }))
                        .test_support(),
                )
                .when(more_open, |d| d.child(invoice_more(s, i, t, cx)))
                .when(state_open, |d| {
                    d.child(pick_menu(s, Field::InvoiceState(id), t, cx))
                }),
        );
    let sub = div()
        .flex()
        .gap(px(16.))
        .text_color(t.text_muted)
        .child(i.client.shown_name().to_owned())
        .child(format!(
            "{} · {}",
            b::project_name(s, i.project.c()),
            super::bill_projects::invoice_label(i).to_lowercase()
        ))
        .child(crate::trf!(
            "{} excl. VAT",
            crate::format::money_cents(i.totals().excl, &cur)
        ));
    let mut body = div()
        .flex_1()
        .min_w_0()
        .p(px(20.))
        .flex()
        .flex_col()
        .gap(px(16.))
        .child(head)
        .child(sub);
    if !i.issued() {
        // A draft: its client, its lines, its mentions.
        body = body
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(16.))
                    .child(
                        div()
                            .w(px(260.))
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .child(
                                div()
                                    .text_size(TEXT_SM)
                                    .text_color(t.text_muted)
                                    .child(tr("Client")),
                            )
                            .child(match super::bill_rangement::client_verrouille(s, i) {
                                Some(o) => super::bill_rangement::client_fixe(s, i, &o, t)
                                    .into_any_element(),
                                None => select(
                                    "binv-client",
                                    s,
                                    t,
                                    if i.client.shown_name().is_empty() {
                                        tr("Choose a client").to_owned()
                                    } else {
                                        i.client.shown_name().to_owned()
                                    },
                                    Field::InvoiceClient(id),
                                    cx,
                                )
                                .into_any_element(),
                            }),
                    )
                    .child(
                        div()
                            .w(px(200.))
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .child(
                                div()
                                    .text_size(TEXT_SM)
                                    .text_color(t.text_muted)
                                    .child(tr("Purchase order")),
                            )
                            .child(field_box(
                                s,
                                format!("i.{id}.po"),
                                &i.client.purchase_order,
                                "PO number",
                                t,
                                false,
                            )),
                    ),
            )
            .child(lines_table(s, id, &i.lines, "i", true, t, cx))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .justify_between()
                    .gap(px(24.))
                    .child(
                        mentions(id, i.operation, i.vat_on_debits, true, div(), t, cx).w(px(290.)),
                    )
                    .child(totals_block(s, &cur, &i.lines, None, (0, None), t).ml_auto()),
            );
        return body;
    }
    // History (in-house: issued, sent by e-mail, the client's answers noted by hand).
    let mut hist = card(t).flex_1().min_w(px(270.)).child(card_head(
        "binv-hist",
        t,
        "send",
        "History",
        Some("Issued, sent by e-mail; the client's answers and payments noted here"),
    ));
    let created = i.created;
    let mut steps: Vec<(String, String)> =
        vec![(tr("Created").to_owned(), crate::format::date_time(created))];
    for st in &i.steps {
        let note = if st.note.is_empty() {
            String::new()
        } else {
            format!(" · {}", st.note)
        };
        steps.push((
            crate::i18n::tr_owned(st.state.label()),
            format!("{}{note}", crate::format::date_time(st.at)),
        ));
    }
    for r in super::bill_relance::de(s, id) {
        let qui = r
            .par
            .map(|m| format!(" · {}", b::member(s, m.c()).0))
            .unwrap_or_default();
        steps.push((
            r.niveau.nom().to_owned(),
            format!("{}{qui}", super::billing::jour_fr(r.jour)),
        ));
    }
    for (n, (a, b2)) in steps.iter().enumerate() {
        hist = hist.child(
            div()
                .id(SharedString::from(format!("binv-step-{n}")))
                .flex()
                .gap(px(10.))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .items_center()
                        .child(
                            div()
                                .size(px(8.))
                                .mt(px(5.))
                                .rounded_full()
                                .bg(t.success_text),
                        )
                        .when(n + 1 < steps.len(), |d| {
                            d.child(div().w(px(1.)).h(px(24.)).bg(t.line))
                        }),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(div().font_weight(W_MEDIUM).child(a.clone()))
                        .child(
                            div()
                                .text_size(TEXT_SM)
                                .text_color(t.text_muted)
                                .whitespace_normal()
                                .child(b2.clone()),
                        ),
                )
                .test_support(),
        );
    }
    hist = hist.child(
        div()
            .mt(px(10.))
            .flex()
            .flex_wrap()
            .gap(px(6.))
            .child(
                button("binv-state", t, BtnKind::Default, true)
                    .child(tr("Change status"))
                    .child(icon("chevron", 12., t.text_muted))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.bill_menu(Menu::Pick(Field::InvoiceState(id)), cx)
                    }))
                    .test_support(),
            )
            .when(avoirs.reste(i) > 0 && b::peut(s, Droit::Paiements), |d| {
                d.child(
                    button("binv-pay", t, BtnKind::Default, true)
                        .child(icon("euro", 12., t.text_muted))
                        .child(tr("Record a payment"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.bill_dialog(Some(Dialog::Payment(id)), cx)
                        }))
                        .test_support(),
                )
            })
            .when(
                avoirs.retard(i, super::commun::today()).is_some()
                    && i.state() != InvoiceState::Disputed
                    && b::peut(s, reelin_core::droits::Droit::Facturer),
                |d| {
                    d.child(
                        button("binv-relancer", t, BtnKind::Default, true)
                            .child(icon("mail", 12., t.text_muted))
                            .child("Relancer")
                            .on_click(
                                cx.listener(move |this, _, _, cx| this.bill_ouvrir_relance(id, cx)),
                            )
                            .test_support(),
                    )
                },
            ),
    );
    // Checked before sending.
    let mut checked = card(t).flex_1().min_w(px(270.)).child(card_head(
        "binv-checks",
        t,
        "shield",
        "Checked before sending",
        None,
    ));
    for (n, c) in checks(i, &st, b::in_sequence(s, i)).into_iter().enumerate() {
        checked = checked.child(
            div()
                .id(SharedString::from(format!("binv-check-{n}")))
                .flex()
                .items_center()
                .gap(px(8.))
                .h(px(26.))
                .child(icon(
                    if c.ok { "check" } else { "warn" },
                    13.,
                    if c.ok { t.success_text } else { t.warning_text },
                ))
                .child(
                    div()
                        .flex_1()
                        .text_color(t.text_muted)
                        .child(crate::i18n::tr_owned(c.label)),
                )
                .child(div().child(crate::i18n::tr_owned(&c.value)))
                .when(!c.ok, |d| d.tooltip(tip(tr(c.fix))))
                .test_support(),
        );
    }
    let from = crate::mailbox::of_shown(s)
        .map(|m| m.shared_or_account().to_owned())
        .unwrap_or_default();
    checked = checked.child(div().h(px(1.)).my(px(8.)).bg(t.line)).child(
        div()
            .id("binv-from")
            .flex()
            .items_center()
            .gap(px(8.))
            .child(icon("mail", 13., t.text_muted))
            .child(
                div()
                    .flex_1()
                    .text_color(t.text_muted)
                    .child(tr("Sent from")),
            )
            .child(
                div()
                    .text_color(if from.is_empty() {
                        t.warning_text
                    } else {
                        t.text
                    })
                    .child(if from.is_empty() {
                        tr("Settings › Server").to_owned()
                    } else {
                        from.to_string()
                    }),
            )
            .tooltip(tip(tr("The account signed in in Settings › Server")))
            .test_support(),
    );
    body = body
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap(px(16.))
                .child(hist)
                .child(checked),
        )
        .child(super::bill_electronique::carte(s, i, t, cx));
    // Rejected or disputed: why, and the client to fix.
    if matches!(i.state(), InvoiceState::Rejected | InvoiceState::Disputed) {
        let note = i.steps.last().map(|x| x.note.clone()).unwrap_or_default();
        let c = i.client.contact;
        body = body.child(
            div()
                .p(px(14.))
                .rounded(RADIUS_LG)
                .border_1()
                .border_color(t.danger_text.opacity(0.4))
                .bg(t.danger_bg)
                .flex()
                .items_center()
                .gap(px(12.))
                .child(icon("warn", 16., t.danger_text))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(div().font_weight(W_MEDIUM).child(crate::trf!(
                            "{} was {}",
                            i.number,
                            tr(i.state().label()).to_lowercase()
                        )))
                        .child(
                            div()
                                .text_size(TEXT_SM)
                                .text_color(t.text_muted)
                                .child(note),
                        ),
                )
                .when_some(c, |d, c| {
                    d.child(
                        button("binv-open-client", t, BtnKind::Default, false)
                            .child(icon("building", 14., t.text_muted))
                            .child(crate::trf!("Open {}", i.client.shown_name()))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.show_contact(c.c(), window, cx)
                            }))
                            .test_support(),
                    )
                }),
        );
    }
    // The lines as issued, and the payments.
    body = body
        .child(lines_table(s, id, &i.lines, "i", false, t, cx))
        .child(div().flex().justify_end().child(totals_block(
            s,
            &cur,
            &i.lines,
            None,
            (0, None),
            t,
        )));
    if !i.payments.is_empty() {
        let mut pays = card(t).child(card_head("binv-pays", t, "euro", "Payments", None));
        for (n, p) in i.payments.iter().enumerate() {
            pays = pays.child(
                div()
                    .id(SharedString::from(format!("binv-pay-{n}")))
                    .flex()
                    .gap(px(12.))
                    .child(
                        div()
                            .w(px(110.))
                            .text_color(t.text_muted)
                            .child(b::short_day(p.day)),
                    )
                    .child(div().flex_1().child(p.note.clone()))
                    .child(crate::format::money_cents(p.cents, &cur))
                    .test_support(),
            );
        }
        body = body.child(pays);
    }
    let _ = &st;
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .child(crate::scroll::area(
            "binv-detail",
            &s.scrolls,
            div()
                .id("binv-detail")
                .flex_1()
                .overflow_y_scroll()
                .child(body),
            t,
            cx,
        ))
}

fn invoice_more(s: &Session, i: &Invoice, t: &Tokens, cx: &mut Context<SocleApp>) -> AnyElement {
    let id = i.id;
    let mut m = menu_box(t).id("binv-more-menu").min_w(px(200.)).occlude();
    let item = |idk: &'static str, ico: &'static str, label: &str, danger: bool| {
        menu_item(idk, t, Some(ico), crate::i18n::tr_owned(label), danger)
    };
    m = m.child(
        item("binvm-pdf", "download", "PDF", false)
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.bill_pdf(id, cx)
            }))
            .test_support(),
    );
    if let Some(p) = i.project {
        m = m.child(
            item("binvm-project", "briefcase", "Open the project", false)
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.bill_go(View::Project(p.c()), cx)
                }))
                .test_support(),
        );
    }
    if super::bill_rangement::autre_societe_possible(s, i) {
        m = m.child(
            item(
                "binvm-societe",
                "building",
                "Facturer à une autre société…",
                false,
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                if let Some(s) = this.session() {
                    s.billing.ui.boxes.map.remove("s.societe");
                }
                this.bill_dialog(Some(Dialog::AutreSociete(id, None)), cx)
            }))
            .test_support(),
        );
    }
    if !i.issued() && super::bill_devis::tva_changee(s, &i.client) {
        m = m.child(
            item("binvm-tva", "refresh", "Reprendre la TVA du client", false)
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.bill_menu(Menu::More(id), cx);
                    this.billing_do(cx, |s| super::bill_rangement::reprendre_tva(s, id));
                }))
                .test_support(),
        );
    }
    if !i.issued() {
        m = m.child(div().h(px(1.)).my(px(4.)).bg(t.line)).child(
            item("binvm-delete", "trash", "Delete", true)
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.bill_dialog(Some(Dialog::Delete(id)), cx)
                }))
                .test_support(),
        );
    }
    popup_below(drop_in(m.test_support()), CONTROL_MD).into_any_element()
}

// ------------------------------------------------------------------ purchases (70e)

pub fn purchases(s: &Session, t: &Tokens, cx: &mut Context<SocleApp>) -> Div {
    let cur = b::settings(s).currency;
    let ui = &s.billing.ui;
    let q = query(s, "purchases", cx);
    let all = b::purchases(s);
    let to_check = all
        .iter()
        .filter(|p| p.status == PurchaseStatus::Received)
        .count();
    let mut list: Vec<&Purchase> = all
        .iter()
        .copied()
        .filter(|p| match ui.bought {
            Bought::ToCheck => matches!(
                p.status,
                PurchaseStatus::Received | PurchaseStatus::Disputed
            ),
            Bought::Approved => p.status == PurchaseStatus::Approved,
            Bought::Paid => p.status == PurchaseStatus::Paid,
            Bought::All => true,
        })
        .filter(|p| ui.liste.garde_achat(p))
        .filter(|p| {
            q.is_empty()
                || cleis_core::text::fold(&p.supplier_name).contains(&q)
                || cleis_core::text::fold(&p.number).contains(&q)
                || cleis_core::text::fold(&b::project_name(s, p.project.c())).contains(&q)
        })
        .collect();
    list.sort_by_key(|p| std::cmp::Reverse((p.date, p.created)));
    let sel = ui
        .purchase
        .filter(|id| list.iter().any(|p| p.id == *id))
        .or(list.first().map(|p| p.id));
    let seg_sel = match ui.bought {
        Bought::ToCheck => 0,
        Bought::Approved => 1,
        Bought::Paid => 2,
        Bought::All => 3,
    };
    let seg = |k: Bought, label: String, on: bool, cx: &mut Context<SocleApp>| {
        crate::ui::seg_option(SharedString::from(format!("bb-{k:?}")), t, on)
            .px(px(8.))
            .child(label)
            .on_click(cx.listener(move |this, _, _, cx| {
                if let Some(s) = this.session() {
                    s.billing.ui.bought = k;
                }
                cx.notify();
            }))
            .test_support()
            .into_any_element()
    };
    let filter = div().flex().child(crate::ui::slide_seg(
        "bb-filter",
        t,
        seg_sel,
        vec![
            seg(
                Bought::ToCheck,
                crate::trf!("To check · {}", to_check),
                seg_sel == 0,
                cx,
            ),
            seg(
                Bought::Approved,
                tr("Approved").to_owned(),
                seg_sel == 1,
                cx,
            ),
            seg(Bought::Paid, tr("Paid").to_owned(), seg_sel == 2, cx),
            seg(Bought::All, tr("All").to_owned(), seg_sel == 3, cx),
        ],
    ));
    let r = b::rates(s);
    let cols = [
        col(150.),
        col(120.),
        col(70.),
        num(100.),
        num(80.),
        FILL,
        col(130.),
        col(100.),
    ];
    let mut rows = div().flex().flex_col().child(head_row(
        t,
        &cols,
        &[
            "Supplier",
            "Number",
            "Date",
            "Excl. VAT",
            "VAT",
            "Project",
            "Category",
            "Status",
        ],
    ));
    for p in &list {
        let id = p.id;
        rows = rows.child(
            row_of(format!("bill-buy-{id}"), t, sel == Some(id))
                .on_mouse_down(
                    gpui_kit::MouseButton::Right,
                    on_right(BillTarget::Purchase(id), cx),
                )
                .child(cell(
                    cols[0],
                    div()
                        .font_weight(W_MEDIUM)
                        .overflow_hidden()
                        .text_ellipsis()
                        .child(if p.supplier_name.is_empty() {
                            tr("Supplier?").to_owned()
                        } else {
                            p.supplier_name.clone()
                        }),
                ))
                .child(cell(
                    cols[1],
                    div().text_color(t.text_muted).child(p.number.clone()),
                ))
                .child(cell(
                    cols[2],
                    div().text_color(t.text_muted).child(b::short_day(p.date)),
                ))
                .child(cell(cols[3], crate::format::money_cents(p.excl, &cur)))
                .child(cell(
                    cols[4],
                    div()
                        .text_color(t.text_muted)
                        .child(crate::format::money_cents(p.vat, &cur)),
                ))
                .child(cell(
                    cols[5],
                    if p.project.is_some() {
                        b::project_name(s, p.project.c())
                    } else {
                        tr("— Overheads").to_owned()
                    },
                ))
                .child(cell(
                    cols[6],
                    if p.category.is_empty() {
                        div()
                    } else {
                        chip(t, Tone::Neutral, crate::i18n::tr_owned(&p.category), false)
                    },
                ))
                .child(cell(cols[7], purchase_chip(t, p.status)))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.bill_focus(window, cx);
                    if let Some(s) = this.session() {
                        s.billing.ui.purchase = Some(id);
                    }
                    cx.notify();
                }))
                .test_support(),
        );
    }
    let drop_bg = t.accent_soft;
    let list_area = div()
        .id("bill-buy-drop")
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .drag_over::<ExternalPaths>(move |d, _, _, _| d.bg(drop_bg))
        .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| {
            this.bill_add_files(paths.paths().to_vec(), cx);
        }))
        .child(crate::scroll::area(
            "bill-buys",
            &s.scrolls,
            div()
                .id("bill-buys")
                .flex_1()
                .overflow_y_scroll()
                .p(px(12.))
                .child(rows)
                .when(list.is_empty(), |d| {
                    d.child(
                        div()
                            .id("bill-buy-empty")
                            .mt(px(16.))
                            .p(px(24.))
                            .rounded(RADIUS_LG)
                            .border_1()
                            .border_dashed()
                            .border_color(t.line_strong)
                            .flex()
                            .flex_col()
                            .items_center()
                            .gap(px(6.))
                            .text_color(t.text_muted)
                            .child(icon("upload", 16., t.text_muted))
                            .child(tr("Drop a supplier's invoice here"))
                            .tooltip(tip(tr("A Factur-X PDF or its XML is read; any other file is kept with a purchase to fill in")))
                            .test_support(),
                    )
                }),
            t,
            cx,
        ));
    let right: AnyElement = match sel.and_then(|id| b::purchase(s, id)) {
        Some(p) => crate::ui::panel_in(format!("bbuy-{}", p.id), purchase_panel(s, p, &r, t, cx))
            .into_any_element(),
        None => div().into_any_element(),
    };
    div()
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .child(toolbar(
            t,
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(super::billing::bouton_creer(
                    "bill-new-purchase",
                    "Nouvel achat",
                    t,
                    cx,
                ))
                .child(filter)
                .child(search(s, "purchases", "Search purchases", t, cx)),
            button("bill-buy-files", t, BtnKind::Default, false)
                .child(icon("upload", 14., t.text_muted))
                .child(tr("Add from files…"))
                .tooltip(tip(tr(
                    "Supplier and freelancer invoices: Factur-X is read",
                )))
                .on_click(cx.listener(|this, _, _, cx| this.bill_choose_files(cx)))
                .test_support(),
            cx,
        ))
        .child(
            div()
                .flex_1()
                .min_h_0()
                .flex()
                .child(list_area)
                .child(right),
        )
}

fn purchase_panel(
    s: &Session,
    p: &Purchase,
    r: &Rates,
    t: &Tokens,
    cx: &mut Context<SocleApp>,
) -> Div {
    let cur = b::settings(s).currency;
    let id = p.id;
    let k = |f: &str| format!("p.{id}.{f}");
    let label = |l: &str| {
        div()
            .text_size(TEXT_SM)
            .text_color(t.text_muted)
            .child(crate::i18n::tr_owned(l))
    };
    let supplier = if p.supplier_name.is_empty() {
        tr("Supplier?").to_owned()
    } else {
        p.supplier_name.clone()
    };
    div()
        .w(px(320.))
        .flex_none()
        .h_full()
        .border_l_1()
        .border_color(t.line)
        .flex()
        .flex_col()
        .child(crate::scroll::area(
            "bbuy-panel",
            &s.scrolls,
            div()
                .id("bbuy-panel")
                .flex_1()
                .overflow_y_scroll()
                .p(px(14.))
                .flex()
                .flex_col()
                .gap(px(10.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .child(avatar(t, &crate::org::initials(&supplier), 26.))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .child(div().font_weight(W_MEDIUM).child(supplier.clone()))
                                .child(div().text_size(TEXT_SM).text_color(t.text_muted).child(
                                    format!(
                                        "{} · {}",
                                        crate::i18n::tr_owned(&p.category),
                                        p.number
                                    ),
                                )),
                        ),
                )
                .child(
                    div()
                        .id("bbuy-file")
                        .h(px(120.))
                        .rounded(RADIUS_LG)
                        .border_1()
                        .border_color(t.line)
                        .bg(t.surface_raised)
                        .flex()
                        .flex_col()
                        .items_center()
                        .justify_center()
                        .gap(px(6.))
                        .text_size(TEXT_SM)
                        .text_color(t.text_muted)
                        .child(icon("file", 22., t.text_muted))
                        .child(
                            p.file
                                .as_ref()
                                .map(|f| f.1.clone())
                                .unwrap_or_else(|| tr("No file").to_owned()),
                        )
                        .when(p.file.is_some(), |d| {
                            d.cursor_pointer()
                                .hover(|d| d.bg(t.surface_hover))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.bill_purchase_file(id, cx)
                                }))
                        })
                        .test_support(),
                )
                .map(|d| match super::bill_frais::resume(s, p, t, cx) {
                    Some(r) => d.child(r),
                    None => d
                        .child(
                            div()
                                .flex()
                                .justify_between()
                                .child(div().text_color(t.text_muted).child(p.description.clone()))
                                .child(
                                    div()
                                        .font_weight(W_MEDIUM)
                                        .child(crate::format::money_cents(p.excl, &cur)),
                                ),
                        )
                        .when(!p.mention.is_empty(), |d| {
                            d.child(
                                div()
                                    .text_size(TEXT_SM)
                                    .text_color(t.text_muted)
                                    .child(crate::i18n::tr_owned(&p.mention)),
                            )
                        })
                        .child(label("Supplier"))
                        .child(select(
                            "bbuy-supplier",
                            s,
                            t,
                            supplier.clone(),
                            Field::PurchaseSupplier(id),
                            cx,
                        ))
                        .child(
                            div()
                                .flex()
                                .gap(px(8.))
                                .child(
                                    div()
                                        .flex_1()
                                        .flex()
                                        .flex_col()
                                        .gap(px(2.))
                                        .child(label("Number"))
                                        .child(field_box(
                                            s,
                                            k("number"),
                                            &p.number,
                                            "No.",
                                            t,
                                            false,
                                        )),
                                )
                                .child(
                                    div()
                                        .w(px(140.))
                                        .flex()
                                        .flex_col()
                                        .gap(px(2.))
                                        .child(label("Date"))
                                        .child(super::billing::date_box(
                                            s,
                                            k("date"),
                                            p.date,
                                            t,
                                            cx,
                                        )),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(2.))
                                .child(label("À payer avant le"))
                                .child(super::billing::date_ou_vide(
                                    s,
                                    k("echeance"),
                                    p.echeance,
                                    t,
                                    cx,
                                )),
                        )
                        .child(
                            div()
                                .flex()
                                .gap(px(8.))
                                .child(
                                    div()
                                        .flex_1()
                                        .flex()
                                        .flex_col()
                                        .gap(px(2.))
                                        .child(label("Excl. VAT"))
                                        .child(field_box(
                                            s,
                                            k("excl"),
                                            &crate::format::money_cents(p.excl, &cur),
                                            "0",
                                            t,
                                            false,
                                        )),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .flex()
                                        .flex_col()
                                        .gap(px(2.))
                                        .child(label("VAT"))
                                        .child(field_box(
                                            s,
                                            k("vat"),
                                            &crate::format::money_cents(p.vat, &cur),
                                            "0",
                                            t,
                                            false,
                                        )),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(2.))
                                .child(label("Description"))
                                .child(field_box(
                                    s,
                                    k("desc"),
                                    &p.description,
                                    "3 days camera operator × 400 €",
                                    t,
                                    false,
                                )),
                        )
                        .child(label("Project"))
                        .child(select(
                            "bbuy-project",
                            s,
                            t,
                            if p.project.is_some() {
                                b::project_name(s, p.project.c())
                            } else {
                                tr("— Overheads").to_owned()
                            },
                            Field::PurchaseProject(id),
                            cx,
                        ))
                        .child(label("Activity"))
                        .child(select(
                            "bbuy-activity",
                            s,
                            t,
                            p.activity
                                .as_deref()
                                .and_then(|a| r.activity(a))
                                .map(|a| a.name.clone())
                                .unwrap_or_else(|| tr("No activity").to_owned()),
                            Field::PurchaseActivity(id),
                            cx,
                        ))
                        .child(label("Category"))
                        .child(select(
                            "bbuy-category",
                            s,
                            t,
                            if p.category.is_empty() {
                                tr("Choose").to_owned()
                            } else {
                                crate::i18n::tr_owned(&p.category)
                            },
                            Field::PurchaseCategory(id),
                            cx,
                        ))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .text_color(t.text_muted)
                                        .child(tr("Rebill to the client")),
                                )
                                .child(
                                    switch("bbuy-rebill", t, p.rebill)
                                        .tooltip(tip(tr("Offered on the client's next invoice")))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.bill_doc_flag(id, "rebill", cx)
                                        }))
                                        .test_support(),
                                ),
                        )
                        .when_some(p.rebilled_on.and_then(|i| b::invoice(s, i)), |d, i| {
                            d.child(
                                div()
                                    .text_size(TEXT_SM)
                                    .text_color(t.text_muted)
                                    .child(crate::trf!("Rebilled on {}", i.number)),
                            )
                        }),
                }),
            t,
            cx,
        ))
        .child(
            div()
                .p(px(14.))
                .border_t_1()
                .border_color(t.line)
                .flex()
                .gap(px(8.))
                .when(p.status != PurchaseStatus::Disputed, |d| {
                    d.child(
                        button("bbuy-dispute", t, BtnKind::Default, false)
                            .flex_1()
                            .justify_center()
                            .child(icon("x", 14., t.text_muted))
                            .child(tr("Dispute"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.bill_purchase_status(id, PurchaseStatus::Disputed, cx)
                            }))
                            .test_support(),
                    )
                })
                .when(
                    matches!(
                        p.status,
                        PurchaseStatus::Received | PurchaseStatus::Disputed
                    ),
                    |d| {
                        d.child(
                            button("bbuy-approve", t, BtnKind::Primary, false)
                                .flex_1()
                                .justify_center()
                                .child(icon("check", 14., t.primary_ink))
                                .child(tr("Approve"))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.bill_purchase_status(id, PurchaseStatus::Approved, cx)
                                }))
                                .test_support(),
                        )
                    },
                )
                .when(p.status == PurchaseStatus::Approved, |d| {
                    d.child(
                        button("bbuy-paid", t, BtnKind::Primary, false)
                            .flex_1()
                            .justify_center()
                            .child(icon("euro", 14., t.primary_ink))
                            .child(tr("Mark paid"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.bill_purchase_status(id, PurchaseStatus::Paid, cx)
                            }))
                            .test_support(),
                    )
                }),
        )
}
