//! Rates & costs (70i): the activities sold and each person's cost, who sees what; Settings ›
//! Billing (70h): the company, sending, numbering, VAT, documents; a contact's Billing tab (70g).

use super::billing::*;
use crate::app::{CleisApp, Session};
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

// ------------------------------------------------------------------ Rates & costs (70i)

pub fn rates(s: &Session, t: &Tokens, cx: &mut Context<CleisApp>) -> Div {
    let cur = b::settings(s).currency;
    let r = b::rates(s);
    let admin = b::is_admin(s);
    // The catalog.
    let cols = [FILL, col(110.), num(100.), num(100.), col(170.)];
    let mut acts = div().flex().flex_col().child(head_row(
        t,
        &cols,
        &["Activity", "Sold by", "Day", "Hour", "Quote section"],
    ));
    for (i, a) in r.activities.iter().enumerate() {
        let k = |f: &str| format!("act.{i}.{f}");
        let money = |v: Option<i64>| v.map(|c| b::whole(c, &cur)).unwrap_or_default();
        let ro = |v: String| {
            div()
                .child(if v.is_empty() { "—".into() } else { v })
                .into_any_element()
        };
        let day = if a.unit == Unit::Flat {
            a.flat.or(a.day)
        } else {
            a.day
        };
        acts = acts.child(
            div()
                .id(SharedString::from(format!("bill-act-{i}")))
                .h(px(36.))
                .flex()
                .items_center()
                .border_b_1()
                .border_color(t.line)
                .when(admin, |d| {
                    d.on_mouse_down(
                        gpui_kit::MouseButton::Right,
                        on_right(BillTarget::Activity(i), cx),
                    )
                })
                .child(cell(
                    cols[0],
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .w_full()
                        .child(icon(act_icon(Some(a)), 14., t.text_muted))
                        .child(div().flex_1().font_weight(W_MEDIUM).child(if admin {
                            bare_box(s, k("name"), &a.name, "Activity", t)
                        } else {
                            a.name.clone().into_any_element()
                        })),
                ))
                .child(cell(
                    cols[1],
                    if admin {
                        select(
                            format!("bill-act-unit-{i}"),
                            s,
                            t,
                            crate::i18n::tr_owned(a.unit.label()),
                            Field::ActUnit(i),
                            cx,
                        )
                    } else {
                        div()
                            .text_color(t.text_muted)
                            .child(crate::i18n::tr_owned(a.unit.label()))
                            .into_any_element()
                    },
                ))
                .child(cell(
                    cols[2],
                    if admin {
                        div()
                            .w_full()
                            .child(bare_box(s, k("day"), &money(day), "—", t))
                            .into_any_element()
                    } else {
                        ro(money(day))
                    },
                ))
                .child(cell(
                    cols[3],
                    if admin && a.unit != Unit::Flat {
                        div()
                            .w_full()
                            .child(bare_box(
                                s,
                                k("hour"),
                                &a.hour
                                    .map(|h| crate::trf!("{} / h", b::whole(h, &cur)))
                                    .unwrap_or_default(),
                                "—",
                                t,
                            ))
                            .into_any_element()
                    } else {
                        ro(a.hour
                            .map(|h| crate::trf!("{} / h", b::whole(h, &cur)))
                            .unwrap_or_default())
                    },
                ))
                .child(cell(
                    cols[4],
                    if admin {
                        div()
                            .w_full()
                            .child(bare_box(s, k("section"), &a.section, "Section", t))
                            .into_any_element()
                    } else if a.section.is_empty() {
                        div().into_any_element()
                    } else {
                        chip(t, Tone::Neutral, a.section.clone(), false).into_any_element()
                    },
                ))
                .test_support(),
        );
    }
    if r.activities.is_empty() {
        acts = acts.child(
            div()
                .p(px(16.))
                .text_color(t.text_faint)
                .child(tr("No activity yet")),
        );
    }
    // The costs (admins; everyone when Who sees what says so).
    let costs = b::costs(s).filter(|_| b::sees_costs(s));
    let edit_costs = admin && b::admin_space(s).is_some();
    let ccols = [FILL, col(120.), num(130.), col(300.)];
    let mut people = div().flex().flex_col().child(head_row(
        t,
        &ccols,
        &["Person", "Kind", "Cost per day", "Usual activities"],
    ));
    if let Some(c) = &costs {
        for (i, p) in c.people.iter().enumerate() {
            let k = |f: &str| format!("cost.{i}.{f}");
            let name = if p.name.is_empty() {
                tr("Choose a person").to_owned()
            } else {
                p.name.clone()
            };
            let cost = p
                .per_day
                .map(|d| b::whole(d, &cur))
                .or(p.per_hour.map(|h| crate::trf!("{} / h", b::whole(h, &cur))))
                .unwrap_or_default();
            let usual = p
                .activities
                .iter()
                .filter_map(|a| r.activity(a).map(|a| a.name.clone()))
                .collect::<Vec<_>>()
                .join(", ");
            people = people.child(
                div()
                    .id(SharedString::from(format!("bill-cost-{i}")))
                    .h(px(36.))
                    .flex()
                    .items_center()
                    .border_b_1()
                    .border_color(t.line)
                    .when(edit_costs, |d| {
                        d.on_mouse_down(
                            gpui_kit::MouseButton::Right,
                            on_right(BillTarget::Cost(i), cx),
                        )
                    })
                    .child(cell(
                        ccols[0],
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .w_full()
                            .child(avatar(t, &crate::org::initials(&p.name), 20.))
                            .child(div().flex_1().child(if edit_costs {
                                select(
                                    format!("bill-cost-person-{i}"),
                                    s,
                                    t,
                                    name.clone(),
                                    Field::CostPerson(i),
                                    cx,
                                )
                            } else {
                                name.clone().into_any_element()
                            })),
                    ))
                    .child(cell(
                        ccols[1],
                        if edit_costs {
                            select(
                                format!("bill-cost-kind-{i}"),
                                s,
                                t,
                                crate::i18n::tr_owned(if p.kind == CostKind::Staff {
                                    "Staff"
                                } else {
                                    "Freelancer"
                                }),
                                Field::CostKind(i),
                                cx,
                            )
                        } else {
                            chip(
                                t,
                                if p.kind == CostKind::Staff {
                                    Tone::Ok
                                } else {
                                    Tone::Set
                                },
                                crate::i18n::tr_owned(if p.kind == CostKind::Staff {
                                    "Staff"
                                } else {
                                    "Freelancer"
                                }),
                                false,
                            )
                            .into_any_element()
                        },
                    ))
                    .child(cell(
                        ccols[2],
                        if edit_costs {
                            div()
                                .w_full()
                                .child(bare_box(
                                    s,
                                    k(if p.per_hour.is_some() && p.per_day.is_none() {
                                        "hour"
                                    } else {
                                        "day"
                                    }),
                                    &cost,
                                    "—",
                                    t,
                                ))
                                .into_any_element()
                        } else {
                            div().child(cost).into_any_element()
                        },
                    ))
                    .child(cell(
                        ccols[3],
                        if edit_costs {
                            div()
                                .w_full()
                                .child(bare_box(
                                    s,
                                    k("activities"),
                                    &usual,
                                    "Activities, by name",
                                    t,
                                ))
                                .into_any_element()
                        } else {
                            div()
                                .text_color(t.text_muted)
                                .child(usual)
                                .into_any_element()
                        },
                    ))
                    .test_support(),
            );
        }
    }
    let costs_block: AnyElement = match &costs {
        Some(_) => div()
            .flex()
            .flex_col()
            .gap(px(6.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .text_size(TEXT_SM)
                    .text_color(t.text_muted)
                    .child(div().font_weight(W_MEDIUM).text_color(t.text).child(tr("Internal and freelance costs")))
                    .child(hint("bill-costs-info", t, "Staff: salary and charges divided by the days worked; freelancers: their rate"))
                    .child(div().flex_1())
                    .child(tr("Salary and charges ÷ days worked; freelancers: their rate")),
            )
            .child(people)
            .when(edit_costs, |d| {
                d.child(
                    div().pt(px(6.)).child(
                        button("bill-add-cost", t, BtnKind::Ghost, true)
                            .child(icon("plus", 14., t.text_muted))
                            .child(tr("Person"))
                            .on_click(cx.listener(|this, _, _, cx| this.bill_add_cost(cx)))
                            .test_support(),
                    ),
                )
            })
            .into_any_element(),
        None if admin => div()
            .child(
                button("bill-add-cost", t, BtnKind::Default, true)
                    .child(icon("plus", 14., t.text_muted))
                    .child(tr("Each person's cost"))
                    .tooltip(tip(tr("Kept in the admins' space")))
                    .on_click(cx.listener(|this, _, _, cx| this.bill_add_cost(cx)))
                    .test_support(),
            )
            .into_any_element(),
        None => div()
            .id("bill-costs-hidden")
            .flex()
            .items_center()
            .gap(px(6.))
            .text_color(t.text_muted)
            .child(icon("lock", 13., t.text_muted))
            .child(tr("Each person's cost: admins only"))
            .test_support()
            .into_any_element(),
    };
    // Who sees what.
    let v = r.visibility;
    let seg_row = |key: &'static str,
                   label: &str,
                   opts: [(&'static str, bool); 3],
                   cx: &mut Context<CleisApp>| {
        let sel = opts.iter().position(|o| o.1).unwrap_or(0);
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(10.))
            .min_h(px(34.))
            .child(div().child(crate::i18n::tr_owned(label)))
            .child(
                div().flex().child(crate::ui::slide_seg(
                    &format!("bw-{key}"),
                    t,
                    sel,
                    opts.iter()
                        .enumerate()
                        .map(|(n, (l, on))| {
                            crate::ui::seg_option(
                                SharedString::from(format!("bw-{key}-{n}")),
                                t,
                                *on,
                            )
                            .px(px(8.))
                            .child(crate::i18n::tr_owned(l))
                            .when(admin, |d| {
                                d.on_click(cx.listener(move |this, _, _, cx| {
                                    this.bill_visibility(key, n, cx)
                                }))
                            })
                            .test_support()
                            .into_any_element()
                        })
                        .collect(),
                )),
            )
    };
    let who = |w: Who| [w == Who::Admins, w == Who::Some, w == Who::Everyone];
    let dc = who(v.day_costs);
    let tm = who(v.time);
    let mg = who(v.margins);
    let sees = card(t)
        .child(card_head("bw", t, "eye", "Who sees what", None))
        .child(seg_row(
            "costs",
            "Day costs",
            [("Admins", dc[0]), ("Leads too", dc[1]), ("Everyone", dc[2])],
            cx,
        ))
        .child(seg_row(
            "time",
            "Time per person",
            [
                ("Admins", tm[0]),
                ("The person too", tm[1]),
                ("Everyone", tm[2]),
            ],
            cx,
        ))
        .child(seg_row(
            "margins",
            "Project margins",
            [("Admins", mg[0]), ("Leads too", mg[1]), ("Everyone", mg[2])],
            cx,
        ))
        .child({
            let sel = usize::from(v.done_only);
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(10.))
                .min_h(px(34.))
                .child(div().child(tr("Count time from")))
                .child(
                    div().flex().child(crate::ui::slide_seg(
                        "bw-done",
                        t,
                        sel,
                        [("Planned tasks", false), ("Tasks marked done", true)]
                            .into_iter()
                            .enumerate()
                            .map(|(n, (l, done))| {
                                crate::ui::seg_option(
                                    SharedString::from(format!("bw-done-{n}")),
                                    t,
                                    v.done_only == done,
                                )
                                .px(px(8.))
                                .child(crate::i18n::tr_owned(l))
                                .when(admin, |d| {
                                    d.on_click(cx.listener(move |this, _, _, cx| {
                                        this.bill_visibility("done", n, cx)
                                    }))
                                })
                                .test_support()
                                .into_any_element()
                            })
                            .collect(),
                    )),
                )
        });
    let kept = card(t)
        .child(card_head("bk", t, "lock", "Kept in the admins' space", None))
        .child(div().text_size(TEXT_SM).text_color(t.text_muted).child(tr("Costs are encrypted in a space only admins hold; others see margins already computed, never a person's cost")));
    div()
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .child(toolbar(
            t,
            // Reelin (D-44) : les activités sont dans le catalogue ; ici, le coût des personnes.
            title(t, "Coût des personnes"),
            div(),
            cx,
        ))
        .child(crate::scroll::area(
            "bill-rates",
            &s.scrolls,
            div()
                .id("bill-rates")
                .flex_1()
                .overflow_y_scroll()
                .p(px(16.))
                .flex()
                .gap(px(16.))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(20.))
                        .when(false, |d| d.child(acts))
                        .child(costs_block),
                )
                .child(
                    div()
                        .w(px(420.))
                        .flex_none()
                        .flex()
                        .flex_col()
                        .gap(px(16.))
                        .child(sees)
                        .child(kept),
                ),
            t,
            cx,
        ))
}

impl CleisApp {
    /// Who sees what (70i): a choice made by an admin.
    pub fn bill_visibility(&mut self, key: &'static str, n: usize, cx: &mut Context<Self>) {
        self.billing_do(cx, |s| {
            if !b::is_admin(s) {
                return Ok(());
            }
            let mut r = b::rates(s);
            let w = [Who::Admins, Who::Some, Who::Everyone][n.min(2)];
            match key {
                "costs" => r.visibility.day_costs = w,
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
                    s.billing.ui.reelin_demande = Some("nouveau-dossier");
                }
                cx.notify();
            }
            "bill-new-quote" => self.bill_new_quote(None, cx),
            "bill-new-invoice-top" => {
                let mut made = None;
                self.billing_do(cx, |s| {
                    let Some(sp) = b::space(s) else { return Ok(()) };
                    let st = b::settings(s);
                    let today = super::agenda::today();
                    let inv = Invoice {
                        id: doc_id(),
                        space: sp.r(),
                        date: today,
                        due: today + i64::from(st.payment_days),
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
            _ => self.bill_new_project(window, cx),
        }
    }

    /// A new project: a row of the Library's project table, opened there to be named.
    pub fn bill_new_project(&mut self, window: &mut gpui_kit::Window, cx: &mut Context<Self>) {
        let Some(table) = self.session().and_then(|s| super::agenda::project_table(s)) else {
            self.toast(tr("Make a Project Table in the Library first"), cx);
            return;
        };
        let Some(row) = self.new_row(table, vec![], cx) else {
            return;
        };
        let name = tr("New project").to_owned();
        self.lib_change(row, |d| d.set_title(&name), cx);
        if let Some(s) = self.session() {
            s.tab = crate::app::Tab::Library;
        }
        self.open_page(row, window, cx);
    }
}

// ------------------------------------------------------------------ Settings › Billing (70h)

pub fn settings_page(s: &Session, t: &Tokens, cx: &mut Context<CleisApp>) -> Div {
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
                        .child(tr("Settings › Mailbox"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(s) = this.session() {
                                s.settings_page = super::org_contacts::ORG_CONTACTS;
                            }
                            cx.notify();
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
    let today = super::agenda::today();
    let preview = |p: &str| {
        let y = b::year_of(today);
        number(p, y, 1)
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
        ));
    let franchise = st.regime == Regime::Franchise;
    let seg = |k: &'static str, label: &str, on: bool, cx: &mut Context<CleisApp>| {
        crate::ui::seg_option(SharedString::from(format!("bset-{k}")), t, on)
            .px(px(8.))
            .child(crate::i18n::tr_owned(label))
            .on_click(cx.listener(move |this, _, _, cx| this.bill_setting(k, cx)))
            .test_support()
            .into_any_element()
    };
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
            "Payment terms",
            bx("payment_terms", &st.payment_terms, "30 days, transfer"),
        ))
        .child(row(
            "Late penalties",
            bx("penalties", &st.penalties, "3 × legal rate + €40"),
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
}

// ------------------------------------------------------------------ a contact's Billing (70g)

/// The Billing tab is offered with Billing on, or when the contact already has its details.
pub fn contact_tab_shown(s: &Session, c: &Contact) -> bool {
    c.billing.is_some() || b::space(s).is_some()
}

pub fn contact_tab(s: &Session, c: &Contact, t: &Tokens, cx: &mut Context<CleisApp>) -> Div {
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
            "Payment terms",
            "payment_terms",
            &bl.payment_terms,
            "—",
        ))
        .child(row(
            "VAT",
            "vat_rate",
            &bl.vat_rate.map(b::pct_text).unwrap_or_default(),
            "—",
        ))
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
        let invoiced: i64 = inv
            .iter()
            .filter(|i| i.counts())
            .map(|i| i.totals().excl)
            .sum();
        let today = super::agenda::today();
        let late = inv.iter().filter(|i| i.late(today).is_some()).count();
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
