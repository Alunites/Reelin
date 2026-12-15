//! Picking several things with a rectangle drawn by the mouse (D-184): the calendar's cards,
//! a page's blocks. The rectangle takes the accent's colour.

use crate::app::{CleisApp, Session};
use crate::theme::Tokens;
use gpui_kit::prelude::*;
use gpui_kit::{Bounds, Context, MouseButton, Pixels, Point, div, px};
use std::cell::RefCell;
use std::collections::HashMap;

thread_local! {
    /// Where each thing that can be picked was drawn, by area, at the last frame.
    static PLACES: RefCell<HashMap<&'static str, HashMap<String, Bounds<Pixels>>>> =
        RefCell::default();
}

/// A rectangle being drawn.
#[derive(Clone, Debug)]
pub struct Marquee {
    pub area: &'static str,
    pub from: Point<Pixels>,
    pub to: Point<Pixels>,
    /// Moved far enough to be a rectangle (not a click).
    pub moved: bool,
    /// 13/12/2026 (user's request): pressed over this thing (a block's text): a rectangle
    /// only once the mouse leaves it; inside, the press selects its text.
    pub over: Option<String>,
    /// 13/12/2026 (user's request): how far the area was scrolled when the press began; the
    /// rectangle keeps its corner where it was pressed in the page while it scrolls.
    pub scrolled: Point<Pixels>,
}

impl Marquee {
    /// The rectangle, its first corner where it was pressed in the page scrolled since by
    /// `now - scrolled`.
    fn rect_at(&self, now: Point<Pixels>) -> Bounds<Pixels> {
        let from = self.from + (now - self.scrolled);
        let (x0, x1) = (from.x.min(self.to.x), from.x.max(self.to.x));
        let (y0, y1) = (from.y.min(self.to.y), from.y.max(self.to.y));
        Bounds::new(gpui_kit::point(x0, y0), gpui_kit::size(x1 - x0, y1 - y0))
    }
}

/// How far an area's list is scrolled (a page's blocks); nothing for the others.
fn scroll_of(s: &Session, area: &'static str) -> Point<Pixels> {
    match area {
        "lib" => s.library.page_scroll.offset(),
        _ => Point::default(),
    }
}

/// An area is drawn again: what it holds marks itself anew.
pub fn begin(area: &'static str) {
    PLACES.with(|p| p.borrow_mut().entry(area).or_default().clear());
}

/// Where `key` is drawn (a canvas over its parent, which must be `relative`).
pub fn mark(area: &'static str, key: String) -> impl IntoElement {
    gpui_kit::canvas(
        move |bounds, _, _| {
            PLACES.with(|p| {
                p.borrow_mut()
                    .entry(area)
                    .or_default()
                    .insert(key.clone(), bounds)
            });
        },
        |_, _, _, _| {},
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

fn hit(area: &'static str, at: Point<Pixels>) -> bool {
    under(area, at).is_some()
}

/// The thing drawn under `at`, the smallest when several hold it (a block in a column).
fn under(area: &'static str, at: Point<Pixels>) -> Option<String> {
    PLACES.with(|p| {
        p.borrow().get(area).and_then(|m| {
            m.iter()
                .filter(|(_, b)| b.contains(&at))
                .min_by(|a, b| {
                    let size =
                        |b: &Bounds<Pixels>| f32::from(b.size.width) * f32::from(b.size.height);
                    size(a.1).total_cmp(&size(b.1))
                })
                .map(|(k, _)| k.clone())
        })
    })
}

fn place_of(area: &'static str, key: &str) -> Option<Bounds<Pixels>> {
    PLACES.with(|p| p.borrow().get(area).and_then(|m| m.get(key).copied()))
}

/// The areas whose rectangles may start over a thing (a page's blocks: as in Notion, the
/// rectangle starts when the mouse leaves the block pressed). Not the calendar, whose cards
/// are dragged.
fn starts_over(area: &'static str) -> bool {
    area == "lib"
}

fn inside(area: &'static str, r: Bounds<Pixels>) -> Vec<String> {
    PLACES.with(|p| {
        p.borrow()
            .get(area)
            .map(|m| {
                m.iter()
                    .filter(|(_, b)| b.intersects(&r))
                    .map(|(k, _)| k.clone())
                    .collect()
            })
            .unwrap_or_default()
    })
}

/// The rectangle, over everything, in the accent's colours.
fn drawn(s: &Session, area: &'static str, t: &Tokens) -> Option<gpui_kit::AnyElement> {
    let m = s.marquee.as_ref().filter(|m| m.area == area && m.moved)?;
    let r = m.rect_at(scroll_of(s, area));
    Some(
        gpui_kit::deferred(
            gpui_kit::anchored()
                .position_mode(gpui_kit::AnchoredPositionMode::Window)
                .position(r.origin)
                .child(
                    div()
                        .id("marquee")
                        .w(r.size.width)
                        .h(r.size.height)
                        .rounded(px(2.))
                        .bg(t.accent_soft.opacity(0.45))
                        .border_1()
                        .border_color(t.accent_text),
                ),
        )
        .with_priority(3)
        .into_any_element(),
    )
}

/// `el` takes rectangles drawn from an empty spot; `pick` gets the keys of what they touch.
pub fn area<E: InteractiveElement + ParentElement + IntoElement>(
    s: &Session,
    el: E,
    area: &'static str,
    t: &Tokens,
    pick: fn(&mut CleisApp, Vec<String>, &mut Context<CleisApp>),
    cx: &mut Context<CleisApp>,
) -> E {
    let shown = drawn(s, area, t);
    let mut el = el
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, ev: &gpui_kit::MouseDownEvent, window, _| {
                if ev.click_count > 1 || hit(area, ev.position) || near_edge(window, ev.position) {
                    return;
                }
                if let Some(s) = this.session() {
                    let scrolled = scroll_of(s, area);
                    s.marquee = Some(Marquee {
                        area,
                        from: ev.position,
                        to: ev.position,
                        moved: false,
                        over: None,
                        scrolled,
                    });
                }
            }),
        )
        // Pressed over a thing: seen before the thing stops the press (its text takes it).
        .capture_any_mouse_down(cx.listener(
            move |this, ev: &gpui_kit::MouseDownEvent, window, _| {
                if !starts_over(area)
                    || ev.button != MouseButton::Left
                    || ev.click_count > 1
                    || near_edge(window, ev.position)
                {
                    return;
                }
                let Some(key) = under(area, ev.position) else {
                    return;
                };
                if let Some(s) = this.session() {
                    let scrolled = scroll_of(s, area);
                    s.marquee = Some(Marquee {
                        area,
                        from: ev.position,
                        to: ev.position,
                        moved: false,
                        over: Some(key),
                        scrolled,
                    });
                }
            },
        ))
        .on_mouse_move(
            cx.listener(move |this, ev: &gpui_kit::MouseMoveEvent, _, cx| {
                let Some(s) = this.session() else { return };
                let Some(m) = s.marquee.as_mut().filter(|m| m.area == area) else {
                    return;
                };
                // 03/12/2026: a panel's edge, a column's grip or an item being dragged is not a
                // rectangle (it showed while a side window was resized).
                let dragging = cx.has_active_drag() || s.panel_drag.is_some();
                if ev.pressed_button != Some(MouseButton::Left) || dragging {
                    s.marquee = None;
                    cx.notify();
                    return;
                }
                m.to = ev.position;
                let d = m.to - m.from;
                if !m.moved && f32::from(d.x).abs() + f32::from(d.y).abs() < 6. {
                    return;
                }
                // Still inside the thing pressed: its text is being selected.
                if !m.moved
                    && let Some(k) = &m.over
                    && place_of(area, k).is_some_and(|b| b.contains(&ev.position))
                {
                    return;
                }
                m.moved = true;
                let now = match area {
                    "lib" => s.library.page_scroll.offset(),
                    _ => Point::default(),
                };
                let keys = inside(area, m.rect_at(now));
                pick(this, keys, cx);
                cx.notify();
            }),
        )
        // The wheel turned while drawing: the page moves under the mouse, the rectangle
        // follows its first corner; read once the list has scrolled.
        .on_scroll(
            cx.listener(move |this, _: &gpui_kit::ScrollEvent, window, cx| {
                let drawing = this
                    .session()
                    .and_then(|s| s.marquee.as_ref())
                    .is_some_and(|m| m.area == area && m.moved);
                if !drawing {
                    return;
                }
                let app = cx.entity().downgrade();
                window.on_next_frame(move |_, cx| {
                    let _ = app.update(cx, |this, cx| {
                        let Some(s) = this.session() else { return };
                        let now = scroll_of(s, area);
                        let Some(m) = s.marquee.as_ref().filter(|m| m.area == area && m.moved)
                        else {
                            return;
                        };
                        let keys = inside(area, m.rect_at(now));
                        pick(this, keys, cx);
                        cx.notify();
                    });
                });
                cx.notify();
            }),
        )
        .on_mouse_up(
            MouseButton::Left,
            cx.listener(|this, _, window, cx| end_in(this, window, cx)),
        )
        .on_mouse_up_out(
            MouseButton::Left,
            cx.listener(|this, _, window, cx| end_in(this, window, cx)),
        );
    if let Some(r) = shown {
        el = el.child(r);
    }
    el
}

/// A press on the window's border (resized by the system: the window has no frame of its own)
/// starts no rectangle.
fn near_edge(window: &gpui_kit::Window, p: gpui_kit::Point<gpui_kit::Pixels>) -> bool {
    let size = window.viewport_size();
    let e = 8.;
    f32::from(p.x) < e
        || f32::from(p.y) < e
        || f32::from(size.width - p.x) < e
        || f32::from(size.height - p.y) < e
}

/// The mouse let go over the window: a rectangle drawn gives the keyboard to the window, so that
/// Ctrl+C, Delete… reach what it picked (request of 15/12/2026, 11:40: blocks picked in the
/// Library were not copied, the box left had the keyboard).
fn end_in(this: &mut CleisApp, window: &mut gpui_kit::Window, cx: &mut Context<CleisApp>) {
    let drawn = this
        .session()
        .and_then(|s| s.marquee.as_ref())
        .is_some_and(|m| m.moved);
    end(this, cx);
    if drawn && let Some(s) = this.session() {
        let f = s.main_focus.clone();
        window.focus(&f, cx);
    }
}

/// The mouse let go. The click that follows a rectangle (on the empty spot) is not a click:
/// `just_drawn` says so for a moment.
fn end(this: &mut CleisApp, cx: &mut Context<CleisApp>) {
    if let Some(s) = this.session()
        && let Some(m) = s.marquee.take()
    {
        if m.moved {
            s.marquee_done = Some(std::time::Instant::now());
        }
        cx.notify();
    }
}

/// A rectangle was just drawn: the click it ends with does not clear what it picked.
pub fn just_drawn(s: &Session) -> bool {
    s.marquee.as_ref().is_some_and(|m| m.moved)
        || s.marquee_done
            .is_some_and(|t| t.elapsed() < std::time::Duration::from_millis(250))
}
