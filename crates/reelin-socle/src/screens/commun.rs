//! Petits morceaux d'interface repris de l'agenda de Cleis quand il a été retiré (22/12/2026) :
//! le jour, une date courte, les boutons d'un choix, une ligne de détail ; et de la colonne du
//! coffre et du lecteur : l'ordre des espaces, l'icône qui replie, la croix, les barres glissées.

use crate::app::{CleisApp, Session};
use crate::i18n::tr;
use crate::theme::*;
use crate::ui::*;
use cleis_core::SpaceId;
use cleis_core::work;
use gpui_kit::TestSupportExt;
use gpui_kit::prelude::*;
use gpui_kit::{Bounds, Context, Div, Pixels, Point, SharedString, canvas, div, px};
use std::cell::RefCell;
use std::collections::HashMap;

/// Today in this computer's time zone.
pub fn today() -> i64 {
    use chrono::Datelike;
    let d = chrono::Local::now().date_naive();
    work::days(i64::from(d.year()), d.month(), d.day())
}

/// `Wed, Dec 2`.
pub fn short_date(day: i64) -> String {
    let (_, m, d) = work::ymd(day);
    crate::trf!(
        "{}, {} {}@@short date",
        tr(work::WEEKDAYS[work::weekday(day) as usize]),
        tr(month_short(m)),
        d
    )
}

fn month_short(m: u32) -> &'static str {
    [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ][(m as usize + 11) % 12]
}

pub fn seg_button(
    id: &'static str,
    t: &Tokens,
    label: &'static str,
    on: bool,
) -> gpui_kit::Stateful<Div> {
    seg_named(id, t, tr(label).to_owned(), on)
}

/// A switch option whose name is not translated (an organization's name).
pub fn seg_named(
    id: impl Into<gpui_kit::ElementId>,
    t: &Tokens,
    label: String,
    on: bool,
) -> gpui_kit::Stateful<Div> {
    div()
        .id(id)
        .h(px(22.))
        .px(px(10.))
        .flex()
        .items_center()
        .rounded(RADIUS_SM)
        .cursor_pointer()
        .font_weight(W_MEDIUM)
        .when(on, |d| d.text_color(t.accent_text))
        .when(!on, |d| {
            d.text_color(t.text_muted)
                .hover(|d| d.text_color(t.text).bg(t.surface_hover))
        })
        .child(label)
}

/// A switch among options whose highlight slides from one to the other (07/12/2026: every
/// switch of the calendar, the Event / Task one included).
pub struct SegBox {
    key: String,
    items: Vec<gpui_kit::AnyElement>,
    on: usize,
}

impl SegBox {
    pub fn new(key: &str) -> Self {
        SegBox {
            key: key.to_owned(),
            items: vec![],
            on: usize::MAX,
        }
    }
    pub fn opt(mut self, el: impl IntoElement, on: bool) -> Self {
        if on {
            self.on = self.items.len();
        }
        self.items.push(el.into_any_element());
        self
    }
    pub fn build(self, t: &Tokens) -> Div {
        crate::ui::slide_seg(&self.key, t, self.on, self.items)
    }
}

/// A row of a detail: its label on the left, its value.
pub fn prop_row(t: &Tokens, label: &str, value: impl IntoElement) -> Div {
    div()
        .min_h(px(30.))
        .px(px(14.))
        .flex()
        .items_center()
        .gap(px(10.))
        .child(
            div()
                .w(px(96.))
                .flex_none()
                .text_size(TEXT_SM)
                .text_color(t.text_muted)
                .child(label.to_owned()),
        )
        .child(div().flex_1().min_w_0().text_size(TEXT_SM).child(value))
}

/// Spaces in the order dragged in the sidebar, then by name.
pub fn ordered<'a>(
    s: &Session,
    spaces: impl Iterator<Item = &'a cleis_store::SpaceInfo>,
) -> Vec<&'a cleis_store::SpaceInfo> {
    let mut v: Vec<_> = spaces.collect();
    let pos = |id: SpaceId| {
        s.prefs
            .space_order
            .iter()
            .position(|x| *x == id)
            .unwrap_or(usize::MAX)
    };
    v.sort_by(|a, b| {
        pos(a.id)
            .cmp(&pos(b.id))
            .then_with(|| cleis_core::text::fold(&a.name).cmp(&cleis_core::text::fold(&b.name)))
    });
    v
}

/// A section's icon (D-154): on hover, the arrow that folds or unfolds its folders, as the
/// groups of the list do.
pub fn fold_icon(
    key: &str,
    ico: &str,
    folded: bool,
    active: bool,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> impl IntoElement {
    let _ = (ico, active);
    let k = key.to_owned();
    let g: SharedString = format!("{key}-fold").into();
    let arrow = |name: &str| {
        div()
            .flex()
            .items_center()
            .justify_center()
            .size(px(20.))
            .rounded(px(5.))
            .bg(t.surface_active)
            .child(icon(name, 14., t.text))
    };
    div()
        .id(SharedString::from(format!("{key}-fold")))
        .group(g.clone())
        .absolute()
        .left(px(6.))
        .top(px(4.))
        .size(px(20.))
        .flex()
        .items_center()
        .justify_center()
        // The row's own icon shows through; the arrow covers it on hover.
        .child(
            arrow(if folded { "chevronR" } else { "chevron" })
                .absolute()
                .top_0()
                .left_0()
                .invisible()
                .group_hover(g.clone(), |d| d.visible()),
        )
        .tooltip(tip(if folded {
            tr("Click to unfold")
        } else {
            tr("Click to fold")
        }))
        .on_click(cx.listener(move |this, _, _, cx| {
            cx.stop_propagation();
            let k = k.clone();
            // The folders roll up into the heading, or unroll from it (02/12/2026).
            this.mark_leaving(
                format!("{}-{k}", if folded { "unfold" } else { "fold" }),
                cx,
            );
            this.update_prefs(
                |p| {
                    if !p.folded_sections.remove(&k) {
                        p.folded_sections.insert(k);
                    }
                },
                cx,
            );
        }))
        .test_support()
}

/// The red cross of the customize mode, centred in its disc.
pub fn remove_badge(
    id: &str,
    t: &Tokens,
    tooltip: &'static str,
    on_click: impl Fn(&gpui_kit::ClickEvent, &mut gpui_kit::Window, &mut gpui_kit::App) + 'static,
) -> impl IntoElement {
    div()
        .id(SharedString::from(id.to_owned()))
        .flex_none()
        .size(px(18.))
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        // D-184 (mockup 55b): the softer red, its cross dark.
        .bg(t.danger_text)
        .cursor_pointer()
        .child(icon("x", 10., t.bg))
        .tooltip(tip(tooltip))
        .on_click(on_click)
        .test_support()
}

thread_local! {
    /// Where the bars were drawn (progress, volume, waveform), for a click on them.
    static BARS: RefCell<HashMap<&'static str, Bounds<Pixels>>> = RefCell::new(HashMap::new());
}

pub fn remember(key: &'static str) -> impl IntoElement {
    canvas(
        move |b, _, _| BARS.with(|m| m.borrow_mut().insert(key, b)),
        |_, _, _, _| {},
    )
    .absolute()
    .inset_0()
}

pub fn fraction(key: &'static str, p: Point<Pixels>) -> Option<f32> {
    BARS.with(|m| {
        let b = *m.borrow().get(key)?;
        let w = f32::from(b.size.width);
        (w > 0.).then(|| (f32::from(p.x - b.origin.x) / w).clamp(0., 1.))
    })
}

/// A seek by drag on a bar.
pub struct BarDrag(pub &'static str);

/// The steps of an import (file, columns, review).
pub fn steps(t: &Tokens, n: u8) -> Div {
    let step = |k: u8, label: &'static str| {
        let (bg, fg) = if k < n {
            (t.surface_active, t.success_text)
        } else if k == n {
            (t.primary, t.primary_ink)
        } else {
            (t.surface_active, t.text_muted)
        };
        div()
            .flex()
            .items_center()
            .gap(px(6.))
            .text_size(TEXT_SM)
            .text_color(if k == n { t.text } else { t.text_muted })
            .child(
                div()
                    .size(px(18.))
                    .rounded_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(bg)
                    .text_size(TEXT_XS)
                    .text_color(fg)
                    .when(k < n, |d| d.child(icon("check", 12., fg)))
                    .when(k >= n, |d| d.child(k.to_string())),
            )
            .child(crate::i18n::tr_owned(label))
    };
    let line = || div().w(px(24.)).h(px(1.)).bg(t.line_strong);
    div()
        .flex()
        .items_center()
        .gap(px(16.))
        .child(step(1, "File"))
        .child(line())
        .child(step(2, "Columns"))
        .child(line())
        .child(step(3, "Review"))
}

/// Select-looking box (`.input.select`).
pub fn select_box(t: &Tokens, label: impl Into<SharedString>, faint: bool) -> Div {
    value_box(t)
        .w_full()
        .cursor_pointer()
        .child(
            div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .text_ellipsis()
                .when(faint, |d| d.text_color(t.text_faint))
                .child(crate::i18n::tr_owned(&label.into())),
        )
        .child(icon("chevron", 14., t.text_muted))
}

pub fn stat(t: &Tokens, label: &str, value: usize, warn: bool) -> Div {
    div()
        .flex_1()
        .flex()
        .flex_col()
        .gap(px(4.))
        .child(
            div()
                .text_size(TEXT_XS)
                .font_weight(W_MEDIUM)
                .text_color(t.text_muted)
                .child(crate::i18n::tr_owned(label)),
        )
        .child(
            div()
                .text_size(TEXT_XL)
                .line_height(px(26.))
                .font_weight(W_STRONG)
                .when(warn && value > 0, |d| d.text_color(t.warning_text))
                .child(value.to_string()),
        )
}

pub fn ago(ts: i64) -> String {
    let d = cleis_core::now() - ts;
    match d {
        ..=59 => tr("just now").into(),
        60..=3599 => crate::trf!("{} min ago", d / 60),
        3600..=86_399 => crate::trf!("{} h ago", d / 3600),
        _ => crate::format::date(ts),
    }
}

pub fn tone_color(t: &Tokens, tone: &str) -> gpui_kit::Hsla {
    match tone {
        "ok" => t.success_text,
        "warn" => t.warning_text,
        "danger" => t.danger_text,
        "set" => t.set_text,
        "auto" => t.auto_text,
        _ => t.accent_text,
    }
}

/// Colours of text and backgrounds (Notion's), kept readable on the page.
pub fn text_tone(t: &Tokens, n: u8) -> gpui_kit::Hsla {
    const HEX: [u32; 9] = [
        0x9b9b9b, 0xba856f, 0xc77d48, 0xca9849, 0x529e72, 0x5e87c9, 0x9d68d3, 0xd15796, 0xdf5452,
    ];
    let c = gpui_kit::rgb(HEX[(n.max(1) as usize - 1).min(8)]);
    crate::theme::fit_contrast(c, t.bg.into(), 4.5).into()
}

/// A label's colour: the palette's, its own, or the older tones (ok, warn…).
pub fn label_color(t: &Tokens, tone: Option<&str>) -> gpui_kit::Hsla {
    let Some(tone) = tone.filter(|x| !x.is_empty()) else {
        return t.text_faint;
    };
    if let Some(i) = LABEL_COLORS.iter().position(|(k, _)| *k == tone) {
        return text_tone(t, i as u8);
    }
    if let Some(c) = crate::theme::parse_hex(tone) {
        return crate::theme::fit_contrast(c, t.bg.into(), 3.).into();
    }
    tone_color(t, tone)
}

/// The colours a label takes (mockup 68c): Notion's nine, after the plain one; a label can
/// also have a colour of its own (`#rrggbb`, the wheel).
pub const LABEL_COLORS: [(&str, &str); 10] = [
    ("", "Default"),
    ("gray", "Gray"),
    ("brown", "Brown"),
    ("orange", "Orange"),
    ("yellow", "Yellow"),
    ("green", "Green"),
    ("blue", "Blue"),
    ("purple", "Purple"),
    ("pink", "Pink"),
    ("red", "Red"),
];
