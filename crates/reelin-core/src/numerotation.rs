//! Numérotation des pièces (décision D-57, A6).
//!
//! Une facture porte un numéro unique, sur une séquence chronologique et continue, sans trou ni
//! doublon (7° du I de l'article 242 nonies A de l'annexe II au CGI). Dans une organisation, le
//! numéro vient d'un compteur du serveur, commun à tous les postes ; l'émission se fait en deux
//! temps pour survivre aux coupures et aux tentatives répétées :
//!
//! 1. [`preparer`] décrit l'émission ([`Emission`], fiche `r.emission`), enregistrée **avant**
//!    de demander le numéro. Elle porte une clé (l'identifiant de la facture) : un serveur qui la
//!    connaît rend toujours le même numéro pour la même clé.
//! 2. Le numéro reçu, [`numeroter`] fixe la facture (numéro, date de l'émission, échéance,
//!    étape « émise ») et [`Emission::avec_numero`] note le numéro sur l'émission.
//!
//! Une émission restée en attente (réseau coupé, app fermée) est reprise telle quelle : même clé,
//! même jour. Une facture dont l'émission est commencée ne se supprime plus ([`supprimable`]).
//! [`manquants`] signale les trous d'une série, en tenant compte des émissions en cours.
//!
//! Rien ici ne lit l'horloge ni le réseau : le jour, l'instant et le numéro viennent de l'appelant.

use crate::facturation::{DocId, Invoice, InvoiceState, Settings, Step, counter_of, number};
use crate::ids::{SpaceId, Timestamp};
use crate::{Fiche, Refus};
use serde::{Deserialize, Serialize};

/// Les pièces numérotées.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Piece {
    Devis,
    Facture,
    Avoir,
    Commande,
}

impl Piece {
    fn prefixe(self) -> &'static str {
        match self {
            Piece::Devis => "devis",
            Piece::Facture => "facture",
            Piece::Avoir => "avoir",
            Piece::Commande => "commande",
        }
    }
    /// La pièce d'une facture : avoir ou facture (acomptes et soldes compris, même série).
    pub fn de(inv: &Invoice) -> Piece {
        if inv.is_credit() {
            Piece::Avoir
        } else {
            Piece::Facture
        }
    }
    /// La suite où la pièce prend son numéro : un avoir est dans celle des factures quand les deux
    /// motifs sont les mêmes, sinon deux pièces porteraient le même numéro.
    pub fn suite(self, s: &Settings) -> Piece {
        match self {
            Piece::Avoir if s.suite_commune() => Piece::Facture,
            p => p,
        }
    }
    /// Le motif de numéro de la pièce dans les réglages (`F-{YYYY}-{####}`…).
    pub fn motif(self, s: &Settings) -> &str {
        match self {
            Piece::Devis => &s.quote_pattern,
            Piece::Facture => &s.invoice_pattern,
            Piece::Avoir => &s.credit_pattern,
            Piece::Commande => MOTIF_COMMANDE,
        }
    }
}

/// Le motif des bons de commande (D-38).
pub const MOTIF_COMMANDE: &str = "BC-{YYYY}-{####}";

/// Le nom du compteur d'une série sur le serveur : `facture-2027`, ou `facture` si le motif ne
/// repart pas chaque année (sans `{YYYY}` ni `{YY}`). Respecte les noms acceptés par Seamline
/// (minuscules, chiffres, `-`).
pub fn compteur(piece: Piece, motif: &str, annee: i32) -> String {
    if motif.contains("{YYYY}") || motif.contains("{YY}") {
        format!("{}-{annee}", piece.prefixe())
    } else {
        piece.prefixe().to_owned()
    }
}

/// Le plus petit numéro que le compteur peut donner : un de plus que le plus haut déjà pris dans
/// la série (numéros faits avant le compteur, ou par un autre outil), au moins 1.
pub fn plancher<'a>(motif: &str, annee: i32, pris: impl IntoIterator<Item = &'a str>) -> i64 {
    let haut = pris
        .into_iter()
        .filter_map(|n| counter_of(motif, annee, n))
        .max()
        .unwrap_or(0);
    i64::from(haut) + 1
}

/// Le tirage d'un numéro de devis ou de commande (D-57, A6) : le compteur à demander au
/// serveur et son plancher. Un devis ou une commande n'a pas d'émission en deux temps : la loi
/// n'impose la suite sans trou qu'aux factures, et un brouillon supprimé laisse un trou admis.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tirage {
    pub motif: String,
    pub annee: i32,
    pub compteur: String,
    pub plancher: i64,
}

impl Tirage {
    /// Le tirage d'une pièce de l'année `annee`, au-dessus des numéros déjà `pris` de la série.
    pub fn de<'a>(
        piece: Piece,
        motif: &str,
        annee: i32,
        pris: impl IntoIterator<Item = &'a str>,
    ) -> Tirage {
        Tirage {
            motif: motif.to_owned(),
            annee,
            compteur: compteur(piece, motif, annee),
            plancher: plancher(motif, annee, pris),
        }
    }

    /// Le numéro écrit avec la valeur `n` rendue par le compteur ; refusé hors des bornes.
    pub fn numero(&self, n: i64) -> Option<String> {
        let n = u32::try_from(n).ok().filter(|n| *n > 0)?;
        Some(number(&self.motif, self.annee, n))
    }
}

/// Une émission de facture commencée (fiche `r.emission`, rangée avec les factures).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Emission {
    /// L'identifiant de la facture, en texte : une émission par facture.
    pub id: String,
    /// L'espace où elle est rangée : celui de la facture.
    pub space: SpaceId,
    pub facture: DocId,
    pub piece: Option<Piece>,
    /// Le compteur du serveur et le plancher demandés.
    pub compteur: String,
    pub plancher: i64,
    /// Le jour de l'émission (jours depuis 1970) : la date de la facture, même si le numéro
    /// arrive plus tard.
    pub jour: i64,
    /// La clé envoyée au serveur avec la demande : la même à chaque tentative.
    pub cle: String,
    /// Le numéro reçu, une fois là.
    pub numero: Option<u32>,
    /// Tentatives faites (pour l'affichage et le diagnostic).
    pub tentatives: u32,
    /// Numéros reçus en trop (émission concurrente de la même facture sur deux postes, avec un
    /// serveur sans clé) : notés pour expliquer le trou qu'ils laissent.
    pub orphelins: Vec<u32>,
    pub cree: i64,
    pub modifie: i64,
}

impl Fiche for Emission {
    const SORTE: &'static str = "r.emission";
    fn id(&self) -> &str {
        &self.id
    }
    fn modifie(&self) -> i64 {
        self.modifie
    }
}

impl Emission {
    /// En attente de son numéro.
    pub fn en_attente(&self) -> bool {
        self.numero.is_none()
    }
    /// Une tentative de plus.
    pub fn tentative(mut self, maintenant: i64) -> Emission {
        self.tentatives += 1;
        self.modifie = maintenant;
        self
    }
    /// Le numéro reçu noté. Un second numéro pour la même émission (serveur sans clé) est gardé
    /// comme orphelin ; le premier reste.
    pub fn avec_numero(mut self, n: u32, maintenant: i64) -> Emission {
        match self.numero {
            None => self.numero = Some(n),
            Some(m) if m != n && !self.orphelins.contains(&n) => self.orphelins.push(n),
            Some(_) => {}
        }
        self.modifie = maintenant;
        self
    }
}

/// Commence l'émission d'une facture brouillon : vérifie qu'elle peut l'être et décrit la
/// demande de numéro. Une émission déjà commencée pour cette facture est rendue telle quelle
/// (reprise après une coupure, double clic, second poste).
pub fn preparer<'a>(
    inv: &Invoice,
    s: &Settings,
    jour: i64,
    maintenant: i64,
    emises: impl IntoIterator<Item = &'a Invoice>,
    en_cours: Option<&Emission>,
) -> Result<Emission, Refus> {
    if inv.issued() {
        return Err(Refus::Champ("La facture est déjà émise.".into()));
    }
    if let Some(e) = en_cours.filter(|e| e.facture == inv.id) {
        return Ok(e.clone());
    }
    if inv.lines.iter().all(|l| l.amount() == 0) {
        return Err(Refus::Champ("La facture n'a pas de montant.".into()));
    }
    let piece = Piece::de(inv);
    let motif = piece.motif(s);
    let annee = s.annee_des_numeros(jour);
    let pris: Vec<&str> = emises
        .into_iter()
        .filter(|i| i.issued() && Piece::de(i).suite(s) == piece.suite(s))
        .map(|i| i.number.as_str())
        .collect();
    Ok(Emission {
        id: inv.id.to_string(),
        space: inv.space,
        facture: inv.id,
        piece: Some(piece),
        compteur: compteur(piece.suite(s), motif, annee),
        plancher: plancher(motif, annee, pris),
        jour,
        cle: inv.id.to_string(),
        numero: None,
        tentatives: 0,
        orphelins: vec![],
        cree: maintenant,
        modifie: maintenant,
    })
}

/// La facture émise : numéro tiré du motif de sa série, date du jour de l'émission, échéance
/// selon les réglages, étape « émise » datée de `instant`.
pub fn numeroter(
    inv: &Invoice,
    s: &Settings,
    e: &Emission,
    n: u32,
    instant: Timestamp,
) -> Result<Invoice, Refus> {
    if e.facture != inv.id {
        return Err(Refus::Introuvable);
    }
    if inv.issued() {
        return Err(Refus::Champ("La facture est déjà émise.".into()));
    }
    let piece = e.piece.unwrap_or_else(|| Piece::de(inv));
    let annee = s.annee_des_numeros(e.jour);
    let mut out = inv.clone();
    out.number = number(piece.motif(s), annee, n);
    out.date = e.jour;
    out.due = inv.echeance(s, e.jour);
    out.steps.push(Step {
        state: InvoiceState::Issued,
        at: instant,
        note: String::new(),
    });
    Ok(out)
}

/// Une facture se supprime seulement si elle n'est pas émise et qu'aucune émission n'est
/// commencée pour elle (son numéro est peut-être déjà donné).
pub fn supprimable(inv: &Invoice, emission: Option<&Emission>) -> bool {
    !inv.issued() && emission.is_none_or(|e| e.facture != inv.id)
}

/// Ctrl+Z ne remet pas en brouillon une facture émise, et ne retire pas une émission
/// commencée : le numéro est donné (`avant` : la fiche telle qu'elle redeviendrait).
pub fn annulable(actuelle: Option<&Invoice>, avant: Option<&Invoice>) -> bool {
    match (actuelle, avant) {
        (Some(a), Some(b)) => !a.issued() || (b.issued() && b.number == a.number),
        (Some(a), None) => !a.issued(),
        (None, _) => true,
    }
}

/// Une facture émise ne change plus (CGI) : ses étapes, ses paiements, l'adresse d'envoi, les
/// achats qu'elle refacture et son PDF rangé une fois, si ; le reste se corrige par un avoir.
pub fn changement_permis(avant: &Invoice, apres: &Invoice) -> bool {
    if !avant.issued() {
        return true;
    }
    let fige = Invoice {
        steps: apres.steps.clone(),
        payments: apres.payments.clone(),
        sent_to: apres.sent_to.clone(),
        rebilled: apres.rebilled.clone(),
        pdf: avant.pdf.clone().or_else(|| apres.pdf.clone()),
        updated: apres.updated,
        ..avant.clone()
    };
    apres.issued() && fige == *apres
}

/// Deux postes ont écrit la même facture : `ici` n'avait pas encore été envoyée quand `recue` est
/// arrivée. La pièce émise l'emporte sur son brouillon, et rien de ce que chacun a noté dessus
/// (étapes, paiements) n'est perdu. Rend `None` quand il n'y a rien à réécrire.
pub fn fusionner(ici: &Invoice, recue: &Invoice) -> Option<Invoice> {
    if !ici.issued() || (recue.issued() && recue.number != ici.number) {
        return None;
    }
    if !recue.issued() {
        return Some(ici.clone());
    }
    let mut f = recue.clone();
    for e in &ici.steps {
        if !f.steps.contains(e) {
            f.steps.push(e.clone());
        }
    }
    f.steps.sort_by_key(|e| e.at);
    for p in &ici.payments {
        let combien = |v: &[crate::facturation::Payment]| v.iter().filter(|x| *x == p).count();
        if combien(&f.payments) < combien(&ici.payments) {
            f.payments.push(p.clone());
        }
    }
    f.payments.sort_by_key(|p| p.day);
    f.pdf = f.pdf.or_else(|| ici.pdf.clone());
    if f.sent_to.is_empty() {
        f.sent_to.clone_from(&ici.sent_to);
    }
    (f != *recue).then_some(f)
}

/// Les numéros qui manquent dans une série, du plus petit pris jusqu'au plus haut, hors ceux
/// d'émissions en cours (déjà demandés, pas encore écrits). Un trou expliqué par un orphelin
/// reste listé : il faut le justifier.
pub fn manquants<'a>(
    motif: &str,
    annee: i32,
    pris: impl IntoIterator<Item = &'a str>,
    en_cours: &[&Emission],
) -> Vec<u32> {
    let mut v: Vec<u32> = pris
        .into_iter()
        .filter_map(|n| counter_of(motif, annee, n))
        .collect();
    v.sort_unstable();
    v.dedup();
    let (Some(&bas), Some(&haut)) = (v.first(), v.last()) else {
        return vec![];
    };
    let attendus: Vec<u32> = en_cours.iter().filter_map(|e| e.numero).collect();
    (bas..=haut)
        .filter(|n| v.binary_search(n).is_err() && !attendus.contains(n))
        .collect()
}

#[cfg(test)]
mod tests {

    #[test]
    fn motifs_de_numero() {
        use crate::facturation::motif_valable;
        assert!(motif_valable("F-{YYYY}-{####}") && motif_valable("{##}/{YY}"));
        for m in ["F-{YYYY}{MM}-{###}", "F-{YYYY}", "F-{###", "{#}-{#}", ""] {
            assert!(!motif_valable(m), "{m}");
        }
    }

    #[test]
    fn facture_emise_figee_et_fusionnee() {
        use crate::facturation::{Payment, Step};
        let etape = |state, at| Step {
            state,
            at,
            note: String::new(),
        };
        let brouillon = Invoice {
            title: "Affiche".into(),
            ..Default::default()
        };
        let emise = Invoice {
            number: "F-1".into(),
            steps: vec![etape(InvoiceState::Issued, 10)],
            ..brouillon.clone()
        };
        let avec = |cents| {
            let mut f = emise.clone();
            f.payments.push(Payment {
                day: 3,
                cents,
                note: String::new(),
            });
            f
        };
        assert!(changement_permis(&brouillon, &emise));
        assert!(changement_permis(&emise, &avec(100)));
        assert!(!changement_permis(&emise, &brouillon));
        let titre = Invoice {
            title: "Autre".into(),
            ..emise.clone()
        };
        assert!(!changement_permis(&emise, &titre));
        // Un PDF rangé ne se remplace pas.
        let pdf = |n: &str| Invoice {
            pdf: Some((n.into(), "f.pdf".into())),
            ..emise.clone()
        };
        assert!(changement_permis(&emise, &pdf("a")));
        assert!(!changement_permis(&pdf("a"), &pdf("b")));
        // Deux paiements notés chacun de son côté : les deux restent, une seule fois.
        let f = fusionner(&avec(100), &avec(250)).unwrap();
        assert_eq!(f.paid(), 350);
        assert_eq!(fusionner(&avec(100), &f), None);
        // Le brouillon d'un collègue n'efface pas l'émission.
        assert_eq!(fusionner(&emise, &brouillon), Some(emise.clone()));
        assert_eq!(fusionner(&brouillon, &emise), None);
    }

    #[test]
    fn numeros_par_exercice_et_suite_commune() {
        let jour = |a, m| crate::jours::days_from_ymd(a, m, 5).unwrap();
        let s = Settings {
            invoice_pattern: "{YY}{####}".into(),
            credit_pattern: "{YY}{####}".into(),
            annee_debut: 11,
            ..Default::default()
        };
        assert_eq!(s.annee_des_numeros(jour(2026, 11)), 2026);
        assert_eq!(s.annee_des_numeros(jour(2027, 10)), 2026);
        assert_eq!(s.annee_des_numeros(jour(2027, 11)), 2027);
        assert_eq!(Settings::default().annee_des_numeros(jour(2027, 1)), 2027);
        // En janvier 2027, la suite de novembre 2026 continue, avoirs compris.
        let avant = [
            facture(1, "260009", true, false),
            facture(2, "260010", true, true),
        ];
        let f = facture(3, "", false, false);
        let e = preparer(&f, &s, jour(2027, 1), 1, avant.iter(), None).unwrap();
        assert_eq!((e.compteur.as_str(), e.plancher), ("facture-2026", 11));
        assert_eq!(numeroter(&f, &s, &e, 11, 2).unwrap().number, "260011");
        let a = facture(4, "", false, true);
        let e = preparer(&a, &s, jour(2027, 1), 1, avant.iter(), None).unwrap();
        assert_eq!((e.compteur.as_str(), e.plancher), ("facture-2026", 11));
    }

    #[test]
    fn tirage_des_devis_et_commandes() {
        let jour = crate::jours::days_from_ymd(2027, 3, 4).unwrap();
        let t = Tirage::de(
            Piece::Devis,
            "D-{YYYY}-{###}",
            2027,
            ["D-2027-007", "D-2026-120"],
        );
        assert_eq!((t.compteur.as_str(), t.plancher), ("devis-2027", 8));
        assert_eq!(t.numero(8).as_deref(), Some("D-2027-008"));
        assert_eq!(t.numero(0), None);
        assert_eq!(t.numero(-3), None);
        let c = Tirage::de(Piece::Commande, MOTIF_COMMANDE, 2027, ["BC-2027-0002"]);
        assert_eq!((c.compteur.as_str(), c.plancher), ("commande-2027", 3));
        assert_eq!(c.numero(3).as_deref(), Some("BC-2027-0003"));
        // Le motif des commandes donne le même numéro que la règle d'avant.
        let avant = crate::commandes::prochain_numero(&[], jour);
        assert_eq!(c.numero(1).as_deref(), Some(avant.as_str()));
    }
    use super::*;
    use crate::facturation::{InvoiceKind, Line, LineKind, Unit};
    use uuid::Uuid;

    fn facture(id: u128, numero: &str, emise: bool, avoir: bool) -> Invoice {
        Invoice {
            id: Uuid::from_u128(id),
            number: numero.into(),
            kind: if avoir {
                InvoiceKind::Credit(Uuid::from_u128(1))
            } else {
                InvoiceKind::Full
            },
            lines: vec![Line {
                kind: LineKind::Text,
                unit: Unit::Flat,
                qty: 1000,
                price: 10_000,
                vat: 2000,
                ..Default::default()
            }],
            steps: if emise {
                vec![Step {
                    state: InvoiceState::Issued,
                    ..Default::default()
                }]
            } else {
                vec![]
            },
            ..Default::default()
        }
    }

    fn jour(y: i64, m: u32, d: u32) -> i64 {
        crate::jours::days_from_ymd(y, m, d).unwrap()
    }

    #[test]
    fn compteurs_et_planchers() {
        assert_eq!(
            compteur(Piece::Facture, "F-{YYYY}-{####}", 2027),
            "facture-2027"
        );
        assert_eq!(compteur(Piece::Avoir, "A-{YY}{###}", 2027), "avoir-2027");
        assert_eq!(compteur(Piece::Devis, "D-{###}", 2027), "devis");
        assert!(
            compteur(Piece::Commande, MOTIF_COMMANDE, 2027)
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        );
        assert_eq!(
            plancher("F-{YYYY}-{####}", 2027, ["F-2027-0012", "F-2026-0040", "x"]),
            13
        );
        assert_eq!(plancher("F-{YYYY}-{####}", 2027, []), 1);
    }

    #[test]
    fn emission_en_deux_temps() {
        let s = Settings::default();
        let j = jour(2027, 3, 31);
        let anciennes = [
            facture(2, "F-2027-0007", true, false),
            facture(3, "A-2027-002", true, true),
            facture(4, "F-2027-0099", false, false),
        ];
        let brouillon = facture(10, "", false, false);
        let e = preparer(&brouillon, &s, j, 100, anciennes.iter(), None).unwrap();
        assert_eq!(
            (e.compteur.as_str(), e.plancher, e.jour, e.cle.as_str()),
            ("facture-2027", 8, j, brouillon.id.to_string().as_str())
        );
        assert!(e.en_attente());
        // Reprise : la même émission, même si le jour a changé (le numéro arrive le lendemain).
        let e2 = preparer(&brouillon, &s, j + 1, 200, anciennes.iter(), Some(&e)).unwrap();
        assert_eq!(e2, e);
        let e = e.tentative(150).avec_numero(8, 160);
        let emise = numeroter(&brouillon, &s, &e, 8, 170).unwrap();
        assert_eq!(
            (emise.number.as_str(), emise.date, emise.due),
            ("F-2027-0008", j, j + 30)
        );
        assert_eq!(emise.state(), InvoiceState::Issued);
        // Déjà émise : refusée, ni renumérotée ni réémise.
        assert!(numeroter(&emise, &s, &e, 9, 180).is_err());
        assert!(preparer(&emise, &s, j, 190, anciennes.iter(), Some(&e)).is_err());
        // Un second numéro pour la même émission : orphelin, le premier reste.
        let e = e
            .avec_numero(9, 200)
            .avec_numero(9, 201)
            .avec_numero(8, 202);
        assert_eq!((e.numero, e.orphelins.clone()), (Some(8), vec![9]));
    }

    #[test]
    fn avoirs_dans_leur_serie_et_sans_montant() {
        let s = Settings::default();
        let j = jour(2027, 1, 2);
        let avoir = facture(11, "", false, true);
        let e = preparer(
            &avoir,
            &s,
            j,
            1,
            [facture(3, "A-2027-002", true, true)].iter(),
            None,
        )
        .unwrap();
        assert_eq!((e.compteur.as_str(), e.plancher), ("avoir-2027", 3));
        assert_eq!(
            numeroter(&avoir, &s, &e, 3, 2).unwrap().number,
            "A-2027-003"
        );
        let mut vide = facture(12, "", false, false);
        vide.lines.clear();
        assert!(preparer(&vide, &s, j, 1, [].iter(), None).is_err());
        assert!(numeroter(&vide, &s, &e, 3, 2).is_err(), "autre facture");
    }

    #[test]
    fn suppression_et_trous() {
        let brouillon = facture(10, "", false, false);
        let e = Emission {
            facture: brouillon.id,
            ..Default::default()
        };
        assert!(supprimable(&brouillon, None));
        assert!(!supprimable(&brouillon, Some(&e)));
        assert!(!supprimable(&facture(2, "F-2027-0001", true, false), None));
        let autre = Emission {
            facture: Uuid::from_u128(99),
            numero: Some(4),
            ..Default::default()
        };
        assert!(supprimable(&brouillon, Some(&autre)));
        let pris = [
            "F-2027-0001",
            "F-2027-0002",
            "F-2027-0005",
            "F-2027-0003",
            "F-2026-0004",
        ];
        assert_eq!(manquants("F-{YYYY}-{####}", 2027, pris, &[]), vec![4]);
        assert_eq!(
            manquants("F-{YYYY}-{####}", 2027, pris, &[&autre]),
            Vec::<u32>::new()
        );
        assert!(manquants("F-{YYYY}-{####}", 2027, [], &[]).is_empty());
    }

    #[test]
    fn une_facture_emise_ne_revient_pas_en_brouillon() {
        let brouillon = facture(10, "", false, false);
        let emise = facture(10, "F-2027-0001", true, false);
        let payee = Invoice {
            payments: vec![Default::default()],
            ..emise.clone()
        };
        assert!(annulable(Some(&brouillon), None));
        assert!(annulable(Some(&brouillon), Some(&brouillon)));
        assert!(!annulable(Some(&emise), Some(&brouillon)));
        assert!(!annulable(Some(&emise), None));
        assert!(
            annulable(Some(&payee), Some(&emise)),
            "un paiement s'annule"
        );
        assert!(annulable(None, Some(&brouillon)));
    }

    #[test]
    fn format_de_la_fiche() {
        let e = Emission {
            id: "f".into(),
            space: SpaceId(Uuid::from_u128(1)),
            facture: Uuid::from_u128(5),
            piece: Some(Piece::Avoir),
            compteur: "avoir-2027".into(),
            plancher: 3,
            jour: 20_000,
            cle: "f".into(),
            numero: Some(3),
            tentatives: 2,
            orphelins: vec![4],
            cree: 1,
            modifie: 2,
        };
        let v = serde_json::to_value(&e).unwrap();
        let attendu: serde_json::Value = serde_json::from_str(r#"{"cle":"f","compteur":"avoir-2027","cree":1,"facture":"00000000-0000-0000-0000-000000000005","id":"f","jour":20000,"modifie":2,"numero":3,"orphelins":[4],"piece":"avoir","plancher":3,"space":"00000000-0000-0000-0000-000000000001","tentatives":2}"#).unwrap();
        assert_eq!(v, attendu);
        assert_eq!(serde_json::from_value::<Emission>(v).unwrap(), e);
        assert!(serde_json::from_str::<Emission>("{}").unwrap().en_attente());
    }
}
