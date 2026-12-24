//! Une case de date (L-22) : tapée (`JJ/MM` ou `JJ/MM/AAAA`), ou choisie dans le calendrier de la
//! facturation.

use crate::app::{ReelinApp, date_fr, lire_date};
use chrono::{Datelike, NaiveDate};
use gpui_kit::TestSupportExt;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::prelude::*;
use gpui_kit::{Context, Div, Entity, SharedString, Window, div, px};
use reelin_core::rules;
use reelin_socle::screens::calendar;
use reelin_socle::theme::*;
use reelin_socle::ui;

/// Le calendrier ouvert : la case qu'il remplit, l'année et le mois montrés.
pub struct Calendrier {
    case: Entity<InputState>,
    mois: (i32, u32),
}

/// La date d'une case. Sans année, elle est à venir : « 15/01 » tapé en décembre est l'an
/// prochain.
pub fn lire(texte: &str, aujourdhui: &str) -> Option<String> {
    let annee = aujourdhui.get(..4)?.parse().ok()?;
    let d = lire_date(texte, annee)?;
    let sans_annee = !texte.contains('-') && texte.matches(['/', '.']).count() == 1;
    // Une date toute proche dans le passé reste celle de cette année.
    let loin = rules::jours(aujourdhui)? - rules::jours(&d)? > 90;
    if sans_annee && loin {
        return lire_date(texte, annee + 1);
    }
    Some(d)
}

pub fn case(
    app: &ReelinApp,
    id: &'static str,
    case: &Entity<InputState>,
    t: &Tokens,
    cx: &mut Context<ReelinApp>,
) -> Div {
    let ouvert = app.calendrier.as_ref().filter(|c| c.case == *case);
    let choisi = lire(&case.read(cx).value(), &app.aujourdhui);
    let cible = case.clone();
    let bouton = div()
        .id(SharedString::from(format!("cal-{id}")))
        .size(px(20.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(RADIUS_SM)
        .cursor_pointer()
        .hover(|d| d.bg(t.surface_hover))
        .child(ui::icon("calendar", 14., t.text_muted))
        .tooltip(ui::tip("Choisir une date"))
        .on_click(cx.listener(move |this, _, _, cx| {
            cx.stop_propagation();
            this.ouvrir_calendrier(&cible, cx);
        }))
        .test_support();
    div()
        .relative()
        .w(px(150.))
        .child(Input::new(case).suffix(bouton))
        .when_some(ouvert, |d, c| {
            let grille = calendar::mois(
                c.mois,
                |j| choisi.as_deref() == Some(j.format("%Y-%m-%d").to_string().as_str()),
                t,
                |this: &mut ReelinApp, pas, cx| {
                    if let Some(c) = &mut this.calendrier {
                        c.mois = calendar::decaler(c.mois, pas);
                    }
                    cx.notify();
                },
                ReelinApp::prendre_date,
                cx,
            );
            let boite = ui::menu_box(t)
                .relative()
                .id("calendrier")
                .w(px(calendar::WIDTH))
                .p(px(8.))
                .child(grille)
                .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                    this.calendrier = None;
                    this.menu_ferme = Some(std::time::Instant::now());
                    cx.notify();
                }));
            d.child(calendar::popup(boite, CONTROL_MD))
        })
}

impl ReelinApp {
    fn ouvrir_calendrier(&mut self, case: &Entity<InputState>, cx: &mut Context<Self>) {
        // Le clic qui le ferme ne le rouvre pas.
        let vient_de_fermer = self
            .menu_ferme
            .take()
            .is_some_and(|i| i.elapsed().as_millis() < 300);
        if vient_de_fermer || self.calendrier.is_some() {
            self.calendrier = None;
        } else {
            let jour = lire(&case.read(cx).value(), &self.aujourdhui)
                .and_then(|d| NaiveDate::parse_from_str(&d, "%Y-%m-%d").ok())
                .unwrap_or_else(|| chrono::Local::now().date_naive());
            self.calendrier = Some(Calendrier {
                case: case.clone(),
                mois: (jour.year(), jour.month()),
            });
        }
        cx.notify();
    }

    fn prendre_date(&mut self, jour: NaiveDate, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(c) = self.calendrier.take() {
            let texte = date_fr(&jour.format("%Y-%m-%d").to_string());
            c.case.update(cx, |s, cx| s.set_value(texte, window, cx));
            // La fiche ouverte enregistre en quittant ses cases.
            self.garder_message(cx);
        }
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::lire;

    #[test]
    fn sans_annee_a_venir() {
        let l = |s| lire(s, "2026-12-24");
        assert_eq!(l("15/01").as_deref(), Some("2027-01-15"));
        assert_eq!(l("20/12").as_deref(), Some("2026-12-20"));
        assert_eq!(l("15/01/2026").as_deref(), Some("2026-01-15"));
        assert_eq!(l("n'importe quoi"), None);
    }
}
