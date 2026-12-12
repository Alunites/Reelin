//! Vault inspector (screen 01): the selected item, edited in place. Details (fields,
//! subscription) and History (earlier passwords, dates).

use crate::app::{CleisApp, Session};
use crate::editor::{EntryEditor, Extra, Menu};
use crate::format::subscription_chip;
use crate::i18n::tr;
use crate::theme::*;
use crate::ui::*;
use cleis_core::edit::{Field, SUBSCRIPTIONS};
use cleis_core::totp::Totp;
use cleis_core::{Entry, Subscription};
use gpui_kit::TestSupportExt;
use gpui_kit::component::Sizable;
use gpui_kit::component::input::Textarea;
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, Div, Hsla, SharedString, div, px};

fn tip(
    text: &'static str,
) -> impl Fn(&mut gpui_kit::Window, &mut gpui_kit::App) -> gpui_kit::AnyView + 'static {
    move |window, cx| {
        gpui_kit::component::tooltip::Tooltip::new(crate::i18n::tr_dynamic(text)).build(window, cx)
    }
}

/// Strength bars under the password (charter: four bars).
pub fn strength(t: &Tokens, password: &str) -> Div {
    let bits = cleis_core::generator::entropy_bits(password);
    let level = if password.is_empty() {
        0
    } else if bits >= 90. {
        4
    } else if bits >= 70. {
        3
    } else if bits >= 50. {
        2
    } else {
        1
    };
    let color: Hsla = match level {
        4 | 3 => t.success_text,
        2 => t.warning_text,
        _ => t.danger_text,
    };
    let mut bars = div().flex().gap(px(3.));
    for i in 0..4 {
        bars = bars.child(div().flex_1().h(px(3.)).rounded(px(2.)).bg(if i < level {
            color
        } else {
            t.line_strong
        }));
    }
    bars
}

/// A field's box, with a red border and its message when the value was refused.
fn boxed(t: &Tokens, ed: &EntryEditor, f: Field, input: impl IntoElement) -> Div {
    let err = ed.errors.get(&f).cloned();
    // `min_w_0`: in a row the message wraps inside the panel instead of widening it.
    div()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(px(4.))
        .child(
            div()
                .rounded(RADIUS_MD)
                .when(err.is_some(), |d| d.border_1().border_color(t.danger_text))
                .child(input),
        )
        .when_some(err, |d, e| {
            d.child(div().text_size(TEXT_SM).text_color(t.danger_text).child(e))
        })
}

pub fn render(s: &Session, e: &Entry, t: &Tokens, cx: &mut Context<CleisApp>) -> Div {
    let Some(ed) = s.editor.as_ref().filter(|ed| ed.entry == e.id) else {
        return div()
            .w(crate::ui::panel_width(s, "vault-inspector", INSPECTOR_W))
            .flex_none()
            .h_full()
            .map(|d| crate::ui::side_bg(d, "vault-insp", s, t));
    };
    let id = e.id;
    let now = cleis_core::now();
    let space = s
        .spaces
        .iter()
        .find(|sp| sp.id == e.space)
        .map(|sp| crate::i18n::space(&sp.name))
        .unwrap_or_default();
    let copy = |key: &str, value: String, what: &'static str, cx: &mut Context<CleisApp>| {
        icon_button(SharedString::from(format!("{key}-{id}")), t, "copy", true)
            .tooltip(tip(tr("Copy")))
            .on_click(cx.listener(move |this, _, _, cx| this.copy_of(id, value.clone(), what, cx)))
    };
    let input = |f: Field| ed.inputs.get(&f).cloned();

    // Header: icon, editable name, space, favorite, menu.
    let name_state = input(Field::Name);
    let name_box = input(Field::Name).map(|st| {
        Input::new(&st)
            .id("edit-name")
            .appearance(false)
            .text_size(TEXT_LG)
            .line_height(px(20.))
            .font_weight(W_MEDIUM)
    });
    let more_open = ed.menu == Some(Menu::More);
    let more_menu = menu_box(t)
        .top(px(30.))
        .right_0()
        .child(
            menu_item("menu-duplicate", t, Some("copy"), tr("Duplicate"), false)
                .on_click(cx.listener(move |this, _, _, cx| this.duplicate_entry(id, cx)))
                .test_support(),
        )
        // Mockup 71d: a contact linked from here (its Linked tab then shows).
        .child(
            menu_item(
                "menu-link-contact",
                t,
                Some("link"),
                tr("Link a contact…"),
                false,
            )
            .on_click(cx.listener(|this, _, _, cx| this.open_link_contact(cx)))
            .test_support(),
        )
        .children(
            s.spaces
                .iter()
                .filter(|sp| sp.id != e.space && !sp.for_contacts)
                // Audit L-2: an organization's item does not leave the organization.
                .filter(|sp| {
                    let key = |id| s.org_of(id).map(|o| o.m.key());
                    !s.is_org_space(e.space) || key(sp.id) == key(e.space)
                })
                .map(|sp| {
                    let to = sp.id;
                    menu_item(
                        format!("menu-move-{}", sp.id),
                        t,
                        Some("folder"),
                        crate::trf!("Move to {}", sp.name),
                        false,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| this.move_entry(id, to, cx)))
                    .test_support()
                }),
        )
        .child(div().h(px(1.)).my(px(4.)).bg(t.line))
        .child(
            menu_item("menu-trash", t, Some("trash"), tr("Move to trash"), true)
                .on_click(cx.listener(move |this, _, _, cx| this.trash_entry(id, cx)))
                .test_support(),
        );
    let head = div()
        .p(px(12.))
        .pb(px(8.))
        .flex()
        .items_center()
        .gap(px(8.))
        .child(site_icon(t, e.name.chars().next().unwrap_or('?'), 32.))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                // D-183: a name longer than the field is read whole in its tooltip (a box
                // being typed in cannot end with « … »).
                .when_some(name_box, |d, b| {
                    let full = e.name.clone();
                    // Audit of 09/12 (point 13): out of the box, the name is text that ends
                    // with « … »; a click puts the keyboard in the box.
                    let shown = (!ed.name_typing).then(|| {
                        let st = name_state.clone();
                        div()
                            .id("edit-name-text")
                            .absolute()
                            .inset_0()
                            .flex()
                            .items_center()
                            .bg(t.surface)
                            .text_size(TEXT_LG)
                            .line_height(px(20.))
                            .font_weight(W_MEDIUM)
                            .cursor_text()
                            .child(div().min_w_0().truncate().child(full.clone()))
                            .on_click(cx.listener(move |_, _, window, cx| {
                                if let Some(st) = &st {
                                    st.update(cx, |i, cx| i.focus(window, cx));
                                }
                            }))
                    });
                    d.child(
                        div()
                            .id("edit-name-tip")
                            .relative()
                            .child(boxed(t, ed, Field::Name, b))
                            .children(shown)
                            .when(full.chars().count() > 22, |d| {
                                d.tooltip(crate::ui::tip(full))
                            }),
                    )
                })
                .child(
                    div()
                        .text_size(TEXT_SM)
                        .text_color(t.text_muted)
                        .truncate()
                        .child(space),
                ),
        )
        .child(
            icon_button(
                "fav",
                t,
                if e.favorite { "starFill" } else { "star" },
                false,
            )
            .tooltip(tip(tr("Favorite")))
            .when(e.favorite, |d| d.text_color(t.warning_text))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.update_entry(id, |e| e.favorite = !e.favorite, cx)
            }))
            .test_support(),
        )
        .child(
            div()
                .relative()
                .child(
                    icon_button("more", t, "more", false)
                        .tooltip(tip(tr("More")))
                        .on_click(cx.listener(|this, _, _, cx| this.toggle_menu(Menu::More, cx)))
                        .test_support(),
                )
                .when(more_open, |d| {
                    d.child(gpui_kit::deferred(crate::ui::drop_in(more_menu)))
                }),
        )
        .child(
            icon_button("close-inspector", t, "x", false)
                .tooltip(tip(tr("Close")))
                .on_click(cx.listener(|this, _, _, cx| this.deselect(cx)))
                .test_support(),
        );

    let tab = |label: &'static str, on: bool, cx: &mut Context<CleisApp>| {
        div()
            .id(SharedString::from(format!("insp-{label}")))
            .h(px(32.))
            .px(px(8.))
            .flex()
            .items_center()
            .font_weight(W_MEDIUM)
            .cursor_pointer()
            .when(on, |d| {
                d.border_b_2()
                    .border_color(t.accent_text)
                    .text_color(t.accent_text)
            })
            .when(!on, |d| d.text_color(t.text_muted))
            .child(crate::i18n::tr_owned(label))
            .on_click(cx.listener(move |this, _, _, cx| {
                if let Some(s) = this.session() {
                    s.history_tab = label == "History";
                    s.linked_tab = label == "Linked";
                }
                cx.notify();
            }))
            .test_support()
    };
    // Mockup 71d (D-239): Linked only when the item is linked somewhere (or a contact is being
    // chosen for it).
    let links = links_of(s, e.id);
    let show_linked = links.0.len() + links.1.len() > 0 || s.link_contact_menu;
    let on_linked = s.linked_tab && show_linked && !s.history_tab;
    let tabs = div()
        .flex()
        .gap(px(2.))
        .px(px(12.))
        .border_b_1()
        .border_color(t.line)
        .child(tab("Details", !s.history_tab && !on_linked, cx))
        .when(show_linked, |d| d.child(tab("Linked", on_linked, cx)))
        .child(tab("History", s.history_tab, cx));

    let body = if s.history_tab {
        history(s, e, t, cx).into_any_element()
    } else if on_linked {
        linked(s, e, links, t, cx).into_any_element()
    } else {
        details(s, ed, e, t, now, &copy, cx).into_any_element()
    };

    div()
        .w(crate::ui::panel_width(s, "vault-inspector", INSPECTOR_W))
        .flex_none()
        .h_full()
        .map(|d| crate::ui::side_bg(d, "vault-insp", s, t))
        .border_l_1()
        .border_color(t.line)
        .flex()
        .flex_col()
        .child(head)
        .child(tabs)
        .child(crate::scroll::area(
            "inspector-body",
            &s.scrolls,
            div()
                .id("inspector-body")
                .flex_1()
                .overflow_y_scroll()
                .p(px(12.))
                .flex()
                .flex_col()
                .gap(px(12.))
                .child(body),
            t,
            cx,
        ))
}

type CopyBtn<'a> =
    dyn Fn(&str, String, &'static str, &mut Context<CleisApp>) -> gpui_kit::Stateful<Div> + 'a;

fn details(
    s: &Session,
    ed: &EntryEditor,
    e: &Entry,
    t: &Tokens,
    now: i64,
    copy: &CopyBtn,
    cx: &mut Context<CleisApp>,
) -> Div {
    let id = e.id;
    let input = |f: Field| ed.inputs.get(&f).cloned();
    let mut d = div().flex().flex_col().gap(px(12.));

    if let Some(st) = input(Field::Website) {
        let url = e.urls.first().map(|w| {
            if w.contains("://") {
                w.clone()
            } else {
                format!("https://{w}")
            }
        });
        let inp = Input::new(&st).id("edit-website").when_some(url, |i, url| {
            i.suffix(
                icon_button("open", t, "external", true)
                    .tooltip(tip(tr("Open website")))
                    .on_click(cx.listener(move |_, _, _, cx| cx.open_url(&url))),
            )
        });
        d = d.child(field(t, tr("Website"), boxed(t, ed, Field::Website, inp)));
    }
    if let Some(st) = input(Field::Username) {
        let inp = Input::new(&st).id("edit-username").suffix(copy(
            "iu",
            e.username.clone(),
            "Username",
            cx,
        ));
        d = d.child(field(t, tr("Username"), boxed(t, ed, Field::Username, inp)));
    }
    // D-113 (mockup 50b): signed in with another account, the label in the password's place.
    let signed_elsewhere = e.sign_in.is_some();
    if signed_elsewhere {
        d = d.child(super::sign_in::sign_field(s, ed, e, t, cx));
    }
    if let Some(st) = input(Field::Password).filter(|_| !signed_elsewhere) {
        let actions = div()
            .flex()
            .child(
                icon_button("reveal", t, "eye", true)
                    .tooltip(tip(tr("Show")))
                    .on_click(cx.listener(|this, _, window, cx| {
                        let r = this.session().map(|s| !s.reveal).unwrap_or(false);
                        this.set_reveal(r, window, cx);
                    }))
                    .test_support(),
            )
            // D-184: no Generate button: a new password goes through the card (right-click ›
            // Generate a password, or Health › Change).
            .child(copy("ip", e.password.clone(), "Password", cx));
        let inp = Input::new(&st).id("edit-password").suffix(actions);
        // Mockup 37o: a right-click on the box opens its menu, in the charter's style (caught
        // before the box, whose own menu is the system's).
        let target = super::ctx::CtxTarget::PasswordField(id);
        let open = cx.listener(move |this, ev: &gpui_kit::MouseDownEvent, window, cx| {
            if ev.button == gpui_kit::MouseButton::Right {
                cx.stop_propagation();
                this.open_ctx(target, ev.position, window, cx);
            }
        });
        // Health's "Change" (D-140, 30/11/2026): the item opens here, a new password proposed
        // under its box; nothing changes before Apply.
        let change = s
            .health
            .change
            .as_ref()
            .filter(|(x, _)| *x == id)
            .map(|(_, f)| f.clone());
        d = d.child(
            div()
                .id("password-box")
                .relative()
                .capture_any_mouse_down(open)
                .child(
                    field(t, tr("Password"), boxed(t, ed, Field::Password, inp))
                        .child(strength(t, &e.password)),
                )
                .when_some(change, |d, f| {
                    d.child(super::health::change_card(e, &f, s.reveal, t, cx))
                })
                .test_support(),
        );
        d = d.child(super::sign_in::sign_field(s, ed, e, t, cx));
    }

    // D-119 (mockups 52a–52c): the other fields only when they hold something or were just
    // added, between Sign in and Notes.
    // 2FA: the current code, or the box for its key.
    let totp_key = Input::new(&ed.totp).id("edit-totp");
    d = d.when(ed.shows(e, &Extra::Totp), |d| {
        d.child(match (&e.totp, ed.editing_totp) {
            (Some(totp), false) => {
                let code = totp.code_at(now);
                field(
                    t,
                    "2FA code",
                    value_box(t)
                        .h(px(36.))
                        .child(div().flex_1().child(totp_view(t, totp, now)))
                        .child(copy("it", code, "Code", cx))
                        .child(
                            icon_button("edit-totp-key", t, "key", true)
                                .tooltip(tip(tr("Change the 2FA key")))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    if let Some(s) = this.session()
                                        && let Some(ed) = s.editor.as_mut()
                                    {
                                        ed.editing_totp = true;
                                    }
                                    cx.notify();
                                }))
                                .test_support(),
                        ),
                )
            }
            _ => field(t, tr("2FA key"), boxed(t, ed, Field::Totp, totp_key)),
        })
    });

    // D-102 (mockups 47f, 47g): the account's recovery keys.
    if ed.shows(e, &Extra::Recovery) {
        d = d.child(recovery_section(s, e, ed, t, cx));
    }
    // D-119 (mockup 52c): the product keys.
    if ed.shows(e, &Extra::LicenseKeys) {
        d = d.child(license_section(s, e, ed, t, cx));
    }

    // Subscriptions (D-121, mockups 53a, 53b): one block each; their yearly cost added up
    // below when there are several.
    if ed.shows(e, &Extra::Subscription) {
        let plans = e.plans();
        let several = plans.len() > 1;
        for (i, p) in plans.iter().enumerate() {
            d = d.child(plan_block(s, ed, e, i as u8, p, several, t, cx));
        }
        if several && let Some((sum, cur)) = e.yearly_cents_total() {
            d = d.child(
                div()
                    .id("plans-total")
                    .flex()
                    .px(px(12.))
                    .text_size(TEXT_SM)
                    .child(
                        div()
                            .flex_1()
                            .text_color(t.text_muted)
                            .child(tr("Yearly cost, all subscriptions")),
                    )
                    .child(
                        div()
                            .font_weight(W_MEDIUM)
                            .child(crate::format::money_cents(sum, &cur)),
                    )
                    .test_support(),
            );
        }
    }
    for (c, st) in ed
        .custom
        .iter()
        .filter(|(c, _)| ed.shows(e, &Extra::Custom(c.id.clone())))
    {
        let err = ed.custom_errors.get(&c.id).cloned();
        let date = matches!(c.kind, cleis_core::column::ColumnKind::Date);
        let target = super::calendar::CalTarget::Custom(c.id.clone());
        let open = s.calendar.as_ref().filter(|x| date && x.target == target);
        let mut inp = Input::new(st).id(SharedString::from(format!("custom-{}", c.id.0)));
        if date {
            inp = inp.suffix(super::calendar::open_button(
                format!("cal-open-{}", c.id.0),
                target,
                t,
                cx,
            ));
        }
        let cal =
            open.map(|x| super::calendar::popup(super::calendar::render(s, x, t, cx), CONTROL_MD));
        d = d.child(field(
            t,
            &c.name,
            div()
                .relative()
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(
                    div()
                        .rounded(RADIUS_MD)
                        .when(err.is_some(), |d| d.border_1().border_color(t.danger_text))
                        .child(inp),
                )
                .children(cal)
                .when_some(err, |d, e| {
                    d.child(div().text_size(TEXT_SM).text_color(t.danger_text).child(e))
                }),
        ));
    }
    d = d.child(field(t, tr("Notes"), Textarea::new(&ed.notes)));
    if s.may(e.space, cleis_core::org::Perm::Edit) {
        d = d.child(add_field(ed, e, t, cx));
    }
    d.child(
        div()
            .text_size(TEXT_SM)
            .text_color(t.text_faint)
            .child(crate::trf!("Edited {}", crate::format::date(e.updated))),
    )
}

/// One subscription (mockups 52c, 53a, 53b): its name once there are several, its state, price
/// and period, licenses, yearly cost and renewal. `n` 0 is the item's own fields.
#[allow(clippy::too_many_arguments)]
fn plan_block(
    s: &Session,
    ed: &EntryEditor,
    e: &Entry,
    n: u8,
    p: &cleis_core::entry::Plan,
    several: bool,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> AnyElement {
    let id = e.id;
    let edit = s.may(e.space, cleis_core::org::Perm::Edit);
    let (price_f, lic_f, ren_f) = if n == 0 {
        (Field::Price, Field::Licenses, Field::Renewal)
    } else {
        (
            Field::PlanPrice(n),
            Field::PlanLicenses(n),
            Field::PlanRenewal(n),
        )
    };
    let input = |f: Field| ed.inputs.get(&f).cloned();
    let status = p.status_on(cleis_core::entry::today_days());
    let sub_open = ed.menu == Some(Menu::Subscription(n));
    let chip_el =
        subscription_chip(t, status).unwrap_or_else(|| chip(t, Tone::Neutral, tr("None"), false));
    let sub_menu = menu_box(t)
        .top(px(26.))
        .right_0()
        .children(SUBSCRIPTIONS.iter().map(|st| {
            let st = *st;
            let label = match st {
                Subscription::None => "None",
                Subscription::Active => "Active",
                Subscription::Free => "Free",
                Subscription::RenewSoon => "Renew soon",
                Subscription::Pending => "Pending",
                Subscription::Off => "Off",
            };
            let sid = if n == 0 {
                format!("sub-{label}")
            } else {
                format!("sub-{n}-{label}")
            };
            menu_item(sid, t, None, label, false)
                .when(st == status, |d| d.text_color(t.accent_text))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.update_entry(
                        id,
                        |e| {
                            e.with_plan(usize::from(n), |p| p.subscription = st);
                        },
                        cx,
                    );
                    this.toggle_menu(Menu::Subscription(n), cx);
                }))
                .test_support()
        }));
    let kv = |label: &str, f: Field, cx: &mut Context<CleisApp>| -> AnyElement {
        match input(f) {
            // Label level with the box, even when a message opens below it.
            Some(st) => div()
                .flex()
                .items_start()
                .gap(px(8.))
                .text_size(TEXT_SM)
                .child(
                    div()
                        .w(px(96.))
                        .h(CONTROL_SM)
                        .flex()
                        .items_center()
                        .text_color(t.text_muted)
                        .child(crate::i18n::tr_owned(label)),
                )
                .child({
                    let target = super::calendar::CalTarget::Field(f);
                    let date = matches!(f, Field::Renewal | Field::PlanRenewal(_));
                    let open = s.calendar.as_ref().filter(|c| date && c.target == target);
                    let box_id = if n == 0 {
                        format!("edit-{label}")
                    } else {
                        format!("edit-{label}-{n}")
                    };
                    let mut inp = Input::new(&st).id(SharedString::from(box_id)).small();
                    if date {
                        let cal_id = if n == 0 {
                            "cal-open-renewal".to_owned()
                        } else {
                            format!("cal-open-renewal-{n}")
                        };
                        inp = inp.suffix(super::calendar::open_button(cal_id, target, t, cx));
                    }
                    // Mockup 48h: the billing period, a text button at the right end of the
                    // box (no background), month and year in turn.
                    if matches!(f, Field::Price | Field::PlanPrice(_))
                        && let Some(pr) = p.price.as_ref()
                    {
                        let (per, next) = cleis_core::edit::period_label(pr.period);
                        let other = if next == cleis_core::money::Period::Year {
                            "Billed per month · click for yearly"
                        } else {
                            "Billed per year · click for monthly"
                        };
                        let pid = if n == 0 {
                            "price-period".to_owned()
                        } else {
                            format!("price-period-{n}")
                        };
                        inp = inp.suffix(
                            div()
                                .id(SharedString::from(pid))
                                .flex_none()
                                .cursor_pointer()
                                .text_size(TEXT_SM)
                                .text_color(t.text_muted)
                                .hover(|d| d.text_color(t.text))
                                .child(tr(per))
                                .tooltip(tip(tr(other)))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.update_entry(
                                        id,
                                        |e| {
                                            e.with_plan(usize::from(n), |p| {
                                                if let Some(pr) = p.price.as_mut() {
                                                    pr.period = Some(next);
                                                }
                                            });
                                        },
                                        cx,
                                    )
                                }))
                                .test_support(),
                        );
                    }
                    div()
                        .flex_1()
                        .min_w_0()
                        .relative()
                        .child(boxed(t, ed, f, inp))
                        .when_some(open, |d, c| {
                            d.child(super::calendar::popup(
                                super::calendar::render(s, c, t, cx),
                                CONTROL_SM,
                            ))
                        })
                })
                .into_any_element(),
            None => div().into_any_element(),
        }
    };
    // The title: "Subscription" alone; its own name, typed in place, once there are several.
    let title: AnyElement = match input(Field::PlanName(n)).filter(|_| several && edit) {
        Some(st) => div()
            .id("plan-title-box")
            .flex_1()
            .min_w_0()
            .rounded(RADIUS_SM)
            .hover(|d| d.bg(t.surface_hover))
            .child(boxed(
                t,
                ed,
                Field::PlanName(n),
                Input::new(&st)
                    .id(SharedString::from(format!("plan-name-{n}")))
                    .appearance(false)
                    .small()
                    .font_weight(W_MEDIUM),
            ))
            .id(SharedString::from(format!("plan-title-{n}")))
            .tooltip(crate::ui::tip(p.name.clone()))
            .into_any_element(),
        None => div()
            .flex_1()
            .min_w_0()
            .truncate()
            .text_size(TEXT_SM)
            .font_weight(W_MEDIUM)
            .text_color(t.text_muted)
            .child(if several && !p.name.is_empty() {
                SharedString::from(p.name.clone())
            } else {
                tr("Subscription").into()
            })
            .into_any_element(),
    };
    let yearly = p.yearly_cents();
    let currency = p
        .price
        .as_ref()
        .map(|m| m.currency.clone())
        .unwrap_or_else(|| s.prefs.currency.clone());
    div()
        .id(SharedString::from(format!("plan-{n}")))
        .p(px(12.))
        .flex()
        .flex_col()
        .gap(px(8.))
        .bg(t.surface_raised)
        .border_1()
        .border_color(t.line)
        .rounded(RADIUS_LG)
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .min_h(CONTROL_SM)
                .child(title)
                .child(
                    div()
                        .relative()
                        .child(
                            div()
                                .id(if n == 0 {
                                    SharedString::from("sub-state")
                                } else {
                                    SharedString::from(format!("sub-state-{n}"))
                                })
                                .cursor_pointer()
                                .child(chip_el)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.toggle_menu(Menu::Subscription(n), cx)
                                }))
                                .test_support(),
                        )
                        .when(sub_open, |d| {
                            d.child(gpui_kit::deferred(crate::ui::drop_in(sub_menu)))
                        }),
                )
                .when(several && edit, |d| {
                    d.child(
                        icon_button(format!("plan-remove-{n}"), t, "x", true)
                            .tooltip(tip("Remove this subscription"))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.remove_plan(id, usize::from(n), window, cx)
                            }))
                            .test_support(),
                    )
                }),
        )
        .child(kv("Price", price_f, cx))
        .child(kv("Licenses", lic_f, cx))
        .when_some(yearly, |d, y| {
            d.child(
                div()
                    .flex()
                    .text_size(TEXT_SM)
                    .child(
                        div()
                            .w(px(96.))
                            .text_color(t.text_muted)
                            .child(tr("Yearly cost")),
                    )
                    .child(
                        div()
                            .flex_1()
                            .text_right()
                            .font_weight(W_MEDIUM)
                            .child(crate::format::money_cents(y, &currency)),
                    ),
            )
        })
        .child(kv("Renewal", ren_f, cx))
        .test_support()
        .into_any_element()
}

/// "+ Add a field" and its menu (mockup 52b): the fields still hidden, the space's columns,
/// then New column….
fn add_field(ed: &EntryEditor, e: &Entry, t: &Tokens, cx: &mut Context<CleisApp>) -> Div {
    let open = ed.menu == Some(Menu::AddField);
    let built: [(Extra, &str, &str, &str); 4] = [
        (Extra::Totp, "af-totp", "totp", "2FA key"),
        (Extra::Recovery, "af-recovery", "key", "Recovery keys"),
        (Extra::LicenseKeys, "af-license", "key", "License keys"),
        (
            Extra::Subscription,
            "af-subscription",
            "euro",
            "Subscription",
        ),
    ];
    let item = |x: Extra,
                id: String,
                icon: &'static str,
                label: SharedString,
                cx: &mut Context<CleisApp>| {
        menu_item(id, t, Some(icon), label, false)
            .on_click(cx.listener(move |this, _, window, cx| this.add_field(x.clone(), window, cx)))
            .test_support()
    };
    // Under the button, above it when the window has no room below.
    let mut menu = menu_box(t).relative().w(px(240.));
    for (x, id, icon, label) in built {
        // D-121: Subscription stays offered; another one is added below the first.
        if !ed.shows(e, &x) || x == Extra::Subscription {
            menu = menu.child(item(x, id.into(), icon, tr(label).into(), cx));
        }
    }
    let cols: Vec<_> = ed
        .custom
        .iter()
        .filter(|(c, _)| !ed.shows(e, &Extra::Custom(c.id.clone())))
        .map(|(c, _)| c.clone())
        .collect();
    if !cols.is_empty() {
        menu = menu.child(div().h(px(1.)).my(px(4.)).bg(t.line)).child(
            div()
                .px(px(8.))
                .py(px(4.))
                .text_size(TEXT_XS)
                .font_weight(W_MEDIUM)
                .text_color(t.text_faint)
                .child(tr("Columns")),
        );
        for c in cols {
            menu = menu.child(item(
                Extra::Custom(c.id.clone()),
                format!("af-col-{}", c.id.0),
                crate::screens::columns::kind_icon(&c.kind),
                c.name.clone().into(),
                cx,
            ));
        }
    }
    menu = menu.child(div().h(px(1.)).my(px(4.)).bg(t.line)).child(
        menu_item("af-new-column", t, Some("plus"), tr("New column…"), false)
            .on_click(cx.listener(|this, _, window, cx| {
                this.toggle_menu(Menu::AddField, cx);
                this.toggle_columns_menu(cleis_core::column::Table::Vault, cx);
                this.start_new_column(window, cx);
            }))
            .test_support(),
    );
    div()
        .relative()
        .flex()
        .child(
            button("add-field", t, BtnKind::Ghost, true)
                .when(open, |b| b.bg(t.surface_hover))
                .text_color(t.text_muted)
                .child(icon("plus", 14., t.text_muted))
                .child(tr("Add a field"))
                .on_click(cx.listener(|this, _, _, cx| this.toggle_menu(Menu::AddField, cx)))
                .test_support(),
        )
        .when(open, |d| {
            d.child(popup_below_left(
                crate::ui::drop_in(menu.occlude()),
                CONTROL_SM,
            ))
        })
}

fn totp_view(t: &Tokens, totp: &Totp, now: i64) -> Div {
    let code = Totp::display(&totp.code_at(now));
    let frac = totp.remaining(now) as f32 / totp.period.max(1) as f32;
    div()
        .flex()
        .items_center()
        .gap(px(6.))
        .font_family(FONT_MONO)
        .text_size(TEXT_LG)
        .line_height(px(20.))
        .child(totp_ring(t, frac))
        .child(code)
}

/// Earlier passwords, newest first, with the dates of the item.
fn history(s: &Session, e: &Entry, t: &Tokens, cx: &mut Context<CleisApp>) -> Div {
    let mut d = div().flex().flex_col().gap(px(8.));
    if e.password_history.is_empty() {
        d = d.child(
            div()
                .text_color(t.text_muted)
                .child(tr("No earlier password")),
        );
    }
    let id = e.id;
    for (i, h) in e.password_history.iter().rev().enumerate() {
        let pw = h.password.clone();
        d = d.child(
            value_box(t)
                .child(
                    div().flex_1().flex().flex_col().min_w_0().child(
                        div()
                            .font_family(FONT_MONO)
                            .overflow_hidden()
                            .text_ellipsis()
                            .when(!s.reveal, |d| d.text_color(t.text_muted))
                            .child(if s.reveal {
                                h.password.clone()
                            } else {
                                "••••••••••".into()
                            }),
                    ),
                )
                .child(
                    div()
                        .text_size(TEXT_SM)
                        .text_color(t.text_muted)
                        .child(crate::format::date(h.replaced_at)),
                )
                .child(
                    icon_button(
                        SharedString::from(format!("hist-copy-{i}")),
                        t,
                        "copy",
                        true,
                    )
                    .tooltip(tip(tr("Copy")))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.copy_of(id, pw.clone(), "Password", cx)
                    })),
                ),
        );
    }
    d.child(
        div()
            .pt(px(8.))
            .flex()
            .flex_col()
            .gap(px(4.))
            .text_size(TEXT_SM)
            .text_color(t.text_muted)
            .child(crate::trf!("Created {}", crate::format::date(e.created)))
            .child(crate::trf!(
                "Password changed {}",
                crate::format::date(e.password_changed)
            ))
            .child(crate::trf!("Edited {}", crate::format::date(e.updated))),
    )
}

impl CleisApp {
    /// The clipboard's text becomes the item's password; the old one goes to its history.
    pub fn paste_password(
        &mut self,
        id: cleis_core::EntryId,
        window: &mut gpui_kit::Window,
        cx: &mut Context<CleisApp>,
    ) {
        let Some(text) = cx.read_from_clipboard().and_then(|c| c.text()) else {
            return;
        };
        let text = text.trim_end_matches(['\r', '\n']).to_owned();
        if text.is_empty() {
            return;
        }
        self.update_entry(id, |e| e.set_password(text, None), cx);
        self.refresh_field(Field::Password, window, cx);
    }

    /// New generated password for an item; the old one goes to its history.
    pub fn generate_password(
        &mut self,
        id: cleis_core::EntryId,
        window: &mut gpui_kit::Window,
        cx: &mut Context<CleisApp>,
    ) {
        if let Ok(p) = cleis_core::generator::generate(&Default::default()) {
            self.update_entry(id, |e| e.set_password(p, None), cx);
            self.refresh_field(Field::Password, window, cx);
        }
    }
}

/// Mockups 47f, 47g: the codes a site gives with two-step verification, one line each, masked
/// until shown; a box marks one used (struck through), copy and remove under the pointer; "+"
/// pastes a site's codes.
fn recovery_section(
    s: &Session,
    e: &Entry,
    ed: &EntryEditor,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> Div {
    let id = e.id;
    let edit = s.may(e.space, cleis_core::org::Perm::Edit);
    let see = s.may_see(e);
    let shown = ed.recovery_shown && see;
    let (left, all) = e.recovery_left();
    let adding = ed.recovery_add.clone();
    let mut box_ = div()
        .id("recovery")
        .flex()
        .flex_col()
        .gap(px(4.))
        .p(px(12.))
        .bg(t.surface_raised)
        .border_1()
        .border_color(t.line)
        .rounded(RADIUS_LG)
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .h(px(24.))
                .child(
                    div()
                        .flex_1()
                        .text_size(TEXT_SM)
                        .font_weight(W_MEDIUM)
                        .text_color(t.text_muted)
                        .child(tr("Recovery keys")),
                )
                .when(all > 0, |d| {
                    d.child(
                        div()
                            .id("recovery-left")
                            .child(chip(
                                t,
                                if left <= 2 { Tone::Warn } else { Tone::Neutral },
                                format!("{left} / {all}"),
                                false,
                            ))
                            .tooltip(tip("Unused codes left"))
                            .test_support(),
                    )
                })
                .when(all > 0 && see, |d| {
                    d.child(
                        icon_button("recovery-show", t, "eye", true)
                            .when(shown, |b| b.bg(t.surface_active))
                            .tooltip(tip(if shown {
                                "Hide the codes"
                            } else {
                                "Show the codes"
                            }))
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some(ed) = this.session().and_then(|s| s.editor.as_mut()) {
                                    ed.recovery_shown = !ed.recovery_shown;
                                }
                                cx.notify();
                            }))
                            .test_support(),
                    )
                })
                .when(edit, |d| {
                    d.child(
                        icon_button("recovery-add", t, "plus", true)
                            .tooltip(tip("Add codes"))
                            .on_click(
                                cx.listener(|this, _, window, cx| {
                                    this.open_recovery_add(window, cx)
                                }),
                            )
                            .test_support(),
                    )
                }),
        );
    for (i, c) in e.recovery.iter().enumerate() {
        let used = c.used;
        let code = c.code.clone();
        let group = SharedString::from(format!("rc-{i}"));
        let text = if shown {
            c.code.clone()
        } else {
            "••••-••••".to_owned()
        };
        let hover = t.surface_hover;
        box_ = box_.child(
            div()
                .id(SharedString::from(format!("rc-row-{i}")))
                .group(group.clone())
                .flex()
                .items_center()
                .gap(px(8.))
                .h(px(26.))
                .px(px(4.))
                .rounded(RADIUS_SM)
                .hover(move |d| d.bg(hover))
                .child(
                    div()
                        .id(SharedString::from(format!("rc-used-{i}")))
                        .when(edit, |d| d.cursor_pointer())
                        .child(crate::ui::tick_box(t, used))
                        .tooltip(tip(if used { "Used" } else { "Mark as used" }))
                        .when(edit, |d| {
                            d.on_click(cx.listener(move |this, _, _, cx| {
                                this.update_entry(
                                    id,
                                    |e| {
                                        if let Some(c) = e.recovery.get_mut(i) {
                                            c.used = !c.used;
                                        }
                                    },
                                    cx,
                                )
                            }))
                        })
                        .test_support(),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .font_family(FONT_MONO)
                        .text_size(TEXT_SM)
                        .text_color(if used { t.text_faint } else { t.text })
                        .when(used, |d| d.line_through())
                        .child(text),
                )
                .child(
                    cell_button(format!("rc-copy-{i}"), t, "copy")
                        .invisible()
                        .group_hover(group.clone(), |s| s.visible())
                        .tooltip(tip("Copy"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.copy_of(id, code.clone(), "Recovery key", cx)
                        }))
                        .test_support(),
                )
                .when(edit, |d| {
                    d.child(
                        cell_button(format!("rc-remove-{i}"), t, "x")
                            .invisible()
                            .group_hover(group, |s| s.visible())
                            .tooltip(tip("Remove"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.update_entry(
                                    id,
                                    |e| {
                                        if i < e.recovery.len() {
                                            e.recovery.remove(i);
                                        }
                                    },
                                    cx,
                                )
                            }))
                            .test_support(),
                    )
                })
                .test_support(),
        );
    }
    if let Some(st) = adding {
        let found = cleis_core::entry::parse_recovery_codes(&st.read(cx).value()).len();
        box_ = box_
            .child(div().pt(px(4.)).child(Textarea::new(&st)))
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(px(8.))
                    .child(
                        button("recovery-cancel", t, BtnKind::Default, true)
                            .child(tr("Cancel"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some(ed) = this.session().and_then(|s| s.editor.as_mut()) {
                                    ed.recovery_add = None;
                                }
                                cx.notify();
                            }))
                            .test_support(),
                    )
                    .child(
                        button("recovery-save", t, BtnKind::Primary, true)
                            .when(found == 0, |b| b.opacity(0.45))
                            .child(if found == 0 {
                                tr("Add").to_owned()
                            } else {
                                crate::trf!("Add {}", found)
                            })
                            .on_click(
                                cx.listener(move |this, _, _, cx| this.save_recovery_add(id, cx)),
                            )
                            .test_support(),
                    ),
            );
    } else if all == 0 {
        box_ = box_.child(
            div()
                .text_size(TEXT_SM)
                .text_color(t.text_faint)
                .child(tr("None")),
        );
    }
    div().child(box_.test_support())
}

/// License keys (D-119, mockup 52c): masked, shown with the eye, copied or removed on hover,
/// pasted one per line with "+".
fn license_section(
    s: &Session,
    e: &Entry,
    ed: &EntryEditor,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> Div {
    let id = e.id;
    let edit = s.may(e.space, cleis_core::org::Perm::Edit);
    let see = s.may_see(e);
    let shown = ed.license_shown && see;
    let n = e.license_keys.len();
    let adding = ed.license_add.clone();
    let mut box_ =
        div()
            .id("license")
            .flex()
            .flex_col()
            .gap(px(4.))
            .p(px(12.))
            .bg(t.surface_raised)
            .border_1()
            .border_color(t.line)
            .rounded(RADIUS_LG)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .h(px(24.))
                    .child(
                        div()
                            .flex_1()
                            .text_size(TEXT_SM)
                            .font_weight(W_MEDIUM)
                            .text_color(t.text_muted)
                            .child(tr("License keys")),
                    )
                    .when(n > 0, |d| {
                        d.child(chip(t, Tone::Neutral, n.to_string(), false))
                    })
                    .when(n > 0 && see, |d| {
                        d.child(
                            icon_button("license-show", t, "eye", true)
                                .when(shown, |b| b.bg(t.surface_active))
                                .tooltip(tip(if shown {
                                    "Hide the keys"
                                } else {
                                    "Show the keys"
                                }))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let first =
                                        this.session().and_then(|s| s.editor.as_mut()).map(|ed| {
                                            ed.license_shown = !ed.license_shown;
                                            ed.license_shown
                                        });
                                    // Shown keys are reported like a shown password.
                                    if first == Some(true)
                                        && let Some(e) = this.session().and_then(|s| {
                                            s.entries.iter().find(|e| e.id == id).cloned()
                                        })
                                    {
                                        this.org_report(
                                            cleis_core::org::Action::Viewed,
                                            &e,
                                            "license_keys",
                                            cx,
                                        );
                                    }
                                    cx.notify();
                                }))
                                .test_support(),
                        )
                    })
                    .when(edit, |d| {
                        d.child(
                            icon_button("license-add", t, "plus", true)
                                .tooltip(tip("Add keys"))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.open_license_add(window, cx)
                                }))
                                .test_support(),
                        )
                    }),
            );
    for (i, key) in e.license_keys.iter().enumerate() {
        let group = SharedString::from(format!("lk-{i}"));
        let text = if shown {
            key.clone()
        } else {
            "•••••-•••••-•••••".to_owned()
        };
        let value = key.clone();
        let hover = t.surface_hover;
        box_ = box_.child(
            div()
                .id(SharedString::from(format!("lk-row-{i}")))
                .group(group.clone())
                .flex()
                .items_center()
                .gap(px(8.))
                .h(px(26.))
                .px(px(4.))
                .rounded(RADIUS_SM)
                .hover(move |d| d.bg(hover))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .font_family(FONT_MONO)
                        .text_size(TEXT_SM)
                        .child(text),
                )
                .child(
                    cell_button(format!("lk-copy-{i}"), t, "copy")
                        .invisible()
                        .group_hover(group.clone(), |s| s.visible())
                        .tooltip(tip("Copy"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.copy_of(id, value.clone(), "License key", cx)
                        }))
                        .test_support(),
                )
                .when(edit, |d| {
                    d.child(
                        cell_button(format!("lk-remove-{i}"), t, "x")
                            .invisible()
                            .group_hover(group, |s| s.visible())
                            .tooltip(tip("Remove"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.update_entry(
                                    id,
                                    |e| {
                                        if i < e.license_keys.len() {
                                            e.license_keys.remove(i);
                                        }
                                    },
                                    cx,
                                )
                            }))
                            .test_support(),
                    )
                })
                .test_support(),
        );
    }
    if let Some(st) = adding {
        let found = cleis_core::entry::parse_license_keys(&st.read(cx).value()).len();
        box_ = box_
            .child(div().pt(px(4.)).child(Textarea::new(&st)))
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(px(8.))
                    .child(
                        button("license-cancel", t, BtnKind::Default, true)
                            .child(tr("Cancel"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some(ed) = this.session().and_then(|s| s.editor.as_mut()) {
                                    ed.license_add = None;
                                }
                                cx.notify();
                            }))
                            .test_support(),
                    )
                    .child(
                        button("license-save", t, BtnKind::Primary, true)
                            .when(found == 0, |b| b.opacity(0.45))
                            .child(if found == 0 {
                                tr("Add").to_owned()
                            } else {
                                crate::trf!("Add {}", found)
                            })
                            .on_click(
                                cx.listener(move |this, _, _, cx| this.save_license_add(id, cx)),
                            )
                            .test_support(),
                    ),
            );
    } else if n == 0 {
        box_ = box_.child(
            div()
                .text_size(TEXT_SM)
                .text_color(t.text_faint)
                .child(tr("None")),
        );
    }
    div().child(box_.test_support())
}

impl CleisApp {
    /// "+" of Recovery keys (mockup 47g): the box where a site's codes are pasted.
    pub fn open_recovery_add(&mut self, window: &mut gpui_kit::Window, cx: &mut Context<Self>) {
        let st = cx.new(|cx| {
            gpui_kit::component::input::TextareaState::new(window, cx)
                .auto_grow(2, 8)
                .placeholder(tr("Paste the codes, one per line or separated by spaces"))
        });
        st.update(cx, |s, cx| s.focus(window, cx));
        let sub = cx.observe(&st, |_, _, cx| cx.notify());
        if let Some(ed) = self.session().and_then(|s| s.editor.as_mut()) {
            ed.recovery_add = Some(st);
            ed.recovery_sub = Some(sub);
        }
        cx.notify();
    }

    /// "+" of License keys (mockup 52c): the box where keys are pasted, one per line.
    pub fn open_license_add(&mut self, window: &mut gpui_kit::Window, cx: &mut Context<Self>) {
        let st = cx.new(|cx| {
            gpui_kit::component::input::TextareaState::new(window, cx)
                .auto_grow(2, 8)
                .placeholder(tr("Paste the keys, one per line"))
        });
        st.update(cx, |s, cx| s.focus(window, cx));
        let sub = cx.observe(&st, |_, _, cx| cx.notify());
        if let Some(ed) = self.session().and_then(|s| s.editor.as_mut()) {
            ed.license_add = Some(st);
            ed.license_sub = Some(sub);
        }
        cx.notify();
    }

    /// The keys pasted, added to the item (those it has already are left out).
    pub fn save_license_add(&mut self, id: cleis_core::EntryId, cx: &mut Context<Self>) {
        let Some(st) = self
            .session()
            .and_then(|s| s.editor.as_ref())
            .and_then(|ed| ed.license_add.clone())
        else {
            return;
        };
        let keys = cleis_core::entry::parse_license_keys(&st.read(cx).value());
        if keys.is_empty() {
            return;
        }
        if let Some(ed) = self.session().and_then(|s| s.editor.as_mut()) {
            ed.license_add = None;
        }
        self.update_entry(
            id,
            move |e| {
                e.add_license_keys(keys);
            },
            cx,
        );
    }

    /// D-121 (mockup 53a): subscription `n` removed; the next takes the first's place.
    pub fn remove_plan(
        &mut self,
        id: cleis_core::EntryId,
        n: usize,
        window: &mut gpui_kit::Window,
        cx: &mut Context<Self>,
    ) {
        self.flush_editor(cx);
        self.update_entry(id, |e| e.remove_plan(n), cx);
        self.sync_plan_inputs(window, cx);
    }

    /// A field from "Add a field" (mockup 52b): shown, and its box takes the keyboard.
    pub fn add_field(&mut self, x: Extra, window: &mut gpui_kit::Window, cx: &mut Context<Self>) {
        // D-121: a subscription when one is already shown: another below it, its name to type.
        let more = x == Extra::Subscription
            && self.session().is_some_and(|s| {
                let Some(ed) = s.editor.as_ref() else {
                    return false;
                };
                s.entries
                    .iter()
                    .find(|e| e.id == ed.entry)
                    .is_some_and(|e| ed.shows(e, &Extra::Subscription))
            });
        if more {
            let Some(id) = self
                .session()
                .and_then(|s| s.editor.as_ref())
                .map(|ed| ed.entry)
            else {
                return;
            };
            if let Some(ed) = self.session().and_then(|s| s.editor.as_mut()) {
                ed.menu = None;
            }
            self.flush_editor(cx);
            let mut n = 0;
            self.update_entry(
                id,
                |e| {
                    e.more_plans.push(cleis_core::entry::Plan::default());
                    n = e.more_plans.len();
                },
                cx,
            );
            self.sync_plan_inputs(window, cx);
            let name = self
                .session()
                .and_then(|s| s.editor.as_ref())
                .and_then(|ed| ed.inputs.get(&Field::PlanName(n as u8)).cloned());
            if let Some(st) = name {
                st.update(cx, |s, cx| s.focus(window, cx));
            }
            return;
        }
        let Some(ed) = self.session().and_then(|s| s.editor.as_mut()) else {
            return;
        };
        ed.menu = None;
        ed.added.insert(x.clone());
        let focus = match &x {
            Extra::Totp => {
                ed.editing_totp = true;
                Some(ed.totp.clone())
            }
            Extra::Subscription => ed.inputs.get(&Field::Price).cloned(),
            Extra::Custom(id) => ed
                .custom
                .iter()
                .find(|(c, _)| &c.id == id)
                .map(|(_, st)| st.clone()),
            Extra::Recovery | Extra::LicenseKeys => None,
        };
        match x {
            Extra::Recovery => self.open_recovery_add(window, cx),
            Extra::LicenseKeys => self.open_license_add(window, cx),
            _ => {}
        }
        if let Some(st) = focus {
            st.update(cx, |s, cx| s.focus(window, cx));
        }
        cx.notify();
    }

    /// The codes pasted, added to the item (those it has already are left out).
    pub fn save_recovery_add(&mut self, id: cleis_core::EntryId, cx: &mut Context<Self>) {
        let Some(st) = self
            .session()
            .and_then(|s| s.editor.as_ref())
            .and_then(|ed| ed.recovery_add.clone())
        else {
            return;
        };
        let codes = cleis_core::entry::parse_recovery_codes(&st.read(cx).value());
        if codes.is_empty() {
            return;
        }
        if let Some(ed) = self.session().and_then(|s| s.editor.as_mut()) {
            ed.recovery_add = None;
        }
        self.update_entry(
            id,
            move |e| {
                e.add_recovery(codes);
            },
            cx,
        );
    }
}

/// The contacts that link item `id`, and the Library's pages that mention it (mockup 71d).
pub fn links_of(
    s: &Session,
    id: cleis_core::EntryId,
) -> (Vec<cleis_core::ContactId>, Vec<cleis_core::PageId>) {
    let contacts = s
        .contacts
        .iter()
        .filter(|c| c.linked_entries.contains(&id))
        .map(|c| c.id)
        .collect();
    let key = format!("entry:{id}");
    let mut pages: Vec<(i64, cleis_core::PageId)> = s
        .library
        .nodes
        .iter()
        .filter(|(_, n)| n.meta.trashed.is_none())
        .filter(|(_, n)| {
            n.blocks
                .iter()
                .any(|b| b.text.contains(&key) || b.target.as_deref() == Some(key.as_str()))
        })
        .map(|(p, n)| (n.meta.updated, *p))
        .collect();
    pages.sort_by_key(|p| std::cmp::Reverse(p.0));
    (contacts, pages.into_iter().map(|p| p.1).collect())
}

/// The Linked tab of an item (mockup 71d): its contacts (unlinked by their cross), Link a
/// contact, the pages that mention it. A click opens a contact or a page.
fn linked(
    s: &Session,
    e: &Entry,
    links: (Vec<cleis_core::ContactId>, Vec<cleis_core::PageId>),
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> Div {
    let eid = e.id;
    let head = |label: &str| {
        div()
            .text_size(TEXT_SM)
            .font_weight(W_MEDIUM)
            .text_color(t.text_muted)
            .child(crate::i18n::tr_owned(label))
    };
    let line = |id: SharedString| {
        div()
            .id(id)
            .flex()
            .items_center()
            .gap(px(8.))
            .h(px(36.))
            .px(px(10.))
            .bg(t.bg)
            .border_1()
            .border_color(t.line)
            .rounded(RADIUS_MD)
            .cursor_pointer()
            .hover(|d| d.bg(t.surface_hover))
    };
    let mut contacts = div().flex().flex_col().gap(px(6.)).child(head("Contacts"));
    for cid in links.0 {
        let Some(c) = s.contacts.iter().find(|c| c.id == cid) else {
            continue;
        };
        contacts = contacts.child(
            line(SharedString::from(format!("item-link-{cid}")))
                .child(crate::ui::contact_avatar(t, c, 20.))
                .child(div().flex_1().min_w_0().truncate().child(c.display_name()))
                .when(!c.company.is_empty(), |d| {
                    d.child(
                        div()
                            .text_size(TEXT_SM)
                            .text_color(t.text_muted)
                            .truncate()
                            .child(c.company.clone()),
                    )
                })
                .child(
                    icon_button(
                        SharedString::from(format!("item-unlink-{cid}")),
                        t,
                        "x",
                        true,
                    )
                    .tooltip(tip(tr("Unlink")))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.update_contact(
                            cid,
                            move |c| {
                                c.linked_entries.retain(|x| *x != eid);
                                None
                            },
                            cx,
                        )
                    }))
                    .test_support(),
                )
                .on_click(
                    cx.listener(move |this, _, window, cx| this.show_contact(cid, window, cx)),
                )
                .test_support(),
        );
    }
    let picker = s.link_contact_menu.then(|| {
        let mut m = menu_box(t)
            .top(px(32.))
            .left_0()
            .w(px(260.))
            .max_h(px(320.))
            .id("item-link-pick")
            .overflow_y_scroll();
        let mut all: Vec<_> = s
            .contacts
            .iter()
            .filter(|c| !c.linked_entries.contains(&eid))
            .collect();
        all.sort_by_key(|c| cleis_core::text::fold(&c.display_name()));
        for c in all {
            let cid = c.id;
            m = m.child(
                menu_item(
                    format!("item-link-to-{cid}"),
                    t,
                    None,
                    c.display_name(),
                    false,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(s) = this.session() {
                        s.link_contact_menu = false;
                    }
                    this.update_contact(
                        cid,
                        move |c| {
                            c.linked_entries.push(eid);
                            None
                        },
                        cx,
                    )
                }))
                .test_support(),
            );
        }
        m
    });
    contacts = contacts.child(
        div()
            .relative()
            .child(
                button("item-link-contact", t, BtnKind::Default, true)
                    .child(icon("link", 14., t.text))
                    .child(tr("Link a contact"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(s) = this.session() {
                            s.link_contact_menu = !s.link_contact_menu;
                        }
                        cx.notify();
                    }))
                    .test_support(),
            )
            .children(picker.map(|m| gpui_kit::deferred(crate::ui::drop_in(m)))),
    );
    let mut out = div().flex().flex_col().gap(px(16.)).child(contacts);
    if !links.1.is_empty() {
        let mut pages = div().flex().flex_col().gap(px(6.)).child(head("Library"));
        for page in links.1 {
            let title = s
                .library
                .nodes
                .get(&page)
                .map(|n| n.meta.title.clone())
                .filter(|x| !x.is_empty())
                .unwrap_or_else(|| tr("Untitled").to_owned());
            pages = pages.child(
                line(SharedString::from(format!("item-page-{page}")))
                    .child(icon("file", 14., t.text_muted))
                    .child(div().flex_1().min_w_0().truncate().child(title))
                    .child(
                        div()
                            .text_size(TEXT_SM)
                            .text_color(t.text_muted)
                            .child(tr("mentions it")),
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.load_library();
                        this.open_page(page, window, cx);
                    }))
                    .test_support(),
            );
        }
        out = out.child(pages);
    }
    out
}

impl CleisApp {
    /// "Link a contact…" (the item's menu, its right-click): its Linked tab, the picker open.
    pub fn open_link_contact(&mut self, cx: &mut Context<Self>) {
        if let Some(s) = self.session() {
            s.linked_tab = true;
            s.history_tab = false;
            s.link_contact_menu = true;
            if let Some(ed) = s.editor.as_mut() {
                ed.menu = None;
            }
        }
        cx.notify();
    }
}
