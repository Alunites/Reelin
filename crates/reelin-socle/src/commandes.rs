//! Commandes fournisseurs (D-38) : ce que Reelin ajoute à la facturation reprise de Cleis.
//! Une commande (bon de commande) est passée à un fournisseur, un prestataire ou un intermittent
//! pour un dossier ; elle est rapprochée ensuite de sa facture d'achat. Sorte `r.order`, rangée
//! dans l'espace Facturation, comme les devis et les achats.

use crate::app::{CleisApp, Session};
use crate::billing as b;
use crate::billing::{VersCleis, VersReelin};
use cleis_core::contact::Contact;
use cleis_core::{ContactId, PageId};
use reelin_core::facturation::DocId;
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
    pub space: cleis_core::SpaceId,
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

fn maintenant() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn aujourdhui() -> i64 {
    maintenant() / 86_400_000
}

fn annee(jour: i64) -> i32 {
    use chrono::Datelike;
    chrono::DateTime::from_timestamp(jour * 86_400, 0)
        .map(|d| d.year())
        .unwrap_or(2026)
}

/// Le numéro suivant de l'année de `jour` parmi `existantes`.
pub fn prochain_numero(existantes: &[Commande], jour: i64) -> String {
    let a = annee(jour);
    let prefixe = format!("BC-{a}-");
    let n = existantes
        .iter()
        .filter_map(|c| c.numero.strip_prefix(&prefixe)?.parse::<u32>().ok())
        .max()
        .unwrap_or(0);
    format!("{prefixe}{:04}", n + 1)
}

/// Les commandes d'un dossier, les plus récentes d'abord.
pub fn du_dossier(s: &Session, projet: PageId) -> Vec<&Commande> {
    let mut v: Vec<_> = s
        .billing
        .orders
        .iter()
        .filter(|c| c.projet == Some(projet))
        .collect();
    v.sort_by(|a, b| b.numero.cmp(&a.numero));
    v
}

/// Coûts engagés d'un dossier : commandes passées, pas encore facturées (HT, centimes).
pub fn engage(s: &Session, projet: PageId) -> i64 {
    du_dossier(s, projet)
        .into_iter()
        .filter(|c| c.statut.engagee())
        .map(|c| c.ht)
        .sum()
}

/// Lit les commandes du coffre.
pub fn charger(s: &mut Session) {
    s.billing.orders = s.vault.reelin::<Commande>(SORTE).unwrap_or_default();
}

fn ecrire(s: &mut Session, c: Commande) -> Result<(), String> {
    s.vault
        .put_reelin(SORTE, &c.id, c.space, c.modifie, &c)
        .map_err(|e| e.to_string())?;
    match s.billing.orders.iter_mut().find(|x| x.id == c.id) {
        Some(x) => *x = c,
        None => s.billing.orders.push(c),
    }
    Ok(())
}

/// Le contact dont le nom correspond (fournisseur saisi au clavier).
fn contact_nomme<'a>(s: &'a Session, nom: &str) -> Option<&'a Contact> {
    let f = cleis_core::text::fold(nom.trim());
    if f.is_empty() {
        return None;
    }
    s.contacts.iter().find(|c| {
        cleis_core::text::fold(&c.display_name()) == f || cleis_core::text::fold(&c.company) == f
    })
}

/// Champ d'une commande changé dans sa case (`bc.<id>.<champ>`).
pub fn commit(s: &mut Session, id: &str, champ: &str, v: &str) -> Result<(), String> {
    let Some(mut c) = s.billing.orders.iter().find(|c| c.id == id).cloned() else {
        return Ok(());
    };
    let v = v.trim();
    match champ {
        "fournisseur" => {
            c.fournisseur_nom = v.to_owned();
            c.fournisseur = contact_nomme(s, v).map(|x| x.id);
        }
        "objet" => c.objet = v.to_owned(),
        "ht" => {
            c.ht = b::parse_cents(v).ok_or_else(|| format!("Montant illisible : {v}"))?;
        }
        _ => return Ok(()),
    }
    c.modifie = maintenant();
    ecrire(s, c)
}

impl CleisApp {
    /// Une commande neuve pour le dossier : brouillon, numéro suivant, TVA de l'entreprise.
    pub fn reelin_nouvelle_commande(&mut self, projet: PageId) -> Result<String, String> {
        let s = self.session().ok_or("Coffre fermé")?;
        let space = b::space(s).ok_or("Pas d'espace Facturation")?;
        let jour = aujourdhui();
        let quand = maintenant();
        let c = Commande {
            id: uuid::Uuid::now_v7().to_string(),
            space,
            numero: prochain_numero(&s.billing.orders, jour),
            projet: Some(projet),
            tva: b::settings(s).vat_rate,
            date: jour,
            cree: quand,
            modifie: quand,
            ..Default::default()
        };
        let id = c.id.clone();
        ecrire(s, c)?;
        Ok(id)
    }

    /// Étape suivante (brouillon, envoyée, confirmée, reçue).
    pub fn reelin_commande_suivante(&mut self, id: &str) -> Result<(), String> {
        let s = self.session().ok_or("Coffre fermé")?;
        let Some(mut c) = s.billing.orders.iter().find(|c| c.id == id).cloned() else {
            return Ok(());
        };
        if c.statut == Statut::Brouillon && c.fournisseur_nom.trim().is_empty() {
            return Err("Indiquez d'abord le fournisseur".into());
        }
        c.statut = c.statut.suivant();
        c.modifie = maintenant();
        ecrire(s, c)
    }

    /// Rapproche la commande d'une facture d'achat du même dossier et du même fournisseur, pas
    /// encore rapprochée : celle dont le montant est le plus proche. La commande passe facturée.
    pub fn reelin_rapprocher(&mut self, id: &str) -> Result<String, String> {
        let s = self.session().ok_or("Coffre fermé")?;
        let Some(mut c) = s.billing.orders.iter().find(|c| c.id == id).cloned() else {
            return Err("Commande introuvable".into());
        };
        let deja: Vec<DocId> = s.billing.orders.iter().filter_map(|o| o.achat).collect();
        let meme = |p: &reelin_core::facturation::Purchase| match (c.fournisseur, p.supplier) {
            (Some(a), Some(b)) => a == b.c(),
            _ => {
                cleis_core::text::fold(&p.supplier_name)
                    == cleis_core::text::fold(&c.fournisseur_nom)
            }
        };
        let achat = b::purchases(s)
            .into_iter()
            .filter(|p| p.project == c.projet.r() && !deja.contains(&p.id) && meme(p))
            .min_by_key(|p| (p.excl - c.ht).abs())
            .map(|p| (p.id, p.number.clone()))
            .ok_or("Aucune facture d'achat de ce fournisseur dans le dossier")?;
        c.achat = Some(achat.0);
        c.statut = Statut::Facturee;
        c.modifie = maintenant();
        ecrire(s, c)?;
        Ok(achat.1)
    }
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
