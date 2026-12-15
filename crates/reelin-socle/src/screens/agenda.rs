//! Calendar tab (0.3.0, D-128 to D-147; mockups Main, Cal-Month, Cal-MyTasks, Cal-NewMenu,
//! Cal-New of « Cleis — Agenda, tâches, réunions, pages »): the week, the day or the month as
//! thin cards, My Tasks with their subtasks, the dates Cleis already knows ("From Cleis"), and
//! the Event and Task forms opened from "+ New ▾".
//!
//! Events and tasks are sealed records of the personal vault (`event`, `task`); sharing them with
//! an organization's members comes with the Team view (lot 2).

use crate::app::{CleisApp, Session};
use crate::i18n::tr;
use crate::theme::*;
use crate::ui::*;
use cleis_core::work::{self, Colour, Event, Mark, MarkKind, Person, Repeat, Subtask, Task};
use cleis_core::{EventId, TaskId};
use gpui_kit::TestSupportExt;
use gpui_kit::component::input::{InputEvent, InputState, TextareaState};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, Div, Entity, Hsla, SharedString, Subscription, Window, div, px,
};

pub const SIDE_W: f32 = 240.;
pub const PANEL_W: f32 = 284.;
/// My Tasks' side window, wider than the panel.
const FORM_W: f32 = 500.;
/// The form's labels (D-183: « Créer une invitation » on one line).
const LABEL_W: f32 = 128.;

/// What the panel on the right shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Detail {
    Event(EventId),
    Task(TaskId),
}

const DETAIL_W: f32 = 380.;
/// The form's message when Create or Save is tried without a title (D-264).
const NO_TITLE: &str = "Give it a title";

/// What the Calendar tab keeps while it is open.
#[derive(Default)]
pub struct AgendaUi {
    /// Request of 15/12/2026, 11:40: every overdue task shown, not only those of the last two
    /// working days (See all).
    pub all_late: bool,
    /// How many overdue tasks the last drawing folded (See all's count).
    pub late_hidden: std::cell::Cell<usize>,
    /// Mockup 80a (D-262): the day whose whole list is open over the view (its "+N").
    pub day_list: Option<i64>,
    /// Mockup 80a: how many cards each day's column of the week holds, measured at the last
    /// frame (`None`: not measured yet, every card shown).
    pub rooms: std::rc::Rc<std::cell::RefCell<std::collections::HashMap<i64, usize>>>,
    pub events: Vec<Event>,
    pub tasks: Vec<Task>,
    /// The day the view is on (days since 1970).
    pub day: i64,
    /// The month of the small calendar in the sidebar (year, month), when moved away from `day`.
    pub mini: Option<(i64, u32)>,
    /// "+ New ▾" open.
    pub new_menu: bool,
    pub form: Option<WorkForm>,
    /// A new form closed by a click beside it (mockup 59e): back at the next + New.
    pub kept_form: Option<WorkForm>,
    /// The form closed by the mouse's Back button, opened again by Forward.
    pub nav_form: Option<WorkForm>,
    /// Settings › Calendar: the account's calendar renamed in place (mockup 59i).
    pub cal_rename: Option<(String, Entity<InputState>)>,
    /// My Tasks: the task whose subtasks and notes are shown on the right.
    pub task: Option<TaskId>,
    /// The event or task shown on the right after a left click (mockups Cal-Meeting, Lib-Task);
    /// editing is in the right-click menu (29/11/2026).
    pub detail: Option<Detail>,
    /// The day under the pointer (its head, its body): its "+" shows in its top right corner
    /// (30/11/2026).
    pub hover_day: std::collections::BTreeSet<(i64, bool)>,
    /// The box adding a subtask to it.
    pub subtask: Option<(Entity<InputState>, Subscription)>,
    /// Mockup 81c-A: the opened card's boxes (title, notes, place), made by `ensure_detail_boxes`.
    pub detail_boxes: Option<DetailBoxes>,
    /// Mockup 81c-A: the calendar line's menu open.
    pub cal_line_menu: bool,
    /// Remark of 13:54: the card unfolded to edit (its pen); condensed otherwise.
    pub card_editing: Option<Detail>,
    /// Mockup 81c-A: the mouse went down in the card (read by the page's listener).
    pub down_in_detail: bool,
    pub loaded: bool,
    /// The organizations' calendar spaces (D-149), kept out of the Vault's spaces.
    pub spaces: Vec<cleis_store::SpaceInfo>,
    pub replies: Vec<cleis_core::work::Reply>,
    pub groups: Vec<cleis_core::work::Group>,
    /// The organizations' calendar links for everyone (mockup 59h).
    pub org_subs: Vec<cleis_core::work::OrgSub>,
    pub mirrors: Vec<cleis_core::work::Mirror>,
    /// The People picker, "My calendar on other screens", the bell, an other time proposed.
    pub picker: Option<super::agenda_org::Picker>,
    pub share_menu: bool,
    /// Mockup 73a: the account calendar whose sharing the menu sets (`None`: My calendar).
    pub share_for: Option<String>,
    /// Mockup 65b: one calendar shown alone (a click on its name), the ticks kept.
    pub solo: Option<Solo>,
    pub bell: bool,
    pub proposal: Option<super::agenda_org::Proposal>,
    /// My published calendar is to be written again.
    pub mirror_dirty: bool,
    /// Mockup 71e: a `.ics` file read, waiting in its dialog.
    pub import: Option<super::ics_import::IcsImport>,
    /// Outside calendars (D-163): those being read, my answers to send, when each link was
    /// last tried, when Outlook was, when my published link was checked and what it holds.
    pub outside_busy: std::collections::BTreeSet<String>,
    /// Cards picked by Ctrl+click or Shift+click (D-167): (event, task), in the order picked.
    pub several: Vec<(Option<EventId>, Option<TaskId>)>,
    /// Answers to send: (calendar key, event id there, answer).
    pub outside_answers: Vec<(String, String, String)>,
    pub outside_tried: std::collections::BTreeMap<String, i64>,
    pub outlook_tried: i64,
    pub publish_checked: i64,
    pub published: Option<String>,
    pub out_menu: Option<super::outside::OutMenu>,
    pub subscribe: Option<super::outside::SubscribeForm>,
    /// Mockup 74b: an account just signed in, its "Use it for" shown.
    pub use_for: Option<(cleis_core::outside::Provider, String)>,
    /// Mockup 74f: the calendar whose colour menu is open (right-click in the sidebar).
    pub ctx_cal: Option<String>,
    /// Mockup 74h: the account a Disconnect asks about.
    pub disconnect: Option<(cleis_core::outside::Provider, String)>,
    /// Groups unfolded in the Team view.
    pub team_open: std::collections::BTreeSet<cleis_core::GroupId>,
    /// A card being dragged: where, and the card as it would be dropped there (drawn instead).
    pub preview_at: Option<(
        Option<EventId>,
        Option<TaskId>,
        super::agenda_org::Edge,
        i64,
    )>,
    pub preview_event: Option<Event>,
    pub preview_task: Option<Task>,
    /// Ctrl+Z: what each change replaced, the last last (29/11/2026).
    pub undo: Vec<UndoStep>,
    /// Steps undone, for Ctrl+Shift+Z / Ctrl+Y (emptied by any new change).
    pub redo: Vec<UndoStep>,
    /// The period last shown, and the way the days slid to it (D-161): (span and view, period,
    /// direction).
    pub shown: std::cell::Cell<(u64, i64, f32)>,
    /// The calendar's trash (D-161): events and tasks deleted, restorable until emptied.
    pub trash_events: Vec<Event>,
    pub trash_tasks: Vec<Task>,
    /// The search of the calendar (D-161): its box, and the words typed (results in place of
    /// the days while there are words).
    pub search: Option<(Entity<InputState>, Subscription)>,
    pub query: String,
    /// Cards stretched or moved, the side windows widening: animated (30/11/2026).
    pub moves: crate::ui::Moves,
    /// Cards that change days or ranks glide to their new place (30/11/2026).
    pub flip: crate::ui::Flip,
    /// The month's cards and the Team view's, gliding to a new day (D-183).
    pub month_flip: crate::ui::Flip,
    pub team_flip: crate::ui::Flip,
    /// 11/12/2026: a calendar, a person or a filter just unticked: when, and the cards shown
    /// before (`Item::key`), drawn a moment more while they fade out.
    pub fade: Option<(std::time::Instant, std::collections::HashSet<String>)>,
    /// The span and view, and the period, the flips were last drawn for: another one, and the
    /// whole grid changes at once (nothing fades in on its own).
    pub flip_for: std::cell::Cell<(u64, i64)>,
    /// Mockup 66b: each day's column of hours as last drawn (its bounds, for the pointer).
    pub hour_cols: std::rc::Rc<
        std::cell::RefCell<std::collections::HashMap<i64, gpui_kit::Bounds<gpui_kit::Pixels>>>,
    >,
    /// The hours being swept by the pointer: (day, from, to) in minutes.
    pub hour_drag: Option<(i64, u16, u16)>,
    /// The hours swept, their menu open at the pointer: (day, from, to, where).
    pub hour_pick: Option<(i64, u16, u16, gpui_kit::Point<gpui_kit::Pixels>)>,
    /// The minute a card is dragged over in the hours (moved there, or its end set there).
    pub drop_minute: Option<u16>,
    /// The hours scrolled to the morning once.
    pub hours_placed: std::cell::Cell<bool>,
    /// The filter's menu (mockup 66b), open while the pointer is over it (its button, its menu).
    pub filter_open: bool,
    pub filter_over: [bool; 2],
    /// Mockup 66a: Connect a calendar's menu (Microsoft, Google, a link).
    pub connect_menu: bool,
}

/// Mockup 66b: the filter of the calendar's bar; its menu opens while the pointer is over it
/// and closes when it leaves (both the button and the menu).
fn filter_menu(s: &Session, t: &Tokens, cx: &mut Context<CleisApp>) -> impl IntoElement {
    let p = &s.prefs.calendar;
    let open = s.agenda.filter_open;
    let hours_apply = p.view != "team" && p.span != "month";
    let row = |id: &'static str,
               label: &'static str,
               on: bool,
               f: fn(&mut cleis_core::settings::CalendarPrefs)| {
        div()
            .id(id)
            .h(px(30.))
            .px(px(8.))
            .flex()
            .items_center()
            .gap(px(8.))
            .rounded(RADIUS_SM)
            .cursor_pointer()
            .hover(|d| d.bg(t.surface_hover))
            .child(crate::ui::tick_box(t, on))
            .child(tr(label))
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.calendar_prefs(f, cx)
            }))
            .test_support()
    };
    let menu = menu_box(t)
        .id("cal-filter-menu")
        .top(px(30.))
        .right_0()
        .w(px(220.))
        .child(row(
            "cal-filter-weekends",
            "Display weekends",
            p.weekends,
            |p| p.weekends = !p.weekends,
        ))
        .when(hours_apply, |d| {
            d.child(row("cal-filter-hours", "Display hours", p.hours, |p| {
                p.hours = !p.hours
            }))
        })
        .child(row("cal-filter-events", "Events", !p.no_events, |p| {
            p.no_events = !p.no_events
        }))
        .child(row("cal-filter-tasks", "Tasks", !p.no_tasks, |p| {
            p.no_tasks = !p.no_tasks
        }))
        .on_hover(cx.listener(|this, over: &bool, _, cx| this.filter_hover(1, *over, cx)))
        .test_support();
    div()
        .relative()
        .child(
            icon_button("cal-filter", t, "filter", false)
                .on_hover(cx.listener(|this, over: &bool, _, cx| this.filter_hover(0, *over, cx)))
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Some(s) = this.session() {
                        s.agenda.filter_open = true;
                    }
                    cx.notify();
                }))
                .test_support(),
        )
        .when(open, |d| {
            d.child(gpui_kit::deferred(crate::ui::drop_in(menu)).with_priority(2))
        })
}

impl CleisApp {
    /// The pointer over the filter's button (`which` 0) or its menu (1): open, or closed a
    /// moment after it has left both.
    pub fn filter_hover(&mut self, which: usize, over: bool, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        s.agenda.filter_over[which] = over;
        if over {
            if !s.agenda.filter_open {
                s.agenda.filter_open = true;
                cx.notify();
            }
            return;
        }
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(180))
                .await;
            this.update(cx, |this, cx| {
                if let Some(s) = this.session()
                    && s.agenda.filter_over == [false, false]
                    && s.agenda.filter_open
                {
                    s.agenda.filter_open = false;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }
}

/// Height of an hour in Week and Day (mockup 66b).
pub const HOUR_H: f32 = 48.;
/// The hours' gutter, left of the days.
pub const GUTTER: f32 = 48.;

/// Start and end (minutes) of an item placed in the hours; `None`: no time (the band above).
fn timed(it: &Item) -> Option<(u16, u16)> {
    let day_end = 24 * 60;
    match it {
        Item::Event(e) => {
            let a = e.start?;
            let b = e.end.filter(|b| *b > a).unwrap_or(a + 60);
            Some((a, b.min(day_end)))
        }
        Item::Task(k) => {
            let a = k.time?;
            let d = k.duration.unwrap_or(30).max(15) as u16;
            Some((a, (a + d).min(day_end)))
        }
        Item::Mirror(m, _) => {
            let a = m.start?;
            let b = m
                .end
                .filter(|b| *b > a)
                .unwrap_or(a + m.minutes.unwrap_or(60) as u16);
            Some((a, b.min(day_end)))
        }
    }
}

/// Items of a day placed side by side where they overlap: (item, from, to, column, columns).
fn hour_lanes<'a>(mut v: Vec<(Item<'a>, u16, u16)>) -> Vec<(Item<'a>, u16, u16, usize, usize)> {
    v.sort_by_key(|(it, a, b)| (*a, std::cmp::Reverse(*b), it.title().to_lowercase()));
    let mut out = vec![];
    let mut cluster: Vec<(Item, u16, u16, usize)> = vec![];
    let mut cluster_end = 0u16;
    let flush = |cluster: &mut Vec<(Item<'a>, u16, u16, usize)>, out: &mut Vec<_>| {
        let n = cluster.iter().map(|c| c.3 + 1).max().unwrap_or(1);
        for (it, a, b, c) in cluster.drain(..) {
            out.push((it, a, b, c, n));
        }
    };
    for (it, a, b) in v {
        if !cluster.is_empty() && a >= cluster_end {
            flush(&mut cluster, &mut out);
        }
        // The first column free at `a`.
        let mut col = 0;
        while cluster.iter().any(|c| c.3 == col && c.2 > a) {
            col += 1;
        }
        cluster_end = if cluster.is_empty() {
            b
        } else {
            cluster_end.max(b)
        };
        cluster.push((it, a, b, col));
    }
    flush(&mut cluster, &mut out);
    out
}

/// The minute under a vertical position in a day's hours (to the quarter below).
fn minute_at(top: f32, y: f32) -> u16 {
    let m = ((y - top) / HOUR_H * 60.).clamp(0., 24. * 60. - 15.);
    ((m as u16) / 15) * 15
}

/// The whole hours a sweep covers (08/12/2026: by the hour, not by the quarter): from the hour
/// under its first point to the end of the hour under its last.
pub(crate) fn swept(a: u16, b: u16) -> (u16, u16) {
    let from = a.min(b) / 60 * 60;
    let to = (a.max(b) / 60 + 1) * 60;
    (from, to.min(24 * 60))
}

/// One change of the calendar to undo: each record as it was before (`None`: it did not exist).
#[derive(Default)]
pub struct UndoStep {
    pub events: Vec<(EventId, Option<Event>)>,
    pub tasks: Vec<(TaskId, Option<Task>)>,
    /// Those of `events` / `tasks` that were in the trash in this state (redo of a deletion).
    pub trashed_events: Vec<EventId>,
    pub trashed_tasks: Vec<TaskId>,
    /// Audit of 09/12 (bug 5): a group of people as it was (`None`: not there).
    pub groups: Vec<(cleis_core::GroupId, Option<cleis_core::work::Group>)>,
    /// My answer to an invitation as it was (the event, me, its space).
    pub replies: Vec<(
        (EventId, cleis_core::MemberId, cleis_core::SpaceId),
        Option<cleis_core::work::Reply>,
    )>,
    /// Audit of 09/12: a calendar subscribed to, as it was (its place in the list), by key.
    pub outside: Vec<(String, Option<(usize, cleis_core::outside::OutsideCal)>)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormKind {
    Event,
    Task,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormMenu {
    Repeat,
    Reminder,
    People,
    /// The project it belongs to (D-156): a row of a project table of the Library.
    Project,
}

/// Mockup 81c-A: a line of the opened card edited in place (the form's own control under it,
/// the form itself not drawn).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Line {
    When,
    People,
    Project,
    Repeat,
    Calendar,
}

/// Mockup 81c-A: the title, the notes and (an event) the place of the opened card, typed in
/// place; for which card, and what they held when last read from it.
pub struct DetailBoxes {
    pub of: Detail,
    pub title: Entity<InputState>,
    pub notes: Entity<TextareaState>,
    pub place: Entity<InputState>,
    pub seen: (String, String, String),
    _subs: Vec<Subscription>,
}

/// The Event or Task form (mockup Cal-New): one dialog, its kind switched at the top while new.
pub struct WorkForm {
    pub kind: FormKind,
    /// The event or the task changed; `None`: a new one.
    pub event: Option<Event>,
    pub task: Option<Task>,
    pub title: Entity<InputState>,
    /// An event's start and end, minutes after midnight; ignored for a whole day.
    pub start: u16,
    pub end: u16,
    pub all_day: bool,
    /// A task's time (`None`: anytime) and its duration (0: none).
    pub time: Option<u16>,
    pub duration: u32,
    /// The time boxes (`spin.rs`).
    pub spins: super::spin::Spins,
    pub notes: Entity<TextareaState>,
    pub search: Entity<InputState>,
    pub day: Option<i64>,
    /// A task's last day (07/12/2026, End date in its date menu, as Notion does).
    pub until: Option<i64>,
    /// The next day picked in the date menu is the end.
    pub picking_end: bool,
    pub repeat: Repeat,
    pub people: Vec<Person>,
    /// A task's names typed for someone who is not a member (D-184).
    pub named: Vec<String>,
    /// The whole organization (the Team calendar).
    pub team: bool,
    pub colour: Colour,
    pub reminder: Option<u16>,
    pub invite: bool,
    pub menu: Option<FormMenu>,
    /// Shown larger, with its notes (⤢).
    pub wide: bool,
    pub error: Option<SharedString>,
    /// Made from a page of the Library (D-154): the page it belongs to, the block that shows
    /// it, and the day and the duration asked for (to place it in the calendar).
    pub page: Option<cleis_core::PageId>,
    pub link_block: Option<String>,
    pub require_when: bool,
    /// The Outlook calendar it goes to (D-163; `None`: my calendar), and a Teams meeting asked.
    pub outside: Option<String>,
    pub teams: bool,
    /// Mockup 59c: the organization whose calendar it goes to (`None`: my calendar), and an
    /// event others see only as a hatched "Busy".
    pub cal: Option<String>,
    pub private: bool,
    /// Mockup 72a: a task's subtasks, written with it; the box of the next one (Enter adds it).
    pub subtasks: Vec<Subtask>,
    pub sub_box: Entity<InputState>,
    /// Mockup 81c-A: opened from a line of the card, not drawn as a dialog.
    pub inline: Option<Line>,
    _subs: Vec<Subscription>,
}

impl WorkForm {
    pub fn editing(&self) -> bool {
        self.event.is_some() || self.task.is_some()
    }
}

/// Today in this computer's time zone.
pub fn today() -> i64 {
    use chrono::Datelike;
    let d = chrono::Local::now().date_naive();
    work::days(i64::from(d.year()), d.month(), d.day())
}

/// Minutes since midnight, here.
fn now_minutes() -> u16 {
    use chrono::Timelike;
    let t = chrono::Local::now().time();
    (t.hour() * 60 + t.minute()) as u16
}

/// `Wed, Dec 2`.
pub fn short_date(day: i64) -> String {
    let (_, m, d) = work::ymd(day);
    crate::trf!(
        "{}, {} {}@@short date",
        tr(work::WEEKDAYS[work::weekday(day) as usize]),
        tr(month_short(m)),
        d
    )
}

/// `Tuesday, December 1`.
pub(super) fn long_date(day: i64) -> String {
    let (_, m, d) = work::ymd(day);
    // French writes the month small inside a date (D-183: « mercredi 2 Décembre »).
    let month = if crate::i18n::is_french() {
        tr(month_long(m)).to_lowercase()
    } else {
        tr(month_long(m)).to_owned()
    };
    crate::trf!(
        "{}, {} {}@@long date",
        tr(work::WEEKDAYS_LONG[work::weekday(day) as usize]),
        month,
        d
    )
}

/// A day as "December 2" (French "2 décembre"): the date under Today, Tomorrow or a weekday.
pub(super) fn month_day(day: i64) -> String {
    let (_, m, d) = work::ymd(day);
    let month = if crate::i18n::is_french() {
        tr(month_long(m)).to_lowercase()
    } else {
        tr(month_long(m)).to_owned()
    };
    crate::trf!("{} {}@@month day", month, d)
}

pub(super) fn month_short(m: u32) -> &'static str {
    [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ][(m as usize + 11) % 12]
}

fn month_long(m: u32) -> &'static str {
    work::MONTHS[(m as usize + 11) % 12]
}

/// The hue of a card's colour; `None` for no colour (D-143).
pub fn hue(t: &Tokens, c: Colour) -> Option<Hsla> {
    let hex = match c {
        Colour::None => return None,
        Colour::Accent => return Some(t.accent_text),
        Colour::Teal => 0x4fc3d1,
        Colour::Purple => 0xa684ff,
        Colour::Blue => 0x7fb0ff,
        Colour::Green => 0x7fd6a3,
        Colour::Orange => 0xf3aa55,
        Colour::Pink => 0xe98bb5,
    };
    Some(fit_contrast(gpui_kit::rgb(hex), t.bg.into(), 3.).into())
}

pub(super) fn colour_name(c: Colour) -> &'static str {
    match c {
        Colour::None => "No colour",
        Colour::Accent => "Accent",
        Colour::Teal => "Teal",
        Colour::Purple => "Purple",
        Colour::Blue => "Blue",
        Colour::Green => "Green",
        Colour::Orange => "Orange",
        Colour::Pink => "Pink",
    }
}

/// A card's body: almost the page, a hint of its colour (29/11, retouched on the canvas).
pub(super) fn card_body(t: &Tokens, c: Option<Hsla>) -> Hsla {
    let base = mix(t.bg.into(), t.surface.into(), 0.5);
    match c {
        Some(h) => mix(base, h.into(), 0.95).into(),
        None => base.into(),
    }
}

/// A card under the pointer: a little more of its colour (request of 15/12/2026, 11:40).
pub(super) fn card_hover(t: &Tokens, c: Option<Hsla>) -> Hsla {
    let base = mix(t.bg.into(), t.surface.into(), 0.5);
    match c {
        Some(h) => mix(base, h.into(), 0.9).into(),
        None => mix(base, t.surface_hover.into(), 0.5).into(),
    }
}

/// The colour of every "From Cleis" line (D-133: one colour, that of the layers).
fn from_cleis(t: &Tokens) -> Hsla {
    fit_contrast(gpui_kit::rgb(0xd39a5b), t.bg.into(), 3.).into()
}

fn person_avatar(s: &Session, t: &Tokens, p: &Person, size: f32) -> Div {
    match p {
        Person::Contact(id) => match s.contacts.iter().find(|c| c.id == *id) {
            Some(c) => contact_avatar(t, c, size),
            None => avatar(t, "?", size),
        },
        Person::Member(id) => {
            let m = s.all_orgs().find_map(|o| {
                o.state
                    .as_ref()?
                    .members
                    .iter()
                    .find(|m| m.id == *id)
                    .cloned()
            });
            match m {
                Some(m) => match m.photo.as_deref().and_then(photo_image) {
                    Some(img) => div()
                        .flex_none()
                        .size(px(size))
                        .rounded_full()
                        .overflow_hidden()
                        .border_1()
                        .border_color(t.line_strong)
                        .child(gpui_kit::img(img).size(px(size)).rounded_full()),
                    None => avatar(t, &crate::org::initials(&m.name), size),
                },
                None => avatar(t, "?", size),
            }
        }
    }
}

pub(super) fn person_name(s: &Session, p: &Person) -> String {
    let found = match p {
        // A contact in the trash keeps its name (D-183: it read « Someone »).
        Person::Contact(id) => s
            .contacts
            .iter()
            .find(|c| c.id == *id)
            .map(|c| c.display_name())
            .or_else(|| {
                s.contact_trash
                    .iter()
                    .find(|c| c.id == *id)
                    .map(|c| crate::trf!("{} (in the trash)", c.display_name()))
            }),
        Person::Member(id) => s.all_orgs().find_map(|o| {
            o.state
                .as_ref()?
                .members
                .iter()
                .find(|m| m.id == *id)
                .map(|m| m.name.clone())
        }),
    };
    found.unwrap_or_else(|| tr("Someone").into())
}

/// Overlapping avatars (at most three) at the end of a card: photos, or initials small enough
/// to read at 16 px.
pub(super) fn faces(s: &Session, t: &Tokens, people: &[Person]) -> Div {
    faces_named(s, t, people, &[])
}

/// The faces, then the names typed (their initials, D-184).
pub(super) fn faces_named(s: &Session, t: &Tokens, people: &[Person], named: &[String]) -> Div {
    let mut d = div().flex().flex_none();
    let mut n = 0;
    for p in people.iter().take(3) {
        d = d.child(tiny_face(s, t, p).when(n > 0, |d| d.ml(px(-4.))));
        n += 1;
    }
    for name in named.iter().take(3usize.saturating_sub(n)) {
        d = d.child(initials_face(t, name).when(n > 0, |d| d.ml(px(-4.))));
        n += 1;
    }
    d
}

fn initials_face(t: &Tokens, name: &str) -> Div {
    div()
        .flex_none()
        .size(px(16.))
        .rounded_full()
        .border_1()
        .border_color(t.bg)
        .bg(t.surface_active)
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(7.))
        .line_height(px(8.))
        .font_weight(W_STRONG)
        .text_color(t.text)
        .child(crate::org::initials(name))
}

pub(super) fn tiny_face(s: &Session, t: &Tokens, p: &Person) -> Div {
    face_sized(s, t, p, 16.)
}

/// A person's face at `size` px: the photo fills the ring, the initials grow with it
/// (03/12/2026: a face resized from outside kept a 16 px photo, off centre, in a larger ring).
pub(super) fn face_sized(s: &Session, t: &Tokens, p: &Person, size: f32) -> Div {
    let photo = match p {
        Person::Contact(id) => s
            .contacts
            .iter()
            .find(|c| c.id == *id)
            .and_then(|c| c.photo.clone()),
        Person::Member(id) => s.all_orgs().find_map(|o| {
            o.state
                .as_ref()?
                .members
                .iter()
                .find(|m| m.id == *id)
                .and_then(|m| m.photo.clone())
        }),
    };
    let ring = div()
        .flex_none()
        .size(px(size))
        .rounded_full()
        .overflow_hidden()
        .border_1()
        .border_color(t.bg);
    match photo.as_deref().and_then(photo_image) {
        Some(img) => ring.child(gpui_kit::img(img).size_full().rounded_full()),
        None => ring
            .bg(t.surface_active)
            .flex()
            .items_center()
            .justify_center()
            .text_size(px((size * 0.44).max(7.)))
            .line_height(px((size * 0.5).max(8.)))
            .font_weight(W_STRONG)
            .text_color(t.text)
            .child(crate::org::initials(&person_name(s, p))),
    }
}

// ---------- what a day holds ----------

/// One thing drawn in a day.
#[derive(Clone, Copy)]
pub(super) enum Item<'a> {
    Event(&'a Event),
    Task(&'a Task),
    /// A shown colleague's published item (read-only).
    Mirror(&'a cleis_core::work::MirrorItem, cleis_core::MemberId),
}

impl<'a> Item<'a> {
    fn time(&self) -> Option<u16> {
        match self {
            Item::Event(e) => e.start,
            Item::Task(t) => t.time,
            Item::Mirror(m, _) => m.start,
        }
    }
    fn title(&self) -> &'a str {
        match self {
            Item::Event(e) => &e.title,
            Item::Task(t) => &t.title,
            Item::Mirror(m, _) => &m.title,
        }
    }
    /// First and last day.
    fn span(&self) -> (i64, i64) {
        match self {
            Item::Event(e) => (e.day, e.end_day.max(e.day)),
            Item::Task(t) => (t.day.unwrap_or(0), t.last_day().unwrap_or(0)),
            Item::Mirror(m, _) => (m.day, m.end_day.max(m.day)),
        }
    }
    fn long(&self) -> bool {
        let (a, b) = self.span();
        b > a
    }
    fn key(&self) -> String {
        match self {
            Item::Event(e) => format!("ev-{}", e.id),
            Item::Task(t) => format!("tk-{}", t.id),
            Item::Mirror(m, who) => format!("mi-{who}-{}-{}", m.day, m.start.unwrap_or(0)),
        }
    }
}

/// Everything the grid shows (D-131): mine, the Team calendar's, the people shown.
/// The calendar shown alone (mockup 65b).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Solo {
    /// My calendar: what is written in it (not the organization's, not an account's).
    Mine,
    /// The organization's Team calendar.
    Team,
    /// A colleague.
    Person(cleis_core::MemberId),
    /// An Outlook or Google calendar, or a link (its key).
    Outside(String),
}

/// Whether a shown event belongs to the calendar shown alone.
fn in_solo(s: &Session, e: &Event, solo: &Solo) -> bool {
    use super::agenda_org::is_calendar;
    // 07/12/2026 (user's request): an event of the organization I am in shows with My
    // calendar as with Team; Team shows the organization's calendar (not only its Team events).
    match solo {
        Solo::Mine => {
            e.outside.is_none()
                && (!is_calendar(&s.agenda, e.space)
                    || super::agenda_org::me_in(s, e.space).is_some_and(|m| e.involves(m)))
        }
        Solo::Team => e.outside.is_none() && is_calendar(&s.agenda, e.space),
        Solo::Person(m) => e.involves(*m),
        Solo::Outside(key) => e.outside.as_ref().is_some_and(|o| &o.calendar == key),
    }
}

impl CleisApp {
    /// A click on a calendar's name: shown alone, or everything again (mockup 65b).
    pub fn calendar_solo(&mut self, solo: Solo, cx: &mut Context<Self>) {
        if let Some(s) = self.session() {
            s.agenda.fade = Some((std::time::Instant::now(), shown_keys(s)));
            s.agenda.solo = if s.agenda.solo.as_ref() == Some(&solo) {
                None
            } else {
                Some(solo)
            };
        }
        cx.notify();
    }
}

pub(super) struct Shown<'a> {
    pub events: Vec<&'a Event>,
    pub tasks: Vec<&'a Task>,
    pub mirrors: Vec<(&'a cleis_core::work::MirrorItem, cleis_core::MemberId)>,
    /// Cards no longer shown, drawn while they fade out (`Item::key`), and since when.
    pub leaving: std::collections::HashSet<String>,
    pub left_at: Option<std::time::Instant>,
}

/// What the week and the month draw: what is shown, plus the cards a filter just took away,
/// a moment more while they fade out (11/12/2026).
pub(super) fn drawn<'a>(s: &'a Session) -> Shown<'a> {
    let mut out = shown(s);
    // 11/12/2026: the cards a filter just took away stay a moment, fading out.
    if let Some((at, before)) = &s.agenda.fade
        && at.elapsed().as_millis() < u128::from(crate::ui::FADE_MS)
    {
        let now: std::collections::HashSet<String> = out
            .events
            .iter()
            .map(|e| Item::Event(e).key())
            .chain(out.tasks.iter().map(|k| Item::Task(k).key()))
            .collect();
        for e in &s.agenda.events {
            let k = Item::Event(e).key();
            if before.contains(&k) && !now.contains(&k) {
                out.events.push(e);
                out.leaving.insert(k);
            }
        }
        for t in &s.agenda.tasks {
            let k = Item::Task(t).key();
            if before.contains(&k) && !now.contains(&k) {
                out.tasks.push(t);
                out.leaving.insert(k);
            }
        }
        out.left_at = Some(*at);
    }
    out
}

/// The titles the grid draws, fading cards included (the tests).
pub fn drawn_titles(s: &Session) -> Vec<String> {
    drawn(s).events.iter().map(|e| e.title.clone()).collect()
}

/// The keys of the cards shown now (events and tasks), before a filter changes.
pub(super) fn shown_keys(s: &Session) -> std::collections::HashSet<String> {
    let sh = shown(s);
    sh.events
        .iter()
        .map(|e| Item::Event(e).key())
        .chain(sh.tasks.iter().map(|k| Item::Task(k).key()))
        .collect()
}

pub(super) fn shown<'a>(s: &'a Session) -> Shown<'a> {
    use super::agenda_org::{shown_mirrors, shown_people, shows_event, shows_task};
    let people = shown_people(s);
    let ui = &s.agenda;
    // A card being dragged is drawn where it would land.
    let pe = ui.preview_event.as_ref();
    let pt = ui.preview_task.as_ref();
    let mut out = Shown {
        events: ui
            .events
            .iter()
            .map(|e| match pe {
                Some(p) if p.id == e.id => p,
                _ => e,
            })
            .filter(|e| shows_event(s, e, &people))
            .filter(|e| ui.solo.as_ref().is_none_or(|so| in_solo(s, e, so)))
            // Mockup 73f: a shared mailbox's events are lines of the Team view only.
            .filter(|e| {
                !e.outside
                    .as_ref()
                    .is_some_and(|r| cleis_core::mailbox::is_mailbox_calendar(&r.calendar))
            })
            .collect(),
        tasks: ui
            .tasks
            .iter()
            .map(|k| match pt {
                Some(p) if p.id == k.id => p,
                _ => k,
            })
            .filter(|t| shows_task(s, t, &people))
            .filter(|t| match &ui.solo {
                None => true,
                Some(Solo::Mine) => {
                    !super::agenda_org::is_calendar(&s.agenda, t.space)
                        || super::agenda_org::me_in(s, t.space).is_some_and(|m| t.done_by(m))
                }
                Some(Solo::Team) => super::agenda_org::is_calendar(&s.agenda, t.space),
                Some(Solo::Person(m)) => t.done_by(*m),
                Some(_) => false,
            })
            .collect(),
        mirrors: Vec::new(),
        leaving: Default::default(),
        left_at: None,
    };
    // 07/12/2026: one Outlook / Google meeting in several of my calendars (mine and a
    // group's) shown once.
    let mut twice = std::collections::HashSet::new();
    out.events.retain(|e| {
        e.outside.is_none()
            || twice.insert((
                e.day,
                e.end_day,
                e.start,
                e.end,
                e.title.trim().to_lowercase(),
            ))
    });
    // 07/12/2026: a colleague's meeting shown once — not again when I am in it too (my own
    // copy is shown), nor once per person or per calendar it sits in.
    let mut seen = std::collections::HashSet::new();
    let mirrors: Vec<_> = shown_mirrors(s, &people)
        .into_iter()
        .filter(|m| match &ui.solo {
            None => true,
            Some(Solo::Person(p)) => m.member == *p,
            Some(_) => false,
        })
        .flat_map(|m| m.items.iter().map(move |i| (i, m.member)))
        .filter(|(i, who)| {
            let named = !i.title.is_empty();
            if named
                && out.events.iter().any(|e| {
                    e.on(i.day)
                        && e.start == i.start
                        && e.title.trim().eq_ignore_ascii_case(i.title.trim())
                })
            {
                return false;
            }
            let key = if named {
                (
                    None,
                    i.day,
                    i.start,
                    i.end_day,
                    i.title.trim().to_lowercase(),
                )
            } else {
                (Some(*who), i.day, i.start, i.end_day, String::new())
            };
            seen.insert(key)
        })
        .collect();
    out.mirrors = mirrors;
    // The filter's Tasks unticked (07/12/2026): events only, mine and the others'.
    if s.prefs.calendar.no_tasks {
        out.tasks.clear();
        out.mirrors.retain(|(i, _)| !i.is_task());
    }
    // Events unticked: tasks only.
    if s.prefs.calendar.no_events {
        out.events.clear();
        out.mirrors.retain(|(i, _)| i.is_task());
    }
    out
}

/// The titles of the events the grid shows (the tests).
pub fn shown_titles(s: &Session) -> Vec<String> {
    shown(s).events.iter().map(|e| e.title.clone()).collect()
}

/// What starts or runs on `day`.
fn on_day<'a>(sh: &Shown<'a>, day: i64) -> Vec<Item<'a>> {
    let mut v: Vec<Item> = sh
        .events
        .iter()
        .filter(|e| e.on(day))
        .map(|e| Item::Event(e))
        .chain(sh.tasks.iter().filter(|t| t.on(day)).map(|t| Item::Task(t)))
        .chain(
            sh.mirrors
                .iter()
                .filter(|(m, _)| (m.day..=m.end_day.max(m.day)).contains(&day))
                .map(|(m, w)| Item::Mirror(m, *w)),
        )
        .collect();
    v.sort_by_key(|i| {
        (
            !matches!(i, Item::Event(e) if e.start.is_none()),
            i.time().is_none(),
            i.time(),
            i.title().to_lowercase(),
        )
    });
    v
}

/// The dates Cleis knows between two days, as the sidebar's layers ask.
pub fn marks(s: &Session, from: i64, to: i64) -> Vec<Mark> {
    let p = &s.prefs.calendar;
    let mut m = Vec::new();
    if p.renewals && !p.off.contains("renewals") {
        m.extend(work::renewals(&s.entries, from, to));
    }
    if p.birthdays && !p.off.contains("birthdays") {
        m.extend(work::birthdays(&s.contacts, from, to));
    }
    // The Library's tables with dates, ticked (30/11/2026): their rows on their day.
    for (table, _, field) in dated_tables(s) {
        let key = format!("table:{table}");
        if p.off.contains(&key) || !p.tables.contains(&key) {
            continue;
        }
        for (id, r) in &s.library.nodes {
            if r.meta.parent != Some(table) || r.meta.trashed.is_some() {
                continue;
            }
            if let Some(cleis_core::library::Cell::Date(d)) = r.cells.get(&field)
                && (from..=to).contains(d)
            {
                m.push(Mark {
                    day: *d,
                    kind: MarkKind::Row,
                    title: super::library::title_of(&s.library, *id),
                    entry: None,
                    contact: None,
                    price: None,
                    page: Some(*id),
                    table: Some(table),
                });
            }
        }
    }
    m.sort_by(|a, b| (a.day, a.kind, &a.title).cmp(&(b.day, b.kind, &b.title)));
    m
}

/// The Library's tables switched to the Calendar (10/12/2026, user's request: the switch "Dates
/// in the Calendar" of a table's settings, off unless turned on): (table, name, date column), by
/// name. Each may be a layer From Cleis.
pub fn dated_tables(s: &Session) -> Vec<(cleis_core::PageId, String, String)> {
    use cleis_core::library::{FieldKind, NodeKind};
    let lib = &s.library;
    let mut v = vec![];
    for (id, n) in &lib.nodes {
        if n.meta.kind != NodeKind::Table || n.meta.trashed.is_some() || n.meta.template {
            continue;
        }
        let Some(want) = &n.meta.calendar else {
            continue;
        };
        let Some(f) = n
            .fields
            .iter()
            .find(|f| &f.id == want && f.kind == FieldKind::Date)
        else {
            continue;
        };
        v.push((*id, super::library::title_of(lib, *id), f.id.clone()));
    }
    v.sort_by_key(|a| a.1.to_lowercase());
    v
}

pub(crate) fn mark_icon(k: MarkKind) -> &'static str {
    match k {
        MarkKind::Renewal => "key",
        MarkKind::Birthday => "gift",
        MarkKind::Row => "table",
    }
}

fn mark_text(m: &Mark) -> String {
    match (m.kind, &m.price) {
        (MarkKind::Renewal, Some(p)) => {
            crate::trf!("{} renews · {}", m.title, crate::format::money(p, true))
        }
        (MarkKind::Renewal, None) => crate::trf!("{} renews", m.title),
        (MarkKind::Birthday, _) => crate::trf!("{}'s birthday", m.title),
        (MarkKind::Row, _) => m.title.clone(),
    }
}

/// The days shown: the week (Monday first) with or without its weekend, the day, or the month's
/// weeks.
/// The span of the view shown: the grid's, or My Tasks' own.
pub(super) fn span_of(s: &Session) -> &str {
    &s.prefs.calendar.span
}

pub fn shown_days(s: &Session) -> Vec<i64> {
    let ui = &s.agenda;
    let p = &s.prefs.calendar;
    match span_of(s) {
        "day" => vec![ui.day],
        "month" => {
            let (y, m, _) = work::ymd(ui.day);
            let first = work::days(y, m, 1);
            let last = first + i64::from(work::month_len(y, m)) - 1;
            let start = work::week_start(first);
            let end = work::week_start(last) + 6;
            (start..=end)
                .filter(|d| p.weekends || work::weekday(*d) < 5)
                .collect()
        }
        _ => {
            let start = week_of(s);
            (start..start + 7)
                .filter(|d| p.weekends || work::weekday(*d) < 5)
                .collect()
        }
    }
}

/// The Monday of the week shown: on a Saturday or a Sunday with the weekends hidden, the coming
/// week (the one that ended is behind).
pub fn week_of(s: &Session) -> i64 {
    let day = s.agenda.day;
    let start = work::week_start(day);
    if !s.prefs.calendar.weekends && work::weekday(day) >= 5 {
        start + 7
    } else {
        start
    }
}

// ---------- the page ----------

/// The narrowest the days may be beside the sidebar and the panel.
const DAYS_MIN: f32 = 560.;
/// The calendar's bar folded as far as it goes, still on one line (D-183).
const BAR_MIN: f32 = 700.;

/// How the calendar fits its window (small screens, 30/11/2026).
pub struct Fit {
    /// The sidebar is drawn (asked for, and room for it).
    pub sidebar: bool,
    /// The panel on the right lies over the days instead of beside them.
    pub overlay: bool,
    /// The width of the days and their bar.
    pub room: f32,
}

/// The sidebar's width, as dragged (D-161).
pub fn side_w(s: &Session) -> f32 {
    f32::from(crate::ui::panel_width(s, "cal-side", px(SIDE_W)))
}

/// The panel's width (Today, My tasks), as dragged.
pub fn panel_w(s: &Session) -> f32 {
    f32::from(crate::ui::panel_width(s, "cal-panel", px(PANEL_W)))
}

pub fn fit(s: &Session) -> Fit {
    let p = &s.prefs.calendar;
    let detail = s.agenda.detail.is_some();
    let panel = if detail {
        DETAIL_W
    } else if p.panel {
        panel_w(s)
            + if s.agenda.task.is_some() {
                DETAIL_W
            } else {
                0.
            }
    } else {
        0.
    };
    // The sidebar gives way first (it comes back by itself when the window widens), then the
    // panel goes over the days.
    let side = side_w(s);
    // D-183: the bar on one line counts too (its narrowest form, about 700 px).
    let sidebar = p.sidebar && s.win_w - side - panel >= DAYS_MIN.max(BAR_MIN);
    let beside = s.win_w - if sidebar { side } else { 0. };
    let overlay = panel > 0. && beside - panel < DAYS_MIN;
    Fit {
        sidebar,
        overlay,
        room: if overlay { beside } else { beside - panel },
    }
}

/// The panel over the days (its shadow on them).
fn over(panel: AnyElement, t: &Tokens) -> AnyElement {
    div()
        .absolute()
        .top_0()
        .bottom_0()
        .right_0()
        .flex()
        .shadow_lg()
        .border_l_1()
        .border_color(t.line_strong)
        .occlude()
        .child(panel)
        .into_any_element()
}

/// Mockup 66c: a calendar a card can move to.
#[derive(Clone, PartialEq, Debug)]
pub enum MoveTarget {
    /// My calendar (the vault's own).
    Mine,
    /// An organization's Team Planning (its key).
    Org(String),
    /// A calendar of an account (its key in Settings › Calendar).
    Outside(String),
}

impl MoveTarget {
    /// A key for ids (no translated text).
    pub fn key(&self) -> String {
        match self {
            MoveTarget::Mine => "mine".into(),
            MoveTarget::Org(k) => format!("org-{k}"),
            MoveTarget::Outside(k) => format!("out-{k}"),
        }
    }
}

/// Mockup 66c: where a card can go — My calendar, each organization's Team Planning, and (an
/// event) the accounts' calendars Cleis can write to: (target, name, account, colour).
pub fn move_targets(
    s: &Session,
    t: &Tokens,
    event: bool,
) -> Vec<(MoveTarget, String, Option<String>, Option<gpui_kit::Hsla>)> {
    let mut v = Vec::new();
    if !s.prefs.calendar.no_local {
        v.push((MoveTarget::Mine, tr("My calendar").to_owned(), None, None));
    }
    for o in s.all_orgs() {
        v.push((
            MoveTarget::Org(o.m.key()),
            format!("{} — {}", tr("Team Planning"), o.m.name),
            None,
            None,
        ));
    }
    if event {
        for c in s
            .prefs
            .calendar
            .outside
            .iter()
            .filter(|c| c.used && c.writable() && c.is_account())
        {
            v.push((
                MoveTarget::Outside(c.key.clone()),
                c.label().to_owned(),
                c.account().map(str::to_owned),
                super::outside::cal_hue(t, c),
            ));
        }
    }
    v
}

/// Mockup 66c: the calendar a card is in.
pub fn target_of(s: &Session, event: Option<EventId>, task: Option<TaskId>) -> Option<MoveTarget> {
    let (space, outside) = match (event, task) {
        (Some(id), _) => {
            let e = s.agenda.events.iter().find(|e| e.id == id)?;
            (e.space, e.outside.as_ref().map(|r| r.calendar.clone()))
        }
        (_, Some(id)) => (s.agenda.tasks.iter().find(|k| k.id == id)?.space, None),
        _ => return None,
    };
    if let Some(k) = outside {
        return Some(MoveTarget::Outside(k));
    }
    if super::agenda_org::is_calendar(&s.agenda, space) {
        return s.org_of(space).map(|o| MoveTarget::Org(o.m.key()));
    }
    Some(MoveTarget::Mine)
}

impl CleisApp {
    /// Mockup 66c: a card (or the cards picked with it) moved to another calendar: made there
    /// with a new id, erased where it was (an account's event deleted there too); one Ctrl+Z
    /// puts everything back.
    pub fn move_work_to(
        &mut self,
        event: Option<EventId>,
        task: Option<TaskId>,
        to: MoveTarget,
        cx: &mut Context<Self>,
    ) {
        let space = match &to {
            MoveTarget::Org(k) => match self.ensure_calendar(k, cx) {
                Some(sp) => Some(sp),
                None => {
                    if let Some(s) = self.session() {
                        s.toast =
                            Some(tr("An admin opens the organization's calendar first").into());
                    }
                    cx.notify();
                    return;
                }
            },
            _ => None,
        };
        let Some(s) = self.session() else { return };
        let space = space.unwrap_or_else(|| s.vault.home_space());
        // The cards picked with it move with it.
        let mut cards = vec![(event, task)];
        if s.agenda.several.contains(&(event, task)) {
            cards = s.agenda.several.clone();
        }
        let me = s.org_of(space).and_then(|o| o.me()).map(|m| m.id);
        let mut step = UndoStep::default();
        let mut moved = 0usize;
        let mut failed = None;
        let mut keep: Option<Detail> = None;
        for (ev, tk) in cards {
            if target_of(s, ev, tk).as_ref() == Some(&to) {
                continue;
            }
            if let Some(id) = ev
                && let Some(old) = s.agenda.events.iter().find(|e| e.id == id).cloned()
            {
                if super::outside::cal_of(s, &old).is_some_and(|c| !c.writable()) {
                    continue;
                }
                let mut e = old.clone();
                e.id = EventId::new();
                e.space = space;
                e.author = me.or(e.author);
                e.updated = cleis_core::now();
                e.outside = match &to {
                    MoveTarget::Outside(k) => Some(cleis_core::outside::OutsideRef {
                        calendar: k.clone(),
                        teams: false,
                        ..Default::default()
                    }),
                    _ => None,
                };
                // Its replies stay with the old one (a new meeting elsewhere).
                let pending = old.outside.as_ref().is_some_and(|r| !r.id.is_empty());
                step.events.push((old.id, Some(old.clone())));
                step.events.push((e.id, None));
                let r = s.vault.put_event(&e).and_then(|_| {
                    if pending {
                        s.vault.delete_event(old.id)
                    } else {
                        s.vault.purge_event(old.id)
                    }
                });
                if let Err(x) = r {
                    failed = Some(x.to_string());
                    continue;
                }
                if pending {
                    s.agenda.trash_events.push(old.clone());
                }
                if s.agenda.detail == Some(Detail::Event(old.id)) {
                    keep = Some(Detail::Event(e.id));
                }
                s.agenda.events.retain(|x| x.id != old.id);
                s.agenda.events.push(e);
                moved += 1;
            } else if let Some(id) = tk
                && let Some(old) = s.agenda.tasks.iter().find(|k| k.id == id).cloned()
                && !matches!(to, MoveTarget::Outside(_))
            {
                let mut k = old.clone();
                k.id = TaskId::new();
                k.space = space;
                k.author = me.or(k.author);
                k.updated = cleis_core::now();
                step.tasks.push((old.id, Some(old.clone())));
                step.tasks.push((k.id, None));
                if let Err(x) = s
                    .vault
                    .put_task(&k)
                    .and_then(|_| s.vault.purge_task(old.id))
                {
                    failed = Some(x.to_string());
                    continue;
                }
                if s.agenda.task == Some(old.id) {
                    s.agenda.task = Some(k.id);
                }
                if s.agenda.detail == Some(Detail::Task(old.id)) {
                    keep = Some(Detail::Task(k.id));
                }
                s.agenda.tasks.retain(|x| x.id != old.id);
                s.agenda.tasks.push(k);
                moved += 1;
            }
        }
        if moved > 0 {
            s.agenda.redo.clear();
            s.agenda.undo.push(step);
            s.agenda.several.clear();
            // Mockup 81c-A: the card moved from its own line stays open, on the new one.
            s.agenda.detail = keep;
            s.agenda.mirror_dirty = true;
        }
        s.toast = Some(match failed {
            Some(e) => crate::trf!("Not saved: {}", e).into(),
            None => tr("Moved · Ctrl+Z to undo").into(),
        });
        cx.notify();
    }
}

/// The first calendar of an account that takes new events, used in Cleis.
fn first_writable(s: &Session) -> Option<String> {
    s.prefs
        .calendar
        .outside
        .iter()
        .find(|c| c.used && c.writable())
        .map(|c| c.key.clone())
}

/// Mockup 66a: somewhere to write a new event (or task): the local calendar, an
/// organization's, or (an event) a calendar of an account.
pub fn can_write(s: &Session, kind: FormKind) -> bool {
    !s.prefs.calendar.no_local
        || s.org.is_some()
        || (kind == FormKind::Event && first_writable(s).is_some())
}

/// Mockup 66a: no calendar at all yet (no local one, no organization, nothing connected).
pub fn no_calendar(s: &Session) -> bool {
    s.prefs.calendar.no_local
        && s.all_orgs().next().is_none()
        && !s.prefs.calendar.outside.iter().any(|c| c.used)
}

/// Mockup 66a (validated 07/12/2026, 14:59: a plain grey ground, small buttons, colour on
/// hover only): no calendar yet; make a local one or connect one.
fn no_calendar_view(s: &Session, t: &Tokens, cx: &mut Context<CleisApp>) -> impl IntoElement {
    let small = |id: &'static str, label: &'static str| {
        div()
            .id(id)
            .h(px(28.))
            .px(px(10.))
            .flex()
            .items_center()
            .gap(px(6.))
            .rounded(RADIUS_SM)
            .border_1()
            .border_color(t.line)
            .text_size(TEXT_SM)
            .text_color(t.text_muted)
            .cursor_pointer()
            .hover(|d| {
                d.bg(t.primary)
                    .border_color(t.primary)
                    .text_color(t.primary_ink)
            })
            .child(icon("plus", 12., t.text_muted))
            .child(tr(label))
    };
    let open = s.agenda.connect_menu;
    div()
        .id("cal-none")
        .flex_1()
        .min_w_0()
        .min_h_0()
        // 15:37: the calendar's own dark ground, not a lighter grey.
        .flex()
        .items_center()
        .justify_center()
        .child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(12.))
                .child(icon("calendar", 22., t.text_faint))
                .child(
                    div()
                        .text_color(t.text_muted)
                        .font_weight(W_MEDIUM)
                        .child(tr("No calendar yet")),
                )
                .child(
                    div()
                        .flex()
                        .gap(px(8.))
                        .child(
                            small("cal-none-local", "Create a local calendar")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.calendar_prefs(|p| p.no_local = false, cx)
                                }))
                                .test_support(),
                        )
                        .child(
                            div()
                                .relative()
                                .child(
                                    small("cal-none-connect", "Connect a calendar")
                                        .tooltip(tip(tr("Outlook, Google, or a calendar link")))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            cx.stop_propagation();
                                            if let Some(s) = this.session() {
                                                s.agenda.connect_menu = !s.agenda.connect_menu;
                                            }
                                            cx.notify();
                                        }))
                                        .test_support(),
                                )
                                .when(open, |d| {
                                    d.child(popup_below(
                                        menu_in("cal-connect-menu", connect_menu(t, cx)),
                                        px(28.),
                                    ))
                                }),
                        ),
                ),
        )
        .test_support()
}

/// Microsoft, Google or a link (mockups 66a, 66d).
pub fn connect_menu(t: &Tokens, cx: &mut Context<CleisApp>) -> Div {
    use cleis_core::outside::Provider;
    let row = |id: &'static str, ic: &'static str, label: &'static str| {
        menu_item(id, t, Some(ic), tr(label), false)
    };
    menu_box(t)
        .relative()
        .w(px(230.))
        .child(
            row("cal-connect-ms", "mail", "Microsoft (Outlook, Teams)")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.close_connect_menu(cx);
                    this.connect_account(Provider::Microsoft, "", cx)
                }))
                .test_support(),
        )
        .child(
            row("cal-connect-google", "globe", "Google")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.close_connect_menu(cx);
                    this.connect_account(Provider::Google, "", cx)
                }))
                .test_support(),
        )
        .child(
            row("cal-connect-link", "link", "Subscribe to a link…")
                .on_click(cx.listener(|this, _, window, cx| {
                    this.close_connect_menu(cx);
                    this.open_subscribe(window, cx)
                }))
                .test_support(),
        )
}

impl CleisApp {
    pub fn close_connect_menu(&mut self, cx: &mut Context<Self>) {
        if let Some(s) = self.session() {
            s.agenda.connect_menu = false;
        }
        cx.notify();
    }

    /// Mockup 66d: My calendar deleted — its events and tasks deleted for good (the
    /// accounts' calendars and Team Planning stay); one can be made again.
    pub fn delete_local_calendar(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let events: Vec<_> = s
            .agenda
            .events
            .iter()
            .filter(|e| e.outside.is_none() && !super::agenda_org::is_calendar(&s.agenda, e.space))
            .map(|e| e.id)
            .collect();
        let tasks: Vec<_> = s
            .agenda
            .tasks
            .iter()
            .filter(|k| !super::agenda_org::is_calendar(&s.agenda, k.space))
            .map(|k| k.id)
            .collect();
        let mut failed = None;
        for id in &events {
            if let Some(e) = s.agenda.events.iter().find(|e| e.id == *id).cloned() {
                crate::outlook::event_copy_gone(s, &e);
            }
            if let Err(e) = s.vault.purge_event(*id) {
                failed = Some(e.to_string());
            }
        }
        for id in &tasks {
            if let Some(k) = s.agenda.tasks.iter().find(|k| k.id == *id).cloned() {
                crate::outlook::task_copy_gone(s, &k);
            }
            if let Err(e) = s.vault.purge_task(*id) {
                failed = Some(e.to_string());
            }
        }
        s.agenda.events.retain(|e| !events.contains(&e.id));
        s.agenda.tasks.retain(|k| !tasks.contains(&k.id));
        if s.agenda.solo == Some(Solo::Mine) {
            s.agenda.solo = None;
        }
        s.agenda.mirror_dirty = true;
        s.toast = Some(match failed {
            None => tr("My calendar deleted").into(),
            Some(e) => crate::trf!("Not saved: {}", e).into(),
        });
        self.calendar_prefs(|p| p.no_local = true, cx);
    }
}

/// The span and view shown (with the week-ends), and the period: another one and the whole
/// grid changes.
fn view_period(s: &Session) -> (u64, i64) {
    use std::hash::{Hash, Hasher};
    let p = &s.prefs.calendar;
    let period = match p.span.as_str() {
        "month" => {
            let (y, m, _) = work::ymd(s.agenda.day);
            y * 12 + m as i64
        }
        "day" => s.agenda.day,
        _ => week_of(s),
    };
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (&p.span, &p.view, p.weekends).hash(&mut h);
    (h.finish(), period)
}

pub fn page(s: &Session, t: &Tokens, window: &Window, cx: &mut Context<CleisApp>) -> Div {
    // Another period or view: the whole grid changes, nothing in it fades on its own
    // (11/12/2026); before the cards are drawn.
    let vp = view_period(s);
    if s.agenda.flip_for.get() != vp {
        s.agenda.flip_for.set(vp);
        s.agenda.flip.cold();
        s.agenda.month_flip.cold();
        s.agenda.team_flip.cold();
    }
    let p = &s.prefs.calendar;
    let team_view = p.view == "team";
    let center: AnyElement = if no_calendar(s) {
        no_calendar_view(s, t, cx).into_any_element()
    } else if let Some(o) = super::org::pin_shown(s) {
        // Mockup 67a: its organization locked, its Team Planning clicked: its card.
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .child(super::org::pin_card(o, t, window, cx))
            .into_any_element()
    } else if !s.agenda.query.trim().is_empty() {
        cal_results(s, t, cx).into_any_element()
    } else if p.view == "time" && crate::billing::space(s).is_some() {
        // Lot 70 (mockup 70f): each person's time per project.
        super::bill_projects::time_view(s, &shown_days(s), t, cx).into_any_element()
    } else if team_view {
        // The month is too wide for a line per person: its weeks one by one.
        let days: Vec<i64> = if p.span == "day" {
            vec![s.agenda.day]
        } else {
            let w = week_of(s);
            (w..w + 7)
                .filter(|d| p.weekends || work::weekday(*d) < 5)
                .collect()
        };
        super::agenda_org::team_view(s, &days, t, cx).into_any_element()
    } else if p.span == "month" {
        month(s, t, cx).into_any_element()
    } else {
        week(s, t, cx).into_any_element()
    };
    let status = if team_view {
        tr("Calendar — team")
    } else {
        match p.span.as_str() {
            "day" => tr("Calendar — day"),
            "month" => tr("Calendar — month"),
            _ => tr("Calendar — week"),
        }
    };
    let main_focus = s.main_focus.clone();
    let fit = fit(s);
    // The panel on the right (30/11/2026): Today, the next event, My tasks; a task clicked
    // widens it, its subtasks beside the list. A card clicked shows its detail in its place.
    // The right panel and a card shown share one window (01/12/2026): going from one to the
    // other, its width glides from the one to the other; nothing comes in again.
    // D-184: the Team view keeps it (its tasks: mine and the people shown).
    let shared = p.panel;
    let side: Option<AnyElement> = match (shared, s.agenda.detail.is_some()) {
        (false, true) => detail_panel(s, t, window, cx),
        // Hidden: it slides out first (01/12/2026).
        (false, false) => crate::ui::leaving(s, "cal-panel").map(|since| {
            crate::ui::side_out(
                "cal-panel",
                since,
                true,
                panel_w(s),
                panel(s, t, window, cx),
            )
            .into_any_element()
        }),
        (true, card) => Some({
            let open = s.agenda.task.is_some();
            let pw = panel_w(s);
            let w = if card {
                DETAIL_W
            } else if open {
                pw + DETAIL_W
            } else {
                pw
            };
            // Dragged: the width follows the pointer, no glide.
            let dragging = s.panel_drag.is_some_and(|(k, _)| k == "cal-panel");
            let way = if dragging {
                ([w, 0.], [w, 0.])
            } else {
                s.agenda.moves.track("cal-panel", [w, 0.])
            };
            let inner: AnyElement = match detail_box(s, t, window, cx) {
                Some(d) if card => d.into_any_element(),
                _ => panel(s, t, window, cx).into_any_element(),
            };
            let el = crate::ui::move_to(
                "cal-panel",
                div().h_full().flex_none().overflow_hidden().child(inner),
                way,
                |d, w, _| d.w(px(w)),
            );
            let wrap = div().id("cal-panel-wrap").flex_none().h_full().child(el);
            // Its inner edge widens it, as the other tabs' side windows (D-161).
            if open || card {
                wrap.into_any_element()
            } else {
                crate::ui::resizable(
                    wrap,
                    crate::ui::PanelDrag {
                        key: "cal-panel",
                        right: true,
                        min: 240.,
                        max: 460.,
                    },
                    t,
                    cx,
                )
                .into_any_element()
            }
        }),
    };
    // Too narrow for the days and the panel side by side (small screens): the panel lies over
    // the days, under their bar, its shadow on them, rather than crushing them.
    let (beside, above) = if fit.overlay {
        (None, side)
    } else {
        (side, None)
    };
    div()
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        // Mockup 71e: a .ics dropped on the Calendar opens the import dialog.
        .on_drop(cx.listener(|this, p: &gpui_kit::ExternalPaths, _, cx| {
            if super::ics_import::dropped(this, p.paths(), cx) {
                cx.stop_propagation();
            }
        }))
        // A click where nothing types gives the keyboard back to the window (Ctrl+Z, E, T).
        .on_mouse_down(gpui_kit::MouseButton::Left, move |_, window, cx| {
            if window.focused(cx).is_none() {
                window.focus(&main_focus, cx);
            }
        })
        // Mockup 81c-A: a click beside the card (not in it, not in its open picker) saves the
        // line being edited.
        .on_mouse_down(
            gpui_kit::MouseButton::Left,
            cx.listener(|this, _, window, cx| {
                let Some(s) = this.session() else { return };
                if std::mem::take(&mut s.agenda.down_in_detail) {
                    return;
                }
                let editing = s.agenda.cal_line_menu
                    || s.agenda.form.as_ref().is_some_and(|f| f.inline.is_some());
                if editing {
                    this.commit_line(Some(window), cx);
                }
            }),
        )
        .child(
            div()
                .flex_1()
                .min_h_0()
                .flex()
                .when(fit.sidebar, |d| {
                    d.child(crate::ui::side_in(
                        "cal-side-in",
                        false,
                        crate::ui::resizable(
                            div()
                                .id("cal-side-wrap")
                                .flex_none()
                                .h_full()
                                // Mockup 66d: right-click an empty spot: what can be added.
                                .on_mouse_down(
                                    gpui_kit::MouseButton::Right,
                                    super::ctx::on_right(super::ctx::CtxTarget::CalSidebar, cx),
                                )
                                .child(sidebar(s, t, cx)),
                            crate::ui::PanelDrag {
                                key: "cal-side",
                                right: false,
                                min: 200.,
                                max: 380.,
                            },
                            t,
                            cx,
                        ),
                    ))
                })
                // Hidden: it slides out first (01/12/2026).
                .when_some(
                    crate::ui::leaving(s, "calendar").filter(|_| !fit.sidebar),
                    |d, since| {
                        d.child(crate::ui::side_out(
                            "cal-side",
                            since,
                            false,
                            side_w(s),
                            sidebar(s, t, cx),
                        ))
                    },
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        // Narrow (the panel widened): the toolbar is cut, not drawn under it.
                        .overflow_hidden()
                        .flex()
                        .flex_col()
                        .child(toolbar(s, t, cx))
                        .child(
                            div()
                                .flex_1()
                                .min_h_0()
                                .flex()
                                .flex_col()
                                .relative()
                                // Another view: it fades in (30/11/2026); the next or the previous
                                // period slides in from its side (D-161).
                                .child({
                                    let period = match p.span.as_str() {
                                        "month" => {
                                            let (y, m, _) = work::ymd(s.agenda.day);
                                            y * 12 + m as i64
                                        }
                                        "day" => s.agenda.day,
                                        _ => week_of(s),
                                    };
                                    let view = {
                                        use std::hash::{Hash, Hasher};
                                        let mut h =
                                            std::collections::hash_map::DefaultHasher::new();
                                        (&p.span, &p.view).hash(&mut h);
                                        // 11/12/2026 (replaces 07/12): a calendar ticked or
                                        // unticked no longer fades the whole grid, its own
                                        // cards fade in or out (`Flip`); the week-ends shown
                                        // or not still change the days.
                                        p.weekends.hash(&mut h);
                                        h.finish()
                                    };

                                    let (v0, p0, d0) = s.agenda.shown.get();
                                    let dir = if v0 != view {
                                        0.
                                    } else if period != p0 {
                                        if period > p0 { -1. } else { 1. }
                                    } else {
                                        d0
                                    };
                                    s.agenda.shown.set((view, period, dir));
                                    let key = format!("cal-{view}-{period}");
                                    let body =
                                        div().flex_1().min_h_0().flex().flex_col().child(center);
                                    if dir == 0. {
                                        crate::ui::page_in(key, body).into_any_element()
                                    } else {
                                        crate::ui::tab_in(key, dir, body).into_any_element()
                                    }
                                })
                                .children(above.map(|a| over(a, t)))
                                .when(!s.agenda.several.is_empty(), |d| {
                                    d.child(picked_bar(s, t, cx))
                                })
                                .children(hour_menu(s, t, cx)),
                        ),
                )
                .children(beside),
        )
        .child(
            div()
                .h(STATUSBAR_H)
                .flex_none()
                .flex()
                .items_center()
                .gap(px(12.))
                .px(px(12.))
                .border_t_1()
                .border_color(t.line)
                .bg(t.surface)
                .text_size(TEXT_SM)
                .text_color(t.text_muted)
                .child(div().flex_1().child(status))
                .child(
                    div()
                        .id("agenda-enc")
                        .flex()
                        .items_center()
                        .gap(px(4.))
                        .child(icon("shield", 12., t.text_muted))
                        .child(tr("End-to-end encryption"))
                        .tooltip(tip(tr("Events and tasks are encrypted like passwords"))),
                ),
        )
}

// ---------- sidebar ----------

fn layer_row(
    id: &'static str,
    t: &Tokens,
    ico: &'static str,
    label: &'static str,
    on: bool,
    f: fn(&mut cleis_core::settings::CalendarPrefs),
    cx: &mut Context<CleisApp>,
) -> impl IntoElement {
    let colour = from_cleis(t);
    div()
        .id(id)
        .h(px(28.))
        .px(px(8.))
        .flex()
        .items_center()
        .gap(px(8.))
        .rounded(RADIUS_MD)
        .cursor_pointer()
        .hover(|d| d.bg(t.surface_hover))
        .child(crate::ui::tick_box_coloured(t, on, colour))
        .child(icon(ico, 14., t.text_muted))
        .child(
            div()
                .flex_1()
                .text_color(if on { t.text } else { t.text_muted })
                .child(tr(label)),
        )
        .on_click(cx.listener(move |this, _, _, cx| this.calendar_prefs(f, cx)))
        .test_support()
}

/// A calendar's tick in the sidebar (mockup 65b): it alone shows or hides the calendar; a
/// click elsewhere on the row shows the calendar alone.
pub(super) fn tick(
    id: impl Into<SharedString>,
    t: &Tokens,
    on: bool,
    colour: Hsla,
    cx: &mut Context<CleisApp>,
    act: impl Fn(&mut CleisApp, &mut Context<CleisApp>) + 'static,
) -> impl IntoElement {
    div()
        .id(gpui_kit::ElementId::Name(id.into()))
        .p(px(2.))
        .m(px(-2.))
        .rounded(RADIUS_SM)
        .child(crate::ui::tick_box_coloured(t, on, colour))
        .on_click(cx.listener(move |this, _, _, cx| {
            cx.stop_propagation();
            act(this, cx)
        }))
        .test_support()
}

/// A sidebar row seen through the calendar shown alone: it, marked; the others, faded.
pub(super) fn solo_look<E: Styled>(el: E, s: &Session, me: &Solo, t: &Tokens) -> E {
    match &s.agenda.solo {
        Some(x) if x == me => el.bg(t.surface_active),
        Some(_) => el.opacity(0.5),
        None => el,
    }
}

/// The little "only" of the calendar shown alone.
pub(super) fn solo_mark(s: &Session, me: &Solo, t: &Tokens) -> Option<impl IntoElement> {
    (s.agenda.solo.as_ref() == Some(me)).then(|| {
        div()
            .px(px(6.))
            .rounded(RADIUS_SM)
            .bg(t.accent_soft)
            .text_color(t.accent_text)
            .text_size(TEXT_XS)
            .child(tr("only"))
    })
}

fn sidebar(s: &Session, t: &Tokens, cx: &mut Context<CleisApp>) -> Div {
    let p = &s.prefs.calendar;
    // Each heading folds what follows it (D-161).
    // Folded until opened (01/12/2026): the key records it open.
    let layers_folded = !s.prefs.folded_sections.contains("cal-sec-cleis-open");
    let tables = table_layers(s, t, cx);
    let layers = div()
        .flex()
        .flex_col()
        .gap(px(2.))
        .when(!p.off.contains("renewals"), |d| {
            d.child(layer_row(
                "layer-renewals",
                t,
                "key",
                "Renewals",
                p.renewals,
                |p| p.renewals = !p.renewals,
                cx,
            ))
        })
        .when(!p.off.contains("birthdays"), |d| {
            d.child(layer_row(
                "layer-birthdays",
                t,
                "gift",
                "Birthdays",
                p.birthdays,
                |p| p.birthdays = !p.birthdays,
                cx,
            ))
        })
        .children(tables);
    div()
        .w(px(side_w(s)))
        .flex_none()
        .h_full()
        .map(|d| crate::ui::side_bg(d, "calendar", s, t))
        .border_r_1()
        .border_color(t.line)
        .flex()
        .flex_col()
        // The month and the calendars scroll when they outgrow the window; From Cleis and the
        // trash stay at the bottom.
        .child({
            let h = s.scrolls.handle("cal-side");
            div()
                .flex_1()
                .min_h_0()
                .relative()
                .flex()
                .flex_col()
                .child(
                    div()
                        .id("cal-side-top")
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .track_scroll(&h)
                        .child(
                            div()
                                .p(px(8.))
                                .flex()
                                .flex_col()
                                .gap(px(2.))
                                .child(mini_month(s, t, cx))
                                .child(div().h(px(6.)))
                                .child(super::agenda_org::sidebar_sections(s, t, cx))
                                .children(super::outside::sidebar_sections(s, t, cx))
                                .children(super::bill_projects::cal_projects(s, t, cx)),
                        ),
                )
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .right_0()
                        .bottom_0()
                        .w(px(10.))
                        .child(crate::scroll::bar(&h, t)),
                )
        })
        // Folded, From Cleis takes one thin line (01/12/2026).
        .child(
            div()
                .px(px(6.))
                .py(px(if layers_folded { 3. } else { 6. }))
                .border_t_1()
                .border_color(t.line)
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(
                    crate::ui::panel_head(
                        "cal-sec-cleis",
                        "cal-sec-cleis-open",
                        "From Cleis",
                        !layers_folded,
                        t,
                        cx,
                    )
                    .child(
                        icon_button("cal-layers-settings", t, "gear", true)
                            .size(px(22.))
                            .tooltip(tip(tr("Settings › Calendar")))
                            .on_click(cx.listener(|this, _, _, cx| {
                                cx.stop_propagation();
                                if let Some(s) = this.session() {
                                    s.settings_page = "Calendar";
                                }
                                this.open_tab(crate::app::Tab::Settings, None, cx);
                            }))
                            .test_support(),
                    )
                    .test_support(),
                )
                // D-184, 02/12/2026: its lines roll up into the heading or unroll from it,
                // only right after a click (a side window resized leaves them still).
                .children(crate::ui::fold_section(
                    s,
                    "cal-sec-cleis",
                    layers_folded,
                    layers,
                )),
        )
}

/// A line of the calendar's search: its day, the event or the task, title, when.
type WorkRow = (i64, Option<EventId>, Option<TaskId>, String, String);

/// What the calendar's search finds (D-161): events and tasks whose title, notes or people
/// hold the words, by date; a click shows the day with the card opened.
fn cal_results(s: &Session, t: &Tokens, cx: &mut Context<CleisApp>) -> Div {
    let q = cleis_core::text::fold(s.agenda.query.trim());
    let hit = |title: &str, notes: &str| {
        q.split_whitespace().all(|w| {
            cleis_core::text::fold(title).contains(w) || cleis_core::text::fold(notes).contains(w)
        })
    };
    // (day, event, task, title, when)
    let mut rows: Vec<WorkRow> = vec![];
    for e in s.agenda.events.iter().filter(|e| hit(&e.title, &e.notes)) {
        let when = match e.start {
            Some(m) => format!("{} · {:02}:{:02}", short_date(e.day), m / 60, m % 60),
            None => short_date(e.day),
        };
        rows.push((e.day, Some(e.id), None, e.title.clone(), when));
    }
    for k in s.agenda.tasks.iter().filter(|k| hit(&k.title, &k.notes)) {
        let when = k
            .day
            .map(short_date)
            .unwrap_or_else(|| tr("No date").to_owned());
        rows.push((
            k.day.unwrap_or(i64::MAX),
            None,
            Some(k.id),
            k.title.clone(),
            when,
        ));
    }
    // The coming ones first, then the past ones, nearest first.
    let now = today();
    rows.sort_by_key(|r| (r.0 < now, (r.0 - now).abs()));
    let n = rows.len();
    let mut list = div().flex().flex_col();
    for (day, ev, tk, title, when) in rows {
        let key = ev
            .map(|x| x.to_string())
            .or(tk.map(|x| x.to_string()))
            .unwrap_or_default();
        list =
            list.child(
                div()
                    .id(SharedString::from(format!("calfound-{key}")))
                    .h(ROW_H)
                    .px(px(12.))
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .border_b_1()
                    .border_color(t.line)
                    .cursor_pointer()
                    .hover(|d| d.bg(t.surface_hover))
                    .when(day < now, |d| d.text_color(t.text_muted))
                    .child(icon(
                        if ev.is_some() { "calendar" } else { "check" },
                        16.,
                        t.text_muted,
                    ))
                    .child(div().flex_1().min_w_0().truncate().child(title))
                    .child(
                        div()
                            .w(px(200.))
                            .truncate()
                            .text_color(t.text_muted)
                            .child(when),
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.open_found(day, ev, tk, window, cx)
                    }))
                    .test_support(),
            );
    }
    div()
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .child(
            div()
                .h(px(44.))
                .flex_none()
                .px(px(12.))
                .flex()
                .items_center()
                .border_b_1()
                .border_color(t.line)
                .font_weight(W_MEDIUM)
                .child(crate::trf!("{} found", n)),
        )
        .child(crate::scroll::area(
            "calfound-list",
            &s.scrolls,
            div()
                .id("calfound-list")
                .flex_1()
                .overflow_y_scroll()
                .child(list)
                .when(n == 0, |d| {
                    d.child(
                        div()
                            .p(px(24.))
                            .text_color(t.text_muted)
                            .child(tr("Nothing found")),
                    )
                }),
            t,
            cx,
        ))
}

/// The Library's tables with dates, as layers of the sidebar (those not turned off).
fn table_layers(s: &Session, t: &Tokens, cx: &mut Context<CleisApp>) -> Vec<gpui_kit::AnyElement> {
    let p = &s.prefs.calendar;
    let colour = from_cleis(t);
    dated_tables(s)
        .into_iter()
        .filter(|(id, _, _)| !p.off.contains(&format!("table:{id}")))
        .map(|(id, name, _)| {
            let key = format!("table:{id}");
            let on = p.tables.contains(&key);
            let icon_name = s.library.nodes.get(&id).and_then(|n| n.meta.icon.clone());
            div()
                .id(SharedString::from(format!("layer-table-{id}")))
                .h(px(28.))
                .px(px(8.))
                .flex()
                .items_center()
                .gap(px(8.))
                .rounded(RADIUS_MD)
                .cursor_pointer()
                .hover(|d| d.bg(t.surface_hover))
                .child(crate::ui::tick_box_coloured(t, on, colour))
                .child(super::library::page_icon(
                    t,
                    icon_name.as_deref(),
                    cleis_core::library::NodeKind::Table,
                    14.,
                ))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_color(if on { t.text } else { t.text_muted })
                        .child(name),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    let key = key.clone();
                    this.calendar_prefs_with(
                        move |p| {
                            if !p.tables.remove(&key) {
                                p.tables.insert(key);
                            }
                        },
                        cx,
                    )
                }))
                .test_support()
                .into_any_element()
        })
        .collect()
}

/// The month in the sidebar: the week shown lit, today in the accent.
fn mini_month(s: &Session, t: &Tokens, cx: &mut Context<CleisApp>) -> Div {
    let ui = &s.agenda;
    let (y, m) = ui.mini.unwrap_or_else(|| {
        let (y, m, _) = work::ymd(ui.day);
        (y, m)
    });
    let first = work::days(y, m, 1);
    let start = work::week_start(first);
    let span = s.prefs.calendar.span.as_str();
    let (lo, hi) = match span {
        "month" => (0, -1),
        "day" => (ui.day, ui.day),
        _ => {
            let w = week_of(s);
            (w, w + if s.prefs.calendar.weekends { 6 } else { 4 })
        }
    };
    let now = today();
    let nav = |id: &'static str, ico: &'static str, step: i32, cx: &mut Context<CleisApp>| {
        icon_button(id, t, ico, true)
            .tooltip(tip(tr(if step < 0 {
                "Previous month"
            } else {
                "Next month"
            })))
            .on_click(cx.listener(move |this, _, _, cx| this.mini_step(step, cx)))
            .test_support()
    };
    let mut grid = div().flex().flex_col();
    let mut headrow = div().flex();
    for d in [
        "M@@monday",
        "T@@tuesday",
        "W@@wednesday",
        "T@@thursday",
        "F@@friday",
        "S@@saturday",
        "S@@sunday",
    ] {
        headrow = headrow.child(
            div()
                .flex_1()
                .h(px(20.))
                .flex()
                .items_center()
                .justify_center()
                .text_size(TEXT_XS)
                .text_color(t.text_faint)
                .child(tr(d)),
        );
    }
    grid = grid.child(headrow);
    let weeks = (work::days(y, m, work::month_len(y, m)) - start) / 7 + 1;
    for w in 0..weeks {
        let mut r = div().flex().gap(px(2.)).mb(px(2.));
        for k in 0..7 {
            let day = start + w * 7 + k;
            let (_, dm, dd) = work::ymd(day);
            let inside = dm == m;
            let lit = (lo..=hi).contains(&day);
            let is_today = day == now;
            r = r.child(
                div()
                    .id(SharedString::from(format!("mini-{day}")))
                    .flex_1()
                    .h(px(22.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(RADIUS_SM)
                    .cursor_pointer()
                    .text_size(TEXT_SM)
                    .text_color(if is_today {
                        t.primary_ink
                    } else if inside {
                        t.text
                    } else {
                        t.text_faint
                    })
                    .when(is_today, |d| d.bg(t.primary).font_weight(W_MEDIUM))
                    .when(lit && !is_today, |d| d.bg(t.accent_soft))
                    .when(!lit && !is_today, |d| d.hover(|d| d.bg(t.surface_hover)))
                    .child(dd.to_string())
                    .on_click(cx.listener(move |this, _, _, cx| this.go_to(day, cx)))
                    .test_support(),
            );
        }
        grid = grid.child(r);
    }
    div()
        .flex()
        .flex_col()
        .gap(px(4.))
        .child(
            div()
                .flex()
                .items_center()
                .h(px(28.))
                .pl(px(8.))
                .child(div().flex_1().font_weight(W_MEDIUM).child(format!(
                    "{} {}",
                    tr(month_long(m)),
                    y
                )))
                .child(nav("mini-prev", "chevronL", -1, cx))
                .child(nav("mini-next", "chevronR", 1, cx)),
        )
        // Another month: its days fade in (D-161).
        .child(crate::ui::page_in(format!("mini-{y}-{m}"), grid))
}

// ---------- toolbar ----------

pub(super) fn seg_button(
    id: &'static str,
    t: &Tokens,
    label: &'static str,
    on: bool,
) -> gpui_kit::Stateful<Div> {
    seg_named(id, t, tr(label).to_owned(), on)
}

/// A switch option whose name is not translated (an organization's name).
pub(super) fn seg_named(
    id: impl Into<gpui_kit::ElementId>,
    t: &Tokens,
    label: String,
    on: bool,
) -> gpui_kit::Stateful<Div> {
    div()
        .id(id)
        .h(px(22.))
        .px(px(10.))
        .flex()
        .items_center()
        .rounded(RADIUS_SM)
        .cursor_pointer()
        .font_weight(W_MEDIUM)
        .when(on, |d| d.text_color(t.accent_text))
        .when(!on, |d| {
            d.text_color(t.text_muted)
                .hover(|d| d.text_color(t.text).bg(t.surface_hover))
        })
        .child(label)
}

/// A switch among options whose highlight slides from one to the other (07/12/2026: every
/// switch of the calendar, the Event / Task one included).
pub(super) struct SegBox {
    key: String,
    items: Vec<gpui_kit::AnyElement>,
    on: usize,
}

impl SegBox {
    pub(super) fn new(key: &str) -> Self {
        SegBox {
            key: key.to_owned(),
            items: vec![],
            on: usize::MAX,
        }
    }
    pub(super) fn opt(mut self, el: impl IntoElement, on: bool) -> Self {
        if on {
            self.on = self.items.len();
        }
        self.items.push(el.into_any_element());
        self
    }
    pub(super) fn build(self, t: &Tokens) -> Div {
        crate::ui::slide_seg(&self.key, t, self.on, self.items)
    }
}

#[allow(dead_code)]
pub(super) fn seg_box(t: &Tokens) -> Div {
    div()
        .flex()
        .flex_none()
        .p(px(2.))
        .gap(px(2.))
        .bg(t.bg)
        .border_1()
        .border_color(t.line_strong)
        .rounded(RADIUS_MD)
}

fn toolbar(s: &Session, t: &Tokens, cx: &mut Context<CleisApp>) -> Div {
    let p = &s.prefs.calendar;
    let view = p.view.clone();
    let span = span_of(s).to_owned();
    // The highlight slides from the span left to the one chosen (D-161).
    let spans = [
        ("span-day", "Day", "day"),
        ("span-week", "Week", "week"),
        ("span-month", "Month", "month"),
    ];
    let span_box = crate::ui::slide_seg(
        "cal-span",
        t,
        spans.iter().position(|(_, _, k)| *k == span).unwrap_or(1),
        spans
            .into_iter()
            .map(|(id, label, key)| {
                crate::ui::seg_option(id, t, span == key)
                    .child(tr(label))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.calendar_prefs_with(move |p| p.span = key.into(), cx)
                    }))
                    .test_support()
                    .into_any_element()
            })
            .collect(),
    );
    // The room left between the sidebar and the panel: narrow, the bar folds step by step
    // (D-183: it took two lines in French, or as soon as a card was open): the search
    // narrows, Weekends keeps its switch only, Grid / Team their icons; two lines only
    // when even that does not fit.
    let room = fit(s).room;
    let txt = |l: &'static str| tr(l).chars().count() as f32 * 7.6;
    let seg = |ls: &[&'static str]| ls.iter().map(|l| txt(l) + 22.).sum::<f32>() + 6.;
    let has_search = s.agenda.search.is_some();
    // Mockup 66b: the filter in place of Weekends; the two side buttons kept (07/12/2026).
    let fixed =
        24. + 36. + 36. + (txt("Today") + 32.) + 72. + seg(&["Day", "Week", "Month"]) + 8. * 8.;
    let views_full = seg(&["Planning", "Team"]);
    let views_icons = 70.;
    let weekends_full = 36.;
    let search_full = if has_search { 208. } else { 0. };
    let search_min = if has_search { 138. } else { 0. };
    let level = if fixed + views_full + weekends_full + search_full <= room {
        0
    } else if fixed + views_full + 38. + search_min <= room {
        1
    } else {
        2
    };
    let icons_only = level >= 2;
    // The search takes what is left, 130 to 200 px.
    let search_w = if level == 0 {
        200.
    } else {
        let others = fixed + if icons_only { views_icons } else { views_full } + 38. + 8.;
        (room - others).clamp(130., 200.)
    };
    // 07/12/2026 (15:54): centred in the bar when both sides fit the width of the wider one
    // (the filter, the spans, the views and the panel's button); else after the arrows.
    let right_w = 36.
        + seg(&["Day", "Week", "Month"])
        + if icons_only { views_icons } else { views_full }
        + 36.
        + 3. * 8.;
    let centred_w = (room - 24. - 16. - 2. * right_w).min(search_w);
    let centred = !has_search || centred_w >= 130.;
    let search_w = if has_search && centred {
        centred_w
    } else {
        search_w
    };
    // Grid or Team, in its own box right of the span (30/11/2026: always shown; without an
    // organization, Team shows me and the people shown).
    let time_on = crate::billing::space(s).is_some();
    let views = Some(crate::ui::slide_seg(
        "cal-view",
        t,
        if view == "time" && time_on {
            2
        } else {
            usize::from(view == "team")
        },
        vec![
            crate::ui::seg_option("view-grid", t, view != "team" && view != "time")
                .when(icons_only, |d| {
                    d.child(icon("grid", 14., t.text_muted))
                        .tooltip(tip(tr("Planning")))
                })
                // 10/12/2026 (user's request): "Planning", not "Grid".
                .when(!icons_only, |d| d.child(tr("Planning")))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.calendar_prefs_with(|p| p.view = "grid".into(), cx)
                }))
                .test_support()
                .into_any_element(),
            crate::ui::seg_option("view-team", t, view == "team")
                .when(icons_only, |d| d.child(icon("users", 14., t.text_muted)))
                .when(!icons_only, |d| d.child(tr("Team")))
                .tooltip(tip(tr("A line per person, the hours planned")))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.calendar_prefs_with(|p| p.view = "team".into(), cx)
                }))
                .test_support()
                .into_any_element(),
        ]
        .into_iter()
        .chain(time_on.then(|| {
            // Lot 70 (mockup 70f): the hours per person and per project.
            crate::ui::seg_option("view-time", t, view == "time")
                .when(icons_only, |d| d.child(icon("clock", 14., t.text_muted)))
                .when(!icons_only, |d| d.child(tr("Time")))
                .tooltip(tip(tr("The time per person and per project")))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.calendar_prefs_with(|p| p.view = "time".into(), cx)
                }))
                .test_support()
                .into_any_element()
        }))
        .collect(),
    ));
    // No date in the bar (29/11/2026): the columns and the small calendar give it.
    div()
        .min_h(px(48.))
        .flex_none()
        .flex()
        .items_center()
        .gap(px(8.))
        .px(px(12.))
        .py(px(8.))
        .border_b_1()
        .border_color(t.line)
        // 07/12/2026 (15:54): the search in the middle of the bar, the rest on each side.
        .child(
            div()
                .when(centred, |d| d.flex_1())
                .when(!centred, |d| d.flex_none())
                .min_w_0()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(
                    icon_button("cal-sidebar", t, "panelLeft", false)
                        .tooltip(tip(tr("Show or hide the sidebar")))
                        .on_click(cx.listener(|this, _, _, cx| {
                            if this.session().is_some_and(|s| s.prefs.calendar.sidebar) {
                                this.mark_leaving("calendar", cx);
                            }
                            this.calendar_prefs(|p| p.sidebar = !p.sidebar, cx)
                        }))
                        .test_support(),
                )
                .child(
                    button("cal-today", t, BtnKind::Default, false)
                        .child(tr("Today"))
                        .on_click(cx.listener(|this, _, _, cx| this.go_to(today(), cx)))
                        .test_support(),
                )
                .child(
                    icon_button("cal-prev", t, "chevronL", false)
                        .tooltip(tip(tr("Previous")))
                        .on_click(cx.listener(|this, _, _, cx| this.agenda_step(-1, cx)))
                        .test_support(),
                )
                .child(
                    icon_button("cal-next", t, "chevronR", false)
                        .tooltip(tip(tr("Next")))
                        .on_click(cx.listener(|this, _, _, cx| this.agenda_step(1, cx)))
                        .test_support(),
                ),
        )
        // The calendar's search (D-161): events and tasks by their words, as the other tabs.
        .when_some(s.agenda.search.as_ref(), |d, (st, _)| {
            d.child(
                div()
                    .flex_none()
                    .w(px(search_w))
                    .child(search_box(st, "cal-search", t, cx)),
            )
        })
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .items_center()
                .justify_end()
                .gap(px(8.))
                // Mockup 66b: what is shown, in the filter's menu (open while the pointer is
                // over it).
                .child(filter_menu(s, t, cx))
                .child(span_box)
                .children(views)
                // The Team view keeps the panel (D-184), and so its button (03/12/2026).
                .child(
                    icon_button("cal-panel", t, "panelRight", false)
                        .tooltip(tip(tr("Show or hide the panel")))
                        .on_click(cx.listener(|this, _, _, cx| {
                            if this.session().is_some_and(|s| s.prefs.calendar.panel) {
                                this.mark_leaving("cal-panel", cx);
                            }
                            this.calendar_prefs(|p| p.panel = !p.panel, cx)
                        }))
                        .test_support(),
                ),
        )
}

// ---------- cards ----------

/// A full card's height: its title, then its time or length and the people (D-184).
const TALL_H: f32 = 44.;
/// A lane of full cards over several days.
const LANE_TALL: f32 = TALL_H + 4.;

/// A thin card (D-129, D-143): no colour unless chosen; then a bar on its left and a hint of it
/// in the body. `line`: one line (the month, a card over several days). Its edges are handles:
/// dragged onto another day, the card runs over several days; the card itself moves.
/// Mockup 80a (D-262): the "+N" of a full day; a click opens the whole day over the view.
fn plus_chip(
    s: &Session,
    t: &Tokens,
    day: i64,
    n: usize,
    cx: &mut Context<CleisApp>,
) -> impl IntoElement {
    let open = s.agenda.day_list == Some(day);
    div()
        .relative()
        .flex_none()
        .flex()
        .child(
            div()
                .id(SharedString::from(format!("more-{day}")))
                .h(px(22.))
                .px(px(10.))
                .flex()
                .items_center()
                .rounded_full()
                .border_1()
                .border_color(if open { t.focus } else { t.line_strong })
                .bg(if open { t.accent_soft } else { t.surface })
                .text_size(TEXT_XS)
                .font_weight(W_STRONG)
                .text_color(t.text)
                .cursor_pointer()
                .hover(|d| d.bg(t.surface_hover))
                .child(format!("+{n}"))
                .tooltip(crate::ui::tip(crate::i18n::plural(
                    n,
                    "{} more event",
                    "{} more events",
                )))
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    if let Some(s) = this.session() {
                        s.agenda.day_list = if s.agenda.day_list == Some(day) {
                            None
                        } else {
                            Some(day)
                        };
                    }
                    cx.notify();
                }))
                .test_support(),
        )
        .when(open, |d| d.child(day_list(s, t, day, cx)))
}

/// Mockup 80a: the whole day over the view (date, count, every card, scrolling); a click
/// outside or × closes it, the view stays.
fn day_list(s: &Session, t: &Tokens, day: i64, cx: &mut Context<CleisApp>) -> impl IntoElement {
    let sh = drawn(s);
    let items: Vec<Item> = on_day(&sh, day).into_iter().collect();
    let (_, m, dd) = work::ymd(day);
    let wd = work::weekday(day) as usize;
    let mut list = div()
        .id("day-list-body")
        .max_h(px(440.))
        .overflow_y_scroll()
        .p(px(8.))
        .flex()
        .flex_col()
        .gap(px(6.));
    let n = items.len();
    for it in items {
        list = list.child(card(s, t, it, day, false, cx));
    }
    let pop = menu_box(t)
        .relative()
        .w(px(300.))
        .p_0()
        .id("day-list")
        .occlude()
        .on_mouse_down_out(cx.listener(|this, _, _, cx| {
            if let Some(s) = this.session() {
                s.agenda.day_list = None;
            }
            cx.notify();
        }))
        .child(
            div()
                .h(px(40.))
                .px(px(12.))
                .flex()
                .items_center()
                .gap(px(8.))
                .border_b_1()
                .border_color(t.line)
                .child(div().font_weight(W_STRONG).child(format!(
                    "{} {dd} {}",
                    tr(work::WEEKDAYS_LONG[wd]),
                    tr(month_long(m))
                )))
                .child(
                    div()
                        .text_size(TEXT_XS)
                        .text_color(t.text_faint)
                        .child(crate::i18n::plural(n, "{} event", "{} events")),
                )
                .child(div().flex_1())
                .child(
                    icon_button("day-list-close", t, "x", true)
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(s) = this.session() {
                                s.agenda.day_list = None;
                            }
                            cx.notify();
                        }))
                        .test_support(),
                ),
        )
        .child(list)
        .test_support();
    crate::ui::popup_below_left(crate::ui::drop_in(pop), px(22.))
}

fn card(
    s: &Session,
    t: &Tokens,
    item: Item,
    day: i64,
    line: bool,
    cx: &mut Context<CleisApp>,
) -> AnyElement {
    card_sized(s, t, item, day, line, None, cx)
}

/// A card; `height`: placed in the hours (mockup 66b), as tall as it lasts.
fn card_sized(
    s: &Session,
    t: &Tokens,
    item: Item,
    day: i64,
    line: bool,
    height: Option<f32>,
    cx: &mut Context<CleisApp>,
) -> AnyElement {
    use super::agenda_org::{CardDrag, Edge, card_ghost, member};
    let named: &[String] = match item {
        Item::Task(k) => &k.named,
        _ => &[],
    };
    // Mockup 59d: someone's private event, hatched "Busy", their face.
    let veiled = match item {
        Item::Mirror(m, _) => m.private,
        Item::Event(e) => super::agenda_org::veiled(s, e),
        Item::Task(_) => false,
    };
    let (colour, people, done, private): (Colour, Vec<Person>, bool, bool) = match item {
        Item::Event(e) if veiled => (
            Colour::None,
            e.author.map(Person::Member).into_iter().collect(),
            false,
            true,
        ),
        Item::Event(e) => (e.colour, e.people.clone(), false, e.private),
        // 03/12/2026: a task given to no one is its author's: their face, as if they had added
        // themselves.
        Item::Task(k) if k.assignees.is_empty() && named.is_empty() => (
            k.colour,
            k.author.map(Person::Member).into_iter().collect(),
            k.done.is_some(),
            false,
        ),
        Item::Task(k) => (k.colour, k.assignees.clone(), k.done.is_some(), false),
        Item::Mirror(m, who) => (Colour::None, vec![Person::Member(who)], false, m.private),
    };
    let mirror = matches!(item, Item::Mirror(..)) || veiled;
    // An event read from outside takes its calendar's colour (one's own included).
    let bar = match item {
        _ if veiled => None,
        Item::Event(e) => super::outside::hue_of(s, t, e),
        _ => hue(t, colour),
    };
    let meta = match item {
        Item::Event(e) if veiled => e.start.map(work::clock).unwrap_or_default(),
        Item::Event(e) if line => e.start.map(work::clock).unwrap_or_default(),
        Item::Event(e) => tr_meta(&e.meta()),
        Item::Task(k) if line => k
            .time
            .map(work::clock)
            .or(k.duration.map(work::duration))
            .unwrap_or_default(),
        Item::Task(k) => k.meta(),
        Item::Mirror(m, _) => match (m.start, m.minutes) {
            (Some(a), _) => work::clock(a),
            (None, Some(d)) => work::duration(d),
            _ => String::new(),
        },
    };
    let title = match item {
        _ if veiled => tr("Busy").to_owned(),
        Item::Mirror(m, _) if m.title.is_empty() => tr("Busy").to_owned(),
        _ => item.title().to_owned(),
    };
    let id = SharedString::from(format!("{}-{day}", item.key()));
    let group = SharedString::from(format!("{id}-g"));
    // The card shown on the right: outlined in its colour, white without one (30/11/2026).
    let picked = match (&item, s.agenda.detail) {
        (Item::Event(e), Some(Detail::Event(i))) => e.id == i,
        (Item::Task(k), Some(Detail::Task(i))) => k.id == i,
        _ => false,
    };
    // One of several picked (D-167): the accent around it, a hint of it inside.
    let in_several = match &item {
        Item::Event(e) => s.agenda.several.contains(&(Some(e.id), None)),
        Item::Task(k) => s.agenda.several.contains(&(None, Some(k.id))),
        Item::Mirror(..) => false,
    };
    let mark_key = match item {
        Item::Event(e) => Some(format!("e{}", e.id)),
        Item::Task(k) => Some(format!("k{}", k.id)),
        Item::Mirror(..) => None,
    };
    let mut d = div()
        .id(id.clone())
        .group(group.clone())
        .relative()
        .flex_none()
        .w_full()
        .overflow_hidden()
        .when_some(mark_key, |d, k| d.child(crate::marquee::mark("cal", k)))
        .rounded(px(if line { 5. } else { 6. }))
        .bg(card_body(t, bar))
        .border_1()
        .border_color(if picked {
            bar.unwrap_or(t.text)
        } else {
            t.line
        })
        .pl(px(if bar.is_some() { 11. } else { 8. }))
        .pr(px(if line { 6. } else { 8. }))
        .when(done || (mirror && !veiled), |d| d.opacity(0.55))
        .when(veiled, |d| {
            d.child(crate::ui::hatch(t.line_strong.opacity(0.6)))
        })
        .when(in_several, |d| {
            d.border_color(t.accent_text).bg(t.accent_soft)
        })
        // The colour bar follows the card's rounded corners (08/12/2026: its square ends
        // showed past them).
        .when_some(bar, |d, c| {
            d.child(crate::ui::left_bar(c, if line { 5. } else { 6. }, 3.))
        });
    let name = div()
        .flex_1()
        .min_w_0()
        .overflow_hidden()
        .text_ellipsis()
        .whitespace_nowrap()
        .font_weight(W_MEDIUM)
        .when(done, |d| d.line_through())
        .child(title.clone());
    let lock = private.then(|| icon("lock", 11., t.text_faint));
    if line {
        d = d
            .h(px(24.))
            .flex()
            .items_center()
            .gap(px(6.))
            .text_size(TEXT_SM)
            .child(name)
            .children(lock)
            .when(!meta.is_empty(), |d| {
                d.child(
                    div()
                        .flex_none()
                        .text_size(TEXT_XS)
                        .text_color(t.text_muted)
                        .child(meta.clone()),
                )
            })
            // 03/12/2026: the faces on a thin card too.
            .when(!people.is_empty() || !named.is_empty(), |d| {
                d.child(div().flex_none().child(faces_named(s, t, &people, named)))
            });
    } else {
        let short = height.is_some_and(|h| h < 36.);
        d = d
            .py(px(if short { 1. } else { 5. }))
            .when_some(height, |d, h| d.h(px(h)))
            .flex()
            .flex_col()
            .text_size(TEXT_SM)
            .child(name)
            // D-184: every card the same height (its second line even empty), as long as the
            // day has room; the thin card otherwise.
            .when(!short, |d| {
                d.child(
                    div()
                        .h(px(18.))
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .mt(px(1.))
                        .text_size(TEXT_XS)
                        .text_color(t.text_muted)
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .overflow_hidden()
                                .text_ellipsis()
                                .whitespace_nowrap()
                                .child(meta.clone()),
                        )
                        .children(private.then(|| icon("lock", 11., t.text_faint)))
                        .when(!people.is_empty() || !named.is_empty(), |d| {
                            d.child(faces_named(s, t, &people, named))
                        }),
                )
            });
    }
    if mirror {
        let who = match item {
            Item::Mirror(_, w) => member(s, w).map(|m| m.name.clone()).unwrap_or_default(),
            Item::Event(e) => e
                .author
                .and_then(|a| member(s, a))
                .map(|m| m.name.clone())
                .unwrap_or_default(),
            _ => String::new(),
        };
        return d
            .tooltip(tip(if veiled {
                crate::trf!("{} · private", who)
            } else {
                crate::trf!("{}'s calendar", who)
            }))
            .test_support()
            .into_any_element();
    }
    let (event, task) = match item {
        Item::Event(e) => (Some(e.id), None),
        Item::Task(k) => (None, Some(k.id)),
        Item::Mirror(..) => (None, None),
    };
    let drag = |edge: Edge| CardDrag {
        event,
        task,
        edge,
        title: SharedString::from(title.clone()),
        sub: SharedString::from(meta.clone()),
        colour: bar,
    };
    let handle = |edge: Edge| {
        let left = edge == Edge::Start;
        div()
            .id(SharedString::from(format!(
                "{id}-{}",
                if left { "from" } else { "to" }
            )))
            .absolute()
            .top_0()
            .bottom_0()
            .when(left, |d| d.left_0())
            .when(!left, |d| d.right_0())
            .w(px(7.))
            .cursor_col_resize()
            .flex()
            .items_center()
            .when(left, |d| d.justify_start().pl(px(1.)))
            .when(!left, |d| d.justify_end().pr(px(1.)))
            .child(
                div()
                    .w(px(3.))
                    .h(px(14.))
                    .rounded_full()
                    .bg(t.text_muted)
                    .invisible()
                    .group_hover(group.clone(), |d| d.visible()),
            )
            .tooltip(tip(tr("Drag onto another day: over several days")))
            .on_drag(drag(edge), card_ghost)
            .test_support()
    };
    let card_target = super::ctx::CtxTarget::Work(event, task);
    // Request of 15/12/2026, 11:40: under the pointer the card takes its colour, lighter than
    // when it is open on the right.
    let (edge, body) = if in_several {
        (Some(t.accent_text), None)
    } else if picked {
        (Some(bar.unwrap_or(t.text)), None)
    } else {
        (
            Some(
                bar.unwrap_or(t.line_strong)
                    .opacity(if bar.is_some() { 0.5 } else { 1. }),
            ),
            Some(card_hover(t, bar)),
        )
    };
    d.cursor_pointer()
        .hover(move |d| {
            let d = d.border_color(edge.unwrap_or(t.line_strong));
            match body {
                Some(b) => d.bg(b),
                None => d,
            }
        })
        .on_drag(drag(Edge::Move), card_ghost)
        .on_mouse_down(
            gpui_kit::MouseButton::Right,
            super::ctx::on_right(card_target, cx),
        )
        .on_click(
            cx.listener(move |this, ev: &gpui_kit::ClickEvent, window, cx| {
                cx.stop_propagation();
                let m = ev.modifiers();
                if !mirror && (m.secondary(cx) || m.shift) {
                    this.pick_work(event, task, window, cx);
                } else {
                    this.clear_picks(cx);
                    this.show_work(event, task, cx);
                }
            }),
        )
        .when(height.is_none(), |d| {
            d.child(handle(Edge::Start)).child(handle(Edge::End))
        })
        // Mockup 66b: in the hours, its lower edge sets its end.
        .when(height.is_some() && event.is_some(), |d| {
            d.child(
                div()
                    .id(SharedString::from(format!("{id}-end")))
                    .absolute()
                    .left_0()
                    .right_0()
                    .bottom_0()
                    .h(px(6.))
                    .cursor_row_resize()
                    .on_drag(drag(Edge::End), card_ghost)
                    .test_support(),
            )
        })
        .test_support()
        .into_any_element()
}

/// The cards picked together (D-167): how many, Duplicate, Delete, the cross that lets them go;
/// floating at the bottom of the days.
fn picked_bar(s: &Session, t: &Tokens, cx: &mut Context<CleisApp>) -> impl IntoElement {
    let n = s.agenda.several.len();
    let keys = |name: &str| s.prefs.app_key(name);
    crate::ui::pick_pill(
        "cal-picked",
        t,
        n,
        vec![
            button("cal-picked-dup", t, BtnKind::Ghost, true)
                .child(icon("copy", 13., t.text_muted))
                .child(tr("Duplicate"))
                .tooltip(tip(keys("duplicate")))
                .on_click(cx.listener(|this, _, _, cx| this.picked_do(false, cx)))
                .test_support()
                .into_any_element(),
            button("cal-picked-delete", t, BtnKind::Ghost, true)
                .text_color(t.danger_text)
                .child(icon("trash", 13., t.danger_text))
                .child(tr("Delete"))
                .tooltip(tip(keys("trash")))
                .on_click(cx.listener(|this, _, _, cx| this.picked_do(true, cx)))
                .test_support()
                .into_any_element(),
        ],
        icon_button("cal-picked-clear", t, "x", true)
            .tooltip(tip(tr("Clear the selection")))
            .on_click(cx.listener(|this, _, _, cx| this.clear_picks(cx)))
            .test_support()
            .into_any_element(),
    )
}

/// "All day" in the reader's language inside a card's meta.
fn tr_meta(m: &str) -> String {
    if m == "All day" {
        tr("All day").into()
    } else {
        m.into()
    }
}

/// A "From Cleis" line at the top of a day (D-133).
fn mark_line(t: &Tokens, m: &Mark, line: bool, cx: &mut Context<CleisApp>) -> impl IntoElement {
    let colour = from_cleis(t);
    let text = if line { m.title.clone() } else { mark_text(m) };
    let (entry, contact, page) = (m.entry, m.contact, m.page);
    div()
        .id(SharedString::from(format!(
            "mark-{}-{}",
            m.day,
            m.entry
                .map(|e| e.to_string())
                .or(m.contact.map(|c| c.to_string()))
                .or(m.page.map(|c| c.to_string()))
                .unwrap_or_default()
        )))
        .h(px(20.))
        .px(px(6.))
        .flex()
        .flex_none()
        .items_center()
        .gap(px(5.))
        .rounded(RADIUS_SM)
        .bg(colour.opacity(0.07))
        .text_size(TEXT_XS)
        .text_color(t.text_muted)
        .whitespace_nowrap()
        .overflow_hidden()
        .cursor_pointer()
        .hover(|d| d.bg(colour.opacity(0.14)))
        .child(icon(mark_icon(m.kind), 11., colour))
        .child(div().overflow_hidden().text_ellipsis().child(text))
        .tooltip(tip(mark_text(m)))
        .on_click(cx.listener(move |this, _, window, cx| {
            cx.stop_propagation();
            this.open_mark(entry, contact, page, window, cx)
        }))
        .test_support()
}

// ---------- several days ----------

/// Cards over several days, packed in lines over the days shown: (item, first index, count).
fn lanes<'a>(items: Vec<Item<'a>>, days: &[i64]) -> Vec<Vec<(Item<'a>, usize, usize)>> {
    let mut placed: Vec<(Item, usize, usize)> = items
        .into_iter()
        .filter_map(|it| {
            let (a, b) = it.span();
            let first = days.iter().position(|d| *d >= a)?;
            let last = days.iter().rposition(|d| *d <= b)?;
            (last >= first).then_some((it, first, last - first + 1))
        })
        .collect();
    placed.sort_by_key(|(it, f, n)| (*f, std::cmp::Reverse(*n), it.title().to_lowercase()));
    let mut out: Vec<Vec<(Item, usize, usize)>> = vec![];
    for p in placed {
        let free = out
            .iter()
            .position(|lane| lane.iter().all(|(_, f, n)| p.1 >= f + n || p.1 + p.2 <= *f));
        match free {
            Some(i) => out[i].push(p),
            None => out.push(vec![p]),
        }
    }
    out
}

/// The long cards of `days` over their lines; under them, a cell per day that takes drops.
fn lanes_area(
    s: &Session,
    t: &Tokens,
    long: Vec<Item>,
    days: &[i64],
    tall: bool,
    cx: &mut Context<CleisApp>,
) -> Option<Div> {
    let ls = lanes(long, days);
    if ls.is_empty() {
        return None;
    }
    let n = days.len() as f32;
    // D-184: full cards over several days too, thin ones when room runs out.
    let step = if tall { LANE_TALL } else { 28. };
    let h = ls.len() as f32 * step + 4.;
    let mut cells = div().absolute().inset_0().flex();
    for (i, &day) in days.iter().enumerate() {
        cells = cells.child(
            drop_cell(div().h_full(), t, day, cx)
                .when(i + 1 < days.len(), |d| d.border_r_1().border_color(t.line)),
        );
    }
    let mut area = div()
        .relative()
        .flex_none()
        .h(px(h))
        .border_b_1()
        .border_color(t.line)
        .child(cells);
    for (li, lane) in ls.into_iter().enumerate() {
        for (it, first, count) in lane {
            // A card's edge dragged or the card moved: it stretches or slides there.
            let key = format!("lane-{}", it.key());
            let way = s
                .agenda
                .moves
                .track(&key, [first as f32 / n, count as f32 / n]);
            area = area.child(crate::ui::move_to(
                &key,
                div()
                    .absolute()
                    .top(px(2. + li as f32 * step))
                    .px(px(4.))
                    .child(card(s, t, it, days[first], !tall, cx)),
                way,
                |d, l, w| d.left(gpui_kit::relative(l)).w(gpui_kit::relative(w)),
            ));
        }
    }
    Some(area)
}

/// A day that takes a dropped card (moved, or one of its edges), lit while one passes over.
/// The "+" of a day (30/11/2026): shown while the pointer is over the day, it opens the form for
/// that day (Event, or Task from its top).
fn day_plus(s: &Session, day: i64, t: &Tokens, cx: &mut Context<CleisApp>) -> impl IntoElement {
    let shown = s
        .agenda
        .hover_day
        .range((day, false)..=(day, true))
        .next()
        .is_some();
    div()
        .id(SharedString::from(format!("add-on-{day}")))
        .size(px(20.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(RADIUS_SM)
        .cursor_pointer()
        .when(!shown, |d| d.invisible())
        .hover(|d| d.bg(t.surface_hover))
        .child(icon("plus", 13., t.text_muted))
        .tooltip(tip(tr("New event or task that day")))
        .on_click(cx.listener(move |this, _, window, cx| {
            cx.stop_propagation();
            this.open_new_on(this.last_kind(), Some(day), window, cx)
        }))
        .test_support()
}

/// The day under the pointer, for its "+": its head and its body (`head`) each say when the
/// pointer comes and goes, in whichever order.
fn day_hover(
    el: gpui_kit::Stateful<Div>,
    day: i64,
    head: bool,
    cx: &mut Context<CleisApp>,
) -> gpui_kit::Stateful<Div> {
    el.on_hover(cx.listener(move |this, over: &bool, _, cx| {
        let Some(s) = this.session() else { return };
        let changed = if *over {
            s.agenda.hover_day.insert((day, head))
        } else {
            s.agenda.hover_day.remove(&(day, head))
        };
        if changed {
            cx.notify();
        }
    }))
}

fn drop_cell(d: Div, t: &Tokens, day: i64, cx: &mut Context<CleisApp>) -> gpui_kit::Stateful<Div> {
    drop_cell_as(d, format!("drop-{day}"), t, day, cx)
}

/// A day's head: a place to drop a card too, its own id (30/11/2026: the "+" needs to know
/// the pointer over the head apart from the body).
fn drop_head(d: Div, t: &Tokens, day: i64, cx: &mut Context<CleisApp>) -> gpui_kit::Stateful<Div> {
    day_hover(
        drop_cell_as(d, format!("dhead-{day}"), t, day, cx),
        day,
        true,
        cx,
    )
}

fn drop_cell_as(
    d: Div,
    id: String,
    t: &Tokens,
    day: i64,
    cx: &mut Context<CleisApp>,
) -> gpui_kit::Stateful<Div> {
    let lit = t.accent_soft;
    d.id(SharedString::from(id))
        .flex_1()
        .min_w_0()
        .drag_over::<super::agenda_org::CardDrag>(move |d, _, _, _| d.bg(lit))
        .on_drag_move::<super::agenda_org::CardDrag>(cx.listener(
            move |this, ev: &gpui_kit::DragMoveEvent<super::agenda_org::CardDrag>, _, cx| {
                if ev.bounds.contains(&ev.event.position) {
                    let d = ev.drag(cx).clone();
                    if let Some(s) = this.session()
                        && s.agenda.drop_minute.is_some()
                    {
                        s.agenda.drop_minute = None;
                        s.agenda.preview_at = None;
                    }
                    this.drag_hover(&d, day, cx);
                }
            },
        ))
        .on_drop(
            cx.listener(move |this, d: &super::agenda_org::CardDrag, _, cx| {
                this.drop_card(d, day, cx)
            }),
        )
}

// ---------- week and day ----------

fn week(s: &Session, t: &Tokens, cx: &mut Context<CleisApp>) -> impl IntoElement {
    let days = shown_days(s);
    let ui = &s.agenda;
    let now = today();
    let p = &s.prefs.calendar;
    let from = *days.first().unwrap_or(&ui.day);
    let to = *days.last().unwrap_or(&ui.day);
    let all = marks(s, from, to);
    let sh = drawn(s);
    let weekend_after = p.span == "week" && !p.weekends;
    // The cards over several days, once, above the columns.
    let mut long: Vec<Item> = vec![];
    let mut seen = std::collections::BTreeSet::new();
    for &day in &days {
        for it in on_day(&sh, day) {
            if it.long() && seen.insert(it.key()) {
                long.push(it);
            }
        }
    }
    // Mockup 66b: the hours, unless the filter's Display hours is unticked.
    let hours = p.hours;
    let gutter = |d: Div| {
        if hours {
            div()
                .flex()
                .flex_none()
                .child(
                    div()
                        .w(px(GUTTER))
                        .flex_none()
                        .border_r_1()
                        .border_color(t.line),
                )
                .child(d.flex_1().min_w_0())
        } else {
            d
        }
    };
    let mut heads = div().flex_none().flex().border_b_1().border_color(t.line);
    let mut bodies = div().flex_1().min_h_0().flex();
    let mut hour_cols = div().flex_1().min_w_0().flex();
    let mut untimed_row = div().flex_none().flex().border_b_1().border_color(t.line);
    // Counted over the whole week, not day by day: a meeting repeated each day keeps one id,
    // and one key on two days made the cards jump from day to day (07/12/2026).
    let mut keys: std::collections::HashMap<String, usize> = Default::default();
    for (ix, &day) in days.iter().enumerate() {
        let is_today = day == now;
        let (_, _, dd) = work::ymd(day);
        let wd = work::weekday(day) as usize;
        let edge = ix + 1 < days.len();
        heads = heads.child(
            drop_head(div(), t, day, cx)
                .h(px(34.))
                .flex()
                .items_center()
                .px(px(10.))
                .when(edge, |d| d.border_r_1().border_color(t.line))
                .child(
                    div()
                        .flex_1()
                        .text_color(t.text_muted)
                        .child(tr(if p.span == "day" {
                            work::WEEKDAYS_LONG[wd]
                        } else {
                            work::WEEKDAYS[wd]
                        })),
                )
                .child(day_plus(s, day, t, cx))
                .child(
                    div()
                        .h(px(20.))
                        .min_w(px(20.))
                        .px(px(6.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .font_weight(W_MEDIUM)
                        .when(is_today, |d| d.bg(t.primary).text_color(t.primary_ink))
                        .when(!is_today, |d| d.text_color(t.text_muted))
                        .child(if p.span == "day" {
                            format!("{dd} {}", tr(month_long(work::ymd(day).1)))
                        } else {
                            dd.to_string()
                        }),
                ),
        );
        if hours {
            let (timed_items, rest): (Vec<_>, Vec<_>) = on_day(&sh, day)
                .into_iter()
                .filter(|i| !i.long())
                .partition(|i| timed(i).is_some());
            // Without a time (a task to do that day, an event of the whole day): the band.
            // Always there, slim when empty: a card dropped there loses its time; a double
            // click makes a new item without a time (like the days without hours).
            let mut cell = day_hover(drop_cell(div(), t, day, cx), day, false, cx)
                .on_mouse_down(
                    gpui_kit::MouseButton::Right,
                    super::ctx::on_right(super::ctx::CtxTarget::Day(day), cx),
                )
                .min_h(px(26.))
                .p(px(3.))
                .flex()
                .flex_col()
                .gap(px(3.))
                .when(edge, |d| d.border_r_1().border_color(t.line))
                .on_click(
                    cx.listener(move |this, ev: &gpui_kit::ClickEvent, window, cx| {
                        if ev.click_count() >= 2 {
                            this.open_new_on(this.last_kind(), Some(day), window, cx);
                        } else {
                            this.close_work_detail(cx);
                        }
                    }),
                );
            for it in rest {
                cell = cell.child(card(s, t, it, day, true, cx));
            }
            untimed_row = untimed_row.child(cell.test_support());
            let placed: Vec<_> = timed_items
                .into_iter()
                .filter_map(|it| timed(&it).map(|(a, b)| (it, a, b)))
                .collect();
            hour_cols = hour_cols.child(hour_column(
                s,
                t,
                day,
                edge,
                is_today,
                hour_lanes(placed),
                cx,
            ));
            continue;
        }
        let mut body = day_hover(drop_cell(div(), t, day, cx), day, false, cx)
            .on_mouse_down(
                gpui_kit::MouseButton::Right,
                super::ctx::on_right(super::ctx::CtxTarget::Day(day), cx),
            )
            .h_full()
            .overflow_y_scroll()
            .p(px(4.))
            .flex()
            .flex_col()
            .gap(px(4.))
            .when(edge, |d| d.border_r_1().border_color(t.line))
            .on_click(
                cx.listener(move |this, ev: &gpui_kit::ClickEvent, window, cx| {
                    // A double click on an empty spot: a new event that day; one click there
                    // closes the card shown (30/11/2026).
                    if ev.click_count() >= 2 {
                        this.open_new_on(this.last_kind(), Some(day), window, cx);
                    } else {
                        this.close_work_detail(cx);
                    }
                }),
            );
        // Mockup 80a (D-262): as many cards as the column holds (measured at the last frame),
        // the last place a "+N" when the day has more.
        let day_items: Vec<Item> = on_day(&sh, day).into_iter().filter(|i| !i.long()).collect();
        let total = day_items.len();
        let room = s.agenda.rooms.borrow().get(&day).copied();
        let shown_n = match room {
            Some(r) if total > r => r.saturating_sub(1).max(1),
            _ => total,
        };
        let rooms = s.agenda.rooms.clone();
        let col_h = std::rc::Rc::new(std::cell::Cell::new(0f32));
        let col_h2 = col_h.clone();
        // The column's height (a canvas over it), then the cards' (their list).
        body = body.relative().child(
            gpui_kit::canvas(
                move |b, _, _| col_h2.set(f32::from(b.size.height)),
                |_, _, _, _| {},
            )
            .absolute()
            .inset_0(),
        );
        let mut inner =
            div()
                .flex()
                .flex_col()
                .gap(px(4.))
                .on_children_prepainted(move |b, window, _| {
                    let cards: Vec<f32> = b
                        .iter()
                        .take(shown_n)
                        .map(|x| f32::from(x.size.height))
                        .collect();
                    if cards.is_empty() || col_h.get() <= 0. {
                        return;
                    }
                    // The cards shown, one after the other, while they fit; then as many more of
                    // their average height as the rest of the column holds.
                    let room = col_h.get() - 8.;
                    let (mut used, mut fits) = (0f32, 0usize);
                    for h in &cards {
                        if used + h > room {
                            break;
                        }
                        used += h + 4.;
                        fits += 1;
                    }
                    if fits == cards.len() {
                        let each = cards.iter().sum::<f32>() / cards.len() as f32 + 4.;
                        fits += ((room - used + 4.) / each).floor().max(0.) as usize;
                    }
                    let fits = fits.max(1);
                    let mut r = rooms.borrow_mut();
                    if r.get(&day) != Some(&fits) {
                        r.insert(day, fits);
                        window.refresh();
                    }
                });
        for (rank, it) in day_items.into_iter().take(shown_n).enumerate() {
            // D-184: a whole-day event is a full card too (the week's days scroll).
            let whole = false;
            // 07/12/2026: every key once (two cards with one key made the column shake).
            let mut key = match it {
                Item::Event(e) => format!("e{}", e.id),
                Item::Task(k) => format!("k{}", k.id),
                Item::Mirror(m, who) => format!("m{who}-{}-{}", m.start.unwrap_or(0), m.title),
            };
            let n = keys.entry(key.clone()).or_insert(0usize);
            *n += 1;
            if *n > 1 {
                key = format!("{key}#{n}");
            }
            if let Some(at) = sh.left_at
                && sh.leaving.contains(&it.key())
            {
                s.agenda.flip.leave(&key, at);
            }
            inner = inner.child(s.agenda.flip.item(
                key,
                format!("{day}-{rank}"),
                card(s, t, it, day, whole, cx),
            ));
        }
        if total > shown_n {
            inner = inner.child(plus_chip(s, t, day, total - shown_n, cx));
        }
        body = body.child(inner);
        bodies = bodies.child(body.test_support());
    }
    if hours {
        bodies = hour_grid(s, t, hour_cols, cx);
    }
    let main = div()
        .flex_1()
        .min_w_0()
        .min_h_0()
        .flex()
        .flex_col()
        .child(gutter(heads))
        // From Cleis stays at the very top, above the cards over several days (30/11/2026).
        .when(!all.is_empty(), |d| {
            let mut row = div().flex().border_b_1().border_color(t.line);
            for (ix, &day) in days.iter().enumerate() {
                let mut cell = div()
                    .flex_1()
                    .min_w_0()
                    .p(px(4.))
                    .flex()
                    .flex_col()
                    .gap(px(3.))
                    .when(ix + 1 < days.len(), |d| d.border_r_1().border_color(t.line));
                for m in all.iter().filter(|m| m.day == day) {
                    cell = cell.child(mark_line(t, m, false, cx));
                }
                row = row.child(cell);
            }
            d.child(gutter(row))
        })
        // Full cards over several days while they leave the days most of the height.
        .children({
            let n_lanes = lanes(long.clone(), &days).len() as f32;
            let tall = n_lanes * LANE_TALL <= (s.win_h - 200.) * 0.35;
            lanes_area(s, t, long, &days, tall, cx).map(gutter)
        })
        .when(hours, |d| {
            d.child(gutter(
                div().flex_none().child(
                    div()
                        .id("cal-untimed")
                        .max_h(px(118.))
                        .overflow_y_scroll()
                        .child(untimed_row),
                ),
            ))
        })
        .child(bodies);
    crate::marquee::begin("cal");
    let mut row =
        crate::marquee::area(s, div().flex_1().min_h_0().flex(), "cal", t, pick_cards, cx)
            .child(s.agenda.flip.area(main));
    if weekend_after {
        let sat = week_of(s) + 5;
        let (_, _, a) = work::ymd(sat);
        let (_, _, b) = work::ymd(sat + 1);
        row = row.child(
            div()
                .id("cal-weekend-strip")
                .w(px(28.))
                .flex_none()
                .h_full()
                .border_l_1()
                .border_color(t.line)
                .flex()
                .flex_col()
                .items_center()
                .pt(px(10.))
                .cursor_pointer()
                .text_size(TEXT_XS)
                .text_color(t.text_faint)
                .hover(|d| d.bg(t.surface_hover))
                .child(format!("{a}"))
                .child("–")
                .child(format!("{b}"))
                .tooltip(tip(tr("Show the weekend")))
                .on_click(
                    cx.listener(|this, _, _, cx| this.calendar_prefs(|p| p.weekends = true, cx)),
                )
                .test_support(),
        );
    }
    row
}

/// Mockup 66b: the hours of the days shown, in one area that scrolls (the morning shown first),
/// the hours' labels on its left.
fn hour_grid(s: &Session, t: &Tokens, cols: Div, cx: &mut Context<CleisApp>) -> Div {
    let handle = s.scrolls.handle("cal-hours");
    // The morning shown first, once the hours are laid out (their height known).
    if !s.agenda.hours_placed.get() {
        if f32::from(handle.max_offset().y) > 0. {
            s.agenda.hours_placed.set(true);
            let at = (7.5 * HOUR_H).min(f32::from(handle.max_offset().y));
            handle.set_offset(gpui_kit::point(px(0.), px(-at)));
        } else {
            cx.notify();
        }
    }
    let mut labels = div()
        .w(px(GUTTER))
        .flex_none()
        .relative()
        .h(px(24. * HOUR_H))
        .border_r_1()
        .border_color(t.line);
    for h in 1..24 {
        labels = labels.child(
            div()
                .absolute()
                .top(px(h as f32 * HOUR_H - 7.))
                .right(px(6.))
                .text_size(TEXT_XS)
                .text_color(t.text_faint)
                .child(format!("{h:02}:00")),
        );
    }
    div().flex_1().min_h_0().flex().child(
        div()
            .id("cal-hours")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&handle)
            .child(div().h(px(24. * HOUR_H)).flex().child(labels).child(cols))
            .test_support(),
    )
}

/// One day of the hours: its lines, its cards at their time and as tall as they last, the
/// hours swept by the pointer (a new event or task there), cards dropped at a time.
fn hour_column(
    s: &Session,
    t: &Tokens,
    day: i64,
    edge: bool,
    is_today: bool,
    placed: Vec<(Item, u16, u16, usize, usize)>,
    cx: &mut Context<CleisApp>,
) -> impl IntoElement {
    let cells = s.agenda.hour_cols.clone();
    let lit = t.accent_soft;
    let mut col = div()
        .id(SharedString::from(format!("hours-{day}")))
        .relative()
        .flex_1()
        .min_w_0()
        .h_full()
        .when(edge, |d| d.border_r_1().border_color(t.line))
        .child(
            gpui_kit::canvas(
                move |b, _, _| {
                    cells.borrow_mut().insert(day, b);
                },
                |_, _, _, _| {},
            )
            .absolute()
            .inset_0(),
        );
    for h in 1..24 {
        col = col.child(
            div()
                .absolute()
                .left_0()
                .right_0()
                .top(px(h as f32 * HOUR_H))
                .h(px(1.))
                .bg(t.line.opacity(0.6)),
        );
    }
    // The "+" of the hour under the pointer (08/12/2026, as the "+" of a day without the
    // hours): a new event or task over that hour. Under the cards.
    for h in 0..24u16 {
        let group = SharedString::from(format!("hour-cell-{day}-{h}"));
        col = col.child(
            div()
                .id(group.clone())
                .group(group.clone())
                .absolute()
                .left_0()
                .right_0()
                .top(px(h as f32 * HOUR_H))
                .h(px(HOUR_H))
                .child(
                    div()
                        .id(SharedString::from(format!("hour-add-{day}-{h}")))
                        .absolute()
                        .top(px(3.))
                        .right(px(4.))
                        .size(px(18.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(RADIUS_SM)
                        .cursor_pointer()
                        .invisible()
                        .group_hover(group.clone(), |d| d.visible())
                        .hover(|d| d.bg(t.surface_hover))
                        .child(icon("plus", 12., t.text_muted))
                        .tooltip(tip(tr("New event or task at that hour")))
                        .on_mouse_down(gpui_kit::MouseButton::Left, |_, _, cx| {
                            cx.stop_propagation()
                        })
                        .on_click(cx.listener(move |this, _, window, cx| {
                            cx.stop_propagation();
                            let kind = this.last_kind();
                            let from = h * 60;
                            this.new_in_hours(kind, day, from, from + 60, window, cx);
                        }))
                        .test_support(),
                ),
        );
    }
    // Now, on today's column.
    if is_today {
        use chrono::Timelike;
        let n = chrono::Local::now();
        let m = n.hour() as f32 * 60. + n.minute() as f32;
        col = col.child(
            div()
                .absolute()
                .left_0()
                .right_0()
                .top(px(m / 60. * HOUR_H))
                .h(px(2.))
                .bg(t.danger_text),
        );
    }
    // The hours swept by the pointer.
    let sweep = s
        .agenda
        .hour_drag
        .filter(|d| d.0 == day)
        .map(|(_, a, b)| swept(a, b))
        .or_else(|| {
            s.agenda
                .hour_pick
                .filter(|p| p.0 == day)
                .map(|(_, a, b, _)| (a, b))
        });
    // 08/12/2026: the hour cells swept are lit, under the cards (no box drawn over them).
    if let Some((a, b)) = sweep {
        for h in a / 60..b.div_ceil(60) {
            col = col.child(
                div()
                    .id(SharedString::from(format!("hour-lit-{day}-{h}")))
                    .absolute()
                    .left_0()
                    .right_0()
                    .top(px(h as f32 * HOUR_H + if h == 0 { 0. } else { 1. }))
                    .h(px(HOUR_H - if h == 0 { 0. } else { 1. }))
                    .bg(t
                        .primary
                        .opacity(if t.surface.l < 0.5 { 0.4 } else { 0.16 }))
                    .test_support(),
            );
        }
    }
    // Audit of 09/12 (point 11): a card stretches over the lanes to its right that are free
    // while it lasts (as in Google Calendar), and a narrow one tells its title and hours on
    // hover.
    let spans: Vec<(u16, u16, usize)> = placed.iter().map(|p| (p.1, p.2, p.3)).collect();
    for (it, a, b, c, n) in placed {
        let top = a as f32 / 60. * HOUR_H;
        let h = ((b - a) as f32 / 60. * HOUR_H - 2.).max(18.);
        let next_busy = spans
            .iter()
            .filter(|(x, y, l)| *l > c && *x < b && *y > a)
            .map(|(_, _, l)| *l)
            .min()
            .unwrap_or(n);
        let w = 1. / n as f32;
        let lanes = (next_busy - c).max(1) as f32;
        let narrow = n > 2 && lanes < 2.;
        let tip_text = format!(
            "{} · {:02}:{:02}–{:02}:{:02}",
            it.title(),
            a / 60,
            a % 60,
            b / 60,
            b % 60
        );
        col = col.child(
            div()
                .id(SharedString::from(format!("hour-card-{day}-{a}-{c}")))
                .absolute()
                .top(px(top + 1.))
                .h(px(h))
                .left(gpui_kit::relative(c as f32 * w))
                .w(gpui_kit::relative(w * lanes))
                .px(px(if narrow { 1. } else { 2. }))
                .when(narrow, |d| d.tooltip(tip(tip_text)))
                .child(card_sized(s, t, it, day, false, Some(h), cx)),
        );
    }
    let cells = s.agenda.hour_cols.clone();
    let cells2 = s.agenda.hour_cols.clone();
    let cells3 = s.agenda.hour_cols.clone();
    let cells4 = s.agenda.hour_cols.clone();
    col.drag_over::<super::agenda_org::CardDrag>(move |d, _, _, _| d.bg(lit.opacity(0.35)))
        .on_drag_move::<super::agenda_org::CardDrag>(cx.listener(
            move |this, ev: &gpui_kit::DragMoveEvent<super::agenda_org::CardDrag>, _, cx| {
                if ev.bounds.contains(&ev.event.position) {
                    let m = minute_at(f32::from(ev.bounds.top()), f32::from(ev.event.position.y));
                    let d = ev.drag(cx).clone();
                    if let Some(s) = this.session()
                        && s.agenda.drop_minute != Some(m)
                    {
                        s.agenda.drop_minute = Some(m);
                        s.agenda.preview_at = None;
                    }
                    this.drag_hover(&d, day, cx);
                }
            },
        ))
        .on_drop(
            cx.listener(move |this, d: &super::agenda_org::CardDrag, _, cx| {
                this.drop_card(d, day, cx)
            }),
        )
        .on_mouse_down(
            gpui_kit::MouseButton::Left,
            cx.listener(move |this, ev: &gpui_kit::MouseDownEvent, _, cx| {
                let Some(b) = cells.borrow().get(&day).copied() else {
                    return;
                };
                let m = minute_at(f32::from(b.top()), f32::from(ev.position.y));
                if let Some(s) = this.session() {
                    s.agenda.hour_pick = None;
                    s.agenda.hour_drag = Some((day, m, m));
                }
                cx.notify();
            }),
        )
        .on_mouse_move(
            cx.listener(move |this, ev: &gpui_kit::MouseMoveEvent, _, cx| {
                if ev.pressed_button != Some(gpui_kit::MouseButton::Left) {
                    return;
                }
                let Some(b) = cells2.borrow().get(&day).copied() else {
                    return;
                };
                let m = minute_at(f32::from(b.top()), f32::from(ev.position.y));
                if let Some(s) = this.session()
                    && let Some(d) = s.agenda.hour_drag.as_mut()
                    && d.0 == day
                    && d.2 != m
                {
                    d.2 = m;
                    cx.notify();
                }
            }),
        )
        .on_mouse_up(
            gpui_kit::MouseButton::Left,
            cx.listener(move |this, ev: &gpui_kit::MouseUpEvent, window, cx| {
                let _ = &cells3;
                this.hours_released(day, ev.position, ev.click_count, window, cx);
            }),
        )
        .on_mouse_up_out(
            gpui_kit::MouseButton::Left,
            cx.listener(move |this, _: &gpui_kit::MouseUpEvent, _, cx| {
                let _ = &cells4;
                if let Some(s) = this.session()
                    && s.agenda.hour_drag.is_some_and(|d| d.0 == day)
                {
                    s.agenda.hour_drag = None;
                    cx.notify();
                }
            }),
        )
        .test_support()
}

/// The menu of the hours swept (mockup 66b): a new event over them, or a task that long.
pub(super) fn hour_menu(s: &Session, t: &Tokens, cx: &mut Context<CleisApp>) -> Option<AnyElement> {
    let (day, a, b, at) = s.agenda.hour_pick?;
    let span = b - a;
    let menu = menu_box(t)
        .id("hour-menu")
        .w(px(230.))
        .child(
            menu_item(
                "hour-new-event",
                t,
                Some("calendar"),
                crate::trf!(
                    "New event · {}–{}",
                    work::clock(a),
                    work::clock(b.min(24 * 60 - 1))
                ),
                false,
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                this.new_in_hours(FormKind::Event, day, a, b, window, cx)
            }))
            .test_support(),
        )
        .child(
            menu_item(
                "hour-new-task",
                t,
                Some("checkbox"),
                crate::trf!("New task · {}", work::duration(u32::from(span))),
                false,
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                this.new_in_hours(FormKind::Task, day, a, b, window, cx)
            }))
            .test_support(),
        );
    Some(
        gpui_kit::deferred(
            gpui_kit::anchored()
                .position(at)
                .snap_to_window()
                .child(crate::ui::drop_in(menu)),
        )
        .with_priority(2)
        .into_any_element(),
    )
}

impl CleisApp {
    /// The pointer released over the hours: a sweep opens the menu of the whole hours it
    /// covers; a double click makes an event for the hour under it.
    pub fn hours_released(
        &mut self,
        day: i64,
        at: gpui_kit::Point<gpui_kit::Pixels>,
        clicks: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(s) = self.session() else { return };
        let Some((d, a, b)) = s.agenda.hour_drag.take() else {
            return;
        };
        if d != day {
            cx.notify();
            return;
        }
        let (from, to) = swept(a, b);
        if a != b {
            s.agenda.hour_pick = Some((day, from, to, at));
            cx.notify();
            return;
        }
        if clicks >= 2 {
            // The hour under the pointer.
            let end = to.min(24 * 60 - 5);
            self.new_in_hours(FormKind::Event, day, from, end, window, cx);
            return;
        }
        self.close_work_detail(cx);
        cx.notify();
    }

    /// The form of a new event or task over the hours chosen.
    pub fn new_in_hours(
        &mut self,
        kind: FormKind,
        day: i64,
        from: u16,
        to: u16,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(s) = self.session() {
            s.agenda.hour_pick = None;
            s.agenda.hour_drag = None;
        }
        self.show_form(kind, None, None, Some(day), window, cx);
        if let Some(f) = self.session().and_then(|s| s.agenda.form.as_mut()) {
            match kind {
                FormKind::Event => {
                    f.all_day = false;
                    f.start = from;
                    f.end = to.min(24 * 60 - 5);
                }
                _ => {
                    f.time = Some(from);
                    f.duration = u32::from(to - from);
                }
            }
        }
        cx.notify();
    }
}

// ---------- month ----------

fn month(s: &Session, t: &Tokens, cx: &mut Context<CleisApp>) -> impl IntoElement {
    let days = shown_days(s);
    let ui = &s.agenda;
    let p = &s.prefs.calendar;
    let per_week = if p.weekends { 7 } else { 5 };
    let now = today();
    let (_, m, _) = work::ymd(ui.day);
    let from = *days.first().unwrap_or(&ui.day);
    let to = *days.last().unwrap_or(&ui.day);
    let all = marks(s, from, to);
    let sh = drawn(s);
    let mut heads = div()
        .h(px(28.))
        .flex_none()
        .flex()
        .border_b_1()
        .border_color(t.line);
    for k in 0..per_week {
        heads = heads.child(
            div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .text_size(TEXT_SM)
                .text_color(t.text_muted)
                .when(k + 1 < per_week, |d| d.border_r_1().border_color(t.line))
                .child(tr(work::WEEKDAYS[k])),
        );
    }
    // D-183: the weeks scroll when the window is too low for their From Cleis lines and
    // cards over several days (they ran over the next week).
    let mut grid = div()
        .id("month-weeks")
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .overflow_y_scroll();
    let weeks: Vec<&[i64]> = days.chunks(per_week).collect();
    let rows = weeks.len();
    const TOP: usize = 2;
    // What each week needs before its cards (its day numbers, From Cleis, the cards over
    // several days), then the height left shared out: the cards a day shows (D-183).
    let need_of = |w: &[i64]| -> f32 {
        let mut long: Vec<Item> = vec![];
        let mut seen = std::collections::BTreeSet::new();
        for &day in w {
            for it in on_day(&sh, day) {
                if it.long() && seen.insert(it.key()) {
                    long.push(it);
                }
            }
        }
        let lanes_h = lanes(long, w).len();
        let top_n = w
            .iter()
            .map(|d| all.iter().filter(|x| x.day == *d).count().min(TOP))
            .max()
            .unwrap_or(0);
        24. + if top_n > 0 {
            top_n as f32 * 23. + 3.
        } else {
            0.
        } + if lanes_h > 0 {
            lanes_h as f32 * 28. + 4.
        } else {
            0.
        } + 30.
    };
    let needs: f32 = weeks.iter().map(|w| need_of(w)).sum();
    let extra = ((s.win_h - 150. - needs) / rows.max(1) as f32).max(0.);
    // One count for the month (see the week's).
    let mut keys: std::collections::HashMap<String, usize> = Default::default();
    for (wi, w) in weeks.into_iter().enumerate() {
        let mut long: Vec<Item> = vec![];
        let mut seen = std::collections::BTreeSet::new();
        for &day in w {
            for it in on_day(&sh, day) {
                if it.long() && seen.insert(it.key()) {
                    long.push(it);
                }
            }
        }
        let lanes_h = lanes(long.clone(), w).len();
        // What the busiest day of the week needs for full cards (its From Cleis lines under the
        // top two included).
        let day_need = |day: i64| -> f32 {
            let singles = on_day(&sh, day).into_iter().filter(|i| !i.long()).count();
            let marks_n = all
                .iter()
                .filter(|x| x.day == day)
                .count()
                .saturating_sub(TOP);
            singles as f32 * (TALL_H + 3.) + marks_n as f32 * 27.
        };
        let busiest = w.iter().map(|d| day_need(*d)).fold(0., f32::max);
        // D-184, 03/12/2026: full cards over several days whenever the week has the room for
        // them and the days' full cards (it kept a full card's room even for an empty week,
        // and went thin when there was no need).
        let tall_lanes = lanes_h > 0 && lanes_h as f32 * (LANE_TALL - 28.) + busiest <= 26. + extra;
        let extra = if tall_lanes {
            extra - lanes_h as f32 * (LANE_TALL - 28.)
        } else {
            extra
        };
        let lane_step = if tall_lanes { LANE_TALL } else { 28. };
        // From Cleis at the top of the week, above the cards over several days (two a day; the
        // others counted in "+ more").
        let top_n = w
            .iter()
            .map(|d| all.iter().filter(|x| x.day == *d).count().min(TOP))
            .max()
            .unwrap_or(0);
        let mut tops = div().flex_none().flex();
        let mut nums = div().flex_none().flex();
        let mut cells = div().flex_1().min_h_0().flex();
        for (k, &day) in w.iter().enumerate() {
            let (_, dm, dd) = work::ymd(day);
            let inside = dm == m;
            let is_today = day == now;
            let edge = k + 1 < w.len();
            nums = nums.child(
                drop_head(div(), t, day, cx)
                    .px(px(4.))
                    .pt(px(4.))
                    .flex()
                    .justify_end()
                    .gap(px(2.))
                    .when(edge, |d| d.border_r_1().border_color(t.line))
                    .child(day_plus(s, day, t, cx))
                    .child(
                        div()
                            .h(px(20.))
                            .min_w(px(20.))
                            .px(px(5.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_full()
                            .text_size(TEXT_SM)
                            .when(is_today, |d| {
                                d.bg(t.primary)
                                    .text_color(t.primary_ink)
                                    .font_weight(W_MEDIUM)
                            })
                            .when(!is_today, |d| {
                                d.text_color(if inside { t.text_muted } else { t.text_faint })
                            })
                            .child(if dd == 1 && !inside {
                                crate::trf!("{} 1@@first of a month", tr(month_short(dm)))
                            } else {
                                dd.to_string()
                            }),
                    ),
            );
            let singles: Vec<Item> = on_day(&sh, day).into_iter().filter(|i| !i.long()).collect();
            let mut day_marks: Vec<&Mark> = all.iter().filter(|x| x.day == day).collect();
            let rest = day_marks.split_off(day_marks.len().min(TOP));
            let mut top = div()
                .flex_1()
                .min_w_0()
                .px(px(4.))
                .flex()
                .flex_col()
                .gap(px(3.))
                .when(top_n > 0, |d| d.pb(px(3.)))
                .when(edge, |d| d.border_r_1().border_color(t.line));
            for mk in &day_marks {
                top = top.child(mark_line(t, mk, true, cx));
            }
            tops = tops.child(top);
            let day_marks = rest;
            let total = singles.len() + day_marks.len();
            // As many lines as the week's height holds once the day's number, From Cleis and
            // the cards over several days have theirs (D-183: read from the window's height,
            // not guessed: a tall week showed only "+4 more").
            let room: usize = ((26. + extra) / 27.).floor().max(1.) as usize;
            let shown_n = if total > room { room - 1 } else { room };
            // D-184: full cards when the day holds them all, thin ones otherwise.
            let tall =
                singles.len() as f32 * (TALL_H + 3.) + day_marks.len() as f32 * 27. <= 26. + extra;
            let mut cell = day_hover(drop_cell(div(), t, day, cx), day, false, cx)
                .on_mouse_down(
                    gpui_kit::MouseButton::Right,
                    super::ctx::on_right(super::ctx::CtxTarget::Day(day), cx),
                )
                .overflow_hidden()
                .px(px(4.))
                .pb(px(4.))
                .flex()
                .flex_col()
                .gap(px(3.))
                .when(edge, |d| d.border_r_1().border_color(t.line))
                .on_click(
                    cx.listener(move |this, ev: &gpui_kit::ClickEvent, window, cx| {
                        if ev.click_count() >= 2 {
                            this.open_new_on(this.last_kind(), Some(day), window, cx);
                        } else {
                            this.close_work_detail(cx);
                        }
                    }),
                );
            let mut n = 0;
            for mk in &day_marks {
                if n < shown_n {
                    cell = cell.child(mark_line(t, mk, true, cx));
                }
                n += 1;
            }
            for (rank, it) in singles.into_iter().enumerate() {
                if n < shown_n {
                    // Dropped on another day, the card glides there (D-183).
                    let mut key = format!("mo-{}", it.key());
                    let c = keys.entry(key.clone()).or_insert(0usize);
                    *c += 1;
                    if *c > 1 {
                        key = format!("{key}#{c}");
                    }
                    if let Some(at) = sh.left_at
                        && sh.leaving.contains(&it.key())
                    {
                        s.agenda.month_flip.leave(&key, at);
                    }
                    cell = cell.child(s.agenda.month_flip.item(
                        key,
                        format!("{day}-{rank}"),
                        card(s, t, it, day, !tall, cx),
                    ));
                }
                n += 1;
            }
            // Mockup 80a (D-262): "+N" opens the whole day over the month.
            if total > shown_n {
                cell = cell.child(plus_chip(s, t, day, total - shown_n, cx));
            }
            cells = cells.child(cell.test_support());
        }
        // What a week holds before its first card: the day's number, From Cleis, the cards
        // over several days; then one line at least.
        let need =
            24. + if top_n > 0 {
                top_n as f32 * 23. + 3.
            } else {
                0.
            } + if lanes_h > 0 {
                lanes_h as f32 * lane_step + 4.
            } else {
                0.
            } + 30.;
        grid = grid.child(
            div()
                .id(SharedString::from(format!("mweek-{wi}")))
                // Its need, then its share of what is left (the cards it shows count on it).
                .flex_grow(1.)
                .flex_basis(px(need))
                .min_h(px(need))
                .flex_shrink_0()
                .overflow_hidden()
                .flex()
                .flex_col()
                .when(wi + 1 < rows, |d| d.border_b_1().border_color(t.line))
                .child(nums)
                .when(top_n > 0, |d| d.child(tops))
                .children(lanes_area(s, t, long, w, tall_lanes, cx).map(|a| a.border_b_0()))
                .child(cells),
        );
    }
    crate::marquee::begin("cal");
    crate::marquee::area(
        s,
        div().flex_1().min_h_0().flex().flex_col(),
        "cal",
        t,
        pick_cards,
        cx,
    )
    .child(heads)
    .child(s.agenda.month_flip.area(grid))
}

/// The cards a rectangle drawn over the days touches (D-184): picked, as by Ctrl+click.
fn pick_cards(this: &mut CleisApp, keys: Vec<String>, _cx: &mut Context<CleisApp>) {
    let Some(s) = this.session() else { return };
    let mut v = vec![];
    for e in &s.agenda.events {
        if keys.contains(&format!("e{}", e.id)) {
            v.push((Some(e.id), None));
        }
    }
    for k in &s.agenda.tasks {
        if keys.contains(&format!("k{}", k.id)) {
            v.push((None, Some(k.id)));
        }
    }
    s.agenda.several = v;
}

// ---------- My Tasks ----------

pub(super) fn task_check(
    id: SharedString,
    t: &Tokens,
    done: bool,
    size: f32,
    task: TaskId,
    cx: &mut Context<CleisApp>,
) -> impl IntoElement {
    // Mockup 71a: the one checkbox of Cleis, in a target as big as `size`.
    div()
        .id(id)
        .size(px(size))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .child(crate::ui::tick_box(t, done))
        .tooltip(tip(if done {
            tr("Mark as not done")
        } else {
            tr("Mark as done")
        }))
        .on_click(cx.listener(move |this, _, _, cx| {
            cx.stop_propagation();
            this.toggle_task(task, cx)
        }))
        .test_support()
}

/// The groups of My Tasks: late, today, then each later day of the coming week, later, no date.
/// The groups of My Tasks over its own span: late ones (when the span reaches today), each day
/// (today always, the others when they hold something), those without a date.
/// A group of My Tasks: its date (or Overdue, No date) and, smaller, Today, Tomorrow or the
/// weekday.
type TaskGroup<'a> = ((String, Option<String>), Vec<&'a Task>, Option<i64>);

fn task_groups(s: &Session) -> Vec<TaskGroup<'_>> {
    let now = today();
    let ui = &s.agenda;
    // D-184: in the Team view, the tasks of the people and groups shown too.
    let shown = if s.prefs.calendar.view == "team" {
        super::agenda_org::shown_people(s)
    } else {
        vec![]
    };
    let mine: Vec<&Task> = ui
        .tasks
        .iter()
        .filter(|t| {
            super::agenda_org::my_task(s, t)
                || (!shown.is_empty() && super::agenda_org::shows_task(s, t, &shown))
        })
        .collect();
    let days: Vec<i64> = match s.prefs.calendar.tasks_span.as_str() {
        // The week the grid shows (the coming one on a weekend, weekends hidden).
        "week" => {
            let w = week_of(s);
            (w..w + 7).collect()
        }
        "month" => {
            let (y, m, _) = work::ymd(ui.day.max(now));
            let first = work::days(y, m, 1);
            (first..first + i64::from(work::month_len(y, m))).collect()
        }
        _ => vec![now],
    };
    let mut out = vec![];
    // A task over several days is listed once, on the first day it shows.
    let mut seen = std::collections::BTreeSet::new();
    if days.last().is_some_and(|d| *d >= now) {
        let mut late: Vec<&Task> = mine
            .iter()
            .copied()
            .filter(|t| t.overdue(now) && seen.insert(t.id))
            .collect();
        late.sort_by_key(|t| (t.day, t.time));
        // Request of 15/12/2026, 11:40: the last two working days' only, unless See all.
        let before = late.len();
        if !ui.all_late {
            let from = work::working_days_back(now, 2);
            late.retain(|t| t.last_day().is_some_and(|d| d >= from));
        }
        ui.late_hidden.set(before - late.len());
        if !late.is_empty() || before > 0 {
            out.push(((tr("Overdue").to_owned(), None), late, None));
        }
    }
    for &day in &days {
        let mut v: Vec<&Task> = mine
            .iter()
            .copied()
            .filter(|t| t.on(day) && !t.overdue(now) && seen.insert(t.id))
            .collect();
        v.sort_by_key(|t| {
            (
                t.done.is_some(),
                t.time.is_none(),
                t.time,
                t.title.to_lowercase(),
            )
        });
        if v.is_empty() && day != now && days.len() > 1 && others_tasks(s, day).is_empty() {
            continue;
        }
        // 01/12/2026: the date first; Today, Tomorrow or the weekday smaller and grey beside it.
        let name = if day == now {
            tr("Today").to_owned()
        } else if day == now + 1 {
            tr("Tomorrow").to_owned()
        } else {
            tr(work::WEEKDAYS_LONG[work::weekday(day) as usize]).to_owned()
        };
        out.push(((month_day(day), Some(name)), v, Some(day)));
    }
    let mut undated: Vec<&Task> = mine
        .iter()
        .copied()
        .filter(|t| t.day.is_none() && t.done.is_none())
        .collect();
    undated.sort_by_key(|t| t.created);
    if !undated.is_empty() {
        out.push(((tr("No date").to_owned(), None), undated, None));
    }
    out
}

fn my_tasks(s: &Session, t: &Tokens, cx: &mut Context<CleisApp>) -> impl IntoElement {
    let now = today();
    let team = s.prefs.calendar.view == "team";
    let mut list = div()
        .id("my-tasks")
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .flex()
        .flex_col();
    let groups = task_groups(s);
    if groups
        .iter()
        .all(|(_, v, d)| v.is_empty() && d.is_none_or(|d| others_tasks(s, d).is_empty()))
    {
        list = list.child(
            div()
                .p(px(24.))
                .flex()
                .flex_col()
                .items_center()
                .gap(px(8.))
                .text_color(t.text_muted)
                .child(tr("No task today"))
                .child(
                    button("tasks-new", t, BtnKind::Default, false)
                        .child(icon("plus", 14., t.text_muted))
                        .child(tr("New task"))
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.open_new_on(FormKind::Task, Some(today()), window, cx)
                        }))
                        .test_support(),
                ),
        );
    }
    for ((name, date), tasks, day) in groups {
        let late_group = day.is_none() && name == tr("Overdue");
        let others = day.map(|d| others_tasks(s, d)).unwrap_or_default();
        let total: u32 = tasks.iter().filter_map(|t| t.duration).sum();
        list = list.child(
            div()
                .h(px(34.))
                .flex_none()
                .flex()
                .items_center()
                .px(px(14.))
                // 01/12/2026: the days' lines on a light grey, apart from the tasks.
                .bg(t.surface_active)
                .border_b_1()
                .border_color(t.line)
                .font_weight(W_MEDIUM)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .items_baseline()
                        .gap(px(6.))
                        .child(name)
                        .when_some(date, |d, date| {
                            d.child(
                                div()
                                    .text_size(TEXT_XS)
                                    .font_weight(gpui_kit::FontWeight::NORMAL)
                                    .text_color(t.text_muted)
                                    .whitespace_nowrap()
                                    .child(date),
                            )
                        }),
                )
                .child(
                    div()
                        .text_size(TEXT_XS)
                        .text_color(t.text_muted)
                        .child(if total > 0 {
                            format!("{} · {}", tasks.len() + others.len(), work::duration(total))
                        } else {
                            (tasks.len() + others.len()).to_string()
                        }),
                ),
        );
        for task in tasks {
            let id = task.id;
            let on = s.agenda.task == Some(id);
            let done = task.done.is_some();
            let mut sub = vec![];
            if let Some(tm) = task.time {
                sub.push(work::clock(tm));
            }
            let late = task.overdue(now);
            let notes_line = task.notes.lines().next().unwrap_or("").to_owned();
            if !notes_line.is_empty() {
                sub.push(notes_line);
            }
            let sub = sub.join(" · ");
            let (n_done, n) = (task.subtasks_done(), task.subtasks.len());
            list = list.child(
                div()
                    .id(SharedString::from(format!("task-{id}")))
                    .min_h(px(47.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .px(px(14.))
                    .border_b_1()
                    .border_color(t.line)
                    .cursor_pointer()
                    .when(on, |d| d.bg(t.accent_soft))
                    .when(!on, |d| d.hover(|d| d.bg(t.surface_hover)))
                    .child(task_check(
                        format!("task-done-{id}").into(),
                        t,
                        done,
                        20.,
                        id,
                        cx,
                    ))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .font_weight(W_MEDIUM)
                                    .overflow_hidden()
                                    .text_ellipsis()
                                    .whitespace_nowrap()
                                    .when(done, |d| d.line_through().text_color(t.text_muted))
                                    .child(task.title.clone()),
                            )
                            .when(!sub.is_empty() || late, |d| {
                                d.child(
                                    div()
                                        .flex()
                                        .gap(px(6.))
                                        .text_size(TEXT_XS)
                                        .text_color(t.text_muted)
                                        .child(
                                            div()
                                                .overflow_hidden()
                                                .text_ellipsis()
                                                .whitespace_nowrap()
                                                .child(sub),
                                        )
                                        .when(late, |d| {
                                            d.child(
                                                div()
                                                    .text_color(t.danger_text)
                                                    .child(tr("Overdue")),
                                            )
                                        }),
                                )
                            }),
                    )
                    .when(n > 0, |d| {
                        d.child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(4.))
                                .text_size(TEXT_SM)
                                .text_color(t.text_muted)
                                .child(icon("subtask", 13., t.text_muted))
                                .child(format!("{n_done}/{n}")),
                        )
                    })
                    // D-184: in the Team view, whose task it is: their small faces, the names
                    // under the pointer.
                    .when(team, |d| {
                        // No one chosen: its author's (D-144).
                        let who: Vec<Person> = if task.assignees.is_empty() && task.named.is_empty()
                        {
                            task.author
                                .or_else(|| s.org.as_ref().and_then(|o| o.me()).map(|m| m.id))
                                .map(Person::Member)
                                .into_iter()
                                .collect()
                        } else {
                            task.assignees.clone()
                        };
                        if who.is_empty() && task.named.is_empty() {
                            return d;
                        }
                        {
                            let names: Vec<String> = who
                                .iter()
                                .map(|p| person_name(s, p))
                                .chain(task.named.iter().cloned())
                                .collect();
                            d.child(
                                div()
                                    .id(SharedString::from(format!("task-who-{id}")))
                                    .flex_none()
                                    .child(faces_named(s, t, &who, &task.named))
                                    .tooltip(tip(names.join(", "))),
                            )
                        }
                    })
                    // Audit of 09/12 (point 14): as wide as its text (a fixed 56 px left a
                    // gap before the face while the title was cut).
                    .child(
                        div()
                            .flex_none()
                            .min_w(px(if team { 24. } else { 56. }))
                            .flex()
                            .justify_end()
                            .text_size(TEXT_SM)
                            .text_color(t.text_muted)
                            .whitespace_nowrap()
                            .child(task.duration.map(work::duration).unwrap_or_default()),
                    )
                    .on_mouse_down(
                        gpui_kit::MouseButton::Right,
                        super::ctx::on_right(super::ctx::CtxTarget::Work(None, Some(id)), cx),
                    )
                    .on_click(
                        cx.listener(move |this, _, window, cx| this.select_task(id, window, cx)),
                    )
                    .test_support(),
            );
        }
        // Request of 15/12/2026, 11:40: the older overdue tasks folded; See all shows them.
        let hidden = s.agenda.late_hidden.get();
        if late_group && (hidden > 0 || s.agenda.all_late) {
            let all = s.agenda.all_late;
            list = list.child(
                div()
                    .id("late-see-all")
                    .h(px(34.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .px(px(14.))
                    .border_b_1()
                    .border_color(t.line)
                    .text_size(TEXT_SM)
                    .text_color(t.accent_text)
                    .cursor_pointer()
                    .hover(|d| d.bg(t.surface_hover))
                    .child(if all {
                        tr("Show the last two working days").to_owned()
                    } else {
                        crate::trf!("See all ({})", hidden)
                    })
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(s) = this.session() {
                            s.agenda.all_late = !s.agenda.all_late;
                        }
                        cx.notify();
                    }))
                    .test_support(),
            );
        }
        // 07/12/2026: in the Team view, the tasks of the people and groups shown (from what
        // they publish of their calendar), read only, with their face.
        for (ix, (m, who)) in others.into_iter().enumerate() {
            let mut sub = vec![];
            if let Some(tm) = m.start {
                sub.push(work::clock(tm));
            }
            if let Some(du) = m.minutes {
                sub.push(work::duration(du));
            }
            let name = super::agenda_org::member(s, who)
                .map(|x| x.name.clone())
                .unwrap_or_default();
            list = list.child(
                div()
                    .id(SharedString::from(format!(
                        "other-task-{who}-{}-{ix}",
                        day.unwrap_or(0)
                    )))
                    .min_h(px(47.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .px(px(14.))
                    .border_b_1()
                    .border_color(t.line)
                    .child(face_sized(
                        s,
                        t,
                        &cleis_core::work::Person::Member(who),
                        20.,
                    ))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .font_weight(W_MEDIUM)
                                    .text_color(t.text_muted)
                                    .overflow_hidden()
                                    .text_ellipsis()
                                    .whitespace_nowrap()
                                    .child(if m.title.is_empty() {
                                        tr("Busy").to_owned()
                                    } else {
                                        m.title.clone()
                                    }),
                            )
                            .child(
                                div()
                                    .text_size(TEXT_XS)
                                    .text_color(t.text_muted)
                                    .overflow_hidden()
                                    .text_ellipsis()
                                    .whitespace_nowrap()
                                    .child(if sub.is_empty() {
                                        name
                                    } else {
                                        format!("{} · {name}", sub.join(" · "))
                                    }),
                            ),
                    )
                    .tooltip(crate::ui::tip(tr("From their calendar"))),
            );
        }
    }
    list
}

/// The tasks of the people and groups the Team view shows on `day` (their published calendar).
fn others_tasks(
    s: &Session,
    day: i64,
) -> Vec<(&cleis_core::work::MirrorItem, cleis_core::MemberId)> {
    if s.prefs.calendar.view != "team" {
        return vec![];
    }
    let people = super::agenda_org::shown_people(s);
    let mut v: Vec<_> = super::agenda_org::shown_mirrors(s, &people)
        .into_iter()
        .flat_map(|m| m.items.iter().map(move |i| (i, m.member)))
        .filter(|(i, _)| i.is_task() && i.day == day)
        .collect();
    v.sort_by_key(|(i, _)| (i.start.is_none(), i.start, i.title.to_lowercase()));
    v
}

fn task_detail(
    s: &Session,
    task: &Task,
    in_panel: bool,
    t: &Tokens,
    window: &Window,
    cx: &mut Context<CleisApp>,
) -> impl IntoElement {
    // Mockup 81c-A: the card shown on the right edits in place (not the one of My Tasks).
    let boxes = s.agenda.detail_boxes.as_ref().filter(|b| {
        in_panel
            && b.of == Detail::Task(task.id)
            && s.agenda.card_editing == Some(Detail::Task(task.id))
    });
    // Remark of 13:54: the card condensed as before; its pen (top right) opens the lines.
    let edit_button = in_panel.then(|| edit_toggle(s, Detail::Task(task.id), t, cx));
    let id = task.id;
    let done = task.done.is_some();
    let mut meta = vec![];
    if let Some(d) = task.day {
        meta.push(if d == today() {
            tr("today").to_owned()
        } else {
            short_date(d)
        });
    }
    if let Some(tm) = task.time {
        meta.push(work::clock(tm));
    }
    if let Some(du) = task.duration {
        meta.push(work::duration(du));
    }
    let mut subs = div().flex().flex_col();
    for (i, st) in task.subtasks.iter().enumerate() {
        let on = st.done;
        let ok = t.success_text;
        subs = subs.child(
            div()
                .id(SharedString::from(format!("sub-{i}")))
                .group(SharedString::from(format!("subrow-{i}")))
                .h(px(32.))
                .flex()
                .items_center()
                .gap(px(10.))
                .px(px(14.))
                .cursor_pointer()
                .hover(|d| d.bg(t.surface_hover))
                .child(
                    div()
                        .size(px(18.))
                        .flex_none()
                        .rounded(px(5.))
                        .border_1()
                        .border_color(if on { ok } else { t.line_strong })
                        .when(on, |d| d.bg(ok.opacity(0.16)).child(icon("check", 12., ok)))
                        .flex()
                        .items_center()
                        .justify_center(),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .text_ellipsis()
                        .whitespace_nowrap()
                        .when(on, |d| d.line_through().text_color(t.text_muted))
                        .child(st.title.clone()),
                )
                .child(
                    div()
                        .invisible()
                        .group_hover(SharedString::from(format!("subrow-{i}")), |d| d.visible())
                        .child(
                            icon_button(SharedString::from(format!("sub-del-{i}")), t, "x", true)
                                .tooltip(tip(tr("Remove")))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.remove_subtask(id, i, cx)
                                }))
                                .test_support(),
                        ),
                )
                .on_click(cx.listener(move |this, _, _, cx| this.toggle_subtask(id, i, cx)))
                .test_support(),
        );
    }
    let adding = s.agenda.subtask.as_ref().map(|(i, _)| i.clone());
    div()
        .id("task-detail")
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .overflow_y_scroll()
        .child(
            div()
                .p(px(14.))
                .flex()
                .items_start()
                .gap(px(10.))
                .border_b_1()
                .border_color(t.line)
                .child(div().pt(px(2.)).child(task_check(
                    "detail-done".into(),
                    t,
                    done,
                    20.,
                    id,
                    cx,
                )))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .child(match boxes {
                            Some(b) => detail_title(t, &b.title),
                            None => div()
                                .text_size(TEXT_LG)
                                .font_weight(W_STRONG)
                                .when(done, |d| d.line_through().text_color(t.text_muted))
                                .child(task.title.clone()),
                        })
                        .when(!meta.is_empty(), |d| {
                            d.child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(5.))
                                    .text_size(TEXT_XS)
                                    .text_color(t.text_muted)
                                    .child(icon("calendar", 11., t.text_muted))
                                    .child(meta.join(" · ")),
                            )
                        }),
                )
                .children(edit_button)
                .child(
                    icon_button("detail-close", t, "x", true)
                        .tooltip(tip(tr("Close")))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(s) = this.session() {
                                if in_panel {
                                    s.agenda.detail = None;
                                } else {
                                    s.agenda.task = None;
                                }
                                s.agenda.subtask = None;
                            }
                            cx.notify();
                        }))
                        .test_support(),
                ),
        )
        .child(task_props(s, task, boxes.is_some(), t, window, cx))
        .child(
            div()
                .flex()
                .items_center()
                .h(px(36.))
                .px(px(14.))
                .text_size(TEXT_XS)
                .font_weight(W_MEDIUM)
                .text_color(t.text_muted)
                .child(div().flex_1().child(if task.subtasks.is_empty() {
                    tr("Subtasks").to_owned()
                } else {
                    crate::trf!(
                        "Subtasks · {} / {}",
                        task.subtasks_done(),
                        task.subtasks.len()
                    )
                }))
                .child(
                    icon_button("sub-add", t, "plus", true)
                        .tooltip(tip(tr("Add a subtask")))
                        .on_click(
                            cx.listener(move |this, _, window, cx| this.start_subtask(window, cx)),
                        )
                        .test_support(),
                ),
        )
        .child(subs)
        .when_some(adding, |d, input| {
            d.child(
                div()
                    .px(px(14.))
                    .py(px(4.))
                    .child(Input::new(&input).id("sub-input")),
            )
        })
        .when_some(boxes, |d, b| d.child(detail_notes(t, &b.notes)))
        .when(boxes.is_none() && !task.notes.is_empty(), |d| {
            d.child(
                div()
                    .mt(px(8.))
                    .p(px(14.))
                    .border_t_1()
                    .border_color(t.line)
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(
                        div()
                            .text_size(TEXT_XS)
                            .font_weight(W_MEDIUM)
                            .text_color(t.text_muted)
                            .child(tr("Notes")),
                    )
                    .child(
                        div()
                            .text_size(TEXT_SM)
                            .text_color(t.text_muted)
                            .child(task.notes.clone()),
                    ),
            )
        })
        .test_support()
}

/// A row of a detail: its label on the left, its value.
pub(super) fn prop_row(t: &Tokens, label: &str, value: impl IntoElement) -> Div {
    div()
        .min_h(px(30.))
        .px(px(14.))
        .flex()
        .items_center()
        .gap(px(10.))
        .child(
            div()
                .w(px(96.))
                .flex_none()
                .text_size(TEXT_SM)
                .text_color(t.text_muted)
                .child(label.to_owned()),
        )
        .child(div().flex_1().min_w_0().text_size(TEXT_SM).child(value))
}

/// A task's assignees, its day, its repeat, its page, who added it (mockup Lib-Task).
fn task_props(
    s: &Session,
    task: &Task,
    edit: bool,
    t: &Tokens,
    window: &Window,
    cx: &mut Context<CleisApp>,
) -> Div {
    let mut d = div()
        .py(px(8.))
        .flex()
        .flex_col()
        .border_b_1()
        .border_color(t.line);
    // Mockup 81c-A: each line opens the form's own control under it.
    if edit {
        let mut who = div().flex().flex_wrap().gap(px(6.));
        for p in &task.assignees {
            who = who.child(pill(s, t, p, None, cx));
        }
        for n in &task.named {
            who = who.child(named_face(t, n));
        }
        if task.assignees.is_empty() && task.named.is_empty() {
            who = who.child(div().text_color(t.text_faint).child(tr("No one")));
        }
        d = d.child(line_row(
            s,
            t,
            Line::People,
            tr("Assignees"),
            who,
            window,
            cx,
        ));
        d = d.child(line_row(
            s,
            t,
            Line::When,
            tr("When"),
            task_when(task),
            window,
            cx,
        ));
        let project = task
            .page
            .filter(|p| s.library.nodes.contains_key(p))
            .map(|p| (super::library::title_of(&s.library, p), p));
        d = d.child(line_row(
            s,
            t,
            Line::Project,
            tr("Project"),
            match project {
                Some((name, p)) => div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .child(icon("file", 13., t.text_muted))
                    .child(name)
                    .children(project_no(s, p, t)),
                None => div().text_color(t.text_faint).child(tr("None")),
            },
            window,
            cx,
        ));
        d = d.child(line_row(
            s,
            t,
            Line::Repeat,
            tr("Repeat"),
            repeat_value(t, task.repeat),
            window,
            cx,
        ));
        return task_extra_rows(s, task, d, t, cx);
    }
    if !task.assignees.is_empty() || !task.named.is_empty() {
        let mut who = div().flex().flex_wrap().gap(px(6.));
        for p in &task.assignees {
            who = who.child(pill(s, t, p, None, cx));
        }
        for n in &task.named {
            who = who.child(
                div()
                    .h(px(26.))
                    .pl(px(4.))
                    .pr(px(10.))
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .rounded_full()
                    .bg(t.surface_active)
                    .child(avatar(t, &crate::org::initials(n), 18.))
                    .child(n.clone()),
            );
        }
        d = d.child(prop_row(t, tr("Assignees"), who));
    }
    d = d.child(prop_row(t, tr("When"), task_when(task)));
    if task.repeat != Repeat::Never {
        d = d.child(prop_row(
            t,
            tr("Repeat"),
            tr_dynamic_label(task.repeat.label()),
        ));
    }
    if let Some(page) = task.page
        && s.library.nodes.contains_key(&page)
    {
        let title = super::library::title_of(&s.library, page);
        d = d.child(prop_row(
            t,
            tr("Project"),
            div()
                .id("detail-page")
                .flex()
                .items_center()
                .gap(px(6.))
                .cursor_pointer()
                .text_color(t.accent_text)
                .hover(|d| d.underline())
                .child(icon("file", 13., t.accent_text))
                .child(title)
                // Remark of 13:54: its file number too.
                .children(project_no(s, page, t))
                .on_click(cx.listener(move |this, _, window, cx| this.open_page(page, window, cx)))
                .test_support(),
        ));
    }
    task_extra_rows(s, task, d, t, cx)
}

/// Under a task's lines: its activity on the project, who added it.
fn task_extra_rows(
    s: &Session,
    task: &Task,
    mut d: Div,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> Div {
    // Lot 70 (mockup 70f): its activity and what it counts on the project (Billing's members).
    let minutes = task
        .duration
        .map(i64::from)
        .unwrap_or_else(|| (task.span() + 1) * crate::billing::settings(s).minutes_a_day());
    if let Some(rows) = super::bill_projects::work_rows(
        s,
        task.page,
        task.activity.as_deref(),
        task.uncounted,
        Some(task.id),
        None,
        minutes,
        t,
        cx,
    ) {
        d = d.child(rows);
    }
    if let Some(a) = task.author {
        d = d.child(prop_row(
            t,
            tr("Added by"),
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .child(tiny_face(s, t, &Person::Member(a)))
                .child(person_name(s, &Person::Member(a)))
                .child(
                    div()
                        .text_color(t.text_faint)
                        .child(format!("· {}", short_date(task.created.div_euclid(86_400)))),
                ),
        ));
    }
    d
}

/// Mockup 81c-A: an event's lines on its card: When, Calendar, People, Where, Repeat.
#[allow(clippy::too_many_arguments)]
fn event_lines(
    s: &Session,
    e: &Event,
    when: &str,
    place: &Entity<InputState>,
    t: &Tokens,
    window: &Window,
    cx: &mut Context<CleisApp>,
) -> Div {
    let cal = match target_of(s, Some(e.id), None) {
        Some(to) => move_targets(s, t, true)
            .into_iter()
            .find(|(x, ..)| *x == to)
            .map(|(_, name, _, c)| (name, c)),
        None => None,
    };
    let mut people = div().flex().flex_wrap().gap(px(6.));
    for p in &e.people {
        people = people.child(pill(s, t, p, None, cx));
    }
    if e.people.is_empty() {
        people = people.child(div().text_color(t.text_faint).child(tr("No one")));
    }
    div()
        .py(px(8.))
        .flex()
        .flex_col()
        .border_b_1()
        .border_color(t.line)
        .child(line_row(
            s,
            t,
            Line::When,
            tr("When"),
            when.to_owned(),
            window,
            cx,
        ))
        .child(line_row(
            s,
            t,
            Line::Calendar,
            tr("Calendar"),
            match cal {
                Some((name, c)) => div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .when_some(c, |d, c| d.child(crate::ui::colour_mark(c)))
                    .child(name),
                None => div().text_color(t.text_faint).child(tr("My calendar")),
            },
            window,
            cx,
        ))
        .child(line_row(
            s,
            t,
            Line::People,
            tr("People"),
            people,
            window,
            cx,
        ))
        // The place: typed in place, as the title.
        .child(
            div()
                .mx(px(6.))
                .min_h(px(34.))
                .px(px(9.))
                .flex()
                .items_center()
                .gap(px(10.))
                .child(
                    div()
                        .w(px(96.))
                        .flex_none()
                        .text_size(TEXT_SM)
                        .text_color(t.text_muted)
                        .child(tr("Where")),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(TEXT_SM)
                        .child(crate::ui::in_place(
                            "detail-place",
                            t,
                            Input::new(place).id("detail-place").text_size(TEXT_SM),
                        )),
                ),
        )
        .child(line_row(
            s,
            t,
            Line::Repeat,
            tr("Repeat"),
            repeat_value(t, e.repeat),
            window,
            cx,
        ))
}

/// A task's day, time and length, as one line.
fn task_when(task: &Task) -> String {
    let mut when = vec![];
    match (task.day, task.end_day) {
        (Some(a), Some(b)) if b > a => when.push(format!("{} → {}", short_date(a), short_date(b))),
        (Some(a), _) => when.push(short_date(a)),
        _ => when.push(tr("No date").to_owned()),
    }
    when.push(
        task.time
            .map(work::clock)
            .unwrap_or_else(|| tr("Anytime").to_owned()),
    );
    if let Some(du) = task.duration {
        when.push(work::duration(du));
    }
    when.join(" · ")
}

fn repeat_value(t: &Tokens, r: Repeat) -> Div {
    if r == Repeat::Never {
        div().text_color(t.text_faint).child(tr("Never"))
    } else {
        div().child(tr_dynamic_label(r.label()))
    }
}

/// A name typed for someone who is not a member (D-184), as on the card.
fn named_face(t: &Tokens, n: &str) -> Div {
    div()
        .h(px(26.))
        .pl(px(4.))
        .pr(px(10.))
        .flex()
        .items_center()
        .gap(px(6.))
        .rounded_full()
        .bg(t.surface_active)
        .child(avatar(t, &crate::org::initials(n), 18.))
        .child(n.to_owned())
}

/// A project's file number beside its name (remark of 13:54), when it has one.
fn project_no(s: &Session, page: cleis_core::PageId, t: &Tokens) -> Option<Div> {
    let n = s.library.nodes.get(&page)?;
    let no = super::page_blocks::number_of(&s.library, n);
    (!no.is_empty()).then(|| div().text_color(t.text_faint).child(no))
}

/// Remark of 15/12/2026, 13:54: the pen at the card's top right unfolds its lines to edit
/// (mockup 81c-A); ✓ saves what is open and folds it back to the condensed card.
fn edit_toggle(s: &Session, d: Detail, t: &Tokens, cx: &mut Context<CleisApp>) -> AnyElement {
    let on = s.agenda.card_editing == Some(d);
    icon_button(
        if on {
            "detail-edit-done"
        } else {
            "detail-edit"
        },
        t,
        if on { "check" } else { "pen" },
        true,
    )
    .when(on, |b| b.bg(t.accent_soft))
    .tooltip(tip(tr(if on { "Done" } else { "Edit" })))
    .on_click(cx.listener(move |this, _, window, cx| {
        cx.stop_propagation();
        if on {
            this.commit_line(Some(window), cx);
            this.commit_detail_text(cx);
            if let Some(s) = this.session() {
                s.agenda.card_editing = None;
            }
        } else if let Some(s) = this.session() {
            s.agenda.card_editing = Some(d);
        }
        cx.notify();
    }))
    .test_support()
    .into_any_element()
}

/// Mockup 81c-A: the card's title typed in place (the dashed line of 80b).
fn detail_title(t: &Tokens, title: &Entity<InputState>) -> Div {
    div()
        .ml(px(-8.))
        .text_size(TEXT_LG)
        .font_weight(W_STRONG)
        .child(crate::ui::in_place(
            "detail-title",
            t,
            Input::new(title).id("detail-title").text_size(TEXT_LG),
        ))
}

/// Mockup 81c-A: the card's notes typed in place.
fn detail_notes(t: &Tokens, notes: &Entity<TextareaState>) -> Div {
    div()
        .mt(px(8.))
        .p(px(14.))
        .border_t_1()
        .border_color(t.line)
        .flex()
        .flex_col()
        .gap(px(6.))
        .child(
            div()
                .text_size(TEXT_XS)
                .font_weight(W_MEDIUM)
                .text_color(t.text_muted)
                .child(tr("Notes")),
        )
        .child(
            div()
                .id("detail-notes-box")
                .ml(px(-10.))
                .rounded(RADIUS_MD)
                .border_1()
                .border_color(gpui_kit::Hsla::transparent_black())
                .hover(|d| d.border_color(t.focus))
                .child(
                    gpui_kit::component::input::Textarea::new(notes)
                        .appearance(false)
                        .text_size(TEXT_SM),
                )
                .test_support(),
        )
}

/// Mockup 81c-A: a line of the opened card: grey under the pointer with its pen, outlined in
/// the accent while open, the form's own control under it then.
#[allow(clippy::too_many_arguments)]
fn line_row(
    s: &Session,
    t: &Tokens,
    line: Line,
    label: &str,
    value: impl IntoElement,
    window: &Window,
    cx: &mut Context<CleisApp>,
) -> Div {
    let key = format!("{line:?}").to_lowercase();
    let group: SharedString = format!("line-{key}").into();
    let open = s
        .agenda
        .form
        .as_ref()
        .is_some_and(|f| f.inline == Some(line))
        || (line == Line::Calendar && s.agenda.cal_line_menu);
    let row = div()
        .id(SharedString::from(format!("line-{key}")))
        .group(group.clone())
        .min_h(px(34.))
        .px(px(8.))
        .flex()
        .items_center()
        .gap(px(10.))
        .rounded(px(7.))
        .border_1()
        .border_color(if open {
            t.focus
        } else {
            gpui_kit::Hsla::transparent_black()
        })
        .when(open, |d| d.bg(t.accent_soft))
        .when(!open, |d| d.hover(|d| d.bg(t.surface_hover)))
        .cursor_pointer()
        .child(
            div()
                .w(px(96.))
                .flex_none()
                .text_size(TEXT_SM)
                .text_color(t.text_muted)
                .child(label.to_owned()),
        )
        .child(div().flex_1().min_w_0().text_size(TEXT_SM).child(value))
        .child(
            div()
                .flex_none()
                .when(!open, |d| d.invisible().group_hover(group, |d| d.visible()))
                .child(icon("pen", 13., t.text_faint)),
        )
        .on_click(cx.listener(move |this, _, window, cx| {
            cx.stop_propagation();
            this.open_line(line, window, cx)
        }))
        .test_support();
    let under: Option<AnyElement> = match line {
        Line::Calendar if open => Some(calendar_line_menu(s, t, cx).into_any_element()),
        _ if open => form_dialog(s, t, window, true, cx),
        _ => None,
    };
    div()
        .mx(px(6.))
        .flex()
        .flex_col()
        .child(row)
        .when_some(under, |d, el| {
            d.child(div().pl(px(114.)).pr(px(8.)).py(px(6.)).child(el))
        })
}

/// Mockup 81c-A: the calendar line's choices (those of right-click › Calendar, D-215).
fn calendar_line_menu(s: &Session, t: &Tokens, cx: &mut Context<CleisApp>) -> Div {
    let (e, k) = match s.agenda.detail {
        Some(Detail::Event(id)) => (Some(id), None),
        Some(Detail::Task(id)) => (None, Some(id)),
        None => (None, None),
    };
    let now = target_of(s, e, k);
    let mut m = menu_box(t).relative().w(px(260.));
    for (to, name, _, colour) in move_targets(s, t, e.is_some()) {
        let on = now.as_ref() == Some(&to);
        let id = format!("line-cal-{}", to.key());
        m = m.child(
            menu_item(id, t, on.then_some("check"), name, false)
                .when(!on, |d| d.pl(px(30.)))
                .when_some(colour, |d, c| d.child(crate::ui::colour_mark(c)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.line_calendar(to.clone(), cx)
                }))
                .test_support(),
        );
    }
    m
}

fn tr_dynamic_label(s: &str) -> String {
    crate::i18n::tr_dynamic(s)
}

/// An event shown on the right (mockup Cal-Meeting): when, who and their answers, notes.
fn event_detail(
    s: &Session,
    e: &Event,
    t: &Tokens,
    window: &Window,
    cx: &mut Context<CleisApp>,
) -> impl IntoElement {
    let id = e.id;
    // Mockup 81c-A: edited in place, unless its account's calendar cannot be written to.
    let writable = !super::outside::cal_of(s, e).is_some_and(|c| !c.writable());
    let boxes = s.agenda.detail_boxes.as_ref().filter(|b| {
        writable && b.of == Detail::Event(id) && s.agenda.card_editing == Some(Detail::Event(id))
    });
    let edit_button = writable.then(|| edit_toggle(s, Detail::Event(id), t, cx));
    let mut when = if e.end_day > e.day {
        format!("{} → {}", short_date(e.day), short_date(e.end_day))
    } else {
        short_date(e.day)
    };
    match (e.start, e.end) {
        (Some(a), Some(b)) => when.push_str(&format!(" · {} – {}", work::clock(a), work::clock(b))),
        (Some(a), None) => when.push_str(&format!(" · {}", work::clock(a))),
        _ => when.push_str(&format!(" · {}", tr("All day"))),
    }
    let mut people = div().flex().flex_col();
    let mut all: Vec<Person> = vec![];
    if let Some(a) = e.author {
        all.push(Person::Member(a));
    }
    for p in &e.people {
        if !all.contains(p) {
            all.push(*p);
        }
    }
    let (mut yes, mut waiting) = (0, 0);
    for p in &all {
        let answer: (String, Option<gpui_kit::Hsla>) = match p {
            Person::Member(m) if Some(*m) == e.author => (tr("Organiser").into(), None),
            Person::Member(m) if e.invite => match super::agenda_org::reply_of(s, id, *m) {
                Some(r) => match r.answer {
                    work::Answer::Yes => {
                        yes += 1;
                        (tr("Yes").into(), None)
                    }
                    work::Answer::No => (tr("No").into(), Some(t.danger_text)),
                    work::Answer::Maybe => (tr("Maybe").into(), Some(t.warning_text)),
                    work::Answer::Other => (tr("Other time").into(), Some(t.warning_text)),
                },
                None => {
                    waiting += 1;
                    (tr("Waiting").into(), Some(t.warning_text))
                }
            },
            Person::Member(_) => (String::new(), None),
            Person::Contact(_) => (tr("contact").into(), None),
        };
        people = people.child(
            div()
                .h(px(34.))
                .px(px(14.))
                .flex()
                .items_center()
                .gap(px(10.))
                .child(tiny_face(s, t, p))
                .child(div().flex_1().truncate().child(person_name(s, p)))
                .child(
                    div()
                        .text_size(TEXT_SM)
                        .text_color(answer.1.unwrap_or(t.text_muted))
                        .child(answer.0),
                ),
        );
    }
    let summary = if e.invite {
        crate::trf!("{} yes · {} waiting", yes, waiting)
    } else {
        String::new()
    };
    div()
        .id("event-detail")
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .overflow_y_scroll()
        .child(
            div()
                .p(px(14.))
                .flex()
                .items_start()
                .gap(px(10.))
                .border_b_1()
                .border_color(t.line)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .child(match boxes {
                            Some(b) => detail_title(t, &b.title),
                            None => div()
                                .text_size(TEXT_LG)
                                .font_weight(W_STRONG)
                                .child(e.title.clone()),
                        })
                        .when(boxes.is_none(), |d| {
                            d.child(
                                div()
                                    .text_size(TEXT_SM)
                                    .text_color(t.text_muted)
                                    .child(when.clone()),
                            )
                        }),
                )
                .children(edit_button)
                .child(
                    icon_button("detail-close", t, "x", true)
                        .tooltip(tip(tr("Close")))
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(s) = this.session() {
                                s.agenda.detail = None;
                            }
                            cx.notify();
                        }))
                        .test_support(),
                ),
        )
        // Mockup 81c-A: its lines, each edited in place.
        .when_some(boxes, |d, b| {
            d.child(event_lines(s, e, &when, &b.place, t, window, cx))
        })
        // Outlook or a link (D-163): Join, where it comes from, my answer.
        .children(super::outside::detail_rows(s, e, t, cx))
        // Its project (D-156): opens its page.
        .when_some(
            e.page.filter(|p| s.library.nodes.contains_key(p)),
            |d, page| {
                d.child(
                    div()
                        .px(px(14.))
                        .py(px(8.))
                        .border_b_1()
                        .border_color(t.line)
                        .child(prop_row(
                            t,
                            tr("Project"),
                            div()
                                .id("detail-page")
                                .flex()
                                .items_center()
                                .gap(px(6.))
                                .cursor_pointer()
                                .text_color(t.accent_text)
                                .hover(|d| d.underline())
                                .child(icon("file", 13., t.accent_text))
                                .child(super::library::title_of(&s.library, page))
                                .children(project_no(s, page, t))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.open_page(page, window, cx)
                                }))
                                .test_support(),
                        )),
                )
            },
        )
        // Lot 70 (mockup 70f): its activity and what it counts on the project.
        .children(
            super::bill_projects::work_rows(
                s,
                e.page,
                e.activity.as_deref(),
                e.uncounted,
                None,
                Some(e.id),
                i64::from(e.minutes().unwrap_or(0)),
                t,
                cx,
            )
            .map(|d| d.py(px(8.)).border_b_1().border_color(t.line)),
        )
        .when(!all.is_empty(), |d| {
            d.child(
                div()
                    .h(px(34.))
                    .px(px(14.))
                    .flex()
                    .items_center()
                    .text_size(TEXT_XS)
                    .font_weight(W_MEDIUM)
                    .text_color(t.text_muted)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(crate::trf!("People · {}", all.len())),
                    )
                    .child(summary),
            )
            .child(people.pb(px(8.)).border_b_1().border_color(t.line))
        })
        .when_some(boxes, |d, b| {
            d.child(detail_notes(t, &b.notes).mt_0().border_t_0().border_b_1())
        })
        .when(boxes.is_none() && !e.notes.trim().is_empty(), |d| {
            d.child(
                div()
                    .p(px(14.))
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .border_b_1()
                    .border_color(t.line)
                    .child(
                        div()
                            .text_size(TEXT_XS)
                            .font_weight(W_MEDIUM)
                            .text_color(t.text_muted)
                            .child(tr("Notes")),
                    )
                    .child(div().text_size(TEXT_SM).child(e.notes.clone())),
            )
        })
        .child(
            div()
                .p(px(14.))
                .flex()
                .flex_col()
                .gap(px(6.))
                .text_size(TEXT_SM)
                .text_color(t.text_muted)
                .when(boxes.is_none() && e.repeat != Repeat::Never, |d| {
                    d.child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(icon("repeat", 13., t.text_faint))
                            .child(tr_dynamic_label(e.repeat.label())),
                    )
                })
                .when_some(e.reminder, |d, m| {
                    d.child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(icon("bell", 13., t.text_faint))
                            .child(crate::trf!("{} before", work::duration(u32::from(m)))),
                    )
                })
                .when(e.private, |d| {
                    d.child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(icon("lock", 13., t.text_faint))
                            .child(tr("Private")),
                    )
                }),
        )
}

/// The panel of the event or task clicked, in place of the panel on the right.
/// The card shown: its box, without any entrance (the caller animates it).
fn detail_box(s: &Session, t: &Tokens, window: &Window, cx: &mut Context<CleisApp>) -> Option<Div> {
    let body: AnyElement = match s.agenda.detail? {
        Detail::Event(id) => {
            let e = s.agenda.events.iter().find(|e| e.id == id)?;
            event_detail(s, e, t, window, cx).into_any_element()
        }
        Detail::Task(id) => {
            let k = s.agenda.tasks.iter().find(|k| k.id == id)?;
            task_detail(s, k, true, t, window, cx).into_any_element()
        }
    };
    Some(
        div().h_full().flex_none().child(
            div()
                .id("work-detail")
                .w(px(DETAIL_W))
                .flex_none()
                .h_full()
                // Mockup 81c-A: a click in the card does not save its line (the page's own
                // listener, called after this one, reads it).
                .on_mouse_down(
                    gpui_kit::MouseButton::Left,
                    cx.listener(|this, _, _, _| {
                        if let Some(s) = this.session() {
                            s.agenda.down_in_detail = true;
                        }
                    }),
                )
                .map(|d| crate::ui::side_bg(d, "work-detail", s, t))
                .border_l_1()
                .border_color(t.line)
                .flex()
                .flex_col()
                .child(body)
                .test_support(),
        ),
    )
}

/// The card shown when the right panel is hidden: it slides in.
fn detail_panel(
    s: &Session,
    t: &Tokens,
    window: &Window,
    cx: &mut Context<CleisApp>,
) -> Option<AnyElement> {
    let key = match s.agenda.detail? {
        Detail::Event(id) => format!("detail-{id}"),
        Detail::Task(id) => format!("detail-{id}"),
    };
    Some(crate::ui::panel_in(key, detail_box(s, t, window, cx)?).into_any_element())
}

// ---------- right panel ----------

fn panel(s: &Session, t: &Tokens, window: &Window, cx: &mut Context<CleisApp>) -> impl IntoElement {
    let now = today();
    let ui = &s.agenda;
    let mins = now_minutes();
    // The next event today: the first not yet finished.
    let next = ui
        .events
        .iter()
        .filter(|e| e.on(now) && e.start.is_some())
        .filter(|e| super::agenda_org::shows_event(s, e, &[]))
        .filter(|e| e.end.or(e.start).is_some_and(|x| x >= mins))
        .min_by_key(|e| e.start);
    let reminders = marks(s, now, now + 7);
    let open = s
        .agenda
        .task
        .and_then(|id| s.agenda.tasks.iter().find(|x| x.id == id));
    let p = &s.prefs.calendar;
    let opts = [
        ("tasks-span-day", "Day", "day"),
        ("tasks-span-week", "Week", "week"),
        ("tasks-span-month", "Month", "month"),
    ];
    let spans = crate::ui::slide_seg(
        "tasks-span",
        t,
        opts.iter()
            .position(|(_, _, k)| *k == p.tasks_span)
            .unwrap_or(0),
        opts.into_iter()
            .map(|(id, label, key)| {
                crate::ui::seg_option(id, t, p.tasks_span == key)
                    .flex_1()
                    .justify_center()
                    .child(tr(label))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.calendar_prefs_with(move |p| p.tasks_span = key.into(), cx)
                    }))
                    .test_support()
                    .into_any_element()
            })
            .collect(),
    );
    let left_to_do: usize = task_groups(s)
        .iter()
        .map(|(_, v, _)| v.iter().filter(|k| k.done.is_none()).count())
        .sum();
    let mut rem = div().flex().flex_col().gap(px(2.));
    // Two rows of a table with the same title on the same day: one line, counted (D-183: two
    // lines alike); a click opens the table then.
    let mut lines: Vec<(&Mark, usize)> = vec![];
    for r in &reminders {
        match lines.iter_mut().find(|(x, _)| {
            x.kind == r.kind && x.day == r.day && x.title == r.title && x.table == r.table
        }) {
            Some((_, n)) => *n += 1,
            None => lines.push((r, 1)),
        }
    }
    for (r, count) in lines.into_iter().take(6) {
        let colour = from_cleis(t);
        let text = if r.day == now {
            match r.kind {
                MarkKind::Renewal => match &r.price {
                    Some(p) => crate::trf!(
                        "{} renews today · {}",
                        r.title,
                        crate::format::money(p, true)
                    ),
                    None => crate::trf!("{} renews today", r.title),
                },
                MarkKind::Birthday => crate::trf!("{}'s birthday today", r.title),
                MarkKind::Row => crate::trf!("{} today", r.title),
            }
        } else {
            format!("{} · {}", mark_text(r), short_date(r.day))
        };
        let text = if count > 1 {
            format!("{text} · ×{count}")
        } else {
            text
        };
        let (entry, contact, page) = (
            r.entry,
            r.contact,
            if count > 1 {
                r.table.or(r.page)
            } else {
                r.page
            },
        );
        rem = rem.child(
            div()
                .id(SharedString::from(format!(
                    "rem-{}-{}",
                    r.day,
                    r.entry
                        .map(|e| e.to_string())
                        .or(r.contact.map(|c| c.to_string()))
                        .unwrap_or_default()
                )))
                .h(px(24.))
                .px(px(4.))
                .flex()
                .items_center()
                .gap(px(8.))
                .rounded(RADIUS_SM)
                .cursor_pointer()
                .hover(|d| d.bg(t.surface_hover))
                .text_size(TEXT_SM)
                .text_color(t.text_muted)
                .child(icon(mark_icon(r.kind), 13., colour))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .text_ellipsis()
                        .whitespace_nowrap()
                        .child(text),
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.open_mark(entry, contact, page, window, cx)
                }))
                .test_support(),
        );
    }
    let column = div()
        .w(px(panel_w(s)))
        .flex_none()
        .h_full()
        .flex()
        .flex_col()
        .child(
            div()
                .p(px(14.))
                .flex()
                .flex_col()
                .child(
                    div()
                        .text_size(TEXT_XS)
                        .text_color(t.text_muted)
                        .child(tr("Today")),
                )
                .child(
                    div()
                        .text_size(TEXT_LG)
                        .font_weight(W_STRONG)
                        .child(long_date(now)),
                ),
        )
        .when_some(next, |dv, e| {
            let id = e.id;
            let start = e.start.unwrap_or(0);
            let soon = i32::from(start) - i32::from(mins);
            let lead = if soon > 0 && soon < 120 {
                crate::trf!("Next · in {} min", soon)
            } else if soon <= 0 {
                tr("Now").to_owned()
            } else {
                tr("Next").to_owned()
            };
            let span = match e.end {
                Some(end) => format!("{} – {}", work::clock(start), work::clock(end)),
                None => work::clock(start),
            };
            dv.child(
                div()
                    .id("next-event")
                    .mx(px(10.))
                    .mb(px(10.))
                    .p(px(12.))
                    .rounded(RADIUS_LG)
                    .bg(t.surface_raised)
                    .border_1()
                    .border_color(t.line)
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .cursor_pointer()
                    .hover(|d| d.border_color(t.line_strong))
                    .child(
                        div()
                            .flex()
                            .text_size(TEXT_XS)
                            .text_color(t.text_muted)
                            .child(div().flex_1().child(lead))
                            .child(span),
                    )
                    .child(div().font_weight(W_STRONG).child(e.title.clone()))
                    .when(!e.people.is_empty(), |d| {
                        let names: Vec<String> =
                            e.people.iter().map(|p| person_name(s, p)).collect();
                        d.child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.))
                                .text_size(TEXT_SM)
                                .text_color(t.text_muted)
                                .child(faces(s, t, &e.people))
                                .child(
                                    div()
                                        .overflow_hidden()
                                        .text_ellipsis()
                                        .whitespace_nowrap()
                                        .child(names.join(", ")),
                                ),
                        )
                    })
                    .on_mouse_down(
                        gpui_kit::MouseButton::Right,
                        super::ctx::on_right(super::ctx::CtxTarget::Work(Some(id), None), cx),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| this.show_work(Some(id), None, cx)))
                    .test_support(),
            )
        })
        // My Tasks (30/11/2026): its span, its list grouped; a task clicked opens beside it.
        // Its title, then the span on a line of its own: it never runs out of the panel (the
        // French words are longer; small screens, 30/11/2026).
        .child(
            div()
                .id("panel-my-tasks")
                .flex()
                .flex_col()
                .gap(px(8.))
                .px(px(14.))
                .py(px(10.))
                .border_t_1()
                .border_color(t.line)
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .text_size(TEXT_LG)
                        .font_weight(W_STRONG)
                        .child(tr("My Tasks"))
                        .when(left_to_do > 0, |d| {
                            d.child(
                                div()
                                    .px(px(6.))
                                    .h(px(18.))
                                    .flex()
                                    .items_center()
                                    .rounded_full()
                                    .bg(t.surface_active)
                                    .text_size(TEXT_XS)
                                    .text_color(t.text_muted)
                                    .child(left_to_do.to_string()),
                            )
                        }),
                )
                .child(spans.w_full())
                .test_support(),
        )
        .child(
            div()
                .flex_1()
                .min_h_0()
                .flex()
                .flex_col()
                .border_t_1()
                .border_color(t.line)
                .child(my_tasks(s, t, cx)),
        )
        // 02/12/2026: Reminders folds as From Cleis does (open until folded; a thin line then).
        .when(!reminders.is_empty(), |d| {
            let folded = s.prefs.folded_sections.contains("cal-sec-reminders");
            d.child(
                div()
                    .px(px(6.))
                    .py(px(if folded { 3. } else { 6. }))
                    .border_t_1()
                    .border_color(t.line)
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(
                        crate::ui::panel_head(
                            "cal-sec-reminders",
                            "cal-sec-reminders",
                            "Reminders",
                            !folded,
                            t,
                            cx,
                        )
                        .child(icon("bell", 13., t.text_faint))
                        .test_support(),
                    )
                    .children(crate::ui::fold_section(
                        s,
                        "cal-sec-reminders",
                        folded,
                        div().px(px(4.)).child(rem),
                    )),
            )
        });
    div()
        .id("cal-panel-box")
        .h_full()
        .flex()
        .map(|d| crate::ui::side_bg(d, "cal-panel", s, t))
        .border_l_1()
        .border_color(t.line)
        .child(column)
        .when_some(open, |d, task| {
            d.child(
                div()
                    .w(px(DETAIL_W))
                    .flex_none()
                    .h_full()
                    .flex()
                    .flex_col()
                    .border_l_1()
                    .border_color(t.line)
                    // D-184: a click anywhere else (the days, the list) closes it.
                    .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                        if let Some(s) = this.session()
                            && s.agenda.form.is_none()
                            && s.ctx.is_none()
                            && s.agenda.task.is_some()
                        {
                            s.agenda.task = None;
                            s.agenda.subtask = None;
                            cx.notify();
                        }
                    }))
                    .child(task_detail(s, task, false, t, window, cx)),
            )
        })
        .test_support()
}

// ---------- "+ New ▾" ----------

/// The top bar's split button on the Calendar tab (D-142): the whole button opens the menu.
pub fn new_button(s: &Session, t: &Tokens, cx: &mut Context<CleisApp>) -> impl IntoElement {
    let open = s.agenda.new_menu;
    let sep = t.primary_ink.opacity(0.35);
    div()
        .relative()
        .child(
            button("new-work", t, BtnKind::Primary, false)
                .no_drag()
                .occlude()
                // Mockup 66a: grey until a calendar exists to write in.
                .when(!can_write(s, FormKind::Event), |d| {
                    d.opacity(0.45)
                        .tooltip(tip(tr("Create a local calendar or connect one first")))
                })
                .pl(px(10.))
                .pr(px(8.))
                .gap(px(7.))
                .child(icon("plus", 14., t.primary_ink))
                .child(tr("New"))
                .child(div().w(px(1.)).h(px(16.)).bg(sep))
                // Mockup 59e: the arrow chooses Event or Task; the rest makes what was made
                // last.
                .child(
                    div()
                        .id("new-work-arrow")
                        .h_full()
                        .flex()
                        .items_center()
                        .child(icon("chevron", 14., t.primary_ink))
                        .on_click(cx.listener(|this, _, _, cx| {
                            cx.stop_propagation();
                            if let Some(s) = this.session() {
                                s.agenda.new_menu = !s.agenda.new_menu;
                            }
                            cx.notify();
                        }))
                        .test_support(),
                )
                .on_click(cx.listener(|this, _, window, cx| {
                    let kind = this.last_kind();
                    this.open_new_on(kind, None, window, cx)
                }))
                .test_support(),
        )
        .when(open, |d| {
            let item = |id: &'static str,
                        ico: &'static str,
                        label: &'static str,
                        key: &'static str,
                        kind: FormKind,
                        cx: &mut Context<CleisApp>| {
                menu_item(id, t, Some(ico), tr(label), false)
                    .child(div().flex_1())
                    .child(div().text_size(TEXT_XS).text_color(t.text_faint).child(key))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.open_new_on(kind, None, window, cx)
                    }))
                    .test_support()
            };
            d.child(popup_below(
                menu_in(
                    "new-work-menu",
                    menu_box(t)
                        .relative()
                        .min_w(px(0.))
                        .w(px(132.))
                        .child(item(
                            "new-event",
                            "calendar",
                            "Event",
                            "E",
                            FormKind::Event,
                            cx,
                        ))
                        .child(item(
                            "new-task",
                            "checkbox",
                            "Task",
                            "T",
                            FormKind::Task,
                            cx,
                        )),
                ),
                CONTROL_MD,
            ))
        })
}

// ---------- the form ----------

fn form_row(t: &Tokens, label: &str, control: impl IntoElement) -> Div {
    div()
        .flex()
        .items_center()
        .min_h(px(32.))
        .child(
            div()
                .w(px(LABEL_W))
                .flex_none()
                .text_color(t.text_muted)
                .child(crate::i18n::tr_owned(label)),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(6.))
                .child(control),
        )
}

/// A person in the form or the task: avatar, first name, and × to take them off.
fn pill(
    s: &Session,
    t: &Tokens,
    p: &Person,
    remove: Option<usize>,
    cx: &mut Context<CleisApp>,
) -> impl IntoElement {
    let name = person_name(s, p);
    let first = name.split_whitespace().next().unwrap_or(&name).to_owned();
    let group = SharedString::from(format!("pill-{p:?}"));
    div()
        .id(SharedString::from(format!("pill-{}", first)))
        .group(group.clone())
        .h(px(26.))
        .pl(px(4.))
        .pr(px(10.))
        .flex()
        .items_center()
        .gap(px(6.))
        .rounded_full()
        .bg(t.surface_active)
        .child(person_avatar(s, t, p, 18.))
        .child(first)
        .tooltip(tip(name))
        .when_some(remove, |d, i| {
            d.pr(px(4.)).child(
                div()
                    .id(SharedString::from(format!("pill-x-{i}")))
                    .size(px(16.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .cursor_pointer()
                    .hover(|d| d.bg(t.surface_hover))
                    .child(icon("x", 10., t.text_muted))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(f) = this.session().and_then(|s| s.agenda.form.as_mut())
                            && i < f.people.len()
                        {
                            f.people.remove(i);
                        }
                        cx.notify();
                    }))
                    .test_support(),
            )
        })
}

/// A name typed in a task's people (D-184): its initials, the name, a cross.
fn named_pill(t: &Tokens, name: &str, i: usize, cx: &mut Context<CleisApp>) -> impl IntoElement {
    div()
        .id(SharedString::from(format!("pill-named-{i}")))
        .h(px(26.))
        .pl(px(4.))
        .pr(px(4.))
        .flex()
        .items_center()
        .gap(px(6.))
        .rounded_full()
        .bg(t.surface_active)
        .child(avatar(t, &crate::org::initials(name), 18.))
        .child(name.to_owned())
        .child(
            div()
                .id(SharedString::from(format!("pill-named-x-{i}")))
                .size(px(16.))
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .cursor_pointer()
                .hover(|d| d.bg(t.surface_hover))
                .child(icon("x", 10., t.text_muted))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(f) = this.session().and_then(|s| s.agenda.form.as_mut())
                        && i < f.named.len()
                    {
                        f.named.remove(i);
                    }
                    cx.notify();
                }))
                .test_support(),
        )
}

/// Who can be added: the organizations' members (not oneself) and the contacts, matching the
/// search.
fn candidates(
    s: &Session,
    query: &str,
    taken: &[Person],
    contacts: bool,
) -> Vec<(Person, String, String)> {
    let q = cleis_core::text::fold(query.trim());
    let mut out = vec![];
    let mut seen = std::collections::BTreeSet::new();
    // D-184: oneself first (a task of one's own shows one's face), then the others.
    if let Some(me) = s.org.as_ref().and_then(|o| o.me())
        && seen.insert(me.id)
    {
        out.push((
            Person::Member(me.id),
            crate::trf!("{} (you)", me.name),
            me.email.clone(),
        ));
    }
    for o in s.all_orgs() {
        let Some(st) = o.state.as_ref() else { continue };
        for m in &st.members {
            if m.revoked || m.id == st.me.id || !seen.insert(m.id) {
                continue;
            }
            out.push((Person::Member(m.id), m.name.clone(), m.email.clone()));
        }
    }
    // A task is for members (and names typed); an event may invite contacts.
    let contacts: &[cleis_core::Contact] = if contacts { &s.contacts } else { &[] };
    for c in contacts {
        let mail = c
            .emails
            .first()
            .map(|e| e.value.clone())
            .unwrap_or_default();
        out.push((Person::Contact(c.id), c.display_name(), mail));
    }
    out.retain(|(p, name, mail)| {
        !taken.contains(p)
            && (q.is_empty()
                || cleis_core::text::fold(name).contains(&q)
                || cleis_core::text::fold(mail).contains(&q))
    });
    out.truncate(8);
    out
}

pub fn form_dialog(
    s: &Session,
    t: &Tokens,
    window: &Window,
    inline: bool,
    cx: &mut Context<CleisApp>,
) -> Option<AnyElement> {
    let f = s.agenda.form.as_ref()?;
    // Mockup 81c-A: opened from a line of the card, only that line's control is drawn, there.
    if f.inline.is_some() != inline {
        return None;
    }
    let event = f.kind == FormKind::Event;
    let editing = f.editing();
    // 03/12/2026: an event or a task already made changes into the other (saved as the other,
    // the first erased); not an event of an Outlook or Google calendar, which stays theirs.
    let locked = editing && f.outside.is_some() && f.event.is_some();
    let kind_seg = SegBox::new("form-kind")
        .opt(
            seg_button("form-event", t, "Event", event)
                .when(locked && !event, |d| d.opacity(0.4).cursor_default())
                .on_click(cx.listener(move |this, _, _, cx| {
                    if !locked {
                        this.form_kind(FormKind::Event, cx)
                    }
                }))
                .test_support(),
            event,
        )
        .opt(
            seg_button("form-task", t, "Task", !event)
                .when(locked && event, |d| d.opacity(0.4).cursor_default())
                .on_click(cx.listener(move |this, _, _, cx| {
                    if !locked {
                        this.form_kind(FormKind::Task, cx)
                    }
                }))
                .test_support(),
            !event,
        )
        .build(t);
    // D-203: where it is written comes from what the calendar shows (no choice in the form).
    // Members among its people take it to their organization's calendar (D-149): shown so.
    let member_org = f.people.iter().find_map(|p| match p {
        Person::Member(id) => s
            .all_orgs()
            .find(|o| {
                o.state
                    .as_ref()
                    .is_some_and(|st| st.members.iter().any(|m| m.id == *id))
            })
            .map(|o| o.m.key()),
        Person::Contact(_) => None,
    });
    let goes_org = f.cal.clone().or(member_org);
    let date_label = match (f.day, f.until) {
        (Some(d), Some(e)) if e > d && !event => format!("{} → {}", short_date(d), short_date(e)),
        (Some(d), _) => short_date(d),
        _ => tr("No date").to_owned(),
    };
    let cal_open = s
        .calendar
        .as_ref()
        .is_some_and(|c| c.target == super::calendar::CalTarget::Work);
    let date_button = div()
        .relative()
        .child(
            button("form-date", t, BtnKind::Default, false)
                .child(icon("calendar", 14., t.text_muted))
                .child(date_label)
                .on_click(cx.listener(|this, _, _, cx| {
                    cx.stop_propagation();
                    this.toggle_calendar(super::calendar::CalTarget::Work, cx)
                }))
                .test_support(),
        )
        .when_some(s.calendar.as_ref().filter(|_| cal_open), |d, c| {
            d.child(crate::ui::popup_below_left(
                crate::ui::drop_in(super::calendar::render(s, c, t, cx)),
                CONTROL_MD,
            ))
        });
    use super::spin::{SpinField, spin};
    let toggle_text = |id: &'static str, label: &'static str, on: bool| {
        div()
            .id(id)
            .h(CONTROL_MD)
            .px(px(10.))
            .flex()
            .items_center()
            .rounded(RADIUS_MD)
            .border_1()
            .border_color(if on { t.accent_text } else { t.line_strong })
            .when(on, |d| d.bg(t.accent_soft).text_color(t.accent_text))
            .when(!on, |d| {
                d.text_color(t.text_muted).hover(|d| d.text_color(t.text))
            })
            .cursor_pointer()
            .font_weight(W_MEDIUM)
            .child(tr(label))
    };
    // The time boxes after the day (mockup 81c-A: apart from it on a line of the card).
    let times = if event {
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(6.))
            .when(!f.all_day, |d| {
                d.child(spin(s, SpinField::Start, window, t, cx))
                    .child(div().text_color(t.text_faint).child("–"))
                    .child(spin(s, SpinField::End, window, t, cx))
            })
            .child(
                toggle_text("form-all-day", "All day", f.all_day)
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(f) = this.session().and_then(|s| s.agenda.form.as_mut()) {
                            f.all_day = !f.all_day;
                        }
                        cx.notify();
                    }))
                    .test_support(),
            )
    } else {
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(6.))
            .map(|d| match f.time {
                Some(_) => d.child(spin(s, SpinField::Time, window, t, cx)).child(
                    icon_button("form-time-clear", t, "x", true)
                        .tooltip(tip(tr("Anytime")))
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(f) = this.session().and_then(|s| s.agenda.form.as_mut()) {
                                f.time = None;
                            }
                            cx.notify();
                        }))
                        .test_support(),
                ),
                None => d.child(
                    toggle_text("form-time-set", "Anytime", false)
                        .tooltip(tip(tr("Set a time")))
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(f) = this.session().and_then(|s| s.agenda.form.as_mut()) {
                                f.time = Some(9 * 60);
                            }
                            cx.notify();
                        }))
                        .test_support(),
                ),
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .ml(px(6.))
                    .child(icon("clock", 14., t.text_muted))
                    .child(spin(s, SpinField::Duration, window, t, cx)),
            )
    };
    let when_line = f.inline == Some(Line::When);
    let (when, when_parts) = if when_line {
        (div(), Some((date_button, times)))
    } else {
        (
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(6.))
                .child(date_button)
                .child(times),
            None,
        )
    };
    let menu_open = f.menu;
    let repeat = div()
        .relative()
        .child(
            button("form-repeat", t, BtnKind::Default, false)
                .child(icon("repeat", 14., t.text_muted))
                .child(tr(if f.repeat == Repeat::Never {
                    "Never"
                } else {
                    f.repeat.label()
                }))
                .on_click(cx.listener(|this, _, _, cx| {
                    // The form's card closes its menus on a click: this one keeps its click.
                    cx.stop_propagation();
                    this.form_menu(FormMenu::Repeat, cx)
                }))
                .test_support(),
        )
        .when(menu_open == Some(FormMenu::Repeat), |d| {
            let mut m = menu_box(t).relative().w(px(200.));
            for r in Repeat::ALL {
                let on = f.repeat == r;
                m = m.child(
                    menu_item(
                        format!("repeat-{r:?}"),
                        t,
                        on.then_some("check"),
                        tr(r.label()),
                        false,
                    )
                    .when(!on, |d| d.pl(px(30.)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(f) = this.session().and_then(|s| s.agenda.form.as_mut()) {
                            f.repeat = r;
                            f.menu = None;
                        }
                        cx.notify();
                    }))
                    .test_support(),
                );
            }
            d.child(crate::ui::popup_below_left(
                menu_in("repeat-menu", m),
                CONTROL_MD,
            ))
        });
    // The project (D-156): the rows of the Library's project tables, searched by their names.
    let project = {
        let chosen = f.page.map(|p| super::library::title_of(&s.library, p));
        let chosen_no = f
            .page
            .and_then(|p| s.library.nodes.get(&p))
            .map(|n| super::page_blocks::number_of(&s.library, n))
            .unwrap_or_default();
        div()
            .relative()
            .child(
                button("form-project", t, BtnKind::Default, false)
                    .child(icon("table", 14., t.text_muted))
                    .child(match chosen {
                        Some(name) => name,
                        None => tr("None").to_owned(),
                    })
                    .when(!chosen_no.is_empty(), |d| {
                        d.child(
                            div()
                                .text_size(TEXT_SM)
                                .text_color(t.text_muted)
                                .child(chosen_no),
                        )
                    })
                    .on_click(cx.listener(|this, _, window, cx| {
                        cx.stop_propagation();
                        this.form_menu(FormMenu::Project, cx);
                        if let Some(f) = this.session().and_then(|s| s.agenda.form.as_ref()) {
                            let search = f.search.clone();
                            search.update(cx, |i, cx| {
                                i.set_value("", window, cx);
                                i.set_placeholder(tr("Search a project"), window, cx);
                                i.focus(window, cx);
                            });
                        }
                    }))
                    .test_support(),
            )
            .when(menu_open == Some(FormMenu::Project), |d| {
                let q = f.search.read(cx).value().to_string();
                // D-184: Up / Down and Enter reach its lines.
                s.nav.begin(&format!("form-project {q}"));
                let mut k = 0;
                let mut m = menu_box(t).relative().w(px(300.));
                let mut list = div()
                    .id("project-menu-list")
                    .max_h(px(280.))
                    .overflow_y_scroll()
                    .flex()
                    .flex_col();
                m = m.child(div().p(px(4.)).child(crate::ui::search_box(
                    &f.search,
                    "project-search",
                    t,
                    cx,
                )));
                let found = super::page_blocks::projects_ranked(s, &q, f.page);
                let typed = q.trim().to_owned();
                let exact_found = found.iter().any(|(_, n, _, _)| {
                    cleis_core::text::fold(n) == cleis_core::text::fold(&typed)
                });
                for (i, (pid, name, _table, no)) in found.into_iter().take(40).enumerate() {
                    let on = f.page == Some(pid);
                    // 14/12/2026 (user's request): the project chosen, clicked again, is taken
                    // off (no "None" line any more); under the pointer its tick turns to ×.
                    let pick = move |this: &mut CleisApp| {
                        if let Some(f) = this.session().and_then(|s| s.agenda.form.as_mut()) {
                            f.page = if f.page == Some(pid) { None } else { Some(pid) };
                            f.menu = None;
                        }
                    };
                    let sel = s.nav.line(
                        Some(k),
                        std::rc::Rc::new(move |this, _, cx| {
                            pick(this);
                            cx.notify();
                        }),
                    );
                    k += 1;
                    list = list.child(
                        // 14/12/2026 (user's remark): the name, cut before the number; the number
                        // alone at the right edge (no table name).
                        menu_item(format!("project-{i}"), t, None, "", false)
                            .group("project-on")
                            .when(sel, |d| d.bg(t.surface_hover))
                            .when(!on, |d| d.pl(px(30.)))
                            .when(on, |d| {
                                d.child(
                                    div()
                                        .relative()
                                        .size(px(14.))
                                        .flex_none()
                                        .child(
                                            div()
                                                .absolute()
                                                .inset_0()
                                                .child(icon("check", 14., t.text))
                                                .group_hover("project-on", |s| s.invisible()),
                                        )
                                        .child(
                                            div()
                                                .id("project-off")
                                                .absolute()
                                                .inset_0()
                                                .invisible()
                                                .group_hover("project-on", |s| s.visible())
                                                .child(icon("x", 14., t.text_muted))
                                                .tooltip(crate::ui::tip(tr("Remove the project")))
                                                .test_support(),
                                        ),
                                )
                            })
                            // The empty label's gap taken back: aligned with the other lines.
                            .child(div().ml(px(-8.)).flex_1().min_w_0().truncate().child(name))
                            .when(!no.is_empty(), |d| {
                                d.child(
                                    div()
                                        .flex_none()
                                        .pl(px(12.))
                                        .text_size(TEXT_SM)
                                        .text_color(t.text_muted)
                                        .child(no),
                                )
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                pick(this);
                                cx.notify();
                            }))
                            .test_support(),
                    );
                }
                // 01/12/2026: a name of one's own: a new project, a row of the project table; last
                // (14/12/2026), after the projects found.
                if !typed.is_empty() && !exact_found && project_table(s).is_some() {
                    let name = typed.clone();
                    list = list.child(
                        menu_item(
                            "project-new",
                            t,
                            Some("plus"),
                            crate::trf!("New project “{}”", typed),
                            false,
                        )
                        .when(
                            {
                                let n2 = name.clone();
                                let sel = s.nav.line(
                                    Some(k),
                                    std::rc::Rc::new(move |this, _, cx| {
                                        this.form_new_project(&n2, cx)
                                    }),
                                );
                                k += 1;
                                sel
                            },
                            |d| d.bg(t.surface_hover),
                        )
                        .on_click(
                            cx.listener(move |this, _, _, cx| this.form_new_project(&name, cx)),
                        )
                        .test_support(),
                    );
                }
                let _ = k;
                m = m.child(list.track_scroll(&s.nav.scroll));
                d.child(crate::ui::popup_below_left(
                    menu_in("project-menu", crate::ui::key_nav(m, cx)),
                    CONTROL_MD,
                ))
            })
    };
    let mut people = div().flex().flex_wrap().items_center().gap(px(6.));
    if f.team {
        people = people.child(
            div()
                .id("pill-team")
                .h(px(26.))
                .pl(px(8.))
                .pr(px(4.))
                .flex()
                .items_center()
                .gap(px(6.))
                .rounded_full()
                .bg(t.surface_active)
                .child(icon("users", 13., t.text_muted))
                .child(tr("Team Planning"))
                .child(
                    div()
                        .id("pill-team-x")
                        .size(px(16.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .cursor_pointer()
                        .hover(|d| d.bg(t.surface_hover))
                        .child(icon("x", 10., t.text_muted))
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(f) = this.session().and_then(|s| s.agenda.form.as_mut()) {
                                f.team = false;
                            }
                            cx.notify();
                        }))
                        .test_support(),
                )
                .tooltip(tip(tr("Everyone in the organization sees it"))),
        );
    }
    for (i, p) in f.people.iter().enumerate() {
        people = people.child(pill(s, t, p, Some(i), cx));
    }
    for (i, n) in f.named.iter().enumerate() {
        people = people.child(named_pill(t, n, i, cx));
    }
    let picker_open = menu_open == Some(FormMenu::People);
    let query = f.search.read(cx).value().to_string();
    people = people.child(
        div()
            .relative()
            .child(
                div()
                    .id("form-people-add")
                    .size(px(26.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .border_1()
                    .border_color(t.line_strong)
                    .cursor_pointer()
                    .hover(|d| d.bg(t.surface_hover))
                    .child(icon("plus", 13., t.text_muted))
                    // No tooltip over the menu's search box while it is open.
                    .when(!picker_open, |d| {
                        d.tooltip(tip(if event {
                            tr("Add someone")
                        } else {
                            tr("Assign someone")
                        }))
                    })
                    .on_click(cx.listener(|this, _, window, cx| {
                        cx.stop_propagation();
                        this.form_menu(FormMenu::People, cx);
                        if let Some(f) = this.session().and_then(|s| s.agenda.form.as_ref())
                            && f.menu == Some(FormMenu::People)
                        {
                            let st = f.search.clone();
                            st.update(cx, |st, cx| {
                                st.set_value("", window, cx);
                                st.set_placeholder(tr("Name or e-mail"), window, cx);
                                st.focus(window, cx)
                            });
                        }
                    }))
                    .test_support(),
            )
            .when(picker_open, |d| {
                let found = candidates(s, &query, &f.people, event);
                s.nav.begin(&format!("form-people {query}"));
                let mut m = menu_box(t).relative().w(px(280.)).gap(px(2.)).child(
                    div()
                        .pb(px(4.))
                        .child(search_box(&f.search, "people-search", t, cx)),
                );
                // The whole organization: the Team calendar (D-131), events only.
                if event && !f.team && s.org.is_some() && query.trim().is_empty() {
                    m = m.child(
                        div()
                            .id("cand-team")
                            .h(px(34.))
                            .px(px(8.))
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .rounded(RADIUS_SM)
                            .cursor_pointer()
                            .hover(|d| d.bg(t.surface_hover))
                            .child(
                                div()
                                    .size(px(20.))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child(icon("users", 14., t.text_muted)),
                            )
                            .child(div().flex_1().min_w_0().child(tr("Team — everyone")))
                            .child(div().text_size(TEXT_XS).text_color(t.text_faint).child(
                                s.org.as_ref().map(|o| o.m.name.clone()).unwrap_or_default(),
                            ))
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some(f) = this.session().and_then(|s| s.agenda.form.as_mut())
                                {
                                    f.team = true;
                                    f.menu = None;
                                }
                                cx.notify();
                            }))
                            .test_support(),
                    );
                }
                // D-184: a task takes a name typed for someone who is not a member.
                let typed = query.trim().to_owned();
                let use_typed = !event
                    && !typed.is_empty()
                    && !found.iter().any(|(_, n, _)| {
                        cleis_core::text::fold(n) == cleis_core::text::fold(&typed)
                    });
                if found.is_empty() && !use_typed {
                    m = m.child(
                        div()
                            .px(px(8.))
                            .py(px(6.))
                            .text_size(TEXT_SM)
                            .text_color(t.text_faint)
                            .child(tr("No one found")),
                    );
                }
                for (p, name, mail) in found {
                    let sel = s.nav.line(
                        None,
                        std::rc::Rc::new(move |this, _, cx| {
                            if let Some(f) = this.session().and_then(|s| s.agenda.form.as_mut())
                                && !f.people.contains(&p)
                            {
                                f.people.push(p);
                                f.menu = None;
                            }
                            cx.notify();
                        }),
                    );
                    m = m.child(
                        div()
                            .id(SharedString::from(format!("cand-{p:?}")))
                            .when(sel, |d| d.bg(t.surface_hover))
                            .h(px(34.))
                            .px(px(8.))
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .rounded(RADIUS_SM)
                            .cursor_pointer()
                            .hover(|d| d.bg(t.surface_hover))
                            .child(person_avatar(s, t, &p, 20.))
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
                                            .child(name),
                                    )
                                    .when(!mail.is_empty(), |d| {
                                        d.child(
                                            div()
                                                .text_size(TEXT_XS)
                                                .text_color(t.text_muted)
                                                .overflow_hidden()
                                                .text_ellipsis()
                                                .whitespace_nowrap()
                                                .child(mail),
                                        )
                                    }),
                            )
                            .child(div().text_size(TEXT_XS).text_color(t.text_faint).child(
                                match p {
                                    Person::Member(_) => tr("Member"),
                                    Person::Contact(_) => tr("Contact"),
                                },
                            ))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(f) = this.session().and_then(|s| s.agenda.form.as_mut())
                                    && !f.people.contains(&p)
                                {
                                    f.people.push(p);
                                    f.menu = None;
                                }
                                cx.notify();
                            }))
                            .test_support(),
                    );
                }
                if use_typed {
                    let name = typed.clone();
                    let n2 = typed.clone();
                    let sel = s.nav.line(
                        None,
                        std::rc::Rc::new(move |this, _, cx| {
                            if let Some(f) = this.session().and_then(|s| s.agenda.form.as_mut()) {
                                f.named.push(n2.clone());
                                f.menu = None;
                            }
                            cx.notify();
                        }),
                    );
                    m = m.child(
                        menu_item(
                            "cand-typed",
                            t,
                            Some("plus"),
                            crate::trf!("Use “{}”", typed),
                            false,
                        )
                        .when(sel, |d| d.bg(t.surface_hover))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(f) = this.session().and_then(|s| s.agenda.form.as_mut()) {
                                f.named.push(name.clone());
                                f.menu = None;
                            }
                            cx.notify();
                        }))
                        .test_support(),
                    );
                }
                d.child(crate::ui::popup_below_left(
                    menu_in("people-menu", crate::ui::key_nav(m, cx)),
                    px(26.),
                ))
            }),
    );
    let mut swatches = div().flex().items_center().gap(px(8.));
    for c in Colour::ALL {
        let on = f.colour == c;
        let fill = hue(t, c);
        swatches = swatches.child(
            div()
                .id(SharedString::from(format!("colour-{c:?}")))
                .size(px(22.))
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .cursor_pointer()
                .when(on, |d| d.border_2().border_color(t.text))
                .child(
                    div()
                        .size(px(16.))
                        .rounded_full()
                        .when_some(fill, |d, c| d.bg(c))
                        .when(fill.is_none(), |d| {
                            d.border_1()
                                .border_color(t.line_strong)
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(icon("slash", 14., t.text_faint))
                        }),
                )
                .tooltip(tip(tr(colour_name(c))))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(s) = this.session() {
                        if let Some(f) = s.agenda.form.as_mut() {
                            f.colour = c;
                        }
                        // Kept for the next new event or task (10/12/2026).
                        if s.prefs.calendar.last_colour != c {
                            s.prefs.calendar.last_colour = c;
                            let _ = s.vault.set_preferences(&mut s.prefs);
                        }
                    }
                    cx.notify();
                }))
                .test_support(),
        );
    }
    let reminder_on = f.reminder.is_some();
    let reminder = div()
        .flex()
        .items_center()
        .gap(px(10.))
        .child(
            switch("form-reminder", t, reminder_on)
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Some(f) = this.session().and_then(|s| s.agenda.form.as_mut()) {
                        f.reminder = if f.reminder.is_some() { None } else { Some(15) };
                        f.menu = None;
                    }
                    cx.notify();
                }))
                .test_support(),
        )
        .when_some(f.reminder, |d, mins| {
            d.child(
                div()
                    .relative()
                    .child(
                        button("form-reminder-when", t, BtnKind::Default, false)
                            .child(icon("bell", 14., t.text_muted))
                            .child(reminder_label(mins))
                            .on_click(cx.listener(|this, _, _, cx| {
                                cx.stop_propagation();
                                this.form_menu(FormMenu::Reminder, cx)
                            }))
                            .test_support(),
                    )
                    .when(menu_open == Some(FormMenu::Reminder), |d| {
                        let mut m = menu_box(t).relative().w(px(200.));
                        for v in [0u16, 5, 10, 15, 30, 60, 120, 1440] {
                            let on = mins == v;
                            m = m.child(
                                menu_item(
                                    format!("reminder-{v}"),
                                    t,
                                    on.then_some("check"),
                                    reminder_label(v),
                                    false,
                                )
                                .when(!on, |d| d.pl(px(30.)))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if let Some(f) =
                                        this.session().and_then(|s| s.agenda.form.as_mut())
                                    {
                                        f.reminder = Some(v);
                                        f.menu = None;
                                    }
                                    cx.notify();
                                }))
                                .test_support(),
                            );
                        }
                        d.child(crate::ui::popup_below_left(
                            menu_in("reminder-menu", m),
                            CONTROL_MD,
                        ))
                    }),
            )
        });
    let invite = div()
        .id("form-invite-row")
        .flex()
        .items_center()
        .child(
            switch("form-invite", t, f.invite)
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Some(f) = this.session().and_then(|s| s.agenda.form.as_mut()) {
                        f.invite = !f.invite;
                    }
                    cx.notify();
                }))
                .test_support(),
        )
        .tooltip(tip(tr(
            "On: the people answer yes, maybe or no. Off: it is simply in their calendars",
        )));
    // Mockup 72a: a task's subtasks under Reminder, the box of the next one below them.
    let subtasks = (!event).then(|| {
        let n = f.subtasks.len();
        let n_done = f.subtasks.iter().filter(|x| x.done).count();
        let mut list = div()
            .id("form-subtasks")
            .max_h(px(5. * 34.))
            .overflow_y_scroll()
            .flex()
            .flex_col();
        for (i, st) in f.subtasks.iter().enumerate() {
            let on = st.done;
            list = list.child(
                div()
                    .id(SharedString::from(format!("form-sub-{i}")))
                    .h(px(34.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .px(px(8.))
                    .rounded(RADIUS_SM)
                    .cursor_pointer()
                    .hover(|d| d.bg(t.surface_hover))
                    .child(crate::ui::tick_box(t, on))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .when(on, |d| d.line_through().text_color(t.text_muted))
                            .child(st.title.clone()),
                    )
                    .child(
                        icon_button(
                            SharedString::from(format!("form-sub-del-{i}")),
                            t,
                            "x",
                            true,
                        )
                        .tooltip(tip(tr("Remove")))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            if let Some(f) = this.session().and_then(|s| s.agenda.form.as_mut())
                                && i < f.subtasks.len()
                            {
                                f.subtasks.remove(i);
                            }
                            cx.notify();
                        }))
                        .test_support(),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(x) = this
                            .session()
                            .and_then(|s| s.agenda.form.as_mut())
                            .and_then(|f| f.subtasks.get_mut(i))
                        {
                            x.done = !x.done;
                        }
                        cx.notify();
                    }))
                    .test_support(),
            );
        }
        div()
            .pt(px(4.))
            .flex()
            .flex_col()
            .gap(px(2.))
            .child(
                div()
                    .h(px(26.))
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(div().font_weight(W_MEDIUM).child(tr("Subtasks")))
                    .when(n > 0, |d| {
                        d.child(
                            div()
                                .text_size(TEXT_SM)
                                .text_color(t.text_muted)
                                .child(format!("{n_done} / {n}")),
                        )
                    }),
            )
            .child(list)
            .child(
                div()
                    .h(px(34.))
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .px(px(8.))
                    .rounded(RADIUS_SM)
                    .border_1()
                    .border_color(t.line)
                    .child(crate::ui::tick_box(t, false))
                    .child(
                        div().flex_1().ml(px(-10.)).child(
                            Input::new(&f.sub_box)
                                .id("form-sub-input")
                                .appearance(false)
                                .text_size(TEXT_MD),
                        ),
                    ),
            )
    });
    if let Some(line) = f.inline {
        let el = match line {
            // The time first, its ✓, then the day: its calendar opens below, over the
            // card's other lines, not over the time.
            Line::When => {
                let (day, times) = when_parts.expect("the When line");
                let _ = when;
                div()
                    .flex()
                    .flex_col()
                    .items_start()
                    .gap(px(6.))
                    .child(
                        div().flex().items_center().gap(px(6.)).child(times).child(
                            icon_button("line-done", t, "check", true)
                                .tooltip(tip(tr("Save (Enter)")))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    cx.stop_propagation();
                                    this.commit_line(Some(window), cx)
                                }))
                                .test_support(),
                        ),
                    )
                    .child(day)
                    .into_any_element()
            }
            Line::People => people.into_any_element(),
            Line::Project => project.into_any_element(),
            Line::Repeat => repeat.into_any_element(),
            Line::Calendar => div().into_any_element(),
        };
        return Some(el);
    }
    let width = FORM_W;
    let card = div()
        .id("work-form")
        .occlude()
        // 01/12/2026: Tab switches a new one between Event and Task, from its title box (an
        // action of the box) or from anywhere else in the form (a key).
        .capture_action(cx.listener(
            |this, _: &gpui_kit::component::input::IndentInline, _, cx| {
                cx.stop_propagation();
                this.form_tab(cx);
            },
        ))
        .on_key_down(cx.listener(|this, ev: &gpui_kit::KeyDownEvent, _, cx| {
            let k = &ev.keystroke;
            if k.key == "tab" && !k.modifiers.shift && !k.modifiers.control {
                cx.stop_propagation();
                this.form_tab(cx);
            }
        }))
        .w_full()
        .bg(t.surface_raised)
        .border_1()
        .border_color(t.line_strong)
        .rounded(RADIUS_LG)
        .shadow_lg()
        .flex()
        .flex_col()
        .child(
            div()
                .px(px(14.))
                .pt(px(14.))
                .flex()
                .items_center()
                .gap(px(8.))
                .child(kind_seg)
                .child(div().flex_1())
                .child(
                    icon_button("form-close", t, "x", true)
                        .tooltip(tip(tr("Close (Esc)")))
                        .on_click(cx.listener(|this, _, _, cx| this.close_form(cx)))
                        .test_support(),
                ),
        )
        // Mockups 80b (B), 80c (D-264): the title typed in place, at its own size (20 px,
        // 14/12 17:03); Create tried without it: the orange triangle.
        .child({
            let missing = f.error.as_deref() == Some(tr(NO_TITLE))
                && f.title.read(cx).value().trim().is_empty();
            let needed = crate::ui::needed_icon("form-title-needed", t, "Needed: a title");
            let title = Input::new(&f.title)
                .id("form-title")
                .text_size(TEXT_XL)
                .line_height(px(26.))
                .when(missing, |i| i.suffix(needed));
            div()
                .px(px(14.))
                .pt(px(10.))
                .pb(px(4.))
                .text_size(TEXT_XL)
                .line_height(px(26.))
                .font_weight(W_STRONG)
                .child(crate::ui::needed(
                    t,
                    missing,
                    crate::ui::in_place("form-title", t, title),
                ))
        })
        .child(
            div()
                .px(px(14.))
                .pb(px(12.))
                .flex()
                .flex_col()
                .gap(px(6.))
                // Room above and below for the arrows of the time blocks (30/11/2026).
                .child(form_row(t, "When", when).py(px(8.)))
                .child(form_row(t, "Repeat", repeat))
                .child(form_row(
                    t,
                    if event { "People" } else { "Assignees" },
                    people,
                ))
                .child(form_row(t, "Project", project))
                .child(form_row(t, "Colour", swatches))
                .child(form_row(t, "Reminder", reminder))
                .when(event, |d| d.child(form_row(t, "Create invite", invite)))
                .when_some(subtasks, |d, el| d.child(el))
                // 07/12/2026: no larger form; its notes are always there.
                .child(
                    div()
                        .pt(px(6.))
                        .child(gpui_kit::component::input::Textarea::new(&f.notes)),
                )
                .when_some(f.error.clone(), |d, e| {
                    d.child(div().text_size(TEXT_SM).text_color(t.danger_text).child(e))
                }),
        )
        .child(
            div()
                .px(px(14.))
                .py(px(12.))
                .border_t_1()
                .border_color(t.line)
                .flex()
                .items_center()
                .gap(px(8.))
                // Mockup 59c: others see a hatched "Busy" at this time.
                .when(f.kind == FormKind::Event, |d| {
                    d.child(
                        div()
                            .id("form-private")
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .mr(px(8.))
                            .cursor_pointer()
                            .text_size(TEXT_SM)
                            .child(crate::ui::tick_box(t, f.private))
                            .child(tr("Private"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some(f) =
                                    this.session().and_then(|s| s.agenda.form.as_mut())
                                {
                                    f.private = !f.private;
                                }
                                cx.notify();
                            }))
                            .test_support(),
                    )
                    .child(crate::ui::hint(
                        "form-private-info",
                        t,
                        "Others see a hatched Busy block at this time, without its title or details",
                    ))
                })
                .when(
                    editing
                        && super::agenda_org::may_delete_work(
                            s,
                            f.event.as_ref().map(|e| e.id),
                            f.task.as_ref().map(|k| k.id),
                        ),
                    |d| {
                        d.child(
                            button("form-delete", t, BtnKind::DangerGhost, false)
                                .child(icon("trash", 14., t.danger_text))
                                .child(tr("Delete"))
                                .on_click(cx.listener(|this, _, _, cx| this.delete_form(cx)))
                                .test_support(),
                        )
                    },
                )
                // Mockup 74j: the calendar beside Cancel and Create; an organization's calendar
                // chosen (59c) has no account calendar to pick; a task shows where Write tasks
                // writes it too.
                .when_some(
                    if event {
                        goes_org
                            .is_none()
                            .then(|| super::outside::form_calendar(s, f, t, cx))
                            .flatten()
                    } else {
                        super::outside::form_task_calendar(s, t)
                    },
                    |d, c| d.child(c),
                )
                .child(div().flex_1())
                .child(
                    button("form-cancel", t, BtnKind::Default, false)
                        .child(tr("Cancel"))
                        .on_click(cx.listener(|this, _, _, cx| this.close_form(cx)))
                        .test_support(),
                )
                .child(
                    button("form-save", t, BtnKind::Primary, false)
                        .child(if editing { tr("Save") } else { tr("Create") })
                        .on_click(cx.listener(|this, _, window, cx| this.save_form(window, cx)))
                        .test_support(),
                ),
        );
    Some(
        scrim(t)
            .id("work-form-scrim")
            .on_click(cx.listener(|this, _, _, cx| {
                // A click beside the form closes its open menu; otherwise the form itself
                // (mockup 59e), a new one kept for the next + New (what was typed is not lost).
                let Some(s) = this.session() else { return };
                let Some(f) = s.agenda.form.as_mut() else {
                    return;
                };
                if f.menu.is_some() || s.calendar.is_some() || s.agenda.out_menu.is_some() {
                    f.menu = None;
                    s.calendar = None;
                    s.agenda.out_menu = None;
                    cx.notify();
                    return;
                }
                this.set_aside_form(cx);
            }))
            .child(menu_in(
                "work-form-in",
                // Enlarged or narrowed, the form changes width in `MOVE_MS` (D-183).
                div().child(
                    crate::ui::move_to(
                        "work-form-w",
                        div().w(px(width)),
                        s.agenda.moves.track("work-form-w", [width, 0.]),
                        |d, w, _| d.w(px(w)),
                    )
                    .child(
                        card.on_click(cx.listener(|this, _, _, cx| {
                            cx.stop_propagation();
                            if let Some(s) = this.session() {
                                if let Some(f) = s.agenda.form.as_mut() {
                                    f.menu = None;
                                }
                                s.calendar = None;
                            }
                            cx.notify();
                        }))
                        .test_support(),
                    ),
                ),
            ))
            .into_any_element(),
    )
}

fn reminder_label(mins: u16) -> String {
    match mins {
        0 => tr("At the start").to_owned(),
        1440 => tr("1 day before").to_owned(),
        m if m >= 60 && m % 60 == 0 => crate::trf!("{} h before", m / 60),
        m => crate::trf!("{} min before", m),
    }
}

// ---------- actions ----------

/// The form's boxes: title, start, end, time, duration, notes, search.
type FormBoxes = (
    Entity<InputState>,
    Entity<TextareaState>,
    Entity<InputState>,
);

impl CleisApp {
    /// Reads the events and tasks once the vault is open, and puts the view on today.
    pub fn load_agenda(&mut self) {
        let Some(s) = self.session() else { return };
        if s.agenda.loaded {
            return;
        }
        super::agenda_org::take_calendars(s);
        super::agenda_org::reload(s);
        s.agenda.day = today();
        // My Tasks was a view of the grid before it had its side window.
        if s.prefs.calendar.view == "tasks" {
            s.prefs.calendar.view = "grid".into();
            s.prefs.calendar.panel = true;
        }
        s.agenda.loaded = true;
    }

    pub fn calendar_prefs(
        &mut self,
        f: fn(&mut cleis_core::settings::CalendarPrefs),
        cx: &mut Context<Self>,
    ) {
        self.calendar_prefs_with(f, cx)
    }

    pub fn calendar_prefs_with(
        &mut self,
        f: impl FnOnce(&mut cleis_core::settings::CalendarPrefs),
        cx: &mut Context<Self>,
    ) {
        let Some(s) = self.session() else { return };
        // What the grid shows before: the cards taken away fade out (11/12/2026).
        if s.tab == crate::app::Tab::Calendar {
            s.agenda.fade = Some((std::time::Instant::now(), shown_keys(s)));
        }
        f(&mut s.prefs.calendar);
        if let Err(e) = s.vault.set_preferences(&mut s.prefs) {
            s.toast = Some(crate::trf!("Not saved: {}", e).into());
        }
        s.agenda.mini = None;
        cx.notify();
    }

    pub fn go_to(&mut self, day: i64, cx: &mut Context<Self>) {
        if let Some(s) = self.session() {
            s.agenda.day = day;
            s.agenda.mini = None;
        }
        cx.notify();
    }

    /// A day from the month's "+N more": shown alone.
    /// Previous or next day, week or month.
    pub fn agenda_step(&mut self, step: i64, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let day = s.agenda.day;
        s.agenda.day = match s.prefs.calendar.span.as_str() {
            "day" => {
                let mut d = day + step;
                // Without the weekends, Friday's next day is Monday.
                if !s.prefs.calendar.weekends {
                    while work::weekday(d) >= 5 {
                        d += step;
                    }
                }
                d
            }
            "month" => {
                let (y, m, d) = work::ymd(day);
                let total = y * 12 + i64::from(m) - 1 + step;
                let (y, m) = (total.div_euclid(12), total.rem_euclid(12) as u32 + 1);
                work::days(y, m, d.min(work::month_len(y, m)))
            }
            _ => week_of(s) + 7 * step,
        };
        s.agenda.mini = None;
        cx.notify();
    }

    fn mini_step(&mut self, step: i32, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let (y, m) = s.agenda.mini.unwrap_or_else(|| {
            let (y, m, _) = work::ymd(s.agenda.day);
            (y, m)
        });
        let total = y * 12 + i64::from(m) - 1 + i64::from(step);
        s.agenda.mini = Some((total.div_euclid(12), total.rem_euclid(12) as u32 + 1));
        cx.notify();
    }

    /// A renewal opens its item in the Vault, a birthday its contact, a table's row its page.
    pub(crate) fn open_mark(
        &mut self,
        entry: Option<cleis_core::EntryId>,
        contact: Option<cleis_core::ContactId>,
        page: Option<cleis_core::PageId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(id) = page {
            self.load_library();
            self.open_page(id, window, cx);
            return;
        }
        if let Some(id) = entry {
            self.open_tab(crate::app::Tab::Vault, None, cx);
            if let Some(s) = self.session() {
                s.filter = crate::app::Filter::All;
                s.selected = Some(id);
                s.history_tab = false;
                s.link_contact_menu = false;
                s.refilter();
            }
            self.ensure_editor(window, cx);
            cx.notify();
        } else if let Some(id) = contact {
            self.show_contact(id, window, cx);
        }
    }

    fn make_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) -> FormBoxes {
        let title = cx.new(|cx| InputState::new(window, cx).placeholder(tr("Title")));
        let notes = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(3, 12)
                .placeholder(tr("Notes"))
        });
        let search = cx.new(|cx| InputState::new(window, cx).placeholder(tr("Name or e-mail")));
        (title, notes, search)
    }

    fn form_subs(
        &mut self,
        title: &Entity<InputState>,
        search: &Entity<InputState>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Subscription> {
        let mut subs =
            vec![
                cx.subscribe_in(title, window, |this: &mut CleisApp, _, ev, window, cx| {
                    if matches!(ev, InputEvent::PressEnter { .. }) {
                        this.save_form(window, cx);
                    }
                }),
            ];
        subs.push(
            cx.subscribe_in(search, window, |this: &mut CleisApp, st, ev, window, cx| {
                match ev {
                    InputEvent::Change => cx.notify(),
                    // D-184: Enter takes the line chosen by Up / Down (the first one found
                    // while typing).
                    InputEvent::PressEnter { .. }
                        if this.session().is_some_and(|s| s.nav.chosen().is_some()) =>
                    {
                        this.nav_enter(window, cx);
                        if let Some(s) = this.session() {
                            s.nav.reset();
                        }
                    }
                    // Enter takes the first one found.
                    InputEvent::PressEnter { .. } => {
                        let q = st.read(cx).value().to_string();
                        // The Project menu: its first project.
                        if let Some(s) = this.session()
                            && s.agenda.form.as_ref().and_then(|f| f.menu)
                                == Some(FormMenu::Project)
                        {
                            let chosen = s.agenda.form.as_ref().and_then(|f| f.page);
                            let first = super::page_blocks::projects_ranked(s, &q, chosen)
                                .first()
                                .map(|x| x.0);
                            if let Some(f) = s.agenda.form.as_mut() {
                                if first.is_some() {
                                    f.page = first;
                                }
                                f.menu = None;
                            }
                            cx.notify();
                            return;
                        }
                        if let Some(s) = this.session() {
                            let taken = s
                                .agenda
                                .form
                                .as_ref()
                                .map(|f| f.people.clone())
                                .unwrap_or_default();
                            let is_task = s
                                .agenda
                                .form
                                .as_ref()
                                .is_some_and(|f| f.kind == FormKind::Task);
                            match candidates(s, &q, &taken, !is_task).into_iter().next() {
                                Some((p, _, _)) => {
                                    if let Some(f) = s.agenda.form.as_mut() {
                                        f.people.push(p);
                                        f.menu = None;
                                    }
                                }
                                // D-184: a name of one's own for a task, as for a client.
                                None if is_task && !q.trim().is_empty() => {
                                    if let Some(f) = s.agenda.form.as_mut() {
                                        f.named.push(q.trim().to_owned());
                                        f.menu = None;
                                    }
                                }
                                None => {}
                            }
                        }
                        cx.notify();
                    }
                    _ => {}
                }
            }),
        );
        subs
    }

    #[allow(clippy::too_many_arguments)]
    fn show_form(
        &mut self,
        kind: FormKind,
        event: Option<Event>,
        task: Option<Task>,
        day: Option<i64>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Mockup 66a: nowhere to write a new one yet (no local calendar, no organization,
        // no calendar of an account that takes new events).
        if event.is_none()
            && task.is_none()
            && let Some(s) = self.session()
            && !can_write(s, kind)
        {
            s.toast = Some(tr("Create a local calendar or connect one first").into());
            cx.notify();
            return;
        }
        let (title, notes, search) = self.make_inputs(window, cx);
        let text = event
            .as_ref()
            .map(|e| (e.title.clone(), e.notes.clone()))
            .or(task.as_ref().map(|k| (k.title.clone(), k.notes.clone())));
        if let Some((tt, nn)) = &text {
            title.update(cx, |i, cx| i.set_value(tt.clone(), window, cx));
            notes.update(cx, |i, cx| i.set_value(nn.clone(), window, cx));
        }
        title.update(cx, |i, cx| i.focus(window, cx));
        let mut subs = self.form_subs(&title, &search, window, cx);
        let sub_box = cx.new(|cx| InputState::new(window, cx).placeholder(tr("Add a subtask")));
        subs.push(cx.subscribe_in(
            &sub_box,
            window,
            |this: &mut CleisApp, st, ev, window, cx| {
                if matches!(ev, InputEvent::PressEnter { .. }) {
                    this.form_add_subtask(st.clone(), window, cx);
                }
            },
        ));
        let spins = super::spin::Spins::new(cx);
        // A new event starts at the next full hour of today (9:00 another day), for an hour.
        let first = match day {
            Some(d) if d == today() => ((now_minutes() / 60 + 1).min(23)) * 60,
            _ => 9 * 60,
        };
        let Some(s) = self.session() else { return };
        s.agenda.new_menu = false;
        s.calendar = None;
        // A new event goes where Settings › Calendar says (D-163), when that calendar is kept.
        let new_in = s.prefs.calendar.new_in.clone().filter(|k| {
            s.prefs
                .calendar
                .outside
                .iter()
                .any(|c| &c.key == k && c.writable())
        });
        // Mockup 66a: without a local calendar nor an organization, the first calendar of an
        // account that takes new events.
        let new_in = new_in.or_else(|| {
            (s.prefs.calendar.no_local && s.org.is_none())
                .then(|| first_writable(s))
                .flatten()
        });
        let wide = text.as_ref().is_some_and(|(_, n)| !n.is_empty());
        // D-203 (mockups 65): as Google does, a new one is written in the organization shown
        // and appears for each person concerned; with My calendar shown alone (65b), in My
        // calendar, shared as its settings say.
        let new_org = match s.agenda.solo {
            Some(Solo::Mine) => None,
            _ => s.org.as_ref().map(|o| o.m.key()),
        };
        let f = match (&event, &task) {
            (Some(e), _) => WorkForm {
                kind: FormKind::Event,
                day: Some(e.day),
                until: None,
                picking_end: false,
                start: e.start.unwrap_or(first),
                end: e
                    .end
                    .or(e.start.map(|a| (a + 60).min(23 * 60 + 55)))
                    .unwrap_or(first + 60),
                all_day: e.start.is_none(),
                time: None,
                duration: 0,
                repeat: e.repeat,
                people: e.people.clone(),
                named: vec![],
                team: e.team,
                colour: e.colour,
                reminder: e.reminder,
                invite: e.invite,
                event: event.clone(),
                task: None,
                title,
                notes,
                search,
                spins,
                menu: None,
                wide,
                error: None,
                page: e.page,
                link_block: None,
                require_when: false,
                outside: e.outside.as_ref().map(|r| r.calendar.clone()),
                teams: e.outside.as_ref().is_some_and(|r| r.teams),
                cal: s.org_of(e.space).map(|o| o.m.key()),
                private: e.private,
                subtasks: vec![],
                sub_box,
                inline: None,
                _subs: subs,
            },
            (_, Some(k)) => WorkForm {
                kind: FormKind::Task,
                day: k.day,
                until: k.end_day.filter(|e| k.day.is_some_and(|d| *e > d)),
                picking_end: false,
                start: first,
                end: first + 60,
                all_day: false,
                time: k.time,
                duration: k.duration.unwrap_or(0),
                repeat: k.repeat,
                people: k.assignees.clone(),
                named: k.named.clone(),
                team: false,
                colour: k.colour,
                reminder: k.reminder,
                invite: false,
                event: None,
                task: task.clone(),
                title,
                notes,
                search,
                spins,
                menu: None,
                wide,
                error: None,
                page: k.page,
                link_block: None,
                require_when: false,
                outside: None,
                teams: false,
                cal: s.org_of(k.space).map(|o| o.m.key()),
                private: false,
                subtasks: k.subtasks.clone(),
                sub_box,
                inline: None,
                _subs: subs,
            },
            _ => WorkForm {
                kind,
                until: None,
                picking_end: false,
                event: None,
                task: None,
                title,
                notes,
                search,
                spins,
                day,
                start: first,
                end: (first + 60).min(23 * 60 + 55),
                all_day: false,
                time: None,
                duration: 0,
                repeat: Repeat::Never,
                people: vec![],
                named: vec![],
                team: false,
                colour: s.prefs.calendar.last_colour,
                reminder: None,
                invite: false,
                menu: None,
                wide: false,
                error: None,
                page: None,
                link_block: None,
                require_when: false,
                outside: new_in.clone(),
                teams: false,
                cal: new_org.clone(),
                private: false,
                subtasks: vec![],
                sub_box,
                inline: None,
                _subs: subs,
            },
        };
        s.agenda.form = Some(f);
        cx.notify();
    }

    /// "+ New ▾" › Event or Task (D-142), or a double click in a day: the form, on `day` (the day
    /// shown when none).
    pub fn open_new_on(
        &mut self,
        kind: FormKind,
        day: Option<i64>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(s) = self.session() else { return };
        // Mockup 59e: + New brings back the form closed by a click beside it.
        if day.is_none()
            && let Some(mut f) = s.agenda.kept_form.take()
        {
            s.agenda.new_menu = false;
            f.menu = None;
            let title = f.title.clone();
            let kind_changed = f.kind != kind;
            s.agenda.form = Some(f);
            title.update(cx, |i, cx| i.focus(window, cx));
            if kind_changed {
                self.form_kind(kind, cx);
            }
            cx.notify();
            return;
        }
        // The day shown, or the first one shown when it is hidden (a Sunday, weekends off).
        let days = shown_days(s);
        let shown = if days.contains(&s.agenda.day) || s.prefs.calendar.view == "tasks" {
            s.agenda.day
        } else {
            days.first().copied().unwrap_or(s.agenda.day)
        };
        self.show_form(kind, None, None, Some(day.unwrap_or(shown)), window, cx);
    }

    pub fn edit_event(&mut self, id: EventId, window: &mut Window, cx: &mut Context<Self>) {
        let Some(e) = self
            .session()
            .and_then(|s| s.agenda.events.iter().find(|e| e.id == id).cloned())
        else {
            return;
        };
        if let Some(s) = self.session() {
            s.agenda.bell = false;
            if super::outside::cal_of(s, &e).is_some_and(|c| !c.writable()) {
                s.toast = Some(tr("Read only").into());
                cx.notify();
                return;
            }
        }
        self.show_form(FormKind::Event, Some(e), None, None, window, cx);
    }

    /// Mockup 81c-A: a line of the opened card clicked: the form's control for it, under the
    /// line, its picker open; the line saved when it closes (`commit_line`).
    pub fn open_line(&mut self, line: Line, window: &mut Window, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let Some(d) = s.agenda.detail else { return };
        if s.agenda
            .form
            .as_ref()
            .is_some_and(|f| f.inline == Some(line))
        {
            self.commit_line(Some(window), cx);
            return;
        }
        if s.agenda.form.as_ref().is_some_and(|f| f.inline.is_some()) {
            self.commit_line(Some(window), cx);
        }
        let Some(s) = self.session() else { return };
        s.agenda.cal_line_menu = false;
        s.agenda.card_editing = Some(d);
        if line == Line::Calendar {
            s.agenda.cal_line_menu = true;
            cx.notify();
            return;
        }
        let (kind, e, k) = match d {
            Detail::Event(id) => match s.agenda.events.iter().find(|e| e.id == id).cloned() {
                Some(e) => (FormKind::Event, Some(e), None),
                None => return,
            },
            Detail::Task(id) => match s.agenda.tasks.iter().find(|k| k.id == id).cloned() {
                Some(k) => (FormKind::Task, None, Some(k)),
                None => return,
            },
        };
        self.show_form(kind, e, k, None, window, cx);
        let Some(s) = self.session() else { return };
        let focus = s.main_focus.clone();
        let Some(f) = s.agenda.form.as_mut() else {
            return;
        };
        f.inline = Some(line);
        let search = f.search.clone();
        window.focus(&focus, cx);
        match line {
            // The day's button and the time under the line; the day's calendar opens on its
            // button (opened at once, it covered the time on a card low in the window).
            Line::When => {}
            Line::People | Line::Project | Line::Repeat => {
                let m = match line {
                    Line::People => FormMenu::People,
                    Line::Project => FormMenu::Project,
                    _ => FormMenu::Repeat,
                };
                self.form_menu(m, cx);
                if line != Line::Repeat {
                    let hint = if line == Line::Project {
                        tr("Search a project")
                    } else {
                        tr("Search")
                    };
                    search.update(cx, |i, cx| {
                        i.set_value("", window, cx);
                        i.set_placeholder(hint, window, cx);
                        i.focus(window, cx);
                    });
                }
            }
            Line::Calendar => {}
        }
        cx.notify();
    }

    /// Mockup 81c-A: the line edited saved (one Ctrl+Z, sent to its account as from the form),
    /// the card left as it was.
    pub fn commit_line(&mut self, window: Option<&mut Window>, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        s.agenda.cal_line_menu = false;
        if !s.agenda.form.as_ref().is_some_and(|f| f.inline.is_some()) {
            cx.notify();
            return;
        }
        self.save_form_in(window, cx);
        // Not saved (a time that ends before it starts…): the line closes unsaved.
        if let Some(s) = self.session()
            && s.agenda.form.as_ref().is_some_and(|f| f.inline.is_some())
        {
            s.toast = s
                .agenda
                .form
                .as_ref()
                .and_then(|f| f.error.clone())
                .or(Some(tr("Not saved").into()));
            s.agenda.form = None;
            s.calendar = None;
        }
        cx.notify();
    }

    /// Mockup 81c-A: a line whose menu takes one choice (Repeat, Project) is saved once the
    /// menu has closed. Called at each drawing.
    fn follow_line(&mut self, cx: &mut Context<Self>) {
        let Some(f) = self.session().and_then(|s| s.agenda.form.as_ref()) else {
            return;
        };
        // Another card opened (or none): the line of the first one is saved.
        let of = match (&f.event, &f.task) {
            (Some(e), _) => Some(Detail::Event(e.id)),
            (_, Some(k)) => Some(Detail::Task(k.id)),
            _ => None,
        };
        let left = f.inline.is_some() && self.session().is_some_and(|s| s.agenda.detail != of);
        let Some(f) = self.session().and_then(|s| s.agenda.form.as_ref()) else {
            return;
        };
        let closed = left
            || match f.inline {
                Some(Line::Repeat) => f.menu != Some(FormMenu::Repeat),
                Some(Line::Project) => f.menu != Some(FormMenu::Project),
                _ => false,
            };
        if closed {
            self.commit_line(None, cx);
        }
    }

    /// Mockup 81c-A: the boxes of the opened card (title, notes, place), made here (they need
    /// the window) and kept in step with the card while not typed in.
    pub fn ensure_detail_boxes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.follow_line(cx);
        let Some(s) = self.session() else { return };
        let Some(d) = s
            .agenda
            .detail
            .filter(|_| s.tab == crate::app::Tab::Calendar)
        else {
            s.agenda.detail_boxes = None;
            s.agenda.card_editing = None;
            return;
        };
        if s.agenda.card_editing.is_some_and(|c| c != d) {
            s.agenda.card_editing = None;
        }
        let now = match d {
            Detail::Event(id) => s.agenda.events.iter().find(|e| e.id == id).map(|e| {
                (
                    e.title.clone(),
                    e.notes.clone(),
                    super::outside::place_of(e).unwrap_or_default(),
                )
            }),
            Detail::Task(id) => s
                .agenda
                .tasks
                .iter()
                .find(|k| k.id == id)
                .map(|k| (k.title.clone(), k.notes.clone(), String::new())),
        };
        let Some(now) = now else {
            s.agenda.detail_boxes = None;
            return;
        };
        if let Some(b) = s.agenda.detail_boxes.as_mut()
            && b.of == d
        {
            if b.seen != now {
                use gpui_kit::Focusable;
                let typing = b.title.read(cx).focus_handle(cx).is_focused(window)
                    || b.notes.read(cx).focus_handle(cx).is_focused(window)
                    || b.place.read(cx).focus_handle(cx).is_focused(window);
                if !typing {
                    let (ti, no, pl) = (b.title.clone(), b.notes.clone(), b.place.clone());
                    b.seen = now.clone();
                    ti.update(cx, |i, cx| i.set_value(now.0.clone(), window, cx));
                    no.update(cx, |i, cx| i.set_value(now.1.clone(), window, cx));
                    pl.update(cx, |i, cx| i.set_value(now.2.clone(), window, cx));
                }
            }
            return;
        }
        let title = cx.new(|cx| InputState::new(window, cx).default_value(now.0.clone()));
        let notes = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(2, 14)
                .placeholder(tr("Notes"))
                .default_value(now.1.clone())
        });
        let place = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(tr("Add a place"))
                .default_value(now.2.clone())
        });
        let on_text = |enter: bool| {
            move |this: &mut CleisApp,
                  ev: &InputEvent,
                  window: &mut Window,
                  cx: &mut Context<CleisApp>| {
                let pressed = matches!(ev, InputEvent::PressEnter { .. });
                if (pressed && enter) || matches!(ev, InputEvent::Blur) {
                    this.commit_detail_text(cx);
                    if pressed && let Some(s) = this.session() {
                        let f = s.main_focus.clone();
                        window.focus(&f, cx);
                    }
                }
            }
        };
        let (a, b, c) = (on_text(true), on_text(false), on_text(true));
        let subs = vec![
            cx.subscribe_in(&title, window, move |this, _, ev, w, cx| a(this, ev, w, cx)),
            cx.subscribe_in(&notes, window, move |this, _, ev, w, cx| b(this, ev, w, cx)),
            cx.subscribe_in(&place, window, move |this, _, ev, w, cx| c(this, ev, w, cx)),
        ];
        if let Some(s) = self.session() {
            s.agenda.detail_boxes = Some(DetailBoxes {
                of: d,
                title,
                notes,
                place,
                seen: now,
                _subs: subs,
            });
        }
    }

    /// Mockup 81c-A: what was typed in the card's title, notes or place, saved (one Ctrl+Z).
    /// An empty title is not kept: the old one comes back.
    pub fn commit_detail_text(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let Some(b) = s.agenda.detail_boxes.as_ref() else {
            return;
        };
        let typed = (
            b.title.read(cx).value().trim().to_string(),
            b.notes.read(cx).value().to_string(),
            b.place.read(cx).value().trim().to_string(),
        );
        if typed == b.seen {
            return;
        }
        let (of, seen) = (b.of, b.seen.clone());
        let title = if typed.0.is_empty() {
            seen.0.clone()
        } else {
            typed.0.clone()
        };
        if let Some(b) = s.agenda.detail_boxes.as_mut() {
            // Read back at the next drawing (an empty title shows the old one again).
            b.seen.0 = String::from("\u{0}");
        }
        match of {
            Detail::Task(id) => self.save_task(
                id,
                |k| {
                    k.title = title;
                    k.notes = typed.1;
                },
                cx,
            ),
            Detail::Event(id) => self.save_event(
                id,
                |e| {
                    e.title = title;
                    e.notes = typed.1;
                    super::outside::set_place(e, &typed.2);
                },
                cx,
            ),
        }
    }

    /// An event changed in place (mockup 81c-A): one Ctrl+Z, saved, sent to its account at the
    /// next reading (its fingerprint changed).
    pub(crate) fn save_event(
        &mut self,
        id: EventId,
        f: impl FnOnce(&mut Event),
        cx: &mut Context<Self>,
    ) {
        self.remember(vec![id], vec![]);
        let Some(s) = self.session() else { return };
        let Some(e) = s.agenda.events.iter_mut().find(|e| e.id == id) else {
            return;
        };
        f(e);
        e.updated = cleis_core::now();
        if let Err(x) = s.vault.put_event(e) {
            s.toast = Some(crate::trf!("Not saved: {}", x).into());
        }
        s.agenda.mirror_dirty = true;
        cx.notify();
    }

    /// Mockup 81c-A: the calendar line's choice: the event or the task moved there.
    pub fn line_calendar(&mut self, to: MoveTarget, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        s.agenda.cal_line_menu = false;
        let (e, k) = match s.agenda.detail {
            Some(Detail::Event(id)) => (Some(id), None),
            Some(Detail::Task(id)) => (None, Some(id)),
            None => return,
        };
        self.move_work_to(e, k, to, cx);
    }

    pub fn edit_task(&mut self, id: TaskId, window: &mut Window, cx: &mut Context<Self>) {
        let Some(k) = self
            .session()
            .and_then(|s| s.agenda.tasks.iter().find(|k| k.id == id).cloned())
        else {
            return;
        };
        self.show_form(FormKind::Task, None, Some(k), None, window, cx);
    }

    /// The form's project: a new row named `name` in the project table (01/12/2026).
    pub fn form_new_project(&mut self, name: &str, cx: &mut Context<Self>) {
        let Some(table) = self.session().and_then(|s| project_table(s)) else {
            return;
        };
        let Some(row) = self.new_row(table, vec![], cx) else {
            return;
        };
        let name = name.to_owned();
        self.lib_change(row, |d| d.set_title(&name), cx);
        if let Some(f) = self.session().and_then(|s| s.agenda.form.as_mut()) {
            f.page = Some(row);
            f.menu = None;
        }
        cx.notify();
    }

    /// Tab in the form of a new event or task: the other kind (01/12/2026). One Tab may reach
    /// both the box's action and the form's key: the second within 80 ms is the same press.
    pub fn form_tab(&mut self, cx: &mut Context<Self>) {
        thread_local! {
            static LAST: std::cell::Cell<Option<std::time::Instant>> =
                const { std::cell::Cell::new(None) };
        }
        if LAST.with(|l| l.get().is_some_and(|t| t.elapsed().as_millis() < 80)) {
            return;
        }
        LAST.with(|l| l.set(Some(std::time::Instant::now())));
        let Some(f) = self.session().and_then(|s| s.agenda.form.as_ref()) else {
            return;
        };
        if f.editing() {
            return;
        }
        let other = if f.kind == FormKind::Event {
            FormKind::Task
        } else {
            FormKind::Event
        };
        self.form_kind(other, cx);
    }

    fn form_kind(&mut self, kind: FormKind, cx: &mut Context<Self>) {
        if let Some(f) = self.session().and_then(|s| s.agenda.form.as_mut()) {
            // An event or a task already made, turned into the other: its time carried over
            // (an event's hours become the task's time and length, and back).
            if f.kind != kind && f.editing() {
                match kind {
                    FormKind::Task => {
                        f.time = (!f.all_day).then_some(f.start);
                        f.duration = if f.all_day {
                            0
                        } else {
                            u32::from(f.end.saturating_sub(f.start))
                        };
                    }
                    FormKind::Event => {
                        f.all_day = f.time.is_none();
                        if let Some(at) = f.time {
                            let len = if f.duration > 0 { f.duration } else { 60 };
                            f.start = at;
                            f.end = (u32::from(at) + len).min(24 * 60 - 1) as u16;
                        }
                        if f.day.is_none() {
                            f.day = Some(today());
                        }
                    }
                }
            }
            f.kind = kind;
            f.menu = None;
            f.error = None;
        }
        cx.notify();
    }

    /// What a double click on a day makes: what was made last (03/12/2026).
    pub fn last_kind(&self) -> FormKind {
        match &self.phase {
            crate::app::Phase::Main(s) if s.prefs.calendar.last_new == "task" => FormKind::Task,
            _ => FormKind::Event,
        }
    }

    fn form_menu(&mut self, m: FormMenu, cx: &mut Context<Self>) {
        if let Some(s) = self.session() {
            s.calendar = None;
            s.nav.reset();
            if let Some(f) = s.agenda.form.as_mut() {
                f.menu = if f.menu == Some(m) { None } else { Some(m) };
            }
        }
        cx.notify();
    }

    pub fn close_form(&mut self, cx: &mut Context<Self>) {
        if let Some(s) = self.session() {
            s.agenda.form = None;
            s.agenda.kept_form = None;
            s.calendar = None;
        }
        cx.notify();
    }

    /// A click beside the form (mockup 59e): closed; a new one with something typed waits for
    /// the next + New.
    pub fn set_aside_form(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        s.calendar = None;
        let f = s.agenda.form.take();
        s.agenda.kept_form = f.filter(|f| !f.editing());
        cx.notify();
    }

    /// The form's date, when the calendar under "When" picks one (`None`: Clear).
    /// A day picked in the form's date menu. With End date on (a task), the first pick is the
    /// start and the next the end: true while the menu should stay open for it.
    pub fn form_date(&mut self, day: Option<i64>, cx: &mut Context<Self>) -> bool {
        let mut keep = false;
        if let Some(f) = self.session().and_then(|s| s.agenda.form.as_mut()) {
            match (f.kind, day) {
                (FormKind::Task, Some(d)) if f.until.is_some() => {
                    if f.picking_end && f.day.is_some_and(|start| d > start) {
                        f.until = Some(d);
                        f.picking_end = false;
                    } else if f.picking_end && f.day == Some(d) {
                        // The start picked again: a task of one day, the menu stays for its end.
                        f.until = Some(d);
                        keep = true;
                    } else {
                        f.day = Some(d);
                        f.until = Some(d);
                        f.picking_end = true;
                        keep = true;
                    }
                }
                (_, Some(d)) => f.day = Some(d),
                // An event always has its day.
                (FormKind::Event, None) => {}
                (FormKind::Task, None) => {
                    f.day = None;
                    f.until = None;
                    f.picking_end = false;
                }
            }
        }
        cx.notify();
        keep
    }

    /// End date in a task's date menu (07/12/2026): on, the day chosen is its start and the next
    /// later day picked its end (10/12/2026).
    pub fn form_end_toggle(&mut self, cx: &mut Context<Self>) {
        if let Some(f) = self.session().and_then(|s| s.agenda.form.as_mut()) {
            if f.until.is_some() {
                f.until = None;
                f.picking_end = false;
            } else {
                // 10/12/2026 (user's request): the day already chosen (or today) is the start,
                // so a later day picked is the end; an earlier one becomes the start.
                let day = f.day.unwrap_or_else(today);
                f.day = Some(day);
                f.until = Some(day);
                f.picking_end = true;
            }
        }
        cx.notify();
    }

    /// Creates or saves what the form holds (D-149): in the personal vault, or in the
    /// organization's calendar when it concerns members or the whole team. An end before the
    /// start is said under the rows, nothing is saved.
    pub fn save_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.save_form_in(Some(window), cx)
    }

    /// The form saved; `window` gives the keyboard back (none from a click beside a line of the
    /// card, mockup 81c-A).
    pub fn save_form_in(&mut self, mut window: Option<&mut Window>, cx: &mut Context<Self>) {
        // Where it goes: the organization of the members chosen (or the one shown, for Team).
        let (shared_org, need) = {
            let Some(s) = self.session() else { return };
            let Some(f) = s.agenda.form.as_ref() else {
                return;
            };
            // An Outlook event stays in my vault: Outlook shares it (D-163).
            let outlook = f.outside.is_some() && f.kind == FormKind::Event;
            let member_org = f.people.iter().find_map(|p| match p {
                Person::Member(id) => s
                    .all_orgs()
                    .find(|o| {
                        o.state
                            .as_ref()
                            .is_some_and(|st| st.members.iter().any(|m| m.id == *id))
                    })
                    .map(|o| o.m.key()),
                Person::Contact(_) => None,
            });
            let team = f.team && f.kind == FormKind::Event;
            // A task of a page of an organization goes to its calendar.
            let page_org = f
                .page
                .and_then(|p| s.library.nodes.get(&p))
                .and_then(|n| s.org_of(n.space))
                .map(|o| o.m.key());
            // Mockup 59c: the calendar chosen in the form's header comes first.
            let chosen = f
                .cal
                .clone()
                .filter(|k| s.all_orgs().any(|o| &o.m.key() == k));
            let org = chosen
                .or(member_org)
                .or(page_org)
                .or_else(|| team.then(|| s.org.as_ref().map(|o| o.m.key())).flatten());
            let org = org.filter(|_| !outlook);
            (org.clone(), org.is_some())
        };
        let shared_space = match (&shared_org, need) {
            (Some(k), true) => self.ensure_calendar(k, cx),
            _ => None,
        };
        let Some(s) = self.session() else { return };
        let me = shared_space.and_then(|sp| s.org_of(sp).and_then(|o| o.me()).map(|m| m.id));
        let my_member = s.org.as_ref().and_then(|o| o.me()).map(|m| m.id);
        let Some(f) = s.agenda.form.as_mut() else {
            return;
        };
        let title = f.title.read(cx).value().trim().to_string();
        if title.is_empty() {
            f.error = Some(tr(NO_TITLE).into());
            // D-264: the keyboard goes to the title.
            let st = f.title.clone();
            if let Some(w) = window.as_deref_mut() {
                st.update(cx, |i, cx| i.focus(w, cx));
            }
            cx.notify();
            return;
        }
        if f.kind == FormKind::Event && !f.all_day && f.end <= f.start {
            f.error = Some(tr("The end comes before the start").into());
            cx.notify();
            return;
        }
        // From a page of the Library: its day and its length, to place it (D-154).
        if f.require_when && f.kind == FormKind::Task {
            if f.day.is_none() {
                f.error = Some(tr("Choose its day, to place it in the calendar").into());
                cx.notify();
                return;
            }
            if f.duration == 0 {
                f.error = Some(tr("Choose how long it takes").into());
                cx.notify();
                return;
            }
        }
        let (page, link_block) = (f.page, f.link_block.clone());
        let notes = f.notes.read(cx).value().to_string();
        let pending_sub = f.sub_box.read(cx).value().trim().to_string();
        let home = s.vault.home_space();
        let now = cleis_core::now();
        // Shared with members but no calendar yet, and not mine to make: kept here.
        let fallback = need && shared_space.is_none();
        let space = shared_space.unwrap_or(home);
        let mut moved_from: Option<(Option<EventId>, Option<TaskId>)> = None;
        // 03/12/2026: an event saved as a task (or a task as an event): the new one made, the
        // first erased (Ctrl+Z puts it back).
        let converted: Option<(Option<EventId>, Option<TaskId>)> = match f.kind {
            FormKind::Task => f.event.as_ref().map(|e| (Some(e.id), None)),
            FormKind::Event => f.task.as_ref().map(|k| (None, Some(k.id))),
        };
        let mut saved_task: Option<TaskId> = None;
        let mut saved_event: Option<EventId> = None;
        let own = match (&f.event, &f.task) {
            (Some(e), _) => Some(Detail::Event(e.id)),
            (_, Some(k)) => Some(Detail::Task(k.id)),
            _ => None,
        };
        let inline_of = own.filter(|_| f.inline.is_some());
        let mut pending_link: Option<(cleis_core::PageId, String, TaskId)> = None;
        let mut step = UndoStep::default();
        match converted {
            Some((Some(e), _)) => step.events.push((e, f.event.clone())),
            Some((_, Some(k))) => step.tasks.push((k, f.task.clone())),
            _ => {}
        }
        let result: Result<(), String> = match f.kind {
            FormKind::Event => (|| {
                let from_task = converted.is_some();
                let mut e = f
                    .event
                    .clone()
                    .filter(|_| !from_task)
                    .unwrap_or_else(|| Event {
                        space,
                        author: me,
                        created: now,
                        ..Default::default()
                    });
                // Moving between the personal vault and a calendar makes a new record (the old
                // one is erased): no copy is left behind on either side.
                step.events.push((e.id, f.event.clone()));
                if e.space != space {
                    moved_from = Some((Some(e.id), None));
                    e.id = EventId::new();
                    e.space = space;
                    e.author = me.or(e.author);
                    step.events.push((e.id, None));
                }
                let span = (e.end_day - e.day).max(0);
                let day = f.day.unwrap_or_else(today);
                e.title = title.clone();
                e.notes = notes.clone();
                e.day = day;
                e.end_day = day + span;
                e.start = (!f.all_day).then_some(f.start);
                e.end = (!f.all_day).then_some(f.end);
                e.repeat = f.repeat;
                e.people = f.people.clone();
                e.team = f.team;
                e.colour = f.colour;
                e.reminder = f.reminder;
                e.invite = f.invite;
                e.private = f.private;
                e.page = page;
                e.updated = now;
                // An Outlook calendar chosen: sent at the next reading (D-163).
                match (&f.outside, e.outside.as_mut()) {
                    (Some(k), Some(r)) if r.calendar == *k => r.teams = f.teams,
                    (Some(k), _) => {
                        e.outside = Some(cleis_core::outside::OutsideRef {
                            calendar: k.clone(),
                            teams: f.teams,
                            ..Default::default()
                        })
                    }
                    (None, _) => {}
                }
                s.vault.put_event(&e).map_err(|x| x.to_string())?;
                saved_event = Some(e.id);
                match s.agenda.events.iter_mut().find(|x| x.id == e.id) {
                    Some(x) => *x = e,
                    None => s.agenda.events.push(e),
                }
                Ok(())
            })(),
            FormKind::Task => (|| {
                let from_event = converted.is_some();
                let mut k = f
                    .task
                    .clone()
                    .filter(|_| !from_event)
                    .unwrap_or_else(|| Task {
                        space,
                        author: me,
                        created: now,
                        ..Default::default()
                    });
                step.tasks.push((k.id, f.task.clone()));
                if k.space != space {
                    moved_from = Some((None, Some(k.id)));
                    k.id = TaskId::new();
                    k.space = space;
                    k.author = me.or(k.author);
                    step.tasks.push((k.id, None));
                }
                k.title = title.clone();
                k.notes = notes.clone();
                k.day = f.day;
                // 07/12/2026: End date chosen in the date menu (a span dragged before is kept
                // there too, read into `until` when the form opened).
                k.end_day = f.until.filter(|e| f.day.is_some_and(|d| *e > d));
                k.time = f.time;
                k.duration = (f.duration > 0).then_some(f.duration);
                k.repeat = f.repeat;
                k.assignees = f.people.clone();
                k.named = f.named.clone();
                // D-184: a new task with no one chosen is its author's (their face on the card),
                // as from a project page.
                if f.task.is_none()
                    && k.assignees.is_empty()
                    && k.named.is_empty()
                    && let Some(m) = me.or(my_member)
                {
                    k.assignees = vec![Person::Member(m)];
                }
                k.colour = f.colour;
                k.reminder = f.reminder;
                k.page = page;
                // Mockup 72a: its subtasks, with the one still in the box.
                k.subtasks = f.subtasks.clone();
                if !pending_sub.is_empty() {
                    k.subtasks.push(Subtask {
                        title: pending_sub.clone(),
                        done: false,
                    });
                }
                k.updated = now;
                s.vault.put_task(&k).map_err(|x| x.to_string())?;
                saved_task = Some(k.id);
                match s.agenda.tasks.iter_mut().find(|x| x.id == k.id) {
                    Some(x) => *x = k,
                    None => s.agenda.tasks.push(k),
                }
                Ok(())
            })(),
        };
        match result {
            Ok(()) => {
                if let Some((e, k)) = converted {
                    if let Some(e) = e {
                        let _ = s.vault.purge_event(e);
                        s.agenda.events.retain(|x| x.id != e);
                    }
                    if let Some(k) = k {
                        let _ = s.vault.purge_task(k);
                        s.agenda.tasks.retain(|x| x.id != k);
                    }
                }
                if !f.editing() || converted.is_some() {
                    s.prefs.calendar.last_new = match f.kind {
                        FormKind::Task => "task",
                        FormKind::Event => "event",
                    }
                    .into();
                    // 03/12/2026: the calendar a new event went to is the next one's default
                    // (the same choice as Settings › Calendar › New events).
                    if f.kind == FormKind::Event {
                        s.prefs.calendar.new_in = f.outside.clone();
                    }
                    let _ = s.vault.set_preferences(&mut s.prefs);
                }
                if let Some((e, k)) = moved_from {
                    if let Some(e) = e {
                        let _ = s.vault.purge_event(e);
                        s.agenda.events.retain(|x| x.id != e);
                    }
                    if let Some(k) = k {
                        let _ = s.vault.purge_task(k);
                        s.agenda.tasks.retain(|x| x.id != k);
                    }
                }
                let editing = f.editing();
                s.agenda.redo.clear();
                s.agenda.undo.push(step);
                if let (Some(p), Some(b), Some(k)) = (page, link_block.clone(), saved_task) {
                    pending_link = Some((p, b, k));
                }
                s.agenda.form = None;
                s.calendar = None;
                s.agenda.mirror_dirty = true;
                s.toast = Some(if fallback {
                    tr("Saved in your calendar: an admin opens the organization's calendar first")
                        .into()
                } else if editing {
                    tr("Saved").into()
                } else {
                    tr("Created").into()
                });
                // The keyboard back to the window: Ctrl+Z, the shortcuts.
                let focus = s.main_focus.clone();
                if let Some(w) = window {
                    w.focus(&focus, cx);
                }
                // Mockup 81c-A: a line of the card saved, the card stays on it (a new id when
                // it changed calendar), with no toast.
                if let Some(own) = inline_of {
                    if s.agenda.detail == Some(own) {
                        if let Some(k) = saved_task {
                            s.agenda.detail = Some(Detail::Task(k));
                        }
                        if let Some(e) = saved_event {
                            s.agenda.detail = Some(Detail::Event(e));
                        }
                        s.agenda.detail_boxes = None;
                    }
                    s.toast = None;
                }
            }
            Err(e) => {
                if let Some(f) = s.agenda.form.as_mut() {
                    f.error = Some(crate::i18n::tr_dynamic(&e).into());
                }
            }
        }
        // A task box of a page made a task of the calendar: the box points at it.
        if let Some((p, b, k)) = pending_link {
            let key = format!("task:{k}");
            self.lib_change(p, |d| d.set_target(&b, Some(&key)), cx);
        }
        cx.notify();
    }

    /// From a page of the Library (D-154): the task form, its day and its length asked for, the
    /// task belonging to the page (and shown by `block`, a task box of it).
    pub fn page_task_form(
        &mut self,
        page: cleis_core::PageId,
        title: &str,
        block: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.show_form(FormKind::Task, None, None, None, window, cx);
        let t = title.to_owned();
        if let Some(f) = self.session().and_then(|s| s.agenda.form.as_mut()) {
            f.page = Some(page);
            f.link_block = block;
            f.require_when = true;
            f.day = None;
            let input = f.title.clone();
            if !t.is_empty() {
                input.update(cx, |i, cx| i.set_value(t, window, cx));
            }
        }
        if let Some(s) = self.session() {
            s.ctx = None;
        }
        cx.notify();
    }

    /// Deletes the event or task of the form (no trash for them: asked in the form itself).
    fn delete_form(&mut self, cx: &mut Context<Self>) {
        let Some(f) = self.session().and_then(|s| s.agenda.form.take()) else {
            return;
        };
        if let Some(s) = self.session() {
            s.calendar = None;
        }
        self.delete_work(f.event.map(|e| e.id), f.task.map(|k| k.id), cx);
    }

    pub(crate) fn save_task(
        &mut self,
        id: TaskId,
        f: impl FnOnce(&mut Task),
        cx: &mut Context<Self>,
    ) {
        self.remember(vec![], vec![id]);
        let Some(s) = self.session() else { return };
        let Some(k) = s.agenda.tasks.iter_mut().find(|k| k.id == id) else {
            return;
        };
        f(k);
        k.updated = cleis_core::now();
        if let Err(e) = s.vault.put_task(k) {
            s.toast = Some(crate::trf!("Not saved: {}", e).into());
        }
        cx.notify();
    }

    pub fn toggle_task(&mut self, id: TaskId, cx: &mut Context<Self>) {
        self.save_task(
            id,
            |k| {
                k.done = match k.done {
                    Some(_) => None,
                    None => Some(cleis_core::now()),
                }
            },
            cx,
        )
    }

    pub(crate) fn toggle_subtask(&mut self, id: TaskId, i: usize, cx: &mut Context<Self>) {
        self.save_task(
            id,
            |k| {
                if let Some(st) = k.subtasks.get_mut(i) {
                    st.done = !st.done;
                }
            },
            cx,
        )
    }

    fn remove_subtask(&mut self, id: TaskId, i: usize, cx: &mut Context<Self>) {
        self.save_task(
            id,
            |k| {
                if i < k.subtasks.len() {
                    k.subtasks.remove(i);
                }
            },
            cx,
        )
    }

    /// A left click on a card or a row: its detail on the right (in My Tasks for a task when
    /// that window is open); a second click closes it.
    pub fn show_work(
        &mut self,
        event: Option<EventId>,
        task: Option<TaskId>,
        cx: &mut Context<Self>,
    ) {
        let Some(s) = self.session() else { return };
        let want = event.map(Detail::Event).or(task.map(Detail::Task));
        s.agenda.detail = if s.agenda.detail == want { None } else { want };
        s.agenda.subtask = None;
        cx.notify();
    }

    /// Ctrl+click or Shift+click on a card (D-167): added to the cards picked, or taken out; the
    /// card shown joins them. The keyboard goes to the calendar (Del, Ctrl+D, Esc).
    pub fn pick_work(
        &mut self,
        event: Option<EventId>,
        task: Option<TaskId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(s) = self.session() else { return };
        if s.agenda.several.is_empty() {
            match s.agenda.detail.take() {
                Some(Detail::Event(e)) => s.agenda.several.push((Some(e), None)),
                Some(Detail::Task(k)) => s.agenda.several.push((None, Some(k))),
                None => {}
            }
        }
        let key = (event, task);
        if let Some(i) = s.agenda.several.iter().position(|x| *x == key) {
            s.agenda.several.remove(i);
        } else {
            s.agenda.several.push(key);
        }
        s.agenda.detail = None;
        let focus = s.main_focus.clone();
        window.focus(&focus, cx);
        cx.notify();
    }

    pub fn clear_picks(&mut self, cx: &mut Context<Self>) {
        if let Some(s) = self.session()
            && !s.agenda.several.is_empty()
        {
            s.agenda.several.clear();
            cx.notify();
        }
    }

    /// The cards picked, deleted or duplicated together: one Ctrl+Z takes it all back.
    pub fn picked_do(&mut self, delete: bool, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let picks = std::mem::take(&mut s.agenda.several);
        let before = s.agenda.undo.len();
        for (e, k) in &picks {
            if delete {
                self.delete_work(*e, *k, cx);
            } else {
                self.duplicate_work(*e, *k, cx);
            }
        }
        let Some(s) = self.session() else { return };
        // The steps made one by one, merged into one.
        if s.agenda.undo.len() > before + 1 {
            let mut all = UndoStep::default();
            for st in s.agenda.undo.drain(before..) {
                all.events.extend(st.events);
                all.tasks.extend(st.tasks);
                all.trashed_events.extend(st.trashed_events);
                all.trashed_tasks.extend(st.trashed_tasks);
            }
            s.agenda.undo.push(all);
        }
        let n = picks.len();
        s.toast = Some(if delete {
            crate::trf!("{} deleted · Ctrl+Z to undo", n).into()
        } else {
            crate::trf!("{} duplicated", n).into()
        });
        cx.notify();
    }

    /// A click in the void of the calendar: the card shown closes (30/11/2026).
    pub fn close_work_detail(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        // The click that ends a rectangle keeps what it picked (D-184).
        if crate::marquee::just_drawn(s) {
            return;
        }
        if !s.agenda.several.is_empty() {
            s.agenda.several.clear();
            cx.notify();
        }
        if s.agenda.detail.is_some() {
            s.agenda.detail = None;
            s.agenda.subtask = None;
            cx.notify();
        }
    }

    fn select_task(&mut self, id: TaskId, _window: &mut Window, cx: &mut Context<Self>) {
        if let Some(s) = self.session() {
            s.agenda.task = if s.agenda.task == Some(id) {
                None
            } else {
                Some(id)
            };
            s.agenda.subtask = None;
        }
        cx.notify();
    }

    /// The box of a new subtask, under the others: Enter adds it and leaves the box for the
    /// next; Escape or an empty Enter closes it.
    fn start_subtask(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(tr("New subtask")));
        input.update(cx, |i, cx| i.focus(window, cx));
        let sub = cx.subscribe_in(&input, window, |this: &mut CleisApp, st, ev, window, cx| {
            if !matches!(ev, InputEvent::PressEnter { .. }) {
                return;
            }
            let text = st.read(cx).value().trim().to_string();
            let Some(id) = this.session().and_then(|s| match s.agenda.detail {
                Some(Detail::Task(k)) => Some(k),
                _ => s.agenda.task,
            }) else {
                return;
            };
            if text.is_empty() {
                if let Some(s) = this.session() {
                    s.agenda.subtask = None;
                }
                cx.notify();
                return;
            }
            this.save_task(
                id,
                |k| {
                    k.subtasks.push(Subtask {
                        title: text,
                        done: false,
                    })
                },
                cx,
            );
            st.update(cx, |i, cx| i.set_value("", window, cx));
        });
        if let Some(s) = self.session() {
            s.agenda.subtask = Some((input, sub));
        }
        cx.notify();
    }

    /// Mockup 72a: Enter in the form's subtask box adds it under the others; the box stays.
    fn form_add_subtask(
        &mut self,
        st: Entity<InputState>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let text = st.read(cx).value().trim().to_string();
        if text.is_empty() {
            return;
        }
        if let Some(f) = self.session().and_then(|s| s.agenda.form.as_mut()) {
            f.subtasks.push(Subtask {
                title: text,
                done: false,
            });
        }
        st.update(cx, |i, cx| i.set_value("", window, cx));
        cx.notify();
    }

    /// Keeps what `events` and `tasks` are now, for Ctrl+Z (`None`: not there yet).
    pub fn remember(&mut self, events: Vec<EventId>, tasks: Vec<TaskId>) {
        let Some(s) = self.session() else { return };
        let ui = &mut s.agenda;
        let step = UndoStep {
            events: events
                .into_iter()
                .map(|id| (id, ui.events.iter().find(|e| e.id == id).cloned()))
                .collect(),
            tasks: tasks
                .into_iter()
                .map(|id| (id, ui.tasks.iter().find(|k| k.id == id).cloned()))
                .collect(),
            ..Default::default()
        };
        ui.redo.clear();
        ui.undo.push(step);
        if ui.undo.len() > 100 {
            ui.undo.remove(0);
        }
    }

    /// Ctrl+Z on the Calendar: the last change undone, each record put back as it was (live,
    /// in the trash, or erased when it had just been made); `redo`: Ctrl+Shift+Z / Ctrl+Y, the
    /// last undo made again. `false`: nothing to do.
    pub fn agenda_undo(&mut self, redo: bool, cx: &mut Context<Self>) -> bool {
        let Some(s) = self.session() else {
            return false;
        };
        let step = if redo {
            s.agenda.redo.pop()
        } else {
            s.agenda.undo.pop()
        };
        let Some(step) = step else {
            return false;
        };
        let mut back = UndoStep::default();
        let mut failed = None;
        for (id, target) in step.events.into_iter().rev() {
            let live = s.agenda.events.iter().find(|e| e.id == id).cloned();
            let binned = s.agenda.trash_events.iter().find(|e| e.id == id).cloned();
            if live.is_none() && binned.is_some() {
                back.trashed_events.push(id);
            }
            back.events.push((id, live.clone().or(binned.clone())));
            s.agenda.events.retain(|e| e.id != id);
            s.agenda.trash_events.retain(|e| e.id != id);
            let to_bin = step.trashed_events.contains(&id);
            let r = match target {
                Some(mut e) => {
                    e.updated = cleis_core::now();
                    if binned.is_some() {
                        let _ = s.vault.restore_event(id);
                    }
                    let mut r = s.vault.put_event(&e).map(|_| ());
                    if to_bin {
                        r = r.and(s.vault.delete_event(id).map(|_| ()));
                        s.agenda.trash_events.push(e);
                    } else {
                        s.agenda.events.push(e);
                    }
                    r
                }
                None => s.vault.purge_event(id).map(|_| ()),
            };
            failed = failed.or(r.err());
        }
        for (id, target) in step.tasks.into_iter().rev() {
            let live = s.agenda.tasks.iter().find(|k| k.id == id).cloned();
            let binned = s.agenda.trash_tasks.iter().find(|k| k.id == id).cloned();
            if live.is_none() && binned.is_some() {
                back.trashed_tasks.push(id);
            }
            back.tasks.push((id, live.clone().or(binned.clone())));
            s.agenda.tasks.retain(|k| k.id != id);
            s.agenda.trash_tasks.retain(|k| k.id != id);
            let to_bin = step.trashed_tasks.contains(&id);
            let r = match target {
                Some(mut k) => {
                    k.updated = cleis_core::now();
                    if binned.is_some() {
                        let _ = s.vault.restore_task(id);
                    }
                    let mut r = s.vault.put_task(&k).map(|_| ());
                    if to_bin {
                        r = r.and(s.vault.delete_task(id).map(|_| ()));
                        s.agenda.trash_tasks.push(k);
                    } else {
                        s.agenda.tasks.push(k);
                    }
                    r
                }
                None => s.vault.purge_task(id).map(|_| ()),
            };
            failed = failed.or(r.err());
        }
        for (id, target) in step.groups {
            let now = s.agenda.groups.iter().find(|g| g.id == id).cloned();
            back.groups.push((id, now));
            s.agenda.groups.retain(|g| g.id != id);
            let r = match target {
                Some(g) => {
                    let r = match g.space {
                        Some(sp) => s.vault.put_group(sp, &g),
                        None => Ok(()),
                    };
                    if !s.prefs.calendar.groups.contains(&id) {
                        s.prefs.calendar.groups.push(id);
                    }
                    s.agenda.groups.push(g);
                    r
                }
                None => {
                    s.prefs.calendar.groups.retain(|g| *g != id);
                    s.vault.purge_group(id).map(|_| ())
                }
            };
            let _ = s.vault.set_preferences(&mut s.prefs);
            failed = failed.or(r.err());
        }
        for ((event, me, space), target) in step.replies {
            let now = s
                .agenda
                .replies
                .iter()
                .find(|x| x.event == event && x.member == me)
                .cloned();
            back.replies.push(((event, me, space), now));
            s.agenda
                .replies
                .retain(|x| !(x.event == event && x.member == me));
            let r = match target {
                Some(r) => {
                    let w = s.vault.put_reply(space, &r);
                    s.agenda.replies.push(r);
                    w
                }
                None => s.vault.purge_reply(event, me).map(|_| ()),
            };
            failed = failed.or(r.err());
        }
        for (key, target) in step.outside {
            let cals = &mut s.prefs.calendar.outside;
            let now = cals
                .iter()
                .position(|c| c.key == key)
                .map(|i| (i, cals[i].clone()));
            back.outside.push((key.clone(), now));
            cals.retain(|c| c.key != key);
            if let Some((i, c)) = target {
                cals.insert(i.min(cals.len()), c);
            }
            let _ = s.vault.set_preferences(&mut s.prefs);
        }
        // Undone in reverse: the step made the other way goes back in the same order.
        back.events.reverse();
        back.tasks.reverse();
        if redo {
            s.agenda.undo.push(back);
        } else {
            s.agenda.redo.push(back);
        }
        if s.agenda
            .task
            .is_some_and(|id| !s.agenda.tasks.iter().any(|k| k.id == id))
        {
            s.agenda.task = None;
        }
        if let Some(d) = s.agenda.detail {
            let gone = match d {
                Detail::Event(id) => !s.agenda.events.iter().any(|e| e.id == id),
                Detail::Task(id) => !s.agenda.tasks.iter().any(|k| k.id == id),
            };
            if gone {
                s.agenda.detail = None;
            }
        }
        s.agenda.mirror_dirty = true;
        s.toast = Some(match (failed, redo) {
            (None, false) => tr("Undone").into(),
            (None, true) => tr("Redone").into(),
            (Some(e), _) => crate::trf!("Not saved: {}", e).into(),
        });
        cx.notify();
        true
    }

    /// A copy of an event or a task, the same day (D-161); Ctrl+Z takes it away.
    pub fn duplicate_work(
        &mut self,
        event: Option<EventId>,
        task: Option<TaskId>,
        cx: &mut Context<Self>,
    ) {
        let Some(s) = self.session() else { return };
        let now = cleis_core::now();
        let made = if let Some(id) = event {
            let Some(mut e) = s.agenda.events.iter().find(|e| e.id == id).cloned() else {
                return;
            };
            e.id = EventId::new();
            e.updated = now;
            let nid = e.id;
            let r = s.vault.put_event(&e);
            s.agenda.events.push(e);
            r.map(|()| (vec![nid], vec![]))
        } else if let Some(id) = task {
            let Some(mut k) = s.agenda.tasks.iter().find(|k| k.id == id).cloned() else {
                return;
            };
            k.id = TaskId::new();
            k.updated = now;
            k.done = None;
            let nid = k.id;
            let r = s.vault.put_task(&k);
            s.agenda.tasks.push(k);
            r.map(|()| (vec![], vec![nid]))
        } else {
            return;
        };
        match made {
            Ok((ev, tk)) => {
                // What was there before: nothing (Ctrl+Z erases the copy).
                if let Some(s) = self.session() {
                    s.agenda.redo.clear();
                    s.agenda.undo.push(UndoStep {
                        events: ev.into_iter().map(|id| (id, None)).collect(),
                        tasks: tk.into_iter().map(|id| (id, None)).collect(),
                        ..Default::default()
                    });
                    s.agenda.mirror_dirty = true;
                    s.toast = Some(tr("Duplicated").into());
                }
            }
            Err(e) => {
                if let Some(s) = self.session() {
                    s.toast = Some(crate::trf!("Not saved: {}", e).into());
                }
            }
        }
        cx.notify();
    }

    /// The calendar's search box, made once the window is at hand (D-161).
    pub fn ensure_cal_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        if s.tab != crate::app::Tab::Calendar || s.agenda.search.is_some() {
            return;
        }
        let st = cx.new(|cx| InputState::new(window, cx).placeholder(tr("Search")));
        let sub = cx.subscribe_in(&st, window, |this, input, ev: &InputEvent, _, cx| {
            if let InputEvent::Change = ev {
                let q = input.read(cx).value().to_string();
                if let Some(s) = this.session() {
                    s.agenda.query = q;
                }
                cx.notify();
            }
        });
        if let Some(s) = self.session() {
            s.agenda.search = Some((st, sub));
        }
    }

    /// A result of the search: its day shown, its card opened; the search stays.
    pub fn open_found(
        &mut self,
        day: i64,
        event: Option<EventId>,
        task: Option<TaskId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(s) = self.session() {
            s.agenda.query.clear();
            s.agenda.detail = event.map(Detail::Event).or(task.map(Detail::Task));
        }
        if let Some(st) = self
            .session()
            .and_then(|s| s.agenda.search.as_ref().map(|(st, _)| st.clone()))
        {
            st.update(cx, |st, cx| st.set_value("", window, cx));
        }
        if day != i64::MAX {
            self.go_to(day, cx);
        }
        cx.notify();
    }

    /// Keys of the Calendar tab while nothing types: E and T in "+ New ▾".
    pub fn agenda_key(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        // Mockup 81c-A: Enter saves the line of the card being edited.
        if key == "enter"
            && self.session().is_some_and(|s| {
                s.tab == crate::app::Tab::Calendar
                    && s.agenda.form.as_ref().is_some_and(|f| f.inline.is_some())
            })
        {
            self.commit_line(Some(window), cx);
            return true;
        }
        let open = self
            .session()
            .is_some_and(|s| s.tab == crate::app::Tab::Calendar && s.agenda.new_menu);
        if !open {
            return false;
        }
        match key {
            "e" => self.open_new_on(FormKind::Event, None, window, cx),
            "t" => self.open_new_on(FormKind::Task, None, window, cx),
            _ => return false,
        }
        true
    }
}

// ---------- Settings › Calendar ----------

/// Mockup Settings-Calendar, what lot 1 holds: the week (weekends, a task's duration) and the
/// layers From Cleis. The organization's calendar and other calendars come with lot 2.
pub fn settings_page(s: &Session, t: &Tokens, cx: &mut Context<CleisApp>) -> Div {
    use cleis_core::work::Share;
    let p = &s.prefs.calendar;
    let toggle_row = |id: &'static str,
                      ico: Option<&'static str>,
                      label: &'static str,
                      on: bool,
                      first: bool,
                      f: fn(&mut cleis_core::settings::CalendarPrefs),
                      cx: &mut Context<CleisApp>| {
        row(t, first)
            .when_some(ico, |d, i| d.child(icon(i, 14., t.text_muted)))
            .child(div().flex_1().min_w_0().child(tr(label)))
            .child(
                switch(id, t, on)
                    .on_click(cx.listener(move |this, _, _, cx| this.calendar_prefs(f, cx)))
                    .test_support(),
            )
    };
    let shares = [
        (Share::Members, "Members"),
        (Share::Busy, "Busy times only"),
        (Share::Nobody, "Nobody"),
    ];
    let mut share = SegBox::new("set-share");
    for (i, (v, label)) in shares.into_iter().enumerate() {
        share = share.opt(
            seg_button(
                ["set-share-members", "set-share-busy", "set-share-nobody"][i],
                t,
                label,
                p.share == v,
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.calendar_prefs_with(move |p| p.share = v, cx);
                this.publish_mirrors(cx);
            }))
            .test_support(),
            p.share == v,
        );
    }
    let share = share.build(t);
    let mut outs = super::outside::settings_sections(s, t, cx);
    div()
        .flex()
        .flex_col()
        .gap(px(16.))
        .child(
            div()
                .text_size(TEXT_XL)
                .line_height(px(26.))
                .font_weight(W_STRONG)
                .child(tr("Calendar")),
        )
        // D-249: Week beside the way to the accounts (small cards two by two).
        .child({
            let week = section(t).child(section_title(t, "Week")).child(toggle_row(
                "set-weekends",
                None,
                "Show weekends",
                p.weekends,
                true,
                |p| p.weekends = !p.weekends,
                cx,
            ));
            match outs.is_empty() {
                true => week,
                false => crate::ui::two(week, outs.remove(0)),
            }
        })
        .when(s.org.is_some(), |d| {
            d.child(
                section(t)
                    .child(section_title(t, "My calendar on other screens"))
                    .child(
                        row(t, true)
                            .child(
                                div()
                                    .id("set-share-label")
                                    .flex_1()
                                    .child(tr("Who can show it"))
                                    .tooltip(tip(tr(
                                        "Members tick you under People; private events stay hidden",
                                    ))),
                            )
                            .child(share),
                    ),
            )
        })
        .child({
            // Off here: out of the sidebar's list and of the calendar (30/11/2026).
            let layer = |id: String,
                         ico: gpui_kit::AnyElement,
                         label: String,
                         key: String,
                         first: bool,
                         cx: &mut Context<CleisApp>| {
                let on = !p.off.contains(&key);
                row(t, first)
                    .child(ico)
                    .child(div().flex_1().min_w_0().truncate().child(label))
                    .child(
                        switch(SharedString::from(id), t, on)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let key = key.clone();
                                this.calendar_prefs_with(
                                    move |p| {
                                        if !p.off.remove(&key) {
                                            p.off.insert(key.clone());
                                        } else if key == "renewals" {
                                            p.renewals = true;
                                        } else if key == "birthdays" {
                                            p.birthdays = true;
                                        } else {
                                            p.tables.insert(key);
                                        }
                                    },
                                    cx,
                                )
                            }))
                            .test_support(),
                    )
            };
            let mut sec = section(t)
                .child(section_title(t, "From Cleis"))
                .child(layer(
                    "set-renewals".into(),
                    icon("key", 14., t.text_muted).into_any_element(),
                    tr("Renewals").into(),
                    "renewals".into(),
                    true,
                    cx,
                ))
                .child(layer(
                    "set-birthdays".into(),
                    icon("gift", 14., t.text_muted).into_any_element(),
                    tr("Birthdays").into(),
                    "birthdays".into(),
                    false,
                    cx,
                ));
            for (id, name, _) in dated_tables(s) {
                let ic = s.library.nodes.get(&id).and_then(|n| n.meta.icon.clone());
                sec = sec.child(layer(
                    format!("set-table-{id}"),
                    super::library::page_icon(
                        t,
                        ic.as_deref(),
                        cleis_core::library::NodeKind::Table,
                        14.,
                    )
                    .into_any_element(),
                    name,
                    format!("table:{id}"),
                    false,
                    cx,
                ));
            }
            sec
        })
        .children(outs)
}

/// Where a project typed in the form goes: the table its projects are in (one named like
/// "Projects" first), if the Library has one.
pub fn project_table(s: &Session) -> Option<cleis_core::PageId> {
    let mut tables: Vec<cleis_core::PageId> = super::page_blocks::projects(s, "")
        .into_iter()
        .filter_map(|(row, _, _, _)| s.library.nodes.get(&row)?.meta.parent)
        .collect();
    tables.dedup();
    tables
        .iter()
        .copied()
        .find(|t| {
            cleis_core::text::fold(&super::library::title_of(&s.library, *t)).contains("project")
        })
        .or_else(|| tables.first().copied())
}

#[cfg(test)]
mod tests {
    use super::swept;

    #[test]
    fn sweeps_cover_whole_hours() {
        // 09:15 → 10:20: 09:00 to 11:00, either way.
        assert_eq!(swept(9 * 60 + 15, 10 * 60 + 15), (9 * 60, 11 * 60));
        assert_eq!(swept(10 * 60 + 15, 9 * 60 + 15), (9 * 60, 11 * 60));
        // Within one hour: that hour.
        assert_eq!(swept(14 * 60, 14 * 60 + 45), (14 * 60, 15 * 60));
        // The last hour ends at midnight.
        assert_eq!(swept(23 * 60 + 45, 23 * 60 + 45), (23 * 60, 24 * 60));
    }
}
