//! Export et import complets d'une entreprise (décision D-57, étape 11).
//!
//! Une [`Archive`] tient toutes les fiches d'une entreprise (sortes `r.…`, `b…`, contacts et
//! lignes de projets), avec leur espace, et ses pièces jointes (justificatifs d'achat), chacune
//! avec son empreinte SHA-256. Elle sert à changer de base (autre serveur, autre hébergement),
//! à garder une copie hors du serveur, et à remplir un bac à sable.
//!
//! [`verifier`] contrôle une archive avant de l'importer : liens entre fiches (une piste et sa
//! personne, une facture et son devis, un achat et son fichier…), fichiers présents et intacts,
//! doublons. [`ecarts`] compare deux archives fiche par fiche : une entreprise exportée,
//! importée ailleurs puis réexportée doit donner la même archive (restitution).
//!
//! L'archive est en clair dans ce module : elle contient des données commerciales et
//! financières. L'app la chiffre avant de l'écrire sur le disque (mot de passe choisi à
//! l'export) ; le moteur ne lit ni n'écrit aucun fichier.

use crate::Refus;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

/// Version du format de l'archive.
pub const FORMAT: u32 = 1;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Archive {
    pub format: u32,
    /// Toujours « reelin ».
    pub app: String,
    /// Le nom de l'entreprise exportée.
    pub entreprise: String,
    /// Instant de l'export (millisecondes depuis 1970).
    pub cree: i64,
    pub fiches: Vec<Ligne>,
    pub fichiers: Vec<Fichier>,
}

/// Une fiche : sa sorte, son identifiant, son espace d'origine et son contenu JSON.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ligne {
    pub sorte: String,
    pub id: String,
    pub espace: String,
    pub contenu: Value,
}

/// Une pièce jointe : sa clé (celle que citent les fiches), son nom, sa taille, son empreinte
/// et son contenu en base64.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Fichier {
    pub cle: String,
    pub nom: String,
    pub taille: u64,
    pub sha256: String,
    pub donnees: String,
}

/// SHA-256 en hexadécimal.
pub fn empreinte(octets: &[u8]) -> String {
    data_encoding::HEXLOWER.encode(&Sha256::digest(octets))
}

impl Fichier {
    pub fn de(cle: &str, nom: &str, octets: &[u8]) -> Fichier {
        Fichier {
            cle: cle.to_owned(),
            nom: nom.to_owned(),
            taille: octets.len() as u64,
            sha256: empreinte(octets),
            donnees: data_encoding::BASE64.encode(octets),
        }
    }
    /// Le contenu, vérifié contre sa taille et son empreinte.
    pub fn octets(&self) -> Result<Vec<u8>, Refus> {
        let o = data_encoding::BASE64
            .decode(self.donnees.as_bytes())
            .map_err(|_| Refus::Champ(format!("Fichier illisible : {}", self.nom)))?;
        if o.len() as u64 != self.taille || empreinte(&o) != self.sha256 {
            return Err(Refus::Champ(format!("Fichier abîmé : {}", self.nom)));
        }
        Ok(o)
    }
}

impl Archive {
    pub fn nouvelle(entreprise: &str, cree: i64) -> Archive {
        Archive {
            format: FORMAT,
            app: "reelin".into(),
            entreprise: entreprise.to_owned(),
            cree,
            ..Default::default()
        }
    }
    /// Ajoute une fiche (une seule par sorte et identifiant : la dernière gagne).
    pub fn ajouter(&mut self, sorte: &str, id: &str, espace: &str, contenu: Value) {
        self.fiches.retain(|l| !(l.sorte == sorte && l.id == id));
        self.fiches.push(Ligne {
            sorte: sorte.to_owned(),
            id: id.to_owned(),
            espace: espace.to_owned(),
            contenu,
        });
    }
    /// En JSON (l'app le chiffre ensuite).
    pub fn en_json(&self) -> Result<Vec<u8>, Refus> {
        serde_json::to_vec(self).map_err(|e| Refus::Champ(e.to_string()))
    }
    /// Relue depuis le JSON ; refusée si elle n'est pas de Reelin ou d'un format plus récent.
    pub fn depuis_json(octets: &[u8]) -> Result<Archive, Refus> {
        let a: Archive = serde_json::from_slice(octets)
            .map_err(|_| Refus::Champ("Ce fichier n'est pas une archive de Reelin.".into()))?;
        if a.app != "reelin" {
            return Err(Refus::Champ(
                "Ce fichier n'est pas une archive de Reelin.".into(),
            ));
        }
        if a.format > FORMAT {
            return Err(Refus::Champ(
                "Archive faite par une version plus récente de Reelin.".into(),
            ));
        }
        Ok(a)
    }
}

/// Ce que [`verifier`] constate.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Verification {
    pub par_sorte: BTreeMap<String, usize>,
    /// « r.lead l1 → personne p9 » : une fiche cite une autre fiche absente de l'archive.
    pub liens_casses: Vec<String>,
    pub fichiers_manquants: Vec<String>,
    pub fichiers_abimes: Vec<String>,
    pub doublons: Vec<String>,
}

impl Verification {
    pub fn complete(&self) -> bool {
        self.liens_casses.is_empty()
            && self.fichiers_manquants.is_empty()
            && self.fichiers_abimes.is_empty()
            && self.doublons.is_empty()
    }
}

const PERSONNES: &[&str] = &["contact", "r.person"];
const SOCIETES: &[&str] = &["contact", "r.company"];
const DOSSIERS: &[&str] = &["projet", "r.dossier", "bproj"];

/// Les liens connus : (sorte, champ, sortes possibles de la cible). Un champ qui contient un
/// tableau cite chaque élément.
const LIENS: &[(&str, &str, &[&str])] = &[
    ("r.lead", "personne", PERSONNES),
    ("r.lead", "marque", &["r.brand"]),
    ("r.lead", "dossier", &["r.dossier"]),
    ("r.activity", "piste", &["r.lead"]),
    ("r.activity", "personne", PERSONNES),
    ("r.activity", "dossier", &["r.dossier"]),
    ("r.fact", "personne", PERSONNES),
    ("r.fact", "societe", SOCIETES),
    ("r.dossier", "societe", SOCIETES),
    ("r.dossier", "contact", PERSONNES),
    ("r.dossier", "marque", &["r.brand"]),
    ("bquote", "project", DOSSIERS),
    ("bquote", "invoices", &["binvoice"]),
    ("binvoice", "quote", &["bquote"]),
    ("binvoice", "project", DOSSIERS),
    ("binvoice", "rebilled", &["bpurchase"]),
    ("bpurchase", "project", DOSSIERS),
    ("bpurchase", "rebilled_on", &["binvoice"]),
    ("r.emission", "facture", &["binvoice"]),
    ("r.order", "projet", DOSSIERS),
    ("r.order", "achat", &["bpurchase"]),
    ("r.transmission", "facture", &["binvoice"]),
    ("r.received", "achat", &["bpurchase"]),
];

/// L'identifiant sous lequel une fiche est citée (une fiche `bproj` l'est par sa page).
fn cite_par(l: &Ligne) -> String {
    match l.sorte.as_str() {
        "bproj" => l.contenu["page"].as_str().unwrap_or(&l.id).to_owned(),
        _ => l.id.clone(),
    }
}

fn cibles(v: &Value) -> Vec<String> {
    match v {
        Value::String(s) if !s.is_empty() => vec![s.clone()],
        Value::Array(a) => a.iter().flat_map(cibles).collect(),
        _ => vec![],
    }
}

/// Contrôle une archive : liens, fichiers, doublons.
pub fn verifier(a: &Archive) -> Verification {
    let mut v = Verification::default();
    let mut index: BTreeMap<&str, BTreeSet<String>> = BTreeMap::new();
    let mut vus = BTreeSet::new();
    for l in &a.fiches {
        *v.par_sorte.entry(l.sorte.clone()).or_default() += 1;
        index.entry(&l.sorte).or_default().insert(cite_par(l));
        if !vus.insert((l.sorte.as_str(), l.id.as_str())) {
            v.doublons.push(format!("{} {}", l.sorte, l.id));
        }
    }
    let existe = |sortes: &[&str], id: &str| {
        sortes
            .iter()
            .any(|s| index.get(s).is_some_and(|i| i.contains(id)))
    };
    for l in &a.fiches {
        for (sorte, champ, vers) in LIENS {
            if l.sorte != *sorte {
                continue;
            }
            for c in cibles(&l.contenu[*champ]) {
                if !existe(vers, &c) {
                    v.liens_casses
                        .push(format!("{} {} → {champ} {c}", l.sorte, l.id));
                }
            }
        }
        // Un avoir cite la facture qu'il annule.
        if l.sorte == "binvoice"
            && l.contenu["kind"]["t"] == "credit"
            && let Some(c) = l.contenu["kind"]["v"].as_str()
            && !existe(&["binvoice"], c)
        {
            v.liens_casses
                .push(format!("binvoice {} → avoir de {c}", l.id));
        }
        // Le fichier d'un achat ou d'une facture reçue : [clé, nom].
        let joint = match l.sorte.as_str() {
            "bpurchase" => &l.contenu["file"][0],
            "r.received" => &l.contenu["fichier"][0],
            _ => &Value::Null,
        };
        if let Some(cle) = joint.as_str()
            && !a.fichiers.iter().any(|f| f.cle == cle)
        {
            v.fichiers_manquants
                .push(format!("{} {} → {cle}", l.sorte, l.id));
        }
    }
    for f in &a.fichiers {
        if f.octets().is_err() {
            v.fichiers_abimes.push(f.nom.clone());
        }
    }
    v
}

/// Les fiches qui tiennent un secret ou une adresse interne : elles ne se reprennent pas.
const JAMAIS: &[&str] = &["r.key", "bspace", "bshared"];

/// L'identifiant que reprend une fiche effacée : le serveur refuse pour toujours l'ancien. Le même
/// à chaque reprise, donc la refaire ne double rien ; effacée encore, elle en prend un autre.
fn remplacant(id: &str, effaces: &BTreeSet<String>) -> String {
    let mut neuf = id.to_owned();
    while effaces.contains(&neuf) {
        let mut o = [0; 16];
        o.copy_from_slice(&Sha256::digest(format!("reprise {neuf}"))[..16]);
        neuf = uuid::Builder::from_random_bytes(o).into_uuid().to_string();
    }
    neuf
}

/// L'archive où les fiches effacées de l'entreprise (`effaces` : leurs identifiants) en prennent un
/// nouveau, dans leurs liens comme dans leurs fichiers.
pub fn renouveler(a: Archive, effaces: &BTreeSet<String>) -> Archive {
    let mut ids: BTreeSet<&str> = a.fiches.iter().map(|l| l.id.as_str()).collect();
    ids.extend(a.fichiers.iter().map(|f| f.cle.as_str()));
    let neufs: BTreeMap<String, String> = ids
        .into_iter()
        .filter(|id| effaces.contains(*id) && uuid::Uuid::parse_str(id).is_ok())
        .map(|id| (id.to_owned(), remplacant(id, effaces)))
        .collect();
    if neufs.is_empty() {
        return a;
    }
    fn suivre(v: &mut Value, neufs: &BTreeMap<String, String>) {
        match v {
            Value::String(s) => {
                for (ancien, neuf) in neufs {
                    if s.contains(ancien.as_str()) {
                        *s = s.replace(ancien.as_str(), neuf);
                    }
                }
            }
            Value::Array(a) => a.iter_mut().for_each(|x| suivre(x, neufs)),
            Value::Object(o) => o.values_mut().for_each(|x| suivre(x, neufs)),
            _ => {}
        }
    }
    let mut a = a;
    for l in &mut a.fiches {
        let mut id = Value::String(std::mem::take(&mut l.id));
        suivre(&mut id, &neufs);
        l.id = id.as_str().unwrap_or_default().to_owned();
        suivre(&mut l.contenu, &neufs);
    }
    for f in &mut a.fichiers {
        if let Some(n) = neufs.get(&f.cle) {
            f.cle = n.clone();
        }
    }
    a
}

/// Ce qu'une archive ajouterait à une entreprise.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reprise {
    pub fiches: Vec<Ligne>,
    pub fichiers: Vec<Fichier>,
    /// Fiches déjà là, laissées telles quelles.
    pub deja: usize,
    /// Numéros de devis, de facture ou de dossier déjà pris ici par une autre fiche.
    pub numeros_pris: Vec<String>,
}

/// Le numéro d'une fiche numérotée, avec sa série.
fn numero(l: &Ligne) -> Option<(&'static str, String)> {
    let (serie, champ) = match l.sorte.as_str() {
        "bquote" => ("Devis", "number"),
        "binvoice" => ("Facture", "number"),
        "r.order" => ("Commande", "numero"),
        "projet" => ("Dossier", "no"),
        _ => return None,
    };
    let n = l.contenu[champ].as_str()?.trim();
    (!n.is_empty() && n != "0").then(|| (serie, n.to_owned()))
}

/// Compare une archive à l'entreprise ouverte : seules les fiches absentes sont à ajouter, rien
/// de ce qui existe ne change. Refaire la même reprise n'ajoute donc rien. Un réglage jamais
/// touché ici (`modifie` à zéro), mais réglé dans l'archive, est à reprendre.
pub fn reprise(a: &Archive, ici: &Archive) -> Reprise {
    let touchee = |l: &Ligne| l.contenu["modifie"].as_i64() != Some(0);
    let la: BTreeMap<(&str, &str), bool> = ici
        .fiches
        .iter()
        .map(|l| ((l.sorte.as_str(), l.id.as_str()), touchee(l)))
        .collect();
    let pris: BTreeMap<_, _> = ici
        .fiches
        .iter()
        .filter_map(|l| Some((numero(l)?, l.id.as_str())))
        .collect();
    let mut r = Reprise::default();
    for l in &a.fiches {
        if JAMAIS.contains(&l.sorte.as_str()) {
            continue;
        }
        if la
            .get(&(l.sorte.as_str(), l.id.as_str()))
            .is_some_and(|t| *t || !touchee(l))
        {
            r.deja += 1;
            continue;
        }
        if let Some(n) = numero(l)
            && pris.get(&n).is_some_and(|id| *id != l.id)
        {
            r.numeros_pris.push(format!("{} {}", n.0, n.1));
        }
        r.fiches.push(l.clone());
    }
    // Les seuls fichiers que citent les fiches ajoutées.
    let cites: String = r.fiches.iter().map(|l| l.contenu.to_string()).collect();
    r.fichiers = (a.fichiers.iter().filter(|f| cites.contains(&f.cle)))
        .cloned()
        .collect();
    r
}

/// Les différences entre deux archives (fiches et fichiers), pour vérifier une restitution :
/// vide si tout est revenu à l'identique.
pub fn ecarts(avant: &Archive, apres: &Archive) -> Vec<String> {
    let cle = |l: &Ligne| (l.sorte.clone(), l.id.clone());
    let a: BTreeMap<_, _> = avant.fiches.iter().map(|l| (cle(l), &l.contenu)).collect();
    let b: BTreeMap<_, _> = apres.fiches.iter().map(|l| (cle(l), &l.contenu)).collect();
    let mut out = vec![];
    for (k, va) in &a {
        match b.get(k) {
            None => out.push(format!("manque {} {}", k.0, k.1)),
            Some(vb) if vb != va => out.push(format!("différente {} {}", k.0, k.1)),
            Some(_) => {}
        }
    }
    for k in b.keys().filter(|k| !a.contains_key(*k)) {
        out.push(format!("en trop {} {}", k.0, k.1));
    }
    let fa: BTreeMap<_, _> = avant.fichiers.iter().map(|f| (&f.cle, &f.sha256)).collect();
    let fb: BTreeMap<_, _> = apres.fichiers.iter().map(|f| (&f.cle, &f.sha256)).collect();
    for (k, h) in &fa {
        match fb.get(k) {
            None => out.push(format!("fichier manquant {k}")),
            Some(h2) if h2 != h => out.push(format!("fichier différent {k}")),
            Some(_) => {}
        }
    }
    for k in fb.keys().filter(|k| !fa.contains_key(*k)) {
        out.push(format!("fichier en trop {k}"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reprise_sans_rien_ecraser() {
        let mut a = exemple();
        a.ajouter("r.key", "c1", "reelin", json!({"id": "c1"}));
        a.ajouter("r.settings", "reglages", "reelin", json!({"modifie": 9}));
        a.ajouter("bquote", "q9", "fact", json!({"number": "D-2027-001"}));
        let mut ici = Archive::nouvelle("Ailleurs", 2);
        ici.ajouter("r.settings", "reglages", "reelin", json!({"modifie": 0}));
        ici.ajouter("r.brand", "m1", "reelin", json!({"modifie": 5}));
        ici.ajouter("bquote", "autre", "f", json!({"number": "D-2027-001"}));
        let r = reprise(&a, &ici);
        assert_eq!(r.deja, 1, "la marque est déjà là");
        assert_eq!(r.numeros_pris, ["Devis D-2027-001"]);
        assert!(r.fiches.iter().any(|l| l.sorte == "r.settings"));
        assert!(r.fiches.iter().all(|l| l.sorte != "r.key"));
        // Reprise faite, plus rien à reprendre.
        assert!(reprise(&a, &a).numeros_pris.is_empty());
        ici = a.clone();
        assert!(reprise(&a, &ici).fiches.is_empty());
    }

    fn exemple() -> Archive {
        let mut a = Archive::nouvelle("Exemple Studio", 1);
        a.ajouter(
            "contact",
            "p1",
            "prospection",
            json!({"id": "p1", "name": "Claire EXEMPLE"}),
        );
        a.ajouter(
            "r.brand",
            "m1",
            "reelin",
            json!({"id": "m1", "nom": "Marque Exemple"}),
        );
        a.ajouter(
            "r.lead",
            "l1",
            "reelin",
            json!({"id": "l1", "personne": "p1", "marque": "m1", "dossier": null}),
        );
        a.ajouter(
            "r.dossier",
            "d1",
            "reelin",
            json!({"id": "d1", "societe": null, "marque": "m1"}),
        );
        a.ajouter(
            "bquote",
            "q1",
            "fact",
            json!({"id": "q1", "project": "d1", "invoices": ["f1"]}),
        );
        a.ajouter("binvoice", "f1", "fact", json!({"id": "f1", "quote": "q1", "project": "d1", "kind": {"t": "full"}, "rebilled": []}));
        a.ajouter(
            "binvoice",
            "f2",
            "fact",
            json!({"id": "f2", "quote": null, "kind": {"t": "credit", "v": "f1"}}),
        );
        a.ajouter("bpurchase", "a1", "fact", json!({"id": "a1", "project": "d1", "file": ["blob-1", "facture.pdf"], "rebilled_on": null}));
        a.ajouter(
            "r.emission",
            "f1",
            "fact",
            json!({"id": "f1", "facture": "f1"}),
        );
        a.fichiers
            .push(Fichier::de("blob-1", "facture.pdf", b"%PDF-1.7 exemple"));
        a
    }

    #[test]
    fn une_archive_complete_et_relue() {
        let a = exemple();
        let v = verifier(&a);
        assert!(v.complete(), "{v:?}");
        assert_eq!(v.par_sorte["binvoice"], 2);
        let relue = Archive::depuis_json(&a.en_json().unwrap()).unwrap();
        assert_eq!(relue, a);
        assert!(ecarts(&a, &relue).is_empty());
        assert_eq!(relue.fichiers[0].octets().unwrap(), b"%PDF-1.7 exemple");
    }

    #[test]
    fn liens_fichiers_et_doublons_signales() {
        let mut a = exemple();
        a.ajouter(
            "r.lead",
            "l2",
            "reelin",
            json!({"id": "l2", "personne": "p9", "marque": "m1"}),
        );
        a.ajouter(
            "binvoice",
            "f3",
            "fact",
            json!({"id": "f3", "kind": {"t": "credit", "v": "f9"}}),
        );
        a.ajouter(
            "bpurchase",
            "a2",
            "fact",
            json!({"id": "a2", "file": ["blob-9", "x.pdf"]}),
        );
        a.fichiers.push(Fichier {
            donnees: "AAAA".into(),
            ..Fichier::de("blob-2", "abime.pdf", b"abc")
        });
        a.fiches.push(a.fiches[0].clone());
        let v = verifier(&a);
        assert_eq!(
            v.liens_casses,
            ["r.lead l2 → personne p9", "binvoice f3 → avoir de f9"]
        );
        assert_eq!(v.fichiers_manquants, ["bpurchase a2 → blob-9"]);
        assert_eq!(v.fichiers_abimes, ["abime.pdf"]);
        assert_eq!(v.doublons, ["contact p1"]);
        assert!(!v.complete());
    }

    #[test]
    fn restitution_comparee() {
        let a = exemple();
        let mut b = a.clone();
        b.fiches.retain(|l| l.id != "l1");
        b.ajouter(
            "r.brand",
            "m1",
            "reelin",
            json!({"id": "m1", "nom": "Autre"}),
        );
        b.ajouter("r.brand", "m2", "reelin", json!({"id": "m2"}));
        b.fichiers[0] = Fichier::de("blob-1", "facture.pdf", b"autre");
        assert_eq!(
            ecarts(&a, &b),
            [
                "différente r.brand m1",
                "manque r.lead l1",
                "en trop r.brand m2",
                "fichier différent blob-1"
            ]
        );
    }

    #[test]
    fn archives_etrangeres_ou_plus_recentes_refusees() {
        assert!(Archive::depuis_json(b"{}").is_err());
        assert!(Archive::depuis_json(b"pas du json").is_err());
        let mut a = Archive::nouvelle("X", 1);
        a.format = FORMAT + 1;
        assert!(Archive::depuis_json(&a.en_json().unwrap()).is_err());
    }

    /// Une fiche effacée revient sous un autre identifiant, ses liens avec ; refaire la reprise ne
    /// la double pas.
    #[test]
    fn une_fiche_effacee_revient_sous_un_autre_identifiant() {
        let (devis, facture) = (
            "018f0000-0000-7000-8000-000000000001",
            "018f0000-0000-7000-8000-000000000002",
        );
        let mut a = Archive::nouvelle("Exemple", 1);
        a.ajouter("bquote", devis, "", serde_json::json!({"id": devis}));
        a.ajouter(
            "binvoice",
            facture,
            "",
            serde_json::json!({"id": facture, "quote": devis}),
        );
        let mut effaces = BTreeSet::from([devis.to_owned()]);
        let b = renouveler(a.clone(), &effaces);
        assert_ne!(b.fiches[0].id, devis);
        assert_eq!(b.fiches[0].contenu["id"], b.fiches[0].id);
        assert_eq!(b.fiches[1].contenu["quote"], b.fiches[0].id);
        assert_eq!(b.fiches[1].id, facture);
        assert_eq!(renouveler(a.clone(), &effaces), b);
        assert!(
            reprise(&renouveler(a.clone(), &effaces), &b)
                .fiches
                .is_empty()
        );
        // Effacée encore : encore un autre.
        effaces.insert(b.fiches[0].id.clone());
        let c = renouveler(a.clone(), &effaces);
        assert!(c.fiches[0].id != b.fiches[0].id && c.fiches[0].id != devis);
        assert_eq!(renouveler(a.clone(), &BTreeSet::new()), a);
    }
}
