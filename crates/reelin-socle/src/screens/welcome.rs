//! Screen 03 — First launch of an organization: its server's address and invitation code, then
//! how this computer opens the vault.

use super::unlock::{logo, stage};
use crate::app::{Phase, SocleApp};
use crate::i18n::tr;
use crate::theme::*;
use crate::ui::*;
use gpui_kit::TestSupportExt;
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, Div, SharedString, Window, div, px};

fn tip(
    text: &'static str,
) -> impl Fn(&mut Window, &mut gpui_kit::App) -> gpui_kit::AnyView + 'static {
    move |window, cx| {
        gpui_kit::component::tooltip::Tooltip::new(crate::i18n::tr_dynamic(text)).build(window, cx)
    }
}

/// Mockup 35i: how this computer will open the vault.
fn opening_choice(
    now: crate::opening::Mode,
    t: &Tokens,
    cx: &mut Context<SocleApp>,
) -> impl IntoElement {
    use crate::opening::Mode;
    let hello_ok = crate::opening::hello_available();
    let mut seg = div()
        .flex()
        .flex_none()
        .p(px(2.))
        .gap(px(2.))
        .bg(t.bg)
        .border_1()
        .border_color(t.line_strong)
        .rounded(RADIUS_MD);
    let mut modes = vec![
        (Mode::Password, "Password", None),
        (
            Mode::Pin,
            "PIN",
            Some("Digits only, on this computer; the recovery key after too many wrong tries"),
        ),
    ];
    if let Some(name) = crate::opening::hello_name() {
        modes.push((Mode::Hello, name, Some(crate::opening::hello_tip(hello_ok))));
    }
    modes.push((
        Mode::Nothing,
        "Nothing",
        Some(crate::opening::nothing_tip()),
    ));
    let chosen = modes.iter().position(|(m, ..)| *m == now).unwrap_or(0);
    for (mode, label, why) in modes {
        let on = now == mode;
        let allowed = mode != Mode::Hello || hello_ok;
        seg = seg.child(
            div()
                .id(SharedString::from(format!("first-opening-{mode:?}")))
                .h(px(24.))
                .px(px(10.))
                .flex()
                .items_center()
                .rounded(RADIUS_SM)
                .font_weight(W_MEDIUM)
                .when(on, |d| d.text_color(t.accent_text))
                .when(!on, |d| d.text_color(t.text_muted))
                .when(allowed, |d| d.cursor_pointer())
                .when(!allowed, |d| d.opacity(0.45))
                .child(tr(label))
                .when_some(why, |d, w| d.tooltip(tip(tr(w))))
                .when(allowed, |d| {
                    d.on_click(cx.listener(move |this, _, window, cx| {
                        if let Phase::Welcome(w) = &mut this.phase {
                            w.opening = mode;
                            w.error = None;
                            if mode == Mode::Pin {
                                window.focus(&w.pin.focus, cx);
                            }
                        }
                        cx.notify();
                    }))
                })
                .test_support(),
        );
    }
    // The choices go under the label when both do not fit on one line (longer labels in French).
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap_x(px(12.))
        .gap_y(px(10.))
        // Its own width, never squeezed: with a basis of 0 (flex_1) the line always "fits" and the
        // label was cut to a few letters a line (Mac, French, 07/12/2026); grown to fill the line.
        .child(
            div()
                .flex_grow(1.)
                .flex_shrink_0()
                .whitespace_nowrap()
                .child(tr("Unlock Cleis with")),
        )
        // The highlight slides to the way chosen (D-161).
        .child(crate::ui::slide_under("first-opening", t, chosen, seg))
}

/// One option of the first screen (mockups 40): radio, name, icon, and what it holds. A card
/// that can be chosen takes the click and the hover on its whole surface; once chosen, only its
/// head does, so the boxes and buttons it holds work as such.
fn option(
    id: &'static str,
    t: &Tokens,
    (active, clickable): (bool, bool),
    (title, tip_text, ico): (&str, &'static str, &str),
    extra: Option<AnyElement>,
    on_head: impl Fn(&mut SocleApp, &mut Window, &mut Context<SocleApp>) + 'static,
    cx: &mut Context<SocleApp>,
) -> impl IntoElement {
    let line = if active { t.accent_text } else { t.line_strong };
    let whole = clickable && !active;
    let on_head = std::rc::Rc::new(on_head);
    let on_card = on_head.clone();
    div()
        .id(SharedString::from(format!("{id}-card")))
        .flex()
        .flex_col()
        .rounded(RADIUS_LG)
        .border_1()
        .border_color(line)
        .bg(t.surface_raised)
        // "Sign in" in the middle does nothing by itself (its providers do): no hover there.
        .when(whole, |d| {
            d.cursor_pointer()
                .hover(|d| d.bg(t.surface_hover))
                .on_click(cx.listener(move |this, _, window, cx| on_card(this, window, cx)))
        })
        .child(
            div()
                .id(id)
                .flex()
                .gap(px(12.))
                .items_center()
                .px(px(16.))
                .py(px(12.))
                .rounded(RADIUS_LG)
                .when(clickable, |d| d.cursor_pointer())
                .tooltip(tip(tr(tip_text)))
                .child(
                    div()
                        .size(px(16.))
                        .rounded_full()
                        .border(px(if active { 5. } else { 1.5 }))
                        .border_color(if active { t.accent_text } else { t.text_faint }),
                )
                .child(
                    div()
                        .flex_1()
                        .font_weight(W_MEDIUM)
                        .child(crate::i18n::tr_owned(title)),
                )
                .child(
                    div()
                        .size(px(32.))
                        .rounded(RADIUS_LG)
                        .bg(t.surface_active)
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(icon(ico, 16., t.text)),
                )
                .when(clickable && active, |d| {
                    d.on_click(cx.listener(move |this, _, window, cx| on_head(this, window, cx)))
                })
                .test_support(),
        )
        .when_some(extra, |d, e| {
            d.child(div().px(px(16.)).pb(px(16.)).pl(px(44.)).child(e))
        })
        .test_support()
}
/// The first screen of an organization in Reelin: its server and invitation code, then how
/// this computer opens the vault (mockups 40).
pub fn render(
    app: &mut SocleApp,
    window: &mut Window,
    cx: &mut Context<SocleApp>,
) -> impl IntoElement {
    let t = app.tokens(cx).clone();
    let Phase::Welcome(w) = &app.phase else {
        unreachable!()
    };
    if w.usual.is_some() && w.join.error.is_none() {
        return stage(&t, usual_password(w, &t, cx));
    }
    let options = div().flex().flex_col().gap(px(12.)).child(option(
        "org-server",
        &t,
        (true, true),
        (
            "Join an organization",
            "Shared spaces, on top of your personal vault",
            "server",
        ),
        Some(super::org::join_fields(&w.join, &t, cx).into_any_element()),
        |_: &mut SocleApp, _: &mut Window, _: &mut Context<SocleApp>| {},
        cx,
    ));
    // How the vault opens appears once the invitation is checked.
    let ready = w.join.info.is_some();
    let below: Option<AnyElement> = ready.then(|| {
        crate::ui::page_in("welcome-below", create_here(w, &t, window, cx)).into_any_element()
    });
    let card = div()
        .w(px(460.))
        .flex()
        .flex_col()
        .gap(px(16.))
        .child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(12.))
                .child(logo(&t, 40.))
                .child(
                    div()
                        .text_size(TEXT_XL)
                        .line_height(px(26.))
                        .font_weight(W_STRONG)
                        .child(tr("Welcome to Cleis")),
                ),
        )
        .child(options)
        .when_some(below, |d, b| d.child(b));
    stage(&t, card)
}

/// An organization added from Settings: like the unlock screen, the usual password alone.
fn usual_password(w: &crate::app::Welcome, t: &Tokens, cx: &mut Context<SocleApp>) -> Div {
    let ready = w.join.info.is_some() && !w.busy;
    let title = match w.join.info.as_ref() {
        Some(i) => crate::trf!("Open {}", i.org),
        None => tr("Checking the invitation…").into(),
    };
    div()
        .w(px(320.))
        .flex()
        .flex_col()
        .gap(px(16.))
        .child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(12.))
                .child(logo(t, 40.))
                .child(
                    div()
                        .text_size(TEXT_XL)
                        .line_height(px(26.))
                        .font_weight(W_STRONG)
                        .child(title),
                ),
        )
        .child(
            div()
                .id("usual-password-field")
                .tooltip(tip(
                    "The password you already open Reelin with on this computer",
                ))
                .child(field(
                    t,
                    "Your usual password",
                    Input::new(&w.password).id("usual-password").mask_toggle(),
                )),
        )
        .when_some(
            w.error.clone().map(|e| crate::i18n::tr_dynamic(&e)),
            |d, e| d.child(div().text_size(TEXT_SM).text_color(t.danger_text).child(e)),
        )
        .child(
            button("open-added", t, BtnKind::Primary, false)
                .h(px(32.))
                .w_full()
                .when(!ready, |b| b.opacity(0.6))
                .child(if w.busy { tr("Joining…") } else { tr("Open") })
                .on_click(cx.listener(|this, _, window, cx| this.create_vault(window, cx)))
                .test_support(),
        )
}

/// Under the options once one is chosen (mockups 40, 40b): how this computer opens the vault,
/// then Create vault.
fn create_here(
    w: &crate::app::Welcome,
    t: &Tokens,
    window: &Window,
    cx: &mut Context<SocleApp>,
) -> Div {
    let busy = w.busy;
    div()
        .flex()
        .flex_col()
        .gap(px(16.))
        .child(
            section(t)
                .child(opening_choice(w.opening, t, cx))
                // Mockup 37h: the PIN's boxes, then the same again.
                .when(w.opening == crate::opening::Mode::Pin, |d| {
                    let get: super::pin::Get = |app| match &mut app.phase {
                        Phase::Welcome(w) => Some(&mut w.pin),
                        _ => None,
                    };
                    let get2: super::pin::Get = |app| match &mut app.phase {
                        Phase::Welcome(w) => Some(&mut w.pin_confirm),
                        _ => None,
                    };
                    let next: super::pin::Done = |app, window, cx| {
                        if let Phase::Welcome(w) = &app.phase {
                            window.focus(&w.pin_confirm.focus, cx);
                        }
                    };
                    let done: super::pin::Done = |app, window, cx| app.create_vault(window, cx);
                    d.child(super::pin::boxes(
                        "first-pin",
                        &w.pin,
                        t,
                        window,
                        get,
                        next,
                        cx,
                    ))
                    .child(
                        div()
                            .id("first-pin-confirm-label")
                            .flex()
                            .justify_center()
                            .text_size(TEXT_SM)
                            .text_color(t.text_muted)
                            .child(tr("Confirm"))
                            .tooltip(tip(tr("Typed a second time to confirm"))),
                    )
                    .child(super::pin::boxes(
                        "first-pin-confirm",
                        &w.pin_confirm,
                        t,
                        window,
                        get2,
                        done,
                        cx,
                    ))
                })
                .when(w.opening == crate::opening::Mode::Password, |d| {
                    d.child(field(
                        t,
                        "Password",
                        Input::new(&w.password).id("new-password").mask_toggle(),
                    ))
                    .child(field(
                        t,
                        "Confirm",
                        Input::new(&w.confirm).id("confirm-password").mask_toggle(),
                    ))
                })
                .when_some(
                    w.error.clone().map(|e| crate::i18n::tr_dynamic(&e)),
                    |d, e| d.child(div().text_size(TEXT_SM).text_color(t.danger_text).child(e)),
                ),
        )
        // D-211: where the vault goes, on the row of Create vault (no height added).
        .child(
            div()
                .flex()
                .items_center()
                .justify_end()
                .gap(px(12.))
                .child(
                    button("create", t, BtnKind::Primary, false)
                        .when(busy, |b| b.opacity(0.6))
                        .tooltip(tip(tr(
                            "A recovery key is shown next: it opens the vault on another computer",
                        )))
                        .child(if busy {
                            tr("Creating…")
                        } else {
                            tr("Create vault")
                        })
                        .on_click(cx.listener(|this, _, window, cx| this.create_vault(window, cx)))
                        .test_support(),
                ),
        )
}
