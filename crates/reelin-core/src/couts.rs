//! Le coût du temps interne (décision privée L-12) : un seul coût moyen par jour pour toute
//! l'équipe, sans nom, salaire ni fonction. Il est gardé dans l'espace des administrateurs.

use crate::facturation::{SharedProject, Work};
use crate::ids::{MemberId, SpaceId};
use serde::{Deserialize, Serialize};

/// Le coût moyen d'une journée interne (sorte `r.costs`, espace des administrateurs).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CoutInterne {
    pub space: SpaceId,
    /// Coût chargé moyen d'une journée, en centimes. Vide : pas encore fixé.
    pub jour: Option<i64>,
    /// Les membres payés sur facture : leur temps est déjà compté dans les achats.
    pub sur_facture: Vec<MemberId>,
    /// Trésorerie : le solde du compte et le jour où il a été relevé, les charges fixes d'un mois.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub solde: Option<i64>,
    #[serde(skip_serializing_if = "nul")]
    pub solde_jour: i64,
    #[serde(skip_serializing_if = "nul")]
    pub charges: i64,
    pub updated: i64,
}

fn nul(n: &i64) -> bool {
    *n == 0
}

impl CoutInterne {
    /// Le temps de cette personne est-il du temps interne ?
    pub fn interne(&self, m: MemberId) -> bool {
        !self.sur_facture.contains(&m)
    }

    /// Le coût du temps interne d'un dossier, en tout et par activité. `None` : le coût moyen
    /// n'est pas fixé et du temps interne est à compter.
    pub fn du_temps(&self, travail: &[Work], minutes_par_jour: i64) -> Option<SharedProject> {
        let mut out = SharedProject::default();
        for w in travail {
            if !w.member.is_some_and(|m| self.interne(m)) {
                continue;
            }
            let c = self.jour? * w.minutes / minutes_par_jour.max(1);
            out.internal_cost += c;
            if let Some(a) = &w.activity {
                *out.by_activity.entry(a.clone()).or_default() += c;
            }
        }
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::PageId;

    #[test]
    fn un_seul_cout_moyen_pour_tous() {
        let m = |n| MemberId(uuid::Uuid::from_u128(n));
        let w = |n, minutes, a: Option<&str>| Work {
            project: PageId(uuid::Uuid::nil()),
            activity: a.map(str::to_owned),
            member: Some(m(n)),
            name: String::new(),
            minutes,
            day: 0,
            task: None,
            event: None,
        };
        let travail = [
            w(1, 420, Some("montage")),
            w(2, 210, None),
            w(3, 420, Some("montage")),
        ];
        let mut c = CoutInterne::default();
        assert_eq!(c.du_temps(&travail, 420), None, "coût moyen à fixer");
        assert_eq!(c.du_temps(&[], 420).unwrap().internal_cost, 0);
        c.jour = Some(30_000);
        c.sur_facture = vec![m(3)];
        let r = c.du_temps(&travail, 420).unwrap();
        assert_eq!(r.internal_cost, 45_000);
        assert_eq!(r.by_activity.get("montage"), Some(&30_000));
    }
}
