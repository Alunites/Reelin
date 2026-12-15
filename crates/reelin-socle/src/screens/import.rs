//! Settings › Import & export (screen 14): CSV (or Bitwarden JSON, an XML or HTML export) import in three steps — file,
//! columns, review.

use crate::app::{CleisApp, Phase, Session, Tab};
use crate::i18n::tr;
use crate::theme::*;
use crate::ui::*;
use cleis_core::column::{ColumnKind, Table};
use cleis_core::import_csv::{
    self, Mapping, Outcome, Preview, TARGETS, Target, already_there, target_label,
};
use cleis_core::{Entry, SpaceId};
use gpui_kit::TestSupportExt;
use gpui_kit::prelude::*;
use gpui_kit::{
    Context, Div, ExternalPaths, PathPromptOptions, SharedString, Window, deferred, div, px,
};
use std::path::{Path, PathBuf};

#[derive(Default)]
pub struct ImportState {
    pub file: Option<Loaded>,
    /// Step shown once a file is loaded: 2 = columns, 3 = review.
    pub step: u8,
    /// Row whose target menu is open.
    pub menu: Option<usize>,
    pub space_menu: bool,
    pub space: Option<SpaceId>,
    pub skip_existing: bool,
    pub error: Option<SharedString>,
}

pub struct Loaded {
    pub name: String,
    pub preview: Preview,
    pub mappings: Vec<Mapping>,
}

/// What the review step shows, built from the current mappings.
pub struct Review {
    pub outcome: Outcome,
    pub existing: Vec<bool>,
}

impl Review {
    pub fn new_count(&self, skip_existing: bool) -> usize {
        self.existing
            .iter()
            .filter(|e| !(skip_existing && **e))
            .count()
    }
}

pub(crate) fn steps(t: &Tokens, n: u8) -> Div {
    let step = |k: u8, label: &'static str| {
        let (bg, fg) = if k < n {
            (t.surface_active, t.success_text)
        } else if k == n {
            (t.primary, t.primary_ink)
        } else {
            (t.surface_active, t.text_muted)
        };
        div()
            .flex()
            .items_center()
            .gap(px(6.))
            .text_size(TEXT_SM)
            .text_color(if k == n { t.text } else { t.text_muted })
            .child(
                div()
                    .size(px(18.))
                    .rounded_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(bg)
                    .text_size(TEXT_XS)
                    .text_color(fg)
                    .when(k < n, |d| d.child(icon("check", 12., fg)))
                    .when(k >= n, |d| d.child(k.to_string())),
            )
            .child(crate::i18n::tr_owned(label))
    };
    let line = || div().w(px(24.)).h(px(1.)).bg(t.line_strong);
    div()
        .flex()
        .items_center()
        .gap(px(16.))
        .child(step(1, "File"))
        .child(line())
        .child(step(2, "Columns"))
        .child(line())
        .child(step(3, "Review"))
}

fn head(s: &Session, t: &Tokens, n: u8) -> Div {
    // The organization's page carries its name, as its Sync & backups (D-183).
    let org = for_org(s).and(s.org.as_ref()).map(|o| o.m.name.clone());
    div()
        .flex()
        .items_center()
        .gap(px(12.))
        .min_h(px(32.))
        .child(
            div()
                .text_size(TEXT_XL)
                .line_height(px(26.))
                .font_weight(W_STRONG)
                .child(tr("Import & export")),
        )
        .when_some(org, |d, name| {
            d.child(
                chip(t, Tone::Neutral, name, false)
                    .child(icon("users", 12., t.text_muted))
                    .flex_row_reverse(),
            )
        })
        .child(div().flex_1())
        .child(steps(t, n))
}

/// Select-looking box (`.input.select`).
pub(crate) fn select_box(t: &Tokens, label: impl Into<SharedString>, faint: bool) -> Div {
    value_box(t)
        .w_full()
        .cursor_pointer()
        .child(
            div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .text_ellipsis()
                .when(faint, |d| d.text_color(t.text_faint))
                .child(crate::i18n::tr_owned(&label.into())),
        )
        .child(icon("chevron", 14., t.text_muted))
}

/// The organization's own Import & export page (D-99: never mixed with the personal vault's).
pub const ORG_PAGE: &str = "Organization import & export";

/// This page imports into the organization shown, not the personal vault.
fn for_org(s: &Session) -> Option<String> {
    (s.settings_page == ORG_PAGE)
        .then(|| s.org.as_ref().map(|o| o.m.key()))
        .flatten()
}

/// Spaces this page imports into: the personal vault's, or the organization's this member may
/// write in.
fn spaces(s: &Session) -> Vec<(SpaceId, String)> {
    let org = for_org(s);
    s.spaces
        .iter()
        .filter(|sp| !sp.for_contacts)
        .filter(|sp| match (&org, s.org_of(sp.id)) {
            (None, None) => true,
            (Some(k), Some(o)) => o.m.key() == *k && o.can(cleis_core::org::Perm::Edit),
            _ => false,
        })
        .map(|sp| (sp.id, crate::i18n::space(&sp.name)))
        .collect()
}

fn chosen_space(s: &Session) -> SpaceId {
    let allowed = spaces(s);
    let ok = |sp: &SpaceId| allowed.iter().any(|(id, _)| id == sp);
    s.import
        .space
        .filter(ok)
        .or(match s.filter {
            crate::app::Filter::Space(sp) if ok(&sp) => Some(sp),
            _ => None,
        })
        .or_else(|| for_org(s).and(allowed.first().map(|x| x.0)))
        .unwrap_or_else(|| s.vault.home_space())
}

/// Targets offered for a file column: built-in ones, then the vault's custom columns.
fn targets(s: &Session) -> Vec<(Target, String)> {
    // Skip first, as in the contacts import: at the end of a long list it was below the
    // menu's fold (09/12/2026).
    let mut v: Vec<(Target, String)> = vec![(Target::Skip, tr("Skip").into())];
    v.extend(
        TARGETS
            .iter()
            .filter(|t| **t != Target::Skip)
            .map(|t| (t.clone(), target_label(t).to_owned())),
    );
    let mut custom: Vec<_> = s
        .columns
        .iter()
        .filter(|c| {
            c.table == Table::Vault && !c.builtin && !matches!(c.kind, ColumnKind::Formula { .. })
        })
        .collect();
    custom.sort_by_key(|c| c.order);
    v.extend(
        custom
            .into_iter()
            .map(|c| (Target::Custom(c.id.clone()), c.name.clone())),
    );
    v
}

fn label_of(s: &Session, t: &Target) -> String {
    match t {
        Target::Custom(id) => s
            .columns
            .iter()
            .find(|c| &c.id == id)
            .map(|c| c.name.clone())
            .unwrap_or_else(|| tr("Custom").into()),
        _ => target_label(t).to_owned(),
    }
}

/// Folder names the file gives (Department / category…) that do not exist yet where the import
/// goes (D-102): made by the import.
pub fn new_folders(s: &Session, o: &Outcome) -> Vec<String> {
    let have: Vec<String> = spaces(s)
        .into_iter()
        .map(|(_, n)| cleis_core::text::fold(&n))
        .collect();
    let mut out: Vec<String> = vec![];
    for f in o.folders.iter().flatten() {
        let k = cleis_core::text::fold(f);
        if !have.contains(&k) && !out.iter().any(|x| cleis_core::text::fold(x) == k) {
            out.push(f.clone());
        }
    }
    out
}

pub fn review(s: &Session, l: &Loaded) -> Review {
    let outcome = import_csv::build(
        &l.preview,
        &l.mappings,
        chosen_space(s),
        &s.prefs.currency,
        &s.columns,
    );
    let existing = already_there(&outcome.entries, &s.entries);
    Review { outcome, existing }
}

pub fn page(s: &Session, t: &Tokens, cx: &mut Context<CleisApp>) -> Div {
    let st = &s.import;
    match &st.file {
        None => step_file(s, st, t, cx),
        Some(l) if st.step >= 3 => step_review(s, l, t, cx),
        Some(l) => step_columns(s, l, t, cx),
    }
}

fn step_file(s: &Session, st: &ImportState, t: &Tokens, cx: &mut Context<CleisApp>) -> Div {
    let drop_bg = t.surface_hover;
    let org = for_org(s).and(s.org.as_ref());
    let backups = org.is_some_and(|o| o.can(cleis_core::org::Perm::Backups));
    div()
        .flex()
        .flex_col()
        .gap(px(16.))
        .child(head(s, t, 1))
        .child(
            div()
                .id("import-drop")
                .py(px(32.))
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
                        this.load_import(p, cx);
                    }
                }))
                .child(icon("upload", 16., t.text))
                .child(
                    div()
                        .id("import-hint")
                        .text_color(t.text_muted)
                        .child(tr("Drop a CSV, JSON, XML or HTML file here"))
                        .tooltip(tip(
                            "Notion, Excel, Google Sheets, 1Password, Chrome, Firefox (CSV); Bitwarden (CSV or JSON); KeePass, SafeInCloud, Sticky Password, Password Safe (XML); KeePass, Clipperz, a table saved as a web page (HTML)",
                        )),
                )
                .child(
                    button("import-choose", t, BtnKind::Default, false)
                        .child(tr("Choose a file"))
                        .on_click(cx.listener(|this, _, _, cx| this.choose_import_file(cx)))
                        .test_support(),
                ),
        )
        .when_some(st.error.clone().map(|e| crate::i18n::tr_dynamic(&e)), |d, e| {
            d.child(div().text_size(TEXT_SM).text_color(t.danger_text).child(e))
        })
        // The organization's export is its backup (sealed with the backup key), for those who
        // hold the Backups right.
        .when(org.is_some() && backups, |d| {
            d.child(
                section(t).child(section_title(t, tr("Export"))).child(
                    row(t, true)
                        .child(
                            div()
                                .id("org-export-label")
                                .flex_1()
                                .child(tr("Encrypted export"))
                                .tooltip(tip(tr(
                                    "A sealed copy of the organization, opened with its backup key",
                                ))),
                        )
                        .child(
                            button("org-export", t, BtnKind::Default, true)
                                .child(icon("download", 14., t.text))
                                .child(tr("Export"))
                                .on_click(cx.listener(|this, _, _, cx| this.org_backup_now(cx)))
                                .test_support(),
                        ),
                ),
            )
        })
        .when(org.is_none(), |d| d.child(
            section(t)
                .child(section_title(t, tr("Export")))
                .child(
                    // Audit U-6: the same export as Sync & backups, working here too.
                    row(t, true)
                        .child(
                            div()
                                .id("export-label")
                                .flex_1()
                                .child(tr("Encrypted export"))
                                .tooltip(tip(tr("A sealed copy of your personal vault, opened with the password"))),
                        )
                        .child(
                            button("export", t, BtnKind::Default, true)
                                .child(icon("download", 14., t.text))
                                .child(tr("Export"))
                                .on_click(cx.listener(|this, _, _, cx| this.export_vault(cx)))
                                .test_support(),
                        ),
                ),
        ))
}

fn tip(
    text: &'static str,
) -> impl Fn(&mut Window, &mut gpui_kit::App) -> gpui_kit::AnyView + 'static {
    move |window, cx| {
        gpui_kit::component::tooltip::Tooltip::new(crate::i18n::tr_dynamic(text)).build(window, cx)
    }
}

fn step_columns(s: &Session, l: &Loaded, t: &Tokens, cx: &mut Context<CleisApp>) -> Div {
    let st = &s.import;
    let space_id = chosen_space(s);
    let space_name = spaces(s)
        .into_iter()
        .find(|(id, _)| *id == space_id)
        .map(|(_, n)| n)
        .unwrap_or_default();
    let mut space_list = menu_box(t).top(px(32.)).left_0().w_full();
    for (i, (id, name)) in spaces(s).into_iter().enumerate() {
        space_list = space_list.child(
            menu_item(format!("import-space-{i}"), t, None, name, false)
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(s) = this.session() {
                        s.import.space = Some(id);
                        s.import.space_menu = false;
                    }
                    cx.notify();
                }))
                .test_support(),
        );
    }
    let file_box = div()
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
                .child(l.name.clone())
                .child(
                    div()
                        .text_size(TEXT_SM)
                        .text_color(t.text_muted)
                        .child(crate::trf!(
                            "{} rows · {} columns",
                            l.preview.rows.len(),
                            l.preview.headers.len()
                        )),
                ),
        )
        .child(
            div().w(px(200.)).child(field(
                t,
                "Into space",
                div()
                    .relative()
                    .child(
                        div()
                            .id("import-space")
                            .child(select_box(t, space_name, false))
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some(s) = this.session() {
                                    s.import.space_menu = !s.import.space_menu;
                                    s.import.menu = None;
                                }
                                cx.notify();
                            }))
                            .test_support(),
                    )
                    .when(st.space_menu, |d| {
                        d.child(deferred(crate::ui::drop_in(space_list)))
                    }),
            )),
        )
        .child(
            button("import-change", t, BtnKind::Ghost, true)
                .child(tr("Change"))
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Some(s) = this.session() {
                        s.import = ImportState::default();
                    }
                    cx.notify();
                }))
                .test_support(),
        );

    let cell = || div().flex_1().min_w_0();
    let mut table = section(t).child(
        div()
            .flex()
            .items_center()
            .gap(px(12.))
            .text_size(TEXT_XS)
            .font_weight(W_MEDIUM)
            .text_color(t.text_muted)
            .child(cell().child(tr("File column")))
            .child(div().w(px(24.)))
            .child(cell().child(tr("Cleis column")))
            .child(cell().child(tr("Sample"))),
    );
    let all_targets = targets(s);
    let menu_scroll = s.scrolls.handle("import-map-menu");
    for (i, m) in l.mappings.iter().enumerate() {
        let skip = m.target == Target::Skip;
        let mut list = menu_box(t)
            .top(px(32.))
            .left_0()
            .w_full()
            .max_h(px(320.))
            .id(SharedString::from(format!("map-menu-{i}")))
            .overflow_y_scroll()
            .track_scroll(&menu_scroll);
        // The list takes the wheel before the page under it (D-205).
        list = crate::ui::scroll_first(list, menu_scroll.clone());
        for (k, (target, name)) in all_targets.iter().enumerate() {
            let target2 = target.clone();
            let on = *target == m.target;
            if k == 1 {
                list = list.child(div().flex_none().h(px(1.)).my(px(4.)).bg(t.line));
            }
            list = list.child(
                menu_item(format!("map-{i}-{k}"), t, None, name.clone(), false)
                    .flex_none()
                    .when(on, |d| {
                        d.bg(t.surface_hover).child(div().flex_1()).child(icon(
                            "check",
                            14.,
                            t.accent_text,
                        ))
                    })
                    .on_click(
                        cx.listener(move |this, _, _, cx| this.set_mapping(i, target2.clone(), cx)),
                    )
                    .test_support(),
            );
        }
        table = table.child(
            div()
                .flex()
                .items_center()
                .gap(px(12.))
                .child(
                    cell()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(icon("columns", 14., t.text_muted))
                        .child(
                            div()
                                .min_w_0()
                                .overflow_hidden()
                                .text_ellipsis()
                                .child(m.header.clone()),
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
                                .id(SharedString::from(format!("map-{i}")))
                                .child(select_box(t, label_of(s, &m.target), skip))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if let Some(s) = this.session() {
                                        s.import.menu = if s.import.menu == Some(i) {
                                            None
                                        } else {
                                            Some(i)
                                        };
                                        // Each menu opens at its top.
                                        s.scrolls
                                            .handle("import-map-menu")
                                            .set_offset(gpui_kit::point(px(0.), px(0.)));
                                        s.import.space_menu = false;
                                    }
                                    cx.notify();
                                }))
                                .test_support(),
                        )
                        .when(st.menu == Some(i), |d| {
                            d.child(deferred(crate::ui::drop_in(list)))
                        }),
                )
                .child(
                    cell()
                        .text_size(TEXT_SM)
                        .text_color(t.text_muted)
                        .overflow_hidden()
                        .text_ellipsis()
                        .whitespace_nowrap()
                        .child(m.sample.clone()),
                ),
        );
    }
    let matched = l
        .mappings
        .iter()
        .filter(|m| m.automatic && m.target != Target::Skip)
        .count();
    let skipped = l
        .mappings
        .iter()
        .filter(|m| m.target == Target::Skip)
        .count();
    let has_name = l
        .mappings
        .iter()
        .any(|m| matches!(m.target, Target::Name | Target::Website | Target::Username));
    div()
        .flex()
        .flex_col()
        .gap(px(16.))
        .child(head(s, t, 2))
        .child(file_box)
        .child(table)
        // Audit of 09/12 (small window): the counts and the buttons share one row, so Back and
        // Continue stay in view at 700 px high.
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .when(matched > 0, |d| {
                    d.child(chip(
                        t,
                        Tone::Auto,
                        crate::i18n::plural(matched, "{} column matched", "{} columns matched"),
                        false,
                    ))
                })
                .when(skipped > 0, |d| {
                    d.child(chip(
                        t,
                        Tone::Neutral,
                        crate::trf!("{} skipped", skipped),
                        false,
                    ))
                })
                .child(div().flex_1())
                .child(
                    button("import-back", t, BtnKind::Ghost, false)
                        .child(tr("Back"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(s) = this.session() {
                                s.import = ImportState::default();
                            }
                            cx.notify();
                        }))
                        .test_support(),
                )
                .child(
                    button("import-continue", t, BtnKind::Primary, false)
                        .when(!has_name, |d| d.opacity(0.45))
                        .child(tr("Continue"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(s) = this.session()
                                && has_name
                            {
                                s.import.step = 3;
                                s.import.menu = None;
                                s.import.space_menu = false;
                            }
                            cx.notify();
                        }))
                        .test_support(),
                ),
        )
}

pub(crate) fn stat(t: &Tokens, label: &str, value: usize, warn: bool) -> Div {
    div()
        .flex_1()
        .flex()
        .flex_col()
        .gap(px(4.))
        .child(
            div()
                .text_size(TEXT_XS)
                .font_weight(W_MEDIUM)
                .text_color(t.text_muted)
                .child(crate::i18n::tr_owned(label)),
        )
        .child(
            div()
                .text_size(TEXT_XL)
                .line_height(px(26.))
                .font_weight(W_STRONG)
                .when(warn && value > 0, |d| d.text_color(t.warning_text))
                .child(value.to_string()),
        )
}

fn step_review(s: &Session, l: &Loaded, t: &Tokens, cx: &mut Context<CleisApp>) -> Div {
    let st = &s.import;
    let r = review(s, l);
    let existing = r.existing.iter().filter(|e| **e).count();
    let n = r.new_count(st.skip_existing);
    let folders = new_folders(s, &r.outcome);
    let space_id = chosen_space(s);
    let space_name = spaces(s)
        .into_iter()
        .find(|(id, _)| *id == space_id)
        .map(|(_, n)| n)
        .unwrap_or_default();
    let summary = section(t)
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(icon("file", 16., t.text))
                .child(div().flex_1().child(l.name.clone()))
                .child(
                    div()
                        .text_size(TEXT_SM)
                        .text_color(t.text_muted)
                        .child(crate::trf!("into {}", space_name)),
                ),
        )
        .child(
            div()
                .flex()
                .gap(px(12.))
                .child(stat(t, "New items", n, false))
                .when(!folders.is_empty(), |d| {
                    d.child(
                        div()
                            .id("import-new-folders")
                            .child(stat(t, "New folders", folders.len(), false))
                            .tooltip(crate::ui::tip(folders.join(", ")))
                            .test_support(),
                    )
                })
                .child(stat(t, "Already in the vault", existing, false))
                .child(stat(t, "Warnings", r.outcome.warnings.len(), true)),
        )
        .when(existing > 0, |d| {
            d.child(
                row(t, false)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(tr("Skip items already in the vault")),
                    )
                    .child(
                        switch("import-skip", t, st.skip_existing)
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some(s) = this.session() {
                                    s.import.skip_existing = !s.import.skip_existing;
                                }
                                cx.notify();
                            }))
                            .test_support(),
                    ),
            )
        });
    let mut warnings = section(t).child(section_title(t, tr("Warnings")));
    let mut table = div().flex().flex_col().child(
        div()
            .flex()
            .h(px(30.))
            .items_center()
            .bg(t.bg)
            .border_b_1()
            .border_color(t.line)
            .text_size(TEXT_XS)
            .font_weight(W_MEDIUM)
            .text_color(t.text_muted)
            .child(div().w(px(64.)).px(px(12.)).child(tr("Row")))
            .child(div().flex_1().px(px(12.)).child(tr("Message"))),
    );
    for (line, msg) in r.outcome.warnings.iter().take(200) {
        table = table.child(
            div()
                .flex()
                .h(ROW_H)
                .items_center()
                .border_b_1()
                .border_color(t.line)
                .child(
                    div()
                        .w(px(64.))
                        .px(px(12.))
                        .text_right()
                        .text_color(t.text_muted)
                        .child(line.to_string()),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .px(px(12.))
                        .overflow_hidden()
                        .text_ellipsis()
                        .whitespace_nowrap()
                        .child(crate::i18n::tr_dynamic(msg)),
                ),
        );
    }
    warnings = warnings.child(table);
    div()
        .flex()
        .flex_col()
        .gap(px(16.))
        .child(head(s, t, 3))
        .child(summary)
        .when(!r.outcome.warnings.is_empty(), |d| d.child(warnings))
        .child(
            div()
                .flex()
                .justify_end()
                .gap(px(8.))
                .child(
                    button("import-back", t, BtnKind::Ghost, false)
                        .child(tr("Back"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(s) = this.session() {
                                s.import.step = 2;
                            }
                            cx.notify();
                        }))
                        .test_support(),
                )
                .child(
                    button("import-run", t, BtnKind::Primary, false)
                        .when(n == 0, |d| d.opacity(0.45))
                        .child(crate::trf!(
                            "Import {} item{}",
                            n,
                            if n == 1 { "" } else { "s" }
                        ))
                        .on_click(cx.listener(|this, _, _, cx| this.run_import(cx)))
                        .test_support(),
                ),
        )
}

impl CleisApp {
    pub fn choose_import_file(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(tr("Import").into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await
                && let Some(p) = paths.into_iter().next()
            {
                this.update(cx, |this, cx| this.load_import(&p, cx)).ok();
            }
        })
        .detach();
    }

    /// Reads a CSV (JSON, XML, HTML) file and opens the Columns step with the guessed mapping.
    pub fn load_import(&mut self, path: &Path, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let result = std::fs::read(path)
            .map_err(|e| e.to_string())
            .and_then(|b| {
                let text = import_csv::decode(&b);
                // Bitwarden's JSON export (D-152), an HTML or XML export (14/12/2026) are read
                // into the same table as a CSV.
                if cleis_core::import_json::looks_like_json(&text) {
                    cleis_core::import_json::bitwarden_preview(&text)
                } else if cleis_core::import_html::looks_like_html(&text) {
                    cleis_core::import_html::html_preview(&text)
                } else if cleis_core::import_xml::looks_like_xml(&text) {
                    cleis_core::import_xml::xml_preview(&text)
                } else {
                    import_csv::preview(&text)
                }
                .map_err(|e| e.to_string())
            });
        match result {
            Ok(preview) => {
                let mappings = preview.mappings.clone();
                s.import = ImportState {
                    file: Some(Loaded {
                        name,
                        preview,
                        mappings,
                    }),
                    step: 2,
                    skip_existing: true,
                    ..Default::default()
                };
            }
            Err(e) => {
                s.import.error = Some(format!("{name}: {e}").into());
            }
        }
        cx.notify();
    }

    /// Points a file column at a Cleis column; a column already used elsewhere is skipped there,
    /// so each one receives a single file column.
    pub fn set_mapping(&mut self, row: usize, target: Target, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        s.import.menu = None;
        if let Some(l) = s.import.file.as_mut() {
            if target != Target::Skip {
                for (i, m) in l.mappings.iter_mut().enumerate() {
                    if i != row && m.target == target {
                        m.target = Target::Skip;
                        m.automatic = false;
                    }
                }
            }
            if let Some(m) = l.mappings.get_mut(row) {
                m.target = target;
                m.automatic = false;
            }
        }
        cx.notify();
    }

    pub fn run_import(&mut self, cx: &mut Context<Self>) {
        let Phase::Main(s) = &mut self.phase else {
            return;
        };
        let Some(l) = s.import.file.as_ref() else {
            return;
        };
        let r = review(s, l);
        let org = for_org(s);
        let skip = s.import.skip_existing;
        let mut rows: Vec<(Entry, Option<String>)> = r
            .outcome
            .entries
            .into_iter()
            .zip(r.outcome.folders)
            .zip(r.existing)
            .filter(|(_, ex)| !(skip && *ex))
            .map(|(x, _)| x)
            .collect();
        if rows.is_empty() {
            return;
        }
        // D-102: each folder named by the file (Department / category…), found by its name or
        // made: a personal folder, or a space of the organization (for whoever manages it).
        let manage = org.is_some()
            && s.org
                .as_ref()
                .is_some_and(|o| o.can(cleis_core::org::Perm::Manage));
        let mut found: Vec<(String, SpaceId)> = spaces(s)
            .into_iter()
            .map(|(id, n)| (cleis_core::text::fold(&n), id))
            .collect();
        let names: Vec<String> = {
            let mut v: Vec<String> = vec![];
            for (_, f) in &rows {
                if let Some(f) = f
                    && !v
                        .iter()
                        .any(|x| cleis_core::text::fold(x) == cleis_core::text::fold(f))
                {
                    v.push(f.clone());
                }
            }
            v
        };
        let mut made = 0;
        for name in names {
            let k = cleis_core::text::fold(&name);
            if found.iter().any(|(n, _)| *n == k) {
                continue;
            }
            let id = if org.is_some() {
                if !manage {
                    continue;
                }
                self.org_new_space_quiet(name.clone(), cx)
            } else {
                let Phase::Main(s) = &mut self.phase else {
                    return;
                };
                s.vault
                    .create_space(
                        &name,
                        cleis_store::SpaceKind::Personal,
                        cleis_store::EncryptionMode::EndToEnd,
                        false,
                    )
                    .ok()
            };
            if let Some(id) = id {
                found.push((k, id));
                made += 1;
            }
        }
        let Phase::Main(s) = &mut self.phase else {
            return;
        };
        for (e, f) in rows.iter_mut() {
            let Some(f) = f else { continue };
            let k = cleis_core::text::fold(f);
            match found.iter().find(|(n, _)| *n == k) {
                Some((_, id)) => e.space = *id,
                // Not made (no right to make spaces): the folder's name kept in the notes.
                None => {
                    if !e.notes.is_empty() {
                        e.notes.push('\n');
                    }
                    e.notes.push_str(&crate::trf!("Folder: {}", f));
                }
            }
        }
        let entries: Vec<Entry> = rows.into_iter().map(|(e, _)| e).collect();
        let n = entries.len();
        // Ctrl+Z takes the whole import back (D-161); folders made stay.
        let ids: Vec<_> = entries.iter().map(|e| e.id).collect();
        s.remember_entries(&ids);
        match s.vault.put_entries(&entries) {
            Ok(()) => {
                if made > 0 {
                    let _ = crate::sync::reload(s);
                } else {
                    s.entries.extend(entries);
                }
                s.import = ImportState::default();
                s.tab = Tab::Vault;
                s.filter = crate::app::Filter::All;
                s.refilter();
                self.toast(
                    if made > 0 {
                        crate::trf!(
                            "{} item{} imported · {} new folder{}",
                            n,
                            if n == 1 { "" } else { "s" },
                            made,
                            if made == 1 { "" } else { "s" }
                        )
                    } else {
                        crate::trf!("{} item{} imported", n, if n == 1 { "" } else { "s" })
                    },
                    cx,
                );
            }
            Err(e) => {
                s.import.error = Some(crate::trf!("Not imported: {}", e).into());
                cx.notify();
            }
        }
    }
}

/// Loads a file given on the command line (`--import FILE`, screenshots).
pub fn preload(app: &mut CleisApp, path: PathBuf, cx: &mut Context<CleisApp>) {
    app.load_import(&path, cx);
}
