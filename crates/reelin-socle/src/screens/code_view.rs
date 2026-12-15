//! A text file in the viewer (mockups 64a, 64b, 64c, D-202): its rendering (Markdown, HTML, an
//! SVG's picture) or its code (line numbers, colours by language, indent guides), and editing in
//! Cleis with a live preview beside the code.

use cleis_core::code::{self, Layout, Rendering};
use gpui_kit::TestSupportExt;
use gpui_kit::component::input::{Editor, EditorState};
use gpui_kit::component::text::TextView;
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, Entity, SharedString, Window, div, px};

use super::lib_files::{Content, FileEdit, Viewer};
use crate::app::{CleisApp, Session};
use crate::i18n::tr;
use crate::theme::*;
use crate::ui::*;

/// What the bar says of a text: its language and its layout.
#[derive(Clone, Debug)]
pub struct Facts {
    /// The highlighter's token (an extension, "Dockerfile"…).
    pub lang: String,
    pub label: String,
    pub layout: Layout,
}

pub fn facts(ext: &str, name: &str, text: &str) -> Facts {
    let first = text.lines().next().unwrap_or_default();
    let lang = code::language(ext, name, first);
    Facts {
        label: code::language_label(&lang),
        layout: code::layout(text),
        lang,
    }
}

/// While editing a file that has a rendering (mockup 64c).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Split {
    Code,
    #[default]
    Split,
    Preview,
}

/// The code view is what the viewer shows: a text without rendering, or a rendered text (an
/// SVG's too) with Code chosen.
pub fn code_shown(v: &Viewer, ext: &str) -> bool {
    match &v.content {
        Content::Text(_) => v.code_view || code::rendering(ext).is_none(),
        Content::Image(_) => v.code_view && code::rendering(ext) == Some(Rendering::Svg),
        _ => false,
    }
}

/// The text shown, whatever holds it (a text file, or an SVG's source read for Code).
pub fn text_of(v: &Viewer) -> Option<&str> {
    match &v.content {
        Content::Text(t) => Some(t),
        Content::Image(_) => v.source.as_deref(),
        _ => None,
    }
}

impl CleisApp {
    /// The code view's box, made at the drawing that first needs it (it needs the window).
    pub fn ensure_viewer_code(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        // Demo (mockup 64h): a deck in Edit, its body typed in; or presented.
        if s.library.files.edit_when_read
            && s.library
                .files
                .viewer
                .as_ref()
                .is_some_and(|v| matches!(v.content, Content::Slides(_)))
        {
            s.library.files.edit_when_read = false;
            let present = std::mem::take(&mut s.library.files.present_when_read);
            if present {
                self.deck_present(true, cx);
                return;
            }
            self.deck_mode(true, window, cx);
            if let Some(u) = self.deck_ui_mut() {
                u.slide = 1;
            }
            let body = self
                .deck_doc()
                .and_then(|d| d.shapes.get(1).and_then(|s| s.get(1)).map(|s| s.at));
            if let Some(at) = body {
                self.deck_type(at, None, window, cx);
            }
            return;
        }
        let Some(s) = self.session() else { return };
        // Demo (mockup 64g): a Word document in Edit, its title typed in and selected.
        if s.library.files.edit_when_read
            && s.library
                .files
                .viewer
                .as_ref()
                .is_some_and(|v| matches!(v.content, Content::Word(_)))
        {
            s.library.files.edit_when_read = false;
            self.word_mode(true, cx);
            self.word_edit_at(vec![0], Some(0), window, cx);
            if let Some(i) = self.word_ui().and_then(|u| u.input.clone()) {
                i.update(cx, |i, cx| {
                    let n = i.value().len();
                    i.set_selected_range(0..n, cx);
                });
            }
            return;
        }
        let Some(s) = self.session() else { return };
        // Demo: the text edited once read.
        if s.library.files.edit_when_read
            && s.library
                .files
                .viewer
                .as_ref()
                .is_some_and(|v| matches!(v.content, Content::Text(_)))
        {
            s.library.files.edit_when_read = false;
            self.edit_file(window, cx);
            return;
        }
        let Some(s) = self.session() else { return };
        let wrap = s.prefs.library.code_wrap;
        let Some(v) = s.library.files.viewer.as_ref() else {
            return;
        };
        let file = v.file;
        let Some(info) = s.library.nodes.get(&file).and_then(|n| n.meta.file.clone()) else {
            return;
        };
        if !code_shown(v, &info.ext) || v.code.is_some() || v.edit.is_some() {
            return;
        }
        let Some(text) = text_of(v).map(str::to_owned) else {
            return;
        };
        let name = super::library::title_of(&s.library, file);
        let f = facts(&info.ext, &name, &text);
        let lang = f.lang.clone();
        let st = cx.new(|cx| {
            EditorState::new(window, cx)
                .language(lang)
                .line_number(true)
                .searchable(true)
                .soft_wrap(wrap)
                .default_value(text)
        });
        if let Some(v) = self
            .session()
            .and_then(|s| s.library.files.viewer.as_mut())
            .filter(|v| v.file == file)
        {
            v.code = Some(st);
            v.facts = Some(f);
        }
    }

    /// Preview ⇄ Code (mockup 64a). An SVG's source is read the first time Code is chosen.
    pub fn show_code(&mut self, code: bool, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let Some(v) = s.library.files.viewer.as_mut() else {
            return;
        };
        v.code_view = code;
        let file = v.file;
        let need_source = code && matches!(v.content, Content::Image(_)) && v.source.is_none();
        cx.notify();
        if !need_source {
            return;
        }
        let sealed = match super::lib_files::sealed_of(s, file) {
            Ok(f) => f,
            Err(_) => return,
        };
        let task = cx.background_spawn(async move {
            super::lib_files::open_sealed(sealed).map(|b| String::from_utf8_lossy(&b).into_owned())
        });
        cx.spawn(async move |this, cx| {
            let r = task.await;
            this.update(cx, |this, cx| {
                if let (Ok(text), Some(v)) = (
                    r,
                    this.session()
                        .and_then(|s| s.library.files.viewer.as_mut())
                        .filter(|v| v.file == file),
                ) {
                    v.source = Some(text);
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// Wrap lines in the code view, kept for the next files (Settings › Library files).
    pub fn toggle_code_wrap(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let wrap = self
            .session()
            .map(|s| !s.prefs.library.code_wrap)
            .unwrap_or_default();
        self.update_prefs(|p| p.library.code_wrap = wrap, cx);
        let code = self
            .session()
            .and_then(|s| s.library.files.viewer.as_ref())
            .and_then(|v| v.code.clone());
        if let Some(st) = code {
            st.update(cx, |st, cx| st.set_soft_wrap(wrap, window, cx));
        }
        cx.notify();
    }

    /// The whole text to the clipboard.
    pub fn copy_code(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let Some(text) = s
            .library
            .files
            .viewer
            .as_ref()
            .and_then(text_of)
            .map(str::to_owned)
        else {
            return;
        };
        cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(text));
        s.toast = Some(tr("Copied").into());
        cx.notify();
    }

    /// Code, Split or Preview while editing (mockup 64c).
    pub fn edit_split(&mut self, split: Split, cx: &mut Context<Self>) {
        if let Some(v) = self.session().and_then(|s| s.library.files.viewer.as_mut()) {
            v.split = split;
        }
        cx.notify();
    }
}

/// 07/12/2026: an HTML page shown by the system's web view (WebView2, WKWebView) over the
/// viewer's body, styles and scripts included (the user's choice over Cleis' own rendering).
pub struct WebPage {
    pub file: cleis_core::PageId,
    pub page: cleis_webview::Page,
    pub place: cleis_webview::Place,
    pub shown: bool,
}

/// The web view takes this page: a system with one, a page it can hold, not refused before.
pub fn web_shows(s: &Session, text: &str) -> bool {
    cleis_webview::supported()
        && text.len() <= cleis_webview::MAX_HTML
        && !s.library.files.web_failed.get()
}

/// The part of the viewer the web view covers: measured each drawing (the web view follows it).
pub fn web_body(s: &Session, t: &Tokens) -> AnyElement {
    s.library.files.web_drawn.set(true);
    let place = s.library.files.web_place.clone();
    div()
        .id("viewer-web")
        .size_full()
        .bg(t.surface)
        .on_click(|_, _, cx| cx.stop_propagation())
        .child(gpui_kit::canvas(move |b, _, _| place.set(Some(b)), |_, _, _, _| {}).size_full())
        .test_support()
        .into_any_element()
}

impl CleisApp {
    /// The web view follows the viewer: made over it (it needs the window), moved with it,
    /// hidden under a menu or a dialog (it is drawn above the window), gone with it.
    pub fn ensure_viewer_web(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let dark = crate::theme::tokens(cx).mode == Mode::Dark;
        let Some(s) = self.session() else { return };
        let drawn = s.library.files.web_drawn.replace(false);
        let html = s
            .library
            .files
            .viewer
            .as_ref()
            .and_then(|v| match &v.content {
                Content::Text(t)
                    if drawn
                        && !v.code_view
                        && s.library
                            .nodes
                            .get(&v.file)
                            .and_then(|n| n.meta.file.as_ref())
                            .is_some_and(|i| code::rendering(&i.ext) == Some(Rendering::Html)) =>
                {
                    Some((v.file, t.clone()))
                }
                _ => None,
            });
        let Some((file, html)) = html else {
            s.library.files.web = None;
            s.library.files.web_making = None;
            return;
        };
        let Some(b) = s.library.files.web_place.get() else {
            cx.notify();
            return;
        };
        let place = cleis_webview::Place {
            x: f32::from(b.origin.x),
            y: f32::from(b.origin.y),
            w: f32::from(b.size.width),
            h: f32::from(b.size.height),
        };
        let covered = super::ctx::menu_open(s) || s.confirm.is_some();
        if s.library.files.web.as_ref().is_some_and(|w| w.file != file) {
            s.library.files.web = None;
        }
        // Made by a task, never here (inside the window's drawing: WebView2 pumps the window's
        // messages while it starts, and Cleis stopped at once, 07/12/2026).
        if s.library.files.web.is_none() && s.library.files.web_making != Some(file) {
            let Some(parent) = cleis_webview::Parent::of(window) else {
                s.library.files.web_failed.set(true);
                return;
            };
            s.library.files.web_making = Some(file);
            cx.spawn(async move |this, cx| {
                let made = cleis_webview::Page::new(
                    &parent,
                    &html,
                    place,
                    dark,
                    cleis_webview::open_in_browser,
                );
                this.update(cx, |this, cx| {
                    let Some(s) = this.session() else { return };
                    if s.library.files.web_making != Some(file) {
                        return;
                    }
                    s.library.files.web_making = None;
                    let still = s
                        .library
                        .files
                        .viewer
                        .as_ref()
                        .is_some_and(|v| v.file == file);
                    match made {
                        Ok(page) if still => {
                            s.library.files.web = Some(WebPage {
                                file,
                                page,
                                place,
                                shown: true,
                            })
                        }
                        Ok(_) => {}
                        Err(e) => {
                            // Cleis' own rendering instead, and why.
                            s.library.files.web_failed.set(true);
                            s.toast = Some(crate::trf!("Shown without its scripts: {}", e).into());
                        }
                    }
                    cx.notify();
                })
                .ok();
            })
            .detach();
            return;
        }
        if let Some(w) = s.library.files.web.as_mut() {
            if w.place != place {
                w.place = place;
                w.page.place(place);
            }
            if w.shown == covered {
                w.shown = !covered;
                w.page.show(!covered);
            }
        }
    }
}

impl CleisApp {
    /// 14/12/2026: the HTML preview windows of the page shown follow their web view: made
    /// over the window's page part once it is whole in the page (a task, D-222), placed again
    /// at each drawing, hidden while cut by the scrolling, under a menu, a dialog or the
    /// viewer, gone with the window. The page's scrolling draws again (`on_scroll`).
    pub fn ensure_inline_web(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let dark = crate::theme::tokens(cx).mode == Mode::Dark;
        let Some(s) = self.session() else { return };
        let drawn: std::collections::HashMap<_, _> =
            std::mem::take(&mut *s.library.files.inline_places.borrow_mut());
        s.library
            .files
            .inline_webs
            .retain(|k, w| drawn.get(k).is_some_and(|(f, _)| *f == w.file));
        if drawn.is_empty() {
            return;
        }
        let view = s.library.page_scroll.bounds();
        let covered = super::ctx::menu_open(s)
            || s.confirm.is_some()
            || s.library.files.viewer.is_some()
            || s.library.files.closing.is_some()
            || s.tab != crate::app::Tab::Library;
        // A side handle of the window stays Cleis' own (10 px at its left and right).
        const EDGE: f32 = 10.;
        for (bid, (file, b)) in drawn {
            let place = cleis_webview::Place {
                x: f32::from(b.origin.x) + EDGE,
                y: f32::from(b.origin.y),
                w: (f32::from(b.size.width) - 2. * EDGE).max(1.),
                h: f32::from(b.size.height),
            };
            let whole = b.origin.y >= view.origin.y
                && b.origin.y + b.size.height <= view.origin.y + view.size.height
                && b.size.height > px(1.);
            let show = whole && !covered;
            if let Some(w) = s.library.files.inline_webs.get_mut(&bid) {
                if w.place != place {
                    w.place = place;
                    w.page.place(place);
                }
                if w.shown != show {
                    w.shown = show;
                    w.page.show(show);
                    cx.notify();
                }
                continue;
            }
            if !show || s.library.files.inline_making.contains(&bid) {
                continue;
            }
            let Some(html) = super::lib_files::preview_text(s, file, cx) else {
                continue;
            };
            if html.len() > cleis_webview::MAX_HTML {
                continue;
            }
            let Some(parent) = cleis_webview::Parent::of(window) else {
                s.library.files.web_failed.set(true);
                return;
            };
            s.library.files.inline_making.insert(bid.clone());
            cx.spawn(async move |this, cx| {
                let made = cleis_webview::Page::new(
                    &parent,
                    &html,
                    place,
                    dark,
                    cleis_webview::open_in_browser,
                );
                this.update(cx, |this, cx| {
                    let Some(s) = this.session() else { return };
                    s.library.files.inline_making.remove(&bid);
                    match made {
                        Ok(page) => {
                            s.library.files.inline_webs.insert(
                                bid,
                                WebPage {
                                    file,
                                    page,
                                    place,
                                    shown: true,
                                },
                            );
                        }
                        Err(e) => {
                            s.library.files.web_failed.set(true);
                            s.toast = Some(crate::trf!("Shown without its scripts: {}", e).into());
                        }
                    }
                    cx.notify();
                })
                .ok();
            })
            .detach();
        }
    }
}

/// An HTML page drawn by Cleis itself (no web view: Linux, a page too large, or refused): its
/// head, styles and scripts left out; with scripts, a line says so and opens it in the
/// browser.
pub fn html_static(
    id: &str,
    text: &str,
    file: cleis_core::PageId,
    k: f32,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> AnyElement {
    let (body, scripts) = code::html_for_preview(text);
    let view = preview(id, Rendering::Html, &body, k, t);
    if !scripts {
        return view;
    }
    div()
        .size_full()
        .flex()
        .flex_col()
        .child(
            div()
                .id(SharedString::from(format!("{id}-scripts")))
                .flex_none()
                .h(px(34.))
                .px(px(14.))
                .flex()
                .items_center()
                .gap(px(10.))
                .border_b_1()
                .border_color(t.line)
                .text_size(TEXT_SM)
                .text_color(t.text_muted)
                .on_click(|_, _, cx| cx.stop_propagation())
                .child(icon("info", 13., t.text_faint))
                .child(div().flex_1().child(tr("Its scripts do not run here")))
                .child(
                    div()
                        .id(SharedString::from(format!("{id}-browser")))
                        .cursor_pointer()
                        .text_color(t.accent_text)
                        .hover(|d| d.underline())
                        .child(tr("Open in the browser"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.open_with_system(file, false, cx)
                        }))
                        .test_support(),
                ),
        )
        .child(div().flex_1().min_h_0().child(view))
        .into_any_element()
}

/// A rendering of `text`, scrolled, at reading width.
pub fn preview(id: &str, kind: Rendering, text: &str, k: f32, t: &Tokens) -> AnyElement {
    let view = match kind {
        Rendering::Html => {
            TextView::html(SharedString::from(format!("{id}-html")), text.to_owned())
        }
        _ => TextView::markdown(SharedString::from(format!("{id}-md")), text.to_owned()),
    }
    .selectable(true);
    div()
        .id(SharedString::from(id.to_owned()))
        .size_full()
        .overflow_y_scroll()
        .on_click(|_, _, cx| cx.stop_propagation())
        .child(
            div().w_full().flex().justify_center().child(
                div()
                    .w_full()
                    .max_w(px(760.))
                    .px(px(32.))
                    .py(px(28.))
                    .text_size(px(14.5 * k))
                    .text_color(t.text)
                    .child(view),
            ),
        )
        .test_support()
        .into_any_element()
}

/// The code view (mockup 64b): the editor, read only, and its status bar.
pub fn code_body(v: &Viewer, t: &Tokens, cx: &mut Context<CleisApp>) -> AnyElement {
    let Some(st) = &v.code else {
        return div()
            .text_color(t.text_muted)
            .child(tr("Opening…"))
            .into_any_element();
    };
    let at = st.read(cx).cursor_position();
    div()
        .id("viewer-code")
        .size_full()
        .flex()
        .flex_col()
        .on_click(|_, _, cx| cx.stop_propagation())
        .child(
            div()
                .flex_1()
                .min_h_0()
                .child(Editor::new(st).readonly(true).bordered(false).h_full()),
        )
        .child(status_bar(
            v.facts.as_ref(),
            Some((at.line, at.character)),
            t,
        ))
        .test_support()
        .into_any_element()
}

/// Ln, Col · Spaces: 4 · UTF-8 · LF, and the language (mockup 64b).
fn status_bar(f: Option<&Facts>, at: Option<(u32, u32)>, t: &Tokens) -> impl IntoElement {
    let mut bar = div()
        .h(px(28.))
        .flex_none()
        .flex()
        .items_center()
        .gap(px(16.))
        .px(px(14.))
        .border_t_1()
        .border_color(t.line)
        .text_size(TEXT_SM)
        .text_color(t.text_muted);
    if let Some((line, col)) = at {
        bar = bar.child(crate::trf!("Ln {}, Col {}", line + 1, col + 1));
    }
    if let Some(f) = f {
        let indent = if f.layout.tabs {
            tr("Tabs").to_owned()
        } else {
            crate::trf!("Spaces: {}", f.layout.width)
        };
        bar = bar
            .child(indent)
            .child("UTF-8")
            .child(if f.layout.crlf { "CRLF" } else { "LF" })
            .child(div().flex_1())
            .child(
                div()
                    .id("viewer-code-lang")
                    .px(px(7.))
                    .py(px(2.))
                    .rounded(RADIUS_SM)
                    .bg(t.surface_hover)
                    .text_color(t.text)
                    .child(f.label.clone()),
            );
    }
    bar
}

/// Editing a text (mockup 64c): the code alone, or beside its live rendering.
pub fn edit_body(
    v: &Viewer,
    st: &Entity<EditorState>,
    kind: Option<Rendering>,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> AnyElement {
    let editor = div()
        .id("viewer-edit-text")
        .flex_1()
        .min_w_0()
        .h_full()
        .on_click(|_, _, cx| cx.stop_propagation())
        .child(Editor::new(st).bordered(false).h_full())
        .test_support();
    let kind = kind.filter(|k| *k != Rendering::Svg);
    let Some(kind) = kind else {
        return div().size_full().flex().child(editor).into_any_element();
    };
    let text = st.read(cx).value().to_string();
    let live = || {
        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .bg(t.surface)
            .child(preview("viewer-live", kind, &text, 1., t))
    };
    // 07/12/2026: another split fades in.
    let key = format!("split-{}", v.split as u8);
    let el = match v.split {
        Split::Code => div().size_full().flex().child(editor),
        Split::Preview => div().size_full().flex().child(live()),
        Split::Split => div()
            .size_full()
            .flex()
            .child(editor)
            .child(div().w(px(1.)).h_full().bg(t.line))
            .child(live()),
    };
    crate::ui::fade_in(&key, el).into_any_element()
}

/// The bar's tools for a text (mockups 64a, 64b, 64c).
pub fn tools(
    v: &Viewer,
    ext: &str,
    editable: bool,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> Vec<AnyElement> {
    let mut out: Vec<AnyElement> = vec![];
    let kind = code::rendering(ext);
    if let Some(FileEdit::Text(_)) = &v.edit {
        if kind.is_some_and(|k| k != Rendering::Svg) {
            let at = match v.split {
                Split::Code => 0,
                Split::Split => 1,
                Split::Preview => 2,
            };
            let opts = [
                (tr("Code"), Split::Code),
                (tr("Split"), Split::Split),
                (tr("Preview"), Split::Preview),
            ]
            .into_iter()
            .enumerate()
            .map(|(i, (label, split))| {
                seg_option(SharedString::from(format!("viewer-split-{i}")), t, i == at)
                    .child(label)
                    .on_click(cx.listener(move |this, _, _, cx| this.edit_split(split, cx)))
                    .test_support()
                    .into_any_element()
            })
            .collect();
            out.push(
                div()
                    .flex()
                    .child(slide_seg("viewer-split", t, at, opts))
                    .into_any_element(),
            );
        }
        return out;
    }
    if kind.is_some() {
        let at = usize::from(v.code_view);
        let opts = [(tr("Preview"), "eye", false), (tr("Code"), "code", true)]
            .into_iter()
            .enumerate()
            .map(|(i, (label, ico, code))| {
                seg_option(SharedString::from(format!("viewer-mode-{i}")), t, i == at)
                    .gap(px(5.))
                    .child(icon(
                        ico,
                        13.,
                        if i == at { t.accent_text } else { t.text_muted },
                    ))
                    .child(label)
                    .on_click(cx.listener(move |this, _, _, cx| this.show_code(code, cx)))
                    .test_support()
                    .into_any_element()
            })
            .collect();
        out.push(
            div()
                .flex()
                .child(slide_seg("viewer-mode", t, at, opts))
                .into_any_element(),
        );
    }
    if code_shown(v, ext) {
        out.push(
            icon_button("viewer-wrap", t, "wrap", false)
                .tooltip(tip(tr("Wrap lines")))
                .on_click(cx.listener(|this, _, window, cx| this.toggle_code_wrap(window, cx)))
                .test_support()
                .into_any_element(),
        );
        out.push(
            icon_button("viewer-copy-all", t, "copy", false)
                .tooltip(tip(tr("Copy all")))
                .on_click(cx.listener(|this, _, _, cx| this.copy_code(cx)))
                .test_support()
                .into_any_element(),
        );
    }
    if editable && kind != Some(Rendering::Svg) {
        out.push(
            button("viewer-edit", t, BtnKind::Default, true)
                .child(icon("pen", 13., t.text_muted))
                .child(tr("Edit"))
                .tooltip(tip(tr("Edit (Ctrl+E)")))
                .on_click(cx.listener(|this, _, window, cx| this.edit_file(window, cx)))
                .test_support()
                .into_any_element(),
        );
    }
    out
}
