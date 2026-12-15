//! Screen 20 — Contacts: folders, labels, search, table or cards, inspector with inline editing;
//! screen 21 — Merge & fix. vCard import and export.

use crate::app::{CleisApp, Confirm, ConfirmAction, Session};
use crate::contact_editor::ContactEditor;
use crate::i18n::tr;
use crate::theme::*;
use crate::ui::*;
use cleis_core::column::{ColumnDef, Table};
use cleis_core::contact_edit::{Field, List};
use cleis_core::dedupe::{self, DuplicateGroup, Reason};
use cleis_core::text::{fold, matches};
use cleis_core::{Contact, ContactId, SpaceId};
use cleis_store::SpaceKind;
use gpui_kit::TestSupportExt;
use gpui_kit::component::Sizable;
use gpui_kit::component::input::{InputState, Textarea};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, Div, Entity, PathPromptOptions, SharedString, Subscription, Window,
    deferred, div, px,
};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum ContactFilter {
    #[default]
    All,
    Favorites,
    /// Birthdays in the next 30 days.
    Birthdays,
    Folder(SpaceId),
    Label(String),
    Merge,
    /// "My contacts": every personal contact (27/11/2026, as My vault).
    Mine,
    /// An organization's section: all its contacts (its key).
    Org(String),
    /// Contacts outside any folder: the personal ones not in a folder of their own, and each
    /// organization's "Uncategorized" (a shortcut, with All contacts).
    Uncategorized,
    /// Contacts deleted, restorable (30/11/2026).
    Trash,
    /// Importing a file (D-161): its columns, then the review.
    Import,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContactMenu {
    More,
    /// The inspector's avatar: choose or remove the photo (mockup 36e).
    Photo,
    AddLabel,
    /// D-252: Trades › +.
    AddTrade,
    Link,
    /// The type of an email, phone, address or website row (mockup 48e).
    Kind(List, usize),
    /// "Add a field" (D-159; per person since 14/12/2026).
    AddField,
    /// Merge & fix › E-mail addresses: an address's ⋯ (mockup 59f).
    Mail(usize),
}

#[derive(Default)]
pub struct ContactsUi {
    pub filter: ContactFilter,
    /// Mockup 82a: the Trades and Labels boxes unfolded (all their chips, not two lines).
    pub tags_open: (bool, bool),
    /// The label whose menu is open (mockup 71c).
    pub label_aim: Option<String>,
    /// The field asked about before it is deleted (10/12/2026).
    pub field_aim: Option<cleis_core::ColumnId>,
    /// A label renamed in place: its name before, its box.
    pub label_rename: Option<(String, Entity<InputState>, Subscription)>,
    /// The cards' area width at the last frame (how many cards a row holds).
    pub cards_w: std::rc::Rc<std::cell::Cell<f32>>,
    /// 13/12/2026: the section chosen last (All, My contacts, an organization, a folder); a
    /// label chosen keeps it, and the labels listed are those its contacts carry.
    pub section: std::rc::Rc<std::cell::RefCell<ContactFilter>>,
    pub search: Option<Entity<InputState>>,
    pub query: String,
    pub editor: Option<ContactEditor>,
    /// 0 Details, 1 Linked, 2 History, 3 Billing (70g).
    pub tab: u8,
    pub menu: Option<ContactMenu>,
    pub cards: bool,
    /// Box of the new folder being named (sidebar +).
    pub new_folder: Option<Entity<InputState>>,
    /// The organization the folder being named goes to (`None`: personal).
    pub new_folder_org: Option<String>,
    /// Merge & fix: group opened for review, and the contact kept.
    pub review: Option<(Vec<ContactId>, ContactId)>,
    /// Merge & fix › E-mail addresses (mockup 59f).
    pub mail: crate::mail_check::MailCheck,
    pub focus_next: Option<Field>,
    pub subs: Vec<Subscription>,
    /// The menu of a section's "+" (`Some(None)`: My contacts, else an organization's key).
    pub add_menu: Option<Option<String>>,
    /// A field being made from "Add a field".
    pub new_field: Option<super::contact_fields::NewField>,
    /// Fields added to a contact since it was opened (shown empty until typed in).
    pub added_fields: Option<(ContactId, Vec<cleis_core::ColumnId>)>,
    /// D-252: the custom field whose box takes the keyboard when the boxes are made again.
    pub focus_custom: Option<cleis_core::ColumnId>,
    /// D-252: Birthday added from "Add a field" to this contact (shown empty until typed in).
    pub added_birthday: Option<ContactId>,
    /// Contacts › Import (D-161).
    pub import: super::contact_import::ContactImportUi,
    /// Filter (D-184, as the Vault's): what the list keeps, its menu, when it closed.
    pub picks: ContactPicks,
    pub filter_open: bool,
    pub filter_closed: Option<std::time::Instant>,
}

/// The Contacts' filters (D-184): each one ticked narrows the list.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ContactPicks {
    pub favorites: bool,
    pub birthday: bool,
    pub email: bool,
    pub phone: bool,
    pub labels: std::collections::BTreeSet<String>,
}

impl ContactPicks {
    pub fn count(&self) -> usize {
        usize::from(self.favorites)
            + usize::from(self.birthday)
            + usize::from(self.email)
            + usize::from(self.phone)
            + self.labels.len()
    }

    pub fn keeps(&self, c: &Contact) -> bool {
        (!self.favorites || c.favorite)
            && (!self.birthday || c.birthday.is_some())
            && (!self.email || !c.emails.is_empty())
            && (!self.phone || !c.phones.is_empty())
            // D-252: a trade and a label ticked: both kept (each group by itself any of).
            && [true, false].into_iter().all(|trade| {
                let mut ks = self
                    .labels
                    .iter()
                    .filter(|k| super::contact_labels::is_trade(k) == trade)
                    .peekable();
                ks.peek().is_none() || ks.any(|k| super::contact_labels::has(c, k))
            })
    }
}

/// Which filter a line of the menu turns on or off.
#[derive(Clone, Debug)]
enum Pick {
    Favorites,
    Birthday,
    Email,
    Phone,
    Label(String),
}

fn tip(
    text: &'static str,
) -> impl Fn(&mut Window, &mut gpui_kit::App) -> gpui_kit::AnyView + 'static {
    move |window, cx| {
        gpui_kit::component::tooltip::Tooltip::new(crate::i18n::tr_dynamic(text)).build(window, cx)
    }
}

fn today_md() -> (u8, u8) {
    let (_, m, d) = crate::format::civil(cleis_core::now().div_euclid(86_400));
    (m as u8, d as u8)
}

fn birthday_soon(c: &Contact) -> bool {
    let (m, d) = today_md();
    c.birthday.is_some_and(|b| b.days_until(m, d) <= 30)
}

pub fn duplicates(s: &Session) -> std::rc::Rc<Vec<DuplicateGroup>> {
    use std::hash::{Hash, Hasher};
    // The same contacts (each one's id and last change) and the same pairs set aside: the
    // same groups.
    let mut h = std::collections::hash_map::DefaultHasher::new();
    s.contacts.len().hash(&mut h);
    for c in &s.contacts {
        c.id.hash(&mut h);
        c.updated.hash(&mut h);
    }
    s.prefs.not_duplicates.hash(&mut h);
    let key = h.finish();
    if let Some((k, v)) = s.dups_seen.borrow().as_ref()
        && *k == key
    {
        return v.clone();
    }
    let v = std::rc::Rc::new(dedupe::find_duplicates(
        &s.contacts,
        &s.prefs.not_duplicates,
    ));
    *s.dups_seen.borrow_mut() = Some((key, v.clone()));
    v
}

/// Contacts listed with the current folder, label and search, sorted by name (birthdays: by
/// date).
impl CleisApp {
    /// A contact shown from elsewhere (a page's link, an event, a task; D-183): the Contacts
    /// tab opened as the other tabs are, its card open; the list widened to all contacts, its
    /// search emptied, when they would hide it; the trash when it is there.
    pub fn show_contact(&mut self, id: ContactId, window: &mut Window, cx: &mut Context<Self>) {
        self.open_tab(crate::app::Tab::Contacts, None, cx);
        if let Some(s) = self.session() {
            let trashed = s.contact_trash.iter().any(|c| c.id == id);
            if trashed {
                s.contacts_ui.filter = ContactFilter::Trash;
            } else if !listed(s).iter().any(|c| c.id == id) {
                s.contacts_ui.filter = ContactFilter::All;
                if !listed(s).iter().any(|c| c.id == id) {
                    s.contacts_ui.query.clear();
                    if let Some(st) = s.contacts_ui.search.clone() {
                        st.update(cx, |st, cx| st.set_value("", window, cx));
                    }
                }
            }
            s.selected_contact = Some(id);
        }
        cx.notify();
    }
}

/// "Filter" (D-184), as in the Vault: its menu under it.
fn filter_button(s: &Session, t: &Tokens, cx: &mut Context<CleisApp>) -> impl IntoElement {
    let ui = &s.contacts_ui;
    let n = ui.picks.count();
    let row = |id: String,
               label: String,
               on: bool,
               count: usize,
               pick: Pick,
               dot: Option<gpui_kit::Hsla>| {
        div()
            .id(SharedString::from(id))
            .h(px(28.))
            .px(px(8.))
            .flex()
            .items_center()
            .gap(px(8.))
            .rounded(RADIUS_SM)
            .cursor_pointer()
            .hover(|d| d.bg(t.surface_hover))
            .child(crate::ui::tick_box(t, on))
            .when_some(dot, |d, c| d.child(crate::ui::colour_mark(c)))
            .child(div().flex_1().truncate().child(label))
            .child(
                div()
                    .text_size(TEXT_SM)
                    .text_color(t.text_faint)
                    .child(count.to_string()),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                if let Some(s) = this.session() {
                    let p = &mut s.contacts_ui.picks;
                    match &pick {
                        Pick::Favorites => p.favorites = !p.favorites,
                        Pick::Birthday => p.birthday = !p.birthday,
                        Pick::Email => p.email = !p.email,
                        Pick::Phone => p.phone = !p.phone,
                        Pick::Label(l) => {
                            if !p.labels.remove(l) {
                                p.labels.insert(l.clone());
                            }
                        }
                    }
                }
                cx.notify();
            }))
            .test_support()
    };
    let head = |label: &str| {
        div()
            .px(px(8.))
            .pt(px(6.))
            .pb(px(2.))
            .text_size(TEXT_XS)
            .font_weight(W_MEDIUM)
            .text_color(t.text_muted)
            .child(crate::i18n::tr_owned(label))
    };
    let all = &s.contacts;
    let count = |f: &dyn Fn(&Contact) -> bool| all.iter().filter(|c| f(c)).count();
    let mut labels: Vec<String> = all.iter().flat_map(|c| c.labels.iter().cloned()).collect();
    labels.sort_by_key(|l| fold(l));
    labels.dedup();
    let mut trades: Vec<String> = all.iter().flat_map(|c| c.trades.iter().cloned()).collect();
    trades.sort_by_key(|l| fold(l));
    trades.dedup();
    let open = ui.filter_open;
    div()
        .relative()
        .child(
            button("contact-filter", t, BtnKind::Ghost, false)
                .when(n > 0 || open, |d| d.bg(t.surface_hover))
                .child(icon("filter", 16., t.text_muted))
                .child(if n > 0 {
                    crate::trf!("Filter · {}", n)
                } else {
                    tr("Filter").to_owned()
                })
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Some(s) = this.session() {
                        let ui = &mut s.contacts_ui;
                        let just = ui
                            .filter_closed
                            .take()
                            .is_some_and(|t| t.elapsed() < std::time::Duration::from_millis(400));
                        if !just {
                            ui.filter_open = !ui.filter_open;
                        }
                    }
                    cx.notify();
                }))
                .test_support(),
        )
        .when(open, |d| {
            let p = &ui.picks;
            let mut m = menu_box(t)
                .relative()
                .w(px(260.))
                .max_h(px(480.))
                .id("contact-filter-menu")
                .overflow_y_scroll()
                .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                    if let Some(s) = this.session() {
                        s.contacts_ui.filter_open = false;
                        s.contacts_ui.filter_closed = Some(std::time::Instant::now());
                    }
                    cx.notify();
                }))
                .child(head("Show"))
                .child(row(
                    "cfp-fav".into(),
                    tr("Favorites").into(),
                    p.favorites,
                    count(&|c| c.favorite),
                    Pick::Favorites,
                    None,
                ))
                .child(row(
                    "cfp-bday".into(),
                    tr("With a birthday").into(),
                    p.birthday,
                    count(&|c| c.birthday.is_some()),
                    Pick::Birthday,
                    None,
                ))
                .child(row(
                    "cfp-mail".into(),
                    tr("With an e-mail").into(),
                    p.email,
                    count(&|c| !c.emails.is_empty()),
                    Pick::Email,
                    None,
                ))
                .child(row(
                    "cfp-phone".into(),
                    tr("With a phone").into(),
                    p.phone,
                    count(&|c| !c.phones.is_empty()),
                    Pick::Phone,
                    None,
                ));
            // D-252 (mockup 79a): the trades in their own group, before the labels.
            if !trades.is_empty() {
                m = m
                    .child(div().h(px(1.)).my(px(4.)).bg(t.line))
                    .child(head("Trades"));
                for l in trades {
                    let k = super::contact_labels::trade_key(&l);
                    let on = p.labels.contains(&k);
                    let n = count(&|c| c.trades.contains(&l));
                    m = m.child(row(
                        format!("cfp-trade-{l}"),
                        l.clone(),
                        on,
                        n,
                        Pick::Label(k.clone()),
                        Some(super::contact_labels::dot(s, t, &k)),
                    ));
                }
            }
            if !labels.is_empty() {
                m = m
                    .child(div().h(px(1.)).my(px(4.)).bg(t.line))
                    .child(head("Labels"));
                for l in labels {
                    let on = p.labels.contains(&l);
                    let n = count(&|c| c.labels.contains(&l));
                    m = m.child(row(
                        format!("cfp-label-{l}"),
                        l.clone(),
                        on,
                        n,
                        Pick::Label(l.clone()),
                        Some(super::contact_labels::dot(s, t, &l)),
                    ));
                }
            }
            if p.count() > 0 {
                m = m.child(div().h(px(1.)).my(px(4.)).bg(t.line)).child(
                    menu_item("cfp-clear", t, Some("x"), tr("Clear filters"), false)
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(s) = this.session() {
                                s.contacts_ui.picks = ContactPicks::default();
                            }
                            cx.notify();
                        }))
                        .test_support(),
                );
            }
            d.child(crate::ui::popup_below_left(
                crate::ui::drop_in(m),
                CONTROL_MD,
            ))
        })
}

/// The section a label belongs to (13/12/2026): the filter itself when it is one, the one
/// kept while a label is chosen, every contact otherwise.
pub fn label_section(s: &Session) -> ContactFilter {
    let ui = &s.contacts_ui;
    match &ui.filter {
        f @ (ContactFilter::All
        | ContactFilter::Mine
        | ContactFilter::Org(_)
        | ContactFilter::Folder(_)
        | ContactFilter::Uncategorized) => {
            *ui.section.borrow_mut() = f.clone();
            f.clone()
        }
        ContactFilter::Label(_) => ui.section.borrow().clone(),
        _ => {
            *ui.section.borrow_mut() = ContactFilter::All;
            ContactFilter::All
        }
    }
}

/// `c` is in what `f` shows.
fn shows(s: &Session, f: &ContactFilter, c: &Contact) -> bool {
    match f {
        ContactFilter::All | ContactFilter::Merge => true,
        ContactFilter::Favorites => c.favorite,
        ContactFilter::Birthdays => birthday_soon(c),
        ContactFilter::Folder(sp) => c.space == *sp,
        ContactFilter::Label(l) => {
            super::contact_labels::has(c, l) && shows(s, &label_section(s), c)
        }
        ContactFilter::Mine => s.org_of(c.space).is_none() && is_personal(s, c.space),
        ContactFilter::Org(k) => s.org_of(c.space).is_some_and(|o| o.m.key() == *k),
        ContactFilter::Uncategorized => is_uncategorized(s, c.space),
        ContactFilter::Trash | ContactFilter::Import => false,
    }
}

pub fn listed(s: &Session) -> Vec<&Contact> {
    let ui = &s.contacts_ui;
    let q = ui.query.trim();
    let mut v: Vec<&Contact> = s
        .contacts
        .iter()
        .filter(|c| shows(s, &ui.filter, c))
        .filter(|c| q.is_empty() || matches(&c.search_text(), q))
        .filter(|c| ui.picks.keeps(c))
        // Mockup 63: a locked part stays out of the lists.
        .filter(|c| !s.hides("contacts", c.space))
        .collect();
    let by_column = s.prefs.contact_sort.as_ref().and_then(|cs| {
        s.columns
            .iter()
            .find(|c| c.table == cleis_core::column::Table::Contacts && c.id.0 == cs.column)
            .map(|c| (c, cs.desc))
    });
    if ui.filter == ContactFilter::Birthdays {
        let (m, d) = today_md();
        v.sort_by_key(|c| c.birthday.map(|b| b.days_until(m, d)).unwrap_or(999));
    } else if let Some((col, desc)) = by_column {
        // A column's heading clicked (03/12/2026): that column, up or down, by name within ties.
        v.sort_by_cached_key(|c| fold(&c.display_name()));
        v.sort_by(|a, b| {
            cleis_core::column::SortKey::order(&contact_key(a, col), &contact_key(b, col), desc)
        });
    } else {
        v.sort_by_key(|c| fold(&c.display_name()));
    }
    // Mockup 48d: grouped by folder, by name within each.
    if folder_lines(s) {
        let ranks = s.space_ranks(true);
        v.sort_by_key(|c| {
            ranks
                .get(&c.space)
                .copied()
                .unwrap_or((usize::MAX, usize::MAX))
        });
    }
    v
}

/// What a contact's cell in column `col` is sorted by (a secret only by being there).
fn contact_key(
    c: &Contact,
    col: &cleis_core::column::ColumnDef,
) -> Option<cleis_core::column::SortKey> {
    use cleis_core::column::{ColumnKind, SortKey};
    let v = c.cell(col)?;
    if matches!(col.kind, ColumnKind::Secret) {
        return Some(SortKey::Num(1.));
    }
    SortKey::of(&v, &col.kind)
}

/// The contacts list shows its folder lines: All contacts, My contacts, an organization's
/// section, as a table, when Preferences › Lists › Folder lines is on.
pub fn folder_lines(s: &Session) -> bool {
    s.prefs.folder_lines
        && !s.contacts_ui.cards
        && matches!(
            s.contacts_ui.filter,
            ContactFilter::All | ContactFilter::Mine | ContactFilter::Org(_)
        )
}

/// A personal contacts space.
fn is_personal(s: &Session, sp: SpaceId) -> bool {
    s.spaces
        .iter()
        .any(|x| x.id == sp && x.kind == SpaceKind::Personal)
}

/// An organization's "Uncategorized" contacts space.
fn is_unfiled(s: &Session, sp: SpaceId) -> bool {
    s.spaces.iter().any(|x| x.id == sp && x.unfiled)
}

/// Outside any folder: the default personal contacts space, or an organization's
/// "Uncategorized".
fn is_uncategorized(s: &Session, sp: SpaceId) -> bool {
    Some(sp) == personal_default(s) || is_unfiled(s, sp)
}

/// The personal contacts space new contacts go to by default ("My contacts").
pub fn personal_default(s: &Session) -> Option<SpaceId> {
    s.spaces
        .iter()
        .find(|sp| sp.for_contacts && sp.kind == SpaceKind::Personal)
        .map(|sp| sp.id)
}

/// The organization's "Uncategorized" space, if made.
pub fn unfiled_of(s: &Session, org: &str) -> Option<SpaceId> {
    s.spaces
        .iter()
        .find(|sp| sp.unfiled && s.org_of(sp.id).is_some_and(|o| o.m.key() == org))
        .map(|sp| sp.id)
}

/// The organization a contacts filter shows (its section, "Uncategorized", one of its
/// folders).
fn filter_org(s: &Session, f: &ContactFilter) -> Option<String> {
    match f {
        ContactFilter::Org(k) => Some(k.clone()),
        ContactFilter::Folder(sp) => s.org_of(*sp).map(|o| o.m.key()),
        _ => None,
    }
}

fn all_labels(s: &Session) -> Vec<(String, usize)> {
    let mut m: std::collections::BTreeMap<String, usize> = Default::default();
    for c in &s.contacts {
        for l in &c.labels {
            *m.entry(l.clone()).or_default() += 1;
        }
    }
    m.into_iter().collect()
}

/// The labels (or, D-252, the trades: their keys) the contacts of the section shown carry
/// (13/12/2026), with their count.
fn section_labels(s: &Session, trades: bool) -> Vec<(String, usize)> {
    let sec = label_section(s);
    let mut m: std::collections::BTreeMap<String, usize> = Default::default();
    for c in s
        .contacts
        .iter()
        .filter(|c| shows(s, &sec, c) && !s.hides("contacts", c.space))
    {
        if trades {
            for l in &c.trades {
                *m.entry(super::contact_labels::trade_key(l)).or_default() += 1;
            }
        } else {
            for l in &c.labels {
                *m.entry(l.clone()).or_default() += 1;
            }
        }
    }
    let mut v: Vec<(String, usize)> = m.into_iter().collect();
    v.sort_by_key(|(k, _)| fold(super::contact_labels::name_of(k)));
    v
}

pub(crate) fn side_item(
    id: impl Into<SharedString>,
    t: &Tokens,
    ico: Option<&str>,
    label: impl Into<SharedString>,
    count: Option<usize>,
    active: bool,
) -> gpui_kit::Stateful<Div> {
    let fg = if active { t.accent_text } else { t.text_muted };
    div()
        .id(gpui_kit::ElementId::Name(id.into()))
        .flex()
        .items_center()
        .gap(px(8.))
        .h(CONTROL_MD)
        .px(px(8.))
        .rounded(RADIUS_MD)
        .cursor_pointer()
        .text_color(fg)
        // The row chosen: its background fades in (D-161).
        .relative()
        .when(active, |d| d.child(active_bg(t)))
        .when(!active, |d| d.hover(|s| s.bg(t.surface_hover)))
        .when_some(ico, |d, i| d.child(icon(i, 16., fg)))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .text_ellipsis()
                .whitespace_nowrap()
                .child(crate::i18n::tr_owned(&label.into())),
        )
        .when_some(count, |d, n| {
            d.child(
                div()
                    .text_size(TEXT_SM)
                    .text_color(t.text_faint)
                    .child(n.to_string()),
            )
        })
}

pub(crate) fn group_head(t: &Tokens, label: &str) -> Div {
    div()
        .flex()
        .items_center()
        .h(px(28.))
        .px(px(8.))
        .mt(px(8.))
        .text_size(TEXT_XS)
        .font_weight(W_MEDIUM)
        .text_color(t.text_muted)
        .child(div().flex_1().child(crate::i18n::tr_owned(label)))
}

fn sidebar(s: &Session, t: &Tokens, cx: &mut Context<CleisApp>) -> gpui_kit::Stateful<Div> {
    let ui = &s.contacts_ui;
    let f = &ui.filter;
    let set = |filter: ContactFilter| {
        move |this: &mut CleisApp,
              _: &gpui_kit::ClickEvent,
              _: &mut Window,
              cx: &mut Context<CleisApp>| {
            if let Some(s) = this.session() {
                s.contacts_ui.filter = filter.clone();
                s.contacts_ui.review = None;
            }
            cx.notify();
        }
    };
    let mut side = div()
        .id("contacts-sidebar")
        .on_mouse_down(
            gpui_kit::MouseButton::Right,
            super::ctx::on_right(super::ctx::CtxTarget::ContactsSidebar, cx),
        )
        .w(crate::ui::panel_width(s, "contacts-side", SIDEBAR_W))
        .flex_none()
        .h_full()
        .map(|d| crate::ui::side_bg(d, "contacts", s, t))
        .border_r_1()
        .border_color(t.line)
        .p(px(8.))
        .flex()
        .flex_col()
        .gap(px(2.));
    // 27/11/2026: shown or hidden in Preferences › Shortcuts › Contacts, or while customizing
    // (30/11/2026: dimmed when hidden, with their eye, as in the Vault).
    let on = s.prefs.contact_shortcuts;
    let editing = s.customize;
    let eye = |r: gpui_kit::Stateful<Div>, i: usize| -> gpui_kit::AnyElement {
        if !editing {
            return r.test_support().into_any_element();
        }
        r.when(!on[i], |r| r.opacity(0.45))
            .child(
                icon_button(SharedString::from(format!("cf-eye-{i}")), t, "eye", true)
                    .tooltip(tip(if on[i] { tr("Hide") } else { tr("Show") }))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.update_prefs(|p| p.contact_shortcuts[i] = !p.contact_shortcuts[i], cx);
                    }))
                    .test_support(),
            )
            .test_support()
            .into_any_element()
    };
    if on[0] || editing {
        side = side.child(eye(
            side_item(
                "cf-all",
                t,
                Some("users"),
                tr("All contacts"),
                Some(s.contacts.len()),
                *f == ContactFilter::All,
            )
            .on_click(cx.listener(set(ContactFilter::All))),
            0,
        ));
    }
    if on[1] || editing {
        side = side.child(eye(
            side_item(
                "cf-fav",
                t,
                Some("star"),
                tr("Favorites"),
                Some(s.contacts.iter().filter(|c| c.favorite).count()),
                *f == ContactFilter::Favorites,
            )
            .on_click(cx.listener(set(ContactFilter::Favorites))),
            1,
        ));
    }
    if on[2] || editing {
        side = side.child(eye(
            side_item(
                "cf-bday",
                t,
                Some("calendar"),
                tr("Birthdays soon"),
                Some(s.contacts.iter().filter(|c| birthday_soon(c)).count()),
                *f == ContactFilter::Birthdays,
            )
            .tooltip(tip(tr("Next 30 days")))
            .on_click(cx.listener(set(ContactFilter::Birthdays))),
            2,
        ));
    }
    if on[3] || editing {
        side = side.child(eye(
            side_item(
                "cf-unfiled",
                t,
                Some("list"),
                tr("Uncategorized"),
                Some(
                    s.contacts
                        .iter()
                        .filter(|c| is_uncategorized(s, c.space))
                        .count(),
                ),
                *f == ContactFilter::Uncategorized,
            )
            .tooltip(tip(tr("Contacts outside any folder")))
            .on_click(cx.listener(set(ContactFilter::Uncategorized))),
            3,
        ));
    }
    let count = |sp: SpaceId| s.contacts.iter().filter(|c| c.space == sp).count();
    let new_folder_row = |side: gpui_kit::Stateful<Div>, org: Option<&str>| match &ui.new_folder {
        Some(input) if ui.new_folder_org.as_deref() == org => side.child(
            div()
                .pl(px(20.))
                .pr(px(4.))
                .child(Input::new(input).id("new-folder-name").small()),
        ),
        _ => side,
    };
    // 27/11/2026 (mockups 44): sections as in the Vault, their folders below.
    let section = |id: String,
                   ico: &'static str,
                   label: SharedString,
                   n: usize,
                   filter: ContactFilter,
                   add: Option<(String, Option<String>)>,
                   cx: &mut Context<CleisApp>| {
        let active = *f == filter;
        // Its folders fold under it, as in the Vault (D-161).
        let folded = s.prefs.folded_sections.contains(&id);
        let fold = super::sidebar::fold_icon(&id, ico, folded, active, t, cx);
        side_item(id.clone(), t, Some(ico), label, Some(n), active)
            .relative()
            .child(fold)
            .font_weight(W_MEDIUM)
            .when(!active, |d| d.text_color(t.text))
            // "+": a folder of this section (10/12/2026: types are made in the contact's panel
            // or in Settings, not here).
            .when_some(add, |d, (add_id, org)| {
                d.child(
                    icon_button(SharedString::from(add_id), t, "plus", true)
                        .tooltip(tip(tr("New folder")))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            cx.stop_propagation();
                            this.start_new_folder_in(org.clone(), window, cx);
                        }))
                        .test_support(),
                )
            })
            .on_click(cx.listener(set(filter)))
            .test_support()
    };
    let sub = |id: String,
               ico: &'static str,
               label: SharedString,
               n: usize,
               filter: ContactFilter,
               cx: &mut Context<CleisApp>| {
        let folder = match &filter {
            ContactFilter::Folder(sp) => Some(*sp),
            _ => None,
        };
        let accent = t.accent_soft;
        let line = t.primary;
        let editing = s.customize;
        let personal = folder.is_some_and(|sp| s.org_of(sp).is_none());
        side_item(id, t, Some(ico), label, Some(n), *f == filter)
            .pl(px(24.))
            // D-184 (mockup 55b): customizing, a handle and a cross, as the Vault's folders.
            .when_some(folder.filter(|_| editing), |d, sp| {
                let ix = super::sidebar::ordered(s, s.spaces.iter().filter(|x| x.for_contacts))
                    .iter()
                    .position(|x| x.id == sp)
                    .unwrap_or(0);
                let name = s
                    .spaces
                    .iter()
                    .find(|x| x.id == sp)
                    .map(|x| x.name.clone())
                    .unwrap_or_default();
                d.child(crate::ui::grip_pulse(format!("cgrip-{sp}"), t, 14.))
                    .when(personal, |d| {
                        d.child(super::sidebar::remove_badge(
                            &format!("rm-cfolder-{sp}"),
                            t,
                            tr("Delete folder"),
                            cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                if let Some(s) = this.session() {
                                    s.folder = Some(crate::app::FolderDialog::Delete(sp));
                                }
                                cx.notify();
                            }),
                        ))
                    })
                    .on_drag(
                        super::dnd::DraggedSpace {
                            id: sp,
                            name: name.into(),
                            ix,
                        },
                        super::dnd::space_ghost,
                    )
                    .drag_over::<super::dnd::DraggedSpace>(move |d, from, _, _| {
                        super::dnd::drop_line(d, from.ix, ix, line)
                    })
                    .on_drop(
                        cx.listener(move |this, d: &super::dnd::DraggedSpace, _, cx| {
                            this.reorder_space(d.id, sp, cx)
                        }),
                    )
            })
            .on_click(cx.listener(set(filter)))
            // Mockup 48g: a folder's menu (Rename, Icon, Delete); a contact dropped on it moves
            // there.
            .when_some(folder, |d, sp| {
                d.on_mouse_down(
                    gpui_kit::MouseButton::Right,
                    super::ctx::on_right(super::ctx::CtxTarget::Space(sp), cx),
                )
                .drag_over::<super::dnd::DraggedContact>(move |d, _, _, _| d.bg(accent))
                .on_drop(cx.listener(
                    move |this, d: &super::dnd::DraggedContact, _, cx| {
                        this.move_contacts(d.all(), sp, cx)
                    },
                ))
            })
            .test_support()
    };
    // A folder named again in place, as in the Vault.
    let renaming = |sp: SpaceId| match &s.folder {
        Some(crate::app::FolderDialog::Rename(id, input)) if *id == sp => Some(input.clone()),
        _ => None,
    };
    // My contacts: every personal contact; its other folders below.
    let mine = s
        .contacts
        .iter()
        .filter(|c| s.org_of(c.space).is_none() && is_personal(s, c.space))
        .count();
    // A contact dropped on My contacts leaves its folder.
    let accent = t.accent_soft;
    let mine_space = personal_default(s);
    side = side.child(div().h(px(10.))).child(
        div()
            .id("cf-mine-drop")
            .rounded(RADIUS_MD)
            .drag_over::<super::dnd::DraggedContact>(move |d, _, _, _| d.bg(accent))
            .on_drop(
                cx.listener(move |this, d: &super::dnd::DraggedContact, _, cx| {
                    if let Some(sp) = mine_space {
                        this.move_contacts(d.all(), sp, cx)
                    }
                }),
            )
            .child(section(
                "cf-mine".into(),
                "user",
                tr("My contacts").into(),
                mine,
                ContactFilter::Mine,
                Some(("new-folder".into(), None)),
                cx,
            )),
    );
    let default = personal_default(s);
    let folded = |key: &str| s.prefs.folded_sections.contains(key);
    // The section's folders and types, unfolding under it (D-161).
    let mut sec = div().flex().flex_col().gap(px(2.));
    // D-184: in the order dragged while customizing.
    for sp in super::sidebar::ordered(
        s,
        s.spaces.iter().filter(|sp| {
            sp.for_contacts && sp.kind == SpaceKind::Personal && Some(sp.id) != default
        }),
    ) {
        if let Some(input) = renaming(sp.id) {
            sec = sec.child(
                div()
                    .pl(px(4.))
                    .child(super::folders::edit_row(&input, t, cx)),
            );
            continue;
        }
        sec = sec.child(sub(
            format!("cf-folder-{}", sp.id),
            crate::ui::folder_icon(sp.icon.as_deref()),
            crate::i18n::space(&sp.name).into(),
            count(sp.id),
            ContactFilter::Folder(sp.id),
            cx,
        ));
    }
    side = side.children(crate::ui::fold_section(
        s,
        "cf-mine",
        folded("cf-mine"),
        sec,
    ));
    side = new_folder_row(side, None);
    // One section per organization (D-69): all its contacts, "Uncategorized", its folders.
    for o in s.all_orgs() {
        let k = o.m.key();
        let n = s
            .contacts
            .iter()
            .filter(|c| s.org_of(c.space).is_some_and(|x| x.m.key() == k))
            .count();
        let manage = o.can(cleis_core::org::Perm::Manage);
        side = side.child(div().h(px(10.))).child(section(
            format!("cf-org-{k}"),
            if o.closes("contacts") {
                "lock"
            } else {
                "users"
            },
            o.m.name.clone().into(),
            n,
            ContactFilter::Org(k.clone()),
            manage.then(|| (format!("new-folder-{k}"), Some(k.clone()))),
            cx,
        ));
        let mut sec = div().flex().flex_col().gap(px(2.));
        for sp in super::sidebar::ordered(
            s,
            s.spaces
                .iter()
                .filter(|sp| sp.for_contacts && !sp.unfiled && o.names.contains_key(&sp.id)),
        ) {
            if let Some(input) = renaming(sp.id) {
                sec = sec.child(
                    div()
                        .pl(px(4.))
                        .child(super::folders::edit_row(&input, t, cx)),
                );
                continue;
            }
            sec = sec.child(sub(
                format!("cf-folder-{}", sp.id),
                crate::ui::folder_icon(sp.icon.as_deref()),
                crate::i18n::space(&sp.name).into(),
                count(sp.id),
                ContactFilter::Folder(sp.id),
                cx,
            ));
        }
        let key = format!("cf-org-{k}");
        side = side.children(crate::ui::fold_section(s, &key, folded(&key), sec));
        side = new_folder_row(side, Some(k.as_str()));
    }
    // Folders no membership claims (an organization left, the demo without its organization).
    let orphans: Vec<_> = s
        .spaces
        .iter()
        .filter(|sp| {
            sp.for_contacts && sp.kind == SpaceKind::Organization && s.org_of(sp.id).is_none()
        })
        .collect();
    if !orphans.is_empty() {
        side = side.child(group_head(t, tr("Shared")));
        for sp in orphans {
            side = side.child(sub(
                format!("cf-folder-{}", sp.id),
                crate::ui::folder_icon(sp.icon.as_deref()),
                crate::i18n::space(&sp.name).into(),
                count(sp.id),
                ContactFilter::Folder(sp.id),
                cx,
            ));
        }
    }
    // D-252 (mockup 79a): the trades, then the labels, each under its heading.
    for (trades, key, title) in [
        (true, "cf-trades", "Trades"),
        (false, "cf-labels", "Labels"),
    ] {
        let labels = section_labels(s, trades);
        if labels.is_empty() {
            continue;
        }
        // The labels fold under their heading (D-161).
        let lfold = s.prefs.folded_sections.contains(key);
        side = side.child(crate::ui::fold_head(key, key, title, lfold, t, cx).test_support());
        let mut lsec = div().flex().flex_col().gap(px(2.));
        for (l, n) in labels {
            let dot = super::contact_labels::dot(s, t, &l);
            // Mockup 71c: renamed in place.
            let picking = matches!(ui.menu, Some(ContactMenu::AddLabel | ContactMenu::AddTrade));
            if let Some((_, input, _)) = ui
                .label_rename
                .as_ref()
                .filter(|(o, _, _)| *o == l && !picking)
            {
                lsec = lsec.child(
                    div()
                        .capture_key_down(cx.listener(
                            |this, ev: &gpui_kit::KeyDownEvent, _, cx| {
                                if ev.keystroke.key == "escape" {
                                    cx.stop_propagation();
                                    this.cancel_label_rename(cx);
                                }
                            },
                        ))
                        .child(super::contact_labels::rename_row(input, t, dot)),
                );
                continue;
            }
            let active = *f == ContactFilter::Label(l.clone());
            let fg = if active { t.accent_text } else { t.text_muted };
            let aimed = ui.label_aim.as_deref() == Some(l.as_str()) && s.ctx.is_some();
            let more_l = l.clone();
            let row = div()
                .id(SharedString::from(format!("cf-label-{l}")))
                .group("cf-label")
                .flex()
                .items_center()
                .gap(px(8.))
                .h(CONTROL_MD)
                .px(px(8.))
                .rounded(RADIUS_MD)
                .cursor_pointer()
                .text_color(fg)
                .when(active, |d| d.bg(t.accent_soft))
                .when(!active, |d| d.hover(|s| s.bg(t.surface_hover)))
                .child(
                    div()
                        .w(px(16.))
                        .flex()
                        .justify_center()
                        .child(crate::ui::colour_mark(dot)),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .text_ellipsis()
                        .child(super::contact_labels::name_of(&l).to_owned()),
                )
                // The count, or "…" under the pointer (its menu, mockup 71c).
                .child(
                    div()
                        .text_size(TEXT_SM)
                        .text_color(t.text_faint)
                        .when(!aimed, |d| d.group_hover("cf-label", |d| d.invisible()))
                        .when(aimed, |d| d.invisible())
                        .child(n.to_string()),
                )
                .child(
                    div()
                        .absolute()
                        .right(px(4.))
                        .top_0()
                        .bottom_0()
                        .flex()
                        .items_center()
                        .child(
                            icon_button(
                                SharedString::from(format!("cf-label-more-{l}")),
                                t,
                                "more",
                                true,
                            )
                            .when(!aimed, |d| {
                                d.invisible().group_hover("cf-label", |d| d.visible())
                            })
                            .tooltip(tip("More"))
                            .on_click(cx.listener(
                                move |this, ev: &gpui_kit::ClickEvent, window, cx| {
                                    cx.stop_propagation();
                                    this.open_label_menu(&more_l, ev.position(), window, cx);
                                },
                            ))
                            .test_support(),
                        ),
                )
                .relative();
            let filter_to = ContactFilter::Label(l.clone());
            lsec = lsec.child(
                super::contact_labels::label_row_events(row, &l, cx)
                    .on_click(cx.listener(move |this, ev: &gpui_kit::ClickEvent, _, cx| {
                        if ev.click_count() < 2 {
                            if let Some(s) = this.session() {
                                s.contacts_ui.filter = filter_to.clone();
                                s.refilter();
                            }
                            cx.notify();
                        }
                    }))
                    .test_support(),
            );
        }
        if !lfold {
            side = side.child(crate::ui::unfold(
                if trades {
                    "cf-trades-in"
                } else {
                    "cf-labels-in"
                },
                lsec,
            ));
        }
    }

    let dups = duplicates(s).len();
    side.child(div().flex_1())
        .child(
            side_item(
                "cf-merge",
                t,
                Some("users"),
                tr("Merge & fix"),
                None,
                *f == ContactFilter::Merge,
            )
            .when(dups > 0, |d| {
                d.child(chip(t, Tone::Auto, dups.to_string(), false))
            })
            .tooltip(tip(tr("Possible duplicates")))
            .on_click(cx.listener(set(ContactFilter::Merge)))
            .test_support(),
        )
        .child(
            side_item(
                "cf-import",
                t,
                Some("upload"),
                tr("Import"),
                None,
                *f == ContactFilter::Import,
            )
            .tooltip(tip(tr(
                "vCard or CSV: Outlook, Google, Apple, Thunderbird, LinkedIn…",
            )))
            .on_click(cx.listener(|this, _, _, cx| this.open_contact_import(cx)))
            .test_support(),
        )
        // Trash and Customize, as in the Vault (30/11/2026).
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(2.))
                .child(
                    side_item(
                        "cf-trash",
                        t,
                        Some("trash"),
                        tr("Trash"),
                        (!s.contact_trash.is_empty()).then_some(s.contact_trash.len()),
                        *f == ContactFilter::Trash,
                    )
                    .flex_1()
                    .on_click(cx.listener(set(ContactFilter::Trash)))
                    .on_mouse_down(
                        gpui_kit::MouseButton::Right,
                        super::ctx::on_right(super::ctx::CtxTarget::ContactTrash, cx),
                    )
                    .when(s.aimed(super::ctx::CtxTarget::ContactTrash), |d| {
                        d.relative().child(super::ctx::aim_ring(t, RADIUS_MD))
                    })
                    .test_support(),
                )
                .child({
                    let editing = s.customize;
                    div()
                        .id("ccustomize")
                        .flex_none()
                        .size(CONTROL_MD)
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(RADIUS_MD)
                        .cursor_pointer()
                        .when(editing, |d| d.bg(t.accent_soft))
                        .hover(|d| d.bg(t.surface_hover))
                        .child(icon(
                            "grip",
                            16.,
                            if editing { t.accent_text } else { t.text_muted },
                        ))
                        .tooltip(tip(tr("Customize: shortcuts shown, contacts to the trash")))
                        .on_click(cx.listener(|this, _, _, cx| this.toggle_customize(cx)))
                        .test_support()
                }),
        )
}

fn cell(w: f32) -> Div {
    let d = div()
        .h_full()
        .px(px(12.))
        .flex()
        .items_center()
        .overflow_hidden()
        .whitespace_nowrap();
    col_sized(d, (w > 0.).then_some(w))
}

fn labels_row(s: &Session, t: &Tokens, c: &Contact) -> Div {
    let mut d = div().flex().gap(px(4.)).overflow_hidden();
    for l in &c.labels {
        d = d.child(super::contact_labels::chip(s, t, l));
    }
    d
}

/// D-252: a contact's trades as chips (the Trades column, the cards).
fn trades_row(s: &Session, t: &Tokens, c: &Contact) -> Div {
    let mut d = div().flex().gap(px(4.)).overflow_hidden();
    for l in &c.trades {
        d = d.child(super::contact_labels::chip(
            s,
            t,
            &super::contact_labels::trade_key(l),
        ));
    }
    d
}

fn select(
    id: ContactId,
) -> impl Fn(&mut CleisApp, &gpui_kit::ClickEvent, &mut Window, &mut Context<CleisApp>) {
    move |this, ev, window, cx| {
        // The list below must not take it as a click in the void.
        cx.stop_propagation();
        // Ctrl+click, Shift+click: several picked (D-161).
        let m = ev.modifiers();
        let cmd = if cfg!(target_os = "macos") {
            m.platform
        } else {
            m.control
        };
        if cmd || m.shift {
            this.pick_contact(id, m.shift, cx);
            return;
        }
        if let Some(s) = this.session() {
            s.picked_contacts.clear();
        }
        // 28/11/2026: a click on the contact already open closes it.
        if ev.click_count() == 1
            && this
                .session()
                .is_some_and(|s| s.selected_contact == Some(id))
        {
            this.deselect_contact(cx);
            return;
        }
        if let Some(s) = this.session() {
            s.selected_contact = Some(id);
            s.contacts_ui.menu = None;
            let f = s.main_focus.clone();
            window.focus(&f, cx);
        }
        cx.notify();
    }
}

/// Width of a contact column: dragged, kept, or as in mockup 09 (0: the rest of the row).
fn contact_col_width(s: &Session, c: &ColumnDef) -> f32 {
    let w = default_width(c);
    // D-183: wide enough for its heading in the language shown.
    let w = if w > 0. {
        w.max(crate::ui::heading_fit(&c.name))
    } else {
        0.
    };
    super::dnd::width(s, c, (w > 0.).then_some(w)).unwrap_or(0.)
}

fn default_width(c: &ColumnDef) -> f32 {
    match c.id.0.as_str() {
        "name" => 210.,
        "company" | "phone" | "job_title" | "folder" => 150.,
        "labels" | "trades" | "website" => 160.,
        "city" => 120.,
        "birthday" => 100.,
        "email" | "notes" => 0.,
        _ => 150.,
    }
}

fn contact_cell(
    s: &Session,
    c: &Contact,
    col: &ColumnDef,
    selected: bool,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> AnyElement {
    let id = c.id;
    let editing = s.customize && col.id.0 == "name";
    // Customizing, the name grows by the cross before it (as in the Vault).
    let base = cell(contact_col_width(s, col) + if editing { 48. } else { 0. });
    match col.id.0.as_str() {
        // Customize (01/12/2026, as the Vault's mockup 35f): the red cross before the contact
        // moves it to the trash (Ctrl+Z brings it back).
        "name" => base
            .gap(px(8.))
            .when(editing, |d| {
                // D-184 (mockup 55b): a handle (the row drags to a folder), then the cross.
                d.child(crate::ui::grip_pulse(format!("cgrip-row-{id}"), t, 14.))
                    .child(super::sidebar::remove_badge(
                        &format!("c-trash-{id}"),
                        t,
                        tr("Move to trash"),
                        cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.ask_delete_contact(id, cx)
                        }),
                    ))
            })
            .child(contact_avatar(t, c, 22.))
            .child(
                div()
                    .font_weight(W_MEDIUM)
                    .overflow_hidden()
                    .text_ellipsis()
                    .child(c.display_name()),
            )
            .when(c.favorite, |d| {
                d.child(icon("starFill", 12., t.warning_text))
            })
            .into_any_element(),
        "email" => {
            let email = c.primary_email().unwrap_or_default();
            base.text_color(t.text_muted)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .text_ellipsis()
                        .child(email.clone()),
                )
                .when(!email.is_empty(), |d| {
                    d.child(
                        cell_button(format!("ce-{id}"), t, "copy")
                            .tooltip(|window, cx| {
                                gpui_kit::component::tooltip::Tooltip::new(tr("Copy e-mail"))
                                    .build(window, cx)
                            })
                            .when(!selected, |d| {
                                d.invisible().group_hover("crow", |s| s.visible())
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.copy(email.clone(), "Email", cx);
                            })),
                    )
                })
                .into_any_element()
        }
        // Mockup 46d: the site opened from the list, as in the vault.
        "website" => {
            let url = c
                .cell(col)
                .map(|v| match v {
                    cleis_core::column::Value::Date(d) => crate::format::iso_date(&d),
                    v => v.display(&col.kind),
                })
                .unwrap_or_default();
            if url.is_empty() {
                return base.into_any_element();
            }
            let shown = url
                .split_once("://")
                .map_or(url.as_str(), |(_, rest)| rest)
                .trim_end_matches('/')
                .to_owned();
            let tip_text: SharedString = crate::trf!("Open {}", shown).into();
            base.text_color(t.text_muted)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .text_ellipsis()
                        .child(shown),
                )
                .child(
                    cell_button(format!("cw-{id}"), t, "external")
                        .tooltip(move |window, cx| {
                            gpui_kit::component::tooltip::Tooltip::new(tip_text.clone())
                                .build(window, cx)
                        })
                        .when(!selected, |d| {
                            d.invisible().group_hover("crow", |s| s.visible())
                        })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.open_site(&url, cx);
                        }))
                        .test_support(),
                )
                .into_any_element()
        }
        "labels" => base.child(labels_row(s, t, c)).into_any_element(),
        "trades" => base.child(trades_row(s, t, c)).into_any_element(),
        "company" => base
            .child(if c.company.is_empty() {
                "—".to_owned()
            } else {
                c.company.clone()
            })
            .into_any_element(),
        "birthday" => base
            .text_color(t.text_muted)
            .child(c.birthday.map(|b| b.display()).unwrap_or_default())
            .into_any_element(),
        "folder" => base
            .text_color(t.text_muted)
            .child(
                s.spaces
                    .iter()
                    .find(|sp| sp.id == c.space)
                    .map(|sp| crate::i18n::space(&sp.name))
                    .unwrap_or_default(),
            )
            .into_any_element(),
        _ => {
            let text = c
                .cell(col)
                .map(|v| match v {
                    cleis_core::column::Value::Date(d) => crate::format::iso_date(&d),
                    v => v.display(&col.kind),
                })
                .unwrap_or_default();
            let text =
                if matches!(col.kind, cleis_core::column::ColumnKind::Secret) && !text.is_empty() {
                    "••••••".to_owned()
                } else {
                    text
                };
            base.text_color(t.text_muted)
                .child(div().overflow_hidden().text_ellipsis().child(text))
                .into_any_element()
        }
    }
}

/// A line of the contacts' list.
enum Line {
    /// A folder's line and how many contacts it holds.
    Folder(SpaceId, usize),
    Contact(ContactId),
}

/// A contact's row in the table.
fn contact_row(
    s: &Session,
    c: &Contact,
    sel: Option<ContactId>,
    cols: &[ColumnDef],
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> gpui_kit::AnyElement {
    let id = c.id;
    let selected = sel == Some(id) || s.picked_contacts.contains(&id);
    let mut row = div()
        .id(SharedString::from(format!("c-{id}")))
        .on_drag(
            super::dnd::DraggedContact {
                id,
                name: c.display_name().into(),
                more: picked_with(s, id),
            },
            super::dnd::contact_ghost,
        )
        .group("crow")
        .w_full()
        .h(ROW_H)
        .flex_none()
        .flex()
        .border_b_1()
        .border_color(t.line)
        .cursor_pointer()
        .when(selected, |d| d.bg(t.selection))
        .when(!selected, |d| d.hover(|s| s.bg(t.surface_hover)))
        .on_mouse_down(
            gpui_kit::MouseButton::Right,
            super::ctx::on_right(super::ctx::CtxTarget::Contact(id), cx),
        )
        .on_click(cx.listener(select(id)));
    for col in cols {
        row = row.child(contact_cell(s, c, col, selected, t, cx));
    }
    if s.aimed(super::ctx::CtxTarget::Contact(id)) {
        row = row.relative().child(super::ctx::aim_ring(t, RADIUS_SM));
    }
    row.test_support().into_any_element()
}

fn table(s: &Session, list: &[&Contact], t: &Tokens, cx: &mut Context<CleisApp>) -> Div {
    let folder = match s.contacts_ui.filter {
        ContactFilter::Folder(f) => Some(f),
        _ => None,
    };
    let cols: Vec<ColumnDef> =
        cleis_core::column::visible_columns(&s.columns, Table::Contacts, folder)
            .into_iter()
            .cloned()
            .collect();
    let mut head = div()
        .w_full()
        .h(px(30.))
        .flex_none()
        .flex()
        .border_b_1()
        .border_color(t.line)
        .text_size(TEXT_XS)
        .font_weight(W_MEDIUM)
        .text_color(t.text_muted);
    let ncols = cols.len();
    // The column the list is sorted by carries the arrow (by name up when none was clicked;
    // the birthdays by date); a click on a heading sorts by it, a second one reverses.
    let sorted = (s.contacts_ui.filter != ContactFilter::Birthdays).then(|| {
        s.prefs
            .contact_sort
            .clone()
            .unwrap_or(cleis_core::settings::ColumnSort {
                column: "name".into(),
                desc: false,
            })
    });
    for (ci, c) in cols.iter().enumerate() {
        let arrow = sorted
            .as_ref()
            .filter(|x| x.column == c.id.0)
            .map(|x| if x.desc { "↓" } else { "↑" });
        let col_id = c.id.0.clone();
        head = head.child(
            cell(
                contact_col_width(s, c)
                    + if s.customize && c.id.0 == "name" {
                        48.
                    } else {
                        0.
                    },
            )
            .id(SharedString::from(format!("chead-{}", c.id.0)))
            .relative()
            .cursor_pointer()
            .hover(|d| d.text_color(t.text))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.sort_by_column(cleis_core::column::Table::Contacts, &col_id, cx)
            }))
            .on_drag_move(super::dnd::on_resize_move(c.table, &c.id, cx))
            .child(super::dnd::col_grip(c.table, &c.id, ci + 1 < ncols, t, cx))
            .when_some(arrow, |d, a| {
                d.text_color(t.text)
                    .child(format!("{} {a}", crate::i18n::tr_owned(&c.name)))
            })
            .when(arrow.is_none(), |d| d.child(crate::i18n::tr_owned(&c.name)))
            .test_support(),
        );
    }
    // The rows as lines: a folder's line, then its contacts (folded away under it, D-161).
    let lines = folder_lines(s);
    let mut shown: Vec<Line> = Vec::with_capacity(list.len());
    let mut current = None;
    let mut folded = false;
    for (k, c) in list.iter().enumerate() {
        if lines && current != Some(c.space) {
            current = Some(c.space);
            let n = list[k..].iter().take_while(|x| x.space == c.space).count();
            folded = s
                .prefs
                .folded_sections
                .contains(&super::main::line_key(c.space));
            shown.push(Line::Folder(c.space, n));
        }
        if !(lines && folded) {
            shown.push(Line::Contact(c.id));
        }
    }
    // Mockup 49c: the vault's name only when the list holds more than one vault.
    let with_vault = s.mixes_vaults(list.iter().map(|c| c.space));
    // 09/12/2026: only the rows in sight are drawn (3,000 contacts took seconds a frame).
    let shown = std::rc::Rc::new(shown);
    let row_cols = std::rc::Rc::new(cols.clone());
    let n = shown.len();
    let list_el = gpui_kit::uniform_list(
        "contacts",
        n,
        cx.processor(
            move |this: &mut CleisApp, range: std::ops::Range<usize>, _window, cx| {
                let t = this.tokens(cx).clone();
                let crate::app::Phase::Main(s) = &this.phase else {
                    return vec![];
                };
                let sel = s.selected_contact;
                range
                    .filter_map(|r| shown.get(r))
                    .filter_map(|line| match line {
                        Line::Folder(sp, n) => {
                            let (vault, name) = s.folder_label(*sp, with_vault);
                            let folded = s
                                .prefs
                                .folded_sections
                                .contains(&super::main::line_key(*sp));
                            Some(super::main::folder_line(
                                *sp, &vault, &name, *n, false, folded, &t, cx,
                            ))
                        }
                        Line::Contact(id) => {
                            let c = s.contacts.iter().find(|c| c.id == *id)?;
                            Some(contact_row(s, c, sel, &row_cols, &t, cx))
                        }
                    })
                    .collect()
            },
        ),
    )
    .track_scroll(&s.scrolls.contacts)
    .flex_1();
    // A click below the rows lets go of the contact and closes its panel.
    let rows = div()
        .id("contacts")
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .on_click(cx.listener(|this, _, _, cx| this.deselect_contact(cx)))
        .on_mouse_down(
            gpui_kit::MouseButton::Right,
            super::ctx::on_right(super::ctx::CtxTarget::ContactsVoid, cx),
        )
        .child(crate::scroll::uniform_area(
            &s.scrolls.contacts,
            list_el,
            t,
            cx,
        ));
    // D-183: past the columns' minimums, the table scrolls sideways (as the vault's).
    let min_w = crate::ui::table_min(
        cols.iter().map(|c| {
            let w = contact_col_width(s, c)
                + if s.customize && c.id.0 == "name" {
                    48.
                } else {
                    0.
                };
            (w > 0.).then_some(w)
        }),
        12.,
    );
    let table = div()
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .child(head)
        // Another folder or section: its contacts come in, as the vault's items (27/11/2026).
        .child(crate::ui::page_in(
            format!("crows-{:?}", s.contacts_ui.filter),
            div().flex_1().min_h_0().flex().flex_col().child(rows),
        ));
    crate::ui::table_x(
        "contacts-x",
        s.scrolls.handle("contacts-x"),
        min_w,
        t,
        table,
    )
}

/// A contact's card (fixed height: the cards are drawn row by row, 09/12/2026).
fn card(
    s: &Session,
    c: &Contact,
    selected: bool,
    picked: &std::collections::BTreeSet<ContactId>,
    aimed: Option<ContactId>,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> gpui_kit::AnyElement {
    let id = c.id;
    let sub = [c.job_title.as_str(), c.company.as_str()]
        .iter()
        .filter(|s| !s.is_empty())
        .copied()
        .collect::<Vec<_>>()
        .join(" · ");
    div()
        .id(SharedString::from(format!("card-{id}")))
        .on_drag(
            super::dnd::DraggedContact {
                id,
                name: c.display_name().into(),
                more: if picked.contains(&id) {
                    picked.iter().copied().collect()
                } else {
                    vec![]
                },
            },
            super::dnd::contact_ghost,
        )
        .relative()
        .when(aimed == Some(id), |d| {
            d.child(super::ctx::aim_ring(t, RADIUS_LG))
        })
        .w(px(CARD_W))
        .h(px(CARD_H))
        .flex_none()
        .overflow_hidden()
        .p(px(12.))
        .flex()
        .flex_col()
        .gap(px(8.))
        .bg(t.surface_raised)
        .border_1()
        .border_color(if selected { t.primary } else { t.line })
        .rounded(RADIUS_LG)
        .cursor_pointer()
        .hover(|d| d.bg(t.surface_hover))
        .on_mouse_down(
            gpui_kit::MouseButton::Right,
            super::ctx::on_right(super::ctx::CtxTarget::Contact(id), cx),
        )
        .on_click(cx.listener(select(id)))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(contact_avatar(t, c, 32.))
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
                                .child(c.display_name()),
                        )
                        .child(
                            div()
                                .text_size(TEXT_SM)
                                .text_color(t.text_muted)
                                .overflow_hidden()
                                .text_ellipsis()
                                .child(sub),
                        ),
                )
                .when(c.favorite, |d| {
                    d.child(icon("starFill", 12., t.warning_text))
                }),
        )
        .child(
            div()
                .text_size(TEXT_SM)
                .text_color(t.text_muted)
                .overflow_hidden()
                .text_ellipsis()
                .child(c.primary_email().unwrap_or_default()),
        )
        .child(
            div()
                .text_size(TEXT_SM)
                .text_color(t.text_muted)
                .child(c.primary_phone().unwrap_or_default()),
        )
        .child(
            div()
                .flex()
                .gap(px(4.))
                .overflow_hidden()
                .child(trades_row(s, t, c))
                .child(labels_row(s, t, c)),
        )
        .test_support()
        .into_any_element()
}

const CARD_W: f32 = 240.;
const CARD_H: f32 = 148.;
const CARD_GAP: f32 = 12.;

fn cards(s: &Session, list: &[&Contact], t: &Tokens, cx: &mut Context<CleisApp>) -> Div {
    // As many cards a row as the width measured at the last frame holds.
    let width = match s.contacts_ui.cards_w.get() {
        w if w > 0. => w,
        _ => 960.,
    };
    let per = (((width - CARD_GAP) / (CARD_W + CARD_GAP)).floor() as usize).max(1);
    let ids: std::rc::Rc<Vec<ContactId>> = std::rc::Rc::new(list.iter().map(|c| c.id).collect());
    let rows = ids.len().div_ceil(per);
    let grid = gpui_kit::uniform_list(
        "contact-cards",
        rows,
        cx.processor(
            move |this: &mut CleisApp, range: std::ops::Range<usize>, _window, cx| {
                let t = this.tokens(cx).clone();
                let crate::app::Phase::Main(s) = &this.phase else {
                    return vec![];
                };
                let sel = s
                    .contacts_ui
                    .editor
                    .as_ref()
                    .map(|e| e.contact)
                    .or(s.selected_contact);
                let aimed = s.ctx.as_ref().and_then(|m| match m.target {
                    super::ctx::CtxTarget::Contact(id) => Some(id),
                    _ => None,
                });
                range
                    .map(|r| {
                        let mut row = div()
                            .w_full()
                            .h(px(CARD_H + CARD_GAP))
                            .flex()
                            .gap(px(CARD_GAP))
                            .px(px(CARD_GAP))
                            .pt(px(CARD_GAP));
                        for id in ids.iter().skip(r * per).take(per) {
                            if let Some(c) = s.contacts.iter().find(|c| c.id == *id) {
                                let selected = sel == Some(*id) || s.picked_contacts.contains(id);
                                row = row.child(card(
                                    s,
                                    c,
                                    selected,
                                    &s.picked_contacts,
                                    aimed,
                                    &t,
                                    cx,
                                ));
                            }
                        }
                        row.into_any_element()
                    })
                    .collect()
            },
        ),
    )
    .track_scroll(&s.scrolls.cards)
    .flex_1();
    let seen = s.contacts_ui.cards_w.clone();
    div()
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .on_children_prepainted(move |b, window, _| {
            if let Some(b) = b.first() {
                let w = f32::from(b.size.width);
                if (w - seen.get()).abs() > 1. {
                    seen.set(w);
                    window.refresh();
                }
            }
        })
        .child(
            div()
                .id("contact-cards")
                .flex_1()
                .min_h_0()
                .flex()
                .flex_col()
                .on_click(cx.listener(|this, _, _, cx| this.deselect_contact(cx)))
                .on_mouse_down(
                    gpui_kit::MouseButton::Right,
                    super::ctx::on_right(super::ctx::CtxTarget::ContactsVoid, cx),
                )
                .child(crate::scroll::uniform_area(&s.scrolls.cards, grid, t, cx)),
        )
}

pub fn page(s: &Session, t: &Tokens, window: &Window, cx: &mut Context<CleisApp>) -> Div {
    let ui = &s.contacts_ui;
    let list = listed(s);
    let sel = ui.editor.as_ref().map(|e| e.contact).or(s.selected_contact);
    // Mockup 63: My contacts locked shows its card in the list's place.
    let locked_view = s.part_on("contacts")
        && !s.part_asking
        && match &ui.filter {
            ContactFilter::Mine => true,
            ContactFilter::Folder(sp) => s.org_of(*sp).is_none(),
            _ => false,
        };
    let center: AnyElement = if locked_view {
        super::parts::card(s, "My contacts", t, window, cx)
    } else if ui.filter == ContactFilter::Merge {
        merge_page(s, t, cx).into_any_element()
    } else if ui.filter == ContactFilter::Trash {
        trash_page(s, t, cx).into_any_element()
    } else if ui.filter == ContactFilter::Import {
        super::contact_import::page(s, t, cx).into_any_element()
    } else {
        let toolbar = div()
            .h(px(44.))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(8.))
            .px(px(12.))
            .border_b_1()
            .border_color(t.line)
            .child(super::main::sidebar_toggle(
                "contacts-sidebar",
                "contacts",
                t,
                cx,
            ))
            .when_some(ui.search.as_ref(), |d, st| {
                d.child(
                    div()
                        .w(px(280.))
                        .child(search_box(st, "contact-search", t, cx)),
                )
            })
            .child(filter_button(s, t, cx))
            .child(
                div()
                    .relative()
                    .child(
                        button("contact-columns", t, BtnKind::Ghost, false)
                            .when(s.columns_menu.is_some(), |d| d.bg(t.surface_hover))
                            .child(icon("columns", 16., t.text_muted))
                            .child(tr("Columns"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.toggle_columns_menu(Table::Contacts, cx)
                            }))
                            .test_support(),
                    )
                    .when_some(
                        s.columns_menu
                            .as_ref()
                            .filter(|m| m.table == Table::Contacts),
                        |d, m| {
                            d.child(deferred(crate::ui::drop_in(super::columns::menu(
                                s, m, t, cx,
                            ))))
                        },
                    ),
            )
            .child(div().flex_1())
            // Table or Cards: the highlight slides between them (D-161).
            .child(crate::ui::slide_seg(
                "contacts-view",
                t,
                usize::from(ui.cards),
                [(false, "list", "Table"), (true, "columns", "Cards")]
                    .map(|(cards_view, ico, name)| {
                        let on = ui.cards == cards_view;
                        crate::ui::seg_option(SharedString::from(format!("view-{name}")), t, on)
                            .px(px(8.))
                            .child(icon(
                                ico,
                                14.,
                                if on { t.accent_text } else { t.text_muted },
                            ))
                            .tooltip(tip(name))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(s) = this.session() {
                                    s.contacts_ui.cards = cards_view;
                                }
                                cx.notify();
                            }))
                            .test_support()
                            .into_any_element()
                    })
                    .into(),
            ));
        let body = if ui.cards {
            crate::ui::page_in(
                format!("ccards-{:?}", ui.filter),
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .child(cards(s, &list, t, cx)),
            )
            .into_any_element()
        } else {
            table(s, &list, t, cx).into_any_element()
        };
        div()
            .flex_1()
            .min_w_0()
            .relative()
            .flex()
            .flex_col()
            .child(toolbar)
            .child(body)
            // D-184: Customize's bar at the bottom, as the Library's bar of rows picked.
            .when(s.customize, |d| {
                d.child(crate::ui::unfold(
                    "ccustomize-bar",
                    div().child(customize_bar(t, cx)),
                ))
            })
            // Several contacts picked: what can be done to all of them (D-161), in the pill
            // of every tab, over the list (mockup 71b).
            .when(!s.customize && s.picked_contacts.len() > 1, |d| {
                d.child(super::main::picked_bar(
                    s,
                    "cpick",
                    s.picked_contacts.len(),
                    s.picked_contacts
                        .iter()
                        .all(|id| s.contacts.iter().any(|c| c.id == *id && c.favorite)),
                    true,
                    t,
                    cx,
                ))
            })
            .into_any_element()
    };
    let shown = sel.and_then(|id| s.contacts.iter().find(|c| c.id == id));
    let crumb = shown
        .filter(|_| ui.filter != ContactFilter::Merge)
        .map(|c| {
            let folder = s
                .spaces
                .iter()
                .find(|sp| sp.id == c.space)
                .map(|sp| crate::i18n::space(&sp.name))
                .unwrap_or_default();
            format!("{folder} › {}", c.display_name())
        })
        .unwrap_or_else(|| crate::i18n::plural(list.len(), "{} contact", "{} contacts"));
    let crumb = if ui.filter == ContactFilter::Merge {
        tr("Merge & fix").to_owned()
    } else if ui.filter == ContactFilter::Trash {
        crate::trf!("Trash · {} contacts", s.contact_trash.len())
    } else if ui.filter == ContactFilter::Import {
        tr("Import contacts").to_owned()
    } else {
        crumb
    };
    div()
        .relative()
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .child(
            div()
                .flex_1()
                .min_h_0()
                .flex()
                // Both side panels follow their inner edge (30/11/2026).
                .when(!s.prefs.hidden_sidebars.contains("contacts"), |d| {
                    d.child(crate::ui::side_in(
                        "contacts-side-in",
                        false,
                        crate::ui::resizable(
                            sidebar(s, t, cx),
                            crate::ui::PanelDrag {
                                key: "contacts-side",
                                right: false,
                                min: 180.,
                                max: 400.,
                            },
                            t,
                            cx,
                        ),
                    ))
                })
                .when_some(
                    crate::ui::leaving(s, "contacts")
                        .filter(|_| s.prefs.hidden_sidebars.contains("contacts")),
                    |d, since| {
                        let w = f32::from(crate::ui::panel_width(s, "contacts-side", SIDEBAR_W));
                        d.child(crate::ui::side_out(
                            "contacts-side",
                            since,
                            false,
                            w,
                            sidebar(s, t, cx),
                        ))
                    },
                )
                .child(center)
                .when(ui.filter != ContactFilter::Merge, |d| {
                    d.when_some(shown.zip(ui.editor.as_ref()), |d, (c, ed)| {
                        d.child(crate::ui::resizable(
                            div().id("contact-inspector").flex_none().h_full().child(
                                crate::ui::panel_in(
                                    format!("cinsp-{}", c.id),
                                    inspector(s, c, ed, t, cx),
                                ),
                            ),
                            crate::ui::PanelDrag {
                                key: "contacts-inspector",
                                right: true,
                                min: 260.,
                                max: 560.,
                            },
                            t,
                            cx,
                        ))
                    })
                })
                // Closed: it slides out first (01/12/2026).
                .when_some(
                    crate::ui::leaving(s, "contacts-inspector")
                        .filter(|_| sel.is_none())
                        .and_then(|since| {
                            let id = s.leaving_contact?;
                            let c = s.contacts.iter().find(|c| c.id == id)?;
                            Some((since, c, ui.editor.as_ref()?))
                        }),
                    |d, (since, c, ed)| {
                        let w =
                            f32::from(crate::ui::panel_width(s, "contacts-inspector", INSPECTOR_W));
                        d.child(crate::ui::side_out(
                            "contacts-inspector",
                            since,
                            true,
                            w,
                            inspector(s, c, ed, t, cx),
                        ))
                    },
                ),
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
                .child(div().flex_1().child(crumb))
                .child(
                    div()
                        .id("enc")
                        .flex()
                        .items_center()
                        .gap(px(4.))
                        .child(icon("shield", 12., t.text_muted))
                        .child(tr("End-to-end encryption"))
                        .tooltip(tip(tr("Contacts are encrypted like passwords"))),
                ),
        )
}

/// Customizing the contacts (30/11/2026): what it does, and Done.
fn customize_bar(t: &Tokens, cx: &mut Context<CleisApp>) -> impl IntoElement {
    div()
        .h(px(36.))
        .flex_none()
        .flex()
        .items_center()
        .gap(px(8.))
        .px(px(12.))
        .bg(t.accent_soft)
        .border_t_1()
        .border_color(t.line)
        // As in the Vault: the explanation is a tooltip, not a sentence (charte, audit B4).
        .child(
            div()
                .id("cedit-bar-info")
                .size(px(20.))
                .flex()
                .items_center()
                .justify_center()
                .child(icon("grip", 16., t.accent_text))
                .tooltip(crate::ui::tip(tr(
                    "The eyes show or hide the shortcuts; the cross moves a contact to the trash",
                ))),
        )
        .child(div().flex_1())
        .child(
            button("ccustomize-done", t, BtnKind::Primary, true)
                .child(tr("Done"))
                .on_click(cx.listener(|this, _, _, cx| this.toggle_customize(cx)))
                .test_support(),
        )
}

/// The contacts' trash (30/11/2026; D-184 the same as the Vault's and the Library's).
fn trash_page(s: &Session, t: &Tokens, cx: &mut Context<CleisApp>) -> Div {
    let mut items: Vec<&Contact> = s.contact_trash.iter().collect();
    items.sort_by_key(|c| std::cmp::Reverse(c.updated));
    let lines = items
        .iter()
        .map(|c| {
            let id = c.id;
            let from = s
                .spaces
                .iter()
                .find(|x| x.id == c.space)
                .map(|x| crate::i18n::space(&x.name))
                .unwrap_or_default();
            super::trash::TrashLine {
                row_id: format!("ctrash-{id}"),
                restore_id: format!("crestore-{id}"),
                purge_id: format!("cpurge-{id}"),
                icon: contact_avatar(t, c, 22.).into_any_element(),
                name: c.display_name(),
                from,
                deleted: Some(c.updated),
                restore: std::rc::Rc::new(move |this, cx| this.restore_contact(id, cx)),
                purge: std::rc::Rc::new(move |this, cx| this.ask_purge_contact(id, cx)),
            }
        })
        .collect();
    super::trash::common(
        s,
        t,
        "ctrash-list",
        "cempty-trash",
        lines,
        crate::i18n::plural(items.len(), "{} contact", "{} contacts"),
        std::rc::Rc::new(|this, cx| this.ask_empty_contact_trash(cx)),
        cx,
    )
}

/// Box with a red border and message when refused (as in the vault inspector).
fn boxed(t: &Tokens, ed: &ContactEditor, f: Field, input: impl IntoElement) -> Div {
    let err = ed.errors.get(&f).cloned();
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(px(4.))
        .child(
            div()
                .rounded(RADIUS_MD)
                .when(err.is_some(), |d| d.border_1().border_color(t.danger_text))
                .child(input),
        )
        .when_some(err, |d, e| {
            d.child(div().text_size(TEXT_SM).text_color(t.danger_text).child(e))
        })
}

fn field_head(t: &Tokens, label: &str, add: Option<impl IntoElement>) -> Div {
    div()
        .flex()
        .items_center()
        .text_size(TEXT_XS)
        .text_color(t.text_muted)
        .font_weight(W_MEDIUM)
        .child(div().flex_1().child(crate::i18n::tr_owned(label)))
        .when_some(add, |d, b| d.child(b))
}

/// The inspector's avatar (mockup 36e): the pointer over it shows the upload sign; a click opens
/// Choose a photo… / Remove photo.
fn photo_button(
    c: &Contact,
    open: bool,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> impl IntoElement {
    let id = c.id;
    let has = c.photo.is_some();
    let menu = menu_box(t)
        .top(px(44.))
        .left_0()
        .min_w(px(200.))
        .child(
            menu_item(
                "cm-photo-choose",
                t,
                Some("upload"),
                tr("Choose a photo…"),
                false,
            )
            .on_click(cx.listener(move |this, _, _, cx| this.choose_contact_photo(id, cx)))
            .test_support(),
        )
        .when(has, |d| {
            d.child(
                menu_item("cm-photo-remove", t, Some("x"), tr("Remove photo"), false)
                    .on_click(
                        cx.listener(move |this, _, _, cx| this.set_contact_photo(id, None, cx)),
                    )
                    .test_support(),
            )
        });
    div()
        .relative()
        .flex_none()
        .child(
            div()
                .id("contact-photo")
                .group("contact-photo")
                .relative()
                .size(px(40.))
                .rounded_full()
                .cursor_pointer()
                .child(contact_avatar(t, c, 40.))
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .rounded_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(gpui_kit::black().opacity(0.55))
                        .invisible()
                        .group_hover("contact-photo", |d| d.visible())
                        .when(open, |d| d.visible())
                        .child(icon("upload", 16., gpui_kit::white())),
                )
                .tooltip(tip(if has {
                    tr("Change photo")
                } else {
                    tr("Choose a photo…")
                }))
                // No photo yet: one thing to do, the computer's picker at once (30/11/2026).
                .on_click(cx.listener(move |this, _, _, cx| {
                    if has {
                        this.toggle_contact_menu(ContactMenu::Photo, cx)
                    } else {
                        this.choose_contact_photo(id, cx)
                    }
                }))
                .test_support(),
        )
        .when(open, |d| d.child(deferred(menu_in("photo-menu", menu))))
}

fn inspector(
    s: &Session,
    c: &Contact,
    ed: &ContactEditor,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> Div {
    let id = c.id;
    let ui = &s.contacts_ui;
    let input = |f: Field| ed.inputs.get(&f).cloned();
    let more_open = ui.menu == Some(ContactMenu::More);
    let more = menu_box(t)
        .top(px(32.))
        .right_0()
        .child(
            menu_item("cm-vcard", t, Some("download"), tr("Share vCard"), false)
                .on_click(cx.listener(move |this, _, _, cx| this.export_vcard(vec![id], cx)))
                .test_support(),
        )
        // Mockup 71d: an item linked from here (the Linked tab then shows).
        .child(
            menu_item("cm-link-item", t, Some("link"), tr("Link an item…"), false)
                .on_click(
                    cx.listener(move |this, _, window, cx| this.open_link_item(id, window, cx)),
                )
                .test_support(),
        )
        .child(
            menu_item("cm-merge", t, Some("users"), tr("Merge & fix"), false)
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Some(s) = this.session() {
                        s.contacts_ui.filter = ContactFilter::Merge;
                        s.contacts_ui.menu = None;
                    }
                    cx.notify();
                }))
                .test_support(),
        )
        .child(
            menu_item("cm-delete", t, Some("trash"), tr("Move to trash"), true)
                .on_click(cx.listener(move |this, _, _, cx| this.ask_delete_contact(id, cx)))
                .test_support(),
        );
    // D-183: the buttons beside the name only; the job title and the company below use the
    // panel's whole width (they were cut at 100 px).
    let mut name_row = div().flex().items_start().gap(px(4.)).child(
        div()
            .flex_1()
            .min_w_0()
            // Mockups 80b (A), 80c (D-264): in a box; empty, the orange triangle.
            .when_some(input(Field::Name), |d, st| {
                let unnamed = cleis_core::contact_edit::text(c, Field::Name)
                    .trim()
                    .is_empty();
                d.child(
                    div()
                        .w_full()
                        .text_size(TEXT_LG)
                        .line_height(px(20.))
                        .font_weight(W_MEDIUM)
                        .child(crate::ui::needed(
                            t,
                            unnamed,
                            crate::ui::in_place(
                                "contact-name",
                                t,
                                Input::new(&st)
                                    .id("contact-name")
                                    .text_size(TEXT_LG)
                                    .line_height(px(20.))
                                    .font_weight(W_MEDIUM)
                                    .when(unnamed, |i| {
                                        i.suffix(crate::ui::needed_icon(
                                            "contact-name-needed",
                                            t,
                                            "Needed: a name for the contact",
                                        ))
                                    }),
                            ),
                        )),
                )
            }),
    );
    name_row = name_row
        .child(
            icon_button(
                "contact-fav",
                t,
                if c.favorite { "starFill" } else { "star" },
                false,
            )
            .when(c.favorite, |d| d.child(div()).text_color(t.warning_text))
            .tooltip(tip(tr("Favorite")))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.update_contact(
                    id,
                    |c| {
                        c.favorite = !c.favorite;
                        None
                    },
                    cx,
                )
            }))
            .test_support(),
        )
        .child(
            div()
                .relative()
                .child(
                    icon_button("contact-more", t, "more", false)
                        .tooltip(tip(tr("Share vCard, merge, delete")))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.toggle_contact_menu(ContactMenu::More, cx)
                        }))
                        .test_support(),
                )
                .when(more_open, |d| d.child(deferred(crate::ui::drop_in(more)))),
        )
        .child(
            icon_button("close-contact", t, "x", false)
                .tooltip(tip(tr("Close")))
                .on_click(cx.listener(|this, _, _, cx| this.deselect_contact(cx)))
                .test_support(),
        );
    let head = div()
        .p(px(12.))
        .flex()
        .items_start()
        .gap(px(8.))
        .child(photo_button(c, ui.menu == Some(ContactMenu::Photo), t, cx))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(name_row)
                .when_some(input(Field::JobTitle), |d, st| {
                    d.child(div().text_size(TEXT_SM).text_color(t.text_muted).child(
                        crate::ui::in_place(
                            "contact-title",
                            t,
                            Input::new(&st).id("contact-title").small(),
                        ),
                    ))
                })
                .when_some(input(Field::Company), |d, st| {
                    d.child(div().text_size(TEXT_SM).text_color(t.text_muted).child(
                        crate::ui::in_place(
                            "contact-company",
                            t,
                            Input::new(&st).id("contact-company").small(),
                        ),
                    ))
                }),
        );
    let email = c.primary_email();
    let phone = c.primary_phone();
    let card = c.text_card();
    let acts = div()
        .px(px(12.))
        .pb(px(12.))
        .flex()
        .gap(px(8.))
        .child(
            button("contact-email", t, BtnKind::Default, true)
                .child(icon("mail", 14., t.text))
                .child(tr("Email"))
                .when(email.is_none(), |d| d.opacity(0.45))
                .tooltip(tip(tr("New email")))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(e) = &email {
                        this.write_email(e, cx);
                    }
                }))
                .test_support(),
        )
        .child(
            button("contact-call", t, BtnKind::Default, true)
                .child(icon("phone", 14., t.text))
                .child(tr("Call"))
                .when(phone.is_none(), |d| d.opacity(0.45))
                .tooltip(tip(tr("Call with the default app")))
                .on_click(cx.listener(move |_, _, _, cx| {
                    if let Some(p) = &phone {
                        let n: String = p
                            .chars()
                            .filter(|c| c.is_ascii_digit() || *c == '+')
                            .collect();
                        // RFC 3966: no spaces in a tel: address (dots and dashes are allowed).
                        cx.open_url(&format!("tel:{}", n.replace(' ', "")));
                    }
                }))
                .test_support(),
        )
        .child(
            button("contact-copy", t, BtnKind::Default, true)
                .child(icon("copy", 14., t.text))
                .child(tr("Copy"))
                .tooltip(tip(tr("Copy as text")))
                .on_click(cx.listener(move |this, _, _, cx| this.copy(card.clone(), "Contact", cx)))
                .test_support(),
        );
    // Mockup 71d (D-239): Linked only when the contact is linked somewhere (or an item is
    // being chosen for it).
    let show_linked = linked_count(s, c) > 0 || ui.menu == Some(ContactMenu::Link);
    // Lot 70 (mockup 70g): what an invoice needs of the contact, with Billing on.
    let show_billing = super::bill_rates::contact_tab_shown(s, c);
    let shown_tab = if ui.tab == 1 && !show_linked || ui.tab == 3 && !show_billing {
        0
    } else {
        ui.tab
    };
    let tabs = div()
        .px(px(12.))
        .flex()
        .gap(px(16.))
        .border_b_1()
        .border_color(t.line)
        .children(
            [
                (0usize, "Details"),
                (3, "Billing"),
                (1, "Linked"),
                (2, "History"),
            ]
            .iter()
            .copied()
            .filter(|(i, _)| (*i != 1 || show_linked) && (*i != 3 || show_billing))
            .map(|(i, name)| {
                let on = shown_tab as usize == i;
                div()
                    .id(SharedString::from(format!("ctab-{name}")))
                    .h(px(30.))
                    .flex()
                    .items_center()
                    .cursor_pointer()
                    .border_b_2()
                    .border_color(if on {
                        t.primary
                    } else {
                        gpui_kit::transparent_black()
                    })
                    .text_color(if on { t.text } else { t.text_muted })
                    .child(tr(name))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(s) = this.session() {
                            s.contacts_ui.tab = i as u8;
                        }
                        cx.notify();
                    }))
                    .test_support()
            }),
        );
    let body = match shown_tab {
        1 => linked(s, c, t, cx),
        2 => history(c, t, cx),
        3 => super::bill_rates::contact_tab(s, c, t, cx),
        _ => details(s, c, ed, t, cx),
    };
    div()
        .w(crate::ui::panel_width(s, "contacts-inspector", INSPECTOR_W))
        .flex_none()
        .h_full()
        // D-252: Tab and Shift+Tab go through the contact's boxes (no Enter needed: a box is
        // kept when it is left).
        .capture_action(cx.listener(
            |this, _: &gpui_kit::component::input::IndentInline, window, cx| {
                if this.contact_tab(false, window, cx) {
                    cx.stop_propagation();
                }
            },
        ))
        .capture_action(cx.listener(
            |this, _: &gpui_kit::component::input::OutdentInline, window, cx| {
                if this.contact_tab(true, window, cx) {
                    cx.stop_propagation();
                }
            },
        ))
        .map(|d| crate::ui::side_bg(d, "contact-insp", s, t))
        .border_l_1()
        .border_color(t.line)
        .flex()
        .flex_col()
        .child(head)
        .child(acts)
        .child(tabs)
        .child(crate::scroll::area(
            "contact-body",
            &s.scrolls,
            div()
                .id("contact-body")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .child(body),
            t,
            cx,
        ))
}

fn multi(
    c: &Contact,
    ed: &ContactEditor,
    menu: Option<ContactMenu>,
    list: List,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> Div {
    let id = c.id;
    let (label, rows): (&str, Vec<(String, Field)>) = match list {
        List::Email => (
            "Email",
            c.emails
                .iter()
                .enumerate()
                .map(|(i, x)| (crate::i18n::tr_owned(&x.label), Field::Email(i)))
                .collect(),
        ),
        List::Phone => (
            "Phone",
            c.phones
                .iter()
                .enumerate()
                .map(|(i, x)| (crate::i18n::tr_owned(&x.label), Field::Phone(i)))
                .collect(),
        ),
        List::Address => (
            "Address",
            c.addresses
                .iter()
                .enumerate()
                .map(|(i, x)| (crate::i18n::tr_owned(&x.label), Field::Address(i)))
                .collect(),
        ),
        List::Url => (
            "Website",
            c.urls
                .iter()
                .enumerate()
                .map(|(i, x)| (crate::i18n::tr_owned(&x.label), Field::Url(i)))
                .collect(),
        ),
    };
    // D-252: E-mail and Phone keep an empty box (typed in, it adds the first row).
    let rows = match list {
        List::Email if rows.is_empty() => vec![(tr("Work").to_owned(), Field::Email(0))],
        List::Phone if rows.is_empty() => vec![(tr("Work").to_owned(), Field::Phone(0))],
        _ => rows,
    };
    let key = label.to_lowercase();
    let add = icon_button(SharedString::from(format!("add-{key}")), t, "plus", true)
        .tooltip(tip(tr("Add")))
        .on_click(cx.listener(move |this, _, _, cx| this.add_contact_row(id, list, cx)))
        .test_support();
    let mut d = div()
        .flex()
        .flex_col()
        .gap(px(4.))
        .child(field_head(t, label, Some(add)));
    for (i, (kind, f)) in rows.into_iter().enumerate() {
        let Some(st) = ed.inputs.get(&f).cloned() else {
            continue;
        };
        let value = cleis_core::contact_edit::text(c, f);
        let action = match list {
            List::Address => {
                let q = value.clone();
                icon_button(
                    SharedString::from(format!("map-{key}-{i}")),
                    t,
                    "external",
                    true,
                )
                .tooltip(tip(tr("Open in maps")))
                .on_click(cx.listener(move |_, _, _, cx| {
                    let enc: String = q
                        .chars()
                        .map(|ch| {
                            if ch.is_ascii_alphanumeric() {
                                ch.to_string()
                            } else {
                                format!("%{:02X}", ch as u32 & 0xff)
                            }
                        })
                        .collect();
                    cx.open_url(&format!("https://www.openstreetmap.org/search?query={enc}"));
                }))
            }
            _ => {
                let what = label;
                icon_button(
                    SharedString::from(format!("copy-{key}-{i}")),
                    t,
                    "copy",
                    true,
                )
                .tooltip(tip(tr("Copy")))
                .on_click(cx.listener(move |this, _, _, cx| this.copy(value.clone(), what, cx)))
            }
        };
        d = d.child(
            div()
                .flex()
                .items_start()
                .gap(px(4.))
                .child(kind_button(c, list, i, &key, &kind, menu, t, cx))
                .child(boxed(
                    t,
                    ed,
                    f,
                    Input::new(&st)
                        .id(SharedString::from(format!("edit-{key}-{i}")))
                        .suffix(action),
                )),
        );
    }
    d
}

/// The type of a row (mockup 48e): a click opens every type of the list, the current one
/// checked, under the button and aligned with it.
#[allow(clippy::too_many_arguments)]
fn kind_button(
    c: &Contact,
    list: List,
    i: usize,
    key: &str,
    kind: &str,
    menu: Option<ContactMenu>,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> impl IntoElement {
    let id = c.id;
    let open = menu == Some(ContactMenu::Kind(list, i));
    let current = cleis_core::contact_edit::label_of(c, list, i).unwrap_or_default();
    let popup = open.then(|| {
        let mut m = menu_box(t).relative().min_w(px(0.)).w(px(112.));
        for (k, l) in cleis_core::contact_edit::labels(list).iter().enumerate() {
            let on = l.eq_ignore_ascii_case(&current);
            let label = *l;
            m = m.child(
                div()
                    .id(SharedString::from(format!("kind-{key}-{i}-{k}")))
                    .h(px(28.))
                    .px(px(8.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .rounded(RADIUS_SM)
                    .cursor_pointer()
                    .hover(|d| d.bg(t.surface_hover))
                    .child(
                        div()
                            .size(px(14.))
                            .flex_none()
                            .when(on, |d| d.child(icon("check", 14., t.text))),
                    )
                    .child(tr(label))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(s) = this.session() {
                            s.contacts_ui.menu = None;
                        }
                        this.update_contact(
                            id,
                            |c| {
                                cleis_core::contact_edit::set_label(c, list, i, label);
                                None
                            },
                            cx,
                        )
                    }))
                    .test_support(),
            );
        }
        crate::ui::popup_below_left(crate::ui::drop_in(m), CONTROL_MD)
    });
    div()
        .relative()
        .w(px(72.))
        .flex_none()
        .child(
            div()
                .id(SharedString::from(format!("kind-{key}-{i}")))
                .w_full()
                .h(CONTROL_MD)
                .flex()
                .items_center()
                .gap(px(2.))
                .px(px(4.))
                .rounded(RADIUS_SM)
                .cursor_pointer()
                .text_size(TEXT_SM)
                .text_color(if open { t.text } else { t.text_muted })
                .when(open, |d| d.bg(t.accent_soft))
                .hover(|s| s.bg(t.surface_hover))
                .tooltip(tip(tr("Change type")))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .text_ellipsis()
                        .whitespace_nowrap()
                        .child(kind.to_owned()),
                )
                .child(icon("chevron", 12., t.text_faint))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.toggle_contact_menu(ContactMenu::Kind(list, i), cx)
                }))
                .test_support(),
        )
        .children(popup)
}

fn details(
    s: &Session,
    c: &Contact,
    ed: &ContactEditor,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> Div {
    let input = |f: Field| ed.inputs.get(&f).cloned();
    // D-252 (mockups 79a, 79b): E-mail and Phone always; the other fields when filled (or
    // added from "Add a field"); Trades and Labels at the bottom, apart from the fields.
    let shown_custom = super::contact_fields::shown_fields(s, c);
    div()
        .p(px(12.))
        .flex()
        .flex_col()
        .gap(px(12.))
        .child(multi(c, ed, s.contacts_ui.menu, List::Email, t, cx))
        .child(multi(c, ed, s.contacts_ui.menu, List::Phone, t, cx))
        .when(!c.addresses.is_empty(), |d| {
            d.child(multi(c, ed, s.contacts_ui.menu, List::Address, t, cx))
        })
        .when(!c.urls.is_empty(), |d| {
            d.child(multi(c, ed, s.contacts_ui.menu, List::Url, t, cx))
        })
        .when_some(
            input(Field::Birthday).filter(|_| birthday_shown(s, c)),
            |d, st| {
                d.child(field(t, "Birthday", {
                    // Mockup 48f: the vault's calendar, opened from the box.
                    let target = super::calendar::CalTarget::Birthday;
                    let open = s.calendar.as_ref().filter(|c| c.target == target);
                    div()
                        .relative()
                        .child(boxed(
                            t,
                            ed,
                            Field::Birthday,
                            Input::new(&st).id("edit-birthday").suffix(
                                super::calendar::open_button("cal-open-birthday", target, t, cx),
                            ),
                        ))
                        .when_some(open, |d, c| {
                            d.child(super::calendar::popup(
                                super::calendar::render(s, c, t, cx),
                                CONTROL_MD,
                            ))
                        })
                }))
            },
        )
        // 14/12/2026: the fields this person fills (or was given), then "Add a field".
        .children(
            ed.custom
                .iter()
                .filter(|(col, _)| shown_custom.iter().any(|x| x.id == col.id))
                .map(|(col, st)| custom_field(s, ed, col, st, t, cx).into_any_element()),
        )
        .child(super::contact_fields::add_field(s, c, t, cx))
        .child(field(t, tr("Notes"), Textarea::new(&ed.notes)))
        .when(!c.linked_entries.is_empty(), |d| {
            d.child(field(t, tr("Linked items"), linked_list(s, c, t, cx)))
        })
        .child(div().h(px(1.)).bg(t.line))
        .child(tag_box(s, c, ed, true, t, cx))
        .child(tag_box(s, c, ed, false, t, cx))
}

/// The Labels box of a contact, or (D-252, mockup 79a) its Trades box: its chips, "+" and
/// its menu (the ones in use, a box to find or make one).
fn tag_box(
    s: &Session,
    c: &Contact,
    ed: &ContactEditor,
    trade: bool,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> Div {
    use super::contact_labels::{name_of, trade_key};
    let id = c.id;
    let ui = &s.contacts_ui;
    let (word, kind) = if trade {
        ("trade", ContactMenu::AddTrade)
    } else {
        ("label", ContactMenu::AddLabel)
    };
    let keys: Vec<String> = if trade {
        c.trades.iter().map(|x| trade_key(x)).collect()
    } else {
        c.labels.iter().cloned().collect()
    };
    // Mockup 82a (validated 15/12/2026, 12:13): two lines at most, "+N" for the rest, the title
    // unfolds them all; × over a chip's corner under the pointer; a chip dragged onto the other
    // box moves that name there on every contact.
    let unfolded = if trade {
        ui.tags_open.0
    } else {
        ui.tags_open.1
    };
    let avail = f32::from(crate::ui::panel_width(s, "contacts-inspector", INSPECTOR_W)) - 44.;
    let width = |l: &str| name_of(l).chars().count() as f32 * 5.8 + 16.;
    let (mut line, mut x, mut fit) = (1, 0f32, 0usize);
    for l in &keys {
        let w = width(l);
        if x > 0. && x + w > avail {
            line += 1;
            x = 0.;
        }
        // The second line keeps room for "+N" and "+".
        if line > 2 || (line == 2 && x + w > avail - 70.) {
            break;
        }
        x += w + 6.;
        fit += 1;
    }
    let folded = !unfolded && fit < keys.len();
    let shown = if folded { fit } else { keys.len() };
    let total = keys.len();
    let mut labels = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(6.))
        .p(px(2.))
        .m(px(-2.));
    for l in keys.into_iter().take(shown) {
        let l2 = l.clone();
        let grp = SharedString::from(format!("{word}-chip-{}", name_of(&l)));
        labels = labels.child(
            div()
                .id(SharedString::from(format!("{word}-{}", name_of(&l))))
                .group(grp.clone())
                .relative()
                .cursor_grab()
                .child(super::contact_labels::chip(s, t, &l))
                .child(
                    div()
                        .id(SharedString::from(format!("un{word}-{}", name_of(&l))))
                        .absolute()
                        .top(px(-6.))
                        .right(px(-6.))
                        .size(px(16.))
                        .rounded_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(t.surface_active)
                        .border_1()
                        .border_color(t.surface)
                        .cursor_pointer()
                        .invisible()
                        .group_hover(grp, |s| s.visible())
                        .child(icon("x", 9., t.text))
                        .tooltip(tip(tr(if trade {
                            "Remove trade"
                        } else {
                            "Remove label"
                        })))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            let l = l2.clone();
                            this.update_contact(
                                id,
                                move |c| {
                                    super::contact_labels::tags_mut(c, &l).remove(name_of(&l));
                                    None
                                },
                                cx,
                            )
                        }))
                        .test_support(),
                )
                .on_drag(
                    super::dnd::DraggedTag { key: l.clone() },
                    super::dnd::tag_ghost,
                )
                .test_support(),
        );
    }
    if folded {
        labels = labels.child(
            div()
                .id(SharedString::from(format!("{word}-more")))
                .h(px(20.))
                .px(px(7.))
                .flex()
                .items_center()
                .rounded(RADIUS_SM)
                .border_1()
                .border_dashed()
                .border_color(t.line_strong)
                .text_size(TEXT_XS)
                .text_color(t.text_muted)
                .cursor_pointer()
                .child(format!("+{}", total - shown))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(s) = this.session() {
                        if trade {
                            s.contacts_ui.tags_open.0 = true;
                        } else {
                            s.contacts_ui.tags_open.1 = true;
                        }
                    }
                    cx.notify();
                }))
                .test_support(),
        );
    }
    let open = ui.menu == Some(kind);
    let input = if trade { &ed.trade } else { &ed.label };
    // Mockup 81b (validated 15/12/2026, 11:21): every label (or trade), the contact's ticked;
    // the box filters and makes; eight rows, then the list scrolls; "…" (or a right-click) opens
    // the label's own menu, F2 or a double-click renames it in place.
    let q = input.read(cx).value().trim().to_owned();
    let mut all: Vec<String> = if trade {
        s.contacts
            .iter()
            .flat_map(|x| x.trades.iter().cloned())
            .collect()
    } else {
        all_labels(s).into_iter().map(|(l, _)| l).collect()
    };
    all.sort_by_key(|l| fold(l));
    all.dedup();
    let shown: Vec<String> = all
        .into_iter()
        .filter(|l| q.is_empty() || fold(l).contains(&fold(&q)))
        .collect();
    let exact = shown.iter().any(|l| fold(l) == fold(&q));
    s.nav.begin(&format!("tags {word} {q}"));
    let mut menu = menu_box(t).relative().w(px(240.)).child(
        div().p(px(2.)).child(
            Input::new(input)
                .id(format!("{word}-input"))
                .small()
                .prefix(icon("search", 14., t.text_muted)),
        ),
    );
    // A name that is not there: made first, so Enter makes it (81b).
    let make = (!q.is_empty() && !exact).then(|| {
        let k = if trade { trade_key(&q) } else { q.clone() };
        let k2 = k.clone();
        let sel = s.nav.line(
            None,
            std::rc::Rc::new(move |this, _, cx| this.add_tag(&k2, cx)),
        );
        menu_item(
            format!("make-{word}"),
            t,
            Some("plus"),
            crate::trf!("Create “{}”", q),
            false,
        )
        .when(sel, |d| d.bg(t.surface_hover))
        .on_click(cx.listener(move |this, _, _, cx| this.add_tag(&k, cx)))
        .test_support()
    });
    let mut rows = div()
        .id(SharedString::from(format!("{word}-list")))
        .max_h(px(8. * 28.))
        .overflow_y_scroll()
        .flex()
        .flex_col();
    for (i, l) in shown.into_iter().enumerate() {
        let k = if trade { trade_key(&l) } else { l.clone() };
        let dot = super::contact_labels::dot(s, t, &k);
        let on = if trade {
            c.trades.contains(&l)
        } else {
            c.labels.contains(&l)
        };
        if let Some((_, rin, _)) = ui.label_rename.as_ref().filter(|(o, _, _)| *o == k) {
            rows = rows.child(
                div()
                    .capture_key_down(cx.listener(|this, ev: &gpui_kit::KeyDownEvent, _, cx| {
                        if ev.keystroke.key == "escape" {
                            cx.stop_propagation();
                            this.cancel_label_rename(cx);
                        }
                    }))
                    .child(super::contact_labels::rename_row(rin, t, dot)),
            );
            continue;
        }
        let toggle = {
            let k = k.clone();
            move |this: &mut CleisApp, cx: &mut Context<CleisApp>| {
                if on {
                    let k = k.clone();
                    if let Some(s) = this.session() {
                        s.contacts_ui.menu = None;
                    }
                    this.update_contact(
                        id,
                        move |c| {
                            super::contact_labels::tags_mut(c, &k).remove(name_of(&k));
                            None
                        },
                        cx,
                    );
                } else {
                    this.add_tag(&k, cx);
                }
            }
        };
        let t2 = toggle.clone();
        let sel = s
            .nav
            .line(Some(i), std::rc::Rc::new(move |this, _, cx| t2(this, cx)));
        let group = SharedString::from(format!("{word}-row-{i}"));
        let (k_more, k_ctx, k_ren) = (k.clone(), k.clone(), k.clone());
        rows = rows.child(
            menu_item(format!("pick-{word}-{l}"), t, None, "", false)
                .group(group.clone())
                .when(sel, |d| d.bg(t.surface_hover))
                .child(crate::ui::colour_mark(dot))
                .child(div().flex_1().min_w_0().truncate().child(l.clone()))
                .when(on, |d| d.child(icon("check", 13., t.accent_text)))
                .child(
                    div()
                        .id(SharedString::from(format!("more-{word}-{l}")))
                        .size(px(22.))
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(crate::ui::RADIUS_ROW)
                        .bg(t.surface_hover)
                        .invisible()
                        .group_hover(group, |d| d.visible())
                        .child(icon("more", 13., t.text))
                        .tooltip(tip(tr(if trade {
                            "Trade options"
                        } else {
                            "Label options"
                        })))
                        .on_click(cx.listener(
                            move |this, ev: &gpui_kit::ClickEvent, window, cx| {
                                cx.stop_propagation();
                                this.open_label_menu(&k_more, ev.position(), window, cx);
                            },
                        ))
                        .test_support(),
                )
                .on_mouse_down(
                    gpui_kit::MouseButton::Right,
                    cx.listener(move |this, ev: &gpui_kit::MouseDownEvent, window, cx| {
                        cx.stop_propagation();
                        this.open_label_menu(&k_ctx, ev.position, window, cx);
                    }),
                )
                .on_click(
                    cx.listener(move |this, ev: &gpui_kit::ClickEvent, window, cx| {
                        if ev.click_count() >= 2 {
                            this.start_label_rename(&k_ren, window, cx);
                        } else {
                            toggle(this, cx);
                        }
                    }),
                )
                .test_support(),
        );
    }
    menu = menu.children(make).child(rows.track_scroll(&s.nav.scroll));
    labels = labels.child(
        div()
            .relative()
            .child(
                icon_button(format!("add-{word}"), t, "plus", true)
                    .tooltip(tip(tr(if trade { "Add trade" } else { "Add label" })))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.toggle_contact_menu(kind, cx);
                        if let Some(ed) = this.session().and_then(|s| s.contacts_ui.editor.as_ref())
                        {
                            let l = if trade {
                                ed.trade.clone()
                            } else {
                                ed.label.clone()
                            };
                            l.update(cx, |st, cx| st.focus(window, cx));
                        }
                    }))
                    .test_support(),
            )
            // Under "+", above it when the window has no room below (the bottom of the
            // contact).
            .when(open, |d| {
                d.child(crate::ui::popup_below_left(
                    crate::ui::drop_in(crate::ui::key_nav(menu, cx)),
                    CONTROL_SM,
                ))
            }),
    );
    // The title: unfolds and folds when something is folded (or unfolded).
    let foldable = folded || unfolded && fit < total;
    let title = div()
        .id(SharedString::from(format!("{word}-title")))
        .flex()
        .items_center()
        .gap(px(5.))
        .text_size(TEXT_XS)
        .text_color(t.text_muted)
        .font_weight(W_MEDIUM)
        .child(tr(if trade { "Trades" } else { "Labels" }))
        .when(foldable, |d| {
            d.cursor_pointer()
                .child(div().text_color(t.text_faint).child(total.to_string()))
                .child(icon(
                    if unfolded { "chevron" } else { "chevronR" },
                    10.,
                    t.text_faint,
                ))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(s) = this.session() {
                        if trade {
                            s.contacts_ui.tags_open.0 = !s.contacts_ui.tags_open.0;
                        } else {
                            s.contacts_ui.tags_open.1 = !s.contacts_ui.tags_open.1;
                        }
                    }
                    cx.notify();
                }))
        })
        .test_support();
    let accent = t.accent_text;
    div()
        .flex()
        .flex_col()
        .gap(px(6.))
        .rounded(RADIUS_MD)
        .child(title)
        .child(labels)
        // A chip of the other box dropped here: that name moves on every contact (12:15).
        .drag_over::<super::dnd::DraggedTag>(move |d, tag, _, _| {
            if super::contact_labels::is_trade(&tag.key) != trade {
                d.bg(accent.opacity(0.10))
                    .border_1()
                    .border_dashed()
                    .border_color(accent)
            } else {
                d
            }
        })
        .on_drop(
            cx.listener(move |this, tag: &super::dnd::DraggedTag, _, cx| {
                if super::contact_labels::is_trade(&tag.key) == trade {
                    return;
                }
                let name = name_of(&tag.key).to_owned();
                let new = if trade { trade_key(&name) } else { name };
                this.rename_contact_label(&tag.key, &new, cx);
            }),
        )
}

/// D-252: Birthday shows when filled, or added to this contact from "Add a field".
pub fn birthday_shown(s: &Session, c: &Contact) -> bool {
    c.birthday.is_some() || s.contacts_ui.added_birthday == Some(c.id)
}

/// A custom field of the inspector, its calendar for a date.
fn custom_field(
    s: &Session,
    ed: &ContactEditor,
    col: &ColumnDef,
    st: &Entity<InputState>,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> impl IntoElement {
    let err = ed.custom_errors.get(&col.id).cloned();
    // Mockup 79b (D-252): "–" on hover takes the field off this person; deleting it for
    // everyone is in Columns.
    let group = SharedString::from(format!("cfield-{}", col.id.0));
    let cid = col.id.clone();
    let bin = div()
        .absolute()
        .top(px(-2.))
        .right_0()
        .invisible()
        .group_hover(group.clone(), |d| d.visible())
        .child(
            icon_button(
                SharedString::from(format!("cfield-remove-{}", col.id.0)),
                t,
                "minus",
                true,
            )
            .tooltip(crate::ui::tip(tr("Remove from this person")))
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.remove_contact_field(cid.clone(), cx)
            }))
            .test_support(),
        );
    let body = field(
        t,
        &col.name,
        div()
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(
                div()
                    .rounded(RADIUS_MD)
                    .when(err.is_some(), |d| d.border_1().border_color(t.danger_text))
                    .relative()
                    .child({
                        let mut inp =
                            Input::new(st).id(SharedString::from(format!("ccustom-{}", col.id.0)));
                        if matches!(col.kind, cleis_core::column::ColumnKind::Date) {
                            inp = inp.suffix(super::calendar::open_button(
                                format!("cal-open-c-{}", col.id.0),
                                super::calendar::CalTarget::ContactCustom(col.id.clone()),
                                t,
                                cx,
                            ));
                        }
                        inp
                    })
                    .when_some(
                        s.calendar.as_ref().filter(|x| {
                            x.target == super::calendar::CalTarget::ContactCustom(col.id.clone())
                        }),
                        |d, x| {
                            d.child(super::calendar::popup(
                                super::calendar::render(s, x, t, cx),
                                CONTROL_MD,
                            ))
                        },
                    ),
            )
            .when_some(err, |d, e| {
                d.child(div().text_size(TEXT_SM).text_color(t.danger_text).child(e))
            }),
    );
    div()
        .id(group.clone())
        .relative()
        .group(group)
        .child(body)
        .child(bin)
        .test_support()
}

impl CleisApp {
    /// Mockup 79b (D-252): a field taken off the shown contact (its value with it); the field
    /// stays for the others.
    pub fn remove_contact_field(&mut self, col: cleis_core::ColumnId, cx: &mut Context<Self>) {
        let Some(id) = self
            .session()
            .and_then(|s| s.contacts_ui.editor.as_ref().map(|e| e.contact))
        else {
            return;
        };
        if let Some(s) = self.session()
            && let Some((c, v)) = s.contacts_ui.added_fields.as_mut()
            && *c == id
        {
            v.retain(|x| *x != col);
        }
        self.update_contact(
            id,
            move |c| {
                c.fields.remove(&col);
                None
            },
            cx,
        );
    }

    /// 10/12/2026: a contacts field deleted, with its values on every contact; asked first
    /// when some contact has a value.
    pub fn ask_delete_contact_field(&mut self, id: cleis_core::ColumnId, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let n = s
            .contacts
            .iter()
            .filter(|c| c.fields.contains_key(&id))
            .count();
        let name = s
            .columns
            .iter()
            .find(|c| c.id == id)
            .map(|c| c.name.clone())
            .unwrap_or_default();
        s.contacts_ui.field_aim = Some(id);
        if n == 0 {
            self.delete_contact_field(cx);
            return;
        }
        if let Some(s) = self.session() {
            s.confirm = Some(Confirm {
                title: crate::trf!("Delete the field {}?", name).into(),
                body: crate::i18n::plural(
                    n,
                    "Its value is erased from {} contact.",
                    "Its values are erased from {} contacts.",
                )
                .into(),
                button: tr("Delete").into(),
                action: ConfirmAction::DeleteContactField,
                alt: None,
            });
        }
        cx.notify();
    }

    pub fn delete_contact_field(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.session().and_then(|s| s.contacts_ui.field_aim.take()) else {
            return;
        };
        let ids: Vec<cleis_core::ContactId> = self
            .session()
            .map(|s| {
                s.contacts
                    .iter()
                    .filter(|c| c.fields.contains_key(&id))
                    .map(|c| c.id)
                    .collect()
            })
            .unwrap_or_default();
        for cid in ids {
            let id = id.clone();
            self.update_contact(
                cid,
                move |c| {
                    c.fields.remove(&id);
                    None
                },
                cx,
            );
        }
        self.delete_column(cleis_core::column::Table::Contacts, &id, cx);
        if let Some(s) = self.session() {
            s.contacts_ui.editor = None;
        }
        cx.notify();
    }
}

fn linked_list(s: &Session, c: &Contact, t: &Tokens, cx: &mut Context<CleisApp>) -> Div {
    let id = c.id;
    let mut d = div().flex().flex_col().gap(px(4.));
    for e in s
        .entries
        .iter()
        .filter(|e| c.linked_entries.contains(&e.id))
    {
        let eid = e.id;
        let pw = e.password.clone();
        d = d.child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .h(px(32.))
                .px(px(8.))
                .bg(t.bg)
                .border_1()
                .border_color(t.line)
                .rounded(RADIUS_MD)
                .child(site_icon(t, e.name.chars().next().unwrap_or('?'), 20.))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .text_ellipsis()
                        .child(e.name.clone()),
                )
                .when(!pw.is_empty(), |d| {
                    d.child(
                        icon_button(SharedString::from(format!("lk-pw-{eid}")), t, "key", true)
                            .tooltip(tip(tr("Copy password")))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.copy(pw.clone(), "Password", cx)
                            })),
                    )
                })
                .child(
                    icon_button(SharedString::from(format!("unlink-{eid}")), t, "x", true)
                        .tooltip(tip(tr("Unlink")))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.update_contact(
                                id,
                                move |c| {
                                    c.linked_entries.retain(|x| *x != eid);
                                    None
                                },
                                cx,
                            )
                        }))
                        .test_support(),
                ),
        );
    }
    d
}

fn linked(s: &Session, c: &Contact, t: &Tokens, cx: &mut Context<CleisApp>) -> Div {
    let id = c.id;
    let open = s.contacts_ui.menu == Some(ContactMenu::Link);
    let mut pick = menu_box(t)
        .top(px(32.))
        .left_0()
        .w(px(260.))
        .max_h(px(320.))
        .overflow_hidden();
    let mut entries: Vec<_> = s
        .entries
        .iter()
        .filter(|e| !c.linked_entries.contains(&e.id))
        .collect();
    entries.sort_by_key(|e| fold(&e.name));
    for e in entries {
        let eid = e.id;
        pick = pick.child(
            menu_item(format!("link-{eid}"), t, None, e.name.clone(), false)
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(s) = this.session() {
                        s.contacts_ui.menu = None;
                    }
                    this.update_contact(
                        id,
                        move |c| {
                            c.linked_entries.push(eid);
                            None
                        },
                        cx,
                    )
                }))
                .test_support(),
        );
    }
    div()
        .p(px(12.))
        .flex()
        .flex_col()
        .gap(px(12.))
        .child(field_head(t, "Vault items for this contact", None::<Div>))
        .child(linked_list(s, c, t, cx))
        .child(
            div()
                .relative()
                .child(
                    button("link-item", t, BtnKind::Default, true)
                        .child(icon("link", 14., t.text))
                        .child(tr("Link an item"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.toggle_contact_menu(ContactMenu::Link, cx)
                        }))
                        .test_support(),
                )
                .when(open, |d| d.child(deferred(crate::ui::drop_in(pick)))),
        )
        .children(uses(s, c, t, cx))
}

/// How many things the contact is linked to: its items, the events and tasks it takes part in,
/// the pages that mention it or whose rows name it (mockup 71d: none, no Linked tab).
pub fn linked_count(s: &Session, c: &Contact) -> usize {
    use cleis_core::library::Cell;
    use cleis_core::work::Person;
    let who = Person::Contact(c.id);
    let key = format!("contact:{}", c.id);
    c.linked_entries.len()
        + s.agenda
            .events
            .iter()
            .filter(|e| e.people.contains(&who))
            .count()
        + s.agenda
            .tasks
            .iter()
            .filter(|k| k.assignees.contains(&who))
            .count()
        + s.library
            .nodes
            .values()
            .filter(|n| n.meta.trashed.is_none())
            .filter(|n| {
                n.cells
                    .values()
                    .any(|v| matches!(v, Cell::Contact(x) if *x == c.id))
                    || n.blocks
                        .iter()
                        .any(|b| b.text.contains(&key) || b.target.as_deref() == Some(key.as_str()))
            })
            .count()
}

impl CleisApp {
    /// "Link an item…" (the contact's menu, its right-click): its Linked tab, the picker open.
    pub fn open_link_item(&mut self, id: ContactId, window: &mut Window, cx: &mut Context<Self>) {
        self.show_contact(id, window, cx);
        if let Some(s) = self.session() {
            s.contacts_ui.tab = 1;
            s.contacts_ui.menu = Some(ContactMenu::Link);
        }
        cx.notify();
    }
}

/// Where else the contact is (audit 01/12/2026): the events and tasks of the calendar it takes
/// part in, the Library's pages that mention it or whose rows name it. A click opens them.
fn uses(s: &Session, c: &Contact, t: &Tokens, cx: &mut Context<CleisApp>) -> Vec<Div> {
    use cleis_core::library::Cell;
    use cleis_core::work::Person;
    let who = Person::Contact(c.id);
    let key = format!("contact:{}", c.id);
    let line = |id: SharedString, icon_name: &'static str, title: String, when: String| {
        div()
            .id(id)
            .flex()
            .items_center()
            .gap(px(8.))
            .h(px(32.))
            .px(px(8.))
            .bg(t.bg)
            .border_1()
            .border_color(t.line)
            .rounded(RADIUS_MD)
            .cursor_pointer()
            .hover(|d| d.bg(t.surface_hover))
            .child(icon(icon_name, 14., t.text_muted))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .text_ellipsis()
                    .child(title),
            )
            .child(
                div()
                    .text_size(TEXT_SM)
                    .text_color(t.text_muted)
                    .child(when),
            )
    };
    let mut out = vec![];
    // The calendar: the latest first.
    let mut work: Vec<(
        i64,
        Option<cleis_core::EventId>,
        Option<cleis_core::TaskId>,
        String,
    )> = s
        .agenda
        .events
        .iter()
        .filter(|e| e.people.contains(&who))
        .map(|e| (e.day, Some(e.id), None, e.title.clone()))
        .chain(
            s.agenda
                .tasks
                .iter()
                .filter(|k| k.assignees.contains(&who))
                .map(|k| (k.day.unwrap_or(i64::MAX), None, Some(k.id), k.title.clone())),
        )
        .collect();
    if !work.is_empty() {
        work.sort_by_key(|w| std::cmp::Reverse(w.0));
        let mut list = div().flex().flex_col().gap(px(4.));
        for (day, ev, task, title) in work.into_iter().take(20) {
            let id = ev
                .map(|e| format!("cuse-ev-{e}"))
                .or(task.map(|k| format!("cuse-task-{k}")))
                .unwrap_or_default();
            let when = if day == i64::MAX {
                tr("No date").to_owned()
            } else {
                crate::format::date(day * 86_400)
            };
            let icon_name = if ev.is_some() { "calendar" } else { "check" };
            list = list.child(
                line(id.into(), icon_name, title, when)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.open_tab(crate::app::Tab::Calendar, None, cx);
                        this.open_found(day, ev, task, window, cx);
                    }))
                    .test_support(),
            );
        }
        out.push(
            div()
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(field_head(t, "Calendar", None::<Div>))
                .child(list),
        );
    }
    // The Library: pages that mention the contact, rows that name it.
    let mut pages: Vec<(i64, cleis_core::PageId, String)> = s
        .library
        .nodes
        .iter()
        .filter(|(_, n)| n.meta.trashed.is_none())
        .filter(|(_, n)| {
            n.cells
                .values()
                .any(|v| matches!(v, Cell::Contact(x) if *x == c.id))
                || n.blocks
                    .iter()
                    .any(|b| b.text.contains(&key) || b.target.as_deref() == Some(key.as_str()))
        })
        .map(|(id, n)| (n.meta.updated, *id, n.meta.title.clone()))
        .collect();
    if !pages.is_empty() {
        pages.sort_by_key(|p| std::cmp::Reverse(p.0));
        let mut list = div().flex().flex_col().gap(px(4.));
        for (updated, page, title) in pages.into_iter().take(20) {
            let title = if title.is_empty() {
                tr("Untitled").to_owned()
            } else {
                title
            };
            list = list.child(
                line(
                    format!("cuse-page-{page}").into(),
                    "file",
                    title,
                    crate::format::date(updated),
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.load_library();
                    this.open_page(page, window, cx);
                }))
                .test_support(),
            );
        }
        out.push(
            div()
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(field_head(t, "Library", None::<Div>))
                .child(list),
        );
    }
    out
}

fn history(c: &Contact, t: &Tokens, cx: &mut Context<CleisApp>) -> Div {
    let row = |k: &str, v: String| {
        div()
            .flex()
            .text_size(TEXT_SM)
            .child(
                div()
                    .w(px(80.))
                    .text_color(t.text_muted)
                    .child(crate::i18n::tr_owned(k)),
            )
            .child(div().flex_1().child(v))
    };
    let mut out = div()
        .p(px(12.))
        .flex()
        .flex_col()
        .gap(px(8.))
        .child(row("Created", crate::format::date(c.created)))
        .child(row("Edited", crate::format::date(c.updated)));
    // Mockup 69d: the versions set aside when it changed on two sides at once.
    let id = c.id;
    for (i, v) in c.versions.iter().enumerate() {
        let f = &v.fields;
        let mut lines = vec![f.display_name()];
        for x in [&f.company, &f.job_title] {
            if !x.is_empty() {
                lines.push(x.clone());
            }
        }
        lines.extend(f.emails.iter().map(|e| e.value.clone()));
        lines.extend(f.phones.iter().map(|p| p.value.clone()));
        out = out.child(
            div()
                .id(SharedString::from(format!("contact-version-{i}")))
                .mt(px(4.))
                .p(px(10.))
                .flex()
                .flex_col()
                .gap(px(4.))
                .bg(t.bg)
                .border_1()
                .border_color(t.line)
                .rounded(RADIUS_MD)
                .child(
                    div()
                        .text_size(TEXT_XS)
                        .text_color(t.text_muted)
                        .truncate()
                        .child(crate::trf!(
                            "Set aside {} · {}",
                            crate::format::date(v.at),
                            v.from
                        )),
                )
                .children(
                    lines
                        .into_iter()
                        .map(|l| div().text_size(TEXT_SM).truncate().child(l)),
                )
                .child(
                    div().pt(px(4.)).flex().justify_end().child(
                        button(
                            SharedString::from(format!("contact-version-use-{i}")),
                            t,
                            BtnKind::Default,
                            true,
                        )
                        .child(tr("Use this version"))
                        .on_click(
                            cx.listener(move |this, _, _, cx| this.use_contact_version(id, i, cx)),
                        )
                        .test_support(),
                    ),
                ),
        );
    }
    out
}

impl CleisApp {
    /// History › Use this version: its fields taken back (the version shown until now set
    /// aside in its place; Ctrl+Z undoes it).
    pub fn use_contact_version(&mut self, id: ContactId, i: usize, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let Some(mut c) = s.contacts.iter().find(|c| c.id == id).cloned() else {
            return;
        };
        let Some(v) = c.versions.get(i).cloned() else {
            return;
        };
        s.remember_contacts(&[id]);
        let now = c.clone();
        c.versions.remove(i);
        c.set_aside(&now, "Cleis");
        cleis_core::mailbox::take_fields(&mut c, &v.fields);
        c.updated = cleis_core::now();
        if s.vault.put_contact(&c).is_ok()
            && let Some(x) = s.contacts.iter_mut().find(|x| x.id == id)
        {
            *x = c;
        }
        s.toast = Some(tr("Version used").into());
        s.refilter();
        cx.notify();
    }
}

// ---------- 21. Merge & fix ----------

fn reason_text(r: Reason) -> &'static str {
    match r {
        Reason::SameEmail => "Same email",
        Reason::SamePhone => "Same phone",
        Reason::SimilarName => "Similar name",
    }
}

fn merge_card(
    s: &Session,
    c: &Contact,
    keep: bool,
    other: &Contact,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> impl IntoElement {
    let id = c.id;
    let folder = s
        .spaces
        .iter()
        .find(|sp| sp.id == c.space)
        .map(|sp| crate::i18n::space(&sp.name))
        .unwrap_or_default();
    let rows = [
        ("Company", c.company.clone(), other.company.clone()),
        (
            "Email",
            c.primary_email().unwrap_or_default(),
            other.primary_email().unwrap_or_default(),
        ),
        (
            "Phone",
            c.primary_phone().unwrap_or_default(),
            other.primary_phone().unwrap_or_default(),
        ),
        (
            "Birthday",
            c.birthday.map(|b| b.display()).unwrap_or_default(),
            other.birthday.map(|b| b.display()).unwrap_or_default(),
        ),
        ("Folder", folder, String::new()),
    ];
    let mut kv = div().flex().flex_col().gap(px(4.));
    for (k, v, o) in rows {
        let diff = !v.is_empty() && k != "Folder" && v != o;
        kv = kv.child(
            div()
                .flex()
                .text_size(TEXT_SM)
                .child(div().w(px(80.)).text_color(t.text_muted).child(tr(k)))
                .child(
                    div()
                        .flex_1()
                        .when(diff, |d| d.text_color(t.auto_text))
                        .child(if v.is_empty() { "—".to_owned() } else { v }),
                ),
        );
    }
    div()
        .id(SharedString::from(format!("merge-card-{id}")))
        .flex_1()
        .p(px(12.))
        .flex()
        .flex_col()
        .gap(px(8.))
        .bg(t.bg)
        .border_1()
        .border_color(if keep { t.primary } else { t.line })
        .rounded(RADIUS_LG)
        .cursor_pointer()
        .tooltip(tip(tr("Keep this one")))
        .on_click(cx.listener(move |this, _, _, cx| {
            if let Some(s) = this.session() {
                let group = duplicates(s)
                    .iter()
                    .find(|g| g.contacts.contains(&id))
                    .map(|g| g.contacts.clone());
                if let Some(g) = group {
                    s.contacts_ui.review = Some((g, id));
                }
            }
            cx.notify();
        }))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(contact_avatar(t, c, 32.))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .child(div().font_weight(W_MEDIUM).child(c.display_name()))
                        .child(div().text_size(TEXT_SM).text_color(t.text_muted).child(tr(
                            if keep {
                                "Kept"
                            } else {
                                "Merged into the other"
                            },
                        ))),
                ),
        )
        .child(kv)
        .test_support()
}

fn most_complete(members: &[&Contact]) -> Option<ContactId> {
    members
        .iter()
        .max_by_key(|c| c.search_text().len())
        .map(|c| c.id)
}

/// The addresses that will not reach anyone (mockup 59f).
pub fn mail_issues(s: &Session) -> Vec<cleis_core::email_check::Issue> {
    cleis_core::email_check::issues(
        s.contacts.iter(),
        &s.contacts_ui.mail.answers,
        &s.prefs.ignored_emails,
    )
}

/// Merge & fix › E-mail addresses (mockup 59f): each address that will not reach anyone,
/// Remove address, Ignore, ⋯ › Delete the contact; Remove the N addresses.
fn mail_card(s: &Session, t: &Tokens, cx: &mut Context<CleisApp>) -> Div {
    let found = mail_issues(s);
    let m = &s.contacts_ui.mail;
    let when = match (m.running, m.checked) {
        (true, _) => tr("Checking…").to_owned(),
        (false, Some(at)) => crate::trf!(
            "Checked {} · {}",
            crate::format::when(at, cleis_core::now()),
            crate::i18n::plural(s.contacts.len(), "{} contact", "{} contacts")
        ),
        (false, None) => String::new(),
    };
    let mut card = section(t).child(
        row(t, true)
            .child(section_title(t, tr("E-mail addresses")))
            .child(hint(
                "mail-info",
                t,
                "Each domain is asked once whether it receives mail (MX record); nothing is sent to anyone",
            ))
            .when(!found.is_empty(), |d| {
                d.child(chip(
                    t,
                    Tone::Danger,
                    crate::trf!("{} not reachable", found.len()),
                    false,
                ))
            })
            .child(div().flex_1())
            .child(div().text_size(TEXT_SM).text_color(t.text_faint).child(when))
            .child(
                button("mail-check", t, BtnKind::Default, true)
                    .child(icon("sync", 14., t.text_muted))
                    .child(tr("Check again"))
                    .when(!m.running, |b| {
                        b.on_click(cx.listener(|this, _, _, cx| this.check_mail(cx)))
                    })
                    .test_support(),
            ),
    );
    if found.is_empty() && m.checked.is_some() {
        card = card.child(
            row(t, false)
                .text_color(t.text_muted)
                .child(icon("check", 14., t.success_text))
                .child(tr("Every address can receive mail")),
        );
    }
    for (i, f) in found.iter().enumerate() {
        let Some(c) = s.contacts.iter().find(|c| c.id == f.contact) else {
            continue;
        };
        let (id, index, address) = (f.contact, f.index, f.address.clone());
        let open = s.contacts_ui.menu == Some(ContactMenu::Mail(i));
        card = card.child(
            row(t, false)
                .id(SharedString::from(format!("mail-row-{i}")))
                .child(avatar(t, &c.initials(), 24.))
                .child(
                    div()
                        .w(px(160.))
                        .flex_none()
                        .truncate()
                        .font_weight(W_MEDIUM)
                        .child(c.display_name()),
                )
                .child(
                    div()
                        .w(px(250.))
                        .flex_none()
                        .truncate()
                        .text_color(t.danger_text)
                        .line_through()
                        .child(f.address.clone()),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_color(t.text_muted)
                        .child(tr(f.verdict.reason())),
                )
                .child(
                    button(
                        SharedString::from(format!("mail-remove-{i}")),
                        t,
                        BtnKind::Ghost,
                        true,
                    )
                    .child(tr("Remove address"))
                    .on_click(
                        cx.listener(move |this, _, _, cx| {
                            this.remove_addresses(&[(id, index)], cx)
                        }),
                    )
                    .test_support(),
                )
                .child(
                    button(
                        SharedString::from(format!("mail-ignore-{i}")),
                        t,
                        BtnKind::Ghost,
                        true,
                    )
                    .child(tr("Ignore"))
                    .on_click(cx.listener(move |this, _, _, cx| this.ignore_address(&address, cx)))
                    .test_support(),
                )
                .child(
                    div()
                        .relative()
                        .child(
                            icon_button(
                                SharedString::from(format!("mail-more-{i}")),
                                t,
                                "more",
                                true,
                            )
                            .tooltip(tip(tr("More")))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                if let Some(s) = this.session() {
                                    s.contacts_ui.menu = if open {
                                        None
                                    } else {
                                        Some(ContactMenu::Mail(i))
                                    };
                                }
                                cx.notify();
                            }))
                            .test_support(),
                        )
                        .when(open, |d| {
                            d.child(crate::ui::popup_below(
                                menu_in(
                                    "mail-menu",
                                    menu_box(t).relative().w(px(200.)).child(
                                        menu_item(
                                            SharedString::from(format!("mail-delete-{i}")),
                                            t,
                                            Some("trash"),
                                            tr("Delete the contact"),
                                            true,
                                        )
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.trash_contact(id, cx)
                                        }))
                                        .test_support(),
                                    ),
                                ),
                                CONTROL_SM,
                            ))
                        }),
                )
                .test_support(),
        );
    }
    if found.len() > 1 {
        let all: Vec<(ContactId, usize)> = found.iter().map(|f| (f.contact, f.index)).collect();
        card = card.child(
            row(t, false).justify_end().child(
                button("mail-remove-all", t, BtnKind::DangerGhost, false)
                    .child(icon("trash", 14., t.danger_text))
                    .child(crate::trf!("Remove the {} addresses", found.len()))
                    .on_click(cx.listener(move |this, _, _, cx| this.remove_addresses(&all, cx)))
                    .test_support(),
            ),
        );
    }
    card
}

impl CleisApp {
    /// Merge & fix shown: its addresses checked once by itself (mockup 59f).
    pub fn ensure_mail_check(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        if s.tab == crate::app::Tab::Contacts
            && s.contacts_ui.filter == ContactFilter::Merge
            && s.contacts_ui.mail.checked.is_none()
            && !s.contacts_ui.mail.running
        {
            self.check_mail(cx);
        }
    }

    /// Each domain asked once, off the interface's thread; the demo and the tests never ask
    /// the network.
    pub fn check_mail(&mut self, cx: &mut Context<Self>) {
        let demo = self.demo || self.no_shortcuts;
        let stand_in = self.mail_stand_in.clone();
        let Some(s) = self.session() else { return };
        let domains = cleis_core::email_check::domains(s.contacts.iter());
        let local = match stand_in {
            Some(m) => Some(
                domains
                    .iter()
                    .filter_map(|d| m.get(d).map(|v| (d.clone(), *v)))
                    .collect(),
            ),
            None if demo => Some(
                domains
                    .iter()
                    .map(|d| (d.clone(), crate::mail_check::demo_answer(d)))
                    .collect(),
            ),
            None => None,
        };
        if let Some(answers) = local {
            s.contacts_ui.mail.answers = answers;
            s.contacts_ui.mail.checked = Some(cleis_core::now());
            cx.notify();
            return;
        }
        s.contacts_ui.mail.running = true;
        cx.notify();
        let task = cx.background_spawn(async move { crate::mail_check::ask(domains) });
        cx.spawn(async move |this, cx| {
            let answers = task.await;
            this.update(cx, |this, cx| {
                if let Some(s) = this.session() {
                    s.contacts_ui.mail.answers = answers;
                    s.contacts_ui.mail.checked = Some(cleis_core::now());
                    s.contacts_ui.mail.running = false;
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// The addresses taken off their contacts (the contacts stay); one Ctrl+Z puts them back.
    pub fn remove_addresses(&mut self, which: &[(ContactId, usize)], cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let ids: Vec<ContactId> = which.iter().map(|w| w.0).collect();
        s.remember_contacts(&ids);
        let mut n = 0;
        let now = cleis_core::now();
        for id in ids.iter().collect::<std::collections::BTreeSet<_>>() {
            let Some(c) = s.contacts.iter_mut().find(|c| c.id == *id) else {
                continue;
            };
            // From the last, so the places stay right.
            let mut idx: Vec<usize> = which.iter().filter(|w| w.0 == *id).map(|w| w.1).collect();
            idx.sort_unstable_by(|a, b| b.cmp(a));
            for i in idx {
                if i < c.emails.len() {
                    c.emails.remove(i);
                    n += 1;
                }
            }
            c.updated = now;
            if let Err(e) = s.vault.put_contact(c) {
                s.toast = Some(crate::trf!("Not saved: {}", e).into());
                cx.notify();
                return;
            }
        }
        s.contacts_ui.menu = None;
        s.toast = Some(
            if n == 1 {
                tr("Address removed · Ctrl+Z to undo").to_owned()
            } else {
                crate::trf!("{} addresses removed · Ctrl+Z to undo", n)
            }
            .into(),
        );
        cx.notify();
    }

    pub fn ignore_address(&mut self, address: &str, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        s.prefs.ignored_emails.insert(address.trim().to_lowercase());
        if let Err(e) = s.vault.set_preferences(&mut s.prefs) {
            s.toast = Some(crate::trf!("Not saved: {}", e).into());
        }
        cx.notify();
    }

    /// One contact to the trash (⋯ › Delete the contact); Ctrl+Z brings it back.
    pub fn trash_contact(&mut self, id: ContactId, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        s.contacts_ui.menu = None;
        let Some(space) = s.contacts.iter().find(|c| c.id == id).map(|c| c.space) else {
            return;
        };
        if !s.may(space, cleis_core::org::Perm::Delete) {
            s.toast = Some(tr("Your role does not allow deleting here").into());
            cx.notify();
            return;
        }
        s.remember_contacts(&[id]);
        if s.vault.delete_contact(id).is_ok()
            && let Some(i) = s.contacts.iter().position(|c| c.id == id)
        {
            let c = s.contacts.remove(i);
            s.contact_trash.push(c);
            s.toast = Some(tr("Moved to trash · Ctrl+Z to undo").into());
        }
        cx.notify();
    }
}

fn merge_page(s: &Session, t: &Tokens, cx: &mut Context<CleisApp>) -> Div {
    let groups = duplicates(s);
    let by_id = |id: &ContactId| s.contacts.iter().find(|c| c.id == *id);
    let mut page = div()
        .max_w(px(960.))
        .mx_auto()
        .flex()
        .flex_col()
        .gap(px(16.))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(12.))
                .min_h(px(32.))
                .child(
                    div()
                        .flex_1()
                        .text_size(TEXT_XL)
                        .line_height(px(26.))
                        .font_weight(W_STRONG)
                        .child(tr("Merge & fix")),
                )
                .when(!mail_issues(s).is_empty(), |d| {
                    d.child(chip(
                        t,
                        Tone::Danger,
                        crate::i18n::plural(
                            mail_issues(s).len(),
                            "{} e-mail to check",
                            "{} e-mails to check",
                        ),
                        false,
                    ))
                })
                .when(!groups.is_empty(), |d| {
                    d.child(chip(
                        t,
                        Tone::Auto,
                        crate::trf!(
                            "{} possible duplicate{}",
                            groups.len(),
                            if groups.len() == 1 { "" } else { "s" }
                        ),
                        false,
                    ))
                    .child(
                        button("merge-all", t, BtnKind::Primary, false)
                            .child(tr("Merge all"))
                            .on_click(cx.listener(|this, _, _, cx| this.merge_all(cx)))
                            .test_support(),
                    )
                }),
        );
    let mail = mail_card(s, t, cx);
    if groups.is_empty() {
        page = page.child(
            div()
                .py(px(48.))
                .flex()
                .flex_col()
                .items_center()
                .gap(px(8.))
                .border_1()
                .border_dashed()
                .border_color(t.line_strong)
                .rounded(RADIUS_LG)
                .text_color(t.text_muted)
                .child(icon("check", 16., t.success_text))
                .child(tr("No duplicates")),
        );
    }
    for (gi, g) in groups.iter().enumerate() {
        let members: Vec<&Contact> = g.contacts.iter().filter_map(by_id).collect();
        let Some(first) = members.first() else {
            continue;
        };
        let ids = g.contacts.clone();
        let reviewing = s
            .contacts_ui
            .review
            .as_ref()
            .filter(|(r, _)| *r == ids)
            .map(|(_, k)| *k)
            // The first group opens by itself, keeping its most complete contact.
            .or_else(|| {
                (gi == 0 && s.contacts_ui.review.is_none())
                    .then(|| most_complete(&members))
                    .flatten()
            });
        let ids_dismiss = ids.clone();
        let ids_merge = ids.clone();
        let ids_review = ids.clone();
        let mut sec = section(t).child(
            row(t, true)
                .child(
                    div()
                        .flex_1()
                        .font_weight(W_MEDIUM)
                        .child(first.display_name()),
                )
                .child(chip(t, Tone::Neutral, reason_text(g.reason), false))
                .when(members.len() > 2 || reviewing.is_none(), |d| {
                    d.child(div().text_size(TEXT_SM).text_color(t.text_muted).child(
                        crate::i18n::plural(members.len(), "{} contact", "{} contacts"),
                    ))
                })
                .child(
                    button(
                        SharedString::from(format!("not-dup-{gi}")),
                        t,
                        BtnKind::Ghost,
                        true,
                    )
                    .child(tr("Not a duplicate"))
                    .on_click(
                        cx.listener(move |this, _, _, cx| this.not_duplicate(&ids_dismiss, cx)),
                    )
                    .test_support(),
                )
                .child(match reviewing {
                    Some(keep) => button(
                        SharedString::from(format!("merge-{gi}")),
                        t,
                        BtnKind::Default,
                        true,
                    )
                    .child(tr("Merge"))
                    .on_click(
                        cx.listener(move |this, _, _, cx| this.merge_group(&ids_merge, keep, cx)),
                    )
                    .test_support(),
                    None => button(
                        SharedString::from(format!("review-{gi}")),
                        t,
                        BtnKind::Default,
                        true,
                    )
                    .child(tr("Review"))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(s) = this.session() {
                            s.contacts_ui.review = Some((ids_review.clone(), ids_review[0]));
                        }
                        cx.notify();
                    }))
                    .test_support(),
                }),
        );
        if let Some(keep) = reviewing {
            let kept = members
                .iter()
                .find(|c| c.id == keep)
                .copied()
                .unwrap_or(first);
            let mut cards = div().flex().gap(px(12.));
            for c in &members {
                let other = if c.id == kept.id {
                    members
                        .iter()
                        .find(|o| o.id != kept.id)
                        .copied()
                        .unwrap_or(kept)
                } else {
                    kept
                };
                cards = cards.child(merge_card(s, c, c.id == keep, other, t, cx));
            }
            sec = sec.child(cards);
        }
        page = page.child(sec);
    }
    page = page.child(mail);
    div().flex_1().min_w_0().flex().child(crate::scroll::area(
        "merge-page",
        &s.scrolls,
        div()
            .id("merge-page")
            .flex_1()
            .min_w_0()
            .overflow_y_scroll()
            .px(px(32.))
            .pt(px(24.))
            .pb(px(40.))
            .child(page),
        t,
        cx,
    ))
}

impl CleisApp {
    /// Choose a photo… : a picture file, scaled down and kept in the contact.
    pub fn choose_contact_photo(&mut self, id: ContactId, cx: &mut Context<Self>) {
        if let Some(s) = self.session() {
            s.contacts_ui.menu = None;
        }
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(tr("Choose a photo…").into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await
                && let Some(p) = paths.into_iter().next()
            {
                this.update(cx, |this, cx| this.contact_photo_from(id, &p, cx))
                    .ok();
            }
        })
        .detach();
        cx.notify();
    }

    /// A picture file becomes the contact's photo: centred square, 256 px, JPEG.
    pub fn contact_photo_from(
        &mut self,
        id: ContactId,
        path: &std::path::Path,
        cx: &mut Context<Self>,
    ) {
        match std::fs::read(path)
            .map_err(|e| e.to_string())
            .and_then(|b| portrait(&b))
        {
            Ok(url) => self.set_contact_photo(id, Some(url), cx),
            Err(e) => {
                if let Some(s) = self.session() {
                    s.toast = Some(crate::trf!("Photo not read: {}", e).into());
                }
                cx.notify();
            }
        }
    }

    pub fn set_contact_photo(
        &mut self,
        id: ContactId,
        photo: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let Some(s) = self.session() else { return };
        s.contacts_ui.menu = None;
        let Some(i) = s.contacts.iter().position(|c| c.id == id) else {
            return;
        };
        if !s.may(s.contacts[i].space, cleis_core::org::Perm::Edit) {
            s.toast = Some(tr("Your role does not allow changing it").into());
            cx.notify();
            return;
        }
        let mut c = s.contacts[i].clone();
        c.photo = photo;
        c.updated = cleis_core::now();
        s.remember_contacts(&[id]);
        match s.vault.put_contact(&c) {
            Ok(()) => s.contacts[i] = c,
            Err(e) => s.toast = Some(crate::trf!("Not saved: {}", e).into()),
        }
        cx.notify();
    }

    /// Email (30/11/2026): a new message in the mail app; when the computer sends email links to
    /// a web browser (Windows › Default apps › MAILTO), the address is copied instead of opening
    /// the browser.
    /// A copy of a contact, beside it (D-161, as an item of the Vault): "… copy", no photo
    /// history or links.
    pub fn duplicate_contact(&mut self, id: ContactId, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let Some(src) = s.contacts.iter().find(|c| c.id == id) else {
            return;
        };
        if !s.may(src.space, cleis_core::org::Perm::Edit) {
            s.toast = Some(tr("Your role does not allow adding here").into());
            cx.notify();
            return;
        }
        let mut c = src.clone();
        c.id = ContactId::new();
        if c.kind == cleis_core::contact::ContactKind::Organization || c.family.is_empty() {
            if c.company.is_empty() {
                c.given = crate::trf!("{} copy", c.given);
            } else {
                c.company = crate::trf!("{} copy", c.company);
            }
        } else {
            c.family = crate::trf!("{} copy", c.family);
        }
        c.linked_entries.clear();
        let now = cleis_core::now();
        c.created = now;
        c.updated = now;
        c.updated_by = None;
        s.remember_contacts(&[c.id]);
        if let Err(e) = s.vault.put_contact(&c) {
            s.toast = Some(crate::trf!("Not saved: {}", e).into());
            cx.notify();
            return;
        }
        s.selected_contact = Some(c.id);
        s.contacts_ui.editor = None;
        s.contacts.push(c);
        cx.notify();
    }

    pub fn write_email(&mut self, address: &str, cx: &mut Context<Self>) {
        // A browser opens email links, or (on a Mac) no app does: the address is copied.
        let copy = cleis_autofill::mail_opens_browser().unwrap_or(cfg!(target_os = "macos"));
        if copy {
            cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(address.to_owned()));
            if let Some(s) = self.session() {
                s.toast = Some(
                    if cfg!(target_os = "macos") {
                        tr("Address copied · no mail app for email links (Mail › Settings › Default email reader)")
                    } else {
                        tr("Address copied · no mail app for email links (Windows › Default apps › MAILTO)")
                    }
                    .into(),
                );
            }
            cx.notify();
            return;
        }
        cx.open_url(&format!("mailto:{address}"));
    }

    pub fn toggle_contact_menu(&mut self, m: ContactMenu, cx: &mut Context<Self>) {
        if let Some(s) = self.session() {
            s.contacts_ui.menu = if s.contacts_ui.menu == Some(m) {
                None
            } else {
                Some(m)
            };
        }
        cx.notify();
    }

    pub fn new_contact(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        // Where the list is (27/11/2026): the folder, the organization shown (its
        // "Uncategorized", made the first time by an admin), or the personal contacts.
        let space = match &s.contacts_ui.filter {
            ContactFilter::Folder(sp) => Some(*sp),
            ContactFilter::Org(k) => {
                let k = k.clone();
                match unfiled_of(s, &k) {
                    Some(sp) => Some(sp),
                    None => {
                        let manage = s
                            .all_orgs()
                            .find(|o| o.m.key() == k)
                            .is_some_and(|o| o.can(cleis_core::org::Perm::Manage));
                        if manage {
                            self.in_org(&k, |app| {
                                app.org_new_contacts_space("Uncategorized".into(), true, cx)
                            })
                            .flatten()
                        } else {
                            None
                        }
                    }
                }
            }
            _ => personal_default(s)
                .or_else(|| s.spaces.iter().find(|sp| sp.for_contacts).map(|sp| sp.id))
                .or(Some(s.vault.home_space())),
        };
        let Some(s) = self.session() else { return };
        let Some(space) = space.filter(|sp| s.may(*sp, cleis_core::org::Perm::Edit)) else {
            s.toast = Some(tr("Your role does not allow adding here").into());
            cx.notify();
            return;
        };
        let mut c = Contact::new(space);
        c.given = tr("New contact").into();
        if let ContactFilter::Label(l) = &s.contacts_ui.filter {
            super::contact_labels::tags_mut(&mut c, l)
                .insert(super::contact_labels::name_of(l).to_owned());
        }
        if matches!(
            s.contacts_ui.filter,
            ContactFilter::Merge | ContactFilter::Birthdays
        ) {
            s.contacts_ui.filter = ContactFilter::All;
        }
        if s.contacts_ui.filter == ContactFilter::Favorites {
            c.favorite = true;
        }
        s.remember_contacts(&[c.id]);
        match s.vault.put_contact(&c) {
            Ok(()) => {
                s.selected_contact = Some(c.id);
                s.contacts.push(c);
                s.contacts_ui.editor = None;
                s.contacts_ui.tab = 0;
                if let Some(st) = s.contacts_ui.search.clone() {
                    st.update(cx, |st, cx| st.set_value("", window, cx));
                }
                s.contacts_ui.query.clear();
            }
            Err(e) => s.toast = Some(crate::trf!("Not saved: {}", e).into()),
        }
        // Name box focused, its text selected, once the boxes exist.
        self.ensure_contact_editor(window, cx);
        if let Some(st) = self
            .session()
            .and_then(|s| s.contacts_ui.editor.as_ref())
            .and_then(|e| e.inputs.get(&Field::Name).cloned())
        {
            st.update(cx, |st, cx| {
                st.focus(window, cx);
                st.select_all(window, cx);
            });
        }
        cx.notify();
    }

    /// Delete (inspector, right-click, Del): to the trash, as in the Vault (30/11/2026); it is
    /// deleted for good from there.
    pub fn ask_delete_contact(&mut self, id: ContactId, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        s.contacts_ui.menu = None;
        s.remember_contacts(&[id]);
        match s.vault.delete_contact(id) {
            Ok(_) => {
                if let Some(i) = s.contacts.iter().position(|c| c.id == id) {
                    let c = s.contacts.remove(i);
                    s.contact_trash.push(c);
                }
                if s.selected_contact == Some(id) {
                    s.selected_contact = None;
                }
                s.contacts_ui.editor = None;
                s.toast = Some(tr("Moved to the trash").into());
            }
            Err(e) => s.toast = Some(crate::trf!("Not deleted: {}", e).into()),
        }
        cx.notify();
    }

    /// A contact of the trash deleted for good, asked first (it cannot come back).
    pub fn ask_purge_contact(&mut self, id: ContactId, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let name = s
            .contact_trash
            .iter()
            .find(|c| c.id == id)
            .map(|c| c.display_name())
            .unwrap_or_default();
        s.confirm = Some(Confirm {
            title: crate::trf!("Delete “{}” for good?", name).into(),
            body: tr("It is erased from this computer and cannot be restored.").into(),
            button: tr("Delete").into(),
            action: ConfirmAction::DeleteContact(id),
            alt: None,
        });
        cx.notify();
    }

    pub fn restore_contact(&mut self, id: ContactId, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        s.remember_contacts(&[id]);
        match s.vault.restore_contact(id) {
            Ok(_) => {
                if let Some(i) = s.contact_trash.iter().position(|c| c.id == id) {
                    let c = s.contact_trash.remove(i);
                    s.contacts.push(c);
                }
                s.toast = Some(tr("Restored").into());
            }
            Err(e) => s.toast = Some(crate::trf!("Not restored: {}", e).into()),
        }
        cx.notify();
    }

    pub fn ask_empty_contact_trash(&mut self, cx: &mut Context<Self>) {
        let Some(n) = self
            .session()
            .map(|s| s.contact_trash.len())
            .filter(|n| *n > 0)
        else {
            return;
        };
        if let Some(s) = self.session() {
            s.confirm = Some(Confirm {
                title: crate::trf!("Delete {} contacts for good?", n).into(),
                body: tr("They are erased from this computer and cannot be restored.").into(),
                button: tr("Empty trash").into(),
                action: ConfirmAction::EmptyContactTrash,
                alt: None,
            });
        }
        cx.notify();
    }

    pub fn empty_contact_trash(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let ids: Vec<_> = s.contact_trash.iter().map(|c| c.id).collect();
        let mut failed = 0;
        for id in ids {
            match s.vault.purge_contact(id) {
                Ok(_) => s.contact_trash.retain(|c| c.id != id),
                Err(_) => failed += 1,
            }
        }
        // What is erased cannot come back with Ctrl+Z.
        s.forget_records();
        s.toast = Some(if failed == 0 {
            tr("Trash emptied").into()
        } else {
            crate::i18n::plural(
                failed,
                "{} item could not be deleted",
                "{} items could not be deleted",
            )
            .into()
        });
        cx.notify();
    }

    /// Moves a contact to another contacts space; an organization's contact stays in it and,
    /// between two of its spaces, becomes a new contact there (as items, audit L-2).
    pub fn move_contact(&mut self, id: ContactId, to: cleis_core::SpaceId, cx: &mut Context<Self>) {
        self.move_contacts(vec![id], to, cx);
    }

    /// Moves contacts to another contacts space in one Ctrl+Z (D-192: several picked).
    pub fn move_contacts(
        &mut self,
        ids: Vec<ContactId>,
        to: cleis_core::SpaceId,
        cx: &mut Context<Self>,
    ) {
        use cleis_core::org::Perm;
        let Some(s) = self.session() else { return };
        let org_key = |sp| s.org_of(sp).map(|o| o.m.key());
        let mut plan = vec![];
        let mut refusal = None;
        for id in ids {
            let Some(from) = s.contacts.iter().find(|c| c.id == id).map(|c| c.space) else {
                continue;
            };
            if from == to {
                continue;
            }
            if s.is_org_space(from) && org_key(from) != org_key(to) {
                refusal = Some(tr("An organization's contacts stay in the organization"));
            } else if !s.may(to, Perm::Edit) || !s.may(from, Perm::Delete) {
                refusal = Some(tr("Your role does not allow moving it"));
            } else {
                let there = if s.is_org_space(from) {
                    ContactId::new()
                } else {
                    id
                };
                plan.push((id, there));
            }
        }
        if plan.is_empty() {
            if let Some(why) = refusal {
                s.toast = Some(why.into());
            }
            cx.notify();
            return;
        }
        let mut touched: Vec<ContactId> = plan.iter().flat_map(|(a, b)| [*a, *b]).collect();
        touched.dedup();
        s.remember_contacts(&touched);
        let (mut n, mut failed) = (0, None);
        for (id, there) in plan {
            let Some(i) = s.contacts.iter().position(|c| c.id == id) else {
                continue;
            };
            let mut c = s.contacts[i].clone();
            c.id = there;
            c.space = to;
            c.updated = cleis_core::now();
            let r = s.vault.put_contact(&c).and_then(|()| {
                if there != id {
                    s.vault.purge_contact(id).map(|_| ())
                } else {
                    Ok(())
                }
            });
            match r {
                Ok(()) => {
                    if s.selected_contact == Some(id) {
                        s.selected_contact = Some(there);
                    }
                    if s.picked_contacts.remove(&id) {
                        s.picked_contacts.insert(there);
                    }
                    s.contacts[i] = c;
                    n += 1;
                }
                Err(e) => failed = Some(e),
            }
        }
        s.contacts_ui.editor = None;
        let many = || crate::i18n::plural(n, "{} contact", "{} contacts");
        s.toast = Some(match (failed, refusal) {
            (Some(e), _) => crate::trf!("Not moved: {}", e).into(),
            (None, Some(why)) if n > 0 => crate::trf!("Moved: {} · {}", many(), why).into(),
            _ if n == 1 => tr("Moved").into(),
            _ => crate::trf!("Moved: {}", many()).into(),
        });
        cx.notify();
    }

    pub fn delete_contact(&mut self, id: ContactId) {
        let Some(s) = self.session() else { return };
        // Erased for good: Ctrl+Z no longer brings it back.
        s.forget_records();
        match s.vault.purge_contact(id) {
            Ok(_) => {
                s.contacts.retain(|c| c.id != id);
                s.contact_trash.retain(|c| c.id != id);
                if s.selected_contact == Some(id) {
                    s.selected_contact = None;
                }
                s.contacts_ui.editor = None;
                s.toast = Some(tr("Contact deleted").into());
            }
            Err(e) => s.toast = Some(crate::trf!("Not deleted: {}", e).into()),
        }
    }

    /// "New folder" from a menu: in the organization shown if this member manages it, else
    /// personal.
    pub fn start_new_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let org = self.session().and_then(|s| {
            filter_org(s, &s.contacts_ui.filter).filter(|k| {
                s.all_orgs()
                    .find(|o| o.m.key() == *k)
                    .is_some_and(|o| o.can(cleis_core::org::Perm::Manage))
            })
        });
        self.start_new_folder_in(org, window, cx);
    }

    /// A folder named in place under its section: personal, or the organization's (`org`).
    pub fn start_new_folder_in(
        &mut self,
        org: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(s) = self.session() {
            s.contacts_ui.new_folder_org = org;
        }
        let st = cx.new(|cx| InputState::new(window, cx).placeholder(tr("Folder name")));
        st.update(cx, |st, cx| st.focus(window, cx));
        let sub = cx.subscribe_in(
            &st,
            window,
            |this, input, ev: &gpui_kit::component::input::InputEvent, _, cx| {
                use gpui_kit::component::input::InputEvent;
                match ev {
                    InputEvent::PressEnter { .. } => {
                        let name = input.read(cx).value().to_string();
                        this.create_folder(&name, cx);
                    }
                    InputEvent::Blur => {
                        if let Some(s) = this.session() {
                            s.contacts_ui.new_folder = None;
                        }
                        cx.notify();
                    }
                    _ => {}
                }
            },
        );
        if let Some(s) = self.session() {
            s.contacts_ui.new_folder = Some(st);
            s.contacts_ui.subs.push(sub);
        }
        cx.notify();
    }

    pub fn create_folder(&mut self, name: &str, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        s.contacts_ui.new_folder = None;
        let name = name.trim();
        if name.is_empty() {
            cx.notify();
            return;
        }
        // An organization's folder goes through it (its members get it as a space).
        if let Some(k) = s.contacts_ui.new_folder_org.take() {
            let name = name.to_owned();
            self.in_org(&k, |app| app.org_new_contacts_space(name, false, cx));
            cx.notify();
            return;
        }
        let r = s.vault.create_space(
            name,
            SpaceKind::Personal,
            cleis_store::EncryptionMode::EndToEnd,
            true,
        );
        match r.and_then(|id| Ok((id, s.vault.spaces()?))) {
            Ok((id, spaces)) => {
                s.spaces = spaces;
                super::agenda_org::take_calendars(s);
                s.contacts_ui.filter = ContactFilter::Folder(id);
                s.remember_folder(crate::app::FolderStep::Made(id));
            }
            Err(e) => s.toast = Some(crate::trf!("Folder not created: {}", e).into()),
        }
        cx.notify();
    }

    fn not_duplicate(&mut self, ids: &[ContactId], cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        for (i, a) in ids.iter().enumerate() {
            for b in &ids[i + 1..] {
                let pair = if a < b { (*a, *b) } else { (*b, *a) };
                s.prefs.not_duplicates.insert(pair);
            }
        }
        if let Err(e) = s.vault.set_preferences(&mut s.prefs) {
            s.toast = Some(crate::trf!("Not saved: {}", e).into());
        }
        s.contacts_ui.review = None;
        cx.notify();
    }

    /// Merges a group into `keep` (D-39): empty fields filled, lists united, others deleted.
    pub fn merge_group(&mut self, ids: &[ContactId], keep: ContactId, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let others: Vec<Contact> = s
            .contacts
            .iter()
            .filter(|c| ids.contains(&c.id) && c.id != keep)
            .cloned()
            .collect();
        // Ctrl+Z takes the merged contacts back apart.
        let mut all = vec![keep];
        all.extend(others.iter().map(|o| o.id));
        s.remember_contacts(&all);
        let Some(k) = s.contacts.iter_mut().find(|c| c.id == keep) else {
            return;
        };
        for o in &others {
            dedupe::merge(k, o);
        }
        k.updated = cleis_core::now();
        let saved = s.vault.put_contact(k);
        if let Err(e) = saved {
            s.toast = Some(crate::trf!("Not merged: {}", e).into());
            cx.notify();
            return;
        }
        for o in &others {
            let _ = s.vault.purge_contact(o.id);
        }
        s.contacts.retain(|c| !others.iter().any(|o| o.id == c.id));
        s.contacts_ui.review = None;
        s.contacts_ui.editor = None;
        s.selected_contact = Some(keep);
        s.toast = Some(tr("Merged").into());
        cx.notify();
    }

    fn merge_all(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let groups = duplicates(s);
        for g in groups.iter() {
            // Keep the most complete contact of each group.
            let keep = {
                let Some(s) = self.session() else { return };
                let members: Vec<&Contact> = g
                    .contacts
                    .iter()
                    .filter_map(|id| s.contacts.iter().find(|c| c.id == *id))
                    .collect();
                most_complete(&members)
            };
            if let Some(k) = keep {
                self.merge_group(&g.contacts, k, cx);
            }
        }
    }

    /// Saves contacts as a vCard 4.0 file chosen by the user.
    pub fn export_vcard(&mut self, ids: Vec<ContactId>, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        s.contacts_ui.menu = None;
        let list: Vec<&Contact> = s.contacts.iter().filter(|c| ids.contains(&c.id)).collect();
        // Audit L-4 (D-19): an organization's contacts leave Cleis only with the Export right,
        // and the export is written to its log.
        let org_spaces: std::collections::BTreeSet<cleis_core::SpaceId> = list
            .iter()
            .map(|c| c.space)
            .filter(|sp| s.is_org_space(*sp))
            .collect();
        if !org_spaces.is_empty() {
            let allowed = s
                .org
                .as_ref()
                .and_then(|o| o.me())
                .is_some_and(|m| m.export || cleis_core::org::is_admin_role(&m.role));
            if !allowed {
                s.toast = Some(tr("Your organization does not let you export its contacts").into());
                cx.notify();
                return;
            }
        }
        let Some(first) = list.first() else { return };
        let name = format!(
            "{}.vcf",
            first.display_name().replace(['/', '\\', ':'], "-")
        );
        let data = cleis_core::vcard::write(&list);
        let count = list.len();
        for sp in org_spaces {
            self.org_log(
                cleis_core::org::Action::Exported,
                Some(sp),
                format!("{count} contacts"),
                cx,
            );
        }
        let Some(_s) = self.session() else { return };
        let dir = directories::UserDirs::new()
            .and_then(|d| d.download_dir().map(|p| p.to_owned()))
            .unwrap_or_else(std::env::temp_dir);
        let rx = cx.prompt_for_new_path(&dir, Some(&name));
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(path))) = rx.await {
                let r = std::fs::write(&path, data);
                this.update(cx, |this, cx| {
                    let msg = match r {
                        Ok(()) => tr("vCard saved").to_owned(),
                        Err(e) => crate::trf!("Not saved: {}", e),
                    };
                    this.toast(msg, cx);
                })
                .ok();
            }
        })
        .detach();
    }
}

/// Side of a contact's photo, in pixels: sharp at twice the inspector's 40 px, and more.
const PORTRAIT: u32 = 256;

/// A picture (any format the `image` crate reads) as a contact photo: the centred square, scaled
/// to [`PORTRAIT`] px, JPEG, as a `data:` URL.
pub fn portrait(bytes: &[u8]) -> Result<String, String> {
    portrait_of(bytes, PORTRAIT)
}

/// A picture as a centred square of `side` pixels (at most its own), JPEG, as a `data:` URL.
pub fn portrait_of(bytes: &[u8], side_max: u32) -> Result<String, String> {
    let img = image::load_from_memory(bytes).map_err(|e| e.to_string())?;
    let side = img.width().min(img.height());
    let sq = img.crop_imm(
        (img.width() - side) / 2,
        (img.height() - side) / 2,
        side,
        side,
    );
    let small = sq
        .resize_exact(
            side_max.min(side),
            side_max.min(side),
            image::imageops::FilterType::Lanczos3,
        )
        .to_rgb8();
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 85)
        .encode_image(&small)
        .map_err(|e| e.to_string())?;
    Ok(cleis_core::contact::photo_url("image/jpeg", &out))
}

/// The contacts picked with `id`, dragged together (D-192); empty when it is not picked.
fn picked_with(s: &Session, id: ContactId) -> Vec<ContactId> {
    if s.picked_contacts.contains(&id) {
        s.picked_contacts.iter().copied().collect()
    } else {
        vec![]
    }
}
