//! Billing › Projects (70a) and a project's cockpit (70b): what each project earns, from its
//! quote, its purchases and the time the Calendar counts on it.

use super::billing::*;
use crate::app::{CleisApp, Session};
use crate::billing as b;
use crate::billing::{VersCleis, VersReelin};
use crate::i18n::tr;
use crate::theme::*;
use crate::ui::*;
use cleis_core::PageId;
use gpui_kit::TestSupportExt;
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, Div, SharedString, div, px};
use reelin_core::facturation::*;

/// The columns of the projects' table that can be hidden.
pub const COLUMNS: [(&str, &str); 10] = [
    ("client", "Client"),
    ("brand", "Marque"),
    ("lead", "Resp."),
    ("status", "Status"),
    ("quoted", "Devisé HT"),
    ("invoiced", "Invoiced"),
    ("purchases", "Purchases"),
    ("gross", "Gross margin"),
    ("time", "Vendu / passé"),
    ("net", "Net margin"),
];

struct Line {
    p: b::Project,
    f: Figures,
    st: ProjectStatus,
}

fn in_period(s: &Session, p: &b::Project, f: &Figures) -> bool {
    let (from, to) = s.billing.ui.period.range(super::agenda::today());
    let mut days: Vec<i64> = vec![];
    if let Some(q) = f.quote.and_then(|q| b::quote(s, q)) {
        days.push(q.date);
    }
    days.extend(
        b::invoices(s)
            .iter()
            .filter(|i| i.project == Some(p.page.r()))
            .map(|i| i.date),
    );
    days.extend(p.due);
    days.extend(b::work_of(s, p.page).iter().map(|w| w.day));
    days.is_empty() || days.iter().any(|d| *d >= from && *d <= to)
}

pub fn list(s: &Session, pick: Pick, t: &Tokens, cx: &mut Context<CleisApp>) -> Div {
    let st = b::settings(s);
    let cur = st.currency.clone();
    let mad = st.minutes_a_day();
    let q = query(s, "projects", cx);
    let ui = &s.billing.ui;
    let mut lines: Vec<Line> = b::projects(s)
        .into_iter()
        .map(|p| {
            let f = b::figures_of(s, p.page);
            let st = b::status_of(s, &p, &f);
            Line { p, f, st }
        })
        .filter(|l| match pick {
            Pick::All => in_period(s, &l.p, &l.f),
            Pick::PreSale => matches!(
                l.st,
                ProjectStatus::NoQuote | ProjectStatus::QuoteDraft | ProjectStatus::QuoteSent
            ),
            Pick::Production => l.st == ProjectStatus::InProduction,
            Pick::Done => l.st == ProjectStatus::Paid,
            Pick::ToInvoice => l.st == ProjectStatus::ToInvoice,
            Pick::Overdue => l.st == ProjectStatus::Overdue,
        })
        .filter(|l| !ui.only_over || l.f.over() > 0)
        .filter(|l| {
            q.is_empty()
                || cleis_core::text::fold(&l.p.name).contains(&q)
                || cleis_core::text::fold(&b::contact_name(s, l.p.client)).contains(&q)
                || l.p.no.contains(&q)
        })
        .collect();
    // Reelin (D-41) : puis la colonne choisie (numéro décroissant par défaut).
    let tri = ui.tri.unwrap_or(("no", true));
    let txt = |l: &Line| -> String {
        match tri.0 {
            "name" => cleis_core::text::fold(&l.p.name),
            "client" => cleis_core::text::fold(&b::contact_name(s, l.p.client)),
            "brand" => ui
                .marque_dossier
                .get(&l.p.page.to_string())
                .map(|m| cleis_core::text::fold(&m.0))
                .unwrap_or_default(),
            "lead" => b::lead_of(s, &l.p)
                .map(|m| b::member(s, m).0)
                .unwrap_or_default(),
            _ => String::new(),
        }
    };
    let n = |l: &Line| -> i64 {
        match tri.0 {
            "no" => l.p.no.trim().parse().unwrap_or(0),
            "status" => l.st as i64,
            "quoted" => l.f.quoted,
            "invoiced" => l.f.invoiced,
            "purchases" => l.f.purchases,
            "gross" => l.f.gross().unwrap_or(0),
            "time" => l.f.spent,
            "net" => l.f.net().unwrap_or(0),
            _ => 0,
        }
    };
    lines.sort_by(|a, b2| {
        let o = n(a).cmp(&n(b2)).then_with(|| txt(a).cmp(&txt(b2)));
        if tri.1 { o.reverse() } else { o }
    });
    if ui.group.is_some() {
        let g = |l: &Line| match ui.group {
            Some("client") => cleis_core::text::fold(&b::contact_name(s, l.p.client)),
            Some("status") => format!("{:02}", l.st as u8),
            _ => b::lead_of(s, &l.p)
                .map(|m| b::member(s, m).0)
                .unwrap_or_default(),
        };
        // Groupés (client, étape, responsable), le tri gardé dans chaque groupe.
        lines.sort_by_key(g);
    }
    let hidden = &ui.hidden_cols;
    let show = |k: &str| !hidden.contains(&k);
    // The strip (70a).
    let quoted: i64 = lines.iter().map(|l| l.f.quoted).sum();
    let invoiced: i64 = lines.iter().map(|l| l.f.invoiced).sum();
    let to_invoice: i64 = lines.iter().map(|l| l.f.to_invoice).sum();
    let purchases: i64 = lines.iter().map(|l| l.f.purchases).sum();
    let gross: i64 = lines.iter().filter_map(|l| l.f.gross()).sum();
    let nets: Vec<i64> = lines
        .iter()
        .filter(|l| b::sees_margin(s, l.p.page))
        .filter_map(|l| l.f.net())
        .collect();
    let net: Option<i64> = (!nets.is_empty()).then(|| nets.iter().sum());
    let over: i64 = lines.iter().map(|l| l.f.over()).sum();
    let over_n = lines.iter().filter(|l| l.f.over() > 0).count();
    let r = b::rates(s);
    let over_value: i64 = lines
        .iter()
        .flat_map(|l| l.f.lines.iter())
        .filter(|a| a.over() > 0)
        .map(|a| {
            a.activity
                .as_deref()
                .and_then(|x| r.activity(x))
                .map(|x| x.value_of_minutes(a.over(), mad))
                .unwrap_or(0)
        })
        .sum();
    let sold: i64 = lines.iter().map(|l| l.f.sold).sum();
    let spent: i64 = lines.iter().map(|l| l.f.spent).sum();
    let pct = |v: i64| {
        if quoted > 0 {
            (v * 100 + quoted / 2) / quoted
        } else {
            0
        }
    };
    let strip = stats(
        t,
        vec![
            stat(
                "pr-quoted",
                t,
                "file",
                "Quoted",
                b::whole(quoted, &cur),
                t.text,
                format!(
                    "{} · {}",
                    crate::i18n::plural(lines.len(), "{} dossier", "{} dossiers"),
                    tr("excl. VAT")
                ),
                None,
            ),
            stat(
                "pr-invoiced",
                t,
                "receipt",
                "Invoiced",
                b::whole(invoiced, &cur),
                t.text,
                crate::trf!("{} to invoice", b::whole(to_invoice, &cur)),
                None,
            ),
            stat(
                "pr-gross",
                t,
                "chart",
                "Gross margin",
                b::whole(gross, &cur),
                t.success_text,
                format!("{} · {} %", tr("Quoted minus purchases"), pct(gross)),
                Some("The quotes minus the purchases (freelancers, suppliers)"),
            ),
            stat(
                "pr-net",
                t,
                "pie",
                "Net margin",
                net.map(|n| b::whole(n, &cur)).unwrap_or_else(|| "—".into()),
                t.success_text,
                net.map(|n| format!("{} · {} %", tr("After internal time"), pct(n)))
                    .unwrap_or_else(|| tr("Admins only").to_owned()),
                Some("The gross margin minus the internal time at each person's day cost"),
            ),
            stat(
                "pr-over",
                t,
                "hourglass",
                "Overruns",
                b::days(over, mad),
                t.warning_text,
                format!(
                    "{} · {}",
                    crate::i18n::plural(over_n, "{} project", "{} projects"),
                    crate::trf!("{} at sale rates", b::whole(over_value, &cur))
                ),
                Some("Days spent beyond the days sold"),
            ),
        ],
    );
    // The table.
    // Reelin : l'ordre des colonnes, choisi en glissant leurs titres (gardé sur ce poste).
    let mut cols: Vec<(&'static str, Col, &str)> = vec![];
    for k in crate::reelin::ordre_colonnes() {
        let name = match k {
            "no" => "N°",
            "name" => "Dossier",
            k => match COLUMNS.iter().find(|(c, _)| *c == k) {
                Some((_, n)) => n,
                None => continue,
            },
        };
        if !matches!(k, "no" | "name") && !show(k) {
            continue;
        }
        let c = match k {
            "no" => col(64.),
            "name" => FILL,
            "brand" => col(120.),
            "client" => col(120.),
            "lead" => col(44.),
            "status" => col(100.),
            "quoted" => num(100.),
            "invoiced" => num(90.),
            "purchases" => num(85.),
            "gross" => num(110.),
            "time" => num(132.),
            _ => num(100.),
        };
        cols.push((k, c, name));
    }
    let cs: Vec<Col> = cols.iter().map(|c| c.1).collect();
    let names: Vec<&str> = cols.iter().map(|c| c.2).collect();
    let _ = (&cs, &names);
    let mut table = div()
        .flex()
        .flex_col()
        .child(head_row_tri(t, &cols, tri, cx));
    let mut group: Option<String> = None;
    for l in &lines {
        if let Some(g) = ui.group {
            let name = match g {
                "client" => b::contact_name(s, l.p.client),
                "status" => crate::i18n::tr_owned(l.st.label()),
                _ => b::lead_of(s, &l.p)
                    .map(|m| b::member(s, m).0)
                    .unwrap_or_default(),
            };
            if group.as_ref() != Some(&name) {
                table = table.child(
                    div()
                        .h(px(30.))
                        .px(px(10.))
                        .flex()
                        .items_center()
                        .text_size(TEXT_SM)
                        .font_weight(W_MEDIUM)
                        .text_color(t.text_muted)
                        .child(if name.is_empty() {
                            tr("None").to_owned()
                        } else {
                            name.clone()
                        }),
                );
                group = Some(name);
            }
        }
        let page = l.p.page;
        let sees = b::sees_margin(s, page);
        let mut row = row_of(format!("bill-project-{page}"), t, false).on_mouse_down(
            gpui_kit::MouseButton::Right,
            on_right(BillTarget::Project(page), cx),
        );
        for (k, c, _) in &cols {
            let el: AnyElement = match *k {
                "no" => div()
                    .font_weight(W_STRONG)
                    .child(l.p.no.clone())
                    .into_any_element(),
                "name" => div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .min_w_0()
                    .child(icon("briefcase", 14., t.text_muted))
                    .child(
                        div()
                            .font_weight(W_MEDIUM)
                            .overflow_hidden()
                            .text_ellipsis()
                            .child(l.p.name.clone()),
                    )
                    .into_any_element(),
                "client" => div()
                    .text_color(t.text_muted)
                    .overflow_hidden()
                    .text_ellipsis()
                    .child(b::contact_name(s, l.p.client))
                    .into_any_element(),
                "brand" => match ui.marque_dossier.get(&page.to_string()) {
                    Some((nom, coul)) => div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .min_w_0()
                        .child(div().flex_none().size(px(8.)).rounded_full().bg(*coul))
                        .child(
                            div()
                                .text_color(t.text_muted)
                                .overflow_hidden()
                                .text_ellipsis()
                                .child(nom.clone()),
                        )
                        .into_any_element(),
                    None => div().text_color(t.text_faint).child("—").into_any_element(),
                },
                "lead" => match b::lead_of(s, &l.p) {
                    Some(m) => avatar(t, &b::member(s, m).1, 20.).into_any_element(),
                    None => div().into_any_element(),
                },
                "status" => project_chip(t, l.st).into_any_element(),
                "quoted" => dash_or(t, l.f.quoted, &cur),
                "invoiced" => div()
                    .text_color(t.text_muted)
                    .child(b::whole(l.f.invoiced, &cur))
                    .into_any_element(),
                "purchases" => {
                    if l.f.purchases == 0 && l.f.quoted == 0 {
                        div().text_color(t.text_faint).child("—").into_any_element()
                    } else {
                        div()
                            .text_color(t.text_muted)
                            .child(b::whole(l.f.purchases, &cur))
                            .into_any_element()
                    }
                }
                "gross" => match (l.f.gross(), l.f.pct(l.f.gross().unwrap_or(0))) {
                    (Some(_), Some(p)) => div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(bar(t, p, 100, t.success_text, 60.))
                        .child(format!("{p} %"))
                        .into_any_element(),
                    _ => div().text_color(t.text_faint).child("—").into_any_element(),
                },
                "time" => div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .child(format!(
                        "{} / {}",
                        b::days_n(l.f.sold, mad),
                        b::days(l.f.spent, mad)
                    ))
                    .when(l.f.over() > 0, |d| d.child(over_chip(t, l.f.over(), mad)))
                    .into_any_element(),
                _ => match l.f.net().filter(|_| sees) {
                    Some(n) => div()
                        .flex()
                        .items_center()
                        .gap(px(4.))
                        .child(
                            div()
                                .font_weight(W_MEDIUM)
                                .text_color(if n < l.f.gross().unwrap_or(0) / 5 {
                                    t.warning_text
                                } else {
                                    t.success_text
                                })
                                .child(b::whole(n, &cur)),
                        )
                        .child(
                            div()
                                .text_color(t.text_muted)
                                .child(format!("{} %", l.f.pct(n).unwrap_or(0))),
                        )
                        .into_any_element(),
                    None => div().text_color(t.text_faint).child("—").into_any_element(),
                },
            };
            row = row.child(cell(*c, el));
        }
        table = table.child(
            row.on_click(cx.listener(move |this, _, _, cx| this.bill_go(View::Project(page), cx)))
                .test_support(),
        );
    }
    // Total.
    let mut total = div()
        .h(px(34.))
        .flex()
        .items_center()
        .border_b_1()
        .border_color(t.line)
        .font_weight(W_MEDIUM);
    for (k, c, _) in &cols {
        let el: AnyElement = match *k {
            "name" => {
                crate::i18n::plural(lines.len(), "{} dossier", "{} dossiers").into_any_element()
            }
            "quoted" => b::whole(quoted, &cur).into_any_element(),
            "invoiced" => b::whole(invoiced, &cur).into_any_element(),
            "purchases" => b::whole(purchases, &cur).into_any_element(),
            "gross" => format!("{} %", pct(gross)).into_any_element(),
            "time" => {
                format!("{} / {}", b::days_n(sold, mad), b::days(spent, mad)).into_any_element()
            }
            "net" => div()
                .text_color(t.success_text)
                .child(net.map(|n| b::whole(n, &cur)).unwrap_or_default())
                .into_any_element(),
            _ => div().into_any_element(),
        };
        total = total.child(cell(*c, el));
    }
    let body = if lines.is_empty() {
        div()
            .p(px(24.))
            .text_color(t.text_faint)
            .child(if b::projects(s).is_empty() {
                tr("The projects are the rows of a Project Table in the Library")
            } else {
                tr("No project here")
            })
            .into_any_element()
    } else {
        table
            .child(total)
            // Reelin (D-41) : créer un dossier aussi sous la liste, dans l'espace libre.
            .child(
                div()
                    .id("reelin-new-dossier-bas")
                    .mt(px(8.))
                    .h(px(32.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(6.))
                    .border_1()
                    .border_dashed()
                    .border_color(t.line_strong)
                    .rounded(RADIUS_MD)
                    .text_color(t.text_muted)
                    .hover(|d| d.bg(t.surface_hover).text_color(t.text))
                    .child(icon("plus", 14., t.text_muted))
                    .child("Créer un dossier")
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.bill_primary("reelin-new-dossier", window, cx)
                    })),
            )
            .into_any_element()
    };
    let menu_btn = |id: &'static str,
                    ico: &'static str,
                    label: String,
                    m: Menu,
                    cx: &mut Context<CleisApp>| {
        let open = s.billing.ui.menu == Some(m);
        div()
            .relative()
            .child(
                button(id, t, BtnKind::Ghost, false)
                    .when(open, |d| d.bg(t.surface_hover))
                    .child(icon(ico, 14., t.text_muted))
                    .child(label)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.bill_menu(m, cx)
                    }))
                    .test_support(),
            )
            .when(open, |d| match m {
                Menu::Pick(f) => d.child(pick_menu(s, f, t, cx)),
                _ => d.child(columns_menu(s, t, cx)),
            })
    };
    let group_label = match ui.group {
        Some("client") => tr("Client"),
        Some("status") => tr("Status"),
        Some("lead") => tr("Lead"),
        _ => tr("none"),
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
                .gap(px(4.))
                .child(super::billing::bouton_creer(
                    "reelin-new-dossier",
                    "Créer un dossier",
                    t,
                    cx,
                ))
                .child(div().w(px(4.)))
                .child(search(s, "projects", "Search projects", t, cx))
                .child(menu_btn(
                    "bill-filter",
                    "filter",
                    tr("Filter").to_owned(),
                    Menu::Pick(Field::Filter),
                    cx,
                ))
                .child(menu_btn(
                    "bill-columns",
                    "columns",
                    tr("Columns").to_owned(),
                    Menu::Columns,
                    cx,
                ))
                .child(menu_btn(
                    "bill-group",
                    "list",
                    crate::trf!("Group: {}", group_label),
                    Menu::Pick(Field::Group),
                    cx,
                )),
            period_seg(s, t, &[Period::Year, Period::Quarter, Period::Month], cx),
            cx,
        ))
        .child(crate::scroll::area(
            "bill-projects-body",
            &s.scrolls,
            div()
                .id("bill-projects-body")
                .flex_1()
                .overflow_y_scroll()
                .p(px(12.))
                .flex()
                .flex_col()
                .gap(px(12.))
                .child(strip)
                .child(body),
            t,
            cx,
        ))
}

fn dash_or(t: &Tokens, v: i64, cur: &str) -> AnyElement {
    if v == 0 {
        div().text_color(t.text_faint).child("—").into_any_element()
    } else {
        div().child(b::whole(v, cur)).into_any_element()
    }
}

fn columns_menu(s: &Session, t: &Tokens, cx: &mut Context<CleisApp>) -> AnyElement {
    let mut m = menu_box(t)
        .id("bill-columns-menu")
        .min_w(px(220.))
        .occlude();
    for (k, name) in COLUMNS {
        let on = !s.billing.ui.hidden_cols.contains(&k);
        m = m.child(
            super::ctx::toggle_item(SharedString::from(format!("bcol-{k}")), t, tr(name), on)
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    if let Some(s) = this.session() {
                        let h = &mut s.billing.ui.hidden_cols;
                        if let Some(i) = h.iter().position(|x| *x == k) {
                            h.remove(i);
                        } else {
                            h.push(k);
                        }
                    }
                    cx.notify();
                }))
                .test_support(),
        );
    }
    popup_below_left(drop_in(m.test_support()), CONTROL_MD).into_any_element()
}

// ------------------------------------------------------------------ the cockpit (70b)

pub fn cockpit(s: &Session, page: PageId, t: &Tokens, cx: &mut Context<CleisApp>) -> Div {
    let st = b::settings(s);
    let cur = st.currency.clone();
    let mad = st.minutes_a_day();
    let Some(p) = b::projects(s).into_iter().find(|p| p.page == page) else {
        return div()
            .p(px(24.))
            .text_color(t.text_faint)
            .child(tr("This project is no longer in the Library"));
    };
    let f = b::figures_of(s, page);
    let status = b::status_of(s, &p, &f);
    let sees = b::sees_margin(s, page);
    let work = b::work_of(s, page);
    let first = work.iter().map(|w| w.day).min();
    let dates = match (first, p.due) {
        (Some(a), Some(z)) => format!("{} → {}", b::short_day(a), b::short_day(z)),
        (Some(a), None) => b::short_day(a),
        (None, Some(z)) => format!("→ {}", b::short_day(z)),
        _ => String::new(),
    };
    let client = b::contact_name(s, p.client);
    let tab = s.billing.ui.proj_tab;
    let quote = f.quote.and_then(|q| b::quote(s, q));
    let new_invoice_open = s.billing.ui.menu == Some(Menu::Pick(Field::NewInvoice(page)));
    let head =
        div()
            .px(px(20.))
            .pt(px(14.))
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .text_size(TEXT_SM)
                    .text_color(t.text_muted)
                    .child(
                        div()
                            .id("bill-crumb-projects")
                            .cursor_pointer()
                            .hover(|d| d.text_color(t.text))
                            .child("Dossiers")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.bill_go(View::Projects(Pick::All), cx)
                            }))
                            .test_support(),
                    )
                    .child(icon("chevronR", 12., t.text_faint))
                    .child(client.clone()),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    // Reelin (D-41) : le numéro de dossier, la référence, en tête.
                    .when(!p.no.trim().is_empty(), |d| {
                        d.child(
                            div()
                                .id("bill-project-no")
                                .h(px(30.))
                                .px(px(10.))
                                .flex()
                                .items_center()
                                .rounded(RADIUS_MD)
                                .bg(t.surface_active)
                                .text_size(TEXT_XL)
                                .font_weight(W_STRONG)
                                .child(p.no.clone())
                                .tooltip(tip("Numéro de dossier, jamais changé")),
                        )
                    })
                    .child(
                        div()
                            .id("bill-project-title")
                            .text_size(TEXT_XL)
                            .font_weight(W_STRONG)
                            .child(p.name.clone())
                            .test_support(),
                    )
                    .child(project_chip(t, status))
                    .when(p.client.is_some(), |d| {
                        let c = p.client.unwrap();
                        d.child(
                            div()
                                .id("bill-project-client")
                                .cursor_pointer()
                                .child(chip(t, Tone::Neutral, client.clone(), false).child(icon(
                                    "building",
                                    11.,
                                    t.text_muted,
                                )))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.show_contact(c, window, cx)
                                }))
                                .test_support(),
                        )
                    })
                    .when(!dates.is_empty(), |d| {
                        d.child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(4.))
                                .text_size(TEXT_SM)
                                .text_color(t.text_muted)
                                .child(icon("calendar", 12., t.text_muted))
                                .child(dates),
                        )
                    })
                    .child(div().flex_1())
                    .child(
                        div()
                            .relative()
                            .child(
                                icon_button("bill-project-more", t, "more", false)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        cx.stop_propagation();
                                        this.bill_menu(Menu::ProjectMore(page), cx)
                                    }))
                                    .test_support(),
                            )
                            .when(s.billing.ui.menu == Some(Menu::ProjectMore(page)), |d| {
                                d.child(project_more(s, page, t, cx))
                            })
                            // « Changer de responsable… » : la liste des membres, sous le bouton
                            // (elle n'était dessinée nulle part, 14/12/2026).
                            .when(
                                s.billing.ui.menu == Some(Menu::Pick(Field::ProjectLead(page))),
                                |d| d.child(pick_menu(s, Field::ProjectLead(page), t, cx)),
                            )
                            .when(s.billing.ui.menu == Some(Menu::ProjectBrand(page)), |d| {
                                d.child(menu_marque(s, page, t, cx))
                            }),
                    ),
            )
            .child(pieces_a_creer(s, page, new_invoice_open, t, cx))
            .child(proj_tabs(tab, t, cx));
    let body: AnyElement = match tab {
        ProjTab::Overview => overview(s, &p, &f, sees, t, cx).into_any_element(),
        ProjTab::Quote => quotes_of(s, page, t, cx).into_any_element(),
        ProjTab::Time => time_of(s, &work, t, cx).into_any_element(),
        ProjTab::Orders => orders_of(s, page, t, cx).into_any_element(),
        ProjTab::Purchases => purchases_of(s, page, t, cx).into_any_element(),
        ProjTab::Invoices => invoices_of(s, page, t, cx).into_any_element(),
        ProjTab::Files => files_of(s, page, t, cx).into_any_element(),
    };
    let _ = (quote, mad, cur);
    div()
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .child(head)
        .child(crate::scroll::area(
            "bill-cockpit",
            &s.scrolls,
            div()
                .id("bill-cockpit")
                .flex_1()
                .overflow_y_scroll()
                .p(px(20.))
                .child(crate::ui::tab_in(
                    format!("bpt-{tab:?}"),
                    1.,
                    div().flex().flex_col().gap(px(16.)).child(body),
                )),
            t,
            cx,
        ))
}

/// Reelin (D-41) : créer une pièce du dossier, dans l'ordre du métier. Les actions sur le
/// dossier lui-même (responsable…) restent dans « ⋯ ».
fn pieces_a_creer(
    s: &Session,
    page: PageId,
    new_invoice_open: bool,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> Div {
    let carte = |id: &'static str, ico: &'static str, nom: &str, aide: &str, actif: bool| {
        div()
            .id(id)
            .flex_1()
            .min_w_0()
            .h(px(52.))
            .flex()
            .items_center()
            .justify_center()
            .gap(px(8.))
            .rounded(RADIUS_LG)
            .border_1()
            .border_color(t.line_strong)
            .bg(t.surface_raised)
            .text_color(if actif { t.text } else { t.text_faint })
            .font_weight(W_MEDIUM)
            .when(actif, |d| {
                d.cursor_pointer()
                    .hover(|d| d.bg(t.surface_hover).border_color(t.text_faint))
            })
            .when(!actif, |d| d.opacity(0.55))
            .child(icon("plus", 14., t.text_muted))
            .child(icon(ico, 14., t.text_muted))
            .child(nom.to_owned())
            .tooltip(tip(aide.to_owned()))
    };
    div()
        .flex()
        .gap(px(8.))
        .child(
            carte(
                "bp-new-quote",
                "file",
                "Devis",
                "Nouveau devis du dossier",
                true,
            )
            .on_click(cx.listener(move |this, _, _, cx| this.bill_new_quote(Some(page), cx)))
            .test_support(),
        )
        .child(
            carte(
                "bp-new-order",
                "send",
                "Commande",
                "À un fournisseur, un prestataire, un intermittent",
                true,
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.reelin_nouvelle_commande(page, cx, |_, _, _| {});
                if let Some(s) = this.session() {
                    s.billing.ui.proj_tab = ProjTab::Orders;
                }
                this.billing_saved(cx);
            }))
            .test_support(),
        )
        .child(
            carte(
                "bp-new-purchase",
                "cart",
                "Achat",
                "Facture d'un fournisseur",
                true,
            )
            .on_click(cx.listener(move |this, _, _, cx| this.bill_new_purchase(Some(page), cx)))
            .test_support(),
        )
        .child(carte(
            "bp-new-expense",
            "receipt",
            "Note de frais",
            "Fonction prévue : justificatif rangé dans le dossier",
            false,
        ))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .relative()
                .flex()
                .child(
                    carte(
                        "bp-new-invoice",
                        "receipt",
                        "Facture",
                        "Acompte, situation ou solde",
                        true,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.bill_menu(Menu::Pick(Field::NewInvoice(page)), cx)
                    }))
                    .test_support(),
                )
                .when(new_invoice_open, |d| {
                    d.child(pick_menu(s, Field::NewInvoice(page), t, cx))
                }),
        )
}

fn proj_tabs(tab: ProjTab, t: &Tokens, cx: &mut Context<CleisApp>) -> Div {
    let mut row = div()
        .flex()
        .items_end()
        .gap(px(18.))
        .border_b_1()
        .border_color(t.line);
    for (k, name) in [
        (ProjTab::Overview, "Overview"),
        (ProjTab::Quote, "Quote"),
        (ProjTab::Time, "Time"),
        (ProjTab::Orders, "Commandes"),
        (ProjTab::Purchases, "Purchases"),
        (ProjTab::Invoices, "Invoices"),
        (ProjTab::Files, "Files"),
    ] {
        let on = k == tab;
        row = row.child(
            div()
                .id(SharedString::from(format!("bpt-{name}")))
                .pb(px(8.))
                .cursor_pointer()
                .text_color(if on { t.text } else { t.text_muted })
                .when(on, |d| d.border_b_2().border_color(t.text))
                .hover(|d| d.text_color(t.text))
                .child(crate::i18n::tr_owned(name))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(s) = this.session() {
                        s.billing.ui.proj_tab = k;
                    }
                    cx.notify();
                }))
                .test_support(),
        );
    }
    row
}

/// Reelin (19/12/2026) : la marque d'un dossier, si l'on s'est trompé à sa création. Les pièces
/// suivent la nouvelle marque (habillage, Pilotage).
fn menu_marque(s: &Session, page: PageId, t: &Tokens, cx: &mut Context<CleisApp>) -> AnyElement {
    let actuelle = s
        .billing
        .ui
        .marque_dossier
        .get(&page.to_string())
        .map(|(n, _)| n.clone());
    let mut m = menu_box(t)
        .id("bill-brand-menu")
        .min_w(px(220.))
        .max_h(px(320.))
        .overflow_y_scroll()
        .occlude();
    let mut choix: Vec<(Option<String>, Option<gpui_kit::Hsla>)> = s
        .billing
        .ui
        .marques
        .iter()
        .map(|(n, c)| (Some(n.clone()), Some(*c)))
        .collect();
    choix.push((None, None));
    for (n, (nom, couleur)) in choix.into_iter().enumerate() {
        let on = nom == actuelle;
        let libelle = nom.clone().unwrap_or_else(|| "Sans marque".into());
        m = m.child(
            div()
                .id(SharedString::from(format!("bbm-{n}")))
                .h(px(30.))
                .px(px(10.))
                .rounded(RADIUS_SM)
                .flex()
                .items_center()
                .gap(px(8.))
                .cursor_pointer()
                .hover(|d| d.bg(t.surface_hover))
                .child(
                    div()
                        .size(px(9.))
                        .rounded_full()
                        .when_some(couleur, |d, c| d.bg(c))
                        .when(couleur.is_none(), |d| d.border_1().border_color(t.line)),
                )
                .child(div().flex_1().text_size(TEXT_SM).child(libelle))
                .when(on, |d| d.child(icon("check", 12., t.text_muted)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    if let Some(s) = this.session() {
                        s.billing.ui.menu = None;
                        s.billing.ui.reelin_marque = Some((page, nom.clone()));
                    }
                    cx.notify();
                })),
        );
    }
    popup_below(drop_in(m.test_support()), CONTROL_MD).into_any_element()
}

fn project_more(s: &Session, page: PageId, t: &Tokens, cx: &mut Context<CleisApp>) -> AnyElement {
    let avec_marques = !s.billing.ui.marques.is_empty();
    let m = menu_box(t)
        .id("bill-project-menu")
        .min_w(px(220.))
        .occlude()
        .child(
            menu_item(
                "bpm-lead",
                t,
                Some("user"),
                "Changer de responsable…",
                false,
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                if let Some(s) = this.session() {
                    s.billing.ui.menu = Some(Menu::Pick(Field::ProjectLead(page)));
                }
                cx.notify();
            }))
            .test_support(),
        )
        .when(avec_marques, |m| {
            m.child(
                menu_item("bpm-brand", t, Some("tag"), "Changer de marque…", false)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        if let Some(s) = this.session() {
                            s.billing.ui.menu = Some(Menu::ProjectBrand(page));
                        }
                        cx.notify();
                    }))
                    .test_support(),
            )
        });
    popup_below(drop_in(m.test_support()), CONTROL_MD).into_any_element()
}

fn overview(
    s: &Session,
    p: &b::Project,
    f: &Figures,
    sees: bool,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> Div {
    let st = b::settings(s);
    let cur = st.currency.clone();
    let mad = st.minutes_a_day();
    let r = b::rates(s);
    let page = p.page;
    let quote = f.quote.and_then(|q| b::quote(s, q));
    let cats: Vec<String> = {
        let mut v: Vec<String> = b::purchases(s)
            .iter()
            .filter(|x| x.project == Some(page.r()) && x.counts())
            .map(|x| crate::i18n::tr_owned(&x.category).to_lowercase())
            .filter(|x| !x.is_empty())
            .collect();
        v.sort();
        v.dedup();
        v
    };
    let strip = stats(
        t,
        vec![
            stat(
                "pj-quoted",
                t,
                "file",
                "Quoted",
                b::whole(f.quoted, &cur),
                t.text,
                quote
                    .map(|q| match q.signed {
                        Some(d) => crate::trf!("{} · signed {}", q.number, b::short_day(d)),
                        None => format!(
                            "{} · {}",
                            q.number,
                            crate::i18n::tr_owned(q.status.label()).to_lowercase()
                        ),
                    })
                    .unwrap_or_else(|| tr("No quote").to_owned()),
                None,
            ),
            stat(
                "pj-purchases",
                t,
                "cart",
                "Purchases",
                b::whole(f.purchases, &cur),
                t.text,
                {
                    let e = crate::commandes::engage(s, p.page);
                    if e > 0 {
                        format!("Engagé {} · {}", b::whole(e, &cur), cats.join(", "))
                    } else {
                        cats.join(", ")
                    }
                },
                None,
            ),
            stat(
                "pj-gross",
                t,
                "chart",
                "Gross margin",
                f.gross()
                    .map(|g| b::whole(g, &cur))
                    .unwrap_or_else(|| "—".into()),
                t.success_text,
                f.gross()
                    .and_then(|g| f.pct(g))
                    .map(|p| crate::trf!("{} % of the quote", p))
                    .unwrap_or_default(),
                Some("The quote minus the purchases"),
            ),
            stat(
                "pj-internal",
                t,
                "clock",
                "Internal time",
                b::days(f.internal, mad),
                t.text,
                match f.internal_cost.filter(|_| sees) {
                    Some(c) => {
                        crate::trf!("Sold {} · cost {}", b::days(f.sold, mad), b::whole(c, &cur))
                    }
                    None => crate::trf!("Sold {}", b::days(f.sold, mad)),
                },
                Some("The project's tasks and events in the Calendar"),
            ),
            stat(
                "pj-net",
                t,
                "pie",
                "Net margin",
                f.net()
                    .filter(|_| sees)
                    .map(|n| b::whole(n, &cur))
                    .unwrap_or_else(|| "—".into()),
                if f.net().is_some_and(|n| n < 0) {
                    t.danger_text
                } else {
                    t.warning_text
                },
                f.net()
                    .filter(|_| sees)
                    .and_then(|n| f.pct(n))
                    .map(|p| crate::trf!("{} % after internal time", p))
                    .unwrap_or_else(|| tr("Admins and the project's lead").to_owned()),
                Some("The gross margin minus the internal time at each person's day cost"),
            ),
        ],
    );
    // By activity.
    let cols = [
        FILL,
        num(60.),
        num(110.),
        col(220.),
        num(90.),
        num(90.),
        num(90.),
    ];
    let mut table = div().flex().flex_col().child(head_row(
        t,
        &cols,
        &[
            "Activity", "Sold", "Spent", "Done by", "Sale", "Cost", "Margin",
        ],
    ));
    let (mut tsold, mut tspent, mut tsale, mut tcost) = (0, 0, 0, 0);
    for (i, l) in f.lines.iter().enumerate() {
        let a = l.activity.as_deref().and_then(|x| r.activity(x));
        let name = a
            .map(|a| a.name.clone())
            .unwrap_or_else(|| tr("No activity").to_owned());
        tsold += l.sold;
        tspent += l.spent;
        tsale += l.sale;
        tcost += l.cost;
        let who: AnyElement = match (l.members.first(), l.names.first()) {
            (Some(m), _) => {
                let (n, ini) = b::member(s, m.c());
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .child(avatar(t, &ini, 18.))
                    .child(
                        div()
                            .text_color(t.text_muted)
                            .child(if l.members.len() > 1 {
                                format!("{n} +{}", l.members.len() - 1)
                            } else {
                                n
                            }),
                    )
                    .into_any_element()
            }
            (None, Some(n)) => div()
                .flex()
                .items_center()
                .gap(px(6.))
                .child(avatar(t, &crate::org::initials(n), 18.))
                .child(
                    div()
                        .text_color(t.text_muted)
                        .child(crate::trf!("{} · freelance", n)),
                )
                .into_any_element(),
            _ => div().text_color(t.text_faint).child("—").into_any_element(),
        };
        let margin = l.sale - l.cost;
        table = table.child(
            div()
                .id(SharedString::from(format!("pj-act-{i}")))
                .h(px(34.))
                .flex()
                .items_center()
                .border_b_1()
                .border_color(t.line)
                .child(cell(cols[0], div().font_weight(W_MEDIUM).child(name)))
                .child(cell(
                    cols[1],
                    if l.sold > 0 {
                        b::days(l.sold, mad)
                    } else {
                        "—".into()
                    },
                ))
                .child(cell(
                    cols[2],
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .child(if l.spent > 0 {
                            b::days(l.spent, mad)
                        } else {
                            "—".into()
                        })
                        .when(l.over() > 0, |d| d.child(over_chip(t, l.over(), mad))),
                ))
                .child(cell(cols[3], who))
                .child(cell(
                    cols[4],
                    if l.sale > 0 {
                        b::whole(l.sale, &cur)
                    } else {
                        "—".into()
                    },
                ))
                .child(cell(
                    cols[5],
                    div().text_color(t.text_muted).child(
                        if sees || l.cost > 0 && l.members.is_empty() {
                            b::whole(l.cost, &cur)
                        } else {
                            "—".into()
                        },
                    ),
                ))
                .child(cell(
                    cols[6],
                    div()
                        .text_color(if margin < 0 { t.danger_text } else { t.text })
                        .child(if sees {
                            b::whole(margin, &cur)
                        } else {
                            "—".into()
                        }),
                ))
                .test_support(),
        );
    }
    for (i, (what, who, amount)) in f.other_purchases.iter().enumerate() {
        tcost += amount;
        table = table.child(
            div()
                .id(SharedString::from(format!("pj-buy-{i}")))
                .h(px(34.))
                .flex()
                .items_center()
                .border_b_1()
                .border_color(t.line)
                .child(cell(
                    cols[0],
                    div()
                        .font_weight(W_MEDIUM)
                        .overflow_hidden()
                        .text_ellipsis()
                        .child(what.clone()),
                ))
                .child(cell(cols[1], div().text_color(t.text_faint).child("—")))
                .child(cell(cols[2], div().text_color(t.text_faint).child("—")))
                .child(cell(
                    cols[3],
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .child(icon("cart", 12., t.text_muted))
                        .child(
                            div()
                                .text_color(t.text_muted)
                                .child(crate::trf!("{} · purchase", who)),
                        ),
                ))
                .child(cell(cols[4], div().text_color(t.text_faint).child("—")))
                .child(cell(
                    cols[5],
                    div()
                        .text_color(t.text_muted)
                        .child(b::whole(*amount, &cur)),
                ))
                .child(cell(
                    cols[6],
                    div()
                        .text_color(t.danger_text)
                        .child(b::whole(-amount, &cur)),
                ))
                .test_support(),
        );
    }
    table = table.child(
        div()
            .h(px(34.))
            .flex()
            .items_center()
            .font_weight(W_MEDIUM)
            .child(cell(cols[0], tr("Total").to_owned()))
            .child(cell(cols[1], b::days(tsold, mad)))
            .child(cell(cols[2], b::days(tspent, mad)))
            .child(cell(cols[3], div()))
            .child(cell(cols[4], b::whole(tsale, &cur)))
            .child(cell(
                cols[5],
                if sees {
                    b::whole(tcost, &cur)
                } else {
                    "—".into()
                },
            ))
            .child(cell(
                cols[6],
                div().text_color(t.warning_text).child(
                    f.net()
                        .filter(|_| sees)
                        .map(|n| b::whole(n, &cur))
                        .unwrap_or_default(),
                ),
            )),
    );
    let by_activity = card(t)
        .flex_1()
        .min_w_0()
        .child(
            div()
                .flex()
                .child(card_head("pj-acts", t, "list", "By activity", Some("Sold: the quote's lines; spent: the Calendar's tasks and events of this project")))
                .child(div().flex_1())
                .child(div().text_size(TEXT_SM).text_color(t.text_muted).child(tr("Spent: the Calendar tasks of this project"))),
        )
        .child(table);
    // Overrun.
    let over = f.over();
    let over_lines: Vec<&ActivityLine> = f.lines.iter().filter(|l| l.over() > 0).collect();
    let value_of = |l: &ActivityLine| {
        l.activity
            .as_deref()
            .and_then(|a| r.activity(a))
            .map(|a| a.value_of_minutes(l.over(), mad))
            .unwrap_or(0)
    };
    let over_value: i64 = over_lines.iter().map(|l| value_of(l)).sum();
    let carried = b::project_bill(s, page)
        .map(|x| x.carried)
        .unwrap_or_default();
    let mut over_card = card(t)
        .child(card_head(
            "pj-over",
            t,
            "hourglass",
            "Overrun",
            Some("Days spent beyond the days sold, valued at the sale rate"),
        ))
        .child(
            div()
                .flex()
                .items_baseline()
                .gap(px(6.))
                .child(
                    div()
                        .id("pj-over-days")
                        .text_size(px(20.))
                        .font_weight(W_STRONG)
                        .text_color(if over > 0 {
                            t.warning_text
                        } else {
                            t.text_muted
                        })
                        .child(b::days(over, mad))
                        .test_support(),
                )
                .child(
                    div()
                        .text_size(TEXT_SM)
                        .text_color(t.text_muted)
                        .child(crate::trf!(
                            "· {} at the sale rate",
                            b::whole(over_value, &cur)
                        )),
                ),
        );
    for l in &over_lines {
        let name = l
            .activity
            .as_deref()
            .and_then(|a| r.activity(a))
            .map(|a| a.name.clone())
            .unwrap_or_default();
        let who = l
            .members
            .first()
            .map(|m| b::member(s, m.c()).1)
            .or(l.names.first().map(|n| crate::org::initials(n)))
            .unwrap_or_default();
        over_card = over_card.child(
            div()
                .mt(px(8.))
                .flex()
                .items_center()
                .gap(px(8.))
                .text_size(TEXT_SM)
                .child(avatar(t, &who, 18.))
                .child(
                    div()
                        .flex_1()
                        .text_color(t.text_muted)
                        .child(format!("{name} +{}", b::days(l.over(), mad))),
                )
                .child(
                    div()
                        .text_color(t.text_muted)
                        .child(b::whole(value_of(l), &cur)),
                ),
        );
    }
    let seg = |k: Carried, label: &str, cx: &mut Context<CleisApp>| {
        crate::ui::seg_option(
            SharedString::from(format!("pj-carried-{label}")),
            t,
            carried == k,
        )
        .px(px(10.))
        .child(crate::i18n::tr_owned(label))
        .on_click(cx.listener(move |this, _, _, cx| this.bill_carried(page, k, cx)))
        .test_support()
        .into_any_element()
    };
    over_card = over_card
        .child(
            div()
                .mt(px(12.))
                .mb(px(6.))
                .text_size(TEXT_SM)
                .text_color(t.text_muted)
                .child(tr("Carried by")),
        )
        .child(div().flex().child(crate::ui::slide_seg(
            "pj-carried",
            t,
            carried as usize,
            vec![
                seg(Carried::Agency, "Agency", cx),
                seg(Carried::Project, "Project", cx),
                seg(Carried::Client, "Client", cx),
            ],
        )))
        .when(over > 0, |d| {
            d.child(
                div().mt(px(10.)).child(
                    button("pj-quote-over", t, BtnKind::Default, true)
                        .child(icon("file", 14., t.text_muted))
                        .child(tr("Quote the overrun"))
                        .tooltip(tip(tr("A new quote with the days beyond those sold")))
                        .on_click(
                            cx.listener(move |this, _, _, cx| this.bill_quote_overrun(page, cx)),
                        )
                        .test_support(),
                ),
            )
        });
    // Invoicing.
    let mut inv_card = card(t).child(card_head("pj-inv", t, "receipt", "Invoicing", None));
    let invs: Vec<&Invoice> = b::invoices(s)
        .into_iter()
        .filter(|i| i.project == Some(page.r()))
        .collect();
    let today = super::agenda::today();
    for i in &invs {
        let id = i.id;
        inv_card = inv_card.child(
            div()
                .id(SharedString::from(format!("pj-inv-{id}")))
                .mt(px(6.))
                .flex()
                .items_center()
                .gap(px(8.))
                .cursor_pointer()
                .child(state_chip(t, i, today))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .text_ellipsis()
                        .whitespace_nowrap()
                        .child(invoice_label(i)),
                )
                .child(
                    div()
                        .text_color(t.text_muted)
                        .child(crate::trf!("{} incl. VAT", b::whole(i.totals().incl, &cur))),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(s) = this.session() {
                        s.billing.ui.invoice = Some(id);
                    }
                    this.bill_go(View::Invoices, cx)
                }))
                .test_support(),
        );
    }
    // The balance still to invoice, planned.
    if let Some(q) = quote.filter(|q| q.status == QuoteStatus::Signed) {
        let left = q.totals().incl
            - invs
                .iter()
                .filter(|i| i.counts() && !i.is_credit())
                .map(|i| i.totals().incl)
                .sum::<i64>();
        if left > 0 && !invs.iter().any(|i| matches!(i.kind, InvoiceKind::Balance)) {
            inv_card = inv_card.child(
                div()
                    .mt(px(6.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(chip(t, Tone::Neutral, tr("Planned").to_owned(), false))
                    .child(div().flex_1().child(tr("Balance on delivery")))
                    .child(
                        div()
                            .text_color(t.text_muted)
                            .child(crate::trf!("{} incl. VAT", b::whole(left, &cur))),
                    ),
            );
        }
    }
    let quoted_incl = quote.map(|q| q.totals().incl).unwrap_or(0);
    let invoiced_incl: i64 = invs
        .iter()
        .filter(|i| i.counts())
        .map(|i| i.totals().incl)
        .sum();
    let paid: i64 = invs.iter().map(|i| i.paid()).sum();
    let pc = |v: i64| {
        if quoted_incl > 0 {
            v * 100 / quoted_incl
        } else {
            0
        }
    };
    inv_card = inv_card
        .child(div().mt(px(12.)).child(bar(
            t,
            invoiced_incl.min(quoted_incl.max(1)),
            quoted_incl.max(1),
            t.success_text,
            290.,
        )))
        .child(
            div()
                .mt(px(6.))
                .text_size(TEXT_SM)
                .text_color(t.text_muted)
                .child(crate::trf!(
                    "{} % invoiced · {} % paid",
                    pc(invoiced_incl),
                    pc(paid)
                )),
        );
    if invs.is_empty() && quote.is_none() {
        inv_card = inv_card.child(
            div()
                .text_size(TEXT_SM)
                .text_color(t.text_faint)
                .child(tr("No quote yet")),
        );
    }
    div().flex().flex_col().gap(px(16.)).child(strip).child(
        div().flex().gap(px(16.)).child(by_activity).child(
            div()
                .w(px(320.))
                .flex_none()
                .flex()
                .flex_col()
                .gap(px(16.))
                .child(over_card)
                .child(inv_card),
        ),
    )
}

pub fn invoice_label(i: &Invoice) -> String {
    match &i.kind {
        InvoiceKind::Deposit(p) => crate::trf!("Deposit {} %", p),
        InvoiceKind::Step(p) => crate::trf!("Step {} %", p),
        InvoiceKind::Balance => tr("Balance").to_owned(),
        InvoiceKind::Credit(_) => crate::trf!("Credit note {}", i.number),
        InvoiceKind::Full => {
            if i.title.is_empty() {
                i.number.clone()
            } else {
                i.title.clone()
            }
        }
    }
}

fn quotes_of(s: &Session, page: PageId, t: &Tokens, cx: &mut Context<CleisApp>) -> Div {
    let cur = b::settings(s).currency;
    let cols = [col(140.), FILL, col(110.), col(110.), num(120.)];
    let mut list = div().flex().flex_col().child(head_row(
        t,
        &cols,
        &["Number", "Title", "Date", "Status", "Total excl. VAT"],
    ));
    let mut qs: Vec<&Quote> = b::quotes(s)
        .into_iter()
        .filter(|q| q.project == Some(page.r()))
        .collect();
    qs.sort_by_key(|q| std::cmp::Reverse(q.created));
    for q in qs {
        let id = q.id;
        list = list.child(
            row_of(format!("pj-quote-{id}"), t, false)
                .on_mouse_down(
                    gpui_kit::MouseButton::Right,
                    on_right(BillTarget::Quote(id), cx),
                )
                .child(cell(cols[0], q.number.clone()))
                .child(cell(cols[1], q.title.clone()))
                .child(cell(
                    cols[2],
                    div().text_color(t.text_muted).child(b::short_day(q.date)),
                ))
                .child(cell(cols[3], quote_chip(t, q.status)))
                .child(cell(cols[4], b::whole(q.totals().excl, &cur)))
                .on_click(cx.listener(move |this, _, _, cx| this.bill_go(View::Quote(id), cx)))
                .test_support(),
        );
    }
    div().flex().flex_col().gap(px(12.)).child(list).child(
        div().child(
            button("pj-new-quote", t, BtnKind::Default, true)
                .child(icon("plus", 14., t.text_muted))
                .child(tr("New quote"))
                .on_click(cx.listener(move |this, _, _, cx| this.bill_new_quote(Some(page), cx)))
                .test_support(),
        ),
    )
}

pub fn quote_chip(t: &Tokens, st: QuoteStatus) -> Div {
    let tone = match st {
        QuoteStatus::Draft => Tone::Neutral,
        QuoteStatus::Sent => Tone::Set,
        QuoteStatus::Signed => Tone::Ok,
        QuoteStatus::Refused => Tone::Danger,
    };
    chip(t, tone, crate::i18n::tr_owned(st.label()), false)
}

fn time_of(s: &Session, work: &[Work], t: &Tokens, cx: &mut Context<CleisApp>) -> Div {
    let mad = b::settings(s).minutes_a_day();
    let r = b::rates(s);
    let cols = [col(110.), col(200.), col(180.), FILL, num(80.)];
    let mut list = div().flex().flex_col().child(head_row(
        t,
        &cols,
        &["Day", "Person", "Activity", "Task", "Time"],
    ));
    let mut v: Vec<&Work> = work.iter().collect();
    v.sort_by_key(|w| std::cmp::Reverse(w.day));
    for (i, w) in v.iter().enumerate() {
        if let Some(m) = w.member
            && !b::sees_time_of(s, m.c())
            && b::me(s) != Some(m.c())
        {
            continue;
        }
        let who = w
            .member
            .map(|m| b::member(s, m.c()).0)
            .unwrap_or_else(|| w.name.clone());
        let what = w
            .task
            .and_then(|id| s.agenda.tasks.iter().find(|x| x.id == id.c()))
            .map(|x| x.title.clone())
            .or_else(|| {
                w.event
                    .and_then(|id| s.agenda.events.iter().find(|x| x.id == id.c()))
                    .map(|x| x.title.clone())
            })
            .unwrap_or_default();
        let task = w.task.map(VersCleis::c);
        let event = w.event.map(VersCleis::c);
        list = list.child(
            row_of(format!("pj-time-{i}"), t, false)
                .child(cell(
                    cols[0],
                    div().text_color(t.text_muted).child(b::short_day(w.day)),
                ))
                .child(cell(cols[1], who))
                .child(cell(
                    cols[2],
                    w.activity
                        .as_deref()
                        .and_then(|a| r.activity(a))
                        .map(|a| a.name.clone())
                        .unwrap_or_else(|| "—".into()),
                ))
                .child(cell(
                    cols[3],
                    div()
                        .text_color(t.text_muted)
                        .overflow_hidden()
                        .text_ellipsis()
                        .child(what),
                ))
                .child(cell(cols[4], b::days(w.minutes, mad)))
                .tooltip(tip(tr("Open in the Calendar")))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.bill_open_work(task, event, window, cx)
                }))
                .test_support(),
        );
    }
    if work.is_empty() {
        list = list.child(
            div()
                .p(px(16.))
                .text_color(t.text_faint)
                .child(tr("No task or event of this project in the Calendar")),
        );
    }
    div().child(list)
}

fn purchases_of(s: &Session, page: PageId, t: &Tokens, cx: &mut Context<CleisApp>) -> Div {
    let cur = b::settings(s).currency;
    let r = b::rates(s);
    let cols = [FILL, col(130.), col(90.), num(100.), col(160.), col(110.)];
    let mut list = div().flex().flex_col().child(head_row(
        t,
        &cols,
        &[
            "Supplier",
            "Number",
            "Date",
            "Excl. VAT",
            "Activity",
            "Status",
        ],
    ));
    for p in b::purchases(s)
        .into_iter()
        .filter(|p| p.project == Some(page.r()))
    {
        let id = p.id;
        list = list.child(
            row_of(format!("pj-buy-row-{id}"), t, false)
                .on_mouse_down(
                    gpui_kit::MouseButton::Right,
                    on_right(BillTarget::Purchase(id), cx),
                )
                .child(cell(
                    cols[0],
                    div().font_weight(W_MEDIUM).child(p.supplier_name.clone()),
                ))
                .child(cell(
                    cols[1],
                    div().text_color(t.text_muted).child(p.number.clone()),
                ))
                .child(cell(
                    cols[2],
                    div().text_color(t.text_muted).child(b::short_day(p.date)),
                ))
                .child(cell(cols[3], b::whole(p.excl, &cur)))
                .child(cell(
                    cols[4],
                    p.activity
                        .as_deref()
                        .and_then(|a| r.activity(a))
                        .map(|a| a.name.clone())
                        .unwrap_or_else(|| "—".into()),
                ))
                .child(cell(cols[5], super::bill_docs::purchase_chip(t, p.status)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(s) = this.session() {
                        s.billing.ui.purchase = Some(id);
                        s.billing.ui.bought = Bought::All;
                    }
                    this.bill_go(View::Purchases, cx)
                }))
                .test_support(),
        );
    }
    div().flex().flex_col().gap(px(12.)).child(list).child(
        div().child(
            button("pj-new-purchase", t, BtnKind::Default, true)
                .child(icon("plus", 14., t.text_muted))
                .child(tr("New purchase"))
                .on_click(cx.listener(move |this, _, _, cx| this.bill_new_purchase(Some(page), cx)))
                .test_support(),
        ),
    )
}

/// Reelin (D-41) : les commandes passées et pas encore facturées, tous dossiers confondus.
pub fn commandes_en_cours(s: &Session, t: &Tokens, cx: &mut Context<CleisApp>) -> Div {
    let cur = b::settings(s).currency;
    let cols = [col(120.), col(240.), col(200.), FILL, num(110.), col(110.)];
    let mut list = div().flex().flex_col().child(head_row(
        t,
        &cols,
        &["Numéro", "Dossier", "Fournisseur", "Objet", "HT", "Statut"],
    ));
    let mut v: Vec<&crate::commandes::Commande> = s
        .billing
        .orders
        .iter()
        .filter(|c| c.statut.engagee())
        .collect();
    v.sort_by(|a, b| b.numero.cmp(&a.numero));
    let vide = v.is_empty();
    let total: i64 = v.iter().map(|c| c.ht).sum();
    for c in v {
        let page = c.projet;
        let dossier = match page {
            Some(p) => format!(
                "{} · {}",
                b::project_no(s, p.c())
                    .map(|n| n.to_string())
                    .unwrap_or_default(),
                b::project_name(s, Some(p.c()))
            ),
            None => "—".into(),
        };
        list = list.child(
            row_of(format!("bc-all-{}", c.id), t, false)
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(p) = page {
                        if let Some(s) = this.session() {
                            s.billing.ui.proj_tab = ProjTab::Orders;
                        }
                        this.bill_go(View::Project(p.c()), cx);
                    }
                }))
                .child(cell(
                    cols[0],
                    div().font_weight(W_MEDIUM).child(c.numero.clone()),
                ))
                .child(cell(cols[1], div().truncate().child(dossier)))
                .child(cell(
                    cols[2],
                    div()
                        .text_color(t.text_muted)
                        .child(c.fournisseur_nom.clone()),
                ))
                .child(cell(
                    cols[3],
                    div()
                        .truncate()
                        .text_color(t.text_muted)
                        .child(c.objet.clone()),
                ))
                .child(cell(
                    cols[4],
                    div().child(crate::format::money_cents(c.ht, &cur)),
                ))
                .child(cell(cols[5], chip(t, Tone::Set, c.statut.libelle(), false))),
        );
    }
    if vide {
        list = list.child(
            div()
                .px(px(8.))
                .py(px(12.))
                .text_color(t.text_faint)
                .child("Aucune commande en cours"),
        );
    }
    div()
        .flex()
        .flex_col()
        .gap(px(12.))
        .p(px(20.))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(12.))
                .child(crate::ui::page_heading("Commandes en cours"))
                .child(div().flex_1())
                .child(
                    div()
                        .text_color(t.text_muted)
                        .child(format!("Engagé : {}", b::whole(total, &cur))),
                ),
        )
        .child(list)
}

/// Reelin (D-38) : les commandes fournisseurs du dossier, puis leur rapprochement avec la
/// facture d'achat.
fn orders_of(s: &Session, page: PageId, t: &Tokens, cx: &mut Context<CleisApp>) -> Div {
    use crate::commandes::Statut;
    let cur = b::settings(s).currency;
    let cols = [col(120.), col(200.), FILL, num(110.), col(110.), col(150.)];
    let mut list = div().flex().flex_col().child(head_row(
        t,
        &cols,
        &[
            "Numéro",
            "Fournisseur",
            "Objet",
            "HT",
            "Statut",
            "Facture d'achat",
        ],
    ));
    let commandes = crate::commandes::du_dossier(s, page);
    let vide = commandes.is_empty();
    for c in commandes {
        let id = c.id.clone();
        let (id2, id3) = (id.clone(), id.clone());
        let figee = matches!(c.statut, Statut::Facturee | Statut::Annulee);
        let achat = c.achat.and_then(|a| {
            b::purchases(s)
                .into_iter()
                .find(|p| p.id == a)
                .map(|p| p.number.clone())
        });
        list = list.child(
            row_of(format!("pj-bc-row-{id}"), t, false)
                .child(cell(
                    cols[0],
                    div().font_weight(W_MEDIUM).child(c.numero.clone()),
                ))
                .child(cell(
                    cols[1],
                    if figee {
                        div().child(c.fournisseur_nom.clone()).into_any_element()
                    } else {
                        bare_box(
                            s,
                            format!("bc.{id}.fournisseur"),
                            &c.fournisseur_nom,
                            "Fournisseur",
                            t,
                        )
                    },
                ))
                .child(cell(
                    cols[2],
                    if figee {
                        div().child(c.objet.clone()).into_any_element()
                    } else {
                        bare_box(
                            s,
                            format!("bc.{id}.objet"),
                            &c.objet,
                            "Objet de la commande",
                            t,
                        )
                    },
                ))
                .child(cell(
                    cols[3],
                    if figee {
                        div()
                            .child(crate::format::money_cents(c.ht, &cur))
                            .into_any_element()
                    } else {
                        bare_box(
                            s,
                            format!("bc.{id}.ht"),
                            &crate::format::money_cents(c.ht, &cur),
                            "0",
                            t,
                        )
                    },
                ))
                .child(cell(
                    cols[4],
                    div()
                        .id(SharedString::from(format!("pj-bc-st-{id}")))
                        .when(!figee && c.statut != Statut::Recue, |d| {
                            d.cursor_pointer()
                                .tooltip(crate::ui::tip("Étape suivante"))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if let Err(e) = this.reelin_commande_suivante(&id2) {
                                        this.toast(e, cx);
                                    }
                                    this.billing_saved(cx);
                                }))
                        })
                        .child(chip(
                            t,
                            match c.statut {
                                Statut::Facturee => Tone::Ok,
                                Statut::Brouillon | Statut::Annulee => Tone::Neutral,
                                _ => Tone::Set,
                            },
                            c.statut.libelle(),
                            false,
                        )),
                ))
                .child(cell(
                    cols[5],
                    match achat {
                        Some(n) => div().text_color(t.text_muted).child(n).into_any_element(),
                        None if c.statut != Statut::Brouillon && !figee => {
                            button(format!("pj-bc-rap-{id3}"), t, BtnKind::Ghost, true)
                                .child("Rapprocher")
                                .tooltip(crate::ui::tip(
                                    "La facture d'achat de ce fournisseur, dans ce dossier",
                                ))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    match this.reelin_rapprocher(&id3) {
                                        Ok(n) => this.toast(format!("Rapprochée de {n}"), cx),
                                        Err(e) => this.toast(e, cx),
                                    }
                                    this.billing_saved(cx);
                                }))
                                .into_any_element()
                        }
                        None => div().text_color(t.text_faint).child("—").into_any_element(),
                    },
                ))
                .test_support(),
        );
    }
    if vide {
        list = list.child(
            div()
                .px(px(8.))
                .py(px(12.))
                .text_color(t.text_faint)
                .child("Aucune commande"),
        );
    }
    let engage = crate::commandes::engage(s, page);
    div().flex().flex_col().gap(px(12.)).child(list).child(
        div()
            .flex()
            .items_center()
            .gap(px(12.))
            .child(
                button("pj-new-order", t, BtnKind::Default, true)
                    .child(icon("plus", 14., t.text_muted))
                    .child("Nouvelle commande")
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.reelin_nouvelle_commande(page, cx, |_, _, _| {});
                        this.billing_saved(cx);
                    }))
                    .test_support(),
            )
            .child(div().flex_1())
            .when(engage > 0, |d| {
                d.child(
                    div()
                        .id("pj-bc-engage")
                        .text_color(t.text_muted)
                        .tooltip(crate::ui::tip("Commandes passées, pas encore facturées"))
                        .child(format!("Engagé : {}", b::whole(engage, &cur))),
                )
            }),
    )
}

fn invoices_of(s: &Session, page: PageId, t: &Tokens, cx: &mut Context<CleisApp>) -> Div {
    let cur = b::settings(s).currency;
    let today = super::agenda::today();
    let cols = [col(140.), FILL, col(100.), num(120.), col(140.)];
    let mut list = div().flex().flex_col().child(head_row(
        t,
        &cols,
        &["Number", "What", "Date", "Incl. VAT", "Status"],
    ));
    for i in b::invoices(s)
        .into_iter()
        .filter(|i| i.project == Some(page.r()))
    {
        let id = i.id;
        list = list.child(
            row_of(format!("pj-inv-row-{id}"), t, false)
                .on_mouse_down(
                    gpui_kit::MouseButton::Right,
                    on_right(BillTarget::Invoice(id), cx),
                )
                .child(cell(
                    cols[0],
                    if i.number.is_empty() {
                        tr("Draft").to_owned()
                    } else {
                        i.number.clone()
                    },
                ))
                .child(cell(cols[1], invoice_label(i)))
                .child(cell(
                    cols[2],
                    div().text_color(t.text_muted).child(b::short_day(i.date)),
                ))
                .child(cell(cols[3], b::whole(i.totals().incl, &cur)))
                .child(cell(cols[4], state_chip(t, i, today)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(s) = this.session() {
                        s.billing.ui.invoice = Some(id);
                    }
                    this.bill_go(View::Invoices, cx)
                }))
                .test_support(),
        );
    }
    let open = s.billing.ui.menu == Some(Menu::Pick(Field::NewInvoice(page)));
    div().flex().flex_col().gap(px(12.)).child(list).child(
        div()
            .relative()
            .child(
                button("pj-new-invoice", t, BtnKind::Default, true)
                    .child(icon("plus", 14., t.text_muted))
                    .child(tr("New invoice"))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.bill_menu(Menu::Pick(Field::NewInvoice(page)), cx)
                    }))
                    .test_support(),
            )
            .when(open, |d| {
                d.child(pick_menu(s, Field::NewInvoice(page), t, cx))
            }),
    )
}

/// The project's documents: its quotes' and invoices' PDFs, its purchases' files.
fn files_of(s: &Session, page: PageId, t: &Tokens, cx: &mut Context<CleisApp>) -> Div {
    let mut list = div().flex().flex_col();
    let mut n = 0;
    for q in b::quotes(s)
        .into_iter()
        .filter(|q| q.project == Some(page.r()))
    {
        let id = q.id;
        n += 1;
        list = list.child(
            row_of(format!("pj-file-q-{id}"), t, false)
                .gap(px(8.))
                .px(px(10.))
                .child(icon("file", 14., t.text_muted))
                .child(div().flex_1().child(format!("{}.pdf", q.number)))
                .child(div().text_color(t.text_muted).child(tr("Quote")))
                .on_click(cx.listener(move |this, _, _, cx| this.bill_pdf(id, cx)))
                .test_support(),
        );
    }
    for i in b::invoices(s)
        .into_iter()
        .filter(|i| i.project == Some(page.r()) && i.issued())
    {
        let id = i.id;
        n += 1;
        list = list.child(
            row_of(format!("pj-file-i-{id}"), t, false)
                .gap(px(8.))
                .px(px(10.))
                .child(icon("receipt", 14., t.text_muted))
                .child(div().flex_1().child(format!("{}.pdf", i.number)))
                .child(div().text_color(t.text_muted).child(tr("Factur-X")))
                .on_click(cx.listener(move |this, _, _, cx| this.bill_pdf(id, cx)))
                .test_support(),
        );
    }
    for p in b::purchases(s)
        .into_iter()
        .filter(|p| p.project == Some(page.r()))
    {
        if let Some((_, name)) = &p.file {
            let id = p.id;
            n += 1;
            list = list.child(
                row_of(format!("pj-file-p-{id}"), t, false)
                    .gap(px(8.))
                    .px(px(10.))
                    .child(icon("cart", 14., t.text_muted))
                    .child(div().flex_1().child(name.clone()))
                    .child(
                        div()
                            .text_color(t.text_muted)
                            .child(p.supplier_name.clone()),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| this.bill_purchase_file(id, cx)))
                    .test_support(),
            );
        }
    }
    if n == 0 {
        list = list.child(
            div()
                .p(px(16.))
                .text_color(t.text_faint)
                .child(tr("No document yet")),
        );
    }
    div().child(list)
}

impl CleisApp {
    pub fn bill_carried(&mut self, page: PageId, k: Carried, cx: &mut Context<Self>) {
        self.billing_do(cx, |s| {
            let sp = b::space(s).unwrap_or_default();
            let mut pb = b::project_bill(s, page).cloned().unwrap_or(ProjectBill {
                page: page.r(),
                space: sp.r(),
                ..Default::default()
            });
            pb.carried = k;
            b::save(s, pb, &b::project_name(s, Some(page)))
        });
    }

    /// A new quote of the days beyond those sold, at the sale rate (70b).
    pub fn bill_quote_overrun(&mut self, page: PageId, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let f = b::figures_of(s, page);
        let r = b::rates(s);
        let st = b::settings(s);
        let mad = st.minutes_a_day();
        let lines: Vec<reelin_core::facturation::Line> = f
            .lines
            .iter()
            .filter(|l| l.over() > 0)
            .filter_map(|l| {
                let a = r.activity(l.activity.as_deref()?)?;
                let (unit, qty, price) = match (a.day, a.hour) {
                    (Some(d), _) => (Unit::Day, l.over() * 1000 / mad, d),
                    (None, Some(h)) => (Unit::Hour, l.over() * 1000 / 60, h),
                    _ => return None,
                };
                Some(reelin_core::facturation::Line {
                    id: uid(),
                    kind: LineKind::Activity(a.id.clone()),
                    description: crate::trf!("{} (overrun)", a.name),
                    unit,
                    qty,
                    price,
                    discount: 0,
                    vat: st.charged_rate(),
                    ..Default::default()
                })
            })
            .collect();
        self.bill_new_quote_with(Some(page), lines, cx, move |app, id, cx| {
            app.bill_carried(page, Carried::Client, cx);
            app.bill_go(View::Quote(id), cx);
        });
    }

    /// Opens the task or event of a project's time in the Calendar.
    pub fn bill_open_work(
        &mut self,
        task: Option<cleis_core::TaskId>,
        event: Option<cleis_core::EventId>,
        window: &mut gpui_kit::Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(s) = self.session() {
            s.tab = crate::app::Tab::Calendar;
        }
        let day = self.session().and_then(|s| {
            task.and_then(|t| {
                s.agenda
                    .tasks
                    .iter()
                    .find(|x| x.id == t)
                    .and_then(|x| x.day)
            })
            .or_else(|| {
                event.and_then(|e| s.agenda.events.iter().find(|x| x.id == e).map(|x| x.day))
            })
        });
        if let Some(s) = self.session() {
            s.agenda.detail = task
                .map(super::agenda::Detail::Task)
                .or(event.map(super::agenda::Detail::Event));
            if let Some(d) = day {
                s.agenda.day = d;
            }
        }
        let _ = window;
        cx.notify();
    }
}

// ------------------------------------------------------------------ the Calendar (70f)

/// What a task or an event of a project counts, in its detail (Billing's members): its
/// activity, the activity's sold and spent days on the project, whether it counts, the project
/// in Billing. The activity's tags are not drawn on the cards (user's request, 10/12/2026).
#[allow(clippy::too_many_arguments)]
pub fn work_rows(
    s: &Session,
    page: Option<PageId>,
    activity: Option<&str>,
    uncounted: bool,
    task: Option<cleis_core::TaskId>,
    event: Option<cleis_core::EventId>,
    minutes: i64,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> Option<Div> {
    let page = page?;
    b::space(s)?;
    let st = b::settings(s);
    let mad = st.minutes_a_day();
    let r = b::rates(s);
    let act = activity.and_then(|a| r.activity(a));
    let open = s.billing.ui.menu == Some(Menu::Pick(Field::Filter)) && false;
    let _ = open;
    let picking =
        s.agenda.detail.is_some() && s.billing.ui.menu == Some(Menu::More(work_key(task, event)));
    let label = act
        .map(|a| a.name.clone())
        .unwrap_or_else(|| tr("None").to_owned());
    let mut menu = menu_box(t)
        .id("work-activity-menu")
        .min_w(px(220.))
        .max_h(px(320.))
        .overflow_y_scroll()
        .occlude();
    for (i, a) in std::iter::once(None)
        .chain(r.activities.iter().map(Some))
        .enumerate()
    {
        let id = a.map(|a| a.id.clone());
        let on = id.as_deref() == activity;
        menu = menu.child(
            menu_item(
                SharedString::from(format!("work-act-{i}")),
                t,
                a.map(|a| act_icon(Some(a))),
                a.map(|a| a.name.clone())
                    .unwrap_or_else(|| tr("None").to_owned()),
                false,
            )
            .child(div().flex_1())
            .when(on, |d| d.child(icon("check", 14., t.accent_text)))
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                let id = id.clone();
                if let Some(s) = this.session() {
                    s.billing.ui.menu = None;
                }
                this.bill_work_set(task, event, move |a, _| *a = id, cx)
            }))
            .test_support(),
        );
    }
    let activity_row = super::agenda::prop_row(
        t,
        tr("Activity"),
        div()
            .relative()
            .child(
                div()
                    .id("work-activity")
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .cursor_pointer()
                    .hover(|d| d.text_color(t.accent_text))
                    .child(label)
                    .child(icon("chevron", 11., t.text_muted))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.bill_menu(Menu::More(work_key(task, event)), cx)
                    }))
                    .test_support(),
            )
            .when(picking, |d| {
                d.child(popup_below_left(drop_in(menu.test_support()), px(20.)))
            }),
    );
    let d = div()
        .flex()
        .flex_col()
        .child(activity_row)
        .child(super::agenda::prop_row(
            t,
            tr("Time"),
            crate::trf!("{} this one", b::days(minutes, mad)),
        ));
    let mut more = div().px(px(14.)).pt(px(8.)).flex().flex_col().gap(px(10.));
    // Sold against spent for this activity on the project (the graph: Billing's members).
    let f = b::figures_of(s, page);
    if let Some(l) = f
        .lines
        .iter()
        .find(|l| l.activity.as_deref() == activity && activity.is_some())
    {
        let whole = l.sold.max(l.spent).max(1);
        let sold_w = l.sold.min(l.spent) as f32 / whole as f32;
        let over_w = (l.spent - l.sold).max(0) as f32 / whole as f32;
        let name = act.map(|a| a.name.clone()).unwrap_or_default();
        more = more.child(
            card(t)
                .p(px(12.))
                .gap(px(8.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .font_weight(W_MEDIUM)
                        .child(icon("hourglass", 13., t.text_muted))
                        .child(crate::trf!("{} on this project", name)),
                )
                .child(
                    div()
                        .id("work-sold-bar")
                        .w_full()
                        .h(px(6.))
                        .rounded_full()
                        .bg(t.surface_active)
                        .flex()
                        .child(
                            div()
                                .w(gpui_kit::relative(sold_w))
                                .h_full()
                                .rounded_l_full()
                                .bg(series_colour(2)),
                        )
                        .child(
                            div()
                                .w(gpui_kit::relative(over_w))
                                .h_full()
                                .rounded_r_full()
                                .bg(t.warning_text),
                        )
                        .test_support(),
                )
                .child(
                    div()
                        .flex()
                        .justify_between()
                        .text_size(TEXT_SM)
                        .child(
                            div()
                                .text_color(t.text_muted)
                                .child(crate::trf!("Sold {}", b::days(l.sold, mad))),
                        )
                        .child(
                            div()
                                .text_color(if l.over() > 0 {
                                    t.warning_text
                                } else {
                                    t.text_muted
                                })
                                .child(if l.over() > 0 {
                                    format!(
                                        "{} · +{}",
                                        crate::trf!("Spent {}", b::days(l.spent, mad)),
                                        b::days(l.over(), mad)
                                    )
                                } else {
                                    crate::trf!("Spent {}", b::days(l.spent, mad))
                                }),
                        ),
                ),
        );
    }
    more = more
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .text_size(TEXT_SM)
                .child(
                    div()
                        .text_color(t.text_muted)
                        .child(tr("Counts toward the project")),
                )
                .child(
                    switch("work-counts", t, !uncounted)
                        .tooltip(tip(tr("Its time is spent on the project in Billing")))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.bill_work_set(task, event, |_, u| *u = !*u, cx)
                        }))
                        .test_support(),
                ),
        )
        .child(
            button("work-open-billing", t, BtnKind::Default, false)
                .w_full()
                .justify_center()
                .child(icon("chart", 14., t.text_muted))
                .child(tr("Open the project in Billing"))
                .on_click(cx.listener(move |this, _, _, cx| this.bill_go(View::Project(page), cx)))
                .test_support(),
        );
    Some(d.child(more))
}

/// The menu key of a task's or an event's activity list.
fn work_key(task: Option<cleis_core::TaskId>, event: Option<cleis_core::EventId>) -> DocId {
    task.map(|t| t.0).or(event.map(|e| e.0)).unwrap_or_default()
}

/// The projects of the week shown, their sold and spent days (the Calendar's sidebar, Billing's
/// members).
pub fn cal_projects(s: &Session, t: &Tokens, cx: &mut Context<CleisApp>) -> Option<Div> {
    b::space(s)?;
    let days = super::agenda::shown_days(s);
    let (from, to) = (*days.first()?, *days.last()?);
    let mad = b::settings(s).minutes_a_day();
    let mut rows = div().flex().flex_col().gap(px(2.));
    let mut n = 0;
    for p in b::projects(s) {
        let work = b::work_of(s, p.page);
        if !work.iter().any(|w| w.day >= from && w.day <= to) {
            continue;
        }
        n += 1;
        let f = b::figures_of(s, p.page);
        let page = p.page;
        rows = rows.child(
            div()
                .id(SharedString::from(format!("cal-proj-{page}")))
                .h(px(28.))
                .px(px(8.))
                .flex()
                .items_center()
                .gap(px(8.))
                .rounded(RADIUS_MD)
                .cursor_pointer()
                .hover(|d| d.bg(t.surface_hover))
                .child(icon("briefcase", 13., t.text_muted))
                .child(div().flex_1().min_w_0().truncate().child(p.name.clone()))
                .child(
                    div()
                        .text_size(TEXT_SM)
                        .text_color(if f.over() > 0 {
                            t.warning_text
                        } else {
                            t.text_faint
                        })
                        .child(format!(
                            "{} / {}",
                            b::days_n(f.sold, mad),
                            b::days(f.spent, mad)
                        )),
                )
                .tooltip(tip(tr("Sold / spent; open in Billing")))
                .on_click(cx.listener(move |this, _, _, cx| this.bill_go(View::Project(page), cx)))
                .test_support(),
        );
    }
    if n == 0 {
        return None;
    }
    let key = "cal-sec-projects";
    let folded = s.prefs.folded_sections.contains(key);
    let head = crate::ui::fold_head(key, key, "Projects", folded, t, cx).test_support();
    Some(
        div()
            .flex()
            .flex_col()
            .gap(px(2.))
            .child(head)
            .children(crate::ui::fold_section(s, key, folded, rows)),
    )
}

/// The Time view (70f): each person's time per project over the days shown.
pub fn time_view(s: &Session, days: &[i64], t: &Tokens, cx: &mut Context<CleisApp>) -> Div {
    let mad = b::settings(s).minutes_a_day();
    let (from, to) = (
        days.first().copied().unwrap_or(0),
        days.last().copied().unwrap_or(0),
    );
    // (person, project) → minutes per day.
    let mut grid: std::collections::BTreeMap<
        (String, String),
        std::collections::BTreeMap<i64, i64>,
    > = Default::default();
    let mut names: std::collections::BTreeMap<String, String> = Default::default();
    let projects = b::projects(s);
    for p in &projects {
        for w in b::work_of(s, p.page) {
            if w.day < from || w.day > to {
                continue;
            }
            if let Some(m) = w.member
                && !b::sees_time_of(s, m.c())
            {
                continue;
            }
            let who = match w.member {
                Some(m) => {
                    let n = b::member(s, m.c()).0;
                    names.insert(m.to_string(), n);
                    m.to_string()
                }
                None if w.name.is_empty() => {
                    names.insert(String::new(), tr("Unassigned").to_owned());
                    String::new()
                }
                None => {
                    names.insert(w.name.clone(), crate::trf!("{} · freelance", w.name));
                    w.name.clone()
                }
            };
            *grid
                .entry((who, p.name.clone()))
                .or_default()
                .entry(w.day)
                .or_default() += w.minutes;
        }
    }
    let mut cols: Vec<Col> = vec![col(200.), FILL];
    let mut heads: Vec<String> = vec![tr("Person").to_owned(), tr("Project").to_owned()];
    for d in days {
        cols.push(num(70.));
        heads.push(super::agenda::short_date(*d));
    }
    cols.push(num(80.));
    heads.push(tr("Total").to_owned());
    let mut head = div()
        .h(px(32.))
        .flex()
        .items_center()
        .border_b_1()
        .border_color(t.line)
        .text_size(TEXT_SM)
        .text_color(t.text_muted);
    for (c, h) in cols.iter().zip(&heads) {
        head = head.child(cell(*c, h.clone()));
    }
    let mut table = div().flex().flex_col().child(head);
    let mut last: Option<String> = None;
    let mut day_tot: std::collections::BTreeMap<i64, i64> = Default::default();
    for (i, ((who, project), per_day)) in grid.iter().enumerate() {
        let name = names.get(who).cloned().unwrap_or_default();
        let first = last.as_ref() != Some(who);
        last = Some(who.clone());
        let mut row = div()
            .id(SharedString::from(format!("time-row-{i}")))
            .h(px(32.))
            .flex()
            .items_center()
            .border_b_1()
            .border_color(t.line)
            .child(cell(
                cols[0],
                if first {
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(avatar(
                            t,
                            &crate::org::initials(if who.is_empty() {
                                "?"
                            } else {
                                name.split(" · ").next().unwrap_or_default()
                            }),
                            18.,
                        ))
                        .child(name.clone())
                } else {
                    div()
                },
            ))
            .child(cell(
                cols[1],
                div().text_color(t.text_muted).child(project.clone()),
            ));
        let mut total = 0;
        for (j, d) in days.iter().enumerate() {
            let m = per_day.get(d).copied().unwrap_or(0);
            total += m;
            *day_tot.entry(*d).or_default() += m;
            row = row.child(cell(
                cols[2 + j],
                if m > 0 {
                    div().child(b::days(m, mad))
                } else {
                    div().text_color(t.text_faint).child("·")
                },
            ));
        }
        row = row.child(cell(
            cols[cols.len() - 1],
            div().font_weight(W_MEDIUM).child(b::days(total, mad)),
        ));
        table = table.child(row.test_support());
    }
    if grid.is_empty() {
        table = table.child(
            div()
                .p(px(16.))
                .text_color(t.text_faint)
                .child(tr("No time on a project these days")),
        );
    } else {
        let mut row = div()
            .h(px(32.))
            .flex()
            .items_center()
            .font_weight(W_MEDIUM)
            .child(cell(cols[0], tr("Total").to_owned()))
            .child(cell(cols[1], div()));
        let mut all = 0;
        for (j, d) in days.iter().enumerate() {
            let m = day_tot.get(d).copied().unwrap_or(0);
            all += m;
            row = row.child(cell(cols[2 + j], b::days(m, mad)));
        }
        table = table.child(row.child(cell(cols[cols.len() - 1], b::days(all, mad))));
    }
    div()
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .child(crate::scroll::area(
            "cal-time",
            &s.scrolls,
            div()
                .id("cal-time")
                .flex_1()
                .overflow_y_scroll()
                .p(px(16.))
                .child(table),
            t,
            cx,
        ))
}

impl CleisApp {
    /// A task's or an event's activity, or whether it counts (70f), as one Calendar Ctrl+Z.
    pub fn bill_work_set(
        &mut self,
        task: Option<cleis_core::TaskId>,
        event: Option<cleis_core::EventId>,
        f: impl FnOnce(&mut Option<String>, &mut bool),
        cx: &mut Context<Self>,
    ) {
        self.remember(event.into_iter().collect(), task.into_iter().collect());
        let Some(s) = self.session() else { return };
        let now = cleis_core::now();
        let r = if let Some(id) = task {
            match s.agenda.tasks.iter_mut().find(|k| k.id == id) {
                Some(k) => {
                    f(&mut k.activity, &mut k.uncounted);
                    k.updated = now;
                    let k = k.clone();
                    s.vault.put_task(&k).map_err(|e| e.to_string())
                }
                None => Ok(()),
            }
        } else if let Some(id) = event {
            match s.agenda.events.iter_mut().find(|e| e.id == id) {
                Some(e) => {
                    f(&mut e.activity, &mut e.uncounted);
                    e.updated = now;
                    let e = e.clone();
                    s.vault.put_event(&e).map_err(|e| e.to_string())
                }
                None => Ok(()),
            }
        } else {
            Ok(())
        };
        if let Some(s) = self.session() {
            s.agenda.mirror_dirty = true;
        }
        if let Err(e) = r {
            self.toast(e, cx);
        }
        self.billing_saved(cx);
    }
}
