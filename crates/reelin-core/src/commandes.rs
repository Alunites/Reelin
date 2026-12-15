//! Commandes fournisseurs (D-38) : ce que Reelin ajoute à la facturation reprise de Cleis.
//! Une commande (bon de commande) est passée à un fournisseur, un prestataire ou un intermittent
//! pour un dossier ; elle est rapprochée ensuite de sa facture d'achat. Sorte `r.order`, rangée
//! dans l'espace Facturation, comme les devis et les achats.

use crate::facturation::DocId;
use crate::ids::{ContactId, PageId, SpaceId};
use serde::{Deserialize, Serialize};

pub const SORTE: &str = "r.order";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Statut {
    #[default]
    Brouillon,
    Envoyee,
    Confirmee,
    Recue,
    /// Rapprochée de sa facture d'achat.
    Facturee,
    Annulee,
}

impl Statut {
    pub fn libelle(self) -> &'static str {
        match self {
            Statut::Brouillon => "Brouillon",
            Statut::Envoyee => "Envoyée",
            Statut::Confirmee => "Confirmée",
            Statut::Recue => "Reçue",
            Statut::Facturee => "Facturée",
            Statut::Annulee => "Annulée",
        }
    }

    /// L'étape suivante d'un clic ; facturée ne vient que du rapprochement.
    pub fn suivant(self) -> Statut {
        match self {
            Statut::Brouillon => Statut::Envoyee,
            Statut::Envoyee => Statut::Confirmee,
            Statut::Confirmee => Statut::Recue,
            s => s,
        }
    }

    /// Encore à payer : compte dans les coûts engagés du dossier.
    pub fn engagee(self) -> bool {
        matches!(self, Statut::Envoyee | Statut::Confirmee | Statut::Recue)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Commande {
    pub id: String,
    pub space: SpaceId,
    /// `BC-AAAA-NNNN`, suite par année ; jamais redonné.
    pub numero: String,
    pub projet: Option<PageId>,
    pub fournisseur: Option<ContactId>,
    pub fournisseur_nom: String,
    pub objet: String,
    /// Montant hors taxes, en centimes.
    pub ht: i64,
    /// Taux de TVA en points de base (2 000 = 20 %).
    pub tva: u32,
    /// Jour de la commande et livraison attendue (jours depuis 1970).
    pub date: i64,
    pub livraison: Option<i64>,
    pub statut: Statut,
    /// La facture d'achat qui la solde.
    pub achat: Option<DocId>,
    pub cree: i64,
    pub modifie: i64,
}

impl Commande {
    pub fn ttc(&self) -> i64 {
        self.ht + self.ht * self.tva as i64 / 10_000
    }
}

/// Le numéro suivant de l'année de `jour` parmi `existantes`.
pub fn prochain_numero(existantes: &[Commande], jour: i64) -> String {
    let a = crate::jours::ymd(jour).0;
    let prefixe = format!("BC-{a}-");
    let n = existantes
        .iter()
        .filter_map(|c| c.numero.strip_prefix(&prefixe)?.parse::<u32>().ok())
        .max()
        .unwrap_or(0);
    format!("{prefixe}{:04}", n + 1)
}

/// Les commandes d'un dossier, les plus récentes d'abord.
pub fn du_dossier(commandes: &[Commande], projet: PageId) -> Vec<&Commande> {
    let mut v: Vec<_> = commandes
        .iter()
        .filter(|c| c.projet == Some(projet))
        .collect();
    v.sort_by(|a, b| b.numero.cmp(&a.numero));
    v
}

/// Coûts engagés d'un dossier : commandes passées, pas encore facturées (HT, centimes).
pub fn engage(commandes: &[Commande], projet: PageId) -> i64 {
    du_dossier(commandes, projet)
        .into_iter()
        .filter(|c| c.statut.engagee())
        .map(|c| c.ht)
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numeros_par_annee() {
        // 1er janvier 2027 : jour 20 819.
        let j2026 = 20_800;
        let j2027 = 20_819;
        let mut v = vec![];
        let n1 = prochain_numero(&v, j2026);
        assert_eq!(n1, "BC-2026-0001");
        v.push(Commande {
            numero: n1,
            ..Default::default()
        });
        assert_eq!(prochain_numero(&v, j2026), "BC-2026-0002");
        assert_eq!(prochain_numero(&v, j2027), "BC-2027-0001");
    }

    #[test]
    fn etapes_et_montants() {
        assert_eq!(Statut::Brouillon.suivant(), Statut::Envoyee);
        assert_eq!(Statut::Recue.suivant(), Statut::Recue);
        assert_eq!(Statut::Facturee.suivant(), Statut::Facturee);
        assert!(Statut::Confirmee.engagee() && !Statut::Facturee.engagee());
        let c = Commande {
            ht: 100_000,
            tva: 2_000,
            ..Default::default()
        };
        assert_eq!(c.ttc(), 120_000);
    }
}
