//! Identifiants des fiches (décision D-57) : des UUID, écrits en JSON comme une simple chaîne.
//! Même forme que les identifiants de Seamline (`seamline_proto::ids`), pour que les fiches
//! `b…` déjà enregistrées se relisent ; le moteur n'en dépend pas pour autant. Le passage d'un type
//! à l'autre se fait dans l'adaptateur de l'app, par le champ public (`PageId(p.0)`).

use serde::{Deserialize, Serialize};
use uuid::Uuid;

macro_rules! id_type {
    ($(#[$doc:meta])* $name:ident) => {
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
        #[serde(transparent)]
        pub struct $name(pub Uuid);

        impl $name {
            /// Identifiant neuf, ordonné dans le temps (UUIDv7).
            pub fn new() -> Self {
                Self(Uuid::now_v7())
            }
        }

        /// Comme Seamline : un identifiant neuf (comportement repris tel quel).
        impl Default for $name {
            fn default() -> Self {
                Self::new()
            }
        }

        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                self.0.fmt(f)
            }
        }
    };
}

id_type!(
    /// Un contact (personne ou société) de l'organisation.
    ContactId
);
id_type!(
    /// Un espace de l'organisation, où une fiche est rangée.
    SpaceId
);
id_type!(
    /// Un membre de l'organisation.
    MemberId
);
id_type!(
    /// Un événement du calendrier (temps passé lu dans Cleis).
    EventId
);
id_type!(
    /// Une tâche (temps passé lu dans Cleis).
    TaskId
);
id_type!(
    /// La page d'un dossier (aujourd'hui une ligne de la table de projets).
    PageId
);

/// Un instant en secondes depuis 1970 (horodatage des fiches `b…`).
pub type Timestamp = i64;
