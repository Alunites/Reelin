//! Le coût d'un intermittent : on tape son cachet, Reelin ajoute les charges de l'employeur par un
//! coefficient réglable. C'est un achat du dossier, au coût pour l'entreprise et sans TVA. Reelin
//! ne fait pas de paie : le coefficient est une estimation, il se corrige cachet par cachet.

use crate::facturation::{Purchase, Settings};
use serde::{Deserialize, Serialize};

/// La catégorie de ces achats.
pub const CATEGORIE: &str = "Intermittent";
/// Tant que rien n'est réglé : 1,7 (millièmes).
pub const COEF: u32 = 1700;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Metier {
    #[default]
    Technicien,
    Artiste,
}

impl Metier {
    pub const TOUS: [Metier; 2] = [Metier::Technicien, Metier::Artiste];
    pub fn nom(self) -> &'static str {
        match self {
            Metier::Technicien => "Technicien",
            Metier::Artiste => "Artiste",
        }
    }
    /// Le coefficient réglé pour ce métier.
    pub fn coef(self, s: &Settings) -> u32 {
        let c = match self {
            Metier::Technicien => s.coef_technicien,
            Metier::Artiste => s.coef_artiste,
        };
        if c == 0 { COEF } else { c }
    }
}

/// Ce qu'un cachet ajoute à un achat. Le coefficient y est gardé : le changer dans les réglages ne
/// touche pas les cachets déjà saisis.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Cachet {
    pub metier: Metier,
    /// Le cachet d'une journée, en centimes.
    pub brut: i64,
    /// Nombre de journées, en millièmes.
    pub jours: i64,
    /// Millièmes : 1 700 pour 1,7.
    pub coef: u32,
}

impl Cachet {
    /// Ce que l'entreprise paie, au centime le plus proche.
    pub fn cout(&self) -> i64 {
        let n = i128::from(self.brut) * i128::from(self.jours) * i128::from(self.coef);
        i64::try_from((n + 500_000).div_euclid(1_000_000)).unwrap_or(0)
    }
}

/// Reporte le coût sur l'achat.
pub fn reporter(p: &mut Purchase) {
    if let Some(c) = &p.cachet {
        p.excl = c.cout();
        p.vat = 0;
        p.category = CATEGORIE.into();
    }
}

/// « 1,7 » ou « 1.725 » en millièmes ; `None` : illisible, ou hors de 1 à 5.
pub fn lire_coef(v: &str) -> Option<u32> {
    let n: f64 = v.trim().replace(',', ".").parse().ok()?;
    (1.0..=5.0).contains(&n).then(|| (n * 1000.).round() as u32)
}

/// 1 700 → « 1,7 ».
pub fn coef_texte(c: u32) -> String {
    format!("{},{:03}", c / 1000, c % 1000)
        .trim_end_matches('0')
        .trim_end_matches(',')
        .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cachet_vers_cout() {
        let mut c = Cachet {
            brut: 30_000,
            jours: 1000,
            coef: COEF,
            ..Default::default()
        };
        assert_eq!(c.cout(), 51_000);
        c.jours = 2500;
        assert_eq!(c.cout(), 127_500);
        let mut p = Purchase {
            vat: 5,
            cachet: Some(c),
            ..Default::default()
        };
        reporter(&mut p);
        assert_eq!(
            (p.excl, p.vat, p.category.as_str()),
            (127_500, 0, CATEGORIE)
        );
    }

    #[test]
    fn coefficients() {
        let s = Settings {
            coef_artiste: 1650,
            ..Default::default()
        };
        assert_eq!(Metier::Technicien.coef(&s), 1700);
        assert_eq!(Metier::Artiste.coef(&s), 1650);
        assert_eq!(lire_coef("1,65"), Some(1650));
        assert_eq!(lire_coef("17"), None);
        assert_eq!(lire_coef("x"), None);
        assert_eq!(coef_texte(1700), "1,7");
        assert_eq!(coef_texte(2000), "2");
        assert_eq!(coef_texte(1725), "1,725");
    }
}
