//! A page's version history (D-168): the versions Loro keeps (an edit, or the edits made within a
//! minute), newest first, each with who left the page so; one picked shows the page as it was
//! beside the list; "Restore" brings it back as a new change (Ctrl+Z takes it back).

use super::library::{meta_icon, title_of};
use crate::app::{CleisApp, Session};
use crate::i18n::tr;
use crate::theme::*;
use crate::ui::*;
use cleis_core::MemberId;
use cleis_core::PageId;
use cleis_core::library::{BlockKind, Version};
use gpui_kit::TestSupportExt;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::prelude::*;
use gpui_kit::{Context, Div, SharedString, Window, div, px};

/// The panel open on a page.
pub struct History {
    pub page: PageId,
    /// Versions, newest first, and who had last changed the page at each.
    pub versions: Vec<(Version, Option<MemberId>)>,
    pub picked: Option<usize>,
    /// The page at the version picked: its title and its lines (kind, text).
    pub preview: Option<(String, Vec<(BlockKind, String)>)>,
}

/// The versions read when the panel opens (at most this many).
const MAX: usize = 80;

pub fn panel(s: &Session, t: &Tokens, cx: &mut Context<CleisApp>) -> Option<Div> {
    let h = s.library.history.as_ref()?;
    let page = h.page;
    let n = s.library.nodes.get(&page)?;
    let mut list = div().flex().flex_col().gap(px(2.));
    for (i, (v, who)) in h.versions.iter().enumerate() {
        let on = h.picked == Some(i);
        let when = if v.at == 0 {
            tr("Before versions were kept").to_owned()
        } else if i == 0 {
            crate::trf!("Now · {}", crate::format::date_time(v.at))
        } else {
            crate::format::date_time(v.at)
        };
        list = list.child(
            div()
                .id(SharedString::from(format!("lib-version-{i}")))
                .h(px(34.))
                .px(px(8.))
                .flex()
                .items_center()
                .gap(px(8.))
                .rounded(RADIUS_MD)
                .cursor_pointer()
                .when(on, |d| d.bg(t.accent_soft))
                .when(!on, |d| d.hover(|d| d.bg(t.surface_hover)))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_size(TEXT_SM)
                        .when(on, |d| d.text_color(t.accent_text))
                        .child(when),
                )
                .when_some(*who, |d, m| {
                    d.child(super::agenda::tiny_face(
                        s,
                        t,
                        &cleis_core::work::Person::Member(m),
                    ))
                })
                .on_click(cx.listener(move |this, _, _, cx| this.pick_version(i, cx)))
                .test_support(),
        );
    }
    let preview = h.preview.as_ref().map(|(title, lines)| {
        let mut d = div()
            .flex()
            .flex_col()
            .gap(px(4.))
            .p(px(12.))
            .rounded(RADIUS_MD)
            .border_1()
            .border_color(t.line)
            .bg(t.bg)
            .child(
                div()
                    .font_weight(W_STRONG)
                    .text_size(TEXT_LG)
                    .child(title.clone()),
            );
        for (k, text) in lines.iter().take(40) {
            let (size, weight, muted) = match k {
                BlockKind::H1 => (TEXT_LG, W_STRONG, false),
                BlockKind::H2 | BlockKind::H3 => (TEXT_MD, W_STRONG, false),
                BlockKind::Quote | BlockKind::Callout | BlockKind::Code => {
                    (TEXT_SM, gpui_kit::FontWeight::NORMAL, true)
                }
                _ => (TEXT_SM, gpui_kit::FontWeight::NORMAL, false),
            };
            let mark = match k {
                BlockKind::Bullet => "• ",
                BlockKind::Number => "· ",
                BlockKind::Task => "☐ ",
                _ => "",
            };
            d = d.child(
                div()
                    .text_size(size)
                    .font_weight(weight)
                    .when(muted, |d| d.text_color(t.text_muted))
                    .child(format!("{mark}{text}")),
            );
        }
        d
    });
    let can_restore = h.picked.is_some_and(|i| i > 0);
    // A plain box around it: the slide-in wants a styled element whatever the build.
    Some(
        div().h_full().flex().child(
            div()
                .id("lib-history")
                .w(px(340.))
                .flex_none()
                .h_full()
                .flex()
                .flex_col()
                .border_l_1()
                .border_color(t.line)
                .map(|d| crate::ui::side_bg(d, "lib-history", s, t))
                .child(
                    div()
                        .h(px(48.))
                        .px(px(14.))
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .border_b_1()
                        .border_color(t.line)
                        .child(meta_icon(t, &n.meta, 15.))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .font_weight(W_MEDIUM)
                                .child(tr("Version history")),
                        )
                        .child(
                            icon_button("lib-history-close", t, "x", true)
                                .tooltip(tip(tr("Close")))
                                .on_click(cx.listener(|this, _, _, cx| this.close_history(cx)))
                                .test_support(),
                        ),
                )
                .child(
                    div()
                        .id("lib-history-list")
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .p(px(8.))
                        .flex()
                        .flex_col()
                        .gap(px(10.))
                        .child(list)
                        .children(preview),
                )
                .child(
                    div()
                        .p(px(12.))
                        .border_t_1()
                        .border_color(t.line)
                        .flex()
                        .justify_end()
                        .child(
                            button("lib-history-restore", t, BtnKind::Primary, false)
                                .when(!can_restore, |d| d.opacity(0.5))
                                .child(icon("refresh", 13., t.primary_ink))
                                .child(tr("Restore this version"))
                                .when(can_restore, |d| {
                                    d.on_click(
                                        cx.listener(|this, _, _, cx| this.restore_version(cx)),
                                    )
                                })
                                .test_support(),
                        ),
                )
                .test_support(),
        ),
    )
}

/// Under a page (D-168): its comments, oldest first, each with who and when; resolved ones
/// folded under "N resolved"; a box to write one (Enter sends).
///
/// `block`: shown by a Comments block placed with "/" (01/12/2026), in the page's flow; else at
/// the foot of a page commented before there was a block, under a line.
pub fn comments(
    s: &Session,
    page: PageId,
    n: &super::library::Node,
    block: bool,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> Div {
    let all = n.doc.comments();
    let open: Vec<_> = all.iter().filter(|c| !c.resolved).collect();
    let resolved: Vec<_> = all.iter().filter(|c| c.resolved).collect();
    let mut d = div()
        .when(!block, |d| {
            d.mt(px(32.)).pt(px(16.)).border_t_1().border_color(t.line)
        })
        .when(block, |d| d.w_full().py(px(4.)))
        .flex()
        .flex_col()
        .gap(px(6.))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .text_size(TEXT_SM)
                .font_weight(W_MEDIUM)
                .text_color(t.text_muted)
                .child(icon("note", 13., t.text_muted))
                .child(tr("Comments"))
                .when(!open.is_empty(), |d| {
                    d.child(div().text_color(t.text_faint).child(open.len().to_string()))
                }),
        );
    let line = |c: &cleis_core::library::Comment, cx: &mut Context<CleisApp>| {
        let id = c.id.clone();
        let id2 = c.id.clone();
        let resolved = c.resolved;
        let who = c
            .author
            .and_then(|m| super::agenda_org::member(s, m).map(|v| v.name.clone()))
            .unwrap_or_else(|| tr("Me").to_owned());
        let group = SharedString::from(format!("cm-{}", c.id));
        div()
            .id(SharedString::from(format!("lib-comment-{}", c.id)))
            .group(group.clone())
            .px(px(8.))
            .py(px(6.))
            .flex()
            .gap(px(8.))
            .rounded(RADIUS_MD)
            .hover(|d| d.bg(t.surface_hover))
            .when(resolved, |d| d.opacity(0.6))
            .when_some(c.author, |d, m| {
                d.child(super::agenda::tiny_face(
                    s,
                    t,
                    &cleis_core::work::Person::Member(m),
                ))
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(
                        div()
                            .flex()
                            .gap(px(6.))
                            .text_size(TEXT_XS)
                            .text_color(t.text_faint)
                            .child(
                                div()
                                    .font_weight(W_MEDIUM)
                                    .text_color(t.text_muted)
                                    .child(who),
                            )
                            .child(super::library::ago(c.at)),
                    )
                    .child(div().text_size(TEXT_SM).child(c.text.clone())),
            )
            .child(
                div()
                    .flex()
                    .gap(px(2.))
                    .invisible()
                    .group_hover(group, |d| d.visible())
                    .child(
                        icon_button(
                            SharedString::from(format!("lib-comment-resolve-{}", c.id)),
                            t,
                            if resolved { "refresh" } else { "check" },
                            true,
                        )
                        .tooltip(tip(if resolved {
                            tr("Reopen")
                        } else {
                            tr("Resolve")
                        }))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.resolve_comment(page, &id, !resolved, cx)
                        }))
                        .test_support(),
                    )
                    .child(
                        icon_button(
                            SharedString::from(format!("lib-comment-delete-{}", c.id)),
                            t,
                            "trash",
                            true,
                        )
                        .tooltip(tip(tr("Delete")))
                        .on_click(
                            cx.listener(move |this, _, _, cx| this.delete_comment(page, &id2, cx)),
                        )
                        .test_support(),
                    ),
            )
            .test_support()
    };
    for c in &open {
        d = d.child(line(c, cx));
    }
    if !resolved.is_empty() {
        let shown = s.library.resolved_open;
        d = d.child(
            div()
                .id("lib-comments-resolved")
                .px(px(8.))
                .h(px(24.))
                .flex()
                .items_center()
                .gap(px(6.))
                .text_size(TEXT_XS)
                .text_color(t.text_faint)
                .cursor_pointer()
                .hover(|d| d.text_color(t.text_muted))
                .child(icon(
                    if shown { "chevron" } else { "chevronR" },
                    11.,
                    t.text_faint,
                ))
                .child(crate::trf!("{} resolved", resolved.len()))
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Some(s) = this.session() {
                        s.library.resolved_open = !s.library.resolved_open;
                    }
                    cx.notify();
                }))
                .test_support(),
        );
        if shown {
            for c in &resolved {
                d = d.child(line(c, cx));
            }
        }
    }
    if let Some((p, input, _)) = s.library.comment_box.as_ref()
        && *p == page
    {
        d = d.child(
            div()
                .px(px(8.))
                .child(Input::new(input).id("lib-comment-box")),
        );
    }
    d
}

impl CleisApp {
    /// The box of comments follows the page open (made at the next frame: it needs the window).
    pub fn ensure_comment_box(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let Some(open) = s.library.open else { return };
        if s.library
            .comment_box
            .as_ref()
            .is_some_and(|(p, _, _)| *p == open)
        {
            return;
        }
        let st = cx.new(|cx| InputState::new(window, cx).placeholder(tr("Add a comment…")));
        let sub = cx.subscribe_in(
            &st,
            window,
            move |this, input, ev: &InputEvent, window, cx| {
                if let InputEvent::PressEnter {
                    secondary: false, ..
                } = ev
                {
                    let text = input.read(cx).value().trim().to_string();
                    if !text.is_empty() {
                        this.add_comment(open, &text, cx);
                        input.update(cx, |i, cx| i.set_value("", window, cx));
                    }
                }
            },
        );
        if let Some(s) = self.session() {
            s.library.comment_box = Some((open, st, sub));
        }
    }

    pub fn add_comment(&mut self, page: PageId, text: &str, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let Some(space) = s.library.nodes.get(&page).map(|n| n.space) else {
            return;
        };
        let c = cleis_core::library::Comment::new(super::library::me(s, space), text);
        self.lib_change(page, |d| d.put_comment(&c), cx);
    }

    pub fn resolve_comment(&mut self, page: PageId, id: &str, on: bool, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let Some(mut c) = s
            .library
            .nodes
            .get(&page)
            .and_then(|n| n.doc.comments().into_iter().find(|c| c.id == id))
        else {
            return;
        };
        c.resolved = on;
        self.lib_change(page, |d| d.put_comment(&c), cx);
    }

    pub fn delete_comment(&mut self, page: PageId, id: &str, cx: &mut Context<Self>) {
        self.lib_change(page, |d| d.delete_comment(id), cx);
    }

    /// The page menu's "Version history…": the versions read, the newest picked.
    pub fn open_history(&mut self, page: PageId, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let Some(n) = s.library.nodes.get(&page) else {
            return;
        };
        let versions: Vec<(Version, Option<MemberId>)> = n
            .doc
            .versions(MAX)
            .into_iter()
            .map(|v| {
                let who = n.doc.at_version(&v).ok().and_then(|d| {
                    let m = d.meta_info();
                    m.editor.or(m.author)
                });
                (v, who)
            })
            .collect();
        s.library.history = Some(History {
            page,
            versions,
            picked: None,
            preview: None,
        });
        s.ctx = None;
        self.pick_version(0, cx);
    }

    pub fn close_history(&mut self, cx: &mut Context<Self>) {
        if let Some(s) = self.session() {
            s.library.history = None;
        }
        cx.notify();
    }

    pub fn pick_version(&mut self, i: usize, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let Some((page, v)) = s
            .library
            .history
            .as_ref()
            .and_then(|h| Some((h.page, h.versions.get(i)?.0.clone())))
        else {
            return;
        };
        let Some(n) = s.library.nodes.get(&page) else {
            return;
        };
        let preview = n.doc.at_version(&v).ok().map(|d| {
            let m = d.meta_info();
            let title = if m.title.is_empty() {
                title_of(&s.library, page)
            } else {
                m.title.clone()
            };
            let lines = d
                .blocks()
                .into_iter()
                .filter(|b| b.kind.has_text())
                .map(|b| (b.kind, cleis_core::inline::parse(&b.text).text))
                .collect();
            (title, lines)
        });
        if let Some(h) = s.library.history.as_mut() {
            h.picked = Some(i);
            h.preview = preview;
        }
        cx.notify();
    }

    /// The version picked becomes the page again (a new change: Ctrl+Z, or the history, goes
    /// back).
    pub fn restore_version(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let Some(h) = s.library.history.as_ref() else {
            return;
        };
        let Some((v, _)) = h.picked.and_then(|i| h.versions.get(i)).cloned() else {
            return;
        };
        let page = h.page;
        self.lib_change(page, |d| d.restore_version(&v), cx);
        if let Some(s) = self.session() {
            s.toast = Some(tr("Version restored · Ctrl+Z to undo").into());
        }
        self.open_history(page, cx);
    }
}
