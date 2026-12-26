//! L'import des tableaux de prospection (Excel, CSV), sans IA (L-18) : reconnaître les colonnes
//! par leur titre puis par leur contenu, traduire statuts, marques et personnes, repérer les
//! doublons, puis tout faire entrer d'un coup, avec retour en arrière. La lecture du fichier
//! lui-même est faite par l'app ; ici, des cellules en texte.

use crate::base::Base;
use crate::model::*;
use crate::texte::fold;
use crate::{Refus, new_id, rules};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

/// Une feuille du classeur, cellules en texte (dates en `AAAA-MM-JJ`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Feuille {
    pub nom: String,
    pub lignes: Vec<Vec<String>>,
}

/// Ce que contient une colonne.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Champ {
    Prenom,
    Nom,
    /// Prénom et nom dans la même case.
    NomComplet,
    Poste,
    Societe,
    /// Profil LinkedIn ou e-mail : trié case par case, selon ce qu'elle contient.
    Lien,
    Telephone,
    Marque,
    Statut,
    Responsable,
    Envoi,
    Cible,
    Secteur,
    Ville,
    Priorite,
    /// Le message prêt à partir ; à défaut, l'invitation puis le message 2.
    Message,
    Invitation,
    Message2,
    Action,
    Echeance,
    DerniereAction,
    /// Plusieurs colonnes possibles : tout est gardé dans l'historique de la piste.
    Note,
    Ignorer,
}

impl Champ {
    pub const TOUS: [Champ; 23] = [
        Champ::Ignorer,
        Champ::Prenom,
        Champ::Nom,
        Champ::NomComplet,
        Champ::Poste,
        Champ::Societe,
        Champ::Lien,
        Champ::Telephone,
        Champ::Marque,
        Champ::Statut,
        Champ::Responsable,
        Champ::Envoi,
        Champ::Cible,
        Champ::Secteur,
        Champ::Ville,
        Champ::Priorite,
        Champ::Message,
        Champ::Invitation,
        Champ::Message2,
        Champ::Action,
        Champ::Echeance,
        Champ::DerniereAction,
        Champ::Note,
    ];
    pub fn libelle(self) -> &'static str {
        match self {
            Champ::Prenom => "Prénom",
            Champ::Nom => "Nom",
            Champ::NomComplet => "Prénom et nom",
            Champ::Poste => "Poste",
            Champ::Societe => "Société",
            Champ::Lien => "LinkedIn ou e-mail",
            Champ::Telephone => "Téléphone",
            Champ::Marque => "Marque",
            Champ::Statut => "Statut",
            Champ::Responsable => "Responsable",
            Champ::Envoi => "Compte d'envoi",
            Champ::Cible => "Type de cible",
            Champ::Secteur => "Secteur",
            Champ::Ville => "Ville",
            Champ::Priorite => "Priorité",
            Champ::Message => "Message à envoyer",
            Champ::Invitation => "Note d'invitation",
            Champ::Message2 => "Message 2",
            Champ::Action => "Prochaine action",
            Champ::Echeance => "Date prochaine action",
            Champ::DerniereAction => "Date dernière action",
            Champ::Note => "Notes",
            Champ::Ignorer => "Ne pas importer",
        }
    }
    /// Un seul titre par champ, sauf le lien (LinkedIn et e-mail) et les notes.
    fn unique(self) -> bool {
        !matches!(self, Champ::Lien | Champ::Note | Champ::Ignorer)
    }
}

/// Un titre réduit à ses mots : sans accent, casse, ponctuation ni parenthèses.
fn cle(s: &str) -> String {
    let sans = match (s.find('('), s.trim_start().starts_with('(')) {
        (Some(i), false) => &s[..i],
        _ => s,
    };
    let t: String = fold(sans)
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect();
    t.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Le champ d'une colonne d'après son seul titre.
pub fn champ_du_titre(titre: &str) -> Option<Champ> {
    let t = cle(titre);
    Some(match t.as_str() {
        "prenom" | "first name" | "firstname" | "given name" => Champ::Prenom,
        "nom" | "last name" | "lastname" | "nom de famille" | "family name" => Champ::Nom,
        "nom complet" | "prenom nom" | "nom prenom" | "prenom et nom" | "nom et prenom"
        | "name" | "full name" | "contact" | "personne" | "interlocuteur" => Champ::NomComplet,
        "poste" | "fonction" | "titre" | "title" | "job title" | "position" | "role" => {
            Champ::Poste
        }
        "societe" | "entreprise" | "company" | "company name" | "organisation" | "client"
        | "raison sociale" | "structure" | "agence" | "compte" => Champ::Societe,
        "linkedin" | "lien" | "url" | "profil" | "email" | "e mail" | "mail" | "courriel"
        | "adresse mail" | "adresse e mail" | "email address" => Champ::Lien,
        "telephone" | "tel" | "mobile" | "portable" | "phone" | "tel portable" => Champ::Telephone,
        "marque" | "offre" | "brand" => Champ::Marque,
        "statut" | "status" | "etat" | "etape" | "avancement" => Champ::Statut,
        "responsable" | "qui" | "suivi par" | "commercial" | "owner" | "en charge"
        | "attribue a" => Champ::Responsable,
        "compte d envoi" | "compte envoi" | "envoye par" => Champ::Envoi,
        "cible" | "type de cible" | "type" | "categorie" => Champ::Cible,
        "secteur" | "activite" | "industrie" | "secteur d activite" | "industry" => Champ::Secteur,
        "ville" | "localisation" | "lieu" | "location" | "region" | "zone" => Champ::Ville,
        "priorite" | "vague" | "priority" => Champ::Priorite,
        "message a envoyer" | "message" => Champ::Message,
        "note d invitation" | "invitation" | "message 1" | "message d invitation" => {
            Champ::Invitation
        }
        "message 2" => Champ::Message2,
        "prochaine action" | "action" | "a faire" | "next step" => Champ::Action,
        "date prochaine action"
        | "date de relance"
        | "relance"
        | "echeance"
        | "date relance"
        | "a relancer le" => Champ::Echeance,
        "date derniere action"
        | "derniere action"
        | "date envoi"
        | "date d envoi"
        | "dernier contact"
        | "date" => Champ::DerniereAction,
        "notes"
        | "note"
        | "commentaire"
        | "commentaires"
        | "remarque"
        | "remarques"
        | "historique"
        | "etape convenue"
        | "autre marque souhaitee"
        | "observations"
        | "date convenue" => Champ::Note,
        // Les colonnes calculées d'un tableau de suivi : connues, et sans intérêt ici.
        "quand"
        | "actif"
        | "doublon"
        | "societe deja suivie"
        | "source"
        | "confiance"
        | "connected on" => Champ::Ignorer,
        _ if t.contains("linkedin") || t.contains("e mail") || t.contains("email") => Champ::Lien,
        _ if t.starts_with("telephone") => Champ::Telephone,
        _ if t.starts_with("prochaine action") => Champ::Action,
        _ if t.starts_with("commentaire") || t.starts_with("note") => Champ::Note,
        _ => return None,
    })
}

/// Les correspondances apprises : proposées d'office à l'import suivant (fiche `r.mapping`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Correspondances {
    pub id: String,
    /// Titre de colonne (réduit) → champ.
    pub colonnes: BTreeMap<String, Champ>,
    /// Statut du fichier (réduit) → étape de Reelin.
    pub statuts: BTreeMap<String, Traduit>,
    /// Marque du fichier → identifiant de la marque.
    pub marques: BTreeMap<String, String>,
    /// Personne du fichier → prénom affiché dans Reelin.
    pub personnes: BTreeMap<String, String>,
    pub modifie: i64,
}

impl Default for Correspondances {
    fn default() -> Self {
        Correspondances {
            id: "import".into(),
            colonnes: Default::default(),
            statuts: Default::default(),
            marques: Default::default(),
            personnes: Default::default(),
            modifie: 0,
        }
    }
}

impl Fiche for Correspondances {
    const SORTE: &'static str = "r.mapping";
    fn id(&self) -> &str {
        &self.id
    }
    fn modifie(&self) -> i64 {
        self.modifie
    }
}

/// Un statut du fichier, dans les mots de Reelin.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Traduit {
    #[default]
    AInviter,
    AQualifier,
    Invitee,
    Connectee,
    ARelancer,
    EnDiscussion,
    EnPause,
    Devis,
    Gagnee,
    Perdue,
    SansSuite,
    NePlusContacter,
}

impl Traduit {
    pub const TOUS: [Traduit; 12] = [
        Traduit::AInviter,
        Traduit::AQualifier,
        Traduit::Invitee,
        Traduit::Connectee,
        Traduit::ARelancer,
        Traduit::EnDiscussion,
        Traduit::EnPause,
        Traduit::Devis,
        Traduit::Gagnee,
        Traduit::Perdue,
        Traduit::SansSuite,
        Traduit::NePlusContacter,
    ];
    pub fn libelle(self) -> &'static str {
        match self {
            Traduit::AInviter => "À inviter",
            Traduit::AQualifier => "À inviter, à vérifier",
            Traduit::Invitee => "Invitée",
            Traduit::Connectee => "Connectée",
            Traduit::ARelancer => "Connectée, à relancer",
            Traduit::EnDiscussion => "En discussion",
            Traduit::EnPause => "Connectée, en pause",
            Traduit::Devis => "Devis",
            Traduit::Gagnee => "Gagnée",
            Traduit::Perdue => "Perdue",
            Traduit::SansSuite => "Sans suite",
            Traduit::NePlusContacter => "Ne plus contacter",
        }
    }
    fn statut(self) -> Statut {
        match self {
            Traduit::AInviter | Traduit::AQualifier => Statut::AInviter,
            Traduit::Invitee => Statut::Invitee,
            Traduit::Connectee | Traduit::ARelancer | Traduit::EnPause => Statut::Connectee,
            Traduit::EnDiscussion => Statut::EnDiscussion,
            Traduit::Devis => Statut::Devis,
            Traduit::Gagnee => Statut::Gagnee,
            Traduit::Perdue => Statut::Perdue,
            Traduit::SansSuite | Traduit::NePlusContacter => Statut::SansSuite,
        }
    }
    /// La prochaine action quand le fichier n'en dit rien.
    fn action(self) -> &'static str {
        match self {
            Traduit::AInviter => "Inviter",
            Traduit::AQualifier => "Vérifier la fiche",
            Traduit::Invitee => "Relancer l'invitation",
            Traduit::Connectee => "Premier message",
            Traduit::ARelancer => "Relancer",
            Traduit::EnDiscussion => "Proposer un rendez-vous",
            Traduit::EnPause => "Reprendre contact",
            Traduit::Devis => "Suivre le devis",
            _ => "",
        }
    }
}

/// Le sens d'un statut courant ; `None` : inconnu, à demander.
pub fn statut_connu(s: &str) -> Option<Traduit> {
    let t = cle(s);
    let contient = |mots: &[&str]| mots.iter().any(|m| t.contains(m));
    Some(if t.is_empty() {
        Traduit::AInviter
    } else if contient(&["ne plus contacter", "opposition", "desinscri", "stop"]) {
        Traduit::NePlusContacter
    } else if contient(&["perdu", "refus", "pas interesse"]) {
        Traduit::Perdue
    } else if contient(&["sans suite", "abandon"]) {
        Traduit::SansSuite
    } else if contient(&["gagne", "signe"]) {
        Traduit::Gagnee
    } else if contient(&["devis", "proposition envoyee"]) {
        Traduit::Devis
    } else if contient(&["repondu", "discussion", "rendez vous", "rdv"]) {
        Traduit::EnDiscussion
    } else if contient(&["pause"]) {
        Traduit::EnPause
    } else if contient(&["qualifier"]) {
        Traduit::AQualifier
    } else if contient(&["invitation envoyee", "invite envoye", "en attente"]) || t == "invitee" {
        Traduit::Invitee
    } else if contient(&["relanc", "message envoye"]) {
        Traduit::ARelancer
    } else if contient(&["accepte", "connecte"]) {
        Traduit::Connectee
    } else if contient(&["a contacter", "a inviter", "abonne", "nouveau"]) {
        Traduit::AInviter
    } else {
        return None;
    })
}

fn cible_connue(s: &str) -> Option<Cible> {
    let t = cle(s);
    if t.contains("ancien") {
        Some(Cible::AncienClient)
    } else if t.contains("agence") {
        Some(Cible::Agence)
    } else if t.contains("annonceur") || t.contains("client direct") {
        Some(Cible::Annonceur)
    } else {
        None
    }
}

/// Une date d'un tableur : `AAAA-MM-JJ`, `JJ/MM/AAAA`, ou le nombre de jours d'Excel.
pub fn date_de(s: &str) -> Option<String> {
    let s = s.trim();
    if let Ok(n) = s.parse::<f64>() {
        // 25569 : le 1er janvier 1970 pour Excel. De 1990 à 2100 : au-delà, ce n'est pas une date.
        return (32874.0..73051.0)
            .contains(&n)
            .then(|| rules::jour_de((n as i64 - 25_569) * 86_400_000));
    }
    let jour = s.split([' ', 'T']).next()?;
    let p: Vec<i64> = jour
        .split(['/', '-', '.'])
        .map(|x| x.parse().ok())
        .collect::<Option<_>>()?;
    let [a, m, b] = p[..] else { return None };
    let (y, d) = if a > 31 { (a, b) } else { (b, a) };
    let y = if y < 100 { y + 2000 } else { y };
    let j = format!("{y:04}-{m:02}-{d:02}");
    (rules::jour_de(rules::jours(&j)? * 86_400_000) == j).then_some(j)
}

/// Une feuille comprise : sa ligne de titres et le champ de chaque colonne.
#[derive(Clone, Debug, PartialEq)]
pub struct Lecture {
    pub entete: usize,
    pub titres: Vec<String>,
    pub champs: Vec<Champ>,
    /// Titres que Reelin n'a pas reconnus (non importés tant qu'on ne les désigne pas).
    pub inconnus: Vec<usize>,
}

/// Reconnaît une feuille ; `None` : aucune ligne de titres avec un nom de personne.
pub fn reconnaitre(f: &Feuille, appris: &Correspondances) -> Option<Lecture> {
    let champ = |titre: &String| {
        appris
            .colonnes
            .get(&cle(titre))
            .copied()
            .or_else(|| champ_du_titre(titre))
    };
    // La ligne de titres : parmi les 15 premières, celle où le plus de champs sont reconnus.
    let (entete, _) = f
        .lignes
        .iter()
        .take(15)
        .enumerate()
        .filter_map(|(i, l)| {
            let mut vus: Vec<Champ> = l.iter().filter_map(champ).collect();
            vus.sort();
            vus.dedup();
            let nomme = vus.contains(&Champ::Nom) || vus.contains(&Champ::NomComplet);
            (nomme && vus.len() >= 2).then_some((i, vus.len()))
        })
        .max_by_key(|(i, n)| (*n, std::cmp::Reverse(*i)))?;
    let titres: Vec<String> = f.lignes[entete].iter().map(|t| t.trim().into()).collect();
    let corps = &f.lignes[entete + 1..];
    let largeur = corps.iter().map(Vec::len).max().unwrap_or(0);
    let mut lecture = Lecture {
        entete,
        titres,
        champs: vec![],
        inconnus: vec![],
    };
    lecture
        .titres
        .resize(largeur.max(lecture.titres.len()), String::new());
    for c in 0..lecture.titres.len() {
        let lu = champ(&lecture.titres[c]);
        let mut trouve = match lu {
            Some(x) => x,
            // Titre inconnu : le contenu parle quand il est net (adresses, profils).
            None if part(corps, c, |v| v.contains('@') || v.contains("linkedin.com/")) > 0.5 => {
                Champ::Lien
            }
            None => {
                if !lecture.titres[c].is_empty() && part(corps, c, |_| true) > 0. {
                    lecture.inconnus.push(c);
                }
                Champ::Ignorer
            }
        };
        // Une colonne de boutons « Ouvrir » n'est pas une colonne de liens.
        if trouve == Champ::Lien && part(corps, c, |v| v.contains('@') || v.contains('/')) == 0. {
            trouve = Champ::Ignorer;
        }
        if trouve.unique() && lecture.champs.contains(&trouve) {
            trouve = Champ::Ignorer;
        }
        lecture.champs.push(trouve);
    }
    // « Nom » sans colonne « Prénom » : la case tient les deux.
    if !lecture.champs.contains(&Champ::Prenom)
        && let Some(i) = lecture.champs.iter().position(|c| *c == Champ::Nom)
    {
        lecture.champs[i] = Champ::NomComplet;
    }
    Some(lecture)
}

/// La part des cases remplies d'une colonne qui répondent à `test` (0 si la colonne est vide).
fn part(corps: &[Vec<String>], c: usize, test: impl Fn(&str) -> bool) -> f32 {
    let (mut n, mut oui) = (0u32, 0u32);
    for v in corps.iter().filter_map(|l| l.get(c)).map(|v| v.trim()) {
        if !v.is_empty() {
            n += 1;
            oui += u32::from(test(v));
        }
    }
    if n == 0 { 0. } else { oui as f32 / n as f32 }
}

/// La feuille à proposer : celle qui donne le plus de personnes, et à égalité la mieux remplie.
pub fn meilleure_feuille(feuilles: &[Feuille], appris: &Correspondances) -> Option<usize> {
    feuilles
        .iter()
        .enumerate()
        .filter_map(|(i, f)| {
            let l = reconnaitre(f, appris)?;
            let connus = l.champs.iter().filter(|c| **c != Champ::Ignorer).count();
            Some((lire(f, &l).len(), connus, std::cmp::Reverse(i)))
        })
        .max()
        .filter(|(n, ..)| *n > 0)
        .map(|(_, _, i)| i.0)
}

/// Une personne lue dans le fichier.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ligne {
    /// Numéro de ligne dans la feuille, comme dans Excel.
    pub numero: usize,
    pub prenom: String,
    pub nom: String,
    pub poste: String,
    pub societe: String,
    pub linkedin: String,
    pub email: String,
    pub telephone: String,
    pub marque: String,
    pub statut: String,
    pub responsable: String,
    pub envoi: String,
    pub cible: Option<Cible>,
    pub secteur: String,
    pub ville: String,
    pub priorite: String,
    pub message: String,
    pub action: String,
    pub echeance: Option<String>,
    pub derniere: Option<String>,
    pub notes: String,
    /// Son lien LinkedIn était celui d'une autre personne du fichier : retiré, fiche à vérifier.
    pub lien_retire: bool,
}

impl Ligne {
    pub fn nom_complet(&self) -> String {
        format!("{} {}", rules::prenom(&self.prenom), rules::nom(&self.nom))
            .trim()
            .to_owned()
    }
}

/// Lit les personnes d'une feuille reconnue (une ligne sans nom est passée).
pub fn lire(f: &Feuille, lecture: &Lecture) -> Vec<Ligne> {
    f.lignes
        .iter()
        .enumerate()
        .skip(lecture.entete + 1)
        .filter_map(|(i, cases)| {
            let mut l = Ligne {
                numero: i + 1,
                ..Default::default()
            };
            let (mut invitation, mut message2) = (String::new(), String::new());
            for (c, champ) in lecture.champs.iter().enumerate() {
                let v = cases.get(c).map(|v| v.trim()).unwrap_or_default();
                if v.is_empty() {
                    continue;
                }
                let v = v.to_owned();
                match champ {
                    Champ::Prenom => l.prenom = v,
                    Champ::Nom => l.nom = v,
                    Champ::NomComplet => (l.prenom, l.nom) = separer_nom(&v),
                    Champ::Poste => l.poste = v,
                    Champ::Societe => l.societe = v,
                    Champ::Lien if v.contains('@') => l.email = v,
                    Champ::Lien if crate::ia::profil_linkedin(&v) => l.linkedin = v,
                    Champ::Lien => {}
                    Champ::Telephone => l.telephone = v,
                    Champ::Marque => l.marque = v,
                    Champ::Statut => l.statut = v,
                    Champ::Responsable => l.responsable = v,
                    Champ::Envoi => l.envoi = v,
                    Champ::Cible => l.cible = cible_connue(&v),
                    Champ::Secteur => l.secteur = v,
                    Champ::Ville => l.ville = v,
                    Champ::Priorite => l.priorite = v,
                    Champ::Message => l.message = v,
                    Champ::Invitation => invitation = v,
                    Champ::Message2 => message2 = v,
                    Champ::Action => l.action = v,
                    Champ::Echeance => l.echeance = date_de(&v),
                    Champ::DerniereAction => l.derniere = date_de(&v),
                    Champ::Note => {
                        let titre = &lecture.titres[c];
                        if !l.notes.is_empty() {
                            l.notes.push('\n');
                        }
                        // Une date rangée dans une colonne de notes reste lisible.
                        let date = fold(titre).contains("date").then(|| date_de(&v)).flatten();
                        let v = date.unwrap_or(v);
                        l.notes.push_str(&format!("{titre} : {v}"));
                    }
                    Champ::Ignorer => {}
                }
            }
            if l.message.is_empty() {
                let invite = statut_connu(&l.statut)
                    .is_none_or(|s| matches!(s, Traduit::AInviter | Traduit::AQualifier));
                l.message = if invite { invitation } else { message2 };
            }
            // Un tableau tient souvent des lignes de total ou des cases à zéro.
            let nomme = l.nom.chars().any(char::is_alphabetic);
            nomme.then_some(l)
        })
        .collect()
}

/// « Claire DUVAL » → (Claire, DUVAL) ; le nom est la partie en majuscules, sinon le dernier mot.
pub fn separer_nom(s: &str) -> (String, String) {
    let mots: Vec<&str> = s.split_whitespace().collect();
    let est_maj = |w: &&str| {
        w.chars().count() > 1
            && w.chars().any(char::is_alphabetic)
            && w.chars().all(|c| !c.is_lowercase())
    };
    match mots[..] {
        [] => Default::default(),
        [seul] => (String::new(), seul.to_owned()),
        _ => {
            let majuscules = mots.iter().filter(|w| est_maj(w)).count();
            // « DUVAL Claire » : le nom en tête, le prénom ensuite.
            if majuscules > 0 && majuscules < mots.len() && est_maj(&mots[0]) {
                let i = mots.iter().position(|w| !est_maj(w)).unwrap_or(mots.len());
                return (mots[i..].join(" "), mots[..i].join(" "));
            }
            let i = match mots.iter().position(est_maj) {
                Some(i) if i > 0 => i,
                _ => mots.len() - 1,
            };
            (mots[..i].join(" "), mots[i..].join(" "))
        }
    }
}

// ------------------------------------------------------------------ doublons

/// Un profil LinkedIn réduit à son identifiant (« …/in/claire-duval/ » → « claire-duval »).
pub fn cle_lien(s: &str) -> String {
    let s = s.trim().to_lowercase();
    let s = s.split(['?', '#']).next().unwrap_or_default();
    match s.split_once("/in/") {
        Some((_, id)) => id.split('/').next().unwrap_or_default().to_owned(),
        None => String::new(),
    }
}

/// Un nom de personne sans accents, tirets ni ordre : « Jean-Pierre Élan » = « ELAN Jean Pierre ».
pub fn cle_personne(prenom: &str, nom: &str) -> String {
    let c = cle(&format!("{prenom} {nom}"));
    let mut mots: Vec<&str> = c.split(' ').collect();
    mots.sort_unstable();
    mots.join(" ")
}

/// Une société sans sa forme juridique, ses accents ni sa ponctuation.
pub fn cle_societe(nom: &str) -> String {
    const VIDES: [&str; 14] = [
        "sas", "sasu", "sarl", "sa", "eurl", "snc", "scop", "sci", "groupe", "group", "the", "le",
        "la", "les",
    ];
    let c = cle(nom);
    let mots: Vec<&str> = c.split(' ').filter(|m| !VIDES.contains(m)).collect();
    // « LA SA » : tout serait retiré, on garde le nom entier.
    if mots.is_empty() { c } else { mots.join("") }
}

/// Le nombre de lettres à changer pour passer de l'un à l'autre (Levenshtein), plafonné : au-delà
/// de `max`, la réponse exacte n'intéresse personne.
fn ecart(a: &str, b: &str, max: usize) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    if a.len().abs_diff(b.len()) > max {
        return max + 1;
    }
    let mut avant: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.iter().enumerate() {
        let mut ligne = vec![i + 1];
        for (j, y) in b.iter().enumerate() {
            ligne.push(
                (avant[j] + usize::from(x != y))
                    .min(avant[j + 1] + 1)
                    .min(ligne[j] + 1),
            );
        }
        avant = ligne;
    }
    avant[b.len()]
}

/// Deux textes qui ne diffèrent que d'une faute de frappe (deux pour les longs).
pub(crate) fn proches(a: &str, b: &str) -> bool {
    let max = match a.chars().count().min(b.chars().count()) {
        0..=3 => 0,
        4..=9 => 1,
        _ => 2,
    };
    ecart(a, b, max) <= max
}

/// Si deux noms peuvent être ceux de la même personne : un mot en commun, ou une faute de frappe.
fn compatibles(a: &str, b: &str) -> bool {
    proches(a, b)
        || a.split(' ')
            .any(|m| m.chars().count() > 2 && b.split(' ').any(|n| n == m))
}

/// Un même profil LinkedIn sur deux personnes différentes : une erreur de copie courante dans les
/// tableaux. Il reste à celle dont le nom est dans l'adresse, et est retiré aux autres.
fn demeler_liens(lignes: &mut [Ligne]) {
    let nomme = |l: &Ligne, lien: &str| {
        cle_personne(&l.prenom, &l.nom)
            .split(' ')
            .any(|m| m.chars().count() > 2 && lien.contains(m))
    };
    let mut titulaires: HashMap<String, String> = HashMap::new();
    for l in lignes.iter() {
        let lien = cle_lien(&l.linkedin);
        if !lien.is_empty() && nomme(l, &lien) {
            let nom = cle_personne(&l.prenom, &l.nom);
            titulaires.entry(lien).or_insert(nom);
        }
    }
    for l in lignes {
        let lien = cle_lien(&l.linkedin);
        if let Some(t) = titulaires.get(&lien)
            && !nomme(l, &lien)
            && !compatibles(t, &cle_personne(&l.prenom, &l.nom))
        {
            l.linkedin.clear();
            l.lien_retire = true;
        }
    }
}

/// Qui, dans Reelin ou plus haut dans le fichier, est déjà cette personne.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Avec {
    Base(String),
    /// Position dans la liste des lignes.
    Fichier(usize),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Doublon {
    pub avec: Avec,
    pub certain: bool,
    pub pourquoi: &'static str,
}

/// Les personnes déjà vues, retrouvées sans tout relire à chaque ligne : 1 000 lignes contre
/// 1 000 fiches se comparent en un instant.
#[derive(Default)]
struct Annuaire {
    /// Profil → (nom, qui).
    liens: HashMap<String, (String, Avec)>,
    emails: HashMap<String, Avec>,
    /// Nom → (société, qui).
    noms: HashMap<String, Vec<(String, Avec)>>,
    /// Société → (nom, qui), pour les fautes de frappe dans le nom.
    societes: HashMap<String, Vec<(String, Avec)>>,
}

impl Annuaire {
    fn de(base: &Base) -> Self {
        let mut a = Annuaire::default();
        for p in base.personnes.values() {
            let soc = base.nom_societe(p.societe.as_deref());
            a.ajouter(
                Avec::Base(p.id.clone()),
                &p.linkedin,
                &p.email,
                cle_personne(&p.prenom, &p.nom),
                cle_societe(&soc),
            );
        }
        a
    }

    fn ajouter(&mut self, qui: Avec, lien: &str, email: &str, nom: String, societe: String) {
        let (lien, email) = (cle_lien(lien), fold(email));
        if !lien.is_empty() {
            self.liens
                .entry(lien)
                .or_insert_with(|| (nom.clone(), qui.clone()));
        }
        if !email.is_empty() {
            self.emails.entry(email).or_insert_with(|| qui.clone());
        }
        if !societe.is_empty() {
            self.societes
                .entry(societe.clone())
                .or_default()
                .push((nom.clone(), qui.clone()));
        }
        self.noms.entry(nom).or_default().push((societe, qui));
    }

    fn chercher(&self, l: &Ligne) -> Option<Doublon> {
        let trouve = |avec: &Avec, certain, pourquoi| {
            Some(Doublon {
                avec: avec.clone(),
                certain,
                pourquoi,
            })
        };
        let (nom, societe) = (cle_personne(&l.prenom, &l.nom), cle_societe(&l.societe));
        if let Some((n, a)) = self.liens.get(&cle_lien(&l.linkedin)) {
            return if compatibles(n, &nom) {
                trouve(a, true, "même profil LinkedIn")
            } else {
                trouve(a, false, "même profil LinkedIn, autre nom")
            };
        }
        if let Some(a) = self.emails.get(&fold(&l.email)) {
            return trouve(a, true, "même e-mail");
        }
        if let Some(memes) = self.noms.get(&nom) {
            if let Some((_, a)) = memes.iter().find(|(s, _)| *s == societe) {
                return trouve(a, !societe.is_empty(), "même nom, même société");
            }
            if let Some((_, a)) = memes.iter().find(|(s, _)| proches(s, &societe)) {
                return trouve(a, false, "même nom, société presque identique");
            }
            let (s, a) = &memes[0];
            let sans = s.is_empty() || societe.is_empty();
            return trouve(
                a,
                false,
                if sans {
                    "même nom, société manquante"
                } else {
                    "même nom, autre société"
                },
            );
        }
        self.societes
            .get(&societe)?
            .iter()
            .find(|(n, _)| proches(n, &nom))
            .and_then(|(_, a)| trouve(a, false, "nom presque identique, même société"))
    }
}

// ------------------------------------------------------------------ préparation

/// Ce que Reelin propose pour une ligne.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Etat {
    Prete,
    /// Déjà connue : la fiche existante est complétée, aucune piste en plus.
    Doublon(Doublon),
    /// Peut-être déjà connue : à trancher.
    Peut(Doublon),
    /// Il manque quelque chose (marque, statut traduit…).
    Manque(&'static str),
    /// Jamais importée (« Ne plus contacter »).
    Refusee(&'static str),
}

/// Ce que l'utilisateur a tranché pour une ligne « peut-être » ou écartée.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Choix {
    #[default]
    Auto,
    Nouvelle,
    Meme,
    Ecarter,
}

/// Des valeurs du fichier, avec leur nombre de lignes.
pub type Valeurs = Vec<(String, usize)>;

/// Un import en préparation : rien n'est écrit tant qu'il n'est pas appliqué.
#[derive(Clone, Debug, Default)]
pub struct Plan {
    pub fichier: String,
    pub lignes: Vec<Ligne>,
    pub choix: Vec<Choix>,
    pub etats: Vec<Etat>,
    pub appris: Correspondances,
    /// Fichier de l'équipe, ou bloc préparé par une IA (ses pistes restent « à vérifier »).
    pub origine: Origine,
    /// La marque donnée aux lignes qui n'en ont pas.
    pub marque_defaut: Option<String>,
    /// Continue ce lot au lieu d'en ouvrir un (ajouts successifs d'une même recherche).
    pub lot: Option<String>,
    /// L'objectif auquel rattacher les pistes.
    pub objectif: Option<String>,
}

/// Combien de lignes dans chaque groupe.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Comptes {
    pub pretes: usize,
    pub doublons: usize,
    pub a_trancher: usize,
    pub manques: usize,
    pub refusees: usize,
    pub ecartees: usize,
}

impl Plan {
    pub fn nouveau(
        base: &Base,
        fichier: &str,
        mut lignes: Vec<Ligne>,
        appris: Correspondances,
        origine: Origine,
    ) -> Self {
        demeler_liens(&mut lignes);
        let mut p = Plan {
            fichier: fichier.to_owned(),
            choix: vec![Choix::Auto; lignes.len()],
            lignes,
            appris,
            origine,
            ..Default::default()
        };
        p.revoir(base);
        p
    }

    /// Le statut d'une ligne : la traduction apprise, sinon le sens courant.
    pub fn statut(&self, l: &Ligne) -> Option<Traduit> {
        self.appris
            .statuts
            .get(&cle(&l.statut))
            .copied()
            .or_else(|| statut_connu(&l.statut))
    }

    /// La marque d'une ligne : apprise, du même nom, ou celle donnée par défaut.
    pub fn marque(&self, base: &Base, l: &Ligne) -> Option<String> {
        let c = cle(&l.marque);
        if c.is_empty() {
            return self.marque_defaut.clone();
        }
        self.appris
            .marques
            .get(&c)
            .filter(|id| base.marques.contains_key(*id))
            .cloned()
            .or_else(|| {
                let serre = |s: &str| cle(s).replace(' ', "");
                base.marques
                    .values()
                    .find(|m| serre(&m.nom) == serre(&l.marque))
                    .map(|m| m.id.clone())
            })
    }

    /// Le prénom affiché dans Reelin pour une personne du fichier (« Camille B. » → « Camille »
    /// quand l'équipe n'a qu'une Camille) ; vide : celle qui importe.
    pub fn personne(&self, equipe: &[Membre], moi: &str, texte: &str) -> String {
        let c = cle(texte);
        if c.is_empty() {
            return moi.to_owned();
        }
        if let Some(p) = self.appris.personnes.get(&c) {
            return p.clone();
        }
        if let Some(m) = equipe.iter().find(|m| cle(&m.nom) == c) {
            return m.nom.clone();
        }
        let premier = c.split(' ').next().unwrap_or_default();
        let mut memes = equipe
            .iter()
            .filter(|m| cle(&m.nom).split(' ').next() == Some(premier));
        match (memes.next(), memes.next()) {
            (Some(m), None) => m.nom.clone(),
            _ => texte.trim().to_owned(),
        }
    }

    /// Recalcule l'état de chaque ligne, après un choix ou une correspondance.
    pub fn revoir(&mut self, base: &Base) {
        let mut annuaire = Annuaire::de(base);
        let mut etats = Vec::with_capacity(self.lignes.len());
        for (i, l) in self.lignes.iter().enumerate() {
            let d = annuaire.chercher(l);
            // Une ligne rattachée à une autre du fichier renvoie toujours à la première.
            let d = d.map(|mut d| {
                if let Avec::Fichier(j) = d.avec
                    && let Some(Etat::Doublon(premier)) = etats.get(j)
                {
                    d.avec = premier.avec.clone();
                }
                d
            });
            let etat = self.etat(base, l, d, self.choix[i]);
            if !matches!(etat, Etat::Doublon(_)) {
                annuaire.ajouter(
                    Avec::Fichier(i),
                    &l.linkedin,
                    &l.email,
                    cle_personne(&l.prenom, &l.nom),
                    cle_societe(&l.societe),
                );
            }
            etats.push(etat);
        }
        self.etats = etats;
    }

    fn etat(&self, base: &Base, l: &Ligne, d: Option<Doublon>, choix: Choix) -> Etat {
        if let Some(Doublon {
            avec: Avec::Base(id),
            certain,
            ..
        }) = &d
            && (*certain || choix == Choix::Meme)
            && base.personnes.get(id).is_some_and(|p| p.opposee.is_some())
        {
            return Etat::Refusee("a demandé à ne plus être contactée");
        }
        match (d, choix) {
            (Some(d), Choix::Meme) => return Etat::Doublon(d),
            (Some(d), Choix::Auto | Choix::Ecarter) if d.certain => return Etat::Doublon(d),
            (Some(d), Choix::Auto | Choix::Ecarter) => return Etat::Peut(d),
            _ => {}
        }
        match self.statut(l) {
            None => return Etat::Manque("statut à traduire"),
            // Son refus est repris même sans marque ; aucune piste n'est ouverte.
            Some(Traduit::NePlusContacter) => return Etat::Prete,
            Some(_) => {}
        }
        if self.marque(base, l).is_none() {
            return Etat::Manque("marque à choisir");
        }
        Etat::Prete
    }

    pub fn comptes(&self) -> Comptes {
        let mut c = Comptes::default();
        for (e, choix) in self.etats.iter().zip(&self.choix) {
            *match e {
                _ if *choix == Choix::Ecarter => &mut c.ecartees,
                Etat::Prete => &mut c.pretes,
                Etat::Doublon(_) => &mut c.doublons,
                Etat::Peut(_) => &mut c.a_trancher,
                Etat::Manque(_) => &mut c.manques,
                Etat::Refusee(_) => &mut c.refusees,
            } += 1;
        }
        c
    }

    /// Les statuts et les marques du fichier que Reelin ne connaît pas, avec leur nombre de
    /// lignes : une question par valeur, pas une par ligne.
    pub fn questions(&self, base: &Base) -> (Valeurs, Valeurs) {
        let (mut statuts, mut marques) = (BTreeMap::new(), BTreeMap::new());
        for l in &self.lignes {
            if self.statut(l).is_none() {
                *statuts.entry(l.statut.trim().to_owned()).or_insert(0) += 1;
            }
            if self.marque(base, l).is_none() {
                *marques.entry(l.marque.trim().to_owned()).or_insert(0) += 1;
            }
        }
        (statuts.into_iter().collect(), marques.into_iter().collect())
    }

    pub fn apprendre_statut(&mut self, base: &Base, texte: &str, t: Traduit) {
        self.appris.statuts.insert(cle(texte), t);
        self.revoir(base);
    }

    /// `texte` vide : la marque des lignes qui n'en ont pas (non mémorisée).
    pub fn apprendre_marque(&mut self, base: &Base, texte: &str, marque: &str) {
        let c = cle(texte);
        if c.is_empty() {
            self.marque_defaut = Some(marque.to_owned());
        } else {
            self.appris.marques.insert(c, marque.to_owned());
        }
        self.revoir(base);
    }

    pub fn trancher(&mut self, base: &Base, ligne: usize, choix: Choix) {
        if let Some(c) = self.choix.get_mut(ligne) {
            *c = choix;
            self.revoir(base);
        }
    }

    /// Le même choix pour toutes les lignes « peut-être déjà connues ».
    pub fn trancher_tout(&mut self, base: &Base, choix: Choix) {
        for (c, e) in self.choix.iter_mut().zip(&self.etats) {
            if matches!(e, Etat::Peut(_)) && *c == Choix::Auto {
                *c = choix;
            }
        }
        self.revoir(base);
    }
}

/// Retient le champ choisi pour un titre de colonne.
pub fn apprendre_colonne(appris: &mut Correspondances, titre: &str, champ: Champ) {
    let c = cle(titre);
    if !c.is_empty() {
        appris.colonnes.insert(c, champ);
    }
}

// ------------------------------------------------------------------ application

/// Une personne de l'équipe, à qui confier une piste.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Membre {
    pub nom: String,
    pub id: Option<String>,
}

/// Un import fait (fiche `r.import`) : de quoi le montrer et le défaire en entier.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Lot {
    pub id: String,
    pub fichier: String,
    pub par: String,
    pub pistes: usize,
    pub completees: Vec<Complement>,
    pub annule: Option<i64>,
    /// Quand ses pistes ont été réparties, ou le lot continué : ce n'est pas encore y avoir
    /// travaillé.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub reparti: Vec<i64>,
    pub cree: i64,
    pub modifie: i64,
}

impl Lot {
    /// Si personne n'a touché à cette piste depuis l'import (la répartir ne compte pas).
    fn intacte(&self, l: &Piste) -> bool {
        self.en_est(l.modifie)
    }

    /// Si cet instant est celui d'une opération du lot lui-même.
    fn en_est(&self, quand: i64) -> bool {
        quand == self.cree || self.reparti.contains(&quand)
    }
}

impl Fiche for Lot {
    const SORTE: &'static str = "r.import";
    fn id(&self) -> &str {
        &self.id
    }
    fn modifie(&self) -> i64 {
        self.modifie
    }
}

/// Une case vide d'une fiche existante remplie par l'import.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Complement {
    pub personne: String,
    pub champ: String,
    pub valeur: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Bilan {
    pub lot: String,
    pub pistes: usize,
    pub completees: usize,
    /// Relances déjà passées : en réserve, sans date, au lieu de tomber toutes aujourd'hui.
    pub reserve: usize,
    /// Refus et « Ne plus contacter » repris du fichier.
    pub refus: usize,
    /// Lignes laissées de côté (à trancher, à compléter, écartées).
    pub laissees: usize,
}

/// Les cases d'une personne que l'import sait compléter.
fn cases(p: &mut Personne) -> [(&'static str, &mut String); 4] {
    [
        ("poste", &mut p.poste),
        ("email", &mut p.email),
        ("telephone", &mut p.telephone),
        ("linkedin", &mut p.linkedin),
    ]
}

/// Fait entrer d'un coup les lignes prêtes et complète les fiches déjà connues.
pub fn appliquer(
    base: &mut Base,
    plan: &Plan,
    equipe: &[Membre],
    aujourdhui: &str,
    quand: i64,
) -> Result<Bilan, Refus> {
    let suite = plan.lot.as_ref().and_then(|id| base.lots.get(id));
    let mut lot = match suite.filter(|l| l.annule.is_none()) {
        Some(l) => {
            let mut l = l.clone();
            l.reparti.push(quand);
            l.modifie = quand;
            l
        }
        None => Lot {
            id: new_id(),
            fichier: plan.fichier.clone(),
            par: base.moi.clone(),
            cree: quand,
            modifie: quand,
            ..Default::default()
        },
    };
    let mut bilan = Bilan {
        lot: lot.id.clone(),
        ..Default::default()
    };
    let mut societes: HashMap<String, String> = base
        .societes
        .values()
        .map(|s| (cle_societe(&s.nom), s.id.clone()))
        .collect();
    // La personne créée pour chaque ligne : ses doublons du fichier la complètent.
    let mut faites: HashMap<usize, String> = HashMap::new();
    for (i, l) in plan.lignes.iter().enumerate() {
        match (&plan.etats[i], plan.choix[i]) {
            (Etat::Prete, c) if c != Choix::Ecarter => {
                let Some(t) = plan.statut(l) else { continue };
                let societe = societe_de(base, &mut societes, l, plan.origine, &lot.id, quand)?;
                let personne = base.enregistrer_personne(
                    Personne {
                        prenom: l.prenom.clone(),
                        nom: l.nom.clone(),
                        poste: l.poste.clone(),
                        societe,
                        email: l.email.clone(),
                        telephone: l.telephone.clone(),
                        linkedin: l.linkedin.clone(),
                        opposee: (t == Traduit::NePlusContacter).then_some(quand),
                        origine: Some(plan.origine),
                        lot: Some(lot.id.clone()),
                        ..Default::default()
                    },
                    quand,
                )?;
                faites.insert(i, personne.clone());
                bilan.refus += usize::from(!t.statut().ouverte() && t != Traduit::Gagnee);
                let Some(marque) = plan.marque(base, l) else {
                    continue;
                };
                bilan.reserve += usize::from(piste_de(
                    base, plan, l, t, &personne, marque, equipe, aujourdhui, &lot, quand,
                ));
                bilan.pistes += 1;
            }
            (Etat::Doublon(d), c) if c != Choix::Ecarter => {
                let id = match &d.avec {
                    Avec::Base(id) => Some(id.clone()),
                    Avec::Fichier(j) => faites.get(j).cloned(),
                };
                let Some(id) = id else {
                    bilan.laissees += 1;
                    continue;
                };
                bilan.completees += usize::from(completer(base, &id, l, &mut lot, quand)?);
                // Un refus noté dans le fichier vaut pour la fiche existante, définitivement.
                if plan.statut(l) == Some(Traduit::NePlusContacter) {
                    base.ne_plus_contacter(&id, quand)?;
                    bilan.refus += 1;
                    continue;
                }
                // Un contact connu mais jamais prospecté : sa piste s'ouvre.
                let suivie = base.pistes.values().any(|p| p.personne == id);
                if !suivie && let (Some(t), Some(marque)) = (plan.statut(l), plan.marque(base, l)) {
                    bilan.reserve += usize::from(piste_de(
                        base, plan, l, t, &id, marque, equipe, aujourdhui, &lot, quand,
                    ));
                    bilan.pistes += 1;
                }
            }
            _ => bilan.laissees += 1,
        }
    }
    lot.pistes += bilan.pistes;
    base.noter_fiche(&lot);
    base.lots.insert(lot.id.clone(), lot);
    let mut appris = plan.appris.clone();
    if appris != base.correspondances {
        appris.modifie = quand;
        base.noter_fiche(&appris);
        base.correspondances = appris;
    }
    Ok(bilan)
}

/// D'où part une piste ouverte par une personne : l'étape, la suite prévue, la source, ce qu'il
/// faut retenir.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Depart {
    pub statut: Statut,
    pub action: String,
    pub echeance: Option<String>,
    pub source: String,
    pub note: String,
}

impl Depart {
    /// Jamais contactée : à inviter ce jour-là.
    pub fn inviter(jour: &str) -> Depart {
        Depart {
            action: "Inviter".into(),
            echeance: Some(jour.to_owned()),
            ..Default::default()
        }
    }
}

/// Ouvre la piste d'une personne tapée à la main, pour qui la tape. Une personne déjà connue
/// est reprise (mêmes règles que l'import) et ses cases vides sont remplies.
pub fn ouvrir_piste(
    base: &mut Base,
    l: &Ligne,
    marque: String,
    depart: &Depart,
    quand: i64,
) -> Result<String, Refus> {
    if l.nom.trim().is_empty() {
        return Err(Refus::Champ("Le NOM est obligatoire.".into()));
    }
    let connue = Annuaire::de(base).chercher(l).and_then(|d| match d.avec {
        Avec::Base(id) => Some((id, d.certain, d.pourquoi)),
        Avec::Fichier(_) => None,
    });
    let personne = match connue {
        Some((id, certain, pourquoi)) if certain || pourquoi == "même nom, même société" => {
            peut_partir(base, &id, &marque)?;
            completer(base, &id, l, &mut Lot::default(), quand)?;
            id
        }
        // Un doute ne contourne pas un refus de contact.
        Some((id, _, pourquoi))
            if pourquoi != "même nom, autre société"
                && base.personnes.get(&id).is_some_and(|p| p.opposee.is_some()) =>
        {
            return Err(Refus::Champ(format!(
                "{} a demandé à ne plus être contacté : {pourquoi}.",
                base.nom_personne(&id)
            )));
        }
        _ => {
            let c = cle_societe(&l.societe);
            let connue = base.societes.values().find(|s| cle_societe(&s.nom) == c);
            let societe = match connue {
                _ if l.societe.trim().is_empty() => None,
                Some(s) => Some(s.id.clone()),
                None => Some(base.enregistrer_societe(
                    Societe {
                        nom: l.societe.clone(),
                        ..Default::default()
                    },
                    quand,
                )?),
            };
            base.enregistrer_personne(
                Personne {
                    prenom: l.prenom.clone(),
                    nom: l.nom.clone(),
                    poste: l.poste.clone(),
                    societe,
                    email: l.email.clone(),
                    telephone: l.telephone.clone(),
                    linkedin: l.linkedin.clone(),
                    ..Default::default()
                },
                quand,
            )?
        }
    };
    partir(base, personne, marque, depart, None, quand)
}

/// Une piste ouverte par personne, pas deux.
fn peut_partir(base: &Base, personne: &str, marque: &str) -> Result<(), Refus> {
    rules::peut_ouvrir_piste(base, personne, marque, None)?;
    match base.piste_ouverte(personne) {
        Some(l) => Err(Refus::Champ(format!(
            "{} a déjà une piste ouverte, suivie par {}.",
            base.nom_personne(personne),
            l.responsable
        ))),
        None => Ok(()),
    }
}

fn partir(
    base: &mut Base,
    personne: String,
    marque: String,
    d: &Depart,
    lot: Option<String>,
    quand: i64,
) -> Result<String, Refus> {
    let id = base.nouvelle_piste(
        Piste {
            personne,
            marque,
            statut: d.statut,
            responsable: base.moi.clone(),
            responsable_id: base.moi_id.clone(),
            envoi: base.moi.clone(),
            envoi_id: base.moi_id.clone(),
            action: d.action.clone(),
            echeance: d.echeance.clone(),
            source: d.source.clone(),
            lot,
            ..Default::default()
        },
        quand,
    )?;
    if !d.note.trim().is_empty() {
        base.noter_echange(&id, &d.note, quand)?;
    }
    Ok(id)
}

/// Ouvre une piste pour des personnes déjà dans les contacts, en un lot qui s'annule d'un bloc.
/// Rend les pistes ouvertes et le nombre de personnes laissées (piste ouverte, refus de contact).
pub fn ouvrir_pour(
    base: &mut Base,
    personnes: &[String],
    marque: &str,
    depart: &Depart,
    quand: i64,
) -> Result<(Vec<String>, usize), Refus> {
    let bonnes: Vec<&String> = personnes
        .iter()
        .filter(|p| peut_partir(base, p, marque).is_ok())
        .collect();
    if bonnes.is_empty() {
        return Err(Refus::Champ("Personne à ajouter dans ce choix.".into()));
    }
    let laissees = personnes.len() - bonnes.len();
    let lot = ouvrir_lot(base, "Mes contacts", quand);
    let mut pistes = vec![];
    for p in bonnes {
        pistes.push(partir(
            base,
            p.clone(),
            marque.to_owned(),
            depart,
            Some(lot.clone()),
            quand,
        )?);
    }
    if let Some(l) = base.lots.get_mut(&lot) {
        l.pistes = pistes.len() as _;
        let l = l.clone();
        base.noter_fiche(&l);
    }
    Ok((pistes, laissees))
}

/// Un profil LinkedIn collé (l'adresse, ou le texte copié de la page) → la personne, et les cases
/// devinées, à vérifier. Rien n'est lu sur LinkedIn : seul le texte collé compte.
pub fn lire_profil(texte: &str) -> (Ligne, Vec<Champ>) {
    let mut l = Ligne::default();
    let mut devine = vec![];
    // Lignes utiles : ni boutons, ni degrés de relation, ni doublons (la page répète le nom).
    let mut lignes: Vec<String> = vec![];
    for brut in texte.lines() {
        for mot in brut.split_whitespace() {
            if l.linkedin.is_empty() && crate::ia::profil_linkedin(mot) {
                l.linkedin = mot.trim_end_matches(['.', ',', ')']).to_owned();
            }
            if l.email.is_empty() && mot.contains('@') && mot.contains('.') && !mot.contains('/') {
                l.email = mot.trim_matches(|c: char| !c.is_alphanumeric()).to_owned();
            }
        }
        let s = brut.split(" · ").next().unwrap_or_default().trim();
        let f = fold(s);
        let bruit = s.is_empty()
            || s.contains("linkedin.com/")
            || s.contains('@') && !s.contains(' ')
            || f.contains("relation")
            || f.contains("abonne")
            || f.contains("connection")
            || f.contains("follower")
            || f.starts_with("il/lui")
            || f.starts_with("elle")
            || f.starts_with("coordonnees")
            || f.starts_with("photo")
            || [
                "message",
                "plus",
                "suivre",
                "se connecter",
                "infos",
                "contact info",
            ]
            .contains(&f.as_str());
        if !bruit && lignes.last().is_none_or(|x| x != s) {
            lignes.push(s.to_owned());
        }
    }
    let mut it = lignes.iter();
    let nomme = |s: &str| {
        let s = s.split(['(', ',', '|']).next().unwrap_or_default().trim();
        let n = s.split_whitespace().count();
        ((2..=5).contains(&n) && !s.chars().any(|c| c.is_ascii_digit())).then(|| s.to_owned())
    };
    if let Some(nom) = it.next().and_then(|s| nomme(s)) {
        (l.prenom, l.nom) = separer_nom(&nom);
        // Deux noms sans majuscules franches (« Ana De Sousa ») : le partage est un pari.
        if nom.split_whitespace().count() > 2 {
            devine.push(Champ::Nom);
        }
    } else {
        it = lignes.iter();
    }
    let apres = |titre: &str| {
        let i = lignes.iter().position(|x| fold(x) == titre)?;
        Some((lignes.get(i + 1)?.clone(), lignes.get(i + 2).cloned()))
    };
    if let Some(titre) = it.next() {
        // « Poste chez Société », « Poste @ Société », « Poste | Société ».
        let coupe = [" chez ", " at ", " @ ", " @", " | ", " - ", " – "]
            .iter()
            .find_map(|c| titre.split_once(c));
        match coupe {
            Some((poste, societe)) => {
                l.poste = poste.trim().to_owned();
                l.societe = societe
                    .split(['|', '•', ','])
                    .next()
                    .unwrap_or_default()
                    .trim()
                    .to_owned();
                devine.extend([Champ::Societe, Champ::Poste]);
            }
            None => {
                l.poste = titre.clone();
                devine.push(Champ::Poste);
            }
        }
    }
    // La rubrique Expérience dit mieux que le titre : le poste, puis la société.
    if let Some((poste, Some(societe))) = apres("experience") {
        if l.poste.is_empty() || l.societe.is_empty() {
            l.poste = poste;
        }
        if l.societe.is_empty() {
            l.societe = societe;
            devine.push(Champ::Societe);
        }
    }
    (l, devine)
}

/// Ouvre un lot vide, pour des ajouts qui viendront un à un.
pub fn ouvrir_lot(base: &mut Base, nom: &str, quand: i64) -> String {
    let lot = Lot {
        id: new_id(),
        fichier: nom.to_owned(),
        par: base.moi.clone(),
        cree: quand,
        modifie: quand,
        ..Default::default()
    };
    base.noter_fiche(&lot);
    let id = lot.id.clone();
    base.lots.insert(id.clone(), lot);
    id
}

/// Change une piste au nom d'un lot : elle reste « intacte », et part avec lui. Les cases vides
/// de la personne sont remplies depuis `l`, et vidées si le lot est annulé. Rend vrai si une case
/// a changé.
pub fn retoucher(
    base: &mut Base,
    lot: &str,
    mut piste: Piste,
    l: &Ligne,
    quand: i64,
) -> Result<bool, Refus> {
    let mut lot = base.lots.get(lot).cloned().ok_or(Refus::Introuvable)?;
    let sienne = piste.lot.as_deref() == Some(lot.id.as_str())
        && base.pistes.get(&piste.id).is_some_and(|p| lot.intacte(p));
    if sienne {
        lot.reparti.push(quand);
    }
    lot.modifie = quand;
    let change = completer(base, &piste.personne, l, &mut lot, quand)?;
    piste.a_verifier = true;
    base.modifier_piste(piste, quand)?;
    base.noter_fiche(&lot);
    base.lots.insert(lot.id.clone(), lot);
    Ok(change)
}

fn societe_de(
    base: &mut Base,
    connues: &mut HashMap<String, String>,
    l: &Ligne,
    origine: Origine,
    lot: &str,
    quand: i64,
) -> Result<Option<String>, Refus> {
    if l.societe.trim().is_empty() {
        return Ok(None);
    }
    let c = cle_societe(&l.societe);
    if let Some(id) = connues.get(&c) {
        return Ok(Some(id.clone()));
    }
    let id = base.enregistrer_societe(
        Societe {
            nom: l.societe.clone(),
            ville: l.ville.clone(),
            secteur: l.secteur.clone(),
            cible: l.cible,
            origine: Some(origine),
            lot: Some(lot.to_owned()),
            ..Default::default()
        },
        quand,
    )?;
    connues.insert(c, id.clone());
    Ok(Some(id))
}

/// Ouvre la piste d'une ligne ; rend vrai si sa relance, déjà passée, est mise en réserve.
#[allow(clippy::too_many_arguments)]
fn piste_de(
    base: &mut Base,
    plan: &Plan,
    l: &Ligne,
    t: Traduit,
    personne: &str,
    marque: String,
    equipe: &[Membre],
    aujourdhui: &str,
    lot: &Lot,
    quand: i64,
) -> bool {
    let moi = Membre {
        nom: base.moi.clone(),
        id: base.moi_id.clone(),
    };
    let membre = |texte: &str| {
        let nom = plan.personne(equipe, &moi.nom, texte);
        let connu = equipe.iter().chain([&moi]).find(|m| m.nom == nom);
        (nom.clone(), connu.and_then(|m| m.id.clone()))
    };
    let (responsable, responsable_id) = membre(&l.responsable);
    let (envoi, envoi_id) = membre(if l.envoi.trim().is_empty() {
        &l.responsable
    } else {
        &l.envoi
    });
    let ouverte = t.statut().ouverte();
    let echeance = l
        .echeance
        .clone()
        .filter(|e| ouverte && t != Traduit::EnPause && e.as_str() >= aujourdhui);
    let reserve = ouverte && l.echeance.is_some() && echeance.is_none();
    let piste = Piste {
        id: new_id(),
        personne: personne.to_owned(),
        marque,
        statut: t.statut(),
        responsable,
        responsable_id,
        envoi,
        envoi_id,
        action: match l.action.trim() {
            "" => t.action().to_owned(),
            a => a.to_owned(),
        },
        echeance,
        message: l.message.clone(),
        priorite: l.priorite.clone(),
        a_verifier: t == Traduit::AQualifier || plan.origine == Origine::Ia || l.lien_retire,
        origine: Some(plan.origine),
        lot: Some(lot.id.clone()),
        objectif: plan.objectif.clone(),
        cree: quand,
        modifie: quand,
        ..Default::default()
    };
    let mut texte = if plan.origine == Origine::Ia {
        format!("Proposée par une IA ({})", lot.fichier)
    } else {
        format!("Importée de « {} », ligne {}", lot.fichier, l.numero)
    };
    if !l.statut.trim().is_empty() {
        texte.push_str(&format!("\nStatut du fichier : {}", l.statut.trim()));
    }
    if l.lien_retire {
        texte.push_str("\nLien LinkedIn du fichier retiré : c'est celui d'une autre personne");
    }
    if !l.notes.is_empty() {
        texte.push('\n');
        texte.push_str(&l.notes);
    }
    let e = Echange {
        id: new_id(),
        piste: Some(piste.id.clone()),
        personne: Some(personne.to_owned()),
        date: l.derniere.clone().unwrap_or_else(|| rules::jour_de(quand)),
        texte,
        auteur: moi.nom.clone(),
        auteur_id: moi.id.clone(),
        modifie: quand,
        ..Default::default()
    };
    base.noter_fiche(&piste);
    base.pistes.insert(piste.id.clone(), piste);
    base.noter_fiche(&e);
    base.echanges.insert(e.id.clone(), e);
    reserve
}

/// Remplit les cases vides d'une fiche connue ; ne remplace jamais ce qui est déjà écrit.
fn completer(
    base: &mut Base,
    id: &str,
    l: &Ligne,
    lot: &mut Lot,
    quand: i64,
) -> Result<bool, Refus> {
    let mut p = base.personnes.get(id).cloned().ok_or(Refus::Introuvable)?;
    let neuves = [&l.poste, &l.email, &l.telephone, &l.linkedin];
    let ne = p.lot.as_deref() == Some(lot.id.as_str());
    let mut change = false;
    for ((champ, case), neuve) in cases(&mut p).into_iter().zip(neuves) {
        if case.trim().is_empty() && !neuve.trim().is_empty() {
            *case = neuve.trim().to_owned();
            change = true;
            // Une personne créée par ce même import partira entière avec lui.
            if !ne {
                lot.completees.push(Complement {
                    personne: id.to_owned(),
                    champ: champ.to_owned(),
                    valeur: case.clone(),
                });
            }
        }
    }
    if change {
        base.enregistrer_personne(p, quand)?;
    }
    Ok(change)
}

/// Défait un import : ses pistes, personnes et sociétés partent, sauf celles sur lesquelles on a
/// travaillé depuis. Rend (retirées, gardées), en pistes.
pub fn annuler(base: &mut Base, lot: &str, quand: i64) -> Result<(usize, usize), Refus> {
    let mut l = base.lots.get(lot).cloned().ok_or(Refus::Introuvable)?;
    if l.annule.is_some() {
        return Err(Refus::Champ("Cet import est déjà annulé.".into()));
    }
    let du_lot = |x: &Option<String>| x.as_deref() == Some(lot);
    let (partent, restent): (Vec<_>, Vec<_>) = base
        .pistes
        .values()
        .filter(|p| du_lot(&p.lot))
        .partition(|p| l.intacte(p));
    let partent: Vec<String> = partent.into_iter().map(|p| p.id.clone()).collect();
    let gardees = restent.len();
    let mut perdues: std::collections::HashSet<String> = partent.iter().cloned().collect();
    // Un échange noté depuis sur une piste : elle a servi, elle reste.
    let mut servies = 0;
    for e in base.echanges.values() {
        if let Some(p) = &e.piste
            && !l.en_est(e.modifie)
            && perdues.remove(p)
        {
            servies += 1;
        }
    }
    let echanges: Vec<String> = base
        .echanges
        .values()
        .filter(|e| e.piste.as_ref().is_some_and(|p| perdues.contains(p)))
        .map(|e| e.id.clone())
        .collect();
    for id in echanges {
        base.echanges.remove(&id);
        base.effacer("r.activity", id);
    }
    for id in &perdues {
        base.pistes.remove(id);
        base.effacer("r.lead", id.clone());
    }
    // Les personnes sans autre piste ni dossier ; jamais un « Ne plus contacter ».
    let suivies: std::collections::HashSet<&String> = base
        .pistes
        .values()
        .map(|p| &p.personne)
        .chain(base.dossiers.values().filter_map(|d| d.contact.as_ref()))
        .collect();
    let personnes: Vec<String> = base
        .personnes
        .values()
        .filter(|p| du_lot(&p.lot) && p.opposee.is_none() && !suivies.contains(&p.id))
        .map(|p| p.id.clone())
        .collect();
    for id in personnes {
        base.personnes.remove(&id);
        base.effacer("r.person", id);
    }
    let employeurs: std::collections::HashSet<&String> = base
        .personnes
        .values()
        .filter_map(|p| p.societe.as_ref())
        .chain(base.dossiers.values().filter_map(|d| d.societe.as_ref()))
        .collect();
    let societes: Vec<String> = base
        .societes
        .values()
        .filter(|s| du_lot(&s.lot) && !s.client && !employeurs.contains(&s.id))
        .map(|s| s.id.clone())
        .collect();
    for id in societes {
        base.societes.remove(&id);
        base.effacer("r.company", id);
    }
    let orphelins: Vec<String> = base
        .faits
        .values()
        .filter(|f| {
            f.societe
                .as_ref()
                .is_some_and(|s| !base.societes.contains_key(s))
        })
        .map(|f| f.id.clone())
        .collect();
    for id in orphelins {
        base.faits.remove(&id);
        base.effacer("r.fact", id);
    }
    for c in &l.completees {
        if let Some(mut p) = base.personnes.get(&c.personne).cloned() {
            let mut change = false;
            for (champ, case) in cases(&mut p) {
                if champ == c.champ && *case == c.valeur {
                    case.clear();
                    change = true;
                }
            }
            if change {
                base.enregistrer_personne(p, quand)?;
            }
        }
    }
    l.annule = Some(quand);
    l.modifie = quand;
    base.noter_fiche(&l);
    base.lots.insert(l.id.clone(), l);
    Ok((perdues.len(), gardees + servies))
}

/// Répartit des pistes sans date sur les jours ouvrés à venir, `par_jour` à la fois, les plus
/// prioritaires d'abord ; jamais deux personnes d'une même société le même jour. Ce qui est déjà
/// prévu ces jours-là compte. Rend le nombre de pistes programmées.
pub fn programmer(
    base: &mut Base,
    mut ids: Vec<String>,
    par_jour: usize,
    aujourdhui: &str,
    quand: i64,
) -> Result<usize, Refus> {
    let debut = rules::jours(aujourdhui).ok_or(Refus::Introuvable)?;
    ids.retain(|id| base.pistes.get(id).is_some_and(Piste::en_reserve));
    ids.sort_by_key(|id| {
        let l = &base.pistes[id];
        // Sans priorité : après les priorités dites.
        (l.priorite.is_empty(), l.priorite.clone(), id.clone())
    });
    let societe = |base: &Base, l: &Piste| {
        base.personnes
            .get(&l.personne)
            .and_then(|p| p.societe.clone())
    };
    // Jour → pistes prévues et sociétés déjà prises.
    let mut jours: HashMap<i64, (usize, std::collections::HashSet<String>)> = HashMap::new();
    if let Some(un) = ids.first().map(|id| &base.pistes[id]) {
        let deja = base.pistes.values().filter(|l| {
            l.statut.ouverte()
                && l.responsable == un.responsable
                && l.responsable_id == un.responsable_id
        });
        for l in deja {
            if let Some(j) = l.echeance.as_deref().and_then(rules::jours) {
                let jour = jours.entry(j).or_default();
                jour.0 += 1;
                jour.1.extend(societe(base, l));
            }
        }
    }
    let mut lots = std::collections::BTreeSet::new();
    let mut premier = debut;
    for id in &ids {
        let mut l = base.pistes[id].clone();
        let employeur = societe(base, &l);
        let plein = |j: i64, jours: &HashMap<i64, (usize, _)>| {
            !rules::ouvre(j) || jours.get(&j).is_some_and(|x| x.0 >= par_jour.max(1))
        };
        while plein(premier, &jours) {
            premier += 1;
        }
        let mut jour = premier;
        while plein(jour, &jours)
            || employeur
                .as_ref()
                .is_some_and(|s| jours.get(&jour).is_some_and(|x| x.1.contains(s)))
        {
            jour += 1;
        }
        let pris = jours.entry(jour).or_default();
        pris.0 += 1;
        pris.1.extend(employeur);
        l.echeance = Some(rules::jour_de(jour * 86_400_000));
        let intacte = l
            .lot
            .as_ref()
            .and_then(|i| base.lots.get(i))
            .is_some_and(|x| x.intacte(&l));
        if intacte {
            lots.extend(l.lot.clone());
        }
        // Déjà travaillée : une autre heure la distingue des pistes intactes de l'import.
        base.modifier_piste(l, if intacte { quand } else { quand + 1 })?;
    }
    for id in lots {
        if let Some(mut lot) = base.lots.get(&id).cloned() {
            lot.reparti.push(quand);
            lot.modifie = quand;
            base.noter_fiche(&lot);
            base.lots.insert(id, lot);
        }
    }
    Ok(ids.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cases_de(l: &str) -> Vec<String> {
        l.split('|').map(|s| s.trim().to_owned()).collect()
    }

    /// Un classeur fictif bâti comme ceux de l'équipe : un accueil, puis un tableau dont les
    /// titres sont en quatrième ligne.
    fn classeur() -> Vec<Feuille> {
        const BASE: &str = "Suivi


LinkedIn|Responsable|Marque|Société|Prénom|Nom|Lien LinkedIn / email|Poste|Cible|Priorité|Statut|Date dernière action|Prochaine action|Date prochaine action|Notes
Ouvrir|Camille B.|Marque Une|Atelier Lumen SAS|Claire|Duval|https://www.linkedin.com/in/claire-duval-demo/|DirCom|Annonceur|A|À contacter||Inviter|2027-02-01|vue au salon
Ouvrir|Camille B.|marque une|Studio Oka|Hugo|Marchand|hugo@exemple.test|DG|Agence|B|À relancer|46253|Relancer|46260|
Ouvrir|Sam|Marque Deux|Lumen|Claire|DUVAL|linkedin.com/in/claire-duval-demo?x=1||||Connecté||||
Ouvrir|Sam|Marque Une|Studio Oka|Hugo|Marchnad|||||À contacter||||
Ouvrir|Sam||Maison Vercelle|Léa|Fontaine|||||À contacter||||
Ouvrir|Sam|Marque Une|Roche|Paul|Vidal|||||Vu au café||||
Ouvrir|Sam|Marque Une|Roche|Inès|Carré|||||Perdu||||";
        let feuille = |nom: &str, texte: &str| Feuille {
            nom: nom.into(),
            lignes: texte.lines().map(cases_de).collect(),
        };
        vec![
            feuille("Accueil", "Bienvenue\nNom du fichier|v1"),
            feuille("Base", BASE),
        ]
    }

    fn base() -> (Base, String) {
        let mut b = Base {
            moi: "Alex".into(),
            ..Default::default()
        };
        let mut ids = ["Marque Une", "Marque Deux"].map(|nom| {
            b.enregistrer_marque(
                Marque {
                    nom: nom.into(),
                    ..Default::default()
                },
                1,
            )
        });
        (b, std::mem::take(&mut ids[0]))
    }

    fn plan(b: &Base) -> Plan {
        let f = classeur();
        let appris = Correspondances::default();
        let i = meilleure_feuille(&f, &appris).unwrap();
        assert_eq!(f[i].nom, "Base");
        let l = reconnaitre(&f[i], &appris).unwrap();
        assert_eq!(l.entete, 3);
        assert_eq!(l.champs[0], Champ::Ignorer, "une colonne « Ouvrir »");
        assert_eq!(l.champs[6], Champ::Lien);
        Plan::nouveau(b, "essai.xlsx", lire(&f[i], &l), appris, Origine::Import)
    }

    #[test]
    fn profil_linkedin_colle() {
        let (l, devine) = lire_profil(
            "https://www.linkedin.com/in/thomas-reynaud-demo/\nThomas Reynaud\nThomas Reynaud\nIl/Lui · 2e\nResponsable événementiel chez Groupe Astrée\nLyon, Auvergne-Rhône-Alpes · Coordonnées\n500+ relations\n",
        );
        assert_eq!(
            [&l.prenom, &l.nom, &l.poste, &l.societe].map(String::as_str),
            [
                "Thomas",
                "Reynaud",
                "Responsable événementiel",
                "Groupe Astrée"
            ]
        );
        assert_eq!(cle_lien(&l.linkedin), "thomas-reynaud-demo");
        assert!(devine.contains(&Champ::Societe));
        let (l, _) = lire_profil(
            "Nora BELKACEM\nDirectrice de clientèle\nMessage\nExpérience\nDirectrice de clientèle\nStudio Test · CDI\n",
        );
        assert_eq!(
            (l.nom.as_str(), l.societe.as_str()),
            ("BELKACEM", "Studio Test")
        );
        assert_eq!(l.poste, "Directrice de clientèle");
        let (l, _) = lire_profil("https://www.linkedin.com/in/x");
        assert!(l.nom.is_empty() && !l.linkedin.is_empty());
    }

    /// Une personne reçue en rendez-vous : l'étape, la suite et la note voulues, et pas deux
    /// pistes pour elle ; depuis les contacts, le lot s'annule d'un bloc.
    #[test]
    fn pistes_a_la_main_et_depuis_les_contacts() {
        let mut b = Base {
            moi: "Moi".into(),
            ..Default::default()
        };
        let m = b.enregistrer_marque(
            crate::Marque {
                nom: "Une".into(),
                ..Default::default()
            },
            1,
        );
        let l = Ligne {
            prenom: "Iris".into(),
            nom: "Valmont".into(),
            societe: "Maison Test".into(),
            telephone: "06 39 98 00 00".into(),
            ..Default::default()
        };
        let d = Depart {
            statut: Statut::EnDiscussion,
            action: "Rappeler".into(),
            echeance: Some("2026-12-30".into()),
            source: "Salon".into(),
            note: "Convention en juin".into(),
        };
        let id = ouvrir_piste(&mut b, &l, m.clone(), &d, 2).unwrap();
        let p = b.pistes[&id].clone();
        assert_eq!(
            (p.statut, p.source.as_str()),
            (Statut::EnDiscussion, "Salon")
        );
        assert_eq!(b.personnes[&p.personne].telephone, "06 39 98 00 00");
        assert!(b.echanges.values().any(|e| e.texte == "Convention en juin"));
        assert!(ouvrir_piste(&mut b, &l, m.clone(), &d, 3).is_err());

        let autre = b
            .enregistrer_personne(
                Personne {
                    nom: "Tessier".into(),
                    ..Default::default()
                },
                4,
            )
            .unwrap();
        let choix = [p.personne.clone(), autre.clone()];
        let (pistes, laissees) = ouvrir_pour(&mut b, &choix, &m, &d, 5).unwrap();
        assert_eq!((pistes.len(), laissees), (1, 1));
        let lot = b.pistes[&pistes[0]].lot.clone().unwrap();
        annuler(&mut b, &lot, 6).unwrap();
        assert!(!b.pistes.contains_key(&pistes[0]));
        assert!(b.personnes.contains_key(&autre), "le contact reste");
    }

    #[test]
    fn trie_un_classeur() {
        let (b, une) = base();
        let mut p = plan(&b);
        assert_eq!(p.lignes.len(), 7);
        assert_eq!(p.lignes[0].numero, 5, "le numéro d'Excel");
        assert_eq!(p.lignes[1].email, "hugo@exemple.test");
        assert_eq!(
            p.comptes(),
            Comptes {
                pretes: 3,
                doublons: 1,
                a_trancher: 1,
                manques: 2,
                ..Default::default()
            }
        );
        let (statuts, marques) = p.questions(&b);
        assert_eq!(statuts, vec![("Vu au café".to_owned(), 1)]);
        assert_eq!(marques, vec![(String::new(), 1)]);
        p.apprendre_statut(&b, "Vu au café", Traduit::EnDiscussion);
        p.apprendre_marque(&b, "", &une);
        p.trancher(&b, 3, Choix::Meme);
        let c = p.comptes();
        assert_eq!(
            (c.pretes, c.doublons, c.a_trancher, c.manques),
            (5, 2, 0, 0)
        );
    }

    #[test]
    fn applique_puis_annule() {
        let (mut b, une) = base();
        let mut p = plan(&b);
        p.apprendre_statut(&b, "Vu au café", Traduit::EnDiscussion);
        p.apprendre_marque(&b, "", &une);
        p.trancher(&b, 3, Choix::Meme);
        let equipe = [Membre {
            nom: "Camille".into(),
            id: Some("m-1".into()),
        }];
        b.prendre_a_ecrire();
        let r = appliquer(&mut b, &p, &equipe, "2026-12-23", 1_000).unwrap();
        assert_eq!((r.pistes, r.refus, r.reserve, r.laissees), (5, 1, 1, 0));
        assert_eq!((b.pistes.len(), b.personnes.len()), (5, 5));
        assert_eq!(b.societes.len(), 4, "une société par nom");
        let hugo = b.pistes.values().find(|l| l.action == "Relancer").unwrap();
        assert_eq!(hugo.echeance, None, "relance passée : en réserve");
        assert_eq!(hugo.statut, Statut::Connectee);
        assert_eq!(
            (hugo.responsable.as_str(), hugo.responsable_id.as_deref()),
            ("Camille", Some("m-1"))
        );
        let e = b
            .echanges
            .values()
            .find(|e| e.piste.as_ref() == Some(&hugo.id))
            .unwrap();
        assert_eq!(e.date, date_de("46253").unwrap());
        // Le même fichier une seconde fois : rien de neuf.
        let encore = Plan::nouveau(
            &b,
            "essai.xlsx",
            p.lignes.clone(),
            b.correspondances.clone(),
            Origine::Import,
        );
        assert_eq!(encore.comptes().pretes, 0);
        // Répartie seulement, puis travaillée : seule la seconde reste, le reste repart.
        let gardee = hugo.id.clone();
        assert_eq!(
            programmer(&mut b, vec![gardee.clone()], 5, "2026-12-23", 1_500).unwrap(),
            1
        );
        b.noter_echange(&gardee, "Appelé", 2_000).unwrap();
        assert_eq!(annuler(&mut b, &r.lot, 3_000).unwrap(), (4, 1));
        assert_eq!(
            (b.pistes.len(), b.personnes.len(), b.societes.len()),
            (1, 1, 1)
        );
        assert!(annuler(&mut b, &r.lot, 4_000).is_err());
        assert!(b.a_effacer.iter().any(|(s, _)| *s == "r.person"));
    }

    #[test]
    fn a_la_main_les_memes_regles_que_l_import() {
        let (mut b, une) = base();
        let l = |prenom: &str, nom: &str, societe: &str, email: &str| Ligne {
            prenom: prenom.into(),
            nom: nom.into(),
            societe: societe.into(),
            email: email.into(),
            ..Default::default()
        };
        let ouvrir = |b: &mut Base, l: &Ligne| {
            ouvrir_piste(b, l, une.clone(), &Depart::inviter("2026-12-23"), 9)
        };
        let p = ouvrir(&mut b, &l("Zoé", "Élan", "Atelier Test SAS", "")).unwrap();
        let zoe = b.pistes[&p].personne.clone();
        b.changer_statut(&p, Statut::SansSuite, 10).unwrap();
        // Sans accent ni forme juridique : la même, et son e-mail se remplit.
        let p = ouvrir(&mut b, &l("Zoe", "ELAN", "atelier test", "z@exemple.test")).unwrap();
        assert_eq!(b.pistes[&p].personne, zoe);
        assert_eq!((b.personnes.len(), b.societes.len()), (1, 1));
        assert_eq!(b.personnes[&zoe].email, "z@exemple.test");
        // « Ne plus contacter » tient, même tapé autrement ; un homonyme ailleurs passe.
        b.ne_plus_contacter(&zoe, 11).unwrap();
        assert!(ouvrir(&mut b, &l("Zoe", "Elan", "Atelier Test", "")).is_err());
        assert!(ouvrir(&mut b, &l("Zoe", "Elan", "", "")).is_err());
        assert!(ouvrir(&mut b, &l("Zoe", "Elan", "Tout Autre", "")).is_ok());
        assert!(ouvrir(&mut b, &l("Zoe", " ", "", "")).is_err());
    }

    #[test]
    fn complete_sans_remplacer_et_respecte_les_refus() {
        let (mut b, une) = base();
        let connue = |b: &mut Base, nom: &str, poste: &str, opposee| {
            b.enregistrer_personne(
                Personne {
                    prenom: "Claire".into(),
                    nom: nom.into(),
                    poste: poste.into(),
                    linkedin: format!("https://linkedin.com/in/{nom}"),
                    opposee,
                    ..Default::default()
                },
                1,
            )
            .unwrap()
        };
        let duval = connue(&mut b, "duval", "Présidente", None);
        connue(&mut b, "roche", "", Some(1));
        let ligne = |nom: &str| Ligne {
            prenom: "Claire".into(),
            nom: nom.into(),
            poste: "Autre".into(),
            email: format!("{nom}@exemple.test"),
            linkedin: format!("linkedin.com/in/{nom}/"),
            marque: "Marque Une".into(),
            ..Default::default()
        };
        let p = Plan::nouveau(
            &b,
            "f.csv",
            vec![ligne("duval"), ligne("roche")],
            Default::default(),
            Origine::Import,
        );
        assert!(matches!(p.etats[1], Etat::Refusee(_)));
        let r = appliquer(&mut b, &p, &[], "2026-12-23", 9).unwrap();
        assert_eq!(
            (r.completees, r.pistes),
            (1, 1),
            "jamais prospectée : sa piste s'ouvre"
        );
        assert_eq!(b.personnes[&duval].poste, "Présidente");
        assert_eq!(b.personnes[&duval].email, "duval@exemple.test");
        assert_eq!(b.pistes.values().next().unwrap().marque, une);
        annuler(&mut b, &r.lot, 10).unwrap();
        assert_eq!(b.personnes[&duval].email, "", "le complément repart aussi");
        // Un refus noté dans un fichier vaut pour la fiche déjà connue, et reste.
        let refus = Ligne {
            statut: "Ne plus contacter".into(),
            ..ligne("duval")
        };
        let p = Plan::nouveau(
            &b,
            "f.csv",
            vec![refus],
            Default::default(),
            Origine::Import,
        );
        let r = appliquer(&mut b, &p, &[], "2026-12-23", 11).unwrap();
        assert_eq!((r.refus, r.pistes), (1, 0));
        annuler(&mut b, &r.lot, 12).unwrap();
        assert!(b.personnes[&duval].opposee.is_some());
    }

    /// Un profil collé sur deux personnes : il reste à celle qu'il nomme, personne n'est fusionné.
    #[test]
    fn un_profil_colle_sur_la_mauvaise_personne() {
        let (b, _) = base();
        let ligne = |prenom: &str, nom: &str, lien: &str| Ligne {
            prenom: prenom.into(),
            nom: nom.into(),
            linkedin: format!("https://linkedin.com/in/{lien}"),
            marque: "Marque Une".into(),
            ..Default::default()
        };
        let p = Plan::nouveau(
            &b,
            "f",
            vec![
                ligne("Paul", "Vidal", "claire-duval-demo"),
                ligne("Claire", "Duval", "claire-duval-demo"),
                ligne("Claire", "Duval-Roche", "claire-duval-demo"),
                ligne("Hugo", "Marchand", "x1234"),
                ligne("Inès", "Carré", "x1234"),
            ],
            Default::default(),
            Origine::Import,
        );
        assert!(p.lignes[0].lien_retire && p.lignes[0].linkedin.is_empty());
        assert_eq!(p.etats[0], Etat::Prete);
        assert!(!p.lignes[1].lien_retire);
        assert!(matches!(&p.etats[2], Etat::Doublon(d) if d.certain));
        assert!(
            matches!(&p.etats[4], Etat::Peut(_)),
            "rien ne dit à qui il est"
        );
    }

    #[test]
    fn noms_dates_et_societes() {
        assert_eq!(
            separer_nom("Claire DUVAL"),
            ("Claire".into(), "DUVAL".into())
        );
        assert_eq!(
            separer_nom("DE LA ROCHE Anne"),
            ("Anne".into(), "DE LA ROCHE".into())
        );
        assert_eq!(
            separer_nom("Jean Marc Perrin"),
            ("Jean Marc".into(), "Perrin".into())
        );
        assert_eq!(
            cle_societe("Atelier Lumen SAS"),
            cle_societe("ATELIER-LUMEN")
        );
        assert_eq!(
            cle_personne("Jean-Pierre", "Élan"),
            cle_personne("ELAN", "jean pierre")
        );
        assert_eq!(date_de("23/12/2026").as_deref(), Some("2026-12-23"));
        assert_eq!(
            date_de("2026-12-23 00:00:00").as_deref(),
            Some("2026-12-23")
        );
        assert_eq!(date_de("31/02/2026"), None);
        assert_eq!(date_de("bientôt"), None);
        assert!(proches("marchand", "marchnd") && !proches("roy", "roi"));
    }

    #[test]
    fn reserve_repartie_sur_les_jours_ouvres() {
        let (mut b, une) = base();
        let ids: Vec<String> = (0..5)
            .map(|i| {
                let personne = b
                    .enregistrer_personne(
                        Personne {
                            nom: format!("P{i}"),
                            ..Default::default()
                        },
                        1,
                    )
                    .unwrap();
                b.nouvelle_piste(
                    Piste {
                        personne,
                        marque: une.clone(),
                        ..Default::default()
                    },
                    1,
                )
                .unwrap()
            })
            .collect();
        // Le 25 décembre 2026 est un vendredi : la suite tombe le lundi.
        assert_eq!(
            programmer(&mut b, ids.clone(), 2, "2026-12-25", 2).unwrap(),
            5
        );
        let mut jours: Vec<_> = b
            .pistes
            .values()
            .filter_map(|l| l.echeance.clone())
            .collect();
        jours.sort();
        assert_eq!(
            jours,
            [
                "2026-12-28",
                "2026-12-28",
                "2026-12-29",
                "2026-12-29",
                "2026-12-30"
            ]
        );
        assert_eq!(
            programmer(&mut b, ids.clone(), 2, "2026-12-25", 3).unwrap(),
            0
        );
        // Deux collègues : jamais le même jour, même s'il reste de la place.
        let societe = b
            .enregistrer_societe(
                Societe {
                    nom: "Maison Test".into(),
                    ..Default::default()
                },
                4,
            )
            .unwrap();
        for id in &ids[..2] {
            let mut p = b.personnes[&b.pistes[id].personne].clone();
            p.societe = Some(societe.clone());
            b.enregistrer_personne(p, 4).unwrap();
            let mut l = b.pistes[id].clone();
            l.echeance = None;
            b.modifier_piste(l, 4).unwrap();
        }
        programmer(&mut b, ids[..2].to_vec(), 50, "2027-01-04", 5).unwrap();
        assert_ne!(b.pistes[&ids[0]].echeance, b.pistes[&ids[1]].echeance);
    }

    /// Plusieurs centaines de lignes (retour du 23/12/2026) : l'import reste immédiat.
    #[test]
    fn deux_mille_lignes() {
        let (mut b, _) = base();
        let lignes: Vec<Ligne> = (0..2_000)
            .map(|i| Ligne {
                numero: i,
                prenom: format!("Prénom{}", i % 37),
                nom: format!("Personne{i:04}x{}", i * 7919 % 10_007),
                societe: format!("Société {}", i % 300),
                marque: "Marque Une".into(),
                ..Default::default()
            })
            .collect();
        let debut = std::time::Instant::now();
        let mut p = Plan::nouveau(&b, "gros.csv", lignes, Default::default(), Origine::Import);
        p.trancher_tout(&b, Choix::Nouvelle);
        let r = appliquer(&mut b, &p, &[], "2026-12-23", 1).unwrap();
        assert_eq!(r.pistes + r.completees + r.laissees, 2_000);
        assert!(debut.elapsed().as_secs() < 5, "{:?}", debut.elapsed());
    }
}
