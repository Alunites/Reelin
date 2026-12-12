//! Time and duration blocks that turn like a timer (29/11/2026; one block, 30/11/2026): hours
//! and minutes in one box; the mouse wheel, the arrows shown on hover or ↑ ↓ change them, the
//! minutes by 5, their values rolling; digits typed set them.

use crate::app::{CleisApp, Session};
use crate::theme::*;
use gpui_kit::TestSupportExt;
use gpui_kit::prelude::*;
use gpui_kit::{Context, FocusHandle, SharedString, Window, div, px};
use std::collections::BTreeMap;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Hash)]
pub enum SpinField {
    Start,
    End,
    Time,
    Duration,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Hash)]
pub enum Part {
    H,
    M,
}

/// The boxes' keyboard and what is being typed in one.
#[derive(Default)]
pub struct Spins {
    pub focus: BTreeMap<(SpinField, Part), FocusHandle>,
    pub typed: Option<((SpinField, Part), String)>,
    /// Wheel distance not yet turned into a step (trackpads send small moves).
    pub wheel: f32,
    /// The last part turned (its box, up or down, a count): its values roll (30/11/2026).
    pub rolled: Option<((SpinField, Part), bool, u64)>,
    /// The block under the pointer, and how many times it was entered (its arrows open again).
    pub hover: Option<(SpinField, u64)>,
    pub hovers: u64,
}

impl Spins {
    pub fn new(cx: &mut Context<CleisApp>) -> Self {
        let mut focus = BTreeMap::new();
        for f in [
            SpinField::Start,
            SpinField::End,
            SpinField::Time,
            SpinField::Duration,
        ] {
            for p in [Part::H, Part::M] {
                focus.insert((f, p), cx.focus_handle());
            }
        }
        Self {
            focus,
            typed: None,
            wheel: 0.,
            rolled: None,
            hover: None,
            hovers: 0,
        }
    }
}

fn field_id(f: SpinField) -> &'static str {
    match f {
        SpinField::Start => "start",
        SpinField::End => "end",
        SpinField::Time => "time",
        SpinField::Duration => "duration",
    }
}

/// The minutes a box shows.
pub fn value_of(s: &Session, f: SpinField) -> u32 {
    let Some(w) = s.agenda.form.as_ref() else {
        return 0;
    };
    match f {
        SpinField::Start => u32::from(w.start),
        SpinField::End => u32::from(w.end),
        SpinField::Time => u32::from(w.time.unwrap_or(9 * 60)),
        SpinField::Duration => w.duration,
    }
}

/// One step of a part: hours by one, minutes to the next multiple of 5 (each part turns on its
/// own, like a timer's wheels).
pub fn step(value: u32, part: Part, up: bool, max_h: u32) -> u32 {
    let (h, m) = (value / 60, value % 60);
    match part {
        Part::H => {
            let h = if up {
                if h >= max_h { 0 } else { h + 1 }
            } else if h == 0 {
                max_h
            } else {
                h - 1
            };
            h * 60 + m
        }
        Part::M => {
            let m = if up {
                (m / 5 + 1) * 5 % 60
            } else if m % 5 != 0 {
                m / 5 * 5
            } else {
                (m + 55) % 60
            };
            h * 60 + m
        }
    }
}

fn max_hours(f: SpinField) -> u32 {
    if f == SpinField::Duration { 24 } else { 23 }
}

/// Height of a value in the block, and of the arrows shown above and below it on hover.
const ROW: f32 = 30.;
const STRIP: f32 = 12.;

/// The block (30/11/2026): hours and minutes side by side in one box, a 1 px line between;
/// the values roll like an iOS picker when they change. With the pointer over it, the box
/// grows up and down into one piece per part, ▲ value ▼ (as Android's timer), no line between
/// the arrows and the value.
pub fn spin(
    s: &Session,
    f: SpinField,
    window: &Window,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> impl IntoElement {
    let v = value_of(s, f);
    let duration = f == SpinField::Duration;
    let form = s.agenda.form.as_ref();
    let typed = form.and_then(|w| w.spins.typed.as_ref()).cloned();
    let rolled = form.and_then(|w| w.spins.rolled);
    let hover = form.and_then(|w| w.spins.hover).filter(|(hf, _)| *hf == f);
    let block_id = SharedString::from(format!("spin-{}-block", field_id(f)));
    let any_focus = [Part::H, Part::M].iter().any(|p| {
        form.and_then(|w| w.spins.focus.get(&(f, *p)))
            .is_some_and(|h| h.is_focused(window))
    });
    let text_of = |value: u32, p: Part| match p {
        Part::H if duration => format!("{} h", value / 60),
        Part::H => format!("{:02}", value / 60),
        Part::M if duration => format!("{:02} min", value % 60),
        Part::M => format!("{:02}", value % 60),
    };
    let width = |p: Part| match (duration, p) {
        (true, Part::H) => 46.,
        (true, Part::M) => 58.,
        _ => 34.,
    };
    // A part's value: the one shown, with its neighbours above and below, rolled into place.
    let part = |p: Part, cx: &mut Context<CleisApp>| {
        let focus = form.and_then(|w| w.spins.focus.get(&(f, p)).cloned());
        let focused = focus.as_ref().is_some_and(|h| h.is_focused(window));
        let id = format!(
            "spin-{}-{}",
            field_id(f),
            if p == Part::H { "h" } else { "m" }
        );
        let max_h = max_hours(f);
        let current = match &typed {
            Some(((tf, tp), text)) if *tf == f && *tp == p => text.clone(),
            _ => text_of(v, p),
        };
        let prev = text_of(step(v, p, false, max_h), p);
        let next = text_of(step(v, p, true, max_h), p);
        let roll = rolled.filter(|r| r.0 == (f, p));
        let row = |text: String, main: bool| {
            div()
                .h(px(ROW))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .when(!main, |d| d.text_color(t.text_faint))
                .child(text)
        };
        let column = div()
            .absolute()
            .left_0()
            .right_0()
            .top(px(-ROW))
            .flex()
            .flex_col()
            .child(row(prev, false))
            .child(row(current, true))
            .child(row(next, false));
        let column: gpui_kit::AnyElement = match roll {
            Some((_, up, seq)) => {
                use gpui_kit::AnimationExt;
                column
                    .with_animation(
                        SharedString::from(format!("{id}-roll-{seq}")),
                        gpui_kit::Animation::new(std::time::Duration::from_millis(180))
                            .with_easing(gpui_kit::ease_out_quint()),
                        move |d, k| {
                            // The old value was where its neighbour is now: it slides away.
                            let from = if up { 0. } else { -2. * ROW };
                            d.top(px(from + (-ROW - from) * k))
                        },
                    )
                    .into_any_element()
            }
            None => column.into_any_element(),
        };
        let mut b = div()
            .id(SharedString::from(id.clone()))
            .relative()
            .w_full()
            .h(px(ROW))
            .flex_none()
            .overflow_hidden()
            .cursor_ns_resize()
            .when(focused, |d| d.bg(t.accent_soft).text_color(t.accent_text))
            .child(column)
            .on_scroll(
                cx.listener(move |this, ev: &gpui_kit::ScrollEvent, window, cx| {
                    cx.stop_propagation();
                    this.spin_scroll(f, p, ev, window, cx)
                }),
            )
            .on_click(cx.listener(move |this, _, window, cx| this.spin_focus(f, p, window, cx)));
        if let Some(h) = focus {
            b = b.track_focus(&h).on_key_down(cx.listener(
                move |this, ev: &gpui_kit::KeyDownEvent, window, cx| {
                    if this.spin_key(f, p, &ev.keystroke.key, window, cx) {
                        cx.stop_propagation();
                    }
                },
            ));
        }
        b.test_support()
    };
    // An arrow over or under a part, `k` of its height (it grows in with the hover).
    let arrow = |p: Part, up: bool, k: f32, cx: &mut Context<CleisApp>| {
        let id = format!(
            "spin-{}-{}-{}",
            field_id(f),
            if p == Part::H { "h" } else { "m" },
            if up { "up" } else { "down" }
        );
        div()
            .id(SharedString::from(id))
            .w_full()
            .h(px(STRIP * k))
            .flex_none()
            .overflow_hidden()
            .flex()
            .items_center()
            .justify_center()
            .opacity(k)
            .cursor_pointer()
            .hover(|d| d.bg(t.surface_hover))
            .child(
                gpui_kit::svg()
                    .path("icons/chevron.svg")
                    .size(px(10.))
                    .text_color(t.text_muted)
                    .when(up, |d| {
                        d.with_transformation(gpui_kit::Transformation::rotate(gpui_kit::radians(
                            std::f32::consts::PI,
                        )))
                    }),
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                cx.stop_propagation();
                this.spin_step(f, p, up, window, cx)
            }))
            // 01/12/2026: the wheel over an arrow turns the value too.
            .on_scroll(
                cx.listener(move |this, ev: &gpui_kit::ScrollEvent, window, cx| {
                    cx.stop_propagation();
                    this.spin_scroll(f, p, ev, window, cx)
                }),
            )
            .test_support()
    };
    // One column per part: ▲ value ▼ while hovered (`k` = how far it has grown), the value
    // alone at rest.
    let column = |p: Part, k: Option<f32>, cx: &mut Context<CleisApp>| {
        let mut c = div().w(px(width(p))).h_full().flex().flex_col();
        if let Some(k) = k {
            c = c.child(arrow(p, true, k, cx));
        }
        c = c.child(part(p, cx));
        if let Some(k) = k {
            c = c.child(arrow(p, false, k, cx));
        }
        c
    };
    let boxed = |k: Option<f32>, cx: &mut Context<CleisApp>| {
        div()
            .flex()
            .rounded(RADIUS_MD)
            .border_1()
            .border_color(if any_focus { t.focus } else { t.line_strong })
            .bg(t.bg)
            .overflow_hidden()
            .font_family(FONT_MONO)
            .text_size(TEXT_MD)
            .when(k.is_some(), |d| d.shadow_lg())
            .child(column(Part::H, k, cx))
            .child(div().w(px(1.)).flex_none().bg(t.line_strong))
            .child(column(Part::M, k, cx))
    };
    let wrap = div()
        .id(block_id.clone())
        .relative()
        .flex_none()
        // The pointer stays "over" the block on its arrows: the hover area reaches them, the
        // layout keeps the block's own height (negative margins).
        .py(px(STRIP))
        .my(px(-STRIP))
        .on_hover(cx.listener(move |this, over: &bool, _, cx| this.spin_hover(f, *over, cx)));
    match hover {
        None => wrap.child(boxed(None, cx).h(px(ROW + 2.))).test_support(),
        Some((_, seq)) => {
            use gpui_kit::AnimationExt;
            // An empty box keeps the block's place; the grown one lies over it, clipped to the
            // block at first, then opening up and down from the value (140 ms).
            let w0 = width(Part::H) + width(Part::M) + 3.;
            wrap.child(div().h(px(ROW + 2.)).w(px(w0)))
                .child(
                    div()
                        .absolute()
                        .left_0()
                        .w(px(w0))
                        .top_0()
                        .bottom_0()
                        .overflow_hidden()
                        .rounded(RADIUS_MD)
                        .flex()
                        .items_center()
                        .child(boxed(Some(1.), cx).h(px(ROW + 2. + 2. * STRIP)))
                        .with_animation(
                            SharedString::from(format!("spin-{}-grow-{seq}", field_id(f))),
                            gpui_kit::Animation::new(std::time::Duration::from_millis(140))
                                .with_easing(gpui_kit::ease_out_quint()),
                            |d, k| d.top(px(STRIP * (1. - k))).bottom(px(STRIP * (1. - k))),
                        ),
                )
                .test_support()
        }
    }
}

impl CleisApp {
    /// Writes a box's new value; a new start moves the end with it (the length is kept).
    fn spin_set(&mut self, f: SpinField, v: u32, cx: &mut Context<Self>) {
        let Some(w) = self.session().and_then(|s| s.agenda.form.as_mut()) else {
            return;
        };
        match f {
            SpinField::Start => {
                let len = i32::from(w.end) - i32::from(w.start);
                w.start = v as u16;
                w.end = (v as i32 + len).clamp(0, 23 * 60 + 55) as u16;
            }
            SpinField::End => w.end = v as u16,
            SpinField::Time => w.time = Some(v as u16),
            // At most a day.
            SpinField::Duration => w.duration = v.min(24 * 60),
        }
        w.error = None;
        cx.notify();
    }

    /// The wheel over a part or its arrows: a mouse wheel's notch is one step, however many
    /// lines the system scrolls for it; a trackpad's pixels add up to a step every 24.
    pub fn spin_scroll(
        &mut self,
        f: SpinField,
        p: Part,
        ev: &gpui_kit::ScrollEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match ev.delta {
            gpui_kit::ScrollDelta::Lines(l) => {
                if l.y != 0. {
                    self.spin_step(f, p, l.y > 0., window, cx)
                }
            }
            gpui_kit::ScrollDelta::Pixels(d) => self.spin_wheel(f, p, f32::from(d.y), window, cx),
        }
    }

    pub fn spin_step(
        &mut self,
        f: SpinField,
        p: Part,
        up: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(s) = self.session() else { return };
        let v = value_of(s, f);
        if let Some(w) = s.agenda.form.as_mut() {
            w.spins.typed = None;
            let seq = w.spins.rolled.map_or(0, |r| r.2 + 1);
            w.spins.rolled = Some(((f, p), up, seq));
            if let Some(h) = w.spins.focus.get(&(f, p)).cloned() {
                window.focus(&h, cx);
            }
        }
        self.spin_set(f, step(v, p, up, max_hours(f)), cx);
    }

    fn spin_wheel(
        &mut self,
        f: SpinField,
        p: Part,
        dy: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(w) = self.session().and_then(|s| s.agenda.form.as_mut()) else {
            return;
        };
        w.spins.wheel += dy;
        let n = (w.spins.wheel / 24.).trunc();
        if n == 0. {
            return;
        }
        w.spins.wheel -= n * 24.;
        // Fingers moving up show the next value, as a mouse wheel turned away from oneself.
        let up = n > 0.;
        for _ in 0..(n.abs() as u32).min(3) {
            self.spin_step(f, p, up, window, cx);
        }
    }

    /// The pointer over a block or gone from it: its arrows open or close.
    fn spin_hover(&mut self, f: SpinField, over: bool, cx: &mut Context<Self>) {
        let Some(w) = self.session().and_then(|s| s.agenda.form.as_mut()) else {
            return;
        };
        if over {
            if w.spins.hover.is_none_or(|(hf, _)| hf != f) {
                w.spins.hovers += 1;
                w.spins.hover = Some((f, w.spins.hovers));
            }
        } else if w.spins.hover.is_some_and(|(hf, _)| hf == f) {
            w.spins.hover = None;
        } else {
            return;
        }
        cx.notify();
    }

    fn spin_focus(&mut self, f: SpinField, p: Part, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(w) = self.session().and_then(|s| s.agenda.form.as_mut()) {
            w.spins.typed = None;
            w.menu = None;
            if let Some(h) = w.spins.focus.get(&(f, p)).cloned() {
                window.focus(&h, cx);
            }
        }
        cx.notify();
    }

    /// ↑ ↓ step, digits type (two make the value, then the minutes box takes the keyboard),
    /// Backspace starts again, Enter saves.
    fn spin_key(
        &mut self,
        f: SpinField,
        p: Part,
        key: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        match key {
            "up" => {
                self.spin_step(f, p, true, window, cx);
                true
            }
            "down" => {
                self.spin_step(f, p, false, window, cx);
                true
            }
            "enter" => {
                self.save_form(window, cx);
                true
            }
            "backspace" => {
                if let Some(w) = self.session().and_then(|s| s.agenda.form.as_mut()) {
                    w.spins.typed = Some(((f, p), String::new()));
                }
                cx.notify();
                true
            }
            k if k.len() == 1 && k.chars().all(|c| c.is_ascii_digit()) => {
                let Some(s) = self.session() else { return true };
                let v = value_of(s, f);
                let Some(w) = s.agenda.form.as_mut() else {
                    return true;
                };
                let mut text = match &w.spins.typed {
                    Some((at, t)) if *at == (f, p) => t.clone(),
                    _ => String::new(),
                };
                text.push_str(k);
                let n: u32 = text.parse().unwrap_or(0);
                let limit = if p == Part::M { 59 } else { max_hours(f) };
                let n = n.min(limit);
                let new = match p {
                    Part::H => n * 60 + v % 60,
                    Part::M => v / 60 * 60 + n,
                };
                let full = text.len() >= 2 || (p == Part::H && n * 10 > limit);
                w.spins.typed = (!full).then_some(((f, p), text));
                let next = (full && p == Part::H)
                    .then(|| w.spins.focus.get(&(f, Part::M)).cloned())
                    .flatten();
                self.spin_set(f, new, cx);
                if let Some(h) = next {
                    window.focus(&h, cx);
                }
                true
            }
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_like_a_timer() {
        // Minutes by five, wrapping in their hour; hours wrapping in the day.
        assert_eq!(step(14 * 60 + 55, Part::M, true, 23), 14 * 60);
        assert_eq!(step(14 * 60 + 7, Part::M, true, 23), 14 * 60 + 10);
        assert_eq!(step(14 * 60 + 7, Part::M, false, 23), 14 * 60 + 5);
        assert_eq!(step(14 * 60, Part::M, false, 23), 14 * 60 + 55);
        assert_eq!(step(23 * 60 + 30, Part::H, true, 23), 30);
        assert_eq!(step(30, Part::H, false, 23), 23 * 60 + 30);
        assert_eq!(step(0, Part::H, false, 24), 24 * 60);
    }
}
