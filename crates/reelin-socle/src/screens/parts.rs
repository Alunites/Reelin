//! Locking some parts of Cleis (mockups 63a-63c, D-201): in "Some parts" mode, inactivity, the
//! lock button and its shortcut close the personal parts ticked in Settings › Account ›
//! Locking (My vault, My Library, My contacts, My calendar); the rest of Cleis stays open.
//! A part locked is hidden from the window's lists; Quick Access and autofill list its items with
//! a lock and ask the unlock method before a fill, then not again for a minute.
//!
//! The lock of a part is a lock of the window: the vault stays open (its keys in memory) for
//! Quick Access, autofill and the organizations. Only "All of Cleis" closes the vault.

use crate::app::{CleisApp, Session};
use crate::i18n::tr;
use crate::screens::pin::PinBoxes;
use crate::theme::*;
use crate::ui::*;
use cleis_autofill::Foreground;
use cleis_core::autofill::{Focus, Plan};
use cleis_core::settings::FillMethod;
use cleis_core::{EntryId, SpaceId};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, Entity, SharedString, TestSupportExt, Window, div, px};
use std::time::{Duration, Instant};
use zeroize::Zeroizing;

/// The parts that may lock: key, name, icon, what it holds.
pub const PARTS: [(&str, &str, &str, &str); 4] = [
    ("vault", "My vault", "lock", "Its passwords, cards, notes"),
    ("library", "My Library", "book", "Personal pages and files"),
    ("contacts", "My contacts", "users", ""),
    (
        "calendar",
        "My calendar",
        "calendar",
        "Events and tasks of My calendar",
    ),
];

/// After a fill from a locked part, Quick Access and autofill ask again only after this.
pub const FILL_GRACE: Duration = Duration::from_secs(60);

/// The unlock card's boxes, made at the next frame (they need the window).
pub struct PartUnlock {
    pub mode: crate::opening::Mode,
    pub pin: Option<PinBoxes>,
    pub password: Option<Entity<InputState>>,
    pub error: Option<SharedString>,
    pub busy: bool,
}

/// What waits for the unlock method: a fill or a copy of an item of a locked part.
pub enum PartWait {
    Fill {
        entry: EntryId,
        fg: Foreground,
        from_quick_access: bool,
        method: Option<FillMethod>,
        custom: Box<dyn FnOnce(Focus) -> Plan + Send + 'static>,
    },
    Copy {
        entry: EntryId,
        text: Zeroizing<String>,
        what: String,
        /// Asked from Quick Access (14/12/2026): the window in front, kept there; the unlock
        /// is asked as for a fill (Hello alone, or the small window), never by Cleis's window.
        fg: Option<Foreground>,
    },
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

    /// Quick Access and autofill fill a locked item without asking (a minute after a fill).
    pub fn fill_free(&self) -> bool {
        self.fill_grace.is_some_and(|t| t > Instant::now())
    }

    /// The Vault shows My vault (or one of its folders): the card takes its place.
    pub fn vault_card_shown(&self) -> bool {
        use crate::app::{Filter, Scope};
        if !self.part_on("vault") || self.part_asking {
            return false;
        }
        match self.filter {
            Filter::Personal => true,
            Filter::Space(sp) => self.org_of(sp).is_none(),
            _ => matches!(self.scope, Scope::Personal),
        }
    }
}

/// The calendar's personal events and tasks taken out of the window while it is locked (read
/// again from the vault when it opens).
pub fn stash_work(s: &mut Session) {
    if !s.part_on("calendar") {
        return;
    }
    let keep_e: Vec<_> = std::mem::take(&mut s.agenda.events)
        .into_iter()
        .filter(|e| s.org_of(e.space).is_some())
        .collect();
    let keep_t: Vec<_> = std::mem::take(&mut s.agenda.tasks)
        .into_iter()
        .filter(|k| s.org_of(k.space).is_some())
        .collect();
    s.agenda.events = keep_e;
    s.agenda.tasks = keep_t;
}

impl CleisApp {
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
        self.flush_edits(cx);
        let Some(s) = self.session() else { return };
        if s.parts_locked {
            return;
        }
        s.parts_locked = true;
        s.part_unlock = None;
        s.fill_grace = None;
        if s.selected_entry()
            .is_some_and(|e| s.hides("vault", e.space))
        {
            s.selected = None;
        }
        stash_work(s);
        s.refilter();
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
            let sub = cx.subscribe_in(&i, window, |this: &mut CleisApp, _, ev, window, cx| {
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

    /// [`CleisApp::unlock_parts`], from anywhere (the small window of a fill, 68b).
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
            .map(|p| Zeroizing::new(p.read(cx).value().to_string()));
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
                // Windows Hello / Touch ID asked alone for a fill (68a): refused or cancelled,
                // nothing is filled and nothing stays waiting.
                Err(_)
                    if mode == crate::opening::Mode::Hello
                        && app.fill_popup.is_none()
                        && matches!(
                            app.part_wait,
                            Some(PartWait::Fill { .. } | PartWait::Copy { fg: Some(_), .. })
                        ) =>
                {
                    if let Some(s) = app.session() {
                        s.part_unlock = None;
                    }
                    app.cancel_part_wait(cx);
                }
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

    /// The unlock method was right: a fill or copy waiting goes on (the parts stay locked, no
    /// question for a minute); otherwise the parts open.
    pub fn parts_opened(&mut self, cx: &mut Context<Self>) {
        self.close_fill_popup(cx);
        let wait = self.part_wait.take();
        let Some(s) = self.session() else { return };
        s.part_unlock = None;
        s.part_asking = false;
        match wait {
            Some(w) => {
                s.fill_grace = Some(Instant::now() + FILL_GRACE);
                match w {
                    PartWait::Fill {
                        entry,
                        fg,
                        from_quick_access,
                        method,
                        custom,
                    } => self.start_fill_with(entry, fg, from_quick_access, method, custom, cx),
                    PartWait::Copy {
                        entry, text, what, ..
                    } => self.copy_of(entry, text.to_string(), &what, cx),
                }
            }
            None => {
                s.parts_locked = false;
                s.fill_grace = None;
                if s.agenda.loaded {
                    super::agenda_org::reload(s);
                }
                s.refilter();
            }
        }
        cx.notify();
    }

    /// Quick Access or autofill chose an item of a locked part: the window comes forward with
    /// the unlock card, the action waits for it.
    pub fn ask_part(&mut self, wait: PartWait, cx: &mut Context<Self>) {
        // A fill (09/12/2026, mockups 68a, 68b): Cleis stays where it is; Windows Hello /
        // Touch ID asks alone, a PIN or the password in a small window over the app filled.
        let fill_fg = match &wait {
            PartWait::Fill { fg, .. } => Some(fg.clone()),
            PartWait::Copy { fg, .. } => fg.clone(),
        };
        self.part_wait = Some(wait);
        if let Some(s) = self.session() {
            s.part_unlock = None;
            s.part_asking = true;
        }
        let mode = crate::opening::mode(&self.path);
        match (fill_fg, mode) {
            (Some(_), crate::opening::Mode::Nothing) => self.parts_opened(cx),
            (Some(_), crate::opening::Mode::Hello) => {
                if let Some(s) = self.session() {
                    s.part_unlock = Some(PartUnlock {
                        mode,
                        pin: None,
                        password: None,
                        error: None,
                        busy: false,
                    });
                }
                self.unlock_parts_now(cx);
            }
            (Some(fg), _) => self.open_fill_popup(fg, None, cx),
            (None, _) => self.show_main(cx),
        }
        cx.notify();
    }

    pub fn cancel_part_wait(&mut self, cx: &mut Context<Self>) {
        if self.fill_popup.as_ref().is_some_and(|p| p.whole.is_none()) {
            if let Some(p) = self.fill_popup.as_mut() {
                // Closed below without asking again.
                p.whole = None;
            }
            self.close_fill_popup(cx);
        }
        self.part_wait = None;
        if let Some(s) = self.session() {
            s.part_asking = false;
        }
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
    cx: &mut Context<CleisApp>,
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
    let open = |label: &'static str, cx: &mut Context<CleisApp>| {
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

/// Quick Access or autofill waits for the unlock method: the card over the window.
pub fn dialog(
    app: &CleisApp,
    t: &Tokens,
    window: &Window,
    cx: &mut Context<CleisApp>,
) -> Option<AnyElement> {
    let wait = app.part_wait.as_ref()?;
    let crate::app::Phase::Main(s) = &app.phase else {
        return None;
    };
    let entry = match wait {
        PartWait::Fill { entry, .. } | PartWait::Copy { entry, .. } => *entry,
    };
    let name = s
        .entries
        .iter()
        .find(|e| e.id == entry)
        .map(|e| e.name.clone())
        .unwrap_or_default();
    let title = match wait {
        PartWait::Fill { .. } => crate::trf!("Unlock to fill {}", name),
        PartWait::Copy { .. } => crate::trf!("Unlock to copy {}", name),
    };
    Some(
        scrim(t)
            .child(
                div()
                    .id("part-dialog")
                    .occlude()
                    .relative()
                    .child(card(s, &title, t, window, cx))
                    .child(
                        div().absolute().top(px(8.)).right(px(8.)).child(
                            icon_button("part-cancel", t, "x", true)
                                .tooltip(tip(tr("Cancel")))
                                .on_click(cx.listener(|this, _, _, cx| this.cancel_part_wait(cx)))
                                .test_support(),
                        ),
                    )
                    .test_support(),
            )
            .into_any_element(),
    )
}
