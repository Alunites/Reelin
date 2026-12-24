//! La trésorerie prévisionnelle (T6) : ce qui doit entrer et sortir du compte, mois par mois,
//! toutes taxes comprises et en euros. Une facture en retard est attendue ce mois-ci : la
//! prévision ne promet pas de date, elle montre l'ordre de grandeur.

use crate::facturation::DocId;
use crate::ids::PageId;
use crate::jours::{days, ymd};

/// Mois montrés, celui d'aujourd'hui compris.
pub const MOIS: usize = 6;
/// Délai supposé d'un paiement dont l'échéance n'est pas connue (jours).
pub const DELAI: i64 = 30;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Nature {
    /// Facture émise, reste à payer.
    Facture(DocId),
    /// Devis signé, pas encore facturé.
    AFacturer(PageId),
    /// Facture d'un fournisseur ou note de frais, pas encore payée.
    Achat(DocId),
    /// Commande passée, facture pas encore reçue.
    Commande,
}

/// Une somme attendue : positive si elle entre, négative si elle sort.
#[derive(Clone, Debug, PartialEq)]
pub struct Attendu {
    pub nature: Nature,
    pub titre: String,
    pub qui: String,
    /// Jours depuis 1970 ; passé : en retard.
    pub jour: i64,
    pub cents: i64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mois {
    /// Le premier jour du mois.
    pub debut: i64,
    pub factures: i64,
    pub a_facturer: i64,
    pub achats: i64,
    pub commandes: i64,
    pub charges: i64,
    /// Le compte à la fin du mois, quand le solde de départ est connu.
    pub solde: Option<i64>,
    pub attendus: Vec<Attendu>,
}

impl Mois {
    pub fn entrees(&self) -> i64 {
        self.factures + self.a_facturer
    }
    pub fn sorties(&self) -> i64 {
        self.achats + self.commandes + self.charges
    }
    pub fn net(&self) -> i64 {
        self.entrees() + self.sorties()
    }
}

/// Le solde du compte, saisi, et les charges fixes d'un mois (salaires, loyer), positives.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Depart {
    pub solde: Option<i64>,
    pub charges: i64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Prevision {
    pub mois: Vec<Mois>,
    /// Attendu au-delà des mois montrés.
    pub plus_tard: i64,
}

impl Prevision {
    /// Le premier mois où le compte passerait sous zéro.
    pub fn creux(&self) -> Option<&Mois> {
        self.mois.iter().find(|m| m.solde.is_some_and(|s| s < 0))
    }
}

pub fn prevoir(attendus: Vec<Attendu>, d: Depart, aujourdhui: i64) -> Prevision {
    let (a, m, _) = ymd(aujourdhui);
    let mut p = Prevision::default();
    for i in 0..MOIS as i64 {
        let m0 = i64::from(m) - 1 + i;
        p.mois.push(Mois {
            debut: days(a + m0 / 12, (m0 % 12) as u32 + 1, 1),
            // Les charges du mois en cours sont tenues pour déjà sorties du solde saisi.
            charges: if i == 0 { 0 } else { -d.charges },
            ..Default::default()
        });
    }
    let rang = |jour: i64| {
        let (y, n, _) = ymd(jour.max(aujourdhui));
        ((y - a) * 12 + i64::from(n) - i64::from(m)) as usize
    };
    for x in attendus {
        let Some(m) = p.mois.get_mut(rang(x.jour)) else {
            p.plus_tard += x.cents;
            continue;
        };
        *match x.nature {
            Nature::Facture(_) => &mut m.factures,
            Nature::AFacturer(_) => &mut m.a_facturer,
            Nature::Achat(_) => &mut m.achats,
            Nature::Commande => &mut m.commandes,
        } += x.cents;
        m.attendus.push(x);
    }
    let mut solde = d.solde;
    for m in &mut p.mois {
        solde = solde.map(|s| s + m.net());
        m.solde = solde;
        m.attendus
            .sort_by_key(|x| (x.jour, std::cmp::Reverse(x.cents.abs())));
    }
    p
}

#[cfg(test)]
mod tests {
    use super::*;

    fn x(nature: Nature, jour: i64, cents: i64) -> Attendu {
        Attendu {
            nature,
            titre: String::new(),
            qui: String::new(),
            jour,
            cents,
        }
    }

    #[test]
    fn chaque_somme_tombe_dans_son_mois() {
        let f = Nature::Facture(DocId::default());
        let a = Nature::Achat(DocId::default());
        let jour = days(2026, 11, 20);
        let p = prevoir(
            vec![
                x(f, days(2026, 9, 1), 10_000),
                x(f, days(2027, 1, 31), 30_000),
                x(a, days(2026, 12, 1), -15_000),
                x(Nature::Commande, days(2027, 4, 30), -1_000),
                x(f, days(2027, 5, 1), 99_900),
            ],
            Depart {
                solde: Some(2_000),
                charges: 20_000,
            },
            jour,
        );
        assert_eq!(p.mois.len(), MOIS);
        // En retard : attendue ce mois-ci, sans charge comptée deux fois.
        assert_eq!((p.mois[0].factures, p.mois[0].charges), (10_000, 0));
        assert_eq!(p.mois[0].solde, Some(12_000));
        assert_eq!(p.mois[1].debut, days(2026, 12, 1));
        assert_eq!(p.mois[1].solde, Some(-23_000));
        assert_eq!(p.creux().map(|m| m.debut), Some(p.mois[1].debut));
        assert_eq!((p.mois[2].factures, p.mois[5].commandes), (30_000, -1_000));
        assert_eq!(p.plus_tard, 99_900);
        let sans = prevoir(vec![x(f, jour, 5)], Depart::default(), jour);
        assert!(sans.mois.iter().all(|m| m.solde.is_none()) && sans.creux().is_none());
    }
}
