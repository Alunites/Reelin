//! Mockup 75d: a picture for every file that can have one, drawn by Cleis from the file's start
//! (code and text, Markdown and HTML rendered, a table's first rows, a Word document's first
//! paragraphs, a slide's shapes, a sound's wave), read once away from the interface.

use super::lib_files::{file_of, open_sealed, sealed_of};
use crate::app::{CleisApp, Session};
use crate::theme::*;
use crate::ui::{W_MEDIUM, W_STRONG};
use cleis_core::PageId;
use cleis_core::code::Rendering;
use cleis_core::library::FileType;
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, AppContext, Context, div, px};
use std::sync::Arc;

/// The largest file read for a picture.
const GLANCE_MAX: u64 = 24 * 1024 * 1024;

/// What a file's picture shows.
pub enum Glance {
    /// Its first lines, as they are.
    Lines(Vec<String>),
    /// Markdown or HTML, rendered.
    Rendered(Rendering, String),
    /// A table's first rows.
    Rows(Vec<Vec<String>>),
    /// A Word document's first paragraphs: their kind (0 text, 1 title, 2 heading, 3 item).
    Doc(Vec<(u8, String)>),
    /// A slide: its size (points) and shapes (place, fill, text, text size).
    Slide((f32, f32), Vec<SlideShape>),
    /// A sound's loudness, left to right.
    Wave(Vec<f32>),
}

pub struct SlideShape {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub fill: Option<u32>,
    pub text: String,
    pub size: f32,
}

/// Pictures read, by (file, its hash): `None` while read or when there is none.
pub type Glances = std::collections::HashMap<(PageId, String), Option<Arc<Glance>>>;

/// Whether a kind of file has a picture drawn by Cleis.
pub fn has_glance(ext: &str) -> bool {
    match FileType::of(ext) {
        FileType::Text | FileType::Html | FileType::Sheet | FileType::Audio => true,
        FileType::Word => ext.eq_ignore_ascii_case("docx"),
        FileType::Slides => ext.eq_ignore_ascii_case("pptx"),
        _ => false,
    }
}

fn read(ext: &str, bytes: Vec<u8>) -> Option<Glance> {
    let ty = FileType::of(ext);
    match ty {
        FileType::Sheet => {
            let rows: Vec<Vec<String>> = if matches!(ext, "csv" | "tsv") {
                let text = String::from_utf8_lossy(&bytes);
                let sep = if ext == "tsv" { '\t' } else { ',' };
                text.lines()
                    .take(14)
                    .map(|l| {
                        l.split(sep)
                            .take(8)
                            .map(|c| c.trim_matches('"').to_owned())
                            .collect()
                    })
                    .collect()
            } else {
                use calamine::Reader;
                let mut wb =
                    calamine::open_workbook_auto_from_rs(std::io::Cursor::new(bytes)).ok()?;
                let name = wb.sheet_names().first()?.clone();
                let range = wb.worksheet_range(&name).ok()?;
                range
                    .rows()
                    .take(14)
                    .map(|r| r.iter().take(8).map(|c| c.to_string()).collect())
                    .collect()
            };
            (!rows.is_empty()).then_some(Glance::Rows(rows))
        }
        FileType::Word => {
            use cleis_core::office::docx::{Block, Docx, Kind};
            let d = Docx::read(&bytes).ok()?;
            let mut out = vec![];
            for b in &d.blocks {
                if let Block::Para(x) = b {
                    let p = d.para(x);
                    let text = p.text();
                    if text.trim().is_empty() {
                        continue;
                    }
                    let k = match p.kind {
                        Kind::Title => 1,
                        Kind::Heading(_) => 2,
                        Kind::Bullet(_) | Kind::Number(_) => 3,
                        Kind::Normal => 0,
                    };
                    out.push((k, text));
                    if out.len() >= 16 {
                        break;
                    }
                }
            }
            Some(Glance::Doc(out))
        }
        FileType::Slides => {
            let deck = cleis_core::office::pptx::Deck::read(&bytes).ok()?;
            let shapes = deck
                .shapes(0)
                .into_iter()
                .map(|s| SlideShape {
                    x: s.x,
                    y: s.y,
                    w: s.w,
                    h: s.h,
                    fill: s.fill,
                    size: s.paras.first().map_or(18., |p| p.size),
                    text: s.text(),
                })
                .collect();
            Some(Glance::Slide(deck.size, shapes))
        }
        FileType::Audio => {
            let b: cleis_media::Bytes = Arc::new(bytes);
            cleis_media::peaks(&b, ext, 96).ok().map(Glance::Wave)
        }
        _ => {
            if !cleis_core::code::looks_text(&bytes) {
                return None;
            }
            let text = String::from_utf8_lossy(&bytes[..bytes.len().min(256 * 1024)]).into_owned();
            match cleis_core::code::rendering(ext) {
                Some(r @ (Rendering::Markdown | Rendering::Html)) => {
                    let body = if r == Rendering::Html {
                        cleis_core::code::html_for_preview(&text).0
                    } else {
                        text
                    };
                    Some(Glance::Rendered(r, body))
                }
                _ => Some(Glance::Lines(
                    text.lines()
                        .take(60)
                        .map(|l| l.replace('\t', "    "))
                        .collect(),
                )),
            }
        }
    }
}

/// A file's picture, read the first time it is asked for (`None` meanwhile).
pub fn glance(s: &Session, file: PageId, cx: &mut Context<CleisApp>) -> Option<Arc<Glance>> {
    let (_, info, _) = file_of(s, file)?;
    if info.size > GLANCE_MAX || !has_glance(&info.ext) {
        return None;
    }
    let key = (file, info.hash.clone());
    if let Some(g) = s.library.files.glances.borrow().get(&key) {
        return g.clone();
    }
    s.library
        .files
        .glances
        .borrow_mut()
        .insert(key.clone(), None);
    let sealed = sealed_of(s, file).ok()?;
    let ext = info.ext.to_ascii_lowercase();
    let task = cx.background_spawn(async move {
        let bytes = open_sealed(sealed).ok()?;
        read(&ext, bytes).map(Arc::new)
    });
    cx.spawn(async move |this, cx| {
        let g = task.await;
        this.update(cx, |this, cx| {
            if let Some(s) = this.session() {
                s.library.files.glances.borrow_mut().insert(key, g);
            }
            cx.notify();
        })
        .ok();
    })
    .detach();
    None
}

fn colour(rgb: u32) -> gpui_kit::Hsla {
    gpui_kit::rgb(rgb).into()
}

/// The picture drawn in a box of `w` × `h` (a card's face, a thumbnail, a preview).
pub fn face(id: &str, g: &Glance, w: f32, h: f32, t: &Tokens) -> AnyElement {
    // Small boxes draw the page as if it were wider, then shrink it: the look of the file.
    let k = (w / 420.).clamp(0.16, 1.);
    let paper = |d: gpui_kit::Div| d.size_full().overflow_hidden().bg(t.bg);
    match g {
        Glance::Lines(lines) => {
            let mut col = div()
                .p(px(10. * k.max(0.4)))
                .flex()
                .flex_col()
                .font_family(FONT_MONO)
                .text_size(px((12.5 * k).max(3.)))
                .line_height(px((18. * k).max(4.)))
                .text_color(t.text_muted);
            for l in lines
                .iter()
                .take(((h / (18. * k).max(4.)) as usize).max(1) + 1)
            {
                col = col.child(div().whitespace_nowrap().child(if l.is_empty() {
                    " ".into()
                } else {
                    l.clone()
                }));
            }
            paper(div()).child(col).into_any_element()
        }
        Glance::Rendered(r, text) => {
            if w < 120. {
                // Too small to render: its first words as lines.
                let plain = if *r == Rendering::Html {
                    strip_tags(text)
                } else {
                    text.clone()
                };
                let lines: Vec<String> = plain
                    .lines()
                    .map(str::trim)
                    .filter(|l| !l.is_empty())
                    .take(8)
                    .map(str::to_owned)
                    .collect();
                return face(id, &Glance::Lines(lines), w, h, t);
            }
            paper(div())
                .child(super::code_view::preview(id, *r, text, k.max(0.45), t))
                .into_any_element()
        }
        Glance::Rows(rows) => {
            let fs = (12.5 * k).max(3.5);
            let mut grid = div().flex().flex_col().text_size(px(fs)).text_color(t.text);
            for (i, r) in rows.iter().enumerate() {
                let mut line = div()
                    .flex()
                    .h(px((24. * k).max(5.)))
                    .border_b_1()
                    .border_color(t.line)
                    .when(i == 0, |d| d.bg(t.surface_raised).font_weight(W_MEDIUM));
                for c in r {
                    line = line.child(
                        div()
                            .w(px((110. * k).max(14.)))
                            .flex_none()
                            .px(px(6. * k))
                            .border_r_1()
                            .border_color(t.line)
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .child(c.clone()),
                    );
                }
                grid = grid.child(line);
            }
            paper(div()).child(grid).into_any_element()
        }
        Glance::Doc(paras) => {
            let mut col = div()
                .px(px((36. * k).max(4.)))
                .py(px((30. * k).max(4.)))
                .flex()
                .flex_col()
                .gap(px((6. * k).max(1.)))
                .text_color(gpui_kit::hsla(0., 0., 0.15, 1.));
            for (kind, text) in paras {
                let (size, weight) = match kind {
                    1 => (24., W_STRONG),
                    2 => (17., W_STRONG),
                    _ => (12., gpui_kit::FontWeight(420.)),
                };
                col = col.child(
                    div()
                        .text_size(px((size * k).max(2.5)))
                        .line_height(px((size * 1.4 * k).max(3.)))
                        .font_weight(weight)
                        .when(*kind == 3, |d| d.pl(px(12. * k)))
                        .child(if *kind == 3 {
                            format!("• {text}")
                        } else {
                            text.clone()
                        }),
                );
            }
            div()
                .size_full()
                .overflow_hidden()
                .bg(gpui_kit::hsla(0., 0., 0.98, 1.))
                .child(col)
                .into_any_element()
        }
        Glance::Slide((sw, sh), shapes) => {
            let scale = (w / sw.max(1.)).min(h / sh.max(1.));
            let mut slide = div()
                .relative()
                .w(px(sw * scale))
                .h(px(sh * scale))
                .bg(gpui_kit::white())
                .overflow_hidden();
            for s in shapes {
                slide = slide.child(
                    div()
                        .absolute()
                        .left(px(s.x * scale))
                        .top(px(s.y * scale))
                        .w(px(s.w * scale))
                        .h(px(s.h * scale))
                        .when_some(s.fill, |d, f| d.bg(colour(f)))
                        .overflow_hidden()
                        .text_size(px((s.size * scale).max(2.)))
                        .line_height(px((s.size * 1.25 * scale).max(2.5)))
                        .text_color(gpui_kit::hsla(0., 0., 0.12, 1.))
                        .child(s.text.clone()),
                );
            }
            div()
                .size_full()
                .bg(t.surface_raised)
                .flex()
                .items_center()
                .justify_center()
                .child(slide)
                .into_any_element()
        }
        Glance::Wave(peaks) => {
            let mut bars = div()
                .size_full()
                .px(px(8.))
                .flex()
                .items_center()
                .gap(px(1.));
            let n = ((w - 16.) / 3.).max(8.) as usize;
            for i in 0..n {
                let v = peaks
                    .get(i * peaks.len() / n.max(1))
                    .copied()
                    .unwrap_or(0.)
                    .clamp(0.04, 1.);
                bars = bars.child(
                    div()
                        .flex_1()
                        .h(px((h - 12.) * v))
                        .rounded_full()
                        .bg(t.accent_text.opacity(0.8)),
                );
            }
            paper(div()).child(bars).into_any_element()
        }
    }
}

/// An HTML page's words, without its tags, styles and scripts (a picture too small to render).
fn strip_tags(html: &str) -> String {
    let lower = html.to_ascii_lowercase();
    let mut text = String::new();
    let mut inside = false;
    let mut i = 0;
    while i < html.len() {
        // A style or a script is skipped whole.
        let mut jumped = None;
        for (open, close) in [("<style", "</style>"), ("<script", "</script>")] {
            if lower[i..].starts_with(open) {
                jumped = Some(
                    lower[i..]
                        .find(close)
                        .map_or(html.len(), |e| i + e + close.len()),
                );
                break;
            }
        }
        if let Some(j) = jumped {
            i = j;
            continue;
        }
        let c = html[i..].chars().next().unwrap_or(' ');
        match c {
            '<' => inside = true,
            '>' => {
                inside = false;
                text.push('\n');
            }
            c if !inside => text.push(c),
            _ => {}
        }
        i += c.len_utf8();
    }
    text
}
