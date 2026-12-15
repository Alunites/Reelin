//! A Library page's blocks (D-132, D-151; mockups Lib-Wiki, Lib-Project, Lib-Insert): text,
//! headings, lists, task boxes, toggles, callouts, code, tabs, a table shown in the page, links,
//! a project's tasks and notes. One block is typed in at a time (a box over its text); the
//! others are drawn with their marks applied. "/" in a block opens the menu of kinds; Markdown
//! shortcuts at the start of a line work too ("# ", "- ", "[] ", "> ", "```").

use super::library::{Editing, LibraryUi, Node, Slash, SlashMode, title_of};
use crate::app::{CleisApp, Session};
use crate::i18n::tr;
use crate::theme::*;
use crate::ui::*;
use cleis_core::library::{Block, BlockKind, NodeKind, Place, Target};
use cleis_core::{PageId, TaskId};
use gpui_kit::TestSupportExt;
use gpui_kit::component::input::{
    Backspace, Enter, Escape, Indent, IndentInline, InputEvent, InputState, MoveDown, MoveUp,
    Outdent, OutdentInline, Redo, SelectAll, Textarea, TextareaState, Undo,
};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, Div, FontStyle, FontWeight, HighlightStyle, MouseButton, SharedString,
    StrikethroughStyle, StyledText, Window, div, px,
};

const LINE: f32 = 24.;
/// Width of the margin holding a block's "+" and handle.
const GUTTER: f32 = 52.;

/// What the bar over a selection has open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextMenu {
    TurnInto,
    Link,
    Color,
    /// Mockup 75b: the block's text size.
    Size,
}

/// The kinds offered by "/" (mockup Lib-Insert), with their words to filter.
const KINDS: &[(Pick, &str, &str, &str)] = &[
    (
        Pick::Kind(BlockKind::Text),
        "Text",
        "text",
        "text texte paragraph",
    ),
    (
        Pick::Kind(BlockKind::H1),
        "Heading 1",
        "heading",
        "heading titre h1 #",
    ),
    (
        Pick::Kind(BlockKind::H2),
        "Heading 2",
        "heading",
        "heading titre h2 ##",
    ),
    (
        Pick::Kind(BlockKind::H3),
        "Heading 3",
        "heading",
        "heading titre h3 ###",
    ),
    (
        Pick::Kind(BlockKind::Task),
        "Task",
        "checkbox",
        "task tâche todo case",
    ),
    (
        Pick::Kind(BlockKind::Bullet),
        "Bulleted list",
        "bullets",
        "bullet list liste puces",
    ),
    (
        Pick::Kind(BlockKind::Number),
        "Numbered list",
        "numbers",
        "numbered list liste numéros",
    ),
    (
        Pick::Kind(BlockKind::Toggle),
        "Toggle",
        "toggle",
        "toggle replier déplier",
    ),
    // 10/12/2026: toggle headings, as in Notion.
    (
        Pick::ToggleHeading(1),
        "Toggle heading 1",
        "toggle",
        "toggle heading titre h1 replier déplier",
    ),
    (
        Pick::ToggleHeading(2),
        "Toggle heading 2",
        "toggle",
        "toggle heading titre h2 replier déplier",
    ),
    (
        Pick::ToggleHeading(3),
        "Toggle heading 3",
        "toggle",
        "toggle heading titre h3 replier déplier",
    ),
    (
        Pick::Kind(BlockKind::Callout),
        "Callout",
        "callout",
        "callout encadré",
    ),
    (
        Pick::Kind(BlockKind::Quote),
        "Quote",
        "quote",
        "quote citation",
    ),
    (Pick::Kind(BlockKind::Code), "Code", "code", "code"),
    (
        Pick::Kind(BlockKind::Divider),
        "Divider",
        "minus",
        "divider séparateur ligne",
    ),
    (
        Pick::Kind(BlockKind::Tabs),
        "Tabs",
        "tabs",
        "tabs onglets étapes steps",
    ),
    (
        Pick::Kind(BlockKind::Columns),
        "Columns",
        "columns",
        "columns colonnes côte à côte side by side deux two",
    ),
    (
        Pick::Kind(BlockKind::Equation),
        "Equation",
        "sigma",
        "equation équation formule formula math maths latex katex",
    ),
    (
        Pick::Kind(BlockKind::Synced),
        "Synced block",
        "refresh",
        "synced bloc synchronisé sync copie partout same everywhere",
    ),
    (
        Pick::Kind(BlockKind::Grid),
        "Table",
        "table",
        "table tableau grid simple grille",
    ),
    (
        Pick::Kind(BlockKind::Comments),
        "Comments",
        "note",
        "comments commentaires comment remarque discussion note",
    ),
    (
        Pick::Kind(BlockKind::Toc),
        "Table of contents",
        "list",
        "table of contents toc sommaire table des matières headings titres",
    ),
    (
        Pick::SubPage,
        "Page",
        "file",
        "page sous-page subpage new nouvelle",
    ),
    (
        Pick::SubFolder,
        "Collection",
        "folder",
        "collection folder dossier groupe group pages",
    ),
    (
        Pick::Table,
        "Advanced table",
        "table",
        "table advanced avancé tableau base database columns colonnes checkbox cases cocher liste list",
    ),
    (
        Pick::ProjectTable,
        "Project table",
        "table",
        "project projet table database base tableau",
    ),
    (
        Pick::SocialPlanning,
        "Social media planning",
        "megaphone",
        "social media réseaux sociaux planning posts publications calendrier éditorial instagram linkedin",
    ),
    (
        Pick::Kind(BlockKind::Tasks),
        "Tasks of this page",
        "checkbox",
        "tasks tâches calendar calendrier",
    ),
    (
        Pick::Kind(BlockKind::Pages),
        "Pages under this one",
        "file",
        "pages sous-pages notes",
    ),
    (
        Pick::Kind(BlockKind::Link),
        "Link to a page, task, contact…",
        "chain",
        "link lien page task contact @",
    ),
    (
        Pick::Kind(BlockKind::Bookmark),
        "Bookmark",
        "globe",
        "bookmark signet web site url aperçu preview lien link page",
    ),
    (
        Pick::Kind(BlockKind::File),
        "File",
        "upload",
        "file fichier upload image photo pdf video document envoyer",
    ),
    (
        Pick::MediaFolder,
        "Media folder",
        "database",
        "media médias folder dossier gallery galerie images photos video vidéos rushes 3d",
    ),
];

/// What a line of the "/" menu makes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pick {
    Kind(BlockKind),
    /// A new table made by hand (08/12/2026): a name, a box to tick, own columns after.
    Table,
    /// A new table of projects, shown in the page (D-153: an element, not a template).
    ProjectTable,
    /// A new social media planning, shown in the page (03/12/2026).
    SocialPlanning,
    /// A new page or folder under this one, its link where "/" was typed (30/11/2026).
    SubPage,
    SubFolder,
    /// A folder under this page, its files shown here as tiles (D-159).
    MediaFolder,
    /// A toggle whose line is a heading of this level (10/12/2026).
    ToggleHeading(u8),
}

impl Pick {
    pub fn key(self) -> &'static str {
        match self {
            Pick::Kind(k) => k.key(),
            Pick::Table => "table_columns",
            Pick::ProjectTable => "project_table",
            Pick::SocialPlanning => "social_planning",
            Pick::SubPage => "sub_page",
            Pick::SubFolder => "sub_folder",
            Pick::MediaFolder => "media_folder",
            Pick::ToggleHeading(1) => "toggle_h1",
            Pick::ToggleHeading(2) => "toggle_h2",
            Pick::ToggleHeading(_) => "toggle_h3",
        }
    }
}

/// What "/" offers for `query` (the words typed after it).
pub fn slash_kinds(query: &str) -> Vec<(Pick, &'static str, &'static str)> {
    let q = cleis_core::text::fold(query.trim());
    KINDS
        .iter()
        .filter(|(_, name, _, words)| {
            q.is_empty()
                || cleis_core::text::fold(name).contains(&q)
                || cleis_core::text::fold(words)
                    .split(' ')
                    .any(|w| w.starts_with(&q))
                || cleis_core::text::fold(&crate::i18n::tr_dynamic(name)).contains(&q)
        })
        .map(|(k, n, i, _)| (*k, *n, *i))
        .collect()
}

/// What a link can point at, for `query`: pages, then tasks, then contacts.
pub fn link_targets(s: &Session, query: &str) -> Vec<(Target, String, &'static str)> {
    let q = cleis_core::text::fold(query.trim());
    let hit = |t: &str| q.is_empty() || cleis_core::text::fold(t).contains(&q);
    let mut v = vec![];
    for (id, n) in &s.library.nodes {
        if !n.meta.template && n.meta.trashed.is_none() && hit(&n.meta.title) {
            v.push((Target::Page(*id), title_of(&s.library, *id), "file"));
        }
    }
    for k in &s.agenda.tasks {
        if k.done.is_none() && hit(&k.title) {
            v.push((Target::Task(k.id), k.title.clone(), "checkbox"));
        }
    }
    for c in &s.contacts {
        let name = c.display_name();
        if hit(&name) {
            v.push((Target::Contact(c.id), name, "user"));
        }
    }
    v.truncate(12);
    v
}

/// A line of the "@" menu.
pub struct Mention {
    pub target: Target,
    pub label: String,
    pub icon: &'static str,
    /// Where it is (its table, its day, its address…).
    pub sub: String,
    pub group: &'static str,
}

/// The words typed after the "@" at `from`, up to the cursor (the end of `text`).
pub fn mention_query(text: &str, from: usize) -> String {
    text.get(from + 1..).unwrap_or("").to_owned()
}

/// The lines of the menu opened by "@" (anything) or "#" (a project, D-156) at `sl.from` in
/// `text`.
pub fn mention_list(s: &Session, sl: &Slash, text: &str) -> Vec<Mention> {
    let q = mention_query(text, sl.from);
    if text.get(sl.from..sl.from + 1) == Some("#") {
        return projects(s, &q)
            .into_iter()
            .filter(|(id, _, _, _)| *id != sl.page)
            .take(20)
            .map(|(id, name, table, _)| Mention {
                target: Target::Page(id),
                label: name,
                icon: "file",
                sub: table,
                group: "Projects",
            })
            .collect();
    }
    mention_targets(s, sl.page, &q)
}

/// What "@" can name on `page`, for `query` (D-155): people, pages and projects, tasks, items
/// of the vault. A page of an organization only names the vault's items of that organization,
/// so that no private name goes into a shared page.
pub fn mention_targets(s: &Session, page: PageId, query: &str) -> Vec<Mention> {
    let q = cleis_core::text::fold(query.trim());
    let hit = |t: &str| q.is_empty() || cleis_core::text::fold(t).contains(&q);
    let per = if q.is_empty() { 4 } else { 8 };
    let space = s.library.nodes.get(&page).map(|n| n.space);
    let org = space.and_then(|sp| s.org_of(sp)).map(|o| o.m.key());
    let mut v = vec![];
    let mut people: Vec<Mention> = s
        .contacts
        .iter()
        .filter(|c| hit(&c.display_name()))
        .map(|c| Mention {
            target: Target::Contact(c.id),
            label: c.display_name(),
            icon: "user",
            sub: c.company.clone(),
            group: "People",
        })
        .collect();
    people.sort_by_key(|m| cleis_core::text::fold(&m.label));
    v.extend(people.into_iter().take(per));
    let mut pages: Vec<Mention> = s
        .library
        .nodes
        .iter()
        .filter(|(id, n)| {
            **id != page
                && !n.meta.template
                && n.meta.trashed.is_none()
                && n.meta.kind != NodeKind::Folder
                && hit(&n.meta.title)
        })
        // Audit of 09/12 (point 34): files in a section of their own.
        .map(|(id, n)| Mention {
            target: Target::Page(*id),
            label: title_of(&s.library, *id),
            icon: match n.meta.kind {
                NodeKind::Table => "table",
                NodeKind::File => "clip",
                _ => "file",
            },
            sub: n
                .meta
                .parent
                .map(|p| title_of(&s.library, p))
                .unwrap_or_default(),
            group: if n.meta.kind == NodeKind::File {
                "Files"
            } else {
                "Pages and projects"
            },
        })
        .collect();
    pages.sort_by_key(|m| (m.group == "Files", cleis_core::text::fold(&m.label)));
    v.extend(pages.into_iter().take(per));
    let mut tasks: Vec<Mention> = s
        .agenda
        .tasks
        .iter()
        .filter(|k| k.done.is_none() && hit(&k.title))
        .map(|k| Mention {
            target: Target::Task(k.id),
            label: k.title.clone(),
            icon: "checkbox",
            sub: String::new(),
            group: "Tasks",
        })
        .collect();
    tasks.sort_by_key(|m| cleis_core::text::fold(&m.label));
    v.extend(tasks.into_iter().take(per));
    let mut items: Vec<Mention> = s
        .entries
        .iter()
        .filter(|e| match &org {
            Some(k) => s.org_of(e.space).is_some_and(|o| &o.m.key() == k),
            None => true,
        })
        .filter(|e| hit(&e.name))
        .map(|e| Mention {
            target: Target::Entry(e.id),
            label: e.name.clone(),
            icon: "key",
            sub: e.username.clone(),
            group: "Passwords",
        })
        .collect();
    items.sort_by_key(|m| cleis_core::text::fold(&m.label));
    v.extend(items.into_iter().take(per));
    v
}

/// What a mention shows under the pointer (D-156): its icon, its name, a line about it, then a
/// few of its values. A vault item shows its name, account and site, never a secret.
#[derive(Clone)]
pub struct MentionCard {
    pub icon: &'static str,
    pub title: String,
    pub kicker: String,
    pub lines: Vec<(&'static str, String)>,
}

impl gpui_kit::Render for MentionCard {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = crate::theme::tokens(cx).clone();
        let mut d = div()
            .w(px(300.))
            .p(px(12.))
            .flex()
            .flex_col()
            .gap(px(6.))
            .rounded(RADIUS_LG)
            .bg(t.surface_raised)
            .border_1()
            .border_color(t.line_strong)
            .shadow_lg()
            .text_size(TEXT_SM)
            .text_color(t.text)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(icon(self.icon, 16., t.text_muted))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .font_weight(W_STRONG)
                            .text_size(TEXT_MD)
                            .truncate()
                            .child(self.title.clone()),
                    ),
            );
        if !self.kicker.is_empty() {
            d = d.child(
                div()
                    .text_color(t.text_muted)
                    .truncate()
                    .child(self.kicker.clone()),
            );
        }
        for (label, value) in &self.lines {
            d = d.child(
                div()
                    .flex()
                    .gap(px(8.))
                    .child(
                        div()
                            .w(px(80.))
                            .flex_none()
                            .text_color(t.text_faint)
                            .child(tr(label)),
                    )
                    .child(div().flex_1().min_w_0().truncate().child(value.clone())),
            );
        }
        d
    }
}

/// The card of what a mention names; `None` when it is gone.
pub fn mention_card(s: &Session, tg: Target) -> Option<MentionCard> {
    match tg {
        Target::Contact(c) => {
            let c = s.contacts.iter().find(|x| x.id == c)?;
            let kicker = [c.job_title.as_str(), c.company.as_str()]
                .iter()
                .filter(|x| !x.is_empty())
                .copied()
                .collect::<Vec<_>>()
                .join(" · ");
            let mut lines = vec![];
            if let Some(e) = c.emails.first() {
                lines.push(("Email", e.value.clone()));
            }
            if let Some(p) = c.phones.first() {
                lines.push(("Phone", p.value.clone()));
            }
            if !c.labels.is_empty() {
                lines.push((
                    "Labels",
                    c.labels.iter().cloned().collect::<Vec<_>>().join(", "),
                ));
            }
            Some(MentionCard {
                icon: "user",
                title: c.display_name(),
                kicker,
                lines,
            })
        }
        Target::Page(p) => {
            let n = s.library.nodes.get(&p)?;
            let parent = n.meta.parent.and_then(|x| s.library.nodes.get(&x));
            let in_table = parent.filter(|x| x.meta.kind == NodeKind::Table);
            let kicker = match (n.meta.kind, in_table) {
                (_, Some(_)) => tr("Project").to_owned(),
                (NodeKind::Table, _) => tr("Table").to_owned(),
                (NodeKind::Folder, _) if n.meta.media => tr("Media folder").to_owned(),
                (NodeKind::Folder, _) => tr("Collection").to_owned(),
                _ => tr("Page").to_owned(),
            };
            let mut lines = vec![];
            if let Some(par) = n.meta.parent {
                lines.push(("In", title_of(&s.library, par)));
            }
            // A project: its first values (status, people, dates…).
            if let Some(tb) = in_table {
                for f in tb
                    .fields
                    .iter()
                    .filter(|f| f.id != cleis_core::library::TITLE)
                    .take(4)
                {
                    if let Some(c) = n.cells.get(&f.id) {
                        let v = c.display(&f.kind);
                        if !v.is_empty() {
                            lines.push((leak_label(&f.name), v));
                        }
                    }
                }
            }
            lines.push(("Edited", crate::format::date(n.meta.updated)));
            Some(MentionCard {
                icon: match n.meta.kind {
                    NodeKind::Table => "table",
                    NodeKind::Folder => "folder",
                    _ => "file",
                },
                title: title_of(&s.library, p),
                kicker,
                lines,
            })
        }
        Target::Task(k) => {
            let k = s.agenda.tasks.iter().find(|x| x.id == k)?;
            let mut lines = vec![];
            let when = match (k.day, k.duration) {
                (Some(d), Some(m)) => format!(
                    "{} · {}",
                    super::agenda::short_date(d),
                    cleis_core::work::duration(m)
                ),
                (Some(d), None) => super::agenda::short_date(d),
                (None, Some(m)) => cleis_core::work::duration(m),
                (None, None) => tr("No date").to_owned(),
            };
            lines.push(("When", when));
            if let Some(p) = k.page {
                lines.push(("Project", title_of(&s.library, p)));
            }
            if !k.subtasks.is_empty() {
                let done = k.subtasks.iter().filter(|x| x.done).count();
                lines.push(("Subtasks", format!("{done} / {}", k.subtasks.len())));
            }
            Some(MentionCard {
                icon: "checkbox",
                title: k.title.clone(),
                kicker: if k.done.is_some() {
                    tr("Done").to_owned()
                } else {
                    tr("To do").to_owned()
                },
                lines,
            })
        }
        Target::Entry(e) => {
            let e = s.entries.iter().find(|x| x.id == e)?;
            let (vault, folder) = s.folder_label(e.space, true);
            let mut lines = vec![];
            if !e.username.is_empty() {
                lines.push(("Username", e.username.clone()));
            }
            if let Some(u) = e.urls.first() {
                lines.push(("Website", u.clone()));
            }
            Some(MentionCard {
                icon: "key",
                title: e.name.clone(),
                kicker: if vault.is_empty() {
                    folder
                } else {
                    format!("{vault} › {folder}")
                },
                lines,
            })
        }
        Target::Event(e) => {
            let e = s.agenda.events.iter().find(|x| x.id == e)?;
            Some(MentionCard {
                icon: "calendar",
                title: e.title.clone(),
                kicker: super::agenda::short_date(e.day),
                lines: vec![],
            })
        }
    }
}

/// A field's name as a card's label (names are few and live as long as Cleis).
fn leak_label(name: &str) -> &'static str {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
    static NAMES: OnceLock<Mutex<HashMap<String, &'static str>>> = OnceLock::new();
    let mut m = NAMES
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    if let Some(x) = m.get(name) {
        return x;
    }
    let x: &'static str = Box::leak(name.to_owned().into_boxed_str());
    m.insert(name.to_owned(), x);
    x
}

/// The projects for `query`: the rows of the Library's tables (pages under a table), with their
/// table's name; by name (D-156: "#", the Project of an event or a task).
pub fn projects(s: &Session, query: &str) -> Vec<(PageId, String, String, String)> {
    let q = cleis_core::text::fold(query.trim());
    let mut v: Vec<(PageId, String, String, String)> = s
        .library
        .nodes
        .iter()
        .filter(|(_, n)| !n.meta.template && n.meta.trashed.is_none())
        .filter_map(|(id, n)| {
            let parent = n.meta.parent?;
            let table = s.library.nodes.get(&parent)?;
            if table.meta.kind != NodeKind::Table || table.meta.trashed.is_some() {
                return None;
            }
            // Only the rows of tables switched to projects (10/12/2026, user's request: the
            // table's settings), not of other tables.
            if !table.meta.projects {
                return None;
            }
            let name = title_of(&s.library, *id);
            // Its number, shown beside the name and searched too (10/12/2026).
            let no = number_of(&s.library, n);
            (q.is_empty()
                || cleis_core::text::fold(&name).contains(&q)
                || (!no.is_empty() && no.contains(&q)))
            .then(|| (*id, name, title_of(&s.library, parent), no))
        })
        .collect();
    v.sort_by_key(|(_, n, _, _)| cleis_core::text::fold(n));
    v
}

/// The projects for a search, the likeliest first (14/12/2026, user's request): its number
/// typed whole, its name typed whole, a name that starts with the search, a word of it that
/// does, then the rest; within each, the project already chosen, then the latest changed.
pub fn projects_ranked(
    s: &Session,
    query: &str,
    chosen: Option<PageId>,
) -> Vec<(PageId, String, String, String)> {
    let q = cleis_core::text::fold(query.trim());
    let mut v = projects(s, query);
    let rank = |id: &PageId, name: &str, no: &str| -> u8 {
        if q.is_empty() {
            return 0;
        }
        let n = cleis_core::text::fold(name);
        if no == q {
            0
        } else if n == q {
            1
        } else if n.starts_with(&q) {
            2
        } else if n
            .split(|c: char| !c.is_alphanumeric())
            .any(|w| w.starts_with(&q))
        {
            3
        } else if no.starts_with(&q) {
            4
        } else {
            let _ = id;
            5
        }
    };
    let updated = |id: &PageId| s.library.nodes.get(id).map(|n| n.meta.updated).unwrap_or(0);
    v.sort_by_key(|(id, name, _, no)| {
        (
            rank(id, name, no),
            chosen != Some(*id),
            std::cmp::Reverse(updated(id)),
        )
    });
    v
}

/// A project's number (its table's number field: `no`, a "Numéro de dossier" or "Project
/// number", 13/12/2026), empty when it has none.
/// Bumped at each change of a page (`Node::refresh`): caches of the whole Library follow it.
pub static LIB_GEN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Mockup 82c: the rows sharing a file number, by row, for (generation, number of pages).
type SameIndex = (
    (u64, usize),
    std::collections::HashMap<PageId, std::rc::Rc<Vec<PageId>>>,
);

thread_local! {
    static SAME: std::cell::RefCell<Option<SameIndex>> = const { std::cell::RefCell::new(None) };
}

/// Mockup 82c: the rows of project tables of the same place (an organization, or the vault)
/// that have the file number of `row`, itself first; alone, only itself.
pub fn same_project(s: &Session, row: PageId) -> Vec<PageId> {
    let key = (
        LIB_GEN.load(std::sync::atomic::Ordering::Relaxed),
        s.library.nodes.len(),
    );
    let found = SAME.with(|c| {
        let mut c = c.borrow_mut();
        if c.as_ref().is_none_or(|(k, _)| *k != key) {
            let mut groups: std::collections::HashMap<(String, String), Vec<PageId>> =
                std::collections::HashMap::new();
            for (id, n) in &s.library.nodes {
                if n.meta.trashed.is_some() || n.meta.template {
                    continue;
                }
                let Some(table) = n.meta.parent.and_then(|p| s.library.nodes.get(&p)) else {
                    continue;
                };
                if !table.meta.projects || table.meta.trashed.is_some() {
                    continue;
                }
                let no = cleis_core::library::number_in(&table.fields, &n.cells);
                if no.is_empty() {
                    continue;
                }
                let place = s.org_of(n.space).map(|o| o.m.key()).unwrap_or_default();
                groups.entry((place, no)).or_default().push(*id);
            }
            let mut by = std::collections::HashMap::new();
            for (_, mut ids) in groups {
                if ids.len() < 2 {
                    continue;
                }
                ids.sort();
                let ids = std::rc::Rc::new(ids);
                for id in ids.iter() {
                    by.insert(*id, ids.clone());
                }
            }
            *c = Some((key, by));
        }
        c.as_ref().and_then(|(_, by)| by.get(&row).cloned())
    });
    let mut v = vec![row];
    if let Some(ids) = found {
        v.extend(ids.iter().copied().filter(|x| *x != row));
    }
    v
}

pub fn number_of(lib: &super::library::LibraryUi, n: &Node) -> String {
    let Some(table) = n.meta.parent.and_then(|p| lib.nodes.get(&p)) else {
        return String::new();
    };
    cleis_core::library::number_in(&table.fields, &n.cells)
}

/// The tables one can show in a page.
pub fn table_targets(s: &Session, query: &str) -> Vec<(PageId, String)> {
    let q = cleis_core::text::fold(query.trim());
    s.library
        .nodes
        .iter()
        .filter(|(_, n)| {
            n.meta.kind == NodeKind::Table
                && n.meta.trashed.is_none()
                && !n.meta.template
                && (q.is_empty() || cleis_core::text::fold(&n.meta.title).contains(&q))
        })
        .map(|(id, _)| (*id, title_of(&s.library, *id)))
        .collect()
}

pub fn blocks(s: &Session, id: PageId, n: &Node, t: &Tokens, cx: &mut Context<CleisApp>) -> Div {
    let space = n.space;
    let mut col = div().flex().flex_col().gap(px(2.));
    if n.blocks.is_empty() && n.meta.kind == NodeKind::Page {
        // A page with nothing yet: the templates, then a line to type in (mockup Lib-Insert).
        let mut cards = div().flex().flex_wrap().gap(px(10.));
        for tpl in [
            cleis_core::templates::Template::MeetingNotes,
            cleis_core::templates::Template::Workflow,
            cleis_core::templates::Template::ProjectPage,
        ] {
            cards = cards.child(super::library::template_card(
                &format!("lib-fill-{}", tpl.key()),
                t,
                Some(tpl.icon()),
                NodeKind::Page,
                crate::i18n::tr_dynamic(tpl.name()),
                crate::i18n::tr_dynamic(tpl.blurb()),
                false,
                cx.listener(move |this, _, window, cx| {
                    this.fill_from_template(id, tpl, window, cx)
                }),
            ));
        }
        let own: Vec<PageId> = s
            .library
            .nodes
            .iter()
            .filter(|(_, x)| x.meta.template && x.meta.trashed.is_none())
            .map(|(k, _)| *k)
            .take(3)
            .collect();
        for o in own {
            let x = &s.library.nodes[&o];
            cards = cards.child(super::library::template_card(
                &format!("lib-fill-own-{o}"),
                t,
                x.meta.icon.as_deref(),
                x.meta.kind,
                title_of(&s.library, o),
                tr("Template of the team").into(),
                false,
                cx.listener(move |this, _, window, cx| this.fill_from_own(id, o, window, cx)),
            ));
        }
        col = col
            .child(
                div()
                    .pb(px(6.))
                    .text_size(TEXT_XS)
                    .font_weight(W_STRONG)
                    .text_color(t.text_muted)
                    .child(tr("Start from a template")),
            )
            .child(cards)
            .child(
                div()
                    .id("lib-first-line")
                    .mt(px(16.))
                    .h(px(LINE + 8.))
                    .flex()
                    .items_center()
                    .cursor_text()
                    .text_color(t.text_faint)
                    .child(tr("Type / for blocks, or just write"))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.focus_first_block(id, window, cx)
                    }))
                    .test_support(),
            );
        return col;
    }
    col = col.child(s.library.flip.area(list(s, id, space, &n.blocks, 0, t, cx)));
    // A click below the last block types at the end of the page.
    col.child(
        div()
            .id("lib-page-end")
            .h(px(80.))
            .cursor_text()
            .drag_over::<super::library::PageDrag>(|d, _, _, cx| {
                d.border_t_2().border_color(crate::theme::tokens(cx).focus)
            })
            .on_drop(
                cx.listener(move |this, d: &super::library::PageDrag, _, cx| {
                    this.drop_page_link(id, None, d.id, cx)
                }),
            )
            .on_click(cx.listener(move |this, _, window, cx| this.type_at_end(id, window, cx)))
            .test_support(),
    )
}

pub(crate) fn list(
    s: &Session,
    page: PageId,
    space: cleis_core::SpaceId,
    items: &[Block],
    depth: usize,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> Div {
    let mut d = div().flex().flex_col().gap(px(2.));
    let mut number = 0;
    // A block that changes places glides there (30/11/2026): its slot is its rank under the
    // block above it.
    let parent = items.first().map(|b| b.id.as_str()).unwrap_or("");
    for (rank, b) in items.iter().enumerate() {
        number = if b.kind == BlockKind::Number {
            number + 1
        } else {
            0
        };
        d = d.child(s.library.flip.item(
            b.id.clone(),
            format!("{depth}-{parent}-{rank}"),
            block_row(s, page, space, b, number, depth, t, cx),
        ));
    }
    d
}

/// A block dragged by its handle.
#[derive(Clone)]
pub struct BlockDrag {
    pub page: PageId,
    pub block: String,
    pub label: String,
    /// The block itself, drawn under the pointer and where it would land (D-154).
    pub copy: Block,
    /// Every block moved: the selection when the handle is one of it, else this one (D-155).
    pub all: Vec<Block>,
}

impl BlockDrag {
    pub fn moves(&self, id: &str) -> bool {
        self.all.iter().any(|b| b.id == id)
    }
}

/// Blocks as they are dragged: their look, smaller, under the pointer.
pub struct BlockGhost(pub Vec<Block>);

/// How many dragged blocks are drawn; a line counts the others.
const GHOST_SHOWN: usize = 6;

/// The look of dragged blocks, one under the other.
pub fn blocks_look(all: &[Block], t: &Tokens) -> Div {
    let mut d = div().flex().flex_col().gap(px(2.));
    for b in all.iter().take(GHOST_SHOWN) {
        d = d.child(block_look(b, t));
    }
    if all.len() > GHOST_SHOWN {
        d = d.child(
            div()
                .text_size(TEXT_XS)
                .text_color(t.text_muted)
                .child(crate::trf!("{} more", all.len() - GHOST_SHOWN)),
        );
    }
    d
}

impl gpui_kit::Render for BlockGhost {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = crate::theme::tokens(cx).clone();
        div()
            .w(px(460.))
            .px(px(10.))
            .py(px(6.))
            .rounded(RADIUS_MD)
            .bg(t.surface_raised)
            .border_1()
            .border_color(t.line_strong)
            .shadow_lg()
            .opacity(0.92)
            .child(blocks_look(&self.0, &t))
    }
}

/// How much bigger or smaller a block's text is drawn (mockups 75b, 75c): the page's text size
/// (Small 13/15, Large 17/15), then the block's own size mark (Small 13, Large 18, Extra large
/// 22, over 15).
pub fn text_scale(s: &Session, page: PageId, b: &Block) -> f32 {
    let page_scale = match s
        .library
        .nodes
        .get(&page)
        .and_then(|n| n.meta.text_size.as_deref())
    {
        Some("s") => 13. / 15.,
        Some("l") => 17. / 15.,
        _ => 1.,
    };
    page_scale * block_scale(b)
}

/// The block's own size mark (the first one its text carries).
pub fn block_scale(b: &Block) -> f32 {
    if !b.text.contains("<sz:") {
        return 1.;
    }
    match cleis_core::inline::parse(&b.text)
        .runs
        .iter()
        .map(|r| r.style.size)
        .find(|n| *n != 0)
    {
        Some(1) => 13. / 15.,
        Some(2) => 18. / 15.,
        Some(3) => 22. / 15.,
        _ => 1.,
    }
}

/// A block drawn without its controls (a drag, the place it would land).
pub fn block_look(b: &Block, t: &Tokens) -> Div {
    let (size, weight) = match b.heading() {
        Some(1) => (22., W_STRONG),
        Some(2) => (18., W_STRONG),
        Some(_) => (16., W_STRONG),
        None => (14., FontWeight(400.)),
    };
    let text = cleis_core::inline::parse(&b.text).text;
    let prefix: Option<String> = match b.kind {
        BlockKind::Bullet => Some("•".into()),
        BlockKind::Number => Some("1.".into()),
        BlockKind::Task => Some(if b.checked { "☑" } else { "☐" }.into()),
        BlockKind::Toggle => Some("▸".into()),
        BlockKind::Callout => b.icon.clone(),
        _ => None,
    };
    let label = match b.kind {
        BlockKind::Grid => tr("Table").to_owned(),
        BlockKind::TableView => tr("Table").to_owned(),
        BlockKind::Divider => "———".into(),
        BlockKind::Tasks => tr("Tasks").to_owned(),
        BlockKind::Pages => tr("Notes").to_owned(),
        BlockKind::Link => tr("Link").to_owned(),
        BlockKind::File => tr("File").to_owned(),
        BlockKind::Folder => tr("Media folder").to_owned(),
        _ if text.is_empty() => " ".into(),
        _ => text.chars().take(160).collect(),
    };
    div()
        .flex()
        .items_start()
        .gap(px(8.))
        .text_size(px(size))
        .font_weight(weight)
        .text_color(t.text)
        .when(b.kind == BlockKind::Code, |d| d.font_family(FONT_MONO))
        .when_some(prefix, |d, p| {
            d.child(div().text_color(t.text_muted).child(p))
        })
        .child(
            div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .text_ellipsis()
                .whitespace_nowrap()
                .child(label),
        )
}

#[allow(clippy::too_many_arguments)]
fn block_row(
    s: &Session,
    page: PageId,
    space: cleis_core::SpaceId,
    b: &Block,
    number: usize,
    depth: usize,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> AnyElement {
    let id = b.id.clone();
    let group: SharedString = format!("blk-{id}-g").into();
    let editing = s
        .library
        .editing
        .as_ref()
        .is_some_and(|e| e.page == page && e.block == id);
    // A toggle heading has its heading's size (10/12/2026).
    let (size, weight, top) = match b.heading() {
        Some(1) => (26., W_STRONG, 18.),
        Some(2) => (20., W_STRONG, 14.),
        Some(_) => (16., W_STRONG, 8.),
        None => (15., FontWeight(400.), 0.),
    };
    // Mockups 75b, 75c: the page's text size, then the block's own.
    let size: f32 = (size * text_scale(s, page, b)).round();
    let line = (size * 1.5_f32).round().max(LINE);
    let tone = b.color.as_deref().map(|c| tone_color(t, c));
    let prefix: Option<AnyElement> = match b.kind {
        BlockKind::Bullet => Some(
            div()
                .w(px(22.))
                .h(px(line))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .child(div().size(px(5.)).rounded_full().bg(t.text))
                .into_any_element(),
        ),
        BlockKind::Number => Some(
            div()
                .w(px(22.))
                .h(px(line))
                .flex_none()
                .flex()
                .items_center()
                .text_color(t.text_muted)
                .child(format!("{number}."))
                .into_any_element(),
        ),
        BlockKind::Task => {
            let bid = id.clone();
            let has_task = cleis_core::library::task_target(b).is_some();
            Some(
                div()
                    .id(SharedString::from(format!("blk-check-{id}")))
                    .w(px(26.))
                    .h(px(line))
                    .flex_none()
                    .flex()
                    .items_center()
                    .cursor_pointer()
                    .child(crate::ui::tick_box(t, b.checked))
                    .when(has_task, |d| {
                        d.tooltip(|window, cx| {
                            gpui_kit::component::tooltip::Tooltip::new(tr("Also in the calendar"))
                                .build(window, cx)
                        })
                    })
                    .on_click(
                        cx.listener(move |this, _, _, cx| this.toggle_block_check(page, &bid, cx)),
                    )
                    .test_support()
                    .into_any_element(),
            )
        }
        BlockKind::Toggle => {
            let bid = id.clone();
            Some(
                div()
                    .id(SharedString::from(format!("blk-fold-{id}")))
                    .w(px(22.))
                    .h(px(line))
                    .flex_none()
                    .flex()
                    .items_center()
                    .cursor_pointer()
                    // 02/12/2026: a filled caret, larger than a chevron.
                    .child(icon(
                        if b.collapsed { "caretR" } else { "caretD" },
                        16.,
                        t.text_muted,
                    ))
                    .on_click(
                        cx.listener(move |this, _, _, cx| this.toggle_block_fold(page, &bid, cx)),
                    )
                    .test_support()
                    .into_any_element(),
            )
        }
        _ => None,
    };
    let content: AnyElement = match b.kind {
        BlockKind::Divider => div()
            .h(px(LINE))
            .w_full()
            .flex()
            .items_center()
            .child(div().h(px(1.)).w_full().bg(t.line_strong))
            .into_any_element(),
        BlockKind::Tabs => tabs_block(s, page, space, b, depth, t, cx).into_any_element(),
        // D-171.
        BlockKind::Columns => {
            super::lib_blocks::columns_block(s, page, space, b, depth, t, cx).into_any_element()
        }
        BlockKind::Toc => super::lib_blocks::toc_block(s, page, b, t, cx).into_any_element(),
        // 01/12/2026: the page's comments, where "/" put them.
        BlockKind::Comments => match s.library.nodes.get(&page) {
            Some(n) => super::lib_history::comments(s, page, n, true, t, cx).into_any_element(),
            None => div().into_any_element(),
        },
        // Right-click › Open, Read again, Show as… (mockup 64i).
        BlockKind::Bookmark => div()
            .w_full()
            .on_mouse_down(MouseButton::Right, {
                let id = b.id.clone();
                cx.listener(move |this, ev: &gpui_kit::MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    this.open_block_menu(page, &id, ev.position, window, cx);
                })
            })
            // A new look fades in (mockup 64i).
            .child(crate::ui::fade_in(
                &format!("bm-look-{}-{}", b.id, super::lib_blocks::bookmark_look(b)),
                div()
                    .w_full()
                    .child(super::lib_blocks::bookmark_block(s, b, t, cx)),
            ))
            .into_any_element(),
        BlockKind::Equation => super::lib_blocks::equation_block(s, page, b, editing, t, cx),
        BlockKind::Synced => super::lib_blocks::synced_block(s, page, space, b, depth, t, cx),
        BlockKind::Link
            if b.view.as_deref() == Some("preview")
                && let Some(Target::Page(p)) = b.target.as_deref().and_then(Target::parse) =>
        {
            super::lib_blocks::page_preview(s, p, b, t, cx)
        }
        BlockKind::TableView => super::lib_table::embedded(s, page, b, t, cx).into_any_element(),
        BlockKind::Link => link_block(s, page, b, t, cx).into_any_element(),
        // Its own right-click: Open, Show as a line, Save a copy… (D-157).
        BlockKind::File => div()
            .w_full()
            .on_mouse_down(MouseButton::Right, {
                let id = b.id.clone();
                cx.listener(move |this, ev: &gpui_kit::MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    this.open_block_menu(page, &id, ev.position, window, cx);
                })
            })
            // Another look (Show as) fades in (07/12/2026).
            .child(crate::ui::fade_in(
                &format!("file-look-{}-{:?}", b.id, b.view),
                div()
                    .w_full()
                    .child(super::lib_files::file_block(s, b, t, cx)),
            ))
            .into_any_element(),
        // A folder's files in the page (D-159): tiles or lines, a drop puts files in it.
        BlockKind::Folder => div()
            .w_full()
            .on_mouse_down(MouseButton::Right, {
                let id = b.id.clone();
                cx.listener(move |this, ev: &gpui_kit::MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    this.open_block_menu(page, &id, ev.position, window, cx);
                })
            })
            .child(super::lib_files::folder_block(s, b, t, cx))
            .into_any_element(),
        BlockKind::Tasks => super::lib_tasks::block(s, page, t, cx).into_any_element(),
        BlockKind::Pages => pages_block(s, page, space, t, cx).into_any_element(),
        BlockKind::Grid => grid_block(s, page, b, t, cx).into_any_element(),
        BlockKind::Callout => {
            let bid = id.clone();
            // 07/12/2026 (user's request): no emoji by default; a faint face on hover picks one.
            let emoji = b.icon.clone();
            let group = SharedString::from(format!("callout-{id}"));
            div()
                .group(group.clone())
                .w_full()
                .flex()
                .gap(px(10.))
                .p(px(12.))
                .rounded(RADIUS_MD)
                .bg(tone.map(|c| c.opacity(0.10)).unwrap_or(t.surface))
                .border_1()
                .border_color(t.line)
                .child(
                    div()
                        .id(SharedString::from(format!("blk-callout-icon-{id}")))
                        .flex_none()
                        .text_size(px(18.))
                        .cursor_pointer()
                        .map(|d| match emoji {
                            Some(e) => d.child(e),
                            None => d
                                .w(px(18.))
                                .h(px(22.))
                                .flex()
                                .items_center()
                                .invisible()
                                .group_hover(group.clone(), |d| d.visible())
                                .child(crate::ui::icon("smile", 15., t.text_faint)),
                        })
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.open_icon_picker(
                                super::library::IconFor::Callout(page, bid.clone()),
                                window,
                                cx,
                            )
                        }))
                        .test_support(),
                )
                .child(div().flex_1().min_w_0().child(text_view(
                    s,
                    page,
                    b,
                    editing,
                    15.,
                    FontWeight(400.),
                    None,
                    t,
                    cx,
                )))
                .into_any_element()
        }
        BlockKind::Quote => div()
            .w_full()
            .pl(px(12.))
            .border_l_2()
            .border_color(t.line_strong)
            .child(text_view(
                s,
                page,
                b,
                editing,
                15.,
                FontWeight(400.),
                tone,
                t,
                cx,
            ))
            .into_any_element(),
        BlockKind::Code => {
            // 10/12/2026: a copy button at the top right, always there (shown only under the
            // pointer, the page's hover left it hidden in the tests).
            // Code is written as it is (no marks in it).
            let code = b.text.clone();
            div()
                .id(SharedString::from(format!("code-{}", b.id)))
                .w_full()
                .relative()
                .p(px(10.))
                .pr(px(40.))
                .rounded(RADIUS_MD)
                // 13/12/2026: its colour (right-click › Colour) tints its background.
                .bg(tone.map(|c| c.opacity(0.10)).unwrap_or(t.surface))
                .border_1()
                .border_color(t.line)
                .hover(|d| d.border_color(t.line_strong))
                .font_family(FONT_MONO)
                .text_size(TEXT_SM)
                .child(text_view(
                    s,
                    page,
                    b,
                    editing,
                    13.,
                    FontWeight(400.),
                    None,
                    t,
                    cx,
                ))
                .child(
                    div().absolute().top(px(5.)).right(px(5.)).child(
                        icon_button(
                            SharedString::from(format!("code-copy-{}", b.id)),
                            t,
                            "copy",
                            true,
                        )
                        .occlude()
                        // The page's own mouse down (selection) does not take this click.
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .tooltip(tip(tr("Copy")))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(
                                code.clone(),
                            ));
                            if let Some(s) = this.session() {
                                s.toast = Some(tr("Copied").into());
                            }
                            cx.notify();
                        }))
                        .test_support(),
                    ),
                )
                .into_any_element()
        }
        _ => {
            let strike = b.kind == BlockKind::Task && b.checked;
            div()
                .flex_1()
                .min_w_0()
                .when(strike, |d| d.text_color(t.text_faint).line_through())
                .child(text_view(s, page, b, editing, size, weight, tone, t, cx))
                .into_any_element()
        }
    };
    let bid = id.clone();
    let label = b.text.chars().take(40).collect::<String>();
    // Its handle dragged: the whole selection when it is part of it (D-155).
    let moved = if s.library.blocks_selected.len() > 1 && s.library.blocks_selected.contains(&id) {
        s.library
            .nodes
            .get(&page)
            .map(|n| selected_in(&n.blocks, &s.library.blocks_selected))
            .unwrap_or_default()
    } else {
        vec![b.clone()]
    };
    let slash_here = s
        .library
        .slash
        .as_ref()
        .filter(|sl| sl.page == page && sl.block == id);
    // The handle and "+" sit in the margin, centred on the first line of text; the row reaches
    // into the margin so that the pointer going to them stays over it (D-153).
    // (space above the first line, its height), as each kind draws it.
    let (pad, first) = match b.kind {
        BlockKind::Callout => (13., LINE),
        BlockKind::Code => (11., 20.),
        BlockKind::Grid => (5., LINE),
        BlockKind::Divider => (0., LINE),
        BlockKind::Link => (0., LINE + 4.),
        // 03/12/2026: a file's handle at its top edge, whatever its height (user's request).
        BlockKind::File => (
            0.,
            if b.view.as_deref() == Some("link") {
                32.
            } else {
                22.
            },
        ),
        BlockKind::TableView => (6., 32.),
        BlockKind::Folder => (0., 40.),
        BlockKind::Tasks | BlockKind::Pages => (16., 32.),
        BlockKind::Tabs => (0., 32.),
        BlockKind::Columns => (4., line),
        BlockKind::Toc => (4., 26.),
        BlockKind::Comments => (8., line),
        BlockKind::Bookmark => (12., 20.),
        BlockKind::Equation => (6., 32.),
        BlockKind::Synced => (4., line),
        _ => (0., line),
    };
    let row = div()
        .id(SharedString::from(format!("blk-{id}")))
        .group(group.clone())
        .relative()
        // 08/12/2026: a right-click anywhere on a block (a table, a picture, its margins…),
        // selected or not, opens its menu, never the page's; a part with a menu of its own
        // (a cell, a row, a view) keeps it.
        .on_mouse_down(MouseButton::Right, {
            let bid = id.clone();
            cx.listener(move |this, ev: &gpui_kit::MouseDownEvent, window, cx| {
                cx.stop_propagation();
                this.open_block_menu(page, &bid, ev.position, window, cx)
            })
        })
        .child(crate::marquee::mark("lib", id.clone()))
        // The table of contents scrolls to a heading by where it was drawn (D-171).
        .when(b.heading().is_some(), |d| {
            d.child(super::lib_blocks::heading_mark(&id))
        })
        .ml(px(-GUTTER))
        .pl(px(GUTTER))
        .pt(px(top))
        .flex()
        .items_start()
        // Selected: the block itself is tinted, not the margin of its handle (as in Notion).
        .when(s.library.blocks_selected.contains(&id), |d| {
            d.child(
                div()
                    .absolute()
                    .left(px(GUTTER - 4.))
                    .right_0()
                    .top(px(top))
                    .bottom_0()
                    .rounded(RADIUS_SM)
                    .bg(t.text_selection.opacity(0.35)),
            )
        })
        .child(
            div()
                .absolute()
                .left(px(2.))
                .top(px(top + pad + (first - 22.) / 2.))
                .w(px(44.))
                .flex()
                .justify_end()
                .gap(px(2.))
                .invisible()
                .group_hover(group.clone(), |d| d.visible())
                .child(
                    div()
                        .id(SharedString::from(format!("blk-add-{id}")))
                        .size(px(22.))
                        .rounded(RADIUS_SM)
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(|d| d.bg(t.surface_hover))
                        .child(icon("plus", 14., t.text_faint))
                        .tooltip(|window, cx| {
                            gpui_kit::component::tooltip::Tooltip::new(tr(
                                "Click to add below · Alt-click to add above",
                            ))
                            .build(window, cx)
                        })
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click({
                            let bid = bid.clone();
                            cx.listener(move |this, ev: &gpui_kit::ClickEvent, window, cx| {
                                let above = ev.modifiers().alt;
                                this.plus_block(page, &bid, above, window, cx)
                            })
                        })
                        .test_support(),
                )
                .child(
                    div()
                        .id(SharedString::from(format!("blk-grip-{id}")))
                        .size(px(22.))
                        .rounded(RADIUS_SM)
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_grab()
                        .hover(|d| d.bg(t.surface_hover))
                        .child(icon("grip", 14., t.text_faint))
                        .tooltip(|window, cx| {
                            gpui_kit::component::tooltip::Tooltip::new(tr(
                                "Drag to move · right-click for the menu",
                            ))
                            .build(window, cx)
                        })
                        // Left button: drag only; the menu is on the right button (D-154).
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_mouse_down(MouseButton::Right, {
                            let bid = bid.clone();
                            cx.listener(move |this, ev: &gpui_kit::MouseDownEvent, window, cx| {
                                cx.stop_propagation();
                                this.open_block_menu(page, &bid, ev.position, window, cx)
                            })
                        })
                        .on_click({
                            let bid = bid.clone();
                            cx.listener(move |this, ev: &gpui_kit::ClickEvent, window, cx| {
                                this.click_handle(page, &bid, ev.modifiers(), window, cx)
                            })
                        })
                        .on_drag(
                            BlockDrag {
                                page,
                                block: bid.clone(),
                                label: label.clone(),
                                copy: b.clone(),
                                all: moved,
                            },
                            |d, _, _, cx| cx.new(|_| BlockGhost(d.all.clone())),
                        )
                        .test_support(),
                ),
        )
        .when_some(prefix, |d, p| d.child(p))
        .child(content)
        // A block dragged over this one: where it would land is drawn (D-154).
        .on_drag_move::<BlockDrag>({
            let bid = bid.clone();
            cx.listener(
                move |this, ev: &gpui_kit::DragMoveEvent<BlockDrag>, _, cx| {
                    if !ev.bounds.contains(&ev.event.position) {
                        return;
                    }
                    let d = ev.drag(cx);
                    if d.page != page {
                        return;
                    }
                    let above = ev.event.position.y < ev.bounds.center().y;
                    if d.moves(&bid) {
                        return;
                    }
                    let want = Some((bid.clone(), d.block.clone(), above, d.all.clone()));
                    if let Some(s) = this.session()
                        && s.library.block_drop.as_ref().map(|x| (&x.0, x.2))
                            != want.as_ref().map(|x| (&x.0, x.2))
                    {
                        s.library.block_drop = want;
                        cx.notify();
                    }
                },
            )
        })
        .on_drop({
            let bid = bid.clone();
            cx.listener(move |this, d: &BlockDrag, _, cx| {
                // 10/12/2026: where the line shows, whatever is under the pointer at the release
                // (a quick flick let go over the block itself, or between two, snapped back).
                let (to, above) = this
                    .session()
                    .and_then(|s| s.library.block_drop.take())
                    .map(|x| (x.0, x.2))
                    .unwrap_or((bid.clone(), false));
                this.drop_blocks(page, d, &to, above, cx);
            })
        })
        // Files from the computer over this block (30/11/2026): they land above or below it, as
        // the pointer says (a line shows where).
        .on_drag_move::<gpui_kit::ExternalPaths>({
            let bid = bid.clone();
            // Over a folder's files (D-159), they go into the folder: no line.
            let into_folder = b.kind == BlockKind::Folder;
            cx.listener(
                move |this, ev: &gpui_kit::DragMoveEvent<gpui_kit::ExternalPaths>, _, cx| {
                    if !ev.bounds.contains(&ev.event.position) {
                        return;
                    }
                    let above = ev.event.position.y < ev.bounds.center().y;
                    let want = (!into_folder).then(|| (page, bid.clone(), above));
                    if let Some(s) = this.session()
                        && s.library.files.drop_at != want
                    {
                        s.library.files.drop_at = want;
                        cx.notify();
                    }
                },
            )
        })
        .when(
            s.library
                .files
                .drop_at
                .as_ref()
                .is_some_and(|x| x.1 == id && cx.has_active_drag()),
            |d| {
                let above = s.library.files.drop_at.as_ref().is_some_and(|x| x.2);
                if above {
                    d.border_t_2().border_color(t.focus)
                } else {
                    d.border_b_2().border_color(t.focus)
                }
            },
        )
        // A page dragged from the sidebar: a link to it under this block (D-153).
        .drag_over::<super::library::PageDrag>(|d, _, _, cx| {
            d.border_b_2().border_color(crate::theme::tokens(cx).focus)
        })
        .on_drop({
            let bid = bid.clone();
            cx.listener(move |this, d: &super::library::PageDrag, _, cx| {
                this.drop_page_link(page, Some(bid.clone()), d.id, cx)
            })
        })
        .when_some(slash_here.cloned(), |d, sl| {
            d.child(popup_below_left(
                menu_in("lib-slash-in", div().child(slash_menu(s, &sl, t, cx))),
                px(line + top),
            ))
        });
    // The block being dragged stays faint in its place; where it would land, its look.
    let drop = s.library.block_drop.as_ref();
    let dragged_here = drop.is_some_and(|x| x.3.iter().any(|m| m.id == id));
    let row = row.when(dragged_here, |d| d.opacity(0.35));
    let slot = drop
        .filter(|x| x.0 == id && !x.3.iter().any(|m| m.id == id))
        .map(|x| {
            (
                x.2,
                div()
                    .ml(px(0.))
                    .my(px(2.))
                    .px(px(8.))
                    .py(px(4.))
                    .rounded(RADIUS_SM)
                    .border_1()
                    .border_dashed()
                    .border_color(t.focus)
                    .bg(t.focus.opacity(0.06))
                    .opacity(0.7)
                    .child(blocks_look(&x.3, t))
                    .id(SharedString::from(format!("blk-slot-{id}")))
                    .on_drop({
                        let (to, above) = (id.clone(), x.2);
                        cx.listener(move |this, d: &BlockDrag, _, cx| {
                            if let Some(s) = this.session() {
                                s.library.block_drop = None;
                            }
                            this.drop_blocks(page, d, &to, above, cx);
                        })
                    }),
            )
        });
    let row: AnyElement = match slot {
        Some((above, ghost)) => {
            let d = div().flex().flex_col();
            if above {
                d.child(ghost).child(row).into_any_element()
            } else {
                d.child(row).child(ghost).into_any_element()
            }
        }
        None => row.into_any_element(),
    };
    // A toggle's content, indented; hidden when folded. Its lines unroll under it, and roll up
    // into it when it folds (02/12/2026).
    // Folded and not rolling up: its lines are not built at all.
    let rolled = if b.kind != BlockKind::Toggle
        || (b.collapsed && crate::ui::leaving(s, &format!("fold-blk-{id}")).is_none())
    {
        None
    } else {
        crate::ui::fold_section(
            s,
            &format!("blk-{id}"),
            b.collapsed,
            div().pl(px(24.)).child(if b.children.is_empty() {
                let bid = id.clone();
                div().child(
                    div()
                        .id(SharedString::from(format!("blk-empty-toggle-{id}")))
                        .h(px(LINE))
                        .flex()
                        .items_center()
                        .text_color(t.text_faint)
                        .cursor_text()
                        .child(tr("Empty toggle: click to write inside"))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.add_block_in(page, Place::FirstIn(bid.clone()), window, cx)
                        }))
                        .test_support(),
                )
            } else {
                list(s, page, space, &b.children, depth + 1, t, cx)
            }),
        )
    };
    if let Some(inside) = rolled {
        return div()
            .flex()
            .flex_col()
            .child(row)
            .child(inside)
            .into_any_element();
    }
    // A list item's own list (Tab after Enter, 07/12/2026), always shown under it.
    if b.kind.is_list() && !b.children.is_empty() {
        return div()
            .flex()
            .flex_col()
            .child(row)
            .child(
                div()
                    .pl(px(24.))
                    .child(list(s, page, space, &b.children, depth + 1, t, cx)),
            )
            .into_any_element();
    }
    row.into_any_element()
}

pub fn tone_color(t: &Tokens, tone: &str) -> gpui_kit::Hsla {
    match tone {
        "ok" => t.success_text,
        "warn" => t.warning_text,
        "danger" => t.danger_text,
        "set" => t.set_text,
        "auto" => t.auto_text,
        _ => t.accent_text,
    }
}

/// Colours of text and backgrounds (Notion's), kept readable on the page.
pub fn text_tone(t: &Tokens, n: u8) -> gpui_kit::Hsla {
    const HEX: [u32; 9] = [
        0x9b9b9b, 0xba856f, 0xc77d48, 0xca9849, 0x529e72, 0x5e87c9, 0x9d68d3, 0xd15796, 0xdf5452,
    ];
    let c = gpui_kit::rgb(HEX[(n.max(1) as usize - 1).min(8)]);
    crate::theme::fit_contrast(c, t.bg.into(), 4.5).into()
}

pub fn back_tone(t: &Tokens, n: u8) -> gpui_kit::Hsla {
    text_tone(t, n).opacity(0.22)
}

/// How a run of text is drawn, in the box and out of it.
pub fn highlight(r: &cleis_core::inline::Run, t: &Tokens) -> HighlightStyle {
    let mut h = HighlightStyle::default();
    if r.style.bold {
        h.font_weight = Some(W_STRONG);
    }
    if r.style.italic {
        h.font_style = Some(FontStyle::Italic);
    }
    if r.style.strike {
        h.strikethrough = Some(StrikethroughStyle {
            thickness: px(1.),
            color: None,
        });
    }
    if r.style.underline {
        h.underline = Some(gpui_kit::UnderlineStyle {
            thickness: px(1.),
            color: None,
            wavy: false,
        });
    }
    if r.style.code {
        h.background_color = Some(t.surface_active);
        h.color = Some(t.warning_text);
    }
    if r.style.color > 0 {
        h.color = Some(text_tone(t, r.style.color));
    }
    if r.style.bg > 0 {
        h.background_color = Some(back_tone(t, r.style.bg));
    }
    match r.link.as_deref() {
        // A mention: its name in the accent, without the line of a web address (D-155).
        Some(l) if l.starts_with("cleis:") => {
            h.color = Some(t.accent_text);
            h.font_weight = Some(W_MEDIUM);
        }
        Some(_) => {
            h.color = Some(t.accent_text);
            h.underline = Some(gpui_kit::UnderlineStyle {
                thickness: px(1.),
                color: None,
                wavy: false,
            });
        }
        None => {}
    }
    h
}

/// The styles of the text in the box.
pub fn decorations(
    rich: &cleis_core::inline::Rich,
    t: &Tokens,
) -> Vec<gpui_kit::component::input::TextDecoration> {
    rich.runs()
        .iter()
        .filter(|r| r.style != Default::default() || r.link.is_some())
        .map(|r| gpui_kit::component::input::TextDecoration::new(r.range.clone(), highlight(r, t)))
        .collect()
}

/// `b` and what it holds under new ids (a copy beside the original).
fn fresh(b: &mut Block) {
    b.id = cleis_core::library::new_id();
    for c in &mut b.children {
        fresh(c);
    }
    for t in &mut b.tabs {
        t.id = cleis_core::library::new_id();
        for c in &mut t.children {
            fresh(c);
        }
    }
}

/// The files a block shows, in it or below it (`page:<id>` of a File block).
fn file_targets(b: &Block, out: &mut Vec<PageId>) {
    if b.kind == BlockKind::File
        && let Some(Target::Page(id)) = b.target.as_deref().and_then(Target::parse)
    {
        out.push(id);
    }
    for c in &b.children {
        file_targets(c, out);
    }
    for t in &b.tabs {
        for c in &t.children {
            file_targets(c, out);
        }
    }
}

/// Inner side margin of the smallest text box (`Size::XSmall`).
const EDIT_INSET: f32 = 4.;

/// What a multi-line box leaves free at the right of its lines (gpui-base's `RIGHT_MARGIN`).
const WRAP_MARGIN: f32 = 10.;

/// A block's text: the box when typed in, the text with its marks otherwise.
#[allow(clippy::too_many_arguments)]
pub(crate) fn text_view(
    s: &Session,
    page: PageId,
    b: &Block,
    editing: bool,
    size: f32,
    weight: FontWeight,
    color: Option<gpui_kit::Hsla>,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> AnyElement {
    let line = (size * 1.5_f32)
        .round()
        .max(if size < 14. { 20. } else { LINE });
    if editing && let Some(e) = &s.library.editing {
        return div()
            .id("blk-editing")
            .w_full()
            .text_size(px(size))
            .line_height(px(line))
            .font_weight(weight)
            .when_some(color, |d, c| d.text_color(c))
            .capture_action(cx.listener(|this, _: &Backspace, window, cx| {
                if !this.box_focused(window, cx) {
                    return;
                }
                if this.block_backspace(window, cx) {
                    cx.stop_propagation();
                }
            }))
            .capture_action(cx.listener(|this, _: &MoveUp, window, cx| {
                if !this.box_focused(window, cx) {
                    return;
                }
                if this.block_arrow(false, window, cx) {
                    cx.stop_propagation();
                }
            }))
            .capture_action(cx.listener(|this, _: &MoveDown, window, cx| {
                if !this.box_focused(window, cx) {
                    return;
                }
                if this.block_arrow(true, window, cx) {
                    cx.stop_propagation();
                }
            }))
            .capture_action(cx.listener(|this, _: &Indent, window, cx| {
                if !this.box_focused(window, cx) {
                    return;
                }
                cx.stop_propagation();
                this.block_indent(false, window, cx);
            }))
            .capture_action(cx.listener(|this, a: &Enter, window, cx| {
                if a.shift && this.box_focused(window, cx) && this.toggle_beside(window, cx) {
                    cx.stop_propagation();
                }
            }))
            .capture_action(cx.listener(|this, _: &IndentInline, window, cx| {
                if !this.box_focused(window, cx) {
                    return;
                }
                cx.stop_propagation();
                this.block_indent(false, window, cx);
            }))
            .capture_action(cx.listener(|this, _: &Outdent, window, cx| {
                if !this.box_focused(window, cx) {
                    return;
                }
                cx.stop_propagation();
                this.block_indent(true, window, cx);
            }))
            .capture_action(cx.listener(|this, _: &OutdentInline, window, cx| {
                if !this.box_focused(window, cx) {
                    return;
                }
                cx.stop_propagation();
                this.block_indent(true, window, cx);
            }))
            .capture_action(cx.listener(|this, _: &Escape, window, cx| {
                cx.stop_propagation();
                if !this.box_focused(window, cx) {
                    // In the bar's link box: the bar's list closes, the text takes the keys.
                    if let Some(s) = this.session() {
                        s.library.text_menu = None;
                        s.library.link_input = None;
                    }
                    if let Some((_, _, input)) = this.editing_of() {
                        input.update(cx, |i, cx| i.focus(window, cx));
                    }
                    cx.notify();
                    return;
                }
                this.block_escape(window, cx);
            }))
            .capture_action(cx.listener(|this, _: &SelectAll, window, cx| {
                if !this.box_focused(window, cx) {
                    return;
                }
                // Ctrl+A once: the block's text; again (or in an empty block): every block.
                if this.select_all_blocks_if_whole(window, cx) {
                    cx.stop_propagation();
                }
            }))
            .capture_action(cx.listener(|this, _: &Undo, window, cx| {
                if !this.box_focused(window, cx) {
                    return;
                }
                cx.stop_propagation();
                this.block_undo(false, window, cx);
            }))
            .capture_action(cx.listener(|this, _: &Redo, window, cx| {
                if !this.box_focused(window, cx) {
                    return;
                }
                cx.stop_propagation();
                this.block_undo(true, window, cx);
            }))
            .on_key_down(
                cx.listener(|this, ev: &gpui_kit::KeyDownEvent, window, cx| {
                    if this.box_focused(window, cx)
                        && this.block_shortcut(&ev.keystroke, window, cx)
                    {
                        cx.stop_propagation();
                    }
                }),
            )
            // A click in the box stays there (the page behind ends the typing).
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            // Right-click: the block's menu (the box keeps its selection for the bar).
            .capture_any_mouse_down({
                let bid = b.id.clone();
                cx.listener(move |this, ev: &gpui_kit::MouseDownEvent, window, cx| {
                    if ev.button == MouseButton::Right {
                        cx.stop_propagation();
                        this.open_block_menu(page, &bid, ev.position, window, cx);
                    }
                })
            })
            .children(text_bar(s, t, cx))
            // The smallest box keeps 4 px each side inside its editor and none above:
            // pulled out by as much, its text sits exactly where the shown text was. The box
            // also wraps its lines 10 px before its right edge (gpui-component's margin):
            // widened by as much on the right, a long text wraps where it did shown
            // (13/12/2026, user's request: it wrapped sooner once clicked).
            .child(
                div()
                    .ml(px(-EDIT_INSET))
                    .mr(px(-(EDIT_INSET + WRAP_MARGIN)))
                    .child(
                        gpui_kit::component::Sizable::xsmall(Textarea::new(&e.input))
                            .on_paste({
                                let app = cx.entity().downgrade();
                                move |item, window, cx| {
                                    app.update(cx, |this, cx| this.paste_in_block(item, window, cx))
                                        .unwrap_or(false)
                                }
                            })
                            .appearance(false)
                            .text_size(px(size))
                            .line_height(px(line))
                            .font_weight(weight)
                            .p_0(),
                    ),
            )
            .test_support()
            .into_any_element();
    }
    let parsed = cleis_core::inline::parse(&b.text);
    let id = b.id.clone();
    if parsed.text.is_empty() {
        let placeholder = match b.kind {
            BlockKind::H1 => tr("Heading 1"),
            BlockKind::H2 => tr("Heading 2"),
            BlockKind::H3 => tr("Heading 3"),
            BlockKind::Task => tr("To-do"),
            BlockKind::Bullet | BlockKind::Number => tr("List"),
            BlockKind::Toggle => tr("Toggle"),
            _ => "",
        };
        return div()
            .id(SharedString::from(format!("blk-text-{id}")))
            .w_full()
            .min_h(px(line))
            .text_size(px(size))
            .line_height(px(line))
            .font_weight(weight)
            .text_color(t.text_faint)
            .cursor_text()
            .child(placeholder)
            .on_click(cx.listener(move |this, _, window, cx| {
                this.edit_block(page, &id, Some(0), window, cx)
            }))
            .test_support()
            .into_any_element();
    }
    let hl: Vec<(std::ops::Range<usize>, HighlightStyle)> = parsed
        .runs
        .iter()
        .filter(|r| r.style != Default::default() || r.link.is_some())
        .map(|r| (r.range.clone(), highlight(r, t)))
        .collect();
    let styled = StyledText::new(parsed.text.clone()).with_highlights(hl);
    let layout = styled.layout().clone();
    let links: Vec<(std::ops::Range<usize>, String)> = parsed
        .runs
        .iter()
        .filter_map(|r| r.link.clone().map(|l| (r.range.clone(), l)))
        .collect();
    // Links: the hand over them, their address in a tooltip (D-155); a mention, its card
    // (D-156); opened on a click below.
    let ranges: Vec<std::ops::Range<usize>> = links.iter().map(|(r, _)| r.clone()).collect();
    let tips: Vec<(std::ops::Range<usize>, String, Option<MentionCard>)> = links
        .iter()
        .map(|(r, url)| {
            let card = url
                .strip_prefix("cleis:")
                .and_then(Target::parse)
                .and_then(|tg| mention_card(s, tg));
            (r.clone(), url.clone(), card)
        })
        .collect();
    // Mockup 64i: a web link's card on hover, read the first time it is hovered.
    let seen: Vec<Option<super::web_card::Seen>> = links
        .iter()
        .map(|(_, url)| s.library.web.get(url).cloned())
        .collect();
    let app = cx.entity().downgrade();
    let text_el =
        gpui_kit::InteractiveText::new(SharedString::from(format!("blk-rt-{id}")), styled)
            .on_click(ranges, |_, _, _| {})
            .tooltip(move |ix, window, cx| {
                tips.iter()
                    .find(|(r, _, _)| r.contains(&ix))
                    .map(|(_, url, card)| match card {
                        Some(c) => {
                            let c = c.clone();
                            cx.new(|_| c).into()
                        }
                        None if url.starts_with("https://") || url.starts_with("http://") => {
                            let at = tips.iter().position(|(_, u, _)| u == url).unwrap_or(0);
                            let seen = seen.get(at).cloned().flatten();
                            if seen.is_none() {
                                let u = url.clone();
                                let app = app.clone();
                                cx.defer(move |cx| {
                                    app.update(cx, |a, cx| a.read_web_card(u, cx)).ok();
                                });
                            }
                            let url = url.clone();
                            cx.new(|_| super::web_card::CardView { url, seen }).into()
                        }
                        None => {
                            let tip: String = if url.starts_with("cleis:") {
                                tr("Removed").into()
                            } else {
                                url.clone()
                            };
                            gpui_kit::component::tooltip::Tooltip::new(tip).build(window, cx)
                        }
                    })
            });
    div()
        .id(SharedString::from(format!("blk-text-{id}")))
        .w_full()
        .min_h(px(line))
        .text_size(px(size))
        .line_height(px(line))
        .font_weight(weight)
        .when_some(color, |d, c| d.text_color(c))
        .cursor_text()
        .child(text_el)
        .on_mouse_down(MouseButton::Right, {
            let id = id.clone();
            cx.listener(move |this, ev: &gpui_kit::MouseDownEvent, window, cx| {
                cx.stop_propagation();
                this.open_block_menu(page, &id, ev.position, window, cx);
            })
        })
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, ev: &gpui_kit::MouseDownEvent, window, cx| {
                let shown = layout.index_for_position(ev.position).unwrap_or_else(|i| i);
                if let Some((_, url)) = links
                    .iter()
                    .find(|(r, _)| r.start <= shown && shown < r.end)
                {
                    cx.stop_propagation();
                    match url.strip_prefix("cleis:").and_then(Target::parse) {
                        Some(tg) => this.follow(tg, window, cx),
                        None => cx.open_url(url),
                    }
                    return;
                }
                cx.stop_propagation();
                this.edit_block(page, &id, Some(shown), window, cx);
            }),
        )
        .test_support()
        .into_any_element()
}

fn tabs_block(
    s: &Session,
    page: PageId,
    space: cleis_core::SpaceId,
    b: &Block,
    depth: usize,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> Div {
    let shown = s
        .library
        .tabs
        .get(&b.id)
        .filter(|x| b.tabs.iter().any(|tab| &tab.id == *x))
        .cloned()
        .or_else(|| b.tabs.first().map(|x| x.id.clone()));
    let mut strip = div()
        .flex()
        .items_center()
        .gap(px(2.))
        .border_b_1()
        .border_color(t.line);
    for tab in &b.tabs {
        let on = shown.as_deref() == Some(tab.id.as_str());
        let tid = tab.id.clone();
        let bid = b.id.clone();
        let renaming = s
            .library
            .tab_rename
            .as_ref()
            .filter(|(p, x, _, _)| *p == page && *x == tab.id)
            .map(|(_, _, i, _)| i.clone());
        strip = strip.child(match renaming {
            Some(input) => div()
                .w(px(140.))
                .child(gpui_kit::component::input::Input::new(&input).id("tab-rename"))
                .into_any_element(),
            None => div()
                .id(SharedString::from(format!("blk-tab-{}", tab.id)))
                .h(px(32.))
                .px(px(12.))
                .flex()
                .items_center()
                .cursor_pointer()
                .border_b_2()
                .border_color(if on {
                    t.accent_text
                } else {
                    gpui_kit::transparent_black()
                })
                .text_color(if on { t.text } else { t.text_muted })
                .font_weight(if on { W_STRONG } else { W_MEDIUM })
                .hover(|d| d.text_color(t.text))
                .child(if tab.title.is_empty() {
                    tr("Untitled").to_owned()
                } else {
                    tab.title.clone()
                })
                .on_click(
                    cx.listener(move |this, ev: &gpui_kit::ClickEvent, window, cx| {
                        if ev.click_count() >= 2 {
                            this.start_tab_rename(page, &tid, window, cx);
                        } else {
                            this.select_tab(&bid, &tid, cx);
                        }
                    }),
                )
                .test_support()
                .into_any_element(),
        });
    }
    let bid = b.id.clone();
    strip = strip.child(
        div()
            .id(SharedString::from(format!("blk-tab-add-{}", b.id)))
            .size(px(24.))
            .rounded(RADIUS_SM)
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .hover(|d| d.bg(t.surface_hover))
            .child(icon("plus", 12., t.text_muted))
            .on_click(cx.listener(move |this, _, _, cx| this.add_tab(page, &bid, cx)))
            .test_support(),
    );
    let body = shown
        .and_then(|sid| b.tabs.iter().find(|x| x.id == sid))
        .map(|tab| {
            let tid = tab.id.clone();
            if tab.children.is_empty() {
                div().child(
                    div()
                        .id(SharedString::from(format!("blk-tab-empty-{}", tab.id)))
                        .h(px(LINE + 8.))
                        .flex()
                        .items_center()
                        .text_color(t.text_faint)
                        .cursor_text()
                        .child(tr("Empty tab: click to write"))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.add_block_in(page, Place::InTab(tid.clone()), window, cx)
                        }))
                        .test_support(),
                )
            } else {
                list(s, page, space, &tab.children, depth + 1, t, cx)
            }
        })
        .unwrap_or_else(div);
    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(8.))
        .py(px(4.))
        .child(strip)
        .child(body)
}

fn link_block(
    s: &Session,
    page: PageId,
    b: &Block,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> AnyElement {
    let target = b.target.as_deref().and_then(Target::parse);
    let (label, icon_name): (String, &str) = match target {
        Some(Target::Page(p)) => (title_of(&s.library, p), "file"),
        Some(Target::Task(k)) => (
            s.agenda
                .tasks
                .iter()
                .find(|x| x.id == k)
                .map(|x| x.title.clone())
                .unwrap_or_else(|| tr("Task removed").into()),
            "checkbox",
        ),
        Some(Target::Event(e)) => (
            s.agenda
                .events
                .iter()
                .find(|x| x.id == e)
                .map(|x| x.title.clone())
                .unwrap_or_else(|| tr("Event removed").into()),
            "calendar",
        ),
        Some(Target::Contact(c)) => (
            s.contacts
                .iter()
                .find(|x| x.id == c)
                .map(|x| x.display_name())
                .unwrap_or_else(|| tr("Contact removed").into()),
            "user",
        ),
        Some(Target::Entry(e)) => (
            s.entries
                .iter()
                .find(|x| x.id == e)
                .map(|x| x.name.clone())
                .unwrap_or_else(|| tr("Item removed").into()),
            "key",
        ),
        None => (tr("Choose what to link…").into(), "chain"),
    };
    let bid = b.id.clone();
    div()
        .id(SharedString::from(format!("blk-link-{}", b.id)))
        .h(px(LINE + 4.))
        .px(px(6.))
        .flex()
        .items_center()
        .gap(px(6.))
        .rounded(RADIUS_SM)
        .cursor_pointer()
        .hover(|d| d.bg(t.surface_hover))
        .child(match target {
            Some(Target::Page(p)) => s
                .library
                .nodes
                .get(&p)
                .map(|n| super::library::meta_icon(t, &n.meta, 15.))
                .unwrap_or_else(|| icon("file", 15., t.text_muted).into_any_element()),
            _ => icon(icon_name, 15., t.text_muted).into_any_element(),
        })
        .child(div().text_color(t.accent_text).underline().child(label))
        .on_click(cx.listener(move |this, _, window, cx| match target {
            Some(tg) => this.follow(tg, window, cx),
            None => {
                if let Some(s) = this.session() {
                    s.library.slash = Some(Slash {
                        page,
                        block: bid.clone(),
                        mode: SlashMode::Link,
                        sel: 0,
                        plus: false,
                        from: 0,
                    });
                }
                this.edit_block(page, &bid, None, window, cx);
            }
        }))
        .test_support()
        .into_any_element()
}

/// Tasks of the calendar not yet tied to this page, found by their words: one picked is tied
/// to it (D-154).
pub(super) fn task_pick(
    s: &Session,
    page: PageId,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> Option<AnyElement> {
    let (p, input, _) = s.library.task_pick.as_ref()?;
    if *p != page {
        return None;
    }
    let q = cleis_core::text::fold(input.read(cx).value().trim());
    let mut found: Vec<&cleis_core::Task> = s
        .agenda
        .tasks
        .iter()
        .filter(|k| k.page != Some(page) && k.done.is_none())
        .filter(|k| q.is_empty() || cleis_core::text::fold(&k.title).contains(&q))
        .collect();
    found.sort_by_key(|k| (k.day.unwrap_or(i64::MAX), k.title.clone()));
    let mut m = menu_box(t)
        .relative()
        .w(px(420.))
        .max_h(px(320.))
        .id("lib-task-pick")
        .overflow_y_scroll()
        .child(search_box(input, "lib-task-pick-search", t, cx));
    if found.is_empty() {
        m = m.child(
            div()
                .px(px(8.))
                .py(px(6.))
                .text_color(t.text_faint)
                .child(tr("No task of the calendar found")),
        );
    }
    for k in found.into_iter().take(40) {
        let kid = k.id;
        let when = k.day.map(super::agenda::short_date).unwrap_or_default();
        m = m.child(
            div()
                .id(SharedString::from(format!("lib-task-pick-{kid}")))
                .h(px(30.))
                .px(px(8.))
                .flex()
                .items_center()
                .gap(px(8.))
                .rounded(RADIUS_SM)
                .cursor_pointer()
                .hover(|d| d.bg(t.surface_hover))
                .child(icon("checkbox", 13., t.text_muted))
                .child(div().flex_1().min_w_0().truncate().child(k.title.clone()))
                .child(
                    div()
                        .text_size(TEXT_SM)
                        .text_color(t.text_muted)
                        .child(when),
                )
                .on_click(cx.listener(move |this, _, _, cx| this.tie_task(page, kid, cx)))
                .test_support(),
        );
    }
    Some(
        div()
            .pt(px(4.))
            .child(m.on_mouse_down_out(cx.listener(|this, _, _, cx| {
                if let Some(s) = this.session() {
                    s.library.task_pick = None;
                }
                cx.notify();
            })))
            .into_any_element(),
    )
}

/// The pages under this one (a project's notes).
fn pages_block(
    s: &Session,
    page: PageId,
    space: cleis_core::SpaceId,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> Div {
    let ui: &LibraryUi = &s.library;
    let kids = super::library::children(ui, space, Some(page));
    let mut rows = div().flex().flex_col();
    for k in kids {
        let Some(n) = ui.nodes.get(&k) else { continue };
        rows = rows.child(
            div()
                .id(SharedString::from(format!("lib-sub-{k}")))
                .h(px(34.))
                .flex()
                .items_center()
                .gap(px(8.))
                .rounded(RADIUS_SM)
                .cursor_pointer()
                .hover(|d| d.bg(t.surface_hover))
                .child(super::library::meta_icon(t, &n.meta, 15.))
                .child(div().font_weight(W_MEDIUM).child(title_of(ui, k)))
                .child(
                    div()
                        .text_size(TEXT_SM)
                        .text_color(t.text_faint)
                        .child(super::library::ago(n.meta.updated)),
                )
                .on_click(cx.listener(move |this, _, window, cx| this.open_page(k, window, cx)))
                .test_support(),
        );
    }
    div()
        .w_full()
        .flex()
        .flex_col()
        .pt(px(16.))
        .child(
            div()
                .h(px(32.))
                .flex()
                .items_center()
                .child(
                    div()
                        .flex_1()
                        .text_size(px(17.))
                        .font_weight(W_STRONG)
                        .child(tr("Notes")),
                )
                .child(
                    icon_button(
                        SharedString::from(format!("lib-sub-add-{page}")),
                        t,
                        "plus",
                        true,
                    )
                    .tooltip(|window, cx| {
                        gpui_kit::component::tooltip::Tooltip::new(tr("New page")).build(window, cx)
                    })
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.open_new_page(
                            space,
                            Some(page),
                            cleis_core::templates::Template::MeetingNotes,
                            window,
                            cx,
                        )
                    }))
                    .test_support(),
                ),
        )
        .child(rows)
}

/// The "/" menu, under the block typed in.
fn slash_menu(s: &Session, sl: &Slash, t: &Tokens, cx: &mut Context<CleisApp>) -> impl IntoElement {
    let query = s
        .library
        .editing
        .as_ref()
        .map(|e| e.input.read(cx).value().to_string())
        .unwrap_or_default();
    let q = query.strip_prefix('/').unwrap_or(&query).to_owned();
    let mut m = menu_box(t)
        .w(px(320.))
        .max_h(px(360.))
        .id("lib-slash")
        .track_scroll(&s.library.slash_scroll)
        .overflow_y_scroll();
    // The line chosen with the arrows is kept in sight (its index among the menu's children).
    let mut chosen_child: Option<usize> = None;
    let mut children = 0usize;
    match sl.mode {
        SlashMode::Kinds => {
            let kinds = slash_kinds(&q);
            let sel = sl.sel.min(kinds.len().saturating_sub(1));
            if kinds.is_empty() {
                m = m.child(
                    div()
                        .px(px(8.))
                        .py(px(6.))
                        .text_color(t.text_faint)
                        .child(tr("No block of that name")),
                );
            }
            let mut group = "";
            for (i, (k, name, ico)) in kinds.into_iter().enumerate() {
                let g = match k {
                    Pick::Table
                    | Pick::ProjectTable
                    | Pick::SocialPlanning
                    | Pick::Kind(
                        BlockKind::Grid
                        | BlockKind::TableView
                        | BlockKind::Tasks
                        | BlockKind::Pages,
                    ) => tr("Tables and views"),
                    Pick::Kind(BlockKind::Link | BlockKind::Bookmark) => tr("Links"),
                    Pick::Kind(BlockKind::File) | Pick::MediaFolder => tr("Files"),
                    _ => tr("Text"),
                };
                if g != group {
                    group = g;
                    children += 1;
                    m = m.child(
                        div()
                            .px(px(8.))
                            .pt(px(6.))
                            .pb(px(2.))
                            .text_size(TEXT_XS)
                            .font_weight(W_STRONG)
                            .text_color(t.text_muted)
                            .child(g),
                    );
                }
                let page = sl.page;
                let block = sl.block.clone();
                if i == sel {
                    chosen_child = Some(children);
                }
                children += 1;
                m = m.child(
                    menu_item(format!("slash-{}", k.key()), t, Some(ico), name, false)
                        .when(i == sel, |d| d.bg(t.surface_hover))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.choose_pick(page, &block, k, window, cx)
                        }))
                        .test_support(),
                );
            }
        }
        SlashMode::Link => {
            for (i, (tg, name, ico)) in link_targets(s, &query).into_iter().enumerate() {
                let page = sl.page;
                let block = sl.block.clone();
                if i == sl.sel {
                    chosen_child = Some(i);
                }
                m = m.child(
                    menu_item(format!("slash-link-{i}"), t, Some(ico), name, false)
                        .when(i == sl.sel, |d| d.bg(t.surface_hover))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.choose_link(page, &block, tg, window, cx)
                        }))
                        .test_support(),
                );
            }
        }
        SlashMode::Mention => {
            let found = mention_list(s, sl, &query);
            if found.is_empty() {
                m = m.child(
                    div()
                        .px(px(8.))
                        .py(px(6.))
                        .text_color(t.text_faint)
                        .child(tr("Nothing of that name")),
                );
            }
            let mut group = "";
            for (i, x) in found.into_iter().enumerate() {
                if x.group != group {
                    group = x.group;
                    children += 1;
                    m = m.child(
                        div()
                            .px(px(8.))
                            .pt(px(6.))
                            .pb(px(2.))
                            .text_size(TEXT_XS)
                            .font_weight(W_STRONG)
                            .text_color(t.text_muted)
                            .child(tr(x.group)),
                    );
                }
                if i == sl.sel {
                    chosen_child = Some(children);
                }
                children += 1;
                let (tg, label) = (x.target, x.label.clone());
                m = m.child(
                    menu_item(format!("mention-{i}"), t, Some(x.icon), x.label, false)
                        .when(!x.sub.is_empty(), |d| {
                            d.child(
                                div()
                                    .ml_auto()
                                    .pl(px(8.))
                                    .text_size(TEXT_XS)
                                    .text_color(t.text_faint)
                                    .truncate()
                                    .child(x.sub),
                            )
                        })
                        .when(i == sl.sel, |d| d.bg(t.surface_hover))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.choose_mention(tg, &label, window, cx)
                        }))
                        .test_support(),
                );
            }
        }
        SlashMode::Bookmark => {
            let page = sl.page;
            let block = sl.block.clone();
            match super::lib_blocks::bookmark_hint(&query) {
                Some(url) => {
                    let typed = query.clone();
                    chosen_child = Some(0);
                    m = m.child(
                        menu_item("slash-bookmark", t, Some("globe"), url, false)
                            .bg(t.surface_hover)
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.choose_bookmark(page, &block, &typed, window, cx)
                            }))
                            .test_support(),
                    );
                }
                None => {
                    m = m.child(
                        div()
                            .px(px(8.))
                            .py(px(6.))
                            .text_color(t.text_faint)
                            .child(tr("Paste or type a web address")),
                    )
                }
            }
        }
        SlashMode::Synced => {
            let page = sl.page;
            let block = sl.block.clone();
            if sl.sel == 0 {
                chosen_child = Some(0);
            }
            m = m.child(
                menu_item(
                    "slash-synced-new",
                    t,
                    Some("plus"),
                    tr("New synced block").to_owned(),
                    false,
                )
                .when(sl.sel == 0, |d| d.bg(t.surface_hover))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.choose_synced(page, &block, None, window, cx)
                }))
                .test_support(),
            );
            let found = super::lib_blocks::synced_originals(s, &query);
            if !found.is_empty() {
                m = m.child(
                    div()
                        .px(px(8.))
                        .pt(px(6.))
                        .pb(px(2.))
                        .text_size(TEXT_XS)
                        .font_weight(W_STRONG)
                        .text_color(t.text_muted)
                        .child(tr("Synced blocks of the Library")),
                );
            }
            for (i, (src, id, title, first)) in found.into_iter().enumerate() {
                let block = sl.block.clone();
                if i + 1 == sl.sel {
                    chosen_child = Some(i + 2);
                }
                m = m.child(
                    menu_item(
                        format!("slash-synced-{i}"),
                        t,
                        Some("refresh"),
                        if first.is_empty() {
                            tr("Empty").to_owned()
                        } else {
                            first
                        },
                        false,
                    )
                    .child(
                        div()
                            .ml_auto()
                            .pl(px(8.))
                            .text_size(TEXT_XS)
                            .text_color(t.text_faint)
                            .truncate()
                            .child(title),
                    )
                    .when(i + 1 == sl.sel, |d| d.bg(t.surface_hover))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.choose_synced(page, &block, Some((src, id.clone())), window, cx)
                    }))
                    .test_support(),
                );
            }
        }
        SlashMode::Table => {
            let found = table_targets(s, &query);
            if found.is_empty() {
                m = m.child(
                    div()
                        .px(px(8.))
                        .py(px(6.))
                        .text_color(t.text_faint)
                        .child(tr("No table yet: make one from New page › Project Table")),
                );
            }
            for (i, (tb, name)) in found.into_iter().enumerate() {
                let page = sl.page;
                let block = sl.block.clone();
                m = m.child(
                    menu_item(format!("slash-table-{i}"), t, Some("table"), name, false)
                        .when(i == sl.sel, |d| d.bg(t.surface_hover))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.choose_table(page, &block, tb, window, cx)
                        }))
                        .test_support(),
                );
            }
        }
    }
    if let Some(c) = chosen_child
        && s.library.slash_scrolled.get() != Some(c)
    {
        s.library.slash_scrolled.set(Some(c));
        s.library.slash_scroll.scroll_to_item(c);
    }
    // A click anywhere else closes it (D-154).
    m.on_mouse_down_out(cx.listener(|this, _, window, cx| {
        if this.close_slash(window, cx) {
            cx.notify();
        }
    }))
    .test_support()
}

/// An address as typed, made whole ("example.com" → "https://example.com"); none when empty.
pub fn link_address(typed: &str) -> Option<String> {
    let url = typed.trim();
    if url.is_empty() {
        return None;
    }
    let whole = url.contains("://")
        || url.starts_with("mailto:")
        || url.starts_with("tel:")
        || url.starts_with("cleis:");
    Some(if whole {
        url.to_owned()
    } else if url.contains('@') && !url.contains('/') {
        format!("mailto:{url}")
    } else {
        format!("https://{url}")
    })
}

/// Text pasted that is only an address: it links the selection rather than replacing it.
pub fn pasted_address(text: &str) -> Option<String> {
    let t = text.trim();
    if t.is_empty() || t.contains(char::is_whitespace) {
        return None;
    }
    let looks = t.starts_with("http://")
        || t.starts_with("https://")
        || t.starts_with("mailto:")
        || t.starts_with("www.");
    looks.then(|| link_address(t)).flatten()
}

/// How many lines the "/" menu shows now.
fn slash_count(s: &Session, sl: &Slash, query: &str) -> usize {
    match sl.mode {
        SlashMode::Kinds => slash_kinds(query.strip_prefix('/').unwrap_or(query)).len(),
        SlashMode::Link => link_targets(s, query).len(),
        SlashMode::Table => table_targets(s, query).len(),
        SlashMode::Mention => mention_list(s, sl, query).len(),
        SlashMode::Bookmark => 1,
        SlashMode::Synced => 1 + super::lib_blocks::synced_originals(s, query).len(),
    }
}

/// The box adding a task to a page needs the window.
pub fn ensure_inputs(_app: &mut CleisApp, _window: &mut Window, _cx: &mut Context<CleisApp>) {}

/// Markdown shortcuts typed at the start of a block.
fn shortcut_kind(text: &str) -> Option<(BlockKind, usize)> {
    const SHORT: &[(&str, BlockKind)] = &[
        ("### ", BlockKind::H3),
        ("## ", BlockKind::H2),
        ("# ", BlockKind::H1),
        ("- ", BlockKind::Bullet),
        ("* ", BlockKind::Bullet),
        ("1. ", BlockKind::Number),
        ("[] ", BlockKind::Task),
        ("[ ] ", BlockKind::Task),
        ("> ", BlockKind::Toggle),
        ("\" ", BlockKind::Quote),
        ("```", BlockKind::Code),
        ("---", BlockKind::Divider),
    ];
    SHORT
        .iter()
        .find(|(p, _)| text.starts_with(p))
        .map(|(p, k)| (*k, p.len()))
}

impl CleisApp {
    /// Starts typing in a block, the cursor at `at` (bytes of its shown text; `None`: at the
    /// end). The box holds the text as shown, its styles beside it (D-153).
    pub fn edit_block(
        &mut self,
        page: PageId,
        block: &str,
        at: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(s) = self.session() {
            s.library.tree_aimed = false;
        }
        let elsewhere = self
            .session()
            .and_then(|s| s.library.slash.as_ref())
            .is_some_and(|sl| sl.page != page || sl.block != block);
        if elsewhere {
            self.close_slash(window, cx);
        }
        let Some(s) = self.session() else { return };
        let Some(b) = s.library.nodes.get(&page).and_then(|n| n.doc.block(block)) else {
            return;
        };
        s.library.blocks_selected.clear();
        if let Some(e) = s
            .library
            .editing
            .as_ref()
            .filter(|e| e.page == page && e.block == block)
        {
            let input = e.input.clone();
            let len = e.rich.len();
            let at = at.unwrap_or(len).min(len);
            input.update(cx, |i, cx| {
                i.set_selected_range(at..at, cx);
                i.focus(window, cx);
            });
            return;
        }
        // Another block typed in: its typing is a step of its own for Ctrl+Z (13/12/2026).
        if let Some(u) = s.library.undo.get_mut(&page) {
            u.cut();
        }
        s.library.slash = s
            .library
            .slash
            .take()
            .filter(|sl| sl.page == page && sl.block == block);
        let code = b.kind == BlockKind::Code;
        let placeholder = match b.kind {
            BlockKind::Text => tr("Type / for blocks"),
            BlockKind::H1 => tr("Heading 1"),
            BlockKind::H2 => tr("Heading 2"),
            BlockKind::H3 => tr("Heading 3"),
            BlockKind::Task => tr("To-do"),
            BlockKind::Toggle => tr("Toggle"),
            BlockKind::Bullet | BlockKind::Number => tr("List"),
            _ => "",
        };
        // Code is written as it is: no marks read in it.
        let rich = if code {
            cleis_core::inline::Rich::plain(&b.text)
        } else {
            cleis_core::inline::Rich::from_source(&b.text)
        };
        let text = rich.text();
        let t = crate::theme::tokens(cx).clone();
        let input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(1, 4000)
                .submit_on_enter(!code)
                .placeholder(placeholder)
        });
        let at = at.unwrap_or(text.len()).min(text.len());
        let decos = decorations(&rich, &t);
        input.update(cx, |i, cx| {
            i.set_value(text, window, cx);
            i.set_decorations(decos, cx);
            i.set_selected_range(at..at, cx);
            i.focus(window, cx);
        });
        let bid = block.to_owned();
        let sub = cx.subscribe_in(
            &input,
            window,
            move |this, input, ev: &InputEvent, window, cx| match ev {
                InputEvent::Change => {
                    let (v, cur) = {
                        let st = input.read(cx);
                        (st.value().to_string(), st.cursor())
                    };
                    this.box_changed(page, &bid, v, cur, code, window, cx);
                }
                // 13/12/2026 (user's report): Enter in code is a new line of the code, never
                // a new block (↓ on the last line leaves it).
                InputEvent::PressEnter { secondary, .. } if !*secondary && !code => {
                    this.block_enter(window, cx);
                }
                _ => {}
            },
        );
        // The bar over a selection follows it.
        let watch = cx.observe(&input, |this, input, cx| {
            let r = input.read(cx).selected_range();
            if let Some(e) = this.session().and_then(|s| s.library.editing.as_mut())
                && e.input == input
                && e.sel != r
            {
                let shown = !e.sel.is_empty() || !r.is_empty();
                e.sel = r;
                if shown {
                    cx.notify();
                }
            }
        });
        if let Some(s) = self.session() {
            s.library.editing = Some(Editing {
                page,
                block: block.to_owned(),
                input,
                rich,
                pending: None,
                sel: at..at,
                _subs: vec![sub, watch],
            });
            s.library.table.cell = None;
            s.library.text_menu = None;
        }
        cx.notify();
    }

    /// The box changed: its styles follow, Markdown typed becomes style, the block keeps it.
    #[allow(clippy::too_many_arguments)]
    fn box_changed(
        &mut self,
        page: PageId,
        block: &str,
        value: String,
        cursor: usize,
        code: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let t = crate::theme::tokens(cx).clone();
        let Some(e) = self
            .session()
            .and_then(|s| s.library.editing.as_mut())
            .filter(|e| e.page == page && e.block == block)
        else {
            return;
        };
        let pending = e.pending.take();
        e.rich.follow(&value, cursor, pending);
        let mut now = value;
        if !code && let Some(c) = e.rich.shortcut(cursor) {
            now = e.rich.text();
            let input = e.input.clone();
            let n = now.clone();
            input.update(cx, |i, cx| {
                i.set_value(n, window, cx);
                i.set_selected_range(c..c, cx);
            });
        }
        let rich = e.rich.clone();
        let decos = decorations(&rich, &t);
        e.input.update(cx, |i, cx| i.set_decorations(decos, cx));
        let src = if code { now.clone() } else { rich.to_source() };
        let cur = e.input.read(cx).cursor();
        self.block_typed(page, block, now.clone(), src, window, cx);
        if !code {
            self.mention_follow(page, block, &now, cur, cx);
        }
    }

    /// "@" typed at the start of a word opens the menu of mentions; what follows filters it,
    /// a line, a cursor moved before it or too many words close it (D-155).
    fn mention_follow(
        &mut self,
        page: PageId,
        block: &str,
        text: &str,
        cursor: usize,
        cx: &mut Context<Self>,
    ) {
        let Some(s) = self.session() else { return };
        let still = s
            .library
            .editing
            .as_ref()
            .is_some_and(|e| e.page == page && e.block == block);
        if !still {
            return;
        }
        match s.library.slash.as_mut() {
            Some(sl) if sl.mode == SlashMode::Mention && sl.page == page && sl.block == block => {
                let q = text.get(sl.from + 1..cursor.max(sl.from + 1)).unwrap_or("");
                let gone = cursor <= sl.from
                    || !matches!(text.get(sl.from..sl.from + 1), Some("@" | "#"))
                    || q.starts_with(' ')
                    || q.contains('\n')
                    || q.split_whitespace().count() > 4
                    || q.ends_with("  ");
                if gone {
                    s.library.slash = None;
                } else {
                    sl.sel = 0;
                }
                cx.notify();
            }
            None => {
                let before = text.get(..cursor).unwrap_or("");
                if let Some(head) = before
                    .strip_suffix('@')
                    // "#" at the start of a line is a heading's shortcut ("# "): a project
                    // only after a word (D-156).
                    .or_else(|| before.strip_suffix('#').filter(|h| !h.is_empty()))
                    && head
                        .chars()
                        .last()
                        .is_none_or(|c| c.is_whitespace() || "([{\"'".contains(c))
                {
                    s.library.slash = Some(Slash {
                        page,
                        block: block.to_owned(),
                        mode: SlashMode::Mention,
                        sel: 0,
                        plus: false,
                        from: cursor - 1,
                    });
                    s.library.slash_scrolled.set(None);
                    cx.notify();
                }
            }
            _ => {}
        }
    }

    /// A line of the "@" menu picked: the "@words" become its name, linked to it.
    pub fn choose_mention(
        &mut self,
        target: Target,
        label: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let t = crate::theme::tokens(cx).clone();
        let Some(sl) = self.session().and_then(|s| s.library.slash.take()) else {
            return;
        };
        let Some(e) = self
            .session()
            .and_then(|s| s.library.editing.as_mut())
            .filter(|e| e.page == sl.page && e.block == sl.block)
        else {
            return;
        };
        let input = e.input.clone();
        let (text, cursor) = {
            let st = input.read(cx);
            (st.value().to_string(), st.cursor())
        };
        let end = cursor.max(sl.from + 1).min(text.len());
        let new = format!("{}{label} {}", &text[..sl.from], &text[end..]);
        let at = sl.from + label.len() + 1;
        e.rich.follow(&new, at, None);
        let url = format!("cleis:{}", target.key());
        e.rich.set(
            sl.from..sl.from + label.len(),
            &cleis_core::inline::Mark::Link(Some(url)),
            true,
        );
        // The space after it is plain text.
        e.rich.set(
            sl.from + label.len()..at,
            &cleis_core::inline::Mark::Link(None),
            true,
        );
        let rich = e.rich.clone();
        let decos = decorations(&rich, &t);
        input.update(cx, |i, cx| {
            i.set_value(new, window, cx);
            i.set_decorations(decos, cx);
            i.set_selected_range(at..at, cx);
            i.focus(window, cx);
        });
        let src = rich.to_source();
        let (page, block) = (sl.page, sl.block.clone());
        self.lib_change(page, |d| d.set_text(&block, &src), cx);
        cx.notify();
    }

    pub fn stop_editing(&mut self, cx: &mut Context<Self>) {
        let mut plus = None;
        if let Some(s) = self.session() {
            s.library.editing = None;
            s.library.text_menu = None;
            s.library.link_input = None;
            plus = s.library.slash.take().filter(|sl| sl.plus);
        }
        // The "/" typed by a "+" goes with its menu.
        if let Some(sl) = plus {
            let only_slash = self
                .session()
                .and_then(|s| s.library.nodes.get(&sl.page))
                .and_then(|n| n.doc.block(&sl.block))
                .is_some_and(|b| b.text == "/");
            if only_slash {
                let bid = sl.block.clone();
                self.lib_change(sl.page, |d| d.set_text(&bid, ""), cx);
            }
        }
        cx.notify();
    }

    /// Whether the keys go to the block's box (not to the link's box of the bar over it).
    fn box_focused(&mut self, window: &Window, cx: &mut Context<Self>) -> bool {
        self.editing_of().is_some_and(|(_, _, i)| {
            gpui_kit::Focusable::focus_handle(i.read(cx), cx).is_focused(window)
        })
    }

    pub(crate) fn editing_of(
        &mut self,
    ) -> Option<(PageId, String, gpui_kit::Entity<TextareaState>)> {
        let e = self.session()?.library.editing.as_ref()?;
        Some((e.page, e.block.clone(), e.input.clone()))
    }

    fn block_typed(
        &mut self,
        page: PageId,
        block: &str,
        text: String,
        source: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let kind = self
            .session()
            .and_then(|s| s.library.nodes.get(&page))
            .and_then(|n| n.doc.block(block))
            .map(|b| b.kind);
        // "/" at the start of a line opens the menu; what follows filters it.
        if let Some(s) = self.session() {
            let mode = s
                .library
                .slash
                .as_ref()
                .filter(|x| x.page == page && x.block == block)
                .map(|x| x.mode);
            match mode {
                Some(SlashMode::Kinds) if !text.starts_with('/') => s.library.slash = None,
                None if text.starts_with('/')
                    && !text.contains('\n')
                    && kind.is_some_and(|k| k.has_text() && k != BlockKind::Code) =>
                {
                    s.library.slash = Some(Slash {
                        page,
                        block: block.to_owned(),
                        mode: SlashMode::Kinds,
                        sel: 0,
                        plus: false,
                        from: 0,
                    });
                }
                Some(_) => {
                    if let Some(x) = s.library.slash.as_mut() {
                        x.sel = 0;
                    }
                }
                _ => {}
            }
        }
        // Markdown shortcuts change the kind of a plain line.
        if kind == Some(BlockKind::Text)
            && let Some((k, n)) = shortcut_kind(&text)
        {
            let rest_rich = self
                .session()
                .and_then(|s| s.library.editing.as_ref())
                .map(|e| e.rich.slice(n..e.rich.len()))
                .unwrap_or_else(|| cleis_core::inline::Rich::plain(&text[n..]));
            let rest_len = rest_rich.len();
            let rest = rest_rich.to_source();
            self.lib_change(
                page,
                |d| {
                    d.set_kind(block, k)?;
                    d.set_text(block, &rest)
                },
                cx,
            );
            if k == BlockKind::Divider {
                self.add_block_after(page, block, BlockKind::Text, true, window, cx);
            } else {
                // The box is made again with its new kind's look.
                if let Some(s) = self.session() {
                    s.library.editing = None;
                }
                self.edit_block(page, block, Some(rest_len), window, cx);
            }
            return;
        }
        let in_slash = self
            .session()
            .and_then(|s| s.library.slash.as_ref())
            .is_some_and(|x| !matches!(x.mode, SlashMode::Kinds | SlashMode::Mention));
        if in_slash {
            // Picking a link or a table: the line is the search, not the text.
            cx.notify();
            return;
        }
        self.lib_type(page, |d| d.set_text(block, &source), cx);
    }

    /// Enter: picks in the "/" menu, or cuts the block at the cursor.
    fn block_enter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((page, block, input)) = self.editing_of() else {
            return;
        };
        if let Some(sl) = self.session().and_then(|s| s.library.slash.clone()) {
            let query = input.read(cx).value().to_string();
            match sl.mode {
                SlashMode::Kinds => {
                    let q = query.strip_prefix('/').unwrap_or(&query).to_owned();
                    let kinds = slash_kinds(&q);
                    if let Some((k, _, _)) = kinds.get(sl.sel.min(kinds.len().saturating_sub(1))) {
                        let k = *k;
                        self.choose_pick(page, &block, k, window, cx);
                        return;
                    }
                }
                SlashMode::Link => {
                    let hit = self
                        .session()
                        .map(|s| link_targets(s, &query))
                        .and_then(|v| v.get(sl.sel).map(|x| x.0));
                    if let Some(tg) = hit {
                        self.choose_link(page, &block, tg, window, cx);
                    }
                    return;
                }
                SlashMode::Bookmark => {
                    self.choose_bookmark(page, &block, &query, window, cx);
                    return;
                }
                SlashMode::Synced => {
                    let hit = if sl.sel == 0 {
                        None
                    } else {
                        self.session()
                            .map(|s| super::lib_blocks::synced_originals(s, &query))
                            .and_then(|v| v.into_iter().nth(sl.sel - 1))
                            .map(|(p, id, _, _)| (p, id))
                    };
                    self.choose_synced(page, &block, hit, window, cx);
                    return;
                }
                SlashMode::Table => {
                    let hit = self
                        .session()
                        .map(|s| table_targets(s, &query))
                        .and_then(|v| v.get(sl.sel).map(|x| x.0));
                    if let Some(tb) = hit {
                        self.choose_table(page, &block, tb, window, cx);
                    }
                    return;
                }
                SlashMode::Mention => {
                    let hit = self
                        .session()
                        .map(|s| mention_list(s, &sl, &query))
                        .and_then(|v| v.into_iter().nth(sl.sel));
                    if let Some(m) = hit {
                        self.choose_mention(m.target, &m.label, window, cx);
                        return;
                    }
                    // Nothing found: Enter is Enter again.
                    self.close_slash(window, cx);
                }
            }
        }
        if self.grid_move(page, &block, GridMove::Down, window, cx) {
            return;
        }
        let Some(b) = self
            .session()
            .and_then(|s| s.library.nodes.get(&page))
            .and_then(|n| n.doc.block(&block))
        else {
            return;
        };
        let (text, cur) = {
            let st = input.read(cx);
            (st.value().to_string(), st.selected_range())
        };
        // 13/12/2026 (user's request): a web address typed alone in a line, Enter at its end:
        // the line becomes its bookmark, a new line below.
        if b.kind == BlockKind::Text
            && cur.start == text.len()
            && pasted_address(&text).is_some_and(|u| u.starts_with("http"))
        {
            self.choose_bookmark(page, &block, text.trim(), window, cx);
            return;
        }
        // An empty sub-item goes back one level, still an item (08/12/2026, as Notion does).
        let nested = self
            .session()
            .and_then(|s| s.library.nodes.get(&page))
            .and_then(|n| owner_kind(&n.blocks, &block))
            .is_some_and(|k| k.is_list());
        if text.is_empty() && b.kind.is_list() && nested {
            let cur = input.read(cx).cursor();
            let moved = self.lib_change(page, |d| d.indent(&block, true), cx);
            if moved == Some(true) {
                if let Some(s) = self.session() {
                    s.library.editing = None;
                }
                self.edit_block(page, &block, Some(cur), window, cx);
                return;
            }
        }
        // An empty list item ends the list.
        if text.is_empty() && b.kind.continues() {
            self.lib_change(page, |d| d.set_kind(&block, BlockKind::Text), cx);
            if let Some(s) = self.session() {
                s.library.editing = None;
            }
            self.edit_block(page, &block, Some(0), window, cx);
            return;
        }
        let (a, z) = (cur.start.min(text.len()), cur.end.min(text.len()));
        let (before, after) = match self.session().and_then(|s| s.library.editing.as_ref()) {
            Some(e) if b.kind != BlockKind::Code => (
                e.rich.slice(0..a).to_source(),
                e.rich.slice(z..e.rich.len()).to_source(),
            ),
            _ => (text[..a].to_owned(), text[z..].to_owned()),
        };
        // A toggle's Enter writes a plain line inside it (Tab makes it a toggle in the toggle;
        // Shift+Enter is a new toggle beside it), 07/12/2026.
        let kind = if b.kind.continues() && b.kind != BlockKind::Toggle {
            b.kind
        } else {
            BlockKind::Text
        };
        let mut nb = Block::new(kind, &after);
        if kind == BlockKind::Task {
            nb.checked = false;
        }
        let place = if b.kind == BlockKind::Toggle && !b.collapsed {
            Place::FirstIn(block.clone())
        } else {
            Place::After(block.clone())
        };
        let new_id = nb.id.clone();
        self.lib_change(
            page,
            |d| {
                d.set_text(&block, &before)?;
                d.insert(place, &nb)
            },
            cx,
        );
        if let Some(s) = self.session() {
            s.library.editing = None;
        }
        self.edit_block(page, &new_id, Some(0), window, cx);
    }

    /// Backspace at the very start: a list item becomes text; text joins the block above.
    fn block_backspace(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some((page, block, input)) = self.editing_of() else {
            return false;
        };
        let (text, r) = {
            let st = input.read(cx);
            (st.value().to_string(), st.selected_range())
        };
        if r.start != 0 || r.end != 0 {
            return false;
        }
        let in_grid = self
            .session()
            .and_then(|s| s.library.nodes.get(&page))
            .is_some_and(|n| grid_pos(&n.blocks, &block).is_some());
        if in_grid {
            // A cell keeps its place: Backspace at its start does nothing.
            return true;
        }
        let Some((b, blocks)) = self
            .session()
            .and_then(|s| s.library.nodes.get(&page))
            .and_then(|n| Some((n.doc.block(&block)?, n.blocks.clone())))
        else {
            return false;
        };
        // 13/12/2026 (user's report): code with something in it stays code; only an empty
        // one turns back into text.
        if b.kind == BlockKind::Code && !text.is_empty() {
            return true;
        }
        if b.kind != BlockKind::Text {
            self.lib_change(page, |d| d.set_kind(&block, BlockKind::Text), cx);
            if let Some(s) = self.session() {
                s.library.editing = None;
            }
            self.edit_block(page, &block, Some(0), window, cx);
            return true;
        }
        let flat = flatten(&blocks);
        let at = flat.iter().position(|x| x.id == block);
        let prev = at
            .and_then(|i| flat[..i].iter().rev().find(|x| x.kind.has_text()))
            .cloned();
        let Some(prev) = prev else {
            // The first block: an empty one goes, the title takes the keyboard.
            return false;
        };
        let mut merged = cleis_core::inline::Rich::from_source(&prev.text);
        let join = merged.len();
        match self.session().and_then(|s| s.library.editing.as_ref()) {
            Some(e) => merged.append(&e.rich),
            None => merged.append(&cleis_core::inline::Rich::plain(&text)),
        }
        let merged = merged.to_source();
        self.lib_change(
            page,
            |d| {
                d.set_text(&prev.id, &merged)?;
                d.remove(&block)
            },
            cx,
        );
        if let Some(s) = self.session() {
            s.library.editing = None;
        }
        self.edit_block(page, &prev.id, Some(join), window, cx);
        true
    }

    /// ↑ on the first line, ↓ on the last: the block above or below (or the "/" menu).
    fn block_arrow(&mut self, down: bool, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some((page, block, input)) = self.editing_of() else {
            return false;
        };
        if let Some(s) = self.session()
            && let Some(sl) = s.library.slash.clone()
        {
            let query = input.read(cx).value().to_string();
            let n = slash_count(s, &sl, &query);
            if let Some(x) = s.library.slash.as_mut() {
                x.sel = if n == 0 {
                    0
                } else if down {
                    (x.sel.min(n - 1) + 1) % n
                } else {
                    (x.sel.min(n - 1) + n - 1) % n
                };
            }
            cx.notify();
            return true;
        }
        let edge = {
            let st = input.read(cx);
            let text = st.value().to_string();
            let cur = st.cursor();
            match (st.cursor_layout(), st.text_bounds()) {
                (Some((c, lh)), Some(tb)) => {
                    if down {
                        tb.bottom() - c.bottom() < lh / 2.
                    } else {
                        c.top() - tb.top() < lh / 2.
                    }
                }
                _ => {
                    if down {
                        !text[cur.min(text.len())..].contains('\n')
                    } else {
                        !text[..cur.min(text.len())].contains('\n')
                    }
                }
            }
        };
        if !edge {
            return false;
        }
        if self.grid_move(
            page,
            &block,
            if down {
                GridMove::DownOut
            } else {
                GridMove::Up
            },
            window,
            cx,
        ) {
            return true;
        }
        let Some(n) = self.session().and_then(|s| s.library.nodes.get(&page)) else {
            return false;
        };
        let flat: Vec<&Block> = flatten(&n.blocks)
            .into_iter()
            .filter(|x| grid_pos(&n.blocks, &x.id).is_none() || x.id == block)
            .collect();
        let Some(i) = flat.iter().position(|x| x.id == block) else {
            return false;
        };
        let next = if down {
            flat[i + 1..].iter().find(|x| x.kind.has_text())
        } else {
            flat[..i].iter().rev().find(|x| x.kind.has_text())
        }
        .map(|x| x.id.clone());
        match next {
            Some(id) => {
                self.edit_block(page, &id, if down { Some(0) } else { None }, window, cx);
                true
            }
            None if !down => {
                // Above the first block: the title.
                if let Some((_, t, _)) = self.session().and_then(|s| s.library.title.as_ref()) {
                    let t = t.clone();
                    t.update(cx, |i, cx| i.focus(window, cx));
                    self.stop_editing(cx);
                    return true;
                }
                false
            }
            None => false,
        }
    }

    fn block_indent(&mut self, out: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some((page, block, input)) = self.editing_of() else {
            return;
        };
        if self.grid_move(
            page,
            &block,
            if out { GridMove::Prev } else { GridMove::Next },
            window,
            cx,
        ) {
            return;
        }
        let cur = input.read(cx).cursor();
        if !out {
            let in_toggle = self
                .session()
                .and_then(|s| s.library.nodes.get(&page))
                .is_some_and(|n| {
                    n.doc
                        .block(&block)
                        .is_some_and(|b| b.kind == BlockKind::Text)
                        && owner_kind(&n.blocks, &block) == Some(BlockKind::Toggle)
                });
            if in_toggle {
                self.lib_change(page, |d| d.set_kind(&block, BlockKind::Toggle), cx);
                if let Some(s) = self.session() {
                    s.library.editing = None;
                }
                self.edit_block(page, &block, Some(cur), window, cx);
                return;
            }
        }
        let moved = self.lib_change(page, |d| d.indent(&block, out), cx);
        if moved == Some(true) {
            if let Some(s) = self.session() {
                s.library.editing = None;
            }
            self.edit_block(page, &block, Some(cur), window, cx);
        }
    }

    /// Shift+Enter in a toggle (07/12/2026): a new toggle after it, at its level, the text after
    /// the cursor taken along. False elsewhere (Shift+Enter is then a line break in the block).
    fn toggle_beside(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some((page, block, input)) = self.editing_of() else {
            return false;
        };
        // In the toggle's title, the new one follows it; in a line inside it (08/12/2026), the
        // new one follows the toggle that holds the line.
        let Some(after_id) = self
            .session()
            .and_then(|s| s.library.nodes.get(&page))
            .and_then(|n| {
                let b = n.doc.block(&block)?;
                if b.kind == BlockKind::Toggle {
                    Some(block.clone())
                } else if b.kind == BlockKind::Text {
                    owner_toggle(&n.blocks, &block)
                } else {
                    None
                }
            })
        else {
            return false;
        };
        let (text, cur) = {
            let st = input.read(cx);
            (st.value().to_string(), st.selected_range())
        };
        let (a, z) = (cur.start.min(text.len()), cur.end.min(text.len()));
        let (before, after) = match self.session().and_then(|s| s.library.editing.as_ref()) {
            Some(e) => (
                e.rich.slice(0..a).to_source(),
                e.rich.slice(z..e.rich.len()).to_source(),
            ),
            None => (text[..a].to_owned(), text[z..].to_owned()),
        };
        let nb = Block::new(BlockKind::Toggle, &after);
        let new_id = nb.id.clone();
        let inside = after_id != block;
        self.lib_change(
            page,
            |d| {
                d.set_text(&block, &before)?;
                // An empty line left inside the toggle goes.
                if inside && before.is_empty() {
                    d.remove(&block)?;
                }
                d.insert(Place::After(after_id.clone()), &nb)
            },
            cx,
        );
        if let Some(s) = self.session() {
            s.library.editing = None;
        }
        self.edit_block(page, &new_id, Some(0), window, cx);
        true
    }

    /// Escape: closes a menu; else the typing ends and the block is selected, as in Notion
    /// (Delete, Ctrl+D, the arrows then act on it) (D-155).
    fn block_escape(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let had_menu = self.close_slash(window, cx);
        if !had_menu {
            let was = self.editing_of().map(|(_, b, _)| b);
            self.stop_editing(cx);
            if let Some(s) = self.session() {
                if let Some(b) = was {
                    s.library.select_anchor = Some(b.clone());
                    s.library.blocks_selected = vec![b];
                }
                let f = s.main_focus.clone();
                window.focus(&f, cx);
            }
        }
        cx.notify();
    }

    fn block_undo(&mut self, redo: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some((page, block, _)) = self.editing_of() else {
            return;
        };
        if self.lib_undo(redo, cx) {
            let exists = self
                .session()
                .and_then(|s| s.library.nodes.get(&page))
                .and_then(|n| n.doc.block(&block))
                .is_some();
            if !exists {
                self.stop_editing(cx);
                let _ = window;
            }
        }
    }

    /// Ctrl+B, Ctrl+I, Ctrl+U, Ctrl+E (code), Ctrl+Shift+X or S (struck), Ctrl+K (link) on the
    /// selection.
    fn block_shortcut(
        &mut self,
        k: &gpui_kit::Keystroke,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        use cleis_core::inline::Mark;
        let m = &k.modifiers;
        let cmd = if cfg!(target_os = "macos") {
            m.platform
        } else {
            m.control
        };
        if !cmd || m.alt {
            return false;
        }
        let mark = match (k.key.as_str(), m.shift) {
            ("b", false) => Mark::Bold,
            ("i", false) => Mark::Italic,
            ("u", false) => Mark::Underline,
            ("e", false) => Mark::Code,
            ("x" | "s", true) => Mark::Strike,
            ("k", false) => {
                self.open_text_menu(TextMenu::Link, window, cx);
                return true;
            }
            // The block itself, as in Notion: duplicated, moved up or down (D-155).
            ("d", false) | ("up", true) | ("down", true) => {
                let Some((page, block, input)) = self.editing_of() else {
                    return false;
                };
                let at = input.read(cx).cursor();
                if let Some(s) = self.session() {
                    s.library.block_menu = Some(block.clone());
                }
                match k.key.as_str() {
                    "d" => self.block_duplicate(page, cx),
                    key => self.block_nudge(page, key == "down", cx),
                }
                if let Some(s) = self.session() {
                    s.library.editing = None;
                }
                self.edit_block(page, &block, Some(at), window, cx);
                return true;
            }
            _ => return false,
        };
        self.apply_mark(mark, window, cx)
    }

    /// Puts a mark on the selection, or takes it away; with nothing selected, on what is typed
    /// next.
    pub fn apply_mark(
        &mut self,
        mark: cleis_core::inline::Mark,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        self.mark_selection(mark, true, window, cx)
    }

    /// An address pasted over selected text links it, as in Notion (D-155); true: handled.
    pub fn paste_in_block(
        &mut self,
        item: &gpui_kit::ClipboardItem,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(text) = item.text() else {
            return false;
        };
        // Blocks copied in Cleis: themselves, after the block typed in (in its place when
        // it is empty).
        if let Some((page, block, input)) = self.editing_of() {
            let empty = input.read(cx).value().is_empty();
            if self.paste_clip(page, &text, block, empty, window, cx) {
                return true;
            }
        }
        if text.trim_end_matches(['\n', '\r']).contains('\n') {
            return self.paste_lines(&text, window, cx);
        }
        let Some(url) = pasted_address(&text) else {
            return false;
        };
        let Some((_, _, input)) = self.editing_of() else {
            return false;
        };
        if input.read(cx).selected_range().is_empty() {
            return false;
        }
        self.mark_selection(cleis_core::inline::Mark::Link(Some(url)), true, window, cx);
        cx.notify();
        true
    }

    /// The blocks copied or cut in Cleis, pasted after `after` (in its place when `replace`)
    /// while the clipboard still holds their text: as they were, under new ids; the files they
    /// show come out of the trash. False when the clipboard holds something else.
    pub fn paste_clip(
        &mut self,
        page: PageId,
        text: &str,
        after: String,
        replace: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(s) = self.session() else {
            return false;
        };
        let Some(blocks) = s
            .library
            .clip
            .as_ref()
            .filter(|(md, _)| md.trim_end() == text.trim_end())
            .map(|(_, b)| b.clone())
        else {
            return false;
        };
        let mut made: Vec<Block> = blocks;
        let mut files = vec![];
        for b in &mut made {
            fresh(b);
            file_targets(b, &mut files);
        }
        let ids: Vec<String> = made.iter().map(|b| b.id.clone()).collect();
        self.lib_change(
            page,
            |d| {
                let mut at = after.clone();
                for b in &made {
                    d.insert(Place::After(at.clone()), b)?;
                    at = b.id.clone();
                }
                if replace {
                    d.remove(&after)?;
                }
                Ok(())
            },
            cx,
        );
        // A file cut from another page: out of that page's trash too.
        if let Some(s) = self.session() {
            let parents: std::collections::BTreeSet<PageId> = files
                .iter()
                .filter_map(|f| s.library.nodes.get(f).and_then(|n| n.meta.parent))
                .filter(|p| *p != page)
                .collect();
            for p in parents {
                super::library::files_follow(s, p);
            }
            s.library.editing = None;
            s.library.blocks_selected = ids;
            // The box typed in is gone: the keys (Ctrl+Z) go to the page again (13/12/2026:
            // they went nowhere after a paste in a block).
            let focus = s.main_focus.clone();
            window.focus(&focus, cx);
        }
        cx.notify();
        true
    }

    /// Several lines pasted in a block, as in Notion (D-155): the first joins the text at the
    /// cursor, the others become blocks after it (Markdown read), what followed the cursor
    /// comes last. Not in code nor in a table's cell (there the lines stay as they are).
    fn paste_lines(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some((page, block, input)) = self.editing_of() else {
            return false;
        };
        let Some((b, in_grid)) = self
            .session()
            .and_then(|s| s.library.nodes.get(&page))
            .and_then(|n| Some((n.doc.block(&block)?, grid_pos(&n.blocks, &block).is_some())))
        else {
            return false;
        };
        if b.kind == BlockKind::Code || in_grid {
            return false;
        }
        let mut blocks = cleis_core::import_notion::pasted_blocks(text);
        if blocks.is_empty() {
            return false;
        }
        let Some(rich) = self
            .session()
            .and_then(|s| s.library.editing.as_ref())
            .map(|e| e.rich.clone())
        else {
            return false;
        };
        let r = input.read(cx).selected_range();
        let mut head = rich.slice(0..r.start);
        let tail = rich.slice(r.end..rich.len());
        if blocks[0].kind == BlockKind::Text {
            // The first line as it was (its spaces kept), joined to the text at the cursor.
            blocks.remove(0);
            let raw = text.lines().next().unwrap_or("");
            head.append(&cleis_core::inline::Rich::from_source(raw));
        }
        let head_src = head.to_source();
        let mut ids: Vec<String> = blocks.iter().map(|x| x.id.clone()).collect();
        if !tail.is_empty() {
            let rest = Block::new(BlockKind::Text, &tail.to_source());
            ids.push(rest.id.clone());
            blocks.push(rest);
        }
        let drop_empty = head.is_empty() && !blocks.is_empty();
        self.lib_change(
            page,
            |d| {
                d.set_text(&block, &head_src)?;
                let mut after = block.clone();
                for x in &blocks {
                    d.insert(Place::After(after.clone()), x)?;
                    after = x.id.clone();
                }
                if drop_empty {
                    d.remove(&block)?;
                }
                Ok(())
            },
            cx,
        );
        // The cursor: at the end of what was pasted.
        let (target, at) = if tail.is_empty() {
            (ids.last().cloned().unwrap_or(block.clone()), None)
        } else if ids.len() >= 2 {
            (ids[ids.len() - 2].clone(), None)
        } else {
            (block.clone(), Some(head.text().len()))
        };
        if let Some(s) = self.session() {
            s.library.editing = None;
        }
        let target = if drop_empty && target == block {
            ids.first().cloned().unwrap_or(target)
        } else {
            target
        };
        let has_text = self
            .session()
            .and_then(|s| s.library.nodes.get(&page))
            .and_then(|n| n.doc.block(&target))
            .is_some_and(|x| x.kind.has_text());
        if has_text {
            self.edit_block(page, &target, at, window, cx);
        }
        cx.notify();
        true
    }

    /// A style on the selection of the box; `focus`: the box takes the keyboard back.
    pub fn mark_selection(
        &mut self,
        mark: cleis_core::inline::Mark,
        focus: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        use cleis_core::inline::Mark;
        let t = crate::theme::tokens(cx).clone();
        let Some(e) = self.session().and_then(|s| s.library.editing.as_mut()) else {
            return false;
        };
        let (page, block, input) = (e.page, e.block.clone(), e.input.clone());
        let r = input.read(cx).selected_range();
        if r.is_empty() {
            let mut st = e.pending.unwrap_or_else(|| e.rich.style_at(r.start));
            match mark {
                Mark::Bold => st.bold = !st.bold,
                Mark::Italic => st.italic = !st.italic,
                Mark::Underline => st.underline = !st.underline,
                Mark::Strike => st.strike = !st.strike,
                Mark::Code => st.code = !st.code,
                Mark::Color(n) => st.color = n,
                Mark::Bg(n) => st.bg = n,
                Mark::Size(n) => st.size = n,
                Mark::Link(_) => {}
            }
            e.pending = Some(st);
            return true;
        }
        match &mark {
            Mark::Color(_) | Mark::Bg(_) | Mark::Size(_) | Mark::Link(_) => {
                e.rich.set(r.clone(), &mark, true)
            }
            _ => e.rich.toggle(r.clone(), &mark),
        }
        let rich = e.rich.clone();
        let decos = decorations(&rich, &t);
        input.update(cx, |i, cx| {
            i.set_decorations(decos, cx);
            i.set_selected_range(r, cx);
            if focus {
                i.focus(window, cx);
            }
        });
        let src = rich.to_source();
        // An address typed in the bar's box: one step for Ctrl+Z, not one per letter.
        if focus {
            self.lib_change(page, |d| d.set_text(&block, &src), cx);
        } else {
            self.lib_type(page, |d| d.set_text(&block, &src), cx);
        }
        true
    }

    /// Mockup 75b: the size of the block typed in (Small, Default, Large, Extra large). GPUI
    /// draws one size per text, so the size goes to the block's whole text, kept as a mark.
    pub fn block_text_size(&mut self, n: u8, window: &mut Window, cx: &mut Context<Self>) {
        use cleis_core::inline::Mark;
        let t = crate::theme::tokens(cx).clone();
        let Some(e) = self.session().and_then(|s| s.library.editing.as_mut()) else {
            return;
        };
        let (page, block, input) = (e.page, e.block.clone(), e.input.clone());
        let all = 0..e.rich.len();
        e.rich.set(all, &Mark::Size(n), n != 0);
        if n == 0 {
            for k in 1..=cleis_core::inline::SIZES.len() as u8 {
                let all = 0..e.rich.len();
                e.rich.set(all, &Mark::Size(k), false);
            }
        }
        e.pending = None;
        let rich = e.rich.clone();
        let decos = decorations(&rich, &t);
        input.update(cx, |i, cx| {
            i.set_decorations(decos, cx);
            i.focus(window, cx);
        });
        let src = rich.to_source();
        if let Some(s) = self.session() {
            s.library.text_menu = None;
        }
        self.lib_change(page, |d| d.set_text(&block, &src), cx);
    }

    /// A line of the "/" menu picked.
    pub fn choose_pick(
        &mut self,
        page: PageId,
        block: &str,
        p: Pick,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match p {
            Pick::Kind(BlockKind::Grid) => {
                if let Some(s) = self.session() {
                    s.library.slash = None;
                    s.library.editing = None;
                }
                let g = cleis_core::library::PageDoc::new_grid(3, 3);
                let first = g.children[0].children[0].id.clone();
                self.lib_change(
                    page,
                    |d| {
                        d.insert(Place::After(block.to_owned()), &g)?;
                        d.remove(block)
                    },
                    cx,
                );
                self.edit_block(page, &first, Some(0), window, cx);
            }
            Pick::Table | Pick::ProjectTable | Pick::SocialPlanning => {
                if let Some(s) = self.session() {
                    s.library.slash = None;
                    s.library.editing = None;
                }
                let tpl = match p {
                    Pick::Table => cleis_core::templates::Template::Table,
                    Pick::ProjectTable => cleis_core::templates::Template::ProjectTable,
                    _ => cleis_core::templates::Template::SocialPlanning,
                };
                self.new_embedded_table(page, block, tpl, window, cx)
            }
            Pick::SubPage | Pick::SubFolder => {
                if let Some(s) = self.session() {
                    s.library.slash = None;
                    s.library.editing = None;
                }
                self.new_embedded_page(page, block, p == Pick::SubFolder, window, cx)
            }
            Pick::MediaFolder => {
                if let Some(s) = self.session() {
                    s.library.slash = None;
                    s.library.editing = None;
                }
                self.new_embedded_media(page, block, window, cx)
            }
            Pick::Kind(k) => self.choose_kind(page, block, k, window, cx),
            Pick::ToggleHeading(level) => {
                if let Some(s) = self.session() {
                    s.library.slash = None;
                }
                self.lib_change(
                    page,
                    |d| {
                        d.set_text(block, "")?;
                        d.set_toggle_heading(block, level)
                    },
                    cx,
                );
                if let Some(s) = self.session() {
                    s.library.editing = None;
                }
                self.edit_block(page, block, Some(0), window, cx);
            }
        }
    }

    /// The kind picked in the "/" menu.
    pub fn choose_kind(
        &mut self,
        page: PageId,
        block: &str,
        k: BlockKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(s) = self.session() {
            s.library.slash = None;
        }
        match k {
            // "/" › File (D-157): the computer's picker; the files come after this line.
            BlockKind::File => {
                self.lib_change(page, |d| d.set_text(block, ""), cx);
                if let Some((_, _, input)) = self.editing_of() {
                    input.update(cx, |i, cx| i.set_value("", window, cx));
                }
                let space = self
                    .session()
                    .and_then(|s| s.library.nodes.get(&page))
                    .map(|n| n.space);
                if let Some(space) = space {
                    self.upload_prompt(
                        super::lib_files::UploadTo {
                            space,
                            parent: Some(page),
                            blocks: Some((page, Some(block.to_owned()))),
                        },
                        cx,
                    );
                }
            }
            // The line stays a line of text while the search is open: Esc or a click elsewhere
            // leaves no link or table pointing nowhere (D-183); `choose_link` /
            // `choose_table` give it its kind.
            BlockKind::Link | BlockKind::TableView => {
                self.lib_change(page, |d| d.set_text(block, ""), cx);
                if let Some(s) = self.session() {
                    s.library.slash = Some(Slash {
                        page,
                        block: block.to_owned(),
                        mode: if k == BlockKind::Link {
                            SlashMode::Link
                        } else {
                            SlashMode::Table
                        },
                        sel: 0,
                        plus: false,
                        from: 0,
                    });
                }
                if let Some((_, _, input)) = self.editing_of() {
                    input.update(cx, |i, cx| {
                        i.set_value("", window, cx);
                        i.set_placeholder(tr("Search"), window, cx);
                    });
                }
            }
            // D-171: two columns, the first one's line typed in.
            BlockKind::Columns => {
                self.lib_change(
                    page,
                    |d| {
                        d.set_text(block, "")?;
                        d.set_kind(block, k)
                    },
                    cx,
                );
                if let Some(s) = self.session() {
                    s.library.editing = None;
                }
                let first = self
                    .session()
                    .and_then(|s| s.library.nodes.get(&page))
                    .and_then(|n| n.doc.block(block))
                    .and_then(|b| b.tabs.first()?.children.first().map(|c| c.id.clone()));
                if let Some(first) = first {
                    self.edit_block(page, &first, Some(0), window, cx);
                }
            }
            // The line becomes the address, or the search among synced blocks (D-171).
            BlockKind::Bookmark | BlockKind::Synced => {
                self.lib_change(page, |d| d.set_text(block, ""), cx);
                if let Some(s) = self.session() {
                    s.library.slash = Some(Slash {
                        page,
                        block: block.to_owned(),
                        mode: if k == BlockKind::Bookmark {
                            SlashMode::Bookmark
                        } else {
                            SlashMode::Synced
                        },
                        sel: 0,
                        plus: false,
                        from: 0,
                    });
                }
                if let Some((_, _, input)) = self.editing_of() {
                    input.update(cx, |i, cx| {
                        i.set_value("", window, cx);
                        i.set_placeholder(
                            if k == BlockKind::Bookmark {
                                tr("Paste or type a web address")
                            } else {
                                tr("Search")
                            },
                            window,
                            cx,
                        );
                    });
                }
            }
            BlockKind::Divider
            | BlockKind::Tabs
            | BlockKind::Tasks
            | BlockKind::Pages
            | BlockKind::Toc
            | BlockKind::Comments => {
                self.lib_change(
                    page,
                    |d| {
                        d.set_text(block, "")?;
                        d.set_kind(block, k)
                    },
                    cx,
                );
                self.add_block_after(page, block, BlockKind::Text, true, window, cx);
            }
            _ => {
                self.lib_change(
                    page,
                    |d| {
                        d.set_text(block, "")?;
                        d.set_kind(block, k)
                    },
                    cx,
                );
                if let Some(s) = self.session() {
                    s.library.editing = None;
                }
                self.edit_block(page, block, Some(0), window, cx);
            }
        }
    }

    fn choose_link(
        &mut self,
        page: PageId,
        block: &str,
        tg: Target,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = tg.key();
        self.lib_change(
            page,
            |d| {
                d.set_kind(block, BlockKind::Link)?;
                d.set_target(block, Some(&key))
            },
            cx,
        );
        if let Some(s) = self.session() {
            s.library.slash = None;
            s.library.editing = None;
        }
        self.add_block_after(page, block, BlockKind::Text, true, window, cx);
    }

    fn choose_table(
        &mut self,
        page: PageId,
        block: &str,
        table: PageId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = Target::Page(table).key();
        let view = self
            .session()
            .and_then(|s| s.library.nodes.get(&table))
            .and_then(|n| n.views.first().map(|v| v.id.clone()));
        self.lib_change(
            page,
            |d| {
                d.set_kind(block, BlockKind::TableView)?;
                d.set_target(block, Some(&key))?;
                d.set_view(block, view.as_deref())
            },
            cx,
        );
        if let Some(s) = self.session() {
            s.library.slash = None;
            s.library.editing = None;
        }
        self.add_block_after(page, block, BlockKind::Text, true, window, cx);
    }

    /// Opens what a link points at.
    pub fn follow(&mut self, tg: Target, window: &mut Window, cx: &mut Context<Self>) {
        match tg {
            Target::Page(p) => self.open_page(p, window, cx),
            Target::Task(k) => self.edit_task(k, window, cx),
            Target::Event(e) => self.edit_event(e, window, cx),
            Target::Contact(c) => self.show_contact(c, window, cx),
            Target::Entry(e) => {
                self.open_tab(crate::app::Tab::Vault, None, cx);
                if let Some(s) = self.session() {
                    s.filter = crate::app::Filter::All;
                    s.selected = Some(e);
                    s.history_tab = false;
                    s.link_contact_menu = false;
                    s.refilter();
                }
                self.ensure_editor(window, cx);
                cx.notify();
            }
        }
    }

    /// A new block after `after`, typed in at once.
    pub fn add_block_after(
        &mut self,
        page: PageId,
        after: &str,
        kind: BlockKind,
        edit: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let b = Block::new(kind, "");
        let id = b.id.clone();
        let after = after.to_owned();
        if self
            .lib_change(page, |d| d.insert(Place::After(after), &b), cx)
            .is_some()
            && edit
        {
            if let Some(s) = self.session() {
                s.library.editing = None;
            }
            self.edit_block(page, &id, Some(0), window, cx);
        }
    }

    /// Blocks dropped beside `to`: moved there in their order (D-155).
    /// A block let go anywhere on the page (not over a block): where the line showed, if any.
    pub fn drop_blocks_at_line(&mut self, page: PageId, d: &BlockDrag, cx: &mut Context<Self>) {
        let Some((to, above)) = self
            .session()
            .and_then(|s| s.library.block_drop.take())
            .map(|x| (x.0, x.2))
        else {
            cx.notify();
            return;
        };
        self.drop_blocks(page, d, &to, above, cx);
    }

    pub fn drop_blocks(
        &mut self,
        page: PageId,
        d: &BlockDrag,
        to: &str,
        above: bool,
        cx: &mut Context<Self>,
    ) {
        if let Some(s) = self.session() {
            s.library.block_drop = None;
        }
        // Not onto one of them, nor into one of them.
        let inside = d
            .all
            .iter()
            .any(|b| b.id == to || flatten(&b.children).iter().any(|c| c.id == to));
        if d.page != page || inside {
            cx.notify();
            return;
        }
        let ids: Vec<String> = d.all.iter().map(|b| b.id.clone()).collect();
        let to = to.to_owned();
        self.lib_change(
            page,
            |doc| {
                let mut place = if above {
                    Place::Before(to.clone())
                } else {
                    Place::After(to.clone())
                };
                for id in &ids {
                    doc.move_to(id, place)?;
                    place = Place::After(id.clone());
                }
                Ok(())
            },
            cx,
        );
        cx.notify();
    }

    /// The margin's "+", as in Notion: an empty line below (above with Alt) — or the hovered
    /// line itself when it is an empty paragraph — with "/" typed in it, the menu open.
    pub fn plus_block(
        &mut self,
        page: PageId,
        at: &str,
        above: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let reuse = self
            .session()
            .and_then(|s| s.library.nodes.get(&page))
            .and_then(|n| n.doc.block(at))
            .is_some_and(|b| b.kind == BlockKind::Text && b.text.is_empty());
        let id = if reuse {
            at.to_owned()
        } else {
            let b = Block::new(BlockKind::Text, "");
            let id = b.id.clone();
            let place = if above {
                Place::Before(at.to_owned())
            } else {
                Place::After(at.to_owned())
            };
            if self.lib_change(page, |d| d.insert(place, &b), cx).is_none() {
                return;
            }
            if let Some(s) = self.session() {
                s.library.editing = None;
            }
            id
        };
        self.edit_block(page, &id, Some(0), window, cx);
        let Some(input) = self
            .session()
            .and_then(|s| s.library.editing.as_ref())
            .filter(|e| e.page == page && e.block == id)
            .map(|e| e.input.clone())
        else {
            return;
        };
        input.update(cx, |i, cx| {
            i.set_value("/", window, cx);
            i.set_selected_range(1..1, cx);
        });
        self.box_changed(page, &id, "/".into(), 1, false, window, cx);
        if let Some(sl) = self.session().and_then(|s| s.library.slash.as_mut()) {
            sl.plus = true;
        }
        cx.notify();
    }

    /// Closes the "/" menu; the "/" a "+" typed goes with it when nothing followed it.
    /// Whether a menu was open.
    pub fn close_slash(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(s) = self.session() else {
            return false;
        };
        let Some(sl) = s.library.slash.take() else {
            return false;
        };
        s.library.slash_scrolled.set(None);
        if !sl.plus {
            return true;
        }
        let editing = s
            .library
            .editing
            .as_ref()
            .filter(|e| e.page == sl.page && e.block == sl.block)
            .map(|e| e.input.clone());
        match editing {
            Some(input) if input.read(cx).value().as_ref() == "/" => {
                input.update(cx, |i, cx| {
                    i.set_value("", window, cx);
                    i.set_selected_range(0..0, cx);
                });
                self.box_changed(sl.page, &sl.block, String::new(), 0, false, window, cx);
            }
            None => {
                let only_slash = self
                    .session()
                    .and_then(|s| s.library.nodes.get(&sl.page))
                    .and_then(|n| n.doc.block(&sl.block))
                    .is_some_and(|b| b.text == "/");
                if only_slash {
                    let bid = sl.block.clone();
                    self.lib_change(sl.page, |d| d.set_text(&bid, ""), cx);
                }
            }
            _ => {}
        }
        true
    }

    pub fn add_block_in(
        &mut self,
        page: PageId,
        place: Place,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let b = Block::new(BlockKind::Text, "");
        let id = b.id.clone();
        if self.lib_change(page, |d| d.insert(place, &b), cx).is_some() {
            self.edit_block(page, &id, Some(0), window, cx);
        }
    }

    /// The first block of a page takes the keyboard (made when there is none).
    pub fn focus_first_block(&mut self, page: PageId, window: &mut Window, cx: &mut Context<Self>) {
        let first = self
            .session()
            .and_then(|s| s.library.nodes.get(&page))
            .and_then(|n| {
                flatten(&n.blocks)
                    .into_iter()
                    .find(|b| b.kind.has_text())
                    .map(|b| b.id.clone())
            });
        match first {
            Some(b) => self.edit_block(page, &b, Some(0), window, cx),
            None => self.add_block_in(page, Place::End, window, cx),
        }
    }

    /// A click below the last block: types in it if it is empty text, else in a new one.
    pub fn type_at_end(&mut self, page: PageId, window: &mut Window, cx: &mut Context<Self>) {
        let last = self
            .session()
            .and_then(|s| s.library.nodes.get(&page))
            .and_then(|n| n.blocks.last().cloned());
        match last {
            Some(b) if b.kind == BlockKind::Text && b.text.is_empty() => {
                self.edit_block(page, &b.id, Some(0), window, cx)
            }
            _ => self.add_block_in(page, Place::End, window, cx),
        }
    }

    pub fn toggle_block_check(&mut self, page: PageId, block: &str, cx: &mut Context<Self>) {
        let Some(b) = self
            .session()
            .and_then(|s| s.library.nodes.get(&page))
            .and_then(|n| n.doc.block(block))
        else {
            return;
        };
        let on = !b.checked;
        self.lib_change(page, |d| d.set_checked(block, on), cx);
        // A box tied to a task of the calendar ticks it too.
        if let Some(k) = cleis_core::library::task_target(&b) {
            let done = self
                .session()
                .and_then(|s| s.agenda.tasks.iter().find(|x| x.id == k))
                .map(|x| x.done.is_some());
            if done.is_some_and(|d| d != on) {
                self.toggle_task(k, cx);
            }
        }
    }

    pub fn toggle_block_fold(&mut self, page: PageId, block: &str, cx: &mut Context<Self>) {
        let Some(b) = self
            .session()
            .and_then(|s| s.library.nodes.get(&page))
            .and_then(|n| n.doc.block(block))
        else {
            return;
        };
        // Its lines roll up into it, or unroll from it (02/12/2026).
        self.mark_leaving(
            format!(
                "{}-blk-{block}",
                if b.collapsed { "unfold" } else { "fold" }
            ),
            cx,
        );
        self.lib_change(page, |d| d.set_collapsed(block, !b.collapsed), cx);
    }

    pub fn select_tab(&mut self, block: &str, tab: &str, cx: &mut Context<Self>) {
        if let Some(s) = self.session() {
            s.library.tabs.insert(block.to_owned(), tab.to_owned());
        }
        cx.notify();
    }

    pub fn add_tab(&mut self, page: PageId, block: &str, cx: &mut Context<Self>) {
        let name = tr("New tab");
        if let Some(id) = self.lib_change(page, |d| d.add_tab(block, name), cx) {
            self.select_tab(block, &id, cx);
        }
    }

    pub fn start_tab_rename(
        &mut self,
        page: PageId,
        tab: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let title = self
            .session()
            .and_then(|s| s.library.nodes.get(&page))
            .and_then(|n| {
                flatten(&n.blocks)
                    .iter()
                    .flat_map(|b| b.tabs.iter())
                    .find(|x| x.id == tab)
                    .map(|x| x.title.clone())
            })
            .unwrap_or_default();
        let st = cx.new(|cx| InputState::new(window, cx));
        st.update(cx, |i, cx| {
            i.set_value(title.clone(), window, cx);
            i.set_selected_range(0..title.len(), cx);
            i.focus(window, cx);
        });
        let tid = tab.to_owned();
        let sub = cx.subscribe_in(&st, window, move |this, input, ev: &InputEvent, _, cx| {
            if matches!(ev, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                let v = input.read(cx).value().trim().to_string();
                if let Some(s) = this.session() {
                    s.library.tab_rename = None;
                }
                if v.is_empty() {
                    this.lib_change(page, |d| d.remove_tab(&tid), cx);
                } else {
                    this.lib_change(page, |d| d.rename_tab(&tid, &v), cx);
                }
            }
        });
        if let Some(s) = self.session() {
            s.library.tab_rename = Some((page, tab.to_owned(), st, sub));
        }
        cx.notify();
    }

    pub fn open_block_menu(
        &mut self,
        page: PageId,
        block: &str,
        at: gpui_kit::Point<gpui_kit::Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(s) = self.session() {
            s.library.block_menu = Some(block.to_owned());
            s.library.editing = None;
            s.library.slash = None;
        }
        self.open_ctx(super::ctx::CtxTarget::Block(page), at, window, cx);
    }

    /// A block's menu: its kind, its colour, a copy, removed.
    /// Turn into and Color act on every selected block when the menu was opened on one of
    /// them (08/12/2026, as Duplicate and Delete do), in one Ctrl+Z.
    pub fn block_turn_into(&mut self, page: PageId, k: BlockKind, cx: &mut Context<Self>) {
        let ids = self.menu_blocks(page);
        if ids.is_empty() {
            return;
        }
        self.lib_change(
            page,
            |d| {
                for b in &ids {
                    d.set_kind(b, k)?;
                }
                Ok(())
            },
            cx,
        );
        if let Some(s) = self.session() {
            s.ctx = None;
        }
    }

    /// "Turn into" › Toggle heading 1 to 3 (10/12/2026).
    pub fn block_turn_heading(&mut self, page: PageId, level: u8, cx: &mut Context<Self>) {
        let ids = self.menu_blocks(page);
        if ids.is_empty() {
            return;
        }
        self.lib_change(
            page,
            |d| {
                for b in &ids {
                    d.set_toggle_heading(b, level)?;
                }
                Ok(())
            },
            cx,
        );
        if let Some(s) = self.session() {
            s.ctx = None;
        }
    }

    pub fn block_tone(&mut self, page: PageId, tone: Option<&str>, cx: &mut Context<Self>) {
        let ids = self.menu_blocks(page);
        if ids.is_empty() {
            return;
        }
        self.lib_change(
            page,
            |d| {
                for b in &ids {
                    d.set_color(b, tone)?;
                }
                Ok(())
            },
            cx,
        );
        if let Some(s) = self.session() {
            s.ctx = None;
        }
    }

    /// The blocks a block's menu acts on: the selection when the block is one of it (D-155).
    fn menu_blocks(&mut self, page: PageId) -> Vec<String> {
        let Some(id) = self.session().and_then(|s| s.library.block_menu.clone()) else {
            return vec![];
        };
        let in_sel = self.session().is_some_and(|s| {
            s.library.blocks_selected.len() > 1 && s.library.blocks_selected.contains(&id)
        });
        if in_sel {
            self.selected_blocks(page)
                .into_iter()
                .map(|b| b.id)
                .collect()
        } else {
            vec![id]
        }
    }

    /// Copies of the blocks, after the last of them, the copies selected.
    pub fn block_duplicate(&mut self, page: PageId, cx: &mut Context<Self>) {
        let ids = self.menu_blocks(page);
        let Some(last) = ids.last().cloned() else {
            return;
        };
        let mut made = vec![];
        self.lib_change(
            page,
            |d| {
                let mut after = last.clone();
                for id in &ids {
                    let Some(mut b) = d.block(id) else { continue };
                    fresh(&mut b);
                    let new = b.id.clone();
                    d.insert(Place::After(after.clone()), &b)?;
                    made.push(new.clone());
                    after = new;
                }
                Ok(())
            },
            cx,
        );
        if let Some(s) = self.session() {
            s.ctx = None;
            if ids.len() > 1 {
                s.library.blocks_selected = made;
            }
        }
        cx.notify();
    }

    pub fn block_remove(&mut self, page: PageId, cx: &mut Context<Self>) {
        let ids = self.menu_blocks(page);
        self.lib_change(
            page,
            |d| {
                for id in &ids {
                    d.remove(id)?;
                }
                Ok(())
            },
            cx,
        );
        if let Some(s) = self.session() {
            s.library.block_menu = None;
            s.library.blocks_selected.retain(|x| !ids.contains(x));
            s.ctx = None;
        }
    }

    pub fn block_nudge(&mut self, page: PageId, down: bool, cx: &mut Context<Self>) {
        let mut ids = self.menu_blocks(page);
        if down {
            ids.reverse();
        }
        self.lib_change(
            page,
            |d| {
                for id in &ids {
                    d.nudge(id, down)?;
                }
                Ok(())
            },
            cx,
        );
        if let Some(s) = self.session() {
            s.ctx = None;
        }
    }

    /// A task box becomes a task of the calendar, tied to the page (ticking one ticks the other).
    pub fn block_to_task(&mut self, page: PageId, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.session().and_then(|s| s.library.block_menu.clone()) else {
            return;
        };
        let Some(b) = self
            .session()
            .and_then(|s| s.library.nodes.get(&page))
            .and_then(|n| n.doc.block(&id))
        else {
            return;
        };
        // Its day and its length asked first (D-154), then the box points at the task.
        let title = cleis_core::inline::parse(&b.text).text;
        self.page_task_form(page, &title, Some(id), window, cx);
    }

    /// A task of the calendar belonging to `page`: in the organization's calendar for a page of
    /// an organization, in the vault otherwise; for me.
    pub fn new_page_task(
        &mut self,
        page: PageId,
        title: &str,
        cx: &mut Context<Self>,
    ) -> Option<TaskId> {
        let space = self.session()?.library.nodes.get(&page)?.space;
        let org = self
            .session()
            .and_then(|s| s.org_of(space).map(|o| o.m.key()));
        let task_space = match org {
            Some(k) => self.ensure_calendar(&k, cx)?,
            None => self.session()?.vault.home_space(),
        };
        let s = self.session()?;
        let me = super::library::me(s, space);
        let k = cleis_core::Task {
            space: task_space,
            title: title.trim().to_owned(),
            page: Some(page),
            author: me,
            assignees: me
                .map(|m| vec![cleis_core::work::Person::Member(m)])
                .unwrap_or_default(),
            ..Default::default()
        };
        let id = k.id;
        // Remembered before it exists: Ctrl+Z in the calendar erases it (it was after, so
        // Ctrl+Z put it back as it was, 15/12/2026).
        self.remember(vec![], vec![id]);
        let s = self.session()?;
        if let Err(e) = s.vault.put_task(&k) {
            s.toast = Some(crate::trf!("Not saved: {}", e).into());
            return None;
        }
        s.agenda.tasks.push(k);
        cx.notify();
        Some(id)
    }

    /// The Tasks block's link: a task of the calendar searched, to be tied to the page.
    pub fn start_task_pick(&mut self, page: PageId, window: &mut Window, cx: &mut Context<Self>) {
        let st = cx.new(|cx| InputState::new(window, cx).placeholder(tr("Search the calendar")));
        st.update(cx, |i, cx| i.focus(window, cx));
        let sub = cx.subscribe_in(&st, window, |_, _, _: &InputEvent, _, cx| cx.notify());
        if let Some(s) = self.session() {
            s.library.task_pick = Some((page, st, sub));
        }
        cx.notify();
    }

    /// A task of the calendar tied to a page (it shows in its Tasks block).
    pub fn tie_task(&mut self, page: PageId, task: TaskId, cx: &mut Context<Self>) {
        self.remember(vec![], vec![task]);
        let Some(s) = self.session() else { return };
        s.library.task_pick = None;
        if let Some(k) = s.agenda.tasks.iter_mut().find(|k| k.id == task) {
            k.page = Some(page);
            k.updated = cleis_core::now();
            let k = k.clone();
            if let Err(e) = s.vault.put_task(&k) {
                s.toast = Some(crate::trf!("Not saved: {}", e).into());
            }
        }
        cx.notify();
    }

    /// The Tasks block's "+": the task form, its day and length asked for (D-154).
    pub fn start_page_task(&mut self, page: PageId, window: &mut Window, cx: &mut Context<Self>) {
        self.page_task_form(page, "", None, window, cx);
    }

    /// An empty page filled from a template.
    pub fn fill_from_template(
        &mut self,
        page: PageId,
        tpl: cleis_core::templates::Template,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let src = cleis_core::templates::build(tpl, PageId::new(), "", None, None, &|x| {
            crate::i18n::tr_dynamic(x)
        });
        self.fill_from_doc(page, &src, window, cx);
    }

    pub fn fill_from_own(
        &mut self,
        page: PageId,
        own: PageId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(src) = self
            .session()
            .and_then(|s| s.library.nodes.get(&own))
            .map(|n| n.doc.clone())
        else {
            return;
        };
        self.fill_from_doc(page, &src, window, cx);
    }

    fn fill_from_doc(
        &mut self,
        page: PageId,
        src: &cleis_core::library::PageDoc,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let blocks = src.blocks();
        let icon = src.meta_info().icon;
        self.lib_change(
            page,
            |d| {
                for b in &blocks {
                    d.insert(Place::End, b)?;
                }
                if d.meta_info().icon.is_none() && icon.is_some() {
                    d.set_icon(icon.as_deref())?;
                }
                Ok(())
            },
            cx,
        );
        self.make_missing_tables(page, cx);
        self.focus_first_block(page, window, cx);
    }
}

/// Every block of a list, those inside toggles and tabs included, in reading order.
/// Moves from a cell of a simple table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GridMove {
    /// Enter: the cell below, a new row under the last.
    Down,
    /// ↓: the cell below, out of the table under the last row.
    DownOut,
    Up,
    /// Tab: the next cell, a new row after the last.
    Next,
    Prev,
}

impl CleisApp {
    /// Moves out of a cell of a simple table; false when `block` is no cell (or ↑/↓ leave the
    /// table).
    pub fn grid_move(
        &mut self,
        page: PageId,
        block: &str,
        mv: GridMove,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some((g, r, c)) = self
            .session()
            .and_then(|s| s.library.nodes.get(&page))
            .and_then(|n| grid_pos(&n.blocks, block))
        else {
            return false;
        };
        let rows = g.children.len();
        let cols = g.children.get(r).map_or(1, |x| x.children.len());
        let cell = |r: usize, c: usize| {
            g.children
                .get(r)
                .and_then(|x| x.children.get(c))
                .map(|x| x.id.clone())
        };
        let to = match mv {
            GridMove::Down | GridMove::DownOut if r + 1 < rows => cell(r + 1, c),
            GridMove::Down => {
                let row = g.children[r].id.clone();
                self.grid_add_row(page, &g.id, Some(row), false, window, cx);
                return true;
            }
            GridMove::DownOut => return false,
            GridMove::Up if r > 0 => cell(r - 1, c),
            GridMove::Up => return false,
            GridMove::Next if c + 1 < cols => cell(r, c + 1),
            GridMove::Next if r + 1 < rows => cell(r + 1, 0),
            GridMove::Next => {
                let row = g.children[r].id.clone();
                self.grid_add_row(page, &g.id, Some(row), false, window, cx);
                return true;
            }
            GridMove::Prev if c > 0 => cell(r, c - 1),
            GridMove::Prev if r > 0 => cell(r - 1, cols.saturating_sub(1)),
            GridMove::Prev => return true,
        };
        if let Some(id) = to {
            if let Some(s) = self.session() {
                s.library.editing = None;
            }
            self.edit_block(
                page,
                &id,
                if mv == GridMove::Up { None } else { Some(0) },
                window,
                cx,
            );
        }
        true
    }

    /// A row in a simple table (beside `row`, or last), its first cell typed in.
    pub fn grid_add_row(
        &mut self,
        page: PageId,
        grid: &str,
        row: Option<String>,
        above: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let new = self.lib_change(page, |d| d.grid_add_row(grid, row.as_deref(), above), cx);
        let first = new.and_then(|r| {
            self.session()
                .and_then(|s| s.library.nodes.get(&page))
                .and_then(|n| n.doc.block(&r))
                .and_then(|r| r.children.first().map(|c| c.id.clone()))
        });
        if let Some(s) = self.session() {
            s.library.editing = None;
            s.ctx = None;
        }
        if let Some(c) = first {
            self.edit_block(page, &c, Some(0), window, cx);
        }
    }

    /// A column in a simple table at `at` (past the end: last).
    pub fn grid_add_col(
        &mut self,
        page: PageId,
        grid: &str,
        at: usize,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // The widths follow: a new column at its place, the default width.
        let widths = self
            .session()
            .and_then(|s| s.library.nodes.get(&page))
            .and_then(|n| n.doc.block(grid))
            .map(|g| {
                let cols = g
                    .children
                    .iter()
                    .map(|r| r.children.len())
                    .max()
                    .unwrap_or(1);
                let mut w = grid_widths(&g, cols);
                w.insert(at.min(w.len()), GRID_COL);
                w
            });
        self.lib_change(
            page,
            |d| {
                d.grid_add_col(grid, at)?;
                if let Some(w) = &widths {
                    let v = w
                        .iter()
                        .map(|w| (w.round() as i64).to_string())
                        .collect::<Vec<_>>()
                        .join(",");
                    d.set_view(grid, Some(&v))?;
                }
                Ok(())
            },
            cx,
        );
        if let Some(s) = self.session() {
            s.ctx = None;
        }
    }

    /// The menu of a cell: rows, columns, header.
    pub fn grid_action(
        &mut self,
        page: PageId,
        act: GridAct,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(cell) = self.session().and_then(|s| s.library.block_menu.clone()) else {
            return;
        };
        let Some((g, r, c)) = self
            .session()
            .and_then(|s| s.library.nodes.get(&page))
            .and_then(|n| grid_pos(&n.blocks, &cell))
        else {
            return;
        };
        let row = g.children[r].id.clone();
        match act {
            GridAct::RowAbove => self.grid_add_row(page, &g.id, Some(row), true, window, cx),
            GridAct::RowBelow => self.grid_add_row(page, &g.id, Some(row), false, window, cx),
            GridAct::ColLeft => self.grid_add_col(page, &g.id, c, window, cx),
            GridAct::ColRight => self.grid_add_col(page, &g.id, c + 1, window, cx),
            GridAct::DelRow => {
                if g.children.len() > 1 {
                    self.lib_change(page, |d| d.remove(&row), cx);
                } else {
                    self.lib_change(page, |d| d.remove(&g.id), cx);
                }
            }
            GridAct::DelCol => {
                let cols = g
                    .children
                    .iter()
                    .map(|r| r.children.len())
                    .max()
                    .unwrap_or(1);
                let mut w = grid_widths(&g, cols);
                if c < w.len() && w.len() > 1 {
                    w.remove(c);
                }
                let v = w
                    .iter()
                    .map(|w| (w.round() as i64).to_string())
                    .collect::<Vec<_>>()
                    .join(",");
                self.lib_change(
                    page,
                    |d| {
                        d.grid_remove_col(&g.id, c)?;
                        d.set_view(&g.id, Some(&v))
                    },
                    cx,
                );
            }
            GridAct::Header => {
                let on = !g.checked;
                self.lib_change(page, |d| d.set_checked(&g.id, on), cx);
            }
            GridAct::DelTable => {
                self.lib_change(page, |d| d.remove(&g.id), cx);
            }
        }
        if let Some(s) = self.session() {
            s.ctx = None;
            if !matches!(act, GridAct::RowAbove | GridAct::RowBelow) {
                s.library.editing = None;
            }
        }
        cx.notify();
    }
}

/// What the menu of a cell does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GridAct {
    RowAbove,
    RowBelow,
    ColLeft,
    ColRight,
    DelRow,
    DelCol,
    Header,
    DelTable,
}

/// Where a cell of a simple table is: the table, its row and column.
pub fn grid_pos(items: &[Block], cell: &str) -> Option<(Block, usize, usize)> {
    for b in items {
        if b.kind == BlockKind::Grid {
            for (r, row) in b.children.iter().enumerate() {
                if let Some(c) = row.children.iter().position(|x| x.id == cell) {
                    return Some((b.clone(), r, c));
                }
            }
        }
        if let Some(f) = grid_pos(&b.children, cell) {
            return Some(f);
        }
        for t in &b.tabs {
            if let Some(f) = grid_pos(&t.children, cell) {
                return Some(f);
            }
        }
    }
    None
}

/// A simple table (D-153): its cells typed in like any text, a header row, "+" to add a row
/// or a column, right-click for the rest.
/// Widths of a simple table's columns (kept in its `view`, D-154), 180 px each by default.
pub fn grid_widths(b: &Block, cols: usize) -> Vec<f32> {
    let saved: Vec<f32> = b
        .view
        .as_deref()
        .unwrap_or("")
        .split(',')
        .filter_map(|x| x.trim().parse().ok())
        .collect();
    (0..cols)
        .map(|i| saved.get(i).copied().unwrap_or(GRID_COL).clamp(60., 900.))
        .collect()
}

const GRID_COL: f32 = 180.;

fn grid_block(
    s: &Session,
    page: PageId,
    b: &Block,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> AnyElement {
    let gid = b.id.clone();
    let cols = b
        .children
        .iter()
        .map(|r| r.children.len())
        .max()
        .unwrap_or(1);
    let mut widths = grid_widths(b, cols);
    // A column being widened: its width as dragged.
    if let Some((p, g, c, _, _, w)) = &s.library.grid_resize
        && *p == page
        && *g == gid
        && let Some(x) = widths.get_mut(*c)
    {
        *x = *w;
    }
    // A page in full width (08/12/2026): the columns stretch to the width given, kept as
    // they are while one is being widened.
    let wide = s.library.nodes.get(&page).is_some_and(|n| n.meta.wide);
    let room = s.library.grid_fit.borrow().get(&gid).copied().unwrap_or(0.) - 20.;
    let sum: f32 = widths.iter().sum();
    if wide && s.library.grid_resize.is_none() && sum > 0. && room > sum {
        let k = room / sum;
        for w in &mut widths {
            *w *= k;
        }
    }
    let group: SharedString = format!("grid-{gid}-g").into();
    let mut table = div()
        .flex()
        .flex_col()
        .flex_none()
        .border_1()
        .border_color(t.line_strong)
        .rounded(RADIUS_SM);
    for (ri, row) in b.children.iter().enumerate() {
        let header = b.checked && ri == 0;
        let mut line = div()
            .id(SharedString::from(format!("grid-line-{gid}-{ri}")))
            .flex()
            .when(ri > 0, |d| d.border_t_1().border_color(t.line_strong))
            .when(header, |d| d.bg(t.surface))
            .when(!header, |d| {
                d.hover(|d| d.bg(t.surface_hover.opacity(super::lib_table::ROW_HOVER)))
            });
        for (ci, w) in widths.iter().enumerate() {
            let cell = row.children.get(ci);
            let editing = cell.is_some_and(|c| {
                s.library
                    .editing
                    .as_ref()
                    .is_some_and(|e| e.page == page && e.block == c.id)
            });
            let body: AnyElement = match cell {
                Some(c) => text_view(
                    s,
                    page,
                    c,
                    editing,
                    14.,
                    if header { W_STRONG } else { FontWeight(400.) },
                    None,
                    t,
                    cx,
                ),
                None => div().into_any_element(),
            };
            let cid = cell.map(|c| c.id.clone()).unwrap_or_default();
            let (w, all) = (*w, widths.clone());
            let gid2 = gid.clone();
            line = line.child(
                div()
                    .id(SharedString::from(format!("grid-cell-{gid}-{ri}-{ci}")))
                    .relative()
                    .w(px(w))
                    .flex_none()
                    .px(px(8.))
                    .py(px(4.))
                    .when(ci > 0, |d| d.border_l_1().border_color(t.line_strong))
                    .when(editing, |d| d.bg(t.surface_hover))
                    .when(!editing, |d| d.hover(|d| d.bg(t.surface_hover)))
                    .child(body)
                    .on_mouse_down(MouseButton::Right, {
                        let cid = cid.clone();
                        cx.listener(move |this, ev: &gpui_kit::MouseDownEvent, window, cx| {
                            cx.stop_propagation();
                            this.open_block_menu(page, &cid, ev.position, window, cx)
                        })
                    })
                    // Its right edge, dragged: the column's width (D-154).
                    .child(
                        div()
                            .id(SharedString::from(format!("grid-edge-{gid}-{ri}-{ci}")))
                            .absolute()
                            .top_0()
                            .bottom_0()
                            .right(px(-3.))
                            .w(px(6.))
                            .cursor_col_resize()
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, ev: &gpui_kit::MouseDownEvent, _, cx| {
                                    cx.stop_propagation();
                                    if let Some(s) = this.session() {
                                        s.library.grid_resize = Some((
                                            page,
                                            gid2.clone(),
                                            ci,
                                            f32::from(ev.position.x),
                                            all.clone(),
                                            w,
                                        ));
                                    }
                                    cx.notify();
                                }),
                            ),
                    )
                    .test_support(),
            );
        }
        table = table.child(line);
    }
    let add = |id: String, tip: &'static str, horizontal: bool, cx: &mut Context<CleisApp>| {
        let gid = gid.clone();
        div()
            .id(SharedString::from(id))
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .rounded(RADIUS_SM)
            .cursor_pointer()
            .bg(t.surface)
            .hover(|d| d.bg(t.surface_hover))
            .invisible()
            .group_hover(group.clone(), |d| d.visible())
            .child(icon("plus", 12., t.text_muted))
            .tooltip(move |window, cx| {
                gpui_kit::component::tooltip::Tooltip::new(tr(tip)).build(window, cx)
            })
            .on_click(cx.listener(move |this, _, window, cx| {
                if horizontal {
                    this.grid_add_col(page, &gid, usize::MAX, window, cx);
                } else {
                    this.grid_add_row(page, &gid, None, false, window, cx);
                }
            }))
            .test_support()
    };
    let total: f32 = widths.iter().sum::<f32>() + 2.;
    let fit = s.library.grid_fit.clone();
    let key = gid.clone();
    div()
        .id(SharedString::from(format!("grid-scroll-{}", b.id)))
        .group(group.clone())
        .relative()
        .w_full()
        // Its width measured for the stretch above.
        .child(
            gpui_kit::canvas(
                move |b, window, _| {
                    let w = f32::from(b.size.width);
                    let mut m = fit.borrow_mut();
                    if m.get(&key).is_none_or(|o| (o - w).abs() > 1.) {
                        m.insert(key.clone(), w);
                        window.refresh();
                    }
                },
                |_, _, _, _| {},
            )
            .absolute()
            .top_0()
            .left_0()
            .size_full(),
        )
        .overflow_x_scroll()
        .restrict_scroll_to_axis()
        .flex()
        .flex_col()
        .gap(px(2.))
        .child(
            div()
                .flex()
                .gap(px(2.))
                .child(table)
                .child(add(format!("grid-add-col-{}", b.id), "Add a column", true, cx).w(px(16.))),
        )
        .child(
            add(format!("grid-add-row-{}", b.id), "Add a row", false, cx)
                .h(px(16.))
                .w(px(total)),
        )
        .into_any_element()
}

/// The blocks of `sel`, in their order, without those inside another of them.
pub fn selected_in(items: &[Block], sel: &[String]) -> Vec<Block> {
    fn walk(items: &[Block], sel: &[String], out: &mut Vec<Block>) {
        for b in items {
            if sel.contains(&b.id) {
                out.push(b.clone());
            } else {
                walk(&b.children, sel, out);
                for t in &b.tabs {
                    walk(&t.children, sel, out);
                }
            }
        }
    }
    let mut out = vec![];
    walk(items, sel, &mut out);
    out
}

pub fn flatten(items: &[Block]) -> Vec<&Block> {
    let mut v = vec![];
    for b in items {
        v.push(b);
        if !b.collapsed {
            v.extend(flatten(&b.children));
        }
        for t in &b.tabs {
            v.extend(flatten(&t.children));
        }
    }
    v
}

// ---------- the bar over a selection (D-153, as in Notion) ----------

/// Kinds a selection's block can turn into, from the bar.
const TURN_INTO: &[BlockKind] = &[
    BlockKind::Text,
    BlockKind::H1,
    BlockKind::H2,
    BlockKind::H3,
    BlockKind::Task,
    BlockKind::Bullet,
    BlockKind::Number,
    BlockKind::Toggle,
    BlockKind::Quote,
    BlockKind::Callout,
    BlockKind::Code,
];

fn kind_name(k: BlockKind) -> &'static str {
    KINDS
        .iter()
        .find(|x| x.0 == Pick::Kind(k))
        .map(|x| x.1)
        .unwrap_or("Text")
}

fn kind_icon(k: BlockKind) -> &'static str {
    KINDS
        .iter()
        .find(|x| x.0 == Pick::Kind(k))
        .map(|x| x.2)
        .unwrap_or("text")
}

/// Over the text selected in the block typed in: turn into, link, bold, italic, underline,
/// struck, code, colour.
pub fn text_bar(s: &Session, t: &Tokens, cx: &mut Context<CleisApp>) -> Option<AnyElement> {
    use cleis_core::inline::Mark;
    let e = s.library.editing.as_ref()?;
    let b = s.library.nodes.get(&e.page)?.doc.block(&e.block)?;
    if b.kind == BlockKind::Code || s.library.slash.is_some() {
        return None;
    }
    let st = e.input.read(cx);
    let sel = st.selected_range();
    if sel.is_empty() {
        return None;
    }
    let at = st.range_to_bounds(&(sel.start..sel.start))?;
    let rich = &e.rich;
    let page = e.page;
    let btn = |id: &str, active: bool| {
        div()
            .id(SharedString::from(format!("tb-{id}")))
            .h(px(28.))
            .min_w(px(28.))
            .px(px(6.))
            .flex()
            .items_center()
            .justify_center()
            .gap(px(4.))
            .rounded(RADIUS_SM)
            .cursor_pointer()
            .when(active, |d| d.text_color(t.accent_text).bg(t.accent_soft))
            .hover(|d| d.bg(t.surface_hover))
    };
    let mark_btn = |id: &str,
                    label: &'static str,
                    mark: Mark,
                    tip: &'static str,
                    cx: &mut Context<CleisApp>| {
        let on = rich.has(sel.clone(), &mark);
        let mut g = div().child(label);
        g = match mark {
            Mark::Bold => g.font_weight(W_STRONG),
            Mark::Italic => g.italic(),
            Mark::Underline => g.underline(),
            Mark::Strike => g.line_through(),
            _ => g,
        };
        btn(id, on)
            .font_weight(W_STRONG)
            .child(g)
            .tooltip(move |window, cx| {
                gpui_kit::component::tooltip::Tooltip::new(tr(tip)).build(window, cx)
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    this.apply_mark(mark.clone(), window, cx);
                }),
            )
            .test_support()
    };
    let sep = || div().w(px(1.)).h(px(18.)).mx(px(2.)).bg(t.line);
    let open = s.library.text_menu;
    let menu_btn = |id: &str, which: TextMenu, cx: &mut Context<CleisApp>| {
        btn(id, open == Some(which)).on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, _, window, cx| {
                cx.stop_propagation();
                this.open_text_menu(which, window, cx);
            }),
        )
    };
    let mut bar = div()
        .id("lib-text-bar")
        .occlude()
        .h(px(36.))
        .px(px(4.))
        .flex()
        .items_center()
        .gap(px(1.))
        .bg(t.surface_raised)
        .border_1()
        .border_color(t.line_strong)
        .rounded(RADIUS_MD)
        .shadow_lg()
        .text_size(TEXT_SM)
        .text_color(t.text);
    if open == Some(TextMenu::Link)
        && let Some((input, _)) = &s.library.link_input
    {
        bar = bar
            .w(px(360.))
            .child(div().px(px(4.)).child(icon("link", 14., t.text_muted)))
            .child(
                div()
                    .flex_1()
                    .child(gpui_kit::component::input::Input::new(input).appearance(false)),
            )
            .child(
                btn("link-remove", false)
                    .child(icon("x", 13., t.text_muted))
                    .tooltip(|window, cx| {
                        gpui_kit::component::tooltip::Tooltip::new(tr("Remove the link"))
                            .build(window, cx)
                    })
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, window, cx| {
                            cx.stop_propagation();
                            this.apply_mark(Mark::Link(None), window, cx);
                            if let Some(s) = this.session() {
                                s.library.text_menu = None;
                                s.library.link_input = None;
                            }
                        }),
                    )
                    .test_support(),
            );
    } else {
        bar = bar
            .child(
                menu_btn("turn", TextMenu::TurnInto, cx)
                    .child(kind_name(b.kind).pipe_tr())
                    .child(icon("chevron", 12., t.text_muted))
                    .test_support(),
            )
            .child(sep())
            .child(
                menu_btn("link", TextMenu::Link, cx)
                    .child(icon("link", 14., t.text))
                    .tooltip(|window, cx| {
                        gpui_kit::component::tooltip::Tooltip::new(tr("Link · Ctrl+K"))
                            .build(window, cx)
                    })
                    .test_support(),
            )
            .child(sep())
            .child(mark_btn("bold", "B", Mark::Bold, "Bold · Ctrl+B", cx))
            .child(mark_btn("italic", "i", Mark::Italic, "Italic · Ctrl+I", cx))
            .child(mark_btn(
                "underline",
                "U",
                Mark::Underline,
                "Underline · Ctrl+U",
                cx,
            ))
            .child(mark_btn(
                "strike",
                "S",
                Mark::Strike,
                "Strikethrough · Ctrl+Shift+S",
                cx,
            ))
            .child(
                btn("code", rich.has(sel.clone(), &Mark::Code))
                    .child(icon("code", 14., t.text))
                    .tooltip(|window, cx| {
                        gpui_kit::component::tooltip::Tooltip::new(tr("Code · Ctrl+E"))
                            .build(window, cx)
                    })
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, window, cx| {
                            cx.stop_propagation();
                            this.apply_mark(Mark::Code, window, cx);
                        }),
                    )
                    .test_support(),
            )
            .child(sep())
            .child(
                menu_btn("size", TextMenu::Size, cx)
                    .child(icon("textSize", 15., t.text))
                    .child(icon("chevron", 12., t.text_muted))
                    .tooltip(|window, cx| {
                        gpui_kit::component::tooltip::Tooltip::new(tr("Text size"))
                            .build(window, cx)
                    })
                    .test_support(),
            )
            .child(
                menu_btn("color", TextMenu::Color, cx)
                    .child(div().font_weight(W_STRONG).underline().child("A"))
                    .child(icon("chevron", 12., t.text_muted))
                    .tooltip(|window, cx| {
                        gpui_kit::component::tooltip::Tooltip::new(tr("Colour")).build(window, cx)
                    })
                    .test_support(),
            );
    }
    // The list under the bar.
    let under: Option<Div> = match open {
        Some(TextMenu::TurnInto) => {
            let mut m = menu_box(t).relative().w(px(220.));
            for k in TURN_INTO {
                let k = *k;
                m = m.child(
                    menu_item(
                        format!("tb-turn-{}", k.key()),
                        t,
                        Some(kind_icon(k)),
                        kind_name(k),
                        false,
                    )
                    .when(k == b.kind, |d| d.text_color(t.accent_text))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, window, cx| {
                            cx.stop_propagation();
                            this.turn_typed_block(page, k, window, cx);
                        }),
                    )
                    .test_support(),
                );
            }
            Some(m)
        }
        Some(TextMenu::Color) => {
            let swatch = |id: String,
                          bgc: Option<gpui_kit::Hsla>,
                          fg: gpui_kit::Hsla,
                          mark: Mark,
                          name: &'static str,
                          cx: &mut Context<CleisApp>| {
                div()
                    .id(SharedString::from(id))
                    .h(px(28.))
                    .px(px(6.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .rounded(RADIUS_SM)
                    .cursor_pointer()
                    .hover(|d| d.bg(t.surface_hover))
                    .child(
                        div()
                            .size(px(20.))
                            .rounded(RADIUS_SM)
                            .border_1()
                            .border_color(t.line)
                            .when_some(bgc, |d, c| d.bg(c))
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_color(fg)
                            .font_weight(W_STRONG)
                            .child("A"),
                    )
                    .child(tr(name))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, window, cx| {
                            cx.stop_propagation();
                            this.apply_mark(mark.clone(), window, cx);
                            if let Some(s) = this.session() {
                                s.library.text_menu = None;
                            }
                        }),
                    )
                    .test_support()
            };
            const NAMES: [&str; 9] = [
                "Gray", "Brown", "Orange", "Yellow", "Green", "Blue", "Purple", "Pink", "Red",
            ];
            let head = |x: &'static str| {
                div()
                    .px(px(8.))
                    .pt(px(6.))
                    .pb(px(2.))
                    .text_size(TEXT_XS)
                    .font_weight(W_STRONG)
                    .text_color(t.text_muted)
                    .child(tr(x))
            };
            let mut m = menu_box(t)
                .relative()
                .w(px(220.))
                .max_h(px(420.))
                .id("tb-colors")
                .overflow_y_scroll()
                .child(head("Text colour"))
                .child(swatch(
                    "tb-color-0".into(),
                    None,
                    t.text,
                    Mark::Color(0),
                    "Default",
                    cx,
                ));
            for (i, n) in NAMES.iter().enumerate() {
                let k = i as u8 + 1;
                m = m.child(swatch(
                    format!("tb-color-{k}"),
                    None,
                    text_tone(t, k),
                    Mark::Color(k),
                    n,
                    cx,
                ));
            }
            m = m.child(head("Background")).child(swatch(
                "tb-bg-0".into(),
                None,
                t.text,
                Mark::Bg(0),
                "Default",
                cx,
            ));
            for (i, n) in NAMES.iter().enumerate() {
                let k = i as u8 + 1;
                m = m.child(swatch(
                    format!("tb-bg-{k}"),
                    Some(back_tone(t, k)),
                    t.text,
                    Mark::Bg(k),
                    n,
                    cx,
                ));
            }
            Some(div().child(m))
        }
        // Mockup 75b: each size written at its size, the block's own ticked.
        Some(TextMenu::Size) => {
            let now = rich.style_at(0).size;
            let mut m = menu_box(t).relative().w(px(210.)).child(
                div()
                    .px(px(8.))
                    .pt(px(6.))
                    .pb(px(2.))
                    .text_size(TEXT_XS)
                    .font_weight(W_STRONG)
                    .text_color(t.text_muted)
                    .child(tr("Text size")),
            );
            for (k, name, px_size) in [
                (1u8, "Small", 13.),
                (0, "Default", 15.),
                (2, "Large", 18.),
                (3, "Extra large", 22.),
            ] {
                m = m.child(
                    div()
                        .id(SharedString::from(format!("tb-size-{k}")))
                        .min_h(px(30.))
                        .px(px(8.))
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .rounded(RADIUS_SM)
                        .cursor_pointer()
                        .hover(|d| d.bg(t.surface_hover))
                        .child(
                            div()
                                .w(px(14.))
                                .when(now == k, |d| d.child(icon("check", 13., t.text))),
                        )
                        .child(div().flex_1().text_size(px(px_size)).child(tr(name)))
                        .child(
                            div()
                                .text_size(TEXT_XS)
                                .text_color(t.text_faint)
                                .child(format!("{px_size}")),
                        )
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, window, cx| {
                                cx.stop_propagation();
                                this.block_text_size(k, window, cx);
                            }),
                        )
                        .test_support(),
                );
            }
            Some(div().child(m))
        }
        _ => None,
    };
    // Over the selection, as in the other editors; on the first line it may cover the
    // title for as long as the text is selected (checked 02/12/2026, D-183: under it, it
    // covered the next line instead).
    // Audit of 09/12 (point 13): on the page's first block, the title is just above: the bar
    // goes under the selected line instead of over the title.
    let first = s
        .library
        .nodes
        .get(&e.page)
        .and_then(|n| n.blocks.first())
        .is_some_and(|f| f.id == e.block);
    let pos = if first {
        gpui_kit::point(at.origin.x - px(8.), at.origin.y + at.size.height + px(8.))
    } else {
        gpui_kit::point(at.origin.x - px(8.), at.origin.y - px(44.))
    };
    Some(
        gpui_kit::deferred(
            gpui_kit::anchored()
                .position(pos)
                .snap_to_window_with_margin(px(8.))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(4.))
                        .child(menu_in("lib-text-bar-in", div().child(bar.test_support())))
                        .when_some(under, |d, u| d.child(crate::ui::drop_in(div().child(u)))),
                ),
        )
        .with_priority(2)
        .into_any_element(),
    )
}

trait TrPipe {
    fn pipe_tr(self) -> SharedString;
}

impl TrPipe for &'static str {
    fn pipe_tr(self) -> SharedString {
        tr(self).into()
    }
}

impl CleisApp {
    pub fn grid_resize_move(&mut self, x: f32, cx: &mut Context<Self>) {
        let Some(r) = self.session().and_then(|s| s.library.grid_resize.as_mut()) else {
            return;
        };
        let base = r.4.get(r.2).copied().unwrap_or(GRID_COL);
        r.5 = (base + x - r.3).clamp(60., 900.);
        cx.notify();
    }

    /// The edge let go: the widths are kept with the table.
    pub fn grid_resize_end(&mut self, cx: &mut Context<Self>) {
        let Some((page, grid, c, _, mut widths, w)) =
            self.session().and_then(|s| s.library.grid_resize.take())
        else {
            return;
        };
        if let Some(x) = widths.get_mut(c) {
            *x = w;
        }
        let v = widths
            .iter()
            .map(|w| (w.round() as i64).to_string())
            .collect::<Vec<_>>()
            .join(",");
        self.lib_change(page, |d| d.set_view(&grid, Some(&v)), cx);
    }

    /// A page dropped in another: a link block to it, under `after` (or last).
    pub fn drop_page_link(
        &mut self,
        page: PageId,
        after: Option<String>,
        dragged: PageId,
        cx: &mut Context<Self>,
    ) {
        if let Some(s) = self.session() {
            s.library.drop_on = None;
        }
        if dragged == page {
            return;
        }
        let mut b = Block::new(BlockKind::Link, "");
        b.target = Some(Target::Page(dragged).key());
        let place = match after {
            Some(a) => Place::After(a),
            None => Place::End,
        };
        self.lib_change(page, |d| d.insert(place, &b), cx);
        cx.notify();
    }

    fn select_all_blocks_if_whole(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some((_, _, input)) = self.editing_of() else {
            return false;
        };
        let (r, len) = {
            let st = input.read(cx);
            (st.selected_range(), st.value().len())
        };
        if r.start == 0 && r.end == len {
            self.select_all_blocks(window, cx);
            return true;
        }
        false
    }

    /// Every block of the open page selected (Ctrl+A twice): Delete, Ctrl+C, Ctrl+X and a drag
    /// act on them.
    pub fn select_all_blocks(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let Some(page) = s.library.open else {
            return;
        };
        let all: Vec<String> = s
            .library
            .nodes
            .get(&page)
            .map(|n| n.blocks.iter().map(|b| b.id.clone()).collect())
            .unwrap_or_default();
        self.stop_editing(cx);
        let Some(s) = self.session() else { return };
        s.library.text_menu = None;
        s.library.select_anchor = all.first().cloned();
        s.library.blocks_selected = all;
        let f = s.main_focus.clone();
        window.focus(&f, cx);
        cx.notify();
    }

    /// A click on a block's handle, as in Notion: that block selected; with Shift, every block
    /// from the one clicked before; with Ctrl (Cmd), it is added or taken away (D-155).
    pub fn click_handle(
        &mut self,
        page: PageId,
        block: &str,
        m: gpui_kit::Modifiers,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.stop_editing(cx);
        let Some(s) = self.session() else { return };
        s.library.text_menu = None;
        let toggle = if cfg!(target_os = "macos") {
            m.platform
        } else {
            m.control
        };
        let order: Vec<String> = s
            .library
            .nodes
            .get(&page)
            .map(|n| flatten(&n.blocks).iter().map(|b| b.id.clone()).collect())
            .unwrap_or_default();
        let sel = &mut s.library.blocks_selected;
        let anchor = s.library.select_anchor.clone();
        if m.shift
            && let Some(a) = anchor.filter(|a| order.contains(a))
        {
            let i = order.iter().position(|x| x == &a).unwrap_or(0);
            let j = order.iter().position(|x| x == block).unwrap_or(i);
            let (lo, hi) = (i.min(j), i.max(j));
            *sel = order[lo..=hi].to_vec();
        } else if toggle {
            if let Some(i) = sel.iter().position(|x| x == block) {
                sel.remove(i);
            } else {
                sel.push(block.to_owned());
            }
            s.library.select_anchor = Some(block.to_owned());
        } else {
            *sel = vec![block.to_owned()];
            s.library.select_anchor = Some(block.to_owned());
        }
        let f = s.main_focus.clone();
        window.focus(&f, cx);
        cx.notify();
    }

    /// The blocks selected on a page, in their order, without those inside another selected.
    pub fn selected_blocks(&mut self, page: PageId) -> Vec<Block> {
        self.session()
            .and_then(|s| {
                let n = s.library.nodes.get(&page)?;
                Some(selected_in(&n.blocks, &s.library.blocks_selected))
            })
            .unwrap_or_default()
    }

    /// Keys on the blocks selected; false when none are.
    pub fn selected_blocks_key(
        &mut self,
        k: &gpui_kit::Keystroke,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(s) = self.session() else {
            return false;
        };
        let Some(page) = s
            .library
            .open
            .filter(|_| !s.library.blocks_selected.is_empty())
        else {
            return false;
        };
        let m = &k.modifiers;
        let cmd = if cfg!(target_os = "macos") {
            m.platform
        } else {
            m.control
        };
        let blocks = self.selected_blocks(page);
        let Some(s) = self.session() else {
            return false;
        };
        match (k.key.as_str(), cmd) {
            ("c" | "x", true) => {
                let md = cleis_core::library::blocks_markdown_with(&blocks, &|b| {
                    super::lib_blocks::export_lines(s, page, b)
                });
                s.library.clip = Some((md.clone(), blocks.clone()));
                cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(md));
                if k.key == "x" {
                    self.remove_blocks(page, &blocks, cx);
                }
                true
            }
            ("backspace" | "delete", false) => {
                self.remove_blocks(page, &blocks, cx);
                true
            }
            // Blocks copied here come back as they were, after the last one selected.
            ("v", true) => {
                let text = cx.read_from_clipboard().and_then(|c| c.text());
                let after = blocks.last().map(|b| b.id.clone());
                match (text, after) {
                    (Some(t), Some(after)) => self.paste_clip(page, &t, after, false, window, cx),
                    _ => false,
                }
            }
            ("escape", false) => {
                s.library.blocks_selected.clear();
                cx.notify();
                true
            }
            // As in Notion (D-155): Ctrl+D duplicates, Ctrl+Shift+arrows move them, the
            // arrows go to the block beside (Shift: the selection grows), Enter types in it.
            ("d", true) | ("up" | "down", true) if k.key == "d" || m.shift => {
                if let Some(first) = blocks.first() {
                    s.library.block_menu = Some(first.id.clone());
                }
                if k.key == "d" {
                    self.block_duplicate(page, cx);
                } else {
                    self.block_nudge(page, k.key == "down", cx);
                }
                if let Some(s) = self.session() {
                    s.library.block_menu = None;
                }
                cx.notify();
                true
            }
            ("up" | "down", false) => {
                let down = k.key == "down";
                let order: Vec<String> = s
                    .library
                    .nodes
                    .get(&page)
                    .map(|n| flatten(&n.blocks).iter().map(|b| b.id.clone()).collect())
                    .unwrap_or_default();
                let edge = if down { blocks.last() } else { blocks.first() };
                let Some(i) = edge.and_then(|b| order.iter().position(|x| *x == b.id)) else {
                    return true;
                };
                let j = if down {
                    (i + 1).min(order.len().saturating_sub(1))
                } else {
                    i.saturating_sub(1)
                };
                let next = order[j].clone();
                if m.shift {
                    if !s.library.blocks_selected.contains(&next) {
                        s.library.blocks_selected.push(next);
                    }
                } else {
                    s.library.blocks_selected = vec![next.clone()];
                    s.library.select_anchor = Some(next);
                }
                cx.notify();
                true
            }
            ("enter", false) => {
                let Some(first) = blocks.first().map(|b| b.id.clone()) else {
                    return false;
                };
                s.library.blocks_selected.clear();
                let has_text = blocks.first().is_some_and(|b| b.kind.has_text());
                if has_text {
                    self.edit_block(page, &first, None, window, cx);
                }
                true
            }
            ("a", true) => false,
            _ => {
                // Anything else ends the selection.
                if !m.shift || cmd {
                    s.library.blocks_selected.clear();
                    cx.notify();
                }
                false
            }
        }
    }

    fn remove_blocks(&mut self, page: PageId, blocks: &[Block], cx: &mut Context<Self>) {
        let ids: Vec<String> = blocks.iter().map(|b| b.id.clone()).collect();
        self.lib_change(
            page,
            |d| {
                for id in &ids {
                    d.remove(id)?;
                }
                Ok(())
            },
            cx,
        );
        if let Some(s) = self.session() {
            s.library.blocks_selected.clear();
        }
        cx.notify();
    }

    /// Opens a list of the bar over a selection (again: closes it).
    pub fn open_text_menu(&mut self, which: TextMenu, window: &mut Window, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        if s.library.text_menu == Some(which) {
            s.library.text_menu = None;
            s.library.link_input = None;
            cx.notify();
            return;
        }
        s.library.text_menu = Some(which);
        if which == TextMenu::Link {
            let Some(e) = s.library.editing.as_ref() else {
                return;
            };
            let sel = e.input.read(cx).selected_range();
            if sel.is_empty() {
                s.library.text_menu = None;
                return;
            }
            let now = e
                .rich
                .runs()
                .into_iter()
                .find(|r| r.range.start <= sel.start && sel.start < r.range.end)
                .and_then(|r| r.link)
                .unwrap_or_default();
            let input = cx
                .new(|cx| InputState::new(window, cx).placeholder(tr("Paste a link, then Enter")));
            input.update(cx, |i, cx| {
                i.set_value(now, window, cx);
                i.focus(window, cx);
            });
            let sub = cx.subscribe_in(
                &input,
                window,
                |this, input, ev: &InputEvent, window, cx| match ev {
                    // Each address typed applies at once; Enter only closes (D-155).
                    InputEvent::Change => {
                        let url = link_address(input.read(cx).value().as_ref());
                        this.mark_selection(cleis_core::inline::Mark::Link(url), false, window, cx);
                    }
                    InputEvent::PressEnter { .. } => {
                        if let Some(s) = this.session() {
                            s.library.text_menu = None;
                            s.library.link_input = None;
                        }
                        if let Some((_, _, input)) = this.editing_of() {
                            input.update(cx, |i, cx| i.focus(window, cx));
                        }
                        cx.notify();
                    }
                    _ => {}
                },
            );
            s.library.link_input = Some((input, sub));
        }
        cx.notify();
    }

    /// The bar's Turn into: the block typed in becomes another kind, the box stays.
    fn turn_typed_block(
        &mut self,
        page: PageId,
        k: BlockKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((_, block, input)) = self.editing_of() else {
            return;
        };
        let sel = input.read(cx).selected_range();
        self.lib_change(page, |d| d.set_kind(&block, k), cx);
        if let Some(s) = self.session() {
            s.library.editing = None;
            s.library.text_menu = None;
        }
        self.edit_block(page, &block, Some(sel.end), window, cx);
    }
}

/// The kind of the block whose children hold `id` (None at the page's top).
/// The toggle whose content holds the block `id` directly.
fn owner_toggle(blocks: &[Block], id: &str) -> Option<String> {
    for b in blocks {
        if b.kind == BlockKind::Toggle && b.children.iter().any(|c| c.id == id) {
            return Some(b.id.clone());
        }
        if let Some(t) = owner_toggle(&b.children, id) {
            return Some(t);
        }
    }
    None
}

fn owner_kind(blocks: &[Block], id: &str) -> Option<BlockKind> {
    for b in blocks {
        if b.children.iter().any(|c| c.id == id) {
            return Some(b.kind);
        }
        if let Some(k) = owner_kind(&b.children, id) {
            return Some(k);
        }
    }
    None
}
