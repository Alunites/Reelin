//! Le temps passé que la facturation compte dans les marges : les événements et les tâches du
//! calendrier de l'organisation (format de Cleis, partagé), rattachés à un projet. Reelin n'a pas
//! d'écran d'agenda : il lit ces fiches, sans les montrer ni les changer. Avec elles, les groupes
//! de personnes de l'organisation (Réglages › Personnes, invitations), rangés au même endroit.

use crate::app::{CleisApp, Session};
use cleis_core::SpaceId;
use cleis_core::org::Perm;
use cleis_core::work::{Event, Group, Task};
use gpui_kit::Context;

/// The calendar spaces of the organizations, and what they hold.
#[derive(Default)]
pub struct Travail {
    pub loaded: bool,
    pub spaces: Vec<cleis_store::SpaceInfo>,
    pub events: Vec<Event>,
    pub tasks: Vec<Task>,
    /// The organization's groups of people.
    pub groups: Vec<Group>,
}

/// Moves the organizations' calendar spaces out of the vault's spaces into the calendar's (the
/// admins' and the Billing spaces are never listed either).
pub fn take_calendars(s: &mut Session) {
    let (cal, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut s.spaces)
        .into_iter()
        .filter(|sp| !sp.admin)
        .partition(|sp| sp.calendar);
    s.spaces = rest;
    s.travail.spaces = cal;
    crate::billing::take_spaces(s);
}

/// Reads every event and task this vault can open.
pub fn reload(s: &mut Session) {
    let v = &s.vault;
    s.travail.events = v.events().unwrap_or_default();
    // A mailbox's calendars are not read (Cleis, 15/12/2026).
    s.travail.events.retain(|e| {
        !e.outside
            .as_ref()
            .is_some_and(|r| cleis_core::mailbox::is_mailbox_calendar(&r.calendar))
    });
    s.travail.tasks = v.tasks().unwrap_or_default();
    s.travail.groups = v.groups().unwrap_or_default();
}

/// The calendar space of the organization `key`, when this vault has its key.
pub fn calendar_of(s: &Session, key: &str) -> Option<SpaceId> {
    s.travail
        .spaces
        .iter()
        .find(|sp| s.org_of(sp.id).is_some_and(|o| o.m.key() == key))
        .map(|sp| sp.id)
}

/// Whether `space` is an organization's calendar.
pub fn is_calendar(s: &Session, space: SpaceId) -> bool {
    s.travail.spaces.iter().any(|sp| sp.id == space)
}

impl CleisApp {
    /// Reads the calendars once the vault is open.
    pub fn load_work(&mut self) {
        let Some(s) = self.session() else { return };
        if s.travail.loaded {
            return;
        }
        take_calendars(s);
        reload(s);
        s.travail.loaded = true;
    }

    /// Makes the organization's calendar space when it has none and this member may (D-149):
    /// the Billing space's marker is written there.
    pub fn ensure_calendar(&mut self, key: &str, cx: &mut Context<Self>) -> Option<SpaceId> {
        if let Some(sp) = self.session().and_then(|s| calendar_of(s, key)) {
            return Some(sp);
        }
        let manage = self
            .session()?
            .all_orgs()
            .find(|o| o.m.key() == key)
            .is_some_and(|o| o.can(Perm::Manage) && o.state.is_some());
        if !manage {
            return None;
        }
        self.in_org(key, |app| app.org_new_calendar_space(cx))
            .flatten()
    }
}
