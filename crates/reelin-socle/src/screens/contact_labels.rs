//! The contacts' labels (mockup 71c, D-239): renamed, given a colour, deleted, as the sign-in
//! labels of the Vault and the Choice options of the Library are. A label is a word kept on
//! each contact; its colour is a preference (`contact_label_colors`), its name's own when none.

use crate::app::{CleisApp, Confirm, ConfirmAction, Session};
use crate::i18n::tr;
use crate::theme::*;
use crate::ui::*;
use cleis_core::ContactId;
use gpui_kit::TestSupportExt;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::prelude::*;
use gpui_kit::{Context, Hsla, MouseButton, SharedString, Window, div, px};

/// D-252 (mockup 79a): a trade is handled as a label whose key has this prefix: its colour
/// (the same preferences and organization record as the labels'), its filter, its menu.
pub const TRADE: &str = "trade:";

pub fn is_trade(k: &str) -> bool {
    k.starts_with(TRADE)
}

/// The name shown for a label or trade key.
pub fn name_of(k: &str) -> &str {
    k.strip_prefix(TRADE).unwrap_or(k)
}

pub fn trade_key(name: &str) -> String {
    format!("{TRADE}{name}")
}

/// `c` carries the label or trade `k`.
pub fn has(c: &cleis_core::Contact, k: &str) -> bool {
    if is_trade(k) {
        c.trades.contains(name_of(k))
    } else {
        c.labels.contains(k)
    }
}

/// The set a key belongs to on a contact (its trades or its labels).
pub fn tags_mut<'a>(
    c: &'a mut cleis_core::Contact,
    k: &str,
) -> &'a mut std::collections::BTreeSet<String> {
    if is_trade(k) {
        &mut c.trades
    } else {
        &mut c.labels
    }
}

/// The tone a label had before colours could be chosen (its name's).
fn named_tone(l: &str) -> Tone {
    match l {
        "Client" => Tone::Set,
        "VIP" => Tone::Warn,
        "Prospect" => Tone::Auto,
        "Team" => Tone::Ok,
        _ => Tone::Neutral,
    }
}

/// The colour chosen for `l`, if any (a name of the labels' palette): an organization's, the
/// same for all its members (10/12/2026), else this person's.
fn chosen<'a>(s: &'a Session, l: &str) -> Option<&'a str> {
    let shared = s
        .shared_labels
        .iter()
        .filter(|x| x.stamps.contains_key(l))
        .max_by_key(|x| x.stamps.get(l).copied().unwrap_or(0));
    if let Some(x) = shared {
        // The organization's choice, even "none" (cleared), stands.
        return x.color(l).or_else(|| {
            let mine = s
                .prefs
                .stamps
                .get("contact_label_colors")
                .copied()
                .unwrap_or(0);
            (mine > x.stamps.get(l).copied().unwrap_or(0))
                .then(|| s.prefs.contact_label_colors.get(l).map(String::as_str))
                .flatten()
                .filter(|c| !c.is_empty())
        });
    }
    s.prefs
        .contact_label_colors
        .get(l)
        .map(String::as_str)
        .filter(|c| !c.is_empty())
}

/// A label's dot in the sidebar and the filter menu.
pub fn dot(s: &Session, t: &Tokens, l: &str) -> Hsla {
    if let Some(c) = chosen(s, l) {
        return super::lib_table::label_color(t, Some(c));
    }
    if is_trade(l) {
        return t.text_faint;
    }
    match named_tone(l) {
        Tone::Set => t.set_text,
        Tone::Warn => t.warning_text,
        Tone::Auto => t.auto_text,
        Tone::Ok => t.success_text,
        _ => t.text_faint,
    }
}

/// A label as a chip (the table's Labels column, the cards, the panel).
pub fn chip(s: &Session, t: &Tokens, l: &str) -> gpui_kit::Div {
    match chosen(s, l) {
        Some(c) => {
            let fg = super::lib_table::label_color(t, Some(c));
            crate::ui::chip(t, Tone::Neutral, name_of(l).to_owned(), false)
                .bg(fg.opacity(0.16))
                .text_color(fg)
        }
        None if is_trade(l) => {
            let fg = t.text_muted;
            crate::ui::chip(t, Tone::Neutral, name_of(l).to_owned(), false).text_color(fg)
        }
        None => crate::ui::chip(t, named_tone(l), l.to_owned(), false),
    }
}

/// The row of a label being renamed in place (double-click, F2, the menu's Rename).
pub fn rename_row(input: &gpui_kit::Entity<InputState>, t: &Tokens, dot: Hsla) -> impl IntoElement {
    div()
        .id("cf-label-rename")
        .flex()
        .items_center()
        .gap(px(8.))
        .h(CONTROL_MD)
        .pl(px(8.))
        .pr(px(4.))
        .rounded(RADIUS_MD)
        .border_2()
        .border_color(t.focus)
        .child(
            div()
                .w(px(16.))
                .flex()
                .justify_center()
                .child(crate::ui::colour_mark(dot)),
        )
        .child(
            div().flex_1().min_w_0().child(
                Input::new(input)
                    .id("cf-label-name")
                    .appearance(false)
                    .h(px(22.)),
            ),
        )
        .tooltip(tip(tr("Enter: keep · Esc: cancel")))
        .test_support()
}

/// The right-click menu of a label (mockup 71c): Rename, the colours, Show only, Select its
/// contacts, Delete.
pub fn menu(s: &Session, t: &Tokens, cx: &mut Context<CleisApp>) -> Option<gpui_kit::Div> {
    use super::ctx::{Rows, act, item, plain};
    let l = s.contacts_ui.label_aim.clone()?;
    let n = s.contacts.iter().filter(|c| has(c, &l)).count();
    let trade = is_trade(&l);
    let mut r = Rows::new(t);
    {
        let l = l.clone();
        r.row(act(
            item("cx-label-rename", t, "pen", tr("Rename"), None, false),
            cx,
            move |this, window, cx| this.start_label_rename(&l, window, cx),
        ));
    }
    // The colours of the labels' palette, the one in use ringed.
    let now = chosen(s, &l).unwrap_or("").to_owned();
    let mut swatches = div().px(px(8.)).pb(px(6.)).flex().flex_wrap().gap(px(7.));
    for (key, name) in super::lib_table::LABEL_COLORS.iter() {
        let colour = if key.is_empty() {
            t.text_faint
        } else {
            super::lib_table::label_color(t, Some(key))
        };
        let on = now == *key;
        let (l2, key2) = (l.clone(), key.to_string());
        swatches = swatches.child(
            div()
                .id(SharedString::from(format!("cx-label-colour-{key}")))
                .size(px(18.))
                .rounded_full()
                .bg(colour)
                .cursor_pointer()
                .when(on, |d| d.border_2().border_color(t.text))
                .tooltip(tip(tr(name)))
                .on_click(
                    cx.listener(move |this, _, _, cx| this.set_contact_label_color(&l2, &key2, cx)),
                )
                .test_support(),
        );
    }
    r.row(
        div()
            .px(px(8.))
            .pt(px(4.))
            .pb(px(4.))
            .text_size(TEXT_XS)
            .font_weight(W_MEDIUM)
            .text_color(t.text_muted)
            .child(tr("Colour")),
    );
    r.row(swatches);
    r.sep();
    {
        let l = l.clone();
        r.row(act(
            item(
                "cx-label-show",
                t,
                "filter",
                crate::trf!("Show only {}", name_of(&l)),
                None,
                false,
            ),
            cx,
            move |this, _, cx| {
                if let Some(s) = this.session() {
                    s.contacts_ui.filter = super::contacts::ContactFilter::Label(l.clone());
                    s.refilter();
                }
                cx.notify();
            },
        ));
    }
    {
        let l = l.clone();
        r.row(act(
            item(
                "cx-label-select",
                t,
                "users",
                crate::i18n::plural(n, "Select its {} contact", "Select its {} contacts"),
                None,
                false,
            ),
            cx,
            move |this, _, cx| this.select_label_contacts(&l, cx),
        ));
    }
    r.sep();
    r.row(act(
        item(
            "cx-label-delete",
            t,
            "trash",
            tr(if trade {
                "Delete trade…"
            } else {
                "Delete label…"
            }),
            None,
            true,
        ),
        cx,
        move |this, _, cx| this.ask_delete_contact_label(&l, cx),
    ));
    let _ = plain;
    Some(r.menu)
}

impl CleisApp {
    /// A label's menu, under the pointer (a right-click on it, or its "…").
    pub fn open_label_menu(
        &mut self,
        l: &str,
        at: gpui_kit::Point<gpui_kit::Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(s) = self.session() {
            s.contacts_ui.label_aim = Some(l.to_owned());
        }
        self.open_ctx(super::ctx::CtxTarget::ContactLabel, at, window, cx);
    }

    /// The label's row becomes a box with its name selected.
    pub fn start_label_rename(&mut self, l: &str, window: &mut Window, cx: &mut Context<Self>) {
        let input = cx.new(|cx| InputState::new(window, cx));
        input.update(cx, |st, cx| {
            st.set_value(name_of(l).to_owned(), window, cx);
            st.focus(window, cx);
            st.select_all(window, cx);
        });
        let sub = cx.subscribe_in(&input, window, |this, _, ev: &InputEvent, _, cx| {
            if matches!(ev, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                this.finish_label_rename(cx);
            }
        });
        if let Some(s) = self.session() {
            s.contacts_ui.label_rename = Some((l.to_owned(), input, sub));
        }
        cx.notify();
    }

    /// Esc: the name stays as it was.
    pub fn cancel_label_rename(&mut self, cx: &mut Context<Self>) {
        if let Some(s) = self.session() {
            s.contacts_ui.label_rename = None;
        }
        cx.notify();
    }

    pub fn finish_label_rename(&mut self, cx: &mut Context<Self>) {
        let Some((old, input, _)) = self
            .session()
            .and_then(|s| s.contacts_ui.label_rename.take())
        else {
            return;
        };
        let new = input.read(cx).value().trim().to_owned();
        let new = if is_trade(&old) && !new.is_empty() {
            trade_key(&new)
        } else {
            new
        };
        if !new.is_empty() && new != old {
            self.rename_contact_label(&old, &new, cx);
        }
        cx.notify();
    }

    fn with_label(&self, l: &str) -> Vec<ContactId> {
        match &self.phase {
            crate::app::Phase::Main(s) => s
                .contacts
                .iter()
                .filter(|c| has(c, l))
                .map(|c| c.id)
                .collect(),
            _ => vec![],
        }
    }

    /// Every contact's `old` becomes `new` (one Ctrl+Z); its colour follows it.
    pub fn rename_contact_label(&mut self, old: &str, new: &str, cx: &mut Context<Self>) {
        let ids = self.with_label(old);
        let from = self.session().map_or(0, |s| s.undo_records.len());
        for id in ids {
            let (old, new) = (old.to_owned(), new.to_owned());
            self.update_contact(
                id,
                move |c| {
                    tags_mut(c, &old).remove(name_of(&old));
                    tags_mut(c, &new).insert(name_of(&new).to_owned());
                    None
                },
                cx,
            );
        }
        let (old2, new2) = (old.to_owned(), new.to_owned());
        self.update_prefs(
            move |p| {
                if let Some(c) = p.contact_label_colors.remove(&old2) {
                    p.contact_label_colors.insert(new2.clone(), c);
                }
            },
            cx,
        );
        let (old3, new3) = (old.to_owned(), new.to_owned());
        self.share_label(&[old, new], move |x, at| x.rename(&old3, &new3, at), cx);
        if let Some(s) = self.session() {
            s.merge_steps_since(from);
            if s.contacts_ui.filter == super::contacts::ContactFilter::Label(old.to_owned()) {
                s.contacts_ui.filter = super::contacts::ContactFilter::Label(new.to_owned());
            }
            s.refilter();
        }
        cx.notify();
    }

    pub fn set_contact_label_color(&mut self, l: &str, colour: &str, cx: &mut Context<Self>) {
        let (l2, c2) = (l.to_owned(), colour.to_owned());
        self.share_label(&[l], move |x, at| x.set(&l2, &c2, at), cx);
        let (l, colour) = (l.to_owned(), colour.to_owned());
        self.update_prefs(
            move |p| {
                if colour.is_empty() {
                    p.contact_label_colors.remove(&l);
                } else {
                    p.contact_label_colors.insert(l.clone(), colour.clone());
                }
            },
            cx,
        );
        cx.notify();
    }

    /// 10/12/2026: a label's colour changed for every organization whose contacts carry it (or
    /// that has a colour for it): kept in its record, sent to its members.
    fn share_label(
        &mut self,
        labels: &[&str],
        change: impl Fn(&mut cleis_core::contact::SharedLabels, i64),
        cx: &mut Context<Self>,
    ) {
        let Some(s) = self.session() else { return };
        let now = cleis_core::now();
        let mut spaces = std::collections::BTreeSet::new();
        for o in s.all_orgs() {
            let k = o.m.key();
            let uses = s.contacts.iter().any(|c| {
                labels.iter().any(|l| has(c, l))
                    && s.org_of(c.space).is_some_and(|x| x.m.key() == k)
            });
            let space = shared_space(s, &k);
            let had = space.is_some_and(|sp| {
                s.shared_labels
                    .iter()
                    .any(|x| x.space == sp && labels.iter().any(|l| x.stamps.contains_key(*l)))
            });
            if let Some(sp) = space.filter(|_| uses || had) {
                spaces.insert(sp);
            }
        }
        let mut failed = None;
        for sp in spaces {
            let mut x = s
                .shared_labels
                .iter()
                .find(|x| x.space == sp)
                .cloned()
                .unwrap_or_else(|| cleis_core::contact::SharedLabels {
                    space: sp,
                    ..Default::default()
                });
            change(&mut x, now);
            match s.vault.put_shared_labels(&x) {
                Ok(()) => match s.shared_labels.iter_mut().find(|y| y.space == sp) {
                    Some(y) => *y = x,
                    None => s.shared_labels.push(x),
                },
                Err(e) => failed = Some(e.to_string()),
            }
        }
        if let Some(e) = failed {
            s.toast = Some(crate::trf!("Not saved: {}", e).into());
        }
        cx.notify();
    }

    /// The contacts that have the label, picked together (the pill's actions then apply).
    pub fn select_label_contacts(&mut self, l: &str, cx: &mut Context<Self>) {
        let ids = self.with_label(l);
        if let Some(s) = self.session() {
            s.picked_contacts = ids.into_iter().collect();
        }
        cx.notify();
    }

    pub fn ask_delete_contact_label(&mut self, l: &str, cx: &mut Context<Self>) {
        let n = self.with_label(l).len();
        if let Some(s) = self.session() {
            s.contacts_ui.label_aim = Some(l.to_owned());
        }
        let title = if is_trade(l) {
            crate::trf!("Delete the trade “{}”?", name_of(l))
        } else {
            crate::trf!("Delete the label “{}”?", l)
        };
        self.ask(
            Confirm {
                title: title.into(),
                body: crate::i18n::plural(
                    n,
                    "It is removed from {} contact. The contact stays.",
                    "It is removed from {} contacts. The contacts stay.",
                )
                .into(),
                button: tr(if is_trade(l) {
                    "Delete trade"
                } else {
                    "Delete label"
                })
                .into(),
                action: ConfirmAction::DeleteContactLabel,
                alt: None,
            },
            cx,
        );
    }

    /// The label taken off every contact (one Ctrl+Z puts it back on them).
    pub fn delete_contact_label(&mut self, l: &str, cx: &mut Context<Self>) {
        let ids = self.with_label(l);
        let from = self.session().map_or(0, |s| s.undo_records.len());
        for id in ids {
            let l = l.to_owned();
            self.update_contact(
                id,
                move |c| {
                    tags_mut(c, &l).remove(name_of(&l));
                    None
                },
                cx,
            );
        }
        if let Some(s) = self.session() {
            s.merge_steps_since(from);
            if s.contacts_ui.filter == super::contacts::ContactFilter::Label(l.to_owned()) {
                s.contacts_ui.filter = super::contacts::ContactFilter::All;
            }
            s.refilter();
            s.toast = Some(
                tr(if is_trade(l) {
                    "Trade deleted · Ctrl+Z to undo"
                } else {
                    "Label deleted · Ctrl+Z to undo"
                })
                .into(),
            );
        }
        cx.notify();
    }
}

/// A label row's right-click and double-click (the sidebar, the filter menu).
pub fn label_row_events(
    el: gpui_kit::Stateful<gpui_kit::Div>,
    l: &str,
    cx: &mut Context<CleisApp>,
) -> gpui_kit::Stateful<gpui_kit::Div> {
    let (l1, l2) = (l.to_owned(), l.to_owned());
    el.on_mouse_down(
        MouseButton::Right,
        cx.listener(move |this, ev: &gpui_kit::MouseDownEvent, window, cx| {
            cx.stop_propagation();
            this.open_label_menu(&l1, ev.position, window, cx);
        }),
    )
    .on_click(
        cx.listener(move |this, ev: &gpui_kit::ClickEvent, window, cx| {
            if ev.click_count() >= 2 {
                this.start_label_rename(&l2, window, cx);
            }
        }),
    )
}

/// The contacts space holding an organization's shared label colours (D-242): its
/// "Uncategorized", else its first contacts folder.
pub fn shared_space(s: &Session, org: &str) -> Option<cleis_core::SpaceId> {
    super::contacts::unfiled_of(s, org).or_else(|| {
        let mut v: Vec<_> = s
            .spaces
            .iter()
            .filter(|sp| sp.for_contacts && s.org_of(sp.id).is_some_and(|o| o.m.key() == org))
            .map(|sp| sp.id)
            .collect();
        v.sort();
        v.first().copied()
    })
}
