//! Les pages de l'organisation que lit la facturation : la table des projets et ses lignes
//! (format de la Bibliothèque de Cleis, partagé). Reelin n'a pas d'écran de Bibliothèque : il
//! lit ces pages, ajoute une ligne quand un dossier est créé et en change les cases.

use crate::app::{Session, SocleApp};
use crate::i18n::tr;
use cleis_core::library::{Cell, Field, FieldKind, Meta, NodeKind, PageDoc, View};
use cleis_core::templates::{self, Template};
use cleis_core::{MemberId, PageId, SpaceId};
use gpui_kit::Context;
use std::collections::{BTreeMap, BTreeSet};

/// Versions older than this are dropped once 50 changes are that old (D-173).
const HISTORY_KEPT_DAYS: i64 = 90;

/// A page of the organization, read.
pub struct Node {
    pub space: SpaceId,
    pub doc: PageDoc,
    pub meta: Meta,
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
            fields: vec![],
            views: vec![],
            cells: BTreeMap::new(),
        };
        n.refresh();
        n
    }
    /// Reads the document again (after a change, a merge).
    pub fn refresh(&mut self) {
        self.meta = self.doc.meta_info();
        if self.meta.kind == NodeKind::Table {
            self.fields = self.doc.fields();
            self.views = self.doc.views();
        }
        self.cells = self.doc.cells();
    }
}

/// The pages read, by id.
#[derive(Default)]
pub struct Pages {
    pub loaded: bool,
    pub nodes: BTreeMap<PageId, Node>,
}

/// The title shown for a page ("Untitled" when empty).
pub fn title_of(p: &Pages, id: PageId) -> String {
    p.nodes
        .get(&id)
        .map(|n| n.meta.title.trim().to_owned())
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| tr("Untitled").into())
}

/// The rows of a table, in their order.
pub fn rows_of(p: &Pages, table: PageId) -> Vec<PageId> {
    let mut v: Vec<(&PageId, &Node)> = p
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

/// Me, in the organization of `space` (who changed a page).
pub fn me(s: &Session, space: SpaceId) -> Option<MemberId> {
    s.org_of(space).and_then(|o| o.me()).map(|m| m.id)
}

/// Writes a page to the vault (and so to its organization at the next sync).
pub fn save(s: &mut Session, id: PageId) {
    let Some(n) = s.pages.nodes.get(&id) else {
        return;
    };
    if let Err(e) = s
        .vault
        .put_page(id, n.space, cleis_core::now(), &n.doc.to_bytes())
    {
        s.toast = Some(crate::trf!("Not saved: {}", e).into());
    }
}

/// Reads the pages again after a sync: what others wrote is merged into the documents read;
/// the copies a sync set aside are merged too, and the result saved.
pub fn reload(s: &mut Session) {
    if !s.pages.loaded {
        return;
    }
    let stored = s.vault.pages().unwrap_or_default();
    let ids: BTreeSet<PageId> = stored.iter().map(|(i, _, _)| *i).collect();
    for (id, space, bytes) in stored {
        match s.pages.nodes.get_mut(&id) {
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
                    s.pages.nodes.insert(id, Node::new(space, doc));
                }
            }
        }
    }
    // Erased elsewhere for good.
    s.pages.nodes.retain(|id, _| ids.contains(id));
    take_merges(s);
}

fn take_merges(s: &mut Session) {
    for (id, _, bytes) in s.vault.take_merges().unwrap_or_default() {
        if let Some(n) = s.pages.nodes.get_mut(&id)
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

/// The next number of an ID field: above every one given in the table, its trash included.
fn next_id(s: &Session, table: PageId, field: &str) -> f64 {
    s.pages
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

impl SocleApp {
    /// Reads the pages once the vault is open.
    pub fn load_pages(&mut self) {
        let Some(s) = self.session() else { return };
        if s.pages.loaded {
            return;
        }
        s.pages.loaded = true;
        let now = cleis_core::now();
        let mut trimmed = vec![];
        for (id, space, bytes) in s.vault.pages().unwrap_or_default() {
            if let Ok(mut doc) = PageDoc::from_bytes(id, &bytes) {
                if doc
                    .trim_history(now, HISTORY_KEPT_DAYS * 86_400, 50)
                    .unwrap_or(false)
                {
                    trimmed.push(id);
                }
                s.pages.nodes.insert(id, Node::new(space, doc));
            }
        }
        for id in trimmed {
            save(s, id);
        }
        take_merges(s);
    }

    /// Runs a change on a page, then keeps it: who and when, the vault.
    pub fn page_change<T>(
        &mut self,
        id: PageId,
        f: impl FnOnce(&PageDoc) -> Result<T, cleis_core::library::PageError>,
        cx: &mut Context<Self>,
    ) -> Option<T> {
        let s = self.session()?;
        let space = s.pages.nodes.get(&id)?.space;
        let by = me(s, space);
        let n = s.pages.nodes.get_mut(&id)?;
        let out = match f(&n.doc) {
            Ok(v) => v,
            Err(e) => {
                s.toast = Some(crate::trf!("Not saved: {}", e).into());
                cx.notify();
                return None;
            }
        };
        n.doc.touch(by);
        n.refresh();
        save(s, id);
        cx.notify();
        Some(out)
    }

    /// A new row in a table, with values; its "No." left empty (D-266).
    pub fn new_row(
        &mut self,
        table: PageId,
        values: Vec<(String, Cell)>,
        cx: &mut Context<Self>,
    ) -> Option<PageId> {
        self.new_row_sous(PageId::new(), table, values, cx)
    }

    /// Une ligne sous un identifiant déjà connu (archive reprise).
    pub fn new_row_sous(
        &mut self,
        id: PageId,
        table: PageId,
        values: Vec<(String, Cell)>,
        cx: &mut Context<Self>,
    ) -> Option<PageId> {
        let s = self.session()?;
        let tn = s.pages.nodes.get(&table)?;
        let space = tn.space;
        let doc = templates::new_row(&tn.doc, id, "");
        let last = rows_of(&s.pages, table)
            .last()
            .and_then(|r| s.pages.nodes.get(r))
            .map(|n| n.meta.order);
        let _ = doc.set_order(cleis_core::library::order_between(last, None));
        // An ID field (D-168): the next number, never one given before.
        let ids: Vec<String> = tn
            .fields
            .iter()
            .filter(|f| matches!(f.kind, FieldKind::AutoId { .. }))
            .map(|f| f.id.clone())
            .collect();
        for f in ids {
            let _ = doc.set_cell(&f, Some(&Cell::Number(next_id(s, table, &f))));
        }
        for (f, c) in &values {
            let _ = doc.set_cell(f, Some(c));
        }
        let by = me(s, space);
        if let Some(m) = by {
            let _ = doc.set_author(m);
        }
        doc.touch(by);
        s.pages.nodes.insert(id, Node::new(space, doc));
        save(s, id);
        cx.notify();
        Some(id)
    }

    pub fn set_cell(&mut self, row: PageId, field: &str, v: Option<Cell>, cx: &mut Context<Self>) {
        self.page_change(row, |d| d.set_cell(field, v.as_ref()), cx);
    }

    /// A Project table made in `space`, with its usual columns (organization without one).
    pub fn new_project_table(&mut self, space: SpaceId, cx: &mut Context<Self>) -> Option<PageId> {
        let s = self.session()?;
        let cur = s.prefs.currency.clone();
        let tr_dyn = |x: &str| crate::i18n::tr_dynamic(x);
        let opts = templates::options(Template::ProjectTable, &cur, &tr_dyn);
        let id = PageId::new();
        let d = templates::build(
            Template::ProjectTable,
            id,
            &tr_dyn(Template::ProjectTable.name()),
            None,
            opts.as_ref(),
            &tr_dyn,
        );
        let _ = d.set_template(false);
        if let Some(m) = me(s, space) {
            let _ = d.set_author(m);
            d.touch(Some(m));
        }
        s.pages.nodes.insert(id, Node::new(space, d));
        save(s, id);
        cx.notify();
        Some(id)
    }
}

/// The projects for `query`: the rows of the project tables, with their table's name and their
/// number; by name.
pub fn projects(s: &Session, query: &str) -> Vec<(PageId, String, String, String)> {
    let q = cleis_core::text::fold(query.trim());
    let mut v: Vec<(PageId, String, String, String)> = s
        .pages
        .nodes
        .iter()
        .filter(|(_, n)| !n.meta.template && n.meta.trashed.is_none())
        .filter_map(|(id, n)| {
            let parent = n.meta.parent?;
            let table = s.pages.nodes.get(&parent)?;
            if table.meta.kind != NodeKind::Table || table.meta.trashed.is_some() {
                return None;
            }
            // Only the rows of tables switched to projects (10/12/2026).
            if !table.meta.projects {
                return None;
            }
            let name = title_of(&s.pages, *id);
            let no = number_of(&s.pages, n);
            (q.is_empty()
                || cleis_core::text::fold(&name).contains(&q)
                || (!no.is_empty() && no.contains(&q)))
            .then(|| (*id, name, title_of(&s.pages, parent), no))
        })
        .collect();
    v.sort_by_key(|(_, n, _, _)| cleis_core::text::fold(n));
    v
}

/// A project's number (its table's number field), empty when it has none.
pub fn number_of(p: &Pages, n: &Node) -> String {
    let Some(table) = n.meta.parent.and_then(|id| p.nodes.get(&id)) else {
        return String::new();
    };
    cleis_core::library::number_in(&table.fields, &n.cells)
}
