//! Facturation électronique (réforme française) : ce que Reelin sait d'une facture confiée à une
//! plateforme agréée, et d'une facture reçue. Reelin n'est pas une plateforme : il prépare,
//! contrôle, confie et suit. Aucun appel ici : l'appelant fait l'échange et rend la réponse.
//!
//! - L'état de la transmission ([`Envoi`], sorte `r.transmission`) est tenu à part de l'état de la
//!   facture : une facture émise reste émise, que son envoi passe ou non.
//! - Jamais deux envois : la clé d'un envoi est l'identifiant de la facture. Une demande restée
//!   sans réponse est d'abord **cherchée** sur la plateforme par sa clé, et renvoyée seulement si
//!   la plateforme ne la connaît pas ([`Envoi::action`]).
//! - Les codes de statut sont ceux de la réforme (200 déposée … 213 rejetée).

use crate::commandes::Commande;
use crate::facturation::{
    DocId, Invoice, InvoiceState, Operation, Purchase, PurchaseStatus, Regime, Settings, Step,
    split_address,
};
use crate::ids::{SpaceId, Timestamp};
use serde::{Deserialize, Serialize};

// ------------------------------------------------------------------ statuts

/// Un statut du cycle de vie, par son code officiel. Un code inconnu se garde tel quel.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Statut(pub u16);

impl Statut {
    pub const DEPOSEE: Statut = Statut(200);
    pub const EMISE: Statut = Statut(201);
    pub const RECUE: Statut = Statut(202);
    pub const MISE_A_DISPOSITION: Statut = Statut(203);
    pub const PRISE_EN_CHARGE: Statut = Statut(204);
    pub const APPROUVEE: Statut = Statut(205);
    pub const APPROUVEE_EN_PARTIE: Statut = Statut(206);
    pub const EN_LITIGE: Statut = Statut(207);
    pub const SUSPENDUE: Statut = Statut(208);
    pub const COMPLETEE: Statut = Statut(209);
    pub const REFUSEE: Statut = Statut(210);
    pub const PAIEMENT_TRANSMIS: Statut = Statut(211);
    pub const ENCAISSEE: Statut = Statut(212);
    pub const REJETEE: Statut = Statut(213);

    pub fn libelle(self) -> String {
        match self.0 {
            200 => "Déposée",
            201 => "Émise par la plateforme",
            202 => "Reçue par la plateforme du client",
            203 => "Mise à disposition",
            204 => "Prise en charge",
            205 => "Approuvée",
            206 => "Approuvée en partie",
            207 => "En litige",
            208 => "Suspendue",
            209 => "Complétée",
            210 => "Refusée",
            211 => "Paiement transmis",
            212 => "Encaissée",
            213 => "Rejetée",
            n => return format!("Statut {n}"),
        }
        .to_owned()
    }

    /// Un motif accompagne ce statut.
    pub fn attend_motif(self) -> bool {
        matches!(self.0, 206 | 207 | 208 | 210 | 213)
    }

    /// La facture est à corriger : refusée par le client ou rejetée par une plateforme.
    pub fn echec(self) -> bool {
        matches!(self, Statut::REFUSEE | Statut::REJETEE)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Origine {
    /// Lu sur la plateforme.
    #[default]
    Plateforme,
    /// Posé dans Reelin, à transmettre à la plateforme.
    Reelin,
    /// Noté à la main, d'après la plateforme.
    Main,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Evenement {
    pub statut: Statut,
    pub quand: Timestamp,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub motif: String,
    pub origine: Origine,
    /// Noté à la main : le nom de la plateforme où il a été lu.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub lu_sur: String,
    /// Montant encaissé (centimes), avec le statut 212.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub montant: Option<i64>,
    /// Posé dans Reelin et pas encore pris par la plateforme.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub a_transmettre: bool,
}

/// Ajoute un statut s'il est nouveau, dans l'ordre du temps : le même relu sur la plateforme, ou
/// le dernier répété, ne compte qu'une fois.
fn noter(historique: &mut Vec<Evenement>, e: Evenement) -> bool {
    let relu = historique
        .iter()
        .any(|x| x.statut == e.statut && x.quand == e.quand);
    if relu || historique.last().is_some_and(|x| x.statut == e.statut) {
        return false;
    }
    historique.push(e);
    historique.sort_by_key(|x| x.quand);
    true
}

// ------------------------------------------------------------------ envoi

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Etape {
    /// Dans la file, pas encore demandé.
    #[default]
    Attente,
    /// Demandé ; la réponse n'est pas connue.
    Demande,
    /// La plateforme a la facture.
    Confie,
    /// La plateforme n'a pas voulu du fichier.
    Bloque,
}

/// Ce qu'il y a à faire pour un envoi.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Deposer,
    /// Demander à la plateforme si elle a déjà cette clé, avant tout nouvel envoi.
    Chercher,
}

/// Ce que la plateforme a répondu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reponse {
    /// Prise, avec son identifiant ; aussi quand la clé était déjà connue.
    Prise(String),
    /// Recherche : cette clé n'est pas connue.
    Inconnue,
    /// Fichier refusé d'emblée.
    Refus(String),
    /// Pas de réponse : on ne sait pas si la demande est arrivée.
    Coupure(String),
}

/// Le temps laissé à une demande en cours avant qu'un poste (celui-ci ou un autre) la reprenne.
pub const DELAI_REPONSE: i64 = 120;

/// L'attente avant l'essai suivant (secondes) : une minute, puis de plus en plus, une heure au
/// plus.
pub fn attente(tentatives: u32) -> i64 {
    [60, 300, 900, 3600][(tentatives.max(1) as usize - 1).min(3)]
}

/// L'envoi d'une facture par la plateforme (fiche `r.transmission`, une par facture).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Envoi {
    /// L'identifiant de la facture : aussi la clé donnée à la plateforme.
    pub id: String,
    pub space: SpaceId,
    pub facture: DocId,
    /// Le nom de la plateforme ; vide : suivi noté à la main.
    pub plateforme: String,
    pub etape: Etape,
    /// L'identifiant du flux donné par la plateforme.
    pub flux: String,
    /// SHA-256 du fichier confié.
    pub empreinte: String,
    pub tentatives: u32,
    /// Pas d'essai avant cet instant.
    pub prochain: Timestamp,
    pub erreur: String,
    pub historique: Vec<Evenement>,
    pub cree: Timestamp,
    pub updated: Timestamp,
}

impl Envoi {
    pub fn nouveau(inv: &Invoice, plateforme: &str, quand: Timestamp) -> Envoi {
        Envoi {
            id: inv.id.to_string(),
            space: inv.space,
            facture: inv.id,
            plateforme: plateforme.to_owned(),
            prochain: quand,
            cree: quand,
            updated: quand,
            ..Default::default()
        }
    }

    /// Ce qu'il y a à faire maintenant ; rien tant qu'une demande récente attend sa réponse.
    pub fn action(&self, maintenant: Timestamp) -> Option<Action> {
        if self.plateforme.is_empty() || maintenant < self.prochain {
            return None;
        }
        match self.etape {
            Etape::Attente => Some(Action::Deposer),
            Etape::Demande => Some(Action::Chercher),
            Etape::Confie | Etape::Bloque => None,
        }
    }

    /// La demande part : à écrire **avant** l'appel, pour qu'une coupure ou un autre poste sache
    /// qu'elle est peut-être arrivée.
    pub fn partir(&mut self, empreinte: String, maintenant: Timestamp) {
        self.etape = Etape::Demande;
        self.empreinte = empreinte;
        self.tentatives += 1;
        self.prochain = maintenant + DELAI_REPONSE;
    }

    pub fn repondre(&mut self, r: Reponse, maintenant: Timestamp) {
        if self.etape == Etape::Confie {
            return;
        }
        match r {
            Reponse::Prise(flux) => {
                self.etape = Etape::Confie;
                self.flux = flux;
                self.erreur.clear();
            }
            Reponse::Inconnue => {
                self.etape = Etape::Attente;
                self.prochain = maintenant;
            }
            Reponse::Refus(m) => {
                self.etape = Etape::Bloque;
                self.erreur = m;
            }
            Reponse::Coupure(m) => {
                self.prochain = maintenant + attente(self.tentatives);
                self.erreur = m;
            }
        }
    }

    /// Remet dans la file un envoi bloqué, ou avance le prochain essai.
    pub fn relancer(&mut self, maintenant: Timestamp) {
        if self.etape == Etape::Bloque {
            self.etape = Etape::Attente;
        }
        if self.etape != Etape::Confie {
            self.prochain = maintenant;
            self.erreur.clear();
        }
    }

    pub fn noter(&mut self, e: Evenement) -> bool {
        noter(&mut self.historique, e)
    }

    /// Le dernier statut connu.
    pub fn statut(&self) -> Option<Statut> {
        self.historique.last().map(|e| e.statut)
    }

    /// L'état en deux mots, pour la facture et la liste.
    pub fn libelle(&self) -> String {
        match (self.etape, self.statut()) {
            (_, Some(s)) => s.libelle(),
            (Etape::Attente, _) => "En file d'attente".into(),
            (Etape::Demande, _) if self.erreur.is_empty() => "Envoi en cours".into(),
            (Etape::Demande, _) => "Nouvel essai prévu".into(),
            (Etape::Confie, _) => "Confiée à la plateforme".into(),
            (Etape::Bloque, _) => "Envoi bloqué".into(),
        }
    }

    /// Quelqu'un doit s'en occuper.
    pub fn a_traiter(&self) -> bool {
        self.etape == Etape::Bloque || self.statut().is_some_and(Statut::echec)
    }

    /// La plateforme attend encore des nouvelles, ou peut en donner.
    pub fn suivi(&self) -> bool {
        self.etape == Etape::Confie
            && !self
                .statut()
                .is_some_and(|s| s.echec() || s == Statut::ENCAISSEE)
    }
}

/// Le statut « Encaissée » à déclarer : la TVA d'une prestation de services est due à
/// l'encaissement, sauf option pour les débits. Rend le montant encaissé.
pub fn encaissement_a_declarer(e: &Envoi, inv: &Invoice) -> Option<i64> {
    let confiee = e.etape == Etape::Confie || e.plateforme.is_empty() && !e.historique.is_empty();
    (confiee
        && inv.state() == InvoiceState::Cashed
        && inv.operation != Operation::Goods
        && !inv.vat_on_debits
        && !inv.is_credit()
        && !e.historique.iter().any(|x| x.statut == Statut::ENCAISSEE)
        && !e.statut().is_some_and(Statut::echec))
    .then(|| inv.paid())
}

/// Ce qu'un statut change à la facture : son état avance, il ne recule jamais, et un paiement
/// déjà noté reste.
pub fn reporter(inv: &mut Invoice, e: &Evenement) -> bool {
    use InvoiceState::*;
    let avant = inv.state();
    if !inv.issued() || matches!(avant, Cashed | Rejected) {
        return false;
    }
    let apres = match e.statut {
        Statut::DEPOSEE if avant == Issued => Sent,
        Statut::APPROUVEE => Approved,
        Statut::EN_LITIGE | Statut::APPROUVEE_EN_PARTIE | Statut::SUSPENDUE => Disputed,
        Statut::REFUSEE | Statut::REJETEE => Rejected,
        _ => return false,
    };
    if apres == avant {
        return false;
    }
    let note = if e.motif.is_empty() {
        "Facture électronique".to_owned()
    } else {
        format!("Facture électronique : {}", e.motif)
    };
    inv.steps.push(Step {
        state: apres,
        at: e.quand,
        note,
    });
    true
}

// ------------------------------------------------------------------ contrôle avant le départ

/// Un point à corriger avant l'envoi (`bloquant`), ou à regarder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Point {
    pub texte: String,
    pub bloquant: bool,
}

/// Le chemin d'une facture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Circuit {
    /// Entre entreprises établies en France : par la plateforme.
    Facture,
    /// Client particulier ou étranger : seules des données de vente se déclarent (e-reporting).
    Declaration,
}

fn chiffres(s: &str) -> String {
    s.chars().filter(char::is_ascii_digit).collect()
}

/// Un SIREN : neuf chiffres, clé juste.
pub fn siren_valable(s: &str) -> bool {
    let c = chiffres(s);
    c.len() == 9
        && c.bytes()
            .rev()
            .enumerate()
            .map(|(i, b)| {
                let d = u32::from(b - b'0') * if i % 2 == 1 { 2 } else { 1 };
                if d > 9 { d - 9 } else { d }
            })
            .sum::<u32>()
            .is_multiple_of(10)
}

/// Le numéro de TVA français de ce SIREN.
pub fn tva_de(siren: &str) -> Option<String> {
    let c = chiffres(siren);
    let n: u64 = c.parse().ok().filter(|_| c.len() == 9)?;
    Some(format!("FR{:02}{c}", (12 + 3 * (n % 97)) % 97))
}

fn serre(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect::<String>()
        .to_uppercase()
}

pub fn circuit(inv: &Invoice) -> Circuit {
    let c = &inv.client;
    let tva = serre(&c.vat_number);
    let etranger = tva.len() > 2 && tva.is_char_boundary(2) && {
        let pays = &tva[..2];
        pays.bytes().all(|b| b.is_ascii_uppercase()) && pays != "FR"
    };
    let etranger = etranger || !c.pays.is_empty();
    let particulier = c.siren.trim().is_empty() && tva.is_empty() && c.legal_name.trim().is_empty();
    if etranger || particulier {
        Circuit::Declaration
    } else {
        Circuit::Facture
    }
}

/// Les taux de TVA de France métropolitaine, en points de base.
const TAUX: [u32; 4] = [2000, 1000, 550, 210];

/// Contrôle une facture émise avant de la confier à la plateforme. `origine` : la facture qu'un
/// avoir corrige. `essai` : les SIREN fictifs du bac à sable passent, signalés.
pub fn controler(
    inv: &Invoice,
    s: &Settings,
    origine: Option<&Invoice>,
    essai: bool,
) -> Vec<Point> {
    let mut v = vec![];
    let mut point = |mal: bool, bloquant: bool, texte: &str| {
        if mal {
            v.push(Point {
                texte: texte.to_owned(),
                bloquant,
            });
        }
    };
    point(
        !inv.issued() || inv.number.trim().is_empty(),
        true,
        "La facture n'est pas encore émise",
    );
    point(
        inv.state() == InvoiceState::Rejected,
        true,
        "Facture rejetée : faites un avoir et une nouvelle facture",
    );
    // Notre entreprise.
    point(
        s.legal_name.trim().is_empty(),
        true,
        "Raison sociale de votre entreprise absente",
    );
    point(
        chiffres(&s.siren).len() != 9,
        true,
        "SIREN de votre entreprise absent ou incomplet",
    );
    point(
        chiffres(&s.siren).len() == 9 && !siren_valable(&s.siren),
        !essai,
        "SIREN de votre entreprise inexact",
    );
    point(
        split_address(&s.address).1.is_empty(),
        true,
        "Adresse de votre entreprise sans code postal",
    );
    if s.regime != Regime::Franchise {
        point(
            s.vat_number.trim().is_empty(),
            true,
            "Numéro de TVA de votre entreprise absent",
        );
        point(
            !s.vat_number.trim().is_empty() && tva_de(&s.siren) != Some(serre(&s.vat_number)),
            !essai,
            "Numéro de TVA de votre entreprise différent de son SIREN",
        );
    }
    point(
        s.escompte.trim().is_empty(),
        false,
        "Conditions d'escompte absentes (Entreprise et mentions)",
    );
    // Le client.
    if circuit(inv) == Circuit::Facture {
        let c = &inv.client;
        let siren = chiffres(&c.siren);
        point(
            siren.len() != 9,
            true,
            "SIREN du client absent ou incomplet : ajoutez-le à sa fiche",
        );
        point(
            siren.len() == 9 && !siren_valable(&siren),
            !essai,
            "SIREN du client inexact",
        );
        point(
            !c.vat_number.trim().is_empty() && tva_de(&siren) != Some(serre(&c.vat_number)),
            false,
            "Numéro de TVA du client différent de son SIREN",
        );
        point(
            split_address(&c.address).1.is_empty(),
            true,
            "Adresse du client sans code postal",
        );
    }
    // Les montants.
    let t = inv.totals();
    point(t.incl == 0, true, "Le montant de la facture est nul");
    point(
        t.vat.iter().any(|(r, _, _)| *r != 0 && !TAUX.contains(r)),
        true,
        "Un taux de TVA n'existe pas en France",
    );
    point(
        s.regime != Regime::Franchise
            && inv.client.regime == crate::devises::RegimeTva::France
            && t.vat.iter().any(|(r, _, _)| *r == 0),
        true,
        "TVA à 0 % : la facture ne dit pas pourquoi",
    );
    point(
        s.regime == Regime::Franchise && t.vat_total() != 0,
        true,
        "TVA facturée alors que l'entreprise est en franchise",
    );
    point(
        inv.client.regime != crate::devises::RegimeTva::France && t.vat_total() != 0,
        true,
        "TVA facturée à un client qui n'est pas à la TVA française",
    );
    point(
        inv.client.regime == crate::devises::RegimeTva::Autre
            && inv.client.mention_tva.trim().is_empty(),
        true,
        "La mention de l'exonération manque (fiche du client)",
    );
    point(
        inv.client.regime == crate::devises::RegimeTva::Union
            && inv.client.vat_number.trim().is_empty(),
        true,
        "Autoliquidation : le numéro de TVA du client manque",
    );
    point(
        !inv.is_credit() && inv.due < inv.date,
        true,
        "L'échéance est avant la date de la facture",
    );
    point(
        inv.is_credit() && origine.is_none_or(|o| o.number.is_empty()),
        true,
        "L'avoir ne cite pas la facture qu'il corrige",
    );
    v
}

// ------------------------------------------------------------------ factures reçues

/// Ce qu'une facture reçue dit d'elle-même (Factur-X, ou XML « CII »).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Lue {
    pub numero: String,
    /// 380 facture, 386 acompte, 381 et 503 avoirs.
    pub type_code: String,
    pub date: Option<i64>,
    pub echeance: Option<i64>,
    pub vendeur: String,
    pub vendeur_siren: String,
    pub vendeur_tva: String,
    pub acheteur: String,
    pub acheteur_siren: String,
    /// Le bon de commande cité.
    pub commande: String,
    pub devise: String,
    /// Centimes, du signe du fichier.
    pub ht: i64,
    pub tva: i64,
    pub ttc: i64,
    pub lignes: Vec<(String, i64)>,
    /// Franchise en base du vendeur (art. 293 B).
    pub franchise: bool,
}

impl Lue {
    pub fn avoir(&self) -> bool {
        matches!(self.type_code.as_str(), "381" | "396" | "502" | "503")
    }
    /// L'achat qu'elle décrit, à compléter (espace, dossier, fichier).
    pub fn achat(&self, id: DocId) -> Purchase {
        Purchase {
            id,
            supplier_name: self.vendeur.clone(),
            number: self.numero.clone(),
            date: self.date.unwrap_or(0),
            echeance: self.echeance,
            excl: self.signe(self.ht),
            vat: self.signe(self.tva),
            description: self.lignes.first().map(|l| l.0.clone()).unwrap_or_default(),
            mention: if self.franchise {
                "VAT not applicable, art. 293 B of the CGI".into()
            } else {
                String::new()
            },
            ..Default::default()
        }
    }
    /// Le montant pour nos comptes : un avoir diminue les achats, quel que soit le signe écrit.
    fn signe(&self, c: i64) -> i64 {
        if self.avoir() { -c.abs() } else { c }
    }
}

/// Le XML sans les préfixes de ses balises (`<ram:ID>` : `<ID>`) : chaque logiciel les choisit.
fn sans_prefixes(xml: &str) -> String {
    let mut out = String::with_capacity(xml.len());
    let mut reste = xml;
    while let Some(i) = reste.find('<') {
        out.push_str(&reste[..=i]);
        reste = &reste[i + 1..];
        if let Some(r) = reste.strip_prefix('/') {
            out.push('/');
            reste = r;
        }
        let fin = reste
            .find(|c: char| c.is_whitespace() || matches!(c, '>' | '/' | '<'))
            .unwrap_or(reste.len());
        if let Some(d) = reste[..fin].find(':') {
            reste = &reste[d + 1..];
        }
    }
    out.push_str(reste);
    out
}

/// Le contenu de la première balise `nom`, et ce qui suit.
fn balise<'a>(xml: &'a str, nom: &str) -> Option<(&'a str, &'a str)> {
    let mut a = 0;
    loop {
        let i = xml[a..].find(&format!("<{nom}"))? + a;
        let apres = i + 1 + nom.len();
        a = apres;
        // `<ID` ne doit pas prendre `<IDType`.
        if !xml[apres..].starts_with(|c: char| c == '>' || c.is_whitespace()) {
            continue;
        }
        let debut = xml[apres..].find('>')? + apres + 1;
        if xml[..debut].ends_with("/>") {
            continue;
        }
        let fermeture = format!("</{nom}>");
        let fin = xml[debut..].find(&fermeture)? + debut;
        return Some((&xml[debut..fin], &xml[fin + fermeture.len()..]));
    }
}

fn bloc<'a>(xml: &'a str, nom: &str) -> &'a str {
    balise(xml, nom).map_or("", |b| b.0)
}

fn texte(xml: &str, nom: &str) -> String {
    bloc(xml, nom)
        .trim()
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

/// Un montant décimal en centimes, au plus proche.
fn centimes(s: &str) -> Option<i64> {
    let s = s.trim().replace(',', ".");
    let (negatif, s) = match s.strip_prefix('-') {
        Some(r) => (true, r),
        None => (false, s.strip_prefix('+').unwrap_or(&s)),
    };
    let (entier, dec) = s.split_once('.').unwrap_or((s, ""));
    if (entier.is_empty() && dec.is_empty())
        || !entier
            .bytes()
            .chain(dec.bytes())
            .all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let d = |i: usize| dec.as_bytes().get(i).map_or(0, |b| i64::from(b - b'0'));
    let e: i64 = if entier.is_empty() {
        0
    } else {
        entier.parse().ok()?
    };
    let c = e
        .checked_mul(100)?
        .checked_add(d(0) * 10 + d(1) + i64::from(d(2) >= 5))?;
    Some(if negatif { -c } else { c })
}

fn jour(xml: &str) -> Option<i64> {
    let d = texte(xml, "DateTimeString");
    if d.len() < 8 || !d.is_ascii() {
        return None;
    }
    crate::jours::days_from_ymd(
        d[..4].parse().ok()?,
        d[4..6].parse().ok()?,
        d[6..8].parse().ok()?,
    )
}

/// Le nom des factures UBL, l'autre langue des factures européennes.
pub const UBL: &str = "urn:oasis:names:specification:ubl";

/// Lit une facture reçue, en CII (celle du Factur-X) ou en UBL. Un fichier illisible ou incomplet
/// est refusé avec la raison.
pub fn lire_facture(xml: &str) -> Result<Lue, String> {
    if xml.contains("CrossIndustryInvoice") {
        lire_cii(xml)
    } else {
        lire_ubl(xml)
    }
}

/// Une date `2027-01-31`.
fn jour_iso(d: &str) -> Option<i64> {
    let d = d.get(..10)?;
    let mut p = d.split('-');
    crate::jours::days_from_ymd(
        p.next()?.parse().ok()?,
        p.next()?.parse().ok()?,
        p.next()?.parse().ok()?,
    )
}

fn lire_ubl(xml: &str) -> Result<Lue, String> {
    let x = sans_prefixes(xml);
    // Les extensions du début peuvent porter leurs propres numéros.
    let x = x
        .split_once("</UBLExtensions>")
        .map_or(x.as_str(), |(_, r)| r);
    let avoir = xml.contains(":CreditNote-2");
    let ligne = if avoir {
        "CreditNoteLine"
    } else {
        "InvoiceLine"
    };
    // L'en-tête s'arrête à la première ligne : chaque ligne a aussi un ID.
    let tete = x.split_once(&format!("<{ligne}")).map_or(x, |(t, _)| t);
    let numero = texte(tete, "ID");
    if numero.is_empty() {
        return Err("Cette facture n'a pas de numéro lisible".into());
    }
    let tiers = |role: &str| {
        let b = bloc(bloc(x, role), "Party");
        let legal = bloc(b, "PartyLegalEntity");
        let nom = texte(legal, "RegistrationName");
        (
            if nom.is_empty() {
                texte(bloc(b, "PartyName"), "Name")
            } else {
                nom
            },
            chiffres(&texte(legal, "CompanyID"))
                .chars()
                .take(9)
                .collect::<String>(),
            texte(bloc(b, "PartyTaxScheme"), "CompanyID"),
        )
    };
    let (vendeur, vendeur_siren, vendeur_tva) = tiers("AccountingSupplierParty");
    let (acheteur, acheteur_siren, _) = tiers("AccountingCustomerParty");
    let somme = bloc(x, "LegalMonetaryTotal");
    let montant = |nom: &str| centimes(&texte(somme, nom));
    let ht = montant("TaxExclusiveAmount").ok_or("Le montant hors taxes est illisible")?;
    let ttc = montant("TaxInclusiveAmount").ok_or("Le montant TTC est illisible")?;
    let mut lignes = vec![];
    let mut reste = x;
    while let Some((l, suite)) = balise(reste, ligne) {
        lignes.push((
            texte(bloc(l, "Item"), "Name"),
            centimes(&texte(l, "LineExtensionAmount")).unwrap_or(0),
        ));
        reste = suite;
    }
    let premier = |noms: [&str; 2]| {
        noms.into_iter()
            .map(|n| texte(tete, n))
            .find(|t| !t.is_empty())
            .unwrap_or_default()
    };
    let commande = texte(bloc(tete, "OrderReference"), "ID");
    Ok(Lue {
        numero,
        type_code: match premier(["InvoiceTypeCode", "CreditNoteTypeCode"]) {
            t if t.is_empty() && avoir => "381".into(),
            t => t,
        },
        date: jour_iso(&texte(tete, "IssueDate")),
        echeance: jour_iso(&premier(["DueDate", "PaymentDueDate"])),
        vendeur,
        vendeur_siren,
        vendeur_tva,
        acheteur,
        acheteur_siren,
        commande: if commande.is_empty() {
            texte(tete, "BuyerReference")
        } else {
            commande
        },
        devise: texte(tete, "DocumentCurrencyCode"),
        ht,
        // La somme des taxes peut être donnée deux fois, dans deux monnaies : l'écart, lui, est sûr.
        tva: ttc - ht,
        ttc,
        lignes,
        franchise: x.contains("293 B"),
    })
}

/// Une facture en CII, seule ou tirée d'un Factur-X.
pub fn lire_cii(xml: &str) -> Result<Lue, String> {
    let x = sans_prefixes(xml);
    let doc = bloc(&x, "ExchangedDocument");
    let numero = texte(doc, "ID");
    if numero.is_empty() {
        return Err("Cette facture n'a pas de numéro lisible".into());
    }
    let tiers = |role: &str| {
        let b = bloc(&x, role);
        let tva = texte(bloc(b, "SpecifiedTaxRegistration"), "ID");
        (
            texte(b, "Name"),
            chiffres(&texte(bloc(b, "SpecifiedLegalOrganization"), "ID"))
                .chars()
                .take(9)
                .collect::<String>(),
            tva,
        )
    };
    let (vendeur, vendeur_siren, vendeur_tva) = tiers("SellerTradeParty");
    let (acheteur, acheteur_siren, _) = tiers("BuyerTradeParty");
    let regl = bloc(&x, "ApplicableHeaderTradeSettlement");
    let somme = bloc(&x, "SpecifiedTradeSettlementHeaderMonetarySummation");
    let montant = |nom: &str| centimes(&texte(somme, nom));
    let ht = montant("TaxBasisTotalAmount").ok_or("Le montant hors taxes est illisible")?;
    let tva = montant("TaxTotalAmount").unwrap_or(0);
    let mut lignes = vec![];
    let mut reste = x.as_str();
    while let Some((l, suite)) = balise(reste, "IncludedSupplyChainTradeLineItem") {
        lignes.push((
            texte(bloc(l, "SpecifiedTradeProduct"), "Name"),
            centimes(&texte(l, "LineTotalAmount")).unwrap_or(0),
        ));
        reste = suite;
    }
    let commande = texte(bloc(&x, "BuyerOrderReferencedDocument"), "IssuerAssignedID");
    Ok(Lue {
        numero,
        type_code: texte(doc, "TypeCode"),
        date: jour(bloc(doc, "IssueDateTime")),
        echeance: jour(bloc(regl, "DueDateDateTime")),
        vendeur,
        vendeur_siren,
        vendeur_tva,
        acheteur,
        acheteur_siren,
        commande: if commande.is_empty() {
            texte(&x, "BuyerReference")
        } else {
            commande
        },
        devise: texte(regl, "InvoiceCurrencyCode"),
        ht,
        tva,
        ttc: montant("GrandTotalAmount").unwrap_or(ht + tva),
        lignes,
        franchise: x.contains("293 B"),
    })
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tri {
    #[default]
    AVerifier,
    Acceptee,
    Refusee,
}

/// Une facture reçue (fiche `r.received`) : à vérifier, puis acceptée (elle devient un achat) ou
/// refusée avec son motif.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Recue {
    pub id: String,
    pub space: SpaceId,
    /// L'identifiant du flux sur la plateforme ; vide : fichier déposé à la main.
    pub flux: String,
    pub plateforme: String,
    pub lue: Lue,
    /// Le fichier d'origine, scellé dans l'espace Facturation (identifiant, nom).
    pub fichier: Option<(String, String)>,
    pub tri: Tri,
    pub achat: Option<DocId>,
    pub historique: Vec<Evenement>,
    pub cree: Timestamp,
    pub updated: Timestamp,
}

impl Recue {
    pub fn noter(&mut self, e: Evenement) -> bool {
        noter(&mut self.historique, e)
    }

    /// L'achat qu'elle devient, approuvé : elle vient d'être vérifiée.
    pub fn en_achat(&self, id: DocId, quand: Timestamp) -> Purchase {
        Purchase {
            space: self.space,
            status: PurchaseStatus::Approved,
            file: self.fichier.clone(),
            created: quand,
            ..self.lue.achat(id)
        }
    }
}

fn meme_nom(a: &str, b: &str) -> bool {
    let (a, b) = (serre(a), serre(b));
    !a.is_empty() && a == b
}

/// La même facture déjà là : une autre reçue (même vendeur, même numéro), ou un achat saisi.
pub fn doublon<'a>(
    r: &Recue,
    recues: impl IntoIterator<Item = &'a Recue>,
    achats: impl IntoIterator<Item = &'a Purchase>,
) -> Option<String> {
    let l = &r.lue;
    let numero = serre(&l.numero);
    let recue = recues.into_iter().any(|x| {
        x.id != r.id
            && serre(&x.lue.numero) == numero
            && if x.lue.vendeur_siren.is_empty() || l.vendeur_siren.is_empty() {
                meme_nom(&x.lue.vendeur, &l.vendeur)
            } else {
                x.lue.vendeur_siren == l.vendeur_siren
            }
    });
    if recue {
        return Some("Cette facture est déjà arrivée".into());
    }
    achats
        .into_iter()
        .any(|p| {
            Some(p.id) != r.achat
                && serre(&p.number) == numero
                && meme_nom(&p.supplier_name, &l.vendeur)
        })
        .then(|| "Un achat porte déjà ce numéro pour ce fournisseur".into())
}

/// Ce qui cloche dans une facture reçue, à regarder avant de l'accepter.
pub fn alertes(r: &Recue, s: &Settings) -> Vec<String> {
    let l = &r.lue;
    let mut v = vec![];
    let nous = chiffres(&s.siren);
    if !l.acheteur_siren.is_empty() && !nous.is_empty() && l.acheteur_siren != nous {
        v.push(format!("Adressée à une autre entreprise : {}", l.acheteur));
    }
    if (l.ht + l.tva - l.ttc).abs() > 1 {
        v.push("Le total TTC ne correspond pas au HT et à la TVA".into());
    }
    if l.vendeur_siren.is_empty() {
        v.push("Le fournisseur n'indique pas son SIREN".into());
    }
    if !l.devise.is_empty() && !l.devise.eq_ignore_ascii_case(&s.currency) {
        v.push(format!("Facture en {}", l.devise));
    }
    if l.date.is_none() {
        v.push("Date de facture illisible".into());
    }
    v
}

/// La commande que cette facture solde : celle qu'elle cite, sinon la commande en cours du même
/// fournisseur au montant exact, s'il n'y en a qu'une.
pub fn commande_de<'a>(l: &Lue, commandes: &'a [Commande]) -> Option<&'a Commande> {
    if l.avoir() {
        return None;
    }
    let libre = |c: &&Commande| c.statut.engagee() && c.achat.is_none();
    let citee = serre(&l.commande);
    if let Some(c) = commandes
        .iter()
        .filter(libre)
        .find(|c| !c.numero.is_empty() && citee.contains(&serre(&c.numero)))
    {
        return Some(c);
    }
    let mut v = commandes
        .iter()
        .filter(libre)
        .filter(|c| c.ht == l.ht && meme_nom(&c.fournisseur_nom, &l.vendeur));
    v.next().filter(|_| v.next().is_none())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commandes;
    use crate::facturation::{InvoiceKind, Line, LineKind, Party, Payment, cii_xml, doc_id};

    fn reglages() -> Settings {
        Settings {
            legal_name: "Example Studio SAS".into(),
            // Neuf chiffres fictifs à la clé juste.
            siren: "900 990 003".into(),
            vat_number: "FR 31 900990003".into(),
            address: "8 rue de l'Exemple, 69002 Lyon".into(),
            escompte: "Pas d'escompte".into(),
            ..Default::default()
        }
    }

    fn facture() -> Invoice {
        Invoice {
            id: doc_id(),
            number: "F-2027-0001".into(),
            date: 20_830,
            due: 20_860,
            client: Party {
                legal_name: "Example Bank SA".into(),
                siren: "900990003".into(),
                address: "4 rue de l'Exemple, 75002 Paris".into(),
                ..Default::default()
            },
            lines: vec![Line {
                kind: LineKind::Text,
                description: "Tournage & montage".into(),
                qty: 1000,
                price: 100_000,
                vat: 2000,
                ..Default::default()
            }],
            operation: Operation::Services,
            steps: vec![Step {
                state: InvoiceState::Issued,
                at: 1,
                note: String::new(),
            }],
            ..Default::default()
        }
    }

    fn ev(statut: Statut, quand: i64) -> Evenement {
        Evenement {
            statut,
            quand,
            ..Default::default()
        }
    }

    #[test]
    fn jamais_deux_envois() {
        let inv = facture();
        let mut e = Envoi::nouveau(&inv, "Essai", 1000);
        assert_eq!(e.action(1000), Some(Action::Deposer));
        e.partir("abc".into(), 1000);
        // Demande en route : ni ce poste ni un autre ne la refait.
        assert_eq!(e.action(1001), None);
        // Un poste fermé pendant la demande : on cherche avant de renvoyer.
        assert_eq!(e.action(1000 + DELAI_REPONSE), Some(Action::Chercher));
        e.repondre(Reponse::Coupure("réseau".into()), 1010);
        assert_eq!(e.action(1011), None);
        assert_eq!(e.action(1070), Some(Action::Chercher));
        assert_eq!(e.libelle(), "Nouvel essai prévu");
        // Retrouvée : confiée, sans second dépôt.
        let mut trouvee = e.clone();
        trouvee.repondre(Reponse::Prise("flux-1".into()), 1071);
        assert_eq!(trouvee.etape, Etape::Confie);
        assert_eq!(trouvee.action(99_999), None);
        trouvee.repondre(Reponse::Refus("tard".into()), 1072);
        assert_eq!(
            trouvee.etape,
            Etape::Confie,
            "une réponse tardive ne défait rien"
        );
        // Inconnue : elle n'était pas arrivée, on renvoie.
        e.repondre(Reponse::Inconnue, 1071);
        assert_eq!(e.action(1071), Some(Action::Deposer));
        e.partir("abc".into(), 1071);
        e.repondre(Reponse::Refus("illisible".into()), 1072);
        assert!(e.a_traiter() && e.action(99_999).is_none());
        e.relancer(1100);
        assert_eq!(e.action(1100), Some(Action::Deposer));
        // Suivi noté à la main : jamais d'envoi.
        assert_eq!(Envoi::nouveau(&inv, "", 0).action(9), None);
    }

    #[test]
    fn les_statuts_font_avancer_la_facture() {
        let mut inv = facture();
        let mut e = Envoi::nouveau(&inv, "Essai", 0);
        e.etape = Etape::Confie;
        for (s, attendu) in [
            (Statut::DEPOSEE, InvoiceState::Sent),
            (Statut::RECUE, InvoiceState::Sent),
            (Statut::EN_LITIGE, InvoiceState::Disputed),
            (Statut::APPROUVEE, InvoiceState::Approved),
        ] {
            let x = ev(s, i64::from(s.0));
            assert!(e.noter(x.clone()));
            assert!(!e.noter(x.clone()), "relu : compté une fois");
            reporter(&mut inv, &x);
            assert_eq!(inv.state(), attendu);
        }
        assert_eq!(encaissement_a_declarer(&e, &inv), None);
        inv.payments.push(Payment {
            day: 1,
            cents: 120_000,
            note: String::new(),
        });
        inv.steps.push(Step {
            state: InvoiceState::Cashed,
            ..Default::default()
        });
        assert_eq!(encaissement_a_declarer(&e, &inv), Some(120_000));
        assert!(
            !reporter(&mut inv, &ev(Statut::REFUSEE, 900)),
            "payée : reste payée"
        );
        inv.vat_on_debits = true;
        assert_eq!(encaissement_a_declarer(&e, &inv), None);
        assert_eq!(Statut(214).libelle(), "Statut 214");
    }

    #[test]
    fn controle_avant_le_depart() {
        let (inv, s) = (facture(), reglages());
        assert!(siren_valable("900 990 003") && !siren_valable("900990001"));
        assert_eq!(controler(&inv, &s, None, false), vec![]);
        let bloque =
            |i: &Invoice, s: &Settings| controler(i, s, None, false).iter().any(|p| p.bloquant);
        let mut x = inv.clone();
        x.client.siren.clear();
        assert!(bloque(&x, &s));
        x.client.legal_name.clear();
        assert_eq!(circuit(&x), Circuit::Declaration);
        x.client.vat_number = "DE123456789".into();
        x.client.legal_name = "Beispiel GmbH".into();
        assert_eq!(circuit(&x), Circuit::Declaration);
        let mut x = inv.clone();
        x.client.siren = "900990001".into();
        assert!(bloque(&x, &s));
        assert!(controler(&x, &s, None, true).iter().all(|p| !p.bloquant));
        let mut x = inv.clone();
        x.lines[0].vat = 1960;
        assert!(bloque(&x, &s));
        x.lines[0].vat = 0;
        assert!(bloque(&x, &s));
        let mut x = inv.clone();
        x.kind = InvoiceKind::Credit(doc_id());
        assert!(bloque(&x, &s));
        assert!(
            !controler(&x, &s, Some(&inv), false)
                .iter()
                .any(|p| p.bloquant)
        );
        let mut x = inv;
        x.steps.clear();
        assert!(bloque(&x, &s));
    }

    #[test]
    fn une_facture_ubl_se_lit() {
        let ubl = r#"<?xml version="1.0"?>
<Invoice xmlns="urn:oasis:names:specification:ubl:schema:xsd:Invoice-2" xmlns:cbc="urn:b" xmlns:cac="urn:a">
<cbc:CustomizationID>urn:cen.eu:en16931:2017</cbc:CustomizationID><cbc:ID>FX-88</cbc:ID>
<cbc:IssueDate>2027-01-12</cbc:IssueDate><cbc:DueDate>2027-02-11</cbc:DueDate>
<cbc:InvoiceTypeCode>380</cbc:InvoiceTypeCode><cbc:DocumentCurrencyCode>EUR</cbc:DocumentCurrencyCode>
<cac:OrderReference><cbc:ID>BC-2027-0002</cbc:ID></cac:OrderReference>
<cac:AccountingSupplierParty><cac:Party><cac:PartyName><cbc:Name>Exemple</cbc:Name></cac:PartyName>
<cac:PartyTaxScheme><cbc:CompanyID>FR00900990042</cbc:CompanyID></cac:PartyTaxScheme>
<cac:PartyLegalEntity><cbc:RegistrationName>Exemple &amp; Fils</cbc:RegistrationName><cbc:CompanyID schemeID="0002">900 990 042</cbc:CompanyID></cac:PartyLegalEntity></cac:Party></cac:AccountingSupplierParty>
<cac:TaxTotal><cbc:TaxAmount currencyID="EUR">24.69</cbc:TaxAmount></cac:TaxTotal>
<cac:LegalMonetaryTotal><cbc:TaxExclusiveAmount currencyID="EUR">123.45</cbc:TaxExclusiveAmount><cbc:TaxInclusiveAmount currencyID="EUR">148.14</cbc:TaxInclusiveAmount></cac:LegalMonetaryTotal>
<cac:InvoiceLine><cbc:ID>1</cbc:ID><cbc:LineExtensionAmount currencyID="EUR">123.45</cbc:LineExtensionAmount><cac:Item><cbc:Name>Location</cbc:Name></cac:Item></cac:InvoiceLine>
</Invoice>"#;
        let l = lire_facture(ubl).unwrap();
        assert_eq!((l.numero.as_str(), l.type_code.as_str()), ("FX-88", "380"));
        assert_eq!((l.ht, l.tva, l.ttc), (12_345, 2_469, 14_814));
        assert_eq!(l.echeance.unwrap() - l.date.unwrap(), 30);
        assert_eq!(
            (l.vendeur.as_str(), l.vendeur_siren.as_str()),
            ("Exemple & Fils", "900990042")
        );
        assert_eq!(l.commande, "BC-2027-0002");
        assert_eq!(l.lignes, vec![("Location".to_string(), 12_345)]);
        // Un avoir : autre racine, autres noms.
        let avoir = ubl
            .replace("Invoice-2", "CreditNote-2")
            .replace("InvoiceLine", "CreditNoteLine")
            .replace("<cbc:InvoiceTypeCode>380</cbc:InvoiceTypeCode>", "");
        let a = lire_facture(&avoir).unwrap();
        assert!(a.avoir() && a.lignes.len() == 1);
        assert!(lire_facture("<Invoice/>").is_err());
    }

    #[test]
    fn une_facture_recue_se_lit_et_se_rattache() {
        let (mut inv, s) = (facture(), reglages());
        inv.client.purchase_order = "BC-2027-0002".into();
        let xml = cii_xml(&inv, &s, None, "");
        let l = lire_cii(&xml).unwrap();
        assert_eq!((l.ht, l.tva, l.ttc), (100_000, 20_000, 120_000));
        assert_eq!((l.date, l.echeance), (Some(20_830), Some(20_860)));
        assert_eq!(l.vendeur_siren, "900990003");
        assert_eq!(l.lignes, vec![("Tournage & montage".to_string(), 100_000)]);
        // D'autres préfixes, la même facture.
        let autre = xml
            .replace("ram:", "a:")
            .replace("rsm:", "")
            .replace("udt:", "u:");
        assert_eq!(lire_cii(&autre).unwrap(), l);
        let r = Recue {
            id: "r1".into(),
            lue: l.clone(),
            ..Default::default()
        };
        assert_eq!(alertes(&r, &s), Vec::<String>::new());
        let bc = |n: &str, ht: i64| Commande {
            id: n.into(),
            numero: n.into(),
            fournisseur_nom: "Example Studio SAS".into(),
            ht,
            statut: commandes::Statut::Confirmee,
            ..Default::default()
        };
        let v = vec![bc("BC-2027-0001", 100_000), bc("BC-2027-0002", 90_000)];
        assert_eq!(commande_de(&l, &v).unwrap().numero, "BC-2027-0002");
        let sans = Lue {
            commande: String::new(),
            ..l.clone()
        };
        assert_eq!(commande_de(&sans, &v).unwrap().numero, "BC-2027-0001");
        let v = vec![bc("BC-2027-0001", 100_000), bc("BC-2027-0003", 100_000)];
        assert!(
            commande_de(&sans, &v).is_none(),
            "deux possibles : à choisir"
        );
        // Doublons.
        let r2 = Recue {
            id: "r2".into(),
            ..r.clone()
        };
        assert!(doublon(&r2, [&r], []).is_some());
        let achat = r.en_achat(doc_id(), 5);
        assert!(doublon(&r2, [], [&achat]).is_some());
        assert!(doublon(&r, [&r], []).is_none());
        // Un avoir diminue les achats.
        let avoir = Recue {
            lue: Lue {
                type_code: "381".into(),
                ..l
            },
            ..r
        };
        assert_eq!(avoir.en_achat(doc_id(), 5).excl, -100_000);
    }

    #[test]
    fn fichiers_etranges() {
        for x in [
            "",
            "<",
            "</",
            "<a:",
            "<ID",
            "<ExchangedDocument><ID>é</ID>",
            "<ID/><ID>",
        ] {
            assert!(lire_cii(x).is_err(), "{x}");
        }
        assert_eq!(centimes("-0.50"), Some(-50));
        assert_eq!(centimes("12,345"), Some(1235));
        assert_eq!(centimes("12.3é"), None);
        assert_eq!(centimes("99999999999999999999"), None);
        assert_eq!(jour("<DateTimeString>é027é1é8</DateTimeString>"), None);
    }
}
