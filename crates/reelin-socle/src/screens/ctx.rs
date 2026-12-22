//! Menus opened by a right-click (mockups 33 to 33d): an item of the vault, a space or folder of
//! the sidebar, a contact, a member. The menu opens at the pointer, a click outside or Escape
//! closes it, and a "▸" row opens its submenu on hover.

use crate::app::{CleisApp, FolderDialog, Session, Tab};
use crate::i18n::tr;
use crate::theme::*;
use crate::ui::*;
use cleis_core::org::{MemberChange, Perm};
use cleis_core::{ContactId, EntryId, MemberId, SpaceId};
use gpui_kit::TestSupportExt;
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, ClickEvent, Context, Div, MouseButton, MouseDownEvent, Pixels, Point, SharedString,
    Stateful, Window, anchored, deferred, div, point, px,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CtxTarget {
    /// Lot 70 (D-245): a row of the Billing tab.
    Bill(super::billing::BillTarget),
    /// A contacts' folder.
    Space(SpaceId),
    Contact(ContactId),
    Member(MemberId),
    /// The contacts (table or cards) outside any contact (26/11/2026, as mockup 35).
    ContactsVoid,
    /// The contacts' sidebar outside any folder.
    ContactsSidebar,
    /// The contacts' Trash (D-161).
    ContactTrash,
    /// A contacts' label (mockup 71c): which one is `contacts_ui.label_aim`.
    ContactLabel,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sub {
    Move,
    Copy,
    Role,
    Spaces,
    Sort,
    /// A folder's icon (mockup 48g).
    Icon,
}

pub struct CtxMenu {
    pub at: Point<Pixels>,
    pub target: CtxTarget,
    pub sub: Option<Sub>,
    /// A submenu about to close (the pointer left its row): cancelled when it reaches the
    /// submenu, so a diagonal path across the rows below does not close it.
    pub closing: u64,
}

const ROW: f32 = 28.;
const SEP: f32 = 9.;
const PAD: f32 = 4.;
const WIDTH: f32 = 240.;

fn tip(
    text: &'static str,
) -> impl Fn(&mut Window, &mut gpui_kit::App) -> gpui_kit::AnyView + 'static {
    move |window, cx| {
        gpui_kit::component::tooltip::Tooltip::new(crate::i18n::tr_dynamic(text)).build(window, cx)
    }
}

/// Shortcut as written on this system ("Ctrl+D", "⌘D").
pub fn keys(k: &str) -> String {
    if cfg!(target_os = "macos") {
        k.replace("Ctrl+Shift+", "⇧⌘")
            .replace("Ctrl+Alt+", "⌥⌘")
            .replace("Ctrl+", "⌘")
            .replace("Del", "⌫")
    } else {
        k.to_owned()
    }
}

/// Outline of the row or card whose menu is open (it is not selected: mockup 37o).
pub fn aim_ring(t: &Tokens, radius: Pixels) -> Div {
    div()
        .absolute()
        .inset_0()
        .border_1()
        .border_color(t.focus)
        .rounded(radius)
}

/// Listener for `.on_mouse_down(MouseButton::Right, …)` on a row.
pub fn on_right(
    target: CtxTarget,
    cx: &mut Context<CleisApp>,
) -> impl Fn(&MouseDownEvent, &mut Window, &mut gpui_kit::App) + 'static {
    cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
        cx.stop_propagation();
        this.open_ctx(target, ev.position, window, cx);
    })
}

/// Builds the rows of one menu and keeps their height, to align a submenu with its row.
pub(crate) struct Rows<'a> {
    t: &'a Tokens,
    pub(crate) menu: Div,
    pub(crate) y: f32,
    /// Top of the row that opens the submenu.
    pub(crate) sub_y: f32,
}

impl<'a> Rows<'a> {
    pub(crate) fn new(t: &'a Tokens) -> Self {
        Self {
            t,
            menu: menu_box(t).relative().w(px(WIDTH)),
            y: PAD,
            sub_y: PAD,
        }
    }

    pub(crate) fn row(&mut self, el: impl IntoElement) {
        let m = std::mem::replace(&mut self.menu, div());
        self.menu = m.child(el);
        self.y += ROW;
    }

    pub(crate) fn sep(&mut self) {
        let t = self.t;
        let m = std::mem::replace(&mut self.menu, div());
        self.menu = m.child(div().h(px(1.)).my(px(4.)).bg(t.line));
        self.y += SEP;
    }
}

/// The keys of a shortcut inside Cleis, as chosen (mockup 38); none: not shown.
fn keys_of(s: &Session, name: &str) -> String {
    s.prefs.app_key(name)
}

/// A row with an optional shortcut on the right.
pub(crate) fn item(
    id: impl Into<SharedString>,
    t: &Tokens,
    icon_name: &str,
    label: impl Into<SharedString>,
    shortcut: Option<&str>,
    danger: bool,
) -> Stateful<Div> {
    menu_item(id, t, Some(icon_name), label, danger)
        .child(div().flex_1())
        .when_some(shortcut.filter(|k| !k.is_empty()), |d, k| {
            d.child(
                div()
                    .text_size(TEXT_XS)
                    .text_color(t.text_faint)
                    .child(keys(k)),
            )
        })
}

/// A row that opens a submenu ("Move to ▸").
fn parent(
    id: &str,
    t: &Tokens,
    icon_name: &str,
    label: &'static str,
    sub: Sub,
    open: bool,
    cx: &mut Context<CleisApp>,
) -> AnyElement {
    menu_item(
        SharedString::from(id.to_owned()),
        t,
        Some(icon_name),
        label,
        false,
    )
    .when(open, |d| d.bg(t.surface_hover))
    .child(div().flex_1())
    .child(icon("chevronR", 12., t.text_muted))
    .on_hover(cx.listener(move |this, on: &bool, _, cx| {
        if *on {
            this.ctx_sub(Some(sub), cx);
        }
    }))
    .on_click(cx.listener(move |this, _, _, cx| this.ctx_sub(Some(sub), cx)))
    .test_support()
    .into_any_element()
}

/// Closes the submenu when the pointer reaches another row.
pub(crate) fn plain(el: Stateful<Div>, cx: &mut Context<CleisApp>) -> Stateful<Div> {
    el.on_hover(cx.listener(|this, on: &bool, _, cx| {
        if *on {
            this.ctx_sub_later(cx);
        }
    }))
}

/// A row that runs `f` then closes the menu.
pub(crate) fn act(
    el: Stateful<Div>,
    cx: &mut Context<CleisApp>,
    f: impl Fn(&mut CleisApp, &mut Window, &mut Context<CleisApp>) + 'static,
) -> AnyElement {
    plain(el, cx)
        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
            this.close_ctx(cx);
            f(this, window, cx);
        }))
        .test_support()
        .into_any_element()
}

/// A greyed row with the reason in its tooltip.
fn off(el: Stateful<Div>, why: &'static str, cx: &mut Context<CleisApp>) -> AnyElement {
    plain(el, cx)
        .opacity(0.45)
        .cursor_default()
        .tooltip(tip(why))
        .into_any_element()
}

pub fn menu_open(s: &Session) -> bool {
    s.picked_move
        || s.calendar.is_some()
        || s.wheel.is_some()
        || s.pref_menu.is_some()
        || s.folder_menu.is_some()
        || s.security.menu.is_some()
        || s.contacts_ui.menu.is_some()
        || s.contacts_ui.add_menu.is_some()
        || s.contacts_ui.import.menu.is_some()
        || s.contacts_ui.import.folder_menu
        || s.org.as_ref().is_some_and(|o| o.ui.menu.is_some())
        || s.billing.ui.menu.is_some()
}

/// Audit U-2: below the open menu (menus are painted last), a layer that closes it when the
/// pointer goes down anywhere else.
/// Which menu the layer outside closes (its button's toggle reads it: `just_closed`).
pub fn open_menu_key(s: &mut Session) -> String {
    if s.columns_menu.is_some() {
        "columns".into()
    } else if let Some(super::org::OrgMenu::Policy(k)) = s.org.as_ref().and_then(|o| o.ui.menu) {
        format!("org:{k}")
    } else {
        String::new()
    }
}

pub fn outside(s: &Session, cx: &mut Context<CleisApp>) -> Option<AnyElement> {
    menu_open(s).then(|| {
        div()
            .id("menu-outside")
            .absolute()
            .inset_0()
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    let key = this.session().map(open_menu_key).unwrap_or_default();
                    this.menus_closed_at = Some((std::time::Instant::now(), key));
                    this.close_menus(cx)
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, _, _, cx| this.close_menus(cx)),
            )
            .into_any_element()
    })
}

pub fn render(
    s: &Session,
    t: &Tokens,
    window: &Window,
    cx: &mut Context<CleisApp>,
) -> Option<AnyElement> {
    let m = s.ctx.as_ref()?;
    let (main, sub) = match m.target {
        CtxTarget::Bill(b) => (super::billing::ctx_menu(s, b, t, cx)?, None),
        CtxTarget::Space(id) => space_menu(s, id, m.sub, t, cx)?,
        CtxTarget::Contact(id) => contact_menu(s, id, m.sub, t, cx)?,
        CtxTarget::Member(id) => member_menu(s, id, m.sub, t, cx)?,
        CtxTarget::ContactsVoid => contacts_void_menu(s, m.sub, t, cx),
        CtxTarget::ContactsSidebar => {
            let mut r = Rows::new(t);
            r.row(act(
                item(
                    "cx-new-contact-folder",
                    t,
                    "folder",
                    tr("New folder"),
                    None,
                    false,
                ),
                cx,
                |this, window, cx| this.start_new_folder(window, cx),
            ));
            // The shortcuts shown, as the Vault's (mockup 35b; D-161).
            r.sep();
            r.row(
                div()
                    .id("cx-cshortcuts-head")
                    .h(px(24.))
                    .px(px(8.))
                    .flex()
                    .items_center()
                    .text_size(TEXT_XS)
                    .font_weight(W_MEDIUM)
                    .text_color(t.text_muted)
                    .child(tr("Shortcuts")),
            );
            let on = s.prefs.contact_shortcuts;
            for (ix, label) in [
                "All contacts",
                "Favorites",
                "Birthdays soon",
                "Uncategorized",
            ]
            .into_iter()
            .enumerate()
            {
                // A tick does not close the menu: several can be changed in a row.
                r.row(
                    plain(toggle_item(format!("cx-csc-{ix}"), t, label, on[ix]), cx)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.update_prefs(
                                |p| p.contact_shortcuts[ix] = !p.contact_shortcuts[ix],
                                cx,
                            );
                        }))
                        .test_support(),
                );
            }
            r.sep();
            r.row(act(
                item("cx-ccustomize", t, "grip", tr("Customize"), None, false),
                cx,
                |this, _, cx| this.toggle_customize(cx),
            ));
            (r.menu, None)
        }
        CtxTarget::ContactLabel => (
            super::contact_labels::menu(s, t, cx).unwrap_or_else(|| menu_box(t)),
            None,
        ),
        CtxTarget::ContactTrash => {
            let mut r = Rows::new(t);
            r.row(act(
                item("cx-ctrash-open", t, "trash", tr("Open"), None, false),
                cx,
                |this, _, cx| {
                    if let Some(s) = this.session() {
                        s.contacts_ui.filter = super::contacts::ContactFilter::Trash;
                        s.contacts_ui.editor = None;
                    }
                    cx.notify();
                },
            ));
            r.sep();
            r.row(if s.contact_trash.is_empty() {
                plain(
                    item(
                        "cx-ctrash-empty",
                        t,
                        "trash",
                        tr("Empty trash…"),
                        None,
                        true,
                    )
                    .opacity(0.45),
                    cx,
                )
                .into_any_element()
            } else {
                act(
                    item(
                        "cx-ctrash-empty",
                        t,
                        "trash",
                        tr("Empty trash…"),
                        None,
                        true,
                    ),
                    cx,
                    |this, _, cx| this.ask_empty_contact_trash(cx),
                )
            });
            (r.menu, None)
        }
    };
    // The submenu hangs off the menu without changing its size: opening it never moves the
    // menu under the pointer (the window edge would push both up).
    // Near the right edge, the submenu opens on the left.
    let room = window.viewport_size().width - m.at.x;
    let left = room < px(WIDTH + 240. + 16.);
    // Near the bottom, it ends with the menu instead of starting at its row.
    let up = window.viewport_size().height - m.at.y < px(340.);
    let keep = cx.listener(|this, on: &bool, _, cx| {
        if *on && let Some(m) = this.session().and_then(|s| s.ctx.as_mut()) {
            m.closing = m.closing.wrapping_add(1);
            cx.notify();
        }
    });
    let body = main.when_some(sub, |d, (y, menu)| {
        d.child(
            menu.absolute()
                .when(!left, |d| d.left(px(WIDTH - 4.)))
                .when(left, |d| d.right(px(WIDTH - 4.)))
                .when(!up, |d| d.top(px(y - PAD)))
                .when(up, |d| d.bottom(px(-1.)))
                .id("ctx-submenu")
                .on_hover(keep),
        )
    });
    Some(
        deferred(
            div()
                .id("ctx-overlay")
                .absolute()
                .inset_0()
                .occlude()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| this.close_ctx(cx)),
                )
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(|this, _, _, cx| this.close_ctx(cx)),
                )
                .child(
                    anchored()
                        .position(m.at + point(px(2.), px(2.)))
                        .snap_to_window_with_margin(px(8.))
                        .child(crate::ui::menu_in(format!("ctx-{:?}", m.target), body)),
                ),
        )
        .with_priority(2)
        .into_any_element(),
    )
}

pub(crate) type Built = (Div, Option<(f32, Div)>);

/// A row with a tick when `on` (Sort by, Shortcuts); the label stays aligned without it.
pub(crate) fn check_item(
    id: impl Into<SharedString>,
    t: &Tokens,
    label: &str,
    on: bool,
) -> Stateful<Div> {
    div()
        .id(gpui_kit::ElementId::Name(id.into()))
        .h(px(ROW))
        .px(px(8.))
        .flex()
        .items_center()
        .gap(px(8.))
        .rounded(RADIUS_SM)
        .cursor_pointer()
        .text_color(t.text)
        .hover(|d| d.bg(t.surface_hover))
        .child(
            div()
                .size(px(14.))
                .flex_none()
                .when(on, |d| d.child(icon("check", 14., t.accent_text))),
        )
        .child(crate::i18n::tr_owned(label))
}

/// A row with a box to tick in the place of its icon (an on / off setting: Full width,
/// Header row), unlike [`check_item`], whose tick marks the one chosen among several.
pub(crate) fn toggle_item(
    id: impl Into<SharedString>,
    t: &Tokens,
    label: &str,
    on: bool,
) -> Stateful<Div> {
    div()
        .id(gpui_kit::ElementId::Name(id.into()))
        .h(px(ROW))
        .px(px(8.))
        .flex()
        .items_center()
        .gap(px(8.))
        .rounded(RADIUS_SM)
        .cursor_pointer()
        .text_color(t.text)
        .hover(|d| d.bg(t.surface_hover))
        .child(crate::ui::tick_box(t, on))
        .child(crate::i18n::tr_owned(label))
}

/// A right-click among the contacts outside any contact (as mockup 35 for the vault).
fn contacts_void_menu(
    s: &Session,
    sub: Option<Sub>,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> (Div, Option<(f32, Div)>) {
    let mut r = Rows::new(t);
    r.row(act(
        item(
            "cx-new-contact",
            t,
            "plus",
            tr("New contact"),
            Some(&*keys_of(s, "new")),
            false,
        ),
        cx,
        |this, window, cx| this.new_contact(window, cx),
    ));
    r.row(act(
        item(
            "cx-new-contact-folder",
            t,
            "folder",
            tr("New folder"),
            None,
            false,
        ),
        cx,
        |this, window, cx| this.start_new_folder(window, cx),
    ));
    r.sep();
    // Audit of 09/12 (point 31): Sort by, as in the Vault (the contacts have no own order).
    r.sub_y = r.y;
    r.row(parent(
        "cx-csort",
        t,
        "list",
        "Sort by",
        Sub::Sort,
        sub == Some(Sub::Sort),
        cx,
    ));
    r.row(act(
        item(
            "cx-contact-columns",
            t,
            "columns",
            tr("Columns…"),
            None,
            false,
        ),
        cx,
        |this, _, cx| this.toggle_columns_menu(cleis_core::column::Table::Contacts, cx),
    ));
    let cards = s.contacts_ui.cards;
    r.row(act(
        item(
            "cx-contact-view",
            t,
            if cards { "list" } else { "columns" },
            if cards {
                tr("Show as table")
            } else {
                tr("Show as cards")
            },
            None,
            false,
        ),
        cx,
        move |this, _, cx| {
            if let Some(s) = this.session() {
                s.contacts_ui.cards = !cards;
            }
            cx.notify();
        },
    ));
    r.sep();
    r.row(act(
        item("cx-contact-import", t, "upload", tr("Import…"), None, false),
        cx,
        // The contacts import (vCard, CSV), not the Vault's (09/12/2026).
        |this, _, cx| this.open_contact_import(cx),
    ));
    let subm = (sub == Some(Sub::Sort)).then(|| {
        let now = s
            .prefs
            .contact_sort
            .as_ref()
            .map_or("name", |c| c.column.as_str())
            .to_owned();
        let mut m = menu_box(t).w(px(200.));
        for (col, label) in [
            ("name", "Name"),
            ("company", "Company"),
            ("email", "Email"),
            ("city", "City"),
            ("birthday", "Birthday"),
        ] {
            m = m.child(
                check_item(format!("cx-csort-{col}"), t, label, now == col)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.close_ctx(cx);
                        this.update_prefs(
                            move |p| {
                                p.contact_sort = Some(cleis_core::settings::ColumnSort {
                                    column: col.to_owned(),
                                    desc: false,
                                })
                            },
                            cx,
                        );
                        if let Some(s) = this.session() {
                            s.refilter();
                        }
                    }))
                    .test_support(),
            );
        }
        (r.sub_y, m)
    });
    (r.menu, subm)
}

fn space_menu(
    s: &Session,
    id: SpaceId,
    sub: Option<Sub>,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> Option<Built> {
    let sp = s.spaces.iter().find(|x| x.id == id)?;
    let mut r = Rows::new(t);
    // Contacts' folders (30/11/2026): Rename, Icon, Delete; "My contacts" itself is not one.
    if !sp.for_contacts {
        return None;
    }
    {
        let personal = sp.kind != cleis_store::SpaceKind::Organization;
        let manage = s.org_of(id).is_some_and(|o| o.can(Perm::Manage));
        if !(personal || manage) {
            return None;
        }
        let default = s
            .spaces
            .iter()
            .find(|x| x.for_contacts && x.kind == cleis_store::SpaceKind::Personal)
            .map(|x| x.id);
        let removable = !(personal && Some(id) == default) && !sp.unfiled;
        if removable {
            r.row(act(
                item("cx-rename", t, "text", tr("Rename"), None, false),
                cx,
                move |this, window, cx| {
                    if personal {
                        this.open_folder_rename(id, window, cx)
                    } else {
                        this.open_rename(id, window, cx)
                    }
                },
            ));
        }
        r.sub_y = r.y;
        r.row(parent(
            "cx-icon",
            t,
            "palette",
            "Icon",
            Sub::Icon,
            sub == Some(Sub::Icon),
            cx,
        ));
        if removable {
            r.sep();
            r.row(act(
                item("cx-delete-folder", t, "trash", tr("Delete"), None, true),
                cx,
                move |this, _, cx| {
                    if personal {
                        if let Some(s) = this.session() {
                            s.folder = Some(FolderDialog::Delete(id));
                        }
                    } else if let Some(o) = super::org::org_mut(this) {
                        o.ui.delete_space = Some(id);
                    }
                    cx.notify();
                },
            ));
        }
    }
    let subm = (sub == Some(Sub::Icon)).then(|| (r.sub_y, icon_grid(sp, t, cx)));
    Some((r.menu, subm))
}

/// Mockup 48g: the icons a folder can take, the current one outlined; Default puts the folder
/// icon back.
fn icon_grid(sp: &cleis_store::SpaceInfo, t: &Tokens, cx: &mut Context<CleisApp>) -> Div {
    let id = sp.id;
    let current = crate::ui::folder_icon(sp.icon.as_deref());
    let mut grid = div()
        .id("cx-icon-grid")
        .flex()
        .flex_wrap()
        .gap(px(4.))
        .w(px(32. * 6. + 4. * 5.))
        .max_h(px(260.))
        .overflow_y_scroll();
    for name in crate::ui::cleis_icons().iter().copied() {
        let on = name == current;
        let mut label = name.to_owned();
        if let Some(f) = label.get_mut(0..1) {
            f.make_ascii_uppercase();
        }
        grid = grid.child(
            div()
                .id(SharedString::from(format!("cx-icon-{name}")))
                .size(px(32.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(RADIUS_MD)
                .cursor_pointer()
                .when(on, |d| d.border_2().border_color(t.primary))
                .hover(|d| d.bg(t.surface_hover))
                .child(icon(name, 16., if on { t.text } else { t.text_muted }))
                .tooltip(crate::ui::tip(crate::i18n::tr_owned(&label)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.close_ctx(cx);
                    this.set_space_icon(id, (name != "folder").then_some(name), cx);
                }))
                .test_support(),
        );
    }
    menu_box(t)
        .w(px(32. * 6. + 4. * 5. + 16. + 4.))
        .min_w(px(0.))
        .p(px(8.))
        .gap(px(4.))
        .child(crate::scroll::icon_grid(grid, t))
        .child(div().h(px(1.)).my(px(4.)).bg(t.line))
        .child(
            menu_item("cx-icon-default", t, Some("folder"), "Default", false)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.close_ctx(cx);
                    this.set_space_icon(id, None, cx);
                }))
                .test_support(),
        )
}

fn contact_menu(
    s: &Session,
    id: ContactId,
    sub: Option<Sub>,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> Option<Built> {
    let c = s.contacts.iter().find(|c| c.id == id)?;
    let mut r = Rows::new(t);
    let email = c.primary_email();
    let phone = c.primary_phone();
    let mail = item("cx-mail", t, "mail", tr("Send e-mail"), None, false);
    r.row(match email.clone() {
        // As the card's button: copied when email links open a browser (30/11/2026).
        Some(e) => act(mail, cx, move |this, _, cx| this.write_email(&e, cx)),
        None => off(mail, "No e-mail address", cx),
    });
    let call = item("cx-call", t, "phone", tr("Call"), None, false);
    r.row(match phone.clone() {
        Some(p) => act(call, cx, move |_, _, cx| {
            let n: String = p
                .chars()
                .filter(|c| c.is_ascii_digit() || *c == '+')
                .collect();
            // RFC 3966: no spaces in a tel: address (dots and dashes are allowed).
            cx.open_url(&format!("tel:{}", n.replace(' ', "")));
        }),
        None => off(call, "No phone number", cx),
    });
    let copy_y = r.y;
    r.row(parent(
        "cx-copy",
        t,
        "copy",
        "Copy",
        Sub::Copy,
        sub == Some(Sub::Copy),
        cx,
    ));
    r.sep();
    r.row(act(
        item(
            "cx-fav",
            t,
            "star",
            if c.favorite {
                "Remove from favorites"
            } else {
                "Add to favorites"
            },
            None,
            false,
        ),
        cx,
        move |this, _, cx| {
            this.update_contact(
                id,
                |c| {
                    c.favorite = !c.favorite;
                    None
                },
                cx,
            )
        },
    ));
    // As an item of the Vault (D-161).
    r.row(act(
        item(
            "cx-cduplicate",
            t,
            "copy",
            tr("Duplicate"),
            Some(&*keys_of(s, "duplicate")),
            false,
        ),
        cx,
        move |this, _, cx| this.duplicate_contact(id, cx),
    ));
    r.row(act(
        item("cx-vcard", t, "download", tr("Export vCard"), None, false),
        cx,
        move |this, _, cx| this.export_vcard(vec![id], cx),
    ));
    let move_y = r.y;
    r.row(parent(
        "cx-move",
        t,
        "folder",
        "Move to",
        Sub::Move,
        sub == Some(Sub::Move),
        cx,
    ));
    r.sep();
    r.row(act(
        item(
            "cx-delete-contact",
            t,
            "trash",
            tr("Move to trash"),
            Some(&*keys_of(s, "trash")),
            true,
        ),
        cx,
        move |this, _, cx| this.ask_delete_contact(id, cx),
    ));
    let subm = match sub {
        Some(Sub::Copy) => {
            let mut m = menu_box(t).w(px(220.));
            let mut add =
                |key: &str, label: &'static str, value: Option<String>, what: &'static str| {
                    let el = menu_item(
                        SharedString::from(format!("cx-copy-{key}")),
                        t,
                        None,
                        label,
                        false,
                    );
                    m = std::mem::replace(&mut m, div()).child(match value {
                        Some(v) => el
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.close_ctx(cx);
                                this.copy(v.clone(), what, cx);
                            }))
                            .test_support()
                            .into_any_element(),
                        None => el.opacity(0.45).cursor_default().into_any_element(),
                    });
                };
            add("email", "E-mail", email, "E-mail");
            add("phone", "Phone", phone, "Phone");
            add("card", "Card as text", Some(c.text_card()), "Card");
            Some((copy_y, m))
        }
        Some(Sub::Move) => {
            let from_org = s.org_of(c.space).map(|o| o.m.key());
            let mut m = menu_box(t).w(px(220.));
            for sp in s
                .spaces
                .iter()
                .filter(|sp| sp.for_contacts && sp.id != c.space)
            {
                let to = sp.id;
                let el = menu_item(
                    format!("cx-move-{to}"),
                    t,
                    Some("folder"),
                    crate::i18n::space(&sp.name),
                    false,
                );
                let to_org = s.org_of(to).map(|o| o.m.key());
                m = m.child(if from_org.is_some() && from_org != to_org {
                    el.opacity(0.45)
                        .cursor_default()
                        .tooltip(tip(tr(
                            "An organization's contacts stay in the organization",
                        )))
                        .into_any_element()
                } else {
                    el.on_click(cx.listener(move |this, _, _, cx| {
                        this.close_ctx(cx);
                        let ids = this
                            .session()
                            .map(|s| s.picked_contacts_with(id))
                            .unwrap_or_default();
                        this.move_contacts(ids, to, cx);
                    }))
                    .test_support()
                    .into_any_element()
                });
            }
            Some((move_y, m))
        }
        _ => None,
    };
    Some((r.menu, subm))
}

fn member_menu(
    s: &Session,
    id: MemberId,
    sub: Option<Sub>,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> Option<Built> {
    use cleis_core::org::{SUPER_ADMIN, is_admin_role};
    let o = s.org.as_ref()?;
    let st = o.state.as_ref()?;
    let m = st.members.iter().find(|m| m.id == id)?;
    let i_admins = o.can(Perm::Admins);
    let admin = is_admin_role(&m.role);
    let editable = m.id != st.me.id && (!admin || i_admins) && o.can(Perm::Manage);
    // Role and spaces first, then the actions of the row's "⋯" menu.
    let mut head = Rows::new(t);
    let (mut role_y, mut spaces_y) = (PAD, PAD);
    if editable {
        role_y = head.y;
        head.row(parent(
            "cx-role",
            t,
            "shield",
            "Role",
            Sub::Role,
            sub == Some(Sub::Role),
            cx,
        ));
        if !admin {
            spaces_y = head.y;
            head.row(parent(
                "cx-spaces",
                t,
                "folder",
                "Spaces",
                Sub::Spaces,
                sub == Some(Sub::Spaces),
                cx,
            ));
        }
    }
    // 07/12/2026: an administrator gives a member a photo (or takes it away), as the member
    // does in Settings › Profile.
    if editable {
        head.row(act(
            item(
                "cx-member-photo",
                t,
                "image",
                tr("Set a photo…"),
                None,
                false,
            ),
            cx,
            move |this, _, cx| this.pick_member_photo(id, cx),
        ));
        // 09/12/2026: a name mistyped at the invitation, corrected by an administrator.
        head.row(act(
            item("cx-member-rename", t, "pen", tr("Rename…"), None, false),
            cx,
            move |this, window, cx| this.open_rename_member(id, window, cx),
        ));
        if m.photo.is_some() {
            head.row(act(
                item(
                    "cx-member-photo-remove",
                    t,
                    "x",
                    tr("Remove the photo"),
                    None,
                    false,
                ),
                cx,
                move |this, _, cx| {
                    this.org_member(
                        MemberChange {
                            member: id,
                            photo: Some(String::new()),
                            ..Default::default()
                        },
                        cx,
                    )
                },
            ));
        }
    }
    let actions = super::org::member_menu(o, st, m, t, cx);
    let menu = if editable {
        head.sep();
        head.menu.child(
            actions
                .relative()
                .p_0()
                .border_0()
                .shadow_none()
                .bg(gpui_kit::Hsla::transparent_black()),
        )
    } else {
        actions.relative()
    };
    let subm = match sub {
        Some(Sub::Role) if editable => {
            let mut sm = menu_box(t).w(px(220.));
            // D-223: the roles offered (not the old Admin), under their shown names.
            for r in st
                .roles
                .iter()
                .filter(|r| r.offered() && (i_admins || !r.is_admin()))
            {
                let rid = r.id.clone();
                let on = r.id == m.role;
                sm = sm.child(
                    menu_item(
                        format!("cx-role-{}", r.id),
                        t,
                        None,
                        crate::i18n::tr_owned(r.label()),
                        false,
                    )
                    .child(div().flex_1())
                    .when(on, |d| d.child(icon("check", 14., t.text)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.close_ctx(cx);
                        if rid == SUPER_ADMIN {
                            this.ask_action(crate::app::ConfirmAction::MakeSuper(id), cx);
                            return;
                        }
                        this.org_member(
                            MemberChange {
                                member: id,
                                role: Some(rid.clone()),
                                ..Default::default()
                            },
                            cx,
                        );
                    }))
                    .test_support(),
                );
            }
            Some((role_y, sm))
        }
        Some(Sub::Spaces) if editable => {
            let mut sm = menu_box(t).w(px(220.));
            for sv in &st.spaces {
                let on = m.spaces.contains(&sv.id);
                let sid = sv.id;
                let current = m.spaces.clone();
                let locked = sv.reserved && !i_admins;
                let el = menu_item(
                    format!("cx-msp-{sid}"),
                    t,
                    sv.reserved.then_some("lock"),
                    o.space_name(sid),
                    false,
                )
                .child(div().flex_1())
                .child(crate::ui::tick_box(t, on));
                sm = sm.child(if locked {
                    el.opacity(0.45)
                        .cursor_default()
                        .tooltip(tip(tr("Reserved: its owner changes its members")))
                        .into_any_element()
                } else {
                    el.on_click(cx.listener(move |this, _, _, cx| {
                        let mut next = current.clone();
                        if on {
                            next.retain(|x| *x != sid);
                        } else {
                            next.push(sid);
                        }
                        this.org_member(
                            MemberChange {
                                member: id,
                                spaces: Some(next),
                                ..Default::default()
                            },
                            cx,
                        );
                    }))
                    .test_support()
                    .into_any_element()
                });
            }
            Some((spaces_y, sm))
        }
        _ => None,
    };
    Some((menu, subm))
}

impl CleisApp {
    pub fn open_ctx(
        &mut self,
        target: CtxTarget,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(s) = self.session() else { return };
        // The right-clicked row keeps the selection and the inspector as they are: only a left
        // click opens an item. The row is outlined while its menu is open (`aimed`).
        s.folder_menu = None;
        s.filter_menu = false;
        if let Some(o) = s.org.as_mut() {
            o.ui.menu = None;
        }
        s.ctx = Some(CtxMenu {
            at,
            target,
            sub: None,
            closing: 0,
        });
        let focus = s.main_focus.clone();
        window.focus(&focus, cx);
        cx.notify();
    }

    /// Sort by ▸ (mockup 35): kept in the preferences, the list sorted again at once.
    pub fn set_sort(&mut self, by: cleis_core::settings::SortBy, cx: &mut Context<Self>) {
        // "My order" keeps the order made before; items never placed follow, as shown now.
        if let Some(s) = self.session()
            && by == cleis_core::settings::SortBy::Manual
            && s.prefs.sort_by != by
        {
            let mut order: Vec<EntryId> = s
                .prefs
                .item_order
                .iter()
                .copied()
                .filter(|x| s.entries.iter().any(|e| e.id == *x))
                .collect();
            for i in &s.visible {
                let id = s.entries[*i].id;
                if !order.contains(&id) {
                    order.push(id);
                }
            }
            s.prefs.item_order = order;
        }
        self.update_prefs(
            |p| {
                p.sort_by = by;
                p.vault_sort = None;
            },
            cx,
        );
        if let Some(s) = self.session() {
            s.refilter();
        }
        cx.notify();
    }

    /// A click on a column's heading (03/12/2026): the list sorted by that column, up; a second
    /// click on the same heading reverses it.
    pub fn sort_by_column(
        &mut self,
        table: cleis_core::column::Table,
        column: &str,
        cx: &mut Context<Self>,
    ) {
        use cleis_core::settings::ColumnSort;
        let Some(s) = self.session() else { return };
        let now = Some(s.prefs.contact_sort.clone().unwrap_or(ColumnSort {
            column: "name".into(),
            desc: false,
        }));
        let next = ColumnSort {
            column: column.to_owned(),
            desc: now.is_some_and(|n| n.column == column && !n.desc),
        };
        self.update_prefs(
            move |p| {
                let _ = table;
                p.contact_sort = Some(next);
            },
            cx,
        );
        if let Some(s) = self.session() {
            s.refilter();
        }
        cx.notify();
    }

    /// The click that just closed a menu through the layer outside it (a click on the menu's
    /// own button): it does not open it again.
    pub fn just_closed(&mut self, key: &str) -> bool {
        self.menus_closed_at
            .take()
            .is_some_and(|(t, k)| k == key && t.elapsed() < std::time::Duration::from_millis(400))
    }

    pub fn close_menus(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        s.billing.ui.menu = None;
        s.picked_move = false;
        s.calendar = None;
        let wheel = s.wheel.take().is_some();
        s.pref_menu = None;
        s.folder_menu = None;
        s.security.menu = None;
        s.contacts_ui.menu = None;
        s.contacts_ui.new_field = None;
        s.contacts_ui.add_menu = None;
        s.contacts_ui.import.menu = None;
        s.contacts_ui.import.folder_menu = false;
        if let Some(o) = s.org.as_mut() {
            o.ui.menu = None;
        }
        // The wheel's colour was only shown: the saved accent comes back.
        if wheel {
            let prefs = s.prefs.clone();
            self.apply_appearance(&prefs, cx);
        }
        cx.notify();
    }

    pub fn close_ctx(&mut self, cx: &mut Context<Self>) {
        if let Some(s) = self.session()
            && s.ctx.take().is_some()
        {
            cx.notify();
        }
    }

    /// The pointer on another row: the submenu closes a moment later, unless it reaches it.
    fn ctx_sub_later(&mut self, cx: &mut Context<Self>) {
        let Some(m) = self.session().and_then(|s| s.ctx.as_mut()) else {
            return;
        };
        if m.sub.is_none() {
            return;
        }
        m.closing = m.closing.wrapping_add(1);
        let token = m.closing;
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(220))
                .await;
            this.update(cx, |this, cx| {
                if let Some(m) = this.session().and_then(|s| s.ctx.as_mut())
                    && m.closing == token
                {
                    m.sub = None;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    fn ctx_sub(&mut self, sub: Option<Sub>, cx: &mut Context<Self>) {
        if let Some(s) = self.session()
            && let Some(m) = s.ctx.as_mut()
        {
            // Back on the parent row: a close on its way is cancelled.
            m.closing = m.closing.wrapping_add(1);
            if m.sub != sub {
                m.sub = sub;
                cx.notify();
            }
        }
    }

    /// The keys of the contacts' list: arrows move the selection; Del and Ctrl+D act on the
    /// contact aimed or selected.
    pub fn item_key(
        &mut self,
        k: &gpui_kit::Keystroke,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(s) = self.session() else {
            return false;
        };
        if s.tab != Tab::Contacts {
            return false;
        }
        let m = &k.modifiers;
        let cmd = if cfg!(target_os = "macos") {
            m.platform
        } else {
            m.control
        };
        let del = !cmd
            && !m.alt
            && !m.shift
            && (k.key == "delete" || (cfg!(target_os = "macos") && k.key == "backspace"));
        // Audit U-3: arrows move the selection through the list.
        let step = match (cmd || m.alt || m.shift, k.key.as_str()) {
            (false, "down") => Some(1isize),
            (false, "up") => Some(-1),
            _ => None,
        };
        if let Some(step) = step {
            let ids: Vec<ContactId> = super::contacts::listed(s).iter().map(|c| c.id).collect();
            let at = s
                .selected_contact
                .and_then(|id| ids.iter().position(|x| *x == id));
            let next = match at {
                Some(i) => (i as isize + step).clamp(0, ids.len() as isize - 1) as usize,
                None => 0,
            };
            if let Some(id) = ids.get(next) {
                s.selected_contact = Some(*id);
            }
            cx.notify();
            return true;
        }
        // Several picked (D-161): Del moves them all to the trash.
        if del && s.picked_contacts.len() > 1 {
            self.picked_trash(cx);
            return true;
        }
        // With a row's menu open, its keys act on that row, not on the selection.
        let id = match s.ctx.as_ref().map(|m| m.target) {
            Some(CtxTarget::Contact(id)) => Some(id),
            _ => s.selected_contact,
        };
        let Some(id) = id else {
            return false;
        };
        if super::keys::pressed(k, &s.prefs.app_key("duplicate")) {
            s.ctx = None;
            self.duplicate_contact(id, cx);
            true
        } else if del || super::keys::pressed(k, &s.prefs.app_key("trash")) {
            s.ctx = None;
            self.ask_delete_contact(id, cx);
            true
        } else {
            false
        }
    }

    /// Closes the topmost menu or question (Escape, audit U-2). Returns whether one was open.
    pub fn close_top(&mut self, cx: &mut Context<Self>) -> bool {
        // Mockup 48j: Esc stops the middle click's scrolling first.
        if self.stop_autoscroll(cx) {
            return true;
        }
        let Some(s) = self.session() else {
            return false;
        };
        let closed = if s.billing.ui.menu.is_some() {
            s.billing.ui.menu = None;
            true
        } else if s.billing.ui.dialog.is_some() {
            s.billing.ui.dialog = None;
            s.billing.ui.boxes.map.retain(|k, _| !k.starts_with("dlg."));
            true
        } else if s.ctx.is_some() {
            s.ctx = None;
            true
        } else if s.tab == crate::app::Tab::Contacts && !s.picked_contacts.is_empty() {
            // Esc lets the contacts picked go (D-161).
            s.picked_contacts.clear();
            true
        } else if s.calendar.is_some() {
            s.calendar = None;
            true
        } else if s.wheel.is_some() {
            self.toggle_wheel(cx);
            return true;
        } else if s.confirm.is_some() {
            s.confirm = None;
            true
        } else if s.pin_setup.as_ref().is_some_and(|p| !p.busy) {
            s.pin_setup = None;
            true
        } else if s.folder.is_some() || s.folder_menu.is_some() {
            s.folder = None;
            s.folder_menu = None;
            true
        } else if s.security.dialog.is_some() || s.security.menu.is_some() {
            s.security.dialog = None;
            s.security.menu = None;
            true
        } else if s.picked_move || s.pref_menu.is_some() || s.columns_menu.is_some() {
            s.picked_move = false;
            s.pref_menu = None;
            s.columns_menu = None;
            true
        } else if s.contacts_ui.menu.is_some() {
            s.contacts_ui.menu = None;
            true
        } else if s.customize {
            s.customize = false;
            true
        } else if let Some(o) = s.org.as_mut() {
            o.ui.close_top()
        } else {
            false
        };
        if closed {
            cx.notify();
        }
        closed
    }
}
