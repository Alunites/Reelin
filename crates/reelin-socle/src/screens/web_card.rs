//! Links of the Library (mockup 64i, D-202): what a web page says of itself, read once when its
//! link is first hovered (or its bookmark made), with its picture; shown on hover over a link of
//! a page, and by a bookmark shown as a card.

use std::collections::HashMap;
use std::sync::Arc;

use cleis_core::web::Card;
use gpui_kit::prelude::*;
use gpui_kit::{Context, Window, div, px};

use crate::app::CleisApp;
use crate::theme::*;
use crate::ui::*;

/// A web page's card as read (`None` while it is read; an empty title: unreadable).
#[derive(Clone, Default)]
pub struct Seen {
    pub card: Option<Card>,
    pub image: Option<Arc<gpui_kit::Image>>,
}

/// The cards read in this session, by address.
pub type Cards = HashMap<String, Seen>;

impl CleisApp {
    /// Reads the card of `url` (and its picture) once; the hover shows it next time.
    pub fn read_web_card(&mut self, url: String, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        if !(url.starts_with("https://") || url.starts_with("http://"))
            || s.library.web.contains_key(&url)
        {
            return;
        }
        s.library.web.insert(url.clone(), Seen::default());
        let stand_in = self.web_stand_in.clone();
        let demo = self.demo;
        let u = url.clone();
        let task = cx.background_spawn(async move {
            let html = match stand_in {
                Some(h) => Ok(h),
                None if demo => Err(String::new()),
                None => crate::cloud::fetch_page(&u),
            }?;
            let card = cleis_core::web::card(&html, &u);
            // Its picture, when it has one (never in the tests or the demo).
            let image = (!card.image.is_empty() && !demo)
                .then(|| crate::cloud::fetch_bytes(&card.image, 4 << 20).ok())
                .flatten()
                .and_then(|b| {
                    let fmt = image::guess_format(&b).ok()?;
                    let f = match fmt {
                        image::ImageFormat::Png => gpui_kit::ImageFormat::Png,
                        image::ImageFormat::Jpeg => gpui_kit::ImageFormat::Jpeg,
                        image::ImageFormat::Gif => gpui_kit::ImageFormat::Gif,
                        image::ImageFormat::WebP => gpui_kit::ImageFormat::Webp,
                        _ => return None,
                    };
                    Some(Arc::new(gpui_kit::Image::from_bytes(f, b)))
                });
            Ok::<_, String>((card, image))
        });
        cx.spawn(async move |this, cx| {
            let r = task.await;
            this.update(cx, |this, cx| {
                if let Some(s) = this.session() {
                    let seen = match r {
                        Ok((card, image)) => Seen {
                            card: Some(card),
                            image,
                        },
                        Err(_) => Seen {
                            card: Some(Card::default()),
                            image: None,
                        },
                    };
                    s.library.web.insert(url, seen);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}

/// The preview shown when a link is hovered (mockup 64i).
pub struct CardView {
    pub url: String,
    pub seen: Option<Seen>,
}

impl gpui_kit::Render for CardView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = crate::theme::tokens(cx).clone();
        let card = self
            .seen
            .as_ref()
            .and_then(|s| s.card.clone())
            .filter(|c| !c.title.is_empty());
        let image = self.seen.as_ref().and_then(|s| s.image.clone());
        let host = cleis_core::web::host_of(&self.url);
        // It drops in as the other cards and menus (07/12/2026).
        crate::ui::drop_in(
            div()
                .w(px(320.))
                .rounded(RADIUS_LG)
                .border_1()
                .border_color(t.line_strong)
                .bg(t.surface_raised)
                .shadow_lg()
                .overflow_hidden()
                .when_some(image, |d, img| {
                    d.child(
                        div().h(px(150.)).w_full().overflow_hidden().child(
                            gpui_kit::img(img)
                                .size_full()
                                .object_fit(gpui_kit::ObjectFit::Cover),
                        ),
                    )
                })
                .child(
                    div()
                        .p(px(12.))
                        .flex()
                        .flex_col()
                        .gap(px(4.))
                        .map(|d| match &card {
                            Some(c) => d
                                .child(
                                    div()
                                        .font_weight(W_STRONG)
                                        .text_color(t.text)
                                        .line_clamp(2)
                                        .child(c.title.clone()),
                                )
                                .when(!c.description.is_empty(), |d| {
                                    d.child(
                                        div()
                                            .text_size(TEXT_SM)
                                            .text_color(t.text_muted)
                                            .line_clamp(3)
                                            .child(c.description.clone()),
                                    )
                                }),
                            None => d.child(
                                div()
                                    .text_size(TEXT_SM)
                                    .text_color(t.text_muted)
                                    .truncate()
                                    .child(self.url.clone()),
                            ),
                        })
                        .child(
                            div()
                                .pt(px(4.))
                                .flex()
                                .items_center()
                                .gap(px(6.))
                                .text_size(TEXT_XS)
                                .text_color(t.text_faint)
                                .child(icon("globe", 12., t.text_faint))
                                .child(
                                    card.as_ref()
                                        .map(|c| c.site.clone())
                                        .filter(|s| !s.is_empty())
                                        .unwrap_or(host),
                                ),
                        ),
                ),
        )
    }
}
