//! Calendars from outside Cleis (D-163, D-165): the calendars of an account (Outlook by
//! Microsoft Graph, Google Calendar; read and written), calendars published as an `.ics` link
//! (read), and my calendar published as a link. This file
//! draws them: Settings › Calendar, the calendar's sidebar, an event's panel, the form's
//! Calendar row and the "Subscribe to a calendar" dialog.

use super::agenda::{Detail, hue};
use super::wheel::{Wheel, WheelFor};
use crate::app::{CleisApp, Session};
use crate::i18n::tr;
use crate::theme::*;
use crate::ui::*;
use cleis_core::outside::{Details, OutsideCal, Provider, Source};
use cleis_core::work::{Colour, Event};
use gpui_kit::TestSupportExt;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::prelude::*;
use gpui_kit::{Context, Div, Entity, Hsla, SharedString, Subscription, Window, div, px};

/// The "Subscribe to a calendar" dialog.
pub struct SubscribeForm {
    pub url: Entity<InputState>,
    pub name: Entity<InputState>,
    pub colour: Colour,
    /// One's own colour from the wheel (`#rrggbb`), over `colour`.
    pub own: Option<String>,
    pub every: u32,
    pub error: Option<SharedString>,
    /// Mockup 59h: for everyone of this organization (its key), or only these groups.
    pub for_org: Option<String>,
    pub groups: Option<Vec<cleis_core::GroupId>>,
    _subs: Vec<Subscription>,
}

/// The intervals offered for reading a link again.
const EVERY: [(u32, &str); 4] = [
    (15, "Every 15 minutes"),
    (60, "Every hour"),
    (360, "Every 6 hours"),
    (1440, "Every day"),
];

fn every_label(m: u32) -> &'static str {
    EVERY
        .iter()
        .find(|(v, _)| *v == m)
        .map_or("Every hour", |(_, l)| l)
}

/// The outside calendar an event was read from.
/// Where an event takes place (mockup 81c-A): typed on its card, or as its account gives it.
pub fn place_of(e: &Event) -> Option<String> {
    Some(e.place.clone())
        .filter(|p| !p.trim().is_empty())
        .or_else(|| e.outside.as_ref().and_then(|o| o.place.clone()))
        .filter(|p| !p.trim().is_empty())
}

/// The place typed on an event's card; an event of an account sends it there too.
pub fn set_place(e: &mut Event, place: &str) {
    if place_of(e).as_deref().unwrap_or("") == place {
        return;
    }
    e.place = place.to_owned();
    if let Some(o) = e.outside.as_mut() {
        o.place = (!place.is_empty()).then(|| place.to_owned());
    }
}

pub fn cal_of<'a>(s: &'a Session, e: &Event) -> Option<&'a OutsideCal> {
    let r = e.outside.as_ref()?;
    s.prefs
        .calendar
        .outside
        .iter()
        .find(|c| c.key == r.calendar)
}

/// Whether the grid shows an event read from outside: its calendar exists and is ticked.
pub fn shows(s: &Session, e: &Event) -> bool {
    // 09/12/2026: a calendar shown alone shows even unticked.
    let alone = |c: &OutsideCal| matches!(&s.agenda.solo, Some(super::agenda::Solo::Outside(k)) if *k == c.key);
    e.outside.is_none() || cal_of(s, e).is_some_and(|c| c.used && (c.shown || alone(c)))
}

/// A calendar's colour on screen: its own (the wheel's), else the one picked; `None`: default
/// (no colour, as an event of my calendar).
pub fn cal_hue(t: &Tokens, c: &OutsideCal) -> Option<Hsla> {
    own_hue(t, c.own.as_deref()).or_else(|| hue(t, c.colour))
}

/// One's own colour made readable on the background, as the palette's are.
fn own_hue(t: &Tokens, own: Option<&str>) -> Option<Hsla> {
    own.and_then(parse_hex)
        .map(|c| fit_contrast(c, t.bg.into(), 3.).into())
}

/// An event's colour: its own, else its outside calendar's.
pub fn hue_of(s: &Session, t: &Tokens, e: &Event) -> Option<Hsla> {
    match (e.colour, cal_of(s, e)) {
        (Colour::None, Some(c)) => cal_hue(t, c),
        (c, _) => hue(t, c),
    }
}

/// "Outlook", "Google" or "Link", for the labels.
fn kind_label(c: &OutsideCal) -> &'static str {
    c.provider().map_or("Link", Provider::label)
}

/// The icon of where a calendar comes from.
fn kind_icon(c: &OutsideCal) -> &'static str {
    c.provider().map_or("link", provider_icon)
}

pub(crate) fn provider_icon(p: Provider) -> &'static str {
    match p {
        Provider::Microsoft => "window",
        Provider::Google => "globe",
    }
}

/// When a calendar was last read, for tooltips: "Read 3 min ago", or its error.
pub(crate) fn read_text(c: &OutsideCal) -> String {
    if let Some(e) = &c.error {
        return crate::i18n::tr_dynamic(e);
    }
    match c.read {
        None => tr("Not read yet").to_owned(),
        Some(at) => {
            let mins = ((cleis_core::now() - at).max(0) / 60) as u32;
            if mins < 1 {
                tr("Read just now").to_owned()
            } else if mins < 60 {
                crate::trf!("Read {} min ago", mins)
            } else {
                crate::trf!("Read at {}", crate::format::date_time(at))
            }
        }
    }
}

/// A calendar's colour mark (82a: a rounded bar); an outline for the default (no colour).
fn dot(t: &crate::theme::Tokens, c: Option<Hsla>) -> Div {
    match c {
        Some(c) => crate::ui::colour_mark(c),
        None => crate::ui::colour_mark(gpui_kit::transparent_black())
            .border_1()
            .border_color(t.text_muted),
    }
}

/// The colours offered for a calendar: Default (none), the palette, one's own (the wheel).
/// `current`: the colour picked and one's own, if any.
fn palette(
    prefix: &str,
    current: (Colour, Option<&str>),
    target: WheelFor,
    s: &Session,
    t: &Tokens,
    pick: impl Fn(&mut CleisApp, Colour, Option<String>, &mut Context<CleisApp>) + Clone + 'static,
    cx: &mut Context<CleisApp>,
) -> Div {
    let (colour, own) = current;
    let wheel_here = s.wheel.as_ref().filter(|w| w.target == target);
    let mut row = div().relative().flex().items_center().gap(px(4.));
    let ring = |id: String, on: bool, inner: Div| {
        div()
            .id(SharedString::from(id))
            .size(px(24.))
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .rounded_full()
            .border_2()
            .border_color(if on {
                t.text
            } else {
                gpui_kit::transparent_black()
            })
            .cursor_pointer()
            .child(inner)
    };
    for c in Colour::ALL {
        let on = own.is_none() && wheel_here.is_none() && colour == c;
        let p = pick.clone();
        let inner = match hue(t, c) {
            Some(h) => div().size(px(14.)).rounded_full().bg(h),
            // Default: no colour, as my calendar's events.
            None => div()
                .size(px(14.))
                .rounded_full()
                .border_1()
                .border_color(t.text_muted),
        };
        row = row.child(
            ring(format!("{prefix}-{c:?}").to_lowercase(), on, inner)
                .tooltip(tip(tr(if c == Colour::None {
                    "Default: no colour"
                } else {
                    super::agenda::colour_name(c)
                })))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(s) = this.session() {
                        s.wheel = None;
                    }
                    p(this, c, None, cx)
                }))
                .test_support(),
        );
    }
    // One's own colour: shown in its swatch, the wheel live while it is open.
    let shown = wheel_here
        .map(|w| w.rgba())
        .or_else(|| own.and_then(parse_hex));
    let start = own.and_then(parse_hex);
    let target2 = target.clone();
    row = row.child(
        ring(
            format!("{prefix}-own"),
            shown.is_some(),
            super::wheel::own_swatch_sized(shown, t, 14.),
        )
        .tooltip(tip(tr("Your own color")))
        .on_click(cx.listener(move |this, _, _, cx| {
            if let Some(s) = this.session() {
                s.wheel = match s.wheel.take() {
                    Some(w) if w.target == target2 => None,
                    _ => Some(Wheel::for_target(start, target2.clone())),
                };
            }
            cx.notify();
        }))
        .test_support(),
    );
    if let Some(w) = wheel_here {
        // Below the colours: the row stays in sight while the wheel turns.
        row = row.child(super::wheel::render(w, t, cx));
    }
    row
}

// ---------------------------------------------------------------- sidebar

/// The sidebar's Accounts (Outlook, Google) and Subscriptions sections, under the calendars
/// (folded like the others).
pub fn sidebar_sections(s: &Session, t: &Tokens, cx: &mut Context<CleisApp>) -> Vec<Div> {
    let cals = &s.prefs.calendar.outside;
    let mut out = vec![];
    for (key, title, accounts) in [
        ("cal-sec-accounts", "Accounts", true),
        ("cal-sec-links", "Subscriptions", false),
    ] {
        // 07/12/2026: a calendar switched off in Settings is not listed.
        // D-249 (74f): another person's calendar under its account, after the account's own;
        // one of a member Team shows is not listed twice.
        let team = super::accounts::in_team(s);
        let mut list: Vec<&OutsideCal> = cals
            .iter()
            .filter(|c| c.is_account() == accounts && c.used)
            .filter(|c| {
                c.owner()
                    .is_none_or(|o| !team.iter().any(|m| m.eq_ignore_ascii_case(o)))
            })
            .collect();
        list.sort_by_key(|c| (c.account().map(str::to_owned), c.owner().is_some()));
        if list.is_empty() {
            continue;
        }
        let folded = s.prefs.folded_sections.contains(key);
        let mut rows = div().flex().flex_col().gap(px(2.));
        let mut last: Option<&str> = None;
        for c in list {
            // Each account's address above its calendars, with its writing in one click (74c).
            if accounts && c.account() != last {
                last = c.account();
                rows = rows.child(
                    div()
                        .h(px(22.))
                        .px(px(8.))
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .text_size(TEXT_XS)
                        .text_color(t.text_faint)
                        .child(icon(kind_icon(c), 11., t.text_faint))
                        .child(
                            div()
                                .flex_1()
                                .truncate()
                                .child(c.account().unwrap_or_default().to_owned()),
                        )
                        .children(write_toggle(s, t, c, cx)),
                );
            }
            let k = c.key.clone();
            let colour = cal_hue(t, c).unwrap_or(t.text_muted);
            let warn = c.error.is_some();
            let tip_text = read_text(c);
            let me = super::agenda::Solo::Outside(c.key.clone());
            let tk = c.key.clone();
            // An account's calendar, with an organization to share it with (mockup 73a).
            let shares = accounts && c.org.is_none() && s.org.is_some();
            rows = rows.child(
                super::agenda::solo_look(div(), s, &me, t)
                    .id(SharedString::from(format!("out-{}", c.key)))
                    // Mockup 74f: right-click, its colour (a person's, an account's calendar).
                    .on_mouse_down(gpui_kit::MouseButton::Right, {
                        let ck = c.key.clone();
                        let open = super::ctx::on_right(super::ctx::CtxTarget::CalOutside, cx);
                        let me = cx.entity().downgrade();
                        move |e, w, app| {
                            let ck = ck.clone();
                            me.update(app, |this, _| {
                                if let Some(s) = this.session() {
                                    s.agenda.ctx_cal = Some(ck);
                                }
                            })
                            .ok();
                            open(e, w, app)
                        }
                    })
                    .h(px(28.))
                    .px(px(8.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .rounded(RADIUS_MD)
                    .cursor_pointer()
                    .hover(|d| d.bg(t.surface_hover))
                    .child(super::agenda::tick(
                        format!("out-tick-{}", c.key),
                        t,
                        c.shown,
                        colour,
                        cx,
                        move |this, cx| this.toggle_outside(&tk, cx),
                    ))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_color(if c.shown { t.text } else { t.text_muted })
                            .child(c.label().to_owned()),
                    )
                    .children(super::agenda::solo_mark(s, &me, t))
                    .when(warn, |d| d.child(icon("warn", 13., t.warning_text)))
                    .when(accounts && !c.writable(), |d| {
                        d.child(icon("lock", 12., t.text_faint))
                    })
                    // Mockup 73a: what members see of it; a click on the word sets it.
                    .when(shares, |d| {
                        let sk = c.key.clone();
                        d.child(
                            div()
                                .id(SharedString::from(format!("out-share-{}", c.key)))
                                .flex_none()
                                .px(px(4.))
                                .rounded(RADIUS_SM)
                                .text_size(TEXT_XS)
                                .text_color(t.text_faint)
                                .hover(|d| d.bg(t.surface_active).text_color(t.text_muted))
                                .child(super::agenda_org::share_label(
                                    super::agenda_org::cal_share(s, &c.key),
                                ))
                                .tooltip(tip(tr("What members see of it")))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.open_cal_share(sk.clone(), cx)
                                }))
                                .test_support(),
                        )
                    })
                    .tooltip(tip(tip_text))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.calendar_solo(super::agenda::Solo::Outside(k.clone()), cx)
                    }))
                    .test_support(),
            );
            if shares
                && s.agenda.share_menu
                && s.agenda.share_for.as_deref() == Some(c.key.as_str())
            {
                rows = rows.child(
                    div()
                        .relative()
                        .child(super::agenda_org::share_menu(s, t, cx)),
                );
            }
        }
        let head = crate::ui::fold_head(key, key, title, folded, t, cx)
            .child(
                icon_button(
                    SharedString::from(format!("{key}-sync")),
                    t,
                    "refresh",
                    true,
                )
                .tooltip(tip(tr("Read again now")))
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.read_outside_now(accounts, cx)
                }))
                .test_support(),
            )
            .test_support();
        out.push(
            div()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(head)
                .when(!folded, |d| {
                    d.child(crate::ui::unfold(
                        SharedString::from(format!("{key}-in")),
                        rows,
                    ))
                }),
        );
    }
    out
}

// ---------------------------------------------------------------- event panel

/// The rows of an event's panel that say where it comes from: the calendar, Join, Open in
/// Outlook or Google Calendar, the organizer, my answer (an invitation), "Read only".
pub fn detail_rows(s: &Session, e: &Event, t: &Tokens, cx: &mut Context<CleisApp>) -> Option<Div> {
    let r = e.outside.as_ref()?;
    let c = cal_of(s, e)?;
    let id = e.id;
    let colour = hue_of(s, t, e);
    let mut d = div()
        .px(px(14.))
        .py(px(10.))
        .flex()
        .flex_col()
        .gap(px(10.))
        .border_b_1()
        .border_color(t.line);
    // Join first: what is wanted a minute before a meeting.
    if let Some(join) = r.join.clone() {
        let teams = join.contains("teams.microsoft.com") || join.contains("teams.live.com");
        let meet = join.contains("meet.google.com");
        d = d.child(
            button("detail-join", t, BtnKind::Primary, false)
                .w_full()
                .justify_center()
                .child(icon("video", 14., t.primary_ink))
                .child(if teams {
                    tr("Join the Teams meeting")
                } else if meet {
                    tr("Join with Google Meet")
                } else {
                    tr("Join the meeting")
                })
                .on_click(cx.listener(move |this, _, _, cx| this.open_link(&join, cx)))
                .test_support(),
        );
    }
    let source = div()
        .flex()
        .items_center()
        .gap(px(8.))
        .child(dot(t, colour))
        .child(icon(kind_icon(c), 13., t.text_muted))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .child(match c.account() {
                    Some(a) => format!("{} · {}", c.label(), a),
                    None => c.label().to_owned(),
                }),
        )
        .when_some(r.web.clone(), |d, web| {
            d.child(
                icon_button("detail-web", t, "external", true)
                    .tooltip(tip(match c.provider() {
                        Some(Provider::Google) => tr("Open in Google Calendar"),
                        _ => tr("Open in Outlook"),
                    }))
                    .on_click(cx.listener(move |this, _, _, cx| this.open_link(&web, cx)))
                    .test_support(),
            )
        });
    d = d.child(super::agenda::prop_row(t, tr("Calendar"), source));
    if let Some(o) = &r.organizer {
        d = d.child(super::agenda::prop_row(
            t,
            tr("Organizer"),
            div().truncate().child(o.clone()),
        ));
    }
    if let Some(p) = &r.place {
        d = d.child(super::agenda::prop_row(
            t,
            tr("Place"),
            div().truncate().child(p.clone()),
        ));
    }
    // My answer to an invitation, changed here (sent to its account).
    let answer = r.answer.as_deref().unwrap_or("");
    if c.is_account() && !matches!(answer, "" | "organizer") {
        let mut seg = super::agenda::SegBox::new("detail-answer");
        for (v, label, key) in [
            ("accepted", "Yes", "detail-answer-yes"),
            ("tentative", "Maybe", "detail-answer-maybe"),
            ("declined", "No", "detail-answer-no"),
        ] {
            seg = seg.opt(
                super::agenda::seg_button(key, t, label, answer == v)
                    .on_click(cx.listener(move |this, _, _, cx| this.answer_outside(id, v, cx)))
                    .test_support(),
                answer == v,
            );
        }
        let seg = seg.build(t);
        // Wrapped around its three options, not stretched to the panel's width.
        d = d.child(super::agenda::prop_row(
            t,
            tr("Going?"),
            div().flex().child(seg),
        ));
    }
    if !c.writable() {
        d = d.child(
            div()
                .id("detail-read-only")
                .flex()
                .items_center()
                .gap(px(6.))
                .text_size(TEXT_SM)
                .text_color(t.text_muted)
                .child(icon("lock", 12., t.text_faint))
                .child(tr("Read only"))
                .tooltip(tip(if c.is_account() {
                    crate::trf!(
                        "{} does not let this account change this calendar",
                        tr(kind_label(c))
                    )
                } else {
                    tr("A subscribed link is read only: change it where it is published").to_owned()
                })),
        );
    }
    Some(d)
}

// ---------------------------------------------------------------- settings

/// Settings › Calendar: Outlook, Subscriptions, Publish my calendar.
pub fn settings_sections(s: &Session, t: &Tokens, cx: &mut Context<CleisApp>) -> Vec<Div> {
    let p = &s.prefs.calendar;
    let mut out = vec![];

    // Lot 74 (D-249): the accounts are on Settings › Accounts; here, a way there.
    let n = super::accounts::cards(s)
        .iter()
        .filter(|c| c.calendar)
        .count();
    let mut sec = section(t).child(section_title(t, "Accounts")).child(
        row(t, true)
            .child(div().flex_1().text_color(t.text_muted).child(if n == 0 {
                tr("No account connected").to_owned()
            } else {
                crate::i18n::plural(n, "{} account connected", "{} accounts connected")
            }))
            .child(
                button("cal-accounts-open", t, BtnKind::Default, true)
                    .child(tr("Open Accounts"))
                    .child(icon("arrowR", 12., t.text_muted))
                    .on_click(
                        cx.listener(|this, _, _, cx| this.go_to_page(super::accounts::PAGE, cx)),
                    )
                    .test_support(),
            ),
    );
    // Where new events go: my calendar or a calendar of an account one can write to.
    let writable: Vec<&OutsideCal> = p.outside.iter().filter(|c| c.writable()).collect();
    if !writable.is_empty() {
        let current = p
            .new_in
            .as_ref()
            .and_then(|k| writable.iter().find(|c| &c.key == k))
            .map(|c| c.label().to_owned())
            .unwrap_or_else(|| tr("My calendar").to_owned());
        let open = s.agenda.out_menu == Some(OutMenu::NewIn);
        let mut m = menu_box(t).relative().w(px(240.));
        let mut choices: Vec<(Option<String>, String)> = vec![(None, tr("My calendar").to_owned())];
        choices.extend(writable.iter().map(|c| {
            (
                Some(c.key.clone()),
                format!("{} › {}", tr(kind_label(c)), c.label()),
            )
        }));
        for (i, (key, label)) in choices.into_iter().enumerate() {
            let on = p.new_in == key;
            m = m.child(
                menu_item(
                    format!("set-newin-{i}"),
                    t,
                    on.then_some("check"),
                    label,
                    false,
                )
                .when(!on, |d| d.pl(px(30.)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    let key = key.clone();
                    this.calendar_prefs_with(move |p| p.new_in = key, cx);
                    this.out_menu(None, cx);
                }))
                .test_support(),
            );
        }
        sec = sec.child(
            row(t, false)
                .child(
                    div()
                        .id("set-newin-label")
                        .flex_1()
                        .child(tr("New events go to"))
                        .tooltip(tip(tr("Changed for one event in its form"))),
                )
                .child(
                    div()
                        .relative()
                        .child(
                            button("set-newin", t, BtnKind::Default, false)
                                .child(current)
                                .child(icon("chevron", 12., t.text_muted))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.out_menu(Some(OutMenu::NewIn), cx)
                                }))
                                .test_support(),
                        )
                        .when(open, |d| {
                            d.child(popup_below(menu_in("set-newin-menu", m), CONTROL_MD))
                        }),
                ),
        );
    }
    out.push(sec);

    // Subscriptions: .ics links read on a schedule.
    let links: Vec<&OutsideCal> = p.outside.iter().filter(|c| !c.is_account()).collect();
    let mut sec = section(t).child(
        div()
            .flex()
            .items_center()
            .child(section_title(t, "Subscriptions").flex_1())
            .child(
                button("set-subscribe", t, BtnKind::Default, true)
                    .child(icon("plus", 13., t.text_muted))
                    .child(tr("Subscribe to a link…"))
                    .tooltip(tip(tr(
                        "An .ics or webcal:// address: school holidays, a team's Outlook, a club",
                    )))
                    .on_click(cx.listener(|this, _, window, cx| this.open_subscribe(window, cx)))
                    .test_support(),
            ),
    );
    if links.is_empty() {
        sec = sec.child(
            div()
                .text_size(TEXT_SM)
                .text_color(t.text_muted)
                .child(tr("No subscription")),
        );
    }
    for (i, c) in links.into_iter().enumerate() {
        let k = c.key.clone();
        let k2 = c.key.clone();
        let open = s.agenda.out_menu == Some(OutMenu::Every(c.key.clone()));
        let mut m = menu_box(t).relative().w(px(200.));
        for (v, label) in EVERY {
            let on = c.every == v;
            let k = c.key.clone();
            m = m.child(
                menu_item(
                    format!("set-every-{i}-{v}"),
                    t,
                    on.then_some("check"),
                    tr(label),
                    false,
                )
                .when(!on, |d| d.pl(px(30.)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.set_outside_every(&k, v, cx);
                    this.out_menu(None, cx);
                }))
                .test_support(),
            );
        }
        sec = sec.child(
            row(t, false)
                .child(colour_button(s, t, c, cx))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(div().truncate().child(c.label().to_owned()))
                        .child(
                            div()
                                .text_size(TEXT_SM)
                                .text_color(if c.error.is_some() {
                                    t.warning_text
                                } else {
                                    t.text_muted
                                })
                                .truncate()
                                .child(format!(
                                    "{} · {}",
                                    c.host().unwrap_or_default(),
                                    read_text(c)
                                )),
                        ),
                )
                .child(
                    div()
                        .relative()
                        .child(
                            button(
                                SharedString::from(format!("set-every-{i}")),
                                t,
                                BtnKind::Default,
                                true,
                            )
                            .child(icon("refresh", 12., t.text_muted))
                            .child(tr(every_label(c.every)))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.out_menu(Some(OutMenu::Every(k.clone())), cx)
                            }))
                            .test_support(),
                        )
                        .when(open, |d| {
                            d.child(popup_below(
                                menu_in(SharedString::from(format!("set-every-menu-{i}")), m),
                                CONTROL_SM,
                            ))
                        }),
                )
                .when_some(c.org.as_ref(), |d, key| {
                    // Mockup 59h: the organization's, for everyone: hidden from the sidebar,
                    // not removed here.
                    let name = s
                        .all_orgs()
                        .find(|o| &o.m.key() == key)
                        .map(|o| o.m.name.clone())
                        .unwrap_or_default();
                    d.child(
                        div()
                            .id(SharedString::from(format!("set-org-sub-{i}")))
                            .child(chip(t, Tone::Neutral, name, false))
                            .tooltip(tip(tr("Set by the organization for everyone")))
                            .test_support(),
                    )
                })
                .when(c.org.is_none(), |d| {
                    d.child(
                        icon_button(
                            SharedString::from(format!("set-unsubscribe-{i}")),
                            t,
                            "trash",
                            true,
                        )
                        .tooltip(tip(tr("Unsubscribe")))
                        .on_click(cx.listener(move |this, _, _, cx| this.remove_outside(&k2, cx)))
                        .test_support(),
                    )
                }),
        );
    }
    out.push(sec);

    // Publish my calendar: a link for Outlook, Google Calendar, Apple Calendar.
    let pb = &p.publish;
    let served = publish_server(s);
    let server = served.as_ref().map(|(_, _, a)| a.clone());
    let why = match &served {
        Some((_, name, _)) => crate::trf!(
            "Served by the server of {}, which Outlook, Google or Apple must reach from the internet (a recognised certificate); they read it again every few hours",
            name
        ),
        None if s.org.is_some() || !s.orgs_idle.is_empty() => tr(
            "Your organization is in a shared folder: no server to serve a link. Export a file instead"
        )
        .to_owned(),
        None => tr("Needs an organization with a server; export a file instead").to_owned(),
    };
    let mut sec = section(t).child(section_title(t, "Publish my calendar"));
    sec = sec.child(
        row(t, true)
            .child(
                div()
                    .id("set-publish-label")
                    .flex_1()
                    .child(tr("A link for Outlook, Google, Apple"))
                    .tooltip(tip(why.clone())),
            )
            .child({
                let sw = switch("set-publish", t, pb.on && server.is_some()).tooltip(tip(why));
                if server.is_some() {
                    sw.on_click(cx.listener(|this, _, _, cx| this.toggle_publish(cx)))
                        .test_support()
                } else {
                    sw.opacity(0.5).test_support()
                }
            }),
    );
    if pb.on && server.is_some() {
        let link = publish_link(server.as_deref().unwrap_or_default(), &pb.token);
        let link2 = link.clone();
        sec = sec
            .child(
                row(t, false)
                    .child(
                        div()
                            .id("set-publish-link")
                            .flex_1()
                            .min_w_0()
                            .h(CONTROL_MD)
                            .px(px(10.))
                            .flex()
                            .items_center()
                            .rounded(RADIUS_MD)
                            .bg(t.surface)
                            .border_1()
                            .border_color(t.line)
                            .font_family(FONT_MONO)
                            .text_size(TEXT_SM)
                            .truncate()
                            .child(link)
                            .test_support(),
                    )
                    .child(
                        button("set-publish-copy", t, BtnKind::Default, false)
                            .child(icon("copy", 13., t.text_muted))
                            .child(tr("Copy"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(
                                    link2.clone(),
                                ));
                                if let Some(s) = this.session() {
                                    s.toast = Some(tr("Link copied").into());
                                }
                                cx.notify();
                            }))
                            .test_support(),
                    )
                    .child(
                        button("set-publish-new", t, BtnKind::Default, false)
                            .child(tr("New link"))
                            .tooltip(tip(tr("The old link stops working")))
                            .on_click(cx.listener(|this, _, _, cx| this.new_publish_link(cx)))
                            .test_support(),
                    ),
            )
            .child({
                let mut seg = super::agenda::SegBox::new("set-details");
                for (v, label, key) in [
                    (Details::Busy, "Busy times only", "set-details-busy"),
                    (Details::Titles, "Titles", "set-details-titles"),
                    (Details::Everything, "Everything", "set-details-all"),
                ] {
                    seg = seg.opt(
                        super::agenda::seg_button(key, t, label, pb.details == v)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.calendar_prefs_with(move |p| p.publish.details = v, cx)
                            }))
                            .test_support(),
                        pb.details == v,
                    );
                }
                let seg = seg.build(t);
                row(t, false)
                    .child(
                        div()
                            .id("set-details-label")
                            .flex_1()
                            .child(tr("Shown"))
                            .tooltip(tip(tr("Private events are never shown"))),
                    )
                    .child(seg)
            })
            .child(
                row(t, false)
                    .child(div().flex_1().min_w_0().child(tr("Tasks with a time")))
                    .child(
                        switch("set-publish-tasks", t, pb.tasks)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.calendar_prefs_with(|p| p.publish.tasks = !p.publish.tasks, cx)
                            }))
                            .test_support(),
                    ),
            );
    }
    sec = sec.child(
        row(t, false)
            .child(div().flex_1().min_w_0().child(tr("A file to import once")))
            .child(
                button("set-export-ics", t, BtnKind::Default, false)
                    .child(icon("download", 13., t.text_muted))
                    .child(tr("Export .ics…"))
                    .on_click(cx.listener(|this, _, _, cx| this.export_ics(cx)))
                    .test_support(),
            ),
    );
    out.push(sec);
    out
}

/// One calendar of an account in Settings: colour, name, read only, default, shown.
pub(crate) fn cal_row(s: &Session, t: &Tokens, c: &OutsideCal, cx: &mut Context<CleisApp>) -> Div {
    let k = c.key.clone();
    row(t, false)
        .pl(px(28.))
        .child(colour_button(s, t, c, cx))
        .child(name_cell(s, t, c, cx))
        // Mockup 66e: my tasks written there too (off by default). 16:12: the boxes and the
        // chips each in a column of their own, aligned from one calendar to the next.
        .child(
            div()
                .w(px(76.))
                .flex_none()
                .flex()
                // Mockup 69e: the tasks are the account's choice now (its Tasks switch); the
                // calendar that takes them says so.
                .when(c.mine && c.tasks, |d| {
                    d.child(
                        div()
                            .text_size(TEXT_XS)
                            .text_color(t.text_muted)
                            .child(tr("Tasks")),
                    )
                }),
        )
        .child(
            div()
                .w(px(84.))
                .flex_none()
                .flex()
                .justify_end()
                .when(!c.writable(), |d| {
                    d.child(chip(t, Tone::Neutral, tr("Read only"), false))
                })
                .when(c.is_default(), |d| {
                    d.child(chip(t, Tone::Set, tr("Default"), false))
                }),
        )
        // Mockup 73a: what members see of it, beside its switch.
        .when(s.org.is_some(), |d| {
            let sk = c.key.clone();
            let open = s.agenda.share_menu && s.agenda.share_for.as_deref() == Some(c.key.as_str());
            d.child(
                div()
                    .relative()
                    .w(px(150.))
                    .flex_none()
                    .flex()
                    .justify_end()
                    .child(
                        button(
                            SharedString::from(format!("set-share-{}", c.key)),
                            t,
                            BtnKind::Default,
                            true,
                        )
                        .child(share_word(super::agenda_org::cal_share(s, &c.key)))
                        .child(icon("chevron", 12., t.text_muted))
                        .tooltip(tip(tr("What members see of it")))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.open_cal_share(sk.clone(), cx)
                        }))
                        .test_support(),
                    )
                    .when(open, |d| d.child(super::agenda_org::share_menu(s, t, cx))),
            )
        })
        .child(
            switch(SharedString::from(format!("set-out-{}", c.key)), t, c.used)
                .on_click(cx.listener(move |this, _, _, cx| this.toggle_outside_used(&k, cx)))
                .test_support(),
        )
}

/// The choice of mockup 73a, in a button.
fn share_word(v: cleis_core::work::Share) -> &'static str {
    match v {
        cleis_core::work::Share::Members => tr("Members"),
        cleis_core::work::Share::Busy => tr("Busy times only"),
        cleis_core::work::Share::Nobody => tr("Nobody"),
    }
}

/// A calendar's name in Settings (mockup 59i): a double click renames it in Cleis only; the
/// account's own name stays beside the field.
fn name_cell(s: &Session, t: &Tokens, c: &OutsideCal, cx: &mut Context<CleisApp>) -> Div {
    let editing = s
        .agenda
        .cal_rename
        .as_ref()
        .filter(|(k, _)| k == &c.key)
        .map(|(_, i)| i.clone());
    if let Some(input) = editing {
        return div()
            .flex_1()
            .min_w_0()
            .flex()
            .items_center()
            .gap(px(10.))
            .child(
                div()
                    .w(px(260.))
                    .flex_none()
                    .child(Input::new(&input).id("set-rename-input")),
            )
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_size(TEXT_XS)
                    .text_color(t.text_faint)
                    .child(format!("{}: “{}”", tr(kind_label(c)), c.name)),
            );
    }
    let key = c.key.clone();
    div().flex_1().min_w_0().child(
        div()
            .id(SharedString::from(format!("set-name-{}", c.key)))
            .truncate()
            .cursor_text()
            .child(c.label().to_owned())
            .tooltip(tip(tr("Double-click to rename")))
            .on_click(
                cx.listener(move |this, ev: &gpui_kit::ClickEvent, window, cx| {
                    if ev.click_count() >= 2 {
                        this.start_cal_rename(&key, window, cx);
                    }
                }),
            )
            .test_support(),
    )
}

impl CleisApp {
    /// Mockup 59i: the field over the name; Enter or leaving it keeps the name, Esc cancels,
    /// empty gives the account's name back.
    pub fn start_cal_rename(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(name) = self.session().and_then(|s| {
            s.prefs
                .calendar
                .outside
                .iter()
                .find(|c| c.key == key)
                .map(|c| c.label().to_owned())
        }) else {
            return;
        };
        let input = cx.new(|cx| InputState::new(window, cx));
        input.update(cx, |i, cx| {
            i.set_value(name, window, cx);
            i.focus(window, cx);
            i.select_all(window, cx);
        });
        let sub = cx.subscribe_in(&input, window, |this: &mut CleisApp, _, ev, _, cx| {
            if matches!(ev, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                this.end_cal_rename(true, cx);
            }
        });
        self._subs.push(sub);
        if let Some(s) = self.session() {
            s.agenda.cal_rename = Some((key.to_owned(), input));
        }
        cx.notify();
    }

    pub fn end_cal_rename(&mut self, keep: bool, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let Some((key, input)) = s.agenda.cal_rename.take() else {
            return;
        };
        if keep {
            let typed = input.read(cx).value().trim().to_string();
            if let Some(c) = s.prefs.calendar.outside.iter_mut().find(|c| c.key == key) {
                c.rename = (!typed.is_empty() && typed != c.name).then_some(typed);
                let _ = s.vault.set_preferences(&mut s.prefs);
            }
        }
        cx.notify();
    }
}

/// A calendar's colour in Settings: its dot, a click opens the colours (Default, the palette,
/// the wheel).
fn colour_button(s: &Session, t: &Tokens, c: &OutsideCal, cx: &mut Context<CleisApp>) -> Div {
    let k = c.key.clone();
    let open = s.agenda.out_menu == Some(OutMenu::Colour(c.key.clone()));
    let id = SharedString::from(format!("set-colour-{}", c.key));
    div()
        .relative()
        .flex_none()
        .child(
            div()
                .id(id)
                .size(px(22.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(RADIUS_MD)
                .cursor_pointer()
                .hover(|d| d.bg(t.surface_hover))
                .when(open, |d| d.bg(t.accent_soft))
                .child(dot(t, cal_hue(t, c)))
                .tooltip(tip(tr("Colour")))
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    if let Some(s) = this.session() {
                        s.wheel = None;
                    }
                    this.out_menu(Some(OutMenu::Colour(k.clone())), cx)
                }))
                .test_support(),
        )
        .when(open, |d| {
            let key = c.key.clone();
            let body = menu_box(t).relative().p(px(8.)).child(palette(
                "set-col",
                (c.colour, c.own.as_deref()),
                WheelFor::Calendar(c.key.clone()),
                s,
                t,
                move |this, colour, own, cx| this.set_outside_colour(&key, colour, own, cx),
                cx,
            ));
            d.child(popup_below_left(menu_in("set-colour-menu", body), px(22.)))
        })
}

/// The organization whose server serves my published calendar: the one chosen when it was
/// turned on, else the first with a server (the one shown first); an organization in a shared
/// folder has no server to serve it. (key, name, address)
pub fn publish_server(s: &Session) -> Option<(String, String, String)> {
    let chosen = &s.prefs.calendar.publish.org;
    let served: Vec<&crate::org::OrgSession> = s
        .org
        .iter()
        .chain(s.orgs_idle.iter())
        .filter(|o| !o.m.in_folder())
        .collect();
    served
        .iter()
        .find(|o| !chosen.is_empty() && &o.m.key() == chosen)
        .or(served.first())
        .map(|o| (o.m.key(), o.m.name.clone(), o.m.address.clone()))
}

/// The address of my published calendar on the organization's server.
pub fn publish_link(server: &str, token: &str) -> String {
    let host = server.trim_end_matches('/');
    let host = host
        .strip_prefix("https://")
        .or(host.strip_prefix("http://"))
        .unwrap_or(host);
    format!("https://{host}/cal/{token}.ics")
}

/// The menus of these sections (one open at a time).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OutMenu {
    NewIn,
    Every(String),
    /// Settings: "Connect an account" (Outlook, Google).
    Connect,
    /// Settings: a calendar's colours.
    Colour(String),
    /// The form's Calendar row.
    FormCalendar,
    /// Settings: the calendar of an account My calendar is written to (mockup 69e).
    Mine(String),
}

// ---------------------------------------------------------------- dialog

pub fn subscribe_dialog(s: &Session, t: &Tokens, cx: &mut Context<CleisApp>) -> Option<Div> {
    let f = s.agenda.subscribe.as_ref()?;
    let colours = palette(
        "sub-colour",
        (f.colour, f.own.as_deref()),
        WheelFor::Subscribe,
        s,
        t,
        |this, colour, own, cx| {
            if let Some(f) = this.session().and_then(|s| s.agenda.subscribe.as_mut()) {
                f.colour = colour;
                f.own = own;
            }
            cx.notify();
        },
        cx,
    );
    let mut every = super::agenda::SegBox::new("sub-every");
    for (v, label) in EVERY {
        let short = match v {
            15 => "15 min",
            60 => "1 h",
            360 => "6 h",
            _ => "1 day",
        };
        every = every.opt(
            super::agenda::seg_button(
                match v {
                    15 => "sub-every-15",
                    60 => "sub-every-60",
                    360 => "sub-every-360",
                    _ => "sub-every-1440",
                },
                t,
                short,
                f.every == v,
            )
            .tooltip(tip(tr(label)))
            .on_click(cx.listener(move |this, _, _, cx| {
                if let Some(f) = this.session().and_then(|s| s.agenda.subscribe.as_mut()) {
                    f.every = v;
                }
                cx.notify();
            }))
            .test_support(),
            f.every == v,
        );
    }
    let every = every.build(t);
    let label = |l: &str| {
        div()
            .text_size(TEXT_SM)
            .text_color(t.text_muted)
            .child(crate::i18n::tr_owned(l))
    };
    let card = dialog_box(t)
        .w(px(460.))
        .child(
            div()
                .text_size(TEXT_LG)
                .line_height(px(20.))
                .font_weight(W_MEDIUM)
                .child(if f.for_org.is_some() {
                    tr("Subscribe for everyone")
                } else {
                    tr("Subscribe to a calendar")
                }),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(6.))
                .child(label("Address"))
                .child(Input::new(&f.url).id("sub-url")),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(6.))
                .child(label("Name"))
                .child(Input::new(&f.name).id("sub-name")),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(12.))
                .child(label("Colour").w(px(90.)))
                .child(colours),
        )
        .when(f.for_org.is_none(), |d| {
            d.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(label("Read again").w(px(90.)))
                    .child(every),
            )
        })
        .when_some(f.for_org.clone(), |d, org| {
            d.child(
                div()
                    .flex()
                    .items_start()
                    .gap(px(12.))
                    .child(label("For").w(px(90.)).pt(px(4.)))
                    .child(for_whom(s, &org, f.groups.as_deref(), t, cx)),
            )
        })
        .when_some(f.error.clone(), |d, e| {
            d.child(
                div()
                    .id("sub-error")
                    .text_size(TEXT_SM)
                    .text_color(t.danger_text)
                    .child(e)
                    .test_support(),
            )
        })
        .child(
            div()
                .pt(px(8.))
                .flex()
                .justify_end()
                .gap(px(8.))
                .child(
                    button("sub-cancel", t, BtnKind::Default, false)
                        .child(tr("Cancel"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(s) = this.session() {
                                s.agenda.subscribe = None;
                            }
                            cx.notify();
                        }))
                        .test_support(),
                )
                .child(
                    button("sub-ok", t, BtnKind::Primary, false)
                        .child(tr("Subscribe"))
                        .on_click(cx.listener(|this, _, _, cx| this.subscribe_ok(cx)))
                        .test_support(),
                ),
        );
    Some(
        scrim(t).child(
            div()
                .id("subscribe-dialog")
                .occlude()
                .child(dialog_in("subscribe-dialog", card))
                .test_support(),
        ),
    )
}

// ---------------------------------------------------------------- actions

impl CleisApp {
    pub fn out_menu(&mut self, m: Option<OutMenu>, cx: &mut Context<Self>) {
        if let Some(k) = &m
            && self.just_closed(&format!("out:{k:?}"))
        {
            cx.notify();
            return;
        }
        if let Some(s) = self.session() {
            s.agenda.out_menu = if s.agenda.out_menu == m { None } else { m };
        }
        cx.notify();
    }

    pub fn toggle_outside(&mut self, key: &str, cx: &mut Context<Self>) {
        let key = key.to_owned();
        self.calendar_prefs_with(
            move |p| {
                if let Some(c) = p.outside.iter_mut().find(|c| c.key == key) {
                    c.shown = !c.shown;
                }
            },
            cx,
        );
    }

    /// Settings › Calendar's switch: the calendar used in Cleis or not (shown again when on).
    pub fn toggle_outside_used(&mut self, key: &str, cx: &mut Context<Self>) {
        let key = key.to_owned();
        self.calendar_prefs_with(
            move |p| {
                if let Some(c) = p.outside.iter_mut().find(|c| c.key == key) {
                    c.used = !c.used;
                    if c.used {
                        c.shown = true;
                    }
                }
            },
            cx,
        );
    }

    pub fn set_outside_every(&mut self, key: &str, every: u32, cx: &mut Context<Self>) {
        let key = key.to_owned();
        self.calendar_prefs_with(
            move |p| {
                if let Some(c) = p.outside.iter_mut().find(|c| c.key == key) {
                    c.every = every;
                }
            },
            cx,
        );
    }

    /// A calendar dropped: its events leave the vault with it.
    pub fn remove_outside(&mut self, key: &str, cx: &mut Context<Self>) {
        let key = key.to_owned();
        // D-250, "Copy into Cleis calendar": an account calendar's events stay in My
        // calendar, as plain events of Cleis.
        if let Some(s) = self.session()
            && s.prefs
                .calendar
                .outside
                .iter()
                .any(|c| c.key == key && c.keep)
        {
            for e in s
                .agenda
                .events
                .iter_mut()
                .filter(|e| e.outside.as_ref().is_some_and(|r| r.calendar == key))
            {
                e.outside = None;
                e.copy = None;
                let _ = s.vault.put_event(e);
            }
        }
        if let Some(s) = self.session() {
            let gone: Vec<cleis_core::EventId> = s
                .agenda
                .events
                .iter()
                .filter(|e| e.outside.as_ref().is_some_and(|r| r.calendar == key))
                .map(|e| e.id)
                .collect();
            // Audit of 09/12: one Ctrl+Z subscribes again, its events back.
            let mut step = super::agenda::UndoStep::default();
            for e in s.agenda.events.iter().filter(|e| gone.contains(&e.id)) {
                step.events.push((e.id, Some(e.clone())));
            }
            step.outside = s
                .prefs
                .calendar
                .outside
                .iter()
                .position(|c| c.key == key)
                .map(|i| (key.clone(), Some((i, s.prefs.calendar.outside[i].clone()))))
                .into_iter()
                .collect();
            s.agenda.undo.push(step);
            s.agenda.redo.clear();
            for id in &gone {
                let _ = s.vault.purge_event(*id);
            }
            s.agenda.events.retain(|e| !gone.contains(&e.id));
            if s.agenda
                .detail
                .is_some_and(|d| matches!(d, Detail::Event(i) if gone.contains(&i)))
            {
                s.agenda.detail = None;
            }
        }
        self.calendar_prefs_with(
            move |p| {
                p.outside.retain(|c| c.key != key);
                if p.new_in.as_deref() == Some(key.as_str()) {
                    p.new_in = None;
                }
            },
            cx,
        );
    }

    /// A calendar's colour: one of the palette (`Colour::None`: default), or one's own.
    pub fn set_outside_colour(
        &mut self,
        key: &str,
        colour: Colour,
        own: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let key = key.to_owned();
        self.calendar_prefs_with(
            move |p| {
                if let Some(c) = p.outside.iter_mut().find(|c| c.key == key) {
                    c.colour = colour;
                    c.own = own;
                }
            },
            cx,
        );
    }

    pub fn disconnect_account(&mut self, p: Provider, account: &str, cx: &mut Context<Self>) {
        let keys: Vec<String> = self
            .session()
            .map(|s| {
                s.prefs
                    .calendar
                    .outside
                    .iter()
                    .filter(|c| c.provider() == Some(p) && c.account() == Some(account))
                    .map(|c| c.key.clone())
                    .collect()
            })
            .unwrap_or_default();
        for k in keys {
            self.remove_outside(&k, cx);
        }
        crate::outlook::forget_account(self, p, account);
    }

    pub fn open_subscribe(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let url = cx.new(|cx| {
            InputState::new(window, cx).placeholder("https://calendar.example-school.com/term.ics")
        });
        let name = cx.new(|cx| InputState::new(window, cx).placeholder(tr("School holidays")));
        url.update(cx, |i, cx| i.focus(window, cx));
        let subs = vec![
            cx.subscribe_in(&url, window, |this: &mut CleisApp, st, ev, window, cx| {
                if let InputEvent::Change = ev {
                    // The name follows the address's host while it is left empty.
                    let v = st.read(cx).value().to_string();
                    if let Some(f) = this.session().and_then(|s| s.agenda.subscribe.as_mut()) {
                        f.error = None;
                        let name = f.name.clone();
                        if name.read(cx).value().is_empty() && !v.is_empty() {
                            let _ = (name, window);
                        }
                    }
                    cx.notify();
                }
                if let InputEvent::PressEnter { .. } = ev {
                    this.subscribe_ok(cx);
                }
            }),
            cx.subscribe_in(&name, window, |this: &mut CleisApp, _, ev, _, cx| {
                if let InputEvent::PressEnter { .. } = ev {
                    this.subscribe_ok(cx);
                }
            }),
        ];
        if let Some(s) = self.session() {
            s.agenda.subscribe = Some(SubscribeForm {
                url,
                name,
                colour: Colour::Teal,
                own: None,
                every: 60,
                error: None,
                for_org: None,
                groups: None,
                _subs: subs,
            });
        }
        cx.notify();
    }

    /// Mockup 59h: Subscribe for everyone, from the organization's Calendar page.
    pub fn open_org_subscribe(&mut self, org: String, window: &mut Window, cx: &mut Context<Self>) {
        // Its groups as they are now.
        if let Some(s) = self.session() {
            super::agenda_org::reload(s);
        }
        self.open_subscribe(window, cx);
        if let Some(f) = self.session().and_then(|s| s.agenda.subscribe.as_mut()) {
            f.for_org = Some(org);
        }
        cx.notify();
    }

    /// The dialog's Subscribe: the address checked, the calendar added and read at once.
    pub fn subscribe_ok(&mut self, cx: &mut Context<Self>) {
        if self
            .session()
            .and_then(|s| s.agenda.subscribe.as_ref())
            .is_some_and(|f| f.for_org.is_some())
        {
            self.org_subscribe_ok(cx);
            return;
        }
        let Some(s) = self.session() else { return };
        let Some(f) = s.agenda.subscribe.as_mut() else {
            return;
        };
        let url = f.url.read(cx).value().trim().to_string();
        let name = f.name.read(cx).value().trim().to_string();
        let url = match cleis_core::ics::link_address(&url) {
            Ok(u) => u,
            Err(e) => {
                f.error = Some(crate::i18n::tr_dynamic(e).into());
                cx.notify();
                return;
            }
        };
        if s.prefs
            .calendar
            .outside
            .iter()
            .any(|c| matches!(&c.source, Source::Link { url: u } if *u == url))
        {
            f.error = Some(tr("Already subscribed").into());
            cx.notify();
            return;
        }
        let cal = OutsideCal {
            key: format!("ics:{}", uuid::Uuid::new_v4().simple()),
            name: if name.is_empty() {
                cleis_core::ics::name_from_url(&url)
            } else {
                name
            },
            source: Source::Link { url },
            colour: f.colour,
            own: f.own.clone(),
            shown: true,
            used: true,
            every: f.every,
            read: None,
            error: None,
            rename: None,
            org: None,
            tasks: false,
            mine: false,
            share: None,
            keep: false,
        };
        let key = cal.key.clone();
        s.agenda.subscribe = None;
        self.calendar_prefs_with(move |p| p.outside.push(cal), cx);
        crate::outlook::read_link(self, &key, cx);
    }

    /// Read again now: the accounts' calendars, or the links.
    pub fn read_outside_now(&mut self, accounts: bool, cx: &mut Context<Self>) {
        let keys: Vec<String> = self
            .session()
            .map(|s| {
                s.prefs
                    .calendar
                    .outside
                    .iter()
                    .filter(|c| c.is_account() == accounts)
                    .map(|c| c.key.clone())
                    .collect()
            })
            .unwrap_or_default();
        if accounts {
            crate::outlook::read_accounts(self, cx);
        } else {
            for k in keys {
                crate::outlook::read_link(self, &k, cx);
            }
        }
    }

    /// Connect an account; `hint`: the address offered to the sign-in.
    pub fn connect_account(&mut self, p: Provider, hint: &str, cx: &mut Context<Self>) {
        crate::outlook::connect(self, p, hint, cx);
    }

    pub fn answer_outside(
        &mut self,
        id: cleis_core::EventId,
        answer: &str,
        cx: &mut Context<Self>,
    ) {
        crate::outlook::answer(self, id, answer, cx);
    }

    pub fn open_link(&mut self, url: &str, cx: &mut Context<Self>) {
        cx.open_url(url);
    }

    pub fn toggle_publish(&mut self, cx: &mut Context<Self>) {
        self.calendar_prefs_with(
            |p| {
                p.publish.on = !p.publish.on;
                if p.publish.on && p.publish.token.is_empty() {
                    p.publish.token = cleis_core::ics::new_token();
                }
            },
            cx,
        );
        // Turned on: served by this organization from now on, whichever is shown.
        let key = self
            .session()
            .and_then(|s| publish_server(s))
            .map(|(k, _, _)| k);
        if let Some(k) = key {
            self.calendar_prefs_with(move |p| p.publish.org = k, cx);
        }
        crate::outlook::publish(self, cx);
    }

    pub fn new_publish_link(&mut self, cx: &mut Context<Self>) {
        self.calendar_prefs_with(|p| p.publish.token = cleis_core::ics::new_token(), cx);
        if let Some(s) = self.session() {
            s.toast = Some(tr("New link: the old one no longer works").into());
        }
        crate::outlook::publish(self, cx);
    }

    /// My calendar written to an `.ics` file, for Outlook, Google or Apple to import once.
    pub fn export_ics(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let text = crate::outlook::my_calendar_ics(s, Details::Everything);
        let dir = directories::UserDirs::new()
            .and_then(|u| u.document_dir().map(std::path::Path::to_path_buf))
            .unwrap_or_else(std::env::temp_dir);
        let rx = cx.prompt_for_new_path(&dir, Some("Cleis.ics"));
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(path))) = rx.await {
                let r = std::fs::write(&path, text.as_bytes());
                this.update(cx, |this, cx| {
                    if let Some(s) = this.session() {
                        s.toast = Some(match r {
                            Ok(()) => tr("Exported").into(),
                            Err(e) => crate::trf!("Not saved: {}", e).into(),
                        });
                    }
                    cx.notify();
                })
                .ok();
            }
        })
        .detach();
    }
}

/// The form's Calendar row (an event): my calendar or a calendar of an account one can write to,
/// and a meeting (Teams for a work or school Microsoft account, Meet for Google). An event
/// already in an account stays in its calendar.
/// Mockup 74f: the colour of a calendar of the sidebar (a person's, an account's), by
/// right-click.
pub fn colour_menu(s: &Session, t: &Tokens, cx: &mut Context<CleisApp>) -> Div {
    let Some(c) = s
        .agenda
        .ctx_cal
        .as_ref()
        .and_then(|k| s.prefs.calendar.outside.iter().find(|c| &c.key == k))
    else {
        return div();
    };
    let key = c.key.clone();
    menu_box(t)
        .relative()
        .p(px(8.))
        .flex()
        .flex_col()
        .gap(px(6.))
        .child(
            div()
                .text_size(TEXT_XS)
                .text_color(t.text_faint)
                .truncate()
                .child(c.label().to_owned()),
        )
        .child(palette(
            "cx-col",
            (c.colour, c.own.as_deref()),
            WheelFor::Calendar(c.key.clone()),
            s,
            t,
            move |this, colour, own, cx| {
                this.set_outside_colour(&key, colour, own, cx);
                if let Some(s) = this.session() {
                    s.ctx = None;
                }
            },
            cx,
        ))
}

/// Mockup 74c: an account written to or read only, in one click from the Calendar's sidebar.
fn write_toggle(
    s: &Session,
    t: &Tokens,
    c: &OutsideCal,
    cx: &mut Context<CleisApp>,
) -> Option<impl IntoElement> {
    use super::accounts::{Mode, mode, set_mode};
    let pv = c.provider()?;
    let acc = c.account()?.to_owned();
    let now = mode(&s.prefs.calendar, pv, &acc);
    let on = now == Mode::Write;
    Some(
        icon_button(
            SharedString::from(format!("cal-acc-write-{acc}")),
            t,
            if on { "pen" } else { "lock" },
            true,
        )
        .tooltip(tip(if on {
            tr("Read and write: events made in Cleis go there too. Click for read only")
        } else {
            tr("Read only. Click to allow writing")
        }))
        .on_click(cx.listener(move |this, _, _, cx| {
            let a = acc.clone();
            let m = if on { Mode::Read } else { Mode::Write };
            this.calendar_prefs_with(move |p| set_mode(p, pv, &a, m), cx);
            if !this.demo {
                crate::outlook::read_accounts(this, cx);
            }
        }))
        .test_support(),
    )
}

/// Mockup 74j: a task's foot names the calendar Write tasks writes it to, if any.
pub fn form_task_calendar(s: &Session, t: &Tokens) -> Option<Div> {
    let key = crate::outlook::tasks_calendar(s)?;
    let c = s.prefs.calendar.outside.iter().find(|c| c.key == key)?;
    Some(
        div().child(
        div()
            .id("form-task-cal")
            .flex()
            .items_center()
            .gap(px(6.))
            .text_size(TEXT_SM)
            .text_color(t.text_muted)
            .child(dot(t, cal_hue(t, c)))
            .child(crate::trf!("Also in {}", c.label()))
            .tooltip(tip(tr(
                "Write tasks is on for this account: the task is written there too, as an event at its time",
            )))
            .test_support(),
        ),
    )
}

pub fn form_calendar(
    s: &Session,
    f: &super::agenda::WorkForm,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> Option<Div> {
    let p = &s.prefs.calendar;
    let writable: Vec<&OutsideCal> = p.outside.iter().filter(|c| c.writable()).collect();
    if writable.is_empty() && f.outside.is_none() {
        return None;
    }
    let fixed = f
        .event
        .as_ref()
        .is_some_and(|e| e.outside.as_ref().is_some_and(|r| !r.id.is_empty()));
    let current = f
        .outside
        .as_ref()
        .and_then(|k| p.outside.iter().find(|c| &c.key == k));
    let label = current
        .map(|c| format!("{} › {}", tr(kind_label(c)), c.label()))
        .unwrap_or_else(|| tr("My calendar").to_owned());
    let colour = current.and_then(|c| cal_hue(t, c));
    let meeting = current.filter(|c| c.meetings()).and_then(|c| c.provider());
    let open = s.agenda.out_menu == Some(OutMenu::FormCalendar);
    let mut m = menu_box(t).relative().w(px(260.));
    let mut choices: Vec<(Option<String>, String, Option<Hsla>)> =
        vec![(None, tr("My calendar").to_owned(), None)];
    choices.extend(writable.iter().map(|c| {
        (
            Some(c.key.clone()),
            format!("{} › {}", tr(kind_label(c)), c.label()),
            cal_hue(t, c),
        )
    }));
    for (i, (key, name, col)) in choices.into_iter().enumerate() {
        let on = f.outside == key;
        m = m.child(
            menu_item(
                format!("form-cal-{i}"),
                t,
                on.then_some("check"),
                name,
                false,
            )
            .when(!on, |d| d.pl(px(30.)))
            .child(div().flex_1())
            .when(col.is_some(), |d| d.child(dot(t, col)))
            .on_click(cx.listener(move |this, _, _, cx| {
                let key = key.clone();
                if let Some(f) = this.session().and_then(|s| s.agenda.form.as_mut()) {
                    f.outside = key;
                    f.teams = false;
                }
                this.out_menu(None, cx);
            }))
            .test_support(),
        );
    }
    let picker = div()
        .relative()
        .child(
            button("form-calendar", t, BtnKind::Default, false)
                .when(colour.is_some(), |d| d.child(dot(t, colour)))
                .child(label)
                .when(!fixed, |d| d.child(icon("chevron", 12., t.text_muted)))
                .when(fixed, |d| {
                    d.opacity(0.7).tooltip(tip(tr(
                        "An event already in an account stays in its calendar",
                    )))
                })
                .when(!fixed, |d| {
                    d.on_click(cx.listener(|this, _, _, cx| {
                        cx.stop_propagation();
                        this.out_menu(Some(OutMenu::FormCalendar), cx)
                    }))
                })
                .test_support(),
        )
        .when(open && !fixed, |d| {
            d.child(popup_below_left(menu_in("form-cal-menu", m), CONTROL_MD))
        });
    Some(
        div()
            .flex()
            .items_center()
            .gap(px(12.))
            .child(picker)
            .when_some(meeting, |d, pv| {
                d.child(
                    div()
                        .id("form-teams-row")
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(
                            switch("form-teams", t, f.teams)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    if let Some(f) =
                                        this.session().and_then(|s| s.agenda.form.as_mut())
                                    {
                                        f.teams = !f.teams;
                                    }
                                    cx.notify();
                                }))
                                .test_support(),
                        )
                        .child(icon("video", 14., t.text_muted))
                        .child(tr(pv.meeting()))
                        .tooltip(tip(match pv {
                            Provider::Microsoft => tr("Outlook adds the link to join"),
                            Provider::Google => tr("Google adds the Meet link to join"),
                        })),
                )
            }),
    )
}

/// The organization's Calendar page in Settings (mockup 59h).
pub const ORG_CALENDAR: &str = "Organization calendar";

/// Everyone, or groups of the organization ticked.
fn for_whom(
    s: &Session,
    org: &str,
    groups: Option<&[cleis_core::GroupId]>,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> Div {
    let all: Vec<&cleis_core::work::Group> = s
        .agenda
        .groups
        .iter()
        .filter(|g| {
            g.space
                .and_then(|sp| s.org_of(sp))
                .is_some_and(|o| o.m.key() == org)
        })
        .collect();
    let has_groups = !all.is_empty();
    let seg = super::agenda::SegBox::new("sub-for").opt(
        super::agenda::seg_button("sub-for-all", t, "Everyone", groups.is_none())
            .on_click(cx.listener(|this, _, _, cx| {
                if let Some(f) = this.session().and_then(|s| s.agenda.subscribe.as_mut()) {
                    f.groups = None;
                }
                cx.notify();
            }))
            .test_support(),
        groups.is_none(),
    );
    let seg = if has_groups {
        seg.opt(
            super::agenda::seg_button("sub-for-groups", t, "Groups", groups.is_some())
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Some(f) = this.session().and_then(|s| s.agenda.subscribe.as_mut())
                        && f.groups.is_none()
                    {
                        f.groups = Some(vec![]);
                    }
                    cx.notify();
                }))
                .test_support(),
            groups.is_some(),
        )
    } else {
        seg
    }
    .build(t);
    let mut col = div()
        .flex()
        .flex_col()
        .gap(px(8.))
        .child(div().flex().child(seg));
    if let Some(on) = groups {
        for (i, g) in all.iter().enumerate() {
            let id = g.id;
            let ticked = on.contains(&id);
            col = col.child(
                div()
                    .id(SharedString::from(format!("sub-group-{i}")))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .cursor_pointer()
                    .child(crate::ui::tick_box(t, ticked))
                    .child(g.name.clone())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(Some(list)) = this
                            .session()
                            .and_then(|s| s.agenda.subscribe.as_mut())
                            .map(|f| f.groups.as_mut())
                        {
                            if let Some(p) = list.iter().position(|x| *x == id) {
                                list.remove(p);
                            } else {
                                list.push(id);
                            }
                        }
                        cx.notify();
                    }))
                    .test_support(),
            );
        }
    }
    col
}

pub fn org_calendar_page(s: &Session, t: &Tokens, cx: &mut Context<CleisApp>) -> Div {
    super::org_contacts::page(s, t, cx)
}

/// The organization's links for everyone (mockup 59h); under the mailbox's sign-in since
/// 13/12/2026 (user's request).
pub fn subscriptions_card(s: &Session, t: &Tokens, cx: &mut Context<CleisApp>) -> Div {
    let org = s.org.as_ref().map(|o| o.m.key()).unwrap_or_default();
    let subs: Vec<&cleis_core::work::OrgSub> = s
        .agenda
        .org_subs
        .iter()
        .filter(|o| {
            o.space
                .and_then(|sp| s.org_of(sp))
                .is_some_and(|x| x.m.key() == org)
        })
        .collect();
    let key = org.clone();
    let mut card = section(t).child(
        div()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(section_title(t, tr("Subscriptions for everyone")))
            .child(hint(
                "org-subs-info",
                t,
                "Links (.ics, webcal) shown in every member's Calendar, read only; members can hide one, not remove it",
            ))
            .child(div().flex_1())
            .child(
                button("org-sub-add", t, BtnKind::Default, true)
                    .child(icon("plus", 13., t.text_muted))
                    .child(tr("Subscribe to a link"))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.open_org_subscribe(key.clone(), window, cx)
                    }))
                    .test_support(),
            ),
    );
    if subs.is_empty() {
        card = card.child(
            div()
                .text_size(TEXT_SM)
                .text_color(t.text_muted)
                .child(tr("No subscription")),
        );
    }
    for (i, o) in subs.iter().enumerate() {
        let who = if o.groups.is_empty() {
            tr("Everyone").to_owned()
        } else {
            s.agenda
                .groups
                .iter()
                .filter(|g| o.groups.contains(&g.id))
                .map(|g| g.name.clone())
                .collect::<Vec<_>>()
                .join(", ")
        };
        let id = o.id.clone();
        card = card.child(
            row(t, false)
                .id(SharedString::from(format!("org-sub-{i}")))
                .child(dot(t, super::agenda::hue(t, o.colour)))
                .child(
                    div()
                        .w(px(210.))
                        .flex_none()
                        .truncate()
                        .font_weight(W_MEDIUM)
                        .child(o.name.clone()),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .font_family(FONT_MONO)
                        .text_size(TEXT_SM)
                        .text_color(t.text_muted)
                        .child(o.url.clone()),
                )
                .child(chip(
                    t,
                    if o.groups.is_empty() {
                        Tone::Neutral
                    } else {
                        Tone::Auto
                    },
                    who,
                    false,
                ))
                .child(
                    icon_button(
                        SharedString::from(format!("org-sub-remove-{i}")),
                        t,
                        "trash",
                        true,
                    )
                    .tooltip(tip(tr("Remove for everyone")))
                    .on_click(cx.listener(move |this, _, _, cx| this.remove_org_sub(&id, cx)))
                    .test_support(),
                )
                .test_support(),
        );
    }
    card
}

impl CleisApp {
    /// The link kept in the organization's calendar for everyone (or the groups ticked).
    pub fn org_subscribe_ok(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let Some(f) = s.agenda.subscribe.as_mut() else {
            return;
        };
        let url = f.url.read(cx).value().trim().to_string();
        let name = f.name.read(cx).value().trim().to_string();
        let url = match cleis_core::ics::link_address(&url) {
            Ok(u) => u,
            Err(e) => {
                f.error = Some(crate::i18n::tr_dynamic(e).into());
                cx.notify();
                return;
            }
        };
        let (org, colour, groups) = (
            f.for_org.clone().unwrap_or_default(),
            f.colour,
            f.groups.clone().unwrap_or_default(),
        );
        let Some(space) = self.ensure_calendar(&org, cx) else {
            if let Some(s) = self.session() {
                s.toast = Some(tr("No calendar in this organization yet").into());
            }
            cx.notify();
            return;
        };
        let Some(s) = self.session() else { return };
        let o = cleis_core::work::OrgSub {
            id: uuid::Uuid::new_v4().simple().to_string(),
            space: Some(space),
            name: if name.is_empty() {
                cleis_core::ics::name_from_url(&url)
            } else {
                name
            },
            url,
            colour,
            groups,
            updated: cleis_core::now(),
        };
        if let Err(e) = s.vault.put_org_sub(space, &o) {
            s.toast = Some(crate::trf!("Not saved: {}", e).into());
            cx.notify();
            return;
        }
        s.agenda.subscribe = None;
        super::agenda_org::reload(s);
        cx.notify();
    }

    pub fn remove_org_sub(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let _ = s.vault.purge_org_sub(id);
        super::agenda_org::reload(s);
        cx.notify();
    }
}
