//! Screen 12 — Health (mockups 77a-c): the tiles choose what the list shows, Where and Sort name
//! their value, a password used by several items is one line (its items folded under it), leaks
//! come from Have I Been Pwned; "Change" opens the item with a new password ready.

use crate::app::{CleisApp, Filter, Scope, Session, Tab};
use crate::i18n::tr;
use crate::theme::*;
use crate::ui::*;
use cleis_core::health::{Issue, Policy, scan_with};
use cleis_core::{EntryId, SpaceId};
use gpui_kit::TestSupportExt;
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, Hsla, SharedString, Window, div, px};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum IssueKind {
    #[default]
    Any,
    Leaked,
    Weak,
    Reused,
    Old,
    NoTwoFactor,
}

/// Mockup 77b: the order of the list.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HealthSort {
    #[default]
    Risk,
    Name,
    Oldest,
}

/// A place ticked in Where: a whole vault or one space.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WherePick {
    Vault(Scope),
    Space(SpaceId),
}

#[derive(Default)]
pub struct HealthUi {
    /// Where (mockup 77b): the vaults and spaces ticked; none: everywhere.
    pub places: Vec<WherePick>,
    /// The Where menu open.
    pub vault_menu: bool,
    /// The Sort menu open.
    pub space_menu: bool,
    pub sort: HealthSort,
    pub only: IssueKind,
    /// Lines of a shared password unfolded (by the first of its items).
    pub open: std::collections::BTreeSet<EntryId>,
    /// Mockup 77c: the question about leaks shown.
    pub leak_ask: bool,
    /// "Change" (mockup 43a): the item, and the box with the new password proposed.
    pub change: Option<(
        EntryId,
        gpui_kit::Entity<gpui_kit::component::input::InputState>,
    )>,
    pub subs: Vec<gpui_kit::Subscription>,
    /// D-114 (mockup 50d): the box where a password is typed to find the items using it
    /// (made at the next render; its text is never kept elsewhere).
    pub find: Option<(
        gpui_kit::Entity<gpui_kit::component::input::InputState>,
        gpui_kit::Subscription,
    )>,
    /// The password typed shown in clear.
    pub find_shown: bool,
    /// Passwords of the report shown in clear (30/11/2026: which one is reused), one by one or
    /// all; masked again when Health is left.
    pub revealed: std::collections::BTreeSet<EntryId>,
    pub reveal_all: bool,
    /// D-259 (mockup 79d): the ⋯ menu of a line open (by its first item).
    pub line_menu: Option<EntryId>,
}

/// D-259: the name a problem is kept under when ignored.
fn kind_key(i: &Issue) -> &'static str {
    match i {
        Issue::Leaked { .. } => "leaked",
        Issue::Weak => "weak",
        Issue::Reused { .. } => "reused",
        Issue::Old => "old",
        Issue::NoTwoFactor => "2fa",
    }
}

/// D-259: the problem `i` of `e` was accepted (and its password not changed since).
fn is_ignored(s: &Session, e: &cleis_core::Entry, i: &Issue) -> bool {
    s.prefs
        .health_ignored
        .get(&e.id.to_string())
        .is_some_and(|x| x.covers(kind_key(i), e.password_changed))
}

/// The folded section of the ignored lines, unfolded (kept: D-259).
const IGNORED_OPEN: &str = "health-ignored-open";

/// Width of the Password column (the items found by a password).
const PW_W: f32 = 170.;
/// Widths of the Item and Last changed columns (the Issues column takes the rest).
const ITEM_W: f32 = 210.;
const CHANGED_W: f32 = 120.;
/// Mockup 77a: the columns of the list (lead, Item, Problem, Where, Last changed, action).
const LEAD_W: f32 = 28.;
const WHERE_W: f32 = 190.;
const ACT_W: f32 = 150.;
/// The slot of Change / Change… / Add 2FA in a line (its Ignore icon after it).
const CHANGE_W: f32 = 84.;
/// D-259: the ⋯ of a line.
const MORE_W: f32 = 32.;

fn matches(i: &Issue, k: IssueKind) -> bool {
    match k {
        // 13/12/2026 (user's request): No 2FA is a figure only, it lists nothing.
        IssueKind::Any => !matches!(i, Issue::NoTwoFactor),
        IssueKind::Leaked => matches!(i, Issue::Leaked { .. }),
        IssueKind::Weak => matches!(i, Issue::Weak),
        IssueKind::Reused => matches!(i, Issue::Reused { .. }),
        IssueKind::Old => matches!(i, Issue::Old),
        IssueKind::NoTwoFactor => matches!(i, Issue::NoTwoFactor),
    }
}

fn tip(
    text: &'static str,
) -> impl Fn(&mut Window, &mut gpui_kit::App) -> gpui_kit::AnyView + 'static {
    move |window, cx| {
        gpui_kit::component::tooltip::Tooltip::new(crate::i18n::tr_dynamic(text)).build(window, cx)
    }
}

/// The colour of a problem: leaked red, reused orange, weak yellow, the others grey.
fn tone_of(i: &Issue, t: &Tokens) -> Hsla {
    match i {
        Issue::Leaked { .. } => t.danger_text,
        Issue::Reused { .. } => t.warning_text,
        Issue::Weak => {
            let dark = t.bg.l < 0.5;
            gpui_kit::hsla(45. / 360., 0.75, if dark { 0.62 } else { 0.38 }, 1.)
        }
        _ => t.text_faint,
    }
}

fn issue_name(i: &Issue) -> String {
    match i {
        Issue::Leaked { .. } => tr("Leaked").to_owned(),
        Issue::Weak => tr("Weak").to_owned(),
        Issue::Reused { count } => crate::trf!("Reused ×{}", count),
        Issue::Old => tr("Over a year").to_owned(),
        Issue::NoTwoFactor => tr("No 2FA").to_owned(),
    }
}

/// The small words after the main problem ("seen 3 842 times", "weak").
fn issue_also(i: &Issue) -> String {
    match i {
        Issue::Leaked { count } => crate::trf!("seen {} times", thousands(*count)),
        Issue::Weak => tr("weak").to_owned(),
        Issue::Reused { count } => crate::trf!("reused ×{}", count),
        Issue::Old => tr("over a year").to_owned(),
        Issue::NoTwoFactor => tr("no 2FA").to_owned(),
    }
}

/// 3 842 (French) or 3,842.
fn thousands(n: u64) -> String {
    let d = n.to_string();
    let sep = if crate::i18n::is_french() {
        '\u{202f}'
    } else {
        ','
    };
    let mut out = String::new();
    for (k, c) in d.chars().enumerate() {
        if k > 0 && (d.len() - k).is_multiple_of(3) {
            out.push(sep);
        }
        out.push(c);
    }
    out
}

/// An item's place: its vault and folder ("Example Studio › General", "My vault").
fn place_of(s: &Session, e: &cleis_core::Entry) -> String {
    let (vault, folder) = s.folder_label(e.space, true);
    if vault.is_empty() {
        folder
    } else {
        format!("{vault} › {folder}")
    }
}

/// Whether an item is in a place ticked in Where.
fn in_places(s: &Session, places: &[WherePick], space: SpaceId) -> bool {
    places.is_empty()
        || places.iter().any(|p| match p {
            WherePick::Vault(v) => s.scope_has(v, space),
            WherePick::Space(sp) => *sp == space,
        })
}

/// What Where shows on its button: "All vaults and spaces" or the names ticked.
fn places_label(s: &Session, places: &[WherePick]) -> String {
    if places.is_empty() {
        return tr("All vaults and spaces").to_owned();
    }
    places
        .iter()
        .map(|p| match p {
            WherePick::Vault(Scope::Personal) => s.personal_name(),
            WherePick::Vault(Scope::Org(k)) => s
                .org_tabs()
                .into_iter()
                .find(|(x, _)| x == k)
                .map(|(_, n)| n)
                .unwrap_or_default(),
            WherePick::Vault(Scope::All) => tr("All vaults").to_owned(),
            WherePick::Space(id) => s
                .spaces
                .iter()
                .find(|sp| sp.id == *id)
                .map(|sp| crate::i18n::space(&sp.name))
                .unwrap_or_default(),
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// A tile: its id, icon, name, figure, words under it, colour, and what it shows.
type Tile = (
    &'static str,
    &'static str,
    &'static str,
    String,
    String,
    Hsla,
    Option<IssueKind>,
);

/// One line of the list: an item, or the items sharing one password (mockup 77a).
struct Line<'a> {
    items: Vec<(&'a cleis_core::Entry, &'a [Issue])>,
}

impl Line<'_> {
    fn first(&self) -> &cleis_core::Entry {
        self.items[0].0
    }
    /// The problems of the line, its worst first (all the items share the password's ones).
    fn issues(&self) -> Vec<Issue> {
        let mut out: Vec<Issue> = vec![];
        for (_, is) in &self.items {
            for i in is.iter() {
                if !out
                    .iter()
                    .any(|o| std::mem::discriminant(o) == std::mem::discriminant(i))
                {
                    out.push(*i);
                }
            }
        }
        let rank = |i: &Issue| match i {
            Issue::Leaked { .. } => 0,
            Issue::Reused { .. } => 1,
            Issue::Weak => 2,
            Issue::Old => 3,
            Issue::NoTwoFactor => 4,
        };
        out.sort_by_key(rank);
        out
    }
    fn oldest(&self) -> i64 {
        self.items
            .iter()
            .map(|(e, _)| e.password_changed)
            .min()
            .unwrap_or_default()
    }
}

pub fn page(s: &Session, t: &Tokens, cx: &mut Context<CleisApp>) -> impl IntoElement + use<> {
    let ui = &s.health;
    let entries: Vec<_> = s
        .entries
        .iter()
        // Mockup 63: a locked part is not judged.
        .filter(|e| !s.hides("vault", e.space))
        .cloned()
        .collect();
    // Audit L-3: an organization's items are judged by its policy.
    let own = Policy::default();
    // D-69: each organization's items by its own policy.
    let orgs: Vec<(String, Policy)> = s
        .all_orgs()
        .filter_map(|o| {
            o.policy().map(|p| {
                (
                    o.m.key(),
                    Policy {
                        min_length: p.min_length as usize,
                        max_age_days: p.max_age_days,
                        ..Policy::default()
                    },
                )
            })
        })
        .collect();
    let (findings, sum) = scan_with(
        &entries,
        |e| {
            s.org_of(e.space)
                .and_then(|o| orgs.iter().find(|(k, _)| *k == o.m.key()))
                .map_or(&own, |(_, p)| p)
        },
        cleis_core::now(),
        |e| crate::leaks::count(s, e),
    );
    // The lines: the findings in Where, those of one password together (mockup 77a); the
    // problems ignored apart (D-259, mockup 79d).
    let split: Vec<(&cleis_core::Entry, Vec<Issue>, Vec<Issue>)> = findings
        .iter()
        .filter_map(|f| {
            let e = entries.iter().find(|e| e.id == f.entry)?;
            in_places(s, &ui.places, e.space).then_some(())?;
            let (ign, live): (Vec<Issue>, Vec<Issue>) =
                f.issues.iter().partition(|i| is_ignored(s, e, i));
            Some((e, live, ign))
        })
        .collect();
    let here: Vec<(&cleis_core::Entry, &[Issue])> = split
        .iter()
        .filter(|(_, live, _)| !live.is_empty())
        .map(|(e, live, _)| (*e, live.as_slice()))
        .collect();
    let ignored: Vec<(&cleis_core::Entry, &[Issue])> = split
        .iter()
        .filter(|(_, _, ign)| ign.iter().any(|i| matches(i, IssueKind::Any)))
        .map(|(e, _, ign)| (*e, ign.as_slice()))
        .collect();
    let mut lines: Vec<Line> = vec![];
    let mut by_pw: std::collections::HashMap<[u8; 32], usize> = Default::default();
    for (e, is) in here.iter().copied() {
        let reused = is.iter().any(|i| matches!(i, Issue::Reused { .. }));
        if reused {
            let h = seamline_crypto::sha256(e.password.as_bytes());
            if let Some(&k) = by_pw.get(&h) {
                lines[k].items.push((e, is));
                continue;
            }
            by_pw.insert(h, lines.len());
        }
        lines.push(Line {
            items: vec![(e, is)],
        });
    }
    let counts = |k: IssueKind| {
        lines
            .iter()
            .filter(|l| l.issues().iter().any(|i| matches(i, k)))
            .count()
    };
    let reused_items: usize = lines
        .iter()
        .filter(|l| l.items.len() > 1)
        .map(|l| l.items.len())
        .sum();
    let reused_lines = lines.iter().filter(|l| l.items.len() > 1).count();
    let (n_all, n_leaked, n_weak, n_old) = (
        counts(IssueKind::Any),
        counts(IssueKind::Leaked),
        counts(IssueKind::Weak),
        counts(IssueKind::Old),
    );
    let mut shown: Vec<&Line> = lines
        .iter()
        .filter(|l| l.issues().iter().any(|i| matches(i, ui.only)))
        .collect();
    match ui.sort {
        HealthSort::Risk => {}
        HealthSort::Name => shown.sort_by_key(|l| l.first().name.to_lowercase()),
        HealthSort::Oldest => shown.sort_by_key(|l| l.oldest()),
    }
    let leak_on = s.prefs.leak_check == Some(true);
    // ---- the head: title, when, the leak check, Scan ----
    let checked = match (&s.leaks.at, s.leaks.running) {
        (_, true) => tr("Checking leaks…").to_owned(),
        (Some(at), _) => crate::trf!(
            "Checked {} · {}",
            crate::format::when_short(*at, cleis_core::now()),
            crate::i18n::plural(entries.len(), "{} item", "{} items")
        ),
        (None, _) => crate::i18n::plural(entries.len(), "{} item", "{} items"),
    };
    let leak_chip = div()
        .id("health-leak-chip")
        .cursor_pointer()
        .child(if leak_on {
            chip(t, Tone::Ok, tr("Leak check on"), false)
        } else {
            chip(t, Tone::Neutral, tr("Leak check off"), false)
        })
        .tooltip(tip(
            "Passwords compared with the ones found in data leaks (Have I Been Pwned)",
        ))
        .on_click(cx.listener(|this, _, _, cx| {
            if let Some(s) = this.session() {
                s.health.leak_ask = true;
            }
            cx.notify();
        }))
        .test_support();
    let head = div()
        .flex()
        .items_center()
        .gap(px(12.))
        .child(
            div()
                .text_size(TEXT_XL)
                .line_height(px(26.))
                .font_weight(W_STRONG)
                .child(tr("Health")),
        )
        .child(
            div()
                .id("health-checked")
                .text_size(TEXT_XS)
                .text_color(t.text_faint)
                .child(checked)
                .test_support(),
        )
        .child(leak_chip)
        .child(div().flex_1())
        .child(
            button("health-scan", t, BtnKind::Default, false)
                .child(icon("refresh", 16., t.text))
                .child(tr("Scan"))
                .tooltip(tip("Check again, leaks included"))
                .on_click(cx.listener(|this, _, _, cx| this.health_scan(cx)))
                .test_support(),
        );
    // ---- the tiles: what the list shows (No 2FA: a figure only) ----
    let mut tiles = div().flex().gap(px(8.));
    let leak_value = if leak_on {
        n_leaked.to_string()
    } else {
        "—".to_owned()
    };
    let spec: [Tile; 6] = [
        (
            "st-all",
            "check",
            "All issues",
            n_all.to_string(),
            crate::i18n::plural(entries.len(), "on {} item", "on {} items"),
            t.text_muted,
            Some(IssueKind::Any),
        ),
        (
            "st-leaked",
            "drop",
            "Leaked",
            leak_value,
            if leak_on {
                tr("seen in data leaks").to_owned()
            } else {
                tr("check off").to_owned()
            },
            t.danger_text,
            Some(IssueKind::Leaked),
        ),
        (
            "st-reused",
            "repeat",
            "Reused",
            reused_lines.to_string(),
            crate::i18n::plural(reused_items, "passwords · {} item", "passwords · {} items"),
            t.warning_text,
            Some(IssueKind::Reused),
        ),
        (
            "st-weak",
            "warn",
            "Weak",
            n_weak.to_string(),
            tr("easy to guess").to_owned(),
            tone_of(&Issue::Weak, t),
            Some(IssueKind::Weak),
        ),
        (
            "st-old",
            "clock",
            "Over a year",
            n_old.to_string(),
            tr("not changed").to_owned(),
            t.text_faint,
            Some(IssueKind::Old),
        ),
        (
            "st-2fa",
            "totp",
            "No 2FA",
            sum.no_two_factor.to_string(),
            tr("no code kept").to_owned(),
            t.text_faint,
            None,
        ),
    ];
    for (id, ico, label, value, sub, colour, kind) in spec {
        let on = kind == Some(ui.only);
        let leaked_off = kind == Some(IssueKind::Leaked) && !leak_on;
        let mut tile = div()
            .id(id)
            .flex_1()
            .min_w_0()
            .px(px(12.))
            .py(px(10.))
            .flex()
            .flex_col()
            .gap(px(4.))
            .rounded(RADIUS_MD)
            .border_1()
            // 13/12/2026 (user's request): the tile chosen is outlined in the app's accent,
            // no background of its own.
            .border_color(if on { t.focus } else { t.line })
            .bg(t.surface)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .text_size(TEXT_XS)
                    .text_color(if on { t.text } else { t.text_muted })
                    .child(icon(ico, 13., colour))
                    .child(div().truncate().child(tr(label))),
            )
            .child(
                div()
                    .text_size(px(20.))
                    .line_height(px(24.))
                    .font_weight(W_STRONG)
                    .child(value),
            )
            .child(
                div()
                    .text_size(TEXT_XS)
                    .text_color(t.text_faint)
                    .truncate()
                    .child(sub),
            );
        if let Some(k) = kind {
            tile = tile
                .cursor_pointer()
                .when(!on, |d| d.hover(|d| d.border_color(t.line_strong)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(s) = this.session() {
                        if leaked_off {
                            s.health.leak_ask = true;
                        } else {
                            s.health.only = k;
                        }
                    }
                    cx.notify();
                }));
        } else {
            tile = tile.tooltip(tip(
                "Items with a login and no 2FA code kept: a figure only",
            ));
        }
        tiles = tiles.child(tile.test_support());
    }
    // ---- Where, Sort, the filters in force, the find box ----
    let where_set = !ui.places.is_empty();
    let where_btn = div()
        .relative()
        .child(
            dropdown_button(
                "health-where",
                t,
                "folder",
                tr("Where"),
                places_label(s, &ui.places),
                where_set,
            )
            .on_click(cx.listener(|this, _, _, cx| {
                if let Some(s) = this.session() {
                    s.health.vault_menu = !s.health.vault_menu;
                    s.health.space_menu = false;
                }
                cx.notify();
            }))
            .test_support(),
        )
        .when(ui.vault_menu, |d| {
            d.child(popup_below_left(where_menu(s, t, cx), CONTROL_SM))
        });
    let sort_name = match ui.sort {
        HealthSort::Risk => tr("Most at risk"),
        HealthSort::Name => tr("Name"),
        HealthSort::Oldest => tr("Oldest change"),
    };
    let sort_btn = div()
        .relative()
        .child(
            dropdown_button(
                "health-sort",
                t,
                "sort",
                tr("Sort"),
                sort_name.into(),
                false,
            )
            .on_click(cx.listener(|this, _, _, cx| {
                if let Some(s) = this.session() {
                    s.health.space_menu = !s.health.space_menu;
                    s.health.vault_menu = false;
                }
                cx.notify();
            }))
            .test_support(),
        )
        .when(ui.space_menu, |d| {
            let mut m = menu_box(t).relative().w(px(200.));
            for (k, name) in [
                (HealthSort::Risk, "Most at risk"),
                (HealthSort::Name, "Name"),
                (HealthSort::Oldest, "Oldest change"),
            ] {
                let id = match k {
                    HealthSort::Risk => "hsort-risk",
                    HealthSort::Name => "hsort-name",
                    HealthSort::Oldest => "hsort-oldest",
                };
                m = m.child(
                    menu_item(id, t, None, tr(name), false)
                        .child(div().flex_1())
                        .when(ui.sort == k, |d| d.child(icon("check", 13., t.text)))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(s) = this.session() {
                                s.health.sort = k;
                                s.health.space_menu = false;
                            }
                            cx.notify();
                        }))
                        .test_support(),
                );
            }
            d.child(popup_below_left(drop_in(m), CONTROL_SM))
        });
    let filter_chip = |id: &'static str, key: &str, value: String, cx: &mut Context<CleisApp>| {
        div()
            .id(id)
            .h(px(24.))
            .pl(px(10.))
            .pr(px(4.))
            .flex()
            .items_center()
            .gap(px(6.))
            .rounded_full()
            .bg(t.set_bg)
            .text_size(TEXT_XS)
            .text_color(t.text)
            .child(
                div()
                    .text_color(t.set_text)
                    .child(crate::i18n::tr_owned(key)),
            )
            .child(div().max_w(px(220.)).truncate().child(value))
            .child(
                div()
                    .id(SharedString::from(format!("{id}-x")))
                    .size(px(16.))
                    .rounded_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(|d| d.bg(t.surface_hover))
                    .child(icon("x", 11., t.set_text))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(s) = this.session() {
                            if id == "hchip-only" {
                                s.health.only = IssueKind::Any;
                            } else {
                                s.health.places.clear();
                            }
                        }
                        cx.notify();
                    }))
                    .test_support(),
            )
            .test_support()
    };
    let only_name = match ui.only {
        IssueKind::Leaked => Some(tr("Leaked")),
        IssueKind::Reused => Some(tr("Reused")),
        IssueKind::Weak => Some(tr("Weak")),
        IssueKind::Old => Some(tr("Over a year")),
        _ => None,
    };
    let bar = div()
        .flex()
        .items_center()
        .gap(px(8.))
        .child(where_btn)
        .child(sort_btn)
        .when_some(only_name, |d, n| {
            d.child(filter_chip("hchip-only", "Showing", n.to_owned(), cx))
        })
        .when(where_set, |d| {
            d.child(filter_chip(
                "hchip-where",
                "Where",
                places_label(s, &ui.places),
                cx,
            ))
        })
        .when(only_name.is_some() || where_set, |d| {
            d.child(
                div()
                    .id("hchip-clear")
                    .text_size(TEXT_XS)
                    .text_color(t.text_muted)
                    .underline()
                    .cursor_pointer()
                    .child(tr("Clear"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(s) = this.session() {
                            s.health.only = IssueKind::Any;
                            s.health.places.clear();
                        }
                        cx.notify();
                    }))
                    .test_support(),
            )
        })
        .child(div().flex_1())
        .child(div().w(px(300.)).child(find_box(ui, t, cx)));
    // ---- the list ----
    let head_cell = |w: f32, label: &str| {
        let d = div()
            .px(px(8.))
            .whitespace_nowrap()
            .overflow_hidden()
            .text_ellipsis()
            .child(crate::i18n::tr_owned(label));
        if w > 0. {
            d.w(px(w)).flex_none()
        } else {
            d.flex_1().min_w_0()
        }
    };
    let mut table = div().flex().flex_col().child(
        div()
            .h(px(32.))
            .px(px(8.))
            .flex()
            .items_center()
            .border_b_1()
            .border_color(t.line)
            .text_size(TEXT_XS)
            .font_weight(W_MEDIUM)
            .text_color(t.text_muted)
            .child(div().w(px(LEAD_W)).flex_none())
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .px(px(8.))
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .child(tr("Item"))
                    .child(
                        icon_button("health-eye-all", t, "eye", true)
                            .tooltip(crate::ui::tip(if ui.reveal_all {
                                tr("Hide the passwords")
                            } else {
                                tr("Show the passwords")
                            }))
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some(s) = this.session() {
                                    s.health.reveal_all = !s.health.reveal_all;
                                    s.health.revealed.clear();
                                }
                                cx.notify();
                            }))
                            .test_support(),
                    ),
            )
            .child(head_cell(0., "Problem"))
            .child(head_cell(WHERE_W, "Where"))
            .child(head_cell(CHANGED_W, "Last changed"))
            .child(head_cell(ACT_W, ""))
            .child(div().w(px(MORE_W)).flex_none()),
    );
    for l in shown.iter().take(200) {
        table = table.child(line_row(s, l, t, cx));
        if l.items.len() > 1 && ui.open.contains(&l.first().id) {
            for (e, is) in &l.items {
                table = table.child(kid_row(s, e, is, t, cx));
            }
        }
    }
    // D-259 (mockup 79d): the ignored lines, in a section folded under the list.
    if !ignored.is_empty() {
        let unfolded = s.prefs.folded_sections.contains(IGNORED_OPEN);
        table = table.child(
            div()
                .id("health-ignored")
                .h(px(36.))
                .px(px(8.))
                .flex()
                .items_center()
                .gap(px(8.))
                .border_b_1()
                .border_color(t.line)
                .cursor_pointer()
                .hover(|d| d.bg(t.surface_hover))
                .text_size(TEXT_SM)
                .font_weight(W_MEDIUM)
                .text_color(t.text_muted)
                .child(
                    div()
                        .w(px(LEAD_W))
                        .flex_none()
                        .flex()
                        .justify_center()
                        .child(icon(
                            if unfolded { "chevron" } else { "chevronR" },
                            13.,
                            t.text_muted,
                        )),
                )
                .child(icon("eyeOff", 13., t.text_muted))
                .child(tr("Ignored"))
                .child(
                    div()
                        .text_color(t.text_faint)
                        .font_weight(W_REGULAR)
                        .child(ignored.len().to_string()),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.update_prefs(
                        move |p| {
                            if !p.folded_sections.remove(IGNORED_OPEN) {
                                p.folded_sections.insert(IGNORED_OPEN.to_owned());
                            }
                        },
                        cx,
                    );
                }))
                .test_support(),
        );
        if unfolded {
            for (e, is) in &ignored {
                table = table.child(ignored_row(s, e, is, t, cx));
            }
        }
    }
    if shown.is_empty() {
        table = table.child(
            div()
                .p(px(24.))
                .flex()
                .justify_center()
                .gap(px(8.))
                .text_color(t.text_muted)
                .child(icon("check", 16., t.success_text))
                .child(tr("Nothing to fix")),
        );
    }
    // D-114 (mockup 50d): a password typed in the box shows the items using it instead.
    let typed = ui
        .find
        .as_ref()
        .map(|(i, _)| zeroize::Zeroizing::new(i.read(cx).value().to_string()))
        .unwrap_or_default();
    let found = (!typed.is_empty()).then(|| {
        let mut users = cleis_core::health::using_password(&entries, &typed);
        users.retain(|e| in_places(s, &ui.places, e.space));
        found_card(s, &users, &findings, t, cx)
    });
    // Have I Been Pwned's terms: its results are shown with its name and a link.
    let foot = div()
        .flex()
        .items_center()
        .gap(px(6.))
        .text_size(TEXT_XS)
        .text_color(t.text_faint)
        .child(icon("drop", 11., t.text_faint))
        .child(tr("Leaks:"))
        .child(
            div()
                .id("health-hibp")
                .underline()
                .cursor_pointer()
                .text_color(t.text_muted)
                .child("Have I Been Pwned")
                .on_click(|_, _, cx| cx.open_url("https://haveibeenpwned.com"))
                .test_support(),
        )
        .child(tr(
            "· only the start of a fingerprint of each password leaves this computer",
        ));
    let body = div()
        .flex()
        .flex_col()
        .gap(px(14.))
        .child(head)
        .child(tiles)
        .child(bar)
        .when_some(found, |d, card| d.child(card))
        .when(typed.is_empty(), |d| {
            d.child(
                div()
                    .rounded(RADIUS_LG)
                    .border_1()
                    .border_color(t.line)
                    .bg(t.surface)
                    .overflow_hidden()
                    .child(table)
                    .id("health-list")
                    .test_support(),
            )
        })
        .when(leak_on, |d| d.child(foot));
    div()
        .flex_1()
        .min_h_0()
        .relative()
        .flex()
        .child(crate::scroll::area(
            "health",
            &s.scrolls,
            div()
                .id("health")
                .flex_1()
                .overflow_y_scroll()
                .px(px(32.))
                .py(px(22.))
                .child(div().max_w(px(1240.)).mx_auto().child(body)),
            t,
            cx,
        ))
        .when(ui.leak_ask, |d| d.child(leak_dialog(s, t, cx)))
}

/// A button that opens a menu, naming what it sets and its value ("Where  All vaults ⌄").
fn dropdown_button(
    id: &'static str,
    t: &Tokens,
    ico: &str,
    key: &str,
    value: String,
    set: bool,
) -> gpui_kit::Stateful<gpui_kit::Div> {
    div()
        .id(id)
        .h(CONTROL_SM)
        .px(px(9.))
        .flex()
        .items_center()
        .gap(px(7.))
        .rounded(RADIUS_MD)
        .border_1()
        .border_color(if set { t.focus } else { t.line_strong })
        .bg(t.surface)
        .cursor_pointer()
        .hover(|d| d.bg(t.surface_hover))
        .text_size(TEXT_SM)
        .child(icon(ico, 13., t.text_muted))
        .child(div().text_color(t.text_faint).child(key.to_owned()))
        .child(div().max_w(px(260.)).truncate().child(value))
        .child(icon("chevron", 12., t.text_muted))
}

/// Mockup 77b: the vaults, then each one's spaces, ticked; Everywhere unticks them all.
fn where_menu(s: &Session, t: &Tokens, cx: &mut Context<CleisApp>) -> impl IntoElement {
    let ui = &s.health;
    let head = |label: String| {
        div()
            .px(px(8.))
            .pt(px(6.))
            .pb(px(2.))
            .text_size(TEXT_XS)
            .font_weight(W_MEDIUM)
            .text_color(t.text_faint)
            .child(label)
    };
    let count =
        |space_of: &dyn Fn(SpaceId) -> bool| s.entries.iter().filter(|e| space_of(e.space)).count();
    let row = |id: String, label: String, n: usize, pick: WherePick, cx: &mut Context<CleisApp>| {
        let on = ui.places.contains(&pick);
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
            .child(tick_box(t, on))
            .child(div().flex_1().truncate().child(label))
            .child(
                div()
                    .text_size(TEXT_XS)
                    .text_color(t.text_faint)
                    .child(n.to_string()),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                if let Some(s) = this.session() {
                    let p = &mut s.health.places;
                    if let Some(i) = p.iter().position(|x| *x == pick) {
                        p.remove(i);
                    } else {
                        p.push(pick.clone());
                    }
                }
                cx.notify();
            }))
            .test_support()
    };
    let mut m = menu_box(t).relative().w(px(280.)).max_h(px(460.));
    let orgs = s.org_tabs();
    if !orgs.is_empty() {
        m = m.child(head(tr("Vaults").to_owned()));
        let personal = Scope::Personal;
        m = m.child(row(
            "hv-personal".into(),
            s.personal_name(),
            count(&|sp| s.scope_has(&personal, sp)),
            WherePick::Vault(Scope::Personal),
            cx,
        ));
        for (key, name) in &orgs {
            let scope = Scope::Org(key.clone());
            let n = count(&|sp| s.scope_has(&scope, sp));
            m = m.child(row(
                format!("hv-{key}"),
                name.clone(),
                n,
                WherePick::Vault(scope),
                cx,
            ));
        }
        m = m.child(div().h(px(1.)).bg(t.line).mx(px(2.)).my(px(4.)));
    }
    let mut groups: Vec<(String, Scope)> = vec![(s.personal_name(), Scope::Personal)];
    for (key, name) in &orgs {
        groups.push((name.clone(), Scope::Org(key.clone())));
    }
    for (name, scope) in groups {
        let spaces: Vec<_> = s
            .spaces
            .iter()
            .filter(|sp| !sp.for_contacts && s.scope_has(&scope, sp.id))
            .collect();
        if spaces.is_empty() {
            continue;
        }
        m = m.child(head(if orgs.is_empty() {
            tr("Spaces").to_owned()
        } else {
            crate::trf!("Spaces of {}", name)
        }));
        for sp in spaces {
            let id = sp.id;
            m = m.child(row(
                format!("hs-{id}"),
                crate::i18n::space(&sp.name),
                count(&|x| x == id),
                WherePick::Space(id),
                cx,
            ));
        }
    }
    m = m
        .child(div().h(px(1.)).bg(t.line).mx(px(2.)).my(px(4.)))
        .child(
            menu_item("hw-all", t, Some("x"), tr("Everywhere"), false)
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Some(s) = this.session() {
                        s.health.places.clear();
                        s.health.vault_menu = false;
                    }
                    cx.notify();
                }))
                .test_support(),
        );
    drop_in(m)
}

/// The logo of an item (its first letter) or of a shared password (the first three overlapped).
fn logos(t: &Tokens, items: &[(&cleis_core::Entry, &[Issue])]) -> AnyElement {
    if items.len() == 1 {
        return site_icon(t, items[0].0.name.chars().next().unwrap_or('?'), 22.).into_any_element();
    }
    let mut row = div().flex();
    for (k, (e, _)) in items.iter().take(3).enumerate() {
        row = row.child(
            div()
                .when(k > 0, |d| d.ml(px(-6.)))
                .rounded(RADIUS_SM)
                .border_2()
                .border_color(t.surface)
                .child(site_icon(t, e.name.chars().next().unwrap_or('?'), 18.)),
        );
    }
    row.into_any_element()
}

/// A line's password shown under its name (its eye), or its login.
fn sub_line(s: &Session, e: &cleis_core::Entry, t: &Tokens) -> gpui_kit::Div {
    let shown = shown_pw(s, e) == Some(true);
    div()
        .text_size(TEXT_XS)
        .text_color(if shown { t.text } else { t.text_faint })
        .when(shown, |d| d.font_family(FONT_MONO))
        .truncate()
        .child(if shown {
            e.password.clone()
        } else {
            e.username.clone()
        })
}

/// The eye of a line: its password in clear under its name.
fn eye(s: &Session, e: &cleis_core::Entry, t: &Tokens, cx: &mut Context<CleisApp>) -> AnyElement {
    let id = e.id;
    let Some(on) = shown_pw(s, e) else {
        return div().into_any_element();
    };
    icon_button(
        SharedString::from(format!("health-eye-{id}")),
        t,
        "eye",
        true,
    )
    .tooltip(crate::ui::tip(if on {
        tr("Hide the password")
    } else {
        tr("Show the password")
    }))
    .on_click(cx.listener(move |this, _, _, cx| {
        cx.stop_propagation();
        if let Some(s) = this.session() {
            if s.health.reveal_all {
                // From all shown: this one masked, the others stay.
                s.health.reveal_all = false;
                s.health.revealed = s
                    .entries
                    .iter()
                    .map(|x| x.id)
                    .filter(|x| *x != id)
                    .collect();
            } else if !s.health.revealed.remove(&id) {
                s.health.revealed.insert(id);
            }
        }
        cx.notify();
    }))
    .test_support()
    .into_any_element()
}

/// The Problem cell: the worst one named in its colour, the others in small.
fn problem_cell(issues: &[Issue], t: &Tokens, also_leaked_count: bool) -> gpui_kit::Div {
    let mut cell = div()
        .flex_1()
        .min_w_0()
        .px(px(8.))
        .flex()
        .items_center()
        .gap(px(10.))
        .overflow_hidden();
    let Some(first) = issues.first() else {
        return cell;
    };
    cell = cell.child(
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(7.))
            .font_weight(W_MEDIUM)
            .whitespace_nowrap()
            .child(div().size(px(8.)).rounded_full().bg(tone_of(first, t)))
            .child(issue_name(first)),
    );
    let mut also = div().flex().gap(px(4.)).overflow_hidden();
    let rest: Vec<&Issue> = if also_leaked_count {
        issues.iter().collect()
    } else {
        issues.iter().skip(1).collect()
    };
    for i in rest {
        if also_leaked_count && std::ptr::eq(i, first) && !matches!(i, Issue::Leaked { .. }) {
            continue;
        }
        also = also.child(
            div()
                .h(px(18.))
                .px(px(5.))
                .flex()
                .flex_none()
                .items_center()
                .rounded(RADIUS_SM)
                .border_1()
                .border_color(t.line)
                .text_size(px(11.))
                .text_color(t.text_muted)
                .whitespace_nowrap()
                .child(issue_also(i)),
        );
    }
    cell.child(also)
}

/// The Change button of a line (or Add 2FA), the item opened in the Vault with a new password.
fn change_btn(
    s: &Session,
    id: EntryId,
    label: &'static str,
    password: bool,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> AnyElement {
    let open_here = s.health.change.as_ref().map(|(e, _)| *e);
    button(
        SharedString::from(format!("fix-{id}")),
        t,
        BtnKind::Default,
        true,
    )
    .when(open_here == Some(id), |b| b.border_color(t.focus))
    .child(tr(label))
    // The item opens in the Vault (D-140, 30/11/2026): the new password is proposed
    // there, under its box.
    .on_click(cx.listener(move |this, _, window, cx| {
        cx.stop_propagation();
        this.fix_from_health(id, false, window, cx);
        if password {
            this.open_health_change(id, window, cx)
        }
    }))
    .test_support()
    .into_any_element()
}

fn line_row(s: &Session, l: &Line, t: &Tokens, cx: &mut Context<CleisApp>) -> AnyElement {
    let e = l.first();
    let first = e.id;
    let group = l.items.len() > 1;
    let open = group && s.health.open.contains(&first);
    let issues = l.issues();
    let (name, sub) = if group {
        (
            // 14/12/2026 (user's remark): the number of items alone.
            crate::i18n::plural(l.items.len(), "{} item", "{} items"),
            div()
                .text_size(TEXT_XS)
                .text_color(t.text_faint)
                .truncate()
                .child(
                    l.items
                        .iter()
                        .map(|(e, _)| e.name.clone())
                        .collect::<Vec<_>>()
                        .join(", "),
                ),
        )
    } else {
        (e.name.clone(), sub_line(s, e, t))
    };
    let mut places: Vec<String> = vec![];
    for (e, _) in &l.items {
        let (vault, folder) = s.folder_label(e.space, true);
        let p = if group || vault.is_empty() {
            folder
        } else {
            format!("{vault} › {folder}")
        };
        if !places.contains(&p) {
            places.push(p);
        }
    }
    let password = issues.iter().any(|i| !matches!(i, Issue::NoTwoFactor));
    // D-259: the problem "Ignore" accepts: the line's worst one shown.
    let main = issues.iter().copied().find(|i| matches(i, IssueKind::Any));
    let ids: Vec<EntryId> = l.items.iter().map(|(e, _)| e.id).collect();
    div()
        .id(SharedString::from(format!("hline-{first}")))
        .min_h(px(44.))
        .px(px(8.))
        .flex()
        .items_center()
        .border_b_1()
        .border_color(t.line)
        .when(group, |d| {
            d.cursor_pointer()
                .hover(|d| d.bg(t.surface_hover))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(s) = this.session()
                        && !s.health.open.remove(&first)
                    {
                        s.health.open.insert(first);
                    }
                    cx.notify();
                }))
        })
        .child(
            div()
                .w(px(LEAD_W))
                .flex_none()
                .flex()
                .justify_center()
                .when(group, |d| {
                    d.child(icon(
                        if open { "chevron" } else { "chevronR" },
                        13.,
                        t.text_muted,
                    ))
                }),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .px(px(8.))
                .flex()
                .items_center()
                .gap(px(8.))
                .child(logos(t, &l.items))
                .child(
                    div()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(div().font_weight(W_MEDIUM).truncate().child(name))
                        .child(sub),
                )
                .when(!group, |d| d.child(eye(s, e, t, cx))),
        )
        .child(problem_cell(&issues, t, false))
        .child(
            div()
                .w(px(WHERE_W))
                .flex_none()
                .px(px(8.))
                .text_color(t.text_muted)
                .truncate()
                .child(places.join(", ")),
        )
        .child(
            div()
                .w(px(CHANGED_W))
                .flex_none()
                .px(px(8.))
                .text_color(t.text_muted)
                .child(crate::format::date(l.oldest())),
        )
        .child(
            div()
                .w(px(ACT_W))
                .flex_none()
                .px(px(8.))
                .flex()
                .items_center()
                .gap(px(6.))
                // 14/12/2026 (user's remark): Change, Change… and Add 2FA in a slot of one
                // width, so the Ignore icons line up.
                .child(div().w(px(CHANGE_W)).flex_none().flex().child(if group {
                    button(
                        SharedString::from(format!("hgroup-{first}")),
                        t,
                        BtnKind::Default,
                        true,
                    )
                    .child(tr("Change…"))
                    .tooltip(tip(
                        "Change each one: a new password for each item, one after the other",
                    ))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.health_change_group(first, window, cx);
                    }))
                    .test_support()
                    .into_any_element()
                } else {
                    change_btn(
                        s,
                        first,
                        if password { "Change" } else { "Add 2FA" },
                        password,
                        t,
                        cx,
                    )
                }))
                // D-259 (mockup 79d): the line's problem accepted.
                .when_some(main, |d, i| {
                    let ids = ids.clone();
                    d.child(
                        icon_button(
                            SharedString::from(format!("hignore-{first}")),
                            t,
                            "eyeOff",
                            true,
                        )
                        .tooltip(crate::ui::tip(crate::trf!("Ignore {}", issue_word(&i))))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.ignore_health(&ids, Some(i), cx);
                        }))
                        .test_support(),
                    )
                }),
        )
        .child(line_more(s, first, &ids, main, t, cx))
        .test_support()
        .into_any_element()
}

/// D-259: the word of a problem in "Ignore …" (no count).
fn issue_word(i: &Issue) -> String {
    match i {
        Issue::Reused { .. } => tr("Reused").to_owned(),
        _ => issue_name(i),
    }
}

/// D-259 (mockup 79d): a line's ⋯ and its menu: Ignore its problem, Ignore all, Open the item.
fn line_more(
    s: &Session,
    first: EntryId,
    ids: &[EntryId],
    main: Option<Issue>,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> impl IntoElement {
    let open = s.health.line_menu == Some(first);
    let menu = open.then(|| {
        let mut m = menu_box(t).relative().w(px(220.));
        if let Some(i) = main {
            let ids = ids.to_vec();
            m = m.child(
                menu_item(
                    "hm-ignore",
                    t,
                    Some("eyeOff"),
                    crate::trf!("Ignore {}", issue_word(&i)),
                    false,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.ignore_health(&ids, Some(i), cx);
                }))
                .test_support(),
            );
        }
        let all = ids.to_vec();
        m = m
            .child(
                menu_item("hm-ignore-all", t, Some("eyeOff"), tr("Ignore all"), false)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.ignore_health(&all, None, cx);
                    }))
                    .test_support(),
            )
            .child(div().h(px(1.)).my(px(4.)).bg(t.line))
            .child(
                menu_item("hm-open", t, Some("external"), tr("Open the item"), false)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        if let Some(s) = this.session() {
                            s.health.line_menu = None;
                        }
                        this.fix_from_health(first, false, window, cx);
                    }))
                    .test_support(),
            );
        popup_below(
            drop_in(m.occlude().on_mouse_down_out(cx.listener(|this, _, _, cx| {
                if let Some(s) = this.session() {
                    s.health.line_menu = None;
                }
                cx.notify();
            }))),
            CONTROL_SM,
        )
    });
    div()
        .w(px(MORE_W))
        .flex_none()
        .relative()
        .child(
            icon_button(
                SharedString::from(format!("hmore-{first}")),
                t,
                "more",
                true,
            )
            .tooltip(crate::ui::tip(tr("More")))
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                if let Some(s) = this.session() {
                    s.health.line_menu = if s.health.line_menu == Some(first) {
                        None
                    } else {
                        Some(first)
                    };
                }
                cx.notify();
            }))
            .test_support(),
        )
        .children(menu)
}

/// D-259 (mockup 79d): an item whose problems were ignored, faint, with "Stop ignoring".
fn ignored_row(
    s: &Session,
    e: &cleis_core::Entry,
    issues: &[Issue],
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> AnyElement {
    let id = e.id;
    let (vault, folder) = s.folder_label(e.space, true);
    let place = if vault.is_empty() {
        folder
    } else {
        format!("{vault} › {folder}")
    };
    let shown: Vec<Issue> = issues
        .iter()
        .copied()
        .filter(|i| matches(i, IssueKind::Any))
        .collect();
    div()
        .id(SharedString::from(format!("hignored-{id}")))
        .min_h(px(44.))
        .px(px(8.))
        .flex()
        .items_center()
        .border_b_1()
        .border_color(t.line)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .items_center()
                .opacity(0.6)
                .child(div().w(px(LEAD_W)).flex_none())
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .px(px(8.))
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(logos(t, &[(e, issues)]))
                        .child(
                            div()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .child(div().font_weight(W_MEDIUM).truncate().child(e.name.clone()))
                                .child(sub_line(s, e, t)),
                        ),
                )
                .child(problem_cell(&shown, t, false))
                .child(
                    div()
                        .w(px(WHERE_W))
                        .flex_none()
                        .px(px(8.))
                        .text_color(t.text_muted)
                        .truncate()
                        .child(place),
                )
                .child(
                    div()
                        .w(px(CHANGED_W))
                        .flex_none()
                        .px(px(8.))
                        .text_color(t.text_muted)
                        .child(crate::format::date(e.password_changed)),
                ),
        )
        .child(
            div()
                .w(px(ACT_W + MORE_W))
                .flex_none()
                .px(px(8.))
                .flex()
                .child(
                    button(
                        SharedString::from(format!("hunignore-{id}")),
                        t,
                        BtnKind::Default,
                        true,
                    )
                    .child(tr("Stop ignoring"))
                    .on_click(cx.listener(move |this, _, _, cx| this.unignore_health(id, cx)))
                    .test_support(),
                ),
        )
        .test_support()
        .into_any_element()
}

/// An item of an unfolded shared password, on its guide line, with its own Change.
fn kid_row(
    s: &Session,
    e: &cleis_core::Entry,
    _issues: &[Issue],
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> AnyElement {
    let id = e.id;
    div()
        .id(SharedString::from(format!("hkid-{id}")))
        .h(px(38.))
        .px(px(8.))
        .flex()
        .items_center()
        .bg(t.surface_raised)
        .border_b_1()
        .border_color(t.line)
        .child(
            div()
                .w(px(LEAD_W))
                .flex_none()
                .h_full()
                .flex()
                .justify_center()
                .child(div().w(px(1.)).h_full().bg(t.line_strong)),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .px(px(8.))
                .flex()
                .items_center()
                .gap(px(8.))
                .child(site_icon(t, e.name.chars().next().unwrap_or('?'), 20.))
                .child(
                    div()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(div().truncate().child(e.name.clone()))
                        .child(sub_line(s, e, t)),
                )
                .child(eye(s, e, t, cx)),
        )
        .child(div().flex_1())
        .child(
            div()
                .w(px(WHERE_W))
                .flex_none()
                .px(px(8.))
                .text_color(t.text_muted)
                .truncate()
                .child(place_of(s, e)),
        )
        .child(
            div()
                .w(px(CHANGED_W))
                .flex_none()
                .px(px(8.))
                .text_color(t.text_muted)
                .child(crate::format::date(e.password_changed)),
        )
        .child(
            div()
                .w(px(ACT_W))
                .flex_none()
                .px(px(8.))
                .child(change_btn(s, id, "Change", true, t, cx)),
        )
        .test_support()
        .into_any_element()
}

/// Mockup 77c: the question asked once (and again from the chip).
fn leak_dialog(s: &Session, t: &Tokens, cx: &mut Context<CleisApp>) -> AnyElement {
    let on = s.prefs.leak_check == Some(true);
    scrim(t)
        .child(
            dialog_box(t)
                .id("health-leak-dialog")
                .w(px(480.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .child(
                            div()
                                .size(px(34.))
                                .rounded(RADIUS_MD)
                                .bg(t.danger_bg)
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(icon("drop", 17., t.danger_text)),
                        )
                        .child(
                            div()
                                .text_size(TEXT_LG)
                                .font_weight(W_STRONG)
                                .child(tr("Check for leaked passwords?")),
                        ),
                )
                .child(
                    div()
                        .text_color(t.text_muted)
                        .line_height(px(20.))
                        .child(tr("Cleis compares your passwords with the ones found in data leaks (Have I Been Pwned). No password leaves this computer: only the first 5 characters of its SHA-1 fingerprint are sent, at each start and each scan.")),
                )
                .child(
                    div()
                        .flex()
                        .justify_end()
                        .gap(px(8.))
                        .child(
                            button("leak-no", t, BtnKind::Default, false)
                                .child(if on { tr("Turn off") } else { tr("Not now") })
                                .on_click(cx.listener(|this, _, _, cx| this.answer_leaks(false, cx)))
                                .test_support(),
                        )
                        .child(
                            button("leak-yes", t, BtnKind::Primary, false)
                                .child(tr("Check"))
                                .on_click(cx.listener(|this, _, _, cx| this.answer_leaks(true, cx)))
                                .test_support(),
                        ),
                )
                .test_support(),
        )
        .into_any_element()
}

impl CleisApp {
    /// Scan: the report again, and the leaks asked again when the check is on.
    pub fn health_scan(&mut self, cx: &mut Context<Self>) {
        let ask = self.session().is_some_and(|s| s.prefs.leak_check.is_none());
        if ask {
            if let Some(s) = self.session() {
                s.health.leak_ask = true;
            }
            cx.notify();
            return;
        }
        self.check_leaks(true, cx);
        self.toast(tr("Scanned"), cx);
    }

    /// The answer to the question about leaks, kept (mockup 77c).
    pub fn answer_leaks(&mut self, yes: bool, cx: &mut Context<Self>) {
        if let Some(s) = self.session() {
            s.health.leak_ask = false;
            if !yes {
                s.leaks.seen.clear();
                s.leaks.at = None;
            }
        }
        self.update_prefs(|p| p.leak_check = Some(yes), cx);
        if yes {
            self.check_leaks(true, cx);
        }
        cx.notify();
    }

    /// "Change…" on a shared password: its first item opened with a new password; the others
    /// follow from the list, each with its own Change.
    pub fn health_change_group(
        &mut self,
        first: EntryId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(s) = self.session() {
            s.health.open.insert(first);
        }
        self.fix_from_health(first, false, window, cx);
        self.open_health_change(first, window, cx);
    }

    /// "Change" (mockup 43a): a card under the button proposes a new password, editable;
    /// nothing changes before Apply.
    pub fn open_health_change(&mut self, id: EntryId, window: &mut Window, cx: &mut Context<Self>) {
        let Ok(p) = cleis_core::generator::generate(&Default::default()) else {
            return;
        };
        let field = cx.new(|cx| {
            gpui_kit::component::input::InputState::new(window, cx).default_value(p.to_string())
        });
        field.update(cx, |i, cx| i.focus(window, cx));
        let sub = cx.subscribe_in(
            &field,
            window,
            |this, _, ev: &gpui_kit::component::input::InputEvent, _, cx| {
                if matches!(
                    ev,
                    gpui_kit::component::input::InputEvent::PressEnter { .. }
                ) {
                    this.apply_health_change(cx);
                }
            },
        );
        if let Some(s) = self.session() {
            s.health.change = Some((id, field));
            s.health.subs.push(sub);
        }
        cx.notify();
    }

    /// ↻: another password in the box.
    pub fn shuffle_health_change(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(field) = self
            .session()
            .and_then(|s| s.health.change.as_ref().map(|(_, f)| f.clone()))
        else {
            return;
        };
        if let Ok(p) = cleis_core::generator::generate(&Default::default()) {
            field.update(cx, |i, cx| i.set_value(p.to_string(), window, cx));
        }
    }

    /// Apply: the box's password becomes the item's (the old one goes to its history).
    pub fn apply_health_change(&mut self, cx: &mut Context<Self>) {
        let Some((id, field)) = self.session().and_then(|s| s.health.change.take()) else {
            return;
        };
        let p = field.read(cx).value().to_string();
        if p.is_empty() {
            if let Some(s) = self.session() {
                s.health.change = Some((id, field));
            }
            return;
        }
        self.update_entry(id, |e| e.set_password(p, None), cx);
        self.toast(tr("Password changed"), cx);
        cx.notify();
    }

    /// Opens the item in the vault: with a new generated password (the old one stays in its
    /// history) when the password is the problem, on the 2FA key box otherwise.
    /// D-259 (mockup 79d): the problem `kind` (`None`: all) of these items accepted, kept with
    /// their password's date (a new password makes them problems again).
    pub fn ignore_health(&mut self, ids: &[EntryId], kind: Option<Issue>, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        s.health.line_menu = None;
        let dated: Vec<(String, i64)> = ids
            .iter()
            .filter_map(|id| s.entries.iter().find(|e| e.id == *id))
            .map(|e| (e.id.to_string(), e.password_changed))
            .collect();
        let key = kind.map_or("all", |i| kind_key(&i)).to_owned();
        self.update_prefs(
            move |p| {
                for (id, at) in dated {
                    let x = p.health_ignored.entry(id).or_default();
                    if x.password_at != at {
                        x.kinds.clear();
                        x.password_at = at;
                    }
                    if !x.kinds.contains(&key) {
                        x.kinds.push(key.clone());
                    }
                }
            },
            cx,
        );
        if let Some(s) = self.session() {
            s.toast = Some(tr("Ignored").into());
        }
        cx.notify();
    }

    /// D-259: an item's problems are problems again.
    pub fn unignore_health(&mut self, id: EntryId, cx: &mut Context<Self>) {
        let k = id.to_string();
        self.update_prefs(
            move |p| {
                p.health_ignored.remove(&k);
            },
            cx,
        );
        cx.notify();
    }

    pub fn fix_from_health(
        &mut self,
        id: EntryId,
        password: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(s) = self.session() else { return };
        s.tab = Tab::Vault;
        s.filter = Filter::All;
        s.selected = Some(id);
        s.history_tab = false;
        s.link_contact_menu = false;
        s.refilter();
        cx.notify();
        if password {
            self.ensure_editor(window, cx);
            self.generate_password(id, window, cx);
        }
    }
}

/// Mockup 43a, D-140: in the Vault, under the item's password box; the password proposed (edit it
/// by hand if wanted), ↻ for another, Cancel and Apply.
pub fn change_card(
    e: &cleis_core::Entry,
    field: &gpui_kit::Entity<gpui_kit::component::input::InputState>,
    reveal: bool,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> impl IntoElement {
    use crate::ui::Input;
    let len = field.read(cx).value().chars().count();
    // D-184: where the site changes it (W3C "A Well-Known URL for Changing Passwords": the
    // site sends it on to its own page when it has one).
    let change_url = e.urls.first().and_then(|u| {
        let u = if u.contains("://") {
            u.clone()
        } else {
            format!("https://{u}")
        };
        let host = u.split("://").nth(1)?.split('/').next()?.to_owned();
        (!host.is_empty()).then(|| format!("https://{host}/.well-known/change-password"))
    });
    let current = if reveal {
        e.password.clone()
    } else {
        "•".repeat(e.password.chars().count().clamp(8, 16))
    };
    gpui_kit::deferred(crate::ui::drop_in(
        menu_box(t)
            .id("health-change")
            .top(px(62.))
            .left_0()
            .right_0()
            .p(px(12.))
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(site_icon(t, e.name.chars().next().unwrap_or('?'), 20.))
                    .child(div().flex_1().font_weight(W_MEDIUM).child(e.name.clone()))
                    .child(
                        div()
                            .text_size(TEXT_SM)
                            .text_color(t.text_muted)
                            .child(crate::trf!("{} characters", len)),
                    ),
            )
            // The password now, shown on request.
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div()
                            .w(px(64.))
                            .flex_none()
                            .text_size(TEXT_SM)
                            .text_color(t.text_muted)
                            .child(tr("Now")),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .font_family(FONT_MONO)
                            .text_color(t.text_muted)
                            .child(current),
                    )
                    .child(
                        icon_button("health-change-reveal", t, "eye", true)
                            .tooltip(crate::ui::tip(if reveal { tr("Hide") } else { tr("Show") }))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.set_reveal(!reveal, window, cx)
                            }))
                            .test_support(),
                    ),
            )
            .child(
                Input::new(field)
                    .id("health-new-password")
                    .font_family(FONT_MONO)
                    .suffix(
                        icon_button("health-shuffle", t, "refresh", true)
                            .tooltip(crate::ui::tip(tr("Another one")))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.shuffle_health_change(window, cx)
                            }))
                            .test_support(),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .justify_end()
                    .gap(px(8.))
                    .when_some(change_url, |d, url| {
                        d.child(
                            button("health-change-site", t, BtnKind::Ghost, true)
                                .child(icon("external", 13., t.text_muted))
                                .child(tr("Change it on the site"))
                                .tooltip(crate::ui::tip(tr(
                                    "Opens the site's page for changing the password, when it has one",
                                )))
                                .on_click(cx.listener(move |_, _, _, cx| cx.open_url(&url)))
                                .test_support(),
                        )
                        .child(div().flex_1().min_w(px(8.)))
                    })
                    .child(
                        button("health-change-cancel", t, BtnKind::Default, true)
                            .child(tr("Cancel"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some(s) = this.session() {
                                    s.health.change = None;
                                }
                                cx.notify();
                            }))
                            .test_support(),
                    )
                    .child(
                        button("health-change-apply", t, BtnKind::Primary, true)
                            .child(tr("Apply"))
                            .tooltip(crate::ui::tip(tr(
                                "The current password goes to the item's previous passwords",
                            )))
                            .on_click(cx.listener(|this, _, _, cx| this.apply_health_change(cx)))
                            .test_support(),
                    ),
            )
            .test_support(),
    ))
    .with_priority(2)
}

type ChangeBox = (
    EntryId,
    gpui_kit::Entity<gpui_kit::component::input::InputState>,
);

/// A line of the report: the item, its issues, where it is, when its password changed, and
/// "Change" (or "Add 2FA").
/// Whether a line shows its password: `None` when the member may not see it.
fn shown_pw(s: &Session, e: &cleis_core::Entry) -> Option<bool> {
    s.may_see(e)
        .then(|| s.health.reveal_all || s.health.revealed.contains(&e.id))
}

/// The Password column's heading: its eye shows or masks every password of the report.
fn password_head(ui: &HealthUi, t: &Tokens, cx: &mut Context<CleisApp>) -> impl IntoElement {
    div()
        .w(px(PW_W))
        .flex_none()
        .px(px(12.))
        .flex()
        .items_center()
        .gap(px(4.))
        .child(tr("Password"))
        .child(
            icon_button("health-eye-all", t, "eye", true)
                .tooltip(crate::ui::tip(if ui.reveal_all {
                    tr("Hide the passwords")
                } else {
                    tr("Show the passwords")
                }))
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Some(s) = this.session() {
                        s.health.reveal_all = !s.health.reveal_all;
                        s.health.revealed.clear();
                    }
                    cx.notify();
                }))
                .test_support(),
        )
}

/// A line's password: masked, or in clear when asked (its eye); nothing when it may not be seen.
fn password_cell(
    e: &cleis_core::Entry,
    shown: Option<bool>,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> impl IntoElement {
    let id = e.id;
    let cell = div()
        .w(px(PW_W))
        .flex_none()
        .px(px(12.))
        .flex()
        .items_center()
        .gap(px(4.));
    let Some(on) = shown else {
        return cell.child(div().text_color(t.text_faint).child("—"));
    };
    cell.child(
        div()
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .text_ellipsis()
            .whitespace_nowrap()
            .font_family(FONT_MONO)
            .text_color(if on { t.text } else { t.text_muted })
            .child(if on {
                e.password.clone()
            } else {
                "••••••••••".to_owned()
            }),
    )
    .child(
        icon_button(
            SharedString::from(format!("health-eye-{id}")),
            t,
            "eye",
            true,
        )
        .tooltip(crate::ui::tip(if on { tr("Hide") } else { tr("Show") }))
        .on_click(cx.listener(move |this, _, _, cx| {
            if let Some(s) = this.session() {
                if s.health.reveal_all {
                    // From all shown: this one masked, the others stay.
                    s.health.reveal_all = false;
                    s.health.revealed = s
                        .entries
                        .iter()
                        .map(|x| x.id)
                        .filter(|x| *x != id)
                        .collect();
                } else if !s.health.revealed.remove(&id) {
                    s.health.revealed.insert(id);
                }
            }
            cx.notify();
        }))
        .test_support(),
    )
}

#[allow(clippy::too_many_arguments)]
fn item_row(
    e: &cleis_core::Entry,
    issues: &[Issue],
    place: String,
    place_w: f32,
    change: Option<&ChangeBox>,
    shown: Option<bool>,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> gpui_kit::Div {
    let id = e.id;
    let mut chips = div().flex().gap(px(4.));
    for i in issues {
        chips = chips.child(match i {
            Issue::Leaked { .. } => chip(t, Tone::Danger, tr("Leaked"), false),
            Issue::Weak => chip(t, Tone::Danger, tr("Weak"), false),
            Issue::Reused { count } => chip(t, Tone::Warn, crate::trf!("Reused ×{}", count), false),
            Issue::Old => chip(t, Tone::Warn, tr("Over a year"), false),
            Issue::NoTwoFactor => chip(t, Tone::Neutral, tr("No 2FA"), false),
        });
    }
    // An item found by its password with nothing wrong: still changeable.
    let needs_password =
        issues.is_empty() || issues.iter().any(|i| !matches!(i, Issue::NoTwoFactor));
    let open_here = change.map(|(e, _)| *e);
    div()
        .h(ROW_H)
        .flex()
        .items_center()
        .border_b_1()
        .border_color(t.line)
        .child(
            div()
                .w(px(ITEM_W))
                .flex_none()
                .px(px(12.))
                .flex()
                .items_center()
                .gap(px(8.))
                .child(site_icon(t, e.name.chars().next().unwrap_or('?'), 20.))
                .child(
                    div()
                        .font_weight(W_MEDIUM)
                        .overflow_hidden()
                        .text_ellipsis()
                        .child(e.name.clone()),
                ),
        )
        .child(password_cell(e, shown, t, cx))
        // The issues give way first on a narrow window: never the button.
        .child(
            div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .px(px(12.))
                .child(chips),
        )
        .child(
            div()
                .w(px(place_w))
                .flex_none()
                .px(px(12.))
                .text_color(t.text_muted)
                .overflow_hidden()
                .text_ellipsis()
                .whitespace_nowrap()
                .child(place),
        )
        .child(
            div()
                .w(px(CHANGED_W))
                .flex_none()
                .px(px(12.))
                .text_color(t.text_muted)
                .child(crate::format::date(e.password_changed)),
        )
        .child(
            div().w(px(100.)).flex_none().px(px(12.)).relative().child(
                button(
                    SharedString::from(format!("fix-{id}")),
                    t,
                    BtnKind::Default,
                    true,
                )
                .when(open_here == Some(id), |b| b.border_color(t.focus))
                .child(if needs_password {
                    tr("Change")
                } else {
                    tr("Add 2FA")
                })
                // The item opens in the Vault (D-140, 30/11/2026): the new password is
                // proposed there, under its box.
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.fix_from_health(id, false, window, cx);
                    if needs_password {
                        this.open_health_change(id, window, cx)
                    }
                }))
                .test_support(),
            ),
        )
}

/// Mockup 50d: the box where a password is typed (masked, shown on request, cleared by ×).
fn find_box(ui: &HealthUi, t: &Tokens, cx: &mut Context<CleisApp>) -> impl IntoElement {
    use crate::ui::Input;
    let Some((field, _)) = ui.find.as_ref() else {
        return div().id("health-find-box").h(CONTROL_MD);
    };
    let has_text = !field.read(cx).value().is_empty();
    div().id("health-find-box").child(
        Input::new(field)
            .id("health-find")
            .prefix(icon("key", 14., t.text_muted))
            .suffix(
                div()
                    .flex()
                    .child(
                        icon_button("health-find-show", t, "eye", true)
                            .tooltip(crate::ui::tip(if ui.find_shown {
                                tr("Hide")
                            } else {
                                tr("Show")
                            }))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.health_find_reveal(window, cx)
                            }))
                            .test_support(),
                    )
                    .when(has_text, |d| {
                        d.child(
                            icon_button("health-find-clear", t, "x", true)
                                .tooltip(crate::ui::tip(tr("Clear")))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.health_find_clear(window, cx)
                                }))
                                .test_support(),
                        )
                    }),
            ),
    )
}

/// Mockup 50d: the items using the password typed, or that none does (50e).
fn found_card(
    s: &Session,
    users: &[&cleis_core::Entry],
    findings: &[cleis_core::health::Finding],
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> gpui_kit::AnyElement {
    if users.is_empty() {
        return section(t)
            .id("health-found-none")
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .text_color(t.text_muted)
                    .child(icon("check", 14., t.text_muted))
                    .child(tr("No item uses this password")),
            )
            .test_support()
            .into_any_element();
    }
    let n = users.len();
    let head_cell = |w: f32, label: &str| {
        let d = div()
            .px(px(12.))
            .whitespace_nowrap()
            .overflow_hidden()
            .text_ellipsis()
            .child(crate::i18n::tr_owned(label));
        if w > 0. {
            d.w(px(w)).flex_none()
        } else {
            d.flex_1()
        }
    };
    let mut card = div()
        .flex()
        .flex_col()
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .px(px(16.))
                .h(px(44.))
                .border_b_1()
                .border_color(t.line)
                .child(icon("key", 14., t.text_muted))
                .child(div().flex_1().child(if n == 1 {
                    tr("Used by 1 item").to_owned()
                } else {
                    crate::trf!("Used by {} items", n)
                }))
                .when(n > 1, |d| {
                    d.child(chip(t, Tone::Warn, crate::trf!("Reused ×{}", n), false))
                }),
        )
        .child(
            div()
                .h(px(30.))
                .flex()
                .items_center()
                .border_b_1()
                .border_color(t.line)
                .text_size(TEXT_XS)
                .font_weight(W_MEDIUM)
                .text_color(t.text_muted)
                .child(head_cell(ITEM_W, "Item"))
                .child(password_head(&s.health, t, cx))
                .child(head_cell(0., "Issues"))
                .child(head_cell(200., "Vault › Folder"))
                .child(head_cell(CHANGED_W, "Last changed"))
                .child(head_cell(100., "")),
        );
    for e in users {
        let issues: Vec<Issue> = findings
            .iter()
            .find(|f| f.entry == e.id)
            .map(|f| f.issues.clone())
            .unwrap_or_default();
        let (vault, folder) = s.folder_label(e.space, true);
        let place = if vault.is_empty() {
            folder
        } else {
            format!("{vault} › {folder}")
        };
        card = card.child(item_row(
            e,
            &issues,
            place,
            200.,
            s.health.change.as_ref(),
            shown_pw(s, e),
            t,
            cx,
        ));
    }
    section(t)
        .p_0()
        .overflow_hidden()
        .id("health-found")
        .child(card)
        .test_support()
        .into_any_element()
}

impl CleisApp {
    /// The find box needs the window: made at the next render of Health.
    pub fn ensure_health_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        if s.tab != Tab::Health || s.health.find.is_some() {
            return;
        }
        let field = cx.new(|cx| {
            gpui_kit::component::input::InputState::new(window, cx)
                .masked(true)
                .placeholder(tr("Find the items using a password"))
        });
        let sub = cx.subscribe_in(
            &field,
            window,
            |_, _, ev: &gpui_kit::component::input::InputEvent, _, cx| {
                if matches!(ev, gpui_kit::component::input::InputEvent::Change) {
                    cx.notify();
                }
            },
        );
        if let Some(s) = self.session() {
            s.health.find = Some((field, sub));
        }
    }

    fn health_find_reveal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        s.health.find_shown = !s.health.find_shown;
        let shown = s.health.find_shown;
        if let Some((f, _)) = s.health.find.as_ref().map(|(f, _)| (f.clone(), ())) {
            f.update(cx, |i, cx| i.set_masked(!shown, window, cx));
        }
        cx.notify();
    }

    /// ×: the box emptied (the report comes back).
    pub fn health_find_clear(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        s.health.change = None;
        if let Some((f, _)) = s.health.find.as_ref().map(|(f, _)| (f.clone(), ())) {
            f.update(cx, |i, cx| i.set_value("", window, cx));
        }
        cx.notify();
    }
}
