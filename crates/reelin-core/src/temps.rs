//! Le temps passé sur un dossier (décision privée L-13) : proposé par l'agenda de Cleis, validé
//! par chacun, corrigeable. Une fois validé, c'est ce temps qui compte dans la marge.

use crate::facturation::Work;
use crate::ids::{MemberId, PageId, SpaceId};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Le temps validé d'une personne sur un dossier (sorte `r.time`, espace de facturation).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TempsValide {
    pub space: SpaceId,
    pub dossier: PageId,
    pub membre: MemberId,
    /// Minutes par activité (« » : sans activité).
    pub minutes: BTreeMap<String, i64>,
    /// Ce que l'agenda proposait à ce moment, en minutes.
    pub propose: i64,
    pub valide: i64,
    /// Qui a validé : la personne, ou un responsable à sa place.
    pub par: Option<MemberId>,
    pub updated: i64,
}

impl TempsValide {
    pub fn cle(&self) -> String {
        format!("{}.{}", self.dossier, self.membre)
    }
    pub fn total(&self) -> i64 {
        self.minutes.values().sum()
    }
}

/// Le temps d'une personne sur un dossier, tel que l'écran le montre.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LigneTemps {
    pub membre: MemberId,
    /// Minutes de l'agenda aujourd'hui.
    pub agenda: i64,
    /// Minutes validées.
    pub valide: Option<i64>,
    /// L'agenda a changé depuis la validation.
    pub change: bool,
}

impl LigneTemps {
    pub fn a_valider(&self) -> bool {
        self.valide.is_none() || self.change
    }
}

fn par_activite(travail: &[Work], m: MemberId) -> BTreeMap<String, i64> {
    let mut out = BTreeMap::new();
    for w in travail.iter().filter(|w| w.member == Some(m)) {
        *out.entry(w.activity.clone().unwrap_or_default())
            .or_default() += w.minutes;
    }
    out
}

/// Les personnes du dossier et leur temps (`travail` : l'agenda, sans validation).
pub fn lignes(travail: &[Work], valides: &[&TempsValide]) -> Vec<LigneTemps> {
    let mut membres: Vec<MemberId> = travail.iter().filter_map(|w| w.member).collect();
    membres.extend(valides.iter().map(|v| v.membre));
    let mut vus = std::collections::HashSet::new();
    membres.retain(|m| vus.insert(*m));
    membres
        .into_iter()
        .map(|m| {
            let agenda = par_activite(travail, m).values().sum();
            let v = valides.iter().find(|v| v.membre == m);
            LigneTemps {
                membre: m,
                agenda,
                valide: v.map(|v| v.total()),
                change: v.is_some_and(|v| v.propose != agenda),
            }
        })
        .collect()
}

/// Le temps à compter : l'agenda, remplacé par le temps validé de chaque personne qui l'a fait.
pub fn compter(travail: Vec<Work>, valides: &[&TempsValide]) -> Vec<Work> {
    if valides.is_empty() {
        return travail;
    }
    let mut out: Vec<Work> = vec![];
    for v in valides {
        let jour = travail
            .iter()
            .filter(|w| w.member == Some(v.membre))
            .map(|w| w.day)
            .max()
            .unwrap_or_else(|| v.valide.div_euclid(86_400));
        out.extend(
            v.minutes
                .iter()
                .filter(|(_, n)| **n > 0)
                .map(|(a, n)| Work {
                    project: v.dossier,
                    activity: (!a.is_empty()).then(|| a.clone()),
                    member: Some(v.membre),
                    name: String::new(),
                    minutes: *n,
                    day: jour,
                    task: None,
                    event: None,
                }),
        );
    }
    out.extend(
        travail
            .into_iter()
            .filter(|w| !valides.iter().any(|v| w.member == Some(v.membre))),
    );
    out
}

/// Répartit un total validé sur les activités, dans les proportions de l'agenda ; le reste de
/// l'arrondi va à la plus grande.
pub fn repartir(travail: &[Work], m: MemberId, total: i64) -> BTreeMap<String, i64> {
    let base = par_activite(travail, m);
    let somme: i64 = base.values().sum();
    let total = total.max(0);
    if somme <= 0 {
        return BTreeMap::from([(String::new(), total)]);
    }
    let mut out: BTreeMap<String, i64> = base
        .iter()
        .map(|(a, n)| (a.clone(), n * total / somme))
        .collect();
    let reste = total - out.values().sum::<i64>();
    if let Some((a, _)) = base.iter().max_by_key(|(_, n)| **n) {
        *out.get_mut(a).expect("même clé") += reste;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(n: u128) -> MemberId {
        MemberId(uuid::Uuid::from_u128(n))
    }
    fn w(n: u128, minutes: i64, a: &str) -> Work {
        Work {
            project: PageId(uuid::Uuid::nil()),
            activity: (!a.is_empty()).then(|| a.to_owned()),
            member: Some(m(n)),
            name: String::new(),
            minutes,
            day: 10,
            task: None,
            event: None,
        }
    }

    #[test]
    fn propose_valide_corrige() {
        let agenda = vec![w(1, 400, "montage"), w(1, 200, ""), w(2, 100, "montage")];
        let l = lignes(&agenda, &[]);
        assert_eq!(l.len(), 2);
        assert!(l[0].a_valider());
        // La personne 1 a passé 900 minutes, pas 600 : réparti comme dans l'agenda.
        let v = TempsValide {
            membre: m(1),
            minutes: repartir(&agenda, m(1), 900),
            propose: 600,
            ..Default::default()
        };
        assert_eq!(v.minutes.get("montage"), Some(&600));
        assert_eq!(v.minutes.get(""), Some(&300));
        let compte = compter(agenda.clone(), &[&v]);
        let total = |n| -> i64 {
            compte
                .iter()
                .filter(|x| x.member == Some(m(n)))
                .map(|x| x.minutes)
                .sum()
        };
        assert_eq!((total(1), total(2)), (900, 100));
        assert!(!lignes(&agenda, &[&v])[0].a_valider());
        // L'agenda a changé depuis : Reelin le signale, sans toucher au temps validé.
        let mut plus = agenda;
        plus.push(w(1, 60, ""));
        let l = lignes(&plus, &[&v]);
        assert!(l[0].change && l[0].a_valider());
        assert_eq!(l[0].valide, Some(900));
    }

    #[test]
    fn arrondi_et_temps_absent_de_l_agenda() {
        let agenda = vec![w(1, 100, "a"), w(1, 100, "b"), w(1, 101, "c")];
        let r = repartir(&agenda, m(1), 100);
        assert_eq!(r.values().sum::<i64>(), 100);
        assert_eq!(
            repartir(&[], m(1), 210),
            BTreeMap::from([(String::new(), 210)])
        );
    }
}
