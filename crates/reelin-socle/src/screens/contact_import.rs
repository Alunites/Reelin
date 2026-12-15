//! Contacts › Import (D-161, 30/11/2026): the same three steps as the Vault's import — file,
//! columns, review. A CSV from Outlook (English or French), Google, Thunderbird, LinkedIn or a
//! spreadsheet has its columns recognised and shown with where each goes; a column Cleis has no
//! field for becomes a custom field. A vCard goes straight to the review.

use crate::app::{CleisApp, Session};
use crate::i18n::tr;
use crate::theme::*;
use crate::ui::*;
use cleis_core::column::Table;
use cleis_core::import_contacts::{self, Part, Preview, Target};
use cleis_core::{Contact, SpaceId};
use cleis_store::SpaceKind;
use gpui_kit::TestSupportExt;
use gpui_kit::prelude::*;
use gpui_kit::{Context, Div, ExternalPaths, PathPromptOptions, SharedString, div, px};

#[derive(Default)]
pub struct ContactImportUi {
    pub file: Option<Loaded>,
    /// 2: columns, 3: review (a vCard has no columns to choose).
    pub step: u8,
    /// The column whose menu is open.
    pub menu: Option<usize>,
    pub folder_menu: bool,
    pub folder: Option<SpaceId>,
    /// Contacts already in Cleis are left out (on by default).
    pub keep_existing: bool,
    pub error: Option<SharedString>,
}

pub enum Loaded {
    Csv { name: String, preview: Preview },
    Vcard { name: String, text: String },
}

impl Loaded {
    fn name(&self) -> &str {
        match self {
            Loaded::Csv { name, .. } | Loaded::Vcard { name, .. } => name,
        }
    }
}

/// The contacts the file gives, with the custom fields it would make (on a copy of the
/// columns: nothing is saved until Import).
pub fn outcome(s: &Session, l: &Loaded, space: SpaceId) -> import_contacts::ContactImport {
    let mut cols: Vec<_> = s
        .columns
        .iter()
        .filter(|c| c.table == Table::Contacts)
        .cloned()
        .collect();
    match l {
        Loaded::Csv { preview, .. } => import_contacts::build(preview, space, &mut cols),
        Loaded::Vcard { text, .. } => {
            cleis_core::vcard::parse_into(text, space, &mut cols, &crate::i18n::tr_dynamic)
        }
    }
}

/// A contact already in Cleis: one of its email addresses, or the same name and company.
pub fn already_there(s: &Session, c: &Contact) -> bool {
    let f = cleis_core::text::fold;
    let name = f(&c.display_name());
    s.contacts.iter().any(|x| {
        c.emails.iter().any(|e| {
            x.emails
                .iter()
                .any(|y| y.value.eq_ignore_ascii_case(e.value.trim()))
        }) || (f(&x.display_name()) == name && f(&x.company) == f(&c.company))
    })
}

/// The folders a contact may be imported into: the personal ones, and the organization's
/// folders this member may write to.
pub fn folders(s: &Session) -> Vec<(SpaceId, String)> {
    s.spaces
        .iter()
        .filter(|sp| sp.for_contacts)
        .filter(|sp| {
            // A folder no membership claims (an organization left, the demo) stays writable here.
            sp.kind == SpaceKind::Personal
                || s.org_of(sp.id).is_none()
                || s.may(sp.id, cleis_core::org::Perm::Edit)
        })
        .map(|sp| {
            let name = match s.org_of(sp.id) {
                Some(o) => format!("{} › {}", o.m.name, crate::i18n::space(&sp.name)),
                None if Some(sp.id) == super::contacts::personal_default(s) => {
                    tr("My contacts").to_owned()
                }
                None if sp.kind == SpaceKind::Organization => {
                    format!("{} › {}", tr("Shared"), crate::i18n::space(&sp.name))
                }
                None => crate::i18n::space(&sp.name).to_owned(),
            };
            (sp.id, name)
        })
        .collect()
}

/// Where the contacts go: the folder chosen, else the folder shown, else My contacts.
pub fn chosen_folder(s: &Session) -> Option<SpaceId> {
    let list = folders(s);
    let ok = |sp: SpaceId| list.iter().any(|(id, _)| *id == sp).then_some(sp);
    s.contacts_ui
        .import
        .folder
        .and_then(ok)
        .or(match s.contacts_ui.filter {
            super::contacts::ContactFilter::Folder(sp) => ok(sp),
            _ => None,
        })
        .or_else(|| super::contacts::personal_default(s).and_then(ok))
        .or_else(|| list.first().map(|(id, _)| *id))
}

/// A target in the user's language.
pub fn target_name(s: &Session, t: &Target) -> String {
    let lab = |l: &str| crate::i18n::tr_owned(l);
    let part = |p: &Part| match p {
        Part::Street(1) => tr("Street").to_owned(),
        Part::Street(n) => crate::trf!("Street line {}", n),
        Part::Extended => tr("Address, extra line").to_owned(),
        Part::PoBox => tr("PO box").to_owned(),
        Part::City => tr("City").to_owned(),
        Part::Region => tr("Region").to_owned(),
        Part::Postal => tr("Postal code").to_owned(),
        Part::Country => tr("Country").to_owned(),
        Part::Formatted => tr("Full address").to_owned(),
    };
    match t {
        Target::Email { label, group } => format!(
            "{} · {}",
            tr("Email"),
            if group.is_some() {
                tr("label in the file").to_owned()
            } else {
                lab(label)
            }
        ),
        Target::Phone { label, group } => format!(
            "{} · {}",
            tr("Phone"),
            if group.is_some() {
                tr("label in the file").to_owned()
            } else {
                lab(label)
            }
        ),
        Target::Website { label, group } => format!(
            "{} · {}",
            tr("Website"),
            if group.is_some() {
                tr("label in the file").to_owned()
            } else {
                lab(label)
            }
        ),
        Target::Address { slot, part: p } => {
            let slot = if slot.starts_with("address") {
                tr("label in the file").to_owned()
            } else {
                lab(slot)
            };
            format!("{} · {slot}", part(p))
        }
        Target::NoteLine(name) => crate::trf!("Notes · {}", name),
        Target::NoteByLabel(_) => tr("Notes, named by the label beside").to_owned(),
        Target::Field(name) => {
            let f = cleis_core::text::fold(name);
            let exists = s
                .columns
                .iter()
                .any(|c| c.table == Table::Contacts && cleis_core::text::fold(&c.name) == f);
            if exists {
                crate::trf!("Field · {}", name)
            } else {
                crate::trf!("New field · {}", name)
            }
        }
        other => crate::i18n::tr_owned(&other.describe()),
    }
}

/// The page shown by Contacts › Import.
pub fn page(s: &Session, t: &Tokens, cx: &mut Context<CleisApp>) -> Div {
    let ui = &s.contacts_ui.import;
    let step = match &ui.file {
        None => 1,
        Some(_) => ui.step.max(2),
    };
    let body = match &ui.file {
        None => step_file(ui, t, cx),
        Some(l @ Loaded::Csv { preview, .. }) if step == 2 => step_columns(s, l, preview, t, cx),
        Some(l) => step_review(s, l, t, cx),
    };
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .child(
            div()
                .h(px(44.))
                .flex_none()
                .px(px(12.))
                .flex()
                .items_center()
                .gap(px(8.))
                .border_b_1()
                .border_color(t.line)
                .child(
                    div()
                        .flex_1()
                        .font_weight(W_MEDIUM)
                        .child(tr("Import contacts")),
                )
                .child(super::import::steps(t, step)),
        )
        .child(crate::scroll::area(
            "cimport-body",
            &s.scrolls,
            div()
                .id("cimport-body")
                .flex_1()
                .overflow_y_scroll()
                .child(crate::ui::page_in(
                    format!("cimport-{step}"),
                    div()
                        .max_w(px(920.))
                        .mx_auto()
                        .px(px(24.))
                        .py(px(20.))
                        .flex()
                        .flex_col()
                        .gap(px(16.))
                        .child(body),
                )),
            t,
            cx,
        ))
}

fn step_file(ui: &ContactImportUi, t: &Tokens, cx: &mut Context<CleisApp>) -> Div {
    let drop_bg = t.surface_hover;
    div()
        .flex()
        .flex_col()
        .gap(px(12.))
        .child(
            div()
                .id("cimport-drop")
                .py(px(40.))
                .px(px(16.))
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(12.))
                .border_1()
                .border_dashed()
                .border_color(t.line_strong)
                .rounded(RADIUS_LG)
                .drag_over::<ExternalPaths>(move |d, _, _, _| d.bg(drop_bg))
                .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| {
                    if let Some(p) = paths.paths().first() {
                        this.load_contacts_file(p, cx);
                    }
                }))
                .child(icon("upload", 16., t.text))
                .child(
                    div()
                        .id("cimport-hint")
                        .text_color(t.text_muted)
                        .child(tr("Drop a vCard (.vcf) or CSV file here"))
                        .tooltip(tip(tr(
                            "Outlook (classic, new, Outlook.com), Google, Apple and iCloud, Thunderbird, LinkedIn, Yahoo, Proton, a spreadsheet",
                        ))),
                )
                .child(
                    button("cimport-choose", t, BtnKind::Default, false)
                        .child(tr("Choose a file"))
                        .on_click(cx.listener(|this, _, _, cx| this.choose_contacts_file(cx)))
                        .test_support(),
                ),
        )
        .when_some(ui.error.clone(), |d, e| {
            d.child(div().text_size(TEXT_SM).text_color(t.danger_text).child(e))
        })
}

/// The file, where it goes, and Change.
fn file_box(s: &Session, l: &Loaded, info: String, t: &Tokens, cx: &mut Context<CleisApp>) -> Div {
    let ui = &s.contacts_ui.import;
    let chosen = chosen_folder(s);
    let list = folders(s);
    let name = list
        .iter()
        .find(|(id, _)| Some(*id) == chosen)
        .map(|(_, n)| n.clone())
        .unwrap_or_default();
    let mut menu = menu_box(t).relative().w(px(260.)).max_h(px(320.));
    for (i, (id, n)) in list.into_iter().enumerate() {
        let on = Some(id) == chosen;
        menu = menu.child(
            menu_item(format!("cimport-folder-{i}"), t, Some("folder"), n, false)
                .when(on, |d| {
                    d.bg(t.surface_hover).child(div().flex_1()).child(icon(
                        "check",
                        14.,
                        t.accent_text,
                    ))
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(s) = this.session() {
                        s.contacts_ui.import.folder = Some(id);
                        s.contacts_ui.import.folder_menu = false;
                    }
                    cx.notify();
                }))
                .test_support(),
        );
    }
    div()
        .flex()
        .items_center()
        .gap(px(12.))
        .p(px(16.))
        .border_1()
        .border_dashed()
        .border_color(t.line_strong)
        .rounded(RADIUS_LG)
        .child(icon("file", 16., t.text))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(div().truncate().child(l.name().to_owned()))
                .child(
                    div()
                        .text_size(TEXT_SM)
                        .text_color(t.text_muted)
                        .child(info),
                ),
        )
        .child(
            div().w(px(240.)).child(field(
                t,
                "Into folder",
                div()
                    .relative()
                    .child(
                        div()
                            .id("cimport-folder")
                            .child(super::import::select_box(t, name, false))
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some(s) = this.session() {
                                    let st = &mut s.contacts_ui.import;
                                    st.folder_menu = !st.folder_menu;
                                    st.menu = None;
                                }
                                cx.notify();
                            }))
                            .test_support(),
                    )
                    .when(ui.folder_menu, |d| {
                        d.child(popup_below_left(crate::ui::drop_in(menu), CONTROL_MD))
                    }),
            )),
        )
        .child(
            // Level with the folder's box, under its label.
            button("cimport-change", t, BtnKind::Ghost, true)
                .mt(px(22.))
                .child(tr("Change"))
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Some(s) = this.session() {
                        s.contacts_ui.import = ContactImportUi::default();
                    }
                    cx.notify();
                }))
                .test_support(),
        )
}

fn step_columns(
    s: &Session,
    l: &Loaded,
    p: &Preview,
    t: &Tokens,
    cx: &mut Context<CleisApp>,
) -> Div {
    let ui = &s.contacts_ui.import;
    let info = crate::trf!(
        "{} · {} contacts · {} columns kept",
        tr(p.source.name()),
        p.rows.len(),
        p.kept()
    );
    let cell = || div().flex_1().min_w_0();
    let mut table = section(t).gap(px(8.)).child(
        div()
            .flex()
            .items_center()
            .gap(px(12.))
            .text_size(TEXT_XS)
            .font_weight(W_MEDIUM)
            .text_color(t.text_muted)
            .child(cell().child(tr("File column")))
            .child(div().w(px(24.)))
            .child(cell().child(tr("Cleis field")))
            .child(cell().child(tr("Sample"))),
    );
    let mut empty = 0;
    for (i, m) in p.mappings.iter().enumerate() {
        // Outlook writes some ninety columns, most of them empty: only those with values show.
        if m.filled == 0 {
            empty += 1;
            continue;
        }
        let skip = m.target == Target::Skip;
        let open = ui.menu == Some(i);
        let row_el = div()
            .flex()
            .items_center()
            .gap(px(12.))
            .min_h(CONTROL_MD)
            .child(
                cell()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(icon("columns", 14., t.text_muted))
                    .child(div().min_w_0().truncate().child(m.header.clone()))
                    .child(
                        div()
                            .flex_none()
                            .text_size(TEXT_XS)
                            .text_color(t.text_faint)
                            .child(m.filled.to_string()),
                    ),
            )
            .child(div().w(px(24.)).flex().justify_center().child(icon(
                "arrowR",
                14.,
                t.text_faint,
            )))
            .child(
                cell()
                    .relative()
                    .child(
                        div()
                            .id(SharedString::from(format!("cmap-{i}")))
                            .child(super::import::select_box(
                                t,
                                target_name(s, &m.target),
                                skip,
                            ))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(s) = this.session() {
                                    let st = &mut s.contacts_ui.import;
                                    st.menu = (st.menu != Some(i)).then_some(i);
                                    st.folder_menu = false;
                                    // Each menu opens at its top.
                                    s.scrolls
                                        .handle("contact-map-menu")
                                        .set_offset(gpui_kit::point(px(0.), px(0.)));
                                }
                                cx.notify();
                            }))
                            .test_support(),
                    )
                    .when(open, |d| {
                        // The column's own targets first: kept as a field of its name, or not.
                        let mut list = vec![
                            Target::NoteLine(m.header.trim().to_owned()),
                            Target::Field(m.header.trim().to_owned()),
                            Target::Skip,
                        ];
                        let all = import_contacts::targets();
                        if !list.contains(&m.target) && !all.contains(&m.target) {
                            list.insert(0, m.target.clone());
                        }
                        list.extend(
                            all.into_iter()
                                .filter(|x| !list.contains(x))
                                .collect::<Vec<_>>(),
                        );
                        let scroll = s.scrolls.handle("contact-map-menu");
                        let mut menu = menu_box(t)
                            .relative()
                            .w(px(280.))
                            .max_h(px(340.))
                            .id(SharedString::from(format!("cmap-menu-{i}")))
                            .overflow_y_scroll()
                            .track_scroll(&scroll);
                        // The list takes the wheel before the page under it (D-205).
                        menu = crate::ui::scroll_first(menu, scroll.clone());
                        for (k, target) in list.into_iter().enumerate() {
                            let on = target == m.target;
                            let name = target_name(s, &target);
                            let tgt = target.clone();
                            menu = menu.child(
                                menu_item(format!("cmap-{i}-{k}"), t, None, name, false)
                                    .flex_none()
                                    .when(on, |d| {
                                        d.bg(t.surface_hover).child(div().flex_1()).child(icon(
                                            "check",
                                            14.,
                                            t.accent_text,
                                        ))
                                    })
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.set_contact_mapping(i, tgt.clone(), cx)
                                    }))
                                    .test_support(),
                            );
                        }
                        d.child(popup_below_left(crate::ui::drop_in(menu), CONTROL_MD))
                    }),
            )
            .child(
                cell()
                    .truncate()
                    .text_color(if skip { t.text_faint } else { t.text_muted })
                    .child(m.sample.clone()),
            );
        table = table.child(row_el);
    }
    let mut d = div()
        .flex()
        .flex_col()
        .gap(px(16.))
        .child(file_box(s, l, info, t, cx))
        .child(table);
    if empty > 0 {
        d = d.child(
            div()
                .text_size(TEXT_SM)
                .text_color(t.text_faint)
                .child(crate::trf!("{} empty columns not shown", empty)),
        );
    }
    d.child(
        div().flex().justify_end().child(
            button("cimport-next", t, BtnKind::Primary, false)
                .child(tr("Review"))
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Some(s) = this.session() {
                        s.contacts_ui.import.step = 3;
                        s.contacts_ui.import.menu = None;
                    }
                    cx.notify();
                }))
                .test_support(),
        ),
    )
}

fn step_review(s: &Session, l: &Loaded, t: &Tokens, cx: &mut Context<CleisApp>) -> Div {
    let ui = &s.contacts_ui.import;
    let Some(space) = chosen_folder(s) else {
        return div().child(tr("No folder to import into"));
    };
    let r = outcome(s, l, space);
    let existing = r.contacts.iter().filter(|c| already_there(s, c)).count();
    let n = if ui.keep_existing {
        r.contacts.len()
    } else {
        r.contacts.len() - existing
    };
    let info = match l {
        Loaded::Csv { preview, .. } => crate::trf!(
            "{} · {} contacts",
            tr(preview.source.name()),
            preview.rows.len()
        ),
        Loaded::Vcard { .. } => crate::trf!("vCard · {} contacts", r.contacts.len()),
    };
    let mut summary = section(t).child(
        div()
            .flex()
            .gap(px(12.))
            .child(super::import::stat(t, "New contacts", n, false))
            .child(
                div()
                    .flex_1()
                    .id("cimport-new-fields")
                    .child(super::import::stat(
                        t,
                        "New fields",
                        r.new_fields.len(),
                        false,
                    ))
                    .when(!r.new_fields.is_empty(), |d| {
                        d.tooltip(tip(r.new_fields.join(", ")))
                    }),
            )
            .child(super::import::stat(t, "Already in Cleis", existing, false))
            .child(super::import::stat(t, "Warnings", r.warnings.len(), true)),
    );
    if existing > 0 {
        summary = summary.child(
            row(t, false)
                .child(
                    div()
                        .flex_1()
                        .child(tr("Import the contacts already in Cleis too")),
                )
                .child(
                    switch("cimport-keep", t, ui.keep_existing)
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(s) = this.session() {
                                s.contacts_ui.import.keep_existing =
                                    !s.contacts_ui.import.keep_existing;
                            }
                            cx.notify();
                        }))
                        .test_support(),
                ),
        );
    }
    if !r.new_fields.is_empty() {
        let mut chips = div().flex().flex_wrap().gap(px(6.));
        for f in &r.new_fields {
            chips = chips.child(chip(t, Tone::Neutral, f.clone(), false));
        }
        summary = summary.child(
            row(t, false)
                .items_start()
                .child(
                    div()
                        .w(px(140.))
                        .flex_none()
                        .text_color(t.text_muted)
                        .child(tr("Custom fields made")),
                )
                .child(div().flex_1().child(chips)),
        );
    }
    let mut d = div()
        .flex()
        .flex_col()
        .gap(px(16.))
        .child(file_box(s, l, info, t, cx))
        .child(summary);
    // The first contacts, as they will look.
    let mut sample = section(t)
        .gap(px(0.))
        .py(px(4.))
        .child(section_title(t, "First contacts").py(px(8.)));
    for c in r.contacts.iter().take(5) {
        let old = already_there(s, c);
        sample = sample.child(
            div()
                .h(ROW_H)
                .flex()
                .items_center()
                .gap(px(12.))
                .border_t_1()
                .border_color(t.line)
                .when(old && !ui.keep_existing, |d| d.opacity(0.45))
                .child(crate::ui::contact_avatar(t, c, 24.))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .font_weight(W_MEDIUM)
                        .child(c.display_name()),
                )
                .child(
                    div()
                        .w(px(180.))
                        .truncate()
                        .text_color(t.text_muted)
                        .child(c.company.clone()),
                )
                .child(
                    div()
                        .w(px(240.))
                        .truncate()
                        .text_color(t.text_muted)
                        .child(c.primary_email().unwrap_or_default()),
                )
                .when(old, |d| {
                    d.child(chip(t, Tone::Neutral, tr("In Cleis"), false))
                }),
        );
    }
    d = d.child(sample);
    if !r.warnings.is_empty() {
        let mut w = section(t).child(section_title(t, "Warnings"));
        for (line, msg) in r.warnings.iter().take(8) {
            w = w.child(
                div()
                    .flex()
                    .gap(px(12.))
                    .text_size(TEXT_SM)
                    .child(
                        div()
                            .w(px(80.))
                            .text_color(t.text_muted)
                            .child(crate::trf!("Line {}", line)),
                    )
                    .child(div().flex_1().child(crate::i18n::tr_dynamic(msg))),
            );
        }
        d = d.child(w);
    }
    let csv = matches!(l, Loaded::Csv { .. });
    d.child(
        div()
            .flex()
            .items_center()
            .gap(px(8.))
            .when(csv, |d| {
                d.child(
                    // D-183: « Back », as every step that goes back.
                    button("cimport-back", t, BtnKind::Default, false)
                        .child(tr("Back"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(s) = this.session() {
                                s.contacts_ui.import.step = 2;
                            }
                            cx.notify();
                        }))
                        .test_support(),
                )
            })
            .child(div().flex_1())
            .child(
                button("cimport-run", t, BtnKind::Primary, false)
                    .when(n == 0, |d| d.opacity(0.5))
                    .child(if n == 1 {
                        tr("Import 1 contact").to_owned()
                    } else {
                        crate::trf!("Import {} contacts", n)
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if n > 0 {
                            this.run_contact_import(cx)
                        }
                    }))
                    .test_support(),
            ),
    )
}

impl CleisApp {
    /// Contacts › Import: the import page.
    pub fn open_contact_import(&mut self, cx: &mut Context<Self>) {
        // Into the folder shown, or the organization shown (its "Uncategorized", else its
        // first folder this member may write to, else an "Uncategorized" an admin makes, as
        // for a new contact), unless another was chosen for this file. 09/12/2026: an
        // organization's section imported into My contacts.
        let shown = self.session().and_then(|s| {
            if s.contacts_ui.import.file.is_some() {
                return None;
            }
            match &s.contacts_ui.filter {
                super::contacts::ContactFilter::Folder(sp) => Some(Ok(*sp)),
                super::contacts::ContactFilter::Org(k) => Some(Err(k.clone())),
                _ => None,
            }
        });
        let folder = match shown {
            Some(Ok(sp)) => Some(sp),
            Some(Err(k)) => {
                let existing = self.session().and_then(|s| {
                    let list = folders(s);
                    let ours = |sp: &SpaceId| s.org_of(*sp).is_some_and(|o| o.m.key() == k);
                    super::contacts::unfiled_of(s, &k)
                        .filter(|sp| list.iter().any(|(id, _)| id == sp))
                        .or_else(|| list.iter().map(|(sp, _)| *sp).find(ours))
                });
                existing.or_else(|| {
                    let manage = self.session().is_some_and(|s| {
                        s.all_orgs()
                            .find(|o| o.m.key() == k)
                            .is_some_and(|o| o.can(cleis_core::org::Perm::Manage))
                    });
                    manage
                        .then(|| {
                            self.in_org(&k, |app| {
                                app.org_new_contacts_space("Uncategorized".into(), true, cx)
                            })
                            .flatten()
                        })
                        .flatten()
                })
            }
            None => None,
        };
        if let Some(s) = self.session() {
            if folder.is_some() {
                s.contacts_ui.import.folder = folder;
            }
            s.contacts_ui.filter = super::contacts::ContactFilter::Import;
            s.contacts_ui.editor = None;
            s.selected_contact = None;
        }
        cx.notify();
    }

    pub fn choose_contacts_file(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(tr("Import").into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await {
                this.update(cx, |this, cx| {
                    if let Some(p) = paths.first() {
                        this.load_contacts_file(p, cx);
                    }
                })
                .ok();
            }
        })
        .detach();
    }

    /// Reads a .vcf or .csv file (any encoding Outlook writes: UTF-8, UTF-16, Windows-1252).
    pub fn load_contacts_file(&mut self, path: &std::path::Path, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let text = match std::fs::read(path) {
            Ok(b) => cleis_core::import_csv::decode(&b),
            Err(e) => {
                s.contacts_ui.import.error = Some(crate::trf!("Not read: {}", e).into());
                cx.notify();
                return;
            }
        };
        let vcard = path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("vcf") || e.eq_ignore_ascii_case("vcard"))
            || text
                .trim_start_matches('\u{feff}')
                .trim_start()
                .to_ascii_uppercase()
                .starts_with("BEGIN:VCARD");
        self.load_contacts_text(name, text, vcard, cx);
    }

    pub fn load_contacts_text(
        &mut self,
        name: String,
        text: String,
        vcard: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(s) = self.session() else { return };
        let st = &mut s.contacts_ui.import;
        st.error = None;
        st.menu = None;
        st.folder_menu = false;
        if vcard {
            if !text.to_ascii_uppercase().contains("BEGIN:VCARD") {
                st.error = Some(tr("No contact found in this file").into());
            } else {
                st.file = Some(Loaded::Vcard { name, text });
                st.step = 3;
            }
        } else {
            match import_contacts::preview(&text) {
                Ok(p) if !p.rows.is_empty() => {
                    st.file = Some(Loaded::Csv { name, preview: p });
                    st.step = 2;
                }
                Ok(_) => st.error = Some(tr("No contact found in this file").into()),
                Err(e) => st.error = Some(crate::trf!("Not read: {}", e).into()),
            }
        }
        cx.notify();
    }

    pub fn set_contact_mapping(&mut self, i: usize, target: Target, cx: &mut Context<Self>) {
        if let Some(s) = self.session() {
            let st = &mut s.contacts_ui.import;
            if let Some(Loaded::Csv { preview, .. }) = &mut st.file
                && let Some(m) = preview.mappings.get_mut(i)
            {
                m.target = target;
            }
            st.menu = None;
        }
        cx.notify();
    }

    /// Saves the contacts (and the custom fields they need), then shows them in their folder.
    pub fn run_contact_import(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let Some(space) = chosen_folder(s) else {
            return;
        };
        let Some(l) = s.contacts_ui.import.file.as_ref() else {
            return;
        };
        let mut cols: Vec<_> = s
            .columns
            .iter()
            .filter(|c| c.table == Table::Contacts)
            .cloned()
            .collect();
        let r = match l {
            Loaded::Csv { preview, .. } => import_contacts::build(preview, space, &mut cols),
            Loaded::Vcard { text, .. } => {
                cleis_core::vcard::parse_into(text, space, &mut cols, &crate::i18n::tr_dynamic)
            }
        };
        let keep = s.contacts_ui.import.keep_existing;
        let new: Vec<Contact> = r
            .contacts
            .into_iter()
            .filter(|c| keep || !already_there(s, c))
            .map(|mut c| {
                // Its fields' names and kinds travel with it (14/12/2026).
                c.field_defs = cleis_core::column::field_defs_of(&cols, &c.fields);
                c
            })
            .collect();
        let n = new.len();
        // Ctrl+Z takes the whole import back.
        let ids: Vec<_> = new.iter().map(|c| c.id).collect();
        s.remember_contacts(&ids);
        let saved = if r.new_fields.is_empty() {
            Ok(())
        } else {
            s.vault.set_contact_columns(&cols)
        }
        .and_then(|()| s.vault.put_contacts(&new));
        match saved {
            Ok(()) => {
                if !r.new_fields.is_empty() {
                    s.columns.retain(|c| c.table != Table::Contacts);
                    s.columns.extend(cols);
                }
                s.contacts.extend(new);
                s.contacts_ui.import = ContactImportUi::default();
                s.contacts_ui.filter = super::contacts::ContactFilter::Folder(space);
                if super::contacts::personal_default(s) == Some(space) {
                    s.contacts_ui.filter = super::contacts::ContactFilter::Mine;
                }
                s.toast = Some(if n == 1 {
                    tr("1 contact imported").into()
                } else {
                    crate::trf!("{} contacts imported", n).into()
                });
            }
            Err(e) => s.toast = Some(crate::trf!("Not imported: {}", e).into()),
        }
        cx.notify();
    }
}
