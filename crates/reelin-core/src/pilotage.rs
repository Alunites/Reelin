//! Pilotage (D-40, D-41) : l'exercice (début réglable, le 1er novembre chez Alunites), ses
//! quadrimestres, et le chiffre d'affaires en trois couches :
//! - facturé : factures émises (avoirs déduits), au mois de leur date ;
//! - en cours : devis signés pas encore facturés, au mois de l'échéance du dossier (ou ce mois-ci
//!   si elle est passée) ;
//! - probable : devis envoyés, pondérés par la probabilité du dossier (50 % sans dossier), un
//!   mois après leur date (jamais avant ce mois-ci).

use crate::Base;
use crate::facturation::{Avoirs, Figures, Invoice, InvoiceKind, Purchase, Quote};
use crate::ids::PageId;
use crate::jours::{days, ymd};
use std::collections::{BTreeMap, BTreeSet};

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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Couche {
    Facture,
    EnCours,
    Probable,
}

/// Une somme posée sur un mois de l'exercice.
#[derive(Clone, Debug, PartialEq)]
pub struct Mouvement {
    pub page: Option<PageId>,
    pub client: String,
    pub responsable: String,
    pub mois: usize,
    pub couche: Couche,
    pub ca: i64,
    /// Sa part de la marge brute du dossier, quand elle est connue ici.
    pub marge: Option<i64>,
}

#[derive(Clone, Debug, Default)]
pub struct Chiffres {
    pub exercice: Option<Exercice>,
    pub facture: [i64; 12],
    pub en_cours: [i64; 12],
    pub probable: [i64; 12],
    /// Facturé de l'exercice précédent, mois par mois (comparaison).
    pub facture_n1: [i64; 12],
    pub mouvements: Vec<Mouvement>,
    pub a_encaisser: i64,
    pub en_retard: i64,
    pub a_payer: i64,
    pub nb_a_payer: usize,
    /// Les dossiers entièrement facturés : le mois de leur dernière facture, leur marge après le
    /// temps interne, et leur facturé.
    pub nettes: Vec<(usize, i64, i64)>,
}

/// Le chiffre d'affaires d'un groupe (une marque, un client, un responsable, une période).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Groupe {
    pub cle: String,
    pub facture: i64,
    pub en_cours: i64,
    pub probable: i64,
    pub marge: i64,
    /// Le chiffre d'affaires dont la marge est connue : la base du taux.
    pub ca_marge: i64,
}

impl Groupe {
    /// Facturé et en cours : ce qui est signé.
    pub fn ca(&self) -> i64 {
        self.facture + self.en_cours
    }
    /// La marge brute, en points de base.
    pub fn taux(&self) -> Option<i64> {
        (self.ca_marge > 0).then(|| self.marge * 10_000 / self.ca_marge)
    }
    fn ajouter(&mut self, m: &Mouvement) {
        match m.couche {
            Couche::Facture => self.facture += m.ca,
            Couche::EnCours => self.en_cours += m.ca,
            Couche::Probable => self.probable += m.ca,
        }
        if let (Some(v), true) = (m.marge, m.couche != Couche::Probable) {
            self.marge += v;
            self.ca_marge += m.ca;
        }
    }
}

impl Chiffres {
    /// Somme d'une couche sur les mois `de..a`.
    pub fn somme(v: &[i64; 12], (de, a): (usize, usize)) -> i64 {
        v[de..a].iter().sum()
    }
    /// Tout ce qui tombe sur les mois `de..a`.
    pub fn total(&self, (de, a): (usize, usize)) -> Groupe {
        let mut g = Groupe::default();
        for m in self.mouvements.iter().filter(|m| (de..a).contains(&m.mois)) {
            g.ajouter(m);
        }
        g
    }
    /// La marge nette des dossiers soldés sur les mois `de..a`, et leur facturé ; aucun : `None`.
    pub fn marge_nette(&self, (de, a): (usize, usize)) -> Option<(i64, i64)> {
        self.nettes
            .iter()
            .filter(|(m, ..)| (de..a).contains(m))
            .fold(None, |somme, (_, marge, facture)| {
                let (x, y) = somme.unwrap_or_default();
                Some((x + marge, y + facture))
            })
    }
    /// Les dossiers de ce qui tombe sur les mois `de..a` et que `garde` retient.
    pub fn dossiers(
        &self,
        (de, a): (usize, usize),
        garde: impl Fn(&Mouvement) -> bool,
    ) -> BTreeSet<PageId> {
        self.mouvements
            .iter()
            .filter(|m| (de..a).contains(&m.mois) && garde(m))
            .filter_map(|m| m.page)
            .collect()
    }
    /// Le même, par groupe, dans l'ordre alphabétique des clés.
    pub fn par(&self, (de, a): (usize, usize), cle: impl Fn(&Mouvement) -> String) -> Vec<Groupe> {
        let mut v: BTreeMap<String, Groupe> = BTreeMap::new();
        for m in self.mouvements.iter().filter(|m| (de..a).contains(&m.mois)) {
            let k = cle(m);
            let g = v.entry(k.clone()).or_default();
            g.cle = k;
            g.ajouter(m);
        }
        v.into_values().collect()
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
    pub client: String,
    pub responsable: String,
    pub echeance: Option<i64>,
    pub chiffres: Figures,
    pub voit_marge: bool,
}

impl DossierChiffre {
    /// La marge brute et le chiffre d'affaires qui la porte : le réel d'un dossier soldé, sinon le
    /// devis moins son objectif de coût.
    fn marge_brute(&self) -> Option<(i64, i64)> {
        let f = &self.chiffres;
        let (marge, ca) = if f.soldee() {
            (f.invoiced - f.purchases, f.invoiced)
        } else {
            (f.prevue()?, f.quoted)
        };
        (self.voit_marge && ca > 0).then_some((marge, ca))
    }
}

/// Ce que l'on regarde : une marque (son identifiant ; vide : sans marque), un responsable.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Filtre {
    pub marque: Option<String>,
    pub responsable: Option<String>,
}

/// Les chiffres de l'exercice qui contient `aujourdhui`. La trésorerie ne se filtre pas.
pub fn calculer(e: &Entrees, aujourdhui: i64, filtre: &Filtre) -> Chiffres {
    let base = e.base;
    let ex = Exercice::de(aujourdhui, base.reglages.debut_exercice);
    let n1 = ex.precedent();
    let ce_mois = ex.mois_de(aujourdhui).unwrap_or(0);
    let mut c = Chiffres {
        exercice: Some(ex),
        ..Default::default()
    };
    let dossiers: BTreeMap<PageId, &DossierChiffre> =
        e.dossiers.iter().map(|d| (d.page, d)).collect();
    let garde = |page: Option<PageId>| {
        filtre
            .marque
            .as_ref()
            .is_none_or(|m| *m == marque_de(base, page))
            && filtre.responsable.as_ref().is_none_or(|r| {
                page.and_then(|p| dossiers.get(&p))
                    .is_some_and(|d| d.responsable == *r)
            })
    };
    let mut poser = |page: Option<PageId>, client: String, mois, couche, ca: i64| {
        let marge = page
            .and_then(|p| dossiers.get(&p))
            .and_then(|d| d.marge_brute())
            .map(|(m, base)| (i128::from(ca) * i128::from(m) / i128::from(base)) as i64);
        let v = match couche {
            Couche::Facture => &mut c.facture,
            Couche::EnCours => &mut c.en_cours,
            Couche::Probable => &mut c.probable,
        };
        v[mois] += ca;
        c.mouvements.push(Mouvement {
            page,
            responsable: page
                .and_then(|p| dossiers.get(&p))
                .map(|d| d.responsable.clone())
                .unwrap_or_default(),
            client,
            mois,
            couche,
            ca,
            marge,
        });
    };
    let avoirs = Avoirs::de(e.factures.iter().copied());
    let mut derniere: BTreeMap<PageId, i64> = BTreeMap::new();
    for i in e.factures.iter().copied() {
        if !avoirs.compte(i) {
            continue;
        }
        let du = i.eur(avoirs.reste(i));
        c.a_encaisser += du;
        if avoirs.retard(i, aujourdhui).is_some() {
            c.en_retard += du;
        }
        if !garde(i.project) {
            continue;
        }
        if let Some(p) = i.project
            && !matches!(i.kind, InvoiceKind::Credit(_))
        {
            let j = derniere.entry(p).or_insert(i.date);
            *j = i.date.max(*j);
        }
        // Les lignes d'un avoir sont déjà négatives (`credit_lines`).
        let v = i.totaux_eur().excl;
        if let Some(m) = ex.mois_de(i.date) {
            poser(
                i.project,
                i.client.shown_name().to_owned(),
                m,
                Couche::Facture,
                v,
            );
        }
        if let Some(m) = n1.mois_de(i.date) {
            c.facture_n1[m] += v;
        }
    }
    let mut nettes = vec![];
    for pr in e.dossiers.iter().filter(|d| garde(Some(d.page))) {
        let f = &pr.chiffres;
        let signe = f.quote_status == Some(crate::facturation::QuoteStatus::Signed);
        if signe && f.to_invoice > 0 {
            let m = pr
                .echeance
                .and_then(|d| ex.mois_de(d))
                .unwrap_or(ce_mois)
                .max(ce_mois);
            poser(
                Some(pr.page),
                pr.client.clone(),
                m,
                Couche::EnCours,
                f.to_invoice,
            );
        }
        // Un dossier facturé en partie a déjà tous ses coûts : il paraîtrait en perte.
        if f.soldee()
            && pr.voit_marge
            && let Some(marge) = f.reelle()
            && let Some(mois) = derniere.get(&pr.page).and_then(|j| ex.mois_de(*j))
        {
            nettes.push((mois, marge, f.invoiced));
        }
    }
    for q in e.devis.iter().copied() {
        if q.status != crate::facturation::QuoteStatus::Sent || !garde(q.project) {
            continue;
        }
        let prob = q
            .project
            .and_then(|p| base.dossiers.get(&p.to_string()))
            .map(|d| i64::from(d.probabilite.min(100)))
            .unwrap_or(50);
        let m = ex.mois_de(q.date + 30).unwrap_or(ce_mois).max(ce_mois);
        poser(
            q.project,
            q.client.shown_name().to_owned(),
            m,
            Couche::Probable,
            q.totaux_eur().excl * prob / 100,
        );
    }
    for pu in e.achats.iter().copied() {
        if pu.status == crate::facturation::PurchaseStatus::Approved {
            c.a_payer += pu.excl + pu.vat;
            c.nb_a_payer += 1;
        }
    }
    c.nettes = nettes;
    c
}

/// La marque d'un dossier (vide : aucune).
pub fn marque_de(base: &Base, page: Option<PageId>) -> String {
    page.and_then(|p| base.dossiers.get(&p.to_string()))
        .and_then(|d| d.marque.clone())
        .unwrap_or_default()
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

    /// Retour du 24/12/2026 : la marge nette suit la période, et l'exercice d'avant n'y entre pas.
    #[test]
    fn la_marge_nette_suit_la_periode() {
        use crate::facturation::{InvoiceState, Step};
        let page = |n: u128| PageId(uuid::Uuid::from_u128(n));
        let facture = |n: u128, dossier: u128, date: i64| Invoice {
            id: uuid::Uuid::from_u128(n),
            project: Some(page(dossier)),
            date,
            due: date + 30,
            steps: vec![Step {
                state: InvoiceState::Issued,
                ..Default::default()
            }],
            ..Default::default()
        };
        let solde = |n: u128, facture: i64, achats: i64| DossierChiffre {
            page: page(n),
            client: "Client Exemple".into(),
            responsable: String::new(),
            echeance: None,
            chiffres: Figures {
                quoted: facture,
                invoiced: facture,
                purchases: achats,
                internal_cost: Some(0),
                ..Default::default()
            },
            voit_marge: true,
        };
        let mut base = Base::default();
        base.reglages.debut_exercice = 11;
        // Le premier dossier a son acompte en novembre et son solde en mars : il compte en mars.
        let f = [
            facture(1, 1, days(2026, 11, 20)),
            facture(2, 1, days(2027, 3, 10)),
            facture(3, 2, days(2026, 12, 5)),
            facture(4, 3, days(2026, 10, 5)),
        ];
        let e = Entrees {
            factures: f.iter().collect(),
            devis: vec![],
            achats: vec![],
            dossiers: vec![
                solde(1, 100_000, 40_000),
                solde(2, 50_000, 10_000),
                solde(3, 900_000, 0),
            ],
            base: &base,
        };
        let c = calculer(&e, days(2027, 4, 1), &Filtre::default());
        assert_eq!(c.marge_nette(periode(0)), Some((100_000, 150_000)));
        assert_eq!(c.marge_nette(periode(1)), Some((40_000, 50_000)));
        assert_eq!(c.marge_nette(periode(2)), Some((60_000, 100_000)));
        assert_eq!(c.marge_nette(periode(3)), None);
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
            client: "Client Exemple".into(),
            responsable: "Léa".into(),
            echeance: Some(days(2027, 3, 15)),
            chiffres: Figures {
                quote_status: Some(QuoteStatus::Signed),
                to_invoice: 40_000,
                invoiced: 90_000,
                quoted: 130_000,
                objectif: Some(52_000),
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
        let c = calculer(&e, auj, &Filtre::default());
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
        let par_marque = c.par(periode(0), |m| marque_de(&base, m.page));
        assert_eq!(par_marque.len(), 2, "la marque, et le devis sans dossier");
        let g = &par_marque[1];
        assert_eq!((g.cle.as_str(), g.ca()), ("m1", 130_000));
        // Prévue : 130 000 − 52 000, soit 60 %.
        assert_eq!((g.marge, g.taux()), (78_000, Some(6_000)));
        let seul = |marque: &str, r: Option<&str>| {
            calculer(
                &e,
                auj,
                &Filtre {
                    marque: Some(marque.into()),
                    responsable: r.map(Into::into),
                },
            )
            .total(periode(0))
        };
        assert_eq!(seul("m1", None).ca(), 130_000);
        assert_eq!(seul("m1", Some("Léa")).ca(), 130_000);
        assert_eq!(seul("m1", Some("Hugo")).ca(), 0);
        assert_eq!(seul("", None).probable, 10_000);
        // TTC dû des factures ; un avoir ne réduit pas ce qui reste à encaisser (comportement repris).
        assert_eq!(c.a_encaisser, 120_000 + 84_000);
        // Premier quadrimestre : novembre à février.
        assert_eq!(c.total(periode(1)).ca(), 90_000);
    }
}
