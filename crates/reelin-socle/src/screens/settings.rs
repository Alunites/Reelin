//! Settings (screens 06, 07–10, 13, 15, 16): pages of the account, then of the organization.

use crate::app::{CleisApp, Session};
use crate::i18n::tr;
use crate::theme::*;
use crate::ui::*;
use cleis_core::settings::{ACCENTS, AccentScope, Preferences, Theme};
use gpui_kit::TestSupportExt;
use gpui_kit::prelude::*;
use gpui_kit::{Context, Div, SharedString, div, px};

// Mon compte (maquette « Réglages » du 22/12) : Sécurité (l'ouverture du coffre et les
// appareils) et Général (apparence, navigation, raccourcis) ; Mon profil est une page de Reelin.
const ACCOUNT: [(&str, &str); 2] = [("shield", "Account"), ("gear", "Preferences")];

/// The page shown is `name` (its old ids included, `canonical`).
pub fn on_page(s: &Session, name: &str) -> bool {
    canonical(s.settings_page, s.org.is_some()) == name
}

/// Lot 74 (D-249, mockup 74i): the pages merged into another; an old id still opens its page.
pub fn canonical(page: &'static str, has_org: bool) -> &'static str {
    match page {
        "Devices" | "Security" => "Account",
        "Navigation" | "Shortcuts" => "Preferences",
        ORG_PROFILE | "Organization" if has_org => "Server",
        "Spaces" => "Members",
        "Encryption" => "Security policy",
        p => p,
    }
}

/// Pages of the navigation: `(group, organization key, [(icon, name)])`.
pub(crate) type Group = (String, Option<String>, Vec<(&'static str, &'static str)>);

/// The organization's page about the member (01/12/2026, from Account).
pub const ORG_PROFILE: &str = "Profile";

/// Reelin : ses propres pages dans les Réglages repris de Cleis (D-38). Posé le temps d'un
/// dessin par `reelin_page`.
pub struct ReelinExtra {
    pub group: String,
    /// (icône, nom de la page)
    pub pages: Vec<(&'static str, &'static str)>,
    /// Le contenu de la page Reelin montrée, dessiné par Reelin.
    pub body: Option<gpui_kit::AnyElement>,
}

thread_local! {
    static REELIN: std::cell::RefCell<Option<ReelinExtra>> = const { std::cell::RefCell::new(None) };
    /// Général dans Reelin : la carte des versions, à côté de la langue.
    static REELIN_SIDE: std::cell::RefCell<Option<Div>> = const { std::cell::RefCell::new(None) };
}

fn reelin_mode() -> bool {
    REELIN.with(|r| r.borrow().is_some())
}

/// Les Réglages de Cleis dans Reelin : sans ce qui ne lui sert pas, avec ses pages à lui.
#[allow(clippy::too_many_arguments)]
pub fn reelin_page(
    extra: ReelinExtra,
    s: &Session,
    path: &std::path::Path,
    updates: Option<Div>,
    t: &Tokens,
    window: &gpui_kit::Window,
    cx: &mut Context<CleisApp>,
) -> Div {
    REELIN.with(|r| *r.borrow_mut() = Some(extra));
    crate::ui::subs::begin(&page_key(s));
    let d = page(s, window, path, updates, t, cx);
    REELIN.with(|r| *r.borrow_mut() = None);
    d
}

pub(crate) fn groups(s: &Session) -> Vec<Group> {
    let mut out = cleis_groups(s);
    if let Some((group, pages)) = REELIN.with(|r| {
        r.borrow()
            .as_ref()
            .map(|e| (e.group.clone(), e.pages.clone()))
    }) {
        out.insert(0, (group, None, pages));
    }
    out
}

fn cleis_groups(s: &Session) -> Vec<Group> {
    let account = ACCOUNT.to_vec();
    if s.org.is_none() {
        return vec![(tr("My account").into(), None, account)];
    }
    let mut out = vec![(tr("My account").into(), None, account)];
    for o in s.all_orgs() {
        // Lot 74 (D-249, mockup 74i): Organization (the profile, the server), People (members,
        // spaces), Security (policy, encryption), Mailbox, Billing.
        let mut org = vec![("server", "Server")];
        if o.can(cleis_core::org::Perm::Manage) {
            org.extend([
                ("users", "Members"),
                ("shield", "Security policy"),
                ("mail", super::org_contacts::ORG_CONTACTS),
                // Lot 70 (D-245, mockup 70h): the company's billing, for its admins.
                ("receipt", "Billing"),
            ]);
        }
        out.push((o.m.name.clone(), Some(o.m.key()), org));
    }
    out
}

/// What a page is called in the navigation (its id stays).
pub(crate) fn shown_name(name: &str) -> &str {
    match name {
        n if n == super::org_contacts::ORG_CONTACTS => "Mailbox",
        "Preferences" => "General",
        "Shortcuts" => "Keyboard shortcuts",
        "Account" => "Security",
        "Server" => "Organization",
        "Members" => "People",
        "Security policy" => "Security",
        n => n,
    }
}

/// The page shown, for its sub-sections: the organization's pages are each organization's.
pub fn page_key(s: &Session) -> String {
    format!(
        "{}|{}",
        s.org.as_ref().map(|o| o.m.key()).unwrap_or_default(),
        s.settings_page
    )
}

/// Request of 15/12/2026, 11:21: with parts of Cleis locked, the settings that open the vault
/// or its places lock with them; unlocking any of them (or a tab) opens them all.
pub const LOCKED_WITH_PARTS: [&str; 1] = ["Account"];

/// Whether the settings page `page` (canonical) is locked now.
pub fn page_locked(s: &Session, page: &str) -> bool {
    s.parts_locked && s.prefs.lock_parts && LOCKED_WITH_PARTS.contains(&page)
}

#[allow(clippy::too_many_arguments)]
pub fn page(
    s: &Session,
    window: &gpui_kit::Window,
    path: &std::path::Path,
    updates: Option<Div>,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> Div {
    // The page first: its cards name the sub-sections listed under it in the navigation
    // (01/12/2026, as in Revel).
    // Begun by the window, which drew the Updates card before (`page_key`).
    crate::ui::subs::resume();
    let has_org = s.org.is_some();
    let current_page = canonical(s.settings_page, has_org);
    crate::ui::begin_page(Some(crate::i18n::tr_owned(shown_name(current_page))));
    let reelin_body = REELIN.with(|r| {
        let mut r = r.borrow_mut();
        let e = r.as_mut()?;
        if e.pages.iter().any(|(_, n)| *n == current_page) {
            e.body.take()
        } else {
            None
        }
    });
    let body = match current_page {
        _ if reelin_body.is_some() => div().children(reelin_body),
        _ if reelin_mode() && current_page == "Preferences" => {
            REELIN_SIDE.with(|r| *r.borrow_mut() = updates);
            let d = preferences(s, &s.prefs, s.pref_menu, t, cx);
            REELIN_SIDE.with(|r| *r.borrow_mut() = None);
            d
        }
        p if page_locked(s, p) => div().pt(px(48.)).flex().justify_center().child(
            div()
                .id("settings-locked")
                .child(super::parts::card(
                    s,
                    shown_name(current_page),
                    t,
                    window,
                    cx,
                ))
                .test_support(),
        ),
        "Account" => super::devices::page(s, path, t, cx),
        "Members" => merged([super::org::members(s, t, cx), super::org::spaces(s, t, cx)]),
        p if p == super::org_contacts::ORG_CONTACTS => super::org_contacts::page(s, t, cx),
        "Security policy" => merged([
            super::org::policy(s, t, cx),
            super::org::encryption(s, t, cx),
        ]),
        "Server" if has_org => merged([
            super::org::profile_page(s, t, cx),
            super::org::server(s, t, cx),
        ]),
        "Server" | "Organization" => super::org::server(s, t, cx),
        "Billing" => super::bill_rates::settings_page(s, t, cx),
        "Add an organization" => super::org::join_page(s, t, cx),
        _ => preferences(s, &s.prefs, s.pref_menu, t, cx).children(updates),
    };
    let subs = crate::ui::subs::end();
    let current = if subs.len() > 1 {
        crate::ui::subs::current(s.scrolls.handle("settings-body").bounds().origin.y)
    } else {
        None
    };
    let mut nav = div()
        .w(px(220.))
        .flex_none()
        .h_full()
        .map(|d| crate::ui::side_bg(d, "settings", s, t))
        .border_r_1()
        .border_color(t.line)
        .px(px(8.))
        .py(px(12.))
        .flex()
        .flex_col()
        .gap(px(2.));
    let shown_key = s.org.as_ref().map(|o| o.m.key());
    for (gi, (group, key, pages)) in groups(s).into_iter().enumerate() {
        // The organization shown keeps the plain ids; the others' pages carry their key.
        let shown = key.is_none() || key == shown_key;
        nav = nav.child(
            div()
                .px(px(8.))
                .pb(px(4.))
                .when(gi > 0, |d| d.pt(px(16.)))
                .text_size(TEXT_XS)
                .font_weight(W_MEDIUM)
                .text_color(t.text_muted)
                .child(group),
        );
        for (ico, name) in pages {
            let active = shown && current_page == name;
            // 03/12/2026: the page left fades its highlight out and rolls its contents up;
            // the page chosen fades in and unrolls them (marks of the click, `go_to_page`).
            let left_since = leaving(s, &format!("fold-subs-{name}")).filter(|_| shown && !active);
            let left = left_since.is_some();
            let came = leaving(s, &format!("unfold-subs-{name}")).filter(|_| active);
            let fade = came.map(|i| (i, false)).or(left_since.map(|i| (i, true)));
            let key = key.clone();
            nav = nav.child(
                div()
                    .id(SharedString::from(match (&key, shown) {
                        (Some(k), false) => format!("set-{k}-{name}"),
                        _ => format!("set-{name}"),
                    }))
                    .relative()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .h(CONTROL_MD)
                    .px(px(8.))
                    .rounded(RADIUS_MD)
                    .cursor_pointer()
                    .text_color(if active { t.accent_text } else { t.text_muted })
                    .when(active && came.is_none(), |d| d.bg(t.accent_soft))
                    .hover(|d| d.bg(t.surface_hover))
                    .when_some(fade, |d, (since, out)| {
                        d.child(highlight_fade(t, name, since, out))
                    })
                    .child(icon(
                        ico,
                        16.,
                        if active { t.accent_text } else { t.text_muted },
                    ))
                    .child(crate::i18n::tr_owned(shown_name(name)))
                    .when(shown && page_locked(s, name), |d| {
                        d.child(div().ml_auto().child(icon("lock", 12., t.text_muted)))
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(k) = &key {
                            this.activate_org(k);
                        }
                        this.go_to_page(name, cx);
                    }))
                    .test_support(),
            );
            if active && subs.len() > 1 {
                SUBS_SEEN.with(|m| m.borrow_mut().insert(name, subs.clone()));
                // Its rows and their room (`sub_list`): 4 px above, 8 below.
                let n = subs.len() as f32;
                crate::ui::fold_height_hint(
                    &format!("subs-{name}"),
                    n * SUB_ROW + (n - 1.) * SUB_GAP + 12.,
                );
                nav = nav.children(crate::ui::fold_section(
                    s,
                    &format!("subs-{name}"),
                    false,
                    sub_list(&subs, current.as_deref(), t, cx),
                ));
            } else if left && let Some(old) = SUBS_SEEN.with(|m| m.borrow().get(name).cloned()) {
                nav = nav.children(crate::ui::fold_section(
                    s,
                    &format!("subs-{name}"),
                    true,
                    sub_list(&old, None, t, cx),
                ));
            }
        }
    }
    // Mockup 32c: another organization, joined or created from here. Not in Reelin (D-60): one
    // vault per company there, added from the company menu, so that two organizations' records
    // never mix in one vault.
    if s.org.is_some() && !reelin_mode() {
        let active = s.settings_page == "Add an organization";
        nav = nav.child(div().h(px(12.))).child(
            div()
                .id("set-add-org")
                .flex()
                .items_center()
                .gap(px(8.))
                .h(CONTROL_MD)
                .px(px(8.))
                .rounded(RADIUS_MD)
                .cursor_pointer()
                .text_color(if active { t.accent_text } else { t.text_muted })
                .when(active, |d| d.bg(t.accent_soft))
                .hover(|d| d.bg(t.surface_hover))
                .tooltip(|window, cx| {
                    gpui_kit::component::tooltip::Tooltip::new(
                        "Join or create another organization",
                    )
                    .build(window, cx)
                })
                .child(icon("plus", 16., t.text_muted))
                .child(tr("Add an organization"))
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Some(s) = this.session() {
                        s.settings_page = "Add an organization";
                    }
                    cx.notify();
                }))
                .test_support(),
        );
    }
    div()
        .flex_1()
        .min_h_0()
        .flex()
        .child(nav)
        .child(crate::scroll::area(
            "settings-body",
            &s.scrolls,
            div()
                .id("settings-body")
                .flex_1()
                .overflow_y_scroll()
                .px(px(32.))
                .pt(px(24.))
                .pb(px(40.))
                .child(crate::ui::page_in(
                    format!("settings-{current_page}"),
                    div()
                        .max_w(px(960.))
                        .mx_auto()
                        .flex()
                        .flex_col()
                        .gap(px(16.))
                        .child(body),
                )),
            t,
            cx,
        ))
}

/// Pages shown as one (lot 74, D-249): one under the other, the next ones' heads smaller
/// (`ui::page_heading`).
fn merged(parts: impl IntoIterator<Item = Div>) -> Div {
    div().flex().flex_col().gap(px(16.)).children(parts)
}

fn preferences(
    s: &Session,
    p: &Preferences,
    menu_open: Option<&'static str>,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> Div {
    let theme_ix = match p.theme {
        Theme::Dark => 0,
        Theme::Light => 1,
        Theme::System => 2,
    };
    let theme_btns = div().flex().gap(px(2.)).children(
        [Theme::Dark, Theme::Light, Theme::System]
            .into_iter()
            .enumerate()
            .map(|(i, th)| {
                let label = ["Dark", "Light", "System"][i];
                let on = i == theme_ix;
                div()
                    .id(SharedString::from(format!("theme-{label}")))
                    .h(px(22.))
                    .px(px(12.))
                    .flex()
                    .items_center()
                    .rounded(RADIUS_SM)
                    .font_weight(W_MEDIUM)
                    .cursor_pointer()
                    .when(on, |d| d.text_color(t.accent_text))
                    .when(!on, |d| d.text_color(t.text_muted))
                    .child(crate::i18n::tr_owned(label))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.update_prefs(move |p| p.theme = th, cx);
                    }))
            }),
    );
    div()
        .flex()
        .flex_col()
        .gap(px(16.))
        .child(
            crate::ui::page_heading("General"),
        )
        // Mockup 49d: Appearance first (the folder lines, the language and the currency
        // there too), Startup second, Navigation third.
        .child(
            section(t)
                .child(section_title(t, tr("Appearance")))
                .child(
                    row(t, true).child(div().flex_1().min_w_0().child(tr("Theme"))).child(
                        crate::ui::slide_under(
                            "theme",
                            t,
                            theme_ix,
                            theme_btns
                                .p(px(2.))
                                .border_1()
                                .border_color(t.line_strong)
                                .rounded(RADIUS_MD),
                        ),
                    ),
                )
                .child(
                    row(t, false)
                        .child(div().flex_1().min_w_0().child(tr("Accent color")))
                        .child(swatches(s, p, t, cx)),
                )
                .child(
                    row(t, false)
                        .child(div().flex_1().min_w_0().child(tr("Accent scope")))
                        .child(scope_buttons(p, t, cx)),
                )
                // Mockup 73b: the background's hue, a picture under the window and its
                // opacity on the same line.
                .child(
                    row(t, false)
                        .child(
                            div()
                                .id("background-label")
                                .flex_1()
                                .min_w_0()
                                .child(tr("Background"))
                                .tooltip(crate::ui::tip(tr(
                                    "Its hue; each panel keeps its step lighter or darker",
                                ))),
                        )
                        .child(background_swatches(s, p, t, cx)),
                )
                .child(
                    row(t, false)
                        .child(
                            div()
                                .id("background-image-label")
                                .flex_1()
                                .min_w_0()
                                .child(tr("Background image"))
                                .tooltip(crate::ui::tip(tr(
                                    "A picture under the window, at the opacity set over the background color",
                                ))),
                        )
                        .child(background_image_row(s, p, t, cx)),
                )
                // Mockup 73g: where the picture shows, and each part's colour over it.
                .when(p.background_image.is_some(), |d| {
                    d.child(
                        row(t, false)
                            .child(
                                div()
                                    .id("background-parts-label")
                                    .flex_1()
                                    .min_w_0()
                                    .pl(px(16.))
                                    .child(tr("Shown in"))
                                    .tooltip(crate::ui::tip(tr(
                                        "Where the picture shows through; click a part of the window or its name",
                                    ))),
                            )
                            .child(background_parts(p, t, cx)),
                    )
                    .child(
                        row(t, false)
                            .child(
                                div()
                                    .id("background-backing-label")
                                    .flex_1()
                                    .min_w_0()
                                    .pl(px(16.))
                                    .child(tr("Content backing"))
                                    .tooltip(crate::ui::tip(tr(
                                        "Each part where the picture shows keeps its own colour over it at this opacity, from top to bottom",
                                    ))),
                            )
                            .child(percent_slider(
                                "background-backing",
                                p.background_backing,
                                "Content backing",
                                t,
                                cx,
                                |this, v, cx| this.update_prefs(move |p| p.background_backing = v, cx),
                            )),
                    )
                })
        )
        // 01/12/2026: the language and the currency in a card of their own; D-249: beside
        // the notifications.
        .child(crate::ui::two(
            section(t)
                .child(section_title(t, tr("Language & region")))
                .child(
                    // Audit U-9: English or French, applied at once.
                    row(t, true)
                        .child(div().flex_1().min_w_0().child(tr("Language")))
                        .child(pref_select(
                            "lang",
                            t,
                            menu_open == Some("lang"),
                            crate::i18n::LANGUAGES
                                .iter()
                                .map(|(tag, name)| (*tag, *name, p.language.starts_with(tag)))
                                .collect(),
                            |p, v| p.language = v.to_owned(),
                            cx,
                        )),
                )
                .child(
                    row(t, false)
                        .child(div().flex_1().min_w_0().child(tr("Currency")))
                        .child(pref_select(
                            "currency",
                            t,
                            menu_open == Some("currency"),
                            CURRENCIES
                                .iter()
                                .map(|(code, name)| (*code, *name, p.currency == *code))
                                .collect(),
                            |p, v| p.currency = v.to_owned(),
                            cx,
                        )),
                ),
            // Reelin : la carte des mises à jour, à côté de la langue.
            REELIN_SIDE.with(|r| r.borrow_mut().take()).unwrap_or_else(|| div()),
        ))
}

const CURRENCIES: [(&str, &str); 5] = [
    ("EUR", "Euro (€)"),
    ("USD", "US dollar ($)"),
    ("GBP", "Pound sterling (£)"),
    ("CHF", "Swiss franc (CHF)"),
    ("CAD", "Canadian dollar (CA$)"),
];

// 07/12/2026 (user's request): All items and Favorites are no longer places to start in.

/// A select box of the preferences: its menu lists `(value, label, current)`; a value `"-"` is a
/// separator line.
fn pref_select<V: Into<SharedString>, L: Into<SharedString>>(
    id: &'static str,
    t: &Tokens,
    open: bool,
    options: Vec<(V, L, bool)>,
    set: fn(&mut Preferences, &str),
    cx: &mut Context<CleisApp>,
) -> impl IntoElement {
    let options: Vec<(SharedString, SharedString, bool)> = options
        .into_iter()
        .map(|(v, l, on)| (v.into(), l.into(), on))
        .collect();
    let label = options
        .iter()
        .find(|o| o.2)
        .map(|o| o.1.clone())
        .unwrap_or_default();
    let mut menu = menu_box(t).relative().w(px(220.));
    for (value, name, on) in options {
        if value.as_ref() == "-" {
            menu = menu.child(div().h(px(1.)).my(px(4.)).bg(t.line));
            continue;
        }
        menu = menu.child(
            menu_item(format!("{id}-{value}"), t, None, name, false)
                .when(on, |d| d.text_color(t.accent_text))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(s) = this.session() {
                        s.pref_menu = None;
                    }
                    let v = value.clone();
                    this.update_prefs(|p| set(p, &v), cx);
                }))
                .test_support(),
        );
    }
    div()
        .relative()
        .child(
            div()
                .id(id)
                .child(
                    value_box(t)
                        .w(px(200.))
                        .cursor_pointer()
                        .child(div().flex_1().child(crate::i18n::tr_owned(&label)))
                        .child(icon("chevron", 14., t.text_muted)),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(s) = this.session() {
                        s.pref_menu = if s.pref_menu == Some(id) {
                            None
                        } else {
                            Some(id)
                        };
                    }
                    cx.notify();
                }))
                .test_support(),
        )
        // Below the box, or above it near the window's bottom (26/11/2026).
        .when(open, |d| {
            d.child(popup_below(crate::ui::drop_in(menu), px(28.)))
        })
}

/// Accent swatches (`.swatches`): "None" then the palette; the ring marks the current one.
fn swatches(s: &Session, p: &Preferences, t: &Tokens, cx: &mut Context<CleisApp>) -> Div {
    let current = p.accent.as_deref().map(str::to_ascii_lowercase);
    let mut d = div().relative().flex().gap(px(6.));
    let items =
        std::iter::once((None, "None")).chain(ACCENTS.iter().map(|&(hex, name)| (Some(hex), name)));
    for (i, (hex, name)) in items.enumerate() {
        let on = current.as_deref() == hex
            && s.wheel
                .as_ref()
                .is_none_or(|w| w.target != crate::screens::wheel::WheelFor::Accent);
        // As the buttons will be filled: the colour itself (D-99).
        let fill = hex.and_then(parse_hex);
        let tip: SharedString = if i == 1 {
            crate::trf!("{} (default)", name).into()
        } else {
            name.into()
        };
        let mut sw = div()
            .id(SharedString::from(format!("accent-{name}")))
            .size(px(22.))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .border_1()
            .border_color(t.line_strong)
            .cursor_pointer()
            .bg(fill.map(Into::into).unwrap_or(t.surface_active));
        if fill.is_none() {
            sw = sw.child(icon("x", 12., t.text_muted));
        }
        // Ring = 2.5 px gap in the page colour, then 1.5 px in muted text (`.swatch.on`). The ring
        // and the swatch differ by an even number of pixels, so the swatch sits at a whole-pixel
        // offset in it: exactly centred at any scale (26/11/2026).
        let ring = div()
            .size(px(30.))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .when(on, |d| d.border(px(1.5)).border_color(t.text_muted));
        d = d.child(
            ring.child(
                sw.tooltip(move |window, cx| {
                    gpui_kit::component::tooltip::Tooltip::new(tip.clone()).build(window, cx)
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.update_prefs(move |p| p.accent = hex.map(str::to_owned), cx);
                }))
                .test_support(),
            ),
        );
    }
    // Your own colour (mockup 36): the last swatch, ringed when it is the accent or the wheel is open.
    use crate::screens::wheel;
    let own = current
        .as_deref()
        .filter(|h| !wheel::in_palette(h))
        .and_then(parse_hex);
    let accent_wheel = s
        .wheel
        .as_ref()
        .filter(|w| w.target == wheel::WheelFor::Accent);
    let on = own.is_some() || accent_wheel.is_some();
    d = d.child(
        div()
            .size(px(30.))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .when(on, |d| d.border(px(1.5)).border_color(t.text_muted))
            .child(
                div()
                    .id("accent-own")
                    .cursor_pointer()
                    .child(wheel::own_swatch(own, t))
                    .tooltip(tip(tr("Your own color")))
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_wheel(cx)))
                    .test_support(),
            ),
    );
    if let Some(w) = accent_wheel {
        d = d.child(wheel::render(w, t, cx));
    }
    d
}

/// The picture under the window, in the vault (mockup 73b): a JPEG at most 2560 px wide.
pub const BACKGROUND_IMAGE: &str = "background_image";

/// Mockup 73b: Grey, four hues, the wheel.
fn background_swatches(
    s: &Session,
    p: &Preferences,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> Div {
    use crate::screens::wheel;
    const HUES: [(Option<&str>, &str); 5] = [
        (None, "Grey"),
        (Some("#5b6f96"), "Slate"),
        (Some("#4f8a6b"), "Green"),
        (Some("#8a6a4f"), "Brown"),
        (Some("#7a5b8f"), "Plum"),
    ];
    let current = p.background.as_deref().map(str::to_ascii_lowercase);
    let open = s
        .wheel
        .as_ref()
        .filter(|w| w.target == wheel::WheelFor::Background);
    let mut d = div().relative().flex().gap(px(6.));
    for (hex, name) in HUES {
        let on = current.as_deref() == hex && open.is_none();
        // As the panels will look: a mid grey in that hue.
        let fill: gpui_kit::Hsla = match hex.and_then(parse_hex) {
            Some(c) => crate::theme::tinted(gpui_kit::rgb(0x5a5a5a).into(), c.into()),
            None => gpui_kit::rgb(0x5a5a5a).into(),
        };
        d = d.child(
            div()
                .size(px(30.))
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .when(on, |d| d.border(px(1.5)).border_color(t.text_muted))
                .child(
                    div()
                        .id(SharedString::from(format!("background-{name}")))
                        .size(px(22.))
                        .rounded_full()
                        .border_1()
                        .border_color(t.line_strong)
                        .cursor_pointer()
                        .bg(fill)
                        .tooltip(tip(tr(name)))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(s) = this.session() {
                                s.wheel = None;
                            }
                            this.update_prefs(move |p| p.background = hex.map(str::to_owned), cx);
                        }))
                        .test_support(),
                ),
        );
    }
    let own = current
        .as_deref()
        .filter(|h| !HUES.iter().any(|x| x.0 == Some(*h)))
        .and_then(parse_hex);
    d = d.child(
        div()
            .size(px(30.))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .when(own.is_some() || open.is_some(), |d| {
                d.border(px(1.5)).border_color(t.text_muted)
            })
            .child(
                div()
                    .id("background-own")
                    .cursor_pointer()
                    .child(wheel::own_swatch(own, t))
                    .tooltip(tip(tr("Your own color")))
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_background_wheel(cx)))
                    .test_support(),
            ),
    );
    if let Some(w) = open {
        d = d.child(wheel::render(w, t, cx));
    }
    d
}

/// Mockup 73b (adjusted 10/12/2026): the picture is the button (as the profile photo), then ✕
/// and its opacity on one line.
fn background_image_row(
    s: &Session,
    p: &Preferences,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> Div {
    let img = s.background.as_ref().and_then(|(_, i)| i.clone());
    let has = p.background_image.is_some();
    let veil = t.overlay;
    let thumb = div()
        .id("background-choose")
        .relative()
        .group("background-choose")
        .w(px(56.))
        .h(px(34.))
        .rounded(RADIUS_SM)
        .overflow_hidden()
        .border_1()
        .border_color(t.line_strong)
        .bg(t.surface_active)
        .cursor_pointer()
        .map(|d| match img {
            Some(img) => d.child(
                gpui_kit::img(img)
                    .size_full()
                    .object_fit(gpui_kit::ObjectFit::Cover),
            ),
            None => {
                d.flex()
                    .items_center()
                    .justify_center()
                    .child(icon("image", 15., t.text_muted))
            }
        })
        .child(
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .invisible()
                .group_hover("background-choose", move |s| s.visible().bg(veil))
                .child(icon("upload", 15., gpui_kit::white())),
        )
        .tooltip(tip(tr("Choose an image…")))
        .on_click(cx.listener(|this, _, _, cx| this.pick_background_image(cx)))
        .test_support();
    div()
        .flex()
        .items_center()
        .gap(px(8.))
        .child(thumb)
        .when(has, |d| {
            d.child(
                icon_button("background-clear", t, "x", true)
                    .tooltip(tip(tr("Remove the image")))
                    .on_click(cx.listener(|this, _, _, cx| this.clear_background_image(cx)))
                    .test_support(),
            )
            .child(percent_slider(
                "background-opacity",
                p.background_opacity,
                "Image opacity",
                t,
                cx,
                |this, v, cx| this.update_prefs(move |p| p.background_opacity = v, cx),
            ))
        })
}

/// A 0–100 % slider with its value, clicked or dragged.
fn percent_slider(
    id: &'static str,
    value: u8,
    tooltip: &'static str,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
    set: fn(&mut CleisApp, u8, &mut Context<CleisApp>),
) -> Div {
    let o = f32::from(value.min(100)) / 100.;
    let put = move |this: &mut CleisApp, f: f32, cx: &mut Context<CleisApp>| {
        let v = (f * 100.).round().clamp(0., 100.) as u8;
        if this.session().is_some_and(|s| {
            (id == "background-opacity" && s.prefs.background_opacity == v)
                || (id == "background-backing" && s.prefs.background_backing == v)
        }) {
            return;
        }
        set(this, v, cx);
    };
    let bar = div()
        .id(id)
        .w(px(140.))
        .h(px(16.))
        .relative()
        .flex()
        .items_center()
        .cursor_pointer()
        .child(super::commun::remember(id))
        .child(
            div()
                .w_full()
                .h(px(4.))
                .rounded_full()
                .bg(t.surface_active)
                .child(
                    div()
                        .h_full()
                        .rounded_full()
                        .bg(t.accent_text)
                        .w(gpui_kit::relative(o)),
                ),
        )
        .tooltip(tip(tr(tooltip)))
        .on_mouse_down(
            gpui_kit::MouseButton::Left,
            cx.listener(move |this, ev: &gpui_kit::MouseDownEvent, _, cx| {
                cx.stop_propagation();
                if let Some(f) = super::commun::fraction(id, ev.position) {
                    put(this, f, cx);
                }
            }),
        )
        .on_drag(super::commun::BarDrag(id), |_, _, _, cx| {
            cx.new(|_| super::dnd::NoGhost)
        })
        .on_drag_move::<super::commun::BarDrag>(cx.listener(
            move |this, ev: &gpui_kit::DragMoveEvent<super::commun::BarDrag>, _, cx| {
                if ev.drag(cx).0 == id
                    && let Some(f) = super::commun::fraction(id, ev.event.position)
                {
                    put(this, f, cx);
                }
            },
        ))
        .test_support();
    div().flex().items_center().gap(px(8.)).child(bar).child(
        div()
            .w(px(34.))
            .text_size(TEXT_SM)
            .text_color(t.text_muted)
            .flex()
            .justify_end()
            .child(format!("{value} %")),
    )
}

/// Mockup 73g (adjusted 14:59): the three parts stacked on the left, the window drawn small on
/// the right; a click on a part of the drawing or on its name turns it on or off.
fn background_parts(p: &Preferences, t: &Tokens, cx: &mut Context<CleisApp>) -> Div {
    #[derive(Clone, Copy)]
    enum Part {
        Frame,
        Side,
        Center,
    }
    let on = |part: Part| match part {
        Part::Frame => p.background_frame,
        Part::Side => p.background_side,
        Part::Center => p.background_center,
    };
    let flip = |part: Part| {
        cx.listener(
            move |this: &mut CleisApp, _: &gpui_kit::ClickEvent, _, cx| {
                cx.stop_propagation();
                this.update_prefs(
                    move |p| match part {
                        Part::Frame => p.background_frame = !p.background_frame,
                        Part::Side => p.background_side = !p.background_side,
                        Part::Center => p.background_center = !p.background_center,
                    },
                    cx,
                )
            },
        )
    };
    let names = [
        (
            Part::Frame,
            "frame",
            "Frame",
            "Title bar, tabs and the window’s edges",
        ),
        (
            Part::Side,
            "side",
            "Side panels",
            "The sidebars and the panels that open on the right (an item, a contact)",
        ),
        (
            Part::Center,
            "center",
            "Center",
            "Lists, pages, the calendar",
        ),
    ];
    let mut list = div().flex().flex_col().gap(px(4.));
    for (part, id, name, tooltip) in names {
        list = list.child(
            div()
                .id(SharedString::from(format!("background-part-{id}")))
                .flex()
                .items_center()
                .gap(px(8.))
                .cursor_pointer()
                .child(crate::ui::tick_box(t, on(part)))
                .child(tr(name))
                .tooltip(tip(tr(tooltip)))
                .on_click(flip(part))
                .test_support(),
        );
    }
    let lit = t.accent_text.opacity(0.55);
    let zone = |id: &'static str, part: Part, off: gpui_kit::Hsla| {
        div()
            .id(SharedString::from(format!("background-zone-{id}")))
            .absolute()
            .rounded(px(2.))
            .border_1()
            .border_color(t.bg)
            .cursor_pointer()
            .bg(if on(part) { lit } else { off })
            .on_click(flip(part))
    };
    let drawing = div()
        .id("background-zone-frame")
        .relative()
        .w(px(96.))
        .h(px(60.))
        .my(px(8.))
        .rounded(px(5.))
        .border_1()
        .border_color(t.line_strong)
        .cursor_pointer()
        .bg(if on(Part::Frame) { lit } else { t.chrome })
        .on_click(flip(Part::Frame))
        .tooltip(tip(tr("Click a part to show the picture there or not")))
        .child(
            zone("side-left", Part::Side, t.surface)
                .left(px(5.))
                .top(px(12.))
                .bottom(px(5.))
                .w(px(20.))
                .test_support(),
        )
        .child(
            zone("center", Part::Center, t.bg)
                .left(px(28.))
                .right(px(22.))
                .top(px(12.))
                .bottom(px(5.))
                .test_support(),
        )
        .child(
            zone("side-right", Part::Side, t.surface)
                .right(px(5.))
                .top(px(12.))
                .bottom(px(5.))
                .w(px(15.))
                .test_support(),
        )
        .test_support();
    div()
        .flex()
        .items_center()
        .gap(px(20.))
        .child(list)
        .child(drawing)
}

impl CleisApp {
    /// Mockup 73b: a picture file made into a JPEG at most 2560 px wide, kept in the vault
    /// (every computer of the vault gets it).
    pub fn pick_background_image(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(gpui_kit::PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(tr("Choose an image…").into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await
                && let Some(p) = paths.into_iter().next()
            {
                let made = cx
                    .background_spawn(async move { background_jpeg(&p) })
                    .await;
                this.update(cx, |this, cx| this.set_background_image(made, cx))
                    .ok();
            }
        })
        .detach();
    }

    pub fn set_background_image(&mut self, made: Result<Vec<u8>, String>, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        match made.and_then(|b| {
            s.vault
                .set_org_setting(BACKGROUND_IMAGE, &b)
                .map_err(|e| e.to_string())
        }) {
            Ok(()) => {
                let at = cleis_core::now();
                self.update_prefs(move |p| p.background_image = Some(at), cx);
            }
            Err(e) => self.toast(crate::trf!("Image not read: {}", e), cx),
        }
    }

    pub fn clear_background_image(&mut self, cx: &mut Context<Self>) {
        if let Some(s) = self.session() {
            let _ = s
                .vault
                .set_org_setting::<Option<Vec<u8>>>(BACKGROUND_IMAGE, &None);
        }
        self.update_prefs(|p| p.background_image = None, cx);
    }
}

/// The demo's picture: dusk hills, drawn here (no file, no network).
pub fn demo_background() -> Vec<u8> {
    let (w, h) = (1600u32, 1000u32);
    let img = image::RgbImage::from_fn(w, h, |x, y| {
        let (fx, fy) = (x as f32 / w as f32, y as f32 / h as f32);
        let hill1 = 0.62 + 0.08 * (fx * 5.1).sin() + 0.04 * (fx * 13.0).cos();
        let hill2 = 0.76 + 0.06 * (fx * 3.3 + 1.0).sin();
        let sky = |t: f32| -> [f32; 3] { [40. + 190. * t, 60. + 90. * t, 120. - 30. * t] };
        let c = if fy > hill2 {
            [22., 30., 40.]
        } else if fy > hill1 {
            [44., 58., 76.]
        } else {
            let sun = ((fx - 0.7).powi(2) + (fy - 0.5).powi(2)).sqrt();
            let mut c = sky(fy / hill1);
            if sun < 0.06 {
                c = [250., 214., 160.];
            }
            c
        };
        image::Rgb(c.map(|v| v.clamp(0., 255.) as u8))
    });
    let mut out = std::io::Cursor::new(Vec::new());
    let _ = img.write_to(&mut out, image::ImageFormat::Jpeg);
    out.into_inner()
}

/// A picture file made into the background's JPEG.
pub fn background_jpeg(path: &std::path::Path) -> Result<Vec<u8>, String> {
    let img = image::open(path).map_err(|e| e.to_string())?;
    let img = if img.width() > 2560 {
        img.resize(2560, 2560 * 4, image::imageops::FilterType::Triangle)
    } else {
        img
    };
    let mut out = std::io::Cursor::new(Vec::new());
    img.to_rgb8()
        .write_to(&mut out, image::ImageFormat::Jpeg)
        .map_err(|e| e.to_string())?;
    Ok(out.into_inner())
}

/// Minimal / Standard / Extended, with the charter's tooltips.
fn scope_buttons(p: &Preferences, t: &Tokens, cx: &mut Context<CleisApp>) -> Div {
    let opts = [
        (AccentScope::Minimal, "Minimal", "Focus and window outline"),
        (
            AccentScope::Standard,
            "Standard",
            "Also the main button, switches and selection",
        ),
        (
            AccentScope::Extended,
            "Extended",
            "Also tabs, choices and active rows",
        ),
    ];
    let disabled = p.accent.is_none();
    let mut d = div().flex().gap(px(2.));
    for (scope, label, tip) in opts.iter().copied() {
        let on = p.accent_scope == scope;
        d = d.child(
            div()
                .id(SharedString::from(format!("scope-{label}")))
                .h(px(22.))
                .px(px(12.))
                .flex()
                .items_center()
                .rounded(RADIUS_SM)
                .font_weight(W_MEDIUM)
                .cursor_pointer()
                .when(on, |d| d.text_color(t.accent_text))
                .when(!on, |d| d.text_color(t.text_muted))
                .child(crate::i18n::tr_owned(label))
                .tooltip(move |window, cx| {
                    gpui_kit::component::tooltip::Tooltip::new(tip).build(window, cx)
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.update_prefs(move |p| p.accent_scope = scope, cx);
                }))
                .test_support(),
        );
    }
    let chosen = opts
        .iter()
        .position(|(sc, ..)| *sc == p.accent_scope)
        .unwrap_or(0);
    crate::ui::slide_under(
        "accent-scope",
        t,
        chosen,
        d.p(px(2.))
            .border_1()
            .border_color(t.line_strong)
            .rounded(RADIUS_MD),
    )
    .when(disabled, |d| d.opacity(0.45))
}

impl CleisApp {
    pub fn update_prefs(&mut self, f: impl FnOnce(&mut Preferences), cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        f(&mut s.prefs);
        if let Err(e) = s.vault.set_preferences(&mut s.prefs) {
            s.toast = Some(crate::trf!("Not saved: {}", e).into());
        }
        let prefs = s.prefs.clone();
        self.apply_appearance(&prefs, cx);
    }
}

thread_local! {
    /// The sub-sections last listed under each page, rolled up when the page is left.
    static SUBS_SEEN: std::cell::RefCell<std::collections::HashMap<&'static str, Vec<(String, String)>>> =
        Default::default();
}

/// The highlight of a page of the navigation fading in (the page chosen) or out (the page
/// left), in `LEAVE_MS`.
fn highlight_fade(
    t: &Tokens,
    name: &str,
    since: std::time::Instant,
    out: bool,
) -> impl IntoElement {
    use gpui_kit::AnimationExt;
    div()
        .absolute()
        .inset_0()
        .rounded(RADIUS_MD)
        .bg(t.accent_soft)
        .with_animation(
            gpui_kit::ElementId::Name(format!("set-hl-{name}-{out}-{since:?}").into()),
            gpui_kit::Animation::new(std::time::Duration::from_millis(crate::ui::LEAVE_MS))
                .with_easing(gpui_kit::ease_out_quint()),
            move |d, v| d.opacity(if out { 1. - v } else { v }),
        )
}

/// The sub-sections of the page shown, under its name: a click scrolls to the card, which is
/// outlined for a second (01/12/2026, as in Revel); the card at the top is marked.
fn sub_list(
    subs: &[(String, String)],
    current: Option<&str>,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> Div {
    // Mockup 75a: rows of 26 px 3 px apart, each with its icon, behind a thin guide line,
    // 4 px above the group and 8 px below.
    let mut d = div()
        .flex()
        .flex_col()
        .gap(px(SUB_GAP))
        .mt(px(4.))
        .mb(px(8.))
        .ml(px(15.))
        .pl(px(10.))
        .border_l_1()
        .border_color(t.line);
    for (key, title) in subs {
        let on = current == Some(key.as_str());
        let k = key.clone();
        let fg = if on { t.text } else { t.text_muted };
        d = d.child(
            div()
                .id(SharedString::from(format!("sub-{key}")))
                .flex()
                .items_center()
                .gap(px(8.))
                .h(px(SUB_ROW))
                .pl(px(8.))
                .pr(px(8.))
                .rounded(RADIUS_MD)
                .cursor_pointer()
                .text_size(TEXT_SM)
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .text_color(fg)
                .when(on, |d| d.bg(t.surface_hover))
                .hover(|d| d.bg(t.surface_hover).text_color(t.text))
                .child(icon(crate::ui::sub_icon(title), 13., fg))
                .child(crate::i18n::tr_owned(title))
                .on_click(cx.listener(move |this, _, _, cx| this.go_to_sub(&k, cx)))
                .test_support(),
        );
    }
    d
}

/// A sub-section's row and the room between two (mockup 75a).
const SUB_ROW: f32 = 26.;
const SUB_GAP: f32 = 3.;

impl CleisApp {
    /// Settings: the page `name` shown, its body from the top; the navigation's highlight and
    /// sub-sections move from the page left (03/12/2026).
    pub fn go_to_page(&mut self, name: &'static str, cx: &mut Context<Self>) {
        let Some((old, has_org)) = self.session().map(|s| (s.settings_page, s.org.is_some()))
        else {
            return;
        };
        let name = canonical(name, has_org);
        let old = canonical(old, has_org);
        if old != name {
            self.mark_leaving(format!("fold-subs-{old}"), cx);
            self.mark_leaving(format!("unfold-subs-{name}"), cx);
        }
        if let Some(s) = self.session() {
            if s.settings_page != name {
                s.scrolls
                    .handle("settings-body")
                    .set_offset(gpui_kit::point(px(0.), px(0.)));
            }
            s.settings_page = name;
        }
        cx.notify();
    }

    /// Settings: the page scrolls (smoothly, unless the system asks for less motion) so that
    /// the card `key` sits at its top, then the card is outlined.
    pub fn go_to_sub(&mut self, key: &str, cx: &mut Context<Self>) {
        let Some(y) = crate::ui::subs::top_of(key) else {
            return;
        };
        // Tests and the demo: at once (a smooth scroll ran late on a busy CI, 09/12/2026).
        let at_once = self.no_shortcuts;
        let Some(s) = self.session() else { return };
        let handle = s.scrolls.handle("settings-body");
        let top = f32::from(handle.bounds().origin.y);
        let from = handle.offset();
        let max = f32::from(handle.max_offset().y);
        // 24 px: the page's own top padding.
        let to = (f32::from(from.y) - (y - top - 24.)).clamp(-max, 0.);
        crate::ui::subs::flash(key);
        if at_once || cx.reduce_motion() || (to - f32::from(from.y)).abs() < 2. {
            handle.set_offset(gpui_kit::point(from.x, px(to)));
            cx.notify();
            return;
        }
        let start = f32::from(from.y);
        cx.spawn(async move |this, cx| {
            const STEPS: u32 = 14;
            for i in 1..=STEPS {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(16))
                    .await;
                let k = i as f32 / STEPS as f32;
                // Ease out: fast at first, settling on the card.
                let e = 1. - (1. - k).powi(3);
                handle.set_offset(gpui_kit::point(from.x, px(start + (to - start) * e)));
                if this.update(cx, |_, cx| cx.notify()).is_err() {
                    return;
                }
            }
        })
        .detach();
    }
}
