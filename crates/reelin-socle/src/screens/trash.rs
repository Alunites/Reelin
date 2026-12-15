//! Trash (vault sidebar): deleted items, restorable; deleting for good asks first, since the
//! file erases them for real (`secure_delete`).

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
                        .child(l.deleted.map(super::library::ago).unwrap_or_default()),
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

pub fn page(s: &Session, t: &Tokens, cx: &mut Context<CleisApp>) -> Div {
    let mut items: Vec<_> = s.trash.iter().collect();
    items.sort_by_key(|e| std::cmp::Reverse(e.updated));
    let lines = items
        .iter()
        .enumerate()
        .map(|(i, e)| {
            let id = e.id;
            let name = e.name.clone();
            let from = s
                .spaces
                .iter()
                .find(|x| x.id == e.space)
                .map(|x| crate::i18n::space(&x.name))
                .unwrap_or_default();
            TrashLine {
                row_id: format!("trash-row-{i}"),
                restore_id: format!("restore-{i}"),
                purge_id: format!("purge-{i}"),
                icon: site_icon(t, e.name.chars().next().unwrap_or('?'), 20.).into_any_element(),
                name: e.name.clone(),
                from,
                deleted: Some(e.updated),
                restore: std::rc::Rc::new(move |this, cx| this.restore_entry(id, cx)),
                purge: std::rc::Rc::new(move |this, cx| {
                    this.ask(
                        Confirm {
                            title: crate::trf!("Delete “{}” for good?", name).into(),
                            body: "It is erased from this computer and cannot be restored.".into(),
                            button: tr("Delete").into(),
                            action: ConfirmAction::PurgeEntry(id),
                            alt: None,
                        },
                        cx,
                    )
                }),
            }
        })
        .collect();
    common(
        s,
        t,
        "trash-list",
        "empty-trash",
        lines,
        crate::i18n::plural(items.len(), "{} item", "{} items"),
        std::rc::Rc::new(|this, cx| this.ask_empty_trash(cx)),
        cx,
    )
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
                let is_super = s
                    .org
                    .as_ref()
                    .and_then(|o| o.role())
                    .is_some_and(|r| r.is_super());
                s.confirm = Some(Confirm {
                    title: crate::trf!("Leave {}?", org).into(),
                    body: tr("You are the only member who can invite people. After leaving, no one could let you back in.").into(),
                    button: if is_super {
                        tr("Delete the organization").into()
                    } else {
                        tr("Members").into()
                    },
                    action: if is_super {
                        A::OpenDeleteOrg
                    } else {
                        A::GoMembers
                    },
                    alt: is_super.then(|| (tr("Members").into(), "users", A::GoMembers)),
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
            A::DisconnectPlace => (
                crate::trf!("Disconnect {}?", s.sync.provider.name()),
                tr("This device stops syncing there. The copy already there is kept.").to_owned(),
                "Disconnect",
            ),
            A::RevokeGitHub => (
                tr("Revoke GitHub access?").to_owned(),
                crate::trf!(
                    "Every computer stops syncing with @{}.",
                    super::account::github_login(s).unwrap_or_default()
                ),
                "Revoke on GitHub",
            ),
            A::RevokeCloud => {
                let r = s.sync.remote.as_ref();
                let k = r.and_then(|r| r.cloud());
                (
                    crate::trf!("Revoke {} access?", k.map_or("", |k| k.name())),
                    crate::trf!(
                        "Every computer stops syncing with {}.",
                        r.and_then(|r| r.account()).unwrap_or_default()
                    ),
                    "Revoke access",
                )
            }
            A::DeleteBackups => (
                tr("Delete all backups?").to_owned(),
                crate::trf!(
                    "The {} dated copies on this computer. The vault stays.",
                    crate::sync::backups(&s.vault.path().unwrap_or_default()).len()
                ),
                "Delete",
            ),
            A::DisconnectAccount => {
                let Some((pv, acc)) = s.agenda.disconnect.clone() else {
                    return;
                };
                let cals: Vec<_> = s
                    .prefs
                    .calendar
                    .outside
                    .iter()
                    .filter(|c| c.provider() == Some(pv) && c.account() == Some(acc.as_str()))
                    .collect();
                let own = cals.iter().filter(|c| c.owner().is_none()).count();
                let shared = cals.len() - own;
                let mut body = crate::trf!(
                    "{} and {} shared with it leave Cleis.",
                    crate::i18n::plural(own, "Its {} calendar", "Its {} calendars"),
                    crate::i18n::plural(shared, "{} calendar", "{} calendars")
                );
                body.push(' ');
                body.push_str(if cals.iter().any(|c| c.keep) {
                    tr("Their events stay in My calendar.")
                } else {
                    tr("Their events leave too.")
                });
                let keeps_vault = super::accounts::cards(s).iter().any(|c| {
                    c.address.eq_ignore_ascii_case(&acc) && !c.stored.is_empty()
                });
                body.push(' ');
                body.push_str(if keeps_vault {
                    tr("Your vault stays there: Sync & backups moves it elsewhere first.")
                } else {
                    tr("Your vault stays where it is.")
                });
                body.push(' ');
                body.push_str(tr("On your other computers too."));
                (
                    crate::trf!("Disconnect {}?", acc),
                    body,
                    "Disconnect",
                )
            }
            A::DeleteLocalCalendar => {
                let mine = |space| !super::agenda_org::is_calendar(&s.agenda, space);
                let events = s
                    .agenda
                    .events
                    .iter()
                    .filter(|e| e.outside.is_none() && mine(e.space))
                    .count();
                let tasks = s.agenda.tasks.iter().filter(|k| mine(k.space)).count();
                (
                    tr("Delete My calendar?").to_owned(),
                    crate::trf!(
                        "{} and {} are deleted; your connected calendars and Team Planning stay. A local calendar can be made again later.",
                        crate::i18n::plural(events, "{} event", "{} events"),
                        crate::i18n::plural(tasks, "{} task", "{} tasks")
                    ),
                    "Delete",
                )
            }
            A::StopMainSync => (
                tr("Stop syncing your private data here?").to_owned(),
                crate::trf!(
                    "This vault stays on this computer; the copy kept in {} is not erased (Settings › Sync & backups erases it). Another computer no longer receives your changes.",
                    tr(s.sync.provider.name())
                ),
                "Stop",
            ),
            A::ErasePlace => {
                let key = s.place_to_erase.clone().unwrap_or_default();
                let (name, github) = if key == "main" {
                    (
                        s.sync.provider.name(),
                        s.sync.provider == crate::sync::Provider::GitHub,
                    )
                } else {
                    s.sync
                        .copies
                        .iter()
                        .find(|c| c.id == key)
                        .map(|c| (c.provider.name(), c.provider == crate::sync::Provider::GitHub))
                        .unwrap_or(("", false))
                };
                (
                    crate::trf!("Erase Cleis data at {}?", tr(name)),
                    if github {
                        tr("The vault's copy, its files and the key there are deleted, the branch's history with them; then this computer stops syncing there. The vault here stays.")
                    } else {
                        tr("The vault's copy, its files and the key there are deleted; then this computer stops syncing there. The vault here stays.")
                    }
                    .to_owned(),
                    "Erase",
                )
            }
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
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(s) = self.session() else { return };
        match action {
            ConfirmAction::DeleteBackup => {
                if let Some(p) = s.backup_to_delete.take() {
                    s.toast = Some(match std::fs::remove_file(&p) {
                        Ok(()) => tr("Backup deleted").into(),
                        Err(e) => crate::trf!("Not deleted: {}", e).into(),
                    });
                }
            }
            ConfirmAction::MoveVault => self.move_vault_and_restart(cx),
            ConfirmAction::DeleteLocalCalendar => self.delete_local_calendar(cx),
            ConfirmAction::DisconnectAccount => {
                if let Some((pv, acc)) = self.session().and_then(|s| s.agenda.disconnect.take()) {
                    self.disconnect_account(pv, &acc, cx)
                }
            }
            ConfirmAction::StopMainSync => self.disconnect_sync(cx),
            ConfirmAction::ErasePlace => {
                if let Some(k) = s.place_to_erase.take() {
                    self.erase_place(&k, cx);
                }
            }
            ConfirmAction::DeleteSignLabel => {
                if let Some(l) = s.label_to_delete.take() {
                    self.delete_sign_label(&l, cx);
                }
            }
            ConfirmAction::DeleteContactLabel => {
                if let Some(l) = s.contacts_ui.label_aim.take() {
                    self.delete_contact_label(&l, cx);
                }
            }
            ConfirmAction::GoMembers => {
                s.tab = crate::app::Tab::Settings;
                s.settings_page = "Members";
            }
            ConfirmAction::OpenDeleteOrg => {
                s.tab = crate::app::Tab::Settings;
                s.settings_page = "Server";
                self.open_delete_org(window, cx);
                cx.notify();
                return;
            }
            ConfirmAction::PurgeEntry(id) => {
                // Erased for good: Ctrl+Z no longer brings it back (D-161).
                s.forget_records();
                if s.vault.purge_entry(id).is_ok() {
                    s.trash.retain(|e| e.id != id);
                    s.toast = Some(tr("Deleted").into());
                }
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
            ConfirmAction::DisconnectPlace => self.disconnect_sync(cx),
            ConfirmAction::RevokeGitHub => self.revoke_github(cx),
            ConfirmAction::RevokeCloud => self.revoke_cloud(cx),
            ConfirmAction::RemovePassword => self.remove_password(cx),
            ConfirmAction::DeleteBackups => self.delete_backups(cx),
            ConfirmAction::EmptyLibTrash => self.empty_lib_trash(cx),
            ConfirmAction::EmptyContactTrash => self.empty_contact_trash(cx),
            ConfirmAction::DeleteContactField => self.delete_contact_field(cx),
            ConfirmAction::EmptyTrash => {
                s.forget_records();
                let ids: Vec<_> = s.trash.iter().map(|e| e.id).collect();
                let mut failed = 0;
                for id in ids {
                    match s.vault.purge_entry(id) {
                        Ok(_) => s.trash.retain(|e| e.id != id),
                        Err(_) => failed += 1,
                    }
                }
                s.toast = Some(if failed == 0 {
                    tr("Trash emptied").into()
                } else {
                    crate::i18n::plural(
                        failed,
                        "{} item could not be deleted",
                        "{} items could not be deleted",
                    )
                    .into()
                });
            }
        }
        cx.notify();
    }

    pub fn restore_entry(&mut self, id: cleis_core::EntryId, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        s.remember_entries(&[id]);
        match s.vault.restore_entry(id) {
            Ok(_) => {
                if let Some(i) = s.trash.iter().position(|e| e.id == id) {
                    let e = s.trash.remove(i);
                    s.selected = Some(e.id);
                    s.entries.push(e);
                    s.refilter();
                }
                s.toast = Some(tr("Restored").into());
            }
            Err(err) => s.toast = Some(crate::trf!("Not restored: {}", err).into()),
        }
        cx.notify();
    }
}

impl CleisApp {
    /// Mockup 49i: one backup deleted, asked first (it cannot come back).
    /// `org`: one of the organization's (mockup 50f), named by its date.
    pub fn ask_delete_backup(
        &mut self,
        file: std::path::PathBuf,
        org: bool,
        cx: &mut Context<Self>,
    ) {
        let name = if org {
            std::fs::metadata(&file)
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| crate::format::when(d.as_secs() as i64, cleis_core::now()))
                .unwrap_or_default()
        } else {
            file.file_stem()
                .map(|n| n.to_string_lossy().trim_start_matches("vault-").to_owned())
                .unwrap_or_default()
        };
        if let Some(s) = self.session() {
            s.backup_to_delete = Some(file);
        }
        self.ask(
            Confirm {
                title: if org {
                    tr("Delete this backup?").to_owned()
                } else {
                    crate::trf!("Delete the backup of {}?", name)
                }
                .into(),
                body: if org {
                    crate::trf!(
                        "{}: this copy of the organization is erased from this computer. The organization stays.",
                        name
                    )
                } else {
                    tr("This dated copy is erased from this computer. The vault stays.").to_owned()
                }
                .into(),
                button: tr("Delete").into(),
                action: ConfirmAction::DeleteBackup,
                alt: None,
            },
            cx,
        )
    }

    /// Empty trash (the Trash page's button, the sidebar's right-click): asked first.
    pub fn ask_empty_trash(&mut self, cx: &mut Context<Self>) {
        let Some(n) = self.session().map(|s| s.trash.len()).filter(|n| *n > 0) else {
            return;
        };
        self.ask(
            Confirm {
                title: crate::trf!(
                    "Delete {} item{} for good?",
                    n,
                    if n == 1 { "" } else { "s" }
                )
                .into(),
                body: "They are erased from this computer and cannot be restored.".into(),
                button: tr("Empty trash").into(),
                action: ConfirmAction::EmptyTrash,
                alt: None,
            },
            cx,
        )
    }
}
