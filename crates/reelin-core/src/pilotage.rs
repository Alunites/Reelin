//! Pilotage (D-40, D-41) : l'exercice (début réglable, le 1er novembre chez Alunites), ses
//! quadrimestres, et le chiffre d'affaires en trois couches :
//! - facturé : factures émises (avoirs déduits), au mois de leur date ;
//! - en cours : devis signés pas encore facturés, au mois de l'échéance du dossier (ou ce mois-ci
//!   si elle est passée) ;
//! - probable : devis envoyés, pondérés par la probabilité du dossier (50 % sans dossier), un
//!   mois après leur date (jamais avant ce mois-ci).

use crate::Base;
use crate::anciens::Resume;
use crate::catalogue::Catalogue;
use crate::facturation::{
    Avoirs, Figures, Invoice, InvoiceKind, LineKind, Purchase, Quote, effectives,
};
use crate::ids::PageId;
use crate::jours::{days, ymd};
use crate::texte::fold;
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
    /// Le numéro d'un ancien dossier.
    pub ancien: Option<u32>,
    pub client: String,
    pub responsable: String,
    pub mois: usize,
    pub couche: Couche,
    pub ca: i64,
    /// Sa part de la marge brute du dossier, quand elle est connue ici.
    pub marge: Option<i64>,
}

/// Une part du facturé, par activité : le dossier du catalogue, ou le groupe de l'ancien logiciel.
#[derive(Clone, Debug, PartialEq)]
pub struct Activite {
    pub nom: String,
    pub page: Option<PageId>,
    pub ancien: Option<u32>,
    pub mois: usize,
    pub ca: i64,
}

#[derive(Clone, Debug, Default)]
pub struct Chiffres {
    pub exercice: Option<Exercice>,
    /// L'exercice comparé.
    pub compare: Option<Exercice>,
    /// Les exercices qui ont des factures, et celui d'aujourd'hui.
    pub annees: BTreeSet<i64>,
    pub facture: [i64; 12],
    pub en_cours: [i64; 12],
    pub probable: [i64; 12],
    /// Facturé de l'exercice comparé, mois par mois.
    pub facture_n1: [i64; 12],
    pub mouvements: Vec<Mouvement>,
    /// Les factures de l'exercice comparé.
    pub avant: Vec<Mouvement>,
    pub activites: Vec<Activite>,
    pub activites_avant: Vec<Activite>,
    pub a_encaisser: i64,
    pub en_retard: i64,
    pub a_payer: i64,
    pub nb_a_payer: usize,
    /// Les dossiers entièrement facturés (ou clos dans l'ancien logiciel) : le mois de leur dernière facture, leur marge après le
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
    /// Les anciens dossiers, de même.
    pub fn anciens(
        &self,
        (de, a): (usize, usize),
        garde: impl Fn(&Mouvement) -> bool,
    ) -> BTreeSet<u32> {
        self.mouvements
            .iter()
            .filter(|m| (de..a).contains(&m.mois) && garde(m))
            .filter_map(|m| m.ancien)
            .collect()
    }
    /// Le facturé de l'exercice comparé, par groupe.
    pub fn par_avant(
        &self,
        (de, a): (usize, usize),
        cle: impl Fn(&Mouvement) -> String,
    ) -> BTreeMap<String, i64> {
        let mut v = BTreeMap::new();
        for m in self.avant.iter().filter(|m| (de..a).contains(&m.mois)) {
            *v.entry(cle(m)).or_default() += m.ca;
        }
        v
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
    /// Les dossiers repris de l'ancien logiciel, si la personne les voit.
    pub anciens: &'a [Resume],
    /// Elle voit aussi leurs coûts.
    pub couts_anciens: bool,
    pub catalogue: Catalogue,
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

/// Quel exercice, comparé à quel autre (leur année de début) ; aucun : celui d'aujourd'hui, et
/// celui d'avant.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Annees {
    pub exercice: Option<i64>,
    pub compare: Option<i64>,
}

/// Ce que l'on regarde : une marque (son identifiant ; vide : sans marque), un responsable, les
/// clients dont le nom contient ce texte.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Filtre {
    pub marque: Option<String>,
    pub responsable: Option<String>,
    pub client: Option<String>,
}

/// Les chiffres d'un exercice. La trésorerie ne se filtre pas. Un exercice terminé n'a que du
/// facturé : ce qui reste à facturer compte dans celui d'aujourd'hui.
pub fn calculer(e: &Entrees, aujourdhui: i64, annees: Annees, filtre: &Filtre) -> Chiffres {
    let base = e.base;
    let courant = Exercice::de(aujourdhui, base.reglages.debut_exercice);
    let de_l_annee = |a: i64| Exercice {
        annee: a,
        ..courant
    };
    let ex = annees.exercice.map_or(courant, de_l_annee);
    let n1 = annees.compare.map_or(ex.precedent(), de_l_annee);
    let en_cours = ex == courant;
    let ce_mois = ex.mois_de(aujourdhui).unwrap_or(0);
    let mut c = Chiffres {
        exercice: Some(ex),
        compare: Some(n1),
        annees: [courant.annee].into(),
        ..Default::default()
    };
    let dossiers: BTreeMap<PageId, &DossierChiffre> =
        e.dossiers.iter().map(|d| (d.page, d)).collect();
    let client_voulu = filtre.client.as_deref().map(fold);
    let garde = |page: Option<PageId>, client: &str| {
        client_voulu
            .as_ref()
            .is_none_or(|c| fold(client).contains(c.as_str()))
            && filtre
                .marque
                .as_ref()
                .is_none_or(|m| *m == marque_de(base, page))
            && filtre.responsable.as_ref().is_none_or(|r| {
                page.and_then(|p| dossiers.get(&p))
                    .is_some_and(|d| d.responsable == *r)
            })
    };
    let marge_de = |page: Option<PageId>, ca: i64| {
        page.and_then(|p| dossiers.get(&p))
            .and_then(|d| d.marge_brute())
            .map(|(m, base)| part(ca, m, base))
    };
    let mouvement = |page: Option<PageId>, client: &str, mois, couche, ca: i64| Mouvement {
        page,
        ancien: None,
        responsable: page
            .and_then(|p| dossiers.get(&p))
            .map(|d| d.responsable.clone())
            .unwrap_or_default(),
        client: client.to_owned(),
        mois,
        couche,
        ca,
        marge: marge_de(page, ca),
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
        c.annees
            .insert(Exercice::de(i.date, courant.mois).annee.min(courant.annee));
        let client = i.client.shown_name();
        if !garde(i.project, client) {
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
        for (exercice, mouvements, activites) in [
            (ex, &mut c.mouvements, &mut c.activites),
            (n1, &mut c.avant, &mut c.activites_avant),
        ] {
            let Some(mois) = exercice.mois_de(i.date) else {
                continue;
            };
            mouvements.push(mouvement(i.project, client, mois, Couche::Facture, v));
            for (nom, ca) in activites_de(i, v, &e.catalogue) {
                activites.push(Activite {
                    nom,
                    page: i.project,
                    ancien: None,
                    mois,
                    ca,
                });
            }
        }
    }
    let mut nettes = vec![];
    for pr in (e.dossiers.iter()).filter(|d| garde(Some(d.page), &d.client)) {
        let f = &pr.chiffres;
        let signe = f.quote_status == Some(crate::facturation::QuoteStatus::Signed);
        if en_cours && signe && f.to_invoice > 0 {
            let m = pr
                .echeance
                .and_then(|d| ex.mois_de(d))
                .unwrap_or(ce_mois)
                .max(ce_mois);
            c.mouvements.push(mouvement(
                Some(pr.page),
                &pr.client,
                m,
                Couche::EnCours,
                f.to_invoice,
            ));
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
        let client = q.client.shown_name();
        if !en_cours
            || q.status != crate::facturation::QuoteStatus::Sent
            || !garde(q.project, client)
        {
            continue;
        }
        let prob = q
            .project
            .and_then(|p| base.dossiers.get(&p.to_string()))
            .map(|d| i64::from(d.probabilite.min(100)))
            .unwrap_or(50);
        let m = ex.mois_de(q.date + 30).unwrap_or(ce_mois).max(ce_mois);
        c.mouvements.push(mouvement(
            q.project,
            client,
            m,
            Couche::Probable,
            q.totaux_eur().excl * prob / 100,
        ));
    }
    for pu in e.achats.iter().copied() {
        if pu.status == crate::facturation::PurchaseStatus::Approved {
            c.a_payer += pu.excl + pu.vat;
            c.nb_a_payer += 1;
        }
    }
    // Un ancien dossier n'a ni marque ni responsable connu.
    let sans = |f: &Option<String>| f.as_ref().is_none_or(String::is_empty);
    for d in e.anciens {
        for (jour, _) in &d.factures {
            let a = Exercice::de(*jour, courant.mois).annee;
            if a <= courant.annee {
                c.annees.insert(a);
            }
        }
        if !sans(&filtre.marque) || !sans(&filtre.responsable) || !garde(None, &d.client) {
            continue;
        }
        let ajustements = base.reglages.ajustements;
        let brute = e.couts_anciens.then(|| d.marge_brute(ajustements));
        // Les coûts se répartissent sur les factures. Un dossier annulé par ses avoirs n'a rien
        // où les répartir : sa dernière facture les porte, la perte compte.
        let derniere = (d.factures.iter().enumerate())
            .max_by_key(|(_, f)| f.0)
            .map(|(i, _)| i);
        let marge_de = |i: usize, ca: i64| {
            brute.map(|m| match d.sommes.ventes {
                v if v > 0 => part(ca, m, v),
                v if Some(i) == derniere => ca + m - v,
                _ => ca,
            })
        };
        for (exercice, mouvements, activites) in [
            (ex, &mut c.mouvements, &mut c.activites),
            (n1, &mut c.avant, &mut c.activites_avant),
        ] {
            for (i, (jour, ca)) in d.factures.iter().enumerate() {
                let Some(mois) = exercice.mois_de(*jour) else {
                    continue;
                };
                mouvements.push(Mouvement {
                    page: None,
                    ancien: Some(d.numero),
                    client: d.client.clone(),
                    responsable: String::new(),
                    mois,
                    couche: Couche::Facture,
                    ca: *ca,
                    marge: marge_de(i, *ca),
                });
            }
            for (jour, groupe, ca) in &d.activites {
                if let Some(mois) = exercice.mois_de(*jour) {
                    activites.push(Activite {
                        nom: (base.reglages.activites_anciennes.get(groupe))
                            .unwrap_or(groupe)
                            .clone(),
                        page: None,
                        ancien: Some(d.numero),
                        mois,
                        ca: *ca,
                    });
                }
            }
        }
        if let Some(m) = brute.filter(|_| d.clos)
            && let Some(mois) = (d.factures.iter().map(|f| f.0).max()).and_then(|j| ex.mois_de(j))
        {
            nettes.push((mois, m - d.sommes.internes, d.sommes.ventes));
        }
    }
    for m in &c.mouvements {
        let v = match m.couche {
            Couche::Facture => &mut c.facture,
            Couche::EnCours => &mut c.en_cours,
            Couche::Probable => &mut c.probable,
        };
        v[m.mois] += m.ca;
    }
    for m in &c.avant {
        c.facture_n1[m.mois] += m.ca;
    }
    c.nettes = nettes;
    c
}

/// `ca` × `marge` / `base`, sans déborder.
fn part(ca: i64, marge: i64, base: i64) -> i64 {
    (i128::from(ca) * i128::from(marge) / i128::from(base)) as i64
}

/// Ce qui n'est rattaché à aucune activité : acompte, texte libre, remise, refacturation.
pub const HORS_CATALOGUE: &str = "Hors catalogue";

/// Le total d'une facture, réparti entre les dossiers de premier niveau du catalogue. Le reste
/// (arrondis et change compris) va à « Hors catalogue » : la somme est toujours celle de la facture.
fn activites_de(i: &Invoice, total: i64, cat: &Catalogue) -> BTreeMap<String, i64> {
    let mut v: BTreeMap<String, i64> = BTreeMap::new();
    // Sans les options, remises des sections à part (elles vont au reste).
    for l in &effectives(&i.lines, 0, "") {
        if let LineKind::Activity(a) = &l.kind
            && let Some(d) = (cat.fiche(a))
                .and_then(|f| f.dossier.as_deref())
                .and_then(|d| cat.premier_niveau(d))
        {
            *v.entry(d.nom.clone()).or_default() += i.eur(l.amount());
        }
    }
    let reste = total - v.values().sum::<i64>();
    if reste != 0 {
        *v.entry(HORS_CATALOGUE.into()).or_default() += reste;
    }
    v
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
            anciens: &[],
            couts_anciens: true,
            catalogue: Default::default(),
        };
        let c = calculer(&e, days(2027, 4, 1), Annees::default(), &Filtre::default());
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
            anciens: &[],
            couts_anciens: true,
            catalogue: Default::default(),
        };
        let c = calculer(&e, auj, Annees::default(), &Filtre::default());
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
                Annees::default(),
                &Filtre {
                    marque: Some(marque.into()),
                    responsable: r.map(Into::into),
                    client: None,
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

    /// L'historique : un exercice passé, comparé à un autre ; ses totaux sont ceux du contrôle.
    #[test]
    fn les_anciens_dossiers_comptent_dans_leur_exercice() {
        use crate::anciens::{Resume, controle, lire};
        let auj = days(2026, 12, 30);
        let v = lire(&crate::anciens_exemple::exemple(300), auj)
            .unwrap()
            .dossiers;
        let r: Vec<Resume> = v.iter().map(Resume::de).collect();
        let mut base = Base::default();
        base.reglages.debut_exercice = 11;
        base.reglages
            .activites_anciennes
            .insert("Matériel".into(), "Tournage".into());
        let calcul = |base: &Base, couts, filtre: &Filtre| {
            let e = Entrees {
                factures: vec![],
                devis: vec![],
                achats: vec![],
                dossiers: vec![],
                base,
                anciens: &r,
                couts_anciens: couts,
                catalogue: Default::default(),
            };
            let annees = Annees {
                exercice: Some(2021),
                compare: Some(2019),
            };
            calculer(&e, auj, annees, filtre)
        };
        let c = calcul(&base, true, &Filtre::default());
        let ventes = |annee| {
            let ex = Exercice { annee, mois: 11 };
            controle(&v, ex).map(|s| s.ventes)
        };
        assert!(ventes(2021).iter().sum::<i64>() > 0);
        assert_eq!((c.facture, c.facture_n1), (ventes(2021), ventes(2019)));
        assert_eq!(c.exercice.unwrap().nom(), "2021-22");
        assert!(c.annees.contains(&2012) && c.annees.contains(&2026));
        assert!(c.total(periode(0)).taux().is_some() && c.marge_nette(periode(0)).is_some());
        // Le taux porte sur tout le facturé, avoirs compris.
        let t = c.total(periode(0));
        assert_eq!(t.ca_marge, t.facture);
        // Un dossier annulé par son avoir garde ses coûts : c'est une perte.
        let mut annule = r.iter().find(|d| !d.factures.is_empty()).unwrap().clone();
        let jour = days(2022, 3, 1);
        annule.factures = vec![(jour, 1_000), (jour + 9, -1_000)];
        annule.activites.clear();
        annule.sommes = crate::anciens::Sommes {
            achats: 300,
            ..Default::default()
        };
        let seul_annule = Entrees {
            factures: vec![],
            devis: vec![],
            achats: vec![],
            dossiers: vec![],
            base: &base,
            anciens: &[annule],
            couts_anciens: true,
            catalogue: Default::default(),
        };
        let annees = Annees {
            exercice: Some(2021),
            compare: None,
        };
        let t = calculer(&seul_annule, auj, annees, &Filtre::default()).total(periode(0));
        assert_eq!((t.facture, t.marge), (0, -300));
        // Les activités font le même total, sous le nom choisi.
        let par_activite: i64 = c.activites.iter().map(|a| a.ca).sum();
        assert_eq!(par_activite, ventes(2021).iter().sum::<i64>());
        assert!(c.activites.iter().any(|a| a.nom == "Tournage"));
        assert!(c.activites.iter().all(|a| a.nom != "Matériel"));
        // Sans le droit : aucune marge.
        let c2 = calcul(&base, false, &Filtre::default());
        assert_eq!(c2.facture, c.facture);
        assert_eq!((c2.total(periode(0)).taux(), c2.nettes.len()), (None, 0));
        // Un client, une marque.
        let client = c.mouvements[0].client.clone();
        let seul = Filtre {
            client: Some(client.to_uppercase()),
            ..Default::default()
        };
        let c3 = calcul(&base, true, &seul);
        assert!(!c3.mouvements.is_empty() && c3.mouvements.len() < c.mouvements.len());
        let marque = Filtre {
            marque: Some("m1".into()),
            ..Default::default()
        };
        assert!(calcul(&base, true, &marque).mouvements.is_empty());
        // Les ajustements ne changent que la marge, et seulement si on le demande.
        base.reglages.ajustements = true;
        let c4 = calcul(&base, true, &Filtre::default());
        assert_eq!(c4.facture, c.facture);
        assert_ne!(c4.total(periode(0)).marge, c.total(periode(0)).marge);
    }
}
