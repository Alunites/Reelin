//! Formulas of the Library (D-171): LaTeX typeset by RaTeX (KaTeX's rules and fonts, pure
//! Rust: `ratex-parser`, `ratex-layout`, `ratex-svg`; MIT, KaTeX fonts under the SIL Open Font
//! License, see THIRD_PARTY.md), drawn as an SVG whose glyphs are outlines, painted in the
//! theme's text colour.

use std::collections::HashMap;
use std::sync::Arc;

/// A formula ready to draw: the picture and its size in pixels.
#[derive(Clone)]
pub struct Formula {
    pub image: Arc<gpui_kit::Image>,
    pub width: f32,
    pub height: f32,
}

/// Pixels per em of a formula in a page (the text is 15 px; formulas read a little larger).
pub const EM: f64 = 19.0;

/// The SVG of `latex` in `colour` (`#rrggbb`): `None` when RaTeX does not understand it.
pub fn svg(latex: &str, colour: &str) -> Option<String> {
    let latex = latex.trim();
    if latex.is_empty() {
        return None;
    }
    let nodes = ratex_parser::parse(latex).ok()?;
    let options = ratex_layout::LayoutOptions::default();
    let lbox = ratex_layout::layout(&nodes, &options);
    let list = ratex_layout::to_display_list(&lbox);
    let svg = ratex_svg::render_to_svg(
        &list,
        &ratex_svg::SvgOptions {
            font_size: EM,
            padding: 2.0,
            stroke_width: 1.2,
            embed_glyphs: true,
            font_dir: String::new(),
        },
    );
    // RaTeX paints in black: the theme's text colour instead (any colour the LaTeX asked for,
    // `\color{…}`, is kept).
    let svg = svg
        .replacen("pt\" height=", "px\" height=", 1)
        .replacen("pt\">", "px\">", 1);
    Some(
        svg.replace("rgba(0,0,0,1)", colour)
            .replace("rgb(0,0,0)", colour)
            .replace("\"black\"", &format!("\"{colour}\"")),
    )
}

/// The size an SVG asks for (`width` / `height` of its root), in pixels.
fn size_of(svg: &str) -> Option<(f32, f32)> {
    let root = &svg[svg.find("<svg")?..];
    let root = &root[..root.find('>')?];
    let attr = |name: &str| -> Option<f32> {
        let at = root.find(&format!(" {name}=\""))? + name.len() + 3;
        let v = &root[at..];
        // RaTeX writes points; its user units are the pixels asked for (`font_size` per em).
        v[..v.find('"')?]
            .trim_end_matches("px")
            .trim_end_matches("pt")
            .parse()
            .ok()
    };
    Some((attr("width")?, attr("height")?))
}

/// The formula drawn, kept while the same text and colour are asked again.
pub fn formula(latex: &str, colour: &str) -> Option<Formula> {
    thread_local! {
        static CACHE: std::cell::RefCell<HashMap<(String, String), Option<Formula>>> =
            std::cell::RefCell::default();
    }
    CACHE.with(|c| {
        let mut c = c.borrow_mut();
        if c.len() > 256 {
            c.clear();
        }
        c.entry((latex.to_owned(), colour.to_owned()))
            .or_insert_with(|| {
                let svg = svg(latex, colour)?;
                let (width, height) = size_of(&svg)?;
                Some(Formula {
                    image: Arc::new(gpui_kit::Image::from_bytes(
                        gpui_kit::ImageFormat::Svg,
                        svg.into_bytes(),
                    )),
                    width,
                    height,
                })
            })
            .clone()
    })
}

/// `#rrggbb` of a colour of the theme.
pub fn hex(c: gpui_kit::Hsla) -> String {
    let r: gpui_kit::Rgba = c.into();
    format!(
        "#{:02x}{:02x}{:02x}",
        (r.r * 255.).round() as u8,
        (r.g * 255.).round() as u8,
        (r.b * 255.).round() as u8
    )
}

/// A piece of a formula in the SVG's units (pixels at [`EM`], y downward): for the PDF.
#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    /// Commands `M x y`, `L x y`, `Q x1 y1 x y`, `Z`, filled (glyphs) or stroked (rules).
    Path {
        cmds: Vec<(char, Vec<f32>)>,
        fill: bool,
    },
    Rect {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
    },
}

/// The formula as shapes, with its size: what RaTeX drew, read back from its SVG.
pub fn shapes(latex: &str) -> Option<(f32, f32, Vec<Shape>)> {
    let svg = svg(latex, "#000000")?;
    let (w, h) = size_of(&svg)?;
    let attr = |tag: &str, name: &str| -> Option<String> {
        let at = tag.find(&format!(" {name}=\""))? + name.len() + 3;
        let v = &tag[at..];
        Some(v[..v.find('"')?].to_owned())
    };
    let num = |tag: &str, name: &str| attr(tag, name).and_then(|v| v.parse::<f32>().ok());
    let mut out = vec![];
    for part in svg.split('<').skip(1) {
        let tag = &part[..part.find('>').unwrap_or(part.len())];
        if tag.starts_with("rect") {
            out.push(Shape::Rect {
                x: num(tag, "x")?,
                y: num(tag, "y")?,
                w: num(tag, "width")?,
                h: num(tag, "height")?,
            });
        } else if tag.starts_with("path") {
            let d = attr(tag, "d")?;
            let fill = attr(tag, "fill").is_none_or(|f| f != "none");
            let mut cmds: Vec<(char, Vec<f32>)> = vec![];
            for tok in d.split_whitespace() {
                match tok.chars().next() {
                    Some(c) if c.is_ascii_alphabetic() => {
                        cmds.push((c, vec![]));
                        let rest = &tok[1..];
                        if !rest.is_empty() {
                            cmds.last_mut()?.1.push(rest.parse().ok()?);
                        }
                    }
                    _ => {
                        for n in tok.split(',').filter(|n| !n.is_empty()) {
                            cmds.last_mut()?.1.push(n.parse().ok()?);
                        }
                    }
                }
            }
            out.push(Shape::Path { cmds, fill });
        }
    }
    Some((w, h, out))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typeset_in_the_colour_asked() {
        let s = svg(r"\frac{a}{b} + \sqrt{x^2}", "#e6e6e6").expect("typeset");
        assert!(
            s.contains("<svg") && s.contains("<path"),
            "glyphs as outlines"
        );
        assert!(s.contains("#e6e6e6") && !s.contains("rgba(0,0,0,1)"));
        let (w, h) = size_of(&s).expect("a size");
        assert!(w > 20. && h > 20., "{w}×{h}");
        assert!(svg(r"\frac{", "#000000").is_none(), "not understood");
        assert!(svg("  ", "#000000").is_none());
        // The PDF's shapes: a fraction bar, glyph outlines.
        let (w, _, sh) = shapes(r"\frac{a}{b}").expect("shapes");
        assert!(w > 10.);
        assert!(sh.iter().any(|x| matches!(x, Shape::Rect { .. })));
        assert!(
            sh.iter()
                .any(|x| matches!(x, Shape::Path { fill: true, cmds } if cmds[0].0 == 'M'))
        );
    }
}
