//! A Word document read and edited in the viewer (D-202, mockup 64g): the page as Word lays it
//! out (margins, styles, lists, tables, pictures), Read or Edit; in Edit a paragraph is typed in
//! where it stands, the bar above sets its style, marks, colour, alignment, and adds tables,
//! pictures and links. Saved as .docx (only the paragraphs edited are rewritten).

use std::collections::HashMap;
use std::sync::Arc;

use cleis_core::inline::{Mark, Rich, Style};
use cleis_core::office::TONE_HEX;
use cleis_core::office::docx::{Align, Block, Docx, Kind, NewRun, Para, Path};
use gpui_kit::TestSupportExt;
use gpui_kit::component::input::{
    Backspace, Escape, InputEvent, InputState, MoveDown, MoveUp, Redo, Textarea, TextareaState,
    Undo,
};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, Entity, FontStyle, FontWeight, HighlightStyle, Hsla, MouseButton,
    SharedString, StrikethroughStyle, StyledText, Subscription, Window, div, px,
};

use super::lib_files::{Content, file_of, store_file};
use crate::app::CleisApp;
use crate::i18n::tr;
use crate::theme::*;
use crate::ui::*;

/// A Word document as the viewer holds it: the file, its pictures ready to draw.
pub struct WordDoc {
    pub doc: Docx,
    pub images: HashMap<String, Arc<gpui_kit::Image>>,
}

impl WordDoc {
    pub fn read(bytes: &[u8]) -> Result<Self, String> {
        let doc = Docx::read(bytes)?;
        let mut images = HashMap::new();
        for p in doc.paths() {
            if let Some(Block::Para(x)) = doc.block(&p) {
                for (rid, _, _) in doc.para(x).images {
                    if let Some(img) = picture(&doc, &rid) {
                        images.insert(rid, img);
                    }
                }
            }
        }
        Ok(Self { doc, images })
    }
}

fn picture(doc: &Docx, rid: &str) -> Option<Arc<gpui_kit::Image>> {
    let (b, ext) = doc.image(rid)?;
    let f = match ext.as_str() {
        "png" => gpui_kit::ImageFormat::Png,
        "jpg" | "jpeg" => gpui_kit::ImageFormat::Jpeg,
        "gif" => gpui_kit::ImageFormat::Gif,
        "webp" => gpui_kit::ImageFormat::Webp,
        "bmp" => gpui_kit::ImageFormat::Bmp,
        "svg" => gpui_kit::ImageFormat::Svg,
        _ => return None,
    };
    Some(Arc::new(gpui_kit::Image::from_bytes(f, b.to_vec())))
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Saved {
    #[default]
    Saved,
    Edited,
    Saving,
}

#[derive(Clone, Debug, PartialEq)]
pub enum WordMenu {
    Style,
    Color,
    Align,
    /// A table's cell (the path of a paragraph in it).
    Cell(Path),
    Link,
}

/// The editor's state.
pub struct WordUi {
    pub editing: bool,
    /// The paragraph typed in.
    pub at: Option<Path>,
    pub input: Option<Entity<TextareaState>>,
    pub rich: Rich,
    pub pending: Option<Style>,
    pub kind: Kind,
    pub align: Align,
    /// The colour of the paragraph typed in, as drawn.
    pub ink: Option<Hsla>,
    /// The paragraph changed since it was opened (written back when left).
    pub changed: bool,
    pub undo: Vec<Docx>,
    pub redo: Vec<Docx>,
    pub saved: Saved,
    /// Raised at each change: a save waits for a second of quiet.
    pub generation: u64,
    pub menu: Option<WordMenu>,
    pub link: Option<Entity<InputState>>,
    pub subs: Vec<Subscription>,
}

impl Default for WordUi {
    fn default() -> Self {
        Self {
            editing: false,
            at: None,
            input: None,
            rich: Rich::plain(""),
            pending: None,
            kind: Kind::Normal,
            align: Align::Left,
            ink: None,
            changed: false,
            undo: vec![],
            redo: vec![],
            saved: Saved::Saved,
            generation: 0,
            menu: None,
            link: None,
            subs: vec![],
        }
    }
}

/// A paragraph's text and marks as the box edits them.
pub fn rich_of(p: &Para) -> Rich {
    let text = p.text();
    let mut r = Rich::plain(&text);
    let mut at = 0;
    for run in &p.runs {
        let range = at..at + run.text.len();
        let l = &run.look;
        for (on, mark) in [
            (l.bold, Mark::Bold),
            (l.italic, Mark::Italic),
            (l.underline, Mark::Underline),
            (l.strike, Mark::Strike),
        ] {
            if on == Some(true) {
                r.set(range.clone(), &mark, true);
            }
        }
        if let Some(u) = &run.link {
            r.set(range.clone(), &Mark::Link(Some(u.clone())), true);
        }
        at = range.end;
    }
    r
}

/// The runs to write for a paragraph's text and marks.
pub fn runs_of(r: &Rich) -> Vec<NewRun> {
    let text = r.text();
    r.runs()
        .into_iter()
        .map(|run| NewRun {
            text: text[run.range.clone()].to_owned(),
            bold: run.style.bold,
            italic: run.style.italic,
            underline: run.style.underline,
            strike: run.style.strike,
            color: (run.style.color > 0).then(|| TONE_HEX[run.style.color as usize - 1]),
            link: run.link.clone(),
        })
        .collect()
}

/// The colour of a paragraph's text (its first run's).
fn ink_of(p: &Para, t: &Tokens) -> Option<Hsla> {
    let c = p.runs.first().and_then(|r| r.look.color).or(p.look.color);
    Some(ink(c, t))
}

/// The box's decorations: the paragraph's colour under the marks typed.
fn decorations(
    rich: &Rich,
    ink: Option<Hsla>,
    t: &Tokens,
) -> Vec<gpui_kit::component::input::TextDecoration> {
    let mut out = vec![];
    if let Some(c) = ink
        && !rich.is_empty()
    {
        out.push(gpui_kit::component::input::TextDecoration::new(
            0..rich.len(),
            HighlightStyle {
                color: Some(c),
                ..Default::default()
            },
        ));
    }
    out.extend(super::page_blocks::decorations(rich, t));
    out
}

/// A colour of the document (black when it has none: the page is white, as in Word).
fn ink(c: Option<u32>, _t: &Tokens) -> Hsla {
    gpui_kit::rgb(c.unwrap_or(0)).into()
}

fn paper(_t: &Tokens) -> Hsla {
    gpui_kit::rgb(0xffffff).into()
}

/// Points to pixels at zoom `k`.
fn pt(v: f32, k: f32) -> f32 {
    v * 96. / 72. * k
}

/// The labels of the lists' items (`•`, `1.`, `a.`…), by paragraph.
fn labels(doc: &Docx) -> HashMap<Path, String> {
    let mut out = HashMap::new();
    let mut counts: HashMap<(String, u8), usize> = HashMap::new();
    for p in doc.paths() {
        let Some(Block::Para(x)) = doc.block(&p) else {
            continue;
        };
        let para = doc.para(x);
        match (para.kind, &para.list) {
            (Kind::Bullet(l), _) => {
                out.insert(p, ["•", "◦", "▪"][l as usize % 3].to_owned());
            }
            (Kind::Number(l), Some((n, _))) => {
                let c = counts.entry((n.clone(), l)).or_insert(0);
                *c += 1;
                let v = *c;
                // A deeper level starts again under each item.
                counts.retain(|(m, d), _| m != n || *d <= l);
                let label = match l % 3 {
                    1 => format!("{}.", (b'a' + ((v - 1) % 26) as u8) as char),
                    2 => format!("{}.", roman(v)),
                    _ => format!("{v}."),
                };
                out.insert(p, label);
            }
            _ => {}
        }
    }
    out
}

fn roman(mut n: usize) -> String {
    let mut s = String::new();
    for (v, r) in [(10, "x"), (9, "ix"), (5, "v"), (4, "iv"), (1, "i")] {
        while n >= v {
            s.push_str(r);
            n -= v;
        }
    }
    s
}

fn kind_label(k: Kind) -> &'static str {
    match k {
        Kind::Normal => "Normal text",
        Kind::Title => "Title",
        Kind::Heading(1) => "Heading 1",
        Kind::Heading(2) => "Heading 2",
        Kind::Heading(_) => "Heading 3",
        Kind::Bullet(_) => "Bulleted list",
        Kind::Number(_) => "Numbered list",
    }
}

/// The document's page in the viewer, the bar above it in Edit.
pub fn body(
    v: &super::lib_files::Viewer,
    w: &WordDoc,
    k: f32,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> AnyElement {
    let ui = &v.word;
    let doc = &w.doc;
    let [pw, ph, ml, mr, mt, mb] = doc.page();
    let labels = labels(doc);
    let mut page = div()
        .id("word-page")
        .w(px(pt(pw, k)))
        .flex_none()
        .min_h(px(pt(ph, k)))
        .pt(px(pt(mt, k)))
        .pb(px(pt(mb, k)))
        .pl(px(pt(ml, k)))
        .pr(px(pt(mr, k)))
        .bg(paper(t))
        .border_1()
        .border_color(t.line)
        .shadow_lg()
        .flex()
        .flex_col()
        .text_color(ink(None, t))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(cx.listener(|this, _, window, cx| {
            // A click below the text: the last paragraph, typed at its end.
            this.word_close_menu(cx);
            if this.word_ui().is_some_and(|u| u.editing && u.at.is_none()) {
                let last = this.word_doc().and_then(|d| d.doc.paths().last().cloned());
                if let Some(p) = last {
                    this.word_edit_at(p, None, window, cx);
                }
            }
        }));
    let text_w = pt(pw - ml - mr, k);
    for (i, b) in doc.blocks.iter().enumerate() {
        page = page.child(block_el(w, ui, vec![i], b, k, text_w, &labels, t, cx));
    }
    let page = page.test_support();
    let mut col = div().size_full().flex().flex_col().relative();
    if ui.editing {
        // Edit: the bar comes down into place (07/12/2026).
        col = col.child(crate::ui::unfold(
            "word-bar-in",
            div().child(bar(ui, t, cx)),
        ));
    }
    col.child(
        div()
            .id("word-scroll")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .overflow_x_scroll()
            .py(px(24.))
            .child(div().min_w_full().flex().justify_center().child(page)),
    )
    .child(
        div()
            .absolute()
            .right(px(16.))
            .bottom(px(12.))
            .px(px(8.))
            .py(px(3.))
            .rounded(RADIUS_SM)
            .bg(t.surface_raised)
            .border_1()
            .border_color(t.line)
            .text_size(TEXT_XS)
            .text_color(t.text_muted)
            .child(crate::i18n::plural(doc.words(), "{} word", "{} words")),
    )
    .into_any_element()
}

#[allow(clippy::too_many_arguments)]
fn block_el(
    w: &WordDoc,
    ui: &WordUi,
    path: Path,
    b: &Block,
    k: f32,
    width: f32,
    labels: &HashMap<Path, String>,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> AnyElement {
    match b {
        Block::Para(x) => para_el(w, ui, path, x, k, width, labels, t, cx),
        Block::Table(tb) => {
            // Its columns' widths (equal shares when the table has no grid).
            let cols = tb
                .rows
                .iter()
                .map(|r| r.cells.iter().map(|c| c.span()).sum::<usize>())
                .max()
                .unwrap_or(1);
            let mut grid = tb.grid();
            if grid.len() < cols {
                grid = vec![1.; cols];
            }
            let total: f32 = grid.iter().sum::<f32>().max(1.);
            let lines = tb.borders();
            let mut g = div().my(px(4.)).flex().flex_col().when(lines, |d| {
                d.border_t_1().border_l_1().border_color(t.line_strong)
            });
            for (r, row) in tb.rows.iter().enumerate() {
                let mut line = div().flex();
                let mut col = 0;
                for (c, cell) in row.cells.iter().enumerate() {
                    let span = cell.span();
                    let share: f32 = grid.iter().skip(col).take(span).sum::<f32>().max(1.);
                    col += span;
                    let cw = width * share / total;
                    let mut inner = div()
                        .w(px(cw))
                        .flex_none()
                        .px(px(pt(5.4, k)))
                        .py(px(pt(2., k)))
                        .flex()
                        .flex_col()
                        .when(lines, |d| {
                            d.border_r_1().border_b_1().border_color(t.line_strong)
                        })
                        .when_some(cell.fill(), |d, f| d.bg(ink_bg(f, t)));
                    for (bi, cb) in cell.blocks.iter().enumerate() {
                        let mut p = path.clone();
                        p.extend([r, c, bi]);
                        inner =
                            inner.child(block_el(w, ui, p, cb, k, cw - pt(10.8, k), labels, t, cx));
                    }
                    line = line.child(inner);
                }
                g = g.child(line);
            }
            g.into_any_element()
        }
        Block::Other(_) => div().into_any_element(),
    }
}

thread_local! {
    static FONTS: std::cell::RefCell<Option<std::collections::HashSet<String>>> =
        const { std::cell::RefCell::new(None) };
}

/// Whether this computer has the font (otherwise the app's own stands in).
fn installed(name: &str, cx: &mut Context<CleisApp>) -> bool {
    FONTS.with(|f| {
        let mut f = f.borrow_mut();
        let set = f.get_or_insert_with(|| {
            cx.text_system()
                .all_font_names()
                .into_iter()
                .map(|n| n.to_lowercase())
                .collect()
        });
        set.contains(&name.to_lowercase())
    })
}

fn ink_bg(c: u32, _t: &Tokens) -> Hsla {
    gpui_kit::rgb(c).into()
}

#[allow(clippy::too_many_arguments)]
fn para_el(
    w: &WordDoc,
    ui: &WordUi,
    path: Path,
    x: &str,
    k: f32,
    width: f32,
    labels: &HashMap<Path, String>,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> AnyElement {
    let p = w.doc.para(x);
    let first = p.runs.first().map(|r| &r.look).unwrap_or(&p.look);
    let size = pt(first.size.or(p.look.size).unwrap_or(11.), k);
    let line = (size * 1.3).round();
    let color = ink(first.color.or(p.look.color), t);
    let font = first
        .font
        .clone()
        .or_else(|| p.look.font.clone())
        .filter(|f| installed(f, cx));
    let editing = ui.at.as_ref() == Some(&path) && ui.input.is_some();
    let id = SharedString::from(format!(
        "word-p-{}",
        path.iter()
            .map(|n| n.to_string())
            .collect::<Vec<_>>()
            .join("-")
    ));
    let label = labels.get(&path).cloned();
    let indent = match p.kind {
        Kind::Bullet(l) | Kind::Number(l) => pt(18. * (l as f32 + 1.), k),
        _ => 0.,
    };
    let text_el: AnyElement = if editing {
        let input = ui.input.clone().unwrap();
        div()
            .id("word-editing")
            .w_full()
            .text_size(px(size))
            .line_height(px(line))
            .text_color(color)
            .when_some(font.clone(), |d, f| d.font_family(SharedString::from(f)))
            .capture_action(cx.listener(|this, _: &Backspace, window, cx| {
                if this.word_backspace(window, cx) {
                    cx.stop_propagation();
                }
            }))
            .capture_action(cx.listener(|this, _: &MoveUp, window, cx| {
                if this.word_arrow(false, window, cx) {
                    cx.stop_propagation();
                }
            }))
            .capture_action(cx.listener(|this, _: &MoveDown, window, cx| {
                if this.word_arrow(true, window, cx) {
                    cx.stop_propagation();
                }
            }))
            .capture_action(cx.listener(|this, _: &Escape, _, cx| {
                cx.stop_propagation();
                this.word_leave(cx);
            }))
            .capture_action(cx.listener(|this, _: &Undo, window, cx| {
                cx.stop_propagation();
                this.word_undo(false, window, cx);
            }))
            .capture_action(cx.listener(|this, _: &Redo, window, cx| {
                cx.stop_propagation();
                this.word_undo(true, window, cx);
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
                        this.word_mark(mark, window, cx);
                    } else if ev.keystroke.key == "s" {
                        cx.stop_propagation();
                        this.word_leave_keep(cx);
                        this.save_word(cx);
                    }
                }),
            )
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(|_, _, cx| cx.stop_propagation())
            .child(
                div().mx(px(-4.)).child(
                    gpui_kit::component::Sizable::xsmall(Textarea::new(&input))
                        .appearance(false)
                        .text_size(px(size))
                        .line_height(px(line))
                        .p_0(),
                ),
            )
            .into_any_element()
    } else {
        let text = p.text();
        let mut hl: Vec<(std::ops::Range<usize>, HighlightStyle)> = vec![];
        let mut at = 0;
        for r in &p.runs {
            let range = at..at + r.text.len();
            at = range.end;
            let l = &r.look;
            let mut h = HighlightStyle::default();
            if l.bold == Some(true) {
                h.font_weight = Some(FontWeight::BOLD);
            }
            if l.italic == Some(true) {
                h.font_style = Some(FontStyle::Italic);
            }
            if l.underline == Some(true) || r.link.is_some() {
                h.underline = Some(gpui_kit::UnderlineStyle {
                    thickness: px(1.),
                    color: None,
                    wavy: false,
                });
            }
            if l.strike == Some(true) {
                h.strikethrough = Some(StrikethroughStyle {
                    thickness: px(1.),
                    color: None,
                });
            }
            if r.link.is_some() {
                h.color = Some(gpui_kit::rgb(0x0563C1).into());
            } else if l.color.is_some() {
                h.color = Some(ink(l.color, t));
            }
            if let Some(b) = l.highlight {
                h.background_color = Some(ink_bg(b, t));
            }
            hl.push((range, h));
        }
        let styled = StyledText::new(if text.is_empty() {
            " ".to_owned()
        } else {
            text.clone()
        })
        .with_highlights(if text.is_empty() { vec![] } else { hl });
        let layout = styled.layout().clone();
        let path2 = path.clone();
        div()
            .id(id.clone())
            .w_full()
            .min_h(px(line))
            .text_size(px(size))
            .line_height(px(line))
            .text_color(color)
            .when_some(font.clone(), |d, f| d.font_family(SharedString::from(f)))
            .when(ui.editing, |d| d.cursor_text())
            .child(styled)
            .when(ui.editing, |d| {
                d.on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, ev: &gpui_kit::MouseDownEvent, window, cx| {
                        cx.stop_propagation();
                        let at = layout.index_for_position(ev.position).unwrap_or_else(|i| i);
                        this.word_edit_at(path2.clone(), Some(at), window, cx);
                    }),
                )
            })
            .test_support()
            .into_any_element()
    };
    let in_table = path.len() > 1;
    let path3 = path.clone();
    let mut el = div()
        .w_full()
        .pt(px(pt(p.before, k)))
        .pb(px(pt(p.after, k)))
        .flex()
        .flex_col()
        .map(|d| match p.align {
            Align::Center => d.items_center().text_center(),
            Align::Right => d.items_end().text_right(),
            _ => d,
        });
    el = el.child(
        div()
            .w_full()
            .flex()
            .pl(px(indent))
            .relative()
            .when_some(label, |d, l| {
                d.child(
                    div()
                        .absolute()
                        .left(px(indent - pt(14., k)))
                        .text_size(px(size))
                        .line_height(px(line))
                        .text_color(color)
                        .child(l),
                )
            })
            .child(div().flex_1().min_w_0().child(text_el)),
    );
    for (rid, iw, ih) in &p.images {
        if let Some(img) = w.images.get(rid) {
            let (mut pw, mut ph) = (pt(*iw, k), pt(*ih, k));
            if pw > width && width > 0. {
                ph *= width / pw;
                pw = width;
            }
            el = el.child(
                gpui_kit::img(img.clone())
                    .w(px(pw))
                    .h(px(ph))
                    .object_fit(gpui_kit::ObjectFit::Contain),
            );
        }
    }
    if in_table && ui.editing {
        el = el.on_mouse_down(
            MouseButton::Right,
            cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                if let Some(u) = this.word_ui_mut() {
                    u.menu = Some(WordMenu::Cell(path3.clone()));
                }
                cx.notify();
            }),
        );
    }
    let menu = match &ui.menu {
        Some(WordMenu::Cell(p)) if *p == path => Some(cell_menu(p.clone(), t, cx)),
        _ => None,
    };
    el.relative()
        .children(menu.map(|m| popup_below_left(m, px(line)).into_any_element()))
        .into_any_element()
}

fn cell_menu(path: Path, t: &Tokens, cx: &mut Context<CleisApp>) -> AnyElement {
    let n = path.len();
    let table: Path = path[..n - 3].to_vec();
    let (row, col) = (path[n - 3], path[n - 2]);
    let item = |id: &'static str, label: &'static str, op: TableOp, cx: &mut Context<CleisApp>| {
        let table = table.clone();
        menu_item(id, t, None, label, matches!(op, TableOp::Drop))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.word_table(table.clone(), row, col, op, window, cx)
            }))
            .test_support()
    };
    drop_in(
        menu_box(t)
            .relative()
            .id("word-cell-menu")
            .child(item(
                "word-row-below",
                "Add a row below",
                TableOp::RowBelow,
                cx,
            ))
            .child(item(
                "word-col-right",
                "Add a column to the right",
                TableOp::ColRight,
                cx,
            ))
            .child(item(
                "word-row-drop",
                "Delete the row",
                TableOp::RowDrop,
                cx,
            ))
            .child(item(
                "word-col-drop",
                "Delete the column",
                TableOp::ColDrop,
                cx,
            ))
            .child(item(
                "word-table-drop",
                "Delete the table",
                TableOp::Drop,
                cx,
            )),
    )
    .into_any_element()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TableOp {
    RowBelow,
    ColRight,
    RowDrop,
    ColDrop,
    Drop,
}

/// The bar of Edit (mockup 64g): undo, style, marks, colour, alignment, table, picture, link.
fn bar(ui: &WordUi, t: &Tokens, cx: &mut Context<CleisApp>) -> AnyElement {
    let typing = ui.at.is_some();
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
            .gap(px(4.))
            .rounded(RADIUS_SM)
            .cursor_pointer()
            .text_color(t.text)
            .when(on, |d| d.text_color(t.accent_text).bg(t.accent_soft))
            .when(!typing, |d| d.opacity(0.5))
            .hover(|d| d.bg(t.surface_hover))
    };
    let sep = || div().w(px(1.)).h(px(18.)).mx(px(4.)).bg(t.line);
    let act = |id: &str,
               el: gpui_kit::Stateful<gpui_kit::Div>,
               tip_text: &'static str,
               f: fn(&mut CleisApp, &mut Window, &mut Context<CleisApp>),
               cx: &mut Context<CleisApp>| {
        let _ = id;
        el.tooltip(tip(tr(tip_text)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    f(this, window, cx);
                }),
            )
            .test_support()
            .into_any_element()
    };
    let mark = |id: &'static str, label: &'static str, m: Mark, tip_text: &'static str| {
        let on = if sel.is_empty() {
            let st = ui.pending.unwrap_or_else(|| ui.rich.style_at(sel.start));
            match m {
                Mark::Bold => st.bold,
                Mark::Italic => st.italic,
                Mark::Underline => st.underline,
                Mark::Strike => st.strike,
                _ => false,
            }
        } else {
            ui.rich.has(sel.clone(), &m)
        };
        let mut g = div().child(label);
        g = match m {
            Mark::Bold => g.font_weight(W_STRONG),
            Mark::Italic => g.italic(),
            Mark::Underline => g.underline(),
            Mark::Strike => g.line_through(),
            _ => g,
        };
        (id, on, g, m, tip_text)
    };
    let mut row = div()
        .id("word-bar")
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
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
    row = row
        .child(act(
            "word-undo",
            btn("word-undo", false).child(icon("undo", 15., t.text_muted)),
            "Undo (Ctrl+Z)",
            |a, w, cx| a.word_undo(false, w, cx),
            cx,
        ))
        .child(act(
            "word-redo",
            btn("word-redo", false).child(icon("redo", 15., t.text_muted)),
            "Redo (Ctrl+Y)",
            |a, w, cx| a.word_undo(true, w, cx),
            cx,
        ))
        .child(sep());
    // Style: Normal text, Title, headings, lists.
    let style_open = ui.menu == Some(WordMenu::Style);
    let mut style_btn = div().relative().child(
        btn("word-style", style_open)
            .w(px(150.))
            .justify_between()
            .border_1()
            .border_color(t.line_strong)
            .child(tr(kind_label(ui.kind)))
            .child(icon("caretD", 12., t.text_muted))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    cx.stop_propagation();
                    this.word_toggle_menu(WordMenu::Style, cx);
                }),
            )
            .test_support(),
    );
    if style_open {
        let mut m = menu_box(t).relative().id("word-style-menu");
        for (n, k) in [
            ("normal", Kind::Normal),
            ("title", Kind::Title),
            ("h1", Kind::Heading(1)),
            ("h2", Kind::Heading(2)),
            ("h3", Kind::Heading(3)),
            ("bullet", Kind::Bullet(0)),
            ("number", Kind::Number(0)),
        ] {
            m = m.child(
                super::ctx::check_item(
                    format!("word-kind-{n}"),
                    t,
                    kind_label(k),
                    std::mem::discriminant(&ui.kind) == std::mem::discriminant(&k)
                        && (!matches!(k, Kind::Heading(_)) || ui.kind == k),
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.word_kind(k, window, cx);
                    }),
                )
                .test_support(),
            );
        }
        style_btn = style_btn.child(popup_below_left(drop_in(m), px(28.)));
    }
    row = row.child(style_btn).child(sep());
    for (id, on, g, m, tip_text) in [
        mark("word-bold", "B", Mark::Bold, "Bold (Ctrl+B)"),
        mark("word-italic", "I", Mark::Italic, "Italic (Ctrl+I)"),
        mark("word-underline", "U", Mark::Underline, "Underline (Ctrl+U)"),
        mark("word-strike", "S", Mark::Strike, "Strikethrough"),
    ] {
        row = row.child(
            btn(id, on)
                .font_weight(W_STRONG)
                .child(g)
                .tooltip(tip(tr(tip_text)))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.word_mark(m.clone(), window, cx);
                    }),
                )
                .test_support(),
        );
    }
    // Colour: automatic, or one of the page's tones.
    let color_open = ui.menu == Some(WordMenu::Color);
    let mut color_btn = div().relative().child(
        btn("word-color", color_open)
            .tooltip(tip(tr("Text colour")))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .font_weight(W_STRONG)
                    .child("A")
                    .child(div().w(px(12.)).h(px(2.)).bg(t.danger_text)),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    cx.stop_propagation();
                    this.word_toggle_menu(WordMenu::Color, cx);
                }),
            )
            .test_support(),
    );
    if color_open {
        let mut m = menu_box(t).relative().id("word-color-menu");
        for n in 0..=cleis_core::inline::TONES.len() as u8 {
            let name = if n == 0 {
                "Automatic".to_owned()
            } else {
                let s = cleis_core::inline::TONES[n as usize - 1];
                s[..1].to_uppercase() + &s[1..]
            };
            m = m.child(
                menu_item(format!("word-tone-{n}"), t, None, name, false)
                    .child(div().ml_auto().size(px(12.)).rounded(px(3.)).bg(if n == 0 {
                        t.text
                    } else {
                        super::page_blocks::text_tone(t, n)
                    }))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, window, cx| {
                            cx.stop_propagation();
                            this.word_mark(Mark::Color(n), window, cx);
                            this.word_close_menu(cx);
                        }),
                    )
                    .test_support(),
            );
        }
        color_btn = color_btn.child(popup_below_left(drop_in(m), px(28.)));
    }
    row = row.child(color_btn).child(sep());
    for (n, a, ico, tip_text) in [
        ("left", Align::Left, "textL", "Align left"),
        ("center", Align::Center, "textC", "Centre"),
        ("right", Align::Right, "textR", "Align right"),
        ("justify", Align::Justify, "textJ", "Justify"),
    ] {
        row = row.child(
            btn(&format!("word-align-{n}"), typing && ui.align == a)
                .child(icon(ico, 15., t.text_muted))
                .tooltip(tip(tr(tip_text)))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.word_align(a, window, cx);
                    }),
                )
                .test_support(),
        );
    }
    row = row
        .child(sep())
        .child(act(
            "word-bullets",
            btn("word-bullets", matches!(ui.kind, Kind::Bullet(_)) && typing).child(icon(
                "bullets",
                15.,
                t.text_muted,
            )),
            "Bulleted list",
            |a, w, cx| {
                let k = if a
                    .word_ui()
                    .is_some_and(|u| matches!(u.kind, Kind::Bullet(_)))
                {
                    Kind::Normal
                } else {
                    Kind::Bullet(0)
                };
                a.word_kind(k, w, cx)
            },
            cx,
        ))
        .child(act(
            "word-numbers",
            btn("word-numbers", matches!(ui.kind, Kind::Number(_)) && typing).child(icon(
                "numbers",
                15.,
                t.text_muted,
            )),
            "Numbered list",
            |a, w, cx| {
                let k = if a
                    .word_ui()
                    .is_some_and(|u| matches!(u.kind, Kind::Number(_)))
                {
                    Kind::Normal
                } else {
                    Kind::Number(0)
                };
                a.word_kind(k, w, cx)
            },
            cx,
        ))
        .child(sep())
        .child(act(
            "word-table",
            btn("word-table", false).child(icon("table", 15., t.text_muted)),
            "Insert a table",
            |a, w, cx| a.word_insert_table(w, cx),
            cx,
        ))
        .child(act(
            "word-image",
            btn("word-image", false).child(icon("image", 15., t.text_muted)),
            "Insert a picture",
            |a, w, cx| a.word_pick_image(w, cx),
            cx,
        ));
    // Link: an address for the words selected.
    let link_open = ui.menu == Some(WordMenu::Link);
    let mut link_btn = div().relative().child(
        btn("word-link", link_open)
            .child(icon("link", 15., t.text_muted))
            .tooltip(tip(tr("Link")))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    cx.stop_propagation();
                    this.word_open_link(window, cx);
                }),
            )
            .test_support(),
    );
    if link_open && let Some(input) = &ui.link {
        link_btn = link_btn.child(popup_below_left(
            drop_in(
                menu_box(t)
                    .relative()
                    .id("word-link-menu")
                    .w(px(320.))
                    .p(px(8.))
                    .child(crate::ui::Input::new(input)),
            ),
            px(28.),
        ));
    }
    row.child(link_btn).test_support().into_any_element()
}

/// The Read / Edit switch and the save state, in the viewer's bar.
pub fn tools(ui: &WordUi, may: bool, t: &Tokens, cx: &mut Context<CleisApp>) -> Vec<AnyElement> {
    let mut out = vec![];
    if !may {
        return out;
    }
    let at = usize::from(ui.editing);
    let opts = [(tr("Read"), "eye"), (tr("Edit"), "pen")]
        .into_iter()
        .enumerate()
        .map(|(i, (label, ico))| {
            seg_option(SharedString::from(format!("word-mode-{i}")), t, i == at)
                .gap(px(5.))
                .child(icon(
                    ico,
                    13.,
                    if i == at { t.accent_text } else { t.text_muted },
                ))
                .child(label)
                .on_click(cx.listener(move |this, _, _, cx| this.word_mode(i == 1, cx)))
                .test_support()
                .into_any_element()
        })
        .collect();
    out.push(
        div()
            .flex()
            .child(slide_seg("word-mode", t, at, opts))
            .into_any_element(),
    );
    out.push(
        div()
            .id("word-saved")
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
    out
}

impl CleisApp {
    pub fn word_ui(&mut self) -> Option<&WordUi> {
        self.session()
            .and_then(|s| s.library.files.viewer.as_ref())
            .map(|v| &v.word)
    }

    pub fn word_ui_mut(&mut self) -> Option<&mut WordUi> {
        self.session()
            .and_then(|s| s.library.files.viewer.as_mut())
            .map(|v| &mut v.word)
    }

    pub fn word_doc(&mut self) -> Option<&mut WordDoc> {
        match self
            .session()
            .and_then(|s| s.library.files.viewer.as_mut())
            .map(|v| &mut v.content)
        {
            Some(Content::Word(w)) => Some(w),
            _ => None,
        }
    }

    /// Both halves at once (the document and the editor).
    fn word_both(&mut self) -> Option<(&mut WordDoc, &mut WordUi)> {
        let v = self.session()?.library.files.viewer.as_mut()?;
        match &mut v.content {
            Content::Word(w) => Some((w, &mut v.word)),
            _ => None,
        }
    }

    pub fn word_mode(&mut self, edit: bool, cx: &mut Context<Self>) {
        if !edit {
            self.word_leave(cx);
        }
        if let Some(u) = self.word_ui_mut() {
            u.editing = edit;
            u.menu = None;
        }
        cx.notify();
    }

    pub fn word_toggle_menu(&mut self, m: WordMenu, cx: &mut Context<Self>) {
        if let Some(u) = self.word_ui_mut() {
            u.menu = if u.menu.as_ref() == Some(&m) {
                None
            } else {
                Some(m)
            };
        }
        cx.notify();
    }

    pub fn word_close_menu(&mut self, cx: &mut Context<Self>) {
        if let Some(u) = self.word_ui_mut()
            && u.menu.take().is_some()
        {
            cx.notify();
        }
    }

    /// Types in paragraph `path`, the caret at byte `at` (its end when None).
    pub fn word_edit_at(
        &mut self,
        path: Path,
        at: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.word_ui().is_some_and(|u| u.at.as_ref() == Some(&path)) {
            if let Some(input) = self.word_ui().and_then(|u| u.input.clone()) {
                input.update(cx, |i, cx| {
                    let len = i.value().len();
                    let at = at.unwrap_or(len).min(len);
                    i.set_selected_range(at..at, cx);
                    i.focus(window, cx);
                });
            }
            return;
        }
        self.word_commit(cx);
        let Some(w) = self.word_doc() else { return };
        let Some(Block::Para(x)) = w.doc.block(&path).cloned() else {
            return;
        };
        let p = w.doc.para(&x);
        let rich = rich_of(&p);
        let text = rich.text();
        let t = crate::theme::tokens(cx).clone();
        let input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(1, 4000)
                .submit_on_enter(true)
        });
        let at = at.unwrap_or(text.len()).min(text.len());
        let decos = decorations(&rich, ink_of(&p, &t), &t);
        input.update(cx, |i, cx| {
            i.set_value(text, window, cx);
            i.set_decorations(decos, cx);
            i.set_selected_range(at..at, cx);
            i.focus(window, cx);
        });
        let sub = cx.subscribe_in(
            &input,
            window,
            move |this, input, ev: &InputEvent, window, cx| match ev {
                InputEvent::Change => {
                    let (v, cur) = {
                        let st = input.read(cx);
                        (st.value().to_string(), st.cursor())
                    };
                    this.word_typed(v, cur, cx);
                }
                InputEvent::PressEnter { secondary, .. } if !*secondary => {
                    this.word_enter(window, cx);
                }
                _ => {}
            },
        );
        let watch = cx.observe(&input, |_, _, cx| cx.notify());
        if let Some(u) = self.word_ui_mut() {
            u.at = Some(path);
            u.input = Some(input);
            u.rich = rich;
            u.pending = None;
            u.kind = p.kind;
            u.align = p.align;
            u.ink = ink_of(&p, &t);
            u.changed = false;
            u.menu = None;
            u.subs = vec![sub, watch];
        }
        cx.notify();
    }

    fn word_typed(&mut self, value: String, cursor: usize, cx: &mut Context<Self>) {
        let t = crate::theme::tokens(cx).clone();
        self.word_remember();
        let Some(u) = self.word_ui_mut() else { return };
        let pending = u.pending.take();
        u.rich.follow(&value, cursor, pending);
        let decos = decorations(&u.rich, u.ink, &t);
        if let Some(i) = u.input.clone() {
            i.update(cx, |i, cx| i.set_decorations(decos, cx));
        }
        u.changed = true;
        self.word_edited(cx);
    }

    /// The document before a change, for Ctrl+Z (once per paragraph opened).
    fn word_remember(&mut self) {
        let Some((w, u)) = self.word_both() else {
            return;
        };
        if u.changed {
            return;
        }
        u.undo.push(w.doc.clone());
        if u.undo.len() > 200 {
            u.undo.remove(0);
        }
        u.redo.clear();
    }

    /// A change: saved after a second without another.
    fn word_edited(&mut self, cx: &mut Context<Self>) {
        let Some(u) = self.word_ui_mut() else { return };
        u.saved = Saved::Edited;
        u.generation += 1;
        let g = u.generation;
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(1200))
                .await;
            this.update(cx, |this, cx| {
                if this
                    .word_ui()
                    .is_some_and(|u| u.generation == g && u.saved == Saved::Edited)
                {
                    this.word_commit(cx);
                    this.save_word(cx);
                }
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// The paragraph typed in written back into the document.
    pub fn word_commit(&mut self, _cx: &mut Context<Self>) {
        let Some((w, u)) = self.word_both() else {
            return;
        };
        if !u.changed {
            return;
        }
        let Some(path) = u.at.clone() else { return };
        let Some(Block::Para(x)) = w.doc.block(&path).cloned() else {
            return;
        };
        let new = w
            .doc
            .write_para(&x, &runs_of(&u.rich), u.kind, u.align, true);
        if let Some(b) = w.doc.block_mut(&path) {
            *b = Block::Para(new);
        }
        u.changed = false;
    }

    /// Escape or a click outside: the paragraph is left.
    pub fn word_leave(&mut self, cx: &mut Context<Self>) {
        self.word_commit(cx);
        if let Some(u) = self.word_ui_mut() {
            u.at = None;
            u.input = None;
            u.subs.clear();
            u.menu = None;
        }
        cx.notify();
    }

    /// Written back, the caret kept (Ctrl+S).
    fn word_leave_keep(&mut self, cx: &mut Context<Self>) {
        self.word_commit(cx);
    }

    pub fn word_mark(&mut self, mark: Mark, _window: &mut Window, cx: &mut Context<Self>) {
        let t = crate::theme::tokens(cx).clone();
        let Some(input) = self.word_ui().and_then(|u| u.input.clone()) else {
            return;
        };
        let sel = input.read(cx).selected_range();
        if sel.is_empty() {
            if let Some(u) = self.word_ui_mut() {
                let mut st = u.pending.unwrap_or_else(|| u.rich.style_at(sel.start));
                match mark {
                    Mark::Bold => st.bold = !st.bold,
                    Mark::Italic => st.italic = !st.italic,
                    Mark::Underline => st.underline = !st.underline,
                    Mark::Strike => st.strike = !st.strike,
                    Mark::Color(n) => st.color = n,
                    _ => {}
                }
                u.pending = Some(st);
            }
            cx.notify();
            return;
        }
        self.word_remember();
        let Some(u) = self.word_ui_mut() else { return };
        match mark {
            Mark::Color(_) | Mark::Link(_) => u.rich.set(sel, &mark, true),
            _ => u.rich.toggle(sel, &mark),
        }
        let decos = decorations(&u.rich, u.ink, &t);
        input.update(cx, |i, cx| i.set_decorations(decos, cx));
        u.changed = true;
        self.word_edited(cx);
    }

    pub fn word_kind(&mut self, kind: Kind, _window: &mut Window, cx: &mut Context<Self>) {
        if self.word_ui().is_none_or(|u| u.at.is_none()) {
            self.word_close_menu(cx);
            return;
        }
        self.word_remember();
        if let Some(u) = self.word_ui_mut() {
            u.kind = kind;
            u.changed = true;
            u.menu = None;
        }
        self.word_commit(cx);
        self.word_edited(cx);
    }

    pub fn word_align(&mut self, align: Align, _window: &mut Window, cx: &mut Context<Self>) {
        if self.word_ui().is_none_or(|u| u.at.is_none()) {
            return;
        }
        self.word_remember();
        if let Some(u) = self.word_ui_mut() {
            u.align = align;
            u.changed = true;
        }
        self.word_commit(cx);
        self.word_edited(cx);
    }

    /// Enter: the paragraph cut at the caret (an empty list item leaves the list).
    fn word_enter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(input) = self.word_ui().and_then(|u| u.input.clone()) else {
            return;
        };
        let cur = input.read(cx).cursor();
        let Some(u) = self.word_ui() else { return };
        let (Some(path), kind, align, rich) = (u.at.clone(), u.kind, u.align, u.rich.clone())
        else {
            return;
        };
        if rich.is_empty() && matches!(kind, Kind::Bullet(_) | Kind::Number(_)) {
            self.word_kind(Kind::Normal, window, cx);
            return;
        }
        self.word_remember();
        let len = rich.len();
        let (left, right) = (rich.slice(0..cur.min(len)), rich.slice(cur.min(len)..len));
        let next = match kind {
            Kind::Title | Kind::Heading(_) if right.is_empty() => Kind::Normal,
            k => k,
        };
        let Some(w) = self.word_doc() else { return };
        let Some(Block::Para(x)) = w.doc.block(&path).cloned() else {
            return;
        };
        let a = w.doc.write_para(&x, &runs_of(&left), kind, align, true);
        let b = w.doc.write_para(&x, &runs_of(&right), next, align, false);
        let i = *path.last().unwrap_or(&0);
        if let Some(list) = w.doc.list_mut(&path) {
            list[i] = Block::Para(a);
            list.insert(i + 1, Block::Para(b));
        }
        if let Some(u) = self.word_ui_mut() {
            u.changed = false;
            u.at = None;
        }
        let mut np = path;
        if let Some(l) = np.last_mut() {
            *l += 1;
        }
        self.word_edited(cx);
        self.word_edit_at(np, Some(0), window, cx);
    }

    /// Backspace at the start: a list item or heading becomes text, text joins the paragraph
    /// before.
    fn word_backspace(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(input) = self.word_ui().and_then(|u| u.input.clone()) else {
            return false;
        };
        let r = input.read(cx).selected_range();
        if r.start != 0 || r.end != 0 {
            return false;
        }
        let Some(u) = self.word_ui() else {
            return false;
        };
        let (Some(path), kind, rich) = (u.at.clone(), u.kind, u.rich.clone()) else {
            return false;
        };
        if kind != Kind::Normal {
            self.word_kind(Kind::Normal, window, cx);
            return true;
        }
        let i = *path.last().unwrap_or(&0);
        if i == 0 {
            return true;
        }
        let mut prev = path.clone();
        if let Some(l) = prev.last_mut() {
            *l -= 1;
        }
        let Some(w) = self.word_doc() else {
            return false;
        };
        let Some(Block::Para(px_)) = w.doc.block(&prev).cloned() else {
            return true;
        };
        self.word_remember();
        let Some(w) = self.word_doc() else {
            return false;
        };
        let pp = w.doc.para(&px_);
        let mut joined = rich_of(&pp);
        let at = joined.len();
        joined.append(&rich);
        let new = w
            .doc
            .write_para(&px_, &runs_of(&joined), pp.kind, pp.align, true);
        if let Some(list) = w.doc.list_mut(&path) {
            list[i - 1] = Block::Para(new);
            list.remove(i);
        }
        if let Some(u) = self.word_ui_mut() {
            u.changed = false;
            u.at = None;
        }
        self.word_edited(cx);
        self.word_edit_at(prev, Some(at), window, cx);
        true
    }

    /// Up / Down on the first / last line: the paragraph before / after.
    fn word_arrow(&mut self, down: bool, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(input) = self.word_ui().and_then(|u| u.input.clone()) else {
            return false;
        };
        let edge = {
            let st = input.read(cx);
            let text = st.value().to_string();
            let cur = st.cursor().min(text.len());
            if down {
                !text[cur..].contains('\n')
            } else {
                !text[..cur].contains('\n')
            }
        };
        if !edge {
            return false;
        }
        let Some(path) = self.word_ui().and_then(|u| u.at.clone()) else {
            return false;
        };
        let Some(paths) = self.word_doc().map(|w| w.doc.paths()) else {
            return false;
        };
        let Some(i) = paths.iter().position(|p| *p == path) else {
            return false;
        };
        let to = if down {
            paths.get(i + 1)
        } else {
            i.checked_sub(1).and_then(|j| paths.get(j))
        };
        if let Some(to) = to.cloned() {
            self.word_edit_at(to, if down { Some(0) } else { None }, window, cx);
        }
        true
    }

    pub fn word_undo(&mut self, redo: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.word_commit(cx);
        let Some((w, u)) = self.word_both() else {
            return;
        };
        let Some(doc) = (if redo { u.redo.pop() } else { u.undo.pop() }) else {
            return;
        };
        let now = std::mem::replace(&mut w.doc, doc);
        if redo {
            u.undo.push(now);
        } else {
            u.redo.push(now);
        }
        let at = u.at.take();
        u.input = None;
        u.subs.clear();
        // Pictures added back by a redo.
        for p in w.doc.paths() {
            if let Some(Block::Para(x)) = w.doc.block(&p) {
                for (rid, _, _) in w.doc.para(x).images {
                    if !w.images.contains_key(&rid)
                        && let Some(img) = picture(&w.doc, &rid)
                    {
                        w.images.insert(rid, img);
                    }
                }
            }
        }
        let still = at.filter(|p| matches!(w.doc.block(p), Some(Block::Para(_))));
        self.word_edited(cx);
        if let Some(p) = still {
            self.word_edit_at(p, None, window, cx);
        }
    }

    /// Where something new goes: after the paragraph typed in (or at the end).
    fn word_after(&mut self) -> Path {
        let at = self.word_ui().and_then(|u| u.at.clone());
        match at {
            Some(mut p) => {
                if let Some(l) = p.last_mut() {
                    *l += 1;
                }
                p
            }
            None => vec![self.word_doc().map_or(0, |w| w.doc.blocks.len())],
        }
    }

    fn word_insert(&mut self, blocks: Vec<Block>, cx: &mut Context<Self>) {
        self.word_commit(cx);
        self.word_remember();
        let at = self.word_after();
        let Some(w) = self.word_doc() else { return };
        let i = *at.last().unwrap_or(&0);
        if let Some(list) = w.doc.list_mut(&at) {
            let i = i.min(list.len());
            let last = i == list.len();
            for (n, b) in blocks.into_iter().enumerate() {
                list.insert(i + n, b);
            }
            // A table never ends the body or a cell: an empty paragraph after it.
            if last && matches!(list.last(), Some(Block::Table(_))) {
                list.push(Block::Para("<w:p/>".into()));
            }
        }
        if let Some(u) = self.word_ui_mut() {
            u.changed = false;
        }
        self.word_leave(cx);
        self.word_edited(cx);
    }

    pub fn word_insert_table(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        let Some(t) = self.word_doc().map(|w| w.doc.new_table(3, 3)) else {
            return;
        };
        self.word_insert(vec![Block::Table(t)], cx);
    }

    /// A picture chosen on this computer, put after the paragraph typed in.
    pub fn word_pick_image(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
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
            this.update(cx, |this, cx| this.word_insert_image(bytes, &ext, cx))
                .ok();
        })
        .detach();
    }

    /// A picture's bytes put after the paragraph typed in, as wide as it is (the text at most).
    pub fn word_insert_image(&mut self, bytes: Vec<u8>, ext: &str, cx: &mut Context<Self>) {
        let size = image::ImageReader::new(std::io::Cursor::new(&bytes))
            .with_guessed_format()
            .ok()
            .and_then(|r| r.into_dimensions().ok());
        let Some((w, h)) = size else {
            if let Some(s) = self.session() {
                s.toast = Some(tr("This picture cannot be read").into());
            }
            cx.notify();
            return;
        };
        let Some(wd) = self.word_doc() else { return };
        let [pw, _, ml, mr, ..] = wd.doc.page();
        let room = pw - ml - mr;
        let (mut iw, mut ih) = (w as f32 * 0.75, h as f32 * 0.75);
        if iw > room {
            ih *= room / iw;
            iw = room;
        }
        let x = wd.doc.image_para(bytes, ext, iw, ih);
        if let Some((rid, _, _)) = wd.doc.para(&x).images.first().cloned()
            && let Some(img) = picture(&wd.doc, &rid)
        {
            wd.images.insert(rid, img);
        }
        self.word_insert(vec![Block::Para(x)], cx);
    }

    pub fn word_table(
        &mut self,
        table: Path,
        row: usize,
        col: usize,
        op: TableOp,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.word_leave(cx);
        self.word_remember();
        let Some(w) = self.word_doc() else { return };
        if op == TableOp::Drop {
            let i = *table.last().unwrap_or(&0);
            if let Some(list) = w.doc.list_mut(&table) {
                list.remove(i);
                if list.is_empty() {
                    list.push(Block::Para("<w:p/>".into()));
                }
            }
        } else if let Some(Block::Table(t)) = w.doc.block_mut(&table) {
            match op {
                TableOp::RowBelow => t.add_row(row),
                TableOp::ColRight => t.add_column(col),
                TableOp::RowDrop => t.remove_row(row),
                TableOp::ColDrop => t.remove_column(col),
                TableOp::Drop => {}
            }
        }
        if let Some(u) = self.word_ui_mut() {
            u.menu = None;
        }
        self.word_edited(cx);
    }

    pub fn word_open_link(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self
            .word_ui()
            .is_some_and(|u| u.menu == Some(WordMenu::Link))
        {
            self.word_close_menu(cx);
            return;
        }
        let Some(input) = self.word_ui().and_then(|u| u.input.clone()) else {
            return;
        };
        let sel = input.read(cx).selected_range();
        if sel.is_empty() {
            return;
        }
        let box_ = cx.new(|cx| InputState::new(window, cx).placeholder("https://"));
        box_.update(cx, |i, cx| i.focus(window, cx));
        let sub = cx.subscribe_in(
            &box_,
            window,
            move |this, b, ev: &InputEvent, window, cx| {
                if let InputEvent::PressEnter { .. } = ev {
                    let url = b.read(cx).value().trim().to_owned();
                    let url = if url.is_empty() || url.contains("://") || url.starts_with("mailto:")
                    {
                        url
                    } else {
                        format!("https://{url}")
                    };
                    if let Some(i) = this.word_ui().and_then(|u| u.input.clone()) {
                        i.update(cx, |i, cx| {
                            i.set_selected_range(sel.clone(), cx);
                            i.focus(window, cx);
                        });
                    }
                    let mark = Mark::Link((!url.is_empty()).then_some(url));
                    this.word_mark(mark, window, cx);
                    if let Some(u) = this.word_ui_mut() {
                        u.menu = None;
                        u.link = None;
                    }
                    cx.notify();
                }
            },
        );
        if let Some(u) = self.word_ui_mut() {
            u.menu = Some(WordMenu::Link);
            u.link = Some(box_);
            u.subs.push(sub);
        }
        cx.notify();
    }

    /// The document written into its file (only when it changed).
    pub fn save_word(&mut self, cx: &mut Context<Self>) {
        self.word_commit(cx);
        let Some(s) = self.session() else { return };
        let Some(v) = s.library.files.viewer.as_mut() else {
            return;
        };
        if v.word.saved == Saved::Saved {
            return;
        }
        let file = v.file;
        let Content::Word(w) = &v.content else { return };
        let bytes = match w.doc.write() {
            Ok(b) => b,
            Err(e) => {
                s.toast = Some(crate::trf!("Not saved: {}", e).into());
                cx.notify();
                return;
            }
        };
        v.word.saved = Saved::Saving;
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
        if let Some(u) = self.word_ui_mut() {
            u.saved = Saved::Saved;
        }
        cx.notify();
    }
}
