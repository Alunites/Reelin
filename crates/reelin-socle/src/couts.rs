//! Reelin : coût des personnes par statut, côté app (types et calculs dans
//! `reelin_core::couts`, D-57) (décision privée D-50, maquette du 14/12/2026).
//!
//! Les personnes restent celles de la facturation de Cleis (`Costs.people`, sorte `bcosts`,
//! dans l'espace des administrateurs) : leur coût par jour sert aux marges, et leurs activités
//! sont les métiers qu'elles font. Reelin ajoute, dans le même espace, le statut, la base
//! (cachet, salaire ou facture) et les coefficients employeur ; le coût par jour en est tiré.

use crate::app::Session;
use crate::billing as b;
use crate::billing::VersCleis;
use reelin_core::facturation::Costs;

pub use reelin_core::couts::*;

pub fn couts(s: &Session) -> CoutsPersonnes {
    b::couts_personnes(s)
}

/// Enregistre les bases et les coefficients, et les coûts par jour qui en découlent.
pub fn enregistrer(s: &mut Session, c: CoutsPersonnes, quoi: &str) -> Result<(), String> {
    let Some(mut costs) = b::costs(s) else {
        return Err("Réservé aux administrateurs de la facturation".into());
    };
    appliquer(&c, &mut costs);
    b::save_all(
        s,
        |s, ws| {
            ws.push(b::was::<Costs>(s, "main", costs.space.c()));
            b::write(s, costs)?;
            ws.push(b::was::<CoutsPersonnes>(s, "main", c.space.c()));
            b::write(s, c)
        },
        quoi,
    )
}

fn centimes(v: &str) -> Result<Option<i64>, String> {
    let v = v.trim();
    if v.is_empty() {
        return Ok(None);
    }
    b::parse_cents(v)
        .map(Some)
        .ok_or_else(|| format!("Montant illisible : {v}"))
}

/// Une case de la page modifiée : `pc.<personne>.<champ>` ou `coef.<rang du statut>`.
pub fn commit_personne(s: &mut Session, id: &str, champ: &str, v: &str) -> Result<(), String> {
    match champ {
        "base" => {
            let mut c = couts(s);
            c.base_mut(id).montant = centimes(v)?;
            enregistrer(s, c, "Coût des personnes")
        }
        "nom" => {
            let v = v.trim();
            let Some(mut costs) = b::costs(s) else {
                return Ok(());
            };
            let Some(p) = costs.people.iter_mut().find(|p| p.id == id) else {
                return Ok(());
            };
            if v.is_empty() || p.name == v {
                return Ok(());
            }
            p.name = v.to_owned();
            b::save(s, costs, v)
        }
        _ => Ok(()),
    }
}

pub fn commit_coef(s: &mut Session, rang: usize, v: &str) -> Result<(), String> {
    let Some(st) = Statut::TOUS.get(rang).copied() else {
        return Ok(());
    };
    let centiemes = lire_coef(v).ok_or_else(|| format!("Coefficient illisible : {v}"))?;
    let mut c = couts(s);
    poser_coef(&mut c, st, centiemes, cleis_core::now().div_euclid(86_400));
    enregistrer(s, c, "Coefficients employeur")
}
