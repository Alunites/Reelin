//! Aperçu du devis (maquette « EditeurDevis » validée, 18/12/2026) : la page telle que le PDF la
//! dessine. Les opérations viennent de la même mise en page que le PDF (`reelin_docs::facture::
//! pages`) : textes, filets et aplats placés aux mêmes points, à l'échelle de l'écran. Mise à jour
//! à chaque modification, puisque recalculée à chaque dessin.

use crate::app::{Session, SocleApp};
use crate::i18n::tr;
use crate::theme::*;
use crate::ui::{icon_button, tip};
use cleis_core::billing::DocId;
use gpui_kit::prelude::*;
use gpui_kit::{Context, Div, SharedString, div, hsla, px};
use reelin_docs::{Face, Op, PAGE_H, PAGE_W};

/// Où se trouve la ligne de base d'un texte dans sa boîte : la police est Geist, comme le PDF.
const ASCENT: f32 = 0.93;

/// Le logo d'une page, prêt pour l'écran (gardé d'un dessin à l'autre : l'image n'est décodée
/// qu'une fois).
pub fn image_de(p: &reelin_docs::Picture) -> std::sync::Arc<gpui_kit::Image> {
    use std::cell::RefCell;
    use std::collections::HashMap;
    thread_local! {
        static VUES: RefCell<HashMap<usize, std::sync::Arc<gpui_kit::Image>>> = RefCell::new(HashMap::new());
    }
    let cle = p.data.as_ptr() as usize ^ p.data.len();
    VUES.with(|v| {
        v.borrow_mut()
            .entry(cle)
            .or_insert_with(|| {
                std::sync::Arc::new(gpui_kit::Image::from_bytes(
                    if p.jpeg {
                        gpui_kit::ImageFormat::Jpeg
                    } else {
                        gpui_kit::ImageFormat::Png
                    },
                    p.data.to_vec(),
                ))
            })
            .clone()
    })
}

/// Donne à l'écran les polices d'une marque, une fois chacune.
pub fn declarer(polices: &[Option<std::sync::Arc<[u8]>>], cx: &gpui_kit::App) {
    use std::cell::RefCell;
    use std::collections::HashSet;
    use std::hash::{DefaultHasher, Hash, Hasher};
    thread_local! {
        static VUES: RefCell<HashSet<u64>> = RefCell::default();
    }
    for p in polices.iter().flatten() {
        let mut h = DefaultHasher::new();
        p.hash(&mut h);
        if VUES.with(|v| v.borrow_mut().insert(h.finish())) {
            // Refusée par le système : l'écran montre sa police de secours, le PDF reste juste.
            let _ = cx.text_system().add_fonts(vec![p.to_vec().into()]);
        }
    }
}

/// La page `i` du document, `largeur` pixels de large.
pub fn page(doc: &reelin_docs::facture::Pages, i: usize, largeur: f32) -> Div {
    let ops = doc.pages.get(i).map_or(&[][..], |v| v);
    let images = &doc.images;
    let k = largeur / PAGE_W;
    let gris = |g: f32| hsla(0., 0., g.clamp(0., 1.), 1.);
    let mut d = div()
        .relative()
        .flex_none()
        .w(px(largeur))
        .h(px(PAGE_H * k))
        .bg(gpui_kit::white())
        .overflow_hidden();
    for op in ops {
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
                let couleur = match rgb {
                    Some([r, g, b]) => gpui_kit::Rgba {
                        r: *r,
                        g: *g,
                        b: *b,
                        a: 1.,
                    }
                    .into(),
                    None => gris(*grey),
                };
                let taille = size * k;
                let marque = doc.polices.get(*face as usize).and_then(|p| p.as_ref());
                let haut = (PAGE_H - y) * k - taille * marque.map_or(ASCENT, |m| m.base);
                d = d.child(
                    div()
                        .absolute()
                        .left(px(x * k))
                        .top(px(haut))
                        .h(px(taille * 1.2))
                        .line_height(px(taille * 1.2))
                        .whitespace_nowrap()
                        .text_size(px(taille))
                        .text_color(couleur)
                        .font_family(match face {
                            Face::Mono => FONT_MONO,
                            _ => FONT,
                        })
                        .when(matches!(face, Face::Bold), |d| {
                            d.font_weight(gpui_kit::FontWeight::SEMIBOLD)
                        })
                        .when_some(marque, |d, m| {
                            d.font_family(m.famille.clone())
                                .font_weight(gpui_kit::FontWeight(f32::from(m.poids)))
                        })
                        .child(text.clone()),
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
                let r = div()
                    .absolute()
                    .left(px(x * k))
                    .top(px((PAGE_H - y - h) * k))
                    .w(px(w * k))
                    .h(px(h * k));
                d = d.child(if *fill {
                    r.bg(gris(*grey))
                } else {
                    r.border_1().border_color(gris(*grey))
                });
            }
            Op::Line {
                x1,
                y1,
                x2,
                y2,
                grey,
            } => {
                // Les filets du document sont horizontaux ou verticaux.
                let (l, r) = (x1.min(*x2), x1.max(*x2));
                let (bas, haut) = (y1.min(*y2), y1.max(*y2));
                d = d.child(
                    div()
                        .absolute()
                        .left(px(l * k))
                        .top(px((PAGE_H - haut) * k))
                        .w(px(((r - l) * k).max(1.)))
                        .h(px(((haut - bas) * k).max(1.)))
                        .bg(gris(*grey)),
                );
            }
            Op::Fill {
                x,
                y,
                w,
                h,
                rgb: [r, g, b],
            } => {
                d = d.child(
                    div()
                        .absolute()
                        .left(px(x * k))
                        .top(px((PAGE_H - y - h) * k))
                        .w(px(w * k))
                        .h(px((h * k).max(1.)))
                        .bg(gpui_kit::Rgba {
                            r: *r,
                            g: *g,
                            b: *b,
                            a: 1.,
                        }),
                );
            }
            Op::Image { x, y, w, h, index } => {
                if let Some(p) = images.get(*index) {
                    d = d.child(
                        gpui_kit::img(image_de(p))
                            .absolute()
                            .left(px(x * k))
                            .top(px((PAGE_H - y - h) * k))
                            .w(px(w * k))
                            .h(px(h * k)),
                    );
                }
            }
            // Formules (pages de la bibliothèque) : absentes des devis et des factures.
            Op::Path { .. } => {}
        }
    }
    d
}

/// Le panneau d'aperçu : « Aperçu », « À jour », la page et le passage d'une page à l'autre.
pub fn panneau(
    s: &Session,
    id: DocId,
    largeur: f32,
    t: &Tokens,
    cx: &mut Context<SocleApp>,
) -> Div {
    let (doc, polices) = crate::screens::bill_docs::pages_of(s, id).unwrap_or_default();
    declarer(&polices, cx);
    let n = doc.pages.len().max(1);
    let i = s.billing.ui.apercu_page.min(n - 1);
    let haut = div()
        .w(px(largeur))
        .flex()
        .items_center()
        .gap(px(8.))
        .text_color(t.text_muted)
        .child(
            div()
                .flex_1()
                .font_weight(crate::ui::W_STRONG)
                .text_color(t.text)
                .child(tr("Preview")),
        )
        .child(
            div()
                .id("apercu-a-jour")
                .flex()
                .items_center()
                .gap(px(6.))
                .text_size(TEXT_SM)
                .child(div().size(px(6.)).rounded_full().bg(t.success_text))
                .child("À jour")
                .tooltip(tip("Mis à jour à chaque modification")),
        )
        .child(
            div()
                .text_size(TEXT_SM)
                .child(format!("Page {} / {}", i + 1, n)),
        )
        .when(n > 1, |d| {
            d.child(
                div()
                    .id("apercu-prec")
                    .when(i == 0, |d| d.opacity(0.4))
                    .child(icon_button("apercu-prec-b", t, "chevronU", false))
                    .tooltip(tip("Page précédente"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(s) = this.session() {
                            s.billing.ui.apercu_page = s.billing.ui.apercu_page.saturating_sub(1);
                        }
                        cx.notify();
                    })),
            )
            .child(
                div()
                    .id("apercu-suiv")
                    .when(i + 1 >= n, |d| d.opacity(0.4))
                    .child(icon_button("apercu-suiv-b", t, "chevron", false))
                    .tooltip(tip("Page suivante"))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(s) = this.session() {
                            s.billing.ui.apercu_page = (s.billing.ui.apercu_page + 1).min(n - 1);
                        }
                        cx.notify();
                    })),
            )
        });
    let feuille = page(&doc, i, largeur);
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(10.))
        .child(haut)
        .child(
            div()
                .id(SharedString::from(format!("apercu-{id}")))
                .rounded(px(2.))
                .shadow_lg()
                .child(feuille),
        )
}
