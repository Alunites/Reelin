//! Organization screens (mockups 07 Members, 08/18 Security policy, 09/10 Encryption, 11
//! Activity, 13 Sync & backups of the organization) and their dialogs: invitation, new space,
//! new role, re-encryption, verification code asked by the server.

use crate::app::{CleisApp, Session};
use crate::i18n::tr;
use crate::org::{OrgSession, initials};
use crate::theme::*;
use crate::ui::*;
use cleis_core::org::*;
use cleis_core::{MemberId, SpaceId};
use gpui_kit::TestSupportExt;
use gpui_kit::component::input::InputState;
use gpui_kit::prelude::*;
use gpui_kit::{Context, Div, Entity, SharedString, Subscription, Window, deferred, div, px};
use std::collections::BTreeSet;
use std::rc::Rc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OrgMenu {
    Role(MemberId),
    Spaces(MemberId),
    More(MemberId),
    Policy(&'static str),
    Log(&'static str),
    InviteRole,
}

pub struct InviteForm {
    pub email: Entity<InputState>,
    pub name: Entity<InputState>,
    pub role: String,
    pub spaces: BTreeSet<SpaceId>,
    /// Mockup 58a: groups to join, how long the code works (`VALIDITY`).
    pub groups: BTreeSet<cleis_core::GroupId>,
    pub validity: usize,
    pub error: Option<SharedString>,
}

/// How long a code works (mockups 58a, 58d): its label, then `(days, never expires)`.
pub const VALIDITY: [(&str, Option<u32>, bool); 4] = [
    ("1 day", Some(1), false),
    ("7 days", Some(7), false),
    ("30 days", Some(30), false),
    ("No expiry", None, true),
];

/// "Add a device" (mockup 58d, D-193): for whom, how long, and the code once made.
pub struct DeviceForm {
    pub member: MemberId,
    pub validity: usize,
    pub code: Option<String>,
    /// The server e-mailed it to the member.
    pub sent: bool,
    pub busy: bool,
}

/// A group of members (mockup 58f): new (`id` None) or one being changed.
pub struct GroupForm {
    pub id: Option<cleis_core::GroupId>,
    pub name: Entity<InputState>,
    pub search: Entity<InputState>,
    pub members: BTreeSet<MemberId>,
}

pub struct SpaceForm {
    pub name: Entity<InputState>,
    pub mode: SpaceMode,
    pub reserved: bool,
}

pub struct RoleForm {
    pub name: Entity<InputState>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RekeyForm {
    pub space: SpaceId,
    pub to: SpaceMode,
    pub backup_first: bool,
}

/// Join form of Settings › Organization and of the first launch.
#[derive(Default)]
pub struct JoinForm {
    pub address: Option<Entity<InputState>>,
    pub code: Option<Entity<InputState>>,
    pub name: Option<Entity<InputState>>,
    pub email: Option<Entity<InputState>>,
    /// What the code is for, once checked.
    pub info: Option<InviteInfo>,
    pub checking: bool,
    /// The latest look-up asked (03/12/2026): an older answer, slower (an address half typed,
    /// a wrong host), must not replace it.
    pub asked: u64,
    pub error: Option<SharedString>,
    pub busy: bool,
}

#[derive(Default)]
pub struct OrgUi {
    pub subs: Vec<Subscription>,
    /// Security policy › Organization PIN: the new PIN's box (D-79).
    pub menu: Option<OrgMenu>,
    pub invite: Option<InviteForm>,
    /// Code of the invitation just made, shown with a copy button.
    pub invite_code: Option<String>,
    /// Where the server e-mailed the invitation, if it did.
    pub invite_sent: Option<String>,
    /// Mockup 58b: who the code is for, then what it gives (once, validity, spaces, groups).
    pub invite_note: (String, Vec<String>),
    pub device: Option<DeviceForm>,
    pub group: Option<GroupForm>,
    pub new_space: Option<SpaceForm>,
    pub new_role: Option<RoleForm>,
    pub rekey: Option<RekeyForm>,
    /// Encryption page: modes chosen but not applied yet.
    pub changes: Vec<(SpaceId, SpaceMode)>,
    pub search: Option<Entity<InputState>>,
    pub log_search: Option<Entity<InputState>>,
    pub log: Option<LogPage>,
    pub log_busy: bool,
    pub log_member: Option<MemberId>,
    pub log_action: Option<Action>,
    pub log_space: Option<SpaceId>,
    /// Last N days (None: all kept).
    pub log_days: Option<u32>,
    /// Settings › Devices, as last fetched.
    pub devices: Option<Vec<DeviceView>>,
    pub devices_busy: bool,
    /// Settings › Profile boxes.
    pub profile: Option<(Entity<InputState>, Entity<InputState>)>,
    /// Settings › Spaces: renaming one (its name box), deleting one (confirmation).
    pub rename: Option<(SpaceId, Entity<InputState>)>,
    /// Members: a member being renamed by an administrator (09/12/2026).
    pub rename_member: Option<(MemberId, Entity<InputState>)>,
    /// Server page: the address being changed (audit L-6), and its subscription.
    pub address: Option<(Entity<InputState>, Subscription)>,
    /// Space to reserve once its re-encryption to end-to-end is done.
    pub reserve_after: Option<SpaceId>,
    pub delete_space: Option<SpaceId>,
    /// Spaces: the space unfolded, its members' rights shown (mockup 46f).
    pub space_open: Option<SpaceId>,
    /// Server hosted on this computer: running, and the addresses members can reach.
    /// Security policy › Accessing › Password › Set (mockup 42f): typed twice.
    pub access_pw: Option<AccessPwForm>,
    /// Settings › Server › E-mail, SMS, Sign-in (mockup 57, D-187).
    pub sending: Option<super::sending::SendingUi>,
    /// D-181: this organization moved and the app followed: where it is now, and when.
    pub moved_to: Option<(String, i64)>,
    /// Mockup 62 (D-200): the addresses tried, and whether each answered.
    pub reach: std::collections::BTreeMap<String, bool>,
    /// The address box adds one on this computer (Add an address…) rather than changing it.
    pub address_adds: bool,
    /// Mockup 62b: the server's addresses as its admins see them, asked once per page.
    pub addresses: Option<cleis_core::org::ServerAddresses>,
    pub addresses_asked: bool,
    pub address_new: Option<(Entity<InputState>, Subscription)>,
    /// Mockup 62a2: the address whose actions are shown (Try now, Use first, Remove).
    pub addr_menu: Option<String>,
}

/// The organization's password typed twice (mockup 42f, D-98).
pub struct AccessPwForm {
    pub first: Entity<InputState>,
    pub confirm: Entity<InputState>,
    pub error: Option<SharedString>,
    pub busy: bool,
}

impl OrgUi {
    /// Escape: the open menu first, then the open dialog. Returns whether one was open.
    pub fn close_top(&mut self) -> bool {
        if self.addr_menu.take().is_some() {
            return true;
        }
        self.address_adds = false;
        if self.menu.take().is_some()
            || self.address.take().is_some()
            || self.address_new.take().is_some()
        {
            return true;
        }
        if self
            .sending
            .as_mut()
            .and_then(|u| u.dialog.take())
            .is_some()
        {
            return true;
        }
        let open = self.invite.is_some()
            || self.invite_code.is_some()
            || self.device.is_some()
            || self.group.is_some()
            || self.new_space.is_some()
            || self.new_role.is_some()
            || self.rekey.is_some()
            || self.rename.is_some()
            || self.delete_space.is_some()
            || self.access_pw.is_some();
        self.invite = None;
        self.invite_code = None;
        self.device = None;
        self.group = None;
        self.new_space = None;
        self.new_role = None;
        self.rekey = None;
        self.rename = None;
        self.delete_space = None;
        self.access_pw = None;
        open
    }

    pub fn log_query(&self) -> LogQuery {
        LogQuery {
            member: self.log_member,
            action: self.log_action,
            space: self.log_space,
            after: self
                .log_days
                .map(|d| cleis_core::now() - i64::from(d) * 86_400),
            before: None,
            limit: 2000,
        }
    }
}

fn tip(
    text: impl Into<SharedString>,
) -> impl Fn(&mut Window, &mut gpui_kit::App) -> gpui_kit::AnyView + 'static {
    let text: SharedString = text.into();
    move |window, cx| {
        gpui_kit::component::tooltip::Tooltip::new(crate::i18n::tr_dynamic(&text)).build(window, cx)
    }
}

pub type Pick = Rc<dyn Fn(&mut CleisApp, usize, &mut Context<CleisApp>)>;

/// Segmented control whose options call `pick(index)`.
pub fn segment(
    id: &str,
    t: &Tokens,
    options: &[&str],
    selected: usize,
    pick: Pick,
    cx: &mut Context<CleisApp>,
) -> Div {
    seg(id, t, options, selected, pick, cx)
}

fn seg(
    id: &str,
    t: &Tokens,
    options: &[&str],
    selected: usize,
    pick: Pick,
    cx: &mut Context<CleisApp>,
) -> Div {
    let mut d = div()
        .flex()
        .flex_none()
        .p(px(2.))
        .gap(px(2.))
        .bg(t.bg)
        .border_1()
        .border_color(t.line_strong)
        .rounded(RADIUS_MD);
    for (i, o) in options.iter().enumerate() {
        let on = i == selected;
        let pick = pick.clone();
        d = d.child(
            div()
                .id(SharedString::from(format!("{id}-{i}")))
                .h(px(22.))
                .px(px(12.))
                .flex()
                .items_center()
                .rounded(RADIUS_SM)
                .text_size(TEXT_MD)
                .font_weight(W_MEDIUM)
                .cursor_pointer()
                .when(on, |d| d.text_color(t.accent_text))
                .when(!on, |d| d.text_color(t.text_muted))
                .child(crate::i18n::tr_owned(o))
                .on_click(cx.listener(move |this, _, _, cx| pick(this, i, cx)))
                .test_support(),
        );
    }
    // The highlight slides to the option chosen (D-161).
    crate::ui::slide_under(id, t, selected, d)
}

/// A select box opening a menu of `(label, current)`; `pick(index)` on choice.
#[allow(clippy::too_many_arguments)]
pub(crate) fn select(
    id: &'static str,
    t: &Tokens,
    w: f32,
    open: bool,
    menu: OrgMenu,
    options: Vec<(String, bool)>,
    pick: Pick,
    cx: &mut Context<CleisApp>,
) -> Div {
    let label = options
        .iter()
        .find(|o| o.1)
        .map(|o| o.0.clone())
        .unwrap_or_default();
    let mut m = menu_box(t).top(px(30.)).left_0().min_w(px(w));
    for (i, (name, on)) in options.into_iter().enumerate() {
        let pick = pick.clone();
        m = m.child(
            menu_item(format!("{id}-{i}"), t, None, name, false)
                .when(on, |d| d.text_color(t.accent_text))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(o) = org_mut(this) {
                        o.ui.menu = None;
                    }
                    pick(this, i, cx);
                    cx.notify();
                }))
                .test_support(),
        );
    }
    div()
        .relative()
        .child(
            div()
                .id(id)
                .child(
                    value_box(t)
                        .w(px(w))
                        .h(px(26.))
                        .cursor_pointer()
                        .child(
                            div()
                                .flex_1()
                                .overflow_hidden()
                                .text_ellipsis()
                                .whitespace_nowrap()
                                .child(crate::i18n::tr_owned(&label)),
                        )
                        .child(icon("chevron", 14., t.text_muted)),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(o) = org_mut(this) {
                        o.ui.menu = if o.ui.menu == Some(menu) {
                            None
                        } else {
                            Some(menu)
                        };
                    }
                    cx.notify();
                }))
                .test_support(),
        )
        .when(open, |d| d.child(deferred(crate::ui::drop_in(m))))
}

/// The spaces an invitation can give (mockup 58a): the organization's calendar and its
/// "Uncategorized" contacts go to everyone and are not listed. `(id, name, reserved)`.
/// The spaces every member holds, never listed in a member's spaces: the calendar and the
/// contacts' folders (10/12/2026, user's request: everyone has the contacts, as the calendar;
/// the spaces given are the Vault's). A reserved folder stays given by hand.
pub fn everyones(s: &Session, o: &OrgSession, st: &State) -> Vec<SpaceId> {
    let key = o.m.key();
    let mut v: Vec<SpaceId> = [
        super::contacts::unfiled_of(s, &key),
        crate::travail::calendar_of(s, &key),
    ]
    .into_iter()
    .flatten()
    .collect();
    for sv in st.spaces.iter().filter(|x| !x.reserved) {
        if s.spaces
            .iter()
            .any(|x| x.id == sv.id && (x.for_contacts || x.calendar))
            && !v.contains(&sv.id)
        {
            v.push(sv.id);
        }
    }
    v
}

pub fn invite_spaces(s: &Session, o: &OrgSession, st: &State) -> Vec<(SpaceId, String, bool)> {
    let auto = everyones(s, o, st);
    st.spaces
        .iter()
        .filter(|v| !auto.contains(&v.id))
        // The admins' space (mailbox, people's costs) is the admins' only, through the
        // organization key: never offered to someone invited.
        .filter(|v| !o.hidden.contains(&v.id))
        .map(|v| (v.id, o.space_name(v.id), v.reserved))
        .collect()
}

pub fn org_mut(app: &mut CleisApp) -> Option<&mut OrgSession> {
    app.session().and_then(|s| s.org.as_mut())
}

pub(crate) fn head(t: &Tokens, title: &str) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(12.))
        .child(crate::ui::page_heading(title).flex_1())
        .text_color(t.text)
}

fn titled(t: &Tokens, title: &str, info: Option<&'static str>) -> gpui_kit::Stateful<Div> {
    let d = div()
        .id(SharedString::from(format!("st-{title}")))
        .child(section_title(t, title));
    match info {
        Some(i) => d.tooltip(tip(i)),
        None => d,
    }
}

// ---------- Members (07) ----------

/// Columns ▾ (04/12/2026): Export and Last sign-in shown when asked for.
fn member_columns(s: &Session, o: &OrgSession, t: &Tokens, cx: &mut Context<CleisApp>) -> Div {
    let open = o.ui.menu == Some(OrgMenu::Policy("member-cols"));
    let mut menu = menu_box(t).relative().w(px(200.));
    for (key, label) in [("last", "Last sign-in"), ("export", "Export")] {
        let on = s.prefs.member_columns.contains(key);
        menu = menu.child(
            menu_item(
                SharedString::from(format!("member-col-{key}")),
                t,
                None,
                tr(label).to_owned(),
                false,
            )
            .child(div().flex_1())
            .child(crate::ui::tick_box(t, on))
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.update_prefs(
                    move |p| {
                        if !p.member_columns.remove(key) {
                            p.member_columns.insert(key.to_owned());
                        }
                    },
                    cx,
                )
            }))
            .test_support(),
        );
    }
    div()
        .relative()
        .child(
            button("member-cols", t, BtnKind::Default, false)
                .child(icon("columns", 14., t.text_muted))
                .child(tr("Columns"))
                .on_click(cx.listener(|this, _, _, cx| {
                    cx.stop_propagation();
                    if this.just_closed("org:member-cols") {
                        return;
                    }
                    if let Some(o) = org_mut(this) {
                        o.ui.menu = Some(OrgMenu::Policy("member-cols"));
                    }
                    cx.notify();
                }))
                .test_support(),
        )
        .when(open, |d| {
            d.child(crate::ui::popup_below(
                crate::ui::drop_in(menu.id("member-cols-menu").occlude()),
                CONTROL_MD,
            ))
        })
}

pub fn members(s: &Session, t: &Tokens, cx: &mut Context<CleisApp>) -> Div {
    let Some(o) = s.org.as_ref() else {
        return div();
    };
    let Some(st) = o.state.as_ref() else {
        return head(t, "Members").child(chip(t, Tone::Neutral, tr("Not reached yet"), false));
    };
    let q =
        o.ui.search
            .as_ref()
            .map(|i| i.read(cx).value().to_string())
            .unwrap_or_default();
    let ql = cleis_core::text::fold(q.trim());
    let mut page = div().flex().flex_col().gap(px(16.));
    page = page.child(
        head(t, "Members")
            .when_some(o.ui.search.as_ref(), |d, i| {
                d.child(
                    div()
                        .w(px(220.))
                        .child(crate::ui::search_box(i, "member-search", t, cx)),
                )
            })
            .child(member_columns(s, o, t, cx))
            .child(
                button("invite", t, BtnKind::Primary, false)
                    .child(icon("plus", 16., t.primary_ink))
                    .child(tr("Invite"))
                    .on_click(cx.listener(|this, _, window, cx| this.open_invite(window, cx)))
                    .test_support(),
            ),
    );
    let i_admins = o.can(Perm::Admins);
    let per_member = st.policy.code_per_member && !st.policy.code_required;
    let can_rules = o.can(Perm::Rules);
    let show_export = s.prefs.member_columns.contains("export");
    let show_last = s.prefs.member_columns.contains("last");
    let role_name = |id: &str| {
        st.roles
            .iter()
            .find(|r| r.id == id)
            .map(|r| crate::i18n::tr_owned(r.label()))
            .unwrap_or_else(|| id.to_owned())
    };
    let cols = |d: Div| d.flex().items_center().gap(px(12.)).px(px(16.));
    let mut table = div().flex().flex_col().child(
        cols(div())
            .h(px(32.))
            .border_b_1()
            .border_color(t.line)
            .text_size(TEXT_XS)
            .text_color(t.text_muted)
            .font_weight(W_MEDIUM)
            .child(div().w(px(240.)).child(tr("Member")))
            .child(div().w(px(130.)).child(tr("Role")))
            .child(div().flex_1().min_w_0().child(tr("Spaces")))
            .when(per_member, |d| {
                d.child(
                    div()
                        .id("h-require")
                        .w(px(96.))
                        .child(tr("Require 2-step"))
                        .tooltip(tip(tr(
                            "On: this member must set up two-step verification to use the organization",
                        ))),
                )
            })
            .child(div().w(px(96.)).child(tr("2-step")))
            .when(show_export, |d| {
                d.child(
                    div()
                        .id("h-export")
                        .w(px(56.))
                        .child(tr("Export"))
                        .tooltip(tip(tr("Allowed to export the organization's passwords")))
                        .test_support(),
                )
            })
            .when(show_last, |d| d.child(div().w(px(140.)).child(tr("Last sign-in"))))
            .child(div().w(px(28.))),
    );
    for m in st.members.iter().filter(|m| {
        ql.is_empty()
            || cleis_core::text::fold(&m.name).contains(&ql)
            || cleis_core::text::fold(&m.email).contains(&ql)
    }) {
        let id = m.id;
        let me = m.id == st.me.id;
        let admin = is_admin_role(&m.role);
        // Only a Super Admin gives or takes an admin role (D-60).
        let offered: Vec<&Role> = st
            .roles
            .iter()
            .filter(|r| r.offered() && (i_admins || !r.is_admin()))
            .collect();
        let roles: Vec<(String, bool)> = offered
            .iter()
            .map(|r| (crate::i18n::tr_owned(r.label()), r.id == m.role))
            .collect();
        let role_ids: Vec<String> = offered.iter().map(|r| r.id.clone()).collect();
        let role_sel = select(
            leak(format!("role-{id}")),
            t,
            120.,
            o.ui.menu == Some(OrgMenu::Role(id)),
            OrgMenu::Role(id),
            roles,
            Rc::new(move |app, i, cx| {
                app.org_member(
                    MemberChange {
                        member: id,
                        role: role_ids.get(i).cloned(),
                        ..Default::default()
                    },
                    cx,
                )
            }),
            cx,
        );
        // The organization's calendar is everyone's, not a space to give (D-183: it was
        // listed here, nowhere else).
        let auto = everyones(s, o, st);
        let given: Vec<String> = m
            .spaces
            .iter()
            .filter(|x| st.spaces.iter().any(|v| v.id == **x) && !auto.contains(x))
            .map(|x| o.space_name(*x))
            .collect();
        // 03/12/2026 (user's request): one select box, as the role, instead of a block of
        // chips that grew with each space; the menu ticks them.
        let (label, all_names) = if admin {
            (tr("All").to_owned(), String::new())
        } else {
            match given.len() {
                0 => ("—".to_owned(), String::new()),
                1 => (given[0].clone(), String::new()),
                n => (crate::trf!("{} +{}", given[0], n - 1), given.join(", ")),
            }
        };
        // Spaces menu: each space with a check.
        let mut sm = menu_box(t).top(px(30.)).left_0().w(px(220.));
        for sv in st.spaces.iter().filter(|x| !auto.contains(&x.id)) {
            let on = m.spaces.contains(&sv.id);
            let sid = sv.id;
            let current = m.spaces.clone();
            let locked = sv.reserved && !i_admins;
            sm = sm.child(
                menu_item(
                    format!("msp-{id}-{sid}"),
                    t,
                    sv.reserved.then_some("lock"),
                    o.space_name(sid),
                    false,
                )
                .child(div().flex_1())
                .child(crate::ui::tick_box(t, on))
                .when(locked, |d| {
                    d.opacity(0.45)
                        .tooltip(tip(tr("Reserved: its owner changes its members")))
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    if locked {
                        return;
                    }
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
                .test_support(),
            );
        }
        let spaces_open = o.ui.menu == Some(OrgMenu::Spaces(id));
        let spaces_cell = div()
            .relative()
            .flex_1()
            .min_w_0()
            .when(admin, |d| d.text_color(t.text_muted).child(label.clone()))
            .when(!admin, |d| {
                d.child(
                    div()
                        .id(SharedString::from(format!("spaces-{id}")))
                        .cursor_pointer()
                        // No tooltip over the menu while it is open.
                        .when(!spaces_open, |d| {
                            d.tooltip(crate::ui::tip(if all_names.is_empty() {
                                tr("Change the spaces").to_owned()
                            } else {
                                all_names.clone()
                            }))
                        })
                        .child(
                            value_box(t)
                                .w_full()
                                .max_w(px(200.))
                                .h(px(26.))
                                .child(
                                    div()
                                        .flex_1()
                                        .overflow_hidden()
                                        .text_ellipsis()
                                        .whitespace_nowrap()
                                        .child(label),
                                )
                                .child(icon("chevron", 14., t.text_muted)),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(o) = org_mut(this) {
                                o.ui.menu = if o.ui.menu == Some(OrgMenu::Spaces(id)) {
                                    None
                                } else {
                                    Some(OrgMenu::Spaces(id))
                                };
                            }
                            cx.notify();
                        }))
                        .test_support(),
                )
            })
            .when(spaces_open, |d| d.child(deferred(crate::ui::drop_in(sm))));
        // 04/12/2026: On when set up; To set up when required of them; Off otherwise.
        let two_fa = if m.pin_locked {
            // D-79: too many wrong PINs; "Unlock PIN" in the member's menu.
            chip(t, Tone::Danger, tr("PIN locked"), true)
        } else if m.two_fa {
            chip(t, Tone::Ok, tr("On"), true)
        } else if st.policy.code_for_member(id) {
            chip(t, Tone::Warn, tr("To set up"), true)
        } else {
            chip(t, Tone::Neutral, tr("Off"), true)
        };
        let export = switch(SharedString::from(format!("export-{id}")), t, m.export)
            .when(admin, |d| {
                d.opacity(0.5)
                    .tooltip(tip(tr("Administrators can always export")))
            })
            .when(!admin, |d| {
                let on = m.export;
                d.on_click(cx.listener(move |this, _, _, cx| {
                    this.org_member(
                        MemberChange {
                            member: id,
                            export: Some(!on),
                            ..Default::default()
                        },
                        cx,
                    )
                }))
            })
            .test_support();
        let removable = !admin || i_admins;
        let more_menu = member_menu(o, st, m, t, cx).top(px(28.)).right_0();
        let editable = !me && (!admin || i_admins);
        table = table.child(
            cols(div())
                .id(SharedString::from(format!("member-{id}")))
                .min_h(px(52.))
                .py(px(8.))
                .when(!me, |d| {
                    d.on_mouse_down(
                        gpui_kit::MouseButton::Right,
                        super::ctx::on_right(super::ctx::CtxTarget::Member(id), cx),
                    )
                })
                .border_b_1()
                .border_color(t.line)
                .child(
                    div()
                        .w(px(240.))
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .child(super::profile::member(t, m, 28.))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .min_w_0()
                                .child(
                                    div()
                                        .overflow_hidden()
                                        .text_ellipsis()
                                        .child(m.name.clone()),
                                )
                                .child(
                                    div()
                                        .text_size(TEXT_SM)
                                        .text_color(t.text_muted)
                                        .overflow_hidden()
                                        .text_ellipsis()
                                        .child(m.email.clone()),
                                ),
                        ),
                )
                .child(div().w(px(130.)).child(if !editable {
                    div().child(role_name(&m.role)).text_color(t.text_muted)
                } else {
                    role_sel
                }))
                .child(spaces_cell)
                // 04/12/2026: Per member, a column of its own whose switch requires it of
                // this one; the status beside it.
                .when(per_member, |d| {
                    let forced = st.policy.code_for.contains(&id);
                    d.child(
                        div().w(px(96.)).flex().child(
                            switch(SharedString::from(format!("code-for-{id}")), t, forced)
                                .tooltip(tip(tr(
                                    "On: this member must set up two-step verification to use the organization",
                                )))
                                .when(can_rules, |d| {
                                    d.on_click(cx.listener(move |this, _, _, cx| {
                                        this.org_set_policy(
                                            |p| {
                                                if !p.code_for.remove(&id) {
                                                    p.code_for.insert(id);
                                                }
                                            },
                                            cx,
                                        )
                                    }))
                                })
                                .test_support(),
                        ),
                    )
                })
                .child(div().w(px(96.)).flex().child(two_fa))
                .when(show_export, |d| d.child(div().w(px(56.)).child(export)))
                .when(show_last, |d| {
                    d.child(div().w(px(140.)).text_color(t.text_muted).child(
                        m.last_sign_in.map_or("—".into(), |ts| {
                            crate::format::when_short(ts, cleis_core::now())
                        }),
                    ))
                })
                .child(
                    div()
                        .w(px(28.))
                        .relative()
                        .when(!me && removable, |d| {
                            d.child(
                                icon_button(
                                    SharedString::from(format!("more-{id}")),
                                    t,
                                    "more",
                                    true,
                                )
                                .tooltip(tip(tr("More")))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if let Some(o) = org_mut(this) {
                                        o.ui.menu = if o.ui.menu == Some(OrgMenu::More(id)) {
                                            None
                                        } else {
                                            Some(OrgMenu::More(id))
                                        };
                                    }
                                    cx.notify();
                                }))
                                .test_support(),
                            )
                        })
                        .when(o.ui.menu == Some(OrgMenu::More(id)), |d| {
                            d.child(deferred(crate::ui::drop_in(more_menu)))
                        }),
                )
                .test_support(),
        );
    }
    for inv in &st.invites {
        let id = inv.id;
        let days = (inv.expires - cleis_core::now()).div_euclid(86_400).max(0);
        table = table.child(
            cols(div())
                .min_h(px(52.))
                .py(px(8.))
                .text_color(t.text_muted)
                .child(
                    div()
                        .size(px(28.))
                        .rounded_full()
                        .border_1()
                        .border_dashed()
                        .border_color(t.line_strong)
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(icon("mail", 14., t.text_muted)),
                )
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .child(div().text_color(t.text).child(inv.email.clone()))
                        .child(div().text_size(TEXT_SM).child(
                            if inv.expires == cleis_core::org::NO_EXPIRY {
                                crate::trf!(
                                    "Invited {} · no expiry",
                                    crate::format::date(inv.created)
                                )
                            } else {
                                crate::trf!(
                                    "Invited {} · expires in {} day{}",
                                    crate::format::date(inv.created),
                                    days,
                                    if days == 1 { "" } else { "s" }
                                )
                            },
                        )),
                )
                .child(
                    button(
                        SharedString::from(format!("resend-{id}")),
                        t,
                        BtnKind::Ghost,
                        true,
                    )
                    .child(tr("Resend"))
                    .tooltip(tip(tr("New code, valid 7 days")))
                    .on_click(
                        cx.listener(move |this, _, _, cx| this.org_invite_action(id, true, cx)),
                    )
                    .test_support(),
                )
                .child(
                    button(
                        SharedString::from(format!("unvite-{id}")),
                        t,
                        BtnKind::DangerGhost,
                        true,
                    )
                    .child(tr("Revoke"))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.ask_action(crate::app::ConfirmAction::RevokeInvite(id), cx)
                    }))
                    .test_support(),
                ),
        );
    }
    page = page.child(section(t).p_0().overflow_hidden().child(table));

    // Roles matrix.
    let mut matrix = div().flex().flex_col().child(
        div()
            .flex()
            .h(px(32.))
            .items_center()
            .text_size(TEXT_XS)
            .text_color(t.text_muted)
            .font_weight(W_MEDIUM)
            .border_b_1()
            .border_color(t.line)
            .child(div().flex_1())
            .children(st.roles.iter().filter(|r| r.offered()).map(|r| {
                div()
                    .id(SharedString::from(format!("role-head-{}", r.id)))
                    .w(px(110.))
                    .flex()
                    .justify_center()
                    .when(r.id == cleis_core::org::ADMIN, |d| {
                        d.text_color(t.set_text).tooltip(tip(tr("Set by an Admin")))
                    })
                    .child(crate::i18n::tr_owned(r.label()))
            })),
    );
    for p in Perm::ALL {
        let mut line = div()
            .flex()
            .h(px(34.))
            .items_center()
            .border_b_1()
            .border_color(t.line)
            .child(
                div()
                    .id(SharedString::from(format!("perm-label-{p:?}")))
                    .flex_1()
                    .when_some(perm_tip(p), |d, tx| d.tooltip(tip(tx)))
                    .child(tr(p.label())),
            );
        for (ri, r) in st.roles.iter().enumerate().filter(|(_, r)| r.offered()) {
            let on = r.can(p);
            // D-67: the Admin column's delegable rights are set by a Super Admin.
            let delegable = cleis_core::org::DELEGABLE.contains(&p);
            let fixed = !i_admins
                || r.is_super()
                || p == Perm::Admins
                || if r.id == cleis_core::org::ADMIN {
                    !delegable
                } else {
                    delegable
                };
            let roles = st.roles.clone();
            line = line.child(
                div().w(px(110.)).flex().justify_center().child(
                    div()
                        .id(SharedString::from(format!("perm-{}-{p:?}", r.id)))
                        .when(!fixed, |d| d.cursor_pointer())
                        .when(fixed, |d| {
                            d.opacity(0.6).tooltip(tip(if r.is_super() {
                                "An Admin can do everything"
                            } else if r.is_admin() {
                                "Fixed for Admin"
                            } else if delegable || p == Perm::Admins {
                                "Admin only"
                            } else {
                                "An Admin changes the roles"
                            }))
                        })
                        .child(crate::ui::tick_box(t, on))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if fixed {
                                return;
                            }
                            let mut roles = roles.clone();
                            let set = &mut roles[ri].perms;
                            if !set.remove(&p) {
                                set.insert(p);
                            }
                            this.org_set_roles(roles, cx);
                        }))
                        .test_support(),
                ),
            );
        }
        matrix = matrix.child(line);
    }
    // Mockup 58e: the members' groups, kept by admins.
    let page = match super::org_people::groups_section(s, t, cx) {
        Some(g) => page.child(g),
        None => page,
    };
    page.child(
        section(t)
            .child(titled(
                t,
                tr("Roles"),
                Some(tr("What each role can do in the spaces it can access.")),
            ))
            .child(matrix)
            .when(i_admins, |d| {
                d.child(
                    div().child(
                        button("new-role", t, BtnKind::Ghost, true)
                            .child(icon("plus", 14., t.text_muted))
                            .child(tr("New role"))
                            .on_click(
                                cx.listener(|this, _, window, cx| this.open_new_role(window, cx)),
                            )
                            .test_support(),
                    ),
                )
            }),
    )
}

/// Actions on a member (row "⋯" and right-click, mockup 33d); the irreversible ones ask first.
fn ask(
    a: crate::app::ConfirmAction,
    cx: &mut Context<CleisApp>,
) -> impl Fn(&gpui_kit::ClickEvent, &mut Window, &mut gpui_kit::App) + 'static {
    cx.listener(
        move |this: &mut CleisApp, _: &gpui_kit::ClickEvent, _, cx| {
            if let Some(o) = org_mut(this) {
                o.ui.menu = None;
            }
            if let Some(s) = this.session() {
                s.ctx = None;
            }
            this.ask_action(a, cx);
        },
    )
}

pub fn member_menu(
    o: &OrgSession,
    st: &State,
    m: &MemberView,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> Div {
    use crate::app::ConfirmAction as A;
    let id = m.id;
    let me = m.id == st.me.id;
    let admin = is_admin_role(&m.role);
    let i_admins = o.can(Perm::Admins);
    let i_super = st.me.role == SUPER_ADMIN;
    let mut menu = menu_box(t).w(px(240.));
    let reach = !me && (!admin || i_admins);
    // Mockup 58c (D-193): another computer of this member.
    if super::org_people::may_add_device(o, id) {
        menu = menu
            .child(
                menu_item(
                    format!("adddevice-{id}"),
                    t,
                    Some("laptop"),
                    tr("Add a device…"),
                    false,
                )
                .tooltip(tip(tr("Same member, another computer")))
                .on_click(cx.listener(move |this, _, _, cx| this.open_device(id, cx)))
                .test_support(),
            )
            .child(div().h(px(1.)).my(px(4.)).bg(t.line));
    }
    if reach && o.can(Perm::Rules) {
        menu = menu.child(
            menu_item(
                format!("resetstep-{id}"),
                t,
                Some("key"),
                tr("Reset two-step verification"),
                false,
            )
            .tooltip(tip(tr("Set up again at the next sign-in")))
            .on_click(ask(A::ResetStep(id), cx))
            .test_support(),
        );
    }
    // D-79: locked out by wrong PINs.
    if m.pin_locked && o.can(Perm::Rules) {
        menu = menu.child(
            menu_item(
                format!("unlockpin-{id}"),
                t,
                Some("lock"),
                tr("Unlock PIN"),
                false,
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                if let Some(o) = this.session().and_then(|s| s.org.as_mut()) {
                    o.ui.menu = None;
                }
                this.close_ctx(cx);
                this.org_reset_pin(id, cx);
            }))
            .test_support(),
        );
    }
    if reach && o.can(Perm::Manage) {
        menu = menu.child(
            menu_item(
                format!("signout-{id}"),
                t,
                Some("logout"),
                tr("Sign out everywhere"),
                false,
            )
            .on_click(ask(A::SignOutMember(id), cx))
            .test_support(),
        );
    }
    if i_super && m.role != SUPER_ADMIN {
        menu = menu.child(div().h(px(1.)).my(px(4.)).bg(t.line)).child(
            menu_item(
                format!("mksuper-{id}"),
                t,
                Some("shield"),
                tr("Make Admin"),
                false,
            )
            .on_click(ask(A::MakeSuper(id), cx))
            .test_support(),
        );
        // 07/12/2026: one administrator role, so no "Transfer": Make Admin, then one's own
        // role changed if one steps down.
    }
    if reach {
        menu = menu.child(div().h(px(1.)).my(px(4.)).bg(t.line)).child(
            menu_item(
                format!("revoke-{id}"),
                t,
                Some("trash"),
                tr("Remove…"),
                true,
            )
            .on_click(ask(A::RemoveMember(id), cx))
            .test_support(),
        );
    }
    menu
}

fn perm_tip(p: Perm) -> Option<&'static str> {
    Some(match p {
        Perm::Audit => "Read, verify and export the activity log",
        Perm::Backups => {
            "Download the server file: it also holds the server key and the members' authenticator keys"
        }
        Perm::Keys => "Recovery key, rotate the server key",
        Perm::Rules => "Verification, methods, remembered devices, what the log records and keeps",
        _ => return None,
    })
}

/// Element ids must live long enough: the few dynamic ids of selects are kept for the session.
fn leak(s: String) -> &'static str {
    use std::sync::Mutex;
    static IDS: Mutex<Vec<&'static str>> = Mutex::new(vec![]);
    let mut ids = IDS.lock().expect("ids");
    if let Some(found) = ids.iter().find(|x| **x == s) {
        return found;
    }
    let l: &'static str = Box::leak(s.into_boxed_str());
    ids.push(l);
    l
}

// ---------- Security policy (08, 18) ----------

const REMEMBER: [(u32, &str); 4] = [
    (0, "Never"),
    (7, "7 days"),
    (30, "30 days"),
    (90, "90 days"),
];
const OFFLINE: [(u32, &str); 4] = [
    (1, "1 day"),
    (7, "7 days"),
    (14, "14 days"),
    (30, "30 days"),
];
const MIN_LEN: [u32; 6] = [8, 10, 12, 14, 16, 20];
/// Mockup 36g (D-79).
const PIN_AGAIN: [(u32, &str); 5] = [
    (1, "1 hour"),
    (4, "4 hours"),
    (8, "8 hours"),
    (24, "1 day"),
    (168, "7 days"),
];
const PIN_TRIES: [u32; 3] = [3, 5, 10];
const PIN_LENGTHS: [u8; 3] = [4, 6, 8];
/// Mockup 42c (D-98): what the organization asks.
const ACCESS_WITH: [AccessWith; 3] = [AccessWith::Password, AccessWith::Pin, AccessWith::Hello];
/// Mockup 42b: asked again after this long without using Cleis.
const ACCESS_IDLE: [(Option<u32>, &str); 6] = [
    (None, "Never"),
    (Some(5), "5 minutes"),
    (Some(15), "15 minutes"),
    (Some(30), "30 minutes"),
    (Some(60), "1 hour"),
    (Some(240), "4 hours"),
];

/// The name of an access way in the list (Windows Hello is Touch ID on a Mac).
pub fn access_label(w: AccessWith) -> &'static str {
    match w {
        AccessWith::Password => "Password",
        AccessWith::Pin => "PIN",
        AccessWith::Hello => crate::opening::hello_name().unwrap_or("Windows Hello"),
    }
}

const MAX_AGE: [(u32, &str); 4] = [
    (182, "6 months"),
    (365, "1 year"),
    (730, "2 years"),
    (0, "Never"),
];
const KEEP: [(u32, &str); 5] = [
    (30, "30 days"),
    (90, "90 days"),
    (365, "1 year"),
    (730, "2 years"),
    (1825, "5 years"),
];

pub fn policy(s: &Session, t: &Tokens, cx: &mut Context<CleisApp>) -> Div {
    let Some(o) = s.org.as_ref() else {
        return div();
    };
    let Some(st) = o.state.as_ref() else {
        return head(t, "Security policy");
    };
    let p = &st.policy;
    let rules = o.can(Perm::Rules);
    let menu = o.ui.menu;
    let sel = |id: &'static str,
               w: f32,
               options: Vec<(String, bool)>,
               pick: Pick,
               cx: &mut Context<CleisApp>| {
        select(
            id,
            t,
            w,
            menu == Some(OrgMenu::Policy(id)),
            OrgMenu::Policy(id),
            options,
            pick,
            cx,
        )
    };
    let method = |m: Method, cx: &mut Context<CleisApp>| {
        let on = p.methods.contains(&m);
        // Carried out by the server (D-64): `[sms]`, `[[oidc]]` in its configuration (e-mail
        // retired, D-195).
        let ok = m == Method::AuthenticatorApp || st.methods.contains(&m);
        let ico = match m {
            Method::AuthenticatorApp | Method::Sms => "phone",
            _ => "globe",
        };
        div()
            .id(SharedString::from(format!("method-{m:?}")))
            .flex()
            .items_center()
            .gap(px(10.))
            .h(px(32.))
            .when(ok, |d| d.cursor_pointer())
            .when(!ok, |d| {
                d.opacity(0.45).tooltip(tip(match m {
                    Method::Sms => {
                        "Set [sms] (an SMS gateway) in the server's seamline-server.toml"
                    }
                    Method::Google => {
                        "Add a google [[oidc]] provider in the server's seamline-server.toml"
                    }
                    _ => "Add a microsoft [[oidc]] provider in the server's seamline-server.toml",
                }))
            })
            .child(crate::ui::tick_box(t, on && ok))
            .child(icon(ico, 16., t.text_muted))
            .child(tr(m.label()))
            .on_click(cx.listener(move |this, _, _, cx| {
                if ok && m != Method::AuthenticatorApp {
                    this.org_set_policy(
                        |p| {
                            if !p.methods.remove(&m) {
                                p.methods.insert(m);
                            }
                        },
                        cx,
                    );
                }
            }))
            .test_support()
    };
    let opt = |label: &str,
               on: bool,
               id: &'static str,
               flip: fn(&mut Policy),
               cx: &mut Context<CleisApp>| {
        div()
            .id(id)
            .flex()
            .items_center()
            .gap(px(10.))
            .h(px(32.))
            .cursor_pointer()
            .child(crate::ui::tick_box(t, on))
            .child(crate::i18n::tr_owned(label))
            .on_click(cx.listener(move |this, _, _, cx| this.org_set_policy(flip, cx)))
            .test_support()
    };

    let signing = section(t)
        .child(titled(
            t,
            tr("Signing in to the server"),
            Some(tr(
                "Applies to every member; Per member: chosen for each in Members.",
            )),
        ))
        .child(
            row(t, true)
                .child(div().flex_1().min_w_0().child(tr("Two-step verification")))
                .child(seg(
                    "code-req",
                    t,
                    &["Optional", "Required", "Per member"],
                    if p.code_required {
                        1
                    } else if p.code_per_member {
                        2
                    } else {
                        0
                    },
                    Rc::new(|app, i, cx| {
                        app.org_set_policy(
                            |p| {
                                p.code_required = i == 1;
                                p.code_per_member = i == 2;
                            },
                            cx,
                        )
                    }),
                    cx,
                )),
        )
        .child(
            row(t, false)
                .child(div().flex_1().min_w_0().child(tr("Remember device")))
                .child(sel(
                    "remember",
                    160.,
                    REMEMBER
                        .iter()
                        .map(|(d, l)| ((*l).into(), *d == p.remember_days))
                        .collect(),
                    Rc::new(|app, i, cx| {
                        app.org_set_policy(|p| p.remember_days = REMEMBER[i].0, cx)
                    }),
                    cx,
                )),
        );
    // Mockup 67a: the methods allowed, a line of Signing in.
    let signing = signing.child(
        row(t, false)
            .child(div().flex_1().min_w_0().child(tr("Allowed methods")))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(18.))
                    .child(method(Method::AuthenticatorApp, cx))
                    // 03/12/2026: SMS has no card any more; shown only while a server still
                    // has `[sms]` set by hand.
                    .when(st.methods.contains(&Method::Sms), |d| {
                        d.child(method(Method::Sms, cx))
                    })
                    .child(method(Method::Google, cx))
                    .child(method(Method::Microsoft, cx)),
            ),
    );
    // Mockups 42a-42f (D-98): what the organization asks before its spaces show. How each
    // member opens Cleis and their own vault stays theirs.
    let acc = p.access;
    let mut access = section(t)
        .child(titled(
            t,
            &crate::trf!("Locking {}", o.m.name),
            Some(tr(
                "Asked before the organization's spaces show. How each member opens Cleis and their own vault stays their choice.",
            )),
        ))
        .child(
            row(t, true)
                .child(div().flex_1().min_w_0().child(tr("Ask to unlock")))
                .child(
                    switch("pol-access", t, acc.on)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.org_set_policy(|p| p.access.on = !p.access.on, cx)
                        }))
                        .test_support(),
                ),
        );
    if acc.on {
        access = access.child(
            row(t, false)
                .child(div().flex_1().min_w_0().child(tr("Unlock with")))
                .child(sel(
                    "pol-access-with",
                    220.,
                    ACCESS_WITH
                        .iter()
                        .map(|w| (access_label(*w).into(), *w == acc.with))
                        .collect(),
                    Rc::new(|app, i, cx| {
                        app.org_set_policy(|p| p.access.with = ACCESS_WITH[i], cx)
                    }),
                    cx,
                )),
        );
        if acc.with == AccessWith::Pin {
            let len_ix = PIN_LENGTHS
                .iter()
                .position(|l| *l == acc.length)
                .unwrap_or(1);
            access = access.child(
                row(t, false)
                    .child(
                        div()
                            .id("pin-len-l")
                            .flex_1()
                            .child(tr("Length"))
                            .tooltip(tip(tr("Another length asks for a new PIN"))),
                    )
                    .child(seg(
                        "pin-len",
                        t,
                        &["4", "6", "8"],
                        len_ix,
                        Rc::new(|app, i, cx| {
                            app.org_set_policy(|p| p.access.length = PIN_LENGTHS[i], cx)
                        }),
                        cx,
                    )),
            );
        }
        if acc.with != AccessWith::Hello {
            let what = if acc.with == AccessWith::Pin {
                "PIN"
            } else {
                "Password"
            };
            access =
                access.child(
                    row(t, false)
                        .child(
                            div()
                                .id("pin-new-l")
                                .flex_1()
                                .child(tr(what))
                                .tooltip(tip(tr(
                                    "Give it to the members; every device is asked the new one",
                                ))),
                        )
                        .when(!st.pin_set && st.access_secret.is_none(), |d| {
                            d.child(chip(t, Tone::Warn, tr("Not set yet"), true))
                        })
                        .child(
                            button("pin-set", t, BtnKind::Default, false)
                                .child(tr(if st.pin_set || st.access_secret.is_some() {
                                    "Change"
                                } else {
                                    "Set"
                                }))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.open_access_setup(window, cx)
                                }))
                                .test_support(),
                        ),
                );
        }
        // Mockup 67a: all of the organization, or the tabs ticked (as Settings › Account).
        access = access.child(
            row(t, false)
                .child(
                    div()
                        .id("pol-what-l")
                        .flex_1()
                        .child(tr("What locks"))
                        .tooltip(tip(tr(
                            "Tabs: when the organization locks (asked again, inactivity), only the tabs ticked close for it; its other parts stay open. All of the organization: nothing of it shows until it is unlocked.",
                        ))),
                )
                .child(div().flex().child(seg(
                    "pol-what",
                    t,
                    &["All of the organization", "Tabs"],
                    usize::from(acc.tabs),
                    Rc::new(|app, i, cx| app.org_set_policy(|p| p.access.tabs = i == 1, cx)),
                    cx,
                ))),
        );
        if acc.tabs {
            for (key, name, ico, what) in ORG_PARTS {
                let on = acc.parts.has(key);
                access = access.child(
                    row(t, false)
                        .id(SharedString::from(format!("pol-part-{key}")))
                        .pl(px(40.))
                        .cursor_pointer()
                        .child(crate::ui::tick_box(t, on))
                        .child(icon(ico, 14., t.text_muted))
                        .child(div().flex_1().child(tr(name)))
                        // Audit of 09/12 (point 24): what a part holds in its tooltip.
                        .tooltip(tip(tr(what)))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.org_set_policy(move |p| p.access.parts.flip(key), cx)
                        }))
                        .test_support(),
                );
            }
        }
        access = access
            .child(
                row(t, false)
                    .child(
                        div()
                            .id("pin-again-l")
                            .flex_1()
                            .child(tr("Ask again after"))
                            .tooltip(tip(tr("Since it was last given on the device"))),
                    )
                    .child(sel(
                        "pol-pin-again",
                        160.,
                        PIN_AGAIN
                            .iter()
                            .map(|(h, l)| ((*l).into(), *h == acc.again_hours))
                            .collect(),
                        Rc::new(|app, i, cx| {
                            app.org_set_policy(|p| p.access.again_hours = PIN_AGAIN[i].0, cx)
                        }),
                        cx,
                    )),
            )
            .child(
                row(t, false)
                    .child(
                        div()
                            .id("pin-idle-l")
                            .flex_1()
                            .child(tr("After inactivity"))
                            .tooltip(tip(tr("Without using Cleis"))),
                    )
                    .child(sel(
                        "pol-pin-idle",
                        160.,
                        ACCESS_IDLE
                            .iter()
                            .map(|(m, l)| ((*l).into(), *m == acc.idle_mins))
                            .collect(),
                        Rc::new(|app, i, cx| {
                            app.org_set_policy(|p| p.access.idle_mins = ACCESS_IDLE[i].0, cx)
                        }),
                        cx,
                    )),
            );
        if acc.with != AccessWith::Hello {
            access = access.child(
                row(t, false)
                    .child(
                        div()
                            .id("pin-tries-l")
                            .flex_1()
                            .child(tr("Wrong tries before locking"))
                            .tooltip(tip(tr(
                                "The member's access is suspended until an admin resets it",
                            ))),
                    )
                    .child(sel(
                        "pol-pin-tries",
                        160.,
                        PIN_TRIES
                            .iter()
                            .map(|n| (n.to_string(), *n == acc.tries))
                            .collect(),
                        Rc::new(|app, i, cx| {
                            app.org_set_policy(|p| p.access.tries = PIN_TRIES[i], cx)
                        }),
                        cx,
                    )),
            );
        }
    }
    // Mockup 67a: Offline access closes the card.
    let access = access.child(
        row(t, false)
            .child(
                div()
                    .id("offline-l")
                    .flex_1()
                    .child(tr("Offline access"))
                    .tooltip(tip(tr(
                        "How long the organization's spaces stay readable without reaching the server",
                    ))),
            )
            .child(sel(
                "offline",
                160.,
                OFFLINE
                    .iter()
                    .map(|(d, l)| ((*l).into(), *d == p.offline_days))
                    .collect(),
                Rc::new(|app, i, cx| app.org_set_policy(|p| p.offline_days = OFFLINE[i].0, cx)),
                cx,
            )),
    );
    let passwords = section(t)
        .child(titled(
            t,
            tr("Passwords"),
            Some(tr("Flagged in the health report.")),
        ))
        .child(
            row(t, true)
                .child(div().flex_1().min_w_0().child(tr("Flag shorter than")))
                .child(sel(
                    "min-len",
                    160.,
                    MIN_LEN
                        .iter()
                        .map(|n| (crate::trf!("{} characters", n), *n == p.min_length))
                        .collect(),
                    Rc::new(|app, i, cx| app.org_set_policy(|p| p.min_length = MIN_LEN[i], cx)),
                    cx,
                )),
        )
        .child(
            row(t, false)
                .child(div().flex_1().min_w_0().child(tr("Flag older than")))
                .child(sel(
                    "max-age",
                    160.,
                    MAX_AGE
                        .iter()
                        .map(|(d, l)| ((*l).into(), *d == p.max_age_days))
                        .collect(),
                    Rc::new(|app, i, cx| app.org_set_policy(|p| p.max_age_days = MAX_AGE[i].0, cx)),
                    cx,
                )),
        )
        // Mockup 77c: the members may compare the organization's passwords with leaks.
        .child(
            row(t, false)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(tr("Allow the leak check (Have I Been Pwned)")),
                )
                .child(
                    switch("pol-leaks", t, !p.no_leak_check)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.org_set_policy(|p| p.no_leak_check = !p.no_leak_check, cx)
                        }))
                        .test_support(),
                ),
        );
    let integrity = st.integrity.as_ref();
    let log = section(t)
        .child(titled(
            t,
            tr("Activity log"),
            Some(tr("Written by the server, each event signed and linked to the previous one: an edit or a gap is detected.")),
        ))
        .child(
            row(t, true).child(div().flex_1().min_w_0().child(tr("Record activity"))).child(
                switch("record", t, p.record_activity)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.org_set_policy(|p| p.record_activity = !p.record_activity, cx)
                    }))
                    .test_support(),
            ),
        )
        .child(
            row(t, false).child(div().flex_1().min_w_0().child(tr("Detail"))).child(seg(
                "detail",
                t,
                &["Admin actions", "Changes", "Everything"],
                match p.detail {
                    LogDetail::AdminActions => 0,
                    LogDetail::Changes => 1,
                    LogDetail::Everything => 2,
                },
                Rc::new(|app, i, cx| {
                    app.org_set_policy(
                        |p| {
                            p.detail = [LogDetail::AdminActions, LogDetail::Changes, LogDetail::Everything][i]
                        },
                        cx,
                    )
                }),
                cx,
            )),
        )
        .child(
            row(t, false).child(div().flex_1().min_w_0().child(tr("Keep"))).child(sel(
                "keep",
                160.,
                KEEP.iter().map(|(d, l)| ((*l).into(), *d == p.keep_days)).collect(),
                Rc::new(|app, i, cx| app.org_set_policy(|p| p.keep_days = KEEP[i].0, cx)),
                cx,
            )),
        )
        .child(
            row(t, false)
                .child(div().flex_1().min_w_0().child(tr("Integrity")))
                .child(match integrity {
                    Some(i) if i.intact => chip(
                        t,
                        Tone::Ok,
                        crate::trf!("Verified {}", crate::format::when(i.at, cleis_core::now())),
                        false,
                    ),
                    Some(_) => chip(t, Tone::Danger, tr("Altered"), true),
                    None => chip(t, Tone::Neutral, tr("Not verified yet"), false),
                })
                .child(
                    button("verify-log", t, BtnKind::Default, false)
                        .child(tr("Verify now"))
                        .on_click(cx.listener(|this, _, _, cx| this.org_verify_log(cx)))
                        .test_support(),
                ),
        );
    let autofill = section(t)
        .child(titled(
            t,
            tr("Autofill and clipboard"),
            Some(tr("Ways members may fill and copy passwords outside Cleis.")),
        ))
        .child(
            div()
                .flex()
                .gap(px(24.))
                .child(
                    div()
                        .flex_1()
                        .child(opt(
                            "Fill fields in apps",
                            p.fill_fields,
                            "pol-fill",
                            |p| p.fill_fields = !p.fill_fields,
                            cx,
                        ))
                        .child(opt(
                            "Type keys",
                            p.type_keys,
                            "pol-type",
                            |p| p.type_keys = !p.type_keys,
                            cx,
                        )),
                )
                .child(
                    div()
                        .flex_1()
                        .child(opt(
                            "Read browser addresses",
                            p.read_addresses,
                            "pol-addr",
                            |p| p.read_addresses = !p.read_addresses,
                            cx,
                        ))
                        // D-177: the organization's items given to one paste only.
                        .child(
                            div()
                                .id("pol-paste-tip")
                                .tooltip(tip(tr(
                                    "Windows and macOS: a copied item of the organization is given to one paste, then the clipboard is emptied",
                                )))
                                .child(opt(
                                    "Clear the clipboard after a paste",
                                    p.clear_after_paste,
                                    "pol-paste",
                                    |p| p.clear_after_paste = !p.clear_after_paste,
                                    cx,
                                )),
                        ),
                ),
        );
    div()
        .flex()
        .flex_col()
        .gap(px(16.))
        .child(head(t, "Security policy"))
        .child(rules_lock("pol-lock-access", rules, access))
        .child(rules_lock("pol-lock-signing", rules, signing))
        .child(passwords)
        .child(autofill)
        .child(rules_lock("pol-lock-log", rules, log))
}

/// The tabs an organization's lock can close (mockup 67a): key, name, icon, what is in it.
const ORG_PARTS: [(&str, &str, &str, &str); 4] = [
    (
        "vault",
        "Vault",
        "lock",
        "The organization's spaces and items",
    ),
    ("library", "Library", "book", "Its pages, tables and files"),
    ("contacts", "Contacts", "users", "Shared contacts and types"),
    (
        "calendar",
        "Calendar",
        "calendar",
        "Team Planning, groups, people",
    ),
];

/// D-67: sign-in and log rules seen by an Admin without the Rules right: shown, dimmed, not
/// clickable.
fn rules_lock(id: &'static str, rules: bool, d: Div) -> gpui_kit::AnyElement {
    if rules {
        return d.into_any_element();
    }
    div()
        .relative()
        .child(d.opacity(0.55))
        .child(
            div()
                .id(id)
                .absolute()
                .inset_0()
                .occlude()
                .tooltip(tip(tr("Set by an Admin"))),
        )
        .into_any_element()
}

// ---------- Encryption (09, 10) ----------

pub fn encryption(s: &Session, t: &Tokens, cx: &mut Context<CleisApp>) -> Div {
    let Some(o) = s.org.as_ref() else {
        return div();
    };
    let Some(st) = o.state.as_ref() else {
        return head(t, "Encryption");
    };
    let cols = |d: Div| d.flex().items_center().gap(px(12.)).px(px(4.));
    let mut table = div().flex().flex_col().child(
        cols(div())
            .h(px(32.))
            .border_b_1()
            .border_color(t.line)
            .text_size(TEXT_XS)
            .text_color(t.text_muted)
            .font_weight(W_MEDIUM)
            .child(div().flex_1().min_w_0().child(tr("Space")))
            .child(div().w(px(80.)).flex().justify_end().child(tr("Items")))
            .child(div().w(px(80.)).flex().justify_end().child(tr("Members")))
            .child(div().w(px(320.)).child(tr("Mode"))),
    );
    // D-99: only the organization's spaces; the personal vaults are not the organization's.
    for sv in &st.spaces {
        let id = sv.id;
        let pending = o.ui.changes.iter().find(|c| c.0 == id).map(|c| c.1);
        let mode = pending.unwrap_or(sv.mode);
        let holds = s.vault.space_key(id).is_some() && !sv.reserved;
        table = table.child(
            cols(div())
                .h(px(40.))
                .border_b_1()
                .border_color(t.line)
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(icon("folder", 16., t.text_muted))
                        .child(o.space_name(id))
                        .when(sv.needs_rekey, |d| {
                            d.child(
                                div()
                                    .id(SharedString::from(format!("advise-{id}")))
                                    .tooltip(tip(tr("Someone who held its key lost access")))
                                    .child(chip(t, Tone::Warn, tr("Re-encrypt advised"), false)),
                            )
                        }),
                )
                .child(
                    div()
                        .w(px(80.))
                        .flex()
                        .justify_end()
                        .text_color(t.text_muted)
                        .child(sv.items.to_string()),
                )
                .child(
                    div()
                        .w(px(80.))
                        .flex()
                        .justify_end()
                        .text_color(t.text_muted)
                        .child(sv.members.len().to_string()),
                )
                .child(
                    div()
                        .w(px(320.))
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .child(if holds {
                            div().child(seg(
                                &format!("mode-{id}"),
                                t,
                                &["Standard", "End-to-end"],
                                usize::from(mode == SpaceMode::EndToEnd),
                                Rc::new(move |app, i, cx| {
                                    if let Some(o) = org_mut(app) {
                                        let want = if i == 0 {
                                            SpaceMode::Standard
                                        } else {
                                            SpaceMode::EndToEnd
                                        };
                                        let cur = o
                                            .state
                                            .as_ref()
                                            .and_then(|s| s.spaces.iter().find(|x| x.id == id))
                                            .map(|x| x.mode);
                                        o.ui.changes.retain(|c| c.0 != id);
                                        if cur != Some(want) {
                                            o.ui.changes.push((id, want));
                                        }
                                    }
                                    cx.notify();
                                }),
                                cx,
                            ))
                        } else {
                            div().child(
                                div()
                                    .id(SharedString::from(format!("nokey-{id}")))
                                    .tooltip(tip(tr("You are not in this space")))
                                    .child(chip(
                                        t,
                                        Tone::Neutral,
                                        match sv.mode {
                                            SpaceMode::Standard => "Standard",
                                            SpaceMode::EndToEnd => "End-to-end",
                                        },
                                        false,
                                    )),
                            )
                        })
                        .when(pending.is_some(), |d| {
                            d.child(chip(t, Tone::Set, tr("Changed"), false))
                        }),
                ),
        );
    }
    let to_rekey: Option<(SpaceId, SpaceMode)> = o.ui.changes.first().copied().or_else(|| {
        st.spaces
            .iter()
            .find(|sv| sv.needs_rekey && s.vault.space_key(sv.id).is_some())
            .map(|sv| (sv.id, sv.mode))
    });
    let modes = section(t)
        .child(titled(
            t,
            tr("Mode per space"),
            Some(tr("Both modes encrypt on the device. Standard: the organization key keeps a copy of the space key, so an admin can restore access. End-to-end: only the members hold the key; the recovery key is essential.")),
        ))
        .child(table)
        // D-183: the buttons only when a change waits (they stood there for nothing).
        .when(to_rekey.is_some() || !o.ui.changes.is_empty(), |d| d.child(
            div()
                .flex()
                .justify_end()
                .gap(px(8.))
                .when(!o.ui.changes.is_empty(), |d| d.child(
                    button("enc-cancel", t, BtnKind::Default, false)
                        .child(tr("Cancel"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(o) = org_mut(this) {
                                o.ui.changes.clear();
                            }
                            cx.notify();
                        }))
                        .test_support(),
                ))
                .child(
                    button("reencrypt", t, BtnKind::Primary, false)
                        .when(to_rekey.is_none(), |b| b.opacity(0.5))
                        .child(icon("refresh", 16., t.primary_ink))
                        .child(tr("Re-encrypt"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let (Some((space, to)), Some(o)) = (to_rekey, org_mut(this)) {
                                o.ui.rekey = Some(RekeyForm {
                                    space,
                                    to,
                                    backup_first: true,
                                });
                            }
                            cx.notify();
                        }))
                        .test_support(),
                ),
        ));
    let recovery_on = st.org.recovery_public.is_some();
    let recovery = section(t)
        .child(titled(
            t,
            tr("Recovery key"),
            Some(tr("Restores a space when every member holding it lost their password. Kept outside Cleis.")),
        ))
        .child(
            row(t, true).child(div().flex_1().min_w_0().child(tr("Admin recovery"))).child(
                switch("recovery", t, recovery_on)
                    .on_click(cx.listener(move |this, _, _, cx| this.org_recovery(!recovery_on, cx)))
                    .test_support(),
            ),
        )
        .when(recovery_on, |d| {
            d.child(
                row(t, false)
                    .child(div().flex_1().min_w_0().child(tr("Recovery key")))
                    .child(chip(
                        t,
                        Tone::Ok,
                        st.org
                            .recovery_saved
                            .map_or(tr("Saved").into(), |ts| crate::trf!("Saved {}", crate::format::date(ts))),
                        true,
                    ))
                    .child(
                        button("recovery-new", t, BtnKind::Default, false)
                            .child(icon("download", 14., t.text))
                            .child(tr("New key"))
                            .tooltip(tip(tr("Makes a new recovery key; the previous one stops working")))
                            .on_click(cx.listener(|this, _, _, cx| this.org_recovery(true, cx)))
                            .test_support(),
                    )
                    .child(
                        button("recovery-use", t, BtnKind::Default, false)
                            .child(tr("Use"))
                            .tooltip(tip(tr("Gives the waiting members their spaces back")))
                            .on_click(cx.listener(|this, _, _, cx| this.org_use_recovery(cx)))
                            .test_support(),
                    ),
            )
        });
    // D-67: recovery and server keys need the Keys right (Super Admin, or delegated).
    let can_keys = o.can(Perm::Keys);
    div()
        .flex()
        .flex_col()
        .gap(px(16.))
        .child(head(t, "Encryption"))
        .child(modes)
        .when(can_keys, |d| d.child(recovery))
        .when(!can_keys, |d| {
            d.child(
                section(t)
                    .id("keys-locked")
                    .tooltip(tip("An Admin keeps the recovery key"))
                    .child(titled(t, tr("Recovery key"), None))
                    .child(
                        row(t, true)
                            .child(div().flex_1().text_color(t.text_muted).child(tr("Admin")))
                            .child(icon("lock", 14., t.text_muted)),
                    ),
            )
        })
}

// ---------- Server / organization ----------

/// Settings › Server (01/12/2026, from Encryption): the server's certificate and its rotation.
fn server_keys(s: &Session, t: &Tokens, cx: &mut Context<CleisApp>) -> Option<Div> {
    let o = s.org.as_ref()?;
    let st = o.state.as_ref()?;
    if !o.can(Perm::Keys) || o.m.in_folder() {
        return None;
    }
    let fp = seamline_crypto::fingerprint_of_hash(&st.org.cert);
    let fp_copy = fp.clone();
    let keys = section(t)
        .child(titled(t, tr("Server keys"), None))
        .child(
            row(t, true)
                .child(div().flex_1().min_w_0().child(tr("Fingerprint")))
                .child(div().font_family(FONT_MONO).text_color(t.text_muted).child(fp))
                .child(
                    icon_button("copy-fp", t, "copy", false)
                        .tooltip(tip(tr("Copy")))
                        .on_click(cx.listener(move |this, _, _, cx| this.copy(fp_copy.clone(), "Fingerprint", cx))),
                ),
        )
        .child(
            row(t, false)
                .child(div().flex_1().min_w_0().child(tr("Rotate server key")))
                .when(st.org.next_cert.is_some(), |d| {
                    d.child(
                        div()
                            .id("rotation")
                            .tooltip(tip(tr("Used after the server's next restart, 7 days after the announcement")))
                            .child(chip(t, Tone::Set, tr("Announced"), false)),
                    )
                })
                .child(
                    button("rotate", t, BtnKind::Default, false)
                        .child(icon("refresh", 14., t.text))
                        .child(tr("Rotate"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.ask_action(crate::app::ConfirmAction::RotateKey, cx)
                        }))
                        .test_support(),
                ),
        );
    Some(keys)
}

/// Settings › Server: where the organization is reached, how this vault belongs to it.
pub fn server(s: &Session, t: &Tokens, cx: &mut Context<CleisApp>) -> Div {
    let Some(o) = s.org.as_ref() else {
        return join_page(s, t, cx);
    };
    let status: gpui_kit::AnyElement = if o.busy {
        chip(t, Tone::Neutral, tr("Syncing…"), false).into_any_element()
    } else if let Some(e) = &o.error {
        div()
            .id("srv-err")
            .tooltip(tip(crate::i18n::tr_dynamic(e)))
            .child(chip(t, Tone::Warn, tr("Not reached"), true))
            .into_any_element()
    } else if let Some(ts) = o.local.last_ok {
        chip(
            t,
            Tone::Ok,
            crate::trf!("Synced {}", crate::format::when(ts, cleis_core::now())),
            true,
        )
        .into_any_element()
    } else {
        chip(t, Tone::Neutral, tr("Not reached yet"), false).into_any_element()
    };
    let me = o.me();
    let hosted = false;
    div()
        .flex()
        .flex_col()
        .gap(px(16.))
        .child(head(t, "Server"))
        .child(
            section(t)
                .child(titled(t, &o.m.name, None))
                .child(logo_row(o, t, cx))
                .when(!hosted, |d| {
                    d.child(
                        row(t, false)
                            .child(div().flex_1().min_w_0().child(tr("Address")))
                            .child(match &o.ui.address {
                                Some((input, _)) => div()
                                    .w(px(260.))
                                    .child(Input::new(input).id("server-address"))
                                    .into_any_element(),
                                None => div()
                                    .id("server-address-value")
                                    .font_family(FONT_MONO)
                                    .text_color(t.text_muted)
                                    .cursor_pointer()
                                    .tooltip(tip(
                                        "Change it when the server moved (same server, same key)",
                                    ))
                                    .child(o.m.address.clone())
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        if let Some(o) = org_mut(this) {
                                            o.ui.address_adds = false;
                                        }
                                        this.edit_server_address(window, cx)
                                    }))
                                    .test_support()
                                    .into_any_element(),
                            })
                            .child(status)
                            .children(super::addresses::more_chip(o, t, cx)),
                    )
                })
                .child(
                    row(t, false)
                        .child(div().flex_1().min_w_0().child(tr("Certificate")))
                        .child(div().font_family(FONT_MONO).text_color(t.text_muted).child(
                            o.m.pins.first().map_or(String::new(), |p| {
                                data_encoding::HEXLOWER
                                    .decode(p.as_bytes())
                                    .map(|b| seamline_crypto::fingerprint_of_hash(&b))
                                    .unwrap_or_default()
                            }),
                        )),
                )
                .children(super::sending::version_row(
                    o,
                    &super::sending::latest_known(crate::update::latest_seen().as_deref()),
                    t,
                    cx,
                ))
                .when_some(me, |d, m| {
                    d.child(
                        row(t, false)
                            .child(div().flex_1().min_w_0().child(tr("Signed in as")))
                            .child(avatar(t, &initials(&m.name), 22.))
                            // 09/12/2026: no role beside a person.
                            .child(m.name.clone()),
                    )
                })
                .child(
                    row(t, false)
                        .child(div().flex_1())
                        .child(
                            button("org-sync", t, BtnKind::Default, false)
                                .child(icon("sync", 14., t.text))
                                .child(tr("Sync now"))
                                .on_click(cx.listener(|this, _, _, cx| this.org_sync(None, cx)))
                                .test_support(),
                        )
                        .child(
                            button("org-leave", t, BtnKind::DangerGhost, false)
                                .child(tr("Leave"))
                                .tooltip(tip(tr("Forgets the organization's spaces on this vault")))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.ask_action(crate::app::ConfirmAction::LeaveOrg, cx)
                                }))
                                .test_support(),
                        ),
                ),
        )
        .children(super::addresses::card(s, t, cx))
        .children(server_keys(s, t, cx))
        // Mockup 57 (D-187): what the server sends with, set from here.
        .when(super::sending::shown(s), |d| {
            d.children(super::sending::cards(s, t, cx))
        })
}

/// Server › Logo (mockups 42i, 42k, D-98): the logo itself is the button (its hover says so);
/// × takes it away. Admins with the Rules right; the others see it.
fn logo_row(o: &OrgSession, t: &Tokens, cx: &mut Context<CleisApp>) -> Div {
    let rules = o.can(Perm::Rules);
    let logo = o.local.logo.clone();
    let mut r = row(t, true).child(
        div()
            .id("logo-l")
            .flex_1()
            .child(tr("Logo"))
            .tooltip(tip(tr(
                "Shown to the members when the organization asks for authentication. PNG or JPEG, square.",
            ))),
    );
    match (&logo, rules) {
        (None, false) => r = r.child(div().text_color(t.text_muted).child(tr("None"))),
        (None, true) => {
            r = r.child(
                button("logo-add", t, BtnKind::Default, true)
                    .child(icon("plus", 14., t.text))
                    .child(tr("Add"))
                    .on_click(cx.listener(|this, _, _, cx| this.org_pick_logo(cx)))
                    .test_support(),
            )
        }
        (Some(b), _) => {
            r = r.child(
                div()
                    .id("logo-change")
                    .relative()
                    .rounded(px(6.))
                    .child(org_logo(t, Some(b), &o.m.name, 32.))
                    .when(rules, |d| {
                        d.cursor_pointer()
                            .group("logo")
                            .child(
                                div()
                                    .absolute()
                                    .inset_0()
                                    .rounded(px(6.))
                                    .border_1()
                                    .border_color(t.focus)
                                    .bg(t.overlay)
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .invisible()
                                    .group_hover("logo", |d| d.visible())
                                    .child(icon("upload", 14., gpui_kit::white())),
                            )
                            .tooltip(tip(tr("Change")))
                            .on_click(cx.listener(|this, _, _, cx| this.org_pick_logo(cx)))
                    })
                    .test_support(),
            );
            if rules {
                r = r.child(
                    icon_button("logo-remove", t, "x", true)
                        .tooltip(tip(tr("Remove")))
                        .on_click(cx.listener(|this, _, _, cx| this.org_set_logo(None, cx)))
                        .test_support(),
                );
            }
        }
    }
    r
}

/// Settings › Organization without one: the server address and invitation code (as on the first
/// launch, mockup 03).
pub fn join_page(s: &Session, t: &Tokens, cx: &mut Context<CleisApp>) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(16.))
        .child(head(t, "Organization"))
        .child(
            section(t)
                .child(titled(
                    t,
                    tr("Join an organization"),
                    Some(tr("Shared spaces, on top of your personal vault")),
                ))
                .child(join_fields(&s.join, t, cx))
                .child(
                    div().flex().justify_end().child(
                        button("join", t, BtnKind::Default, false)
                            .when(s.join.busy, |b| b.opacity(0.6))
                            .child(if s.join.busy {
                                tr("Joining…")
                            } else {
                                tr("Join")
                            })
                            .on_click(cx.listener(|this, _, _, cx| this.join_from_settings(cx)))
                            .test_support(),
                    ),
                ),
        )
}

/// Address, invitation code, and name/e-mail when the invitation has none.
pub fn join_fields(j: &JoinForm, t: &Tokens, _cx: &mut Context<CleisApp>) -> Div {
    let (Some(address), Some(code)) = (&j.address, &j.code) else {
        return div();
    };
    let chip_el = if j.checking {
        Some(chip(t, Tone::Neutral, tr("Checking…"), false))
    } else {
        j.info
            .as_ref()
            .map(|i| chip(t, Tone::Ok, i.org.clone(), true))
    };
    let need_name = j.info.as_ref().is_some_and(|i| i.name.trim().is_empty());
    div()
        .flex()
        .flex_col()
        .gap(px(8.))
        .child(
            div()
                .id("addr-field")
                .tooltip(tip(
                    "Cleis server (vault.example.lan, 10.8.0.1:8443), reached through your VPN",
                ))
                .child(field(
                    t,
                    "Server address",
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(div().flex_1().child(Input::new(address).id("org-address")))
                        .when_some(chip_el, |d, c| d.child(c)),
                )),
        )
        .child(field(
            t,
            tr("Invitation code"),
            Input::new(code).id("org-code"),
        ))
        .when(need_name, |d| {
            d.when_some(j.name.as_ref(), |d, n| {
                d.child(field(t, tr("Your name"), Input::new(n).id("org-name")))
            })
            .when_some(j.email.as_ref(), |d, e| {
                d.child(field(t, tr("E-mail"), Input::new(e).id("org-email")))
            })
        })
        .when_some(
            j.error.clone().map(|e| crate::i18n::tr_dynamic(&e)),
            |d, e| d.child(div().text_size(TEXT_SM).text_color(t.danger_text).child(e)),
        )
}

// ---------- Organization backups (13, mockup 50f) ----------

/// Settings › the organization's Sync & backups (D-115): its own page, below its others.
pub const SYNC_PAGE: &str = "Organization sync & backups";

// ---------- Activity (11) ----------

pub fn activity(s: &Session, t: &Tokens, cx: &mut Context<CleisApp>) -> Div {
    let Some(o) = s.org.as_ref() else {
        return div();
    };
    let Some(st) = o.state.as_ref() else {
        return div();
    };
    let ui = &o.ui;
    let menu = ui.menu;
    let sel =
        |id: &'static str, options: Vec<(String, bool)>, pick: Pick, cx: &mut Context<CleisApp>| {
            select(
                id,
                t,
                150.,
                menu == Some(OrgMenu::Log(id)),
                OrgMenu::Log(id),
                options,
                pick,
                cx,
            )
        };
    let audited: Vec<&OrgSession> = s.all_orgs().filter(|x| x.can(Perm::Audit)).collect();
    let org_keys: Vec<String> = audited.iter().map(|x| x.m.key()).collect();
    let org_opts: Vec<(String, bool)> = audited
        .iter()
        .map(|x| (x.m.name.clone(), x.m.key() == o.m.key()))
        .collect();
    const ACTIONS: [Action; 9] = [
        Action::SignedIn,
        Action::Viewed,
        Action::Copied,
        Action::Filled,
        Action::Created,
        Action::Edited,
        Action::Deleted,
        Action::Exported,
        Action::Revoked,
    ];
    let spaces: Vec<SpaceId> = st.spaces.iter().map(|x| x.id).collect();
    let mut sopts = vec![(tr("All spaces").to_owned(), ui.log_space.is_none())];
    sopts.extend(
        spaces
            .iter()
            .map(|x| (o.space_name(*x), ui.log_space == Some(*x))),
    );
    const DAYS: [(Option<u32>, &str); 4] = [
        (Some(1), "Today"),
        (Some(7), "Last 7 days"),
        (Some(30), "Last 30 days"),
        (None, "Everything kept"),
    ];
    let dopts = DAYS
        .iter()
        .map(|(d, l)| ((*l).to_owned(), ui.log_days == *d))
        .collect();
    // D-184 (mockup 55d A): Settings' frame. On the left, the kinds of event and the members;
    // in the middle, the period, the search, the space, Verify and Export.
    use super::contacts::{group_head, side_item};
    let mut nav = div()
        .flex()
        .flex_col()
        .gap(px(2.))
        .child(group_head(t, "Events"));
    nav = nav.child(
        side_item(
            "log-act-all",
            t,
            Some("list"),
            tr("All events"),
            None,
            ui.log_action.is_none(),
        )
        .on_click(cx.listener(|this, _, _, cx| {
            if let Some(o) = org_mut(this) {
                o.ui.log_action = None;
            }
            this.org_query_log(cx);
        }))
        .test_support(),
    );
    for (i, a) in ACTIONS.iter().enumerate() {
        let a = *a;
        let ico = match a {
            Action::SignedIn => "user",
            Action::Viewed => "eye",
            Action::Copied => "copy",
            Action::Filled => "fill",
            Action::Created => "plus",
            Action::Edited => "pen",
            Action::Deleted => "trash",
            Action::Exported => "download",
            _ => "x",
        };
        nav = nav.child(
            side_item(
                format!("log-act-{i}"),
                t,
                Some(ico),
                a.label(),
                None,
                ui.log_action == Some(a),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                if let Some(o) = org_mut(this) {
                    o.ui.log_action = Some(a);
                }
                this.org_query_log(cx);
            }))
            .test_support(),
        );
    }
    nav = nav.child(group_head(t, "Members")).child(
        side_item(
            "log-mem-all",
            t,
            Some("users"),
            tr("All members"),
            None,
            ui.log_member.is_none(),
        )
        .on_click(cx.listener(|this, _, _, cx| {
            if let Some(o) = org_mut(this) {
                o.ui.log_member = None;
            }
            this.org_query_log(cx);
        }))
        .test_support(),
    );
    for m in &st.members {
        let id = m.id;
        nav = nav.child(
            side_item(
                format!("log-mem-{id}"),
                t,
                Some("user"),
                m.name.clone(),
                None,
                ui.log_member == Some(id),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                if let Some(o) = org_mut(this) {
                    o.ui.log_member = Some(id);
                }
                this.org_query_log(cx);
            }))
            .test_support(),
        );
    }
    let title = match ui.log_action {
        Some(a) => tr(a.label()).to_owned(),
        None => tr("All events").to_owned(),
    };
    let toolbar = div()
        .flex()
        .flex_col()
        .gap(px(12.))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(
                    div()
                        .flex_1()
                        .text_size(TEXT_XL)
                        .line_height(px(26.))
                        .font_weight(W_STRONG)
                        .child(title),
                )
                .child(sel(
                    "log-days",
                    dopts,
                    Rc::new(|app, i, cx| {
                        if let Some(o) = org_mut(app) {
                            o.ui.log_days = DAYS[i].0;
                        }
                        app.org_query_log(cx);
                    }),
                    cx,
                ))
                .child(
                    button("log-verify", t, BtnKind::Ghost, false)
                        .child(icon("chain", 16., t.text_muted))
                        .child(tr("Verify"))
                        .tooltip(tip(tr("Check every signature and link")))
                        .on_click(cx.listener(|this, _, _, cx| this.org_verify_log(cx)))
                        .test_support(),
                )
                .child(
                    button("log-export", t, BtnKind::Default, false)
                        .child(icon("download", 16., t.text))
                        .child(tr("Export"))
                        .on_click(cx.listener(|this, _, _, cx| this.org_export_log(cx)))
                        .test_support(),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .when_some(ui.log_search.as_ref(), |d, i| {
                    d.child(
                        div()
                            .w(px(280.))
                            .child(crate::ui::search_box(i, "log-search", t, cx)),
                    )
                })
                // Mockup 32d: with several organizations, the organization first.
                .when(org_keys.len() > 1, |d| {
                    d.child(sel(
                        "log-org",
                        org_opts,
                        Rc::new(move |app, i, cx| {
                            if let Some(k) = org_keys.get(i) {
                                app.activate_org(k);
                            }
                            app.org_query_log(cx);
                        }),
                        cx,
                    ))
                })
                .child(sel(
                    "log-space",
                    sopts,
                    Rc::new(move |app, i, cx| {
                        if let Some(o) = org_mut(app) {
                            o.ui.log_space = i.checked_sub(1).and_then(|i| spaces.get(i).copied());
                        }
                        app.org_query_log(cx);
                    }),
                    cx,
                )),
        );
    let q = ui
        .log_search
        .as_ref()
        .map(|i| cleis_core::text::fold(i.read(cx).value().trim()))
        .unwrap_or_default();
    let cols = |d: Div| d.flex().items_center().gap(px(12.)).px(px(16.));
    // Audit of 09/12 (small window): the columns give way down to a minimum each, so Item keeps
    // its room (at 1 100 px it fell to nothing, its title written letter by letter).
    const ITEM_MIN: f32 = 140.;
    let col = |d: Div, basis: f32, min: f32| {
        d.flex_basis(px(basis))
            .flex_shrink(1.)
            .min_w(px(min))
            .overflow_hidden()
            .text_ellipsis()
            .whitespace_nowrap()
    };
    let mut table = div().flex().flex_col().child(
        cols(div())
            .h(px(32.))
            .border_b_1()
            .border_color(t.line)
            .text_size(TEXT_XS)
            .text_color(t.text_muted)
            .font_weight(W_MEDIUM)
            .child(col(div(), 170., 140.).child(tr("Date ↓")))
            .child(col(div(), 170., 100.).child(tr("Member")))
            .child(div().w(px(130.)).flex_none().child(tr("Action")))
            .child(div().flex_1().min_w(px(ITEM_MIN)).child(tr("Item")))
            .child(col(div(), 140., 80.).child(tr("Space")))
            .child(col(div(), 220., 110.).child(tr("Device"))),
    );
    let events = ui
        .log
        .as_ref()
        .map(|p| p.events.as_slice())
        .unwrap_or_default();
    let mut shown = 0;
    for e in events {
        let detail = o.open_detail(e);
        let item = match &detail {
            Some(d) if d.field.is_empty() => d.item.clone(),
            Some(d) => format!("{} · {}", d.item, crate::i18n::tr_owned(&d.field)),
            None if !e.note.is_empty() => e.note.clone(),
            None => "—".into(),
        };
        let who = e.member.map(|m| o.member_name(m)).unwrap_or_default();
        let space = e.space.map_or("—".into(), |x| o.space_name(x));
        if !q.is_empty() {
            let hay = cleis_core::text::fold(&format!(
                "{who} {item} {space} {} {}",
                e.device,
                tr(e.action.label())
            ));
            if !hay.contains(&q) {
                continue;
            }
        }
        shown += 1;
        let tone = match e.action {
            Action::Filled => Tone::Auto,
            Action::Edited
            | Action::MemberChanged
            | Action::RolesChanged
            | Action::PolicyChanged => Tone::Set,
            Action::Created | Action::Joined | Action::SpaceCreated => Tone::Ok,
            Action::Deleted | Action::Erased | Action::Revoked => Tone::Danger,
            Action::Exported | Action::SpaceReencrypted | Action::KeyRotated => Tone::Warn,
            _ => Tone::Neutral,
        };
        // Audit of 09/12 (point 29): a line opens what it is about, when it is still here.
        let target = e
            .item
            .as_deref()
            .and_then(|x| x.split_once('/'))
            .and_then(|(k, id)| {
                let u: uuid::Uuid = id.parse().ok()?;
                match k {
                    "contact" => s
                        .contacts
                        .iter()
                        .any(|x| x.id.0 == u)
                        .then_some(LogTarget::Contact(cleis_core::ContactId(u))),
                    _ => None,
                }
            });
        table = table.child(
            cols(div())
                .id(SharedString::from(format!("log-{}", e.seq)))
                .h(px(34.))
                .border_b_1()
                .border_color(t.line)
                .when_some(target, |d, target| {
                    d.cursor_pointer()
                        .hover(|d| d.bg(t.surface_hover))
                        .tooltip(tip(tr("Open")))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.open_log_target(target, window, cx)
                        }))
                })
                .child(
                    col(div(), 170., 140.)
                        .text_color(t.text_muted)
                        .child(crate::format::when(e.at, cleis_core::now())),
                )
                .child(col(div(), 170., 100.).child(who))
                .child(div().w(px(130.)).flex_none().flex().child(chip(
                    t,
                    tone,
                    tr(e.action.label()),
                    false,
                )))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(ITEM_MIN))
                        .overflow_hidden()
                        .text_ellipsis()
                        .whitespace_nowrap()
                        .child(item),
                )
                .child(col(div(), 140., 80.).text_color(t.text_muted).child(space))
                .child(
                    col(div(), 220., 110.)
                        .text_color(t.text_muted)
                        .child(e.device.clone()),
                ),
        );
    }
    if events.is_empty() {
        table = table.child(
            div()
                .p(px(16.))
                .text_color(t.text_faint)
                .child(if ui.log_busy {
                    "Loading…"
                } else {
                    "No event"
                }),
        );
    }
    let keep = KEEP
        .iter()
        .find(|k| k.0 == st.policy.keep_days)
        .map_or(crate::trf!("{} days", st.policy.keep_days), |k| {
            crate::i18n::tr_owned(k.1)
        });
    let integrity = match &st.integrity {
        Some(i) if i.intact => (
            Tone::Ok,
            crate::trf!(
                "Signed and chained · verified {}",
                crate::format::when(i.at, cleis_core::now())
            ),
        ),
        Some(_) => (Tone::Danger, tr("Log altered").to_owned()),
        None => (
            Tone::Neutral,
            tr("Signed and chained · not verified yet").to_owned(),
        ),
    };
    let status = div()
        .flex()
        .items_center()
        .gap(px(16.))
        .text_size(TEXT_SM)
        .text_color(t.text_muted)
        .child(crate::trf!(
            "{} of {} events",
            shown,
            ui.log.as_ref().map_or(st.events, |p| p.total)
        ))
        .child(div().flex_1())
        .child(
            div()
                .id("chain")
                .flex()
                .items_center()
                .gap(px(6.))
                .text_color(match integrity.0 {
                    Tone::Ok => t.success_text,
                    Tone::Danger => t.danger_text,
                    _ => t.text_muted,
                })
                .tooltip(tip(tr(
                    "Each event is signed by the server and linked to the previous one",
                )))
                .child(icon("chain", 14., t.text_muted))
                .child(integrity.1),
        )
        .child(crate::trf!("Kept {}", keep));
    let body = div()
        .flex()
        .flex_col()
        .gap(px(16.))
        .child(toolbar)
        .child(
            crate::ui::section(t)
                .p_0()
                .overflow_hidden()
                .child(div().id("log-table").child(table)),
        )
        .child(status);
    crate::ui::tool_frame("log-page", s, t, nav, body, cx)
}

// ---------- Dialogs ----------

fn card(t: &Tokens, title: &str) -> Div {
    dialog_box(t).child(
        div()
            .text_size(TEXT_LG)
            .line_height(px(20.))
            .font_weight(W_MEDIUM)
            .child(crate::i18n::tr_owned(title)),
    )
}

/// A dialog whose title carries its ⓘ (D-183: the mark stood alone on a line).
fn card_hint(t: &Tokens, title: &str, mark: impl IntoElement) -> Div {
    dialog_box(t).child(
        div()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(
                div()
                    .text_size(TEXT_LG)
                    .line_height(px(20.))
                    .font_weight(W_MEDIUM)
                    .child(crate::i18n::tr_owned(title)),
            )
            .child(mark),
    )
}

fn actions(
    t: &Tokens,
    ok_id: &'static str,
    ok: &str,
    on_ok: Pick,
    cx: &mut Context<CleisApp>,
) -> Div {
    div()
        .pt(px(8.))
        .flex()
        .justify_end()
        .gap(px(8.))
        .child(
            button("org-cancel", t, BtnKind::Default, false)
                .child(tr("Cancel"))
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Some(o) = org_mut(this) {
                        o.ui.invite = None;
                        o.ui.invite_code = None;
                        o.ui.device = None;
                        o.ui.group = None;
                        o.ui.new_space = None;
                        o.ui.new_role = None;
                        o.ui.rekey = None;
                        o.ui.rename = None;
                        o.ui.rename_member = None;
                        o.ui.delete_space = None;
                    }
                    cx.notify();
                }))
                .test_support(),
        )
        .child(
            button(ok_id, t, BtnKind::Primary, false)
                .child(crate::i18n::tr_owned(ok))
                .on_click(cx.listener(move |this, _, _, cx| on_ok(this, 0, cx)))
                .test_support(),
        )
}

fn overlay(t: &Tokens, body: Div) -> Div {
    scrim(t).child(div().id("org-dialog").occlude().child(body))
}

fn method_short(m: Method) -> &'static str {
    match m {
        Method::AuthenticatorApp => "App",
        Method::Email => "E-mail",
        Method::Sms => "SMS",
        Method::Google => "Google",
        Method::Microsoft => "Microsoft",
    }
}

/// The organization the vault shows (its tab, or its section in the sidebar), if any (D-98: its
/// logo then takes the profile's place at the top right).
pub fn org_in_view(s: &Session) -> Option<&OrgSession> {
    use crate::app::{Filter, Scope, Tab};
    match s.tab {
        Tab::Vault => {
            // One of its folders counts too (27/11/2026).
            if let Filter::Space(sp) = s.filter
                && let Some(o) = s.org_of(sp)
            {
                return Some(o);
            }
            s.all_orgs().find(|o| match (&s.scope, &s.filter) {
                (Scope::Org(k), _) => *k == o.m.key(),
                (_, Filter::Org(h)) => *h == crate::app::org_hash(&o.m.key()),
                _ => false,
            })
        }
        Tab::Contacts => match &s.contacts_ui.filter {
            super::contacts::ContactFilter::Folder(sp) => s.org_of(*sp),
            super::contacts::ContactFilter::Org(k) => s.all_orgs().find(|o| o.m.key() == *k),
            _ => match &s.scope {
                Scope::Org(k) => s.all_orgs().find(|o| o.m.key() == *k),
                _ => None,
            },
        },
        _ => None,
    }
}

/// The organization whose PIN is asked, when the vault shows it (its tab, or its section in the
/// sidebar) (D-79).
pub fn pin_shown(s: &Session) -> Option<&OrgSession> {
    use crate::app::{Filter, Scope, Tab};
    // Mockup 67a: the Library and the Calendar show it when its locked head was clicked.
    // Reelin (maquette « DeverrouillageOnglets ») : sa carte, posée sur un onglet verrouillé,
    // nomme l'organisation dans `org_card`.
    if matches!(s.tab, Tab::Library | Tab::Calendar)
        || s.org_card.is_some() && matches!(s.tab, Tab::Billing | Tab::Contacts)
    {
        let key = s.org_card.as_ref()?;
        return s.all_orgs().find(|o| o.pin.is_some() && o.m.key() == *key);
    }
    // 09/12/2026: an organization that locks some tabs only keeps its Vault open when the Vault
    // is not one of them (its card took the whole Vault).
    s.all_orgs().find(|o| {
        o.pin.is_some()
            && o.locks("vault")
            && match (&s.scope, &s.filter) {
                (Scope::Org(k), _) => *k == o.m.key(),
                (_, Filter::Org(h)) => *h == crate::app::org_hash(&o.m.key()),
                _ => false,
            }
    })
}

/// Mockups 36h, 42g, 42h (D-98): what the organization asks, in the place of its items, under
/// its logo.
pub fn pin_card(o: &OrgSession, t: &Tokens, window: &Window, cx: &mut Context<CleisApp>) -> Div {
    let Some(p) = o.pin.as_ref() else {
        return div();
    };
    let key = o.m.key();
    let busy = p.busy;
    let label = match p.with {
        AccessWith::Pin => Some(tr("Organization PIN")),
        AccessWith::Password => Some(tr("Organization password")),
        AccessWith::Hello => None,
    };
    let mut body = section(t).gap(px(12.)).child(
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(8.))
            .child(
                div()
                    .relative()
                    .child(org_logo(t, o.local.logo.as_deref(), &o.m.name, 48.))
                    .child(
                        div()
                            .absolute()
                            .right(px(-6.))
                            .bottom(px(-6.))
                            .size(px(20.))
                            .rounded_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .bg(t.surface_raised)
                            .border_1()
                            .border_color(t.line_strong)
                            .child(icon("lock", 11., t.text)),
                    ),
            )
            .child(
                div()
                    .pt(px(4.))
                    .text_size(TEXT_XL)
                    .line_height(px(26.))
                    .font_weight(W_STRONG)
                    .child(o.m.name.clone()),
            )
            .when_some(label, |d, l| {
                d.child(
                    div()
                        .id("pin-label")
                        .text_color(t.text_muted)
                        .child(l)
                        .tooltip(tip(if p.with == AccessWith::Pin {
                            crate::trf!("Set by your organization · {} digits", p.len)
                        } else {
                            tr("Set by your organization").into()
                        })),
                )
            }),
    );
    if p.locked {
        body = body.child(
            div()
                .id("pin-locked")
                .text_align(gpui_kit::TextAlign::Center)
                .text_color(t.danger_text)
                .child(tr(
                    "Too many wrong tries. Ask an admin to unlock your access.",
                )),
        );
    } else {
        body = match p.with {
            AccessWith::Pin => body.when_some(p.boxes.as_ref(), |d, b| {
                // The boxes of the organization shown (only one card at a time).
                let get: super::pin::Get = |app| {
                    let s = app.session()?;
                    let key = pin_shown(s)?.m.key();
                    s.all_orgs_mut()
                        .find(|o| o.m.key() == key)?
                        .pin
                        .as_mut()?
                        .boxes
                        .as_mut()
                };
                let done: super::pin::Done = |app, _, cx| {
                    let Some(key) = app.session().and_then(|s| pin_shown(s).map(|o| o.m.key()))
                    else {
                        return;
                    };
                    app.in_org(&key, |app| app.org_pin_submit(cx));
                };
                d.child(super::pin::boxes("org-pin", b, t, window, get, done, cx))
            }),
            AccessWith::Password => body.when_some(p.field.as_ref(), |d, f| {
                d.child(Input::new(f).id("org-password"))
            }),
            AccessWith::Hello => body,
        };
        let ready = match p.with {
            AccessWith::Pin => p.boxes.as_ref().is_some_and(|b| b.full()),
            _ => true,
        };
        let (open_label, ico) = match p.with {
            AccessWith::Hello => (
                match crate::opening::hello_name() {
                    Some("Touch ID") => tr("Open with Touch ID"),
                    Some("Mac password") => tr("Open with the Mac password"),
                    _ if crate::opening::hello_by_password() => {
                        tr("Open with the Windows password")
                    }
                    _ => tr("Open with Windows Hello"),
                },
                Some("fingerprint"),
            ),
            _ => (tr("Open"), None),
        };
        body = body
            .when_some(p.error.clone(), |d, e| {
                d.child(
                    div()
                        .id("pin-error")
                        .text_size(TEXT_SM)
                        .text_color(t.danger_text)
                        .child(crate::i18n::tr_dynamic(&e)),
                )
            })
            .child(
                button("pin-open", t, BtnKind::Primary, false)
                    .h(px(32.))
                    .w_full()
                    .when(busy || !ready, |b| b.opacity(0.6))
                    .when_some(ico, |b, i| b.child(icon(i, 16., t.primary_ink)))
                    .child(open_label)
                    .when(p.with == AccessWith::Hello, |b| {
                        b.tooltip(tip(tr(if crate::opening::hello_by_password() {
                            "Windows Hello is not set up on this computer: your Windows password is asked"
                        } else {
                            crate::opening::hello_tip(crate::opening::hello_available())
                        })))
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let key = key.clone();
                        this.in_org(&key, |app| app.org_pin_submit(cx));
                    }))
                    .test_support(),
            );
    }
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .items_center()
        .justify_center()
        .child(div().w(px(340.)).child(body))
}

/// The dialog open over the main window, if any.
pub fn dialog(s: &Session, t: &Tokens, cx: &mut Context<CleisApp>) -> Option<Div> {
    let o = s.org.as_ref()?;
    let st = o.state.as_ref();
    if let Some(c) = &o.code {
        let title = format!(
            "{} · {}",
            o.m.name,
            tr(if c.setup {
                "set up two-step verification"
            } else {
                "two-step verification"
            })
        );
        let mut body = card(t, &title);
        if c.setup && c.methods.len() > 1 {
            let methods = c.methods.clone();
            let labels: Vec<&str> = methods.iter().map(|m| method_short(*m)).collect();
            let at = methods.iter().position(|m| *m == c.method).unwrap_or(0);
            let pick: Pick = Rc::new(move |this, i, cx| {
                if let Some(m) = methods.get(i) {
                    this.org_setup_pick(*m, cx);
                }
            });
            body = body.child(segment("srv-method", t, &labels, at, pick, cx));
        }
        if c.setup && c.methods.is_empty() {
            body = body.child(div().text_color(t.text_muted).child(tr(
                "The security policy allows no method this server can carry out.",
            )));
        }
        let identity = c.method.is_identity() && !c.asked;
        let to_send = c.setup && !c.asked && c.method == Method::Sms;
        if identity {
            let label = crate::trf!("Continue with {}", method_short(c.method));
            body = body
                .child(div().text_color(t.text_muted).child(if c.setup {
                    crate::trf!("Your {} will confirm each sign-in.", tr(c.method.label()))
                } else {
                    crate::trf!("Sign in with your {}.", tr(c.method.label()))
                }))
                .child(
                    div().flex().justify_center().py(px(4.)).child(
                        button("srv-identity", t, BtnKind::Primary, false)
                            .when(c.busy, |b| b.opacity(0.6))
                            .child(if c.busy {
                                tr("Waiting for the browser…").to_owned()
                            } else {
                                label
                            })
                            .tooltip(tip(tr("Opens the sign-in page in your browser")))
                            .on_click(cx.listener(|this, _, _, cx| this.org_identity(cx)))
                            .test_support(),
                    ),
                );
        } else if to_send {
            if let Some(p) = &c.phone {
                body = body.child(field(t, tr("Phone number"), Input::new(p).id("srv-phone")));
            }
            body = body.child(
                div().flex().justify_end().child(
                    button("srv-send", t, BtnKind::Default, false)
                        .when(c.busy, |b| b.opacity(0.6))
                        .child(tr("Send code"))
                        .on_click(cx.listener(|this, _, _, cx| this.org_setup_send(cx)))
                        .test_support(),
                ),
            );
        }
        if let Some(secret) = &c.secret {
            let uri = cleis_core::totp::Totp::from_base32(secret)
                .map(|mut x| {
                    x.issuer = Some(o.m.name.clone());
                    x.account = o.me().map(|m| m.email.clone());
                    x.to_uri()
                })
                .unwrap_or_default();
            let grouped = secret
                .as_bytes()
                .chunks(4)
                .map(|c| String::from_utf8_lossy(c).into_owned())
                .collect::<Vec<_>>()
                .join(" ");
            let copy = secret.clone();
            body = body
                .child(
                    div()
                        .flex()
                        .justify_center()
                        .child(super::security::qr(t, &uri)),
                )
                .child(
                    value_box(t)
                        .child(
                            div()
                                .flex_1()
                                .font_family(FONT_MONO)
                                .text_size(TEXT_SM)
                                .child(grouped),
                        )
                        // The ⓘ beside the key, not alone on its line (D-183).
                        .child(hint(
                            "hint-srv-scan",
                            t,
                            "Scan with your authenticator app, then type the code.",
                        ))
                        .child(
                            icon_button("copy-srv-key", t, "copy", true)
                                .tooltip(tip(tr("Copy the key")))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.copy(copy.clone(), "Key", cx)
                                })),
                        ),
                );
        }
        let ask = c.asked && !identity && !to_send;
        body = body
            .when_some(c.message.clone().filter(|_| ask), |d, m| {
                d.child(div().text_color(t.text_muted).child(m))
            })
            .when_some(c.input.as_ref().filter(|_| ask), |d, i| {
                d.child(field(t, tr("Code"), Input::new(i).id("srv-code")))
            })
            .when_some(
                c.error.clone().map(|e| crate::i18n::tr_dynamic(&e)),
                |d, e| d.child(div().text_size(TEXT_SM).text_color(t.danger_text).child(e)),
            )
            .child(
                div()
                    .pt(px(8.))
                    .flex()
                    .justify_end()
                    .gap(px(8.))
                    .child(
                        button("srv-code-later", t, BtnKind::Default, false)
                            .child(tr("Later"))
                            .on_click(cx.listener(|this, _, _, cx| this.org_cancel_code(cx)))
                            .test_support(),
                    )
                    .when(ask, |d| {
                        d.child(
                            button("srv-code-ok", t, BtnKind::Primary, false)
                                .when(c.busy, |b| b.opacity(0.6))
                                .child(tr("Continue"))
                                .on_click(cx.listener(|this, _, _, cx| this.org_submit_code(cx)))
                                .test_support(),
                        )
                    }),
            );
        return Some(overlay(t, body));
    }
    // Mockups 58d, 58f.
    if let Some(d) = super::org_people::device_dialog(o, t, cx) {
        return Some(overlay(t, d));
    }
    if let Some(d) = super::sending::dialog(o, t, cx) {
        return Some(overlay(t, d));
    }
    if let Some(d) = super::sending::update_dialog(
        o,
        &super::sending::latest_known(crate::update::latest_seen().as_deref()),
        t,
        cx,
    ) {
        return Some(overlay(t, d));
    }
    if let Some(d) = super::org_people::group_dialog(o, t, cx) {
        return Some(overlay(t, d));
    }
    if let Some(code) = &o.ui.invite_code {
        let copy = code.clone();
        // Mockup 58b: for whom, and what it gives in chips; the e-mail from this computer when
        // the server did not send it.
        let (who, note) = &o.ui.invite_note;
        let title = if who.is_empty() {
            tr("Invitation").to_owned()
        } else {
            crate::trf!("Invitation · {}", who)
        };
        let mut chips = div().flex().flex_wrap().gap(px(6.));
        for n in note {
            chips = chips.child(chip(t, Tone::Neutral, n.clone(), false));
        }
        let mail = o.ui.invite_sent.is_none() && !o.m.in_folder();
        let to =
            o.ui.invite
                .as_ref()
                .map(|f| f.email.read(cx).value().trim().to_string())
                .unwrap_or_default();
        let (subject, text) = super::org_people::code_mail(&o.m.name, &o.m.address, code, false);
        let url = super::org_people::mailto(&to, &subject, &text);
        let body = card(t, &title)
            .child(chips)
            // Audit of 09/12 (point 24): a fact that changes (sent) stays written; how to send
            // it goes in the code's tooltip.
            .when_some(o.ui.invite_sent.clone(), |d, to| {
                d.child(
                    div()
                        .text_color(t.text_muted)
                        .text_size(TEXT_SM)
                        .child(crate::trf!("Sent to {} with the server address.", to)),
                )
            })
            .child(
                value_box(t)
                    .id("invite-code-box")
                    .tooltip(tip(if o.m.in_folder() {
                        // D-78: the folder, shared with the member, takes the place of an address.
                        tr("Send this code, and share the organization's folder with this person.")
                    } else {
                        tr("Send this code with the server address.")
                    }))
                    .child(div().flex_1().font_family(FONT_MONO).child(code.clone()))
                    .child(
                        icon_button("copy-invite", t, "copy", true)
                            .tooltip(tip(tr("Copy")))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.copy(copy.clone(), "Code", cx)
                            }))
                            .test_support(),
                    ),
            )
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(px(8.))
                    .pt(px(8.))
                    .when(mail, |d| {
                        d.child(
                            button("invite-mail", t, BtnKind::Default, false)
                                .child(icon("mail", 14., t.text_muted))
                                .child(tr("Send by e-mail"))
                                .on_click(cx.listener(move |_, _, _, cx| cx.open_url(&url)))
                                .test_support(),
                        )
                    })
                    .child(
                        button("invite-done", t, BtnKind::Primary, false)
                            .child(tr("Done"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some(o) = org_mut(this) {
                                    o.ui.invite_code = None;
                                    o.ui.invite = None;
                                }
                                cx.notify();
                            }))
                            .test_support(),
                    ),
            );
        return Some(overlay(t, body));
    }
    if let (Some(f), Some(st)) = (&o.ui.invite, st) {
        let i_admins = o.can(Perm::Admins);
        let offered: Vec<&Role> = st
            .roles
            .iter()
            .filter(|r| r.offered() && (i_admins || !r.is_admin()))
            .collect();
        let roles: Vec<(String, bool)> = offered
            .iter()
            .map(|r| (crate::i18n::tr_owned(r.label()), r.id == f.role))
            .collect();
        let ids: Vec<String> = offered.iter().map(|r| r.id.clone()).collect();
        // Mockup 58a: the spaces in a list of boxes, the reserved ones locked away by default.
        let offered_spaces = invite_spaces(s, o, st);
        let all_ids: Vec<SpaceId> = offered_spaces.iter().map(|(id, _, _)| *id).collect();
        let mut list = div()
            .flex()
            .flex_col()
            .border_1()
            .border_color(t.line)
            .rounded(RADIUS_MD)
            .max_h(px(190.))
            .overflow_hidden();
        for (n, (id, name, reserved)) in offered_spaces.iter().enumerate() {
            let on = f.spaces.contains(id);
            let id = *id;
            list = list.child(
                div()
                    .id(SharedString::from(format!("inv-sp-{id}")))
                    .h(px(32.))
                    .px(px(10.))
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .cursor_pointer()
                    .when(n > 0, |d| d.border_t_1().border_color(t.line))
                    .hover(|d| d.bg(t.surface_hover))
                    .child(crate::ui::tick_box(t, on))
                    .child(icon(
                        if *reserved { "lock" } else { "folder" },
                        14.,
                        t.text_muted,
                    ))
                    .child(div().flex_1().min_w_0().truncate().child(name.clone()))
                    .when(*reserved, |d| {
                        d.child(
                            div()
                                .text_size(TEXT_XS)
                                .text_color(t.text_faint)
                                .child(tr("Reserved")),
                        )
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(f) = org_mut(this).and_then(|o| o.ui.invite.as_mut())
                            && !f.spaces.remove(&id)
                        {
                            f.spaces.insert(id);
                        }
                        cx.notify();
                    }))
                    .test_support(),
            );
        }
        let link = |id: &'static str, label: &'static str, on: bool, cx: &mut Context<CleisApp>| {
            let ids = all_ids.clone();
            div()
                .id(id)
                .text_size(TEXT_SM)
                .text_color(t.accent_text)
                .cursor_pointer()
                .child(tr(label))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(f) = org_mut(this).and_then(|o| o.ui.invite.as_mut()) {
                        f.spaces = if on {
                            ids.iter().copied().collect()
                        } else {
                            BTreeSet::new()
                        };
                    }
                    cx.notify();
                }))
                .test_support()
        };
        let chosen = f.spaces.iter().filter(|x| all_ids.contains(x)).count();
        let spaces_head = div()
            .flex()
            .items_center()
            .gap(px(10.))
            .child(
                div()
                    .flex_1()
                    .text_size(TEXT_XS)
                    .text_color(t.text_faint)
                    .child(crate::trf!("{} of {}", chosen, all_ids.len())),
            )
            .child(link("inv-sp-all", "All", true, cx))
            .child(link("inv-sp-none", "None", false, cx));
        let groups = super::org_people::invite_groups(s, o, f, t, cx);
        let validity = f.validity;
        let body = card(t, tr("Invite"))
            .child(field(t, tr("E-mail"), Input::new(&f.email).id("inv-email")))
            .child(field(t, tr("Name"), Input::new(&f.name).id("inv-name")))
            .child(field(
                t,
                "Role",
                select(
                    "inv-role",
                    t,
                    200.,
                    o.ui.menu == Some(OrgMenu::InviteRole),
                    OrgMenu::InviteRole,
                    roles,
                    Rc::new(move |app, i, cx| {
                        if let Some(f) = org_mut(app).and_then(|o| o.ui.invite.as_mut()) {
                            f.role = ids[i].clone();
                        }
                        cx.notify();
                    }),
                    cx,
                ),
            ))
            .child(field(
                t,
                tr("Spaces"),
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(spaces_head)
                    .child(list),
            ))
            .when_some(groups, |d, g| d.child(field(t, tr("Groups"), g)))
            .child(field(
                t,
                tr("Code valid"),
                div().flex().child(seg(
                    "inv-valid",
                    t,
                    &VALIDITY.map(|v| v.0),
                    validity,
                    Rc::new(|app, i, cx| {
                        if let Some(f) = org_mut(app).and_then(|o| o.ui.invite.as_mut()) {
                            f.validity = i;
                        }
                        cx.notify();
                    }),
                    cx,
                )),
            ))
            .when_some(
                f.error.clone().map(|e| crate::i18n::tr_dynamic(&e)),
                |d, e| d.child(div().text_size(TEXT_SM).text_color(t.danger_text).child(e)),
            )
            .child(actions(
                t,
                "inv-send",
                "Create code",
                Rc::new(|app, _, cx| app.send_invite(cx)),
                cx,
            ));
        return Some(overlay(t, body));
    }
    if let Some(f) = &o.ui.new_space {
        let i_super = st.is_some_and(|s| s.me.role == SUPER_ADMIN);
        let reserved = f.reserved;
        let body = card(t, tr("New space"))
            .child(field(t, tr("Name"), Input::new(&f.name).id("space-name")))
            .child(field(
                t,
                "Encryption",
                div().when(reserved, |d| d.opacity(0.5)).child(seg(
                    "space-mode",
                    t,
                    &["Standard", "End-to-end"],
                    usize::from(f.mode == SpaceMode::EndToEnd || reserved),
                    Rc::new(|app, i, cx| {
                        if let Some(f) = org_mut(app).and_then(|o| o.ui.new_space.as_mut()) {
                            f.mode = if i == 0 {
                                SpaceMode::Standard
                            } else {
                                SpaceMode::EndToEnd
                            };
                        }
                        cx.notify();
                    }),
                    cx,
                )),
            ))
            .when(i_super, |d| {
                d.child(
                    div()
                        .id("space-reserved")
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .cursor_pointer()
                        .tooltip(tip(
                            "End-to-end; its members are changed by its owner only, other admins do not see it",
                        ))
                        .child(crate::ui::tick_box(t, reserved))
                        .child(tr("Reserved"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(f) = org_mut(this).and_then(|o| o.ui.new_space.as_mut()) {
                                f.reserved = !f.reserved;
                            }
                            cx.notify();
                        }))
                        .test_support(),
                )
            })
            .child(actions(
                t,
                "space-create",
                "Create",
                Rc::new(|app, _, cx| app.create_space_from_dialog(cx)),
                cx,
            ));
        return Some(overlay(t, body));
    }
    if let Some(f) = &o.ui.new_role {
        let body = card_hint(
            t,
            tr("New role"),
            hint(
                "hint-new-role",
                t,
                "Starts with Copy, fill; tick the rest in the table.",
            ),
        )
        .child(field(t, tr("Name"), Input::new(&f.name).id("role-name")))
        .child(actions(
            t,
            "role-create",
            "Create",
            Rc::new(|app, _, cx| app.create_role_from_dialog(cx)),
            cx,
        ));
        return Some(overlay(t, body));
    }
    if let (Some(r), Some(st)) = (&o.ui.rekey, st) {
        let sv = st.spaces.iter().find(|x| x.id == r.space)?;
        let name = o.space_name(r.space);
        let label = |m: SpaceMode| match m {
            SpaceMode::Standard => "Standard",
            SpaceMode::EndToEnd => "End-to-end",
        };
        let names: Vec<String> = sv
            .members
            .iter()
            .map(|m| {
                o.member_name(*m)
                    .split_whitespace()
                    .next()
                    .unwrap_or("")
                    .to_owned()
            })
            .collect();
        let kv = |k: &str, v: Div| {
            div()
                .flex()
                .gap(px(12.))
                .child(
                    div()
                        .w(px(110.))
                        .text_color(t.text_muted)
                        .child(crate::i18n::tr_owned(k)),
                )
                .child(v)
        };
        let backup_first = r.backup_first;
        let body = card(t, &crate::trf!("Re-encrypt “{}”", name))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(chip(t, Tone::Neutral, label(sv.mode), false))
                    .child(icon("arrowR", 14., t.text_muted))
                    .child(chip(t, Tone::Set, label(r.to), false)),
            )
            .child(kv("Items", div().child(sv.items.to_string())))
            .child(kv("Members", div().child(names.join(", "))))
            .child(kv(
                "Recovery key",
                if st.org.recovery_public.is_some() {
                    div().text_color(t.success_text).child(tr("Included"))
                } else {
                    div().text_color(t.text_muted).child(tr("Not set"))
                },
            ))
            .child(
                div()
                    .id("rk-backup")
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .cursor_pointer()
                    .child(crate::ui::tick_box(t, backup_first))
                    .child(tr("Back up first"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(r) = org_mut(this).and_then(|o| o.ui.rekey.as_mut()) {
                            r.backup_first = !r.backup_first;
                        }
                        cx.notify();
                    }))
                    .test_support(),
            )
            .child(actions(
                t,
                "rk-go",
                "Re-encrypt",
                Rc::new(|app, _, cx| app.confirm_rekey(cx)),
                cx,
            ));
        return Some(overlay(t, body));
    }
    if let Some((id, input)) = &o.ui.rename {
        let body = card(t, &crate::trf!("Rename “{}”", o.space_name(*id)))
            .child(field(t, tr("Name"), Input::new(input).id("rename-space")))
            .child(actions(
                t,
                "rename-go",
                "Rename",
                Rc::new(|app, _, cx| app.rename_from_dialog(cx)),
                cx,
            ));
        return Some(overlay(t, body));
    }
    if let Some((id, input)) = &o.ui.rename_member {
        let was = st
            .and_then(|st| st.members.iter().find(|m| m.id == *id))
            .map(|m| m.name.clone())
            .unwrap_or_default();
        let body = card(t, &crate::trf!("Rename “{}”", was))
            .child(field(t, tr("Name"), Input::new(input).id("rename-member")))
            .child(actions(
                t,
                "rename-member-go",
                "Rename",
                Rc::new(|app, _, cx| app.rename_member_from_dialog(cx)),
                cx,
            ));
        return Some(overlay(t, body));
    }
    if let Some(f) = &o.ui.access_pw {
        let body = card(t, &crate::trf!("{} password", o.m.name))
            .child(
                div()
                    .id("access-pw-l")
                    .tooltip(tip(crate::trf!(
                        "At least {} characters",
                        ACCESS_PASSWORD_MIN
                    )))
                    .child(field(
                        t,
                        tr("Password"),
                        Input::new(&f.first).id("access-pw"),
                    )),
            )
            .child(field(
                t,
                tr("Confirm"),
                Input::new(&f.confirm).id("access-pw-confirm"),
            ))
            .when_some(f.error.clone(), |d, e| {
                d.child(
                    div()
                        .text_size(TEXT_SM)
                        .text_color(t.danger_text)
                        .child(crate::i18n::tr_dynamic(&e)),
                )
            })
            .child(
                div()
                    .pt(px(8.))
                    .flex()
                    .justify_end()
                    .gap(px(8.))
                    .child(
                        button("access-pw-cancel", t, BtnKind::Default, false)
                            .child(tr("Cancel"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some(o) = org_mut(this) {
                                    o.ui.access_pw = None;
                                }
                                cx.notify();
                            }))
                            .test_support(),
                    )
                    .child(
                        button("access-pw-save", t, BtnKind::Primary, false)
                            .when(f.busy, |b| b.opacity(0.6))
                            .child(tr("Save"))
                            .on_click(cx.listener(|this, _, _, cx| this.save_access_password(cx)))
                            .test_support(),
                    ),
            );
        return Some(overlay(t, body));
    }
    if let (Some(id), Some(st)) = (o.ui.delete_space, st) {
        let n = st.spaces.iter().find(|x| x.id == id).map_or(0, |x| x.items);
        let body = card(t, &crate::trf!("Delete “{}”?", o.space_name(id)))
            .child(div().text_color(t.text_muted).child(crate::trf!(
                "Its {} item{} are erased for every member.",
                n,
                if n == 1 { "" } else { "s" }
            )))
            .child(
                div()
                    .pt(px(8.))
                    .flex()
                    .justify_end()
                    .gap(px(8.))
                    .child(
                        button("del-space-cancel", t, BtnKind::Default, false)
                            .child(tr("Cancel"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some(o) = org_mut(this) {
                                    o.ui.delete_space = None;
                                }
                                cx.notify();
                            }))
                            .test_support(),
                    )
                    .child(
                        button("del-space-go", t, BtnKind::Danger, false)
                            .child(tr("Delete"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(o) = org_mut(this) {
                                    o.ui.delete_space = None;
                                }
                                this.org_delete_space(id, cx);
                            }))
                            .test_support(),
                    ),
            );
        return Some(overlay(t, body));
    }
    None
}

// ---------- Actions behind the dialogs ----------

/// A join form with its boxes; changes of the address or code look the invitation up.
pub fn join_form(window: &mut Window, cx: &mut Context<CleisApp>) -> (JoinForm, Vec<Subscription>) {
    let make = |ph: &str, window: &mut Window, cx: &mut Context<CleisApp>| {
        let ph = crate::i18n::tr_owned(ph);
        cx.new(|cx| InputState::new(window, cx).placeholder(ph))
    };
    let address = make("vault.example-studio.lan", window, cx);
    let code = make("XXXX-XXXX-…", window, cx);
    let name = make("", window, cx);
    let email = make("", window, cx);
    let subs: Vec<Subscription> = [&address, &code]
        .into_iter()
        .map(|e| {
            cx.subscribe_in(e, window, |this: &mut CleisApp, _, ev, _, cx| {
                if let gpui_kit::component::input::InputEvent::Change = ev {
                    this.check_join_code(cx);
                }
            })
        })
        .collect();
    (
        JoinForm {
            address: Some(address),
            code: Some(code),
            name: Some(name),
            email: Some(email),
            ..Default::default()
        },
        subs,
    )
}

impl CleisApp {
    /// Inputs of the organization screens (they need the window).
    pub fn ensure_org_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // D-79 (mockup 36h): the PIN boxes of each organization that asks it; the shown one
        // takes the keyboard the first time it appears.
        let shown = self.session().and_then(|s| pin_shown(s).map(|o| o.m.key()));
        let Some(s) = self.session() else { return };
        for o in s.all_orgs_mut() {
            let here = shown.as_deref() == Some(o.m.key().as_str());
            let Some(p) = o.pin.as_mut() else { continue };
            if p.locked {
                continue;
            }
            match p.with {
                AccessWith::Pin => {
                    if p.boxes.is_none() {
                        p.boxes = Some(super::pin::PinBoxes::new(usize::from(p.len), cx));
                        p.focused = false;
                    }
                    if here
                        && !p.focused
                        && let Some(b) = p.boxes.as_ref()
                    {
                        window.focus(&b.focus, cx);
                        p.focused = true;
                    }
                }
                // Mockup 42g: one field; Enter opens.
                AccessWith::Password => {
                    if p.field.is_none() {
                        let f = cx.new(|cx| InputState::new(window, cx).masked(true));
                        let key = o.m.key();
                        let sub = cx.subscribe_in(
                            &f,
                            window,
                            move |this, _, ev: &gpui_kit::component::input::InputEvent, _, cx| {
                                if matches!(
                                    ev,
                                    gpui_kit::component::input::InputEvent::PressEnter { .. }
                                ) {
                                    this.in_org(&key, |app| app.org_pin_submit(cx));
                                }
                            },
                        );
                        o.ui.subs.push(sub);
                        p.field = Some(f);
                        p.focused = false;
                    }
                    if here
                        && !p.focused
                        && let Some(f) = p.field.as_ref()
                    {
                        f.update(cx, |i, cx| i.focus(window, cx));
                        p.focused = true;
                    }
                }
                AccessWith::Hello => {}
            }
        }
        let Some(s) = self.session() else { return };
        // D-181: moving the organization chooses its new place with the same boxes.
        let joining = s.org.is_none() || s.settings_page == "Add an organization";
        if joining && s.join.address.is_none() {
            // D-101: you, as your profile says (name, e-mail), when joining or creating.
            let me = super::profile::effective(s);
            let (join, subs) = join_form(window, cx);
            for (field, v) in [
                (join.name.clone(), me.name.clone()),
                (join.email.clone(), me.email.clone()),
            ] {
                if let Some(f) = field.filter(|_| !v.is_empty()) {
                    f.update(cx, |i, cx| i.set_value(v, window, cx));
                }
            }
            if let Some(s) = self.session() {
                s.join = join;
                s.join_subs = subs;
            }
        }
        let Some(s) = self.session() else { return };
        if s.org
            .as_ref()
            .and_then(|o| o.code.as_ref())
            .is_some_and(|c| c.input.is_none())
        {
            let input = cx.new(|cx| InputState::new(window, cx).placeholder("123 456"));
            input.update(cx, |i, cx| i.focus(window, cx));
            let sub = cx.subscribe_in(&input, window, |this: &mut CleisApp, _, ev, _, cx| {
                if let gpui_kit::component::input::InputEvent::PressEnter { .. } = ev {
                    this.org_submit_code(cx);
                }
            });
            if let Some(o) = self.session().and_then(|s| s.org.as_mut()) {
                if let Some(c) = o.code.as_mut() {
                    c.input = Some(input);
                }
                o.ui.subs.push(sub);
            }
        }
        if self
            .session()
            .and_then(|s| s.org.as_ref())
            .and_then(|o| o.code.as_ref())
            .is_some_and(|c| c.setup && c.phone.is_none())
        {
            let phone = cx.new(|cx| InputState::new(window, cx).placeholder("+33 6 99 00 00 12"));
            if let Some(c) = org_mut(self).and_then(|o| o.code.as_mut()) {
                c.phone = Some(phone);
            }
        }
        // Profile boxes, filled with the member's name once the state is known.
        let me = self
            .session()
            .and_then(|s| s.org.as_ref())
            .filter(|o| o.ui.profile.is_none())
            .and_then(|o| o.me().map(|m| (m.name.clone(), m.email.clone())));
        if let Some((name, email)) = me {
            let n = cx.new(|cx| InputState::new(window, cx));
            let e = cx.new(|cx| InputState::new(window, cx));
            n.update(cx, |i, cx| i.set_value(name, window, cx));
            e.update(cx, |i, cx| i.set_value(email, window, cx));
            if let Some(o) = org_mut(self) {
                o.ui.profile = Some((n, e));
            }
        }
        // Devices are fetched when their page is shown.
        let want_devices = self.session().is_some_and(|s| {
            super::settings::on_page(s, "Account")
                && s.org
                    .as_ref()
                    .is_some_and(|o| o.ui.devices.is_none() && !o.ui.devices_busy)
        });
        if want_devices && !self.demo {
            self.org_devices(cx);
        }
        let Some(s) = self.session() else { return };
        if let Some(o) = s.org.as_ref()
            && (o.ui.search.is_none() || o.ui.log_search.is_none())
        {
            let search = cx.new(|cx| InputState::new(window, cx).placeholder(tr("Search")));
            let log_search = cx.new(|cx| InputState::new(window, cx).placeholder(tr("Search")));
            let subs = vec![
                cx.observe(&search, |_, _, cx| cx.notify()),
                cx.observe(&log_search, |_, _, cx| cx.notify()),
            ];
            if let Some(o) = self.session().and_then(|s| s.org.as_mut()) {
                o.ui.search = Some(search);
                o.ui.log_search = Some(log_search);
                o.ui.subs.extend(subs);
            }
        }
    }

    pub(crate) fn join_form_mut(&mut self) -> Option<&mut JoinForm> {
        match &mut self.phase {
            crate::app::Phase::Welcome(w) => Some(&mut w.join),
            crate::app::Phase::Main(s) => Some(&mut s.join),
            _ => None,
        }
    }

    pub fn check_join_code(&mut self, cx: &mut Context<Self>) {
        if self.demo {
            return;
        }
        let Some(j) = self.join_form_mut() else {
            return;
        };
        let (Some(a), Some(c)) = (j.address.clone(), j.code.clone()) else {
            return;
        };
        let address = a.read(cx).value().to_string();
        let code = c.read(cx).value().to_string();
        let Some(j) = self.join_form_mut() else {
            return;
        };
        j.info = None;
        j.error = None;
        if Invitation::parse(&code).is_none() || server_address(&address).is_none() {
            cx.notify();
            return;
        }
        j.checking = true;
        j.asked += 1;
        let asked = j.asked;
        // Typed letter by letter: asked once the typing pauses, and only the last answer kept
        // (an address half typed could take seconds to fail, after the right one answered).
        let latest =
            move |app: &mut CleisApp| app.join_form_mut().is_some_and(|j| j.asked == asked);
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(350))
                .await;
            let still = this.update(cx, |app, _| latest(app)).unwrap_or(false);
            if !still {
                return;
            }
            let r = cx
                .background_spawn(async move { crate::org::lookup(&address, &code) })
                .await;
            this.update(cx, |app, cx| {
                if !latest(app) {
                    return;
                }
                if let Some(j) = app.join_form_mut() {
                    j.checking = false;
                    match r {
                        Ok(i) => j.info = Some(i),
                        Err(e) => j.error = Some(e.into()),
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    pub fn join_from_settings(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        if s.join.busy {
            return;
        }
        let read = |e: &Option<Entity<InputState>>, cx: &Context<Self>| {
            e.as_ref()
                .map(|i| i.read(cx).value().to_string())
                .unwrap_or_default()
        };
        let (address, code, name, email) = (
            read(&s.join.address, cx),
            read(&s.join.code, cx),
            read(&s.join.name, cx),
            read(&s.join.email, cx),
        );
        let need_name = s
            .join
            .info
            .as_ref()
            .is_some_and(|i| i.name.trim().is_empty());
        if need_name && name.trim().is_empty() {
            s.join.error = Some(tr("Enter your name").into());
            cx.notify();
            return;
        }
        // D-184: no organization without an e-mail (codes, invitations).
        if need_name && !email.contains('@') {
            s.join.error = Some(tr("Enter your e-mail address").into());
            cx.notify();
            return;
        }
        s.join.busy = true;
        s.join.error = None;
        self.org_join(address, code, name, email, cx);
        cx.notify();
    }

    pub fn open_invite(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let email = cx.new(|cx| InputState::new(window, cx).placeholder(tr("name@example.com")));
        let name = cx.new(|cx| InputState::new(window, cx));
        email.update(cx, |i, cx| i.focus(window, cx));
        if let Some(o) = org_mut(self) {
            o.ui.invite = Some(InviteForm {
                email,
                name,
                role: "member".into(),
                spaces: BTreeSet::new(),
                groups: BTreeSet::new(),
                validity: 1,
                error: None,
            });
        }
        // Mockup 58a: every space that is not reserved, by default.
        if let Some(s) = self.session()
            && let Some(o) = s.org.as_ref()
            && let Some(st) = o.state.as_ref()
        {
            // Lot 70: never the Billing space (its members are added one by one).
            let bill = crate::billing::known_space(s);
            let all: BTreeSet<SpaceId> = invite_spaces(s, o, st)
                .into_iter()
                .filter(|(id, _, reserved)| !reserved && Some(*id) != bill)
                .map(|(id, _, _)| id)
                .collect();
            if let Some(f) = s.org.as_mut().and_then(|o| o.ui.invite.as_mut()) {
                f.spaces = all;
            }
        }
        cx.notify();
    }

    fn send_invite(&mut self, cx: &mut Context<Self>) {
        let Some(o) = org_mut(self) else { return };
        let Some(f) = o.ui.invite.as_mut() else {
            return;
        };
        let email = f.email.read(cx).value().trim().to_string();
        if !email.contains('@') {
            f.error = Some(tr("Enter an e-mail address").into());
            cx.notify();
            return;
        }
        let (_, days, forever) = VALIDITY[f.validity.min(VALIDITY.len() - 1)];
        let req = NewInvite {
            name: f.name.read(cx).value().trim().to_string(),
            email,
            role: f.role.clone(),
            spaces: f.spaces.iter().copied().collect(),
            address: o.m.address.clone(),
            secret: None,
            days,
            forever,
            groups: f.groups.iter().copied().collect(),
        };
        // Mockup 58b: what the code gives, shown beside it.
        let mut note = vec![tr("Once").to_owned(), tr(VALIDITY[f.validity].0).to_owned()];
        if !req.spaces.is_empty() {
            note.push(crate::i18n::plural(
                req.spaces.len(),
                "{} space",
                "{} spaces",
            ));
        }
        if let Some(s) = self.session() {
            note.extend(
                s.travail
                    .groups
                    .iter()
                    .filter(|g| req.groups.contains(&g.id))
                    .map(|g| g.name.clone()),
            );
        }
        let who = if req.name.is_empty() {
            req.email.clone()
        } else {
            req.name.clone()
        };
        if let Some(o) = org_mut(self) {
            o.ui.invite_note = (who, note);
        }
        self.org_invite(req, cx);
    }

    pub fn open_new_space(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = cx.new(|cx| InputState::new(window, cx).placeholder(tr("Design")));
        name.update(cx, |i, cx| i.focus(window, cx));
        if let Some(o) = org_mut(self) {
            o.ui.new_space = Some(SpaceForm {
                name,
                // 01/12/2026: end-to-end by default.
                mode: SpaceMode::EndToEnd,
                reserved: false,
            });
        }
        cx.notify();
    }

    fn create_space_from_dialog(&mut self, cx: &mut Context<Self>) {
        let Some(o) = org_mut(self) else { return };
        let Some(f) = o.ui.new_space.take() else {
            return;
        };
        let name = f.name.read(cx).value().trim().to_string();
        if name.is_empty() {
            o.ui.new_space = Some(f);
            return;
        }
        self.org_new_space(name, f.mode, f.reserved, cx);
    }

    pub fn open_new_role(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = cx.new(|cx| InputState::new(window, cx).placeholder(tr("Contractor")));
        name.update(cx, |i, cx| i.focus(window, cx));
        if let Some(o) = org_mut(self) {
            o.ui.new_role = Some(RoleForm { name });
        }
        cx.notify();
    }

    fn create_role_from_dialog(&mut self, cx: &mut Context<Self>) {
        let Some(o) = org_mut(self) else { return };
        let Some(f) = o.ui.new_role.take() else {
            return;
        };
        let name = f.name.read(cx).value().trim().to_string();
        let Some(st) = o.state.as_ref() else { return };
        if name.is_empty()
            || st
                .roles
                .iter()
                .any(|r| cleis_core::text::fold(&r.name) == cleis_core::text::fold(&name))
        {
            o.ui.new_role = Some(f);
            return;
        }
        let mut roles = st.roles.clone();
        roles.push(Role {
            id: uuid::Uuid::now_v7().to_string(),
            name,
            perms: [Perm::Fill].into_iter().collect(),
        });
        self.org_set_roles(roles, cx);
    }

    fn confirm_rekey(&mut self, cx: &mut Context<Self>) {
        let Some(o) = org_mut(self) else { return };
        let Some(r) = o.ui.rekey.clone() else { return };
        o.ui.changes.retain(|c| c.0 != r.space);
        self.org_rekey(r.space, r.to, cx);
    }
}

// ---------- Profile, Devices, Spaces (mockups 26–28, D-60) ----------

pub fn profile(s: &Session, t: &Tokens, cx: &mut Context<CleisApp>) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(16.))
        .child(head(t, "Profile"))
        .children({
            // D-249: Identity beside the account key.
            let mut v = profile_sections(s, t, cx);
            if v.len() == 2 {
                let b = v.pop().unwrap_or_else(div);
                let a = v.pop().unwrap_or_else(div);
                v.push(crate::ui::two(a, b));
            }
            v
        })
}

/// What the organization knows of you (was Settings › Profile): in Settings › Account since
/// 27/11/2026 (mockup 39b), one place for the account.
/// Settings › the organization › Profile (01/12/2026, out of Account): how the others see you,
/// your account key and its two-step verification.
pub fn profile_page(s: &Session, t: &Tokens, cx: &mut Context<CleisApp>) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(16.))
        .child(head(t, "Profile"))
        .children({
            // D-249: Identity beside the account key.
            let mut v = profile_sections(s, t, cx);
            if v.len() == 2 {
                let b = v.pop().unwrap_or_else(div);
                let a = v.pop().unwrap_or_else(div);
                v.push(crate::ui::two(a, b));
            }
            v
        })
}

pub fn profile_sections(s: &Session, t: &Tokens, cx: &mut Context<CleisApp>) -> Vec<Div> {
    let Some(o) = s.org.as_ref() else {
        return vec![];
    };
    let Some(me) = o.me() else {
        return vec![];
    };
    // 09/12/2026: no role beside a person; the e-mail the others see.
    let role = me.email.clone();
    let fp = seamline_crypto::fingerprint(&me.verify_key);
    let fp_copy = fp.clone();
    let mut identity = section(t)
        .child(titled(
            t,
            tr("Identity"),
            Some(tr("Shown to the other members.")),
        ))
        .child(
            row(t, true)
                .child(super::profile::member(t, me, 40.))
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .child(me.name.clone())
                        .child(
                            div()
                                .text_size(TEXT_SM)
                                .text_color(t.text_muted)
                                .child(role),
                        ),
                ),
        );
    if let Some((n, e)) = &o.ui.profile {
        identity = identity
            .child(
                div()
                    .flex()
                    .gap(px(16.))
                    .child(div().flex_1().child(field(
                        t,
                        tr("Name"),
                        Input::new(n).id("profile-name"),
                    )))
                    .child(div().flex_1().child(field(
                        t,
                        "E-mail",
                        Input::new(e).id("profile-email"),
                    ))),
            )
            .child(
                div().flex().justify_end().child(
                    button("profile-save", t, BtnKind::Primary, false)
                        .child(tr("Save"))
                        .on_click(cx.listener(|this, _, _, cx| this.save_profile(cx)))
                        .test_support(),
                ),
            );
    }
    vec![
        identity,
        section(t)
                .child(titled(
                    t,
                    tr("Account key"),
                    Some(tr("Signs you in to the server; never leaves your vault.")),
                ))
                .child(
                    row(t, true)
                        .child(div().flex_1().min_w_0().child(tr("Fingerprint")))
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_color(t.text_muted)
                                .child(fp),
                        )
                        .child(
                            icon_button("copy-account-fp", t, "copy", false)
                                .tooltip(tip(tr("Copy")))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.copy(fp_copy.clone(), "Fingerprint", cx)
                                })),
                        ),
                )
                .child(
                    row(t, false)
                        .child(
                            div()
                                .id("second-step")
                                .flex_1()
                                .tooltip(tip(tr("Asked by the server at sign-in; two-factor authentication above is this computer's own")))
                                .child(tr("Two-step verification")),
                        )
                        .child(
                            div().text_color(t.text_muted).child(
                                me.factor
                                    .map_or(tr("None").to_owned(), |m| tr(m.label()).to_owned()),
                            ),
                        )
                        .child(
                            button("second-step-set", t, BtnKind::Default, false)
                                .child(tr(if me.factor.is_some() {
                                    "Change"
                                } else {
                                    "Set up"
                                }))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    if this.demo {
                                        this.toast(tr("Not in the demo"), cx);
                                    } else {
                                        this.org_setup_prompt(cx);
                                    }
                                }))
                                .test_support(),
                        ),
                ),
    ]
}

/// Settings › Devices, under the vault's computers (D-176): where this member is signed in to
/// the organization's server. None for a shared folder (no server, no sessions).
pub fn devices_section(s: &Session, t: &Tokens, cx: &mut Context<CleisApp>) -> Option<Div> {
    let o = s.org.as_ref()?;
    if o.m.in_folder() {
        return None;
    }
    // D-183: the columns of the vault's table above (margins, widths).
    use super::devices::{DEV_ACTION, DEV_ACTIVE, DEV_SECOND};
    let cols = |d: Div| d.flex().items_center().gap(px(12.)).px(px(20.));
    let mut table = div().flex().flex_col().child(
        cols(div())
            .h(px(32.))
            .border_b_1()
            .border_color(t.line)
            .text_size(TEXT_XS)
            .text_color(t.text_muted)
            .font_weight(W_MEDIUM)
            .child(div().flex_1().min_w_0().child(tr("Device")))
            .child(
                div()
                    .w(px(DEV_SECOND))
                    .truncate()
                    .child(tr("Two-step verification")),
            )
            .child(div().w(px(DEV_ACTIVE)).child(tr("Last active")))
            .child(div().w(px(DEV_ACTION))),
    );
    match &o.ui.devices {
        None => {
            table = table.child(
                div()
                    .p(px(16.))
                    .text_color(t.text_faint)
                    .child(tr("Loading…")),
            );
        }
        Some(list) => {
            for (i, d) in list.iter().enumerate() {
                let name = d.device.clone();
                let code = if d.current {
                    chip(t, Tone::Ok, tr("This device"), true)
                } else if let Some(until) = d.remembered_until {
                    div()
                        .child(chip(t, Tone::Neutral, tr("Remembered"), false))
                        .id(SharedString::from(format!("dev-rem-{i}")))
                        .tooltip(tip(crate::trf!(
                            "Code not asked until {}",
                            crate::format::date(until)
                        )))
                        .into_any_element()
                        .into_div()
                } else {
                    chip(t, Tone::Neutral, tr("Asked"), false)
                };
                table = table.child(
                    cols(div())
                        .h(px(44.))
                        .border_b_1()
                        .border_color(t.line)
                        .child(
                            div()
                                .flex_1()
                                .flex()
                                .items_center()
                                .gap(px(8.))
                                .child(icon("laptop", 16., t.text_muted))
                                .child(d.device.clone()),
                        )
                        .child(div().w(px(DEV_SECOND)).flex().child(code))
                        .child(div().w(px(DEV_ACTIVE)).text_color(t.text_muted).child(
                            if d.current {
                                tr("Now").to_owned()
                            } else if d.last_active == 0 {
                                "—".to_owned()
                            } else {
                                crate::format::when_short(d.last_active, cleis_core::now())
                            },
                        ))
                        .child(div().w(px(DEV_ACTION)).flex().justify_end().when(
                            !d.current,
                            |x| {
                                x.child(
                                    button(
                                        SharedString::from(format!("signout-{i}")),
                                        t,
                                        BtnKind::Ghost,
                                        true,
                                    )
                                    .child(tr("Sign out"))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.org_sign_out(name.clone(), cx)
                                    }))
                                    .test_support(),
                                )
                            },
                        )),
                );
            }
        }
    }
    Some(
        section(t)
            .p_0()
            .gap_0()
            .overflow_hidden()
            .child(
                div()
                    .px(px(20.))
                    .pt(px(16.))
                    .pb(px(8.))
                    .flex()
                    .items_center()
                    .child(div().flex_1().child(titled(
                        t,
                        &crate::trf!("Signed in to {}", o.m.name),
                        Some(tr(
                            "The computers holding a session on the organization's server",
                        )),
                    )))
                    // D-193: a code for another computer of mine (from the role Member up).
                    .when_some(
                        o.me()
                            .map(|m| m.id)
                            .filter(|me| super::org_people::may_add_device(o, *me)),
                        |d, me| {
                            d.child(
                                button("add-my-device", t, BtnKind::Default, true)
                                    .child(icon("laptop", 14., t.text_muted))
                                    .child(tr("Add a device…"))
                                    .on_click(
                                        cx.listener(move |this, _, _, cx| this.open_device(me, cx)),
                                    )
                                    .test_support(),
                            )
                        },
                    ),
            )
            .child(table),
    )
}

trait IntoDiv {
    fn into_div(self) -> Div;
}
impl IntoDiv for gpui_kit::AnyElement {
    fn into_div(self) -> Div {
        div().child(self)
    }
}

/// What a box of the rights does when clicked.
type RightAct = Box<dyn Fn(&mut CleisApp, &mut Context<CleisApp>)>;

/// Mockup 46f: a space unfolded, each member and what each may do in it. The role set on the
/// server is the ceiling: a space takes a right away, never gives one (a box the role does not
/// allow is greyed, its tip says why). Administrators: everything, greyed.
fn space_members(
    o: &OrgSession,
    st: &State,
    sv: &SpaceView,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> impl IntoElement {
    let space = sv.id;
    let manage = o.can(Perm::Manage);
    let i_super = st.me.role == SUPER_ADMIN;
    // D-207: a reserved space is changed by its owner, or by any Super Admin once it has none.
    let locked = sv.reserved && !(i_super && sv.owner.is_none_or(|o| o == st.me.id));
    let standard = sv.mode == SpaceMode::Standard;
    let grid = |d: Div| d.flex().items_center().gap(px(12.)).pl(px(56.)).pr(px(16.));
    let col = |w: f32| div().w(px(w)).flex().justify_center();
    let mut panel = div()
        .id(SharedString::from(format!("space-members-{space}")))
        .flex()
        .flex_col()
        .pb(px(8.))
        .border_b_1()
        .border_color(t.line)
        .child(
            grid(div())
                .h(px(28.))
                .text_size(TEXT_XS)
                .text_color(t.text_muted)
                .font_weight(W_MEDIUM)
                .child(div().w(px(28.)))
                .child(div().flex_1().min_w_0().child(tr("Member")))
                .child(col(96.).child(tr("Access")))
                .child(
                    col(96.)
                        .id("h-edit")
                        .child(tr("Edit"))
                        .tooltip(tip(tr("Add, change, move to the trash"))),
                )
                .child(
                    col(128.)
                        .id("h-show")
                        .child(tr("Show passwords"))
                        .tooltip(tip(tr("Without: copy and fill only"))),
                ),
        );
    for m in st.members.iter().filter(|m| !m.revoked) {
        let mid = m.id;
        let admin = is_admin_role(&m.role);
        let role = st.roles.iter().find(|r| r.id == m.role);
        let role_name = role.map(|r| r.label().to_owned()).unwrap_or_default();
        // Administrators open every Standard space through the organization key; an
        // end-to-end space only once its key was given to them.
        let has = (admin && standard) || m.spaces.contains(&space);
        let owner = sv.owner == Some(mid);
        // The hierarchy holds: only a Super Admin changes a Super Admin.
        let above = m.role == SUPER_ADMIN && !i_super;
        let limit = m.limits.get(&space).copied().unwrap_or_default();
        let current = m.spaces.clone();
        // One box: its state, whether it can be clicked, and why not.
        let cell = |key: &str,
                    w: f32,
                    on: bool,
                    why: Option<String>,
                    act: Option<RightAct>,
                    cx: &mut Context<CleisApp>| {
            let off = act.is_none();
            col(w).child(
                div()
                    .id(SharedString::from(format!("sm-{key}-{space}-{mid}")))
                    .when(!off, |d| d.cursor_pointer())
                    .child(crate::ui::tick_box(t, on).when(off, |d| d.opacity(0.4)))
                    .when_some(why, |d, w| d.tooltip(tip(w)))
                    .when_some(act, |d, f| {
                        d.on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            f(this, cx)
                        }))
                    })
                    .test_support(),
            )
        };
        let editable = manage && !(admin && standard) && !locked && !above;
        let why_locked = || {
            if admin && standard {
                Some(tr("Administrators see every Standard space").to_owned())
            } else if locked {
                Some(tr("Reserved: its owner changes its members").to_owned())
            } else if above {
                Some(tr("Only an Admin changes an Admin").to_owned())
            } else {
                None
            }
        };
        let access = cell(
            "access",
            96.,
            has,
            why_locked(),
            editable.then(|| -> RightAct {
                let current = current.clone();
                Box::new(move |app, cx| {
                    let mut next = current.clone();
                    if has {
                        next.retain(|x| *x != space);
                    } else {
                        next.push(space);
                    }
                    app.org_member(
                        MemberChange {
                            member: mid,
                            spaces: Some(next),
                            ..Default::default()
                        },
                        cx,
                    );
                })
            }),
            cx,
        );
        // Edit and Show passwords: within the role, with access.
        let right = |key: &str,
                     w: f32,
                     p: Perm,
                     on_now: bool,
                     flip: fn(&mut SpaceLimit),
                     cx: &mut Context<CleisApp>| {
            let allowed = role.is_some_and(|r| r.can(p));
            let (on, why) = if admin {
                (
                    has,
                    why_locked().or_else(|| Some(tr("Administrators have every right").to_owned())),
                )
            } else if !allowed {
                (
                    false,
                    Some(crate::trf!("Not allowed by the role {}", role_name)),
                )
            } else if !has {
                (false, Some(tr("No access").to_owned()))
            } else {
                (on_now, why_locked())
            };
            let act = (editable && !admin && allowed && has).then(|| -> RightAct {
                Box::new(move |app, cx| {
                    let mut l = limit;
                    flip(&mut l);
                    app.org_member(
                        MemberChange {
                            member: mid,
                            limits: Some([(space, l)].into_iter().collect()),
                            ..Default::default()
                        },
                        cx,
                    );
                })
            });
            cell(key, w, on, why, act, cx)
        };
        let edit = right(
            "edit",
            96.,
            Perm::Edit,
            !limit.no_edit,
            |l| l.no_edit = !l.no_edit,
            cx,
        );
        let show = right(
            "show",
            128.,
            Perm::See,
            !limit.no_show,
            |l| l.no_show = !l.no_show,
            cx,
        );
        panel = panel.child(
            grid(div())
                .h(px(40.))
                .child(super::profile::member(t, m, 28.))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(
                            div()
                                .min_w_0()
                                .overflow_hidden()
                                .text_ellipsis()
                                .child(m.name.clone()),
                        )
                        .when(owner, |d| {
                            d.child(
                                div()
                                    .id(SharedString::from(format!("sm-owner-{space}")))
                                    .flex_none()
                                    .px(px(6.))
                                    .py(px(1.))
                                    .rounded(px(4.))
                                    .bg(t.accent_soft)
                                    .text_color(t.accent_text)
                                    .text_size(TEXT_XS)
                                    .font_weight(W_MEDIUM)
                                    .child(tr("Owner"))
                                    .tooltip(tip(tr(
                                        "Made or reserved this space; changes its members",
                                    )))
                                    .test_support(),
                            )
                        }),
                )
                .child(access)
                .child(edit)
                .child(show),
        );
    }
    panel.test_support()
}

pub fn spaces(s: &Session, t: &Tokens, cx: &mut Context<CleisApp>) -> Div {
    let Some(o) = s.org.as_ref() else {
        return div();
    };
    let Some(st) = o.state.as_ref() else {
        return head(t, "Spaces");
    };
    let cols = |d: Div| d.flex().items_center().gap(px(12.)).px(px(16.));
    let mut table = div().flex().flex_col().child(
        cols(div())
            .h(px(32.))
            .border_b_1()
            .border_color(t.line)
            .text_size(TEXT_XS)
            .text_color(t.text_muted)
            .font_weight(W_MEDIUM)
            .child(div().flex_1().min_w_0().child(tr("Space")))
            .child(div().w(px(80.)).flex().justify_end().child(tr("Items")))
            .child(div().w(px(200.)).child(tr("Members")))
            .child(div().w(px(140.)).child(tr("Encryption")))
            .child(
                div()
                    .id("h-reserved")
                    .w(px(80.))
                    .child(tr("Reserved"))
                    .tooltip(tip(
                        "Members changed by its owner only; other admins do not see it",
                    )),
            )
            .child(div().w(px(64.))),
    );
    let i_super = st.me.role == SUPER_ADMIN;
    for sv in st.spaces.iter().filter(|sv| !o.hidden.contains(&sv.id)) {
        let id = sv.id;
        let reserved = sv.reserved;
        let holds = s.vault.space_key(id).is_some() && (!reserved || i_super);
        let mut faces = div().flex().items_center();
        for (k, m) in sv.members.iter().take(5).enumerate() {
            faces = faces.child(
                div()
                    .when(k > 0, |d| d.ml(px(-4.)))
                    .rounded_full()
                    .border_2()
                    .border_color(t.surface)
                    .child(match st.members.iter().find(|x| x.id == *m) {
                        Some(x) => super::profile::member(t, x, 22.),
                        None => avatar(t, &initials(&o.member_name(*m)), 22.),
                    }),
            );
        }
        faces = faces.child(
            div()
                .ml(px(8.))
                .text_color(t.text_muted)
                .child(sv.members.len().to_string()),
        );
        let open = o.ui.space_open == Some(id);
        let hover = t.surface_hover;
        table = table.child(
            cols(div())
                .id(SharedString::from(format!("space-row-{id}")))
                .h(px(44.))
                .border_b_1()
                .border_color(t.line)
                .cursor_pointer()
                .when(open, |d| d.bg(hover))
                .hover(move |d| d.bg(hover))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(o) = org_mut(this) {
                        o.ui.space_open = if o.ui.space_open == Some(id) {
                            None
                        } else {
                            Some(id)
                        };
                    }
                    cx.notify();
                }))
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(
                            gpui_kit::svg()
                                .path("icons/chevron.svg")
                                .size(px(14.))
                                .flex_none()
                                .text_color(t.text_muted)
                                .with_transformation(gpui_kit::Transformation::rotate(
                                    gpui_kit::radians(if open {
                                        0.
                                    } else {
                                        -std::f32::consts::FRAC_PI_2
                                    }),
                                )),
                        )
                        .child(icon("folder", 16., t.text_muted))
                        .child(o.space_name(id)),
                )
                .child(
                    div()
                        .w(px(80.))
                        .flex()
                        .justify_end()
                        .text_color(t.text_muted)
                        .child(sv.items.to_string()),
                )
                .child(div().w(px(200.)).child(faces))
                .child(div().w(px(140.)).flex().child(match sv.mode {
                    SpaceMode::Standard => chip(t, Tone::Neutral, tr("Standard"), false),
                    SpaceMode::EndToEnd => chip(t, Tone::Ok, tr("End-to-end"), false),
                }))
                .child(div().w(px(80.)).flex().child(if i_super {
                    div()
                        .id(SharedString::from(format!("reserve-{id}")))
                        .cursor_pointer()
                        .child(crate::ui::tick_box(t, sv.reserved))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.org_reserve(id, !reserved, cx)
                        }))
                        .test_support()
                        .into_any_element()
                } else if sv.reserved {
                    icon("lock", 14., t.text_muted).into_any_element()
                } else {
                    div().into_any_element()
                }))
                .child(
                    div()
                        .w(px(64.))
                        .flex()
                        .justify_end()
                        .child(
                            icon_button(
                                SharedString::from(format!("rename-{id}")),
                                t,
                                "text",
                                true,
                            )
                            .when(!holds, |d| d.opacity(0.4))
                            .tooltip(tip(if holds {
                                "Rename"
                            } else {
                                "Only a member of the space renames it"
                            }))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                cx.stop_propagation();
                                if holds {
                                    this.open_rename(id, window, cx);
                                }
                            }))
                            .test_support(),
                        )
                        .child(
                            icon_button(
                                SharedString::from(format!("delspace-{id}")),
                                t,
                                "trash",
                                true,
                            )
                            .tooltip(tip(tr("Delete")))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                if let Some(o) = org_mut(this) {
                                    o.ui.delete_space = Some(id);
                                }
                                cx.notify();
                            }))
                            .test_support(),
                        ),
                )
                .test_support(),
        );
        if open {
            table = table.child(space_members(o, st, sv, t, cx));
        }
    }
    div()
        .flex()
        .flex_col()
        .gap(px(16.))
        .child(
            head(t, "Spaces").child(
                button("spaces-new", t, BtnKind::Primary, false)
                    .child(icon("plus", 16., t.primary_ink))
                    .child(tr("New space"))
                    .on_click(cx.listener(|this, _, window, cx| this.open_new_space(window, cx)))
                    .test_support(),
            ),
        )
        .child(section(t).p_0().overflow_hidden().child(table))
}

impl CleisApp {
    /// Audit L-6: the server's address changes (new IP, new name); its pinned key does not, so
    /// another server at that address is refused.
    pub fn edit_server_address(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(o) = org_mut(self) else { return };
        // Mockup 62a2: Add an address… starts empty.
        let current = if o.ui.address_adds {
            String::new()
        } else {
            o.m.address.clone()
        };
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(tr("host:port, e.g. vault.example-studio.lan:8443"))
        });
        input.update(cx, |i, cx| {
            i.set_value(current, window, cx);
            i.focus(window, cx);
        });
        let sub = cx.subscribe_in(
            &input,
            window,
            |this, input, ev: &gpui_kit::component::input::InputEvent, _, cx| {
                if let gpui_kit::component::input::InputEvent::PressEnter { .. } = ev {
                    let value = input.read(cx).value().trim().to_string();
                    this.set_server_address(&value, cx);
                }
            },
        );
        if let Some(o) = org_mut(self) {
            o.ui.address = Some((input, sub));
        }
        cx.notify();
    }

    pub fn set_server_address(&mut self, value: &str, cx: &mut Context<Self>) {
        let ok = value
            .rsplit_once(':')
            .is_some_and(|(h, p)| !h.is_empty() && !h.contains('/') && p.parse::<u16>().is_ok());
        if !ok {
            self.toast(tr("host:port, e.g. vault.example-studio.lan:8443"), cx);
            return;
        }
        let Some(s) = self.session() else { return };
        if let Some(o) = s.org.as_mut()
            && std::mem::take(&mut o.ui.address_adds)
        {
            // Mockup 62a2: Add an address…: kept on this computer, tried after the others.
            o.ui.address = None;
            if o.m.address != value && !o.m.mine.iter().any(|a| a == value) {
                o.m.mine.push(value.to_owned());
                crate::org::save_memberships(s);
            }
            cx.notify();
            return;
        }
        if let Some(o) = s.org.as_mut() {
            o.ui.address = None;
            if o.m.address != value {
                o.m.address = value.to_owned();
                o.token = None;
                o.error = None;
                o.again = true;
                crate::org::save_memberships(s);
            }
        }
        cx.notify();
    }

    pub fn open_rename(&mut self, id: SpaceId, window: &mut Window, cx: &mut Context<Self>) {
        let Some(o) = org_mut(self) else { return };
        let name = o.space_name(id);
        let input = cx.new(|cx| InputState::new(window, cx));
        input.update(cx, |i, cx| {
            i.set_value(name, window, cx);
            i.focus(window, cx);
        });
        if let Some(o) = org_mut(self) {
            o.ui.rename = Some((id, input));
        }
        cx.notify();
    }

    /// An administrator corrects a member's name (09/12/2026).
    pub fn open_rename_member(
        &mut self,
        id: MemberId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(o) = org_mut(self) else { return };
        let name = o
            .state
            .as_ref()
            .and_then(|st| st.members.iter().find(|m| m.id == id))
            .map(|m| m.name.clone())
            .unwrap_or_default();
        let input = cx.new(|cx| InputState::new(window, cx));
        input.update(cx, |i, cx| {
            i.set_value(name, window, cx);
            i.focus(window, cx);
        });
        if let Some(o) = org_mut(self) {
            o.ui.rename_member = Some((id, input));
        }
        cx.notify();
    }

    fn rename_member_from_dialog(&mut self, cx: &mut Context<Self>) {
        let Some(o) = org_mut(self) else { return };
        let Some((id, input)) = o.ui.rename_member.take() else {
            return;
        };
        let name = input.read(cx).value().trim().to_string();
        if name.is_empty() {
            o.ui.rename_member = Some((id, input));
            return;
        }
        self.org_member(
            MemberChange {
                member: id,
                name: Some(name),
                ..Default::default()
            },
            cx,
        );
        cx.notify();
    }

    fn rename_from_dialog(&mut self, cx: &mut Context<Self>) {
        let Some(o) = org_mut(self) else { return };
        let Some((id, input)) = o.ui.rename.take() else {
            return;
        };
        let name = input.read(cx).value().trim().to_string();
        if name.is_empty() {
            o.ui.rename = Some((id, input));
            return;
        }
        self.org_rename_space(id, name, cx);
    }

    fn save_profile(&mut self, cx: &mut Context<Self>) {
        let Some(o) = org_mut(self) else { return };
        let Some((n, e)) = o.ui.profile.clone() else {
            return;
        };
        let req = ProfileChange {
            name: n.read(cx).value().trim().to_string(),
            email: e.read(cx).value().trim().to_string(),
            photo: None,
        };
        let (name, email) = (req.name.clone(), req.email.clone());
        self.org_request::<_, MemberView>(
            "/v1/me",
            req,
            move |app, r, cx| {
                if r.is_ok() {
                    // D-101: one profile in Cleis; the other organizations get it too.
                    app.update_prefs(
                        |p| {
                            p.profile.name = name;
                            p.profile.email = email;
                        },
                        cx,
                    );
                    if let Some(s) = app.session() {
                        for o in s.orgs_idle.iter_mut() {
                            o.profile_sent = false;
                        }
                    }
                    app.toast(tr("Saved"), cx);
                }
            },
            cx,
        );
    }
}

impl CleisApp {
    /// Security policy › Accessing › Set / Change (D-98): PIN boxes (37q) or the password typed
    /// twice (42f).
    pub fn open_access_setup(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(with) =
            org_mut(self).and_then(|o| o.state.as_ref().map(|st| st.policy.access.with))
        else {
            return;
        };
        match with {
            AccessWith::Pin => self.open_org_pin_setup(window, cx),
            AccessWith::Password => {
                let first = cx.new(|cx| InputState::new(window, cx).masked(true));
                let confirm = cx.new(|cx| InputState::new(window, cx).masked(true));
                first.update(cx, |i, cx| i.focus(window, cx));
                if let Some(o) = org_mut(self) {
                    o.ui.access_pw = Some(AccessPwForm {
                        first,
                        confirm,
                        error: None,
                        busy: false,
                    });
                }
                cx.notify();
            }
            AccessWith::Hello => {}
        }
    }

    /// The password typed twice (42f): the same, long enough, then kept (only its digest goes).
    pub fn save_access_password(&mut self, cx: &mut Context<Self>) {
        let Some(o) = org_mut(self) else { return };
        let Some(f) = o.ui.access_pw.as_mut() else {
            return;
        };
        if f.busy {
            return;
        }
        let a = zeroize::Zeroizing::new(f.first.read(cx).value().to_string());
        let b = zeroize::Zeroizing::new(f.confirm.read(cx).value().to_string());
        if *a != *b {
            f.error = Some(tr("The two passwords differ").into());
            cx.notify();
            return;
        }
        if a.chars().count() < ACCESS_PASSWORD_MIN {
            f.error = Some(crate::trf!("At least {} characters", ACCESS_PASSWORD_MIN).into());
            cx.notify();
            return;
        }
        f.busy = true;
        f.error = None;
        cx.notify();
        self.org_set_access(a, cx);
    }

    /// Picks a picture for the logo: the centred square at 128 px, as PNG.
    pub fn org_pick_logo(&mut self, cx: &mut Context<Self>) {
        if self.demo {
            self.toast(tr("Not in the demo"), cx);
            return;
        }
        let rx = cx.prompt_for_paths(gpui_kit::PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: None,
        });
        let Some(key) = self.active_org_key() else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = rx.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            let png = cx
                .background_spawn(async move {
                    let bytes = std::fs::read(&path).map_err(|e| e.to_string())?;
                    crate::org::logo_png(&bytes)
                })
                .await;
            this.update(cx, |app, cx| {
                app.in_org(&key, |app| match png {
                    Ok(png) => app.org_set_logo(Some(png), cx),
                    Err(e) => app.toast(crate::i18n::tr_dynamic(&e), cx),
                });
            })
            .ok();
        })
        .detach();
    }
}

/// What a line of Activity opens (audit of 09/12, point 29).
#[derive(Clone, Copy)]
pub enum LogTarget {
    Contact(cleis_core::ContactId),
}

impl CleisApp {
    pub fn open_log_target(
        &mut self,
        target: LogTarget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match target {
            LogTarget::Contact(id) => self.show_contact(id, window, cx),
        }
    }
}
