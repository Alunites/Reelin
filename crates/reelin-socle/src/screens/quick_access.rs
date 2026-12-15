//! Quick Access (screen 17): a small window over the app in front, pre-filtered by what was
//! detected there. Enter fills, Shift+Enter types, Ctrl+C copies the password, Ctrl+Alt+C the
//! 2FA code, Escape closes. It also closes when it loses the focus.

use crate::app::{CleisApp, Phase};
use crate::autofill::standard;
use crate::i18n::tr;
use crate::theme::*;
use crate::ui::*;
use cleis_autofill::Foreground;
use cleis_core::autofill::{self as logic, Reason};
use cleis_core::settings::FillMethod;
use cleis_core::text::{fold, matches};
use cleis_core::totp::Totp;
use cleis_core::{EntryId, now};
use gpui_kit::TestSupportExt;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::prelude::*;
use gpui_kit::{
    Context, Entity, KeyDownEvent, SharedString, Subscription, Task, WeakEntity, Window, div, px,
};
use std::time::Duration;

pub struct QuickAccess {
    app: WeakEntity<CleisApp>,
    fg: Foreground,
    search: Entity<InputState>,
    query: String,
    selected: usize,
    /// The list's scrolling: the selected line kept in view (03/12/2026).
    scroll: gpui_kit::ScrollHandle,
    /// The list's line of each item shown (section titles come between them).
    lines: Vec<usize>,
    /// Closing (a Mac closes it a moment after hiding it).
    closing: bool,
    _subs: Vec<Subscription>,
    _ticker: Task<()>,
}

/// One line of the list.
#[derive(Clone)]
pub struct Item {
    pub id: EntryId,
    pub name: String,
    pub sub: String,
    pub matched: Option<Reason>,
    pub totp: Option<Totp>,
    /// Mockup 63: of a locked part (the unlock method is asked before a fill).
    pub locked: bool,
}

/// Items for the window in front: matches first (by reason), then the others, all filtered
/// by the search text. Public for the end-to-end tests.
pub fn items(app: &CleisApp, fg: &Foreground, query: &str) -> Vec<Item> {
    let Phase::Main(s) = &app.phase else {
        return vec![];
    };
    let ranked = logic::rank(&s.entries, &fg.context);
    let space_name = |e: &cleis_core::Entry| {
        s.spaces
            .iter()
            .find(|sp| sp.id == e.space)
            .map(|sp| crate::i18n::space(&sp.name))
            .unwrap_or_default()
    };
    let item = |e: &cleis_core::Entry, matched| Item {
        id: e.id,
        name: e.name.clone(),
        sub: [e.username.clone(), space_name(e)]
            .into_iter()
            .filter(|x| !x.is_empty())
            .collect::<Vec<_>>()
            .join(" · "),
        matched,
        totp: e.totp.clone(),
        locked: s.hides("vault", e.space) && !s.fill_free(),
    };
    let q = query.trim();
    let keep = |e: &cleis_core::Entry| q.is_empty() || matches(&e.search_text(), q);
    let mut out: Vec<Item> = ranked
        .iter()
        .filter_map(|c| {
            s.entries
                .iter()
                .find(|e| e.id == c.entry)
                .map(|e| (e, c.reason))
        })
        .filter(|(e, _)| keep(e))
        .map(|(e, r)| item(e, Some(r)))
        .collect();
    let mut others: Vec<&cleis_core::Entry> = s
        .entries
        .iter()
        .filter(|e| !ranked.iter().any(|c| c.entry == e.id) && keep(e))
        .collect();
    // With a search, items whose name matches come before those found by their username or
    // website ("example" otherwise lists every example-studio.com login first).
    others.sort_by_key(|e| {
        let by_name = q.is_empty() || matches(&e.name, q);
        (!by_name, !e.favorite, fold(&e.name))
    });
    out.extend(others.into_iter().map(|e| item(e, None)));
    out
}

impl QuickAccess {
    pub fn new(
        app: WeakEntity<CleisApp>,
        fg: Foreground,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder(tr("Search")));
        let subs = vec![
            cx.subscribe_in(&search, window, |this, input, ev: &InputEvent, _, cx| {
                if let InputEvent::Change = ev {
                    this.query = input.read(cx).value().to_string();
                    this.selected = 0;
                    this.scroll.scroll_to_item(0);
                    cx.notify();
                }
            }),
            cx.observe_window_activation(window, |this, window, cx| {
                if !window.is_window_active() {
                    this.close(window, cx);
                }
            }),
        ];
        search.update(cx, |s, cx| s.focus(window, cx));
        // Opened from a shortcut pressed in another app: take the foreground explicitly, or the
        // keys typed next would still go to that app (seen on Windows, 25/11/2026).
        bring_to_front(window, cx);
        // The 2FA codes count down; on a Mac the window also closes when another app is brought
        // in front (a panel is not always told it lost the keyboard, 28/11/2026).
        let ticker = cx.spawn_in(window, async move |this, cx| {
            let mut n = 0u32;
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(250))
                    .await;
                n += 1;
                let gone = if cfg!(target_os = "macos") {
                    cx.background_spawn(async { cleis_autofill::front_program() })
                        .await
                } else {
                    None
                };
                let ok = this.update_in(cx, |this, window, cx| {
                    if let Some(front) = gone
                        && !crate::autofill::is_cleis(&front)
                        && front != this.fg.context.program
                        && !window.is_window_active()
                    {
                        this.close(window, cx);
                        return false;
                    }
                    if n.is_multiple_of(4) {
                        cx.notify();
                    }
                    true
                });
                if !matches!(ok, Ok(true)) {
                    break;
                }
            }
        });
        Self {
            app,
            fg,
            search,
            query: String::new(),
            selected: 0,
            scroll: gpui_kit::ScrollHandle::new(),
            lines: vec![],
            closing: false,
            _subs: subs,
            _ticker: ticker,
        }
    }

    fn list(&self, cx: &Context<Self>) -> Vec<Item> {
        self.app
            .upgrade()
            .map(|a| items(a.read(cx), &self.fg, &self.query))
            .unwrap_or_default()
    }

    pub fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.closing {
            return;
        }
        self.closing = true;
        if let Some(a) = self.app.upgrade() {
            a.update(cx, |a, cx| a.quick_access_closed(cx));
        }
        // Mac: hidden and let go first, closed a moment later (the Touch Bar crash, 28/11/2026).
        #[cfg(target_os = "macos")]
        if let Some(v) = crate::tray::ns_view_of(window) {
            cleis_autofill::retire_view(v);
            cx.spawn_in(window, async move |_, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(200))
                    .await;
                cx.update(|window, _| window.remove_window()).ok();
            })
            .detach();
            return;
        }
        window.remove_window();
    }

    /// Fills the selected item into the window that was in front.
    fn fill(&mut self, method: Option<FillMethod>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(it) = self.list(cx).get(self.selected).cloned() else {
            return;
        };
        let fg = self.fg.clone();
        self.close(window, cx);
        if let Some(a) = self.app.upgrade() {
            a.update(cx, |a, cx| {
                a.start_fill_with(it.id, fg, true, method, standard, cx);
            });
        }
    }

    fn copy(&mut self, totp: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(it) = self.list(cx).get(self.selected).cloned() else {
            return;
        };
        let Some(a) = self.app.upgrade() else { return };
        let (text, what) = {
            let app = a.read(cx);
            let Phase::Main(s) = &app.phase else { return };
            let Some(e) = s.entries.iter().find(|e| e.id == it.id) else {
                return;
            };
            if totp {
                match &e.totp {
                    Some(t) => (t.code_at(now()), "2FA code"),
                    None => return,
                }
            } else {
                (e.password.clone(), "Password")
            }
        };
        let fg = self.fg.clone();
        a.update(cx, |a, cx| a.copy_of_from(it.id, text, what, Some(fg), cx));
        self.close(window, cx);
    }

    /// The selected item scrolled into view; its section title too when it is the first.
    fn reveal(&self) {
        let line = self.lines.get(self.selected).copied().unwrap_or(0);
        let first_of_section = self.selected == 0
            || self
                .lines
                .get(self.selected.wrapping_sub(1))
                .is_some_and(|p| *p + 1 != line);
        self.scroll.scroll_to_item(if first_of_section {
            line.saturating_sub(1)
        } else {
            line
        });
    }

    fn on_key(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let k = &ev.keystroke;
        let m = &k.modifiers;
        let cmd = if cfg!(target_os = "macos") {
            m.platform
        } else {
            m.control
        };
        // Only the items shown can be selected (03/12/2026: the arrows went past the last one).
        let n = self.list(cx).len().min(SHOWN);
        match k.key.as_str() {
            "escape" => self.close(window, cx),
            "down" => {
                self.selected = (self.selected + 1).min(n.saturating_sub(1));
                self.reveal();
                cx.notify();
            }
            "up" => {
                self.selected = self.selected.saturating_sub(1);
                self.reveal();
                cx.notify();
            }
            "enter" if m.shift => self.fill(Some(FillMethod::Type), window, cx),
            "enter" => self.fill(None, window, cx),
            "c" if cmd && m.alt => self.copy(true, window, cx),
            "c" if cmd => self.copy(false, window, cx),
            _ => return,
        }
        cx.stop_propagation();
    }
}

/// The items listed at most (the search narrows them).
const SHOWN: usize = 200;

fn hint(t: &Tokens, ks: &[&str], label: &str) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(6.))
        .text_size(TEXT_SM)
        .text_color(t.text_muted)
        .child(keys(t, ks))
        .child(crate::i18n::tr_owned(label))
}

use gpui_kit::Div;

impl Render for QuickAccess {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = tokens(cx).clone();
        let list = self.list(cx);
        self.selected = self.selected.min(list.len().saturating_sub(1));
        let ctx = &self.fg.context;
        let detected: Option<String> = ctx
            .host()
            .or_else(|| (!ctx.app_name.is_empty()).then(|| ctx.app_name.clone()));
        let tip: SharedString =
            crate::trf!("Detected from the window in front: {}", ctx.program).into();
        let cmd = if cfg!(target_os = "macos") {
            "⌘"
        } else {
            "Ctrl"
        };
        let alt = if cfg!(target_os = "macos") {
            "⌥"
        } else {
            "Alt"
        };

        let mut rows = div()
            .flex()
            .flex_col()
            .gap(px(2.))
            .px(px(8.))
            .pt(px(4.))
            .pb(px(8.));
        let head = |label: &str| {
            div()
                .px(px(8.))
                .pt(px(8.))
                .pb(px(4.))
                .text_size(TEXT_XS)
                .font_weight(W_MEDIUM)
                .text_color(t.text_muted)
                .child(crate::i18n::tr_owned(label))
        };
        // Mockup 48k: the same site, the site's name and the window title share "Most likely",
        // each row saying why in a chip.
        let section = |r: Option<Reason>| match r {
            Some(Reason::Linked) => "Linked to this app",
            Some(Reason::Website) => "Saved for this site",
            Some(Reason::SameSite | Reason::SiteName | Reason::Name) => "Most likely",
            None => "Other",
        };
        let mut last_section: Option<&str> = None;
        let mut line = 0;
        self.lines.clear();
        for (i, it) in list.iter().enumerate().take(SHOWN) {
            let label = section(it.matched);
            if last_section != Some(label) {
                rows = rows.child(head(label));
                last_section = Some(label);
                line += 1;
            }
            self.lines.push(line);
            line += 1;
            let why = match it.matched {
                Some(Reason::SameSite) => {
                    Some(("Same site", "Saved for another address of this site"))
                }
                Some(Reason::SiteName) => {
                    Some(("Name", "The site's name is in its name; no website saved"))
                }
                Some(Reason::Name) => Some(("Title", "Named in the window's title")),
                _ => None,
            };
            let sel = i == self.selected;
            let letter = it.name.chars().next().unwrap_or('?');
            rows = rows.child(
                div()
                    .id(SharedString::from(format!("qa-item-{i}")))
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .h(px(44.))
                    .px(px(8.))
                    .rounded(RADIUS_MD)
                    .cursor_pointer()
                    .when(sel, |d| d.bg(t.selection))
                    .hover(|d| d.bg(t.surface_hover))
                    .child(site_icon(&t, letter, 28.))
                    .when(it.locked, |d| {
                        d.child(
                            div()
                                .id(SharedString::from(format!("qa-lock-{i}")))
                                .tooltip(crate::ui::tip(tr("Locked: asks before filling")))
                                .child(crate::ui::icon("lock", 13., t.text_muted)),
                        )
                    })
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .min_w_0()
                            .flex_1()
                            .child(
                                div()
                                    .font_weight(W_MEDIUM)
                                    .overflow_hidden()
                                    .text_ellipsis()
                                    .whitespace_nowrap()
                                    .child(it.name.clone()),
                            )
                            .child(
                                div()
                                    .text_size(TEXT_SM)
                                    .text_color(t.text_muted)
                                    .overflow_hidden()
                                    .text_ellipsis()
                                    .whitespace_nowrap()
                                    .child(it.sub.clone()),
                            ),
                    )
                    .when_some(why, |d, (label, tip)| {
                        d.child(
                            div()
                                .id(SharedString::from(format!("qa-why-{i}")))
                                .child(chip(&t, Tone::Neutral, crate::i18n::tr(label), false))
                                .tooltip(move |window, cx| {
                                    gpui_kit::component::tooltip::Tooltip::new(crate::i18n::tr(tip))
                                        .build(window, cx)
                                }),
                        )
                    })
                    .when(sel, |d| d.child(hint(&t, &["↵"], "Fill")))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.selected = i;
                        this.fill(None, window, cx);
                    }))
                    .test_support(),
            );
        }
        if list.is_empty() {
            rows = rows.child(
                div()
                    .px(px(8.))
                    .py(px(16.))
                    .text_color(t.text_muted)
                    .child(tr("No item")),
            );
        }

        let totp = list.get(self.selected).and_then(|it| it.totp.clone());
        let foot = div()
            .h(px(40.))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(16.))
            .px(px(16.))
            .border_t_1()
            .border_color(t.line)
            .bg(t.surface)
            .child(hint(&t, &["Shift", "↵"], "Type it"))
            .child(hint(&t, &[cmd, "C"], "Password"))
            .when(totp.is_some(), |d| {
                d.child(hint(&t, &[cmd, alt, "C"], "2FA code"))
            })
            .child(div().flex_1())
            .when_some(totp, |d, totp| {
                let n = now();
                let fraction = totp.remaining(n) as f32 / totp.period.max(1) as f32;
                d.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .font_family(FONT_MONO)
                        .child(totp_ring(&t, fraction))
                        .child(Totp::display(&totp.code_at(n))),
                )
            });

        div()
            .id("quick-access")
            .size_full()
            .flex()
            .flex_col()
            .bg(t.surface_raised)
            .border_1()
            .border_color(t.line_strong)
            .text_color(t.text)
            .text_size(TEXT_MD)
            .font_family(FONT)
            // Whole-pixel line boxes (26/11/2026): a label is exactly centred in its control at any
            // scale (GPUI's default, 1.618 × 13 px, left half pixels to round).
            .line_height(px(18.))
            .capture_key_down(cx.listener(Self::on_key))
            .child(
                div()
                    .h(px(48.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .px(px(16.))
                    .border_b_1()
                    .border_color(t.line)
                    .child(icon("search", 16., t.text_muted))
                    .child(
                        div()
                            .flex_1()
                            .child(Input::new(&self.search).id("qa-search").appearance(false)),
                    )
                    // Its cross, as every search field (01/12/2026).
                    .when(!self.search.read(cx).value().is_empty(), |d| {
                        let st = self.search.clone();
                        d.child(
                            icon_button("qa-search-clear", &t, "x", true)
                                .size(px(20.))
                                .tooltip(crate::ui::tip(tr("Clear (Esc)")))
                                .on_click(move |_, window, cx| {
                                    st.update(cx, |st, cx| {
                                        st.set_value("", window, cx);
                                        cx.emit(gpui_kit::component::input::InputEvent::Change);
                                        st.focus(window, cx);
                                    })
                                }),
                        )
                    })
                    .when_some(detected, |d, label| {
                        d.child(
                            div()
                                .id("qa-context")
                                .tooltip(move |window, cx| {
                                    gpui_kit::component::tooltip::Tooltip::new(tip.clone())
                                        .build(window, cx)
                                })
                                .child(chip(&t, Tone::Auto, label, false)),
                        )
                    }),
            )
            // The lines are the scrolled element's own children: the arrows bring the selected
            // one into view (03/12/2026).
            .child(
                rows.id("qa-list")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll),
            )
            .child(foot)
    }
}

/// Puts the Quick Access window in front with the keyboard. On Windows GPUI's
/// `activate_window` simulates an Alt press that reaches the app in front first: it shows its
/// access keys and keeps the keyboard, so the search got nothing and letters opened that app's
/// menus (seen with Notepad, 25/11/2026). Cleis's own activation is used there instead.
#[cfg(windows)]
pub fn bring_to_front<T: 'static>(window: &mut Window, cx: &mut Context<T>) {
    let Some(hwnd) = crate::tray::hwnd_of(window) else {
        return window.activate_window();
    };
    cx.background_spawn(async move {
        if let Err(e) = cleis_autofill::activate(cleis_autofill::WindowRef(hwnd)) {
            cleis_autofill::log(&crate::trf!("quick access: not in front ({})", e));
        }
    })
    .detach();
}

#[cfg(not(windows))]
pub fn bring_to_front<T: 'static>(window: &mut Window, _: &mut Context<T>) {
    window.activate_window();
}
