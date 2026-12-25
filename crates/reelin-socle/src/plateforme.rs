//! La liaison avec une plateforme agréée de facturation électronique : confier une facture,
//! suivre ses statuts, relever les factures reçues. Les règles (jamais deux envois, statuts,
//! contrôle) sont dans `reelin_core::electronique` ; ici, les échanges et leur rythme.
//!
//! Aucune vraie plateforme n'est encore reliée : [`Plateforme`] dit ce qu'une connexion devra
//! faire. Le bac à sable en simule une ([`Simulee`]), qui ne transmet rien à personne.

use crate::app::{Session, SocleApp};
use crate::billing as b;
use crate::billing::{VersCleis, VersReelin};
use crate::screens::bill_docs as docs;
use gpui_kit::{AppContext, Context};
use reelin_core::archive::empreinte;
use reelin_core::electronique::{
    self as el, Action, Envoi, Etape, Evenement, Origine, Recue, Reponse, Statut, Tri,
};
use reelin_core::facturation::{
    DocId, Invoice, InvoiceKind, InvoiceState, Line, LineKind, Operation, Party, Regime, Settings,
    Step, doc_id,
};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

/// Une facture reçue, telle que la plateforme la donne.
pub struct Arrivee {
    /// Son identifiant sur la plateforme : relevée deux fois, elle n'arrive qu'une fois.
    pub flux: String,
    pub nom: String,
    pub fichier: Vec<u8>,
}

/// Ce que Reelin demande à une plateforme agréée. Les appels bloquent : ils sont faits hors de
/// l'interface.
pub trait Plateforme: Send + Sync {
    /// Confie un Factur-X. `cle` identifie la facture : la même clé ne crée jamais deux flux.
    fn deposer(&self, cle: &str, nom: &str, fichier: &[u8]) -> Reponse;
    /// Cherche un dépôt par sa clé, quand la réponse s'est perdue.
    fn chercher(&self, cle: &str) -> Reponse;
    /// Tous les statuts d'un flux, du plus ancien au plus récent.
    fn statuts(&self, flux: &str) -> Result<Vec<Evenement>, String>;
    /// Transmet un statut posé par nous (encaissée, refusée).
    fn declarer(&self, flux: &str, e: &Evenement) -> Result<(), String>;
    fn recues(&self) -> Result<Vec<Arrivee>, String>;
}

/// Le nom de la plateforme reliée à l'organisation ouverte.
pub fn nom(s: &Session) -> Option<&'static str> {
    s.essai.then_some("Plateforme simulée")
}

fn reliee(s: &Session) -> Option<Arc<dyn Plateforme>> {
    nom(s)?;
    Some(Arc::new(Simulee {
        issue: s.billing.ui.issue,
        a_facturer: a_facturer(s),
    }))
}

// ------------------------------------------------------------------ la plateforme simulée

/// Ce qui arrive à la prochaine facture confiée, dans le bac à sable.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Issue {
    #[default]
    Approuvee,
    Refusee,
    Rejetee,
    /// La facture arrive, mais la réponse se perd.
    Coupure,
}

impl Issue {
    pub const TOUTES: [Issue; 4] = [
        Issue::Approuvee,
        Issue::Refusee,
        Issue::Rejetee,
        Issue::Coupure,
    ];
    pub fn libelle(self) -> &'static str {
        match self {
            Issue::Approuvee => "Approuvée",
            Issue::Refusee => "Refusée",
            Issue::Rejetee => "Rejetée",
            Issue::Coupure => "Coupure",
        }
    }
    /// Les statuts, et combien de secondes après le dépôt.
    fn parcours(self) -> &'static [(i64, Statut, &'static str)] {
        match self {
            Issue::Approuvee | Issue::Coupure => &[
                (0, Statut::DEPOSEE, ""),
                (3, Statut::RECUE, ""),
                (6, Statut::MISE_A_DISPOSITION, ""),
                (9, Statut::PRISE_EN_CHARGE, ""),
                (15, Statut::APPROUVEE, ""),
            ],
            Issue::Refusee => &[
                (0, Statut::DEPOSEE, ""),
                (3, Statut::RECUE, ""),
                (6, Statut::MISE_A_DISPOSITION, ""),
                (12, Statut::REFUSEE, "TVA erronée"),
            ],
            Issue::Rejetee => &[
                (0, Statut::DEPOSEE, ""),
                (6, Statut::REJETEE, "Destinataire absent de l'annuaire"),
            ],
        }
    }
}

struct Simulee {
    issue: Issue,
    /// Les factures que des fournisseurs fictifs envoient.
    a_facturer: Vec<(String, Settings, Invoice)>,
}

/// Les dépôts de cette ouverture de l'app : clé de la facture, flux.
fn depots() -> std::sync::MutexGuard<'static, HashMap<String, String>> {
    static DEPOTS: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
    DEPOTS
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

impl Plateforme for Simulee {
    fn deposer(&self, cle: &str, _: &str, fichier: &[u8]) -> Reponse {
        if crate::bill_pdf::factur_x_of(fichier).is_none() {
            return Reponse::Refus("Le fichier n'est pas un Factur-X".into());
        }
        // Le flux dit tout de lui : ses statuts se retrouvent après avoir fermé l'app.
        let n = Issue::TOUTES
            .iter()
            .position(|i| *i == self.issue)
            .unwrap_or(0);
        let flux = depots()
            .entry(cle.to_owned())
            .or_insert_with(|| format!("essai-{}-{n}", cleis_core::now()))
            .clone();
        if self.issue == Issue::Coupure {
            return Reponse::Coupure("Connexion interrompue (simulée)".into());
        }
        Reponse::Prise(flux)
    }
    fn chercher(&self, cle: &str) -> Reponse {
        match depots().get(cle) {
            Some(f) => Reponse::Prise(f.clone()),
            None => Reponse::Inconnue,
        }
    }
    fn statuts(&self, flux: &str) -> Result<Vec<Evenement>, String> {
        let lu = (|| {
            let (debut, n) = flux.strip_prefix("essai-")?.split_once('-')?;
            Some((
                debut.parse::<i64>().ok()?,
                Issue::TOUTES.get(n.parse::<usize>().ok()?)?,
            ))
        })();
        let (debut, issue) = lu.ok_or("Flux inconnu")?;
        Ok(issue
            .parcours()
            .iter()
            .filter(|(apres, ..)| debut + apres <= cleis_core::now())
            .map(|(apres, statut, motif)| Evenement {
                statut: *statut,
                quand: debut + apres,
                motif: (*motif).to_owned(),
                ..Default::default()
            })
            .collect())
    }
    fn declarer(&self, _: &str, _: &Evenement) -> Result<(), String> {
        Ok(())
    }
    fn recues(&self) -> Result<Vec<Arrivee>, String> {
        let _lang = crate::i18n::scoped("fr");
        Ok(self
            .a_facturer
            .iter()
            .map(|(flux, st, inv)| {
                let pdf = docs::Piece {
                    titre: "Facture · ESSAI".into(),
                    numero: &inv.number,
                    date: b::full_day(inv.date),
                    quand: format!("Échéance le {}", b::full_day(inv.due)),
                    societe: st,
                    tiers: &inv.client,
                    tiers_titre: "Client",
                    lignes: &inv.lines,
                    notes: "",
                    mentions: vec!["Document d'essai, sans valeur".into()],
                    en_tete: None,
                    remise: 0,
                    objet: "",
                    introduction: "",
                }
                .pdf(Some((inv, st, None, "")));
                Arrivee {
                    flux: flux.clone(),
                    nom: format!("{}.pdf", inv.number),
                    fichier: pdf,
                }
            })
            .collect())
    }
}

/// Des factures fictives de fournisseurs : une par commande en cours, une d'un inconnu, et une
/// qui répète un achat déjà saisi.
fn a_facturer(s: &Session) -> Vec<(String, Settings, Invoice)> {
    let nous = b::settings(s);
    let jour = crate::screens::commun::today();
    let facture = |flux: String,
                   vendeur: Party,
                   numero: String,
                   date: i64,
                   objet: &str,
                   (ht, tva): (i64, u32),
                   bc: &str| {
        let siren = if vendeur.siren.is_empty() {
            "900 990 003".to_owned()
        } else {
            vendeur.siren.clone()
        };
        let st = Settings {
            legal_name: vendeur.shown_name().to_owned(),
            vat_number: el::tva_de(&siren).unwrap_or_default(),
            siren,
            address: if vendeur.address.is_empty() {
                "1 rue de l'Exemple, 75001 Paris".into()
            } else {
                vendeur.address.clone()
            },
            regime: if tva == 0 {
                Regime::Franchise
            } else {
                Regime::Standard
            },
            doc_language: "fr".into(),
            ..Default::default()
        };
        let inv = Invoice {
            id: doc_id(),
            number: numero,
            date,
            due: date + 30,
            client: Party {
                name: nous.legal_name.clone(),
                legal_name: nous.legal_name.clone(),
                siren: nous.siren.clone(),
                vat_number: nous.vat_number.clone(),
                address: nous.address.clone(),
                purchase_order: bc.to_owned(),
                ..Default::default()
            },
            lines: vec![Line {
                kind: LineKind::Text,
                description: objet.to_owned(),
                qty: 1000,
                price: ht,
                vat: tva,
                ..Default::default()
            }],
            kind: InvoiceKind::default(),
            operation: Operation::Services,
            steps: vec![Step {
                state: InvoiceState::Issued,
                ..Default::default()
            }],
            ..Default::default()
        };
        (flux, st, inv)
    };
    let mut v = vec![];
    for c in b::commandes(s) {
        if c.statut.engagee() && c.achat.is_none() && c.ht > 0 {
            let vendeur = Party {
                name: c.fournisseur_nom.clone(),
                ..b::party_of(s, c.fournisseur.c())
            };
            let numero = format!("F-{}", c.numero.trim_start_matches("BC-"));
            v.push(facture(
                format!("essai-recue-{}", c.id),
                vendeur,
                numero,
                jour,
                &c.objet,
                (c.ht, c.tva),
                &c.numero,
            ));
        }
    }
    v.push(facture(
        "essai-recue-inconnu".into(),
        Party {
            name: "Fournisseur Exemple SARL".into(),
            ..Default::default()
        },
        "FX-0118".into(),
        jour - 1,
        "Location de matériel",
        (14_800, 2000),
        "",
    ));
    if let Some(p) = b::purchases(s)
        .into_iter()
        .filter(|p| p.excl > 0 && !p.number.is_empty() && !p.supplier_name.is_empty())
        .min_by(|a, b| a.number.cmp(&b.number))
    {
        let vendeur = Party {
            name: p.supplier_name.clone(),
            ..b::party_of(s, p.supplier.c())
        };
        let taux = if p.vat == 0 { 0 } else { 2000 };
        v.push(facture(
            format!("essai-recue-{}", p.id),
            vendeur,
            p.number.clone(),
            p.date,
            &p.description,
            (p.excl, taux),
            "",
        ));
    }
    v
}

// ------------------------------------------------------------------ les échanges

/// Un échange à faire hors de l'interface.
enum Tache {
    Deposer {
        facture: DocId,
        nom: String,
        fichier: Vec<u8>,
    },
    Chercher(DocId),
    Statuts(DocId, String),
    /// Un statut posé par nous, sur une facture envoyée ou reçue (son identifiant).
    Declarer(String, String, Evenement),
}

enum Fait {
    Reponse(DocId, Reponse),
    Statuts(DocId, Vec<Evenement>),
    Declare(String, Evenement),
    Rien,
}

impl Tache {
    fn faire(self, p: &dyn Plateforme) -> Fait {
        match self {
            Tache::Deposer {
                facture,
                nom,
                fichier,
            } => Fait::Reponse(facture, p.deposer(&facture.to_string(), &nom, &fichier)),
            Tache::Chercher(f) => Fait::Reponse(f, p.chercher(&f.to_string())),
            Tache::Statuts(f, flux) => match p.statuts(&flux) {
                Ok(v) => Fait::Statuts(f, v),
                // Redemandés au tour suivant.
                Err(_) => Fait::Rien,
            },
            Tache::Declarer(id, flux, e) => match p.declarer(&flux, &e) {
                Ok(()) => Fait::Declare(id, e),
                Err(_) => Fait::Rien,
            },
        }
    }
}

/// Le rythme du suivi : serré tant qu'il se passe quelque chose, puis de plus en plus lent.
const PAUSE_COURTE: Duration = Duration::from_secs(3);
const PAUSE_LONGUE: Duration = Duration::from_secs(600);

/// Prépare ce qui est à échanger maintenant. Un envoi est noté parti **avant** son départ.
fn preparer(s: &mut Session) -> Vec<Tache> {
    let maintenant = cleis_core::now();
    let mut v = vec![];
    let envois: Vec<Envoi> = b::envois(s)
        .into_iter()
        .filter(|e| !e.plateforme.is_empty())
        .cloned()
        .collect();
    for mut e in envois {
        match e.action(maintenant) {
            Some(Action::Deposer) => {
                let Some((nom, fichier)) = docs::pdf_of(s, e.facture) else {
                    continue;
                };
                e.partir(empreinte(&fichier), maintenant);
                let facture = e.facture;
                if b::write(s, e).is_ok() {
                    v.push(Tache::Deposer {
                        facture,
                        nom,
                        fichier,
                    });
                }
            }
            Some(Action::Chercher) => v.push(Tache::Chercher(e.facture)),
            None => {
                let poses = e.historique.iter().filter(|x| x.a_transmettre);
                v.extend(poses.map(|x| Tache::Declarer(e.id.clone(), e.flux.clone(), x.clone())));
                if e.suivi() {
                    v.push(Tache::Statuts(e.facture, e.flux));
                }
            }
        }
    }
    for r in b::recues(s) {
        for x in r.historique.iter().filter(|x| x.a_transmettre) {
            v.push(Tache::Declarer(r.id.clone(), r.flux.clone(), x.clone()));
        }
    }
    v
}

/// Reporte le résultat d'un échange ; rend vrai s'il a changé quelque chose, et ce qu'il y a à
/// dire à la personne.
fn reporter(s: &mut Session, f: Fait) -> Result<(bool, Option<String>), String> {
    let transmis = |h: &mut Vec<Evenement>, e: &Evenement| {
        h.iter_mut()
            .filter(|x| x.statut == e.statut && x.quand == e.quand)
            .for_each(|x| x.a_transmettre = false)
    };
    match f {
        Fait::Rien => Ok((false, None)),
        Fait::Reponse(id, r) => {
            let Some(mut e) = b::envoi(s, id).cloned() else {
                return Ok((false, None));
            };
            e.repondre(r, cleis_core::now());
            let numero = b::invoice(s, id)
                .map(|i| i.number.clone())
                .unwrap_or_default();
            let dit = match e.etape {
                Etape::Bloque => Some(format!("{numero} : envoi bloqué, {}", e.erreur)),
                Etape::Confie => Some(format!("{numero} : confiée à la plateforme")),
                _ => None,
            };
            b::write(s, e)?;
            Ok((true, dit))
        }
        Fait::Statuts(id, v) => {
            let (Some(mut e), Some(mut inv)) =
                (b::envoi(s, id).cloned(), b::invoice(s, id).cloned())
            else {
                return Ok((false, None));
            };
            let (mut change, mut avance, mut dit) = (false, false, None);
            for x in v {
                if e.noter(x.clone()) {
                    change = true;
                    avance |= el::reporter(&mut inv, &x);
                    if x.statut.echec() {
                        dit = Some(format!(
                            "{} : {} ({})",
                            inv.number,
                            x.statut.libelle().to_lowercase(),
                            x.motif
                        ));
                    }
                }
            }
            if avance {
                b::write(s, inv)?;
            }
            if change {
                b::write(s, e)?;
            }
            Ok((change, dit))
        }
        Fait::Declare(id, x) => {
            if let Some(mut e) = b::envois(s).into_iter().find(|e| e.id == id).cloned() {
                transmis(&mut e.historique, &x);
                b::write(s, e)?;
            } else if let Some(mut r) = b::recues(s).into_iter().find(|r| r.id == id).cloned() {
                transmis(&mut r.historique, &x);
                b::write(s, r)?;
            }
            Ok((true, None))
        }
    }
}

/// L'attente avant le tour suivant : le prochain essai prévu s'il est plus proche.
fn pause_suivante(s: &Session, pause: Duration) -> Duration {
    let maintenant = cleis_core::now();
    b::envois(s)
        .into_iter()
        .filter(|e| !e.plateforme.is_empty() && matches!(e.etape, Etape::Attente | Etape::Demande))
        .map(|e| Duration::from_secs((e.prochain - maintenant).clamp(1, 600) as u64))
        .fold(pause, Duration::min)
}

impl SocleApp {
    /// Lance (ou relance tout de suite) le suivi de la plateforme : envois en attente, statuts.
    pub fn bill_suivre(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        if nom(s).is_none() || b::space(s).is_none() {
            return;
        }
        s.billing.suivi += 1;
        let tour = s.billing.suivi;
        self.bill_tour(tour, PAUSE_COURTE, cx);
    }

    fn bill_tour(&mut self, tour: u64, pause: Duration, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        if s.billing.suivi != tour {
            return;
        }
        // Un PDF rangé, encore sur le serveur : lu avant de partir.
        let maintenant = cleis_core::now();
        let a_lire = b::envois(s).into_iter().find_map(|e| {
            (!e.plateforme.is_empty()
                && matches!(e.action(maintenant), Some(Action::Deposer))
                && !docs::pdf_absent(s, e.facture).is_empty())
            .then_some(e.facture)
        });
        if let Some(id) = a_lire {
            self.bill_pdf_a_lire(id, cx, move |app, cx| app.bill_tour(tour, pause, cx));
            return;
        }
        let taches = preparer(s);
        let reste = b::envois(s).into_iter().any(|e| {
            !e.plateforme.is_empty() && matches!(e.etape, Etape::Attente | Etape::Demande)
        });
        let Some(p) = reliee(s).filter(|_| reste || !taches.is_empty()) else {
            // Plus rien à suivre : la prochaine action ou la prochaine ouverture relance.
            s.billing.suivi = 0;
            return;
        };
        let faits = cx.background_spawn(async move {
            taches.into_iter().map(|t| t.faire(&*p)).collect::<Vec<_>>()
        });
        cx.spawn(async move |this, cx| {
            let faits = faits.await;
            let suite = this.update(cx, |app, cx| app.bill_reporter(tour, faits, pause, cx));
            let Ok(Some(pause)) = suite else { return };
            cx.background_executor().timer(pause).await;
            this.update(cx, |app, cx| app.bill_tour(tour, pause, cx))
                .ok();
        })
        .detach();
    }

    /// Écrit les réponses ; rend l'attente avant le tour suivant.
    fn bill_reporter(
        &mut self,
        tour: u64,
        faits: Vec<Fait>,
        pause: Duration,
        cx: &mut Context<Self>,
    ) -> Option<Duration> {
        let s = self.session()?;
        let (mut change, mut dits) = (false, vec![]);
        for f in faits {
            match reporter(s, f) {
                Ok((c, d)) => {
                    change |= c;
                    dits.extend(d);
                }
                Err(e) => dits.push(e),
            }
        }
        let pause = if change {
            PAUSE_COURTE
        } else {
            (pause * 2).min(PAUSE_LONGUE)
        };
        let suite = (s.billing.suivi == tour).then(|| pause_suivante(s, pause));
        if change {
            self.billing_saved(cx);
        }
        if let Some(d) = dits.pop() {
            self.toast(d, cx);
        }
        suite
    }

    /// Confie une facture émise à la plateforme, contrôlée d'abord ; déjà confiée, rien ne part.
    pub fn bill_confier(&mut self, id: DocId, cx: &mut Context<Self>) {
        self.billing_do(cx, |s| {
            let (Some(p), Some(inv)) = (nom(s), b::invoice(s, id)) else {
                return Ok(());
            };
            if b::envoi(s, id).is_some() {
                return Ok(());
            }
            if el::circuit(inv) == el::Circuit::Declaration {
                return Err("Ce client ne reçoit pas de facture électronique".into());
            }
            let points = el::controler(inv, &b::settings(s), docs::corrigee(s, inv), s.essai);
            if let Some(p) = points.into_iter().find(|p| p.bloquant) {
                return Err(p.texte);
            }
            let e = Envoi::nouveau(inv, p, cleis_core::now());
            b::write(s, e)
        });
        self.bill_suivre(cx);
    }

    /// Un envoi bloqué ou en attente, repris maintenant.
    pub fn bill_reessayer(&mut self, id: DocId, cx: &mut Context<Self>) {
        self.billing_do(cx, |s| {
            let Some(mut e) = b::envoi(s, id).cloned() else {
                return Ok(());
            };
            e.relancer(cleis_core::now());
            b::write(s, e)
        });
        self.bill_suivre(cx);
    }

    /// Pose un statut sur une facture envoyée : l'encaissement déclaré à la plateforme, ou, sans
    /// plateforme, un statut lu dans une autre application.
    pub fn bill_noter_statut(
        &mut self,
        id: DocId,
        statut: Statut,
        motif: String,
        cx: &mut Context<Self>,
    ) {
        self.billing_do(cx, |s| {
            let Some(mut inv) = b::invoice(s, id).cloned() else {
                return Ok(());
            };
            let mut e = b::envoi(s, id)
                .cloned()
                .unwrap_or_else(|| Envoi::nouveau(&inv, "", cleis_core::now()));
            let par_plateforme = !e.plateforme.is_empty();
            let montant = (statut == Statut::ENCAISSEE)
                .then(|| el::encaissement_a_declarer(&e, &inv))
                .flatten();
            if par_plateforme && montant.is_none() {
                return Ok(());
            }
            let lu_sur = if par_plateforme {
                String::new()
            } else {
                let st = b::settings(s);
                reelin_core::plateformes::nom(&st)
                    .unwrap_or_default()
                    .to_owned()
            };
            let x = Evenement {
                statut,
                lu_sur,
                quand: cleis_core::now(),
                motif: motif.trim().to_owned(),
                origine: if par_plateforme {
                    Origine::Reelin
                } else {
                    Origine::Main
                },
                montant,
                a_transmettre: par_plateforme,
            };
            if !e.noter(x.clone()) {
                return Ok(());
            }
            if par_plateforme {
                return b::write(s, e);
            }
            let quoi = format!("{} · {}", inv.number, statut.libelle());
            let avance = el::reporter(&mut inv, &x);
            b::save_all(
                s,
                |s, ws| {
                    if avance {
                        b::also(s, ws, inv)?;
                    }
                    b::also(s, ws, e)
                },
                &quoi,
            )
        });
        self.bill_suivre(cx);
    }

    // ---- factures reçues

    /// Demande à la plateforme les factures arrivées depuis la dernière fois.
    pub fn bill_relever(&mut self, cx: &mut Context<Self>) {
        let Some(p) = self.session().and_then(|s| reliee(s)) else {
            return;
        };
        let lues = cx.background_spawn(async move {
            p.recues().map(|v| {
                v.into_iter()
                    .map(|a| {
                        let lue = lire(&a.fichier);
                        (a, lue)
                    })
                    .collect::<Vec<_>>()
            })
        });
        cx.spawn(async move |this, cx| {
            let r = lues.await;
            this.update(cx, |app, cx| match r {
                Ok(v) => {
                    let mut n = 0;
                    app.billing_do(cx, |s| {
                        for (a, lue) in v {
                            // Illisible : elle se montre quand même, pour être ouverte.
                            let lue = lue.unwrap_or_else(|_| el::Lue {
                                vendeur: format!("Illisible : {}", a.nom),
                                ..Default::default()
                            });
                            let r = recevoir(s, &a.flux, &a.nom, &a.fichier, lue)?;
                            if let Some(r) = r {
                                b::write(s, r)?;
                                n += 1;
                            }
                        }
                        Ok(())
                    });
                    app.toast(
                        match n {
                            0 => "Aucune nouvelle facture".to_owned(),
                            1 => "1 facture reçue".to_owned(),
                            n => format!("{n} factures reçues"),
                        },
                        cx,
                    );
                }
                Err(e) => app.toast(e, cx),
            })
            .ok();
        })
        .detach();
    }

    /// Dépose des factures reçues hors de Reelin : Factur-X, ou son XML.
    pub fn bill_deposer_recues(&mut self, paths: Vec<std::path::PathBuf>, cx: &mut Context<Self>) {
        for path in paths {
            let nom = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            self.billing_do(cx, |s| {
                let octets = crate::pieces::lire(&path).map_err(|e| format!("{nom} : {e}"))?;
                let lue = lire(&octets).map_err(|e| format!("{nom} : {e}"))?;
                let r = recevoir(s, "", &nom, &octets, lue)?
                    .ok_or_else(|| format!("{nom} est déjà là"))?;
                s.billing.ui.recue = r.id.parse().ok();
                b::save(s, r, &format!("Facture reçue {nom}"))
            });
        }
    }

    /// Accepte une facture reçue : elle devient un achat approuvé, sur le dossier choisi, et la
    /// commande qu'elle solde passe facturée. Un seul Ctrl+Z.
    pub fn bill_accepter_recue(&mut self, id: DocId, cx: &mut Context<Self>) {
        self.billing_do(cx, |s| {
            let Some(mut r) = b::recue(s, id).cloned() else {
                return Ok(());
            };
            if r.tri != Tri::AVerifier {
                return Ok(());
            }
            if r.lue.numero.is_empty() {
                return Err("Facture illisible : saisissez l'achat à la main".into());
            }
            let commande = commande_choisie(s, &r).cloned();
            let mut p = r.en_achat(doc_id(), cleis_core::now());
            docs::reconnaitre_fournisseur(s, &mut p);
            p.project = match &commande {
                Some(c) => c.projet,
                None => s.billing.ui.recue_dossier.get(&id).copied().flatten().r(),
            };
            if p.supplier.is_none() {
                p.supplier = commande.as_ref().and_then(|c| c.fournisseur);
            }
            r.tri = Tri::Acceptee;
            r.achat = Some(p.id);
            let quoi = format!("Facture reçue {}", r.lue.numero);
            b::save_all(
                s,
                |s, ws| {
                    if let Some(mut c) = commande {
                        c.achat = Some(p.id);
                        c.statut = crate::commandes::Statut::Facturee;
                        b::also(s, ws, c)?;
                    }
                    b::also(s, ws, p)?;
                    b::also(s, ws, r)
                },
                &quoi,
            )
        });
    }

    /// Refuse une facture reçue. Venue de la plateforme, le refus y repart et ne se reprend pas.
    pub fn bill_refuser_recue(&mut self, id: DocId, motif: String, cx: &mut Context<Self>) {
        let mut par_plateforme = false;
        let mut fait = false;
        self.billing_do(cx, |s| {
            let Some(mut r) = b::recue(s, id).cloned() else {
                return Ok(());
            };
            if r.tri != Tri::AVerifier {
                return Ok(());
            }
            if motif.trim().is_empty() {
                return Err("Indiquez le motif du refus".into());
            }
            par_plateforme = !r.flux.is_empty();
            r.tri = Tri::Refusee;
            r.noter(Evenement {
                lu_sur: String::new(),
                statut: Statut::REFUSEE,
                quand: cleis_core::now(),
                motif: motif.trim().to_owned(),
                origine: if par_plateforme {
                    Origine::Reelin
                } else {
                    Origine::Main
                },
                montant: None,
                a_transmettre: par_plateforme,
            });
            fait = true;
            if par_plateforme {
                // Une acceptation annulée ne doit pas pouvoir revenir après le refus.
                s.billing.redo.clear();
                b::write(s, r)
            } else {
                let quoi = format!("Refus de {}", r.lue.numero);
                b::save(s, r, &quoi)
            }
        });
        if par_plateforme {
            self.bill_suivre(cx);
        } else if fait {
            self.toast("Refus noté : prévenez aussi le fournisseur", cx);
        }
    }
}

/// Lit un fichier de facture reçue.
fn lire(octets: &[u8]) -> Result<el::Lue, String> {
    match crate::bill_pdf::factur_x_of(octets) {
        Some(x) => el::lire_facture(&x),
        None => Err("ce n'est pas une facture électronique ; ajoutez-la dans les achats".into()),
    }
}

/// La fiche d'une facture reçue, son fichier rangé ; rien si elle est déjà là. Son identifiant
/// vient du flux (ou du fichier) : relevée par deux postes, elle reste une.
fn recevoir(
    s: &mut Session,
    flux: &str,
    nom_fichier: &str,
    octets: &[u8],
    lue: el::Lue,
) -> Result<Option<Recue>, String> {
    let Some(sp) = b::space(s) else {
        return Ok(None);
    };
    let e = if flux.is_empty() {
        empreinte(octets)
    } else {
        empreinte(flux.as_bytes())
    };
    let id = DocId::parse_str(&e[..32]).map_err(|e| e.to_string())?;
    if b::recue(s, id).is_some() {
        return Ok(None);
    }
    let fichier = Some(docs::ranger_fichier(s, sp, nom_fichier, octets)?);
    Ok(Some(Recue {
        id: id.to_string(),
        space: sp.r(),
        flux: flux.to_owned(),
        plateforme: if flux.is_empty() {
            String::new()
        } else {
            nom(s).unwrap_or_default().to_owned()
        },
        lue,
        fichier,
        cree: cleis_core::now(),
        ..Default::default()
    }))
}

/// La commande que la facture soldera : celle que la personne a choisie, sinon celle que Reelin
/// a reconnue.
pub fn commande_choisie<'a>(s: &'a Session, r: &Recue) -> Option<&'a crate::commandes::Commande> {
    let choix =
        r.id.parse()
            .ok()
            .and_then(|id: DocId| s.billing.ui.recue_commande.get(&id));
    match choix {
        Some(c) => {
            let c = c.as_ref()?;
            b::commandes(s)
                .into_iter()
                .find(|x| x.id == *c && x.statut.engagee())
        }
        None => el::commande_de(&r.lue, &s.billing.orders),
    }
}
