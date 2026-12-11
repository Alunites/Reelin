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
    pub modifie: i64,
}
fiche!(Marque, "r.brand");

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
    /// Client : au moins un devis signé (passe alors dans Outlook, D-04).
    pub client: bool,
    pub modifie: i64,
}
fiche!(Societe, "r.company");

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
    /// Qui suit la piste (« mon client, ton client »).
    pub responsable: String,
    /// Compte utilisé pour l'envoi (LinkedIn ou autre).
    pub envoi: String,
    /// Prochaine action et sa date (`AAAA-MM-JJ`).
    pub action: String,
    pub echeance: Option<String>,
    /// Message préparé (invitation, message 2…), relu par un humain avant envoi.
    pub message: String,
    pub dossier: Option<String>,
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
            Etape::Signe => "Signé",
            Etape::Production => "En production",
            Etape::Facture => "Facturé",
            Etape::Paye => "Payé",
            Etape::Perdu => "Perdu",
        }
    }
}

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
    /// Probabilité de signature, en pour cent.
    pub probabilite: u8,
    pub signature_visee: Option<String>,
    pub action: String,
    pub echeance: Option<String>,
    pub cree: i64,
    pub modifie: i64,
}
fiche!(Dossier, "r.dossier");

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EtatDevis {
    #[default]
    Brouillon,
    Envoye,
    Signe,
    Refuse,
    Remplace,
}

impl EtatDevis {
    pub fn libelle(self) -> &'static str {
        match self {
            EtatDevis::Brouillon => "Brouillon",
            EtatDevis::Envoye => "Envoyé",
            EtatDevis::Signe => "Signé",
            EtatDevis::Refuse => "Refusé",
            EtatDevis::Remplace => "Remplacé",
        }
    }
    /// Envoyé ou au-delà : le contenu ne change plus.
    pub fn fige(self) -> bool {
        !matches!(self, EtatDevis::Brouillon)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ligne {
    pub libelle: String,
    /// Quantité en centièmes (1,5 jour = 150).
    pub quantite: i64,
    pub unite: String,
    /// Prix unitaire HT en centimes.
    pub prix: i64,
    /// Taux de TVA en centièmes de pour cent (20 % = 2000).
    pub tva: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Devis {
    pub id: String,
    pub dossier: String,
    /// `DE-AAAA-NNNN`, donné à la création.
    pub numero: String,
    pub objet: String,
    pub date: String,
    pub validite_jours: u32,
    pub lignes: Vec<Ligne>,
    /// Acompte demandé à la signature, en pour cent.
    pub acompte: u8,
    pub etat: EtatDevis,
    pub conditions: String,
    pub modifie: i64,
}
fiche!(Devis, "r.quote");

/// Réglages de l'organisation dans Reelin.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Reglages {
    pub id: String,
    /// Premier numéro de dossier (6000 par défaut, réglable une fois, D-26).
    pub premier_dossier: u32,
    /// Client dormant après tant de jours sans affaire (365 par défaut, D-07).
    pub dormant_jours: u32,
    pub entreprise: String,
    pub siren: String,
    pub tva_intra: String,
    pub adresse: String,
    pub iban: String,
    pub modifie: i64,
}
fiche!(Reglages, "r.settings");

impl Default for Reglages {
    fn default() -> Self {
        Reglages {
            id: "reglages".into(),
            premier_dossier: 6000,
            dormant_jours: 365,
            entreprise: "Alunites".into(),
            siren: String::new(),
            tva_intra: String::new(),
            adresse: String::new(),
            iban: String::new(),
            modifie: 0,
        }
    }
}
