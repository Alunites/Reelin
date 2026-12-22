//! Contact fields (14/12/2026: types retired): a contact shows the custom fields it fills, and
//! "Add a field" picks one of the contacts' fields or makes a new one for this person. A field
//! travels with the contact (`Contact::field_defs`), so another member sees it too.

use super::contacts::ContactMenu;
use crate::app::{CleisApp, Session};
use crate::i18n::tr;
use crate::theme::*;
use crate::ui::*;
use cleis_core::ColumnId;
use cleis_core::column::{ColumnDef, ColumnKind, Table};
use cleis_core::contact::Contact;
use gpui_kit::TestSupportExt;
use gpui_kit::component::Sizable;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::prelude::*;
use gpui_kit::{Context, Div, Entity, Window, div, px};

/// A field being made from "Add a field" › a kind: its kind, its name box.
pub struct NewField {
    pub kind: ColumnKind,
    pub name: Entity<InputState>,
}

/// The kinds offered for a new field, with their names.
fn new_kinds() -> Vec<(ColumnKind, &'static str)> {
    vec![
        (ColumnKind::Text, "Text"),
        (ColumnKind::Number { decimals: 0 }, "Number"),
        (ColumnKind::Choice { options: vec![] }, "Choice"),
        (ColumnKind::Date, "Date"),
        (ColumnKind::Url, "Link"),
        (ColumnKind::Email, "Email"),
        (ColumnKind::Phone, "Phone"),
        (ColumnKind::Checkbox, "Checkbox"),
    ]
}

fn menu_head(t: &Tokens, label: impl Into<gpui_kit::SharedString>) -> Div {
    div()
        .px(px(8.))
        .pt(px(6.))
        .pb(px(2.))
        .text_size(TEXT_XS)
        .font_weight(W_MEDIUM)
        .text_color(t.text_faint)
        .child(label.into())
}

fn menu_sep(t: &Tokens) -> Div {
    div().h(px(1.)).my(px(4.)).bg(t.line)
}

/// The custom fields the inspector shows for `c`: those it fills, and those added to it since it
/// was opened (empty until typed in), in the columns' order.
pub fn shown_fields(s: &Session, c: &Contact) -> Vec<ColumnDef> {
    let added: &[ColumnId] = match &s.contacts_ui.added_fields {
        Some((id, v)) if *id == c.id => v,
        _ => &[],
    };
    crate::contact_editor::editable_custom(&s.columns, Table::Contacts, c.space)
        .into_iter()
        .filter(|col| c.fields.contains_key(&col.id) || added.contains(&col.id))
        .collect()
}

/// The contacts' fields this contact does not show yet, the most used first.
fn other_fields(s: &Session, c: &Contact) -> Vec<ColumnDef> {
    let shown: Vec<ColumnId> = shown_fields(s, c).into_iter().map(|f| f.id).collect();
    let mut v: Vec<(usize, ColumnDef)> =
        crate::contact_editor::editable_custom(&s.columns, Table::Contacts, c.space)
            .into_iter()
            .filter(|col| !shown.contains(&col.id))
            .map(|col| {
                let n = s
                    .contacts
                    .iter()
                    .filter(|x| x.fields.contains_key(&col.id))
                    .count();
                (n, col.clone())
            })
            .collect();
    v.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.name.cmp(&b.1.name)));
    v.into_iter().map(|(_, c)| c).collect()
}

/// The organizations' label colours (D-242) and the fields that contacts carry and this vault
/// does not know yet (another member's, an import's): added to the contacts' columns, hidden in
/// the list until chosen in Columns.
pub fn load_shared(s: &mut Session) {
    s.shared_labels = s.vault.shared_labels().unwrap_or_default();
    let defs: Vec<cleis_core::column::FieldDef> = s
        .contacts
        .iter()
        .flat_map(|c| c.field_defs.iter().cloned())
        .collect();
    if cleis_core::column::adopt_field_defs(&mut s.columns, &defs) {
        save_contact_columns(s);
    }
}

fn save_contact_columns(s: &Session) {
    let cols: Vec<_> = s
        .columns
        .iter()
        .filter(|c| c.table == Table::Contacts)
        .cloned()
        .collect();
    let _ = s.vault.set_contact_columns(&cols);
}

/// 14/12/2026, once per vault: the contact types retired. Their fields that some contact fills
/// stay (an organization's join the columns from its type's definitions); those no contact
/// fills are deleted; the types are forgotten.
pub fn retire_types(s: &mut Session) {
    let Ok((ids, defs)) = s.vault.retired_contact_types() else {
        return;
    };
    if ids.is_empty() && defs.is_empty() {
        return;
    }
    let mut changed = false;
    for d in defs {
        if !s
            .columns
            .iter()
            .any(|c| c.table == Table::Contacts && c.id == d.id)
        {
            let mut d = d;
            d.visible = false;
            s.columns.push(d);
            changed = true;
        }
    }
    let used = |id: &ColumnId| s.contacts.iter().any(|c| c.fields.contains_key(id));
    let gone: Vec<ColumnId> = ids.iter().filter(|id| !used(id)).cloned().collect();
    let before = s.columns.len();
    s.columns
        .retain(|c| !(c.table == Table::Contacts && !c.builtin && gone.contains(&c.id)));
    changed |= s.columns.len() != before;
    if changed {
        save_contact_columns(s);
    }
    let _ = s.vault.forget_contact_types();
}

/// "+ Add a field" and its menu: the contacts' fields this person does not show yet, then a
/// new field of any kind.
pub fn add_field(s: &Session, c: &Contact, t: &Tokens, cx: &mut Context<CleisApp>) -> Div {
    let ui = &s.contacts_ui;
    let open = ui.menu == Some(ContactMenu::AddField);
    let mut menu = menu_box(t).relative().w(px(260.));
    if let Some(nf) = ui.new_field.as_ref() {
        menu = menu.child(
            div()
                .p(px(4.))
                .flex()
                .items_center()
                .gap(px(8.))
                .child(icon(super::columns::kind_icon(&nf.kind), 14., t.text_muted))
                .child(
                    div()
                        .flex_1()
                        .child(Input::new(&nf.name).id("ct-field-name").small()),
                ),
        );
    } else {
        // D-252 (mockup 79b): the contact's own fields it does not show (E-mail and Phone
        // always show).
        let id = c.id;
        let builtin: Vec<(&str, &str, &str, u8)> = [
            ("ct-builtin-address", "pin", "Address", 0u8),
            ("ct-builtin-website", "globe", "Website", 1),
            ("ct-builtin-birthday", "calendar", "Birthday", 2),
        ]
        .into_iter()
        .filter(|(_, _, _, k)| match k {
            0 => c.addresses.is_empty(),
            1 => c.urls.is_empty(),
            _ => !super::contacts::birthday_shown(s, c),
        })
        .collect();
        if !builtin.is_empty() {
            for (mid, ico, name, k) in builtin {
                menu = menu.child(
                    menu_item(mid, t, Some(ico), tr(name), false)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(s) = this.session() {
                                s.contacts_ui.menu = None;
                            }
                            match k {
                                0 => this.add_contact_row(
                                    id,
                                    cleis_core::contact_edit::List::Address,
                                    cx,
                                ),
                                1 => this.add_contact_row(
                                    id,
                                    cleis_core::contact_edit::List::Url,
                                    cx,
                                ),
                                _ => {
                                    if let Some(s) = this.session() {
                                        s.contacts_ui.added_birthday = Some(id);
                                        s.contacts_ui.focus_next =
                                            Some(cleis_core::contact_edit::Field::Birthday);
                                        s.contacts_ui.editor = None;
                                    }
                                    cx.notify();
                                }
                            }
                        }))
                        .test_support(),
                );
            }
            menu = menu.child(menu_sep(t));
        }
        let others = other_fields(s, c);
        if !others.is_empty() {
            menu = menu.child(menu_head(t, tr("Fields")));
            for col in others.into_iter().take(8) {
                let id = col.id.clone();
                menu = menu.child(
                    menu_item(
                        format!("ct-field-{}", col.id.0),
                        t,
                        Some(super::columns::kind_icon(&col.kind)),
                        col.name.clone(),
                        false,
                    )
                    .on_click(
                        cx.listener(move |this, _, _, cx| this.show_contact_field(id.clone(), cx)),
                    )
                    .test_support(),
                );
            }
            menu = menu.child(menu_sep(t));
        }
        menu = menu.child(menu_head(t, tr("New field")));
        let mut kinds = div().grid().grid_cols(2);
        for (kind, name) in new_kinds() {
            kinds = kinds.child(
                menu_item(
                    format!("ct-kind-{name}"),
                    t,
                    Some(super::columns::kind_icon(&kind)),
                    tr(name),
                    false,
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.start_new_field(kind.clone(), window, cx)
                }))
                .test_support(),
            );
        }
        menu = menu.child(kinds);
    }
    div()
        .relative()
        .flex()
        .child(
            button("ct-add-field", t, BtnKind::Ghost, true)
                .when(open, |b| b.bg(t.surface_hover))
                .text_color(t.text_muted)
                .child(icon("plus", 14., t.text_muted))
                .child(tr("Add a field"))
                .tooltip(tip(tr("A field for this person")))
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Some(s) = this.session() {
                        s.contacts_ui.new_field = None;
                    }
                    this.toggle_contact_menu(ContactMenu::AddField, cx)
                }))
                .test_support(),
        )
        .when(open, |d| {
            d.child(popup_below_left(
                crate::ui::drop_in(menu.occlude()),
                CONTROL_SM,
            ))
        })
}

impl CleisApp {
    /// "Add a field" › a kind: the name box of the new field.
    pub fn start_new_field(
        &mut self,
        kind: ColumnKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let name = cx.new(|cx| InputState::new(window, cx).placeholder(tr("Field name")));
        let k2 = kind.clone();
        let sub = cx.subscribe_in(
            &name,
            window,
            move |this, input, ev: &InputEvent, window, cx| {
                // D-252: Enter, or leaving the box (no Enter needed), makes the field.
                if matches!(ev, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                    let n = input.read(cx).value().trim().to_owned();
                    let still = this
                        .session()
                        .and_then(|s| s.contacts_ui.new_field.as_ref())
                        .is_some_and(|nf| nf.name == *input);
                    if !n.is_empty() && still {
                        this.add_contact_field(&n, k2.clone(), window, cx);
                    }
                }
            },
        );
        name.update(cx, |i, cx| i.focus(window, cx));
        if let Some(s) = self.session() {
            s.contacts_ui.new_field = Some(NewField { kind, name });
            s.contacts_ui.subs.push(sub);
        }
        cx.notify();
    }

    /// A field of the contacts shown on this contact (empty until typed in).
    pub fn show_contact_field(&mut self, id: ColumnId, cx: &mut Context<Self>) {
        let Some(cid) = self
            .session()
            .and_then(|s| s.contacts_ui.editor.as_ref().map(|e| e.contact))
        else {
            return;
        };
        self.show_field_on(cid, id, cx);
    }

    fn show_field_on(&mut self, cid: cleis_core::ContactId, id: ColumnId, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        s.contacts_ui.menu = None;
        s.contacts_ui.new_field = None;
        // D-252: the keyboard goes to its value.
        s.contacts_ui.focus_custom = Some(id.clone());
        match &mut s.contacts_ui.added_fields {
            Some((c, v)) if *c == cid => {
                if !v.contains(&id) {
                    v.push(id);
                }
            }
            other => *other = Some((cid, vec![id])),
        }
        // The inspector's boxes are made again with the field.
        s.contacts_ui.editor = None;
        cx.notify();
    }

    /// A field made (or the one of that name reused) and shown on this contact.
    pub fn add_contact_field(
        &mut self,
        name: &str,
        kind: ColumnKind,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(s) = self.session() else { return };
        let col = match cleis_core::column::contact_field_named(&mut s.columns, name, kind) {
            Ok(c) => c,
            Err(e) => {
                s.toast = Some(crate::i18n::tr_dynamic(&e.to_string()).into());
                cx.notify();
                return;
            }
        };
        // `save_columns` closes the inspector's boxes: the contact is kept to show the field.
        let cid = s.contacts_ui.editor.as_ref().map(|e| e.contact);
        self.save_columns(cx);
        if let Some(cid) = cid {
            self.show_field_on(cid, col, cx);
        }
    }
}

/// Captures and demo (14/12/2026): a person with fields of their own (Languages, Showreel),
/// another field of the contacts offered by "Add a field".
pub fn demo(s: &mut Session) -> Option<cleis_core::ContactId> {
    let mut cols = s.columns.clone();
    let langs =
        cleis_core::column::contact_field_named(&mut cols, "Languages", ColumnKind::Text).ok()?;
    let reel =
        cleis_core::column::contact_field_named(&mut cols, "Showreel", ColumnKind::Url).ok()?;
    cleis_core::column::contact_field_named(&mut cols, "Playing age", ColumnKind::Text).ok()?;
    s.columns = cols;
    save_contact_columns(s);
    let c = s
        .contacts
        .iter_mut()
        .find(|c| c.kind == cleis_core::contact::ContactKind::Person)?;
    c.fields.insert(
        langs,
        cleis_core::column::Value::Text("French, English".into()),
    );
    c.fields.insert(
        reel,
        cleis_core::column::Value::Text("https://reel.example-studio.com".into()),
    );
    c.field_defs = cleis_core::column::field_defs_of(&s.columns, &c.fields);
    let _ = s.vault.put_contact(c);
    Some(c.id)
}
