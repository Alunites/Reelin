//! Back and forward through the views (27/11/2026): the mouse's side buttons, Alt+← / Alt+→
//! (⌘[ / ⌘] on macOS), as in a browser or a file manager. A view is the tab, the settings page,
//! what the vault or the contacts show, and the item or contact open in the panel. In the
//! Calendar (09/12/2026, user's request): its view and span, the days shown, the card or task
//! open, the calendar shown alone, and its menus and form, opened again or closed.

use crate::app::{CleisApp, Filter, Scope, Session, Tab};
use cleis_core::{ContactId, EntryId};
use gpui_kit::{Context, NavigationDirection};
use std::time::{Duration, Instant};

/// How many views are kept behind.
const DEPTH: usize = 50;
/// Selections closer than this (the arrow keys going down the list) are one step.
const BURST: Duration = Duration::from_millis(800);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct View {
    tab: Tab,
    settings_page: &'static str,
    filter: Filter,
    scope: Scope,
    selected: Option<EntryId>,
    contact: Option<ContactId>,
    /// The Library's page open, and what it shows (D-153).
    page: Option<cleis_core::PageId>,
    lib_mode: crate::screens::library::LibMode,
    cal: Cal,
    /// Audit of 09/12 (bug 2): what else a click changes and Back must bring back.
    more: More,
}

/// The other things shown (10/12/2026): the Contacts' list and filters, Health's report,
/// Activity's filters, the Library's file viewer, a table's view, the folder a block browses.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
struct More {
    contacts: crate::screens::contacts::ContactFilter,
    picks: crate::screens::contacts::ContactPicks,
    health: (
        Option<crate::app::Scope>,
        Option<cleis_core::SpaceId>,
        crate::screens::health::IssueKind,
    ),
    log: (
        Option<cleis_core::MemberId>,
        Option<cleis_core::org::Action>,
        Option<cleis_core::SpaceId>,
        Option<u32>,
    ),
    viewer: Option<cleis_core::PageId>,
    table_view: Option<String>,
    browsing: Vec<(String, cleis_core::PageId)>,
}

impl More {
    fn of(s: &Session) -> Self {
        let h = &s.health;
        let log = s
            .org
            .as_ref()
            .map(|o| {
                let u = &o.ui;
                (u.log_member, u.log_action, u.log_space, u.log_days)
            })
            .unwrap_or_default();
        let mut browsing: Vec<_> = s
            .library
            .files
            .browsing
            .iter()
            .map(|(k, v)| (k.clone(), *v))
            .collect();
        browsing.sort();
        Self {
            contacts: s.contacts_ui.filter.clone(),
            picks: s.contacts_ui.picks.clone(),
            health: (h.vault.clone(), h.space, h.only),
            log,
            viewer: s.library.files.viewer.as_ref().map(|v| v.file),
            table_view: s
                .library
                .open
                .and_then(|p| s.prefs.library.views.get(&p.to_string()).cloned()),
            browsing,
        }
    }

    /// Back in this state; returns the file to open again, if the viewer was showing one.
    fn restore(&self, s: &mut Session) -> Option<cleis_core::PageId> {
        s.contacts_ui.filter = self.contacts.clone();
        s.contacts_ui.picks = self.picks.clone();
        let h = &mut s.health;
        (h.vault, h.space, h.only) = (self.health.0.clone(), self.health.1, self.health.2);
        if let Some(o) = s.org.as_mut() {
            let u = &mut o.ui;
            (u.log_member, u.log_action, u.log_space, u.log_days) = self.log;
        }
        if let (Some(p), Some(v)) = (s.library.open, self.table_view.as_ref())
            && s.prefs.library.views.get(&p.to_string()) != Some(v)
        {
            s.prefs.library.views.insert(p.to_string(), v.clone());
        }
        s.library.files.browsing = self
            .browsing
            .iter()
            .filter(|(_, f)| s.library.nodes.contains_key(f))
            .cloned()
            .collect();
        let shown = s.library.files.viewer.as_ref().map(|v| v.file);
        if self.viewer.is_none() && shown.is_some() {
            s.library.files.viewer = None;
        }
        self.viewer
            .filter(|f| shown != Some(*f) && s.library.nodes.contains_key(f))
    }
}

/// What the Calendar shows, for back and forward.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
struct Cal {
    view: String,
    span: String,
    day: i64,
    detail: Option<crate::screens::agenda::Detail>,
    task: Option<cleis_core::TaskId>,
    solo: Option<crate::screens::agenda::Solo>,
    panel: bool,
    new_menu: bool,
    share_menu: bool,
    bell: bool,
    form: bool,
}

impl Cal {
    fn of(s: &Session) -> Self {
        let a = &s.agenda;
        Self {
            view: s.prefs.calendar.view.clone(),
            span: s.prefs.calendar.span.clone(),
            day: a.day,
            detail: a.detail,
            task: a.task,
            solo: a.solo.clone(),
            panel: s.prefs.calendar.panel,
            new_menu: a.new_menu,
            share_menu: a.share_menu,
            bell: a.bell,
            form: a.form.is_some(),
        }
    }

    /// Back in this state: the views, days and panels as they were, the menus and the form
    /// opened or closed again (a form closed this way waits in `nav_form`).
    fn restore(&self, s: &mut Session) {
        let a = &mut s.agenda;
        a.day = self.day;
        a.detail = self.detail.filter(|d| match d {
            crate::screens::agenda::Detail::Event(id) => a.events.iter().any(|e| e.id == *id),
            crate::screens::agenda::Detail::Task(id) => a.tasks.iter().any(|k| k.id == *id),
        });
        a.task = self.task.filter(|id| a.tasks.iter().any(|k| k.id == *id));
        a.solo = self.solo.clone();
        a.new_menu = self.new_menu;
        a.share_menu = self.share_menu;
        a.bell = self.bell;
        match (self.form, a.form.is_some()) {
            (false, true) => a.nav_form = a.form.take(),
            (true, false) => a.form = a.nav_form.take(),
            _ => {}
        }
        let p = &mut s.prefs.calendar;
        let changed = p.view != self.view || p.span != self.span || p.panel != self.panel;
        p.view = self.view.clone();
        p.span = self.span.clone();
        p.panel = self.panel;
        if changed {
            let mut prefs = s.prefs.clone();
            let _ = s.vault.set_preferences(&mut prefs);
            s.prefs = prefs;
        }
    }
}

impl View {
    fn of(s: &Session) -> Self {
        Self {
            tab: s.tab,
            settings_page: s.settings_page,
            filter: s.filter,
            scope: s.scope.clone(),
            selected: s.selected,
            contact: s.selected_contact,
            page: s.library.open,
            lib_mode: s.library.mode,
            cal: Cal::of(s),
            more: More::of(s),
        }
    }

    /// Only the item or contact open differs.
    fn same_place(&self, o: &Self) -> bool {
        self.tab == o.tab
            && self.settings_page == o.settings_page
            && self.filter == o.filter
            && self.scope == o.scope
            && self.cal == o.cal
            && self.more == o.more
    }
}

#[derive(Default)]
pub struct History {
    back: Vec<View>,
    forward: Vec<View>,
    /// The view seen at the last render.
    seen: Option<View>,
    changed: Option<Instant>,
}

impl History {
    pub fn can_go(&self, dir: NavigationDirection) -> bool {
        match dir {
            NavigationDirection::Back => !self.back.is_empty(),
            NavigationDirection::Forward => !self.forward.is_empty(),
        }
    }
}

/// Called at each render: a view that changed since the last one goes behind.
pub fn track(s: &mut Session) {
    // Audit of 09/12 (bug 3): Health left by any way (Back, Ctrl+F, Change, a link), its
    // passwords shown in clear are masked again.
    if s.tab != Tab::Health && (s.health.reveal_all || !s.health.revealed.is_empty()) {
        s.health.revealed.clear();
        s.health.reveal_all = false;
    }
    let now = View::of(s);
    let h = &mut s.history;
    let Some(seen) = h.seen.replace(now.clone()) else {
        return;
    };
    if seen == now {
        return;
    }
    let burst = h.changed.is_some_and(|t| t.elapsed() < BURST);
    h.changed = Some(Instant::now());
    h.forward.clear();
    // The arrow keys through a list: one step back to where they started.
    if burst && seen.same_place(&now) && h.back.last().is_some_and(|b| b.same_place(&seen)) {
        return;
    }
    h.back.push(seen);
    if h.back.len() > DEPTH {
        h.back.remove(0);
    }
}

impl CleisApp {
    /// One view back or forward. Returns whether there was one.
    pub fn navigate(&mut self, dir: NavigationDirection, cx: &mut Context<Self>) -> bool {
        let Some(s) = self.session() else {
            return false;
        };
        let current = View::of(s);
        let (from, to) = match dir {
            NavigationDirection::Back => (&mut s.history.back, &mut s.history.forward),
            NavigationDirection::Forward => (&mut s.history.forward, &mut s.history.back),
        };
        // A view whose item or contact is gone is passed over to the one before.
        let Some(mut v) = from.pop() else {
            return false;
        };
        to.push(current);
        if v.selected
            .is_some_and(|id| !s.entries.iter().any(|e| e.id == id))
        {
            v.selected = None;
        }
        if v.contact
            .is_some_and(|id| !s.contacts.iter().any(|c| c.id == id))
        {
            v.contact = None;
        }
        // An organization left meanwhile: its scope is no longer there.
        if let Scope::Org(k) = &v.scope
            && !s.all_orgs().any(|o| &o.m.key() == k)
        {
            v.scope = Scope::All;
        }
        s.tab = v.tab;
        s.settings_page = v.settings_page;
        s.filter = v.filter;
        s.scope = v.scope.clone();
        if s.selected != v.selected {
            s.reveal = false;
        }
        s.selected = v.selected;
        s.selected_contact = v.contact;
        if v.page.is_none_or(|p| s.library.nodes.contains_key(&p)) {
            if s.library.open != v.page {
                s.library.editing = None;
                s.library.slash = None;
                s.library.blocks_selected.clear();
            }
            s.library.open = v.page;
            s.library.mode = v.lib_mode;
            if let Some(p) = v.page {
                s.prefs.library.last = Some(p.to_string());
            }
        }
        v.cal.restore(s);
        let reopen = v.more.restore(s);
        // Health's passwords shown in clear are masked again once Health is left (bug 3).
        if s.tab != Tab::Health {
            s.health.revealed.clear();
            s.health.reveal_all = false;
        }
        // The form came back (or went) as it was.
        let v = View {
            cal: Cal::of(s),
            more: More::of(s),
            ..v
        };
        s.ctx = None;
        s.history.seen = Some(v);
        s.history.changed = None;
        s.refilter();
        if let Some(f) = reopen {
            self.open_file(f, cx);
        }
        cx.notify();
        true
    }
}
