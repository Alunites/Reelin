//! A sync place that holds another vault (D-172): this computer started on its own vault, then
//! was connected to an account where a vault already was. Nothing made here: the account's vault
//! is taken at once. Otherwise the person chooses: both merged, the same ones replaced by this
//! computer's, or the account's vault used (this computer's kept in a dated backup).

use crate::app::{CleisApp, Phase};
use crate::i18n::tr;
use crate::theme::*;
use crate::ui::*;
use gpui_kit::TestSupportExt;
use gpui_kit::component::input::InputState;
use gpui_kit::prelude::*;
use gpui_kit::{Context, Div, Entity, SharedString, Window, div, px};
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    /// Everything of both kept.
    Merge,
    /// Both kept; what is the same in both (an item's name, login, address…) is this computer's.
    MergeReplace,
    /// The account's vault on this computer; what was here goes to a dated backup.
    UseOnline,
}

pub struct Ask {
    /// The vault read from the place.
    pub copy: PathBuf,
    /// Where it is, as shown ("Google Drive").
    pub place: String,
    /// Nothing made on this computer yet: taken without asking.
    pub empty: bool,
    pub choice: Choice,
    /// The account vault's master password, or its recovery key when it has no password and no
    /// account key (merges open it here).
    pub password: Option<Entity<InputState>>,
    /// The online vault has a master password (01/12/2026: one without opens with the key kept
    /// beside it in the account, D-96, or its recovery key).
    pub has_password: bool,
    /// The account key found beside a vault without a password.
    pub account_key: Option<crate::remote::AccountKey>,
    /// The account key is being looked for at the place.
    pub looking: bool,
    pub error: Option<SharedString>,
    pub busy: bool,
    /// `empty`: already under way.
    pub started: bool,
}

/// The message a sync gives when the other copy is another vault.
pub fn is_other_vault(err: &str) -> bool {
    err == cleis_store::StoreError::OtherVault.to_string()
}

pub fn dialog(app: &CleisApp, t: &Tokens, cx: &mut Context<CleisApp>) -> Option<Div> {
    let Phase::Main(s) = &app.phase else {
        return None;
    };
    let a = s.other_vault.as_ref()?;
    if a.empty {
        return None;
    }
    let option = |id: &'static str, c: Choice, label: &'static str, hint: &'static str| {
        let on = a.choice == c;
        div()
            .id(id)
            .p(px(10.))
            .flex()
            .items_center()
            .gap(px(10.))
            .rounded(RADIUS_MD)
            .border_1()
            .border_color(if on { t.accent_text } else { t.line })
            .bg(if on {
                t.accent_soft
            } else {
                gpui_kit::transparent_black()
            })
            .cursor_pointer()
            .child(
                div()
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
            // D-183: a long choice wraps inside its box (French ran out of the dialog).
            .child(div().flex_1().min_w_0().child(tr(label)))
            .tooltip(tip(tr(hint)))
            .on_click(cx.listener(move |this, _, _, cx| {
                if let Some(s) = this.session()
                    && let Some(a) = s.other_vault.as_mut()
                {
                    a.choice = c;
                    a.error = None;
                }
                cx.notify();
            }))
            .test_support()
    };
    let merging = a.choice != Choice::UseOnline;
    // What opens the online vault here: its password, else the key kept in the account (nothing
    // to type), else its recovery key.
    let needs = needs_typing(a);
    let label = if a.has_password {
        "Master password of the online vault"
    } else {
        "Recovery key of the online vault"
    };
    let _ = merging;
    let card = dialog_box(t)
        .w(px(460.))
        .child(
            div()
                .text_size(TEXT_LG)
                .line_height(px(20.))
                .font_weight(W_MEDIUM)
                .child(crate::trf!("{} already holds a vault", a.place)),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(option(
                    "ov-merge",
                    Choice::Merge,
                    "Merge both vaults",
                    "Everything of both is kept: what is in both twice",
                ))
                .child(option(
                    "ov-replace",
                    Choice::MergeReplace,
                    "Merge, this computer's version replaces the same items",
                    "Items with the same name, login and address, contacts with the same name and e-mail, the same events and tasks: this computer's are kept",
                ))
                .child(option(
                    "ov-online",
                    Choice::UseOnline,
                    "Use the online vault on this computer",
                    "This computer's vault goes to a dated backup (Settings › Sync & backups)",
                )),
        )
        .when_some(a.password.clone().filter(|_| needs), |d, p| {
            d.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(
                        div()
                            .text_size(TEXT_XS)
                            .font_weight(W_MEDIUM)
                            .text_color(t.text_muted)
                            .child(tr(label)),
                    )
                    .child(Input::new(&p).id("ov-password").mask_toggle()),
            )
        })
        .when_some(a.error.clone(), |d, e| {
            d.child(div().text_size(TEXT_SM).text_color(t.danger_text).child(e))
        })
        .child(
            div()
                .pt(px(8.))
                .flex()
                .justify_end()
                .gap(px(8.))
                .child(
                    button("ov-cancel", t, BtnKind::Default, false)
                        .child(tr("Disconnect the place"))
                        .tooltip(tip(tr("Nothing changes on this computer or online")))
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(s) = this.session() {
                                s.other_vault = None;
                            }
                            this.disconnect_sync(cx);
                        }))
                        .test_support(),
                )
                .child(
                    button("ov-go", t, BtnKind::Primary, false)
                        .when(a.busy || a.looking, |b| b.opacity(0.6))
                        .child(if a.busy || a.looking {
                            tr("Working…")
                        } else {
                            tr("Continue")
                        })
                        .on_click(cx.listener(|this, _, window, cx| this.other_vault_go(window, cx)))
                        .test_support(),
                ),
        );
    Some(
        div()
            .absolute()
            .inset_0()
            .occlude()
            .flex()
            .items_center()
            .justify_center()
            .bg(t.overlay)
            .child(div().id("other-vault").occlude().child(card).test_support()),
    )
}

impl CleisApp {
    /// The sync found another vault at the main place.
    pub fn other_vault_found(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        if s.other_vault.is_some() {
            return;
        }
        let Some(copy) = s.sync.place.clone() else {
            return;
        };
        let empty = s.vault.holds_nothing().unwrap_or(false);
        let has_password = cleis_store::LockedVault::open(&copy)
            .and_then(|l| l.has_password())
            .unwrap_or(true);
        // Without a password: the key kept beside it in the account (D-96), if the place is one.
        let remote = s
            .sync
            .remote
            .clone()
            .filter(|_| !has_password)
            .map(|r| (r, s.sync.secret(&s.vault)));
        s.other_vault = Some(Ask {
            copy,
            place: s.sync.provider.name().to_owned(),
            empty,
            choice: Choice::Merge,
            password: None,
            has_password,
            account_key: None,
            looking: remote.is_some(),
            error: None,
            busy: false,
            started: false,
        });
        cx.notify();
        if let Some((place, secret)) = remote {
            let task = cx.background_spawn(async move {
                crate::remote::read_key(&place, &secret).ok().flatten()
            });
            cx.spawn(async move |this, cx| {
                let key = task.await;
                this.update(cx, |this, cx| {
                    if let Some(s) = this.session()
                        && let Some(a) = s.other_vault.as_mut()
                    {
                        a.looking = false;
                        a.account_key = key;
                    }
                    cx.notify();
                })
                .ok();
            })
            .detach();
        }
    }

    /// Its password box (made with the window); a vault with nothing in it takes the account's
    /// vault at once.
    pub fn ensure_other_vault(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let Some(a) = s.other_vault.as_mut() else {
            return;
        };
        // An empty vault here and an online one without a password: the account key opens it
        // (looked for first); without one, its recovery key is asked.
        if a.empty && a.looking {
            return;
        }
        if a.empty && !a.has_password && a.account_key.is_none() {
            a.empty = false;
            a.choice = Choice::UseOnline;
        }
        if a.empty {
            if !a.started {
                a.started = true;
                cx.defer_in(window, |this, window, cx| this.use_online(window, cx));
            }
            return;
        }
        if a.password.is_none() {
            let p = crate::app::password_input(window, cx, "");
            a.password = Some(p);
        }
    }

    pub fn other_vault_go(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let Some(a) = s.other_vault.as_mut() else {
            return;
        };
        if a.busy || a.looking {
            return;
        }
        let typed = a
            .password
            .as_ref()
            .map(|p| p.read(cx).value().trim().to_string())
            .unwrap_or_default();
        if needs_typing(a) && typed.is_empty() {
            a.error = Some(
                tr(if a.has_password {
                    "Type the master password of the online vault"
                } else {
                    "Type the recovery key of the online vault"
                })
                .into(),
            );
            cx.notify();
            return;
        }
        let opener = if a.has_password {
            if typed.is_empty() {
                Opener::Ask
            } else {
                Opener::Password(typed)
            }
        } else if let Some(k) = a.account_key.clone() {
            Opener::Key(k)
        } else {
            Opener::Recovery(typed)
        };
        if a.choice == Choice::UseOnline {
            self.take_online(opener, window, cx);
            return;
        }
        a.busy = true;
        a.error = None;
        let (copy, replace) = (a.copy.clone(), a.choice == Choice::MergeReplace);
        cx.notify();
        let o2 = opener.clone();
        let task = cx.background_spawn(async move { o2.open(&copy) });
        cx.spawn_in(window, async move |this, cx| {
            let online = task.await;
            this.update_in(cx, |this, window, cx| {
                let fail = |this: &mut CleisApp, msg: SharedString, cx: &mut Context<CleisApp>| {
                    if let Some(s) = this.session()
                        && let Some(a) = s.other_vault.as_mut()
                    {
                        a.busy = false;
                        a.error = Some(msg);
                    }
                    cx.notify();
                };
                let mut online = match online {
                    Ok(v) => v,
                    Err(e) => return fail(this, e, cx),
                };
                let Some(s) = this.session() else { return };
                if let Err(e) = online.import_from(&s.vault, replace) {
                    return fail(this, e.to_string().into(), cx);
                }
                drop(online);
                this.take_online(opener, window, cx);
            })
            .ok();
        })
        .detach();
    }

    /// The account's vault, as it is, on this computer (a password asked by the unlock screen;
    /// without one, the account key opens it).
    fn use_online(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let opener = self
            .session()
            .and_then(|s| s.other_vault.as_ref())
            .and_then(|a| a.account_key.clone())
            .map_or(Opener::Ask, Opener::Key);
        self.take_online(opener, window, cx);
    }

    /// The place's vault (merged or not) becomes this computer's: this one backed up, then
    /// replaced; opened at once when its password is known, else the unlock screen asks it.
    fn take_online(&mut self, opener: Opener, window: &mut Window, cx: &mut Context<Self>) {
        self.flush_edits(cx);
        let path = self.path.clone();
        let Some(s) = self.session() else { return };
        let Some(a) = s.other_vault.take() else {
            return;
        };
        if !a.empty {
            let dir = crate::sync::backups_dir(&path);
            let _ = std::fs::create_dir_all(&dir);
            let file = dir.join(format!(
                "vault-{}.cleis",
                crate::sync::stamp(cleis_core::now())
            ));
            if let Err(e) = s.vault.copy_to(&file) {
                s.other_vault = Some(Ask {
                    error: Some(crate::trf!("Not backed up: {}", e).into()),
                    busy: false,
                    ..a
                });
                cx.notify();
                return;
            }
        }
        // The vault closed before its file is replaced; ways of opening it made for the old
        // keys go (PIN, Hello: set again for the new vault).
        let old = self.show_unlock_taking(window, cx);
        drop(old);
        let tmp = path.with_extension("adopt");
        let done = std::fs::copy(&a.copy, &tmp).and_then(|_| std::fs::rename(&tmp, &path));
        crate::opening::forget(&path);
        let place = a.place.clone();
        let has_password = a.has_password;
        if let Phase::Unlock(u) = &mut self.phase {
            u.has_password = has_password;
            u.mode = crate::opening::Mode::Password;
            u.error = Some(match &done {
                Ok(()) if has_password => crate::trf!(
                    "The vault from {} is on this computer: type its master password",
                    place
                )
                .into(),
                Ok(()) => crate::trf!(
                    "The vault from {} is on this computer: type its recovery key",
                    place
                )
                .into(),
                Err(e) => crate::trf!("Not replaced: {}", e).into(),
            });
        }
        cx.notify();
        if done.is_err() {
            return;
        }
        match opener {
            Opener::Ask => {}
            Opener::Password(pw) => {
                if let Phase::Unlock(u) = &mut self.phase {
                    u.password.update(cx, |i, cx| i.set_value(pw, window, cx));
                }
                self.unlock(window, cx);
            }
            // No password: opened with the account key or the recovery key, then this computer
            // opens it with nothing, as a new computer signed in to the account does (D-96);
            // changed in Settings › Account.
            o @ (Opener::Key(_) | Opener::Recovery(_)) => {
                match o.open(&path).and_then(|v| {
                    crate::opening::set_nothing(&path, &v).map_err(SharedString::from)?;
                    Ok(v)
                }) {
                    Ok(v) => self.enter(v, window, cx),
                    Err(e) => {
                        if let Phase::Unlock(u) = &mut self.phase {
                            u.error = Some(e);
                        }
                        cx.notify();
                    }
                }
            }
        }
    }
}

/// What opens the online vault here (01/12/2026).
#[derive(Clone)]
pub enum Opener {
    /// The unlock screen asks for it.
    Ask,
    Password(String),
    /// The key kept beside a vault without a password in the account (D-96).
    Key(crate::remote::AccountKey),
    /// The recovery key of a vault without a password.
    Recovery(String),
}

impl Opener {
    fn open(&self, path: &std::path::Path) -> Result<cleis_store::Vault, SharedString> {
        let wrong = |e: cleis_store::StoreError| -> SharedString {
            match e {
                cleis_store::StoreError::WrongPassword => tr("Wrong password").into(),
                cleis_store::StoreError::WrongRecoveryKey => tr("Wrong recovery key").into(),
                // D-96: no password, no recovery key, no key in this account: only a computer
                // that opens it can give it a password first.
                cleis_store::StoreError::NoRecoveryKey => tr(
                    "This vault has no password nor recovery key: give it a password on a computer that opens it",
                )
                .into(),
                e => crate::i18n::tr_dynamic(&e.to_string()).into(),
            }
        };
        match self {
            Opener::Ask => Err(tr("Type the master password of the online vault").into()),
            Opener::Password(pw) => cleis_store::LockedVault::open(path)
                .and_then(|l| l.unlock(pw))
                .map_err(wrong),
            Opener::Key(k) => k.open(path).map_err(|e| crate::i18n::tr_dynamic(&e).into()),
            Opener::Recovery(text) => cleis_store::LockedVault::open(path)
                .and_then(|l| l.unlock_recovery(text))
                .map_err(wrong),
        }
    }
}

/// Something to type before Continue: the password of a vault that has one (for a merge, or
/// to open it at once), the recovery key of one without a password nor an account key.
fn needs_typing(a: &Ask) -> bool {
    let merging = a.choice != Choice::UseOnline;
    if a.has_password {
        merging
    } else {
        a.account_key.is_none()
    }
}
