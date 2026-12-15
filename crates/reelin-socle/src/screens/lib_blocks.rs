//! Blocks of a page added before 0.3.2 (D-171): columns side by side, a table of contents, a
//! bookmark of a web page, a formula, a synced block, a page shown as a preview where it is
//! linked.

use super::page_blocks::{block_look, flatten, list, text_view};
use crate::app::{CleisApp, Session};
use crate::i18n::tr;
use crate::theme::*;
use crate::ui::*;
use cleis_core::library::{Block, BlockKind, Place};
use cleis_core::{PageId, SpaceId};
use gpui_kit::TestSupportExt;
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, Div, FontWeight, SharedString, Window, div, px};
use std::cell::RefCell;
use std::collections::HashMap;

thread_local! {
    /// Where each heading was drawn last (its top, in the window): the table of contents
    /// scrolls to it.
    static HEADINGS: RefCell<HashMap<String, f32>> = RefCell::default();
}

/// A heading's place, kept as it is drawn (a zero-size canvas at its top).
pub fn heading_mark(id: &str) -> impl IntoElement {
    let id = id.to_owned();
    gpui_kit::canvas(
        move |bounds, _, _| {
            HEADINGS.with(|h| {
                h.borrow_mut()
                    .insert(id.clone(), f32::from(bounds.origin.y));
            })
        },
        |_, _, _, _| {},
    )
    .absolute()
    .top_0()
    .left_0()
    .size_0()
}

/// `block:<page>/<block>`: where a synced copy's original is.
pub fn synced_key(page: PageId, block: &str) -> String {
    format!("block:{page}/{block}")
}

pub fn synced_source(target: &str) -> Option<(PageId, String)> {
    let rest = target.strip_prefix("block:")?;
    let (p, b) = rest.split_once('/')?;
    Some((PageId(p.parse().ok()?), b.to_owned()))
}

/// The original of a synced copy, and the page holding it.
pub fn synced_original<'a>(s: &'a Session, b: &Block) -> Option<(PageId, SpaceId, &'a Block)> {
    let (page, id) = synced_source(b.target.as_deref()?)?;
    let n = s.library.nodes.get(&page)?;
    if n.meta.trashed.is_some() {
        return None;
    }
    let found = flatten(&n.blocks)
        .into_iter()
        .find(|x| x.id == id && x.kind == BlockKind::Synced && x.target.is_none())?;
    Some((page, n.space, found))
}

/// The synced originals of the Library, for "/" › Synced block: (page, block, page's title,
/// first line), those matching `query`.
pub fn synced_originals(s: &Session, query: &str) -> Vec<(PageId, String, String, String)> {
    let q = cleis_core::text::fold(query.trim());
    let mut out = vec![];
    for (id, n) in &s.library.nodes {
        if n.meta.trashed.is_some() {
            continue;
        }
        for b in flatten(&n.blocks) {
            if b.kind != BlockKind::Synced || b.target.is_some() {
                continue;
            }
            let first: String = flatten(&b.children)
                .into_iter()
                .map(|c| cleis_core::inline::parse(&c.text).text)
                .find(|x| !x.trim().is_empty())
                .unwrap_or_default();
            let first = if first.chars().count() > 34 {
                format!("{}…", first.chars().take(33).collect::<String>().trim_end())
            } else {
                first
            };
            let title = super::library::title_of(&s.library, *id);
            let hay = cleis_core::text::fold(&format!("{title} {first}"));
            if q.is_empty() || hay.contains(&q) {
                out.push((*id, b.id.clone(), title, first));
            }
        }
    }
    out.sort_by(|a, b| a.2.cmp(&b.2).then(a.3.cmp(&b.3)));
    out.truncate(30);
    out
}

/// A pages' blocks with every synced copy holding its original's blocks (PDF, Markdown).
pub fn with_synced(s: &Session, blocks: &[Block]) -> Vec<Block> {
    blocks
        .iter()
        .map(|b| {
            let mut b = b.clone();
            if b.kind == BlockKind::Synced
                && b.target.is_some()
                && let Some((_, _, o)) = synced_original(s, &b)
            {
                b.children = o.children.clone();
            }
            b.children = with_synced(s, &b.children);
            for t in &mut b.tabs {
                t.children = with_synced(s, &t.children);
            }
            b
        })
        .collect()
}

/// Columns side by side; each a list of blocks. Hovered: "+" adds a column at the right; a
/// column's "×" takes it away (its blocks go under the columns).
pub fn columns_block(
    s: &Session,
    page: PageId,
    space: SpaceId,
    b: &Block,
    depth: usize,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> Div {
    let group: SharedString = format!("cols-{}", b.id).into();
    let mut row = div().w_full().flex().items_start().gap(px(24.));
    let count = b.tabs.len();
    for (ci, col) in b.tabs.iter().enumerate() {
        let last = ci + 1 == count;
        let cid = col.id.clone();
        let cgroup: SharedString = format!("col-{}", col.id).into();
        let body = if col.children.is_empty() {
            let cid2 = cid.clone();
            div().child(
                div()
                    .id(SharedString::from(format!("col-empty-{}", col.id)))
                    .h(px(32.))
                    .flex()
                    .items_center()
                    .text_color(t.text_faint)
                    .cursor_text()
                    .child(tr("Empty column: click to write"))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.add_block_in(page, Place::InTab(cid2.clone()), window, cx)
                    }))
                    .test_support(),
            )
        } else {
            list(s, page, space, &col.children, depth + 1, t, cx)
        };
        row = row.child(
            div()
                .id(SharedString::from(format!("col-{}", col.id)))
                .group(cgroup.clone())
                .relative()
                .flex_1()
                .min_w_0()
                // Its "×" sits in the gap at its right, inside its hover (the last one's, at
                // its corner: the margin beyond holds the columns' "+").
                .when(!last, |d| d.pr(px(20.)).mr(px(-20.)))
                .child(body)
                .child(
                    div()
                        .id(SharedString::from(format!("col-remove-{}", col.id)))
                        .absolute()
                        .top(px(4.))
                        .right(px(if last { -10. } else { 0. }))
                        .size(px(18.))
                        .rounded_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(t.surface_raised)
                        .border_1()
                        .border_color(t.line_strong)
                        .cursor_pointer()
                        .invisible()
                        .group_hover(cgroup, |d| d.visible())
                        .child(icon("x", 10., t.text_muted))
                        .tooltip(tip(tr("Remove this column (its blocks stay)")))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.lib_change(page, |d| d.remove_column(&cid), cx);
                        }))
                        .test_support(),
                ),
        );
    }
    let bid = b.id.clone();
    div().w_full().child(
        div()
            .id(SharedString::from(format!("cols-{}", b.id)))
            .group(group.clone())
            .relative()
            .py(px(4.))
            // Its "+" sits in the margin at its right, inside its hover.
            .pr(px(32.))
            .mr(px(-32.))
            .child(row)
            .child(
                div()
                    .id(SharedString::from(format!("col-add-{}", b.id)))
                    .absolute()
                    .top(px(4.))
                    .right(px(2.))
                    .size(px(22.))
                    .rounded(RADIUS_SM)
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .invisible()
                    .group_hover(group, |d| d.visible())
                    .hover(|d| d.bg(t.surface_hover))
                    .child(icon("plus", 12., t.text_muted))
                    .tooltip(tip(tr("Add a column")))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        if let Some(col) = this.lib_change(page, |d| d.add_column(&bid), cx) {
                            let first = this
                                .session()
                                .and_then(|s| s.library.nodes.get(&page))
                                .and_then(|n| {
                                    flatten(&n.blocks)
                                        .into_iter()
                                        .flat_map(|x| x.tabs.iter())
                                        .find(|x| x.id == col)
                                        .and_then(|x| x.children.first())
                                        .map(|x| x.id.clone())
                                });
                            if let Some(first) = first {
                                this.edit_block(page, &first, Some(0), window, cx);
                            }
                        }
                    }))
                    .test_support(),
            )
            .test_support(),
    )
}

/// The page's headings, a line each, indented by level; a click scrolls to it.
pub fn toc_block(
    s: &Session,
    page: PageId,
    b: &Block,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> Div {
    let heads: Vec<(String, BlockKind, String)> = s
        .library
        .nodes
        .get(&page)
        .map(|n| {
            flatten(&n.blocks)
                .into_iter()
                // Toggle headings too (10/12/2026).
                .filter(|x| x.heading().is_some())
                .map(|x| {
                    (
                        x.id.clone(),
                        match x.heading() {
                            Some(1) => BlockKind::H1,
                            Some(2) => BlockKind::H2,
                            _ => BlockKind::H3,
                        },
                        cleis_core::inline::parse(&x.text).text,
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    let mut d = div()
        .id(SharedString::from(format!("toc-{}", b.id)))
        .w_full()
        .py(px(4.))
        .flex()
        .flex_col()
        .test_support();
    if heads.is_empty() {
        return div().child(
            d.h(px(28.))
                .justify_center()
                .text_color(t.text_faint)
                .child(tr("Headings of the page will be listed here")),
        );
    }
    for (id, kind, text) in heads {
        let indent = match kind {
            BlockKind::H2 => 16.,
            BlockKind::H3 => 32.,
            _ => 0.,
        };
        let to = id.clone();
        d = d.child(
            div()
                .id(SharedString::from(format!("toc-line-{id}")))
                .h(px(26.))
                .pl(px(indent))
                .flex()
                .items_center()
                .rounded(RADIUS_SM)
                .cursor_pointer()
                .text_color(t.text_muted)
                .underline()
                .hover(|d| d.text_color(t.text).bg(t.surface_hover))
                .child(div().min_w_0().truncate().child(if text.trim().is_empty() {
                    tr("Untitled").to_owned()
                } else {
                    text
                }))
                .on_mouse_down(gpui_kit::MouseButton::Left, |_, _, cx| {
                    cx.stop_propagation()
                })
                .on_click(cx.listener(move |this, _, _, cx| this.go_to_heading(&to, cx)))
                .test_support(),
        );
    }
    div().child(d)
}

/// A web page as a card: its title, description and site; a click opens it in the browser.
/// A bookmark's look (mockup 64i), kept in its `color`: a card (default), its title as text,
/// or the plain address.
pub fn bookmark_look(b: &Block) -> &'static str {
    match b.color.as_deref() {
        Some("text") => "text",
        Some("plain") => "plain",
        _ => "card",
    }
}

pub fn bookmark_block(
    s: &Session,
    b: &Block,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> AnyElement {
    let Some(url) = b.target.clone() else {
        return div().into_any_element();
    };
    let reading = b.text.is_empty() && b.view.is_none() && b.icon.is_none();
    let site = b
        .icon
        .clone()
        .unwrap_or_else(|| cleis_core::web::host_of(&url));
    let title = if b.text.is_empty() {
        url.clone()
    } else {
        b.text.clone()
    };
    let open = url.clone();
    let seen = s.library.web.get(&url).cloned();
    // Its picture and hover card come from the page read once (mockup 64i).
    if seen.is_none() && !reading {
        let u = url.clone();
        let app = cx.entity().downgrade();
        cx.defer(move |cx| {
            app.update(cx, |a, cx| a.read_web_card(u, cx)).ok();
        });
    }
    let hover_url = url.clone();
    let hover_seen = seen.clone();
    let hover = move |_: &mut Window, cx: &mut gpui_kit::App| -> gpui_kit::AnyView {
        let (url, seen) = (hover_url.clone(), hover_seen.clone());
        cx.new(|_| super::web_card::CardView { url, seen }).into()
    };
    let click = cx.listener(move |this, _, _, cx| {
        if !this.demo && !cfg!(test) {
            cx.open_url(&open);
        }
    });
    let id = SharedString::from(format!("bookmark-{}", b.id));
    match bookmark_look(b) {
        // Its title, with the site's globe, in the line (as text).
        "text" => {
            return div()
                .flex()
                .child(
                    div()
                        .id(id)
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .px(px(6.))
                        .py(px(1.))
                        .rounded(RADIUS_SM)
                        .bg(t.surface_hover)
                        .cursor_pointer()
                        .child(icon("globe", 13., t.text_muted))
                        .child(div().text_color(t.accent_text).truncate().child(title))
                        .tooltip(hover)
                        .on_mouse_down(gpui_kit::MouseButton::Left, |_, _, cx| {
                            cx.stop_propagation()
                        })
                        .on_click(click)
                        .test_support(),
                )
                .into_any_element();
        }
        "plain" => {
            return div()
                .flex()
                .child(
                    div()
                        .id(id)
                        .cursor_pointer()
                        .text_color(t.accent_text)
                        .underline()
                        .truncate()
                        .child(url.clone())
                        .tooltip(hover)
                        .on_mouse_down(gpui_kit::MouseButton::Left, |_, _, cx| {
                            cx.stop_propagation()
                        })
                        .on_click(click)
                        .test_support(),
                )
                .into_any_element();
        }
        _ => {}
    }
    let image = seen.and_then(|s| s.image);
    div()
        .id(id)
        .w_full()
        .flex()
        .rounded(RADIUS_MD)
        .border_1()
        .border_color(t.line)
        .overflow_hidden()
        .cursor_pointer()
        .hover(|d| d.bg(t.surface_hover))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .p(px(12.))
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(
                    div()
                        .font_weight(W_MEDIUM)
                        .text_color(t.text)
                        .min_w_0()
                        .truncate()
                        .child(title),
                )
                .when_some(b.view.clone().filter(|v| !v.is_empty()), |d, desc| {
                    d.child(
                        div()
                            .text_size(TEXT_SM)
                            .text_color(t.text_muted)
                            .line_clamp(2)
                            .child(desc),
                    )
                })
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .text_size(TEXT_XS)
                        .text_color(t.text_faint)
                        .child(icon("globe", 12., t.text_faint))
                        .child(div().min_w_0().truncate().child(if reading {
                            crate::trf!("Reading {}…", site)
                        } else {
                            site
                        })),
                ),
        )
        .when_some(image, |d, img| {
            d.child(
                div().w(px(160.)).flex_none().child(
                    gpui_kit::img(img)
                        .size_full()
                        .object_fit(gpui_kit::ObjectFit::Cover),
                ),
            )
        })
        .tooltip(tip(url))
        .on_mouse_down(gpui_kit::MouseButton::Left, |_, _, cx| {
            cx.stop_propagation()
        })
        .on_click(click)
        .test_support()
        .into_any_element()
}

impl CleisApp {
    /// Right-click › Show as (mockup 64i): a card, its title as text, or the plain address; the
    /// next bookmark shows the same.
    pub fn bookmark_show(
        &mut self,
        page: PageId,
        block: &str,
        look: &'static str,
        cx: &mut Context<Self>,
    ) {
        let b = block.to_owned();
        let tone = (look != "card").then_some(look);
        self.lib_change(page, |d| d.set_color(&b, tone), cx);
        self.update_prefs(|p| p.library.link_show = look.to_owned(), cx);
        if let Some(s) = self.session() {
            s.ctx = None;
        }
    }
}

/// A formula: typeset, or its LaTeX while it is written (the result under it).
#[allow(clippy::too_many_arguments)]
pub fn equation_block(
    s: &Session,
    page: PageId,
    b: &Block,
    editing: bool,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> AnyElement {
    let colour = crate::math::hex(t.text);
    let typeset = crate::math::formula(&b.text, &colour);
    let picture = |f: crate::math::Formula| {
        gpui_kit::img(f.image)
            .w(px(f.width))
            .h(px(f.height))
            .flex_none()
    };
    if editing {
        return div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(
                div()
                    .w_full()
                    .p(px(10.))
                    .rounded(RADIUS_MD)
                    .bg(t.surface)
                    .border_1()
                    .border_color(t.line)
                    .font_family(FONT_MONO)
                    .text_size(TEXT_SM)
                    .child(text_view(
                        s,
                        page,
                        b,
                        true,
                        13.,
                        FontWeight(400.),
                        None,
                        t,
                        cx,
                    )),
            )
            .child(
                div()
                    .id(SharedString::from(format!("eq-live-{}", b.id)))
                    .w_full()
                    .flex()
                    .justify_center()
                    .min_h(px(24.))
                    .map(|d| match typeset.clone() {
                        Some(f) => d.child(picture(f)),
                        None if b.text.trim().is_empty() => d,
                        None => d
                            .text_size(TEXT_SM)
                            .text_color(t.danger_text)
                            .child(tr("Not a formula LaTeX understands")),
                    })
                    .test_support(),
            )
            .into_any_element();
    }
    let bid = b.id.clone();
    div()
        .id(SharedString::from(format!("eq-{}", b.id)))
        .w_full()
        .min_h(px(32.))
        .py(px(6.))
        .flex()
        .justify_center()
        .items_center()
        .rounded(RADIUS_MD)
        .cursor_pointer()
        .hover(|d| d.bg(t.surface_hover))
        .map(|d| match typeset {
            Some(f) => d.child(picture(f)),
            None if b.text.trim().is_empty() => d
                .text_color(t.text_faint)
                .gap(px(8.))
                .child(icon("sigma", 14., t.text_faint))
                .child(tr("Write a formula in LaTeX")),
            None => d
                .font_family(FONT_MONO)
                .text_size(TEXT_SM)
                .text_color(t.danger_text)
                .child(b.text.clone())
                .tooltip(tip(tr("Not a formula LaTeX understands"))),
        })
        .on_mouse_down(gpui_kit::MouseButton::Left, |_, _, cx| {
            cx.stop_propagation()
        })
        .on_click(
            cx.listener(move |this, _, window, cx| this.edit_block(page, &bid, None, window, cx)),
        )
        .test_support()
        .into_any_element()
}

/// A synced block: its blocks in a frame; a copy shows and edits its original's, and names
/// the page it comes from.
pub fn synced_block(
    s: &Session,
    page: PageId,
    space: SpaceId,
    b: &Block,
    depth: usize,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> AnyElement {
    let group: SharedString = format!("sync-{}", b.id).into();
    let copies = |s: &Session, src: PageId, id: &str| -> usize {
        let key = synced_key(src, id);
        s.library
            .nodes
            .values()
            .filter(|n| n.meta.trashed.is_none())
            .map(|n| {
                flatten(&n.blocks)
                    .into_iter()
                    .filter(|x| x.target.as_deref() == Some(key.as_str()))
                    .count()
            })
            .sum()
    };
    let (body, label): (AnyElement, String) = match &b.target {
        None => {
            let n = copies(s, page, &b.id);
            let body = if b.children.is_empty() {
                let bid = b.id.clone();
                div()
                    .id(SharedString::from(format!("sync-empty-{}", b.id)))
                    .h(px(28.))
                    .flex()
                    .items_center()
                    .text_color(t.text_faint)
                    .cursor_text()
                    .child(tr("Empty synced block: click to write"))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.add_block_in(page, Place::FirstIn(bid.clone()), window, cx)
                    }))
                    .test_support()
                    .into_any_element()
            } else {
                list(s, page, space, &b.children, depth + 1, t, cx).into_any_element()
            };
            let label = match n {
                0 => tr("Synced block: add it to another page with / › Synced block").to_owned(),
                1 => tr("Synced with 1 other place").to_owned(),
                n => crate::trf!("Synced with {} other places", n),
            };
            (body, label)
        }
        Some(_) => match synced_original(s, b) {
            Some((src, src_space, o)) => {
                let body = if o.children.is_empty() {
                    div()
                        .h(px(28.))
                        .flex()
                        .items_center()
                        .text_color(t.text_faint)
                        .child(tr("Nothing in the original yet"))
                        .into_any_element()
                } else {
                    list(s, src, src_space, &o.children, depth + 1, t, cx).into_any_element()
                };
                (
                    body,
                    crate::trf!("Synced from {}", super::library::title_of(&s.library, src)),
                )
            }
            None => (
                div()
                    .h(px(28.))
                    .flex()
                    .items_center()
                    .text_color(t.text_faint)
                    .child(tr("The original of this synced block was deleted"))
                    .into_any_element(),
                tr("Synced block").to_owned(),
            ),
        },
    };
    let from = b.target.as_deref().and_then(synced_source).map(|(p, _)| p);
    div()
        .id(SharedString::from(format!("synced-{}", b.id)))
        .group(group.clone())
        .relative()
        .w_full()
        .px(px(8.))
        .py(px(4.))
        .rounded(RADIUS_MD)
        .border_1()
        .border_color(gpui_kit::transparent_black())
        .group_hover(group.clone(), |d| {
            d.border_color(t.accent_text.opacity(0.55))
        })
        .child(body)
        .child(
            div()
                .id(SharedString::from(format!("synced-label-{}", b.id)))
                .absolute()
                .top(px(-10.))
                .right(px(8.))
                .h(px(18.))
                .px(px(6.))
                .flex()
                .items_center()
                .gap(px(4.))
                .rounded(RADIUS_SM)
                .bg(t.surface_raised)
                .border_1()
                .border_color(t.line_strong)
                .text_size(TEXT_XS)
                .text_color(t.accent_text)
                .invisible()
                .group_hover(group, |d| d.visible())
                .child(icon("refresh", 10., t.accent_text))
                .child(label)
                .when_some(from, |d, src| {
                    d.cursor_pointer()
                        .on_mouse_down(gpui_kit::MouseButton::Left, |_, _, cx| {
                            cx.stop_propagation()
                        })
                        .on_click(
                            cx.listener(move |this, _, window, cx| this.open_page(src, window, cx)),
                        )
                })
                .test_support(),
        )
        .test_support()
        .into_any_element()
}

/// A page linked and shown as a preview: its title, then its first lines.
pub fn page_preview(
    s: &Session,
    target: PageId,
    b: &Block,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> AnyElement {
    let n = s.library.nodes.get(&target);
    let title = super::library::title_of(&s.library, target);
    let kind = n.map_or(cleis_core::library::NodeKind::Page, |n| n.meta.kind);
    let page_icon = super::library::page_icon(t, n.and_then(|n| n.meta.icon.as_deref()), kind, 14.);
    let mut lines = div().flex().flex_col().gap(px(2.)).text_color(t.text_muted);
    let mut shown = 0;
    if let Some(n) = n {
        // Its first lines of text (formulas, code and views aside).
        for x in flatten(&n.blocks) {
            if shown == 4 {
                break;
            }
            if !x.kind.has_text()
                || matches!(x.kind, BlockKind::Equation | BlockKind::Code)
                || x.text.trim().is_empty()
            {
                continue;
            }
            lines = lines.child(block_look(x, t).text_color(t.text_muted));
            shown += 1;
        }
    }
    if shown == 0 {
        lines = lines.child(div().text_color(t.text_faint).child(tr("Empty page")));
    }
    div()
        .id(SharedString::from(format!("preview-{}", b.id)))
        .w_full()
        .p(px(12.))
        .flex()
        .flex_col()
        .gap(px(8.))
        .rounded(RADIUS_MD)
        .border_1()
        .border_color(t.line)
        .cursor_pointer()
        .hover(|d| d.bg(t.surface_hover))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .font_weight(W_STRONG)
                .child(page_icon)
                .child(div().min_w_0().truncate().child(title)),
        )
        .child(lines.max_h(px(120.)).overflow_hidden())
        .on_mouse_down(gpui_kit::MouseButton::Left, |_, _, cx| {
            cx.stop_propagation()
        })
        .on_click(cx.listener(move |this, _, window, cx| this.open_page(target, window, cx)))
        .test_support()
        .into_any_element()
}

impl CleisApp {
    /// The table of contents: the page scrolls so that the heading sits near its top.
    pub fn go_to_heading(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(y) = HEADINGS.with(|h| h.borrow().get(id).copied()) else {
            return;
        };
        let Some(s) = self.session() else { return };
        let handle = &s.library.page_scroll;
        let top = f32::from(handle.bounds().origin.y);
        let off = handle.offset();
        let by = y - top - 24.;
        handle.set_offset(gpui_kit::point(off.x, (off.y - px(by)).min(px(0.))));
        cx.notify();
    }

    /// "/" › Bookmark: the address typed becomes a card; the page's title, description and
    /// site are read off the interface (a stand-in in the tests and the demo).
    pub fn choose_bookmark(
        &mut self,
        page: PageId,
        block: &str,
        typed: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(url) = super::page_blocks::link_address(typed)
            .filter(|u| u.starts_with("https://") || u.starts_with("http://"))
        else {
            return;
        };
        // Mockup 64i: shown as the last bookmark was.
        let look = self
            .session()
            .map(|s| s.prefs.library.link_show.clone())
            .filter(|l| l == "text" || l == "plain");
        let look = look.as_deref();
        self.lib_change(
            page,
            |d| {
                d.set_text(block, "")?;
                d.set_kind(block, BlockKind::Bookmark)?;
                d.set_color(block, look)?;
                d.set_target(block, Some(&url))
            },
            cx,
        );
        if let Some(s) = self.session() {
            s.library.slash = None;
            s.library.editing = None;
        }
        self.add_block_after(page, block, BlockKind::Text, true, window, cx);
        self.read_bookmark(page, block, cx);
    }

    /// The bookmark's page read (again): its card filled in.
    pub fn read_bookmark(&mut self, page: PageId, block: &str, cx: &mut Context<Self>) {
        let Some(url) = self
            .session()
            .and_then(|s| s.library.nodes.get(&page))
            .and_then(|n| n.doc.block(block))
            .and_then(|b| b.target)
        else {
            return;
        };
        let stand_in = self.web_stand_in.clone();
        let demo = self.demo;
        let u = url.clone();
        let task = cx.background_spawn(async move {
            match stand_in {
                Some(html) => Ok(html),
                None if demo => Err(String::new()),
                None => crate::cloud::fetch_page(&u),
            }
        });
        let block = block.to_owned();
        cx.spawn(async move |this, cx| {
            let html = task.await.unwrap_or_default();
            let card = cleis_core::web::card(&html, &url);
            this.update(cx, |this, cx| {
                this.lib_edit(
                    page,
                    false,
                    |d| {
                        d.set_text(&block, &card.title)?;
                        d.set_view(&block, Some(&card.description))?;
                        d.set_block_icon(&block, Some(&card.site))
                    },
                    cx,
                );
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// "/" › Synced block: a new one here (its original), or a copy of one elsewhere.
    pub fn choose_synced(
        &mut self,
        page: PageId,
        block: &str,
        of: Option<(PageId, String)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(s) = self.session() {
            s.library.slash = None;
            s.library.editing = None;
        }
        match of {
            None => {
                self.lib_change(
                    page,
                    |d| {
                        d.set_text(block, "")?;
                        d.set_kind(block, BlockKind::Synced)
                    },
                    cx,
                );
                let first = self
                    .session()
                    .and_then(|s| s.library.nodes.get(&page))
                    .and_then(|n| n.doc.block(block))
                    .and_then(|b| b.children.first().map(|c| c.id.clone()));
                if let Some(first) = first {
                    self.edit_block(page, &first, Some(0), window, cx);
                }
            }
            Some((src, id)) => {
                let key = synced_key(src, &id);
                self.lib_change(
                    page,
                    |d| {
                        d.set_text(block, "")?;
                        d.set_target(block, Some(&key))?;
                        d.set_kind(block, BlockKind::Synced)
                    },
                    cx,
                );
                self.add_block_after(page, block, BlockKind::Text, true, window, cx);
            }
        }
    }

    /// A synced copy made ordinary: its original's blocks copied here, no longer synced.
    pub fn unsync_block(&mut self, page: PageId, block: &str, cx: &mut Context<Self>) {
        let blocks = self.session().and_then(|s| {
            let b = s.library.nodes.get(&page)?.doc.block(block)?;
            let (_, _, o) = synced_original(s, &b)?;
            Some(o.children.clone())
        });
        let Some(blocks) = blocks else { return };
        self.lib_change(
            page,
            |d| {
                let mut after = block.to_owned();
                for b in &blocks {
                    after = d.insert(Place::After(after), &fresh(b))?;
                }
                d.remove(block)
            },
            cx,
        );
    }

    /// A link to a page: one line, or the page's preview.
    pub fn link_view(&mut self, page: PageId, block: &str, preview: bool, cx: &mut Context<Self>) {
        self.lib_change(
            page,
            |d| d.set_view(block, preview.then_some("preview")),
            cx,
        );
    }
}

/// A copy of blocks with ids of their own.
fn fresh(b: &Block) -> Block {
    let mut c = b.clone();
    c.id = Block::new(BlockKind::Text, "").id;
    c.children = c.children.iter().map(fresh).collect();
    for t in &mut c.tabs {
        t.id = Block::new(BlockKind::Text, "").id;
        t.children = t.children.iter().map(fresh).collect();
    }
    c
}

/// What "/" › Bookmark offers for the address typed.
pub fn bookmark_hint(typed: &str) -> Option<String> {
    super::page_blocks::link_address(typed)
        .filter(|u| (u.starts_with("https://") || u.starts_with("http://")) && u.contains('.'))
}

/// What a block holding no text of its own says in a Markdown or PDF copy of page `page`
/// (D-183): a link's name, a table's rows, the page's tasks, its pages, a file, a folder's
/// files, the comments, the headings. Empty when there is nothing to say.
pub fn export_lines(s: &Session, page: PageId, b: &Block) -> Vec<String> {
    use cleis_core::library::Target;
    let ui = &s.library;
    let target = b.target.as_deref().and_then(Target::parse);
    let name = |tg: Target| super::page_blocks::mention_card(s, tg).map(|c| c.title);
    let kids = |of: PageId| -> Vec<String> {
        ui.nodes
            .get(&of)
            .map(|n| {
                super::library::children(ui, n.space, Some(of))
                    .into_iter()
                    .map(|k| format!("- {}", super::library::title_of(ui, k)))
                    .collect()
            })
            .unwrap_or_default()
    };
    match b.kind {
        BlockKind::Link => target
            .and_then(name)
            .map(|n| vec![format!("→ {n}")])
            .unwrap_or_default(),
        BlockKind::TableView | BlockKind::Folder => match target {
            Some(Target::Page(p)) if ui.nodes.contains_key(&p) => {
                let n = &ui.nodes[&p];
                let view = b
                    .view
                    .as_deref()
                    .and_then(|v| n.views.iter().find(|x| x.id == v))
                    .map(|v| format!(" · {}", v.name))
                    .unwrap_or_default();
                let mut out = vec![format!("**{}**{view}", super::library::title_of(ui, p))];
                out.extend(kids(p));
                out
            }
            _ => vec![],
        },
        BlockKind::File => match target {
            Some(Target::Page(p)) => ui
                .nodes
                .get(&p)
                .map(|n| {
                    let size = n
                        .meta
                        .file
                        .as_ref()
                        .map(|f| format!(" ({})", super::lib_files::size_text(f.size)))
                        .unwrap_or_default();
                    vec![format!("📎 {}{size}", super::library::title_of(ui, p))]
                })
                .unwrap_or_default(),
            _ => vec![],
        },
        BlockKind::Tasks => {
            // Mockup 82c: the tasks of the rows that share its number too.
            let same = super::page_blocks::same_project(s, page);
            let mut tasks: Vec<&cleis_core::Task> = s
                .agenda
                .tasks
                .iter()
                .filter(|k| k.page.is_some_and(|p| same.contains(&p)))
                .collect();
            tasks.sort_by_key(|k| (k.done.is_some(), k.day.unwrap_or(i64::MAX), k.created));
            tasks
                .into_iter()
                .map(|k| {
                    let day = k
                        .day
                        .map(|d| format!(" · {}", super::agenda::short_date(d)))
                        .unwrap_or_default();
                    let done = if k.done.is_some() { "x" } else { " " };
                    format!("- [{done}] {}{day}", k.title)
                })
                .collect()
        }
        BlockKind::Pages => kids(page),
        BlockKind::Comments => ui
            .nodes
            .get(&page)
            .map(|n| {
                n.doc
                    .comments()
                    .into_iter()
                    .filter(|c| !c.resolved)
                    .map(|c| {
                        let who = c
                            .author
                            .map(|m| {
                                super::agenda::person_name(s, &cleis_core::work::Person::Member(m))
                            })
                            .unwrap_or_default();
                        if who.is_empty() {
                            format!("> {}", c.text)
                        } else {
                            format!("> {who}: {}", c.text)
                        }
                    })
                    .collect()
            })
            .unwrap_or_default(),
        BlockKind::Toc => ui
            .nodes
            .get(&page)
            .map(|n| {
                flatten(&n.blocks)
                    .into_iter()
                    .filter_map(|x| {
                        let pad = match x.kind {
                            BlockKind::H1 => "",
                            BlockKind::H2 => "    ",
                            BlockKind::H3 => "        ",
                            _ => return None,
                        };
                        Some(format!(
                            "{pad}- {}",
                            cleis_core::inline::parse(&x.text).text
                        ))
                    })
                    .collect()
            })
            .unwrap_or_default(),
        _ => vec![],
    }
}
