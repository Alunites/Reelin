//! Inline editing in the contact inspector (screen 20), like the vault inspector: each value is a
//! box written after a short pause, on Enter or when it loses the focus; refused values keep a
//! red border and their message.

use crate::app::{CleisApp, Phase, Tab};
use crate::i18n::tr;
use cleis_core::ContactId;
use cleis_core::contact_edit::{self, Applied, Field, List};
use gpui_kit::component::input::{InputEvent, InputState, TextareaState};
use gpui_kit::prelude::*;
use gpui_kit::{Context, Entity, SharedString, Subscription, Window};
use std::collections::HashMap;

pub struct ContactEditor {
    pub contact: ContactId,
    pub inputs: HashMap<Field, Entity<InputState>>,
    pub notes: Entity<TextareaState>,
    /// New label typed in the inspector (Labels › +).
    pub label: Entity<InputState>,
    /// D-252: a trade typed in the inspector (Trades › +).
    pub trade: Entity<InputState>,
    pub errors: HashMap<Field, SharedString>,
    /// Boxes of the custom fields the contact shows (14/12/2026: chosen per person, those it
    /// fills and those added since it was opened).
    pub custom: Vec<(cleis_core::column::ColumnDef, Entity<InputState>)>,
    pub custom_errors: HashMap<cleis_core::ColumnId, SharedString>,
    /// Boxes typed in since their last save (saved when left, Enter, or the editing ends).
    pub dirty: std::collections::HashSet<Field>,
    /// Boxes whose saved text differs from what was typed (a phone number put in its country's
    /// format): written back at the next render, which has the window.
    pub refresh: Vec<Field>,
    _subs: Vec<Subscription>,
}

fn placeholder(f: Field) -> &'static str {
    match f {
        Field::Name => "Name",
        Field::JobTitle => "Job title",
        Field::Company => "Company",
        Field::Email(_) => "name@example.com",
        Field::Phone(_) => "+33 1 99 00 00 00",
        Field::Address(_) => "Street, postcode city, country",
        Field::Url(_) => "example.com",
        Field::Birthday => "Mar 12",
        Field::Notes => "Notes",
    }
}

impl CleisApp {
    /// The contact shown in the inspector: the selection, or the first one listed.
    pub fn shown_contact(&self) -> Option<ContactId> {
        let Phase::Main(s) = &self.phase else {
            return None;
        };
        // Nothing opens by itself: a click opens a contact (26/11/2026).
        s.selected_contact
            .filter(|id| s.contacts.iter().any(|c| c.id == *id))
    }

    /// Saves what was typed in the contact's boxes and not saved yet.
    pub fn flush_contact_editor(&mut self, cx: &mut Context<Self>) {
        let fields: Vec<Field> = match &self.phase {
            Phase::Main(s) => s
                .contacts_ui
                .editor
                .as_ref()
                .map(|ed| ed.dirty.iter().copied().collect())
                .unwrap_or_default(),
            _ => return,
        };
        for f in fields {
            self.commit_contact_field(f, cx);
        }
    }

    /// Builds the contact boxes (and the search box) when the contact changed.
    pub fn ensure_contact_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let shown = self.shown_contact();
        // The editing of the previous contact ends: what was typed is saved first.
        let leaving = matches!(&self.phase, Phase::Main(s) if s.contacts_ui.editor.as_ref()
            .is_some_and(|ed| Some(ed.contact) != shown && !ed.dirty.is_empty()));
        if leaving {
            self.flush_contact_editor(cx);
        }
        let Phase::Main(s) = &mut self.phase else {
            return;
        };
        if s.tab != Tab::Contacts {
            return;
        }
        if s.contacts_ui.search.is_none() {
            let st = cx.new(|cx| InputState::new(window, cx).placeholder(tr("Search")));
            let sub = cx.subscribe_in(&st, window, |this, input, ev: &InputEvent, _, cx| {
                let Phase::Main(s) = &mut this.phase else {
                    return;
                };
                match ev {
                    InputEvent::Change => {
                        s.contacts_ui.query = input.read(cx).value().to_string();
                        cx.notify();
                    }
                    // As in the Vault: Enter opens the first contact found (03/12/2026).
                    InputEvent::PressEnter { .. } if !s.contacts_ui.query.is_empty() => {
                        s.selected_contact =
                            crate::screens::contacts::listed(s).first().map(|c| c.id);
                        cx.notify();
                    }
                    _ => {}
                }
            });
            s.contacts_ui.search = Some(st);
            s.contacts_ui.subs.push(sub);
        }
        let Some(id) = shown else {
            s.contacts_ui.editor = None;
            return;
        };
        if let Some(ed) = s.contacts_ui.editor.as_mut().filter(|e| e.contact == id) {
            let refresh = std::mem::take(&mut ed.refresh);
            if let Some(c) = s.contacts.iter().find(|c| c.id == id) {
                for f in refresh {
                    if let Some(st) = ed.inputs.get(&f) {
                        let text = contact_edit::text(c, f);
                        st.update(cx, |st, cx| st.set_value(text, window, cx));
                    }
                    ed.dirty.remove(&f);
                }
            }
            return;
        }
        // Fields added to another contact (left empty) are not kept once it is left.
        if s.contacts_ui
            .added_fields
            .as_ref()
            .is_some_and(|(c, _)| *c != id)
        {
            s.contacts_ui.added_fields = None;
        }
        let focus = s.contacts_ui.focus_next.take();
        let focus_custom = s.contacts_ui.focus_custom.take();
        // D-252 (14/12/2026): a row left empty goes away when a contact is opened, existing
        // contacts included (not the row just added to be typed in).
        if focus.is_none()
            && let Some(c) = s.contacts.iter_mut().find(|c| c.id == id)
        {
            let before = (
                c.emails.len(),
                c.phones.len(),
                c.addresses.len(),
                c.urls.len(),
            );
            contact_edit::drop_empty_rows(c);
            if before
                != (
                    c.emails.len(),
                    c.phones.len(),
                    c.addresses.len(),
                    c.urls.len(),
                )
            {
                c.updated = cleis_core::now();
                let _ = s.vault.put_contact(c);
            }
        }
        let Some(c) = s.contacts.iter().find(|c| c.id == id) else {
            return;
        };
        let mut fields = vec![
            Field::Name,
            Field::JobTitle,
            Field::Company,
            Field::Birthday,
        ];
        // E-mail and Phone always show a box (an empty one adds the first row).
        fields.extend((0..c.emails.len().max(1)).map(Field::Email));
        fields.extend((0..c.phones.len().max(1)).map(Field::Phone));
        fields.extend((0..c.addresses.len()).map(Field::Address));
        fields.extend((0..c.urls.len()).map(Field::Url));
        let values: Vec<(Field, String)> = fields
            .into_iter()
            .map(|f| (f, contact_edit::text(c, f)))
            .collect();
        let notes_text = c.notes.clone();
        let cols = crate::screens::contact_fields::shown_fields(s, c);
        let custom_cols: Vec<(cleis_core::column::ColumnDef, String)> = cols
            .into_iter()
            .map(|col| {
                let v = c
                    .cell(&col)
                    .map(|v| field_text(&v, &col.kind))
                    .unwrap_or_default();
                (col, v)
            })
            .collect();
        let mut inputs = HashMap::new();
        let mut subs = vec![];
        for (f, v) in values {
            let st = cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder(tr(placeholder(f)))
                    .default_value(v)
            });
            subs.push(
                cx.subscribe_in(&st, window, move |this, _, ev: &InputEvent, _, cx| {
                    this.on_contact_event(f, ev, cx);
                }),
            );
            if focus == Some(f) {
                st.update(cx, |st, cx| st.focus(window, cx));
            }
            inputs.insert(f, st);
        }
        let mut custom = vec![];
        for (col, v) in custom_cols {
            let st = cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder(tr(custom_placeholder(&col.kind)))
                    .default_value(v)
            });
            let cid = col.id.clone();
            subs.push(
                cx.subscribe_in(&st, window, move |this, _, ev: &InputEvent, _, cx| {
                    match ev {
                        InputEvent::PressEnter { .. } => this.commit_contact_custom(&cid, cx),
                        // D-252: a field left empty goes away.
                        InputEvent::Blur => {
                            this.commit_contact_custom(&cid, cx);
                            this.drop_added_if_empty(&cid, cx);
                        }
                        _ => {}
                    }
                }),
            );
            if focus_custom.as_ref() == Some(&col.id) {
                st.update(cx, |st, cx| st.focus(window, cx));
            }
            custom.push((col, st));
        }
        let notes = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(2, 10)
                .placeholder(tr("Notes"))
                .default_value(notes_text)
        });
        subs.push(
            cx.subscribe_in(&notes, window, |this, _, ev: &InputEvent, _, cx| {
                this.on_contact_event(Field::Notes, ev, cx);
            }),
        );
        // Mockup 81b: the box filters the list; Enter takes the line chosen (a name not there
        // is made: its line comes first).
        let label =
            cx.new(|cx| InputState::new(window, cx).placeholder(tr("Find or create a label")));
        let trade =
            cx.new(|cx| InputState::new(window, cx).placeholder(tr("Find or create a trade")));
        for (st, trade) in [(&label, false), (&trade, true)] {
            subs.push(cx.subscribe_in(
                st,
                window,
                move |this, input, ev: &InputEvent, window, cx| match ev {
                    InputEvent::PressEnter { .. } => {
                        let q = input.read(cx).value().trim().to_owned();
                        let word = if trade { "trade" } else { "label" };
                        let drawn = this
                            .session()
                            .is_some_and(|s| s.nav.is_for(&format!("tags {word} {q}")));
                        if drawn {
                            this.nav_enter(window, cx);
                        } else if !q.is_empty() {
                            // Typed and Enter before the list was drawn again: the name itself.
                            let k = if trade {
                                crate::screens::contact_labels::trade_key(&q)
                            } else {
                                q
                            };
                            this.add_tag(&k, cx);
                        }
                    }
                    InputEvent::Change => cx.notify(),
                    _ => {}
                },
            ));
        }
        if let Phase::Main(s) = &mut self.phase {
            s.contacts_ui.editor = Some(ContactEditor {
                contact: id,
                inputs,
                notes,
                label,
                trade,
                errors: HashMap::new(),
                custom,
                custom_errors: HashMap::new(),
                dirty: Default::default(),
                refresh: vec![],
                _subs: subs,
            });
        }
    }

    /// D-252: a field added to the shown contact and left empty is no longer shown.
    fn drop_added_if_empty(&mut self, col: &cleis_core::ColumnId, cx: &mut Context<Self>) {
        let Phase::Main(s) = &mut self.phase else {
            return;
        };
        let Some(id) = s.contacts_ui.editor.as_ref().map(|e| e.contact) else {
            return;
        };
        let filled = s
            .contacts
            .iter()
            .any(|c| c.id == id && c.fields.contains_key(col));
        if let Some((c, v)) = s.contacts_ui.added_fields.as_mut()
            && *c == id
            && !filled
        {
            v.retain(|x| x != col);
            cx.notify();
        }
    }

    /// D-252 (14/12/2026): Tab (Shift+Tab) in the contact's boxes goes to the next (previous)
    /// box shown; in the name of a new field, makes the field and goes to its value. Returns
    /// false when no box of the contact has the keyboard.
    pub fn contact_tab(&mut self, back: bool, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Phase::Main(s) = &self.phase else {
            return false;
        };
        if let Some(nf) = s.contacts_ui.new_field.as_ref()
            && gpui_kit::Focusable::focus_handle(nf.name.read(cx), cx).is_focused(window)
        {
            let name = nf.name.read(cx).value().trim().to_owned();
            let kind = nf.kind.clone();
            if !name.is_empty() {
                self.add_contact_field(&name, kind, window, cx);
            }
            return true;
        }
        let Some(ed) = s.contacts_ui.editor.as_ref() else {
            return false;
        };
        let Some(c) = s.contacts.iter().find(|c| c.id == ed.contact) else {
            return false;
        };
        let mut order: Vec<gpui_kit::FocusHandle> = vec![];
        let push = |f: Field, order: &mut Vec<gpui_kit::FocusHandle>| {
            if let Some(st) = ed.inputs.get(&f) {
                order.push(gpui_kit::Focusable::focus_handle(st.read(cx), cx));
            }
        };
        for f in [Field::Name, Field::JobTitle, Field::Company] {
            push(f, &mut order);
        }
        for i in 0..c.emails.len().max(1) {
            push(Field::Email(i), &mut order);
        }
        for i in 0..c.phones.len().max(1) {
            push(Field::Phone(i), &mut order);
        }
        for i in 0..c.addresses.len() {
            push(Field::Address(i), &mut order);
        }
        for i in 0..c.urls.len() {
            push(Field::Url(i), &mut order);
        }
        if crate::screens::contacts::birthday_shown(s, c) {
            push(Field::Birthday, &mut order);
        }
        let shown = crate::screens::contact_fields::shown_fields(s, c);
        for (col, st) in &ed.custom {
            if shown.iter().any(|x| x.id == col.id) {
                order.push(gpui_kit::Focusable::focus_handle(st.read(cx), cx));
            }
        }
        order.push(gpui_kit::Focusable::focus_handle(ed.notes.read(cx), cx));
        let Some(at) = order.iter().position(|h| h.is_focused(window)) else {
            return false;
        };
        let next = if back {
            at.checked_sub(1)
        } else {
            Some(at + 1).filter(|n| *n < order.len())
        };
        if let Some(n) = next {
            window.focus(&order[n], cx);
        }
        true
    }

    fn on_contact_event(&mut self, f: Field, ev: &InputEvent, cx: &mut Context<Self>) {
        match ev {
            InputEvent::Change => {
                if let Phase::Main(s) = &mut self.phase
                    && let Some(ed) = s.contacts_ui.editor.as_mut()
                {
                    ed.dirty.insert(f);
                }
            }
            InputEvent::PressEnter { .. } => self.commit_contact_field(f, cx),
            InputEvent::Blur => {
                self.commit_contact_field(f, cx);
                // D-252: Birthday added and left empty goes away.
                if f == Field::Birthday
                    && let Phase::Main(s) = &mut self.phase
                    && let Some(id) = s.contacts_ui.added_birthday
                    && s.contacts
                        .iter()
                        .any(|c| c.id == id && c.birthday.is_none())
                {
                    s.contacts_ui.added_birthday = None;
                    cx.notify();
                }
            }
            InputEvent::Focus => {}
        }
    }

    /// Writes one box of the shown contact.
    pub fn commit_contact_field(&mut self, f: Field, cx: &mut Context<Self>) {
        let Phase::Main(s) = &mut self.phase else {
            return;
        };
        let Some(ed) = s.contacts_ui.editor.as_mut() else {
            return;
        };
        ed.dirty.remove(&f);
        let value = match f {
            Field::Notes => ed.notes.read(cx).value().to_string(),
            _ => match ed.inputs.get(&f) {
                Some(i) => i.read(cx).value().to_string(),
                None => return,
            },
        };
        let id = ed.contact;
        let Some(c) = s.contacts.iter_mut().find(|c| c.id == id) else {
            return;
        };
        let before = c.clone();
        match contact_edit::apply(c, f, &value) {
            Ok(Applied::Unchanged) => {
                ed.errors.remove(&f);
            }
            Ok(r) => {
                ed.errors.remove(&f);
                if r != Applied::Removed && contact_edit::text(c, f) != value.trim() {
                    ed.refresh.push(f);
                }
                crate::app::push_step(
                    &mut s.undo_records,
                    &mut s.redo_records,
                    crate::app::RecordStep {
                        entries: vec![],
                        contacts: vec![(id, crate::app::Was::Live(before))],
                        ..Default::default()
                    },
                );
                let saved = s.vault.put_contact(c);
                s.toast = Some(match saved {
                    Ok(()) => tr("Saved").into(),
                    Err(e) => crate::trf!("Not saved: {}", e).into(),
                });
                if r == Applied::Removed {
                    // Rows moved up: rebuild the boxes.
                    s.contacts_ui.editor = None;
                }
            }
            Err(e) => {
                ed.errors
                    .insert(f, crate::i18n::tr_dynamic(&e.to_string()).into());
            }
        }
        cx.notify();
    }

    /// Writes a custom field of the shown contact, read with its column's type.
    pub fn commit_contact_custom(&mut self, id: &cleis_core::ColumnId, cx: &mut Context<Self>) {
        let Phase::Main(s) = &mut self.phase else {
            return;
        };
        let Some(ed) = s.contacts_ui.editor.as_mut() else {
            return;
        };
        let Some((col, st)) = ed.custom.iter().find(|(c, _)| &c.id == id) else {
            return;
        };
        let text = st.read(cx).value().to_string();
        let col = col.clone();
        let contact = ed.contact;
        let Some(c) = s.contacts.iter_mut().find(|c| c.id == contact) else {
            return;
        };
        match cleis_core::column::Value::parse(&col.kind, &text) {
            Ok(v) => {
                ed.custom_errors.remove(id);
                if c.fields.get(id).cloned() != v {
                    let before = c.clone();
                    crate::app::push_step(
                        &mut s.undo_records,
                        &mut s.redo_records,
                        crate::app::RecordStep {
                            entries: vec![],
                            contacts: vec![(contact, crate::app::Was::Live(before))],
                            ..Default::default()
                        },
                    );
                    match v {
                        Some(v) => c.fields.insert(id.clone(), v),
                        None => c.fields.remove(id),
                    };
                    // The field's name and kind travel with the contact (14/12/2026).
                    c.field_defs = cleis_core::column::field_defs_of(&s.columns, &c.fields);
                    c.updated = cleis_core::now();
                    s.toast = Some(match s.vault.put_contact(c) {
                        Ok(()) => tr("Saved").into(),
                        Err(e) => crate::trf!("Not saved: {}", e).into(),
                    });
                }
            }
            Err(_) => {
                ed.custom_errors
                    .insert(id.clone(), refused(&col.kind).into());
            }
        }
        cx.notify();
    }

    /// Applies a change to the shown contact, saves it and rebuilds the boxes.
    pub fn update_contact(
        &mut self,
        id: ContactId,
        f: impl FnOnce(&mut cleis_core::Contact) -> Option<Field>,
        cx: &mut Context<Self>,
    ) {
        let Phase::Main(s) = &mut self.phase else {
            return;
        };
        let Some(c) = s.contacts.iter_mut().find(|c| c.id == id) else {
            return;
        };
        let before = c.clone();
        let focus = f(c);
        c.field_defs = cleis_core::column::field_defs_of(&s.columns, &c.fields);
        crate::app::push_step(
            &mut s.undo_records,
            &mut s.redo_records,
            crate::app::RecordStep {
                entries: vec![],
                contacts: vec![(id, crate::app::Was::Live(before))],
                ..Default::default()
            },
        );
        c.updated = cleis_core::now();
        if let Err(e) = s.vault.put_contact(c) {
            s.toast = Some(crate::trf!("Not saved: {}", e).into());
        }
        s.contacts_ui.editor = None;
        s.contacts_ui.focus_next = focus;
        cx.notify();
    }

    /// Adds an empty row to a list and puts the cursor in it.
    pub fn add_contact_row(&mut self, id: ContactId, list: List, cx: &mut Context<Self>) {
        self.update_contact(id, |c| Some(contact_edit::add_row(c, list)), cx);
    }

    pub fn add_label(&mut self, text: &str, cx: &mut Context<Self>) {
        self.add_tag(text.trim(), cx);
    }

    /// A label, or a trade (D-252: its key), put on the shown contact.
    pub fn add_tag(&mut self, key: &str, cx: &mut Context<Self>) {
        let label = key.trim().to_owned();
        let Some(id) = self.shown_contact() else {
            return;
        };
        if let Phase::Main(s) = &mut self.phase {
            s.contacts_ui.menu = None;
        }
        if label.is_empty() {
            cx.notify();
            return;
        }
        self.update_contact(
            id,
            move |c| {
                let name = crate::screens::contact_labels::name_of(&label)
                    .trim()
                    .to_owned();
                if !name.is_empty() {
                    crate::screens::contact_labels::tags_mut(c, &label).insert(name);
                }
                None
            },
            cx,
        );
    }
}

/// Custom columns that apply to a space and can be typed into (formulas are computed).
pub fn editable_custom(
    cols: &[cleis_core::column::ColumnDef],
    table: cleis_core::column::Table,
    space: cleis_core::SpaceId,
) -> Vec<cleis_core::column::ColumnDef> {
    let mut v: Vec<cleis_core::column::ColumnDef> = cols
        .iter()
        .filter(|c| c.table == table && !c.builtin)
        .filter(|c| match c.scope {
            cleis_core::column::ColumnScope::AllSpaces => true,
            cleis_core::column::ColumnScope::Space(sp) => sp == space,
        })
        .filter(|c| !matches!(c.kind, cleis_core::column::ColumnKind::Formula { .. }))
        .cloned()
        .collect();
    v.sort_by_key(|c| c.order);
    v
}

/// Text put in a custom field's box: dates stay ISO so they read back unchanged.
pub fn field_text(v: &cleis_core::column::Value, kind: &cleis_core::column::ColumnKind) -> String {
    match v {
        cleis_core::column::Value::Date(d) => d.clone(),
        _ => v.display(kind),
    }
}

pub fn custom_placeholder(kind: &cleis_core::column::ColumnKind) -> &'static str {
    match kind {
        cleis_core::column::ColumnKind::Date => "YYYY-MM-DD",
        cleis_core::column::ColumnKind::Number { .. } => "0",
        cleis_core::column::ColumnKind::Price { .. } => "€15 / month",
        cleis_core::column::ColumnKind::Url => "example.com",
        cleis_core::column::ColumnKind::Email => "name@example.com",
        cleis_core::column::ColumnKind::Checkbox => "Yes or No",
        cleis_core::column::ColumnKind::Choice { .. } => "One of the options",
        _ => "",
    }
}

pub fn refused(kind: &cleis_core::column::ColumnKind) -> String {
    match kind {
        cleis_core::column::ColumnKind::Date => tr("Not a date").into(),
        cleis_core::column::ColumnKind::Number { .. } => tr("Not a number").into(),
        cleis_core::column::ColumnKind::Price { .. } => tr("Not a price").into(),
        cleis_core::column::ColumnKind::Choice { options } => crate::trf!(
            "One of: {}",
            options
                .iter()
                .map(|o| o.label.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        ),
        _ => tr("Not accepted").into(),
    }
}
