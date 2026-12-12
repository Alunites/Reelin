//! A page of the Library as a PDF (D-168): A4, the page's text in Geist (the charter typeface),
//! embedded as a TrueType CID font so every character the font has prints and can be searched
//! and copied (a ToUnicode map); headings, lists, tasks, quotes, callouts, code, dividers and
//! simple tables laid out, long lines wrapped, pages numbered. Written directly (PDF 1.7), the
//! fonts compressed with Deflate.

use cleis_core::library::{Block, BlockKind};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::Write as _;

const PAGE_W: f32 = 595.28;
const PAGE_H: f32 = 841.89;
const MARGIN: f32 = 56.;
const BOTTOM: f32 = 64.;

const REGULAR: &[u8] = include_bytes!("../assets/fonts/Geist-Regular.ttf");
const BOLD: &[u8] = include_bytes!("../assets/fonts/Geist-SemiBold.ttf");
const MONO: &[u8] = include_bytes!("../assets/fonts/GeistMono-Regular.ttf");

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Face {
    Regular,
    Bold,
    Mono,
}

/// A font, the glyphs used and the characters they stand for.
struct Font {
    data: &'static [u8],
    face: ttf_parser::Face<'static>,
    used: BTreeMap<u16, char>,
}

impl Font {
    fn new(data: &'static [u8]) -> Self {
        Self {
            data,
            face: ttf_parser::Face::parse(data, 0).expect("embedded font"),
            used: BTreeMap::new(),
        }
    }
    fn per_unit(&self) -> f32 {
        1. / f32::from(self.face.units_per_em())
    }
    fn glyph(&self, c: char) -> Option<u16> {
        self.face.glyph_index(c).map(|g| g.0).filter(|g| *g != 0)
    }
    fn advance(&self, g: u16) -> f32 {
        f32::from(
            self.face
                .glyph_hor_advance(ttf_parser::GlyphId(g))
                .unwrap_or(0),
        ) * self.per_unit()
    }
    fn width(&self, text: &str, size: f32) -> f32 {
        text.chars()
            .filter_map(|c| self.glyph(c))
            .map(|g| self.advance(g))
            .sum::<f32>()
            * size
    }
}

/// What a page draws, in its order.
enum Op {
    Text {
        face: Face,
        size: f32,
        grey: f32,
        x: f32,
        y: f32,
        text: String,
    },
    Rect {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        grey: f32,
        fill: bool,
    },
    Line {
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
        grey: f32,
    },
    /// A formula's outline (D-171), already in page coordinates: `m`, `l`, `c`, `h`.
    Path { ops: String, fill: bool },
}

struct Layout {
    fonts: [Font; 3],
    pages: Vec<Vec<Op>>,
    y: f32,
}

impl Layout {
    fn font(&self, f: Face) -> &Font {
        &self.fonts[f as usize]
    }
    fn page(&mut self) -> &mut Vec<Op> {
        if self.pages.is_empty() {
            self.pages.push(vec![]);
        }
        self.pages.last_mut().expect("a page")
    }
    /// Room for `h` points, else a new page.
    fn room(&mut self, h: f32) {
        if self.y - h < BOTTOM {
            self.pages.push(vec![]);
            self.y = PAGE_H - MARGIN;
        }
    }
    /// The lines of `text` within `width` (words kept whole unless one is wider than a line).
    fn wrap(&self, face: Face, size: f32, text: &str, width: f32) -> Vec<String> {
        let f = self.font(face);
        let mut out = vec![];
        for para in text.split('\n') {
            let mut line = String::new();
            for word in para.split(' ') {
                let candidate = if line.is_empty() {
                    word.to_owned()
                } else {
                    format!("{line} {word}")
                };
                if f.width(&candidate, size) <= width || line.is_empty() {
                    line = candidate;
                } else {
                    out.push(std::mem::take(&mut line));
                    line = word.to_owned();
                }
                // A word wider than the line: cut where it no longer fits.
                while f.width(&line, size) > width && line.chars().count() > 1 {
                    let mut cut = String::new();
                    for c in line.chars() {
                        if f.width(&format!("{cut}{c}"), size) > width && !cut.is_empty() {
                            break;
                        }
                        cut.push(c);
                    }
                    let rest = line[cut.len()..].to_owned();
                    out.push(cut);
                    line = rest;
                }
            }
            out.push(line);
        }
        out
    }
    /// A paragraph: wrapped, each line placed; returns the height used.
    fn para(&mut self, face: Face, size: f32, grey: f32, x: f32, width: f32, text: &str) -> f32 {
        let lead = size * 1.45;
        let lines = self.wrap(face, size, text, width);
        let mut used = 0.;
        for l in lines {
            self.room(lead);
            self.y -= lead;
            used += lead;
            let y = self.y + size * 0.3;
            self.page().push(Op::Text {
                face,
                size,
                grey,
                x,
                y,
                text: l,
            });
        }
        used
    }
}

/// Text of a block without its marks (bold, links… are kept as plain text).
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
fn utf16_hex(c: char) -> String {
    let mut buf = [0u16; 2];
    c.encode_utf16(&mut buf)
        .iter()
        .map(|u| format!("{u:04X}"))
        .collect()
}

fn deflate(data: &[u8]) -> Vec<u8> {
    let mut e = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    let _ = e.write_all(data);
    e.finish().unwrap_or_default()
}

/// The objects written in order; their offsets kept for the cross-reference table.
struct Writer {
    out: Vec<u8>,
    offsets: Vec<usize>,
}

impl Writer {
    fn obj(&mut self, n: usize, body: &str) {
        self.offsets[n] = self.out.len();
        let _ = write!(self.out, "{n} 0 obj\n{body}\nendobj\n");
    }
    fn stream(&mut self, n: usize, dict: &str, data: &[u8]) {
        self.offsets[n] = self.out.len();
        let _ = write!(
            self.out,
            "{n} 0 obj\n<< {dict} /Length {} >>\nstream\n",
            data.len()
        );
        self.out.extend_from_slice(data);
        self.out.extend_from_slice(b"\nendstream\nendobj\n");
    }
}

/// A file carried by the PDF (PDF/A-3, Factur-X): its name, MIME type, bytes, and the XMP
/// metadata that declares it.
pub struct Attachment {
    pub name: String,
    pub mime: String,
    pub data: Vec<u8>,
    pub xmp: String,
}

/// sRGB (CC0, saucecontrol/Compact-ICC-Profiles, by way of krilla): the output intent PDF/A
/// asks for.
const SRGB: &[u8] = include_bytes!("../assets/icc/sRGB-v2-magic.icc");

/// A document laid out by hand (D-245: quotes and invoices): text and lines at given places,
/// Geist embedded, A4.
pub struct Sheet {
    l: Layout,
}

impl Default for Sheet {
    fn default() -> Self {
        Self::new()
    }
}

impl Sheet {
    pub const W: f32 = PAGE_W;
    pub const H: f32 = PAGE_H;
    pub fn new() -> Self {
        Self {
            l: Layout {
                fonts: [Font::new(REGULAR), Font::new(BOLD), Font::new(MONO)],
                pages: vec![vec![]],
                y: PAGE_H - MARGIN,
            },
        }
    }
    pub fn new_page(&mut self) {
        self.l.pages.push(vec![]);
    }
    pub fn width(&self, bold: bool, size: f32, text: &str) -> f32 {
        self.l
            .font(if bold { Face::Bold } else { Face::Regular })
            .width(text, size)
    }
    /// Text whose baseline is `top` points under the page's top.
    pub fn text(&mut self, bold: bool, size: f32, grey: f32, x: f32, top: f32, text: &str) {
        self.l.page().push(Op::Text {
            face: if bold { Face::Bold } else { Face::Regular },
            size,
            grey,
            x,
            y: PAGE_H - top,
            text: text.to_owned(),
        });
    }
    /// Text ending at `right`.
    pub fn text_right(
        &mut self,
        bold: bool,
        size: f32,
        grey: f32,
        right: f32,
        top: f32,
        text: &str,
    ) {
        let w = self.width(bold, size, text);
        self.text(bold, size, grey, right - w, top, text);
    }
    /// `text` cut into lines no wider than `width`.
    pub fn wrap(&self, bold: bool, size: f32, text: &str, width: f32) -> Vec<String> {
        self.l.wrap(
            if bold { Face::Bold } else { Face::Regular },
            size,
            text,
            width,
        )
    }
    pub fn line(&mut self, x1: f32, top1: f32, x2: f32, top2: f32, grey: f32) {
        self.l.page().push(Op::Line {
            x1,
            y1: PAGE_H - top1,
            x2,
            y2: PAGE_H - top2,
            grey,
        });
    }
    pub fn fill(&mut self, x: f32, top: f32, w: f32, h: f32, grey: f32) {
        self.l.page().push(Op::Rect {
            x,
            y: PAGE_H - top - h,
            w,
            h,
            grey,
            fill: true,
        });
    }
    pub fn pages(&self) -> usize {
        self.l.pages.len()
    }
    pub fn finish(self, attach: Option<Attachment>) -> Vec<u8> {
        write_pdf_with(self.l, attach)
    }
}

fn write_pdf(l: Layout) -> Vec<u8> {
    write_pdf_with(l, None)
}

fn write_pdf_with(mut l: Layout, attach: Option<Attachment>) -> Vec<u8> {
    if l.pages.is_empty() {
        l.pages.push(vec![]);
    }
    let total = l.pages.len();
    // Page numbers at the foot, centred.
    for (i, p) in l.pages.iter_mut().enumerate() {
        let text = format!("{} / {total}", i + 1);
        let w = l.fonts[0].width(&text, 8.5);
        p.push(Op::Text {
            face: Face::Regular,
            size: 8.5,
            grey: 0.55,
            x: (PAGE_W - w) / 2.,
            y: 32.,
            text,
        });
    }
    // The content of each page; the glyphs used noted per font.
    let mut contents = vec![];
    for p in &l.pages {
        let mut c = String::new();
        for op in p {
            match op {
                Op::Text {
                    face,
                    size,
                    grey,
                    x,
                    y,
                    text,
                } => {
                    let f = &mut l.fonts[*face as usize];
                    let mut hex = String::new();
                    for ch in text.chars() {
                        if let Some(g) = f.glyph(ch) {
                            f.used.entry(g).or_insert(ch);
                            let _ = write!(hex, "{g:04X}");
                        }
                    }
                    if hex.is_empty() {
                        continue;
                    }
                    let _ = writeln!(
                        c,
                        "BT {grey:.2} g /F{} {size:.2} Tf {x:.2} {y:.2} Td <{hex}> Tj ET",
                        *face as usize + 1
                    );
                }
                Op::Rect {
                    x,
                    y,
                    w,
                    h,
                    grey,
                    fill,
                } => {
                    if *fill {
                        let _ = writeln!(c, "{grey:.2} g {x:.2} {y:.2} {w:.2} {h:.2} re f");
                    } else {
                        let _ = writeln!(c, "{grey:.2} G 0.8 w {x:.2} {y:.2} {w:.2} {h:.2} re S");
                    }
                }
                Op::Line {
                    x1,
                    y1,
                    x2,
                    y2,
                    grey,
                } => {
                    let _ = writeln!(c, "{grey:.2} G 0.8 w {x1:.2} {y1:.2} m {x2:.2} {y2:.2} l S");
                }
                Op::Path { ops, fill } => {
                    let _ = writeln!(c, "0 g 0 G 0.6 w {ops} {}", if *fill { "f" } else { "S" });
                }
            }
        }
        contents.push(deflate(c.as_bytes()));
    }
    // Objects: 1 catalog, 2 pages, 3..=17 the three fonts (5 objects each), then pages; with a
    // file attached (PDF/A-3): its stream, its specification, the XMP, the output intent's ICC.
    let first_page = 3 + 5 * 3;
    let extra = if attach.is_some() { 4 } else { 0 };
    let count = first_page + 2 * total + extra;
    let mut w = Writer {
        out: b"%PDF-1.7\n%\xE2\xE3\xCF\xD3\n".to_vec(),
        offsets: vec![0; count],
    };
    match &attach {
        None => w.obj(1, "<< /Type /Catalog /Pages 2 0 R >>"),
        Some(a) => {
            let base = first_page + 2 * total;
            let (file, spec, meta, icc) = (base, base + 1, base + 2, base + 3);
            w.obj(
                1,
                &format!(
                    "<< /Type /Catalog /Pages 2 0 R /Metadata {meta} 0 R /AF [{spec} 0 R] /Names << /EmbeddedFiles << /Names [{} {spec} 0 R] >> >> /OutputIntents [<< /Type /OutputIntent /S /GTS_PDFA1 /OutputConditionIdentifier (sRGB) /Info (sRGB IEC61966-2.1) /DestOutputProfile {icc} 0 R >>] >>",
                    pdf_string(&a.name)
                ),
            );
            let packed = deflate(&a.data);
            w.stream(
                file,
                &format!(
                    "/Type /EmbeddedFile /Subtype /{} /Filter /FlateDecode /Params << /Size {} >>",
                    a.mime.replace('/', "#2F"),
                    a.data.len()
                ),
                &packed,
            );
            w.obj(
                spec,
                &format!(
                    "<< /Type /Filespec /F {0} /UF {0} /Desc (Factur-X) /AFRelationship /Data /EF << /F {file} 0 R /UF {file} 0 R >> >>",
                    pdf_string(&a.name)
                ),
            );
            w.stream(meta, "/Type /Metadata /Subtype /XML", a.xmp.as_bytes());
            w.stream(icc, "/N 3", SRGB);
        }
    }
    let kids: Vec<String> = (0..total)
        .map(|i| format!("{} 0 R", first_page + 2 * i))
        .collect();
    w.obj(
        2,
        &format!(
            "<< /Type /Pages /Kids [{}] /Count {total} >>",
            kids.join(" ")
        ),
    );
    for (i, f) in l.fonts.iter().enumerate() {
        let base = 3 + 5 * i;
        let name = ["Geist-Regular", "Geist-SemiBold", "GeistMono-Regular"][i];
        let upm = f32::from(f.face.units_per_em());
        let k = 1000. / upm;
        let bb = f.face.global_bounding_box();
        let mut widths = String::new();
        for g in f.used.keys() {
            let _ = write!(widths, "{g} [{:.0}] ", f.advance(*g) * 1000.);
        }
        w.obj(
            base,
            &format!(
                "<< /Type /Font /Subtype /Type0 /BaseFont /{name} /Encoding /Identity-H /DescendantFonts [{} 0 R] /ToUnicode {} 0 R >>",
                base + 1,
                base + 4
            ),
        );
        w.obj(
            base + 1,
            &format!(
                "<< /Type /Font /Subtype /CIDFontType2 /BaseFont /{name} /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> /FontDescriptor {} 0 R /CIDToGIDMap /Identity /DW 500 /W [{widths}] >>",
                base + 2
            ),
        );
        w.obj(
            base + 2,
            &format!(
                "<< /Type /FontDescriptor /FontName /{name} /Flags 32 /FontBBox [{:.0} {:.0} {:.0} {:.0}] /ItalicAngle 0 /Ascent {:.0} /Descent {:.0} /CapHeight {:.0} /StemV 80 /FontFile2 {} 0 R >>",
                f32::from(bb.x_min) * k,
                f32::from(bb.y_min) * k,
                f32::from(bb.x_max) * k,
                f32::from(bb.y_max) * k,
                f32::from(f.face.ascender()) * k,
                f32::from(f.face.descender()) * k,
                f32::from(f.face.capital_height().unwrap_or(f.face.ascender())) * k,
                base + 3
            ),
        );
        let packed = deflate(f.data);
        w.stream(
            base + 3,
            &format!("/Filter /FlateDecode /Length1 {}", f.data.len()),
            &packed,
        );
        let mut cmap = String::from(
            "/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n/CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def\n/CMapName /Adobe-Identity-UCS def\n/CMapType 2 def\n1 begincodespacerange\n<0000> <FFFF>\nendcodespacerange\n",
        );
        let used: Vec<_> = f.used.iter().collect();
        for chunk in used.chunks(100) {
            let _ = writeln!(cmap, "{} beginbfchar", chunk.len());
            for (g, c) in chunk {
                let _ = writeln!(cmap, "<{g:04X}> <{}>", utf16_hex(**c));
            }
            cmap.push_str("endbfchar\n");
        }
        cmap.push_str("endcmap\nCMapName currentdict /CMap defineresource pop\nend\nend\n");
        w.stream(base + 4, "", cmap.as_bytes());
    }
    for (i, c) in contents.iter().enumerate() {
        let n = first_page + 2 * i;
        w.obj(
            n,
            &format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {PAGE_W:.2} {PAGE_H:.2}] /Resources << /Font << /F1 3 0 R /F2 8 0 R /F3 13 0 R >> >> /Contents {} 0 R >>",
                n + 1
            ),
        );
        w.stream(n + 1, "/Filter /FlateDecode", c);
    }
    let xref = w.out.len();
    let _ = write!(w.out, "xref\n0 {count}\n0000000000 65535 f \n");
    for n in 1..count {
        let _ = writeln!(w.out, "{:010} 00000 n ", w.offsets[n]);
    }
    // PDF/A asks for the file's identifier.
    let id = {
        use sha2::Digest;
        let h = sha2::Sha256::digest(&w.out);
        h[..16]
            .iter()
            .map(|b| format!("{b:02X}"))
            .collect::<String>()
    };
    let _ = write!(
        w.out,
        "trailer\n<< /Size {count} /Root 1 0 R /ID [<{id}> <{id}>] >>\nstartxref\n{xref}\n%%EOF\n"
    );
    w.out
}

/// A PDF literal string (ASCII; others escaped as `?`).
fn pdf_string(s: &str) -> String {
    let mut o = String::from("(");
    for c in s.chars() {
        match c {
            '(' | ')' | '\\' => {
                o.push('\\');
                o.push(c);
            }
            c if c.is_ascii() && !c.is_ascii_control() => o.push(c),
            _ => o.push('?'),
        }
    }
    o.push(')');
    o
}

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
