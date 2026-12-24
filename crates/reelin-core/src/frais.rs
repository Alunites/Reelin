//! Notes de frais : un achat payé par une personne (ou par l'entreprise) sur justificatif, saisi
//! en TTC, ventilé par taux. La TVA récupérable sort du coût ; le reste est une dépense du dossier.
//! La règle proposée par catégorie se change ligne par ligne ; un doute est signalé, jamais compté
//! comme récupérable.

use crate::facturation::{Invoice, Line, LineKind, Purchase, PurchaseStatus, Quote, Unit};
use crate::ids::{MemberId, PageId};
use crate::texte::fold;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Recup {
    Oui,
    Non,
    /// Carburant : 80 %.
    Part,
    #[default]
    Doute,
}

impl Recup {
    pub const TOUS: [Recup; 4] = [Recup::Oui, Recup::Part, Recup::Non, Recup::Doute];
    pub fn nom(self) -> &'static str {
        match self {
            Recup::Oui => "Récupérable",
            Recup::Part => "Récupérable à 80 %",
            Recup::Non => "Non récupérable",
            Recup::Doute => "À vérifier",
        }
    }
    fn part(self, tva: i64) -> i64 {
        match self {
            Recup::Oui => tva,
            Recup::Part => arrondi(tva * 80, 100),
            Recup::Non | Recup::Doute => 0,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LigneFrais {
    pub libelle: String,
    pub ttc: i64,
    /// Points de base ; `None` : taux inconnu, la ligne est comptée TTC.
    pub taux: Option<u32>,
    pub recup: Recup,
}

impl LigneFrais {
    pub fn ht(&self) -> i64 {
        let t = i64::from(self.taux.unwrap_or(0));
        arrondi(self.ttc * 10_000, 10_000 + t)
    }
    pub fn tva(&self) -> i64 {
        self.ttc - self.ht()
    }
    pub fn recuperable(&self) -> i64 {
        self.recup.part(self.tva())
    }
    /// À montrer à la comptabilité : le taux ou le droit à récupérer n'est pas sûr.
    pub fn a_verifier(&self) -> bool {
        self.taux.is_none() || (self.tva() != 0 && self.recup == Recup::Doute)
    }
}

/// Au plus proche, les demis en s'éloignant de zéro.
fn arrondi(n: i64, d: i64) -> i64 {
    let r = (n.abs() + d / 2) / d;
    if n < 0 { -r } else { r }
}

/// Ce qu'une note de frais ajoute à un achat.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Frais {
    /// La personne à rembourser ; `None` : payé par l'entreprise.
    pub paye_par: Option<MemberId>,
    pub lignes: Vec<LigneFrais>,
    /// Points de base ajoutés au coût quand la note est refacturée.
    #[serde(skip_serializing_if = "nul")]
    pub marge: u32,
}

fn nul(n: &u32) -> bool {
    *n == 0
}

impl Frais {
    pub fn ttc(&self) -> i64 {
        self.lignes.iter().map(|l| l.ttc).sum()
    }
    pub fn recuperable(&self) -> i64 {
        self.lignes.iter().map(LigneFrais::recuperable).sum()
    }
    pub fn a_verifier(&self) -> bool {
        self.lignes.iter().any(LigneFrais::a_verifier)
    }
}

/// Les catégories d'une note de frais, leur taux habituel et la règle proposée.
pub struct Categorie {
    pub nom: &'static str,
    pub taux: Option<u32>,
    pub recup: Recup,
    pub regle: &'static str,
}

const fn cat(nom: &'static str, taux: Option<u32>, recup: Recup, regle: &'static str) -> Categorie {
    Categorie {
        nom,
        taux,
        recup,
        regle,
    }
}

pub const CATEGORIES: [Categorie; 9] = [
    cat(
        "Hébergement",
        Some(1000),
        Recup::Non,
        "Hébergement d'un salarié : TVA non récupérable, sauf le petit-déjeuner",
    ),
    cat(
        "Repas",
        Some(1000),
        Recup::Oui,
        "TVA récupérable si la note est au nom de l'entreprise",
    ),
    cat(
        "Train et avion",
        Some(1000),
        Recup::Non,
        "Transport de personnes : TVA non récupérable",
    ),
    cat(
        "Taxi et VTC",
        Some(1000),
        Recup::Non,
        "Transport de personnes : TVA non récupérable",
    ),
    cat(
        "Péage et parking",
        Some(2000),
        Recup::Oui,
        "TVA récupérable",
    ),
    cat(
        "Carburant",
        Some(2000),
        Recup::Part,
        "Voiture particulière : TVA récupérable à 80 %",
    ),
    cat(
        "Indemnités kilométriques",
        Some(0),
        Recup::Non,
        "Sans TVA : le barème, multiplié par les kilomètres",
    ),
    cat(
        "Matériel et fournitures",
        Some(2000),
        Recup::Oui,
        "TVA récupérable",
    ),
    cat(
        "Autre",
        None,
        Recup::Doute,
        "La comptabilité tranchera la TVA",
    ),
];

pub fn categorie(nom: &str) -> Option<&'static Categorie> {
    CATEGORIES.iter().find(|c| c.nom == nom)
}

/// La ligne vide d'une catégorie.
pub fn ligne_de(categorie_: &str) -> LigneFrais {
    let c = categorie(categorie_);
    LigneFrais {
        libelle: String::new(),
        ttc: 0,
        taux: c.map_or(Some(2000), |c| c.taux),
        recup: c.map_or(Recup::Doute, |c| c.recup),
    }
}

/// Le libellé change la règle : le petit-déjeuner d'un hôtel, la taxe de séjour.
pub fn suivre_libelle(l: &mut LigneFrais, categorie_: &str) {
    if categorie_ != "Hébergement" {
        return;
    }
    let f = fold(&l.libelle);
    if f.contains("dejeuner") {
        l.recup = Recup::Oui;
    } else if f.contains("sejour") {
        (l.taux, l.recup) = (Some(0), Recup::Non);
    }
}

/// Le TTC d'un montant saisi hors taxes.
pub fn ttc_de(ht: i64, taux: Option<u32>) -> i64 {
    arrondi(ht * (10_000 + i64::from(taux.unwrap_or(0))), 10_000)
}

/// Reporte la ventilation sur l'achat : son HT est ce que la note coûte, sa TVA ce qui se récupère.
pub fn reporter(p: &mut Purchase) {
    if let Some(f) = &p.frais {
        p.vat = f.recuperable();
        p.excl = f.ttc() - p.vat;
    }
}

/// Le prix d'un achat refacturé : son coût, avec la marge de la note.
pub fn prix_refacture(p: &Purchase) -> i64 {
    let marge = p.frais.as_ref().map_or(0, |f| i64::from(f.marge));
    arrondi(p.excl * (10_000 + marge), 10_000)
}

/// Provision d'un dossier contre frais réels (D-67).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Ecart {
    /// Vendu en provision : le devis, et les écarts déjà refacturés.
    pub provision: i64,
    pub reel: i64,
}

impl Ecart {
    pub fn ecart(&self) -> i64 {
        self.reel - self.provision
    }
    /// Au-delà de 10 % de la provision, on propose de refacturer.
    pub fn a_refacturer(&self) -> bool {
        self.provision > 0 && self.ecart() * 10 > self.provision
    }
}

/// Une note refacturée à part, ou marquée pour l'être, ne se compte pas deux fois.
pub fn ecart(
    dossier: PageId,
    devis: Option<&Quote>,
    factures: &[&Invoice],
    achats: &[&Purchase],
) -> Ecart {
    let du_devis: i64 = devis
        .map(|q| {
            crate::facturation::effectives(&q.lines, q.remise, "")
                .iter()
                .filter(|l| l.provision)
                .map(|l| q.eur(l.amount()))
                .sum()
        })
        .unwrap_or(0);
    let factures_a_part: i64 = factures
        .iter()
        .filter(|i| i.project == Some(dossier))
        .flat_map(|i| i.lines.iter().map(move |l| (i, l)))
        .filter(|(_, l)| l.id.starts_with(ECART))
        .map(|(i, l)| i.eur(l.amount()))
        .sum();
    let reel = achats
        .iter()
        .filter(|p| p.project == Some(dossier) && p.counts() && p.frais.is_some())
        .filter(|p| !p.rebill && p.rebilled_on.is_none())
        .map(|p| p.excl)
        .sum();
    Ecart {
        provision: du_devis + factures_a_part,
        reel,
    }
}

const ECART: &str = "ecart-";

/// La ligne de facture qui rattrape l'écart.
pub fn ligne_ecart(e: Ecart, taux: u32, id: String) -> Line {
    Line {
        id: format!("{ECART}{id}"),
        kind: LineKind::Text,
        description: "Frais de déplacement réels, au-delà de la provision".into(),
        unit: Unit::Flat,
        qty: 1000,
        price: e.ecart(),
        vat: taux,
        ..Default::default()
    }
}

/// La personne qui attend le remboursement de cette note : validée, pas encore payée.
pub fn rembourse_a(p: &Purchase) -> Option<MemberId> {
    (p.status == PurchaseStatus::Approved)
        .then(|| p.frais.as_ref()?.paye_par)
        .flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hotel() -> Frais {
        let l = |libelle: &str, ttc, taux, recup| LigneFrais {
            libelle: libelle.into(),
            ttc,
            taux,
            recup,
        };
        Frais {
            lignes: vec![
                l("Chambre", 11_000, Some(1000), Recup::Non),
                l("Taxe de séjour", 260, Some(0), Recup::Non),
                l("Petit-déjeuner", 1_400, Some(1000), Recup::Oui),
            ],
            ..Default::default()
        }
    }

    #[test]
    fn la_note_de_la_maquette() {
        let f = hotel();
        assert_eq!(f.ttc(), 12_660);
        assert_eq!(f.recuperable(), 127);
        assert!(!f.a_verifier());
        let mut p = Purchase {
            frais: Some(f),
            ..Default::default()
        };
        reporter(&mut p);
        assert_eq!((p.excl, p.vat), (12_533, 127));
        p.frais.as_mut().unwrap().marge = 1000;
        assert_eq!(prix_refacture(&p), 13_786);
    }

    #[test]
    fn taux_inconnu_compte_ttc_et_signale() {
        let l = LigneFrais {
            ttc: 5_000,
            taux: None,
            recup: Recup::Oui,
            ..Default::default()
        };
        assert_eq!((l.ht(), l.tva(), l.recuperable()), (5_000, 0, 0));
        assert!(l.a_verifier());
    }

    #[test]
    fn carburant_a_80() {
        let l = LigneFrais {
            ttc: 6_000,
            taux: Some(2000),
            recup: Recup::Part,
            ..Default::default()
        };
        assert_eq!((l.tva(), l.recuperable()), (1_000, 800));
        assert_eq!(ttc_de(5_000, Some(2000)), 6_000);
    }

    #[test]
    fn le_libelle_corrige_la_regle() {
        let mut l = ligne_de("Hébergement");
        assert_eq!(l.recup, Recup::Non);
        l.libelle = "Petit-déjeuner".into();
        suivre_libelle(&mut l, "Hébergement");
        assert_eq!(l.recup, Recup::Oui);
        l.libelle = "Taxe de séjour".into();
        suivre_libelle(&mut l, "Hébergement");
        assert_eq!(l.taux, Some(0));
    }

    #[test]
    fn ecart_au_dela_de_dix_pour_cent_une_seule_fois() {
        let d: PageId = serde_json::from_str("\"00000000-0000-0000-0000-000000000001\"").unwrap();
        let ligne = |provision, price| Line {
            qty: 1000,
            price,
            provision,
            ..Default::default()
        };
        let q = Quote {
            lines: vec![ligne(true, 50_000), ligne(false, 90_000)],
            ..Default::default()
        };
        let note = |excl| Purchase {
            project: Some(d),
            excl,
            frais: Some(Frais::default()),
            ..Default::default()
        };
        let (a, z) = (note(40_000), note(14_000));
        let e = ecart(d, Some(&q), &[], &[&a]);
        assert!(!e.a_refacturer());
        let e = ecart(d, Some(&q), &[], &[&a, &note(15_000)]);
        assert!(!e.a_refacturer(), "10 % tout juste : rien");
        let mut deja = note(99_000);
        deja.rebill = true;
        let e = ecart(d, Some(&q), &[], &[&a, &z, &note(4_000), &deja]);
        assert_eq!(e.ecart(), 8_000);
        assert!(e.a_refacturer());
        let f = Invoice {
            project: Some(d),
            lines: vec![ligne_ecart(e, 2000, "x".into())],
            ..Default::default()
        };
        let e = ecart(d, Some(&q), &[&f], &[&a, &z, &note(4_000)]);
        assert_eq!(e.ecart(), 0);
    }
}
