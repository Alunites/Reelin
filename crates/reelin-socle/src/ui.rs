//! Charter components (design/maquettes/css/ui.css) built from GPUI primitives.

use crate::theme::*;
use gpui_kit::TestSupportExt;
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Div, ElementId, FontWeight, Hsla, MouseButton, MouseMoveEvent, SharedString,
    Stateful, Window, WindowControlArea, div, px, svg,
};

pub const W_REGULAR: FontWeight = FontWeight(400.);
pub const W_MEDIUM: FontWeight = FontWeight(500.);
pub const W_STRONG: FontWeight = FontWeight(600.);

pub fn icon(name: &str, size: f32, color: Hsla) -> impl IntoElement {
    svg()
        .path(SharedString::from(format!("icons/{name}.svg")))
        .size(px(size))
        .flex_none()
        .text_color(color)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum BtnKind {
    Default,
    Primary,
    Ghost,
    DangerGhost,
    /// Only inside a confirmation (charter §6).
    Danger,
}

/// `.btn`: 28 px, radius 6, medium weight; `small` = 24 px.
pub fn button(id: impl Into<ElementId>, t: &Tokens, kind: BtnKind, small: bool) -> Stateful<Div> {
    // Hover lightens towards the text colour (darkens in the light theme), pressing goes towards
    // the page: seen on any accent (27/11/2026: 92 % opacity only darkened the bronze slightly).
    let lift = |c: Hsla, p: f32| -> Hsla { crate::theme::mix(c.into(), t.text.into(), p).into() };
    let (bg, border, fg, hover) = match kind {
        BtnKind::Default => (t.surface_raised, t.line_strong, t.text, t.surface_hover),
        BtnKind::Primary => (t.primary, t.primary, t.primary_ink, lift(t.primary, 0.82)),
        BtnKind::Ghost => (
            Hsla::transparent_black(),
            Hsla::transparent_black(),
            t.text_muted,
            t.surface_hover,
        ),
        BtnKind::DangerGhost => (
            Hsla::transparent_black(),
            Hsla::transparent_black(),
            t.danger_text,
            t.danger_bg,
        ),
        BtnKind::Danger => (
            t.danger_solid,
            t.danger_solid,
            gpui_kit::white(),
            lift(t.danger_solid, 0.86),
        ),
    };
    let press: Hsla = match kind {
        BtnKind::Primary | BtnKind::Danger => {
            crate::theme::mix(bg.into(), t.bg.into(), 0.78).into()
        }
        _ => t.surface_active,
    };
    let hover_border = match kind {
        BtnKind::Default => t.text_faint,
        BtnKind::Primary | BtnKind::Danger => hover,
        _ => border,
    };
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        // D-183: a button's label stays on one line (« Toute la journée » broke in two).
        .whitespace_nowrap()
        .gap(px(6.))
        .h(if small { CONTROL_SM } else { CONTROL_MD })
        .px(px(if small { 8. } else { 12. }))
        .rounded(RADIUS_MD)
        .border_1()
        .border_color(border)
        .bg(bg)
        .text_color(fg)
        .text_size(if small { TEXT_SM } else { TEXT_MD })
        .font_weight(W_MEDIUM)
        .whitespace_nowrap()
        .cursor_pointer()
        .hover(move |s| s.bg(hover).border_color(hover_border))
        .active(move |s| {
            let s = s.bg(press);
            if matches!(kind, BtnKind::Primary | BtnKind::Danger) {
                s.border_color(press)
            } else {
                s
            }
        })
}

/// `.icon-btn`: square, transparent, muted icon.
pub fn icon_button(id: impl Into<ElementId>, t: &Tokens, name: &str, small: bool) -> Stateful<Div> {
    let size = if small { CONTROL_SM } else { CONTROL_MD };
    let hover = t.surface_hover;
    let text = t.text;
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(size)
        .rounded(RADIUS_MD)
        .cursor_pointer()
        .text_color(t.text_muted)
        .hover(move |s| s.bg(hover).text_color(text))
        .child(icon(name, 16., t.text_muted))
}

/// Mockups 81: the "⋯" shown on a row under the pointer: 22 px, rounded, its own fill under
/// the pointer.
pub fn hover_more(id: impl Into<ElementId>, t: &Tokens) -> Stateful<Div> {
    let (fill, text) = (t.surface_active, t.text);
    div()
        .id(id)
        .size(px(22.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(RADIUS_ROW)
        .cursor_pointer()
        .hover(move |d| d.bg(fill).text_color(text))
        .child(icon("more", 14., t.text_muted))
}

/// A button inside a table cell (copy, open the site; mockup 46d): on a highlighted row its hover
/// has to read, so a darker fill and the icon brightened; no outline, no colour.
pub fn cell_button(id: impl Into<SharedString>, t: &Tokens, name: &str) -> Stateful<Div> {
    let id: SharedString = id.into();
    let (fill, bright) = (t.surface_active, t.text);
    div()
        .id(id.clone())
        .group(id.clone())
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(CONTROL_SM)
        .rounded(RADIUS_MD)
        .cursor_pointer()
        .hover(move |s| s.bg(fill))
        .child(
            svg()
                .path(SharedString::from(format!("icons/{name}.svg")))
                .size(px(16.))
                .flex_none()
                .text_color(t.text_muted)
                .group_hover(id, move |s| s.text_color(bright)),
        )
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Neutral,
    Ok,
    Warn,
    Danger,
    Set,
    Auto,
}

/// `.chip`: 20 px, xs text, tinted by functional colour.
pub fn chip(t: &Tokens, tone: Tone, label: impl Into<SharedString>, dot: bool) -> Div {
    let (fg, bg) = match tone {
        Tone::Neutral => (t.text_muted, t.surface_active),
        Tone::Ok => (t.success_text, t.success_text.opacity(0.14)),
        Tone::Warn => (t.warning_text, t.warning_bg),
        Tone::Danger => (t.danger_text, t.danger_bg),
        Tone::Set => (t.set_text, t.set_bg),
        Tone::Auto => (t.auto_text, t.auto_bg),
    };
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(5.))
        .h(px(20.))
        .px(px(8.))
        .rounded(RADIUS_SM)
        .bg(bg)
        .text_color(fg)
        .text_size(TEXT_XS)
        .font_weight(W_MEDIUM)
        .whitespace_nowrap()
        .when(dot, |d| d.child(div().size(px(6.)).rounded_full().bg(fg)))
        .child(crate::i18n::tr_owned(&label.into()))
}

/// Text and background of a sign-in label's colour (D-113): a charter colour by name, or one's
/// own `#rrggbb` (text in that colour on a tint of it; darker on the light theme).
pub fn label_colors(t: &Tokens, color: &str) -> (Hsla, Hsla) {
    match color {
        "set" => (t.set_text, t.set_bg),
        "auto" => (t.auto_text, t.auto_bg),
        "ok" => (t.success_text, t.success_text.opacity(0.14)),
        "warn" => (t.warning_text, t.warning_bg),
        "danger" => (t.danger_text, t.danger_bg),
        hex => match crate::theme::parse_hex(hex) {
            Some(c) => {
                let mut fg: Hsla = c.into();
                if t.mode == crate::theme::Mode::Light {
                    fg.l = fg.l.min(0.42);
                } else {
                    fg.l = fg.l.max(0.62);
                }
                (fg, Hsla::from(c).opacity(0.16))
            }
            None => (t.text_muted, t.surface_active),
        },
    }
}

/// A sign-in label (D-113, mockup 50b): the chip in the password's place, its link icon first.
pub fn sign_in_chip(t: &Tokens, l: &cleis_core::SignIn) -> Div {
    let (fg, bg) = label_colors(t, &l.color);
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(4.))
        .h(px(20.))
        .px(px(6.))
        .max_w(px(150.))
        .rounded(RADIUS_SM)
        .bg(bg)
        .text_color(fg)
        .text_size(TEXT_XS)
        .font_weight(W_MEDIUM)
        .whitespace_nowrap()
        .overflow_hidden()
        .child(icon("link", 11., fg))
        .child(
            div()
                .overflow_hidden()
                .text_ellipsis()
                .child(l.label.clone()),
        )
}

/// `.switch`: flat track with a thin handle (charter §6).
pub fn switch(id: impl Into<ElementId>, t: &Tokens, on: bool) -> Stateful<Div> {
    let track = div()
        .absolute()
        .left_0()
        .right_0()
        .top(px(if on { 6. } else { 7. }))
        .h(px(if on { 4. } else { 2. }))
        .rounded(px(2.))
        .bg(if on { t.primary } else { t.range_track_bg });
    let handle = if on {
        div()
            .absolute()
            .right_0()
            .top(px(1.))
            .w(px(3.))
            .h(px(14.))
            .rounded_full()
            .bg(gpui_kit::white())
            .border_1()
            .border_color(t.overlay)
    } else {
        div()
            .absolute()
            .left_0()
            .top(px(5.))
            .w(px(12.))
            .h(px(6.))
            .rounded_full()
            .bg(t.text_faint)
    };
    div()
        .id(id)
        .relative()
        .w(px(26.))
        .h(px(16.))
        .flex_none()
        .cursor_pointer()
        .child(track)
        // The handle slides to its side when the switch changes (120 ms).
        .child({
            use gpui_kit::AnimationExt;
            handle.with_animation(
                if on { "sw-on" } else { "sw-off" },
                gpui_kit::Animation::new(std::time::Duration::from_millis(TOGGLE_MS))
                    .with_easing(gpui_kit::ease_out_quint()),
                move |d, v| {
                    let away = px((1. - v) * 10.);
                    if on { d.right(away) } else { d.left(away) }
                },
            )
        })
}

/// `.section`: raised card with title and rows.
pub fn section(t: &Tokens) -> Div {
    let d = div()
        .flex()
        .flex_col()
        .gap(px(12.))
        .px(px(20.))
        .py(px(16.))
        .bg(t.surface_raised)
        .border_1()
        .border_color(t.line)
        .rounded(RADIUS_LG);
    match subs::open_slot() {
        Some(slot) => d.relative().child(subs::mark(slot, t.accent_text)),
        None => d,
    }
}

/// A page's title in Settings (lot 74, D-249): pages merged into one (Security, People…) draw
/// their own heads; the first takes the name shown in the navigation, the next ones become the
/// page's parts (a smaller title).
pub fn page_heading(title: &str) -> Div {
    let (n, over) = MERGED.with(|m| {
        let mut m = m.borrow_mut();
        let n = m.1;
        m.1 += 1;
        (n, m.0.clone())
    });
    let text: SharedString = match (n, over) {
        (0, Some(o)) => o.into(),
        _ => crate::i18n::tr_owned(title).into(),
    };
    // A part's head is the sub-section of its cards (request of 15/12/2026, 11:21).
    if n > 0
        && let Some(slot) = subs::head_slot(title)
    {
        return div()
            .relative()
            .pt(px(12.))
            .text_size(TEXT_LG)
            .line_height(px(24.))
            .font_weight(W_STRONG)
            .child(text)
            .child(subs::mark(slot, gpui_kit::transparent_black()));
    }
    if n == 0 {
        div()
            .text_size(TEXT_XL)
            .line_height(px(26.))
            .font_weight(W_STRONG)
            .child(text)
    } else {
        div()
            .pt(px(12.))
            .text_size(TEXT_LG)
            .line_height(px(24.))
            .font_weight(W_STRONG)
            .child(text)
    }
}

thread_local! {
    static MERGED: std::cell::RefCell<(Option<String>, usize)> =
        const { std::cell::RefCell::new((None, 0)) };
}

/// Begins a Settings page: its shown name replaces the first head (`page_heading`).
pub fn begin_page(shown: Option<String>) {
    MERGED.with(|m| *m.borrow_mut() = (shown, 0));
}

/// Two settings cards side by side, each half the width and the same height (lot 74, D-249:
/// shorter pages; remark of 11/12 16:54: never one card shorter than the other).
pub fn two(a: Div, b: Div) -> Div {
    div()
        .flex()
        .items_stretch()
        .gap(px(16.))
        .child(a.flex_1().min_w_0())
        .child(b.flex_1().min_w_0())
}

pub fn section_title(t: &Tokens, title: &str) -> Div {
    subs::name_slot(title);
    // Mockup 75a: the card's title takes the icon of its sub-section.
    div()
        .flex()
        .items_center()
        .gap(px(8.))
        .text_size(TEXT_LG)
        .line_height(px(20.))
        .font_weight(W_MEDIUM)
        .text_color(t.text)
        .child(icon(sub_icon(title), 15., t.text_muted))
        .child(crate::i18n::tr_owned(title))
}

/// The icon of a settings sub-section, by its title (mockup 75a); a card of its own gets a
/// plain dot of a square.
pub fn sub_icon(title: &str) -> &'static str {
    let title = crate::i18n::english_of(title);
    // Titles made of a name (request of 15/12/2026, 11:40: no card without its icon).
    if title.starts_with("Signed in to") {
        return "user";
    }
    if title.starts_with("Locking ") {
        return "lock";
    }
    match title {
        "Local" | "Microsoft" | "Google" | "GitHub" | "OneDrive" | "Google Drive" | "NAS"
        | "SFTP" | "WebDAV" | "iCloud" | "Dropbox" => "user",
        "Roles" => "users",
        "Signing in to the server" | "Server keys" | "Backup key" | "Recovery key" => "key",
        "Passwords" => "key",
        "Activity log" | "Events" => "clock",
        "Autofill and clipboard" => "clip",
        "Mode per space" => "folder",
        "Hidden" | "Shown" | "Views" => "eye",
        "Vault items for this contact" => "link",
        "Create an organization" => "plus",
        "Account" | "General" => "gear",
        "Calendar" => "calendar",
        "Accounts" => "link",
        "Addresses" | "Where is it?" => "map",
        "Appearance" => "palette",
        "Backups" => "archive",
        "Built in" => "box",
        "Calendars" | "My calendar on other screens" | "Week" => "calendar",
        "Clipboard" => "clip",
        "Company" => "building",
        "Contacts" | "First contacts" => "user",
        "Delete" => "trash",
        "Detection" => "search",
        "Documents" => "file",
        "E-mail addresses" | "Mailbox" | "Sending" => "mail",
        "Everywhere" => "globe",
        "Export" => "download",
        "Filling" => "key",
        "From Cleis" => "layers",
        "Groups" => "users",
        "History" => "clock",
        "Language & region" => "globe",
        "Linked apps" => "chain",
        "Locking" | "Protection by folder" => "lock",
        "Move" => "arrowR",
        "New device" => "laptop",
        "New folders" => "folderPlus",
        "Notifications" => "bell",
        "Numbering" => "hash",
        "Opening Cleis" | "Startup" => "rocket",
        "Publish my calendar" => "send",
        "Shared sync" => "users",
        "Sidebar shortcuts" => "panelLeft",
        "Sign in" => "user",
        "Subscriptions" | "Subscriptions for everyone" => "repeat",
        "Sync" => "sync",
        "System permissions" => "shield",
        "Tabs" => "tabs",
        "This computer" => "laptop",
        "This vault" => "database",
        "Two-factor authentication" => "totp",
        "Updates" => "refresh",
        "VAT" | "Rates" | "Costs" => "euro",
        "Warnings" => "warn",
        "Places" => "server",
        "Password" | "Master password" => "key",
        "Devices" => "laptop",
        "Encryption" => "shield",
        "Members" | "People" => "users",
        "Spaces" => "folder",
        "Server" | "Organization" => "server",
        "Profile" => "user",
        "Import" => "upload",
        "Library" | "Library files" => "book",
        "Keyboard shortcuts" | "Shortcuts" => "keyboard",
        "Navigation" => "panelLeft",
        _ => "dot",
    }
}

/// The sub-sections of a settings page (01/12/2026, as in Revel): while a page is drawn, each
/// card (`section`) takes a slot and its title (`section_title`) names it; a mark inside the card
/// keeps its place and draws the 1 px highlight when it is gone to from the navigation.
pub mod subs {
    use gpui_kit::{Hsla, Pixels, px};
    use std::cell::RefCell;
    use std::time::{Duration, Instant};

    #[derive(Default)]
    struct State {
        collecting: bool,
        /// This frame's cards: their title (if any).
        slots: Vec<Option<String>>,
        /// The cards' tops last drawn (window coordinates), by slot.
        tops: Vec<f32>,
        /// The card gone to and when.
        flash: Option<(String, Instant)>,
        /// The page whose cards these are.
        page: String,
        /// Request of 15/12/2026, 11:21: a part's head (`page_heading` after the first) is one
        /// sub-section, its cards are not listed: slots of heads, slots of grouped cards.
        heads: Vec<bool>,
        grouped: Vec<bool>,
        /// A head was drawn: the next cards are its own.
        in_group: bool,
    }

    thread_local! {
        static S: RefCell<State> = RefCell::default();
    }

    /// The highlight stays this long, then fades.
    pub const HOLD: Duration = Duration::from_millis(1000);
    pub const FADE: Duration = Duration::from_millis(400);

    /// Starts gathering the cards of `page` (another page's places are forgotten).
    pub fn begin(page: &str) {
        S.with(|s| {
            let mut s = s.borrow_mut();
            s.collecting = true;
            s.slots.clear();
            s.heads.clear();
            s.grouped.clear();
            s.in_group = false;
            if s.page != page {
                s.page = page.to_owned();
                s.tops.clear();
                s.flash = None;
            }
        });
    }

    /// Gathering stops for a while (what is drawn between is not the page's).
    pub fn pause() {
        S.with(|s| s.borrow_mut().collecting = false);
    }

    /// Gathering goes on, after `begin` and `pause`.
    pub fn resume() {
        S.with(|s| s.borrow_mut().collecting = true);
    }

    /// Stops gathering; the titles of the page, from top to bottom as last drawn (a key for
    /// each: the title, with `#2`, `#3`… for repeated ones).
    pub fn end() -> Vec<(String, String)> {
        S.with(|s| {
            let mut s = s.borrow_mut();
            s.collecting = false;
            let mut out: Vec<(f32, usize, String, String)> = (0..s.slots.len())
                .filter_map(|i| {
                    let title = s.slots[i].clone()?;
                    let key = key_of(&s, i)?;
                    let top = s.tops.get(i).copied().unwrap_or(f32::MAX);
                    Some((top, i, key, title))
                })
                .collect();
            // Cards made in another order than shown: the places drawn decide.
            out.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
            out.into_iter().map(|(_, _, k, t)| (k, t)).collect()
        })
    }

    pub(super) fn open_slot() -> Option<usize> {
        S.with(|s| {
            let mut s = s.borrow_mut();
            s.collecting.then(|| {
                let grouped = s.in_group;
                s.slots.push(None);
                s.heads.push(false);
                s.grouped.push(grouped);
                s.slots.len() - 1
            })
        })
    }

    /// A part's head `title`: one sub-section for the cards that follow it.
    pub(super) fn head_slot(title: &str) -> Option<usize> {
        S.with(|s| {
            let mut s = s.borrow_mut();
            s.collecting.then(|| {
                s.in_group = true;
                s.slots.push(Some(title.to_owned()));
                s.heads.push(true);
                s.grouped.push(false);
                s.slots.len() - 1
            })
        })
    }

    pub(super) fn name_slot(title: &str) {
        S.with(|s| {
            let mut s = s.borrow_mut();
            if s.collecting
                && let Some(last @ None) = s.slots.last_mut()
            {
                *last = Some(title.to_owned());
            }
        })
    }

    /// The key of slot `slot` (as `end` gives them).
    fn key_of(s: &State, slot: usize) -> Option<String> {
        if s.grouped.get(slot).copied().unwrap_or(false) {
            return None;
        }
        let title = s.slots.get(slot)?.as_ref()?;
        let n = s.slots[..=slot]
            .iter()
            .filter(|t| t.as_deref() == Some(title.as_str()))
            .count();
        Some(if n == 1 {
            title.clone()
        } else {
            format!("{title}#{n}")
        })
    }

    /// Inside the card: keeps its top and draws the highlight.
    pub(super) fn mark(slot: usize, accent: Hsla) -> impl gpui_kit::IntoElement {
        use gpui_kit::Styled;
        gpui_kit::canvas(
            move |bounds, window, _| {
                let moved = S.with(|s| {
                    let mut s = s.borrow_mut();
                    if s.tops.len() <= slot {
                        s.tops.resize(slot + 1, f32::MAX);
                    }
                    let y = f32::from(bounds.origin.y);
                    let moved = (s.tops[slot] - y).abs() > 0.5;
                    s.tops[slot] = y;
                    moved
                });
                // The navigation follows: its order and the card at the top.
                if moved {
                    window.refresh();
                }
            },
            move |bounds, _, window, _| {
                let a = S.with(|s| {
                    let s = s.borrow();
                    if s.heads.get(slot).copied().unwrap_or(false) {
                        return None;
                    }
                    let (k, at) = s.flash.as_ref()?;
                    (key_of(&s, slot).as_ref() == Some(k)).then(|| alpha(at.elapsed()))
                });
                if let Some(a) = a.filter(|a| *a > 0.) {
                    window.paint_quad(gpui_kit::quad(
                        bounds,
                        crate::theme::RADIUS_LG,
                        gpui_kit::transparent_black(),
                        px(1.),
                        accent.opacity(a),
                        gpui_kit::BorderStyle::Solid,
                    ));
                    window.request_animation_frame();
                }
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full()
    }

    /// The highlight's strength `d` after it started.
    pub fn alpha(d: Duration) -> f32 {
        if d <= HOLD {
            1.
        } else {
            (1. - (d - HOLD).as_secs_f32() / FADE.as_secs_f32()).max(0.)
        }
    }

    /// The top of the card `key` last drawn.
    pub fn top_of(key: &str) -> Option<f32> {
        S.with(|s| {
            let s = s.borrow();
            (0..s.slots.len())
                .find(|i| key_of(&s, *i).as_deref() == Some(key))
                .and_then(|i| s.tops.get(i).copied())
                .filter(|y| *y < f32::MAX)
        })
    }

    /// The card at the top of the area that starts at `area_top` (window y): the last one whose
    /// top is above a line a little below it.
    pub fn current(area_top: Pixels) -> Option<String> {
        let line = f32::from(area_top) + 48.;
        S.with(|s| {
            let s = s.borrow();
            let mut cards: Vec<(f32, String)> = (0..s.slots.len())
                .filter_map(|i| {
                    let k = key_of(&s, i)?;
                    Some((s.tops.get(i).copied().unwrap_or(f32::MAX), k))
                })
                .collect();
            cards.sort_by(|a, b| a.0.total_cmp(&b.0));
            let first = cards.first().map(|c| c.1.clone());
            cards
                .into_iter()
                .rev()
                .find(|(y, _)| *y <= line)
                .map(|c| c.1)
                .or(first)
        })
    }

    pub fn flash(key: &str) {
        S.with(|s| s.borrow_mut().flash = Some((key.to_owned(), Instant::now())));
    }

    /// The card highlighted now, if any (for the tests).
    pub fn flashing() -> Option<String> {
        S.with(|s| {
            let s = s.borrow();
            s.flash
                .as_ref()
                .filter(|(_, at)| alpha(at.elapsed()) > 0.)
                .map(|(k, _)| k.clone())
        })
    }
}

/// A colour mark (request of 15/12/2026, 12:02, mockup 82a): a rounded bar, 12 × 7, in place of
/// the dots that showed a label's, a trade's, a calendar's or a choice's colour. States (online,
/// unread, a tone) keep their round dot.
pub fn colour_mark(c: Hsla) -> Div {
    div()
        .w(px(12.))
        .h(px(7.))
        .flex_none()
        .rounded(px(2.5))
        .bg(c)
}

/// `.row`: label on the left, controls on the right, divider above (except the first).
pub fn row(t: &Tokens, first: bool) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(12.))
        .min_h(CONTROL_MD)
        .when(!first, |d| d.border_t_1().border_color(t.line).pt(px(12.)))
}

/// `.segmented`: its highlight slides to the option chosen (D-161).
pub fn segmented(id: &str, t: &Tokens, options: &[&str], selected: usize) -> Div {
    let opts = options
        .iter()
        .enumerate()
        .map(|(i, o)| {
            seg_option(SharedString::from(format!("{id}-{i}")), t, i == selected)
                .px(px(12.))
                .text_size(TEXT_MD)
                .child(crate::i18n::tr_owned(o))
                .into_any_element()
        })
        .collect();
    slide_seg(id, t, selected, opts)
}

/// Label above a control, `.field > .label`.
pub fn field(t: &Tokens, label: &str, control: impl IntoElement) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(4.))
        .min_w_0()
        .child(
            div()
                .text_size(TEXT_XS)
                .text_color(t.text_muted)
                .font_weight(W_MEDIUM)
                .child(crate::i18n::tr_owned(label)),
        )
        .child(control)
}

/// Static, input-looking box for read-only values (`.input`).
pub fn value_box(t: &Tokens) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(8.))
        .h(CONTROL_MD)
        .px(px(8.))
        .min_w_0()
        .bg(t.bg)
        .border_1()
        .border_color(t.line_strong)
        .rounded(RADIUS_MD)
}

/// Square letter icon used for sites (`.site-ico`).
pub fn site_icon(t: &Tokens, letter: char, size: f32) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(size))
        .rounded(px(if size > 24. { 8. } else { 5. }))
        .bg(t.surface_active)
        .text_color(t.text)
        .text_size(px(if size > 24. { 13. } else { 10. }))
        .font_weight(W_STRONG)
        .child(letter.to_uppercase().to_string())
}

/// Round avatar with initials.
pub fn avatar(t: &Tokens, initials: &str, size: f32) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(size))
        .rounded_full()
        .bg(t.surface_active)
        .border_1()
        .border_color(t.line_strong)
        .text_color(t.text)
        .text_size(px(if size > 30. { 12. } else { 11. }))
        .font_weight(W_STRONG)
        .child(initials.to_owned())
}

/// A contact's avatar: its photo, or its initials (mockup 36e).
pub fn contact_avatar(t: &Tokens, c: &cleis_core::Contact, size: f32) -> Div {
    match c.photo.as_deref().and_then(photo_image) {
        Some(img) => div()
            .flex_none()
            .size(px(size))
            .rounded_full()
            .overflow_hidden()
            .border_1()
            .border_color(t.line_strong)
            .child(gpui_kit::img(img).size(px(size)).rounded_full()),
        None => avatar(t, &c.initials(), size),
    }
}

/// An organization's logo (PNG, base64), rounded like a site icon; its initials when it has none
/// (D-98).
pub fn org_logo(t: &Tokens, png_b64: Option<&str>, name: &str, size: f32) -> Div {
    let radius = px(if size > 30. { 10. } else { 6. });
    match png_b64.and_then(|b| photo_image(&format!("data:image/png;base64,{b}"))) {
        Some(img) => div()
            .flex_none()
            .size(px(size))
            .rounded(radius)
            .overflow_hidden()
            .child(gpui_kit::img(img).size(px(size)).rounded(radius)),
        None => site_icon(t, name.chars().next().unwrap_or('?'), size).rounded(radius),
    }
}

/// The image of a photo's `data:` URL, decoded once per photo (several avatars show it).
pub fn photo_image(url: &str) -> Option<std::sync::Arc<gpui_kit::Image>> {
    use std::collections::HashMap;
    use std::sync::Arc;
    thread_local! {
        static CACHE: std::cell::RefCell<HashMap<u64, Option<Arc<gpui_kit::Image>>>> =
            std::cell::RefCell::default();
    }
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    url.hash(&mut h);
    let key = h.finish();
    CACHE.with(|c| {
        let mut c = c.borrow_mut();
        if c.len() > 512 {
            c.clear();
        }
        c.entry(key)
            .or_insert_with(|| {
                let (kind, bytes) = cleis_core::contact::photo_bytes(url)?;
                let format = match kind.as_str() {
                    "png" => gpui_kit::ImageFormat::Png,
                    "jpeg" | "jpg" => gpui_kit::ImageFormat::Jpeg,
                    "webp" => gpui_kit::ImageFormat::Webp,
                    "gif" => gpui_kit::ImageFormat::Gif,
                    _ => return None,
                };
                Some(Arc::new(gpui_kit::Image::from_bytes(format, bytes)))
            })
            .clone()
    })
}

/// TOTP countdown ring: a small conic fill approximated by a pie made of the
/// remaining fraction (GPUI has no conic gradient; a bar reads just as well at 14 px).
pub fn totp_ring(t: &Tokens, fraction: f32) -> AnyElement {
    let low = fraction < 0.25;
    let color = if low { t.warning_text } else { t.text_muted };
    div()
        .flex_none()
        .size(px(14.))
        .rounded_full()
        .border_2()
        .border_color(t.line_strong)
        .relative()
        .child(
            div()
                .absolute()
                .left(px(-2.))
                .bottom(px(-2.))
                .w(px(14.))
                .h(px(14. * fraction))
                .rounded_b_full()
                .bg(color)
                .opacity(0.85),
        )
        .overflow_hidden()
        .into_any_element()
}

/// `.kbd` key caps.
pub fn keys(t: &Tokens, ks: &[&str]) -> Div {
    let mut d = div().flex().gap(px(3.));
    for k in ks {
        d = d.child(
            div()
                .min_w(px(20.))
                .h(px(20.))
                .px(px(5.))
                .flex()
                .items_center()
                .justify_center()
                .text_size(TEXT_XS)
                .font_weight(W_MEDIUM)
                .text_color(t.text_muted)
                .bg(t.bg)
                .border_1()
                .border_b_2()
                .border_color(t.line_strong)
                .rounded(RADIUS_SM)
                .child((*k).to_owned()),
        );
    }
    d
}

/// `.menu`: floating list (absolute; place it under its button).
pub fn menu_box(t: &Tokens) -> Div {
    div()
        .absolute()
        // Clicks on the menu must not reach what lies under it.
        .occlude()
        .min_w(px(220.))
        .p(px(4.))
        .flex()
        .flex_col()
        .bg(t.surface_raised)
        .border_1()
        .border_color(t.line_strong)
        // Mockups 81 (validated 15/12/2026, 11:21): floating lists rounder, their rows too.
        .rounded(RADIUS_MENU)
        .shadow_lg()
}

/// Mockups 81: the corners of a floating list, and of its rows.
pub const RADIUS_MENU: gpui_kit::Pixels = px(9.);
pub const RADIUS_ROW: gpui_kit::Pixels = px(5.);

/// `.menu-item`.
pub fn menu_item(
    id: impl Into<SharedString>,
    t: &Tokens,
    icon_name: Option<&str>,
    label: impl Into<SharedString>,
    danger: bool,
) -> Stateful<Div> {
    let fg = if danger { t.danger_text } else { t.text };
    div()
        .id(ElementId::Name(id.into()))
        .h(px(28.))
        .flex_none()
        .px(px(8.))
        .flex()
        .items_center()
        .gap(px(8.))
        .rounded(RADIUS_ROW)
        .cursor_pointer()
        .text_color(fg)
        .hover(|d| d.bg(t.surface_hover))
        .when_some(icon_name, |d, n| d.child(icon(n, 14., fg)))
        .child(crate::i18n::tr_owned(&label.into()))
}

/// Audit U-12: the one dialog of the charter (§ 6): 420 px, raised surface, title then body.
pub fn dialog_box(t: &Tokens) -> Div {
    div()
        .w(DIALOG_W)
        .p(px(20.))
        .flex()
        .flex_col()
        .gap(px(12.))
        .bg(t.surface_raised)
        .border_1()
        .border_color(t.line_strong)
        .rounded(RADIUS_LG)
        .shadow_lg()
}

/// Audit U-11: the veil under a dialog, from the theme (55 % dark, 28 % light).
pub fn scrim(t: &Tokens) -> Div {
    div()
        .absolute()
        .inset_0()
        // What lies under the veil gets no click (28/11/2026).
        .occlude()
        .flex()
        .items_center()
        .justify_center()
        .bg(t.overlay)
}

pub const DIALOG_W: gpui_kit::Pixels = px(420.);

// ---------- Motion (26/11/2026: short and lively; none when the system asks for less) ----------

/// Pages: fade in while rising 8 px, 150 ms.
pub const PAGE_MS: u64 = 150;
/// Menus and popups: fade in while dropping 4 px, 120 ms.
pub const MENU_MS: u64 = 120;
/// Switches: 120 ms.
pub const TOGGLE_MS: u64 = 120;

/// A page shown: fades in and rises into place. `key` changes with the page, which plays it again.
pub fn page_in(key: impl Into<SharedString>, el: Div) -> gpui_kit::AnimationElement<Div> {
    use gpui_kit::AnimationExt;
    el.relative().with_animation(
        ElementId::Name(key.into()),
        gpui_kit::Animation::new(std::time::Duration::from_millis(PAGE_MS))
            .with_easing(gpui_kit::ease_out_quint()),
        |d, v| d.opacity(v).top(px((1. - v) * 8.)),
    )
}

/// A menu or popup hanging below its box (right edges aligned), above it when the window has no
/// room below; `box_h` is the box's height. Put it in a `relative` parent around the box.
/// `el` must have its own size (a `menu_box` made `.relative()`): an absolute one measures 0 px
/// here and hangs to the right of the control instead (30/11/2026).
pub fn popup_below(el: impl IntoElement, box_h: gpui_kit::Pixels) -> impl IntoElement {
    let target = gpui_kit::Bounds::new(
        gpui_kit::point(px(0.), px(0.)),
        gpui_kit::size(px(0.), box_h),
    );
    div().absolute().top_0().right_0().w(px(0.)).h(box_h).child(
        gpui_kit::deferred(
            gpui_kit::anchored()
                .position_mode(gpui_kit::AnchoredPositionMode::Local)
                .anchor(gpui_kit::Anchor::TopRight)
                .attach(target, gpui_kit::Anchor::BottomRight)
                .offset(gpui_kit::point(px(0.), px(4.)))
                .snap_to_window_with_margin(px(8.))
                .child(el),
        )
        .with_priority(2),
    )
}

/// `el` under a control `box_h` high, their left edges aligned (mockup 48e), above when the
/// window has no room below.
pub fn popup_below_left(el: impl IntoElement, box_h: gpui_kit::Pixels) -> impl IntoElement {
    let target = gpui_kit::Bounds::new(
        gpui_kit::point(px(0.), px(0.)),
        gpui_kit::size(px(0.), box_h),
    );
    div().absolute().top_0().left_0().w(px(0.)).h(box_h).child(
        gpui_kit::deferred(
            gpui_kit::anchored()
                .position_mode(gpui_kit::AnchoredPositionMode::Local)
                .anchor(gpui_kit::Anchor::TopLeft)
                .attach(target, gpui_kit::Anchor::BottomLeft)
                .offset(gpui_kit::point(px(0.), px(4.)))
                .snap_to_window_with_margin(px(8.))
                .child(el),
        )
        .with_priority(2),
    )
}

/// `el` under its parent, whatever the parent's height (D-183: a cell whose values take two
/// lines; the picker covered the second one). The parent must be `relative`.
pub fn popup_under(el: impl IntoElement) -> impl IntoElement {
    let target = gpui_kit::Bounds::new(
        gpui_kit::point(px(0.), px(0.)),
        gpui_kit::size(px(0.), px(0.)),
    );
    div()
        .absolute()
        .bottom_0()
        .left_0()
        .w(px(0.))
        .h(px(0.))
        .child(
            gpui_kit::deferred(
                gpui_kit::anchored()
                    .position_mode(gpui_kit::AnchoredPositionMode::Local)
                    .anchor(gpui_kit::Anchor::TopLeft)
                    .attach(target, gpui_kit::Anchor::BottomLeft)
                    .offset(gpui_kit::point(px(0.), px(4.)))
                    .snap_to_window_with_margin(px(8.))
                    .child(el),
            )
            .with_priority(2),
        )
}

/// A tab shown (26/11/2026): slides in sideways from the side of the tab left, `dir` = -1 when the
/// tab clicked is left of the one shown (the page moves right to left), +1 when it is right of it.
pub fn tab_in(key: impl Into<SharedString>, dir: f32, el: Div) -> gpui_kit::AnimationElement<Div> {
    use gpui_kit::AnimationExt;
    el.relative().with_animation(
        ElementId::Name(key.into()),
        gpui_kit::Animation::new(std::time::Duration::from_millis(PAGE_MS + 40))
            .with_easing(gpui_kit::ease_out_quint()),
        move |d, v| d.opacity(0.4 + 0.6 * v).left(px((1. - v) * 24. * -dir)),
    )
}

/// A size or a place that changes (30/11/2026): it moves there in 160 ms.
pub const MOVE_MS: u64 = 160;

/// Where moving things were, by key, kept between frames (a card's edge dragged, a side window
/// widening): each animation goes from the last place to the new one.
#[derive(Default)]
pub struct Moves(std::cell::RefCell<std::collections::HashMap<String, Way>>);

/// Where a moving thing comes from and where it goes.
pub type Way = ([f32; 2], [f32; 2]);

impl Moves {
    /// The way of `key`, now heading for `to`: (from, to).
    pub fn track(&self, key: &str, to: [f32; 2]) -> ([f32; 2], [f32; 2]) {
        let mut m = self.0.borrow_mut();
        let e = m.entry(key.to_owned()).or_insert((to, to));
        if e.1 != to {
            *e = (e.1, to);
        }
        *e
    }
}

/// `el` moved from `from` to `to` (two numbers `apply` sets: a left and a width…).
pub fn move_to(
    key: &str,
    el: Div,
    (from, to): ([f32; 2], [f32; 2]),
    apply: impl Fn(Div, f32, f32) -> Div + 'static,
) -> gpui_kit::AnimationElement<Div> {
    use gpui_kit::AnimationExt;
    el.with_animation(
        ElementId::Name(format!("{key}-{:.4}-{:.4}", to[0], to[1]).into()),
        gpui_kit::Animation::new(std::time::Duration::from_millis(MOVE_MS))
            .with_easing(gpui_kit::ease_out_quint()),
        move |d, v| {
            apply(
                d,
                from[0] + (to[0] - from[0]) * v,
                from[1] + (to[1] - from[1]) * v,
            )
        },
    )
}

/// Things that change places (a card dropped on another day, a block moved, a card of a board):
/// each glides from where it was to where it lands, in `MOVE_MS` (30/11/2026: the in-between of
/// a move). Only a change of slot (another day, another place in the list) glides: a scroll or a
/// window resized moves nothing.
#[derive(Clone, Default)]
pub struct Flip(std::rc::Rc<std::cell::RefCell<FlipState>>);

#[derive(Default)]
pub struct FlipState {
    /// Where each item lay in its area, and its slot, at the last frame.
    at: std::collections::HashMap<String, (gpui_kit::Point<gpui_kit::Pixels>, String)>,
    /// Items gliding: the distance left at the start, and when it started.
    gliding:
        std::collections::HashMap<String, (gpui_kit::Point<gpui_kit::Pixels>, std::time::Instant)>,
    /// Places (and slots) read this frame, before the area's own.
    seen: Vec<(String, gpui_kit::Point<gpui_kit::Pixels>, String)>,
    /// 11/12/2026: items that came into a shown area (a calendar ticked): they fade in.
    born: std::collections::HashMap<String, std::time::Instant>,
    /// Items going away (a calendar unticked), still drawn while they fade out.
    going: std::collections::HashMap<String, std::time::Instant>,
    /// The area was drawn once since it last changed whole (another period, another view):
    /// what is new in it then is what came in.
    warm: bool,
    /// 13/12/2026 (flicker of the vault's spaces, of a table's view tabs): one `Flip` serves
    /// several areas (the sidebar's sections, a page and its tables). What every area of the
    /// last frame read; what none read is forgotten when the next frame is drawn, never by
    /// one area for the items of another (they faded in again at each frame).
    frame: std::collections::HashSet<String>,
    /// The last frame's places were already swept by this frame's drawing.
    swept: bool,
    /// How many items came into an area since it was made (essays: none by a mere redraw).
    came: usize,
}

/// How long an item takes to fade in or out of a list (11/12/2026).
pub const FADE_MS: u64 = 180;

impl Flip {
    /// At the first drawing of a frame: what no area read at the last frame is gone.
    fn sweep(&self) {
        let mut st = self.0.borrow_mut();
        if st.swept {
            return;
        }
        let FlipState {
            at, going, frame, ..
        } = &mut *st;
        at.retain(|k, _| frame.contains(k));
        going.retain(|k, _| frame.contains(k));
        frame.clear();
        st.swept = true;
    }

    /// How far `key` still is from its place.
    fn offset(&self, key: &str) -> gpui_kit::Point<gpui_kit::Pixels> {
        let st = self.0.borrow();
        match st.gliding.get(key) {
            Some((from, t0)) => {
                let p = (t0.elapsed().as_secs_f32() * 1000. / MOVE_MS as f32).min(1.);
                // ease-out quint, as the other moves.
                let left = (1. - p).powi(5);
                gpui_kit::point(from.x * left, from.y * left)
            }
            None => gpui_kit::point(px(0.), px(0.)),
        }
    }

    /// How many items came into its areas so far (essays: a redraw adds none).
    pub fn came(&self) -> usize {
        self.0.borrow().came
    }

    /// The whole area changes (another period, another view): its items appear with it, none
    /// fades in on its own.
    pub fn cold(&self) {
        let mut st = self.0.borrow_mut();
        st.at.clear();
        st.gliding.clear();
        st.born.clear();
        st.going.clear();
        st.warm = false;
    }

    /// `key` is drawn while it goes away (since `at`): it fades out.
    pub fn leave(&self, key: &str, at: std::time::Instant) {
        self.sweep();
        self.0
            .borrow_mut()
            .going
            .entry(key.to_owned())
            .or_insert(at);
    }

    /// How opaque `key` is now: fading in when it just came, out when it goes.
    fn opacity(&self, key: &str) -> f32 {
        let mut st = self.0.borrow_mut();
        let ease = |t0: &std::time::Instant| {
            let p = (t0.elapsed().as_secs_f32() * 1000. / FADE_MS as f32).min(1.);
            1. - (1. - p).powi(3)
        };
        if let Some(t0) = st.going.get(key) {
            return 1. - ease(t0);
        }
        if st.warm && !st.at.contains_key(key) && !st.born.contains_key(key) {
            st.born.insert(key.to_owned(), std::time::Instant::now());
            st.came += 1;
        }
        st.born.get(key).map_or(1., ease)
    }

    /// `el`, gliding to its place when it moved. `key`: the item (the same across frames);
    /// `slot`: where it belongs (its day and rank, its place in a list…).
    pub fn item(&self, key: impl Into<String>, slot: String, el: impl IntoElement) -> Div {
        let key = key.into();
        self.sweep();
        let off = self.offset(&key);
        let o = self.opacity(&key);
        let me = self.clone();
        div()
            .w_full()
            .child(
                div()
                    .relative()
                    .left(off.x)
                    .top(off.y)
                    .when(o < 1., |d| d.opacity(o))
                    .child(el),
            )
            .on_children_prepainted(move |b, _, _| {
                if let Some(b) = b.first() {
                    let natural = gpui_kit::point(b.origin.x - off.x, b.origin.y - off.y);
                    me.0.borrow_mut()
                        .seen
                        .push((key.clone(), natural, slot.clone()));
                }
            })
    }

    /// The area the items' places are read in (its children prepainted after the items).
    /// `item` for a thing in a row (a tab): as wide as it is.
    pub fn item_inline(&self, key: impl Into<String>, slot: String, el: impl IntoElement) -> Div {
        let key = key.into();
        self.sweep();
        let off = self.offset(&key);
        let o = self.opacity(&key);
        let me = self.clone();
        div()
            .flex_none()
            .child(
                div()
                    .relative()
                    .left(off.x)
                    .top(off.y)
                    .when(o < 1., |d| d.opacity(o))
                    .child(el),
            )
            .on_children_prepainted(move |b, _, _| {
                if let Some(b) = b.first() {
                    let natural = gpui_kit::point(b.origin.x - off.x, b.origin.y - off.y);
                    me.0.borrow_mut()
                        .seen
                        .push((key.clone(), natural, slot.clone()));
                }
            })
    }

    pub fn area(&self, el: impl IntoElement) -> Div {
        self.around(
            div()
                .flex_1()
                .min_w_0()
                .min_h_0()
                .flex()
                .flex_col()
                .child(el),
        )
    }

    /// The same around `el` alone, sized by what it holds (a menu, D-183).
    pub fn fitted(&self, el: impl IntoElement) -> Div {
        self.around(div().child(el))
    }

    fn around(&self, d: Div) -> Div {
        self.sweep();
        let me = self.clone();
        d.on_children_prepainted(move |b, window, cx| {
            let Some(origin) = b.first().map(|b| b.origin) else {
                return;
            };
            // The system asks for less motion: things simply are in their new place.
            let still = cx.reduce_motion();
            let now = std::time::Instant::now();
            let mut moving = false;
            let seen: Vec<_> = std::mem::take(&mut me.0.borrow_mut().seen);
            // Only what is drawn now keeps its place: an item gone and back fades in again.
            {
                let mut st = me.0.borrow_mut();
                st.frame.extend(seen.iter().map(|(k, _, _)| k.clone()));
                st.swept = false;
            }
            for (k, abs, slot) in seen {
                let rel = gpui_kit::point(abs.x - origin.x, abs.y - origin.y);
                let was = me.0.borrow().at.get(&k).cloned();
                if let Some((old, old_slot)) = was
                    && !still
                    && old_slot != slot
                    && (old.x - rel.x).abs() + (old.y - rel.y).abs() > px(1.)
                {
                    // From where it showed (perhaps already gliding) to its new place.
                    let shown = me.offset(&k);
                    let from = gpui_kit::point(old.x + shown.x - rel.x, old.y + shown.y - rel.y);
                    me.0.borrow_mut().gliding.insert(k.clone(), (from, now));
                }
                me.0.borrow_mut().at.insert(k, (rel, slot));
            }
            let mut st = me.0.borrow_mut();
            st.gliding
                .retain(|_, (_, t0)| t0.elapsed().as_millis() < u128::from(MOVE_MS));
            let fading = |t0: &std::time::Instant| t0.elapsed().as_millis() < u128::from(FADE_MS);
            if still {
                st.born.clear();
            }
            st.born.retain(|_, t0| fading(t0));
            st.going.retain(|_, t0| fading(t0));
            st.warm = true;
            moving |= !st.gliding.is_empty() || !st.born.is_empty() || !st.going.is_empty();
            drop(st);
            if moving {
                window.request_animation_frame();
            }
        })
    }
}

/// A side panel opened: fades in and slides from the right edge, 150 ms.
pub fn panel_in(key: impl Into<SharedString>, el: Div) -> gpui_kit::AnimationElement<Div> {
    use gpui_kit::AnimationExt;
    el.relative().with_animation(
        ElementId::Name(key.into()),
        gpui_kit::Animation::new(std::time::Duration::from_millis(PAGE_MS))
            .with_easing(gpui_kit::ease_out_quint()),
        |d, v| d.opacity(v).left(px((1. - v) * 16.)),
    )
}

/// A dialog opened (30/11/2026): its veil and box fade in together, 120 ms.
pub fn dialog_in(key: &'static str, el: Div) -> gpui_kit::AnimationElement<Div> {
    use gpui_kit::AnimationExt;
    el.with_animation(
        ElementId::Name(key.into()),
        gpui_kit::Animation::new(std::time::Duration::from_millis(MENU_MS))
            .with_easing(gpui_kit::ease_out_quint()),
        |d, v| d.opacity(v),
    )
}

/// What a toggle unfolds (30/11/2026): a tree's pages, a section, a toggle block's lines, a
/// table's group. They fade in while coming down 6 px from under their line, 140 ms; `key`
/// names what unfolds, so folding then unfolding plays it again.
pub fn unfold(key: impl Into<SharedString>, el: Div) -> gpui_kit::AnimationElement<Div> {
    use gpui_kit::AnimationExt;
    el.relative().with_animation(
        ElementId::Name(key.into()),
        gpui_kit::Animation::new(std::time::Duration::from_millis(140))
            .with_easing(gpui_kit::ease_out_quint()),
        |d, v| d.opacity(v).top(px((v - 1.) * 6.)),
    )
}

/// Any floating menu or card opened (30/11/2026: every one, not only some): fades in and drops
/// 4 px into place, as `menu_in`, for an element of any kind.
pub fn drop_in<E: Styled + IntoElement + 'static>(el: E) -> gpui_kit::AnimationElement<E> {
    use gpui_kit::AnimationExt;
    el.with_animation(
        ElementId::Name("drop-in".into()),
        gpui_kit::Animation::new(std::time::Duration::from_millis(MENU_MS))
            .with_easing(gpui_kit::ease_out_quint()),
        |d, v| d.opacity(v).mt(px((v - 1.) * 4.)),
    )
}

/// Something that replaces another in place (a preview, D-184): fades in. `key` changes with
/// what is shown, so each new one fades in.
pub fn fade_in(key: &str, el: Div) -> gpui_kit::AnimationElement<Div> {
    use gpui_kit::AnimationExt;
    el.with_animation(
        ElementId::Name(key.to_owned().into()),
        gpui_kit::Animation::new(std::time::Duration::from_millis(MENU_MS))
            .with_easing(gpui_kit::ease_out_quint()),
        |d, v| d.opacity(v),
    )
}

/// A menu or popup opened: fades in and drops into place.
pub fn menu_in(key: impl Into<SharedString>, el: Div) -> gpui_kit::AnimationElement<Div> {
    use gpui_kit::AnimationExt;
    el.with_animation(
        ElementId::Name(key.into()),
        gpui_kit::Animation::new(std::time::Duration::from_millis(MENU_MS))
            .with_easing(gpui_kit::ease_out_quint()),
        |d, v| d.opacity(v).mt(px((v - 1.) * 4.)),
    )
}

/// Customize mode: the handles breathe, all together, to say they can be dragged.
pub fn grip_pulse(id: impl Into<SharedString>, t: &Tokens, size: f32) -> impl IntoElement {
    use gpui_kit::AnimationExt;
    div()
        .flex_none()
        .child(icon("grip", size, t.text_muted))
        .with_animation(
            ElementId::Name(id.into()),
            gpui_kit::Animation::new(std::time::Duration::from_millis(1400))
                .repeat_synced()
                .with_easing(gpui_kit::pulsating_between(0.35, 1.)),
            |d, v| d.opacity(v),
        )
}

/// A pill that is on or off (mockup 35j: the shortcuts of a vault).
pub fn tag_toggle(id: impl Into<ElementId>, t: &Tokens, label: &str, on: bool) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .gap(px(4.))
        .h(px(24.))
        .px(px(8.))
        .rounded_full()
        .text_size(TEXT_SM)
        .cursor_pointer()
        .when(on, |d| d.bg(t.accent_soft).text_color(t.accent_text))
        .when(!on, |d| {
            d.border_1()
                .border_color(t.line_strong)
                .text_color(t.text_muted)
                .hover(|d| d.bg(t.surface_hover))
        })
        .when(on, |d| d.child(icon("check", 12., t.accent_text)))
        .child(crate::i18n::tr_owned(label))
}

/// A tooltip with a text already translated (`.tooltip(tip(tr("…")))`).
pub fn tip(
    text: impl Into<SharedString>,
) -> impl Fn(&mut gpui_kit::Window, &mut gpui_kit::App) -> gpui_kit::AnyView + 'static {
    let text: SharedString = text.into();
    move |window, cx| gpui_kit::component::tooltip::Tooltip::new(text.clone()).build(window, cx)
}

/// Audit U-14: an explanation kept out of sight: an info mark whose tooltip holds the sentence.
pub fn hint(id: &str, t: &Tokens, text: impl Into<SharedString>) -> Stateful<Div> {
    let text: SharedString = text.into();
    div()
        .id(SharedString::from(id.to_owned()))
        .flex()
        .child(icon("info", 14., t.text_faint))
        .tooltip(move |window, cx| {
            gpui_kit::component::tooltip::Tooltip::new(crate::i18n::tr_dynamic(&text))
                .build(window, cx)
        })
}

thread_local! {
    /// A press on the bar's free part, not yet a move (Linux, macOS).
    static BAR_PRESSED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The window's top bar (charter §5: the frame is the top bar), in place of gpui-component's
/// `TitleBar`: it moves the window and carries window buttons drawn like the charter's icon
/// buttons (Windows, Linux; macOS keeps its traffic lights). On Windows the bar is a caption
/// area for the system (drag, double-click, snap); every control in `content` must call
/// [`NoDrag::no_drag`], or its click becomes a window move.
pub fn title_bar(t: &Tokens, window: &Window, content: impl IntoElement) -> Stateful<Div> {
    let windows = cfg!(target_os = "windows");
    let macos = cfg!(target_os = "macos");
    let maximized = window.is_maximized();
    let control = |id: &'static str, icon_name: &'static str, close: bool| {
        let (hover_bg, hover_fg) = if close {
            (t.danger_solid, t.primary_ink)
        } else {
            (t.surface_hover, t.text)
        };
        let muted = t.text_muted;
        div()
            .id(id)
            .group(id)
            .flex_none()
            .size(CONTROL_MD)
            .flex()
            .items_center()
            .justify_center()
            .rounded(RADIUS_MD)
            .text_color(muted)
            .hover(move |s| s.bg(hover_bg).text_color(hover_fg))
            .child(
                svg()
                    .path(SharedString::from(format!("icons/{icon_name}.svg")))
                    .size(px(16.))
                    .text_color(muted)
                    .group_hover(id, move |s| s.text_color(hover_fg)),
            )
    };
    let buttons = (!macos).then(|| {
        let min = control("win-min", "winMin", false);
        let max = control(
            "win-max",
            if maximized { "winRestore" } else { "winMax" },
            false,
        );
        let close = control("win-close", "winClose", true);
        let (min, max, close) = if windows {
            // The system answers these areas itself (clicks, Windows 11 snap layouts).
            (
                min.window_control_area(WindowControlArea::Min),
                max.window_control_area(WindowControlArea::Max),
                close.window_control_area(WindowControlArea::Close),
            )
        } else {
            (
                min.no_drag()
                    .on_click(|_, window, _| window.minimize_window()),
                max.no_drag().on_click(|_, window, _| window.zoom_window()),
                close
                    .no_drag()
                    .on_click(|_, window, _| window.remove_window()),
            )
        };
        div()
            .flex()
            .items_center()
            .gap(px(2.))
            .pl(px(8.))
            .child(min)
            .child(max)
            .child(close)
    });
    let bar = div()
        .id("title-bar")
        .flex_none()
        .h(TOPBAR_H)
        .w_full()
        .flex()
        .items_center()
        // Mockup 73g: with the picture in the frame, the window's root draws it with the frame's
        // colour over it; a second coat here would hide it.
        .when(t.chrome.a >= 1., |d| d.bg(t.chrome))
        // macOS: room for the traffic lights.
        .when(macos, |d| d.pl(px(78.)))
        .when(!macos, |d| d.pl(px(12.)).pr(px(8.)))
        .child(
            div()
                .id("title-drag")
                .flex_1()
                .h_full()
                .flex()
                .when(windows, |d| d.window_control_area(WindowControlArea::Drag))
                .child(content),
        )
        .children(buttons);
    if windows {
        return bar;
    }
    bar.on_mouse_down(MouseButton::Left, |_, window, _| {
        BAR_PRESSED.set(!window.default_prevented());
    })
    .on_mouse_up(MouseButton::Left, |_, _, _| BAR_PRESSED.set(false))
    .on_mouse_move(|e: &MouseMoveEvent, window, _| {
        if e.pressed_button != Some(MouseButton::Left) {
            BAR_PRESSED.set(false);
        } else if BAR_PRESSED.get() {
            BAR_PRESSED.set(false);
            window.start_window_move();
        }
    })
    .on_click(move |e, window, _| {
        if e.click_count() == 2 {
            if macos {
                window.titlebar_double_click();
            } else {
                window.zoom_window();
            }
        }
    })
}

/// A control inside [`title_bar`]: its press stays a click (not a window move).
pub trait NoDrag: InteractiveElement + Sized {
    fn no_drag(self) -> Self {
        self.occlude()
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
    }
}

impl<E: InteractiveElement> NoDrag for E {}

/// A text box (gpui-component's `Input`) whose whole frame gives the keyboard to its text.
///
/// The frame of gpui-component's box tracks a focus of its own: a click on its padding (the few
/// pixels around the text, or beside a short text) lit the box up but typing went nowhere
/// (0.2.4). Here a press anywhere on the box focuses its text; a press on the text itself is
/// handled by the text first (caret placed), focusing it again changes nothing.
#[derive(IntoElement)]
pub struct Input {
    inner: gpui_kit::component::input::Input,
    state: gpui_kit::Entity<gpui_kit::component::input::InputState>,
}

impl Input {
    pub fn new(state: &gpui_kit::Entity<gpui_kit::component::input::InputState>) -> Self {
        Self {
            inner: gpui_kit::component::input::Input::new(state),
            state: state.clone(),
        }
    }

    pub fn id(mut self, id: impl Into<ElementId>) -> Self {
        self.inner = self.inner.id(id);
        self
    }

    pub fn prefix(mut self, prefix: impl IntoElement) -> Self {
        self.inner = self.inner.prefix(prefix);
        self
    }

    pub fn suffix(mut self, suffix: impl IntoElement) -> Self {
        self.inner = self.inner.suffix(suffix);
        self
    }

    pub fn appearance(mut self, on: bool) -> Self {
        self.inner = self.inner.appearance(on);
        self
    }

    pub fn mask_toggle(mut self) -> Self {
        self.inner = self.inner.mask_toggle();
        self
    }
}

impl gpui_kit::component::Sizable for Input {
    fn with_size(mut self, size: impl Into<gpui_kit::component::Size>) -> Self {
        self.inner = self.inner.with_size(size);
        self
    }
}

impl Styled for Input {
    fn style(&mut self) -> &mut gpui_kit::StyleRefinement {
        self.inner.style()
    }
}

impl RenderOnce for Input {
    fn render(self, _: &mut Window, _: &mut gpui_kit::App) -> impl IntoElement {
        let state = self.state;
        div()
            .w_full()
            .min_w_0()
            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                state.update(cx, |st, cx| st.focus(window, cx));
            })
            .child(self.inner)
    }
}

/// What a column sharing the rest of the row starts from (Username, Notes, Email).
pub const COL_FLEX_BASIS: f32 = 160.;

/// The width rule of a table cell, the same for a heading and its rows so they stay aligned.
/// `Some(w)`: `w` wide while the row has room, narrower in proportion to `w` when it has not;
/// `None`: shares what is left. A column never gets narrower than `col_min` (D-183: a price
/// read « 2.50 » under its chip): past that, the table scrolls sideways (`table_x`), so the
/// last columns stay within reach (0.2.4: they were cut at the window's edge).
pub fn col_sized(d: Div, w: Option<f32>) -> Div {
    let d = d.min_w(px(col_min(w))).flex_shrink(1.);
    match w {
        Some(w) => d.flex_basis(px(w)).flex_grow(0.),
        None => d.flex_basis(px(COL_FLEX_BASIS)).flex_grow(1.),
    }
}

/// The width a column's heading needs in the language shown (D-183), its margins and grip
/// counted.
pub fn heading_fit(name: &str) -> f32 {
    crate::i18n::tr_owned(name).chars().count() as f32 * 6.6 + 34.
}

/// The narrowest a column gets (D-183): three quarters of its width, never under 56 px; a
/// column sharing the rest of the row, 110 px.
pub fn col_min(w: Option<f32>) -> f32 {
    match w {
        Some(w) => (w * 0.75).max(56.).min(w),
        None => 110.,
    }
}

/// The narrowest a table of these columns gets before it scrolls sideways; `extra`: what its
/// rows hold besides the cells (margins, handles).
pub fn table_min(widths: impl IntoIterator<Item = Option<f32>>, extra: f32) -> f32 {
    widths.into_iter().map(col_min).sum::<f32>() + extra
}

/// A table that scrolls sideways once the window is narrower than `min` (D-183), its heading
/// with it; the bar along the bottom as in the Library's tables.
pub fn table_x(
    id: &'static str,
    h: gpui_kit::ScrollHandle,
    min: f32,
    t: &Tokens,
    content: Div,
) -> Div {
    div()
        .relative()
        .flex_1()
        .min_h_0()
        .min_w_0()
        .flex()
        .flex_col()
        .child(
            div()
                .id(id)
                .flex_1()
                .min_h_0()
                .overflow_x_scroll()
                // 03/12/2026: the wheel scrolls the rows only; sideways with a sideways move
                // (trackpad, tilt) or Shift + wheel.
                .restrict_scroll_to_axis()
                .on_scroll({
                    let h = h.clone();
                    move |ev: &gpui_kit::ScrollEvent, window, cx| {
                        if !ev.modifiers.shift {
                            return;
                        }
                        let d = ev.delta.pixel_delta(window.line_height());
                        if d.y == gpui_kit::px(0.) || d.x != gpui_kit::px(0.) {
                            return;
                        }
                        let mut o = h.offset();
                        let max = h.max_offset().x;
                        o.x = (o.x + d.y).clamp(-max, gpui_kit::px(0.));
                        h.set_offset(o);
                        cx.stop_propagation();
                        window.refresh();
                    }
                })
                .track_scroll(&h)
                .child(
                    div()
                        .h_full()
                        .w_full()
                        .min_w(px(min))
                        .flex()
                        .flex_col()
                        .child(content),
                ),
        )
        .child(
            div()
                .absolute()
                .left_0()
                .right_0()
                .bottom_0()
                .h(px(10.))
                .child(crate::scroll::hbar(&h, t)),
        )
}

/// A search box (mockup 48c): the magnifier before the text, a × after it while there is text,
/// which empties it (Esc too, before Esc closes anything else).
pub fn search_box(
    state: &gpui_kit::Entity<gpui_kit::component::input::InputState>,
    id: &'static str,
    t: &Tokens,
    cx: &gpui_kit::App,
) -> impl IntoElement {
    let has_text = !state.read(cx).value().is_empty();
    let clear = {
        let st = state.clone();
        move |window: &mut Window, cx: &mut gpui_kit::App| {
            st.update(cx, |st, cx| {
                st.set_value("", window, cx);
                // A value set by the app is not a change typed: the list must hear of it.
                cx.emit(gpui_kit::component::input::InputEvent::Change);
                st.focus(window, cx);
            });
        }
    };
    let on_key = {
        let st = state.clone();
        let clear = clear.clone();
        move |ev: &gpui_kit::KeyDownEvent, window: &mut Window, cx: &mut gpui_kit::App| {
            if ev.keystroke.key == "escape" && !st.read(cx).value().is_empty() {
                cx.stop_propagation();
                clear(window, cx);
            }
        }
    };
    let input = Input::new(state)
        .id(id)
        .prefix(icon("search", 16., t.text_muted))
        .when(has_text, |i| {
            // Small, flush with the field's right edge (01/12/2026).
            i.suffix(
                icon_button(SharedString::from(format!("{id}-clear")), t, "x", true)
                    .size(px(20.))
                    .mr(px(-4.))
                    .tooltip(tip(crate::i18n::tr("Clear (Esc)")))
                    .on_click(move |_, window, cx| clear(window, cx))
                    .test_support(),
            )
        });
    div().w_full().on_key_down(on_key).child(input)
}

/// The icons a folder can take (mockup 48g), in the grid's order.
pub const FOLDER_ICONS: [&str; 30] = [
    "folder",
    "star",
    "heart",
    "user",
    "users",
    "briefcase",
    "building",
    "bank",
    "wallet",
    "receipt",
    "cart",
    "gift",
    "home",
    "car",
    "luggage",
    "cap",
    "book",
    "medical",
    "code",
    "palette",
    "camera",
    "music",
    "gamepad",
    "wrench",
    "mail",
    "globe",
    "cloud",
    "key",
    "shield",
    "leaf",
];

/// Every Cleis icon a folder, a space, a contact type or a page can take (03/12/2026: the same
/// set everywhere): the folder grid's first, then the Library's, then people's trades.
pub fn cleis_icons() -> &'static [&'static str] {
    static ALL: std::sync::OnceLock<Vec<&'static str>> = std::sync::OnceLock::new();
    ALL.get_or_init(|| {
        let mut v: Vec<&'static str> = FOLDER_ICONS.to_vec();
        // The icons of the retired contact types (14/12/2026) stay offered.
        for n in CLEIS_ICONS
            .iter()
            .chain(["mask", "mic", "ruler", "camera", "palette", "building"].iter())
        {
            if !v.contains(n) {
                v.push(n);
            }
        }
        v
    })
}

/// A folder's icon: the one chosen if this version knows it, else the folder.
pub fn folder_icon(chosen: Option<&str>) -> &'static str {
    chosen
        .and_then(|c| cleis_icons().iter().find(|n| **n == c))
        .copied()
        .unwrap_or("folder")
}

// ---------- side panels made wider or narrower (30/11/2026) ----------

/// What is dragged: a side panel's edge (`right`: the panel is on the right of the window, its
/// left edge is dragged).
#[derive(Clone)]
pub struct PanelDrag {
    pub key: &'static str,
    pub right: bool,
    pub min: f32,
    pub max: f32,
}

impl Render for PanelDrag {
    fn render(
        &mut self,
        _: &mut gpui_kit::Window,
        _: &mut gpui_kit::Context<Self>,
    ) -> impl IntoElement {
        div()
    }
}

/// A panel's width: the one being dragged, the one kept, or its own.
pub fn panel_width(
    s: &crate::app::Session,
    key: &str,
    default: gpui_kit::Pixels,
) -> gpui_kit::Pixels {
    if let Some((k, w)) = s.panel_drag
        && k == key
    {
        return px(w);
    }
    s.prefs
        .panel_widths
        .get(key)
        .map_or(default, |w| px(f32::from(*w)))
}

/// Makes `el` (a side panel) wider or narrower by its inner edge: the 6 px handle on that edge,
/// an accent line under the pointer, its width followed while dragged.
pub fn resizable(
    el: Stateful<Div>,
    drag: PanelDrag,
    t: &Tokens,
    cx: &mut gpui_kit::Context<crate::app::CleisApp>,
) -> Stateful<Div> {
    let line = t.primary;
    let d2 = drag.clone();
    let handle = div()
        .id(SharedString::from(format!("edge-{}", drag.key)))
        .absolute()
        .top_0()
        .bottom_0()
        .w(px(6.))
        .when(drag.right, |d| d.left(px(-3.)))
        .when(!drag.right, |d| d.right(px(-3.)))
        .cursor_col_resize()
        .group("panel-edge")
        .child(
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .left(px(2.))
                .w(px(2.))
                .invisible()
                .group_hover("panel-edge", |d| d.visible())
                .bg(line),
        )
        .tooltip(tip(crate::i18n::tr(
            "Drag to resize · click to put back its first width",
        )))
        .on_drag(drag.clone(), |_, _, _, cx| {
            cx.new(|_| crate::screens::dnd::NoGhost)
        })
        // 03/12/2026: a click (let go without moving: a drag never ends in a click) puts the
        // panel back to its first width.
        .on_click(cx.listener(move |this, _, _, cx| {
            cx.stop_propagation();
            this.reset_panel(drag.key, cx);
        }))
        .test_support();
    // 10/12/2026: painted last, or the next panel's grey rows (folders, groups) cover the
    // half of the edge that lies over them.
    el.relative()
        .child(gpui_kit::deferred(handle))
        .on_drag_move::<PanelDrag>(cx.listener(
            move |this, e: &gpui_kit::DragMoveEvent<PanelDrag>, _, cx| {
                let d = e.drag(cx);
                if d.key != d2.key {
                    return;
                }
                let w = if d.right {
                    f32::from(e.bounds.right() - e.event.position.x)
                } else {
                    f32::from(e.event.position.x - e.bounds.left())
                }
                .clamp(d.min, d.max)
                .round();
                if let Some(s) = this.session() {
                    s.panel_drag = Some((d.key, w));
                }
                cx.notify();
            },
        ))
}

impl crate::app::CleisApp {
    /// A panel back to its first width (a click on its edge).
    pub fn reset_panel(&mut self, key: &'static str, cx: &mut gpui_kit::Context<Self>) {
        if let Some(s) = self.session() {
            s.panel_drag = None;
        }
        if self
            .session()
            .is_some_and(|s| s.prefs.panel_widths.contains_key(key))
        {
            self.update_prefs(
                |p| {
                    p.panel_widths.remove(key);
                },
                cx,
            );
        }
        cx.notify();
    }

    /// A panel's edge let go: its width kept in the preferences.
    pub fn end_panel_resize(&mut self, cx: &mut gpui_kit::Context<Self>) {
        let Some((key, w)) = self.session().and_then(|s| s.panel_drag.take()) else {
            return;
        };
        self.update_prefs(
            |p| {
                p.panel_widths.insert(key.to_owned(), w as u16);
            },
            cx,
        );
    }
}

/// A text heading of a sidebar that folds what follows it (D-161: the calendar's Calendars,
/// People and From Cleis, the contacts' Labels): a click on it folds or unfolds, its arrow shows
/// on hover. `key` goes in `Preferences::folded_sections`.
pub fn fold_head(
    id: impl Into<SharedString>,
    key: &str,
    label: &str,
    folded: bool,
    t: &Tokens,
    cx: &mut gpui_kit::Context<crate::app::CleisApp>,
) -> Stateful<Div> {
    let id: SharedString = id.into();
    let group: SharedString = format!("{id}-g").into();
    let k = key.to_owned();
    div()
        .id(id)
        .group(group.clone())
        .flex()
        .items_center()
        .gap(px(4.))
        .h(px(28.))
        .px(px(8.))
        .mt(px(8.))
        .rounded(RADIUS_MD)
        .cursor_pointer()
        .text_size(TEXT_XS)
        .font_weight(W_MEDIUM)
        .text_color(t.text_muted)
        .child(crate::i18n::tr_owned(label))
        .child(
            div()
                .flex_none()
                .when(!folded, |d| {
                    d.invisible().group_hover(group.clone(), |d| d.visible())
                })
                .child(icon(
                    if folded { "chevronR" } else { "chevron" },
                    12.,
                    t.text_muted,
                )),
        )
        .child(div().flex_1())
        .tooltip(tip(if folded {
            crate::i18n::tr("Click to unfold")
        } else {
            crate::i18n::tr("Click to fold")
        }))
        .on_click(cx.listener(move |this, _, _, cx| {
            let k = k.clone();
            this.update_prefs(
                |p| {
                    if !p.folded_sections.remove(&k) {
                        p.folded_sections.insert(k);
                    }
                },
                cx,
            );
        }))
}

/// The heading of a panel pinned at the bottom of a sidebar (From Cleis, 01/12/2026): its
/// arrow always shown, up while folded (the panel opens upward), down while open; the panel
/// unrolls from the heading down. `key` in `Preferences::folded_sections` means open.
pub fn panel_head(
    id: impl Into<SharedString>,
    key: &'static str,
    label: &str,
    open: bool,
    t: &Tokens,
    cx: &mut gpui_kit::Context<crate::app::CleisApp>,
) -> Stateful<Div> {
    let k = key.to_owned();
    let id: SharedString = id.into();
    let sid = id.to_string();
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(4.))
        .h(px(24.))
        .px(px(10.))
        .rounded(RADIUS_MD)
        .cursor_pointer()
        .text_size(TEXT_XS)
        .font_weight(W_MEDIUM)
        .text_color(t.text_muted)
        .hover(|d| d.bg(t.surface_hover))
        .child(crate::i18n::tr_owned(label))
        .child(icon(
            if open { "chevron" } else { "chevronU" },
            12.,
            t.text_muted,
        ))
        .child(div().flex_1())
        .tooltip(tip(if open {
            crate::i18n::tr("Click to fold")
        } else {
            crate::i18n::tr("Click to unfold")
        }))
        .on_click(cx.listener(move |this, _, _, cx| {
            // D-184: folded, its lines roll up rather than vanish; unfolded, they unroll
            // (`fold_section`, keyed by the heading's id).
            this.mark_leaving(
                format!("{}-{sid}", if open { "fold" } else { "unfold" }),
                cx,
            );
            let k = k.clone();
            this.update_prefs(
                |p| {
                    if !p.folded_sections.remove(&k) {
                        p.folded_sections.insert(k);
                    }
                },
                cx,
            );
        }))
}

thread_local! {
    /// The height of each section's folders at the last frame they were drawn open (02/12/2026):
    /// what folding closes from, and unfolding opens to.
    static FOLD_HEIGHTS: std::cell::RefCell<std::collections::HashMap<String, f32>> =
        Default::default();
}

/// A new window measures its sections afresh (`fold_section`).
pub fn forget_fold_heights() {
    FOLD_HEIGHTS.with(|m| m.borrow_mut().clear());
}

/// The height a section of `fold_section` will have, known before it is first drawn (rows of a
/// fixed height): its first unrolling grows like the next ones instead of only fading in.
pub fn fold_height_hint(key: &str, h: f32) {
    FOLD_HEIGHTS.with(|m| {
        m.borrow_mut().entry(key.to_owned()).or_insert(h);
    });
}

/// A section's lines under its heading (02/12/2026: the side panels of the Vault and the
/// Contacts, the calendar's From Cleis and Reminders, the Library's toggle block): unfolded, they
/// unroll from the heading down (their height grows); folded, they roll up into it. Each plays
/// once, right after its click (`mark_leaving("unfold-<key>")` / `("fold-<key>")`): a section
/// drawn again for another reason (a side window resized, the panel moved) stays still. The
/// height is the one measured at the last open frame; never measured, the lines only fade in.
pub fn fold_section(
    s: &crate::app::Session,
    key: &str,
    folded: bool,
    sec: Div,
) -> Option<AnyElement> {
    use gpui_kit::AnimationExt;
    let full = FOLD_HEIGHTS.with(|m| m.borrow().get(key).copied());
    if folded {
        return leaving(s, &format!("fold-{key}")).map(|since| {
            div()
                .flex_none()
                .overflow_hidden()
                .child(sec)
                .with_animation(
                    ElementId::Name(format!("{key}-out-{since:?}").into()),
                    gpui_kit::Animation::new(std::time::Duration::from_millis(LEAVE_MS))
                        .with_easing(gpui_kit::ease_out_quint()),
                    move |d, v| d.max_h(px(full.unwrap_or(0.) * (1. - v))).opacity(1. - v),
                )
                .into_any_element()
        });
    }
    let k = key.to_owned();
    let measured = div()
        .flex_none()
        .on_children_prepainted(move |b, _, _| {
            if let Some(b) = b.first() {
                let h = f32::from(b.size.height);
                FOLD_HEIGHTS.with(|m| m.borrow_mut().insert(k.clone(), h));
            }
        })
        .child(sec);
    let Some(since) = leaving(s, &format!("unfold-{key}")) else {
        return Some(measured.into_any_element());
    };
    Some(
        div()
            .overflow_hidden()
            .child(measured)
            .with_animation(
                ElementId::Name(format!("{key}-in-{since:?}").into()),
                gpui_kit::Animation::new(std::time::Duration::from_millis(LEAVE_MS))
                    .with_easing(gpui_kit::ease_out_quint()),
                move |d, v| match full {
                    // Whole once there: what was added since the last frame is never clipped.
                    Some(h) if v < 1. => d.max_h(px(h * v)).opacity(0.4 + 0.6 * v),
                    Some(_) => d,
                    None => d.opacity(v),
                },
            )
            .into_any_element(),
    )
}

thread_local! {
    /// Where each option of a sliding segmented control lies (D-161): its left edge from the
    /// first option's, and its width, read at the last frame.
    static SEG_PLACES: std::cell::RefCell<std::collections::HashMap<String, Vec<(f32, f32)>>> =
        Default::default();
    static SEG_MOVES: Moves = Moves::default();
}

/// A segmented control whose highlight slides from the option left to the one chosen (D-161:
/// the calendar's Day / Week / Month, Table / Cards…), in `MOVE_MS`. `options` are its buttons
/// without a background of their own (`seg_option`); `key` names the control across frames.
pub fn slide_seg(key: &str, t: &Tokens, selected: usize, options: Vec<AnyElement>) -> Div {
    let k = key.to_owned();
    let places = SEG_PLACES.with(|m| m.borrow().get(key).cloned());
    let pill = places
        .as_ref()
        .and_then(|v| v.get(selected).copied())
        .map(|(x, w)| {
            let way = SEG_MOVES.with(|m| m.track(key, [x, w]));
            move_to(
                &format!("seg-{key}"),
                div()
                    .absolute()
                    .top(px(2.))
                    .bottom(px(2.))
                    .rounded(RADIUS_SM)
                    .bg(t.accent_soft),
                way,
                |d, x, w| d.left(px(2. + x)).w(px(w)),
            )
        });
    let skip = usize::from(pill.is_some());
    div()
        .relative()
        .flex()
        .flex_none()
        .p(px(2.))
        .gap(px(2.))
        .bg(t.bg)
        .border_1()
        .border_color(t.line_strong)
        .rounded(RADIUS_MD)
        // The pill first: the options are drawn over it.
        .children(pill)
        .children(options)
        .on_children_prepainted(move |bounds, window, _| {
            let opts = bounds.get(skip..).unwrap_or_default();
            let Some(first) = opts.first() else { return };
            let x0 = f32::from(first.origin.x);
            let v: Vec<(f32, f32)> = opts
                .iter()
                .map(|b| {
                    (
                        (f32::from(b.origin.x) - x0).round(),
                        f32::from(b.size.width).round(),
                    )
                })
                .collect();
            let changed = SEG_PLACES.with(|m| {
                let mut m = m.borrow_mut();
                let old = m.insert(k.clone(), v.clone());
                old.as_ref() != Some(&v)
            });
            // Measured for the first time (or moved): drawn again with the pill in place.
            if changed {
                window.refresh();
            }
        })
}

/// An option of `slide_seg`: its text lit when chosen, the pill under it.
pub fn seg_option(id: impl Into<ElementId>, t: &Tokens, on: bool) -> Stateful<Div> {
    div()
        .id(id)
        .relative()
        .h(px(22.))
        .px(px(10.))
        .flex()
        .items_center()
        .rounded(RADIUS_SM)
        .cursor_pointer()
        .font_weight(W_MEDIUM)
        .when(on, |d| d.text_color(t.accent_text))
        .when(!on, |d| {
            d.text_color(t.text_muted)
                .hover(|d| d.text_color(t.text).bg(t.surface_hover))
        })
}

/// `slide_seg` for a segmented box built by hand (`p(2)`, `border_1`, its options without a
/// background of their own): the highlight is drawn under the options and slides (D-161).
pub fn slide_under(key: &str, t: &Tokens, selected: usize, el: Div) -> Div {
    // 01/12/2026: in a column the wrapper would stretch and its background run past the
    // border; a row around it keeps it to the options' width.
    div().flex().child(
        slide_layer(key, selected, el, 3., t.accent_soft, RADIUS_SM)
            .bg(t.bg)
            .rounded(RADIUS_MD),
    )
}

/// The sliding highlight under the children of `el` (D-161): `inset` from `el`'s edge to its
/// first child (border and padding), the highlight's colour and corners. `el`'s own background
/// goes (the wrapper draws it, under the highlight).
pub fn slide_layer(
    key: &str,
    selected: usize,
    el: Div,
    inset: f32,
    colour: Hsla,
    radius: gpui_kit::Pixels,
) -> Div {
    let k = key.to_owned();
    let places = SEG_PLACES.with(|m| m.borrow().get(key).cloned());
    let pill = places
        .as_ref()
        .and_then(|v| v.get(selected).copied())
        .map(|(x, w)| {
            let way = SEG_MOVES.with(|m| m.track(key, [x, w]));
            move_to(
                &format!("seg-{key}"),
                div()
                    .absolute()
                    .top(px(inset))
                    .bottom(px(inset))
                    .rounded(radius)
                    .bg(colour),
                way,
                move |d, x, w| d.left(px(inset + x)).w(px(w)),
            )
        });
    div().relative().flex().flex_none().children(pill).child(
        el.bg(gpui_kit::transparent_black())
            .on_children_prepainted(move |bounds, window, _| {
                let Some(first) = bounds.first() else { return };
                let x0 = f32::from(first.origin.x);
                let v: Vec<(f32, f32)> = bounds
                    .iter()
                    .map(|b| {
                        (
                            (f32::from(b.origin.x) - x0).round(),
                            f32::from(b.size.width).round(),
                        )
                    })
                    .collect();
                let changed = SEG_PLACES.with(|m| {
                    let mut m = m.borrow_mut();
                    let old = m.insert(k.clone(), v.clone());
                    old.as_ref() != Some(&v)
                });
                if changed {
                    window.refresh();
                }
            }),
    )
}

/// A message at the bottom (D-161): it rises 6 px while fading in (150 ms), and fades out over
/// the last 250 ms of its `life`, then goes.
pub fn toast_in(key: &str, life: std::time::Duration, el: Div) -> gpui_kit::AnimationElement<Div> {
    use gpui_kit::AnimationExt;
    let ms = life.as_millis().max(500) as f32;
    let (fin, fout) = (150. / ms, 250. / ms);
    el.relative().with_animation(
        ElementId::Name(format!("toast-{key}").into()),
        gpui_kit::Animation::new(life.max(std::time::Duration::from_millis(500))),
        move |d, v| {
            let up = (v / fin).min(1.);
            let up = 1. - (1. - up).powi(3);
            let down = ((1. - v) / fout).min(1.);
            d.opacity(up * down).top(px((1. - up) * 6.))
        },
    )
}

/// A side window shown again (D-161): it slides in from its edge while fading in, 150 ms.
/// How long a side window takes to go (01/12/2026).
pub const LEAVE_MS: u64 = 180;

/// A side window still going away: drawn while it slides out.
pub fn leaving(s: &crate::app::Session, key: &str) -> Option<std::time::Instant> {
    s.leaving
        .get(key)
        .copied()
        .filter(|t| t.elapsed() < std::time::Duration::from_millis(LEAVE_MS + 60))
}

/// A side window sliding out towards its edge: its width closes from `width` to nothing while
/// it fades, the days or the list beside it widening in step. `since` starts it once.
pub fn side_out(
    key: &str,
    since: std::time::Instant,
    right: bool,
    width: f32,
    el: impl IntoElement,
) -> gpui_kit::AnimationElement<gpui_kit::Div> {
    use gpui_kit::AnimationExt;
    div()
        .h_full()
        .flex_none()
        .overflow_hidden()
        .flex()
        .when(right, |d| d.justify_start())
        .child(div().h_full().flex_none().w(px(width)).child(el))
        .with_animation(
            ElementId::Name(format!("{key}-out-{since:?}").into()),
            gpui_kit::Animation::new(std::time::Duration::from_millis(LEAVE_MS))
                .with_easing(gpui_kit::ease_out_quint()),
            move |d, v| d.w(px(width * (1. - v))).opacity(1. - v),
        )
}

pub fn side_in<E: Styled + IntoElement + 'static>(
    key: impl Into<SharedString>,
    right: bool,
    el: E,
) -> gpui_kit::AnimationElement<E> {
    use gpui_kit::AnimationExt;
    el.with_animation(
        ElementId::Name(key.into()),
        gpui_kit::Animation::new(std::time::Duration::from_millis(PAGE_MS))
            .with_easing(gpui_kit::ease_out_quint()),
        move |d, v| {
            let off = px((1. - v) * if right { 16. } else { -16. });
            d.opacity(v).ml(off)
        },
    )
}

/// A tick appearing in a box (D-161): it grows from the middle while fading in, 120 ms.
pub fn tick_in(colour: Hsla, size: f32) -> gpui_kit::AnimationElement<Div> {
    use gpui_kit::AnimationExt;
    div()
        .flex()
        .items_center()
        .justify_center()
        .child(icon("check", size, colour))
        .with_animation(
            "tick-in",
            gpui_kit::Animation::new(std::time::Duration::from_millis(MENU_MS))
                .with_easing(gpui_kit::ease_out_quint()),
            move |d, v| {
                d.opacity(v)
                    .size(px(size * (0.4 + 0.6 * v)))
                    .overflow_hidden()
            },
        )
}

/// The background of the row chosen in a sidebar (D-161): it fades in under the row's content,
/// 120 ms. Put it first in a `relative` row.
pub fn active_bg(t: &Tokens) -> gpui_kit::AnimationElement<Div> {
    use gpui_kit::AnimationExt;
    div()
        .absolute()
        .inset_0()
        .rounded(RADIUS_MD)
        .bg(t.accent_soft)
        .with_animation(
            "active-bg",
            gpui_kit::Animation::new(std::time::Duration::from_millis(MENU_MS))
                .with_easing(gpui_kit::ease_out_quint()),
            |d, v| d.opacity(v),
        )
}

/// Where the children of a row lay at the last frame (`slide_layer`'s measure, for drawings of
/// their own: the top bar's tab outline, D-161), from the first child's left edge.
pub fn row_places(key: &str) -> Option<Vec<(f32, f32)>> {
    SEG_PLACES.with(|m| m.borrow().get(key).cloned())
}

/// Measures the children of a row from the `skip`-th on (`on_children_prepainted`).
pub fn measure_row(
    key: &str,
    skip: usize,
) -> impl Fn(Vec<gpui_kit::Bounds<gpui_kit::Pixels>>, &mut gpui_kit::Window, &mut gpui_kit::App) + 'static
{
    let k = key.to_owned();
    move |bounds, window, _| {
        let opts = bounds.get(skip..).unwrap_or_default();
        let Some(first) = opts.first() else { return };
        let x0 = f32::from(first.origin.x);
        let v: Vec<(f32, f32)> = opts
            .iter()
            .map(|b| {
                (
                    (f32::from(b.origin.x) - x0).round(),
                    f32::from(b.size.width).round(),
                )
            })
            .collect();
        let changed = SEG_PLACES.with(|m| {
            let mut m = m.borrow_mut();
            let old = m.insert(k.clone(), v.clone());
            old.as_ref() != Some(&v)
        });
        if changed {
            window.refresh();
        }
    }
}

/// The way of `key` to `to` (see `Moves::track`), kept with the sliding highlights.
pub fn slide_track(key: &str, to: [f32; 2]) -> ([f32; 2], [f32; 2]) {
    SEG_MOVES.with(|m| m.track(key, to))
}

/// A box to tick, 14 px (rows of a table, on / off entries of a menu); `some`: a part of the
/// rows ticked (a dash).
pub fn tick_box_some(t: &Tokens, on: bool, some: bool) -> Div {
    tick_box_with(t, on, some, t.line_strong)
}

fn tick_box_with(t: &Tokens, on: bool, some: bool, _off_border: Hsla) -> Div {
    tick_box_in(t, on, some, t.accent_text, t.bg)
}

/// The one checkbox of Cleis (mockup 71a, 10/12/2026): 16 px, 4 px corners; off, a faint
/// border; on, filled, its tick growing in (D-161); some ticked, a dash.
fn tick_box_in(t: &Tokens, on: bool, some: bool, fill: Hsla, ink: Hsla) -> Div {
    div()
        .size(px(16.))
        .flex_none()
        .rounded(RADIUS_SM)
        .border_1()
        .border_color(if on || some { fill } else { t.text_faint })
        .when(on, |d| d.bg(fill))
        .flex()
        .items_center()
        .justify_center()
        .when(on, |d| d.child(tick_in(ink, 12.)))
        .when(some && !on, |d| {
            d.child(div().w(px(8.)).h(px(2.)).rounded_full().bg(fill))
        })
}

/// The box of an on / off entry of a menu, or of any choice ticked.
pub fn tick_box(t: &Tokens, on: bool) -> Div {
    tick_box_in(t, on, false, t.accent_text, t.bg)
}

/// The box in a calendar's or a person's colour (their row in the Calendar's sidebar).
pub fn tick_box_coloured(t: &Tokens, on: bool, colour: Hsla) -> Div {
    let ink = if colour.l > 0.62 {
        t.bg
    } else {
        gpui_kit::white()
    };
    tick_box_in(t, on, false, colour, ink)
}

/// What Enter does on a line of a picker.
pub type NavAct = std::rc::Rc<
    dyn Fn(&mut crate::app::CleisApp, &mut Window, &mut gpui_kit::Context<crate::app::CleisApp>),
>;

/// The lines of the open picker (a search box over a list) that the keyboard reaches (D-184):
/// Up and Down move the line chosen, the list scrolls to it, Enter does what a click does. The
/// first line is chosen while typing, so Enter takes the top result. Filled at each render.
#[derive(Default)]
pub struct KeyNav {
    sel: std::cell::Cell<usize>,
    acts: std::cell::RefCell<Vec<(Option<usize>, NavAct)>>,
    query: std::cell::RefCell<String>,
    /// The list that scrolls (its children are the lines, from 0).
    pub scroll: gpui_kit::ScrollHandle,
}

impl KeyNav {
    /// A render of the picker starts; a new search chooses the first line again.
    pub fn begin(&self, key: &str) {
        if *self.query.borrow() != key {
            *self.query.borrow_mut() = key.to_owned();
            self.sel.set(0);
        }
        self.acts.borrow_mut().clear();
    }

    /// A line: `child` its place in the scrolled list (`None`: outside it). Whether it is the
    /// line chosen.
    pub fn line(&self, child: Option<usize>, act: NavAct) -> bool {
        let mut a = self.acts.borrow_mut();
        a.push((child, act));
        a.len() - 1 == self.sel.get()
    }

    /// Up (-1) or Down (+1): the next line, the list scrolled to it.
    pub fn step(&self, by: i32) {
        let n = self.acts.borrow().len();
        if n == 0 {
            return;
        }
        let i = (self.sel.get() as i32 + by).rem_euclid(n as i32) as usize;
        self.sel.set(i);
        if let Some(Some(c)) = self.acts.borrow().get(i).map(|x| x.0) {
            self.scroll.scroll_to_item(c);
        }
    }

    /// What Enter does now.
    pub fn chosen(&self) -> Option<NavAct> {
        self.acts.borrow().get(self.sel.get()).map(|x| x.1.clone())
    }

    /// The lines last drawn were drawn for `key` (a search typed and Enter at once: not yet).
    pub fn is_for(&self, key: &str) -> bool {
        *self.query.borrow() == key && !self.acts.borrow().is_empty()
    }

    /// A picker closed: the next one starts at its top.
    pub fn reset(&self) {
        self.sel.set(0);
        self.query.borrow_mut().clear();
        self.acts.borrow_mut().clear();
    }
}

/// A picker's box that Up and Down reach (the search box inside it keeps the keyboard).
pub fn key_nav<E: gpui_kit::InteractiveElement>(
    el: E,
    cx: &mut gpui_kit::Context<crate::app::CleisApp>,
) -> E {
    el.capture_action(
        cx.listener(|this, _: &gpui_kit::component::input::MoveUp, _, cx| {
            if let Some(s) = this.session() {
                cx.stop_propagation();
                s.nav.step(-1);
            }
            cx.notify();
        }),
    )
    .capture_action(
        cx.listener(|this, _: &gpui_kit::component::input::MoveDown, _, cx| {
            if let Some(s) = this.session() {
                cx.stop_propagation();
                s.nav.step(1);
            }
            cx.notify();
        }),
    )
}

impl crate::app::CleisApp {
    /// Enter in a picker's search box: what a click on the line chosen does.
    pub fn nav_enter(&mut self, window: &mut Window, cx: &mut gpui_kit::Context<Self>) {
        let act = self.session().and_then(|s| s.nav.chosen());
        if let Some(act) = act {
            act(self, window, cx);
            cx.notify();
        }
    }
}

/// Health and Activity (D-184, mockup 55d): Settings' frame, a list on the left (what to show)
/// and the page in the middle.
pub fn tool_frame(
    id: &'static str,
    s: &crate::app::Session,
    t: &Tokens,
    nav: Div,
    body: impl IntoElement,
    cx: &mut gpui_kit::Context<crate::app::CleisApp>,
) -> Div {
    div()
        .flex_1()
        .min_h_0()
        .flex()
        .child(
            div()
                .id(SharedString::from(format!("{id}-nav")))
                .w(px(220.))
                .flex_none()
                .h_full()
                .overflow_y_scroll()
                .bg(t.surface)
                .border_r_1()
                .border_color(t.line)
                .p(px(8.))
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(nav),
        )
        .child(crate::scroll::area(
            id,
            &s.scrolls,
            div()
                .id(id)
                .flex_1()
                .overflow_y_scroll()
                .px(px(32.))
                .py(px(24.))
                .child(
                    div()
                        .max_w(px(1100.))
                        .mx_auto()
                        .flex()
                        .flex_col()
                        .gap(px(16.))
                        .child(body),
                ),
            t,
            cx,
        ))
}

/// The width button (D-184): `widen` or `narrow`, whichever a click does; when it changes, the new
/// arrows open out (or close in) from the middle rather than swap at once.
pub fn width_button(id: &'static str, t: &Tokens, wide: bool) -> Stateful<Div> {
    use gpui_kit::AnimationExt;
    let hover = t.surface_hover;
    let text = t.text;
    // 03/12/2026: the full-screen arrows of the media viewer (user's request).
    let name = if wide { "shrink" } else { "expand" };
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(CONTROL_SM)
        .rounded(RADIUS_MD)
        .cursor_pointer()
        .text_color(t.text_muted)
        .hover(move |s| s.bg(hover).text_color(text))
        .child(
            svg()
                .path(SharedString::from(format!("icons/{name}.svg")))
                .size(px(16.))
                .flex_none()
                .text_color(t.text_muted)
                .with_animation(
                    ElementId::Name(format!("{id}-{name}").into()),
                    gpui_kit::Animation::new(std::time::Duration::from_millis(MOVE_MS))
                        .with_easing(gpui_kit::ease_out_quint()),
                    move |d, v| {
                        let from = if wide { 1.35 } else { 0.55 };
                        let k = from + (1. - from) * v;
                        d.with_transformation(gpui_kit::Transformation::scale(gpui_kit::size(
                            k, 1.,
                        )))
                    },
                ),
        )
}

/// Diagonal stripes over a box (mockup 59d: someone's private event, "Busy"): put as the first
/// child of a `relative`, `overflow_hidden` box.
pub fn hatch(colour: Hsla) -> impl IntoElement {
    gpui_kit::canvas(
        |_, _, _| (),
        move |b, _, window, _| {
            use gpui_kit::{PathBuilder, point};
            let (x0, y0) = (f32::from(b.origin.x), f32::from(b.origin.y));
            let (w, h) = (f32::from(b.size.width), f32::from(b.size.height));
            let mut pb = PathBuilder::stroke(px(1.5));
            // Lines x + y = c, cut to the box.
            let mut c = 3.;
            while c < w + h {
                let (ax, ay) = (c.min(w), c - c.min(w));
                let (by, bx) = (c.min(h), c - c.min(h));
                pb.move_to(point(px(x0 + ax), px(y0 + ay)));
                pb.line_to(point(px(x0 + bx), px(y0 + by)));
                c += 7.;
            }
            if let Ok(path) = pb.build() {
                window.paint_path(path, colour);
            }
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

/// A scrolling area inside a page that scrolls too (07/12/2026): put on a parent of the area
/// (`handle` tracks it), the wheel scrolls the area first and reaches the page only once the
/// area is at its end. The area's own listener runs before this one (children first), so its
/// offset already holds this turn of the wheel: still within its range, it took all of it.
pub fn scroll_first<E: InteractiveElement>(el: E, handle: gpui_kit::ScrollHandle) -> E {
    el.on_scroll(move |ev, _, cx| {
        let o = handle.offset();
        let m = handle.max_offset();
        let d = ev.delta.pixel_delta(px(16.));
        let within =
            |v: gpui_kit::Pixels, max: gpui_kit::Pixels| v <= px(0.5) && v >= -max - px(0.5);
        let took = (d.y != gpui_kit::Pixels::ZERO && m.y > px(0.) && within(o.y, m.y))
            || (d.x != gpui_kit::Pixels::ZERO && m.x > px(0.) && within(o.x, m.x));
        if took {
            cx.stop_propagation();
        }
    })
}

/// A card's colour bar at its left edge, cut by the card's rounded corners (08/12/2026: a
/// straight bar showed its square ends past them). Put in the card (`relative`), over its
/// border: `radius` is the card's.
pub fn left_bar(colour: Hsla, radius: f32, width: f32) -> impl IntoElement {
    gpui_kit::canvas(
        |_, _, _| (),
        move |b, _, window, _| {
            use gpui_kit::{PathBuilder, point};
            let (x0, y0) = (f32::from(b.origin.x), f32::from(b.origin.y));
            let h = f32::from(b.size.height);
            let r = radius.min(h / 2.);
            let edge = x0 + width;
            let p = |x: f32, y: f32| point(px(x.min(edge)), px(y));
            let mut pb = PathBuilder::fill();
            // Down the left edge: the top arc from its top, then the bottom one.
            let steps = 12;
            let (cx, top_cy, bot_cy) = (x0 + r, y0 + r, y0 + h - r);
            pb.move_to(p(edge, y0));
            for i in 0..=steps {
                let a = std::f32::consts::FRAC_PI_2 * i as f32 / steps as f32;
                pb.line_to(p(cx - r * a.sin(), top_cy - r * a.cos()));
            }
            for i in 0..=steps {
                let a = std::f32::consts::FRAC_PI_2 * i as f32 / steps as f32;
                pb.line_to(p(cx - r * a.cos(), bot_cy + r * a.sin()));
            }
            pb.line_to(p(edge, y0 + h));
            pb.close();
            if let Ok(path) = pb.build() {
                window.paint_path(path, colour);
            }
        },
    )
    .absolute()
    .top(px(-1.))
    .bottom(px(-1.))
    .left(px(-1.))
    .right(px(-1.))
}

/// The rounded frame of a box whose children reach its corners (08/12/2026): GPUI clips
/// children to a rectangle, so their square corners showed past the frame. Painted last in the
/// box: the room outside the curve in `outside` (what is behind the box), then the frame's
/// line. `radius` is the box's; the box has a 1 px border (the caps cover it).
pub fn corner_caps(radius: f32, outside: Hsla, line: Hsla) -> impl IntoElement {
    gpui_kit::canvas(
        |_, _, _| (),
        move |b, _, window, _| {
            use gpui_kit::{PathBuilder, point};
            let (x0, y0) = (f32::from(b.origin.x), f32::from(b.origin.y));
            let (w, h) = (f32::from(b.size.width), f32::from(b.size.height));
            let (x1, y1) = (x0 + w, y0 + h);
            let p = |x: f32, y: f32| point(px(x), px(y));
            // A quarter circle as one cubic.
            const K: f32 = 0.552_284_8;
            let r = radius;
            for (cx, cy, sx, sy) in [
                (x0, y0, 1., 1.),
                (x1, y0, -1., 1.),
                (x1, y1, -1., -1.),
                (x0, y1, 1., -1.),
            ] {
                let mut pb = PathBuilder::fill();
                pb.move_to(p(cx, cy));
                pb.line_to(p(cx + sx * r, cy));
                pb.cubic_bezier_to(
                    p(cx, cy + sy * r),
                    p(cx + sx * r * (1. - K), cy),
                    p(cx, cy + sy * r * (1. - K)),
                );
                pb.close();
                if let Ok(path) = pb.build() {
                    window.paint_path(path, outside);
                }
            }
            // The line, half a pixel in.
            let (a, bx, c, d) = (x0 + 0.5, x1 - 0.5, y0 + 0.5, y1 - 0.5);
            let r = (radius - 0.5).max(0.);
            let k = r * K;
            let mut pb = PathBuilder::stroke(px(1.));
            pb.move_to(p(a + r, c));
            pb.line_to(p(bx - r, c));
            pb.cubic_bezier_to(p(bx, c + r), p(bx - r + k, c), p(bx, c + r - k));
            pb.line_to(p(bx, d - r));
            pb.cubic_bezier_to(p(bx - r, d), p(bx, d - r + k), p(bx - r + k, d));
            pb.line_to(p(a + r, d));
            pb.cubic_bezier_to(p(a, d - r), p(a + r - k, d), p(a, d - r + k));
            pb.line_to(p(a, c + r));
            pb.cubic_bezier_to(p(a + r, c), p(a, c + r - k), p(a + r - k, c));
            pb.close();
            if let Ok(path) = pb.build() {
                window.paint_path(path, line);
            }
        },
    )
    .absolute()
    .top(px(-1.))
    .bottom(px(-1.))
    .left(px(-1.))
    .right(px(-1.))
}

thread_local! {
    /// The window's size at its last drawing (the selection bar sits at its bottom).
    pub static WINDOW: std::cell::Cell<(f32, f32)> = const { std::cell::Cell::new((0., 0.)) };
}

/// The bar of things picked together (mockup 71b, 10/12/2026), the same in every tab: how
/// many, a line, the actions, a line, the cross.
/// 10/12/2026 (user's request): the bar of the items picked, always at the same place at the
/// bottom of the window, whatever list holds them (it sat at the bottom of a table shown in a
/// page). Laid over everything; only the bar takes the pointer.
pub fn pick_pill(
    id: &'static str,
    t: &Tokens,
    n: usize,
    actions: Vec<AnyElement>,
    clear: AnyElement,
) -> Div {
    let (w, h) = WINDOW.with(|c| c.get());
    let bar = pick_bar(id, t, n, actions, clear);
    if w <= 0. || h <= 0. {
        return div()
            .absolute()
            .left_0()
            .right_0()
            .bottom(px(16.))
            .flex()
            .justify_center()
            .child(bar);
    }
    div().absolute().child(
        gpui_kit::deferred(
            gpui_kit::anchored()
                .position_mode(gpui_kit::AnchoredPositionMode::Window)
                .position(gpui_kit::point(px(0.), px(0.)))
                .child(
                    div()
                        .w(px(w))
                        .h(px(h))
                        .flex()
                        .flex_col()
                        .justify_end()
                        .items_center()
                        .pb(STATUSBAR_H + px(24.))
                        .child(bar),
                ),
        )
        .with_priority(1),
    )
}

fn pick_bar(
    id: &'static str,
    t: &Tokens,
    n: usize,
    actions: Vec<AnyElement>,
    clear: AnyElement,
) -> impl IntoElement {
    // 15/12/2026, 12:52: the bar rises into place (16 px, a little short of its size first)
    // each time a selection starts, instead of the 4 px drop of a menu.
    use gpui_kit::AnimationExt;
    div().child(
        div()
            .id(id)
            .occlude()
            .h(px(40.))
            .px(px(6.))
            .flex()
            .items_center()
            .gap(px(4.))
            .rounded(RADIUS_LG)
            .bg(t.surface_raised)
            .border_1()
            .border_color(t.line_strong)
            .shadow_lg()
            .child(
                div()
                    .px(px(10.))
                    .text_size(TEXT_SM)
                    .font_weight(W_MEDIUM)
                    .whitespace_nowrap()
                    .child(crate::trf!("{} selected", n)),
            )
            .child(div().w(px(1.)).h(px(20.)).bg(t.line))
            .children(actions)
            .child(div().w(px(1.)).h(px(20.)).bg(t.line))
            .child(clear)
            .test_support()
            .with_animation(
                ElementId::Name(format!("{id}-rise").into()),
                gpui_kit::Animation::new(std::time::Duration::from_millis(MENU_MS + 80))
                    .with_easing(gpui_kit::ease_out_quint()),
                |d, v| d.opacity(v).mb(px((v - 1.) * 16.)).mt(px((1. - v) * 16.)),
            ),
    )
}

thread_local! {
    /// Mockup 73g: where each copy of the background picture sat at the last frame (its box's
    /// top-left corner in the window), so the copy shows the part of the picture under it.
    static BACKDROPS: std::cell::RefCell<std::collections::HashMap<String, gpui_kit::Point<gpui_kit::Pixels>>> =
        Default::default();
}

/// Mockup 73g: the background picture under a part of the window, cut to the part's box and
/// lined up with the window, then the part's own colour over it (`tint`, at the backing's
/// opacity). `None` without a picture or where the part keeps its colour opaque. Put it as the
/// first child of a `relative` element (it fills it); the element itself gets no background.
pub fn backdrop(
    key: impl Into<String>,
    s: &crate::app::Session,
    t: &Tokens,
    tint: gpui_kit::Hsla,
) -> Option<Div> {
    let img = s.background.as_ref()?.1.clone()?;
    if tint.a >= 1. {
        return None;
    }
    let key: String = key.into();
    let at = BACKDROPS
        .with(|m| m.borrow().get(&key).copied())
        .unwrap_or_default();
    let o = f32::from(s.prefs.background_opacity.min(100)) / 100.;
    let (w, h) = WINDOW.with(|c| c.get());
    let base = gpui_kit::Hsla { a: 1., ..t.bg };
    Some(
        div()
            .absolute()
            .inset_0()
            .overflow_hidden()
            .bg(base)
            .child(
                gpui_kit::canvas(
                    move |b, window, _| {
                        let moved = BACKDROPS.with(|m| {
                            m.borrow_mut().insert(key.clone(), b.origin) != Some(b.origin)
                        });
                        if moved {
                            window.refresh();
                        }
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .inset_0(),
            )
            .child(
                div()
                    .absolute()
                    .left(-at.x)
                    .top(-at.y)
                    .w(px(w))
                    .h(px(h))
                    .opacity(o)
                    .child(
                        gpui_kit::img(img)
                            .size_full()
                            .object_fit(gpui_kit::ObjectFit::Cover),
                    ),
            )
            .child(div().absolute().inset_0().bg(tint)),
    )
}

/// Mockup 73g: a side panel's colour (sidebar, inspector) — over the picture when the picture
/// shows in the side panels. In place of `.bg(t.surface)`, before any child.
pub fn side_bg<E: ParentElement + Styled>(
    el: E,
    key: &str,
    s: &crate::app::Session,
    t: &Tokens,
) -> E {
    match backdrop(format!("side-{key}"), s, t, t.surface) {
        Some(b) => el.relative().child(b),
        None => el.bg(t.surface),
    }
}

/// Mockup 80b, option B (D-264, choice of 14/12 16:37): a name or a title typed in place.
/// At rest a dashed line under it; under the pointer its box in the accent (1 px); while
/// typing the field's own accent ring (drawn over the line). `input` keeps its appearance:
/// its border and its background are made clear here.
pub fn in_place(id: &str, t: &Tokens, input: impl Styled + IntoElement) -> Div {
    let group: SharedString = format!("in-place-{id}").into();
    let clear = Hsla::transparent_black();
    div()
        .relative()
        .w_full()
        .group(group.clone())
        .child(
            div()
                .absolute()
                .left_0()
                .right_0()
                .bottom_0()
                .h(px(1.))
                .border_b_1()
                .border_dashed()
                .border_color(t.line_strong),
        )
        .child(input.border_color(clear).bg(clear))
        .child(
            div()
                .absolute()
                .inset_0()
                .rounded(RADIUS_MD)
                .border_1()
                .border_color(t.focus)
                .invisible()
                .group_hover(group, |s| s.visible()),
        )
}

/// Mockup 80c (D-264): a field that must be filled left empty: an orange border around it
/// (`on`), its triangle given by [`needed_icon`].
pub fn needed(t: &Tokens, on: bool, el: impl IntoElement) -> Div {
    div()
        .w_full()
        .rounded(RADIUS_MD)
        .when(on, |d| d.border_1().border_color(t.warning_text))
        .child(el)
}

/// Mockup 80c: the warning triangle of a needed field, at its right; its tooltip says what is
/// needed.
pub fn needed_icon(id: impl Into<ElementId>, t: &Tokens, why: &'static str) -> impl IntoElement {
    div()
        .id(id)
        .flex()
        .items_center()
        .child(icon("warn", 14., t.warning_text))
        .tooltip(tip(crate::i18n::tr(why)))
        .test_support()
}

/// Cleis' own icons offered for a page (the "Cleis icons" tab).
pub const CLEIS_ICONS: &[&str] = &[
    "file",
    "table",
    "folder",
    "calendar",
    "users",
    "user",
    "key",
    "flag",
    "kanban",
    "star",
    "book",
    "journal",
    "note",
    "briefcase",
    "building",
    "globe",
    "home",
    "camera",
    "video",
    "music",
    "palette",
    "code",
    "wrench",
    "gear",
    "lock",
    "shield",
    "mail",
    "phone",
    "chain",
    "heart",
    "leaf",
    "receipt",
    "wallet",
    "euro",
    "cart",
    "car",
    "luggage",
    "server",
    "laptop",
    "pulse",
    "sparkle",
    "bell",
    "clock",
    "list",
    "checkbox",
    // D-184: more of Cleis' own icons.
    "rocket",
    "target",
    "trophy",
    "award",
    "bulb",
    "chart",
    "pie",
    "board",
    "database",
    "pin",
    "map",
    "compass",
    "send",
    "message",
    "inbox",
    "megaphone",
    "coffee",
    "cake",
    "gift",
    "film",
    "image",
    "headphones",
    "mic",
    "play",
    "gamepad",
    "bag",
    "tag",
    "ticket",
    "bookmark",
    "box",
    "archive",
    "truck",
    "clip",
    "scissors",
    "printer",
    "pen",
    "ruler",
    "cube",
    "anchor",
    "sun",
    "moon",
    "cloud",
    "umbrella",
    "tree",
    "flame",
    "bolt",
    "paw",
    "hourglass",
    "bank",
    "cap",
    "medical",
    "smile",
    "fingerprint",
];
