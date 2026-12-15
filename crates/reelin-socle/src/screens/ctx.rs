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
    Entry(EntryId),
    Space(SpaceId),
    Contact(ContactId),
    Member(MemberId),
    /// The list (table or cards) outside any item (mockup 35).
    ListVoid,
    /// The sidebar outside any folder (mockup 35b).
    SidebarVoid,
    /// The contacts (table or cards) outside any contact (26/11/2026, as mockup 35).
    ContactsVoid,
    /// The contacts' sidebar outside any folder.
    ContactsSidebar,
    /// The password box of the panel on the right (mockup 37o).
    PasswordField(EntryId),
    /// The sidebar's Trash (mockup 47e).
    Trash,
    /// A card of the calendar: an event or a task.
    Work(Option<cleis_core::EventId>, Option<cleis_core::TaskId>),
    /// A day of the calendar, beside its cards: new event, new task that day.
    Day(i64),
    /// The Library: a page (or a section, or the sidebar outside any page) (D-145).
    Lib(Option<cleis_core::PageId>, Option<SpaceId>),
    /// A block of a Library page (its handle); the block is `library.block_menu`.
    Block(cleis_core::PageId),
    /// The Library's Trash (D-154): open it, empty it.
    LibTrash,
    /// The contacts' Trash (D-161, as the Vault's).
    ContactTrash,
    /// The calendar's sidebar outside any row (mockup 66d): what can be added.
    CalSidebar,
    /// My calendar's row (mockup 66d).
    CalMine,
    /// Mockup 74f: an account's calendar or a person's in the Calendar sidebar
    /// (`AgendaUi::ctx_cal`): its colour.
    CalOutside,
    /// A Library table (mockups 68c to 68e): what was aimed at is `library.table.ctx`.
    Table(cleis_core::PageId, super::lib_table::TableAt),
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
    /// The Library's templates under "New page" (D-146).
    NewPage,
    /// A block turned into another kind.
    TurnInto,
    /// A block's colour.
    Tone,
    /// A folder's or a page's protection (D-138, D-157).
    Protection,
    /// The calendar's sidebar: Connect an account ▸ (mockup 66d).
    Connect,
    /// A card of the calendar: Calendar ▸, the calendars it can move to (mockup 66c).
    MoveCal,
    /// A table's value: Sort by ▸ (mockup 68d).
    TableSort,
    /// A table's value: Insert a row ▸ above, below.
    TableInsert,
    /// Mockup 76a: the page menu's Upload ▸ (files, a folder).
    Upload,
    /// Mockup 76a: the page menu's Export ▸ (PDF, Markdown).
    Export,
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

    /// A row of its own height (`h`): a heading, a row of icons, a segmented choice.
    pub(crate) fn tall(&mut self, el: impl IntoElement, h: f32) {
        let m = std::mem::replace(&mut self.menu, div());
        self.menu = m.child(el);
        self.y += h;
    }

    /// The name of a group of rows (mockup 76a), `right` at its end.
    pub(crate) fn head(&mut self, text: &str, right: Option<AnyElement>) {
        let t = self.t;
        let el = div()
            .h(px(HEAD))
            .px(px(8.))
            .flex()
            .items_end()
            .pb(px(2.))
            .text_size(TEXT_XS)
            .font_weight(W_MEDIUM)
            .text_color(t.text_faint)
            .child(div().flex_1().child(crate::i18n::tr_owned(text)))
            .children(right);
        self.tall(el, HEAD);
    }
}

/// A group's name in a menu (mockup 76a).
const HEAD: f32 = 24.;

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

/// What an icon of the reduced page menu does.
type IconAct = dyn Fn(&mut CleisApp, &mut Window, &mut Context<CleisApp>);

/// `parent` where a binding of that name hides it.
fn sub_row(
    id: &str,
    t: &Tokens,
    icon_name: &str,
    label: &'static str,
    sub: Sub,
    open: bool,
    cx: &mut Context<CleisApp>,
) -> AnyElement {
    parent(id, t, icon_name, label, sub, open, cx)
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

/// A row of a submenu: runs `f` then closes the menu; hovering it keeps the submenu open
/// (29/11/2026: `act` would close it, the pointer could not reach the templates).
pub(crate) fn sub_act(
    el: Stateful<Div>,
    cx: &mut Context<CleisApp>,
    f: impl Fn(&mut CleisApp, &mut Window, &mut Context<CleisApp>) + 'static,
) -> AnyElement {
    el.on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
        this.close_ctx(cx);
        f(this, window, cx);
    }))
    .test_support()
    .into_any_element()
}

/// A row that switches something on or off and leaves the menu open (charter 6: a check
/// changed in a menu leaves it open).
fn toggle(
    el: Stateful<Div>,
    cx: &mut Context<CleisApp>,
    f: impl Fn(&mut CleisApp, &mut Window, &mut Context<CleisApp>) + 'static,
) -> AnyElement {
    plain(el, cx)
        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
            f(this, window, cx);
            cx.notify();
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

/// Whether a floating menu other than a right-click one is open (audit U-2).
/// Right-click on a calendar card: open, done, private, delete.
fn work_menu(
    s: &Session,
    event: Option<cleis_core::EventId>,
    task: Option<cleis_core::TaskId>,
    sub: Option<Sub>,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> Option<Built> {
    let mut r = Rows::new(t);
    if let Some(id) = event {
        let e = s.agenda.events.iter().find(|e| e.id == id)?;
        r.row(act(
            item("cx-work-open", t, "pen", tr("Edit"), None, false),
            cx,
            move |this, window, cx| this.edit_event(id, window, cx),
        ));
        // Private: kept out of my calendar as others see it (personal events only).
        if !super::agenda_org::is_calendar(&s.agenda, e.space) {
            r.row(act(
                item(
                    "cx-work-private",
                    t,
                    "lock",
                    if e.private {
                        tr("Not private")
                    } else {
                        tr("Private")
                    },
                    None,
                    false,
                ),
                cx,
                move |this, _, cx| this.toggle_private(id, cx),
            ));
        }
    }
    if let Some(id) = task {
        let k = s.agenda.tasks.iter().find(|k| k.id == id)?;
        r.row(act(
            item("cx-work-open", t, "pen", tr("Edit"), None, false),
            cx,
            move |this, window, cx| this.edit_task(id, window, cx),
        ));
        r.row(act(
            item(
                "cx-work-done",
                t,
                "check",
                if k.done.is_some() {
                    tr("Mark as not done")
                } else {
                    tr("Mark as done")
                },
                None,
                false,
            ),
            cx,
            move |this, _, cx| this.toggle_task(id, cx),
        ));
    }
    // A copy beside it, the same day (D-161, as the other tabs' Duplicate).
    r.row(act(
        item(
            "cx-work-duplicate",
            t,
            "copy",
            tr("Duplicate"),
            Some(&*keys_of(s, "duplicate")),
            false,
        ),
        cx,
        move |this, _, cx| this.duplicate_work(event, task, cx),
    ));
    // Mockup 66c: Calendar ▸ the calendars Cleis can write to.
    let targets = super::agenda::move_targets(s, t, event.is_some());
    let movable = super::agenda_org::may_delete_work(s, event, task)
        && event
            .and_then(|id| s.agenda.events.iter().find(|e| e.id == id))
            .is_none_or(|e| super::outside::cal_of(s, e).is_none_or(|c| c.writable()));
    let subm = if movable && targets.len() > 1 {
        r.sep();
        r.sub_y = r.y;
        r.row(parent(
            "cx-work-cal",
            t,
            "calendar",
            "Calendar",
            Sub::MoveCal,
            sub == Some(Sub::MoveCal),
            cx,
        ));
        (sub == Some(Sub::MoveCal)).then(|| {
            let now = super::agenda::target_of(s, event, task);
            let mut m = menu_box(t).w(px(300.));
            let head = |m: Div, label: String| {
                m.child(
                    div()
                        .px(px(10.))
                        .py(px(4.))
                        .text_size(TEXT_XS)
                        .text_color(t.text_faint)
                        .child(label),
                )
            };
            m = head(m, tr("Move to").to_owned());
            let mut account: Option<String> = None;
            for (target, label, account_of, dot) in targets {
                if account_of != account {
                    m = m.child(div().h(px(1.)).my(px(4.)).bg(t.line));
                    if let Some(a) = &account_of {
                        m = head(m, a.clone());
                    }
                    account = account_of;
                }
                let on = now.as_ref() == Some(&target);
                let id = format!("cx-cal-to-{}", target.key());
                let el = check_item(id, t, "", on)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .when_some(dot, |d, c| d.child(crate::ui::colour_mark(c)))
                            .child(label),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.close_ctx(cx);
                        this.move_work_to(event, task, target.clone(), cx);
                    }))
                    .test_support();
                m = m.child(el);
            }
            (r.sub_y, m)
        })
    } else {
        None
    };
    if !super::agenda_org::may_delete_work(s, event, task) {
        return Some((r.menu, subm));
    }
    r.sep();
    r.row(act(
        item(
            "cx-work-delete",
            t,
            "trash",
            tr("Delete"),
            Some(&*keys_of(s, "trash")),
            true,
        ),
        cx,
        move |this, _, cx| this.delete_work(event, task, cx),
    ));
    Some((r.menu, subm))
}

/// The Library's menu (D-145, D-146; mockup Lib-Context): New page ▸ templates, New folder,
/// favourite, icon, rename, duplicate, template, trash.
fn lib_menu(
    s: &Session,
    page: Option<cleis_core::PageId>,
    space: Option<SpaceId>,
    sub: Option<Sub>,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> Option<Built> {
    use cleis_core::library::NodeKind;
    use cleis_core::templates::Template;
    let ui = &s.library;
    let node = page.and_then(|p| ui.nodes.get(&p));
    let space = space
        .or_else(|| node.map(|n| n.space))
        .or_else(|| super::library::sections(s).first().map(|x| x.0))?;
    // New pages go in the page right-clicked (beside it when it is a row of a table).
    let parent = page;
    // Mockup 76a: extended (groups with their name, option A) or reduced (a row of icons,
    // option B), switched by the small button at the top right, the last one kept.
    let compact = s.prefs.library.menu_compact;
    let switch_btn = |cx: &mut Context<CleisApp>| {
        // The icon of Full width (user's request, 13/12): shrink while extended, expand while
        // reduced; it plays its own scale as it changes.
        crate::ui::width_button("cx-lib-compact", t, !compact)
            .size(px(22.))
            .tooltip(tip(if compact {
                "Extended menu"
            } else {
                "Reduced menu"
            }))
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                cx.stop_propagation();
                this.update_prefs(|p| p.library.menu_compact = !p.library.menu_compact, cx);
                this.ctx_sub(None, cx);
            }))
            .test_support()
            .into_any_element()
    };
    let in_media = node.is_some_and(|n| n.meta.media);
    let is_file = node.is_some_and(|n| n.meta.kind == NodeKind::File);
    let is_page = node.is_some_and(|n| n.meta.kind == NodeKind::Page);
    let mut r = Rows::new(t);
    let mut prot_y = None;
    let mut move_y = None;
    let mut upload_y = None;
    let mut export_y = None;
    let fav = page.is_some_and(|p| s.prefs.library.favorites.contains(&p.to_string()));
    // Option B: the frequent actions of the page in a row of icons, their names in tooltips.
    if compact {
        let mut row = div()
            .flex()
            .items_center()
            .gap(px(2.))
            .px(px(2.))
            .h(px(38.));
        if let (Some(p), Some(n)) = (page, node) {
            let dup = keys_of(s, "duplicate");
            let del = keys_of(s, "trash");
            let mut add = |id: &'static str,
                           ico: &'static str,
                           name: String,
                           f: Box<IconAct>,
                           cx: &mut Context<CleisApp>| {
                row = std::mem::replace(&mut row, div()).child(
                    div()
                        .id(id)
                        .flex_1()
                        .h(px(32.))
                        .rounded(RADIUS_SM)
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(|d| d.bg(t.surface_hover))
                        .tooltip(crate::ui::tip(name))
                        .child(icon(ico, 15., t.text))
                        .on_hover(cx.listener(|this, on: &bool, _, cx| {
                            if *on {
                                this.ctx_sub_later(cx);
                            }
                        }))
                        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                            this.close_ctx(cx);
                            f(this, window, cx);
                        }))
                        .test_support(),
                );
            };
            let with = |name: &'static str, k: &str| -> String {
                if k.is_empty() {
                    tr(name).to_owned()
                } else {
                    format!("{} · {k}", tr(name))
                }
            };
            add(
                "cx-lib-fav",
                if fav { "starFill" } else { "star" },
                tr(if fav {
                    "Remove from favorites"
                } else {
                    "Add to favorites"
                })
                .to_owned(),
                Box::new(move |this, _, cx| this.toggle_favorite(p, cx)),
                cx,
            );
            add(
                "cx-lib-icon",
                "smile",
                tr("Change icon…").to_owned(),
                Box::new(move |this, window, cx| {
                    this.open_icon_picker(super::library::IconFor::Page(p), window, cx)
                }),
                cx,
            );
            add(
                "cx-lib-rename",
                "pen",
                with("Rename", "F2"),
                Box::new(move |this, window, cx| this.start_rename(p, window, cx)),
                cx,
            );
            if !is_file {
                add(
                    "cx-lib-duplicate",
                    "copy",
                    with("Duplicate", &dup),
                    Box::new(move |this, window, cx| this.duplicate_page(p, window, cx)),
                    cx,
                );
            }
            if n.meta.kind == NodeKind::Page {
                add(
                    "cx-lib-history",
                    "clock",
                    tr("Version history…").to_owned(),
                    Box::new(move |this, _, cx| this.open_history(p, cx)),
                    cx,
                );
            }
            add(
                "cx-lib-trash",
                "trash",
                with("Move to trash", &del),
                Box::new(move |this, _, cx| this.trash_page(p, cx)),
                cx,
            );
        } else {
            row = row.child(div().flex_1());
        }
        r.tall(row.child(switch_btn(cx)), 38.);
        r.sep();
    } else {
        r.head("Add in this page", Some(switch_btn(cx)));
    }
    // Add in this page: New ▸ (pages, a collection, a media folder, a table, templates),
    // Upload ▸, Import from Notion.
    r.sub_y = r.y;
    r.row(parent_row(
        "cx-lib-new-page",
        t,
        "plus",
        "New",
        Sub::NewPage,
        sub == Some(Sub::NewPage),
        cx,
        move |this, window, cx| this.create_blank_page(space, parent, window, cx),
    ));
    if !is_file {
        upload_y = Some(r.y);
        r.row(sub_row(
            "cx-lib-upload-sub",
            t,
            "upload",
            "Upload",
            Sub::Upload,
            sub == Some(Sub::Upload),
            cx,
        ));
    }
    r.row(act(
        item(
            "cx-lib-notion",
            t,
            "upload",
            tr("Import from Notion…"),
            None,
            false,
        ),
        cx,
        move |this, _, cx| this.import_notion_prompt(space, parent, cx),
    ));
    if let (Some(p), Some(n)) = (page, node) {
        // A file: open it, with its app, save a copy (D-157).
        if is_file {
            let model = n.meta.file.as_ref().is_some_and(|f| {
                cleis_core::library::FileType::of(&f.ext) == cleis_core::library::FileType::Model
            });
            r.sep();
            r.row(act(
                item("cx-file-open", t, "expand", tr("Open"), None, false),
                cx,
                move |this, _, cx| this.open_file(p, cx),
            ));
            r.row(act(
                item(
                    "cx-file-system",
                    t,
                    "external",
                    if model {
                        tr("Open in Obview 3D")
                    } else {
                        tr("Open with…")
                    },
                    None,
                    false,
                ),
                cx,
                move |this, _, cx| this.open_with_system(p, model, cx),
            ));
            r.row(act(
                item(
                    "cx-file-save",
                    t,
                    "download",
                    tr("Save a copy…"),
                    None,
                    false,
                ),
                cx,
                move |this, _, cx| this.save_file_copy(p, cx),
            ));
        }
        let movable = !n.meta.template && n.meta.trashed.is_none();
        let protectable = matches!(n.meta.kind, NodeKind::Folder | NodeKind::Page);
        let templatable = is_page && !n.meta.template;
        r.sep();
        if !compact {
            // This page.
            r.head("This page", None);
            r.row(act(
                item("cx-lib-rename", t, "pen", tr("Rename"), Some("F2"), false),
                cx,
                move |this, window, cx| this.start_rename(p, window, cx),
            ));
            r.row(act(
                item("cx-lib-icon", t, "smile", tr("Icon…"), None, false),
                cx,
                move |this, window, cx| {
                    this.open_icon_picker(super::library::IconFor::Page(p), window, cx)
                },
            ));
            r.row(toggle(
                toggle_item("cx-lib-fav", t, "Favorite", fav),
                cx,
                move |this, _, cx| this.toggle_favorite(p, cx),
            ));
            if !is_file {
                r.row(act(
                    item(
                        "cx-lib-duplicate",
                        t,
                        "copy",
                        tr("Duplicate"),
                        Some(&*keys_of(s, "duplicate")),
                        false,
                    ),
                    cx,
                    move |this, window, cx| this.duplicate_page(p, window, cx),
                ));
            }
        }
        if movable {
            move_y = Some(r.y);
            r.row(sub_row(
                "cx-lib-move",
                t,
                "folder",
                "Move to",
                Sub::Move,
                sub == Some(Sub::Move),
                cx,
            ));
        }
        if templatable {
            r.row(act(
                item(
                    "cx-lib-template",
                    t,
                    "file",
                    tr("Save as template"),
                    None,
                    false,
                ),
                cx,
                move |this, _, cx| this.save_as_template(p, cx),
            ));
        }
        if compact {
            if protectable {
                prot_y = Some(r.y);
                r.row(sub_row(
                    "cx-lib-protection",
                    t,
                    "lock",
                    "Protection",
                    Sub::Protection,
                    sub == Some(Sub::Protection),
                    cx,
                ));
            }
            if is_page {
                export_y = Some(r.y);
                r.row(sub_row(
                    "cx-lib-export-sub",
                    t,
                    "download",
                    "Export",
                    Sub::Export,
                    sub == Some(Sub::Export),
                    cx,
                ));
            }
        }
        // Display: Full width, Text size (mockup 75c).
        if is_page {
            r.sep();
            if !compact {
                r.head("Display", None);
            }
            let wide = n.meta.wide;
            // 01/12/2026: a box to tick, the menu stays open (charter 6, a check changed in a
            // menu leaves it open).
            r.row(toggle(
                toggle_item("cx-lib-wide", t, "Full width", wide),
                cx,
                move |this, _, cx| {
                    this.lib_change(p, |d| d.set_wide(!wide), cx);
                },
            ));
            let now = match n.meta.text_size.as_deref() {
                Some("s") => 0,
                Some("l") => 2,
                _ => 1,
            };
            // 14/12/2026 (user's remark): the same choice, smaller, on the line of its name.
            let opts: Vec<AnyElement> = [
                ("s", "Small", 0usize),
                ("m", "Normal", 1),
                ("l", "Large", 2),
            ]
            .into_iter()
            .map(|(k, name, i)| {
                crate::ui::seg_option(SharedString::from(format!("cx-lib-size-{k}")), t, i == now)
                    .h(px(18.))
                    .px(px(6.))
                    .justify_center()
                    .text_size(match k {
                        "s" => px(10.),
                        "l" => px(12.5),
                        _ => px(11.),
                    })
                    .child(tr(name))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        let v = match k {
                            "s" => Some("s"),
                            "l" => Some("l"),
                            _ => None,
                        };
                        this.lib_change(p, |d| d.set_text_size(v), cx);
                        cx.notify();
                    }))
                    .test_support()
                    .into_any_element()
            })
            .collect();
            r.row(plain(
                div()
                    .id("cx-lib-size-head")
                    .h(px(ROW))
                    .px(px(8.))
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .text_color(t.text)
                    .child(icon("textSize", 14., t.text_muted))
                    // The name gives way (truncated) so that the choice stays in the menu.
                    .child(div().flex_1().min_w_0().truncate().child(tr("Text size")))
                    .child(div().flex_none().flex().child(crate::ui::slide_seg(
                        "cx-lib-size",
                        t,
                        now,
                        opts,
                    ))),
                cx,
            ));
        }
        if !compact {
            // Keep and share.
            r.sep();
            r.head("Keep and share", None);
            if is_page {
                export_y = Some(r.y);
                r.row(sub_row(
                    "cx-lib-export-sub",
                    t,
                    "download",
                    "Export",
                    Sub::Export,
                    sub == Some(Sub::Export),
                    cx,
                ));
                r.row(act(
                    item(
                        "cx-lib-history",
                        t,
                        "clock",
                        tr("Version history…"),
                        None,
                        false,
                    ),
                    cx,
                    move |this, _, cx| this.open_history(p, cx),
                ));
            }
            if protectable {
                prot_y = Some(r.y);
                r.row(sub_row(
                    "cx-lib-protection",
                    t,
                    "lock",
                    "Protection",
                    Sub::Protection,
                    sub == Some(Sub::Protection),
                    cx,
                ));
            }
            r.sep();
            r.row(act(
                item(
                    "cx-lib-trash",
                    t,
                    "trash",
                    tr("Move to trash"),
                    Some(&*keys_of(s, "trash")),
                    true,
                ),
                cx,
                move |this, _, cx| this.trash_page(p, cx),
            ));
        }
    }
    // The menu changes between extended and reduced: it fades into its new form.
    r.menu = div().child(crate::ui::fade_in(
        if compact {
            "cx-lib-menu-b"
        } else {
            "cx-lib-menu-a"
        },
        std::mem::replace(&mut r.menu, div()),
    ));
    if sub == Some(Sub::Upload)
        && let Some(y) = upload_y
    {
        let on_page = node
            .filter(|n| n.meta.kind == NodeKind::Page)
            .and(page)
            .map(|p| (p, None));
        let mut m = Rows::new(t);
        {
            let on_page = on_page.clone();
            m.row(sub_act(
                item("cx-lib-upload", t, "upload", tr("Files…"), None, false),
                cx,
                move |this, _, cx| {
                    this.upload_prompt(
                        super::lib_files::UploadTo {
                            space,
                            parent,
                            blocks: on_page.clone(),
                        },
                        cx,
                    )
                },
            ));
        }
        m.row(sub_act(
            item(
                "cx-lib-upload-folder",
                t,
                "folder",
                tr("A folder…"),
                None,
                false,
            ),
            cx,
            move |this, _, cx| {
                this.upload_prompt_for(
                    super::lib_files::UploadTo {
                        space,
                        parent,
                        blocks: on_page.clone(),
                    },
                    true,
                    cx,
                )
            },
        ));
        return Some((r.menu, Some((y, m.menu))));
    }
    if sub == Some(Sub::Export)
        && let (Some(p), Some(y)) = (page, export_y)
    {
        let mut m = Rows::new(t);
        m.row(sub_act(
            item("cx-lib-pdf", t, "file", tr("PDF…"), None, false),
            cx,
            move |this, _, cx| this.export_pdf(p, cx),
        ));
        m.row(sub_act(
            item("cx-lib-export", t, "download", tr("Markdown…"), None, false),
            cx,
            move |this, _, cx| this.export_markdown(p, cx),
        ));
        return Some((r.menu, Some((y, m.menu))));
    }
    if sub == Some(Sub::Move)
        && let (Some(p), Some(n), Some(y)) = (page, node, move_y)
    {
        // The places: the top of the space, then every folder or page in tree order (not the
        // page itself, what is under it, a table or a template).
        let mut m = Rows::new(t);
        let here = n.meta.parent;
        m.row(sub_act(
            check_item("cx-lib-move-top".to_owned(), t, "Top level", here.is_none()),
            cx,
            move |this, _, cx| this.move_page_into(p, None, cx),
        ));
        let mut places = vec![];
        fn walk(
            ui: &super::library::LibraryUi,
            space: cleis_core::SpaceId,
            parent: Option<cleis_core::PageId>,
            depth: usize,
            skip: cleis_core::PageId,
            out: &mut Vec<(cleis_core::PageId, usize)>,
        ) {
            for c in super::library::children(ui, space, parent) {
                let Some(n) = ui.nodes.get(&c) else { continue };
                if c == skip
                    || n.meta.template
                    || n.meta.trashed.is_some()
                    || n.meta.file.is_some()
                    || n.meta.kind == NodeKind::Table
                {
                    continue;
                }
                out.push((c, depth));
                walk(ui, space, Some(c), depth + 1, skip, out);
            }
        }
        walk(ui, n.space, None, 0, p, &mut places);
        if !places.is_empty() {
            m.sep();
        }
        for (to, depth) in places.into_iter().take(40) {
            let Some(tn) = ui.nodes.get(&to) else {
                continue;
            };
            let title = if tn.meta.title.is_empty() {
                tr("Untitled").to_owned()
            } else {
                tn.meta.title.clone()
            };
            let ico = tn.meta.icon.clone();
            let kind = tn.meta.kind;
            m.row(sub_act(
                menu_item(
                    SharedString::from(format!("cx-lib-move-{to}")),
                    t,
                    None,
                    title,
                    false,
                )
                .when(here == Some(to), |d| d.text_color(t.text_muted))
                .relative()
                .pl(px(32. + 14. * depth as f32))
                .child(
                    div()
                        .absolute()
                        .left(px(8. + 14. * depth as f32))
                        .child(super::library::page_icon(t, ico.as_deref(), kind, 14.)),
                ),
                cx,
                move |this, _, cx| this.move_page_into(p, Some(to), cx),
            ));
        }
        return Some((r.menu, Some((y, m.menu))));
    }
    if sub == Some(Sub::Protection)
        && let (Some(p), Some(y)) = (page, prot_y)
    {
        let own = node.and_then(|n| n.meta.protection);
        let mut m = Rows::new(t);
        for (key, label, value) in [
            (
                "readable",
                "Readable",
                Some(cleis_core::library::Protection::Readable),
            ),
            (
                "encrypted",
                "Encrypted",
                Some(cleis_core::library::Protection::Encrypted),
            ),
            ("above", "As above", None),
        ] {
            let tipped = match value {
                Some(cleis_core::library::Protection::Readable) => {
                    "Ordinary files on the organization's server: open them without Cleis"
                }
                Some(cleis_core::library::Protection::Encrypted) => {
                    "Read only by the members with access (contracts, pay slips, papers)"
                }
                None => "The protection of the folder above",
            };
            m.row(sub_act(
                check_item(format!("cx-prot-{key}"), t, label, own == value)
                    .tooltip(crate::ui::tip(tr(tipped))),
                cx,
                move |this, _, cx| this.set_protection(p, value, cx),
            ));
        }
        return Some((r.menu, Some((y, m.menu))));
    }
    let subm = (sub == Some(Sub::NewPage)).then(|| {
        let mut m = Rows::new(t);
        for tpl in Template::ALL {
            let label = crate::i18n::tr_dynamic(tpl.name());
            m.row(sub_act(
                menu_item(
                    SharedString::from(format!("cx-lib-tpl-{}", tpl.key())),
                    t,
                    None,
                    label,
                    false,
                )
                .child(div())
                .map(|d| {
                    let ico = tpl.icon();
                    d.child(
                        div()
                            .absolute()
                            .left(px(8.))
                            .child(super::library::page_icon(t, Some(ico), NodeKind::Page, 14.)),
                    )
                    .pl(px(32.))
                    .relative()
                }),
                cx,
                move |this, window, cx| {
                    if tpl == Template::Blank {
                        this.create_blank_page(space, parent, window, cx)
                    } else {
                        this.create_from_template(space, parent, tpl, window, cx)
                    }
                },
            ));
            if tpl == Template::Blank {
                m.sep();
                // Mockup 76a: what can be made here, then the templates.
                if !in_media {
                    m.row(sub_act(
                        item(
                            "cx-lib-new-folder",
                            t,
                            "folder",
                            tr("Collection"),
                            None,
                            false,
                        ),
                        cx,
                        move |this, window, cx| this.new_folder(space, parent, window, cx),
                    ));
                }
                m.row(sub_act(
                    item(
                        "cx-lib-new-media",
                        t,
                        "database",
                        if in_media {
                            tr("Folder")
                        } else {
                            tr("Media folder")
                        },
                        None,
                        false,
                    ),
                    cx,
                    move |this, window, cx| this.new_media_folder(space, parent, window, cx),
                ));
                if !in_media {
                    m.row(sub_act(
                        item(
                            "cx-lib-new-table",
                            t,
                            "table",
                            tr("Advanced table"),
                            None,
                            false,
                        ),
                        cx,
                        move |this, window, cx| {
                            this.create_from_template(space, parent, Template::Table, window, cx)
                        },
                    ));
                }
                m.sep();
            }
        }
        for (id, n) in ui
            .nodes
            .iter()
            .filter(|(_, n)| n.meta.template && n.meta.trashed.is_none())
            .take(8)
        {
            let id = *id;
            let _ = n;
            m.row(sub_act(
                item(
                    SharedString::from(format!("cx-lib-own-{id}")),
                    t,
                    "file",
                    super::library::title_of(ui, id),
                    None,
                    false,
                ),
                cx,
                move |this, window, cx| {
                    // A template of the team: copied at once (D-154).
                    this.open_new_page(space, parent, Template::Blank, window, cx);
                    this.pick_template(Template::Blank, Some(id), cx);
                    this.create_new_page(window, cx);
                },
            ));
        }
        m.sep();
        m.row(sub_act(
            item(
                "cx-lib-manage",
                t,
                "gear",
                tr("Manage templates…"),
                None,
                false,
            ),
            cx,
            |this, _, cx| this.lib_mode(super::library::LibMode::Templates, cx),
        ));
        (r.sub_y, m.menu)
    });
    Some((r.menu, subm))
}

/// A row that opens a submenu on hover and does `f` when clicked ("New page" makes a blank page).
#[allow(clippy::too_many_arguments)]
pub(crate) fn parent_row(
    id: &str,
    t: &Tokens,
    icon_name: &str,
    label: &'static str,
    sub: Sub,
    open: bool,
    cx: &mut Context<CleisApp>,
    f: impl Fn(&mut CleisApp, &mut Window, &mut Context<CleisApp>) + 'static,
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
    .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
        this.close_ctx(cx);
        f(this, window, cx);
    }))
    .test_support()
    .into_any_element()
}

/// A block's menu (its handle in the margin).
fn act_row(
    id: &'static str,
    ico: &'static str,
    label: &'static str,
    a: super::page_blocks::GridAct,
    page: cleis_core::PageId,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> AnyElement {
    act(
        item(
            id,
            t,
            ico,
            tr(label),
            None,
            a == super::page_blocks::GridAct::DelTable,
        ),
        cx,
        move |this, window, cx| this.grid_action(page, a, window, cx),
    )
}

fn block_menu(
    s: &Session,
    page: cleis_core::PageId,
    sub: Option<Sub>,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> Option<Built> {
    use cleis_core::library::BlockKind;
    let bid = s.library.block_menu.clone()?;
    let n = s.library.nodes.get(&page)?;
    let b = n.doc.block(&bid)?;
    if let Some((g, _, _)) = super::page_blocks::grid_pos(&n.blocks, &bid) {
        use super::page_blocks::GridAct;
        let mut r = Rows::new(t);
        for (id, ico, label, act) in [
            (
                "cx-grid-row-above",
                "plus",
                "Insert a row above",
                GridAct::RowAbove,
            ),
            (
                "cx-grid-row-below",
                "plus",
                "Insert a row below",
                GridAct::RowBelow,
            ),
            (
                "cx-grid-col-left",
                "plus",
                "Insert a column left",
                GridAct::ColLeft,
            ),
            (
                "cx-grid-col-right",
                "plus",
                "Insert a column right",
                GridAct::ColRight,
            ),
        ] {
            r.row(act_row(id, ico, label, act, page, t, cx));
        }
        r.row(toggle(
            toggle_item("cx-grid-header", t, "Header row", g.checked),
            cx,
            move |this, window, cx| this.grid_action(page, GridAct::Header, window, cx),
        ));
        r.sep();
        for (id, ico, label, act) in [
            (
                "cx-grid-del-row",
                "minus",
                "Delete the row",
                GridAct::DelRow,
            ),
            (
                "cx-grid-del-col",
                "minus",
                "Delete the column",
                GridAct::DelCol,
            ),
            (
                "cx-grid-del",
                "trash",
                "Delete the table",
                GridAct::DelTable,
            ),
        ] {
            r.row(act_row(id, ico, label, act, page, t, cx));
        }
        return Some((r.menu, None));
    }
    let mut r = Rows::new(t);
    let mut turn_y = r.y;
    if b.kind.has_text() {
        turn_y = r.y;
        r.row(parent(
            "cx-blk-turn",
            t,
            "refresh",
            "Turn into",
            Sub::TurnInto,
            sub == Some(Sub::TurnInto),
            cx,
        ));
    }
    // 13/12/2026 (user's request): a colour for the blocks with a background (a callout,
    // code), its tint; text takes its colours from the text bar.
    let tone_y = r.y;
    if matches!(b.kind, BlockKind::Callout | BlockKind::Code) {
        r.row(parent(
            "cx-blk-tone",
            t,
            "palette",
            "Colour",
            Sub::Tone,
            sub == Some(Sub::Tone),
            cx,
        ));
    }
    if b.kind == BlockKind::Task && cleis_core::library::task_target(&b).is_none() {
        r.row(act(
            item(
                "cx-blk-task",
                t,
                "calendar",
                tr("Add to the calendar"),
                None,
                false,
            ),
            cx,
            move |this, window, cx| this.block_to_task(page, window, cx),
        ));
    }
    // D-171: a page linked: one line or its preview; a synced copy: its original, unsynced;
    // a bookmark: opened, read again.
    if b.kind == BlockKind::Link
        && let Some(cleis_core::library::Target::Page(_)) = b
            .target
            .as_deref()
            .and_then(cleis_core::library::Target::parse)
    {
        let preview = b.view.as_deref() == Some("preview");
        let bid2 = bid.clone();
        r.row(act(
            item(
                "cx-blk-link-view",
                t,
                if preview { "list" } else { "file" },
                if preview {
                    tr("Show as a line")
                } else {
                    tr("Show its preview")
                },
                None,
                false,
            ),
            cx,
            move |this, _, cx| this.link_view(page, &bid2, !preview, cx),
        ));
        r.sep();
    }
    if b.kind == BlockKind::Synced
        && let Some((src, _)) = b
            .target
            .as_deref()
            .and_then(super::lib_blocks::synced_source)
    {
        let bid2 = bid.clone();
        r.row(act(
            item(
                "cx-blk-sync-open",
                t,
                "expand",
                tr("Go to the original"),
                None,
                false,
            ),
            cx,
            move |this, window, cx| this.open_page(src, window, cx),
        ));
        r.row(act(
            item("cx-blk-unsync", t, "copy", tr("Unsync"), None, false),
            cx,
            move |this, _, cx| this.unsync_block(page, &bid2, cx),
        ));
        r.sep();
    }
    if b.kind == BlockKind::Bookmark
        && let Some(url) = b.target.clone()
    {
        let bid2 = bid.clone();
        r.row(act(
            item("cx-blk-bm-open", t, "external", tr("Open"), None, false),
            cx,
            move |this, _, cx| {
                if !this.demo && !cfg!(test) {
                    cx.open_url(&url);
                }
            },
        ));
        r.row(act(
            item(
                "cx-blk-bm-read",
                t,
                "refresh",
                tr("Read the page again"),
                None,
                false,
            ),
            cx,
            move |this, _, cx| this.read_bookmark(page, &bid2, cx),
        ));
        // Mockup 64i: Show as a card, text or the plain link.
        let look = super::lib_blocks::bookmark_look(&b);
        r.row(
            div()
                .px(px(10.))
                .pt(px(4.))
                .text_size(TEXT_XS)
                .text_color(t.text_faint)
                .child(tr("Show as")),
        );
        for (l, label) in [("card", "Card"), ("text", "Text"), ("plain", "Plain link")] {
            let bid3 = bid.clone();
            r.row(act(
                check_item(format!("cx-blk-bm-{l}"), t, label, look == l),
                cx,
                move |this, _, cx| this.bookmark_show(page, &bid3, l, cx),
            ));
        }
        r.sep();
    }
    // A file shown in the page (D-157): open it, one line or its preview, a copy.
    if b.kind == BlockKind::File
        && let Some(cleis_core::library::Target::Page(f)) = b
            .target
            .as_deref()
            .and_then(cleis_core::library::Target::parse)
    {
        let shown = super::lib_files::file_show_of(b.view.as_deref());
        r.row(act(
            item("cx-blk-file-open", t, "expand", tr("Open"), None, false),
            cx,
            move |this, _, cx| this.open_file(f, cx),
        ));
        // Mockup 64j: Show as a card, a thumbnail or the preview.
        r.row(
            div()
                .px(px(10.))
                .pt(px(4.))
                .text_size(TEXT_XS)
                .text_color(t.text_faint)
                .child(tr("Show as")),
        );
        for (show, label) in [
            ("card", "Card"),
            ("thumb", "Thumbnail"),
            ("preview", "Preview"),
        ] {
            let bid2 = bid.clone();
            r.row(act(
                check_item(format!("cx-blk-file-{show}"), t, label, shown == show),
                cx,
                move |this, _, cx| this.file_block_show(page, &bid2, show, cx),
            ));
        }
        r.row(act(
            item(
                "cx-blk-file-save",
                t,
                "download",
                tr("Save a copy…"),
                None,
                false,
            ),
            cx,
            move |this, _, cx| this.save_file_copy(f, cx),
        ));
        r.sep();
    }
    // A folder shown in the page (D-159): open it, tiles or lines, files of the computer.
    if b.kind == BlockKind::Folder
        && let Some(cleis_core::library::Target::Page(f)) = b
            .target
            .as_deref()
            .and_then(cleis_core::library::Target::parse)
    {
        let (tiles, space) = s
            .library
            .nodes
            .get(&f)
            .map_or((true, None), |n| (!n.meta.as_list, Some(n.space)));
        r.row(act(
            item("cx-blk-folder-open", t, "expand", tr("Open"), None, false),
            cx,
            move |this, window, cx| this.open_page(f, window, cx),
        ));
        let line = b.view.as_deref() == Some("link");
        let bid3 = bid.clone();
        r.row(act(
            item(
                "cx-blk-folder-line",
                t,
                if line { "expand" } else { "chain" },
                if line {
                    tr("Expand in the page")
                } else {
                    tr("Show as a link")
                },
                None,
                false,
            ),
            cx,
            move |this, _, cx| this.file_block_view(page, &bid3, !line, cx),
        ));
        r.row(act(
            item(
                "cx-blk-folder-view",
                t,
                if tiles { "list" } else { "grid" },
                if tiles {
                    tr("Show as a list")
                } else {
                    tr("Show as tiles")
                },
                None,
                false,
            ),
            cx,
            move |this, _, cx| this.set_folder_list(f, tiles, cx),
        ));
        if let Some(space) = space {
            r.row(act(
                item(
                    "cx-blk-folder-upload",
                    t,
                    "upload",
                    tr("Upload"),
                    None,
                    false,
                ),
                cx,
                move |this, _, cx| {
                    this.upload_prompt(
                        super::lib_files::UploadTo {
                            space,
                            parent: Some(f),
                            blocks: None,
                        },
                        cx,
                    )
                },
            ));
        }
        r.sep();
    }
    r.row(act(
        item("cx-blk-dup", t, "copy", tr("Duplicate"), None, false),
        cx,
        move |this, _, cx| this.block_duplicate(page, cx),
    ));
    r.row(act(
        item("cx-blk-up", t, "arrowU", tr("Move up"), None, false),
        cx,
        move |this, _, cx| this.block_nudge(page, false, cx),
    ));
    r.row(act(
        item("cx-blk-down", t, "arrowD", tr("Move down"), None, false),
        cx,
        move |this, _, cx| this.block_nudge(page, true, cx),
    ));
    r.sep();
    r.row(act(
        item("cx-blk-delete", t, "trash", tr("Delete"), Some("Del"), true),
        cx,
        move |this, _, cx| this.block_remove(page, cx),
    ));
    let subm = match sub {
        Some(Sub::TurnInto) => {
            let mut m = Rows::new(t);
            // 13/12/2026 (user's request): the toggle headings right after Toggle.
            let kind_row =
                |m: &mut Rows, k: BlockKind, name: &'static str, cx: &mut Context<CleisApp>| {
                    // A toggle heading is not ticked as a plain toggle.
                    let on = b.kind == k && (k != BlockKind::Toggle || b.heading().is_none());
                    m.row(sub_act(
                        check_item(format!("cx-blk-kind-{}", k.key()), t, name, on),
                        cx,
                        move |this, _, cx| this.block_turn_into(page, k, cx),
                    ));
                };
            for (k, name) in [
                (BlockKind::Text, "Text"),
                (BlockKind::H1, "Heading 1"),
                (BlockKind::H2, "Heading 2"),
                (BlockKind::H3, "Heading 3"),
                (BlockKind::Task, "Task"),
                (BlockKind::Bullet, "Bulleted list"),
                (BlockKind::Number, "Numbered list"),
                (BlockKind::Toggle, "Toggle"),
            ] {
                kind_row(&mut m, k, name, cx);
            }
            // 10/12/2026: toggle headings, as in Notion.
            for (level, name) in [
                (1u8, "Toggle heading 1"),
                (2, "Toggle heading 2"),
                (3, "Toggle heading 3"),
            ] {
                let on = b.kind == BlockKind::Toggle && b.heading() == Some(level);
                m.row(sub_act(
                    check_item(format!("cx-blk-kind-toggle_h{level}"), t, name, on),
                    cx,
                    move |this, _, cx| this.block_turn_heading(page, level, cx),
                ));
            }
            for (k, name) in [
                (BlockKind::Quote, "Quote"),
                (BlockKind::Callout, "Callout"),
                (BlockKind::Code, "Code"),
            ] {
                kind_row(&mut m, k, name, cx);
            }
            Some((turn_y, m.menu))
        }
        Some(Sub::Tone) => {
            let mut m = Rows::new(t);
            for (tone, name) in [
                (None, "Default"),
                (Some("accent"), "Accent"),
                (Some("set"), "Blue"),
                (Some("ok"), "Green"),
                (Some("warn"), "Orange"),
                (Some("danger"), "Red"),
                (Some("auto"), "Purple"),
            ] {
                let on = b.color.as_deref() == tone;
                m.row(sub_act(
                    check_item(format!("cx-blk-tone-{name}"), t, name, on),
                    cx,
                    move |this, _, cx| this.block_tone(page, tone, cx),
                ));
            }
            Some((tone_y, m.menu))
        }
        _ => None,
    };
    Some((r.menu, subm))
}

pub fn menu_open(s: &Session) -> bool {
    let lt = &s.library.table;
    s.library.tasks.menu.is_some()
        || lt.pick.is_some()
        || lt.company.is_some()
        || lt.same_open.is_some()
        || lt.field_menu.is_some()
        || lt.filter_menu.is_some()
        || lt.view_menu.is_some()
        || lt.view_ctx.is_some()
        || lt.add_field.is_some()
        || s.agenda.new_menu
        || s.agenda.bell
        || s.agenda.picker.is_some()
        || s.agenda.share_menu
        || s.agenda.connect_menu
        || s.agenda.out_menu.is_some()
        || s.filter_menu
        || s.picked_move
        || s.calendar.is_some()
        || s.wheel.is_some()
        || s.sync_menu
        || s.place_menu.is_some()
        || s.account_menu
        || s.profile_edit.is_some()
        || s.pref_menu.is_some()
        || s.folder_menu.is_some()
        || s.security.menu.is_some()
        || s.contacts_ui.menu.is_some()
        || s.contacts_ui.add_menu.is_some()
        || s.contacts_ui.import.menu.is_some()
        || s.contacts_ui.import.folder_menu
        || s.import.menu.is_some()
        || s.import.space_menu
        || s.health.vault_menu
        || s.health.space_menu
        || s.health.change.is_some()
        || s.editor.as_ref().is_some_and(|e| e.menu.is_some())
        || s.org.as_ref().is_some_and(|o| o.ui.menu.is_some())
        || s.billing.ui.menu.is_some()
}

/// Audit U-2: below the open menu (menus are painted last), a layer that closes it when the
/// pointer goes down anywhere else.
/// Which menu the layer outside closes (its button's toggle reads it: `just_closed`).
pub fn open_menu_key(s: &mut Session) -> String {
    if s.columns_menu.is_some() {
        "columns".into()
    } else if s.agenda.share_menu {
        match &s.agenda.share_for {
            Some(k) => format!("share:{k}"),
            None => "share".into(),
        }
    } else if let Some((p, m)) = &s.library.tasks.menu {
        format!("tasks:{p}:{m:?}")
    } else if let Some(m) = &s.agenda.out_menu {
        format!("out:{m:?}")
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
        CtxTarget::Entry(id) => entry_menu(s, id, m.sub, t, cx)?,
        CtxTarget::Space(id) => space_menu(s, id, m.sub, t, cx)?,
        CtxTarget::Contact(id) => contact_menu(s, id, m.sub, t, cx)?,
        CtxTarget::Member(id) => member_menu(s, id, m.sub, t, cx)?,
        CtxTarget::ListVoid => list_void_menu(s, m.sub, t, cx),
        CtxTarget::SidebarVoid => (sidebar_void_menu(s, t, cx), None),
        CtxTarget::ContactsVoid => contacts_void_menu(s, m.sub, t, cx),
        CtxTarget::PasswordField(id) => (password_field_menu(s, id, t, cx)?, None),
        CtxTarget::Work(e, k) => work_menu(s, e, k, m.sub, t, cx)?,
        CtxTarget::Lib(page, space) => lib_menu(s, page, space, m.sub, t, cx)?,
        CtxTarget::Block(page) => block_menu(s, page, m.sub, t, cx)?,
        CtxTarget::CalSidebar => cal_sidebar_menu(s, m.sub, t, cx),
        CtxTarget::CalMine => (cal_mine_menu(s, t, cx), None),
        CtxTarget::CalOutside => (super::outside::colour_menu(s, t, cx), None),
        CtxTarget::Table(table, at) => super::table_ctx::menu(s, table, at, m.sub, t, cx)?,
        CtxTarget::Day(day) => {
            use super::agenda::FormKind;
            let mut r = Rows::new(t);
            r.row(act(
                item(
                    "cx-day-event",
                    t,
                    "calendar",
                    tr("New event"),
                    Some("E"),
                    false,
                ),
                cx,
                move |this, window, cx| this.open_new_on(FormKind::Event, Some(day), window, cx),
            ));
            r.row(act(
                item(
                    "cx-day-task",
                    t,
                    "checkbox",
                    tr("New task"),
                    Some("T"),
                    false,
                ),
                cx,
                move |this, window, cx| this.open_new_on(FormKind::Task, Some(day), window, cx),
            ));
            (r.menu, None)
        }
        // Mockup 47e: open it, or empty it (asked first, as from the Trash page).
        CtxTarget::LibTrash => {
            let mut r = Rows::new(t);
            r.row(act(
                item("cx-libtrash-open", t, "trash", tr("Open"), None, false),
                cx,
                |this, _, cx| this.lib_mode(super::library::LibMode::Trash, cx),
            ));
            r.sep();
            r.row(act(
                item(
                    "cx-libtrash-empty",
                    t,
                    "trash",
                    tr("Empty trash…"),
                    None,
                    true,
                ),
                cx,
                |this, _, cx| this.ask_empty_lib_trash(cx),
            ));
            (r.menu, None)
        }
        CtxTarget::Trash => {
            let mut r = Rows::new(t);
            r.row(act(
                item("cx-trash-open", t, "trash", tr("Open"), None, false),
                cx,
                |this, _, cx| {
                    if let Some(s) = this.session() {
                        s.filter = crate::app::Filter::Trash;
                        s.refilter();
                    }
                    cx.notify();
                },
            ));
            r.sep();
            r.row(if s.trash.is_empty() {
                plain(
                    item("cx-trash-empty", t, "trash", tr("Empty trash…"), None, true)
                        .opacity(0.45),
                    cx,
                )
                .into_any_element()
            } else {
                act(
                    item("cx-trash-empty", t, "trash", tr("Empty trash…"), None, true),
                    cx,
                    |this, _, cx| this.ask_empty_trash(cx),
                )
            });
            (r.menu, None)
        }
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

/// "New folder" in the personal vault, "New space" in an organization the member manages.
fn new_folder_row(s: &Session, t: &Tokens, cx: &mut Context<CleisApp>) -> Option<AnyElement> {
    // The organization shown (its tab, its section, one of its folders, 27/11/2026).
    match crate::screens::org::org_in_view(s).map(|o| (o.m.key(), o.can(Perm::Manage))) {
        Some((k, manage)) => manage.then(|| {
            act(
                item("cx-new-space", t, "folder", tr("New space"), None, false),
                cx,
                move |this, window, cx| {
                    this.activate_org(&k);
                    this.open_new_space(window, cx);
                },
            )
        }),
        _ => Some(act(
            item("cx-new-folder", t, "folder", tr("New folder"), None, false),
            cx,
            |this, window, cx| this.open_new_folder(window, cx),
        )),
    }
}

/// Mockup 35: a right-click in the list outside any item.
fn list_void_menu(s: &Session, sub: Option<Sub>, t: &Tokens, cx: &mut Context<CleisApp>) -> Built {
    use cleis_core::settings::SortBy;
    let mut r = Rows::new(t);
    r.row(act(
        item(
            "cx-new-item",
            t,
            "plus",
            tr("New password"),
            Some(&*keys_of(s, "new")),
            false,
        ),
        cx,
        |this, window, cx| this.new_entry(window, cx),
    ));
    if let Some(row) = new_folder_row(s, t, cx) {
        r.row(row);
    }
    r.sep();
    r.sub_y = r.y;
    r.row(parent(
        "cx-sort",
        t,
        "list",
        "Sort by",
        Sub::Sort,
        sub == Some(Sub::Sort),
        cx,
    ));
    r.row(act(
        item("cx-columns", t, "columns", tr("Columns…"), None, false),
        cx,
        |this, _, cx| this.toggle_columns_menu(cleis_core::column::Table::Vault, cx),
    ));
    let cards = s.vault_cards;
    r.row(act(
        item(
            "cx-view",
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
                s.vault_cards = !cards;
                s.refilter();
            }
            cx.notify();
        },
    ));
    r.sep();
    r.row(act(
        item("cx-import", t, "upload", tr("Import…"), None, false),
        cx,
        |this, _, cx| {
            if let Some(s) = this.session() {
                // D-99: into the organization shown, or the personal vault.
                let org = crate::screens::org::org_in_view(s).map(|o| o.m.key());
                s.tab = Tab::Settings;
                s.settings_page = if org.is_some() {
                    crate::screens::import::ORG_PAGE
                } else {
                    "Import & export"
                };
                if let Some(k) = org {
                    this.activate_org(&k);
                }
            }
            cx.notify();
        },
    ));
    let subm = (sub == Some(Sub::Sort)).then(|| {
        let now = s.prefs.sort_by;
        let mut m = menu_box(t).w(px(200.));
        let opts = [
            (SortBy::Name, "Name"),
            (SortBy::Edited, "Last edited"),
            (SortBy::Price, "Price"),
            (SortBy::Renewal, "Renewal"),
            (SortBy::Manual, "My order"),
        ];
        for (by, label) in opts {
            if by == SortBy::Manual {
                m = m.child(div().h(px(1.)).my(px(4.)).bg(t.line));
            }
            let el = check_item(format!("cx-sort-{by:?}"), t, label, now == by)
                .when(by == SortBy::Manual, |d| {
                    d.tooltip(tip(tr("Drag the items to put them in your order")))
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.close_ctx(cx);
                    this.set_sort(by, cx);
                }))
                .test_support();
            m = m.child(el);
        }
        (r.sub_y, m)
    });
    (r.menu, subm)
}

/// Mockup 66d: a right-click on an empty spot of the calendar's sidebar.
fn cal_sidebar_menu(
    s: &Session,
    sub: Option<Sub>,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> (Div, Option<(f32, Div)>) {
    use cleis_core::outside::Provider;
    let mut r = Rows::new(t);
    if s.prefs.calendar.no_local {
        r.row(act(
            item(
                "cx-cal-local",
                t,
                "plus",
                tr("New local calendar"),
                None,
                false,
            ),
            cx,
            |this, _, cx| this.calendar_prefs(|p| p.no_local = false, cx),
        ));
    }
    r.sub_y = r.y;
    r.row(parent(
        "cx-cal-connect",
        t,
        "mail",
        "Connect an account",
        Sub::Connect,
        sub == Some(Sub::Connect),
        cx,
    ));
    r.row(act(
        item(
            "cx-cal-link",
            t,
            "link",
            tr("Subscribe to a link…"),
            None,
            false,
        ),
        cx,
        |this, window, cx| this.open_subscribe(window, cx),
    ));
    r.row(act(
        item(
            "cx-cal-import",
            t,
            "upload",
            tr("Import a file…"),
            None,
            false,
        ),
        cx,
        |this, _, cx| this.pick_ics(cx),
    ));
    if s.org.is_some() {
        r.sep();
        r.row(act(
            item(
                "cx-cal-people",
                t,
                "users",
                tr("Show a colleague or a group…"),
                None,
                false,
            ),
            cx,
            |this, window, cx| this.toggle_picker(window, cx),
        ));
    }
    r.sep();
    r.row(act(
        item(
            "cx-cal-all",
            t,
            "eye",
            tr("Show all calendars"),
            None,
            false,
        ),
        cx,
        |this, _, cx| {
            if let Some(s) = this.session() {
                s.agenda.solo = None;
            }
            this.calendar_prefs(
                |p| {
                    p.team = true;
                    p.hidden.clear();
                    for c in p.outside.iter_mut().filter(|c| c.used) {
                        c.shown = true;
                    }
                },
                cx,
            )
        },
    ));
    r.row(act(
        item(
            "cx-cal-settings",
            t,
            "gear",
            tr("Calendar settings"),
            None,
            false,
        ),
        cx,
        |this, _, cx| {
            if let Some(s) = this.session() {
                s.settings_page = "Calendar";
            }
            this.open_tab(crate::app::Tab::Settings, None, cx);
        },
    ));
    let subm = (sub == Some(Sub::Connect)).then(|| {
        let mut m = menu_box(t).w(px(220.));
        for (id, ic, label, p) in [
            (
                "cx-cal-ms",
                "mail",
                "Microsoft (Outlook, Teams)",
                Provider::Microsoft,
            ),
            ("cx-cal-google", "globe", "Google", Provider::Google),
        ] {
            m = m.child(sub_act(
                menu_item(id, t, Some(ic), tr(label), false),
                cx,
                move |this, _, cx| this.connect_account(p, "", cx),
            ));
        }
        (r.sub_y, m)
    });
    (r.menu, subm)
}

/// Mockup 66d: My calendar's own menu.
fn cal_mine_menu(s: &Session, t: &Tokens, cx: &mut Context<CleisApp>) -> Div {
    use super::agenda::Solo;
    let mut r = Rows::new(t);
    let alone = s.agenda.solo == Some(Solo::Mine);
    r.row(act(
        item(
            "cx-mine-alone",
            t,
            "eye",
            tr(if alone {
                "Show everything"
            } else {
                "Show it alone"
            }),
            None,
            false,
        ),
        cx,
        |this, _, cx| this.calendar_solo(Solo::Mine, cx),
    ));
    if s.org.is_some() {
        r.row(act(
            item(
                "cx-mine-share",
                t,
                "users",
                tr("What members see…"),
                None,
                false,
            ),
            cx,
            |this, _, cx| {
                if let Some(s) = this.session() {
                    s.agenda.share_menu = true;
                    s.agenda.share_for = None;
                }
                cx.notify();
            },
        ));
    }
    r.sep();
    r.row(act(
        item(
            "cx-mine-delete",
            t,
            "trash",
            tr("Delete My calendar…"),
            None,
            true,
        ),
        cx,
        |this, _, cx| this.ask_action(crate::app::ConfirmAction::DeleteLocalCalendar, cx),
    ));
    r.menu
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

/// Mockup 35b: a right-click in the sidebar outside any folder.
fn sidebar_void_menu(s: &Session, t: &Tokens, cx: &mut Context<CleisApp>) -> Div {
    let mut r = Rows::new(t);
    if let Some(row) = new_folder_row(s, t, cx) {
        r.row(row);
        r.sep();
    }
    // Shortcuts under each vault's name (37j): changed there, with Customize.
    let split = super::sidebar::split_here(s);
    if !split {
        r.row(
            div()
                .id("cx-shortcuts-head")
                .h(px(24.))
                .px(px(8.))
                .flex()
                .items_center()
                .text_size(TEXT_XS)
                .font_weight(W_MEDIUM)
                .text_color(t.text_muted)
                .child(tr("Shortcuts"))
                .tooltip(tip(tr(
                    "For this vault; Preferences › Vaults makes them the same everywhere",
                ))),
        );
    }
    let key = super::sidebar::shortcut_key(s);
    let shown = s.prefs.shortcuts.of(&key);
    for (ix, label) in ["All items", "Favorites", "Renew soon"]
        .into_iter()
        .enumerate()
        .filter(|_| !split)
    {
        let key = key.clone();
        // A tick does not close the menu: several can be changed in a row.
        r.row(
            plain(toggle_item(format!("cx-sc-{ix}"), t, label, shown[ix]), cx)
                .on_click(cx.listener(move |this, _, _, cx| {
                    let key = key.clone();
                    this.update_prefs(|p| p.shortcuts.toggle(&key, ix), cx);
                    if let Some(s) = this.session() {
                        s.refilter();
                    }
                }))
                .test_support(),
        );
    }
    if !split {
        r.sep();
    }
    r.row(act(
        item("cx-customize", t, "grip", tr("Customize"), None, false),
        cx,
        |this, _, cx| this.toggle_customize(cx),
    ));
    r.menu
}

/// Mockup 37o: the password box's own menu (the row's menu is mockup 33).
fn password_field_menu(
    s: &Session,
    id: EntryId,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> Option<Div> {
    let e = s.entries.iter().find(|e| e.id == id)?;
    let mut r = Rows::new(t);
    if !e.password.is_empty() {
        let v = e.password.clone();
        r.row(act(
            item(
                "cx-pw-copy",
                t,
                "copy",
                tr("Copy"),
                Some(&*keys_of(s, "copy_pass")),
                false,
            ),
            cx,
            move |this, _, cx| this.copy_of(id, v.clone(), "Password", cx),
        ));
    }
    r.row(act(
        item(
            "cx-pw-paste",
            t,
            "upload",
            tr("Paste"),
            Some(tr("Ctrl+V")),
            false,
        ),
        cx,
        move |this, window, cx| this.paste_password(id, window, cx),
    ));
    let shown = s.reveal;
    r.row(act(
        item(
            "cx-pw-reveal",
            t,
            "eye",
            if shown { tr("Hide") } else { tr("Show") },
            None,
            false,
        ),
        cx,
        move |this, window, cx| this.set_reveal(!shown, window, cx),
    ));
    r.sep();
    r.row(act(
        item(
            "cx-pw-gen",
            t,
            "refresh",
            tr("Generate a password"),
            None,
            false,
        ),
        cx,
        // D-184: through the card of Health's Change (see it, change it on the site, Apply).
        move |this, window, cx| this.open_health_change(id, window, cx),
    ));
    if !e.password_history.is_empty() {
        r.row(act(
            item(
                "cx-pw-history",
                t,
                "clock",
                tr("Previous passwords"),
                None,
                false,
            ),
            cx,
            |this, _, cx| {
                if let Some(s) = this.session() {
                    s.history_tab = true;
                }
                cx.notify();
            },
        ));
    }
    Some(r.menu)
}

fn entry_menu(
    s: &Session,
    id: EntryId,
    sub: Option<Sub>,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> Option<Built> {
    let e = s.entries.iter().find(|e| e.id == id)?;
    let mut r = Rows::new(t);
    if !e.username.is_empty() {
        let v = e.username.clone();
        r.row(act(
            item(
                "cx-copy-user",
                t,
                "user",
                tr("Copy username"),
                Some(&*keys_of(s, "copy_user")),
                false,
            ),
            cx,
            move |this, _, cx| this.copy_of(id, v.clone(), "Username", cx),
        ));
    }
    if !e.password.is_empty() {
        let v = e.password.clone();
        r.row(act(
            item(
                "cx-copy-pass",
                t,
                "key",
                tr("Copy password"),
                Some(&*keys_of(s, "copy_pass")),
                false,
            ),
            cx,
            move |this, _, cx| this.copy_of(id, v.clone(), "Password", cx),
        ));
    }
    if let Some(totp) = e.totp.clone() {
        r.row(act(
            item(
                "cx-copy-totp",
                t,
                "totp",
                tr("Copy 2FA code"),
                Some(&*keys_of(s, "copy_totp")),
                false,
            ),
            cx,
            move |this, _, cx| {
                let code = totp.code_at(cleis_core::now());
                this.copy_of(id, code, "Code", cx)
            },
        ));
    }
    if let Some(url) = e.urls.first() {
        let url = if url.contains("://") {
            url.clone()
        } else {
            format!("https://{url}")
        };
        r.row(act(
            item("cx-open", t, "external", tr("Open website"), None, false),
            cx,
            move |_, _, cx| cx.open_url(&url),
        ));
    }
    r.sep();
    r.row(act(
        item(
            "cx-fav",
            t,
            "star",
            if e.favorite {
                "Remove from favorites"
            } else {
                "Add to favorites"
            },
            None,
            false,
        ),
        cx,
        move |this, _, cx| this.update_entry(id, |e| e.favorite = !e.favorite, cx),
    ));
    r.row(act(
        item(
            "cx-duplicate",
            t,
            "copy",
            tr("Duplicate"),
            Some(&*keys_of(s, "duplicate")),
            false,
        ),
        cx,
        move |this, _, cx| this.duplicate_entry(id, cx),
    ));
    // Mockup 71d: a contact linked to the item, from its panel's Linked tab.
    r.row(act(
        item(
            "cx-link-contact",
            t,
            "link",
            tr("Link a contact…"),
            None,
            false,
        ),
        cx,
        move |this, window, cx| {
            if let Some(s) = this.session() {
                s.selected = Some(id);
            }
            this.ensure_editor(window, cx);
            this.open_link_contact(cx);
        },
    ));
    r.sub_y = r.y;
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
            "cx-trash",
            t,
            "trash",
            tr("Move to trash"),
            Some(&*keys_of(s, "trash")),
            true,
        ),
        cx,
        move |this, _, cx| this.trash_entry(id, cx),
    ));
    let subm = (sub == Some(Sub::Move)).then(|| {
        let from_org = s.org_of(e.space).map(|o| o.m.key());
        let mut m = menu_box(t).w(px(220.));
        for sp in s
            .spaces
            .iter()
            .filter(|sp| !sp.for_contacts && sp.id != e.space)
        {
            let to = sp.id;
            let reserved = s.org.as_ref().is_some_and(|o| o.is_reserved(to));
            let el = menu_item(
                format!("cx-move-{to}"),
                t,
                Some(if reserved { "lock" } else { "folder" }),
                crate::i18n::space(&sp.name),
                false,
            );
            // Audit L-2: an organization's item does not leave the organization.
            let to_org = s.org_of(to).map(|o| o.m.key());
            m = m.child(if from_org.is_some() && from_org != to_org {
                el.opacity(0.45)
                    .cursor_default()
                    .tooltip(tip(tr("An organization's items stay in the organization")))
                    .into_any_element()
            } else {
                el.on_click(cx.listener(move |this, _, _, cx| {
                    this.close_ctx(cx);
                    // D-192: a row among several picked moves them all.
                    let ids = this
                        .session()
                        .map(|s| s.picked_with(id))
                        .unwrap_or_default();
                    this.move_entries(ids, to, cx);
                }))
                .test_support()
                .into_any_element()
            });
        }
        (r.sub_y, m)
    });
    Some((r.menu, subm))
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
    if sp.for_contacts {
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
        let subm = (sub == Some(Sub::Icon)).then(|| (r.sub_y, icon_grid(sp, t, cx)));
        return Some((r.menu, subm));
    }
    let new_here = item("cx-new-here", t, "plus", tr("New item here"), None, false);
    r.row(if s.may(id, Perm::Edit) {
        act(new_here, cx, move |this, window, cx| {
            if let Some(s) = this.session() {
                s.tab = Tab::Vault;
                s.filter = crate::app::Filter::Space(id);
                s.refilter();
            }
            this.new_entry(window, cx);
        })
    } else {
        off(new_here, "Your role does not allow adding here", cx)
    });
    if sp.kind == cleis_store::SpaceKind::Organization {
        let manage = s.org.as_ref().is_some_and(|o| o.can(Perm::Manage));
        if manage {
            r.row(act(
                item("cx-rename", t, "text", tr("Rename"), None, false),
                cx,
                move |this, window, cx| this.open_rename(id, window, cx),
            ));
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
            let page = |label: &'static str| {
                move |this: &mut CleisApp, _: &mut Window, cx: &mut Context<CleisApp>| {
                    if let Some(s) = this.session() {
                        s.tab = Tab::Settings;
                        s.settings_page = label;
                    }
                    cx.notify();
                }
            };
            r.row(act(
                item("cx-members", t, "users", tr("Members…"), None, false),
                cx,
                page("Members"),
            ));
            r.row(act(
                item("cx-encryption", t, "key", tr("Encryption…"), None, false),
                cx,
                page("Encryption"),
            ));
            r.sep();
            r.row(act(
                item(
                    "cx-delete-space",
                    t,
                    "trash",
                    tr("Delete space"),
                    None,
                    true,
                ),
                cx,
                move |this, _, cx| {
                    if let Some(o) = super::org::org_mut(this) {
                        o.ui.delete_space = Some(id);
                    }
                    cx.notify();
                },
            ));
        }
    } else {
        r.row(act(
            item("cx-rename", t, "text", tr("Rename"), None, false),
            cx,
            move |this, window, cx| this.open_folder_rename(id, window, cx),
        ));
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
        if s.vault.home_space() != id {
            r.sep();
            r.row(act(
                item("cx-delete-folder", t, "trash", tr("Delete"), None, true),
                cx,
                move |this, _, cx| {
                    if let Some(s) = this.session() {
                        s.folder = Some(FolderDialog::Delete(id));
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
    // Mockup 71d: an item linked to the contact, from its panel's Linked tab.
    r.row(act(
        item("cx-link-item", t, "link", tr("Link an item…"), None, false),
        cx,
        move |this, window, cx| this.open_link_item(id, window, cx),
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
        if let Some(ed) = s.editor.as_mut() {
            ed.menu = None;
        }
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
        let now = if table == cleis_core::column::Table::Vault {
            sorted_vault(&s.prefs)
        } else {
            Some(s.prefs.contact_sort.clone().unwrap_or(ColumnSort {
                column: "name".into(),
                desc: false,
            }))
        };
        let next = ColumnSort {
            column: column.to_owned(),
            desc: now.is_some_and(|n| n.column == column && !n.desc),
        };
        self.update_prefs(
            move |p| {
                if table == cleis_core::column::Table::Vault {
                    p.vault_sort = Some(next);
                } else {
                    p.contact_sort = Some(next);
                }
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
        {
            let lt = &mut s.library.table;
            lt.pick = None;
            lt.company = None;
            lt.same_open = None;
            lt.field_menu = None;
            lt.filter_menu = None;
            // Its Views submenu closes with it (09/12/2026).
            lt.views_sub = None;
            lt.view_menu = None;
            lt.view_ctx = None;
            lt.add_field = None;
        }
        s.library.tasks.menu = None;
        s.billing.ui.menu = None;
        s.filter_menu = false;
        s.picked_move = false;
        s.calendar = None;
        s.agenda.new_menu = false;
        s.agenda.bell = false;
        s.agenda.picker = None;
        s.agenda.share_menu = false;
        s.agenda.share_for = None;
        s.agenda.connect_menu = false;
        s.agenda.out_menu = None;
        s.agenda.proposal = None;
        let wheel = s.wheel.take().is_some();
        s.sync_menu = false;
        s.place_menu = None;
        s.account_menu = false;
        s.profile_edit = None;
        s.pref_menu = None;
        s.folder_menu = None;
        s.security.menu = None;
        s.contacts_ui.menu = None;
        s.contacts_ui.new_field = None;
        s.contacts_ui.add_menu = None;
        s.contacts_ui.import.menu = None;
        s.contacts_ui.import.folder_menu = false;
        s.import.menu = None;
        s.import.space_menu = false;
        s.health.vault_menu = false;
        s.health.space_menu = false;
        s.health.change = None;
        if let Some(e) = s.editor.as_mut() {
            e.menu = None;
        }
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

    /// Shortcuts of the selected item or contact (mockups 33, 33c). Returns whether one ran.
    pub fn item_key(
        &mut self,
        k: &gpui_kit::Keystroke,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(s) = self.session() else {
            return false;
        };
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
        let plain_back = !cmd && !m.alt && !m.shift && k.key == "backspace";
        // Audit U-3: arrows move the selection through the list.
        let step = match (cmd || m.alt || m.shift, k.key.as_str()) {
            (false, "down") => Some(1isize),
            (false, "up") => Some(-1),
            _ => None,
        };
        if let Some(step) = step {
            match s.tab {
                Tab::Vault => {
                    let ids: Vec<EntryId> = s.visible.iter().map(|i| s.entries[*i].id).collect();
                    let at = s.selected.and_then(|id| ids.iter().position(|x| *x == id));
                    let next = match at {
                        Some(i) => (i as isize + step).clamp(0, ids.len() as isize - 1) as usize,
                        None => 0,
                    };
                    if let Some(id) = ids.get(next) {
                        s.selected = Some(*id);
                        s.reveal = false;
                    }
                }
                Tab::Contacts => {
                    let ids: Vec<ContactId> =
                        super::contacts::listed(s).iter().map(|c| c.id).collect();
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
                }
                _ => return false,
            }
            cx.notify();
            return true;
        }
        // Several picked (D-161): Del moves them all to the trash.
        if del && s.tab == Tab::Vault && s.picked.len() > 1 {
            self.picked_trash(false, cx);
            return true;
        }
        if del && s.tab == Tab::Contacts && s.picked_contacts.len() > 1 {
            self.picked_trash(true, cx);
            return true;
        }
        // With a row's menu open, its keys act on that row, not on the selection.
        let aimed = s.ctx.as_ref().map(|m| m.target);
        match s.tab {
            Tab::Vault => {
                let id = match aimed {
                    Some(CtxTarget::Entry(id)) => Some(id),
                    _ => s.selected,
                };
                let Some(e) = id
                    .and_then(|id| s.entries.iter().find(|e| e.id == id))
                    .cloned()
                else {
                    return false;
                };
                if aimed.is_some() {
                    s.ctx = None;
                }
                let id = e.id;
                // Mockup 38: the keys chosen in Settings › Shortcuts.
                let p = s.prefs.clone();
                let on = |name: &str| super::keys::pressed(k, &p.app_key(name));
                if on("copy_user") && !e.username.is_empty() {
                    self.copy_of(id, e.username.clone(), "Username", cx)
                } else if on("copy_pass") && !e.password.is_empty() {
                    self.copy_of(id, e.password.clone(), "Password", cx)
                } else if on("copy_totp") && e.totp.is_some() {
                    let code = e.totp.as_ref().map(|t| t.code_at(cleis_core::now()));
                    self.copy_of(id, code.unwrap_or_default(), "Code", cx)
                } else if on("duplicate") {
                    self.duplicate_entry(id, cx)
                } else if on("trash") || del {
                    // Del (Backspace on a Mac) as in the Contacts (audit 01/12, B3).
                    self.trash_entry(id, cx)
                } else {
                    return false;
                }
                true
            }
            Tab::Contacts if super::keys::pressed(k, &s.prefs.app_key("duplicate")) => {
                let id = match aimed {
                    Some(CtxTarget::Contact(id)) => Some(id),
                    _ => s.selected_contact,
                };
                let Some(id) = id else {
                    return false;
                };
                s.ctx = None;
                self.duplicate_contact(id, cx);
                true
            }
            Tab::Contacts if del || super::keys::pressed(k, &s.prefs.app_key("trash")) => {
                let id = match aimed {
                    Some(CtxTarget::Contact(id)) => Some(id),
                    _ => s.selected_contact,
                };
                let Some(id) = id else {
                    return false;
                };
                s.ctx = None;
                self.ask_delete_contact(id, cx);
                true
            }
            // The Calendar (D-161 parity): the event or task shown or aimed, as elsewhere.
            Tab::Calendar => {
                let dup = super::keys::pressed(k, &s.prefs.app_key("duplicate"));
                let trash = del || super::keys::pressed(k, &s.prefs.app_key("trash"));
                if !dup && !trash {
                    return false;
                }
                // Several cards picked (D-167): together.
                if !s.agenda.several.is_empty() && s.agenda.form.is_none() {
                    s.ctx = None;
                    self.picked_do(trash, cx);
                    return true;
                }
                let (event, task) = match aimed {
                    Some(CtxTarget::Work(e, t)) => (e, t),
                    _ => match s.agenda.detail {
                        Some(super::agenda::Detail::Event(e)) => (Some(e), None),
                        Some(super::agenda::Detail::Task(t)) => (None, Some(t)),
                        None => return false,
                    },
                };
                if s.agenda.form.is_some() || (event.is_none() && task.is_none()) {
                    return false;
                }
                s.ctx = None;
                if dup {
                    self.duplicate_work(event, task, cx);
                } else {
                    self.delete_work(event, task, cx);
                }
                true
            }
            // The Library: Del sends the page aimed by its menu to the trash (never the page
            // open: Del there belongs to its blocks).
            // 08/12/2026: also the page just chosen in the tree, with Del, Suppr or Backspace.
            Tab::Library
                if del
                    || super::keys::pressed(k, &s.prefs.app_key("trash"))
                    || (plain_back && s.library.tree_aimed) =>
            {
                let id = match aimed {
                    Some(CtxTarget::Lib(Some(id), _)) => id,
                    _ if s.library.tree_aimed
                        && s.library.editing.is_none()
                        && s.library.blocks_selected.is_empty()
                        && s.library.mode == super::library::LibMode::Page =>
                    {
                        let Some(id) = s.library.open else {
                            return false;
                        };
                        id
                    }
                    _ => return false,
                };
                s.library.tree_aimed = false;
                s.ctx = None;
                self.trash_page(id, cx);
                true
            }
            // The Library: Ctrl+D makes a copy of the page aimed or open.
            Tab::Library if super::keys::pressed(k, &s.prefs.app_key("duplicate")) => {
                let id = match aimed {
                    Some(CtxTarget::Lib(Some(id), _)) => Some(id),
                    _ if s.library.mode == super::library::LibMode::Page => s.library.open,
                    _ => None,
                };
                let Some(id) = id else {
                    return false;
                };
                s.ctx = None;
                self.duplicate_page(id, window, cx);
                true
            }
            _ => false,
        }
    }

    /// Closes the topmost menu or question (Escape, audit U-2). Returns whether one was open.
    pub fn close_top(&mut self, cx: &mut Context<Self>) -> bool {
        // Mockup 48j: Esc stops the middle click's scrolling first.
        if self.stop_autoscroll(cx) {
            return true;
        }
        // Mockup 61b: the name typed, the menu, then the dialog.
        if self
            .join_form_ref()
            .and_then(|j| j.nas.as_ref())
            .is_some_and(|n| n.browse.as_ref().is_some_and(|b| b.shown))
        {
            return self.browse_close(cx);
        }
        let Some(s) = self.session() else {
            return false;
        };
        let lt = &mut s.library.table;
        let lib_popup = s.library.tasks.menu.is_some()
            || lt.pick.is_some()
            || lt.company.is_some()
            || lt.same_open.is_some()
            || lt.field_menu.is_some()
            || lt.filter_menu.is_some()
            || lt.view_menu.is_some()
            || lt.view_ctx.is_some()
            || lt.add_field.is_some();
        let closed = if s.agenda.cal_rename.is_some() {
            // Mockup 59i: Esc leaves the name as it was.
            s.agenda.cal_rename = None;
            true
        } else if s.billing.ui.menu.is_some() {
            s.billing.ui.menu = None;
            true
        } else if s.billing.ui.dialog.is_some() {
            s.billing.ui.dialog = None;
            s.billing.ui.boxes.map.retain(|k, _| !k.starts_with("dlg."));
            true
        } else if s.ctx.is_some() {
            s.ctx = None;
            true
        } else if (s.tab == crate::app::Tab::Vault && !s.picked.is_empty())
            || (s.tab == crate::app::Tab::Contacts && !s.picked_contacts.is_empty())
        {
            // Esc lets the items picked go (D-161).
            s.picked.clear();
            s.picked_contacts.clear();
            true
        } else if s.library.picker.is_some() {
            s.library.picker = None;
            true
        } else if s.tab == crate::app::Tab::Calendar && !s.agenda.several.is_empty() {
            // Cards picked together (D-167): Esc lets them go.
            s.agenda.several.clear();
            true
        } else if s.tab == crate::app::Tab::Calendar && s.agenda.solo.is_some() {
            // Mockup 65b: Esc shows every calendar again.
            s.agenda.solo = None;
            true
        } else if s.agenda.subscribe.is_some() {
            // "Subscribe to a calendar" (D-163).
            s.agenda.subscribe = None;
            true
        } else if s.tab == crate::app::Tab::Library && s.library.files.viewer.is_some() {
            // The file viewer (D-157), over the Library.
            s.library.files.viewer = None;
            true
        } else if lib_popup {
            s.library.tasks.menu = None;
            let lt = &mut s.library.table;
            lt.pick = None;
            lt.company = None;
            lt.same_open = None;
            lt.field_menu = None;
            lt.filter_menu = None;
            // Its Views submenu closes with it (09/12/2026).
            lt.views_sub = None;
            lt.view_ctx = None;
            lt.view_menu = None;
            lt.add_field = None;
            true
        } else if s.library.new_page.is_some() {
            s.library.new_page = None;
            true
        } else if s.library.table.cell.is_some() || s.library.table.rename.is_some() {
            s.library.table.cell = None;
            s.library.table.rename = None;
            true
        } else if s.tab == crate::app::Tab::Library && s.library.table.ticked.is_some() {
            // 15/12/2026, 12:52: Esc lets the rows ticked go.
            s.library.table.ticked = None;
            true
        } else if s.agenda.new_menu
            || s.agenda.bell
            || s.agenda.picker.is_some()
            || s.agenda.share_menu
            || s.agenda.connect_menu
        {
            s.agenda.new_menu = false;
            s.agenda.bell = false;
            s.agenda.picker = None;
            s.agenda.share_menu = false;
            s.agenda.share_for = None;
            s.agenda.connect_menu = false;
            true
        } else if s.agenda.form.as_ref().is_some_and(|f| f.menu.is_some()) {
            if let Some(f) = s.agenda.form.as_mut() {
                f.menu = None;
            }
            true
        } else if s.calendar.is_some() {
            s.calendar = None;
            true
        } else if s.agenda.form.is_some() {
            s.agenda.form = None;
            true
        } else if s.agenda.detail.is_some() && s.tab == Tab::Calendar {
            s.agenda.detail = None;
            true
        } else if s.wheel.is_some() {
            self.toggle_wheel(cx);
            return true;
        } else if s.confirm.is_some() {
            s.confirm = None;
            true
        } else if s.erase.as_ref().is_some_and(|e| !e.busy) {
            s.erase = None;
            true
        } else if s.pin_setup.as_ref().is_some_and(|p| !p.busy) {
            s.pin_setup = None;
            true
        } else if s.folder.is_some() || s.folder_menu.is_some() {
            s.folder = None;
            s.folder_menu = None;
            true
        } else if s.place.is_some() {
            s.place = None;
            true
        } else if s.security.dialog.is_some() || s.security.menu.is_some() {
            s.security.dialog = None;
            s.security.menu = None;
            true
        } else if s.filter_menu
            || s.picked_move
            || s.sync_menu
            || s.place_menu.is_some()
            || s.pref_menu.is_some()
            || s.columns_menu.is_some()
        {
            s.filter_menu = false;
            s.picked_move = false;
            s.sync_menu = false;
            s.place_menu = None;
            s.pref_menu = None;
            s.columns_menu = None;
            true
        } else if s.health.vault_menu || s.health.space_menu || s.health.change.is_some() {
            s.health.vault_menu = false;
            s.health.space_menu = false;
            s.health.change = None;
            true
        } else if s.contacts_ui.menu.is_some() {
            s.contacts_ui.menu = None;
            true
        } else if let Some(ed) = s.editor.as_mut().filter(|ed| ed.menu.is_some()) {
            ed.menu = None;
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

/// The column the vault list is sorted by and its way: a heading clicked, else the menu's
/// Sort by ▸ when it is a column (Name up, Price down, Renewal up).
pub fn sorted_vault(
    p: &cleis_core::settings::Preferences,
) -> Option<cleis_core::settings::ColumnSort> {
    use cleis_core::settings::{ColumnSort, SortBy};
    if let Some(c) = &p.vault_sort {
        return Some(c.clone());
    }
    let (column, desc) = match p.sort_by {
        SortBy::Name => ("name", false),
        SortBy::Price => ("price", true),
        SortBy::Renewal => ("renewal", false),
        _ => return None,
    };
    Some(ColumnSort {
        column: column.into(),
        desc,
    })
}
