//! A server reached at several addresses (mockups 62a, 62a2, 62b, D-200): the "+N" chip of the
//! Address row and its menu (state of each address, Try now, Use first, Add an address…), and
//! the Addresses card where admins choose what the server gives.

use super::org::{OrgMenu, org_mut};
use crate::app::{CleisApp, Session};
use crate::i18n::tr;
use crate::org::OrgSession;
use crate::theme::*;
use crate::ui::*;
use cleis_core::org::*;
use gpui_kit::TestSupportExt;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::prelude::*;
use gpui_kit::{Context, Div, SharedString, Window, div, px};

const MENU: &str = "addresses";
const ROW_H: f32 = 34.;

/// Mockup 62a: "+N ▾" after the Address row's state, and its menu (62a2).
pub fn more_chip(o: &OrgSession, t: &Tokens, cx: &mut Context<CleisApp>) -> Option<Div> {
    let others = o.m.others();
    if others.is_empty() || o.m.in_folder() {
        return None;
    }
    let open = o.ui.menu == Some(OrgMenu::Policy(MENU));
    let chip_el = div()
        .id("addr-more")
        .h(px(20.))
        .px(px(7.))
        .flex()
        .items_center()
        .gap(px(4.))
        .rounded(RADIUS_SM)
        .text_size(TEXT_XS)
        .cursor_pointer()
        .bg(if open { t.accent_soft } else { t.surface_hover })
        .child(format!("+{}", others.len()))
        .child(icon("chevron", 11., t.text_muted))
        .on_click(cx.listener(|this, _, _, cx| {
            cx.stop_propagation();
            if this.just_closed("org:addresses") {
                return;
            }
            if let Some(o) = org_mut(this) {
                o.ui.menu = Some(OrgMenu::Policy(MENU));
                o.ui.addr_menu = None;
            }
            cx.notify();
        }))
        .test_support();
    let mut all = vec![o.m.address.clone()];
    all.extend(others);
    let mut menu = menu_box(t)
        .relative()
        .w(px(430.))
        .child(
            div()
                .px(px(8.))
                .pt(px(4.))
                .pb(px(2.))
                .flex()
                .items_center()
                .gap(px(6.))
                .text_size(TEXT_XS)
                .text_color(t.text_faint)
                .child(tr("Addresses of this server"))
                .child(hint(
                    "addr-hint",
                    t,
                    "The server gives its addresses at each sync. Cleis tries them in order, keeps the one that answers and checks the same certificate on each. An address added here stays on this computer.",
                )),
        );
    let mut sub = None;
    for (i, a) in all.iter().enumerate() {
        let in_use = i == 0;
        // 09/12/2026: the address in use but not reached is orange too, as the server's chip.
        let down = in_use && (o.error.is_some() || o.ui.reach.get(a) == Some(&false));
        let (dot, state) = if in_use {
            (if down { t.warning_text } else { t.success_text }, None)
        } else {
            match o.ui.reach.get(a) {
                Some(true) => (t.success_text, Some(tr("Answers"))),
                Some(false) => (t.warning_text, Some(tr("Not reached"))),
                None => (t.text_faint, Some(tr("Not tried"))),
            }
        };
        let picked = o.ui.addr_menu.as_deref() == Some(a.as_str());
        let open_sub = a.clone();
        menu = menu.child(
            div()
                .id(SharedString::from(format!("addr-{i}")))
                .h(px(ROW_H))
                .flex_none()
                .px(px(8.))
                .flex()
                .items_center()
                .gap(px(8.))
                .rounded(RADIUS_SM)
                .when(picked, |d| d.bg(t.surface_hover))
                .when(!picked, |d| d.hover(|d| d.bg(t.surface_hover)))
                .child(div().size(px(7.)).rounded_full().bg(dot))
                .child(div().flex_1().font_family(FONT_MONO).child(a.clone()))
                .when(o.m.mine.contains(a) && !o.m.addresses.contains(a), |d| {
                    d.child(
                        div()
                            .text_size(TEXT_XS)
                            .text_color(t.text_faint)
                            .child(tr("This computer")),
                    )
                })
                .when(in_use, |d| {
                    d.child(chip(
                        t,
                        if down { Tone::Warn } else { Tone::Ok },
                        tr("In use"),
                        false,
                    ))
                })
                .when_some(state, |d, s| {
                    d.child(div().text_size(TEXT_XS).text_color(t.text_faint).child(s))
                        .child(
                            icon_button(
                                SharedString::from(format!("addr-more-{i}")),
                                t,
                                "more",
                                false,
                            )
                            .tooltip(tip(tr("More")))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                if let Some(o) = org_mut(this) {
                                    o.ui.addr_menu = (o.ui.addr_menu.as_deref()
                                        != Some(open_sub.as_str()))
                                    .then(|| open_sub.clone());
                                }
                                cx.notify();
                            }))
                            .test_support(),
                        )
                })
                .test_support(),
        );
        if picked {
            let (try_a, first_a, gone_a) = (a.clone(), a.clone(), a.clone());
            let mine_only = o.m.mine.contains(a) && !o.m.addresses.contains(a);
            sub = Some(
                menu_box(t)
                    .min_w(px(180.))
                    .w(px(180.))
                    .top(px(30. + i as f32 * ROW_H))
                    .left(px(-186.))
                    .child(
                        menu_item("addr-try", t, Some("sync"), "Try now", false)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.try_address(try_a.clone(), cx)
                            }))
                            .test_support(),
                    )
                    .child(
                        menu_item("addr-first", t, Some("check"), "Use first", false)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.use_address_first(first_a.clone(), cx)
                            }))
                            .test_support(),
                    )
                    .when(mine_only, |d| {
                        d.child(
                            menu_item("addr-remove", t, Some("trash"), "Remove", true)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.remove_address(gone_a.clone(), cx)
                                }))
                                .test_support(),
                        )
                    }),
            );
        }
    }
    menu = menu
        .child(div().h(px(1.)).my(px(4.)).bg(t.line))
        .child(
            menu_item("addr-add", t, Some("plus"), "Add an address…", false)
                .on_click(cx.listener(|this, _, window, cx| {
                    if let Some(o) = org_mut(this) {
                        o.ui.menu = None;
                        o.ui.address_adds = true;
                    }
                    this.edit_server_address(window, cx);
                }))
                .test_support(),
        )
        .children(sub);
    Some(div().relative().child(chip_el).when(open, |d| {
        d.child(popup_below(
            drop_in(menu.id("addr-menu").occlude()),
            px(20.),
        ))
    }))
}

/// Mockup 62b: the server's addresses, for its admins.
pub fn card(s: &Session, t: &Tokens, cx: &mut Context<CleisApp>) -> Option<Div> {
    let o = s.org.as_ref()?;
    if !o.can(Perm::Admins) || o.m.in_folder() {
        return None;
    }
    let v = o.ui.addresses.as_ref()?;
    let add = match &o.ui.address_new {
        Some((input, _)) => div()
            .w(px(260.))
            .child(Input::new(input).id("addr-new"))
            .into_any_element(),
        None => button("addr-new-open", t, BtnKind::Default, true)
            .child(icon("plus", 13., t.text_muted))
            .child(tr("Add"))
            .on_click(cx.listener(|this, _, window, cx| this.open_new_address(window, cx)))
            .test_support()
            .into_any_element(),
    };
    let mut card = section(t).child(
        div()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(section_title(t, tr("Addresses")))
            .child(hint(
                "addr-card-hint",
                t,
                "The server's network cards, read by the server. On: given to members' Cleis, which use the first that answers. Add: a name (DNS) or an address the server cannot see, such as a router's public one.",
            ))
            .child(div().flex_1())
            .child(
                div()
                    .text_size(TEXT_SM)
                    .text_color(t.text_muted)
                    .child(crate::trf!("Port {}", v.port)),
            )
            .child(add),
    );
    for (i, a) in v.list.iter().enumerate() {
        let what = match (&a.card, a.speed) {
            (Some(c), Some(sp)) if sp >= 1000 => format!("{c} · {} GbE", sp / 1000),
            (Some(c), Some(sp)) => format!("{c} · {sp} Mb/s"),
            (Some(c), None) => c.clone(),
            (None, _) => tr("Added").to_owned(),
        };
        let (flip, gone) = (a.address.clone(), a.address.clone());
        card = card.child(
            row(t, i == 0)
                .child(icon(
                    if a.added { "globe" } else { "server" },
                    14.,
                    t.text_muted,
                ))
                .child(
                    div()
                        .flex_1()
                        .font_family(FONT_MONO)
                        .child(a.address.clone()),
                )
                .child(
                    div()
                        .w(px(150.))
                        .text_size(TEXT_SM)
                        .text_color(t.text_faint)
                        .child(what),
                )
                .child(
                    switch(SharedString::from(format!("addr-on-{i}")), t, a.on)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.change_addresses(
                                |off, added| {
                                    if added.contains(&flip) {
                                        return;
                                    }
                                    if let Some(p) = off.iter().position(|x| *x == flip) {
                                        off.remove(p);
                                    } else {
                                        off.push(flip.clone());
                                    }
                                },
                                cx,
                            )
                        }))
                        .test_support(),
                )
                .child(if a.added {
                    icon_button(SharedString::from(format!("addr-del-{i}")), t, "x", false)
                        .tooltip(tip(tr("Remove")))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let gone = gone.clone();
                            this.change_addresses(move |_, added| added.retain(|x| *x != gone), cx)
                        }))
                        .test_support()
                        .into_any_element()
                } else {
                    div().size(CONTROL_MD).into_any_element()
                }),
        );
    }
    Some(card)
}

/// The demo's server (mockup 62b).
pub fn demo_view() -> ServerAddresses {
    let card = |a: &str, c: &str, sp: u32, on: bool| ServerAddress {
        address: a.into(),
        card: Some(c.into()),
        speed: Some(sp),
        on,
        added: false,
    };
    ServerAddresses {
        port: 8443,
        list: vec![
            card("192.168.5.38", "eth0", 10_000, true),
            card("192.168.5.216", "eth1", 1000, true),
            card("10.6.0.1", "qvpn", 100, false),
            ServerAddress {
                address: "vault.example-studio.lan".into(),
                card: None,
                speed: None,
                on: true,
                added: true,
            },
        ],
    }
}

impl CleisApp {
    /// Settings › Server open: the server's addresses asked once (admins).
    pub fn ensure_addresses(&mut self, cx: &mut Context<Self>) {
        let demo = self.demo;
        let Some(s) = self.session() else { return };
        if s.tab != crate::app::Tab::Settings || !super::settings::on_page(s, "Server") {
            return;
        }
        let Some(o) = s.org.as_mut() else { return };
        if o.ui.addresses_asked || !o.can(Perm::Admins) || o.m.in_folder() {
            return;
        }
        o.ui.addresses_asked = true;
        if demo {
            o.ui.addresses = Some(demo_view());
            return;
        }
        let Some(conn) = self.org_conn() else { return };
        let task = cx.background_spawn(async move {
            let mut conn = conn;
            conn.get::<ServerAddresses>("/v1/addresses").ok()
        });
        cx.spawn(async move |this, cx| {
            let v = task.await;
            this.update(cx, |app, cx| {
                if let Some(o) = org_mut(app) {
                    o.ui.addresses = v;
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Mockup 62b: a card switched on or off, an address added or removed.
    pub fn change_addresses(
        &mut self,
        f: impl FnOnce(&mut Vec<String>, &mut Vec<String>),
        cx: &mut Context<Self>,
    ) {
        let demo = self.demo;
        let Some(o) = org_mut(self) else { return };
        let Some(v) = o.ui.addresses.as_mut() else {
            return;
        };
        let mut off: Vec<String> = v
            .list
            .iter()
            .filter(|a| !a.on && !a.added)
            .map(|a| a.address.clone())
            .collect();
        let mut added: Vec<String> = v
            .list
            .iter()
            .filter(|a| a.added)
            .map(|a| a.address.clone())
            .collect();
        f(&mut off, &mut added);
        // Shown at once; the server's answer replaces it.
        v.list.retain(|a| !a.added || added.contains(&a.address));
        for a in v.list.iter_mut().filter(|a| !a.added) {
            a.on = !off.contains(&a.address);
        }
        for n in &added {
            if !v.list.iter().any(|a| a.added && a.address == *n) {
                v.list.push(ServerAddress {
                    address: n.clone(),
                    on: true,
                    added: true,
                    ..Default::default()
                });
            }
        }
        cx.notify();
        if demo {
            return;
        }
        self.org_request::<_, ServerAddresses>(
            "/v1/addresses",
            SetAddresses { off, added },
            |app, r, cx| {
                match r {
                    Ok(v) => {
                        if let Some(o) = org_mut(app) {
                            o.ui.addresses = Some(v);
                        }
                    }
                    Err(e) => app.toast(crate::i18n::tr_dynamic(&e), cx),
                }
                cx.notify();
            },
            cx,
        );
    }

    pub fn open_new_address(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let input =
            cx.new(|cx| InputState::new(window, cx).placeholder("vault.example-studio.lan"));
        input.update(cx, |i, cx| i.focus(window, cx));
        let sub = cx.subscribe_in(
            &input,
            window,
            |this: &mut CleisApp, input, ev, _, cx| match ev {
                InputEvent::PressEnter { .. } => {
                    let v = input.read(cx).value().trim().to_string();
                    if let Some(o) = org_mut(this) {
                        o.ui.address_new = None;
                    }
                    if !v.is_empty() {
                        this.change_addresses(
                            move |_, added| {
                                if !added.contains(&v) {
                                    added.push(v)
                                }
                            },
                            cx,
                        );
                    }
                    cx.notify();
                }
                InputEvent::Blur => {
                    if let Some(o) = org_mut(this) {
                        o.ui.address_new = None;
                    }
                    cx.notify();
                }
                _ => {}
            },
        );
        if let Some(o) = org_mut(self) {
            o.ui.address_new = Some((input, sub));
        }
        cx.notify();
    }

    /// Try now (mockup 62a2): does the server answer there, with the same certificate?
    pub fn try_address(&mut self, address: String, cx: &mut Context<Self>) {
        let Some(o) = org_mut(self) else { return };
        o.ui.addr_menu = None;
        let trust = o.m.trust();
        if self.demo {
            if let Some(o) = org_mut(self) {
                o.ui.reach.insert(address, false);
            }
            cx.notify();
            return;
        }
        let a = address.clone();
        let task = cx.background_spawn(async move { crate::org::answers_at(&a, &trust) });
        cx.spawn(async move |this, cx| {
            let ok = task.await;
            this.update(cx, |app, cx| {
                if let Some(o) = org_mut(app) {
                    o.ui.reach.insert(address, ok);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Use first (mockup 62a2): this address is tried first on this computer, from now.
    pub fn use_address_first(&mut self, address: String, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        if let Some(o) = s.org.as_mut() {
            o.ui.addr_menu = None;
            o.ui.menu = None;
            if o.m.address != address {
                let was = std::mem::replace(&mut o.m.address, address);
                // The one left stays known (added here if the server does not give it).
                if !o.m.addresses.contains(&was) && !o.m.mine.contains(&was) {
                    o.m.mine.push(was);
                }
                o.error = None;
                o.again = true;
                crate::org::save_memberships(s);
            }
        }
        cx.notify();
    }

    pub fn remove_address(&mut self, address: String, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        if let Some(o) = s.org.as_mut() {
            o.ui.addr_menu = None;
            o.m.mine.retain(|a| *a != address);
            o.ui.reach.remove(&address);
            crate::org::save_memberships(s);
        }
        cx.notify();
    }
}
