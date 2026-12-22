//! The contacts' trash (its lines, restorable) and the questions asked before what cannot be
//! undone (the file erases for real, `secure_delete`).

use crate::app::{CleisApp, Confirm, ConfirmAction, Session};
use crate::i18n::tr;
use crate::theme::*;
use crate::ui::*;
use gpui_kit::TestSupportExt;
use gpui_kit::prelude::*;
use gpui_kit::{Context, Div, SharedString, Window, div, px};

/// What one line of a trash shows and does (D-184: the same trash in the Vault, the Contacts
/// and the Library, mockup 55c).
pub struct TrashLine {
    pub row_id: String,
    pub restore_id: String,
    pub purge_id: String,
    pub icon: gpui_kit::AnyElement,
    pub name: String,
    /// Where it was: its folder, its section.
    pub from: String,
    /// When it went to the trash (seconds), when known.
    pub deleted: Option<i64>,
    pub restore: Act,
    pub purge: Act,
}

pub type Act = std::rc::Rc<dyn Fn(&mut CleisApp, &mut Context<CleisApp>)>;

/// A trash: its heading (Trash, how many, Empty trash), its columns, its lines with Restore
/// and Delete under the pointer, the same empty state.
#[allow(clippy::too_many_arguments)]
pub fn common(
    s: &Session,
    t: &Tokens,
    list_id: &'static str,
    empty_id: &'static str,
    lines: Vec<TrashLine>,
    count: String,
    on_empty: Act,
    cx: &mut Context<CleisApp>,
) -> Div {
    let n = lines.len();
    let col = |w: f32| div().w(px(w)).flex_none().truncate();
    let mut list = div().flex().flex_col();
    if n > 0 {
        list = list.child(
            div()
                .h(px(30.))
                .px(px(12.))
                .flex()
                .items_center()
                .gap(px(12.))
                .border_b_1()
                .border_color(t.line)
                .text_size(TEXT_XS)
                .font_weight(W_MEDIUM)
                .text_color(t.text_muted)
                .child(div().w(px(22.)).flex_none())
                .child(div().flex_1().min_w_0().child(tr("Name")))
                .child(col(220.).child(tr("From")))
                .child(col(150.).child(tr("Deleted")))
                .child(div().w(px(170.)).flex_none()),
        );
    }
    for l in lines {
        let group = SharedString::from(format!("{}-g", l.row_id));
        let (restore, purge) = (l.restore.clone(), l.purge.clone());
        list = list.child(
            div()
                .id(SharedString::from(l.row_id.clone()))
                .group(group.clone())
                .h(ROW_H)
                .px(px(12.))
                .flex()
                .items_center()
                .gap(px(12.))
                .border_b_1()
                .border_color(t.line)
                .hover(|d| d.bg(t.surface_hover))
                .child(
                    div()
                        .w(px(22.))
                        .flex_none()
                        .flex()
                        .justify_center()
                        .child(l.icon),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .font_weight(W_MEDIUM)
                        .child(l.name),
                )
                .child(col(220.).text_color(t.text_muted).child(l.from))
                .child(
                    col(150.)
                        .text_color(t.text_muted)
                        .child(l.deleted.map(super::commun::ago).unwrap_or_default()),
                )
                .child(
                    div()
                        .w(px(170.))
                        .flex_none()
                        .flex()
                        .justify_end()
                        .gap(px(4.))
                        .invisible()
                        .group_hover(group, |d| d.visible())
                        .child(
                            button(SharedString::from(l.restore_id), t, BtnKind::Ghost, true)
                                .child(icon("refresh", 13., t.text_muted))
                                .child(tr("Restore"))
                                .on_click(cx.listener(move |this, _, _, cx| restore(this, cx)))
                                .test_support(),
                        )
                        .child(
                            button(
                                SharedString::from(l.purge_id),
                                t,
                                BtnKind::DangerGhost,
                                true,
                            )
                            .child(tr("Delete"))
                            .on_click(cx.listener(move |this, _, _, cx| purge(this, cx)))
                            .test_support(),
                        ),
                )
                .test_support(),
        );
    }
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .child(
            div()
                .h(px(44.))
                .flex_none()
                .px(px(12.))
                .flex()
                .items_center()
                .gap(px(8.))
                .border_b_1()
                .border_color(t.line)
                .child(icon("trash", 15., t.text_muted))
                .child(div().font_weight(W_MEDIUM).child(tr("Trash")))
                .when(n > 0, |d| {
                    d.child(
                        div()
                            .text_size(TEXT_SM)
                            .text_color(t.text_faint)
                            .child(count),
                    )
                })
                .child(div().flex_1())
                .when(n > 0, |d| {
                    d.child(
                        button(empty_id, t, BtnKind::DangerGhost, true)
                            .child(tr("Empty trash"))
                            .on_click(cx.listener(move |this, _, _, cx| on_empty(this, cx)))
                            .test_support(),
                    )
                }),
        )
        .child(crate::scroll::area(
            list_id,
            &s.scrolls,
            div()
                .id(list_id)
                .flex_1()
                .overflow_y_scroll()
                .child(list)
                .when(n == 0, |d| {
                    d.child(
                        div()
                            .py(px(48.))
                            .flex()
                            .flex_col()
                            .items_center()
                            .gap(px(8.))
                            .text_color(t.text_muted)
                            .child(icon("trash", 22., t.text_faint))
                            .child(tr("The trash is empty")),
                    )
                }),
            t,
            cx,
        ))
}
/// Confirmation over the window (charter: the destructive button only appears here).
pub fn dialog(c: &Confirm, t: &Tokens, cx: &mut Context<CleisApp>) -> Div {
    div()
        .absolute()
        .inset_0()
        // Nothing under the question gets the click (28/11/2026: confirming selected the row
        // below the button).
        .occlude()
        .flex()
        .items_center()
        .justify_center()
        .bg(t.overlay)
        .child(
            dialog_box(t)
                .id("confirm")
                .child(
                    div()
                        .text_size(TEXT_LG)
                        .line_height(px(20.))
                        .font_weight(W_MEDIUM)
                        .child(crate::i18n::tr_dynamic(&c.title)),
                )
                .child(
                    div()
                        .text_color(t.text_muted)
                        .child(crate::i18n::tr_dynamic(&c.body)),
                )
                .child(
                    div()
                        .pt(px(8.))
                        .flex()
                        .justify_end()
                        .gap(px(8.))
                        .child(
                            // Mockup 34: Cancel holds the focus, Enter or Escape cancels.
                            button("confirm-cancel", t, BtnKind::Default, false)
                                .border_2()
                                .border_color(t.focus)
                                .child(tr("Cancel"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    if let Some(s) = this.session() {
                                        s.confirm = None;
                                    }
                                    cx.notify();
                                }))
                                .test_support(),
                        )
                        .when_some(c.alt.clone(), |d, (label, ico, action)| {
                            d.child(
                                button("confirm-alt", t, BtnKind::Default, false)
                                    .child(icon(ico, 14., t.text))
                                    .child(crate::i18n::tr_dynamic(&label))
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        if let Some(s) = this.session() {
                                            s.confirm = None;
                                        }
                                        this.run_confirmed(action, window, cx);
                                    }))
                                    .test_support(),
                            )
                        })
                        .child(
                            button("confirm-ok", t, BtnKind::Danger, false)
                                .child(crate::i18n::tr_dynamic(&c.button))
                                .on_click(
                                    cx.listener(|this, _, window, cx| this.confirmed(window, cx)),
                                )
                                .test_support(),
                        ),
                ),
        )
}

impl CleisApp {
    pub fn ask(&mut self, c: Confirm, cx: &mut Context<Self>) {
        if let Some(s) = self.session() {
            s.confirm = Some(c);
        }
        cx.notify();
    }

    /// Asks before an organization or sync action (audit U-1, mockups 34 and 34b).
    pub fn ask_action(&mut self, action: ConfirmAction, cx: &mut Context<Self>) {
        use ConfirmAction as A;
        let Some(s) = self.session() else { return };
        let member = |id: cleis_core::MemberId| {
            s.org
                .as_ref()
                .and_then(|o| o.state.as_ref())
                .and_then(|st| st.members.iter().find(|m| m.id == id))
                .map(|m| m.name.clone())
                .unwrap_or_default()
        };
        let org = s.org.as_ref().map(|o| o.m.name.clone()).unwrap_or_default();
        let (title, body, button) = match action {
            A::RemoveMember(id) => (
                crate::trf!("Remove {}?", member(id)),
                "Their access ends on every device. Re-encrypt the spaces they could open."
                    .to_owned(),
                "Remove",
            ),
            A::MakeSuper(id) => (
                crate::trf!("Make {} Admin?", member(id)),
                tr("They can do everything, including taking this role from you.").to_owned(),
                "Make Admin",
            ),
            A::ResetStep(id) => (
                crate::trf!("Reset two-step verification for {}?", member(id)),
                tr("They are signed out and set it up again at their next sign-in.").to_owned(),
                "Reset",
            ),
            A::SignOutMember(id) => (
                crate::trf!("Sign {} out everywhere?", member(id)),
                tr("Every device asks them to sign in again.").to_owned(),
                "Sign out",
            ),
            A::RevokeInvite(id) => (
                crate::trf!(
                    "Revoke the invitation to {}?",
                    s.org
                        .as_ref()
                        .and_then(|o| o.state.as_ref())
                        .and_then(|st| st.invites.iter().find(|i| i.id == id))
                        .map(|i| i.email.clone())
                        .unwrap_or_default()
                ),
                tr("Its code stops working.").to_owned(),
                "Revoke",
            ),
            // Mockup 49l: the only member who can invite would be locked out for good.
            A::LeaveOrg if s.org.as_ref().is_some_and(|o| !o.others_can_invite()) => {
                s.confirm = Some(Confirm {
                    title: crate::trf!("Leave {}?", org).into(),
                    body: tr("You are the only member who can invite people. After leaving, no one could let you back in.").into(),
                    button: tr("Members").into(),
                    action: A::GoMembers,
                    alt: None,
                });
                cx.notify();
                return;
            }
            A::LeaveOrg => (
                crate::trf!("Leave {}?", org),
                "Its spaces are removed from this vault. Joining again needs a new invitation."
                    .to_owned(),
                "Leave",
            ),
            A::RotateKey => (
                tr("Rotate the server key?").to_owned(),
                tr("The new key is used after the server's next restart, 7 days from now.")
                    .to_owned(),
                "Rotate",
            ),
            A::RemovePassword => (
                tr("Remove the password?").to_owned(),
                tr("This computer opens Cleis as chosen; any other computer needs the recovery key. Your other devices follow at their next sync.")
                    .to_owned(),
                "Remove",
            ),
            _ => return,
        };
        s.confirm = Some(Confirm {
            title: title.into(),
            body: body.into(),
            button: button.into(),
            action,
            alt: None,
        });
        cx.notify();
    }

    /// Closes the question without acting (Cancel, Escape, Enter).
    pub fn cancel_confirm(&mut self, cx: &mut Context<Self>) {
        if let Some(s) = self.session() {
            s.confirm = None;
        }
        cx.notify();
    }

    fn confirmed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let Some(c) = s.confirm.take() else { return };
        self.run_confirmed(c.action, window, cx);
    }

    fn run_confirmed(
        &mut self,
        action: ConfirmAction,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(s) = self.session() else { return };
        match action {
            ConfirmAction::DeleteContactLabel => {
                if let Some(l) = s.contacts_ui.label_aim.take() {
                    self.delete_contact_label(&l, cx);
                }
            }
            ConfirmAction::GoMembers => {
                s.tab = crate::app::Tab::Settings;
                s.settings_page = "Members";
            }
            ConfirmAction::DeleteContact(id) => {
                self.delete_contact(id);
            }
            ConfirmAction::RemoveMember(id) => self.org_revoke(id, cx),
            ConfirmAction::MakeSuper(id) => self.org_member(
                cleis_core::org::MemberChange {
                    member: id,
                    role: Some(cleis_core::org::SUPER_ADMIN.into()),
                    ..Default::default()
                },
                cx,
            ),
            ConfirmAction::ResetStep(id) => self.org_reset_step(id, cx),
            ConfirmAction::SignOutMember(id) => self.org_sign_out_member(id, cx),
            ConfirmAction::RevokeInvite(id) => self.org_invite_action(id, false, cx),
            ConfirmAction::LeaveOrg => self.org_leave(cx),
            ConfirmAction::RotateKey => self.org_rotate(cx),
            ConfirmAction::RemovePassword => self.remove_password(cx),
            ConfirmAction::EmptyContactTrash => self.empty_contact_trash(cx),
            ConfirmAction::DeleteContactField => self.delete_contact_field(cx),
        }
        cx.notify();
    }
}
