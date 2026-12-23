//! Dates (mockup 35g): typed in their box, or picked in a calendar opened from it, with one month
//! or one year from today and Clear.

use crate::app::{Phase, Session, SocleApp};
use crate::i18n::tr;
use crate::theme::*;
use crate::ui::*;
use chrono::{Datelike, Months, NaiveDate};
use cleis_core::ColumnId;
use gpui_kit::TestSupportExt;
use gpui_kit::prelude::*;
use gpui_kit::{Context, Div, SharedString, Window, div, px};

/// The box a calendar fills.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CalTarget {
    /// A contact's birthday (mockup 48f): a day may be kept without its year.
    Birthday,
    /// A date column of the contacts.
    ContactCustom(ColumnId),
    /// Une case de la facturation, par sa clé.
    Facturation(String),
}

/// The calendar open below a date box, on the month shown.
pub struct Calendar {
    pub target: CalTarget,
    pub year: i32,
    pub month: u32,
}

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];
const DAYS: [&str; 7] = ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"];

pub const WIDTH: f32 = 256.;
/// A day: seven fit inside the padding and the border.
const CELL: f32 = 34.;

fn today() -> NaiveDate {
    chrono::Local::now().date_naive()
}

/// The date written in a box, whatever its form (ISO, "3 Dec 2026"…).
fn read(text: &str) -> Option<NaiveDate> {
    let iso = cleis_core::import_csv::parse_date(text)?;
    NaiveDate::parse_from_str(&iso, "%Y-%m-%d").ok()
}

/// The text of the box a calendar fills.
fn text_of(s: &Session, target: &CalTarget, cx: &gpui_kit::App) -> String {
    if let CalTarget::Facturation(k) = target {
        return s.billing.ui.text(k, cx);
    }
    contact_input(s, target)
        .map(|i| i.read(cx).value().to_string())
        .unwrap_or_default()
}

/// The box of a contact date.
fn contact_input(
    s: &Session,
    target: &CalTarget,
) -> Option<gpui_kit::Entity<gpui_kit::component::input::InputState>> {
    let ed = s.contacts_ui.editor.as_ref()?;
    match target {
        CalTarget::Birthday => ed
            .inputs
            .get(&cleis_core::contact_edit::Field::Birthday)
            .cloned(),
        CalTarget::ContactCustom(id) => ed
            .custom
            .iter()
            .find(|(c, _)| &c.id == id)
            .map(|(_, i)| i.clone()),
        CalTarget::Facturation(_) => None,
    }
}

/// A birthday as typed, possibly without its year.
fn read_birthday(text: &str) -> Option<cleis_core::contact::PartialDate> {
    cleis_core::contact::PartialDate::read(text)
}

/// The small calendar button inside a date box.
pub fn open_button(
    id: impl Into<SharedString>,
    target: CalTarget,
    t: &Tokens,
    cx: &mut Context<SocleApp>,
) -> gpui_kit::AnyElement {
    let id: SharedString = id.into();
    div()
        .id(id)
        .size(px(20.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(RADIUS_SM)
        .cursor_pointer()
        .hover(|d| d.bg(t.surface_hover))
        .child(icon("calendar", 14., t.text_muted))
        .tooltip(tip(tr("Pick a date")))
        .on_click(cx.listener(move |this, _, _, cx| {
            cx.stop_propagation();
            this.toggle_calendar(target.clone(), cx);
        }))
        .test_support()
        .into_any_element()
}

/// Un mois : ses flèches, ses jours. Commun à la facturation, aux contacts et à la prospection
/// (24/12/2026) ; `marque` dit quels jours sont choisis.
pub fn mois<V: 'static>(
    (annee, numero): (i32, u32),
    marque: impl Fn(NaiveDate) -> bool,
    t: &Tokens,
    avancer: fn(&mut V, i32, &mut Context<V>),
    prendre: fn(&mut V, NaiveDate, &mut Window, &mut Context<V>),
    cx: &mut Context<V>,
) -> Div {
    let now = today();
    let first = NaiveDate::from_ymd_opt(annee, numero, 1).unwrap_or(now);
    let days = ((first + Months::new(1)) - first).num_days() as u32;
    let nav = |id: &'static str, label: &'static str, rot: f32, step: i32, cx: &mut Context<V>| {
        div()
            .id(id)
            .size(px(24.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(RADIUS_SM)
            .cursor_pointer()
            .hover(|d| d.bg(t.surface_hover))
            .child(
                gpui_kit::svg()
                    .path("icons/chevron.svg")
                    .size(px(14.))
                    .text_color(t.text_muted)
                    .with_transformation(gpui_kit::Transformation::rotate(gpui_kit::radians(rot))),
            )
            .tooltip(tip(tr(label)))
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                avancer(this, step, cx)
            }))
            .test_support()
    };
    let mut grid = div().flex().flex_wrap().w(px(CELL * 7.));
    for d in DAYS {
        grid = grid.child(
            div()
                .w(px(CELL))
                .h(px(24.))
                .flex()
                .items_center()
                .justify_center()
                .text_size(TEXT_XS)
                .text_color(t.text_faint)
                .child(tr(d)),
        );
    }
    for _ in 0..first.weekday().num_days_from_monday() {
        grid = grid.child(div().w(px(CELL)).h(px(30.)));
    }
    for n in 1..=days {
        let date = first.with_day(n).unwrap_or(first);
        let on = marque(date);
        let is_today = date == now;
        grid = grid.child(
            div()
                .w(px(CELL))
                .h(px(30.))
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .id(SharedString::from(format!(
                            "cal-{}",
                            date.format("%Y-%m-%d")
                        )))
                        .size(px(28.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .cursor_pointer()
                        .text_size(TEXT_SM)
                        .when(on, |d| d.bg(t.primary).text_color(t.primary_ink))
                        .when(!on, |d| d.hover(|d| d.bg(t.surface_hover)))
                        .when(is_today && !on, |d| {
                            d.border_1()
                                .border_color(t.line_strong)
                                .text_color(t.accent_text)
                        })
                        .child(n.to_string())
                        .on_click(cx.listener(move |this, _, window, cx| {
                            cx.stop_propagation();
                            prendre(this, date, window, cx)
                        }))
                        .test_support(),
                ),
        );
    }
    div()
        .flex()
        .flex_col()
        .gap(px(4.))
        .child(
            div()
                .flex()
                .items_center()
                .child(nav(
                    "cal-prev",
                    "Previous month",
                    std::f32::consts::FRAC_PI_2,
                    -1,
                    cx,
                ))
                .child(
                    div()
                        .flex_1()
                        .text_center()
                        .font_weight(W_MEDIUM)
                        .child(format!(
                            "{} {annee}",
                            tr(MONTHS[numero.clamp(1, 12) as usize - 1])
                        )),
                )
                .child(nav(
                    "cal-next",
                    "Next month",
                    -std::f32::consts::FRAC_PI_2,
                    1,
                    cx,
                )),
        )
        .child(grid)
}

/// Le mois `pas` mois plus loin.
pub fn decaler((annee, mois): (i32, u32), pas: i32) -> (i32, u32) {
    let m = annee * 12 + mois as i32 - 1 + pas;
    (m.div_euclid(12), m.rem_euclid(12) as u32 + 1)
}

/// The calendar (put in `deferred` under its box).
pub fn render(
    s: &Session,
    cal: &Calendar,
    t: &Tokens,
    cx: &mut Context<SocleApp>,
) -> gpui_kit::Stateful<Div> {
    let text = text_of(s, &cal.target, cx);
    let birthday = cal.target == CalTarget::Birthday;
    let facture = matches!(cal.target, CalTarget::Facturation(_));
    let born = birthday.then(|| read_birthday(&text)).flatten();
    let chosen = read(&text);
    let now = today();
    let month = mois(
        (cal.year, cal.month),
        // A birthday without its year is marked in every year shown.
        |date| match born {
            Some(b) => {
                date.month() == u32::from(b.month)
                    && date.day() == u32::from(b.day)
                    && b.year.is_none_or(|y| y == date.year())
            }
            None => chosen == Some(date),
        },
        t,
        SocleApp::calendar_step,
        |this, date, window, cx| this.pick_date(Some(date), window, cx),
        cx,
    );
    let foot = |id: &'static str,
                label: &'static str,
                hint: &'static str,
                date: Option<NaiveDate>,
                cx: &mut Context<SocleApp>| {
        button(id, t, BtnKind::Ghost, true)
            .child(tr(label))
            .when(!hint.is_empty(), |d| d.tooltip(tip(tr(hint))))
            .on_click(cx.listener(move |this, _, window, cx| {
                cx.stop_propagation();
                this.pick_date(date, window, cx)
            }))
            .test_support()
    };
    menu_box(t)
        .id("calendar")
        .w(px(WIDTH))
        .p(px(8.))
        .gap(px(4.))
        .child(month)
        .child(
            div()
                .pt(px(4.))
                .border_t_1()
                .border_color(t.line)
                .flex()
                .items_center()
                .gap(px(4.))
                // 07/12/2026: no +1 month / +1 year in the Event / Task form.
                .when(!birthday && !facture, |d| {
                    d.child(foot(
                        "cal-month",
                        "+1 month",
                        "One month from today",
                        Some(now + Months::new(1)),
                        cx,
                    ))
                    .child(foot(
                        "cal-year",
                        "+1 year",
                        "One year from today",
                        Some(now + Months::new(12)),
                        cx,
                    ))
                })
                // Mockup 48f: keep the day and the month only.
                .when(born.is_some_and(|b| b.year.is_some()), |d| {
                    d.child(
                        button("cal-no-year", t, BtnKind::Ghost, true)
                            .child(tr("No year"))
                            .tooltip(tip(tr("Keep the day and the month only")))
                            .on_click(cx.listener(|this, _, window, cx| {
                                cx.stop_propagation();
                                this.birthday_without_year(window, cx)
                            }))
                            .test_support(),
                    )
                })
                .when(facture, |d| {
                    d.child(foot("cal-today", "Today", "", Some(now), cx))
                })
                .child(div().flex_1())
                .when(!facture, |d| {
                    d.child(foot("cal-clear", "Clear", "", None, cx))
                }),
        )
        .on_mouse_down(gpui_kit::MouseButton::Left, |_, _, cx| {
            cx.stop_propagation()
        })
}

/// Below its box, right edges aligned; above it when the window has no room below.
pub fn popup<E: gpui_kit::Styled + IntoElement + 'static>(
    cal: E,
    box_h: gpui_kit::Pixels,
) -> impl IntoElement {
    crate::ui::popup_below(crate::ui::drop_in(cal), box_h)
}

impl SocleApp {
    /// Opens the calendar of a date box on the month of its date (or this month), or closes it.
    pub fn toggle_calendar(&mut self, target: CalTarget, cx: &mut Context<Self>) {
        let Phase::Main(s) = &mut self.phase else {
            return;
        };
        if s.calendar.as_ref().is_some_and(|c| c.target == target) {
            s.calendar = None;
        } else {
            let text = text_of(s, &target, cx);
            let born = (target == CalTarget::Birthday)
                .then(|| read_birthday(&text))
                .flatten()
                .and_then(|b| {
                    NaiveDate::from_ymd_opt(
                        b.year.unwrap_or_else(|| today().year()),
                        u32::from(b.month),
                        u32::from(b.day),
                    )
                });
            let at = born.or_else(|| read(&text)).unwrap_or_else(today);
            s.calendar = Some(Calendar {
                target,
                year: at.year(),
                month: at.month(),
            });
        }
        cx.notify();
    }

    fn calendar_step(&mut self, step: i32, cx: &mut Context<Self>) {
        let Some(c) = self.session().and_then(|s| s.calendar.as_mut()) else {
            return;
        };
        (c.year, c.month) = decaler((c.year, c.month), step);
        cx.notify();
    }

    /// Writes the date picked (or nothing: Clear) in the box, saves it, closes the calendar.
    fn pick_date(&mut self, date: Option<NaiveDate>, window: &mut Window, cx: &mut Context<Self>) {
        let text = date
            .map(|d| d.format("%Y-%m-%d").to_string())
            .unwrap_or_default();
        self.write_date(text, window, cx);
    }

    /// The birthday shown keeps its day and month, not its year (mockup 48f).
    fn birthday_without_year(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let Some(cal) = s.calendar.as_ref() else {
            return;
        };
        let Some(b) = read_birthday(&text_of(s, &cal.target, cx)) else {
            return;
        };
        let text = cleis_core::contact::PartialDate { year: None, ..b }.display();
        self.write_date(text, window, cx);
    }

    /// Writes `text` in the box of the open calendar, saves it, closes the calendar.
    fn write_date(&mut self, text: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let Some(cal) = s.calendar.take() else { return };
        if let CalTarget::Facturation(k) = &cal.target {
            let fr = read(&text)
                .map(|d| d.format("%d/%m/%Y").to_string())
                .unwrap_or_default();
            if let Some(b) = s.billing.ui.boxes.map.get(k) {
                let i = b.input.clone();
                i.update(cx, |st, cx| st.set_value(fr.clone(), window, cx));
                self.bill_commit(k, fr, window, cx);
            }
            cx.notify();
            return;
        }
        if let Some(i) = contact_input(s, &cal.target) {
            i.update(cx, |st, cx| st.set_value(text, window, cx));
            match cal.target {
                CalTarget::Birthday => {
                    self.commit_contact_field(cleis_core::contact_edit::Field::Birthday, cx)
                }
                CalTarget::ContactCustom(id) => self.commit_contact_custom(&id, cx),
                CalTarget::Facturation(_) => {}
            }
            cx.notify();
            return;
        }
        cx.notify();
    }
}
