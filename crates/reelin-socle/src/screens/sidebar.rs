//! The vault's sidebar (mockups 35 to 35f, 26/11/2026): the shortcuts chosen for this vault, then
//! one section per vault — clicking its name lists all of it — with its folders below, Import, and
//! Trash beside the Customize button.

use crate::app::{CleisApp, Filter, FolderDialog, Scope, Session, Tab};
use crate::i18n::tr;
use crate::theme::*;
use crate::ui::*;
use cleis_core::{Entry, SpaceId};
use cleis_store::SpaceKind;
use gpui_kit::TestSupportExt;
use gpui_kit::prelude::*;
use gpui_kit::{Context, Div, SharedString, div, px};

/// The vault whose shortcuts the sidebar shows (`SidebarShortcuts` keys).
pub fn shortcut_key(s: &Session) -> String {
    let sc = &s.prefs.shortcuts;
    match &s.scope {
        Scope::All => "all".into(),
        Scope::Personal => sc.key_for("personal", s.vault_tabs()),
        Scope::Org(k) => sc.key_for(k, s.vault_tabs()),
    }
}

/// The single Vault tab with shortcuts per vault (mockup 37j): each section carries its own.
pub fn split_here(s: &Session) -> bool {
    s.scope == Scope::All && !s.vault_tabs() && s.prefs.shortcuts.split
}

/// Favorites and Renew soon of one vault, under its name (mockup 37j); hidden ones shown dimmed
/// with their eye while customizing.
fn vault_shortcuts(
    s: &Session,
    t: &Tokens,
    key: &str,
    h: u64,
    cx: &mut Context<CleisApp>,
) -> Vec<gpui_kit::AnyElement> {
    let editing = s.customize;
    let shown = s.prefs.shortcuts.of(key);
    let mut out = vec![];
    for (ix, (ico, label, filter)) in [
        (1usize, ("star", "Favorites", Filter::FavoritesOf(h))),
        (2, ("clock", "Renew soon", Filter::RenewSoonOf(h))),
    ] {
        if !shown[ix] && !editing {
            continue;
        }
        let n = s
            .entries
            .iter()
            .filter(|e| {
                s.in_vault(h, e.space)
                    && if ix == 1 {
                        e.favorite
                    } else {
                        e.status() == cleis_core::Subscription::RenewSoon
                    }
            })
            .count();
        let id = format!("fv-{key}-{ix}");
        let k = key.to_owned();
        let r = row(s, t, &id, ico, tr(label).into(), Some(n), filter, 16., cx)
            .when(editing && !shown[ix], |r| r.opacity(0.45))
            .when(editing, |r| {
                r.child(
                    icon_button(SharedString::from(format!("{id}-eye")), t, "eye", true)
                        .tooltip(tip(if shown[ix] { tr("Hide") } else { tr("Show") }))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            let k = k.clone();
                            this.update_prefs(|p| p.shortcuts.toggle(&k, ix), cx);
                        }))
                        .test_support(),
                )
            });
        out.push(r.test_support().into_any_element());
    }
    out
}

/// Spaces in the order dragged in the sidebar, then by name.
pub fn ordered<'a>(
    s: &Session,
    spaces: impl Iterator<Item = &'a cleis_store::SpaceInfo>,
) -> Vec<&'a cleis_store::SpaceInfo> {
    let mut v: Vec<_> = spaces.collect();
    let pos = |id: SpaceId| {
        s.prefs
            .space_order
            .iter()
            .position(|x| *x == id)
            .unwrap_or(usize::MAX)
    };
    v.sort_by(|a, b| {
        pos(a.id)
            .cmp(&pos(b.id))
            .then_with(|| cleis_core::text::fold(&a.name).cmp(&cleis_core::text::fold(&b.name)))
    });
    v
}

const SHORTCUTS: [(&str, &str, &str, Filter); 3] = [
    ("f-all", "list", "All items", Filter::All),
    ("f-fav", "star", "Favorites", Filter::Favorites),
    ("f-renew", "clock", "Renew soon", Filter::RenewSoon),
];

pub fn render(s: &Session, t: &Tokens, cx: &mut Context<CleisApp>) -> impl IntoElement {
    let editing = s.customize;
    let count = |f: &dyn Fn(&Entry) -> bool| {
        s.entries
            .iter()
            .filter(|e| s.in_scope(e.space) && !s.hides("vault", e.space) && f(e))
            .count()
    };
    let key = shortcut_key(s);
    let shown = s.prefs.shortcuts.of(&key);
    let mut d = div()
        .id("sidebar")
        .w(crate::ui::panel_width(s, "vault-side", SIDEBAR_W))
        .flex_none()
        .h_full()
        .map(|d| crate::ui::side_bg(d, "vault", s, t))
        .border_r_1()
        .border_color(t.line)
        .p(px(8.))
        .flex()
        .flex_col()
        .gap(px(2.))
        .on_mouse_down(
            gpui_kit::MouseButton::Right,
            super::ctx::on_right(super::ctx::CtxTarget::SidebarVoid, cx),
        );
    let split = split_here(s);
    for (ix, (id, ico, label, filter)) in SHORTCUTS.into_iter().enumerate() {
        if split || (!shown[ix] && !editing) {
            continue;
        }
        let n = match filter {
            Filter::All => count(&|_| true),
            Filter::Favorites => count(&|e| e.favorite),
            _ => count(&|e| e.status() == cleis_core::Subscription::RenewSoon),
        };
        let key = key.clone();
        let row = row(s, t, id, ico, tr(label).into(), Some(n), filter, 0., cx)
            .when(editing && !shown[ix], |r| r.opacity(0.45));
        let row = if editing {
            // Customize: the eye shows or hides the shortcut in this vault.
            row.child(
                icon_button(SharedString::from(format!("{id}-eye")), t, "eye", true)
                    .tooltip(tip(if shown[ix] { tr("Hide") } else { tr("Show") }))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        let key = key.clone();
                        this.update_prefs(|p| p.shortcuts.toggle(&key, ix), cx);
                    }))
                    .test_support(),
            )
        } else {
            row
        };
        d = d.child(row.test_support());
    }

    // My vault: the personal section, its folders below.
    let home = s.vault.home_space();
    if !matches!(s.scope, Scope::Org(_)) {
        let n = count(&|e| s.scope_has(&Scope::Personal, e.space));
        let accent = t.accent_soft;
        d = d.child(div().h(px(10.))).child(
            div()
                .id("personal-drop")
                .rounded(RADIUS_MD)
                .drag_over::<super::dnd::DraggedEntry>(move |d, _, _, _| d.bg(accent))
                .on_drop(
                    cx.listener(move |this, d: &super::dnd::DraggedEntry, _, cx| {
                        this.move_entries(d.all(), home, cx)
                    }),
                )
                .child(section(
                    s,
                    t,
                    &format!("sp-{home}"),
                    // Mockup 63b: My vault locked.
                    if s.part_on("vault") { "lock" } else { "user" },
                    s.personal_name(),
                    n,
                    Filter::Personal,
                    Some(("new-folder-v".into(), tr("New folder"))),
                    cx,
                )),
        );
        if split {
            d = d.children(vault_shortcuts(s, t, "personal", 0, cx));
        }
        let folders = ordered(
            s,
            s.spaces.iter().filter(|sp| {
                !sp.for_contacts
                    && sp.kind == SpaceKind::Personal
                    && sp.id != home
                    && !s.part_on("vault")
            }),
        );
        let key = format!("sp-{home}");
        let folded = s.prefs.folded_sections.contains(&key);
        // The section's folders unroll under it, and roll up into it (02/12/2026).
        let mut sec = div().flex().flex_col().gap(px(2.));
        // Dragged to another place, a folder glides there (D-183).
        for (ix, sp) in folders.into_iter().enumerate() {
            sec = match &s.folder {
                Some(FolderDialog::Rename(id, input)) if *id == sp.id => {
                    sec.child(super::folders::edit_row(input, t, cx))
                }
                _ => sec.child(s.side_flip.item(
                    format!("vf-{}", sp.id),
                    ix.to_string(),
                    folder_row(s, t, sp, true, cx),
                )),
            };
        }
        d = d.children(crate::ui::fold_section(
            s,
            &key,
            folded,
            s.side_flip.area(sec),
        ));
        if let Some(FolderDialog::New(input)) = &s.folder {
            d = d.child(super::folders::edit_row(input, t, cx));
        }
    }

    // One section per organization (D-69); its own tab shows only that one.
    let orgs: Vec<&crate::org::OrgSession> = s
        .all_orgs()
        .filter(|o| match &s.scope {
            Scope::All => true,
            Scope::Personal => false,
            Scope::Org(k) => o.m.key() == *k,
        })
        .collect();
    let shown_key = s.org.as_ref().map(|o| o.m.key());
    for o in orgs {
        let okey = o.m.key();
        let h = crate::app::org_hash(&okey);
        let n = count(&|e| s.org_of(e.space).is_some_and(|x| x.m.key() == okey));
        // The organization shown keeps the plain id of its "+".
        let add_id = if shown_key.as_deref() == Some(okey.as_str()) {
            "new-space".to_owned()
        } else {
            format!("new-space-{okey}")
        };
        d = d.child(div().h(px(10.))).child(section(
            s,
            t,
            &format!("org-{okey}"),
            // D-79: its PIN not given yet.
            if o.closes("vault") { "lock" } else { "users" },
            o.m.name.clone(),
            n,
            Filter::Org(h),
            o.can(cleis_core::org::Perm::Manage)
                .then_some((add_id, tr("New space"))),
            cx,
        ));
        if split {
            d = d.children(vault_shortcuts(s, t, &okey, h, cx));
        }
        let spaces = ordered(
            s,
            s.spaces.iter().filter(|sp| {
                !sp.for_contacts
                    && sp.kind == SpaceKind::Organization
                    && o.names.contains_key(&sp.id)
            }),
        );
        let key = format!("org-{okey}");
        let folded = s.prefs.folded_sections.contains(&key);
        let mut sec = div().flex().flex_col().gap(px(2.));
        for (ix, sp) in spaces.into_iter().enumerate() {
            sec = sec.child(s.side_flip.item(
                format!("vs-{}", sp.id),
                ix.to_string(),
                folder_row(s, t, sp, false, cx),
            ));
        }
        d = d.children(crate::ui::fold_section(
            s,
            &key,
            folded,
            s.side_flip.area(sec),
        ));
    }
    // Spaces no membership claims (an organization left elsewhere, the demo without its
    // organization): together in the single Vault tab.
    let orphans: Vec<_> = s
        .spaces
        .iter()
        .filter(|sp| {
            !sp.for_contacts && sp.kind == SpaceKind::Organization && s.org_of(sp.id).is_none()
        })
        .collect();
    if s.scope == Scope::All && !orphans.is_empty() {
        d = d.child(
            div()
                .pt(px(12.))
                .pb(px(4.))
                .px(px(8.))
                .text_size(TEXT_XS)
                .text_color(t.text_muted)
                .font_weight(W_MEDIUM)
                .child(tr("Organization")),
        );
        for sp in orphans {
            d = d.child(folder_row(s, t, sp, false, cx));
        }
    }

    let import = div()
        .id("f-import")
        .flex()
        .items_center()
        .gap(px(8.))
        .h(CONTROL_MD)
        .px(px(8.))
        .rounded(RADIUS_MD)
        .cursor_pointer()
        .text_color(t.text_muted)
        .hover(|d| d.bg(t.surface_hover))
        .child(icon("upload", 16., t.text_muted))
        .child(tr("Import"))
        .on_click(cx.listener(|this, _, _, cx| {
            if let Some(s) = this.session() {
                // D-99: into the organization shown, or the personal vault.
                let org = crate::screens::org::org_in_view(s).map(|o| o.m.key());
                s.tab = Tab::Settings;
                s.settings_page = if org.is_some() {
                    crate::screens::import::ORG_PAGE
                } else {
                    "Import & export"
                };
                if let Some(k) = org {
                    this.activate_org(&k);
                }
            }
            cx.notify();
        }))
        .test_support();
    // Customize (mockup 35f): beside Trash, its tile centred on the row.
    let custom = div()
        .id("customize")
        .flex_none()
        .size(CONTROL_MD)
        .flex()
        .items_center()
        .justify_center()
        .rounded(RADIUS_MD)
        .cursor_pointer()
        .when(editing, |d| d.bg(t.accent_soft))
        .hover(|d| d.bg(t.surface_hover))
        .child(icon(
            "grip",
            16.,
            if editing { t.accent_text } else { t.text_muted },
        ))
        .tooltip(tip(tr("Customize: reorder and delete")))
        .on_click(cx.listener(|this, _, _, cx| this.toggle_customize(cx)))
        .test_support();
    d.child(div().flex_1())
        .child(import)
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(2.))
                .child(
                    div().flex_1().min_w_0().child(
                        row(
                            s,
                            t,
                            "f-trash",
                            "trash",
                            tr("Trash").into(),
                            (!s.trash.is_empty()).then_some(s.trash.len()),
                            Filter::Trash,
                            0.,
                            cx,
                        )
                        .on_mouse_down(
                            gpui_kit::MouseButton::Right,
                            super::ctx::on_right(super::ctx::CtxTarget::Trash, cx),
                        )
                        .when(s.aimed(super::ctx::CtxTarget::Trash), |d| {
                            d.relative().child(super::ctx::aim_ring(t, RADIUS_MD))
                        })
                        .test_support(),
                    ),
                )
                .child(custom),
        )
        .test_support()
}

#[allow(clippy::too_many_arguments)]
fn row(
    s: &Session,
    t: &Tokens,
    id: &str,
    ico: &str,
    label: String,
    n: Option<usize>,
    filter: Filter,
    indent: f32,
    cx: &mut Context<CleisApp>,
) -> gpui_kit::Stateful<Div> {
    let active = s.filter == filter;
    div()
        .id(SharedString::from(id.to_owned()))
        .flex()
        .items_center()
        .gap(px(8.))
        .h(CONTROL_MD)
        .pl(px(8. + indent))
        .pr(px(8.))
        .rounded(RADIUS_MD)
        .cursor_pointer()
        .text_color(if active { t.accent_text } else { t.text_muted })
        // The row chosen: its background fades in (D-161).
        .relative()
        .when(active, |d| d.child(active_bg(t)))
        .when(!active, |d| d.hover(|d| d.bg(t.surface_hover)))
        .child(icon(
            ico,
            16.,
            if active { t.accent_text } else { t.text_muted },
        ))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .text_ellipsis()
                .whitespace_nowrap()
                .child(label),
        )
        .when_some(n, |d, n| {
            d.child(
                div()
                    .text_size(TEXT_SM)
                    .text_color(t.text_faint)
                    .child(n.to_string()),
            )
        })
        .on_click(cx.listener(move |this, _, _, cx| {
            if let Some(s) = this.session() {
                s.filter = filter;
                s.refilter();
            }
            cx.notify();
        }))
}

/// A vault's section row: its name lists all of it; "+" adds a folder or a space.
#[allow(clippy::too_many_arguments)]
fn section(
    s: &Session,
    t: &Tokens,
    id: &str,
    ico: &str,
    label: String,
    n: usize,
    filter: Filter,
    add: Option<(String, &'static str)>,
    cx: &mut Context<CleisApp>,
) -> impl IntoElement {
    let org_key = id.strip_prefix("org-").map(str::to_owned);
    let active = s.filter == filter;
    let folded = s.prefs.folded_sections.contains(id);
    row(s, t, id, ico, label, Some(n), filter, 0., cx)
        .relative()
        .child(fold_icon(id, ico, folded, active, t, cx))
        .font_weight(W_MEDIUM)
        .when(!active, |d| d.text_color(t.text))
        .when_some(add, |d, (add_id, tipt)| {
            d.child(
                icon_button(SharedString::from(add_id), t, "plus", true)
                    .tooltip(tip(tipt))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        match &org_key {
                            Some(k) => {
                                this.activate_org(k);
                                this.open_new_space(window, cx);
                            }
                            None => this.open_new_folder(window, cx),
                        }
                    }))
                    .test_support(),
            )
        })
        .test_support()
}

/// A section's icon (D-154): on hover, the arrow that folds or unfolds its folders, as the
/// groups of the list do.
pub fn fold_icon(
    key: &str,
    ico: &str,
    folded: bool,
    active: bool,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> impl IntoElement {
    let _ = (ico, active);
    let k = key.to_owned();
    let g: SharedString = format!("{key}-fold").into();
    let arrow = |name: &str| {
        div()
            .flex()
            .items_center()
            .justify_center()
            .size(px(20.))
            .rounded(px(5.))
            .bg(t.surface_active)
            .child(icon(name, 14., t.text))
    };
    div()
        .id(SharedString::from(format!("{key}-fold")))
        .group(g.clone())
        .absolute()
        .left(px(6.))
        .top(px(4.))
        .size(px(20.))
        .flex()
        .items_center()
        .justify_center()
        // The row's own icon shows through; the arrow covers it on hover.
        .child(
            arrow(if folded { "chevronR" } else { "chevron" })
                .absolute()
                .top_0()
                .left_0()
                .invisible()
                .group_hover(g.clone(), |d| d.visible()),
        )
        .tooltip(tip(if folded {
            tr("Click to unfold")
        } else {
            tr("Click to fold")
        }))
        .on_click(cx.listener(move |this, _, _, cx| {
            cx.stop_propagation();
            let k = k.clone();
            // The folders roll up into the heading, or unroll from it (02/12/2026).
            this.mark_leaving(
                format!("{}-{k}", if folded { "unfold" } else { "fold" }),
                cx,
            );
            this.update_prefs(
                |p| {
                    if !p.folded_sections.remove(&k) {
                        p.folded_sections.insert(k);
                    }
                },
                cx,
            );
        }))
        .test_support()
}

/// A folder (personal) or a space (organization), below its section.
fn folder_row(
    s: &Session,
    t: &Tokens,
    sp: &cleis_store::SpaceInfo,
    personal: bool,
    cx: &mut Context<CleisApp>,
) -> impl IntoElement {
    let id = sp.id;
    let n = s.entries.iter().filter(|e| e.space == id).count();
    let reserved = s.org_of(id).is_some_and(|o| o.is_reserved(id));
    let gname = SharedString::from(format!("pf-{id}"));
    let menu_open = personal && s.aimed(super::ctx::CtxTarget::Space(id));
    let editing = s.customize;
    let label = crate::i18n::space(&sp.name);
    // A personal folder's "⋯" takes the place of its count on hover (26/11/2026).
    let own_count = personal && !editing;
    let inner = row(
        s,
        t,
        &format!("sp-{id}"),
        if reserved {
            "lock"
        } else {
            crate::ui::folder_icon(sp.icon.as_deref())
        },
        label,
        (!editing && !personal).then_some(n),
        Filter::Space(id),
        16.,
        cx,
    )
    .when(editing, |r| r.pl(px(4.)))
    .when(own_count, |r| {
        r.child(
            div()
                .text_size(TEXT_SM)
                .text_color(t.text_faint)
                .when(menu_open, |d| d.invisible())
                .group_hover(gname.clone(), |d| d.invisible())
                .child(n.to_string()),
        )
    });
    let inner = if editing {
        // Customize: a handle to drag, a cross to delete (personal folders).
        inner
            .child(crate::ui::grip_pulse(format!("sgrip-{id}"), t, 14.))
            .when(personal, |r| {
                r.child(remove_badge(
                    &format!("rm-folder-{id}"),
                    t,
                    tr("Delete folder"),
                    cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        if let Some(s) = this.session() {
                            s.folder = Some(FolderDialog::Delete(id));
                        }
                        cx.notify();
                    }),
                ))
            })
    } else {
        inner
    };
    let accent = t.accent_soft;
    let line = t.primary;
    let ix = ordered(s, s.spaces.iter().filter(|x| !x.for_contacts))
        .iter()
        .position(|x| x.id == id)
        .unwrap_or(0);
    let dragged = super::dnd::DraggedSpace {
        id,
        name: sp.name.clone().into(),
        ix,
    };
    div()
        .id(SharedString::from(format!("pfw-{id}")))
        .relative()
        .group(gname.clone())
        .rounded(RADIUS_MD)
        // Mockups 35c, 35d: an item dropped here moves into it; a folder takes its place.
        .on_drag(dragged, super::dnd::space_ghost)
        .drag_over::<super::dnd::DraggedEntry>(move |d, _, _, _| d.bg(accent))
        .drag_over::<super::dnd::DraggedSpace>(move |d, from, _, _| {
            super::dnd::drop_line(d, from.ix, ix, line)
        })
        .on_drop(
            cx.listener(move |this, d: &super::dnd::DraggedEntry, _, cx| {
                this.move_entries(d.all(), id, cx)
            }),
        )
        .on_drop(
            cx.listener(move |this, d: &super::dnd::DraggedSpace, _, cx| {
                this.reorder_space(d.id, id, cx)
            }),
        )
        .on_mouse_down(
            gpui_kit::MouseButton::Right,
            super::ctx::on_right(super::ctx::CtxTarget::Space(id), cx),
        )
        // Mockup 37b: a double-click on a personal folder renames it in place.
        .when(personal && !editing, |d| {
            d.on_click(
                cx.listener(move |this, e: &gpui_kit::ClickEvent, window, cx| {
                    if e.click_count() >= 2 {
                        this.open_folder_rename(id, window, cx);
                    }
                }),
            )
        })
        .child(inner.test_support())
        .when(personal && !editing, |d| {
            d.child(
                // The "⋯" alone, centred on the row (no tile behind it).
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .right(px(4.))
                    .flex()
                    .items_center()
                    .when(!menu_open, |d| {
                        d.invisible().group_hover(gname.clone(), |s| s.visible())
                    })
                    .child(super::folders::more_button(id, t, cx)),
            )
        })
        .test_support()
}

/// The red cross of the customize mode, centred in its disc.
pub fn remove_badge(
    id: &str,
    t: &Tokens,
    tooltip: &'static str,
    on_click: impl Fn(&gpui_kit::ClickEvent, &mut gpui_kit::Window, &mut gpui_kit::App) + 'static,
) -> impl IntoElement {
    div()
        .id(SharedString::from(id.to_owned()))
        .flex_none()
        .size(px(18.))
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        // D-184 (mockup 55b): the softer red, its cross dark.
        .bg(t.danger_text)
        .cursor_pointer()
        .child(icon("x", 10., t.bg))
        .tooltip(tip(tooltip))
        .on_click(on_click)
        .test_support()
}
