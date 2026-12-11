//! Reelin : le modèle (marques, sociétés, personnes, pistes, dossiers, devis) et les règles
//! métier, sans interface ni stockage. Chaque type est rangé, scellé, sous une sorte `r.…` dans
//! un espace de l'organisation (D-08, D-31).

pub mod base;
pub mod demo;
pub mod model;
pub mod money;
pub mod rules;

pub use base::Base;
pub use model::*;

/// Un identifiant neuf, ordonné dans le temps.
pub fn new_id() -> String {
    uuid::Uuid::now_v7().to_string()
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum Refus {
    #[error("Cette personne est déjà suivie pour la marque {0}.")]
    AutreMarque(String),
    #[error("Cette personne a demandé à ne plus être contactée.")]
    NePlusContacter,
    #[error("Un numéro de dossier ne peut pas descendre sous {0}.")]
    NumeroTropBas(u32),
    #[error("Le numéro {0} est déjà donné.")]
    NumeroPris(u32),
    #[error("Un devis signé ou envoyé ne se modifie plus : faites-en une nouvelle version.")]
    DevisFige,
    #[error("Élément introuvable.")]
    Introuvable,
    #[error("{0}")]
    Champ(String),
}
