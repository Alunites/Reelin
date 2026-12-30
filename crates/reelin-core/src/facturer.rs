//! Ce qu'on facture d'un devis : un pourcentage libre, des lignes choisies, le solde ; ce qui
//! reste, ce qui dépasse ; et l'échéance selon le délai du client.

use crate::facturation::{
    Avoirs, DocId, Invoice, InvoiceKind, InvoiceState, Line, LineKind, Quote, Settings, Unit,
    arrondi, effectives, fin_section, libelle_remise, uid,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Un délai de paiement : des jours, puis au besoin la fin du mois atteint.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Delai {
    pub jours: u32,
    pub fin_de_mois: bool,
}

/// Les délais proposés. Entre professionnels, la loi borne à 60 jours, ou 45 jours fin de mois.
pub const DELAIS: [Delai; 6] = [
    Delai::jours(0),
    Delai::jours(15),
    Delai::jours(30),
    Delai::jours(45),
    Delai {
        jours: 45,
        fin_de_mois: true,
    },
    Delai::jours(60),
];

impl Delai {
    pub const fn jours(jours: u32) -> Delai {
        Delai {
            jours,
            fin_de_mois: false,
        }
    }
    pub fn echeance(self, jour: i64) -> i64 {
        let j = jour + i64::from(self.jours);
        if !self.fin_de_mois {
            return j;
        }
        let (a, m, _) = crate::jours::ymd(j);
        let (a, m) = if m == 12 { (a + 1, 1) } else { (a, m + 1) };
        crate::jours::days_from_ymd(a, m, 1).map_or(j, |x| x - 1)
    }
    pub fn nom(self) -> String {
        match (self.jours, self.fin_de_mois) {
            (0, false) => "À réception".into(),
            (0, true) => "Fin de mois".into(),
            (n, f) => format!("{n} jours{}", if f { " fin de mois" } else { "" }),
        }
    }
    pub fn nom_anglais(self) -> String {
        match (self.jours, self.fin_de_mois) {
            (0, false) => "On receipt".into(),
            (0, true) => "End of month".into(),
            (n, f) => format!("{n} days{}", if f { " end of month" } else { "" }),
        }
    }
    pub fn cle(self) -> String {
        format!("{}{}", self.jours, if self.fin_de_mois { "f" } else { "" })
    }
    pub fn de_cle(c: &str) -> Option<Delai> {
        Some(Delai {
            jours: c.trim_end_matches('f').parse().ok()?,
            fin_de_mois: c.ends_with('f'),
        })
    }
}

impl Settings {
    pub fn delai(&self) -> Delai {
        Delai {
            jours: self.payment_days,
            fin_de_mois: self.fin_de_mois,
        }
    }
}

impl Invoice {
    /// Le délai choisi sur la facture ou, à défaut, celui du client.
    pub fn delai_propre(&self) -> Option<Delai> {
        self.delai.or(self.client.delai)
    }
    /// L'échéance d'une facture datée de `jour`. Un avoir ne se paie pas : sa date.
    pub fn echeance(&self, s: &Settings, jour: i64) -> i64 {
        if self.is_credit() {
            return jour;
        }
        self.delai_propre().unwrap_or(s.delai()).echeance(jour)
    }
    /// Le délai imprimé : celui du client ou de la facture, sinon le texte de l'entreprise.
    pub fn conditions_paiement(&self, s: &Settings, anglais: bool) -> String {
        match self.delai_propre() {
            Some(d) if anglais => d.nom_anglais(),
            Some(d) => d.nom(),
            None => s.payment_terms.clone(),
        }
    }
}

// ------------------------------------------------------------------ ce qui est déjà facturé

/// Les factures d'un devis qui pèsent sur ce qui reste : émises, et brouillons en préparation.
/// Une facture rejetée ne compte plus, ni son avoir.
fn engagees<'a>(q: DocId, factures: &[&'a Invoice], brouillons: bool) -> Vec<&'a Invoice> {
    let avoirs = Avoirs::de(factures.iter().copied());
    factures
        .iter()
        .copied()
        .filter(|i| i.quote == Some(q))
        .filter(|i| avoirs.compte(i) || (brouillons && i.state() == InvoiceState::Draft))
        .collect()
}

/// Un achat refacturé en plus du devis : il ne consomme pas le devis.
fn en_plus(l: &Line) -> bool {
    matches!(l.kind, LineKind::Purchase(Some(_))) && l.du_devis.is_empty()
}

/// Les lignes déjà facturées sur un devis, brouillons compris, sans les achats en plus.
pub fn lignes_du_devis(q: DocId, factures: &[&Invoice]) -> Vec<Line> {
    engagees(q, factures, true)
        .into_iter()
        .flat_map(|i| i.lines.iter())
        .filter(|l| !en_plus(l))
        .cloned()
        .collect()
}

fn du_devis(i: &Invoice) -> i64 {
    i.lines
        .iter()
        .filter(|l| !en_plus(l))
        .map(Line::amount)
        .sum()
}

/// Déjà facturé sur le devis, hors taxes, dans sa devise.
pub fn deja_facture(q: &Quote, factures: &[&Invoice], brouillons: bool) -> i64 {
    engagees(q.id, factures, brouillons)
        .into_iter()
        .map(du_devis)
        .sum()
}

/// Ce qui reste à facturer du devis (négatif : trop facturé).
pub fn reste(q: &Quote, factures: &[&Invoice], brouillons: bool) -> i64 {
    q.totals().excl - deja_facture(q, factures, brouillons)
}

/// Ce dont cette facture dépasserait son devis, une fois émise. Les arrondis par taux de TVA
/// laissent quelques centimes : en dessous d'un euro, rien.
pub fn depassement(inv: &Invoice, q: &Quote, factures: &[&Invoice]) -> Option<i64> {
    if inv.is_credit() || inv.quote != Some(q.id) {
        return None;
    }
    let autres: Vec<&Invoice> = factures
        .iter()
        .copied()
        .filter(|i| i.id != inv.id)
        .collect();
    let trop = du_devis(inv) - reste(q, &autres, false);
    (trop >= 100).then_some(trop)
}

/// Un avoir ne rend jamais plus que ce que la facture a demandé : ce dont il dépasse, TTC.
pub fn avoir_en_trop(avoir: &Invoice, factures: &[&Invoice]) -> Option<i64> {
    let InvoiceKind::Credit(de) = avoir.kind else {
        return None;
    };
    let f = factures.iter().find(|i| i.id == de)?;
    let deja = Avoirs::de(factures.iter().copied().filter(|i| i.id != avoir.id)).credite(f);
    let trop = -avoir.totals().incl - (f.totals().incl - deja);
    (trop > 0).then_some(trop)
}

// ------------------------------------------------------------------ facturer par lignes

/// Une ligne du devis à facturer : ce qui en a déjà été facturé.
#[derive(Clone, Debug, PartialEq)]
pub struct LigneAFacturer {
    pub id: String,
    pub section: String,
    pub description: String,
    pub total: i64,
    pub deja: i64,
}

impl LigneAFacturer {
    pub fn reste(&self) -> i64 {
        self.total - self.deja
    }
}

/// Les lignes du devis qui ont un montant, options à part. Les montants sont avant les remises
/// de section et du devis, que [`lignes_choisies`] applique ensuite.
pub fn lignes_a_facturer(q: &Quote, factures: &[&Invoice]) -> Vec<LigneAFacturer> {
    let mut deja: BTreeMap<&str, i64> = BTreeMap::new();
    for i in engagees(q.id, factures, true) {
        for l in i.lines.iter().filter(|l| !l.du_devis.is_empty()) {
            *deja.entry(&l.du_devis).or_default() += l.amount();
        }
    }
    let (mut out, mut i, mut section) = (vec![], 0, "");
    while let Some(l) = q.lines.get(i) {
        if l.kind == LineKind::Section {
            if l.option {
                i = fin_section(&q.lines, i);
                continue;
            }
            section = &l.description;
        } else if l.amount() != 0 {
            out.push(LigneAFacturer {
                id: l.id.clone(),
                section: section.to_owned(),
                description: l.description.clone(),
                total: l.amount(),
                deja: deja.get(l.id.as_str()).copied().unwrap_or(0),
            });
        }
        i += 1;
    }
    out
}

/// Les lignes de facture pour ce qui est choisi : identifiant de la ligne du devis, et part à
/// facturer en pour cent de son total (100 : entière). Les titres des sections suivent, avec
/// leurs remises et celle du devis.
pub fn lignes_choisies(q: &Quote, choix: &BTreeMap<String, u32>) -> Vec<Line> {
    let mut garde: Vec<Line> = vec![];
    let mut i = 0;
    while let Some(l) = q.lines.get(i) {
        let fin = fin_section(&q.lines, i);
        if l.kind == LineKind::Section {
            let choisie = |x: &Line| choix.get(&x.id).is_some_and(|p| *p > 0);
            if l.option || !q.lines[i + 1..fin].iter().any(choisie) {
                i = fin;
                continue;
            }
            garde.push(l.clone());
        } else if let Some(pct) = choix.get(&l.id).copied().filter(|p| *p > 0) {
            let mut n = Line {
                du_devis: l.id.clone(),
                ..l.clone()
            };
            if pct != 100 {
                n = Line {
                    description: format!("{} ({pct} %)", l.description),
                    unit: Unit::Flat,
                    qty: 1000,
                    price: arrondi(i128::from(l.amount()) * i128::from(pct), 100),
                    discount: 0,
                    ..n
                };
            }
            garde.push(n);
        }
        i += 1;
    }
    let mut out = effectives(&garde, q.remise, &libelle_remise(q.remise));
    for l in &mut out {
        l.id = uid();
    }
    out
}

/// La part du devis que représentent ces lignes, en pour cent (au moins 1).
pub fn part(q: &Quote, lignes: &[Line]) -> u32 {
    let total = q.totals().excl;
    let fait: i64 = lignes.iter().map(Line::amount).sum();
    if total <= 0 || fait <= 0 {
        return 1;
    }
    arrondi(i128::from(fait) * 100, i128::from(total)).clamp(1, 100) as u32
}

/// Les devis d'un dossier qu'on peut encore facturer : les signés, sinon celui qui tient lieu de
/// devis du dossier.
pub fn facturables<'a>(devis: &[&'a Quote], factures: &[&Invoice]) -> Vec<&'a Quote> {
    let mut v = crate::facturation::devis_retenus(devis);
    v.retain(|q| reste(q, factures, true) >= 100);
    v.sort_by_key(|q| (q.signed, q.created));
    v
}

#[cfg(test)]
mod essais {
    use super::*;
    use crate::facturation::{QuoteStatus, Step, balance_lines, deposit_lines, doc_id};
    use crate::jours::days_from_ymd;

    fn ligne(id: &str, prix: i64) -> Line {
        Line {
            id: id.into(),
            description: format!("Ligne {id}"),
            unit: Unit::Flat,
            qty: 1000,
            price: prix,
            vat: 2000,
            ..Default::default()
        }
    }
    fn devis() -> Quote {
        Quote {
            id: doc_id(),
            status: QuoteStatus::Signed,
            signed: Some(1),
            lines: vec![
                Line {
                    id: "s".into(),
                    kind: LineKind::Section,
                    description: "Tournage".into(),
                    discount: 1000,
                    ..Default::default()
                },
                ligne("a", 400_000),
                ligne("b", 600_000),
            ],
            ..Default::default()
        }
    }
    fn facture(q: &Quote, kind: InvoiceKind, lines: Vec<Line>, emise: bool) -> Invoice {
        Invoice {
            id: doc_id(),
            quote: Some(q.id),
            kind,
            lines,
            steps: emise
                .then(|| Step {
                    state: InvoiceState::Issued,
                    ..Default::default()
                })
                .into_iter()
                .collect(),
            ..Default::default()
        }
    }

    #[test]
    fn echeances() {
        let j = days_from_ymd(2026, 12, 10).unwrap();
        assert_eq!(Delai::jours(30).echeance(j), j + 30);
        let f = Delai {
            jours: 45,
            fin_de_mois: true,
        };
        assert_eq!(f.echeance(j), days_from_ymd(2027, 1, 31).unwrap());
        assert_eq!(
            f.echeance(days_from_ymd(2027, 10, 20).unwrap()),
            days_from_ymd(2027, 12, 31).unwrap()
        );
        for d in DELAIS {
            assert_eq!(Delai::de_cle(&d.cle()), Some(d));
        }
        let mut i = Invoice::default();
        let s = Settings::default();
        assert_eq!(i.echeance(&s, j), j + 30);
        i.client.delai = Some(Delai::jours(60));
        assert_eq!(i.echeance(&s, j), j + 60);
        i.delai = Some(Delai::jours(0));
        assert_eq!(i.echeance(&s, j), j);
    }

    #[test]
    fn par_lignes_puis_solde() {
        let q = devis();
        assert_eq!(q.totals().excl, 900_000);
        let choix = BTreeMap::from([("a".to_owned(), 100), ("b".to_owned(), 50)]);
        let l = lignes_choisies(&q, &choix);
        // 4 000 et la moitié de 6 000, moins les 10 % de la section.
        assert_eq!(l.iter().map(Line::amount).sum::<i64>(), 630_000);
        assert_eq!(part(&q, &l), 70);
        let f = facture(&q, InvoiceKind::Step(70), l, true);
        let restes: Vec<i64> = lignes_a_facturer(&q, &[&f])
            .iter()
            .map(LigneAFacturer::reste)
            .collect();
        assert_eq!(restes, [0, 300_000]);
        assert_eq!(reste(&q, &[&f], true), 270_000);
        let s = balance_lines(&q, &[&f], "Déjà facturé");
        assert_eq!(s.iter().map(Line::amount).sum::<i64>(), 270_000);
        let s = facture(&q, InvoiceKind::Balance, s, false);
        assert_eq!(depassement(&s, &q, &[&f, &s]), None);
        assert!(facturables(&[&q], &[&f, &s]).is_empty(), "le solde suffit");
        assert!(
            lignes_a_facturer(&q, &[&f, &s])
                .iter()
                .all(|l| l.reste() <= 0)
        );
    }

    #[test]
    fn jamais_plus_que_le_devis() {
        let q = devis();
        let etape = |emise| {
            facture(
                &q,
                InvoiceKind::Step(30),
                deposit_lines(&q, 30, "30 %"),
                emise,
            )
        };
        let (a, b, c, d) = (etape(true), etape(true), etape(true), etape(false));
        assert_eq!(depassement(&c, &q, &[&a, &b, &c]), None);
        assert_eq!(depassement(&d, &q, &[&a, &b, &c, &d]), Some(180_000));
        // Un acompte rendu par un avoir est de nouveau à facturer.
        let mut avoir = facture(
            &q,
            InvoiceKind::Credit(a.id),
            crate::facturation::credit_lines(&a),
            true,
        );
        assert_eq!(depassement(&d, &q, &[&a, &b, &c, &d, &avoir]), None);
        assert_eq!(avoir_en_trop(&avoir, &[&a, &avoir]), None);
        avoir.lines[0].price -= 100;
        assert_eq!(avoir_en_trop(&avoir, &[&a, &avoir]), Some(120));
        // Un achat refacturé en plus du devis ne le dépasse pas.
        let mut e = etape(false);
        e.lines = vec![Line {
            kind: LineKind::Purchase(Some(doc_id())),
            ..ligne("x", 5_000_000)
        }];
        assert_eq!(depassement(&e, &q, &[&a, &b, &c]), None);
    }

    #[test]
    fn plusieurs_devis_signes() {
        let (a, b) = (devis(), devis());
        let f = facture(&a, InvoiceKind::Full, balance_lines(&a, &[], ""), true);
        let v = facturables(&[&a, &b], &[&f]);
        assert_eq!(v.iter().map(|q| q.id).collect::<Vec<_>>(), [b.id]);
    }
}
