//! Reelin : le coût d'une journée interne et le temps validé, côté app (types et calculs dans
//! `reelin_core::couts` et `reelin_core::temps` ; L-12 et L-13).

use crate::app::Session;
use crate::billing as b;
use crate::billing::VersReelin;
use cleis_core::{MemberId, PageId};
use reelin_core::couts::CoutInterne;
use reelin_core::temps::{self, LigneTemps, TempsValide};

const RESERVE: &str = "Réservé aux administrateurs de la facturation";

/// Change le coût moyen ou les membres payés sur facture (un pas de Ctrl+Z).
pub fn changer(s: &mut Session, f: impl FnOnce(&mut CoutInterne)) -> Result<(), String> {
    let mut c = b::cout_interne(s).ok_or(RESERVE)?;
    f(&mut c);
    b::save(s, c, "Coût d'une journée")
}

/// La case « coût moyen d'une journée ».
pub fn commit(s: &mut Session, v: &str) -> Result<(), String> {
    let v = v.trim();
    let jour = if v.is_empty() {
        None
    } else {
        Some(b::parse_cents(v).ok_or_else(|| format!("Montant illisible : {v}"))?)
    };
    changer(s, |c| c.jour = jour.filter(|j| *j > 0))
}

/// Qui peut valider le temps d'une personne sur un dossier : elle-même, le responsable du
/// dossier, les administrateurs.
pub fn peut_valider(s: &Session, page: PageId, m: MemberId) -> bool {
    let moi = b::me(s);
    b::is_admin(s)
        || (moi.is_some()
            && (moi == Some(m)
                || b::projects(s)
                    .iter()
                    .find(|p| p.page == page)
                    .and_then(|p| b::lead_of(s, p))
                    == moi))
}

/// Les personnes d'un dossier, leur temps dans l'agenda et ce qui est validé ; seulement celles
/// dont la personne connectée peut voir le temps.
pub fn lignes(s: &Session, page: PageId) -> Vec<LigneTemps> {
    use crate::billing::VersCleis;
    let mut v = temps::lignes(&b::agenda_de(s, page), &b::temps_de(s, page));
    v.retain(|l| b::sees_time_of(s, l.membre.c()) || b::me(s) == Some(l.membre.c()));
    v
}

/// Valide le temps d'une personne sur un dossier : `total` minutes, réparties entre ses
/// activités comme dans l'agenda.
pub fn valider(s: &mut Session, page: PageId, m: MemberId, total: i64) -> Result<(), String> {
    if !peut_valider(s, page, m) {
        return Err(
            "Seuls la personne, le responsable du dossier et un administrateur valident ce temps"
                .into(),
        );
    }
    let Some(sp) = b::space(s) else {
        return Ok(());
    };
    let agenda = b::agenda_de(s, page);
    let propose = agenda
        .iter()
        .filter(|w| w.member == Some(m.r()))
        .map(|w| w.minutes)
        .sum();
    let v = TempsValide {
        space: sp.r(),
        dossier: page.r(),
        membre: m.r(),
        minutes: temps::repartir(&agenda, m.r(), total),
        propose,
        valide: cleis_core::now(),
        par: b::me(s).r(),
        updated: 0,
    };
    b::save(s, v, "Temps validé")
}
