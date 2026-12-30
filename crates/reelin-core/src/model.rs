//! Les fiches de Reelin. Dates métier en `AAAA-MM-JJ`, instants en millisecondes.

use serde::{Deserialize, Serialize};

/// Une fiche rangée sous une sorte `r.…` du serveur de l'organisation.
pub trait Fiche: Serialize + for<'de> Deserialize<'de> + Clone {
    const SORTE: &'static str;
    fn id(&self) -> &str;
    fn modifie(&self) -> i64;
}

macro_rules! fiche {
    ($t:ty, $s:literal) => {
        impl Fiche for $t {
            const SORTE: &'static str = $s;
            fn id(&self) -> &str {
                &self.id
            }
            fn modifie(&self) -> i64 {
                self.modifie
            }
        }
    };
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Marque {
    pub id: String,
    pub nom: String,
    pub site: String,
    /// Couleur de la marque, `#rrggbb` (le logo est cosmétique, D-15).
    pub couleur: String,
    /// Habillage de ses devis et factures (maquette « Habillage », 19/12/2026). Vide : absent
    /// de la fiche, qui garde son format d'avant.
    #[serde(skip_serializing_if = "Habillage::est_vide")]
    pub habillage: Habillage,
    pub modifie: i64,
}
fiche!(Marque, "r.brand");

/// L'habillage des documents d'une marque, ou d'Alunites (`Reglages::habillage`, documents sans
/// marque) : logo, couleur, mention, pied de page, CGV, polices. Le juridique (raison sociale,
/// SIREN, TVA, adresse, forme, capital, RIB) reste celui de l'entreprise, pour toutes (D-15).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Habillage {
    /// Le logo (fiche `r.asset`, PNG ou JPEG).
    pub logo: Option<String>,
    /// Couleur des documents, `#rrggbb` ; vide : celle de la marque.
    pub couleur: String,
    /// « Superficiel by Alunites » : sous le logo et en pied de page.
    pub mention: String,
    /// Pied de page : site, activité…
    pub pied: String,
    /// Une marque : ses propres CGV, à la place de celles d'Alunites.
    pub cgv_propres: bool,
    /// Le texte des CGV, imprimé à la suite des documents.
    pub cgv: String,
    /// Polices du texte et des titres (fiches `r.asset`, TrueType ou OpenType).
    pub police: Option<String>,
    pub police_titres: Option<String>,
}

/// Un fichier de l'habillage (logo, police), rangé avec les fiches de Reelin : chiffré et partagé
/// par le serveur comme elles (19/12/2026). Une fiche par emplacement (`logo-<marque>`…) : le
/// remplacer réécrit la même fiche.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Fichier {
    pub id: String,
    /// Le nom du fichier déposé.
    pub nom: String,
    /// `image/png`, `image/jpeg`, `font/ttf`, `font/otf`.
    pub mime: String,
    /// Son contenu, en base64.
    pub donnees: String,
    pub taille: u64,
    /// Une police : sa licence permet-elle de l'intégrer dans un PDF (champ `fsType`) ?
    pub integrable: Option<bool>,
    pub modifie: i64,
}
fiche!(Fichier, "r.asset");

impl Habillage {
    pub fn est_vide(&self) -> bool {
        *self == Habillage::default()
    }
}

impl Fichier {
    /// Les octets du fichier.
    pub fn octets(&self) -> Option<Vec<u8>> {
        data_encoding::BASE64.decode(self.donnees.as_bytes()).ok()
    }
}

impl Piste {
    /// Ouverte, mais sans date : elle attend d'être répartie.
    pub fn en_reserve(&self) -> bool {
        self.statut.ouverte() && self.echeance.is_none()
    }
}

/// À qui on s'adresse.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Cible {
    Agence,
    Annonceur,
    AncienClient,
}

impl Cible {
    pub const TOUTES: [Cible; 3] = [Cible::Agence, Cible::Annonceur, Cible::AncienClient];
    pub fn libelle(self) -> &'static str {
        match self {
            Cible::Agence => "Agence",
            Cible::Annonceur => "Annonceur",
            Cible::AncienClient => "Ancien client",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Societe {
    pub id: String,
    pub nom: String,
    pub siren: String,
    pub ville: String,
    pub secteur: String,
    pub site: String,
    pub note: String,
    /// Client : au moins un devis signé, ou marquée à la main (L-25). Visible alors dans Cleis.
    pub client: bool,
    /// Société à ne pas démarcher (C11) : partout, ou pour quelques marques.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exclue: Option<Exclusion>,
    /// Agence, annonceur ou ancien client, quand on le sait.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cible: Option<Cible>,
    /// Ce qui a été raconté de la relation, et ses rappels (L-46).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub relation: Option<crate::relations::Relation>,
    /// D'où vient la fiche (D-57) ; absent : saisie dans l'app.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub origine: Option<Origine>,
    /// L'import qui l'a créée (`r.import`), pour le défaire en entier.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lot: Option<String>,
    pub modifie: i64,
}
fiche!(Societe, "r.company");

/// Une société mise hors de la prospection. Se retire à la main, contrairement à « Ne plus
/// contacter », qui vient de la personne.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Exclusion {
    /// Les marques concernées ; vide : toutes.
    pub marques: Vec<String>,
    pub raison: String,
    pub par: String,
    pub quand: i64,
}

impl Exclusion {
    pub fn vaut_pour(&self, marque: &str) -> bool {
        self.marques.is_empty() || self.marques.iter().any(|m| m == marque)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Personne {
    pub id: String,
    pub prenom: String,
    /// Toujours en majuscules (règle de l'équipe).
    pub nom: String,
    pub poste: String,
    pub societe: Option<String>,
    pub email: String,
    pub telephone: String,
    pub linkedin: String,
    /// « Ne plus contacter » : définitif (RGPD), jamais retiré.
    pub opposee: Option<i64>,
    /// D'où vient la fiche (D-57) ; absent : saisie dans l'app.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub origine: Option<Origine>,
    /// L'import qui l'a créée (`r.import`), pour le défaire en entier.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lot: Option<String>,
    pub modifie: i64,
}
fiche!(Personne, "r.person");

impl Personne {
    pub fn nom_complet(&self) -> String {
        format!("{} {}", self.prenom.trim(), self.nom.trim())
            .trim()
            .to_owned()
    }
    pub fn initiales(&self) -> String {
        let p = self.prenom.chars().next().unwrap_or(' ');
        let n = self.nom.chars().next().unwrap_or(' ');
        format!("{p}{n}").trim().to_uppercase()
    }
}

/// Les étapes d'une piste de prospection. La piste passe en dossier en avant-vente quand un
/// devis se prépare (D-23).
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum Statut {
    #[default]
    AInviter,
    Invitee,
    Connectee,
    EnDiscussion,
    Devis,
    Gagnee,
    Perdue,
    SansSuite,
}

/// Les raisons proposées pour une piste perdue ou un devis refusé.
pub const MOTIFS: [&str; 6] = [
    "Prix",
    "Délai",
    "Un autre prestataire",
    "Projet abandonné",
    "Pas de budget",
    "Sans réponse",
];

impl Statut {
    pub const TOUS: [Statut; 8] = [
        Statut::AInviter,
        Statut::Invitee,
        Statut::Connectee,
        Statut::EnDiscussion,
        Statut::Devis,
        Statut::Gagnee,
        Statut::Perdue,
        Statut::SansSuite,
    ];
    /// Les colonnes de la vue Prospection.
    pub const COLONNES: [Statut; 5] = [
        Statut::AInviter,
        Statut::Invitee,
        Statut::Connectee,
        Statut::EnDiscussion,
        Statut::Devis,
    ];
    pub fn libelle(self) -> &'static str {
        match self {
            Statut::AInviter => "À inviter",
            Statut::Invitee => "Invitée",
            Statut::Connectee => "Connectée",
            Statut::EnDiscussion => "En discussion",
            Statut::Devis => "Devis",
            Statut::Gagnee => "Gagnée",
            Statut::Perdue => "Perdue",
            Statut::SansSuite => "Sans suite",
        }
    }
    pub fn ouverte(self) -> bool {
        !matches!(self, Statut::Gagnee | Statut::Perdue | Statut::SansSuite)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Piste {
    pub id: String,
    pub personne: String,
    pub marque: String,
    pub statut: Statut,
    /// Qui suit la piste (« mon client, ton client ») : prénom affiché.
    pub responsable: String,
    /// Son identifiant de membre de l'organisation (D-57, A4), quand il est connu.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub responsable_id: Option<String>,
    /// Compte utilisé pour l'envoi (LinkedIn ou autre) : prénom affiché.
    pub envoi: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub envoi_id: Option<String>,
    /// Prochaine action et sa date (`AAAA-MM-JJ`).
    pub action: String,
    pub echeance: Option<String>,
    /// Message préparé (invitation, message 2…), relu par un humain avant envoi.
    pub message: String,
    pub dossier: Option<String>,
    /// Priorité reprise du fichier importé (« A », « 1 »…).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub priorite: String,
    /// Comment la personne est arrivée : « Salon », « Recommandation »… (texte libre).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub source: String,
    /// L'objectif pour lequel elle a été ouverte (`r.goal`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub objectif: Option<String>,
    /// Pourquoi elle s'est arrêtée (O6) : un des `MOTIFS`, ou un texte libre.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub motif: String,
    /// Remplie par une IA ou un import, pas encore relue par une personne.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub a_verifier: bool,
    /// D'où vient la piste (D-57) ; absent : saisie dans l'app.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub origine: Option<Origine>,
    /// L'import qui l'a créée (`r.import`), pour le défaire en entier.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lot: Option<String>,
    pub cree: i64,
    pub modifie: i64,
}
fiche!(Piste, "r.lead");

/// Un échange ou un événement, rattaché à une piste, une personne ou un dossier.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Echange {
    pub id: String,
    pub piste: Option<String>,
    pub personne: Option<String>,
    pub dossier: Option<String>,
    pub date: String,
    pub texte: String,
    pub auteur: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub auteur_id: Option<String>,
    /// Un message parti : l'étape où en était la piste à ce moment.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub envoi: Option<Statut>,
    /// L'échange est un e-mail.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub courriel: Option<crate::courriel::Courriel>,
    pub modifie: i64,
}
fiche!(Echange, "r.activity");

/// Un fait sourcé sur une personne ou une société (vérifié par un humain).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Fait {
    pub id: String,
    pub personne: Option<String>,
    pub societe: Option<String>,
    pub texte: String,
    pub source: String,
    pub verifie_par: Option<String>,
    /// D'où vient le fait (D-57) ; absent : saisie dans l'app.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub origine: Option<Origine>,
    pub modifie: i64,
}
fiche!(Fait, "r.fact");

#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum Etape {
    #[default]
    AvantVente,
    /// Appel d'offres : un dossier ouvert avant tout devis, souvent dès les premiers achats
    /// (D-40).
    AppelOffres,
    Signe,
    Production,
    Facture,
    Paye,
    Perdu,
}

impl Etape {
    pub const SUITE: [Etape; 5] = [
        Etape::AvantVente,
        Etape::Signe,
        Etape::Production,
        Etape::Facture,
        Etape::Paye,
    ];
    pub fn libelle(self) -> &'static str {
        match self {
            Etape::AvantVente => "Avant-vente",
            Etape::AppelOffres => "Appel d'offres",
            Etape::Signe => "Signé",
            Etape::Production => "En production",
            Etape::Facture => "Facturé",
            Etape::Paye => "Payé",
            Etape::Perdu => "Perdu",
        }
    }
}

/// Le suivi commercial d'un dossier. Le dossier lui-même (numéro, client, devis, factures) est
/// un projet de la facturation, dans le socle ; `id` est l'identifiant de sa page.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Dossier {
    pub id: String,
    /// Numéro unique, jamais changé ni réattribué (D-05, D-26).
    pub numero: u32,
    pub titre: String,
    pub societe: Option<String>,
    pub contact: Option<String>,
    pub marque: Option<String>,
    pub etape: Etape,
    pub responsable: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub responsable_id: Option<String>,
    /// Probabilité de signature, en pour cent.
    pub probabilite: u8,
    pub signature_visee: Option<String>,
    pub action: String,
    pub echeance: Option<String>,
    pub cree: i64,
    pub modifie: i64,
}
fiche!(Dossier, "r.dossier");

/// Réglages de l'organisation dans Reelin.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Reglages {
    pub id: String,
    /// Premier numéro de dossier (6000 par défaut, réglable une fois, D-26).
    pub premier_dossier: u32,
    /// Une relation est oubliée après tant de jours sans échange (365 par défaut, D-07).
    pub dormant_jours: u32,
    /// Avant : chaude en dessous du premier nombre de jours, à entretenir en dessous du second.
    #[serde(skip_serializing_if = "relation_habituelle")]
    pub relation_jours: [u32; 2],
    pub entreprise: String,
    pub siren: String,
    pub tva_intra: String,
    pub adresse: String,
    pub iban: String,
    /// Mois de début d'exercice (1 à 12 ; 11 : le 1er novembre chez Alunites, D-40).
    pub debut_exercice: u32,
    /// Objectifs de chiffre d'affaires HT en centimes, par exercice et quadrimestre
    /// (« 2026-27/1 »…), fixés par un administrateur (D-41).
    pub objectifs: std::collections::BTreeMap<String, i64>,
    /// Objectifs de marge brute en points de base, sous les mêmes clés.
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub objectifs_marge: std::collections::BTreeMap<String, u32>,
    /// Anciens dossiers : le dossier du catalogue où compter un groupe d'activités (par noms).
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub activites_anciennes: std::collections::BTreeMap<String, String>,
    /// Anciens dossiers : leurs ajustements comptent dans les marges.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub ajustements: bool,
    /// Bac à sable : jour (`AAAA-MM-JJ`) où les échéances du jeu d'essai ont été recalées.
    pub jour_essai: String,
    /// L'habillage d'Alunites : documents sans marque, et CGV par défaut de toutes les marques.
    #[serde(skip_serializing_if = "Habillage::est_vide")]
    pub habillage: Habillage,
    /// Quand l'organisation a été mise en service (D-59) ; avant, aucun numéro réel n'est donné.
    #[serde(skip_serializing_if = "est_nul")]
    pub en_service: i64,
    pub modifie: i64,
}
fn est_nul(n: &i64) -> bool {
    *n == 0
}
/// Un mois, puis cinq.
const RELATION_JOURS: [u32; 2] = [30, 152];
fn relation_habituelle(j: &[u32; 2]) -> bool {
    *j == RELATION_JOURS
}
fiche!(Reglages, "r.settings");

impl Default for Reglages {
    fn default() -> Self {
        Reglages {
            id: "reglages".into(),
            premier_dossier: 6000,
            dormant_jours: 365,
            relation_jours: RELATION_JOURS,
            entreprise: "Alunites".into(),
            siren: String::new(),
            tva_intra: String::new(),
            adresse: String::new(),
            iban: String::new(),
            debut_exercice: 11,
            objectifs: Default::default(),
            objectifs_marge: Default::default(),
            activites_anciennes: Default::default(),
            ajustements: false,
            jour_essai: String::new(),
            habillage: Habillage::default(),
            en_service: 0,
            modifie: 0,
        }
    }
}

/// Une personne de l'équipe (D-57, A4) : son prénom affiché et, dans une organisation, son
/// identifiant de membre. Deux personnes se comparent par identifiant quand les deux en ont un,
/// sinon par prénom (bac à sable, fiches anciennes).
#[derive(Clone, Copy, Debug)]
pub struct Qui<'a> {
    pub nom: &'a str,
    pub id: Option<&'a str>,
}

impl Qui<'_> {
    pub fn est(&self, nom: &str, id: Option<&str>) -> bool {
        match (self.id, id) {
            (Some(a), Some(b)) => a == b,
            _ => self.nom == nom,
        }
    }
}

/// D'où vient une fiche (D-57, préparation de l'IA, des imports et du robot). Une fiche venue
/// d'une IA ou d'un robot est relue par un humain avant d'entrer (règle du projet) ; l'origine
/// reste notée pour la suite.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Origine {
    /// Saisie dans l'app.
    #[default]
    Saisie,
    /// Fichier importé (Excel, CSV, archive).
    Import,
    /// Proposition d'un LLM, collée puis validée.
    Ia,
    /// Tâche de fond.
    Robot,
}
