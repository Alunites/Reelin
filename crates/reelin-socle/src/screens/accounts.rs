//! Settings › Accounts (lot 74, D-249, mockup 74a): every outside account on one page, each used
//! for what is ticked: Sync & backups (the vault kept in its storage, main place or a copy), its
//! Calendar (Off, Read, Read and write: where Cleis events go, Write tasks), its calendars, the
//! calendars other people share with it. Cleis never asks whether an account is work or personal.

use super::outside::{OutMenu, cal_row, provider_icon, read_text};
use crate::app::{CleisApp, Session};
use crate::i18n::tr;
use crate::remote::RemotePlace;
use crate::theme::*;
use crate::ui::*;
use cleis_core::outside::{OutsideCal, Provider};
use cleis_core::settings::CalendarPrefs;
use gpui_kit::TestSupportExt;
use gpui_kit::prelude::*;
use gpui_kit::{Context, Div, SharedString, div, px};

/// The page's id in Settings.
pub const PAGE: &str = "Accounts";

/// What kind of account a card is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Microsoft,
    Google,
    GitHub,
    Server,
}

impl Kind {
    fn icon(self) -> &'static str {
        match self {
            Kind::Microsoft => provider_icon(Provider::Microsoft),
            Kind::Google => provider_icon(Provider::Google),
            Kind::GitHub => "repo",
            Kind::Server => "server",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Kind::Microsoft => "Microsoft",
            Kind::Google => "Google",
            Kind::GitHub => "GitHub",
            Kind::Server => "Server",
        }
    }

    fn provider(self) -> Option<Provider> {
        match self {
            Kind::Microsoft => Some(Provider::Microsoft),
            Kind::Google => Some(Provider::Google),
            _ => None,
        }
    }
}

/// A place of the vault on an account: its role and where.
#[derive(Clone, Debug)]
pub struct Stored {
    /// `main`, or the copy's id (79c: turned off from the card).
    pub key: String,
    pub main: bool,
    pub label: String,
    pub partial: bool,
}

/// One card of the page.
#[derive(Clone, Debug)]
pub struct Card {
    pub kind: Kind,
    pub address: String,
    pub calendar: bool,
    pub stored: Vec<Stored>,
}

/// The account a remote place is kept in, if it is one (OneDrive, Google Drive, GitHub, a NAS
/// or an SSH server named by its host).
pub fn account_of(r: &RemotePlace) -> (Kind, String) {
    match r {
        RemotePlace::OneDrive { account, .. } => (Kind::Microsoft, account.clone()),
        RemotePlace::GoogleDrive { account, .. } => (Kind::Google, account.clone()),
        RemotePlace::GitHub { repo, .. } => (
            Kind::GitHub,
            repo.split('/').next().unwrap_or(repo).to_owned(),
        ),
        RemotePlace::WebDav { url, .. } => (
            Kind::Server,
            url.trim_start_matches("https://")
                .split('/')
                .next()
                .unwrap_or(url)
                .to_owned(),
        ),
        RemotePlace::Sftp { host, .. } => (Kind::Server, host.clone()),
    }
}

/// The cards: the calendar accounts and the accounts that keep the vault, one card per address.
pub fn cards(s: &Session) -> Vec<Card> {
    let mut out: Vec<Card> = vec![];
    let mut put = |kind: Kind, address: &str, f: &mut dyn FnMut(&mut Card)| {
        let at = out
            .iter()
            .position(|c| c.kind == kind && c.address.eq_ignore_ascii_case(address));
        let i = at.unwrap_or_else(|| {
            out.push(Card {
                kind,
                address: address.to_owned(),
                calendar: false,
                stored: vec![],
            });
            out.len() - 1
        });
        f(&mut out[i]);
    };
    for c in &s.prefs.calendar.outside {
        let (Some(p), Some(a)) = (c.provider(), c.account()) else {
            continue;
        };
        let kind = match p {
            Provider::Microsoft => Kind::Microsoft,
            Provider::Google => Kind::Google,
        };
        put(kind, a, &mut |card| card.calendar = true);
    }
    let sync = &s.sync;
    if let Some(r) = &sync.remote {
        let (kind, a) = account_of(r);
        let st = Stored {
            key: "main".into(),
            main: true,
            label: r.label(),
            partial: !sync.kept.left_names().is_empty(),
        };
        put(kind, &a, &mut |card| card.stored.push(st.clone()));
    }
    for c in &sync.copies {
        if let Some(r) = &c.remote {
            let (kind, a) = account_of(r);
            let st = Stored {
                key: c.id.clone(),
                main: false,
                label: r.label(),
                partial: !c.kept.left_names().is_empty(),
            };
            put(kind, &a, &mut |card| card.stored.push(st.clone()));
        }
    }
    out
}

/// How an account's calendars are used (mockup 74a): not at all, read, or read and written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Off,
    Read,
    Write,
}

fn of_account<'a>(p: &'a CalendarPrefs, pv: Provider, acc: &str) -> Vec<&'a OutsideCal> {
    p.outside
        .iter()
        .filter(|c| c.provider() == Some(pv) && c.account() == Some(acc))
        .collect()
}

pub fn mode(p: &CalendarPrefs, pv: Provider, acc: &str) -> Mode {
    let cals = of_account(p, pv, acc);
    if !cals.is_empty() && cals.iter().all(|c| !c.used) {
        Mode::Off
    } else if cals.iter().any(|c| c.mine) {
        Mode::Write
    } else {
        Mode::Read
    }
}

/// Sets an account's mode: Off takes its calendars out of Cleis (kept, ticked again by Read);
/// Read and write writes Cleis events to the calendar chosen before, the default one, or its
/// first that can be written (one click, mockup 74c).
pub fn set_mode(p: &mut CalendarPrefs, pv: Provider, acc: &str, m: Mode) {
    let first = {
        let writable: Vec<&OutsideCal> = of_account(p, pv, acc)
            .into_iter()
            .filter(|c| c.writable() && c.owner().is_none())
            .collect();
        writable
            .iter()
            .find(|c| c.mine)
            .or_else(|| {
                p.new_in
                    .as_ref()
                    .and_then(|k| writable.iter().find(|c| &c.key == k))
            })
            .or_else(|| writable.iter().find(|c| c.is_default()))
            .or(writable.first())
            .map(|c| c.key.clone())
    };
    // Write tasks is kept when the account stays written to.
    let tasks = p
        .outside
        .iter()
        .any(|c| c.provider() == Some(pv) && c.account() == Some(acc) && c.tasks);
    for c in p
        .outside
        .iter_mut()
        .filter(|c| c.provider() == Some(pv) && c.account() == Some(acc))
    {
        c.used = m != Mode::Off;
        let here = m == Mode::Write && first.as_deref() == Some(c.key.as_str());
        c.tasks = here && tasks;
        c.mine = here;
    }
}

/// The calendar of an account Cleis events are written to, with Write tasks kept.
fn set_target(p: &mut CalendarPrefs, pv: Provider, acc: &str, key: &str, tasks: Option<bool>) {
    let was = p
        .outside
        .iter()
        .any(|c| c.provider() == Some(pv) && c.account() == Some(acc) && c.mine && c.tasks);
    let tasks = tasks.unwrap_or(was);
    for c in p
        .outside
        .iter_mut()
        .filter(|c| c.provider() == Some(pv) && c.account() == Some(acc))
    {
        let here = c.key == key;
        c.mine = here;
        c.tasks = here && tasks;
    }
}

/// D-249: the people whose own calendar a member shows in Team (published, not Nobody): their
/// calendar shared with an account is not listed twice.
pub(crate) fn in_team(s: &Session) -> Vec<String> {
    let mut out = vec![];
    for o in s.all_orgs() {
        let Some(st) = o.state.as_ref() else { continue };
        for m in &st.members {
            let shows = s
                .agenda
                .mirrors
                .iter()
                .any(|x| x.member == m.id && x.share != cleis_core::work::Share::Nobody);
            if shows && m.email.contains('@') {
                out.push(m.email.to_lowercase());
            }
        }
    }
    out
}

fn use_row(
    t: &Tokens,
    id: String,
    ico: &str,
    label: &'static str,
    tip_text: Option<&'static str>,
) -> Div {
    row(t, false).child(
        div()
            .id(SharedString::from(id))
            .flex_1()
            .min_w_0()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(icon(ico, 14., t.text_muted))
            .child(tr(label))
            .when_some(tip_text, |d, x| d.tooltip(tip(tr(x))))
            .test_support(),
    )
}

fn faint(t: &Tokens, text: impl Into<SharedString>) -> Div {
    div()
        .min_w_0()
        .truncate()
        .text_size(TEXT_SM)
        .text_color(t.text_muted)
        .child(text.into())
}

/// The page.
pub fn page(s: &Session, t: &Tokens, cx: &mut Context<CleisApp>) -> Div {
    let p = &s.prefs.calendar;
    let open = s.agenda.out_menu == Some(OutMenu::Connect);
    let mine = s
        .org
        .as_ref()
        .and_then(|o| o.me())
        .map(|m| m.email.clone())
        .filter(|e| e.contains('@'))
        .unwrap_or_default();
    let mut m = menu_box(t).relative().w(px(280.));
    for (pv, label, key) in [
        (
            Provider::Microsoft,
            "Outlook or Microsoft 365",
            "set-connect-microsoft",
        ),
        (Provider::Google, "Google", "set-connect-google"),
    ] {
        let hint = mine.clone();
        m = m.child(
            menu_item(key, t, Some(provider_icon(pv)), tr(label), false)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.out_menu(None, cx);
                    this.connect_account(pv, &hint, cx)
                }))
                .test_support(),
        );
    }
    m = m.child(
        menu_item(
            "set-connect-place",
            t,
            Some("server"),
            tr("GitHub, a NAS, an SSH server…"),
            false,
        )
        .tooltip(tip(tr("Kept in Sync & backups")))
        .on_click(cx.listener(|this, _, _, cx| {
            this.out_menu(None, cx);
            this.go_to_page("Sync & backups", cx)
        }))
        .test_support(),
    );
    let head = div()
        .flex()
        .items_center()
        .gap(px(12.))
        .min_h(px(32.))
        .child(crate::ui::page_heading("Accounts").flex_1())
        .child(hint(
            "accounts-info",
            t,
            tr(
                "Microsoft, Google, GitHub, a NAS: one sign-in each, used for what is ticked. Work or personal makes no difference. Kept encrypted in the vault: your other computers use them too.",
            ),
        ))
        .child(
            div()
                .relative()
                .child(
                    button("set-outlook-add", t, BtnKind::Default, true)
                        .child(icon("plus", 13., t.text_muted))
                        .child(tr("Add an account"))
                        .child(icon("chevron", 12., t.text_muted))
                        .on_click(cx.listener(|this, _, _, cx| {
                            cx.stop_propagation();
                            this.out_menu(Some(OutMenu::Connect), cx)
                        }))
                        .test_support(),
                )
                .when(open, |d| {
                    d.child(popup_below(menu_in("set-connect-menu", m), CONTROL_SM))
                }),
        );
    let mut page = div().flex().flex_col().gap(px(16.)).child(head);
    let list = cards(s);
    if list.is_empty() {
        page = page.child(
            section(t).child(
                div()
                    .text_size(TEXT_SM)
                    .text_color(t.text_muted)
                    .child(tr("No account yet")),
            ),
        );
    }
    let team = in_team(s);
    for (ai, card) in list.iter().enumerate() {
        page = page.child(card_view(s, t, p, ai, card, &team, cx));
    }
    page
}

impl CleisApp {
    /// D-250: the vault kept in an account's storage (OneDrive's or Google Drive's app folder)
    /// with the renewal token its calendars use: no new sign-in. An account signed in before
    /// 0.4.5 lacks the files' right: its renewal fails and Sync & backups says so.
    /// Mockup 79c (D-261): "Sync my Private Data" turned off: a copy kept here is
    /// disconnected; the main place asks first (nothing is erased there).
    pub fn stop_sync_here(&mut self, keys: Vec<String>, cx: &mut Context<Self>) {
        let main = keys.iter().any(|k| k == "main");
        for k in keys.iter().filter(|k| *k != "main") {
            self.disconnect_copy(k, cx);
        }
        if main {
            self.ask_action(crate::app::ConfirmAction::StopMainSync, cx);
        }
        cx.notify();
    }

    pub fn vault_to_account(&mut self, p: Provider, account: &str, cx: &mut Context<Self>) {
        let Some(acc) = self
            .session()
            .and_then(|s| crate::outlook::kept_account(s, p, account))
        else {
            return;
        };
        let c = match p {
            Provider::Microsoft => crate::cloud::Cloud::Microsoft,
            Provider::Google => crate::cloud::Cloud::Google,
        };
        let e = self.cloud_hosts.of(c).clone();
        let place = super::cloud::place_of(c, &e.api, account, None);
        // A token for the files first (the calendars' renewal token, asked for them).
        let task =
            cx.background_spawn(async move { crate::cloud::refresh(c, &e, &acc.refresh, false) });
        cx.spawn(async move |this, cx| {
            let r = task.await;
            this.update(cx, |app, cx| match r {
                Ok(g) => {
                    let secret = crate::remote::Secret {
                        token: g.token,
                        key: String::new(),
                        refresh: g.refresh,
                        expires: g.expires,
                    };
                    app.connect_remote(place, secret, cx)
                }
                Err(e) => app.toast_for(
                    crate::trf!(
                        "Sign in to this account again to keep the vault there: {}",
                        e
                    ),
                    8,
                    cx,
                ),
            })
            .ok();
        })
        .detach();
    }
}

/// Mockup 74b: after the browser sign-in, what the account is used for, the same rows as its
/// card in Settings › Accounts.
pub fn use_for_dialog(s: &Session, t: &Tokens, cx: &mut Context<CleisApp>) -> Option<Div> {
    let (pv, acc) = s.agenda.use_for.clone()?;
    let kind = match pv {
        Provider::Microsoft => Kind::Microsoft,
        Provider::Google => Kind::Google,
    };
    let card = cards(s)
        .into_iter()
        .find(|c| c.kind == kind && c.address.eq_ignore_ascii_case(&acc))?;
    let body = dialog_box(t)
        .id("use-for")
        .w(px(640.))
        .flex()
        .flex_col()
        .gap(px(8.))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(
                    div()
                        .flex_1()
                        .text_size(TEXT_LG)
                        .font_weight(W_MEDIUM)
                        .child(tr("Use it for")),
                )
                .child(chip(t, Tone::Ok, tr("Signed in"), true)),
        )
        .child(card_view(
            s,
            t,
            &s.prefs.calendar,
            USE_FOR,
            &card,
            &in_team(s),
            cx,
        ))
        .child(
            div().flex().justify_end().child(
                button("use-for-done", t, BtnKind::Primary, false)
                    .child(tr("Done"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(s) = this.session() {
                            s.agenda.use_for = None;
                        }
                        cx.notify();
                    }))
                    .test_support(),
            ),
        );
    Some(scrim(t).child(body.test_support()))
}

/// The card's rank in "Use it for" (its ids apart from the page's).
pub const USE_FOR: usize = 900;

fn card_view(
    s: &Session,
    t: &Tokens,
    p: &CalendarPrefs,
    ai: usize,
    card: &Card,
    team: &[String],
    cx: &mut Context<CleisApp>,
) -> Div {
    let pv = card.kind.provider();
    let acc = card.address.clone();
    let cals: Vec<&OutsideCal> = match pv {
        Some(pv) if card.calendar => of_account(p, pv, &acc),
        _ => vec![],
    };
    let read = cals.first().map(|c| read_text(c)).unwrap_or_default();
    let sub = if read.is_empty() {
        tr(card.kind.label()).to_owned()
    } else {
        format!("{} · {read}", tr(card.kind.label()))
    };
    let mut head = row(t, true)
        .pb(px(8.))
        .child(icon(card.kind.icon(), 16., t.text_muted))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(
                    div()
                        .truncate()
                        .font_weight(W_MEDIUM)
                        .child(card.address.clone()),
                )
                .child(faint(t, sub)),
        );
    if let (Some(pv), true) = (pv, card.calendar) {
        let a = acc.clone();
        head = head
            .child(
                icon_button(
                    SharedString::from(format!("set-outlook-sync-{ai}")),
                    t,
                    "refresh",
                    true,
                )
                .tooltip(tip(tr("Read again now")))
                .on_click(cx.listener(|this, _, _, cx| this.read_outside_now(true, cx)))
                .test_support(),
            )
            .child(
                button(
                    SharedString::from(format!("set-outlook-off-{ai}")),
                    t,
                    BtnKind::Default,
                    true,
                )
                .child(tr("Disconnect"))
                .tooltip(tip(tr(
                    "Its calendars and the calendars shared with it leave Cleis, on every computer of the vault",
                )))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(s) = this.session() {
                        s.agenda.disconnect = Some((pv, a.clone()));
                    }
                    this.ask_action(crate::app::ConfirmAction::DisconnectAccount, cx)
                }))
                .test_support(),
            );
    }
    let mut sec = section(t).child(head);
    // Mockup 79c (D-261): one switch, "Sync my Private Data": the vault kept in this account
    // (the main place when there is none, a copy otherwise); its detail stays in Sync & backups.
    let on = !card.stored.is_empty();
    let stored = card
        .stored
        .iter()
        .map(|x| {
            let role = if x.main { tr("main place") } else { tr("copy") };
            if x.partial {
                format!("{role} · {}", tr("partial"))
            } else {
                role.to_owned()
            }
        })
        .collect::<Vec<_>>()
        .join(", ");
    let keys: Vec<String> = card.stored.iter().map(|x| x.key.clone()).collect();
    let (a, pv2) = (acc.clone(), pv);
    let can_use = card.calendar && pv.is_some();
    sec = sec.child(
        use_row(
            t,
            format!("acc-sync-{ai}"),
            "sync",
            "Sync my Private Data",
            Some(
                "Your vault (passwords, contacts, Library, Cleis calendar) kept in this account, encrypted: the main place, or a copy when another place is the main one. Places and backups: Settings › Sync & backups",
            ),
        )
        .when(on, |d| d.child(faint(t, stored)))
        .child(
            crate::ui::switch(SharedString::from(format!("acc-sync-switch-{ai}")), t, on)
                .on_click(cx.listener(move |this, _, _, cx| {
                    if on {
                        this.stop_sync_here(keys.clone(), cx);
                    } else if can_use && let Some(p) = pv2 {
                        this.vault_to_account(p, &a, cx);
                    } else {
                        // An account that cannot keep it from here (a server, GitHub, a
                        // Microsoft or Google account without its calendar's sign-in).
                        if let Some(s) = this.session() {
                            s.agenda.use_for = None;
                            s.tab = crate::app::Tab::Settings;
                        }
                        this.go_to_page("Sync & backups", cx)
                    }
                }))
                .test_support(),
        ),
    );
    let Some(pv) = pv else {
        return sec;
    };
    if !card.calendar {
        let a = acc.clone();
        return sec.child(
            use_row(t, format!("acc-cal-{ai}"), "calendar", "Calendar", None).child(
                button(
                    SharedString::from(format!("acc-cal-connect-{ai}")),
                    t,
                    BtnKind::Default,
                    true,
                )
                .child(tr("Connect"))
                .tooltip(tip(tr("Signs in again, asking for its calendars too")))
                .on_click(cx.listener(move |this, _, _, cx| this.connect_account(pv, &a, cx)))
                .test_support(),
            ),
        );
    }
    // Calendar: Off, Read, Read and write (mockups 74a, 74c).
    let now = mode(p, pv, &acc);
    let mut seg = super::agenda::SegBox::new(&format!("set-acc-write-{ai}"));
    for (m, label, id) in [
        (Mode::Off, "Off", "set-acc-off"),
        (Mode::Read, "Read", "set-acc-ro"),
        (Mode::Write, "Read and write", "set-acc-rw"),
    ] {
        let a = acc.clone();
        seg = seg.opt(
            super::agenda::seg_button(id, t, label, now == m)
                .on_click(cx.listener(move |this, _, _, cx| {
                    let a = a.clone();
                    this.calendar_prefs_with(move |p| set_mode(p, pv, &a, m), cx);
                    if !this.demo {
                        crate::outlook::read_accounts(this, cx);
                    }
                }))
                .test_support(),
            now == m,
        );
    }
    sec = sec.child(
        use_row(
            t,
            format!("set-acc-write-label-{ai}"),
            "calendar",
            "Calendar",
            Some(
                "Read and write: the events made in Cleis written to the calendar chosen, kept up to date there",
            ),
        )
        .child(
            div()
                .id(SharedString::from(format!("set-acc-seg-{ai}")))
                .flex()
                .child(seg.build(t))
                .test_support(),
        ),
    );
    let own: Vec<&OutsideCal> = cals
        .iter()
        .copied()
        .filter(|c| c.owner().is_none())
        .collect();
    if now == Mode::Write {
        let writable: Vec<&OutsideCal> = own.iter().copied().filter(|c| c.writable()).collect();
        if let Some(target) = writable.iter().find(|c| c.mine).copied() {
            let menu_key = acc.clone();
            let open = s.agenda.out_menu == Some(OutMenu::Mine(menu_key.clone()));
            let mut m = menu_box(t).relative().w(px(240.));
            for (i, w) in writable.iter().enumerate() {
                let here = w.key == target.key;
                let (a, k) = (acc.clone(), w.key.clone());
                m = m.child(
                    menu_item(
                        format!("set-acc-cal-{ai}-{i}"),
                        t,
                        here.then_some("check"),
                        w.label().to_owned(),
                        false,
                    )
                    .when(!here, |d| d.pl(px(30.)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let (a, k) = (a.clone(), k.clone());
                        this.calendar_prefs_with(move |p| set_target(p, pv, &a, &k, None), cx);
                        this.out_menu(None, cx);
                        if !this.demo {
                            crate::outlook::read_accounts(this, cx);
                        }
                    }))
                    .test_support(),
                );
            }
            sec = sec.child(
                row(t, false)
                    .pl(px(22.))
                    .child(
                        div()
                            .id(SharedString::from(format!("set-acc-target-label-{ai}")))
                            .flex_1()
                            .text_color(t.text_muted)
                            .child(tr("New events go to"))
                            .tooltip(tip(tr(
                                "The events made in Cleis; changed for one event at the foot of its form",
                            ))),
                    )
                    .child(
                        div()
                            .relative()
                            .child(
                                button(
                                    SharedString::from(format!("set-acc-cal-{ai}")),
                                    t,
                                    BtnKind::Default,
                                    false,
                                )
                                .child(dot_of(s, t, target))
                                .child(target.label().to_owned())
                                .child(icon("chevron", 12., t.text_muted))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.out_menu(Some(OutMenu::Mine(menu_key.clone())), cx)
                                }))
                                .test_support(),
                            )
                            .when(open, |d| {
                                d.child(popup_below(menu_in("set-acc-cal-menu", m), CONTROL_MD))
                            }),
                    ),
            );
            let tasks = target.tasks;
            let (a, k) = (acc.clone(), target.key.clone());
            sec = sec.child(
                row(t, false)
                    .pl(px(22.))
                    .child(
                        div()
                            .id(SharedString::from(format!("set-acc-tasks-label-{ai}")))
                            .flex_1()
                            .text_color(t.text_muted)
                            .child(tr("Write tasks"))
                            .tooltip(tip(tr(
                                "My tasks with a day written there too, as events at their time (✓ when done); those already made included",
                            ))),
                    )
                    .child(
                        switch(SharedString::from(format!("set-acc-tasks-{ai}")), t, tasks)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let (a, k) = (a.clone(), k.clone());
                                this.calendar_prefs_with(
                                    move |p| set_target(p, pv, &a, &k, Some(!tasks)),
                                    cx,
                                );
                                if !this.demo {
                                    crate::outlook::read_accounts(this, cx);
                                }
                            }))
                            .test_support(),
                    ),
            );
        }
    }
    // D-250, "Copy into Cleis calendar": its events stay in My calendar if it is disconnected.
    if now != Mode::Off {
        let keep = cals.iter().any(|c| c.keep);
        let a = acc.clone();
        sec = sec.child(
            row(t, false)
                .pl(px(22.))
                .child(
                    div()
                        .id(SharedString::from(format!("acc-keep-label-{ai}")))
                        .flex_1()
                        .text_color(t.text_muted)
                        .child(tr("Copy into Cleis calendar"))
                        .tooltip(tip(tr(
                            "Its events are kept in your vault, so every computer of it shows them; they stay in My calendar if the account is disconnected",
                        ))),
                )
                .child(
                    switch(SharedString::from(format!("acc-keep-{ai}")), t, keep)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let a = a.clone();
                            this.calendar_prefs_with(
                                move |p| {
                                    for c in p.outside.iter_mut().filter(|c| {
                                        c.provider() == Some(pv) && c.account() == Some(a.as_str())
                                    }) {
                                        c.keep = !keep;
                                    }
                                },
                                cx,
                            );
                        }))
                        .test_support(),
                ),
        );
    }
    // Its own calendars.
    if now != Mode::Off {
        for c in &own {
            sec = sec.child(cal_row(s, t, c, cx).pl(px(22.)));
        }
    }
    // D-249 (mockup 74e): the calendars other people share with this account; one of a member
    // whose own calendar Team shows is not listed twice.
    let shared: Vec<&OutsideCal> = cals
        .iter()
        .copied()
        .filter(|c| {
            c.owner()
                .is_some_and(|o| !team.iter().any(|m| m.eq_ignore_ascii_case(o)))
        })
        .collect();
    if now != Mode::Off && !shared.is_empty() {
        sec = sec.child(
            use_row(
                t,
                format!("acc-people-{ai}"),
                "users",
                "Contacts' calendars",
                Some(
                    "Calendars other people share with this account in Outlook or Google; shown in the Calendar under it, never shared with your organization",
                ),
            )
            .child(faint(
                t,
                crate::i18n::plural(shared.len(), "{} person", "{} people"),
            )),
        );
        for c in shared {
            let key = c.key.clone();
            let on = c.shown;
            sec = sec.child(
                row(t, false)
                    .pl(px(22.))
                    .child(dot_of(s, t, c))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(c.label().to_owned()),
                    )
                    .child(faint(t, c.owner().unwrap_or_default().to_owned()))
                    .child(
                        switch(SharedString::from(format!("acc-person-{}", c.key)), t, on)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let key = key.clone();
                                this.calendar_prefs_with(
                                    move |p| {
                                        if let Some(c) = p.outside.iter_mut().find(|c| c.key == key)
                                        {
                                            c.shown = !on;
                                        }
                                    },
                                    cx,
                                );
                            }))
                            .test_support(),
                    ),
            );
        }
    }
    sec
}

fn dot_of(s: &Session, t: &Tokens, c: &OutsideCal) -> Div {
    let hue = super::outside::cal_hue(t, c).unwrap_or(t.text_muted);
    let _ = s;
    crate::ui::colour_mark(hue)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cal(id: &str, edit: bool, default: bool, owner: Option<&str>) -> OutsideCal {
        serde_json::from_value(serde_json::json!({
            "key": format!("ms:lea@example-studio.com:{id}"),
            "source": {
                "from": "outlook", "account": "lea@example-studio.com", "calendar": id,
                "can_edit": edit, "default": default, "owner": owner,
            },
            "name": id,
            "colour": "blue",
        }))
        .unwrap()
    }

    /// Mockups 74a, 74c: Off, Read, Read and write in one click; written to the default
    /// calendar, never to another person's.
    #[test]
    fn modes_of_an_account() {
        let mut p = CalendarPrefs {
            outside: vec![
                cal("nadia", true, false, Some("nadia.petit@example-studio.com")),
                cal("work", true, true, None),
                cal("holidays", false, false, None),
            ],
            ..Default::default()
        };
        let acc = "lea@example-studio.com";
        let pv = Provider::Microsoft;
        assert_eq!(mode(&p, pv, acc), Mode::Read);
        set_mode(&mut p, pv, acc, Mode::Write);
        assert_eq!(mode(&p, pv, acc), Mode::Write);
        let mine: Vec<_> = p
            .outside
            .iter()
            .filter(|c| c.mine)
            .map(|c| c.name.clone())
            .collect();
        assert_eq!(mine, ["work"]);
        set_target(
            &mut p,
            pv,
            acc,
            "ms:lea@example-studio.com:work",
            Some(true),
        );
        assert!(p.outside.iter().any(|c| c.mine && c.tasks));
        set_mode(&mut p, pv, acc, Mode::Off);
        assert_eq!(mode(&p, pv, acc), Mode::Off);
        assert!(p.outside.iter().all(|c| !c.used && !c.mine && !c.tasks));
        set_mode(&mut p, pv, acc, Mode::Read);
        assert_eq!(mode(&p, pv, acc), Mode::Read);
        assert!(p.outside.iter().all(|c| c.used && !c.mine));
    }
}
