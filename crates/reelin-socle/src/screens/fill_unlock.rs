//! Fill while Cleis is locked (mockups 68a, 68b, 09/12/2026, user's request): Cleis's window
//! no longer comes in front. Windows Hello / Touch ID: the system's prompt alone (see
//! `fill_while_locked` and `ask_part`). PIN or master password: a small window over the app
//! being filled, where Quick Access opens, then the fill. All of Cleis locked (the unlock
//! screen) or only some tabs (the parts' card) take the same window.
//!
//! The window's view draws the app's state (`CleisApp::fill_popup`, the parts' card), so the PIN
//! boxes and the unlock steps are the ones of the main window.

use super::pin::PinBoxes;
use crate::app::{CleisApp, Phase};
use crate::i18n::tr;
use crate::theme::*;
use crate::ui::*;
use cleis_autofill::Foreground;
use cleis_autofill::hotkeys::Shortcut;
use gpui_kit::TestSupportExt;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, AnyWindowHandle, Bounds, Context, Entity, FocusHandle, KeyDownEvent, SharedString,
    Subscription, Window, WindowBounds, WindowKind, WindowOptions, div, px, size,
};
use zeroize::Zeroizing;

/// The small window and what it unlocks.
pub struct FillPopup {
    pub handle: Option<AnyWindowHandle>,
    /// All of Cleis locked: the shortcut pressed waits; `None`: a part's card (`part_wait`).
    pub whole: Option<Whole>,
    pub fg: Foreground,
}

/// All of Cleis locked: the shortcut pressed and the boxes of this computer's way to open it.
pub struct Whole {
    pub which: Shortcut,
    pub mode: crate::opening::Mode,
    pub password: Option<Entity<InputState>>,
    pub pin: Option<PinBoxes>,
    pub error: Option<SharedString>,
    pub busy: bool,
    /// A wrong password: the box is emptied at the next drawing (it needs the window).
    pub clear: bool,
}

/// The window's view: the app's state, drawn here.
pub struct FillUnlockView {
    app: Entity<CleisApp>,
    focus: FocusHandle,
    closing: bool,
    _subs: Vec<Subscription>,
}

impl FillUnlockView {
    fn new(app: Entity<CleisApp>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let subs = vec![
            cx.observe(&app, |_, _, cx| cx.notify()),
            // Clicked elsewhere: nothing is filled (68b).
            cx.observe_window_activation(window, |this, window, cx| {
                if !window.is_window_active() && !this.closing {
                    this.closing = true;
                    this.app.update(cx, |a, cx| a.cancel_fill_popup(cx));
                }
            }),
        ];
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        // Asked from another app's shortcut: the keyboard comes here (as Quick Access).
        super::quick_access::bring_to_front(window, cx);
        Self {
            app,
            focus,
            closing: false,
            _subs: subs,
        }
    }
}

impl Render for FillUnlockView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = tokens(cx).clone();
        let app = self.app.clone();
        let body = app.update(cx, |a, cx| content(a, &t, window, cx));
        let app = self.app.clone();
        div()
            .id("fill-unlock")
            .size_full()
            .track_focus(&self.focus)
            .bg(t.surface_raised)
            .border_1()
            .border_color(t.line_strong)
            .rounded(RADIUS_LG)
            .text_color(t.text)
            .font_family(FONT)
            .on_key_down(cx.listener(move |this, ev: &KeyDownEvent, _, cx| {
                if ev.keystroke.key == "escape" && !this.closing {
                    this.closing = true;
                    app.update(cx, |a, cx| a.cancel_fill_popup(cx));
                }
            }))
            .child(body)
            .test_support()
    }
}

/// What the window shows: the parts' card, or the boxes of the unlock screen.
fn content(
    app: &mut CleisApp,
    t: &Tokens,
    window: &mut Window,
    cx: &mut Context<CleisApp>,
) -> AnyElement {
    let whole = app.fill_popup.as_ref().is_some_and(|p| p.whole.is_some());
    if !whole {
        app.ensure_part_unlock(window, cx);
        let Phase::Main(s) = &app.phase else {
            return div().into_any_element();
        };
        let name = app
            .part_wait
            .as_ref()
            .map(|w| match w {
                super::parts::PartWait::Fill { entry, .. }
                | super::parts::PartWait::Copy { entry, .. } => *entry,
            })
            .and_then(|e| s.entries.iter().find(|x| x.id == e))
            .map(|e| e.name.clone())
            .unwrap_or_default();
        let title = crate::trf!("Unlock to fill {}", name);
        return div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .child(super::parts::card(s, &title, t, window, cx))
            .into_any_element();
    }
    app.ensure_whole_boxes(window, cx);
    let Some(w) = app.fill_popup.as_ref().and_then(|p| p.whole.as_ref()) else {
        return div().into_any_element();
    };
    let program = app
        .fill_popup
        .as_ref()
        .map(|p| p.fg.context.app_name.clone())
        .filter(|x| !x.is_empty());
    let mut body = div()
        .size_full()
        .p(px(22.))
        .flex()
        .flex_col()
        .gap(px(14.))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(12.))
                .child(
                    div()
                        .size(px(40.))
                        .rounded_full()
                        .bg(t.surface_active)
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(icon("lock", 18., t.text_muted)),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .font_weight(W_STRONG)
                                .text_size(TEXT_MD)
                                .child(tr("Unlock to fill")),
                        )
                        .when_some(program, |d, p| {
                            d.child(div().text_size(TEXT_XS).text_color(t.text_muted).child(p))
                        }),
                ),
        );
    if let Some(p) = &w.pin {
        body = body.child(super::pin::boxes(
            "fill-pin",
            p,
            t,
            window,
            |a| {
                a.fill_popup
                    .as_mut()
                    .and_then(|p| p.whole.as_mut())
                    .and_then(|w| w.pin.as_mut())
            },
            |a, _, cx| a.fill_unlock_submit(cx),
            cx,
        ));
    } else if let Some(i) = &w.password {
        body = body.child(Input::new(i).id("fill-password").mask_toggle());
    }
    if let Some(e) = &w.error {
        body = body.child(
            div()
                .text_size(TEXT_SM)
                .text_color(t.danger_text)
                .child(e.clone()),
        );
    }
    body = body.child(
        div()
            .flex()
            .gap(px(8.))
            .child(
                button("fill-cancel", t, BtnKind::Ghost, false)
                    .flex_1()
                    .child(tr("Cancel"))
                    .on_click(cx.listener(|this, _, _, cx| this.cancel_fill_popup(cx)))
                    .test_support(),
            )
            .child(
                button("fill-open", t, BtnKind::Primary, false)
                    .flex_grow(2.)
                    .when(w.busy, |d| d.opacity(0.6))
                    .child(tr("Open and fill"))
                    .on_click(cx.listener(|this, _, _, cx| this.fill_unlock_submit(cx)))
                    .test_support(),
            ),
    );
    body.into_any_element()
}

/// The small window's height: its title, the password (or the PIN's boxes), the buttons, and
/// the message when there is one.
fn popup_height(pin: bool, message: bool) -> f32 {
    (if pin { 196. } else { 172. }) + if message { 26. } else { 0. }
}

impl CleisApp {
    /// Opens the small window over the app being filled (68b); `whole`: all of Cleis locked,
    /// the shortcut pressed waits.
    pub fn open_fill_popup(
        &mut self,
        fg: Foreground,
        whole: Option<Shortcut>,
        cx: &mut Context<Self>,
    ) {
        let mode = crate::opening::mode(&self.path);
        self.close_fill_popup(cx);
        self.fill_popup = Some(FillPopup {
            handle: None,
            whole: whole.map(|which| Whole {
                which,
                mode,
                password: None,
                pin: (mode == crate::opening::Mode::Pin)
                    .then(|| crate::opening::pin_info(&self.path))
                    .flatten()
                    .map(|i| PinBoxes::new(i.len, cx)),
                error: None,
                busy: false,
                clear: false,
            }),
            fg: fg.clone(),
        });
        let display = fg.monitor.and_then(|m| {
            cx.displays()
                .into_iter()
                .map(|d| d.id())
                .find(|id| u64::from(*id) == m)
        });
        // Audit of 09/12 (point 15): as tall as what it holds (the PIN's boxes are taller than
        // the password's); a message makes it grow (`fill_popup_height`).
        let pin = self
            .fill_popup
            .as_ref()
            .and_then(|p| p.whole.as_ref())
            .is_some_and(|w| w.pin.is_some());
        let bounds = Bounds::centered(display, size(px(400.), px(popup_height(pin, false))), cx);
        let opts = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            display_id: display,
            titlebar: None,
            kind: WindowKind::PopUp,
            focus: true,
            show: true,
            is_movable: false,
            is_resizable: false,
            is_minimizable: false,
            ..Default::default()
        };
        let me = cx.entity();
        // Opened once this update is over: the view reads the app while it draws.
        cx.defer(move |cx| {
            let me2 = me.clone();
            let r = gpui_kit::open_window(opts, cx, move |window, cx| {
                cx.new(|cx| FillUnlockView::new(me2, window, cx))
            });
            me.update(cx, |a, cx| match r {
                Ok((handle, _)) => {
                    if let Some(p) = a.fill_popup.as_mut() {
                        p.handle = Some(handle);
                    }
                }
                Err(e) => {
                    a.fill_popup = None;
                    a.toast(crate::trf!("Not filled: {}", e), cx);
                }
            });
        });
    }

    /// The password's box, made in the small window (a box needs its window).
    fn ensure_whole_boxes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(w) = self.fill_popup.as_mut().and_then(|p| p.whole.as_mut()) else {
            return;
        };
        if w.mode != crate::opening::Mode::Pin && w.password.is_none() {
            let i = cx.new(|cx| {
                InputState::new(window, cx)
                    .masked(true)
                    .placeholder(tr("Master password"))
            });
            i.update(cx, |i, cx| i.focus(window, cx));
            let sub = cx.subscribe_in(&i, window, |this: &mut CleisApp, _, ev, _, cx| {
                if matches!(ev, InputEvent::PressEnter { .. }) {
                    this.fill_unlock_submit(cx);
                }
            });
            self._subs.push(sub);
            w.password = Some(i);
        }
        if w.clear {
            w.clear = false;
            if let Some(i) = &w.password {
                i.update(cx, |i, cx| {
                    i.set_value("", window, cx);
                    i.focus(window, cx);
                });
            }
        }
        if let Some(p) = w.pin.as_ref()
            && !p.focus.is_focused(window)
        {
            window.focus(&p.focus, cx);
        }
    }

    /// Escape, Cancel, or a click elsewhere: nothing is filled.
    pub fn cancel_fill_popup(&mut self, cx: &mut Context<Self>) {
        let part = self.fill_popup.as_ref().is_some_and(|p| p.whole.is_none());
        self.close_fill_popup(cx);
        if part {
            self.cancel_part_wait(cx);
        }
    }

    /// Closes the small window (a Mac hides it first, as Quick Access).
    pub fn close_fill_popup(&mut self, cx: &mut Context<Self>) {
        let Some(p) = self.fill_popup.take() else {
            return;
        };
        let Some(w) = p.handle else { return };
        #[cfg(target_os = "macos")]
        {
            w.update(cx, |_, window, _| {
                if let Some(v) = crate::tray::ns_view_of(window) {
                    cleis_autofill::retire_view(v);
                }
            })
            .ok();
            cx.spawn(async move |_, cx| {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(200))
                    .await;
                cx.update_window(w, |_, window, _| window.remove_window())
                    .ok();
            })
            .detach();
        }
        #[cfg(not(target_os = "macos"))]
        cx.defer(move |cx| {
            w.update(cx, |_, window, _| window.remove_window()).ok();
        });
        cx.notify();
    }

    /// The PIN or the password given (all of Cleis locked): checked off the interface's
    /// thread; right, Cleis opens for this fill (locked again after it), the shortcut's work
    /// goes on in the app filled.
    pub fn fill_unlock_submit(&mut self, cx: &mut Context<Self>) {
        let path = self.path.clone();
        let Some(p) = self.fill_popup.as_mut() else {
            return;
        };
        let fg = p.fg.clone();
        let Some(w) = p.whole.as_mut() else {
            // A part's card: its own Open.
            return self.unlock_parts_now(cx);
        };
        if w.busy {
            return;
        }
        let pin = w.pin.as_ref().map(|p| p.value.clone());
        if pin.as_ref().is_some_and(|x| x.is_empty()) {
            return;
        }
        let password = w
            .password
            .as_ref()
            .map(|i| Zeroizing::new(i.read(cx).value().to_string()));
        if pin.is_none() && password.as_ref().is_none_or(|x| x.is_empty()) {
            return;
        }
        let which = w.which;
        w.busy = true;
        w.error = None;
        cx.notify();
        let Some(main) = self.main_window else { return };
        let task = cx.background_spawn(async move {
            match pin {
                Some(pin) => crate::opening::open_pin(&path, &pin).map_err(|e| match e {
                    crate::opening::PinError::Wrong(n) => {
                        crate::trf!("Wrong PIN · {} tries left", n)
                    }
                    crate::opening::PinError::Locked => {
                        tr("Too many wrong PINs: use the password").to_owned()
                    }
                    crate::opening::PinError::Other(e) => e,
                }),
                None => {
                    let pw = password.unwrap_or_default();
                    cleis_store::LockedVault::open(&path)
                        .and_then(|l| l.unlock(&pw))
                        .map_err(|e| match e {
                            cleis_store::StoreError::WrongPassword => {
                                tr("Wrong password").to_owned()
                            }
                            other => other.to_string(),
                        })
                }
            }
        });
        cx.spawn(async move |this, cx| {
            let r = task.await;
            let _ = cx.update_window(main, |_, window, cx| {
                let _ = this.update(cx, |app, cx| match r {
                    Ok(v) => {
                        app.close_fill_popup(cx);
                        app.enter(v, window, cx);
                        // A verification code at opening (Security): Cleis is shown instead.
                        let gated = matches!(&app.phase, Phase::Main(s) if s.gate.is_some());
                        if gated || !matches!(app.phase, Phase::Main(_)) {
                            app.show_main(cx);
                            return;
                        }
                        app.autofill.relock = true;
                        app.resume_shortcut(which, fg.clone(), cx);
                    }
                    Err(e) => {
                        if let Some(w) = app.fill_popup.as_mut().and_then(|p| p.whole.as_mut()) {
                            w.busy = false;
                            w.clear = true;
                            w.error = Some(e.into());
                            if let Some(p) = w.pin.as_mut() {
                                p.clear();
                            }
                        }
                        let grow = app.fill_popup.as_ref().and_then(|p| {
                            let pin = p.whole.as_ref()?.pin.is_some();
                            Some((p.handle?, popup_height(pin, true)))
                        });
                        if let Some((h, height)) = grow {
                            let _ = cx.update_window(h, |_, window, _| {
                                window.resize(size(px(400.), px(height)))
                            });
                        }
                        cx.notify();
                    }
                });
            });
        })
        .detach();
    }
}
