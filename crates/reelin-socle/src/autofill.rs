//! Autofill in the app (D-31, screens 16, 17): global shortcuts, Quick Access window, fills
//! running in the background, and the steps kept for the next press (password page, 2FA).

use crate::app::{CleisApp, Phase};
use crate::i18n::tr;
use crate::screens::quick_access::QuickAccess;
use cleis_autofill::hotkeys::{Hotkeys, Shortcut, Status};
use cleis_autofill::{FillError, Foreground, Outcome, Values, WindowRef};
use cleis_core::EntryId;
use cleis_core::autofill::{self as logic, Action, Focus, Plan, PlanOptions};
use cleis_core::settings::FillMethod;
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyWindowHandle, Bounds, Context, Task, WindowBounds, WindowKind, WindowOptions, px, size,
};
use std::time::{Duration, Instant};
use zeroize::Zeroizing;

/// Steps waiting for the next "Fill best match" on the same window.
pub struct Pending {
    pub window: WindowRef,
    pub entry: EntryId,
    /// Steps for the next press (the password page).
    pub actions: Vec<Action>,
    /// Steps for the press after that (the 2FA page).
    pub later: Vec<Action>,
    pub until: Instant,
}

/// How long a pending step stays valid: a password page or a 2FA prompt comes within seconds.
const PENDING_FOR: Duration = Duration::from_secs(120);

#[derive(Default)]
pub struct AutofillState {
    hotkeys: Option<Hotkeys>,
    pub status: Option<[(Shortcut, Status); 2]>,
    pub pending: Option<Pending>,
    pub quick_access: Option<AnyWindowHandle>,
    /// What was asked to the shortcuts last time, to re-register only on change.
    registered: Option<(Option<String>, Option<String>)>,
    _listener: Option<Task<()>>,
    /// Tests and screenshots: fills are recorded here instead of reaching the system.
    pub dry_run: Option<Vec<(EntryId, Option<FillMethod>)>>,
    /// A fill is typing or waiting for a password page: never two at once (0.2.4 fix, two
    /// presses typed the same email into one field, letter by letter in turn).
    pub running: bool,
    /// "Fill best match" pressed during a fill: handled once that fill ends.
    pub queued: Option<Foreground>,
    /// The vault was opened by Windows Hello / Touch ID for this fill only: locked again after.
    pub relock: bool,
}

/// Empty plan: [`CleisApp::start_fill`] then uses the standard sign-in sequence of the item.
pub fn standard(_: Focus) -> Plan {
    Plan {
        now: vec![],
        later: vec![],
    }
}

/// What a fill needs from an item, copied out of the session for the background thread.
struct Job {
    entry: EntryId,
    values: Values,
    has_username: bool,
    has_totp: bool,
}

impl CleisApp {
    /// Registers or releases the shortcuts after unlocking or a change in Settings › Autofill.
    /// Shortcuts stay registered while locked: pressing one then brings the unlock screen.
    /// After unlocking: a Mac without a working Accessibility permission (none yet, or a grant
    /// an update made stale) cannot fill, so Autofill goes off and says why (28/11/2026).
    /// Each start (03/12/2026): Autofill that Cleis turned off comes back once the permission
    /// works, checked again every 3 s for 5 min when it does not yet.
    pub fn check_accessibility(&mut self, cx: &mut Context<Self>) {
        if !self.ax_needed {
            return;
        }
        let Phase::Main(s) = &self.phase else { return };
        let (on, off_by_us) = (s.prefs.autofill.enabled, s.prefs.autofill.ax_off);
        if s.ax_attention || (!on && !off_by_us) {
            return;
        }
        let ok = (self.ax_allowed)();
        match (on, ok) {
            (true, false) => {
                self.update_prefs(
                    |p| {
                        p.autofill.enabled = false;
                        p.autofill.ax_off = true;
                    },
                    cx,
                );
                self.toast_for(
                    tr("Autofill is off: allow Cleis in Accessibility").to_string(),
                    8,
                    cx,
                );
                self.watch_accessibility(cx);
            }
            (false, true) => self.accessibility_granted(cx),
            (false, false) => self.watch_accessibility(cx),
            (true, true) => {}
        }
    }

    pub fn sync_autofill(&mut self, cx: &mut Context<Self>) {
        let Phase::Main(s) = &self.phase else { return };
        let a = &s.prefs.autofill;
        let wanted = if a.enabled {
            (
                a.quick_access.enabled.then(|| a.quick_access.keys.clone()),
                a.fill_best_match
                    .enabled
                    .then(|| a.fill_best_match.keys.clone()),
            )
        } else {
            (None, None)
        };
        if self.autofill.registered.as_ref() == Some(&wanted) {
            return;
        }
        if self.autofill.hotkeys.is_none() {
            match Hotkeys::new() {
                Ok(h) => self.autofill.hotkeys = Some(h),
                Err(e) => {
                    let msg = crate::trf!("Shortcuts unavailable: {}", e);
                    self.autofill.status = Some([
                        (Shortcut::QuickAccess, Status::Unavailable(msg.clone())),
                        (Shortcut::FillBestMatch, Status::Unavailable(msg)),
                    ]);
                    return;
                }
            }
        }
        let Some(h) = self.autofill.hotkeys.as_mut() else {
            return;
        };
        self.autofill.status = Some(h.set(wanted.0.as_deref(), wanted.1.as_deref()));
        self.autofill.registered = Some(wanted);
        let (tx, rx) = async_channel::unbounded::<Shortcut>();
        h.listen(move |s| {
            let _ = tx.send_blocking(s);
        });
        self.autofill._listener = Some(cx.spawn(async move |this, cx| {
            while let Ok(s) = rx.recv().await {
                if this.update(cx, |app, cx| app.on_shortcut(s, cx)).is_err() {
                    break;
                }
            }
        }));
    }

    fn on_shortcut(&mut self, which: Shortcut, cx: &mut Context<Self>) {
        let Some(fg) = cleis_autofill::foreground() else {
            return;
        };
        // Pressed inside Cleis itself: nothing to fill.
        if is_cleis(&fg.context.program) {
            return;
        }
        let Phase::Main(_) = &self.phase else {
            // Locked: Windows Hello / Touch ID opens the vault for this fill only (28/11/2026);
            // a PIN or the password in a small window over the app (mockup 68b, 09/12/2026:
            // Cleis no longer comes in front); otherwise the unlock screen comes.
            if self.fill_while_locked(which, fg.clone(), cx) {
                return;
            }
            let typed = matches!(
                &self.phase,
                Phase::Unlock(u) if !u.recovery
                    && matches!(u.mode, crate::opening::Mode::Pin | crate::opening::Mode::Password)
                    && (u.mode == crate::opening::Mode::Pin || u.has_password)
            );
            if typed {
                self.open_fill_popup(fg, Some(which), cx);
            } else {
                self.show_main(cx);
            }
            return;
        };
        self.dispatch_shortcut(which, fg, cx);
    }

    /// Opened from the small window (68b): the app filled comes back in front, then the
    /// shortcut's work.
    pub fn resume_shortcut(&mut self, which: Shortcut, fg: Foreground, cx: &mut Context<Self>) {
        let w = fg.window;
        cx.spawn(async move |this, cx| {
            let _ = cx
                .background_spawn(async move { cleis_autofill::activate(w) })
                .await;
            this.update(cx, |app, cx| app.dispatch_shortcut(which, fg, cx))
                .ok();
        })
        .detach();
    }

    /// The shortcut's work once the vault is open: the browser's address read when allowed,
    /// then Quick Access or the best match.
    fn dispatch_shortcut(&mut self, which: Shortcut, fg: Foreground, cx: &mut Context<Self>) {
        let Phase::Main(s) = &self.phase else { return };
        // Audit L-3: the organization's policy may forbid reading browser addresses.
        let org_ok = s
            .all_orgs()
            .all(|o| o.policy().is_none_or(|p| p.read_addresses));
        let read_url = fg.context.is_browser() && s.prefs.autofill.match_browser_urls && org_ok;
        cx.spawn(async move |this, cx| {
            let mut fg = fg;
            if read_url {
                let w = fg.window;
                fg.context.url = cx
                    .background_spawn(async move { cleis_autofill::browser_url(w) })
                    .await;
            }
            this.update(cx, |app, cx| match which {
                Shortcut::QuickAccess => app.open_quick_access(fg, cx),
                Shortcut::FillBestMatch => app.fill_best(fg, cx),
            })
            .ok();
        })
        .detach();
    }

    /// Locked, opened by Windows Hello / Touch ID on this computer: the prompt, then the vault
    /// opens for this fill and locks again once it is done (or Quick Access closed). Returns
    /// whether that way was taken.
    pub fn fill_while_locked(
        &mut self,
        which: Shortcut,
        fg: Foreground,
        cx: &mut Context<Self>,
    ) -> bool {
        let Phase::Unlock(u) = &mut self.phase else {
            return false;
        };
        if u.mode != crate::opening::Mode::Hello || u.busy || !crate::opening::hello_available() {
            return false;
        }
        let Some(challenge) = crate::opening::hello_challenge(&self.path) else {
            return false;
        };
        let Some(main) = self.main_window else {
            return false;
        };
        u.busy = true;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let key = cx
                .background_spawn(async move { crate::opening::hello_key(&challenge) })
                .await;
            let _ = cx.update_window(main, |_, window, cx| {
                let _ = this.update(cx, |app, cx| {
                    if let Phase::Unlock(u) = &mut app.phase {
                        u.busy = false;
                    }
                    let vault = key.and_then(|k| crate::opening::open(&app.path, Some(&k)));
                    match vault {
                        Ok(v) => {
                            app.enter(v, window, cx);
                            // A verification code at opening (Security): Cleis is shown instead.
                            let gated = matches!(&app.phase, Phase::Main(s) if s.gate.is_some());
                            if gated || !matches!(app.phase, Phase::Main(_)) {
                                app.show_main(cx);
                                return;
                            }
                            app.autofill.relock = true;
                            // The prompt may have brought Cleis in front: the app filled comes
                            // back first, alone (28/11/2026).
                            let w = fg.window;
                            cx.spawn(async move |this, cx| {
                                let _ = cx
                                    .background_spawn(async move { cleis_autofill::activate(w) })
                                    .await;
                                this.update(cx, |app, cx| app.dispatch_shortcut(which, fg, cx))
                                    .ok();
                            })
                            .detach();
                        }
                        Err(e) => {
                            let msg = crate::i18n::tr_dynamic(&e);
                            if msg != tr("Canceled") {
                                app.toast_for(crate::trf!("Not filled: {}", msg), 6, cx);
                            }
                        }
                    }
                });
            });
        })
        .detach();
        true
    }

    /// The vault opened for one fill while locked locks again (outside the current update: the
    /// window is needed).
    pub fn relock_after_fill(&mut self, cx: &mut Context<Self>) {
        if !self.autofill.relock {
            return;
        }
        let Some(main) = self.main_window else { return };
        // A password page or 2FA step still to fill: kept open until it is due.
        let wait = if self.autofill.pending.is_some() {
            PENDING_FOR
        } else {
            std::time::Duration::ZERO
        };
        cx.spawn(async move |this, cx| {
            if !wait.is_zero() {
                cx.background_executor().timer(wait).await;
            }
            let _ = cx.update_window(main, |_, window, cx| {
                let _ = this.update(cx, |app, cx| {
                    if app.autofill.relock
                        && !app.autofill.running
                        && app.autofill.quick_access.is_none()
                    {
                        app.autofill.relock = false;
                        app.lock(window, cx);
                    }
                });
            });
        })
        .detach();
    }

    fn plan_options(&mut self) -> PlanOptions {
        let a = self
            .session()
            .map(|s| s.prefs.autofill.clone())
            .unwrap_or_default();
        PlanOptions {
            press_enter: a.press_enter,
            totp_after: a.fill_totp_after,
        }
    }

    fn fill_best(&mut self, fg: Foreground, cx: &mut Context<Self>) {
        // A fill still running (waiting for a password page): it stops waiting and keeps its
        // password for this press, which goes on once it has ended.
        if self.autofill.running {
            cleis_autofill::interrupt();
            self.autofill.queued = Some(fg);
            return;
        }
        // A password page or 2FA prompt following a previous fill on this window.
        if let Some(p) = self.autofill.pending.take()
            && p.window == fg.window
            && p.until > Instant::now()
        {
            let (now, later) = (p.actions, p.later);
            let next = move |_| Plan { now, later };
            self.start_fill(p.entry, fg, false, next, cx);
            return;
        }
        let Some(s) = self.session() else { return };
        let ask = s.prefs.autofill.ask_unlinked;
        let ranked = logic::rank(&s.entries, &fg.context);
        match logic::best(&ranked, ask) {
            Some(id) => self.start_fill(id, fg, false, standard, cx),
            None => self.open_quick_access(fg, cx),
        }
    }

    /// Fills `entry` into the window of `fg`. `custom` gives the plan from the focused field;
    /// an empty plan means "the standard sign-in sequence for this item".
    pub fn start_fill(
        &mut self,
        entry: EntryId,
        fg: Foreground,
        from_quick_access: bool,
        custom: impl FnOnce(Focus) -> Plan + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        self.start_fill_with(entry, fg, from_quick_access, None, custom, cx);
    }

    /// [`Self::start_fill`] with the filling method forced (Quick Access: Shift+Enter types).
    pub fn start_fill_with(
        &mut self,
        entry: EntryId,
        fg: Foreground,
        from_quick_access: bool,
        method: Option<FillMethod>,
        custom: impl FnOnce(Focus) -> Plan + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        // Mockup 63: an item of a locked part asks the unlock method first (then not for a minute).
        if let Some(s) = self.session()
            && let Some(e) = s.entries.iter().find(|e| e.id == entry)
            && s.hides("vault", e.space)
            && !s.fill_free()
        {
            self.ask_part(
                crate::screens::parts::PartWait::Fill {
                    entry,
                    fg,
                    from_quick_access,
                    method,
                    custom: Box::new(custom),
                },
                cx,
            );
            return;
        }
        // Audit L-4: the role's "Copy, fill" right; L-3: the policy's filling ways.
        let mut method = method;
        if let Some(s) = self.session()
            && let Some(e) = s.entries.iter().find(|e| e.id == entry)
            && s.is_org_space(e.space)
        {
            if !s.may(e.space, cleis_core::org::Perm::Fill) {
                s.toast = Some(tr("Your role does not allow filling this item").into());
                cx.notify();
                return;
            }
            if let Some(p) = s.org_of(e.space).and_then(|o| o.policy()) {
                let wanted = method.unwrap_or(s.prefs.autofill.method);
                method = Some(allowed_method(wanted, p.fill_fields, p.type_keys));
            }
        }
        if let Some(e) = self
            .session()
            .and_then(|s| s.entries.iter().find(|e| e.id == entry).cloned())
        {
            self.org_report(cleis_core::org::Action::Filled, &e, "", cx);
        }
        if let Some(log) = self.autofill.dry_run.as_mut() {
            log.push((entry, method));
            if from_quick_access {
                self.learn_link(entry, &fg, cx);
            }
            self.relock_after_fill(cx);
            return;
        }
        if self.autofill.running {
            self.toast_for(tr("A fill is already running").to_string(), 4, cx);
            return;
        }
        let o = self.plan_options();
        let Some(s) = self.session() else { return };
        let Some(e) = s.entries.iter().find(|e| e.id == entry) else {
            return;
        };
        // D-113: signed in with another account, no password to type; the username only.
        let sign_in = e.sign_in.as_ref().map(|l| l.label.clone());
        if let Some(l) = &sign_in {
            let empty = e.username.is_empty();
            self.toast_for(
                if empty {
                    crate::trf!("Signs in with {}: nothing to fill", l)
                } else {
                    crate::trf!("Signs in with {}: username filled", l)
                },
                4,
                cx,
            );
            if empty {
                return;
            }
        }
        let Some(s) = self.session() else { return };
        let Some(e) = s.entries.iter().find(|e| e.id == entry) else {
            return;
        };
        let now = cleis_core::now();
        let job = Job {
            entry,
            has_username: !e.username.is_empty(),
            has_totp: e.totp.is_some(),
            values: Values {
                username: Zeroizing::new(e.username.clone()),
                password: Zeroizing::new(e.password.clone()),
                totp: e.totp.as_ref().map(|t| Zeroizing::new(t.code_at(now))),
            },
        };
        let method = method.unwrap_or(s.prefs.autofill.method);
        let speed = s.prefs.autofill.typing_speed;
        let window = fg.window;
        let signed_elsewhere = sign_in.is_some();
        self.autofill.running = true;
        let result = cx.background_spawn(async move {
            let (has_user, has_totp) = (job.has_username, job.has_totp);
            let r = cleis_autofill::fill(window, &job.values, method, speed, move |focus| {
                let p = custom(focus);
                if p.now.is_empty() && p.later.is_empty() && signed_elsewhere {
                    logic::plan_sign_in()
                } else if p.now.is_empty() && p.later.is_empty() {
                    logic::plan(has_user, has_totp, focus, o)
                } else {
                    p
                }
            });
            (job.entry, r)
        });
        cx.spawn(async move |this, cx| {
            let (entry, r) = result.await;
            this.update(cx, |app, cx| {
                app.fill_done(entry, fg, from_quick_access, r, cx)
            })
            .ok();
        })
        .detach();
    }

    fn fill_done(
        &mut self,
        entry: EntryId,
        fg: Foreground,
        from_quick_access: bool,
        r: Result<(Outcome, Vec<Action>), FillError>,
        cx: &mut Context<Self>,
    ) {
        self.autofill.running = false;
        // A press made during this fill goes on only from where this one stopped waiting (the
        // password page); after a complete fill or an error it is dropped, never typed again.
        let queued = self.autofill.queued.take();
        let resume = matches!(r, Ok((Outcome::Waiting(_), _)));
        match r {
            Ok((outcome, later)) => {
                // Stopped before the password (two-page sign-in): the password waits for the
                // next press, the 2FA code for the one after. Done: the 2FA code waits.
                let (actions, later) = match outcome {
                    Outcome::Done => (later, vec![]),
                    Outcome::Waiting(rest) => (rest, later),
                };
                self.autofill.pending = (!actions.is_empty()).then(|| Pending {
                    window: fg.window,
                    entry,
                    actions,
                    later,
                    until: Instant::now() + PENDING_FOR,
                });
                if from_quick_access {
                    self.learn_link(entry, &fg, cx);
                }
            }
            Err(e) => {
                self.autofill.pending = None;
                self.toast_for(crate::trf!("Not filled: {}", e), 10, cx);
            }
        }
        if let Some(fg) = queued
            && resume
        {
            self.fill_best(fg, cx);
        }
        self.relock_after_fill(cx);
    }

    /// First fill of a desktop app from Quick Access links it to the item (screen 16).
    ///
    /// D-177 (several accounts): an app may be linked to several items. Once one is linked,
    /// another is linked when it matches the app by itself (its name in the window's title,
    /// its website) or looks like the linked ones (same name, same website; 01/12/2026: the
    /// other "Riot - EU" accounts were never linked): an unrelated item found by a search is
    /// filled, not linked behind the user's back. With several linked, "Fill best match" opens
    /// Quick Access with them first.
    fn learn_link(&mut self, entry: EntryId, fg: &Foreground, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let program = &fg.context.program;
        let linked_before = s.entries.iter().any(|e| {
            e.linked_apps
                .iter()
                .any(|l| l.program.eq_ignore_ascii_case(program))
        });
        if linked_before
            && !logic::rank(&s.entries, &fg.context)
                .iter()
                .any(|c| c.entry == entry)
            && !s
                .entries
                .iter()
                .find(|e| e.id == entry)
                .is_some_and(|e| logic::like_linked(&s.entries, e, program))
        {
            return;
        }
        let Some(e) = s.entries.iter_mut().find(|e| e.id == entry) else {
            return;
        };
        if logic::learn_link(e, &fg.context) {
            e.touch(None);
            if let Err(err) = s.vault.put_entry(e) {
                s.toast = Some(crate::trf!("Link not saved: {}", err).into());
            } else if linked_before {
                let app = e
                    .linked_apps
                    .last()
                    .map(|l| l.display_name.clone())
                    .unwrap_or_default();
                s.toast = Some(crate::trf!("{} is another account of {}", e.name, app).into());
            }
            cx.notify();
        }
    }

    pub fn unlink_app(&mut self, entry: EntryId, program: String, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        // 15/12/2026 (Ctrl+Z gaps): a learnt link taken off comes back with Ctrl+Z.
        s.remember_entries(&[entry]);
        let Some(e) = s.entries.iter_mut().find(|e| e.id == entry) else {
            return;
        };
        e.linked_apps
            .retain(|l| !l.program.eq_ignore_ascii_case(&program));
        e.touch(None);
        if let Err(err) = s.vault.put_entry(e) {
            s.toast = Some(crate::trf!("Not saved: {}", err).into());
        }
        cx.notify();
    }

    pub fn open_quick_access(&mut self, fg: Foreground, cx: &mut Context<Self>) {
        if let Some(w) = self.autofill.quick_access.take() {
            // Mac: hidden and let go first, closed a moment later (Touch Bar, 28/11/2026).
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
            w.update(cx, |_, window, _| window.remove_window()).ok();
        }
        let me = cx.entity().downgrade();
        // On the screen of the window being filled, not always the main one.
        let display = fg.monitor.and_then(|m| {
            cx.displays()
                .into_iter()
                .map(|d| d.id())
                .find(|id| u64::from(*id) == m)
        });
        let bounds = Bounds::centered(display, size(px(600.), px(420.)), cx);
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
        // Opened once this update is over: Quick Access reads the app while it draws.
        cx.defer(move |cx| {
            let me2 = me.clone();
            let r = gpui_kit::open_window(opts, cx, move |window, cx| {
                cx.new(|cx| QuickAccess::new(me2, fg, window, cx))
            });
            me.update(cx, |a, cx| match r {
                Ok((handle, _)) => {
                    // Quick Access comes in front alone (it takes the keyboard itself): Cleis's
                    // main window stays where it is (28/11/2026: both came forward).
                    a.autofill.quick_access = Some(handle);
                }
                Err(e) => a.toast(crate::trf!("Quick Access unavailable: {}", e), cx),
            })
            .ok();
        });
    }

    /// Called by Quick Access when it closes (fill chosen, Escape, or lost focus). Opened while
    /// locked, the vault locks again unless a fill starts (checked after this update).
    pub fn quick_access_closed(&mut self, cx: &mut Context<Self>) {
        self.autofill.quick_access = None;
        self.relock_after_fill(cx);
    }
}

/// Cleis itself in front: `cleis.exe` on Windows, its bundle id on a Mac.
pub fn is_cleis(program: &str) -> bool {
    program.starts_with("cleis") || program == "studio.matv.cleis"
}

/// The filling way the organization allows, closest to the one wanted: filling fields through
/// accessibility (`Automatic`), typing keys (`Type`), or pasting (always allowed).
pub fn allowed_method(wanted: FillMethod, fill_fields: bool, type_keys: bool) -> FillMethod {
    match wanted {
        FillMethod::Automatic if fill_fields => FillMethod::Automatic,
        FillMethod::Automatic | FillMethod::Type if type_keys => FillMethod::Type,
        FillMethod::Type if fill_fields => FillMethod::Automatic,
        _ => FillMethod::Paste,
    }
}

#[cfg(test)]
mod policy_tests {
    use super::*;

    #[test]
    fn methods_follow_the_policy() {
        use FillMethod::*;
        assert_eq!(allowed_method(Automatic, true, true), Automatic);
        assert_eq!(allowed_method(Automatic, false, true), Type);
        assert_eq!(allowed_method(Type, true, false), Automatic);
        assert_eq!(allowed_method(Type, false, false), Paste);
        assert_eq!(allowed_method(Paste, true, true), Paste);
    }
}
