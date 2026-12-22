//! Locking some parts (mockups 63a-63c, D-201): in "Some parts" mode, inactivity, the lock
//! button and its shortcut close the personal parts ticked in Settings › Security › Locking (in
//! Reelin, My contacts); the rest stays open. A part locked is hidden from the window's lists.
//!
//! The lock of a part is a lock of the window: the vault stays open (its keys in memory) for the
//! organizations. Only "All" closes the vault.

use crate::app::{Session, SocleApp};
use crate::i18n::tr;
use crate::screens::pin::PinBoxes;
use crate::theme::*;
use crate::ui::*;
use cleis_core::SpaceId;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, Entity, SharedString, TestSupportExt, Window, div, px};

/// The parts that may lock: key, name, icon, what it holds.
pub const PARTS: [(&str, &str, &str, &str); 1] = [("contacts", "My contacts", "users", "")];

/// The unlock card's boxes, made at the next frame (they need the window).
pub struct PartUnlock {
    pub mode: crate::opening::Mode,
    pub pin: Option<PinBoxes>,
    pub password: Option<Entity<InputState>>,
    pub error: Option<SharedString>,
    pub busy: bool,
}

impl Session {
    /// Whether `part` is locked now.
    pub fn part_on(&self, part: &str) -> bool {
        self.parts_locked
            && self.prefs.lock_parts
            && self.prefs.locked_parts.iter().any(|p| p == part)
    }

    /// Whether what lives in `space` is hidden: a personal space of a locked part.
    pub fn hides(&self, part: &str, space: SpaceId) -> bool {
        match self.org_of(space) {
            None => self.part_on(part),
            // Mockup 67a: an organization locked hides its tabs its policy names (all of it
            // without "Tabs"); its Vault and contacts also leave the window (hide_org_entries).
            Some(o) => o.closes(part),
        }
    }
}

impl SocleApp {
    /// Inactivity (`button` false), the lock button, its shortcut, the tray (`button` true):
    /// the parts ticked, or all of Cleis.
    pub fn lock_by(&mut self, button: bool, window: &mut Window, cx: &mut Context<Self>) {
        let parts = self.session().is_some_and(|s| {
            s.prefs.lock_parts
                && !s.prefs.locked_parts.is_empty()
                && !(button && s.prefs.lock_button_all)
                && s.gate.is_none()
        });
        if parts {
            self.lock_parts(cx);
        } else {
            self.lock(window, cx);
        }
    }

    pub fn lock_parts(&mut self, cx: &mut Context<Self>) {
        self.flush_contact_editor(cx);
        let Some(s) = self.session() else { return };
        if s.parts_locked {
            return;
        }
        s.parts_locked = true;
        s.part_unlock = None;
        cx.notify();
    }

    /// The card's boxes, as Cleis opens on this computer.
    pub fn ensure_part_unlock(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let path = self.path.clone();
        let Some(s) = self.session() else { return };
        if !s.parts_locked || s.part_unlock.is_some() {
            return;
        }
        let mode = crate::opening::mode(&path);
        let pin = (mode == crate::opening::Mode::Pin)
            .then(|| crate::opening::pin_info(&path))
            .flatten()
            .map(|i| PinBoxes::new(i.len, cx));
        let password = (mode == crate::opening::Mode::Password).then(|| {
            let i = cx.new(|cx| {
                InputState::new(window, cx)
                    .masked(true)
                    .placeholder(tr("Master password"))
            });
            let sub = cx.subscribe_in(&i, window, |this: &mut SocleApp, _, ev, window, cx| {
                if matches!(ev, InputEvent::PressEnter { .. }) {
                    this.unlock_parts(window, cx);
                }
            });
            self._subs.push(sub);
            i
        });
        if let Some(s) = self.session() {
            s.part_unlock = Some(PartUnlock {
                mode,
                pin,
                password,
                error: None,
                busy: false,
            });
        }
    }

    /// Checks what was given (the PIN, the master password, Windows Hello / Touch ID, or
    /// nothing) off the interface's thread; then opens the parts, or only lets the fill waiting
    /// go (the parts stay locked).
    pub fn unlock_parts(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.unlock_parts_now(cx)
    }

    /// [`SocleApp::unlock_parts`], from anywhere (the small window of a fill, 68b).
    pub fn unlock_parts_now(&mut self, cx: &mut Context<Self>) {
        let path = self.path.clone();
        let mode = crate::opening::mode(&path);
        let Some(s) = self.session() else { return };
        let Some(u) = s.part_unlock.as_mut() else {
            return;
        };
        if u.busy {
            return;
        }
        let pin = u.pin.as_ref().map(|p| p.value.clone());
        let password = u
            .password
            .as_ref()
            .map(|p| zeroize::Zeroizing::new(p.read(cx).value().to_string()));
        if let Some(s) = self.session()
            && let Some(u) = s.part_unlock.as_mut()
        {
            u.busy = true;
            u.error = None;
        }
        cx.notify();
        let demo = self.demo || self.no_shortcuts;
        let task = cx.background_spawn(async move {
            use crate::opening::Mode;
            match mode {
                Mode::Pin => {
                    let pin = pin.unwrap_or_default();
                    if demo && crate::opening::pin_info(&path).is_none() {
                        return Ok(());
                    }
                    crate::opening::open_pin(&path, &pin).map(|_| ()).map_err(|e| match e {
                        crate::opening::PinError::Wrong(n) => {
                            crate::trf!("Wrong PIN · {} tries left", n)
                        }
                        crate::opening::PinError::Locked => {
                            tr("Too many wrong PINs: lock all of Cleis and open it with the master password").to_owned()
                        }
                        crate::opening::PinError::Other(e) => e,
                    })
                }
                Mode::Password => {
                    let pw = password.unwrap_or_default();
                    cleis_store::LockedVault::open(&path)
                        .and_then(|l| l.unlock(&pw))
                        .map(|_| ())
                        .map_err(|_| tr("Wrong password").to_owned())
                }
                Mode::Hello => {
                    if demo {
                        return Ok(());
                    }
                    crate::opening::hello_check()
                }
                Mode::Nothing => Ok(()),
            }
        });
        cx.spawn(async move |this, cx| {
            let r = task.await;
            this.update(cx, |app, cx| match r {
                Ok(()) => app.parts_opened(cx),
                Err(e) => {
                    if let Some(s) = app.session()
                        && let Some(u) = s.part_unlock.as_mut()
                    {
                        u.busy = false;
                        u.error = Some(e.into());
                        if let Some(p) = u.pin.as_mut() {
                            p.clear();
                        }
                    }
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// The unlock method was right: the parts open.
    pub fn parts_opened(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        s.part_unlock = None;
        s.part_asking = false;
        s.parts_locked = false;
        cx.notify();
    }
}

/// The unlock card (mockup 63b): the profile's picture with a lock, the part's name, what
/// opens it.
pub fn card(
    s: &Session,
    title: &str,
    t: &Tokens,
    window: &Window,
    cx: &mut Context<SocleApp>,
) -> AnyElement {
    let p = super::profile::effective(s);
    let u = s.part_unlock.as_ref();
    let mut body = section(t)
        .w(px(340.))
        .items_center()
        .gap(px(10.))
        .child(
            div()
                .relative()
                .child(super::profile::picture(t, &p, 48.))
                .child(
                    div()
                        .absolute()
                        .right(px(-2.))
                        .bottom(px(-2.))
                        .size(px(18.))
                        .rounded_full()
                        .bg(t.surface_raised)
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(icon("lock", 11., t.text_muted)),
                ),
        )
        .child(
            div()
                .text_size(TEXT_LG)
                .font_weight(W_STRONG)
                .child(crate::i18n::tr_owned(title)),
        );
    let busy = u.is_some_and(|u| u.busy);
    let open = |label: &'static str, cx: &mut Context<SocleApp>| {
        button("part-open", t, BtnKind::Primary, false)
            .w_full()
            .when(busy, |d| d.opacity(0.6))
            .child(tr(label))
            .on_click(cx.listener(|this, _, window, cx| this.unlock_parts(window, cx)))
            .test_support()
    };
    match u {
        Some(u) if u.pin.is_some() => {
            let pin = u.pin.as_ref().map(|p| {
                super::pin::boxes(
                    "part-pin",
                    p,
                    t,
                    window,
                    |a| {
                        a.session()
                            .and_then(|s| s.part_unlock.as_mut())
                            .and_then(|u| u.pin.as_mut())
                    },
                    |a, w, cx| a.unlock_parts(w, cx),
                    cx,
                )
            });
            body = body
                .child(
                    div()
                        .text_size(TEXT_SM)
                        .text_color(t.text_muted)
                        .child(tr("Your PIN")),
                )
                .children(pin);
            body = body.child(open("Open", cx));
        }
        Some(u) if u.password.is_some() => {
            if let Some(i) = &u.password {
                body = body.child(
                    div()
                        .w_full()
                        .child(Input::new(i).id("part-password").mask_toggle()),
                );
            }
            body = body.child(open("Open", cx));
        }
        _ => {
            let hello = u.is_some_and(|u| u.mode == crate::opening::Mode::Hello);
            let label = if hello {
                crate::opening::hello_name().unwrap_or("Open")
            } else {
                "Open"
            };
            body = body.child(open(label, cx));
        }
    }
    if let Some(e) = u.and_then(|u| u.error.clone()) {
        body = body.child(
            div()
                .id("part-error")
                .text_size(TEXT_SM)
                .text_color(t.danger_text)
                .child(e)
                .test_support(),
        );
    }
    div()
        .id("part-card")
        .flex_1()
        .h_full()
        .flex()
        .items_center()
        .justify_center()
        .child(body)
        .test_support()
        .into_any_element()
}
