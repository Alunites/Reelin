//! A PDF's text in the viewer (mockup 64f, D-202): selected by dragging over a page, a double
//! click (a word) or a triple click (a line), copied by Ctrl+C or the right-click menu; found by
//! the bar's Find, every match marked, Enter going to the next.

use std::sync::Arc;

use gpui_kit::TestSupportExt;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, Entity, MouseButton, SharedString, Window, div, px};

use crate::app::CleisApp;
use crate::i18n::tr;
use crate::pdf_text::PageText;
use crate::theme::*;
use crate::ui::*;
use gpui_kit::component::Sizable;

/// What the viewer keeps of a PDF's text.
#[derive(Default)]
pub struct PdfUi {
    /// Every page's text, read once the file is open.
    pub text: Option<Arc<Vec<PageText>>>,
    /// The selection: its page, its first and last characters (in the order picked).
    pub sel: Option<(usize, usize, usize)>,
    /// The button is down over a page: the selection follows the pointer.
    pub dragging: bool,
    /// The bar's Find box, made at the next drawing.
    pub find: Option<Entity<InputState>>,
    /// The matches of Find (page, first, last), and the one shown.
    pub found: Vec<(usize, usize, usize)>,
    pub at: usize,
    /// The right-click menu, where it was asked (window pixels).
    pub menu: Option<(f32, f32)>,
    /// Demo (`--lib viewer-pdf-text`): a word found and a line selected once the text is read.
    pub demo: bool,
}

impl PdfUi {
    /// The text selected.
    pub fn selected(&self) -> Option<String> {
        let (p, a, b) = self.sel?;
        let page = self.text.as_ref()?.get(p)?;
        Some(page.text(a, b))
    }
}

thread_local! {
    /// Each page's place on screen at the last drawing (left, top, width), for the pointer.
    static PAGES: std::cell::RefCell<Vec<(f32, f32, f32)>> = const { std::cell::RefCell::new(vec![]) };
}

/// How far below the first page page `page` starts (pixels), at the last drawing.
pub fn page_offset(page: usize) -> Option<f32> {
    PAGES.with(|p| {
        let p = p.borrow();
        Some(p.get(page)?.1 - p.first()?.1)
    })
}

fn pdf_mut(app: &mut CleisApp) -> Option<&mut PdfUi> {
    app.session()
        .and_then(|s| s.library.files.viewer.as_mut())
        .map(|v| &mut v.pdf)
}

/// The character under the pointer, on page `page`.
fn char_at(app: &mut CleisApp, page: usize, x: f32, y: f32) -> Option<usize> {
    let (left, top, w) = PAGES.with(|p| p.borrow().get(page).copied())?;
    let pdf = pdf_mut(app)?;
    let t = pdf.text.as_ref()?.get(page)?;
    let k = w / t.size.0.max(1.);
    t.at((x - left) / k, (y - top) / k)
}

impl CleisApp {
    /// The Find box, made when a PDF is shown (it needs the window).
    pub fn ensure_pdf_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(v) = self.session().and_then(|s| s.library.files.viewer.as_ref()) else {
            return;
        };
        if v.pdf.demo && v.pdf.text.is_some() {
            if let Some(input) = v.pdf.find.clone() {
                input.update(cx, |i, cx| i.set_value("budget", window, cx));
                self.pdf_find("budget", cx);
                if let Some(p) = pdf_mut(self) {
                    p.demo = false;
                    let line = p.text.as_ref().and_then(|t| {
                        let t = t.first()?;
                        let (a, _) = *t.find("audience").first()?;
                        Some(t.line(a))
                    });
                    if let Some((a, b)) = line {
                        p.sel = Some((0, a, b));
                        p.menu = Some((760., 400.));
                    }
                }
            }
            return;
        }
        if !matches!(v.content, super::lib_files::Content::Pdf(..)) || v.pdf.find.is_some() {
            return;
        }
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(tr("Find")));
        let sub = cx.subscribe_in(
            &input,
            window,
            |this: &mut CleisApp, i, ev, _, cx| match ev {
                InputEvent::Change => {
                    let q = i.read(cx).value().to_string();
                    this.pdf_find(&q, cx);
                }
                InputEvent::PressEnter { .. } => this.pdf_next(cx),
                _ => {}
            },
        );
        self._subs.push(sub);
        if let Some(p) = pdf_mut(self) {
            p.find = Some(input);
        }
    }

    /// Every match of `q` in the PDF; the first shown.
    pub fn pdf_find(&mut self, q: &str, cx: &mut Context<Self>) {
        let Some(p) = pdf_mut(self) else { return };
        p.found = p
            .text
            .as_ref()
            .map(|pages| {
                pages
                    .iter()
                    .enumerate()
                    .flat_map(|(i, t)| t.find(q).into_iter().map(move |(a, b)| (i, a, b)))
                    .collect()
            })
            .unwrap_or_default();
        p.at = 0;
        let first = p.found.first().map(|m| m.0);
        if let Some(page) = first {
            super::lib_files::scroll_pdf_to(page);
        }
        cx.notify();
    }

    /// Enter in Find: the next match.
    pub fn pdf_next(&mut self, cx: &mut Context<Self>) {
        let Some(p) = pdf_mut(self) else { return };
        if p.found.is_empty() {
            return;
        }
        p.at = (p.at + 1) % p.found.len();
        let page = p.found[p.at].0;
        super::lib_files::scroll_pdf_to(page);
        cx.notify();
    }

    /// Ctrl+C or Copy: the selection to the clipboard.
    pub fn pdf_copy(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(text) = pdf_mut(self).and_then(|p| {
            p.menu = None;
            p.selected()
        }) else {
            return false;
        };
        cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(text));
        if let Some(s) = self.session() {
            s.toast = Some(tr("Copied").into());
        }
        cx.notify();
        true
    }

    /// Select all: the whole page the selection (or the first page) is on.
    pub fn pdf_select_all(&mut self, cx: &mut Context<Self>) {
        let Some(p) = pdf_mut(self) else { return };
        p.menu = None;
        let page = p.sel.map_or(0, |s| s.0);
        let n = p
            .text
            .as_ref()
            .and_then(|t| t.get(page))
            .map_or(0, |t| t.chars.len());
        if n > 0 {
            p.sel = Some((page, 0, n - 1));
        }
        cx.notify();
    }

    /// Find the words selected.
    pub fn pdf_find_selection(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((q, input)) = pdf_mut(self).and_then(|p| {
            p.menu = None;
            Some((p.selected()?, p.find.clone()?))
        }) else {
            return;
        };
        let q = q.lines().next().unwrap_or_default().to_owned();
        input.update(cx, |i, cx| {
            i.set_value(q.clone(), window, cx);
            i.focus(window, cx);
        });
        self.pdf_find(&q, cx);
    }
}

/// A page and, over it, its selection and the matches of Find.
pub fn page(
    pdf: &PdfUi,
    i: usize,
    img: AnyElement,
    width: f32,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> AnyElement {
    let mut marks: Vec<AnyElement> = vec![];
    if let Some(text) = pdf.text.as_ref().and_then(|p| p.get(i)) {
        let k = width / text.size.0.max(1.);
        // One band per line of the range (characters side by side would overlap and show
        // seams).
        let rect = |a: usize, b: usize, colour: gpui_kit::Hsla, out: &mut Vec<AnyElement>| {
            let (a, b) = (a.min(b), a.max(b));
            let mut band: Option<(f32, f32, f32, f32)> = None;
            let push = |r: (f32, f32, f32, f32), out: &mut Vec<AnyElement>| {
                out.push(
                    div()
                        .absolute()
                        .left(px(r.0 * k))
                        .top(px(r.1 * k))
                        .w(px((r.2 - r.0) * k))
                        .h(px((r.3 - r.1) * k))
                        .rounded(px(2.))
                        .bg(colour)
                        .into_any_element(),
                );
            };
            for (n, c) in text.chars.iter().enumerate().take(b + 1).skip(a) {
                band = Some(match band {
                    Some(r) => (r.0.min(c.x0), r.1.min(c.y0), r.2.max(c.x1), r.3.max(c.y1)),
                    None => (c.x0, c.y0, c.x1, c.y1),
                });
                if (text.after[n] == "\n" || n == b)
                    && let Some(r) = band.take()
                {
                    push(r, out);
                }
            }
        };
        for (n, (p, a, b)) in pdf.found.iter().enumerate() {
            if *p == i {
                let strong = n == pdf.at;
                rect(*a, *b, find_colour(strong), &mut marks);
            }
        }
        if let Some((p, a, b)) = pdf.sel
            && p == i
        {
            rect(a, b, t.accent_text.opacity(0.3), &mut marks);
        }
    }
    div()
        .on_children_prepainted(move |b, _, _| {
            if let Some(b) = b.first() {
                PAGES.with(|p| {
                    let mut p = p.borrow_mut();
                    if p.len() <= i {
                        p.resize(i + 1, (0., 0., 0.));
                    }
                    p[i] = (
                        f32::from(b.origin.x),
                        f32::from(b.origin.y),
                        f32::from(b.size.width),
                    );
                });
            }
        })
        .id(SharedString::from(format!("pdf-page-{i}")))
        .relative()
        .cursor_text()
        .bg(gpui_kit::white())
        .shadow_lg()
        .child(img)
        .children(marks)
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, ev: &gpui_kit::MouseDownEvent, window, cx| {
                cx.stop_propagation();
                let (x, y) = (f32::from(ev.position.x), f32::from(ev.position.y));
                let Some(c) = char_at(this, i, x, y) else {
                    return;
                };
                if let Some(s) = this.session() {
                    window.focus(&s.main_focus, cx);
                }
                let Some(p) = pdf_mut(this) else { return };
                p.menu = None;
                let Some(text) = p.text.as_ref().and_then(|t| t.get(i)) else {
                    return;
                };
                let (a, b) = match ev.click_count {
                    2 => text.word(c),
                    n if n >= 3 => text.line(c),
                    _ => (c, c),
                };
                p.sel = Some((i, a, b));
                p.dragging = ev.click_count < 2;
                cx.notify();
            }),
        )
        .on_mouse_move(
            cx.listener(move |this, ev: &gpui_kit::MouseMoveEvent, _, cx| {
                if !pdf_mut(this).is_some_and(|p| p.dragging)
                    || ev.pressed_button != Some(MouseButton::Left)
                {
                    return;
                }
                let (x, y) = (f32::from(ev.position.x), f32::from(ev.position.y));
                let c = char_at(this, i, x, y);
                if let (Some(c), Some(p)) = (c, pdf_mut(this))
                    && let Some((page, a, _)) = p.sel
                    && page == i
                {
                    p.sel = Some((i, a, c));
                    cx.notify();
                }
            }),
        )
        .on_mouse_up(
            MouseButton::Left,
            cx.listener(|this, _, _, cx| {
                if let Some(p) = pdf_mut(this) {
                    p.dragging = false;
                }
                cx.notify();
            }),
        )
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(move |this, ev: &gpui_kit::MouseDownEvent, _, cx| {
                cx.stop_propagation();
                if let Some(p) = pdf_mut(this) {
                    p.menu = Some((f32::from(ev.position.x), f32::from(ev.position.y)));
                }
                cx.notify();
            }),
        )
        .on_click(|_, _, cx| cx.stop_propagation())
        .test_support()
        .into_any_element()
}

fn find_colour(strong: bool) -> gpui_kit::Hsla {
    gpui_kit::hsla(48. / 360., 0.95, 0.55, if strong { 0.55 } else { 0.28 })
}

/// The right-click menu over a page (mockup 64f).
pub fn menu(pdf: &PdfUi, t: &Tokens, cx: &mut Context<CleisApp>) -> Option<AnyElement> {
    let (x, y) = pdf.menu?;
    let has = pdf.sel.is_some();
    let word = pdf
        .selected()
        .map(|s| {
            s.lines()
                .next()
                .unwrap_or_default()
                .chars()
                .take(24)
                .collect::<String>()
        })
        .filter(|s| !s.trim().is_empty());
    let item = |id: &'static str, ico: &'static str, label: String, keys: &'static str| {
        div()
            .id(id)
            .h(px(30.))
            .px(px(10.))
            .flex()
            .items_center()
            .gap(px(9.))
            .rounded(RADIUS_SM)
            .cursor_pointer()
            .hover(|d| d.bg(t.surface_hover))
            .child(icon(ico, 14., t.text_muted))
            .child(div().flex_1().child(label))
            .child(
                div()
                    .text_size(TEXT_XS)
                    .text_color(t.text_faint)
                    .child(keys),
            )
    };
    let mut m = menu_box(t).w(px(230.)).occlude();
    if has {
        m = m.child(
            item("pdf-copy", "copy", tr("Copy").to_owned(), "Ctrl+C")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.pdf_copy(cx);
                }))
                .test_support(),
        );
    }
    m = m.child(
        item(
            "pdf-select-all",
            "checkbox",
            tr("Select all").to_owned(),
            "Ctrl+A",
        )
        .on_click(cx.listener(|this, _, _, cx| this.pdf_select_all(cx)))
        .test_support(),
    );
    if let Some(w) = word {
        m = m.child(
            item("pdf-find-sel", "search", crate::trf!("Find “{}”", w), "")
                .on_click(cx.listener(|this, _, window, cx| this.pdf_find_selection(window, cx)))
                .test_support(),
        );
    }
    Some(
        gpui_kit::deferred(
            gpui_kit::anchored()
                .position(gpui_kit::point(px(x), px(y)))
                .child(drop_in(m)),
        )
        .with_priority(3)
        .into_any_element(),
    )
}

/// The Find box of the bar and where the shown match stands ("2 / 5").
pub fn find_box(pdf: &PdfUi, t: &Tokens) -> Option<AnyElement> {
    let input = pdf.find.as_ref()?;
    let count = (!pdf.found.is_empty()).then(|| format!("{} / {}", pdf.at + 1, pdf.found.len()));
    Some(
        div()
            .flex()
            .items_center()
            .gap(px(6.))
            .child(
                div()
                    .id("pdf-find")
                    .w(px(170.))
                    .child(
                        gpui_kit::component::input::Input::new(input)
                            .small()
                            .prefix(icon("search", 13., t.text_faint)),
                    )
                    .test_support(),
            )
            .children(count.map(|c| {
                div()
                    .text_size(TEXT_SM)
                    .text_color(t.text_muted)
                    .whitespace_nowrap()
                    .child(c)
            }))
            .into_any_element(),
    )
}
