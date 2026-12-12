//! Contact types (D-159): the Types of the contacts' sidebar, the fields of a type in the
//! inspector with "Add a field", and the Type bar at the bottom of the inspector.

use super::contacts::{ContactFilter, ContactMenu};
use crate::app::{CleisApp, Session};
use crate::i18n::tr;
use crate::theme::*;
use crate::ui::*;
use cleis_core::ContactId;
use cleis_core::column::ColumnKind;
use cleis_core::contact::Contact;
use cleis_core::contact_type::{self, ContactType, PRESETS};
use gpui_kit::TestSupportExt;
use gpui_kit::component::Sizable;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, Div, Entity, SharedString, Window, div, px};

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

pub fn type_of<'a>(s: &'a Session, c: &Contact) -> Option<&'a ContactType> {
    c.ctype
        .as_deref()
        .and_then(|id| s.contact_types.iter().find(|t| t.id == id))
}

fn menu_head(t: &Tokens, label: impl Into<SharedString>) -> Div {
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

// ---------- the sidebar ----------

/// The section a contact belongs to: `None` for My contacts, else its organization's key.
pub fn owner_of(s: &Session, c: &Contact) -> Option<String> {
    s.org_of(c.space).map(|o| o.m.key())
}

/// The types made in a section (My contacts, an organization), below its folders: a folder's
/// icon, the number of their contacts; a click shows them, their fields as columns.
/// The contacts space holding an organization's types (D-161): its "Uncategorized", else its
/// first contacts folder.
pub fn types_space(s: &Session, org: &str) -> Option<cleis_core::SpaceId> {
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

/// The organizations' types received (D-161) join My contacts' ones, and their fields join
/// the contacts columns (hidden in the list until chosen in Columns).
pub fn load_shared(s: &mut Session) {
    // 10/12/2026: the organizations' label colours come with their types.
    s.shared_labels = s.vault.shared_labels().unwrap_or_default();
    let shared = s.vault.shared_types().unwrap_or_default();
    let mut new_cols = false;
    for x in shared {
        for f in x.fields {
            if !s.columns.iter().any(|c| c.id == f.id) {
                let mut f = f;
                f.visible = false;
                s.columns.push(f);
                new_cols = true;
            }
        }
        match s.contact_types.iter_mut().find(|t| t.id == x.ty.id) {
            Some(t) => *t = x.ty,
            None => s.contact_types.push(x.ty),
        }
    }
    if new_cols {
        let cols: Vec<_> = s
            .columns
            .iter()
            .filter(|c| c.table == cleis_core::column::Table::Contacts)
            .cloned()
            .collect();
        let _ = s.vault.set_contact_columns(&cols);
    }
}

// ---------- the inspector ----------

/// The fields of the contact's type, under its name, then "Add a field".
pub fn type_fields(
    s: &Session,
    c: &Contact,
    fields: Vec<AnyElement>,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> Div {
    let ty = type_of(s, c);
    div()
        .flex()
        .flex_col()
        .gap(px(12.))
        .when_some(ty, |d, ty| {
            d.child(
                div()
                    .pt(px(12.))
                    .border_t_1()
                    .border_color(t.line)
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .text_size(TEXT_XS)
                    .font_weight(W_STRONG)
                    .text_color(t.text_muted)
                    .child(ty.name.clone()),
            )
        })
        .children(fields)
        .child(add_field(s, c, t, cx))
}

/// "+ Add a field" and its menu: the fields its model suggests, the fields of the other
/// types, a new field of any kind.
fn add_field(s: &Session, c: &Contact, t: &Tokens, cx: &mut Context<CleisApp>) -> Div {
    let ui = &s.contacts_ui;
    let open = ui.menu == Some(ContactMenu::AddField);
    let ty = type_of(s, c);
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
        if let Some(ty) = ty {
            let sug = contact_type::suggestions(ty, &s.columns, &|x| crate::i18n::tr_dynamic(x));
            if !sug.is_empty() {
                menu = menu.child(menu_head(t, crate::trf!("Suggested for {}", ty.name)));
                for sg in sug {
                    let name = crate::i18n::tr_dynamic(sg.name);
                    let kind =
                        contact_type::translated(sg.kind.clone(), &|x| crate::i18n::tr_dynamic(x));
                    menu = menu.child(
                        menu_item(
                            format!("ct-sug-{}", sg.name),
                            t,
                            Some(super::columns::kind_icon(&sg.kind)),
                            name.clone(),
                            false,
                        )
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.add_type_field(&name, kind.clone(), window, cx)
                        }))
                        .test_support(),
                    );
                }
                menu = menu.child(menu_sep(t));
            }
        }
        // Fields of the other types, shared rather than made twice.
        let shown: Vec<_> = ty.map(|ty| ty.fields.clone()).unwrap_or_default();
        let others: Vec<_> = s
            .columns
            .iter()
            .filter(|col| {
                col.table == cleis_core::column::Table::Contacts
                    && !col.builtin
                    && !shown.contains(&col.id)
                    && contact_type::typed(&s.contact_types, &col.id)
            })
            .take(6)
            .cloned()
            .collect();
        if !others.is_empty() && ty.is_some() {
            menu = menu.child(menu_head(t, tr("Fields of other types")));
            for col in others {
                let (name, kind) = (col.name.clone(), col.kind.clone());
                menu = menu.child(
                    menu_item(
                        format!("ct-other-{}", col.id.0),
                        t,
                        Some(super::columns::kind_icon(&col.kind)),
                        col.name.clone(),
                        false,
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.add_type_field(&name, kind.clone(), window, cx)
                    }))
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
                .tooltip(tip(match ty {
                    Some(ty) => crate::trf!("Shown for every {}", ty.name),
                    None => tr("Shown for every contact without a type").to_owned(),
                }))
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

/// The bar at the bottom of the inspector: "Type" and the contact's type, to change it among
/// the types of its section (My contacts or its organization).
pub fn type_bar(s: &Session, c: &Contact, t: &Tokens, cx: &mut Context<CleisApp>) -> Div {
    let ui = &s.contacts_ui;
    let open = ui.menu == Some(ContactMenu::Type);
    let ty = type_of(s, c);
    let id = c.id;
    let owner = owner_of(s, c);
    let mut menu = menu_box(t).relative().w(px(240.));
    // One choice among several: its check on the left, as every menu (D-180, D-183).
    menu = menu.child(
        super::ctx::check_item("ct-pick-default", t, "Default", ty.is_none())
            .on_click(
                cx.listener(move |this, _, window, cx| this.set_contact_type(id, None, window, cx)),
            )
            .test_support(),
    );
    for x in s
        .contact_types
        .iter()
        .filter(|x| x.owner == owner || ty.is_some_and(|y| y.id == x.id))
    {
        let tid = x.id.clone();
        menu = menu.child(
            super::ctx::check_item(
                format!("ct-pick-{}", x.id),
                t,
                &x.name,
                ty.is_some_and(|y| y.id == x.id),
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                this.set_contact_type(id, Some(tid.clone()), window, cx)
            }))
            .test_support(),
        );
    }
    let o2 = owner.clone();
    menu = menu.child(menu_sep(t)).child(
        menu_item("ct-new-type", t, Some("plus"), tr("New type…"), false)
            .on_click(cx.listener(move |this, _, window, cx| {
                if let Some(s) = this.session() {
                    s.contacts_ui.menu = None;
                }
                this.open_new_type(o2.clone(), Some(id), window, cx)
            }))
            .test_support(),
    );
    // 10/12/2026: a type is managed here (no more in the sidebar): the one shown deleted.
    let manage = ty.is_some_and(|x| match x.owner.as_deref() {
        None => true,
        Some(k) => s
            .all_orgs()
            .find(|o| o.m.key() == k)
            .is_some_and(|o| o.can(cleis_core::org::Perm::Manage)),
    });
    if let Some(x) = ty.filter(|_| manage) {
        let tid = x.id.clone();
        menu = menu.child(
            menu_item(
                "ct-delete",
                t,
                Some("trash"),
                crate::trf!("Delete the type {}", x.name),
                true,
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                if let Some(s) = this.session() {
                    s.contacts_ui.menu = None;
                }
                this.delete_contact_type(&tid, cx)
            }))
            .test_support(),
        );
    }
    div()
        .flex_none()
        .h(px(48.))
        .px(px(12.))
        .flex()
        .items_center()
        .gap(px(12.))
        .border_t_1()
        .border_color(t.line)
        .child(
            div()
                .w(px(56.))
                .text_size(TEXT_SM)
                .text_color(t.text_muted)
                .child(tr("Type")),
        )
        .child(
            div()
                .relative()
                .child(
                    div()
                        .id("ct-type")
                        .h(CONTROL_MD)
                        .px(px(10.))
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .rounded(RADIUS_MD)
                        .border_1()
                        .border_color(if open { t.accent_text } else { t.line_strong })
                        .bg(t.bg)
                        .cursor_pointer()
                        .hover(|d| d.bg(t.surface_hover))
                        .child(ty.map_or_else(|| tr("Default").to_owned(), |x| x.name.clone()))
                        .child(icon("chevron", 12., t.text_muted))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.toggle_contact_menu(ContactMenu::Type, cx)
                        }))
                        .test_support(),
                )
                .when(open, |d| {
                    d.child(popup_below_left(
                        crate::ui::drop_in(menu.occlude()),
                        CONTROL_MD,
                    ))
                }),
        )
        .child(
            div()
                .flex_1()
                .text_size(TEXT_XS)
                .text_color(t.text_faint)
                .truncate()
                .child(match ty {
                    Some(x) => crate::trf!("{} fields", x.fields.len()),
                    None => String::new(),
                }),
        )
}

// ---------- the New type dialog ----------

/// A type being made (30/11/2026): where, for which contact, its name, its model, its fields.
pub struct NewType {
    pub owner: Option<String>,
    pub contact: Option<ContactId>,
    pub name: Entity<InputState>,
    pub preset: Option<&'static str>,
    pub fields: Vec<(Entity<InputState>, ColumnKind)>,
    /// The field whose kind menu is open.
    pub kind_menu: Option<usize>,
    pub error: Option<SharedString>,
}

/// The dialog: name, a model to start from, the fields (name and kind), Create.
pub fn new_type_dialog(s: &Session, t: &Tokens, cx: &mut Context<CleisApp>) -> Option<AnyElement> {
    let nt = s.contacts_ui.new_type.as_ref()?;
    let place = match &nt.owner {
        None => tr("My contacts").to_owned(),
        Some(k) => s
            .all_orgs()
            .find(|o| &o.m.key() == k)
            .map(|o| o.m.name.clone())
            .unwrap_or_default(),
    };
    let mut models = div().flex().flex_wrap().gap(px(6.));
    for (key, name) in
        std::iter::once((None, "Blank")).chain(PRESETS.iter().map(|p| (Some(p.key), p.name)))
    {
        let on = nt.preset == key;
        models = models.child(
            div()
                .id(SharedString::from(format!(
                    "nt-model-{}",
                    key.unwrap_or("blank")
                )))
                .h(px(26.))
                .px(px(10.))
                .flex()
                .items_center()
                .rounded(RADIUS_MD)
                .border_1()
                .cursor_pointer()
                .text_size(TEXT_SM)
                .when(on, |d| {
                    d.bg(t.accent_soft)
                        .border_color(t.accent_text)
                        .text_color(t.accent_text)
                })
                .when(!on, |d| {
                    d.border_color(t.line_strong)
                        .text_color(t.text_muted)
                        .hover(|d| d.bg(t.surface_hover))
                })
                .child(tr(name))
                .on_click(
                    cx.listener(move |this, _, window, cx| this.new_type_model(key, window, cx)),
                )
                .test_support(),
        );
    }
    let mut fields = div().flex().flex_col().gap(px(6.));
    for (i, (input, kind)) in nt.fields.iter().enumerate() {
        let open = nt.kind_menu == Some(i);
        let mut kmenu = menu_box(t).relative().w(px(170.));
        for (k, name) in new_kinds() {
            let k2 = k.clone();
            kmenu = kmenu.child(
                menu_item(
                    format!("nt-kind-{i}-{name}"),
                    t,
                    Some(super::columns::kind_icon(&k)),
                    tr(name),
                    false,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(nt) = this.session().and_then(|s| s.contacts_ui.new_type.as_mut()) {
                        if let Some(f) = nt.fields.get_mut(i) {
                            f.1 = k2.clone();
                        }
                        nt.kind_menu = None;
                    }
                    cx.notify();
                }))
                .test_support(),
            );
        }
        let kname = new_kinds()
            .into_iter()
            .find(|(k, _)| std::mem::discriminant(k) == std::mem::discriminant(kind))
            .map_or("Text", |(_, n)| n);
        fields = fields.child(
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .child(
                    div()
                        .flex_1()
                        .child(Input::new(input).id(SharedString::from(format!("nt-field-{i}")))),
                )
                .child(
                    div()
                        .relative()
                        .child(
                            button(
                                SharedString::from(format!("nt-kind-{i}")),
                                t,
                                BtnKind::Default,
                                true,
                            )
                            .w(px(130.))
                            .child(icon(super::columns::kind_icon(kind), 13., t.text_muted))
                            .child(div().flex_1().min_w_0().child(tr(kname)))
                            .child(icon("chevron", 11., t.text_muted))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(nt) =
                                    this.session().and_then(|s| s.contacts_ui.new_type.as_mut())
                                {
                                    nt.kind_menu = (nt.kind_menu != Some(i)).then_some(i);
                                }
                                cx.notify();
                            }))
                            .test_support(),
                        )
                        .when(open, |d| {
                            d.child(popup_below_left(
                                crate::ui::drop_in(kmenu.occlude()),
                                CONTROL_MD,
                            ))
                        }),
                )
                .child(
                    icon_button(SharedString::from(format!("nt-drop-{i}")), t, "x", true)
                        .tooltip(tip(tr("Remove")))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(nt) =
                                this.session().and_then(|s| s.contacts_ui.new_type.as_mut())
                                && i < nt.fields.len()
                            {
                                nt.fields.remove(i);
                                nt.kind_menu = None;
                            }
                            cx.notify();
                        }))
                        .test_support(),
                ),
        );
    }
    let dialog = dialog_box(t)
        .w(px(520.))
        .id("nt-dialog")
        .child(
            div()
                .flex()
                .items_center()
                .child(
                    div()
                        .flex_1()
                        .text_size(TEXT_LG)
                        .font_weight(W_STRONG)
                        .child(crate::trf!("New type in {}", place)),
                )
                .child(
                    icon_button("nt-close", t, "x", true)
                        .tooltip(tip(tr("Close")))
                        .on_click(cx.listener(|this, _, _, cx| this.close_new_type(cx)))
                        .test_support(),
                ),
        )
        .child(field(t, "Name", Input::new(&nt.name).id("nt-name")))
        .child(field(t, "Start from", models))
        .child(field(
            t,
            "Fields",
            div().flex().flex_col().gap(px(6.)).child(fields).child(
                div().flex().child(
                    button("nt-add-field", t, BtnKind::Ghost, true)
                        .text_color(t.text_muted)
                        .child(icon("plus", 14., t.text_muted))
                        .child(tr("Add a field"))
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.new_type_field("", ColumnKind::Text, true, window, cx)
                        }))
                        .test_support(),
                ),
            ),
        ))
        .when_some(nt.error.clone(), |d, e| {
            d.child(div().text_size(TEXT_SM).text_color(t.danger_text).child(e))
        })
        .child(
            div()
                .flex()
                .justify_end()
                .gap(px(8.))
                .child(
                    button("nt-cancel", t, BtnKind::Default, true)
                        .child(tr("Cancel"))
                        .on_click(cx.listener(|this, _, _, cx| this.close_new_type(cx)))
                        .test_support(),
                )
                .child(
                    button("nt-create", t, BtnKind::Primary, true)
                        .child(tr("Create"))
                        .on_click(
                            cx.listener(|this, _, window, cx| this.create_new_type(window, cx)),
                        )
                        .test_support(),
                ),
        )
        .test_support();
    Some(
        scrim(t)
            .id("nt-scrim")
            .child(crate::ui::drop_in(dialog))
            .into_any_element(),
    )
}

// ---------- actions ----------

impl CleisApp {
    /// Saves the types (D-161): My contacts' in this vault; an organization's as a record of
    /// one of its contacts spaces, with its fields, so its members receive them (kept here too
    /// while the organization has no contacts space yet).
    pub fn save_contact_types(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let stored = s.vault.shared_types().unwrap_or_default();
        // Audit of 09/12 (bug 5): the types as they were saved, for Ctrl+Z.
        if !s.quiet_steps {
            let mut before = s.vault.contact_types().unwrap_or_default();
            for x in &stored {
                match before.iter_mut().find(|t| t.id == x.ty.id) {
                    Some(t) => *t = x.ty.clone(),
                    None => before.push(x.ty.clone()),
                }
            }
            if before != s.contact_types {
                s.remember(crate::app::RecordStep {
                    types: Some(before),
                    tab: Some(crate::app::Tab::Contacts),
                    ..Default::default()
                });
            }
        }
        let mut local = vec![];
        let mut failed = None;
        for ty in &s.contact_types {
            let space = ty.owner.as_deref().and_then(|k| types_space(s, k));
            let Some(space) = space else {
                local.push(ty.clone());
                continue;
            };
            let fields: Vec<_> = ty
                .fields
                .iter()
                .filter_map(|id| s.columns.iter().find(|c| &c.id == id).cloned())
                .collect();
            let same = stored.iter().any(|x| x.ty == *ty && x.fields == fields);
            if same {
                continue;
            }
            let rec = cleis_core::contact_type::SharedType {
                ty: ty.clone(),
                fields,
                updated: cleis_core::now(),
            };
            if let Err(e) = s.vault.put_shared_type(space, &rec) {
                failed = Some(e.to_string());
            }
        }
        // An organization's type deleted here: its record goes for everyone.
        for x in &stored {
            if !s.contact_types.iter().any(|t| t.id == x.ty.id) {
                let _ = s.vault.purge_shared_type(&x.ty.id);
            }
        }
        if let Err(e) = s.vault.set_contact_types(&local) {
            failed = Some(e.to_string());
        }
        if let Some(e) = failed {
            s.toast = Some(crate::trf!("Not saved: {}", e).into());
        }
        // The inspector's boxes follow the fields.
        s.contacts_ui.editor = None;
        cx.notify();
    }

    /// The type's icon (01/12/2026): `None` puts the folder's back.
    pub fn set_type_icon(&mut self, id: &str, icon: Option<&str>, cx: &mut Context<Self>) {
        if let Some(s) = self.session() {
            if let Some(ty) = s.contact_types.iter_mut().find(|t| t.id == id) {
                match icon {
                    Some(i) => {
                        ty.icon = i.to_owned();
                        ty.show_icon = true;
                    }
                    None => ty.show_icon = false,
                }
            }
            s.contacts_ui.type_menu = None;
        }
        self.save_contact_types(cx);
    }

    /// Deletes a type: its contacts become Default; its fields stay (they hold values).
    pub fn delete_contact_type(&mut self, id: &str, cx: &mut Context<Self>) {
        let from = self.session().map_or(0, |s| s.undo_records.len());
        let ids: Vec<ContactId> = match self.session() {
            Some(s) => {
                s.contacts_ui.type_menu = None;
                s.contact_types.retain(|t| t.id != id);
                s.contacts_ui.picks.types.remove(id);
                if s.contacts_ui.filter == ContactFilter::Type(id.to_owned()) {
                    s.contacts_ui.filter = ContactFilter::All;
                }
                s.contacts
                    .iter()
                    .filter(|c| c.ctype.as_deref() == Some(id))
                    .map(|c| c.id)
                    .collect()
            }
            None => return,
        };
        self.save_contact_types(cx);
        for c in ids {
            self.update_contact(
                c,
                |c| {
                    c.ctype = None;
                    None
                },
                cx,
            );
        }
        if let Some(s) = self.session() {
            // One Ctrl+Z puts the type back with its contacts (audit of 09/12).
            s.merge_steps_since(from);
            s.toast = Some(tr("Type deleted").into());
        }
        cx.notify();
    }

    /// The contact's type (`None`: Default).
    pub fn set_contact_type(
        &mut self,
        id: ContactId,
        ty: Option<String>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(s) = self.session() {
            s.contacts_ui.menu = None;
        }
        self.update_contact(
            id,
            move |c| {
                c.ctype = ty;
                None
            },
            cx,
        );
        if let Some(s) = self.session() {
            s.contacts_ui.editor = None;
        }
        cx.notify();
    }

    /// The New type dialog, for a section (`owner`) and maybe a contact that takes the type.
    pub fn open_new_type(
        &mut self,
        owner: Option<String>,
        contact: Option<ContactId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let name =
            cx.new(|cx| InputState::new(window, cx).placeholder(tr("Actor, client, venue…")));
        let sub = cx.subscribe_in(&name, window, |this, _, ev: &InputEvent, window, cx| {
            if let InputEvent::PressEnter { .. } = ev {
                this.create_new_type(window, cx);
            }
        });
        name.update(cx, |i, cx| i.focus(window, cx));
        if let Some(s) = self.session() {
            s.contacts_ui.menu = None;
            s.contacts_ui.subs.push(sub);
            s.contacts_ui.new_type = Some(NewType {
                owner,
                contact,
                name,
                preset: None,
                fields: vec![],
                kind_menu: None,
                error: None,
            });
        }
        // One empty field to type in from the start.
        self.new_type_field("", ColumnKind::Text, false, window, cx);
        cx.notify();
    }

    /// A field line of the dialog (`focus`: the keyboard goes to it).
    pub fn new_type_field(
        &mut self,
        name: &str,
        kind: ColumnKind,
        focus: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let v = name.to_owned();
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(tr("Field name"))
                .default_value(v)
        });
        let sub = cx.subscribe_in(&input, window, |this, _, ev: &InputEvent, window, cx| {
            if let InputEvent::PressEnter { .. } = ev {
                // Enter on a field: another line below it.
                this.new_type_field("", ColumnKind::Text, true, window, cx);
            }
        });
        if focus {
            input.update(cx, |i, cx| i.focus(window, cx));
        }
        if let Some(s) = self.session()
            && let Some(nt) = s.contacts_ui.new_type.as_mut()
        {
            nt.fields.push((input, kind));
            s.contacts_ui.subs.push(sub);
        }
        cx.notify();
    }

    /// A model chosen in the dialog: its name (when none typed) and its fields.
    pub fn new_type_model(
        &mut self,
        key: Option<&'static str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(nt) = self.session().and_then(|s| s.contacts_ui.new_type.as_mut()) else {
            return;
        };
        nt.preset = key;
        nt.fields.clear();
        nt.kind_menu = None;
        let name = nt.name.clone();
        let p = key.and_then(contact_type::preset);
        if let Some(p) = p {
            let n = crate::i18n::tr_dynamic(p.name);
            if name.read(cx).value().trim().is_empty() {
                name.update(cx, |i, cx| i.set_value(n, window, cx));
            }
            for f in p.fields {
                let kind = contact_type::translated(contact_type::kind_of(f), &|x| {
                    crate::i18n::tr_dynamic(x)
                });
                self.new_type_field(&crate::i18n::tr_dynamic(f), kind, false, window, cx);
            }
        } else {
            self.new_type_field("", ColumnKind::Text, false, window, cx);
        }
        cx.notify();
    }

    pub fn close_new_type(&mut self, cx: &mut Context<Self>) {
        if let Some(s) = self.session() {
            s.contacts_ui.new_type = None;
        }
        cx.notify();
    }

    /// Create: the type, its fields (made, or the ones of that name reused), given to the
    /// contact it was made for.
    pub fn create_new_type(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let Some(nt) = s.contacts_ui.new_type.as_ref() else {
            return;
        };
        let name = nt.name.read(cx).value().trim().to_owned();
        if name.is_empty() {
            if let Some(nt) = s.contacts_ui.new_type.as_mut() {
                nt.error = Some(tr("Give the type a name").into());
            }
            cx.notify();
            return;
        }
        let folded = cleis_core::text::fold(&name);
        if s.contact_types
            .iter()
            .any(|x| x.owner == nt.owner && cleis_core::text::fold(&x.name) == folded)
        {
            if let Some(nt) = s.contacts_ui.new_type.as_mut() {
                nt.error = Some(tr("A type of that name exists already").into());
            }
            cx.notify();
            return;
        }
        let wanted: Vec<(String, ColumnKind)> = nt
            .fields
            .iter()
            .map(|(i, k)| (i.read(cx).value().trim().to_owned(), k.clone()))
            .filter(|(n, _)| !n.is_empty())
            .collect();
        let (owner, contact, preset) = (nt.owner.clone(), nt.contact, nt.preset);
        let types = s.contact_types.clone();
        let mut fields = vec![];
        for (n, k) in wanted {
            if let Ok((id, true)) = contact_type::field_named(&mut s.columns, &types, &n, k)
                && !fields.contains(&id)
            {
                fields.push(id);
            }
        }
        let ty = ContactType {
            id: cleis_core::ColumnId::custom().0,
            name,
            icon: preset
                .and_then(contact_type::preset)
                .map_or("user", |p| p.icon)
                .to_owned(),
            fields,
            preset: preset.map(str::to_owned),
            owner,
            show_icon: false,
        };
        let tid = ty.id.clone();
        s.contact_types.push(ty);
        s.contacts_ui.new_type = None;
        let from = s.undo_records.len();
        self.save_columns(cx);
        self.save_contact_types(cx);
        if let Some(s) = self.session() {
            s.merge_steps_since(from);
        }
        match contact {
            Some(c) => self.set_contact_type(c, Some(tid), window, cx),
            None => {
                if let Some(s) = self.session() {
                    s.contacts_ui.picks.types = [tid].into();
                }
                cx.notify();
            }
        }
    }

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
                if let InputEvent::PressEnter { .. } = ev {
                    let n = input.read(cx).value().trim().to_owned();
                    if !n.is_empty() {
                        this.add_type_field(&n, k2.clone(), window, cx);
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

    /// A field added to the shown contact's type (made, or the one of that name reused); for a
    /// contact without a type, a field of every such contact.
    pub fn add_type_field(
        &mut self,
        name: &str,
        kind: ColumnKind,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(s) = self.session() else { return };
        s.contacts_ui.menu = None;
        s.contacts_ui.new_field = None;
        let Some(cid) = s.contacts_ui.editor.as_ref().map(|e| e.contact) else {
            return;
        };
        let tid = s
            .contacts
            .iter()
            .find(|c| c.id == cid)
            .and_then(|c| c.ctype.clone());
        let types = s.contact_types.clone();
        let (col, own) = match contact_type::field_named(&mut s.columns, &types, name, kind) {
            Ok(c) => c,
            Err(e) => {
                s.toast = Some(crate::i18n::tr_dynamic(&e.to_string()).into());
                cx.notify();
                return;
            }
        };
        if let Some(ty) = tid
            .as_deref()
            .filter(|_| own)
            .and_then(|id| s.contact_types.iter_mut().find(|t| t.id == id))
        {
            if !ty.fields.contains(&col) {
                ty.fields.push(col);
            }
        } else if let Some(c) = s.columns.iter_mut().find(|c| c.id == col) {
            // A field of every contact: a column of the list too, as before (D-159).
            c.visible = true;
        }
        let from = s.undo_records.len();
        self.save_columns(cx);
        self.save_contact_types(cx);
        if let Some(s) = self.session() {
            s.merge_steps_since(from);
        }
    }
}

// ---------- demo (screenshots) ----------

/// Two types and a casting's contacts (D-159), for the captures: Actor and Voice actor, four
/// actors with their fields filled, one voice actor.
pub fn demo(s: &mut Session) -> Option<ContactId> {
    use cleis_core::column::Value;
    use cleis_core::contact::Labeled;
    let tr = |x: &str| crate::i18n::tr_dynamic(x);
    let types = s.contact_types.clone();
    let actor = contact_type::new_type(
        &mut s.columns,
        &types,
        &tr("Actor"),
        "mask",
        Some("actor"),
        &tr,
    );
    let voice = contact_type::new_type(
        &mut s.columns,
        std::slice::from_ref(&actor),
        &tr("Voice actor"),
        "mic",
        Some("voice_actor"),
        &tr,
    );
    let col = |s: &Session, name: &str| {
        let n = tr(name);
        s.columns
            .iter()
            .find(|c| c.table == cleis_core::column::Table::Contacts && c.name == n)
            .map(|c| c.id.clone())
    };
    let space = s
        .spaces
        .iter()
        .find(|sp| sp.for_contacts && sp.kind == cleis_store::SpaceKind::Personal)
        .map(|sp| sp.id)?;
    let people: [(&str, &str, &str, &str, [&str; 7]); 4] = [
        (
            "Inès",
            "Marchand",
            "ines.marchand@example-agency.com",
            "+33 6 99 00 31 10",
            [
                "28–35",
                "168 cm",
                "woman",
                "Chestnut, long",
                "Green",
                "French, English, Italian",
                "Dance, riding",
            ],
        ),
        (
            "Hugo",
            "Perrin",
            "hugo.perrin@example-agency.com",
            "+33 6 99 00 31 22",
            [
                "40–50",
                "182 cm",
                "man",
                "Grey, short",
                "Brown",
                "French, Spanish",
                "Stage combat",
            ],
        ),
        (
            "Nora",
            "Lefèvre",
            "nora.lefevre@example-agency.com",
            "+33 6 99 00 31 37",
            [
                "22–28",
                "160 cm",
                "woman",
                "Black, curly",
                "Brown",
                "French, Arabic",
                "Singing",
            ],
        ),
        (
            "Sarah",
            "Roux",
            "sarah.roux@example-agency.com",
            "+33 6 99 00 31 45",
            [
                "30–38",
                "171 cm",
                "woman",
                "Blond, bob",
                "Blue",
                "French, German",
                "Piano, swimming",
            ],
        ),
    ];
    let names = [
        "Playing age",
        "Height",
        "Gender",
        "Hair",
        "Eyes",
        "Languages",
        "Skills",
    ];
    let mut first = None;
    let mut made = vec![];
    for (given, family, email, phone, vals) in people {
        let mut c = Contact::new(space);
        c.given = given.into();
        c.family = family.into();
        c.company = "Example Agency".into();
        c.emails.push(Labeled::new("Work", email.to_owned()));
        c.phones.push(Labeled::new("Mobile", phone.to_owned()));
        c.ctype = Some(actor.id.clone());
        for (n, v) in names.iter().zip(vals) {
            if let Some(id) = col(s, n) {
                let value = if *n == "Gender" {
                    Value::Choice(v.to_owned())
                } else {
                    Value::Text(v.to_owned())
                };
                c.fields.insert(id, value);
            }
        }
        if let Some(id) = col(s, "Showreel") {
            c.fields.insert(
                id,
                Value::Text(format!("vimeo.com/example-{}", given.to_lowercase())),
            );
        }
        first.get_or_insert(c.id);
        made.push(c);
    }
    let mut v = Contact::new(space);
    v.given = "Clara".into();
    v.family = "Nguyen".into();
    v.emails.push(Labeled::new(
        "Work",
        "clara.nguyen@example-voices.com".to_owned(),
    ));
    v.ctype = Some(voice.id.clone());
    if let Some(id) = col(s, "Voice") {
        v.fields.insert(id, Value::Choice("mezzo-soprano".into()));
    }
    if let Some(id) = col(s, "Languages") {
        v.fields
            .insert(id, Value::Text("French, English, Vietnamese".into()));
    }
    made.push(v);
    for c in &made {
        let _ = s.vault.put_contact(c);
    }
    s.contacts.extend(made);
    s.contact_types.push(actor.clone());
    s.contact_types.push(voice);
    let _ = s.vault.set_contact_types(&s.contact_types);
    let cols: Vec<_> = s
        .columns
        .iter()
        .filter(|c| c.table == cleis_core::column::Table::Contacts)
        .cloned()
        .collect();
    let _ = s.vault.set_contact_columns(&cols);
    s.tab = crate::app::Tab::Contacts;
    s.contacts_ui.picks.types = [actor.id].into();
    s.selected_contact = first;
    first
}
