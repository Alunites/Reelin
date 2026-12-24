//! Pilotage (D-40, D-41) : l'exercice (début réglable, le 1er novembre chez Alunites), ses
//! quadrimestres, et le chiffre d'affaires en trois couches :
//! - facturé : factures émises (avoirs déduits), au mois de leur date ;
//! - en cours : devis signés pas encore facturés, au mois de l'échéance du dossier (ou ce mois-ci
//!   si elle est passée) ;
//! - probable : devis envoyés, pondérés par la probabilité du dossier (50 % sans dossier), un
//!   mois après leur date (jamais avant ce mois-ci).

use crate::Base;
use crate::facturation::{Avoirs, Figures, Invoice, Purchase, Quote};
use crate::ids::PageId;
use crate::jours::{days, ymd};
use std::collections::BTreeMap;

/// Un exercice : son année de début et son mois de début.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Exercice {
    pub annee: i64,
    pub mois: u32,
}

impl Exercice {
    /// L'exercice qui contient `jour` (jours depuis 1970).
    pub fn de(jour: i64, debut: u32) -> Exercice {
        let debut = debut.clamp(1, 12);
        let (y, m, _) = ymd(jour);
        Exercice {
            annee: if m >= debut { y } else { y - 1 },
            mois: debut,
        }
    }
    pub fn precedent(self) -> Exercice {
        Exercice {
            annee: self.annee - 1,
            ..self
        }
    }
    /// « 2026-27 » (ou « 2026 » quand l'exercice suit l'année civile).
    pub fn nom(self) -> String {
        if self.mois == 1 {
            self.annee.to_string()
        } else {
            format!("{}-{:02}", self.annee, (self.annee + 1) % 100)
        }
    }
    /// Premier jour du mois `i` (0 à 11) de l'exercice.
    pub fn jour_du_mois(self, i: u32) -> i64 {
        let m0 = self.mois - 1 + i;
        days(self.annee + i64::from(m0 / 12), m0 % 12 + 1, 1)
    }
    pub fn debut(self) -> i64 {
        self.jour_du_mois(0)
    }
    pub fn fin(self) -> i64 {
        self.precedent_fin_suivant() - 1
    }
    fn precedent_fin_suivant(self) -> i64 {
        Exercice {
            annee: self.annee + 1,
            ..self
        }
        .debut()
    }
    /// Le mois (0 à 11) de `jour` dans l'exercice, s'il y est.
    pub fn mois_de(self, jour: i64) -> Option<usize> {
        if jour < self.debut() || jour > self.fin() {
            return None;
        }
        let (y, m, _) = ymd(jour);
        let i = (y - self.annee) * 12 + i64::from(m) - i64::from(self.mois);
        (0..12).contains(&i).then_some(i as usize)
    }
    /// Clé d'objectif d'un quadrimestre (1 à 3).
    pub fn cle(self, q: usize) -> String {
        format!("{}/{q}", self.nom())
    }
}

/// Le nom court d'un mois (1 à 12).
pub fn nom_mois(m: u32) -> &'static str {
    [
        "janv.", "févr.", "mars", "avr.", "mai", "juin", "juil.", "août", "sept.", "oct.", "nov.",
        "déc.",
    ][(m.clamp(1, 12) - 1) as usize]
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Marque {
    pub nom: String,
    pub couleur: String,
    /// Facturé et en cours (HT, centimes) sur la période.
    pub ca: i64,
}

#[derive(Clone, Debug, Default)]
pub struct Chiffres {
    pub exercice: Option<Exercice>,
    pub facture: [i64; 12],
    pub en_cours: [i64; 12],
    pub probable: [i64; 12],
    /// Facturé de l'exercice précédent, mois par mois (comparaison).
    pub facture_n1: [i64; 12],
    pub marques: Vec<Marque>,
    pub a_encaisser: i64,
    pub en_retard: i64,
    pub a_payer: i64,
    pub nb_a_payer: usize,
    pub marge_reelle: Option<i64>,
}

impl Chiffres {
    /// Somme d'une couche sur les mois `de..a`.
    pub fn somme(v: &[i64; 12], (de, a): (usize, usize)) -> i64 {
        v[de..a].iter().sum()
    }
}

/// Les mois (début, fin exclue) d'une période : 0 l'exercice, 1 à 3 un quadrimestre.
pub fn periode(p: u8) -> (usize, usize) {
    match p {
        1 => (0, 4),
        2 => (4, 8),
        3 => (8, 12),
        _ => (0, 12),
    }
}

/// Calcule les chiffres du pilotage pour la période `p` de l'exercice qui contient `aujourdhui`.
/// Les données que le calcul lit, prises par l'appelant.
pub struct Entrees<'a> {
    pub factures: Vec<&'a Invoice>,
    pub devis: Vec<&'a Quote>,
    pub achats: Vec<&'a Purchase>,
    pub dossiers: Vec<DossierChiffre>,
    pub base: &'a Base,
}

/// Un dossier de la facturation : sa page, son échéance, ses chiffres, et si la personne en
/// voit la marge.
pub struct DossierChiffre {
    pub page: PageId,
    pub echeance: Option<i64>,
    pub chiffres: Figures,
    pub voit_marge: bool,
}

pub fn calculer(e: &Entrees, aujourdhui: i64, p: u8) -> Chiffres {
    let base = e.base;
    let ex = Exercice::de(aujourdhui, base.reglages.debut_exercice);
    let n1 = ex.precedent();
    let ce_mois = ex.mois_de(aujourdhui).unwrap_or(0);
    let mut c = Chiffres {
        exercice: Some(ex),
        ..Default::default()
    };
    let (de, a) = periode(p);
    let dossier = |page: Option<PageId>| page.and_then(|pg| base.dossiers.get(&pg.to_string()));
    let mut par_marque: BTreeMap<String, i64> = BTreeMap::new();
    let mut ajouter_marque = |page: Option<PageId>, mois: usize, v: i64| {
        if mois >= de && mois < a {
            let m = dossier(page)
                .and_then(|d| d.marque.clone())
                .unwrap_or_default();
            *par_marque.entry(m).or_default() += v;
        }
    };
    let avoirs = Avoirs::de(e.factures.iter().copied());
    for i in e.factures.iter().copied() {
        if !avoirs.compte(i) {
            continue;
        }
        // Les lignes d'un avoir sont déjà négatives (`credit_lines`).
        let v = i.totaux_eur().excl;
        if let Some(m) = ex.mois_de(i.date) {
            c.facture[m] += v;
            ajouter_marque(i.project, m, v);
        }
        if let Some(m) = n1.mois_de(i.date) {
            c.facture_n1[m] += v;
        }
        let du = i.eur(avoirs.reste(i));
        c.a_encaisser += du;
        if avoirs.retard(i, aujourdhui).is_some() {
            c.en_retard += du;
        }
    }
    let mut reelles = vec![];
    for pr in &e.dossiers {
        let f = &pr.chiffres;
        let signe = f.quote_status == Some(crate::facturation::QuoteStatus::Signed);
        if signe && f.to_invoice > 0 {
            let m = pr
                .echeance
                .and_then(|d| ex.mois_de(d))
                .unwrap_or(ce_mois)
                .max(ce_mois);
            c.en_cours[m] += f.to_invoice;
            ajouter_marque(Some(pr.page), m, f.to_invoice);
        }
        // Un dossier facturé en partie a déjà tous ses coûts : il paraîtrait en perte.
        if f.soldee() && pr.voit_marge {
            reelles.extend(f.reelle());
        }
    }
    for q in e.devis.iter().copied() {
        if q.status != crate::facturation::QuoteStatus::Sent {
            continue;
        }
        let prob = dossier(q.project)
            .map(|d| i64::from(d.probabilite.min(100)))
            .unwrap_or(50);
        let m = ex.mois_de(q.date + 30).unwrap_or(ce_mois).max(ce_mois);
        c.probable[m] += q.totaux_eur().excl * prob / 100;
    }
    for pu in e.achats.iter().copied() {
        if pu.status == crate::facturation::PurchaseStatus::Approved {
            c.a_payer += pu.excl + pu.vat;
            c.nb_a_payer += 1;
        }
    }
    c.marge_reelle = (!reelles.is_empty()).then(|| reelles.iter().sum());
    let mut marques: Vec<Marque> = par_marque
        .into_iter()
        .map(|(id, ca)| {
            let m = base.marques.get(&id);
            Marque {
                nom: m
                    .map(|m| m.nom.clone())
                    .unwrap_or_else(|| "Sans marque".into()),
                couleur: m
                    .map(|m| m.couleur.clone())
                    .unwrap_or_else(|| "#8f8f8f".into()),
                ca,
            }
        })
        .collect();
    marques.sort_by_key(|m| std::cmp::Reverse(m.ca));
    c.marques = marques;
    c
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exercice_au_premier_novembre() {
        let ex = Exercice::de(days(2026, 12, 13), 11);
        assert_eq!(
            ex,
            Exercice {
                annee: 2026,
                mois: 11
            }
        );
        assert_eq!(ex.nom(), "2026-27");
        assert_eq!(ex.debut(), days(2026, 11, 1));
        assert_eq!(ex.fin(), days(2027, 10, 31));
        assert_eq!(ex.mois_de(days(2026, 11, 30)), Some(0));
        assert_eq!(
            ex.mois_de(days(2027, 2, 28)),
            Some(3),
            "fin du premier quadrimestre"
        );
        assert_eq!(ex.mois_de(days(2027, 3, 1)), Some(4));
        assert_eq!(ex.mois_de(days(2027, 10, 31)), Some(11));
        assert_eq!(ex.mois_de(days(2027, 11, 1)), None);
        // Avant novembre, l'exercice est celui qui a commencé l'année d'avant.
        assert_eq!(Exercice::de(days(2027, 6, 1), 11).annee, 2026);
        assert_eq!(ex.cle(2), "2026-27/2");
    }

    #[test]
    fn exercice_civil_et_periodes() {
        let ex = Exercice::de(days(2026, 5, 2), 1);
        assert_eq!(ex.nom(), "2026");
        assert_eq!(ex.mois_de(days(2026, 1, 1)), Some(0));
        assert_eq!(periode(0), (0, 12));
        assert_eq!(periode(2), (4, 8));
        assert_eq!(Chiffres::somme(&[1; 12], periode(3)), 4);
    }

    #[test]
    fn trois_couches_et_marques() {
        use crate::facturation::{
            InvoiceKind, InvoiceState, Line, LineKind, PurchaseStatus, QuoteStatus, Step, Unit,
        };
        use crate::{Dossier, Marque as M};
        let page = |n: u128| PageId(uuid::Uuid::from_u128(n));
        let ligne = |ht: i64| Line {
            kind: LineKind::Text,
            unit: Unit::Flat,
            qty: 1000,
            price: ht,
            vat: 2000,
            ..Default::default()
        };
        let emise = |n: u128, jour: i64, ht: i64, avoir: bool| Invoice {
            id: uuid::Uuid::from_u128(n),
            kind: if avoir {
                InvoiceKind::Credit(uuid::Uuid::nil())
            } else {
                InvoiceKind::Full
            },
            project: Some(page(1)),
            date: jour,
            due: jour + 30,
            lines: vec![ligne(if avoir { -ht } else { ht })],
            steps: vec![Step {
                state: InvoiceState::Issued,
                ..Default::default()
            }],
            ..Default::default()
        };
        let auj = days(2026, 12, 13);
        let mut base = Base::default();
        base.reglages.debut_exercice = 11;
        base.marques.insert(
            "m1".into(),
            M {
                id: "m1".into(),
                nom: "Marque Exemple".into(),
                couleur: "#153229".into(),
                ..Default::default()
            },
        );
        base.dossiers.insert(
            page(1).to_string(),
            Dossier {
                id: page(1).to_string(),
                marque: Some("m1".into()),
                probabilite: 80,
                ..Default::default()
            },
        );
        let f1 = emise(1, days(2026, 11, 20), 100_000, false);
        let f2 = emise(2, days(2026, 12, 2), 10_000, true);
        let n1 = emise(3, days(2025, 11, 20), 70_000, false);
        let brouillon = Invoice {
            steps: vec![],
            ..emise(4, days(2026, 12, 1), 999_999, false)
        };
        let envoye = Quote {
            project: Some(page(1)),
            status: QuoteStatus::Sent,
            date: days(2026, 12, 20),
            lines: vec![ligne(50_000)],
            ..Default::default()
        };
        let sans_dossier = Quote {
            status: QuoteStatus::Sent,
            date: days(2026, 10, 1),
            lines: vec![ligne(20_000)],
            ..Default::default()
        };
        let achat = Purchase {
            excl: 1_000,
            vat: 200,
            status: PurchaseStatus::Approved,
            ..Default::default()
        };
        let signe = DossierChiffre {
            page: page(1),
            echeance: Some(days(2027, 3, 15)),
            chiffres: Figures {
                quote_status: Some(QuoteStatus::Signed),
                to_invoice: 40_000,
                invoiced: 90_000,
                quoted: 130_000,
                ..Default::default()
            },
            voit_marge: true,
        };
        let e = Entrees {
            factures: vec![&f1, &f2, &n1, &brouillon],
            devis: vec![&envoye, &sans_dossier],
            achats: vec![&achat],
            dossiers: vec![signe],
            base: &base,
        };
        let c = calculer(&e, auj, 0);
        assert_eq!(c.exercice.unwrap().nom(), "2026-27");
        assert_eq!(
            (c.facture[0], c.facture[1]),
            (100_000, -10_000),
            "avoir déduit, brouillon ignoré"
        );
        assert_eq!(c.facture_n1[0], 70_000);
        assert_eq!(c.en_cours[4], 40_000, "au mois de l'échéance (mars)");
        // Envoyé le 20/12 : un mois plus tard (janvier), à 80 % ; sans dossier : 50 %, ce mois-ci.
        assert_eq!((c.probable[2], c.probable[1]), (40_000, 10_000));
        assert_eq!((c.a_payer, c.nb_a_payer), (1_200, 1));
        assert_eq!(c.marques.len(), 1);
        assert_eq!(
            (c.marques[0].nom.as_str(), c.marques[0].ca),
            ("Marque Exemple", 130_000)
        );
        // TTC dû des factures ; un avoir ne réduit pas ce qui reste à encaisser (comportement repris).
        assert_eq!(c.a_encaisser, 120_000 + 84_000);
        // Premier quadrimestre seulement pour les marques : novembre à février.
        assert_eq!(calculer(&e, auj, 1).marques[0].ca, 90_000);
    }
}
