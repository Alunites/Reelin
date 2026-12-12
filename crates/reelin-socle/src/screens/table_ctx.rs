//! Right-click in a Library table (mockups 68c to 68e): a label (its colour, name, removal), a
//! value (edit, copy, paste, clear, wrap, fill down, sort, filter, then its row), the space
//! under the rows, a board's group and a calendar's day. What was aimed at is kept in
//! `library.table.ctx`; the menu is drawn by `ctx.rs` with the other right-click menus.

use super::ctx::{Built, Rows, Sub, act, item, parent_row, sub_act};
use super::lib_table::{LABEL_COLORS, TableAt, TableCtx, label_color};
use super::wheel::{Wheel, WheelFor};
use crate::app::{CleisApp, Session};
use crate::i18n::tr;
use crate::theme::*;
use crate::ui::*;
use cleis_core::PageId;
use cleis_core::library::{Cell, Choice, Field, FieldKind, TITLE, View};
use gpui_kit::TestSupportExt;
use gpui_kit::prelude::*;
use gpui_kit::{Context, Div, Pixels, Point, SharedString, Window, div, px};

/// The menu of what was right-clicked in `table`.
pub fn menu(
    s: &Session,
    table: PageId,
    at: TableAt,
    sub: Option<Sub>,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> Option<Built> {
    let c = s.library.table.ctx.clone()?;
    let n = s.library.nodes.get(&table)?;
    let field = c
        .field
        .as_ref()
        .and_then(|f| n.fields.iter().find(|x| &x.id == f))
        .cloned();
    let view = c
        .view
        .as_ref()
        .and_then(|v| n.views.iter().find(|x| &x.id == v))
        .cloned();
    Some(match at {
        TableAt::Label | TableAt::Group => (label_menu(s, table, &c, field?, at, t, cx)?, None),
        TableAt::Cell => cell_menu(s, table, &c, field?, view, sub, t, cx)?,
        TableAt::Void => void_menu(s, table, &c, view, sub, t, cx),
        TableAt::Day => {
            let day = c.day?;
            let date = view.and_then(|v| v.date).or_else(|| {
                n.fields
                    .iter()
                    .find(|f| f.kind == FieldKind::Date)
                    .map(|f| f.id.clone())
            })?;
            let mut r = Rows::new(t);
            r.row(act(
                item(
                    "cx-tbl-day-new",
                    t,
                    "plus",
                    crate::trf!("New row on {}", super::agenda::short_date(day)),
                    None,
                    false,
                ),
                cx,
                move |this, _, cx| {
                    this.new_row(table, vec![(date.clone(), Cell::Date(day))], cx);
                },
            ));
            (r.menu, None)
        }
    })
}

/// A label: its colour (the palette, its own on the wheel), Rename, Remove from this row, New
/// label, Delete everywhere (68c); on a board's group, New row in it too (68e).
fn label_menu(
    s: &Session,
    table: PageId,
    c: &TableCtx,
    f: Field,
    at: TableAt,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> Option<Div> {
    let oid = c.option.clone()?;
    let o: Choice = f.kind.options()?.iter().find(|o| o.id == oid)?.clone();
    let fid = f.id.clone();
    let mut r = Rows::new(t);
    r.row(
        div()
            .px(px(8.))
            .pt(px(4.))
            .text_size(TEXT_XS)
            .font_weight(W_MEDIUM)
            .text_color(t.text_muted)
            .child(o.label.clone()),
    );
    r.row(swatches(s, table, &fid, &o, t, cx));
    r.sep();
    if at == TableAt::Group
        && let Some(view) = c.view.clone()
    {
        let (fid, oid) = (fid.clone(), oid.clone());
        let multi = matches!(f.kind, FieldKind::Multi { .. });
        r.row(act(
            item(
                "cx-tbl-group-new",
                t,
                "plus",
                crate::trf!("New row in {}", o.label),
                None,
                false,
            ),
            cx,
            move |this, _, cx| {
                let _ = &view;
                let v = if multi {
                    Cell::Choices(vec![oid.clone()])
                } else {
                    Cell::Choice(oid.clone())
                };
                this.new_row(table, vec![(fid.clone(), v)], cx);
            },
        ));
    }
    {
        let (fid, oid) = (fid.clone(), oid.clone());
        r.row(act(
            item("cx-tbl-label-rename", t, "pen", tr("Rename"), None, false),
            cx,
            move |this, window, cx| this.rename_label(table, &fid, &oid, window, cx),
        ));
    }
    if let Some(row) = c.row {
        let (fid, oid) = (fid.clone(), oid.clone());
        r.row(act(
            item(
                "cx-tbl-label-remove",
                t,
                "minus",
                tr("Remove from this row"),
                None,
                false,
            ),
            cx,
            move |this, _, cx| this.remove_label_from(row, &fid, &oid, cx),
        ));
    }
    r.sep();
    {
        let fid = fid.clone();
        r.row(act(
            item("cx-tbl-label-new", t, "plus", tr("New label…"), None, false),
            cx,
            move |this, window, cx| this.new_label(table, &fid, window, cx),
        ));
    }
    r.sep();
    r.row(act(
        item(
            "cx-tbl-label-delete",
            t,
            "trash",
            tr("Delete label everywhere"),
            None,
            true,
        ),
        cx,
        move |this, _, cx| this.remove_option(table, &fid, &oid, cx),
    ));
    Some(r.menu)
}

/// The palette's colours, then one's own (the wheel, open beside the menu).
fn swatches(
    s: &Session,
    table: PageId,
    field: &str,
    o: &Choice,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> Div {
    let target = WheelFor::TableLabel(table, field.to_owned(), o.id.clone());
    let wheel_here = s.wheel.as_ref().filter(|w| w.target == target);
    let current = o.tone.clone().unwrap_or_default();
    let mut row = div()
        .relative()
        .w(px(224.))
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(2.))
        .px(px(6.))
        .py(px(4.));
    for (key, name) in LABEL_COLORS {
        let fill = label_color(t, (!key.is_empty()).then_some(key));
        let (fid, oid) = (field.to_owned(), o.id.clone());
        let on = current == key && wheel_here.is_none();
        row = row.child(
            div()
                .id(SharedString::from(format!(
                    "cx-tbl-color-{}",
                    if key.is_empty() { "none" } else { key }
                )))
                .size(px(22.))
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .rounded_full()
                .cursor_pointer()
                .when(on, |d| d.border(px(1.5)).border_color(t.text_muted))
                .child(div().size(px(14.)).rounded_full().bg(fill))
                .tooltip(tip(tr(name).to_string()))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(s) = this.session() {
                        s.wheel = None;
                    }
                    let tone = (!key.is_empty()).then_some(key);
                    this.tone_option(table, &fid, &oid, tone, cx)
                }))
                .test_support(),
        );
    }
    let own = wheel_here
        .map(|w| w.rgba())
        .or_else(|| crate::theme::parse_hex(&current));
    let start = crate::theme::parse_hex(&current);
    row = row.child(
        div()
            .id("cx-tbl-color-own")
            .size(px(22.))
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .rounded_full()
            .cursor_pointer()
            .when(own.is_some() || wheel_here.is_some(), |d| {
                d.border(px(1.5)).border_color(t.text_muted)
            })
            .child(super::wheel::own_swatch_sized(own, t, 14.))
            .tooltip(tip(tr("Your own color").to_string()))
            .on_click(cx.listener(move |this, _, _, cx| {
                if let Some(s) = this.session() {
                    s.wheel = match s.wheel.take() {
                        Some(w) if w.target == target => None,
                        _ => Some(Wheel::for_target(start, target.clone())),
                    };
                }
                cx.notify();
            }))
            .test_support(),
    );
    if let Some(w) = wheel_here {
        row = row.child(super::wheel::render_left(w, t, cx));
    }
    row
}

/// A value (68d): what concerns it first, then its row.
#[allow(clippy::too_many_arguments)]
fn cell_menu(
    s: &Session,
    table: PageId,
    c: &TableCtx,
    f: Field,
    view: Option<View>,
    sub: Option<Sub>,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> Option<Built> {
    let row = c.row?;
    let rn = s.library.nodes.get(&row)?;
    let fid = f.id.clone();
    let value = rn.cells.get(&f.id).cloned();
    let typed = matches!(
        f.kind,
        FieldKind::Title
            | FieldKind::Text
            | FieldKind::LongText
            | FieldKind::Number { .. }
            | FieldKind::Money { .. }
            | FieldKind::Url
            | FieldKind::Email
            | FieldKind::Phone
    );
    let picked = matches!(
        f.kind,
        FieldKind::Choice { .. }
            | FieldKind::Multi { .. }
            | FieldKind::People
            | FieldKind::Date
            | FieldKind::Contact
    );
    let read_only = matches!(
        f.kind,
        FieldKind::Formula { .. }
            | FieldKind::Tasks
            | FieldKind::Created
            | FieldKind::Edited
            | FieldKind::AutoId { .. }
    );
    let text = value_text(s, row, &f);
    let mut r = Rows::new(t);
    if typed || picked {
        let fid = fid.clone();
        r.row(act(
            item("cx-tbl-edit", t, "pen", tr("Edit"), Some("Enter"), false),
            cx,
            move |this, window, cx| {
                if picked {
                    this.open_pick(row, &fid, window, cx)
                } else {
                    this.edit_cell(row, &fid, window, cx)
                }
            },
        ));
    }
    {
        let text = text.clone();
        r.row(act(
            item(
                "cx-tbl-copy",
                t,
                "copy",
                tr("Copy value"),
                Some("Ctrl+C"),
                false,
            ),
            cx,
            move |_, _, cx| {
                cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(text.clone()));
            },
        ));
    }
    if !read_only {
        let fid2 = fid.clone();
        r.row(act(
            item(
                "cx-tbl-paste",
                t,
                "clip",
                tr("Paste"),
                Some("Ctrl+V"),
                false,
            ),
            cx,
            move |this, _, cx| {
                if let Some(text) = cx.read_from_clipboard().and_then(|c| c.text()) {
                    this.set_cell_text(table, row, &fid2, &text, cx);
                }
            },
        ));
        let fid3 = fid.clone();
        r.row(act(
            item(
                "cx-tbl-clear",
                t,
                "x",
                tr("Clear value"),
                Some("Del"),
                false,
            ),
            cx,
            move |this, _, cx| this.set_cell_text(table, row, &fid3, "", cx),
        ));
    }
    r.sep();
    if let Some(v) = view.clone() {
        let on = v.wrap.contains(&f.id);
        let (fid, vid) = (fid.clone(), v.id.clone());
        r.row(act(
            menu_item(
                "cx-tbl-wrap",
                t,
                None,
                tr("Wrap text in this column"),
                false,
            )
            .child(
                div()
                    .absolute()
                    .left(px(8.))
                    .child(crate::ui::tick_box(t, on)),
            )
            .relative()
            .pl(px(32.)),
            cx,
            move |this, _, cx| this.toggle_wrap(table, &vid, &fid, cx),
        ));
    }
    // The rows ticked take this value too (none ticked: not offered).
    let ticked: Vec<PageId> = s
        .library
        .table
        .ticked
        .as_ref()
        .filter(|(tb, set, _)| *tb == table && !set.is_empty())
        .map(|(_, set, _)| set.iter().copied().filter(|x| *x != row).collect())
        .unwrap_or_default();
    if !read_only && !ticked.is_empty() && f.id != TITLE {
        let (fid, value) = (fid.clone(), value.clone());
        r.row(act(
            item(
                "cx-tbl-fill",
                t,
                "arrowD",
                tr("Fill down to the rows picked"),
                None,
                false,
            ),
            cx,
            move |this, _, cx| {
                for x in &ticked {
                    this.set_cell(*x, &fid, value.clone(), cx);
                }
            },
        ));
    }
    let mut sort_y = None;
    if view.is_some() {
        sort_y = Some(r.y);
        r.row(parent_row(
            "cx-tbl-sort",
            t,
            "arrowD",
            "Sort by this column",
            Sub::TableSort,
            sub == Some(Sub::TableSort),
            cx,
            |_, _, _| {},
        ));
    }
    // Filter on this value: the choices, people and boxes the filter menu offers.
    let filter_value = match (&f.kind, &value) {
        (FieldKind::Choice { .. }, Some(Cell::Choice(id))) => Some(id.clone()),
        (FieldKind::Multi { .. }, Some(Cell::Choices(ids))) if ids.len() == 1 => {
            Some(ids[0].clone())
        }
        (FieldKind::People, Some(Cell::People(p))) if p.len() == 1 => Some(p[0].to_string()),
        (FieldKind::Checkbox, Some(Cell::Bool(true))) => Some("true".into()),
        _ => None,
    };
    if let (Some(v), Some(val)) = (view.clone(), filter_value) {
        let shown = text.chars().take(24).collect::<String>();
        let (fid, vid) = (fid.clone(), v.id.clone());
        r.row(act(
            item(
                "cx-tbl-filter",
                t,
                "filter",
                crate::trf!("Filter: {} is {}", f.name, shown),
                None,
                false,
            ),
            cx,
            move |this, _, cx| this.toggle_filter(table, &vid, &fid, &val, cx),
        ));
    }
    r.sep();
    r.row(act(
        item(
            "cx-tbl-open",
            t,
            "expand",
            tr("Open the row's page"),
            None,
            false,
        ),
        cx,
        move |this, window, cx| this.open_page(row, window, cx),
    ));
    let insert_y = r.y;
    r.row(parent_row(
        "cx-tbl-insert",
        t,
        "plus",
        "Insert a row",
        Sub::TableInsert,
        sub == Some(Sub::TableInsert),
        cx,
        |_, _, _| {},
    ));
    r.row(act(
        item(
            "cx-tbl-duplicate",
            t,
            "copy",
            tr("Duplicate the row"),
            Some(&s.prefs.app_key("duplicate")),
            false,
        ),
        cx,
        move |this, window, cx| this.duplicate_page(row, window, cx),
    ));
    r.row(act(
        item(
            "cx-tbl-trash",
            t,
            "trash",
            tr("Move the row to the trash"),
            None,
            true,
        ),
        cx,
        move |this, _, cx| this.trash_page(row, cx),
    ));
    let subm = match sub {
        Some(Sub::TableSort) => {
            let v = view?;
            let mut m = Rows::new(t);
            for (asc, label) in [(true, "Ascending"), (false, "Descending")] {
                let on = v.sort.as_ref() == Some(&(f.id.clone(), asc));
                let (fid, vid) = (fid.clone(), v.id.clone());
                m.row(sub_act(
                    super::ctx::check_item(format!("cx-tbl-sort-{asc}"), t, label, on),
                    cx,
                    move |this, _, cx| this.sort_view(table, &vid, &fid, asc, cx),
                ));
            }
            Some((sort_y.unwrap_or(0.), m.menu))
        }
        Some(Sub::TableInsert) => {
            let mut m = Rows::new(t);
            for (above, id, label) in [
                (true, "cx-tbl-insert-above", "Above"),
                (false, "cx-tbl-insert-below", "Below"),
            ] {
                m.row(sub_act(
                    item(id, t, "plus", tr(label), None, false),
                    cx,
                    move |this, _, cx| this.insert_row(table, row, above, cx),
                ));
            }
            Some((insert_y, m.menu))
        }
        _ => None,
    };
    Some((r.menu, subm))
}

/// The space under the rows (68d): what a table can be given.
fn void_menu(
    s: &Session,
    table: PageId,
    c: &TableCtx,
    view: Option<View>,
    sub: Option<Sub>,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> Built {
    let _ = c;
    let mut r = Rows::new(t);
    r.row(act(
        item("cx-tbl-new-row", t, "plus", tr("New row"), None, false),
        cx,
        move |this, _, cx| {
            this.new_row(table, vec![], cx);
        },
    ));
    r.row(act(
        item(
            "cx-tbl-new-column",
            t,
            "columns",
            tr("New column…"),
            None,
            false,
        ),
        cx,
        move |this, _, cx| {
            if let Some(s) = this.session() {
                s.library.table.add_field = Some(table);
            }
            cx.notify();
        },
    ));
    r.sep();
    r.row(act(
        item("cx-tbl-columns", t, "columns", tr("Columns…"), None, false),
        cx,
        move |this, _, cx| this.toggle_table_settings(table, cx),
    ));
    r.row(act(
        item("cx-tbl-filters", t, "filter", tr("Filter…"), None, false),
        cx,
        move |this, _, cx| {
            if let Some(s) = this.session() {
                s.library.table.filter_menu = Some(table);
            }
            cx.notify();
        },
    ));
    let sort_y = r.y;
    let n = s.library.nodes.get(&table);
    if view.is_some() {
        r.row(parent_row(
            "cx-tbl-sort-by",
            t,
            "arrowD",
            "Sort by",
            Sub::TableSort,
            sub == Some(Sub::TableSort),
            cx,
            |_, _, _| {},
        ));
    }
    r.sep();
    let rows = view_rows_of(s, table, view.as_ref());
    {
        let rows = rows.clone();
        r.row(act(
            item(
                "cx-tbl-select-all",
                t,
                "checkbox",
                tr("Select all rows"),
                Some("Ctrl+A"),
                false,
            ),
            cx,
            move |this, _, cx| this.tick_all_rows(table, &rows, true, cx),
        ));
    }
    {
        let vid = view.as_ref().map(|v| v.id.clone());
        r.row(act(
            item(
                "cx-tbl-csv",
                t,
                "download",
                tr("Export as CSV"),
                None,
                false,
            ),
            cx,
            move |this, _, cx| this.export_table_csv(table, vid.clone(), cx),
        ));
    }
    let subm = match (sub, view, n) {
        (Some(Sub::TableSort), Some(v), Some(n)) => {
            let mut m = Rows::new(t);
            for f in n.fields.iter().filter(|f| !v.hidden.contains(&f.id)) {
                let on = v.sort.as_ref().is_some_and(|(x, _)| x == &f.id);
                let (fid, vid) = (f.id.clone(), v.id.clone());
                let asc = !v.sort.as_ref().is_some_and(|(x, a)| x == &f.id && *a);
                m.row(sub_act(
                    super::ctx::check_item(format!("cx-tbl-sort-{}", f.id), t, &f.name, on),
                    cx,
                    move |this, _, cx| this.sort_view(table, &vid, &fid, asc, cx),
                ));
            }
            Some((sort_y, m.menu))
        }
        _ => None,
    };
    (r.menu, subm)
}

fn tip(text: String) -> impl Fn(&mut Window, &mut gpui_kit::App) -> gpui_kit::AnyView + 'static {
    move |window, cx| gpui_kit::component::tooltip::Tooltip::new(text.clone()).build(window, cx)
}

/// The rows a view shows (the whole table without one).
fn view_rows_of(s: &Session, table: PageId, v: Option<&View>) -> Vec<PageId> {
    match s.library.nodes.get(&table) {
        Some(n) => super::lib_table::view_rows(s, table, n, v),
        None => vec![],
    }
}

/// A value as text (copied, written to a CSV).
pub fn value_text(s: &Session, row: PageId, f: &Field) -> String {
    let Some(rn) = s.library.nodes.get(&row) else {
        return String::new();
    };
    match (&f.kind, rn.cells.get(&f.id)) {
        (FieldKind::Title, _) => rn.meta.title.clone(),
        (FieldKind::Multi { options }, Some(Cell::Choices(ids))) => ids
            .iter()
            .filter_map(|id| options.iter().find(|o| &o.id == id))
            .map(|o| o.label.clone())
            .collect::<Vec<_>>()
            .join(", "),
        (FieldKind::People, Some(Cell::People(p))) => p
            .iter()
            .map(|m| super::agenda::person_name(s, &cleis_core::work::Person::Member(*m)))
            .collect::<Vec<_>>()
            .join(", "),
        (FieldKind::Date, Some(Cell::Date(d))) => cleis_core::work::iso(*d),
        (_, Some(c)) => crate::format::cell(c, &f.kind),
        (_, None) => String::new(),
    }
}

/// A CSV of the rows a view shows, its columns in order (the hidden ones left out).
pub fn table_csv(s: &Session, table: PageId, view: Option<&View>) -> String {
    let Some(n) = s.library.nodes.get(&table) else {
        return String::new();
    };
    let fields: Vec<&Field> = n
        .fields
        .iter()
        .filter(|f| view.is_none_or(|v| !v.hidden.contains(&f.id)))
        .collect();
    let rows = view_rows_of(s, table, view);
    let field = |v: &str| {
        if v.contains([',', '"', '\n', '\r']) {
            format!("\"{}\"", v.replace('"', "\"\""))
        } else {
            v.to_owned()
        }
    };
    let mut out = fields
        .iter()
        .map(|f| field(&f.name))
        .collect::<Vec<_>>()
        .join(",");
    out.push_str("\r\n");
    for r in rows {
        let line: Vec<String> = fields.iter().map(|f| field(&value_text(s, r, f))).collect();
        out.push_str(&line.join(","));
        out.push_str("\r\n");
    }
    out
}

impl CleisApp {
    /// A right-click in a table (68c to 68e): what it aimed at, then the menu at the pointer.
    pub fn open_table_ctx(
        &mut self,
        c: TableCtx,
        at: TableAt,
        pos: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.stop_propagation();
        let Some(table) = c.table else { return };
        if let Some(s) = self.session() {
            s.library.table.ctx = Some(c);
            s.wheel = None;
        }
        self.open_ctx(super::ctx::CtxTarget::Table(table, at), pos, window, cx);
    }

    /// Wrap text in a column of a view (68g), or not.
    pub fn toggle_wrap(&mut self, table: PageId, view: &str, field: &str, cx: &mut Context<Self>) {
        let Some(mut v) = self.view_of(table, view) else {
            return;
        };
        if !v.wrap.iter().any(|x| x == field) {
            v.wrap.push(field.to_owned());
        } else {
            v.wrap.retain(|x| x != field);
        }
        self.lib_change(table, |d| d.put_view(&v), cx);
    }

    /// A label renamed where its name is shown whole: the panel of the columns, the field open.
    pub fn rename_label(
        &mut self,
        table: PageId,
        field: &str,
        option: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(s) = self.session() {
            s.library.table.settings = Some(table);
            s.library.table.set_open = Some(field.to_owned());
        }
        self.start_lib_rename(
            super::lib_table::Renaming::Option(table, field.to_owned(), option.to_owned()),
            window,
            cx,
        );
    }

    /// A new label of a column, named at once in the panel of the columns.
    pub fn new_label(
        &mut self,
        table: PageId,
        field: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(mut f) = self.field_of(table, field) else {
            return;
        };
        let tone = f
            .kind
            .options()
            .and_then(|o| super::lib_table::next_label_color(o));
        let o = Choice::new(tr("New label"), tone.as_deref());
        let oid = o.id.clone();
        if let Some(options) = f.kind.options_mut() {
            options.push(o);
        }
        self.lib_change(table, |d| d.put_field(&f), cx);
        self.rename_label(table, field, &oid, window, cx);
    }

    /// A label taken out of one row's value.
    pub fn remove_label_from(
        &mut self,
        row: PageId,
        field: &str,
        option: &str,
        cx: &mut Context<Self>,
    ) {
        let v = self
            .session()
            .and_then(|s| s.library.nodes.get(&row))
            .and_then(|n| n.cells.get(field).cloned());
        let next = match v {
            Some(Cell::Choices(mut ids)) => {
                ids.retain(|x| x != option);
                (!ids.is_empty()).then_some(Cell::Choices(ids))
            }
            Some(Cell::Choice(x)) if x == option => None,
            other => other,
        };
        self.set_cell(row, field, next, cx);
    }

    /// A value given as text (pasted, cleared): read by the column's kind; a label that is
    /// none of the column's is made.
    pub fn set_cell_text(
        &mut self,
        table: PageId,
        row: PageId,
        field: &str,
        text: &str,
        cx: &mut Context<Self>,
    ) {
        let text = text.trim();
        let Some(mut f) = self.field_of(table, field) else {
            return;
        };
        if f.kind == FieldKind::Title {
            self.lib_change(row, |d| d.set_title(text), cx);
            return;
        }
        if text.is_empty() {
            self.set_cell(row, field, None, cx);
            return;
        }
        let mut made = false;
        let mut label = |options: &mut Vec<Choice>, l: &str| -> String {
            if let Some(o) = options
                .iter()
                .find(|o| cleis_core::text::fold(&o.label) == cleis_core::text::fold(l))
            {
                return o.id.clone();
            }
            let tone = super::lib_table::next_label_color(options);
            let o = Choice::new(l, tone.as_deref());
            let id = o.id.clone();
            options.push(o);
            made = true;
            id
        };
        let cell = match &mut f.kind {
            FieldKind::Choice { options } => Some(Cell::Choice(label(options, text))),
            FieldKind::Multi { options } => {
                let ids: Vec<String> = text
                    .split([',', '\n'])
                    .map(str::trim)
                    .filter(|x| !x.is_empty())
                    .map(|x| label(options, x))
                    .collect();
                (!ids.is_empty()).then_some(Cell::Choices(ids))
            }
            FieldKind::Date => cleis_core::import_csv::parse_date(text)
                .and_then(|d| cleis_core::work::parse_iso(&d))
                .map(Cell::Date),
            FieldKind::Number { .. } => text
                .replace([' ', '\u{a0}'], "")
                .replace(',', ".")
                .parse()
                .ok()
                .map(Cell::Number),
            FieldKind::Checkbox => Some(Cell::Bool(matches!(
                text.to_lowercase().as_str(),
                "yes" | "true" | "oui" | "1" | "x"
            ))),
            FieldKind::Text
            | FieldKind::LongText
            | FieldKind::Url
            | FieldKind::Email
            | FieldKind::Phone => Some(Cell::Text(text.to_owned())),
            _ => None,
        };
        if made {
            self.lib_change(table, |d| d.put_field(&f), cx);
        }
        if cell.is_some() {
            self.set_cell(row, field, cell, cx);
        }
    }

    /// A new row just above or below `at` (Insert a row ▸).
    pub fn insert_row(&mut self, table: PageId, at: PageId, above: bool, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let rows = super::library::rows_of(&s.library, table);
        let order = |r: &PageId| s.library.nodes.get(r).map(|n| n.meta.order);
        let Some(i) = rows.iter().position(|r| *r == at) else {
            return;
        };
        let (a, b) = if above {
            (
                i.checked_sub(1).and_then(|j| order(&rows[j])),
                order(&rows[i]),
            )
        } else {
            (order(&rows[i]), rows.get(i + 1).and_then(order))
        };
        let place = cleis_core::library::order_between(a, b);
        if let Some(id) = self.new_row(table, vec![], cx) {
            self.lib_change(id, |d| d.set_order(place), cx);
        }
    }

    /// Export as CSV (68d): the rows of the view, saved where the system's dialog says.
    pub fn export_table_csv(
        &mut self,
        table: PageId,
        view: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let Some(s) = self.session() else { return };
        let Some(n) = s.library.nodes.get(&table) else {
            return;
        };
        let v = view.and_then(|v| n.views.iter().find(|x| x.id == v));
        let text = table_csv(s, table, v);
        let name = format!("{}.csv", super::lib_files::safe_name(&n.meta.title));
        let dir = directories::UserDirs::new()
            .and_then(|u| u.document_dir().map(std::path::Path::to_path_buf))
            .unwrap_or_else(std::env::temp_dir);
        let rx = cx.prompt_for_new_path(&dir, Some(&name));
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(path))) = rx.await else {
                return;
            };
            // A BOM: Excel reads the accents.
            let r = std::fs::write(&path, format!("\u{feff}{text}"));
            this.update(cx, |app, cx| {
                let msg = match r {
                    Ok(()) => tr("Exported").to_string(),
                    Err(e) => crate::trf!("Not exported: {}", e),
                };
                app.toast_for(msg, 4, cx);
            })
            .ok();
        })
        .detach();
    }
}
