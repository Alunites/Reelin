//! Les anciens dossiers dans le coffre (`reelin_core::anciens`) : leur lecture, gardée tant que
//! les tranches ne changent pas, et la reprise d'un export.

use crate::app::Session;
use crate::billing::{self as b, VersReelin};
use reelin_core::anciens::{
    self as moteur, Ancien, Erreur, Lecture, Plan, Resume, Sommes, Tranche,
};
use reelin_core::droits::Droit;
use std::collections::BTreeMap;
use std::sync::Arc;

/// Rang, date et taille de chaque tranche : ce qui dit si elles ont changé.
type Signature = Vec<(u32, i64, usize)>;

#[derive(Clone, Default)]
pub struct Lus {
    signature: Signature,
    dossiers: Arc<Vec<Ancien>>,
    resumes: Arc<Vec<Resume>>,
}

/// Une tranche par rang : la dernière écrite, si deux postes ont repris l'export en même temps.
fn tranches(s: &Session) -> impl Iterator<Item = &Tranche> {
    let ici = b::space(s).map(|x| x.r());
    let mut v: BTreeMap<u32, &Tranche> = BTreeMap::new();
    for t in (s.billing.anciens.iter()).filter(|t| Some(t.space) == ici) {
        let garde = v.entry(t.rang).or_insert(t);
        if (t.updated, t.id.as_str()) > (garde.updated, garde.id.as_str()) {
            *garde = t;
        }
    }
    v.into_values()
}

fn signature(s: &Session) -> Signature {
    tranches(s)
        .map(|t| (t.rang, t.updated, t.contenu.len()))
        .collect()
}

/// Les anciens dossiers que la personne voit, par numéro. Aucun n'a de marque : qui est limité à
/// des marques ou à des dossiers n'en voit pas.
pub fn anciens(s: &Session) -> Arc<Vec<Ancien>> {
    if voit(s) {
        lus(s).dossiers
    } else {
        Default::default()
    }
}

/// Les mêmes, réduits à ce que lit le Pilotage.
pub fn resumes(s: &Session) -> Arc<Vec<Resume>> {
    if voit(s) {
        lus(s).resumes
    } else {
        Default::default()
    }
}

/// Le plus haut numéro repris, vu ou non par la personne : les nouveaux dossiers le suivent.
pub fn plus_haut_numero(s: &Session) -> Option<u32> {
    lus(s).dossiers.last().map(|d| d.numero)
}

fn lus(s: &Session) -> Lus {
    let signature = signature(s);
    let mut lus = s.billing.anciens_lus.borrow_mut();
    if lus.signature != signature {
        let mut v: Vec<Ancien> = tranches(s).filter_map(Tranche::ouvrir).flatten().collect();
        v.sort_by_key(|d| d.numero);
        *lus = Lus {
            signature,
            resumes: Arc::new(v.iter().map(Resume::de).collect()),
            dossiers: Arc::new(v),
        };
    }
    lus.clone()
}

pub fn voit(s: &Session) -> bool {
    b::peut(s, Droit::VoirDossiers) && !b::limite(s)
}

pub fn voit_couts(s: &Session) -> bool {
    b::peut(s, Droit::Marges) || b::peut(s, Droit::MargesAnciens)
}

pub fn reprend(s: &Session) -> bool {
    b::peut(s, Droit::Facturer) && !b::limite(s)
}

/// Un export lu et comparé, pas encore écrit.
#[derive(Clone, Debug)]
pub struct Reprise {
    pub fichier: String,
    pub plan: Plan,
    pub erreurs: Vec<Erreur>,
    pub dates_etranges: Vec<usize>,
    pub divergents: Vec<u32>,
    pub lignes: usize,
    pub dossiers: usize,
    pub ouverts: usize,
    pub trous: Vec<(u32, usize)>,
    /// Les totaux du fichier, par exercice.
    pub totaux: BTreeMap<i64, Sommes>,
    /// Le compte rendu sans données.
    pub rapport: String,
    a_ecrire: Vec<Tranche>,
    /// L'historique auquel le fichier a été comparé.
    vu: Signature,
    debut: u32,
}

/// Ce que la lecture attend de la session, pour se faire à côté de l'écran.
pub struct Demande {
    deja: Vec<Tranche>,
    vu: Signature,
    espace: cleis_core::SpaceId,
    debut: u32,
    jour: i64,
}

pub fn demander(s: &Session) -> Option<Demande> {
    Some(Demande {
        deja: tranches(s).cloned().collect(),
        vu: signature(s),
        espace: b::space(s)?,
        debut: crate::reelin::debut_exercice(),
        jour: crate::screens::commun::today(),
    })
}

/// Lit le fichier et prépare tout ce que l'import écrira. N'écrit rien.
pub fn preparer(d: Demande, chemin: &std::path::Path) -> Result<Reprise, String> {
    let octets = std::fs::read(chemin).map_err(|e| format!("Fichier illisible : {e}"))?;
    let texte = String::from_utf8(octets)
        .map_err(|_| "Ce fichier n'est pas l'export de l'ancien logiciel.".to_owned())?;
    let mut avant = vec![];
    for t in &d.deja {
        // Une tranche qui ne s'ouvre pas passerait pour absente, et serait remplacée.
        avant.extend(
            t.ouvrir()
                .ok_or("L'historique vient d'une version plus récente : mettez Reelin à jour")?,
        );
    }
    let mut l = moteur::lire(&texte, d.jour)?;
    let (plan, apres) = moteur::comparer(&avant, l.dossiers.clone());
    let deja: Vec<&Tranche> = d.deja.iter().collect();
    let rapport = moteur::rapport(&l, &plan);
    let totaux = moteur::par_exercice(&l.dossiers, d.debut);
    let ouverts = l.dossiers.iter().filter(|x| !x.archive).count();
    let trous = moteur::trous(&l.dossiers);
    let dossiers = std::mem::take(&mut l.dossiers).len();
    let Lecture {
        lignes,
        erreurs,
        dates_etranges,
        divergents,
        ..
    } = l;
    Ok(Reprise {
        fichier: chemin
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
        a_ecrire: moteur::ranger(&apres, &deja, d.espace.r(), reelin_core::new_id),
        plan,
        erreurs,
        dates_etranges,
        divergents,
        lignes,
        dossiers,
        ouverts,
        trous,
        totaux,
        rapport,
        vu: d.vu,
        debut: d.debut,
    })
}

/// Écrit l'export en un seul pas de Ctrl+Z, puis relit et refait les totaux.
pub fn ecrire(s: &mut Session, r: Reprise) -> Result<String, String> {
    b::exiger(s, &[Droit::Facturer])?;
    if !r.erreurs.is_empty() {
        return Err("Des lignes ne se lisent pas : rien n'est importé".into());
    }
    if signature(s) != r.vu {
        return Err("L'historique a changé depuis : relisez le fichier".into());
    }
    b::save_all(
        s,
        |s, ws| r.a_ecrire.into_iter().try_for_each(|t| b::also(s, ws, t)),
        "Import des anciens dossiers",
    )?;
    // Les dossiers absents du fichier restent dans l'historique : hors de la comparaison.
    let absents: std::collections::BTreeSet<u32> = r.plan.disparus.iter().copied().collect();
    let relus: Vec<Ancien> = anciens(s)
        .iter()
        .filter(|d| !absents.contains(&d.numero))
        .cloned()
        .collect();
    if relus.len() != r.dossiers || moteur::par_exercice(&relus, r.debut) != r.totaux {
        return Err("Les totaux relus ne sont pas ceux du fichier : annulez avec Ctrl+Z".into());
    }
    Ok(format!(
        "{} dossiers dans l'historique, totaux égaux à ceux du fichier",
        r.dossiers + absents.len()
    ))
}
