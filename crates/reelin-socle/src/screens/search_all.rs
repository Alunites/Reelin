//! One search over every tab (mockup 71f, D-239): Ctrl+K, or the search icon of the top bar.
//! Items, pages (titles and text), contacts, events and tasks, settings pages; grouped by tab,
//! arrows and Enter open in place, Tab moves to the next tab's filter. Locked parts and the
//! tabs an organization locks stay out. Both the search and its icon can be turned off
//! (Settings › General › Appearance).

use crate::app::{CleisApp, Session, Tab};
use crate::i18n::tr;
use crate::theme::*;
use crate::ui::*;
use cleis_core::text::{fold, matches};
use cleis_core::{ContactId, EntryId, EventId, PageId, TaskId};
use gpui_kit::TestSupportExt;
use gpui_kit::component::input::{
    Escape, IndentInline, Input, InputEvent, InputState, MoveDown, MoveUp, OutdentInline,
};
use gpui_kit::prelude::*;
use gpui_kit::{Context, Div, Entity, SharedString, Subscription, Window, div, px};

/// Results of a tab with "All": the first ones; its filter shows them all.
const FIRST: usize = 4;
const MOST: usize = 60;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Vault,
    Library,
    Contacts,
    Calendar,
    Settings,
}

impl Kind {
    const ALL: [Kind; 5] = [
        Kind::Vault,
        Kind::Library,
        Kind::Contacts,
        Kind::Calendar,
        Kind::Settings,
    ];

    fn label(self) -> &'static str {
        match self {
            Kind::Vault => "Vault",
            Kind::Library => "Library",
            Kind::Contacts => "Contacts",
            Kind::Calendar => "Calendar",
            Kind::Settings => "Settings",
        }
    }

    fn key(self) -> &'static str {
        match self {
            Kind::Vault => "vault",
            Kind::Library => "library",
            Kind::Contacts => "contacts",
            Kind::Calendar => "calendar",
            Kind::Settings => "settings",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Target {
    Entry(EntryId),
    Page(PageId),
    Contact(ContactId),
    Event(i64, EventId),
    Task(i64, TaskId),
    Settings(&'static str),
}

pub struct Hit {
    pub kind: Kind,
    pub icon: &'static str,
    /// Initials in a square (an item) or a round (a contact) in the place of the icon.
    pub badge: Option<(String, bool)>,
    pub title: String,
    pub sub: String,
    pub target: Target,
}

/// The search open.
pub struct SearchAll {
    pub input: Entity<InputState>,
    _sub: Subscription,
    pub query: String,
    /// `None`: All.
    pub filter: Option<Kind>,
    pub at: usize,
}

/// The tabs searched: those shown, less those an organization locks wholly.
fn kinds(s: &Session) -> Vec<Kind> {
    Kind::ALL
        .into_iter()
        .filter(|k| match k {
            Kind::Library => s.prefs.tabs.library,
            Kind::Contacts => s.prefs.tabs.contacts,
            Kind::Calendar => s.prefs.tabs.calendar,
            _ => true,
        })
        .collect()
}

/// Every result of `q`, tab by tab (the first [`FIRST`] of each with All).
pub fn hits(s: &Session, q: &str, only: Option<Kind>) -> Vec<Hit> {
    let q = q.trim();
    let mut out = vec![];
    if q.is_empty() {
        return out;
    }
    let f = fold(q);
    let cap = if only.is_some() { MOST } else { FIRST };
    for kind in kinds(s) {
        if only.is_some_and(|o| o != kind) {
            continue;
        }
        let mut v: Vec<Hit> = vec![];
        match kind {
            Kind::Vault => {
                let mut found: Vec<_> = s
                    .entries
                    .iter()
                    .filter(|e| !s.hides("vault", e.space))
                    .filter_map(|e| {
                        let rank = if fold(&e.name).contains(&f) {
                            0
                        } else if matches(
                            &format!("{} {} {}", e.username, e.urls.join(" "), e.notes),
                            q,
                        ) {
                            1
                        } else {
                            return None;
                        };
                        Some((rank, e))
                    })
                    .collect();
                found.sort_by_key(|(r, e)| (*r, fold(&e.name)));
                for (_, e) in found.into_iter().take(cap) {
                    let first = e
                        .name
                        .chars()
                        .next()
                        .unwrap_or('?')
                        .to_uppercase()
                        .to_string();
                    v.push(Hit {
                        kind,
                        icon: "key",
                        badge: Some((first, false)),
                        title: e.name.clone(),
                        sub: e.username.clone(),
                        target: Target::Entry(e.id),
                    });
                }
            }
            Kind::Library => {
                let ui = &s.library;
                let mut found: Vec<_> = ui
                    .nodes
                    .iter()
                    .filter(|(id, n)| {
                        !n.meta.template
                            && !super::library::trashed(ui, **id)
                            && !s.hides("library", n.space)
                    })
                    .filter_map(|(id, n)| {
                        if fold(&n.meta.title).contains(&f) {
                            Some((0, *id, n, None))
                        } else {
                            super::library::found_line(n, &f).map(|l| (1, *id, n, Some(l.0)))
                        }
                    })
                    .collect();
                found.sort_by_key(|(r, _, n, _)| (*r, fold(&n.meta.title)));
                for (_, id, n, line) in found.into_iter().take(cap) {
                    let icon = match n.meta.kind {
                        cleis_core::library::NodeKind::File => "file",
                        cleis_core::library::NodeKind::Folder => "folder",
                        _ if n.meta.as_list => "table",
                        _ => "file",
                    };
                    let title = if n.meta.title.is_empty() {
                        tr("Untitled").to_owned()
                    } else {
                        n.meta.title.clone()
                    };
                    v.push(Hit {
                        kind,
                        icon,
                        badge: None,
                        title,
                        sub: line.map(|l| format!("“{}”", l.trim())).unwrap_or_default(),
                        target: Target::Page(id),
                    });
                }
            }
            Kind::Contacts => {
                let mut found: Vec<_> = s
                    .contacts
                    .iter()
                    .filter(|c| !s.hides("contacts", c.space))
                    .filter(|c| matches(&c.search_text(), q))
                    .collect();
                found.sort_by_key(|c| fold(&c.display_name()));
                for c in found.into_iter().take(cap) {
                    let name = c.display_name();
                    let initials: String = name
                        .split_whitespace()
                        .take(2)
                        .filter_map(|w| w.chars().next())
                        .collect::<String>()
                        .to_uppercase();
                    let sub = c
                        .emails
                        .first()
                        .map(|e| e.value.clone())
                        .unwrap_or_else(|| c.company.clone());
                    v.push(Hit {
                        kind,
                        icon: "user",
                        badge: Some((initials, true)),
                        title: name,
                        sub,
                        target: Target::Contact(c.id),
                    });
                }
            }
            Kind::Calendar => {
                let today = super::agenda::today();
                let mut found: Vec<(i64, Hit)> = vec![];
                for e in s
                    .agenda
                    .events
                    .iter()
                    .filter(|e| !s.hides("calendar", e.space))
                {
                    if !matches(&format!("{} {}", e.title, e.notes), q) {
                        continue;
                    }
                    let when = match e.start {
                        Some(m) => format!(
                            "{} · {:02}:{:02}",
                            super::agenda::short_date(e.day),
                            m / 60,
                            m % 60
                        ),
                        None => super::agenda::short_date(e.day),
                    };
                    found.push((
                        e.day,
                        Hit {
                            kind,
                            icon: "calendar",
                            badge: None,
                            title: e.title.clone(),
                            sub: when,
                            target: Target::Event(e.day, e.id),
                        },
                    ));
                }
                for k in s
                    .agenda
                    .tasks
                    .iter()
                    .filter(|k| !s.hides("calendar", k.space))
                {
                    if !matches(&format!("{} {}", k.title, k.notes), q) {
                        continue;
                    }
                    let day = k.day.unwrap_or(today);
                    found.push((
                        day,
                        Hit {
                            kind,
                            icon: "checkboxOn",
                            badge: None,
                            title: k.title.clone(),
                            sub: k.day.map(super::agenda::short_date).unwrap_or_default(),
                            target: Target::Task(day, k.id),
                        },
                    ));
                }
                // The coming ones first (nearest first), then the past ones (latest first).
                found.sort_by_key(|(d, _)| if *d >= today { (0, *d) } else { (1, -*d) });
                v.extend(found.into_iter().take(cap).map(|(_, h)| h));
            }
            Kind::Settings => {
                for (_, key, pages) in super::settings::groups(s) {
                    if key.is_some() && key != s.org.as_ref().map(|o| o.m.key()) {
                        continue;
                    }
                    for (ico, name) in pages {
                        let shown = crate::i18n::tr_owned(super::settings::shown_name(name));
                        if (matches(&shown, q) || matches(name, q)) && v.len() < cap {
                            v.push(Hit {
                                kind,
                                icon: ico,
                                badge: None,
                                title: shown,
                                sub: String::new(),
                                target: Target::Settings(name),
                            });
                        }
                    }
                }
            }
        }
        out.extend(v);
    }
    out
}

impl CleisApp {
    /// Ctrl+K or the search icon: the box opened (closed again when open).
    pub fn toggle_search_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        if !s.prefs.search_all {
            return;
        }
        if s.search_all.take().is_some() {
            cx.notify();
            return;
        }
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(tr("Search Cleis")));
        let sub = cx.subscribe_in(
            &input,
            window,
            |this, input, ev: &InputEvent, window, cx| match ev {
                InputEvent::Change => {
                    let q = input.read(cx).value().to_string();
                    if let Some(sa) = this.session().and_then(|s| s.search_all.as_mut()) {
                        sa.query = q;
                        sa.at = 0;
                    }
                    cx.notify();
                }
                InputEvent::PressEnter { .. } => this.search_all_open(None, window, cx),
                _ => {}
            },
        );
        input.update(cx, |st, cx| st.focus(window, cx));
        if let Some(s) = self.session() {
            s.search_all = Some(SearchAll {
                input,
                _sub: sub,
                query: String::new(),
                filter: None,
                at: 0,
            });
        }
        cx.notify();
    }

    fn search_all_move(&mut self, by: isize, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let Some(sa) = s.search_all.as_ref() else {
            return;
        };
        let n = hits(s, &sa.query, sa.filter).len();
        if let Some(sa) = s.search_all.as_mut()
            && n > 0
        {
            sa.at = (sa.at as isize + by).rem_euclid(n as isize) as usize;
        }
        cx.notify();
    }

    fn search_all_filter(&mut self, by: isize, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let ks = kinds(s);
        if let Some(sa) = s.search_all.as_mut() {
            // All, then each tab, round.
            let i = sa
                .filter
                .and_then(|f| ks.iter().position(|k| *k == f))
                .map_or(0, |p| p + 1) as isize;
            let next = (i + by).rem_euclid(ks.len() as isize + 1) as usize;
            sa.filter = (next > 0).then(|| ks[next - 1]);
            sa.at = 0;
        }
        cx.notify();
    }

    /// The result chosen (`None`: the one under the arrows) opened in its tab; the box closes.
    pub fn search_all_open(
        &mut self,
        pick: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(s) = self.session() else { return };
        let Some(sa) = s.search_all.as_ref() else {
            return;
        };
        let list = hits(s, &sa.query, sa.filter);
        let Some(hit) = list.get(pick.unwrap_or(sa.at)) else {
            return;
        };
        let target = hit.target.clone();
        s.search_all = None;
        match target {
            Target::Entry(id) => self.open_log_target(super::org::LogTarget::Entry(id), window, cx),
            Target::Contact(id) => self.show_contact(id, window, cx),
            Target::Page(id) => {
                self.open_tab(Tab::Library, None, cx);
                self.open_page(id, window, cx);
            }
            Target::Event(day, id) => {
                self.open_tab(Tab::Calendar, None, cx);
                self.open_found(day, Some(id), None, window, cx);
            }
            Target::Task(day, id) => {
                self.open_tab(Tab::Calendar, None, cx);
                self.open_found(day, None, Some(id), window, cx);
            }
            Target::Settings(name) => {
                self.open_tab(Tab::Settings, None, cx);
                self.go_to_page(name, cx);
            }
        }
        cx.notify();
    }
}

/// The search icon of the top bar (beside the bell).
pub fn icon_in_bar(
    s: &Session,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> Option<impl IntoElement> {
    if !s.prefs.search_all || !s.prefs.search_icon {
        return None;
    }
    let keys = s.prefs.app_key("everywhere");
    Some(
        icon_button("search-all", t, "search", false)
            .no_drag()
            .occlude()
            .when(s.search_all.is_some(), |d| d.bg(t.surface_hover))
            .tooltip(tip(if keys.is_empty() {
                tr("Search everywhere").to_owned()
            } else {
                format!("{} ({keys})", tr("Search everywhere"))
            }))
            .on_click(cx.listener(|this, _, window, cx| this.toggle_search_all(window, cx)))
            .test_support(),
    )
}

fn kbd(t: &Tokens, k: &str) -> Div {
    div()
        .px(px(5.))
        .h(px(18.))
        .flex()
        .items_center()
        .rounded(RADIUS_SM)
        .border_1()
        .border_color(t.line_strong)
        .text_size(TEXT_XS)
        .text_color(t.text_muted)
        .child(k.to_owned())
}

/// The box over the window.
pub fn dialog(s: &Session, t: &Tokens, cx: &mut Context<CleisApp>) -> Option<Div> {
    let sa = s.search_all.as_ref()?;
    let list = hits(s, &sa.query, sa.filter);
    let ks = kinds(s);
    let mut chips = div().flex().flex_wrap().gap(px(6.)).px(px(14.)).pt(px(10.));
    let all: Vec<Option<Kind>> = std::iter::once(None)
        .chain(ks.iter().map(|k| Some(*k)))
        .collect();
    for f in all {
        let on = f == sa.filter;
        let id = format!("sa-chip-{}", f.map_or("all", |k| k.key()));
        chips = chips.child(
            div()
                .id(SharedString::from(id))
                .h(px(24.))
                .px(px(10.))
                .flex()
                .items_center()
                .rounded_full()
                .text_size(TEXT_SM)
                .cursor_pointer()
                .when(on, |d| d.bg(t.text).text_color(t.bg))
                .when(!on, |d| {
                    d.bg(t.surface_hover)
                        .text_color(t.text_muted)
                        .hover(|d| d.text_color(t.text))
                })
                .child(tr(f.map_or("All", |k| k.label())))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(sa) = this.session().and_then(|s| s.search_all.as_mut()) {
                        sa.filter = f;
                        sa.at = 0;
                    }
                    cx.notify();
                }))
                .test_support(),
        );
    }
    let mut body = div()
        .id("sa-results")
        .flex()
        .flex_col()
        .px(px(6.))
        .pb(px(8.))
        .max_h(px(420.))
        .overflow_y_scroll();
    let mut last: Option<Kind> = None;
    for (i, h) in list.iter().enumerate() {
        if last != Some(h.kind) {
            last = Some(h.kind);
            let n = list.iter().filter(|x| x.kind == h.kind).count();
            body = body.child(
                div()
                    .px(px(10.))
                    .pt(px(10.))
                    .pb(px(4.))
                    .flex()
                    .text_size(TEXT_XS)
                    .font_weight(W_MEDIUM)
                    .text_color(t.text_faint)
                    .child(tr(h.kind.label()))
                    .when(sa.filter.is_none(), |d| {
                        d.child(div().ml_auto().child(n.to_string()))
                    }),
            );
        }
        let hl = i == sa.at;
        let lead = match &h.badge {
            Some((b, round)) => {
                let a = avatar(t, b, 18.);
                if *round { a } else { a.rounded(px(4.)) }
            }
            None => div()
                .size(px(18.))
                .flex()
                .items_center()
                .justify_center()
                .child(icon(h.icon, 14., t.text_muted)),
        };
        body =
            body.child(
                div()
                    .id(SharedString::from(format!("sa-hit-{i}")))
                    .h(px(36.))
                    .flex_none()
                    .px(px(10.))
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .rounded(RADIUS_MD)
                    .cursor_pointer()
                    .when(hl, |d| d.bg(t.surface_hover))
                    .hover(|d| d.bg(t.surface_hover))
                    .child(lead)
                    .child(div().flex_1().min_w_0().truncate().child(h.title.clone()))
                    .when(!h.sub.is_empty(), |d| {
                        d.child(
                            div()
                                .max_w(px(260.))
                                .truncate()
                                .text_size(TEXT_SM)
                                .text_color(t.text_faint)
                                .child(h.sub.clone()),
                        )
                    })
                    .when(hl, |d| d.child(kbd(t, "↵")))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.search_all_open(Some(i), window, cx)
                    }))
                    .test_support(),
            );
    }
    if list.is_empty() && !sa.query.trim().is_empty() {
        body = body.child(
            div()
                .px(px(10.))
                .py(px(14.))
                .text_color(t.text_faint)
                .child(tr("Nothing found")),
        );
    }
    let foot = div()
        .h(px(36.))
        .flex_none()
        .px(px(14.))
        .flex()
        .items_center()
        .gap(px(14.))
        .border_t_1()
        .border_color(t.line)
        .text_size(TEXT_XS)
        .text_color(t.text_faint)
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(4.))
                .child(kbd(t, "↑"))
                .child(kbd(t, "↓"))
                .child(tr("move")),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(4.))
                .child(kbd(t, "↵"))
                .child(tr("open")),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(4.))
                .child(kbd(t, "Tab"))
                .child(tr("next tab")),
        )
        .child(div().ml_auto().child(tr("Locked parts are not searched")));
    let input = sa.input.clone();
    let panel = div()
        .id("search-all")
        .w(px(640.))
        .flex()
        .flex_col()
        .overflow_hidden()
        .bg(t.surface_raised)
        .border_1()
        .border_color(t.line_strong)
        .rounded(RADIUS_LG)
        .shadow_lg()
        .on_mouse_down(gpui_kit::MouseButton::Left, |_, _, cx| {
            cx.stop_propagation()
        })
        .capture_action(cx.listener(|this, _: &MoveUp, _, cx| {
            cx.stop_propagation();
            this.search_all_move(-1, cx)
        }))
        .capture_action(cx.listener(|this, _: &MoveDown, _, cx| {
            cx.stop_propagation();
            this.search_all_move(1, cx)
        }))
        .capture_action(cx.listener(|this, _: &IndentInline, _, cx| {
            cx.stop_propagation();
            this.search_all_filter(1, cx)
        }))
        .capture_action(cx.listener(|this, _: &OutdentInline, _, cx| {
            cx.stop_propagation();
            this.search_all_filter(-1, cx)
        }))
        .capture_action(cx.listener(|this, _: &Escape, _, cx| {
            cx.stop_propagation();
            if let Some(s) = this.session() {
                s.search_all = None;
            }
            cx.notify();
        }))
        .child(
            div()
                .h(px(52.))
                .flex_none()
                .px(px(16.))
                .flex()
                .items_center()
                .gap(px(10.))
                .border_b_1()
                .border_color(t.line)
                .child(icon("search", 16., t.text))
                .child(
                    div()
                        .flex_1()
                        .child(Input::new(&input).id("search-all-box").appearance(false)),
                )
                .child(kbd(t, "Esc")),
        )
        .child(chips)
        .child(body)
        .child(foot);
    Some(
        div()
            .absolute()
            .inset_0()
            .occlude()
            .bg(t.overlay)
            .flex()
            .justify_center()
            .items_start()
            .pt(px(96.))
            .on_mouse_down(
                gpui_kit::MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    if let Some(s) = this.session() {
                        s.search_all = None;
                    }
                    cx.notify();
                }),
            )
            .child(panel.test_support()),
    )
}
