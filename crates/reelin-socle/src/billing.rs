//! Billing (lot 70, D-245): the records of the organization shown, who sees what, saving with
//! Ctrl+Z, and the figures an admin computes for the others. The model and the computations are
//! in `reelin_core::facturation`; the screens in `screens/billing.rs` and its neighbours.

use crate::app::{Session, SocleApp};
use crate::commandes::Commande;
use cleis_core::{ContactId, MemberId, PageId, SpaceId};
use cleis_store::SpaceInfo;
use gpui_kit::Context;
use reelin_core::anciens::Tranche;
use reelin_core::couts::CoutInterne;
use reelin_core::devises::Conditions;
use reelin_core::droits::Droit;
use reelin_core::electronique::{Envoi, Recue};
use reelin_core::facturation::*;
use reelin_core::journal::{Geste, Trace};
use reelin_core::modeles::ModeleDevis;
use reelin_core::numerotation::Emission;
use reelin_core::relance::Relance;
use reelin_core::temps::{self, TempsValide};
use serde::Serialize;
use serde::de::DeserializeOwned;

/// Every Billing record this vault opens, of every organization.
#[derive(Default)]
pub struct Billing {
    /// The Billing spaces this vault opens (taken out of `s.spaces`: never in the Vault).
    pub spaces: Vec<SpaceInfo>,
    pub markers: Vec<Marker>,
    pub settings: Vec<Settings>,
    pub rates: Vec<Rates>,
    pub quotes: Vec<Quote>,
    pub invoices: Vec<Invoice>,
    pub purchases: Vec<Purchase>,
    pub projects: Vec<ProjectBill>,
    pub shared: Vec<Shared>,
    /// Reelin : les commandes fournisseurs (D-38).
    pub orders: Vec<Commande>,
    /// Reelin : le catalogue des activités (dossiers, codes, coûts, historique ; D-43).
    pub catalogue: Vec<crate::catalogue::Catalogue>,
    /// Reelin : le coût moyen d'une journée interne, dans l'espace des administrateurs (L-12).
    pub couts: Vec<CoutInterne>,
    /// Reelin : le temps validé, par dossier et par personne (L-13).
    pub temps: Vec<TempsValide>,
    /// Reelin : les émissions de factures commencées (D-57, A6).
    pub emissions: Vec<Emission>,
    /// Reelin : les modèles de devis.
    pub modeles: Vec<ModeleDevis>,
    /// Reelin : pays, TVA, devise et langue de chaque client (D-64).
    pub conditions: Vec<Conditions>,
    /// Reelin : la transmission électronique des factures, et les factures reçues.
    pub envois: Vec<Envoi>,
    pub recues: Vec<Recue>,
    /// Reelin : les relances des factures impayées (F8).
    pub relances: Vec<Relance>,
    /// Reelin : le journal des modifications (S3).
    pub journal: Vec<Trace>,
    /// Reelin : les anciens dossiers, compressés, et leur lecture (`anciens.rs`).
    pub anciens: Vec<Tranche>,
    pub anciens_lus: std::cell::RefCell<crate::anciens::Lus>,
    /// Le tour en cours du suivi de la plateforme (`plateforme.rs`) ; un nouveau arrête l'ancien.
    pub suivi: u64,
    /// Les émissions en attente ont été reprises depuis l'ouverture.
    pub repris: bool,
    /// Ctrl+Z in the Billing tab: the records as they were before each change.
    pub undo: Vec<Step>,
    pub redo: Vec<Step>,
    /// Les chiffres des dossiers déjà calculés (`figures_of`).
    pub memo: std::cell::RefCell<(
        Option<std::time::Instant>,
        std::collections::HashMap<PageId, Figures>,
    )>,
    /// Factures (noms de fiches) refusées par le serveur parce qu'un collègue a écrit après nous.
    pub conflits: std::collections::BTreeSet<String>,
    /// Identifiants effacés de l'organisation : le serveur les refuse pour toujours.
    pub effaces: std::collections::BTreeSet<String>,
    /// Factures à numéroter dès que leur contenu est chez le serveur.
    pub a_numeroter: Vec<Emission>,
    /// Fiches présentes mais illisibles par cette version (sorte, nom) : dites, jamais écrasées.
    pub illisibles: std::collections::BTreeSet<(&'static str, String)>,
    /// Ce qu'une version plus récente a mis dans une fiche et que celle-ci ne connaît pas : remis
    /// à chaque écriture.
    pub surplus: std::collections::BTreeMap<(&'static str, String), Champs>,
    pub ui: crate::screens::billing::BillingUi,
}

/// A record as it was (`None`: it did not exist).
#[derive(Clone)]
pub struct Was {
    pub kind: &'static str,
    pub id: String,
    pub space: SpaceId,
    pub before: Option<String>,
    /// Telle que ce pas l'a laissée : si elle a changé depuis (un collègue), Ctrl+Z ne la touche
    /// pas.
    pub apres: Option<String>,
}

pub type Champs = serde_json::Map<String, serde_json::Value>;

#[derive(Clone, Default)]
pub struct Step {
    pub records: Vec<Was>,
    /// What it was, said in the message ("Quote D-2027-041").
    pub what: String,
}

/// A Billing record kind.
pub trait Rec: Serialize + DeserializeOwned + Clone + PartialEq {
    const KIND: &'static str;
    fn key(&self) -> String;
    fn space(&self) -> SpaceId;
    fn touch(&mut self, at: i64);
    /// Son nom dans le coffre, et la date qui départage deux postes.
    fn range(key: &str, space: SpaceId, at: i64) -> (String, i64) {
        (format!("{key}-{space}"), at)
    }
    fn list(b: &Billing) -> &Vec<Self>;
    fn list_mut(b: &mut Billing) -> &mut Vec<Self>;
}

macro_rules! rec {
    ($t:ty, $kind:literal, $field:ident, |$r:ident| $key:expr) => {
        impl Rec for $t {
            const KIND: &'static str = $kind;
            fn key(&self) -> String {
                let $r = self;
                $key
            }
            fn space(&self) -> SpaceId {
                self.space.c()
            }
            fn touch(&mut self, at: i64) {
                self.updated = at;
            }
            fn list(b: &Billing) -> &Vec<Self> {
                &b.$field
            }
            fn list_mut(b: &mut Billing) -> &mut Vec<Self> {
                &mut b.$field
            }
        }
    };
}

rec!(Settings, "bset", settings, |_r| "main".into());
rec!(Rates, "brates", rates, |_r| "main".into());
rec!(Shared, "bshared", shared, |_r| "main".into());
rec!(Marker, "bspace", markers, |_r| "main".into());
rec!(Quote, "bquote", quotes, |r| r.id.to_string());
rec!(Invoice, "binvoice", invoices, |r| r.id.to_string());
rec!(Purchase, "bpurchase", purchases, |r| r.id.to_string());
rec!(ProjectBill, "bproj", projects, |r| r.page.to_string());
rec!(crate::catalogue::Catalogue, "r.catalog", catalogue, |_r| {
    "main".into()
});
rec!(CoutInterne, "r.costs", couts, |_r| "main".into());
rec!(TempsValide, "r.time", temps, |r| r.cle());
rec!(ModeleDevis, "r.template", modeles, |r| r.id.clone());
rec!(Conditions, "r.terms", conditions, |r| r.id.clone());
rec!(Envoi, "r.transmission", envois, |r| r.id.clone());
rec!(Recue, "r.received", recues, |r| r.id.clone());
rec!(Relance, "r.reminder", relances, |r| r.id.clone());
rec!(Tranche, "r.past", anciens, |r| r.id.clone());

/// Une trace garde la date de ce qu'elle raconte, même reprise d'une sauvegarde.
impl Rec for Trace {
    const KIND: &'static str = "r.journal";
    fn key(&self) -> String {
        self.id.clone()
    }
    fn space(&self) -> SpaceId {
        self.space.c()
    }
    fn touch(&mut self, _: i64) {}
    fn list(b: &Billing) -> &Vec<Self> {
        &b.journal
    }
    fn list_mut(b: &mut Billing) -> &mut Vec<Self> {
        &mut b.journal
    }
}

/// Une commande est rangée sous son seul identifiant, datée en millisecondes, depuis D-38.
impl Rec for Commande {
    const KIND: &'static str = reelin_core::commandes::SORTE;
    fn key(&self) -> String {
        self.id.clone()
    }
    fn space(&self) -> SpaceId {
        self.space.c()
    }
    fn touch(&mut self, at: i64) {
        self.modifie = at * 1000;
    }
    fn range(key: &str, _: SpaceId, at: i64) -> (String, i64) {
        (key.to_owned(), at * 1000)
    }
    fn list(b: &Billing) -> &Vec<Self> {
        &b.orders
    }
    fn list_mut(b: &mut Billing) -> &mut Vec<Self> {
        &mut b.orders
    }
}

impl Rec for Emission {
    const KIND: &'static str = "r.emission";
    fn key(&self) -> String {
        self.id.clone()
    }
    fn space(&self) -> SpaceId {
        self.space.c()
    }
    fn touch(&mut self, at: i64) {
        self.modifie = at;
    }
    fn list(b: &Billing) -> &Vec<Self> {
        &b.emissions
    }
    fn list_mut(b: &mut Billing) -> &mut Vec<Self> {
        &mut b.emissions
    }
}

/// Enregistre une émission sans pas d'annulation (elle ne s'annule pas).
pub fn ecrire_emission(s: &mut Session, e: Emission) -> Result<(), String> {
    write(s, e)
}

/// L'émission commencée d'une facture (D-57, A6).
pub fn emission(s: &Session, facture: DocId) -> Option<&Emission> {
    in_space::<Emission>(s, space(s)).find(|e| e.facture == facture)
}

/// La transmission d'une facture (son identifiant est celui de la facture).
fn envoi_de<'a>(s: &'a Session, id: &str) -> Option<&'a Envoi> {
    in_space::<Envoi>(s, space(s)).find(|e| e.id == id)
}
pub fn envoi(s: &Session, facture: DocId) -> Option<&Envoi> {
    envoi_de(s, &facture.to_string())
}
pub fn envois(s: &Session) -> Vec<&Envoi> {
    in_space(s, space(s)).collect()
}
pub fn recues(s: &Session) -> Vec<&Recue> {
    in_space(s, space(s)).collect()
}
pub fn recue(s: &Session, id: DocId) -> Option<&Recue> {
    let id = id.to_string();
    in_space::<Recue>(s, space(s)).find(|r| r.id == id)
}
/// Le journal, du plus récent au plus ancien ; `dossier` : seulement le sien.
pub fn journal(s: &Session, dossier: Option<PageId>) -> Vec<&Trace> {
    let d = dossier.map(|p| p.to_string());
    let mut v: Vec<&Trace> = Trace::list(&s.billing)
        .iter()
        .filter(|t| d.is_none() || t.dossier == d)
        .filter(|t| t.geste != Geste::Modifie || !t.champs.is_empty())
        .collect();
    v.sort_by_key(|t| std::cmp::Reverse(t.updated));
    v
}

/// Note au journal ce qu'une écriture a changé. Un journal qui ne s'écrit pas n'empêche pas de
/// travailler : la fiche, elle, est déjà enregistrée.
pub fn tracer(
    s: &mut Session,
    sorte: &str,
    fiche: &str,
    espace: SpaceId,
    avant: Option<&serde_json::Value>,
    apres: Option<&serde_json::Value>,
) {
    let t = reelin_core::journal::tracer(
        sorte,
        fiche,
        avant,
        apres,
        me(s).r(),
        cleis_core::now(),
        |id| s.billing.journal.iter().find(|t| t.id == id).cloned(),
    );
    if let Some(mut t) = t {
        t.space = espace.r();
        if let Err(e) = write(s, t) {
            eprintln!("Journal non écrit : {e}");
        }
    }
}

pub fn relances(s: &Session) -> impl Iterator<Item = &Relance> {
    in_space(s, space(s))
}
pub fn modeles(s: &Session) -> Vec<&ModeleDevis> {
    let mut v: Vec<_> = in_space::<ModeleDevis>(s, space(s)).collect();
    v.sort_by_cached_key(|m| (cleis_core::text::fold(&m.nom), m.cree));
    v
}
pub fn toutes_commandes(s: &Session) -> Vec<&Commande> {
    in_space(s, space(s)).collect()
}
pub fn commandes(s: &Session) -> Vec<&Commande> {
    let mut v = toutes_commandes(s);
    v.retain(|c| permis_ici(s, c.projet));
    v
}

/// Lit une sorte fiche par fiche : une fiche illisible n'en cache aucune autre.
fn load<R: Rec>(s: &mut Session) {
    let brutes: Vec<serde_json::Value> = match s.vault.bills(R::KIND) {
        Ok(v) => v,
        // La sorte entière est illisible : ce qui était à l'écran reste.
        Err(e) => {
            eprintln!("Lecture impossible : {} : {e}", R::KIND);
            s.billing.illisibles.insert((R::KIND, String::new()));
            return;
        }
    };
    s.billing.illisibles.retain(|(k, _)| *k != R::KIND);
    s.billing.surplus.retain(|(k, _), _| *k != R::KIND);
    let mut lues = Vec::with_capacity(brutes.len());
    for v in brutes {
        match lire::<R>(v) {
            Ok((r, plus)) => {
                if !plus.is_empty() {
                    s.billing.surplus.insert((R::KIND, nom(&r)), plus);
                }
                lues.push(r);
            }
            Err(n) => {
                s.billing.illisibles.insert((R::KIND, n));
            }
        }
    }
    *R::list_mut(&mut s.billing) = lues;
}

/// Une fiche et ses champs inconnus, ou le nom de celle qui ne se lit pas.
fn lire<R: Rec>(v: serde_json::Value) -> Result<(R, Champs), String> {
    let r: R = match serde_json::from_value(v.clone()) {
        Ok(r) => r,
        Err(_) => {
            let texte = |c: &str| v.get(c).and_then(|x| x.as_str()).map(str::to_owned);
            let cle = texte("id")
                .or_else(|| texte("page"))
                .unwrap_or_else(|| "main".into());
            return Err(format!("{cle}-{}", texte("space").unwrap_or_default()));
        }
    };
    let mut plus = match v {
        serde_json::Value::Object(m) => m,
        _ => Champs::new(),
    };
    if let Ok(serde_json::Value::Object(connus)) = serde_json::to_value(&r) {
        plus.retain(|k, _| !connus.contains_key(k));
    }
    // Un champ connu laissé vide n'est pas réécrit : il n'est pas « inconnu ».
    plus.retain(|_, x| !vide(x));
    Ok((r, plus))
}

/// Écrit une fiche venue d'une archive dans `space`. Rend `None` pour une sorte qui n'est pas de
/// la facturation.
pub fn reprendre(
    s: &mut Session,
    sorte: &str,
    mut v: serde_json::Value,
    space: SpaceId,
) -> Option<Result<(), String>> {
    fn une<R: Rec>(s: &mut Session, v: serde_json::Value) -> Result<(), String> {
        let (r, plus) = lire::<R>(v).map_err(|_| "fiche d'une version plus récente".to_owned())?;
        if !plus.is_empty() {
            s.billing.surplus.insert((R::KIND, nom(&r)), plus);
        }
        write(s, r)
    }
    v["space"] = serde_json::to_value(space).ok()?;
    macro_rules! sortes {
        ($($t:ty),*) => {
            match sorte {
                $(<$t as Rec>::KIND => une::<$t>(s, v),)*
                _ => return None,
            }
        };
    }
    Some(sortes!(
        Settings,
        Rates,
        Quote,
        Invoice,
        Purchase,
        ProjectBill,
        crate::catalogue::Catalogue,
        CoutInterne,
        TempsValide,
        ModeleDevis,
        Conditions,
        Envoi,
        Recue,
        Relance,
        Commande,
        Emission,
        Trace,
        Tranche
    ))
}

fn vide(x: &serde_json::Value) -> bool {
    use serde_json::Value as V;
    match x {
        V::Null | V::Bool(false) => true,
        V::String(s) => s.is_empty(),
        V::Array(a) => a.is_empty(),
        V::Object(o) => o.is_empty(),
        V::Number(n) => n.as_f64() == Some(0.),
        V::Bool(true) => false,
    }
}

/// Retient ce qui a été effacé de l'organisation (les noms commencent par l'identifiant).
pub fn noter_effaces(b: &mut Billing, noms: &[(String, String)]) {
    let ids = noms.iter().filter_map(|(_, n)| n.get(..36));
    b.effaces.extend(ids.map(str::to_owned));
}

fn nom<R: Rec>(r: &R) -> String {
    format!("{}-{}", r.key(), r.space())
}

/// Takes the Billing spaces out of the vault's spaces (they are never listed in the Vault).
pub fn take_spaces(s: &mut Session) {
    let (bill, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut s.spaces)
        .into_iter()
        .partition(|sp| sp.billing);
    s.spaces = rest;
    s.billing.spaces = bill;
}

/// Reads every Billing record this vault opens.
pub fn reload(s: &mut Session) {
    *s.billing.memo.get_mut() = Default::default();
    load::<Settings>(s);
    load::<Rates>(s);
    load::<Shared>(s);
    load::<Marker>(s);
    load::<Quote>(s);
    load::<Invoice>(s);
    load::<Purchase>(s);
    load::<ProjectBill>(s);
    load::<crate::catalogue::Catalogue>(s);
    load::<CoutInterne>(s);
    load::<TempsValide>(s);
    load::<Emission>(s);
    load::<Commande>(s);
    load::<ModeleDevis>(s);
    load::<Conditions>(s);
    load::<Envoi>(s);
    load::<Recue>(s);
    load::<Relance>(s);
    load::<Trace>(s);
    load::<Tranche>(s);
}

/// Avant de recevoir les fiches des collègues : nos factures émises que cette réception remplace,
/// et si nos derniers changements dessus étaient encore à envoyer.
pub fn avant_reception(s: &mut Session, recu: &cleis_core::org::Changes) -> Vec<(Invoice, bool)> {
    let Some(org) = org_key(s) else {
        return vec![];
    };
    let mut attendues = None;
    let mut v = vec![];
    for r in recu.rows.iter().filter(|r| r.kind == Invoice::KIND) {
        let Some(i) = s.billing.invoices.iter().find(|i| nom(*i) == r.id) else {
            continue;
        };
        if !i.issued() {
            continue;
        }
        let en_attente = s.billing.conflits.contains(&r.id)
            || attendues
                .get_or_insert_with(|| s.vault.org_dirty(&org).unwrap_or_default())
                .iter()
                .any(|x| x.kind == r.kind && x.id == r.id);
        v.push((i.clone(), en_attente));
    }
    for (i, _) in &v {
        s.billing.conflits.remove(&nom(i));
    }
    v
}

/// Après : une facture émise ne redevient pas un brouillon, et un paiement noté des deux côtés en
/// même temps reste des deux côtés.
pub fn apres_reception(s: &mut Session, miennes: Vec<(Invoice, bool)>) {
    for (ici, en_attente) in miennes {
        let Some(recue) = s.billing.invoices.iter().find(|i| nom(*i) == nom(&ici)) else {
            continue;
        };
        if !en_attente && recue.issued() {
            continue;
        }
        if let Some(f) = reelin_core::numerotation::fusionner(&ici, recue)
            && let Err(e) = write(s, f)
        {
            s.toast = Some(e.into());
        }
    }
}

// ------------------------------------------------------------------ scope

/// The key of the organization shown.
fn org_key(s: &Session) -> Option<String> {
    s.org.as_ref().map(|o| o.m.key())
}

pub fn of_shown(s: &Session, space: SpaceId) -> bool {
    let shown = org_key(s);
    shown.is_some() && s.org_of(space).map(|o| o.m.key()) == shown
}

/// The Billing space of the organization shown, when this vault opens it: the Billing tab is
/// for its members only.
pub fn space(s: &Session) -> Option<SpaceId> {
    s.billing
        .spaces
        .iter()
        .find(|sp| of_shown(s, sp.id))
        .map(|sp| sp.id)
}

/// The Billing space the organization shown has, opened here or not (its marker).
pub fn known_space(s: &Session) -> Option<SpaceId> {
    space(s).or_else(|| {
        s.billing
            .markers
            .iter()
            .find(|m| of_shown(s, m.space.c()))
            .map(|m| m.billing.c())
    })
}

/// The admins' space of the organization shown, when this vault opens it.
pub fn admin_space(s: &Session) -> Option<SpaceId> {
    let o = s.org.as_ref()?;
    o.hidden
        .iter()
        .find(|sp| s.vault.space_key(**sp).is_some())
        .copied()
}

pub fn is_admin(s: &Session) -> bool {
    s.org
        .as_ref()
        .is_some_and(|o| o.can(cleis_core::org::Perm::Manage))
}

/// Ce que la personne connectée peut faire (`reelin_core::droits`), donné par l'app.
pub fn peut(s: &Session, d: Droit) -> bool {
    match &s.billing.ui.droits {
        Some(v) => v.contains(&d),
        None => is_admin(s) || Droit::sans_profil().contains(&d),
    }
}

/// Le refus à dire, si aucun de ces droits n'est ouvert.
pub fn exiger(s: &Session, un_de: &[Droit]) -> Result<(), String> {
    match un_de.iter().any(|d| peut(s, *d)) {
        true => Ok(()),
        false => Err(un_de.first().map(|d| d.refus()).unwrap_or_default()),
    }
}

/// Le droit d'écrire ou d'effacer une fiche, contrôlé à un seul endroit pour tous les écrans.
/// Les fiches écrites sans geste de la personne (émissions, transmissions) n'en demandent pas.
fn permis(s: &Session, sorte: &str, fiche: &serde_json::Value) -> Result<(), String> {
    use Droit::*;
    // Une pièce s'écrit dans le périmètre de la personne ; ses frais, partout.
    let dossier = match sorte {
        "bquote" | "binvoice" => Some("project"),
        "bpurchase" if fiche["frais"].is_null() => Some("project"),
        "r.order" => Some("projet"),
        _ => None,
    };
    if let Some(champ) = dossier
        && limite(s)
        && !permis_ici(
            s,
            serde_json::from_value(fiche[champ].clone()).unwrap_or_default(),
        )
    {
        return Err("Ce dossier n'est pas dans votre périmètre".into());
    }
    match sorte {
        "bquote" | "r.terms" => exiger(s, &[Devis]),
        // Un brouillon se prépare ; l'émettre est un autre droit.
        "binvoice" => match serde_json::from_value::<Invoice>(fiche.clone()) {
            Ok(f) if !f.issued() => exiger(s, &[Facturer, Devis]),
            // Un paiement noté ou retiré, sur une facture déjà émise.
            Ok(f)
                if (s.billing.invoices.iter())
                    .any(|i| i.id == f.id && i.issued() && i.payments != f.payments) =>
            {
                exiger(s, &[Paiements])
            }
            _ => exiger(s, &[Facturer]),
        },
        // Chacun saisit ses propres frais ; un autre les valide.
        "bpurchase" => {
            let a_moi = me(s).is_some_and(|m| {
                fiche
                    .pointer("/frais/paye_par")
                    .and_then(|v| v.as_str())
                    .is_some_and(|p| p == m.to_string())
            });
            let recue = serde_json::from_value::<PurchaseStatus>(fiche["status"].clone())
                .unwrap_or_default()
                == PurchaseStatus::Received;
            // Émettre une facture marque les achats qu'elle refacture : rien d'autre ne change.
            let fond = |v: &serde_json::Value| {
                let mut v = v.clone();
                if let Some(o) = v.as_object_mut() {
                    o.remove("rebilled_on");
                    o.remove("updated");
                }
                v
            };
            let refacture = || {
                let ici = s.billing.purchases.iter();
                ici.filter(|p| fiche["id"] == p.id.to_string())
                    .filter_map(|p| serde_json::to_value(p).ok())
                    .any(|p| fond(&p) == fond(fiche))
            };
            if a_moi && recue || peut(s, Facturer) && refacture() {
                Ok(())
            } else {
                exiger(s, &[Achats])
            }
        }
        "r.reminder" | "r.past" => exiger(s, &[Facturer]),
        "r.order" | "r.received" => exiger(s, &[Achats]),
        "r.catalog" | "r.template" => exiger(s, &[Catalogue]),
        "bproj" => exiger(s, &[CreerDossier, Devis, Achats, Facturer]),
        _ => Ok(()),
    }
}

pub fn me(s: &Session) -> Option<MemberId> {
    s.org.as_ref().and_then(|o| o.me()).map(|m| m.id)
}

fn in_space<'a, R: Rec + 'a>(
    s: &'a Session,
    space: Option<SpaceId>,
) -> impl Iterator<Item = &'a R> {
    R::list(&s.billing)
        .iter()
        .filter(move |r| Some(r.space()) == space)
}

/// The company's settings; until saved once, the defaults with the organization's name.
pub fn settings(s: &Session) -> Settings {
    let sp = space(s);
    in_space::<Settings>(s, sp)
        .next()
        .cloned()
        .unwrap_or_else(|| Settings {
            space: sp.unwrap_or_default().r(),
            legal_name: s.org.as_ref().map(|o| o.m.name.clone()).unwrap_or_default(),
            ..Default::default()
        })
}

/// The catalog; until saved once, the one a new Billing space starts with.
pub fn rates(s: &Session) -> Rates {
    let sp = space(s);
    in_space::<Rates>(s, sp)
        .next()
        .cloned()
        .unwrap_or_else(|| default_rates(sp.unwrap_or_default()))
}

/// Le coût moyen d'une journée interne et les membres payés sur facture ; `None` hors des
/// administrateurs.
pub fn cout_interne(s: &Session) -> Option<CoutInterne> {
    let a = admin_space(s)?;
    Some(
        in_space::<CoutInterne>(s, Some(a))
            .next()
            .cloned()
            .unwrap_or(CoutInterne {
                space: a.r(),
                ..Default::default()
            }),
    )
}

pub fn shared(s: &Session) -> Option<Shared> {
    in_space::<Shared>(s, space(s)).next().cloned()
}

/// Si les pièces de ce dossier sont dans le périmètre de la personne ; une pièce sans dossier n'est
/// dans celui de personne.
pub fn permis_ici(s: &Session, dossier: Option<reelin_core::ids::PageId>) -> bool {
    (s.billing.ui.perimetre.as_ref()).is_none_or(|v| dossier.c().is_some_and(|d| v.contains(&d)))
}

/// La personne ne voit pas toute l'entreprise.
pub fn limite(s: &Session) -> bool {
    s.billing.ui.perimetre.is_some()
}

// Toutes les pièces, hors périmètre compris : pour numéroter, et pour ne rien compter en double.
pub fn tous_devis(s: &Session) -> Vec<&Quote> {
    in_space::<Quote>(s, space(s)).collect()
}
pub fn toutes_factures(s: &Session) -> Vec<&Invoice> {
    in_space::<Invoice>(s, space(s)).collect()
}
pub fn tous_achats(s: &Session) -> Vec<&Purchase> {
    in_space::<Purchase>(s, space(s)).collect()
}

// Celles que la personne voit.
pub fn quotes(s: &Session) -> Vec<&Quote> {
    let mut v = tous_devis(s);
    v.retain(|q| permis_ici(s, q.project));
    v
}
pub fn invoices(s: &Session) -> Vec<&Invoice> {
    let mut v = toutes_factures(s);
    v.retain(|i| permis_ici(s, i.project));
    v
}
/// Ce que les avoirs changent aux factures (reste à payer, retards).
pub fn avoirs(s: &Session) -> Avoirs {
    Avoirs::de(invoices(s))
}
/// Avec ses propres frais, même sans dossier.
pub fn purchases(s: &Session) -> Vec<&Purchase> {
    let mut v = tous_achats(s);
    v.retain(|p| (permis_ici(s, p.project) || a_mes_frais(s, p)) && voit_cachet(s, p));
    v
}
/// Un cachet ne se montre qu'à qui voit les coûts de son dossier.
fn voit_cachet(s: &Session, p: &Purchase) -> bool {
    p.cachet.is_none()
        || match p.project.c() {
            Some(d) => sees_margin(s, d),
            None => peut(s, Droit::Marges),
        }
}
fn a_mes_frais(s: &Session, p: &Purchase) -> bool {
    p.frais
        .as_ref()
        .is_some_and(|f| f.paye_par.is_some() && f.paye_par == me(s).r())
}
pub fn project_bill(s: &Session, page: PageId) -> Option<&ProjectBill> {
    in_space::<ProjectBill>(s, space(s)).find(|p| p.page == page.r())
}

pub fn quote(s: &Session, id: DocId) -> Option<&Quote> {
    quotes(s).into_iter().find(|q| q.id == id)
}
pub fn invoice(s: &Session, id: DocId) -> Option<&Invoice> {
    invoices(s).into_iter().find(|q| q.id == id)
}
pub fn purchase(s: &Session, id: DocId) -> Option<&Purchase> {
    purchases(s).into_iter().find(|q| q.id == id)
}

// ------------------------------------------------------------------ projects

/// A project of the Library seen by Billing.
#[derive(Clone)]
pub struct Project {
    pub page: PageId,
    pub name: String,
    pub no: String,
    pub client: Option<ContactId>,
    pub people: Vec<MemberId>,
    pub due: Option<i64>,
    /// Its status in the Library is Done.
    pub done: bool,
}

/// Chaque doublon et le dossier qui reste (D-05). Une fusion devenue impossible, parce qu'un
/// collègue a émis une facture ou validé le temps du doublon au même moment, ne compte plus : les
/// deux dossiers se voient.
pub fn fusions(s: &Session) -> std::collections::BTreeMap<PageId, PageId> {
    let vers: std::collections::BTreeMap<_, _> = in_space::<ProjectBill>(s, space(s))
        .filter_map(|p| Some((p.page.c(), p.fusion.c()?)))
        .filter(|(p, _)| {
            temps_de(s, *p).is_empty()
                && !(toutes_factures(s).iter()).any(|i| i.issued() && i.project == Some(p.r()))
        })
        .collect();
    reelin_core::fusions::finales(&vers)
}

/// Le dossier dans lequel celui-ci a été fusionné.
pub fn fusion_de(s: &Session, page: PageId) -> Option<PageId> {
    fusions(s).get(&page).copied()
}

/// Les pièces restées sur un doublon (écrites par un collègue pas encore à jour) rejoignent le
/// dossier qui reste. Ce que le profil ne permet pas attend un poste qui le peut.
pub fn rattacher(s: &mut Session) {
    let f = fusions(s);
    if f.is_empty() {
        return;
    }
    fn sorte<R: Rec>(
        s: &mut Session,
        f: &std::collections::BTreeMap<PageId, PageId>,
        dossier: impl Fn(&mut R) -> &mut Option<reelin_core::ids::PageId>,
    ) {
        for mut x in R::list(&s.billing).clone() {
            let d = dossier(&mut x);
            if let Some(v) = d.c().and_then(|d| f.get(&d)) {
                *d = Some(v.r());
                let _ = write(s, x);
            }
        }
    }
    sorte::<Quote>(s, &f, |x| &mut x.project);
    sorte::<Invoice>(s, &f, |x| &mut x.project);
    sorte::<Purchase>(s, &f, |x| &mut x.project);
    sorte::<Commande>(s, &f, |x| &mut x.projet);
}

/// Les doublons fusionnés dans ce dossier.
pub fn fusionnes(s: &Session, page: PageId) -> Vec<PageId> {
    let f = fusions(s).into_iter();
    f.filter(|(_, v)| *v == page).map(|(d, _)| d).collect()
}

/// The projects of the organization's project tables (the Library's rows).
pub fn projects(s: &Session) -> Vec<Project> {
    let retires = fusions(s);
    let mut v = projects_et_doublons(s);
    v.retain(|p| !retires.contains_key(&p.page) && permis_ici(s, Some(p.page.r())));
    v
}

/// Avec les doublons fusionnés, dont le numéro reste pris.
pub fn projects_et_doublons(s: &Session) -> Vec<Project> {
    use cleis_core::library::Cell;
    crate::pages::projects(s, "")
        .into_iter()
        .filter_map(|(page, name, _, no)| {
            let n = s.pages.nodes.get(&page)?;
            // The Library's pages of this organization (or personal, for a vault without one).
            let sp = n.space;
            if s.org.is_some() && !of_shown(s, sp) {
                return None;
            }
            let table = n.meta.parent.and_then(|p| s.pages.nodes.get(&p));
            let done = match (n.cells.get("status"), table) {
                (Some(c @ Cell::Choice(_)), Some(t)) => t
                    .fields
                    .iter()
                    .find(|f| f.id == "status")
                    .map(|f| {
                        let l = cleis_core::text::fold(&c.display(&f.kind));
                        l == "done" || l == "termine" || l == "fait"
                    })
                    .unwrap_or(false),
                _ => false,
            };
            Some(Project {
                page,
                name,
                no,
                client: match n.cells.get("client") {
                    Some(Cell::Contact(c)) => Some(*c),
                    _ => None,
                },
                people: match n.cells.get("people") {
                    Some(Cell::People(p)) => p.clone(),
                    _ => vec![],
                },
                due: match n.cells.get("due") {
                    Some(Cell::Date(d)) => Some(*d),
                    _ => None,
                },
                done,
            })
        })
        .collect()
}

/// Le temps validé d'un dossier.
pub fn temps_de(s: &Session, page: PageId) -> Vec<&TempsValide> {
    in_space::<TempsValide>(s, space(s))
        .filter(|v| v.dossier == page.r())
        .collect()
}

/// Le temps compté sur un dossier : le temps validé, sinon celui de l'agenda (L-13).
pub fn work_of(s: &Session, page: PageId) -> Vec<Work> {
    temps::compter(agenda_de(s, page), &temps_de(s, page))
}

/// The time of a project in the Calendar: its tasks and events (70f).
pub fn agenda_de(s: &Session, page: PageId) -> Vec<Work> {
    let st = settings(s);
    let done_only = rates(s).visibility.done_only;
    let mad = st.minutes_a_day();
    let doublons = fusionnes(s, page);
    let ici = |p: Option<PageId>| p.is_some_and(|p| p == page || doublons.contains(&p));
    let mut w: Vec<Work> = s
        .travail
        .tasks
        .iter()
        .filter(|t| ici(t.page))
        .flat_map(|t| task_work(t, mad, done_only))
        .collect();
    w.extend(
        s.travail
            .events
            .iter()
            .filter(|e| ici(e.page) && e.outside.is_none())
            .flat_map(event_work),
    );
    w
}

/// A project's figures (70a, 70b).
///
/// Demandés à chaque dessin pour chaque dossier : gardés deux secondes, oubliés à chaque
/// écriture ou lecture de fiches.
pub fn figures_of(s: &Session, page: PageId) -> Figures {
    let mut memo = s.billing.memo.borrow_mut();
    if memo.0.is_none_or(|t| t.elapsed().as_secs() >= 2) {
        *memo = (Some(std::time::Instant::now()), Default::default());
    }
    if let Some(f) = memo.1.get(&page) {
        return f.clone();
    }
    let f = calculer(s, page);
    memo.1.insert(page, f.clone());
    f
}

fn calculer(s: &Session, page: PageId) -> Figures {
    let st = settings(s);
    let r = rates(s);
    let cat = crate::catalogue::catalogue(s);
    let interne = cout_interne(s);
    let sh = shared(s);
    let qs: Vec<&Quote> = quotes(s)
        .into_iter()
        .filter(|q| q.project == Some(page.r()))
        .collect();
    let inv: Vec<&Invoice> = invoices(s)
        .into_iter()
        .filter(|i| i.project == Some(page.r()))
        .collect();
    let pu: Vec<&Purchase> = purchases(s)
        .into_iter()
        .filter(|p| p.project == Some(page.r()))
        .collect();
    let key = page.to_string();
    let sp = sh.as_ref().and_then(|x| x.projects.get(&key));
    // Margins: admins; leads too, or everyone (Who sees what).
    let sees = sees_margin(s, page);
    figures(&Inputs {
        quotes: qs,
        invoices: inv,
        purchases: pu,
        work: work_of(s, page),
        rates: &r,
        settings: &st,
        catalogue: &cat,
        interne: interne.as_ref().filter(|_| is_admin(s)),
        shared: sp.filter(|_| sees),
        today: crate::screens::commun::today(),
    })
}

/// The project's lead: its Billing lead, else the first person of the project.
pub fn lead_of(s: &Session, p: &Project) -> Option<MemberId> {
    project_bill(s, p.page)
        .and_then(|b| b.lead)
        .map(VersCleis::c)
        .or_else(|| p.people.first().copied())
}

/// Whether this member sees a project's margins (70i).
pub fn sees_margin(s: &Session, page: PageId) -> bool {
    if peut(s, Droit::Marges) {
        return true;
    }
    match rates(s).visibility.margins {
        Who::Admins => false,
        Who::Everyone => true,
        Who::Some => projects(s)
            .iter()
            .find(|p| p.page == page)
            .is_some_and(|p| lead_of(s, p) == me(s) && me(s).is_some()),
    }
}

/// Whether this member sees another's time (70i, Calendar's Time view).
pub fn sees_time_of(s: &Session, m: MemberId) -> bool {
    is_admin(s)
        || match rates(s).visibility.time {
            Who::Admins => false,
            Who::Some => me(s) == Some(m),
            Who::Everyone => true,
        }
}

/// A project's billing status (70a).
pub fn status_of(_s: &Session, p: &Project, f: &Figures) -> ProjectStatus {
    status(f, p.done)
}

// ------------------------------------------------------------------ the company's contacts

/// Les conditions d'un client (celles d'un client français par défaut).
pub fn conditions(s: &Session, c: Option<ContactId>) -> Conditions {
    let id = c.map(|c| c.to_string()).unwrap_or_default();
    in_space::<Conditions>(s, space(s))
        .find(|x| x.id == id)
        .cloned()
        .unwrap_or_else(|| Conditions {
            id,
            space: space(s).unwrap_or_default().r(),
            ..Default::default()
        })
}

/// The contact as an invoice prints it (70g), kept when the document is issued.
pub fn party_of(s: &Session, c: Option<ContactId>) -> Party {
    let Some(c) = c.and_then(|id| s.contacts.iter().find(|x| x.id == id)) else {
        return Party::default();
    };
    let b = c.billing.clone().unwrap_or_default();
    let email = if b.invoice_email.trim().is_empty() {
        c.emails
            .first()
            .map(|e| e.value.clone())
            .unwrap_or_default()
    } else {
        b.invoice_email.clone()
    };
    let address = if b.billing_address.trim().is_empty() {
        b.head_office.clone()
    } else {
        b.billing_address.clone()
    };
    let mut p = Party {
        contact: Some(c.id.r()),
        name: c.display_name(),
        legal_name: b.legal_name,
        siren: b.siren,
        vat_number: b.vat_number,
        address,
        delivery: b.delivery_address,
        email,
        person: String::new(),
        person_email: String::new(),
        purchase_order: String::new(),
        ..Default::default()
    };
    conditions(s, Some(c.id)).sur(&mut p);
    p
}

/// The clients: contacts of the projects, quotes and invoices, and companies with their SIREN.
pub fn clients(s: &Session) -> Vec<ContactId> {
    let mut v: Vec<ContactId> = projects(s).iter().filter_map(|p| p.client).collect();
    v.extend(
        quotes(s)
            .iter()
            .filter_map(|q| q.client.contact.map(VersCleis::c)),
    );
    v.extend(
        invoices(s)
            .iter()
            .filter_map(|q| q.client.contact.map(VersCleis::c)),
    );
    v.extend(s.contacts.iter().filter_map(|c| {
        c.billing
            .as_ref()
            .filter(|b| !b.siren.trim().is_empty() && b.rate_day.is_none() && b.rate_hour.is_none())
            .map(|_| c.id)
    }));
    v.sort();
    v.dedup();
    v.retain(|id| s.contacts.iter().any(|c| c.id == *id));
    v
}

/// The freelancers: contacts with a purchase rate.
pub fn freelancers(s: &Session) -> Vec<ContactId> {
    let mut v: Vec<ContactId> = s
        .contacts
        .iter()
        .filter(|c| {
            c.billing
                .as_ref()
                .is_some_and(|b| b.rate_day.is_some() || b.rate_hour.is_some())
        })
        .map(|c| c.id)
        .collect();
    v.sort();
    v.dedup();
    v.retain(|id| s.contacts.iter().any(|c| c.id == *id));
    v
}

// ------------------------------------------------------------------ saving, Ctrl+Z

fn json<R: Rec>(r: &R) -> String {
    serde_json::to_string(r).unwrap_or_default()
}

/// What a record was before a change, for Ctrl+Z.
pub fn was<R: Rec>(s: &Session, key: &str, space: SpaceId) -> Was {
    Was {
        kind: R::KIND,
        id: key.to_owned(),
        space,
        before: R::list(&s.billing)
            .iter()
            .find(|r| r.key() == key && r.space() == space)
            .map(json),
        apres: None,
    }
}

/// Writes a record (dated now) and keeps it in the session; no step (the caller makes one).
pub fn write<R: Rec>(s: &mut Session, mut r: R) -> Result<(), String> {
    r.touch(cleis_core::now());
    let (key, space) = (r.key(), r.space());
    let n = nom(&r);
    if s.billing.illisibles.contains(&(R::KIND, n.clone()))
        || s.billing.illisibles.contains(&(R::KIND, String::new()))
    {
        return Err("Fiche écrite par une version plus récente : mettez Reelin à jour".into());
    }
    // Une facture émise ne change plus, d'où que vienne l'écriture.
    if R::KIND == Invoice::KIND
        && let (Some(avant), Ok(apres)) = (
            Invoice::list(&s.billing)
                .iter()
                .find(|x| x.key() == key && x.space() == space),
            serde_json::from_str::<Invoice>(&json(&r)),
        )
        && !reelin_core::numerotation::changement_permis(avant, &apres)
    {
        return Err(crate::i18n::tr("An issued invoice is corrected by a credit note").to_owned());
    }
    let mut v = serde_json::to_value(&r).map_err(|e| e.to_string())?;
    permis(s, R::KIND, &v)?;
    let avant = ancienne::<R>(s, &key, space);
    let apres = reelin_core::journal::suivie(R::KIND).then(|| v.clone());
    if let (Some(o), Some(plus)) = (v.as_object_mut(), s.billing.surplus.get(&(R::KIND, n))) {
        for (k, x) in plus {
            o.entry(k.clone()).or_insert_with(|| x.clone());
        }
    }
    if R::KIND.starts_with("r.") {
        // Reelin : ses sortes passent par le coffre comme celles de la facturation.
        let (nom, date) = R::range(&key, space, cleis_core::now());
        s.vault.put_reelin(R::KIND, &nom, space, date, &v)
    } else {
        s.vault
            .put_bill(R::KIND, &key, space, cleis_core::now(), &v)
    }
    .map_err(|e| e.to_string())?;
    *s.billing.memo.get_mut() = Default::default();
    let list = R::list_mut(&mut s.billing);
    match list
        .iter()
        .position(|x| x.key() == key && x.space() == space)
    {
        Some(i) => list[i] = r,
        None => list.push(r),
    }
    if apres.is_some() {
        tracer(s, R::KIND, &key, space, avant.as_ref(), apres.as_ref());
    }
    Ok(())
}

/// Une fiche suivie par le journal, telle qu'elle est avant d'être changée.
fn ancienne<R: Rec>(s: &Session, key: &str, space: SpaceId) -> Option<serde_json::Value> {
    if !reelin_core::journal::suivie(R::KIND) {
        return None;
    }
    R::list(&s.billing)
        .iter()
        .find(|x| x.key() == key && x.space() == space)
        .and_then(|x| serde_json::to_value(x).ok())
}

fn erase<R: Rec>(s: &mut Session, key: &str, space: SpaceId) -> Result<(), String> {
    if let Some(v) = R::list(&s.billing)
        .iter()
        .find(|x| x.key() == key && x.space() == space)
        .and_then(|x| serde_json::to_value(x).ok())
    {
        permis(s, R::KIND, &v)?;
    }
    let avant = ancienne::<R>(s, key, space);
    if R::KIND.starts_with("r.") {
        s.vault.purge_reelin(R::KIND, &R::range(key, space, 0).0)
    } else {
        s.vault.purge_bill(R::KIND, key, space)
    }
    .map_err(|e| e.to_string())?;
    *s.billing.memo.get_mut() = Default::default();
    R::list_mut(&mut s.billing).retain(|x| !(x.key() == key && x.space() == space));
    if avant.is_some() {
        tracer(s, R::KIND, key, space, avant.as_ref(), None);
    }
    Ok(())
}

/// Une fiche telle qu'elle est maintenant, sans sa date d'écriture.
fn etat(s: &Session, w: &Was) -> Option<String> {
    fn de<R: Rec>(s: &Session, w: &Was) -> Option<String> {
        was::<R>(s, &w.id, w.space).before
    }
    let j = match w.kind {
        "bset" => de::<Settings>(s, w),
        "brates" => de::<Rates>(s, w),
        "bquote" => de::<Quote>(s, w),
        "binvoice" => de::<Invoice>(s, w),
        "bpurchase" => de::<Purchase>(s, w),
        "bproj" => de::<ProjectBill>(s, w),
        "r.catalog" => de::<crate::catalogue::Catalogue>(s, w),
        "r.costs" => de::<CoutInterne>(s, w),
        "r.time" => de::<TempsValide>(s, w),
        "r.order" => de::<Commande>(s, w),
        "r.template" => de::<ModeleDevis>(s, w),
        "r.terms" => de::<Conditions>(s, w),
        "r.received" => de::<Recue>(s, w),
        "r.reminder" => de::<Relance>(s, w),
        "r.past" => de::<Tranche>(s, w),
        "contact" => s
            .contacts
            .iter()
            .find(|c| c.id.to_string() == w.id)
            .map(|c| serde_json::to_string(&c.billing).unwrap_or_default()),
        // Émissions et transmissions : leurs propres règles (`put_back_any`).
        _ => None,
    }?;
    let mut v: serde_json::Value = serde_json::from_str(&j).ok()?;
    if let Some(o) = v.as_object_mut() {
        o.remove("updated");
        o.remove("modifie");
    }
    Some(v.to_string())
}

fn push(s: &mut Session, mut step: Step) {
    if step.records.is_empty() {
        return;
    }
    for i in 0..step.records.len() {
        step.records[i].apres = etat(s, &step.records[i]);
    }
    s.billing.redo.clear();
    s.billing.undo.push(step);
    if s.billing.undo.len() > 100 {
        s.billing.undo.remove(0);
    }
}

/// Saves a record as one Ctrl+Z step.
pub fn save<R: Rec>(s: &mut Session, r: R, what: &str) -> Result<(), String> {
    let w = was::<R>(s, &r.key(), r.space());
    if w.before.as_deref() == Some(json(&r).as_str()) {
        return Ok(());
    }
    write(s, r)?;
    push(
        s,
        Step {
            records: vec![w],
            what: what.to_owned(),
        },
    );
    Ok(())
}

/// Saves several records as one Ctrl+Z step: all of them, or none.
pub fn save_all(
    s: &mut Session,
    f: impl FnOnce(&mut Session, &mut Vec<Was>) -> Result<(), String>,
    what: &str,
) -> Result<(), String> {
    let mut ws = vec![];
    let r = f(s, &mut ws);
    if r.is_err() {
        // Refusé en route : ce qui était déjà écrit revient. Ce qui ne peut pas revenir reste
        // annulable à la main.
        ws.reverse();
        ws.retain(|w| put_back_any(s, w).is_err());
        ws.reverse();
    }
    push(
        s,
        Step {
            records: ws,
            what: what.to_owned(),
        },
    );
    r
}

/// Inside `save_all`: one more record.
pub fn also<R: Rec>(s: &mut Session, ws: &mut Vec<Was>, r: R) -> Result<(), String> {
    let deja = (ws.iter()).any(|w| w.kind == R::KIND && w.id == r.key() && w.space == r.space());
    let avant = (!deja).then(|| was::<R>(s, &r.key(), r.space()));
    write(s, r)?;
    ws.extend(avant);
    Ok(())
}

/// Deletes a record as one Ctrl+Z step (never an issued invoice).
pub fn remove<R: Rec>(
    s: &mut Session,
    key: &str,
    space: SpaceId,
    what: &str,
) -> Result<(), String> {
    let w = was::<R>(s, key, space);
    if w.before.is_none() {
        return Ok(());
    }
    erase::<R>(s, key, space)?;
    push(
        s,
        Step {
            records: vec![w],
            what: what.to_owned(),
        },
    );
    Ok(())
}

fn put_back<R: Rec>(s: &mut Session, w: &Was) -> Result<Was, String> {
    let now = was::<R>(s, &w.id, w.space);
    match &w.before {
        Some(j) => {
            let r: R = serde_json::from_str(j).map_err(|e| e.to_string())?;
            // Written as it was, but dated now (the newer copy wins on the other computers).
            write(s, r)?;
        }
        None => erase::<R>(s, &w.id, w.space)?,
    }
    Ok(now)
}

fn put_back_any(s: &mut Session, w: &Was) -> Result<Was, String> {
    match w.kind {
        "bset" => put_back::<Settings>(s, w),
        "brates" => put_back::<Rates>(s, w),
        "bquote" => put_back::<Quote>(s, w),
        "binvoice" => put_back::<Invoice>(s, w),
        "bpurchase" => put_back::<Purchase>(s, w),
        "bproj" => put_back::<ProjectBill>(s, w),
        "r.catalog" => put_back::<crate::catalogue::Catalogue>(s, w),
        "r.costs" => put_back::<CoutInterne>(s, w),
        "r.time" => put_back::<TempsValide>(s, w),
        // Une émission commencée reste : son numéro est peut-être donné (D-57, A6).
        "r.emission" => Ok(was::<Emission>(s, &w.id, w.space)),
        "r.order" => put_back::<Commande>(s, w),
        "r.template" => put_back::<ModeleDevis>(s, w),
        "r.terms" => put_back::<Conditions>(s, w),
        "r.received" => put_back::<Recue>(s, w),
        "r.reminder" => put_back::<Relance>(s, w),
        "r.past" => put_back::<Tranche>(s, w),
        // Ce que la plateforme a reçu ne se reprend pas ; un statut noté à la main, si.
        "r.transmission" => {
            if envoi_de(s, &w.id).is_some_and(|e| !e.plateforme.is_empty()) {
                Ok(was::<Envoi>(s, &w.id, w.space))
            } else {
                put_back::<Envoi>(s, w)
            }
        }
        "contact" => put_back_contact(s, w),
        k => Err(format!("unknown kind {k}")),
    }
}

/// A contact's Billing details changed from Billing: undone with the rest.
fn put_back_contact(s: &mut Session, w: &Was) -> Result<Was, String> {
    let id: ContactId =
        serde_json::from_str(&format!("\"{}\"", w.id)).map_err(|e| e.to_string())?;
    let Some(c) = s.contacts.iter().find(|c| c.id == id).cloned() else {
        return Err("contact gone".into());
    };
    let now = Was {
        before: Some(serde_json::to_string(&c.billing).unwrap_or_default()),
        ..w.clone()
    };
    let mut c = c;
    c.billing = w
        .before
        .as_deref()
        .and_then(|j| serde_json::from_str(j).ok())
        .flatten();
    c.updated = cleis_core::now();
    s.vault.put_contact(&c).map_err(|e| e.to_string())?;
    if let Some(x) = s.contacts.iter_mut().find(|x| x.id == id) {
        *x = c;
    }
    Ok(now)
}

/// A contact's Billing details (70g), as one Ctrl+Z step in the tab it was changed in.
pub fn save_contact_billing(
    s: &mut Session,
    id: ContactId,
    b: Option<cleis_core::billing::ContactBilling>,
) -> Result<(), String> {
    let Some(mut c) = s.contacts.iter().find(|c| c.id == id).cloned() else {
        return Ok(());
    };
    if c.billing == b {
        return Ok(());
    }
    let pas = if s.tab == crate::app::Tab::Contacts {
        s.remember_contacts(&[id]);
        None
    } else {
        Some(Step {
            records: vec![Was {
                kind: "contact",
                id: id.to_string(),
                space: c.space,
                before: Some(serde_json::to_string(&c.billing).unwrap_or_default()),
                apres: None,
            }],
            what: c.display_name(),
        })
    };
    c.billing = b;
    c.updated = cleis_core::now();
    s.vault.put_contact(&c).map_err(|e| e.to_string())?;
    if let Some(x) = s.contacts.iter_mut().find(|x| x.id == id) {
        *x = c;
    }
    if let Some(p) = pas {
        push(s, p);
    }
    Ok(())
}

/// Une fiche effacée d'une organisation ne revient pas sous le même identifiant : le serveur
/// refuse tout ce qui a été effacé. Ctrl+Z la remet donc sous un nouveau, et les autres pas en
/// attente suivent.
fn renommer(s: &mut Session, pas: &mut Step, ancien: &str) {
    let neuf = reelin_core::facturation::doc_id().to_string();
    let suivre = |p: &mut Step| {
        for w in &mut p.records {
            w.id = w.id.replace(ancien, &neuf);
            for j in [&mut w.before, &mut w.apres].into_iter().flatten() {
                *j = j.replace(ancien, &neuf);
            }
        }
    };
    suivre(pas);
    s.billing.undo.iter_mut().for_each(suivre);
    s.billing.redo.iter_mut().for_each(suivre);
}

impl SocleApp {
    /// Ctrl+Z / Ctrl+Shift+Z in the Billing tab.
    pub fn billing_undo(&mut self, redo: bool, cx: &mut Context<Self>) -> bool {
        let demo = self.demo;
        let Some(s) = self.session() else {
            return false;
        };
        let Some(step) = (if redo {
            s.billing.redo.pop()
        } else {
            s.billing.undo.pop()
        }) else {
            return false;
        };
        let mut back = Step {
            what: step.what.clone(),
            records: vec![],
        };
        // Une facture émise ne revient pas en brouillon (numérotation continue, D-57) : le pas
        // entier est refusé, rien n'est remis.
        let bloque = step.records.iter().any(|w| {
            w.kind == "binvoice" && {
                let avant: Option<Invoice> = w
                    .before
                    .as_deref()
                    .and_then(|j| serde_json::from_str(j).ok());
                let id = w.id.parse().ok();
                let actuelle = id.and_then(|id| invoice(s, id));
                !reelin_core::numerotation::annulable(actuelle, avant.as_ref())
            }
        });
        if bloque {
            if redo {
                s.billing.redo.push(step);
            } else {
                s.billing.undo.push(step);
            }
            self.toast(
                crate::i18n::tr("An issued invoice is corrected by a credit note").to_owned(),
                cx,
            );
            return true;
        }
        // Une fiche changée depuis par quelqu'un d'autre garde ce changement : pas entier refusé.
        if step.records.iter().any(|w| etat(s, w) != w.apres) {
            self.toast(
                format!("Annulation impossible : {} a changé depuis", step.what),
                cx,
            );
            return true;
        }
        let mut step = step;
        if s.org.is_some() && !demo {
            let revenus: Vec<String> = step
                .records
                .iter()
                .filter(|w| {
                    w.before.is_some()
                        && w.apres.is_none()
                        && matches!(
                            w.kind,
                            "bquote" | "binvoice" | "bpurchase" | "r.order" | "r.template"
                        )
                })
                .map(|w| w.id.clone())
                .collect();
            for id in revenus {
                renommer(s, &mut step, &id);
            }
        }
        let mut failed = None;
        for w in step.records.iter().rev() {
            match put_back_any(s, w) {
                Ok(now) => back.records.push(now),
                Err(e) => failed = Some(e),
            }
        }
        for i in 0..back.records.len() {
            back.records[i].apres = etat(s, &back.records[i]);
        }
        if redo {
            s.billing.undo.push(back);
        } else {
            s.billing.redo.push(back);
        }
        s.billing.ui.refresh_boxes();
        let msg = match failed {
            Some(e) => e,
            None if redo => crate::trf!("Redone: {}", step.what),
            None => crate::trf!("Undone: {}", step.what),
        };
        self.toast(msg, cx);
        self.billing_saved(cx);
        true
    }

    /// After a change: the organization synced, the figures published for the others.
    pub fn billing_saved(&mut self, cx: &mut Context<Self>) {
        if let Some(s) = self.session() {
            publish(s);
        }
        // Sent by the next sync (two at once would send the same records twice).
        if let Some(o) = self.session().and_then(|s| s.org.as_mut()) {
            o.again = true;
        }
        cx.notify();
    }

    /// Runs a change on the session and saves; an error is shown.
    pub fn billing_do(
        &mut self,
        cx: &mut Context<Self>,
        f: impl FnOnce(&mut Session) -> Result<(), String>,
    ) {
        let Some(s) = self.session() else { return };
        if let Err(e) = f(s) {
            self.toast(e, cx);
        }
        self.billing_saved(cx);
    }

    /// Makes the Billing space of the organization shown (its maker alone in it), and its
    /// marker in the organization's calendar so that the others know it exists.
    pub fn billing_create_space(&mut self, cx: &mut Context<Self>) -> Option<SpaceId> {
        if let Some(sp) = self.session().and_then(|s| space(s)) {
            return Some(sp);
        }
        let id = self.org_new_billing_space(cx)?;
        // The marker goes in the organization's calendar (everyone's), made if need be.
        let key = self.session().and_then(|s| org_key(s));
        let cal = key.and_then(|k| self.ensure_calendar(&k, cx));
        if let Some(s) = self.session()
            && let Some(cal) = cal
        {
            let _ = write(
                s,
                Marker {
                    space: cal.r(),
                    billing: id.r(),
                    updated: 0,
                },
            );
        }
        Some(id)
    }
}

/// The catalog a new Billing space starts with (70i).
pub fn default_rates(space: SpaceId) -> Rates {
    let a = |id: &str,
             name: &str,
             icon: &str,
             unit: Unit,
             day: Option<i64>,
             hour: Option<i64>,
             section: &str| Activity {
        id: id.into(),
        name: name.into(),
        icon: Some(icon.into()),
        unit,
        day,
        hour,
        flat: if unit == Unit::Flat { day } else { None },
        section: section.into(),
    };
    Rates {
        space: space.r(),
        activities: vec![a(
            "pm",
            "Project management",
            "briefcase",
            Unit::Day,
            Some(60_000),
            None,
            "Management",
        )],
        visibility: Visibility::default(),
        updated: 0,
    }
}

/// Chez un administrateur : le coût du temps interne de chaque dossier, calculé pour ceux qui
/// voient sa marge sans connaître le coût moyen d'une journée (`bshared`).
pub fn publish(s: &mut Session) {
    let (Some(sp), true) = (space(s), is_admin(s) && admin_space(s).is_some()) else {
        return;
    };
    let Some(c) = cout_interne(s) else { return };
    let mad = settings(s).minutes_a_day();
    let mut projects_out = std::collections::BTreeMap::new();
    for p in projects(s) {
        if let Some(x) = c.du_temps(&work_of(s, p.page), mad)
            && x.internal_cost > 0
        {
            projects_out.insert(p.page.to_string(), x);
        }
    }
    let new = Shared {
        space: sp.r(),
        projects: projects_out,
        updated: 0,
    };
    let old = in_space::<Shared>(s, Some(sp)).next().cloned();
    if old.as_ref().is_some_and(|o| {
        Shared {
            updated: 0,
            ..o.clone()
        } == new
    }) {
        return;
    }
    let _ = write(s, new);
}

/// Days for a number of minutes: `3 d`, `3.5 d`.
pub fn days(minutes: i64, mad: i64) -> String {
    crate::trf!("{} d", days_n(minutes, mad))
}

/// The number of days alone: `3`, `3.5`.
pub fn days_n(minutes: i64, mad: i64) -> String {
    let tenths = (minutes * 10 + mad / 2) / mad.max(1);
    if tenths % 10 == 0 {
        format!("{}", tenths / 10)
    } else {
        let v = format!("{}.{}", tenths / 10, tenths.abs() % 10);
        if crate::i18n::is_french() {
            v.replace('.', ",")
        } else {
            v
        }
    }
}

/// `0,66 €`, `650 €`: the amount to the cent, `,00` left out. Prices and costs of the catalogue
/// (18/12/2026: `whole` showed 0,66 € as 1 €, and a case validated again saved 1 €).
pub fn exact(cents: i64, currency: &str) -> String {
    let full = crate::format::money_cents(cents, currency);
    if cents % 100 == 0 {
        full.replace(",00", "").replace(".00", "")
    } else {
        full
    }
}

/// `4 800 €`: whole units (tables, cards); documents keep the cents (`money_cents`).
pub fn whole(cents: i64, currency: &str) -> String {
    let r = (cents + if cents < 0 { -50 } else { 50 }) / 100 * 100;
    let full = crate::format::money_cents(r, currency);
    full.replace(",00", "").replace(".00", "")
}

/// A typed amount in cents (`650`, `650,00 €`, `1 200`).
pub fn parse_cents(v: &str) -> Option<i64> {
    cleis_core::Money::parse(v, "EUR", None).map(|m| m.cents)
}

/// A typed quantity in thousandths (`3`, `3,5`, `0.25`).
pub fn parse_qty(v: &str) -> Option<i64> {
    let t: String = v
        .trim()
        .replace(',', ".")
        .chars()
        .filter(|c| c.is_ascii_digit() || *c == '.' || *c == '-')
        .collect();
    let f: f64 = t.parse().ok()?;
    Some((f * 1000.).round() as i64)
}

/// `3`, `3.5`, `0.25` for thousandths.
pub fn qty_text(q: i64) -> String {
    let v = if q % 1000 == 0 {
        format!("{}", q / 1000)
    } else {
        format!("{}", q as f64 / 1000.)
    };
    if crate::i18n::is_french() {
        v.replace('.', ",")
    } else {
        v
    }
}

/// `20 %` for basis points.
pub fn pct_text(bp: u32) -> String {
    if bp.is_multiple_of(100) {
        format!("{}\u{a0}%", bp / 100)
    } else {
        let v = format!("{}.{:02}", bp / 100, bp % 100);
        let v = v.trim_end_matches('0').to_owned();
        format!(
            "{}\u{a0}%",
            if crate::i18n::is_french() {
                v.replace('.', ",")
            } else {
                v
            }
        )
    }
}

pub fn parse_pct(v: &str) -> Option<u32> {
    let t: String = v
        .trim()
        .replace(',', ".")
        .chars()
        .filter(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    let f: f64 = t.parse().ok()?;
    (0.0..=100.0)
        .contains(&f)
        .then(|| (f * 100.).round() as u32)
}

/// A short date: `8 Jan` (`8 janv.`), with the year when it is not this one.
pub fn short_day(day: i64) -> String {
    let (y, m, d) = cleis_core::work::ymd(day);
    let (ty, _, _) = cleis_core::work::ymd(crate::screens::commun::today());
    const EN: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    const FR: [&str; 12] = [
        "janv.", "févr.", "mars", "avr.", "mai", "juin", "juil.", "août", "sept.", "oct.", "nov.",
        "déc.",
    ];
    let mo = if crate::i18n::is_french() {
        FR[(m - 1) as usize]
    } else {
        EN[(m - 1) as usize]
    };
    if y == ty {
        format!("{d} {mo}")
    } else {
        format!("{d} {mo} {y}")
    }
}

/// A date on a document, always with its year: `8 Jan 2027` (`8 janv. 2027`).
pub fn full_day(day: i64) -> String {
    let short = short_day(day);
    let (y, _, _) = cleis_core::work::ymd(day);
    if short.ends_with(&y.to_string()) {
        short
    } else {
        format!("{short} {y}")
    }
}

/// A setting left at its default (written in English) printed in the documents' language.
pub fn doc_default(v: &str) -> String {
    let d = reelin_core::facturation::Settings::default();
    if v == d.payment_terms || v == d.penalties {
        crate::i18n::tr_owned(v)
    } else {
        v.to_owned()
    }
}

/// The operation's category, printed on quotes and invoices.
pub fn operation_mention(o: reelin_core::facturation::Operation) -> String {
    use reelin_core::facturation::Operation;
    crate::i18n::tr(match o {
        Operation::Goods => "Operation: delivery of goods",
        Operation::Services => "Operation: provision of services",
        Operation::Both => "Operation: delivery of goods and provision of services",
    })
    .to_owned()
}

/// A member's name and initials.
pub fn member(s: &Session, m: MemberId) -> (String, String) {
    let name = s.org.as_ref().map(|o| o.member_name(m)).unwrap_or_default();
    let ini = crate::org::initials(&name);
    (name, ini)
}

/// A contact's name.
pub fn contact_name(s: &Session, c: Option<ContactId>) -> String {
    c.and_then(|id| s.contacts.iter().find(|x| x.id == id))
        .map(|c| c.display_name())
        .unwrap_or_default()
}

/// The name of a project page.
pub fn project_name(s: &Session, page: Option<PageId>) -> String {
    page.map(|p| crate::pages::title_of(&s.pages, p))
        .unwrap_or_default()
}

/// Reelin : le numéro de dossier d'un projet (colonne « no » du tableau des projets).
pub fn project_no(s: &Session, page: PageId) -> Option<u32> {
    match s.pages.nodes.get(&page)?.cells.get("no") {
        Some(cleis_core::library::Cell::Number(n)) => Some(*n as u32),
        Some(cleis_core::library::Cell::Text(t)) => t.trim().parse().ok(),
        _ => None,
    }
}

/// The organization's year to number a document.
pub fn year_of(day: i64) -> i32 {
    cleis_core::work::ymd(day).0 as i32
}

/// The next number of a kind of document this year (no gaps: issued ones are kept).
pub fn next_quote_number(s: &Session, day: i64) -> String {
    let st = settings(s);
    let qs = tous_devis(s);
    next_number(
        &st.quote_pattern,
        st.annee_des_numeros(day),
        qs.iter().map(|q| q.number.as_str()),
    )
}

pub fn next_invoice_number(s: &Session, day: i64, credit: bool) -> String {
    let st = settings(s);
    let inv = toutes_factures(s);
    let pattern = if credit {
        &st.credit_pattern
    } else {
        &st.invoice_pattern
    };
    next_number(
        pattern,
        st.annee_des_numeros(day),
        inv.iter().filter(|i| i.issued()).map(|i| i.number.as_str()),
    )
}

/// Whether an invoice's number follows the last issued one (70d checks).
pub fn in_sequence(s: &Session, inv: &Invoice) -> bool {
    if !inv.issued() {
        return true;
    }
    let commune = settings(s).suite_commune();
    let mut same: Vec<&Invoice> = toutes_factures(s)
        .into_iter()
        .filter(|i| i.issued() && (commune || i.is_credit() == inv.is_credit()))
        .collect();
    same.sort_by_key(|i| (i.date, i.number.clone()));
    let at = same.iter().position(|i| i.id == inv.id);
    at.is_none_or(|i| {
        same[..i]
            .iter()
            .all(|x| x.number < inv.number && x.date <= inv.date)
    })
}

// ------------------------------------------------------------------ temps passé lu dans l'agenda

/// Passage des identifiants de Cleis et Seamline à ceux du moteur, et retour (D-57 : le moteur
/// a ses propres types, de même forme).
pub trait VersReelin {
    type R;
    fn r(self) -> Self::R;
}
pub trait VersCleis {
    type C;
    fn c(self) -> Self::C;
}
macro_rules! ponts {
    ($($t:ident),*) => {$(
        impl VersReelin for cleis_core::$t {
            type R = reelin_core::ids::$t;
            fn r(self) -> Self::R {
                reelin_core::ids::$t(self.0)
            }
        }
        impl VersCleis for reelin_core::ids::$t {
            type C = cleis_core::$t;
            fn c(self) -> Self::C {
                cleis_core::$t(self.0)
            }
        }
    )*};
}
ponts!(ContactId, SpaceId, MemberId, EventId, TaskId, PageId);

/// Un identifiant déjà du bon côté reste tel quel (utile aux macros qui servent les deux).
macro_rules! identite {
    ($($t:ident),*) => {$(
        impl VersReelin for reelin_core::ids::$t {
            type R = Self;
            fn r(self) -> Self {
                self
            }
        }
        impl VersCleis for cleis_core::$t {
            type C = Self;
            fn c(self) -> Self {
                self
            }
        }
    )*};
}
identite!(ContactId, SpaceId, MemberId, EventId, TaskId, PageId);

impl<T: VersReelin> VersReelin for Option<T> {
    type R = Option<T::R>;
    fn r(self) -> Self::R {
        self.map(T::r)
    }
}
impl<T: VersCleis> VersCleis for Option<T> {
    type C = Option<T::C>;
    fn c(self) -> Self::C {
        self.map(T::c)
    }
}
impl<T: VersReelin + Copy> VersReelin for &T {
    type R = T::R;
    fn r(self) -> Self::R {
        (*self).r()
    }
}
impl<T: VersCleis + Copy> VersCleis for &T {
    type C = T::C;
    fn c(self) -> Self::C {
        (*self).c()
    }
}

/// Le temps qu'une tâche compte : sa durée pour chaque personne (repris de Cleis, 70f).
pub fn task_work(t: &cleis_core::work::Task, minutes_a_day: i64, done_only: bool) -> Vec<Work> {
    let Some(project) = t.page else {
        return vec![];
    };
    if t.uncounted || (done_only && t.done.is_none()) {
        return vec![];
    }
    // Une tâche en jours entiers, sans durée : un jour par jour.
    let minutes = match t.duration {
        Some(d) => i64::from(d),
        None => (t.span() + 1) * minutes_a_day,
    };
    let day = t.day.unwrap_or(0);
    let un = |member: Option<cleis_core::MemberId>, name: String| Work {
        project: project.r(),
        activity: t.activity.clone(),
        member: member.map(VersReelin::r),
        name,
        minutes,
        day,
        task: Some(t.id.r()),
        event: None,
    };
    let mut out = vec![];
    for p in &t.assignees {
        if let cleis_core::work::Person::Member(m) = p {
            out.push(un(Some(*m), String::new()));
        }
    }
    for n in &t.named {
        out.push(un(None, n.clone()));
    }
    if out.is_empty() {
        out.push(un(t.author, String::new()));
    }
    out
}

/// Le temps qu'un événement compte : sa durée pour chaque membre présent (repris de Cleis, 70f).
pub fn event_work(e: &cleis_core::work::Event) -> Vec<Work> {
    let Some(project) = e.page else {
        return vec![];
    };
    if e.uncounted {
        return vec![];
    }
    let minutes = i64::from(e.minutes().unwrap_or(0));
    let un = |member: Option<cleis_core::MemberId>| Work {
        project: project.r(),
        activity: e.activity.clone(),
        member: member.map(VersReelin::r),
        name: String::new(),
        minutes,
        day: e.day,
        task: None,
        event: Some(e.id.r()),
    };
    let mut out: Vec<Work> = e
        .people
        .iter()
        .filter_map(|p| match p {
            cleis_core::work::Person::Member(m) => Some(*m),
            _ => None,
        })
        .chain(e.author)
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .map(|m| un(Some(m)))
        .collect();
    if out.is_empty() && minutes > 0 {
        out.push(un(None));
    }
    out
}

#[cfg(test)]
mod tests_exact {
    use super::*;

    /// 18/12/2026 : 0,66 € ne devient plus 1 € dans le catalogue ; relu, il garde ses centimes.
    /// La langue n'est pas changée ici : les autres essais tournent en même temps.
    #[test]
    fn centimes_gardes() {
        assert_eq!(exact(66, "EUR"), crate::format::money_cents(66, "EUR"));
        assert_eq!(parse_cents(&exact(66, "EUR")), Some(66));
        assert_eq!(parse_cents(&exact(65_000, "EUR")), Some(65_000));
        let rond = exact(65_000, "EUR");
        assert!(!rond.contains(",00") && !rond.contains(".00"));
        assert_eq!(parse_cents(&exact(2_850, "EUR")), Some(2_850));
        assert_eq!(whole(66, "EUR"), whole(100, "EUR"));
    }
}

#[cfg(test)]
mod tests_lecture {
    use super::*;

    #[test]
    fn champ_inconnu_garde_et_fiche_illisible_nommee() {
        let q = Quote {
            id: reelin_core::facturation::doc_id(),
            title: "Affiche".into(),
            ..Default::default()
        };
        let mut v = serde_json::to_value(&q).unwrap();
        v["nouveaute"] = serde_json::json!({"a": 1});
        let (lue, plus) = lire::<Quote>(v.clone()).unwrap();
        assert_eq!(lue, q);
        assert_eq!(plus.keys().collect::<Vec<_>>(), ["nouveaute"]);
        v["lines"] = serde_json::json!("autre forme");
        assert_eq!(lire::<Quote>(v).unwrap_err(), nom(&q));
    }
}
