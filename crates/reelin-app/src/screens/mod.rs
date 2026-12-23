pub mod connexion;
pub mod dialogues;
pub mod exports;
pub mod fiche_piste;
pub mod habillage;
pub mod importer;
pub mod journee;
pub mod objectifs;
pub mod pilotage;
pub mod prospection;
pub mod reglages;
pub mod reglages_ia;
pub mod trouver;

use crate::app::ReelinApp;
use gpui_kit::prelude::*;
use gpui_kit::{Div, div, px};
use reelin_socle::theme::*;

/// Onglets prévus, pas encore construits (Achats, Pilotage).
pub fn a_venir(app: &ReelinApp, t: &Tokens) -> Div {
    div()
        .flex_1()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(8.))
        .child(crate::kit::heading(t, app.onglet.libelle()))
        .child(crate::kit::faint(t, "Prochaine version"))
}
