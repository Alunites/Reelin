//! A page of the Library as a PDF (D-168): A4, the page's text in Geist (the charter typeface),
//! embedded as a TrueType CID font so every character the font has prints and can be searched
//! and copied (a ToUnicode map); headings, lists, tasks, quotes, callouts, code, dividers and
//! simple tables laid out, long lines wrapped, pages numbered. Written directly (PDF 1.7), the
//! fonts compressed with Deflate.

use cleis_core::library::{Block, BlockKind};
use reelin_docs::*;

pub use reelin_docs::{Attachment, Sheet};

fn plain(b: &Block) -> String {
    cleis_core::inline::parse(&b.text).text
}

/// The PDF of a page: its title, then its blocks. `label` names what a block points at (a
/// table, a page, a file), shown as a line.
pub fn page_pdf(title: &str, blocks: &[Block], label: &dyn Fn(&Block) -> Vec<String>) -> Vec<u8> {
    let mut l = Layout {
        fonts: [Font::new(REGULAR), Font::new(BOLD), Font::new(MONO)],
        pages: vec![],
        y: PAGE_H - MARGIN,
        images: vec![],
    };
    let width = PAGE_W - 2. * MARGIN;
    l.para(Face::Bold, 24., 0., MARGIN, width, title);
    l.y -= 10.;
    blocks_into(&mut l, blocks, 0, label);
    write_pdf(l)
}

fn blocks_into(
    l: &mut Layout,
    blocks: &[Block],
    depth: usize,
    label: &dyn Fn(&Block) -> Vec<String>,
) {
    let left = MARGIN + depth as f32 * 18.;
    let width = PAGE_W - MARGIN - left;
    let mut n = 0;
    for b in blocks {
        n = if b.kind == BlockKind::Number {
            n + 1
        } else {
            0
        };
        let text = plain(b);
        match b.kind {
            BlockKind::H1 | BlockKind::H2 | BlockKind::H3 => {
                let size = match b.kind {
                    BlockKind::H1 => 18.,
                    BlockKind::H2 => 15.,
                    _ => 13.,
                };
                l.y -= size * 0.6;
                l.room(size * 3.);
                l.para(Face::Bold, size, 0., left, width, &text);
                l.y -= 2.;
            }
            BlockKind::Bullet | BlockKind::Number | BlockKind::Toggle => {
                let mark = match b.kind {
                    BlockKind::Bullet => "•".to_owned(),
                    BlockKind::Toggle => "›".to_owned(),
                    _ => format!("{n}."),
                };
                l.room(16.);
                let top = l.y;
                let used = l.para(Face::Regular, 11., 0., left + 22., width - 22., &text);
                // The mark on the first line, its right edge before the text (10. and 11. too).
                let page_y = if used > 0. {
                    top - 11. * 1.45 + 3.3
                } else {
                    top
                };
                let mw = l.font(Face::Regular).width(&mark, 11.);
                l.page().push(Op::Text {
                    face: Face::Regular,
                    size: 11.,
                    grey: 0.35,
                    x: left + 18. - mw,
                    y: page_y,
                    text: mark,
                    rgb: None,
                });
            }
            BlockKind::Task => {
                l.room(16.);
                let top = l.y;
                let grey = if b.checked { 0.55 } else { 0. };
                l.para(Face::Regular, 11., grey, left + 18., width - 18., &text);
                let y = top - 11. * 1.45 + 2.;
                l.page().push(Op::Rect {
                    x: left + 1.,
                    y,
                    w: 9.,
                    h: 9.,
                    grey: 0.35,
                    fill: false,
                });
                if b.checked {
                    l.page().push(Op::Line {
                        x1: left + 3.,
                        y1: y + 4.5,
                        x2: left + 5.,
                        y2: y + 2.,
                        grey: 0.1,
                    });
                    l.page().push(Op::Line {
                        x1: left + 5.,
                        y1: y + 2.,
                        x2: left + 9.,
                        y2: y + 8.,
                        grey: 0.1,
                    });
                }
            }
            BlockKind::Quote | BlockKind::Callout => {
                l.y -= 4.;
                let top = l.y;
                let pad = if b.kind == BlockKind::Callout {
                    10.
                } else {
                    12.
                };
                let used = l.para(
                    Face::Regular,
                    11.,
                    0.25,
                    left + pad,
                    width - pad * 1.5,
                    &text,
                );
                let page = l.page();
                // Drawn behind / beside the lines (a page break leaves them plain).
                if used > 0. && top - used >= BOTTOM - 1. {
                    if b.kind == BlockKind::Callout {
                        page.insert(
                            page.len()
                                .saturating_sub((used / (11. * 1.45)).round() as usize),
                            Op::Rect {
                                x: left,
                                y: top - used - 6.,
                                w: width,
                                h: used + 10.,
                                grey: 0.94,
                                fill: true,
                            },
                        );
                    } else {
                        page.push(Op::Rect {
                            x: left,
                            y: top - used - 2.,
                            w: 2.,
                            h: used + 2.,
                            grey: 0.6,
                            fill: true,
                        });
                    }
                }
                l.y -= 8.;
            }
            BlockKind::Code => {
                l.y -= 4.;
                let top = l.y;
                let before = l.page().len();
                let used = l.para(Face::Mono, 9.5, 0.1, left + 8., width - 16., &b.text);
                if used > 0. && top - used >= BOTTOM - 1. {
                    l.page().insert(
                        before,
                        Op::Rect {
                            x: left,
                            y: top - used - 6.,
                            w: width,
                            h: used + 10.,
                            grey: 0.95,
                            fill: true,
                        },
                    );
                }
                l.y -= 10.;
            }
            BlockKind::Divider => {
                l.room(14.);
                l.y -= 8.;
                let y = l.y;
                l.page().push(Op::Line {
                    x1: left,
                    y1: y,
                    x2: left + width,
                    y2: y,
                    grey: 0.8,
                });
                l.y -= 6.;
            }
            BlockKind::Grid => grid(l, b, left, width),
            BlockKind::Tabs => {
                for tab in &b.tabs {
                    l.y -= 6.;
                    l.para(Face::Bold, 12., 0.2, left, width, &tab.title);
                    blocks_into(l, &tab.children, depth, label);
                }
            }
            // D-171: columns one after the other (a page is narrow); a synced copy arrives
            // with its original's blocks (`with_synced`).
            BlockKind::Columns => {
                for col in &b.tabs {
                    blocks_into(l, &col.children, depth, label);
                }
            }
            BlockKind::Equation => formula(l, &b.text, left, width),
            BlockKind::Bookmark => {
                let title = if b.text.is_empty() {
                    b.target.clone().unwrap_or_default()
                } else {
                    b.text.clone()
                };
                l.y -= 2.;
                l.para(Face::Bold, 11., 0., left, width, &title);
                if let Some(d) = b.view.as_deref().filter(|d| !d.is_empty()) {
                    l.para(Face::Regular, 10., 0.35, left, width, d);
                }
                if let Some(u) = &b.target {
                    l.para(Face::Regular, 9., 0.5, left, width, u);
                }
                l.y -= 6.;
            }
            BlockKind::Text => {
                if text.trim().is_empty() {
                    l.y -= 8.;
                } else {
                    l.para(Face::Regular, 11., 0., left, width, &text);
                    l.y -= 3.;
                }
            }
            // A link, a table, the tasks, the pages, a file, the comments, the contents: what
            // the app says of them (D-183), a line each; a title in bold.
            _ => {
                let lines = label(b);
                for line in &lines {
                    let (face, text) = match line.strip_prefix("**") {
                        Some(r) => (Face::Bold, r.replacen("**", "", 1)),
                        None => (Face::Regular, line.clone()),
                    };
                    let indent = (line.len() - line.trim_start().len()) as f32 * 3.;
                    l.para(
                        face,
                        11.,
                        0.2,
                        left + indent,
                        width - indent,
                        text.trim_start(),
                    );
                    l.y -= 2.;
                }
                if !lines.is_empty() {
                    l.y -= 4.;
                }
            }
        }
        if !b.children.is_empty() && b.kind != BlockKind::Grid {
            blocks_into(l, &b.children, depth + 1, label);
        }
    }
}

/// A formula, typeset as RaTeX draws it (outlines, not text), centred; its LaTeX when it is not
/// understood.
fn formula(l: &mut Layout, latex: &str, left: f32, width: f32) {
    let Some((w, h, shapes)) = crate::math::shapes(latex) else {
        if !latex.trim().is_empty() {
            l.para(Face::Mono, 9.5, 0.3, left, width, latex);
        }
        return;
    };
    // Pixels at `math::EM` per em, to the page's 11 pt text: a formula a little larger.
    let k = 13.5 / crate::math::EM as f32;
    let k = if w * k > width { width / w } else { k };
    let (pw, ph) = (w * k, h * k);
    l.room(ph + 8.);
    l.y -= 4.;
    let (x0, top) = (left + (width - pw) / 2., l.y);
    let at = |x: f32, y: f32| (x0 + x * k, top - y * k);
    for s in shapes {
        match s {
            crate::math::Shape::Rect { x, y, w, h } => {
                let (px_, py) = at(x, y + h);
                l.page().push(Op::Rect {
                    x: px_,
                    y: py,
                    w: w * k,
                    h: h * k,
                    grey: 0.,
                    fill: true,
                });
            }
            crate::math::Shape::Path { cmds, fill } => {
                use std::fmt::Write;
                let mut ops = String::new();
                let mut cur = (0., 0.);
                for (c, v) in cmds {
                    match (c, v.as_slice()) {
                        ('M', [x, y]) => {
                            let (a, b) = at(*x, *y);
                            let _ = write!(ops, "{a:.2} {b:.2} m ");
                            cur = (*x, *y);
                        }
                        ('L', [x, y]) => {
                            let (a, b) = at(*x, *y);
                            let _ = write!(ops, "{a:.2} {b:.2} l ");
                            cur = (*x, *y);
                        }
                        // A quadratic curve as the cubic PDF draws.
                        ('Q', [x1, y1, x, y]) => {
                            let c1 = (
                                cur.0 + 2. / 3. * (x1 - cur.0),
                                cur.1 + 2. / 3. * (y1 - cur.1),
                            );
                            let c2 = (x + 2. / 3. * (x1 - x), y + 2. / 3. * (y1 - y));
                            let (a1, b1) = at(c1.0, c1.1);
                            let (a2, b2) = at(c2.0, c2.1);
                            let (a, b) = at(*x, *y);
                            let _ = write!(ops, "{a1:.2} {b1:.2} {a2:.2} {b2:.2} {a:.2} {b:.2} c ");
                            cur = (*x, *y);
                        }
                        ('C', [x1, y1, x2, y2, x, y]) => {
                            let (a1, b1) = at(*x1, *y1);
                            let (a2, b2) = at(*x2, *y2);
                            let (a, b) = at(*x, *y);
                            let _ = write!(ops, "{a1:.2} {b1:.2} {a2:.2} {b2:.2} {a:.2} {b:.2} c ");
                            cur = (*x, *y);
                        }
                        ('Z' | 'z', _) => ops.push_str("h "),
                        _ => {}
                    }
                }
                if !ops.is_empty() {
                    l.page().push(Op::Path { ops, fill });
                }
            }
        }
    }
    l.y = top - ph - 8.;
}

/// A simple table: equal columns, each cell wrapped, lines between the rows; the first row in
/// bold when it is a header.
fn grid(l: &mut Layout, b: &Block, left: f32, width: f32) {
    let cols = b
        .children
        .iter()
        .map(|r| r.children.len())
        .max()
        .unwrap_or(0);
    if cols == 0 {
        return;
    }
    let cw = width / cols as f32;
    l.y -= 4.;
    for (i, row) in b.children.iter().enumerate() {
        let face = if i == 0 && b.checked {
            Face::Bold
        } else {
            Face::Regular
        };
        let cells: Vec<Vec<String>> = row
            .children
            .iter()
            .map(|c| l.wrap(face, 10., &plain(c), cw - 10.))
            .collect();
        let lines = cells.iter().map(Vec::len).max().unwrap_or(1).max(1);
        let h = lines as f32 * 10. * 1.4 + 8.;
        l.room(h);
        let top = l.y;
        for (c, cl) in cells.into_iter().enumerate() {
            for (k, line) in cl.into_iter().enumerate() {
                let y = top - 4. - (k + 1) as f32 * 14. + 3.;
                l.page().push(Op::Text {
                    face,
                    size: 10.,
                    grey: 0.,
                    x: left + c as f32 * cw + 5.,
                    y,
                    text: line,
                    rgb: None,
                });
            }
        }
        l.y -= h;
        let y = l.y;
        l.page().push(Op::Line {
            x1: left,
            y1: y,
            x2: left + width,
            y2: y,
            grey: 0.82,
        });
    }
    l.y -= 8.;
}

/// UTF-16 big-endian hexadecimal of a character, for the ToUnicode map.
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_as_pdf() {
        let mut blocks = vec![
            Block::new(BlockKind::H1, "Shoot day — Lyon"),
            Block::new(
                BlockKind::Text,
                &"Éclairage, son et régie : une très longue phrase qui doit passer à la ligne. "
                    .repeat(6),
            ),
            Block::new(BlockKind::Bullet, "Camera kit"),
            Block::new(BlockKind::Task, "Book the van"),
            Block::new(BlockKind::Code, "let x = 1;"),
            Block::new(BlockKind::Equation, r"\frac{a}{b} = \sqrt{x^2 + 1}"),
        ];
        blocks[3].checked = true;
        for i in 0..80 {
            blocks.push(Block::new(BlockKind::Number, &format!("Step {i}")));
        }
        let pdf = page_pdf("Plan", &blocks, &|_| vec![]);
        if let Ok(out) = std::env::var("CLEIS_PDF_OUT") {
            std::fs::write(out, &pdf).unwrap();
        }
        let text = String::from_utf8_lossy(&pdf);
        assert!(text.starts_with("%PDF-1.7"));
        assert!(text.contains("/Count 3") || text.contains("/Count 2"));
        assert!(text.contains("/Identity-H") && text.contains("beginbfchar"));
        assert!(text.trim_end().ends_with("%%EOF"));
        // The formula drawn as outlines (D-171): curves and filled shapes on the first page.
        let mut found = false;
        let mut at = 0;
        while let Some(i) = pdf[at..].windows(6).position(|w| w == b"stream") {
            let start = at + i + 7;
            let Some(end) = pdf[start..].windows(9).position(|w| w == b"endstream") else {
                break;
            };
            let mut out = String::new();
            use std::io::Read;
            if flate2::read::ZlibDecoder::new(&pdf[start..start + end])
                .read_to_string(&mut out)
                .is_ok()
                && out.contains(" c ")
                && out.contains("h  f")
            {
                found = true;
                break;
            }
            at = start + end + 9;
        }
        assert!(found, "the formula's outlines");
        // The cross-reference offsets point at their objects (bytes: the streams are binary).
        let xref = pdf.windows(5).rposition(|w| w == b"xref\n").unwrap();
        let table = String::from_utf8_lossy(&pdf[xref..]).into_owned();
        for (n, line) in table.lines().skip(3).take(5).enumerate() {
            let off: usize = line[..10].parse().unwrap();
            assert!(pdf[off..].starts_with(format!("{} 0 obj", n + 1).as_bytes()));
        }
    }
}
