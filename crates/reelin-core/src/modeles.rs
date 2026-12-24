//! Modèles de devis : les lignes et les textes d'un devis, gardés pour en refaire d'autres
//! (sorte `r.template`, rangée avec la facturation). Un modèle ne retient ni client, ni dossier,
//! ni numéro, ni accord ; un devis fait d'un modèle prend les prix du catalogue du jour.

use crate::catalogue::{Catalogue, suivre_accords, traduire};
use crate::devises::{convertir, taux_de};
use crate::facturation::{Line, LineKind, Operation, Quote, Rates, Totals, totals_remise};
use crate::ids::{SpaceId, Timestamp};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ModeleDevis {
    pub id: String,
    pub space: SpaceId,
    pub nom: String,
    pub lines: Vec<Line>,
    pub objet: String,
    pub introduction: String,
    pub notes: String,
    /// Points de base, comme sur le devis.
    pub remise: u32,
    pub operation: Operation,
    /// Acompte à la signature (pour cent) et conditions de paiement.
    pub deposit: u32,
    pub payment: String,
    pub cree: Timestamp,
    pub updated: Timestamp,
}

impl ModeleDevis {
    /// Un devis gardé comme modèle. Un achat refacturé appartient à son dossier : il n'est pas
    /// repris.
    pub fn du_devis(q: &Quote, id: String, nom: String, quand: Timestamp) -> ModeleDevis {
        ModeleDevis {
            id,
            space: q.space,
            nom,
            // Un modèle est en euros, sans prix d'accord-cadre.
            lines: q
                .en_euros()
                .lines
                .iter()
                .filter(|l| !matches!(l.kind, LineKind::Purchase(Some(_))))
                .cloned()
                .map(|l| Line { accord: false, ..l })
                .collect(),
            objet: q.objet.clone(),
            introduction: q.introduction.clone(),
            notes: q.notes.clone(),
            remise: q.remise,
            operation: q.operation,
            deposit: q.deposit,
            payment: q.payment.clone(),
            cree: quand,
            updated: quand,
        }
    }

    /// Remplit un devis encore vide. Les activités prennent leur prix du catalogue d'aujourd'hui
    /// (et de leur option) ; rend le nombre de prix qui ont changé depuis le modèle. Les objectifs
    /// de coût suivent les identifiants des lignes : `ident` en donne un neuf à chacune.
    pub fn remplir(
        &self,
        q: &mut Quote,
        cat: &Catalogue,
        r: &Rates,
        tva: u32,
        mut ident: impl FnMut() -> String,
    ) -> usize {
        let mut changes = 0;
        let tva = taux_de(&q.client, tva);
        q.lines = self
            .lines
            .iter()
            .map(|l| {
                let mut l = Line {
                    id: ident(),
                    ..l.clone()
                };
                if !matches!(l.kind, LineKind::Section | LineKind::Note) {
                    l.vat = tva;
                }
                if let LineKind::Activity(a) = &l.kind
                    && let Some(a) = r.activity(a)
                    && a.unit == l.unit
                {
                    let option = cat.fiche(&a.id).and_then(|f| f.option(&l.variante));
                    let prix = option.map_or(a.price(), |o| o.prix);
                    // Une option disparue du catalogue garde le prix du modèle.
                    if (l.variante.is_empty() || option.is_some()) && prix != l.price {
                        l.price = prix;
                        changes += 1;
                    }
                }
                l
            })
            .collect();
        if q.etrangere() {
            convertir(&mut q.lines, 0, q.cours);
        }
        suivre_accords(q, cat, r);
        traduire(&mut q.lines, cat, r, q.langue == "en");
        q.objet = self.objet.clone();
        q.introduction = self.introduction.clone();
        q.notes = self.notes.clone();
        q.remise = self.remise;
        q.operation = self.operation;
        q.deposit = self.deposit;
        if !self.payment.is_empty() {
            q.payment = self.payment.clone();
        }
        changes
    }

    pub fn totals(&self) -> Totals {
        totals_remise(&self.lines, self.remise)
    }

    /// Lignes qui portent un montant.
    pub fn prestations(&self) -> usize {
        self.lines
            .iter()
            .filter(|l| !matches!(l.kind, LineKind::Section | LineKind::Note))
            .count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::facturation::{Activity, Unit, doc_id};

    #[test]
    fn un_modele_prend_les_prix_du_jour() {
        let l = |kind: LineKind, prix: i64| Line {
            id: "vieux".into(),
            kind,
            unit: Unit::Day,
            qty: 2000,
            price: prix,
            vat: 1000,
            ..Default::default()
        };
        let q = Quote {
            id: doc_id(),
            number: "D-2027-001".into(),
            title: "Film".into(),
            lines: vec![
                l(LineKind::Section, 0),
                l(LineKind::Activity("cam".into()), 40_000),
                l(LineKind::Purchase(Some(doc_id())), 9_000),
                l(LineKind::Activity("retiree".into()), 5_000),
            ],
            objet: "Objet".into(),
            remise: 500,
            ..Default::default()
        };
        let m = ModeleDevis::du_devis(&q, "m".into(), "Captation".into(), 7);
        assert_eq!((m.lines.len(), m.prestations()), (3, 2));
        let r = Rates {
            activities: vec![Activity {
                id: "cam".into(),
                unit: Unit::Day,
                day: Some(45_000),
                ..Default::default()
            }],
            ..Default::default()
        };
        let mut neuf = Quote {
            number: "D-2027-002".into(),
            title: "Autre".into(),
            ..Default::default()
        };
        let mut n = 0;
        let changes = m.remplir(&mut neuf, &Catalogue::default(), &r, 2000, || {
            n += 1;
            format!("n{n}")
        });
        assert_eq!(changes, 1);
        assert_eq!(neuf.lines[1].price, 45_000);
        assert_eq!(neuf.lines[2].price, 5_000, "activité retirée : prix gardé");
        assert_eq!(neuf.lines[1].vat, 2000);
        assert!(neuf.lines.iter().all(|l| l.id.starts_with('n')));
        assert_eq!((neuf.number.as_str(), neuf.remise), ("D-2027-002", 500));
        assert_eq!(neuf.title, "Autre");
    }
}
