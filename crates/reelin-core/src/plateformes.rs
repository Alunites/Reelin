//! Les plateformes agréées de facturation électronique que Reelin connaît : leur nom, comment y
//! déposer une facture à la main, et ce qu'une liaison automatique leur demandera.
//!
//! En ajouter une, c'est ajouter une [`Plateforme`] à [`CATALOGUE`] : la liste des réglages, les
//! champs et la marche à suivre des factures en découlent. Aucune liaison n'est encore écrite.

use crate::facturation::Settings;

/// L'identifiant du choix « Autre plateforme », nommée à la main.
pub const AUTRE: &str = "autre";

pub struct Plateforme {
    /// Gardé dans les réglages : ne change jamais.
    pub id: &'static str,
    pub nom: &'static str,
    /// Que faire du Factur-X enregistré.
    pub depot: &'static str,
    /// Ce que la liaison automatique demandera.
    pub acces: &'static [&'static str],
    /// D'où viennent ces accès.
    pub ou: &'static str,
}

pub const CATALOGUE: &[Plateforme] = &[
    Plateforme {
        id: "sage",
        nom: "Sage",
        depot: "Déposez-le dans Sage",
        acces: &["Accès développeur"],
        ou: "À demander à Sage : son mode d'accès n'est pas encore confirmé",
    },
    Plateforme {
        id: "b2brouter",
        nom: "B2Brouter",
        depot: "Importez-le dans votre compte B2Brouter",
        acces: &["Numéro de compte", "Clé d'accès"],
        ou: "Dans votre compte B2Brouter ; une clé d'essai existe",
    },
];

/// La plateforme choisie, si elle est au catalogue.
pub fn choisie(s: &Settings) -> Option<&'static Plateforme> {
    CATALOGUE.iter().find(|p| p.id == s.plateforme)
}

/// Le nom à montrer ; `None` : aucune, ou « Autre » sans nom.
pub fn nom(s: &Settings) -> Option<&str> {
    let autre = (s.plateforme == AUTRE).then(|| s.plateforme_nom.trim());
    choisie(s)
        .map(|p| p.nom)
        .or(autre.filter(|n| !n.is_empty()))
}

/// La marche à suivre pour une facture, étape par étape ; vide : aucune plateforme choisie.
pub fn marche(s: &Settings) -> Vec<String> {
    let depot = match (choisie(s), nom(s)) {
        (Some(p), _) => p.depot.to_owned(),
        (None, Some(n)) => format!("Déposez-le sur {n}"),
        (None, None) if s.plateforme == AUTRE => "Déposez-le sur votre plateforme".to_owned(),
        _ => return vec![],
    };
    vec![
        "Enregistrez le Factur-X de la facture".to_owned(),
        depot,
        "Notez sur la facture le statut indiqué".to_owned(),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chaque_choix_a_son_nom_et_sa_marche() {
        let avec = |id: &str, nom: &str| Settings {
            plateforme: id.into(),
            plateforme_nom: nom.into(),
            ..Default::default()
        };
        assert_eq!((nom(&avec("", "")), marche(&avec("", "")).len()), (None, 0));
        for p in CATALOGUE {
            let s = avec(p.id, "ignoré");
            assert_eq!(nom(&s), Some(p.nom));
            assert_eq!(marche(&s)[1], p.depot);
            assert!(p.id != AUTRE && !p.acces.is_empty());
            assert_eq!(CATALOGUE.iter().filter(|x| x.id == p.id).count(), 1);
        }
        let s = avec(AUTRE, " Exemple ");
        assert_eq!(nom(&s), Some("Exemple"));
        assert_eq!(marche(&s)[1], "Déposez-le sur Exemple");
        assert_eq!(
            (nom(&avec(AUTRE, "")), marche(&avec(AUTRE, "")).len()),
            (None, 3)
        );
        // Une plateforme retirée du catalogue ne casse rien.
        assert_eq!(nom(&avec("disparue", "")), None);
    }

    /// Les anciens réglages se lisent, et une fiche sans plateforme n'en parle pas.
    #[test]
    fn les_anciens_reglages_se_lisent() {
        let s: Settings = serde_json::from_str("{}").unwrap();
        assert!(s.plateforme.is_empty());
        assert!(!serde_json::to_string(&s).unwrap().contains("plateforme"));
    }
}
