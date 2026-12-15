//! Library tab (0.3.0, D-128 to D-146, D-151; mockups Lib-Projects, Lib-Project, Lib-Wiki,
//! Lib-Table, Lib-Context, Lib-New, Lib-Templates, Lib-Insert of « Cleis — Agenda, tâches,
//! réunions, pages »): pages, folders and tables in a tree per space, a page's blocks, a table's
//! views, the templates, the trash.
//!
//! Every page is a CRDT document ([`cleis_core::library::PageDoc`]) kept open here and saved in
//! the vault after each change; a sync merges what others wrote ([`reload`]).

use crate::app::{CleisApp, Session};
use crate::i18n::tr;
use crate::theme::*;
use crate::ui::*;
use cleis_core::library::{Block, BlockKind, Cell, Field, Meta, NodeKind, PageDoc, Target, View};
use cleis_core::templates::{self, TableOptions, Template};
use cleis_core::{MemberId, PageId, SpaceId};
use gpui_kit::Focusable;
use gpui_kit::TestSupportExt;
use gpui_kit::component::input::{InputEvent, InputState, TextareaState};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, Div, Entity, MouseButton, SharedString, Subscription, Window, deferred,
    div, px,
};
use std::collections::{BTreeMap, BTreeSet};

pub const SIDE_W: f32 = 256.;
const OPTIONS_W: f32 = 420.;
const PAGE_W: f32 = 860.;

/// A page of the Library, open.
pub struct Node {
    pub space: SpaceId,
    pub doc: PageDoc,
    pub meta: Meta,
    pub blocks: Vec<Block>,
    pub fields: Vec<Field>,
    pub views: Vec<View>,
    pub cells: BTreeMap<String, Cell>,
}

impl Node {
    pub fn new(space: SpaceId, doc: PageDoc) -> Self {
        let mut n = Self {
            space,
            meta: doc.meta_info(),
            doc,
            blocks: vec![],
            fields: vec![],
            views: vec![],
            cells: BTreeMap::new(),
        };
        n.refresh();
        n
    }
    /// Reads the document again (after a change, a merge, an undo).
    pub fn refresh(&mut self) {
        // Mockup 82c: what is worked out from every page (projects sharing a number) is redone.
        super::page_blocks::LIB_GEN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        self.meta = self.doc.meta_info();
        self.blocks = self.doc.blocks();
        if self.meta.kind == NodeKind::Table {
            self.fields = self.doc.fields();
            self.views = self.doc.views();
        }
        self.cells = self.doc.cells();
    }
}

/// Where a page dragged in the sidebar goes, against the page under the pointer (D-153).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DropAt {
    Before,
    Into,
    After,
}

/// What the main area shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LibMode {
    #[default]
    Page,
    Trash,
    Templates,
}

/// The block being typed in.
pub struct Editing {
    pub page: PageId,
    pub block: String,
    pub input: Entity<TextareaState>,
    /// The text typed in, its styles beside it (the box holds the shown text, D-153).
    pub rich: cleis_core::inline::Rich,
    /// Ctrl+B… with nothing selected: what the next letters get.
    pub pending: Option<cleis_core::inline::Style>,
    /// The selection at the last look (the bar over a selection follows it).
    pub sel: std::ops::Range<usize>,
    pub _subs: Vec<Subscription>,
}

/// Where a chosen icon goes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum IconFor {
    Page(PageId),
    Callout(PageId, String),
    NewPage,
}

pub struct IconPicker {
    pub target: IconFor,
    pub cleis: bool,
    pub query: Entity<InputState>,
    /// The emoji grid (thousands of them: only the lines in sight are drawn).
    pub scroll: gpui_kit::UniformListScrollHandle,
    /// The skin tones offered (the hand next to the search).
    pub tones_open: bool,
    pub _sub: Subscription,
}

/// A line of the emoji grid: a category's name or up to `PER_LINE` emoji.
#[derive(Clone)]
pub enum EmojiLine {
    Head(SharedString),
    Row(Vec<&'static str>),
}

const PER_LINE: usize = 10;

/// The lines of the emoji grid for what is typed: Recent then each category, or what is found.
pub fn emoji_lines(s: &Session, q: &str) -> (Vec<EmojiLine>, Vec<(usize, usize)>) {
    let tone = s.prefs.library.skin_tone;
    let mut lines = vec![];
    let mut heads = vec![];
    let rows = |lines: &mut Vec<EmojiLine>, v: Vec<&'static str>| {
        for c in v.chunks(PER_LINE) {
            lines.push(EmojiLine::Row(c.to_vec()));
        }
    };
    if !q.trim().is_empty() {
        rows(
            &mut lines,
            super::emoji::find(q)
                .iter()
                .map(|i| i.shown(tone))
                .collect(),
        );
        return (lines, heads);
    }
    let recent: Vec<&'static str> = s
        .prefs
        .library
        .recent_emoji
        .iter()
        .take(PER_LINE * 2)
        .filter_map(|r| {
            super::emoji::catalog()
                .iter()
                .find(|i| i.emoji.as_str() == r || i.shown(tone) == r)
                .map(|i| i.shown(tone))
        })
        .collect();
    if !recent.is_empty() {
        lines.push(EmojiLine::Head(tr("Recently used").into()));
        rows(&mut lines, recent);
    }
    for (k, (name, _)) in super::emoji::CATEGORIES.iter().enumerate() {
        heads.push((k, lines.len()));
        lines.push(EmojiLine::Head(tr(name).into()));
        rows(
            &mut lines,
            super::emoji::catalog()
                .iter()
                .filter(|i| i.category == k)
                .map(|i| i.shown(tone))
                .collect(),
        );
    }
    (lines, heads)
}

/// "New page" (mockup Lib-New), then a table template's options (mockup Lib-Templates).
pub struct NewPage {
    pub space: SpaceId,
    pub parent: Option<PageId>,
    pub template: Template,
    /// A template made by the user (Manage templates).
    pub own: Option<PageId>,
    pub name: Entity<InputState>,
    pub icon: Option<String>,
    pub folder: bool,
    pub options: Option<TableOptions>,
    /// "/" › Project table: the block of a page that shows the table made (D-153).
    pub embed: Option<(PageId, String)>,
    /// "/" › Media folder: a folder shown as tiles, in the page (D-159).
    pub media: bool,
    /// The "In" menu is open: the section the page goes in (an organization or Private).
    pub pick_in: bool,
    /// Made from a folder shown in a page (its block): the page stays, the folder shows in it.
    pub stay: bool,
    pub _sub: Subscription,
}

/// The "/" menu of a block (mockup Lib-Insert).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Slash {
    pub page: PageId,
    pub block: String,
    pub mode: SlashMode,
    pub sel: usize,
    /// Opened by the margin's "+": the "/" it typed goes when the menu closes unused.
    pub plus: bool,
    /// Mentions: where the "@" is in the text shown (bytes).
    pub from: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SlashMode {
    Kinds,
    /// Picking what a link points at.
    Link,
    /// Picking the table a table view shows.
    Table,
    /// "@": a contact, a page, a task or an item of the vault named in the text (D-155).
    Mention,
    /// The address of a bookmark typed (D-171).
    Bookmark,
    /// A synced block: a new one, or one of the Library's (D-171).
    Synced,
}

/// The tree's children by space and parent (`kids_of`).
pub type KidsIndex = std::collections::HashMap<(SpaceId, Option<PageId>), Vec<PageId>>;

#[derive(Default)]
pub struct LibraryUi {
    /// The tree's children by parent, made once per drawing of the sidebar (02/12/2026: each
    /// row read every node again; slow with thousands of imported files).
    pub kids_cache: std::cell::RefCell<Option<KidsIndex>>,
    pub loaded: bool,
    /// Web pages' cards read for the links of the pages (mockup 64i), by address.
    pub web: super::web_card::Cards,
    pub nodes: BTreeMap<PageId, Node>,
    pub open: Option<PageId>,
    pub mode: LibMode,
    pub search: Option<(Entity<InputState>, Subscription)>,
    /// The open page's "Linked from" list unfolded (D-168).
    pub backlinks_open: bool,
    /// The box where a comment is written, for the page open (D-168).
    pub comment_box: Option<(PageId, Entity<InputState>, Subscription)>,
    /// Resolved comments shown.
    pub resolved_open: bool,
    /// The version history open on a page (D-168).
    pub history: Option<super::lib_history::History>,
    pub query: String,
    pub editing: Option<Editing>,
    /// The open page's title box.
    pub title: Option<(PageId, Entity<InputState>, Subscription)>,
    /// A page renamed in the sidebar.
    pub rename: Option<(PageId, Entity<InputState>, Subscription)>,
    pub new_page: Option<NewPage>,
    pub picker: Option<IconPicker>,
    pub slash: Option<Slash>,
    /// The block whose menu is open (`CtxTarget::Block`).
    pub block_menu: Option<String>,
    /// The tab shown of each tabs block.
    pub tabs: BTreeMap<String, String>,
    pub undo: BTreeMap<PageId, cleis_core::library::UndoKeeper>,
    /// The pages changed, in the order of their steps (audit 01/12/2026): Ctrl+Z takes back
    /// the latest change of the Library, whichever page it was on (a page trashed from the
    /// tree while another is open).
    /// Each with its tag: the steps of one action on several pages (rows ticked, a duplicate)
    /// share theirs, and one Ctrl+Z takes them back together (audit of 09/12).
    pub undo_order: Vec<(PageId, u64)>,
    pub redo_order: Vec<(PageId, u64)>,
    pub undo_tag: u64,
    /// The tag of the action under way on several pages (`lib_batch`).
    pub undo_batch: Option<u64>,
    /// Pages, tables and folders made from "/" in a page (host, block, made): Ctrl+Z taking
    /// the block back takes them to the trash, Ctrl+Y brings them back (D-183).
    pub made_from: Vec<(PageId, String, PageId)>,
    pub table: super::lib_table::TableUi,
    /// The box adding a task to a page (Tasks block).
    pub task_input: Option<(PageId, Entity<InputState>, Subscription)>,
    /// A task of the calendar searched to be tied to a page (Tasks block, D-154).
    pub task_pick: Option<(PageId, Entity<InputState>, Subscription)>,
    /// Mockup 72b: the Tasks block's filters, its open menu, the tasks whose subtasks are
    /// unfolded, the Done group unfolded and the box adding a subtask.
    pub tasks: super::lib_tasks::TasksUi,
    /// The text of the block being typed changed elsewhere: the box takes it at the next frame.
    pub resync: bool,
    /// The "+ New" menu of the top bar.
    pub new_menu: bool,
    /// A page dragged in the sidebar, and where it would go: above, into or below a page.
    pub drop_on: Option<(PageId, DropAt, PageId)>,
    /// Organizations whose section was asked for (made once by an admin).
    pub asked_sections: BTreeSet<String>,
    /// A tab of a tabs block being renamed.
    pub tab_rename: Option<(PageId, String, Entity<InputState>, Subscription)>,
    /// What the bar over a selection has open (D-153).
    pub text_menu: Option<super::page_blocks::TextMenu>,
    /// The address typed for a link of the selection.
    pub link_input: Option<(Entity<InputState>, Subscription)>,
    /// Blocks of the open page selected (Ctrl+A twice, a click on handles, Shift / Ctrl
    /// with it): Delete, Ctrl+C, Ctrl+X and a drag act on them all (D-155).
    pub blocks_selected: Vec<String>,
    /// 13/12/2026 (user's request: a picture cut then pasted came back as a link): the blocks
    /// copied or cut last, with the text put in the clipboard; pasted while that text is
    /// still there, they come back as they were (pictures and files included).
    pub clip: Option<(String, Vec<Block>)>,
    /// The open page was chosen in the tree, and nothing in it touched since (08/12/2026):
    /// Del / Backspace send it to the trash.
    pub tree_aimed: bool,
    /// The handle clicked last: Shift+click selects from it.
    pub select_anchor: Option<String>,
    /// A new blank page: its title takes the keyboard at the next frame.
    pub focus_title: bool,
    /// Blocks dragged by a handle: over which block, the handle's, above it, the blocks moved.
    pub block_drop: Option<(String, String, bool, Vec<cleis_core::library::Block>)>,
    /// Blocks and cards that change places glide there (30/11/2026).
    pub flip: crate::ui::Flip,
    /// A page's width switched (Full width), animated (D-183).
    pub wide_moves: crate::ui::Moves,
    /// New page shows the templates' previews (D-184; compact list otherwise), for the session.
    pub new_previews: bool,
    /// The sidebar's pages, the same.
    pub flip_tree: crate::ui::Flip,
    /// Files: uploads, the viewer, previews (lot 4, D-157).
    pub files: super::lib_files::Files,
    /// A column of a simple table being widened: page, table, column, x at the start, the
    /// widths then, the width now.
    pub grid_resize: Option<(PageId, String, usize, f32, Vec<f32>, f32)>,
    /// The width each simple table is given, measured as it is drawn (full width stretch).
    pub grid_fit: std::rc::Rc<std::cell::RefCell<std::collections::HashMap<String, f32>>>,
    /// The "/" menu scrolls to the line chosen with the arrows.
    pub slash_scroll: gpui_kit::ScrollHandle,
    /// The open page's scroll (the table of contents moves it, D-171).
    pub page_scroll: gpui_kit::ScrollHandle,
    pub slash_scrolled: std::cell::Cell<Option<usize>>,
}

// ---------- the tree ----------

/// The sections of the sidebar (D-152): one per organization (its calendar space, given to
/// every member, so a page of the team is everyone's), then Private (this vault's own space).
/// The vault's folders are not the Library's: inside a section the user makes the folders and
/// pages they want. A space that already holds pages keeps its section, so nothing is hidden.
pub fn sections(s: &Session) -> Vec<(SpaceId, String)> {
    let mut v: Vec<(SpaceId, String)> = vec![];
    for (key, name) in s.org_tabs() {
        if let Some(cal) = super::agenda_org::calendar_of(s, &key) {
            v.push((cal, name));
        }
    }
    let home = s.vault.home_space();
    v.push((home, tr("Private").into()));
    let mut extra: Vec<SpaceId> = s
        .library
        .nodes
        .values()
        .map(|n| n.space)
        .filter(|sp| !v.iter().any(|x| x.0 == *sp))
        .collect();
    extra.sort();
    extra.dedup();
    for sp in extra {
        let name = s
            .spaces
            .iter()
            .chain(s.agenda.spaces.iter())
            .find(|x| x.id == sp)
            // An organization's calendar space whose organization is gone: not « Calendar »
            // in the Library (D-183).
            .filter(|x| !x.calendar)
            .map(|x| x.name.clone())
            .unwrap_or_else(|| tr("Shared").into());
        v.push((sp, name));
    }
    v
}

/// Whether a page is in the trash, itself or through a page above it.
pub fn trashed(ui: &LibraryUi, id: PageId) -> bool {
    let mut at = Some(id);
    let mut hops = 0;
    while let Some(p) = at {
        let Some(n) = ui.nodes.get(&p) else { break };
        if n.meta.trashed.is_some() {
            return true;
        }
        at = n.meta.parent;
        hops += 1;
        if hops > 64 {
            break;
        }
    }
    false
}

/// The pages under `parent` in `space` shown in the tree (not rows of a table, not templates,
/// not in the trash), in their order.
pub fn children(ui: &LibraryUi, space: SpaceId, parent: Option<PageId>) -> Vec<PageId> {
    let parent_is_table = parent
        .and_then(|p| ui.nodes.get(&p))
        .is_some_and(|n| n.meta.kind == NodeKind::Table);
    if parent_is_table {
        return vec![];
    }
    let mut v: Vec<(&PageId, &Node)> = ui
        .nodes
        .iter()
        .filter(|(_, n)| {
            n.space == space
                && n.meta.trashed.is_none()
                && !n.meta.template
                && (n.meta.parent == parent
                    || (parent.is_none()
                        && n.meta.parent.is_some_and(|p| !ui.nodes.contains_key(&p))))
        })
        .collect();
    v.sort_by(|a, b| {
        a.1.meta
            .order
            .partial_cmp(&b.1.meta.order)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.1.meta.created.cmp(&b.1.meta.created))
    });
    v.into_iter().map(|(id, _)| *id).collect()
}

/// Whether `id` lies in a media folder (one of its folders or files).
pub fn in_media(ui: &LibraryUi, id: PageId) -> bool {
    let mut at = ui.nodes.get(&id).and_then(|n| n.meta.parent);
    for _ in 0..32 {
        let Some(p) = at.and_then(|p| ui.nodes.get(&p)) else {
            return false;
        };
        if p.meta.kind == NodeKind::Folder && p.meta.media {
            return true;
        }
        at = p.meta.parent;
    }
    false
}

/// A node's icon in the tree: a folder in a media folder is drawn as a folder (10/12/2026).
pub fn node_icon(ui: &LibraryUi, id: PageId, t: &Tokens, size: f32) -> AnyElement {
    match ui.nodes.get(&id) {
        Some(n) if n.meta.kind == NodeKind::Folder && n.meta.icon.is_none() && in_media(ui, id) => {
            page_icon(t, None, NodeKind::Folder, size)
        }
        Some(n) => meta_icon(t, &n.meta, size),
        None => div().into_any_element(),
    }
}

/// `children`, read from the sidebar's index (made at its first use in this drawing).
fn kids_of(ui: &LibraryUi, space: SpaceId, parent: Option<PageId>) -> Vec<PageId> {
    let mut cache = ui.kids_cache.borrow_mut();
    let index = cache.get_or_insert_with(|| {
        // The same rule as `children`, all parents at once.
        type Group<'a> = Vec<(&'a Node, PageId)>;
        let mut by: std::collections::HashMap<(SpaceId, Option<PageId>), Group> =
            Default::default();
        // 07/12/2026 (user's request, second time): a media folder shows in the tree, also one
        // a page shows ("/" › Media folder), but never its files; its folders do (10/12/2026),
        // and theirs.
        for (id, n) in &ui.nodes {
            if n.meta.trashed.is_some() || n.meta.template {
                continue;
            }
            if n.meta.kind != NodeKind::Folder && in_media(ui, *id) {
                continue;
            }
            let parent = n.meta.parent.filter(|p| ui.nodes.contains_key(p));
            if parent
                .and_then(|p| ui.nodes.get(&p))
                .is_some_and(|p| p.meta.kind == NodeKind::Table)
            {
                continue;
            }
            by.entry((n.space, parent)).or_default().push((n, *id));
        }
        by.into_iter()
            .map(|(k, mut v)| {
                v.sort_by(|a, b| {
                    a.0.meta
                        .order
                        .partial_cmp(&b.0.meta.order)
                        .unwrap_or(std::cmp::Ordering::Equal)
                        .then_with(|| a.0.meta.created.cmp(&b.0.meta.created))
                });
                (k, v.into_iter().map(|(_, id)| id).collect())
            })
            .collect()
    });
    index.get(&(space, parent)).cloned().unwrap_or_default()
}

/// A table's rows (pages under it), in creation order.
pub fn rows_of(ui: &LibraryUi, table: PageId) -> Vec<PageId> {
    let mut v: Vec<(&PageId, &Node)> = ui
        .nodes
        .iter()
        .filter(|(_, n)| n.meta.parent == Some(table) && n.meta.trashed.is_none())
        .collect();
    v.sort_by(|a, b| {
        a.1.meta
            .order
            .partial_cmp(&b.1.meta.order)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.1.meta.created.cmp(&b.1.meta.created))
    });
    v.into_iter().map(|(id, _)| *id).collect()
}

/// The pages above `id`, the top first.
pub fn path_of(ui: &LibraryUi, id: PageId) -> Vec<PageId> {
    let mut v = vec![];
    let mut at = ui.nodes.get(&id).and_then(|n| n.meta.parent);
    while let Some(p) = at {
        if v.contains(&p) || v.len() > 32 {
            break;
        }
        v.push(p);
        at = ui.nodes.get(&p).and_then(|n| n.meta.parent);
    }
    v.reverse();
    v
}

/// The title shown for a page ("Untitled" when empty).
pub fn title_of(ui: &LibraryUi, id: PageId) -> String {
    ui.nodes
        .get(&id)
        .map(|n| n.meta.title.trim().to_owned())
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| tr("Untitled").into())
}

/// A page's icon: its emoji, a Cleis icon, or the icon of its kind.
pub fn page_icon(t: &Tokens, icon: Option<&str>, kind: NodeKind, size: f32) -> AnyElement {
    match icon {
        Some(i) if i.starts_with("emoji:") => div()
            .flex_none()
            .w(px(size + 2.))
            .flex()
            .justify_center()
            .text_size(px(size * 0.9))
            .line_height(px(size + 2.))
            .child(i["emoji:".len()..].to_owned())
            .into_any_element(),
        // D-183: a drawn icon takes the emoji's width, so the names after them line up.
        Some(i) if i.starts_with("cleis:") => div()
            .flex_none()
            .w(px(size + 2.))
            .flex()
            .justify_center()
            .child(icon_named(&i["cleis:".len()..], size, t.text_muted))
            .into_any_element(),
        _ => div()
            .flex_none()
            .w(px(size + 2.))
            .flex()
            .justify_center()
            .child(icon_named(
                match kind {
                    NodeKind::Page | NodeKind::File => "file",
                    NodeKind::Folder => "folder",
                    NodeKind::Table => "table",
                },
                size,
                t.text_muted,
            ))
            .into_any_element(),
    }
}

/// A page's icon from its meta: a media folder without an icon of its own shows a database (its
/// files' store, 01/12/2026), a collection a folder.
pub fn meta_icon(t: &Tokens, meta: &cleis_core::library::Meta, size: f32) -> AnyElement {
    if meta.icon.is_none() && meta.kind == NodeKind::Folder && meta.media {
        return div()
            .flex_none()
            .w(px(size + 2.))
            .flex()
            .justify_center()
            .child(icon_named("database", size, t.text_muted))
            .into_any_element();
    }
    page_icon(t, meta.icon.as_deref(), meta.kind, size)
}

fn icon_named(name: &str, size: f32, color: gpui_kit::Hsla) -> impl IntoElement {
    icon(name, size, color)
}

/// Me, in the organization of `space` (who changed a page).
pub fn me(s: &Session, space: SpaceId) -> Option<MemberId> {
    super::agenda_org::me_in(s, space)
}

/// Reads the pages again after a sync: what others wrote is merged into the open documents;
/// the copies a sync set aside are merged too, and the result saved.
pub fn reload(s: &mut Session) {
    if !s.library.loaded {
        return;
    }
    let editing_text = s
        .library
        .editing
        .as_ref()
        .map(|e| (e.page, e.block.clone()))
        .and_then(|(p, b)| s.library.nodes.get(&p)?.doc.block(&b).map(|x| x.text));
    let stored = s.vault.pages().unwrap_or_default();
    let ids: BTreeSet<PageId> = stored.iter().map(|(i, _, _)| *i).collect();
    for (id, space, bytes) in stored {
        match s.library.nodes.get_mut(&id) {
            Some(n) => {
                n.space = space;
                if let Ok((changed, send)) = n.doc.merge(&bytes) {
                    if changed {
                        n.refresh();
                    }
                    if send {
                        let _ = s
                            .vault
                            .put_page(id, n.space, n.meta.updated, &n.doc.to_bytes());
                    }
                }
            }
            None => {
                if let Ok(doc) = PageDoc::from_bytes(id, &bytes) {
                    s.library.nodes.insert(id, Node::new(space, doc));
                }
            }
        }
    }
    // Erased elsewhere for good.
    s.library.nodes.retain(|id, _| ids.contains(id));
    take_merges(s);
    let now_text = s
        .library
        .editing
        .as_ref()
        .map(|e| (e.page, e.block.clone()))
        .and_then(|(p, b)| s.library.nodes.get(&p)?.doc.block(&b).map(|x| x.text));
    if editing_text != now_text {
        s.library.resync = true;
    }
    if s.library
        .open
        .is_some_and(|o| !s.library.nodes.contains_key(&o))
    {
        s.library.open = None;
        s.library.editing = None;
    }
}

fn take_merges(s: &mut Session) {
    for (id, _, bytes) in s.vault.take_merges().unwrap_or_default() {
        if let Some(n) = s.library.nodes.get_mut(&id)
            && let Ok((changed, _)) = n.doc.merge(&bytes)
            && changed
        {
            n.refresh();
            let _ = s
                .vault
                .put_page(id, n.space, cleis_core::now(), &n.doc.to_bytes());
        }
    }
}

/// Writes a page to the vault (and so to its organization at the next sync).
/// A page's files follow its File blocks (D-157): a file whose block is gone goes to the trash
/// (its pieces erased when the trash is emptied), and comes back with its block (Ctrl+Z). A
/// file under a page has no other place: the tree does not show it.
pub fn files_follow(s: &mut Session, page: PageId) {
    let Some(n) = s.library.nodes.get(&page) else {
        return;
    };
    if n.meta.kind != NodeKind::Page {
        return;
    }
    let shown: std::collections::HashSet<String> = n
        .blocks
        .iter()
        .filter(|b| b.kind == BlockKind::File)
        .filter_map(|b| b.target.clone())
        .collect();
    let mut change = vec![];
    for (id, f) in &s.library.nodes {
        if f.meta.parent != Some(page) || f.meta.kind != NodeKind::File {
            continue;
        }
        let key = Target::Page(*id).key();
        // Shown here, or in another page it was copied to.
        let there = shown.contains(&key)
            || s.library.nodes.values().any(|p| {
                p.meta.trashed.is_none()
                    && p.blocks
                        .iter()
                        .any(|b| b.kind == BlockKind::File && b.target.as_deref() == Some(&key))
            });
        match (there, f.meta.trashed.is_some()) {
            (false, false) => change.push((*id, Some(cleis_core::now()))),
            (true, true) => change.push((*id, None)),
            _ => {}
        }
    }
    for (id, at) in change {
        if let Some(f) = s.library.nodes.get_mut(&id) {
            let _ = f.doc.set_trashed(at);
            f.refresh();
        }
        if at.is_some()
            && s.library
                .files
                .viewer
                .as_ref()
                .is_some_and(|v| v.file == id)
        {
            s.library.files.viewer = None;
        }
        if s.library.files.selected == Some(id) && at.is_some() {
            s.library.files.selected = None;
        }
        save(s, id);
    }
}

/// D-173: how long a page's versions are kept.
pub const HISTORY_KEPT_DAYS: i64 = 90;

/// What "/" made from page `host` follows its block (D-183): the block taken back by Ctrl+Z,
/// the page, table or folder goes to the trash; brought back by Ctrl+Y, it comes back. Not a
/// step of its own: the block's step carries it.
pub fn made_follow(s: &mut Session, host: PageId) {
    let Some(n) = s.library.nodes.get(&host) else {
        return;
    };
    let mut moves = vec![];
    for (h, block, made) in &s.library.made_from {
        if *h != host {
            continue;
        }
        let key = Target::Page(*made).key();
        // Its block, or any block of the page that shows it (08/12/2026: the "/" block is
        // replaced by the one that shows the table, which made a restored table go back to
        // the trash).
        let shown = n
            .doc
            .block(block)
            .is_some_and(|b| b.target.as_deref() == Some(key.as_str()))
            || every_block(&n.blocks)
                .into_iter()
                .any(|b| b.target.as_deref() == Some(key.as_str()));
        let gone = s
            .library
            .nodes
            .get(made)
            .is_some_and(|m| m.meta.trashed.is_some());
        if shown == gone {
            moves.push((*made, shown));
        }
    }
    for (made, back) in moves {
        if let Some(m) = s.library.nodes.get_mut(&made) {
            let _ = m
                .doc
                .set_trashed(if back { None } else { Some(cleis_core::now()) });
            m.refresh();
        }
        save(s, made);
        s.library.resync = true;
    }
}

/// The media folders a page's Folder blocks show (D-159).
pub fn folder_targets(s: &Session, page: PageId) -> std::collections::HashSet<PageId> {
    s.library
        .nodes
        .get(&page)
        .map(|n| {
            every_block(&n.blocks)
                .into_iter()
                .filter(|b| shows_own(b.kind))
                .filter_map(|b| match b.target.as_deref().and_then(Target::parse) {
                    Some(Target::Page(p)) => Some(p),
                    _ => None,
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Blocks that show an item made in the page: a folder, a table (08/12/2026).
fn shows_own(k: BlockKind) -> bool {
    matches!(k, BlockKind::Folder | BlockKind::TableView)
}

/// 07/12/2026 (user's request): a media folder made in a page goes to the trash with the block
/// that showed it (its files with it: emptying the trash erases them and their content), and
/// comes back with the block (Ctrl+Z). A folder another page still shows stays.
pub fn folders_follow(
    s: &mut Session,
    page: PageId,
    before: &std::collections::HashSet<PageId>,
) -> Vec<String> {
    let after = folder_targets(s, page);
    let shown_elsewhere = |s: &Session, f: PageId| {
        s.library.nodes.iter().any(|(id, n)| {
            *id != page
                && n.meta.trashed.is_none()
                && every_block(&n.blocks).into_iter().any(|b| {
                    shows_own(b.kind) && b.target.as_deref() == Some(Target::Page(f).key().as_str())
                })
        })
    };
    let mut gone = vec![];
    let mut moves = vec![];
    for f in before.difference(&after) {
        if let Some(n) = s.library.nodes.get(f)
            && n.meta.parent == Some(page)
            && matches!(n.meta.kind, NodeKind::Folder | NodeKind::Table)
            && n.meta.trashed.is_none()
            && !shown_elsewhere(s, *f)
        {
            gone.push(n.meta.title.clone());
            moves.push((*f, Some(cleis_core::now())));
        }
    }
    for f in after.difference(before) {
        if s.library
            .nodes
            .get(f)
            .is_some_and(|n| n.meta.parent == Some(page) && n.meta.trashed.is_some())
        {
            moves.push((*f, None));
        }
    }
    for (f, at) in moves {
        if let Some(n) = s.library.nodes.get_mut(&f) {
            let _ = n.doc.set_trashed(at);
            n.refresh();
        }
        save(s, f);
        s.library.resync = true;
    }
    gone
}

pub fn save(s: &mut Session, id: PageId) {
    let Some(n) = s.library.nodes.get(&id) else {
        return;
    };
    if let Err(e) = s
        .vault
        .put_page(id, n.space, cleis_core::now(), &n.doc.to_bytes())
    {
        s.toast = Some(crate::trf!("Not saved: {}", e).into());
    }
}

// ---------- the page ----------

pub fn page(s: &Session, t: &Tokens, window: &Window, cx: &mut Context<CleisApp>) -> Div {
    let ui = &s.library;
    let side = !s.prefs.library.no_sidebar;
    // Mockup 63: My Library locked shows its card in the page's place.
    let locked_view = s.part_on("library")
        && !s.part_asking
        && ui.mode == LibMode::Page
        && ((s.part_view == Some("library") && ui.open.is_none())
            || ui
                .open
                .and_then(|id| ui.nodes.get(&id))
                .is_some_and(|n| s.hides("library", n.space)));
    let org_card = (ui.open.is_none() && ui.mode == LibMode::Page)
        .then(|| super::org::pin_shown(s))
        .flatten();
    let main: AnyElement = if let Some(o) = org_card {
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .child(super::org::pin_card(o, t, window, cx))
            .into_any_element()
    } else if locked_view {
        super::parts::card(s, "My Library", t, window, cx)
    } else {
        match ui.mode {
            LibMode::Trash => trash_view(s, t, cx).into_any_element(),
            LibMode::Templates => templates_view(s, t, cx).into_any_element(),
            LibMode::Page => match ui.open.and_then(|id| ui.nodes.get(&id).map(|n| (id, n))) {
                Some((id, n)) => open_view(s, id, n, t, cx).into_any_element(),
                None => empty_view(s, t, cx).into_any_element(),
            },
        }
    };
    let status = match ui.mode {
        LibMode::Trash => crate::trf!("Library — {}", tr("Trash")),
        LibMode::Templates => crate::trf!("Library — {}", tr("Templates")),
        LibMode::Page => match ui.open {
            Some(id) => crate::trf!("Library — {}", title_of(ui, id)),
            None => tr("Library").to_owned(),
        },
    };
    let main_focus = s.main_focus.clone();
    let resizing = ui.table.resize.is_some() || ui.grid_resize.is_some();
    div()
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
            if window.focused(cx).is_none() {
                window.focus(&main_focus, cx);
            }
        })
        .when(resizing, |d| {
            d.cursor_col_resize()
                .on_mouse_move(cx.listener(|this, ev: &gpui_kit::MouseMoveEvent, _, cx| {
                    this.resize_move(f32::from(ev.position.x), cx);
                    this.grid_resize_move(f32::from(ev.position.x), cx);
                }))
                .on_mouse_up(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        this.resize_end(cx);
                        this.grid_resize_end(cx);
                    }),
                )
        })
        .child(
            div()
                .flex_1()
                .min_h_0()
                .flex()
                // Shown again, it slides in from its edge (D-161).
                .when(side, |d| {
                    d.child(crate::ui::side_in(
                        "lib-side-in",
                        false,
                        div().flex_none().h_full().child(sidebar(s, t, cx)),
                    ))
                })
                // Hidden: it slides out first (01/12/2026).
                .when_some(
                    crate::ui::leaving(s, "library").filter(|_| !side),
                    |d, since| {
                        let w = f32::from(crate::ui::panel_width(s, "library-side", SIDEBAR_W));
                        d.child(crate::ui::side_out(
                            "lib-side",
                            since,
                            false,
                            w,
                            sidebar(s, t, cx),
                        ))
                    },
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .bg(t.bg)
                        .child(main),
                )
                .when_some(options_panel(s, t, cx), |d, p| d.child(p))
                .when_some(
                    s.library
                        .history
                        .as_ref()
                        .filter(|h| s.library.open == Some(h.page))
                        .and_then(|_| super::lib_history::panel(s, t, cx)),
                    |d, p| d.child(crate::ui::side_in("lib-history-in", true, p)),
                ),
        )
        .child(status_bar(t, status, super::media_view::mini(s, t, cx)))
        .when_some(new_page_dialog(s, t, cx), |d, dlg| d.child(dlg))
        .when_some(icon_picker(s, t, cx), |d, p| d.child(p))
        // A file opened (D-157): the viewer over the Library.
        .relative()
        .children(super::lib_files::viewer(s, t, cx))
        // 08/12/2026: Ctrl+Z in the name box of a column, a view or an option just made, its
        // name not changed: the box closes and the making is taken back (the box kept it).
        .capture_action(
            cx.listener(|this, _: &gpui_kit::component::input::Undo, window, cx| {
                // A value's box opened and not typed in (a row just added): the table's Ctrl+Z.
                let cell = this.session().and_then(|s| {
                    let (row, field, input, _) = s.library.table.cell.as_ref()?;
                    Some((*row, field.clone(), input.clone()))
                });
                if let Some((row, field, input)) = cell
                    && gpui_kit::Focusable::focus_handle(input.read(cx), cx).is_focused(window)
                {
                    let now = input.read(cx).value().to_string();
                    let was = this
                        .session()
                        .and_then(|s| super::lib_table::cell_text(s, row, &field));
                    if was.as_deref() == Some(now.as_str()) {
                        cx.stop_propagation();
                        if let Some(s) = this.session() {
                            s.library.table.cell = None;
                            let f = s.main_focus.clone();
                            window.focus(&f, cx);
                        }
                        this.lib_undo(false, cx);
                    }
                    return;
                }
                let Some((what, input)) = this
                    .session()
                    .and_then(|s| s.library.table.rename.as_ref())
                    .map(|(w, i, _)| (w.clone(), i.clone()))
                else {
                    return;
                };
                if !gpui_kit::Focusable::focus_handle(input.read(cx), cx).is_focused(window) {
                    return;
                }
                let now = input.read(cx).value().trim().to_string();
                if this.rename_initial(&what) != Some(now) {
                    return;
                }
                cx.stop_propagation();
                if let Some(s) = this.session() {
                    s.library.table.rename = None;
                    let f = s.main_focus.clone();
                    window.focus(&f, cx);
                }
                this.lib_undo(false, cx);
            }),
        )
}

fn status_bar(t: &Tokens, status: String, mini: Option<AnyElement>) -> Div {
    div()
        .h(STATUSBAR_H)
        .flex_none()
        .px(px(12.))
        .flex()
        .items_center()
        .border_t_1()
        .border_color(t.line)
        .bg(t.chrome)
        .text_size(TEXT_XS)
        .text_color(t.text_muted)
        .child(div().flex_1().truncate().child(status))
        // Mockup 64e: a sound playing after its viewer closed.
        .children(mini)
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(5.))
                .child(icon("shield", 12., t.text_muted))
                .child(tr("End-to-end encryption")),
        )
}

// ---------- sidebar ----------

fn sidebar(s: &Session, t: &Tokens, cx: &mut Context<CleisApp>) -> impl IntoElement {
    // The tree's index is made for this drawing only (never kept past it).
    s.library.kids_cache.replace(None);
    let el = sidebar_tree(s, t, cx);
    s.library.kids_cache.replace(None);
    el
}

fn sidebar_tree(s: &Session, t: &Tokens, cx: &mut Context<CleisApp>) -> impl IntoElement {
    let ui = &s.library;
    let mut list = div().flex().flex_col().px(px(8.)).pb(px(8.));
    let q = cleis_core::text::fold(ui.query.trim());
    if !q.is_empty() {
        // Searching: the pages whose title holds the words, then those whose text or values
        // hold them (audit 01/12/2026: the content was not searched), flat.
        let in_content = |n: &Node| {
            n.blocks
                .iter()
                .any(|b| cleis_core::text::fold(&b.text).contains(&q))
                || n.cells.values().any(|c| match c {
                    cleis_core::library::Cell::Text(t) => cleis_core::text::fold(t).contains(&q),
                    _ => false,
                })
        };
        let mut found: Vec<(u8, PageId, &Node)> = ui
            .nodes
            .iter()
            .filter(|(id, n)| !n.meta.template && !trashed(ui, **id))
            .filter_map(|(i, n)| {
                if cleis_core::text::fold(&n.meta.title).contains(&q) {
                    Some((0, *i, n))
                } else if in_content(n) {
                    Some((1, *i, n))
                } else {
                    None
                }
            })
            .collect();
        found.sort_by_key(|(rank, _, n)| (*rank, cleis_core::text::fold(&n.meta.title)));
        let found: Vec<(PageId, &Node)> = found.into_iter().map(|(_, i, n)| (i, n)).collect();
        if found.is_empty() {
            list = list.child(
                div()
                    .px(px(8.))
                    .py(px(6.))
                    .text_size(TEXT_SM)
                    .text_color(t.text_faint)
                    .child(tr("No page found")),
            );
        }
        for (id, n) in found {
            list = list.child(node_row(s, id, 0, false, t, cx));
            // Where the words are, in the page's text or values (D-167), highlighted.
            if let Some((line, r)) = found_line(n, &q) {
                list = list.child(
                    div()
                        .id(SharedString::from(format!("lib-found-{id}")))
                        // Under the title's first letter.
                        .pl(px(50.))
                        .pr(px(8.))
                        .pb(px(4.))
                        .text_size(TEXT_XS)
                        .text_color(t.text_faint)
                        .truncate()
                        .child(gpui_kit::StyledText::new(line).with_highlights(vec![(
                            r,
                            gpui_kit::HighlightStyle {
                                color: Some(t.text),
                                font_weight: Some(gpui_kit::FontWeight::SEMIBOLD),
                                background_color: Some(t.accent_soft),
                                ..Default::default()
                            },
                        )]))
                        .test_support(),
                );
            }
        }
    } else {
        let favs: Vec<PageId> = s
            .prefs
            .library
            .favorites
            .iter()
            .filter_map(|f| f.parse().ok().map(PageId))
            .filter(|id| ui.nodes.contains_key(id) && !trashed(ui, *id))
            .collect();
        if !favs.is_empty() {
            let n = favs.len();
            list = list.child(section_head(
                s,
                "lib-sec-fav",
                t,
                "star",
                tr("Favorites"),
                None,
                n,
                cx,
            ));
            if !s.prefs.folded_sections.contains("lib-sec-fav") {
                let mut sec = div().flex().flex_col();
                for id in favs {
                    sec = sec.child(node_row(s, id, 0, true, t, cx));
                }
                list = list.child(crate::ui::unfold("lib-sec-fav-in", sec));
            }
        }
        let home = s.vault.home_space();
        for (space, name) in sections(s) {
            // Mockup 63: My Library locked: its head with a lock, its pages out of sight.
            if s.hides("library", space) {
                list = list.child(
                    div()
                        .id(SharedString::from(format!("lib-locked-{space}")))
                        .h(px(30.))
                        .px(px(8.))
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .rounded(RADIUS_SM)
                        .cursor_pointer()
                        .font_weight(W_MEDIUM)
                        .when(s.part_view == Some("library") && ui.open.is_none(), |d| {
                            d.bg(t.surface_hover)
                        })
                        .hover(|d| d.bg(t.surface_hover))
                        .child(icon("lock", 14., t.text_muted))
                        .child(name.clone())
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(s) = this.session() {
                                s.library.open = None;
                                s.library.mode = LibMode::Page;
                                // An organization's: its own card (mockup 67a).
                                match s.org_of(space).map(|o| o.m.key()) {
                                    Some(k) => {
                                        s.org_card = Some(k);
                                        s.part_view = None;
                                    }
                                    None => {
                                        s.org_card = None;
                                        s.part_view = Some("library");
                                    }
                                }
                            }
                            cx.notify();
                        }))
                        .test_support(),
                );
                continue;
            }
            let n = ui
                .nodes
                .iter()
                .filter(|(id, x)| {
                    x.space == space
                        && !x.meta.template
                        && x.meta.kind != NodeKind::Folder
                        && !trashed(ui, **id)
                        && x.meta
                            .parent
                            .and_then(|p| ui.nodes.get(&p))
                            .is_none_or(|p| p.meta.kind != NodeKind::Table)
                })
                .count();
            list = list.child(section_head(
                s,
                &format!("lib-sec-{space}"),
                t,
                if space == home { "user" } else { "users" },
                &name,
                Some(space),
                n,
                cx,
            ));
            if s.prefs
                .folded_sections
                .contains(&format!("lib-sec-{space}"))
            {
                continue;
            }
            let roots = kids_of(ui, space, None);
            let mut sec = div().flex().flex_col();
            if roots.is_empty() {
                sec = sec.child(
                    div()
                        .id(SharedString::from(format!("lib-empty-{space}")))
                        .h(px(28.))
                        .px(px(8.))
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .rounded(RADIUS_SM)
                        .cursor_pointer()
                        .text_color(t.text_faint)
                        .hover(|d| d.bg(t.surface_hover).text_color(t.text_muted))
                        .child(icon("plus", 14., t.text_faint))
                        .child(tr("New page"))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.create_blank_page(space, None, window, cx)
                        }))
                        .test_support(),
                );
            }
            // The section unfolds under its head (30/11/2026).
            sec = tree(s, space, None, 0, sec, t, cx);
            list = list.child(crate::ui::unfold(format!("lib-sec-{space}-in"), sec));
        }
    }
    let search = ui.search.as_ref().map(|(st, _)| st.clone());
    let in_trash = ui
        .nodes
        .iter()
        .filter(|(id, n)| n.meta.trashed.is_some() && !trashed_above(ui, **id))
        .count();
    let el = div()
        .id("lib-sidebar")
        .w(crate::ui::panel_width(s, "library-side", SIDEBAR_W))
        // Whole height whatever the tree (0.3.1: a short tree drew a short sidebar).
        .h_full()
        .flex_none()
        .flex()
        .flex_col()
        .border_r_1()
        .border_color(t.line)
        .map(|d| crate::ui::side_bg(d, "library", s, t))
        .on_mouse_down(
            MouseButton::Right,
            super::ctx::on_right(super::ctx::CtxTarget::Lib(None, None), cx),
        )
        // Files or folders dropped from the computer: imported (D-154).
        .drag_over::<gpui_kit::ExternalPaths>(|d, _, _, cx| {
            d.bg(crate::theme::tokens(cx).accent_soft)
        })
        .on_drop(cx.listener(|this, p: &gpui_kit::ExternalPaths, _, cx| {
            let Some(s) = this.session() else { return };
            let (space, parent) = import_place(s);
            this.import_paths(space, parent, p.paths().to_vec(), cx)
        }))
        .when_some(search, |d, st| {
            d.child(
                div()
                    .p(px(8.))
                    .pb(px(0.))
                    .child(search_box(&st, "lib-search", t, cx)),
            )
        })
        .child(
            div()
                .id("lib-tree")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .child(s.library.flip_tree.area(list)),
        )
        // As the Vault (D-154): Import, then Trash (right-click: empty it); files being
        // uploaded above them (D-157).
        .children(super::lib_files::uploads_line(s, t))
        .child(
            div()
                .flex_none()
                .p(px(8.))
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(
                    bottom_row(
                        "lib-import",
                        "upload",
                        tr("Import"),
                        None,
                        false,
                        t,
                        cx,
                        |this, cx| {
                            let Some(s) = this.session() else { return };
                            let (space, parent) = import_place(s);
                            this.import_notion_prompt(space, parent, cx)
                        },
                    )
                    .tooltip(|window, cx| {
                        gpui_kit::component::tooltip::Tooltip::new(tr(
                            "Notion export (zip), Markdown or CSV files",
                        ))
                        .build(window, cx)
                    })
                    .test_support(),
                )
                .child(
                    bottom_row(
                        "lib-trash",
                        "trash",
                        tr("Trash"),
                        (in_trash > 0).then_some(in_trash),
                        ui.mode == LibMode::Trash,
                        t,
                        cx,
                        |this, cx| this.lib_mode(LibMode::Trash, cx),
                    )
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(|this, ev: &gpui_kit::MouseDownEvent, window, cx| {
                            cx.stop_propagation();
                            this.open_ctx(super::ctx::CtxTarget::LibTrash, ev.position, window, cx)
                        }),
                    )
                    .test_support(),
                ),
        );
    crate::ui::resizable(
        el,
        crate::ui::PanelDrag {
            key: "library-side",
            right: false,
            min: 180.,
            max: 420.,
        },
        t,
        cx,
    )
}

/// Where an import goes: the page open (a table: beside it), or the first section.
pub fn import_place(s: &Session) -> (SpaceId, Option<PageId>) {
    let open = s
        .library
        .open
        .filter(|_| s.library.mode == LibMode::Page)
        .and_then(|o| s.library.nodes.get(&o).map(|n| (o, n)));
    match open {
        Some((o, n)) => (n.space, Some(o)),
        None => (
            sections(s)
                .first()
                .map(|x| x.0)
                .unwrap_or_else(|| s.vault.home_space()),
            None,
        ),
    }
}

/// Whether a page above this one is in the trash too (it is counted with it).
fn trashed_above(ui: &LibraryUi, id: PageId) -> bool {
    ui.nodes
        .get(&id)
        .and_then(|n| n.meta.parent)
        .is_some_and(|p| trashed(ui, p))
}

#[allow(clippy::too_many_arguments)]
fn bottom_row(
    id: &'static str,
    icon_name: &'static str,
    label: &str,
    count: Option<usize>,
    on: bool,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
    f: fn(&mut CleisApp, &mut Context<CleisApp>),
) -> gpui_kit::Stateful<Div> {
    div()
        .id(id)
        .h(CONTROL_MD)
        .px(px(8.))
        .flex()
        .items_center()
        .gap(px(8.))
        .rounded(RADIUS_MD)
        .cursor_pointer()
        .text_color(if on { t.accent_text } else { t.text_muted })
        .when(on, |d| d.bg(t.accent_soft))
        .when(!on, |d| d.hover(|d| d.bg(t.surface_hover)))
        .child(icon(
            icon_name,
            16.,
            if on { t.accent_text } else { t.text_muted },
        ))
        .child(div().flex_1().child(label.to_owned()))
        .when_some(count, |d, n| {
            d.child(
                div()
                    .text_size(TEXT_SM)
                    .text_color(t.text_faint)
                    .child(n.to_string()),
            )
        })
        .on_click(cx.listener(move |this, _, _, cx| f(this, cx)))
}

/// A section of the sidebar, as the Vault draws its own (D-154): its icon, its name, how many
/// pages it holds, "+" for a new page.
#[allow(clippy::too_many_arguments)]
fn section_head(
    s: &Session,
    id: &str,
    t: &Tokens,
    ico: &str,
    name: &str,
    space: Option<SpaceId>,
    count: usize,
    cx: &mut Context<CleisApp>,
) -> impl IntoElement {
    let folded = s.prefs.folded_sections.contains(id);
    div()
        .id(SharedString::from(id.to_owned()))
        .relative()
        .mt(px(10.))
        .h(CONTROL_MD)
        .pl(px(8.))
        .pr(px(4.))
        .flex()
        .items_center()
        .gap(px(8.))
        .rounded(RADIUS_MD)
        .font_weight(W_MEDIUM)
        .text_color(t.text)
        .child(icon(ico, 16., t.text_muted))
        // On hover, its icon becomes the arrow that folds it (D-154), as in the Vault.
        .child(super::sidebar::fold_icon(id, ico, folded, false, t, cx))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .text_ellipsis()
                .whitespace_nowrap()
                .child(name.to_owned()),
        )
        .child(
            div()
                .text_size(TEXT_SM)
                .font_weight(W_REGULAR)
                .text_color(t.text_faint)
                .child(count.to_string()),
        )
        .when_some(space, |d, space| {
            d.on_mouse_down(
                MouseButton::Right,
                super::ctx::on_right(super::ctx::CtxTarget::Lib(None, Some(space)), cx),
            )
            .child(
                icon_button(
                    SharedString::from(format!("lib-add-{space}")),
                    t,
                    "plus",
                    true,
                )
                .tooltip(|window, cx| {
                    gpui_kit::component::tooltip::Tooltip::new(tr("New page")).build(window, cx)
                })
                .on_click(cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    this.create_blank_page(space, None, window, cx)
                }))
                .test_support(),
            )
        })
        .test_support()
}

fn tree(
    s: &Session,
    space: SpaceId,
    parent: Option<PageId>,
    depth: usize,
    mut list: Div,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> Div {
    // A page's files are shown in the page (its blocks), not under it in the tree (D-157).
    let under_page = parent
        .and_then(|p| s.library.nodes.get(&p))
        .is_some_and(|n| n.meta.kind != NodeKind::Folder);
    let kids: Vec<PageId> = kids_of(&s.library, space, parent)
        .into_iter()
        .filter(|id| {
            !under_page
                || s.library
                    .nodes
                    .get(id)
                    .is_none_or(|n| n.meta.kind != NodeKind::File)
        })
        .collect();
    // A page dragged to another place glides there (30/11/2026).
    for (rank, id) in kids.into_iter().enumerate() {
        let slot = format!(
            "{space}-{}-{rank}",
            parent.map(|p| p.to_string()).unwrap_or_default()
        );
        list = list.child(s.library.flip_tree.item(
            format!("tree-{id}"),
            slot,
            node_row(s, id, depth, false, t, cx),
        ));
        // Its pages unfold under it (30/11/2026).
        if s.prefs.library.open.contains(&id.to_string()) && depth < 12 {
            list = list.child(crate::ui::unfold(
                format!("tree-kids-{id}"),
                tree(
                    s,
                    space,
                    Some(id),
                    depth + 1,
                    div().flex().flex_col(),
                    t,
                    cx,
                ),
            ));
        }
    }
    list
}

/// A page dragged in the sidebar (to put it in another page or folder).
#[derive(Clone)]
pub struct PageDrag {
    pub id: PageId,
    pub title: String,
}

pub struct PageGhost(pub String);

impl gpui_kit::Render for PageGhost {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Audit of 09/12 (point 23): the charter's colours, as the other ghosts.
        let t = crate::theme::tokens(cx).clone();
        div()
            .px(px(8.))
            .py(px(4.))
            .rounded(RADIUS_SM)
            .bg(t.surface_raised)
            .border_1()
            .border_color(t.line_strong)
            .shadow_lg()
            .text_size(TEXT_SM)
            .text_color(t.text)
            .child(self.0.clone())
    }
}

/// The line of a page where the search's words are (its title aside): a block's text, else a
/// value of its table; the words' range in it.
pub(crate) fn found_line(n: &Node, q: &str) -> Option<(String, std::ops::Range<usize>)> {
    let snip = |text: &str| cleis_core::text::snippet(text, q, 18, 60);
    if cleis_core::text::fold(&n.meta.title).contains(q) {
        return None;
    }
    n.blocks
        .iter()
        .find_map(|b| snip(&cleis_core::inline::parse(&b.text).text))
        .or_else(|| {
            n.cells.values().find_map(|c| match c {
                cleis_core::library::Cell::Text(t) => snip(t),
                _ => None,
            })
        })
}

fn node_row(
    s: &Session,
    id: PageId,
    depth: usize,
    fav: bool,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> AnyElement {
    let ui = &s.library;
    let Some(n) = ui.nodes.get(&id) else {
        return div().into_any_element();
    };
    let has_kids = kids_of(ui, n.space, Some(id)).iter().any(|k| {
        n.meta.kind == NodeKind::Folder
            || ui
                .nodes
                .get(k)
                .is_none_or(|c| c.meta.kind != NodeKind::File)
    });
    let open = s.prefs.library.open.contains(&id.to_string());
    let selected = ui.mode == LibMode::Page && ui.open == Some(id) && !fav;
    let count = (n.meta.kind == NodeKind::Table).then(|| rows_of(ui, id).len());
    let key = if fav {
        format!("lib-fav-{id}")
    } else {
        format!("lib-node-{id}")
    };
    let group: SharedString = format!("{key}-g").into();
    if let Some((rid, input, _)) = &ui.rename
        && *rid == id
        && !fav
    {
        return div()
            .h(px(28.))
            .pl(px(8. + depth as f32 * 14.))
            .flex()
            .items_center()
            .gap(px(6.))
            .child(div().w(px(14.)))
            .child(meta_icon(t, &n.meta, 15.))
            .child(
                div().flex_1().child(
                    gpui_kit::component::input::Input::new(input)
                        .id("lib-rename")
                        .text_size(TEXT_MD),
                ),
            )
            .into_any_element();
    }
    let drop_here = ui.drop_on.filter(|(p, _, _)| *p == id).map(|(_, at, _)| at);
    let dragged = ui.drop_on.map(|(_, _, d)| d);
    let can_hold = n.meta.kind != NodeKind::Table;
    let title = title_of(ui, id);
    let row = div()
        .id(SharedString::from(key))
        .group(group.clone())
        .h(CONTROL_MD)
        .pl(px(4. + depth as f32 * 14.))
        .pr(px(8.))
        .flex()
        .items_center()
        .gap(px(4.))
        .rounded(RADIUS_MD)
        .cursor_pointer()
        .text_color(t.text_muted)
        .when(selected, |d| d.bg(t.accent_soft).text_color(t.accent_text))
        .when(!selected, |d| d.hover(|d| d.bg(t.surface_hover)))
        .relative()
        .when(drop_here == Some(DropAt::Into), |d| {
            d.border_1().border_color(t.focus)
        })
        .when(dragged == Some(id), |d| d.opacity(0.4))
        .child(
            div()
                .id(SharedString::from(format!("lib-fold-{id}")))
                .size(px(18.))
                .flex_none()
                .rounded(RADIUS_SM)
                .flex()
                .items_center()
                .justify_center()
                .hover(|d| d.bg(t.surface_active))
                // 10/12/2026: a media folder (or one of its folders) has an arrow only when it
                // holds folders; a collection always has one.
                .when(
                    has_kids
                        || (n.meta.kind == NodeKind::Folder && !n.meta.media && !in_media(ui, id)),
                    |d| {
                        d.child(icon(
                            if open { "chevron" } else { "chevronR" },
                            12.,
                            t.text_faint,
                        ))
                    },
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.toggle_node(id, cx)
                }))
                .test_support(),
        )
        .child(node_icon(ui, id, t, 16.))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .pl(px(4.))
                .child(title.clone()),
        )
        .when_some(count, |d, c| {
            d.child(
                div()
                    .text_size(TEXT_XS)
                    .text_color(t.text_faint)
                    .child(c.to_string()),
            )
        })
        .on_mouse_down(
            MouseButton::Right,
            super::ctx::on_right(super::ctx::CtxTarget::Lib(Some(id), Some(n.space)), cx),
        )
        .on_click(
            cx.listener(move |this, ev: &gpui_kit::ClickEvent, window, cx| {
                if ev.click_count() >= 2 {
                    this.start_rename(id, window, cx);
                } else {
                    this.open_page(id, window, cx);
                    // Del / Backspace now aim at it (08/12/2026), the keyboard on the list.
                    if let Some(s) = this.session() {
                        s.library.tree_aimed = true;
                        let f = s.main_focus.clone();
                        window.focus(&f, cx);
                    }
                }
            }),
        )
        .on_drag(
            PageDrag {
                id,
                title: title.clone(),
            },
            |d, _, _, cx| cx.new(|_| PageGhost(d.title.clone())),
        )
        .drag_over::<PageDrag>(|d, _, _, _| d)
        .on_drag_move::<PageDrag>(cx.listener(
            move |this, ev: &gpui_kit::DragMoveEvent<PageDrag>, _, cx| {
                if ev.bounds.contains(&ev.event.position) {
                    let d = ev.drag(cx).id;
                    // The top quarter: above; the bottom quarter: below; between: into.
                    let y = f32::from(ev.event.position.y - ev.bounds.top())
                        / f32::from(ev.bounds.size.height).max(1.);
                    let at = if can_hold {
                        if y < 0.28 {
                            DropAt::Before
                        } else if y > 0.72 {
                            DropAt::After
                        } else {
                            DropAt::Into
                        }
                    } else if y < 0.5 {
                        DropAt::Before
                    } else {
                        DropAt::After
                    };
                    if let Some(s) = this.session()
                        && d != id
                        && s.library.drop_on != Some((id, at, d))
                    {
                        s.library.drop_on = Some((id, at, d));
                        cx.notify();
                    }
                }
            },
        ))
        .on_drop(cx.listener(move |this, d: &PageDrag, _, cx| {
            let at = this
                .session()
                .and_then(|s| s.library.drop_on)
                .filter(|(p, _, _)| *p == id)
                .map_or(DropAt::Into, |(_, a, _)| a);
            match at {
                DropAt::Into => this.move_page_into(d.id, Some(id), cx),
                DropAt::Before => this.move_page_beside(d.id, id, false, cx),
                DropAt::After => this.move_page_beside(d.id, id, true, cx),
            }
        }))
        .test_support();
    // Above or below: the page dragged is drawn where it would land (D-154).
    let ghost = |p: PageId| {
        let n = ui.nodes.get(&p);
        div()
            .h(CONTROL_MD)
            .ml(px(4. + depth as f32 * 14. + 22.))
            .px(px(6.))
            .flex()
            .items_center()
            .gap(px(6.))
            .rounded(RADIUS_MD)
            .border_1()
            .border_dashed()
            .border_color(t.focus)
            .bg(t.focus.opacity(0.06))
            .opacity(0.75)
            .text_color(t.text_muted)
            .child(page_icon(
                t,
                n.and_then(|n| n.meta.icon.as_deref()),
                n.map_or(NodeKind::Page, |n| n.meta.kind),
                16.,
            ))
            .child(div().truncate().child(title_of(ui, p)))
            .id(SharedString::from(format!("lib-ghost-{id}")))
            .on_drop(
                cx.listener(move |this, d: &PageDrag, _, cx| match drop_here {
                    Some(DropAt::Before) => this.move_page_beside(d.id, id, false, cx),
                    _ => this.move_page_beside(d.id, id, true, cx),
                }),
            )
    };
    match (drop_here, dragged) {
        (Some(DropAt::Before), Some(p)) => div()
            .flex()
            .flex_col()
            .child(ghost(p))
            .child(row)
            .into_any_element(),
        (Some(DropAt::After), Some(p)) => div()
            .flex()
            .flex_col()
            .child(row)
            .child(ghost(p))
            .into_any_element(),
        _ => row.into_any_element(),
    }
}

// ---------- the main area ----------

fn bar(s: &Session, id: Option<PageId>, t: &Tokens, cx: &mut Context<CleisApp>) -> Div {
    let ui = &s.library;
    let mut crumbs = div().flex().items_center().gap(px(6.)).min_w_0();
    if let Some(id) = id {
        let mut path = path_of(ui, id);
        path.push(id);
        let space = ui.nodes.get(&id).map(|n| n.space);
        if let Some(sp) = space
            && let Some((_, name)) = sections(s).into_iter().find(|(x, _)| *x == sp)
        {
            crumbs = crumbs.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(5.))
                    .text_color(t.text_muted)
                    .child(icon("folder", 13., t.text_muted))
                    .child(name),
            );
        }
        for (i, p) in path.iter().enumerate() {
            let p = *p;
            let last = i + 1 == path.len();
            crumbs = crumbs
                .child(div().text_color(t.text_faint).child("/"))
                .child(
                    div()
                        .id(SharedString::from(format!("lib-crumb-{p}")))
                        .flex()
                        .items_center()
                        .gap(px(5.))
                        .px(px(4.))
                        .rounded(RADIUS_SM)
                        .cursor_pointer()
                        .hover(|d| d.bg(t.surface_hover))
                        .when(!last, |d| d.text_color(t.text_muted))
                        .child(div().max_w(px(220.)).truncate().child(title_of(ui, p)))
                        .on_click(
                            cx.listener(move |this, _, window, cx| this.open_page(p, window, cx)),
                        ),
                );
        }
    }
    let edited = id.and_then(|id| ui.nodes.get(&id)).map(|n| {
        let ago = ago(n.meta.updated);
        (ago, n.meta.editor)
    });
    div()
        .h(px(40.))
        .flex_none()
        .px(px(12.))
        .flex()
        .items_center()
        .gap(px(8.))
        .border_b_1()
        .border_color(t.line)
        .child(
            icon_button("lib-side", t, "panelLeft", true)
                .tooltip(|window, cx| {
                    gpui_kit::component::tooltip::Tooltip::new(crate::trf!(
                        "Sidebar ({})",
                        super::ctx::keys("Ctrl+\\")
                    ))
                    .build(window, cx)
                })
                .on_click(cx.listener(|this, _, _, cx| this.toggle_lib_sidebar(cx)))
                .test_support(),
        )
        .child(crumbs.flex_1())
        .when_some(edited, |d, (ago, editor)| {
            d.child(
                div()
                    .text_size(TEXT_XS)
                    .text_color(t.text_faint)
                    .child(crate::trf!("Edited {}", ago)),
            )
            .when_some(editor, |d, m| {
                d.child(super::agenda::tiny_face(
                    s,
                    t,
                    &cleis_core::work::Person::Member(m),
                ))
            })
        })
        .when_some(id, |d, id| {
            // D-184: the page's width at hand, its icon showing what a click does.
            let wide = ui
                .nodes
                .get(&id)
                .filter(|n| n.meta.kind == NodeKind::Page)
                .map(|n| n.meta.wide);
            d.when_some(wide, |d, wide| {
                d.child(
                    crate::ui::width_button("lib-page-wide", t, wide)
                        .tooltip(tip(if wide {
                            tr("Standard width")
                        } else {
                            tr("Full width")
                        }))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.lib_change(id, |d| d.set_wide(!wide), cx);
                        }))
                        .test_support(),
                )
            })
        })
        .when_some(id, |d, id| {
            let space = ui.nodes.get(&id).map(|n| n.space);
            d.child(
                icon_button("lib-page-menu", t, "more", true)
                    .tooltip(tip(tr("Page")))
                    .on_mouse_down(MouseButton::Left, {
                        let target = super::ctx::CtxTarget::Lib(Some(id), space);
                        cx.listener(move |this, ev: &gpui_kit::MouseDownEvent, window, cx| {
                            cx.stop_propagation();
                            this.open_ctx(target, ev.position, window, cx)
                        })
                    })
                    .test_support(),
            )
        })
}

/// The blocks a rectangle drawn over a page touches (D-184): picked, the typing ended.
fn pick_blocks(this: &mut CleisApp, keys: Vec<String>, cx: &mut Context<CleisApp>) {
    let Some(s) = this.session() else { return };
    let Some(page) = s.library.open else { return };
    let order: Vec<String> = s
        .library
        .nodes
        .get(&page)
        .map(|n| {
            fn walk(b: &[Block], out: &mut Vec<String>) {
                for x in b {
                    out.push(x.id.clone());
                    walk(&x.children, out);
                    for tab in &x.tabs {
                        walk(&tab.children, out);
                    }
                }
            }
            let mut v = vec![];
            walk(&n.blocks, &mut v);
            v
        })
        .unwrap_or_default();
    let picked: Vec<String> = order.into_iter().filter(|b| keys.contains(b)).collect();
    if s.library.blocks_selected != picked {
        s.library.blocks_selected = picked;
        s.library.text_menu = None;
        if s.library.editing.is_some() {
            this.stop_editing(cx);
        }
    }
}

/// "5 min ago", "Nov 28".
pub fn ago(at: i64) -> String {
    let d = cleis_core::now() - at;
    if d < 60 {
        tr("just now").to_owned()
    } else if d < 3600 {
        crate::trf!("{} min ago", d / 60)
    } else if d < 86_400 {
        crate::trf!("{} h ago", d / 3600)
    } else {
        super::agenda::short_date(at.div_euclid(86_400))
    }
}

fn empty_view(s: &Session, t: &Tokens, cx: &mut Context<CleisApp>) -> Div {
    let space = sections(s).first().map(|(id, _)| *id);
    div()
        .flex_1()
        .flex()
        .flex_col()
        .child(bar(s, None, t, cx))
        .child(
            div()
                .flex_1()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(12.))
                .text_color(t.text_muted)
                .child(icon("book", 28., t.text_faint))
                .child(tr("Pages, tables and notes of the team"))
                .when_some(space, |d, space| {
                    d.child(
                        button("lib-empty-new", t, BtnKind::Primary, false)
                            .child(icon("plus", 14., t.primary_ink))
                            .child(tr("New page"))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.open_new_page(space, None, Template::Blank, window, cx)
                            }))
                            .test_support(),
                    )
                }),
        )
}

fn open_view(s: &Session, id: PageId, n: &Node, t: &Tokens, cx: &mut Context<CleisApp>) -> Div {
    let ui = &s.library;
    let table = n.meta.kind == NodeKind::Table;
    let row_of = n
        .meta
        .parent
        .and_then(|p| ui.nodes.get(&p))
        .filter(|p| p.meta.kind == NodeKind::Table);
    let head = header(s, id, n, table, t, cx);
    let body: AnyElement = if table {
        super::lib_table::table_page(s, id, n, t, cx).into_any_element()
    } else {
        let mut col = div()
            .w_full()
            .mx_auto()
            .px(px(48.))
            .pb(px(120.))
            .flex()
            .flex_col()
            .child(head);
        if let Some(tbl) = row_of {
            col = col.child(super::lib_table::properties(s, id, tbl, n, t, cx));
        }
        if n.meta.kind == NodeKind::Folder {
            col = col.child(folder_list(s, id, n, t, cx));
        } else {
            col = col.child(super::page_blocks::blocks(s, id, n, t, cx));
            // 01/12/2026: no comments unless "/" › Comments placed them; a page commented
            // before keeps them at its foot.
            if !has_comments_block(&n.blocks) && !n.doc.comments().is_empty() {
                col = col.child(super::lib_history::comments(s, id, n, false, t, cx));
            }
        }
        let space = n.space;
        // D-184: a rectangle drawn beside the blocks picks those it touches.
        crate::marquee::begin("lib");
        let scroll = div()
            .id("lib-page-scroll")
            // 10/12/2026: a block let go beside the blocks still lands where the line showed.
            .on_drop(
                cx.listener(move |this, d: &super::page_blocks::BlockDrag, _, cx| {
                    this.drop_blocks_at_line(id, d, cx)
                }),
            )
            // A click in the page: Del belongs to its blocks again.
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, _| {
                    if let Some(s) = this.session() {
                        s.library.tree_aimed = false;
                    }
                }),
            )
            .flex_1()
            .min_h_0()
            .track_scroll(&s.library.page_scroll)
            .overflow_y_scroll()
            // 14/12/2026: the web views of HTML files follow the page as it scrolls.
            .on_scroll(cx.listener(|this, _, _, cx| {
                if this
                    .session()
                    .is_some_and(|s| !s.library.files.inline_webs.is_empty())
                {
                    cx.notify();
                }
            }))
            .pt(px(28.))
            // A click on nothing ends the typing and the selection of blocks, as in Notion
            // (what is clicked inside a block stops the click before it gets here) (D-155).
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    let busy = this.session().is_some_and(|s| {
                        s.library.editing.is_some() || !s.library.blocks_selected.is_empty()
                    });
                    if busy {
                        if let Some(s) = this.session() {
                            s.library.blocks_selected.clear();
                            s.library.text_menu = None;
                        }
                        this.stop_editing(cx);
                    }
                }),
            )
            // Right-click beside the blocks: the page's menu (new page, import…) (D-154).
            .on_mouse_down(
                MouseButton::Right,
                super::ctx::on_right(super::ctx::CtxTarget::Lib(Some(id), Some(space)), cx),
            );
        let scroll = crate::marquee::area(s, scroll, "lib", t, pick_blocks, cx)
            .drag_over::<gpui_kit::ExternalPaths>(|d, _, _, cx| {
                d.bg(crate::theme::tokens(cx).accent_soft.opacity(0.4))
            })
            .on_drop(
                cx.listener(move |this, p: &gpui_kit::ExternalPaths, _, cx| {
                    this.import_paths(space, Some(id), p.paths().to_vec(), cx)
                }),
            )
            // Full width (D-168): the page follows the window; switched, it widens or narrows
            // in `MOVE_MS` (D-183: it jumped).
            .child({
                let to = if n.meta.wide {
                    s.win_w.max(PAGE_W)
                } else {
                    PAGE_W
                };
                let key = format!("lib-wide-{id}");
                let way = ui.wide_moves.track(&key, [to, 0.]);
                crate::ui::move_to(&key, col, way, |d, w, _| d.max_w(px(w)))
            })
            .test_support();
        // A folder's file chosen (D-157): its panel on the right.
        let chosen = ui.files.selected.filter(|f| {
            n.meta.kind == NodeKind::Folder
                && ui.nodes.get(f).is_some_and(|x| x.meta.parent == Some(id))
        });
        match chosen.and_then(|f| super::lib_files::file_panel(s, f, t, cx)) {
            Some(panel) => div()
                .flex_1()
                .min_h_0()
                .flex()
                .child(div().flex_1().min_w_0().flex().flex_col().child(scroll))
                .child(panel)
                .into_any_element(),
            None => scroll.into_any_element(),
        }
    };
    div()
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .child(bar(s, Some(id), t, cx))
        .child(page_in(
            format!("lib-page-{id}"),
            div()
                .flex_1()
                .min_h_0()
                .flex()
                .flex_col()
                .when(table, |d| {
                    d.child(
                        div()
                            .px(px(20.))
                            .pt(px(24.))
                            .child(header(s, id, n, true, t, cx)),
                    )
                })
                .child(body),
        ))
}

/// The icon and the title of the open page.
fn header(
    s: &Session,
    id: PageId,
    n: &Node,
    table: bool,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> Div {
    let ui = &s.library;
    let title = ui
        .title
        .as_ref()
        .filter(|(p, _, _)| *p == id)
        .map(|(_, i, _)| i.clone());
    let size = if table { 24. } else { 34. };
    let icon_el = div()
        .id("lib-page-icon")
        .flex_none()
        .rounded(RADIUS_MD)
        .p(px(4.))
        .cursor_pointer()
        .hover(|d| d.bg(t.surface_hover))
        .child(meta_icon(t, &n.meta, size))
        .on_click(cx.listener(move |this, _, window, cx| {
            this.open_icon_picker(IconFor::Page(id), window, cx)
        }))
        .test_support();
    let kicker = n
        .meta
        .parent
        .and_then(|p| ui.nodes.get(&p))
        .filter(|p| p.meta.kind == NodeKind::Table)
        .and_then(|p| {
            // "5725" above a project's name (mockup Lib-Project): its number field.
            let f = p
                .fields
                .iter()
                .find(|f| matches!(f.kind, cleis_core::library::FieldKind::Number { .. }))?;
            n.cells.get(&f.id).map(|c| c.display(&f.kind))
        });
    div()
        .flex()
        .flex_col()
        .gap(px(4.))
        .pb(px(if table { 8. } else { 16. }))
        .when_some(kicker, |d, k| {
            d.child(div().text_color(t.text_muted).child(k))
        })
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(icon_el)
                .child(div().flex_1().min_w_0().map(|d| {
                    // Mockup 75c: the title follows the page's text size.
                    let k: f32 = match n.meta.text_size.as_deref() {
                        Some("s") => 26. / 30.,
                        Some("l") => 34. / 30.,
                        _ => 1.,
                    };
                    let (big, high): (f32, f32) = if table { (26., 34.) } else { (30., 40.) };
                    let (big, high): (f32, f32) = ((big * k).round(), (high * k).round());
                    match title {
                        Some(input) => d.child(
                            gpui_kit::component::input::Input::new(&input)
                                .id("lib-title")
                                .appearance(false)
                                .text_size(px(big))
                                .line_height(px(high))
                                .font_weight(W_STRONG)
                                // Mockup 80c (D-264): a page without a title, the triangle.
                                .when(input.read(cx).value().trim().is_empty(), |i| {
                                    i.suffix(crate::ui::needed_icon(
                                        "lib-title-needed",
                                        t,
                                        "Needed: a title for the page",
                                    ))
                                }),
                        ),
                        None => d
                            .text_size(px(big))
                            .line_height(px(high))
                            .font_weight(W_STRONG)
                            .child(title_of(ui, id)),
                    }
                })),
        )
        // Under the title (D-168): the pages that point here.
        .when_some(backlinks_line(s, id, t, cx), |d, b| d.child(b))
}

/// The pages that point at `id` (D-168): a mention or a link in their text, a block shown from
/// it, a relation of their table; in title order.
pub fn backlinks(ui: &LibraryUi, id: PageId) -> Vec<PageId> {
    let key = id.to_string();
    // A page made in a page (03/12/2026): its parent shows it as a sub-page; that is not a link.
    let parent = ui.nodes.get(&id).and_then(|n| n.meta.parent);
    let mut out: Vec<PageId> = ui
        .nodes
        .iter()
        .filter(|(p, n)| {
            **p != id
                && Some(**p) != parent
                && !trashed(ui, **p)
                && !n.meta.template
                && (n.blocks.iter().any(|b| {
                    b.text.contains(&key) || b.target.as_deref().is_some_and(|t| t.contains(&key))
                }) || n
                    .cells
                    .values()
                    .any(|c| matches!(c, cleis_core::library::Cell::Pages(v) if v.contains(&id))))
        })
        .map(|(p, _)| *p)
        .collect();
    out.sort_by_key(|p| cleis_core::text::fold(&title_of(ui, *p)));
    out
}

/// Under the title: "Linked from N pages", unfolded into the pages, each one click away.
fn backlinks_line(s: &Session, id: PageId, t: &Tokens, cx: &mut Context<CleisApp>) -> Option<Div> {
    let ui = &s.library;
    let from = backlinks(ui, id);
    if from.is_empty() {
        return None;
    }
    let open = ui.backlinks_open;
    let n = from.len();
    let mut d = div().flex().flex_col().gap(px(2.)).child(
        div()
            .id("lib-backlinks")
            .flex()
            .items_center()
            .gap(px(6.))
            .h(px(24.))
            .text_size(TEXT_SM)
            .text_color(t.text_muted)
            .cursor_pointer()
            .hover(|d| d.text_color(t.text))
            .child(icon("link", 13., t.text_muted))
            .child(if n == 1 {
                tr("Linked from 1 page").to_owned()
            } else {
                crate::trf!("Linked from {} pages", n)
            })
            .child(icon(
                if open { "chevron" } else { "chevronR" },
                11.,
                t.text_faint,
            ))
            .on_click(cx.listener(|this, _, _, cx| {
                if let Some(s) = this.session() {
                    s.library.backlinks_open = !s.library.backlinks_open;
                }
                cx.notify();
            }))
            .test_support(),
    );
    if open {
        let mut list = div().flex().flex_col().pl(px(18.));
        for p in from {
            let Some(pn) = ui.nodes.get(&p) else { continue };
            list = list.child(
                div()
                    .id(SharedString::from(format!("lib-backlink-{p}")))
                    .h(px(26.))
                    .px(px(6.))
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .rounded(RADIUS_MD)
                    .text_size(TEXT_SM)
                    .cursor_pointer()
                    .hover(|d| d.bg(t.surface_hover))
                    .child(meta_icon(t, &pn.meta, 14.))
                    .child(div().truncate().child(title_of(ui, p)))
                    .on_click(cx.listener(move |this, _, window, cx| this.open_page(p, window, cx)))
                    .test_support(),
            );
        }
        d = d.child(crate::ui::unfold("lib-backlinks-in", list));
    }
    Some(d)
}

fn folder_list(s: &Session, id: PageId, n: &Node, t: &Tokens, cx: &mut Context<CleisApp>) -> Div {
    let ui = &s.library;
    let kids = children(ui, n.space, Some(id));
    let space = n.space;
    let has_files = kids.iter().any(|k| {
        ui.nodes
            .get(k)
            .is_some_and(|c| c.meta.kind == NodeKind::File)
    });
    let (modified_w, by_w) = if has_files {
        (110., 120.)
    } else {
        (140., 140.)
    };
    let mut list = div()
        .flex()
        .flex_col()
        .border_t_1()
        .border_color(t.line)
        .child(
            div()
                .h(px(32.))
                .flex()
                .items_center()
                // The rows' margins and gaps, so each heading stands over its values (D-183).
                .gap(px(12.))
                .px(px(8.))
                .text_size(TEXT_XS)
                .text_color(t.text_muted)
                .child(super::lib_files::name_col().child(tr("Name")))
                .when(has_files, |d| {
                    d.child(super::lib_files::list_col(80.).child(tr("Size")))
                })
                .child(super::lib_files::list_col(modified_w).child(tr("Modified")))
                .child(super::lib_files::list_col(by_w).child(tr("By")))
                .when(has_files, |d| {
                    d.child(super::lib_files::list_col(150.).child(tr("Used in")))
                }),
        );
    let uses = if has_files {
        super::lib_files::uses_index(s)
    } else {
        Default::default()
    };
    for k in kids {
        let Some(c) = ui.nodes.get(&k) else { continue };
        // A file (D-157): its size, where it is shown; a click chooses it, two open it.
        if c.meta.kind == NodeKind::File {
            list = list.child(super::lib_files::file_row(s, k, &uses, t, cx));
            continue;
        }
        list = list.child(
            div()
                .id(SharedString::from(format!("lib-child-{k}")))
                .h(px(36.))
                .flex()
                .items_center()
                .gap(px(12.))
                .px(px(8.))
                .border_t_1()
                .border_color(t.line)
                .cursor_pointer()
                .hover(|d| d.bg(t.surface_hover))
                .child(
                    super::lib_files::name_col()
                        .flex()
                        .items_center()
                        .gap(px(9.))
                        .font_weight(W_MEDIUM)
                        .child(meta_icon(t, &c.meta, 15.))
                        .child(div().truncate().child(title_of(ui, k))),
                )
                .when(has_files, |d| d.child(super::lib_files::list_col(80.)))
                .child(
                    super::lib_files::list_col(modified_w)
                        .text_size(TEXT_SM)
                        .text_color(t.text_muted)
                        .child(ago(c.meta.updated)),
                )
                .child(
                    super::lib_files::list_col(by_w)
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .text_size(TEXT_SM)
                        .text_color(t.text_muted)
                        .when_some(c.meta.editor.or(c.meta.author), |d, m| {
                            d.child(super::agenda::tiny_face(
                                s,
                                t,
                                &cleis_core::work::Person::Member(m),
                            ))
                            .child(div().truncate().child(
                                super::agenda::person_name(s, &cleis_core::work::Person::Member(m)),
                            ))
                        }),
                )
                .when(has_files, |d| d.child(super::lib_files::list_col(150.)))
                .on_mouse_down(
                    MouseButton::Right,
                    super::ctx::on_right(super::ctx::CtxTarget::Lib(Some(k), Some(space)), cx),
                )
                .on_click(cx.listener(move |this, _, window, cx| this.open_page(k, window, cx)))
                .test_support(),
        );
    }
    // A media folder (D-159): its files and folders as in a file browser, Grid or List.
    let media = n.meta.media;
    let body: AnyElement = if media && n.meta.folder_view != cleis_core::library::FolderView::List {
        super::lib_files::media_grid(
            s,
            id,
            super::lib_files::TileIn::Folder,
            n.meta.folder_view,
            t,
            cx,
        )
        .mt(px(4.))
        .into_any_element()
    } else {
        list.into_any_element()
    };
    div()
        .flex()
        .flex_col()
        .gap(px(12.))
        .child(
            div()
                .flex()
                .items_center()
                .flex_wrap()
                .gap(px(8.))
                .when(!media, |d| {
                    d.child(
                        button("lib-folder-new-page", t, BtnKind::Primary, true)
                            .child(icon("plus", 14., t.primary_ink))
                            .child(tr("New page"))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.open_new_page(space, Some(id), Template::Blank, window, cx)
                            }))
                            .test_support(),
                    )
                    .child(
                        button("lib-folder-new-folder", t, BtnKind::Default, true)
                            .child(icon("folder", 14., t.text))
                            .child(tr("New collection"))
                            .tooltip(tip(tr("Pages, tables and folders")))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.new_folder(space, Some(id), window, cx)
                            }))
                            .test_support(),
                    )
                })
                .child(
                    button(
                        "lib-folder-new-media",
                        t,
                        if media {
                            BtnKind::Primary
                        } else {
                            BtnKind::Default
                        },
                        true,
                    )
                    .child(icon(
                        if media { "plus" } else { "database" },
                        14.,
                        if media { t.primary_ink } else { t.text },
                    ))
                    .child(if media {
                        tr("New folder")
                    } else {
                        tr("New media folder")
                    })
                    .tooltip(tip(tr("Pictures, PDF, video, 3D")))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.new_media_folder(space, Some(id), window, cx)
                    }))
                    .test_support(),
                )
                // Files of the computer (D-157), or a drop anywhere on the folder.
                .child(
                    button("lib-folder-upload", t, BtnKind::Default, true)
                        .child(icon("upload", 14., t.text))
                        .child(tr("Upload"))
                        .tooltip(tip(tr("Files of this computer")))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.upload_prompt(
                                super::lib_files::UploadTo {
                                    space,
                                    parent: Some(id),
                                    blocks: None,
                                },
                                cx,
                            )
                        }))
                        .test_support(),
                )
                .child(
                    icon_button("lib-folder-upload-dir", t, "folderUp", true)
                        .tooltip(tip(tr("Upload a folder…")))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.upload_prompt_for(
                                super::lib_files::UploadTo {
                                    space,
                                    parent: Some(id),
                                    blocks: None,
                                },
                                true,
                                cx,
                            )
                        }))
                        .test_support(),
                )
                .when(media, |d| {
                    d.child(div().flex_1()).child(
                        div()
                            .text_size(TEXT_SM)
                            .text_color(t.text_faint)
                            .child(super::lib_files::media_summary(s, id)),
                    )
                })
                .when(media, |d| {
                    d.child(super::lib_files::media_toggle(
                        "lib-folder-view",
                        id,
                        n.meta.folder_view,
                        t,
                        cx,
                    ))
                }),
        )
        // Another display fades in (07/12/2026).
        .child(crate::ui::fade_in(
            &format!("folder-view-{id}-{:?}", n.meta.folder_view),
            div().child(body),
        ))
        .when(!media, |d| {
            d.child(
                div()
                    .id("lib-folder-drop")
                    .mt(px(16.))
                    .h(px(70.))
                    .rounded(RADIUS_LG)
                    .border_1()
                    .border_dashed()
                    .border_color(t.line_strong)
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(8.))
                    .text_color(t.text_faint)
                    .cursor_pointer()
                    .hover(|d| d.text_color(t.text_muted))
                    .child(icon("upload", 15., t.text_faint))
                    .child(tr("Drop files or folders here"))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.upload_prompt(
                            super::lib_files::UploadTo {
                                space,
                                parent: Some(id),
                                blocks: None,
                            },
                            cx,
                        )
                    }))
                    .test_support(),
            )
        })
}

fn trash_view(s: &Session, t: &Tokens, cx: &mut Context<CleisApp>) -> Div {
    let ui = &s.library;
    let mut items: Vec<(&PageId, &Node)> = ui
        .nodes
        .iter()
        .filter(|(id, n)| n.meta.trashed.is_some_and(|t| t > 0) && !trashed_above(ui, **id))
        .collect();
    items.sort_by_key(|(_, n)| std::cmp::Reverse(n.meta.trashed));
    let names = sections(s);
    let lines = items
        .iter()
        .map(|(id, n)| {
            let id = **id;
            // D-184: where it was, its section then its parents.
            let mut from: Vec<String> = names
                .iter()
                .find(|x| x.0 == n.space)
                .map(|x| vec![x.1.clone()])
                .unwrap_or_default();
            for p in n.meta.parent.map(|p| path_of(ui, p)).unwrap_or_default() {
                from.push(title_of(ui, p));
            }
            if let Some(p) = n.meta.parent {
                from.push(title_of(ui, p));
            }
            super::trash::TrashLine {
                row_id: format!("lib-trashed-{id}"),
                restore_id: format!("lib-restore-{id}"),
                purge_id: format!("lib-erase-{id}"),
                icon: meta_icon(t, &n.meta, 15.).into_any_element(),
                name: title_of(ui, id),
                from: from.join(" / "),
                deleted: n.meta.trashed,
                restore: std::rc::Rc::new(move |this, cx| this.restore_page(id, cx)),
                purge: std::rc::Rc::new(move |this, cx| this.erase_page(id, cx)),
            }
        })
        .collect();
    div()
        .flex_1()
        .flex()
        .flex_col()
        .child(bar(s, None, t, cx))
        .child(super::trash::common(
            s,
            t,
            "lib-trash-scroll",
            "lib-empty-trash",
            lines,
            crate::i18n::plural(items.len(), "{} page", "{} pages"),
            std::rc::Rc::new(|this, cx| this.ask_empty_lib_trash(cx)),
            cx,
        ))
}

fn templates_view(s: &Session, t: &Tokens, cx: &mut Context<CleisApp>) -> Div {
    let ui = &s.library;
    let mut grid = div().flex().flex_wrap().gap(px(12.));
    for tpl in Template::ALL {
        grid = grid.child(template_card(
            &format!("lib-tpl-{}", tpl.key()),
            t,
            Some(tpl.icon()),
            NodeKind::Page,
            tr_dyn(tpl.name()),
            tr_dyn(tpl.blurb()),
            false,
            cx.listener(move |this, _, window, cx| {
                if let Some(space) = this
                    .session()
                    .and_then(|s| sections(s).first().map(|x| x.0))
                {
                    this.open_new_page(space, None, tpl, window, cx)
                }
            }),
        ));
    }
    let own: Vec<(&PageId, &Node)> = ui
        .nodes
        .iter()
        .filter(|(_, n)| n.meta.template && n.meta.trashed.is_none())
        .collect();
    let mut mine = div().flex().flex_col();
    for (id, n) in &own {
        let id = **id;
        mine = mine.child(
            div()
                .id(SharedString::from(format!("lib-own-tpl-{id}")))
                .h(px(40.))
                .flex()
                .items_center()
                .gap(px(8.))
                .border_b_1()
                .border_color(t.line)
                .child(meta_icon(t, &n.meta, 15.))
                .child(div().flex_1().truncate().child(title_of(ui, id)))
                .child(
                    button(
                        SharedString::from(format!("lib-tpl-edit-{id}")),
                        t,
                        BtnKind::Ghost,
                        true,
                    )
                    .child(tr("Edit"))
                    .on_click(
                        cx.listener(move |this, _, window, cx| this.open_page(id, window, cx)),
                    )
                    .test_support(),
                )
                .child(
                    button(
                        SharedString::from(format!("lib-tpl-del-{id}")),
                        t,
                        BtnKind::DangerGhost,
                        true,
                    )
                    .child(tr("Move to trash"))
                    .on_click(cx.listener(move |this, _, _, cx| this.trash_page(id, cx)))
                    .test_support(),
                ),
        );
    }
    div()
        .flex_1()
        .flex()
        .flex_col()
        .child(bar(s, None, t, cx))
        .child(
            div()
                .id("lib-tpl-scroll")
                .flex_1()
                .overflow_y_scroll()
                .child(
                div()
                    .max_w(px(PAGE_W))
                    .mx_auto()
                    .w_full()
                    .px(px(48.))
                    .pt(px(28.))
                    .flex()
                    .flex_col()
                    .gap(px(16.))
                    .child(
                        div()
                            .text_size(px(26.))
                            .font_weight(W_STRONG)
                            .child(tr("Templates")),
                    )
                    .child(grid)
                    // The way to make one in the ⓘ, not a sentence on the page (D-183).
                    .child(
                        div()
                            .pt(px(12.))
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .text_size(TEXT_SM)
                            .font_weight(W_STRONG)
                            .text_color(t.text_muted)
                            .child(tr("Made by the team"))
                            .child(crate::ui::hint(
                                "tpl-how",
                                t,
                                tr("A page becomes a template from its menu: Save as template."),
                            )),
                    )
                    .child(if own.is_empty() {
                        div().text_color(t.text_faint).text_size(TEXT_SM).child("—")
                    } else {
                        mine
                    }),
            ),
        )
}

fn tr_dyn(s: &str) -> String {
    crate::i18n::tr_dynamic(s)
}

#[allow(clippy::too_many_arguments)]
pub fn template_card(
    id: &str,
    t: &Tokens,
    icon_key: Option<&str>,
    kind: NodeKind,
    name: String,
    blurb: String,
    on: bool,
    click: impl Fn(&gpui_kit::ClickEvent, &mut Window, &mut gpui_kit::App) + 'static,
) -> impl IntoElement {
    div()
        .id(SharedString::from(id.to_owned()))
        .w(px(184.))
        .min_h(px(92.))
        .p(px(12.))
        .flex()
        .flex_col()
        .gap(px(4.))
        .rounded(RADIUS_MD)
        .border_1()
        .border_color(if on { t.accent_text } else { t.line_strong })
        .when(on, |d| d.bg(t.accent_soft))
        .cursor_pointer()
        .hover(|d| d.bg(t.surface_hover))
        .child(page_icon(t, icon_key, kind, 18.))
        .child(div().font_weight(W_STRONG).child(name))
        .child(
            div()
                .text_size(TEXT_XS)
                .text_color(t.text_muted)
                .child(blurb),
        )
        .on_click(click)
        .test_support()
}

// ---------- New page (mockup Lib-New) ----------

/// New page's widths: compact, with the previews (D-184, mockup 55e).
const NEW_W: f32 = 460.;
const NEW_WIDE_W: f32 = 780.;

/// A template in New page's list: its icon, name and, compact, what it holds.
#[allow(clippy::too_many_arguments)]
fn template_row(
    id: &str,
    t: &Tokens,
    icon_key: Option<&str>,
    kind: NodeKind,
    name: String,
    blurb: Option<String>,
    on: bool,
    click: impl Fn(&gpui_kit::ClickEvent, &mut Window, &mut gpui_kit::App) + 'static,
) -> impl IntoElement {
    div()
        .id(SharedString::from(id.to_owned()))
        .min_h(px(if blurb.is_some() { 46. } else { 36. }))
        .px(px(10.))
        .flex()
        .items_center()
        .gap(px(10.))
        .rounded(RADIUS_MD)
        .when(on, |d| d.bg(t.accent_soft))
        .when(!on, |d| d.hover(|d| d.bg(t.surface_hover)))
        .cursor_pointer()
        .child(
            div()
                .size(px(26.))
                .flex_none()
                .rounded(RADIUS_SM)
                .bg(t.surface_active)
                .flex()
                .items_center()
                .justify_center()
                .child(page_icon(t, icon_key, kind, 15.)),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(div().truncate().child(name))
                .when_some(blurb, |d, b| {
                    d.child(
                        div()
                            .truncate()
                            .text_size(TEXT_XS)
                            .text_color(t.text_muted)
                            .child(b),
                    )
                }),
        )
        .when(on, |d| {
            d.child(
                div()
                    .text_size(TEXT_XS)
                    .text_color(t.text_faint)
                    .child(super::ctx::keys("Enter")),
            )
        })
        .on_click(click)
        .test_support()
}

/// What the template chosen makes, drawn small: its headings, lines, boxes; a table's columns
/// and views (D-184).
fn template_preview(s: &Session, np: &NewPage, t: &Tokens) -> Div {
    use cleis_core::library::BlockKind as K;
    let (icon_key, name, blurb, doc) = match np.own {
        Some(id) => (
            s.library.nodes.get(&id).and_then(|n| n.meta.icon.clone()),
            title_of(&s.library, id),
            tr("Template of the team").to_owned(),
            None,
        ),
        None => (
            Some(np.template.icon().to_owned()),
            tr_dyn(np.template.name()),
            tr_dyn(np.template.blurb()),
            Some(templates::build(
                np.template,
                PageId::new(),
                "",
                None,
                None,
                &|x| tr_dyn(x),
            )),
        ),
    };
    let bar = |w: f32| {
        div()
            .h(px(7.))
            .w(gpui_kit::relative(w))
            .flex_none()
            .rounded(px(3.))
            .bg(t.surface_active)
    };
    let label = |x: String| {
        div()
            .pt(px(6.))
            .text_size(TEXT_XS)
            .text_color(t.text_muted)
            .child(x)
    };
    let mut body = div().flex().flex_col().gap(px(6.));
    let mut lines = 0;
    let add_blocks = |body: Div, blocks: &[cleis_core::library::Block], lines: &mut usize| {
        let mut body = body;
        for b in blocks {
            if *lines > 14 {
                break;
            }
            *lines += 1;
            let w = (0.3 + (b.text.chars().count() as f32 / 60.)).min(0.9);
            body = match b.kind {
                K::H1 | K::H2 | K::H3 if !b.text.is_empty() => body.child(label(b.text.clone())),
                K::Task => body.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .child(crate::ui::tick_box(t, false))
                        .child(bar(w)),
                ),
                K::Bullet | K::Number => body.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .child(div().size(px(4.)).rounded_full().bg(t.text_faint))
                        .child(bar(w)),
                ),
                K::Divider => body.child(div().h(px(1.)).bg(t.line)),
                K::Tabs => {
                    let mut tabs = div().flex().gap(px(4.));
                    for tab in &b.tabs {
                        tabs = tabs.child(
                            div()
                                .px(px(6.))
                                .py(px(2.))
                                .rounded(RADIUS_SM)
                                .bg(t.surface_active)
                                .text_size(TEXT_XS)
                                .child(tab.title.clone()),
                        );
                    }
                    body.child(tabs)
                }
                K::Tasks => body.child(label(tr("Tasks").into())),
                K::Pages => body.child(label(tr("Pages").into())),
                K::TableView => body.child(
                    div()
                        .h(px(40.))
                        .rounded(RADIUS_SM)
                        .border_1()
                        .border_color(t.line),
                ),
                _ => body.child(bar(w)),
            };
        }
        body
    };
    if let Some(doc) = &doc {
        let fields = doc.fields();
        if fields.is_empty() {
            body = add_blocks(body, &doc.blocks(), &mut lines);
        } else {
            body = body.child(label(tr("Columns").into()));
            let mut chips = div().flex().flex_wrap().gap(px(4.));
            for f in fields {
                chips = chips.child(
                    div()
                        .px(px(6.))
                        .py(px(2.))
                        .rounded(RADIUS_SM)
                        .bg(t.surface_active)
                        .text_size(TEXT_XS)
                        .child(f.name),
                );
            }
            body = body.child(chips).child(label(tr("Views").into()));
            for v in doc.views() {
                body = body.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .text_size(TEXT_SM)
                        .child(icon(super::lib_table::view_icon(v.kind), 13., t.text_muted))
                        .child(v.name),
                );
            }
        }
        if lines == 0 && doc.fields().is_empty() {
            body = body.child(bar(0.8)).child(bar(0.6)).child(bar(0.7));
        }
    }
    div()
        .p(px(16.))
        .flex()
        .flex_col()
        .gap(px(8.))
        .rounded(RADIUS_LG)
        .border_1()
        .border_color(t.line)
        .bg(t.bg)
        .overflow_hidden()
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(page_icon(t, icon_key.as_deref(), NodeKind::Page, 16.))
                .child(div().font_weight(W_STRONG).child(name)),
        )
        .child(
            div()
                .text_size(TEXT_SM)
                .text_color(t.text_muted)
                .child(blurb),
        )
        .child(body)
}

fn new_page_dialog(s: &Session, t: &Tokens, cx: &mut Context<CleisApp>) -> Option<AnyElement> {
    let np = s.library.new_page.as_ref()?;
    if np.options.is_some() {
        return None;
    }
    let ui = &s.library;
    let mut path = np.parent.map(|p| path_of(ui, p)).unwrap_or_default();
    if let Some(p) = np.parent {
        path.push(p);
    }
    let section = sections(s)
        .into_iter()
        .find(|(x, _)| *x == np.space)
        .map(|x| x.1)
        .unwrap_or_default();
    let mut in_line = div()
        .flex()
        .items_center()
        .gap(px(6.))
        .child(icon("folder", 13., t.text_muted))
        .child(section);
    for p in path {
        in_line = in_line
            .child(div().text_color(t.text_faint).child("/"))
            .child(title_of(ui, p));
    }
    // D-184: where the page goes, an organization or Private (not for a page made in a page).
    let all = sections(s);
    let can_pick = np.embed.is_none() && all.len() > 1;
    let orgs: Vec<SpaceId> = s
        .org_tabs()
        .into_iter()
        .filter_map(|(k, _)| super::agenda_org::calendar_of(s, &k))
        .collect();
    let in_picker = div()
        .relative()
        .child(
            div()
                .id("lib-new-in")
                .h(CONTROL_SM)
                .px(px(6.))
                .ml(px(-6.))
                .rounded(RADIUS_SM)
                .flex()
                .items_center()
                .gap(px(6.))
                .child(in_line)
                .when(can_pick, |d| {
                    d.cursor_pointer()
                        .hover(|d| d.bg(t.surface_hover))
                        .child(icon("chevron", 12., t.text_muted))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(cx.listener(|this, _, _, cx| this.toggle_new_page_in(cx)))
                })
                .test_support(),
        )
        .when(can_pick && np.pick_in, |d| {
            let mut m = menu_box(t).relative().w(px(240.));
            for (i, (sp, name)) in all.iter().enumerate() {
                let sp = *sp;
                let on = sp == np.space;
                let org = orgs.contains(&sp);
                m = m.child(
                    menu_item(
                        format!("lib-new-in-{i}"),
                        t,
                        Some(if org { "building" } else { "user" }),
                        name.clone(),
                        false,
                    )
                    .child(div().flex_1())
                    .when(on, |d| d.child(icon("check", 13., t.text_muted)))
                    .on_click(cx.listener(move |this, _, _, cx| this.new_page_in(sp, cx)))
                    .test_support(),
                );
            }
            d.child(crate::ui::popup_below_left(
                menu_in(
                    "lib-new-in-menu",
                    div()
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(m),
                ),
                CONTROL_SM,
            ))
        });
    // D-184: a compact list; widened, the list and a preview of the template chosen.
    let previews = ui.new_previews && !np.folder;
    let mut list = div().flex().flex_col().gap(px(2.));
    if !np.folder {
        for tpl in Template::ALL {
            let on = np.own.is_none() && np.template == tpl;
            list = list.child(template_row(
                &format!("lib-new-{}", tpl.key()),
                t,
                Some(tpl.icon()),
                NodeKind::Page,
                tr_dyn(tpl.name()),
                (!previews).then(|| tr_dyn(tpl.blurb())),
                on,
                cx.listener(move |this, _, _, cx| this.pick_template(tpl, None, cx)),
            ));
        }
        for (id, n) in ui
            .nodes
            .iter()
            .filter(|(_, n)| n.meta.template && n.meta.trashed.is_none())
        {
            let id = *id;
            list = list.child(template_row(
                &format!("lib-new-own-{id}"),
                t,
                n.meta.icon.as_deref(),
                n.meta.kind,
                title_of(ui, id),
                (!previews).then(|| tr("Template of the team").into()),
                np.own == Some(id),
                cx.listener(move |this, _, _, cx| {
                    this.pick_template(Template::Blank, Some(id), cx)
                }),
            ));
        }
    }
    let cards = if previews {
        div()
            .flex()
            .gap(px(14.))
            .h(px(340.))
            .child(
                div()
                    .id("lib-new-list")
                    .w(px(240.))
                    .flex_none()
                    .overflow_y_scroll()
                    .child(list),
            )
            .child(crate::ui::fade_in(
                &format!("lib-new-preview-{:?}-{:?}", np.template, np.own),
                template_preview(s, np, t).flex_1(),
            ))
            .into_any_element()
    } else {
        div()
            .id("lib-new-list")
            .max_h(px(340.))
            .overflow_y_scroll()
            .child(list)
            .into_any_element()
    };
    let has_options =
        np.own.is_none() && templates::options(np.template, "EUR", &|x| x.into()).is_some();
    let icon_now = np.icon.clone().or_else(|| {
        (!np.folder && np.own.is_none() && np.template != Template::Blank)
            .then(|| np.template.icon().to_owned())
    });
    let dialog = dialog_box(t)
        .w_full()
        .id("lib-new-dialog")
        .when(np.pick_in, |d| {
            d.on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| this.toggle_new_page_in(cx)),
            )
        })
        .child(
            div()
                .flex()
                .items_center()
                .child(
                    div()
                        .flex_1()
                        .text_size(TEXT_LG)
                        .font_weight(W_STRONG)
                        .child(if np.media {
                            tr("New media folder")
                        } else if np.folder {
                            tr("New collection")
                        } else {
                            tr("New page")
                        }),
                )
                .when(!np.folder, |d| {
                    d.child(
                        crate::ui::width_button("lib-new-expand", t, previews)
                            .tooltip(tip(if previews {
                                tr("Hide previews")
                            } else {
                                tr("Show previews")
                            }))
                            .on_click(cx.listener(|this, _, _, cx| this.toggle_new_previews(cx)))
                            .test_support(),
                    )
                })
                .child(
                    icon_button("lib-new-close", t, "x", true)
                        .tooltip(tip(tr("Close")))
                        .on_click(cx.listener(|this, _, _, cx| this.close_new_page(cx)))
                        .test_support(),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(
                    div()
                        .id("lib-new-icon")
                        .size(px(40.))
                        .flex_none()
                        .rounded(RADIUS_MD)
                        .border_1()
                        .border_color(t.line_strong)
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(|d| d.bg(t.surface_hover))
                        .child(page_icon(
                            t,
                            icon_now.as_deref(),
                            if np.folder {
                                NodeKind::Folder
                            } else {
                                NodeKind::Page
                            },
                            20.,
                        ))
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.open_icon_picker(IconFor::NewPage, window, cx)
                        }))
                        .test_support(),
                )
                .child(
                    div().flex_1().child(
                        gpui_kit::component::input::Input::new(&np.name)
                            .id("lib-new-name")
                            .text_size(TEXT_LG),
                    ),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(12.))
                .text_size(TEXT_SM)
                .child(div().w(px(80.)).text_color(t.text_muted).child(tr("In")))
                .child(in_picker),
        )
        .when(!np.folder, |d| {
            d.child(
                div()
                    .text_size(TEXT_XS)
                    .font_weight(W_STRONG)
                    .text_color(t.text_muted)
                    .child(tr("Start from")),
            )
            .child(cards)
        })
        .child(
            div()
                .flex()
                .justify_end()
                .gap(px(8.))
                .child(
                    button("lib-new-cancel", t, BtnKind::Default, false)
                        .child(tr("Cancel"))
                        .on_click(cx.listener(|this, _, _, cx| this.close_new_page(cx)))
                        .test_support(),
                )
                .child(
                    button("lib-new-go", t, BtnKind::Primary, false)
                        .child(if has_options {
                            tr("Next: options")
                        } else {
                            tr("Create")
                        })
                        .on_click(cx.listener(move |this, _, window, cx| {
                            if has_options {
                                this.new_page_options(cx)
                            } else {
                                this.create_new_page(window, cx)
                            }
                        }))
                        .test_support(),
                ),
        );
    Some(
        deferred(crate::ui::drop_in(
            scrim(t)
                .id("lib-new-scrim")
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(menu_in("lib-new-dialog-in", {
                    let w = if previews { NEW_WIDE_W } else { NEW_W };
                    let way = ui.wide_moves.track("lib-new-w", [w, 0.]);
                    div().child(crate::ui::move_to(
                        "lib-new-w",
                        div().child(dialog.test_support()),
                        way,
                        |d, w, _| d.w(px(w)),
                    ))
                })),
        ))
        .with_priority(1)
        .into_any_element(),
    )
}

/// The options of a table template, on the right (mockup Lib-Templates).
fn options_panel(s: &Session, t: &Tokens, cx: &mut Context<CleisApp>) -> Option<AnyElement> {
    let np = s.library.new_page.as_ref()?;
    let o = np.options.as_ref()?;
    let kind_label = |k: &cleis_core::library::FieldKind| -> String {
        use cleis_core::library::FieldKind as F;
        match k {
            F::Choice { options } => options
                .iter()
                .map(|o| o.label.clone())
                .collect::<Vec<_>>()
                .join(" · "),
            F::Number { .. } => tr("number").into(),
            F::Money { .. } => tr("amount").into(),
            F::Date => tr("date").into(),
            F::People => tr("members").into(),
            F::Contact => tr("contact").into(),
            F::Tasks => tr("tasks done").into(),
            F::LongText => tr("long text").into(),
            _ => tr("text").into(),
        }
    };
    let mut cols = div()
        .flex()
        .flex_col()
        .rounded(RADIUS_MD)
        .border_1()
        .border_color(t.line);
    for (i, (f, on)) in o.fields.iter().enumerate() {
        let on = *on;
        cols = cols.child(
            div()
                .id(SharedString::from(format!("lib-opt-field-{}", f.id)))
                .h(px(40.))
                .px(px(10.))
                .flex()
                .items_center()
                .gap(px(10.))
                .when(i > 0, |d| d.border_t_1().border_color(t.line))
                .cursor_pointer()
                .child(crate::ui::tick_box(t, on))
                .child(
                    div()
                        .flex_1()
                        .when(!on, |d| d.text_color(t.text_muted))
                        .child(f.name.clone()),
                )
                .child(
                    div()
                        .max_w(px(200.))
                        .truncate()
                        .text_size(TEXT_XS)
                        .text_color(t.text_faint)
                        .child(kind_label(&f.kind)),
                )
                .on_click(cx.listener(move |this, _, _, cx| this.toggle_option(0, i, cx)))
                .test_support(),
        );
    }
    let mut views = div()
        .flex()
        .flex_col()
        .rounded(RADIUS_MD)
        .border_1()
        .border_color(t.line);
    for (i, (v, on)) in o.views.iter().enumerate() {
        views = views.child(
            div()
                .id(SharedString::from(format!("lib-opt-view-{i}")))
                .h(px(36.))
                .px(px(10.))
                .flex()
                .items_center()
                .gap(px(10.))
                .when(i > 0, |d| d.border_t_1().border_color(t.line))
                .child(icon(super::lib_table::view_icon(v.kind), 14., t.text_muted))
                .child(div().flex_1().child(v.name.clone()))
                .child(
                    switch(SharedString::from(format!("lib-opt-view-sw-{i}")), t, *on)
                        .on_click(cx.listener(move |this, _, _, cx| this.toggle_option(1, i, cx)))
                        .test_support(),
                ),
        );
    }
    let mut holds = div().flex().flex_wrap().gap(px(6.));
    for (i, (k, on)) in o.row_blocks.iter().enumerate() {
        let label = match k {
            cleis_core::library::BlockKind::Tasks => tr("Tasks"),
            _ => tr("Meeting notes"),
        };
        holds = holds.child(
            tag_toggle(
                SharedString::from(format!("lib-opt-holds-{i}")),
                t,
                label,
                *on,
            )
            .on_click(cx.listener(move |this, _, _, cx| this.toggle_option(2, i, cx)))
            .test_support(),
        );
    }
    let name = tr_dyn(np.template.name());
    Some(
        panel_in(
            "lib-options-in",
            div().h_full().flex_none().child(
                div()
                    .id("lib-options")
                    .w(px(OPTIONS_W))
                    .flex_none()
                    .flex()
                    .flex_col()
                    .border_l_1()
                    .border_color(t.line)
                    .bg(t.chrome)
                    .child(
                        div()
                            .px(px(16.))
                            .pt(px(14.))
                            .pb(px(8.))
                            .flex()
                            .items_start()
                            .child(
                                div()
                                    .flex_1()
                                    .flex()
                                    .flex_col()
                                    .child(
                                        div().text_size(TEXT_LG).font_weight(W_STRONG).child(name),
                                    )
                                    .child(
                                        div().text_size(TEXT_XS).text_color(t.text_muted).child(
                                            tr("Template options · change them later in the table"),
                                        ),
                                    ),
                            )
                            .child(
                                icon_button("lib-opt-close", t, "x", true)
                                    .tooltip(tip(tr("Close")))
                                    .on_click(cx.listener(|this, _, _, cx| this.close_new_page(cx)))
                                    .test_support(),
                            ),
                    )
                    .child(
                        div()
                            .id("lib-opt-scroll")
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scroll()
                            .px(px(16.))
                            .flex()
                            .flex_col()
                            .gap(px(8.))
                            .child(opt_label(t, tr("Columns")))
                            .child(cols)
                            .child(opt_label(t, tr("Views")))
                            .child(views)
                            .when(np.template == Template::ProjectTable, |d| {
                                d.child(opt_label(t, tr("Each project page holds")))
                                    .child(holds)
                            })
                            .child(div().h(px(12.))),
                    )
                    .child(
                        div()
                            .p(px(12.))
                            .border_t_1()
                            .border_color(t.line)
                            .flex()
                            .justify_end()
                            .gap(px(8.))
                            .child(
                                button("lib-opt-back", t, BtnKind::Default, false)
                                    .child(tr("Back"))
                                    .on_click(cx.listener(|this, _, _, cx| this.options_back(cx)))
                                    .test_support(),
                            )
                            .child(
                                button("lib-opt-create", t, BtnKind::Primary, false)
                                    .child(tr("Create the table"))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.create_new_page(window, cx)
                                    }))
                                    .test_support(),
                            ),
                    )
                    .test_support(),
            ),
        )
        .into_any_element(),
    )
}

fn opt_label(t: &Tokens, s: &str) -> Div {
    div()
        .pt(px(8.))
        .text_size(TEXT_XS)
        .font_weight(W_STRONG)
        .text_color(t.text_muted)
        .child(s.to_owned())
}

// ---------- icons (mockup Lib-Wiki) ----------

fn icon_picker(s: &Session, t: &Tokens, cx: &mut Context<CleisApp>) -> Option<AnyElement> {
    let p = s.library.picker.as_ref()?;
    let q = p.query.read(cx).value().to_string();
    let mut body = div().flex().flex_wrap().gap(px(2.));
    if p.cleis {
        let fq = cleis_core::text::fold(q.trim());
        for name in crate::ui::cleis_icons()
            .iter()
            .filter(|n| fq.is_empty() || cleis_core::text::fold(n).contains(&fq))
        {
            let key = format!("cleis:{name}");
            body = body.child(
                div()
                    .id(SharedString::from(format!("lib-ico-{name}")))
                    .size(px(34.))
                    .rounded(RADIUS_SM)
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(|d| d.bg(t.surface_hover))
                    .child(icon(name, 18., t.text_muted))
                    .on_click(
                        cx.listener(move |this, _, _, cx| this.pick_icon(Some(key.clone()), cx)),
                    )
                    .test_support(),
            );
        }
    }
    let (lines, heads) = if p.cleis {
        (vec![], vec![])
    } else {
        emoji_lines(s, &q)
    };
    let tone = s.prefs.library.skin_tone;
    let n = lines.len();
    let grid = gpui_kit::uniform_list(
        "lib-emoji-grid",
        n,
        cx.processor(
            move |this: &mut CleisApp, range: std::ops::Range<usize>, _window, cx| {
                let t = this.tokens(cx).clone();
                let Some(s) = this.session() else {
                    return vec![];
                };
                let q = s
                    .library
                    .picker
                    .as_ref()
                    .map(|p| p.query.read(cx).value().to_string())
                    .unwrap_or_default();
                let (lines, _) = emoji_lines(s, &q);
                range
                    .filter_map(|r| {
                        let line = lines.get(r)?.clone();
                        Some(match line {
                            EmojiLine::Head(name) => div()
                                .w_full()
                                .h(px(34.))
                                .flex()
                                .items_end()
                                .pb(px(4.))
                                .px(px(4.))
                                .text_size(TEXT_XS)
                                .font_weight(W_STRONG)
                                .text_color(t.text_muted)
                                .child(name)
                                .into_any_element(),
                            EmojiLine::Row(v) => {
                                let mut row = div().w_full().h(px(34.)).flex();
                                for (j, e) in v.into_iter().enumerate() {
                                    let key = format!("emoji:{e}");
                                    row = row.child(
                                        div()
                                            .id(SharedString::from(format!(
                                                "lib-emoji-{}",
                                                r * PER_LINE + j
                                            )))
                                            .size(px(34.))
                                            .rounded(RADIUS_SM)
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .cursor_pointer()
                                            .text_size(px(20.))
                                            .hover(|d| d.bg(t.surface_hover))
                                            .child(e)
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.pick_icon(Some(key.clone()), cx)
                                            }))
                                            .test_support(),
                                    );
                                }
                                row.into_any_element()
                            }
                        })
                    })
                    .collect()
            },
        ),
    )
    .track_scroll(&p.scroll)
    .h(px(320.))
    .w_full();
    // The categories, as in Windows' emoji panel: a click goes to one.
    let mut cats = div().flex().items_center().gap(px(2.));
    for (k, line) in heads {
        let (name, e) = super::emoji::CATEGORIES[k];
        let handle = p.scroll.clone();
        cats = cats.child(
            div()
                .id(SharedString::from(format!("lib-emoji-cat-{k}")))
                .size(px(30.))
                .rounded(RADIUS_SM)
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .text_size(px(17.))
                .hover(|d| d.bg(t.surface_hover))
                .child(e)
                .tooltip(move |window, cx| {
                    gpui_kit::component::tooltip::Tooltip::new(tr(name)).build(window, cx)
                })
                .on_click(move |_, _, _| {
                    handle.scroll_to_item_strict(line, gpui_kit::ScrollStrategy::Top)
                })
                .test_support(),
        );
    }
    // Skin tones: the hand shows the one chosen; a click offers the six.
    const HANDS: [&str; 6] = ["✋", "✋🏻", "✋🏼", "✋🏽", "✋🏾", "✋🏿"];
    let tones = div()
        .relative()
        .child(
            div()
                .id("lib-emoji-tone")
                .size(px(30.))
                .rounded(RADIUS_SM)
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .text_size(px(17.))
                .hover(|d| d.bg(t.surface_hover))
                .child(HANDS[(tone as usize).min(5)])
                .tooltip(|window, cx| {
                    gpui_kit::component::tooltip::Tooltip::new(tr("Skin tone")).build(window, cx)
                })
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Some(p) = this.session().and_then(|s| s.library.picker.as_mut()) {
                        p.tones_open = !p.tones_open;
                    }
                    cx.notify();
                }))
                .test_support(),
        )
        .when(p.tones_open, |d| {
            let mut m = div()
                .absolute()
                .top(px(34.))
                .right_0()
                .occlude()
                .p(px(4.))
                .flex()
                .gap(px(2.))
                .bg(t.surface_raised)
                .border_1()
                .border_color(t.line_strong)
                .rounded(RADIUS_MD)
                .shadow_lg();
            for (i, h) in HANDS.iter().enumerate() {
                m = m.child(
                    div()
                        .id(SharedString::from(format!("lib-emoji-tone-{i}")))
                        .size(px(30.))
                        .rounded(RADIUS_SM)
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .text_size(px(17.))
                        .when(i == tone as usize, |d| d.bg(t.accent_soft))
                        .hover(|d| d.bg(t.surface_hover))
                        .child(*h)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(s) = this.session() {
                                s.prefs.library.skin_tone = i as u8;
                                if let Some(p) = s.library.picker.as_mut() {
                                    p.tones_open = false;
                                }
                                let _ = s.vault.set_preferences(&mut s.prefs);
                            }
                            cx.notify();
                        }))
                        .test_support(),
                );
            }
            d.child(m)
        });
    let seg = segmented(
        "lib-ico-kind",
        t,
        // D-184: Cleis icons first, and open by default.
        &[tr("Cleis icons"), tr("Emoji")],
        usize::from(!p.cleis),
    );
    let panel = menu_box(t)
        .w(px(372.))
        .p(px(10.))
        .gap(px(8.))
        .id("lib-icon-picker")
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(
                    div()
                        .id("lib-ico-seg")
                        .child(seg)
                        .on_click(cx.listener(|this, _, _, cx| this.toggle_icon_kind(cx)))
                        .test_support(),
                )
                .child(div().flex_1())
                .child(
                    div()
                        .id("lib-ico-remove")
                        .text_size(TEXT_SM)
                        .text_color(t.accent_text)
                        .cursor_pointer()
                        .child(tr("Remove"))
                        .on_click(cx.listener(|this, _, _, cx| this.pick_icon(None, cx)))
                        .test_support(),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .child(
                    div()
                        .flex_1()
                        .child(search_box(&p.query, "lib-ico-search", t, cx)),
                )
                .when(!p.cleis, |d| d.child(tones)),
        )
        .when(!p.cleis, |d| {
            d.child(grid).child(
                div()
                    .pt(px(4.))
                    .border_t_1()
                    .border_color(t.line)
                    .child(cats),
            )
        })
        .when(p.cleis, |d| {
            d.child(
                div()
                    .id("lib-ico-grid")
                    .max_h(px(300.))
                    .overflow_y_scroll()
                    .child(body),
            )
        });
    Some(
        deferred(crate::ui::drop_in(
            div()
                .id("lib-ico-layer")
                .absolute()
                .inset_0()
                .occlude()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        if let Some(s) = this.session() {
                            s.library.picker = None;
                        }
                        cx.notify();
                    }),
                )
                .flex()
                .items_center()
                .justify_center()
                .child(menu_in(
                    "lib-icon-picker",
                    div().relative().child(
                        panel
                            .relative()
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .test_support(),
                    ),
                )),
        ))
        .with_priority(3)
        .into_any_element(),
    )
}

// ---------- actions ----------

impl CleisApp {
    /// Reads the pages once the vault is open.
    pub fn load_library(&mut self) {
        let Some(s) = self.session() else { return };
        if s.library.loaded {
            return;
        }
        s.library.loaded = true;
        let now = cleis_core::now();
        let mut trimmed = vec![];
        for (id, space, bytes) in s.vault.pages().unwrap_or_default() {
            if let Ok(mut doc) = PageDoc::from_bytes(id, &bytes) {
                // D-173: versions older than 90 days dropped once 50 changes are that old.
                if doc
                    .trim_history(now, HISTORY_KEPT_DAYS * 86_400, 50)
                    .unwrap_or(false)
                {
                    trimmed.push(id);
                }
                s.library.nodes.insert(id, Node::new(space, doc));
            }
        }
        for id in trimmed {
            save(s, id);
        }
        take_merges(s);
        if s.library.open.is_none() {
            s.library.open = s
                .prefs
                .library
                .last
                .as_deref()
                .and_then(|l| l.parse().ok())
                .map(PageId)
                .filter(|id| s.library.nodes.contains_key(id));
        }
    }

    /// The boxes of the Library need the window: made at the next frame.
    pub fn ensure_library(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // The calendar shows a task's page: the pages are read as soon as the vault is open.
        self.load_library();
        self.ensure_comment_box(window, cx);
        // An organization's section is its calendar space: an admin opening the Library makes
        // it for everyone, once.
        let missing: Vec<String> = match self.session() {
            Some(s) if s.tab == crate::app::Tab::Library => s
                .org_tabs()
                .into_iter()
                .map(|(k, _)| k)
                .filter(|k| {
                    super::agenda_org::calendar_of(s, k).is_none()
                        && !s.library.asked_sections.contains(k)
                })
                .collect(),
            _ => vec![],
        };
        for k in missing {
            if let Some(s) = self.session() {
                s.library.asked_sections.insert(k.clone());
            }
            self.ensure_calendar(&k, cx);
        }
        let Some(s) = self.session() else { return };
        if s.tab != crate::app::Tab::Library {
            return;
        }
        if s.library.search.is_none() {
            let start = s.library.query.clone();
            let st = cx.new(|cx| InputState::new(window, cx).placeholder(tr("Search")));
            if !start.is_empty() {
                st.update(cx, |i, cx| i.set_value(start, window, cx));
            }
            let sub = cx.subscribe_in(&st, window, |this, input, ev: &InputEvent, _, cx| {
                if let InputEvent::Change = ev {
                    let q = input.read(cx).value().to_string();
                    if let Some(s) = this.session() {
                        s.library.query = q;
                    }
                    cx.notify();
                }
            });
            if let Some(s) = self.session() {
                s.library.search = Some((st, sub));
            }
        }
        let Some(s) = self.session() else { return };
        // The open page's title box.
        let want = s.library.open.filter(|_| s.library.mode == LibMode::Page);
        if s.library.title.as_ref().map(|x| x.0) != want {
            s.library.title = None;
            if let Some(id) = want
                && let Some(n) = s.library.nodes.get(&id)
            {
                let text = n.meta.title.clone();
                let st = cx.new(|cx| InputState::new(window, cx).placeholder(tr("Untitled")));
                st.update(cx, |i, cx| i.set_value(text, window, cx));
                let sub = cx.subscribe_in(
                    &st,
                    window,
                    move |this, input, ev: &InputEvent, window, cx| match ev {
                        InputEvent::Change => {
                            let v = input.read(cx).value().to_string();
                            this.lib_change(id, |d| d.set_title(&v), cx);
                        }
                        InputEvent::PressEnter { .. } => this.focus_first_block(id, window, cx),
                        _ => {}
                    },
                );
                if let Some(s) = self.session() {
                    s.library.title = Some((id, st, sub));
                }
            }
        }
        if let Some(s) = self.session()
            && s.library.focus_title
            && let Some((_, input, _)) = &s.library.title
        {
            let input = input.clone();
            s.library.focus_title = false;
            input.update(cx, |i, cx| i.focus(window, cx));
        }
        let Some(s) = self.session() else { return };
        if let Some((id, input, _)) = &s.library.title {
            // Renamed elsewhere (a sync, the sidebar) while the box is not being typed in.
            let id = *id;
            let input = input.clone();
            if let Some(n) = s.library.nodes.get(&id) {
                let want = n.meta.title.clone();
                if !input.read(cx).focus_handle(cx).is_focused(window)
                    && input.read(cx).value().as_ref() != want
                {
                    input.update(cx, |i, cx| i.set_value(want, window, cx));
                }
            }
        }
        let Some(s) = self.session() else { return };
        if std::mem::take(&mut s.library.resync)
            && let Some(e) = &s.library.editing
            && let Some(b) = s
                .library
                .nodes
                .get(&e.page)
                .and_then(|n| n.doc.block(&e.block))
            && e.rich.to_source() != b.text
        {
            // Changed elsewhere (another device, Ctrl+Z): the box shows it, the cursor keeps its
            // place in the words around it.
            let input = e.input.clone();
            let rich = cleis_core::inline::Rich::from_source(&b.text);
            let new = rich.text();
            let (old, cur) = {
                let st = input.read(cx);
                (st.value().to_string(), st.cursor())
            };
            let common = old
                .bytes()
                .zip(new.bytes())
                .take_while(|(a, b)| a == b)
                .count();
            let at = if cur <= common {
                cur
            } else {
                (cur as isize + new.len() as isize - old.len() as isize).max(0) as usize
            };
            let mut at = at.min(new.len());
            while !new.is_char_boundary(at) {
                at -= 1;
            }
            if let Some(e) = s.library.editing.as_mut() {
                e.rich = rich.clone();
            }
            let t = crate::theme::tokens(cx).clone();
            input.update(cx, |i, cx| {
                if old != new {
                    i.set_value(new.clone(), window, cx);
                    i.set_selected_range(at..at, cx);
                }
                i.set_decorations(super::page_blocks::decorations(&rich, &t), cx);
            });
        }
        super::page_blocks::ensure_inputs(self, window, cx);
        super::lib_table::ensure_inputs(self, window, cx);
    }

    /// Runs a change on a page, then keeps it: who and when, the cache, the vault.
    /// A change of a page, a step of its own for Ctrl+Z (D-155).
    pub fn lib_change<T>(
        &mut self,
        id: PageId,
        f: impl FnOnce(&PageDoc) -> Result<T, cleis_core::library::PageError>,
        cx: &mut Context<Self>,
    ) -> Option<T> {
        self.lib_edit(id, true, f, cx)
    }

    /// Text typed in a page: grouped with the typing around it for Ctrl+Z.
    pub fn lib_type<T>(
        &mut self,
        id: PageId,
        f: impl FnOnce(&PageDoc) -> Result<T, cleis_core::library::PageError>,
        cx: &mut Context<Self>,
    ) -> Option<T> {
        self.lib_edit(id, false, f, cx)
    }

    pub fn lib_edit<T>(
        &mut self,
        id: PageId,
        step: bool,
        f: impl FnOnce(&PageDoc) -> Result<T, cleis_core::library::PageError>,
        cx: &mut Context<Self>,
    ) -> Option<T> {
        let s = self.session()?;
        let space = s.library.nodes.get(&id)?.space;
        let by = me(s, space);
        {
            let lib = &mut s.library;
            let doc = &lib.nodes.get(&id)?.doc;
            let u = lib
                .undo
                .entry(id)
                .or_insert_with(|| cleis_core::library::UndoKeeper::new(doc));
            u.begin(step);
        }
        let steps = s.library.undo.get(&id).map_or(0, |u| u.steps());
        let folders = folder_targets(s, id);
        let n = s.library.nodes.get_mut(&id)?;
        let out = f(&n.doc);
        if out.is_ok() {
            n.doc.touch(by);
        }
        if let Some(u) = s.library.undo.get_mut(&id) {
            u.end();
            if u.steps() > steps {
                let lib = &mut s.library;
                let tag = lib.undo_batch.unwrap_or_else(|| {
                    lib.undo_tag += 1;
                    lib.undo_tag
                });
                lib.undo_order.push((id, tag));
                lib.redo_order.clear();
                if lib.undo_order.len() > 500 {
                    lib.undo_order.remove(0);
                }
            }
        }
        let out = match out {
            Ok(v) => v,
            Err(e) => {
                s.toast = Some(crate::trf!("Not saved: {}", e).into());
                cx.notify();
                return None;
            }
        };
        let n = s.library.nodes.get_mut(&id)?;
        n.refresh();
        save(s, id);
        files_follow(s, id);
        let gone = folders_follow(s, id, &folders);
        if let Some(name) = gone.first() {
            s.toast = Some(crate::trf!("{} moved to the trash · Ctrl+Z to undo", name).into());
        }
        cx.notify();
        Some(out)
    }

    pub fn lib_mode(&mut self, mode: LibMode, cx: &mut Context<Self>) {
        if let Some(s) = self.session() {
            s.library.mode = mode;
            s.library.editing = None;
        }
        cx.notify();
    }

    pub fn open_page(&mut self, id: PageId, window: &mut Window, cx: &mut Context<Self>) {
        // A file (D-157): the viewer, over the page shown.
        let file = self
            .session()
            .and_then(|s| s.library.nodes.get(&id))
            .is_some_and(|n| n.meta.kind == NodeKind::File);
        if file {
            if let Some(s) = self.session() {
                s.tab = crate::app::Tab::Library;
            }
            self.open_file(id, cx);
            return;
        }
        let Some(s) = self.session() else { return };
        // Files left by blocks removed before 0.3.1: to the trash.
        files_follow(s, id);
        s.tab = crate::app::Tab::Library;
        s.library.mode = LibMode::Page;
        s.library.open = Some(id);
        s.library.editing = None;
        s.library.slash = None;
        s.library.table.cell = None;
        s.library.blocks_selected.clear();
        // The pages above it unfold, so it shows in the tree.
        for p in path_of(&s.library, id) {
            s.prefs.library.open.insert(p.to_string());
        }
        s.prefs.library.last = Some(id.to_string());
        let _ = s.vault.set_preferences(&mut s.prefs);
        if let Some(n) = s.library.nodes.get(&id) {
            s.library
                .undo
                .entry(id)
                .or_insert_with(|| cleis_core::library::UndoKeeper::new(&n.doc));
        }
        let focus = s.main_focus.clone();
        window.focus(&focus, cx);
        cx.notify();
    }

    pub fn toggle_node(&mut self, id: PageId, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let k = id.to_string();
        if !s.prefs.library.open.remove(&k) {
            s.prefs.library.open.insert(k);
        }
        let _ = s.vault.set_preferences(&mut s.prefs);
        cx.notify();
    }

    pub fn toggle_lib_sidebar(&mut self, cx: &mut Context<Self>) {
        if self.session().is_some_and(|s| !s.prefs.library.no_sidebar) {
            self.mark_leaving("library", cx);
        }
        self.update_prefs(|p| p.library.no_sidebar = !p.library.no_sidebar, cx);
    }

    pub fn toggle_favorite(&mut self, id: PageId, cx: &mut Context<Self>) {
        let k = id.to_string();
        self.update_prefs(
            |p| {
                if let Some(i) = p.library.favorites.iter().position(|f| *f == k) {
                    p.library.favorites.remove(i);
                } else {
                    p.library.favorites.push(k);
                }
            },
            cx,
        );
    }

    pub fn open_new_page(
        &mut self,
        space: SpaceId,
        parent: Option<PageId>,
        template: Template,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_new(space, parent, template, false, window, cx);
    }

    /// A collection (pages, tables, folders); in a media folder, another media folder.
    pub fn new_folder(
        &mut self,
        space: SpaceId,
        parent: Option<PageId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let in_media = self
            .session()
            .and_then(|s| parent.and_then(|p| s.library.nodes.get(&p)))
            .is_some_and(|n| n.meta.media);
        if in_media {
            return self.new_media_folder(space, parent, window, cx);
        }
        self.open_new(space, parent, Template::Blank, true, window, cx);
    }

    /// A media folder (D-159): files only, shown as tiles.
    pub fn new_media_folder(
        &mut self,
        space: SpaceId,
        parent: Option<PageId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_new(space, parent, Template::Blank, true, window, cx);
        if let Some(np) = self.session().and_then(|s| s.library.new_page.as_mut()) {
            np.media = true;
            np.icon = Some("cleis:image".into());
        }
        cx.notify();
    }

    fn open_new(
        &mut self,
        space: SpaceId,
        parent: Option<PageId>,
        template: Template,
        folder: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // A row of a table is not a place for pages: they go beside the table.
        let parent = {
            let Some(s) = self.session() else { return };
            parent.and_then(|p| {
                let n = s.library.nodes.get(&p)?;
                if n.meta.kind == NodeKind::Table {
                    n.meta.parent
                } else {
                    Some(p)
                }
            })
        };
        let name = cx.new(|cx| {
            InputState::new(window, cx).placeholder(if folder {
                tr("Name")
            } else {
                tr("Untitled")
            })
        });
        let sub = cx.subscribe_in(&name, window, |this, _, ev: &InputEvent, window, cx| {
            if let InputEvent::PressEnter { .. } = ev {
                let opts = this
                    .session()
                    .and_then(|s| s.library.new_page.as_ref())
                    .is_some_and(|n| {
                        n.own.is_none()
                            && templates::options(n.template, "EUR", &|x| x.into()).is_some()
                    });
                if opts {
                    this.new_page_options(cx);
                } else {
                    this.create_new_page(window, cx);
                }
            }
        });
        name.update(cx, |i, cx| i.focus(window, cx));
        let Some(s) = self.session() else { return };
        s.ctx = None;
        s.library.new_menu = false;
        s.library.new_page = Some(NewPage {
            space,
            parent,
            template,
            own: None,
            name,
            icon: None,
            folder,
            options: None,
            embed: None,
            media: false,
            pick_in: false,
            stay: false,
            _sub: sub,
        });
        cx.notify();
    }

    /// The "In" line of New page: open or close its menu.
    pub fn toggle_new_page_in(&mut self, cx: &mut Context<Self>) {
        if let Some(np) = self.session().and_then(|s| s.library.new_page.as_mut()) {
            np.pick_in = !np.pick_in;
        }
        cx.notify();
    }

    /// The "In" menu of New page: the page goes at the top of another section.
    pub fn new_page_in(&mut self, space: SpaceId, cx: &mut Context<Self>) {
        if let Some(np) = self.session().and_then(|s| s.library.new_page.as_mut()) {
            if np.space != space {
                np.space = space;
                np.parent = None;
            }
            np.pick_in = false;
        }
        cx.notify();
    }

    /// Right-click › New page (or its Blank page): a blank page at once, its title to type.
    pub fn create_blank_page(
        &mut self,
        space: SpaceId,
        parent: Option<PageId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_new(space, parent, Template::Blank, false, window, cx);
        self.create_new_page(window, cx);
        if let Some(s) = self.session() {
            s.library.editing = None;
            s.library.focus_title = true;
        }
    }

    /// A template's table views with no table yet (the Project page's): a Project Table is
    /// made under the page for each, with its usual columns, and shown there (D-154).
    pub fn make_missing_tables(&mut self, page: PageId, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let Some(n) = s.library.nodes.get(&page) else {
            return;
        };
        let space = n.space;
        let empty: Vec<String> = every_block(&n.blocks)
            .into_iter()
            .filter(|b| b.kind == cleis_core::library::BlockKind::TableView && b.target.is_none())
            .map(|b| b.id.clone())
            .collect();
        for block in empty {
            let Some(s) = self.session() else { return };
            let cur = s.prefs.currency.clone();
            let opts = templates::options(Template::ProjectTable, &cur, &|x| tr_dyn(x));
            let id = PageId::new();
            let d = templates::build(
                Template::ProjectTable,
                id,
                &tr_dyn("Projects"),
                Some(page),
                opts.as_ref(),
                &|x| tr_dyn(x),
            );
            if let Some(m) = me(s, space) {
                let _ = d.set_author(m);
                d.touch(Some(m));
            }
            let view = d.views().first().map(|v| v.id.clone());
            s.library.nodes.insert(id, Node::new(space, d));
            save(s, id);
            let key = cleis_core::library::Target::Page(id).key();
            self.lib_change(
                page,
                |d| {
                    d.set_target(&block, Some(&key))?;
                    d.set_view(&block, view.as_deref())
                },
                cx,
            );
        }
    }

    /// Right-click › New page › a template (D-154): made at once with its usual options; its
    /// columns, labels and views are changed later in the table's settings.
    pub fn create_from_template(
        &mut self,
        space: SpaceId,
        parent: Option<PageId>,
        tpl: Template,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_new(space, parent, tpl, false, window, cx);
        self.new_page_options(cx);
        self.create_new_page(window, cx);
    }

    /// "/" › Page or Folder (30/11/2026): made under the page, named in the box that opens,
    /// its link where "/" was typed.
    pub fn new_embedded_page(
        &mut self,
        page: PageId,
        block: &str,
        folder: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(space) = self
            .session()
            .and_then(|s| s.library.nodes.get(&page))
            .map(|n| n.space)
        else {
            return;
        };
        self.open_new(space, Some(page), Template::Blank, folder, window, cx);
        if let Some(np) = self.session().and_then(|s| s.library.new_page.as_mut()) {
            np.embed = Some((page, block.to_owned()));
        }
    }

    /// "/" › Media folder (D-159): its name, then the folder made under the page and its files
    /// shown in it as tiles.
    pub fn new_embedded_media(
        &mut self,
        page: PageId,
        block: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.new_embedded_page(page, block, true, window, cx);
        if let Some(np) = self.session().and_then(|s| s.library.new_page.as_mut()) {
            np.media = true;
            np.icon = Some("cleis:image".into());
        }
        cx.notify();
    }

    /// A media folder shown as tiles or as a list (D-159).
    pub fn set_folder_list(&mut self, folder: PageId, list: bool, cx: &mut Context<Self>) {
        self.lib_change(folder, |d| d.set_as_list(list), cx);
    }

    /// Mockup 64j: how a media folder shows its files.
    pub fn set_folder_view(
        &mut self,
        folder: PageId,
        v: cleis_core::library::FolderView,
        cx: &mut Context<Self>,
    ) {
        self.lib_change(folder, |d| d.set_folder_view(v), cx);
    }

    /// "/" › Project table or Social media planning: the table made under the page and shown
    /// in it.
    pub fn new_embedded_table(
        &mut self,
        page: PageId,
        block: &str,
        tpl: Template,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(space) = self
            .session()
            .and_then(|s| s.library.nodes.get(&page))
            .map(|n| n.space)
        else {
            return;
        };
        self.open_new(space, Some(page), tpl, false, window, cx);
        if let Some(np) = self.session().and_then(|s| s.library.new_page.as_mut()) {
            np.embed = Some((page, block.to_owned()));
        }
        // Made at once (D-154): its columns are changed afterwards in its settings.
        self.new_page_options(cx);
        self.create_new_page(window, cx);
    }

    pub fn pick_template(&mut self, tpl: Template, own: Option<PageId>, cx: &mut Context<Self>) {
        if let Some(np) = self.session().and_then(|s| s.library.new_page.as_mut()) {
            np.template = tpl;
            np.own = own;
            np.icon = None;
        }
        cx.notify();
    }

    /// New page: the templates' previews shown or not (kept for the session).
    pub fn toggle_new_previews(&mut self, cx: &mut Context<Self>) {
        if let Some(s) = self.session() {
            s.library.new_previews = !s.library.new_previews;
        }
        cx.notify();
    }

    pub fn close_new_page(&mut self, cx: &mut Context<Self>) {
        if let Some(s) = self.session() {
            s.library.new_page = None;
        }
        cx.notify();
    }

    pub fn new_page_options(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let currency = s.prefs.currency.clone();
        if let Some(np) = s.library.new_page.as_mut() {
            np.options = templates::options(np.template, &currency, &|x| tr_dyn(x));
        }
        cx.notify();
    }

    pub fn options_back(&mut self, cx: &mut Context<Self>) {
        if let Some(np) = self.session().and_then(|s| s.library.new_page.as_mut()) {
            np.options = None;
        }
        cx.notify();
    }

    /// Ticks a column, a view or what each row holds (`which`: 0, 1, 2).
    pub fn toggle_option(&mut self, which: u8, i: usize, cx: &mut Context<Self>) {
        if let Some(o) = self
            .session()
            .and_then(|s| s.library.new_page.as_mut())
            .and_then(|n| n.options.as_mut())
        {
            match which {
                0 => {
                    if let Some(x) = o.fields.get_mut(i) {
                        x.1 = !x.1;
                    }
                }
                1 => {
                    if let Some(x) = o.views.get_mut(i) {
                        x.1 = !x.1;
                    }
                }
                _ => {
                    if let Some(x) = o.row_blocks.get_mut(i) {
                        x.1 = !x.1;
                    }
                }
            }
        }
        cx.notify();
    }

    /// Makes the page of the New page dialog, and opens it.
    pub fn create_new_page(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let Some(np) = s.library.new_page.take() else {
            return;
        };
        let typed = np.name.read(cx).value().trim().to_owned();
        let id = PageId::new();
        let title =
            if typed.is_empty() && np.own.is_none() && !np.folder && np.template != Template::Blank
            {
                tr_dyn(np.template.name())
            } else {
                typed
            };
        let doc = if np.folder {
            let d = PageDoc::new(id, NodeKind::Folder, &title, np.parent);
            if let Some(i) = &np.icon {
                let _ = d.set_icon(Some(i));
            }
            if np.media {
                let _ = d.set_media(true);
            }
            d
        } else if let Some(src) = np.own.and_then(|o| s.library.nodes.get(&o)) {
            let title = if title.is_empty() {
                src.meta.title.clone()
            } else {
                title
            };
            match src.doc.copy_as(id, &title, np.parent) {
                Ok(d) => d,
                Err(e) => {
                    s.toast = Some(crate::trf!("Not saved: {}", e).into());
                    cx.notify();
                    return;
                }
            }
        } else {
            let d = templates::build(
                np.template,
                id,
                &title,
                np.parent,
                np.options.as_ref(),
                &|x| tr_dyn(x),
            );
            if let Some(i) = &np.icon {
                let _ = d.set_icon(Some(i));
            }
            d
        };
        let _ = doc.set_template(false);
        // Last among its neighbours.
        let last = children(&s.library, np.space, np.parent)
            .last()
            .and_then(|l| s.library.nodes.get(l))
            .map(|n| n.meta.order);
        let _ = doc.set_order(cleis_core::library::order_between(last, None));
        if let Some(m) = me(s, np.space) {
            let _ = doc.set_author(m);
            doc.touch(Some(m));
        }
        // 08/12/2026: made as if in the trash, then taken out by a step of its own (as a new
        // row, D-184): Ctrl+Z takes the new page back, Ctrl+Y brings it again. Not from "/",
        // whose block already does it (D-183).
        let fresh = np.embed.is_none();
        if fresh {
            let _ = doc.set_trashed(Some(0));
        }
        // A blank page's first line is made with it (audit of 09/12: made after, it was the
        // first thing Ctrl+Z took away, and the page stayed).
        if !np.folder && doc.blocks().is_empty() && doc.meta_info().kind == NodeKind::Page {
            let _ = doc.insert(
                cleis_core::library::Place::End,
                &cleis_core::library::Block::new(BlockKind::Text, ""),
            );
        }
        s.library.nodes.insert(id, Node::new(np.space, doc));
        if let Some(p) = np.parent {
            s.prefs.library.open.insert(p.to_string());
        }
        save(s, id);
        // 13/12/2026 (user's request, replacing 03/12): a page made in a page shows in it as
        // its link, one line (icon and title), after what the page holds; one Ctrl+Z takes
        // both back.
        let host = np.parent.filter(|p| {
            fresh
                && s.library
                    .nodes
                    .get(p)
                    .is_some_and(|n| n.meta.kind == NodeKind::Page)
        });
        if fresh {
            self.lib_batch(|a| {
                a.lib_edit(id, true, |d| d.set_trashed(None), cx);
                if let Some(h) = host {
                    a.link_in_page(h, id, cx);
                }
            });
            // Its name box is gone: the keys (Ctrl+Z) go to the Library again.
            if let Some(s) = self.session() {
                let f = s.main_focus.clone();
                window.focus(&f, cx);
            }
        }
        self.make_missing_tables(id, cx);
        let Some(s) = self.session() else { return };
        let _ = &s;
        let made_kind = s.library.nodes.get(&id).map(|n| n.meta.kind);
        // A page made in a page from the tree's "+" or a right-click is not linked in its
        // parent's text (03/12/2026, user's request; was a link at its end, 30/11/2026): it is
        // under it in the tree. "/" › Page still puts its link where "/" was typed.
        if let Some((host, block)) = np.embed.clone() {
            if let Some(s) = self.session() {
                s.library.made_from.push((host, block.clone(), id));
            }
            // Shown in the page it was made from, which stays open: a table as a view of it, a
            // page or a folder as its link.
            let key = cleis_core::library::Target::Page(id).key();
            if made_kind != Some(NodeKind::Table) {
                // A media folder shows its files there (D-159); a page or a folder, its link.
                let kind = if np.media {
                    BlockKind::Folder
                } else {
                    BlockKind::Link
                };
                self.lib_change(
                    host,
                    |d| {
                        d.set_text(&block, "")?;
                        d.set_kind(&block, kind)?;
                        d.set_target(&block, Some(&key))
                    },
                    cx,
                );
                self.add_block_after(host, &block, BlockKind::Text, true, window, cx);
                return;
            }
            let Some(s) = self.session() else { return };
            let view = s
                .library
                .nodes
                .get(&id)
                .and_then(|n| n.views.first().map(|v| v.id.clone()));
            self.lib_change(
                host,
                |d| {
                    d.set_text(&block, "")?;
                    d.set_kind(&block, cleis_core::library::BlockKind::TableView)?;
                    d.set_target(&block, Some(&key))?;
                    d.set_view(&block, view.as_deref())
                },
                cx,
            );
            self.add_block_after(
                host,
                &block,
                cleis_core::library::BlockKind::Text,
                true,
                window,
                cx,
            );
            return;
        }
        if np.stay {
            cx.notify();
            return;
        }
        self.open_page(id, window, cx);
        // A blank page starts with a line to type in.
        let blank = self
            .session()
            .and_then(|s| s.library.nodes.get(&id))
            .is_some_and(|n| n.meta.kind == NodeKind::Page && n.blocks.is_empty());
        if blank && !np.folder {
            self.focus_first_block(id, window, cx);
        }
    }

    pub fn start_rename(&mut self, id: PageId, window: &mut Window, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let Some(n) = s.library.nodes.get(&id) else {
            return;
        };
        let text = n.meta.title.clone();
        let st = cx.new(|cx| InputState::new(window, cx));
        st.update(cx, |i, cx| {
            i.set_value(text.clone(), window, cx);
            i.set_selected_range(0..text.len(), cx);
            i.focus(window, cx);
        });
        let sub = cx.subscribe_in(
            &st,
            window,
            move |this, input, ev: &InputEvent, _, cx| match ev {
                InputEvent::PressEnter { .. } | InputEvent::Blur => {
                    let v = input.read(cx).value().trim().to_string();
                    if let Some(s) = this.session() {
                        s.library.rename = None;
                    }
                    if !v.is_empty() {
                        this.lib_change(id, |d| d.set_title(&v), cx);
                    }
                    cx.notify();
                }
                _ => {}
            },
        );
        if let Some(s) = self.session() {
            s.ctx = None;
            s.library.rename = Some((id, st, sub));
        }
        cx.notify();
    }

    /// Takes out the blocks (folder, file, table) that show `id`: in every page (it went to the
    /// trash), or only in `from` (it moved out of that page, 10/12/2026: unlinked as deleting
    /// does).
    pub fn unshow_page(&mut self, id: PageId, from: Option<PageId>, cx: &mut Context<Self>) {
        let shown: Vec<(PageId, Vec<String>)> = self
            .session()
            .map(|s| {
                let key = Target::Page(id).key();
                s.library
                    .nodes
                    .iter()
                    .filter(|(p, n)| n.meta.trashed.is_none() && from.is_none_or(|f| f == **p))
                    .filter_map(|(p, n)| {
                        // 08/12/2026: tables too (a Project Table deleted from the tree stayed in
                        // its page), and blocks in toggles or columns.
                        let ids: Vec<String> = every_block(&n.blocks)
                            .into_iter()
                            .filter(|b| {
                                matches!(
                                    b.kind,
                                    BlockKind::Folder | BlockKind::File | BlockKind::TableView
                                ) && b.target.as_deref() == Some(key.as_str())
                            })
                            .map(|b| b.id.clone())
                            .collect();
                        (!ids.is_empty()).then_some((*p, ids))
                    })
                    .collect()
            })
            .unwrap_or_default();
        for (page, ids) in shown {
            self.lib_change(
                page,
                |d| {
                    for b in &ids {
                        d.remove(b)?;
                    }
                    Ok(())
                },
                cx,
            );
        }
    }

    pub fn trash_page(&mut self, id: PageId, cx: &mut Context<Self>) {
        self.lib_change(id, |d| d.set_trashed(Some(cleis_core::now())), cx);
        // 07/12/2026 (user's request): the folders and files a page shows go out of it with
        // the item deleted from the tree (no "Folder removed" left behind); restored, a page's
        // own folder or file comes back at its end.
        self.unshow_page(id, None, cx);
        if let Some(s) = self.session() {
            s.ctx = None;
            if s.library
                .open
                .is_some_and(|o| o == id || path_of(&s.library, o).contains(&id))
            {
                s.library.open = s.library.nodes.get(&id).and_then(|n| n.meta.parent);
                s.library.editing = None;
            }
            s.toast = Some(tr("Moved to the trash").into());
        }
        cx.notify();
    }

    pub fn restore_page(&mut self, id: PageId, cx: &mut Context<Self>) {
        self.lib_change(id, |d| d.set_trashed(None), cx);
        // A file of a page comes back with a block of its own, at the end (D-157).
        // So does a media folder of a page (07/12/2026), unless the page shows it already.
        let page = self.session().and_then(|s| {
            let n = s.library.nodes.get(&id)?;
            let p = n.meta.parent?;
            let kind = match n.meta.kind {
                NodeKind::File => BlockKind::File,
                NodeKind::Folder if n.meta.media => BlockKind::Folder,
                // A page's own table comes back in it too (08/12/2026).
                NodeKind::Table => BlockKind::TableView,
                _ => return None,
            };
            let host = s.library.nodes.get(&p)?;
            let key = Target::Page(id).key();
            (host.meta.kind == NodeKind::Page
                && !every_block(&host.blocks)
                    .iter()
                    .any(|b| b.target.as_deref() == Some(key.as_str())))
            .then_some((p, kind))
        });
        if let Some((page, kind)) = page {
            let mut b = Block::new(kind, "");
            b.target = Some(Target::Page(id).key());
            self.lib_change(
                page,
                |d| d.insert(cleis_core::library::Place::End, &b).map(|_| ()),
                cx,
            );
        }
    }

    /// Erases a page for good, with the pages under it.
    /// Right-click on the Library's Trash › Empty: asked first (it cannot be undone).
    pub fn ask_empty_lib_trash(&mut self, cx: &mut Context<Self>) {
        let n = self
            .session()
            .map(|s| {
                s.library
                    .nodes
                    .iter()
                    .filter(|(id, n)| n.meta.trashed.is_some() && !trashed_above(&s.library, **id))
                    .count()
            })
            .unwrap_or(0);
        if n == 0 {
            return;
        }
        self.ask(
            crate::app::Confirm {
                title: crate::trf!(
                    "Delete {} page{} for good?",
                    n,
                    if n == 1 { "" } else { "s" }
                )
                .into(),
                body: "They are erased from this computer and cannot be restored.".into(),
                button: tr("Empty trash").into(),
                action: crate::app::ConfirmAction::EmptyLibTrash,
                alt: None,
            },
            cx,
        )
    }

    pub fn empty_lib_trash(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let ids: Vec<PageId> = s
            .library
            .nodes
            .iter()
            .filter(|(id, n)| n.meta.trashed.is_some() && !trashed_above(&s.library, **id))
            .map(|(id, _)| *id)
            .collect();
        for id in ids {
            self.erase_page(id, cx);
        }
        if let Some(s) = self.session() {
            s.toast = Some(tr("Trash emptied").into());
        }
        cx.notify();
    }

    pub fn erase_page(&mut self, id: PageId, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let mut all = vec![id];
        let mut i = 0;
        while i < all.len() {
            let p = all[i];
            all.extend(
                s.library
                    .nodes
                    .iter()
                    .filter(|(_, n)| n.meta.parent == Some(p))
                    .map(|(k, _)| *k),
            );
            i += 1;
        }
        for p in all {
            let _ = s.vault.purge_page(p);
            // A file's content goes with it (D-157).
            if s.library
                .nodes
                .get(&p)
                .is_some_and(|n| n.meta.kind == NodeKind::File)
            {
                let _ = s.vault.purge_blobs(p, 0);
            }
            s.library.nodes.remove(&p);
            s.library.undo.remove(&p);
            s.library.undo_order.retain(|x| x.0 != p);
            s.library.redo_order.retain(|x| x.0 != p);
        }
        // Its tasks stay in the calendar, without their page.
        let mut changed = vec![];
        for k in s.agenda.tasks.iter_mut() {
            if k.page.is_some_and(|p| !s.library.nodes.contains_key(&p)) {
                k.page = None;
                changed.push(k.clone());
            }
        }
        for k in changed {
            let _ = s.vault.put_task(&k);
        }
        cx.notify();
    }

    pub fn duplicate_page(&mut self, id: PageId, window: &mut Window, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let Some(n) = s.library.nodes.get(&id) else {
            return;
        };
        let new = PageId::new();
        let title = crate::trf!("{} (copy)", n.meta.title);
        let space = n.space;
        let Ok(doc) = n.doc.copy_as(new, &title, n.meta.parent) else {
            return;
        };
        let _ = doc.set_order(n.meta.order + 0.5);
        let rows = rows_of(&s.library, id);
        let mut made = vec![(new, doc)];
        // A table comes with its rows.
        for r in rows {
            if let Some(rn) = s.library.nodes.get(&r)
                && let Ok(d) = rn.doc.copy_as(PageId::new(), &rn.meta.title, Some(new))
            {
                let _ = d.set_order(rn.meta.order);
                made.push((d.id, d));
            }
        }
        // Made in the trash, then taken out as a step: Ctrl+Z puts the copy back there
        // (audit of 09/12).
        let _ = made[0].1.set_trashed(Some(0));
        for (pid, d) in made {
            s.library.nodes.insert(pid, Node::new(space, d));
            save(s, pid);
        }
        s.ctx = None;
        self.lib_edit(new, true, |d| d.set_trashed(None), cx);
        self.open_page(new, window, cx);
    }

    pub fn save_as_template(&mut self, id: PageId, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let Some(n) = s.library.nodes.get(&id) else {
            return;
        };
        let new = PageId::new();
        let space = n.space;
        let Ok(doc) = n.doc.copy_as(new, &n.meta.title, None) else {
            return;
        };
        let _ = doc.set_template(true);
        s.library.nodes.insert(new, Node::new(space, doc));
        save(s, new);
        s.ctx = None;
        s.toast = Some(tr("Saved as a template").into());
        cx.notify();
    }

    /// Puts a page into another (dropped on it in the sidebar), in the same space.
    pub fn move_page_into(&mut self, id: PageId, into: Option<PageId>, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        s.library.drop_on = None;
        let ok = match into {
            Some(p) => {
                p != id
                    && !path_of(&s.library, p).contains(&id)
                    && s.library.nodes.get(&p).map(|n| n.space)
                        == s.library.nodes.get(&id).map(|n| n.space)
                    && s.library
                        .nodes
                        .get(&p)
                        .is_some_and(|n| n.meta.kind != NodeKind::Table)
            }
            None => true,
        };
        if !ok {
            cx.notify();
            return;
        }
        if let Some(p) = into {
            s.prefs.library.open.insert(p.to_string());
        }
        let space = s.library.nodes.get(&id).map(|n| n.space);
        let last = space
            .map(|sp| children(&s.library, sp, into))
            .and_then(|c| c.last().copied())
            .and_then(|l| s.library.nodes.get(&l))
            .map(|n| n.meta.order);
        let was = s.library.nodes.get(&id).and_then(|n| n.meta.parent);
        self.lib_batch(|a| {
            a.lib_change(
                id,
                |d| {
                    d.set_parent(into)?;
                    d.set_order(cleis_core::library::order_between(last, None))
                },
                cx,
            );
            // Out of its page: the page no longer shows it.
            if let Some(w) = was.filter(|w| Some(*w) != into) {
                a.unshow_page(id, Some(w), cx);
            }
        });
    }

    /// A page dragged above or below another in the sidebar: beside it, in its folder.
    pub fn move_page_beside(
        &mut self,
        id: PageId,
        target: PageId,
        after: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(s) = self.session() else { return };
        s.library.drop_on = None;
        let (Some(me), Some(tg)) = (s.library.nodes.get(&id), s.library.nodes.get(&target)) else {
            cx.notify();
            return;
        };
        let parent = tg.meta.parent;
        if id == target
            || me.space != tg.space
            || parent.is_some_and(|p| p == id || path_of(&s.library, p).contains(&id))
        {
            cx.notify();
            return;
        }
        let sibs: Vec<PageId> = children(&s.library, tg.space, parent)
            .into_iter()
            .filter(|x| *x != id)
            .collect();
        let order =
            |p: Option<&PageId>| p.and_then(|p| s.library.nodes.get(p)).map(|n| n.meta.order);
        let i = sibs.iter().position(|x| *x == target).unwrap_or(0);
        let o = if after {
            cleis_core::library::order_between(order(sibs.get(i)), order(sibs.get(i + 1)))
        } else {
            cleis_core::library::order_between(
                i.checked_sub(1).and_then(|j| order(sibs.get(j))),
                order(sibs.get(i)),
            )
        };
        let was = me.meta.parent;
        self.lib_batch(|a| {
            a.lib_change(
                id,
                |d| {
                    d.set_parent(parent)?;
                    d.set_order(o)
                },
                cx,
            );
            if let Some(w) = was.filter(|w| Some(*w) != parent) {
                a.unshow_page(id, Some(w), cx);
            }
        });
    }

    pub fn open_icon_picker(
        &mut self,
        target: IconFor,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let st = cx.new(|cx| InputState::new(window, cx).placeholder(tr("Search")));
        st.update(cx, |i, cx| i.focus(window, cx));
        let sub = cx.subscribe_in(&st, window, |_, _, _: &InputEvent, _, cx| cx.notify());
        if let Some(s) = self.session() {
            s.ctx = None;
            s.library.picker = Some(IconPicker {
                target,
                cleis: true,
                query: st,
                scroll: gpui_kit::UniformListScrollHandle::new(),
                tones_open: false,
                _sub: sub,
            });
        }
        cx.notify();
    }

    pub fn toggle_icon_kind(&mut self, cx: &mut Context<Self>) {
        if let Some(p) = self.session().and_then(|s| s.library.picker.as_mut()) {
            p.cleis = !p.cleis;
        }
        cx.notify();
    }

    pub fn pick_icon(&mut self, icon: Option<String>, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let Some(p) = s.library.picker.take() else {
            return;
        };
        if let Some(e) = icon.as_deref().and_then(|i| i.strip_prefix("emoji:")) {
            let r = &mut s.prefs.library.recent_emoji;
            r.retain(|x| x != e);
            r.insert(0, e.to_owned());
            r.truncate(18);
            let _ = s.vault.set_preferences(&mut s.prefs);
        }
        match p.target {
            IconFor::NewPage => {
                if let Some(np) = s.library.new_page.as_mut() {
                    np.icon = icon;
                }
                cx.notify();
            }
            IconFor::Page(id) => {
                self.lib_change(id, |d| d.set_icon(icon.as_deref()), cx);
            }
            IconFor::Callout(id, block) => {
                let e = icon
                    .as_deref()
                    .and_then(|i| i.strip_prefix("emoji:"))
                    .map(str::to_owned);
                self.lib_change(id, |d| d.set_block_icon(&block, e.as_deref()), cx);
            }
        }
    }

    /// Ctrl+Z (Ctrl+Shift+Z to redo) on the open page.
    pub fn lib_undo(&mut self, redo: bool, cx: &mut Context<Self>) -> bool {
        let Some(s) = self.session() else {
            return false;
        };
        // The latest change of the Library first, whichever page; the page open when none
        // is known (its keeper made before the order was kept). The steps that share its tag
        // (one action on several pages) go with it.
        let mut done: Vec<(PageId, std::collections::HashSet<PageId>)> = vec![];
        let mut tag = None;
        loop {
            let stack = if redo {
                &mut s.library.redo_order
            } else {
                &mut s.library.undo_order
            };
            match (stack.last(), tag) {
                (None, _) => break,
                (Some((_, t)), Some(want)) if *t != want => break,
                _ => {}
            }
            let Some((p, t)) = stack.pop() else { break };
            // The folders and tables the page showed before the step (08/12/2026: taken
            // after it, they never differed, and a table or folder stayed in the trash).
            let before = folder_targets(s, p);
            let lib = &mut s.library;
            let Some(u) = lib.undo.get_mut(&p) else {
                continue;
            };
            if if redo { u.redo() } else { u.undo() } {
                if redo {
                    lib.undo_order.push((p, t));
                } else {
                    lib.redo_order.push((p, t));
                }
                tag = Some(t);
                done.push((p, before));
            }
        }
        if done.is_empty() {
            let Some(id) = s.library.open else {
                return false;
            };
            let before = folder_targets(s, id);
            let Some(u) = s.library.undo.get_mut(&id) else {
                return false;
            };
            if !(if redo { u.redo() } else { u.undo() }) {
                return false;
            }
            done.push((id, before));
        }
        for (id, folders) in done {
            if let Some(n) = s.library.nodes.get_mut(&id) {
                n.refresh();
            }
            save(s, id);
            files_follow(s, id);
            folders_follow(s, id, &folders);
            made_follow(s, id);
        }
        s.library.resync = true;
        cx.notify();
        true
    }

    /// `page`'s link put in `host`, one line, after its last block that holds something (an
    /// empty last line stays last).
    pub fn link_in_page(&mut self, host: PageId, page: PageId, cx: &mut Context<Self>) {
        let mut link = Block::new(BlockKind::Link, "");
        link.target = Some(cleis_core::library::Target::Page(page).key());
        self.lib_edit(
            host,
            true,
            |d| {
                let blocks = d.blocks();
                let place = match blocks.last() {
                    Some(l) if l.kind == BlockKind::Text && l.text.is_empty() => {
                        cleis_core::library::Place::Before(l.id.clone())
                    }
                    _ => cleis_core::library::Place::End,
                };
                d.insert(place, &link)
            },
            cx,
        );
    }

    /// Steps made by `f` on several pages, taken back by one Ctrl+Z.
    pub fn lib_batch(&mut self, f: impl FnOnce(&mut Self)) {
        if let Some(s) = self.session() {
            s.library.undo_tag += 1;
            s.library.undo_batch = Some(s.library.undo_tag);
        }
        f(self);
        if let Some(s) = self.session() {
            s.library.undo_batch = None;
        }
    }

    /// "+ New" of the top bar (and its shortcut): a page in the folder open, or in the first
    /// section.
    pub fn library_new(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let open = s.library.open.filter(|_| s.library.mode == LibMode::Page);
        let space = open
            .and_then(|o| s.library.nodes.get(&o))
            .map(|n| n.space)
            .or_else(|| sections(s).first().map(|x| x.0));
        let parent = open.filter(|o| {
            s.library
                .nodes
                .get(o)
                .is_some_and(|n| n.meta.kind == NodeKind::Folder)
        });
        if let Some(space) = space {
            self.open_new_page(space, parent, Template::Blank, window, cx);
        }
    }

    /// Keys of the Library while no box has the keyboard: F2, Ctrl+\.
    pub fn library_key(
        &mut self,
        k: &gpui_kit::Keystroke,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(s) = self.session() else {
            return false;
        };
        if s.tab != crate::app::Tab::Library {
            return false;
        }
        let m = &k.modifiers;
        let cmd = if cfg!(target_os = "macos") {
            m.platform
        } else {
            m.control
        };
        let open = s.library.open;
        // The viewer (D-157): Esc closes it, the arrows go to the files beside.
        if s.library.files.viewer.is_some() {
            // Mockup 64d: the player's keys first (← → move in the film, not to the next file).
            let media = s
                .library
                .files
                .viewer
                .as_ref()
                .is_some_and(|v| matches!(v.content, super::lib_files::Content::Media(_)));
            if media && !cmd && self.media_key(&k.key, m.shift, cx) {
                return true;
            }
            match k.key.as_str() {
                "escape" => self.close_viewer(cx),
                "left" => self.viewer_step(-1, cx),
                "right" => self.viewer_step(1, cx),
                _ => return false,
            }
            return true;
        }
        if self.selected_blocks_key(k, window, cx) {
            return true;
        }
        if self.ticked_rows_key(k, cx) {
            return true;
        }
        let Some(s) = self.session() else {
            return false;
        };
        let page_open = s.library.mode == LibMode::Page && open.is_some();
        match (k.key.as_str(), cmd) {
            ("a", true) if page_open => {
                self.select_all_blocks(window, cx);
                true
            }
            ("f2", false) => {
                if let Some(o) = open {
                    self.start_rename(o, window, cx);
                }
                open.is_some()
            }
            _ => false,
        }
    }
}

// ---------- import from Notion (D-152) ----------

/// The files of a Notion export: a zip (zips inside it too: Notion splits a large export), an
/// unpacked folder, or loose `.md` / `.csv` files. Only pages and tables are read.
pub fn notion_files(
    paths: &[std::path::PathBuf],
) -> Result<Vec<cleis_core::import_notion::File>, String> {
    use cleis_core::import_notion::File;
    // 10/12/2026: every file, the pictures and attachments a page shows included (kept only
    // when a page shows them).
    fn wanted(name: &str) -> bool {
        let base = name.rsplit(['/', '\\']).next().unwrap_or(name);
        !base.is_empty() && !base.starts_with('.') && !name.ends_with('/')
    }
    fn add(
        out: &mut Vec<File>,
        prefix: &str,
        name: &str,
        bytes: Vec<u8>,
        depth: u8,
    ) -> Result<(), String> {
        let path = if prefix.is_empty() {
            name.to_owned()
        } else {
            format!("{prefix}/{name}")
        };
        if name.to_ascii_lowercase().ends_with(".zip") {
            if depth > 3 {
                return Ok(());
            }
            let mut z =
                zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|e| e.to_string())?;
            // The zip's own name is no level of the tree: Notion's parts all start from the top.
            let base = prefix.to_owned();
            for i in 0..z.len() {
                let mut e = z.by_index(i).map_err(|e| e.to_string())?;
                let n = e.name().map_err(|e| e.to_string())?.into_owned();
                if e.is_dir() || !wanted(&n) {
                    continue;
                }
                let mut b = Vec::with_capacity(e.size() as usize);
                std::io::Read::read_to_end(&mut e, &mut b).map_err(|e| e.to_string())?;
                add(out, &base, &n, b, depth + 1)?;
            }
            return Ok(());
        }
        out.push(File { path, bytes });
        Ok(())
    }
    fn walk(out: &mut Vec<File>, dir: &std::path::Path, rel: &str) -> Result<(), String> {
        let mut entries: Vec<_> = std::fs::read_dir(dir)
            .map_err(|e| e.to_string())?
            .filter_map(Result::ok)
            .collect();
        entries.sort_by_key(|e| e.file_name());
        for e in entries {
            let name = e.file_name().to_string_lossy().into_owned();
            let p = e.path();
            let r = if rel.is_empty() {
                name.clone()
            } else {
                format!("{rel}/{name}")
            };
            if p.is_dir() {
                walk(out, &p, &r)?;
            } else if wanted(&name) {
                let b = std::fs::read(&p).map_err(|e| e.to_string())?;
                add(out, rel, &name, b, 0)?;
            }
        }
        Ok(())
    }
    let mut out = vec![];
    for p in paths {
        let name = p
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        if p.is_dir() {
            walk(&mut out, p, &name)?;
        } else if wanted(&name) {
            let b = std::fs::read(p).map_err(|e| e.to_string())?;
            add(&mut out, "", &name, b, 0)?;
        }
    }
    Ok(out)
}

impl CleisApp {
    /// Library › right-click › Import from Notion…: the export's zip (or its folder).
    pub fn import_notion_prompt(
        &mut self,
        space: SpaceId,
        parent: Option<PageId>,
        cx: &mut Context<Self>,
    ) {
        if let Some(s) = self.session() {
            s.ctx = None;
        }
        let rx = cx.prompt_for_paths(gpui_kit::PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some(tr("Import").into()),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = rx.await else {
                return;
            };
            this.update(cx, |this, cx| this.import_paths(space, parent, paths, cx))
                .ok();
        })
        .detach();
    }

    /// Files or folders dropped on the Library (or chosen): read in the background, then made
    /// pages (D-154).
    pub fn import_paths(
        &mut self,
        space: SpaceId,
        parent: Option<PageId>,
        paths: Vec<std::path::PathBuf>,
        cx: &mut Context<Self>,
    ) {
        // A Notion export (.zip), Markdown or CSV files become pages; anything else, folders
        // included, is uploaded as files (D-157), shown in the page they are dropped on.
        let pages_of = |p: &std::path::PathBuf| {
            p.is_file()
                && p.extension().is_some_and(|e| {
                    let e = e.to_string_lossy().to_ascii_lowercase();
                    e == "zip" || e == "md" || e == "csv"
                })
        };
        let (paths, files): (Vec<_>, Vec<_>) = paths.into_iter().partition(pages_of);
        let drop_at = self.session().and_then(|s| s.library.files.drop_at.take());
        if !files.is_empty() {
            // Dropped by a block: next to it, as the line showed; else at the page's end.
            let on_page = parent.and_then(|p| {
                let s = self.session()?;
                let n = s
                    .library
                    .nodes
                    .get(&p)
                    .filter(|n| n.meta.kind == NodeKind::Page)?;
                let after = match drop_at.as_ref().filter(|x| x.0 == p) {
                    Some((_, b, false)) => Some(b.clone()),
                    Some((_, b, true)) => {
                        let flat = every_block(&n.blocks);
                        match flat.iter().position(|x| &x.id == b) {
                            Some(0) => Some(String::new()),
                            Some(i) => Some(flat[i - 1].id.clone()),
                            None => None,
                        }
                    }
                    None => None,
                };
                Some((p, after))
            });
            self.upload_paths(
                super::lib_files::UploadTo {
                    space,
                    parent,
                    blocks: on_page,
                },
                files,
                cx,
            );
        }
        if paths.is_empty() {
            return;
        }
        cx.spawn(async move |this, cx| {
            let read = cx
                .background_spawn(async move { notion_files(&paths) })
                .await;
            this.update(cx, |this, cx| match read {
                Ok(files) if !files.is_empty() => this.import_notion(space, parent, &files, cx),
                Ok(_) => {
                    if let Some(s) = this.session() {
                        s.toast = Some(
                            tr("Nothing to import: a Notion export, Markdown or CSV files").into(),
                        );
                    }
                    cx.notify();
                }
                Err(e) => {
                    if let Some(s) = this.session() {
                        s.toast = Some(crate::trf!("Not imported: {}", e).into());
                    }
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// Makes the pages of an export, under `parent` in `space`, and opens the first.
    pub fn import_notion(
        &mut self,
        space: SpaceId,
        parent: Option<PageId>,
        files: &[cleis_core::import_notion::File],
        cx: &mut Context<Self>,
    ) {
        self.load_library();
        let Some(s) = self.session() else { return };
        // Pages go into a page or a folder, beside a row's table.
        let parent = parent.and_then(|p| {
            let n = s.library.nodes.get(&p)?;
            if n.meta.kind == NodeKind::Table {
                n.meta.parent
            } else {
                Some(p)
            }
        });
        // A name in a People column is a member when it is one's full name, or one's first name
        // that no other member has (09/12/2026).
        let members = super::lib_table::people_of(s, space);
        let low = |x: &str| x.trim().to_lowercase();
        let people = |n: &str| -> Option<cleis_core::MemberId> {
            let n = low(n);
            if let Some((m, _)) = members.iter().find(|(_, name)| low(name) == n) {
                return Some(*m);
            }
            let first: Vec<_> = members
                .iter()
                .filter(|(_, name)| name.split_whitespace().next().map(low) == Some(n.clone()))
                .collect();
            (first.len() == 1).then(|| first[0].0)
        };
        // A table's column of contacts already in Cleis is linked to them (10/12/2026).
        let list = &s.contacts;
        let contacts = |v: &str| cleis_core::import_notion::contact_in(v, list);
        let out = cleis_core::import_notion::import_linked(
            files,
            &|x| crate::i18n::tr_dynamic(x),
            &people,
            &contacts,
        );
        if out.pages.is_empty() {
            s.toast = Some(tr("No Notion page in this file").into());
            cx.notify();
            return;
        }
        let last = children(&s.library, space, parent)
            .last()
            .and_then(|l| s.library.nodes.get(l))
            .map(|n| n.meta.order);
        let by = me(s, space);
        let mut first = None;
        let mut top = last;
        let n = out.pages.len();
        for d in out.pages {
            let id = d.id;
            if d.meta_info().parent.is_none() {
                let _ = d.set_parent(parent);
                let o = cleis_core::library::order_between(top, None);
                let _ = d.set_order(o);
                top = Some(o);
                first.get_or_insert(id);
            }
            if let Some(m) = by {
                let _ = d.set_author(m);
                d.touch(Some(m));
            }
            s.library.nodes.insert(id, Node::new(space, d));
            save(s, id);
        }
        // 10/12/2026: the pictures and files the pages show, kept as files of their page.
        let show = super::lib_files::file_show_view(&s.prefs.library.file_show);
        for (k, a) in out.attachments.iter().enumerate() {
            let Some(f) = files.get(a.file) else { continue };
            let id = PageId::new();
            let Ok(info) = super::lib_files::store_file(s, space, id, &a.name, &f.bytes) else {
                continue;
            };
            let d = PageDoc::new_file(id, &a.name, Some(a.page), &info);
            let ty = cleis_core::library::FileType::of(&info.ext);
            let _ = d.set_icon(Some(&format!("cleis:{}", ty.icon())));
            let _ = d.set_order(k as f64);
            if let Some(m) = by {
                let _ = d.set_author(m);
                d.touch(Some(m));
            }
            s.library.nodes.insert(id, Node::new(space, d));
            save(s, id);
            if let Some(page) = s.library.nodes.get(&a.page) {
                let _ = page
                    .doc
                    .set_target(&a.block, Some(&cleis_core::library::Target::Page(id).key()));
                if ty != cleis_core::library::FileType::Image {
                    let _ = page.doc.set_view(&a.block, show.as_deref());
                }
            }
            if let Some(n) = s.library.nodes.get_mut(&a.page) {
                n.refresh();
            }
            save(s, a.page);
        }
        if let Some(p) = parent {
            s.prefs.library.open.insert(p.to_string());
        }
        s.toast = Some(crate::trf!("Imported from Notion: {} pages", n).into());
        s.library.mode = LibMode::Page;
        if let Some(f) = first {
            s.tab = crate::app::Tab::Library;
            s.library.open = Some(f);
            s.library.editing = None;
            s.prefs.library.last = Some(f.to_string());
            if let Some(n) = s.library.nodes.get(&f) {
                s.library
                    .undo
                    .entry(f)
                    .or_insert_with(|| cleis_core::library::UndoKeeper::new(&n.doc));
            }
        }
        let _ = s.vault.set_preferences(&mut s.prefs);
        cx.notify();
    }
}

/// Whether a page shows its comments in a block of its own (01/12/2026), in columns and tabs
/// too.
pub fn has_comments_block(blocks: &[cleis_core::library::Block]) -> bool {
    blocks.iter().any(|b| {
        b.kind == cleis_core::library::BlockKind::Comments
            || has_comments_block(&b.children)
            || b.tabs.iter().any(|t| has_comments_block(&t.children))
    })
}

/// Every block of a page, folded toggles and columns included.
fn every_block(items: &[Block]) -> Vec<&Block> {
    let mut v = vec![];
    for b in items {
        v.push(b);
        v.extend(every_block(&b.children));
        for t in &b.tabs {
            v.extend(every_block(&t.children));
        }
    }
    v
}
