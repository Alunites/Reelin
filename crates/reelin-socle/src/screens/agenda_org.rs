//! The Calendar with an organization (0.3.0 lot 2, D-149; mockups Main, Cal-People, Cal-Team,
//! Notifications): the organization's calendar space, what each member's calendar shows, the
//! People of the sidebar and their picker, groups, the Team view, the bell and the answers to
//! invitations, and my calendar as others see it.

use super::agenda::{AgendaUi, face_sized, faces, hue, short_date, today};
use crate::app::{CleisApp, Session};
use crate::i18n::tr;
use crate::theme::*;
use crate::ui::*;
use cleis_core::org::{MemberView, Perm};
use cleis_core::work::{
    self, Answer, Event, Group, Mirror, MirrorItem, Person, Reply, Share, Task,
};
use cleis_core::{EventId, GroupId, MemberId, SpaceId, TaskId};
use gpui_kit::TestSupportExt;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::prelude::*;
use gpui_kit::{Context, Div, Entity, SharedString, Subscription, Window, div, px};
use std::collections::BTreeSet;

/// The People picker (mockup Cal-People): its search, the groups unfolded, a group being named.
pub struct Picker {
    pub search: Entity<InputState>,
    pub open: BTreeSet<GroupId>,
    pub naming: Option<(Entity<InputState>, Subscription)>,
    _sub: Subscription,
}

/// "Other time" being proposed for an invitation (mockup Notifications).
pub struct Proposal {
    pub event: EventId,
    pub day: i64,
    pub start: u16,
    pub note: Entity<InputState>,
}

// ---------- spaces and people ----------

/// Moves the organizations' calendar spaces out of the vault's spaces (they are never listed in
/// the Vault) into the calendar's.
pub fn take_calendars(s: &mut Session) {
    // Mockup 69d: the admins' space is never listed either.
    let (cal, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut s.spaces)
        .into_iter()
        .filter(|sp| !sp.admin)
        .partition(|sp| sp.calendar);
    s.spaces = rest;
    s.agenda.spaces = cal;
    // Lot 70 (D-245): the Billing space is never in the Vault either.
    crate::billing::take_spaces(s);
}

/// Reads every event, task, answer, group and published calendar this vault can open (the
/// calendar spaces taken out of `s.spaces` first, where it is filled: `take_calendars`).
pub fn reload(s: &mut Session) {
    let v = &s.vault;
    s.agenda.events = v.events().unwrap_or_default();
    s.agenda.tasks = v.tasks().unwrap_or_default();
    s.agenda.trash_events = v.trashed_events().unwrap_or_default();
    s.agenda.trash_tasks = v.trashed_tasks().unwrap_or_default();
    // No trash in the calendar (01/12/2026): what 0.3.1 put there is erased, but for the
    // deletions still to reach an account.
    let (keep, gone): (Vec<_>, Vec<_>) = std::mem::take(&mut s.agenda.trash_events)
        .into_iter()
        .partition(|e| {
            e.outside.as_ref().is_some_and(|r| {
                !r.id.is_empty()
                    && s.prefs
                        .calendar
                        .outside
                        .iter()
                        .any(|c| c.key == r.calendar && c.writable())
            })
        });
    for e in gone {
        let _ = v.purge_event(e.id);
    }
    s.agenda.trash_events = keep;
    for k in std::mem::take(&mut s.agenda.trash_tasks) {
        let _ = v.purge_task(k.id);
    }
    s.agenda.replies = v.replies().unwrap_or_default();
    s.agenda.groups = v.groups().unwrap_or_default();
    s.agenda.mirrors = v.mirrors().unwrap_or_default();
    s.agenda.org_subs = v.org_subs().unwrap_or_default();
    if org_subs_follow(s) {
        let _ = s.vault.set_preferences(&mut s.prefs);
    }
    // Mockup 63: My calendar locked stays out of the window.
    super::parts::stash_work(s);
}

/// Mockup 59h: the organizations' links for everyone among my calendars (read only, mine to
/// hide), those no longer for me taken away. Whether the preferences changed.
pub fn org_subs_follow(s: &mut Session) -> bool {
    let mut want: Vec<cleis_core::outside::OutsideCal> = vec![];
    for o in &s.agenda.org_subs {
        let Some(org) = o.space.and_then(|sp| s.org_of(sp)) else {
            continue;
        };
        let me = org.me().map(|m| m.id);
        let mine = o.groups.is_empty()
            || s.agenda
                .groups
                .iter()
                .any(|g| o.groups.contains(&g.id) && me.is_some_and(|m| g.members.contains(&m)));
        if !mine {
            continue;
        }
        want.push(cleis_core::outside::OutsideCal {
            key: format!("osub:{}", o.id),
            source: cleis_core::outside::Source::Link { url: o.url.clone() },
            name: o.name.clone(),
            colour: o.colour,
            own: None,
            shown: true,
            used: true,
            every: 360,
            read: None,
            error: None,
            rename: None,
            org: Some(org.m.key()),
            tasks: false,
            mine: false,
            share: None,
            keep: false,
        });
    }
    let p = &mut s.prefs.calendar.outside;
    let before = p.clone();
    p.retain(|c| c.org.is_none() || want.iter().any(|w| w.key == c.key));
    for w in want {
        match p.iter_mut().find(|c| c.key == w.key) {
            Some(c) => {
                c.name = w.name;
                c.colour = w.colour;
                c.source = w.source;
                c.org = w.org;
            }
            None => p.push(w),
        }
    }
    *p != before
}

/// The calendar space of the organization `key`, when this vault has its key.
pub fn calendar_of(s: &Session, key: &str) -> Option<SpaceId> {
    s.agenda
        .spaces
        .iter()
        .find(|sp| s.org_of(sp.id).is_some_and(|o| o.m.key() == key))
        .map(|sp| sp.id)
}

/// Whether `space` is an organization's calendar.
pub fn is_calendar(ui: &AgendaUi, space: SpaceId) -> bool {
    ui.spaces.iter().any(|sp| sp.id == space)
}

/// Me, in the organization of `space`.
pub fn me_in(s: &Session, space: SpaceId) -> Option<MemberId> {
    s.org_of(space).and_then(|o| o.me()).map(|m| m.id)
}

/// Me, in every organization.
pub fn my_ids(s: &Session) -> Vec<MemberId> {
    s.all_orgs().filter_map(|o| o.me().map(|m| m.id)).collect()
}

/// A member of one of the organizations.
pub fn member(s: &Session, id: MemberId) -> Option<&MemberView> {
    s.all_orgs()
        .filter_map(|o| o.state.as_ref())
        .find_map(|st| st.members.iter().find(|m| m.id == id))
}

/// The organization's members, myself left out, by name.
fn colleagues(s: &Session) -> Vec<&MemberView> {
    let me = my_ids(s);
    let mut seen = BTreeSet::new();
    let mut v: Vec<&MemberView> = s
        .all_orgs()
        .filter_map(|o| o.state.as_ref())
        .flat_map(|st| st.members.iter())
        .filter(|m| !m.revoked && !me.contains(&m.id) && seen.insert(m.id))
        .collect();
    v.sort_by_key(|m| m.name.to_lowercase());
    v
}

/// The people whose calendars are shown: those ticked under People, and the members of the
/// groups ticked.
pub fn shown_people(s: &Session) -> Vec<MemberId> {
    let p = &s.prefs.calendar;
    let mut v: Vec<MemberId> = p
        .people
        .iter()
        .filter(|m| !p.hidden.contains(m))
        .copied()
        .collect();
    for g in s
        .agenda
        .groups
        .iter()
        .filter(|g| p.groups_on.contains(&g.id))
    {
        for m in &g.members {
            if !v.contains(m) {
                v.push(*m);
            }
        }
    }
    // 09/12/2026 (user's request): a person shown alone shows even unticked.
    if let Some(super::agenda::Solo::Person(m)) = &s.agenda.solo
        && !v.contains(m)
    {
        v.push(*m);
    }
    let me = my_ids(s);
    v.retain(|m| !me.contains(m));
    v
}

/// Whether the grid shows `e`: mine (personal, or I am its author or one of its people), the
/// Team calendar's, or a shown person's.
pub fn shows_event(s: &Session, e: &Event, shown: &[MemberId]) -> bool {
    // Outlook or a link (D-163): its calendar ticked.
    if !super::outside::shows(s, e) {
        return false;
    }
    if !is_calendar(&s.agenda, e.space) {
        return true;
    }
    // Mockup 67a: its organization locked, with its Calendar.
    if s.hides("calendar", e.space) {
        return false;
    }
    let me = me_in(s, e.space);
    me.is_some_and(|m| e.involves(m))
        || (e.team && (s.prefs.calendar.team || s.agenda.solo == Some(super::agenda::Solo::Team)))
        || shown.iter().any(|m| e.involves(*m))
}

/// Whether the grid shows `t`: one I do (D-131: those I give go to the others' calendars), or
/// a shown person's.
pub fn shows_task(s: &Session, t: &Task, shown: &[MemberId]) -> bool {
    if !is_calendar(&s.agenda, t.space) {
        return true;
    }
    if s.hides("calendar", t.space) {
        return false;
    }
    let me = me_in(s, t.space);
    me.is_some_and(|m| t.done_by(m)) || shown.iter().any(|m| t.done_by(*m))
}

/// The tasks I do, for My Tasks and the panel (personal ones and those given to me).
pub fn my_task(s: &Session, t: &Task) -> bool {
    if !is_calendar(&s.agenda, t.space) {
        return true;
    }
    if s.hides("calendar", t.space) {
        return false;
    }
    me_in(s, t.space).is_some_and(|m| t.done_by(m))
}

/// Who gave me a task or put me in an event, when it is someone else.
pub fn from_whom(s: &Session, author: Option<MemberId>, space: SpaceId) -> Option<String> {
    let a = author?;
    if me_in(s, space) == Some(a) {
        return None;
    }
    member(s, a).map(|m| {
        m.name
            .split_whitespace()
            .next()
            .unwrap_or(&m.name)
            .to_owned()
    })
}

/// The published calendars of the people shown.
pub fn shown_mirrors<'a>(s: &'a Session, shown: &[MemberId]) -> Vec<&'a Mirror> {
    s.agenda
        .mirrors
        .iter()
        .filter(|m| shown.contains(&m.member) && m.share != Share::Nobody)
        .collect()
}

/// The answer of `m` to `e`.
pub fn reply_of(s: &Session, e: EventId, m: MemberId) -> Option<&Reply> {
    s.agenda
        .replies
        .iter()
        .filter(|r| r.event == e && r.member == m)
        .max_by_key(|r| r.at)
}

// ---------- the sidebar ----------

fn row_base(id: impl Into<SharedString>, t: &Tokens) -> gpui_kit::Stateful<Div> {
    div()
        .id(gpui_kit::ElementId::Name(id.into()))
        .h(px(28.))
        .px(px(8.))
        .flex()
        .items_center()
        .gap(px(8.))
        .rounded(RADIUS_MD)
        .cursor_pointer()
        .hover(|d| d.bg(t.surface_hover))
}

/// Calendars and People (D-131): My calendar (right-click: what others see of it), each
/// organization's Team calendar, the colleagues listed and the groups.
pub fn sidebar_sections(s: &Session, t: &Tokens, cx: &mut Context<CleisApp>) -> Div {
    let p = &s.prefs.calendar;
    let folded = |k: &str| s.prefs.folded_sections.contains(k);
    // Each heading folds what follows it (D-161).
    let mut out = div().flex().flex_col().gap(px(2.)).child(
        crate::ui::fold_head(
            "cal-sec-calendars",
            "cal-sec-calendars",
            "Calendars",
            folded("cal-sec-calendars"),
            t,
            cx,
        )
        // Mockup 66a: what can be added (the sidebar's menu, 66d).
        .child(
            div()
                .id("cal-add")
                .size(px(22.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(RADIUS_SM)
                .cursor_pointer()
                .hover(|d| d.bg(t.surface_hover))
                .child(icon("plus", 13., t.text_muted))
                .tooltip(tip(tr("Add a calendar")))
                .on_mouse_down(
                    gpui_kit::MouseButton::Left,
                    cx.listener(|this, ev: &gpui_kit::MouseDownEvent, window, cx| {
                        cx.stop_propagation();
                        this.open_ctx(super::ctx::CtxTarget::CalSidebar, ev.position, window, cx);
                    }),
                )
                .test_support(),
        )
        .test_support(),
    );
    let mut d = div().flex().flex_col().gap(px(2.));
    use super::agenda::{Solo, solo_look, solo_mark, tick};
    // Mockup 66a: no local calendar (a new vault, or deleted, 66d).
    let local = !p.no_local;
    if !local && s.all_orgs().next().is_none() {
        d = d.child(
            div()
                .px(px(8.))
                .h(px(24.))
                .flex()
                .items_center()
                .text_size(TEXT_SM)
                .text_color(t.text_faint)
                .child(tr("None yet")),
        );
    }
    d = d.when(local, |d| {
        d.child(
            solo_look(row_base("cal-mine", t), s, &Solo::Mine, t)
                .child(crate::ui::tick_box_coloured(t, true, t.accent_text))
                .child(div().flex_1().min_w_0().child(tr("My calendar")))
                .children(solo_mark(s, &Solo::Mine, t))
                .when(s.org.is_some(), |d| {
                    d.child(
                        div()
                            .text_size(TEXT_XS)
                            .text_color(t.text_faint)
                            .child(share_label(p.share)),
                    )
                })
                .tooltip(tip(tr(
                    "Click: shown alone; again: everything. Right-click: its menu",
                )))
                // Mockup 66d: its own menu (shown alone, what members see, Delete…).
                .on_mouse_down(
                    gpui_kit::MouseButton::Right,
                    super::ctx::on_right(super::ctx::CtxTarget::CalMine, cx),
                )
                .on_click(cx.listener(|this, _, _, cx| this.calendar_solo(Solo::Mine, cx)))
                .test_support(),
        )
    });
    if s.agenda.share_menu && s.agenda.share_for.is_none() {
        d = d.child(div().relative().child(share_menu(s, t, cx)));
    }
    // 09/12/2026 (user's request): the Team view shows people and groups, not Team Planning.
    let team_view = p.view == "team";
    for o in s.all_orgs().filter(|_| !team_view) {
        // Mockup 67a: the organization locked with its Calendar: a lock; its card on a click.
        if o.closes("calendar") {
            let key = o.m.key();
            d = d.child(
                row_base(format!("cal-team-{key}"), t)
                    .child(icon("lock", 13., t.text_muted))
                    .child(div().flex_1().min_w_0().child(tr("Team Planning")))
                    .child(
                        div()
                            .text_size(TEXT_XS)
                            .text_color(t.text_faint)
                            .child(o.m.name.clone()),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(s) = this.session() {
                            s.org_card = Some(key.clone());
                        }
                        cx.notify();
                    }))
                    .test_support(),
            );
            continue;
        }
        d = d.child(
            solo_look(
                row_base(format!("cal-team-{}", o.m.key()), t),
                s,
                &Solo::Team,
                t,
            )
            .child(tick(
                format!("cal-team-tick-{}", o.m.key()),
                t,
                p.team,
                hue(t, cleis_core::work::Colour::Blue).unwrap_or(t.accent_text),
                cx,
                |this, cx| this.calendar_prefs(|p| p.team = !p.team, cx),
            ))
            .child(div().flex_1().min_w_0().child(tr("Team Planning")))
            .children(solo_mark(s, &Solo::Team, t))
            .child(
                div()
                    .text_size(TEXT_XS)
                    .text_color(t.text_faint)
                    .overflow_hidden()
                    .text_ellipsis()
                    .whitespace_nowrap()
                    .child(o.m.name.clone()),
            )
            .tooltip(tip(tr("The events of the whole organization")))
            .on_click(cx.listener(|this, _, _, cx| this.calendar_solo(Solo::Team, cx)))
            .test_support(),
        );
    }
    if !folded("cal-sec-calendars") {
        out = out.child(crate::ui::unfold("cal-sec-calendars-in", d));
    }
    if s.org.is_none() {
        return out;
    }
    let people_head = div()
        .relative()
        .child(
            crate::ui::fold_head(
                "cal-sec-people",
                "cal-sec-people",
                "People",
                folded("cal-sec-people"),
                t,
                cx,
            )
            .child(
                icon_button("people-add", t, "plus", true)
                    .tooltip(tip(tr("Show colleagues' calendars")))
                    .on_click(cx.listener(|this, _, window, cx| {
                        cx.stop_propagation();
                        this.toggle_picker(window, cx)
                    }))
                    .test_support(),
            )
            .test_support(),
        )
        .when(s.agenda.picker.is_some(), |d| d.child(picker(s, t, cx)));
    out = out.child(people_head);
    let mut d = div().flex().flex_col().gap(px(2.));
    for id in &p.people {
        let Some(m) = member(s, *id) else { continue };
        let on = !p.hidden.contains(id);
        let id = *id;
        d = d.child(
            solo_look(row_base(format!("person-{id}"), t), s, &Solo::Person(id), t)
                .group(SharedString::from(format!("person-row-{id}")))
                .child(tick(
                    format!("person-tick-{id}"),
                    t,
                    on,
                    t.text_muted,
                    cx,
                    move |this, cx| {
                        this.calendar_prefs_with(
                            move |p| {
                                if !p.hidden.remove(&id) {
                                    p.hidden.insert(id);
                                }
                            },
                            cx,
                        )
                    },
                ))
                .child(face_sized(s, t, &Person::Member(id), 18.))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .text_ellipsis()
                        .whitespace_nowrap()
                        .text_color(if on { t.text } else { t.text_muted })
                        .child(m.name.clone()),
                )
                .child(
                    div()
                        .invisible()
                        .group_hover(SharedString::from(format!("person-row-{id}")), |d| {
                            d.visible()
                        })
                        .child(
                            icon_button(format!("person-x-{id}"), t, "x", true)
                                .tooltip(tip(tr("Remove from the list")))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.calendar_prefs_with(
                                        move |p| {
                                            p.people.retain(|x| *x != id);
                                            p.hidden.remove(&id);
                                        },
                                        cx,
                                    )
                                }))
                                .test_support(),
                        ),
                )
                .children(solo_mark(s, &Solo::Person(id), t))
                .on_click(
                    cx.listener(move |this, _, _, cx| this.calendar_solo(Solo::Person(id), cx)),
                )
                .test_support(),
        );
    }
    for gid in &p.groups {
        let Some(g) = s.agenda.groups.iter().find(|g| g.id == *gid) else {
            continue;
        };
        let on = p.groups_on.contains(gid);
        let gid = *gid;
        d = d.child(
            row_base(format!("group-{gid}"), t)
                .group(SharedString::from(format!("cal-group-row-{gid}")))
                .child(crate::ui::tick_box_coloured(t, on, t.text_muted))
                .child(icon("users", 14., t.text_muted))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .text_ellipsis()
                        .whitespace_nowrap()
                        .text_color(if on { t.text } else { t.text_muted })
                        .child(g.name.clone()),
                )
                .child(
                    div()
                        .text_size(TEXT_XS)
                        .text_color(t.text_faint)
                        .child(crate::trf!("group · {}", g.members.len())),
                )
                // 07/12/2026: a group leaves the list by its cross, as a person does.
                .child(
                    div()
                        .invisible()
                        .group_hover(SharedString::from(format!("cal-group-row-{gid}")), |d| {
                            d.visible()
                        })
                        .child(
                            icon_button(format!("group-x-{gid}"), t, "x", true)
                                .tooltip(tip(tr("Remove from the list")))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.calendar_prefs_with(
                                        move |p| {
                                            p.groups.retain(|x| *x != gid);
                                            p.groups_on.remove(&gid);
                                        },
                                        cx,
                                    )
                                }))
                                .test_support(),
                        ),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.calendar_prefs_with(
                        move |p| {
                            if !p.groups_on.remove(&gid) {
                                p.groups_on.insert(gid);
                            }
                        },
                        cx,
                    )
                }))
                .test_support(),
        );
    }
    if !folded("cal-sec-people") {
        out = out.child(crate::ui::unfold("cal-sec-people-in", d));
    }
    out
}

pub(super) fn share_label(s: Share) -> &'static str {
    match s {
        Share::Members => tr("shared"),
        Share::Busy => tr("busy only"),
        Share::Nobody => tr("not shared"),
    }
}

/// What members see of an account calendar (mockup 73a): its own choice, or My calendar's.
pub fn cal_share(s: &Session, key: &str) -> Share {
    s.prefs
        .calendar
        .outside
        .iter()
        .find(|c| c.key == key)
        .and_then(|c| match c.owner() {
            // D-249: another person's calendar is never shown as mine.
            Some(_) => Some(Share::Nobody),
            None => c.share,
        })
        .unwrap_or(s.prefs.calendar.share)
}

/// Mockup Cal-People: what the organization's members see of my calendar; mockup 73a: of an
/// account calendar (`AgendaUi::share_for`).
pub(super) fn share_menu(s: &Session, t: &Tokens, cx: &mut Context<CleisApp>) -> impl IntoElement {
    let org = s.org.as_ref().map(|o| o.m.name.clone()).unwrap_or_default();
    let for_cal = s.agenda.share_for.clone();
    let now = match &for_cal {
        Some(k) => cal_share(s, k),
        None => s.prefs.calendar.share,
    };
    let head = match &for_cal {
        Some(k) => {
            let name = s
                .prefs
                .calendar
                .outside
                .iter()
                .find(|c| &c.key == k)
                .map(|c| c.label().to_owned())
                .unwrap_or_default();
            crate::trf!("{} on other screens", name)
        }
        None => tr("My calendar on other screens").to_owned(),
    };
    let option = |id: &'static str, v: Share, title: String, sub: &'static str| {
        let on = now == v;
        div()
            .id(id)
            .p(px(8.))
            .flex()
            .items_start()
            .gap(px(10.))
            .rounded(RADIUS_MD)
            .cursor_pointer()
            .when(on, |d| d.bg(t.accent_soft))
            .when(!on, |d| d.hover(|d| d.bg(t.surface_hover)))
            .child(
                div()
                    .mt(px(2.))
                    .size(px(14.))
                    .flex_none()
                    .rounded_full()
                    .border_1()
                    .border_color(if on { t.accent_text } else { t.line_strong })
                    .flex()
                    .items_center()
                    .justify_center()
                    .when(on, |d| {
                        d.child(div().size(px(6.)).rounded_full().bg(t.accent_text))
                    }),
            )
            // Audit of 09/12 (point 24): what a choice means in its tooltip, not under it.
            .child(div().flex_1().min_w_0().font_weight(W_MEDIUM).child(title))
            .tooltip(tip(tr(sub)))
            .on_click(cx.listener(move |this, _, _, cx| this.set_share(v, cx)))
            .test_support()
    };
    gpui_kit::deferred(menu_in(
        "share-menu",
        menu_box(t)
            .left(px(8.))
            .top(px(0.))
            .w(px(320.))
            .p(px(8.))
            .gap(px(2.))
            .child(
                div()
                    .id("share-menu-head")
                    .px(px(4.))
                    .pb(px(4.))
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .font_weight(W_STRONG)
                    .child(head)
                    .child(icon("lock", 11., t.text_muted))
                    .tooltip(tip(tr("Private events stay hidden whatever you choose."))),
            )
            .child(option(
                "share-members",
                Share::Members,
                crate::trf!("Members of {}", org),
                "They can tick you in People and see your events and tasks.",
            ))
            .child(option(
                "share-busy",
                Share::Busy,
                tr("Busy times only").into(),
                "They see “Busy”, never titles or people.",
            ))
            .child(option(
                "share-nobody",
                Share::Nobody,
                tr("Nobody").into(),
                if for_cal.is_some() {
                    "This calendar stays on your screen."
                } else {
                    "Your calendar stays on your screen."
                },
            )),
    ))
    .with_priority(2)
}

/// Mockup Cal-People: colleagues found by name, groups to unfold, "Save what is shown as a
/// group".
fn picker(s: &Session, t: &Tokens, cx: &mut Context<CleisApp>) -> impl IntoElement {
    let Some(pk) = s.agenda.picker.as_ref() else {
        return div().into_any_element();
    };
    let p = &s.prefs.calendar;
    let q = cleis_core::text::fold(pk.search.read(cx).value().trim());
    let all = colleagues(s);
    let shown = shown_people(s);
    let person_row = |m: &MemberView, indent: bool, cx: &mut Context<CleisApp>| {
        let id = m.id;
        let on = shown.contains(&id);
        div()
            .id(SharedString::from(format!(
                "pick-{id}{}",
                if indent { "-g" } else { "" }
            )))
            .h(px(30.))
            .pl(px(if indent { 36. } else { 12. }))
            .pr(px(12.))
            .flex()
            .items_center()
            .gap(px(10.))
            .cursor_pointer()
            .hover(|d| d.bg(t.surface_hover))
            .child(crate::ui::tick_box_coloured(t, on, t.text_muted))
            .child(face_sized(s, t, &Person::Member(id), 18.))
            // 09/12/2026 (user's request): no role beside a person.
            .child(div().flex_1().min_w_0().child(m.name.clone()))
            .on_click(cx.listener(move |this, _, _, cx| this.pick_person(id, cx)))
            .test_support()
    };
    let mut body = div().flex().flex_col();
    let matches: Vec<&&MemberView> = all
        .iter()
        .filter(|m| {
            q.is_empty()
                || cleis_core::text::fold(&m.name).contains(&q)
                || cleis_core::text::fold(&m.email).contains(&q)
        })
        .collect();
    body = body.child(
        div()
            .px(px(12.))
            .pt(px(8.))
            .pb(px(4.))
            .text_size(TEXT_XS)
            .font_weight(W_MEDIUM)
            .text_color(t.text_muted)
            .child(if q.is_empty() {
                crate::trf!("Members · {}", matches.len())
            } else {
                crate::trf!("Matches · {}", matches.len())
            }),
    );
    for m in matches.iter().take(if q.is_empty() { 6 } else { 12 }) {
        body = body.child(person_row(m, false, cx));
    }
    let groups: Vec<&Group> = s.agenda.groups.iter().collect();
    if !groups.is_empty() {
        body = body.child(
            div()
                .mt(px(4.))
                .px(px(12.))
                .pt(px(8.))
                .pb(px(4.))
                .border_t_1()
                .border_color(t.line)
                .text_size(TEXT_XS)
                .font_weight(W_MEDIUM)
                .text_color(t.text_muted)
                .child(tr("Groups")),
        );
    }
    for g in groups {
        let gid = g.id;
        let open = pk.open.contains(&gid);
        let on = p.groups_on.contains(&gid) && p.groups.contains(&gid);
        let ppl: Vec<Person> = g.members.iter().map(|m| Person::Member(*m)).collect();
        body = body.child(
            div()
                .id(SharedString::from(format!("pick-group-{gid}")))
                .h(px(32.))
                .px(px(8.))
                .flex()
                .items_center()
                .gap(px(8.))
                .cursor_pointer()
                .hover(|d| d.bg(t.surface_hover))
                .child(
                    div()
                        .id(SharedString::from(format!("pick-group-open-{gid}")))
                        .size(px(18.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(icon(
                            if open { "chevron" } else { "chevronR" },
                            12.,
                            t.text_muted,
                        ))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            if let Some(pk) = this.session().and_then(|s| s.agenda.picker.as_mut())
                                && !pk.open.remove(&gid)
                            {
                                pk.open.insert(gid);
                            }
                            cx.notify();
                        }))
                        .test_support(),
                )
                .child(crate::ui::tick_box_coloured(t, on, t.text_muted))
                .child(icon("users", 14., t.text_muted))
                .child(div().flex_1().font_weight(W_MEDIUM).child(g.name.clone()))
                .child(faces(s, t, &ppl))
                .child(
                    div()
                        .w(px(20.))
                        .flex()
                        .justify_end()
                        .text_size(TEXT_XS)
                        .text_color(t.text_faint)
                        .child(g.members.len().to_string()),
                )
                .on_click(cx.listener(move |this, _, _, cx| this.pick_group(gid, cx)))
                .test_support(),
        );
        if open {
            for mid in &g.members {
                if let Some(m) = member(s, *mid) {
                    body = body.child(person_row(m, true, cx));
                }
            }
        }
    }
    let naming = pk.naming.as_ref().map(|(i, _)| i.clone());
    let foot = div()
        .px(px(12.))
        .py(px(8.))
        .border_t_1()
        .border_color(t.line)
        .child(match naming {
            Some(input) => div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(div().flex_1().child(Input::new(&input).id("group-name")))
                .into_any_element(),
            // Mockup 58g (D-193): groups are made in Settings › Members, by admins only.
            None if s
                .org
                .as_ref()
                .is_some_and(|o| o.can(cleis_core::org::Perm::Manage)) =>
            {
                div()
                    .id("groups-settings")
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .cursor_pointer()
                    .text_size(TEXT_SM)
                    .text_color(t.text_muted)
                    .hover(|d| d.text_color(t.text))
                    .child(icon("gear", 13., t.text_muted))
                    .child(div().flex_1().min_w_0().child(tr("Groups in Settings")))
                    .child(icon("chevronR", 12., t.text_faint))
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(s) = this.session() {
                            s.agenda.picker = None;
                            s.settings_page = "Members";
                        }
                        this.open_tab(crate::app::Tab::Settings, None, cx);
                    }))
                    .test_support()
                    .into_any_element()
            }
            None => div().into_any_element(),
        });
    gpui_kit::deferred(crate::ui::drop_in(
        div().absolute().left(px(4.)).top(px(32.)).child(menu_in(
            "people-picker",
            div().child(
                menu_box(t)
                    .id("people-picker")
                    .relative()
                    .w(px(380.))
                    .p(px(0.))
                    .max_h(px(560.))
                    .overflow_y_scroll()
                    .child(
                        div()
                            .px(px(12.))
                            .pt(px(12.))
                            .flex()
                            .items_center()
                            .child(
                                div()
                                    .flex_1()
                                    .font_weight(W_STRONG)
                                    .child(tr("Show calendars")),
                            )
                            .child(
                                div()
                                    .text_size(TEXT_XS)
                                    .text_color(t.text_muted)
                                    .child(crate::trf!("{} members", all.len())),
                            ),
                    )
                    .child(div().px(px(12.)).pt(px(8.)).child(search_box(
                        &pk.search,
                        "people-find",
                        t,
                        cx,
                    )))
                    .child(body)
                    .child(foot)
                    .test_support(),
            ),
        )),
    ))
    .with_priority(2)
    .into_any_element()
}

// ---------- the Team view ----------

/// Mockup Cal-Team: the Team calendar's events, then me and the people shown, then each group,
/// a line per person with their week, the hours planned and a bar.
pub fn team_view(
    s: &Session,
    days: &[i64],
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> impl IntoElement {
    const NAME_W: f32 = 210.;
    let now = today();
    let shown = shown_people(s);
    let mut grid = div()
        .id("team-view")
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .flex()
        .flex_col();
    // Heading: the days.
    let mut headrow = div()
        .h(px(34.))
        .flex_none()
        .flex()
        .border_b_1()
        .border_color(t.line)
        .child(
            div()
                .w(px(NAME_W))
                .flex_none()
                .border_r_1()
                .border_color(t.line),
        );
    for (i, &day) in days.iter().enumerate() {
        let (_, _, dd) = work::ymd(day);
        let is_today = day == now;
        headrow = headrow.child(
            div()
                .flex_1()
                .min_w_0()
                .px(px(10.))
                .flex()
                .items_center()
                .when(i + 1 < days.len(), |d| d.border_r_1().border_color(t.line))
                .child(
                    div()
                        .flex_1()
                        .text_color(t.text_muted)
                        .child(tr(work::WEEKDAYS[work::weekday(day) as usize])),
                )
                .child(
                    div()
                        .font_weight(W_MEDIUM)
                        .text_color(if is_today {
                            t.accent_text
                        } else {
                            t.text_muted
                        })
                        .child(dd.to_string()),
                ),
        );
    }
    grid = grid.child(headrow);
    // The Team calendar: everyone's events (not shown since 08/12/2026: tasks only).
    let team: Vec<&Event> = s.agenda.events.iter().filter(|e| e.team).collect();
    let mut row = div()
        .flex()
        .flex_none()
        .min_h(px(36.))
        .border_b_1()
        .border_color(t.line)
        .child(
            div()
                .w(px(NAME_W))
                .flex_none()
                .px(px(12.))
                .flex()
                .items_center()
                .gap(px(8.))
                .border_r_1()
                .border_color(t.line)
                .child(icon("users", 14., t.text_muted))
                .child(div().font_weight(W_MEDIUM).child(tr("Team Planning")))
                .child(
                    div()
                        .text_size(TEXT_XS)
                        .text_color(t.text_faint)
                        .child(tr("everyone")),
                ),
        );
    let lane = "team".to_string();
    for (i, &day) in days.iter().enumerate() {
        let mut cell = day_cell(t, i + 1 < days.len());
        for e in team.iter().filter(|e| e.on(day)) {
            cell = cell.child(team_card(
                &lane,
                s,
                t,
                &e.title,
                e.start.map(work::clock),
                e.colour,
                Some(e.id),
                None,
                day,
                cx,
            ));
        }
        row = row.child(cell);
    }
    if TEAM_EVENTS {
        grid = grid.child(row);
    }
    // Mockup 73f: the shared mailbox's calendars, a line each, above the people.
    for l in mailbox_lanes(s, days, t, cx) {
        grid = grid.child(l);
    }
    // Me, then the people listed, but those unticked in People (08/12/2026).
    let mut people: Vec<MemberId> = s
        .org
        .as_ref()
        .and_then(|o| o.me())
        .map(|m| m.id)
        .into_iter()
        .collect();
    for m in &s.prefs.calendar.people {
        if !people.contains(m) && !s.prefs.calendar.hidden.contains(m) {
            people.push(*m);
        }
    }
    for m in &people {
        grid = grid.child(person_line(s, *m, days, &shown, t, cx));
    }
    // Groups, each folded or open (its members' lines).
    for g in
        s.agenda.groups.iter().filter(|g| {
            s.prefs.calendar.groups.contains(&g.id) || s.agenda.team_open.contains(&g.id)
        })
    {
        let gid = g.id;
        let open = s.agenda.team_open.contains(&gid);
        let ppl: Vec<Person> = g.members.iter().map(|m| Person::Member(*m)).collect();
        let hours: u32 = g.members.iter().map(|m| load(s, *m, days)).sum();
        grid = grid.child(
            div()
                .id(SharedString::from(format!("team-group-{gid}")))
                .h(px(36.))
                .flex_none()
                .flex()
                .items_center()
                .gap(px(8.))
                .px(px(12.))
                .border_b_1()
                .border_color(t.line)
                .cursor_pointer()
                .hover(|d| d.bg(t.surface_hover))
                .child(icon(
                    if open { "chevron" } else { "chevronR" },
                    12.,
                    t.text_muted,
                ))
                .child(icon("users", 14., t.text_muted))
                .child(div().font_weight(W_MEDIUM).child(g.name.clone()))
                .child(faces(s, t, &ppl))
                .child(
                    div()
                        .text_size(TEXT_XS)
                        .text_color(t.text_faint)
                        .child(crate::trf!(
                            "{} people · {}",
                            g.members.len(),
                            work::duration(hours)
                        )),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(s) = this.session()
                        && !s.agenda.team_open.remove(&gid)
                    {
                        s.agenda.team_open.insert(gid);
                    }
                    cx.notify();
                }))
                .test_support(),
        );
        if open {
            for m in &g.members {
                grid = grid.child(person_line(s, *m, days, &shown, t, cx));
            }
        }
    }
    // The other groups of the organization, folded.
    s.agenda.team_flip.area(grid)
}

/// The Team view's lines of a shared mailbox (mockup 73f): one per calendar read, named
/// `equipe@… · Calendar`, in its Outlook colour; a private event is a hatched "Busy" whose
/// title was never read. Read and write: a click opens the event, sent back at the next sync.
fn mailbox_lanes(
    s: &Session,
    days: &[i64],
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> Vec<gpui_kit::AnyElement> {
    const NAME_W: f32 = 210.;
    let mut lanes: std::collections::BTreeMap<String, (String, Option<String>)> =
        Default::default();
    for e in &s.agenda.events {
        if let Some(r) = e.outside.as_ref()
            && cleis_core::mailbox::is_mailbox_calendar(&r.calendar)
            && !s.hides("calendar", e.space)
        {
            lanes
                .entry(r.calendar.clone())
                .or_insert_with(|| (r.lane.clone().unwrap_or_default(), r.lane_colour.clone()));
        }
    }
    let mut order: Vec<_> = lanes.into_iter().collect();
    order.sort_by(|a, b| a.1.0.cmp(&b.1.0));
    let mut out = vec![];
    for (n, (key, (name, colour))) in order.into_iter().enumerate() {
        let bar: Option<gpui_kit::Hsla> = colour
            .as_deref()
            .and_then(crate::theme::parse_hex)
            .map(Into::into);
        // `team@example-studio.com · Calendar` shown `team@ · Calendar` (the whole in its tip).
        let short = match name.split_once(" · ") {
            Some((addr, cal)) => format!("{}@ · {cal}", addr.split('@').next().unwrap_or(addr)),
            None => name.clone(),
        };
        let events: Vec<&Event> = s
            .agenda
            .events
            .iter()
            .filter(|e| e.outside.as_ref().is_some_and(|r| r.calendar == key))
            .collect();
        // Over several days: a block across them, each on the first free line (as people's
        // tasks); the others in each day's cell.
        let mut lines: Vec<Vec<(usize, usize)>> = vec![];
        let mut blocks: Vec<(&Event, usize, usize, usize)> = vec![];
        let mut multi: Vec<&&Event> = events
            .iter()
            .filter(|e| e.end_day > e.day && e.repeat == work::Repeat::Never)
            .collect();
        multi.sort_by_key(|e| (e.day, std::cmp::Reverse(e.end_day)));
        for e in multi {
            let at: Vec<usize> = days
                .iter()
                .enumerate()
                .filter(|(_, d)| **d >= e.day && **d <= e.end_day)
                .map(|(i, _)| i)
                .collect();
            let (Some(&i0), Some(&i1)) = (at.first(), at.last()) else {
                continue;
            };
            let ln = lines
                .iter()
                .position(|l| l.iter().all(|(x, y)| i1 < *x || i0 > *y))
                .unwrap_or_else(|| {
                    lines.push(vec![]);
                    lines.len() - 1
                });
            lines[ln].push((i0, i1));
            blocks.push((e, i0, i1, ln));
        }
        let spanned: BTreeSet<EventId> = blocks.iter().map(|(e, ..)| e.id).collect();
        const LANE_H: f32 = 27.;
        let top = lines.len() as f32 * LANE_H;
        let mut cells = div().flex_1().min_w_0().flex().relative();
        for (i, &day) in days.iter().enumerate() {
            let mut cell = day_cell(t, i + 1 < days.len()).pt(px(4. + top));
            for e in events
                .iter()
                .filter(|e| e.on(day) && !spanned.contains(&e.id))
            {
                cell = cell.child(mail_card(e, &name, bar, day, t, cx));
            }
            cells = cells.child(cell);
        }
        let count = days.len().max(1) as f32;
        for (e, i0, i1, ln) in blocks {
            cells = cells.child(
                div()
                    .absolute()
                    .top(px(4. + ln as f32 * LANE_H))
                    .left(gpui_kit::relative(i0 as f32 / count))
                    .w(gpui_kit::relative((i1 - i0 + 1) as f32 / count))
                    .px(px(4.))
                    .child(mail_card(e, &name, bar, days[i0], t, cx)),
            );
        }
        let row = div()
            .id(SharedString::from(format!("team-mail-{n}")))
            .flex()
            .flex_none()
            .min_h(px(42.))
            .border_b_1()
            .border_color(t.line)
            .child(
                div()
                    .id(SharedString::from(format!("team-mail-name-{n}")))
                    .w(px(NAME_W))
                    .flex_none()
                    .px(px(12.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .border_r_1()
                    .border_color(t.line)
                    .child(icon("mail", 13., bar.unwrap_or(t.text_muted)))
                    .child(div().min_w_0().truncate().child(short))
                    .tooltip(tip(name.clone())),
            )
            .child(cells);
        out.push(row.test_support().into_any_element());
    }
    out
}

fn mail_card(
    e: &Event,
    lane: &str,
    bar: Option<gpui_kit::Hsla>,
    day: i64,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> impl IntoElement {
    let busy = e.private;
    let write = !busy && e.outside.as_ref().is_some_and(|r| r.lane_write);
    let id = e.id;
    let meta = e.start.map(work::clock);
    let mailbox = lane.split(" · ").next().unwrap_or(lane).to_owned();
    let when = if e.end_day > e.day {
        format!("{} – {}", short_date(e.day), short_date(e.end_day))
    } else {
        short_date(e.day)
    };
    div()
        .id(SharedString::from(format!("tm-mail-{id}-{day}")))
        .relative()
        .h(px(24.))
        .flex()
        .items_center()
        .gap(px(6.))
        .pl(px(if bar.is_some() { 11. } else { 8. }))
        .pr(px(6.))
        .rounded(px(5.))
        .border_1()
        .border_color(t.line)
        .bg(super::agenda::card_body(t, bar))
        .text_size(TEXT_SM)
        .overflow_hidden()
        .when(busy, |d| {
            d.child(crate::ui::hatch(bar.unwrap_or(t.line_strong).opacity(0.45)))
                .tooltip(tip(crate::trf!("Private in {} · {}", mailbox, when)))
        })
        .when(write, |d| {
            d.cursor_pointer().hover(|d| d.border_color(t.line_strong))
        })
        .when_some(bar, |d, c| d.child(crate::ui::left_bar(c, 5., 3.)))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .text_ellipsis()
                .whitespace_nowrap()
                .font_weight(W_MEDIUM)
                .child(if busy || e.title.is_empty() {
                    tr("Busy").to_owned()
                } else {
                    e.title.clone()
                }),
        )
        .when_some(meta.filter(|_| !busy), |d, m| {
            d.child(
                div()
                    .flex_none()
                    .text_size(TEXT_XS)
                    .text_color(t.text_muted)
                    .child(m),
            )
        })
        .when(write, |d| {
            d.on_click(cx.listener(move |this, _, window, cx| this.edit_event(id, window, cx)))
        })
        .test_support()
}

fn day_cell(t: &Tokens, border: bool) -> Div {
    div()
        .flex_1()
        .min_w_0()
        .p(px(4.))
        .flex()
        .flex_col()
        .gap(px(3.))
        .when(border, |d| d.border_r_1().border_color(t.line))
}

#[allow(clippy::too_many_arguments)]
fn team_card(
    lane: &str,
    s: &Session,
    t: &Tokens,
    title: &str,
    meta: Option<String>,
    colour: cleis_core::work::Colour,
    event: Option<EventId>,
    task: Option<TaskId>,
    day: i64,
    cx: &mut Context<CleisApp>,
) -> impl IntoElement {
    let bar = hue(t, colour);
    let id = match (event, task) {
        (Some(e), _) => format!("tm-ev-{e}-{day}"),
        (_, Some(k)) => format!("tm-tk-{k}-{day}"),
        _ => format!("tm-busy-{day}-{}", title.len()),
    };
    // Moved to another day, the card glides there along its person's line (D-183).
    // An event shown on several days (repeated, or lasting days) keys each day apart: one key
    // in two places made the cards jump (07/12/2026); a single day's event still glides.
    let spread = event.is_some_and(|e| {
        s.agenda.events.iter().any(|x| {
            x.id == e && (x.repeat != cleis_core::work::Repeat::Never || x.end_day > x.day)
        })
    });
    let glide = match (event, task) {
        (Some(e), _) if spread => format!("{lane}-e{e}-{day}"),
        (Some(e), _) => format!("{lane}-e{e}"),
        (_, Some(k)) => format!("{lane}-k{k}"),
        _ => format!("{lane}-b{day}-{title}"),
    };
    let el = div()
        .id(SharedString::from(id))
        .relative()
        .h(px(24.))
        .flex()
        .items_center()
        .gap(px(6.))
        .pl(px(if bar.is_some() { 11. } else { 8. }))
        .pr(px(6.))
        .rounded(px(5.))
        .border_1()
        .border_color(t.line)
        .bg(super::agenda::card_body(t, bar))
        .text_size(TEXT_SM)
        .overflow_hidden()
        .when(event.is_some() || task.is_some(), |d| {
            d.cursor_pointer().hover(|d| d.border_color(t.line_strong))
        })
        .when(event.is_none() && task.is_none(), |d| d.opacity(0.7))
        .when_some(bar, |d, c| d.child(crate::ui::left_bar(c, 5., 3.)))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .text_ellipsis()
                .whitespace_nowrap()
                .font_weight(W_MEDIUM)
                .child(if title.is_empty() {
                    tr("Busy").to_owned()
                } else {
                    title.to_owned()
                }),
        )
        .when_some(meta, |d, m| {
            d.child(
                div()
                    .flex_none()
                    .text_size(TEXT_XS)
                    .text_color(t.text_muted)
                    .child(m),
            )
        })
        .on_click(cx.listener(move |this, _, window, cx| {
            if let Some(e) = event {
                this.edit_event(e, window, cx);
            } else if let Some(k) = task {
                this.edit_task(k, window, cx);
            }
        }))
        .test_support();
    s.agenda.team_flip.item(glide, day.to_string(), el)
}

/// Minutes planned for `m` over `days`: their events' lengths, their tasks' durations, what
/// their published calendar holds.
/// The Team view's events (08/12/2026, user's request: tasks only there; its load too).
const TEAM_EVENTS: bool = false;

fn load(s: &Session, m: MemberId, days: &[i64]) -> u32 {
    let mut total = 0u32;
    let me = my_ids(s).contains(&m);
    for &day in days {
        if me {
            for e in s
                .agenda
                .events
                .iter()
                .filter(|e| TEAM_EVENTS && e.on(day) && !is_calendar(&s.agenda, e.space))
            {
                total += e.minutes().unwrap_or(0);
            }
            for k in s
                .agenda
                .tasks
                .iter()
                .filter(|k| k.on(day) && !is_calendar(&s.agenda, k.space))
            {
                total += k.duration.unwrap_or(0) / (k.span() as u32 + 1);
            }
        }
        for e in s
            .agenda
            .events
            .iter()
            .filter(|e| TEAM_EVENTS && e.on(day) && e.involves(m))
        {
            total += e.minutes().unwrap_or(0);
        }
        for k in s.agenda.tasks.iter().filter(|k| k.on(day) && k.done_by(m)) {
            total += k.duration.unwrap_or(0) / (k.span() as u32 + 1);
        }
        for mi in mirror_items(s, m, day)
            .into_iter()
            .filter(|i| TEAM_EVENTS || i.is_task())
        {
            total += mi.minutes.unwrap_or(match (mi.start, mi.end) {
                (Some(a), Some(b)) if b > a => u32::from(b - a),
                _ => 0,
            });
        }
    }
    total
}

/// Someone else's private event of an organization's calendar (mockup 59d): shown hatched,
/// "Busy", with its author's face; the app hides it, the space still holds it.
pub fn veiled(s: &Session, e: &Event) -> bool {
    if !e.private {
        return false;
    }
    match s.org_of(e.space).and_then(|o| o.me()).map(|m| m.id) {
        Some(me) => !(e.involves(me) || e.author == Some(me)),
        None => false,
    }
}

/// What the published calendar of `m` holds on `day`.
pub fn mirror_items(s: &Session, m: MemberId, day: i64) -> Vec<&MirrorItem> {
    s.agenda
        .mirrors
        .iter()
        .filter(|x| x.member == m && x.share != Share::Nobody)
        .filter(|x| x.space.is_none_or(|sp| !s.hides("calendar", sp)))
        .flat_map(|x| x.items.iter())
        .filter(|i| (i.day..=i.end_day.max(i.day)).contains(&day))
        .collect()
}

fn person_line(
    s: &Session,
    m: MemberId,
    days: &[i64],
    shown: &[MemberId],
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> impl IntoElement {
    const NAME_W: f32 = 210.;
    let lane = m.to_string();
    let me = my_ids(s).contains(&m);
    let name = member(s, m).map(|x| x.name.clone()).unwrap_or_default();
    let minutes = load(s, m, days);
    // A working week of 7 hours a day.
    let room = (days
        .iter()
        .filter(|d| work::weekday(**d) < 5)
        .count()
        .max(1)
        * 7
        * 60) as f32;
    let fill = (minutes as f32 / room).min(1.);
    let on = me || shown.contains(&m);
    let row = div()
        .flex()
        .flex_none()
        .min_h(px(64.))
        .border_b_1()
        .border_color(t.line)
        .child(
            div()
                .w(px(NAME_W))
                .flex_none()
                .px(px(12.))
                .py(px(8.))
                .flex()
                .flex_col()
                .gap(px(6.))
                .border_r_1()
                .border_color(t.line)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(face_sized(s, t, &Person::Member(m), 22.))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .overflow_hidden()
                                .text_ellipsis()
                                .whitespace_nowrap()
                                .font_weight(W_MEDIUM)
                                .child(if me {
                                    crate::trf!("{} (me)", name)
                                } else {
                                    name
                                }),
                        )
                        .when(!me, |d| {
                            d.child(
                                icon_button(format!("team-eye-{m}"), t, "eye", true)
                                    .when(!on, |d| d.opacity(0.4))
                                    .tooltip(tip(if on {
                                        tr("Shown in the grid")
                                    } else {
                                        tr("Show in the grid")
                                    }))
                                    .on_click(
                                        cx.listener(move |this, _, _, cx| this.pick_person(m, cx)),
                                    )
                                    .test_support(),
                            )
                        }),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(
                            div()
                                .flex_1()
                                .h(px(3.))
                                .rounded_full()
                                .bg(t.surface_active)
                                .child(
                                    div()
                                        .h_full()
                                        .w(gpui_kit::relative(fill))
                                        .rounded_full()
                                        .bg(if fill > 0.9 {
                                            t.warning_text
                                        } else {
                                            t.accent_text
                                        }),
                                ),
                        )
                        .child(
                            div()
                                .text_size(TEXT_XS)
                                .text_color(t.text_muted)
                                .child(format!("{}h", minutes / 60)),
                        ),
                ),
        );
    // 10/12/2026 (user's request): a task over several days is one block over them, as in the
    // Planning; the others in each day's cell, under the blocks' lines.
    let tasks = !s.prefs.calendar.no_tasks;
    let spread =
        |k: &&cleis_core::Task| k.span() > 0 && k.repeat == cleis_core::work::Repeat::Never;
    let mut mine: Vec<&cleis_core::Task> = s
        .agenda
        .tasks
        .iter()
        .filter(|k| {
            tasks
                && spread(k)
                && !s.hides("calendar", k.space)
                && (k.done_by(m) || (me && !is_calendar(&s.agenda, k.space)))
        })
        .collect();
    mine.sort_by_key(|k| (k.day, std::cmp::Reverse(k.span()), k.created));
    // Each block on the first line free over its days.
    let mut lanes: Vec<Vec<(usize, usize)>> = vec![];
    let mut blocks: Vec<(&cleis_core::Task, usize, usize, usize)> = vec![];
    for k in mine {
        let (Some(a), Some(b)) = (k.day, k.last_day()) else {
            continue;
        };
        let at: Vec<usize> = days
            .iter()
            .enumerate()
            .filter(|(_, d)| **d >= a && **d <= b)
            .map(|(i, _)| i)
            .collect();
        let (Some(&i0), Some(&i1)) = (at.first(), at.last()) else {
            continue;
        };
        let lane = lanes
            .iter()
            .position(|l| l.iter().all(|(x, y)| i1 < *x || i0 > *y))
            .unwrap_or_else(|| {
                lanes.push(vec![]);
                lanes.len() - 1
            });
        lanes[lane].push((i0, i1));
        blocks.push((k, i0, i1, lane));
    }
    let spans: std::collections::BTreeSet<cleis_core::TaskId> =
        blocks.iter().map(|(k, ..)| k.id).collect();
    const LANE_H: f32 = 27.;
    let top = lanes.len() as f32 * LANE_H;
    let mut cells = div().flex_1().min_w_0().flex().relative();
    for (i, &day) in days.iter().enumerate() {
        let mut cell = day_cell(t, i + 1 < days.len()).pt(px(4. + top));
        // 08/12/2026 (user's request): the Team view shows tasks only.
        for e in s
            .agenda
            .events
            .iter()
            .filter(|e| TEAM_EVENTS && e.on(day) && e.involves(m) && !e.team)
        {
            cell = cell.child(team_card(
                &lane,
                s,
                t,
                &e.title,
                e.start.map(work::clock).or(e.minutes().map(work::duration)),
                e.colour,
                Some(e.id),
                None,
                day,
                cx,
            ));
        }
        // The filter's Tasks unticked (07/12/2026): events only.
        for k in s.agenda.tasks.iter().filter(|k| {
            tasks
                && k.on(day)
                && k.done_by(m)
                && !s.hides("calendar", k.space)
                && !spans.contains(&k.id)
        }) {
            cell = cell.child(team_card(
                &lane,
                s,
                t,
                &k.title,
                k.duration.map(work::duration),
                k.colour,
                None,
                Some(k.id),
                day,
                cx,
            ));
        }
        // My own personal items count as mine.
        if me {
            for e in s
                .agenda
                .events
                .iter()
                .filter(|e| TEAM_EVENTS && e.on(day) && !is_calendar(&s.agenda, e.space))
            {
                cell = cell.child(team_card(
                    &lane,
                    s,
                    t,
                    &e.title,
                    e.start.map(work::clock),
                    e.colour,
                    Some(e.id),
                    None,
                    day,
                    cx,
                ));
            }
            for k in s.agenda.tasks.iter().filter(|k| {
                tasks
                    && k.on(day)
                    && !is_calendar(&s.agenda, k.space)
                    && !s.hides("calendar", k.space)
                    && !spans.contains(&k.id)
            }) {
                cell = cell.child(team_card(
                    &lane,
                    s,
                    t,
                    &k.title,
                    k.duration.map(work::duration),
                    k.colour,
                    None,
                    Some(k.id),
                    day,
                    cx,
                ));
            }
        } else {
            for mi in mirror_items(s, m, day)
                .into_iter()
                .filter(|i| tasks && i.is_task())
            {
                cell = cell.child(team_card(
                    &lane,
                    s,
                    t,
                    &mi.title,
                    mi.start.map(work::clock),
                    cleis_core::work::Colour::None,
                    None,
                    None,
                    day,
                    cx,
                ));
            }
        }
        cells = cells.child(cell);
    }
    let n = days.len().max(1) as f32;
    for (k, i0, i1, ln) in blocks {
        cells = cells.child(
            div()
                .absolute()
                .top(px(4. + ln as f32 * LANE_H))
                .left(gpui_kit::relative(i0 as f32 / n))
                .w(gpui_kit::relative((i1 - i0 + 1) as f32 / n))
                .px(px(4.))
                .child(team_card(
                    &lane_key(&lane, i0),
                    s,
                    t,
                    &k.title,
                    k.duration.map(work::duration),
                    k.colour,
                    None,
                    Some(k.id),
                    days[i0],
                    cx,
                )),
        );
    }
    row.child(cells)
}

/// The glide key's lane of a block over several days (its line and first day).
fn lane_key(lane: &str, i0: usize) -> String {
    format!("{lane}-span{i0}")
}

// ---------- the bell ----------

/// One line of the bell's panel.
pub struct Note {
    pub key: String,
    pub at: i64,
    pub kind: NoteKind,
}

#[derive(Clone)]
pub enum NoteKind {
    /// Someone invites me (Create invite): Yes, Maybe, No, Other time.
    Invite(EventId),
    /// Someone answered my invitation.
    Answered(EventId, MemberId),
    /// Someone put me in an event or gave me a task.
    Added(Option<EventId>, Option<TaskId>),
    /// An event of mine is about to start (its reminder).
    Soon(EventId),
    /// D-179: a yearly subscription renews within two weeks: the item, its subscription's
    /// name, the day (days since 1970), its price.
    Renewal(
        cleis_core::EntryId,
        String,
        i64,
        Option<cleis_core::money::Money>,
    ),
    /// D-180 (mockup 54): an organization moved; the app followed at its sync. Its name, where
    /// it is now.
    Moved(String, String),
    /// 02/12/2026: one of the calendar's reminders of the day (a birthday, a renewal, a dated
    /// row), the setting "Calendar reminders" on.
    Mark(work::Mark),
}

impl CleisApp {
    /// D-263: what a notification is about, opened: an event or a task shown in the Calendar
    /// (its detail on the right), a renewing item in the Vault, a reminder's item, contact or
    /// page, an organization's settings. The bell closes; the notification counts as read.
    pub fn open_note(&mut self, kind: &NoteKind, window: &mut Window, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        s.agenda.bell = false;
        let event =
            |s: &Session, id: EventId| s.agenda.events.iter().find(|e| e.id == id).map(|e| e.day);
        match kind {
            NoteKind::Invite(id) | NoteKind::Answered(id, _) | NoteKind::Soon(id) => {
                let id = *id;
                let day = event(s, id);
                self.open_in_calendar(day, Some(id), None, cx);
            }
            NoteKind::Added(e, k) => {
                let day = e.and_then(|id| event(s, id)).or_else(|| {
                    k.and_then(|k| s.agenda.tasks.iter().find(|x| x.id == k))
                        .and_then(|k| k.day)
                });
                self.open_in_calendar(day, *e, if e.is_some() { None } else { *k }, cx);
            }
            NoteKind::Renewal(entry, ..) => self.fix_from_health(*entry, false, window, cx),
            NoteKind::Mark(m) => {
                let (entry, contact, page) = (m.entry, m.contact, m.page);
                self.open_mark(entry, contact, page, window, cx)
            }
            NoteKind::Moved(..) => {
                if let Some(s) = self.session() {
                    s.tab = crate::app::Tab::Settings;
                }
                self.go_to_page("Organization", cx)
            }
        }
        cx.notify();
    }

    fn open_in_calendar(
        &mut self,
        day: Option<i64>,
        event: Option<EventId>,
        task: Option<TaskId>,
        cx: &mut Context<Self>,
    ) {
        if let Some(s) = self.session() {
            s.tab = crate::app::Tab::Calendar;
            if let Some(d) = day {
                s.agenda.day = d;
                s.agenda.mini = None;
            }
            s.agenda.detail = event
                .map(super::agenda::Detail::Event)
                .or(task.map(super::agenda::Detail::Task));
            s.agenda.subtask = None;
        }
        cx.notify();
    }
}

/// D-179: a yearly renewal is said now (the bell shows even without the Calendar tab).
pub fn renewal_due(s: &Session) -> bool {
    notes(s)
        .iter()
        .any(|n| matches!(n.kind, NoteKind::Renewal(..)))
}

/// D-179: how long before a yearly renewal it is said.
pub const RENEWAL_NOTICE_DAYS: i64 = 14;

/// The yearly subscriptions renewing within two weeks (running ones, of the items one sees).
fn renewal_notes(s: &Session, today: i64, out: &mut Vec<Note>) {
    if !s.prefs.renewal_notice {
        return;
    }
    for e in &s.entries {
        for (i, p) in e.plans().into_iter().enumerate() {
            let yearly = p
                .price
                .as_ref()
                .and_then(|m| m.period)
                .is_some_and(|per| per == cleis_core::money::Period::Year);
            let running = matches!(
                p.status_on(today),
                cleis_core::entry::Subscription::Active
                    | cleis_core::entry::Subscription::RenewSoon
            );
            let Some(day) = p.renewal.as_deref().and_then(cleis_core::entry::iso_days) else {
                continue;
            };
            if !yearly || !running || !(0..=RENEWAL_NOTICE_DAYS).contains(&(day - today)) {
                continue;
            }
            let name = if p.name.is_empty() {
                e.name.clone()
            } else {
                format!("{} · {}", e.name, p.name)
            };
            out.push(Note {
                key: format!("renew:{}:{i}:{day}", e.id),
                at: local_ts(day - RENEWAL_NOTICE_DAYS, 9 * 60),
                kind: NoteKind::Renewal(e.id, name, day, p.price.clone()),
            });
        }
    }
}

/// The calendar's reminders of the day (02/12/2026), as its Reminders panel lists them; a yearly
/// renewal already told (D-179) is not told twice. Two rows of a table alike: one note.
fn mark_notes(s: &Session, today: i64, out: &mut Vec<Note>) {
    if !s.prefs.reminder_notice {
        return;
    }
    for m in super::agenda::marks(s, today, today) {
        if m.kind == work::MarkKind::Renewal
            && out.iter().any(|n| {
                matches!(&n.kind, NoteKind::Renewal(e, _, d, _) if Some(*e) == m.entry && *d == today)
            })
        {
            continue;
        }
        let what = m
            .entry
            .map(|e| e.to_string())
            .or(m.contact.map(|c| c.to_string()))
            .or(m.table.map(|t| format!("{t}:{}", m.title)))
            .unwrap_or_else(|| m.title.clone());
        let key = format!("mark:{:?}:{what}:{today}", m.kind);
        if out.iter().any(|n| n.key == key) {
            continue;
        }
        out.push(Note {
            key,
            at: local_ts(today, 0),
            kind: NoteKind::Mark(m),
        });
    }
}

/// Unix seconds of `minutes` after midnight on `day`, here.
fn local_ts(day: i64, minutes: u16) -> i64 {
    use chrono::TimeZone;
    let (y, m, d) = work::ymd(day);
    chrono::Local
        .with_ymd_and_hms(
            y as i32,
            m,
            d,
            u32::from(minutes / 60),
            u32::from(minutes % 60),
            0,
        )
        .earliest()
        .map(|t| t.timestamp())
        .unwrap_or(0)
}

/// The notifications (D-137: in the app only, never a popup): invitations, answers, what others
/// gave me, reminders due; the newest first.
pub fn notes(s: &Session) -> Vec<Note> {
    let now = cleis_core::now();
    let today = today();
    let p = &s.prefs.calendar;
    let mut out = vec![];
    for e in &s.agenda.events {
        let Some(me) = me_in(s, e.space) else {
            // A personal event: its reminder only.
            reminder_note(e, today, now, p, &mut out);
            continue;
        };
        let mine = e.author == Some(me);
        let past = e.end_day.max(e.day) < today && e.repeat == work::Repeat::Never;
        if !mine && e.involves(me) && !past {
            if e.invite && reply_of(s, e.id, me).is_none() {
                out.push(Note {
                    key: format!("inv:{}", e.id),
                    at: e.created,
                    kind: NoteKind::Invite(e.id),
                });
            } else {
                out.push(Note {
                    key: format!("add:{}", e.id),
                    at: e.created,
                    kind: NoteKind::Added(Some(e.id), None),
                });
            }
        }
        if mine {
            for r in s
                .agenda
                .replies
                .iter()
                .filter(|r| r.event == e.id && r.member != me)
            {
                out.push(Note {
                    key: format!("ans:{}:{}:{}", e.id, r.member, r.at),
                    at: r.at,
                    kind: NoteKind::Answered(e.id, r.member),
                });
            }
        }
        if e.involves(me) && reply_of(s, e.id, me).is_none_or(|r| r.answer != Answer::No) {
            reminder_note(e, today, now, p, &mut out);
        }
    }
    for k in &s.agenda.tasks {
        let Some(me) = me_in(s, k.space) else {
            continue;
        };
        if k.author != Some(me) && k.done_by(me) && k.done.is_none() {
            out.push(Note {
                key: format!("add:{}", k.id),
                at: k.created,
                kind: NoteKind::Added(None, Some(k.id)),
            });
        }
    }
    renewal_notes(s, today, &mut out);
    mark_notes(s, today, &mut out);
    // D-180: the organizations that moved (their app followed by itself).
    for o in s.all_orgs() {
        if let Some((to, at)) = &o.ui.moved_to {
            out.push(Note {
                key: format!("moved:{}:{at}", o.m.key()),
                at: *at,
                kind: NoteKind::Moved(o.m.name.clone(), to.clone()),
            });
        }
    }
    out.retain(|n| {
        !p.dismissed.contains(&n.key) && p.snoozed.get(&n.key).is_none_or(|t| *t <= now)
    });
    out.sort_by_key(|n| std::cmp::Reverse(n.at));
    // Answers and additions older than two weeks are no longer news.
    out.retain(|n| {
        matches!(
            n.kind,
            NoteKind::Invite(_) | NoteKind::Soon(_) | NoteKind::Renewal(..)
        ) || n.at > now - 14 * 86_400
    });
    out
}

fn reminder_note(
    e: &Event,
    today: i64,
    now: i64,
    _p: &cleis_core::settings::CalendarPrefs,
    out: &mut Vec<Note>,
) {
    let (Some(before), Some(start)) = (e.reminder, e.start) else {
        return;
    };
    if !e.on(today) {
        return;
    }
    let at = local_ts(today, start);
    let from = at - i64::from(before) * 60;
    let until = at + i64::from(e.minutes().unwrap_or(30)) * 60;
    if (from..until).contains(&now) {
        out.push(Note {
            key: format!("rem:{}:{today}", e.id),
            at: from,
            kind: NoteKind::Soon(e.id),
        });
    }
}

/// How many notifications are new (after "Mark all read"), reminders due always counted.
pub fn unread(s: &Session) -> usize {
    let seen = s.prefs.calendar.seen;
    notes(s)
        .iter()
        .filter(|n| {
            n.at > seen
                || matches!(
                    n.kind,
                    NoteKind::Soon(_) | NoteKind::Invite(_) | NoteKind::Renewal(..)
                )
        })
        .count()
}

/// The bell of the top bar, its count, and its panel.
pub fn bell(s: &Session, t: &Tokens, cx: &mut Context<CleisApp>) -> impl IntoElement {
    let n = unread(s);
    let open = s.agenda.bell;
    div()
        .relative()
        .child(
            icon_button("bell", t, "bell", false)
                .no_drag()
                .occlude()
                .when(open, |d| d.bg(t.surface_hover))
                .tooltip(tip(tr("Notifications")))
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Some(s) = this.session() {
                        s.agenda.bell = !s.agenda.bell;
                        s.agenda.new_menu = false;
                    }
                    cx.notify();
                }))
                .test_support(),
        )
        .when(n > 0, |d| {
            d.child(
                div()
                    .absolute()
                    .top(px(1.))
                    .right(px(0.))
                    .min_w(px(14.))
                    .h(px(14.))
                    .px(px(3.))
                    .rounded_full()
                    .bg(t.primary)
                    .text_color(t.primary_ink)
                    .text_size(px(9.))
                    .line_height(px(14.))
                    .font_weight(W_STRONG)
                    .flex()
                    .justify_center()
                    .child(n.min(99).to_string()),
            )
        })
        .when(open, |d| {
            d.child(popup_below(bell_panel(s, t, cx), CONTROL_MD))
        })
}

fn answer_line(a: Answer, who: &str) -> String {
    match a {
        Answer::Yes => crate::trf!("{} accepted", who),
        Answer::Maybe => crate::trf!("{} answered maybe", who),
        Answer::No => crate::trf!("{} declined", who),
        Answer::Other => crate::trf!("{} proposes another time", who),
    }
}

fn bell_panel(s: &Session, t: &Tokens, cx: &mut Context<CleisApp>) -> impl IntoElement {
    let all = notes(s);
    let now = cleis_core::now();
    let start_of_day = local_ts(today(), 0);
    let mut list = div().flex().flex_col();
    let mut section = None;
    if all.is_empty() {
        list = list.child(
            div()
                .p(px(16.))
                .text_size(TEXT_SM)
                .text_color(t.text_faint)
                .child(tr("Nothing new")),
        );
    }
    for n in all.iter().take(30) {
        let sec = if n.at >= start_of_day
            || matches!(
                n.kind,
                NoteKind::Soon(_) | NoteKind::Renewal(..) | NoteKind::Mark(_)
            ) {
            "Today"
        } else {
            "Earlier"
        };
        if section != Some(sec) {
            section = Some(sec);
            list = list.child(
                div()
                    .px(px(14.))
                    .pt(px(10.))
                    .pb(px(4.))
                    .text_size(TEXT_XS)
                    .font_weight(W_MEDIUM)
                    .text_color(t.text_muted)
                    .child(tr(sec)),
            );
        }
        let unread = n.at > s.prefs.calendar.seen;
        list = list.child(note_row(s, n, unread, now, t, cx));
    }
    menu_in(
        "bell-panel",
        div().child(
            menu_box(t)
                .id("bell-panel")
                .relative()
                .w(px(400.))
                .p(px(0.))
                .max_h(px(620.))
                .overflow_y_scroll()
                .child(
                    div()
                        .px(px(14.))
                        .py(px(10.))
                        .flex()
                        .items_center()
                        .border_b_1()
                        .border_color(t.line)
                        .child(
                            div()
                                .flex_1()
                                .font_weight(W_STRONG)
                                .child(tr("Notifications")),
                        )
                        .child(
                            div()
                                .id("bell-read")
                                .text_size(TEXT_SM)
                                .text_color(t.accent_text)
                                .cursor_pointer()
                                .hover(|d| d.underline())
                                .child(tr("Mark all read"))
                                .on_click(cx.listener(|this, _, _, cx| this.mark_all_read(cx)))
                                .test_support(),
                        ),
                )
                .child(list)
                .test_support(),
        ),
    )
}

fn small_btn(id: String, t: &Tokens, label: &'static str, on: bool) -> gpui_kit::Stateful<Div> {
    button(
        SharedString::from(id),
        t,
        if on {
            BtnKind::Primary
        } else {
            BtnKind::Default
        },
        true,
    )
    .child(tr(label))
}

fn note_row(
    s: &Session,
    n: &Note,
    unread: bool,
    now: i64,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> impl IntoElement {
    let ev = |id: EventId| s.agenda.events.iter().find(|e| e.id == id);
    let when = |e: &Event| {
        let mut v = vec![short_date(e.day)];
        if let Some(a) = e.start {
            v.push(match e.end {
                Some(b) => format!("{} – {}", work::clock(a), work::clock(b)),
                None => work::clock(a),
            });
        }
        v.join(" · ")
    };
    let key = n.key.clone();
    let (face, title, line, actions): (Div, String, String, Div) = match &n.kind {
        NoteKind::Invite(id) => {
            let Some(e) = ev(*id) else {
                return div().into_any_element();
            };
            let who = from_whom(s, e.author, e.space).unwrap_or_default();
            let id = *id;
            let proposing = s.agenda.proposal.as_ref().filter(|p| p.event == id);
            let mut acts =
                div().flex().flex_col().gap(px(8.)).child(
                    div()
                        .flex()
                        .gap(px(6.))
                        .child(
                            small_btn(format!("inv-yes-{id}"), t, "Yes", false)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.answer(id, Answer::Yes, cx)
                                }))
                                .test_support(),
                        )
                        .child(
                            small_btn(format!("inv-maybe-{id}"), t, "Maybe", false)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.answer(id, Answer::Maybe, cx)
                                }))
                                .test_support(),
                        )
                        .child(
                            small_btn(format!("inv-no-{id}"), t, "No", false)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.answer(id, Answer::No, cx)
                                }))
                                .test_support(),
                        )
                        .child(
                            small_btn(
                                format!("inv-other-{id}"),
                                t,
                                "Other time",
                                proposing.is_some(),
                            )
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.start_proposal(id, window, cx)
                            }))
                            .test_support(),
                        ),
                );
            if let Some(p) = proposing {
                acts = acts.child(
                    div()
                        .p(px(10.))
                        .rounded(RADIUS_MD)
                        .border_1()
                        .border_color(t.line)
                        .flex()
                        .flex_col()
                        .gap(px(8.))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.))
                                .child(
                                    icon_button("prop-day-prev", t, "chevronL", true)
                                        .tooltip(tip(tr("Previous day")))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.proposal_step(-1, 0, cx)
                                        }))
                                        .test_support(),
                                )
                                .child(
                                    div()
                                        .h(CONTROL_SM)
                                        .px(px(8.))
                                        .flex()
                                        .items_center()
                                        .gap(px(6.))
                                        .rounded(RADIUS_MD)
                                        .border_1()
                                        .border_color(t.line_strong)
                                        .child(icon("calendar", 13., t.text_muted))
                                        .child(short_date(p.day)),
                                )
                                .child(
                                    icon_button("prop-day-next", t, "chevronR", true)
                                        .tooltip(tip(tr("Next day")))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.proposal_step(1, 0, cx)
                                        }))
                                        .test_support(),
                                )
                                .child(
                                    icon_button("prop-earlier", t, "chevronL", true)
                                        .tooltip(tip(tr("15 min earlier")))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.proposal_step(0, -15, cx)
                                        }))
                                        .test_support(),
                                )
                                .child(
                                    div()
                                        .h(CONTROL_SM)
                                        .px(px(8.))
                                        .flex()
                                        .items_center()
                                        .rounded(RADIUS_MD)
                                        .border_1()
                                        .border_color(t.line_strong)
                                        .child(work::clock(p.start)),
                                )
                                .child(
                                    icon_button("prop-later", t, "chevronR", true)
                                        .tooltip(tip(tr("15 min later")))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.proposal_step(0, 15, cx)
                                        }))
                                        .test_support(),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.))
                                .child(div().flex_1().child(Input::new(&p.note).id("prop-note")))
                                .child(
                                    button("prop-send", t, BtnKind::Primary, true)
                                        .child(tr("Send"))
                                        .on_click(
                                            cx.listener(|this, _, _, cx| this.send_proposal(cx)),
                                        )
                                        .test_support(),
                                ),
                        ),
                );
            }
            (
                face_sized(s, t, &Person::Member(e.author.unwrap_or_default()), 26.),
                e.title.clone(),
                crate::trf!("{} invites you · {}", who, when(e)),
                acts,
            )
        }
        NoteKind::Answered(id, m) => {
            let Some(e) = ev(*id) else {
                return div().into_any_element();
            };
            let Some(r) = reply_of(s, *id, *m) else {
                return div().into_any_element();
            };
            let name = member(s, *m).map(|x| x.name.clone()).unwrap_or_default();
            let first = name.split_whitespace().next().unwrap_or(&name).to_owned();
            let mut line = answer_line(r.answer, &first);
            if let (Answer::Other, Some(d)) = (r.answer, r.day) {
                line = format!(
                    "{line} · {}{}",
                    short_date(d),
                    r.start
                        .map(|x| format!(" {}", work::clock(x)))
                        .unwrap_or_default()
                );
            }
            if !r.note.is_empty() {
                line = format!("{line} · “{}”", r.note);
            }
            let (id, m) = (*id, *m);
            let acts = div()
                .flex()
                .gap(px(6.))
                .when(r.answer == Answer::Other, |d| {
                    d.child(
                        small_btn(format!("take-time-{id}-{m}"), t, "Take this time", false)
                            .on_click(
                                cx.listener(move |this, _, _, cx| this.take_proposal(id, m, cx)),
                            )
                            .test_support(),
                    )
                });
            (
                face_sized(s, t, &Person::Member(m), 26.),
                e.title.clone(),
                line,
                acts,
            )
        }
        NoteKind::Added(e, k) => {
            if let Some(e) = e.and_then(ev) {
                let who = from_whom(s, e.author, e.space).unwrap_or_default();
                let id = e.id;
                (
                    face_sized(s, t, &Person::Member(e.author.unwrap_or_default()), 26.),
                    e.title.clone(),
                    crate::trf!("{} added you · {}", who, when(e)),
                    div().flex().child(
                        small_btn(format!("open-ev-{id}"), t, "Open", false)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.edit_event(id, window, cx)
                            }))
                            .test_support(),
                    ),
                )
            } else if let Some(k) = k.and_then(|k| s.agenda.tasks.iter().find(|x| x.id == k)) {
                let who = from_whom(s, k.author, k.space).unwrap_or_default();
                let mut what = vec![];
                if let Some(d) = k.day {
                    what.push(short_date(d));
                }
                if let Some(du) = k.duration {
                    what.push(work::duration(du));
                }
                (
                    face_sized(s, t, &Person::Member(k.author.unwrap_or_default()), 26.),
                    k.title.clone(),
                    crate::trf!("{} added a task for you · {}", who, what.join(" · ")),
                    div(),
                )
            } else {
                return div().into_any_element();
            }
        }
        NoteKind::Soon(id) => {
            let Some(e) = ev(*id) else {
                return div().into_any_element();
            };
            let mins = e
                .start
                .map(|st| (local_ts(today(), st) - now) / 60)
                .unwrap_or(0);
            let title = if mins > 0 {
                crate::trf!("{} in {} min", e.title, mins)
            } else {
                crate::trf!("{} now", e.title)
            };
            let id = *id;
            let k1 = key.clone();
            (
                div()
                    .size(px(26.))
                    .flex_none()
                    .rounded_full()
                    .bg(t.surface_active)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icon("bell", 13., t.text_muted)),
                title,
                when(e),
                div()
                    .flex()
                    .gap(px(6.))
                    .child(
                        small_btn(format!("soon-open-{id}"), t, "Open", false)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.edit_event(id, window, cx)
                            }))
                            .test_support(),
                    )
                    .child(
                        small_btn(format!("soon-snooze-{id}"), t, "In 5 min", false)
                            .on_click(
                                cx.listener(move |this, _, _, cx| this.snooze(k1.clone(), 5, cx)),
                            )
                            .test_support(),
                    ),
            )
        }
        NoteKind::Moved(org, to) => (
            div()
                .size(px(26.))
                .flex_none()
                .rounded_full()
                .bg(t.surface_active)
                .flex()
                .items_center()
                .justify_center()
                .child(icon("server", 13., t.text_muted)),
            crate::trf!("{} moved", org),
            crate::trf!("Now on {}", to),
            div(),
        ),
        NoteKind::Mark(m) => {
            let title = match m.kind {
                work::MarkKind::Renewal => crate::trf!("{} renews today", m.title),
                work::MarkKind::Birthday => crate::trf!("{}'s birthday today", m.title),
                work::MarkKind::Row => crate::trf!("{} today", m.title),
            };
            let line = match &m.price {
                Some(p) => format!("{} · {}", short_date(m.day), crate::format::money(p, false)),
                None => short_date(m.day),
            };
            let (entry, contact, page) = (m.entry, m.contact, m.page);
            (
                div()
                    .size(px(26.))
                    .flex_none()
                    .rounded_full()
                    .bg(t.surface_active)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icon(super::agenda::mark_icon(m.kind), 13., t.text_muted)),
                title,
                line,
                div().flex().gap(px(6.)).child(
                    small_btn(format!("mark-open-{}", n.key), t, "Open", false)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            if let Some(s) = this.session() {
                                s.agenda.bell = false;
                            }
                            this.open_mark(entry, contact, page, window, cx)
                        }))
                        .test_support(),
                ),
            )
        }
        NoteKind::Renewal(entry, name, day, price) => {
            let entry = *entry;
            let left = day - today();
            let title = match left {
                0 => crate::trf!("{} renews today", name),
                1 => crate::trf!("{} renews tomorrow", name),
                n => crate::trf!("{} renews in {} days", name, n),
            };
            let line = match price {
                Some(m) => format!("{} · {}", short_date(*day), crate::format::money(m, false)),
                None => short_date(*day),
            };
            let k1 = key.clone();
            (
                div()
                    .size(px(26.))
                    .flex_none()
                    .rounded_full()
                    .bg(t.surface_active)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icon("repeat", 13., t.text_muted)),
                title,
                line,
                div()
                    .flex()
                    .gap(px(6.))
                    .child(
                        small_btn(format!("renew-open-{entry}"), t, "Open", false)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                if let Some(s) = this.session() {
                                    s.agenda.bell = false;
                                }
                                this.fix_from_health(entry, false, window, cx)
                            }))
                            .test_support(),
                    )
                    .child(
                        small_btn(format!("renew-later-{entry}"), t, "Tomorrow", false)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.snooze(k1.clone(), 24 * 60, cx)
                            }))
                            .test_support(),
                    ),
            )
        }
    };
    let k2 = key.clone();
    // 14/12/2026 (user's request, D-263): a click on the notification opens what it is about
    // (its buttons keep their own action).
    let subject = n.kind.clone();
    div()
        .id(SharedString::from(format!("note-{}", n.key)))
        .group(SharedString::from(format!("noterow-{}", n.key)))
        .cursor_pointer()
        .hover(|d| d.bg(t.surface_hover))
        .on_click(cx.listener(move |this, _, window, cx| this.open_note(&subject, window, cx)))
        .px(px(14.))
        .py(px(10.))
        .flex()
        .items_start()
        .gap(px(10.))
        .border_b_1()
        .border_color(t.line)
        .child(
            div()
                .w(px(6.))
                .pt(px(10.))
                .child(div().when(unread, |d| d.size(px(6.)).rounded_full().bg(t.accent_text))),
        )
        .child(face)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(div().font_weight(W_STRONG).child(title))
                .child(
                    div()
                        .text_size(TEXT_SM)
                        .text_color(t.text_muted)
                        .child(line),
                )
                // Its buttons do their own action, not the row's.
                .child(
                    div()
                        .pt(px(6.))
                        .on_mouse_down(gpui_kit::MouseButton::Left, |_, _, cx| {
                            cx.stop_propagation()
                        })
                        .child(actions),
                ),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .items_end()
                .gap(px(4.))
                .child(
                    div()
                        .text_size(TEXT_XS)
                        .text_color(t.text_faint)
                        .child(crate::format::when(n.at, cleis_core::now())),
                )
                .child(
                    div()
                        .invisible()
                        .on_mouse_down(gpui_kit::MouseButton::Left, |_, _, cx| {
                            cx.stop_propagation()
                        })
                        .group_hover(SharedString::from(format!("noterow-{}", n.key)), |d| {
                            d.visible()
                        })
                        .child(
                            icon_button(format!("note-x-{}", n.key), t, "x", true)
                                .tooltip(tip(tr("Dismiss")))
                                .on_click(
                                    cx.listener(move |this, _, _, cx| this.dismiss(k2.clone(), cx)),
                                )
                                .test_support(),
                        ),
                ),
        )
        .test_support()
        .into_any_element()
}

// ---------- the drag of a card ----------

/// What a card's drag carries: the card moved, or one of its edges (several days).
#[derive(Clone)]
pub struct CardDrag {
    pub event: Option<EventId>,
    pub task: Option<TaskId>,
    pub edge: Edge,
    pub title: SharedString,
    /// What the card shows under its title (its hour, its length) and its colour.
    pub sub: SharedString,
    pub colour: Option<gpui_kit::Hsla>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Edge {
    Move,
    Start,
    End,
}

/// What follows the pointer while a card moves.
pub struct CardGhost(pub CardDrag);

/// The card follows the pointer (D-154), while the grid shows it where it would land; a card's
/// edge dragged stretches the card itself, nothing follows.
impl Render for CardGhost {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let d = &self.0;
        if d.edge != Edge::Move {
            return div();
        }
        let t = crate::theme::tokens(cx);
        div()
            .w(px(150.))
            .px(px(8.))
            .py(px(5.))
            .flex()
            .flex_col()
            .rounded(RADIUS_MD)
            .bg(t.surface_raised)
            .border_1()
            .border_color(t.line_strong)
            .shadow_lg()
            .opacity(0.92)
            .when_some(d.colour, |x, c| x.border_l_2().border_color(c))
            .child(
                div()
                    .text_size(TEXT_SM)
                    .font_weight(W_STRONG)
                    .text_color(t.text)
                    .overflow_hidden()
                    .text_ellipsis()
                    .whitespace_nowrap()
                    .child(d.title.clone()),
            )
            .when(!d.sub.is_empty(), |x| {
                x.child(
                    div()
                        .text_size(TEXT_XS)
                        .text_color(t.text_muted)
                        .child(d.sub.clone()),
                )
            })
    }
}

pub fn card_ghost(
    d: &CardDrag,
    _: gpui_kit::Point<gpui_kit::Pixels>,
    _: &mut Window,
    cx: &mut gpui_kit::App,
) -> Entity<CardGhost> {
    let d = d.clone();
    cx.new(|_| CardGhost(d))
}

/// An event as it would be dropped on `day`.
fn moved_event(e: &Event, edge: Edge, day: i64) -> Event {
    let mut e = e.clone();
    let span = (e.end_day - e.day).max(0);
    match edge {
        Edge::Move => {
            e.day = day;
            e.end_day = day + span;
        }
        Edge::Start => e.day = day.min(e.end_day),
        Edge::End => e.end_day = day.max(e.day),
    }
    e
}

/// Mockup 66b: an event moved to minute `m` of its day (its length kept), or its end set there.
fn at_minute_event(mut e: Event, edge: Edge, m: Option<u16>) -> Event {
    let Some(m) = m else { return e };
    match edge {
        Edge::Move => {
            let len = match (e.start, e.end) {
                (Some(a), Some(b)) if b > a => b - a,
                _ => 60,
            };
            e.start = Some(m);
            e.end = Some((m + len).min(24 * 60 - 5));
        }
        Edge::End => {
            let a = e.start.unwrap_or(m);
            e.end = Some((m + 15).max(a + 15).min(24 * 60 - 5));
            e.end_day = e.day;
        }
        Edge::Start => {}
    }
    e
}

/// A task moved to minute `m` of its day.
fn at_minute_task(mut k: Task, edge: Edge, m: Option<u16>) -> Task {
    if let (Some(m), Edge::Move) = (m, edge) {
        k.time = Some(m);
    }
    k
}

/// A task as it would be dropped on `day`.
fn moved_task(k: &Task, edge: Edge, day: i64) -> Task {
    let mut k = k.clone();
    let first = k.day.unwrap_or(day);
    let last = k.last_day().unwrap_or(day);
    let (a, b) = match edge {
        Edge::Move => (day, day + (last - first)),
        Edge::Start => (day.min(last), last),
        Edge::End => (first, day.max(first)),
    };
    k.day = Some(a);
    k.end_day = (b > a).then_some(b);
    k
}

// ---------- actions ----------

impl CleisApp {
    /// Makes the organization's calendar space when it has none and this member may (D-149):
    /// given to every member, like the organization's "Uncategorized" contacts.
    pub fn ensure_calendar(&mut self, key: &str, cx: &mut Context<Self>) -> Option<SpaceId> {
        if let Some(sp) = self.session().and_then(|s| calendar_of(s, key)) {
            return Some(sp);
        }
        let manage = self
            .session()?
            .all_orgs()
            .find(|o| o.m.key() == key)
            .is_some_and(|o| o.can(Perm::Manage) && o.state.is_some());
        if !manage {
            return None;
        }
        self.in_org(key, |app| app.org_new_calendar_space(cx))
            .flatten()
    }

    /// Calendar tab opened: an admin makes the organizations' calendars for everyone.
    pub fn agenda_opened(&mut self, cx: &mut Context<Self>) {
        for key in self.org_keys() {
            let _ = self.ensure_calendar(&key, cx);
        }
    }

    pub fn toggle_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let open = self.session().is_some_and(|s| s.agenda.picker.is_some());
        if open {
            if let Some(s) = self.session() {
                s.agenda.picker = None;
            }
            cx.notify();
            return;
        }
        let search = cx.new(|cx| InputState::new(window, cx).placeholder(tr("Name or e-mail")));
        search.update(cx, |i, cx| i.focus(window, cx));
        let sub = cx.subscribe_in(
            &search,
            window,
            |_: &mut CleisApp, _, ev: &InputEvent, _, cx| {
                if matches!(ev, InputEvent::Change) {
                    cx.notify();
                }
            },
        );
        if let Some(s) = self.session() {
            s.agenda.picker = Some(Picker {
                search,
                open: BTreeSet::new(),
                naming: None,
                _sub: sub,
            });
            s.agenda.share_menu = false;
            s.agenda.share_for = None;
        }
        cx.notify();
    }

    /// A colleague ticked or unticked: listed under People and shown, or no longer shown.
    pub fn pick_person(&mut self, id: MemberId, cx: &mut Context<Self>) {
        self.calendar_prefs_with(
            move |p| {
                if !p.people.contains(&id) {
                    p.people.push(id);
                    p.hidden.remove(&id);
                } else if p.hidden.contains(&id) {
                    p.hidden.remove(&id);
                } else {
                    p.hidden.insert(id);
                }
            },
            cx,
        );
        self.publish_mirrors(cx);
    }

    fn pick_group(&mut self, id: GroupId, cx: &mut Context<Self>) {
        self.calendar_prefs_with(
            move |p| {
                if !p.groups.contains(&id) {
                    p.groups.push(id);
                    p.groups_on.insert(id);
                } else if !p.groups_on.remove(&id) {
                    p.groups_on.insert(id);
                }
            },
            cx,
        )
    }

    fn set_share(&mut self, v: Share, cx: &mut Context<Self>) {
        let target = self.session().and_then(|s| s.agenda.share_for.clone());
        self.calendar_prefs_with(
            move |p| match &target {
                // Mockup 73a: an account calendar's own choice.
                Some(k) => {
                    if let Some(c) = p.outside.iter_mut().find(|c| &c.key == k) {
                        c.share = Some(v);
                    }
                }
                None => p.share = v,
            },
            cx,
        );
        if let Some(s) = self.session() {
            s.agenda.share_menu = false;
            s.agenda.share_for = None;
        }
        self.publish_mirrors(cx);
    }

    /// Mockup 73a: the menu "[its name] on other screens" of an account calendar.
    pub fn open_cal_share(&mut self, key: String, cx: &mut Context<Self>) {
        if self.just_closed(&format!("share:{key}")) {
            return;
        }
        if let Some(s) = self.session() {
            let same = s.agenda.share_menu && s.agenda.share_for.as_deref() == Some(key.as_str());
            s.agenda.share_menu = !same;
            s.agenda.share_for = (!same).then_some(key);
        }
        cx.notify();
    }

    /// My personal calendar published to each organization's members, as Settings › Calendar
    /// says (D-131): six weeks back, twelve ahead.
    pub fn publish_mirrors(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let share = s.prefs.calendar.share;
        let now = today();
        let personal_e: Vec<&Event> = s
            .agenda
            .events
            .iter()
            .filter(|e| !is_calendar(&s.agenda, e.space))
            .collect();
        let personal_t: Vec<&Task> = s
            .agenda
            .tasks
            .iter()
            .filter(|t| !is_calendar(&s.agenda, t.space))
            .collect();
        let mut out = vec![];
        for sp in &s.agenda.spaces {
            let Some(me) = me_in(s, sp.id) else { continue };
            // A shared sync shows My calendar when its "Calendar" is ticked (mockup 69c2).
            let share = s
                .org_of(sp.id)
                .and_then(|o| super::shared_sync::calendar_share(s, &o.m.key()))
                .unwrap_or(share);
            // Mockup 73a: an account calendar's events as it is shared, the others as My
            // calendar.
            let of = |e: &Event| {
                e.outside
                    .as_ref()
                    .and_then(|r| {
                        s.prefs
                            .calendar
                            .outside
                            .iter()
                            .find(|c| c.key == r.calendar)
                    })
                    .and_then(|c| match c.owner() {
                        // D-249: another person's calendar shared with my account.
                        Some(_) => Some(Share::Nobody),
                        None => c.share,
                    })
                    .unwrap_or(share)
            };
            let pick = |level: Share| -> Vec<&Event> {
                personal_e
                    .iter()
                    .copied()
                    .filter(|e| of(e) == level)
                    .collect()
            };
            let tasks_at =
                |level: Share| -> &[&Task] { if share == level { &personal_t } else { &[] } };
            let mut m = work::mirror(
                me,
                Share::Members,
                &pick(Share::Members),
                tasks_at(Share::Members),
                now - 42,
                now + 84,
            );
            let busy = work::mirror(
                me,
                Share::Busy,
                &pick(Share::Busy),
                tasks_at(Share::Busy),
                now - 42,
                now + 84,
            );
            m.share = if !m.items.is_empty() || share == Share::Members {
                Share::Members
            } else if !busy.items.is_empty() || share == Share::Busy {
                Share::Busy
            } else {
                Share::Nobody
            };
            m.items.extend(busy.items);
            m.space = Some(sp.id);
            let same = s
                .agenda
                .mirrors
                .iter()
                .find(|x| x.member == me && x.space == Some(sp.id))
                .is_some_and(|x| x.share == m.share && x.items == m.items);
            if !same {
                out.push((sp.id, m));
            }
        }
        for (sp, m) in out {
            if s.vault.put_mirror(sp, &m).is_ok() {
                s.agenda
                    .mirrors
                    .retain(|x| !(x.member == m.member && x.space == Some(sp)));
                s.agenda.mirrors.push(m);
            }
        }
        s.agenda.mirror_dirty = false;
        cx.notify();
    }

    /// Mark all read (mockup Notifications).
    fn mark_all_read(&mut self, cx: &mut Context<Self>) {
        let now = cleis_core::now();
        self.calendar_prefs_with(move |p| p.seen = now, cx);
    }

    fn dismiss(&mut self, key: String, cx: &mut Context<Self>) {
        self.calendar_prefs_with(
            move |p| {
                p.dismissed.insert(key);
                // Forget what was dismissed long ago (the keys of old items).
                if p.dismissed.len() > 400 {
                    let keep: BTreeSet<String> =
                        p.dismissed.iter().rev().take(300).cloned().collect();
                    p.dismissed = keep;
                }
            },
            cx,
        )
    }

    fn snooze(&mut self, key: String, minutes: i64, cx: &mut Context<Self>) {
        let until = cleis_core::now() + minutes * 60;
        self.calendar_prefs_with(
            move |p| {
                p.snoozed.retain(|_, t| *t > cleis_core::now());
                p.snoozed.insert(key, until);
            },
            cx,
        )
    }

    /// My answer to an invitation: a record of mine, beside the event (conception § 5.1).
    pub fn answer(&mut self, event: EventId, answer: Answer, cx: &mut Context<Self>) {
        self.write_reply(event, answer, None, String::new(), cx);
    }

    fn write_reply(
        &mut self,
        event: EventId,
        answer: Answer,
        when: Option<(i64, u16)>,
        note: String,
        cx: &mut Context<Self>,
    ) {
        let Some(s) = self.session() else { return };
        let Some(e) = s.agenda.events.iter().find(|e| e.id == event) else {
            return;
        };
        let space = e.space;
        let Some(me) = me_in(s, space) else { return };
        let r = Reply {
            event,
            member: me,
            answer,
            day: when.map(|w| w.0),
            start: when.map(|w| w.1),
            note,
            at: cleis_core::now(),
        };
        // Ctrl+Z gives the answer before back (audit of 09/12).
        let before = s
            .agenda
            .replies
            .iter()
            .find(|x| x.event == event && x.member == me)
            .cloned();
        match s.vault.put_reply(space, &r) {
            Ok(()) => {
                s.agenda.redo.clear();
                s.agenda.undo.push(super::agenda::UndoStep {
                    replies: vec![((event, me, space), before)],
                    ..Default::default()
                });
                s.agenda
                    .replies
                    .retain(|x| !(x.event == event && x.member == me));
                s.agenda.replies.push(r);
                s.agenda.proposal = None;
                s.toast = Some(tr("Answer sent").into());
            }
            Err(e) => s.toast = Some(crate::trf!("Not saved: {}", e).into()),
        }
        cx.notify();
    }

    fn start_proposal(&mut self, event: EventId, window: &mut Window, cx: &mut Context<Self>) {
        let Some((day, start)) = self.session().and_then(|s| {
            s.agenda
                .events
                .iter()
                .find(|e| e.id == event)
                .map(|e| (e.day, e.start.unwrap_or(9 * 60)))
        }) else {
            return;
        };
        let note = cx.new(|cx| InputState::new(window, cx).placeholder(tr("Add a word…")));
        if let Some(s) = self.session() {
            s.agenda.proposal = if s.agenda.proposal.as_ref().is_some_and(|p| p.event == event) {
                None
            } else {
                Some(Proposal {
                    event,
                    day,
                    start,
                    note,
                })
            };
        }
        cx.notify();
    }

    fn proposal_step(&mut self, days: i64, minutes: i32, cx: &mut Context<Self>) {
        if let Some(p) = self.session().and_then(|s| s.agenda.proposal.as_mut()) {
            p.day += days;
            p.start = (i32::from(p.start) + minutes).clamp(0, 23 * 60 + 45) as u16;
        }
        cx.notify();
    }

    fn send_proposal(&mut self, cx: &mut Context<Self>) {
        let Some((event, day, start, note)) = self.session().and_then(|s| {
            s.agenda.proposal.as_ref().map(|p| {
                (
                    p.event,
                    p.day,
                    p.start,
                    p.note.read(cx).value().trim().to_string(),
                )
            })
        }) else {
            return;
        };
        self.write_reply(event, Answer::Other, Some((day, start)), note, cx);
    }

    /// The organizer takes the time proposed: the event moves, its length kept; the one who
    /// proposed it is counted in (their answer becomes Yes when they next look).
    fn take_proposal(&mut self, event: EventId, m: MemberId, cx: &mut Context<Self>) {
        self.remember(vec![event], vec![]);
        let Some(s) = self.session() else { return };
        let Some(r) = reply_of(s, event, m).cloned() else {
            return;
        };
        let Some(e) = s.agenda.events.iter_mut().find(|e| e.id == event) else {
            return;
        };
        let span = e.end_day - e.day;
        if let Some(d) = r.day {
            e.day = d;
            e.end_day = d + span;
        }
        if let (Some(a), Some(st)) = (e.start, r.start) {
            let len = e.end.map(|b| b.saturating_sub(a));
            e.start = Some(st);
            e.end = len.map(|l| (st + l).min(23 * 60 + 59));
        }
        e.updated = cleis_core::now();
        let e = e.clone();
        let key = format!("ans:{}:{}:{}", event, m, r.at);
        match s.vault.put_event(&e) {
            Ok(()) => s.toast = Some(crate::trf!("Moved to {}", short_date(e.day)).into()),
            Err(x) => s.toast = Some(crate::trf!("Not saved: {}", x).into()),
        }
        self.dismiss(key, cx);
    }

    /// A card dragged over `day`: shown there as it would be dropped.
    pub fn drag_hover(&mut self, d: &CardDrag, day: i64, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let ui = &mut s.agenda;
        let key = (d.event, d.task, d.edge, day);
        if ui.preview_at == Some(key) {
            return;
        }
        ui.preview_at = Some(key);
        let m = ui.drop_minute;
        ui.preview_event = d
            .event
            .and_then(|id| ui.events.iter().find(|e| e.id == id))
            .map(|e| at_minute_event(moved_event(e, d.edge, day), d.edge, m));
        ui.preview_task = d
            .task
            .and_then(|id| ui.tasks.iter().find(|k| k.id == id))
            .map(|k| at_minute_task(moved_task(k, d.edge, day), d.edge, m));
        cx.notify();
    }

    /// A card dropped on `day`: moved there, or its first or last day set there.
    pub fn drop_card(&mut self, d: &CardDrag, day: i64, cx: &mut Context<Self>) {
        // A read-only event from outside (D-163) stays where its calendar puts it.
        if let (Some(id), Some(s)) = (d.event, self.session())
            && s.agenda
                .events
                .iter()
                .find(|e| e.id == id)
                .and_then(|e| super::outside::cal_of(s, e))
                .is_some_and(|c| !c.writable())
        {
            s.agenda.preview_at = None;
            s.agenda.preview_event = None;
            s.toast = Some(crate::i18n::tr("Read only").into());
            cx.notify();
            return;
        }
        self.remember(d.event.into_iter().collect(), d.task.into_iter().collect());
        let Some(s) = self.session() else { return };
        let now = cleis_core::now();
        s.agenda.preview_at = None;
        s.agenda.preview_event = None;
        s.agenda.preview_task = None;
        // Mockup 66b: dropped in the hours, at that minute.
        let m = s.agenda.drop_minute.take();
        let result = if let Some(id) = d.event {
            let Some(e) = s.agenda.events.iter_mut().find(|e| e.id == id) else {
                return;
            };
            *e = at_minute_event(moved_event(e, d.edge, day), d.edge, m);
            e.updated = now;
            let e = e.clone();
            s.vault.put_event(&e)
        } else if let Some(id) = d.task {
            let Some(k) = s.agenda.tasks.iter_mut().find(|k| k.id == id) else {
                return;
            };
            *k = at_minute_task(moved_task(k, d.edge, day), d.edge, m);
            k.updated = now;
            let k = k.clone();
            s.vault.put_task(&k)
        } else {
            return;
        };
        if let Err(e) = result {
            s.toast = Some(crate::trf!("Not saved: {}", e).into());
        }
        s.agenda.mirror_dirty = true;
        cx.notify();
    }

    /// Right-click › Private: kept out of what others see of my calendar.
    pub fn toggle_private(&mut self, id: EventId, cx: &mut Context<Self>) {
        self.remember(vec![id], vec![]);
        let Some(s) = self.session() else { return };
        if let Some(e) = s.agenda.events.iter_mut().find(|e| e.id == id) {
            e.private = !e.private;
            e.updated = cleis_core::now();
            let e = e.clone();
            if let Err(x) = s.vault.put_event(&e) {
                s.toast = Some(crate::trf!("Not saved: {}", x).into());
            }
        }
        self.publish_mirrors(cx);
    }

    /// Deletes an event or a task (right-click › Delete, the form's Delete).
    pub fn delete_work(
        &mut self,
        event: Option<EventId>,
        task: Option<TaskId>,
        cx: &mut Context<Self>,
    ) {
        // 03/12/2026: in an organization's calendar, only those it concerns (or an admin).
        if let Some(s) = self.session()
            && !may_delete_work(s, event, task)
        {
            s.toast = Some(crate::i18n::tr("Only its author or an admin can delete it").into());
            cx.notify();
            return;
        }
        // A read-only event from outside (D-163): its calendar decides.
        if let (Some(id), Some(s)) = (event, self.session())
            && s.agenda
                .events
                .iter()
                .find(|e| e.id == id)
                .and_then(|e| super::outside::cal_of(s, e))
                .is_some_and(|c| !c.writable())
        {
            s.toast = Some(crate::i18n::tr("Read only").into());
            cx.notify();
            return;
        }
        self.remember(event.into_iter().collect(), task.into_iter().collect());
        let Some(s) = self.session() else { return };
        // Deleted for good (01/12/2026: no trash in the calendar; Ctrl+Z brings it back). An
        // event of an account waits, hidden, until its deletion reaches the account.
        let r = if let Some(id) = event {
            let e = s.agenda.events.iter().find(|x| x.id == id).cloned();
            let pending = e.as_ref().is_some_and(|e| {
                e.outside.as_ref().is_some_and(|r| !r.id.is_empty())
                    && super::outside::cal_of(s, e).is_some_and(|c| c.writable())
            });
            if let Some(e) = &e {
                // Mockup 69e: its copy in an account goes too.
                crate::outlook::event_copy_gone(s, e);
            }
            if let (true, Some(e)) = (pending, e) {
                s.agenda.trash_events.push(e);
            }
            s.agenda.events.retain(|x| x.id != id);
            // Its answers go with it.
            let gone: Vec<MemberId> = s
                .agenda
                .replies
                .iter()
                .filter(|r| r.event == id)
                .map(|r| r.member)
                .collect();
            for m in gone {
                let _ = s.vault.purge_reply(id, m);
            }
            s.agenda.replies.retain(|r| r.event != id);
            if pending {
                s.vault.delete_event(id)
            } else {
                s.vault.purge_event(id)
            }
        } else if let Some(id) = task {
            if let Some(k) = s.agenda.tasks.iter().find(|x| x.id == id).cloned() {
                crate::outlook::task_copy_gone(s, &k);
            }
            s.agenda.tasks.retain(|x| x.id != id);
            if s.agenda.task == Some(id) {
                s.agenda.task = None;
            }
            s.vault.purge_task(id)
        } else {
            return;
        };
        s.toast = Some(match r {
            Ok(_) => tr("Deleted · Ctrl+Z to undo").into(),
            Err(e) => crate::trf!("Not saved: {}", e).into(),
        });
        s.agenda.mirror_dirty = true;
        cx.notify();
    }

    /// Every second (the app's ticker): my published calendar follows my changes.
    pub fn agenda_tick(&mut self, cx: &mut Context<Self>) {
        // Mockup 63: My calendar locked is out of the window: nothing is published nor read from
        // the accounts until it opens (what is published would miss it).
        if self.session().is_some_and(|s| s.part_on("calendar")) {
            return;
        }
        let due = self
            .session()
            .is_some_and(|s| s.agenda.mirror_dirty && !s.agenda.spaces.is_empty());
        if due {
            self.publish_mirrors(cx);
        }
        self.outside_tick(cx);
    }
}

/// Whether I may delete this event or task (03/12/2026, user's request): anything of my own
/// calendar; in an organization's calendar, its author, a member it is assigned to (a task), or
/// an admin. An item without an author (written before authors were kept) stays deletable.
pub fn may_delete_work(
    s: &crate::app::Session,
    event: Option<cleis_core::EventId>,
    task: Option<cleis_core::TaskId>,
) -> bool {
    use cleis_core::work::Person;
    let (space, author, concerned) = if let Some(id) = event {
        match s.agenda.events.iter().find(|e| e.id == id) {
            Some(e) => (e.space, e.author, vec![]),
            None => return true,
        }
    } else if let Some(id) = task {
        match s.agenda.tasks.iter().find(|k| k.id == id) {
            Some(k) => (k.space, k.author, k.assignees.clone()),
            None => return true,
        }
    } else {
        return true;
    };
    let Some(o) = s.org_of(space) else {
        return true;
    };
    let Some(me) = o.me().map(|m| m.id) else {
        return true;
    };
    author.is_none_or(|a| a == me)
        || concerned.contains(&Person::Member(me))
        || o.can(cleis_core::org::Perm::Manage)
}
