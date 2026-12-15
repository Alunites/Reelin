//! Mockup 81a (15/12/2026, validated at 11:21): the folder of an item, chosen from its
//! inspector. The line under the name shows where the item lives (organization or My vault ›
//! folder) and opens a list: a search box, every folder it may go to grouped by organization and
//! vault, the current one ticked; a name that is not there is offered to be made.

use crate::app::{CleisApp, Session};
use crate::editor::Menu;
use crate::i18n::tr;
use crate::theme::*;
use crate::ui::*;
use cleis_core::org::Perm;
use cleis_core::{Entry, EntryId, SpaceId};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::prelude::*;
use gpui_kit::{Context, Div, TestSupportExt, Window, div, px};

/// A group of folders: organization key (None: My vault), its name, its folders.
type Group = (Option<String>, String, Vec<(SpaceId, String)>);

/// Where the item may go, My vault first.
fn targets(s: &Session, e: &Entry) -> Vec<Group> {
    let key = |id| s.org_of(id).map(|o| o.m.key());
    let from = key(e.space);
    let mut out: Vec<Group> = vec![];
    for sp in s.spaces.iter().filter(|sp| !sp.for_contacts) {
        let k = key(sp.id);
        // Audit L-2: an organization's item does not leave the organization.
        if s.is_org_space(e.space) && k != from {
            continue;
        }
        if sp.id != e.space && !s.may(sp.id, Perm::Edit) {
            continue;
        }
        let group = match s.org_of(sp.id) {
            Some(o) => o.m.name.clone(),
            None => tr("My vault").to_owned(),
        };
        let name = crate::i18n::space(&sp.name);
        match out.iter_mut().find(|g| g.0 == k) {
            Some(g) => g.2.push((sp.id, name)),
            None => out.push((k, group, vec![(sp.id, name)])),
        }
    }
    out.sort_by_key(|g| g.0.is_some());
    out
}

/// Where a typed name may be made: (organization key or None, its name). In the item's own
/// organization only for who may add a space, and only the organization shown (its spaces are
/// made there); My vault for a personal item.
fn makers(s: &Session, e: &Entry) -> Vec<(Option<String>, String)> {
    let mut out = vec![];
    match s.org_of(e.space) {
        Some(o) => {
            let shown = s.org.as_ref().map(|x| x.m.key()) == Some(o.m.key());
            if shown && o.can(Perm::Manage) {
                out.push((Some(o.m.key()), o.m.name.clone()));
            }
        }
        None => {
            out.push((None, tr("My vault").to_owned()));
            if let Some(o) = s.org.as_ref().filter(|o| o.can(Perm::Manage)) {
                out.push((Some(o.m.key()), o.m.name.clone()));
            }
        }
    }
    out
}

/// The line under the name: its folder, a button that opens the list.
pub fn line(s: &Session, e: &Entry, t: &Tokens, cx: &mut Context<CleisApp>) -> Div {
    let ed = s.editor.as_ref().filter(|ed| ed.entry == e.id);
    let open = ed.is_some_and(|ed| ed.menu == Some(Menu::Folder));
    let space = s
        .spaces
        .iter()
        .find(|sp| sp.id == e.space)
        .map(|sp| crate::i18n::space(&sp.name))
        .unwrap_or_default();
    let group = match s.org_of(e.space) {
        Some(o) => o.m.name.clone(),
        None => tr("My vault").to_owned(),
    };
    let button = div()
        .id("edit-folder")
        .h(px(22.))
        // Its text on the name's edge: the box's padding taken back to the left (81a).
        .ml(px(-6.))
        .px(px(6.))
        .max_w_full()
        .flex()
        .items_center()
        .gap(px(5.))
        .rounded(RADIUS_SM)
        .cursor_pointer()
        .text_size(TEXT_SM)
        .text_color(if open { t.text } else { t.text_muted })
        .when(open, |d| d.bg(t.accent_soft))
        .when(!open, |d| {
            d.hover(|d| d.bg(t.surface_hover).text_color(t.text))
        })
        .overflow_hidden()
        .child(icon("folder", 12., t.text_muted))
        .child(div().flex_none().child(group.clone()))
        // My vault's own folder is My vault: its name once.
        .when(space != group, |d| {
            d.child(icon("chevronR", 10., t.text_faint))
                .child(div().flex_none().child(space))
        })
        .child(icon("chevron", 11., t.text_muted))
        .tooltip(tip(tr("Folder")))
        .on_click(cx.listener(|this, _, window, cx| {
            cx.stop_propagation();
            this.toggle_folder_pick(window, cx);
        }))
        .test_support();
    let mut d = div().relative().flex().child(button);
    if open && let Some(search) = ed.and_then(|ed| ed.folder_search.clone()) {
        d = d.child(popup_below_left(
            menu_in("folder-pick", key_nav(list(s, e, &search, t, cx), cx)),
            px(22.),
        ));
    }
    d
}

fn list(
    s: &Session,
    e: &Entry,
    search: &gpui_kit::Entity<InputState>,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> Div {
    let q = search.read(cx).value().to_string();
    let typed = q.trim().to_owned();
    let fold = cleis_core::text::fold;
    s.nav.begin(&format!("folder-pick {q}"));
    let id = e.id;
    let mut k = 0;
    let mut rows = div()
        .id("folder-pick-list")
        .max_h(px(300.))
        .overflow_y_scroll()
        .flex()
        .flex_col();
    let mut exact = false;
    for (gk, group, spaces) in targets(s, e) {
        let shown: Vec<_> = spaces
            .into_iter()
            .filter(|(_, n)| typed.is_empty() || fold(n).contains(&fold(&typed)))
            .collect();
        if shown.is_empty() && typed.is_empty() {
            continue;
        }
        rows = rows.child(
            div()
                .px(px(8.))
                .pt(px(8.))
                .pb(px(3.))
                .flex()
                .items_center()
                .gap(px(6.))
                .text_size(TEXT_XS)
                .font_weight(W_MEDIUM)
                .text_color(t.text_muted)
                .child(icon(
                    if gk.is_some() { "server" } else { "lock" },
                    11.,
                    t.text_muted,
                ))
                .child(group.clone()),
        );
        k += 1;
        if shown.is_empty() {
            rows = rows.child(
                div()
                    .h(px(28.))
                    .px(px(8.))
                    .flex()
                    .items_center()
                    .text_color(t.text_faint)
                    .child(crate::trf!("No folder named “{}”", typed)),
            );
            k += 1;
            continue;
        }
        for (sp, name) in shown {
            exact |= fold(&name) == fold(&typed);
            let on = sp == e.space;
            let sel = s.nav.line(
                Some(k),
                std::rc::Rc::new(move |this, _, cx| this.folder_pick_to(id, sp, cx)),
            );
            k += 1;
            let count = s.entries.iter().filter(|x| x.space == sp).count();
            rows = rows.child(
                menu_item(format!("folder-to-{sp}"), t, Some("folder"), "", false)
                    .when(sel, |d| d.bg(t.surface_hover))
                    .child(div().ml(px(-8.)).flex_1().min_w_0().truncate().child(name))
                    .child(if on {
                        icon("check", 13., t.accent_text).into_any_element()
                    } else {
                        div()
                            .text_size(TEXT_SM)
                            .text_color(t.text_muted)
                            .child(count.to_string())
                            .into_any_element()
                    })
                    .on_click(cx.listener(move |this, _, _, cx| this.folder_pick_to(id, sp, cx)))
                    .test_support(),
            );
        }
    }
    let mut foot = div().flex().flex_col();
    if !typed.is_empty() && !exact {
        for (i, (org, name)) in makers(s, e).into_iter().enumerate() {
            let n = typed.clone();
            let o2 = org.clone();
            let sel = s.nav.line(
                None,
                std::rc::Rc::new(move |this, _, cx| this.folder_pick_make(id, &n, o2.clone(), cx)),
            );
            let n = typed.clone();
            foot =
                foot.child(
                    menu_item(
                        format!("folder-make-{i}"),
                        t,
                        Some("plus"),
                        crate::trf!("Create “{}” in {}", typed, name),
                        false,
                    )
                    .when(sel, |d| d.bg(t.surface_hover))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.folder_pick_make(id, &n, org.clone(), cx)
                    }))
                    .test_support(),
                );
        }
    }
    let has_foot = !typed.is_empty() && !exact && !makers(s, e).is_empty();
    menu_box(t)
        .relative()
        .w(px(300.))
        .child(
            div()
                .p(px(2.))
                .child(search_box(search, "folder-search", t, cx)),
        )
        .child(rows.track_scroll(&s.nav.scroll))
        .when(has_foot, |d| {
            d.child(div().h(px(1.)).my(px(4.)).bg(t.line)).child(foot)
        })
}

impl CleisApp {
    /// The folder line clicked: its list opens (its search box made the first time), or closes.
    pub fn toggle_folder_pick(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let made = self
            .session()
            .and_then(|s| s.editor.as_ref())
            .and_then(|ed| ed.folder_search.clone());
        let search =
            match made {
                Some(st) => st,
                None => {
                    let st = cx.new(|cx| {
                        InputState::new(window, cx).placeholder(tr("Find or create a folder"))
                    });
                    let sub =
                        cx.subscribe_in(&st, window, |this: &mut CleisApp, _, ev, window, cx| {
                            match ev {
                                InputEvent::PressEnter { .. } => this.nav_enter(window, cx),
                                InputEvent::Change => cx.notify(),
                                _ => {}
                            }
                        });
                    self._subs.push(sub);
                    if let Some(ed) = self.session().and_then(|s| s.editor.as_mut()) {
                        ed.folder_search = Some(st.clone());
                    }
                    st
                }
            };
        let Some(s) = self.session() else { return };
        s.nav.reset();
        let Some(ed) = s.editor.as_mut() else { return };
        let opening = ed.menu != Some(Menu::Folder);
        ed.menu = opening.then_some(Menu::Folder);
        if opening {
            search.update(cx, |i, cx| {
                i.set_value("", window, cx);
                i.focus(window, cx);
            });
        }
        cx.notify();
    }

    fn close_folder_pick(&mut self) {
        if let Some(s) = self.session() {
            s.nav.reset();
            if let Some(ed) = s.editor.as_mut() {
                ed.menu = None;
            }
        }
    }

    /// A folder chosen: the item moves there (one Ctrl+Z), the inspector stays open.
    pub fn folder_pick_to(&mut self, id: EntryId, to: SpaceId, cx: &mut Context<Self>) {
        self.close_folder_pick();
        self.move_entry(id, to, cx);
        cx.notify();
    }

    /// A typed name made a folder (in My vault, or in the organization shown), the item put in.
    pub fn folder_pick_make(
        &mut self,
        id: EntryId,
        name: &str,
        org: Option<String>,
        cx: &mut Context<Self>,
    ) {
        self.close_folder_pick();
        let made = match org {
            Some(_) => self.org_new_space_quiet(name.to_owned(), cx),
            None => self.session().and_then(|s| {
                use cleis_store::{EncryptionMode, SpaceKind};
                let r = s
                    .vault
                    .create_space(name, SpaceKind::Personal, EncryptionMode::EndToEnd, false)
                    .ok();
                if let Some(sp) = r {
                    s.remember_folder(crate::app::FolderStep::Made(sp));
                    let _ = crate::sync::reload(s);
                }
                r
            }),
        };
        if let Some(sp) = made {
            self.move_entry(id, sp, cx);
        }
        cx.notify();
    }
}
