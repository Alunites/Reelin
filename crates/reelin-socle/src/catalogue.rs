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

/// L'activité est-elle employée par une pièce ?
pub fn utilisee(s: &Session, id: &str) -> bool {
    reelin_core::catalogue::utilisee(id, b::quotes(s), b::invoices(s), b::purchases(s))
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

/// Un montant saisi, en centimes ; vide : aucun.
fn montant(v: &str) -> Result<Option<i64>, String> {
    let v = v.trim();
    if v.is_empty() {
        return Ok(None);
    }
    b::parse_cents(v)
        .map(Some)
        .ok_or_else(|| format!("Montant illisible : {v}"))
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
            changer_prix(s, id, u, montant(v)?)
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
        "code" | "texte" | "cout" | "plancher" | "plafond" | "nom_en" | "texte_en" => {
            let mut c = catalogue(s);
            let f = c.fiche_mut(id);
            match champ {
                // D-74 : le code ne se saisit pas.
                "code" => {}
                "texte" => f.texte = v.to_owned(),
                "nom_en" => f.nom_en = v.to_owned(),
                "texte_en" => f.texte_en = v.to_owned(),
                "plancher" => f.plancher = montant(v)?,
                "plafond" => f.plafond = montant(v)?,
                _ => f.cout = montant(v)?,
            }
            if let (Some(bas), Some(haut)) = (f.plancher, f.plafond)
                && bas > haut
            {
                return Err("Le prix le plus bas dépasse le plus haut".into());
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

/// Une option d'une activité changée dans sa case (`cato.<activité>.<rang>.<champ>`, L-09).
pub fn commit_option(
    s: &mut Session,
    id: &str,
    rang: usize,
    champ: &str,
    v: &str,
) -> Result<(), String> {
    let mut c = catalogue(s);
    let f = c.fiche_mut(id);
    let v = v.trim();
    if champ == "nom"
        && f.options
            .iter()
            .enumerate()
            .any(|(i, o)| i != rang && o.nom == v)
    {
        return Err(format!("Une option s'appelle déjà « {v} »"));
    }
    let Some(o) = f.options.get_mut(rang) else {
        return Ok(());
    };
    match champ {
        "nom" if !v.is_empty() => o.nom = v.to_owned(),
        "prix" => o.prix = montant(v)?.unwrap_or(0),
        "cout" => o.cout = montant(v)?,
        _ => return Ok(()),
    }
    enregistrer(s, c, "Options d'une activité")
}

/// Change les options d'une activité (ajout, retrait, barème kilométrique).
pub fn changer_options(
    s: &mut Session,
    id: &str,
    f: impl FnOnce(&mut Vec<OptionPrix>),
) -> Result<(), String> {
    let mut c = catalogue(s);
    f(&mut c.fiche_mut(id).options);
    enregistrer(s, c, "Options d'une activité")
}

/// Une case d'un accord-cadre (D-69) : `prix`, `du`, `au`.
pub fn commit_accord(
    s: &mut Session,
    id: &str,
    rang: usize,
    champ: &str,
    v: &str,
) -> Result<(), String> {
    let v = v.trim();
    let mut c = catalogue(s);
    let Some(a) = c.fiche_mut(id).accords.get_mut(rang) else {
        return Ok(());
    };
    let jour = || {
        if v.is_empty() {
            Ok(None)
        } else {
            crate::screens::billing::lire_jour(v)
                .map(Some)
                .ok_or_else(|| format!("Date illisible : {v}"))
        }
    };
    match champ {
        "prix" => a.prix = montant(v)?.unwrap_or(0),
        "du" => a.du = jour()?,
        "au" => a.au = jour()?,
        _ => return Ok(()),
    }
    if let (Some(du), Some(au)) = (a.du, a.au)
        && au < du
    {
        return Err("La fin de l'accord est avant son début".into());
    }
    enregistrer(s, c, "Accord-cadre")
}

/// Change les accords-cadres d'une activité.
pub fn changer_accords(
    s: &mut Session,
    id: &str,
    f: impl FnOnce(&mut Vec<PrixAccord>),
) -> Result<(), String> {
    let mut c = catalogue(s);
    f(&mut c.fiche_mut(id).accords);
    enregistrer(s, c, "Accord-cadre")
}

/// Un nom d'option libre : « Option 1 », « Option 2 »…
pub fn nom_option(options: &[OptionPrix]) -> String {
    (1..)
        .map(|n| format!("Option {n}"))
        .find(|n| options.iter().all(|o| o.nom != *n))
        .unwrap_or_default()
}

/// Les réglages de marge (`marge.<dossier>`, `marge.defaut`, `marge.remise` ; L-05, L-12).
pub fn commit_marge(s: &mut Session, quoi: &str, v: &str) -> Result<(), String> {
    let v = v.trim();
    let bp = if v.is_empty() {
        None
    } else {
        Some(b::parse_pct(v).ok_or_else(|| format!("Un pour cent, de 0 à 100 : {v}"))?)
    };
    let pct = bp.map(|p| (p + 50) / 100);
    let mut c = catalogue(s);
    match quoi {
        "defaut" => c.part_defaut = pct,
        "remise" => c.remise_max = bp,
        id => {
            let Some(d) = c.dossiers.iter_mut().find(|d| d.id == id) else {
                return Ok(());
            };
            d.part = pct;
        }
    }
    enregistrer(s, c, "Coûts et marges")
}
