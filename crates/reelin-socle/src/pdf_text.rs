//! The text of a PDF page and where each of its characters stands (mockup 64f): read by
//! hayro's interpreter through a device that keeps the glyphs instead of drawing them, then put
//! in reading order, in lines. The viewer selects, copies and finds with it.

use hayro::hayro_interpret::font::{Glyph, GlyphRun};
use hayro::hayro_interpret::hayro_cmap::BfString;
use hayro::hayro_interpret::kurbo::{Affine, BezPath, Rect};
use hayro::hayro_interpret::{
    BlendMode, ClipPath, Context, Device, DrawMode, DrawProps, Image, ImageDrawProps,
    InterpreterCache, InterpreterSettings, SoftMask, TransformExt, interpret_page,
};

/// A character of a page: its text and its box, in points from the page's top left.
#[derive(Clone, Debug, PartialEq)]
pub struct Char {
    pub text: String,
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
}

/// A page's text: its characters in reading order, `breaks[i]` what comes after character `i`
/// when copied (nothing, a space, a new line).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PageText {
    pub chars: Vec<Char>,
    pub after: Vec<&'static str>,
    /// The page's size in points.
    pub size: (f32, f32),
}

struct Collect {
    chars: Vec<Char>,
}

impl<'a> Device<'a> for Collect {
    fn draw_path(&mut self, _: &BezPath, _: DrawProps<'a>, _: &DrawMode) {}
    fn push_clip_path(&mut self, _: &ClipPath) {}
    fn push_transparency_group(&mut self, _: f32, _: Option<SoftMask<'a>>, _: BlendMode) {}
    fn draw_glyph_run(&mut self, run: &GlyphRun<'_, 'a>, props: DrawProps<'a>, _: &DrawMode) {
        for g in run.glyphs() {
            let text = match g.as_unicode() {
                Some(BfString::Char(c)) => c.to_string(),
                Some(BfString::String(s)) => s,
                None => continue,
            };
            let advance = match &**g {
                Glyph::Outline(o) => o.advance_width().unwrap_or(500.),
                Glyph::Type3(_) => 500.,
            };
            // Glyph space has 1000 units to the em: a box from the descent to the ascent.
            let m = props.transform * g.transform();
            let r = m.transform_rect_bbox(Rect::new(0., -200., f64::from(advance), 800.));
            self.chars.push(Char {
                text,
                x0: r.x0 as f32,
                y0: r.y0 as f32,
                x1: r.x1 as f32,
                y1: r.y1 as f32,
            });
        }
    }
    fn draw_image(&mut self, _: Image<'a, '_>, _: ImageDrawProps<'a>) {}
    fn pop_clip(&mut self) {}
    fn pop_transparency_group(&mut self) {}
}

/// Every page's text (at most `max` pages).
pub fn pdf_text(bytes: Vec<u8>, max: usize) -> Vec<PageText> {
    use hayro::hayro_syntax::Pdf;
    let Ok(pdf) = Pdf::new(bytes) else {
        return vec![];
    };
    let cache = InterpreterCache::new();
    let mut out = vec![];
    for page in pdf.pages().iter().take(max) {
        let (w, h) = page.render_dimensions();
        let transform: Affine = page.initial_transform(true).to_kurbo();
        let mut ctx = Context::new(
            transform,
            Rect::new(0., 0., f64::from(w), f64::from(h)),
            &cache,
            page.xref(),
            InterpreterSettings::default(),
        );
        let mut dev = Collect { chars: vec![] };
        interpret_page(page, &mut ctx, &mut dev);
        let mut t = order(dev.chars);
        t.size = (w, h);
        out.push(t);
    }
    out
}

/// Characters put in lines (top to bottom, then left to right), with the spaces and line
/// breaks a reader would copy.
pub fn order(mut chars: Vec<Char>) -> PageText {
    chars.retain(|c| c.x1 > c.x0 && c.y1 > c.y0 && !c.text.trim().is_empty() || c.text == " ");
    // Lines: characters whose vertical middles are within half a line of each other.
    let mut lines: Vec<Vec<Char>> = vec![];
    chars.sort_by(|a, b| (a.y0 + a.y1).total_cmp(&(b.y0 + b.y1)));
    for c in chars {
        let mid = (c.y0 + c.y1) / 2.;
        match lines.last_mut() {
            Some(l)
                if {
                    let f = &l[0];
                    (mid - (f.y0 + f.y1) / 2.).abs() < (f.y1 - f.y0) * 0.5
                } =>
            {
                l.push(c)
            }
            _ => lines.push(vec![c]),
        }
    }
    let mut out = PageText::default();
    for line in lines {
        let mut line = line;
        line.sort_by(|a, b| a.x0.total_cmp(&b.x0));
        line.dedup_by(|a, b| a.text == b.text && (a.x0 - b.x0).abs() < 0.5);
        let n = line.len();
        for (i, c) in line.iter().enumerate() {
            let after = if i + 1 == n {
                "\n"
            } else {
                let next = &line[i + 1];
                let em = (c.y1 - c.y0).max(1.);
                if c.text == " " || next.text == " " || next.x0 - c.x1 < em * 0.12 {
                    ""
                } else {
                    " "
                }
            };
            out.after.push(after);
        }
        out.chars.extend(line);
    }
    out
}

impl PageText {
    /// The text from character `a` to character `b` (both included), as copied.
    pub fn text(&self, a: usize, b: usize) -> String {
        let (a, b) = (a.min(b), a.max(b).min(self.chars.len().saturating_sub(1)));
        let mut s = String::new();
        for i in a..=b {
            let Some(c) = self.chars.get(i) else { break };
            s.push_str(&c.text);
            if i < b {
                s.push_str(self.after[i]);
            }
        }
        s
    }

    /// The whole page.
    pub fn all(&self) -> String {
        if self.chars.is_empty() {
            return String::new();
        }
        self.text(0, self.chars.len() - 1)
    }

    /// The character under `(x, y)` (points), or the nearest one on that line.
    pub fn at(&self, x: f32, y: f32) -> Option<usize> {
        let mut best: Option<(f32, usize)> = None;
        for (i, c) in self.chars.iter().enumerate() {
            let dy = if y < c.y0 {
                c.y0 - y
            } else if y > c.y1 {
                y - c.y1
            } else {
                0.
            };
            let dx = if x < c.x0 {
                c.x0 - x
            } else if x > c.x1 {
                x - c.x1
            } else {
                0.
            };
            let d = dy * 4. + dx;
            if best.is_none_or(|(b, _)| d < b) {
                best = Some((d, i));
            }
        }
        best.map(|(_, i)| i)
    }

    /// The word around character `i` (a double click).
    pub fn word(&self, i: usize) -> (usize, usize) {
        let joined = |k: usize| self.after.get(k).is_some_and(|a| a.is_empty());
        let letter = |k: usize| {
            self.chars
                .get(k)
                .is_some_and(|c| c.text.chars().all(char::is_alphanumeric))
        };
        if !letter(i) {
            return (i, i);
        }
        let mut a = i;
        while a > 0 && joined(a - 1) && letter(a - 1) {
            a -= 1;
        }
        let mut b = i;
        while joined(b) && letter(b + 1) {
            b += 1;
        }
        (a, b)
    }

    /// The line around character `i` (a triple click).
    pub fn line(&self, i: usize) -> (usize, usize) {
        let mut a = i;
        while a > 0 && self.after[a - 1] != "\n" {
            a -= 1;
        }
        let mut b = i;
        while b + 1 < self.chars.len() && self.after[b] != "\n" {
            b += 1;
        }
        (a, b)
    }

    /// Where `needle` is found (case ignored): the first and last character of each match.
    pub fn find(&self, needle: &str) -> Vec<(usize, usize)> {
        let needle = needle.trim().to_lowercase();
        if needle.is_empty() {
            return vec![];
        }
        // The page's text with, for each byte, the character it comes from.
        let mut text = String::new();
        let mut owner: Vec<usize> = vec![];
        for (i, c) in self.chars.iter().enumerate() {
            for _ in c.text.to_lowercase().bytes() {
                owner.push(i);
            }
            text.push_str(&c.text.to_lowercase());
            let after = self.after[i];
            text.push_str(if after == "\n" { " " } else { after });
            owner.extend(std::iter::repeat_n(i, after.len().min(1)));
        }
        text.match_indices(&needle)
            .filter_map(|(at, m)| Some((*owner.get(at)?, *owner.get(at + m.len() - 1)?)))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_text_of_a_page() {
        let pdf = crate::demo::sample_pdf(
            "Example Studio",
            &[(
                "Spring launch brief",
                &[
                    "Audience: returning customers first.",
                    "Budget: 18 000 EUR.",
                ],
            )],
        );
        let pages = pdf_text(pdf, 4);
        assert_eq!(pages.len(), 1);
        let all = pages[0].all();
        assert!(all.contains("Spring launch brief"), "{all:?}");
        assert!(
            all.contains("Audience: returning customers first."),
            "{all:?}"
        );
        assert!(all.contains("Budget: 18 000 EUR."), "{all:?}");
        let found = pages[0].find("returning customers");
        assert_eq!(found.len(), 1);
        let (a, b) = found[0];
        assert_eq!(pages[0].text(a, b), "returning customers");
        let w = pages[0].word(a + 2);
        assert_eq!(pages[0].text(w.0, w.1), "returning");
        let l = pages[0].line(a);
        assert_eq!(
            pages[0].text(l.0, l.1),
            "Audience: returning customers first."
        );
    }
}
