//! Reelin : coût des personnes par statut (décision privée D-50, maquette du 14/12/2026).
//!
//! Les personnes restent celles de la facturation de Cleis (`Costs.people`, sorte `bcosts`,
//! dans l'espace des administrateurs) : leur coût par jour sert aux marges, et leurs activités
//! sont les métiers qu'elles font. Reelin ajoute, dans le même espace, le statut, la base
//! (cachet, salaire ou facture) et les coefficients employeur ; le coût par jour en est tiré.

use crate::app::Session;
use crate::billing as b;
use crate::billing::VersCleis;
use cleis_core::SpaceId;
use reelin_core::facturation::{CostKind, Costs};
use serde::{Deserialize, Serialize};

/// Le statut d'une personne, qui donne la base saisie et son coefficient.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Statut {
    IntermittentTechnicien,
    IntermittentArtiste,
    #[default]
    Salarie,
    Independant,
}

impl Statut {
    pub const TOUS: [Statut; 4] = [
        Statut::IntermittentTechnicien,
        Statut::IntermittentArtiste,
        Statut::Salarie,
        Statut::Independant,
    ];
    pub fn libelle(self) -> &'static str {
        match self {
            Statut::IntermittentTechnicien => "Intermittent technicien",
            Statut::IntermittentArtiste => "Intermittent artiste",
            Statut::Salarie => "Salarié",
            Statut::Independant => "Indépendant",
        }
    }
    pub fn detail(self) -> &'static str {
        match self {
            Statut::IntermittentTechnicien => "annexe 8",
            Statut::IntermittentArtiste => "annexe 10",
            Statut::Salarie => "cadre ou non",
            Statut::Independant => "facture HT",
        }
    }
    /// Ce que dit la base saisie.
    pub fn base(self) -> &'static str {
        match self {
            Statut::IntermittentTechnicien => "brut / jour",
            Statut::IntermittentArtiste => "brut / cachet",
            Statut::Salarie => "brut / an",
            Statut::Independant => "HT / jour",
        }
    }
    /// Coefficient proposé (en centièmes), à valider : environ 1,7 pour un technicien
    /// (charges patronales de 55 à 70 % du brut), taux réduits pour un artiste.
    pub fn coef_defaut(self) -> i64 {
        match self {
            Statut::IntermittentTechnicien => 170,
            Statut::IntermittentArtiste => 155,
            Statut::Salarie => 145,
            Statut::Independant => 100,
        }
    }
    pub fn rang(self) -> usize {
        Statut::TOUS.iter().position(|x| *x == self).unwrap_or(0)
    }
}

/// La base d'une personne (`personne` : l'identifiant de sa fiche de coût dans Cleis).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Base {
    pub personne: String,
    pub statut: Statut,
    /// En centimes : brut par jour ou par cachet, brut annuel, ou facture HT par jour.
    pub montant: Option<i64>,
}

/// Un coefficient employeur saisi, avec sa date.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Coefficient {
    pub statut: Statut,
    /// En centièmes (170 = ×1,70).
    pub centiemes: i64,
    /// Jour de la saisie.
    pub jour: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CoutsPersonnes {
    /// L'espace des administrateurs (comme `Costs`).
    pub space: SpaceId,
    pub bases: Vec<Base>,
    pub coefficients: Vec<Coefficient>,
    /// Jours travaillés par an, pour le coût par jour d'un salarié (210 si vide).
    pub jours_par_an: i64,
    pub updated: i64,
}

impl CoutsPersonnes {
    pub fn base(&self, personne: &str) -> Option<&Base> {
        self.bases.iter().find(|b| b.personne == personne)
    }
    pub fn base_mut(&mut self, personne: &str) -> &mut Base {
        if let Some(i) = self.bases.iter().position(|b| b.personne == personne) {
            return &mut self.bases[i];
        }
        self.bases.push(Base {
            personne: personne.to_owned(),
            ..Default::default()
        });
        self.bases.last_mut().expect("ajoutée")
    }
    pub fn jours(&self) -> i64 {
        if self.jours_par_an > 0 {
            self.jours_par_an
        } else {
            210
        }
    }
    /// Le coefficient d'un statut, en centièmes.
    pub fn coef(&self, st: Statut) -> i64 {
        self.coefficients
            .iter()
            .find(|c| c.statut == st)
            .map(|c| c.centiemes)
            .unwrap_or_else(|| st.coef_defaut())
    }
    /// La date de la dernière saisie d'un coefficient.
    pub fn date(&self) -> Option<i64> {
        self.coefficients.iter().map(|c| c.jour).max()
    }
    /// Le coût par jour d'une base, en centimes.
    pub fn cout_jour(&self, b: &Base) -> Option<i64> {
        let m = b.montant?;
        let c = self.coef(b.statut);
        Some(match b.statut {
            Statut::Salarie => m * c / 100 / self.jours(),
            _ => m * c / 100,
        })
    }
}

/// Le statut tiré de Cleis, faute de base saisie.
pub fn statut_de(kind: CostKind) -> Statut {
    match kind {
        CostKind::Staff => Statut::Salarie,
        CostKind::Freelancer => Statut::Independant,
    }
}

pub fn couts(s: &Session) -> CoutsPersonnes {
    b::couts_personnes(s)
}

/// Remet dans les fiches de Cleis le coût par jour de chaque personne qui a une base.
fn appliquer(c: &CoutsPersonnes, costs: &mut Costs) {
    for p in &mut costs.people {
        if let Some(base) = c.base(&p.id)
            && let Some(j) = c.cout_jour(base)
        {
            p.per_day = Some(j);
            p.per_hour = None;
            p.kind = match base.statut {
                Statut::Independant => CostKind::Freelancer,
                _ => CostKind::Staff,
            };
        }
    }
}

/// Enregistre les bases et les coefficients, et les coûts par jour qui en découlent.
pub fn enregistrer(s: &mut Session, c: CoutsPersonnes, quoi: &str) -> Result<(), String> {
    let Some(mut costs) = b::costs(s) else {
        return Err("Réservé aux administrateurs de la facturation".into());
    };
    appliquer(&c, &mut costs);
    b::save_all(
        s,
        |s, ws| {
            ws.push(b::was::<Costs>(s, "main", costs.space.c()));
            b::write(s, costs)?;
            ws.push(b::was::<CoutsPersonnes>(s, "main", c.space));
            b::write(s, c)
        },
        quoi,
    )
}

fn centimes(v: &str) -> Result<Option<i64>, String> {
    let v = v.trim();
    if v.is_empty() {
        return Ok(None);
    }
    b::parse_cents(v)
        .map(Some)
        .ok_or_else(|| format!("Montant illisible : {v}"))
}

/// « 1,70 », « x1.7 », « 170 % » : en centièmes.
pub fn lire_coef(v: &str) -> Option<i64> {
    let v = v
        .trim()
        .trim_start_matches(['×', 'x', 'X'])
        .trim_end_matches('%')
        .trim()
        .replace(',', ".");
    let f: f64 = v.parse().ok()?;
    let c = if f > 10. { f } else { f * 100. };
    (c > 0. && c < 1000.).then(|| c.round() as i64)
}

pub fn ecrire_coef(c: i64) -> String {
    format!("×{},{:02}", c / 100, c % 100)
}

/// Une case de la page modifiée : `pc.<personne>.<champ>` ou `coef.<rang du statut>`.
pub fn commit_personne(s: &mut Session, id: &str, champ: &str, v: &str) -> Result<(), String> {
    match champ {
        "base" => {
            let mut c = couts(s);
            c.base_mut(id).montant = centimes(v)?;
            enregistrer(s, c, "Coût des personnes")
        }
        "nom" => {
            let v = v.trim();
            let Some(mut costs) = b::costs(s) else {
                return Ok(());
            };
            let Some(p) = costs.people.iter_mut().find(|p| p.id == id) else {
                return Ok(());
            };
            if v.is_empty() || p.name == v {
                return Ok(());
            }
            p.name = v.to_owned();
            b::save(s, costs, v)
        }
        _ => Ok(()),
    }
}

pub fn commit_coef(s: &mut Session, rang: usize, v: &str) -> Result<(), String> {
    let Some(st) = Statut::TOUS.get(rang).copied() else {
        return Ok(());
    };
    let centiemes = lire_coef(v).ok_or_else(|| format!("Coefficient illisible : {v}"))?;
    let mut c = couts(s);
    let jour = cleis_core::now().div_euclid(86_400);
    match c.coefficients.iter_mut().find(|x| x.statut == st) {
        Some(x) => {
            x.centiemes = centiemes;
            x.jour = jour;
        }
        None => c.coefficients.push(Coefficient {
            statut: st,
            centiemes,
            jour,
        }),
    }
    enregistrer(s, c, "Coefficients employeur")
}

/// Jeu d'essai : des statuts et des bases pour les personnes fictives de la démonstration.
pub fn demo(costs: &mut Costs) -> CoutsPersonnes {
    let mut c = CoutsPersonnes {
        space: costs.space.c(),
        jours_par_an: 210,
        ..Default::default()
    };
    let bases: [(&str, Statut, i64); 5] = [
        ("Lea Martin", Statut::IntermittentTechnicien, 29_000),
        ("Hugo Bernard", Statut::Independant, 45_000),
        ("Ines Petit", Statut::Salarie, 4_200_000),
        ("Nadia Petit", Statut::IntermittentTechnicien, 38_000),
        ("Theo Roux", Statut::IntermittentArtiste, 25_000),
    ];
    for (nom, statut, montant) in bases {
        if let Some(p) = costs.people.iter().find(|p| p.name == nom) {
            c.bases.push(Base {
                personne: p.id.clone(),
                statut,
                montant: Some(montant),
            });
        }
    }
    appliquer(&c, costs);
    c
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cout_jour_par_statut() {
        let c = CoutsPersonnes::default();
        let b = |statut, m| Base {
            personne: "p".into(),
            statut,
            montant: Some(m),
        };
        // 290 € brut × 1,70 = 493 €.
        assert_eq!(
            c.cout_jour(&b(Statut::IntermittentTechnicien, 29_000)),
            Some(49_300)
        );
        // 42 000 € brut par an × 1,45 / 210 jours = 290 €.
        assert_eq!(c.cout_jour(&b(Statut::Salarie, 4_200_000)), Some(29_000));
        // Facture HT : telle quelle.
        assert_eq!(c.cout_jour(&b(Statut::Independant, 45_000)), Some(45_000));
        assert_eq!(c.cout_jour(&Base::default()), None);
    }

    #[test]
    fn coefficients_lus() {
        assert_eq!(lire_coef("1,70"), Some(170));
        assert_eq!(lire_coef("×1.55"), Some(155));
        assert_eq!(lire_coef("170 %"), Some(170));
        assert_eq!(lire_coef("abc"), None);
        assert_eq!(ecrire_coef(170), "×1,70");
        assert_eq!(ecrire_coef(105), "×1,05");
        let mut c = CoutsPersonnes::default();
        assert_eq!(c.coef(Statut::IntermittentArtiste), 155);
        c.coefficients.push(Coefficient {
            statut: Statut::IntermittentArtiste,
            centiemes: 160,
            jour: 1,
        });
        assert_eq!(c.coef(Statut::IntermittentArtiste), 160);
    }
}
