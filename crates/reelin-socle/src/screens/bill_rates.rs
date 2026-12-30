//! Activities and costs (70i): the activities sold and each person's cost, who sees what; Settings ›
//! Billing (70h): the company, sending, numbering, VAT, documents; a contact's Billing tab (70g).

use super::billing::*;
use crate::app::{Session, SocleApp};
use crate::billing as b;
use crate::billing::VersReelin;
use crate::i18n::tr;
use crate::theme::*;
use crate::ui::*;
use cleis_core::Contact;
use gpui_kit::TestSupportExt;
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, Div, SharedString, div, px};
use reelin_core::facturation::*;

impl SocleApp {
    /// Who sees what (70i): a choice made by an admin.
    pub fn bill_visibility(&mut self, key: &'static str, n: usize, cx: &mut Context<Self>) {
        self.billing_do(cx, |s| {
            if !b::is_admin(s) {
                return Ok(());
            }
            let mut r = b::rates(s);
            let w = [Who::Admins, Who::Some, Who::Everyone][n.min(2)];
            match key {
                "time" => r.visibility.time = w,
                "margins" => r.visibility.margins = w,
                "done" => r.visibility.done_only = n == 1,
                _ => {}
            }
            b::save(s, r, tr("Who sees what"))
        });
    }

    /// Settings › Billing: a switch or a choice (70h).
    pub fn bill_setting(&mut self, key: &'static str, cx: &mut Context<Self>) {
        self.billing_do(cx, |s| {
            let Some(sp) = b::space(s) else { return Ok(()) };
            let mut st = b::settings(s);
            st.space = sp.r();
            match key {
                "standard" => st.regime = Regime::Standard,
                "franchise" => st.regime = Regime::Franchise,
                "debits" => st.vat_on_debits = !st.vat_on_debits,
                "fin-de-mois" => st.fin_de_mois = !st.fin_de_mois,
                "annee-civile" => st.annee_debut = 0,
                "annee-exercice" => st.annee_debut = crate::reelin::debut_exercice(),
                "doc-fr" => st.doc_language = "fr".into(),
                "doc-en" => st.doc_language = "en".into(),
                _ => {}
            }
            b::save(s, st, tr("Billing settings"))
        });
    }

    /// The top bar's button of the Billing tab (70a-70e).
    pub fn bill_primary(
        &mut self,
        id: &str,
        window: &mut gpui_kit::Window,
        cx: &mut Context<Self>,
    ) {
        match id {
            "reelin-new-dossier" => {
                if let Some(s) = self.session() {
                    s.billing.ui.reelin_demande = Some(crate::reelin::Demande::NouveauDossier);
                }
                cx.notify();
            }
            "bill-new-quote" => self.bill_new_quote(None, cx),
            "bill-new-invoice-top" => {
                let mut made = None;
                self.billing_do(cx, |s| {
                    let Some(sp) = b::space(s) else { return Ok(()) };
                    let st = b::settings(s);
                    let today = super::commun::today();
                    let inv = Invoice {
                        id: doc_id(),
                        space: sp.r(),
                        date: today,
                        due: st.delai().echeance(today),
                        vat_on_debits: st.vat_on_debits,
                        operation: Operation::Services,
                        created: cleis_core::now(),
                        ..Default::default()
                    };
                    made = Some(inv.id);
                    b::save(s, inv, tr("New invoice"))
                });
                if let Some(s) = self.session() {
                    s.billing.ui.invoice = made;
                }
                cx.notify();
            }
            "bill-new-purchase" => self.bill_new_purchase(None, cx),
            _ => {}
        }
        let _ = window;
    }
}

// ------------------------------------------------------------------ Settings › Billing (70h)

pub fn settings_page(s: &Session, t: &Tokens, cx: &mut Context<SocleApp>) -> Div {
    let heading = div()
        .text_size(TEXT_XL)
        .line_height(px(26.))
        .font_weight(W_STRONG)
        .child(tr("Billing"));
    if b::space(s).is_none() {
        let can_make = b::is_admin(s) && b::known_space(s).is_none();
        return div().flex().flex_col().gap(px(16.)).child(heading).child(
            section(t)
                .child(
                    div()
                        .id("bset-none")
                        .text_color(t.text_muted)
                        .child(if can_make {
                            tr("No Billing space yet")
                        } else {
                            tr("Ask an admin to add you to the Billing space")
                        })
                        .test_support(),
                )
                .when(can_make, |d| {
                    d.child(
                        div().pt(px(8.)).child(
                            button("bset-make", t, BtnKind::Primary, false)
                                .child(tr("Create the Billing space"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.billing_create_space(cx);
                                    cx.notify();
                                }))
                                .test_support(),
                        ),
                    )
                }),
        );
    }
    let st = b::settings(s);
    let row = |label: &str, el: AnyElement| {
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(16.))
            .min_h(px(44.))
            .border_b_1()
            .border_color(t.line)
            .child(div().child(crate::i18n::tr_owned(label)))
            .child(
                div()
                    .w(px(280.))
                    .flex()
                    .justify_end()
                    .child(div().w_full().flex().justify_end().child(el)),
            )
    };
    let bx = |k: &str, v: &str, ph: &'static str| field_box(s, format!("set.{k}"), v, ph, t, false);
    let masked = if st.iban.len() > 8 {
        let flat: String = st.iban.chars().filter(|c| !c.is_whitespace()).collect();
        format!("{} •••• •••• {}", &flat[..4], &flat[flat.len() - 4..])
    } else if st.iban.is_empty() {
        tr("None").to_owned()
    } else {
        st.iban.clone()
    };
    let company = section(t)
        .child(section_title(t, tr("Company")))
        .child(row(
            "Legal name",
            bx("legal_name", &st.legal_name, "Example Studio SAS"),
        ))
        // Reelin (19/12/2026) : pied de page des documents.
        .child(row(
            "Forme juridique",
            bx("legal_form", &st.legal_form, "SAS"),
        ))
        .child(row("Capital", bx("capital", &st.capital, "10 000 €")))
        // Maquette « PdfMentions » : la ville du greffe, imprimée « RCS Lyon ».
        .child(row("RCS", bx("rcs", &st.rcs, "Lyon")))
        .child(row(
            "SIREN · SIRET",
            bx(
                "ids",
                &if st.siret.is_empty() {
                    st.siren.clone()
                } else {
                    format!("{} · {}", st.siren, st.siret)
                },
                "900 990 042 · 900 990 042 00021",
            ),
        ))
        .child(row(
            "VAT number",
            bx("vat_number", &st.vat_number, "FR 34 900990042"),
        ))
        .child(row(
            "Address",
            bx("address", &st.address, "8 rue de l'Exemple, 69002 Lyon"),
        ))
        .child(row(
            "Bank details",
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .child(
                    div()
                        .id("bset-iban")
                        .text_color(t.text_muted)
                        .child(masked)
                        .test_support(),
                )
                .child(
                    button("bset-bank", t, BtnKind::Default, true)
                        .child(icon("lock", 12., t.text_muted))
                        .child(tr("Change"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(s) = this.session() {
                                s.tab = crate::app::Tab::Settings;
                            }
                            this.bill_dialog(Some(Dialog::Bank), cx)
                        }))
                        .test_support(),
                )
                .into_any_element(),
        ));
    let mailbox = crate::mailbox::of_shown(s);
    let from = mailbox
        .as_ref()
        .map(|m| m.shared_or_account().to_owned())
        .unwrap_or_default();
    let sending = section(t)
        .child(section_title(t, tr("Sending")))
        .child(
            div()
                .p(px(12.))
                .rounded(RADIUS_LG)
                .border_1()
                .border_color(t.line)
                .flex()
                .items_center()
                .gap(px(12.))
                .child(
                    div()
                        .size(px(32.))
                        .rounded(RADIUS_MD)
                        .bg(t.surface_active)
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(icon("mail", 16., t.text_muted)),
                )
                .child(
                    // Le compte, sur une ligne ; ce qu'il fait en info-bulle (peu de texte
                    // visible) : la pastille et le bouton restent dans la carte (19/12/2026).
                    div()
                        .id("bset-from")
                        .flex_1()
                        .min_w_0()
                        .whitespace_nowrap()
                        .overflow_hidden()
                        .text_ellipsis()
                        .font_weight(W_MEDIUM)
                        .child(if from.is_empty() {
                            tr("No sending account").to_owned()
                        } else {
                            from.to_string()
                        })
                        .tooltip(tip(tr(
                            "Quotes, invoices and reminders go by e-mail from this account",
                        )))
                        .test_support(),
                )
                .child(div().flex_shrink_0().child(if from.is_empty() {
                    chip(t, Tone::Warn, tr("To set up").to_owned(), false)
                } else {
                    chip(t, Tone::Ok, tr("Signed in").to_owned(), false)
                }))
                .child(
                    // Le compte d'envoi est la boîte mail de l'organisation (`mailbox::of_shown`).
                    button("bset-server", t, BtnKind::Default, true)
                        .flex_shrink_0()
                        .child("Régler")
                        .tooltip(tip("Dans Réglages › Connexions"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.demander(crate::reelin::Demande::BoitePartagee, cx)
                        }))
                        .test_support(),
                ),
        )
        .child(row(
            "Invoice format",
            div()
                .text_color(t.text_muted)
                .child(tr("Factur-X PDF (EN 16931)"))
                .into_any_element(),
        ))
        .child(row(
            "Purchases received",
            div()
                .text_color(t.text_muted)
                .child(tr("Into Billing › Purchases, to check"))
                .into_any_element(),
        ));
    let today = super::commun::today();
    let preview = |p: &str| {
        let y = st.annee_des_numeros(today);
        number(p, y, 1)
    };
    let seg = |k: &'static str, label: &str, on: bool, cx: &mut Context<SocleApp>| {
        crate::ui::seg_option(SharedString::from(format!("bset-{k}")), t, on)
            .px(px(8.))
            .child(crate::i18n::tr_owned(label))
            .on_click(cx.listener(move |this, _, _, cx| this.bill_setting(k, cx)))
            .test_support()
            .into_any_element()
    };
    let numbering = section(t)
        .flex_1()
        .child(section_title(t, tr("Numbering")))
        .child(row(
            "Quotes",
            div()
                .w(px(200.))
                .flex()
                .flex_col()
                .items_end()
                .child(bx("quote_pattern", &st.quote_pattern, "D-{YYYY}-{###}"))
                .child(
                    div()
                        .text_size(TEXT_XS)
                        .text_color(t.text_faint)
                        .child(preview(&st.quote_pattern)),
                )
                .into_any_element(),
        ))
        .child(row(
            "Invoices",
            div()
                .w(px(200.))
                .flex()
                .flex_col()
                .items_end()
                .child(bx(
                    "invoice_pattern",
                    &st.invoice_pattern,
                    "F-{YYYY}-{####}",
                ))
                .child(
                    div()
                        .text_size(TEXT_XS)
                        .text_color(t.text_faint)
                        .child(preview(&st.invoice_pattern)),
                )
                .into_any_element(),
        ))
        .child(row(
            "Credit notes",
            div()
                .w(px(200.))
                .flex()
                .flex_col()
                .items_end()
                .child(bx("credit_pattern", &st.credit_pattern, "A-{YYYY}-{###}"))
                .child(
                    div()
                        .text_size(TEXT_XS)
                        .text_color(t.text_faint)
                        .child(preview(&st.credit_pattern)),
                )
                .into_any_element(),
        ))
        .when(crate::reelin::debut_exercice() != 1 || st.annee_debut > 1, |d| {
            let exercice = st.annee_debut > 1;
            d.child(row(
                "Année des numéros",
                div()
                    .id("bset-annee")
                    .tooltip(crate::ui::tip(
                        "Exercice : les numéros portent l'année où l'exercice commence, jusqu'à sa fin. Factures et avoirs au même motif partagent la même suite",
                    ))
                    .child(crate::ui::slide_seg(
                        "bset-annee-seg",
                        t,
                        usize::from(exercice),
                        vec![
                            seg("annee-civile", "Civile", !exercice, cx),
                            seg("annee-exercice", "Exercice", exercice, cx),
                        ],
                    ))
                    .into_any_element(),
            ))
        });
    let franchise = st.regime == Regime::Franchise;
    let vat = section(t)
        .flex_1()
        .child(section_title(t, tr("VAT")))
        .child(row(
            "Regime",
            div()
                .flex()
                .child(crate::ui::slide_seg(
                    "bset-regime",
                    t,
                    usize::from(franchise),
                    vec![
                        seg("standard", "Standard", !franchise, cx),
                        seg("franchise", "Franchise (293 B)", franchise, cx),
                    ],
                ))
                .into_any_element(),
        ))
        .child(row(
            "VAT on debits",
            switch("bset-debits", t, st.vat_on_debits)
                .on_click(cx.listener(|this, _, _, cx| this.bill_setting("debits", cx)))
                .test_support()
                .into_any_element(),
        ))
        .child(row(
            "Default rate",
            bx("vat_rate", &b::pct_text(st.vat_rate), "20 %"),
        ));
    let fr_docs = st.doc_language != "en";
    let docs = section(t)
        .child(section_title(t, tr("Documents")))
        .child(row(
            "Language",
            div()
                .flex()
                .id("bset-language")
                .tooltip(crate::ui::tip(tr(
                    "Quotes, invoices and their e-mails; an invoice is written in French",
                )))
                .child(crate::ui::slide_seg(
                    "bset-doc-language",
                    t,
                    usize::from(!fr_docs),
                    vec![
                        seg("doc-fr", "French", fr_docs, cx),
                        seg("doc-en", "English", !fr_docs, cx),
                    ],
                ))
                .into_any_element(),
        ))
        .child(row(
            "Payment (days)",
            bx("payment_days", &st.payment_days.to_string(), "30"),
        ))
        .child(row(
            "Fin de mois",
            crate::ui::switch("bset-fin-de-mois", t, st.fin_de_mois)
                .tooltip(crate::ui::tip(
                    "L'échéance tombe à la fin du mois atteint. Entre professionnels : 60 jours au plus, ou 45 jours fin de mois",
                ))
                .on_click(cx.listener(|this, _, _, cx| this.bill_setting("fin-de-mois", cx)))
                .test_support()
                .into_any_element(),
        ))
        .child(row(
            "Payment terms",
            bx("payment_terms", &st.payment_terms, "30 days, transfer"),
        ))
        .child(row(
            "Late penalties",
            bx("penalties", &st.penalties, "3 × legal rate + €40"),
        ))
        .child(row(
            "Escompte",
            bx(
                "escompte",
                &st.escompte,
                "Pas d'escompte pour paiement anticipé",
            ),
        ))
        .child(row(
            "Quotes valid (days)",
            bx("quote_valid_days", &st.quote_valid_days.to_string(), "30"),
        ))
        .child(row(
            "Deposit on signature",
            bx("deposit", &format!("{} %", st.deposit), "30 %"),
        ))
        .child(row(
            "Hours in a working day",
            bx("hours_a_day", &st.hours_a_day.to_string(), "7"),
        ));
    div()
        .flex()
        .flex_col()
        .gap(px(16.))
        .child(heading)
        .child(company)
        .child(crate::ui::two(numbering, vat))
        // D-249: the small cards two by two.
        .child(crate::ui::two(sending, docs))
        .child(super::bill_electronique::renvoi(s, t, cx))
}

// ------------------------------------------------------------------ a contact's Billing (70g)

/// The Billing tab is offered with Billing on, or when the contact already has its details.
pub fn contact_tab_shown(s: &Session, c: &Contact) -> bool {
    c.billing.is_some() || b::space(s).is_some()
}

pub fn contact_tab(s: &Session, c: &Contact, t: &Tokens, cx: &mut Context<SocleApp>) -> Div {
    let bl = c.billing.clone().unwrap_or_default();
    let id = c.id;
    let k = |f: &str| format!("c.{id}.{f}");
    let row = |label: &str, key: &str, v: &str, ph: &'static str| {
        div()
            .flex()
            .items_start()
            .gap(px(8.))
            .min_h(px(30.))
            .child(
                div()
                    .w(px(110.))
                    .flex_none()
                    .pt(px(4.))
                    .text_size(TEXT_SM)
                    .text_color(t.text_muted)
                    .child(crate::i18n::tr_owned(label)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(bare_box(s, k(key), v, ph, t)),
            )
    };
    let cur = b::settings(s).currency;
    let money = |v: Option<i64>| v.map(|c| b::whole(c, &cur)).unwrap_or_default();
    let mut d = div()
        .p(px(12.))
        .flex()
        .flex_col()
        .gap(px(2.))
        .child(row("Legal name", "legal_name", &bl.legal_name, "—"))
        .child(row("SIREN", "siren", &bl.siren, "—"))
        .child(row("SIRET (head office)", "siret", &bl.siret, "—"))
        .child(row("VAT number", "vat_number", &bl.vat_number, "—"))
        .child(row("Head office", "head_office", &bl.head_office, "—"))
        .child(row(
            "Billing address",
            "billing_address",
            &bl.billing_address,
            "—",
        ))
        .child(row(
            "Delivery address",
            "delivery_address",
            &bl.delivery_address,
            "—",
        ))
        .child(row(
            "VAT",
            "vat_rate",
            &bl.vat_rate.map(b::pct_text).unwrap_or_default(),
            "—",
        ))
        .when(b::space(s).is_some(), |d| {
            d.child(super::bill_devis::conditions_contact(s, id, t, cx))
        })
        .child(row("Invoices to", "invoice_email", &bl.invoice_email, "—"))
        .child(div().h(px(1.)).my(px(8.)).bg(t.line))
        .child(
            div()
                .text_size(TEXT_SM)
                .text_color(t.text_muted)
                .child(tr("Freelancer's rate")),
        )
        .child(row("Per day", "rate_day", &money(bl.rate_day), "—"))
        .child(row("Per hour", "rate_hour", &money(bl.rate_hour), "—"));
    // In Billing: its projects, invoiced, overdue (members only).
    if b::space(s).is_some() {
        let projects = b::projects(s)
            .into_iter()
            .filter(|p| p.client == Some(id))
            .count();
        let inv: Vec<&Invoice> = b::invoices(s)
            .into_iter()
            .filter(|i| i.client.contact == Some(id.r()))
            .collect();
        let avoirs = b::avoirs(s);
        let invoiced: i64 = inv
            .iter()
            .filter(|i| avoirs.compte(i))
            .map(|i| i.totaux_eur().excl)
            .sum();
        let today = super::commun::today();
        let late = inv
            .iter()
            .filter(|i| avoirs.retard(i, today).is_some())
            .count();
        let bought: i64 = b::purchases(s)
            .iter()
            .filter(|p| p.supplier == Some(id.r()) && p.counts())
            .map(|p| p.excl)
            .sum();
        d = d
            .child(div().h(px(1.)).my(px(8.)).bg(t.line))
            .child(
                div()
                    .text_size(TEXT_SM)
                    .text_color(t.text_muted)
                    .child(tr("In Billing")),
            )
            .child(
                div()
                    .id("ctab-billing-sum")
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .mt(px(4.))
                    .cursor_pointer()
                    .child(icon("briefcase", 13., t.text_muted))
                    .child(crate::i18n::plural(projects, "{} project", "{} projects"))
                    .child(div().text_color(t.text_muted).child("·"))
                    .child(crate::trf!("{} invoiced", b::whole(invoiced, &cur)))
                    .when(bought > 0, |d| {
                        d.child(div().text_color(t.text_muted).child("·"))
                            .child(crate::trf!("{} bought", b::whole(bought, &cur)))
                    })
                    .child(div().flex_1())
                    .child(
                        div()
                            .text_color(if late > 0 {
                                t.warning_text
                            } else {
                                t.success_text
                            })
                            .child(crate::i18n::plural(late, "{} overdue", "{} overdue")),
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.bill_go(View::Clients, cx)))
                    .test_support(),
            );
    }
    d
}
