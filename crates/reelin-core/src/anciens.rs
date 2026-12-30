//! Les anciens dossiers : l'historique repris de l'export du logiciel d'avant (un fichier texte à
//! tabulations, une ligne par ligne de pièce). Il se lit et se compte, il ne se modifie pas : ses
//! montants sont ceux du fichier, jamais recalculés.
//!
//! L'export est toujours complet : le relire ne change que ce qui a changé. Rangé compressé, par
//! tranches de cinquante dossiers (sorte `r.past`) : chaque changement reçu du serveur fait
//! relire toutes les fiches, et des dizaines de milliers de lignes s'y sentiraient.

use crate::ids::SpaceId;
use crate::jours::days_from_ymd;
use crate::pilotage::Exercice;
use crate::texte::fold;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

fn defaut<T: Default + PartialEq>(v: &T) -> bool {
    *v == T::default()
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ancien {
    pub numero: u32,
    pub client: String,
    pub titre: String,
    #[serde(skip_serializing_if = "defaut")]
    pub archive: bool,
    #[serde(skip_serializing_if = "defaut")]
    pub verrouille: bool,
    #[serde(skip_serializing_if = "defaut")]
    pub classeur: String,
    pub pieces: Vec<Piece>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(default)]
pub struct Piece {
    pub date: i64,
    pub genre: String,
    #[serde(skip_serializing_if = "defaut")]
    pub numero: String,
    /// Société, puis personne.
    #[serde(skip_serializing_if = "defaut")]
    pub emetteur: [String; 2],
    #[serde(skip_serializing_if = "defaut")]
    pub destinataire: [String; 2],
    #[serde(skip_serializing_if = "defaut")]
    pub destinataire2: [String; 2],
    pub lignes: Vec<Ligne>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(default)]
pub struct Ligne {
    pub activite: String,
    pub groupe: String,
    #[serde(skip_serializing_if = "defaut")]
    pub sorte: Sorte,
    /// En centimes, hors taxes.
    #[serde(skip_serializing_if = "defaut")]
    pub vente: i64,
    #[serde(skip_serializing_if = "defaut")]
    pub cout: i64,
    #[serde(skip_serializing_if = "defaut")]
    pub cout_reel: i64,
    #[serde(skip_serializing_if = "defaut")]
    pub regle: i64,
    #[serde(skip_serializing_if = "defaut")]
    pub duree: i64,
    #[serde(skip_serializing_if = "defaut")]
    pub duree_reelle: i64,
    /// En dix-millièmes.
    #[serde(skip_serializing_if = "defaut")]
    pub quantite: i64,
    #[serde(skip_serializing_if = "defaut")]
    pub livraison_prevue: Option<i64>,
    #[serde(skip_serializing_if = "defaut")]
    pub livraison: Option<i64>,
    /// « Budget », « Réalisé ».
    #[serde(skip_serializing_if = "defaut")]
    pub statut: String,
    /// « Facturé », « non réglées », sans sa date.
    #[serde(skip_serializing_if = "defaut")]
    pub etat: String,
    #[serde(skip_serializing_if = "defaut")]
    pub etat_date: Option<i64>,
    /// Le devis auquel la ligne est rattachée.
    #[serde(skip_serializing_if = "defaut")]
    pub pointage: String,
    #[serde(skip_serializing_if = "defaut")]
    pub fraction: String,
    #[serde(skip_serializing_if = "defaut")]
    pub texte: String,
    /// L'export a coupé le descriptif.
    #[serde(skip_serializing_if = "defaut")]
    pub coupe: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sorte {
    #[default]
    Vente,
    Achat,
    Interne,
}

/// Ce qu'une pièce représente. Un devis et sa facture portent la même vente, une commande et la
/// facture du fournisseur le même coût : seules les factures comptent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Facture,
    Devis,
    Achat,
    Commande,
    Interne,
    AjustementVente,
    AjustementAchat,
    Autre,
}

const GENRES: [(&str, Role, &str); 10] = [
    ("FcV", Role::Facture, "Facture client"),
    ("Dev", Role::Devis, "Devis"),
    ("FcA", Role::Achat, "Facture fournisseur"),
    ("Frs", Role::Achat, "Frais"),
    ("Cmd", Role::Commande, "Commande"),
    ("Cmi", Role::Interne, "Temps interne"),
    ("AJV", Role::AjustementVente, "Ajustement de vente"),
    ("AJA", Role::AjustementAchat, "Ajustement d'achat"),
    ("DmR", Role::Autre, "DmR"),
    ("FdT", Role::Autre, "FdT"),
];

impl Piece {
    pub fn role(&self) -> Role {
        GENRES
            .iter()
            .find(|g| g.0 == self.genre)
            .map_or(Role::Autre, |g| g.1)
    }
    pub fn nom(&self) -> &str {
        GENRES
            .iter()
            .find(|g| g.0 == self.genre)
            .map_or(self.genre.as_str(), |g| g.2)
    }
    pub fn vente(&self) -> i64 {
        self.lignes.iter().map(|l| l.vente).sum()
    }
    pub fn cout(&self) -> i64 {
        self.lignes.iter().map(Ligne::cout_retenu).sum()
    }
    /// Ce que la pièce ajoute aux totaux.
    pub fn sommes(&self) -> Sommes {
        let mut s = Sommes::default();
        for l in &self.lignes {
            let c = l.cout_retenu();
            match (self.role(), l.sorte) {
                (Role::Facture, _) => s.ventes += l.vente,
                (Role::AjustementVente, _) => s.ajust_ventes += l.vente,
                (Role::AjustementAchat, _) => s.ajust_achats += c,
                (Role::Achat | Role::Interne, Sorte::Interne) => s.internes += c,
                (Role::Achat | Role::Interne, _) => s.achats += c,
                (Role::Devis | Role::Commande | Role::Autre, _) => {}
            }
        }
        s
    }
}

impl Ligne {
    /// Le coût réel quand il est noté, sinon le coût.
    pub fn cout_retenu(&self) -> i64 {
        if self.cout_reel != 0 {
            self.cout_reel
        } else {
            self.cout
        }
    }
}

/// Les ajustements restent à part : l'ancien logiciel ne dit pas ce qu'ils corrigent.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sommes {
    pub ventes: i64,
    pub achats: i64,
    pub internes: i64,
    pub ajust_ventes: i64,
    pub ajust_achats: i64,
}

impl std::ops::AddAssign for Sommes {
    fn add_assign(&mut self, o: Sommes) {
        self.ventes += o.ventes;
        self.achats += o.achats;
        self.internes += o.internes;
        self.ajust_ventes += o.ajust_ventes;
        self.ajust_achats += o.ajust_achats;
    }
}

impl Ancien {
    pub fn sommes(&self) -> Sommes {
        let mut s = Sommes::default();
        self.pieces.iter().for_each(|p| s += p.sommes());
        s
    }
    /// L'exercice de sa dernière pièce.
    pub fn derniere(&self) -> Option<i64> {
        self.pieces.iter().map(|p| p.date).max()
    }
}

// ---- Lecture ----

const TITRES: [&str; 35] = [
    "Dossier",
    "Client",
    "Titre dossier",
    "Genre",
    "Pièce",
    "Date de pièce",
    "Statut",
    "Activité",
    "Groupe d'activité",
    "Vente",
    "Coût",
    "Coût R",
    "Durée",
    "Durée R",
    "Quantité",
    "Réglé",
    "Date engag.de livraison",
    "Date de livraison",
    "Type de ligne",
    "Société Emetteur",
    "Intervenant Emetteur",
    "Société Destinataire",
    "Intervenant Destinataire",
    "Pointage",
    "statut de la ligne",
    "Société Destinataire 2",
    "Intervenant Destinataire 2",
    "Pondération",
    "Date d'engagement prévue",
    "Fraction",
    "Descriptif",
    "Classeur",
    "Dossier archivé",
    "Dossier verrouillé",
    "Dossier facturable",
];

pub fn titres() -> String {
    TITRES.join("\t")
}

/// Pourquoi une ligne ne se lit pas. Jamais ce qu'elle contient.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Souci {
    Cases,
    Nombre,
    Date,
    Dossier,
    Type,
}

impl Souci {
    pub fn texte(self) -> &'static str {
        match self {
            Souci::Cases => "nombre de cases inattendu",
            Souci::Nombre => "nombre illisible",
            Souci::Date => "date illisible",
            Souci::Dossier => "numéro de dossier illisible",
            Souci::Type => "type de ligne inconnu",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Erreur {
    /// La ligne du fichier, titres compris.
    pub ligne: usize,
    pub colonne: Option<&'static str>,
    pub souci: Souci,
}

impl std::fmt::Display for Erreur {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "Ligne {}", self.ligne)?;
        if let Some(c) = self.colonne {
            write!(f, ", colonne « {c} »")?;
        }
        write!(f, " : {}", self.souci.texte())
    }
}

#[derive(Clone, Debug, Default)]
pub struct Lecture {
    pub dossiers: Vec<Ancien>,
    pub lignes: usize,
    pub erreurs: Vec<Erreur>,
    /// Les lignes dont la date de pièce tombe hors de toute époque plausible.
    pub dates_etranges: Vec<usize>,
    /// Dossiers dont le client ou le titre n'est pas le même sur toutes leurs lignes.
    pub divergents: Vec<u32>,
}

/// Le nom d'une colonne, sans accent, casse ni forme d'apostrophe.
fn cle(titre: &str) -> String {
    fold(titre.trim_start_matches('\u{feff}'))
}

/// « -1 234,56 » en centimes (`places` : 2). Une décimale de trop est refusée, sauf zéro.
fn decimal(texte: &str, places: usize) -> Option<i64> {
    let t: String = texte.chars().filter(|c| !c.is_whitespace()).collect();
    let (signe, t) = match t.strip_prefix('-') {
        Some(r) => (-1, r),
        None => (1, t.as_str()),
    };
    if t.is_empty() {
        return Some(0);
    }
    let (ent, dec) = t.split_once([',', '.']).unwrap_or((t, ""));
    let chiffres = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    if ent.is_empty() || !chiffres(ent) || !chiffres(dec) {
        return None;
    }
    let (garde, reste) = dec.split_at(dec.len().min(places));
    if reste.bytes().any(|b| b != b'0') {
        return None;
    }
    format!("{ent}{garde:0<places$}")
        .parse::<i64>()
        .ok()
        .map(|v| signe * v)
}

fn date(texte: &str) -> Option<i64> {
    let mut it = texte.trim().split('/');
    let j = it.next()?.parse().ok()?;
    let m = it.next()?.parse().ok()?;
    let a = it.next().filter(|a| a.len() == 4)?.parse().ok()?;
    it.next()
        .is_none()
        .then(|| days_from_ymd(a, m, j))
        .flatten()
}

/// Vide ou « (sans date) » : aucune.
fn date_ou_rien(texte: &str) -> Option<Option<i64>> {
    let t = texte.trim();
    if t.is_empty() || t.starts_with('(') {
        return Some(None);
    }
    date(t).map(Some)
}

/// « non réglées 31/03/2026 » : l'état, et sa date.
fn etat(texte: &str) -> (String, Option<i64>) {
    let t = texte.trim();
    if let Some((debut, fin)) = t.rsplit_once(' ')
        && let Some(d) = date(fin)
    {
        return (debut.trim().to_owned(), Some(d));
    }
    (t.trim_end_matches("(sans date)").trim().to_owned(), None)
}

/// Lit tout l'export. Refus : ce n'est pas ce fichier. Une ligne qui ne se lit pas est comptée
/// dans `erreurs` et n'entre pas.
pub fn lire(texte: &str, aujourdhui: i64) -> Result<Lecture, String> {
    let mut lignes = texte.lines().enumerate();
    let entete: Vec<String> = lignes
        .next()
        .map(|(_, l)| l.split('\t').map(cle).collect())
        .unwrap_or_default();
    let mut places = [0; 35];
    let mut manquent = vec![];
    for (i, t) in TITRES.iter().enumerate() {
        match entete.iter().position(|e| *e == cle(t)) {
            Some(p) => places[i] = p,
            None => manquent.push(*t),
        }
    }
    if manquent.len() > TITRES.len() / 2 {
        return Err("Ce fichier n'est pas l'export de l'ancien logiciel.".into());
    }
    if !manquent.is_empty() {
        return Err(format!("Il manque des colonnes : {}.", manquent.join(", ")));
    }
    let bornes = days_from_ymd(1990, 1, 1).unwrap_or(0)..=aujourdhui + 3 * 366;
    let mut r = Lecture::default();
    let mut par_numero: BTreeMap<u32, Ancien> = BTreeMap::new();
    let mut index: BTreeMap<(u32, Piece), usize> = BTreeMap::new();
    let mut divergents = BTreeSet::new();
    for (n, l) in lignes {
        if l.trim().is_empty() {
            continue;
        }
        r.lignes += 1;
        let cases: Vec<&str> = l.split('\t').collect();
        if cases.len() != entete.len() {
            r.erreurs.push(Erreur {
                ligne: n + 1,
                colonne: None,
                souci: Souci::Cases,
            });
            continue;
        }
        let c = |i: usize| cases[places[i]].trim();
        match ligne(&c) {
            Err((col, souci)) => r.erreurs.push(Erreur {
                ligne: n + 1,
                colonne: Some(TITRES[col]),
                souci,
            }),
            Ok((numero, piece, ligne)) => {
                if !bornes.contains(&piece.date) {
                    r.dates_etranges.push(n + 1);
                }
                let d = par_numero.entry(numero).or_insert_with(|| Ancien {
                    numero,
                    client: c(1).to_owned(),
                    titre: c(2).to_owned(),
                    archive: true,
                    ..Default::default()
                });
                if d.client != c(1) || d.titre != c(2) {
                    divergents.insert(numero);
                }
                d.archive &= !c(32).is_empty();
                d.verrouille |= !c(33).is_empty();
                if d.classeur.is_empty() {
                    d.classeur = c(31).to_owned();
                }
                let place = *index.entry((numero, piece)).or_insert_with_key(|(_, p)| {
                    d.pieces.push(p.clone());
                    d.pieces.len() - 1
                });
                d.pieces[place].lignes.push(ligne);
            }
        }
    }
    r.divergents = divergents.into_iter().collect();
    r.dossiers = par_numero.into_values().collect();
    for d in &mut r.dossiers {
        d.pieces.sort_by(|a, b| {
            (a.date, &a.genre, &a.numero, &a.emetteur).cmp(&(
                b.date,
                &b.genre,
                &b.numero,
                &b.emetteur,
            ))
        });
    }
    Ok(r)
}

type Lue = (u32, Piece, Ligne);

fn ligne<'a>(c: &impl Fn(usize) -> &'a str) -> Result<Lue, (usize, Souci)> {
    let nombre = |i, places| decimal(c(i), places).ok_or((i, Souci::Nombre));
    let quand = |i| date_ou_rien(c(i)).ok_or((i, Souci::Date));
    let deux = |i| [c(i).to_owned(), c(i + 1).to_owned()];
    let numero = c(0).parse().map_err(|_| (0, Souci::Dossier))?;
    let piece = Piece {
        date: date(c(5)).ok_or((5, Souci::Date))?,
        genre: c(3).to_owned(),
        numero: c(4).to_owned(),
        emetteur: deux(19),
        destinataire: deux(21),
        destinataire2: deux(25),
        lignes: vec![],
    };
    let sorte = match cle(c(18)).as_str() {
        "vente" => Sorte::Vente,
        "achat" => Sorte::Achat,
        "cout interne" => Sorte::Interne,
        _ => return Err((18, Souci::Type)),
    };
    let (etat, etat_date) = etat(c(24));
    // L'export finit tous les descriptifs par « ... » ; il les coupe à 80 caractères.
    let texte = c(30).trim_end_matches("...").trim_end();
    let l = Ligne {
        activite: c(7).to_owned(),
        groupe: c(8).to_owned(),
        sorte,
        vente: nombre(9, 2)?,
        cout: nombre(10, 2)?,
        cout_reel: nombre(11, 2)?,
        regle: nombre(15, 2)?,
        duree: nombre(12, 0)?,
        duree_reelle: nombre(13, 0)?,
        quantite: nombre(14, 4)?,
        livraison_prevue: quand(16)?,
        livraison: quand(17)?,
        statut: c(6).to_owned(),
        etat,
        etat_date,
        pointage: c(23).to_owned(),
        fraction: match c(29) {
            "0" | "1" => String::new(),
            f => f.to_owned(),
        },
        coupe: c(30).trim_end_matches("...").chars().count() >= 79,
        texte: texte.to_owned(),
    };
    Ok((numero, piece, l))
}

// ---- Contrôle ----

/// Les totaux d'un export, exercice par exercice.
pub fn par_exercice(v: &[Ancien], debut: u32) -> BTreeMap<i64, Sommes> {
    let mut r: BTreeMap<i64, Sommes> = BTreeMap::new();
    for p in v.iter().flat_map(|d| &d.pieces) {
        let s = p.sommes();
        if s != Sommes::default() {
            *r.entry(Exercice::de(p.date, debut).annee).or_default() += s;
        }
    }
    r
}

/// Les numéros de facture absents d'une série : son début (« 26 » pour 260001), et combien.
pub fn trous(v: &[Ancien]) -> Vec<(u32, usize)> {
    let mut series: BTreeMap<u32, BTreeSet<u32>> = BTreeMap::new();
    for p in v.iter().flat_map(|d| &d.pieces) {
        if p.role() == Role::Facture
            && p.numero.len() == 6
            && let Ok(n) = p.numero.parse::<u32>()
        {
            series.entry(n / 10_000).or_default().insert(n % 10_000);
        }
    }
    series
        .into_iter()
        .filter_map(|(s, n)| {
            let (a, z) = (*n.first()?, *n.last()?);
            let manque = (z - a + 1) as usize - n.len();
            (manque > 0).then_some((s, manque))
        })
        .collect()
}

/// Le compte rendu à transmettre : des comptes, des numéros de ligne, jamais un nom, un titre, un
/// texte ni un montant.
pub fn rapport(l: &Lecture, plan: &Plan) -> String {
    use std::fmt::Write;
    let mut o = String::new();
    let _ = writeln!(
        o,
        "{} lignes, {} dossiers dont {} ouverts",
        l.lignes,
        l.dossiers.len(),
        l.dossiers.iter().filter(|d| !d.archive).count()
    );
    let _ = writeln!(
        o,
        "Nouveaux {}, changés {}, inchangés {}, absents du fichier {}",
        plan.nouveaux.len(),
        plan.changes.len(),
        plan.inchanges,
        plan.disparus.len()
    );
    let mut genres: BTreeMap<(&str, Sorte), [usize; 6]> = BTreeMap::new();
    for d in &l.dossiers {
        for p in &d.pieces {
            for x in &p.lignes {
                let g = genres.entry((&p.genre, x.sorte)).or_default();
                g[0] += 1;
                g[1] += usize::from(x.vente != 0);
                g[2] += usize::from(x.cout != 0);
                g[3] += usize::from(x.cout_reel != 0);
                g[4] += usize::from(x.cout_reel != 0 && x.cout_reel == x.cout);
                g[5] += usize::from(x.coupe);
            }
        }
    }
    for ((g, s), n) in genres {
        // Un genre inconnu n'est pas recopié : ce pourrait être un texte.
        let g = if GENRES.iter().any(|x| x.0 == g) {
            g
        } else {
            "genre inconnu"
        };
        let _ = writeln!(
            o,
            "{g}, {s:?} : {} lignes ; vente {}, coût {}, coût R {} (égal au coût : {}) ; textes coupés {}",
            n[0], n[1], n[2], n[3], n[4], n[5]
        );
    }
    for (s, n) in trous(&l.dossiers) {
        let _ = writeln!(o, "Série de factures {s} : {n} numéros absents");
    }
    let _ = writeln!(
        o,
        "Dossiers à deux clients ou deux titres : {}",
        l.divergents.len()
    );
    let _ = writeln!(o, "Dates de pièce étranges : {:?}", l.dates_etranges);
    let _ = writeln!(o, "Lignes illisibles : {}", l.erreurs.len());
    for e in l.erreurs.iter().take(50) {
        let _ = writeln!(o, "  {e}");
    }
    o
}

// ---- Relecture ----

/// Ce qu'un export change à l'historique déjà là.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plan {
    pub nouveaux: Vec<u32>,
    pub changes: Vec<u32>,
    pub inchanges: usize,
    /// Dans l'historique, plus dans le fichier : gardés, et dits.
    pub disparus: Vec<u32>,
}

/// Les mêmes contenus, quel que soit l'ordre des lignes dans l'export.
fn pareils(a: &Ancien, b: &Ancien) -> bool {
    let trie = |d: &Ancien| {
        let mut d = d.clone();
        d.pieces.iter_mut().for_each(|p| p.lignes.sort());
        d.pieces.sort();
        d
    };
    a == b || trie(a) == trie(b)
}

/// Le plan, et l'historique une fois l'export repris.
pub fn comparer(avant: &[Ancien], lus: Vec<Ancien>) -> (Plan, Vec<Ancien>) {
    let mut reste: BTreeMap<u32, &Ancien> = avant.iter().map(|d| (d.numero, d)).collect();
    let mut plan = Plan::default();
    let mut v: Vec<Ancien> = vec![];
    for d in lus {
        match reste.remove(&d.numero) {
            None => plan.nouveaux.push(d.numero),
            Some(a) if pareils(a, &d) => {
                plan.inchanges += 1;
                v.push(a.clone());
                continue;
            }
            Some(_) => plan.changes.push(d.numero),
        }
        v.push(d);
    }
    plan.disparus = reste.keys().copied().collect();
    v.extend(reste.into_values().cloned());
    v.sort_by_key(|d| d.numero);
    (plan, v)
}

// ---- Rangement ----

pub const PAR_TRANCHE: u32 = 50;

/// Cinquante numéros de dossier, compressés.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Tranche {
    pub id: String,
    pub space: SpaceId,
    pub updated: i64,
    /// Numéro de dossier divisé par [`PAR_TRANCHE`].
    pub rang: u32,
    /// Les dossiers en JSON, deflate, base64.
    pub contenu: String,
}

const PLAFOND: usize = 64 * 1024 * 1024;

impl Tranche {
    /// `None` : écrite par une version plus récente, ou abîmée.
    pub fn ouvrir(&self) -> Option<Vec<Ancien>> {
        let z = data_encoding::BASE64.decode(self.contenu.as_bytes()).ok()?;
        let j = miniz_oxide::inflate::decompress_to_vec_with_limit(&z, PLAFOND).ok()?;
        serde_json::from_slice(&j).ok()
    }
}

/// Les tranches à écrire pour que l'historique soit `v` : celles qui changent seulement.
pub fn ranger(
    v: &[Ancien],
    deja: &[&Tranche],
    space: SpaceId,
    mut id: impl FnMut() -> String,
) -> Vec<Tranche> {
    let mut par: BTreeMap<u32, Vec<&Ancien>> = BTreeMap::new();
    for d in v {
        par.entry(d.numero / PAR_TRANCHE).or_default().push(d);
    }
    par.into_iter()
        .filter_map(|(rang, v)| {
            let j = serde_json::to_vec(&v).unwrap_or_default();
            let contenu =
                data_encoding::BASE64.encode(&miniz_oxide::deflate::compress_to_vec(&j, 6));
            let ancienne = deja.iter().find(|t| t.rang == rang);
            (ancienne.is_none_or(|t| t.contenu != contenu)).then(|| Tranche {
                id: ancienne.map_or_else(&mut id, |t| t.id.clone()),
                space,
                updated: 0,
                rang,
                contenu,
            })
        })
        .collect()
}

/// Ce que le Pilotage lit d'un ancien dossier : tiré une fois, relu à chaque dessin.
#[derive(Clone, Debug, PartialEq)]
pub struct Resume {
    pub numero: u32,
    pub client: String,
    pub clos: bool,
    pub sommes: Sommes,
    /// Jour et montant HT de chaque facture.
    pub factures: Vec<(i64, i64)>,
    /// Jour, groupe d'activités et montant HT facturé.
    pub activites: Vec<(i64, String, i64)>,
}

impl Resume {
    pub fn de(d: &Ancien) -> Resume {
        let mut factures = vec![];
        let mut par_groupe: BTreeMap<(i64, &str), i64> = BTreeMap::new();
        for p in d.pieces.iter().filter(|p| p.role() == Role::Facture) {
            factures.push((p.date, p.sommes().ventes));
            for l in &p.lignes {
                *par_groupe.entry((p.date, &l.groupe)).or_default() += l.vente;
            }
        }
        Resume {
            numero: d.numero,
            client: d.client.clone(),
            clos: d.archive,
            sommes: d.sommes(),
            factures,
            activites: par_groupe
                .into_iter()
                .map(|((j, g), v)| (j, g.to_owned(), v))
                .collect(),
        }
    }
    /// Facturé moins achats, avec ou sans les ajustements.
    pub fn marge_brute(&self, ajustements: bool) -> i64 {
        let s = &self.sommes;
        let a = if ajustements {
            s.ajust_ventes - s.ajust_achats
        } else {
            0
        };
        s.ventes - s.achats + a
    }
}

/// Le contrôle comptable d'un exercice : ses pièces qui comptent, mois par mois.
pub fn controle(v: &[Ancien], ex: Exercice) -> [Sommes; 12] {
    let mut r = [Sommes::default(); 12];
    for (_, p) in pieces_de(v, ex) {
        if let Some(m) = ex.mois_de(p.date) {
            r[m] += p.sommes();
        }
    }
    r
}

/// Les pièces d'un exercice qui comptent dans les totaux, avec leur dossier.
pub fn pieces_de(v: &[Ancien], ex: Exercice) -> impl Iterator<Item = (&Ancien, &Piece)> {
    v.iter()
        .flat_map(|d| d.pieces.iter().map(move |p| (d, p)))
        .filter(move |(_, p)| ex.mois_de(p.date).is_some() && p.sommes() != Sommes::default())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::anciens_exemple::exemple;
    use crate::jours::days;

    const JOUR: i64 = 20_817;

    fn lue(n: u32) -> Lecture {
        lire(&exemple(n), JOUR).unwrap()
    }

    #[test]
    fn les_nombres_et_les_dates_du_fichier() {
        assert_eq!(decimal("-1 234,50", 2), Some(-123_450));
        assert_eq!(decimal("12", 2), Some(1_200));
        assert_eq!(decimal("1,2500", 4), Some(12_500));
        assert_eq!(decimal("1,005", 2), None, "jamais arrondi en silence");
        assert_eq!(decimal("abc", 2), None);
        assert_eq!(date("31/02/2024"), None);
        assert_eq!(date_ou_rien("(sans date)"), Some(None));
        assert_eq!(
            etat("non réglées 31/03/2026"),
            ("non réglées".into(), Some(days(2026, 3, 31)))
        );
        assert_eq!(etat("Réglé (sans date)"), ("Réglé".into(), None));
    }

    /// Le total des ventes et des coûts est exactement celui du fichier, refait à la main.
    #[test]
    fn rien_ne_se_perd_a_la_lecture() {
        let t = exemple(120);
        let l = lire(&t, JOUR).unwrap();
        assert_eq!(l.erreurs, vec![]);
        assert_eq!(l.lignes, t.lines().count() - 1);
        assert_eq!(l.dossiers.len(), 120);
        let (mut v, mut achats) = (0, 0);
        for x in t.lines().skip(1) {
            let c: Vec<&str> = x.split('\t').collect();
            match c[3] {
                "FcV" => v += decimal(c[9], 2).unwrap(),
                "FcA" | "Frs" => achats += decimal(c[10], 2).unwrap(),
                _ => {}
            }
        }
        let mut s = Sommes::default();
        l.dossiers.iter().for_each(|d| s += d.sommes());
        assert_eq!((s.ventes, s.achats), (v, achats));
        assert!(v > 0 && s.internes > 0 && s.ajust_achats != 0);
        let mut par = Sommes::default();
        par_exercice(&l.dossiers, 11)
            .values()
            .for_each(|x| par += *x);
        assert_eq!(par, s);
    }

    #[test]
    fn une_ligne_abimee_est_dite_sans_son_contenu() {
        let mut t = exemple(3);
        let premiere = t.lines().nth(1).unwrap().to_owned();
        let mut c: Vec<&str> = premiere.split('\t').collect();
        c[9] = "Nom Secret";
        t.push_str(&format!("{}\ncourte\tligne\n", c.join("\t")));
        let l = lire(&t, JOUR).unwrap();
        assert_eq!(l.erreurs.len(), 2);
        assert_eq!(l.erreurs[0].colonne, Some("Vente"));
        let (plan, _) = comparer(&[], l.dossiers.clone());
        let r = rapport(&l, &plan);
        assert!(r.contains("nombre illisible") && r.contains("nombre de cases inattendu"));
        assert!(!r.contains("Secret") && !r.contains("Exemple"), "{r}");
        assert!(lire("Nom;Prénom\nA;B", JOUR).is_err());
        let sans = exemple(1).replacen("Vente\t", "Autre\t", 1);
        assert!(lire(&sans, JOUR).unwrap_err().contains("Vente"));
    }

    #[test]
    fn relire_ne_touche_que_ce_qui_change() {
        let un = lue(120).dossiers;
        let mut n = 0;
        let mut id = || {
            n += 1;
            format!("t{n}")
        };
        let space = SpaceId::default();
        let t = ranger(&un, &[], space, &mut id);
        let relu: Vec<Ancien> = t.iter().flat_map(|t| t.ouvrir().unwrap()).collect();
        assert_eq!(relu, un, "rien ne se perd au rangement");

        // Le même fichier dans un autre ordre : rien à écrire.
        let mut autre = un.clone();
        autre
            .iter_mut()
            .flat_map(|d| &mut d.pieces)
            .for_each(|p| p.lignes.reverse());
        let (plan, v) = comparer(&un, autre);
        assert_eq!((plan.inchanges, plan.changes.len()), (120, 0));
        let deja: Vec<&Tranche> = t.iter().collect();
        assert!(ranger(&v, &deja, space, &mut id).is_empty());

        // Un dossier changé, un nouveau, un disparu.
        let mut lus = un.clone();
        lus[3].titre = "Titre corrigé".into();
        let parti = lus.remove(10).numero;
        let nouveau = lus.last().unwrap().numero + 1;
        lus.push(Ancien {
            numero: nouveau,
            ..Default::default()
        });
        let (plan, v) = comparer(&un, lus);
        assert_eq!(plan.changes, vec![un[3].numero]);
        assert_eq!(plan.nouveaux, vec![nouveau]);
        assert_eq!(plan.disparus, vec![parti]);
        assert_eq!(v.len(), 121, "le disparu est gardé");
        let ecrites = ranger(&v, &deja, space, &mut id);
        assert!(ecrites.len() <= 2);
        assert!(ecrites.iter().any(|e| t.iter().any(|x| x.id == e.id)));
    }

    #[test]
    fn les_trous_d_une_serie_sont_dits() {
        let mut v = lue(120).dossiers;
        assert!(trous(&v).is_empty());
        let p = v
            .iter_mut()
            .flat_map(|d| &mut d.pieces)
            .filter(|p| p.role() == Role::Facture && !p.numero.ends_with("0001"))
            .nth(1)
            .unwrap();
        p.genre = "Dev".into();
        assert_eq!(trous(&v).iter().map(|x| x.1).sum::<usize>(), 1);
    }
}
