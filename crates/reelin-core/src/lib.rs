//! Reelin : le modèle (marques, sociétés, personnes, pistes, dossiers, devis) et les règles
//! métier, sans interface ni stockage. Chaque type est rangé, scellé, sous une sorte `r.…` dans
//! un espace de l'organisation (D-08, D-31).

pub mod anciens;
pub mod anciens_exemple;
pub mod annulation;
pub mod archive;
pub mod base;
pub mod catalogue;
pub mod catalogue_echange;
pub mod commandes;
pub mod courriel;
pub mod couts;
pub mod demo;
pub mod deplacement;
pub mod devises;
pub mod droits;
pub mod electronique;
pub mod export;
pub mod facturation;
pub mod facturer;
pub mod fiche_projet;
pub mod frais;
pub mod fusions;
pub mod historique;
pub mod ia;
pub mod ids;
pub mod importation;
pub mod intermittents;
pub mod journal;
pub mod jours;
pub mod marges;
pub mod mcp;
pub mod model;
pub mod modeles;
pub mod money;
pub mod numerotation;
pub mod parcours;
pub mod pilotage;
pub mod plateformes;
pub mod prospection;
pub mod relance;
pub mod relations;
pub mod rgpd;
pub mod rules;
pub mod simulation;
pub mod temps;
pub mod texte;
pub mod tresorerie;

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
    #[error("{0} est exclue de la prospection.")]
    SocieteExclue(String),
    #[error("Un numéro de dossier ne peut pas descendre sous {0}.")]
    NumeroTropBas(u32),
    #[error("Le numéro {0} est déjà donné.")]
    NumeroPris(u32),
    #[error("Élément introuvable.")]
    Introuvable,
    #[error("{0}")]
    Champ(String),
}
