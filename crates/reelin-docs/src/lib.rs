//! Documents de Reelin (décision D-57, étape 11) : le générateur de PDF (A4, Geist embarquée,
//! texte cherchable, PDF/A-3 avec pièce jointe pour Factur-X) et la mise en page des devis et
//! factures (`facture`). Sans interface ni stockage ; repris de `page_pdf` et `bill_pdf` du socle
//! (Cleis, D-168 et D-245 de Cleis).

pub mod facture;

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::Write as _;

pub const PAGE_W: f32 = 595.28;
pub const PAGE_H: f32 = 841.89;
pub const MARGIN: f32 = 56.;
pub const BOTTOM: f32 = 64.;

pub const REGULAR: &[u8] = include_bytes!("../assets/fonts/Geist-Regular.ttf");
pub const BOLD: &[u8] = include_bytes!("../assets/fonts/Geist-SemiBold.ttf");
pub const MONO: &[u8] = include_bytes!("../assets/fonts/GeistMono-Regular.ttf");

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Face {
    Regular,
    Bold,
    Mono,
}

/// Ce qu'une police doit savoir écrire pour servir à un devis.
const LETTRES: &str =
    "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789 .,:;()/%+-'€éèêàâçùûîôÉÈÀÇ·";

/// A font, the glyphs used and the characters they stand for.
pub struct Font<'a> {
    pub data: &'a [u8],
    pub face: ttf_parser::Face<'a>,
    pub used: BTreeMap<u16, char>,
}

/// Une police de marque, telle que l'écran la retrouve : sa famille, sa graisse, et la ligne de
/// base d'un texte dans une boîte de 1,2 fois sa taille.
#[derive(Clone, Debug, PartialEq)]
pub struct Trait {
    pub famille: String,
    pub poids: u16,
    pub base: f32,
}

impl<'a> Font<'a> {
    pub fn new(data: &'static [u8]) -> Font<'static> {
        Font {
            data,
            face: ttf_parser::Face::parse(data, 0).expect("embedded font"),
            used: BTreeMap::new(),
        }
    }
    /// La police d'une marque ; `None` : illisible, licence qui interdit de l'intégrer, ou
    /// lettres d'un document français absentes (le document garde alors Geist).
    pub fn de_marque(data: &'a [u8]) -> Option<Self> {
        let face = ttf_parser::Face::parse(data, 0).ok()?;
        if matches!(
            face.permissions(),
            Some(ttf_parser::Permissions::Restricted)
        ) {
            return None;
        }
        let f = Self {
            data,
            face,
            used: BTreeMap::new(),
        };
        LETTRES.chars().all(|c| f.glyph(c).is_some()).then_some(f)
    }
    /// Contours en CFF (OpenType) et non en TrueType.
    fn cff(&self) -> bool {
        self.face.tables().glyf.is_none()
    }
    fn nom(&self, id: u16) -> Option<String> {
        self.face
            .names()
            .into_iter()
            .filter(|n| n.name_id == id)
            .find_map(|n| n.to_string())
    }
    fn nom_pdf(&self) -> String {
        let n: String = self
            .nom(ttf_parser::name_id::POST_SCRIPT_NAME)
            .unwrap_or_default()
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
            .collect();
        if n.is_empty() { "Marque".into() } else { n }
    }
    fn trait_ecran(&self) -> Option<Trait> {
        let famille = self
            .nom(ttf_parser::name_id::TYPOGRAPHIC_FAMILY)
            .or_else(|| self.nom(ttf_parser::name_id::FAMILY))?;
        let haut = f32::from(self.face.ascender()) * self.per_unit();
        let bas = f32::from(self.face.descender()).abs() * self.per_unit();
        Some(Trait {
            famille,
            poids: self.face.weight().to_number(),
            base: (1.2 - haut - bas) / 2. + haut,
        })
    }
    pub fn per_unit(&self) -> f32 {
        1. / f32::from(self.face.units_per_em())
    }
    pub fn glyph(&self, c: char) -> Option<u16> {
        self.face.glyph_index(c).map(|g| g.0).filter(|g| *g != 0)
    }
    pub fn advance(&self, g: u16) -> f32 {
        f32::from(
            self.face
                .glyph_hor_advance(ttf_parser::GlyphId(g))
                .unwrap_or(0),
        ) * self.per_unit()
    }
    pub fn width(&self, text: &str, size: f32) -> f32 {
        text.chars()
            .filter_map(|c| self.glyph(c))
            .map(|g| self.advance(g))
            .sum::<f32>()
            * size
    }
}

/// A picture of the document (a brand's logo, 19/12/2026): the file as given, PNG or JPEG, and
/// its size in pixels, read from its header. Decoded only when the PDF is written.
#[derive(Clone, Debug)]
pub struct Picture {
    pub data: std::sync::Arc<[u8]>,
    pub jpeg: bool,
    pub width: u32,
    pub height: u32,
}

impl Picture {
    /// A PNG or a JPEG, by its header; `None` for anything else (SVG, GIF…).
    pub fn read(data: std::sync::Arc<[u8]>) -> Option<Picture> {
        let d = &data[..];
        if d.len() > 24 && d.starts_with(b"\x89PNG\r\n\x1a\n") && &d[12..16] == b"IHDR" {
            let width = u32::from_be_bytes(d[16..20].try_into().ok()?);
            let height = u32::from_be_bytes(d[20..24].try_into().ok()?);
            return (width > 0 && height > 0).then_some(Picture {
                data,
                jpeg: false,
                width,
                height,
            });
        }
        if d.starts_with(&[0xFF, 0xD8]) {
            // The frame's header (SOF0 to SOF15, not DHT, JPG or DAC) gives the size.
            let mut i = 2;
            while i + 9 < d.len() {
                if d[i] != 0xFF {
                    return None;
                }
                let m = d[i + 1];
                let len = usize::from(u16::from_be_bytes([d[i + 2], d[i + 3]]));
                if (0xC0..=0xCF).contains(&m) && !matches!(m, 0xC4 | 0xC8 | 0xCC) {
                    let height = u32::from(u16::from_be_bytes([d[i + 5], d[i + 6]]));
                    let width = u32::from(u16::from_be_bytes([d[i + 7], d[i + 8]]));
                    let comps = d[i + 9];
                    return (width > 0 && height > 0 && matches!(comps, 1 | 3)).then_some(
                        Picture {
                            data,
                            jpeg: true,
                            width,
                            height,
                        },
                    );
                }
                i += 2 + len;
            }
        }
        None
    }

    /// For the PDF: color space, data, filter and the alpha channel if any.
    fn for_pdf(&self) -> Option<ForPdf> {
        if self.jpeg {
            // Gray or RGB, as the JPEG says (its frame header, read again).
            let gray = {
                let d = &self.data[..];
                let mut i = 2;
                let mut g = false;
                while i + 9 < d.len() {
                    let m = d[i + 1];
                    let len = usize::from(u16::from_be_bytes([d[i + 2], d[i + 3]]));
                    if (0xC0..=0xCF).contains(&m) && !matches!(m, 0xC4 | 0xC8 | 0xCC) {
                        g = d[i + 9] == 1;
                        break;
                    }
                    i += 2 + len;
                }
                g
            };
            let cs = if gray { "/DeviceGray" } else { "/DeviceRGB" };
            return Some((cs, self.data.to_vec(), "/DCTDecode", None));
        }
        let mut dec = png::Decoder::new(std::io::Cursor::new(&self.data[..]));
        dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
        let mut r = dec.read_info().ok()?;
        let mut buf = vec![0; r.output_buffer_size()];
        let info = r.next_frame(&mut buf).ok()?;
        buf.truncate(info.buffer_size());
        let (rgb, alpha) = match info.color_type {
            png::ColorType::Rgba => {
                let mut rgb = Vec::with_capacity(buf.len() / 4 * 3);
                let mut a = Vec::with_capacity(buf.len() / 4);
                for p in buf.as_chunks::<4>().0 {
                    rgb.extend_from_slice(&p[..3]);
                    a.push(p[3]);
                }
                (rgb, Some(a))
            }
            png::ColorType::GrayscaleAlpha => {
                let mut rgb = Vec::with_capacity(buf.len() / 2 * 3);
                let mut a = Vec::with_capacity(buf.len() / 2);
                for p in buf.as_chunks::<2>().0 {
                    rgb.extend_from_slice(&[p[0], p[0], p[0]]);
                    a.push(p[1]);
                }
                (rgb, Some(a))
            }
            png::ColorType::Grayscale => (buf.iter().flat_map(|g| [*g, *g, *g]).collect(), None),
            _ => (buf, None),
        };
        // An alpha channel that is fully opaque is left out.
        let alpha = alpha.filter(|a| a.iter().any(|v| *v != 255));
        Some((
            "/DeviceRGB",
            deflate(&rgb),
            "/FlateDecode",
            alpha.map(|a| deflate(&a)),
        ))
    }
}

/// Reelin (19/12/2026) : la licence d'une police permet-elle de l'intégrer dans un PDF ? Son
/// champ `fsType` le dit (« Restricted » : non) ; la licence du fabricant prime sur lui. `None` :
/// ce n'est pas une police TrueType ou OpenType lisible.
pub fn police_integrable(data: &[u8]) -> Option<bool> {
    let face = ttf_parser::Face::parse(data, 0).ok()?;
    Some(!matches!(
        face.permissions(),
        Some(ttf_parser::Permissions::Restricted)
    ))
}

/// A picture as the PDF writes it: color space, data, filter, alpha channel.
type ForPdf = (&'static str, Vec<u8>, &'static str, Option<Vec<u8>>);

/// What a page draws, in its order.
pub enum Op {
    Text {
        face: Face,
        size: f32,
        grey: f32,
        x: f32,
        y: f32,
        text: String,
        /// A colour (the brand's) in place of the grey.
        rgb: Option<[f32; 3]>,
    },
    /// A colored rectangle (the brand's rule under the head, 19/12/2026).
    Fill {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        rgb: [f32; 3],
    },
    /// The picture `index` of the layout, in the box (x, y bottom-left, w, h) in points.
    Image {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        index: usize,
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

pub struct Layout<'a> {
    pub fonts: [Font<'a>; 3],
    pub pages: Vec<Vec<Op>>,
    pub y: f32,
    /// The pictures the pages draw (`Op::Image`).
    pub images: Vec<Picture>,
}

impl<'a> Layout<'a> {
    pub fn font(&self, f: Face) -> &Font<'a> {
        &self.fonts[f as usize]
    }
    pub fn page(&mut self) -> &mut Vec<Op> {
        if self.pages.is_empty() {
            self.pages.push(vec![]);
        }
        self.pages.last_mut().expect("a page")
    }
    /// Room for `h` points, else a new page.
    pub fn room(&mut self, h: f32) {
        if self.y - h < BOTTOM {
            self.pages.push(vec![]);
            self.y = PAGE_H - MARGIN;
        }
    }
    /// The lines of `text` within `width` (words kept whole unless one is wider than a line).
    pub fn wrap(&self, face: Face, size: f32, text: &str, width: f32) -> Vec<String> {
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
    pub fn para(
        &mut self,
        face: Face,
        size: f32,
        grey: f32,
        x: f32,
        width: f32,
        text: &str,
    ) -> f32 {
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
                rgb: None,
            });
        }
        used
    }
}

/// Text of a block without its marks (bold, links… are kept as plain text).
pub fn utf16_hex(c: char) -> String {
    let mut buf = [0u16; 2];
    c.encode_utf16(&mut buf)
        .iter()
        .map(|u| format!("{u:04X}"))
        .collect()
}

pub fn deflate(data: &[u8]) -> Vec<u8> {
    let mut e = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    let _ = e.write_all(data);
    e.finish().unwrap_or_default()
}

/// The objects written in order; their offsets kept for the cross-reference table.
pub struct Writer {
    pub out: Vec<u8>,
    pub offsets: Vec<usize>,
}

impl Writer {
    pub fn obj(&mut self, n: usize, body: &str) {
        self.offsets[n] = self.out.len();
        let _ = write!(self.out, "{n} 0 obj\n{body}\nendobj\n");
    }
    pub fn stream(&mut self, n: usize, dict: &str, data: &[u8]) {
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
pub const SRGB: &[u8] = include_bytes!("../assets/icc/sRGB-v2-magic.icc");

/// A document laid out by hand (D-245: quotes and invoices): text and lines at given places,
/// Geist embedded, A4.
pub struct Sheet<'a> {
    pub l: Layout<'a>,
}

impl Default for Sheet<'_> {
    fn default() -> Self {
        Self::new()
    }
}

impl<'a> Sheet<'a> {
    pub const W: f32 = PAGE_W;
    pub const H: f32 = PAGE_H;
    pub fn new() -> Self {
        Self {
            l: Layout {
                fonts: [Font::new(REGULAR), Font::new(BOLD), Font::new(MONO)],
                pages: vec![vec![]],
                y: PAGE_H - MARGIN,
                images: vec![],
            },
        }
    }
    /// Les polices de la marque : le texte, puis les titres et les totaux.
    pub fn polices(&mut self, texte: Option<&'a [u8]>, titres: Option<&'a [u8]>) {
        for (i, p) in [texte, titres].into_iter().enumerate() {
            if let Some(f) = p.and_then(Font::de_marque) {
                self.l.fonts[i] = f;
            }
        }
    }
    /// Celles de la marque, pour l'écran ; `None` : Geist.
    pub fn traits(&self) -> [Option<Trait>; 2] {
        let de = |i: usize, geist: &'static [u8]| {
            let f = &self.l.fonts[i];
            (!std::ptr::eq(f.data, geist))
                .then(|| f.trait_ecran())
                .flatten()
        };
        [de(0, REGULAR), de(1, BOLD)]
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
            rgb: None,
        });
    }
    /// [`Self::text`] in a colour (the brand's).
    #[allow(clippy::too_many_arguments)]
    pub fn text_rgb(&mut self, bold: bool, size: f32, rgb: [f32; 3], x: f32, top: f32, text: &str) {
        self.l.page().push(Op::Text {
            face: if bold { Face::Bold } else { Face::Regular },
            size,
            grey: 0.,
            x,
            y: PAGE_H - top,
            text: text.to_owned(),
            rgb: Some(rgb),
        });
    }
    /// A coloured band, `top` points under the page's top.
    pub fn fill_rgb(&mut self, x: f32, top: f32, w: f32, h: f32, rgb: [f32; 3]) {
        self.l.page().push(Op::Fill {
            x,
            y: PAGE_H - top - h,
            w,
            h,
            rgb,
        });
    }
    /// A picture in the box whose top-left corner is `top` points under the page's top.
    pub fn image(&mut self, p: &Picture, x: f32, top: f32, w: f32, h: f32) {
        let index = self.l.images.len();
        self.l.images.push(p.clone());
        self.l.page().push(Op::Image {
            x,
            y: PAGE_H - top - h,
            w,
            h,
            index,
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

pub fn write_pdf(l: Layout) -> Vec<u8> {
    write_pdf_with(l, None)
}

pub fn write_pdf_with(mut l: Layout, attach: Option<Attachment>) -> Vec<u8> {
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
            rgb: None,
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
                    rgb,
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
                    let ink = match rgb {
                        Some([r, g, b]) => format!("{r:.3} {g:.3} {b:.3} rg"),
                        None => format!("{grey:.2} g"),
                    };
                    let _ = writeln!(
                        c,
                        "BT {ink} /F{} {size:.2} Tf {x:.2} {y:.2} Td <{hex}> Tj ET",
                        *face as usize + 1
                    );
                }
                Op::Fill {
                    x,
                    y,
                    w,
                    h,
                    rgb: [r, g, b],
                } => {
                    let _ = writeln!(
                        c,
                        "{r:.3} {g:.3} {b:.3} rg {x:.2} {y:.2} {w:.2} {h:.2} re f"
                    );
                }
                Op::Image { x, y, w, h, index } => {
                    let _ = writeln!(c, "q {w:.2} 0 0 {h:.2} {x:.2} {y:.2} cm /Im{index} Do Q");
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
    // The pictures, after the attachment: each one an object, and one more for its alpha channel.
    let pictures: Vec<_> = l.images.iter().map(Picture::for_pdf).collect();
    let mut image_objs = vec![];
    let mut next = first_page + 2 * total + extra;
    for p in &pictures {
        let n = next;
        next += 1 + usize::from(p.as_ref().is_some_and(|x| x.3.is_some()));
        image_objs.push(n);
    }
    let count = next;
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
        let name = f.nom_pdf();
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
                "<< /Type /Font /Subtype /{} /BaseFont /{name} /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> /FontDescriptor {} 0 R{} /DW 500 /W [{widths}] >>",
                if f.cff() { "CIDFontType0" } else { "CIDFontType2" },
                base + 2,
                if f.cff() { "" } else { " /CIDToGIDMap /Identity" },
            ),
        );
        w.obj(
            base + 2,
            &format!(
                "<< /Type /FontDescriptor /FontName /{name} /Flags 32 /FontBBox [{:.0} {:.0} {:.0} {:.0}] /ItalicAngle 0 /Ascent {:.0} /Descent {:.0} /CapHeight {:.0} /StemV 80 /FontFile{} {} 0 R >>",
                f32::from(bb.x_min) * k,
                f32::from(bb.y_min) * k,
                f32::from(bb.x_max) * k,
                f32::from(bb.y_max) * k,
                f32::from(f.face.ascender()) * k,
                f32::from(f.face.descender()) * k,
                f32::from(f.face.capital_height().unwrap_or(f.face.ascender())) * k,
                if f.cff() { 3 } else { 2 },
                base + 3
            ),
        );
        let packed = deflate(f.data);
        w.stream(
            base + 3,
            &if f.cff() {
                "/Filter /FlateDecode /Subtype /OpenType".to_owned()
            } else {
                format!("/Filter /FlateDecode /Length1 {}", f.data.len())
            },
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
    let xobjects = if image_objs.is_empty() {
        String::new()
    } else {
        let list: Vec<String> = image_objs
            .iter()
            .enumerate()
            .filter(|(i, _)| pictures[*i].is_some())
            .map(|(i, n)| format!("/Im{i} {n} 0 R"))
            .collect();
        format!(" /XObject << {} >>", list.join(" "))
    };
    for (i, c) in contents.iter().enumerate() {
        let n = first_page + 2 * i;
        w.obj(
            n,
            &format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {PAGE_W:.2} {PAGE_H:.2}] /Resources << /Font << /F1 3 0 R /F2 8 0 R /F3 13 0 R >>{xobjects} >> /Contents {} 0 R >>",
                n + 1
            ),
        );
        w.stream(n + 1, "/Filter /FlateDecode", c);
    }
    for ((pic, made), n) in l.images.iter().zip(&pictures).zip(&image_objs) {
        let Some((cs, data, filter, alpha)) = made else {
            // Unreadable: an empty object keeps the numbering.
            w.obj(*n, "null");
            continue;
        };
        let smask = match alpha {
            Some(a) => {
                w.stream(
                    n + 1,
                    &format!(
                        "/Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace /DeviceGray /BitsPerComponent 8 /Filter /FlateDecode",
                        pic.width, pic.height
                    ),
                    a,
                );
                format!(" /SMask {} 0 R", n + 1)
            }
            None => String::new(),
        };
        w.stream(
            *n,
            &format!(
                "/Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace {cs} /BitsPerComponent 8 /Filter {filter}{smask}",
                pic.width, pic.height
            ),
            data,
        );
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
pub fn pdf_string(s: &str) -> String {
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

    fn feuille(texte: Option<&[u8]>, titres: Option<&[u8]>) -> ([bool; 2], Vec<u8>) {
        let mut d = Sheet::new();
        d.polices(texte, titres);
        d.text(
            false,
            12.,
            0.1,
            60.,
            80.,
            "Réalisation d'un film, 1 200,00 €",
        );
        d.text(true, 16., 0.1, 60., 120., "Déplacement à Lyon");
        (d.traits().map(|t| t.is_some()), d.finish(None))
    }

    /// La police d'une marque entre dans le PDF ; un fichier illisible laisse Geist.
    #[test]
    fn les_polices_d_une_marque_entrent_dans_le_pdf() {
        let contient = |pdf: &[u8], nom: &str| pdf.windows(nom.len()).any(|w| w == nom.as_bytes());
        let (marque, pdf) = feuille(Some(MONO), Some(b"pas une police"));
        assert_eq!(marque, [true, false]);
        assert!(contient(&pdf, "/BaseFont /GeistMono-Regular"));
        assert!(contient(&pdf, "/BaseFont /Geist-SemiBold"));
        assert!(!contient(&pdf, "/BaseFont /Geist-Regular"));
        assert_eq!(feuille(None, None).0, [false, false]);
        // Essai à l'œil : REELIN_POLICES=texte.ttf,titres.otf,sortie.pdf
        if let Ok(v) = std::env::var("REELIN_POLICES") {
            let v: Vec<&str> = v.split(',').collect();
            let (a, b) = (std::fs::read(v[0]).unwrap(), std::fs::read(v[1]).unwrap());
            let (marque, pdf) = feuille(Some(&a), Some(&b));
            assert_eq!(marque, [true, true]);
            std::fs::write(v[2], pdf).unwrap();
        }
    }
}
