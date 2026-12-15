//! Tables of the Library (D-128, D-145, D-151; mockups Lib-Projects, Lib-Table, Lib-Project):
//! a table's views (rows, rows by person, cards by status, the month by date), its fields and
//! values edited in place, a row's page with its values at the top, a table shown in a page.

use super::library::{Node, page_icon, rows_of, title_of};
use crate::app::{CleisApp, Session};
use crate::i18n::tr;
use crate::theme::*;
use crate::ui::*;
use cleis_core::library::{
    Block, Cell, Choice, Field, FieldKind, Filter, FilterOp, NodeKind, TITLE, Target, View,
    ViewKind, new_id,
};
use cleis_core::{MemberId, PageId};
use gpui_kit::TestSupportExt;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, Div, Entity, MouseButton, MouseDownEvent, SharedString, Subscription,
    Window, div, px,
};
use std::collections::{BTreeMap, BTreeSet};

const ROW: f32 = 39.;
/// The days the "Next 30 days" filter covers after today (mockup 68f).
const NEXT_DAYS: &str = "30";
/// The most lines a wrapped value shows in a row (mockup 68g); the rest in the row's page.
const WRAP_LINES: usize = 8;
const HEAD: f32 = 34.;
/// The margin left of the values, where a row's box is (30/11/2026).
const GUTTER: f32 = 20.;

/// What a table being worked on keeps.
#[derive(Default)]
pub struct TableUi {
    /// A value being typed: row, field, box.
    pub cell: Option<(PageId, String, Entity<InputState>, Subscription)>,
    /// A picker open under a value (choice, people, contact, date).
    pub pick: Option<Pick>,
    /// The menu of a field's header.
    pub field_menu: Option<(PageId, String)>,
    /// A field, a view or an option being renamed.
    pub rename: Option<(Renaming, Entity<InputState>, Subscription)>,
    /// Words searched in a table.
    pub search: Option<(PageId, Entity<InputState>, Subscription)>,
    /// The panel of a table's fields.
    pub settings: Option<PageId>,
    /// The menu of a table's filters; the menu adding a view; adding a field.
    pub filter_menu: Option<PageId>,
    /// A view tab's right-click menu (08/12/2026): Rename, Delete.
    pub view_ctx: Option<(PageId, String)>,
    pub view_menu: Option<PageId>,
    pub add_field: Option<PageId>,
    /// The Columns panel just closed by a click elsewhere (that click must not open it again).
    pub settings_closed: Option<(PageId, std::time::Instant)>,
    /// The month shown by each calendar view (`view id` → year, month).
    pub months: BTreeMap<String, (i64, u32)>,
    /// Groups folded (`view/group`).
    pub folded: BTreeSet<String>,
    /// A column's edge being dragged: table, field, x where it started, width then.
    pub resize: Option<(PageId, String, f32, f32)>,
    /// The sideways scroll of each table shown in a page (its block), for its bar.
    pub embed_scroll: std::cell::RefCell<BTreeMap<String, gpui_kit::ScrollHandle>>,
    /// The width each table has on screen, measured as it is drawn (08/12/2026): narrower
    /// columns are stretched to fill it (full width, a wide window).
    pub fit: std::rc::Rc<std::cell::RefCell<BTreeMap<PageId, f32>>>,
    /// The field opened in the panel of a table's fields (its name, kind, labels).
    pub set_open: Option<String>,
    /// A view's tab dragged over another: table, that view, before it (D-155).
    pub view_drop: Option<(PageId, String, bool)>,
    /// Rows ticked by their box on the left (30/11/2026): their table, the rows, the last one
    /// clicked (Shift extends from it).
    pub ticked: Option<(PageId, BTreeSet<PageId>, Option<PageId>)>,
    /// Request of 15/12/2026, 12:52: boxes swept with the button held tick (or untick, as the
    /// first one did) every row passed over: the table and what they become.
    pub tick_drag: Option<(PageId, bool, PageId)>,
    /// Rows copied (Ctrl+C on ticked rows): pasted into another table by Ctrl+V.
    pub row_clip: Vec<PageId>,
    /// Mockup 82b: the company of a contact field clicked (row, field, name): its contacts.
    pub company: Option<(PageId, String, String)>,
    /// Mockup 82c: the row whose link to the same project elsewhere is open.
    pub same_open: Option<PageId>,
    /// What a right-click in a table aimed at (mockups 68c to 68e): the menu is the ctx's.
    pub ctx: Option<TableCtx>,
    /// The sideways scroll of each table's tabs (the wheel moves them too).
    pub views_scroll: std::cell::RefCell<BTreeMap<PageId, gpui_kit::ScrollHandle>>,
    /// The filter's "Views ▸" open (its tabs, ticked to show).
    pub views_sub: Option<PageId>,
    /// Its "Past" group unfolded (mockup 69a).
    pub views_past: bool,
}

/// What a right-click in a table aimed at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TableAt {
    /// A value of a row (68d).
    Cell,
    /// A label in a value (68c).
    Label,
    /// The space under the rows (68d).
    Void,
    /// A board's group, its label (68e).
    Group,
    /// A day of a calendar view (68e).
    Day,
}

/// A right-click in a table: its table and view, and the value, label, row or day aimed at.
#[derive(Clone, Debug, Default)]
pub struct TableCtx {
    pub table: Option<PageId>,
    pub view: Option<String>,
    pub field: Option<String>,
    pub option: Option<String>,
    pub row: Option<PageId>,
    pub day: Option<i64>,
}

/// The rows of `table` ticked.
fn ticked_in(ui: &TableUi, table: PageId) -> Option<&BTreeSet<PageId>> {
    ui.ticked
        .as_ref()
        .filter(|(t, set, _)| *t == table && !set.is_empty())
        .map(|(_, set, _)| set)
}

/// The box that ticks a row (or, in the head, all of them).
fn tick_box(t: &Tokens, on: bool, some: bool) -> Div {
    crate::ui::tick_box_some(t, on, some)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Renaming {
    Field(PageId, String),
    View(PageId, String),
    Option(PageId, String, String),
}

pub struct Pick {
    pub row: PageId,
    pub field: String,
    pub query: Entity<InputState>,
    pub _sub: Subscription,
    /// The month shown by a date picker.
    pub month: (i64, u32),
}

pub fn view_icon(k: ViewKind) -> &'static str {
    match k {
        ViewKind::Table => "table",
        ViewKind::Board => "kanban",
        ViewKind::Calendar => "calendar",
        ViewKind::Gallery => "grid",
        ViewKind::List => "list",
        ViewKind::Timeline => "columns",
    }
}

pub fn field_icon(k: &FieldKind) -> &'static str {
    match k {
        FieldKind::Title => "file",
        FieldKind::Text | FieldKind::LongText => "text",
        FieldKind::Number { .. } => "hash",
        FieldKind::Money { .. } => "euro",
        FieldKind::Date => "calendar",
        FieldKind::Choice { .. } => "list",
        FieldKind::People => "users",
        FieldKind::Contact => "user",
        FieldKind::Checkbox => "checkbox",
        FieldKind::Url => "chain",
        FieldKind::Formula { .. } => "sigma",
        FieldKind::Tasks => "check",
        FieldKind::Multi { .. } => "tabs",
        FieldKind::Email => "mail",
        FieldKind::Phone => "phone",
        FieldKind::Created => "clock",
        FieldKind::Edited => "pen",
        FieldKind::Relation { .. } => "link",
        FieldKind::Rollup { .. } => "sigma",
        FieldKind::AutoId { .. } => "hash",
    }
}

fn default_width(k: &FieldKind) -> f32 {
    match k {
        FieldKind::Title => 230.,
        FieldKind::Number { .. }
        | FieldKind::Tasks
        | FieldKind::Checkbox
        | FieldKind::AutoId { .. } => 80.,
        FieldKind::Date => 100.,
        FieldKind::Money { .. } | FieldKind::Formula { .. } => 110.,
        FieldKind::Choice { .. } => 130.,
        FieldKind::Multi { .. } | FieldKind::Relation { .. } => 190.,
        FieldKind::Created | FieldKind::Edited => 140.,
        FieldKind::Rollup { .. } => 110.,
        FieldKind::People => 110.,
        FieldKind::Contact => 150.,
        FieldKind::LongText => 360.,
        _ => 170.,
    }
}

/// How much the columns are stretched so that a table fills the width it is given (08/12/2026,
/// user's request: in full width, the columns take the whole screen); 1 when they are wider.
/// 10/12/2026 (user's request): once its columns are sized by hand (every one shown has its
/// width), a table keeps them as they are.
fn stretch(ui: &TableUi, table: PageId, fields: &[&Field]) -> f32 {
    let sum: f32 = fields.iter().map(|f| width_of(ui, table, f)).sum();
    let room = ui.fit.borrow().get(&table).copied().unwrap_or(0.) - 40. - GUTTER - 4.;
    let sized = !fields.is_empty() && fields.iter().all(|f| f.width.is_some());
    if sized || ui.resize.is_some() || sum <= 0. || room <= sum {
        1.
    } else {
        room / sum
    }
}

/// Measures the width a table is given (see `stretch`); drawn over its area.
fn measure_fit(ui: &TableUi, table: PageId) -> impl IntoElement {
    let fit = ui.fit.clone();
    gpui_kit::canvas(
        move |b, window, _| {
            let w = f32::from(b.size.width);
            let mut m = fit.borrow_mut();
            if m.get(&table).is_none_or(|o| (o - w).abs() > 1.) {
                m.insert(table, w);
                window.refresh();
            }
        },
        |_, _, _, _| {},
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

fn width_of(ui: &TableUi, table: PageId, f: &Field) -> f32 {
    if let Some((t, id, x0, w0)) = &ui.resize
        && *t == table
        && *id == f.id
    {
        let _ = x0;
        return *w0;
    }
    f.width
        .map(f32::from)
        .unwrap_or_else(|| default_width(&f.kind))
}

/// The kinds offered when adding a field, with their names.
pub const KINDS: &[(&str, &str)] = &[
    ("text", "Text"),
    ("long_text", "Long text"),
    ("number", "Number"),
    ("money", "Amount"),
    ("date", "Date"),
    ("choice", "Choice"),
    ("people", "People"),
    ("contact", "Contact"),
    ("checkbox", "Checkbox"),
    ("url", "Link"),
    ("formula", "Formula"),
    ("tasks", "Tasks done"),
    ("multi", "Tags"),
    ("email", "E-mail"),
    ("phone", "Phone"),
    ("relation", "Relation"),
    ("rollup", "Rollup"),
    ("created", "Created"),
    ("edited", "Last edited"),
    ("auto_id", "ID"),
];

fn kind_from(key: &str, currency: &str) -> FieldKind {
    match key {
        "long_text" => FieldKind::LongText,
        "number" => FieldKind::Number { decimals: 0 },
        "money" => FieldKind::Money {
            currency: currency.to_owned(),
        },
        "date" => FieldKind::Date,
        "choice" => FieldKind::Choice { options: vec![] },
        "people" => FieldKind::People,
        "contact" => FieldKind::Contact,
        "checkbox" => FieldKind::Checkbox,
        "url" => FieldKind::Url,
        "formula" => FieldKind::Formula {
            expr: String::new(),
        },
        "tasks" => FieldKind::Tasks,
        "multi" => FieldKind::Multi { options: vec![] },
        "email" => FieldKind::Email,
        "phone" => FieldKind::Phone,
        "relation" => FieldKind::Relation { table: None },
        "rollup" => FieldKind::Rollup {
            relation: String::new(),
            field: String::new(),
            how: cleis_core::library::Rollup::Count,
        },
        "created" => FieldKind::Created,
        "edited" => FieldKind::Edited,
        "auto_id" => FieldKind::AutoId {
            prefix: String::new(),
        },
        _ => FieldKind::Text,
    }
}

/// The view of a table shown: the one picked last, or its first.
pub fn current_view<'a>(s: &Session, table: PageId, n: &'a Node) -> Option<&'a View> {
    let want = s.prefs.library.views.get(&table.to_string());
    want.and_then(|w| n.views.iter().find(|v| &v.id == w))
        .or_else(|| n.views.first())
}

/// The rows a view shows: filtered, searched, sorted.
pub fn view_rows(s: &Session, table: PageId, n: &Node, v: Option<&View>) -> Vec<PageId> {
    let ui = &s.library;
    let mut rows = rows_of(ui, table);
    let q = ui
        .table
        .search
        .as_ref()
        .filter(|(t, _, _)| *t == table)
        .map(|(_, i, _)| i.clone());
    let words = q.map(|_| String::new());
    let _ = words;
    if let Some(v) = v {
        // Filters on the same field: any of them; on different fields: all.
        let mut by_field: BTreeMap<&str, Vec<&Filter>> = BTreeMap::new();
        let today = super::agenda::today();
        for f in &v.filters {
            by_field.entry(f.field.as_str()).or_default().push(f);
        }
        rows.retain(|r| {
            let Some(rn) = ui.nodes.get(r) else {
                return false;
            };
            by_field.iter().all(|(fid, fs)| {
                let Some(f) = n.fields.iter().find(|x| x.id == *fid) else {
                    return true;
                };
                fs.iter()
                    .any(|x| x.matches_on(rn.cells.get(*fid), &f.kind, today))
            })
        });
        if let Some((fid, asc)) = &v.sort
            && let Some(f) = n.fields.iter().find(|x| &x.id == fid)
        {
            rows.sort_by(|a, b| {
                let ca = sort_key(s, *a, f);
                let cb = sort_key(s, *b, f);
                let o = match (ca, cb) {
                    (Some(x), Some(y)) => x.cmp_for(&y, &f.kind),
                    (Some(_), None) => std::cmp::Ordering::Less,
                    (None, Some(_)) => std::cmp::Ordering::Greater,
                    (None, None) => std::cmp::Ordering::Equal,
                };
                if *asc { o } else { o.reverse() }
            });
        }
    }
    rows
}

/// The next number of an ID field: above every one given in the table, its trash included.
fn next_id(s: &Session, table: PageId, field: &str) -> f64 {
    s.library
        .nodes
        .values()
        .filter(|n| n.meta.parent == Some(table))
        .filter_map(|n| match n.cells.get(field) {
            Some(Cell::Number(v)) => Some(*v),
            _ => None,
        })
        .fold(0., f64::max)
        + 1.
}

fn sort_key(s: &Session, row: PageId, f: &Field) -> Option<Cell> {
    let rn = s.library.nodes.get(&row)?;
    match f.kind {
        FieldKind::Title => Some(Cell::Text(rn.meta.title.clone())),
        FieldKind::Created => Some(Cell::Number(rn.meta.created as f64)),
        FieldKind::Edited => Some(Cell::Number(rn.meta.updated as f64)),
        _ => rn.cells.get(&f.id).cloned(),
    }
}

fn searched(s: &Session, table: PageId, rows: Vec<PageId>, cx: &gpui_kit::App) -> Vec<PageId> {
    let Some((_, input, _)) = s
        .library
        .table
        .search
        .as_ref()
        .filter(|(t, _, _)| *t == table)
    else {
        return rows;
    };
    let q = cleis_core::text::fold(input.read(cx).value().trim());
    if q.is_empty() {
        return rows;
    }
    let ui = &s.library;
    rows.into_iter()
        .filter(|r| {
            ui.nodes.get(r).is_some_and(|n| {
                cleis_core::text::fold(&n.meta.title).contains(&q)
                    || n.cells.values().any(|c| match c {
                        Cell::Text(t) => cleis_core::text::fold(t).contains(&q),
                        _ => false,
                    })
            })
        })
        .collect()
}

// ---------- the table's page ----------

pub fn table_page(
    s: &Session,
    id: PageId,
    n: &Node,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> Div {
    let v = current_view(s, id, n);
    div()
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .child(toolbar(s, id, n, v, t, cx))
        .child(div().flex_1().min_h_0().flex().child({
            let h = s.scrolls.handle("lib-table");
            let n_ticked = ticked_in(&s.library.table, id).map_or(0, |set| set.len());
            let area = div()
                .flex_1()
                .min_h_0()
                .min_w_0()
                .relative()
                .flex()
                .child(measure_fit(&s.library.table, id))
                .child(
                    div()
                        .id("lib-table-scroll")
                        .flex_1()
                        .min_w_0()
                        .overflow_scroll()
                        .track_scroll(&h)
                        .child(view_body(s, id, n, v, false, t, cx))
                        // Mockup 68d: the empty space under the rows.
                        .when(!n.meta.locked, |d| {
                            let view = v.map(|v| v.id.clone());
                            d.on_mouse_down(
                                MouseButton::Right,
                                cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                                    let c = TableCtx {
                                        table: Some(id),
                                        view: view.clone(),
                                        ..Default::default()
                                    };
                                    this.open_table_ctx(c, TableAt::Void, ev.position, window, cx)
                                }),
                            )
                        })
                        .test_support(),
                )
                .child(
                    div()
                        .absolute()
                        .left_0()
                        .right_0()
                        .bottom_0()
                        .h(px(10.))
                        .child(crate::scroll::hbar(&h, t)),
                )
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .right_0()
                        .bottom_0()
                        .w(px(10.))
                        .child(crate::scroll::bar(&h, t)),
                );
            // The bar of the ticked rows stays under the visible width, whatever
            // the scroll (a wide table would push its buttons out of sight).
            div()
                .flex_1()
                .min_w_0()
                .relative()
                .flex()
                .flex_col()
                .child(area)
                .when(n_ticked > 0, |d| {
                    d.child(tick_bar(id, n_ticked, n.meta.locked, t, cx))
                })
        }))
}

/// A table shown in a page (block "Table of a list").
pub fn embedded(
    s: &Session,
    page: PageId,
    b: &Block,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> Div {
    let target = b.target.as_deref().and_then(Target::parse);
    let Some(Target::Page(table)) = target else {
        return div()
            .h(px(36.))
            .flex()
            .items_center()
            .gap(px(6.))
            .text_color(t.text_faint)
            .child(icon("table", 14., t.text_faint))
            .child(tr("Choose a table…"));
    };
    let Some(n) = s.library.nodes.get(&table) else {
        return div().text_color(t.text_faint).child(tr("Table removed"));
    };
    // The view chosen for the table (its tabs below), else the block's own, else the first.
    let v = s
        .prefs
        .library
        .views
        .get(&table.to_string())
        .and_then(|w| n.views.iter().find(|v| &v.id == w))
        .or_else(|| {
            b.view
                .as_deref()
                .and_then(|w| n.views.iter().find(|v| v.id == w))
        })
        .or_else(|| n.views.first());
    let _ = page;
    div()
        .w_full()
        .relative()
        .flex()
        .flex_col()
        .py(px(6.))
        .child(
            div()
                .id(SharedString::from(format!("lib-embed-{}", b.id)))
                .h(px(32.))
                .flex()
                .items_center()
                .gap(px(8.))
                .cursor_pointer()
                .child(super::library::meta_icon(t, &n.meta, 16.))
                .child(
                    div()
                        .id("lib-embed-title")
                        .font_weight(W_STRONG)
                        .hover(|d| d.underline())
                        .child(title_of(&s.library, table)),
                )
                .on_click(cx.listener(move |this, _, window, cx| this.open_page(table, window, cx)))
                .test_support(),
        )
        // 08/12/2026 (user's request): the table's whole bar (views, lock, filter, search,
        // columns, New) in the page too, without opening the table.
        .child(toolbar(s, table, n, v, t, cx).px(px(0.)).mb(px(6.)))
        .child({
            // Wider than the page: it scrolls sideways, its bar under it (D-154).
            let h = s
                .library
                .table
                .embed_scroll
                .borrow_mut()
                .entry(b.id.clone())
                .or_default()
                .clone();
            div()
                .relative()
                .w_full()
                .pb(px(10.))
                .child(measure_fit(&s.library.table, table))
                .child(
                    div()
                        .id(SharedString::from(format!("lib-embed-scroll-{}", b.id)))
                        .w_full()
                        .overflow_x_scroll()
                        .restrict_scroll_to_axis()
                        .track_scroll(&h)
                        .border_1()
                        .border_color(t.line)
                        .rounded(RADIUS_SM)
                        .child(view_body(s, table, n, v, true, t, cx)),
                )
                .child(
                    div()
                        .absolute()
                        .left_0()
                        .right_0()
                        .bottom_0()
                        .h(px(10.))
                        .child(crate::scroll::hbar(&h, t)),
                )
        })
        .when_some(
            ticked_in(&s.library.table, table)
                .map(|set| set.len())
                .filter(|_| v.is_none_or(|v| v.kind == ViewKind::Table)),
            |d, k| d.child(tick_bar(table, k, n.meta.locked, t, cx)),
        )
}

fn toolbar(
    s: &Session,
    id: PageId,
    n: &Node,
    v: Option<&View>,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> Div {
    let ui = &s.library.table;
    let locked = n.meta.locked;
    let mut tabs = div().flex().flex_none().items_center().gap(px(2.));
    // A hidden view has no tab (the one shown keeps its own); a past month's neither (69a).
    let today = super::agenda::today();
    let shown_views: Vec<&View> = n
        .views
        .iter()
        .filter(|x| !x.hidden_on(today) || v.is_some_and(|v| v.id == x.id))
        .collect();
    for (vi, view) in shown_views.iter().copied().enumerate() {
        let on = v.is_some_and(|x| x.id == view.id);
        let vid = view.id.clone();
        let renaming = ui
            .rename
            .as_ref()
            .filter(|(r, _, _)| *r == Renaming::View(id, view.id.clone()))
            .map(|(_, i, _)| i.clone());
        // Dragged to another place, the tab glides there (D-183).
        let glide_key = format!("vtab-{id}-{}", view.id);
        tabs = tabs.child(
            s.library.flip.item_inline(
                glide_key,
                vi.to_string(),
                match renaming {
                    Some(input) => div()
                        .w(px(140.))
                        .child(Input::new(&input).id("view-rename"))
                        .into_any_element(),
                    None => div()
                        .id(SharedString::from(format!("lib-view-{}", view.id)))
                        .relative()
                        .h(px(28.))
                        .px(px(10.))
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .rounded(RADIUS_SM)
                        .cursor_pointer()
                        .when(on, |d| d.font_weight(W_STRONG))
                        .when(!on, |d| {
                            d.text_color(t.text_muted).hover(|d| d.bg(t.surface_hover))
                        })
                        .child(icon(
                            view_icon(view.kind),
                            14.,
                            if on { t.text } else { t.text_muted },
                        ))
                        .child(view.name.clone())
                        // Dragged sideways, the tabs change order (D-155).
                        .when(!locked, |d| {
                            let vid = view.id.clone();
                            let vid2 = view.id.clone();
                            let vid3 = view.id.clone();
                            let mark = ui
                                .view_drop
                                .as_ref()
                                .filter(|(p, x, _)| *p == id && *x == view.id)
                                .map(|(_, _, before)| *before);
                            d.on_drag(
                                ViewDrag {
                                    table: id,
                                    view: vid,
                                    name: view.name.clone(),
                                    kind: view.kind,
                                },
                                |d, _, _, cx| cx.new(|_| d.clone()),
                            )
                            .on_drag_move::<ViewDrag>(cx.listener(
                                move |this, ev: &gpui_kit::DragMoveEvent<ViewDrag>, _, cx| {
                                    if !ev.bounds.contains(&ev.event.position) {
                                        return;
                                    }
                                    let d = ev.drag(cx);
                                    if d.table != id || d.view == vid2 {
                                        return;
                                    }
                                    let before = ev.event.position.x < ev.bounds.center().x;
                                    let want = Some((id, vid2.clone(), before));
                                    if let Some(s) = this.session()
                                        && s.library.table.view_drop != want
                                    {
                                        s.library.table.view_drop = want;
                                        cx.notify();
                                    }
                                },
                            ))
                            .on_drop(cx.listener(move |this, d: &ViewDrag, _, cx| {
                                this.drop_view(d, &vid3, cx)
                            }))
                            .when_some(mark, |d, before| {
                                d.child(
                                    div()
                                        .absolute()
                                        .top(px(4.))
                                        .bottom(px(4.))
                                        .w(px(2.))
                                        .rounded(px(1.))
                                        .bg(t.focus)
                                        .when(before, |d| d.left(px(-2.)))
                                        .when(!before, |d| d.right(px(-2.))),
                                )
                            })
                        })
                        // Right-click (08/12/2026): Rename, Delete the view.
                        .when(!locked, |d| {
                            let vid = view.id.clone();
                            d.on_mouse_down(
                                MouseButton::Right,
                                cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    if let Some(s) = this.session() {
                                        s.library.table.view_ctx = Some((id, vid.clone()));
                                    }
                                    cx.notify();
                                }),
                            )
                        })
                        .when(ui.view_ctx.as_ref() == Some(&(id, view.id.clone())), |d| {
                            let (v1, v2, v3) = (view.id.clone(), view.id.clone(), view.id.clone());
                            let last = n.views.len() <= 1;
                            let last_tab = shown_views.len() <= 1;
                            let hidden: Vec<(String, String)> = n
                                .views
                                .iter()
                                .filter(|x| x.off)
                                .filter(|x| !x.past(today))
                                .map(|x| (x.id.clone(), x.name.clone()))
                                .collect();
                            let mut m = menu_box(t)
                                .w(px(200.))
                                .id("lib-view-ctx")
                                .child(
                                    menu_item(
                                        "lib-view-rename",
                                        t,
                                        Some("pen"),
                                        tr("Rename"),
                                        false,
                                    )
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        if let Some(s) = this.session() {
                                            s.library.table.view_ctx = None;
                                        }
                                        this.start_lib_rename(
                                            Renaming::View(id, v1.clone()),
                                            window,
                                            cx,
                                        );
                                    }))
                                    .test_support(),
                                )
                                // 09/12/2026 (user's request): hidden, kept; shown again here.
                                .child(
                                    menu_item(
                                        "lib-view-hide",
                                        t,
                                        Some("eye"),
                                        tr("Hide this view"),
                                        false,
                                    )
                                    .when(last_tab, |d| d.opacity(0.45))
                                    .when(!last_tab, |d| {
                                        d.on_click(cx.listener(move |this, _, _, cx| {
                                            this.show_view(id, &v3, false, cx)
                                        }))
                                    })
                                    .test_support(),
                                );
                            if !hidden.is_empty() {
                                m = m.child(div().h(px(1.)).my(px(4.)).bg(t.line));
                                for (hid, name) in hidden {
                                    m = m.child(
                                        menu_item(
                                            SharedString::from(format!("lib-view-show-{hid}")),
                                            t,
                                            Some("eye"),
                                            crate::trf!("Show {}", name),
                                            false,
                                        )
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.show_view(id, &hid, true, cx)
                                        }))
                                        .test_support(),
                                    );
                                }
                            }
                            let m = m.child(div().h(px(1.)).my(px(4.)).bg(t.line)).child(
                                menu_item(
                                    "lib-view-delete",
                                    t,
                                    Some("trash"),
                                    tr("Delete view"),
                                    true,
                                )
                                .when(last, |d| {
                                    d.opacity(0.45)
                                        .tooltip(tip(tr("A table keeps one view at least")))
                                })
                                .when(!last, |d| {
                                    d.on_click(cx.listener(move |this, _, _, cx| {
                                        this.delete_view(id, &v2, cx)
                                    }))
                                })
                                .test_support(),
                            );
                            d.child(popup_below_left(
                                menu_in("lib-vctx-in", div().child(m)),
                                px(28.),
                            ))
                        })
                        .on_click(cx.listener(
                            move |this, ev: &gpui_kit::ClickEvent, window, cx| {
                                if ev.click_count() >= 2 && !locked {
                                    this.start_lib_rename(
                                        Renaming::View(id, vid.clone()),
                                        window,
                                        cx,
                                    );
                                } else {
                                    this.pick_view(id, &vid, cx);
                                }
                            },
                        ))
                        .test_support()
                        .into_any_element(),
                },
            ),
        );
    }
    if !locked {
        tabs = tabs.child(
            div()
                .relative()
                .child(
                    icon_button("lib-view-add", t, "plus", true)
                        .tooltip(tip(tr("New view")))
                        .on_click(
                            cx.listener(move |this, _, _, cx| this.table_menu(Some(id), 1, cx)),
                        )
                        .test_support(),
                )
                .when(ui.view_menu == Some(id), |d| {
                    let mut m = menu_box(t).w(px(200.)).id("lib-view-menu");
                    for (k, label) in [
                        (ViewKind::Table, tr("Table")),
                        (ViewKind::Board, tr("Board")),
                        (ViewKind::Calendar, tr("Calendar")),
                        (ViewKind::Gallery, tr("Gallery")),
                        (ViewKind::List, tr("List")),
                        (ViewKind::Timeline, tr("Timeline")),
                    ] {
                        m = m.child(
                            menu_item(
                                format!("lib-view-new-{label}"),
                                t,
                                Some(view_icon(k)),
                                label,
                                false,
                            )
                            .on_click(cx.listener(move |this, _, _, cx| this.add_view(id, k, cx)))
                            .test_support(),
                        );
                    }
                    d.child(popup_below_left(
                        menu_in("lib-menu-in", div().child(m)),
                        px(28.),
                    ))
                }),
        );
    }
    let filters = v.map(|v| v.filters.len()).unwrap_or(0);
    let search = ui
        .search
        .as_ref()
        .filter(|(t, _, _)| *t == id)
        .map(|(_, i, _)| i.clone());
    div()
        .px(px(20.))
        .pb(px(8.))
        .flex()
        .items_center()
        .gap(px(8.))
        .border_b_1()
        .border_color(t.line)
        // The highlight slides from the view left to the one chosen (D-161).
        // D-183: tabs that no longer fit scroll sideways, under nothing (they ran under the
        // tools on the right).
        .child({
            // 09/12/2026 (user's request): many tabs (a planning's twelve months) scroll
            // sideways with the wheel too.
            let h = ui.views_scroll.borrow_mut().entry(id).or_default().clone();
            let wheel = h.clone();
            // Audit of 09/12 (point 10): tabs cut at the strip's edge fade out there, so a
            // cut word reads as "more to scroll", not as a broken label.
            let (o, max) = (h.offset().x, h.max_offset().x);
            let (fade_left, fade_right) = (o < px(-1.), max > px(1.) && o > -max + px(1.));
            let fade = |left: bool| {
                let bg = t.bg;
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .w(px(28.))
                    .when(left, |d| d.left_0())
                    .when(!left, |d| d.right_0())
                    .bg(gpui_kit::linear_gradient(
                        if left { 270. } else { 90. },
                        gpui_kit::linear_color_stop(bg.opacity(0.), 0.),
                        gpui_kit::linear_color_stop(bg, 1.),
                    ))
            };
            let strip = div()
                .id(SharedString::from(format!("lib-views-x-{id}")))
                .flex_1()
                .min_w_0()
                // A flex row with a child at its own width: a block child took the strip's
                // width, so nothing ran past it and the wheel had nothing to scroll (09/12/2026).
                .flex()
                .overflow_x_scroll()
                .restrict_scroll_to_axis()
                .track_scroll(&h)
                .on_scroll(move |ev, window, cx| {
                    let d = ev.delta.pixel_delta(window.line_height());
                    if d.y.abs() <= d.x.abs() {
                        return;
                    }
                    let max = wheel.max_offset().x;
                    let mut o = wheel.offset();
                    o.x = (o.x + d.y).clamp(-max, px(0.));
                    wheel.set_offset(o);
                    window.refresh();
                    cx.stop_propagation();
                })
                .child(
                    s.library
                        .flip
                        .fitted(crate::ui::slide_layer(
                            &format!("lib-views-{id}"),
                            shown_views
                                .iter()
                                .position(|x| v.is_some_and(|v| v.id == x.id))
                                .unwrap_or(0),
                            tabs,
                            0.,
                            t.surface_active,
                            RADIUS_SM,
                        ))
                        .flex_none(),
                );
            div()
                .flex_1()
                .min_w_0()
                .relative()
                .flex()
                .child(strip)
                .when(fade_left, |d| d.child(fade(true)))
                .when(fade_right, |d| d.child(fade(false)))
        })
        .child(
            div()
                .id("lib-lock")
                .h(px(28.))
                .px(px(8.))
                .flex()
                .items_center()
                .gap(px(5.))
                .rounded(RADIUS_SM)
                .cursor_pointer()
                .text_size(TEXT_SM)
                .text_color(t.text_muted)
                .hover(|d| d.bg(t.surface_hover))
                .child(icon(
                    if locked { "lock" } else { "unlock" },
                    13.,
                    t.text_muted,
                ))
                .when(locked, |d| d.child(tr("Locked")))
                .tooltip(move |window, cx| {
                    gpui_kit::component::tooltip::Tooltip::new(if locked {
                        tr("Columns and views locked: click to change them")
                    } else {
                        tr("Lock the columns and views")
                    })
                    .build(window, cx)
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.lib_change(id, |d| d.set_locked(!locked), cx);
                }))
                .test_support(),
        )
        .child(
            div()
                .relative()
                // D-184: "Filter" and "Columns" as in the Vault and the Contacts.
                .child(
                    button("lib-filter", t, BtnKind::Ghost, true)
                        .child(icon("filter", 14., t.text_muted))
                        .child(if filters > 0 {
                            crate::trf!("Filter · {}", filters)
                        } else {
                            tr("Filter").to_owned()
                        })
                        .when(filters > 0 || ui.filter_menu == Some(id), |d| {
                            d.bg(t.surface_active)
                        })
                        .on_click(
                            cx.listener(move |this, _, _, cx| this.table_menu(Some(id), 0, cx)),
                        )
                        .test_support(),
                )
                .when(ui.filter_menu == Some(id), |d| {
                    d.child(popup_below(
                        menu_in(
                            "lib-filter-in",
                            div().child(filter_menu(s, id, n, v, t, cx)),
                        ),
                        px(28.),
                    ))
                }),
        )
        .map(|d| match search {
            Some(input) => d.child(div().w(px(200.)).child(search_box(
                &input,
                "lib-table-search",
                t,
                cx,
            ))),
            None => d.child(
                icon_button("lib-table-find", t, "search", true)
                    .tooltip(tip(tr("Search")))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.start_table_search(id, window, cx)
                    }))
                    .test_support(),
            ),
        })
        .child(
            div()
                .relative()
                .child(
                    button("lib-table-settings", t, BtnKind::Ghost, true)
                        .child(icon("columns", 14., t.text_muted))
                        .child(tr("Columns"))
                        .when(ui.settings == Some(id), |d| d.bg(t.accent_soft))
                        .on_click(
                            cx.listener(move |this, _, _, cx| this.toggle_table_settings(id, cx)),
                        )
                        .test_support(),
                )
                .when(ui.settings == Some(id), |d| {
                    d.child(popup_below(
                        menu_in(
                            "lib-settings-in",
                            div().child(settings_panel(s, id, n, v, t, cx)),
                        ),
                        px(24.),
                    ))
                }),
        )
        .child(
            button("lib-row-new", t, BtnKind::Primary, true)
                .child(icon("plus", 14., t.primary_ink))
                .child(tr("New"))
                .on_click(cx.listener(move |this, _, window, cx| {
                    if let Some(r) = this.new_row(id, vec![], cx) {
                        this.edit_cell(r, TITLE, window, cx);
                    }
                }))
                .test_support(),
        )
}

fn filter_menu(
    s: &Session,
    id: PageId,
    n: &Node,
    v: Option<&View>,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> AnyElement {
    let mut m = menu_box(t)
        // Its own size: `popup_below` aligns it on the right of the filter button.
        .relative()
        .w(px(240.))
        .max_h(px(420.))
        .id("lib-filter-menu")
        .overflow_y_scroll();
    let Some(v) = v else {
        return m.into_any_element();
    };
    let vid = v.id.clone();
    let mut any = false;
    // Mockup 68f: the next 30 days first, then the months that have rows, on the date column.
    let df = v
        .date
        .as_ref()
        .and_then(|d| n.fields.iter().find(|f| &f.id == d))
        .or_else(|| n.fields.iter().find(|f| f.kind == FieldKind::Date));
    if let Some(df) = df {
        let is = |op: FilterOp, val: &str| {
            v.filters
                .iter()
                .any(|x| x.field == df.id && x.op == op && x.value == val)
        };
        let line = |key: String, label: String, on: bool| {
            menu_item(SharedString::from(key), t, None, label, false)
                .relative()
                .pl(px(32.))
                .child(
                    div()
                        .absolute()
                        .left(px(8.))
                        .child(crate::ui::tick_box(t, on)),
                )
        };
        {
            let (fid, vid) = (df.id.clone(), vid.clone());
            m = m.child(
                line(
                    "lib-filter-next-days".into(),
                    tr("Next 30 days").into(),
                    is(FilterOp::Next, NEXT_DAYS),
                )
                .child(div().flex_1())
                .child(
                    div()
                        .text_size(TEXT_XS)
                        .text_color(t.text_faint)
                        .child(df.name.clone()),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.toggle_filter_op(id, &vid, &fid, FilterOp::Next, NEXT_DAYS, cx)
                }))
                .test_support(),
            );
        }
        any = true;
    }
    // 09/12/2026 (user's request): the views' tabs, ticked to show, in a second menu.
    if n.views.len() > 1 {
        let open = s.library.table.views_sub == Some(id);
        let today = super::agenda::today();
        let shown = n.views.iter().filter(|x| !x.hidden_on(today)).count();
        m = m.child(div().h(px(1.)).my(px(4.)).bg(t.line)).child(
            menu_item("lib-filter-views", t, Some("eye"), tr("Views"), false)
                .when(open, |d| d.bg(t.surface_hover))
                .child(div().flex_1())
                .child(
                    div()
                        .text_size(TEXT_XS)
                        .text_color(t.text_faint)
                        .child(format!("{shown}/{}", n.views.len())),
                )
                .child(icon("chevronR", 12., t.text_muted))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(s) = this.session() {
                        let ui = &mut s.library.table;
                        ui.views_sub = if ui.views_sub == Some(id) {
                            None
                        } else {
                            Some(id)
                        };
                    }
                    cx.notify();
                }))
                .test_support(),
        );
        if open {
            let mut sub = menu_box(t).w(px(220.)).id("lib-views-sub");
            let tick_line = |x: &View, past: bool, cx: &mut Context<CleisApp>| {
                let (xid, on) = (x.id.clone(), !x.hidden_on(today));
                menu_item(
                    SharedString::from(format!("lib-views-tick-{}", x.id)),
                    t,
                    None,
                    x.name.clone(),
                    false,
                )
                .relative()
                .pl(px(if past { 48. } else { 32. }))
                .when(past && !on, |d| d.text_color(t.text_muted))
                .child(
                    div()
                        .absolute()
                        .left(px(if past { 24. } else { 8. }))
                        .child(crate::ui::tick_box(t, on)),
                )
                .on_click(cx.listener(move |this, _, _, cx| this.show_view(id, &xid, !on, cx)))
                .test_support()
            };
            for x in n.views.iter().filter(|x| !x.past(today)) {
                sub = sub.child(tick_line(x, false, cx));
            }
            // Mockup 69a: the months gone by apart, folded, newest first.
            let mut past: Vec<&View> = n.views.iter().filter(|x| x.past(today)).collect();
            past.sort_by_key(|x| std::cmp::Reverse(cleis_core::library::month_of_view(x)));
            if !past.is_empty() {
                let unfolded = s.library.table.views_past;
                sub = sub.child(div().h(px(1.)).my(px(4.)).bg(t.line)).child(
                    menu_item(
                        "lib-views-past",
                        t,
                        Some(if unfolded { "chevron" } else { "chevronR" }),
                        tr("Past"),
                        false,
                    )
                    .text_color(t.text_muted)
                    .child(div().flex_1())
                    .child(
                        div()
                            .text_size(TEXT_XS)
                            .text_color(t.text_faint)
                            .child(past.len().to_string()),
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(s) = this.session() {
                            s.library.table.views_past = !s.library.table.views_past;
                        }
                        cx.notify();
                    }))
                    .test_support(),
                );
                if unfolded {
                    for x in past {
                        sub = sub.child(tick_line(x, true, cx));
                    }
                }
            }
            // Beside the filter's menu, on its left (the menu sits at the window's right).
            m = m.child(
                div().relative().h(px(0.)).child(
                    gpui_kit::deferred(
                        gpui_kit::anchored()
                            .anchor(gpui_kit::Anchor::TopRight)
                            .offset(gpui_kit::point(px(-14.), px(-34.)))
                            .snap_to_window_with_margin(px(8.))
                            .child(crate::ui::drop_in(div().occlude().child(sub))),
                    )
                    .with_priority(3),
                ),
            );
        }
    }
    for f in &n.fields {
        let values: Vec<(String, String, bool)> = match &f.kind {
            FieldKind::Choice { options } | FieldKind::Multi { options } => options
                .iter()
                .map(|o| {
                    let on = v
                        .filters
                        .iter()
                        .any(|x| x.field == f.id && x.op == FilterOp::Is && x.value == o.id);
                    (o.id.clone(), o.label.clone(), on)
                })
                .collect(),
            FieldKind::People => people_of(s, n.space)
                .into_iter()
                .map(|(m, name)| {
                    let k = m.to_string();
                    let on = v
                        .filters
                        .iter()
                        .any(|x| x.field == f.id && x.op == FilterOp::Is && x.value == k);
                    (k, name, on)
                })
                .collect(),
            FieldKind::Checkbox => {
                let on = v
                    .filters
                    .iter()
                    .any(|x| x.field == f.id && x.value == "true");
                vec![("true".into(), tr("Ticked").into(), on)]
            }
            _ => continue,
        };
        if values.is_empty() {
            continue;
        }
        // 08/12/2026 (user's request): drawn as the Vault's filter (a head per column, a line
        // with a box per value), no longer as chips.
        if any {
            m = m.child(div().h(px(1.)).my(px(4.)).bg(t.line));
        }
        any = true;
        m = m.child(
            div()
                .px(px(8.))
                .pt(px(6.))
                .pb(px(2.))
                .text_size(TEXT_XS)
                .font_weight(W_MEDIUM)
                .text_color(t.text_muted)
                .child(f.name.clone()),
        );
        for (val, label, on) in values {
            let fid = f.id.clone();
            let vid = vid.clone();
            m = m.child(
                menu_item(
                    SharedString::from(format!("lib-filter-{}-{}", f.id, val)),
                    t,
                    None,
                    label,
                    false,
                )
                .relative()
                .pl(px(32.))
                .child(
                    div()
                        .absolute()
                        .left(px(8.))
                        .child(crate::ui::tick_box(t, on)),
                )
                .on_click(
                    cx.listener(move |this, _, _, cx| this.toggle_filter(id, &vid, &fid, &val, cx)),
                )
                .test_support(),
            );
        }
    }
    if !any {
        m = m.child(div().p(px(8.)).text_color(t.text_faint).child(tr(
            "Filters work on date, choice, people and checkbox columns",
        )));
    }
    if !v.filters.is_empty() {
        let vid = vid.clone();
        m = m.child(div().h(px(1.)).my(px(4.)).bg(t.line)).child(
            menu_item(
                "lib-filter-clear",
                t,
                Some("x"),
                tr("Clear the filters"),
                false,
            )
            .on_click(cx.listener(move |this, _, _, cx| this.clear_filters(id, &vid, cx)))
            .test_support(),
        );
    }
    m.into_any_element()
}

/// The members one can put in a People value: the organization's of the table's space.
pub fn people_of(s: &Session, space: cleis_core::SpaceId) -> Vec<(MemberId, String)> {
    let Some(o) = s.org_of(space) else {
        return vec![];
    };
    let Some(st) = o.state.as_ref() else {
        return vec![];
    };
    let mut v: Vec<(MemberId, String)> = st
        .members
        .iter()
        .filter(|m| !m.revoked)
        .map(|m| (m.id, m.name.clone()))
        .collect();
    v.sort_by_key(|x| x.1.to_lowercase());
    v
}

fn view_body(
    s: &Session,
    id: PageId,
    n: &Node,
    v: Option<&View>,
    embedded: bool,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> AnyElement {
    let rows = searched(s, id, view_rows(s, id, n, v), cx);
    match v.map(|v| v.kind).unwrap_or(ViewKind::Table) {
        ViewKind::Board => board(s, id, n, v.expect("board view"), &rows, t, cx).into_any_element(),
        ViewKind::Calendar => {
            month(s, id, n, v.expect("calendar view"), &rows, t, cx).into_any_element()
        }
        ViewKind::Table => grid(s, id, n, v, &rows, embedded, t, cx).into_any_element(),
        ViewKind::Gallery => gallery(s, id, n, v, &rows, t, cx).into_any_element(),
        ViewKind::List => list_view(s, id, n, v, &rows, t, cx).into_any_element(),
        ViewKind::Timeline => timeline(s, id, n, v, &rows, t, cx).into_any_element(),
    }
}

/// The picture of a row: the first image or PDF of its page (D-164).
fn cover_of(
    s: &Session,
    r: PageId,
    cx: &mut Context<CleisApp>,
) -> Option<std::sync::Arc<gpui_kit::Image>> {
    let rn = s.library.nodes.get(&r)?;
    super::page_blocks::flatten(&rn.blocks)
        .iter()
        .filter(|b| b.kind == cleis_core::library::BlockKind::File)
        .filter_map(|b| {
            match b
                .target
                .as_deref()
                .and_then(cleis_core::library::Target::parse)
            {
                Some(cleis_core::library::Target::Page(f)) => Some(f),
                _ => None,
            }
        })
        .find_map(|f| super::lib_files::thumb(s, f, cx))
}

/// Values shown on a card or a line: chosen, picked or computed ones that have a value.
fn brief_fields<'a>(n: &'a Node, v: Option<&View>, rn: &Node) -> Vec<&'a Field> {
    n.fields
        .iter()
        .filter(|f| f.id != TITLE && v.is_none_or(|v| !v.hidden.contains(&f.id)))
        .filter(|f| {
            matches!(
                f.kind,
                FieldKind::Choice { .. }
                    | FieldKind::Multi { .. }
                    | FieldKind::People
                    | FieldKind::Date
                    | FieldKind::Contact
            ) && rn.cells.contains_key(&f.id)
        })
        .take(3)
        .collect()
}

/// Gallery (D-164): cards with the row's picture (or its icon on a tint), its title, values.
fn gallery(
    s: &Session,
    table: PageId,
    n: &Node,
    v: Option<&View>,
    rows: &[PageId],
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> impl IntoElement {
    let mut wrap = div()
        .id("lib-gallery")
        .flex()
        .flex_wrap()
        .gap(px(12.))
        .p(px(20.));
    for r in rows {
        let r = *r;
        let Some(rn) = s.library.nodes.get(&r) else {
            continue;
        };
        let cover = cover_of(s, r, cx);
        let mut body = div().p(px(10.)).flex().flex_col().gap(px(6.)).child(
            div()
                .font_weight(W_STRONG)
                .truncate()
                .child(title_of(&s.library, r)),
        );
        for f in brief_fields(n, v, rn) {
            body = body.child(
                div()
                    .h(px(22.))
                    .flex()
                    .items_center()
                    .child(cell_view(s, table, n, f, r, rn, true, false, false, t, cx)),
            );
        }
        wrap = wrap.child(
            div()
                .id(SharedString::from(format!("lib-gcard-{r}")))
                .w(px(220.))
                .flex()
                .flex_col()
                .rounded(RADIUS_LG)
                .overflow_hidden()
                .bg(t.surface_raised)
                .border_1()
                .border_color(t.line)
                .cursor_pointer()
                .hover(|d| d.border_color(t.line_strong))
                .child(
                    div()
                        .h(px(124.))
                        .w_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(t.surface_active)
                        .border_b_1()
                        .border_color(t.line)
                        .child(match cover {
                            Some(img) => gpui_kit::img(img)
                                .w_full()
                                .h_full()
                                .object_fit(gpui_kit::ObjectFit::Cover)
                                .into_any_element(),
                            None => page_icon(t, rn.meta.icon.as_deref(), NodeKind::Page, 34.)
                                .into_any_element(),
                        }),
                )
                .child(body)
                .on_click(cx.listener(move |this, _, window, cx| this.open_page(r, window, cx)))
                .test_support(),
        );
    }
    wrap
}

/// List (D-164): one line per row, its icon, its title, a few values on the right.
fn list_view(
    s: &Session,
    table: PageId,
    n: &Node,
    v: Option<&View>,
    rows: &[PageId],
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> impl IntoElement {
    let mut list = div().id("lib-list").flex().flex_col().p(px(20.)).pt(px(8.));
    for r in rows {
        let r = *r;
        let Some(rn) = s.library.nodes.get(&r) else {
            continue;
        };
        let mut line = div()
            .id(SharedString::from(format!("lib-line-{r}")))
            .h(px(36.))
            .px(px(8.))
            .flex()
            .items_center()
            .gap(px(10.))
            .border_b_1()
            .border_color(t.line)
            .cursor_pointer()
            .hover(|d| d.bg(t.surface_hover))
            .child(page_icon(t, rn.meta.icon.as_deref(), NodeKind::Page, 14.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .font_weight(W_MEDIUM)
                    .child(title_of(&s.library, r)),
            );
        for f in brief_fields(n, v, rn) {
            line = line.child(
                div()
                    .flex_none()
                    .max_w(px(200.))
                    .child(cell_view(s, table, n, f, r, rn, true, false, false, t, cx)),
            );
        }
        list = list.child(
            line.on_click(cx.listener(move |this, _, window, cx| this.open_page(r, window, cx)))
                .test_support(),
        );
    }
    list
}

/// Timeline (D-164): a bar per row from its date to its end date (one day without), on weeks
/// around today; today marked.
fn timeline(
    s: &Session,
    table: PageId,
    n: &Node,
    v: Option<&View>,
    rows: &[PageId],
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> impl IntoElement {
    let _ = table;
    const DAY: f32 = 16.;
    const LABEL: f32 = 220.;
    let date = v.and_then(|v| v.date.clone()).or_else(|| {
        n.fields
            .iter()
            .find(|f| f.kind == FieldKind::Date)
            .map(|f| f.id.clone())
    });
    let until = v.and_then(|v| v.until.clone());
    let span = |rn: &Node| -> Option<(i64, i64)> {
        let a = match rn.cells.get(date.as_ref()?) {
            Some(Cell::Date(d)) => *d,
            _ => return None,
        };
        let b = until
            .as_ref()
            .and_then(|u| match rn.cells.get(u) {
                Some(Cell::Date(d)) => Some(*d),
                _ => None,
            })
            .unwrap_or(a)
            .max(a);
        Some((a, b))
    };
    let today = super::agenda::today();
    let spans: Vec<(PageId, Option<(i64, i64)>)> = rows
        .iter()
        .map(|r| (*r, s.library.nodes.get(r).and_then(span)))
        .collect();
    let first = spans
        .iter()
        .filter_map(|(_, x)| x.map(|x| x.0))
        .min()
        .unwrap_or(today)
        .min(today);
    // From a fortnight before today (or the first bar, when later rows start before).
    let from = cleis_core::work::week_start(first.max(today - 42) - 7);
    let last = spans
        .iter()
        .filter_map(|(_, x)| x.map(|x| x.1))
        .max()
        .unwrap_or(today)
        .max(today);
    let to = cleis_core::work::week_start(last) + 13;
    let days = (to - from + 1) as usize;
    // The weeks' heads.
    let mut head = div().flex().h(px(30.)).border_b_1().border_color(t.line);
    head = head.child(div().w(px(LABEL)).flex_none());
    let mut d = from;
    while d <= to {
        let (_, m, dd) = cleis_core::work::ymd(d);
        head = head.child(
            div()
                .w(px(DAY * 7.))
                .flex_none()
                .px(px(6.))
                .flex()
                .items_center()
                .border_l_1()
                .border_color(t.line)
                .text_size(TEXT_XS)
                .text_color(t.text_muted)
                .child(format!("{} {dd}", tr_dyn(super::agenda::month_short(m)))),
        );
        d += 7;
    }
    let today_x = LABEL + (today - from) as f32 * DAY;
    // Today: a thin line through the rows, drawn first so the bars cover it.
    let mut body = div().relative().flex().flex_col().child(
        div()
            .absolute()
            .top_0()
            .bottom_0()
            .left(px(today_x + DAY / 2.))
            .w(px(2.))
            .bg(t.accent_text.opacity(0.7)),
    );
    for (r, sp) in &spans {
        let r = *r;
        let Some(rn) = s.library.nodes.get(&r) else {
            continue;
        };
        let tone = n
            .fields
            .iter()
            .find_map(|f| match (&f.kind, rn.cells.get(&f.id)) {
                (FieldKind::Choice { options }, Some(Cell::Choice(c))) => options
                    .iter()
                    .find(|o| &o.id == c)
                    .and_then(|o| o.tone.clone()),
                _ => None,
            });
        let colour = match tone.as_deref() {
            Some("ok") => t.success_text,
            Some("warn") => t.warning_text,
            Some("danger") => t.danger_text,
            Some("auto") => t.auto_text,
            _ => t.primary,
        };
        let mut line = div()
            .id(SharedString::from(format!("lib-tl-{r}")))
            .h(px(34.))
            .relative()
            .flex()
            .items_center()
            .border_b_1()
            .border_color(t.line)
            .hover(|d| d.bg(t.surface_hover))
            .child(
                div()
                    .w(px(LABEL))
                    .flex_none()
                    .px(px(8.))
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .child(page_icon(t, rn.meta.icon.as_deref(), NodeKind::Page, 13.))
                    .child(div().truncate().child(title_of(&s.library, r))),
            );
        if let Some((a, b)) = sp.filter(|(_, b)| *b >= from) {
            // Begun before the first week shown: from its edge.
            let a = a.max(from);
            let x = LABEL + (a - from) as f32 * DAY;
            let w = ((b - a + 1) as f32 * DAY - 4.).max(DAY - 4.);
            // Opaque under its tint: today's line passes behind the bars.
            line = line.child(
                div()
                    .absolute()
                    .left(px(x + 2.))
                    .top(px(6.))
                    .h(px(22.))
                    .w(px(w))
                    .rounded(RADIUS_SM)
                    .bg(t.bg)
                    .child(
                        div()
                            .size_full()
                            .px(px(6.))
                            .flex()
                            .items_center()
                            .rounded(RADIUS_SM)
                            .bg(colour.opacity(0.22))
                            .border_1()
                            .border_color(colour.opacity(0.6))
                            .text_size(TEXT_XS)
                            .truncate()
                            .child(title_of(&s.library, r)),
                    ),
            );
        }
        body = body.child(
            line.cursor_pointer()
                .on_click(cx.listener(move |this, _, window, cx| this.open_page(r, window, cx)))
                .test_support(),
        );
    }
    let width = LABEL + days as f32 * DAY;
    div()
        .id("lib-timeline")
        .overflow_x_scroll()
        .restrict_scroll_to_axis()
        .px(px(20.))
        .pt(px(8.))
        .pb(px(24.))
        .child(div().w(px(width)).flex().flex_col().child(head).child(body))
}

fn shown_fields<'a>(n: &'a Node, v: Option<&View>) -> Vec<&'a Field> {
    n.fields
        .iter()
        .filter(|f| v.is_none_or(|v| !v.hidden.contains(&f.id)))
        .collect()
}

#[allow(clippy::too_many_arguments)]
fn grid(
    s: &Session,
    id: PageId,
    n: &Node,
    v: Option<&View>,
    rows: &[PageId],
    embedded: bool,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> Div {
    let fields = shown_fields(n, v);
    let ui = &s.library.table;
    let locked = n.meta.locked;
    let k = stretch(ui, id, &fields);
    let total: f32 = fields.iter().map(|f| width_of(ui, id, f) * k).sum::<f32>() + 40. + GUTTER;
    let ticked = ticked_in(ui, id);
    let all_on = ticked.is_some_and(|set| !rows.is_empty() && rows.iter().all(|r| set.contains(r)));
    let all_rows: Vec<PageId> = rows.to_vec();
    let mut head = div()
        .id(SharedString::from(format!("lib-head-row-{id}")))
        .group(SharedString::from(format!("lhead-{id}")))
        .h(px(HEAD))
        .flex()
        .items_center()
        .bg(t.surface)
        .border_b_1()
        .border_color(t.line)
        // Ticks every row shown, or none (30/11/2026).
        .child(
            div()
                .id(SharedString::from(format!("lib-tick-all-{id}")))
                .w(px(GUTTER))
                .h_full()
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .when(ticked.is_none(), |d| {
                    d.child(
                        div()
                            .invisible()
                            .group_hover(SharedString::from(format!("lhead-{id}")), |d| d.visible())
                            .child(tick_box(t, false, false)),
                    )
                })
                .when(ticked.is_some(), |d| d.child(tick_box(t, all_on, true)))
                .tooltip(tip(tr("Select all")))
                .on_click(
                    cx.listener(move |this, _, _, cx| {
                        this.tick_all_rows(id, &all_rows, !all_on, cx)
                    }),
                )
                .test_support(),
        );
    // A first column sized by hand: every column keeps the width it shows (10/12/2026).
    let bake: Vec<(String, u16)> = if fields.iter().all(|f| f.width.is_some()) {
        vec![]
    } else {
        fields
            .iter()
            .map(|f| (f.id.clone(), (width_of(ui, id, f) * k).round() as u16))
            .collect()
    };
    for f in &fields {
        let w = width_of(ui, id, f) * k;
        let fid = f.id.clone();
        let at = n.fields.iter().position(|x| x.id == f.id).unwrap_or(0);
        let menu_open = ui.field_menu.as_ref() == Some(&(id, f.id.clone()));
        // Renamed in the panel of the fields when it is open: the box is shown there only.
        let renaming = ui
            .rename
            .as_ref()
            .filter(|(r, _, _)| *r == Renaming::Field(id, f.id.clone()))
            .filter(|_| ui.settings != Some(id) || embedded)
            .map(|(_, i, _)| i.clone());
        head = head.child(
            div()
                .id(SharedString::from(format!("lib-head-{}", f.id)))
                .relative()
                .w(px(w))
                .flex_none()
                .h_full()
                .px(px(6.))
                // Lines between the columns (D-154).
                .border_r_1()
                .border_color(t.line)
                .flex()
                .items_center()
                .gap(px(6.))
                .text_size(TEXT_XS)
                .text_color(t.text_muted)
                .cursor_pointer()
                .hover(|d| d.bg(t.surface_hover))
                .child(icon(field_icon(&f.kind), 12., t.text_faint))
                .map(|d| match renaming {
                    Some(input) => {
                        d.child(div().flex_1().child(Input::new(&input).id("field-rename")))
                    }
                    None => d.child(div().flex_1().truncate().child(f.name.clone())),
                })
                .when(!locked && !embedded, |d| {
                    let fid2 = fid.clone();
                    let fid3 = fid.clone();
                    d.on_click(
                        cx.listener(move |this, _, _, cx| this.open_field_menu(id, &fid2, cx)),
                    )
                    // Right-click: the same menu (D-153).
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.open_field_menu(id, &fid3, cx)
                        }),
                    )
                })
                // 10/12/2026: a column dragged by its heading onto another takes its place.
                .when(!locked, |d| {
                    d.on_drag(
                        FieldDrag {
                            table: id,
                            field: f.id.clone(),
                            name: f.name.clone().into(),
                        },
                        |d: &FieldDrag, _, _, cx| cx.new(|_| d.clone()),
                    )
                    .drag_over::<FieldDrag>(|d, _, _, cx| d.bg(crate::theme::tokens(cx).selection))
                    .on_drop(cx.listener(move |this, d: &FieldDrag, _, cx| {
                        if d.table == id {
                            this.move_field(id, &d.field, at, cx);
                        }
                    }))
                })
                // The edge to drag for the width, in a page too (D-154).
                .when(!locked, |d| {
                    d.child(
                        div()
                            .id(SharedString::from(format!("lib-edge-{}", f.id)))
                            .absolute()
                            .top_0()
                            // Inside its column (10/12/2026): the next heading, which drags its
                            // column, no longer covers half of it.
                            .right(px(-1.))
                            .w(px(7.))
                            .h_full()
                            .cursor_col_resize()
                            .on_mouse_down(MouseButton::Left, {
                                let fid = fid.clone();
                                let bake = bake.clone();
                                cx.listener(move |this, ev: &gpui_kit::MouseDownEvent, _, cx| {
                                    cx.stop_propagation();
                                    this.start_resize(
                                        id,
                                        &fid,
                                        f32::from(ev.position.x),
                                        w,
                                        &bake,
                                        cx,
                                    )
                                })
                            })
                            .test_support(),
                    )
                })
                .when(menu_open, |d| {
                    d.child(popup_below_left(
                        menu_in(
                            "lib-field-menu-in",
                            div().child(field_menu(s, id, f, v, t, cx)),
                        ),
                        px(HEAD),
                    ))
                })
                .test_support(),
        );
    }
    if !locked && !embedded {
        head = head.child(
            div()
                .relative()
                .w(px(40.))
                .flex_none()
                .flex()
                .justify_center()
                .child(
                    icon_button("lib-field-add", t, "plus", true)
                        .tooltip(tip(tr("New column")))
                        .on_click(
                            cx.listener(move |this, _, _, cx| this.table_menu(Some(id), 2, cx)),
                        )
                        .test_support(),
                )
                // The panel of the fields open: its own menu adds the column.
                .when(ui.add_field == Some(id) && ui.settings != Some(id), |d| {
                    d.child(add_field_menu(id, t, cx))
                }),
        );
    }
    let mut body = div().flex().flex_col();
    let group = v
        .and_then(|v| v.group.as_ref())
        .and_then(|g| n.fields.iter().find(|f| &f.id == g));
    match group {
        Some(gf) => {
            for (key, label, members) in groups(s, n, gf, rows) {
                let gkey = format!("{}/{}", v.map(|v| v.id.as_str()).unwrap_or(""), key);
                let unfold_key = format!("lib-group-in-{gkey}");
                let folded = ui.folded.contains(&gkey);
                body = body.child(
                    div()
                        .id(SharedString::from(format!("lib-group-{key}")))
                        .h(px(36.))
                        .pl(px(GUTTER))
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .border_b_1()
                        .border_color(t.line)
                        .bg(t.surface)
                        .cursor_pointer()
                        .child(icon(
                            if folded { "chevronR" } else { "chevron" },
                            12.,
                            t.text_muted,
                        ))
                        .child(div().font_weight(W_STRONG).child(label))
                        .child(
                            div()
                                .text_size(TEXT_XS)
                                .text_color(t.text_faint)
                                .child(members.len().to_string()),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| this.fold_group(&gkey, cx)))
                        .test_support(),
                );
                if !folded {
                    // The group's rows unfold under it (30/11/2026).
                    let mut g = div().flex().flex_col();
                    for r in members {
                        g = g.child(row(s, id, n, &fields, v, rows, r, embedded, t, cx));
                    }
                    body = body.child(crate::ui::unfold(unfold_key, g));
                }
            }
        }
        None => {
            for r in rows {
                body = body.child(row(s, id, n, &fields, v, rows, *r, embedded, t, cx));
            }
        }
    }
    // Totals of amounts, the count.
    let mut sums: Vec<String> = vec![];
    for f in &fields {
        if let FieldKind::Money { currency } = &f.kind {
            let cents: i64 = rows
                .iter()
                .filter_map(|r| s.library.nodes.get(r))
                .filter_map(|rn| match rn.cells.get(&f.id) {
                    Some(Cell::Money(m)) if &m.currency == currency => Some(m.cents),
                    _ => None,
                })
                .sum();
            sums.push(format!(
                "{} {}",
                f.name,
                crate::format::money_cents(cents, currency)
            ));
        }
    }
    let count = crate::i18n::plural(rows.len(), "{} row", "{} rows");
    let n_ticked = ticked.map_or(0, |set| set.len());
    div()
        .min_w(px(total))
        .flex()
        .flex_col()
        .child(head)
        .child(body)
        // Ticked rows: their bar is drawn by the caller, outside the sideways scroll.
        .when(n_ticked == 0, |d| {
            d.child(
                div()
                    .h(px(36.))
                    .pl(px(GUTTER))
                    .pr(px(20.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .text_color(t.text_muted)
                    .child(
                        div()
                            .id(SharedString::from(format!("lib-row-add-{id}")))
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .cursor_pointer()
                            .hover(|d| d.text_color(t.text))
                            .child(icon("plus", 13., t.text_muted))
                            .child(tr("New row"))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                if let Some(r) = this.new_row(id, vec![], cx) {
                                    this.edit_cell(r, TITLE, window, cx);
                                }
                            }))
                            .test_support(),
                    )
                    .child(
                        div()
                            .pl(px(16.))
                            .text_size(TEXT_XS)
                            .text_color(t.text_faint)
                            .child(
                                std::iter::once(count)
                                    .chain(sums)
                                    .collect::<Vec<_>>()
                                    .join(" · "),
                            ),
                    ),
            )
        })
}

/// Over the rows ticked (mockup 71b): how many, Duplicate, Move to trash, the cross.
fn tick_bar(table: PageId, n: usize, locked: bool, t: &Tokens, cx: &mut Context<CleisApp>) -> Div {
    let mut actions = vec![];
    if !locked {
        actions.push(
            button("lib-ticked-dup", t, BtnKind::Ghost, true)
                .child(icon("copy", 13., t.text_muted))
                .child(tr("Duplicate"))
                .on_click(cx.listener(move |this, _, _, cx| this.duplicate_ticked(table, cx)))
                .test_support()
                .into_any_element(),
        );
        actions.push(
            button("lib-ticked-delete", t, BtnKind::Ghost, true)
                .text_color(t.danger_text)
                .child(icon("trash", 13., t.danger_text))
                // D-183: the rows go to the Library's trash, as items and contacts do.
                .child(tr("Move to trash"))
                .on_click(cx.listener(move |this, _, _, cx| this.trash_ticked(table, cx)))
                .test_support()
                .into_any_element(),
        );
    }
    crate::ui::pick_pill(
        "lib-ticked",
        t,
        n,
        actions,
        icon_button("lib-ticked-clear", t, "x", true)
            .tooltip(tip(tr("Clear the selection")))
            .on_click(cx.listener(move |this, _, _, cx| this.untick_rows(cx)))
            .test_support()
            .into_any_element(),
    )
}

/// Rows grouped by a field: people (a row in each of its people's groups) or a choice.
fn groups(
    s: &Session,
    n: &Node,
    gf: &Field,
    rows: &[PageId],
) -> Vec<(String, String, Vec<PageId>)> {
    let ui = &s.library;
    let mut out: Vec<(String, String, Vec<PageId>)> = vec![];
    let mut none = vec![];
    match &gf.kind {
        FieldKind::People => {
            let mut map: BTreeMap<MemberId, Vec<PageId>> = BTreeMap::new();
            for r in rows {
                match ui.nodes.get(r).and_then(|rn| rn.cells.get(&gf.id)) {
                    Some(Cell::People(p)) if !p.is_empty() => {
                        for m in p {
                            map.entry(*m).or_default().push(*r);
                        }
                    }
                    _ => none.push(*r),
                }
            }
            let mut named: Vec<(String, String, Vec<PageId>)> = map
                .into_iter()
                .map(|(m, rs)| {
                    (
                        m.to_string(),
                        super::agenda::person_name(s, &cleis_core::work::Person::Member(m)),
                        rs,
                    )
                })
                .collect();
            named.sort_by_key(|x| x.1.to_lowercase());
            out.extend(named);
        }
        FieldKind::Choice { options } => {
            for o in options {
                let rs: Vec<PageId> = rows
                    .iter()
                    .copied()
                    .filter(|r| {
                        matches!(ui.nodes.get(r).and_then(|rn| rn.cells.get(&gf.id)), Some(Cell::Choice(c)) if c == &o.id)
                    })
                    .collect();
                out.push((o.id.clone(), o.label.clone(), rs));
            }
            none = rows
                .iter()
                .copied()
                .filter(|r| {
                    !matches!(ui.nodes.get(r).and_then(|rn| rn.cells.get(&gf.id)), Some(Cell::Choice(c)) if options.iter().any(|o| &o.id == c))
                })
                .collect();
        }
        _ => {
            none = rows.to_vec();
        }
    }
    let _ = n;
    if !none.is_empty() {
        out.push((
            "-".into(),
            crate::trf!("No {}", gf.name.to_lowercase()),
            none,
        ));
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn row(
    s: &Session,
    table: PageId,
    n: &Node,
    fields: &[&Field],
    v: Option<&View>,
    shown: &[PageId],
    r: PageId,
    embedded: bool,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> AnyElement {
    let Some(rn) = s.library.nodes.get(&r) else {
        return div().into_any_element();
    };
    let ticked = ticked_in(&s.library.table, table);
    let on = ticked.is_some_and(|set| set.contains(&r));
    let selected = s.library.open == Some(r) || on;
    let group = SharedString::from(format!("lrow-{r}"));
    let order: Vec<PageId> = shown.to_vec();
    let sweep_order = order.clone();
    // Mockup 68g: values wrapped on several lines make the row as tall as the longest.
    let wrap: Vec<String> = v.map(|v| v.wrap.clone()).unwrap_or_default();
    let wrapped = fields.iter().any(|f| wrap.contains(&f.id));
    let view_id = v.map(|v| v.id.clone());
    let mut d = div()
        .id(SharedString::from(format!("lib-row-{r}")))
        .group(group.clone())
        .w_full()
        .when(!wrapped, |d| d.h(px(ROW)).items_center())
        .when(wrapped, |d| d.min_h(px(ROW)).items_stretch())
        .flex()
        .border_b_1()
        .border_color(t.line)
        .when(selected, |d| d.bg(t.accent_soft))
        // Its box (30/11/2026): seen on hover, always once a row is ticked; Shift extends.
        .child(
            div()
                .id(SharedString::from(format!("lib-tick-{r}")))
                .w(px(GUTTER))
                .h_full()
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .child(
                    div()
                        .when(ticked.is_none(), |d| {
                            d.invisible().group_hover(group.clone(), |d| d.visible())
                        })
                        .child(tick_box(t, on, false)),
                )
                // Pressed: ticked (or unticked) at once; held and swept over other rows, they
                // follow (12:52). Shift: every row since the last one.
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, ev: &gpui_kit::MouseDownEvent, window, cx| {
                        cx.stop_propagation();
                        // The keys of the rows ticked (Esc, Ctrl+C, Ctrl+D) need the keyboard.
                        if let Some(s) = this.session() {
                            let f = s.main_focus.clone();
                            window.focus(&f, cx);
                        }
                        this.tick_row(table, r, ev.modifiers.shift, &order, cx);
                        if !ev.modifiers.shift
                            && let Some(s) = this.session()
                        {
                            let on =
                                ticked_in(&s.library.table, table).is_some_and(|x| x.contains(&r));
                            s.library.table.tick_drag = Some((table, on, r));
                        }
                    }),
                )
                .on_click(|_, _, cx| cx.stop_propagation())
                .test_support(),
        )
        .on_mouse_move(
            cx.listener(move |this, ev: &gpui_kit::MouseMoveEvent, _, cx| {
                this.tick_sweep(
                    table,
                    r,
                    ev.pressed_button == Some(MouseButton::Left),
                    &sweep_order,
                    cx,
                )
            }),
        )
        // The row under the pointer lightly, the value under it as strongly as before, its
        // edges brighter than the lines: lines and the value stay apart (D-155).
        .hover(|d| d.bg(t.surface_hover.opacity(ROW_HOVER)))
        .on_mouse_down(
            MouseButton::Right,
            super::ctx::on_right(super::ctx::CtxTarget::Lib(Some(r), Some(rn.space)), cx),
        );
    let k = stretch(&s.library.table, table, fields);
    for f in fields {
        let w = width_of(&s.library.table, table, f) * k;
        let on_wrap = wrap.contains(&f.id);
        let fid = f.id.clone();
        let view = view_id.clone();
        let aimed =
            s.ctx.as_ref().is_some_and(|m| {
                matches!(m.target, super::ctx::CtxTarget::Table(_, TableAt::Cell))
            }) && s.library.table.ctx.as_ref().is_some_and(|c| {
                c.row == Some(r) && c.field.as_deref() == Some(f.id.as_str()) && c.option.is_none()
            });
        d = d.child(
            div()
                // An id: GPUI follows the hover from one frame to the next only for an element
                // with one (without, the value lit late, with its row, 30/11/2026).
                .id(SharedString::from(format!("lib-cellbox-{r}-{}", f.id)))
                .relative()
                .w(px(w))
                .flex_none()
                .when(!wrapped, |d| d.h_full())
                .when(wrapped, |d| d.min_h(px(ROW)))
                .px(px(6.))
                .when(on_wrap, |d| d.py(px(10.)))
                .border_r_1()
                .border_color(t.line)
                .hover(|d| d.bg(t.surface_hover).border_color(t.line_strong))
                .flex()
                .when(!on_wrap, |d| d.items_center())
                .when(on_wrap, |d| d.items_start())
                .overflow_hidden()
                .child(cell_view(
                    s, table, n, f, r, rn, embedded, false, on_wrap, t, cx,
                ))
                .when(aimed, |d| d.child(super::ctx::aim_ring(t, px(0.))))
                // Mockup 68d: the value's menu, then its row's.
                .when(!n.meta.locked, |d| {
                    d.on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                            let c = TableCtx {
                                table: Some(table),
                                view: view.clone(),
                                field: Some(fid.clone()),
                                row: Some(r),
                                ..Default::default()
                            };
                            this.open_table_ctx(c, TableAt::Cell, ev.position, window, cx)
                        }),
                    )
                })
                .test_support(),
        );
    }
    d.test_support().into_any_element()
}

/// A value as shown (and edited) in a table or on a row's page.
#[allow(clippy::too_many_arguments)]
pub fn cell_view(
    s: &Session,
    table: PageId,
    n: &Node,
    f: &Field,
    r: PageId,
    rn: &Node,
    embedded: bool,
    big: bool,
    wrap: bool,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> AnyElement {
    let ui = &s.library.table;
    // A table in a page acts as on its own page (30/11/2026: the title typed in place too).
    let _ = embedded;
    let fid = f.id.clone();
    let key = format!("lib-cell-{r}-{}", f.id);
    // Being typed.
    if let Some((cr, cf, input, _)) = &ui.cell
        && *cr == r
        && *cf == f.id
    {
        let tab_from = fid.clone();
        return div()
            .w_full()
            // Tab: the next value of the row, then the next row (Shift+Tab: back). The box's
            // Tab and Shift+Tab are actions (indent), taken before they reach it.
            .capture_action({
                let from = tab_from.clone();
                cx.listener(
                    move |this, _: &gpui_kit::component::input::IndentInline, window, cx| {
                        cx.stop_propagation();
                        this.cell_tab(table, r, &from, false, window, cx);
                    },
                )
            })
            .capture_action(cx.listener(
                move |this, _: &gpui_kit::component::input::OutdentInline, window, cx| {
                    cx.stop_propagation();
                    this.cell_tab(table, r, &tab_from, true, window, cx);
                },
            ))
            .child(
                Input::new(input)
                    .id("lib-cell-input")
                    .appearance(false)
                    // Mockup 82b: a name typed in a contact field: the list a click away.
                    .when(f.kind == FieldKind::Contact, |i| {
                        let fid = fid.clone();
                        i.suffix(
                            div()
                                .id("lib-cell-contacts")
                                .px(px(6.))
                                .py(px(1.))
                                .rounded(RADIUS_SM)
                                .bg(t.accent_soft)
                                .text_color(t.accent_text)
                                .text_size(TEXT_XS)
                                .cursor_pointer()
                                .child(tr("Contacts…"))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _, window, cx| {
                                        cx.stop_propagation();
                                        if let Some(s) = this.session() {
                                            s.library.table.cell = None;
                                        }
                                        this.open_pick(r, &fid, window, cx)
                                    }),
                                )
                                .test_support(),
                        )
                    }),
            )
            .into_any_element();
    }
    let picking = ui
        .pick
        .as_ref()
        .is_some_and(|p| p.row == r && p.field == f.id);
    let company_open = ui
        .company
        .as_ref()
        .filter(|(cr, cf, _)| *cr == r && *cf == f.id)
        .map(|(_, _, name)| name.clone());
    let value = rn.cells.get(&f.id);
    let content: AnyElement = match &f.kind {
        // A value like the others (30/11/2026): its text, typed in place; its page only when
        // asked for (the button at its right, on hover), its icon once it has one.
        FieldKind::Title => {
            let has_page = rn.meta.icon.is_some() || rn.blocks.iter().any(|b| !b.text.is_empty());
            // Mockup 69b: the title to the cell's end; Page over it, at the cell's top right
            // corner, on hover.
            div()
                .relative()
                .when(!big && !wrap, |d| d.h_full())
                .flex()
                .items_center()
                .gap(px(6.))
                .min_w_0()
                .flex_1()
                .when(has_page, |d| {
                    d.child(page_icon(t, rn.meta.icon.as_deref(), NodeKind::Page, 14.))
                })
                .child(
                    div()
                        .flex_shrink(1.)
                        .min_w_0()
                        .font_weight(W_STRONG)
                        .when(!wrap, |d| d.truncate())
                        .when(wrap, |d| d.line_height(px(18.)).line_clamp(WRAP_LINES))
                        .child(title_of(&s.library, r)),
                )
                // Mockup 82c (remark of 12:52: the logo alone): the same project in other
                // tables (the same file number); a click lists them.
                .when_some(same_link(s, r, t, cx), |d, l| {
                    // Kept clear of Open, shown at the cell's right on hover.
                    d.child(l).when(!big, |d| d.pr(px(58.)))
                })
                .child(div().flex_1())
                .when(!big, |d| {
                    d.child(
                        div()
                            .id(SharedString::from(format!("lib-open-row-{r}")))
                            .absolute()
                            .top(px(if wrap { -6. } else { 4. }))
                            .right(px(-2.))
                            .h(px(20.))
                            .px(px(6.))
                            .flex()
                            .items_center()
                            .gap(px(4.))
                            .rounded(RADIUS_SM)
                            .border_1()
                            .border_color(t.line_strong)
                            .bg(t.surface_raised)
                            .text_size(TEXT_XS)
                            .text_color(t.text_muted)
                            .invisible()
                            .group_hover(SharedString::from(format!("lrow-{r}")), |d| d.visible())
                            .hover(|d| d.text_color(t.text))
                            .child(icon("expand", 11., t.text_muted))
                            .child(tr(if has_page { "Open" } else { "Page" }))
                            .tooltip(tip(tr(if has_page {
                                "Open its page"
                            } else {
                                "Make it a page: notes, files, tasks"
                            })))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                cx.stop_propagation();
                                this.open_page(r, window, cx)
                            }))
                            .test_support(),
                    )
                })
                .into_any_element()
        }
        FieldKind::Choice { options } => match value {
            Some(Cell::Choice(c)) => match options.iter().find(|o| &o.id == c) {
                Some(o) => label_chip(table, &f.id, Some(r), o, n.meta.locked, t, cx),
                None => div().into_any_element(),
            },
            _ => div().into_any_element(),
        },
        FieldKind::People => match value {
            Some(Cell::People(p)) if !p.is_empty() => {
                let people: Vec<cleis_core::work::Person> = p
                    .iter()
                    .map(|m| cleis_core::work::Person::Member(*m))
                    .collect();
                let mut d = div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .child(super::agenda::faces(s, t, &people));
                if p.len() == 1 || big {
                    let names: Vec<String> = people
                        .iter()
                        .map(|x| super::agenda::person_name(s, x))
                        .collect();
                    d = d.child(div().truncate().text_size(TEXT_SM).child(names.join(", ")));
                }
                d.into_any_element()
            }
            _ => div().into_any_element(),
        },
        // Mockup 82b: a person (its icon), a company of the contacts (its icon, tinted; a click
        // lists its contacts), or a name typed (dashed; a click edits it in place).
        FieldKind::Contact => match value {
            Some(Cell::Contact(c)) => {
                let name = s
                    .contacts
                    .iter()
                    .find(|x| x.id == *c)
                    .map(|x| x.display_name())
                    .unwrap_or_else(|| tr("Contact removed").into());
                chip(t, Tone::Neutral, name, false)
                    .child(icon("user", 11., t.text_muted))
                    .flex_row_reverse()
                    .into_any_element()
            }
            Some(Cell::Text(name)) if !name.is_empty() => match company_named(s, name) {
                Some(co) => div()
                    .id(SharedString::from(format!("lib-company-{r}-{}", f.id)))
                    .flex()
                    .items_center()
                    .gap(px(5.))
                    .h(px(20.))
                    .px(px(8.))
                    .rounded(RADIUS_SM)
                    .bg(t.accent_soft)
                    .text_color(t.accent_text)
                    .text_size(TEXT_XS)
                    .font_weight(W_MEDIUM)
                    .cursor_pointer()
                    .child(icon("briefcase", 11., t.accent_text))
                    .child(co)
                    .on_click({
                        let fid = f.id.clone();
                        let name = name.clone();
                        cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.open_company(r, &fid, &name, cx)
                        })
                    })
                    .test_support()
                    .into_any_element(),
                None => div()
                    .flex()
                    .items_center()
                    .h(px(20.))
                    .px(px(8.))
                    .rounded(RADIUS_SM)
                    .border_1()
                    .border_dashed()
                    .border_color(t.line_strong)
                    .text_color(t.text_muted)
                    .text_size(TEXT_XS)
                    .child(name.clone())
                    .into_any_element(),
            },
            _ => div().into_any_element(),
        },
        FieldKind::Checkbox => {
            let on = matches!(value, Some(Cell::Bool(true)));
            crate::ui::tick_box(t, on).into_any_element()
        }
        FieldKind::Date => match value {
            Some(Cell::Date(d)) => div()
                .text_size(TEXT_SM)
                .when(*d < super::agenda::today(), |x| x.text_color(t.text_muted))
                .child(super::agenda::short_date(*d))
                .into_any_element(),
            _ => div().into_any_element(),
        },
        FieldKind::Tasks => {
            // Mockup 82c: the tasks of the rows that share its number count too.
            let same = super::page_blocks::same_project(s, r);
            let (done, all) = s
                .agenda
                .tasks
                .iter()
                .filter(|k| k.page.is_some_and(|p| same.contains(&p)))
                .fold((0, 0), |(d, a), k| {
                    (d + usize::from(k.done.is_some()), a + 1)
                });
            div()
                .text_size(TEXT_SM)
                .text_color(t.text_muted)
                .child(if all == 0 {
                    "—".to_owned()
                } else {
                    format!("{done}/{all}")
                })
                .into_any_element()
        }
        FieldKind::Formula { expr } => {
            let row = cleis_core::library::FormulaRow {
                fields: &n.fields,
                cells: &rn.cells,
            };
            let out = if expr.trim().is_empty() {
                String::new()
            } else {
                match cleis_core::formula::eval(expr, &row) {
                    Ok(Some(num)) => match num.currency {
                        Some(c) => {
                            crate::format::money_cents((num.value * 100.).round() as i64, &c)
                        }
                        None => {
                            let v = (num.value * 100.).round() / 100.;
                            if v.fract() == 0. {
                                format!("{v:.0}")
                            } else {
                                format!("{v}")
                            }
                        }
                    },
                    Ok(None) => String::new(),
                    Err(_) => "#?".into(),
                }
            };
            div().text_size(TEXT_SM).child(out).into_any_element()
        }
        FieldKind::Multi { options } => match value {
            Some(Cell::Choices(ids)) if !ids.is_empty() => div()
                .flex()
                .items_center()
                .gap(px(4.))
                .min_w_0()
                .overflow_hidden()
                .when(big || wrap, |d| d.flex_wrap().gap_y(px(4.)))
                .children(
                    ids.iter()
                        .filter_map(|id| options.iter().find(|o| &o.id == id))
                        .map(|o| label_chip(table, &f.id, Some(r), o, n.meta.locked, t, cx)),
                )
                .into_any_element(),
            _ => div().into_any_element(),
        },
        // Given when the row was made (D-168): read, never typed.
        FieldKind::AutoId { .. } => div()
            .text_size(TEXT_SM)
            .text_color(t.text_muted)
            .font_family(FONT_MONO)
            .child(value.map(|c| c.display(&f.kind)).unwrap_or_default())
            .into_any_element(),
        FieldKind::Email | FieldKind::Phone => div()
            .text_size(TEXT_SM)
            .text_color(t.accent_text)
            .truncate()
            .child(match (&f.kind, value) {
                (FieldKind::Phone, Some(Cell::Text(v))) => cleis_core::phone::format(v),
                (_, v) => v.map(|c| c.display(&f.kind)).unwrap_or_default(),
            })
            .into_any_element(),
        FieldKind::Created | FieldKind::Edited => {
            let created = matches!(f.kind, FieldKind::Created);
            let (at, who) = if created {
                (rn.meta.created, rn.meta.author)
            } else {
                (rn.meta.updated, rn.meta.editor.or(rn.meta.author))
            };
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .text_size(TEXT_SM)
                .text_color(t.text_muted)
                .when_some(who, |d, m| {
                    d.child(super::agenda::tiny_face(
                        s,
                        t,
                        &cleis_core::work::Person::Member(m),
                    ))
                })
                .child(div().truncate().child(crate::format::date_time(at)))
                .into_any_element()
        }
        FieldKind::Relation { .. } => match value {
            Some(Cell::Pages(ids)) if !ids.is_empty() => div()
                .flex()
                .items_center()
                .gap(px(4.))
                .min_w_0()
                .overflow_hidden()
                .when(big, |d| d.flex_wrap())
                .children(
                    ids.iter()
                        .filter(|p| s.library.nodes.contains_key(p))
                        .map(|p| {
                            let ic = s.library.nodes.get(p).and_then(|x| x.meta.icon.clone());
                            div()
                                .flex()
                                .flex_none()
                                .items_center()
                                .gap(px(4.))
                                .h(px(22.))
                                .px(px(6.))
                                .rounded(RADIUS_SM)
                                .bg(t.surface_active)
                                .text_size(TEXT_SM)
                                .child(page_icon(t, ic.as_deref(), NodeKind::Page, 12.))
                                .child(
                                    div()
                                        .truncate()
                                        .max_w(px(160.))
                                        .child(title_of(&s.library, *p)),
                                )
                        }),
                )
                .into_any_element(),
            _ => div().into_any_element(),
        },
        FieldKind::Rollup {
            relation,
            field,
            how,
        } => {
            let out = rollup_text(s, n, rn, relation, field, *how);
            div()
                .text_size(TEXT_SM)
                .truncate()
                .child(out.unwrap_or_default())
                .into_any_element()
        }
        // D-183: two lines inside the cell, the rest after « … » (it ran out of the cell).
        FieldKind::LongText => div()
            .w_full()
            .min_w_0()
            .overflow_hidden()
            .text_size(TEXT_SM)
            .line_height(px(16.))
            .text_color(t.text_muted)
            .when(!big && !wrap, |d| d.line_clamp(2))
            .when(wrap, |d| d.line_height(px(18.)).line_clamp(WRAP_LINES))
            .child(value.map(|c| c.display(&f.kind)).unwrap_or_default())
            .into_any_element(),
        FieldKind::Url => div()
            .text_size(TEXT_SM)
            .text_color(t.accent_text)
            .truncate()
            .child(value.map(|c| c.display(&f.kind)).unwrap_or_default())
            .into_any_element(),
        _ => div()
            .text_size(TEXT_SM)
            .when(!wrap, |d| d.truncate())
            .when(wrap, |d| d.line_height(px(18.)).line_clamp(WRAP_LINES))
            .child(
                value
                    .map(|c| crate::format::cell(c, &f.kind))
                    .unwrap_or_default(),
            )
            .into_any_element(),
    };
    let space = n.space;
    let kind = f.kind.clone();
    div()
        .id(SharedString::from(key))
        .w_full()
        .when(!wrap, |d| d.h_full().items_center())
        .when(wrap, |d| d.items_start())
        .flex()
        .min_w_0()
        .cursor_pointer()
        .child(content)
        .on_click(cx.listener(move |this, _, window, cx| {
            cx.stop_propagation();
            match &kind {
                FieldKind::Title => {
                    if big {
                        return;
                    }
                    this.edit_cell(r, TITLE, window, cx)
                }
                FieldKind::Checkbox => {
                    let on = this
                        .session()
                        .and_then(|s| s.library.nodes.get(&r))
                        .is_some_and(|x| matches!(x.cells.get(&fid), Some(Cell::Bool(true))));
                    let v = Cell::Bool(!on);
                    this.set_cell(r, &fid, Some(v), cx);
                }
                FieldKind::Tasks
                | FieldKind::Formula { .. }
                | FieldKind::Rollup { .. }
                | FieldKind::Created
                | FieldKind::Edited
                | FieldKind::AutoId { .. } => this.open_page(r, window, cx),
                // Mockup 82b: a name typed (not a contact, not a company) edits in place.
                FieldKind::Contact if this.session().is_some_and(|s| typed_contact(s, r, &fid)) => {
                    this.edit_cell(r, &fid, window, cx)
                }
                FieldKind::Choice { .. }
                | FieldKind::Multi { .. }
                | FieldKind::Relation { .. }
                | FieldKind::People
                | FieldKind::Contact
                | FieldKind::Date => this.open_pick(r, &fid, window, cx),
                _ => this.edit_cell(r, &fid, window, cx),
            }
        }))
        .when(picking && !big, |d| {
            d.child(popup_below_left(
                picker(s, table, f, r, rn, space, t, cx),
                px(ROW - 6.),
            ))
        })
        .when_some(company_open, |d, name| {
            d.child(popup_below_left(
                crate::ui::drop_in(company_card(s, r, &f.id, &name, t, cx)),
                px(ROW - 6.),
            ))
        })
        // On a row's page the values may take several lines: under all of them (D-183).
        .when(picking && big, |d| {
            d.relative().child(crate::ui::popup_under(picker(
                s, table, f, r, rn, space, t, cx,
            )))
        })
        .test_support()
        .into_any_element()
}

/// A rollup's value: the rows its relation points to, their values of the other table's field.
pub fn rollup_text(
    s: &Session,
    n: &Node,
    rn: &Node,
    relation: &str,
    field: &str,
    how: cleis_core::library::Rollup,
) -> Option<String> {
    let rel = n.fields.iter().find(|f| f.id == relation)?;
    let FieldKind::Relation { table: Some(other) } = rel.kind else {
        return None;
    };
    let rows: Vec<PageId> = match rn.cells.get(relation) {
        Some(Cell::Pages(p)) => p
            .iter()
            .filter(|p| {
                s.library
                    .nodes
                    .get(p)
                    .is_some_and(|x| x.meta.trashed.is_none())
            })
            .copied()
            .collect(),
        _ => vec![],
    };
    let on = s.library.nodes.get(&other)?;
    let target = on.fields.iter().find(|f| f.id == field);
    let kind = target.map(|f| f.kind.clone()).unwrap_or(FieldKind::Title);
    let values: Vec<Cell> = rows
        .iter()
        .filter_map(|r| s.library.nodes.get(r))
        .filter_map(|x| match &kind {
            FieldKind::Title => Some(Cell::Text(x.meta.title.clone())),
            _ => target.and_then(|f| x.cells.get(&f.id).cloned()),
        })
        .collect();
    how.apply(rows.len(), &values, &kind)
}

pub fn choice_chip(t: &Tokens, o: &Choice) -> Div {
    let tone = match o.tone.as_deref() {
        Some("ok") => Tone::Ok,
        Some("warn") => Tone::Warn,
        Some("danger") => Tone::Danger,
        Some("set") => Tone::Set,
        Some("auto") => Tone::Auto,
        _ => Tone::Neutral,
    };
    // A coloured dot and the label (mockup Lib-Projects: "● In progress").
    let dot = match tone {
        Tone::Neutral => label_color(t, o.tone.as_deref()),
        Tone::Ok => t.success_text,
        Tone::Warn => t.warning_text,
        Tone::Danger => t.danger_text,
        Tone::Set => t.set_text,
        Tone::Auto => t.auto_text,
    };
    div()
        .flex()
        .items_center()
        .gap(px(6.))
        .text_size(TEXT_SM)
        .when(matches!(tone, Tone::Warn), |d| d.text_color(t.warning_text))
        .child(crate::ui::colour_mark(dot))
        .child(o.label.clone())
}

/// The colours a label takes (mockup 68c): Notion's nine, after the plain one; a label can
/// also have a colour of its own (`#rrggbb`, the wheel).
pub const LABEL_COLORS: [(&str, &str); 10] = [
    ("", "Default"),
    ("gray", "Gray"),
    ("brown", "Brown"),
    ("orange", "Orange"),
    ("yellow", "Yellow"),
    ("green", "Green"),
    ("blue", "Blue"),
    ("purple", "Purple"),
    ("pink", "Pink"),
    ("red", "Red"),
];

/// A label's colour: the palette's, its own, or the older tones (ok, warn…).
pub fn label_color(t: &Tokens, tone: Option<&str>) -> gpui_kit::Hsla {
    let Some(tone) = tone.filter(|x| !x.is_empty()) else {
        return t.text_faint;
    };
    if let Some(i) = LABEL_COLORS.iter().position(|(k, _)| *k == tone) {
        return super::page_blocks::text_tone(t, i as u8);
    }
    if let Some(c) = crate::theme::parse_hex(tone) {
        return crate::theme::fit_contrast(c, t.bg.into(), 3.).into();
    }
    super::page_blocks::tone_color(t, tone)
}

/// The palette's colour after the ones the labels of a column already have (a new label).
pub fn next_label_color(options: &[Choice]) -> Option<String> {
    let used = |k: &str| {
        options
            .iter()
            .filter(|o| o.tone.as_deref() == Some(k))
            .count()
    };
    LABEL_COLORS[1..]
        .iter()
        .map(|(k, _)| *k)
        .min_by_key(|k| used(k))
        .map(str::to_owned)
}

/// A label in a value (mockups 68c): its right-click opens the label's menu (colour, rename…).
fn label_chip(
    table: PageId,
    field: &str,
    row: Option<PageId>,
    o: &Choice,
    locked: bool,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> AnyElement {
    let (fid, oid) = (field.to_owned(), o.id.clone());
    div()
        .id(SharedString::from(format!(
            "lib-label-{}-{}-{}",
            row.map(|r| r.to_string()).unwrap_or_default(),
            field,
            o.id
        )))
        .flex_none()
        .child(choice_chip(t, o))
        .when(!locked, |d| {
            d.on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                    let c = TableCtx {
                        table: Some(table),
                        field: Some(fid.clone()),
                        option: Some(oid.clone()),
                        row,
                        ..Default::default()
                    };
                    this.open_table_ctx(c, TableAt::Label, ev.position, window, cx)
                }),
            )
        })
        .test_support()
        .into_any_element()
}

/// The picker under a choice, people, contact or date value.
#[allow(clippy::too_many_arguments)]
fn picker(
    s: &Session,
    table: PageId,
    f: &Field,
    r: PageId,
    rn: &Node,
    space: cleis_core::SpaceId,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> AnyElement {
    let Some(p) = &s.library.table.pick else {
        return div().into_any_element();
    };
    let q = cleis_core::text::fold(p.query.read(cx).value().trim());
    let fid = f.id.clone();
    s.nav.begin(&format!("pick {r} {fid} {q}"));
    let mut m = menu_box(t)
        .w(px(260.))
        .id("lib-pick")
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        // Tab from a picker's search box too: on to the next value.
        .capture_action({
            let fid = fid.clone();
            cx.listener(
                move |this, _: &gpui_kit::component::input::IndentInline, window, cx| {
                    cx.stop_propagation();
                    this.cell_tab(table, r, &fid, false, window, cx);
                },
            )
        })
        .capture_action({
            let fid = fid.clone();
            cx.listener(
                move |this, _: &gpui_kit::component::input::OutdentInline, window, cx| {
                    cx.stop_propagation();
                    this.cell_tab(table, r, &fid, true, window, cx);
                },
            )
        });
    let value = rn.cells.get(&f.id);
    let clear = {
        let fid = fid.clone();
        menu_item("lib-pick-clear", t, Some("x"), tr("Clear"), false)
            .on_click(cx.listener(move |this, _, _, cx| {
                this.set_cell(r, &fid, None, cx);
                this.close_pick(cx);
            }))
            .test_support()
    };
    match &f.kind {
        FieldKind::Date => {
            let (y, mo) = p.month;
            let first = cleis_core::work::days(y, mo, 1);
            let start = cleis_core::work::week_start(first);
            let picked = match value {
                Some(Cell::Date(d)) => Some(*d),
                _ => None,
            };
            let today = super::agenda::today();
            let mut grid = div().flex().flex_wrap().w(px(7. * 34.));
            for wd in ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"] {
                grid = grid.child(
                    div()
                        .w(px(34.))
                        .h(px(22.))
                        .flex()
                        .justify_center()
                        .text_size(TEXT_XS)
                        .text_color(t.text_faint)
                        .child(tr_dyn(wd)),
                );
            }
            for i in 0..42 {
                let day = start + i;
                let (_, dm, dd) = cleis_core::work::ymd(day);
                let fid = fid.clone();
                grid = grid.child(
                    div()
                        .id(SharedString::from(format!("lib-pick-day-{day}")))
                        .w(px(34.))
                        .h(px(30.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(RADIUS_SM)
                        .cursor_pointer()
                        .text_size(TEXT_SM)
                        .when(dm != mo, |d| d.text_color(t.text_faint))
                        .when(day == today, |d| {
                            d.font_weight(W_STRONG).text_color(t.accent_text)
                        })
                        .when(picked == Some(day), |d| {
                            d.bg(t.primary).text_color(t.primary_ink)
                        })
                        .hover(|d| d.bg(t.surface_hover))
                        .child(dd.to_string())
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.set_cell(r, &fid, Some(Cell::Date(day)), cx);
                            this.close_pick(cx);
                        }))
                        .test_support(),
                );
            }
            m = m
                .w(px(7. * 34. + 10.))
                // A date typed (Enter): "2026-12-05", "05/12/2026"… (30/11/2026).
                .child(search_box(&p.query, "lib-pick-date-text", t, cx))
                .child(
                    div()
                        .h(px(30.))
                        .flex()
                        .items_center()
                        .child(
                            div()
                                .flex_1()
                                .pl(px(6.))
                                .font_weight(W_STRONG)
                                .child(month_name(y, mo)),
                        )
                        .child(
                            icon_button("lib-pick-prev", t, "chevronL", true)
                                .tooltip(tip(tr("Previous month")))
                                .on_click(cx.listener(|this, _, _, cx| this.pick_month(-1, cx)))
                                .test_support(),
                        )
                        .child(
                            icon_button("lib-pick-next", t, "chevronR", true)
                                .tooltip(tip(tr("Next month")))
                                .on_click(cx.listener(|this, _, _, cx| this.pick_month(1, cx)))
                                .test_support(),
                        ),
                )
                .child(grid)
                .child(div().h(px(1.)).my(px(4.)).bg(t.line))
                .child(clear);
        }
        FieldKind::Choice { options } | FieldKind::Multi { options } => {
            let multi = matches!(f.kind, FieldKind::Multi { .. });
            let locked = s.library.nodes.get(&table).is_some_and(|x| x.meta.locked);
            let fid2 = fid.clone();
            m = m.child(search_box(&p.query, "lib-pick-search", t, cx));
            let have: Vec<String> = match value {
                Some(Cell::Choices(v)) => v.clone(),
                Some(Cell::Choice(c)) => vec![c.clone()],
                _ => vec![],
            };
            let mut list = nav_list(s);
            let mut k = 0;
            let mut exact = false;
            for o in options {
                let label = cleis_core::text::fold(&o.label);
                if !q.is_empty() && !label.contains(&q) {
                    continue;
                }
                exact |= label == q;
                let on = have.contains(&o.id);
                let oid = o.id.clone();
                let fid = fid.clone();
                let act: NavAct = std::rc::Rc::new(move |this, _, cx| {
                    if multi {
                        this.toggle_choice(r, &fid, &oid, cx)
                    } else {
                        this.set_cell(r, &fid, Some(Cell::Choice(oid.clone())), cx);
                        this.close_pick(cx);
                    }
                });
                let sel = s.nav.line(Some(k), act.clone());
                k += 1;
                list = list.child(
                    div()
                        .id(SharedString::from(format!(
                            "lib-pick-{}-{}",
                            if multi { "tag" } else { "opt" },
                            o.label
                        )))
                        .h(px(30.))
                        .flex_none()
                        .px(px(8.))
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .rounded(RADIUS_SM)
                        .cursor_pointer()
                        .when(on && !multi, |d| d.bg(t.accent_soft))
                        .when(sel, |d| d.bg(t.surface_hover))
                        .hover(|d| d.bg(t.surface_hover))
                        .when(multi, |d| d.child(crate::ui::tick_box(t, on)))
                        .child(choice_chip(t, o))
                        .group(SharedString::from(format!("lpick-{}", o.id)))
                        // Mockup 68c2: the label's menu, by a right-click or its "…".
                        .when(!locked, |d| {
                            let menu = {
                                let (fid, oid) = (fid2.clone(), o.id.clone());
                                move |this: &mut CleisApp,
                                      pos: gpui_kit::Point<gpui_kit::Pixels>,
                                      window: &mut Window,
                                      cx: &mut Context<CleisApp>| {
                                    let c = TableCtx {
                                        table: Some(table),
                                        field: Some(fid.clone()),
                                        option: Some(oid.clone()),
                                        row: Some(r),
                                        ..Default::default()
                                    };
                                    this.open_table_ctx(c, TableAt::Label, pos, window, cx)
                                }
                            };
                            let m2 = menu.clone();
                            d.child(div().flex_1())
                                .child(
                                    crate::ui::hover_more(
                                        SharedString::from(format!("lib-pick-more-{}", o.id)),
                                        t,
                                    )
                                    .invisible()
                                    .group_hover(
                                        SharedString::from(format!("lpick-{}", o.id)),
                                        |d| d.visible(),
                                    )
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, ev: &MouseDownEvent, w, cx| {
                                            m2(this, ev.position, w, cx)
                                        }),
                                    )
                                    .test_support(),
                                )
                                .on_mouse_down(
                                    MouseButton::Right,
                                    cx.listener(move |this, ev: &MouseDownEvent, w, cx| {
                                        menu(this, ev.position, w, cx)
                                    }),
                                )
                        })
                        .on_click(cx.listener(move |this, _, w, cx| act(this, w, cx)))
                        .test_support(),
                );
            }
            if !q.is_empty()
                && !exact
                && !s.library.nodes.get(&table).is_some_and(|x| x.meta.locked)
            {
                let typed = p.query.read(cx).value().trim().to_string();
                let fid = fid.clone();
                let act: NavAct = std::rc::Rc::new(move |this, _, cx| {
                    this.create_option(table, r, &fid, &typed, cx)
                });
                let sel = s.nav.line(Some(k), act.clone());
                let typed = p.query.read(cx).value().trim().to_string();
                list = list.child(
                    menu_item(
                        "lib-pick-create",
                        t,
                        Some("plus"),
                        crate::trf!("Create “{}”", typed),
                        false,
                    )
                    .when(sel, |d| d.bg(t.surface_hover))
                    .on_click(cx.listener(move |this, _, w, cx| act(this, w, cx)))
                    .test_support(),
                );
            }
            m = m
                .child(list)
                .child(div().h(px(1.)).my(px(4.)).bg(t.line))
                .child(nav_clear(s, &fid, r, t, cx));
        }
        FieldKind::Relation { table: other } => {
            m = m.child(search_box(&p.query, "lib-pick-search", t, cx));
            let have: Vec<PageId> = match value {
                Some(Cell::Pages(v)) => v.clone(),
                _ => vec![],
            };
            match other.and_then(|o| s.library.nodes.get(&o).map(|n| (o, n))) {
                None => {
                    m = m.child(
                        div()
                            .p(px(8.))
                            .text_color(t.text_faint)
                            .child(tr("Choose its table in the field's settings")),
                    )
                }
                Some((o, on)) => {
                    let rows = view_rows(s, o, on, None);
                    let mut list = nav_list(s);
                    let mut k = 0;
                    for row in rows {
                        let title = title_of(&s.library, row);
                        if !q.is_empty() && !cleis_core::text::fold(&title).contains(&q) {
                            continue;
                        }
                        if k >= 60 {
                            break;
                        }
                        let checked = have.contains(&row);
                        let fid = fid.clone();
                        let ic = s.library.nodes.get(&row).and_then(|x| x.meta.icon.clone());
                        let act: NavAct = std::rc::Rc::new(move |this, _, cx| {
                            this.toggle_relation(r, &fid, row, cx)
                        });
                        let sel = s.nav.line(Some(k), act.clone());
                        k += 1;
                        list = list.child(
                            div()
                                .id(SharedString::from(format!("lib-pick-rel-{row}")))
                                .h(px(30.))
                                .flex_none()
                                .px(px(8.))
                                .flex()
                                .items_center()
                                .gap(px(8.))
                                .rounded(RADIUS_SM)
                                .cursor_pointer()
                                .when(sel, |d| d.bg(t.surface_hover))
                                .hover(|d| d.bg(t.surface_hover))
                                .child(crate::ui::tick_box(t, checked))
                                .child(page_icon(t, ic.as_deref(), NodeKind::Page, 14.))
                                .child(div().flex_1().truncate().child(title))
                                .on_click(cx.listener(move |this, _, w, cx| act(this, w, cx)))
                                .test_support(),
                        );
                    }
                    m = m.child(list);
                }
            }
            m = m
                .child(div().h(px(1.)).my(px(4.)).bg(t.line))
                .child(nav_clear(s, &fid, r, t, cx));
        }
        FieldKind::People => {
            let people = people_of(s, space);
            let have: Vec<MemberId> = match value {
                Some(Cell::People(p)) => p.clone(),
                _ => vec![],
            };
            if people.is_empty() {
                // Its box kept out of sight: Tab still goes on from here.
                m = m.child(div().size_0().overflow_hidden().child(search_box(
                    &p.query,
                    "lib-pick-search",
                    t,
                    cx,
                )));
                m = m.child(
                    div()
                        .p(px(8.))
                        .text_color(t.text_faint)
                        .child(tr("People are the members of an organization")),
                );
            } else {
                m = m.child(search_box(&p.query, "lib-pick-search", t, cx));
            }
            let mut list = nav_list(s);
            let mut k = 0;
            for (mid, name) in people {
                if !q.is_empty() && !cleis_core::text::fold(&name).contains(&q) {
                    continue;
                }
                let on = have.contains(&mid);
                let fid = fid.clone();
                let act: NavAct =
                    std::rc::Rc::new(move |this, _, cx| this.toggle_person(r, &fid, mid, cx));
                let sel = s.nav.line(Some(k), act.clone());
                k += 1;
                list = list.child(
                    div()
                        .id(SharedString::from(format!("lib-pick-person-{mid}")))
                        .h(px(30.))
                        .flex_none()
                        .px(px(8.))
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .rounded(RADIUS_SM)
                        .cursor_pointer()
                        .when(sel, |d| d.bg(t.surface_hover))
                        .hover(|d| d.bg(t.surface_hover))
                        .child(crate::ui::tick_box(t, on))
                        .child(super::agenda::tiny_face(
                            s,
                            t,
                            &cleis_core::work::Person::Member(mid),
                        ))
                        .child(name)
                        .on_click(cx.listener(move |this, _, w, cx| act(this, w, cx)))
                        .test_support(),
                );
            }
            m = m.child(list);
        }
        FieldKind::Contact => {
            m = m.child(search_box(&p.query, "lib-pick-search", t, cx));
            let mut list = nav_list(s);
            let mut k = 0;
            // Not in the contacts: the name typed is the value (a brand, a company…).
            let typed = p.query.read(cx).value().trim().to_owned();
            // Mockup 82b: the companies of the contacts (their Company field) first.
            let companies: Vec<(String, usize)> = companies(s)
                .into_iter()
                .filter(|(c, _)| q.is_empty() || cleis_core::text::fold(c).contains(&q))
                .take(20)
                .collect();
            let head = |label: &'static str, name: &str| {
                div()
                    .h(px(24.))
                    .px(px(8.))
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .text_size(TEXT_XS)
                    .text_color(t.text_faint)
                    .child(icon(name, 11., t.text_faint))
                    .child(tr(label))
            };
            if !companies.is_empty() {
                list = list.child(head("Companies", "briefcase"));
            }
            for (co, n) in companies {
                let fid = fid.clone();
                let name = co.clone();
                let act: NavAct = std::rc::Rc::new(move |this, _, cx| {
                    this.set_cell(r, &fid, Some(Cell::Text(name.clone())), cx);
                    this.close_pick(cx);
                });
                let sel = s.nav.line(Some(k), act.clone());
                k += 1;
                list = list.child(
                    menu_item(
                        format!("lib-pick-company-{}", cleis_core::text::fold(&co)),
                        t,
                        Some("briefcase"),
                        co,
                        false,
                    )
                    .child(div().flex_1())
                    .child(
                        div()
                            .text_size(TEXT_XS)
                            .text_color(t.text_faint)
                            .child(crate::i18n::plural(n, "{} contact", "{} contacts")),
                    )
                    .when(sel, |d| d.bg(t.surface_hover))
                    .on_click(cx.listener(move |this, _, w, cx| act(this, w, cx)))
                    .test_support(),
                );
            }
            let mut people_head = false;
            // D-184: a contact found comes first (Enter takes it), the name typed after.
            let mut shown = 0;
            for c in &s.contacts {
                let name = c.display_name();
                if !q.is_empty()
                    && !cleis_core::text::fold(&name).contains(&q)
                    && !cleis_core::text::fold(&c.company).contains(&q)
                {
                    continue;
                }
                if !people_head {
                    people_head = true;
                    list = list.child(head("People", "users"));
                }
                shown += 1;
                if shown > 40 {
                    break;
                }
                let cid = c.id;
                let fid = fid.clone();
                let act: NavAct = std::rc::Rc::new(move |this, _, cx| {
                    this.set_cell(r, &fid, Some(Cell::Contact(cid)), cx);
                    this.close_pick(cx);
                });
                let sel = s.nav.line(Some(k), act.clone());
                k += 1;
                let company = c.company.clone();
                list = list.child(
                    menu_item(
                        format!("lib-pick-contact-{cid}"),
                        t,
                        Some("user"),
                        name,
                        false,
                    )
                    .when(!company.is_empty(), |d| {
                        d.child(div().flex_1()).child(
                            div()
                                .text_size(TEXT_XS)
                                .text_color(t.text_faint)
                                .truncate()
                                .child(company),
                        )
                    })
                    .when(sel, |d| d.bg(t.surface_hover))
                    .on_click(cx.listener(move |this, _, w, cx| act(this, w, cx)))
                    .test_support(),
                );
            }
            if !typed.is_empty() {
                let fid = fid.clone();
                let label = crate::trf!("Use “{}”", typed);
                let act: NavAct = std::rc::Rc::new(move |this, _, cx| {
                    this.set_cell(r, &fid, Some(Cell::Text(typed.clone())), cx);
                    this.close_pick(cx);
                });
                let sel = s.nav.line(Some(k), act.clone());
                list = list.child(
                    menu_item("lib-pick-contact-typed", t, Some("plus"), label, false)
                        .when(sel, |d| d.bg(t.surface_hover))
                        .on_click(cx.listener(move |this, _, w, cx| act(this, w, cx)))
                        .test_support(),
                );
            }
            m = m
                .child(list)
                .child(div().h(px(1.)).my(px(4.)).bg(t.line))
                .child(nav_clear(s, &fid, r, t, cx));
        }
        _ => {}
    }
    // Audit of 09/12 (point 25): it drops in as the table's other menus.
    crate::ui::drop_in(key_nav(m, cx)).into_any_element()
}

/// The lines of a cell's picker, scrolled by the keyboard (D-184).
fn nav_list(s: &Session) -> gpui_kit::Stateful<Div> {
    div()
        .id("lib-pick-list")
        .flex()
        .flex_col()
        .max_h(px(300.))
        .overflow_y_scroll()
        .track_scroll(&s.nav.scroll)
}

/// Clear, reached by the keyboard too (last line).
fn nav_clear(
    s: &Session,
    fid: &str,
    r: PageId,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> impl IntoElement {
    let fid = fid.to_owned();
    let act: NavAct = std::rc::Rc::new(move |this, _, cx| {
        this.set_cell(r, &fid, None, cx);
        this.close_pick(cx);
    });
    let sel = s.nav.line(None, act.clone());
    menu_item("lib-pick-clear", t, Some("x"), tr("Clear"), false)
        .when(sel, |d| d.bg(t.surface_hover))
        .on_click(cx.listener(move |this, _, w, cx| act(this, w, cx)))
        .test_support()
}

fn tr_dyn(s: &str) -> String {
    crate::i18n::tr_dynamic(s)
}

fn month_name(y: i64, m: u32) -> String {
    const MONTHS: [&str; 12] = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    format!(
        "{} {y}",
        tr_dyn(MONTHS[(m as usize).saturating_sub(1).min(11)])
    )
}

fn field_menu(
    s: &Session,
    table: PageId,
    f: &Field,
    v: Option<&View>,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> AnyElement {
    let fid = f.id.clone();
    let mut m = menu_box(t)
        .w(px(250.))
        .id("lib-field-menu")
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
    let item = |id: &str, ico: &str, label: &str| {
        menu_item(
            SharedString::from(id.to_owned()),
            t,
            Some(ico),
            label.to_owned(),
            false,
        )
    };
    {
        let fid = fid.clone();
        m = m.child(
            item("lib-field-rename", "pen", tr("Rename"))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.start_lib_rename(Renaming::Field(table, fid.clone()), window, cx)
                }))
                .test_support(),
        );
    }
    // Mockup 68g: the column's values on several lines, in this view.
    if let Some(v) = v {
        let on = v.wrap.contains(&f.id);
        let (fid, vid) = (fid.clone(), v.id.clone());
        m = m.child(
            menu_item("lib-field-wrap", t, None, tr("Wrap text"), false)
                .relative()
                .pl(px(32.))
                .child(
                    div()
                        .absolute()
                        .left(px(8.))
                        .child(crate::ui::tick_box(t, on)),
                )
                .on_click(
                    cx.listener(move |this, _, _, cx| this.toggle_wrap(table, &vid, &fid, cx)),
                )
                .test_support(),
        );
    }
    if let Some(v) = v {
        for (asc, label, ico) in [
            (true, tr("Sort ascending"), "arrowU"),
            (false, tr("Sort descending"), "arrowD"),
        ] {
            let fid = fid.clone();
            let vid = v.id.clone();
            let on = v.sort.as_ref() == Some(&(f.id.clone(), asc));
            m =
                m.child(
                    item(&format!("lib-field-sort-{asc}"), ico, label)
                        .when(on, |d| d.bg(t.accent_soft))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.sort_view(table, &vid, &fid, asc, cx)
                        }))
                        .test_support(),
                );
        }
        if f.id != TITLE {
            let fid = fid.clone();
            let vid = v.id.clone();
            m = m.child(
                item("lib-field-hide", "eye", tr("Hide in this view"))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.hide_field(table, &vid, &fid, true, cx)
                    }))
                    .test_support(),
            );
        }
    }
    // Options of a choice: renamed, coloured, removed, added.
    if let FieldKind::Choice { options } = &f.kind {
        m = m.child(div().h(px(1.)).my(px(4.)).bg(t.line)).child(
            div()
                .px(px(8.))
                .py(px(4.))
                .text_size(TEXT_XS)
                .font_weight(W_STRONG)
                .text_color(t.text_muted)
                .child(tr("Options")),
        );
        for o in options {
            let renaming = s
                .library
                .table
                .rename
                .as_ref()
                .filter(|(r, _, _)| *r == Renaming::Option(table, f.id.clone(), o.id.clone()))
                .map(|(_, i, _)| i.clone());
            let oid = o.id.clone();
            let fid2 = fid.clone();
            let next_tone = match o.tone.as_deref() {
                None => Some("set"),
                Some("set") => Some("ok"),
                Some("ok") => Some("warn"),
                Some("warn") => Some("danger"),
                Some("danger") => Some("auto"),
                _ => None,
            };
            m = m.child(
                div()
                    .h(px(30.))
                    .px(px(8.))
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .child(
                        div()
                            .id(SharedString::from(format!("lib-opt-tone-{}", o.id)))
                            .cursor_pointer()
                            .child(choice_chip(
                                t,
                                &Choice {
                                    label: String::new(),
                                    ..o.clone()
                                },
                            ))
                            .on_click({
                                let fid = fid2.clone();
                                let oid = oid.clone();
                                cx.listener(move |this, _, _, cx| {
                                    this.tone_option(table, &fid, &oid, next_tone, cx)
                                })
                            })
                            .test_support(),
                    )
                    .map(|d| match renaming {
                        Some(input) => {
                            d.child(div().flex_1().child(Input::new(&input).id("option-rename")))
                        }
                        None => d.child(
                            div()
                                .id(SharedString::from(format!("lib-opt-name-{}", o.id)))
                                .flex_1()
                                .cursor_text()
                                .child(o.label.clone())
                                .on_click({
                                    let fid = fid2.clone();
                                    let oid = oid.clone();
                                    cx.listener(move |this, _, window, cx| {
                                        this.start_lib_rename(
                                            Renaming::Option(table, fid.clone(), oid.clone()),
                                            window,
                                            cx,
                                        )
                                    })
                                })
                                .test_support(),
                        ),
                    })
                    .child(
                        div()
                            .id(SharedString::from(format!("lib-opt-del-{}", o.id)))
                            .cursor_pointer()
                            .child(icon("x", 12., t.text_faint))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.remove_option(table, &fid2, &oid, cx)
                            }))
                            .test_support(),
                    ),
            );
        }
        let fid = fid.clone();
        m =
            m.child(
                item("lib-opt-add", "plus", tr("Add an option"))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.add_option(table, &fid, window, cx)
                    }))
                    .test_support(),
            );
    }
    if let FieldKind::Formula { .. } = &f.kind {
        let fid = fid.clone();
        m = m.child(
            item("lib-field-formula", "sigma", tr("Edit the formula"))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.edit_formula(table, &fid, window, cx)
                }))
                .test_support(),
        );
    }
    if f.id != TITLE {
        m = m.child(div().h(px(1.)).my(px(4.)).bg(t.line)).child(
            menu_item(
                "lib-field-delete",
                t,
                Some("trash"),
                tr("Delete the column"),
                true,
            )
            .on_click(cx.listener(move |this, _, _, cx| this.remove_field(table, &fid, cx)))
            .test_support(),
        );
    }
    m.into_any_element()
}

/// A field opened in the panel of a table's fields (D-154): its name, its labels and their
/// colours (a choice), the column taken away.
fn field_editor(
    s: &Session,
    table: PageId,
    f: &Field,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> Div {
    let fid = f.id.clone();
    let renaming = s
        .library
        .table
        .rename
        .as_ref()
        .filter(|(r, _, _)| *r == Renaming::Field(table, f.id.clone()))
        .map(|(_, i, _)| i.clone());
    let mut d = div()
        .px(px(10.))
        .py(px(8.))
        .flex()
        .flex_col()
        .gap(px(6.))
        .border_t_1()
        .border_color(t.line)
        .bg(t.surface);
    // The name.
    d = d.child(match renaming {
        Some(input) => div()
            .child(Input::new(&input).id("set-field-rename"))
            .into_any_element(),
        None => {
            let fid = fid.clone();
            div()
                .id(SharedString::from(format!("lib-set-rename-{}", f.id)))
                .h(px(28.))
                .px(px(8.))
                .flex()
                .items_center()
                .gap(px(6.))
                .rounded(RADIUS_SM)
                .border_1()
                .border_color(t.line)
                .cursor_text()
                .child(div().flex_1().truncate().child(f.name.clone()))
                .child(icon("pen", 12., t.text_faint))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.start_lib_rename(Renaming::Field(table, fid.clone()), window, cx)
                }))
                .test_support()
                .into_any_element()
        }
    });
    // A relation's table, a rollup's parts (D-164): picked in lists.
    let head = |label: &str| {
        div()
            .pt(px(4.))
            .text_size(TEXT_XS)
            .font_weight(W_STRONG)
            .text_color(t.text_muted)
            .child(crate::i18n::tr_owned(label))
    };
    let pick_row = |id: String, label: String, on: bool| {
        div()
            .id(SharedString::from(id))
            .h(px(26.))
            .px(px(8.))
            .flex()
            .items_center()
            .gap(px(6.))
            .rounded(RADIUS_SM)
            .cursor_pointer()
            .when(on, |d| d.bg(t.accent_soft))
            .hover(|d| d.bg(t.surface_hover))
            .child(
                div()
                    .w(px(14.))
                    .when(on, |d| d.child(icon("check", 12., t.accent_text))),
            )
            .child(div().flex_1().truncate().child(label))
    };
    let space = s.library.nodes.get(&table).map(|n| n.space);
    match &f.kind {
        FieldKind::Relation { table: other } => {
            d = d.child(head("Rows of"));
            for (id, n) in s.library.nodes.iter().filter(|(id, n)| {
                n.meta.kind == NodeKind::Table
                    && **id != table
                    && Some(n.space) == space
                    && n.meta.trashed.is_none()
                    && !n.meta.template
            }) {
                let id = *id;
                let fid = fid.clone();
                d = d.child(
                    pick_row(
                        format!("lib-rel-table-{id}"),
                        n.meta.title.clone(),
                        *other == Some(id),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.set_field_kind(
                            table,
                            &fid,
                            FieldKind::Relation { table: Some(id) },
                            cx,
                        )
                    }))
                    .test_support(),
                );
            }
        }
        FieldKind::Rollup {
            relation,
            field,
            how,
        } => {
            let n = s.library.nodes.get(&table);
            let rels: Vec<&cleis_core::library::Field> = n
                .map(|n| {
                    n.fields
                        .iter()
                        .filter(|x| matches!(x.kind, FieldKind::Relation { .. }))
                        .collect()
                })
                .unwrap_or_default();
            d = d.child(head("Relation"));
            if rels.is_empty() {
                d = d.child(
                    div()
                        .px(px(8.))
                        .text_size(TEXT_SM)
                        .text_color(t.text_faint)
                        .child(tr("Add a relation first")),
                );
            }
            for x in &rels {
                let (fid, rid, f2, h) = (fid.clone(), x.id.clone(), field.clone(), *how);
                d = d.child(
                    pick_row(
                        format!("lib-roll-rel-{}", x.id),
                        x.name.clone(),
                        *relation == x.id,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let k = FieldKind::Rollup {
                            relation: rid.clone(),
                            field: f2.clone(),
                            how: h,
                        };
                        this.set_field_kind(table, &fid, k, cx)
                    }))
                    .test_support(),
                );
            }
            let other = rels
                .iter()
                .find(|x| x.id == *relation)
                .and_then(|x| match x.kind {
                    FieldKind::Relation { table } => table,
                    _ => None,
                });
            if let Some(on) = other.and_then(|o| s.library.nodes.get(&o)) {
                d = d.child(head("Of its field"));
                for x in on.fields.iter() {
                    let fid = fid.clone();
                    let (rel, xid, h) = (relation.clone(), x.id.clone(), *how);
                    let id = if x.kind == FieldKind::Title {
                        String::new()
                    } else {
                        x.id.clone()
                    };
                    let picked = *field == id || (field.is_empty() && x.kind == FieldKind::Title);
                    d = d.child(
                        pick_row(format!("lib-roll-field-{xid}"), x.name.clone(), picked)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let k = FieldKind::Rollup {
                                    relation: rel.clone(),
                                    field: id.clone(),
                                    how: h,
                                };
                                this.set_field_kind(table, &fid, k, cx)
                            }))
                            .test_support(),
                    );
                }
            }
            d = d.child(head("Calculate"));
            for h in cleis_core::library::Rollup::ALL {
                let fid = fid.clone();
                let (rel, f2) = (relation.clone(), field.clone());
                d = d.child(
                    pick_row(
                        format!(
                            "lib-roll-how-{}",
                            h.label().to_lowercase().replace(' ', "-")
                        ),
                        tr_dyn(h.label()),
                        *how == h,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let k = FieldKind::Rollup {
                            relation: rel.clone(),
                            field: f2.clone(),
                            how: h,
                        };
                        this.set_field_kind(table, &fid, k, cx)
                    }))
                    .test_support(),
                );
            }
        }
        _ => {}
    }
    if let Some(options) = f.kind.options() {
        d = d.child(
            div()
                .pt(px(4.))
                .text_size(TEXT_XS)
                .font_weight(W_STRONG)
                .text_color(t.text_muted)
                .child(tr("Labels")),
        );
        const TONES: [Option<&str>; 7] = [
            None,
            Some("accent"),
            Some("set"),
            Some("ok"),
            Some("warn"),
            Some("danger"),
            Some("auto"),
        ];
        for o in options {
            let renaming = s
                .library
                .table
                .rename
                .as_ref()
                .filter(|(r, _, _)| *r == Renaming::Option(table, f.id.clone(), o.id.clone()))
                .map(|(_, i, _)| i.clone());
            let mut swatches = div().flex().items_center().gap(px(3.));
            for tone in TONES {
                let on = o.tone.as_deref() == tone;
                let (fid, oid) = (fid.clone(), o.id.clone());
                swatches = swatches.child(
                    div()
                        .id(SharedString::from(format!(
                            "lib-set-tone-{}-{}",
                            o.id,
                            tone.unwrap_or("none")
                        )))
                        .size(px(14.))
                        .rounded_full()
                        .cursor_pointer()
                        .bg(match tone {
                            Some(x) => super::page_blocks::tone_color(t, x),
                            None => t.text_faint,
                        })
                        .when(on, |d| d.border_2().border_color(t.text))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.tone_option(table, &fid, &oid, tone, cx)
                        }))
                        .test_support(),
                );
            }
            let (fid2, oid) = (fid.clone(), o.id.clone());
            d = d.child(
                div()
                    .min_h(px(30.))
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .map(|d| match renaming {
                        Some(input) => d.child(
                            div()
                                .flex_1()
                                .child(Input::new(&input).id("set-option-rename")),
                        ),
                        None => {
                            let (fid, oid) = (fid2.clone(), oid.clone());
                            d.child(
                                div()
                                    .id(SharedString::from(format!("lib-set-opt-{}", o.id)))
                                    .flex_1()
                                    .min_w_0()
                                    .cursor_text()
                                    .child(choice_chip(t, o))
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.start_lib_rename(
                                            Renaming::Option(table, fid.clone(), oid.clone()),
                                            window,
                                            cx,
                                        )
                                    }))
                                    .test_support(),
                            )
                        }
                    })
                    .child(swatches)
                    .child(
                        div()
                            .id(SharedString::from(format!("lib-set-opt-del-{}", o.id)))
                            .cursor_pointer()
                            .child(icon("x", 12., t.text_faint))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.remove_option(table, &fid2, &oid, cx)
                            }))
                            .test_support(),
                    ),
            );
        }
        let fid = fid.clone();
        d =
            d.child(
                div()
                    .id(SharedString::from(format!("lib-set-opt-add-{}", f.id)))
                    .h(px(28.))
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .cursor_pointer()
                    .text_color(t.text_muted)
                    .hover(|d| d.text_color(t.text))
                    .child(icon("plus", 12., t.text_muted))
                    .child(tr("Add a label"))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.add_option(table, &fid, window, cx)
                    }))
                    .test_support(),
            );
    }
    if f.id != TITLE {
        d = d.child(
            div()
                .id(SharedString::from(format!("lib-set-del-{}", f.id)))
                .h(px(28.))
                .flex()
                .items_center()
                .gap(px(6.))
                .cursor_pointer()
                .text_color(t.danger_text)
                .child(icon("trash", 12., t.danger_text))
                .child(tr("Delete the column"))
                .on_click(cx.listener(move |this, _, _, cx| this.remove_field(table, &fid, cx)))
                .test_support(),
        );
    }
    d
}

/// A table's column dragged in its Columns menu (D-184).
#[derive(Clone)]
pub struct FieldDrag {
    pub table: PageId,
    pub field: String,
    pub name: SharedString,
}

impl gpui_kit::Render for FieldDrag {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = crate::theme::tokens(cx).clone();
        div()
            .px(px(8.))
            .h(px(28.))
            .flex()
            .items_center()
            .bg(t.surface_raised)
            .border_1()
            .border_color(t.line_strong)
            .rounded(RADIUS_MD)
            .shadow_lg()
            .child(self.name.clone())
    }
}

/// Columns (D-184, mockup 55a): the menu under its button, as in the Vault and the Contacts —
/// Shown then Hidden, dragged by their handle, a box to show or hide, › for a column's
/// settings, Add a column at the end.
fn settings_panel(
    s: &Session,
    id: PageId,
    n: &Node,
    v: Option<&View>,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> AnyElement {
    let locked = n.meta.locked;
    let vid = v.map(|v| v.id.clone()).unwrap_or_default();
    let is_shown = |f: &Field| v.is_none_or(|v| !v.hidden.contains(&f.id));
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
    let mut m = menu_box(t)
        .relative()
        .w(px(290.))
        .max_h(px(560.))
        .id("lib-table-settings-panel")
        .overflow_y_scroll()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
    for shown_part in [true, false] {
        let part: Vec<(usize, &Field)> = n
            .fields
            .iter()
            .enumerate()
            .filter(|(_, f)| is_shown(f) == shown_part)
            .collect();
        if part.is_empty() {
            continue;
        }
        if !shown_part {
            m = m.child(div().h(px(1.)).my(px(4.)).bg(t.line));
        }
        m = m.child(head(if shown_part { "Shown" } else { "Hidden" }));
        for (i, f) in part {
            let fid = f.id.clone();
            let title = f.id == TITLE;
            let open = s.library.table.set_open.as_deref() == Some(f.id.as_str());
            let drag = FieldDrag {
                table: id,
                field: f.id.clone(),
                name: f.name.clone().into(),
            };
            let row = div()
                .id(SharedString::from(format!("lib-set-row-{}", f.id)))
                .group("lib-set-row")
                .h(px(28.))
                .flex_none()
                .px(px(6.))
                .flex()
                .items_center()
                .gap(px(8.))
                .rounded(RADIUS_SM)
                .hover(|d| d.bg(t.surface_hover))
                .when(open, |d| d.bg(t.surface_hover))
                .when(!locked, |d| {
                    d.on_drag(drag, |d: &FieldDrag, _, _, cx| cx.new(|_| d.clone()))
                        .drag_over::<FieldDrag>(|d, _, _, cx| {
                            d.bg(crate::theme::tokens(cx).selection)
                        })
                        .on_drop(cx.listener(move |this, d: &FieldDrag, _, cx| {
                            if d.table == id {
                                this.move_field(id, &d.field, i, cx);
                            }
                        }))
                })
                .child(icon("grip", 14., t.text_faint))
                .child({
                    let (fid, vid) = (fid.clone(), vid.clone());
                    let shown = shown_part;
                    div()
                        .id(SharedString::from(format!("lib-set-show-{}", f.id)))
                        .size(px(16.))
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(RADIUS_SM)
                        .border_1()
                        .border_color(if shown { t.primary } else { t.line_strong })
                        .when(shown, |d| {
                            d.bg(t.primary).child(icon("check", 12., t.primary_ink))
                        })
                        .when(title, |d| d.opacity(0.5))
                        .when(!title, |d| {
                            d.cursor_pointer()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.hide_field(id, &vid, &fid, shown, cx)
                                }))
                        })
                        .test_support()
                })
                .child(icon(field_icon(&f.kind), 14., t.text_muted))
                .child({
                    let fid = fid.clone();
                    div()
                        .id(SharedString::from(format!("lib-set-open-{}", f.id)))
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .flex()
                        .items_center()
                        .gap(px(4.))
                        .cursor_pointer()
                        .child(div().flex_1().truncate().child(f.name.clone()))
                        .when(title, |d| d.child(icon("lock", 12., t.text_faint)))
                        .when(!locked, |d| {
                            d.child(icon(
                                if open { "chevron" } else { "chevronR" },
                                12.,
                                t.text_faint,
                            ))
                        })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(s) = this.session() {
                                let ui = &mut s.library.table;
                                ui.set_open = if ui.set_open.as_deref() == Some(fid.as_str()) {
                                    None
                                } else {
                                    Some(fid.clone())
                                };
                            }
                            cx.notify();
                        }))
                        .test_support()
                });
            m = m.child(row.test_support());
            if open && !locked {
                m = m.child(
                    div()
                        .px(px(6.))
                        .pb(px(6.))
                        .child(field_editor(s, id, f, t, cx)),
                );
            }
        }
    }
    let menus_open = s.library.table.add_field.is_some() || s.ctx.is_some();
    m = m
        // A click elsewhere closes it (30/11/2026), not while one of its menus is open.
        .on_mouse_down_out(cx.listener(move |this, _, _, cx| {
            if menus_open {
                return;
            }
            if let Some(s) = this.session()
                && s.library.table.settings == Some(id)
            {
                s.library.table.settings = None;
                s.library.table.settings_closed = Some((id, std::time::Instant::now()));
                cx.notify();
            }
        }));
    if !locked {
        m = m.child(div().h(px(1.)).my(px(4.)).bg(t.line)).child(
            div()
                .relative()
                .child(
                    menu_item("lib-set-add", t, Some("plus"), tr("Add a column"), false)
                        .on_click(
                            cx.listener(move |this, _, _, cx| this.table_menu(Some(id), 2, cx)),
                        )
                        .test_support(),
                )
                .when(s.library.table.add_field == Some(id), |d| {
                    let mut am = menu_box(t).w(px(200.)).id("lib-add-field-menu");
                    for (k, label) in KINDS {
                        let k = *k;
                        let kind = kind_from(k, "EUR");
                        am = am.child(
                            menu_item(
                                format!("lib-add-field-{k}"),
                                t,
                                Some(field_icon(&kind)),
                                *label,
                                false,
                            )
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.add_table_field(id, k, window, cx)
                            }))
                            .test_support(),
                        );
                    }
                    d.child(popup_below_left(
                        menu_in("lib-menu-in", div().child(am)),
                        px(28.),
                    ))
                }),
        );
    }
    m.child(table_switches(n, id, t, cx))
        .test_support()
        .into_any_element()
}

/// The table's switches (10/12/2026, user's request), off unless turned on: its rows are
/// projects (the Project of a task or an event, the Tasks block, Billing); its dates are in the
/// Calendar (a layer From Cleis), by the date column chosen when it has several.
fn table_switches(n: &Node, id: PageId, t: &Tokens, cx: &mut Context<CleisApp>) -> Div {
    use cleis_core::library::FieldKind;
    let locked = n.meta.locked;
    let dates: Vec<(String, String)> = n
        .fields
        .iter()
        .filter(|f| f.kind == FieldKind::Date)
        .map(|f| (f.id.clone(), f.name.clone()))
        .collect();
    let line = |row_id: &'static str, ico: &'static str, label: &str| {
        div()
            .id(row_id)
            .h(px(32.))
            .flex_none()
            .px(px(8.))
            .flex()
            .items_center()
            .gap(px(8.))
            .rounded(RADIUS_SM)
            .child(icon(ico, 14., t.text_muted))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(crate::i18n::tr_owned(label)),
            )
    };
    let projects = n.meta.projects;
    let shown = n
        .meta
        .calendar
        .as_ref()
        .filter(|c| dates.iter().any(|(d, _)| d == *c))
        .cloned();
    let mut box_ = div()
        .flex()
        .flex_col()
        .child(div().h(px(1.)).my(px(4.)).bg(t.line))
        .child(
            div()
                .px(px(8.))
                .pt(px(6.))
                .pb(px(2.))
                .text_size(TEXT_XS)
                .font_weight(W_MEDIUM)
                .text_color(t.text_muted)
                .child(tr("Table")),
        )
        .child(
            line("lib-set-projects-row", "briefcase", "Rows are projects")
                .tooltip(tip(tr(
                    "Offered as the Project of a task or an event, and in Billing",
                )))
                .child(
                    switch("lib-set-projects", t, projects)
                        .when(locked, |d| d.opacity(0.5))
                        .when(!locked, |d| {
                            d.on_click(cx.listener(move |this, _, _, cx| {
                                this.set_table_projects(id, !projects, cx)
                            }))
                        })
                        .test_support(),
                )
                .test_support(),
        );
    let first = dates.first().map(|(d, _)| d.clone());
    let on = shown.is_some();
    // 11/12/2026 (user's request): only for a table that has a date column.
    if dates.is_empty() {
        return box_;
    }
    box_ = box_.child(
        line("lib-set-calendar-row", "calendar", "Dates in the Calendar")
            .tooltip(tip(tr(
                "Its rows on their day in the Calendar, a layer From Cleis",
            )))
            .child(
                switch("lib-set-calendar", t, on)
                    .when(locked, |d| d.opacity(0.5))
                    .when(!locked, |d| {
                        d.on_click(cx.listener(move |this, _, _, cx| {
                            let to = if on { None } else { first.clone() };
                            this.set_table_calendar(id, to, cx)
                        }))
                    })
                    .test_support(),
            )
            .test_support(),
    );
    // Several date columns: the one shown.
    if on && dates.len() > 1 {
        for (fid, name) in dates {
            let picked = shown.as_deref() == Some(fid.as_str());
            let f2 = fid.clone();
            box_ = box_.child(
                div()
                    .id(SharedString::from(format!("lib-set-cal-{fid}")))
                    .h(px(28.))
                    .flex_none()
                    .pl(px(30.))
                    .pr(px(8.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .rounded(RADIUS_SM)
                    .when(!locked, |d| {
                        d.cursor_pointer()
                            .hover(|d| d.bg(t.surface_hover))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.set_table_calendar(id, Some(f2.clone()), cx)
                            }))
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .when(!picked, |d| d.text_color(t.text_muted))
                            .child(name),
                    )
                    .when(picked, |d| d.child(icon("check", 14., t.text)))
                    .test_support(),
            );
        }
    }
    box_
}

/// The menu of a table's "+": the kinds of column, under it, its right edge on the "+"'s.
fn add_field_menu(id: PageId, t: &Tokens, cx: &mut Context<CleisApp>) -> AnyElement {
    // Its own size (not absolute): `popup_below` aligns it on the right.
    let mut m = menu_box(t).relative().id("lib-add-field-menu");
    for (k, label) in KINDS {
        let k = *k;
        let kind = kind_from(k, "EUR");
        m = m.child(
            menu_item(
                format!("lib-add-field-{k}"),
                t,
                Some(field_icon(&kind)),
                *label,
                false,
            )
            .on_click(
                cx.listener(move |this, _, window, cx| this.add_table_field(id, k, window, cx)),
            )
            .test_support(),
        );
    }
    popup_below(menu_in("lib-menu-in", div().child(m)), px(28.)).into_any_element()
}

/// How strongly a table's row shows the pointer over it (its value: fully).
pub const ROW_HOVER: f32 = 0.4;

/// A view's tab dragged along the others (D-155).
#[derive(Clone)]
pub struct ViewDrag {
    pub table: PageId,
    pub view: String,
    pub name: String,
    pub kind: ViewKind,
}

impl gpui_kit::Render for ViewDrag {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = crate::theme::tokens(cx).clone();
        div()
            .h(px(28.))
            .px(px(10.))
            .flex()
            .items_center()
            .gap(px(6.))
            .rounded(RADIUS_SM)
            .bg(t.surface_raised)
            .border_1()
            .border_color(t.line_strong)
            .shadow_lg()
            .text_size(TEXT_SM)
            .text_color(t.text)
            .font_weight(W_STRONG)
            .child(icon(view_icon(self.kind), 14., t.text))
            .child(self.name.clone())
    }
}

impl CleisApp {
    /// A row's box clicked: ticked or unticked; with Shift, every row from the last one
    /// clicked to this one (in the order shown).
    pub fn tick_row(
        &mut self,
        table: PageId,
        r: PageId,
        shift: bool,
        order: &[PageId],
        cx: &mut Context<Self>,
    ) {
        let Some(s) = self.session() else { return };
        let ui = &mut s.library.table;
        if ui.ticked.as_ref().is_none_or(|(t, _, _)| *t != table) {
            ui.ticked = Some((table, BTreeSet::new(), None));
        }
        if let Some((_, set, last)) = ui.ticked.as_mut() {
            let from = last.and_then(|l| order.iter().position(|x| *x == l));
            let to = order.iter().position(|x| *x == r);
            match (shift, from, to) {
                (true, Some(a), Some(b)) => {
                    let (a, b) = (a.min(b), a.max(b));
                    set.extend(order[a..=b].iter().copied());
                }
                _ => {
                    if !set.remove(&r) {
                        set.insert(r);
                    }
                }
            }
            *last = Some(r);
        }
        cx.notify();
    }

    /// The head's box: every row shown ticked, or none.
    pub fn tick_all_rows(
        &mut self,
        table: PageId,
        rows: &[PageId],
        on: bool,
        cx: &mut Context<Self>,
    ) {
        if let Some(s) = self.session() {
            s.library.table.ticked =
                on.then(|| (table, rows.iter().copied().collect(), rows.last().copied()));
        }
        cx.notify();
    }

    /// The pointer over row `r`, the button held or not: a sweep started on a box ticks it as
    /// the first one; let go, the sweep ends.
    pub fn tick_sweep(
        &mut self,
        table: PageId,
        r: PageId,
        held: bool,
        order: &[PageId],
        cx: &mut Context<Self>,
    ) {
        let Some(s) = self.session() else { return };
        let Some((t, on, from)) = s.library.table.tick_drag else {
            return;
        };
        if !held || t != table {
            s.library.table.tick_drag = None;
            return;
        }
        // Every row from the first one to this one, the pointer moving fast or not.
        let (Some(a), Some(b)) = (
            order.iter().position(|x| *x == from),
            order.iter().position(|x| *x == r),
        ) else {
            return;
        };
        if let Some((tt, set, last)) = s.library.table.ticked.as_mut()
            && *tt == table
        {
            let mut changed = false;
            for x in &order[a.min(b)..=a.max(b)] {
                changed |= if on { set.insert(*x) } else { set.remove(x) };
            }
            if changed {
                *last = Some(r);
                cx.notify();
            }
        }
    }

    /// Keys on ticked rows (12:52): Esc unticks them, Ctrl+C copies them (Ctrl+V puts copies
    /// into the table open, or the one shown), Ctrl+D duplicates them. False when nothing fits.
    pub fn ticked_rows_key(&mut self, k: &gpui_kit::Keystroke, cx: &mut Context<Self>) -> bool {
        let m = &k.modifiers;
        let cmd = if cfg!(target_os = "macos") {
            m.platform
        } else {
            m.control
        };
        let Some(s) = self.session() else {
            return false;
        };
        let ticked = s
            .library
            .table
            .ticked
            .as_ref()
            .map(|(t, set, _)| (*t, set.clone()));
        match (k.key.as_str(), cmd, ticked) {
            ("escape", false, Some(_)) => {
                self.untick_rows(cx);
                true
            }
            ("c", true, Some((table, set))) => {
                let order = super::library::rows_of(&s.library, table);
                let rows: Vec<PageId> = order.into_iter().filter(|r| set.contains(r)).collect();
                // The system's clipboard gets their titles, a line each.
                let text = rows
                    .iter()
                    .filter_map(|r| s.library.nodes.get(r).map(|n| n.meta.title.clone()))
                    .collect::<Vec<_>>()
                    .join("\n");
                s.library.table.row_clip = rows;
                cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(text));
                s.toast = Some(
                    crate::i18n::plural(
                        s.library.table.row_clip.len(),
                        "{} row copied",
                        "{} rows copied",
                    )
                    .into(),
                );
                cx.notify();
                true
            }
            ("d", true, Some((table, _))) => {
                self.duplicate_ticked(table, cx);
                true
            }
            ("v", true, _) if !s.library.table.row_clip.is_empty() => {
                let Some(target) = paste_target(s) else {
                    return false;
                };
                self.paste_rows(target, cx);
                true
            }
            _ => false,
        }
    }

    /// The rows copied, put as new rows at the end of `table` (one Ctrl+Z): their title and
    /// values kept, those of fields the table does not have kept but not shown.
    pub fn paste_rows(&mut self, table: PageId, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let Some(space) = s.library.nodes.get(&table).map(|n| n.space) else {
            return;
        };
        let rows = s.library.table.row_clip.clone();
        let last = super::library::rows_of(&s.library, table)
            .last()
            .and_then(|r| s.library.nodes.get(r))
            .map(|n| n.meta.order);
        let mut made = vec![];
        let mut order = last;
        for r in rows {
            let Some(n) = s.library.nodes.get(&r) else {
                continue;
            };
            let title = n.meta.title.clone();
            if let Ok(doc) = n.doc.copy_as(PageId::new(), &title, Some(table)) {
                let o = cleis_core::library::order_between(order, None);
                let _ = doc.set_order(o);
                order = Some(o);
                let _ = doc.set_trashed(Some(0));
                made.push(doc);
            }
        }
        let n = made.len();
        let mut ids = vec![];
        for d in made {
            let id = d.id;
            s.library
                .nodes
                .insert(id, super::library::Node::new(space, d));
            super::library::save(s, id);
            ids.push(id);
        }
        self.lib_batch(|this| {
            for id in ids {
                this.lib_edit(id, true, |d| d.set_trashed(None), cx);
            }
        });
        if let Some(s) = self.session() {
            s.toast = Some(crate::i18n::plural(n, "{} row pasted", "{} rows pasted").into());
        }
        cx.notify();
    }

    /// Mockup 82b: a company in a contact field clicked: its contacts under it (again: closed).
    pub fn open_company(&mut self, r: PageId, field: &str, name: &str, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let ui = &mut s.library.table;
        ui.company = match &ui.company {
            Some((cr, cf, _)) if *cr == r && cf == field => None,
            _ => Some((r, field.to_owned(), name.to_owned())),
        };
        ui.pick = None;
        cx.notify();
    }

    /// Mockup 82b: the Contacts tab, searched for the company's name.
    pub fn company_in_contacts(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.open_tab(crate::app::Tab::Contacts, None, cx);
        if let Some(s) = self.session() {
            s.library.table.company = None;
            s.contacts_ui.filter = super::contacts::ContactFilter::All;
            s.contacts_ui.query = name.to_owned();
            if let Some(st) = s.contacts_ui.search.clone() {
                let v = name.to_owned();
                st.update(cx, |st, cx| st.set_value(v, window, cx));
            }
        }
        cx.notify();
    }

    pub fn untick_rows(&mut self, cx: &mut Context<Self>) {
        if let Some(s) = self.session() {
            s.library.table.ticked = None;
        }
        cx.notify();
    }

    fn ticked_rows(&mut self, table: PageId) -> Vec<PageId> {
        self.session()
            .and_then(|s| s.library.table.ticked.take())
            .filter(|(t, _, _)| *t == table)
            .map(|(_, set, _)| set.into_iter().collect())
            .unwrap_or_default()
    }

    /// The rows ticked, to the trash (one message for all).
    pub fn trash_ticked(&mut self, table: PageId, cx: &mut Context<Self>) {
        let rows = self.ticked_rows(table);
        let n = rows.len();
        // One Ctrl+Z puts them all back (audit of 09/12).
        self.lib_batch(|this| {
            for r in rows {
                this.trash_page(r, cx);
            }
        });
        if let Some(s) = self.session() {
            s.toast = Some(
                crate::i18n::plural(n, "{} row moved to the trash", "{} rows moved to the trash")
                    .into(),
            );
        }
        cx.notify();
    }

    /// The rows ticked, copied under their table, next to each one.
    pub fn duplicate_ticked(&mut self, table: PageId, cx: &mut Context<Self>) {
        let rows = self.ticked_rows(table);
        let Some(s) = self.session() else { return };
        let mut made = vec![];
        for r in rows {
            let Some(n) = s.library.nodes.get(&r) else {
                continue;
            };
            let title = crate::trf!("{} (copy)", n.meta.title);
            let (space, order) = (n.space, n.meta.order);
            if let Ok(doc) = n.doc.copy_as(PageId::new(), &title, n.meta.parent) {
                let _ = doc.set_order(order + 0.5);
                // Made in the trash, taken out as a step: one Ctrl+Z removes the copies.
                let _ = doc.set_trashed(Some(0));
                made.push((space, doc));
            }
        }
        let n = made.len();
        let mut ids = vec![];
        for (space, d) in made {
            let id = d.id;
            s.library
                .nodes
                .insert(id, super::library::Node::new(space, d));
            super::library::save(s, id);
            ids.push(id);
        }
        self.lib_batch(|this| {
            for id in ids {
                this.lib_edit(id, true, |d| d.set_trashed(None), cx);
            }
        });
        if let Some(s) = self.session() {
            s.toast =
                Some(crate::i18n::plural(n, "{} row duplicated", "{} rows duplicated").into());
        }
        cx.notify();
    }

    /// A view's tab dropped on another: it takes its place, before or after it.
    pub fn drop_view(&mut self, d: &ViewDrag, onto: &str, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let before = s
            .library
            .table
            .view_drop
            .take()
            .filter(|(p, x, _)| *p == d.table && x == onto)
            .is_none_or(|(_, _, b)| b);
        let Some(order) = s
            .library
            .nodes
            .get(&d.table)
            .map(|n| n.views.iter().map(|v| v.id.clone()).collect::<Vec<_>>())
        else {
            return;
        };
        let (Some(i), Some(j)) = (
            order.iter().position(|x| *x == d.view),
            order.iter().position(|x| x == onto),
        ) else {
            cx.notify();
            return;
        };
        if i == j {
            cx.notify();
            return;
        }
        let to = match (before, i < j) {
            (true, true) => j - 1,
            (true, false) => j,
            (false, true) => j,
            (false, false) => j + 1,
        };
        let view = d.view.clone();
        self.lib_change(d.table, |doc| doc.move_view(&view, to), cx);
        cx.notify();
    }
}

// ---------- board and month ----------

/// A row dragged in a board or a month.
#[derive(Clone)]
pub struct RowDrag {
    pub table: PageId,
    pub row: PageId,
    pub title: String,
}

fn card(
    s: &Session,
    table: PageId,
    n: &Node,
    v: &View,
    r: PageId,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> AnyElement {
    let Some(rn) = s.library.nodes.get(&r) else {
        return div().into_any_element();
    };
    let title = title_of(&s.library, r);
    let mut d = div()
        .id(SharedString::from(format!("lib-card-{r}")))
        .p(px(10.))
        .flex()
        .flex_col()
        .gap(px(6.))
        .rounded(RADIUS_MD)
        .bg(t.surface_raised)
        .border_1()
        .border_color(t.line)
        .cursor_pointer()
        .hover(|d| d.border_color(t.line_strong))
        .child(div().font_weight(W_STRONG).child(title.clone()));
    for f in n.fields.iter().filter(|f| !v.hidden.contains(&f.id)) {
        if Some(&f.id) == v.group.as_ref() || f.id == TITLE {
            continue;
        }
        if !matches!(
            f.kind,
            FieldKind::Date | FieldKind::People | FieldKind::Choice { .. } | FieldKind::Contact
        ) {
            continue;
        }
        if rn.cells.contains_key(&f.id) {
            // A date says which one it is (D-183: Due and Start read alike).
            let named = f.kind == FieldKind::Date;
            d = d.child(
                div()
                    .h(px(22.))
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .when(named, |d| {
                        d.child(
                            div()
                                .flex_none()
                                .text_size(TEXT_XS)
                                .text_color(t.text_faint)
                                .child(f.name.clone()),
                        )
                    })
                    .child(cell_view(s, table, n, f, r, rn, true, false, false, t, cx)),
            );
        }
    }
    // Its row's menu (mockup 68e), as on the table's rows.
    d.on_click(cx.listener(move |this, _, window, cx| this.open_page(r, window, cx)))
        .on_mouse_down(
            MouseButton::Right,
            super::ctx::on_right(super::ctx::CtxTarget::Lib(Some(r), Some(rn.space)), cx),
        )
        .on_drag(
            RowDrag {
                table,
                row: r,
                title: title.clone(),
            },
            |d, _, _, cx| cx.new(|_| super::library::PageGhost(d.title.clone())),
        )
        .test_support()
        .into_any_element()
}

fn board(
    s: &Session,
    id: PageId,
    n: &Node,
    v: &View,
    rows: &[PageId],
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> Div {
    let hover = t.surface_hover;
    let Some(gf) = v
        .group
        .as_ref()
        .and_then(|g| n.fields.iter().find(|f| &f.id == g))
    else {
        return div()
            .p(px(20.))
            .text_color(t.text_faint)
            .child(tr("A board needs a choice column"));
    };
    let mut cols = div().p(px(20.)).flex().items_start().gap(px(12.));
    for (key, label, members) in groups(s, n, gf, rows) {
        let gid = gf.id.clone();
        let value = (key != "-").then(|| Cell::Choice(key.clone()));
        let v2 = value.clone();
        let mut col = div()
            .id(SharedString::from(format!("lib-col-{key}")))
            .w(px(260.))
            .flex_none()
            .p(px(8.))
            .flex()
            .flex_col()
            .gap(px(8.))
            .rounded(RADIUS_LG)
            .bg(t.surface)
            .drag_over::<RowDrag>(move |d, _, _, _| d.bg(hover))
            .on_drop(cx.listener(move |this, d: &RowDrag, _, cx| {
                if d.table == id {
                    this.set_cell(d.row, &gid, v2.clone(), cx);
                }
            }))
            .child(
                div()
                    .h(px(24.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(match &gf.kind {
                        // Its label's menu (mockup 68e): colour, New row in it, Rename…
                        FieldKind::Choice { options } => options
                            .iter()
                            .find(|o| o.id == key)
                            .map(|o| {
                                let (fid, oid, vid) = (gf.id.clone(), o.id.clone(), v.id.clone());
                                div()
                                    .id(SharedString::from(format!("lib-col-head-{key}")))
                                    .child(choice_chip(t, o))
                                    .when(!n.meta.locked, |d| {
                                        d.on_mouse_down(
                                            MouseButton::Right,
                                            cx.listener(
                                                move |this, ev: &MouseDownEvent, window, cx| {
                                                    let c = TableCtx {
                                                        table: Some(id),
                                                        view: Some(vid.clone()),
                                                        field: Some(fid.clone()),
                                                        option: Some(oid.clone()),
                                                        ..Default::default()
                                                    };
                                                    this.open_table_ctx(
                                                        c,
                                                        TableAt::Group,
                                                        ev.position,
                                                        window,
                                                        cx,
                                                    )
                                                },
                                            ),
                                        )
                                    })
                                    .test_support()
                                    .into_any_element()
                            })
                            .unwrap_or_else(|| {
                                div()
                                    .text_color(t.text_muted)
                                    .child(label.clone())
                                    .into_any_element()
                            }),
                        _ => div().child(label.clone()).into_any_element(),
                    })
                    .child(
                        div()
                            .text_size(TEXT_XS)
                            .text_color(t.text_faint)
                            .child(members.len().to_string()),
                    ),
            );
        // A card dropped in another column glides there (30/11/2026).
        for (rank, r) in members.iter().enumerate() {
            col = col.child(s.library.flip.item(
                format!("card-{r}"),
                format!("{key}-{rank}"),
                card(s, id, n, v, *r, t, cx),
            ));
        }
        let gid = gf.id.clone();
        col = col.child(
            div()
                .id(SharedString::from(format!("lib-col-new-{key}")))
                .h(px(28.))
                .px(px(6.))
                .flex()
                .items_center()
                .gap(px(6.))
                .rounded(RADIUS_SM)
                .cursor_pointer()
                .text_color(t.text_muted)
                .hover(|d| d.bg(t.surface_hover))
                .child(icon("plus", 12., t.text_muted))
                .child(tr("New"))
                .on_click(cx.listener(move |this, _, window, cx| {
                    let values = value
                        .clone()
                        .map(|c| vec![(gid.clone(), c)])
                        .unwrap_or_default();
                    if let Some(r) = this.new_row(id, values, cx) {
                        this.open_page(r, window, cx);
                    }
                }))
                .test_support(),
        );
        cols = cols.child(col.test_support());
    }
    s.library.flip.area(cols)
}

fn month(
    s: &Session,
    id: PageId,
    n: &Node,
    v: &View,
    rows: &[PageId],
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> Div {
    let hover = t.surface_hover;
    let df = v
        .date
        .as_ref()
        .and_then(|g| n.fields.iter().find(|f| &f.id == g));
    // 10/12/2026: the tasks of this table's projects (rows shown by the view), on their days;
    // never another table's.
    let row_set: std::collections::BTreeSet<PageId> = rows.iter().copied().collect();
    let tasks: Vec<&cleis_core::work::Task> = s
        .agenda
        .tasks
        .iter()
        .filter(|k| k.page.is_some_and(|p| row_set.contains(&p)) && k.day.is_some())
        .filter(|k| !s.hides("calendar", k.space))
        .collect();
    if df.is_none() && tasks.is_empty() {
        return div()
            .p(px(20.))
            .text_color(t.text_faint)
            .child(tr("A calendar needs a date column"));
    }
    let today = super::agenda::today();
    let (y, m) = s
        .library
        .table
        .months
        .get(&v.id)
        .copied()
        .unwrap_or_else(|| {
            let (y, m, _) = cleis_core::work::ymd(today);
            (y, m)
        });
    let first = cleis_core::work::days(y, m, 1);
    let start = cleis_core::work::week_start(first);
    let weeks = (first - start + cleis_core::work::month_len(y, m) as i64 + 6) / 7;
    let mut by_day: BTreeMap<i64, Vec<PageId>> = BTreeMap::new();
    if let Some(df) = df {
        for r in rows {
            if let Some(Cell::Date(d)) = s.library.nodes.get(r).and_then(|x| x.cells.get(&df.id)) {
                by_day.entry(*d).or_default().push(*r);
            }
        }
    }
    let mut tasks_by_day: BTreeMap<i64, Vec<&cleis_core::work::Task>> = BTreeMap::new();
    for k in &tasks {
        let Some(d0) = k.day else { continue };
        let d1 = k.end_day.unwrap_or(d0).max(d0);
        for d in d0..=d1.min(d0 + 62) {
            tasks_by_day.entry(d).or_default().push(k);
        }
    }
    let vid = v.id.clone();
    let head = div()
        .h(px(40.))
        .px(px(20.))
        .flex()
        .items_center()
        .gap(px(8.))
        .child(
            div()
                .flex_1()
                .font_weight(W_STRONG)
                .text_size(TEXT_LG)
                .child(month_name(y, m)),
        )
        .child({
            let vid = vid.clone();
            icon_button("lib-month-prev", t, "chevronL", true)
                .tooltip(tip(tr("Previous month")))
                .on_click(cx.listener(move |this, _, _, cx| this.step_month(&vid, (y, m), -1, cx)))
                .test_support()
        })
        .child({
            let vid = vid.clone();
            button("lib-month-today", t, BtnKind::Default, true)
                .child(tr("Today"))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(s) = this.session() {
                        s.library.table.months.remove(&vid);
                    }
                    cx.notify();
                }))
                .test_support()
        })
        .child({
            let vid = vid.clone();
            icon_button("lib-month-next", t, "chevronR", true)
                .tooltip(tip(tr("Next month")))
                .on_click(cx.listener(move |this, _, _, cx| this.step_month(&vid, (y, m), 1, cx)))
                .test_support()
        });
    // D-183: the days' names above their columns, as in the Calendar tab.
    let mut names = div().flex();
    for (k, name) in cleis_core::work::WEEKDAYS.iter().enumerate() {
        names = names.child(
            div()
                .flex_1()
                .min_w(px(110.))
                .h(px(26.))
                .flex()
                .items_center()
                .justify_center()
                .text_size(TEXT_XS)
                .text_color(t.text_muted)
                .when(k > 0, |x| x.border_l_1().border_color(t.line))
                .child(tr(name)),
        );
    }
    let mut grid = div().px(px(20.)).flex().flex_col().child(names);
    for w in 0..weeks {
        let mut line = div().flex().border_t_1().border_color(t.line);
        for d in 0..7 {
            let day = start + w * 7 + d;
            let (_, dm, dd) = cleis_core::work::ymd(day);
            let fid = df.map(|f| f.id.clone());
            let mut cell = div()
                .id(SharedString::from(format!("lib-day-{day}")))
                .flex_1()
                .min_w(px(110.))
                .h(px(116.))
                .p(px(4.))
                .flex()
                .flex_col()
                .gap(px(3.))
                .when(d > 0, |x| x.border_l_1().border_color(t.line))
                .drag_over::<RowDrag>(move |x, _, _, _| x.bg(hover))
                .on_drop(cx.listener(move |this, dr: &RowDrag, _, cx| {
                    if dr.table == id
                        && let Some(fid) = &fid
                    {
                        this.set_cell(dr.row, fid, Some(Cell::Date(day)), cx);
                    }
                }))
                // Mockup 68e: New row on that day.
                .when(!n.meta.locked, |x| {
                    let vid = v.id.clone();
                    x.on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                            let c = TableCtx {
                                table: Some(id),
                                view: Some(vid.clone()),
                                day: Some(day),
                                ..Default::default()
                            };
                            this.open_table_ctx(c, TableAt::Day, ev.position, window, cx)
                        }),
                    )
                })
                .child(
                    div()
                        .flex()
                        .justify_end()
                        .text_size(TEXT_XS)
                        .when(dm != m, |x| x.text_color(t.text_faint))
                        .when(day == today, |x| {
                            x.text_color(t.accent_text).font_weight(W_STRONG)
                        })
                        .child(dd.to_string()),
                );
            for (rank, r) in by_day
                .get(&day)
                .cloned()
                .unwrap_or_default()
                .into_iter()
                .take(4)
                .enumerate()
            {
                let title = title_of(&s.library, r);
                // Dropped on another day, the row glides there (D-183).
                cell =
                    cell.child(
                        s.library.flip.item(
                            format!("mchip-{r}"),
                            format!("{day}-{rank}"),
                            div()
                                .id(SharedString::from(format!("lib-mchip-{r}")))
                                .h(px(20.))
                                .px(px(6.))
                                .flex()
                                .items_center()
                                .rounded(RADIUS_SM)
                                .bg(t.surface_raised)
                                .border_1()
                                .border_color(t.line)
                                .text_size(TEXT_XS)
                                .cursor_pointer()
                                .child(div().truncate().child(title.clone()))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.open_page(r, window, cx)
                                }))
                                .on_mouse_down(
                                    MouseButton::Right,
                                    super::ctx::on_right(
                                        super::ctx::CtxTarget::Lib(Some(r), Some(n.space)),
                                        cx,
                                    ),
                                )
                                .on_drag(
                                    RowDrag {
                                        table: id,
                                        row: r,
                                        title,
                                    },
                                    |d, _, _, cx| {
                                        cx.new(|_| super::library::PageGhost(d.title.clone()))
                                    },
                                )
                                .test_support(),
                        ),
                    );
            }
            let shown_rows = by_day.get(&day).map(|x| x.len().min(4)).unwrap_or(0);
            let day_tasks = tasks_by_day.get(&day).cloned().unwrap_or_default();
            let room = 4 - shown_rows;
            for k in day_tasks.iter().take(room) {
                let kid = k.id;
                let done = k.done.is_some();
                let project = k.page.map(|p| title_of(&s.library, p)).unwrap_or_default();
                cell = cell.child(
                    div()
                        .id(SharedString::from(format!("lib-mtask-{}-{day}", k.id)))
                        .h(px(20.))
                        .px(px(6.))
                        .flex()
                        .items_center()
                        .gap(px(4.))
                        .rounded(RADIUS_SM)
                        .border_1()
                        .border_color(t.line)
                        .text_size(TEXT_XS)
                        .cursor_pointer()
                        .hover(|d| d.bg(hover))
                        .child(icon(
                            if done { "checkboxOn" } else { "checkbox" },
                            11.,
                            t.text_muted,
                        ))
                        .child(
                            div()
                                .truncate()
                                .when(done, |d| d.line_through().text_color(t.text_faint))
                                .child(k.title.clone()),
                        )
                        .tooltip(tip(format!("{} · {}", k.title, project)))
                        .on_click(
                            cx.listener(move |this, _, window, cx| this.edit_task(kid, window, cx)),
                        )
                        .test_support(),
                );
            }
            let more = by_day.get(&day).map(|x| x.len()).unwrap_or(0) + day_tasks.len()
                - shown_rows
                - day_tasks.len().min(room);
            if more > 0 {
                cell = cell.child(
                    div()
                        .text_size(TEXT_XS)
                        .text_color(t.text_muted)
                        .child(crate::trf!("+{} more", more)),
                );
            }
            line = line.child(cell);
        }
        grid = grid.child(line);
    }
    div()
        .flex()
        .flex_col()
        .child(head)
        .child(s.library.flip.fitted(grid))
}

// ---------- a row's page ----------

/// A row's values at the top of its page (mockup Lib-Project), two columns.
pub fn properties(
    s: &Session,
    row: PageId,
    table: &Node,
    rn: &Node,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> Div {
    let Some(tid) = rn.meta.parent else {
        return div();
    };
    let fields: Vec<&Field> = table
        .fields
        .iter()
        .filter(|f| f.id != TITLE && !matches!(f.kind, FieldKind::Number { .. } if f.id == "no"))
        .collect();
    let half = fields.len().div_ceil(2);
    let col = |list: &[&Field], cx: &mut Context<CleisApp>| {
        let mut c = div().flex_1().flex().flex_col();
        for f in list {
            c = c.child(
                div()
                    .min_h(px(32.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div()
                            .w(px(130.))
                            .flex_none()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .text_size(TEXT_SM)
                            .text_color(t.text_muted)
                            .child(icon(field_icon(&f.kind), 13., t.text_faint))
                            .child(div().truncate().child(f.name.clone())),
                    )
                    .child(
                        div()
                            .id(SharedString::from(format!("lib-rowval-{}", f.id)))
                            .relative()
                            .flex_1()
                            .min_w_0()
                            .min_h(px(30.))
                            .px(px(4.))
                            .rounded(RADIUS_SM)
                            .hover(|d| d.bg(t.surface_hover))
                            .flex()
                            .items_center()
                            .child(cell_view(
                                s, tid, table, f, row, rn, false, true, false, t, cx,
                            )),
                    ),
            );
        }
        c
    };
    let left = col(&fields[..half], cx);
    let right = col(&fields[half..], cx);
    div()
        .pb(px(16.))
        .mb(px(8.))
        .border_b_1()
        .border_color(t.line)
        .flex()
        .gap(px(24.))
        .child(left)
        .child(right)
}

/// Boxes need the window: made by the clicks that open them.
pub fn ensure_inputs(_app: &mut CleisApp, _window: &mut Window, _cx: &mut Context<CleisApp>) {}

// ---------- actions ----------

impl CleisApp {
    /// A new row in a table, with values; its "No." left empty (D-266).
    pub fn new_row(
        &mut self,
        table: PageId,
        values: Vec<(String, Cell)>,
        cx: &mut Context<Self>,
    ) -> Option<PageId> {
        let s = self.session()?;
        let tn = s.library.nodes.get(&table)?;
        let space = tn.space;
        let id = PageId::new();
        let doc = cleis_core::templates::new_row(&tn.doc, id, "");
        let rows = rows_of(&s.library, table);
        let last = rows
            .last()
            .and_then(|r| s.library.nodes.get(r))
            .map(|n| n.meta.order);
        let _ = doc.set_order(cleis_core::library::order_between(last, None));
        // 14/12/2026 (user's request): a new project's number ("no", the file number) is left
        // empty, never the last one + 1; an ID field below still numbers itself.
        // An ID field (D-168): the next number, never one given before.
        for f in tn
            .fields
            .iter()
            .filter(|f| matches!(f.kind, FieldKind::AutoId { .. }))
        {
            let _ = doc.set_cell(&f.id, Some(&Cell::Number(next_id(s, table, &f.id))));
        }
        for (f, c) in &values {
            let _ = doc.set_cell(f, Some(c));
        }
        let by = super::library::me(s, space);
        if let Some(m) = by {
            let _ = doc.set_author(m);
        }
        doc.touch(by);
        // D-184: made as if in the trash, then taken out by a step of its own: Ctrl+Z puts the
        // new row back where it came from (out of the table), Ctrl+Shift+Z brings it again.
        // 0: never shown in the trash (a row undone is not a row deleted); Empty trash clears it.
        let _ = doc.set_trashed(Some(0));
        s.library.nodes.insert(id, Node::new(space, doc));
        self.lib_edit(id, true, |d| d.set_trashed(None), cx);
        if values.iter().any(|(f, _)| f == "date") {
            self.follow_month_views(table, cx);
        }
        cx.notify();
        Some(id)
    }

    pub fn set_cell(&mut self, row: PageId, field: &str, v: Option<Cell>, cx: &mut Context<Self>) {
        let dated = field == "date" && matches!(v, Some(Cell::Date(_)));
        self.lib_change(row, |d| d.set_cell(field, v.as_ref()), cx);
        if dated
            && let Some(table) = self
                .session()
                .and_then(|s| s.library.nodes.get(&row))
                .and_then(|n| n.meta.parent)
        {
            self.follow_month_views(table, cx);
        }
    }

    /// A Social media planning has a view for each month of its posts (09/12/2026, user's
    /// request): a month that gets its first post gets its view.
    pub fn follow_month_views(&mut self, table: PageId, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let Some(n) = s.library.nodes.get(&table) else {
            return;
        };
        if n.meta.locked || !cleis_core::library::is_social(&n.fields) {
            return;
        }
        let dates: Vec<i64> = rows_of(&s.library, table)
            .into_iter()
            .filter_map(|r| match s.library.nodes.get(&r)?.cells.get("date") {
                Some(Cell::Date(d)) => Some(*d),
                _ => None,
            })
            .collect();
        let name = |y: i64, m: u32| format!("{} {y}", tr(cleis_core::work::MONTHS[m as usize - 1]));
        let more = cleis_core::library::missing_month_views(&n.views, dates, &name);
        if more.is_empty() {
            return;
        }
        self.lib_change(
            table,
            |d| {
                for v in &more {
                    d.put_view(v)?;
                }
                Ok(())
            },
            cx,
        );
    }

    /// Types a value in its cell (the title too).
    pub fn edit_cell(
        &mut self,
        row: PageId,
        field: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(s) = self.session() else { return };
        let Some(rn) = s.library.nodes.get(&row) else {
            return;
        };
        let Some(tn) = rn.meta.parent.and_then(|p| s.library.nodes.get(&p)) else {
            return;
        };
        let Some(f) = tn.fields.iter().find(|f| f.id == field).cloned() else {
            return;
        };
        let text = cell_text(s, row, field).unwrap_or_default();
        let st = cx.new(|cx| InputState::new(window, cx));
        st.update(cx, |i, cx| {
            i.set_value(text.clone(), window, cx);
            i.set_selected_range(0..text.len(), cx);
            i.focus(window, cx);
        });
        let fid = field.to_owned();
        let sub = cx.subscribe_in(
            &st,
            window,
            move |this, input, ev: &InputEvent, window, cx| {
                if matches!(ev, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                    let v = input.read(cx).value().to_string();
                    let still = this
                        .session()
                        .and_then(|s| s.library.table.cell.as_ref())
                        .is_some_and(|(r, f, _, _)| *r == row && *f == fid);
                    if !still {
                        return;
                    }
                    if let Some(s) = this.session() {
                        s.library.table.cell = None;
                    }
                    this.commit_cell(row, &fid, &f.kind, &v, cx);
                    if let Some(s) = this.session() {
                        let focus = s.main_focus.clone();
                        window.focus(&focus, cx);
                    }
                }
            },
        );
        if let Some(s) = self.session() {
            s.library.editing = None;
            s.library.table.pick = None;
            s.library.table.cell = Some((row, field.to_owned(), st, sub));
        }
        cx.notify();
    }

    /// Tab in a table (30/11/2026): the value being typed is kept, then the next value of the
    /// row opens (typed, or its picker), column by column, then the first of the next row.
    pub fn cell_tab(
        &mut self,
        table: PageId,
        row: PageId,
        field: &str,
        back: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Keep what was typed.
        if let Some((r, f, input, _)) = self.session().and_then(|s| s.library.table.cell.take()) {
            let v = input.read(cx).value().to_string();
            let kind = self
                .session()
                .and_then(|s| s.library.nodes.get(&table))
                .and_then(|n| n.fields.iter().find(|x| x.id == f))
                .map(|x| x.kind.clone());
            if let Some(kind) = kind {
                self.commit_cell(r, &f, &kind, &v, cx);
            }
        }
        if let Some(s) = self.session() {
            s.library.table.pick = None;
        }
        let Some(s) = self.session() else { return };
        let Some(n) = s.library.nodes.get(&table) else {
            return;
        };
        let v = current_view(s, table, n);
        let cols: Vec<(String, FieldKind)> = shown_fields(n, v)
            .into_iter()
            .filter(|f| {
                !matches!(
                    f.kind,
                    FieldKind::Tasks | FieldKind::Formula { .. } | FieldKind::Checkbox
                )
            })
            .map(|f| (f.id.clone(), f.kind.clone()))
            .collect();
        let rows = view_rows(s, table, n, v);
        let (Some(ci), Some(ri)) = (
            cols.iter().position(|c| c.0 == field),
            rows.iter().position(|x| *x == row),
        ) else {
            cx.notify();
            return;
        };
        let (nr, nc) = if back {
            if ci > 0 {
                (ri, ci - 1)
            } else if ri > 0 {
                (ri - 1, cols.len() - 1)
            } else {
                cx.notify();
                return;
            }
        } else if ci + 1 < cols.len() {
            (ri, ci + 1)
        } else if ri + 1 < rows.len() {
            (ri + 1, 0)
        } else {
            cx.notify();
            return;
        };
        let (fid, kind) = cols[nc].clone();
        let r = rows[nr];
        match kind {
            FieldKind::Choice { .. } | FieldKind::People | FieldKind::Contact | FieldKind::Date => {
                self.open_pick(r, &fid, window, cx)
            }
            _ => self.edit_cell(r, &fid, window, cx),
        }
    }

    fn commit_cell(
        &mut self,
        row: PageId,
        field: &str,
        kind: &FieldKind,
        text: &str,
        cx: &mut Context<Self>,
    ) {
        if *kind == FieldKind::Title {
            let v = text.trim().to_owned();
            self.lib_change(row, |d| d.set_title(&v), cx);
            return;
        }
        match Cell::parse(kind, text) {
            Ok(v) => self.set_cell(row, field, v, cx),
            Err(_) => {
                if let Some(s) = self.session() {
                    s.toast = Some(tr("This value does not fit the column").into());
                }
                cx.notify();
            }
        }
    }

    pub fn open_pick(
        &mut self,
        row: PageId,
        field: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let is_date = self
            .session()
            .and_then(|s| {
                let rn = s.library.nodes.get(&row)?;
                let tn = s.library.nodes.get(&rn.meta.parent?)?;
                tn.fields
                    .iter()
                    .find(|f| f.id == field)
                    .map(|f| f.kind == FieldKind::Date)
            })
            .unwrap_or(false);
        let st = cx.new(|cx| {
            InputState::new(window, cx).placeholder(tr(if is_date {
                "Type a date"
            } else {
                "Search"
            }))
        });
        st.update(cx, |i, cx| i.focus(window, cx));
        let fid = field.to_owned();
        let sub = cx.subscribe_in(
            &st,
            window,
            move |this, input, ev: &InputEvent, window, cx| {
                // D-184: Enter takes the line chosen (the top result while typing).
                if !is_date && matches!(ev, InputEvent::PressEnter { .. }) {
                    this.nav_enter(window, cx);
                    return;
                }
                // A date typed, then Enter: kept.
                if is_date && matches!(ev, InputEvent::PressEnter { .. }) {
                    let v = input.read(cx).value().to_string();
                    match Cell::parse(&FieldKind::Date, &v) {
                        Ok(Some(c)) => {
                            this.set_cell(row, &fid, Some(c), cx);
                            this.close_pick(cx);
                        }
                        _ => {
                            if let Some(s) = this.session() {
                                s.toast = Some(tr("Not a date").into());
                            }
                        }
                    }
                }
                cx.notify()
            },
        );
        let month = self
            .session()
            .and_then(|s| s.library.nodes.get(&row))
            .and_then(|n| match n.cells.get(field) {
                Some(Cell::Date(d)) => Some(*d),
                _ => None,
            })
            .unwrap_or_else(super::agenda::today);
        let (y, m, _) = cleis_core::work::ymd(month);
        if let Some(s) = self.session() {
            s.library.table.cell = None;
            s.library.table.pick = Some(Pick {
                row,
                field: field.to_owned(),
                query: st,
                _sub: sub,
                month: (y, m),
            });
        }
        cx.notify();
    }

    pub fn close_pick(&mut self, cx: &mut Context<Self>) {
        if let Some(s) = self.session() {
            s.library.table.pick = None;
            s.nav.reset();
        }
        cx.notify();
    }

    fn pick_month(&mut self, step: i64, cx: &mut Context<Self>) {
        if let Some(p) = self.session().and_then(|s| s.library.table.pick.as_mut()) {
            let n = p.month.0 * 12 + p.month.1 as i64 - 1 + step;
            p.month = (n.div_euclid(12), n.rem_euclid(12) as u32 + 1);
        }
        cx.notify();
    }

    fn step_month(&mut self, view: &str, (y, m): (i64, u32), step: i64, cx: &mut Context<Self>) {
        if let Some(s) = self.session() {
            let n = y * 12 + m as i64 - 1 + step;
            s.library.table.months.insert(
                view.to_owned(),
                (n.div_euclid(12), n.rem_euclid(12) as u32 + 1),
            );
        }
        cx.notify();
    }

    fn toggle_person(&mut self, row: PageId, field: &str, m: MemberId, cx: &mut Context<Self>) {
        let mut have: Vec<MemberId> = self
            .session()
            .and_then(|s| s.library.nodes.get(&row))
            .and_then(|n| match n.cells.get(field) {
                Some(Cell::People(p)) => Some(p.clone()),
                _ => None,
            })
            .unwrap_or_default();
        if let Some(i) = have.iter().position(|x| *x == m) {
            have.remove(i);
        } else {
            have.push(m);
        }
        let v = (!have.is_empty()).then_some(Cell::People(have));
        self.set_cell(row, field, v, cx);
    }

    /// A tag of a multiple choice ticked or unticked.
    pub(crate) fn toggle_choice(
        &mut self,
        row: PageId,
        field: &str,
        id: &str,
        cx: &mut Context<Self>,
    ) {
        let mut have: Vec<String> = self
            .session()
            .and_then(|s| s.library.nodes.get(&row))
            .and_then(|n| match n.cells.get(field) {
                Some(Cell::Choices(p)) => Some(p.clone()),
                _ => None,
            })
            .unwrap_or_default();
        if let Some(i) = have.iter().position(|x| x == id) {
            have.remove(i);
        } else {
            have.push(id.to_owned());
        }
        let v = (!have.is_empty()).then_some(Cell::Choices(have));
        self.set_cell(row, field, v, cx);
    }

    /// A row of the other table linked or unlinked (a relation).
    fn toggle_relation(&mut self, row: PageId, field: &str, to: PageId, cx: &mut Context<Self>) {
        let mut have: Vec<PageId> = self
            .session()
            .and_then(|s| s.library.nodes.get(&row))
            .and_then(|n| match n.cells.get(field) {
                Some(Cell::Pages(p)) => Some(p.clone()),
                _ => None,
            })
            .unwrap_or_default();
        if let Some(i) = have.iter().position(|x| *x == to) {
            have.remove(i);
        } else {
            have.push(to);
        }
        let v = (!have.is_empty()).then_some(Cell::Pages(have));
        self.set_cell(row, field, v, cx);
    }

    /// A field's settings changed (the table of a relation, a rollup's parts).
    pub fn set_field_kind(
        &mut self,
        table: PageId,
        field: &str,
        kind: FieldKind,
        cx: &mut Context<Self>,
    ) {
        if let Some(mut f) = self.field_of(table, field) {
            f.kind = kind;
            self.lib_change(table, |d| d.put_field(&f), cx);
        }
    }

    pub(crate) fn create_option(
        &mut self,
        table: PageId,
        row: PageId,
        field: &str,
        label: &str,
        cx: &mut Context<Self>,
    ) {
        let Some(mut f) = self.field_of(table, field) else {
            return;
        };
        // A colour of its own at once (mockup 68c2), by turns from the palette.
        let tone = f.kind.options().and_then(|o| next_label_color(o));
        let opt = Choice::new(label, tone.as_deref());
        let oid = opt.id.clone();
        if let Some(options) = f.kind.options_mut() {
            options.push(opt);
        }
        let multi = matches!(f.kind, FieldKind::Multi { .. });
        self.lib_change(table, |d| d.put_field(&f), cx);
        if multi {
            self.toggle_choice(row, field, &oid, cx);
        } else {
            self.set_cell(row, field, Some(Cell::Choice(oid)), cx);
            self.close_pick(cx);
        }
    }

    pub(crate) fn field_of(&mut self, table: PageId, field: &str) -> Option<Field> {
        self.session()?
            .library
            .nodes
            .get(&table)?
            .fields
            .iter()
            .find(|f| f.id == field)
            .cloned()
    }

    pub(crate) fn view_of(&mut self, table: PageId, view: &str) -> Option<View> {
        self.session()?
            .library
            .nodes
            .get(&table)?
            .views
            .iter()
            .find(|v| v.id == view)
            .cloned()
    }

    pub(crate) fn tone_option(
        &mut self,
        table: PageId,
        field: &str,
        opt: &str,
        tone: Option<&str>,
        cx: &mut Context<Self>,
    ) {
        let Some(mut f) = self.field_of(table, field) else {
            return;
        };
        if let Some(options) = f.kind.options_mut()
            && let Some(o) = options.iter_mut().find(|o| o.id == opt)
        {
            o.tone = tone.map(str::to_owned);
        }
        self.lib_change(table, |d| d.put_field(&f), cx);
    }

    pub(crate) fn remove_option(
        &mut self,
        table: PageId,
        field: &str,
        opt: &str,
        cx: &mut Context<Self>,
    ) {
        let Some(mut f) = self.field_of(table, field) else {
            return;
        };
        if let Some(options) = f.kind.options_mut() {
            options.retain(|o| o.id != opt);
        }
        self.lib_change(table, |d| d.put_field(&f), cx);
    }

    pub(crate) fn add_option(
        &mut self,
        table: PageId,
        field: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(mut f) = self.field_of(table, field) else {
            return;
        };
        let opt = Choice::new(tr("Option"), None);
        let oid = opt.id.clone();
        if let Some(options) = f.kind.options_mut() {
            options.push(opt);
        }
        self.lib_change(table, |d| d.put_field(&f), cx);
        self.start_lib_rename(Renaming::Option(table, field.to_owned(), oid), window, cx);
    }

    /// The name a rename box opened with (column, view, option).
    pub fn rename_initial(&mut self, what: &Renaming) -> Option<String> {
        let s = self.session()?;
        match what {
            Renaming::Field(t, f) => s
                .library
                .nodes
                .get(t)
                .and_then(|n| n.fields.iter().find(|x| &x.id == f))
                .map(|x| x.name.clone()),
            Renaming::View(t, v) => s
                .library
                .nodes
                .get(t)
                .and_then(|n| n.views.iter().find(|x| &x.id == v))
                .map(|x| x.name.clone()),
            Renaming::Option(t, f, o) => s
                .library
                .nodes
                .get(t)
                .and_then(|n| n.fields.iter().find(|x| &x.id == f))
                .and_then(|x| x.kind.options())
                .and_then(|options| options.iter().find(|y| &y.id == o).map(|y| y.label.clone())),
        }
        .map(|x| x.trim().to_string())
    }

    pub fn start_lib_rename(
        &mut self,
        what: Renaming,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let current = self.rename_initial(&what).unwrap_or_default();
        let st = cx.new(|cx| InputState::new(window, cx));
        st.update(cx, |i, cx| {
            i.set_value(current.clone(), window, cx);
            i.set_selected_range(0..current.len(), cx);
            i.focus(window, cx);
        });
        let w = what.clone();
        let sub = cx.subscribe_in(&st, window, move |this, input, ev: &InputEvent, _, cx| {
            if !matches!(ev, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                return;
            }
            let still = this
                .session()
                .and_then(|s| s.library.table.rename.as_ref())
                .is_some_and(|(r, _, _)| *r == w);
            if !still {
                return;
            }
            let v = input.read(cx).value().trim().to_string();
            if let Some(s) = this.session() {
                s.library.table.rename = None;
            }
            if v.is_empty() {
                cx.notify();
                return;
            }
            match &w {
                Renaming::Field(t, f) => {
                    if let Some(mut x) = this.field_of(*t, f) {
                        x.name = v;
                        this.lib_change(*t, |d| d.put_field(&x), cx);
                    }
                }
                Renaming::View(t, vw) => {
                    if let Some(mut x) = this.view_of(*t, vw) {
                        x.name = v;
                        this.lib_change(*t, |d| d.put_view(&x), cx);
                    }
                }
                Renaming::Option(t, f, o) => {
                    if let Some(mut x) = this.field_of(*t, f) {
                        if let Some(options) = x.kind.options_mut()
                            && let Some(y) = options.iter_mut().find(|y| &y.id == o)
                        {
                            y.label = v;
                        }
                        this.lib_change(*t, |d| d.put_field(&x), cx);
                    }
                }
            }
        });
        if let Some(s) = self.session() {
            s.library.table.rename = Some((what, st, sub));
        }
        cx.notify();
    }

    fn edit_formula(
        &mut self,
        table: PageId,
        field: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // The formula is typed where the column's name is: "= [Budget] * 1.2".
        let Some(f) = self.field_of(table, field) else {
            return;
        };
        let FieldKind::Formula { expr } = &f.kind else {
            return;
        };
        let st = cx.new(|cx| InputState::new(window, cx).placeholder("[Budget] * 1.2"));
        let text = expr.clone();
        st.update(cx, |i, cx| {
            i.set_value(text, window, cx);
            i.focus(window, cx);
        });
        let fid = field.to_owned();
        let sub = cx.subscribe_in(&st, window, move |this, input, ev: &InputEvent, _, cx| {
            if !matches!(ev, InputEvent::PressEnter { .. }) {
                return;
            }
            let v = input.read(cx).value().trim().to_string();
            let Some(mut x) = this.field_of(table, &fid) else {
                return;
            };
            let names: Vec<String> = this
                .session()
                .and_then(|s| s.library.nodes.get(&table))
                .map(|n| n.fields.iter().map(|f| f.name.clone()).collect())
                .unwrap_or_default();
            let refs: Vec<&str> = names.iter().map(String::as_str).collect();
            if let Err(e) = cleis_core::formula::validate(&v, &refs) {
                if let Some(s) = this.session() {
                    s.toast = Some(crate::trf!("Formula: {}", e).into());
                }
                cx.notify();
                return;
            }
            x.kind = FieldKind::Formula { expr: v };
            if let Some(s) = this.session() {
                s.library.table.rename = None;
            }
            this.lib_change(table, |d| d.put_field(&x), cx);
        });
        if let Some(s) = self.session() {
            s.library.table.rename = Some((Renaming::Field(table, field.to_owned()), st, sub));
        }
        cx.notify();
    }

    pub fn pick_view(&mut self, table: PageId, view: &str, cx: &mut Context<Self>) {
        let (t, v) = (table.to_string(), view.to_owned());
        self.update_prefs(
            move |p| {
                p.library.views.insert(t, v);
            },
            cx,
        );
    }

    /// A view's tab hidden or shown again (09/12/2026, user's request): the view is kept. The
    /// view shown, hidden, gives its place to the first tab left; a table keeps one tab.
    pub fn show_view(&mut self, table: PageId, view: &str, on: bool, cx: &mut Context<Self>) {
        if let Some(s) = self.session() {
            s.library.table.view_ctx = None;
        }
        let Some(mut v) = self.view_of(table, view) else {
            return;
        };
        let Some(s) = self.session() else { return };
        let Some(n) = s.library.nodes.get(&table) else {
            return;
        };
        let today = super::agenda::today();
        let others: Vec<String> = n
            .views
            .iter()
            .filter(|x| !x.hidden_on(today) && x.id != view)
            .map(|x| x.id.clone())
            .collect();
        if !on && others.is_empty() {
            cx.notify();
            return;
        }
        let current = current_view(s, table, n).map(|x| x.id.clone());
        // A past month's view is kept (shown) or let go back among the past ones (69a).
        if v.past(today) {
            v.kept = on;
            v.off = false;
        } else {
            v.off = !on;
        }
        self.lib_change(table, |d| d.put_view(&v), cx);
        if !on && current.as_deref() == Some(view) {
            self.pick_view(table, &others[0], cx);
        }
        if on {
            self.pick_view(table, view, cx);
        }
        cx.notify();
    }

    /// A view deleted from its tab's right-click menu (08/12/2026); the table keeps one.
    pub fn delete_view(&mut self, table: PageId, view: &str, cx: &mut Context<Self>) {
        let left = self
            .session()
            .and_then(|s| s.library.nodes.get(&table))
            .map_or(0, |n| n.views.len());
        if let Some(s) = self.session() {
            s.library.table.view_ctx = None;
        }
        if left <= 1 {
            cx.notify();
            return;
        }
        let v = view.to_owned();
        self.lib_change(table, |d| d.remove_view(&v), cx);
        let key = table.to_string();
        let shown = self
            .session()
            .is_some_and(|s| s.prefs.library.views.get(&key).is_some_and(|x| x == view));
        if shown {
            self.update_prefs(
                move |p| {
                    p.library.views.remove(&key);
                },
                cx,
            );
        }
        cx.notify();
    }

    fn add_view(&mut self, table: PageId, k: ViewKind, cx: &mut Context<Self>) {
        let Some(n) = self.session().and_then(|s| s.library.nodes.get(&table)) else {
            return;
        };
        let mut v = View::new(
            match k {
                ViewKind::Table => tr("Table"),
                ViewKind::Board => tr("Board"),
                ViewKind::Calendar => tr("Calendar"),
                ViewKind::Gallery => tr("Gallery"),
                ViewKind::List => tr("List"),
                ViewKind::Timeline => tr("Timeline"),
            },
            k,
        );
        match k {
            ViewKind::Board => {
                // The choice that reads as a state (its options coloured), else the first.
                v.group = n
                    .fields
                    .iter()
                    .filter_map(|f| match &f.kind {
                        FieldKind::Choice { options } => {
                            Some((options.iter().filter(|o| o.tone.is_some()).count(), f))
                        }
                        _ => None,
                    })
                    .max_by_key(|(toned, _)| *toned)
                    .map(|(_, f)| f.id.clone());
                if v.group.is_none() {
                    if let Some(s) = self.session() {
                        s.toast = Some(tr("A board needs a choice column").into());
                    }
                    cx.notify();
                    return;
                }
            }
            ViewKind::Calendar => {
                v.date = n
                    .fields
                    .iter()
                    .find(|f| f.kind == FieldKind::Date)
                    .map(|f| f.id.clone());
                if v.date.is_none() {
                    if let Some(s) = self.session() {
                        s.toast = Some(tr("A calendar needs a date column").into());
                    }
                    cx.notify();
                    return;
                }
            }
            ViewKind::Timeline => {
                // From the first date to the second, when the table has two.
                let dates: Vec<String> = n
                    .fields
                    .iter()
                    .filter(|f| f.kind == FieldKind::Date)
                    .map(|f| f.id.clone())
                    .collect();
                v.date = dates.first().cloned();
                v.until = dates.get(1).cloned();
                if v.date.is_none() {
                    if let Some(s) = self.session() {
                        s.toast = Some(tr("A timeline needs a date column").into());
                    }
                    cx.notify();
                    return;
                }
            }
            ViewKind::Table | ViewKind::Gallery | ViewKind::List => {}
        }
        let vid = v.id.clone();
        self.lib_change(table, |d| d.put_view(&v), cx);
        if let Some(s) = self.session() {
            s.library.table.view_menu = None;
        }
        self.pick_view(table, &vid, cx);
    }

    /// Opens one of a table's menus (`which`: 0 filters, 1 new view, 2 new column), or closes it.
    pub fn table_menu(&mut self, table: Option<PageId>, which: u8, cx: &mut Context<Self>) {
        if let Some(s) = self.session() {
            let ui = &mut s.library.table;
            let slot = match which {
                0 => &mut ui.filter_menu,
                1 => &mut ui.view_menu,
                _ => &mut ui.add_field,
            };
            let was = *slot;
            ui.filter_menu = None;
            ui.views_sub = None;
            ui.view_menu = None;
            ui.add_field = None;
            ui.field_menu = None;
            let slot = match which {
                0 => &mut ui.filter_menu,
                1 => &mut ui.view_menu,
                _ => &mut ui.add_field,
            };
            *slot = if was == table { None } else { table };
        }
        cx.notify();
    }

    fn open_field_menu(&mut self, table: PageId, field: &str, cx: &mut Context<Self>) {
        if let Some(s) = self.session() {
            let ui = &mut s.library.table;
            let k = (table, field.to_owned());
            ui.field_menu = if ui.field_menu.as_ref() == Some(&k) {
                None
            } else {
                Some(k)
            };
            ui.filter_menu = None;
            ui.views_sub = None;
            ui.view_menu = None;
            ui.add_field = None;
        }
        cx.notify();
    }

    pub fn add_table_field(
        &mut self,
        table: PageId,
        key: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let currency = self
            .session()
            .map(|s| s.prefs.currency.clone())
            .unwrap_or_default();
        let kind = kind_from(key, &currency);
        let name = KINDS
            .iter()
            .find(|(k, _)| *k == key)
            .map(|(_, n)| tr_dyn(n))
            .unwrap_or_default();
        let f = Field {
            id: new_id(),
            name,
            kind,
            width: None,
        };
        let fid = f.id.clone();
        let auto = matches!(f.kind, FieldKind::AutoId { .. });
        self.lib_change(table, |d| d.put_field(&f), cx);
        // A new ID field numbers the rows already there, oldest first.
        if auto && let Some(s) = self.session() {
            let mut rows: Vec<(i64, PageId)> = rows_of(&s.library, table)
                .into_iter()
                .filter_map(|r| Some((s.library.nodes.get(&r)?.meta.created, r)))
                .collect();
            rows.sort();
            for (i, (_, r)) in rows.into_iter().enumerate() {
                let v = Cell::Number((i + 1) as f64);
                if let Some(n) = s.library.nodes.get_mut(&r) {
                    let _ = n.doc.set_cell(&fid, Some(&v));
                    n.refresh();
                    super::library::save(s, r);
                }
            }
        }
        if let Some(s) = self.session() {
            s.library.table.add_field = None;
            // The new column is the last: the table slides to it, so it is named in sight.
            let h = s.scrolls.handle("lib-table");
            let y = h.offset().y;
            h.set_offset(gpui_kit::point(px(-100_000.), y));
            // Named in the panel of the fields when it is open (its box is there).
            if s.library.table.settings == Some(table) {
                s.library.table.set_open = Some(fid.clone());
            }
        }
        self.start_lib_rename(Renaming::Field(table, fid), window, cx);
    }

    fn remove_field(&mut self, table: PageId, field: &str, cx: &mut Context<Self>) {
        self.lib_change(table, |d| d.remove_field(field), cx);
        if let Some(s) = self.session() {
            s.library.table.field_menu = None;
        }
    }

    fn move_field(&mut self, table: PageId, field: &str, to: usize, cx: &mut Context<Self>) {
        self.lib_change(table, |d| d.move_field(field, to), cx);
    }

    pub(crate) fn sort_view(
        &mut self,
        table: PageId,
        view: &str,
        field: &str,
        asc: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(mut v) = self.view_of(table, view) else {
            return;
        };
        let k = (field.to_owned(), asc);
        v.sort = if v.sort.as_ref() == Some(&k) {
            None
        } else {
            Some(k)
        };
        self.lib_change(table, |d| d.put_view(&v), cx);
        if let Some(s) = self.session() {
            s.library.table.field_menu = None;
        }
    }

    pub(crate) fn hide_field(
        &mut self,
        table: PageId,
        view: &str,
        field: &str,
        hide: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(mut v) = self.view_of(table, view) else {
            return;
        };
        v.hidden.retain(|x| x != field);
        if hide {
            v.hidden.push(field.to_owned());
        }
        self.lib_change(table, |d| d.put_view(&v), cx);
        if let Some(s) = self.session() {
            s.library.table.field_menu = None;
        }
    }

    pub(crate) fn toggle_filter(
        &mut self,
        table: PageId,
        view: &str,
        field: &str,
        value: &str,
        cx: &mut Context<Self>,
    ) {
        self.toggle_filter_op(table, view, field, FilterOp::Is, value, cx)
    }

    /// A filter on or off: `op` and `value` on `field` (the next days, a month: mockup 68f).
    pub(crate) fn toggle_filter_op(
        &mut self,
        table: PageId,
        view: &str,
        field: &str,
        op: FilterOp,
        value: &str,
        cx: &mut Context<Self>,
    ) {
        let Some(mut v) = self.view_of(table, view) else {
            return;
        };
        let at = v
            .filters
            .iter()
            .position(|f| f.field == field && f.op == op && f.value == value);
        match at {
            Some(i) => {
                v.filters.remove(i);
            }
            None => v.filters.push(Filter {
                field: field.to_owned(),
                op,
                value: value.to_owned(),
            }),
        }
        self.lib_change(table, |d| d.put_view(&v), cx);
    }

    fn clear_filters(&mut self, table: PageId, view: &str, cx: &mut Context<Self>) {
        let Some(mut v) = self.view_of(table, view) else {
            return;
        };
        v.filters.clear();
        self.lib_change(table, |d| d.put_view(&v), cx);
    }

    fn fold_group(&mut self, key: &str, cx: &mut Context<Self>) {
        if let Some(s) = self.session() {
            let f = &mut s.library.table.folded;
            if !f.remove(key) {
                f.insert(key.to_owned());
            }
        }
        cx.notify();
    }

    pub(crate) fn toggle_table_settings(&mut self, table: PageId, cx: &mut Context<Self>) {
        if let Some(s) = self.session() {
            let ui = &mut s.library.table;
            // The click on the gear that just closed it (a click elsewhere): it stays closed.
            if let Some((t, at)) = ui.settings_closed.take()
                && t == table
                && at.elapsed() < std::time::Duration::from_millis(500)
            {
                cx.notify();
                return;
            }
            ui.settings = if ui.settings == Some(table) {
                None
            } else {
                Some(table)
            };
        }
        cx.notify();
    }

    /// A table's rows are projects, or not (its settings' switch, 10/12/2026); Ctrl+Z.
    pub(crate) fn set_table_projects(&mut self, table: PageId, on: bool, cx: &mut Context<Self>) {
        self.lib_change(table, |d| d.set_projects(on), cx);
        cx.notify();
    }

    /// The date column a table shows in the Calendar, or none (its settings' switch,
    /// 10/12/2026); turned on, its layer is ticked here; Ctrl+Z.
    pub(crate) fn set_table_calendar(
        &mut self,
        table: PageId,
        field: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let on = field.is_some();
        self.lib_change(table, |d| d.set_calendar(field.as_deref()), cx);
        if on {
            let key = format!("table:{table}");
            self.calendar_prefs_with(
                move |p| {
                    p.off.remove(&key);
                    p.tables.insert(key);
                },
                cx,
            );
        }
        cx.notify();
    }

    fn start_table_search(&mut self, table: PageId, window: &mut Window, cx: &mut Context<Self>) {
        let st = cx.new(|cx| InputState::new(window, cx).placeholder(tr("Search")));
        st.update(cx, |i, cx| i.focus(window, cx));
        let sub = cx.subscribe_in(&st, window, move |this, input, ev: &InputEvent, _, cx| {
            if let InputEvent::Blur = ev
                && input.read(cx).value().trim().is_empty()
                && let Some(s) = this.session()
            {
                s.library.table.search = None;
            }
            cx.notify();
        });
        if let Some(s) = self.session() {
            s.library.table.search = Some((table, st, sub));
        }
        cx.notify();
    }

    fn start_resize(
        &mut self,
        table: PageId,
        field: &str,
        x: f32,
        w: f32,
        bake: &[(String, u16)],
        cx: &mut Context<Self>,
    ) {
        // The widths shown (stretched to the page) kept as each column's own, so that only
        // the one dragged changes.
        if !bake.is_empty() {
            let fields: Vec<cleis_core::library::Field> = bake
                .iter()
                .filter_map(|(f, w)| {
                    let mut x = self.field_of(table, f)?;
                    x.width = Some(*w);
                    Some(x)
                })
                .collect();
            self.lib_change(
                table,
                |d| {
                    for f in &fields {
                        d.put_field(f)?;
                    }
                    Ok(())
                },
                cx,
            );
        }
        if let Some(s) = self.session() {
            s.library.table.resize = Some((table, field.to_owned(), x, w));
            s.library.table.field_menu = None;
        }
        cx.notify();
    }

    /// The pointer moves while a column's edge is held.
    pub fn resize_move(&mut self, x: f32, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let Some((_, field, x0, _)) = s.library.table.resize.clone() else {
            return;
        };
        let base = s
            .library
            .table
            .resize
            .as_ref()
            .and_then(|(t, f, _, _)| s.library.nodes.get(t)?.fields.iter().find(|x| &x.id == f))
            .map(|f| {
                f.width
                    .map(f32::from)
                    .unwrap_or_else(|| default_width(&f.kind))
            })
            .unwrap_or(120.);
        let _ = field;
        if let Some(r) = s.library.table.resize.as_mut() {
            r.3 = (base + x - x0).clamp(60., 800.);
        }
        cx.notify();
    }

    /// The edge let go: the width is kept with the table.
    pub fn resize_end(&mut self, cx: &mut Context<Self>) {
        let Some((table, field, _, w)) = self.session().and_then(|s| s.library.table.resize.take())
        else {
            return;
        };
        if let Some(mut f) = self.field_of(table, &field) {
            f.width = Some(w.round() as u16);
            self.lib_change(table, |d| d.put_field(&f), cx);
        }
    }
}

/// The text a value's box opens with (`edit_cell`); Ctrl+Z in a box still holding it is the
/// table's Ctrl+Z (request of 15/12/2026, 11:40: a row just added was not taken back).
pub fn cell_text(s: &Session, row: PageId, field: &str) -> Option<String> {
    let rn = s.library.nodes.get(&row)?;
    let tn = rn.meta.parent.and_then(|p| s.library.nodes.get(&p))?;
    let f = tn.fields.iter().find(|f| f.id == field)?;
    Some(match f.kind {
        FieldKind::Title => rn.meta.title.clone(),
        FieldKind::Money { .. } => match rn.cells.get(field) {
            Some(Cell::Money(m)) => format!("{:.2}", m.cents as f64 / 100.),
            _ => String::new(),
        },
        _ => rn
            .cells
            .get(field)
            .map(|c| c.display(&f.kind))
            .unwrap_or_default(),
    })
}

/// Where Ctrl+V puts rows copied: the table open, else the table holding the rows ticked, else
/// the first table shown in the page open (an embedded one).
fn paste_target(s: &Session) -> Option<PageId> {
    let lib = &s.library;
    let open = lib.open?;
    let is_table = |p: PageId| lib.nodes.get(&p).is_some_and(|n| !n.fields.is_empty());
    if is_table(open) {
        return Some(open);
    }
    if let Some((t, _, _)) = &lib.table.ticked
        && is_table(*t)
    {
        return Some(*t);
    }
    lib.nodes
        .iter()
        .filter(|(_, n)| n.meta.parent == Some(open))
        .map(|(id, _)| *id)
        .find(|p| is_table(*p))
}

/// Mockup 82c: the link of a project that other tables have too (its file number): the logo,
/// its tooltip naming them; a click lists the rows, a click on one opens it.
fn same_link(s: &Session, r: PageId, t: &Tokens, cx: &mut Context<CleisApp>) -> Option<AnyElement> {
    let same = super::page_blocks::same_project(s, r);
    if same.len() < 2 {
        return None;
    }
    let others: Vec<(PageId, String, String)> = same[1..]
        .iter()
        .filter_map(|o| {
            let n = s.library.nodes.get(o)?;
            let table = n.meta.parent?;
            Some((*o, title_of(&s.library, *o), title_of(&s.library, table)))
        })
        .collect();
    let names = others
        .iter()
        .map(|(_, _, tb)| tb.clone())
        .collect::<Vec<_>>()
        .join(", ");
    let open = s.library.table.same_open == Some(r);
    let mut el = div().relative().flex_none().child(
        div()
            .id(SharedString::from(format!("lib-same-{r}")))
            .size(px(20.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(crate::ui::RADIUS_ROW)
            .cursor_pointer()
            .when(open, |d| d.bg(t.accent_soft))
            .hover(|d| d.bg(t.surface_hover))
            .child(icon("link", 12., t.accent_text))
            .when(!open, |d| d.tooltip(tip(crate::trf!("Also in {}", names))))
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                if let Some(s) = this.session() {
                    let ui = &mut s.library.table;
                    ui.same_open = if ui.same_open == Some(r) {
                        None
                    } else {
                        Some(r)
                    };
                }
                cx.notify();
            }))
            .test_support(),
    );
    if open {
        let mut m = menu_box(t).relative().w(px(280.));
        for (o, title, table) in others {
            m = m.child(
                menu_item(format!("lib-same-to-{o}"), t, Some("table"), table, false)
                    .child(div().flex_1())
                    .child(
                        div()
                            .text_size(TEXT_XS)
                            .text_color(t.text_faint)
                            .truncate()
                            .child(title),
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        if let Some(s) = this.session() {
                            s.library.table.same_open = None;
                        }
                        this.open_page(o, window, cx)
                    }))
                    .test_support(),
            );
        }
        el = el.child(popup_below_left(crate::ui::drop_in(m), px(20.)));
    }
    Some(el.into_any_element())
}

/// Mockup 82b: a company's contacts, under its value: a click opens one; Show them in
/// Contacts; Change… opens the list.
fn company_card(
    s: &Session,
    r: PageId,
    field: &str,
    name: &str,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> gpui_kit::Stateful<Div> {
    let f = cleis_core::text::fold(name);
    let people: Vec<_> = s
        .contacts
        .iter()
        .filter(|c| cleis_core::text::fold(c.company.trim()) == f)
        .collect();
    let mut list = div()
        .id("lib-company-list")
        .flex()
        .flex_col()
        .max_h(px(260.))
        .overflow_y_scroll();
    for c in &people {
        let id = c.id;
        list = list.child(
            menu_item(
                format!("lib-company-contact-{id}"),
                t,
                None,
                c.display_name(),
                false,
            )
            .child(div().flex_1())
            .child(
                div()
                    .text_size(TEXT_XS)
                    .text_color(t.text_faint)
                    .child(c.job_title.clone()),
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                if let Some(s) = this.session() {
                    s.library.table.company = None;
                }
                this.show_contact(id, window, cx)
            }))
            .test_support(),
        );
    }
    let (fid, co) = (field.to_owned(), name.to_owned());
    menu_box(t)
        .relative()
        .w(px(300.))
        .id("lib-company-box")
        .child(
            div()
                .id("lib-company-card")
                .h(px(34.))
                .px(px(8.))
                .flex()
                .items_center()
                .gap(px(8.))
                .child(icon("briefcase", 14., t.accent_text))
                .child(div().font_weight(W_STRONG).child(name.to_owned()))
                .child(div().flex_1())
                .child(div().text_size(TEXT_XS).text_color(t.text_faint).child(
                    crate::i18n::plural(people.len(), "{} contact", "{} contacts"),
                ))
                .test_support(),
        )
        .child(div().h(px(1.)).my(px(2.)).bg(t.line))
        .child(list)
        .child(div().h(px(1.)).my(px(4.)).bg(t.line))
        .child(
            menu_item(
                "lib-company-show",
                t,
                Some("filter"),
                tr("Show them in Contacts"),
                false,
            )
            .on_click(
                cx.listener(move |this, _, window, cx| this.company_in_contacts(&co, window, cx)),
            )
            .test_support(),
        )
        .child(
            menu_item("lib-company-change", t, Some("pen"), tr("Change…"), false)
                .on_click(cx.listener(move |this, _, window, cx| {
                    if let Some(s) = this.session() {
                        s.library.table.company = None;
                    }
                    this.open_pick(r, &fid, window, cx)
                }))
                .test_support(),
        )
        .on_click(|_, _, cx| cx.stop_propagation())
}

/// Mockup 82b: the companies of the contacts (their Company field, the same name once, case
/// and accents aside), with how many contacts each has, by name.
pub fn companies(s: &Session) -> Vec<(String, usize)> {
    let mut seen: BTreeMap<String, (String, usize)> = BTreeMap::new();
    for c in &s.contacts {
        let name = c.company.trim();
        if name.is_empty() {
            continue;
        }
        seen.entry(cleis_core::text::fold(name))
            .or_insert_with(|| (name.to_owned(), 0))
            .1 += 1;
    }
    seen.into_values().collect()
}

/// Mockup 82b: the company a value names (as written in the contacts), if any.
pub fn company_named(s: &Session, name: &str) -> Option<String> {
    let f = cleis_core::text::fold(name.trim());
    s.contacts
        .iter()
        .find(|c| !c.company.trim().is_empty() && cleis_core::text::fold(c.company.trim()) == f)
        .map(|c| c.company.trim().to_owned())
}

/// Mockup 82b: the contact field of row `r` holds a name typed (not a contact, not a company).
fn typed_contact(s: &Session, r: PageId, field: &str) -> bool {
    match s.library.nodes.get(&r).and_then(|n| n.cells.get(field)) {
        Some(Cell::Text(t)) => !t.trim().is_empty() && company_named(s, t).is_none(),
        _ => false,
    }
}
