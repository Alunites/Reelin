//! Screen 12 — Health report: weak, reused, old passwords and items without 2FA, by space;
//! a figure filters the list, "Change" opens the item with a new password ready.

use crate::app::{CleisApp, Filter, Session, Tab};
use crate::i18n::tr;
use crate::theme::*;
use crate::ui::*;
use cleis_core::health::{Issue, Policy, scan_by};
use cleis_core::{EntryId, SpaceId};
use gpui_kit::TestSupportExt;
use gpui_kit::prelude::*;
use gpui_kit::{Context, SharedString, Window, div, px};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum IssueKind {
    #[default]
    Any,
    Weak,
    Reused,
    Old,
    NoTwoFactor,
}

#[derive(Default)]
pub struct HealthUi {
    /// Vault shown: the personal vault or one organization (mockup 32e); `None`: all.
    pub vault: Option<crate::app::Scope>,
    pub vault_menu: bool,
    pub space: Option<SpaceId>,
    pub only: IssueKind,
    pub space_menu: bool,
    /// "Change" (mockup 43a): the item, and the box with the new password proposed.
    pub change: Option<(
        EntryId,
        gpui_kit::Entity<gpui_kit::component::input::InputState>,
    )>,
    pub subs: Vec<gpui_kit::Subscription>,
    /// D-114 (mockup 50d): the box where a password is typed to find the items using it
    /// (made at the next render; its text is never kept elsewhere).
    pub find: Option<(
        gpui_kit::Entity<gpui_kit::component::input::InputState>,
        gpui_kit::Subscription,
    )>,
    /// The password typed shown in clear.
    pub find_shown: bool,
    /// Passwords of the report shown in clear (30/11/2026: which one is reused), one by one or
    /// all; masked again when Health is left.
    pub revealed: std::collections::BTreeSet<EntryId>,
    pub reveal_all: bool,
}

/// Width of the Password column.
const PW_W: f32 = 170.;
/// Widths of the Item and Last changed columns (the Issues column takes the rest).
const ITEM_W: f32 = 210.;
const CHANGED_W: f32 = 120.;

fn matches(i: &Issue, k: IssueKind) -> bool {
    matches!(
        (i, k),
        (_, IssueKind::Any)
            | (Issue::Weak, IssueKind::Weak)
            | (Issue::Reused { .. }, IssueKind::Reused)
            | (Issue::Old, IssueKind::Old)
            | (Issue::NoTwoFactor, IssueKind::NoTwoFactor)
    )
}

fn tip(
    text: &'static str,
) -> impl Fn(&mut Window, &mut gpui_kit::App) -> gpui_kit::AnyView + 'static {
    move |window, cx| {
        gpui_kit::component::tooltip::Tooltip::new(crate::i18n::tr_dynamic(text)).build(window, cx)
    }
}

pub fn page(s: &Session, t: &Tokens, cx: &mut Context<CleisApp>) -> impl IntoElement + use<> {
    let ui = &s.health;
    let entries: Vec<_> = s
        .entries
        .iter()
        .filter(|e| ui.vault.as_ref().is_none_or(|v| s.scope_has(v, e.space)))
        .filter(|e| ui.space.is_none_or(|sp| e.space == sp))
        // Mockup 63: a locked part is not judged.
        .filter(|e| !s.hides("vault", e.space))
        .cloned()
        .collect();
    // Audit L-3: an organization's items are judged by its policy.
    let own = Policy::default();
    // D-69: each organization's items by its own policy.
    let orgs: Vec<(String, Policy)> = s
        .all_orgs()
        .filter_map(|o| {
            o.policy().map(|p| {
                (
                    o.m.key(),
                    Policy {
                        min_length: p.min_length as usize,
                        max_age_days: p.max_age_days,
                        ..Policy::default()
                    },
                )
            })
        })
        .collect();
    let (findings, sum) = scan_by(
        &entries,
        |e| {
            s.org_of(e.space)
                .and_then(|o| orgs.iter().find(|(k, _)| *k == o.m.key()))
                .map_or(&own, |(_, p)| p)
        },
        cleis_core::now(),
    );
    let space_name = |id: SpaceId| {
        s.spaces
            .iter()
            .find(|sp| sp.id == id)
            .map(|sp| crate::i18n::space(&sp.name))
            .unwrap_or_default()
    };
    let head_cell = |w: f32, label: &str| {
        let d = div()
            .px(px(12.))
            .whitespace_nowrap()
            .overflow_hidden()
            .text_ellipsis()
            .child(crate::i18n::tr_owned(label));
        if w > 0. {
            d.w(px(w)).flex_none()
        } else {
            d.flex_1()
        }
    };
    let mut table = div().flex().flex_col().child(
        div()
            .h(px(30.))
            .flex()
            .items_center()
            .border_b_1()
            .border_color(t.line)
            .text_size(TEXT_XS)
            .font_weight(W_MEDIUM)
            .text_color(t.text_muted)
            .child(head_cell(ITEM_W, "Item"))
            .child(password_head(&s.health, t, cx))
            .child(head_cell(0., "Issues"))
            .child(head_cell(140., "Space"))
            .child(head_cell(CHANGED_W, "Last changed"))
            .child(head_cell(100., "")),
    );
    let shown: Vec<_> = findings
        .iter()
        .filter(|f| f.issues.iter().any(|i| matches(i, ui.only)))
        .collect();
    for f in shown.iter().take(200) {
        let Some(e) = entries.iter().find(|e| e.id == f.entry) else {
            continue;
        };
        table = table.child(item_row(
            e,
            &f.issues,
            space_name(e.space),
            140.,
            ui.change.as_ref(),
            shown_pw(s, e),
            t,
            cx,
        ));
    }
    if shown.is_empty() {
        table = table.child(
            div()
                .p(px(24.))
                .flex()
                .justify_center()
                .gap(px(8.))
                .text_color(t.text_muted)
                .child(icon("check", 16., t.success_text))
                .child(tr("Nothing to fix")),
        );
    }
    // D-114 (mockup 50d): a password typed in the box shows the items using it instead.
    let typed = ui
        .find
        .as_ref()
        .map(|(i, _)| zeroize::Zeroizing::new(i.read(cx).value().to_string()))
        .unwrap_or_default();
    let found = (!typed.is_empty()).then(|| {
        let users = cleis_core::health::using_password(&entries, &typed);
        found_card(s, &users, &findings, t, cx)
    });
    // Mockup 32e: with an organization, the vault comes first (personal, then each one).
    use crate::app::Scope;
    let mut vaults: Vec<(Option<Scope>, String, Option<&str>, String)> =
        vec![(None, tr("All vaults").into(), None, "hv-all".into())];
    vaults.push((
        Some(Scope::Personal),
        s.personal_name(),
        Some("user"),
        "hv-personal".into(),
    ));
    for (key, name) in s.org_tabs() {
        vaults.push((
            Some(Scope::Org(key.clone())),
            name,
            Some("folder"),
            format!("hv-{key}"),
        ));
    }
    // D-184 (mockup 55d A): Settings' frame. On the left, what the report shows: its kinds
    // (their numbers), the vault, the space; in the middle, the list.
    use super::contacts::{group_head, side_item};
    let kinds: [(&'static str, &str, &str, usize, IssueKind); 5] = [
        ("st-all", "pulse", "Summary", shown.len(), IssueKind::Any),
        ("st-weak", "warn", "Weak", sum.weak, IssueKind::Weak),
        ("st-reused", "copy", "Reused", sum.reused, IssueKind::Reused),
        (
            "st-old",
            "clock",
            "Over a year old",
            sum.old,
            IssueKind::Old,
        ),
        (
            "st-2fa",
            "totp",
            "No 2FA",
            sum.no_two_factor,
            IssueKind::NoTwoFactor,
        ),
    ];
    let mut nav = div()
        .flex()
        .flex_col()
        .gap(px(2.))
        .child(group_head(t, "Report"));
    for (id, ico, label, n, kind) in kinds {
        nav = nav.child(
            side_item(id, t, Some(ico), label, Some(n), ui.only == kind)
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(s) = this.session() {
                        s.health.only = kind;
                    }
                    cx.notify();
                }))
                .test_support(),
        );
    }
    if s.org.is_some() {
        nav = nav.child(group_head(t, "Vaults"));
        for (scope, name, ico, id) in vaults {
            let on = scope == ui.vault;
            nav = nav.child(
                side_item(id, t, Some(ico.unwrap_or("list")), name, None, on)
                    .on_click(
                        cx.listener(move |this, _, _, cx| this.health_vault(scope.clone(), cx)),
                    )
                    .test_support(),
            );
        }
    }
    nav = nav.child(group_head(t, "Spaces")).child(
        side_item(
            "hs-all",
            t,
            Some("folder"),
            tr("All spaces"),
            None,
            ui.space.is_none(),
        )
        .on_click(cx.listener(|this, _, _, cx| this.health_space(None, cx)))
        .test_support(),
    );
    for sp in s
        .spaces
        .iter()
        .filter(|sp| !sp.for_contacts && ui.vault.as_ref().is_none_or(|v| s.scope_has(v, sp.id)))
    {
        let id = sp.id;
        nav = nav.child(
            side_item(
                format!("hs-{id}"),
                t,
                Some(crate::ui::folder_icon(sp.icon.as_deref())),
                crate::i18n::space(&sp.name),
                None,
                ui.space == Some(id),
            )
            .on_click(cx.listener(move |this, _, _, cx| this.health_space(Some(id), cx)))
            .test_support(),
        );
    }
    let title = match ui.only {
        IssueKind::Weak => tr("Weak passwords"),
        IssueKind::Reused => tr("Reused passwords"),
        IssueKind::Old => tr("Passwords over a year old"),
        IssueKind::NoTwoFactor => tr("Without 2FA"),
        _ => tr("Health report"),
    };
    let body = div()
        .flex()
        .flex_col()
        .gap(px(16.))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(12.))
                .child(
                    div()
                        .flex_1()
                        .text_size(TEXT_XL)
                        .line_height(px(26.))
                        .font_weight(W_STRONG)
                        .child(title),
                )
                .child(
                    button("health-scan", t, BtnKind::Default, false)
                        .child(icon("refresh", 16., t.text))
                        .child(tr("Scan"))
                        .tooltip(tip(tr("Check again (the report also updates by itself)")))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.toast(tr("Scanned"), cx);
                        }))
                        .test_support(),
                ),
        )
        .child(find_box(ui, t, cx))
        .when_some(found, |d, card| d.child(card))
        .when(typed.is_empty(), |d| {
            d.child(
                section(t)
                    .p_0()
                    .overflow_hidden()
                    .child(table)
                    .id("health-list")
                    .test_support(),
            )
        });
    crate::ui::tool_frame("health", s, t, nav, body, cx)
}

impl CleisApp {
    fn health_vault(&mut self, v: Option<crate::app::Scope>, cx: &mut Context<Self>) {
        if let Some(s) = self.session() {
            // A space of another vault is no longer shown.
            if let (Some(sp), Some(scope)) = (s.health.space, v.as_ref())
                && !s.scope_has(scope, sp)
            {
                s.health.space = None;
            }
            s.health.vault = v;
            s.health.vault_menu = false;
        }
        cx.notify();
    }

    fn health_space(&mut self, sp: Option<SpaceId>, cx: &mut Context<Self>) {
        if let Some(s) = self.session() {
            s.health.space = sp;
            s.health.space_menu = false;
        }
        cx.notify();
    }

    /// "Change" (mockup 43a): a card under the button proposes a new password, editable;
    /// nothing changes before Apply.
    pub fn open_health_change(&mut self, id: EntryId, window: &mut Window, cx: &mut Context<Self>) {
        let Ok(p) = cleis_core::generator::generate(&Default::default()) else {
            return;
        };
        let field = cx.new(|cx| {
            gpui_kit::component::input::InputState::new(window, cx).default_value(p.to_string())
        });
        field.update(cx, |i, cx| i.focus(window, cx));
        let sub = cx.subscribe_in(
            &field,
            window,
            |this, _, ev: &gpui_kit::component::input::InputEvent, _, cx| {
                if matches!(
                    ev,
                    gpui_kit::component::input::InputEvent::PressEnter { .. }
                ) {
                    this.apply_health_change(cx);
                }
            },
        );
        if let Some(s) = self.session() {
            s.health.change = Some((id, field));
            s.health.subs.push(sub);
        }
        cx.notify();
    }

    /// ↻: another password in the box.
    pub fn shuffle_health_change(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(field) = self
            .session()
            .and_then(|s| s.health.change.as_ref().map(|(_, f)| f.clone()))
        else {
            return;
        };
        if let Ok(p) = cleis_core::generator::generate(&Default::default()) {
            field.update(cx, |i, cx| i.set_value(p.to_string(), window, cx));
        }
    }

    /// Apply: the box's password becomes the item's (the old one goes to its history).
    pub fn apply_health_change(&mut self, cx: &mut Context<Self>) {
        let Some((id, field)) = self.session().and_then(|s| s.health.change.take()) else {
            return;
        };
        let p = field.read(cx).value().to_string();
        if p.is_empty() {
            if let Some(s) = self.session() {
                s.health.change = Some((id, field));
            }
            return;
        }
        self.update_entry(id, |e| e.set_password(p, None), cx);
        self.toast(tr("Password changed"), cx);
        cx.notify();
    }

    /// Opens the item in the vault: with a new generated password (the old one stays in its
    /// history) when the password is the problem, on the 2FA key box otherwise.
    pub fn fix_from_health(
        &mut self,
        id: EntryId,
        password: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(s) = self.session() else { return };
        s.tab = Tab::Vault;
        s.filter = Filter::All;
        s.selected = Some(id);
        s.history_tab = false;
        s.link_contact_menu = false;
        s.refilter();
        cx.notify();
        if password {
            self.ensure_editor(window, cx);
            self.generate_password(id, window, cx);
        }
    }
}

/// Mockup 43a, D-140: in the Vault, under the item's password box; the password proposed (edit it
/// by hand if wanted), ↻ for another, Cancel and Apply.
pub fn change_card(
    e: &cleis_core::Entry,
    field: &gpui_kit::Entity<gpui_kit::component::input::InputState>,
    reveal: bool,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> impl IntoElement {
    use crate::ui::Input;
    let len = field.read(cx).value().chars().count();
    // D-184: where the site changes it (W3C "A Well-Known URL for Changing Passwords": the
    // site sends it on to its own page when it has one).
    let change_url = e.urls.first().and_then(|u| {
        let u = if u.contains("://") {
            u.clone()
        } else {
            format!("https://{u}")
        };
        let host = u.split("://").nth(1)?.split('/').next()?.to_owned();
        (!host.is_empty()).then(|| format!("https://{host}/.well-known/change-password"))
    });
    let current = if reveal {
        e.password.clone()
    } else {
        "•".repeat(e.password.chars().count().clamp(8, 16))
    };
    gpui_kit::deferred(crate::ui::drop_in(
        menu_box(t)
            .id("health-change")
            .top(px(62.))
            .left_0()
            .right_0()
            .p(px(12.))
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(site_icon(t, e.name.chars().next().unwrap_or('?'), 20.))
                    .child(div().flex_1().font_weight(W_MEDIUM).child(e.name.clone()))
                    .child(
                        div()
                            .text_size(TEXT_SM)
                            .text_color(t.text_muted)
                            .child(crate::trf!("{} characters", len)),
                    ),
            )
            // The password now, shown on request.
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div()
                            .w(px(64.))
                            .flex_none()
                            .text_size(TEXT_SM)
                            .text_color(t.text_muted)
                            .child(tr("Now")),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .font_family(FONT_MONO)
                            .text_color(t.text_muted)
                            .child(current),
                    )
                    .child(
                        icon_button("health-change-reveal", t, "eye", true)
                            .tooltip(crate::ui::tip(if reveal { tr("Hide") } else { tr("Show") }))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.set_reveal(!reveal, window, cx)
                            }))
                            .test_support(),
                    ),
            )
            .child(
                Input::new(field)
                    .id("health-new-password")
                    .font_family(FONT_MONO)
                    .suffix(
                        icon_button("health-shuffle", t, "refresh", true)
                            .tooltip(crate::ui::tip(tr("Another one")))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.shuffle_health_change(window, cx)
                            }))
                            .test_support(),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .justify_end()
                    .gap(px(8.))
                    .when_some(change_url, |d, url| {
                        d.child(
                            button("health-change-site", t, BtnKind::Ghost, true)
                                .child(icon("external", 13., t.text_muted))
                                .child(tr("Change it on the site"))
                                .tooltip(crate::ui::tip(tr(
                                    "Opens the site's page for changing the password, when it has one",
                                )))
                                .on_click(cx.listener(move |_, _, _, cx| cx.open_url(&url)))
                                .test_support(),
                        )
                        .child(div().flex_1().min_w(px(8.)))
                    })
                    .child(
                        button("health-change-cancel", t, BtnKind::Default, true)
                            .child(tr("Cancel"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some(s) = this.session() {
                                    s.health.change = None;
                                }
                                cx.notify();
                            }))
                            .test_support(),
                    )
                    .child(
                        button("health-change-apply", t, BtnKind::Primary, true)
                            .child(tr("Apply"))
                            .tooltip(crate::ui::tip(tr(
                                "The current password goes to the item's previous passwords",
                            )))
                            .on_click(cx.listener(|this, _, _, cx| this.apply_health_change(cx)))
                            .test_support(),
                    ),
            )
            .test_support(),
    ))
    .with_priority(2)
}

type ChangeBox = (
    EntryId,
    gpui_kit::Entity<gpui_kit::component::input::InputState>,
);

/// A line of the report: the item, its issues, where it is, when its password changed, and
/// "Change" (or "Add 2FA").
/// Whether a line shows its password: `None` when the member may not see it.
fn shown_pw(s: &Session, e: &cleis_core::Entry) -> Option<bool> {
    s.may_see(e)
        .then(|| s.health.reveal_all || s.health.revealed.contains(&e.id))
}

/// The Password column's heading: its eye shows or masks every password of the report.
fn password_head(ui: &HealthUi, t: &Tokens, cx: &mut Context<CleisApp>) -> impl IntoElement {
    div()
        .w(px(PW_W))
        .flex_none()
        .px(px(12.))
        .flex()
        .items_center()
        .gap(px(4.))
        .child(tr("Password"))
        .child(
            icon_button("health-eye-all", t, "eye", true)
                .tooltip(crate::ui::tip(if ui.reveal_all {
                    tr("Hide the passwords")
                } else {
                    tr("Show the passwords")
                }))
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Some(s) = this.session() {
                        s.health.reveal_all = !s.health.reveal_all;
                        s.health.revealed.clear();
                    }
                    cx.notify();
                }))
                .test_support(),
        )
}

/// A line's password: masked, or in clear when asked (its eye); nothing when it may not be seen.
fn password_cell(
    e: &cleis_core::Entry,
    shown: Option<bool>,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> impl IntoElement {
    let id = e.id;
    let cell = div()
        .w(px(PW_W))
        .flex_none()
        .px(px(12.))
        .flex()
        .items_center()
        .gap(px(4.));
    let Some(on) = shown else {
        return cell.child(div().text_color(t.text_faint).child("—"));
    };
    cell.child(
        div()
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .text_ellipsis()
            .whitespace_nowrap()
            .font_family(FONT_MONO)
            .text_color(if on { t.text } else { t.text_muted })
            .child(if on {
                e.password.clone()
            } else {
                "••••••••••".to_owned()
            }),
    )
    .child(
        icon_button(
            SharedString::from(format!("health-eye-{id}")),
            t,
            "eye",
            true,
        )
        .tooltip(crate::ui::tip(if on { tr("Hide") } else { tr("Show") }))
        .on_click(cx.listener(move |this, _, _, cx| {
            if let Some(s) = this.session() {
                if s.health.reveal_all {
                    // From all shown: this one masked, the others stay.
                    s.health.reveal_all = false;
                    s.health.revealed = s
                        .entries
                        .iter()
                        .map(|x| x.id)
                        .filter(|x| *x != id)
                        .collect();
                } else if !s.health.revealed.remove(&id) {
                    s.health.revealed.insert(id);
                }
            }
            cx.notify();
        }))
        .test_support(),
    )
}

#[allow(clippy::too_many_arguments)]
fn item_row(
    e: &cleis_core::Entry,
    issues: &[Issue],
    place: String,
    place_w: f32,
    change: Option<&ChangeBox>,
    shown: Option<bool>,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> gpui_kit::Div {
    let id = e.id;
    let mut chips = div().flex().gap(px(4.));
    for i in issues {
        chips = chips.child(match i {
            Issue::Weak => chip(t, Tone::Danger, tr("Weak"), false),
            Issue::Reused { count } => chip(t, Tone::Warn, crate::trf!("Reused ×{}", count), false),
            Issue::Old => chip(t, Tone::Warn, tr("Over a year"), false),
            Issue::NoTwoFactor => chip(t, Tone::Neutral, tr("No 2FA"), false),
        });
    }
    // An item found by its password with nothing wrong: still changeable.
    let needs_password =
        issues.is_empty() || issues.iter().any(|i| !matches!(i, Issue::NoTwoFactor));
    let open_here = change.map(|(e, _)| *e);
    div()
        .h(ROW_H)
        .flex()
        .items_center()
        .border_b_1()
        .border_color(t.line)
        .child(
            div()
                .w(px(ITEM_W))
                .flex_none()
                .px(px(12.))
                .flex()
                .items_center()
                .gap(px(8.))
                .child(site_icon(t, e.name.chars().next().unwrap_or('?'), 20.))
                .child(
                    div()
                        .font_weight(W_MEDIUM)
                        .overflow_hidden()
                        .text_ellipsis()
                        .child(e.name.clone()),
                ),
        )
        .child(password_cell(e, shown, t, cx))
        // The issues give way first on a narrow window: never the button.
        .child(
            div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .px(px(12.))
                .child(chips),
        )
        .child(
            div()
                .w(px(place_w))
                .flex_none()
                .px(px(12.))
                .text_color(t.text_muted)
                .overflow_hidden()
                .text_ellipsis()
                .whitespace_nowrap()
                .child(place),
        )
        .child(
            div()
                .w(px(CHANGED_W))
                .flex_none()
                .px(px(12.))
                .text_color(t.text_muted)
                .child(crate::format::date(e.password_changed)),
        )
        .child(
            div().w(px(100.)).flex_none().px(px(12.)).relative().child(
                button(
                    SharedString::from(format!("fix-{id}")),
                    t,
                    BtnKind::Default,
                    true,
                )
                .when(open_here == Some(id), |b| b.border_color(t.focus))
                .child(if needs_password {
                    tr("Change")
                } else {
                    tr("Add 2FA")
                })
                // The item opens in the Vault (D-140, 30/11/2026): the new password is
                // proposed there, under its box.
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.fix_from_health(id, false, window, cx);
                    if needs_password {
                        this.open_health_change(id, window, cx)
                    }
                }))
                .test_support(),
            ),
        )
}

/// Mockup 50d: the box where a password is typed (masked, shown on request, cleared by ×).
fn find_box(ui: &HealthUi, t: &Tokens, cx: &mut Context<CleisApp>) -> impl IntoElement {
    use crate::ui::Input;
    let Some((field, _)) = ui.find.as_ref() else {
        return div().id("health-find-box").h(CONTROL_MD);
    };
    let has_text = !field.read(cx).value().is_empty();
    div().id("health-find-box").child(
        Input::new(field)
            .id("health-find")
            .prefix(icon("key", 14., t.text_muted))
            .suffix(
                div()
                    .flex()
                    .child(
                        icon_button("health-find-show", t, "eye", true)
                            .tooltip(crate::ui::tip(if ui.find_shown {
                                tr("Hide")
                            } else {
                                tr("Show")
                            }))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.health_find_reveal(window, cx)
                            }))
                            .test_support(),
                    )
                    .when(has_text, |d| {
                        d.child(
                            icon_button("health-find-clear", t, "x", true)
                                .tooltip(crate::ui::tip(tr("Clear")))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.health_find_clear(window, cx)
                                }))
                                .test_support(),
                        )
                    }),
            ),
    )
}

/// Mockup 50d: the items using the password typed, or that none does (50e).
fn found_card(
    s: &Session,
    users: &[&cleis_core::Entry],
    findings: &[cleis_core::health::Finding],
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> gpui_kit::AnyElement {
    if users.is_empty() {
        return section(t)
            .id("health-found-none")
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .text_color(t.text_muted)
                    .child(icon("check", 14., t.text_muted))
                    .child(tr("No item uses this password")),
            )
            .test_support()
            .into_any_element();
    }
    let n = users.len();
    let head_cell = |w: f32, label: &str| {
        let d = div()
            .px(px(12.))
            .whitespace_nowrap()
            .overflow_hidden()
            .text_ellipsis()
            .child(crate::i18n::tr_owned(label));
        if w > 0. {
            d.w(px(w)).flex_none()
        } else {
            d.flex_1()
        }
    };
    let mut card = div()
        .flex()
        .flex_col()
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .px(px(16.))
                .h(px(44.))
                .border_b_1()
                .border_color(t.line)
                .child(icon("key", 14., t.text_muted))
                .child(div().flex_1().child(if n == 1 {
                    tr("Used by 1 item").to_owned()
                } else {
                    crate::trf!("Used by {} items", n)
                }))
                .when(n > 1, |d| {
                    d.child(chip(t, Tone::Warn, crate::trf!("Reused ×{}", n), false))
                }),
        )
        .child(
            div()
                .h(px(30.))
                .flex()
                .items_center()
                .border_b_1()
                .border_color(t.line)
                .text_size(TEXT_XS)
                .font_weight(W_MEDIUM)
                .text_color(t.text_muted)
                .child(head_cell(ITEM_W, "Item"))
                .child(password_head(&s.health, t, cx))
                .child(head_cell(0., "Issues"))
                .child(head_cell(200., "Vault › Folder"))
                .child(head_cell(CHANGED_W, "Last changed"))
                .child(head_cell(100., "")),
        );
    for e in users {
        let issues: Vec<Issue> = findings
            .iter()
            .find(|f| f.entry == e.id)
            .map(|f| f.issues.clone())
            .unwrap_or_default();
        let (vault, folder) = s.folder_label(e.space, true);
        let place = if vault.is_empty() {
            folder
        } else {
            format!("{vault} › {folder}")
        };
        card = card.child(item_row(
            e,
            &issues,
            place,
            200.,
            s.health.change.as_ref(),
            shown_pw(s, e),
            t,
            cx,
        ));
    }
    section(t)
        .p_0()
        .overflow_hidden()
        .id("health-found")
        .child(card)
        .test_support()
        .into_any_element()
}

impl CleisApp {
    /// The find box needs the window: made at the next render of Health.
    pub fn ensure_health_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        if s.tab != Tab::Health || s.health.find.is_some() {
            return;
        }
        let field = cx.new(|cx| {
            gpui_kit::component::input::InputState::new(window, cx)
                .masked(true)
                .placeholder(tr("Find the items using a password"))
        });
        let sub = cx.subscribe_in(
            &field,
            window,
            |_, _, ev: &gpui_kit::component::input::InputEvent, _, cx| {
                if matches!(ev, gpui_kit::component::input::InputEvent::Change) {
                    cx.notify();
                }
            },
        );
        if let Some(s) = self.session() {
            s.health.find = Some((field, sub));
        }
    }

    fn health_find_reveal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        s.health.find_shown = !s.health.find_shown;
        let shown = s.health.find_shown;
        if let Some((f, _)) = s.health.find.as_ref().map(|(f, _)| (f.clone(), ())) {
            f.update(cx, |i, cx| i.set_masked(!shown, window, cx));
        }
        cx.notify();
    }

    /// ×: the box emptied (the report comes back).
    pub fn health_find_clear(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        s.health.change = None;
        if let Some((f, _)) = s.health.find.as_ref().map(|(f, _)| (f.clone(), ())) {
            f.update(cx, |i, cx| i.set_value("", window, cx));
        }
        cx.notify();
    }
}
