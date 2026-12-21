//! Application state: first launch → unlock → main window (vault, contacts, health, settings).

use crate::i18n::tr;
use crate::theme::{self, Appearance, Mode, Tokens};
use cleis_core::column::ColumnDef;
use cleis_core::settings::Preferences;
use cleis_core::text::matches;
use cleis_core::{Contact, Entry, EntryId};
use cleis_store::{LockedVault, SpaceInfo, Vault};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::prelude::*;
use gpui_kit::{App, ClipboardItem, Context, Entity, SharedString, Subscription, Task, Window};
use seamline_crypto::KdfParams;
use std::path::PathBuf;
use std::time::Duration;

/// Dialogs of the personal folders (D-62).
pub enum FolderDialog {
    New(Entity<InputState>),
    Rename(cleis_core::SpaceId, Entity<InputState>),
    Delete(cleis_core::SpaceId),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Vault,
    /// Events and tasks (0.3.0).
    Calendar,
    /// Pages and tables (0.3.0, D-151).
    Library,
    Contacts,
    /// Lot 70 (D-245): projects, quotes, invoices, purchases; the Billing space's members.
    Billing,
    Health,
    /// Organization activity log (screen 11): members who may audit.
    Activity,
    Settings,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Filter {
    All,
    Favorites,
    RenewSoon,
    Space(cleis_core::SpaceId),
    /// "My vault": the whole personal vault, its folders included (a section, not a folder).
    Personal,
    /// An organization's section: all its spaces (`org_hash` of its key).
    Org(u64),
    /// One vault's favorites or items to renew, under its name (mockup 37j): `0` is the
    /// personal vault, otherwise `org_hash` of the organization's key.
    FavoritesOf(u64),
    RenewSoonOf(u64),
    Trash,
}

/// A stable number for an organization key, so that `Filter` stays `Copy`.
pub fn org_hash(key: &str) -> u64 {
    // FNV-1a: stable across runs (the filter is not saved, but tests compare it).
    key.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// A question asked before an action that cannot be undone.
pub struct Confirm {
    pub title: SharedString,
    pub body: SharedString,
    pub button: SharedString,
    pub action: ConfirmAction,
    /// A second, harmless way out between Cancel and the destructive button (mockup 49l):
    /// its label, icon and action.
    pub alt: Option<(SharedString, &'static str, ConfirmAction)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConfirmAction {
    PurgeEntry(EntryId),
    EmptyTrash,
    /// The Library's trash (D-154).
    EmptyLibTrash,
    /// A contact of the trash deleted for good.
    DeleteContact(cleis_core::ContactId),
    /// The contacts' trash emptied (30/11/2026).
    EmptyContactTrash,
    /// A contacts field and its values (`ContactsUi::field_aim`, 10/12/2026).
    DeleteContactField,
    // Audit U-1: the organization's actions that cannot be undone from this window.
    RemoveMember(cleis_core::MemberId),
    MakeSuper(cleis_core::MemberId),
    ResetStep(cleis_core::MemberId),
    SignOutMember(cleis_core::MemberId),
    RevokeInvite(uuid::Uuid),
    LeaveOrg,
    RotateKey,
    DisconnectPlace,
    /// Settings › Account › Revoke access (mockup 39c): Cleis forgets GitHub, then GitHub's page
    /// for Cleis opens to remove the authorization everywhere.
    RevokeGitHub,
    /// D-104: the same for a Microsoft or Google account (Google revoked at once).
    RevokeCloud,
    /// D-76: no more master password.
    RemovePassword,
    /// Mockup 37l: every dated copy on this computer.
    DeleteBackups,
    /// Mockup 49i: one dated copy (`Session::backup_to_delete`).
    DeleteBackup,
    /// Mockup 49l: leaving refused, Settings › Members instead.
    GoMembers,
    /// Mockup 49l: leaving refused, the organization's deletion instead (Server page).
    OpenDeleteOrg,
    /// D-113: a sign-in label used by items (`Session::label_to_delete`); they go back to a
    /// password.
    DeleteSignLabel,
    /// Mockup 71c: a contacts' label (`contacts_ui.label_aim`) taken off every contact.
    DeleteContactLabel,
    /// D-208: what Cleis keeps at a place erased, then the place disconnected
    /// (`Session::place_to_erase`: `main` or a copy's id).
    ErasePlace,
    /// Mockup 79c (D-261): "Sync my Private Data" turned off on the main place.
    StopMainSync,
    /// D-211: the vault moved to `Session::vault_move_to` at the next start.
    MoveVault,
    /// Mockup 66d: My calendar deleted, its events and tasks with it.
    DeleteLocalCalendar,
    /// Mockup 74h: an account disconnected (`AgendaUi::disconnect`), saying what stays and what
    /// goes.
    DisconnectAccount,
}

pub struct Welcome {
    pub step: u8,
    pub password: Entity<InputState>,
    pub confirm: Entity<InputState>,
    pub error: Option<SharedString>,
    pub busy: bool,
    /// "Restore my vault" (screen 22) instead of creating one.
    pub restore: Option<crate::screens::welcome::Restore>,
    /// "Add an organization server" chosen (screen 03): joined once the vault exists.
    pub org: bool,
    /// The option chosen (mockups 40, 27/11/2026): none, the three options alone in the middle;
    /// one, they move up and how the vault opens appears under them.
    pub choice: Option<crate::screens::welcome::Start>,
    /// Counts the moves up and down (each one replays the animation), and the way of the last.
    pub round: u32,
    pub up: bool,
    /// Height of what appears under the options, measured: how far they move.
    pub below_h: std::rc::Rc<std::cell::Cell<f32>>,
    pub join: crate::screens::org::JoinForm,
    /// How this computer will open the vault (mockup 35i, D-76).
    pub opening: crate::opening::Mode,
    /// Mockup 37h: the PIN, typed twice, when the vault opens with one.
    pub pin: crate::screens::pin::PinBoxes,
    pub pin_confirm: crate::screens::pin::PinBoxes,
    /// D-211: the folder chosen for the new vault (`None`: Cleis' data folder).
    pub place: Option<PathBuf>,
    /// "Choose a location" picked (the folder may not be chosen yet).
    pub custom_place: bool,
}

pub struct Unlock {
    pub password: Entity<InputState>,
    pub error: Option<SharedString>,
    pub busy: bool,
    /// Whether a master password opens the vault (D-76).
    pub has_password: bool,
    /// How this computer opens it.
    pub mode: crate::opening::Mode,
    /// The recovery key is being typed.
    pub recovery: bool,
    pub recovery_key: Entity<InputState>,
    /// The PIN's boxes (mockup 37g), when this computer opens with a PIN.
    pub pin: Option<crate::screens::pin::PinBoxes>,
    /// "Use the password" chosen over the PIN.
    pub pin_off: bool,
    /// Windows Hello / Touch ID already asked by itself since the window came in front
    /// (28/11/2026: asked when Cleis is shown, without a click on Unlock).
    pub hello_asked: bool,
}

impl Unlock {
    pub fn new(path: &std::path::Path, window: &mut Window, cx: &mut Context<CleisApp>) -> Self {
        Self {
            password: password_input(window, cx, ""),
            error: None,
            busy: false,
            has_password: LockedVault::open(path)
                .and_then(|l| l.has_password())
                .unwrap_or(true),
            mode: crate::opening::mode(path),
            recovery: false,
            recovery_key: cx
                .new(|cx| InputState::new(window, cx).placeholder("XXXX-XXXX-XXXX-XXXX-…")),
            pin: crate::opening::pin_info(path)
                .map(|i| crate::screens::pin::PinBoxes::new(i.len, cx)),
            pin_off: false,
            hello_asked: false,
        }
    }
}

/// What a record was before a change (D-161).
#[derive(Clone)]
pub enum Was<T> {
    /// It did not exist (made by the change).
    Missing,
    Live(T),
    Trashed(T),
}

/// One change of the Vault or the Contacts, undone as a whole (a move, an import, a field).
#[derive(Clone, Default)]
pub struct RecordStep {
    pub entries: Vec<(EntryId, Was<Entry>)>,
    pub contacts: Vec<(cleis_core::ContactId, Was<Contact>)>,
    /// Audit of 09/12 (bug 5): the columns as they were saved before (a column deleted, a
    /// type's field added).
    pub columns: Option<Vec<ColumnDef>>,
    /// A folder made, renamed, given an icon or deleted.
    pub folder: Option<FolderStep>,
    /// The tab it was done in, for a change that is neither an item's nor a contact's.
    pub tab: Option<Tab>,
}

impl RecordStep {
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
            && self.contacts.is_empty()
            && self.columns.is_none()
            && self.folder.is_none()
    }

    /// Two steps made by one action, as one (the earlier state of each record kept).
    pub fn absorb(&mut self, later: RecordStep) {
        for (id, w) in later.entries {
            if !self.entries.iter().any(|(x, _)| *x == id) {
                self.entries.push((id, w));
            }
        }
        for (id, w) in later.contacts {
            if !self.contacts.iter().any(|(x, _)| *x == id) {
                self.contacts.push((id, w));
            }
        }
        self.columns = self.columns.take().or(later.columns);
        self.folder = self.folder.take().or(later.folder);
        self.tab = self.tab.or(later.tab);
    }
}

/// A folder's change, for Ctrl+Z (audit of 09/12).
#[derive(Clone)]
pub enum FolderStep {
    Made(cleis_core::SpaceId),
    /// Its name before.
    Renamed(cleis_core::SpaceId, String),
    /// Its icon before.
    Icon(cleis_core::SpaceId, Option<String>),
    /// A personal folder deleted: what it was, and where its contents went. The step's items
    /// and contacts are its contents, as they were in it.
    Deleted(SpaceInfo, cleis_core::SpaceId),
}

/// Changes kept for Ctrl+Z.
const UNDO_DEPTH: usize = 100;

/// `Session::remember` where the session's items are borrowed (an inspector saving a field).
pub fn push_step(undo: &mut Vec<RecordStep>, redo: &mut Vec<RecordStep>, step: RecordStep) {
    if step.is_empty() {
        return;
    }
    redo.clear();
    undo.push(step);
    if undo.len() > UNDO_DEPTH {
        undo.remove(0);
    }
}

pub struct Session {
    pub vault: Vault,
    pub entries: Vec<Entry>,
    /// Items in the trash (restorable until emptied).
    pub trash: Vec<Entry>,
    pub contacts: Vec<Contact>,
    /// The duplicates found among the contacts, kept while they are unchanged (09/12/2026:
    /// looked for at every frame, they slowed 3,000 contacts down).
    pub dups_seen:
        std::cell::RefCell<Option<(u64, std::rc::Rc<Vec<cleis_core::dedupe::DuplicateGroup>>)>>,
    pub spaces: Vec<SpaceInfo>,
    pub columns: Vec<ColumnDef>,
    /// The colours of the organizations' contact labels (10/12/2026), one per organization.
    pub shared_labels: Vec<cleis_core::contact::SharedLabels>,
    /// Contacts in the trash (30/11/2026).
    pub contact_trash: Vec<Contact>,
    /// Ctrl+Z / Ctrl+Shift+Z in the Vault and the Contacts (D-161): the items and contacts as
    /// they were before each change, the latest last.
    pub undo_records: Vec<RecordStep>,
    pub redo_records: Vec<RecordStep>,
    /// Set while Ctrl+Z puts things back: what it saves is not a new step.
    pub quiet_steps: bool,
    /// Items and contacts picked together (D-161: Ctrl+click, Shift+click), acted on at once
    /// from the bar above the list.
    pub picked: std::collections::BTreeSet<EntryId>,
    pub picked_contacts: std::collections::BTreeSet<cleis_core::ContactId>,
    pub prefs: Preferences,
    pub tab: Tab,
    pub filter: Filter,
    pub selected: Option<EntryId>,
    pub search: Entity<InputState>,
    /// Mockup 71f: the search over every tab (Ctrl+K), when open.
    pub search_all: Option<crate::screens::search_all::SearchAll>,
    pub query: String,
    pub reveal: bool,
    pub toast: Option<SharedString>,
    /// L-11 : l'organisation qui quitte le disque du poste (une fois, au premier tour).
    pub hors_disque: Option<crate::hors_disque::HorsDisque>,
    /// Members of the old Admin role already asked to become Super Admin this session
    /// (`org::promote_old_admins`).
    pub promoted: std::collections::HashSet<cleis_core::MemberId>,
    /// The everyone's spaces (contacts folders, calendar) given to a member this session.
    pub given_everyone: std::collections::HashSet<(cleis_core::MemberId, cleis_core::SpaceId)>,
    /// Indices into `entries`, filtered and sorted by name.
    pub visible: Vec<usize>,
    pub selected_contact: Option<cleis_core::ContactId>,
    pub settings_page: &'static str,
    /// Shortcut being recorded in Settings › Autofill (`"qa"` or `"best"`).
    pub recording: Option<&'static str>,
    /// Takes the keyboard while a shortcut is recorded.
    pub keys_focus: gpui_kit::FocusHandle,
    /// Main window shortcuts (Ctrl+L lock, Ctrl+F search) when no field has the focus.
    pub main_focus: gpui_kit::FocusHandle,
    /// Boxes of the selected item (inspector).
    pub editor: Option<crate::editor::EntryEditor>,
    /// Inspector on its History tab.
    pub history_tab: bool,
    /// The item panel's Linked tab (mockup 71d), and its contact picker open.
    pub linked_tab: bool,
    pub link_contact_menu: bool,
    /// Question shown over the window.
    pub confirm: Option<Confirm>,
    /// The backup the confirmation is about (mockup 49i).
    pub backup_to_delete: Option<std::path::PathBuf>,
    /// D-208: the place whose Cleis data is about to be erased (`main` or a copy's id).
    pub place_to_erase: Option<String>,
    /// D-211: the folder the vault moves to once asked.
    pub vault_move_to: Option<std::path::PathBuf>,
    /// The sign-in label asked to be deleted (D-113).
    pub label_to_delete: Option<String>,
    /// Mac (28/11/2026): Autofill was switched on without Accessibility; its row pulses until
    /// the permission works, then Autofill turns on by itself.
    pub ax_attention: bool,
    /// Its check every second while it pulses.
    pub ax_watch: Option<gpui_kit::Task<()>>,
    /// Whether filling needs Accessibility here, and whether it works (set at each render of
    /// Settings › Autofill).
    pub ax_state: (bool, bool),
    /// The window's width at the last frame: bars too wide for it fold (small screens).
    pub win_w: f32,
    /// The window's height at the last render (the month's rows, D-183).
    pub win_h: f32,
    /// Mockup 73b: the picture under the window, read from the vault (when it was chosen).
    pub background: Option<(i64, Option<std::sync::Arc<gpui_kit::Image>>)>,
    /// The open picker's lines that Up, Down and Enter reach (D-184).
    pub nav: crate::ui::KeyNav,
    /// A rectangle drawn to pick several things (D-184), and when the last one ended.
    pub marquee: Option<crate::marquee::Marquee>,
    pub marquee_done: Option<std::time::Instant>,
    /// Sync & backups: every backup listed, not only the 5 latest (mockup 49i).
    pub backups_all: bool,
    /// Columns menu of the vault (screen 02).
    pub columns_menu: Option<crate::screens::columns::ColumnsMenu>,
    /// Settings › Import & export, kept while moving between pages.
    pub import: crate::screens::import::ImportState,
    /// Contacts tab: filter, search, inspector boxes, menus (screens 20, 21).
    pub contacts_ui: crate::screens::contacts::ContactsUi,
    /// Positions of the scrolled areas (their bars, the middle click).
    pub scrolls: crate::scroll::Scrolls,
    /// Folders and spaces of the sidebars, gliding to their new place (D-183).
    pub side_flip: crate::ui::Flip,
    /// The language the boxes were made in; a change remakes their placeholders (U-9).
    pub lang_fr: bool,
    /// Settings › Security dialogs and menus.
    pub security: crate::screens::security::SecurityUi,
    /// Verification code still to type before the vault is shown (screen 05).
    pub gate: Option<crate::screens::security::Gate>,
    /// Last mouse or key input, for locking after inactivity.
    pub last_activity: std::time::Instant,
    /// Mockup 63 (D-201): the parts ticked are locked; their unlock card; no question for a
    /// fill until then.
    pub parts_locked: bool,
    pub part_unlock: Option<crate::screens::parts::PartUnlock>,
    pub fill_grace: Option<std::time::Instant>,
    /// A locked part chosen in its tab's sidebar (its card shown): "library".
    pub part_view: Option<&'static str>,
    /// Mockup 67a: the organization (its key) whose card shows in the Library or the Calendar,
    /// its locked head clicked.
    pub org_card: Option<String>,
    /// Quick Access or autofill waits for the unlock method: the card is in the dialog only.
    pub part_asking: bool,
    /// This device's sync place and backups (Settings › Sync & backups).
    pub sync: crate::sync::SyncConfig,
    pub sync_menu: bool,
    /// Sync & backups (mockups 49f, 49g): `add`, `main` or a copy place's id, its menu open.
    pub place_menu: Option<String>,
    /// Mockups 69c, 69c2: the dialog of a shared sync, what the one being made will share.
    pub shared: crate::screens::shared_sync::SharedUi,
    /// Mockup 69d: the mailbox page of the organization shown.
    pub mailbox: crate::mailbox::MailboxUi,
    /// Lot 70 (D-245): the Billing records and the tab's state.
    pub billing: crate::billing::Billing,
    /// The account's menu, under its picture at the top right (mockup 40d).
    pub account_menu: bool,
    /// Mockup 46c: the profile edited under its picture.
    pub profile_edit: Option<crate::screens::profile::ProfileEdit>,
    /// Health tab: space shown and issue filter.
    pub health: crate::screens::health::HealthUi,
    /// Mockup 77c: what Have I Been Pwned said of the passwords (in memory only).
    pub leaks: crate::leaks::Leaks,
    /// Open select of Settings › Preferences.
    pub pref_menu: Option<&'static str>,
    /// Vault toolbar: Filter menu (screen 01b) and Cards view.
    pub vault_filter: VaultFilter,
    pub filter_menu: bool,
    /// The "Move to" menu of the bar of several items or contacts picked (D-192).
    pub picked_move: bool,
    pub vault_cards: bool,
    /// The organization shown (tab, settings, activity), if any (D-59). The vault's other
    /// organizations wait in `orgs_idle` and take its place while they are shown or synced (D-69).
    pub org: Option<crate::org::OrgSession>,
    pub orgs_idle: Vec<crate::org::OrgSession>,
    /// Reelin (D-60): a test company. Its PDFs say "ESSAI" and nothing is sent outside.
    pub essai: bool,
    /// Preferences › Vaults: the personal vault's name box, and its subscription.
    pub vault_name: Option<(Entity<InputState>, Subscription)>,
    /// What the Vault tab shows when the personal vault has its own tab (D-69).
    pub scope: Scope,
    /// Personal folders (D-62): the dialog open, the folder whose menu is open.
    pub folder: Option<FolderDialog>,
    /// Sync & backups: GitHub / SFTP place being set up (D-65).
    pub place: Option<crate::screens::places::PlaceDialog>,
    /// The main place holds another vault (D-172): what to do with the two.
    pub other_vault: Option<crate::screens::other_vault::Ask>,
    /// Settings › Account: the account chosen before "Sign in" (36b; none: Local).
    pub account_pick: Option<crate::sync::Provider>,
    pub folder_menu: Option<cleis_core::SpaceId>,
    /// Customize mode (mockup 35f): handles to reorder, crosses to delete, shortcuts shown or hidden.
    pub customize: bool,
    /// A column's edge being dragged (mockup 35e).
    pub resize: Option<crate::screens::dnd::Resize>,
    /// A side panel's edge being dragged: its key and the width shown (30/11/2026).
    pub panel_drag: Option<(&'static str, f32)>,
    /// Side windows going away, since when (01/12/2026: they slide out, `ui::side_out`).
    pub leaving: std::collections::HashMap<String, std::time::Instant>,
    /// A tab dragged along the top bar: the pointer's x (the insertion line follows it).
    pub tab_drag_x: Option<f32>,
    /// The item and the contact whose inspector is sliding out.
    pub leaving_entry: Option<EntryId>,
    pub leaving_contact: Option<cleis_core::ContactId>,
    /// The calendar open below a date box (mockup 35g).
    pub calendar: Option<crate::screens::calendar::Calendar>,
    /// Preferences › Appearance: your own accent colour being chosen (mockup 36).
    pub wheel: Option<crate::screens::wheel::Wheel>,
    /// Where the last tab clicked was, relative to the one shown before (-1 left, +1 right): the
    /// page slides from that side (26/11/2026).
    pub tab_dir: f32,
    /// How this computer opens the vault (D-76).
    pub opening: crate::opening::Mode,
    /// Chosen while the vault had no master password: applied once it is set.
    pub after_password: Option<crate::opening::Mode>,
    /// Menu opened by a right-click (mockups 33 to 33d).
    pub ctx: Option<crate::screens::ctx::CtxMenu>,
    /// Settings › Organization: joining one from an open vault.
    pub join: crate::screens::org::JoinForm,
    pub join_subs: Vec<Subscription>,
    /// Sync & backups › Delete account (mockup 37m).
    pub erase: Option<crate::screens::erase::EraseAccount>,
    /// Security › Opening Cleis › PIN: the new PIN typed twice (mockup 37f).
    pub pin_setup: Option<crate::screens::pin::PinSetup>,
    /// Views behind and ahead: the mouse's side buttons, Alt+← / Alt+→ (27/11/2026).
    pub history: crate::nav::History,
    /// The day the renewal dates were last moved on (D-122).
    pub rolled_day: i64,
    /// Calendar tab: events, tasks, the day shown, the form (0.3.0).
    pub agenda: crate::screens::agenda::AgendaUi,
    /// Library tab: pages, tables (0.3.0, D-151).
    pub library: crate::screens::library::LibraryUi,
}

/// Vaults shown by the Vault tab: everything (one tab), the personal vault, or one organization
/// (its key), when Preferences › Vaults gives each its tab (D-69).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Scope {
    All,
    Personal,
    Org(String),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VaultFilter {
    pub subs: std::collections::BTreeSet<cleis_core::Subscription>,
    /// `Some(true)`: with a 2FA code, `Some(false)`: without.
    pub two_fa: Option<bool>,
    /// Mockup 49a, "Show": favorites only.
    pub favorites: bool,
    /// Mockup 49a, "Show": items holding recovery codes only.
    pub recovery: bool,
}

impl VaultFilter {
    pub fn count(&self) -> usize {
        self.subs.len()
            + usize::from(self.two_fa.is_some())
            + usize::from(self.favorites)
            + usize::from(self.recovery)
    }

    /// Whether `e` passes the filters that are on.
    pub fn keeps(&self, e: &cleis_core::Entry) -> bool {
        (self.subs.is_empty() || self.subs.contains(&e.status()))
            && self.two_fa.is_none_or(|w| e.totp.is_some() == w)
            && (!self.favorites || e.favorite)
            && (!self.recovery || !e.recovery.is_empty())
    }
}

impl Session {
    pub fn was_entry(&self, id: EntryId) -> Was<Entry> {
        if let Some(e) = self.entries.iter().find(|e| e.id == id) {
            Was::Live(e.clone())
        } else if let Some(e) = self.trash.iter().find(|e| e.id == id) {
            Was::Trashed(e.clone())
        } else {
            Was::Missing
        }
    }

    pub fn was_contact(&self, id: cleis_core::ContactId) -> Was<Contact> {
        if let Some(c) = self.contacts.iter().find(|c| c.id == id) {
            Was::Live(c.clone())
        } else if let Some(c) = self.contact_trash.iter().find(|c| c.id == id) {
            Was::Trashed(c.clone())
        } else {
            Was::Missing
        }
    }

    /// Keeps a change for Ctrl+Z; a new change forgets what was undone.
    pub fn remember(&mut self, step: RecordStep) {
        push_step(&mut self.undo_records, &mut self.redo_records, step);
    }

    /// These items as they are now, before a change.
    /// The items picked with `id` when it is one of several picked (D-192), else `id` alone.
    pub fn picked_with(&self, id: EntryId) -> Vec<EntryId> {
        if self.picked.len() > 1 && self.picked.contains(&id) {
            self.picked.iter().copied().collect()
        } else {
            vec![id]
        }
    }

    /// As [`Session::picked_with`], for contacts.
    pub fn picked_contacts_with(&self, id: cleis_core::ContactId) -> Vec<cleis_core::ContactId> {
        if self.picked_contacts.len() > 1 && self.picked_contacts.contains(&id) {
            self.picked_contacts.iter().copied().collect()
        } else {
            vec![id]
        }
    }

    pub fn remember_entries(&mut self, ids: &[EntryId]) {
        let entries = ids.iter().map(|id| (*id, self.was_entry(*id))).collect();
        self.remember(RecordStep {
            entries,
            ..Default::default()
        });
    }

    /// The steps kept since the stack had `from` of them, made one (one action, one Ctrl+Z).
    pub fn merge_steps_since(&mut self, from: usize) {
        if self.undo_records.len() <= from + 1 {
            return;
        }
        let mut rest = self.undo_records.split_off(from);
        let mut first = rest.remove(0);
        for st in rest {
            first.absorb(st);
        }
        self.undo_records.push(first);
    }

    /// A folder's change kept for Ctrl+Z, with what was in it when it goes.
    pub fn remember_folder(&mut self, f: FolderStep) {
        if self.quiet_steps {
            return;
        }
        let (entries, contacts) = match &f {
            FolderStep::Deleted(info, _) => (
                self.entries
                    .iter()
                    .chain(self.trash.iter())
                    .filter(|e| e.space == info.id)
                    .map(|e| (e.id, self.was_entry(e.id)))
                    .collect(),
                self.contacts
                    .iter()
                    .chain(self.contact_trash.iter())
                    .filter(|c| c.space == info.id)
                    .map(|c| (c.id, self.was_contact(c.id)))
                    .collect(),
            ),
            _ => (vec![], vec![]),
        };
        let tab = self.tab;
        self.remember(RecordStep {
            entries,
            contacts,
            folder: Some(f),
            tab: Some(tab),
            ..Default::default()
        });
    }

    /// These contacts as they are now, before a change.
    pub fn remember_contacts(&mut self, ids: &[cleis_core::ContactId]) {
        let contacts = ids.iter().map(|id| (*id, self.was_contact(*id))).collect();
        self.remember(RecordStep {
            contacts,
            ..Default::default()
        });
    }

    /// Something erased for good (the trash emptied): Ctrl+Z no longer brings it back.
    pub fn forget_records(&mut self) {
        self.undo_records.clear();
        self.redo_records.clear();
    }

    /// What an item's cell in column `c` is sorted by: as the table shows it (a formula's
    /// result, whether it has a 2FA code, its folder's name); a secret only by being there.
    fn entry_key(
        &self,
        i: usize,
        c: &cleis_core::column::ColumnDef,
    ) -> Option<cleis_core::column::SortKey> {
        use cleis_core::column::{ColumnKind, SortKey};
        let e = &self.entries[i];
        match &c.kind {
            ColumnKind::Formula { expr } => {
                return e
                    .compute(expr, &self.columns)
                    .ok()
                    .flatten()
                    .map(|n| SortKey::Num(n.value));
            }
            ColumnKind::Totp => return e.totp.is_some().then_some(SortKey::Num(1.)),
            ColumnKind::Secret if !c.builtin => {
                return e.cell(c).is_some().then_some(SortKey::Num(1.));
            }
            _ => {}
        }
        if c.builtin && c.id.0 == "space" {
            let (_, folder) = self.folder_label(e.space, false);
            return SortKey::of(&cleis_core::column::Value::Text(folder), &c.kind);
        }
        e.cell(c).and_then(|v| SortKey::of(&v, &c.kind))
    }

    /// The order chosen in the list's menu (Sort by ▸, 26/11/2026); by name within ties.
    fn sort(&self, v: &mut [usize]) {
        use cleis_core::settings::SortBy;
        use std::cmp::Reverse;
        let name = |i: &usize| cleis_core::text::fold(&self.entries[*i].name);
        // A column's heading clicked (03/12/2026): that column, up or down, by name within ties.
        if let Some(cs) = &self.prefs.vault_sort
            && let Some(c) = self
                .columns
                .iter()
                .find(|c| c.table == cleis_core::column::Table::Vault && c.id.0 == cs.column)
        {
            let keys: std::collections::HashMap<usize, Option<cleis_core::column::SortKey>> =
                v.iter().map(|i| (*i, self.entry_key(*i, c))).collect();
            v.sort_by(|a, b| {
                cleis_core::column::SortKey::order(&keys[a], &keys[b], cs.desc)
                    .then_with(|| name(a).cmp(&name(b)))
            });
            return;
        }
        match self.prefs.sort_by {
            SortBy::Name => v.sort_by_key(name),
            SortBy::Edited => v.sort_by_key(|i| (Reverse(self.entries[*i].updated), name(i))),
            // As the Price column shows it (D-121: several subscriptions added up).
            SortBy::Price => {
                let col = self
                    .columns
                    .iter()
                    .find(|c| c.id.0 == "price" && c.table == cleis_core::column::Table::Vault);
                v.sort_by_key(|i| {
                    let e = &self.entries[*i];
                    let y = match col.and_then(|c| e.cell(c)) {
                        Some(cleis_core::column::Value::Money(m)) => Some(m.yearly_cents()),
                        _ => None,
                    };
                    (Reverse(y), name(i))
                })
            }
            // The nearest renewal first; without a date, last.
            SortBy::Renewal => {
                // D-121: the next date among the item's subscriptions.
                let today = cleis_core::entry::today_days();
                v.sort_by_key(|i| {
                    let r = self.entries[*i].next_renewal_on(today);
                    (r.is_none(), r, name(i))
                })
            }
            SortBy::Manual => {
                let pos = |i: &usize| {
                    let id = self.entries[*i].id;
                    self.prefs
                        .item_order
                        .iter()
                        .position(|x| *x == id)
                        .unwrap_or(usize::MAX)
                };
                v.sort_by_key(|i| (pos(i), name(i)));
            }
        }
    }

    /// Whether the vault list shows its folder lines (mockup 48a): All items, My vault, an
    /// organization's section, as a table, when Preferences › Lists › Folder lines is on.
    pub fn folder_lines(&self) -> bool {
        self.prefs.folder_lines
            && !self.vault_cards
            && matches!(self.filter, Filter::All | Filter::Personal | Filter::Org(_))
    }

    /// Where each space's items come in a list with folder lines: the personal vault first (its
    /// root, then its folders as in the sidebar), then each organization as its tabs, its
    /// spaces as in the sidebar. `contacts`: the contacts' folders instead of the vault's.
    pub fn space_ranks(
        &self,
        contacts: bool,
    ) -> std::collections::HashMap<cleis_core::SpaceId, (usize, usize)> {
        use cleis_store::SpaceKind;
        let mut out = std::collections::HashMap::new();
        let mine = crate::screens::sidebar::ordered(
            self,
            self.spaces
                .iter()
                .filter(|sp| sp.for_contacts == contacts && sp.kind == SpaceKind::Personal),
        );
        let home = if contacts {
            mine.first().map(|sp| sp.id)
        } else {
            Some(self.vault.home_space())
        };
        if let Some(h) = home {
            out.insert(h, (0, 0));
        }
        for (i, sp) in mine.iter().filter(|sp| Some(sp.id) != home).enumerate() {
            out.insert(sp.id, (0, i + 1));
        }
        let tabs = self.org_tabs();
        for (j, (key, _)) in tabs.iter().enumerate() {
            let Some(o) = self.all_orgs().find(|o| &o.m.key() == key) else {
                continue;
            };
            // As the sidebar: the spaces the organization names (contacts: its folders).
            let mut theirs = crate::screens::sidebar::ordered(
                self,
                self.spaces.iter().filter(|sp| {
                    sp.for_contacts == contacts
                        && sp.kind == SpaceKind::Organization
                        && (o.names.contains_key(&sp.id)
                            || self.org_of(sp.id).is_some_and(|x| &x.m.key() == key))
                }),
            );
            // An organization's contacts outside any folder come first, as in the sidebar.
            theirs.sort_by_key(|sp| !sp.unfiled);
            for (i, sp) in theirs.iter().enumerate() {
                out.insert(sp.id, (j + 1, i));
            }
        }
        // Spaces no membership claims (an organization left, the demo without its server):
        // last, together, as in the sidebar.
        let orphans = crate::screens::sidebar::ordered(
            self,
            self.spaces.iter().filter(|sp| {
                sp.for_contacts == contacts
                    && sp.kind == SpaceKind::Organization
                    && !out.contains_key(&sp.id)
            }),
        );
        for (i, sp) in orphans.iter().enumerate() {
            out.insert(sp.id, (tabs.len() + 1, i));
        }
        out
    }

    /// The name on a folder line: the folder, after its vault's name when the list holds
    /// several vaults (`with_vault`); a vault's root (or an organization's contacts outside any
    /// folder) is named after the vault.
    /// Whether these spaces belong to more than one vault (the personal one, an organization):
    /// only then do the folder lines name their vault (mockup 49b, 49c).
    pub fn mixes_vaults(&self, spaces: impl IntoIterator<Item = cleis_core::SpaceId>) -> bool {
        let mut first: Option<Option<String>> = None;
        for sp in spaces {
            let v = self.org_of(sp).map(|o| o.m.key());
            match &first {
                None => first = Some(v),
                Some(f) if *f != v => return true,
                Some(_) => {}
            }
        }
        false
    }

    pub fn folder_label(&self, space: cleis_core::SpaceId, with_vault: bool) -> (String, String) {
        let sp = self.spaces.iter().find(|x| x.id == space);
        let vault = match self.org_of(space) {
            Some(o) => o.m.name.clone(),
            None if sp.is_some_and(|x| x.for_contacts) => crate::i18n::tr("My contacts").to_owned(),
            None => self.personal_name(),
        };
        let root = space == self.vault.home_space()
            || sp.is_some_and(|x| {
                x.unfiled
                    || (x.for_contacts
                        && x.kind == cleis_store::SpaceKind::Personal
                        && self
                            .spaces
                            .iter()
                            .find(|y| y.for_contacts && y.kind == cleis_store::SpaceKind::Personal)
                            .is_some_and(|y| y.id == x.id))
            });
        let name = sp.map(|x| crate::i18n::space(&x.name)).unwrap_or_default();
        match (root, with_vault) {
            (true, _) => (
                String::new(),
                if sp.is_some_and(|x| x.unfiled) {
                    format!("{vault} · {}", crate::i18n::tr("Uncategorized"))
                } else {
                    vault
                },
            ),
            (false, true) => (vault, name),
            (false, false) => (String::new(), name),
        }
    }

    /// Whether a space belongs to vault `h` (`0`: personal, else `org_hash` of the key).
    pub fn in_vault(&self, h: u64, space: cleis_core::SpaceId) -> bool {
        if h == 0 {
            self.scope_has(&Scope::Personal, space)
        } else {
            self.org_of(space)
                .is_some_and(|o| org_hash(&o.m.key()) == h)
        }
    }

    pub fn refilter(&mut self) {
        let q = self.query.trim().to_owned();
        let mut v: Vec<usize> = self
            .entries
            .iter()
            .enumerate()
            .filter(|(_, e)| match self.filter {
                Filter::All => true,
                Filter::Favorites => e.favorite,
                Filter::RenewSoon => e.status() == cleis_core::Subscription::RenewSoon,
                Filter::Space(s) => e.space == s,
                Filter::Personal => self.scope_has(&Scope::Personal, e.space),
                Filter::Org(h) => self
                    .org_of(e.space)
                    .is_some_and(|o| org_hash(&o.m.key()) == h),
                Filter::FavoritesOf(h) => e.favorite && self.in_vault(h, e.space),
                Filter::RenewSoonOf(h) => {
                    e.status() == cleis_core::Subscription::RenewSoon && self.in_vault(h, e.space)
                }
                Filter::Trash => false,
            })
            .filter(|(_, e)| q.is_empty() || matches(&e.search_text(), &q))
            .filter(|(_, e)| self.in_scope(e.space))
            // Mockup 63: a locked part stays out of the lists.
            .filter(|(_, e)| !self.hides("vault", e.space))
            .filter(|(_, e)| self.vault_filter.keeps(e))
            .map(|(i, _)| i)
            .collect();
        self.sort(&mut v);
        // Mockup 48a: grouped by folder, each folder keeping the sort within it.
        if self.folder_lines() {
            let ranks = self.space_ranks(false);
            v.sort_by_key(|i| {
                ranks
                    .get(&self.entries[*i].space)
                    .copied()
                    .unwrap_or((usize::MAX, usize::MAX))
            });
        }
        self.visible = v;
        // The trash view has its own list: the vault selection waits for the return.
        if self.filter == Filter::Trash {
            return;
        }
        // An item no longer listed is let go; nothing is chosen in its place (the panel on the
        // right opens on a click or a search, 26/11/2026).
        if self
            .selected
            .is_some_and(|s| !self.visible.iter().any(|i| self.entries[*i].id == s))
        {
            self.selected = None;
        }
        // A search does not open its best match in the panel (03/12/2026, user's request):
        // the panel opens on a click, or on Enter in the search box.
    }

    /// Minutes of inactivity before Cleis locks: this vault's own choice. An organization only
    /// hides its own spaces after its own delay (D-98).
    pub fn lock_after(&self) -> Option<u32> {
        self.prefs.lock_after_mins
    }

    /// Whether this item's password may be shown (an organization role may only copy and fill).
    pub fn may_see(&self, e: &Entry) -> bool {
        self.may(e.space, cleis_core::org::Perm::See)
    }

    /// What the member's role allows in `space`, narrowed there (D-101); everything in a
    /// personal space (audit L-1, L-4).
    pub fn may(&self, space: cleis_core::SpaceId, p: cleis_core::org::Perm) -> bool {
        self.org_of(space).is_none_or(|o| {
            o.can(p)
                && o.me()
                    .and_then(|m| m.limits.get(&space))
                    .is_none_or(|l| l.allows(p))
        })
    }

    /// Whether `space` belongs to an organization.
    pub fn is_org_space(&self, space: cleis_core::SpaceId) -> bool {
        self.org_of(space).is_some()
    }

    /// Every organization of this vault, the one shown first.
    pub fn all_orgs(&self) -> impl Iterator<Item = &crate::org::OrgSession> {
        self.org.iter().chain(self.orgs_idle.iter())
    }

    pub fn all_orgs_mut(&mut self) -> impl Iterator<Item = &mut crate::org::OrgSession> {
        self.org.iter_mut().chain(self.orgs_idle.iter_mut())
    }

    /// The organizations in a stable order for the tabs: as joined, then by name.
    pub fn org_tabs(&self) -> Vec<(String, String)> {
        let joined: Vec<String> = crate::org::memberships(&self.vault)
            .iter()
            .map(|m| m.key())
            .collect();
        let mut v: Vec<(String, String)> = self
            .all_orgs()
            .map(|o| (o.m.key(), o.m.name.clone()))
            .collect();
        v.sort_by_key(|(k, n)| {
            (
                joined.iter().position(|x| x == k).unwrap_or(usize::MAX),
                n.clone(),
            )
        });
        v
    }

    /// Name of the personal vault (its first space; "My vault" unless renamed, D-69).
    pub fn personal_name(&self) -> String {
        let home = self.vault.home_space();
        self.spaces.iter().find(|x| x.id == home).map_or_else(
            || tr("My vault").to_owned(),
            |x| crate::i18n::space(&x.name),
        )
    }

    /// Where something new goes (27/11/2026): the folder shown; in an organization shown (its
    /// tab, its section), its first folder this member may write in; otherwise the personal
    /// vault. `None`: nowhere this member may add.
    pub fn target_space(&self) -> Option<cleis_core::SpaceId> {
        if let Filter::Space(sp) = self.filter {
            return self.may(sp, cleis_core::org::Perm::Edit).then_some(sp);
        }
        match crate::screens::org::org_in_view(self) {
            Some(o) => self
                .spaces
                .iter()
                .filter(|sp| !sp.for_contacts && o.names.contains_key(&sp.id))
                .map(|sp| sp.id)
                .find(|sp| {
                    o.can(cleis_core::org::Perm::Edit) && self.may(*sp, cleis_core::org::Perm::Edit)
                }),
            None => Some(self.vault.home_space()),
        }
    }

    /// The organization a space belongs to.
    pub fn org_of(&self, space: cleis_core::SpaceId) -> Option<&crate::org::OrgSession> {
        self.all_orgs().find(|o| o.names.contains_key(&space))
    }

    /// The shortest password allowed for the vault: Cleis' own minimum. Organizations no longer
    /// rule how Cleis opens (D-98).
    pub fn master_min(&self) -> usize {
        10
    }

    /// Whether an item of `space` is shown by the current scope (D-69).
    pub fn in_scope(&self, space: cleis_core::SpaceId) -> bool {
        self.scope_has(&self.scope, space)
    }

    /// Whether `space` is in the vault(s) `scope` names (vault tabs, Health filter).
    pub fn scope_has(&self, scope: &Scope, space: cleis_core::SpaceId) -> bool {
        match scope {
            Scope::All => true,
            Scope::Personal => self
                .spaces
                .iter()
                .find(|x| x.id == space)
                .is_some_and(|x| x.kind == cleis_store::SpaceKind::Personal),
            Scope::Org(k) => self.org_of(space).is_some_and(|o| o.m.key() == *k),
        }
    }

    /// Whether a right-click menu is open on this row (outlined, not selected).
    pub fn aimed(&self, target: crate::screens::ctx::CtxTarget) -> bool {
        self.ctx.as_ref().is_some_and(|m| m.target == target)
    }

    /// Vaults in their own tabs: only with an organization, the personal vault alone needs no
    /// tab of its own (27/11/2026).
    pub fn vault_tabs(&self) -> bool {
        self.prefs.vault_tabs && self.all_orgs().next().is_some()
    }

    pub fn selected_entry(&self) -> Option<&Entry> {
        self.selected
            .and_then(|id| self.entries.iter().find(|e| e.id == id))
    }
}

pub enum Phase {
    Welcome(Box<Welcome>),
    Unlock(Unlock),
    Main(Box<Session>),
}

pub struct CleisApp {
    pub path: PathBuf,
    pub phase: Phase,
    /// Reelin (D-55) : dessinée dans la fenêtre de Reelin, qui a sa barre de titre ; l'accueil et
    /// l'ouverture du coffre n'en posent pas une seconde.
    pub embedded: bool,
    /// Sign in with GitHub under way (mockup 37n), whatever the phase.
    pub github: Option<crate::screens::github::GitHubSignIn>,
    /// Signed in on the first launch with no vault on the account (mockup 37r): the vault made
    /// next is saved to it.
    pub github_after: Option<crate::screens::github::Signed>,
    /// Where GitHub is: github.com, or the tests' stand-in.
    pub github_hosts: crate::github_login::Hosts,
    /// Sign in with Microsoft or Google under way (D-104), whatever the phase.
    pub cloud: Option<crate::screens::cloud::CloudSignIn>,
    /// Signed in on the first launch with no vault in the account: the vault made next goes
    /// there (the place and its secret).
    pub cloud_after: Option<(crate::remote::RemotePlace, crate::remote::Secret)>,
    /// The calendars asked with the vault's sign-in, connected once a vault is open.
    pub calendar_after: Option<crate::screens::cloud::CalendarAfter>,
    /// Mockup 66f: "Import my contacts" ticked in the sign-in box.
    pub contacts_wanted: bool,
    /// Mockup 69c: the sign-in under way is for a shared sync (`true`: a new one, `false`: to
    /// join the one the account holds), not for the vault's place.
    pub cloud_shared: Option<bool>,
    /// The contacts to read once a vault is open: (provider, API, access token).
    pub contacts_after: Option<(crate::cloud::Cloud, String, String)>,
    /// Where Microsoft and Google are: their own addresses, or the tests' stand-in.
    pub cloud_hosts: crate::cloud::CloudHosts,
    /// The tests' stand-in for every subscribed link (D-163): read instead of the network.
    pub ics_stand_in: Option<String>,
    /// The tests' stand-in for every web page read (D-171: a bookmark's page).
    pub web_stand_in: Option<String>,
    /// The tests' and demo's stand-in for Have I Been Pwned: a password's SHA-1 (upper-case
    /// hexadecimal) and how often it was seen (mockup 77c).
    pub pwned_stand_in: Option<std::collections::BTreeMap<String, u64>>,
    /// The tests' stand-in for the DNS of Merge & fix › E-mail addresses (mockup 59f).
    pub mail_stand_in: Option<std::collections::BTreeMap<String, cleis_core::email_check::Verdict>>,
    /// When the click-outside layer last closed a menu: the button of that menu, clicked to
    /// close it, must not open it again with the same click (01/12/2026).
    pub menus_closed_at: Option<(std::time::Instant, String)>,
    /// The Microsoft page opened to connect Outlook (D-163), for the tests' browser.
    pub outlook_url: Option<String>,
    /// Theme forced on the command line (screenshots); otherwise preferences decide.
    pub forced_mode: Option<Mode>,
    /// The colour wheel's field to rewrite at the next render (it needs the window).
    pub wheel_field: Option<(Entity<InputState>, String)>,
    /// Filling needs the Accessibility permission (a Mac), and how it is checked (replaced in
    /// the tests, 28/11/2026).
    pub ax_needed: bool,
    pub ax_allowed: fn() -> bool,
    /// Main window, brought back when a shortcut is pressed while the vault is locked.
    pub main_window: Option<gpui_kit::AnyWindowHandle>,
    /// The small window that unlocks for a fill (mockup 68b), when one is open.
    pub fill_popup: Option<crate::screens::fill_unlock::FillPopup>,
    /// Mockup 63: a fill or copy of a locked part waiting for the unlock method.
    pub part_wait: Option<crate::screens::parts::PartWait>,
    pub autofill: crate::autofill::AutofillState,
    /// Screenshots and tests: never take the system shortcuts.
    pub no_shortcuts: bool,
    /// An e-mail provider chosen in Settings › Server, put in the boxes at the next drawing.
    /// Notification area icon; while it exists, closing the window hides it (D-55).
    pub tray: Option<crate::tray::Tray>,
    /// Windows: handle of the main window, hidden and shown from the tray.
    pub main_hwnd: Option<u64>,
    /// Demo vault (`--demo`, `--try-autofill`): nothing is registered on the computer.
    pub demo: bool,
    /// Reelin : le vrai nom de cet ordinateur, même dans le coffre d'essai (pas « MAC-LEA »).
    pub nom_reel: bool,
    /// Opened at launch by the start key of "Tabs" locking: the tabs chosen lock as it opens.
    pub start_locked: bool,
    /// General › Startup's tab (11/12/2026, "Cleis always opens on the first tab"): asked
    /// again at the first frame, whatever the way Cleis opened (start key of "Tabs" locking
    /// included).
    pub start_tab: Option<Tab>,
    /// Middle-click scrolling under way (mockup 48j).
    pub autoscroll: Option<crate::scroll::Auto>,
    /// Pages opened from the vault (a site's address), kept instead of opened in screenshots
    /// and tests (`no_shortcuts`).
    pub opened: Vec<String>,
    /// Published versions (D-74).
    pub update: crate::screens::update::UpdateState,
    /// The message at the bottom whose removal is planned (see [`Self::watch_toast`]).
    toast_seen: Option<SharedString>,
    /// How long the message shown stays (D-161: it fades out at the end).
    pub toast_life: Duration,
    _ticker: Task<()>,
    pub(crate) _subs: Vec<Subscription>,
    /// The main window coming in front or leaving it (Hello asked by itself when locked).
    _activation: Option<Subscription>,
}

pub(crate) fn password_input(
    window: &mut Window,
    cx: &mut Context<CleisApp>,
    placeholder: &str,
) -> Entity<InputState> {
    let ph = placeholder.to_owned();
    cx.new(|cx| InputState::new(window, cx).masked(true).placeholder(ph))
}

impl CleisApp {
    /// An item's website in the browser; `https://` added to a bare address. Screenshots and
    /// tests keep it in `opened` instead.
    pub fn open_site(&mut self, url: &str, cx: &mut Context<Self>) {
        let url = if url.contains("://") {
            url.to_owned()
        } else {
            format!("https://{url}")
        };
        if self.no_shortcuts || self.demo {
            self.opened.push(url);
        } else {
            cx.open_url(&url);
        }
    }

    pub fn new(
        path: PathBuf,
        forced_mode: Option<Mode>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        // Heights measured by another window (an earlier test on this thread) do not apply here.
        crate::ui::forget_fold_heights();
        // One tick per second keeps 2FA codes and their countdown current.
        let ticker = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                let Ok(idle) = this.update(cx, |app, cx| {
                    cx.notify();
                    app.update_due(cx);
                    if app.auto_sync_due() {
                        app.sync(true, cx);
                    }
                    if app.auto_backup_due() {
                        app.backup(true, cx);
                    }
                    // Every organization of the vault, each in turn (D-69).
                    for key in app.org_keys() {
                        app.in_org(&key, |app| {
                            if app.org_sync_due() {
                                app.org_sync(None, cx);
                            }
                            // Mockup 69d: its contacts kept in a mailbox.
                            if app.mailbox_due() {
                                app.mailbox_sync(cx);
                            }
                            // D-192: a write by someone wakes this vault at once.
                            if app.org_live_due() {
                                app.org_live(cx);
                            }
                        });
                    }
                    // An organization asks again after its own inactivity delay (D-98).
                    app.org_idle_check(cx);
                    // D-122: a new day may move renewal dates on.
                    app.roll_renewals(cx);
                    // My calendar as the organizations' members see it (D-149).
                    app.agenda_tick(cx);
                    app.idle_lock_due().then_some(app.main_window).flatten()
                }) else {
                    break;
                };
                // Security › Locking › After inactivity.
                if let Some(w) = idle {
                    let _ = cx.update_window(w, |_, window, cx| {
                        let _ = this.update(cx, |app, cx| app.lock_by(false, window, cx));
                    });
                }
            }
        });
        let first = Unlock::new(&path, window, cx);
        let mut app = Self {
            path,
            phase: Phase::Unlock(first),
            embedded: false,
            forced_mode,
            wheel_field: None,
            ax_needed: cfg!(target_os = "macos"),
            ax_allowed: cleis_autofill::accessibility_allowed,
            main_window: Some(window.window_handle()),
            part_wait: None,
            autofill: Default::default(),
            no_shortcuts: false,
            opened: vec![],
            tray: None,
            main_hwnd: crate::tray::hwnd_of(window),
            demo: false,
            nom_reel: false,
            start_locked: false,
            start_tab: None,
            autoscroll: None,
            update: crate::screens::update::UpdateState {
                pre: true,
                ..Default::default()
            },
            toast_seen: None,
            toast_life: Duration::from_millis(4000),
            github: None,
            github_after: None,
            github_hosts: Default::default(),
            cloud: None,
            cloud_after: None,
            calendar_after: None,
            contacts_wanted: false,
            cloud_shared: None,
            contacts_after: None,
            cloud_hosts: Default::default(),
            ics_stand_in: None,
            web_stand_in: None,
            mail_stand_in: None,
            pwned_stand_in: None,
            menus_closed_at: None,
            outlook_url: None,
            _ticker: ticker,
            _subs: vec![],
            _activation: None,
            fill_popup: None,
        };
        app._activation = Some(cx.observe_window_activation(window, |this, window, cx| {
            this.window_activation(window.is_window_active(), window, cx)
        }));
        // A server started by Cleis stops with it (an installed service does not).
        // The files opened with the computer's apps (D-157) are erased on quitting too, and
        // those a crash left behind at the next launch.
        cx.on_app_quit(|this, _| {
            crate::host::stop();
            this.erase_opened_copies();
            async {}
        })
        .detach();
        crate::screens::lib_files::erase_stale_copies();
        if app.path.exists() {
            app.show_unlock(window, cx);
            // "Nothing" on this computer (D-76): the vault opens by itself at launch.
            if crate::opening::mode(&app.path) == crate::opening::Mode::Nothing {
                app.unlock_device(window, cx);
            } else if !app.demo && crate::opening::has_start(&app.path) {
                // "Tabs" locking (08/12/2026, user's choice): Cleis opens, the tabs chosen
                // locked; the way of opening unlocks them. A start key that no longer opens
                // the vault leaves the usual screen.
                if let Ok(v) = crate::opening::open_start(&app.path) {
                    app.start_locked = true;
                    app.enter(v, window, cx);
                }
            }
        } else {
            app.show_welcome(window, cx);
        }
        app
    }

    /// "Tabs" locking: this computer's start key follows the setting (08/12/2026). Not for the
    /// demo and the tests, whose vaults are temporary.
    pub fn keep_start_key(&mut self) {
        if self.demo || self.no_shortcuts {
            return;
        }
        let path = self.path.clone();
        let Some(s) = self.session() else { return };
        let on = s.prefs.lock_parts && !s.prefs.locked_parts.is_empty();
        // Refused (a Mac keychain closed…): Cleis keeps asking at launch, as before.
        let _ = crate::opening::keep_start(&path, &s.vault, on);
    }

    /// No contact shown: its panel closes (click in the void, its "×").
    pub fn deselect_contact(&mut self, cx: &mut Context<Self>) {
        if let Some(s) = self.session()
            && let Some(id) = s.selected_contact.take()
        {
            s.contacts_ui.menu = None;
            s.leaving_contact = Some(id);
            self.mark_leaving("contacts-inspector", cx);
            cx.notify();
        }
    }

    /// No item selected: the inspector closes (click in the void, its "×").
    pub fn deselect(&mut self, cx: &mut Context<Self>) {
        if let Some(s) = self.session()
            && let Some(id) = s.selected.take()
        {
            s.reveal = false;
            s.leaving_entry = Some(id);
            self.mark_leaving("vault-inspector", cx);
            cx.notify();
        }
    }

    /// Customize mode on or off (the button beside Trash, the banner's Done, Escape).
    pub fn toggle_customize(&mut self, cx: &mut Context<Self>) {
        if let Some(s) = self.session() {
            s.customize = !s.customize;
            s.folder_menu = None;
        }
        cx.notify();
    }

    pub fn tokens<'a>(&self, cx: &'a App) -> &'a Tokens {
        theme::tokens(cx)
    }

    pub fn show_welcome(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let password = password_input(window, cx, "");
        let confirm = password_input(window, cx, "");
        let (join, subs) = crate::screens::org::join_form(window, cx);
        self._subs =
            vec![
                cx.subscribe_in(&confirm, window, |this, _, ev: &InputEvent, window, cx| {
                    if let InputEvent::PressEnter { .. } = ev {
                        this.create_vault(window, cx);
                    }
                }),
            ];
        self._subs.extend(subs);
        self.phase = Phase::Welcome(Box::new(Welcome {
            step: 0,
            password,
            confirm,
            error: None,
            busy: false,
            restore: None,
            org: false,
            choice: None,
            round: 0,
            up: true,
            below_h: Default::default(),
            join,
            opening: crate::opening::Mode::Password,
            pin: crate::screens::pin::PinBoxes::new(crate::opening::DEFAULT_PIN_LEN, cx),
            pin_confirm: crate::screens::pin::PinBoxes::new(crate::opening::DEFAULT_PIN_LEN, cx),
            place: None,
            custom_place: false,
        }));
        cx.notify();
    }

    pub fn show_unlock(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show_unlock_taking(window, cx);
    }

    /// [`Self::show_unlock`], returning the phase it replaced.
    pub fn show_unlock_taking(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Phase> {
        let u = Unlock::new(&self.path, window, cx);
        self._subs = vec![
            cx.subscribe_in(
                &u.password,
                window,
                |this, _, ev: &InputEvent, window, cx| {
                    if let InputEvent::PressEnter { .. } = ev {
                        this.unlock(window, cx);
                    }
                },
            ),
            cx.subscribe_in(
                &u.recovery_key,
                window,
                |this, _, ev: &InputEvent, window, cx| {
                    if let InputEvent::PressEnter { .. } = ev {
                        this.unlock_recovery(window, cx);
                    }
                },
            ),
        ];
        if let Some(p) = u.pin.as_ref() {
            window.focus(&p.focus, cx);
        } else if u.has_password {
            u.password.update(cx, |s, cx| s.focus(window, cx));
        }
        let old = std::mem::replace(&mut self.phase, Phase::Unlock(u));
        cx.notify();
        Some(old)
    }

    pub fn create_vault(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Phase::Welcome(w) = &mut self.phase else {
            return;
        };
        if w.busy {
            return;
        }
        let opening = w.opening;
        let with_password = opening == crate::opening::Mode::Password;
        let pw = if with_password {
            w.password.read(cx).value().to_string()
        } else {
            // Windows Hello or nothing (D-76): a password nobody knows, removed once the
            // recovery key and this computer's key exist.
            seamline_crypto::hex(&seamline_crypto::random_bytes::<32>().unwrap_or([7; 32]))
        };
        let confirm = w.confirm.read(cx).value().to_string();
        if with_password && pw.chars().count() < 10 {
            w.error = Some(tr("At least 10 characters").into());
            cx.notify();
            return;
        }
        if with_password && pw != confirm {
            w.error = Some(tr("The passwords differ").into());
            cx.notify();
            return;
        }
        // Mockup 37h: a PIN, the same twice.
        let pin = if opening == crate::opening::Mode::Pin {
            if !w.pin.full() || !w.pin_confirm.full() {
                w.error = Some(crate::trf!("The PIN has {} digits", w.pin.len).into());
                cx.notify();
                return;
            }
            if *w.pin.value != *w.pin_confirm.value {
                w.error = Some(tr("The two PINs differ").into());
                w.pin_confirm.clear();
                cx.notify();
                return;
            }
            Some((w.pin.value.clone(), w.pin.len))
        } else {
            None
        };
        // Joining: the code must be checked and, without a name in the invitation, one typed.
        let join = if w.org {
            let read = |e: &Option<Entity<InputState>>| {
                e.as_ref()
                    .map(|i| i.read(cx).value().to_string())
                    .unwrap_or_default()
            };
            let j = &w.join;
            let Some(info) = j.info.as_ref() else {
                w.error = Some(if j.checking {
                    tr("Checking the invitation…").into()
                } else {
                    j.error
                        .clone()
                        .unwrap_or(tr("Enter the server address and invitation code").into())
                });
                cx.notify();
                return;
            };
            let name = read(&j.name);
            if info.name.trim().is_empty() && name.trim().is_empty() {
                w.error = Some(tr("Enter your name").into());
                cx.notify();
                return;
            }
            // D-184: no organization without an e-mail (codes, invitations): asked when the
            // invitation does not bring one.
            if info.name.trim().is_empty() && !read(&j.email).contains('@') {
                w.error = Some(tr("Enter your e-mail address").into());
                cx.notify();
                return;
            }
            Some((read(&j.address), read(&j.code), name, read(&j.email)))
        } else {
            None
        };
        // D-211: a folder of one's choice, or Cleis' data folder.
        let chosen = if w.custom_place {
            match &w.place {
                Some(d) => Some(d.join("vault.cleis")),
                None => {
                    w.error = Some(tr("Choose a folder for the vault").into());
                    cx.notify();
                    return;
                }
            }
        } else {
            None
        };
        if let Some(p) = chosen.as_ref().filter(|p| p.exists()) {
            w.error = Some(crate::trf!("A vault is already there: {}", p.display()).into());
            cx.notify();
            return;
        }
        w.busy = true;
        w.error = None;
        cx.notify();
        if let Some(p) = &chosen {
            self.path = p.clone();
        } else if !self.no_shortcuts && crate::folders::location().vault.is_some() {
            self.path = crate::folders::default_vault();
        }
        let path = self.path.clone();
        let challenge = crate::opening::new_challenge();
        cx.spawn_in(window, async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    // Windows Hello first: nothing is created if the prompt is turned down.
                    let hello = match opening {
                        crate::opening::Mode::Hello => Some(crate::opening::hello_key(&challenge)?),
                        _ => None,
                    };
                    if let Some(dir) = path.parent() {
                        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
                    }
                    let mut v = Vault::create(&path, &pw, KdfParams::default())
                        .map_err(|e| e.to_string())?;
                    let finish = || -> Result<_, String> {
                        // D-96: no password, no recovery key forced either: this computer's key
                        // (and the account's, once synced) open it; one can be made later.
                        let key = if opening == crate::opening::Mode::Password {
                            Some(v.new_recovery_key().map_err(|e| e.to_string())?)
                        } else {
                            None
                        };
                        match (opening, hello) {
                            (crate::opening::Mode::Hello, Some(k)) => {
                                crate::opening::set_hello(&path, &v, challenge, &k)?
                            }
                            (crate::opening::Mode::Nothing, _) => {
                                crate::opening::set_nothing(&path, &v)?
                            }
                            (crate::opening::Mode::Pin, _) => {
                                if let Some((pin, len)) = &pin {
                                    crate::opening::set_pin(
                                        &path,
                                        &v,
                                        pin,
                                        *len,
                                        crate::opening::DEFAULT_PIN_TRIES,
                                    )?
                                }
                            }
                            _ => {}
                        }
                        if opening != crate::opening::Mode::Password {
                            v.remove_password_only().map_err(|e| e.to_string())?;
                        }
                        Ok(key)
                    };
                    match finish() {
                        Ok(key) => Ok::<_, String>((v, key)),
                        // A vault nobody could open is not left behind.
                        Err(e) => {
                            drop(v);
                            let _ = std::fs::remove_file(&path);
                            crate::opening::forget(&path);
                            Err(e)
                        }
                    }
                })
                .await;
            let (res, recovery) = match res {
                Ok((v, key)) => (Ok(v), key),
                Err(e) => (Err(e), None),
            };
            let res = match (res, join) {
                (Ok(v), Some((address, code, name, email))) => {
                    let public = v.account_public().0;
                    let signing = seamline_crypto::SigningKeyPair::from_secret_bytes(
                        *v.signing_key().secret_bytes(),
                    );
                    let joined = cx
                        .background_executor()
                        .spawn(async move {
                            crate::org::join(&address, &code, &name, &email, public, &signing)
                        })
                        .await;
                    Ok((v, Some(joined)))
                }
                (r, _) => r.map(|v| (v, None)),
            };
            this.update_in(cx, |this, window, cx| match res {
                Ok((v, joined)) => {
                    // D-211: where the vault is, for the next starts.
                    // (Not from the tests and the demo, whose vaults are temporary.)
                    let kept = if this.no_shortcuts || this.demo {
                        Ok(())
                    } else {
                        let mut loc = crate::folders::location();
                        loc.vault = (this.path != crate::folders::default_vault())
                            .then(|| this.path.clone());
                        crate::folders::save_location(&loc)
                    };
                    let failed = match joined {
                        Some(Ok(m)) => {
                            let _ = v.set_org_setting(crate::org::SETTING, &Some(m));
                            None
                        }
                        Some(Err(e)) => Some(e),
                        None => None,
                    };
                    this.enter(v, window, cx);
                    // Mockup 66a: a new vault has no local calendar; made on demand.
                    this.calendar_prefs(|p| p.no_local = true, cx);
                    if let Err(e) = kept {
                        this.toast_for(crate::trf!("Vault place not kept: {}", e), 8, cx);
                    }
                    // The recovery key, shown once (mockup 35i: "shown next"); without one, the
                    // account (if signed in) is reached at once.
                    match recovery {
                        Some(key) => {
                            if let Some(s) = this.session() {
                                s.security.dialog =
                                    Some(crate::screens::security::SecDialog::RecoveryKey(key));
                            }
                        }
                        None => this.resume_github(window, cx),
                    }
                    if let Some(e) = failed {
                        this.toast_for(crate::trf!("Not joined: {}", e), 8, cx);
                        if let Some(s) = this.session() {
                            s.tab = Tab::Settings;
                            s.settings_page = "Organization";
                        }
                    }
                }
                Err(e) => {
                    if let Phase::Welcome(w) = &mut this.phase {
                        w.busy = false;
                        w.error = Some(e.into());
                    }
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    pub fn unlock(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Phase::Unlock(u) = &mut self.phase else {
            return;
        };
        if u.busy {
            return;
        }
        let pw = u.password.read(cx).value().to_string();
        if pw.is_empty() {
            return;
        }
        u.busy = true;
        u.error = None;
        cx.notify();
        let path = self.path.clone();
        let demo = self.demo;
        cx.spawn_in(window, async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    let mut v = LockedVault::open(&path).and_then(|l| l.unlock(&pw))?;
                    // Audit S-12: weak key derivation settings are raised to the defaults.
                    if !demo && v.kdf().is_ok_and(|k| !k.meets_floor()) {
                        let _ = v.upgrade_kdf(&pw, seamline_crypto::KdfParams::default());
                    }
                    Ok::<_, cleis_store::StoreError>(v)
                })
                .await;
            this.update_in(cx, |this, window, cx| match res {
                Ok(v) => {
                    this.enter(v, window, cx);
                }
                Err(e) => {
                    if let Phase::Unlock(u) = &mut this.phase {
                        u.busy = false;
                        u.error = Some(match e {
                            cleis_store::StoreError::WrongPassword => tr("Wrong password").into(),
                            cleis_store::StoreError::NoPassword => {
                                tr("This vault has no password: use the recovery key").into()
                            }
                            other => other.to_string().into(),
                        });
                        u.password.update(cx, |s, cx| {
                            s.set_value("", window, cx);
                            s.focus(window, cx);
                        });
                    }
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// The unlock failed: the message, the boxes emptied.
    fn unlock_failed(&mut self, msg: SharedString, window: &mut Window, cx: &mut Context<Self>) {
        if let Phase::Unlock(u) = &mut self.phase {
            u.busy = false;
            u.error = Some(msg);
            for i in [&u.password, &u.recovery_key] {
                i.update(cx, |s, cx| s.set_value("", window, cx));
            }
        }
        cx.notify();
    }

    /// Windows Hello (D-76): the prompt, then the vault opens with this computer's key.
    pub fn unlock_hello(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Phase::Unlock(u) = &mut self.phase else {
            return;
        };
        if u.busy {
            return;
        }
        let Some(challenge) = crate::opening::hello_challenge(&self.path) else {
            return;
        };
        u.busy = true;
        u.error = None;
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let key = cx
                .background_executor()
                .spawn(async move { crate::opening::hello_key(&challenge) })
                .await;
            this.update_in(cx, |this, window, cx| {
                match key.and_then(|k| crate::opening::open(&this.path, Some(&k))) {
                    Ok(v) => this.enter(v, window, cx),
                    Err(e) => this.unlock_failed(crate::i18n::tr_dynamic(&e).into(), window, cx),
                }
            })
            .ok();
        })
        .detach();
    }

    /// Locked with Windows Hello / Touch ID (28/11/2026): shown in front, the prompt comes by
    /// itself, once until the window is left; leaving it lets the next return ask again.
    pub fn window_activation(&mut self, active: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Phase::Unlock(u) = &mut self.phase else {
            return;
        };
        if !active {
            if !u.busy {
                u.hello_asked = false;
            }
            return;
        }
        if u.mode != crate::opening::Mode::Hello
            || u.busy
            || u.hello_asked
            || u.recovery
            || !crate::opening::hello_available()
        {
            return;
        }
        u.hello_asked = true;
        self.unlock_hello(window, cx);
    }

    /// Nothing to type on this computer (D-76): the key kept for the Windows account opens it.
    pub fn unlock_device(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match crate::opening::open(&self.path, None) {
            Ok(v) => self.enter(v, window, cx),
            Err(e) => self.unlock_failed(crate::i18n::tr_dynamic(&e).into(), window, cx),
        }
    }

    /// Mockup 37g: the PIN typed opens the vault on this computer (Argon2id: off the interface
    /// thread); a wrong one is counted, the last allowed one sends back to the master password.
    pub fn unlock_pin(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Phase::Unlock(u) = &mut self.phase else {
            return;
        };
        let Some(p) = u.pin.as_ref() else { return };
        if u.busy || !p.full() {
            return;
        }
        let pin = p.value.clone();
        u.busy = true;
        u.error = None;
        cx.notify();
        let path = self.path.clone();
        cx.spawn_in(window, async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { crate::opening::open_pin(&path, &pin) })
                .await;
            this.update_in(cx, |this, window, cx| {
                use crate::opening::PinError;
                let msg: SharedString = match res {
                    Ok(v) => return this.enter(v, window, cx),
                    Err(PinError::Wrong(n)) => crate::trf!("Wrong PIN · {} tries left", n).into(),
                    Err(PinError::Locked) => {
                        if let Phase::Unlock(u) = &mut this.phase {
                            u.mode = crate::opening::Mode::Password;
                            u.pin = None;
                            if u.has_password {
                                u.password.update(cx, |s, cx| s.focus(window, cx));
                            }
                        }
                        tr("Too many wrong PINs: use the password").into()
                    }
                    Err(PinError::Other(e)) => crate::i18n::tr_dynamic(&e).into(),
                };
                if let Phase::Unlock(u) = &mut this.phase
                    && let Some(p) = u.pin.as_mut()
                {
                    p.clear();
                }
                this.unlock_failed(msg, window, cx);
            })
            .ok();
        })
        .detach();
    }

    /// The recovery key typed (D-76) opens the vault, master password or not.
    pub fn unlock_recovery(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Phase::Unlock(u) = &mut self.phase else {
            return;
        };
        let text = zeroize::Zeroizing::new(u.recovery_key.read(cx).value().to_string());
        if u.busy || text.trim().is_empty() {
            return;
        }
        u.busy = true;
        u.error = None;
        cx.notify();
        let path = self.path.clone();
        cx.spawn_in(window, async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(
                    async move { LockedVault::open(&path).and_then(|l| l.unlock_recovery(&text)) },
                )
                .await;
            this.update_in(cx, |this, window, cx| match res {
                Ok(v) => this.enter(v, window, cx),
                Err(e) => {
                    let msg = match e {
                        cleis_store::StoreError::WrongRecoveryKey => tr("Wrong recovery key"),
                        cleis_store::StoreError::NoRecoveryKey => {
                            tr("This vault has no recovery key")
                        }
                        _ => tr("Wrong recovery key"),
                    };
                    this.unlock_failed(msg.into(), window, cx)
                }
            })
            .ok();
        })
        .detach();
    }

    /// Opens the main window on an unlocked vault.
    pub fn enter(&mut self, vault: Vault, window: &mut Window, cx: &mut Context<Self>) {
        // Biometric unlock was removed (audit S-9): a device key left by an earlier build goes.
        let mut bio = self.path.as_os_str().to_owned();
        bio.push(".bio");
        let _ = std::fs::remove_file(std::path::PathBuf::from(bio));
        let load = || -> cleis_store::Result<_> {
            Ok((
                vault.entries()?,
                vault.trashed_entries()?,
                vault.contacts()?,
                vault.spaces()?,
                {
                    let mut c = vault.vault_columns()?;
                    c.extend(vault.contact_columns()?);
                    c
                },
                // A new vault keeps the language already shown (system's, or chosen) (U-9).
                vault.saved_preferences()?.unwrap_or_else(|| Preferences {
                    language: crate::i18n::current_tag().into(),
                    ..Preferences::default()
                }),
            ))
        };
        let (entries, trash, contacts, spaces, columns, prefs) = match load() {
            Ok(x) => x,
            Err(e) => {
                let mut u = Unlock::new(&self.path, window, cx);
                u.error = Some(crate::i18n::tr_dynamic(&e.to_string()).into());
                self.phase = Phase::Unlock(u);
                cx.notify();
                return;
            }
        };
        // The language first, so the boxes below get their placeholders in it.
        self.apply_appearance(&prefs, cx);
        let search = cx.new(|cx| InputState::new(window, cx).placeholder(tr("Search")));
        self._subs =
            vec![
                cx.subscribe_in(&search, window, |this, input, ev: &InputEvent, _, cx| {
                    let Phase::Main(s) = &mut this.phase else {
                        return;
                    };
                    match ev {
                        InputEvent::Change => {
                            s.query = input.read(cx).value().to_string();
                            s.refilter();
                            cx.notify();
                        }
                        // Enter opens the first item found (03/12/2026).
                        InputEvent::PressEnter { .. } if !s.query.is_empty() => {
                            s.selected = s.visible.first().map(|i| s.entries[*i].id);
                            cx.notify();
                        }
                        _ => {}
                    }
                }),
            ];
        let contact_trash = vault.trashed_contacts().unwrap_or_default();
        let mut s = Session {
            vault,
            entries,
            trash,
            contacts,
            dups_seen: Default::default(),
            spaces,
            columns,
            shared_labels: Vec::new(),
            contact_trash,
            undo_records: vec![],
            redo_records: vec![],
            quiet_steps: false,
            picked: Default::default(),
            picked_contacts: Default::default(),
            prefs,
            tab: Tab::Vault,
            filter: Filter::All,
            selected: None,
            search,
            search_all: None,
            query: String::new(),
            reveal: false,
            toast: None,
            hors_disque: None,
            promoted: Default::default(),
            given_everyone: Default::default(),
            visible: vec![],
            selected_contact: None,
            settings_page: "Preferences",
            recording: None,
            keys_focus: cx.focus_handle(),
            main_focus: cx.focus_handle(),
            editor: None,
            history_tab: false,
            linked_tab: false,
            link_contact_menu: false,
            confirm: None,
            backup_to_delete: None,
            place_to_erase: None,
            vault_move_to: None,
            label_to_delete: None,
            ax_attention: false,
            ax_watch: None,
            ax_state: (false, false),
            win_w: 1440.,
            win_h: 900.,
            background: None,
            nav: Default::default(),
            marquee: None,
            marquee_done: None,
            backups_all: false,
            columns_menu: None,
            import: Default::default(),
            contacts_ui: Default::default(),
            scrolls: Default::default(),
            side_flip: Default::default(),
            lang_fr: crate::i18n::is_french(),
            security: Default::default(),
            gate: None,
            last_activity: std::time::Instant::now(),
            parts_locked: false,
            part_unlock: None,
            fill_grace: None,
            part_view: None,
            org_card: None,
            part_asking: false,
            sync: crate::sync::load_config(&self.path),
            sync_menu: false,
            place_menu: None,
            shared: Default::default(),
            mailbox: Default::default(),
            billing: Default::default(),
            account_menu: false,
            profile_edit: None,
            health: Default::default(),
            leaks: Default::default(),
            pref_menu: None,
            vault_filter: Default::default(),
            filter_menu: false,
            picked_move: false,
            vault_cards: false,
            org: None,
            folder: None,
            place: None,
            other_vault: None,
            account_pick: None,
            folder_menu: None,
            customize: false,
            resize: None,
            panel_drag: None,
            leaving: Default::default(),
            leaving_entry: None,
            tab_drag_x: None,
            leaving_contact: None,
            calendar: None,
            wheel: None,
            tab_dir: 0.,
            opening: crate::opening::mode(&self.path),
            after_password: None,
            ctx: None,
            orgs_idle: vec![],
            essai: false,
            vault_name: None,
            scope: Scope::All,
            join: Default::default(),
            join_subs: vec![],
            erase: None,
            pin_setup: None,
            history: Default::default(),
            rolled_day: 0,
            agenda: Default::default(),
            library: Default::default(),
        };
        // 14/12/2026: the contact types retired (their fields kept when a contact fills them),
        // the organizations' label colours, the fields contacts carry.
        crate::screens::contact_fields::retire_types(&mut s);
        crate::screens::contact_fields::load_shared(&mut s);
        match s.prefs.start_in.as_str() {
            "contacts" if s.prefs.tabs.contacts => s.tab = Tab::Contacts,
            // Mockup 49e: one Vault tab, My vault's section (all its folders).
            "vault:personal" if !s.vault_tabs() => s.filter = Filter::Personal,
            _ => {}
        }
        s.refilter();
        window.focus(&s.main_focus.clone(), cx);
        self.phase = Phase::Main(Box::new(s));
        // Opened by the start key of "Tabs" locking: the tabs chosen locked at once.
        if std::mem::take(&mut self.start_locked) {
            let parts = self
                .session()
                .is_some_and(|s| s.prefs.lock_parts && !s.prefs.locked_parts.is_empty());
            if parts {
                self.lock_parts(cx);
            }
        }
        self.keep_start_key();
        self.load_agenda();
        self.load_org(cx);
        // D-176: this computer among the vault's devices.
        self.note_device();
        self.take_calendar_after(cx);
        self.roll_renewals(cx);
        // Mockup 77c (user's request, 13/12/2026): leaks asked at each start.
        self.check_leaks(true, cx);
        // Start in a vault tab (mockup 37k): known once the organizations are loaded.
        let start = self.session().and_then(|s| {
            let key = s.prefs.start_in.strip_prefix("vault:")?;
            if !s.vault_tabs() {
                return None;
            }
            if key == "personal" {
                Some(Scope::Personal)
            } else {
                s.org_tabs()
                    .iter()
                    .any(|(k, _)| k == key)
                    .then(|| Scope::Org(key.to_owned()))
            }
        });
        if let Some(scope) = start {
            self.open_tab(Tab::Vault, Some(scope), cx);
        }
        // 04/12/2026: Start in another tab of the navigation (when it is shown).
        let other = self.session().and_then(|s| {
            let t = &s.prefs.tabs;
            match s.prefs.start_in.as_str() {
                "library" if t.library => Some(Tab::Library),
                "calendar" if t.calendar => Some(Tab::Calendar),
                "health" if t.health => Some(Tab::Health),
                "billing" if t.billing => Some(Tab::Billing),
                "activity" if t.activity && s.all_orgs().next().is_some() => Some(Tab::Activity),
                _ => None,
            }
        });
        if let Some(tab) = other {
            self.open_tab(tab, None, cx);
        }
        self.start_tab = self.session().map(|s| s.tab);
        self.open_gate(window, cx);
        self.check_accessibility(cx);
        if !cfg!(test) && !self.no_shortcuts {
            self.sync_autofill(cx);
        }
        self.sync_open_at_login();
        cx.notify();
    }

    pub fn lock(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // What was typed and not saved yet goes first.
        self.flush_edits(cx);
        // Files opened with the computer's apps: their copies erased (D-157).
        self.erase_opened_copies();
        // Last changes sent before the keys are wiped.
        // A remote place, main or copy (mockup 49f): sent off the interface after locking.
        let remote = matches!(&self.phase, Phase::Main(s)
            if s.sync.auto && s.sync.place.is_some() && s.gate.is_none()
                && (s.sync.remote.is_some() || s.sync.copies.iter().any(|c| c.remote.is_some())));
        if let Phase::Main(s) = &self.phase
            && s.sync.auto
            && s.sync.place.is_some()
            && s.gate.is_none()
            && !remote
        {
            self.sync(true, cx);
        }
        if let Phase::Main(_) = self.phase {
            let old = self.show_unlock_taking(window, cx);
            // GitHub / SFTP (audit L-5): the vault lives on in the background until its last
            // changes are sent, then it is dropped and its keys wiped.
            if remote && let Some(Phase::Main(s)) = old {
                let s = *s;
                let path = self.path.clone();
                cx.background_spawn(async move {
                    if let Err(e) = crate::sync::remote_sync_detached(s.vault, s.sync, &path) {
                        cleis_autofill::log(&crate::trf!("sync on lock: {}", e));
                    }
                })
                .detach();
            }
        }
    }

    /// After a language change: the placeholders of the boxes that stay, and the inspector
    /// boxes made again (U-9).
    pub fn refresh_language(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let fr = crate::i18n::is_french();
        let Phase::Main(s) = &mut self.phase else {
            return;
        };
        if s.lang_fr == fr {
            return;
        }
        s.lang_fr = fr;
        s.editor = None;
        s.contacts_ui.editor = None;
        let mut boxes = vec![(s.search.clone(), "Search")];
        if let Some(i) = &s.contacts_ui.search {
            boxes.push((i.clone(), "Search"));
        }
        for o in s.org.iter().chain(s.orgs_idle.iter()) {
            boxes.extend(o.ui.search.iter().map(|i| (i.clone(), "Search")));
            boxes.extend(o.ui.log_search.iter().map(|i| (i.clone(), "Search")));
        }
        for (i, ph) in boxes {
            i.update(cx, |i, cx| i.set_placeholder(tr(ph), window, cx));
        }
    }

    /// Applies theme and accent from the preferences (and remembers them for the unlock screen).
    pub fn apply_appearance(&mut self, prefs: &Preferences, cx: &mut Context<Self>) {
        crate::i18n::set_language(&prefs.language);
        self.update.pre = prefs.update_prereleases;
        let mut a = Appearance::from_prefs(prefs);
        if let Some(m) = self.forced_mode {
            a.mode = m;
        }
        theme::apply(&a, cx);
        save_appearance(prefs);
        cx.notify();
    }

    /// Short message at the bottom of the main window.
    pub fn toast(&mut self, msg: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.toast_for(msg, 4, cx);
    }

    /// [`Self::toast`] kept on screen `secs` seconds (errors stay longer).
    pub fn toast_for(&mut self, msg: impl Into<SharedString>, secs: u64, cx: &mut Context<Self>) {
        let Phase::Main(s) = &mut self.phase else {
            return;
        };
        let msg: SharedString = crate::i18n::tr_dynamic(&msg.into()).into();
        s.toast = Some(msg.clone());
        self.clear_toast_after(msg, Duration::from_secs(secs), cx);
    }

    /// Plans the removal of a message set directly in `Session::toast` (render calls it): a
    /// confirmation such as "Saved" goes after 1.5 s, anything else after 4 s.
    pub fn watch_toast(&mut self, cx: &mut Context<Self>) {
        // D-209: a move of the data folder that did not happen, said once the window is open.
        if let Phase::Main(s) = &mut self.phase
            && s.toast.is_none()
            && let Some(n) = crate::folders::take_notice()
        {
            s.toast = Some(
                crate::trf!(
                    "Cleis' data stays in its old folder: {}",
                    crate::i18n::tr_dynamic(&n)
                )
                .into(),
            );
        }
        let Phase::Main(s) = &self.phase else { return };
        let Some(msg) = s.toast.clone() else {
            self.toast_seen = None;
            return;
        };
        if self.toast_seen.as_ref() == Some(&msg) {
            return;
        }
        let short = [tr("Saved"), tr("Copied")].contains(&msg.as_ref());
        let after = Duration::from_millis(if short { 1500 } else { 4000 });
        self.clear_toast_after(msg, after, cx);
    }

    fn clear_toast_after(&mut self, msg: SharedString, after: Duration, cx: &mut Context<Self>) {
        self.toast_seen = Some(msg.clone());
        self.toast_life = after;
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(after).await;
            this.update(cx, |this, cx| {
                if let Phase::Main(s) = &mut this.phase
                    && s.toast.as_ref() == Some(&msg)
                {
                    s.toast = None;
                    this.toast_seen = None;
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Copies a secret and clears the clipboard after the preference delay, if unchanged.
    pub fn copy(&mut self, text: String, what: &str, cx: &mut Context<Self>) {
        let once = matches!(&self.phase, Phase::Main(s) if s.prefs.clipboard_after_paste);
        self.copy_with(text, what, once, cx);
    }

    /// [`Self::copy`]; `once` (D-177): given to the first paste only, then cleared, where the
    /// system allows it (Windows, macOS); elsewhere the usual copy and its delay.
    pub fn copy_with(&mut self, text: String, what: &str, once: bool, cx: &mut Context<Self>) {
        let delay = if let Phase::Main(s) = &self.phase {
            s.prefs.clipboard_clear_secs
        } else {
            None
        };
        let given_once = once
            && !self.no_shortcuts
            && cleis_autofill::copy_once(&text, delay.map(|d| Duration::from_secs(u64::from(d))))
                .is_ok();
        if !given_once {
            cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
        }
        let delay = if let Phase::Main(s) = &mut self.phase {
            s.toast = Some(if given_once {
                crate::trf!("{} copied for one paste", crate::i18n::tr_owned(what)).into()
            } else {
                crate::trf!("{} copied", crate::i18n::tr_owned(what)).into()
            });
            // The system clears it itself (after the paste, or after the delay).
            delay.filter(|_| !given_once)
        } else {
            None
        };
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(1800))
                .await;
            this.update(cx, |this, cx| {
                if let Phase::Main(s) = &mut this.phase {
                    s.toast = None;
                }
                cx.notify();
            })
            .ok();
            if let Some(secs) = delay {
                cx.background_executor()
                    .timer(Duration::from_secs(u64::from(secs).saturating_sub(2)))
                    .await;
                cx.update(|cx| {
                    if cx.read_from_clipboard().and_then(|c| c.text()).as_deref()
                        == Some(text.as_str())
                    {
                        cx.write_to_clipboard(ClipboardItem::new_string(String::new()));
                    }
                });
            }
        })
        .detach();
    }

    /// [`Self::copy`] of an item's field; an organization's item is written to its log.
    pub fn copy_of(&mut self, entry: EntryId, text: String, what: &str, cx: &mut Context<Self>) {
        self.copy_of_from(entry, text, what, None, cx)
    }

    /// [`Self::copy_of`] asked from Quick Access over `fg` (14/12/2026): a locked part is
    /// unlocked as for a fill, Cleis's window stays where it is.
    pub fn copy_of_from(
        &mut self,
        entry: EntryId,
        text: String,
        what: &str,
        fg: Option<cleis_autofill::Foreground>,
        cx: &mut Context<Self>,
    ) {
        // Mockup 63: an item of a locked part asks the unlock method first.
        if let Some(s) = self.session()
            && let Some(e) = s.entries.iter().find(|e| e.id == entry)
            && s.hides("vault", e.space)
            && !s.fill_free()
        {
            self.ask_part(
                crate::screens::parts::PartWait::Copy {
                    entry,
                    text: zeroize::Zeroizing::new(text),
                    what: what.to_owned(),
                    fg,
                },
                cx,
            );
            return;
        }
        // Audit L-4: the role's "Copy, fill" right.
        if let Some(s) = self.session()
            && s.entries
                .iter()
                .find(|e| e.id == entry)
                .is_some_and(|e| !s.may(e.space, cleis_core::org::Perm::Fill))
        {
            s.toast = Some(tr("Your role does not allow copying this item").into());
            cx.notify();
            return;
        }
        if let Some(e) = self
            .session()
            .and_then(|s| s.entries.iter().find(|e| e.id == entry).cloned())
        {
            self.org_report(
                cleis_core::org::Action::Copied,
                &e,
                &what.to_lowercase(),
                cx,
            );
        }
        // D-177: the organization asks that its items go away after the first paste.
        let once = self.session().is_some_and(|s| {
            s.prefs.clipboard_after_paste
                || s.entries
                    .iter()
                    .find(|e| e.id == entry)
                    .and_then(|e| s.org_of(e.space))
                    .and_then(|o| o.policy())
                    .is_some_and(|p| p.clear_after_paste)
        });
        self.copy_with(text, what, once, cx);
    }

    /// D-122: passed renewal dates of running subscriptions move to the next cycle, once a
    /// day, in the items one may edit.
    pub fn roll_renewals(&mut self, cx: &mut Context<Self>) {
        let today = cleis_core::entry::today_days();
        let Some(s) = self.session() else { return };
        if s.rolled_day == today {
            return;
        }
        s.rolled_day = today;
        let ids: Vec<EntryId> = s
            .entries
            .iter()
            .filter(|e| e.plans().iter().any(|p| p.rolled_renewal(today).is_some()))
            .filter(|e| s.may(e.space, cleis_core::org::Perm::Edit))
            .map(|e| e.id)
            .collect();
        if ids.is_empty() {
            return;
        }
        if s.editor.as_ref().is_some_and(|ed| ids.contains(&ed.entry)) {
            self.flush_editor(cx);
        }
        let Some(s) = self.session() else { return };
        for id in &ids {
            if let Some(e) = s.entries.iter_mut().find(|e| e.id == *id) {
                e.roll_renewals(today);
                e.touch(None);
                let _ = s.vault.put_entry(e);
            }
        }
        // The open item's boxes are made again with the new date.
        if s.editor.as_ref().is_some_and(|ed| ids.contains(&ed.entry)) {
            s.editor = None;
        }
        s.refilter();
        cx.notify();
    }

    pub fn touch_activity(&mut self) {
        if let Phase::Main(s) = &mut self.phase {
            s.last_activity = std::time::Instant::now();
        }
    }

    fn idle_lock_due(&self) -> bool {
        match &self.phase {
            Phase::Main(s) if s.parts_locked => false,
            Phase::Main(s) => s.lock_after().is_some_and(|m| {
                s.last_activity.elapsed() >= Duration::from_secs(u64::from(m) * 60)
            }),
            _ => false,
        }
    }

    pub fn session(&mut self) -> Option<&mut Session> {
        match &mut self.phase {
            Phase::Main(s) => Some(s),
            _ => None,
        }
    }
}

impl Render for CleisApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // The start tab kept at the first frame (anything that moved it while Cleis opened).
        // Not in the demo: its --tab is set after the opening.
        if let Some(tab) = self.start_tab.take().filter(|_| !self.demo)
            && let Phase::Main(s) = &self.phase
            && s.tab != tab
        {
            self.open_tab(tab, None, cx);
        }
        let screen = match &self.phase {
            Phase::Welcome(_) => {
                crate::screens::welcome::render(self, window, cx).into_any_element()
            }
            Phase::Unlock(_) => crate::screens::unlock::render(self, window, cx).into_any_element(),
            Phase::Main(s) if s.gate.is_some() => {
                let Some(g) = s.gate.as_ref() else {
                    unreachable!()
                };
                crate::screens::security::gate(g, &self.tokens(cx).clone(), cx).into_any_element()
            }
            Phase::Main(_) => {
                let t = self.tokens(cx).clone();
                let gh = crate::screens::github::dialog(self, &t, cx)
                    .or_else(|| crate::screens::cloud::dialog(self, &t, cx))
                    .or_else(|| crate::screens::data_place::dialog(self, &t, cx))
                    .or_else(|| {
                        if self.fill_popup.is_some() {
                            None
                        } else {
                            crate::screens::parts::dialog(self, &t, window, cx)
                        }
                    });
                let main = crate::screens::main::render(self, window, cx).into_any_element();
                // Mockup 48j: the middle click's anchor; the pointer's moves set its speed; any
                // press stops it (and does nothing else), releasing the held wheel too.
                let anchor = self
                    .autoscroll
                    .as_ref()
                    .map(|a| crate::scroll::anchor(a, &t));
                return gpui_kit::div()
                    .size_full()
                    .relative()
                    .on_mouse_move(cx.listener(|this, e: &gpui_kit::MouseMoveEvent, _, _| {
                        this.autoscroll_move(e.position)
                    }))
                    .capture_any_mouse_down(cx.listener(|this, _, _, cx| {
                        if this.stop_autoscroll(cx) {
                            cx.stop_propagation();
                        }
                    }))
                    .on_mouse_up(
                        gpui_kit::MouseButton::Middle,
                        cx.listener(|this, _, _, cx| this.autoscroll_release(cx)),
                    )
                    .child(main)
                    .children(gh)
                    .children(anchor)
                    .into_any_element();
            }
        };
        let gh = {
            let t = self.tokens(cx).clone();
            crate::screens::github::dialog(self, &t, cx)
                .or_else(|| crate::screens::cloud::dialog(self, &t, cx))
                .or_else(|| crate::screens::data_place::dialog(self, &t, cx))
        };
        // First launch and unlock: an empty title bar in the frame colour, so the window still
        // moves and keeps its system buttons.
        let t = self.tokens(cx).clone();
        gpui_kit::div()
            .size_full()
            .flex()
            .flex_col()
            // Opaque even when the theme lets a picture through (mockup 73g): none is drawn here.
            .bg(gpui_kit::Hsla { a: 1., ..t.chrome })
            .when(!self.embedded, |d| {
                d.child(crate::ui::title_bar(&t, window, gpui_kit::div()))
            })
            .child(gpui_kit::div().flex_1().min_h_0().child(screen))
            .when_some(gh, |d, dlg| d.relative().child(dlg))
            .into_any_element()
    }
}

/// The appearance kept in clear, removed with the account (mockup 37m).
pub fn forget_appearance() {
    if cfg!(test) {
        return;
    }
    if let Some(p) = appearance_path() {
        let _ = std::fs::remove_file(p);
    }
}

fn appearance_path() -> Option<PathBuf> {
    crate::folders::appearance_file()
}

/// Theme and accent are not secret: kept in clear so the unlock screen already looks right.
fn save_appearance(p: &Preferences) {
    if cfg!(test) {
        return;
    }
    let Some(path) = appearance_path() else {
        return;
    };
    let subset = serde_json::json!({
        "theme": p.theme,
        "accent": p.accent,
        "accent_scope": p.accent_scope,
        "language": p.language,
        "update_prereleases": p.update_prereleases,
        "dark_logo": p.dark_logo,
        "background": p.background,
    });
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(path, subset.to_string());
}

/// Appearance remembered from the last session, or the defaults (dark, bronze, extended).
pub fn load_appearance() -> Appearance {
    let p = appearance_path()
        .and_then(|p| std::fs::read(p).ok())
        .and_then(|b| serde_json::from_slice::<Preferences>(&b).ok())
        .map(Preferences::upgraded)
        .unwrap_or_else(|| Preferences {
            // First launch: the system's language (U-9).
            language: sys_locale::get_locale().unwrap_or_default(),
            ..Preferences::default()
        });
    // The language too, so the unlock screen speaks it (U-9).
    crate::i18n::set_language(&p.language);
    Appearance::from_prefs(&p)
}
