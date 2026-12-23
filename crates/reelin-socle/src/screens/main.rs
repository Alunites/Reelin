//! Ce que Reelin garde de la fenêtre principale de Cleis : les lignes de dossier et la barre de
//! sélection des contacts, et l'ouverture d'un onglet.

use crate::app::{Session, SocleApp, Tab};
use crate::i18n::tr;
use crate::theme::*;
use crate::ui::*;
use gpui_kit::TestSupportExt;
use gpui_kit::prelude::*;
use gpui_kit::{Context, Div, SharedString, div, px};

/// The key of a list's folder line in `Preferences::folded_sections` (D-161).
pub fn line_key(space: cleis_core::SpaceId) -> String {
    format!("fl-{space}")
}

/// A folder's line (mockups 48a, 49b): the folder's name, then at the right the vault's name
/// when the list holds several vaults and the count, on a lighter background than the items.
/// Right-click: the folder's menu.
#[allow(clippy::too_many_arguments)]
pub fn folder_line(
    space: cleis_core::SpaceId,
    vault: &str,
    name: &str,
    n: usize,
    menu: bool,
    folded: bool,
    t: &Tokens,
    cx: &mut Context<SocleApp>,
) -> gpui_kit::AnyElement {
    let g: SharedString = format!("fline-g-{space}").into();
    div()
        .id(SharedString::from(format!("fline-{space}")))
        .group(g.clone())
        .w_full()
        .h(ROW_H)
        .flex()
        .items_center()
        .gap(px(4.))
        .px(px(12.))
        .bg(t.surface_raised)
        .border_b_1()
        .border_color(t.line)
        .text_size(TEXT_XS)
        .font_weight(W_MEDIUM)
        .cursor_pointer()
        // A click folds or unfolds the folder's items (D-161); the arrow shows on hover.
        .child(
            div()
                .flex_none()
                .ml(px(-6.))
                .when(!folded, |d| {
                    d.invisible().group_hover(g.clone(), |d| d.visible())
                })
                .child(icon(
                    if folded { "chevronR" } else { "chevron" },
                    12.,
                    t.text_muted,
                )),
        )
        .on_click(cx.listener(move |this, _, _, cx| {
            cx.stop_propagation();
            let k = line_key(space);
            let k2 = k.clone();
            this.update_prefs(
                |p| {
                    if !p.folded_sections.remove(&k2) {
                        p.folded_sections.insert(k2);
                    }
                },
                cx,
            );
            // 13/12/2026 (user's request): the folder folded takes away the contact open from
            // it, its panel closed.
            let close = this.session().is_some_and(|s| {
                s.prefs.folded_sections.contains(&k)
                    && s.selected_contact
                        .and_then(|id| s.contacts.iter().find(|c| c.id == id))
                        .is_some_and(|c| c.space == space)
            });
            if close {
                this.deselect_contact(cx);
            }
        }))
        .child(div().text_color(t.text).child(name.to_owned()))
        .child(div().flex_1())
        // Mockup 49b: the vault at the right, next to the count, when the list mixes vaults.
        .when(!vault.is_empty(), |d| {
            d.child(
                div()
                    .mr(px(8.))
                    .text_color(t.text_muted)
                    .child(vault.to_owned()),
            )
        })
        .child(div().text_color(t.text_faint).child(n.to_string()))
        .when(menu, |d| {
            d.on_mouse_down(
                gpui_kit::MouseButton::Right,
                super::ctx::on_right(super::ctx::CtxTarget::Space(space), cx),
            )
        })
        .test_support()
        .into_any_element()
}

impl SocleApp {
    /// Shows a tab; an organization's scope also sets the organization shown.
    pub fn open_tab(&mut self, tab: Tab, cx: &mut Context<Self>) {
        // The projects are rows of a table of the organization.
        self.load_pages();
        if let Some(s) = self.session() {
            s.tab = tab;
            s.ctx = None;
        }
        cx.notify();
    }
}

/// The button showing or hiding a tab's sidebar (D-161, as the Library's and the Calendar's).
pub fn sidebar_toggle(
    id: &'static str,
    tab: &'static str,
    t: &Tokens,
    cx: &mut Context<SocleApp>,
) -> impl IntoElement {
    icon_button(id, t, "panelLeft", false)
        .tooltip(tip(tr("Show or hide the sidebar")))
        .on_click(cx.listener(move |this, _, _, cx| this.toggle_sidebar(tab, cx)))
        .test_support()
}

impl SocleApp {
    /// A side window starts going: drawn sliding out, then dropped (a frame after its end).
    pub fn mark_leaving(&mut self, key: impl Into<String>, cx: &mut Context<Self>) {
        let key: String = key.into();
        let now = std::time::Instant::now();
        if let Some(s) = self.session() {
            s.leaving.insert(key.clone(), now);
        }
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(crate::ui::LEAVE_MS + 80))
                .await;
            this.update(cx, |this, cx| {
                // A later fold of the same key keeps its own mark.
                if let Some(s) = this.session()
                    && s.leaving.get(&key) == Some(&now)
                {
                    s.leaving.remove(&key);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn toggle_sidebar(&mut self, tab: &'static str, cx: &mut Context<Self>) {
        if self
            .session()
            .is_some_and(|s| !s.prefs.hidden_sidebars.contains(tab))
        {
            self.mark_leaving(tab, cx);
        }
        self.update_prefs(
            |p| {
                if !p.hidden_sidebars.remove(tab) {
                    p.hidden_sidebars.insert(tab.to_owned());
                }
            },
            cx,
        );
    }
}

/// The bar of several items or contacts picked (D-161; mockup 71b: the pill of every tab, at
/// the bottom of the list): how many, Favorite, Move to (D-192), Duplicate (items), Export
/// (contacts), Move to trash, and the cross that lets them go.
pub fn picked_bar(
    s: &Session,
    id: &'static str,
    n: usize,
    all_fav: bool,
    t: &Tokens,
    cx: &mut Context<SocleApp>,
) -> Div {
    let ids = |x: &str| SharedString::from(format!("{id}-{x}"));
    let mut actions = vec![
        button(ids("fav"), t, BtnKind::Ghost, true)
            .child(icon("star", 13., t.text_muted))
            .child(if all_fav {
                tr("Remove from favorites")
            } else {
                tr("Add to favorites")
            })
            .on_click(cx.listener(move |this, _, _, cx| this.picked_favorite(!all_fav, cx)))
            .test_support()
            .into_any_element(),
        div()
            .relative()
            .child(
                button(ids("move"), t, BtnKind::Ghost, true)
                    .when(s.picked_move, |d| d.bg(t.accent_soft))
                    .child(icon("folder", 13., t.text_muted))
                    .child(tr("Move to"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(s) = this.session() {
                            s.picked_move = !s.picked_move;
                        }
                        cx.notify();
                    }))
                    .test_support(),
            )
            .when(s.picked_move, |d| {
                d.child(gpui_kit::deferred(crate::ui::drop_in(picked_move_menu(
                    s, id, t, cx,
                ))))
            })
            .into_any_element(),
    ];
    actions.push(
        button(ids("vcard"), t, BtnKind::Ghost, true)
            .child(icon("download", 13., t.text_muted))
            .child(tr("Export vCard"))
            .on_click(cx.listener(|this, _, _, cx| {
                let ids: Vec<_> = this
                    .session()
                    .map(|s| s.picked_contacts.iter().copied().collect())
                    .unwrap_or_default();
                this.export_vcard(ids, cx)
            }))
            .test_support()
            .into_any_element(),
    );
    actions.push(
        button(ids("trash"), t, BtnKind::Ghost, true)
            .text_color(t.danger_text)
            .child(icon("trash", 13., t.danger_text))
            .child(tr("Move to trash"))
            .on_click(cx.listener(move |this, _, _, cx| this.picked_trash(cx)))
            .test_support()
            .into_any_element(),
    );
    crate::ui::pick_pill(
        id,
        t,
        n,
        actions,
        icon_button(ids("clear"), t, "x", true)
            .tooltip(tip(tr("Clear the selection")))
            .on_click(cx.listener(|this, _, _, cx| this.unpick(cx)))
            .test_support()
            .into_any_element(),
    )
}

/// The places the items (or contacts) picked can go to (D-192): one that none of them can
/// reach (an organization's stay in it) is greyed.
fn picked_move_menu(s: &Session, id: &'static str, t: &Tokens, cx: &mut Context<SocleApp>) -> Div {
    let from: Vec<cleis_core::SpaceId> = s
        .contacts
        .iter()
        .filter(|c| s.picked_contacts.contains(&c.id))
        .map(|c| c.space)
        .collect();
    let org_key = |sp| s.org_of(sp).map(|o| o.m.key());
    // Above the button: the bar is at the bottom of the list (mockup 71b).
    let mut m = menu_box(t)
        .bottom(px(36.))
        .left_0()
        .w(px(240.))
        .max_h(px(360.));
    for sp in s.spaces.iter().filter(|sp| sp.for_contacts) {
        let to = sp.id;
        let reachable = from
            .iter()
            .any(|f| *f != to && (!s.is_org_space(*f) || org_key(*f) == org_key(to)));
        let reserved = s.org_of(to).is_some_and(|o| o.is_reserved(to));
        let el = menu_item(
            format!("{id}-move-{to}"),
            t,
            Some(if reserved { "lock" } else { "folder" }),
            crate::i18n::space(&sp.name),
            false,
        );
        m = m.child(if reachable {
            el.on_click(cx.listener(move |this, _, _, cx| {
                let Some(s) = this.session() else { return };
                s.picked_move = false;
                let ids = s.picked_contacts.iter().copied().collect();
                this.move_contacts(ids, to, cx);
            }))
            .test_support()
            .into_any_element()
        } else {
            el.opacity(0.45).cursor_default().into_any_element()
        });
    }
    m
}

impl SocleApp {
    /// Ctrl+click and Shift+click among the contacts (D-161).
    pub fn pick_contact(&mut self, id: cleis_core::ContactId, range: bool, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let order: Vec<cleis_core::ContactId> =
            super::contacts::listed(s).iter().map(|c| c.id).collect();
        let anchor = s
            .selected_contact
            .or_else(|| s.picked_contacts.iter().next().copied());
        if s.picked_contacts.is_empty()
            && let Some(a) = s.selected_contact
        {
            s.picked_contacts.insert(a);
        }
        match (
            range,
            anchor.and_then(|a| order.iter().position(|x| *x == a)),
        ) {
            (true, Some(a)) => {
                if let Some(b) = order.iter().position(|x| *x == id) {
                    let (lo, hi) = (a.min(b), a.max(b));
                    s.picked_contacts.extend(order[lo..=hi].iter().copied());
                }
            }
            _ => {
                if !s.picked_contacts.remove(&id) {
                    s.picked_contacts.insert(id);
                }
            }
        }
        if s.picked_contacts.len() > 1 {
            s.selected_contact = None;
            s.contacts_ui.editor = None;
        }
        cx.notify();
    }

    pub fn unpick(&mut self, cx: &mut Context<Self>) {
        if let Some(s) = self.session() {
            s.picked_contacts.clear();
        }
        cx.notify();
    }

    /// The contacts picked made favorites, or not; one Ctrl+Z.
    pub fn picked_favorite(&mut self, on: bool, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let mut failed = None;
        let ids: Vec<_> = s.picked_contacts.iter().copied().collect();
        s.remember_contacts(&ids);
        for c in s.contacts.iter_mut().filter(|c| ids.contains(&c.id)) {
            c.favorite = on;
            c.updated = cleis_core::now();
            if let Err(e) = s.vault.put_contact(c) {
                failed = Some(e.to_string());
            }
        }
        s.toast = Some(match failed {
            Some(e) => crate::trf!("Not saved: {}", e).into(),
            None => tr("Saved").into(),
        });
        cx.notify();
    }

    /// The contacts picked moved to the trash; one Ctrl+Z brings them back.
    pub fn picked_trash(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let mut n = 0;
        let ids: Vec<_> = s
            .picked_contacts
            .iter()
            .copied()
            .filter(|id| {
                s.contacts
                    .iter()
                    .any(|c| c.id == *id && s.may(c.space, cleis_core::org::Perm::Delete))
            })
            .collect();
        s.remember_contacts(&ids);
        for id in ids {
            if s.vault.delete_contact(id).is_ok()
                && let Some(i) = s.contacts.iter().position(|c| c.id == id)
            {
                let c = s.contacts.remove(i);
                s.contact_trash.push(c);
                n += 1;
            }
        }
        s.picked_contacts.clear();
        s.contacts_ui.editor = None;
        s.toast = Some(crate::trf!("{} moved to the trash", n).into());
        cx.notify();
    }
}
