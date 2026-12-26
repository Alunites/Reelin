//! La prospection à plusieurs (L-17) : objectifs, avancement, droits, règles et consignes.
//!
//! Principe : aider, jamais surveiller. Un objectif et son avancement ne sont vus que par la
//! personne qui le réalise et celle qui l'a donné, sauf partage voulu. Il n'existe ici ni
//! horaire, ni classement, ni comparaison, ni alerte de retard.

use crate::base::Base;
use crate::model::*;
use crate::texte::fold;
use crate::{Refus, new_id, rules};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

// ------------------------------------------------------------------ objectifs

/// Un nombre de prises de contact pour une date, pour une personne (fiche `r.goal`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Objectif {
    pub id: String,
    pub pour: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pour_id: Option<String>,
    pub par: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub par_id: Option<String>,
    pub nombre: u32,
    pub marque: Option<String>,
    pub cible: Option<Cible>,
    pub secteur: String,
    pub zone: String,
    pub mot: String,
    /// Premier et dernier jour compris, `AAAA-MM-JJ`.
    pub debut: String,
    pub echeance: String,
    /// Ce que la personne propose à la place ; celle qui a donné l'objectif répond.
    pub proposition: Option<Terme>,
    /// Les termes précédents, datés et signés.
    pub avant: Vec<Terme>,
    pub clos: Option<i64>,
    pub cree: i64,
    pub modifie: i64,
}

impl Fiche for Objectif {
    const SORTE: &'static str = "r.goal";
    fn id(&self) -> &str {
        &self.id
    }
    fn modifie(&self) -> i64 {
        self.modifie
    }
}

/// Un nombre et une date, avec qui les a posés et quand.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Terme {
    pub nombre: u32,
    pub echeance: String,
    pub mot: String,
    pub par: String,
    pub quand: i64,
}

impl Objectif {
    pub fn pour(&self, q: Qui) -> bool {
        q.est(&self.pour, self.pour_id.as_deref())
    }
    pub fn par(&self, q: Qui) -> bool {
        q.est(&self.par, self.par_id.as_deref())
    }
    /// Fixé par la personne pour elle-même : privé.
    pub fn a_soi(&self) -> bool {
        Qui {
            nom: &self.pour,
            id: self.pour_id.as_deref(),
        }
        .est(&self.par, self.par_id.as_deref())
    }
    pub fn en_cours(&self, aujourdhui: &str) -> bool {
        self.clos.is_none() && self.echeance.as_str() >= aujourdhui
    }
    /// En peu de mots : « Food · 30 prises de contact ».
    pub fn titre(&self) -> String {
        let quoi = if !self.secteur.is_empty() {
            format!("{} · ", self.secteur)
        } else if let Some(c) = self.cible {
            format!("{} · ", c.libelle())
        } else {
            String::new()
        };
        let s = if self.nombre > 1 { "s" } else { "" };
        format!("{quoi}{} prise{s} de contact", self.nombre)
    }
}

/// Où en est un objectif ; seul `contacts` compte pour lui.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Avancement {
    pub contacts: u32,
    pub acceptees: u32,
    pub reponses: u32,
}

/// Si une piste entre dans un objectif. Ce qu'on ignore d'une société (cible, secteur) ne
/// l'exclut pas.
fn convient(b: &Base, o: &Objectif, l: &Piste) -> bool {
    if l.objectif.is_some() {
        return l.objectif.as_deref() == Some(o.id.as_str());
    }
    if o.marque.as_ref().is_some_and(|m| *m != l.marque) {
        return false;
    }
    let s = b
        .personnes
        .get(&l.personne)
        .and_then(|p| b.societes.get(p.societe.as_deref()?));
    let Some(s) = s else { return true };
    if o.cible.is_some() && s.cible.is_some() && o.cible != s.cible {
        return false;
    }
    let (voulu, connu) = (fold(&o.secteur), fold(&s.secteur));
    voulu.is_empty()
        || connu.is_empty()
        || voulu
            .split(|c: char| !c.is_alphanumeric())
            .any(|m| m.chars().count() > 2 && connu.contains(m))
}

pub fn avancement(b: &Base, o: &Objectif) -> Avancement {
    let qui = Qui {
        nom: &o.pour,
        id: o.pour_id.as_deref(),
    };
    compter(b, |e| {
        qui.est(&e.auteur, e.auteur_id.as_deref())
            && e.date >= o.debut
            && e.date <= o.echeance
            && e.piste
                .as_ref()
                .and_then(|p| b.pistes.get(p))
                .is_some_and(|l| convient(b, o, l))
    })
}

/// Les prises de contact de toute l'équipe depuis `debut`, sans détail par personne.
pub fn total_equipe(b: &Base, debut: &str) -> Avancement {
    compter(b, |e| e.date.as_str() >= debut)
}

/// Compte les personnes à qui un message est parti (une fois chacune) et où elles en sont.
fn compter(b: &Base, garde: impl Fn(&Echange) -> bool) -> Avancement {
    let vues: std::collections::BTreeSet<&String> = b
        .echanges
        .values()
        .filter(|e| e.envoi.is_some() && garde(e))
        .filter_map(|e| e.piste.as_ref())
        .collect();
    let mut a = Avancement::default();
    for l in vues.into_iter().filter_map(|p| b.pistes.get(p)) {
        a.contacts += 1;
        a.acceptees += u32::from(!matches!(l.statut, Statut::AInviter | Statut::Invitee));
        a.reponses += u32::from(matches!(
            l.statut,
            Statut::EnDiscussion | Statut::Devis | Statut::Gagnee
        ));
    }
    a
}

impl Base {
    /// Les objectifs que la personne connectée a le droit de voir, les plus proches d'abord.
    pub fn objectifs_visibles(&self, aujourdhui: &str) -> Vec<&Objectif> {
        let q = self.qui();
        let mut v: Vec<&Objectif> = self
            .objectifs
            .values()
            .filter(|o| o.en_cours(aujourdhui))
            .filter(|o| o.pour(q) || o.par(q) || self.partage(&o.pour, o.pour_id.as_deref()))
            .collect();
        v.sort_by_key(|o| (!o.pour(q), o.echeance.clone(), o.cree));
        v
    }

    /// Si cette personne partage son avancement avec l'équipe.
    fn partage(&self, nom: &str, id: Option<&str>) -> bool {
        self.membres
            .values()
            .any(|m| m.partage && Qui { nom, id }.est(&m.nom, m.membre.as_deref()))
    }

    /// Fixe un objectif à soi (toujours permis) ou à quelqu'un d'autre (droit à part).
    pub fn fixer_objectif(&mut self, mut o: Objectif, quand: i64) -> Result<String, Refus> {
        verifier_termes(o.nombre, &o.debut, &o.echeance)?;
        o.par = self.moi.clone();
        o.par_id = self.moi_id.clone();
        if !o.a_soi() && !self.droits.donner(self.qui()) {
            return Err(Refus::Champ(
                "Donner un objectif à quelqu'un demande un droit (Réglages › Profils et droits)."
                    .into(),
            ));
        }
        o.id = new_id();
        o.cree = quand;
        o.modifie = quand;
        self.noter_fiche(&o);
        let id = o.id.clone();
        self.objectifs.insert(id.clone(), o);
        Ok(id)
    }

    /// Change le nombre ou la date. La personne qui l'a donné (ou se l'est fixé) change ; celle
    /// qui le réalise propose, et l'autre répond.
    pub fn changer_objectif(
        &mut self,
        id: &str,
        nombre: u32,
        echeance: &str,
        mot: &str,
        quand: i64,
    ) -> Result<(), Refus> {
        let mut o = self.objectif_a_moi(id)?;
        verifier_termes(nombre, &o.debut, echeance)?;
        let terme = Terme {
            nombre,
            echeance: echeance.to_owned(),
            mot: mot.trim().to_owned(),
            par: self.moi.clone(),
            quand,
        };
        if o.par(self.qui()) {
            appliquer(&mut o, terme);
        } else {
            o.proposition = Some(terme);
        }
        self.poser_objectif(o, quand);
        Ok(())
    }

    /// Répond à la proposition reçue : l'accepter change l'objectif, la refuser l'efface.
    pub fn repondre_objectif(&mut self, id: &str, oui: bool, quand: i64) -> Result<(), Refus> {
        let mut o = self.objectif_a_moi(id)?;
        if !o.par(self.qui()) {
            return Err(Refus::Champ(
                "C'est à la personne qui a donné l'objectif de répondre.".into(),
            ));
        }
        let terme = o.proposition.take().ok_or(Refus::Introuvable)?;
        if oui {
            appliquer(&mut o, terme);
        }
        self.poser_objectif(o, quand);
        Ok(())
    }

    pub fn clore_objectif(&mut self, id: &str, quand: i64) -> Result<(), Refus> {
        let mut o = self.objectif_a_moi(id)?;
        o.clos = Some(quand);
        self.poser_objectif(o, quand);
        Ok(())
    }

    /// Un objectif créé par erreur disparaît ; les pistes ouvertes pour lui restent.
    pub fn supprimer_objectif(&mut self, id: &str) -> Result<(), Refus> {
        self.objectif_a_moi(id)?;
        self.objectifs.remove(id);
        self.effacer("r.goal", id.to_owned());
        Ok(())
    }

    /// Un objectif que la personne connectée réalise ou a donné.
    fn objectif_a_moi(&self, id: &str) -> Result<Objectif, Refus> {
        let q = self.qui();
        self.objectifs
            .get(id)
            .filter(|o| o.pour(q) || o.par(q))
            .cloned()
            .ok_or(Refus::Introuvable)
    }

    fn poser_objectif(&mut self, mut o: Objectif, quand: i64) {
        o.modifie = quand;
        self.noter_fiche(&o);
        self.objectifs.insert(o.id.clone(), o);
    }

    // ---- Envoi d'un message (fait à la main, hors de Reelin) ----

    /// Note qu'un message est parti : le suivi, l'étape suivante, et la relance. Une seule
    /// relance par personne : après elle, il reste un fait nouveau, ou l'arrêt.
    pub fn marquer_envoyee(
        &mut self,
        piste: &str,
        aujourdhui: &str,
        quand: i64,
    ) -> Result<String, Refus> {
        let l = self.pistes.get(piste).ok_or(Refus::Introuvable)?.clone();
        let p = self.personnes.get(&l.personne).ok_or(Refus::Introuvable)?;
        if p.opposee.is_some() {
            return Err(Refus::NePlusContacter);
        }
        let relance = self.deja_ecrit(&l);
        // Seule une réponse, notée par la personne, fait passer « En discussion ».
        let suivant = match l.statut {
            Statut::AInviter => Statut::Invitee,
            s => s,
        };
        let (action, mot) = if relance {
            ("Fait nouveau, ou arrêt", "Relance notée : ce sera la seule")
        } else if l.statut == Statut::AInviter {
            ("Voir si l'invitation est acceptée", "Invitation notée")
        } else {
            ("Relancer", "Envoi noté, relance prévue")
        };
        // Compte LinkedIn gratuit : le message préparé partira une fois l'invitation acceptée.
        let sans_note = self.longueur_max(&l) == 0;
        let e = Echange {
            id: new_id(),
            piste: Some(l.id.clone()),
            personne: Some(l.personne.clone()),
            date: aujourdhui.to_owned(),
            texte: match l.message.trim() {
                _ if sans_note => format!("Invitation sans note, envoyée par {}", l.envoi),
                "" => format!("{} : envoyé par {}", l.action, l.envoi),
                m => format!("{} : envoyé par {}\n« {m} »", l.action, l.envoi),
            },
            auteur: self.moi.clone(),
            auteur_id: self.moi_id.clone(),
            envoi: Some(l.statut),
            modifie: quand,
            ..Default::default()
        };
        self.noter_fiche(&e);
        self.echanges.insert(e.id.clone(), e);
        if suivant != l.statut {
            self.changer_statut(piste, suivant, quand)?;
        }
        let mut l = self.pistes[piste].clone();
        // Le message parti est dans le suivi ; le suivant s'écrit sur une page blanche.
        if !sans_note {
            l.message.clear();
        }
        self.prevoir(l, action, aujourdhui, quand)?;
        Ok(mot.to_owned())
    }

    /// Un message est déjà parti à cette étape : le prochain est la relance.
    pub(crate) fn deja_ecrit(&self, l: &Piste) -> bool {
        rules::est_relance(&l.action)
            || self
                .echanges
                .values()
                .any(|e| e.piste.as_deref() == Some(l.id.as_str()) && e.envoi == Some(l.statut))
    }

    /// La suite d'un envoi, au bout du délai de relance.
    pub(crate) fn prevoir(
        &mut self,
        mut l: Piste,
        action: &str,
        aujourdhui: &str,
        quand: i64,
    ) -> Result<(), Refus> {
        let jours = i64::from(self.regles.relance_jours.max(1));
        l.echeance = Some(rules::jours_ouvres_apres(aujourdhui, jours).ok_or(Refus::Introuvable)?);
        l.action = action.into();
        self.modifier_piste(l, quand)
    }
}

fn appliquer(o: &mut Objectif, t: Terme) {
    o.avant.push(Terme {
        nombre: o.nombre,
        echeance: o.echeance.clone(),
        mot: String::new(),
        par: t.par.clone(),
        quand: t.quand,
    });
    o.nombre = t.nombre;
    o.echeance = t.echeance;
    if !t.mot.is_empty() {
        o.mot = t.mot;
    }
    o.proposition = None;
}

fn verifier_termes(nombre: u32, debut: &str, echeance: &str) -> Result<(), Refus> {
    if nombre == 0 || nombre > 1_000 {
        return Err(Refus::Champ("Le nombre va de 1 à 1 000.".into()));
    }
    match (rules::jours(debut), rules::jours(echeance)) {
        (Some(d), Some(e)) if e >= d => Ok(()),
        _ => Err(Refus::Champ("La date est à venir, en JJ/MM.".into())),
    }
}

// ------------------------------------------------------------------ droits

/// Qui peut faire quoi en prospection (fiche unique `r.rights`, réglée par un administrateur).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Droits {
    pub id: String,
    /// Peuvent donner un objectif à quelqu'un d'autre.
    pub objectifs: Vec<Personnel>,
    /// Peuvent lancer une recherche payante.
    pub recherches: Vec<Personnel>,
    /// Le total de l'équipe, sans détail par personne, est affiché.
    pub total_equipe: bool,
    /// Les IA reliées par clé ; leur clé est à part (`r.key`).
    pub ias: Vec<crate::ia::Branchement>,
    /// Pour chaque tâche : l'IA d'abord, puis celle de secours.
    pub priorites: BTreeMap<crate::ia::Tache, Vec<String>>,
    /// Plafond par personne et par semaine, en cents de dollar.
    pub plafond_personne: u32,
    /// Une IA de la personne peut travailler dans Reelin (MCP).
    pub mcp: bool,
    /// Elle peut lire les échanges notés et la liste des anciens clients.
    pub mcp_echanges: bool,
    pub modifie: i64,
}

impl Default for Droits {
    fn default() -> Self {
        Droits {
            id: "prospection".into(),
            objectifs: vec![],
            recherches: vec![],
            total_equipe: true,
            ias: vec![],
            priorites: Default::default(),
            plafond_personne: 1_000,
            mcp: false,
            mcp_echanges: false,
            modifie: 0,
        }
    }
}

impl Fiche for Droits {
    const SORTE: &'static str = "r.rights";
    fn id(&self) -> &str {
        &self.id
    }
    fn modifie(&self) -> i64 {
        self.modifie
    }
}

/// Une personne de l'équipe, désignée comme sur une piste.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Personnel {
    pub nom: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
}

impl Personnel {
    pub fn qui(&self) -> Qui<'_> {
        Qui {
            nom: &self.nom,
            id: self.id.as_deref(),
        }
    }
}

impl Droits {
    pub fn donner(&self, q: Qui) -> bool {
        parmi(&self.objectifs, q)
    }
    pub fn chercher(&self, q: Qui) -> bool {
        parmi(&self.recherches, q)
    }
    /// Coche ou décoche une personne.
    pub fn basculer(liste: &mut Vec<Personnel>, p: &Personnel) {
        let avant = liste.len();
        liste.retain(|x| !x.qui().est(&p.nom, p.id.as_deref()));
        if liste.len() == avant {
            liste.push(p.clone());
        }
    }
}

pub fn parmi(liste: &[Personnel], q: Qui) -> bool {
    liste.iter().any(|p| q.est(&p.nom, p.id.as_deref()))
}

/// Les choix d'une personne pour elle-même (fiche `r.member`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Membre {
    pub id: String,
    pub nom: String,
    pub membre: Option<String>,
    /// Partage son avancement avec l'équipe ; privé par défaut.
    pub partage: bool,
    /// Compte LinkedIn payant : l'invitation peut porter une note plus longue.
    pub premium: bool,
    /// Ajoutée sous les e-mails envoyés depuis Reelin.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub signature: String,
    pub modifie: i64,
}

impl Fiche for Membre {
    const SORTE: &'static str = "r.member";
    fn id(&self) -> &str {
        &self.id
    }
    fn modifie(&self) -> i64 {
        self.modifie
    }
}

impl Base {
    /// Mes propres choix (par défaut tant que rien n'est réglé).
    pub fn mes_choix(&self) -> Membre {
        self.choix_de(&self.moi, self.moi_id.as_deref())
    }

    fn choix_de(&self, nom: &str, id: Option<&str>) -> Membre {
        let q = Qui { nom, id };
        self.membres
            .values()
            .find(|m| q.est(&m.nom, m.membre.as_deref()))
            .cloned()
            .unwrap_or_else(|| Membre {
                id: id.unwrap_or(nom).to_owned(),
                nom: nom.to_owned(),
                membre: id.map(str::to_owned),
                ..Default::default()
            })
    }

    pub fn regler_mes_choix(&mut self, f: impl FnOnce(&mut Membre), quand: i64) {
        let mut m = self.mes_choix();
        f(&mut m);
        m.modifie = quand;
        self.noter_fiche(&m);
        self.membres.insert(m.id.clone(), m);
    }

    /// `admin` : vérifié par l'app auprès de l'organisation.
    pub fn regler_droits(
        &mut self,
        admin: bool,
        f: impl FnOnce(&mut Droits),
        quand: i64,
    ) -> Result<(), Refus> {
        if !admin {
            return Err(Refus::Champ("Réservé aux administrateurs.".into()));
        }
        f(&mut self.droits);
        self.droits.modifie = quand;
        let d = self.droits.clone();
        self.noter_fiche(&d);
        Ok(())
    }

    /// La longueur permise pour le message d'une piste, selon l'étape et le compte qui envoie.
    /// Zéro : l'invitation part sans note (compte LinkedIn gratuit).
    pub fn longueur_max(&self, l: &Piste) -> u32 {
        if l.statut != Statut::AInviter {
            self.regles.message_max
        } else if self.choix_de(&l.envoi, l.envoi_id.as_deref()).premium {
            self.regles.invitation_max
        } else {
            self.regles.invitation_gratuit
        }
    }
}

// ------------------------------------------------------------------ règles et consignes

/// Les règles chiffrées que Reelin vérifie, et les consignes données à l'IA (fiche unique
/// `r.rules`), avec leurs versions précédentes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Regles {
    pub id: String,
    pub pme: (u32, u32),
    pub grande: (u32, u32),
    pub invitation_max: u32,
    /// Compte gratuit ; zéro : sans note.
    pub invitation_gratuit: u32,
    pub message_max: u32,
    /// En jours ouvrés.
    pub relance_jours: u32,
    pub communes: String,
    /// Marque → ses consignes.
    pub marques: BTreeMap<String, Consignes>,
    /// Marque (vide : toutes) → ses modèles d'e-mails.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub courriels: BTreeMap<String, Vec<crate::courriel::Modele>>,
    pub versions: Vec<Version>,
    pub modifie: i64,
}

impl Default for Regles {
    fn default() -> Self {
        Regles {
            id: "prospection".into(),
            pme: (3, 5),
            grande: (8, 12),
            invitation_max: 300,
            invitation_gratuit: 0,
            message_max: 500,
            relance_jours: 7,
            communes: String::new(),
            marques: Default::default(),
            courriels: Default::default(),
            versions: vec![],
            modifie: 0,
        }
    }
}

impl Fiche for Regles {
    const SORTE: &'static str = "r.rules";
    fn id(&self) -> &str {
        &self.id
    }
    fn modifie(&self) -> i64 {
        self.modifie
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Consignes {
    pub propose: String,
    pub signaux: String,
    pub viser: String,
    pub ton: String,
    pub jamais: String,
}

impl Consignes {
    pub const TITRES: [&'static str; 5] = [
        "Ce que la marque propose",
        "Signaux à chercher",
        "Personnes à viser",
        "Ton et formules à éviter",
        "Ne jamais faire",
    ];
    pub fn champs(&self) -> [&String; 5] {
        [
            &self.propose,
            &self.signaux,
            &self.viser,
            &self.ton,
            &self.jamais,
        ]
    }
    pub fn de(champs: [String; 5]) -> Self {
        let [propose, signaux, viser, ton, jamais] = champs.map(|c| c.trim().to_owned());
        Consignes {
            propose,
            signaux,
            viser,
            ton,
            jamais,
        }
    }
}

/// Un état précédent des règles, pour y revenir.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Version {
    pub quand: i64,
    /// Qui a remplacé cet état.
    pub par: String,
    /// Les règles d'alors (sans leurs propres versions).
    pub regles: serde_json::Value,
}

impl Base {
    /// Combien d'états précédents des règles sont gardés.
    const VERSIONS: usize = 30;

    /// `admin` : vérifié par l'app auprès de l'organisation. Les autres lisent.
    pub fn changer_regles(
        &mut self,
        admin: bool,
        mut neuves: Regles,
        quand: i64,
    ) -> Result<(), Refus> {
        if !admin {
            return Err(Refus::Champ("Réservé aux administrateurs.".into()));
        }
        let bornes = |(a, b): (u32, u32)| a >= 1 && a <= b && b <= 50;
        if !bornes(neuves.pme) || !bornes(neuves.grande) {
            return Err(Refus::Champ(
                "Contacts : de 1 à 50, le plus petit d'abord.".into(),
            ));
        }
        if !(1..=60).contains(&neuves.relance_jours) {
            return Err(Refus::Champ("Relance : de 1 à 60 jours ouvrés.".into()));
        }
        if neuves.invitation_max > 300 || neuves.invitation_gratuit > 300 {
            return Err(Refus::Champ(
                "LinkedIn n'accepte pas plus de 300 caractères dans une invitation.".into(),
            ));
        }
        let mut avant = self.regles.clone();
        let mut versions = std::mem::take(&mut avant.versions);
        neuves.versions = vec![];
        neuves.modifie = avant.modifie;
        if neuves == avant {
            return Ok(());
        }
        if avant.modifie > 0 {
            versions.push(Version {
                quand,
                par: self.moi.clone(),
                regles: serde_json::to_value(&avant).unwrap_or_default(),
            });
        }
        let trop = versions.len().saturating_sub(Self::VERSIONS);
        versions.drain(..trop);
        neuves.versions = versions;
        neuves.modifie = quand;
        self.noter_fiche(&neuves);
        self.regles = neuves;
        Ok(())
    }

    /// Revient à un état précédent ; l'état quitté est gardé lui aussi.
    pub fn restaurer_regles(&mut self, admin: bool, version: i64, quand: i64) -> Result<(), Refus> {
        let v = self
            .regles
            .versions
            .iter()
            .find(|v| v.quand == version)
            .ok_or(Refus::Introuvable)?;
        let r = serde_json::from_value(v.regles.clone()).map_err(|_| Refus::Introuvable)?;
        self.changer_regles(admin, r, quand)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const JOUR: &str = "2026-12-23";

    fn base(moi: &str) -> Base {
        let mut b = Base {
            moi: moi.into(),
            ..Default::default()
        };
        b.enregistrer_marque(
            Marque {
                id: "m1".into(),
                nom: "Marque Une".into(),
                ..Default::default()
            },
            1,
        );
        b
    }

    fn objectif(pour: &str) -> Objectif {
        Objectif {
            pour: pour.into(),
            nombre: 30,
            debut: "2026-12-21".into(),
            echeance: "2026-12-31".into(),
            ..Default::default()
        }
    }

    fn piste(b: &mut Base, nom: &str, secteur: &str) -> String {
        let societe = b
            .enregistrer_societe(
                Societe {
                    nom: format!("Société {nom}"),
                    secteur: secteur.into(),
                    ..Default::default()
                },
                1,
            )
            .unwrap();
        let personne = b
            .enregistrer_personne(
                Personne {
                    nom: nom.into(),
                    societe: Some(societe),
                    ..Default::default()
                },
                1,
            )
            .unwrap();
        b.nouvelle_piste(
            Piste {
                personne,
                marque: "m1".into(),
                responsable: b.moi.clone(),
                envoi: b.moi.clone(),
                action: "Inviter".into(),
                ..Default::default()
            },
            1,
        )
        .unwrap()
    }

    #[test]
    fn donner_demande_un_droit_se_fixer_non() {
        let mut b = base("Nora");
        assert!(b.fixer_objectif(objectif("Hugo"), 1).is_err());
        assert!(b.fixer_objectif(objectif("Nora"), 1).is_ok());
        b.droits.objectifs.push(Personnel {
            nom: "Nora".into(),
            id: None,
        });
        assert!(b.fixer_objectif(objectif("Hugo"), 2).is_ok());
        assert!(
            b.fixer_objectif(
                Objectif {
                    nombre: 0,
                    ..objectif("Nora")
                },
                3
            )
            .is_err()
        );
    }

    /// Privé par défaut : vu par qui le réalise et qui l'a donné, seulement.
    #[test]
    fn qui_voit_un_objectif() {
        let mut b = base("Nora");
        b.droits.objectifs.push(Personnel {
            nom: "Nora".into(),
            id: None,
        });
        let prive = b.fixer_objectif(objectif("Nora"), 1).unwrap();
        let donne = b.fixer_objectif(objectif("Hugo"), 2).unwrap();
        let vus = |b: &mut Base, qui: &str| {
            b.moi = qui.into();
            let mut v: Vec<String> = b
                .objectifs_visibles(JOUR)
                .iter()
                .map(|o| o.id.clone())
                .collect();
            v.sort();
            v
        };
        let mut deux = vec![prive.clone(), donne.clone()];
        deux.sort();
        assert_eq!(vus(&mut b, "Nora"), deux);
        assert_eq!(vus(&mut b, "Hugo"), vec![donne.clone()]);
        assert!(vus(&mut b, "Camille").is_empty());
        assert!(b.clore_objectif(&donne, 3).is_err(), "ni à changer");
        b.moi = "Nora".into();
        b.regler_mes_choix(|m| m.partage = true, 4);
        assert_eq!(vus(&mut b, "Camille"), vec![prive]);
    }

    #[test]
    fn proposer_un_autre_nombre() {
        let mut b = base("Nora");
        b.droits.objectifs.push(Personnel {
            nom: "Nora".into(),
            id: None,
        });
        let id = b.fixer_objectif(objectif("Hugo"), 1).unwrap();
        b.moi = "Hugo".into();
        b.changer_objectif(&id, 15, "2027-01-08", "Semaine de tournage", 2)
            .unwrap();
        assert_eq!(b.objectifs[&id].nombre, 30, "seulement proposé");
        assert!(b.repondre_objectif(&id, true, 3).is_err());
        b.moi = "Nora".into();
        b.repondre_objectif(&id, true, 3).unwrap();
        let o = &b.objectifs[&id];
        assert_eq!((o.nombre, o.echeance.as_str()), (15, "2027-01-08"));
        assert_eq!((o.avant[0].nombre, o.avant[0].par.as_str()), (30, "Hugo"));
        assert!(o.proposition.is_none());
    }

    #[test]
    fn envoyer_compte_et_ne_relance_qu_une_fois() {
        let mut b = base("Nora");
        let id = b
            .fixer_objectif(
                Objectif {
                    secteur: "Food bio".into(),
                    ..objectif("Nora")
                },
                1,
            )
            .unwrap();
        let food = piste(&mut b, "Un", "Agroalimentaire bio");
        let autre = piste(&mut b, "Deux", "Mobilité");
        let inconnu = piste(&mut b, "Trois", "");
        for l in [&food, &autre, &inconnu] {
            b.marquer_envoyee(l, JOUR, 10).unwrap();
        }
        let av = |b: &Base| avancement(b, &b.objectifs[&id]);
        assert_eq!(av(&b).contacts, 2, "un autre secteur ne compte pas");
        assert_eq!(b.pistes[&food].statut, Statut::Invitee);
        // Sept jours ouvrés après le mercredi 23 décembre.
        assert_eq!(b.pistes[&food].echeance.as_deref(), Some("2027-01-05"));
        b.changer_statut(&food, Statut::Connectee, 11).unwrap();
        b.marquer_envoyee(&food, JOUR, 12).unwrap();
        assert_eq!(b.pistes[&food].statut, Statut::Connectee);
        assert_eq!(b.pistes[&food].action, "Relancer");
        b.marquer_envoyee(&food, JOUR, 13).unwrap();
        assert_eq!(b.pistes[&food].action, "Fait nouveau, ou arrêt");
        b.changer_statut(&food, Statut::EnDiscussion, 14).unwrap();
        assert_eq!(
            av(&b),
            Avancement {
                contacts: 2,
                acceptees: 1,
                reponses: 1
            }
        );
        let p = b.pistes[&autre].personne.clone();
        b.ne_plus_contacter(&p, 15).unwrap();
        assert_eq!(
            b.marquer_envoyee(&autre, JOUR, 16),
            Err(Refus::NePlusContacter)
        );
    }

    #[test]
    fn regles_versionnees() {
        let mut b = base("Nora");
        let avec = |jours| Regles {
            relance_jours: jours,
            ..Default::default()
        };
        b.changer_regles(true, avec(5), 10).unwrap();
        b.changer_regles(true, avec(9), 20).unwrap();
        assert_eq!(b.regles.versions.len(), 1);
        assert!(b.changer_regles(false, avec(3), 25).is_err());
        assert!(b.restaurer_regles(false, 20, 25).is_err());
        assert_eq!(b.regles.relance_jours, 9);
        b.restaurer_regles(true, 20, 30).unwrap();
        assert_eq!(b.regles.relance_jours, 5);
        assert_eq!(b.regles.versions.len(), 2);
        assert!(b.changer_regles(true, avec(0), 40).is_err());
        assert!(b.regler_droits(false, |_| {}, 1).is_err());
    }

    #[test]
    fn longueur_selon_le_compte() {
        let mut b = base("Nora");
        let l = piste(&mut b, "Un", "");
        assert_eq!(b.longueur_max(&b.pistes[&l]), 0, "gratuit : sans note");
        b.regler_mes_choix(|m| m.premium = true, 2);
        assert_eq!(b.longueur_max(&b.pistes[&l]), 300);
        b.changer_statut(&l, Statut::Connectee, 3).unwrap();
        assert_eq!(b.longueur_max(&b.pistes[&l]), 500);
    }
}
