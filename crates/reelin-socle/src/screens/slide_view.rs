//! A PowerPoint deck read, edited and presented in the viewer (D-202, mockup 64h): the slides
//! in a strip, the one chosen drawn as PowerPoint lays it out (layouts, masters, backgrounds,
//! text styles), its speaker notes below. In Edit a text is typed in where it stands, a shape
//! is moved by its frame and resized by its corner; slides are added from a layout, copied,
//! hidden, moved (drag them in the strip) and removed. Present fills the window.

use std::collections::HashMap;
use std::sync::Arc;

use cleis_core::inline::{Mark, Rich, Style};
use cleis_core::office::TONE_HEX;
use cleis_core::office::pptx::{Align, Anchor, Back, Deck, Kind, NewPara, NewRun, Para, Shape};
use gpui_kit::TestSupportExt;
use gpui_kit::component::input::{Escape, InputEvent, Redo, Textarea, TextareaState, Undo};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, Entity, FocusHandle, FontStyle, FontWeight, HighlightStyle, Hsla,
    MouseButton, SharedString, StyledText, Subscription, Window, div, px,
};

use super::lib_files::{Content, file_of, store_file};
use super::word_view::Saved;
use crate::app::CleisApp;
use crate::i18n::tr;
use crate::theme::*;
use crate::ui::*;

/// A deck as the viewer holds it: the file, what each slide draws, the pictures ready.
pub struct DeckDoc {
    pub deck: Deck,
    pub shapes: Vec<Vec<Shape>>,
    pub backs: Vec<Back>,
    pub hidden: Vec<bool>,
    pub images: HashMap<String, Arc<gpui_kit::Image>>,
}

impl DeckDoc {
    pub fn read(bytes: &[u8]) -> Result<Self, String> {
        let deck = Deck::read(bytes)?;
        let mut d = Self {
            deck,
            shapes: vec![],
            backs: vec![],
            hidden: vec![],
            images: HashMap::new(),
        };
        d.refresh();
        Ok(d)
    }

    /// What each slide draws, read again after a change.
    pub fn refresh(&mut self) {
        let n = self.deck.slides.len();
        self.shapes = (0..n).map(|i| self.deck.shapes(i)).collect();
        self.backs = (0..n).map(|i| self.deck.back(i)).collect();
        self.hidden = (0..n).map(|i| self.deck.hidden(i)).collect();
        let mut names = vec![];
        for i in 0..n {
            for s in &self.shapes[i] {
                if let Some(rid) = &s.image
                    && let Some(name) = self.deck.image_name(i, rid)
                {
                    names.push(name);
                }
            }
            if let Back::Image(p) = &self.backs[i] {
                names.push(p.clone());
            }
        }
        for name in names {
            if self.images.contains_key(&name) {
                continue;
            }
            if let Some((b, ext)) = self.deck.image_part(&name)
                && let Some(f) = format_of(&ext)
            {
                self.images
                    .insert(name, Arc::new(gpui_kit::Image::from_bytes(f, b.to_vec())));
            }
        }
    }

    fn picture(&self, i: usize, rid: &str) -> Option<Arc<gpui_kit::Image>> {
        self.images.get(&self.deck.image_name(i, rid)?).cloned()
    }
}

fn format_of(ext: &str) -> Option<gpui_kit::ImageFormat> {
    Some(match ext {
        "png" => gpui_kit::ImageFormat::Png,
        "jpg" | "jpeg" => gpui_kit::ImageFormat::Jpeg,
        "gif" => gpui_kit::ImageFormat::Gif,
        "webp" => gpui_kit::ImageFormat::Webp,
        "bmp" => gpui_kit::ImageFormat::Bmp,
        "svg" => gpui_kit::ImageFormat::Svg,
        _ => return None,
    })
}

#[derive(Clone, Debug, PartialEq)]
pub enum DeckMenu {
    Layout,
    Slide(usize),
    Shape(usize),
}

/// A shape being moved or resized: the pointer at the start, its place then (points), whether
/// its size changes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Moving {
    pub at: usize,
    pub from: (f32, f32),
    pub start: [f32; 4],
    pub now: [f32; 4],
    pub resize: bool,
    pub moved: bool,
}

pub struct ShapeDrag;

/// A slide dragged in the strip.
#[derive(Clone, Copy)]
pub struct SlideDrag(pub usize);

pub struct SlideGhost(usize);

impl gpui_kit::Render for SlideGhost {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = crate::theme::tokens(cx).clone();
        div()
            .px(px(8.))
            .py(px(4.))
            .rounded(RADIUS_SM)
            .bg(t.primary)
            .text_color(gpui_kit::white())
            .text_size(TEXT_SM)
            .child(format!("{}", self.0 + 1))
    }
}

pub struct DeckUi {
    pub editing: bool,
    pub slide: usize,
    pub selected: Option<usize>,
    /// The text typed in: its shape (and table cell).
    pub typing: Option<(usize, Option<(usize, usize)>)>,
    pub input: Option<Entity<TextareaState>>,
    pub rich: Rich,
    pub pending: Option<Style>,
    pub align: Option<Align>,
    /// The colour of the text typed in.
    pub ink: Hsla,
    pub changed: bool,
    pub notes: Option<Entity<TextareaState>>,
    /// The slide the notes box shows.
    pub notes_of: Option<usize>,
    pub moving: Option<Moving>,
    pub undo: Vec<Deck>,
    pub redo: Vec<Deck>,
    pub saved: Saved,
    pub generation: u64,
    pub menu: Option<DeckMenu>,
    /// The layout new slides take (part).
    pub layout: Option<String>,
    pub present: bool,
    pub focus: Option<FocusHandle>,
    pub subs: Vec<Subscription>,
    pub notes_sub: Option<Subscription>,
}

impl Default for DeckUi {
    fn default() -> Self {
        Self {
            editing: false,
            slide: 0,
            selected: None,
            typing: None,
            input: None,
            rich: Rich::plain(""),
            pending: None,
            align: None,
            ink: gpui_kit::black(),
            changed: false,
            notes: None,
            notes_of: None,
            moving: None,
            undo: vec![],
            redo: vec![],
            saved: Saved::Saved,
            generation: 0,
            menu: None,
            layout: None,
            present: false,
            focus: None,
            subs: vec![],
            notes_sub: None,
        }
    }
}

fn color(c: u32) -> Hsla {
    gpui_kit::rgb(c).into()
}

/// A shape's text as the box edits it: its paragraphs on lines, its marks.
fn rich_of(paras: &[Para]) -> Rich {
    let mut r = Rich::plain("");
    for (k, p) in paras.iter().enumerate() {
        if k > 0 {
            let at = r.len();
            r.replace(at..at, "\n", Some(Style::default()));
        }
        for run in &p.runs {
            let at = r.len();
            let st = Style {
                bold: run.bold,
                italic: run.italic,
                underline: run.underline,
                strike: run.strike,
                ..Default::default()
            };
            r.replace(at..at, &run.text, Some(st));
        }
    }
    r
}

/// The paragraphs to write for the box's text.
fn paras_of(r: &Rich, align: Option<Align>) -> Vec<NewPara> {
    let text = r.text();
    let mut out = vec![NewPara {
        runs: vec![],
        align,
    }];
    for run in r.runs() {
        let st = run.style;
        for (k, part) in text[run.range.clone()].split('\n').enumerate() {
            if k > 0 {
                out.push(NewPara {
                    runs: vec![],
                    align,
                });
            }
            if !part.is_empty() {
                out.last_mut().unwrap().runs.push(NewRun {
                    text: part.to_owned(),
                    bold: st.bold,
                    italic: st.italic,
                    underline: st.underline,
                    strike: st.strike,
                    color: (st.color > 0).then(|| TONE_HEX[st.color as usize - 1]),
                });
            }
        }
    }
    out
}

/// A slide drawn at `s` pixels per point.
#[allow(clippy::too_many_arguments)]
fn slide_el(
    d: &DeckDoc,
    ui: Option<&DeckUi>,
    i: usize,
    s: f32,
    id: &str,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> gpui_kit::Stateful<gpui_kit::Div> {
    let (w, h) = d.deck.size;
    let mut el = div()
        .id(SharedString::from(id.to_owned()))
        .relative()
        .flex_none()
        .w(px(w * s))
        .h(px(h * s))
        .overflow_hidden();
    match d.backs.get(i) {
        Some(Back::Solid(c)) => el = el.bg(color(*c)),
        Some(Back::Gradient(a, b)) => {
            el = el.bg(gpui_kit::linear_gradient(
                135.,
                gpui_kit::linear_color_stop(color(*a), 0.),
                gpui_kit::linear_color_stop(color(*b), 1.),
            ))
        }
        Some(Back::Image(p)) => {
            el = el.bg(gpui_kit::white());
            if let Some(img) = d.images.get(p) {
                el = el.child(
                    gpui_kit::img(img.clone())
                        .absolute()
                        .inset_0()
                        .size_full()
                        .object_fit(gpui_kit::ObjectFit::Cover),
                );
            }
        }
        None => el = el.bg(gpui_kit::white()),
    }
    let Some(shapes) = d.shapes.get(i) else {
        return el;
    };
    let edit = ui.filter(|u| u.editing && u.slide == i);
    for sh in shapes {
        let mut g = [sh.x, sh.y, sh.w, sh.h];
        if let Some(m) = edit.and_then(|u| u.moving).filter(|m| m.at == sh.at) {
            g = m.now;
        }
        el = el.child(shape_el(d, edit, i, sh, g, s, t, cx));
    }
    el
}

#[allow(clippy::too_many_arguments)]
fn shape_el(
    d: &DeckDoc,
    ui: Option<&DeckUi>,
    i: usize,
    sh: &Shape,
    g: [f32; 4],
    s: f32,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> AnyElement {
    let [x, y, w, h] = g;
    let at = sh.at;
    let selected = ui.is_some_and(|u| u.selected == Some(at)) && at != usize::MAX;
    let typing = ui.and_then(|u| u.typing).filter(|(a, _)| *a == at);
    let mut el = div()
        .absolute()
        .left(px(x * s))
        .top(px(y * s))
        .w(px(w * s))
        .h(px(h * s))
        .when_some(sh.fill, |d, c| d.bg(color(c)))
        .when_some(sh.line, |d, c| d.border_1().border_color(color(c)))
        .when(sh.round, |d| d.rounded(px(12. * s)))
        .when(sh.ellipse, |d| d.rounded_full());
    match sh.kind {
        Kind::Picture => {
            if let Some(img) = sh.image.as_ref().and_then(|r| d.picture(i, r)) {
                el = el.child(
                    gpui_kit::img(img)
                        .size_full()
                        .object_fit(gpui_kit::ObjectFit::Fill),
                );
            }
        }
        Kind::Table => {
            let total: f32 = sh.cols.iter().sum::<f32>().max(1.);
            let mut grid = div().size_full().flex().flex_col();
            for (r, row) in sh.table.iter().enumerate() {
                let mut line = div().flex().flex_1();
                for (c, cell) in row.iter().enumerate() {
                    let share = sh.cols.get(c).copied().unwrap_or(total / row.len() as f32);
                    let cw = w * share / total;
                    let editing_cell = typing.is_some_and(|(_, rc)| rc == Some((r, c)));
                    let mut box_ = div()
                        .id(SharedString::from(format!("deck-cell-{at}-{r}-{c}")))
                        .w(px(cw * s))
                        .flex_none()
                        .px(px(7. * s))
                        .py(px(4. * s))
                        .border_b_1()
                        .border_r_1()
                        .border_color(gpui_kit::rgba(0xffffffcc))
                        .when(r == 0, |d| d.bg(color(0x2E3F8F)))
                        .when(r > 0, |d| {
                            d.bg(color(if r % 2 == 1 { 0xCFD5EA } else { 0xE9EBF5 }))
                        });
                    if editing_cell {
                        box_ = box_.child(typing_box(
                            ui.unwrap(),
                            18. * s,
                            color(if r == 0 { 0xFFFFFF } else { 0x1F2430 }),
                            cx,
                        ));
                    } else {
                        for p in cell {
                            let mut p = p.clone();
                            if r == 0 {
                                for run in &mut p.runs {
                                    run.color = 0xFFFFFF;
                                    run.bold = true;
                                }
                                p.color = 0xFFFFFF;
                            }
                            box_ = box_.child(para_el(&p, s, None));
                        }
                    }
                    if ui.is_some() {
                        box_ = box_.on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, window, cx| {
                                cx.stop_propagation();
                                this.deck_type(at, Some((r, c)), window, cx);
                            }),
                        );
                    }
                    line = line.child(box_.test_support());
                }
                grid = grid.child(line);
            }
            el = el.child(grid);
        }
        _ => {
            let [l, tp, r, b] = sh.inset;
            let mut body = div()
                .size_full()
                .pl(px(l * s))
                .pt(px(tp * s))
                .pr(px(r * s))
                .pb(px(b * s))
                .flex()
                .flex_col()
                .map(|d| match sh.anchor {
                    Anchor::Top => d.justify_start(),
                    Anchor::Middle => d.justify_center(),
                    Anchor::Bottom => d.justify_end(),
                });
            if let Some((_, None)) = typing {
                let p = sh.paras.first();
                let size = p
                    .and_then(|p| p.runs.first().map(|r| r.size).or(Some(p.size)))
                    .unwrap_or(18.);
                let c = p
                    .and_then(|p| p.runs.first().map(|r| r.color).or(Some(p.color)))
                    .unwrap_or(0);
                body = body.child(typing_box(ui.unwrap(), size * s, color(c), cx));
            } else if sh.text().is_empty() && ui.is_some() && sh.ph.is_some() {
                body = body.child(
                    div()
                        .text_size(px(16. * s))
                        .text_color(gpui_kit::rgba(0x80808099))
                        .child(tr(match sh.ph.as_deref() {
                            Some("title" | "ctrTitle") => "Click to add a title",
                            _ => "Click to add text",
                        })),
                );
            } else {
                let mut num = 0;
                for p in &sh.paras {
                    num = if p.bullet.as_deref() == Some("1.") {
                        num + 1
                    } else {
                        0
                    };
                    body = body.child(para_el(p, s, (num > 0).then_some(num)));
                }
            }
            el = el.child(body);
        }
    }
    let Some(_) = ui else {
        return el.into_any_element();
    };
    if at == usize::MAX {
        return el.into_any_element();
    }
    // Edit: a click selects (and types in a text), the frame moves it, the corner sizes it.
    let text = sh.kind == Kind::Text;
    let id = SharedString::from(format!("deck-shape-{at}"));
    let mut el = el
        .id(id)
        .when(!text || typing.is_none(), |d| d.cursor_pointer())
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, ev: &gpui_kit::MouseDownEvent, window, cx| {
                cx.stop_propagation();
                if text {
                    this.deck_type(at, None, window, cx);
                } else {
                    this.deck_select(Some(at), window, cx);
                    this.deck_grab(at, ev.position, false, cx);
                }
            }),
        )
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(move |this, _, window, cx| {
                cx.stop_propagation();
                this.deck_select(Some(at), window, cx);
                if let Some(u) = this.deck_ui_mut() {
                    u.menu = Some(DeckMenu::Shape(at));
                }
                cx.notify();
            }),
        );
    if !text {
        el = el.on_drag(ShapeDrag, |_, _, _, cx| cx.new(|_| super::dnd::NoGhost));
    }
    let mut out = div().child(el.test_support());
    if selected || typing.is_some() {
        let frame = |side: &str, cx: &mut Context<CleisApp>| {
            let d = div()
                .id(SharedString::from(format!("deck-frame-{side}-{at}")))
                .absolute()
                .cursor_move();
            let d = match side {
                "t" => d
                    .left(px(x * s - 4.))
                    .top(px(y * s - 4.))
                    .w(px(w * s + 8.))
                    .h(px(6.)),
                "b" => d
                    .left(px(x * s - 4.))
                    .top(px((y + h) * s - 2.))
                    .w(px(w * s + 8.))
                    .h(px(6.)),
                "l" => d.left(px(x * s - 4.)).top(px(y * s)).w(px(6.)).h(px(h * s)),
                _ => d
                    .left(px((x + w) * s - 2.))
                    .top(px(y * s))
                    .w(px(6.))
                    .h(px(h * s)),
            };
            d.border_color(t.primary)
                .when(side == "t" || side == "b", |d| d.border_t_1())
                .when(side == "l" || side == "r", |d| d.border_l_1())
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, ev: &gpui_kit::MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        this.deck_grab(at, ev.position, false, cx);
                    }),
                )
                .on_drag(ShapeDrag, |_, _, _, cx| cx.new(|_| super::dnd::NoGhost))
                .test_support()
        };
        for side in ["t", "b", "l", "r"] {
            out = out.child(frame(side, cx));
        }
        out = out.child(
            div()
                .id(SharedString::from(format!("deck-size-{at}")))
                .absolute()
                .left(px((x + w) * s - 4.))
                .top(px((y + h) * s - 4.))
                .size(px(9.))
                .bg(gpui_kit::white())
                .border_1()
                .border_color(t.primary)
                .cursor(gpui_kit::CursorStyle::ResizeUpLeftDownRight)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, ev: &gpui_kit::MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        this.deck_grab(at, ev.position, true, cx);
                    }),
                )
                .on_drag(ShapeDrag, |_, _, _, cx| cx.new(|_| super::dnd::NoGhost))
                .test_support(),
        );
    }
    out.into_any_element()
}

/// A paragraph of a slide.
fn para_el(p: &Para, s: f32, number: Option<usize>) -> AnyElement {
    let size = p.runs.first().map_or(p.size, |r| r.size).max(1.) * s;
    let c = p.runs.first().map_or(p.color, |r| r.color);
    let text = p.text();
    let mut hl = vec![];
    let mut at = 0;
    for r in &p.runs {
        let range = at..at + r.text.len();
        at = range.end;
        let mut h = HighlightStyle {
            color: Some(color(r.color)),
            ..Default::default()
        };
        if r.bold {
            h.font_weight = Some(FontWeight::BOLD);
        }
        if r.italic {
            h.font_style = Some(FontStyle::Italic);
        }
        if r.underline {
            h.underline = Some(gpui_kit::UnderlineStyle {
                thickness: px(1.),
                color: None,
                wavy: false,
            });
        }
        hl.push((range, h));
    }
    let bullet = match (&p.bullet, number) {
        (_, Some(n)) => Some(format!("{n}.")),
        (Some(b), None) if !text.is_empty() => Some(b.clone()),
        _ => None,
    };
    let indent = p.level as f32 * 24. * s;
    div()
        .w_full()
        .flex()
        .pl(px(indent))
        .text_size(px(size))
        .line_height(px(size * 1.2))
        .text_color(color(c))
        .when_some(bullet, |d, b| {
            d.child(div().flex_none().w(px(size * 1.1)).child(b))
        })
        .child(
            div()
                .flex_1()
                .min_w_0()
                .map(|d| match p.align {
                    Align::Center => d.text_center(),
                    Align::Right => d.text_right(),
                    _ => d,
                })
                .child(
                    StyledText::new(if text.is_empty() {
                        " ".to_owned()
                    } else {
                        text.clone()
                    })
                    .with_highlights(if text.is_empty() {
                        vec![]
                    } else {
                        hl
                    }),
                ),
        )
        .into_any_element()
}

/// The box's decorations: the text's colour under the marks typed.
fn decorations(
    rich: &Rich,
    ink: Hsla,
    t: &Tokens,
) -> Vec<gpui_kit::component::input::TextDecoration> {
    let mut out = vec![];
    if !rich.is_empty() {
        out.push(gpui_kit::component::input::TextDecoration::new(
            0..rich.len(),
            HighlightStyle {
                color: Some(ink),
                ..Default::default()
            },
        ));
    }
    out.extend(super::page_blocks::decorations(rich, t));
    out
}

fn typing_box(ui: &DeckUi, size: f32, c: Hsla, cx: &mut Context<CleisApp>) -> AnyElement {
    let Some(input) = ui.input.clone() else {
        return div().into_any_element();
    };
    div()
        .id("deck-typing")
        .w_full()
        .text_size(px(size))
        .line_height(px(size * 1.2))
        .text_color(c)
        .capture_action(cx.listener(|this, _: &Escape, window, cx| {
            cx.stop_propagation();
            this.deck_select(None, window, cx);
        }))
        .capture_action(cx.listener(|this, _: &Undo, window, cx| {
            cx.stop_propagation();
            this.deck_undo(false, window, cx);
        }))
        .capture_action(cx.listener(|this, _: &Redo, window, cx| {
            cx.stop_propagation();
            this.deck_undo(true, window, cx);
        }))
        .on_key_down(
            cx.listener(|this, ev: &gpui_kit::KeyDownEvent, window, cx| {
                let m = &ev.keystroke.modifiers;
                if !m.secondary(cx) || m.alt {
                    return;
                }
                let mark = match ev.keystroke.key.as_str() {
                    "b" => Some(Mark::Bold),
                    "i" => Some(Mark::Italic),
                    "u" => Some(Mark::Underline),
                    _ => None,
                };
                if let Some(mark) = mark {
                    cx.stop_propagation();
                    this.deck_mark(mark, window, cx);
                }
            }),
        )
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(
            div().mx(px(-4.)).child(
                gpui_kit::component::Sizable::xsmall(Textarea::new(&input))
                    .appearance(false)
                    .text_size(px(size))
                    .line_height(px(size * 1.2))
                    .p_0(),
            ),
        )
        .into_any_element()
}

/// The strip, the slide, its notes; the bar above in Edit; or the slide alone, presented.
pub fn body(
    v: &super::lib_files::Viewer,
    d: &DeckDoc,
    avail: (f32, f32),
    win: (f32, f32),
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> AnyElement {
    let ui = &v.deck;
    let (w, h) = d.deck.size;
    let n = d.deck.slides.len();
    let cur = ui.slide.min(n.saturating_sub(1));
    // Present: the slide alone over the whole window.
    let present = ui.present.then(|| {
        let s = (win.0 / w).min(win.1 / h);
        let focus = ui.focus.clone();
        gpui_kit::deferred(
            gpui_kit::anchored()
                .position_mode(gpui_kit::AnchoredPositionMode::Window)
                .position(gpui_kit::point(px(0.), px(0.)))
                // The show fades in over the window (07/12/2026).
                .child(crate::ui::fade_in(
                    "deck-show-in",
                    div().child(
                        div()
                            .id("deck-show")
                            .occlude()
                            .w(px(win.0))
                            .h(px(win.1))
                            .bg(gpui_kit::black())
                            .flex()
                            .items_center()
                            .justify_center()
                            .when_some(focus, |d, f| d.track_focus(&f))
                            .on_key_down(cx.listener(|this, ev: &gpui_kit::KeyDownEvent, _, cx| {
                                match ev.keystroke.key.as_str() {
                                    "right" | "down" | "space" | "pagedown" | "enter" => {
                                        this.deck_step(1, cx)
                                    }
                                    "left" | "up" | "pageup" | "backspace" => {
                                        this.deck_step(-1, cx)
                                    }
                                    "escape" => this.deck_present(false, cx),
                                    _ => return,
                                }
                                cx.stop_propagation();
                            }))
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(cx.listener(|this, _, _, cx| {
                                cx.stop_propagation();
                                this.deck_step(1, cx)
                            }))
                            // Each slide fades in from black (07/12/2026).
                            .child(crate::ui::fade_in(
                                &format!("deck-show-{cur}"),
                                div().child(slide_el(d, None, cur, s, "deck-present-slide", t, cx)),
                            ))
                            .test_support(),
                    ),
                )),
        )
        .with_priority(20)
    });
    // The strip.
    let strip_w = 170.;
    let ts = (strip_w - 34.) / w;
    let mut strip = div()
        .id("deck-strip")
        .w(px(strip_w))
        .flex_none()
        .h_full()
        .overflow_y_scroll()
        .py(px(10.))
        .px(px(8.))
        .flex()
        .flex_col()
        .gap(px(10.))
        .border_r_1()
        .border_color(t.line)
        .bg(t.surface);
    for i in 0..n {
        let on = i == cur;
        let hidden = d.hidden.get(i).copied().unwrap_or(false);
        let menu = (ui.menu == Some(DeckMenu::Slide(i))).then(|| slide_menu(i, hidden, n, t, cx));
        strip = strip.child(
            div()
                .id(SharedString::from(format!("deck-thumb-{i}")))
                .relative()
                .flex()
                .gap(px(6.))
                .child(
                    div()
                        .w(px(14.))
                        .text_size(TEXT_XS)
                        .text_color(t.text_faint)
                        .child(format!("{}", i + 1)),
                )
                .child(
                    div()
                        .rounded(RADIUS_SM)
                        .overflow_hidden()
                        .border_2()
                        .border_color(if on {
                            t.primary
                        } else {
                            gpui_kit::transparent_black()
                        })
                        .when(hidden, |d| d.opacity(0.4))
                        .child(slide_el(d, None, i, ts, &format!("deck-mini-{i}"), t, cx)),
                )
                .cursor_pointer()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, window, cx| {
                        this.deck_go(i, window, cx);
                    }),
                )
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.deck_go(i, window, cx);
                        if this.deck_ui().is_some_and(|u| u.editing)
                            && let Some(u) = this.deck_ui_mut()
                        {
                            u.menu = Some(DeckMenu::Slide(i));
                        }
                        cx.notify();
                    }),
                )
                .when(ui.editing, |d| {
                    let line = t.primary;
                    d.on_drag(SlideDrag(i), |s, _, _, cx| cx.new(|_| SlideGhost(s.0)))
                        .drag_over::<SlideDrag>(move |d, _, _, _| d.border_t_2().border_color(line))
                        .on_drop(cx.listener(move |this, s: &SlideDrag, _, cx| {
                            this.deck_move_slide(s.0, i, cx);
                        }))
                })
                .children(menu.map(|m| popup_below_left(m, px(24.)).into_any_element()))
                .test_support(),
        );
    }
    // The slide and its notes.
    let bar_h = if ui.editing { 44. } else { 0. };
    let area_w = avail.0 + 48. - strip_w - 40.;
    let area_h = avail.1 + 48. - bar_h - 32. - 102. - 8.;
    let s = (area_w / w).min(area_h / h).max(0.1);
    let mut main = div()
        .flex_1()
        .min_w_0()
        .h_full()
        .flex()
        .flex_col()
        .on_drag_move::<ShapeDrag>(cx.listener(
            move |this, ev: &gpui_kit::DragMoveEvent<ShapeDrag>, _, cx| {
                this.deck_drag(ev.event.position, s, cx);
            },
        ));
    if ui.editing {
        // Edit: the bar comes down into place (07/12/2026).
        main = main.child(crate::ui::unfold(
            "deck-bar-in",
            div().child(bar(d, ui, t, cx)),
        ));
    }
    let shape_menu = match ui.menu {
        Some(DeckMenu::Shape(at)) => Some(
            drop_in(
                menu_box(t).relative().id("deck-shape-menu").child(
                    menu_item("deck-shape-delete", t, Some("trash"), "Delete", true)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.deck_remove_shape(at, window, cx)
                        }))
                        .test_support(),
                ),
            )
            .into_any_element(),
        ),
        _ => None,
    };
    let mut slide = slide_el(d, Some(ui), cur, s, "deck-slide", t, cx)
        .shadow_lg()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _, window, cx| {
                cx.stop_propagation();
                this.deck_select(None, window, cx);
            }),
        );
    if let Some(m) = shape_menu {
        slide = slide.child(div().absolute().top(px(20.)).right(px(200.)).child(m));
    }
    main = main.child(
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .items_center()
            .justify_center()
            .p(px(16.))
            // Another slide fades in (07/12/2026).
            .child(crate::ui::fade_in(
                &format!("deck-cur-{cur}"),
                div().child(slide.test_support()),
            )),
    );
    let notes: AnyElement = match (&ui.notes, ui.editing, d.deck.notes(cur)) {
        (_, _, None) => div()
            .text_color(t.text_faint)
            .child(tr("This slide has no notes page"))
            .into_any_element(),
        (Some(n), true, Some(_)) => div()
            .id("deck-notes")
            .size_full()
            .child(Textarea::new(n).appearance(false).h_full())
            .test_support()
            .into_any_element(),
        (_, _, Some(text)) => div()
            .id("deck-notes")
            .text_color(if text.is_empty() {
                t.text_faint
            } else {
                t.text_muted
            })
            .child(if text.is_empty() {
                tr("Speaker notes").to_owned()
            } else {
                text
            })
            .test_support()
            .into_any_element(),
    };
    main = main.child(
        div()
            .h(px(90.))
            .flex_none()
            .mx(px(16.))
            .mb(px(12.))
            .p(px(10.))
            .rounded(RADIUS_MD)
            .border_1()
            .border_color(t.line)
            .bg(t.surface)
            .text_size(TEXT_SM)
            .child(notes),
    );
    div()
        .size_full()
        .flex()
        .child(strip.test_support())
        .child(main)
        .children(present)
        .into_any_element()
}

fn slide_menu(
    i: usize,
    hidden: bool,
    n: usize,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> AnyElement {
    let item = |id: &'static str,
                ico: &'static str,
                label: &'static str,
                f: fn(&mut CleisApp, usize, &mut Context<CleisApp>),
                cx: &mut Context<CleisApp>| {
        menu_item(id, t, Some(ico), label, id == "deck-slide-delete")
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    f(this, i, cx);
                }),
            )
            .test_support()
    };
    let mut m = menu_box(t)
        .relative()
        .id("deck-slide-menu")
        .child(item(
            "deck-slide-copy",
            "copy",
            "Duplicate",
            |a, i, cx| a.deck_duplicate(i, cx),
            cx,
        ))
        .child(item(
            "deck-slide-hide",
            "eye",
            if hidden {
                "Show the slide"
            } else {
                "Hide the slide"
            },
            |a, i, cx| a.deck_hide(i, cx),
            cx,
        ));
    if i > 0 {
        m = m.child(item(
            "deck-slide-up",
            "arrowU",
            "Move up",
            |a, i, cx| a.deck_move_slide(i, i - 1, cx),
            cx,
        ));
    }
    if i + 1 < n {
        m = m.child(item(
            "deck-slide-down",
            "arrowD",
            "Move down",
            |a, i, cx| a.deck_move_slide(i, i + 1, cx),
            cx,
        ));
    }
    if n > 1 {
        m = m.child(item(
            "deck-slide-delete",
            "trash",
            "Delete",
            |a, i, cx| a.deck_remove_slide(i, cx),
            cx,
        ));
    }
    drop_in(m).into_any_element()
}

/// The bar of Edit (mockup 64h).
fn bar(d: &DeckDoc, ui: &DeckUi, t: &Tokens, cx: &mut Context<CleisApp>) -> AnyElement {
    let typing = ui.typing.is_some();
    let sel = ui
        .input
        .as_ref()
        .map(|i| i.read(cx).selected_range())
        .unwrap_or_default();
    let btn = |id: &str, on: bool| {
        div()
            .id(SharedString::from(id.to_owned()))
            .h(px(28.))
            .min_w(px(28.))
            .px(px(6.))
            .flex()
            .items_center()
            .justify_center()
            .gap(px(5.))
            .rounded(RADIUS_SM)
            .cursor_pointer()
            .text_color(t.text)
            .when(on, |d| d.text_color(t.accent_text).bg(t.accent_soft))
            .hover(|d| d.bg(t.surface_hover))
    };
    let sep = || div().w(px(1.)).h(px(18.)).mx(px(4.)).bg(t.line);
    fn on_down(
        f: fn(&mut CleisApp, &mut Window, &mut Context<CleisApp>),
        cx: &mut Context<CleisApp>,
    ) -> impl Fn(&gpui_kit::MouseDownEvent, &mut Window, &mut gpui_kit::App) + 'static {
        cx.listener(move |this, _: &gpui_kit::MouseDownEvent, window, cx| {
            cx.stop_propagation();
            f(this, window, cx);
        })
    }
    let layouts = d.deck.layouts();
    let layout = ui
        .layout
        .clone()
        .or_else(|| d.deck.layout_of(ui.slide))
        .or_else(|| layouts.first().map(|l| l.0.clone()));
    let layout_name = layout
        .as_ref()
        .and_then(|l| layouts.iter().find(|x| &x.0 == l))
        .map_or_else(|| "Layout".to_owned(), |x| x.1.clone());
    let mut row = div()
        .id("deck-bar")
        .h(px(44.))
        .flex_none()
        .px(px(12.))
        .flex()
        .items_center()
        .gap(px(2.))
        .border_b_1()
        .border_color(t.line)
        .bg(t.surface)
        .text_size(TEXT_SM)
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(
            btn("deck-undo", false)
                .child(icon("undo", 15., t.text_muted))
                .tooltip(tip(tr("Undo (Ctrl+Z)")))
                .on_mouse_down(
                    MouseButton::Left,
                    on_down(|a, w, cx| a.deck_undo(false, w, cx), cx),
                )
                .test_support(),
        )
        .child(
            btn("deck-redo", false)
                .child(icon("redo", 15., t.text_muted))
                .tooltip(tip(tr("Redo (Ctrl+Y)")))
                .on_mouse_down(
                    MouseButton::Left,
                    on_down(|a, w, cx| a.deck_undo(true, w, cx), cx),
                )
                .test_support(),
        )
        .child(sep())
        .child(
            btn("deck-new-slide", false)
                .border_1()
                .border_color(t.line_strong)
                .child(icon("plus", 13., t.text_muted))
                .child(tr("Slide"))
                .on_mouse_down(
                    MouseButton::Left,
                    on_down(|a, w, cx| a.deck_new_slide(w, cx), cx),
                )
                .test_support(),
        );
    let open = ui.menu == Some(DeckMenu::Layout);
    let mut lay = div().relative().child(
        btn("deck-layout", open)
            .border_1()
            .border_color(t.line_strong)
            .child(div().max_w(px(150.)).truncate().child(layout_name))
            .child(icon("caretD", 12., t.text_muted))
            .tooltip(tip(tr("Layout of new slides")))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    cx.stop_propagation();
                    if let Some(u) = this.deck_ui_mut() {
                        u.menu = if u.menu == Some(DeckMenu::Layout) {
                            None
                        } else {
                            Some(DeckMenu::Layout)
                        };
                    }
                    cx.notify();
                }),
            )
            .test_support(),
    );
    if open {
        let mut m = menu_box(t).relative().id("deck-layout-menu");
        for (k, (part, name)) in layouts.iter().enumerate() {
            let p = part.clone();
            m = m.child(
                super::ctx::check_item(
                    format!("deck-layout-{k}"),
                    t,
                    name,
                    Some(part) == layout.as_ref(),
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        if let Some(u) = this.deck_ui_mut() {
                            u.layout = Some(p.clone());
                            u.menu = None;
                        }
                        cx.notify();
                    }),
                )
                .test_support(),
            );
        }
        lay = lay.child(popup_below_left(drop_in(m), px(28.)));
    }
    row = row.child(lay).child(sep());
    row = row
        .child(
            btn("deck-text-box", false)
                .child(icon("text", 15., t.text_muted))
                .tooltip(tip(tr("Add a text box")))
                .on_mouse_down(
                    MouseButton::Left,
                    on_down(|a, w, cx| a.deck_add_text(w, cx), cx),
                )
                .test_support(),
        )
        .child(
            btn("deck-image", false)
                .child(icon("image", 15., t.text_muted))
                .tooltip(tip(tr("Insert a picture")))
                .on_mouse_down(
                    MouseButton::Left,
                    on_down(|a, w, cx| a.deck_pick_image(w, cx), cx),
                )
                .test_support(),
        )
        .child(
            btn("deck-table", false)
                .child(icon("table", 15., t.text_muted))
                .tooltip(tip(tr("Insert a table")))
                .on_mouse_down(
                    MouseButton::Left,
                    on_down(|a, w, cx| a.deck_add_table(w, cx), cx),
                )
                .test_support(),
        )
        .child(sep());
    for (id, label, m, tip_text) in [
        ("deck-bold", "B", Mark::Bold, "Bold (Ctrl+B)"),
        ("deck-italic", "I", Mark::Italic, "Italic (Ctrl+I)"),
        ("deck-underline", "U", Mark::Underline, "Underline (Ctrl+U)"),
    ] {
        let on = typing
            && if sel.is_empty() {
                let st = ui.pending.unwrap_or_else(|| ui.rich.style_at(sel.start));
                match m {
                    Mark::Bold => st.bold,
                    Mark::Italic => st.italic,
                    _ => st.underline,
                }
            } else {
                ui.rich.has(sel.clone(), &m)
            };
        let mut g = div().child(label);
        g = match m {
            Mark::Bold => g.font_weight(W_STRONG),
            Mark::Italic => g.italic(),
            _ => g.underline(),
        };
        row = row.child(
            btn(id, on)
                .font_weight(W_STRONG)
                .child(g)
                .tooltip(tip(tr(tip_text)))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.deck_mark(m.clone(), window, cx);
                    }),
                )
                .test_support(),
        );
    }
    for (n, a, ico, tip_text) in [
        ("left", Align::Left, "textL", "Align left"),
        ("center", Align::Center, "textC", "Centre"),
        ("right", Align::Right, "textR", "Align right"),
    ] {
        row = row.child(
            btn(&format!("deck-align-{n}"), typing && ui.align == Some(a))
                .child(icon(ico, 15., t.text_muted))
                .tooltip(tip(tr(tip_text)))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.deck_align(a, window, cx);
                    }),
                )
                .test_support(),
        );
    }
    row.test_support().into_any_element()
}

/// Read / Edit, the save state and Present, in the viewer's bar.
pub fn tools(ui: &DeckUi, may: bool, t: &Tokens, cx: &mut Context<CleisApp>) -> Vec<AnyElement> {
    let mut out = vec![];
    if may {
        let at = usize::from(ui.editing);
        let opts = [(tr("Read"), "eye"), (tr("Edit"), "pen")]
            .into_iter()
            .enumerate()
            .map(|(i, (label, ico))| {
                seg_option(SharedString::from(format!("deck-mode-{i}")), t, i == at)
                    .gap(px(5.))
                    .child(icon(
                        ico,
                        13.,
                        if i == at { t.accent_text } else { t.text_muted },
                    ))
                    .child(label)
                    .on_click(
                        cx.listener(move |this, _, window, cx| this.deck_mode(i == 1, window, cx)),
                    )
                    .test_support()
                    .into_any_element()
            })
            .collect();
        out.push(
            div()
                .flex()
                .child(slide_seg("deck-mode", t, at, opts))
                .into_any_element(),
        );
        out.push(
            div()
                .id("deck-saved")
                .text_size(TEXT_SM)
                .text_color(t.text_faint)
                .child(tr(match ui.saved {
                    Saved::Saved => "Saved",
                    Saved::Edited => "Edited",
                    Saved::Saving => "Saving…",
                }))
                .test_support()
                .into_any_element(),
        );
    }
    out.push(
        button("deck-present", t, BtnKind::Primary, true)
            .child(icon("play", 13., gpui_kit::white()))
            .child(tr("Present"))
            .tooltip(tip(tr("Fills the screen; arrows to move, Esc to leave")))
            .on_click(cx.listener(|this, _, _, cx| this.deck_present(true, cx)))
            .test_support()
            .into_any_element(),
    );
    out
}

impl CleisApp {
    pub fn deck_ui(&mut self) -> Option<&DeckUi> {
        self.session()
            .and_then(|s| s.library.files.viewer.as_ref())
            .map(|v| &v.deck)
    }

    pub fn deck_ui_mut(&mut self) -> Option<&mut DeckUi> {
        self.session()
            .and_then(|s| s.library.files.viewer.as_mut())
            .map(|v| &mut v.deck)
    }

    pub fn deck_doc(&mut self) -> Option<&mut DeckDoc> {
        match self
            .session()
            .and_then(|s| s.library.files.viewer.as_mut())
            .map(|v| &mut v.content)
        {
            Some(Content::Slides(d)) => Some(d),
            _ => None,
        }
    }

    fn deck_both(&mut self) -> Option<(&mut DeckDoc, &mut DeckUi)> {
        let v = self.session()?.library.files.viewer.as_mut()?;
        match &mut v.content {
            Content::Slides(d) => Some((d, &mut v.deck)),
            _ => None,
        }
    }

    /// The notes box of the slide shown (made at a drawing: it needs the window).
    pub fn ensure_deck(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((d, u)) = self.deck_both() else {
            return;
        };
        if u.focus.is_none() {
            u.focus = Some(cx.focus_handle());
        }
        if u.present
            && let Some(f) = &u.focus
            && !f.is_focused(window)
        {
            window.focus(f, cx);
        }
        let i = u.slide;
        if !u.editing || u.notes_of == Some(i) {
            return;
        }
        let Some(text) = d.deck.notes(i) else {
            u.notes = None;
            u.notes_of = Some(i);
            return;
        };
        let input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(2, 40)
                .placeholder(tr("Speaker notes"))
        });
        input.update(cx, |b, cx| b.set_value(text, window, cx));
        let sub = cx.subscribe_in(&input, window, move |this, b, ev: &InputEvent, _, cx| {
            if let InputEvent::Change = ev {
                let text = b.read(cx).value().to_string();
                this.deck_notes(i, text, cx);
            }
        });
        if let Some(u) = self.deck_ui_mut() {
            u.notes = Some(input);
            u.notes_of = Some(i);
            u.notes_sub = Some(sub);
        }
    }

    pub fn deck_mode(&mut self, edit: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.deck_select(None, window, cx);
        if let Some(u) = self.deck_ui_mut() {
            u.editing = edit;
            u.menu = None;
            u.notes_of = None;
        }
        cx.notify();
    }

    pub fn deck_present(&mut self, on: bool, cx: &mut Context<Self>) {
        self.deck_commit(cx);
        let Some(v) = self.session().and_then(|s| s.library.files.viewer.as_mut()) else {
            return;
        };
        if on {
            // From the slide shown, or the first one not hidden.
            if let Content::Slides(d) = &v.content
                && d.hidden.get(v.deck.slide).copied().unwrap_or(false)
                && let Some(k) = d.hidden.iter().position(|h| !h)
            {
                v.deck.slide = k;
            }
        }
        v.deck.present = on;
        v.deck.selected = None;
        v.deck.typing = None;
        cx.notify();
    }

    /// The next (or previous) slide shown, hidden ones skipped; past the end, the show ends.
    pub fn deck_step(&mut self, by: i32, cx: &mut Context<Self>) {
        let Some((d, u)) = self.deck_both() else {
            return;
        };
        let n = d.deck.slides.len() as i32;
        let mut k = u.slide as i32 + by;
        while k >= 0 && k < n && d.hidden.get(k as usize).copied().unwrap_or(false) {
            k += by;
        }
        if k >= n && u.present {
            self.deck_present(false, cx);
            return;
        }
        if (0..n).contains(&k) {
            u.slide = k as usize;
            u.notes_of = None;
        }
        cx.notify();
    }

    pub fn deck_go(&mut self, i: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.deck_select(None, window, cx);
        if let Some(u) = self.deck_ui_mut() {
            u.slide = i;
            u.notes_of = None;
            u.menu = None;
        }
        cx.notify();
    }

    /// A shape selected (None: nothing), the text typed in left.
    pub fn deck_select(&mut self, at: Option<usize>, _window: &mut Window, cx: &mut Context<Self>) {
        self.deck_commit(cx);
        if let Some(u) = self.deck_ui_mut() {
            u.selected = at;
            u.typing = None;
            u.input = None;
            u.subs.clear();
            u.menu = None;
        }
        cx.notify();
    }

    /// Types in a text shape (or a table's cell).
    pub fn deck_type(
        &mut self,
        at: usize,
        cell: Option<(usize, usize)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.deck_ui().is_some_and(|u| u.typing == Some((at, cell))) {
            return;
        }
        self.deck_commit(cx);
        let Some((d, u)) = self.deck_both() else {
            return;
        };
        let Some(sh) = d
            .shapes
            .get(u.slide)
            .and_then(|v| v.iter().find(|s| s.at == at))
        else {
            return;
        };
        let paras = match cell {
            Some((r, c)) => sh
                .table
                .get(r)
                .and_then(|row| row.get(c))
                .cloned()
                .unwrap_or_default(),
            None => sh.paras.clone(),
        };
        let rich = rich_of(&paras);
        let align = paras.first().map(|p| p.align);
        let first = paras.first();
        let ink = color(
            first
                .and_then(|p| p.runs.first().map(|r| r.color).or(Some(p.color)))
                .unwrap_or(0),
        );
        let ink = if cell.is_some_and(|(r, _)| r == 0) {
            gpui_kit::white()
        } else {
            ink
        };
        let text = rich.text();
        let t = crate::theme::tokens(cx).clone();
        let input = cx.new(|cx| TextareaState::new(window, cx).auto_grow(1, 400));
        let decos = decorations(&rich, ink, &t);
        let end = text.len();
        input.update(cx, |i, cx| {
            i.set_value(text, window, cx);
            i.set_decorations(decos, cx);
            i.set_selected_range(end..end, cx);
            i.focus(window, cx);
        });
        let sub = cx.subscribe_in(
            &input,
            window,
            move |this, input, ev: &InputEvent, _, cx| {
                if let InputEvent::Change = ev {
                    let (v, cur) = {
                        let st = input.read(cx);
                        (st.value().to_string(), st.cursor())
                    };
                    this.deck_typed(v, cur, cx);
                }
            },
        );
        let watch = cx.observe(&input, |_, _, cx| cx.notify());
        if let Some(u) = self.deck_ui_mut() {
            u.selected = Some(at);
            u.typing = Some((at, cell));
            u.input = Some(input);
            u.rich = rich;
            u.pending = None;
            u.align = align;
            u.ink = ink;
            u.changed = false;
            u.menu = None;
            u.subs = vec![sub, watch];
        }
        cx.notify();
    }

    fn deck_typed(&mut self, value: String, cursor: usize, cx: &mut Context<Self>) {
        let t = crate::theme::tokens(cx).clone();
        self.deck_remember();
        let Some(u) = self.deck_ui_mut() else { return };
        let pending = u.pending.take();
        u.rich.follow(&value, cursor, pending);
        let decos = decorations(&u.rich, u.ink, &t);
        if let Some(i) = u.input.clone() {
            i.update(cx, |i, cx| i.set_decorations(decos, cx));
        }
        u.changed = true;
        self.deck_edited(cx);
    }

    /// The deck before a change (once per text opened), for Ctrl+Z.
    fn deck_remember(&mut self) {
        let Some((d, u)) = self.deck_both() else {
            return;
        };
        if u.changed {
            return;
        }
        u.undo.push(d.deck.clone());
        if u.undo.len() > 100 {
            u.undo.remove(0);
        }
        u.redo.clear();
    }

    fn deck_edited(&mut self, cx: &mut Context<Self>) {
        let Some(u) = self.deck_ui_mut() else { return };
        u.saved = Saved::Edited;
        u.generation += 1;
        let g = u.generation;
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(1200))
                .await;
            this.update(cx, |this, cx| {
                if this
                    .deck_ui()
                    .is_some_and(|u| u.generation == g && u.saved == Saved::Edited)
                {
                    this.deck_commit(cx);
                    this.save_deck(cx);
                }
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// The text typed in written into its slide.
    pub fn deck_commit(&mut self, _cx: &mut Context<Self>) {
        let Some((d, u)) = self.deck_both() else {
            return;
        };
        if !u.changed {
            return;
        }
        let Some((at, cell)) = u.typing else { return };
        let paras = paras_of(&u.rich, u.align);
        match cell {
            Some((r, c)) => d.deck.set_cell(u.slide, at, r, c, &paras),
            None => d.deck.set_text(u.slide, at, &paras),
        }
        u.changed = false;
        d.refresh();
    }

    pub fn deck_mark(&mut self, mark: Mark, _window: &mut Window, cx: &mut Context<Self>) {
        let t = crate::theme::tokens(cx).clone();
        let Some(input) = self.deck_ui().and_then(|u| u.input.clone()) else {
            return;
        };
        let sel = input.read(cx).selected_range();
        if sel.is_empty() {
            if let Some(u) = self.deck_ui_mut() {
                let mut st = u.pending.unwrap_or_else(|| u.rich.style_at(sel.start));
                match mark {
                    Mark::Bold => st.bold = !st.bold,
                    Mark::Italic => st.italic = !st.italic,
                    Mark::Underline => st.underline = !st.underline,
                    _ => {}
                }
                u.pending = Some(st);
            }
            cx.notify();
            return;
        }
        self.deck_remember();
        let Some(u) = self.deck_ui_mut() else { return };
        u.rich.toggle(sel, &mark);
        let decos = decorations(&u.rich, u.ink, &t);
        input.update(cx, |i, cx| i.set_decorations(decos, cx));
        u.changed = true;
        self.deck_edited(cx);
    }

    pub fn deck_align(&mut self, a: Align, _window: &mut Window, cx: &mut Context<Self>) {
        if self.deck_ui().is_none_or(|u| u.typing.is_none()) {
            return;
        }
        self.deck_remember();
        if let Some(u) = self.deck_ui_mut() {
            u.align = Some(a);
            u.changed = true;
        }
        self.deck_commit(cx);
        self.deck_edited(cx);
    }

    fn deck_notes(&mut self, i: usize, text: String, cx: &mut Context<Self>) {
        let Some((d, u)) = self.deck_both() else {
            return;
        };
        if d.deck.notes(i).as_deref() == Some(text.as_str()) {
            return;
        }
        u.undo.push(d.deck.clone());
        u.redo.clear();
        d.deck.set_notes(i, &text);
        self.deck_edited(cx);
    }

    /// A change to the deck: remembered for Ctrl+Z, drawn again, saved soon.
    fn deck_change(&mut self, cx: &mut Context<Self>, f: impl FnOnce(&mut Deck, &mut DeckUi)) {
        self.deck_commit(cx);
        let Some((d, u)) = self.deck_both() else {
            return;
        };
        u.undo.push(d.deck.clone());
        u.redo.clear();
        u.typing = None;
        u.input = None;
        u.menu = None;
        f(&mut d.deck, u);
        d.refresh();
        let n = d.deck.slides.len();
        u.slide = u.slide.min(n.saturating_sub(1));
        u.notes_of = None;
        self.deck_edited(cx);
    }

    pub fn deck_undo(&mut self, redo: bool, _window: &mut Window, cx: &mut Context<Self>) {
        self.deck_commit(cx);
        let Some((d, u)) = self.deck_both() else {
            return;
        };
        let Some(prev) = (if redo { u.redo.pop() } else { u.undo.pop() }) else {
            return;
        };
        let now = std::mem::replace(&mut d.deck, prev);
        if redo {
            u.undo.push(now);
        } else {
            u.redo.push(now);
        }
        u.typing = None;
        u.input = None;
        u.selected = None;
        u.notes_of = None;
        d.refresh();
        u.slide = u.slide.min(d.deck.slides.len().saturating_sub(1));
        self.deck_edited(cx);
    }

    pub fn deck_new_slide(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        let Some((d, u)) = self.deck_both() else {
            return;
        };
        let layout = u
            .layout
            .clone()
            .or_else(|| d.deck.layout_of(u.slide))
            .or_else(|| d.deck.layouts().first().map(|l| l.0.clone()));
        let Some(layout) = layout else { return };
        self.deck_change(cx, |deck, u| {
            u.slide = deck.new_slide(&layout, u.slide);
        });
    }

    pub fn deck_duplicate(&mut self, i: usize, cx: &mut Context<Self>) {
        self.deck_change(cx, |deck, u| u.slide = deck.duplicate(i));
    }

    pub fn deck_hide(&mut self, i: usize, cx: &mut Context<Self>) {
        self.deck_change(cx, |deck, _| {
            let h = deck.hidden(i);
            deck.set_hidden(i, !h);
        });
    }

    pub fn deck_move_slide(&mut self, from: usize, to: usize, cx: &mut Context<Self>) {
        if from == to {
            return;
        }
        self.deck_change(cx, |deck, u| {
            deck.move_slide(from, to);
            u.slide = to;
        });
    }

    pub fn deck_remove_slide(&mut self, i: usize, cx: &mut Context<Self>) {
        self.deck_change(cx, |deck, u| {
            deck.remove_slide(i);
            if u.slide >= i && u.slide > 0 {
                u.slide -= 1;
            }
        });
    }

    pub fn deck_remove_shape(&mut self, at: usize, _window: &mut Window, cx: &mut Context<Self>) {
        self.deck_change(cx, |deck, u| {
            deck.remove_shape(u.slide, at);
            u.selected = None;
        });
    }

    pub fn deck_add_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut added = None;
        self.deck_change(cx, |deck, u| {
            let (w, h) = deck.size;
            added = Some(deck.add_text_box(u.slide, w * 0.3, h * 0.42, w * 0.4, 40., "Text"));
        });
        if let Some(at) = added {
            self.deck_type(at, None, window, cx);
        }
    }

    pub fn deck_add_table(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.deck_change(cx, |deck, u| {
            let (w, h) = deck.size;
            let at = deck.add_table(u.slide, 3, 3, w * 0.1, h * 0.35, w * 0.8);
            u.selected = Some(at);
        });
    }

    pub fn deck_pick_image(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(gpui_kit::PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: None,
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = rx.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            let Ok(bytes) = std::fs::read(&path) else {
                return;
            };
            let ext = path
                .extension()
                .map(|e| e.to_string_lossy().to_ascii_lowercase())
                .unwrap_or_default();
            this.update(cx, |this, cx| this.deck_add_image(bytes, &ext, cx))
                .ok();
        })
        .detach();
    }

    /// A picture's bytes put on the slide shown, centred, at most half its width.
    pub fn deck_add_image(&mut self, bytes: Vec<u8>, ext: &str, cx: &mut Context<Self>) {
        let size = image::ImageReader::new(std::io::Cursor::new(&bytes))
            .with_guessed_format()
            .ok()
            .and_then(|r| r.into_dimensions().ok());
        let Some((pw, ph)) = size else {
            if let Some(s) = self.session() {
                s.toast = Some(tr("This picture cannot be read").into());
            }
            cx.notify();
            return;
        };
        let ext = ext.to_owned();
        self.deck_change(cx, move |deck, u| {
            let (w, h) = deck.size;
            let (mut iw, mut ih) = (pw as f32 * 0.75, ph as f32 * 0.75);
            let k = ((w * 0.5) / iw).min((h * 0.6) / ih).min(1.);
            iw *= k;
            ih *= k;
            let at = deck.add_picture(u.slide, bytes, &ext, (w - iw) / 2., (h - ih) / 2., iw, ih);
            u.selected = Some(at);
        });
    }

    /// A shape taken by its frame (or its corner, to resize).
    pub fn deck_grab(
        &mut self,
        at: usize,
        p: gpui_kit::Point<gpui_kit::Pixels>,
        resize: bool,
        cx: &mut Context<Self>,
    ) {
        self.deck_commit(cx);
        let Some((d, u)) = self.deck_both() else {
            return;
        };
        let Some(sh) = d
            .shapes
            .get(u.slide)
            .and_then(|v| v.iter().find(|s| s.at == at))
        else {
            return;
        };
        let g = [sh.x, sh.y, sh.w, sh.h];
        u.selected = Some(at);
        u.moving = Some(Moving {
            at,
            from: (f32::from(p.x), f32::from(p.y)),
            start: g,
            now: g,
            resize,
            moved: false,
        });
    }

    fn deck_drag(&mut self, p: gpui_kit::Point<gpui_kit::Pixels>, s: f32, cx: &mut Context<Self>) {
        let Some(u) = self.deck_ui_mut() else { return };
        let Some(m) = u.moving.as_mut() else { return };
        let (dx, dy) = (
            (f32::from(p.x) - m.from.0) / s,
            (f32::from(p.y) - m.from.1) / s,
        );
        let [x, y, w, h] = m.start;
        m.now = if m.resize {
            [x, y, (w + dx).max(8.), (h + dy).max(8.)]
        } else {
            [x + dx, y + dy, w, h]
        };
        m.moved = true;
        cx.notify();
    }

    /// The shape let go: its new place kept.
    pub fn end_deck_move(&mut self, cx: &mut Context<Self>) {
        let Some(m) = self.deck_ui_mut().and_then(|u| u.moving.take()) else {
            return;
        };
        if !m.moved {
            return;
        }
        let [x, y, w, h] = m.now;
        let typing = self.deck_ui().and_then(|u| u.typing);
        self.deck_change(cx, |deck, u| {
            deck.set_place(u.slide, m.at, x, y, w, h);
            u.selected = Some(m.at);
        });
        let _ = typing;
    }

    /// The deck written into its file (only when it changed).
    pub fn save_deck(&mut self, cx: &mut Context<Self>) {
        self.deck_commit(cx);
        let Some(s) = self.session() else { return };
        let Some(v) = s.library.files.viewer.as_mut() else {
            return;
        };
        if v.deck.saved == Saved::Saved {
            return;
        }
        let file = v.file;
        let Content::Slides(d) = &v.content else {
            return;
        };
        let bytes = match d.deck.write() {
            Ok(b) => b,
            Err(e) => {
                s.toast = Some(crate::trf!("Not saved: {}", e).into());
                cx.notify();
                return;
            }
        };
        v.deck.saved = Saved::Saving;
        let Some((space, _, name)) = file_of(s, file) else {
            return;
        };
        let info = match store_file(s, space, file, &name, &bytes) {
            Ok(i) => i,
            Err(e) => {
                s.toast = Some(crate::trf!("Not saved: {}", e).into());
                cx.notify();
                return;
            }
        };
        let _ = s.vault.purge_blobs(file, info.chunks);
        self.lib_change(file, |d| d.set_file(&info), cx);
        if let Some(u) = self.deck_ui_mut() {
            u.saved = Saved::Saved;
        }
        cx.notify();
    }
}
