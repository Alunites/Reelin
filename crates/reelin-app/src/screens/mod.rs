pub mod ajouter;
pub mod connexion;
pub mod connexions;
pub mod courriel;
pub mod dialogues;
pub mod exports;
pub mod fiche_piste;
pub mod habillage;
pub mod importer;
pub mod journee;
pub mod objectifs;
pub mod palette;
pub mod pilotage;
pub mod profils;
pub mod prospection;
pub mod raconter;
pub mod reglages;
pub mod reglages_ia;
pub mod relations;
pub mod sauvegarde;
pub mod semaine;
pub mod suites;
pub mod tresorerie;
pub mod trouver;

use crate::app::ReelinApp;
use gpui_kit::prelude::*;
use gpui_kit::{Div, div, px};
use reelin_socle::theme::*;

/// À la place d'un écran quand le coffre de ce poste n'a pas pu s'ouvrir (l'erreur est dite en bas).
pub fn sans_coffre(app: &ReelinApp, t: &Tokens) -> Div {
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(8.))
        .child(crate::kit::heading(t, app.onglet.libelle()))
        .child(crate::kit::faint(
            t,
            "Les fiches de ce poste n'ont pas pu être ouvertes",
        ))
}
