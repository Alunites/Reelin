//! A `.ics` file imported into a calendar (mockup 71e, D-239): from the Calendars "+" menu
//! (Import a file…) or a file dropped on the Calendar. The file's events are read once
//! (repeated ones as their occurrences from a year back to two years on), shown with the
//! calendar they go into; those already here (same title, day and time) are left out. One
//! Ctrl+Z takes the whole import back.

use super::agenda::{MoveTarget, UndoStep};
use crate::app::{CleisApp, Session};
use crate::i18n::tr;
use crate::theme::*;
use crate::ui::*;
use cleis_core::EventId;
use cleis_core::ics::Instance;
use cleis_core::work::Event;
use gpui_kit::TestSupportExt;
use gpui_kit::prelude::*;
use gpui_kit::{Context, SharedString, div, px};
use std::collections::BTreeSet;
use std::path::Path;

/// How far a repeated event is read: a year back, two years on.
const BACK: i64 = 366;
const AHEAD: i64 = 731;

/// The file read, waiting in its dialog.
pub struct IcsImport {
    pub file: String,
    pub events: Vec<Instance>,
    /// Those already in the calendar (left out, greyed).
    pub here: BTreeSet<usize>,
    /// Those unticked by hand.
    pub off: BTreeSet<usize>,
    pub into: MoveTarget,
    pub into_menu: bool,
}

impl IcsImport {
    /// How many will be made.
    pub fn count(&self) -> usize {
        (0..self.events.len())
            .filter(|i| !self.here.contains(i) && !self.off.contains(i))
            .count()
    }
}

/// An event of the file is already here: same title, first day and start.
fn already(s: &Session, i: &Instance) -> bool {
    s.agenda
        .events
        .iter()
        .any(|e| e.title.trim() == i.title.trim() && e.day == i.day && e.start == i.start)
}

/// The calendar a new import goes to: the one shown alone, else My calendar, else the first
/// that takes events.
fn first_target(s: &Session, t: &Tokens) -> Option<MoveTarget> {
    let all = super::agenda::move_targets(s, t, true);
    all.first().map(|x| x.0.clone())
}

impl CleisApp {
    /// Import a file… : the system's file picker, then the dialog.
    pub fn pick_ics(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(gpui_kit::PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(tr("Import").into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await
                && let Some(p) = paths.into_iter().next()
            {
                this.update(cx, |app, cx| app.read_ics(&p, cx)).ok();
            }
        })
        .detach();
    }

    /// A `.ics` file read into the import dialog (also a file dropped on the Calendar).
    pub fn read_ics(&mut self, path: &Path, cx: &mut Context<Self>) {
        let text = match std::fs::read(path) {
            Ok(b) => String::from_utf8_lossy(&b).into_owned(),
            Err(e) => {
                self.toast(crate::trf!("Not read: {}", e), cx);
                return;
            }
        };
        let file = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        self.ics_text(&file, &text, cx);
    }

    /// The text of a `.ics` file, shown in the import dialog.
    pub fn ics_text(&mut self, file: &str, text: &str, cx: &mut Context<Self>) {
        let today = super::agenda::today();
        let to_local = crate::outlook::to_local;
        let read = cleis_core::ics::read(text, today - BACK, today + AHEAD, &to_local);
        let mut events = match read {
            Ok(v) if !v.is_empty() => v,
            _ => {
                self.toast(tr("No event found in this file"), cx);
                return;
            }
        };
        events.sort_by_key(|i| (i.day, i.start));
        let t = crate::theme::tokens(cx).clone();
        let Some(s) = self.session() else { return };
        let Some(into) = first_target(s, &t) else {
            s.toast = Some(tr("Connect or make a calendar first").into());
            cx.notify();
            return;
        };
        let here = events
            .iter()
            .enumerate()
            .filter(|(_, i)| already(s, i))
            .map(|(n, _)| n)
            .collect();
        s.agenda.import = Some(IcsImport {
            file: file.to_owned(),
            events,
            here,
            off: BTreeSet::new(),
            into,
            into_menu: false,
        });
        cx.notify();
    }

    /// The events ticked made in the calendar chosen; one Ctrl+Z takes them back.
    pub fn import_ics(&mut self, cx: &mut Context<Self>) {
        let Some(imp) = self.session().and_then(|s| s.agenda.import.take()) else {
            return;
        };
        let space = match &imp.into {
            MoveTarget::Org(k) => match self.ensure_calendar(k, cx) {
                Some(sp) => Some(sp),
                None => {
                    self.toast(tr("An admin opens the organization's calendar first"), cx);
                    return;
                }
            },
            _ => None,
        };
        let Some(s) = self.session() else { return };
        let space = space.unwrap_or_else(|| s.vault.home_space());
        let me = s.org_of(space).and_then(|o| o.me()).map(|m| m.id);
        let mut step = UndoStep::default();
        let mut made = 0usize;
        let mut failed = None;
        for (n, i) in imp.events.iter().enumerate() {
            if imp.here.contains(&n) || imp.off.contains(&n) {
                continue;
            }
            let mut notes = i.notes.clone();
            if let Some(p) = i.place.as_ref().filter(|p| !p.is_empty()) {
                notes = if notes.is_empty() {
                    p.clone()
                } else {
                    format!("{p}\n\n{notes}")
                };
            }
            let e = Event {
                id: EventId::new(),
                space,
                title: i.title.clone(),
                notes,
                day: i.day,
                end_day: i.end_day.max(i.day),
                start: i.start,
                end: i.end,
                author: me,
                private: i.private,
                outside: match &imp.into {
                    MoveTarget::Outside(k) => Some(cleis_core::outside::OutsideRef {
                        calendar: k.clone(),
                        teams: false,
                        ..Default::default()
                    }),
                    _ => None,
                },
                ..Default::default()
            };
            if let Err(x) = s.vault.put_event(&e) {
                failed = Some(x.to_string());
                continue;
            }
            step.events.push((e.id, None));
            s.agenda.events.push(e);
            made += 1;
        }
        if made > 0 {
            s.agenda.redo.clear();
            s.agenda.undo.push(step);
            s.agenda.mirror_dirty = true;
        }
        s.toast = Some(match failed {
            Some(e) => crate::trf!("Not saved: {}", e).into(),
            None => crate::i18n::plural(
                made,
                "{} event imported · Ctrl+Z to undo",
                "{} events imported · Ctrl+Z to undo",
            )
            .into(),
        });
        cx.notify();
    }
}

/// The import dialog (mockup 71e): the file, the calendar it goes into, its events.
pub fn dialog(s: &Session, t: &Tokens, cx: &mut Context<CleisApp>) -> Option<gpui_kit::Div> {
    let imp = s.agenda.import.as_ref()?;
    let targets = super::agenda::move_targets(s, t, true);
    let into_name = targets
        .iter()
        .find(|x| x.0 == imp.into)
        .map(|x| x.1.clone())
        .unwrap_or_default();
    let (first, last) = (
        imp.events.first().map_or(0, |i| i.day),
        imp.events.last().map_or(0, |i| i.end_day.max(i.day)),
    );
    let when = |i: &Instance| {
        let day = crate::format::date(i.day * 86_400);
        match i.start {
            Some(m) => format!("{day} · {:02}:{:02}", m / 60, m % 60),
            None => format!("{day} · {}", tr("All day")),
        }
    };
    let mut list = div()
        .id("ics-list")
        .flex()
        .flex_col()
        .max_h(px(260.))
        .overflow_y_scroll();
    for (n, i) in imp.events.iter().enumerate() {
        let here = imp.here.contains(&n);
        let on = !here && !imp.off.contains(&n);
        list = list.child(
            div()
                .id(SharedString::from(format!("ics-ev-{n}")))
                .h(px(32.))
                .flex_none()
                .flex()
                .items_center()
                .gap(px(10.))
                .border_b_1()
                .border_color(t.line)
                .when(here, |d| d.opacity(0.5))
                .when(!here, |d| d.cursor_pointer())
                .child(tick_box(t, on))
                .child(div().flex_1().min_w_0().truncate().child(i.title.clone()))
                .child(
                    div()
                        .text_size(TEXT_SM)
                        .text_color(t.text_muted)
                        .whitespace_nowrap()
                        .child(if here {
                            tr("already here").to_owned()
                        } else {
                            when(i)
                        }),
                )
                .when(!here, |d| {
                    d.on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(imp) = this.session().and_then(|s| s.agenda.import.as_mut())
                            && !imp.off.remove(&n)
                        {
                            imp.off.insert(n);
                        }
                        cx.notify();
                    }))
                })
                .test_support(),
        );
    }
    let menu = imp.into_menu.then(|| {
        let mut m = menu_box(t).top(px(34.)).left_0().w(px(300.));
        for (target, name, account, _) in targets.iter().cloned() {
            let on = target == imp.into;
            let key = target.key();
            m = m.child(
                super::ctx::check_item(format!("ics-into-{key}"), t, &name, on)
                    .when_some(account, |d, a| {
                        d.child(
                            div()
                                .ml_auto()
                                .text_size(TEXT_XS)
                                .text_color(t.text_faint)
                                .child(a),
                        )
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(imp) = this.session().and_then(|s| s.agenda.import.as_mut()) {
                            imp.into = target.clone();
                            imp.into_menu = false;
                        }
                        cx.notify();
                    }))
                    .test_support(),
            );
        }
        gpui_kit::deferred(drop_in(m)).with_priority(3)
    });
    let skipped = imp.here.len();
    let n = imp.count();
    let body =
        dialog_box(t)
            .id("ics-import")
            .w(px(520.))
            .child(
                div()
                    .text_size(TEXT_LG)
                    .font_weight(W_MEDIUM)
                    .child(tr("Import events")),
            )
            .child(
                div()
                    .h(px(44.))
                    .px(px(10.))
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .bg(t.bg)
                    .border_1()
                    .border_color(t.line)
                    .rounded(RADIUS_MD)
                    .child(icon("calendar", 16., t.text_muted))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .font_weight(W_MEDIUM)
                                    .truncate()
                                    .child(imp.file.clone()),
                            )
                            .child(div().text_size(TEXT_XS).text_color(t.text_muted).child(
                                format!(
                                    "{} · {} – {}",
                                    crate::i18n::plural(imp.events.len(), "{} event", "{} events"),
                                    crate::format::date(first * 86_400),
                                    crate::format::date(last * 86_400)
                                ),
                            )),
                    )
                    .child(
                        button("ics-change", t, BtnKind::Ghost, true)
                            .child(tr("Change"))
                            .on_click(cx.listener(|this, _, _, cx| this.pick_ics(cx)))
                            .test_support(),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(div().w(px(70.)).text_color(t.text_muted).child(tr("Into")))
                    .child(
                        div()
                            .flex_1()
                            .relative()
                            .child(
                                button("ics-into", t, BtnKind::Default, false)
                                    .w_full()
                                    .child(div().flex_1().truncate().child(into_name))
                                    .child(icon("chevron", 12., t.text_muted))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        if let Some(imp) =
                                            this.session().and_then(|s| s.agenda.import.as_mut())
                                        {
                                            imp.into_menu = !imp.into_menu;
                                        }
                                        cx.notify();
                                    }))
                                    .test_support(),
                            )
                            .children(menu),
                    ),
            )
            .child(list)
            .when(skipped > 0, |d| {
                d.child(div().text_size(TEXT_XS).text_color(t.text_muted).child(
                    crate::i18n::plural(
                        skipped,
                        "{} event already in Cleis, left out",
                        "{} events already in Cleis, left out",
                    ),
                ))
            })
            .child(
                div()
                    .pt(px(4.))
                    .flex()
                    .justify_end()
                    .gap(px(8.))
                    .child(
                        button("ics-cancel", t, BtnKind::Default, false)
                            .child(tr("Cancel"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some(s) = this.session() {
                                    s.agenda.import = None;
                                }
                                cx.notify();
                            }))
                            .test_support(),
                    )
                    .child(
                        button("ics-go", t, BtnKind::Primary, false)
                            .when(n == 0, |d| d.opacity(0.45))
                            .child(crate::i18n::plural(
                                n,
                                "Import {} event",
                                "Import {} events",
                            ))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if n > 0 {
                                    this.import_ics(cx)
                                }
                            }))
                            .test_support(),
                    ),
            );
    Some(scrim(t).child(body.test_support()))
}

/// A file dropped on the Calendar: the first `.ics` of them, imported.
pub fn dropped(
    app: &mut CleisApp,
    paths: &[std::path::PathBuf],
    cx: &mut Context<CleisApp>,
) -> bool {
    let Some(p) = paths
        .iter()
        .find(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("ics")))
    else {
        return false;
    };
    let p = p.clone();
    app.read_ics(&p, cx);
    true
}
