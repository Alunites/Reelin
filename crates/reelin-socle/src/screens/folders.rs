//! Personal folders (D-62): spaces of the personal vault to sort passwords. "All items" shows
//! every folder together; deleting a folder moves its items to My vault.

use crate::app::{FolderDialog, Session, SocleApp};
use crate::i18n::tr;
use crate::theme::*;
use crate::ui::*;
use cleis_core::SpaceId;
use gpui_kit::TestSupportExt;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::prelude::*;
use gpui_kit::{Context, Div, Window, div, px};

fn tip(
    text: &'static str,
) -> impl Fn(&mut Window, &mut gpui_kit::App) -> gpui_kit::AnyView + 'static {
    move |window, cx| {
        gpui_kit::component::tooltip::Tooltip::new(crate::i18n::tr_dynamic(text)).build(window, cx)
    }
}

pub fn dialog(s: &Session, t: &Tokens, cx: &mut Context<SocleApp>) -> Option<Div> {
    let d = s.folder.as_ref()?;
    let name_of = |id: SpaceId| {
        s.spaces
            .iter()
            .find(|x| x.id == id)
            .map(|x| crate::i18n::space(&x.name))
            .unwrap_or_default()
    };
    let (title, body, ok, danger): (String, Div, &str, bool) = match d {
        // Mockups 37a, 37b: a new folder and a renamed one are named in place, in the sidebar.
        FolderDialog::Rename(..) => return None,
        FolderDialog::Delete(id) => {
            // A contacts' folder: its contacts go back to My contacts.
            let contacts = contacts_home(s, *id);
            let n = s.contacts.iter().filter(|c| c.space == *id).count();
            let home = match contacts {
                Some(_) => tr("My contacts").to_owned(),
                None => name_of(s.vault.home_space()),
            };
            (
                crate::trf!("Delete “{}”?", name_of(*id)),
                div().text_color(t.text_muted).child(if n == 0 {
                    tr("It is empty.").to_owned()
                } else {
                    crate::trf!(
                        "Its {} item{} move to {}.",
                        n,
                        if n == 1 { "" } else { "s" },
                        home
                    )
                }),
                "Delete",
                true,
            )
        }
    };
    let card = dialog_box(t)
        .child(
            div()
                .text_size(TEXT_LG)
                .line_height(px(20.))
                .font_weight(W_MEDIUM)
                .child(crate::i18n::tr_owned(&title)),
        )
        .child(body)
        .child(
            div()
                .pt(px(8.))
                .flex()
                .justify_end()
                .gap(px(8.))
                .child(
                    button("folder-cancel", t, BtnKind::Default, false)
                        .child(tr("Cancel"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(s) = this.session() {
                                s.folder = None;
                            }
                            cx.notify();
                        }))
                        .test_support(),
                )
                .child(
                    button(
                        "folder-ok",
                        t,
                        if danger {
                            BtnKind::Danger
                        } else {
                            BtnKind::Primary
                        },
                        false,
                    )
                    .child(crate::i18n::tr_owned(ok))
                    .on_click(cx.listener(|this, _, _, cx| this.folder_confirm(cx)))
                    .test_support(),
                ),
        );
    Some(
        div()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(t.overlay)
            .child(div().id("folder-dialog").occlude().child(card)),
    )
}

impl SocleApp {
    fn folder_input(
        &mut self,
        value: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui_kit::Entity<InputState> {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(tr("Banking")));
        let value = value.to_owned();
        input.update(cx, |i, cx| {
            i.set_value(value, window, cx);
            i.focus(window, cx);
        });
        // Enter or leaving the field keeps a name; leaving it empty cancels (mockup 37a).
        let sub = cx.subscribe_in(&input, window, |this: &mut SocleApp, _, ev, window, cx| {
            if matches!(ev, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                this.folder_confirm(cx);
                if let Some(s) = this.session()
                    && s.folder.is_none()
                {
                    let f = s.main_focus.clone();
                    window.focus(&f, cx);
                }
            }
        });
        self._subs.push(sub);
        input
    }

    /// Esc in a folder named in place: nothing made, nothing renamed.
    pub fn cancel_folder_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(s) = self.session()
            && matches!(s.folder, Some(FolderDialog::Rename(..)))
        {
            s.folder = None;
            let f = s.main_focus.clone();
            window.focus(&f, cx);
        }
        cx.notify();
    }

    pub fn open_folder_rename(&mut self, id: SpaceId, window: &mut Window, cx: &mut Context<Self>) {
        let name = self
            .session()
            .and_then(|s| s.spaces.iter().find(|x| x.id == id).map(|x| x.name.clone()))
            .unwrap_or_default();
        let input = self.folder_input(&name, window, cx);
        input.update(cx, |i, cx| i.select_all(window, cx));
        if let Some(s) = self.session() {
            s.folder_menu = None;
            s.folder = Some(FolderDialog::Rename(id, input));
        }
        cx.notify();
    }

    pub fn folder_confirm(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let Some(d) = s.folder.take() else { return };
        let r = match &d {
            FolderDialog::Rename(_, input) => {
                let name = input.read(cx).value().trim().to_string();
                // Empty: cancelled (a new folder is not made, a renamed one keeps its name).
                if name.is_empty() {
                    cx.notify();
                    return;
                }
                match &d {
                    FolderDialog::Rename(id, _) => {
                        let old = s
                            .spaces
                            .iter()
                            .find(|x| x.id == *id)
                            .map(|x| x.name.clone());
                        if old.as_deref() == Some(name.as_str()) {
                            cx.notify();
                            return;
                        }
                        if let Some(old) = old {
                            s.remember_folder(crate::app::FolderStep::Renamed(*id, old));
                        }
                        s.vault.rename_space(*id, &name)
                    }
                    FolderDialog::Delete(_) => Ok(()),
                }
            }
            FolderDialog::Delete(id) => {
                let home = contacts_home(s, *id).unwrap_or_else(|| s.vault.home_space());
                // Ctrl+Z makes it again with what was in it (audit of 09/12).
                if let Some(info) = s.spaces.iter().find(|x| x.id == *id).cloned() {
                    s.remember_folder(crate::app::FolderStep::Deleted(info, home));
                }
                s.vault.delete_space(*id, home).map(|_| {
                    if s.contacts_ui.filter == super::contacts::ContactFilter::Folder(*id) {
                        s.contacts_ui.filter = super::contacts::ContactFilter::All;
                    }
                })
            }
        };
        match r {
            Ok(()) => {
                let _ = crate::app::reload(s);
                // Preferences › Vaults shows the personal vault's name: read again.
                s.vault_name = None;
            }
            Err(e) => s.toast = Some(crate::trf!("Not done: {}", e).into()),
        }
        cx.notify();
    }
}

/// The row of a folder named in place (mockups 37a, 37b): the row itself is the field; Esc
/// cancels, Enter or a click elsewhere keeps the name.
pub fn edit_row(
    input: &gpui_kit::Entity<InputState>,
    t: &Tokens,
    cx: &mut Context<SocleApp>,
) -> impl IntoElement {
    div()
        .id("folder-edit")
        .flex()
        .items_center()
        .gap(px(8.))
        .h(CONTROL_MD)
        .pr(px(4.))
        .rounded(RADIUS_MD)
        .bg(t.bg)
        .border_2()
        .border_color(t.focus)
        .pl(px(22.))
        .child(icon("folder", 16., t.text_muted))
        .child(
            div().flex_1().min_w_0().child(
                Input::new(input)
                    .id("folder-name")
                    .appearance(false)
                    .h(px(22.)),
            ),
        )
        // A click anywhere else keeps the name, or cancels when there is none (37a): a click on
        // something that takes no keyboard would not move the focus, so it is caught here.
        .on_mouse_down_out(cx.listener(|this, _, window, cx| {
            this.folder_confirm(cx);
            if let Some(s) = this.session()
                && s.folder.is_none()
            {
                let f = s.main_focus.clone();
                window.focus(&f, cx);
            }
        }))
        .capture_key_down(
            cx.listener(|this, ev: &gpui_kit::KeyDownEvent, window, cx| {
                if ev.keystroke.key == "escape" {
                    cx.stop_propagation();
                    this.cancel_folder_edit(window, cx);
                }
            }),
        )
        .tooltip(tip("Enter or click elsewhere: keep · Esc: cancel"))
        .test_support()
}

impl SocleApp {}

impl SocleApp {
    /// Un autre nom à un dossier de contacts, de l'organisation ou du poste.
    pub(super) fn renommer_dossier(&mut self, id: SpaceId, name: String, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        if s.org_of(id).is_some() {
            self.org_rename_space(id, name, cx);
            return;
        }
        if let Err(e) = s.vault.rename_space(id, &name) {
            s.toast = Some(crate::trf!("Not done: {}", e).into());
        }
        let _ = crate::app::reload(s);
        s.vault_name = None;
        cx.notify();
    }
}

pub(super) fn contacts_home(s: &Session, id: SpaceId) -> Option<SpaceId> {
    let sp = s.spaces.iter().find(|x| x.id == id)?;
    if !sp.for_contacts {
        return None;
    }
    s.spaces
        .iter()
        .find(|x| x.for_contacts && x.kind == cleis_store::SpaceKind::Personal)
        .map(|x| x.id)
}
