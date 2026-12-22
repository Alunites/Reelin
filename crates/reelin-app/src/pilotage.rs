//! Pilotage (D-40, D-41), côté app : les calculs sont dans `reelin_core::pilotage` (D-57) : l'exercice (début réglable, le 1er novembre chez Alunites), ses
//! quadrimestres, et le chiffre d'affaires en trois couches :
//! - facturé : factures émises (avoirs déduits), au mois de leur date ;
//! - en cours : devis signés pas encore facturés, au mois de l'échéance du dossier (ou ce mois-ci
//!   si elle est passée) ;
//! - probable : devis envoyés, pondérés par la probabilité du dossier (50 % sans dossier), un
//!   mois après leur date (jamais avant ce mois-ci).

use reelin_core::Base;
use reelin_socle::app::Session;
use reelin_socle::billing as b;
use reelin_socle::billing::VersReelin;

pub use reelin_core::pilotage::*;

/// Calcule les chiffres du pilotage pour la période `p` de l'exercice qui contient `aujourdhui`.
pub fn calculer(s: &Session, base: &Base, aujourdhui: i64, p: u8) -> Chiffres {
    let dossiers = b::projects(s)
        .into_iter()
        .map(|pr| DossierChiffre {
            page: pr.page.r(),
            echeance: pr.due,
            chiffres: b::figures_of(s, pr.page),
            voit_marge: b::sees_margin(s, pr.page),
        })
        .collect();
    let e = Entrees {
        factures: b::invoices(s).into_iter().collect(),
        devis: b::quotes(s).into_iter().collect(),
        achats: b::purchases(s).into_iter().collect(),
        dossiers,
        base,
    };
    reelin_core::pilotage::calculer(&e, aujourdhui, p)
}

/// Objectifs fictifs de l'exercice en cours, pour le jeu d'essai.
pub fn objectifs_fictifs(b: &mut Base, maintenant: i64) {
    let ex = Exercice::de(
        reelin_socle::screens::commun::today(),
        b.reglages.debut_exercice,
    );
    let mut r = b.reglages.clone();
    for (q, e) in [(1, 3_000_000), (2, 4_500_000), (3, 3_500_000)] {
        r.objectifs.insert(ex.cle(q), e);
    }
    b.enregistrer_reglages(r, maintenant);
}
