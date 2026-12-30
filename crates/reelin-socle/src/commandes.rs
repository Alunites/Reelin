//! Commandes fournisseurs (D-38) : ce que Reelin ajoute à la facturation reprise de Cleis.
//! Une commande (bon de commande) est passée à un fournisseur, un prestataire ou un intermittent
//! pour un dossier ; elle est rapprochée ensuite de sa facture d'achat. Sorte `r.order`, rangée
//! dans l'espace Facturation, comme les devis et les achats.

use crate::app::{Session, SocleApp};
use crate::billing as b;
use crate::billing::VersReelin;
use cleis_core::PageId;
use cleis_core::contact::Contact;
use gpui_kit::Context;
use reelin_core::facturation::DocId;

pub use reelin_core::commandes::*;

/// Les commandes d'un dossier, les plus récentes d'abord.
pub fn du_dossier(s: &Session, projet: PageId) -> Vec<&Commande> {
    reelin_core::commandes::du_dossier(&s.billing.orders, projet.r())
}

/// Coûts engagés d'un dossier (HT, centimes).
pub fn engage(s: &Session, projet: PageId) -> i64 {
    reelin_core::commandes::engage(&s.billing.orders, projet.r())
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
            c.fournisseur = (contact_nomme(s, v).map(|x| x.id)).r();
        }
        "objet" => c.objet = v.to_owned(),
        "ht" => {
            c.ht = b::parse_cents(v).ok_or_else(|| format!("Montant illisible : {v}"))?;
        }
        "tva" => {
            c.tva = b::parse_pct(v).ok_or_else(|| format!("Taux illisible : {v}"))?;
        }
        "livraison" => {
            c.livraison = match v {
                "" => None,
                _ => Some(lire_jour(v).ok_or("Date illisible : 24/12/2026")?),
            };
        }
        _ => return Ok(()),
    }
    enregistrer(s, c)
}

/// « 24/12/2026 », comme la date s'écrit dans la case, ou « 2026-12-24 ».
fn lire_jour(v: &str) -> Option<i64> {
    let p: Vec<&str> = v.split(['/', '.', '-']).map(str::trim).collect();
    let (a, m, j) = match p[..] {
        [a, m, j] if a.len() == 4 => (a, m, j),
        [j, m, a] if a.len() == 4 => (a, m, j),
        _ => return None,
    };
    reelin_core::jours::days_from_ymd(a.parse().ok()?, m.parse().ok()?, j.parse().ok()?)
}

pub fn jour_texte(j: i64) -> String {
    let (a, m, j) = reelin_core::jours::ymd(j);
    format!("{j:02}/{m:02}/{a}")
}

fn enregistrer(s: &mut Session, c: Commande) -> Result<(), String> {
    let quoi = format!("Commande {}", c.numero);
    b::save(s, c, &quoi)
}

impl SocleApp {
    /// Une commande neuve pour le dossier, puis `fait` avec son identifiant. Dans une
    /// organisation, le numéro vient du compteur du serveur (D-57, A6) : la commande est écrite
    /// quand il arrive. Une erreur s'affiche.
    pub fn reelin_nouvelle_commande(
        &mut self,
        projet: PageId,
        cx: &mut Context<Self>,
        fait: impl FnOnce(&mut SocleApp, String, &mut Context<Self>) + 'static,
    ) {
        let Some(s) = self.session() else {
            return;
        };
        let jour = crate::screens::commun::today();
        let tirage = reelin_core::numerotation::Tirage::de(
            reelin_core::numerotation::Piece::Commande,
            reelin_core::numerotation::MOTIF_COMMANDE,
            crate::billing::year_of(jour),
            s.billing.orders.iter().map(|c| c.numero.as_str()),
        );
        let local = prochain_numero(&s.billing.orders, jour);
        self.reelin_tirer_numero(
            tirage,
            local,
            move |app, numero, cx| {
                match app.reelin_creer_commande(projet, numero, jour) {
                    Ok(id) => fait(app, id, cx),
                    Err(e) => app.toast(e, cx),
                }
                app.billing_saved(cx);
            },
            cx,
        );
    }

    /// Écrit la commande : brouillon, numéro donné, TVA de l'entreprise.
    fn reelin_creer_commande(
        &mut self,
        projet: PageId,
        numero: String,
        jour: i64,
    ) -> Result<String, String> {
        let s = self.session().ok_or("Coffre fermé")?;
        let space = b::space(s).ok_or("Pas d'espace Facturation")?;
        let c = Commande {
            id: uuid::Uuid::now_v7().to_string(),
            space: space.r(),
            numero,
            projet: Some(projet.r()),
            tva: b::settings(s).vat_rate,
            date: jour,
            cree: cleis_core::now() * 1000,
            ..Default::default()
        };
        let id = c.id.clone();
        enregistrer(s, c)?;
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
        enregistrer(s, c)
    }

    /// Le bon de commande en PDF, enregistré où la personne le choisit.
    pub fn reelin_commande_pdf(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let Some(c) = s.billing.orders.iter().find(|c| c.id == id) else {
            return;
        };
        match crate::screens::bill_docs::pdf_commande(s, c) {
            Ok((nom, pdf)) => self.bill_enregistrer_pdf(nom, pdf, cx),
            Err(e) => self.toast(e, cx),
        }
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
            (Some(a), Some(b)) => a == b,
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
        enregistrer(s, c)?;
        Ok(achat.1)
    }
}
