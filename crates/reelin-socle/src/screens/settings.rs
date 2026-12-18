//! Settings (screens 06, 07–10, 13, 15, 16): pages of the account, then of the organization.

use crate::app::{CleisApp, Session};
use crate::autofill::AutofillState;
use crate::i18n::tr;
use crate::theme::*;
use crate::ui::*;
use cleis_core::settings::TypingSpeed;
use cleis_core::settings::{ACCENTS, AccentScope, FillMethod, Preferences, Theme};
use gpui_kit::KeyDownEvent;
use gpui_kit::TestSupportExt;
use gpui_kit::prelude::*;
use gpui_kit::{Context, Div, SharedString, div, px};

// Account holds what Security was (27/11/2026, mockups 39a, 39b). 01/12/2026 (D-176): the
// pages reordered, each card a sub-section in the navigation; Navigation out of Preferences
// (shown as General), the organization's profile on the organization's own page.
const ACCOUNT: [(&str, &str); 7] = [
    // Lot 74 (D-249, mockup 74i): Account is shown as Security and holds Devices; General
    // (Preferences) holds Navigation and Keyboard shortcuts.
    ("shield", "Account"),
    ("link", super::accounts::PAGE),
    ("sync", "Sync & backups"),
    ("gear", "Preferences"),
    ("fill", "Autofill"),
    // 0.3.0 (mockup Settings-Calendar): the week, the layers From Cleis.
    ("calendar", "Calendar"),
    ("keyboard", "Shortcuts"),
];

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
        p if p == super::org::SYNC_PAGE => "Server",
        "Spaces" => "Members",
        "Encryption" => "Security policy",
        // 13/12/2026: the subscriptions for everyone and the mailbox's calendars, in Mailbox.
        p if p == super::outside::ORG_CALENDAR => super::org_contacts::ORG_CONTACTS,
        p => p,
    }
}

/// Pages of the navigation: `(group, organization key, [(icon, name)])`. Without an
/// organization, Import & export stays under My account with a page to join one (D-54); with
/// several, each has its group (D-69).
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

/// Les pages de Cleis qui ne servent pas à Reelin.
fn hidden_in_reelin(name: &str) -> bool {
    // Sécurité (ouverture du coffre, appareils), Comptes et Synchro : ceux du coffre personnel
    // de Cleis ; le coffre d'essai de Reelin s'ouvre seul, et changer son mot de passe
    // l'empêcherait de s'ouvrir. Ils reviendront avec la connexion au serveur (14/12/2026).
    matches!(
        name,
        "Autofill"
            | "Calendar"
            | "Library files"
            | "Import & export"
            | "Account"
            | "Sync & backups"
    ) || name == super::accounts::PAGE
        || name == super::outside::ORG_CALENDAR
        || name == super::import::ORG_PAGE
}

/// Les Réglages de Cleis dans Reelin : sans ce qui ne lui sert pas, avec ses pages à lui.
#[allow(clippy::too_many_arguments)]
pub fn reelin_page(
    extra: ReelinExtra,
    s: &Session,
    af: &AutofillState,
    path: &std::path::Path,
    hosts: &crate::cloud::CloudHosts,
    updates: Option<Div>,
    t: &Tokens,
    window: &gpui_kit::Window,
    cx: &mut Context<CleisApp>,
) -> Div {
    REELIN.with(|r| *r.borrow_mut() = Some(extra));
    crate::ui::subs::begin(&page_key(s));
    let d = page(s, window, af, path, hosts, updates, t, cx);
    REELIN.with(|r| *r.borrow_mut() = None);
    d
}

pub(crate) fn groups(s: &Session) -> Vec<Group> {
    let mut out = cleis_groups(s);
    if reelin_mode() {
        for g in out.iter_mut() {
            g.2.retain(|(_, n)| !hidden_in_reelin(n));
        }
        out.retain(|g| !g.2.is_empty());
        if let Some((group, pages)) = REELIN.with(|r| {
            r.borrow()
                .as_ref()
                .map(|e| (e.group.clone(), e.pages.clone()))
        }) {
            out.insert(0, (group, None, pages));
        }
    }
    out
}

fn cleis_groups(s: &Session) -> Vec<Group> {
    let mut account: Vec<_> = ACCOUNT
        .iter()
        .copied()
        .filter(|p| p.1 != "Shortcuts")
        .collect();
    // Lot 4 (D-157): the protection of the Library's files, with the Library shown.
    if s.prefs.tabs.library {
        account.push(("folder", "Library files"));
    }
    // D-99: the personal vault's Import & export stays here; each organization has its own.
    account.push(("upload", "Import & export"));
    if s.org.is_none() {
        account.push(("server", "Organization"));
        return vec![(tr("My account").into(), None, account)];
    }
    let mut out = vec![(tr("My account").into(), None, account)];
    for o in s.all_orgs() {
        // Lot 74 (D-249, mockup 74i): Organization (the profile, the server, its backups),
        // People (members, spaces), Security (policy, encryption), Calendar, Mailbox, Billing.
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
        org.push(("upload", super::import::ORG_PAGE));
        out.push((o.m.name.clone(), Some(o.m.key()), org));
    }
    out
}

/// What a page is called in the navigation (its id stays).
pub(crate) fn shown_name(name: &str) -> &str {
    match name {
        n if n == super::import::ORG_PAGE => "Import & export",
        n if n == super::org::SYNC_PAGE => "Sync & backups",
        n if n == super::outside::ORG_CALENDAR => "Calendar",
        n if n == super::org_contacts::ORG_CONTACTS => "Mailbox",
        "Preferences" => "General",
        "Shortcuts" => "Keyboard shortcuts",
        "Library files" => "Library",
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
pub const LOCKED_WITH_PARTS: [&str; 3] = ["Account", super::accounts::PAGE, "Sync & backups"];

/// Whether the settings page `page` (canonical) is locked now.
pub fn page_locked(s: &Session, page: &str) -> bool {
    s.parts_locked && s.prefs.lock_parts && LOCKED_WITH_PARTS.contains(&page)
}

#[allow(clippy::too_many_arguments)]
pub fn page(
    s: &Session,
    window: &gpui_kit::Window,
    af: &AutofillState,
    path: &std::path::Path,
    hosts: &crate::cloud::CloudHosts,
    updates: Option<Div>,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> Div {
    // The page first: its cards name the sub-sections listed under it in the navigation
    // (01/12/2026, as in Revel).
    // Begun by the window, which drew the Updates card before (`page_key`).
    crate::ui::subs::resume();
    // D-67: the organization's backups need the Backups right.
    let manage = s
        .org
        .as_ref()
        .is_some_and(|o| o.can(cleis_core::org::Perm::Backups));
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
        "Autofill" => autofill(s, s.ax_state, t, cx),
        "Calendar" => super::agenda::settings_page(s, t, cx),
        "Library files" => super::lib_files::settings_page(s, t, cx),
        "Import & export" => super::import::page(s, t, cx),
        p if p == super::import::ORG_PAGE => super::import::page(s, t, cx),
        "Sync & backups" => super::sync::page(s, t, s.sync_menu, cx),
        p if p == super::accounts::PAGE => super::accounts::page(s, t, cx),
        "Account" => merged([
            super::account::page(s, s.account_pick, hosts, t, cx),
            super::devices::page(s, path, t, cx),
        ]),
        "Members" => merged([super::org::members(s, t, cx), super::org::spaces(s, t, cx)]),
        p if p == super::outside::ORG_CALENDAR => super::outside::org_calendar_page(s, t, cx),
        p if p == super::org_contacts::ORG_CONTACTS => super::org_contacts::page(s, t, cx),
        "Security policy" => merged([
            super::org::policy(s, t, cx),
            super::org::encryption(s, t, cx),
        ]),
        "Server" if has_org => {
            let mut parts = vec![
                super::org::profile_page(s, t, cx),
                super::org::server(s, t, cx),
            ];
            if manage {
                parts.push(super::org::sync_page(s, path, t, cx));
            }
            merged(parts)
        }
        "Server" | "Organization" => super::org::server(s, t, cx),
        "Billing" => super::bill_rates::settings_page(s, t, cx),
        "Add an organization" => super::org::join_page(s, t, cx),
        _ => merged([
            preferences(s, &s.prefs, s.pref_menu, t, cx).children(updates),
            navigation_page(s, &s.prefs, t, cx),
            super::keys::page(s, af, t, cx),
        ]),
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

fn toggle(
    id: &'static str,
    t: &Tokens,
    on: bool,
    f: fn(&mut Preferences),
    cx: &mut Context<CleisApp>,
) -> impl IntoElement {
    switch(id, t, on)
        .on_click(cx.listener(move |this, _, _, cx| this.update_prefs(f, cx)))
        .test_support()
}

/// Mockup 49d: one "Navigation" card, what the tabs and the sidebar show: the personal vault in
/// its own tab and its name (D-69, mockup 32c), the tabs that can be hidden, the shortcuts.
fn navigation_section(s: &Session, p: &Preferences, t: &Tokens, cx: &mut Context<CleisApp>) -> Div {
    let tip = |text: &'static str| {
        move |window: &mut gpui_kit::Window, cx: &mut gpui_kit::App| {
            gpui_kit::component::tooltip::Tooltip::new(crate::i18n::tr_dynamic(text))
                .build(window, cx)
        }
    };
    let has_org = s.all_orgs().next().is_some();
    let tab_row = |id: &'static str,
                   ico: &'static str,
                   label: &'static str,
                   on: bool,
                   f: fn(&mut Preferences),
                   cx: &mut Context<CleisApp>| {
        row(t, false)
            .child(
                div()
                    .flex_1()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(icon(ico, 16., t.text_muted))
                    .child(tr(label)),
            )
            .child(toggle(id, t, on, f, cx))
    };
    section(t)
        .child(
            div()
                .id("navigation-title")
                .child(section_title(t, tr("Tabs")))
                .tooltip(tip(tr("The tabs at the top of the window")))
                .test_support(),
        )
        // Without an organization there is one vault: no tab of its own to offer.
        .when(has_org, |d| {
            d.child(
                row(t, true)
                    .child(
                        div()
                            .id("vault-tabs-label")
                            .flex_1()
                            .tooltip(tip(tr("Off: one Vault tab, every vault in its sidebar")))
                            .child(tr("Personal vault in its own tab")),
                    )
                    .child(toggle(
                        "vault-tabs",
                        t,
                        p.vault_tabs,
                        |p| p.vault_tabs = !p.vault_tabs,
                        cx,
                    )),
            )
        })
        .child(
            row(t, !has_org)
                .child(div().flex_1().min_w_0().child(tr("Personal vault name")))
                .child(
                    div()
                        .w(px(200.))
                        .when_some(s.vault_name.as_ref(), |d, (i, _)| {
                            d.child(crate::ui::Input::new(i).id("vault-name"))
                        }),
                ),
        )
        .child(tab_row(
            "tab-calendar",
            "calendar",
            "Calendar tab",
            p.tabs.calendar,
            |p| p.tabs.calendar = !p.tabs.calendar,
            cx,
        ))
        .child(tab_row(
            "tab-library",
            "book",
            "Library tab",
            p.tabs.library,
            |p| p.tabs.library = !p.tabs.library,
            cx,
        ))
        .child(tab_row(
            "tab-contacts",
            "users",
            "Contacts tab",
            p.tabs.contacts,
            |p| p.tabs.contacts = !p.tabs.contacts,
            cx,
        ))
        // Lot 70 (D-245): for the Billing space's members, or an admin who can make it.
        .when(crate::billing::offered(s), |d| {
            d.child(tab_row(
                "tab-billing",
                "receipt",
                "Billing tab",
                p.tabs.billing,
                |p| p.tabs.billing = !p.tabs.billing,
                cx,
            ))
        })
        .child(tab_row(
            "tab-health",
            "shield",
            "Health tab",
            p.tabs.health,
            |p| p.tabs.health = !p.tabs.health,
            cx,
        ))
        // Audit L-18 (D-40): Activity can be hidden too, when an organization shows it.
        .when(s.org.is_some(), |d| {
            d.child(tab_row(
                "tab-activity",
                "journal",
                "Activity tab",
                p.tabs.activity,
                |p| p.tabs.activity = !p.tabs.activity,
                cx,
            ))
        })
}

/// Mockups 45a, 45b (27/11/2026): the sidebar's shortcuts as a grid, one row per shortcut, one
/// column per vault (or every vault), a check box in each cell; Contacts' below, the same way.
fn shortcut_rows(s: &Session, p: &Preferences, t: &Tokens, cx: &mut Context<CleisApp>) -> Div {
    const COL: f32 = 128.;
    let tabs = s.vault_tabs();
    let per_vault = p.shortcuts.per_vault(tabs);
    let orgs = s.org_tabs();
    let mut vaults: Vec<(String, &'static str, String)> = Vec::new();
    if per_vault {
        vaults.push(("personal".into(), "user", s.personal_name()));
        for (k, name) in orgs.iter().cloned() {
            vaults.push((k, "users", name));
        }
    } else {
        vaults.push(("all".into(), "list", tr("Every vault").to_owned()));
    }
    // One Vault tab, a set per vault (37i): All items is the vault's own name there.
    let first = usize::from(per_vault && !tabs);
    let head = |label: &str, cols: Vec<(Option<&'static str>, String)>| {
        let mut h = div()
            .h(px(32.))
            .flex()
            .items_center()
            .border_b_1()
            .border_color(t.line)
            .text_size(TEXT_XS)
            .font_weight(W_MEDIUM)
            .text_color(t.text_muted)
            .child(div().flex_1().child(crate::i18n::tr_owned(label)));
        for (ico, name) in cols {
            h = h.child(
                div()
                    .w(px(COL))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(6.))
                    .overflow_hidden()
                    .when_some(ico, |d, i| d.child(icon(i, 14., t.text_muted)))
                    .child(
                        div()
                            .min_w_0()
                            .overflow_hidden()
                            .text_ellipsis()
                            .whitespace_nowrap()
                            .child(name),
                    ),
            );
        }
        h
    };
    let line = |ico: &'static str, label: &str, tip_text: Option<&'static str>| {
        div()
            .h(px(36.))
            .flex()
            .items_center()
            .border_b_1()
            .border_color(t.line)
            .child(
                div()
                    .id(SharedString::from(format!("sc-l-{label}")))
                    .flex_1()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(icon(ico, 16., t.text_muted))
                    .child(crate::i18n::tr_owned(label))
                    .when_some(tip_text, |d, x| d.tooltip(tip(tr(x)))),
            )
    };
    let cell = |id: String, on: bool| {
        div()
            .id(SharedString::from(id))
            .w(px(COL))
            .flex_none()
            .h_full()
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .child(crate::ui::tick_box(t, on))
    };
    let mut grid = div().pl(px(16.)).flex().flex_col().child(head(
        "Vault",
        vaults
            .iter()
            .map(|(_, i, n)| (Some(*i), n.clone()))
            .collect(),
    ));
    for (ix, (ico, label, tip_text)) in [
        ("list", "All items", None),
        ("star", "Favorites", None),
        (
            "clock",
            "Renew soon",
            Some("Subscriptions renewing in the next 30 days"),
        ),
    ]
    .into_iter()
    .enumerate()
    .skip(first)
    {
        let mut r = line(ico, label, tip_text);
        for (key, _, _) in &vaults {
            let k = key.clone();
            r = r.child(
                cell(format!("sc-{key}-{ix}"), p.shortcuts.of(key)[ix])
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let k = k.clone();
                        this.update_prefs(|p| p.shortcuts.toggle(&k, ix), cx);
                        if let Some(s) = this.session() {
                            s.refilter();
                        }
                    }))
                    .test_support(),
            );
        }
        grid = grid.child(r);
    }
    grid = grid
        .child(div().h(px(12.)))
        .child(head("Contacts", vec![(None, tr("Shown").into())]));
    for (ix, (ico, label, tip_text)) in [
        ("users", "All contacts", None),
        ("star", "Favorites", None),
        ("calendar", "Birthdays soon", Some("Next 30 days")),
        ("list", "Uncategorized", Some("Contacts outside any folder")),
    ]
    .into_iter()
    .enumerate()
    {
        grid = grid.child(
            line(ico, label, tip_text).child(
                cell(format!("sc-contacts-{ix}"), p.contact_shortcuts[ix])
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.update_prefs(
                            |p| p.contact_shortcuts[ix] = !p.contact_shortcuts[ix],
                            cx,
                        );
                    }))
                    .test_support(),
            ),
        );
    }
    div()
        .flex()
        .flex_col()
        // Mockup 37i: per vault also with one Vault tab, as soon as there is more than one.
        .when(!orgs.is_empty(), |d| {
            d.child(
                row(t, true)
                    .child(
                        div()
                            .id("shortcuts-label")
                            .flex_1()
                            .tooltip(tip(tr("At the top of the sidebar")))
                            .child(tr("Same for every vault")),
                    )
                    .child(toggle(
                        "shortcuts-same",
                        t,
                        !per_vault,
                        |p| {
                            let tabs = p.vault_tabs;
                            p.shortcuts.toggle_same(tabs)
                        },
                        cx,
                    )),
            )
        })
        .child(grid)
}

/// The logo shown in the app: light (default) or dark, whatever the theme (26/11/2026).
fn logo_buttons(p: &Preferences, t: &Tokens, cx: &mut Context<CleisApp>) -> Div {
    // The highlight slides between the two (D-161).
    let el = div()
        .p(px(2.))
        .bg(t.bg)
        .border_1()
        .border_color(t.line_strong)
        .rounded(RADIUS_MD)
        .flex()
        .gap(px(2.))
        .children([(false, "Light"), (true, "Dark")].map(|(dark, label)| {
            let on = p.dark_logo == dark;
            div()
                .id(SharedString::from(format!("logo-{label}")))
                .h(px(22.))
                .px(px(8.))
                .flex()
                .items_center()
                .gap(px(6.))
                .rounded(RADIUS_SM)
                .font_weight(W_MEDIUM)
                .cursor_pointer()
                .when(on, |d| d.text_color(t.accent_text))
                .when(!on, |d| d.text_color(t.text_muted))
                .child(super::unlock::logo_version(dark, 16.))
                .child(crate::i18n::tr_owned(label))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.update_prefs(move |p| p.dark_logo = dark, cx);
                }))
                .test_support()
        }));
    crate::ui::slide_under("logo", t, usize::from(p.dark_logo), el)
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
                .when(!reelin_mode(), |d| {
                    d.child(
                        row(t, false)
                            .child(div().flex_1().min_w_0().child(tr("Logo")))
                            .child(logo_buttons(p, t, cx)),
                    )
                })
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
                // Mockup 48l: the folder lines of the lists can be turned off.
                .when(!reelin_mode(), |d| {
                    d.child(
                    row(t, false)
                        .child(
                            div()
                                .id("folder-lines-label")
                                .flex_1()
                                .child(tr("Folder lines"))
                                .tooltip(crate::ui::tip(tr(
                                    "In All items, a vault, All contacts: a line with each folder's name before its items",
                                ))),
                        )
                        .child(toggle(
                            "folder-lines",
                            t,
                            p.folder_lines,
                            |p| p.folder_lines = !p.folder_lines,
                            cx,
                        )),
                )
                .child(
                    // D-123 (mockup 53e): items of the same name on one line to unfold.
                    row(t, false)
                        .child(
                            div()
                                .id("group-names-label")
                                .flex_1()
                                .child(tr("Group same names"))
                                .tooltip(crate::ui::tip(tr(
                                    "Items with the same name in a folder: one line to unfold",
                                ))),
                        )
                        .child(toggle(
                            "group-names",
                            t,
                            p.group_names,
                            |p| p.group_names = !p.group_names,
                            cx,
                        )),
                )
                // Mockup 71f (D-239): the search over every tab, and its icon in the top bar.
                .child(
                    row(t, false)
                        .child(
                            div()
                                .id("search-all-label")
                                .flex_1()
                                .child(tr("Search everywhere"))
                                .tooltip(crate::ui::tip(crate::trf!(
                                    "{}: one search over items, pages, contacts, events and settings",
                                    p.app_key("everywhere")
                                ))),
                        )
                        .child(toggle(
                            "pref-search-all",
                            t,
                            p.search_all,
                            |p| p.search_all = !p.search_all,
                            cx,
                        )),
                )
                .child(
                    row(t, false)
                        .when(!p.search_all, |d| d.opacity(0.45))
                        .child(
                            div()
                                .id("search-icon-label")
                                .flex_1()
                                .child(tr("Search icon"))
                                .tooltip(crate::ui::tip(tr("In the top bar, beside the bell"))),
                        )
                        .child(toggle(
                            "pref-search-icon",
                            t,
                            p.search_icon,
                            |p| p.search_icon = !p.search_icon,
                            cx,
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
            // D-179: what Cleis tells by itself. Reelin : ses mises à jour à la place.
            REELIN_SIDE.with(|r| r.borrow_mut().take()).unwrap_or_else(|| section(t)
                .child(section_title(t, tr("Notifications")))
                .child(
                    row(t, true)
                        .child(
                            div()
                                .id("renewal-notice-label")
                                .flex_1()
                                .child(tr("Yearly renewals"))
                                .tooltip(crate::ui::tip(tr(
                                    "A notification two weeks before a yearly subscription renews",
                                ))),
                        )
                        .child(toggle(
                            "renewal-notice",
                            t,
                            p.renewal_notice,
                            |p| p.renewal_notice = !p.renewal_notice,
                            cx,
                        )),
                )
                // 02/12/2026: the calendar's reminders of the day in the bell too.
                .child(
                    row(t, true)
                        .child(
                            div()
                                .id("reminder-notice-label")
                                .flex_1()
                                .child(tr("Calendar reminders"))
                                .tooltip(crate::ui::tip(tr(
                                    "The day's reminders of the calendar (birthdays, renewals, dated rows) in the notifications",
                                ))),
                        )
                        .child(toggle(
                            "reminder-notice",
                            t,
                            p.reminder_notice,
                            |p| p.reminder_notice = !p.reminder_notice,
                            cx,
                        )),
                )),
        ))
        .when(!reelin_mode(), |d| d.child(
            section(t)
                .child(section_title(t, tr("Startup")))
                .child(
                    row(t, true)
                        .child(div().flex_1().min_w_0().child(tr("Open at login")))
                        .child(toggle(
                            "login",
                            t,
                            p.open_at_login,
                            |p| p.open_at_login = !p.open_at_login,
                            cx,
                        )),
                )
                .child(
                    row(t, false)
                        .child(div().flex_1().min_w_0().child(tr("Start in")))
                        .child(pref_select(
                            "start",
                            t,
                            menu_open == Some("start"),
                            start_options(s, p),
                            |p, v| p.start_in = v.to_owned(),
                            cx,
                        )),
                ),
        ))
}

/// Settings › Navigation (01/12/2026, out of Preferences): the tabs, the personal vault's tab,
/// the sidebar's shortcuts.
fn navigation_page(s: &Session, p: &Preferences, t: &Tokens, cx: &mut Context<CleisApp>) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(16.))
        .child(crate::ui::page_heading("Navigation"))
        .child(navigation_section(s, p, t, cx))
        // 01/12/2026: the sidebar's shortcuts in a card of their own.
        .child(
            section(t)
                .child(section_title(t, tr("Sidebar shortcuts")))
                .child(shortcut_rows(s, p, t, cx)),
        )
}

const CURRENCIES: [(&str, &str); 5] = [
    ("EUR", "Euro (€)"),
    ("USD", "US dollar ($)"),
    ("GBP", "Pound sterling (£)"),
    ("CHF", "Swiss franc (CHF)"),
    ("CAD", "Canadian dollar (CA$)"),
];

/// Start in (mockup 37k): with vaults in their own tabs, each vault tab first, then the views.
fn start_options(s: &Session, p: &Preferences) -> Vec<(String, String, bool)> {
    // Mockup 49e: the personal vault always (its own tab, or its section of the one Vault
    // tab); the organizations when they have their own tabs.
    let mut v = vec![("vault:personal".to_owned(), s.personal_name())];
    if s.vault_tabs() {
        for (k, name) in s.org_tabs() {
            v.push((format!("vault:{k}"), name));
        }
    }
    let first = v.len();
    let mut out: Vec<(String, String, bool)> = v
        .into_iter()
        .map(|(k, n)| {
            // All items and Favorites are gone from the menu (07/12/2026): they start in My vault.
            let on = p.start_in == k
                || (k == "vault:personal" && matches!(p.start_in.as_str(), "all" | "favorites"));
            (k, n, on)
        })
        .collect();
    if first > 0 {
        out.push(("-".into(), String::new(), false));
    }
    // 04/12/2026: every tab shown in the navigation, in the tabs' order.
    for (k, name) in START_IN {
        let shown = match k {
            "library" => p.tabs.library,
            "calendar" => p.tabs.calendar,
            "contacts" => p.tabs.contacts,
            "health" => p.tabs.health,
            "billing" => p.tabs.billing && crate::billing::space(s).is_some(),
            "activity" => p.tabs.activity && s.all_orgs().next().is_some(),
            _ => true,
        };
        if shown {
            out.push((k.into(), tr(name).into(), p.start_in == k));
        }
    }
    // A vault tab no longer there (tabs off, organization left): shown as All items.
    if !out.iter().any(|o| o.2)
        && let Some(o) = out.iter_mut().find(|o| o.0 == "all")
    {
        o.2 = true;
    }
    out
}

// 07/12/2026 (user's request): All items and Favorites are no longer places to start in.
const START_IN: [(&str, &str); 6] = [
    ("library", "Library"),
    ("calendar", "Calendar"),
    ("contacts", "Contacts"),
    ("billing", "Billing"),
    ("health", "Health"),
    ("activity", "Activity"),
];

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
        .child(super::media_view::remember(id))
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
                if let Some(f) = super::media_view::fraction(id, ev.position) {
                    put(this, f, cx);
                }
            }),
        )
        .on_drag(super::media_view::BarDrag(id), |_, _, _, cx| {
            cx.new(|_| super::dnd::NoGhost)
        })
        .on_drag_move::<super::media_view::BarDrag>(cx.listener(
            move |this, ev: &gpui_kit::DragMoveEvent<super::media_view::BarDrag>, _, cx| {
                if ev.drag(cx).0 == id
                    && let Some(f) = super::media_view::fraction(id, ev.event.position)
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

/// Turns a key press into the stored form (`Ctrl+Shift+K`); `None` without a modifier, since a
/// system-wide shortcut on a bare key would swallow that key everywhere.
pub fn shortcut_from(ev: &KeyDownEvent) -> Option<String> {
    let k = &ev.keystroke;
    let m = &k.modifiers;
    let key = match k.key.as_str() {
        "space" => tr("Space").to_owned(),
        "shift" | "control" | "alt" | "platform" | "function" | "escape" => return None,
        s if s.chars().count() == 1 => s.to_uppercase(),
        s if s.starts_with('f') && s[1..].parse::<u8>().is_ok() => s.to_uppercase(),
        _ => return None,
    };
    let mut parts = vec![];
    // Stored with "Ctrl" for ⌘ on macOS (see `Shortcut` in cleis-core).
    if m.control || (cfg!(target_os = "macos") && m.platform) {
        parts.push("Ctrl");
    }
    if m.alt {
        parts.push("Alt");
    }
    if m.shift {
        parts.push("Shift");
    }
    if parts.is_empty() || (parts == ["Shift"]) {
        return None;
    }
    let mut s = parts.join("+");
    s.push('+');
    s.push_str(&key);
    Some(s)
}

/// `ax`: whether filling needs Accessibility here (a Mac), and whether it works.
fn autofill(s: &Session, ax: (bool, bool), t: &Tokens, cx: &mut Context<CleisApp>) -> Div {
    let (ax_needed, ax_ok) = ax;
    let p = &s.prefs;
    let a = &p.autofill;
    let method_btns = div().flex().gap(px(2.)).children(
        [
            (FillMethod::Automatic, "Automatic", "Writes into the field through the system accessibility interface; types the keys when the app does not allow it"),
            (FillMethod::Type, "Typing", "Simulates the keyboard"),
            (FillMethod::Paste, "Paste", "Clipboard, cleared right after"),
        ]
        .into_iter()
        .map(|(m, label, tip)| {
            let on = a.method == m;
            div()
                .id(SharedString::from(format!("method-{label}")))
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
                    this.update_prefs(move |p| p.autofill.method = m, cx);
                }))
                .test_support()
        }),
    );
    let speed_btns = div().flex().gap(px(2.)).children(
        [
            (TypingSpeed::Slow, "Slow"),
            (TypingSpeed::Normal, "Normal"),
            (TypingSpeed::Fast, "Fast"),
        ]
        .into_iter()
        .map(|(v, label)| {
            let on = a.typing_speed == v;
            div()
                .id(SharedString::from(format!("speed-{label}")))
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
                    this.update_prefs(move |p| p.autofill.typing_speed = v, cx);
                }))
                .test_support()
        }),
    );
    // The highlight slides to the option chosen (D-161).
    let seg = |key: &str, chosen: usize, inner: Div| {
        crate::ui::slide_under(
            key,
            t,
            chosen,
            inner
                .p(px(2.))
                .border_1()
                .border_color(t.line_strong)
                .rounded(RADIUS_MD),
        )
    };
    let method_ix = [FillMethod::Automatic, FillMethod::Type, FillMethod::Paste]
        .iter()
        .position(|m| *m == a.method)
        .unwrap_or(0);
    let speed_ix = [TypingSpeed::Slow, TypingSpeed::Normal, TypingSpeed::Fast]
        .iter()
        .position(|v| *v == a.typing_speed)
        .unwrap_or(1);

    // Linked apps (screen 16): learned at the first fill from Quick Access.
    let space_name = |id| {
        s.spaces
            .iter()
            .find(|sp| sp.id == id)
            .map(|sp| crate::i18n::space(&sp.name))
            .unwrap_or_default()
    };
    let mut links: Vec<(String, String, String, String, cleis_core::EntryId)> = s
        .entries
        .iter()
        .flat_map(|e| {
            e.linked_apps.iter().map(move |l| {
                (
                    l.display_name.clone(),
                    l.program.clone(),
                    e.name.clone(),
                    space_name(e.space),
                    e.id,
                )
            })
        })
        .collect();
    // D-177: an app's accounts together, under its name.
    links.sort_by_key(|l| {
        (
            cleis_core::text::fold(&l.0),
            l.1.to_lowercase(),
            cleis_core::text::fold(&l.2),
        )
    });
    let accounts = |program: &str| {
        links
            .iter()
            .filter(|l| l.1.eq_ignore_ascii_case(program))
            .count()
    };
    let counts: Vec<usize> = links.iter().map(|l| accounts(&l.1)).collect();
    let mut table = div().flex().flex_col();
    let head = |label: &str, w: Option<f32>| {
        let d = div()
            .text_size(TEXT_XS)
            .font_weight(W_MEDIUM)
            .text_color(t.text_muted)
            .child(crate::i18n::tr_owned(label));
        match w {
            Some(w) => d.w(px(w)).flex_none(),
            None => d.flex_1().min_w_0(),
        }
    };
    table = table.child(
        div()
            .flex()
            .items_center()
            .h(px(28.))
            .gap(px(12.))
            .border_b_1()
            .border_color(t.line)
            .child(head("App", None))
            .child(head("Program", Some(170.)))
            .child(head("Item", Some(170.)))
            .child(head("Space", Some(120.)))
            .child(div().w(px(28.)).flex_none()),
    );
    let mut last_program = String::new();
    for (i, (app, program, item, space, id)) in links.into_iter().enumerate() {
        let letter = app.chars().next().unwrap_or('?');
        let prog = program.clone();
        // The app's name and program on its first account only; the others under it.
        let first = !last_program.eq_ignore_ascii_case(&program);
        last_program = program.clone();
        let n = counts[i];
        let (app, program) = if first {
            (app, program)
        } else {
            (String::new(), String::new())
        };
        table = table.child(
            div()
                .flex()
                .items_center()
                .h(px(36.))
                .gap(px(12.))
                .border_b_1()
                .border_color(t.line)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .when(first, |d| {
                            d.child(site_icon(t, letter, 20.))
                                .child(app)
                                .when(n > 1, |d| {
                                    d.child(chip(
                                        t,
                                        Tone::Neutral,
                                        crate::trf!("{} accounts", n),
                                        false,
                                    ))
                                })
                        }),
                )
                .child(
                    div()
                        .w(px(170.))
                        .flex_none()
                        .font_family(FONT_MONO)
                        .text_size(TEXT_SM)
                        .text_color(t.text_muted)
                        .overflow_hidden()
                        .text_ellipsis()
                        .whitespace_nowrap()
                        .child(program),
                )
                .child(div().w(px(170.)).flex_none().child(item))
                .child(
                    div()
                        .w(px(120.))
                        .flex_none()
                        .text_color(t.text_muted)
                        .child(space),
                )
                .child(
                    icon_button(SharedString::from(format!("unlink-{i}")), t, "x", true)
                        .tooltip(|window, cx| {
                            gpui_kit::component::tooltip::Tooltip::new(tr("Unlink"))
                                .build(window, cx)
                        })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.unlink_app(id, prog.clone(), cx);
                        }))
                        .test_support(),
                ),
        );
    }
    let empty_links = s.entries.iter().all(|e| e.linked_apps.is_empty());

    div()
        .flex()
        .flex_col()
        .gap(px(16.))
        .child(
            div()
                .flex()
                .items_center()
                .child(
                    div()
                        .flex_1()
                        .text_size(TEXT_XL)
                        .line_height(px(26.))
                        .font_weight(W_STRONG)
                        .child(tr("Autofill")),
                )
                .child(
                    switch("af-on", t, a.enabled)
                        .on_click(cx.listener(|this, _, _, cx| this.toggle_autofill(cx)))
                        .test_support(),
                ),
        )
        // D-249: Filling beside Detection.
        .child(crate::ui::two(
            section(t)
                .when(!a.enabled, |d| d.opacity(0.45))
                .child(section_title(t, tr("Filling")))
                .child(
                    row(t, true)
                        .child(div().flex_1().min_w_0().child(tr("Method")))
                        .child(seg("af-method", method_ix, method_btns)),
                )
                .child(
                    row(t, false)
                        .child(div().flex_1().min_w_0().child(tr("Then fill the 2FA code")))
                        .child(toggle(
                            "af-totp",
                            t,
                            a.fill_totp_after,
                            |p| p.autofill.fill_totp_after = !p.autofill.fill_totp_after,
                            cx,
                        )),
                )
                .child(
                    row(t, false)
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(tr("Press Enter after filling")),
                        )
                        .child(toggle(
                            "af-enter",
                            t,
                            a.press_enter,
                            |p| p.autofill.press_enter = !p.autofill.press_enter,
                            cx,
                        )),
                )
                .child(
                    row(t, false)
                        .child(div().flex_1().min_w_0().child(tr("Typing speed")))
                        .child(seg("af-speed", speed_ix, speed_btns)),
                ),
            section(t)
                .when(!a.enabled, |d| d.opacity(0.45))
                .child(section_title(t, tr("Detection")))
                .child(
                    row(t, true)
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(tr("Match websites in browsers")),
                        )
                        .child(toggle(
                            "af-url",
                            t,
                            a.match_browser_urls,
                            |p| p.autofill.match_browser_urls = !p.autofill.match_browser_urls,
                            cx,
                        )),
                )
                .child(
                    row(t, false)
                        .child(
                            div()
                                .flex_1()
                                .child(tr("Ask before filling an app that is not linked")),
                        )
                        .child(toggle(
                            "af-ask",
                            t,
                            a.ask_unlinked,
                            |p| p.autofill.ask_unlinked = !p.autofill.ask_unlinked,
                            cx,
                        )),
                ),
        ))
        .child(
            section(t)
                .child(section_title(t, tr("Linked apps")))
                .when(empty_links, |d| {
                    d.child(
                        div()
                            .py(px(8.))
                            .text_color(t.text_muted)
                            .child(tr("None yet")),
                    )
                })
                .when(!empty_links, |d| d.child(table)),
        )
        // Paused (D-38): shown greyed, as in the mockup (screen 19).
        .when(ax_needed || s.ax_attention, |d| {
            d.child(permissions_section(s, ax_ok, t, cx))
        })
}

/// Mac: Settings › Autofill › System permissions. Switching Autofill on without Accessibility
/// (28/11/2026) makes this row pulse in a livelier accent until the permission works.
fn permissions_section(s: &Session, ok: bool, t: &Tokens, cx: &mut Context<CleisApp>) -> Div {
    let allowed = !s.ax_attention && ok;
    let row_el = row(t, true)
        .child(div().flex_1().min_w_0().child(tr("Accessibility")))
        .child(if allowed {
            chip(t, Tone::Ok, tr("Allowed"), true).into_any_element()
        } else {
            button("ax-allow", t, BtnKind::Default, true)
                .child(tr("Allow"))
                .tooltip(tip(tr(
                    "Turn Cleis on in Privacy & Security › Accessibility. After an update, remove it with − and add it again",
                )))
                .on_click(cx.listener(|this, _, _, cx| {
                    cleis_autofill::request_accessibility();
                    cx.open_url(ACCESSIBILITY_PANE);
                    // Allow asks for Autofill: on once the permission works (3 s checks).
                    if let Some(s) = this.session() {
                        s.ax_attention = true;
                    }
                    this.watch_accessibility(cx);
                    cx.notify();
                }))
                .test_support()
                .into_any_element()
        });
    let body = div()
        .id("ax-row")
        // The outline around the row, its text level with the other rows'.
        .mx(px(-12.))
        .px(px(10.))
        .rounded(RADIUS_MD)
        .border_2()
        .border_color(gpui_kit::transparent_black())
        .child(row_el)
        .test_support();
    let row_any = if s.ax_attention {
        use gpui_kit::AnimationExt;
        let glow = attention_color(t);
        body.with_animation(
            "ax-pulse",
            gpui_kit::Animation::new(std::time::Duration::from_millis(1600))
                .repeat()
                .with_easing(gpui_kit::pulsating_between(0.25, 1.)),
            move |d, v| d.border_color(glow.opacity(v)),
        )
        .into_any_element()
    } else {
        body.into_any_element()
    };
    section(t)
        .child(section_title(t, tr("System permissions")))
        .child(row_any)
}

/// System Settings › Privacy & Security › Accessibility.
const ACCESSIBILITY_PANE: &str =
    "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility";

/// Accessibility checked every 3 s, 100 times (5 min), after Allow (03/12/2026).
const AX_EVERY: std::time::Duration = std::time::Duration::from_secs(3);
const AX_CHECKS: u32 = 100;

/// The accent, livelier: more saturated and lighter (the Accessibility row's pulse).
fn attention_color(t: &Tokens) -> gpui_kit::Hsla {
    let mut c = t.focus;
    c.s = (c.s * 1.3 + 0.15).min(1.);
    c.l = (c.l + 0.12).min(0.78);
    c.a = 1.;
    c
}

impl CleisApp {
    /// Autofill's switch. On a Mac, switching it on needs Accessibility: without it the switch
    /// stays off and the permission's row pulses; Autofill turns on once the permission works.
    pub fn toggle_autofill(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        if s.prefs.autofill.enabled {
            s.ax_attention = false;
            s.ax_watch = None;
            self.update_prefs(
                |p| {
                    p.autofill.enabled = false;
                    p.autofill.ax_off = false;
                },
                cx,
            );
            return;
        }
        let check = self.ax_allowed;
        if !self.ax_needed || check() {
            self.update_prefs(|p| p.autofill.enabled = true, cx);
            return;
        }
        let Some(s) = self.session() else { return };
        s.ax_attention = true;
        self.watch_accessibility(cx);
        cx.notify();
    }

    /// Checks Accessibility every 3 s for 5 min (03/12/2026, after Allow, the switch, or a start
    /// where it did not work): System Settings tells the app nothing when Cleis is turned on
    /// there. Once it works, Autofill turns on if it was asked for (the switch, Allow, or turned
    /// off by Cleis), and the row says Allowed.
    pub fn watch_accessibility(&mut self, cx: &mut Context<Self>) {
        let check = self.ax_allowed;
        let Some(s) = self.session() else { return };
        s.ax_watch = Some(cx.spawn(async move |this, cx| {
            for _ in 0..AX_CHECKS {
                cx.background_executor().timer(AX_EVERY).await;
                let ok = cx.background_spawn(async move { check() }).await;
                let done = this
                    .update(cx, |app, cx| {
                        let Some(s) = app.session() else { return true };
                        if !ok {
                            return false;
                        }
                        if s.ax_attention || s.prefs.autofill.ax_off {
                            app.accessibility_granted(cx);
                        } else {
                            cx.notify();
                        }
                        true
                    })
                    .unwrap_or(true);
                if done {
                    return;
                }
            }
            // Still refused after 5 min: most often a grant left from another build.
            let _ = this.update(cx, |app, cx| {
                if let Some(s) = app.session() {
                    s.ax_watch = None;
                }
                app.toast_for(
                    tr("Accessibility still refused: remove Cleis with − in System Settings, add it again, then restart Cleis").to_string(),
                    12,
                    cx,
                );
            });
        }));
    }

    /// The permission works: the pulse stops and Autofill turns on.
    pub fn accessibility_granted(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        s.ax_attention = false;
        s.ax_watch = None;
        self.update_prefs(
            |p| {
                p.autofill.enabled = true;
                p.autofill.ax_off = false;
            },
            cx,
        );
        self.toast(tr("Autofill is on"), cx);
    }

    /// Renames the personal vault (its first space); an empty name puts the current one back.
    pub fn rename_personal(&mut self, name: &str, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let home = s.vault.home_space();
        if name.is_empty() || name == s.personal_name() {
            return;
        }
        match s.vault.rename_space(home, name) {
            Ok(()) => {
                let _ = crate::sync::reload(s);
                s.toast = Some(tr("Renamed").into());
            }
            Err(e) => s.toast = Some(crate::trf!("Not renamed: {}", e).into()),
        }
        cx.notify();
    }

    pub fn update_prefs(&mut self, f: impl FnOnce(&mut Preferences), cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        f(&mut s.prefs);
        // The folder lines, the sort: the list follows at once.
        s.refilter();
        // D-69: the vault tabs come and go with their setting.
        let scope = match (s.vault_tabs(), &s.scope) {
            (false, _) => crate::app::Scope::All,
            (true, crate::app::Scope::All) => crate::app::Scope::Personal,
            (true, sc) => sc.clone(),
        };
        if s.scope != scope {
            s.scope = scope;
            s.refilter();
        }
        if !s.prefs.tabs.activity && s.tab == crate::app::Tab::Activity {
            s.tab = crate::app::Tab::Vault;
        }
        if !s.prefs.tabs.library && s.tab == crate::app::Tab::Library {
            s.tab = crate::app::Tab::Vault;
        }
        if !s.prefs.tabs.calendar && s.tab == crate::app::Tab::Calendar {
            s.tab = crate::app::Tab::Vault;
        }
        if let Err(e) = s.vault.set_preferences(&mut s.prefs) {
            s.toast = Some(crate::trf!("Not saved: {}", e).into());
        }
        let prefs = s.prefs.clone();
        self.apply_appearance(&prefs, cx);
        self.sync_open_at_login();
        self.keep_start_key();
        if !self.no_shortcuts {
            self.sync_autofill(cx);
        }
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
