//! Mockups 58 (D-193): the groups an invitation names, "Add a device" (another computer of a
//! member), and the members' groups kept by admins in Settings › Members.

use super::org::{DeviceForm, GroupForm, InviteForm, OrgMenu, VALIDITY, org_mut, segment};
use crate::app::{CleisApp, Session};
use crate::i18n::tr;
use crate::org::OrgSession;
use crate::theme::*;
use crate::ui::*;
use cleis_core::GroupId;
use cleis_core::MemberId;
use cleis_core::org::{DeviceInvite, InviteReply, Perm, PushReply};
use cleis_core::work::Group;
use gpui_kit::TestSupportExt;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::prelude::*;
use gpui_kit::{Context, SharedString, Window, div, px};
use std::rc::Rc;

/// The groups of the organization shown (its calendar's), by name.
pub fn org_groups<'a>(s: &'a Session, o: &OrgSession) -> Vec<&'a Group> {
    let cal = super::agenda_org::calendar_of(s, &o.m.key());
    let mut v: Vec<&Group> = s
        .agenda
        .groups
        .iter()
        .filter(|g| cal.is_some() && g.space == cal)
        .collect();
    v.sort_by_key(|g| cleis_core::text::fold(&g.name));
    v
}

/// Mockup 58a: the groups to put the new member in, each a chip to tick.
pub fn invite_groups(
    s: &Session,
    o: &OrgSession,
    f: &InviteForm,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> Option<gpui_kit::Div> {
    let groups = org_groups(s, o);
    if groups.is_empty() {
        return None;
    }
    let mut d = div().flex().flex_wrap().gap(px(6.));
    for g in groups {
        let on = f.groups.contains(&g.id);
        let id = g.id;
        d = d.child(
            div()
                .id(SharedString::from(format!("inv-group-{id}")))
                .h(px(24.))
                .px(px(8.))
                .flex()
                .items_center()
                .gap(px(6.))
                .rounded(RADIUS_SM)
                .cursor_pointer()
                .text_size(TEXT_SM)
                .bg(if on { t.accent_soft } else { t.surface_active })
                .text_color(if on { t.accent_text } else { t.text_muted })
                .child(icon(
                    "users",
                    12.,
                    if on { t.accent_text } else { t.text_muted },
                ))
                .child(g.name.clone())
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(f) = org_mut(this).and_then(|o| o.ui.invite.as_mut())
                        && !f.groups.remove(&id)
                    {
                        f.groups.insert(id);
                    }
                    cx.notify();
                }))
                .test_support(),
        );
    }
    Some(d)
}

/// `mailto:` with a subject and a body, every reserved character escaped.
pub fn mailto(to: &str, subject: &str, body: &str) -> String {
    fn enc(s: &str) -> String {
        let mut out = String::new();
        for b in s.bytes() {
            if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
                out.push(b as char);
            } else {
                out.push_str(&format!("%{b:02X}"));
            }
        }
        out
    }
    format!(
        "mailto:{}?subject={}&body={}",
        enc(to),
        enc(subject),
        enc(body)
    )
}

/// The text a code is sent with by e-mail from this computer (mockups 58b, 58d).
pub fn code_mail(org: &str, address: &str, code: &str, device: bool) -> (String, String) {
    let subject = if device {
        crate::trf!("Open {} on another computer", org)
    } else {
        crate::trf!("You are invited to {}", org)
    };
    let body = crate::trf!(
        "1. Install Cleis: https://github.com/matv-studio/Cleis/releases\n2. Choose \"Join an organization\"\n3. Enter:\nServer: {}\nInvitation code: {}",
        address,
        code
    );
    (subject, body)
}

/// Whether this member may make "Add a device" codes for `who` (D-193): oneself from the role
/// Member up (Add, edit), someone else when one manages members (an admin's: Super Admin).
pub fn may_add_device(o: &OrgSession, who: MemberId) -> bool {
    let Some(st) = o.state.as_ref() else {
        return false;
    };
    if o.m.in_folder() {
        return false;
    }
    if who == st.me.id {
        return o.can(Perm::Edit);
    }
    let admin = st
        .members
        .iter()
        .find(|m| m.id == who)
        .is_some_and(|m| cleis_core::org::is_admin_role(&m.role));
    o.can(Perm::Manage) && (!admin || o.can(Perm::Admins))
}

/// Mockup 58d: "Add a device · name": how long the code works, then the code.
pub fn device_dialog(
    o: &OrgSession,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> Option<gpui_kit::Div> {
    let f = o.ui.device.as_ref()?;
    let st = o.state.as_ref()?;
    let m = st.members.iter().find(|m| m.id == f.member)?;
    let chip_el = |label: String| {
        div()
            .h(px(22.))
            .px(px(8.))
            .flex()
            .items_center()
            .rounded(RADIUS_SM)
            .bg(t.surface_active)
            .text_size(TEXT_SM)
            .text_color(t.text_muted)
            .child(label)
    };
    let mut body = dialog_box(t)
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(icon("laptop", 16., t.text))
                .child(
                    div()
                        .text_size(TEXT_LG)
                        .font_weight(W_MEDIUM)
                        .child(crate::trf!("Add a device · {}", m.name)),
                ),
        )
        .child(
            div()
                .flex()
                .gap(px(6.))
                .child(chip_el(tr("Same role and spaces").to_owned()))
                .child(chip_el(tr("Once").to_owned())),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(6.))
                .child(
                    div()
                        .text_size(TEXT_SM)
                        .text_color(t.text_muted)
                        .child(tr("Code valid")),
                )
                .child(div().flex().child(segment(
                    "dev-valid",
                    t,
                    &VALIDITY.map(|v| v.0),
                    f.validity,
                    Rc::new(|app, i, cx| {
                        if let Some(f) = org_mut(app).and_then(|o| o.ui.device.as_mut())
                            && f.code.is_none()
                        {
                            f.validity = i;
                        }
                        cx.notify();
                    }),
                    cx,
                ))),
        );
    if let Some(code) = &f.code {
        let copy = code.clone();
        body = body.child(
            value_box(t)
                .h(px(34.))
                .child(div().flex_1().font_family(FONT_MONO).child(code.clone()))
                .child(
                    icon_button("copy-device-code", t, "copy", true)
                        .tooltip(tip(tr("Copy")))
                        .on_click(
                            cx.listener(move |this, _, _, cx| this.copy(copy.clone(), "Code", cx)),
                        )
                        .test_support(),
                ),
        );
        if f.sent {
            body = body.child(
                div()
                    .text_size(TEXT_SM)
                    .text_color(t.text_muted)
                    .child(crate::trf!("Sent to {}", m.email)),
            );
        }
    }
    let devices = m.devices + 1;
    let mut foot = div().pt(px(8.)).flex().items_center().gap(px(8.)).child(
        div()
            .id("dev-count")
            .flex_1()
            .text_size(TEXT_SM)
            .text_color(t.text_faint)
            .tooltip(tip(tr(
                "Computers that open the organization as this member",
            )))
            .child(crate::trf!("Devices · {}", devices)),
    );
    if let Some(code) = f.code.clone() {
        if !f.sent && !m.email.is_empty() {
            let (subject, text) = code_mail(&o.m.name, &o.m.address, &code, true);
            let url = mailto(&m.email, &subject, &text);
            foot = foot.child(
                button("dev-mail", t, BtnKind::Default, false)
                    .child(icon("mail", 14., t.text_muted))
                    .child(tr("Send by e-mail"))
                    .on_click(cx.listener(move |_, _, _, cx| cx.open_url(&url)))
                    .test_support(),
            );
        }
        foot = foot.child(
            button("dev-done", t, BtnKind::Primary, false)
                .child(tr("Done"))
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Some(o) = org_mut(this) {
                        o.ui.device = None;
                    }
                    cx.notify();
                }))
                .test_support(),
        );
    } else {
        let busy = f.busy;
        foot = foot
            .child(
                button("dev-cancel", t, BtnKind::Default, false)
                    .child(tr("Cancel"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(o) = org_mut(this) {
                            o.ui.device = None;
                        }
                        cx.notify();
                    }))
                    .test_support(),
            )
            .child(
                button("dev-create", t, BtnKind::Primary, false)
                    .when(busy, |b| b.opacity(0.6))
                    .child(tr("Create code"))
                    .on_click(cx.listener(|this, _, _, cx| this.create_device_code(cx)))
                    .test_support(),
            );
    }
    Some(body.child(foot).w(px(520.)))
}

/// Settings › Members › Groups (mockup 58e): admins make and change the members' groups.
pub fn groups_section(
    s: &Session,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> Option<gpui_kit::Div> {
    let o = s.org.as_ref()?;
    if !o.can(Perm::Manage) || o.state.is_none() {
        return None;
    }
    let groups = org_groups(s, o);
    let mut list = div().flex().flex_col();
    if groups.is_empty() {
        list = list.child(
            div()
                .py(px(8.))
                .text_color(t.text_muted)
                .child(tr("None yet")),
        );
    }
    for (n, g) in groups.iter().enumerate() {
        let id = g.id;
        let mut faces = div().flex().gap(px(4.)).flex_1();
        for m in g.members.iter().take(8) {
            if let Some(mv) = o
                .state
                .as_ref()
                .and_then(|st| st.members.iter().find(|x| x.id == *m))
            {
                faces = faces.child(super::profile::member(t, mv, 22.));
            }
        }
        let count = if g.members.is_empty() {
            tr("Empty").to_owned()
        } else {
            crate::i18n::plural(g.members.len(), "{} member", "{} members")
        };
        list = list.child(
            div()
                .id(SharedString::from(format!("group-row-{id}")))
                .h(px(48.))
                .flex()
                .items_center()
                .gap(px(12.))
                .cursor_pointer()
                .when(n > 0, |d| d.border_t_1().border_color(t.line))
                .hover(|d| d.bg(t.surface_hover))
                .child(
                    div()
                        .size(px(24.))
                        .rounded_full()
                        .bg(t.accent_soft)
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(icon("users", 13., t.accent_text)),
                )
                .child(
                    div()
                        .w(px(200.))
                        .font_weight(W_MEDIUM)
                        .truncate()
                        .child(g.name.clone()),
                )
                .child(faces)
                .child(div().w(px(100.)).text_color(t.text_muted).child(count))
                .child(icon("chevronR", 14., t.text_faint))
                .on_click(
                    cx.listener(move |this, _, window, cx| this.open_group(Some(id), window, cx)),
                )
                .test_support(),
        );
    }
    Some(
        section(t)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(section_title(t, tr("Groups")))
                    .child(hint(
                        "groups-info",
                        t,
                        tr("Shown in every member's Calendar (People, Team view) and offered when inviting. Only admins make or change them."),
                    ))
                    .child(div().flex_1())
                    .child(
                        button("new-group", t, BtnKind::Default, true)
                            .child(icon("plus", 14., t.text_muted))
                            .child(tr("New group"))
                            .on_click(
                                cx.listener(|this, _, window, cx| this.open_group(None, window, cx)),
                            )
                            .test_support(),
                    ),
            )
            .child(list),
    )
}

/// Mockup 58f: a group's name and members, Delete group.
pub fn group_dialog(
    o: &OrgSession,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> Option<gpui_kit::Div> {
    let f = o.ui.group.as_ref()?;
    let st = o.state.as_ref()?;
    let q = cleis_core::text::fold(f.search.read(cx).value().trim());
    let mut list = div()
        .id("group-members")
        .flex()
        .flex_col()
        .max_h(px(240.))
        .overflow_y_scroll()
        .border_1()
        .border_color(t.line)
        .rounded(RADIUS_MD);
    for (n, m) in st
        .members
        .iter()
        .filter(|m| q.is_empty() || cleis_core::text::fold(&m.name).contains(&q))
        .enumerate()
    {
        let on = f.members.contains(&m.id);
        let id = m.id;
        list = list.child(
            div()
                .id(SharedString::from(format!("group-m-{id}")))
                .h(px(36.))
                .px(px(10.))
                .flex()
                .items_center()
                .gap(px(10.))
                .cursor_pointer()
                .when(n > 0, |d| d.border_t_1().border_color(t.line))
                .hover(|d| d.bg(t.surface_hover))
                .child(crate::ui::tick_box(t, on))
                .child(super::profile::member(t, m, 22.))
                .child(div().flex_1().truncate().child(m.name.clone()))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(f) = org_mut(this).and_then(|o| o.ui.group.as_mut())
                        && !f.members.remove(&id)
                    {
                        f.members.insert(id);
                    }
                    cx.notify();
                }))
                .test_support(),
        );
    }
    let editing = f.id.is_some();
    let field_el = |label: &'static str, el: gpui_kit::AnyElement| {
        div()
            .flex()
            .flex_col()
            .gap(px(6.))
            .child(
                div()
                    .text_size(TEXT_SM)
                    .text_color(t.text_muted)
                    .child(tr(label)),
            )
            .child(el)
    };
    let body = dialog_box(t)
        .w(px(460.))
        .child(
            div()
                .text_size(TEXT_LG)
                .font_weight(W_MEDIUM)
                .child(tr("Group")),
        )
        .child(field_el(
            "Name",
            Input::new(&f.name).id("group-name-box").into_any_element(),
        ))
        .child(field_el(
            "Members",
            div()
                .flex()
                .flex_col()
                .gap(px(6.))
                .child(Input::new(&f.search).id("group-search"))
                .child(list)
                .into_any_element(),
        ))
        .child(
            div()
                .pt(px(8.))
                .flex()
                .items_center()
                .gap(px(8.))
                .when(editing, |d| {
                    d.child(
                        button("group-delete", t, BtnKind::Ghost, false)
                            .text_color(t.danger_text)
                            .child(icon("trash", 14., t.danger_text))
                            .child(tr("Delete group"))
                            .on_click(cx.listener(|this, _, _, cx| this.delete_group_form(cx)))
                            .test_support(),
                    )
                })
                .child(div().flex_1())
                .child(
                    button("group-cancel", t, BtnKind::Default, false)
                        .child(tr("Cancel"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(o) = org_mut(this) {
                                o.ui.group = None;
                            }
                            cx.notify();
                        }))
                        .test_support(),
                )
                .child(
                    button("group-save", t, BtnKind::Primary, false)
                        .child(tr("Save"))
                        .on_click(cx.listener(|this, _, _, cx| this.save_group_form(cx)))
                        .test_support(),
                ),
        );
    Some(body)
}

impl CleisApp {
    /// Member menu › Add a device…, or the member's own Profile (mockup 58c).
    pub fn open_device(&mut self, member: MemberId, cx: &mut Context<Self>) {
        if let Some(o) = org_mut(self) {
            o.ui.menu = None::<OrgMenu>;
            o.ui.device = Some(DeviceForm {
                member,
                validity: 0,
                code: None,
                sent: false,
                busy: false,
            });
        }
        cx.notify();
    }

    pub fn create_device_code(&mut self, cx: &mut Context<Self>) {
        let Some(o) = org_mut(self) else { return };
        let Some(f) = o.ui.device.as_mut() else {
            return;
        };
        if f.busy || f.code.is_some() {
            return;
        }
        f.busy = true;
        let (_, days, forever) = VALIDITY[f.validity.min(VALIDITY.len() - 1)];
        let req = DeviceInvite {
            member: f.member,
            days,
            forever,
            address: o.m.address.clone(),
        };
        self.org_request::<_, InviteReply>(
            "/v1/invites/device",
            req,
            |app, r, cx| {
                match r {
                    Ok(r) => {
                        if let Some(f) = org_mut(app).and_then(|o| o.ui.device.as_mut()) {
                            f.busy = false;
                            f.code = Some(r.code);
                            f.sent = r.emailed;
                        }
                    }
                    Err(e) => {
                        if let Some(f) = org_mut(app).and_then(|o| o.ui.device.as_mut()) {
                            f.busy = false;
                        }
                        app.toast(crate::i18n::tr_dynamic(&e), cx);
                    }
                }
                cx.notify();
            },
            cx,
        );
        cx.notify();
    }

    /// New group (None) or one to change (mockup 58f).
    pub fn open_group(&mut self, id: Option<GroupId>, window: &mut Window, cx: &mut Context<Self>) {
        let g = id.and_then(|id| {
            self.session()
                .and_then(|s| s.agenda.groups.iter().find(|g| g.id == id).cloned())
        });
        let name = cx.new(|cx| InputState::new(window, cx).placeholder(tr("Name of the group")));
        let search = cx.new(|cx| InputState::new(window, cx).placeholder(tr("Search")));
        if let Some(g) = &g {
            let n = g.name.clone();
            name.update(cx, |i, cx| i.set_value(n, window, cx));
        }
        name.update(cx, |i, cx| i.focus(window, cx));
        let sub = cx.observe(&search, |_, _, cx| cx.notify());
        if let Some(o) = org_mut(self) {
            o.ui.subs.push(sub);
            o.ui.group = Some(GroupForm {
                id,
                name,
                search,
                members: g
                    .map(|g| g.members.into_iter().collect())
                    .unwrap_or_default(),
            });
        }
        cx.notify();
    }

    pub fn save_group_form(&mut self, cx: &mut Context<Self>) {
        let Some(o) = org_mut(self) else { return };
        let Some(f) = o.ui.group.as_ref() else { return };
        let name = f.name.read(cx).value().trim().to_string();
        if name.is_empty() {
            return;
        }
        let (id, members) = (f.id, f.members.iter().copied().collect::<Vec<_>>());
        let key = o.m.key();
        let Some(space) = self.ensure_calendar(&key, cx) else {
            self.toast(tr("An admin opens the organization's calendar first"), cx);
            return;
        };
        let Some(s) = self.session() else { return };
        let g = Group {
            id: id.unwrap_or_default(),
            space: Some(space),
            name,
            members,
            updated: cleis_core::now(),
        };
        let before = s.agenda.groups.iter().find(|x| x.id == g.id).cloned();
        match s.vault.put_group(space, &g) {
            Ok(()) => {
                // Ctrl+Z in the Calendar (audit of 09/12).
                s.agenda.redo.clear();
                s.agenda.undo.push(super::agenda::UndoStep {
                    groups: vec![(g.id, before)],
                    ..Default::default()
                });
                s.agenda.groups.retain(|x| x.id != g.id);
                if id.is_none() {
                    s.prefs.calendar.groups.push(g.id);
                    let _ = s.vault.set_preferences(&mut s.prefs);
                }
                s.agenda.groups.push(g);
                if let Some(o) = s.org.as_mut() {
                    o.ui.group = None;
                }
                s.toast = Some(tr("Group saved").into());
            }
            Err(e) => s.toast = Some(crate::trf!("Not saved: {}", e).into()),
        }
        cx.notify();
    }

    pub fn delete_group_form(&mut self, cx: &mut Context<Self>) {
        let Some(id) = org_mut(self)
            .and_then(|o| o.ui.group.as_ref())
            .and_then(|f| f.id)
        else {
            return;
        };
        let Some(s) = self.session() else { return };
        let before = s.agenda.groups.iter().find(|g| g.id == id).cloned();
        match s.vault.purge_group(id) {
            Ok(_) => {
                s.agenda.redo.clear();
                s.agenda.undo.push(super::agenda::UndoStep {
                    groups: vec![(id, before)],
                    ..Default::default()
                });
                s.agenda.groups.retain(|g| g.id != id);
                s.prefs.calendar.groups.retain(|g| *g != id);
                s.prefs.calendar.groups_on.remove(&id);
                let _ = s.vault.set_preferences(&mut s.prefs);
                if let Some(o) = s.org.as_mut() {
                    o.ui.group = None;
                }
                s.toast = Some(tr("Group deleted").into());
            }
            Err(e) => s.toast = Some(crate::trf!("Not deleted: {}", e).into()),
        }
        cx.notify();
    }

    /// Mockup 58a: members who joined with groups named in their invitation are put in them
    /// by the first admin's app that sees them (the groups are sealed: the server cannot).
    pub fn apply_join_groups(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let Some(o) = s.org.as_ref() else { return };
        if !o.can(Perm::Manage) {
            return;
        }
        let Some(st) = o.state.as_ref() else { return };
        let waiting: Vec<(MemberId, Vec<GroupId>)> = st
            .members
            .iter()
            .filter(|m| !m.join_groups.is_empty())
            .map(|m| (m.id, m.join_groups.clone()))
            .collect();
        if waiting.is_empty() {
            return;
        }
        let mut done = vec![];
        for (member, groups) in waiting {
            for gid in &groups {
                if let Some(g) = s.agenda.groups.iter_mut().find(|g| g.id == *gid)
                    && let Some(space) = g.space
                    && !g.members.contains(&member)
                {
                    g.members.push(member);
                    g.updated = cleis_core::now();
                    let _ = s.vault.put_group(space, g);
                }
            }
            done.push(member);
        }
        for member in done {
            self.org_request::<_, PushReply>(
                "/v1/members/groups-done",
                cleis_core::org::IdOnly { id: member.0 },
                |_, _, cx| cx.notify(),
                cx,
            );
        }
    }
}
