//! Reelin : le catalogue des activités, côté app (les types et les calculs sont dans
//! `reelin_core::catalogue`, D-57) (D-43, navigation B de D-44, maquettes du 13/12/2026).
//!
//! Les activités elles-mêmes restent celles de la facturation (`Rates`, sorte `brates`) : un devis
//! copie leur prix et garde leur identifiant. Ce que la facturation n'a pas (dossiers, code, coût,
//! texte du devis, marques, archivage, historique des prix) est rangé à côté, dans une fiche par
//! espace de facturation : sorte `r.catalog`, clé `main`, annulable par Ctrl+Z comme le reste.

use crate::app::Session;
use crate::billing as b;
use crate::billing::{VersCleis, VersReelin};
use reelin_core::facturation::{Rates, Unit};

pub use reelin_core::catalogue::*;

/// Le catalogue de l'organisation montrée (vide s'il n'existe pas encore).
pub fn catalogue(s: &Session) -> Catalogue {
    let sp = b::space(s);
    s.billing
        .catalogue
        .iter()
        .find(|c| Some(c.space) == sp.r())
        .cloned()
        .unwrap_or_else(|| Catalogue {
            space: sp.unwrap_or_default().r(),
            ..Default::default()
        })
}

/// Le nom de la personne connectée, pour l'historique des prix.
pub fn qui(s: &Session) -> String {
    b::me(s).map(|m| b::member(s, m).0).unwrap_or_default()
}

/// L'activité est-elle employée par une pièce ou une personne ?
pub fn utilisee(s: &Session, id: &str) -> bool {
    reelin_core::catalogue::utilisee(
        id,
        b::quotes(s),
        b::invoices(s),
        b::purchases(s),
        b::costs(s).as_ref(),
    )
}

/// Les devis encore ouverts qui contiennent l'activité.
pub fn devis_en_cours(s: &Session, id: &str) -> usize {
    reelin_core::catalogue::devis_en_cours(id, b::quotes(s))
}

/// Un prix changé dans le catalogue : l'activité et son historique, en un seul Ctrl+Z.
pub fn changer_prix(
    s: &mut Session,
    id: &str,
    unite: Option<Unit>,
    v: Option<i64>,
) -> Result<(), String> {
    let mut r = b::rates(s);
    let mut c = catalogue(s);
    let qui = qui(s);
    let Some((nom, change)) =
        reelin_core::catalogue::changer_prix(&mut r, &mut c, id, unite, v, cleis_core::now(), &qui)
    else {
        return Ok(());
    };
    if !change {
        return b::save(s, r, &nom);
    }
    b::save_all(
        s,
        |s, ws| {
            ws.push(b::was::<Rates>(s, "main", r.space.c()));
            b::write(s, r)?;
            ws.push(b::was::<Catalogue>(s, "main", c.space.c()));
            b::write(s, c)
        },
        &nom,
    )
}

/// Hausse ou baisse des prix d'une sélection, en pour cent (arrondi à l'euro).
pub fn ajuster(s: &mut Session, ids: &[String], pct: i64) -> Result<(), String> {
    let mut r = b::rates(s);
    let mut c = catalogue(s);
    let qui = qui(s);
    reelin_core::catalogue::ajuster(&mut r, &mut c, ids, pct, cleis_core::now(), &qui);
    let what = format!("{} activités", ids.len());
    b::save_all(
        s,
        |s, ws| {
            ws.push(b::was::<Rates>(s, "main", r.space.c()));
            b::write(s, r)?;
            ws.push(b::was::<Catalogue>(s, "main", c.space.c()));
            b::write(s, c)
        },
        &what,
    )
}

/// Enregistre le catalogue (un pas de Ctrl+Z).
pub fn enregistrer(s: &mut Session, c: Catalogue, what: &str) -> Result<(), String> {
    b::save(s, c, what)
}

/// Un champ du catalogue changé dans sa case (`cat.<id>.<champ>`, `catd.<id>.nom`).
pub fn commit(s: &mut Session, id: &str, champ: &str, v: &str) -> Result<(), String> {
    let v = v.trim();
    match champ {
        "prix" | "day" | "hour" | "flat" => {
            let u = match champ {
                "day" => Some(Unit::Day),
                "hour" => Some(Unit::Hour),
                "flat" => Some(Unit::Flat),
                _ => None,
            };
            let p = if v.is_empty() {
                None
            } else {
                Some(b::parse_cents(v).ok_or_else(|| format!("Montant illisible : {v}"))?)
            };
            changer_prix(s, id, u, p)
        }
        "nom" | "section" => {
            let mut r = b::rates(s);
            let Some(a) = r.activities.iter_mut().find(|a| a.id == id) else {
                return Ok(());
            };
            if champ == "nom" {
                if v.is_empty() {
                    return Ok(());
                }
                a.name = v.to_owned();
            } else {
                a.section = v.to_owned();
            }
            let n = a.name.clone();
            b::save(s, r, &n)
        }
        "code" | "texte" | "cout" | "nom_en" | "texte_en" => {
            let mut c = catalogue(s);
            let f = c.fiche_mut(id);
            match champ {
                // D-74 : le code ne se saisit pas.
                "code" => {}
                "texte" => f.texte = v.to_owned(),
                "nom_en" => f.nom_en = v.to_owned(),
                "texte_en" => f.texte_en = v.to_owned(),
                _ => {
                    f.cout = if v.is_empty() {
                        None
                    } else {
                        Some(b::parse_cents(v).ok_or_else(|| format!("Montant illisible : {v}"))?)
                    }
                }
            }
            enregistrer(s, c, "Catalogue")
        }
        _ => Ok(()),
    }
}

/// D-74 : donne un code aux activités qui n'en ont pas (un pas de Ctrl+Z).
pub fn donner_codes(s: &mut Session) -> Result<usize, String> {
    let r = b::rates(s);
    let mut c = catalogue(s);
    let n = c.donner_codes(&r);
    if n > 0 {
        enregistrer(s, c, "Codes des activités")?;
    }
    Ok(n)
}

/// Le nom d'un dossier changé dans sa case.
pub fn commit_dossier(s: &mut Session, id: &str, v: &str) -> Result<(), String> {
    let v = v.trim();
    if v.is_empty() {
        return Ok(());
    }
    let mut c = catalogue(s);
    let Some(d) = c.dossiers.iter_mut().find(|d| d.id == id) else {
        return Ok(());
    };
    d.nom = v.to_owned();
    enregistrer(s, c, v)
}
