//! Le catalogue des activités (D-43, navigation B de D-44, maquettes du 13/12/2026).
//!
//! Les activités elles-mêmes restent celles de la facturation (`Rates`, sorte `brates`) : un devis
//! copie leur prix et garde leur identifiant. Ce que la facturation n'a pas (dossiers, code, coût,
//! texte du devis, marques, archivage, historique des prix) est rangé à côté, dans une fiche par
//! espace de facturation : sorte `r.catalog`, clé `main`, annulable par Ctrl+Z comme le reste.

use crate::devises::vers_devise;
use crate::facturation::{
    Activity, Invoice, Line, LineKind, Purchase, Quote, QuoteStatus, Rates, Unit,
};
use crate::ids::{ContactId, SpaceId};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

type Timestamp = i64;

/// Le choix « Archivées » de la colonne du catalogue.
pub const ARCHIVES: &str = "__archives";

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Catalogue {
    pub space: SpaceId,
    pub updated: Timestamp,
    pub dossiers: Vec<DossierCat>,
    pub fiches: Vec<Fiche>,
    /// L-12 : la part du prix visée en coût pour un dossier sans réglage, en pour cent.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub part_defaut: Option<u32>,
    /// L-05 : la remise accordée sans demander, en points de base.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub remise_max: Option<u32>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DossierCat {
    pub id: String,
    pub nom: String,
    /// Dossier parent (un seul niveau de sous-dossiers dans l'interface).
    pub parent: Option<String>,
    /// L-12 : la part du prix visée en coût pour ses activités, en pour cent.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub part: Option<u32>,
}

/// Ce que Reelin ajoute à une activité (même identifiant).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Fiche {
    pub id: String,
    pub code: String,
    pub dossier: Option<String>,
    /// Coût de revient par unité vendue (centimes).
    pub cout: Option<i64>,
    /// Texte repris sous la ligne dans un devis.
    pub texte: String,
    /// En anglais, pour un devis en anglais ; vides : le français est repris (14/12/2026).
    pub nom_en: String,
    pub texte_en: String,
    /// Marques qui la proposent (noms) ; vide : toutes.
    pub marques: Vec<String>,
    pub archivee: bool,
    pub historique: Vec<Prix>,
    /// L-07, prix encadré : le prix du catalogue se change dans le devis, dans cette fourchette ;
    /// en dehors, avec l'accord d'un responsable. Les deux vides : prix fixe.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plancher: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plafond: Option<i64>,
    /// L-09 : les options de l'activité (repas à Paris ou en province, puissance fiscale…),
    /// chacune avec son prix.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<OptionPrix>,
    /// D-69 : les prix convenus avec des clients (accords-cadres).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub accords: Vec<PrixAccord>,
    /// D-67 : vendue comme une provision, ajustée sur justificatifs.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub provision: bool,
    /// Sa place dans son dossier, rangée à la main ; aucune : après les autres, par nom.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rang: Option<u32>,
}

/// Le prix d'une activité pour un client, entre deux dates (vides : sans limite).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PrixAccord {
    pub client: Option<ContactId>,
    /// Son nom au moment de l'accord, si sa fiche disparaît.
    pub nom: String,
    pub prix: i64,
    pub du: Option<i64>,
    pub au: Option<i64>,
}

impl PrixAccord {
    pub fn vaut(&self, jour: i64) -> bool {
        self.du.is_none_or(|d| d <= jour) && self.au.is_none_or(|a| jour <= a)
    }
    pub fn etat(&self, jour: i64) -> &'static str {
        if self.vaut(jour) {
            "En cours"
        } else if self.du.is_some_and(|d| d > jour) {
            "À venir"
        } else {
            "Terminé"
        }
    }
}

/// Une option d'une activité : elle remplace son prix, et son coût s'il est connu.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct OptionPrix {
    pub nom: String,
    pub prix: i64,
    pub cout: Option<i64>,
}

impl Fiche {
    pub fn encadree(&self) -> bool {
        self.plancher.is_some() || self.plafond.is_some()
    }
    /// Le prix convenu avec ce client ce jour-là ; de deux accords, le plus récent.
    pub fn accord(&self, client: Option<ContactId>, jour: i64) -> Option<&PrixAccord> {
        client?;
        self.accords
            .iter()
            .filter(|a| a.client == client && a.vaut(jour))
            .max_by_key(|a| a.du)
    }
    pub fn option(&self, nom: &str) -> Option<&OptionPrix> {
        self.options
            .iter()
            .find(|o| !nom.is_empty() && o.nom == nom)
    }
}

/// D-69 : les lignes d'activité au prix de l'accord-cadre du client, s'il y en a un à la date du
/// devis ; une ligne d'un accord qui ne vaut plus reprend le prix du catalogue. Rend le nombre de
/// prix changés. Une activité à options garde ses prix par option.
pub fn suivre_accords(q: &mut Quote, c: &Catalogue, r: &Rates) -> usize {
    let cours = if q.etrangere() { q.cours } else { 0 };
    let (client, jour) = (q.client.contact, q.date);
    let mut n = 0;
    for l in &mut q.lines {
        let LineKind::Activity(id) = &l.kind else {
            continue;
        };
        let (Some(f), Some(a)) = (c.fiche(id), r.activity(id)) else {
            continue;
        };
        if !l.variante.is_empty() || a.unit != l.unit {
            continue;
        }
        let accord = f.accord(client, jour);
        if accord.is_none() && !l.accord {
            continue;
        }
        let prix = vers_devise(accord.map_or(a.price(), |x| x.prix), cours);
        n += usize::from(prix != l.price);
        (l.price, l.accord) = (prix, accord.is_some());
    }
    n
}

/// Ce que propose la saisie d'une ligne du devis (D-52).
#[derive(Clone, Debug, PartialEq)]
pub enum Suggestion {
    /// Une activité du catalogue et son option ; déjà vendue à ce client.
    Activite {
        id: String,
        option: String,
        deja: bool,
    },
    /// Une ligne libre déjà vendue à ce client.
    Ligne(Box<Line>),
}

/// Les suggestions pour un texte tapé, sans accents ni majuscules : ce que ce client a déjà
/// acheté d'abord (`passe`, du plus récent au plus ancien), puis les noms qui commencent par le
/// texte, puis ceux qui le contiennent.
pub fn suggerer(
    texte: &str,
    c: &Catalogue,
    r: &Rates,
    passe: &[Line],
    combien: usize,
) -> Vec<Suggestion> {
    let q = crate::texte::fold(texte.trim());
    if q.is_empty() {
        return vec![];
    }
    let mut v: Vec<(u8, Suggestion)> = vec![];
    for a in &r.activities {
        let f = c.fiche(&a.id);
        if f.is_some_and(|f| f.archivee) {
            continue;
        }
        let deja = passe
            .iter()
            .any(|l| matches!(&l.kind, LineKind::Activity(x) if *x == a.id));
        let code = f.is_some_and(|f| crate::texte::fold(&f.code).starts_with(&q));
        let options = f.map(|f| f.options.as_slice()).unwrap_or_default();
        let noms: Vec<(String, String)> = if options.is_empty() {
            vec![(a.name.clone(), String::new())]
        } else {
            options
                .iter()
                .map(|o| (format!("{} {}", a.name, o.nom), o.nom.clone()))
                .collect()
        };
        for (nom, option) in noms {
            let nom = crate::texte::fold(&nom);
            if !code && !nom.contains(&q) {
                continue;
            }
            let rang = match (deja, code || nom.starts_with(&q)) {
                (true, _) => 0,
                (_, true) => 2,
                _ => 3,
            };
            let id = a.id.clone();
            v.push((rang, Suggestion::Activite { id, option, deja }));
        }
    }
    let mut vues = std::collections::BTreeSet::new();
    for l in passe.iter().filter(|l| l.kind == LineKind::Text) {
        let nom = crate::texte::fold(l.description.trim());
        if nom.contains(&q) && nom != q && vues.insert(nom) {
            v.push((1, Suggestion::Ligne(Box::new(l.clone()))));
        }
    }
    v.sort_by_key(|(r, _)| *r);
    v.into_iter().map(|(_, s)| s).take(combien).collect()
}

/// Les lignes d'activité dans la langue du document : le nom et le texte du catalogue, là où
/// l'autre langue n'a pas été réécrite à la main.
pub fn traduire(lignes: &mut [Line], c: &Catalogue, r: &Rates, anglais: bool) {
    for l in lignes {
        let LineKind::Activity(id) = &l.kind else {
            continue;
        };
        let (Some(f), Some(a)) = (c.fiche(id), r.activity(id)) else {
            continue;
        };
        let suite = |nom: &str| {
            if l.variante.is_empty() {
                nom.to_owned()
            } else {
                format!("{nom} · {}", l.variante)
            }
        };
        let en = if f.nom_en.trim().is_empty() {
            &a.name
        } else {
            &f.nom_en
        };
        let texte_en = if f.texte_en.trim().is_empty() {
            &f.texte
        } else {
            &f.texte_en
        };
        let (de, vers) = if anglais {
            ((&a.name, &f.texte), (en, texte_en))
        } else {
            ((en, texte_en), (&a.name, &f.texte))
        };
        if l.description == suite(de.0) {
            l.description = suite(vers.0);
        }
        if l.texte == *de.1 {
            l.texte = vers.1.clone();
        }
    }
}

/// Le barème kilométrique des voitures, première tranche (jusqu'à 5 000 km par an), en vigueur en
/// 2026, arrondi au centime : un devis compte en centimes. Inchangé depuis 2023.
pub fn bareme_kilometrique() -> Vec<OptionPrix> {
    [
        ("3 CV et moins", 53),
        ("4 CV", 61),
        ("5 CV", 64),
        ("6 CV", 67),
        ("7 CV et plus", 70),
    ]
    .into_iter()
    .map(|(nom, prix)| OptionPrix {
        nom: nom.into(),
        prix,
        cout: None,
    })
    .collect()
}

/// La part proposée pour un dossier d'après son nom : ce qui n'est pas du travail humain n'a pas
/// de marge par défaut.
fn part_proposee(nom: &str) -> Option<u32> {
    const SANS_MARGE: [&str; 13] = [
        "frais",
        "repas",
        "deplacement",
        "transport",
        "voyage",
        "hebergement",
        "hotel",
        "location",
        "materiel",
        "lieu",
        "decor",
        "achat",
        "fourniture",
    ];
    let nom = crate::texte::fold(nom);
    SANS_MARGE.iter().any(|m| nom.contains(m)).then_some(100)
}

/// Un changement de prix : qui, quand, avant, après (prix de l'unité vendue).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prix {
    pub quand: Timestamp,
    pub qui: String,
    pub avant: Option<i64>,
    pub apres: Option<i64>,
}

impl Catalogue {
    pub fn remise_max(&self) -> u32 {
        self.remise_max.unwrap_or(crate::marges::REMISE_MAX)
    }
    pub fn part_defaut(&self) -> u32 {
        self.part_defaut.unwrap_or(crate::marges::PART_DEFAUT)
    }
    /// La part du prix visée en coût dans un dossier : la sienne, sinon celle de son parent, sinon
    /// celle du catalogue.
    pub fn part_de(&self, dossier: Option<&str>) -> u32 {
        let Some(d) = dossier.and_then(|d| self.dossier(d)) else {
            return self.part_defaut();
        };
        let parent = d.parent.as_deref().and_then(|p| self.dossier(p));
        d.part
            .or_else(|| parent.and_then(|p| p.part))
            .or_else(|| part_proposee(&d.nom))
            .or_else(|| parent.and_then(|p| part_proposee(&p.nom)))
            .unwrap_or(self.part_defaut())
    }
    pub fn fiche(&self, id: &str) -> Option<&Fiche> {
        self.fiches.iter().find(|f| f.id == id)
    }
    /// D-65 : la section d'une activité dans un devis, celle de son dossier (ou sous-dossier)
    /// du catalogue : (identifiant du dossier, nom).
    pub fn section_de(&self, activite: &str) -> Option<(String, String)> {
        let id = self.fiche(activite)?.dossier.clone()?;
        let d = self.dossiers.iter().find(|d| d.id == id)?;
        Some((d.id.clone(), d.nom.clone()))
    }
    /// Le dossier de premier niveau de celui-ci (lui-même, s'il n'a pas de parent).
    pub fn premier_niveau(&self, id: &str) -> Option<&DossierCat> {
        let d = self.dossier(id)?;
        match &d.parent {
            Some(p) => self.dossier(p),
            None => Some(d),
        }
    }
    /// D-66 (maquette « CatalogueGardeFous ») : le code d'une activité nouvelle, trois lettres
    /// du dossier de premier niveau (« Tournage » : TOU ; sans dossier : ACT) et le numéro qui
    /// suit le plus haut de ce préfixe. Donné une fois, il ne change plus.
    pub fn code_suivant(&self, dossier: Option<&str>) -> String {
        let haut = dossier.and_then(|d| self.premier_niveau(d));
        let lettres: String = haut
            .map(|d| crate::texte::fold(&d.nom))
            .unwrap_or_default()
            .chars()
            .filter(|c| c.is_ascii_alphabetic())
            .take(3)
            .collect::<String>()
            .to_uppercase();
        // Le préfixe déjà employé dans ce dossier (« TRN » pour Tournage) passe avant les trois
        // lettres de son nom.
        let arbre = haut.map(|d| self.sous_arbre(&d.id)).unwrap_or_default();
        let mut employes: BTreeMap<String, usize> = BTreeMap::new();
        for f in &self.fiches {
            let Some((p, n)) = f.code.split_once('-') else {
                continue;
            };
            if f.dossier.as_ref().is_some_and(|d| arbre.contains(d))
                && p.len() == 3
                && p.chars().all(|c| c.is_ascii_uppercase())
                && n.parse::<u32>().is_ok()
            {
                *employes.entry(p.to_owned()).or_default() += 1;
            }
        }
        let prefixe = match employes.into_iter().max_by_key(|(_, n)| *n) {
            Some((p, _)) => p,
            None if lettres.len() == 3 => lettres,
            None => "ACT".to_owned(),
        };
        let n = self
            .fiches
            .iter()
            .filter_map(|f| f.code.strip_prefix(&format!("{prefixe}-")))
            .filter_map(|n| n.parse::<u32>().ok())
            .max()
            .unwrap_or(0);
        format!("{prefixe}-{:03}", n + 1)
    }
    /// D-74 et L-02 (21/12/2026) : donne un code aux activités qui n'en ont pas, ou dont le code
    /// ne suit pas la règle (saisi à la main, « -2 » d'une ancienne copie) ou est pris deux fois
    /// (la première garde le sien). Dans l'ordre du catalogue, dossier par dossier ; rend le
    /// nombre de codes donnés.
    pub fn donner_codes(&mut self, r: &Rates) -> usize {
        let a_donner: Vec<String> = self
            .codes_a_corriger(r)
            .into_iter()
            .map(|(id, _)| id)
            .collect();
        // Les codes à remplacer ne comptent plus pour les numéros qui suivent.
        for id in &a_donner {
            if let Some(f) = self.fiches.iter_mut().find(|f| &f.id == id) {
                f.code.clear();
            }
        }
        let ordre: Vec<Option<String>> = self
            .arbre()
            .iter()
            .map(|(d, _)| Some(d.id.clone()))
            .chain([None])
            .collect();
        let mut n = 0;
        for dossier in ordre {
            for id in &a_donner {
                let f = self.fiche(id);
                if f.and_then(|f| f.dossier.clone()) != dossier {
                    continue;
                }
                let code = self.code_suivant(dossier.as_deref());
                self.fiche_mut(id).code = code;
                n += 1;
            }
        }
        // Une fiche qui pointe un dossier disparu.
        for id in &a_donner {
            if self.fiche(id).is_some_and(|f| f.code.is_empty()) {
                let code = self.code_suivant(None);
                self.fiche_mut(id).code = code;
                n += 1;
            }
        }
        n
    }
    /// Les activités dont `donner_codes` changera le code, et pourquoi.
    pub fn codes_a_corriger(&self, r: &Rates) -> Vec<(String, SouciCode)> {
        let mut vus: BTreeMap<&str, &str> = BTreeMap::new();
        let mut v = vec![];
        for a in &r.activities {
            let code = self.fiche(&a.id).map_or("", |f| f.code.as_str());
            let souci = if code.is_empty() {
                SouciCode::Absent
            } else if !code_valide(code) {
                SouciCode::HorsRegle
            } else if let Some(autre) = vus.get(code) {
                SouciCode::Double((*autre).to_owned())
            } else {
                vus.insert(code, &a.name);
                continue;
            };
            v.push((a.id.clone(), souci));
        }
        v
    }
    /// L'activité qui porte ce code.
    pub fn par_code(&self, code: &str) -> Option<&Fiche> {
        self.fiches.iter().find(|f| f.code == code)
    }
    /// Le dossier d'un chemin « Tournage › Équipe » (accents et casse ignorés).
    pub fn dossier_du_chemin(&self, chemin: &str) -> Option<&DossierCat> {
        let cible = crate::texte::fold(&normaliser_chemin(chemin));
        self.dossiers
            .iter()
            .find(|d| crate::texte::fold(&self.chemin(Some(&d.id))) == cible)
    }
    /// La fiche d'une activité, créée vide au besoin.
    pub fn fiche_mut(&mut self, id: &str) -> &mut Fiche {
        if let Some(i) = self.fiches.iter().position(|f| f.id == id) {
            return &mut self.fiches[i];
        }
        self.fiches.push(Fiche {
            id: id.to_owned(),
            ..Default::default()
        });
        self.fiches.last_mut().expect("fiche")
    }
    pub fn dossier(&self, id: &str) -> Option<&DossierCat> {
        self.dossiers.iter().find(|d| d.id == id)
    }
    /// Le dossier et ses sous-dossiers.
    pub fn sous_arbre(&self, id: &str) -> Vec<String> {
        let mut v = vec![id.to_owned()];
        v.extend(
            self.dossiers
                .iter()
                .filter(|d| d.parent.as_deref() == Some(id))
                .map(|d| d.id.clone()),
        );
        v
    }
    /// « Tournage › Équipe ».
    pub fn chemin(&self, id: Option<&str>) -> String {
        let Some(d) = id.and_then(|i| self.dossier(i)) else {
            return String::new();
        };
        match d.parent.as_deref().and_then(|p| self.dossier(p)) {
            Some(p) => format!("{} › {}", p.nom, d.nom),
            None => d.nom.clone(),
        }
    }
    /// Les dossiers du premier niveau, puis chacun suivi de ses sous-dossiers, dans l'ordre.
    pub fn arbre(&self) -> Vec<(&DossierCat, bool)> {
        let mut v = vec![];
        for d in self.dossiers.iter().filter(|d| d.parent.is_none()) {
            v.push((d, false));
            for c in self
                .dossiers
                .iter()
                .filter(|c| c.parent.as_deref() == Some(&d.id))
            {
                v.push((c, true));
            }
        }
        v
    }
    /// Les activités dans l'ordre du catalogue : dossier par dossier (sans dossier à la fin), puis
    /// la place donnée à la main, puis le nom.
    pub fn ordonner(&self, acts: &mut [&Activity]) {
        let dossiers: Vec<&str> = self.arbre().iter().map(|(d, _)| d.id.as_str()).collect();
        acts.sort_by_cached_key(|a| {
            let f = self.fiche(&a.id);
            let d = f.and_then(|f| f.dossier.as_deref());
            (
                dossiers
                    .iter()
                    .position(|x| Some(*x) == d)
                    .unwrap_or(usize::MAX),
                f.and_then(|f| f.rang).unwrap_or(u32::MAX),
                crate::texte::fold(&a.name),
            )
        });
    }
    /// Pose des activités avant (ou après) une autre, dans son dossier, en gardant leur ordre entre
    /// elles ; tout le dossier garde alors l'ordre montré.
    pub fn ranger(&mut self, r: &Rates, ids: &[String], pres_de: &str, apres: bool) {
        let dossier = self
            .fiche(pres_de)
            .and_then(|f| f.dossier.clone())
            .filter(|d| self.dossier(d).is_some());
        let mut tout: Vec<&Activity> = r
            .activities
            .iter()
            .filter(|a| !self.archivee(&a.id))
            .collect();
        self.ordonner(&mut tout);
        let deplacee = |a: &&&Activity| ids.contains(&a.id);
        let ici: Vec<&Activity> = tout
            .iter()
            .copied()
            .filter(|a| {
                self.fiche(&a.id)
                    .and_then(|f| f.dossier.as_deref())
                    .filter(|d| self.dossier(d).is_some())
                    == dossier.as_deref()
            })
            .collect();
        let Some(cible) = ici.iter().position(|a| a.id == pres_de) else {
            return;
        };
        let place = ici[..cible + usize::from(apres)]
            .iter()
            .filter(|a| !deplacee(a))
            .count();
        let mut ordre: Vec<String> = ici
            .iter()
            .filter(|a| !deplacee(a))
            .map(|a| a.id.clone())
            .collect();
        ordre.splice(
            place..place,
            tout.iter().filter(deplacee).map(|a| a.id.clone()),
        );
        for (n, id) in ordre.iter().enumerate() {
            let f = self.fiche_mut(id);
            f.dossier = dossier.clone();
            f.rang = Some(n as u32 + 1);
        }
    }
    pub fn archivee(&self, id: &str) -> bool {
        self.fiche(id).is_some_and(|f| f.archivee)
    }
}

/// Ce qui ne va pas dans le code d'une activité.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SouciCode {
    Absent,
    /// Saisi à la main, « -2 » d'une ancienne copie…
    HorsRegle,
    /// Déjà porté par cette activité (son nom).
    Double(String),
}

/// Un code donné par Reelin : trois lettres majuscules, un tiret, au moins trois chiffres
/// (« TOU-001 »).
pub fn code_valide(c: &str) -> bool {
    let Some((p, n)) = c.split_once('-') else {
        return false;
    };
    p.len() == 3
        && p.chars().all(|c| c.is_ascii_uppercase())
        && n.len() >= 3
        && n.chars().all(|c| c.is_ascii_digit())
}

/// « Tournage>Équipe », « Tournage / Équipe » : « Tournage › Équipe ».
pub fn normaliser_chemin(s: &str) -> String {
    s.split(['›', '>', '/'])
        .map(str::trim)
        .filter(|x| !x.is_empty())
        .collect::<Vec<_>>()
        .join(" › ")
}

/// Les activités au nom proche d'un autre (mêmes mots de plus de trois lettres, ou un nom
/// dans l'autre), non archivées : « elle existe peut-être déjà » (maquette
/// « CatalogueGardeFous »).
pub fn ressemblantes<'a>(r: &'a Rates, c: &Catalogue, id: &str, nom: &str) -> Vec<&'a Activity> {
    let mots = |x: &str| -> Vec<String> {
        crate::texte::fold(x)
            .split(|ch: char| !ch.is_alphanumeric())
            .filter(|m| m.chars().count() > 3)
            .map(str::to_owned)
            .collect()
    };
    let debut = |x: &str| -> String { x.chars().take(5).collect() };
    let nom_f = crate::texte::fold(nom.trim());
    let les_miens = mots(nom);
    if nom_f.chars().count() < 4 {
        return vec![];
    }
    r.activities
        .iter()
        .filter(|a| a.id != id && !c.archivee(&a.id))
        .filter(|a| {
            let f = crate::texte::fold(a.name.trim());
            f.contains(&nom_f)
                || (f.chars().count() > 3 && nom_f.contains(&f))
                || mots(&a.name).iter().any(|m| {
                    les_miens
                        .iter()
                        .any(|x| x == m || debut(x) == debut(m) && debut(x).chars().count() == 5)
                })
        })
        .take(4)
        .collect()
}

/// Le prix de l'unité vendue (ce que montre la liste).
pub fn prix(a: &Activity) -> Option<i64> {
    match a.unit {
        Unit::Day => a.day,
        Unit::Hour => a.hour,
        Unit::Flat => a.flat.or(a.day),
    }
}

/// Marge sur le prix, en pour cent.
pub fn marge(prix: Option<i64>, cout: Option<i64>) -> Option<i64> {
    match (prix, cout) {
        // Au pour cent le plus proche : 900 et 750 donnent 17 %.
        (Some(p), Some(c)) if p > 0 => Some(((p - c) * 200 + p).div_euclid(2 * p)),
        _ => None,
    }
}

/// Les activités montrées pour un choix de la colonne (`None` : toutes, sauf archivées),
/// filtrées par la recherche (nom, code, texte).
pub fn montrees<'a>(
    r: &'a Rates,
    c: &Catalogue,
    choix: Option<&str>,
    q: &str,
) -> Vec<&'a Activity> {
    let dans = choix.filter(|c| *c != ARCHIVES).map(|d| c.sous_arbre(d));
    r.activities
        .iter()
        .filter(|a| {
            let f = c.fiche(&a.id);
            let arch = f.is_some_and(|f| f.archivee);
            if choix == Some(ARCHIVES) {
                return arch;
            }
            if arch {
                return false;
            }
            if let Some(d) = &dans {
                match f.and_then(|f| f.dossier.as_ref()) {
                    Some(x) if d.contains(x) => {}
                    _ => return false,
                }
            }
            q.is_empty() || {
                let mut h = crate::texte::fold(&a.name);
                if let Some(f) = f {
                    h.push(' ');
                    h.push_str(&crate::texte::fold(&f.code));
                    h.push(' ');
                    h.push_str(&crate::texte::fold(&f.texte));
                }
                h.contains(q)
            }
        })
        .collect()
}

/// Une rangée de la liste du catalogue : le titre d'un dossier, ou une activité.
#[derive(Debug, PartialEq)]
pub enum Rangee<'a> {
    Titre {
        /// Aucun : les activités sans dossier.
        dossier: Option<&'a DossierCat>,
        /// Sous-dossiers compris.
        nombre: usize,
        replie: bool,
    },
    Activite(&'a Activity),
}

/// Les activités rangées par dossier et sous-dossier, dans leur ordre. `choix` : le dossier
/// ouvert (`None` : tout le catalogue) ; ses propres activités viennent alors sans titre.
/// `replie` reçoit l'identifiant du dossier (vide : sans dossier).
pub fn rangees<'a>(
    c: &'a Catalogue,
    choix: Option<&str>,
    acts: &[&'a Activity],
    replie: impl Fn(&str) -> bool,
) -> Vec<Rangee<'a>> {
    // Un dossier disparu compte comme aucun.
    let dossier_de = |a: &Activity| {
        c.fiche(&a.id)
            .and_then(|f| f.dossier.as_deref())
            .and_then(|d| c.dossier(d))
    };
    let de = |d: Option<&str>| -> Vec<&'a Activity> {
        acts.iter()
            .copied()
            .filter(|a| dossier_de(a).map(|x| x.id.as_str()) == d)
            .collect()
    };
    let mut v: Vec<Rangee> = vec![];
    if choix.is_some() {
        v.extend(de(choix).into_iter().map(Rangee::Activite));
    }
    for (d, sous) in c.arbre() {
        if choix.is_some() && d.parent.as_deref() != choix {
            continue;
        }
        // Rien sous un dossier replié, pas même les titres de ses sous-dossiers.
        if choix.is_none() && sous && d.parent.as_deref().is_some_and(&replie) {
            continue;
        }
        let arbre = c.sous_arbre(&d.id);
        let ferme = replie(&d.id);
        v.push(Rangee::Titre {
            dossier: Some(d),
            nombre: acts
                .iter()
                .filter(|a| dossier_de(a).is_some_and(|x| arbre.contains(&x.id)))
                .count(),
            replie: ferme,
        });
        if !ferme {
            v.extend(de(Some(&d.id)).into_iter().map(Rangee::Activite));
        }
    }
    let sans = de(None);
    if choix.is_none() && !sans.is_empty() {
        let ferme = !c.dossiers.is_empty() && replie("");
        if !c.dossiers.is_empty() {
            v.push(Rangee::Titre {
                dossier: None,
                nombre: sans.len(),
                replie: ferme,
            });
        }
        if !ferme {
            v.extend(sans.into_iter().map(Rangee::Activite));
        }
    }
    v
}

/// Nombre d'activités non archivées d'un dossier et de ses sous-dossiers.
pub fn compte(r: &Rates, c: &Catalogue, dossier: &str) -> usize {
    let d = c.sous_arbre(dossier);
    r.activities
        .iter()
        .filter(|a| {
            c.fiche(&a.id)
                .is_some_and(|f| !f.archivee && f.dossier.as_ref().is_some_and(|x| d.contains(x)))
        })
        .count()
}

/// L'activité est-elle employée par une pièce (devis, facture, achat) ?
pub fn utilisee<'a>(
    id: &str,
    devis: impl IntoIterator<Item = &'a Quote>,
    factures: impl IntoIterator<Item = &'a Invoice>,
    achats: impl IntoIterator<Item = &'a Purchase>,
) -> bool {
    let dans = |l: &Line| matches!(&l.kind, LineKind::Activity(a) if a == id);
    devis.into_iter().any(|q| q.lines.iter().any(dans))
        || factures.into_iter().any(|i| i.lines.iter().any(dans))
        || achats
            .into_iter()
            .any(|p| p.activity.as_deref() == Some(id))
}

/// Les devis encore ouverts (brouillon ou envoyés) qui contiennent l'activité : ils gardent
/// le prix du jour où la ligne a été ajoutée.
pub fn devis_en_cours<'a>(id: &str, devis: impl IntoIterator<Item = &'a Quote>) -> usize {
    devis
        .into_iter()
        .filter(|q| matches!(q.status, QuoteStatus::Draft | QuoteStatus::Sent))
        .filter(|q| {
            q.lines
                .iter()
                .any(|l| matches!(&l.kind, LineKind::Activity(a) if a == id))
        })
        .count()
}

/// Change le prix d'une activité (unité choisie, ou celle de l'activité) et note le changement
/// dans l'historique du catalogue. Rend le nom de l'activité et vrai si le prix vendu a changé ;
/// `None` si l'activité n'existe pas.
pub fn changer_prix(
    r: &mut Rates,
    c: &mut Catalogue,
    id: &str,
    unite: Option<Unit>,
    v: Option<i64>,
    quand: Timestamp,
    qui: &str,
) -> Option<(String, bool)> {
    let a = r.activities.iter_mut().find(|a| a.id == id)?;
    let avant = prix(a);
    match unite.unwrap_or(a.unit) {
        Unit::Day => a.day = v,
        Unit::Hour => a.hour = v,
        Unit::Flat => a.flat = v,
    }
    let apres = prix(a);
    let nom = a.name.clone();
    if avant == apres {
        return Some((nom, false));
    }
    c.fiche_mut(id).historique.insert(
        0,
        Prix {
            quand,
            qui: qui.to_owned(),
            avant,
            apres,
        },
    );
    Some((nom, true))
}

/// Hausse ou baisse des prix d'une sélection, en pour cent (arrondi à l'euro), notée dans
/// l'historique.
pub fn ajuster(
    r: &mut Rates,
    c: &mut Catalogue,
    ids: &[String],
    pct: i64,
    quand: Timestamp,
    qui: &str,
) {
    for a in r.activities.iter_mut().filter(|a| ids.contains(&a.id)) {
        let avant = prix(a);
        let f = |x: Option<i64>| {
            x.map(|p| ((p * (100 + pct)) as f64 / 100. / 100.).round() as i64 * 100)
        };
        a.day = f(a.day);
        a.hour = f(a.hour);
        a.flat = f(a.flat);
        let apres = prix(a);
        if avant != apres {
            c.fiche_mut(&a.id).historique.insert(
                0,
                Prix {
                    quand,
                    qui: qui.to_owned(),
                    avant,
                    apres,
                },
            );
        }
    }
}

/// Le catalogue fictif du jeu d'essai : les activités d'exemple de la facturation, complétées,
/// rangées en dossiers, avec codes, coûts et marques.
pub fn demo(mut r: Rates, maintenant: Timestamp) -> (Rates, Catalogue) {
    let sp = r.space;
    let dossiers: [(&str, &str, Option<&str>); 11] = [
        ("conseil", "Conseil et stratégie", None),
        ("crea", "Création graphique", None),
        ("trn", "Tournage", None),
        ("trn-eq", "Équipe", Some("trn")),
        ("trn-mat", "Matériel", Some("trn")),
        ("trn-lieux", "Lieux et décors", Some("trn")),
        ("post", "Post-production", None),
        ("motion", "Motion et 3D", None),
        ("print", "Print et fabrication", None),
        ("evt", "Événementiel", None),
        ("frais", "Frais refacturés", None),
    ];
    let mut c = Catalogue {
        space: sp,
        dossiers: dossiers
            .iter()
            .map(|(id, nom, p)| DossierCat {
                id: (*id).into(),
                nom: (*nom).into(),
                parent: p.map(Into::into),
                part: None,
            })
            .collect(),
        ..Default::default()
    };
    // (id, nom, icône, unité, prix, coût, section, dossier, code, marques)
    #[allow(clippy::type_complexity)]
    let nouvelles: [(&str, &str, &str, Unit, i64, i64, &str, &str, &str, &[&str]); 18] = [
        (
            "real",
            "Réalisation",
            "camera",
            Unit::Day,
            95_000,
            52_000,
            "Tournage",
            "trn-eq",
            "TRN-001",
            &["Superficiel", "Alunites"],
        ),
        (
            "chefop",
            "Chef opérateur",
            "camera",
            Unit::Day,
            75_000,
            45_000,
            "Tournage",
            "trn-eq",
            "TRN-002",
            &["Superficiel"],
        ),
        (
            "son",
            "Ingénieur du son",
            "headphones",
            Unit::Day,
            52_000,
            31_000,
            "Tournage",
            "trn-eq",
            "TRN-004",
            &["Superficiel"],
        ),
        (
            "camkit",
            "Caméra cinéma, kit complet",
            "camera",
            Unit::Day,
            65_000,
            30_000,
            "Tournage",
            "trn-mat",
            "TRN-010",
            &["Superficiel"],
        ),
        (
            "lumiere",
            "Kit lumière",
            "bulb",
            Unit::Day,
            28_000,
            12_000,
            "Tournage",
            "trn-mat",
            "TRN-011",
            &["Superficiel", "Cadence"],
        ),
        (
            "drone",
            "Drone avec pilote",
            "camera",
            Unit::Flat,
            120_000,
            80_000,
            "Tournage",
            "trn-mat",
            "TRN-012",
            &["Superficiel"],
        ),
        (
            "studio",
            "Studio fond blanc",
            "home",
            Unit::Day,
            90_000,
            60_000,
            "Tournage",
            "trn-lieux",
            "TRN-020",
            &["Superficiel", "Cadence"],
        ),
        (
            "reperage",
            "Repérages",
            "map",
            Unit::Hour,
            6_500,
            3_500,
            "Préparation",
            "trn-lieux",
            "TRN-021",
            &["Superficiel", "Alunites"],
        ),
        (
            "strat",
            "Atelier de stratégie de marque",
            "target",
            Unit::Flat,
            240_000,
            90_000,
            "Conseil",
            "conseil",
            "CON-001",
            &["espècehumaine", "Alunites"],
        ),
        (
            "audit",
            "Audit de communication",
            "search",
            Unit::Flat,
            180_000,
            70_000,
            "Conseil",
            "conseil",
            "CON-002",
            &["Alunites"],
        ),
        (
            "da",
            "Direction artistique",
            "palette",
            Unit::Day,
            85_000,
            45_000,
            "Création",
            "crea",
            "CRE-001",
            &["espècehumaine", "Alunites"],
        ),
        (
            "graph",
            "Graphisme",
            "pen",
            Unit::Day,
            55_000,
            30_000,
            "Création",
            "crea",
            "CRE-002",
            &["espècehumaine", "Alunites"],
        ),
        (
            "logo",
            "Création de logo",
            "star",
            Unit::Flat,
            350_000,
            150_000,
            "Création",
            "crea",
            "CRE-010",
            &["espècehumaine"],
        ),
        (
            "modele3d",
            "Modélisation 3D",
            "cube",
            Unit::Day,
            70_000,
            40_000,
            "Motion et 3D",
            "motion",
            "MOT-010",
            &["Cadence", "Superficiel"],
        ),
        (
            "bache",
            "Bâche imprimée, 3 × 2 m",
            "printer",
            Unit::Flat,
            42_000,
            24_000,
            "Fabrication",
            "print",
            "PRT-001",
            &["Alunites"],
        ),
        (
            "stand",
            "Conception de stand",
            "box",
            Unit::Flat,
            450_000,
            200_000,
            "Événementiel",
            "evt",
            "EVT-001",
            &["Alunites"],
        ),
        (
            "accueil",
            "Hôte ou hôtesse d'accueil",
            "user",
            Unit::Day,
            32_000,
            22_000,
            "Événementiel",
            "evt",
            "EVT-010",
            &["Alunites"],
        ),
        (
            "depl",
            "Forfait déplacement, Île-de-France",
            "car",
            Unit::Flat,
            15_000,
            15_000,
            "Frais",
            "frais",
            "FRA-001",
            &[],
        ),
    ];
    for (id, nom, ico, u, p, cout, section, dossier, code, marques) in nouvelles {
        r.activities.push(Activity {
            id: id.into(),
            name: nom.into(),
            icon: Some(ico.into()),
            unit: u,
            day: (u != Unit::Hour).then_some(p),
            hour: (u == Unit::Hour).then_some(p),
            flat: (u == Unit::Flat).then_some(p),
            section: section.into(),
        });
        let f = c.fiche_mut(id);
        f.code = code.into();
        f.dossier = Some(dossier.into());
        f.cout = Some(cout);
        f.marques = marques.iter().map(|m| (*m).into()).collect();
    }
    // Les activités d'exemple de la facturation.
    for (id, dossier, code, cout, marques) in [
        (
            "cam",
            "trn-eq",
            "TRN-003",
            33_000,
            &["Superficiel", "Cadence"][..],
        ),
        (
            "edit",
            "post",
            "POST-001",
            30_000,
            &["Superficiel", "Cadence"][..],
        ),
        ("grade", "post", "POST-014", 35_000, &["Superficiel"][..]),
        ("sound", "post", "POST-020", 5_000, &["Superficiel"][..]),
        (
            "motion",
            "motion",
            "MOT-001",
            35_000,
            &["Cadence", "Superficiel"][..],
        ),
        ("pm", "conseil", "CON-010", 38_000, &[][..]),
        ("cuts", "post", "POST-030", 20_000, &["Cadence"][..]),
    ] {
        let f = c.fiche_mut(id);
        f.code = code.into();
        f.dossier = Some(dossier.into());
        f.cout = Some(cout);
        f.marques = marques.iter().map(|m| (*m).into()).collect();
    }
    // Un prix déjà changé, pour l'historique ; une activité archivée.
    let jour = 86_400;
    c.fiche_mut("real").historique = vec![
        Prix {
            quand: maintenant - 2 * jour,
            qui: "Alex".into(),
            avant: Some(90_000),
            apres: Some(95_000),
        },
        Prix {
            quand: maintenant - 340 * jour,
            qui: "Camille".into(),
            avant: Some(85_000),
            apres: Some(90_000),
        },
    ];
    r.activities.push(Activity {
        id: "pellicule".into(),
        name: "Tournage en pellicule 16 mm".into(),
        icon: Some("film".into()),
        unit: Unit::Day,
        day: Some(140_000),
        section: "Tournage".into(),
        ..Default::default()
    });
    let f = c.fiche_mut("pellicule");
    f.code = "TRN-090".into();
    f.dossier = Some("trn-mat".into());
    f.archivee = true;
    (r, c)
}

#[cfg(test)]
mod tests_sections {
    use super::*;
    use crate::facturation::ranger_activite;

    fn ligne(id: &str) -> Line {
        Line {
            id: id.into(),
            kind: LineKind::Activity(id.into()),
            description: id.into(),
            ..Default::default()
        }
    }

    #[test]
    fn section_du_dossier_avec_memoire() {
        let mut c = Catalogue::default();
        c.dossiers.push(DossierCat {
            id: "d1".into(),
            nom: "Tournage".into(),
            parent: None,
            ..Default::default()
        });
        c.dossiers.push(DossierCat {
            id: "d2".into(),
            nom: "Drone".into(),
            parent: Some("d1".into()),
            ..Default::default()
        });
        c.fiche_mut("cadreur").dossier = Some("d1".into());
        c.fiche_mut("droniste").dossier = Some("d2".into());
        let mut l = vec![];
        let sec = c.section_de("cadreur");
        ranger_activite(
            &mut l,
            ligne("cadreur"),
            sec.as_ref().map(|(a, b)| (a.as_str(), b.as_str())),
        );
        assert_eq!(l.len(), 2);
        assert_eq!(l[0].kind, LineKind::Section);
        assert_eq!(l[0].description, "Tournage");
        // La section renommée garde son dossier : le cadreur suivant s'y range.
        l[0].description = "Tournage à Lille".into();
        ranger_activite(&mut l, ligne("cadreur2"), Some(("d1", "Tournage")));
        assert_eq!(l.len(), 3);
        assert_eq!(l[2].id, "cadreur2");
        // Un sous-dossier donne sa propre section, à son nom.
        let sec = c.section_de("droniste");
        assert_eq!(sec.as_ref().map(|s| s.1.as_str()), Some("Drone"));
        ranger_activite(
            &mut l,
            ligne("droniste"),
            sec.as_ref().map(|(a, b)| (a.as_str(), b.as_str())),
        );
        assert_eq!(l.len(), 5);
        // Une ligne de plus pour Tournage va avant la section Drone.
        ranger_activite(&mut l, ligne("cadreur3"), Some(("d1", "Tournage")));
        assert_eq!(l[3].id, "cadreur3");
        assert_eq!(l[4].description, "Drone");
        // Devis d'avant : une section du même nom, sans origine, est adoptée.
        let mut v = vec![Line {
            id: "s".into(),
            kind: LineKind::Section,
            description: "Tournage".into(),
            ..Default::default()
        }];
        ranger_activite(&mut v, ligne("x"), Some(("d1", "Tournage")));
        assert_eq!(v.len(), 2);
        assert_eq!(v[0].origine, "d1");
        // Sans dossier : à la fin, sans section.
        ranger_activite(&mut v, ligne("libre"), None);
        assert_eq!(v.last().map(|x| x.id.as_str()), Some("libre"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn act(id: &str, unit: Unit, day: i64) -> Activity {
        Activity {
            id: id.into(),
            name: id.into(),
            unit,
            day: Some(day),
            ..Default::default()
        }
    }

    #[test]
    fn arbre_filtre_et_archives() {
        let r = Rates {
            activities: vec![
                act("a", Unit::Day, 95000),
                act("b", Unit::Day, 75000),
                act("c", Unit::Day, 1),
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
            ],
            ..Default::default()
        };
        c.fiche_mut("a").dossier = Some("e".into());
        c.fiche_mut("a").code = "TRN-001".into();
        c.fiche_mut("b").dossier = Some("t".into());
        c.fiche_mut("c").archivee = true;
        assert_eq!(c.chemin(Some("e")), "Tournage › Équipe");
        assert_eq!(c.arbre().len(), 2);
        let ids = |v: Vec<&Activity>| v.into_iter().map(|a| a.id.clone()).collect::<Vec<_>>();
        assert_eq!(ids(montrees(&r, &c, None, "")), ["a", "b"]);
        assert_eq!(ids(montrees(&r, &c, Some("t"), "")), ["a", "b"]);
        assert_eq!(ids(montrees(&r, &c, Some("e"), "")), ["a"]);
        assert_eq!(ids(montrees(&r, &c, Some(ARCHIVES), "")), ["c"]);
        assert_eq!(ids(montrees(&r, &c, None, "trn")), ["a"]);
        assert_eq!(compte(&r, &c, "t"), 2);
        assert_eq!(marge(Some(95000), Some(52000)), Some(45));
        // Au plus proche, pas vers le bas.
        assert_eq!(marge(Some(90_000), Some(75_000)), Some(17));
        assert_eq!(marge(Some(85_000), Some(75_000)), Some(12));
        assert_eq!(marge(Some(75_000), Some(90_000)), Some(-20));
        assert_eq!(marge(Some(3), Some(4)), Some(-33));
        // Rangées par dossier : le titre, ses activités, puis ses sous-dossiers.
        let dire = |choix: Option<&str>, plie: &[&str]| {
            let acts = montrees(&r, &c, choix, "");
            rangees(&c, choix, &acts, |d| plie.contains(&d))
                .into_iter()
                .map(|x| match x {
                    Rangee::Titre {
                        dossier, nombre, ..
                    } => format!("{}:{nombre}", dossier.map_or("-", |d| &d.id)),
                    Rangee::Activite(a) => a.id.clone(),
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(dire(None, &[]), ["t:2", "b", "e:1", "a"]);
        assert_eq!(dire(None, &["t"]), ["t:2"]);
        assert_eq!(dire(None, &["e"]), ["t:2", "b", "e:1"]);
        assert_eq!(dire(Some("t"), &["t"]), ["b", "e:1", "a"]);
        assert_eq!(dire(Some("e"), &[]), ["a"]);
    }

    /// 25/12/2026 : l'ordre des activités se range à la main.
    #[test]
    fn activites_rangees_a_la_main() {
        let acte = |id: &str| Activity {
            id: id.into(),
            name: id.to_uppercase(),
            ..Default::default()
        };
        let mut r = Rates {
            activities: ["d", "b", "x", "a", "c"].map(acte).to_vec(),
            ..Default::default()
        };
        let mut c = Catalogue::default();
        c.dossiers.push(DossierCat {
            id: "t".into(),
            nom: "Tournage".into(),
            parent: None,
            part: None,
        });
        for i in ["a", "b", "c", "d"] {
            c.fiche_mut(i).dossier = Some("t".into());
        }
        let ordre = |r: &Rates, c: &Catalogue| {
            let mut v: Vec<&Activity> = r.activities.iter().collect();
            c.ordonner(&mut v);
            v.iter().map(|a| a.id.as_str()).collect::<String>()
        };
        let ids = |x: &[&str]| x.iter().map(|i| i.to_string()).collect::<Vec<_>>();
        // Rien de rangé : par nom, sans dossier à la fin.
        assert_eq!(ordre(&r, &c), "abcdx");
        c.ranger(&r, &ids(&["d"]), "b", false);
        assert_eq!(ordre(&r, &c), "adbcx");
        c.ranger(&r, &ids(&["a"]), "c", true);
        assert_eq!(ordre(&r, &c), "dbcax");
        // Plusieurs, cochées dans le désordre : elles gardent leur ordre entre elles.
        c.ranger(&r, &ids(&["a", "d"]), "b", true);
        assert_eq!(ordre(&r, &c), "bdacx");
        // Lâchée sur elle-même, ou sur une ligne qui bouge aussi : rien ne change.
        c.ranger(&r, &ids(&["d"]), "d", true);
        c.ranger(&r, &ids(&["d", "a"]), "a", false);
        assert_eq!(ordre(&r, &c), "bdacx");
        // D'un autre dossier : elle entre dans celui-ci, à sa place.
        c.ranger(&r, &ids(&["x"]), "d", false);
        assert_eq!(ordre(&r, &c), "bxdac");
        assert_eq!(c.fiche("x").unwrap().dossier.as_deref(), Some("t"));
        // Une nouvelle arrive à la fin.
        r.activities.push(acte("0"));
        c.fiche_mut("0").dossier = Some("t".into());
        assert_eq!(ordre(&r, &c), "bxdac0");
    }
}

#[cfg(test)]
mod tests_garde_fous {
    use super::*;

    #[test]
    fn code_automatique_et_ressemblances() {
        let (r, mut c) = demo(Rates::default(), 0);
        let tournage = c
            .dossiers
            .iter()
            .find(|d| d.parent.is_none() && crate::texte::fold(&d.nom).starts_with("tour"))
            .map(|d| d.id.clone());
        let code = c.code_suivant(tournage.as_deref());
        // Le préfixe déjà employé dans le dossier Tournage du jeu d'essai.
        assert!(code.starts_with("TRN-") && code != "TRN-001", "{code}");
        assert_eq!(c.code_suivant(None), "ACT-001");
        c.fiche_mut("x").code = "ACT-007".into();
        assert_eq!(c.code_suivant(None), "ACT-008");
        let un = r.activities.first().expect("une activité");
        let proches = ressemblantes(&r, &c, "nouvelle", &un.name);
        assert!(proches.iter().any(|a| a.id == un.id));
        assert!(ressemblantes(&r, &c, "nouvelle", "Zz").is_empty());
    }

    #[test]
    fn accord_cadre_et_langue() {
        let client = Some(ContactId(uuid::Uuid::from_u128(1)));
        let r = Rates {
            activities: vec![Activity {
                id: "a".into(),
                name: "Montage".into(),
                unit: Unit::Day,
                day: Some(60_000),
                ..Default::default()
            }],
            ..Default::default()
        };
        let mut c = Catalogue::default();
        let f = c.fiche_mut("a");
        f.nom_en = "Editing".into();
        f.accords = vec![PrixAccord {
            client,
            prix: 52_000,
            du: Some(100),
            au: Some(200),
            ..Default::default()
        }];
        let mut q = Quote {
            date: 150,
            lines: vec![Line {
                kind: LineKind::Activity("a".into()),
                description: "Montage".into(),
                unit: Unit::Day,
                price: 60_000,
                ..Default::default()
            }],
            ..Default::default()
        };
        assert_eq!(suivre_accords(&mut q, &c, &r), 0, "autre client");
        q.client.contact = client;
        assert_eq!(suivre_accords(&mut q, &c, &r), 1);
        assert_eq!((q.lines[0].price, q.lines[0].accord), (52_000, true));
        assert_eq!(suivre_accords(&mut q, &c, &r), 0);
        q.date = 201;
        suivre_accords(&mut q, &c, &r);
        assert_eq!((q.lines[0].price, q.lines[0].accord), (60_000, false));
        assert_eq!(c.fiche("a").unwrap().accords[0].etat(201), "Terminé");
        traduire(&mut q.lines, &c, &r, true);
        assert_eq!(q.lines[0].description, "Editing");
        traduire(&mut q.lines, &c, &r, false);
        assert_eq!(q.lines[0].description, "Montage");
    }

    #[test]
    fn suggestions_d_une_ligne() {
        let act = |id: &str, name: &str| Activity {
            id: id.into(),
            name: name.into(),
            ..Default::default()
        };
        let r = Rates {
            activities: vec![
                act("a", "Prémontage"),
                act("b", "Montage"),
                act("c", "Étalonnage et montage son"),
            ],
            ..Default::default()
        };
        let passe = [
            Line {
                kind: LineKind::Text,
                description: "Montage express".into(),
                ..Default::default()
            },
            Line {
                kind: LineKind::Activity("c".into()),
                ..Default::default()
            },
        ];
        let v = suggerer("MONT", &Catalogue::default(), &r, &passe, 8);
        let noms: Vec<String> = v
            .iter()
            .map(|s| match s {
                Suggestion::Activite { id, .. } => id.clone(),
                Suggestion::Ligne(l) => l.description.clone(),
            })
            .collect();
        assert_eq!(noms, ["c", "Montage express", "b", "a"]);
        assert!(suggerer(" ", &Catalogue::default(), &r, &passe, 8).is_empty());
    }
}
