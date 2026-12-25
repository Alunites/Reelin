//! Export et import du catalogue d'activités (D-75, maquettes « CatalogueExport » et
//! « CatalogueImport » validées le 21/12/2026).
//!
//! Deux formats : le JSON, complet et fidèle, pour passer d'une entreprise à l'autre (bac à sable
//! vers la vraie) puis pour les mises à jour ; l'Excel ou le CSV, à plat, une ligne par activité,
//! pour retoucher les prix à la main puis réimporter (L-03). La lecture et l'écriture des
//! fichiers sont faites par l'app ; ici, seulement le contenu, le plan de l'import et son
//! application.
//!
//! Règles de l'import : une activité est retrouvée par son code (D-74) ; l'import montre les
//! ajouts, les modifications et les inchangées avant d'écrire, ne supprime rien, retrouve les
//! dossiers par leur chemin (et crée ceux qui manquent), tient l'historique des prix. Un code
//! n'est jamais créé à la main (L-02) : dans un fichier Excel ou CSV, un code inconnu est refusé
//! (case vide : nouvelle activité, code donné par Reelin) ; dans un JSON exporté par Reelin, un
//! code inconnu et libre est gardé, pour que les mises à jour suivantes le retrouvent.

use crate::catalogue::{
    Catalogue, DossierCat, Fiche, OptionPrix, Prix, code_valide, marge, normaliser_chemin, prix,
};
use crate::facturation::{Activity, Rates, Unit};
use serde::{Deserialize, Serialize};

type Timestamp = i64;

/// Repère du format, en tête du JSON.
pub const FORMAT: &str = "reelin-catalogue";
pub const VERSION: u32 = 1;

/// Le contenu d'un fichier JSON du catalogue.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Echange {
    pub format: String,
    pub version: u32,
    /// L'entreprise d'où il vient (« Bac à sable »).
    pub origine: String,
    pub quand: Timestamp,
    /// Les chemins des dossiers, dans l'ordre du catalogue (« Tournage », « Tournage › Équipe »),
    /// pour recréer aussi les dossiers vides.
    pub dossiers: Vec<String>,
    pub activites: Vec<ActiviteEchange>,
}

/// Une activité dans un fichier : ce qui se partage d'une entreprise à l'autre (jamais
/// l'identifiant, propre à chaque entreprise).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ActiviteEchange {
    pub code: String,
    /// Chemin du dossier ; vide : sans dossier.
    pub dossier: String,
    pub nom: String,
    pub unite: Unit,
    pub jour: Option<i64>,
    pub heure: Option<i64>,
    pub forfait: Option<i64>,
    /// Coût objectif par unité vendue (D-73).
    pub cout: Option<i64>,
    pub texte: String,
    pub nom_en: String,
    pub texte_en: String,
    pub marques: Vec<String>,
    pub icone: Option<String>,
    pub archivee: bool,
    /// Prix encadré et options (L-07, L-09). Absents d'un fichier : ceux du catalogue restent.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plancher: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plafond: Option<i64>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<OptionPrix>,
    /// Sa place dans son dossier, si l'ordre a été rangé à la main. Reprise pour une activité
    /// ajoutée ; l'ordre d'un catalogue déjà en place ne change pas.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rang: Option<u32>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub historique: Vec<Prix>,
}

impl ActiviteEchange {
    /// Le prix de son unité.
    pub fn prix(&self) -> Option<i64> {
        match self.unite {
            Unit::Day => self.jour,
            Unit::Hour => self.heure,
            Unit::Flat => self.forfait.or(self.jour),
        }
    }
}

/// Ce qu'on exporte (maquette « CatalogueExport »).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Choix {
    /// Seulement ce dossier et ses sous-dossiers.
    pub dossier: Option<String>,
    pub archivees: bool,
    pub historique: bool,
}

/// Le contenu exporté, dans l'ordre du catalogue (dossier par dossier, puis sans dossier).
pub fn exporter(
    r: &Rates,
    c: &Catalogue,
    choix: &Choix,
    origine: &str,
    quand: Timestamp,
) -> Echange {
    let gardes: Option<Vec<String>> = choix.dossier.as_deref().map(|d| c.sous_arbre(d));
    let dans = |d: Option<&str>| match &gardes {
        None => true,
        Some(g) => d.is_some_and(|d| g.iter().any(|x| x == d)),
    };
    let ordre: Vec<Option<String>> = c
        .arbre()
        .iter()
        .map(|(d, _)| Some(d.id.clone()))
        .chain([None])
        .collect();
    let mut rangees: Vec<&Activity> = r.activities.iter().collect();
    c.ordonner(&mut rangees);
    let mut activites = vec![];
    for d in &ordre {
        if !dans(d.as_deref()) {
            continue;
        }
        for &a in &rangees {
            let f = c.fiche(&a.id);
            let dossier = f.and_then(|f| f.dossier.clone());
            // Un dossier disparu compte comme sans dossier.
            let dossier = dossier.filter(|x| c.dossier(x).is_some());
            if &dossier != d {
                continue;
            }
            let archivee = f.is_some_and(|f| f.archivee);
            if archivee && !choix.archivees {
                continue;
            }
            activites.push(activite(a, f, c, choix.historique));
        }
    }
    Echange {
        format: FORMAT.into(),
        version: VERSION,
        origine: origine.into(),
        quand,
        dossiers: c
            .arbre()
            .iter()
            .filter(|(d, _)| dans(Some(&d.id)))
            .map(|(d, _)| c.chemin(Some(&d.id)))
            .collect(),
        activites,
    }
}

fn activite(a: &Activity, f: Option<&Fiche>, c: &Catalogue, historique: bool) -> ActiviteEchange {
    let f = f.cloned().unwrap_or_default();
    ActiviteEchange {
        code: f.code.clone(),
        dossier: c.chemin(f.dossier.as_deref()),
        nom: a.name.clone(),
        unite: a.unit,
        jour: a.day,
        heure: a.hour,
        forfait: a.flat,
        cout: f.cout,
        texte: f.texte,
        nom_en: f.nom_en,
        texte_en: f.texte_en,
        marques: f.marques,
        icone: a.icon.clone(),
        archivee: f.archivee,
        plancher: f.plancher,
        plafond: f.plafond,
        options: f.options,
        rang: f.rang,
        historique: if historique { f.historique } else { vec![] },
    }
}

/// Les colonnes de l'Excel et du CSV, que l'import relit.
pub const COLONNES: [&str; 8] = [
    "Code",
    "Dossier",
    "Nom",
    "Unité",
    "Prix HT",
    "Coût objectif",
    "Nom EN",
    "Texte du devis",
];

/// Une ligne de tableau par activité (montants en euros, « 750,00 »).
pub fn tableau(e: &Echange) -> Vec<[String; 8]> {
    e.activites
        .iter()
        .map(|a| {
            [
                a.code.clone(),
                a.dossier.clone(),
                a.nom.clone(),
                unite_texte(a.unite).into(),
                a.prix().map(euros).unwrap_or_default(),
                a.cout.map(euros).unwrap_or_default(),
                a.nom_en.clone(),
                a.texte.clone(),
            ]
        })
        .collect()
}

pub fn unite_texte(u: Unit) -> &'static str {
    match u {
        Unit::Day => "Jour",
        Unit::Hour => "Heure",
        Unit::Flat => "Forfait",
    }
}

fn unite_lue(s: &str) -> Option<Unit> {
    match crate::texte::fold(s.trim()).as_str() {
        "jour" | "jours" | "j" | "day" => Some(Unit::Day),
        "heure" | "heures" | "h" | "hour" => Some(Unit::Hour),
        "forfait" | "flat" => Some(Unit::Flat),
        _ => None,
    }
}

/// 75000 : « 750,00 ».
pub fn euros(c: i64) -> String {
    let s = if c < 0 { "-" } else { "" };
    let c = c.abs();
    format!("{s}{},{:02}", c / 100, c % 100)
}

/// « 750 », « 750,5 », « 1 250,00 € », « 750.00 » : en centimes.
pub fn centimes(s: &str) -> Option<i64> {
    let t: String = s
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '€' && *c != '\u{a0}' && *c != '\u{202f}')
        .collect();
    if t.is_empty() {
        return None;
    }
    let t = t.replace(',', ".");
    let (neg, t) = match t.strip_prefix('-') {
        Some(x) => (true, x.to_owned()),
        None => (false, t),
    };
    let (e, d) = t.split_once('.').unwrap_or((&t, ""));
    if e.is_empty() && d.is_empty() || !e.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    if !d.chars().all(|c| c.is_ascii_digit()) || d.len() > 2 {
        // Excel peut rendre 750.0000001 : arrondi au centime.
        let f: f64 = t.parse().ok()?;
        let v = (f * 100.).round() as i64;
        return Some(if neg { -v } else { v });
    }
    let e: i64 = if e.is_empty() { 0 } else { e.parse().ok()? };
    let d: i64 = match d.len() {
        0 => 0,
        1 => d.parse::<i64>().ok()? * 10,
        _ => d.parse().ok()?,
    };
    let v = e * 100 + d;
    Some(if neg { -v } else { v })
}

/// Une ligne de tableau relue : l'activité, ou la raison du refus.
pub type LigneLue = Result<ActiviteEchange, String>;

/// Relit un tableau (première ligne : les titres, dans n'importe quel ordre ; « Code » et
/// « Nom » au moins). Les lignes vides sont sautées.
pub fn depuis_tableau(lignes: &[Vec<String>]) -> Result<Vec<(usize, LigneLue)>, String> {
    let Some(titres) = lignes.first() else {
        return Err("Le fichier est vide.".into());
    };
    let col = |nom: &str| {
        let n = crate::texte::fold(nom);
        titres
            .iter()
            .position(|t| crate::texte::fold(t.trim()) == n)
    };
    let (Some(c_code), Some(c_nom)) = (col("Code"), col("Nom")) else {
        return Err("Colonnes « Code » et « Nom » introuvables sur la première ligne.".into());
    };
    let c_dossier = col("Dossier");
    let c_unite = col("Unité");
    let c_prix = col("Prix HT");
    let c_cout = col("Coût objectif").or_else(|| col("Coût"));
    let c_nom_en = col("Nom EN");
    let c_texte = col("Texte du devis");
    let mut v = vec![];
    for (i, l) in lignes.iter().enumerate().skip(1) {
        let cel = |c: Option<usize>| c.and_then(|c| l.get(c)).map(|x| x.trim().to_owned());
        if l.iter().all(|x| x.trim().is_empty()) {
            continue;
        }
        let n = i + 1;
        let nom = cel(Some(c_nom)).unwrap_or_default();
        let resume = || {
            let mut r = vec![];
            if !nom.is_empty() {
                r.push(nom.clone());
            }
            if let Some(p) = cel(c_prix).filter(|p| !p.is_empty()) {
                r.push(format!("{p} €"));
            }
            r.join(", ")
        };
        if nom.is_empty() {
            v.push((n, Err("nom vide".into())));
            continue;
        }
        let unite = match cel(c_unite).filter(|u| !u.is_empty()) {
            None => Unit::Day,
            Some(u) => match unite_lue(&u) {
                Some(u) => u,
                None => {
                    v.push((n, Err(format!("unité « {u} » inconnue (« {} »)", resume()))));
                    continue;
                }
            },
        };
        let montant = |c: Option<usize>| -> Result<Option<i64>, String> {
            match cel(c).filter(|x| !x.is_empty()) {
                None => Ok(None),
                Some(x) => centimes(&x)
                    .map(Some)
                    .ok_or_else(|| format!("montant « {x} » illisible")),
            }
        };
        let (p, cout) = match (montant(c_prix), montant(c_cout)) {
            (Ok(p), Ok(c)) => (p, c),
            (Err(e), _) | (_, Err(e)) => {
                v.push((n, Err(e)));
                continue;
            }
        };
        let mut a = ActiviteEchange {
            code: cel(Some(c_code)).unwrap_or_default().to_uppercase(),
            dossier: normaliser_chemin(&cel(c_dossier).unwrap_or_default()),
            nom,
            unite,
            cout,
            nom_en: cel(c_nom_en).unwrap_or_default(),
            texte: cel(c_texte).unwrap_or_default(),
            ..Default::default()
        };
        match unite {
            Unit::Day => a.jour = p,
            Unit::Hour => a.heure = p,
            Unit::Flat => a.forfait = p,
        }
        v.push((n, Ok(a)));
    }
    Ok(v)
}

/// D'où vient le fichier : un JSON exporté par Reelin garde ses codes ; un tableau, non (L-02).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Json,
    Tableau,
}

/// Ce qu'une activité du fichier changerait.
#[derive(Clone, Debug, PartialEq)]
pub enum Changement {
    /// Prix de l'unité : avant, après (centimes).
    Prix(Option<i64>, Option<i64>),
    Cout(Option<i64>, Option<i64>),
    Nom(String, String),
    /// Chemins du dossier.
    Dossier(String, String),
    Unite(Unit, Unit),
    Texte,
    Anglais,
    Marques,
    /// Fourchette du prix encadré.
    Fourchette,
    Options,
    Archivee(bool),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Sorte {
    Ajout,
    Modification(Vec<Changement>),
    Inchangee,
    /// La raison.
    Refusee(String),
}

/// Une ligne du plan de l'import.
#[derive(Clone, Debug, PartialEq)]
pub struct LignePlan {
    /// Ligne du tableau (ou rang dans le JSON), à partir de 1.
    pub ligne: usize,
    pub sorte: Sorte,
    pub source: ActiviteEchange,
    /// L'activité retrouvée.
    pub id: Option<String>,
    /// Le code qu'elle aura (repris, ou donné par Reelin à l'import).
    pub code: String,
    /// Cochée au départ (une activité vendue sous son coût objectif ne l'est pas).
    pub cochee: bool,
    pub sous_le_cout: bool,
}

/// Le plan de l'import, montré avant d'écrire (maquette « CatalogueImport »).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plan {
    pub lignes: Vec<LignePlan>,
    /// Activités du catalogue absentes du fichier : gardées.
    pub absentes: usize,
    /// Chemins des dossiers à créer.
    pub nouveaux_dossiers: Vec<String>,
}

impl Plan {
    pub fn compte(&self, f: impl Fn(&Sorte) -> bool) -> usize {
        self.lignes.iter().filter(|l| f(&l.sorte)).count()
    }
}

/// Compare le fichier au catalogue, sans rien écrire.
pub fn planifier(
    r: &Rates,
    c: &Catalogue,
    activites: &[(usize, LigneLue)],
    dossiers: &[String],
    source: Source,
) -> Plan {
    let mut plan = Plan::default();
    // Les codes du fichier déjà pris par une ligne précédente.
    let mut vus = std::collections::BTreeSet::new();
    // Les codes à donner aux ajouts : un catalogue de travail où ils sont notés au fur et à
    // mesure.
    let mut travail = c.clone();
    // Ceux que le fichier porte plus bas sont pris d'avance : un numéro donné en chemin à une
    // activité sans code ne tombe jamais sur l'un d'eux. Un tableau n'apporte aucun code nouveau.
    for (n, a) in activites {
        if let Ok(a) = a
            && source == Source::Json
            && code_valide(&a.code)
        {
            travail.fiche_mut(&format!("__fichier:{n}")).code = a.code.clone();
        }
    }
    let mut nouveaux: Vec<String> = vec![];
    let mut dossier_de = |chemin: &str, travail: &mut Catalogue| -> Option<String> {
        if chemin.is_empty() {
            return None;
        }
        if let Some(d) = travail.dossier_du_chemin(chemin) {
            return Some(d.id.clone());
        }
        // Un dossier à créer : son parent d'abord (un niveau de sous-dossiers).
        let morceaux: Vec<&str> = chemin.split(" › ").collect();
        let mut parent = None;
        let mut fait = String::new();
        for m in morceaux.iter().take(2) {
            if !fait.is_empty() {
                fait.push_str(" › ");
            }
            fait.push_str(m);
            parent = Some(match travail.dossier_du_chemin(&fait) {
                Some(d) => d.id.clone(),
                None => {
                    let id = format!("__nouveau:{fait}");
                    travail.dossiers.push(DossierCat {
                        id: id.clone(),
                        nom: (*m).to_owned(),
                        parent,
                        part: None,
                    });
                    nouveaux.push(fait.clone());
                    id
                }
            });
        }
        parent
    };
    for ch in dossiers {
        dossier_de(&normaliser_chemin(ch), &mut travail);
    }
    let mut retrouvees = std::collections::BTreeSet::new();
    for (n, lue) in activites {
        let a = match lue {
            Ok(a) => a.clone(),
            Err(e) => {
                plan.lignes.push(LignePlan {
                    ligne: *n,
                    sorte: Sorte::Refusee(e.clone()),
                    source: ActiviteEchange::default(),
                    id: None,
                    code: String::new(),
                    cochee: false,
                    sous_le_cout: false,
                });
                continue;
            }
        };
        let refus = |raison: String, a: ActiviteEchange| LignePlan {
            ligne: *n,
            sorte: Sorte::Refusee(raison),
            code: a.code.clone(),
            source: a,
            id: None,
            cochee: false,
            sous_le_cout: false,
        };
        if !a.code.is_empty() && !vus.insert(a.code.clone()) {
            plan.lignes.push(refus(
                format!("code {} déjà sur une ligne plus haut", a.code),
                a,
            ));
            continue;
        }
        let existante = (!a.code.is_empty())
            .then(|| c.par_code(&a.code))
            .flatten()
            .filter(|f| r.activity(&f.id).is_some())
            .map(|f| f.id.clone());
        let dossier = dossier_de(&a.dossier, &mut travail);
        let sous_le_cout = matches!((a.prix(), a.cout), (Some(p), Some(k)) if p < k);
        match existante {
            Some(id) => {
                let act = r.activity(&id).expect("activité");
                let f = c.fiche(&id).cloned().unwrap_or_default();
                let ch = changements(act, &f, &a, c, source);
                retrouvees.insert(id.clone());
                plan.lignes.push(LignePlan {
                    ligne: *n,
                    sorte: if ch.is_empty() {
                        Sorte::Inchangee
                    } else {
                        Sorte::Modification(ch)
                    },
                    code: a.code.clone(),
                    source: a,
                    id: Some(id),
                    cochee: !sous_le_cout,
                    sous_le_cout,
                });
            }
            None => {
                let code = if a.code.is_empty() {
                    travail.code_suivant(dossier.as_deref())
                } else if source == Source::Json && code_valide(&a.code) {
                    a.code.clone()
                } else if code_valide(&a.code) {
                    plan.lignes.push(refus(
                        format!(
                            "code {} inconnu dans ce catalogue : un code n'est jamais créé à la \
                             main, videz la case pour l'ajouter comme une nouvelle activité",
                            a.code
                        ),
                        a,
                    ));
                    continue;
                } else {
                    plan.lignes.push(refus(
                        format!(
                            "code « {} » qui ne suit pas la règle de Reelin : videz la case pour \
                             l'ajouter comme une nouvelle activité",
                            a.code
                        ),
                        a,
                    ));
                    continue;
                };
                // Le code noté dans le catalogue de travail, pour l'ajout suivant.
                let fid = format!("__ajout:{n}");
                let f = travail.fiche_mut(&fid);
                f.code = code.clone();
                f.dossier = dossier;
                plan.lignes.push(LignePlan {
                    ligne: *n,
                    sorte: Sorte::Ajout,
                    code,
                    source: a,
                    id: None,
                    cochee: !sous_le_cout,
                    sous_le_cout,
                });
            }
        }
    }
    plan.absentes = r
        .activities
        .iter()
        .filter(|a| !retrouvees.contains(&a.id) && !c.archivee(&a.id))
        .count();
    plan.nouveaux_dossiers = nouveaux;
    plan
}

fn changements(
    act: &Activity,
    f: &Fiche,
    a: &ActiviteEchange,
    c: &Catalogue,
    source: Source,
) -> Vec<Changement> {
    let mut v = vec![];
    if act.unit != a.unite {
        v.push(Changement::Unite(act.unit, a.unite));
    }
    let (avant, apres) = (prix(act), a.prix());
    // Un tableau sans prix ne l'efface pas.
    if avant != apres && (source == Source::Json || apres.is_some()) {
        v.push(Changement::Prix(avant, apres));
    }
    if f.cout != a.cout && (source == Source::Json || a.cout.is_some()) {
        v.push(Changement::Cout(f.cout, a.cout));
    }
    if act.name != a.nom {
        v.push(Changement::Nom(act.name.clone(), a.nom.clone()));
    }
    let ici = c.chemin(f.dossier.as_deref());
    if crate::texte::fold(&ici) != crate::texte::fold(&a.dossier)
        && (source == Source::Json || !a.dossier.is_empty())
    {
        v.push(Changement::Dossier(ici, a.dossier.clone()));
    }
    if f.texte != a.texte && (source == Source::Json || !a.texte.is_empty()) {
        v.push(Changement::Texte);
    }
    let en = f.nom_en != a.nom_en && (source == Source::Json || !a.nom_en.is_empty())
        || source == Source::Json && f.texte_en != a.texte_en;
    if en {
        v.push(Changement::Anglais);
    }
    if source == Source::Json {
        if f.marques != a.marques {
            v.push(Changement::Marques);
        }
        if (a.plancher, a.plafond) != (None, None)
            && (a.plancher, a.plafond) != (f.plancher, f.plafond)
        {
            v.push(Changement::Fourchette);
        }
        if !a.options.is_empty() && a.options != f.options {
            v.push(Changement::Options);
        }
        if f.archivee != a.archivee {
            v.push(Changement::Archivee(a.archivee));
        }
    }
    v
}

/// Ce que l'import a fait.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Bilan {
    pub ajouts: usize,
    pub modifications: usize,
    pub dossiers: usize,
}

/// Le dossier d'un chemin, créé au besoin (avec son parent).
fn dossier_cree(
    chemin: &str,
    c: &mut Catalogue,
    bilan: &mut Bilan,
    nouvel_id: &mut dyn FnMut() -> String,
) -> Option<String> {
    if chemin.is_empty() {
        return None;
    }
    let mut parent: Option<String> = None;
    let mut fait = String::new();
    for m in chemin.split(" › ").take(2) {
        if !fait.is_empty() {
            fait.push_str(" › ");
        }
        fait.push_str(m);
        parent = Some(match c.dossier_du_chemin(&fait) {
            Some(d) => d.id.clone(),
            None => {
                let id = nouvel_id();
                c.dossiers.push(DossierCat {
                    id: id.clone(),
                    nom: m.to_owned(),
                    parent,
                    part: None,
                });
                bilan.dossiers += 1;
                id
            }
        });
    }
    parent
}

/// Applique les lignes cochées du plan (`cochees[i]` pour `plan.lignes[i]`). `nouvel_id` donne
/// les identifiants des activités et des dossiers créés.
pub fn appliquer(
    r: &mut Rates,
    c: &mut Catalogue,
    plan: &Plan,
    cochees: &[bool],
    quand: Timestamp,
    qui: &str,
    nouvel_id: &mut dyn FnMut() -> String,
) -> Bilan {
    let mut bilan = Bilan::default();
    for (i, l) in plan.lignes.iter().enumerate() {
        if !cochees.get(i).copied().unwrap_or(false) {
            continue;
        }
        let a = &l.source;
        match (&l.sorte, &l.id) {
            (Sorte::Ajout, _) => {
                let d = dossier_cree(&a.dossier, c, &mut bilan, nouvel_id);
                let id = nouvel_id();
                r.activities.push(Activity {
                    id: id.clone(),
                    name: a.nom.clone(),
                    icon: a.icone.clone(),
                    unit: a.unite,
                    day: a.jour,
                    hour: a.heure,
                    flat: a.forfait,
                    section: String::new(),
                });
                let f = c.fiche_mut(&id);
                f.code = l.code.clone();
                f.dossier = d;
                f.cout = a.cout;
                f.texte = a.texte.clone();
                f.nom_en = a.nom_en.clone();
                f.texte_en = a.texte_en.clone();
                f.marques = a.marques.clone();
                f.archivee = a.archivee;
                f.plancher = a.plancher;
                f.plafond = a.plafond;
                f.options = a.options.clone();
                f.rang = a.rang;
                f.historique = a.historique.clone();
                bilan.ajouts += 1;
            }
            (Sorte::Modification(ch), Some(id)) => {
                for x in ch {
                    match x {
                        Changement::Unite(_, u) => {
                            if let Some(act) = r.activities.iter_mut().find(|y| &y.id == id) {
                                act.unit = *u;
                            }
                        }
                        Changement::Prix(_, p) => {
                            let u = a.unite;
                            crate::catalogue::changer_prix(r, c, id, Some(u), *p, quand, qui);
                        }
                        Changement::Cout(_, k) => c.fiche_mut(id).cout = *k,
                        Changement::Nom(_, n) => {
                            if let Some(act) = r.activities.iter_mut().find(|y| &y.id == id) {
                                act.name = n.clone();
                            }
                        }
                        Changement::Dossier(_, ch) => {
                            let d = dossier_cree(ch, c, &mut bilan, nouvel_id);
                            let f = c.fiche_mut(id);
                            // Sa place était celle de l'ancien dossier.
                            (f.dossier, f.rang) = (d, None);
                        }
                        Changement::Texte => c.fiche_mut(id).texte = a.texte.clone(),
                        Changement::Anglais => {
                            let f = c.fiche_mut(id);
                            if !a.nom_en.is_empty() || f.nom_en != a.nom_en {
                                f.nom_en = a.nom_en.clone();
                            }
                            if !a.texte_en.is_empty() || f.texte_en != a.texte_en {
                                f.texte_en = a.texte_en.clone();
                            }
                        }
                        Changement::Marques => c.fiche_mut(id).marques = a.marques.clone(),
                        Changement::Fourchette => {
                            let f = c.fiche_mut(id);
                            (f.plancher, f.plafond) = (a.plancher, a.plafond);
                        }
                        Changement::Options => c.fiche_mut(id).options = a.options.clone(),
                        Changement::Archivee(b) => c.fiche_mut(id).archivee = *b,
                    }
                }
                bilan.modifications += 1;
            }
            _ => {}
        }
    }
    // Les dossiers vides du JSON.
    for ch in &plan.nouveaux_dossiers {
        dossier_cree(ch, c, &mut bilan, nouvel_id);
    }
    bilan
}

/// La marge d'une ligne du fichier, en pour cent.
pub fn marge_ligne(a: &ActiviteEchange) -> Option<i64> {
    marge(a.prix(), a.cout)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalogue::SouciCode;

    fn catalogue() -> (Rates, Catalogue) {
        let r = Rates {
            activities: vec![
                Activity {
                    id: "chef".into(),
                    name: "Chef opérateur".into(),
                    unit: Unit::Day,
                    day: Some(75_000),
                    ..Default::default()
                },
                Activity {
                    id: "mont".into(),
                    name: "Montage".into(),
                    unit: Unit::Day,
                    day: Some(55_000),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        let mut c = Catalogue {
            dossiers: vec![
                DossierCat {
                    id: "t".into(),
                    nom: "Tournage".into(),
                    parent: None,
                    ..Default::default()
                },
                DossierCat {
                    id: "e".into(),
                    nom: "Équipe".into(),
                    parent: Some("t".into()),
                    ..Default::default()
                },
                DossierCat {
                    id: "p".into(),
                    nom: "Post-production".into(),
                    parent: None,
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        let f = c.fiche_mut("chef");
        f.code = "TOU-001".into();
        f.dossier = Some("e".into());
        f.cout = Some(45_000);
        let f = c.fiche_mut("mont");
        f.code = "POS-001".into();
        f.dossier = Some("p".into());
        (r, c)
    }

    #[test]
    fn export_json_relu_ne_change_rien() {
        let (r, c) = catalogue();
        let e = exporter(&r, &c, &Choix::default(), "Bac à sable", 1);
        assert_eq!(
            e.dossiers,
            ["Tournage", "Tournage › Équipe", "Post-production"]
        );
        assert_eq!(e.activites[0].dossier, "Tournage › Équipe");
        let texte = serde_json::to_string(&e).unwrap();
        let relu: Echange = serde_json::from_str(&texte).unwrap();
        let lues: Vec<_> = relu
            .activites
            .iter()
            .enumerate()
            .map(|(i, a)| (i + 1, Ok(a.clone())))
            .collect();
        let p = planifier(&r, &c, &lues, &relu.dossiers, Source::Json);
        assert_eq!(p.compte(|s| *s == Sorte::Inchangee), 2);
        assert!(p.nouveaux_dossiers.is_empty());
        assert_eq!(p.absentes, 0);
    }

    #[test]
    fn json_vers_une_autre_entreprise_garde_les_codes() {
        let (r, c) = catalogue();
        let e = exporter(&r, &c, &Choix::default(), "Bac à sable", 1);
        let (mut r2, mut c2) = (Rates::default(), Catalogue::default());
        let lues: Vec<_> = e
            .activites
            .iter()
            .enumerate()
            .map(|(i, a)| (i + 1, Ok(a.clone())))
            .collect();
        let p = planifier(&r2, &c2, &lues, &e.dossiers, Source::Json);
        assert_eq!(p.compte(|s| *s == Sorte::Ajout), 2);
        assert_eq!(p.nouveaux_dossiers.len(), 3);
        let mut n = 0;
        let b = appliquer(
            &mut r2,
            &mut c2,
            &p,
            &vec![true; p.lignes.len()],
            2,
            "x",
            &mut || {
                n += 1;
                format!("id{n}")
            },
        );
        assert_eq!(b.ajouts, 2);
        assert_eq!(b.dossiers, 3);
        assert_eq!(c2.dossiers.len(), 3);
        let chef = c2.par_code("TOU-001").unwrap();
        assert_eq!(c2.chemin(chef.dossier.as_deref()), "Tournage › Équipe");
        assert_eq!(chef.cout, Some(45_000));
        // Mise à jour suivante : retrouvée par son code.
        let mut e2 = e.clone();
        e2.activites[0].jour = Some(80_000);
        let lues: Vec<_> = e2
            .activites
            .iter()
            .enumerate()
            .map(|(i, a)| (i + 1, Ok(a.clone())))
            .collect();
        let p = planifier(&r2, &c2, &lues, &e2.dossiers, Source::Json);
        assert_eq!(
            p.lignes[0].sorte,
            Sorte::Modification(vec![Changement::Prix(Some(75_000), Some(80_000))])
        );
        assert_eq!(p.compte(|s| *s == Sorte::Inchangee), 1);
    }

    #[test]
    fn tableau_modifie_ajoute_et_refuse() {
        let (mut r, mut c) = catalogue();
        let e = exporter(&r, &c, &Choix::default(), "Alunites", 1);
        let mut t: Vec<Vec<String>> = vec![COLONNES.iter().map(|s| s.to_string()).collect()];
        t.extend(tableau(&e).into_iter().map(|l| l.to_vec()));
        t[1][4] = "800".into();
        t.push(vec![
            "".into(),
            "Tournage>Matériel".into(),
            "Kit lumière".into(),
            "jour".into(),
            "280".into(),
            "120".into(),
        ]);
        t.push(vec![
            "TOU-099".into(),
            "".into(),
            "Steadicam".into(),
            "".into(),
            "900".into(),
        ]);
        t.push(vec![
            "".into(),
            "".into(),
            "Repas".into(),
            "".into(),
            "25".into(),
            "30".into(),
        ]);
        let lues = depuis_tableau(&t).unwrap();
        let p = planifier(&r, &c, &lues, &[], Source::Tableau);
        assert_eq!(
            p.lignes[0].sorte,
            Sorte::Modification(vec![Changement::Prix(Some(75_000), Some(80_000))])
        );
        assert_eq!(p.lignes[1].sorte, Sorte::Inchangee);
        assert_eq!(p.lignes[2].sorte, Sorte::Ajout);
        assert_eq!(p.lignes[2].code, "TOU-002");
        assert!(matches!(p.lignes[3].sorte, Sorte::Refusee(_)));
        assert!(p.lignes[4].sous_le_cout && !p.lignes[4].cochee);
        assert_eq!(p.lignes[4].code, "ACT-001");
        assert_eq!(p.nouveaux_dossiers, ["Tournage › Matériel"]);
        let coches: Vec<bool> = p.lignes.iter().map(|l| l.cochee).collect();
        let mut n = 0;
        let b = appliquer(&mut r, &mut c, &p, &coches, 5, "moi", &mut || {
            n += 1;
            format!("n{n}")
        });
        assert_eq!((b.ajouts, b.modifications, b.dossiers), (1, 1, 1));
        assert_eq!(r.activity("chef").unwrap().day, Some(80_000));
        assert_eq!(c.fiche("chef").unwrap().historique[0].apres, Some(80_000));
        let kit = c.par_code("TOU-002").unwrap();
        assert_eq!(c.chemin(kit.dossier.as_deref()), "Tournage › Matériel");
        assert_eq!(r.activities.len(), 3);
    }

    #[test]
    fn montants_lus() {
        assert_eq!(centimes("750"), Some(75_000));
        assert_eq!(centimes("1 250,5 €"), Some(125_050));
        assert_eq!(centimes("750.0000001"), Some(75_000));
        assert_eq!(centimes("abc"), None);
        assert_eq!(euros(125_050), "1250,50");
    }

    #[test]
    fn codes_donnes_aux_anciennes_activites() {
        let (mut r, mut c) = catalogue();
        r.activities.push(Activity {
            id: "cad".into(),
            name: "Cadreur".into(),
            ..Default::default()
        });
        c.fiche_mut("cad").dossier = Some("e".into());
        r.activities.push(Activity {
            id: "copie".into(),
            name: "Montage (copie)".into(),
            ..Default::default()
        });
        let f = c.fiche_mut("copie");
        f.code = "POS-001-2".into();
        f.dossier = Some("p".into());
        r.activities.push(Activity {
            id: "main".into(),
            name: "À la main".into(),
            ..Default::default()
        });
        c.fiche_mut("main").code = "cadreur".into();
        assert_eq!(
            c.codes_a_corriger(&r),
            [
                ("cad".to_owned(), SouciCode::Absent),
                ("copie".to_owned(), SouciCode::HorsRegle),
                ("main".to_owned(), SouciCode::HorsRegle),
            ]
        );
        assert_eq!(c.donner_codes(&r), 3);
        assert_eq!(c.fiche("cad").unwrap().code, "TOU-002");
        assert_eq!(c.fiche("copie").unwrap().code, "POS-002");
        assert_eq!(c.fiche("main").unwrap().code, "ACT-001");
        assert_eq!(c.fiche("chef").unwrap().code, "TOU-001");
        assert!(c.codes_a_corriger(&r).is_empty());
        // Deux fois le même : la première garde le sien.
        c.fiche_mut("cad").code = "TOU-001".into();
        assert_eq!(c.codes_a_corriger(&r).len(), 1);
        assert!(matches!(c.codes_a_corriger(&r)[0].1, SouciCode::Double(_)));
    }

    /// Retour du 25/12/2026 : une activité sans code, placée avant une autre qui en a un, ne prend
    /// pas le numéro de celle-ci.
    #[test]
    fn un_import_ne_donne_jamais_un_code_du_fichier() {
        let ligne = |n: usize, nom: &str, code: &str| {
            (
                n,
                Ok(ActiviteEchange {
                    nom: nom.into(),
                    code: code.into(),
                    dossier: "Tournage".into(),
                    ..Default::default()
                }),
            )
        };
        let lignes = [
            ligne(1, "Un", "TOU-001"),
            ligne(2, "Sans code", ""),
            ligne(3, "Deux", "TOU-002"),
        ];
        let mut r = Rates {
            activities: vec![],
            ..Default::default()
        };
        let mut c = Catalogue::default();
        let plan = planifier(&r, &c, &lignes, &[], Source::Json);
        let mut n = 0;
        appliquer(&mut r, &mut c, &plan, &[true; 3], 1, "essai", &mut || {
            n += 1;
            format!("i{n}")
        });
        let codes: Vec<&str> = r
            .activities
            .iter()
            .map(|a| c.fiche(&a.id).unwrap().code.as_str())
            .collect();
        assert_eq!(codes, ["TOU-001", "TOU-003", "TOU-002"]);
    }
}
