//! Billing › Projects (70a) and a project's cockpit (70b): what each project earns, from its
//! quote, its purchases and the time the Calendar counts on it.

use super::billing::*;
use crate::app::{Session, SocleApp};
use crate::billing as b;
use crate::billing::{VersCleis, VersReelin};
use crate::i18n::tr;
use crate::reelin::Demande;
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
    ("prevue", "Marge prévue"),
    ("time", "Vendu / passé"),
    ("reelle", "Marge réelle"),
];

/// La part d'un montant dans un autre, en pour cent.
fn part(v: i64, sur: i64) -> i64 {
    if sur > 0 {
        (v * 100 + sur / 2).div_euclid(sur)
    } else {
        0
    }
}

fn aide_numero(s: &Session, page: PageId) -> String {
    let doublons: Vec<String> = b::fusionnes(s, page)
        .into_iter()
        .filter_map(|p| Some(b::project_no(s, p)?.to_string()))
        .collect();
    match doublons.is_empty() {
        true => "Numéro de dossier, jamais changé".to_owned(),
        false => format!("Doublon fusionné ici : {}", doublons.join(", ")),
    }
}

/// L'état du dossier, ou « À régulariser » s'il coûte déjà sans devis signé (D4).
fn etat_dossier(
    s: &Session,
    page: PageId,
    f: &Figures,
    st: ProjectStatus,
    t: &Tokens,
) -> AnyElement {
    let journee = b::settings(s).minutes_a_day();
    if !f.a_regulariser(crate::commandes::engage(s, page), journee) {
        return project_chip(t, st).into_any_element();
    }
    div()
        .id(SharedString::from(format!("a-regulariser-{page}")))
        .child(chip(t, Tone::Warn, "À régulariser".to_owned(), false))
        .tooltip(tip("Le dossier a commencé sans devis signé"))
        .into_any_element()
}

/// Le budget du dossier (D5) : ce qui est dépensé et engagé, sur ce que le devis prévoyait de
/// dépenser. Vendu et marges sont juste au-dessus.
fn budget(s: &Session, page: PageId, f: &Figures, t: &Tokens) -> Option<Div> {
    let prevu = f.objectif.filter(|o| *o > 0)?;
    let cur = b::settings(s).currency;
    let depense = f.depense().unwrap_or(f.purchases);
    let engage = crate::commandes::engage(s, page);
    let reste = prevu - depense - engage;
    let large =
        |n: i64| gpui_kit::relative((n.max(0) as f32 / prevu.max(depense + engage) as f32).min(1.));
    let ton = if reste < 0 {
        t.danger_text
    } else {
        t.accent_text
    };
    let mut faible = ton;
    faible.a = 0.45;
    let mot = |c: gpui_kit::Hsla, x: String| div().text_color(c).child(x);
    Some(
        div()
            .id("pj-budget")
            .tooltip(tip("Achats, frais et temps interne, puis les commandes en cours, sur l'objectif de coût du devis"))
            .flex()
            .flex_col()
            .gap(px(6.))
            .child(
                div()
                    .flex()
                    .gap(px(16.))
                    .text_size(TEXT_SM)
                    .child(mot(t.text, format!("Budget {}", b::whole(prevu, &cur))))
                    .child(mot(t.text_muted, format!("Dépensé {}", b::whole(depense, &cur))))
                    .when(engage > 0, |d| {
                        d.child(mot(t.text_muted, format!("Engagé {}", b::whole(engage, &cur))))
                    })
                    .child(div().flex_1())
                    .child(if reste < 0 {
                        mot(t.danger_text, format!("Dépassé de {}", b::whole(-reste, &cur)))
                    } else {
                        mot(t.text, format!("Reste {}", b::whole(reste, &cur)))
                    }),
            )
            .child(
                div()
                    .h(px(6.))
                    .w_full()
                    .flex()
                    .overflow_hidden()
                    .rounded(RADIUS_SM)
                    .bg(t.surface_active)
                    .child(div().h_full().w(large(depense)).bg(ton))
                    .child(div().h_full().w(large(engage)).bg(faible)),
            ),
    )
    .map(|d| div().child(d))
}

struct Line {
    p: b::Project,
    f: Figures,
    st: ProjectStatus,
}

/// La marge réelle : en rouge sous zéro, en orange sous la marge prévue ; neutre tant que le
/// devis n'est pas entièrement facturé.
fn couleur_reelle(f: &Figures, reelle: i64, t: &Tokens) -> gpui_kit::Hsla {
    if !f.soldee() {
        t.text_muted
    } else if reelle < 0 {
        t.danger_text
    } else if f.prevue().is_some_and(|p| reelle < p) {
        t.warning_text
    } else {
        t.success_text
    }
}

fn in_period(s: &Session, p: &b::Project, f: &Figures) -> bool {
    let (from, to) = s.billing.ui.period.range(super::commun::today());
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

pub fn list(s: &Session, pick: Pick, t: &Tokens, cx: &mut Context<SocleApp>) -> Div {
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
            _ if ui.choisis.is_some() => ui
                .choisis
                .as_ref()
                .is_some_and(|(_, v)| v.contains(&l.p.page)),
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
            "prevue" => l.f.prevue().unwrap_or(0),
            "time" => l.f.spent,
            "reelle" => l.f.reelle().unwrap_or(0),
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
    // Les marges des dossiers que la personne connectée peut voir ; la réelle, quand un dossier
    // est entièrement facturé.
    let vus = || lines.iter().filter(|l| b::sees_margin(s, l.p.page));
    let prevues: Vec<(i64, i64)> = vus()
        .filter_map(|l| Some((l.f.prevue()?, l.f.quoted)))
        .collect();
    let reelles: Vec<(i64, i64)> = vus()
        .filter(|l| l.f.soldee())
        .filter_map(|l| Some((l.f.reelle()?, l.f.invoiced)))
        .collect();
    let somme = |v: &[(i64, i64)]| {
        (!v.is_empty()).then(|| v.iter().fold((0, 0), |(a, b), (x, y)| (a + x, b + y)))
    };
    let (prevue, reelle) = (somme(&prevues), somme(&reelles));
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
                "pr-prevue",
                t,
                "pie",
                "Marge prévue",
                prevue
                    .map(|(m, _)| b::whole(m, &cur))
                    .unwrap_or_else(|| "—".into()),
                t.success_text,
                prevue
                    .map(|(m, v)| format!("{} % des devis", part(m, v)))
                    .unwrap_or_default(),
                Some("Les devis moins leur objectif de coût"),
            ),
            stat(
                "pr-reelle",
                t,
                "chart",
                "Marge réelle",
                reelle
                    .map(|(m, _)| b::whole(m, &cur))
                    .unwrap_or_else(|| "—".into()),
                t.success_text,
                reelle
                    .map(|(m, v)| {
                        format!(
                            "{} % du facturé · {}",
                            part(m, v),
                            crate::i18n::plural(reelles.len(), "{} dossier", "{} dossiers")
                        )
                    })
                    .unwrap_or_default(),
                Some(
                    "Le facturé moins les achats et le temps interne, des dossiers entièrement facturés",
                ),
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
            "no" => col(56.),
            "name" => FILL,
            "brand" => col(108.),
            "client" => col(110.),
            "lead" => col(40.),
            "status" => col(98.),
            "quoted" => num(82.),
            "invoiced" => num(78.),
            "purchases" => num(72.),
            "prevue" => num(96.),
            "time" => num(120.),
            _ => num(90.),
        };
        cols.push((k, c, name));
    }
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
                "status" => etat_dossier(s, l.p.page, &l.f, l.st, t),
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
                "prevue" => match l.f.prevue().filter(|_| sees) {
                    Some(m) => {
                        let p = part(m, l.f.quoted);
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(bar(
                                t,
                                p,
                                100,
                                if m < 0 { t.danger_text } else { t.success_text },
                                36.,
                            ))
                            .child(format!("{p} %"))
                            .into_any_element()
                    }
                    None => div().text_color(t.text_faint).child("—").into_any_element(),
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
                _ => match l.f.reelle().filter(|_| sees) {
                    Some(m) => div()
                        .id(SharedString::from(format!("pr-reelle-{page}")))
                        .font_weight(W_MEDIUM)
                        .text_color(couleur_reelle(&l.f, m, t))
                        .child(b::whole(m, &cur))
                        .tooltip(tip(if l.f.soldee() {
                            format!("{} % du facturé", part(m, l.f.invoiced))
                        } else {
                            "À ce jour : le devis n'est pas entièrement facturé".to_owned()
                        }))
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
            "prevue" => prevue
                .map(|(m, v)| format!("{} %", part(m, v)))
                .unwrap_or_default()
                .into_any_element(),
            "time" => {
                format!("{} / {}", b::days_n(sold, mad), b::days(spent, mad)).into_any_element()
            }
            "reelle" => div()
                .text_color(t.success_text)
                .child(reelle.map(|(m, _)| b::whole(m, &cur)).unwrap_or_default())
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
                    cx: &mut Context<SocleApp>| {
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
                .children(ui.choisis.as_ref().map(|(nom, _)| {
                    div().flex().child(
                        button("bill-choisis", t, BtnKind::Default, true)
                            .child(nom.clone())
                            .child(icon("x", 12., t.text_muted))
                            .tooltip(tip("Revoir tous les dossiers"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.bill_go(View::Projects(pick), cx)
                            }))
                            .test_support(),
                    )
                }))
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

fn columns_menu(s: &Session, t: &Tokens, cx: &mut Context<SocleApp>) -> AnyElement {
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

pub fn cockpit(s: &Session, page: PageId, t: &Tokens, cx: &mut Context<SocleApp>) -> Div {
    let Some(p) = b::projects(s).into_iter().find(|p| p.page == page) else {
        return div()
            .p(px(24.))
            .text_color(t.text_faint)
            .child(tr("This project is no longer in the Library"));
    };
    let f = b::figures_of(s, page);
    let status = b::status_of(s, &p, &f);
    let suite_pareille = s
        .billing
        .ui
        .suites
        .get(&page.to_string())
        .is_some_and(|x| x.etape == crate::i18n::tr_owned(status.label()))
        && !f.a_regulariser(
            crate::commandes::engage(s, page),
            b::settings(s).minutes_a_day(),
        );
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
                    .child(
                        div()
                            .id("bp-client")
                            .cursor_pointer()
                            .hover(|d| d.text_color(t.text))
                            .child(client.clone())
                            .tooltip(tip("Tous les dossiers de ce client"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.bill_dossiers_client(page, cx)
                            }))
                            .test_support(),
                    ),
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
                                .tooltip(tip(aide_numero(s, page))),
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
                    // L'étape dit déjà la même chose, et ouvre la suite du dossier.
                    .when(!suite_pareille, |d| {
                        d.child(etat_dossier(s, page, &f, status, t))
                    })
                    .when_some(s.billing.ui.suites.get(&page.to_string()), |d, x| {
                        let texte = [x.etape.as_str(), x.action.as_str()]
                            .into_iter()
                            .filter(|x| !x.is_empty())
                            .collect::<Vec<_>>()
                            .join(" · ");
                        let ton = if x.retard { Tone::Warn } else { Tone::Auto };
                        d.child(
                            div()
                                .id("bill-project-suite")
                                .cursor_pointer()
                                .child(chip(t, ton, texte, false))
                                .tooltip(tip("Étape, prochaine action et chance de signature"))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.demander(Demande::Suite(page), cx)
                                }))
                                .test_support(),
                        )
                    })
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
        ProjTab::Time => time_of(s, page, &b::agenda_de(s, page), t, cx).into_any_element(),
        ProjTab::Orders => orders_of(s, page, t, cx).into_any_element(),
        ProjTab::Purchases => purchases_of(s, page, t, cx).into_any_element(),
        ProjTab::Invoices => invoices_of(s, page, t, cx).into_any_element(),
        ProjTab::Files => files_of(s, page, t, cx).into_any_element(),
    };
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
    cx: &mut Context<SocleApp>,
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
        .child(
            carte(
                "bp-new-expense",
                "receipt",
                "Note de frais",
                "Un repas, un train, un hôtel : justificatif, TVA, remboursement",
                true,
            )
            .on_click(cx.listener(move |this, _, _, cx| this.bill_frais(None, Some(page), cx)))
            .test_support(),
        )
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

fn proj_tabs(tab: ProjTab, t: &Tokens, cx: &mut Context<SocleApp>) -> Div {
    let mut row = div()
        .flex()
        .items_end()
        .gap(px(18.))
        .border_b_1()
        .border_color(t.line);
    for (k, name) in [
        (ProjTab::Overview, "Overview"),
        (ProjTab::Quote, "Quote"),
        (ProjTab::Time, "Temps"),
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
fn menu_marque(s: &Session, page: PageId, t: &Tokens, cx: &mut Context<SocleApp>) -> AnyElement {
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
                    this.demander(Demande::Marque(page, nom.clone()), cx);
                })),
        );
    }
    popup_below(drop_in(m.test_support()), CONTROL_MD).into_any_element()
}

fn project_more(s: &Session, page: PageId, t: &Tokens, cx: &mut Context<SocleApp>) -> AnyElement {
    let avec_marques = !s.billing.ui.marques.is_empty();
    let m = menu_box(t)
        .id("bill-project-menu")
        .min_w(px(220.))
        .occlude()
        .when(s.billing.ui.suites.contains_key(&page.to_string()), |m| {
            m.child(
                menu_item(
                    "bpm-suite",
                    t,
                    Some("calendar"),
                    "Étape et prochaine action…",
                    false,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.demander(Demande::Suite(page), cx)
                }))
                .test_support(),
            )
        })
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
        })
        .child(
            menu_item("bpm-journal", t, Some("clock"), "Ce qui a changé…", false)
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    if let Some(s) = this.session() {
                        s.billing.ui.menu = None;
                    }
                    this.bill_dialog(Some(Dialog::Journal(page)), cx)
                }))
                .test_support(),
        )
        .when(b::peut(s, reelin_core::droits::Droit::CreerDossier), |m| {
            m.child(
                menu_item(
                    "bpm-fusion",
                    t,
                    Some("copy"),
                    "Fusionner un doublon…",
                    false,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    if let Some(s) = this.session() {
                        s.billing.ui.menu = None;
                    }
                    this.bill_dialog(Some(Dialog::Fusion(page, None)), cx)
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
    cx: &mut Context<SocleApp>,
) -> Div {
    let st = b::settings(s);
    let cur = st.currency.clone();
    let mad = st.minutes_a_day();
    let r = b::rates(s);
    let page = p.page;
    let quote = f.quote.and_then(|q| b::quote(s, q));
    let retenus: Vec<&Quote> = {
        let v: Vec<&Quote> = b::quotes(s)
            .into_iter()
            .filter(|q| q.project == Some(page.r()))
            .collect();
        devis_retenus(&v)
    };
    let quoted_incl: i64 = retenus.iter().map(|q| q.totaux_eur().incl).sum();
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
                        Some(_) if retenus.len() > 1 => format!("{} devis signés", retenus.len()),
                        Some(d) => format!("{} · signé le {}", q.number, b::short_day(d)),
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
                "pj-prevue",
                t,
                "pie",
                "Marge prévue",
                f.prevue()
                    .filter(|_| sees)
                    .map(|g| b::whole(g, &cur))
                    .unwrap_or_else(|| "—".into()),
                t.success_text,
                match (f.prevue(), f.objectif) {
                    _ if !sees => tr("Admins and the project's lead").to_owned(),
                    (Some(m), Some(o)) => {
                        format!("{} % · objectif {}", part(m, f.quoted), b::whole(o, &cur))
                    }
                    _ => tr("No quote").to_owned(),
                },
                Some("Le devis moins son objectif de coût"),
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
                "pj-reelle",
                t,
                "chart",
                "Marge réelle",
                f.reelle()
                    .filter(|_| sees)
                    .map(|n| b::whole(n, &cur))
                    .unwrap_or_else(|| "—".into()),
                f.reelle().map_or(t.text_muted, |m| couleur_reelle(f, m, t)),
                match f.reelle() {
                    _ if !sees => tr("Admins and the project's lead").to_owned(),
                    Some(m) if f.soldee() => format!("{} % du facturé", part(m, f.invoiced)),
                    Some(m) => format!("{} % du facturé, à ce jour", part(m, f.invoiced)),
                    None if f.invoiced == 0 => "Rien n'est encore facturé".to_owned(),
                    None => "Coût d'une journée à fixer".to_owned(),
                },
                Some("Le facturé moins les achats et le temps interne"),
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
            "Activity", "Sold", "Spent", "Done by", "Sale", "Objectif", "Cost",
        ],
    ));
    let (mut tsold, mut tspent, mut tsale, mut tcost, mut tvise) = (0, 0, 0, 0, 0);
    for (i, l) in f.lines.iter().enumerate() {
        let a = l.activity.as_deref().and_then(|x| r.activity(x));
        let name = a
            .map(|a| a.name.clone())
            .unwrap_or_else(|| tr("No activity").to_owned());
        tsold += l.sold;
        tspent += l.spent;
        tsale += l.sale;
        tcost += l.cost;
        tvise += l.objectif;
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
                    div()
                        .text_color(t.text_muted)
                        .child(if sees && l.objectif > 0 {
                            b::whole(l.objectif, &cur)
                        } else {
                            "—".into()
                        }),
                ))
                .child(cell(
                    cols[6],
                    div()
                        .text_color(if sees && l.cost > l.objectif {
                            t.warning_text
                        } else {
                            t.text
                        })
                        .child(if sees || l.cost > 0 && l.members.is_empty() {
                            b::whole(l.cost, &cur)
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
                .child(cell(cols[5], div().text_color(t.text_faint).child("—")))
                .child(cell(cols[6], b::whole(*amount, &cur)))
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
                    b::whole(tvise, &cur)
                } else {
                    "—".into()
                },
            ))
            .child(cell(
                cols[6],
                if sees {
                    b::whole(tcost, &cur)
                } else {
                    "—".into()
                },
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
    let seg = |k: Carried, label: &str, cx: &mut Context<SocleApp>| {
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
    let avoirs = b::avoirs(s);
    let invs: Vec<&Invoice> = b::invoices(s)
        .into_iter()
        .filter(|i| i.project == Some(page.r()))
        .collect();
    let today = super::commun::today();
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
                .child(state_chip(t, i, &avoirs, today))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .text_ellipsis()
                        .whitespace_nowrap()
                        .child(invoice_label(i)),
                )
                .child(div().text_color(t.text_muted).child(crate::trf!(
                    "{} incl. VAT",
                    b::whole(i.totals().incl, &super::bill_devis::devise_de(s, id))
                )))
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
    if quote.is_some_and(|q| q.status == QuoteStatus::Signed) {
        let left = quoted_incl
            - invs
                .iter()
                .filter(|i| avoirs.compte(i))
                .map(|i| i.totaux_eur().incl)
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
    let invoiced_incl: i64 = invs
        .iter()
        .filter(|i| avoirs.compte(i))
        .map(|i| i.totaux_eur().incl)
        .sum();
    let paid: i64 = invs.iter().map(|i| i.eur(i.paid())).sum();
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
    let budget = budget(s, page, f, t).filter(|_| sees);
    div()
        .flex()
        .flex_col()
        .gap(px(16.))
        .child(strip)
        .children(budget)
        .child(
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

fn quotes_of(s: &Session, page: PageId, t: &Tokens, cx: &mut Context<SocleApp>) -> Div {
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
                .when(!q.objet.trim().is_empty(), |d| d.h(px(46.)))
                .on_mouse_down(
                    gpui_kit::MouseButton::Right,
                    on_right(BillTarget::Quote(id), cx),
                )
                .child(cell(cols[0], q.number.clone()))
                .child(cell(cols[1], super::bill_docs::titre_et_objet(q, t)))
                .child(cell(
                    cols[2],
                    div().text_color(t.text_muted).child(b::short_day(q.date)),
                ))
                .child(cell(cols[3], quote_chip(t, q.status)))
                .child(cell(
                    cols[4],
                    b::whole(q.totals().excl, &super::bill_devis::devise_de(s, q.id)),
                ))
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

/// Le temps de chaque personne sur le dossier, à valider (L-13) : l'agenda propose, la personne
/// ajuste d'une demi-journée si besoin et valide.
fn temps_a_valider(
    s: &Session,
    page: PageId,
    t: &Tokens,
    cx: &mut Context<SocleApp>,
) -> Option<Div> {
    let mad = b::settings(s).minutes_a_day();
    let lignes = crate::couts::lignes(s, page);
    if lignes.is_empty() {
        return None;
    }
    let mut d = card(t).child(card_head(
        "pj-temps",
        t,
        "clock",
        "Temps passé",
        Some("Proposé d'après l'agenda ; ajusté à la demi-journée si besoin, puis validé. Il compte dans la marge réelle"),
    ));
    for l in lignes {
        let m = l.membre.c();
        let (nom, ini) = b::member(s, m);
        let depart = match l.valide {
            Some(v) if !l.change => v,
            _ => l.agenda,
        };
        let total = s
            .billing
            .ui
            .temps
            .get(&(page, m))
            .copied()
            .unwrap_or(depart);
        let a_valider = l.a_valider() || Some(total) != l.valide;
        let peut = crate::couts::peut_valider(s, page, m);
        let etat = match l.valide {
            Some(v) if l.change => format!(
                "Validé {}, l'agenda a changé : {}",
                b::days(v, mad),
                b::days(l.agenda, mad)
            ),
            Some(_) => "Validé".to_owned(),
            None => format!("Agenda : {}", b::days(l.agenda, mad)),
        };
        let pas = |sens: i64, ico: &'static str, aide: &'static str| {
            icon_button(
                SharedString::from(format!("pj-temps-{m}-{ico}")),
                t,
                ico,
                true,
            )
            .tooltip(tip(aide))
            .on_click(cx.listener(move |this, _, _, cx| {
                if let Some(s) = this.session() {
                    s.billing
                        .ui
                        .temps
                        .insert((page, m), (total + sens * mad / 2).max(0));
                }
                cx.notify();
            }))
            .test_support()
        };
        let moins = pas(-1, "minus", "Une demi-journée de moins");
        let plus = pas(1, "plus", "Une demi-journée de plus");
        d = d.child(
            div()
                .min_h(px(38.))
                .flex()
                .items_center()
                .gap(px(8.))
                .border_b_1()
                .border_color(t.line)
                .child(avatar(t, &ini, 20.))
                .child(div().flex_1().min_w_0().child(nom))
                .child(
                    div()
                        .text_size(TEXT_SM)
                        .text_color(if l.change {
                            t.warning_text
                        } else if l.valide.is_some() {
                            t.success_text
                        } else {
                            t.text_muted
                        })
                        .child(etat),
                )
                .when(peut, |d| d.child(moins))
                .child(
                    div()
                        .w(px(56.))
                        .flex()
                        .justify_center()
                        .font_weight(W_MEDIUM)
                        .child(b::days(total, mad)),
                )
                .when(peut, |d| {
                    d.child(plus)
                        .child(div().w(px(80.)).flex().justify_end().when(a_valider, |d| {
                            d.child(
                                button(
                                    SharedString::from(format!("pj-temps-ok-{m}")),
                                    t,
                                    BtnKind::Default,
                                    true,
                                )
                                .child("Valider")
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.billing_do(cx, |s| {
                                        crate::couts::valider(s, page, m, total)?;
                                        s.billing.ui.temps.remove(&(page, m));
                                        Ok(())
                                    })
                                }))
                                .test_support(),
                            )
                        }))
                }),
        );
    }
    Some(d)
}

fn time_of(
    s: &Session,
    page: PageId,
    work: &[Work],
    t: &Tokens,
    cx: &mut Context<SocleApp>,
) -> Div {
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
            .and_then(|id| s.travail.tasks.iter().find(|x| x.id == id.c()))
            .map(|x| x.title.clone())
            .or_else(|| {
                w.event
                    .and_then(|id| s.travail.events.iter().find(|x| x.id == id.c()))
                    .map(|x| x.title.clone())
            })
            .unwrap_or_default();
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
    div()
        .flex()
        .flex_col()
        .gap(px(16.))
        .children(temps_a_valider(s, page, t, cx))
        .child(list)
}

fn purchases_of(s: &Session, page: PageId, t: &Tokens, cx: &mut Context<SocleApp>) -> Div {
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
        let modifiable = p.status != PurchaseStatus::Paid;
        let (note, cachet) = (p.frais.is_some(), p.cachet.is_some());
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
                    if modifiable && note {
                        return this.bill_frais(Some(id), None, cx);
                    }
                    if modifiable && cachet {
                        return this.bill_cachet(Some(id), None, cx);
                    }
                    if let Some(s) = this.session() {
                        s.billing.ui.purchase = Some(id);
                        s.billing.ui.bought = Bought::All;
                    }
                    this.bill_go(View::Purchases, cx)
                }))
                .test_support(),
        );
    }
    div()
        .flex()
        .flex_col()
        .gap(px(12.))
        .children(super::bill_frais::carte(s, page, t, cx))
        .child(list)
        .child(
            div()
                .flex()
                .gap(px(8.))
                .child(
                    button("pj-new-expense", t, BtnKind::Default, true)
                        .child(icon("plus", 14., t.text_muted))
                        .child("Nouvelle note de frais")
                        .on_click(
                            cx.listener(move |this, _, _, cx| {
                                this.bill_frais(None, Some(page), cx)
                            }),
                        )
                        .test_support(),
                )
                .when(super::bill_cachet::permis(s, page), |d| {
                    d.child(
                        button("pj-new-cachet", t, BtnKind::Default, true)
                            .child(icon("plus", 14., t.text_muted))
                            .child("Nouveau cachet")
                            .tooltip(tip("Un intermittent : son cachet, Reelin calcule le coût"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.bill_cachet(None, Some(page), cx)
                            }))
                            .test_support(),
                    )
                })
                .child(
                    button("pj-new-purchase", t, BtnKind::Default, true)
                        .child(icon("plus", 14., t.text_muted))
                        .child(tr("New purchase"))
                        .on_click(
                            cx.listener(move |this, _, _, cx| {
                                this.bill_new_purchase(Some(page), cx)
                            }),
                        )
                        .test_support(),
                ),
        )
}

/// Reelin (D-41) : les commandes passées et pas encore facturées, tous dossiers confondus.
pub fn commandes_en_cours(s: &Session, t: &Tokens, cx: &mut Context<SocleApp>) -> Div {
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
fn orders_of(s: &Session, page: PageId, t: &Tokens, cx: &mut Context<SocleApp>) -> Div {
    use crate::commandes::Statut;
    let cur = b::settings(s).currency;
    let cols = [
        col(120.),
        col(180.),
        FILL,
        num(110.),
        num(76.),
        col(110.),
        col(104.),
        col(130.),
        col(44.),
    ];
    let mut list = div().flex().flex_col().child(head_row(
        t,
        &cols,
        &[
            "Numéro",
            "Fournisseur",
            "Objet",
            "HT",
            "TVA",
            "Livraison",
            "Statut",
            "Facture d'achat",
            "",
        ],
    ));
    let commandes = crate::commandes::du_dossier(s, page);
    let vide = commandes.is_empty();
    for c in commandes {
        let id = c.id.clone();
        let (id2, id3, id4) = (id.clone(), id.clone(), id.clone());
        let livraison = c.livraison.map(crate::commandes::jour_texte);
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
                    if figee {
                        div().child(b::pct_text(c.tva)).into_any_element()
                    } else {
                        bare_box(s, format!("bc.{id}.tva"), &b::pct_text(c.tva), "20 %", t)
                    },
                ))
                .child(cell(
                    cols[5],
                    if figee {
                        div()
                            .child(livraison.unwrap_or_else(|| "—".into()))
                            .into_any_element()
                    } else {
                        bare_box(
                            s,
                            format!("bc.{id}.livraison"),
                            &livraison.unwrap_or_default(),
                            "jj/mm/aaaa",
                            t,
                        )
                    },
                ))
                .child(cell(
                    cols[6],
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
                    cols[7],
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
                .child(cell(
                    cols[8],
                    icon_button(format!("pj-bc-pdf-{id4}"), t, "download", false)
                        .tooltip(crate::ui::tip("Bon de commande en PDF"))
                        .on_click(
                            cx.listener(move |this, _, _, cx| this.reelin_commande_pdf(&id4, cx)),
                        )
                        .test_support(),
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

fn invoices_of(s: &Session, page: PageId, t: &Tokens, cx: &mut Context<SocleApp>) -> Div {
    let avoirs = b::avoirs(s);
    let today = super::commun::today();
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
                .child(cell(
                    cols[3],
                    b::whole(i.totals().incl, &super::bill_devis::devise_de(s, i.id)),
                ))
                .child(cell(cols[4], state_chip(t, i, &avoirs, today)))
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
fn files_of(s: &Session, page: PageId, t: &Tokens, cx: &mut Context<SocleApp>) -> Div {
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

impl SocleApp {
    /// La liste réduite aux dossiers du client de celui-ci.
    pub fn bill_dossiers_client(&mut self, page: PageId, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let v = b::projects(s);
        let Some(c) = v.iter().find(|p| p.page == page).and_then(|p| p.client) else {
            return;
        };
        let pages = v
            .iter()
            .filter(|p| p.client == Some(c))
            .map(|p| p.page)
            .collect();
        let nom = b::contact_name(s, Some(c));
        self.bill_go(View::Projects(Pick::All), cx);
        if let Some(s) = self.session() {
            s.billing.ui.choisis = Some((nom, pages));
        }
    }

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
}
