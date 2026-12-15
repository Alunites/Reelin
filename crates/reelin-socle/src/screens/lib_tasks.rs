//! The Tasks block of a page (mockup 72b, 10/12/2026): a project's tasks laid out like My Tasks
//! (groups Overdue, This week, Later, No date, Done folded at the bottom), their subtasks
//! unfolded in place, filters (To do / Done / All, a person, a date). On a page that holds or
//! shows project tables, the tasks of all their projects.

use crate::app::{CleisApp, Session};
use crate::i18n::tr;
use crate::theme::*;
use crate::ui::*;
use cleis_core::library::{Block, BlockKind, NodeKind, Target};
use cleis_core::work::{self, Person, Subtask, Task};
use cleis_core::{PageId, TaskId};
use gpui_kit::TestSupportExt;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, Div, Entity, SharedString, Subscription, Window, div, px};
use std::collections::BTreeSet;

/// What the Tasks block shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TaskShow {
    #[default]
    ToDo,
    Done,
    All,
}

/// The dates kept.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TaskWhen {
    #[default]
    Any,
    Late,
    Week,
    NoDate,
}

impl TaskWhen {
    const ALL: [TaskWhen; 4] = [
        TaskWhen::Any,
        TaskWhen::Late,
        TaskWhen::Week,
        TaskWhen::NoDate,
    ];
    fn label(self) -> &'static str {
        match self {
            TaskWhen::Any => "Any date",
            TaskWhen::Late => "Overdue",
            TaskWhen::Week => "This week",
            TaskWhen::NoDate => "No date",
        }
    }
    fn key(self) -> &'static str {
        match self {
            TaskWhen::Any => "any",
            TaskWhen::Late => "late",
            TaskWhen::Week => "week",
            TaskWhen::NoDate => "none",
        }
    }
}

/// The filter menu open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaskMenu {
    Who,
    When,
}

/// The Tasks blocks' state (one for all pages).
#[derive(Default)]
pub struct TasksUi {
    pub show: TaskShow,
    /// Whose tasks (`None`: everyone's).
    pub who: Option<Person>,
    pub when: TaskWhen,
    pub menu: Option<(PageId, TaskMenu)>,
    /// The tasks whose subtasks are unfolded.
    pub open: BTreeSet<TaskId>,
    /// The Done group unfolded (To do shown).
    pub done_open: bool,
    /// The box adding a subtask to a task.
    pub sub_box: Option<(TaskId, Entity<InputState>, Subscription)>,
}

/// The pages whose tasks a Tasks block lists: the page's own and, on a page that holds or
/// shows project tables, every project of these tables (10/12/2026).
pub fn task_pages(s: &Session, page: PageId) -> BTreeSet<PageId> {
    let lib = &s.library;
    fn shown(bs: &[Block], out: &mut BTreeSet<PageId>) {
        for b in bs {
            if b.kind == BlockKind::TableView
                && let Some(Target::Page(p)) = b.target.as_deref().and_then(Target::parse)
            {
                out.insert(p);
            }
            shown(&b.children, out);
            for tab in &b.tabs {
                shown(&tab.children, out);
            }
        }
    }
    let mut tables = BTreeSet::new();
    if let Some(n) = lib.nodes.get(&page) {
        shown(&n.blocks, &mut tables);
    }
    let under = |mut id: PageId| {
        for _ in 0..64 {
            match lib.nodes.get(&id).and_then(|n| n.meta.parent) {
                Some(p) if p == page => return true,
                Some(p) => id = p,
                None => return false,
            }
        }
        false
    };
    for (id, n) in &lib.nodes {
        if n.meta.kind == NodeKind::Table && under(*id) {
            tables.insert(*id);
        }
    }
    tables.retain(|t| {
        lib.nodes.get(t).is_some_and(|n| {
            n.meta.kind == NodeKind::Table && n.meta.trashed.is_none() && n.meta.projects
        })
    });
    let mut out = BTreeSet::from([page]);
    if !tables.is_empty() {
        for (id, n) in &lib.nodes {
            if n.meta.trashed.is_none() && n.meta.parent.is_some_and(|p| tables.contains(&p)) {
                out.insert(*id);
            }
        }
    }
    // Mockup 82c: a project's tasks are those of every row with its number.
    let mut more = vec![];
    for p in &out {
        more.extend(super::page_blocks::same_project(s, *p).into_iter().skip(1));
    }
    out.extend(more);
    out
}

/// Who a task is for: its assignees, or its author when it has none (D-144).
fn whose(k: &Task) -> Vec<Person> {
    if k.assignees.is_empty() {
        k.author.map(Person::Member).into_iter().collect()
    } else {
        k.assignees.clone()
    }
}

fn me(s: &Session, page: PageId) -> Option<Person> {
    let space = s.library.nodes.get(&page).map(|n| n.space);
    space
        .and_then(|sp| s.org_of(sp))
        .or(s.org.as_ref())
        .and_then(|o| o.me())
        .map(|m| Person::Member(m.id))
}

/// "Dec 7 – 13" (or "Nov 30 – Dec 6").
fn week_span(a: i64) -> String {
    let b = a + 6;
    let (_, ma, da) = work::ymd(a);
    let (_, mb, db) = work::ymd(b);
    let m = |x| tr(super::agenda::month_short(x));
    if ma == mb {
        format!("{} {da} – {db}", m(ma))
    } else {
        format!("{} {da} – {} {db}", m(ma), m(mb))
    }
}

pub fn block(s: &Session, page: PageId, t: &Tokens, cx: &mut Context<CleisApp>) -> Div {
    let ui = &s.library.tasks;
    let now = super::agenda::today();
    let ws = work::week_start(now);
    let pages = task_pages(s, page);
    let many = pages.len() > 1;
    let all: Vec<&Task> = s
        .agenda
        .tasks
        .iter()
        .filter(|k| k.page.is_some_and(|p| pages.contains(&p)))
        .collect();
    let done_n = all.iter().filter(|k| k.done.is_some()).count();
    let mine = me(s, page);
    // The people of these tasks, for the person filter.
    let mut people: Vec<Person> = vec![];
    for k in &all {
        for p in whose(k) {
            if Some(p) != mine && !people.contains(&p) {
                people.push(p);
            }
        }
    }
    people.sort_by_key(|p| super::agenda::person_name(s, p).to_lowercase());
    let shown: Vec<&Task> = all
        .iter()
        .copied()
        .filter(|k| ui.who.is_none_or(|p| whose(k).contains(&p)))
        .filter(|k| match ui.when {
            TaskWhen::Any => true,
            TaskWhen::Late => k.overdue(now),
            TaskWhen::Week => k
                .day
                .is_some_and(|d| d <= ws + 6 && k.last_day().unwrap_or(d) >= ws),
            TaskWhen::NoDate => k.day.is_none(),
        })
        .collect();
    // The groups of the tasks to do.
    let mut late = vec![];
    let mut week = vec![];
    let mut later = vec![];
    let mut undated = vec![];
    let mut done: Vec<&Task> = vec![];
    for k in &shown {
        if k.done.is_some() {
            done.push(k);
        } else if k.overdue(now) {
            late.push(*k);
        } else {
            match k.day {
                None => undated.push(*k),
                Some(d) if d > ws + 6 => later.push(*k),
                Some(_) => week.push(*k),
            }
        }
    }
    let by_day = |v: &mut Vec<&Task>| {
        v.sort_by_key(|k| (k.day, k.time, k.title.to_lowercase()));
    };
    by_day(&mut late);
    by_day(&mut week);
    by_day(&mut later);
    undated.sort_by_key(|k| k.created);
    done.sort_by_key(|k| std::cmp::Reverse(k.done));
    let mut list = div().flex().flex_col();
    let head = |name: String, span: Option<String>, v: &[&Task]| {
        let total: u32 = v.iter().filter_map(|k| k.duration).sum();
        div()
            .h(px(34.))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(8.))
            .px(px(14.))
            .bg(t.surface_active)
            .border_b_1()
            .border_color(t.line)
            .font_weight(W_MEDIUM)
            .child(name)
            .when_some(span, |d, x| {
                d.child(
                    div()
                        .text_size(TEXT_XS)
                        .font_weight(gpui_kit::FontWeight::NORMAL)
                        .text_color(t.text_muted)
                        .child(x),
                )
            })
            .child(div().flex_1())
            .child(
                div()
                    .text_size(TEXT_XS)
                    .text_color(t.text_muted)
                    .child(if total > 0 {
                        format!("{} · {}", v.len(), work::duration(total))
                    } else {
                        v.len().to_string()
                    }),
            )
    };
    if ui.show != TaskShow::Done {
        for (name, span, v) in [
            (tr("Overdue"), None, &late),
            (tr("This week"), Some(week_span(ws)), &week),
            (tr("Later"), None, &later),
            (tr("No date"), None, &undated),
        ] {
            if v.is_empty() {
                continue;
            }
            list = list.child(head(name.to_owned(), span, v));
            for k in v.iter() {
                list = list.children(task_row(s, k, many, now, t, cx));
            }
        }
    }
    let adding = s
        .library
        .task_input
        .as_ref()
        .filter(|(p, _, _)| *p == page)
        .map(|(_, i, _)| i.clone());
    if let Some(input) = adding {
        list = list.child(
            div()
                .h(px(47.))
                .flex()
                .items_center()
                .gap(px(12.))
                .px(px(14.))
                .border_b_1()
                .border_color(t.line)
                .child(crate::ui::tick_box(t, false))
                .child(
                    div().flex_1().child(
                        gpui_kit::component::input::Input::new(&input)
                            .id("lib-task-new")
                            .appearance(false),
                    ),
                ),
        );
    } else if ui.show != TaskShow::Done {
        list = list.child(
            div()
                .id(SharedString::from(format!("lib-task-new-row-{page}")))
                .h(px(40.))
                .flex()
                .items_center()
                .gap(px(10.))
                .px(px(14.))
                .border_b_1()
                .border_color(t.line)
                .cursor_pointer()
                .text_color(t.text_muted)
                .hover(|d| d.bg(t.surface_hover).text_color(t.text))
                .child(icon("plus", 14., t.text_muted))
                .child(tr("New task"))
                .on_click(
                    cx.listener(move |this, _, window, cx| this.start_page_task(page, window, cx)),
                )
                .test_support(),
        );
    }
    // Done: folded at the bottom of To do, open with All, alone with Done.
    if !done.is_empty() {
        let open = ui.show != TaskShow::ToDo || ui.done_open;
        if ui.show == TaskShow::ToDo {
            list = list.child(
                div()
                    .id(SharedString::from(format!("lib-tasks-done-{page}")))
                    .h(px(34.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .px(px(14.))
                    .bg(t.surface_active)
                    .border_b_1()
                    .border_color(t.line)
                    .cursor_pointer()
                    .font_weight(W_MEDIUM)
                    .child(icon(
                        if open { "chevron" } else { "chevronR" },
                        12.,
                        t.text_muted,
                    ))
                    .child(tr("Done"))
                    .child(div().flex_1())
                    .child(
                        div()
                            .text_size(TEXT_XS)
                            .text_color(t.text_muted)
                            .child(done.len().to_string()),
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(s) = this.session() {
                            s.library.tasks.done_open = !s.library.tasks.done_open;
                        }
                        cx.notify();
                    }))
                    .test_support(),
            );
        } else {
            list = list.child(head(tr("Done").to_owned(), None, &done));
        }
        if open {
            for k in &done {
                list = list.children(task_row(s, k, many, now, t, cx));
            }
        }
    }
    let nothing = shown.is_empty() && s.library.task_input.is_none();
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
                .gap(px(8.))
                .child(
                    div()
                        .text_size(px(17.))
                        .font_weight(W_STRONG)
                        .child(tr("Tasks")),
                )
                .child(div().flex_1())
                .child(
                    div()
                        .text_size(TEXT_SM)
                        .text_color(t.text_muted)
                        .child(crate::trf!(
                            "{} of {} done · shown in the calendar",
                            done_n,
                            all.len()
                        )),
                )
                .child(
                    icon_button(
                        SharedString::from(format!("lib-task-link-{page}")),
                        t,
                        "chain",
                        true,
                    )
                    .tooltip(tip(tr("Add a task of the calendar")))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.start_task_pick(page, window, cx)
                    }))
                    .test_support(),
                )
                .child(
                    icon_button(
                        SharedString::from(format!("lib-task-add-{page}")),
                        t,
                        "plus",
                        true,
                    )
                    .tooltip(tip(tr("New task")))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.start_page_task(page, window, cx)
                    }))
                    .test_support(),
                ),
        )
        .when(!all.is_empty(), |d| {
            d.child(filters(s, page, &people, mine, t, cx))
        })
        .when_some(super::page_blocks::task_pick(s, page, t, cx), |d, p| {
            d.child(p)
        })
        .child(
            div()
                .mt(px(6.))
                .border_t_1()
                .border_color(t.line)
                .child(list)
                .when(nothing, |d| {
                    d.child(
                        div()
                            .h(px(37.))
                            .flex()
                            .items_center()
                            .border_b_1()
                            .border_color(t.line)
                            .text_color(t.text_faint)
                            .child(if all.is_empty() {
                                tr("No task yet")
                            } else {
                                tr("No task found")
                            }),
                    )
                }),
        )
}

/// To do / Done / All, a person, a date.
fn filters(
    s: &Session,
    page: PageId,
    people: &[Person],
    mine: Option<Person>,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> Div {
    let ui = &s.library.tasks;
    let seg = super::agenda::SegBox::new("lib-tasks-show")
        .opt(
            super::agenda::seg_button("lib-tasks-todo", t, "To do", ui.show == TaskShow::ToDo)
                .on_click(set_show(TaskShow::ToDo, cx))
                .test_support(),
            ui.show == TaskShow::ToDo,
        )
        .opt(
            super::agenda::seg_button("lib-tasks-done", t, "Done", ui.show == TaskShow::Done)
                .on_click(set_show(TaskShow::Done, cx))
                .test_support(),
            ui.show == TaskShow::Done,
        )
        .opt(
            super::agenda::seg_button("lib-tasks-all", t, "All", ui.show == TaskShow::All)
                .on_click(set_show(TaskShow::All, cx))
                .test_support(),
            ui.show == TaskShow::All,
        )
        .build(t);
    let open = ui.menu.filter(|(p, _)| *p == page).map(|(_, m)| m);
    let who_label = match ui.who {
        None => tr("Everyone").to_owned(),
        Some(p) if Some(p) == mine => tr("Me").to_owned(),
        Some(p) => super::agenda::person_name(s, &p),
    };
    let who = div()
        .relative()
        .child(
            button("lib-tasks-who", t, BtnKind::Ghost, false)
                .child(icon("users", 14., t.text_muted))
                .child(who_label)
                .child(icon("chevron", 12., t.text_muted))
                .on_click(toggle(page, TaskMenu::Who, cx))
                .test_support(),
        )
        .when(open == Some(TaskMenu::Who), |d| {
            let mut m = menu_box(t).relative().w(px(220.));
            m = m.child(
                menu_item(
                    "lib-tasks-who-all",
                    t,
                    ui.who.is_none().then_some("check"),
                    tr("Everyone"),
                    false,
                )
                .when(ui.who.is_some(), |d| d.pl(px(30.)))
                .on_click(pick_who(None, cx))
                .test_support(),
            );
            if let Some(me) = mine {
                m = m.child(
                    menu_item(
                        "lib-tasks-who-me",
                        t,
                        (ui.who == Some(me)).then_some("check"),
                        tr("Me"),
                        false,
                    )
                    .when(ui.who != Some(me), |d| d.pl(px(30.)))
                    .on_click(pick_who(Some(me), cx))
                    .test_support(),
                );
            }
            for (i, p) in people.iter().enumerate() {
                let on = ui.who == Some(*p);
                m = m.child(
                    div()
                        .id(SharedString::from(format!("lib-tasks-who-{i}")))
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
                                .w(px(14.))
                                .when(on, |d| d.child(icon("check", 14., t.text))),
                        )
                        .child(super::agenda::tiny_face(s, t, p))
                        .child(div().truncate().child(super::agenda::person_name(s, p)))
                        .on_click(pick_who(Some(*p), cx))
                        .test_support(),
                );
            }
            d.child(popup_below_left(
                menu_in("lib-tasks-who-menu", m),
                CONTROL_MD,
            ))
        });
    let when = div()
        .relative()
        .child(
            button("lib-tasks-when", t, BtnKind::Ghost, false)
                .child(icon("calendar", 14., t.text_muted))
                .child(tr(ui.when.label()))
                .child(icon("chevron", 12., t.text_muted))
                .on_click(toggle(page, TaskMenu::When, cx))
                .test_support(),
        )
        .when(open == Some(TaskMenu::When), |d| {
            let mut m = menu_box(t).relative().w(px(180.));
            for w in TaskWhen::ALL {
                let on = ui.when == w;
                m = m.child(
                    menu_item(
                        format!("lib-tasks-when-{}", w.key()),
                        t,
                        on.then_some("check"),
                        tr(w.label()),
                        false,
                    )
                    .when(!on, |d| d.pl(px(30.)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(s) = this.session() {
                            s.library.tasks.when = w;
                            s.library.tasks.menu = None;
                        }
                        cx.notify();
                    }))
                    .test_support(),
                );
            }
            d.child(popup_below_left(
                menu_in("lib-tasks-when-menu", m),
                CONTROL_MD,
            ))
        });
    div()
        .pt(px(6.))
        .flex()
        .items_center()
        .gap(px(8.))
        .child(div().flex().child(seg))
        .child(who)
        .child(when)
}

type Click = Box<dyn Fn(&gpui_kit::ClickEvent, &mut Window, &mut gpui_kit::App) + 'static>;

fn set_show(v: TaskShow, cx: &mut Context<CleisApp>) -> Click {
    Box::new(cx.listener(move |this, _: &gpui_kit::ClickEvent, _, cx| {
        if let Some(s) = this.session() {
            s.library.tasks.show = v;
        }
        cx.notify();
    }))
}

fn toggle(page: PageId, m: TaskMenu, cx: &mut Context<CleisApp>) -> Click {
    Box::new(cx.listener(move |this, _: &gpui_kit::ClickEvent, _, cx| {
        cx.stop_propagation();
        if this.just_closed(&format!("tasks:{page}:{m:?}")) {
            return;
        }
        if let Some(s) = this.session() {
            let ui = &mut s.library.tasks;
            ui.menu = if ui.menu == Some((page, m)) {
                None
            } else {
                Some((page, m))
            };
        }
        cx.notify();
    }))
}

fn pick_who(p: Option<Person>, cx: &mut Context<CleisApp>) -> Click {
    Box::new(cx.listener(move |this, _: &gpui_kit::ClickEvent, _, cx| {
        if let Some(s) = this.session() {
            s.library.tasks.who = p;
            s.library.tasks.menu = None;
        }
        cx.notify();
    }))
}

/// A task's row, then its subtasks when unfolded.
fn task_row(
    s: &Session,
    k: &Task,
    many: bool,
    now: i64,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> Vec<AnyElement> {
    let kid = k.id;
    let done = k.done.is_some();
    let late = k.overdue(now);
    let open = s.library.tasks.open.contains(&kid);
    let (n_done, n) = (k.subtasks_done(), k.subtasks.len());
    let mut sub = vec![];
    match (k.day, k.end_day) {
        (Some(a), Some(b)) if b > a => sub.push(format!(
            "{} → {}",
            super::agenda::short_date(a),
            super::agenda::short_date(b)
        )),
        (Some(a), _) => sub.push(super::agenda::short_date(a)),
        _ => {}
    }
    if let Some(tm) = k.time {
        sub.push(work::clock(tm));
    }
    // On a page of several projects: whose project it is.
    if many && let Some(p) = k.page.and_then(|p| s.library.nodes.get(&p).map(|n| (p, n))) {
        let no = super::page_blocks::number_of(&s.library, p.1);
        let name = super::library::title_of(&s.library, p.0);
        sub.push(if no.is_empty() {
            name
        } else {
            format!("{name} {no}")
        });
    }
    let notes_line = k.notes.lines().next().unwrap_or("").trim().to_owned();
    if !notes_line.is_empty() {
        sub.push(notes_line);
    }
    let sub = sub.join(" · ");
    let who = whose(k).first().copied();
    let group = SharedString::from(format!("lib-task-g-{kid}"));
    let mut out = vec![
        div()
            .id(SharedString::from(format!("lib-task-{kid}")))
            .group(group.clone())
            .min_h(px(47.))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(12.))
            .px(px(14.))
            .border_b_1()
            .border_color(t.line)
            .cursor_pointer()
            .hover(|d| d.bg(t.surface_hover))
            .child(super::agenda::task_check(
                format!("lib-task-check-{kid}").into(),
                t,
                done,
                20.,
                kid,
                cx,
            ))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .font_weight(W_MEDIUM)
                            .truncate()
                            .when(done, |d| d.line_through().text_color(t.text_muted))
                            .child(k.title.clone()),
                    )
                    .when(!sub.is_empty() || late, |d| {
                        d.child(
                            div()
                                .flex()
                                .gap(px(6.))
                                .text_size(TEXT_XS)
                                .text_color(t.text_muted)
                                .child(div().truncate().child(sub))
                                .when(late, |d| {
                                    d.child(
                                        div()
                                            .flex_none()
                                            .text_color(t.danger_text)
                                            .child(tr("Overdue")),
                                    )
                                }),
                        )
                    }),
            )
            // "↳ 2/3" unfolds the subtasks; without any, the same mark under the pointer adds one.
            .child(
                div()
                    .id(SharedString::from(format!("lib-task-subs-{kid}")))
                    .flex_none()
                    .h(px(24.))
                    .px(px(6.))
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .rounded(RADIUS_SM)
                    .text_size(TEXT_SM)
                    .text_color(t.text_muted)
                    .hover(|d| d.bg(t.surface_active))
                    .when(n == 0 && !open, |d| {
                        d.invisible().group_hover(group.clone(), |d| d.visible())
                    })
                    .child(icon(
                        if open { "chevron" } else { "chevronR" },
                        11.,
                        t.text_faint,
                    ))
                    .child(icon("subtask", 13., t.text_muted))
                    .when(n > 0, |d| d.child(format!("{n_done}/{n}")))
                    .tooltip(tip(if n == 0 {
                        tr("Add a subtask")
                    } else if open {
                        tr("Hide the subtasks")
                    } else {
                        tr("Show the subtasks")
                    }))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.lib_task_unfold(kid, n == 0, window, cx)
                    }))
                    .test_support(),
            )
            .when_some(who, |d, p| {
                d.child(
                    div()
                        .w(px(150.))
                        .flex_none()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .text_size(TEXT_SM)
                        .text_color(t.text_muted)
                        .child(super::agenda::tiny_face(s, t, &p))
                        .child(div().truncate().child(super::agenda::person_name(s, &p))),
                )
            })
            .child(
                div()
                    .w(px(40.))
                    .flex_none()
                    .flex()
                    .justify_end()
                    .text_size(TEXT_SM)
                    .text_color(t.text_muted)
                    .child(k.duration.map(work::duration).unwrap_or_default()),
            )
            .on_click(cx.listener(move |this, _, window, cx| this.edit_task(kid, window, cx)))
            .test_support()
            .into_any_element(),
    ];
    if !open {
        return out;
    }
    for (i, st) in k.subtasks.iter().enumerate() {
        let on = st.done;
        out.push(
            div()
                .id(SharedString::from(format!("lib-sub-{kid}-{i}")))
                .h(px(34.))
                .flex()
                .items_center()
                .gap(px(10.))
                .pl(px(48.))
                .pr(px(14.))
                .border_b_1()
                .border_color(t.line)
                .cursor_pointer()
                .hover(|d| d.bg(t.surface_hover))
                .child(crate::ui::tick_box(t, on))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .when(on, |d| d.line_through().text_color(t.text_muted))
                        .child(st.title.clone()),
                )
                .on_click(cx.listener(move |this, _, _, cx| this.toggle_subtask(kid, i, cx)))
                .test_support()
                .into_any_element(),
        );
    }
    let typing = s
        .library
        .tasks
        .sub_box
        .as_ref()
        .filter(|(k, _, _)| *k == kid)
        .map(|(_, i, _)| i.clone());
    out.push(match typing {
        Some(input) => div()
            .h(px(34.))
            .flex()
            .items_center()
            .gap(px(10.))
            .pl(px(48.))
            .pr(px(14.))
            .border_b_1()
            .border_color(t.line)
            .child(crate::ui::tick_box(t, false))
            .child(
                div().flex_1().ml(px(-10.)).child(
                    gpui_kit::component::input::Input::new(&input)
                        .id("lib-sub-input")
                        .appearance(false)
                        .text_size(TEXT_MD),
                ),
            )
            .into_any_element(),
        None => div()
            .id(SharedString::from(format!("lib-sub-add-{kid}")))
            .h(px(32.))
            .flex()
            .items_center()
            .gap(px(8.))
            .pl(px(48.))
            .border_b_1()
            .border_color(t.line)
            .cursor_pointer()
            .text_size(TEXT_SM)
            .text_color(t.text_muted)
            .hover(|d| d.bg(t.surface_hover).text_color(t.text))
            .child(icon("plus", 12., t.text_muted))
            .child(tr("Add a subtask"))
            .on_click(cx.listener(move |this, _, window, cx| this.lib_subtask_box(kid, window, cx)))
            .test_support()
            .into_any_element(),
    });
    out
}

impl CleisApp {
    /// "↳ 2/3": a task's subtasks unfolded or folded; without any, unfolded with the box of the
    /// first one.
    pub fn lib_task_unfold(
        &mut self,
        kid: TaskId,
        add: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(s) = self.session() else { return };
        let ui = &mut s.library.tasks;
        if ui.open.contains(&kid) && !add {
            ui.open.remove(&kid);
            if ui.sub_box.as_ref().is_some_and(|(k, _, _)| *k == kid) {
                ui.sub_box = None;
            }
            cx.notify();
            return;
        }
        ui.open.insert(kid);
        if add {
            self.lib_subtask_box(kid, window, cx);
        }
        cx.notify();
    }

    /// The box of a new subtask under a task's others: Enter adds it and keeps the box for the
    /// next one; Enter on an empty box closes it.
    pub fn lib_subtask_box(&mut self, kid: TaskId, window: &mut Window, cx: &mut Context<Self>) {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(tr("New subtask")));
        input.update(cx, |i, cx| i.focus(window, cx));
        let sub = cx.subscribe_in(
            &input,
            window,
            move |this: &mut CleisApp, st, ev, window, cx| match ev {
                InputEvent::PressEnter { .. } => {
                    let text = st.read(cx).value().trim().to_string();
                    if text.is_empty() {
                        if let Some(s) = this.session() {
                            s.library.tasks.sub_box = None;
                        }
                        cx.notify();
                        return;
                    }
                    this.save_task(
                        kid,
                        |k| {
                            k.subtasks.push(Subtask {
                                title: text,
                                done: false,
                            })
                        },
                        cx,
                    );
                    st.update(cx, |i, cx| i.set_value("", window, cx));
                }
                InputEvent::Blur if st.read(cx).value().trim().is_empty() => {
                    if let Some(s) = this.session() {
                        s.library.tasks.sub_box = None;
                    }
                    cx.notify();
                }
                _ => {}
            },
        );
        if let Some(s) = self.session() {
            s.library.tasks.sub_box = Some((kid, input, sub));
        }
        cx.notify();
    }
}
