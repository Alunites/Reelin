//! Calendars of an account (Outlook by Microsoft Graph, D-163; Google Calendar, D-165) and `.ics`
//! links kept in step with the calendar, and my calendar published as a link. The network runs in
//! the background; the vault is changed on the interface's thread when the answers come.
//!
//! An account: its calendars are read whole over a window of days (Graph's delta only follows
//! the primary calendar; Google's sync token cannot be bounded by dates), every five minutes and
//! on demand; a change made in Cleis to one of their events is sent first (created, changed,
//! deleted, answered), then the calendar read again.
//! An event read from outside has an id made from its calendar and its id there (UUID v5), so
//! two computers reading the same event make the same event, and their vaults merge it.

use crate::app::{CleisApp, Session};
use crate::cloud::{self, Cloud};
use crate::i18n::tr;
use cleis_core::EventId;
use cleis_core::ics::{self, Instance};
use cleis_core::outside::{Details, OutsideCal, OutsideRef, Provider, Source};
use cleis_core::work::{Colour, Event};
use gpui_kit::Context;
use gpui_kit::prelude::*;
use serde::{Deserialize, Serialize};

/// What Cleis asks Microsoft for to keep Outlook's calendars.
pub const SCOPES: &str = "openid profile email offline_access User.Read Calendars.ReadWrite";
/// What Cleis asks Google for: the list of calendars, and their events read and written (both
/// "sensitive" scopes: declared on the consent screen and verified by Google).
pub const GOOGLE_SCOPES: &str = "openid email https://www.googleapis.com/auth/calendar.calendarlist.readonly https://www.googleapis.com/auth/calendar.events";
/// Seconds between two readings of an account.
pub const OUTLOOK_EVERY: i64 = 300;
/// The days read around today (a month back, a year ahead).
const BACK: i64 = 31;
const AHEAD: i64 = 366;

/// An account, kept sealed in the vault (`outlook:<address>`, `gcal:<address>`).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Account {
    #[serde(default)]
    pub provider: Provider,
    pub account: String,
    pub refresh: String,
    /// Graph's address, or Google's (`https://www.googleapis.com`; stand-ins in the tests).
    pub api: String,
}

fn setting_key(p: Provider, account: &str) -> String {
    match p {
        Provider::Microsoft => format!("outlook:{account}"),
        Provider::Google => format!("gcal:{account}"),
    }
}

fn cloud_of(p: Provider) -> Cloud {
    match p {
        Provider::Microsoft => Cloud::Microsoft,
        Provider::Google => Cloud::Google,
    }
}

/// The Calendar API under Google's address.
fn gcal(api: &str) -> String {
    format!("{}/calendar/v3", api.trim_end_matches('/'))
}

/// A part of a Google address (calendar ids hold `@` and `#`).
fn seg(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// The id of an event read from outside: the same on every computer.
pub fn event_id(calendar: &str, id: &str) -> EventId {
    EventId(uuid::Uuid::new_v5(
        &uuid::Uuid::NAMESPACE_URL,
        format!("cleis-outside:{calendar}:{id}").as_bytes(),
    ))
}

/// What an event shows, to see whether Cleis changed it since it was read.
pub fn fingerprint(e: &Event) -> String {
    // 07/12/2026: "private" counts too, added only when set (the fingerprints of the events
    // already sent stay the same).
    let h = seamline_crypto::sha256(
        format!(
            "{}\u{1}{}\u{1}{}\u{1}{}\u{1}{:?}\u{1}{:?}{}",
            e.title,
            e.notes,
            e.day,
            e.end_day,
            e.start,
            e.end,
            if e.private { "\u{1}private" } else { "" }
        )
        // Mockup 81c-A: a place typed on its card, added only when set (as "private").
        .chars()
        .chain(
            if e.place.is_empty() {
                String::new()
            } else {
                format!("\u{1}place {}", e.place)
            }
            .chars(),
        )
        .collect::<String>()
        .as_bytes(),
    );
    data_encoding::HEXLOWER.encode(&h[..8])
}

/// Mockup 66e: the calendar my tasks are written to — the default one for new events when
/// its Tasks box is ticked, else the first ticked.
pub fn tasks_calendar(s: &Session) -> Option<String> {
    let p = &s.prefs.calendar;
    let ok = |c: &&OutsideCal| c.tasks && c.used && c.writable() && c.is_account();
    p.new_in
        .as_ref()
        .and_then(|k| p.outside.iter().filter(ok).find(|c| &c.key == k))
        .or_else(|| p.outside.iter().find(ok))
        .map(|c| c.key.clone())
}

/// Mockup 69e: the calendar of `cals` (one account's) that My calendar is written to.
pub fn mine_calendar(cals: &[&OutsideCal]) -> Option<String> {
    cals.iter()
        .find(|c| c.mine && c.used && c.writable() && c.is_account())
        .map(|c| c.key.clone())
}

/// Mockup 69e: an event of My calendar (made in Cleis, not an organization's).
fn sent_event(s: &Session, e: &Event) -> bool {
    e.outside.is_none() && !e.team && !crate::screens::agenda_org::is_calendar(&s.agenda, e.space)
}

/// Mockup 69e: the copy of an event of My calendar, as written to the account.
pub fn copy_event(e: &Event) -> Event {
    let mut c = e.clone();
    c.outside = c.copy.take();
    c.people.clear();
    c.invite = false;
    c
}

/// Mockup 69e: an event of My calendar erased — its copy in an account's calendar is deleted
/// there at the next reading (kept meanwhile as a deleted event, as a task's copy).
pub fn event_copy_gone(s: &mut Session, e: &Event) {
    if let Some(r) = e.copy.as_ref().filter(|r| !r.id.is_empty()) {
        // Under the id the account's event is known by when read (not the erased event's,
        // purged right after).
        let mut c = copy_event(e);
        c.id = event_id(&r.calendar, &r.id);
        if s.vault
            .put_event(&c)
            .and_then(|_| s.vault.delete_event(c.id))
            .is_ok()
        {
            s.agenda.trash_events.push(c);
        }
    }
}

/// Mockup 66e: my tasks with a day, not those of an organization's calendar.
fn sent_task(s: &Session, k: &cleis_core::work::Task) -> bool {
    k.day.is_some() && !crate::screens::agenda_org::is_calendar(&s.agenda, k.space)
}

/// Mockup 66e: a task as the event written for it (at its time, or all day; ✓ when done).
pub fn task_event(k: &cleis_core::work::Task) -> Event {
    let day = k.day.unwrap_or_default();
    Event {
        id: EventId(k.id.0),
        space: k.space,
        title: if k.done.is_some() {
            format!("✓ {}", k.title)
        } else {
            k.title.clone()
        },
        notes: k.notes.clone(),
        day,
        end_day: k.end_day.unwrap_or(day).max(day),
        start: k.time,
        end: k
            .time
            .map(|t| (u32::from(t) + k.duration.unwrap_or(30).max(5)).min(24 * 60 - 1) as u16),
        reminder: k.reminder,
        outside: k.outside.clone(),
        ..Default::default()
    }
}

/// Mockup 66e: a task erased — its copy in an account's calendar is deleted there at the next
/// reading (kept meanwhile as a deleted event, like an account's event deleted in Cleis).
pub fn task_copy_gone(s: &mut Session, k: &cleis_core::work::Task) {
    if k.outside.as_ref().is_some_and(|r| !r.id.is_empty()) {
        let e = task_event(k);
        if s.vault
            .put_event(&e)
            .and_then(|_| s.vault.delete_event(e.id))
            .is_ok()
        {
            s.agenda.trash_events.push(e);
        }
    }
}

/// Mockup 66f: an account's contacts read once (every page) with the sign-in's access, then
/// added to My contacts, those already there (same address or name) left out.
pub fn import_contacts(c: crate::cloud::Cloud, api: &str, token: &str, cx: &mut Context<CleisApp>) {
    use cleis_core::account_contacts::{from_graph, from_people, to_vcard};
    let (api, token) = (api.to_owned(), token.to_owned());
    let task = cx.background_spawn(async move {
        let mut url = c.contacts_url(&api);
        let mut all = vec![];
        for _ in 0..50 {
            let (_, v) = match c {
                Cloud::Microsoft => cloud::graph("GET", &url, &token, None)?,
                Cloud::Google => cloud::google("GET", &url, &token, None)?,
            };
            match c {
                Cloud::Microsoft => {
                    all.extend(from_graph(&v));
                    match v["@odata.nextLink"].as_str() {
                        Some(n) => url = n.to_owned(),
                        None => break,
                    }
                }
                Cloud::Google => {
                    all.extend(from_people(&v));
                    match v["nextPageToken"].as_str() {
                        Some(n) => {
                            let base = url.split("&pageToken=").next().unwrap_or(&url).to_owned();
                            url = format!("{base}&pageToken={n}");
                        }
                        None => break,
                    }
                }
            }
        }
        Ok::<_, String>(to_vcard(&all))
    });
    cx.spawn(async move |this, cx| {
        let r = task.await;
        this.update(cx, |app, cx| {
            let Some(s) = app.session() else { return };
            match r {
                Ok(text) => {
                    let Some(space) = crate::screens::contacts::personal_default(s) else {
                        return;
                    };
                    let mut cols: Vec<_> = s
                        .columns
                        .iter()
                        .filter(|c| c.table == cleis_core::column::Table::Contacts)
                        .cloned()
                        .collect();
                    let r = cleis_core::vcard::parse_into(
                        &text,
                        space,
                        &mut cols,
                        &crate::i18n::tr_dynamic,
                    );
                    let new: Vec<_> = r
                        .contacts
                        .into_iter()
                        .filter(|c| !crate::screens::contact_import::already_there(s, c))
                        .collect();
                    let n = new.len();
                    let ids: Vec<_> = new.iter().map(|c| c.id).collect();
                    s.remember_contacts(&ids);
                    let saved = if r.new_fields.is_empty() {
                        Ok(())
                    } else {
                        s.vault.set_contact_columns(&cols)
                    }
                    .and_then(|()| s.vault.put_contacts(&new));
                    s.toast = Some(match saved {
                        Ok(()) => {
                            if !r.new_fields.is_empty() {
                                s.columns
                                    .retain(|c| c.table != cleis_core::column::Table::Contacts);
                                s.columns.extend(cols);
                            }
                            s.contacts.extend(new);
                            crate::i18n::plural(n, "{} contact imported", "{} contacts imported")
                                .into()
                        }
                        Err(e) => crate::trf!("Not saved: {}", e).into(),
                    });
                }
                Err(e) => {
                    s.toast = Some(crate::trf!("Contacts not read: {}", e).into());
                }
            }
            cx.notify();
        })
        .ok();
    })
    .detach();
}

/// This computer's time zone, both ways (chrono's local zone).
pub fn to_local(unix: i64) -> (i64, u16) {
    use chrono::{Local, TimeZone, Timelike};
    match Local.timestamp_opt(unix, 0).single() {
        Some(t) => {
            let naive = t.naive_local();
            let day = naive.and_utc().timestamp().div_euclid(86_400);
            (day, (t.hour() * 60 + t.minute()) as u16)
        }
        None => (
            unix.div_euclid(86_400),
            ((unix.rem_euclid(86_400)) / 60) as u16,
        ),
    }
}

pub fn to_utc(day: i64, minutes: u16) -> i64 {
    use chrono::{Local, TimeZone};
    let wall = day * 86_400 + i64::from(minutes) * 60;
    let naive = chrono::DateTime::from_timestamp(wall, 0)
        .map(|d| d.naive_utc())
        .unwrap_or_default();
    // A time skipped by the change to summer time: the one an hour later.
    match Local.from_local_datetime(&naive).earliest().or_else(|| {
        Local
            .from_local_datetime(&(naive + chrono::Duration::hours(1)))
            .earliest()
    }) {
        Some(t) => t.timestamp(),
        None => wall,
    }
}

/// An instance read from outside, as an event of my calendar.
fn event_of(s: &Session, cal: &OutsideCal, i: &Instance, old: Option<&Event>) -> Event {
    let mut e = old.cloned().unwrap_or_else(|| Event {
        id: event_id(&cal.key, &i.id),
        space: s.vault.home_space(),
        ..Default::default()
    });
    e.title = i.title.clone();
    e.notes = i.notes.clone();
    e.day = i.day;
    e.end_day = i.end_day;
    e.start = i.start;
    e.end = i.end;
    e.private = i.private;
    e.updated = cleis_core::now();
    let mut r = OutsideRef {
        calendar: cal.key.clone(),
        id: i.id.clone(),
        change: i.change.clone(),
        join: i.join.clone(),
        web: i.web.clone(),
        organizer: i.organizer.clone(),
        place: i.place.clone(),
        answer: i.answer.clone(),
        seen: String::new(),
        teams: old
            .and_then(|o| o.outside.as_ref())
            .is_some_and(|r| r.teams),
        ..Default::default()
    };
    r.seen = fingerprint(&e);
    e.outside = Some(r);
    e
}

/// The calendar's events replaced by those read: added, changed, gone (only those of the
/// window read; an event changed in Cleis and not yet sent is left alone).
fn apply(app: &mut CleisApp, key: &str, read: Vec<Instance>, from: i64, to: i64) -> usize {
    let Some(s) = app.session() else { return 0 };
    let Some(cal) = s
        .prefs
        .calendar
        .outside
        .iter()
        .find(|c| c.key == key)
        .cloned()
    else {
        return 0;
    };
    let mut changed = 0;
    let mut seen = std::collections::BTreeSet::new();
    // Mockup 66e: the copies of my tasks are not read back as events; 69e: nor those of My
    // calendar's events.
    let copies: std::collections::BTreeSet<String> = s
        .agenda
        .tasks
        .iter()
        .filter_map(|k| k.outside.as_ref())
        .chain(s.agenda.events.iter().filter_map(|e| e.copy.as_ref()))
        .filter(|r| r.calendar == key && !r.id.is_empty())
        .map(|r| r.id.clone())
        .collect();
    for i in read.iter().filter(|i| !copies.contains(&i.id)) {
        let id = event_id(&cal.key, &i.id);
        seen.insert(id);
        let old = s.agenda.events.iter().find(|e| e.id == id);
        if old.is_some_and(|o| {
            o.outside
                .as_ref()
                .is_some_and(|r| r.seen != fingerprint(o) && cal.writable())
        }) {
            continue;
        }
        let e = event_of(s, &cal, i, old);
        if old.is_some_and(|o| {
            o.outside == e.outside
                && o.title == e.title
                && o.notes == e.notes
                && o.private == e.private
        }) {
            continue;
        }
        if s.vault.put_event(&e).is_ok() {
            changed += 1;
            match s.agenda.events.iter_mut().find(|x| x.id == e.id) {
                Some(x) => *x = e,
                None => s.agenda.events.push(e),
            }
        }
    }
    let gone: Vec<EventId> = s
        .agenda
        .events
        .iter()
        .filter(|e| {
            e.outside
                .as_ref()
                .is_some_and(|r| r.calendar == key && !r.id.is_empty())
                && !seen.contains(&e.id)
                && e.end_day >= from
                && e.day <= to
        })
        .map(|e| e.id)
        .collect();
    for id in &gone {
        let _ = s.vault.purge_event(*id);
        changed += 1;
    }
    s.agenda.events.retain(|e| !gone.contains(&e.id));
    changed
}

fn set_read(
    app: &mut CleisApp,
    key: &str,
    err: Option<String>,
    name: Option<String>,
    cx: &mut Context<CleisApp>,
) {
    let key = key.to_owned();
    app.calendar_prefs_with(
        move |p| {
            if let Some(c) = p.outside.iter_mut().find(|c| c.key == key) {
                if err.is_none() {
                    c.read = Some(cleis_core::now());
                }
                c.error = err;
                if let Some(n) = name
                    && c.name.trim().is_empty()
                {
                    c.name = n;
                }
            }
        },
        cx,
    );
}

/// A subscribed link read now.
pub fn read_link(app: &mut CleisApp, key: &str, cx: &mut Context<CleisApp>) {
    let Some(s) = app.session() else { return };
    let Some(url) = s
        .prefs
        .calendar
        .outside
        .iter()
        .find_map(|c| match &c.source {
            Source::Link { url } if c.key == key => Some(url.clone()),
            _ => None,
        })
    else {
        return;
    };
    if !s.agenda.outside_busy.insert(key.to_owned()) {
        return;
    }
    let today = crate::screens::agenda::today();
    let (from, to) = (today - BACK, today + AHEAD);
    let key = key.to_owned();
    let stand_in = app.ics_stand_in.clone();
    let task = cx.background_spawn(async move {
        let text = match stand_in {
            Some(t) => Ok(t),
            None => cloud::fetch(&url),
        }?;
        let name = ics::calendar_name(&text);
        ics::read(&text, from, to, &to_local)
            .map(|v| (v, name))
            .map_err(str::to_owned)
    });
    cx.spawn(async move |this, cx| {
        let r = task.await;
        this.update(cx, |app, cx| {
            if let Some(s) = app.session() {
                s.agenda.outside_busy.remove(&key);
            }
            match r {
                Ok((read, name)) => {
                    apply(app, &key, read, from, to);
                    set_read(app, &key, None, name, cx);
                }
                Err(e) => set_read(app, &key, Some(e), None, cx),
            }
            cx.notify();
        })
        .ok();
    })
    .detach();
}

/// Connect an account (Outlook or Google): the browser asks the person, then the calendars are
/// listed. `hint`: the address to offer (the one the person joined the organization with).
pub fn connect(app: &mut CleisApp, p: Provider, hint: &str, cx: &mut Context<CleisApp>) {
    let c = cloud_of(p);
    let e = app.cloud_hosts.of(c).clone();
    if !e.usable(c) {
        app.toast(tr("Not available in this build"), cx);
        return;
    }
    // D-250: everything Cleis can use, asked at once.
    let scopes = c.all_scopes(false);
    let pending = match cloud::prepare_scoped(c, &e, hint, false, &scopes) {
        Ok(p) => p,
        Err(err) => {
            app.toast_for(err, 6, cx);
            return;
        }
    };
    app.outlook_url = Some(pending.url.clone());
    if !cfg!(test) && !app.demo && app.cloud_hosts.of(c).api == cloud::Endpoints::official(c).api {
        cx.open_url(&pending.url);
    }
    app.toast(
        match p {
            Provider::Microsoft => tr("Sign in to Microsoft in the browser"),
            Provider::Google => tr("Sign in to Google in the browser"),
        },
        cx,
    );
    let api = e.api.clone();
    let task = cx.background_spawn(async move { cloud::finish(pending) });
    cx.spawn(async move |this, cx| {
        let r = task.await;
        this.update(cx, |app, cx| match r {
            Ok(g) => adopt(app, p, g, api, cx),
            Err(e) if e == "Cancelled" => {}
            Err(e) => app.toast_for(e, 8, cx),
        })
        .ok();
    })
    .detach();
}

/// Whether a grant carries the calendars' access (the provider lists what was granted; Google
/// lets the person untick a scope on its consent page). No list: assumed granted.
pub fn grant_has_calendar(p: Provider, g: &cloud::Grant) -> bool {
    if g.scopes.is_empty() {
        return true;
    }
    let has = |s: &str| {
        g.scopes
            .split_whitespace()
            .any(|x| x.eq_ignore_ascii_case(s))
    };
    match p {
        Provider::Microsoft => has("Calendars.ReadWrite"),
        Provider::Google => {
            has("https://www.googleapis.com/auth/calendar.events")
                && has("https://www.googleapis.com/auth/calendar.calendarlist.readonly")
        }
    }
}

/// A calendar as its account lists it: (key, name, source, default).
pub(crate) type Listed = (String, String, Source, bool);

/// An account's calendars as its provider lists them (at the connection and at each reading,
/// D-249): (key, name, source, default). `account` may be empty for Google (its primary
/// calendar's id then names it).
pub(crate) fn list_calendars(
    p: Provider,
    api: &str,
    token: &str,
    account: &str,
) -> Result<(String, Vec<Listed>), String> {
    let account = account.to_owned();
    Ok(match p {
        Provider::Microsoft => {
            let v = ms_calendars(api, token)?;
            // A work or school account has an organization (tenant): Teams meetings.
            let work = !account.ends_with("@outlook.com")
                && !account.ends_with("@hotmail.com")
                && !account.ends_with("@live.com")
                && v["value"].as_array().is_some_and(|v| {
                    v.iter().any(|c| {
                        c["allowedOnlineMeetingProviders"]
                            .as_array()
                            .is_some_and(|p| p.iter().any(|x| x == "teamsForBusiness"))
                    })
                });
            let cals: Vec<Listed> = v["value"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|c| {
                    let id = c["id"].as_str()?.to_owned();
                    let default = c["isDefaultCalendar"].as_bool().unwrap_or(false);
                    // D-249: another person's calendar shared with the account.
                    // D-258: Graph names the account itself as the owner of a calendar it
                    // added (a colleague's, a group's, one added in Teams); only the one who
                    // created a calendar can share it, so `canShare` false tells it apart.
                    // Its owner is then unknown (empty): never shown as the account's.
                    let added = !c["canShare"].as_bool().unwrap_or(true);
                    let owner = c["owner"]["address"]
                        .as_str()
                        .filter(|o| !o.is_empty() && !o.eq_ignore_ascii_case(&account))
                        .map(str::to_owned)
                        .or_else(|| added.then(String::new))
                        .filter(|_| !default);
                    Some((
                        format!("ms:{account}:{id}"),
                        c["name"].as_str().unwrap_or("Calendar").to_owned(),
                        Source::Outlook {
                            account: account.clone(),
                            calendar: id,
                            can_edit: c["canEdit"].as_bool().unwrap_or(false),
                            default,
                            work,
                            owner,
                        },
                        default,
                    ))
                })
                .collect();
            (account, cals)
        }
        Provider::Google => {
            let mut cals = vec![];
            let mut account = account;
            let mut url = format!("{}/users/me/calendarList?maxResults=250", gcal(api));
            for _ in 0..20 {
                let (_, v) = cloud::google("GET", &url, token, None)?;
                for c in v["items"].as_array().into_iter().flatten() {
                    let Some(id) = c["id"].as_str() else { continue };
                    let primary = c["primary"].as_bool() == Some(true);
                    if primary && account.is_empty() {
                        account = id.to_owned();
                    }
                    let role = c["accessRole"].as_str().unwrap_or("reader");
                    if role == "freeBusyReader" {
                        continue;
                    }
                    cals.push((
                        id.to_owned(),
                        c["summaryOverride"]
                            .as_str()
                            .or(c["summary"].as_str())
                            .unwrap_or("Calendar")
                            .to_owned(),
                        matches!(role, "owner" | "writer"),
                        primary,
                        // D-249: another person's calendar (a public one, such as holidays,
                        // stays as it was).
                        (role != "owner"
                            && !primary
                            && id.contains('@')
                            && !id.ends_with("calendar.google.com"))
                        .then(|| id.to_owned()),
                    ));
                }
                match v["nextPageToken"].as_str() {
                    Some(t) => {
                        url = format!(
                            "{}/users/me/calendarList?maxResults=250&pageToken={}",
                            gcal(api),
                            seg(t)
                        )
                    }
                    None => break,
                }
            }
            let cals = cals
                .into_iter()
                .map(|(id, name, can_edit, primary, owner)| {
                    (
                        format!("g:{account}:{id}"),
                        name,
                        Source::Google {
                            account: account.clone(),
                            calendar: id,
                            can_edit,
                            default: primary,
                            owner,
                        },
                        primary,
                    )
                })
                .collect();
            (account, cals)
        }
    })
}

/// Every calendar of a Microsoft account (14/12/2026): `/me/calendars` page after page, then
/// each calendar group's (Outlook's "People's calendars": colleagues' calendars added there
/// are not always in `/me/calendars`), each calendar once. A group that cannot be read leaves
/// the list as it is. Answered as `{ "value": [...] }`.
fn ms_calendars(api: &str, token: &str) -> Result<serde_json::Value, String> {
    let mut all: Vec<serde_json::Value> = vec![];
    let mut add = |v: &serde_json::Value| {
        for c in v["value"].as_array().into_iter().flatten() {
            let id = c["id"].as_str().unwrap_or_default();
            if !id.is_empty() && !all.iter().any(|x| x["id"].as_str() == Some(id)) {
                all.push(c.clone());
            }
        }
    };
    let pages = |first: String, add: &mut dyn FnMut(&serde_json::Value)| -> Result<(), String> {
        let mut url = first;
        for _ in 0..20 {
            let (_, v) = cloud::graph("GET", &url, token, None)?;
            add(&v);
            match v["@odata.nextLink"].as_str() {
                Some(next) => url = next.to_owned(),
                None => break,
            }
        }
        Ok(())
    };
    pages(format!("{api}/me/calendars?$top=100"), &mut add)?;
    if let Ok((_, groups)) = cloud::graph("GET", &format!("{api}/me/calendarGroups"), token, None) {
        for g in groups["value"].as_array().into_iter().flatten() {
            let Some(gid) = g["id"].as_str() else {
                continue;
            };
            let _ = pages(
                format!("{api}/me/calendarGroups/{}/calendars?$top=100", seg(gid)),
                &mut add,
            );
        }
    }
    Ok(serde_json::json!({ "value": all }))
}

/// D-249: the calendars of an account as just listed: each one's source brought up to date
/// (another person's told apart), a new one added unticked.
fn relist(app: &mut CleisApp, listed: Vec<Listed>, cx: &mut Context<CleisApp>) {
    let Some(s) = app.session() else { return };
    let have = &s.prefs.calendar.outside;
    let changed = listed.iter().any(|(key, _, source, _)| {
        have.iter()
            .find(|c| &c.key == key)
            .is_none_or(|c| &c.source != source)
    });
    if !changed {
        return;
    }
    let taken = have.iter().filter(|c| c.is_account()).count();
    app.calendar_prefs_with(
        move |cp| {
            let colours = [Colour::Blue, Colour::Purple, Colour::Teal, Colour::Orange];
            for (n, (key, name, source, _)) in listed.into_iter().enumerate() {
                if let Some(c) = cp.outside.iter_mut().find(|c| c.key == key) {
                    c.source = source;
                    continue;
                }
                cp.outside.push(OutsideCal {
                    key,
                    source,
                    name,
                    colour: colours[(taken + n) % colours.len()],
                    own: None,
                    shown: false,
                    used: true,
                    every: 5,
                    read: None,
                    error: None,
                    rename: None,
                    org: None,
                    tasks: false,
                    mine: false,
                    share: None,
                    keep: false,
                });
            }
        },
        cx,
    );
}

/// An account signed in (by Connect, or with the vault's own sign-in that asked for the
/// calendars too): its calendars listed, the account kept, the default calendar shown.
pub fn adopt(
    app: &mut CleisApp,
    p: Provider,
    g: cloud::Grant,
    api: String,
    cx: &mut Context<CleisApp>,
) {
    let e = app.cloud_hosts.of(cloud_of(p)).clone();
    let task = cx.background_spawn(async move {
        // Granted with the vault's sign-in on the first launch: the token may be old by the
        // time the vault is open.
        let g = if g.expires < cleis_core::now() + 60 && !g.refresh.is_empty() {
            match p {
                Provider::Microsoft => cloud::refresh_scoped(&e, &g.refresh, SCOPES)?,
                Provider::Google => cloud::refresh_google(&e, &g.refresh)?,
            }
        } else {
            g
        };
        let account = match p {
            Provider::Microsoft => {
                let (_, me) = cloud::graph("GET", &format!("{api}/me"), &g.token, None)?;
                me["mail"]
                    .as_str()
                    .or(me["userPrincipalName"].as_str())
                    .map(str::to_owned)
                    .unwrap_or(g.account.clone())
            }
            Provider::Google => g.account.clone(),
        };
        let (account, cals) = list_calendars(p, &api, &g.token, &account)?;
        Ok::<_, String>((g, account, cals, api))
    });
    cx.spawn(async move |this, cx| {
        let r = task.await;
        this.update(cx, |app, cx| match r {
            Ok((g, account, cals, api)) => {
                let Some(s) = app.session() else { return };
                let acc = Account {
                    provider: p,
                    account: account.clone(),
                    refresh: g.refresh,
                    api,
                };
                if let Err(e) = s
                    .vault
                    .set_org_setting(&setting_key(p, &account), &Some(acc))
                {
                    app.toast_for(crate::trf!("Not saved: {}", e), 6, cx);
                    return;
                }
                let colours = [Colour::Blue, Colour::Purple, Colour::Teal, Colour::Orange];
                let have = s.prefs.calendar.outside.clone();
                let taken = have.iter().filter(|c| c.is_account()).count();
                let mut list = vec![];
                for (n, (key, name, source, default)) in cals.into_iter().enumerate() {
                    if have.iter().any(|h| h.key == key) {
                        continue;
                    }
                    list.push(OutsideCal {
                        key,
                        source,
                        name,
                        colour: colours[(taken + n) % colours.len()],
                        own: None,
                        // The default calendar shown; the others ticked by the person.
                        shown: default,
                        used: true,
                        every: 5,
                        read: None,
                        error: None,
                        rename: None,
                        org: None,
                        tasks: false,
                        mine: false,
                        share: None,
                        keep: false,
                    });
                }
                // Mockups 74b, 74c: read and written at once (Cleis events into its default
                // calendar), the calendars others share with it shown; "Use it for" says so.
                let acc_key = account.clone();
                app.calendar_prefs_with(
                    move |cp| {
                        cp.outside.extend(list);
                        crate::screens::accounts::set_mode(
                            cp,
                            p,
                            &acc_key,
                            crate::screens::accounts::Mode::Write,
                        );
                        for c in cp.outside.iter_mut().filter(|c| {
                            c.provider() == Some(p) && c.account() == Some(acc_key.as_str())
                        }) {
                            // D-250: a new account's events kept in Cleis (74a).
                            c.keep = true;
                            if c.owner().is_some() {
                                c.shown = true;
                            }
                        }
                    },
                    cx,
                );
                if let Some(s) = app.session() {
                    s.agenda.use_for = Some((p, account.clone()));
                }
                app.toast(crate::trf!("{} connected", account), cx);
                read_accounts(app, cx);
            }
            Err(e) if e == "Cancelled" => {}
            Err(e) => app.toast_for(e, 8, cx),
        })
        .ok();
    })
    .detach();
}

/// D-250: an account kept for its calendars (its renewal token, which carries every right asked
/// at its sign-in).
pub fn kept_account(s: &Session, p: Provider, account: &str) -> Option<Account> {
    s.vault
        .org_setting::<Option<Account>>(&setting_key(p, account))
        .ok()
        .flatten()
        .flatten()
}

/// The account given back: its keys forgotten on this vault (the provider keeps Cleis allowed
/// until the person removes it from their account's apps).
pub fn forget_account(app: &mut CleisApp, p: Provider, account: &str) {
    if let Some(s) = app.session() {
        let _ = s
            .vault
            .set_org_setting::<Option<Account>>(&setting_key(p, account), &None);
    }
}

fn accounts(s: &Session) -> Vec<Account> {
    let mut names: Vec<(Provider, String)> = s
        .prefs
        .calendar
        .outside
        .iter()
        .filter_map(|c| Some((c.provider()?, c.account()?.to_owned())))
        .collect();
    names.sort();
    names.dedup();
    names
        .iter()
        .filter_map(|(p, n)| {
            s.vault
                .org_setting::<Option<Account>>(&setting_key(*p, n))
                .ok()
                .flatten()
                .flatten()
                .map(|mut a| {
                    a.provider = *p;
                    a
                })
        })
        .collect()
}

/// An event sent to its account: its id there, its change key (etag), its meeting link.
type Sent = (String, String, Option<String>);

/// A change to send to an account. `cal`: the calendar's id there (Google's addresses need it).
enum Send {
    Create {
        cal: String,
        event: Event,
        meeting: bool,
    },
    Change {
        cal: String,
        id: String,
        event: Event,
    },
    Delete {
        cal: String,
        id: String,
        event: EventId,
    },
    Answer {
        cal: String,
        id: String,
        answer: String,
    },
}

/// One change sent to Graph.
fn send_graph(api: &str, token: &str, x: &Send) -> Result<Option<(EventId, Option<Sent>)>, String> {
    match x {
        Send::Create {
            cal,
            event,
            meeting,
        } => cloud::graph(
            "POST",
            &format!("{api}/me/calendars/{cal}/events"),
            token,
            Some(&ics::to_graph(event, &to_utc, *meeting)),
        )
        .map(|(_, v)| {
            Some((
                event.id,
                Some((
                    v["id"].as_str().unwrap_or_default().to_owned(),
                    v["changeKey"].as_str().unwrap_or_default().to_owned(),
                    v["onlineMeeting"]["joinUrl"].as_str().map(str::to_owned),
                )),
            ))
        }),
        Send::Change { id, event, .. } => cloud::graph(
            "PATCH",
            &format!("{api}/me/events/{id}"),
            token,
            Some(&ics::to_graph(event, &to_utc, false)),
        )
        .map(|(_, v)| {
            Some((
                event.id,
                Some((
                    id.clone(),
                    v["changeKey"].as_str().unwrap_or_default().to_owned(),
                    None,
                )),
            ))
        }),
        Send::Delete { id, event, .. } => gone_ok(cloud::graph(
            "DELETE",
            &format!("{api}/me/events/{id}"),
            token,
            None,
        ))
        .map(|_| Some((*event, None))),
        Send::Answer { id, answer, .. } => {
            let verb = match answer.as_str() {
                "accepted" => "accept",
                "tentative" => "tentativelyAccept",
                _ => "decline",
            };
            cloud::graph(
                "POST",
                &format!("{api}/me/events/{id}/{verb}"),
                token,
                Some(&serde_json::json!({ "sendResponse": true })),
            )
            .map(|_| None)
        }
    }
}

/// One change sent to Google Calendar: the organizer's guests told (`sendUpdates=all`).
fn send_google(
    api: &str,
    token: &str,
    x: &Send,
) -> Result<Option<(EventId, Option<Sent>)>, String> {
    let base = gcal(api);
    let sent = |event: EventId, id: String, v: &serde_json::Value| {
        let join = v["hangoutLink"].as_str().map(str::to_owned);
        Some((
            event,
            Some((id, v["etag"].as_str().unwrap_or_default().to_owned(), join)),
        ))
    };
    match x {
        Send::Create {
            cal,
            event,
            meeting,
        } => cloud::google(
            "POST",
            &format!(
                "{base}/calendars/{}/events?conferenceDataVersion=1&sendUpdates=all",
                seg(cal)
            ),
            token,
            Some(&ics::to_google(event, &to_utc, *meeting)),
        )
        .map(|(_, v)| {
            let id = v["id"].as_str().unwrap_or_default().to_owned();
            sent(event.id, id, &v)
        }),
        Send::Change { cal, id, event } => cloud::google(
            "PATCH",
            &format!(
                "{base}/calendars/{}/events/{}?sendUpdates=all",
                seg(cal),
                seg(id)
            ),
            token,
            Some(&ics::to_google(event, &to_utc, false)),
        )
        .map(|(_, v)| sent(event.id, id.clone(), &v)),
        Send::Delete { cal, id, event } => gone_ok(cloud::google(
            "DELETE",
            &format!(
                "{base}/calendars/{}/events/{}?sendUpdates=all",
                seg(cal),
                seg(id)
            ),
            token,
            None,
        ))
        .map(|_| Some((*event, None))),
        Send::Answer { cal, id, answer } => {
            // Google has no "answer" call: my line among the guests is changed, the others kept.
            let url = format!("{base}/calendars/{}/events/{}", seg(cal), seg(id));
            let (_, v) = cloud::google("GET", &url, token, None)?;
            let mut guests = v["attendees"].as_array().cloned().unwrap_or_default();
            let status = match answer.as_str() {
                "accepted" => "accepted",
                "tentative" => "tentative",
                _ => "declined",
            };
            for g in guests.iter_mut() {
                if g["self"].as_bool() == Some(true) {
                    g["responseStatus"] = serde_json::Value::String(status.into());
                }
            }
            cloud::google(
                "PATCH",
                &format!("{url}?sendUpdates=all"),
                token,
                Some(&serde_json::json!({ "attendees": guests })),
            )
            .map(|_| None)
        }
    }
}

/// A deletion of what is already gone (404, 410) is done.
fn gone_ok(
    r: Result<(u16, serde_json::Value), String>,
) -> Result<(u16, serde_json::Value), String> {
    r.or_else(|e| {
        if e.contains("(404)") || e.contains("(410)") {
            Ok((404, serde_json::Value::Null))
        } else {
            Err(e)
        }
    })
}

/// A calendar read whole over the window, page after page.
fn read_calendar(
    p: Provider,
    api: &str,
    token: &str,
    calendar: &str,
    from: i64,
    to: i64,
) -> Result<Vec<Instance>, String> {
    let mut got = vec![];
    let mut url = match p {
        Provider::Microsoft => {
            let iso = |d: i64| format!("{}T00:00:00", cleis_core::work::iso(d));
            format!(
                "{api}/me/calendars/{calendar}/calendarView?startDateTime={}&endDateTime={}&$top=200",
                iso(from),
                iso(to + 1)
            )
        }
        Provider::Google => {
            let iso = |d: i64| format!("{}T00:00:00Z", cleis_core::work::iso(d));
            format!(
                "{}/calendars/{}/events?singleEvents=true&maxResults=2500&timeMin={}&timeMax={}",
                gcal(api),
                seg(calendar),
                iso(from),
                iso(to + 1)
            )
        }
    };
    let first = url.clone();
    for _ in 0..50 {
        let (_, v) = match p {
            Provider::Microsoft => cloud::graph("GET", &url, token, None)?,
            Provider::Google => cloud::google("GET", &url, token, None)?,
        };
        let items = match p {
            Provider::Microsoft => &v["value"],
            Provider::Google => &v["items"],
        };
        for ev in items.as_array().into_iter().flatten() {
            let i = match p {
                Provider::Microsoft => ics::from_graph(ev, &to_local),
                Provider::Google => ics::from_google(ev, &to_local),
            };
            if let Some(i) = i {
                got.push(i);
            }
        }
        match p {
            Provider::Microsoft => match v["@odata.nextLink"].as_str() {
                Some(n) => url = n.to_owned(),
                None => break,
            },
            Provider::Google => match v["nextPageToken"].as_str() {
                Some(t) => url = format!("{first}&pageToken={}", seg(t)),
                None => break,
            },
        }
    }
    Ok(got)
}

/// Every account read now (Outlook and Google): Cleis' changes sent first, then each calendar.
/// 10/12/2026: an account kept in the vault (signed in on this computer or another) whose
/// calendars are missing from the settings (a sync took back the list written elsewhere): its
/// calendars listed again, once per session.
fn restore_accounts(app: &mut CleisApp, cx: &mut Context<CleisApp>) {
    let Some(s) = app.session() else { return };
    let mut found = vec![];
    for (p, prefix) in [
        (Provider::Microsoft, "outlook:"),
        (Provider::Google, "gcal:"),
    ] {
        for key in s.vault.setting_names(prefix).unwrap_or_default() {
            let Some(acc) = s
                .vault
                .org_setting::<Option<Account>>(&key)
                .ok()
                .flatten()
                .flatten()
            else {
                continue;
            };
            let listed = s
                .prefs
                .calendar
                .outside
                .iter()
                .any(|c| c.provider() == Some(p) && c.account() == Some(acc.account.as_str()));
            if !listed
                && !acc.refresh.is_empty()
                && s.agenda.outside_busy.insert(format!("restore:{key}"))
            {
                found.push((p, acc));
            }
        }
    }
    for (p, acc) in found {
        let g = cloud::Grant {
            refresh: acc.refresh.clone(),
            account: acc.account.clone(),
            ..Default::default()
        };
        adopt(app, p, g, acc.api.clone(), cx);
    }
}

pub fn read_accounts(app: &mut CleisApp, cx: &mut Context<CleisApp>) {
    if !crate::screens::org_move::shown() {
        restore_accounts(app, cx);
    }
    let Some(s) = app.session() else { return };
    let today = crate::screens::agenda::today();
    let (from, to) = (today - BACK, today + AHEAD);
    for acc in accounts(s) {
        let p = acc.provider;
        let busy_key = setting_key(p, &acc.account);
        if !s.agenda.outside_busy.insert(busy_key.clone()) {
            continue;
        }
        let cals: Vec<OutsideCal> = s
            .prefs
            .calendar
            .outside
            .iter()
            .filter(|c| c.provider() == Some(p) && c.account() == Some(acc.account.as_str()))
            .cloned()
            .collect();
        // Changes made in Cleis: new events, changed ones, deleted ones, answers.
        let mut sends = vec![];
        for c in &cals {
            let Some(calendar) = c.remote_id() else {
                continue;
            };
            let can_edit = c.writable();
            for e in &s.agenda.events {
                let Some(r) = e.outside.as_ref().filter(|r| r.calendar == c.key) else {
                    continue;
                };
                if r.id.is_empty() && can_edit {
                    sends.push(Send::Create {
                        cal: calendar.to_owned(),
                        event: e.clone(),
                        meeting: c.meetings() && r.teams,
                    });
                } else if can_edit && r.seen != fingerprint(e) {
                    sends.push(Send::Change {
                        cal: calendar.to_owned(),
                        id: r.id.clone(),
                        event: e.clone(),
                    });
                }
            }
            for e in &s.agenda.trash_events {
                if let Some(r) = e
                    .outside
                    .as_ref()
                    .filter(|r| r.calendar == c.key && !r.id.is_empty())
                    && can_edit
                {
                    sends.push(Send::Delete {
                        cal: calendar.to_owned(),
                        id: r.id.clone(),
                        event: e.id,
                    });
                }
            }
        }
        // Mockup 66e: my tasks, written as events to the calendar that takes them; taken
        // back from one that no longer does.
        let to_cal = tasks_calendar(s);
        let mut task_sends: Vec<(EventId, String)> = vec![];
        for c in &cals {
            let Some(calendar) = c.remote_id() else {
                continue;
            };
            if !c.writable() {
                continue;
            }
            let takes = to_cal.as_deref() == Some(c.key.as_str());
            for k in &s.agenda.tasks {
                let here = k.outside.as_ref().filter(|r| r.calendar == c.key);
                let wanted = takes && sent_task(s, k);
                match (here, wanted) {
                    (Some(r), false) if !r.id.is_empty() => {
                        sends.push(Send::Delete {
                            cal: calendar.to_owned(),
                            id: r.id.clone(),
                            event: EventId(k.id.0),
                        });
                        task_sends.push((EventId(k.id.0), String::new()));
                    }
                    (Some(r), true) if !r.id.is_empty() => {
                        let e = task_event(k);
                        if r.seen != fingerprint(&e) {
                            sends.push(Send::Change {
                                cal: calendar.to_owned(),
                                id: r.id.clone(),
                                event: e,
                            });
                            task_sends.push((EventId(k.id.0), c.key.clone()));
                        }
                    }
                    (_, true) if k.outside.as_ref().is_none_or(|r| r.id.is_empty()) => {
                        sends.push(Send::Create {
                            cal: calendar.to_owned(),
                            event: task_event(k),
                            meeting: false,
                        });
                        task_sends.push((EventId(k.id.0), c.key.clone()));
                    }
                    _ => {}
                }
            }
        }
        // Mockup 69e: My calendar's events, copied to the account's calendar that takes them
        // ("Read and write"); taken back when it no longer does.
        let to_mine = mine_calendar(&cals.iter().collect::<Vec<_>>());
        let mut copy_sends: Vec<(EventId, String)> = vec![];
        for c in &cals {
            let Some(calendar) = c.remote_id() else {
                continue;
            };
            if !c.writable() {
                continue;
            }
            let takes = to_mine.as_deref() == Some(c.key.as_str());
            for e in &s.agenda.events {
                let here = e.copy.as_ref().filter(|r| r.calendar == c.key);
                let wanted = takes && sent_event(s, e);
                match (here, wanted) {
                    (Some(r), false) if !r.id.is_empty() => {
                        sends.push(Send::Delete {
                            cal: calendar.to_owned(),
                            id: r.id.clone(),
                            event: e.id,
                        });
                        copy_sends.push((e.id, String::new()));
                    }
                    (Some(r), true) if !r.id.is_empty() => {
                        let x = copy_event(e);
                        if r.seen != fingerprint(&x) {
                            sends.push(Send::Change {
                                cal: calendar.to_owned(),
                                id: r.id.clone(),
                                event: x,
                            });
                            copy_sends.push((e.id, c.key.clone()));
                        }
                    }
                    (_, true) if e.copy.as_ref().is_none_or(|r| r.id.is_empty()) => {
                        sends.push(Send::Create {
                            cal: calendar.to_owned(),
                            event: copy_event(e),
                            meeting: false,
                        });
                        copy_sends.push((e.id, c.key.clone()));
                    }
                    _ => {}
                }
            }
        }
        let keys: Vec<&str> = cals.iter().map(|c| c.key.as_str()).collect();
        let (mine, others): (Vec<_>, Vec<_>) = std::mem::take(&mut s.agenda.outside_answers)
            .into_iter()
            .partition(|(k, _, _)| keys.contains(&k.as_str()));
        s.agenda.outside_answers = others;
        for (k, id, answer) in mine {
            if let Some(cal) = cals.iter().find(|c| c.key == k).and_then(|c| c.remote_id()) {
                sends.push(Send::Answer {
                    cal: cal.to_owned(),
                    id,
                    answer,
                });
            }
        }
        let e = cloud::Endpoints::of_api(cloud_of(p), &acc.api);
        let api = acc.api.clone();
        let account = acc.account.clone();
        let listed_as = account.clone();
        let task = cx.background_spawn(async move {
            let g = match p {
                Provider::Microsoft => cloud::refresh_scoped(&e, &acc.refresh, SCOPES)?,
                Provider::Google => cloud::refresh_google(&e, &acc.refresh)?,
            };
            let token = g.token.clone();
            // D-249: the list read again each time (a calendar added in Outlook, another
            // person's calendar told apart); an error leaves the list as it was.
            let listed = list_calendars(p, &api, &token, &listed_as)
                .ok()
                .map(|x| x.1);
            // Sent: (local event, its new outside id and change key) or a deletion done.
            let mut sent: Vec<(EventId, Option<Sent>)> = vec![];
            let mut errors = vec![];
            for x in sends {
                let r = match p {
                    Provider::Microsoft => send_graph(&api, &token, &x),
                    Provider::Google => send_google(&api, &token, &x),
                };
                match r {
                    Ok(Some(done)) => sent.push(done),
                    Ok(None) => {}
                    Err(e) => errors.push(e),
                }
            }
            let mut read = vec![];
            for c in &cals {
                let Some(calendar) = c.remote_id() else {
                    continue;
                };
                match read_calendar(p, &api, &token, calendar, from, to) {
                    Ok(got) => read.push((c.key.clone(), got, None)),
                    Err(e) => read.push((c.key.clone(), vec![], Some(e))),
                }
            }
            Ok::<_, String>((g.refresh, sent, errors, read, listed))
        });
        cx.spawn(async move |this, cx| {
            let r = task.await;
            this.update(cx, |app, cx| {
                if let Some(s) = app.session() {
                    s.agenda.outside_busy.remove(&busy_key);
                }
                match r {
                    Ok((refresh, sent, errors, read, listed)) => {
                        if let Some(listed) = listed {
                            relist(app, listed, cx);
                        }
                        if let Some(s) = app.session() {
                            let acc = Account {
                                provider: p,
                                account: account.clone(),
                                refresh,
                                api: api_of(s, p, &account),
                            };
                            let _ = s
                                .vault
                                .set_org_setting(&setting_key(p, &account), &Some(acc));
                            for (id, done) in sent {
                                // Mockup 69e: a copy of My calendar's event (still there; one
                                // erased is the deleted stand-in below).
                                if let Some((_, key)) = copy_sends.iter().find(|(x, _)| *x == id)
                                    && let Some(e) = s.agenda.events.iter_mut().find(|e| e.id == id)
                                {
                                    match done {
                                        Some((gid, ck, _)) => {
                                            let mut r = e.copy.take().unwrap_or_default();
                                            r.calendar = key.clone();
                                            if !gid.is_empty() {
                                                r.id = gid;
                                            }
                                            r.change = ck;
                                            e.copy = Some(r);
                                            let fp = fingerprint(&copy_event(e));
                                            if let Some(r) = e.copy.as_mut() {
                                                r.seen = fp;
                                            }
                                        }
                                        None => e.copy = None,
                                    }
                                    let _ = s.vault.put_event(e);
                                    continue;
                                }
                                // Mockup 66e: a task's copy.
                                if let Some((_, key)) = task_sends.iter().find(|(t, _)| *t == id) {
                                    let Some(k) =
                                        s.agenda.tasks.iter_mut().find(|k| k.id.0 == id.0)
                                    else {
                                        continue;
                                    };
                                    match done {
                                        Some((gid, ck, _)) => {
                                            let mut r = k.outside.take().unwrap_or_default();
                                            r.calendar = key.clone();
                                            if !gid.is_empty() {
                                                r.id = gid;
                                            }
                                            r.change = ck;
                                            k.outside = Some(r);
                                            let fp = fingerprint(&task_event(k));
                                            if let Some(r) = k.outside.as_mut() {
                                                r.seen = fp;
                                            }
                                        }
                                        None => k.outside = None,
                                    }
                                    let _ = s.vault.put_task(k);
                                    continue;
                                }
                                match done {
                                    Some((gid, ck, join)) => {
                                        if let Some(e) =
                                            s.agenda.events.iter_mut().find(|e| e.id == id)
                                        {
                                            if let Some(r) = e.outside.as_mut() {
                                                r.id = gid;
                                                r.change = ck;
                                                if join.is_some() {
                                                    r.join = join;
                                                }
                                            }
                                            let fp = fingerprint(e);
                                            if let Some(r) = e.outside.as_mut() {
                                                r.seen = fp;
                                            }
                                            let _ = s.vault.put_event(e);
                                        }
                                    }
                                    None => {
                                        let _ = s.vault.purge_event(id);
                                        s.agenda.trash_events.retain(|e| e.id != id);
                                    }
                                }
                            }
                        }
                        // New events made in Cleis now have their ids there: those read are
                        // the same events (made again under their stable id below).
                        for (key, got, err) in read {
                            let today = crate::screens::agenda::today();
                            if err.is_none() {
                                rekey(app, &key);
                                apply(app, &key, got, today - BACK, today + AHEAD);
                            }
                            set_read(app, &key, err.or(errors.first().cloned()), None, cx);
                        }
                    }
                    Err(e) => {
                        let keys: Vec<String> = app
                            .session()
                            .map(|s| {
                                s.prefs
                                    .calendar
                                    .outside
                                    .iter()
                                    .filter(|c| {
                                        c.provider() == Some(p)
                                            && c.account() == Some(account.as_str())
                                    })
                                    .map(|c| c.key.clone())
                                    .collect()
                            })
                            .unwrap_or_default();
                        for k in keys {
                            set_read(app, &k, Some(e.clone()), None, cx);
                        }
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}

/// The Outlook accounts and the Google ones: one reading (kept for the tests' names).
pub fn read_outlook(app: &mut CleisApp, cx: &mut Context<CleisApp>) {
    read_accounts(app, cx);
}

fn api_of(s: &Session, p: Provider, account: &str) -> String {
    s.vault
        .org_setting::<Option<Account>>(&setting_key(p, account))
        .ok()
        .flatten()
        .flatten()
        .map(|a| a.api)
        .unwrap_or_else(|| cloud::Endpoints::official(cloud_of(p)).api)
}

/// An event made in Cleis, now known to its account, takes the id every computer gives it.
fn rekey(app: &mut CleisApp, key: &str) {
    let Some(s) = app.session() else { return };
    let moves: Vec<(EventId, EventId)> = s
        .agenda
        .events
        .iter()
        .filter_map(|e| {
            let r = e
                .outside
                .as_ref()
                .filter(|r| r.calendar == key && !r.id.is_empty())?;
            let want = event_id(key, &r.id);
            (want != e.id).then_some((e.id, want))
        })
        .collect();
    for (old, new) in moves {
        if let Some(e) = s.agenda.events.iter_mut().find(|e| e.id == old) {
            e.id = new;
            let _ = s.vault.put_event(e);
            let _ = s.vault.purge_event(old);
        }
        if s.agenda.detail == Some(crate::screens::agenda::Detail::Event(old)) {
            s.agenda.detail = Some(crate::screens::agenda::Detail::Event(new));
        }
    }
}

/// My answer to an invitation (Outlook, Google), shown at once and sent at the next reading.
pub fn answer(app: &mut CleisApp, id: EventId, answer: &str, cx: &mut Context<CleisApp>) {
    let Some(s) = app.session() else { return };
    let Some(e) = s.agenda.events.iter_mut().find(|e| e.id == id) else {
        return;
    };
    let Some(r) = e.outside.as_mut() else { return };
    r.answer = Some(answer.to_owned());
    let (cal, gid) = (r.calendar.clone(), r.id.clone());
    let _ = s.vault.put_event(e);
    s.agenda
        .outside_answers
        .retain(|(c, g, _)| (c, g) != (&cal, &gid));
    s.agenda.outside_answers.push((cal, gid, answer.to_owned()));
    read_accounts(app, cx);
    cx.notify();
}

/// My calendar as an `.ics`: my events (not those read from outside), tasks with a time when
/// asked; private ones never.
pub fn my_calendar_ics(s: &Session, details: Details) -> String {
    let busy = details == Details::Busy;
    let mut out = vec![];
    for e in &s.agenda.events {
        if e.private || e.outside.is_some() {
            continue;
        }
        if crate::screens::agenda_org::is_calendar(&s.agenda, e.space) && !e.team {
            // An organization's event: mine when I am in it.
            let me = crate::screens::agenda_org::me_in(s, e.space);
            if !me.is_some_and(|m| e.involves(m)) {
                continue;
            }
        }
        out.push(ics::Out {
            uid: format!("{}@cleis", e.id),
            title: e.title.clone(),
            notes: if details == Details::Everything {
                e.notes.clone()
            } else {
                String::new()
            },
            place: String::new(),
            day: e.day,
            end_day: e.end_day,
            start: e.start,
            end: e.end,
            rule: ics::rule_of(e.repeat, e.day),
            busy_only: busy,
            updated: e.updated,
        });
    }
    if s.prefs.calendar.publish.tasks {
        for k in &s.agenda.tasks {
            let (Some(day), Some(time)) = (k.day, k.time) else {
                continue;
            };
            out.push(ics::Out {
                uid: format!("{}@cleis", k.id),
                title: k.title.clone(),
                day,
                end_day: day,
                start: Some(time),
                end: Some(
                    time.saturating_add(k.duration.unwrap_or(30).clamp(15, 1439) as u16)
                        .min(1439),
                ),
                busy_only: busy,
                updated: k.updated,
                ..Default::default()
            });
        }
    }
    let name = s
        .org
        .as_ref()
        .and_then(|o| o.me().map(|m| m.name.clone()))
        .unwrap_or_else(|| "Cleis".to_owned());
    ics::write(&name, &out, &to_utc, cleis_core::now())
}

/// My published calendar sent to the organization's server (or stopped there).
pub fn publish(app: &mut CleisApp, cx: &mut Context<CleisApp>) {
    let Some(s) = app.session() else { return };
    let p = s.prefs.calendar.publish.clone();
    // Its own organization's server, whichever organization is shown.
    let Some((key, _, _)) = crate::screens::outside::publish_server(s) else {
        return;
    };
    let ics = p.on.then(|| my_calendar_ics(s, p.details));
    let stamp = ics.as_deref().map(|t| {
        // DTSTAMP changes every time: compare without it.
        let body: String = t.lines().filter(|l| !l.starts_with("DTSTAMP")).collect();
        data_encoding::HEXLOWER
            .encode(&seamline_crypto::sha256(format!("{}{body}", p.token).as_bytes())[..8])
    });
    if s.agenda.published == stamp && stamp.is_some() {
        return;
    }
    s.agenda.published = stamp;
    let req = cleis_core::org::PublishCalendar {
        token: p.token.clone(),
        ics,
    };
    app.in_org(&key, |app| {
        app.org_request::<_, serde_json::Value>("/v1/me/calendar", req, |_, _, _| {}, cx)
    });
}

impl CleisApp {
    /// Every second (from `agenda_tick`): accounts read every five minutes, each link at its
    /// interval, my published calendar sent again when it changed (checked every minute).
    pub fn outside_tick(&mut self, cx: &mut Context<Self>) {
        if self.demo {
            return;
        }
        let Some(s) = self.session() else { return };
        let now = cleis_core::now();
        let p = &s.prefs.calendar;
        let outlook_due = p.outside.iter().filter(|c| c.is_account()).any(|c| {
            c.read.is_none_or(|r| now - r >= OUTLOOK_EVERY)
                && !c
                    .error
                    .as_deref()
                    .is_some_and(|e| e.ends_with("sign in again"))
        });
        let links: Vec<String> = p
            .outside
            .iter()
            .filter(|c| !c.is_account())
            .filter(|c| {
                let every = i64::from(c.every.max(15)) * 60;
                // After an error, again in a quarter of an hour.
                let since = c.read.unwrap_or(0);
                now - since >= every
                    && (c.error.is_none()
                        || now - s.agenda.outside_tried.get(&c.key).copied().unwrap_or(0) >= 900)
            })
            .map(|c| c.key.clone())
            .collect();
        let publish_due = p.publish.on && now - s.agenda.publish_checked >= 60;
        for k in &links {
            s.agenda.outside_tried.insert(k.clone(), now);
        }
        if publish_due {
            s.agenda.publish_checked = now;
        }
        if outlook_due && now - s.agenda.outlook_tried >= 60 {
            s.agenda.outlook_tried = now;
            read_accounts(self, cx);
        }
        for k in links {
            read_link(self, &k, cx);
        }
        if publish_due {
            publish(self, cx);
        }
    }
}
