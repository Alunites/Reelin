//! Exports de la facturation (décision privée L-15) : dossiers, devis, factures, achats ou temps,
//! colonnes et filtres au choix, gardés en modèles. Ici, le contenu du tableau ; le fichier Excel
//! ou CSV et les justificatifs sont écrits par l'app.

use crate::Base;
use crate::facturation::{
    Avoirs, DocId, Figures, Invoice, InvoiceKind, InvoiceState, ProjectStatus, Purchase,
    PurchaseStatus, Quote, QuoteStatus,
};
use crate::ids::PageId;
use crate::model::Fiche;
use crate::pilotage::Exercice;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Contenu {
    #[default]
    Dossiers,
    Devis,
    Factures,
    Achats,
    Temps,
}

/// La période d'un export : relative, pour qu'un modèle resserve chaque mois.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Periode {
    #[default]
    Tout,
    Mois,
    MoisDernier,
    TroisMois,
    Exercice,
    ExerciceDernier,
}

impl Periode {
    pub const TOUTES: [Periode; 6] = [
        Periode::Tout,
        Periode::Mois,
        Periode::MoisDernier,
        Periode::TroisMois,
        Periode::Exercice,
        Periode::ExerciceDernier,
    ];
    pub fn nom(self) -> &'static str {
        match self {
            Periode::Tout => "Tout",
            Periode::Mois => "Ce mois-ci",
            Periode::MoisDernier => "Mois dernier",
            Periode::TroisMois => "3 derniers mois complets",
            Periode::Exercice => "Cet exercice",
            Periode::ExerciceDernier => "Exercice dernier",
        }
    }
    /// Premier et dernier jour (`None` : sans limite).
    pub fn bornes(self, aujourdhui: i64, debut_exercice: u32) -> Option<(i64, i64)> {
        let civil = |recul: i64| {
            let (y, m, _) = crate::jours::ymd(aujourdhui);
            let n = y * 12 + i64::from(m) - 1 - recul;
            crate::jours::days(n.div_euclid(12), n.rem_euclid(12) as u32 + 1, 1)
        };
        let ex = Exercice::de(aujourdhui, debut_exercice);
        Some(match self {
            Periode::Tout => return None,
            Periode::Mois => (civil(0), civil(-1) - 1),
            Periode::MoisDernier => (civil(1), civil(0) - 1),
            Periode::TroisMois => (civil(3), civil(0) - 1),
            Periode::Exercice => (ex.debut(), ex.fin()),
            Periode::ExerciceDernier => (ex.precedent().debut(), ex.precedent().fin()),
        })
    }
}

/// Un modèle d'export (sorte `r.export`), partagé dans l'entreprise.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Modele {
    pub id: String,
    pub nom: String,
    pub contenu: Contenu,
    /// Les colonnes retenues (leurs clés). Vide : toutes.
    pub colonnes: Vec<String>,
    /// Les états retenus (leurs noms). Vide : tous.
    pub etats: Vec<String>,
    /// Les marques retenues (leurs identifiants). Vide : toutes.
    pub marques: Vec<String>,
    pub periode: Periode,
    pub csv: bool,
    /// Joindre les justificatifs des achats.
    pub justificatifs: bool,
    pub cree: i64,
    pub modifie: i64,
}

impl Fiche for Modele {
    const SORTE: &'static str = "r.export";
    fn id(&self) -> &str {
        &self.id
    }
    fn modifie(&self) -> i64 {
        self.modifie
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Cellule {
    Vide,
    Texte(String),
    /// Centimes.
    Montant(i64),
    /// Jours depuis 1970.
    Date(i64),
    Nombre(f64),
}

impl Cellule {
    fn texte(s: impl Into<String>) -> Self {
        let s = s.into();
        if s.is_empty() {
            Cellule::Vide
        } else {
            Cellule::Texte(s)
        }
    }
    fn montant(v: Option<i64>) -> Self {
        v.map_or(Cellule::Vide, Cellule::Montant)
    }
    fn date(v: Option<i64>) -> Self {
        v.map_or(Cellule::Vide, Cellule::Date)
    }
    /// Comme le CSV l'écrit : « 1250,50 », « 23/12/2026 ».
    pub fn en_texte(&self) -> String {
        match self {
            Cellule::Vide => String::new(),
            Cellule::Texte(s) => s.clone(),
            Cellule::Montant(c) => crate::catalogue_echange::euros(*c),
            Cellule::Date(j) => {
                let (y, m, d) = crate::jours::ymd(*j);
                format!("{d:02}/{m:02}/{y}")
            }
            Cellule::Nombre(n) => {
                let s = format!("{n:.2}");
                s.trim_end_matches('0')
                    .trim_end_matches('.')
                    .replace('.', ",")
            }
        }
    }
}

/// Un dossier à exporter, ses chiffres déjà calculés.
pub struct DossierExport {
    pub page: PageId,
    pub numero: String,
    pub nom: String,
    pub client: String,
    pub responsable: String,
    pub etat: ProjectStatus,
    pub echeance: Option<i64>,
    pub chiffres: Figures,
    /// La personne qui exporte voit la marge de ce dossier.
    pub voit_marge: bool,
}

/// Le temps d'une personne sur une activité d'un dossier.
pub struct TempsExport {
    pub page: PageId,
    pub personne: String,
    pub activite: String,
    pub minutes: i64,
    pub jour: i64,
    pub valide: bool,
}

/// Ce que la personne peut voir, à exporter.
pub struct Donnees<'a> {
    pub base: &'a Base,
    pub dossiers: Vec<DossierExport>,
    pub devis: Vec<&'a Quote>,
    pub factures: Vec<&'a Invoice>,
    pub achats: Vec<&'a Purchase>,
    pub temps: Vec<TempsExport>,
    pub minutes_par_jour: i64,
    pub aujourdhui: i64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tableau {
    pub titres: Vec<&'static str>,
    pub lignes: Vec<Vec<Cellule>>,
    /// Les achats des lignes, pour joindre leurs justificatifs.
    pub achats: Vec<DocId>,
}

type Colonnes = &'static [(&'static str, &'static str)];

impl Contenu {
    pub const TOUS: [Contenu; 5] = [
        Contenu::Dossiers,
        Contenu::Devis,
        Contenu::Factures,
        Contenu::Achats,
        Contenu::Temps,
    ];
    pub fn nom(self) -> &'static str {
        match self {
            Contenu::Dossiers => "Dossiers",
            Contenu::Devis => "Devis",
            Contenu::Factures => "Factures",
            Contenu::Achats => "Achats",
            Contenu::Temps => "Temps",
        }
    }
    /// Les colonnes proposées : clé, titre.
    pub fn colonnes(self) -> Colonnes {
        match self {
            Contenu::Dossiers => &[
                ("numero", "N° dossier"),
                ("nom", "Dossier"),
                ("client", "Client"),
                ("marque", "Marque"),
                ("responsable", "Responsable"),
                ("etat", "État"),
                ("echeance", "Échéance"),
                ("devise", "Devisé HT"),
                ("facture", "Facturé HT"),
                ("reste", "Reste à facturer HT"),
                ("achats", "Achats HT"),
                ("vendu", "Jours vendus"),
                ("passe", "Jours passés"),
                ("objectif", "Objectif de coût"),
                ("prevue", "Marge prévue"),
                ("interne", "Coût du temps interne"),
                ("reelle", "Marge réelle"),
            ],
            Contenu::Devis => &[
                ("numero", "N° devis"),
                ("date", "Date"),
                ("objet", "Objet"),
                ("dossier", "N° dossier"),
                ("client", "Client"),
                ("marque", "Marque"),
                ("etat", "État"),
                ("ht", "Total HT"),
                ("tva", "TVA"),
                ("ttc", "Total TTC"),
                ("remise", "Remise HT"),
                ("envoye", "Envoyé le"),
                ("signe", "Signé le"),
            ],
            Contenu::Factures => &[
                ("numero", "N° facture"),
                ("type", "Type"),
                ("date", "Date"),
                ("echeance", "Échéance"),
                ("client", "Client"),
                ("siren", "SIREN"),
                ("no_tva", "N° TVA"),
                ("dossier", "N° dossier"),
                ("marque", "Marque"),
                ("etat", "État"),
                ("ht", "Total HT"),
                ("tva", "TVA"),
                ("ttc", "Total TTC"),
                ("paye", "Payé"),
                ("reste", "Reste à payer"),
                ("paye_le", "Dernier paiement"),
            ],
            Contenu::Achats => &[
                ("numero", "N° facture fournisseur"),
                ("date", "Date"),
                ("fournisseur", "Fournisseur"),
                ("description", "Description"),
                ("categorie", "Catégorie"),
                ("dossier", "N° dossier"),
                ("marque", "Marque"),
                ("etat", "État"),
                ("ht", "Total HT"),
                ("tva", "TVA"),
                ("ttc", "Total TTC"),
                ("refacture", "À refacturer"),
                ("note", "Note de frais"),
                ("a_verifier", "TVA à vérifier"),
                ("justificatif", "Justificatif"),
            ],
            Contenu::Temps => &[
                ("dossier", "N° dossier"),
                ("nom", "Dossier"),
                ("client", "Client"),
                ("marque", "Marque"),
                ("personne", "Personne"),
                ("activite", "Activité"),
                ("jours", "Jours"),
                ("heures", "Heures"),
                ("etat", "État"),
            ],
        }
    }
    /// Les états proposés au filtre.
    pub fn etats(self) -> Vec<&'static str> {
        match self {
            Contenu::Dossiers => [
                ProjectStatus::NoQuote,
                ProjectStatus::QuoteDraft,
                ProjectStatus::QuoteSent,
                ProjectStatus::InProduction,
                ProjectStatus::ToInvoice,
                ProjectStatus::Overdue,
                ProjectStatus::Paid,
            ]
            .map(etat_dossier)
            .to_vec(),
            Contenu::Devis => [
                QuoteStatus::Draft,
                QuoteStatus::Sent,
                QuoteStatus::Signed,
                QuoteStatus::Refused,
            ]
            .map(etat_devis)
            .to_vec(),
            Contenu::Factures => [
                InvoiceState::Draft,
                InvoiceState::Issued,
                InvoiceState::Sent,
                InvoiceState::Approved,
                InvoiceState::Disputed,
                InvoiceState::Rejected,
                InvoiceState::Cashed,
            ]
            .map(etat_facture)
            .to_vec(),
            Contenu::Achats => [
                PurchaseStatus::Received,
                PurchaseStatus::Approved,
                PurchaseStatus::Disputed,
                PurchaseStatus::Paid,
            ]
            .map(etat_achat)
            .to_vec(),
            Contenu::Temps => vec![VALIDE, A_VALIDER],
        }
    }
}

const VALIDE: &str = "Validé";
const A_VALIDER: &str = "À valider";

fn etat_dossier(s: ProjectStatus) -> &'static str {
    match s {
        ProjectStatus::NoQuote => "Sans devis",
        ProjectStatus::QuoteDraft => "Devis en brouillon",
        ProjectStatus::QuoteSent => "Devis envoyé",
        ProjectStatus::InProduction => "En production",
        ProjectStatus::ToInvoice => "À facturer",
        ProjectStatus::Overdue => "En retard de paiement",
        ProjectStatus::Paid => "Payé",
    }
}
fn etat_devis(s: QuoteStatus) -> &'static str {
    match s {
        QuoteStatus::Draft => "Brouillon",
        QuoteStatus::Sent => "Envoyé",
        QuoteStatus::Signed => "Signé",
        QuoteStatus::Refused => "Refusé",
    }
}
fn etat_facture(s: InvoiceState) -> &'static str {
    match s {
        InvoiceState::Draft => "Brouillon",
        InvoiceState::Issued => "Émise",
        InvoiceState::Sent => "Envoyée",
        InvoiceState::Approved => "Approuvée",
        InvoiceState::Disputed => "En litige",
        InvoiceState::Rejected => "Rejetée",
        InvoiceState::Cashed => "Encaissée",
    }
}
fn etat_achat(s: PurchaseStatus) -> &'static str {
    match s {
        PurchaseStatus::Received => "Reçu",
        PurchaseStatus::Approved => "Approuvé",
        PurchaseStatus::Disputed => "En litige",
        PurchaseStatus::Paid => "Payé",
    }
}

/// Le tableau d'un modèle : ses lignes filtrées, ses colonnes dans l'ordre proposé.
pub fn tableau(m: &Modele, d: &Donnees) -> Tableau {
    let cols: Vec<&(&str, &str)> = m
        .contenu
        .colonnes()
        .iter()
        .filter(|(c, _)| m.colonnes.is_empty() || m.colonnes.iter().any(|x| x == c))
        .collect();
    let bornes = m
        .periode
        .bornes(d.aujourdhui, d.base.reglages.debut_exercice);
    let fiche = |p: Option<PageId>| p.and_then(|p| d.base.dossiers.get(&p.to_string()));
    let garde = |etat: &str, page: Option<PageId>, jour: Option<i64>| {
        (m.etats.is_empty() || m.etats.iter().any(|e| e == etat))
            && (m.marques.is_empty()
                || fiche(page)
                    .and_then(|f| f.marque.as_ref())
                    .is_some_and(|x| m.marques.contains(x)))
            && bornes.is_none_or(|(de, a)| jour.is_some_and(|j| j >= de && j <= a))
    };
    let marque = |p: Option<PageId>| {
        Cellule::texte(
            fiche(p)
                .and_then(|f| f.marque.as_ref())
                .and_then(|x| d.base.marques.get(x))
                .map(|x| x.nom.clone())
                .unwrap_or_default(),
        )
    };
    let dossier = |p: Option<PageId>| d.dossiers.iter().find(|x| Some(x.page) == p);
    let numero = |p: Option<PageId>| {
        Cellule::texte(dossier(p).map(|x| x.numero.clone()).unwrap_or_default())
    };
    let en_jours =
        |minutes: i64| Cellule::Nombre(minutes as f64 / d.minutes_par_jour.max(1) as f64);
    let mut t = Tableau {
        titres: cols.iter().map(|(_, t)| *t).collect(),
        ..Default::default()
    };
    let mut ligne = |f: &dyn Fn(&str) -> Cellule| {
        t.lignes.push(cols.iter().map(|(c, _)| f(c)).collect());
    };
    match m.contenu {
        Contenu::Dossiers => {
            for x in &d.dossiers {
                let etat = etat_dossier(x.etat);
                if !garde(etat, Some(x.page), dernier_jour(d, x)) {
                    continue;
                }
                let f = &x.chiffres;
                let prive = |v: Option<i64>| Cellule::montant(v.filter(|_| x.voit_marge));
                ligne(&|c| match c {
                    "numero" => Cellule::texte(&x.numero),
                    "nom" => Cellule::texte(&x.nom),
                    "client" => Cellule::texte(&x.client),
                    "marque" => marque(Some(x.page)),
                    "responsable" => Cellule::texte(&x.responsable),
                    "etat" => Cellule::texte(etat),
                    "echeance" => Cellule::date(x.echeance),
                    "devise" => Cellule::Montant(f.quoted),
                    "facture" => Cellule::Montant(f.invoiced),
                    "reste" => Cellule::Montant(f.to_invoice),
                    "achats" => Cellule::Montant(f.purchases),
                    "vendu" => en_jours(f.sold),
                    "passe" => en_jours(f.spent),
                    "objectif" => prive(f.objectif),
                    "prevue" => prive(f.prevue()),
                    "interne" => prive(f.internal_cost),
                    "reelle" => prive(f.reelle()),
                    _ => Cellule::Vide,
                });
            }
        }
        Contenu::Devis => {
            for q in &d.devis {
                let etat = etat_devis(q.status);
                if !garde(etat, q.project, Some(q.date)) {
                    continue;
                }
                let tot = q.totaux_eur();
                ligne(&|c| match c {
                    "numero" => Cellule::texte(&q.number),
                    "date" => Cellule::Date(q.date),
                    "objet" => Cellule::texte(&q.title),
                    "dossier" => numero(q.project),
                    "client" => Cellule::texte(q.client.shown_name()),
                    "marque" => marque(q.project),
                    "etat" => Cellule::texte(etat),
                    "ht" => Cellule::Montant(tot.excl),
                    "tva" => Cellule::Montant(tot.vat_total()),
                    "ttc" => Cellule::Montant(tot.incl),
                    "remise" => Cellule::Montant(tot.remise),
                    "envoye" => Cellule::date(q.sent.map(|s| s.div_euclid(86_400))),
                    "signe" => Cellule::date(q.signed),
                    _ => Cellule::Vide,
                });
            }
        }
        Contenu::Factures => {
            let avoirs = Avoirs::de(d.factures.iter().copied());
            for i in &d.factures {
                let etat = etat_facture(i.state());
                if !garde(etat, i.project, Some(i.date)) {
                    continue;
                }
                let tot = i.totaux_eur();
                ligne(&|c| match c {
                    "numero" => Cellule::texte(&i.number),
                    "type" => Cellule::texte(match i.kind {
                        InvoiceKind::Full => "Facture",
                        InvoiceKind::Deposit(_) => "Acompte",
                        InvoiceKind::Step(_) => "Situation",
                        InvoiceKind::Balance => "Solde",
                        InvoiceKind::Credit(_) => "Avoir",
                    }),
                    "date" => Cellule::Date(i.date),
                    "echeance" => Cellule::Date(i.due),
                    "client" => Cellule::texte(i.client.shown_name()),
                    "siren" => Cellule::texte(&i.client.siren),
                    "no_tva" => Cellule::texte(&i.client.vat_number),
                    "dossier" => numero(i.project),
                    "marque" => marque(i.project),
                    "etat" => Cellule::texte(etat),
                    "ht" => Cellule::Montant(tot.excl),
                    "tva" => Cellule::Montant(tot.vat_total()),
                    "ttc" => Cellule::Montant(tot.incl),
                    "paye" => Cellule::Montant(i.eur(i.paid())),
                    "reste" => Cellule::Montant(i.eur(avoirs.reste(i))),
                    "paye_le" => Cellule::date(i.payments.iter().map(|p| p.day).max()),
                    _ => Cellule::Vide,
                });
            }
        }
        Contenu::Achats => {
            let mut achats = vec![];
            for p in &d.achats {
                let etat = etat_achat(p.status);
                if !garde(etat, p.project, Some(p.date)) {
                    continue;
                }
                achats.push(p.id);
                ligne(&|c| match c {
                    "numero" => Cellule::texte(&p.number),
                    "date" => Cellule::Date(p.date),
                    "fournisseur" => Cellule::texte(&p.supplier_name),
                    "description" => Cellule::texte(&p.description),
                    "categorie" => Cellule::texte(&p.category),
                    "dossier" => numero(p.project),
                    "marque" => marque(p.project),
                    "etat" => Cellule::texte(etat),
                    "ht" => Cellule::Montant(p.excl),
                    "tva" => Cellule::Montant(p.vat),
                    "ttc" => Cellule::Montant(p.excl + p.vat),
                    "refacture" => Cellule::texte(if p.rebill { "Oui" } else { "Non" }),
                    "note" => Cellule::texte(if p.frais.is_some() { "Oui" } else { "Non" }),
                    "a_verifier" => {
                        Cellule::texte(if p.frais.as_ref().is_some_and(|f| f.a_verifier()) {
                            "Oui"
                        } else {
                            "Non"
                        })
                    }
                    "justificatif" => {
                        Cellule::texte(p.file.as_ref().map(|f| f.1.clone()).unwrap_or_default())
                    }
                    _ => Cellule::Vide,
                });
            }
            t.achats = achats;
        }
        Contenu::Temps => {
            for x in &d.temps {
                let etat = if x.valide { VALIDE } else { A_VALIDER };
                if !garde(etat, Some(x.page), Some(x.jour)) {
                    continue;
                }
                let de = dossier(Some(x.page));
                ligne(&|c| match c {
                    "dossier" => numero(Some(x.page)),
                    "nom" => Cellule::texte(de.map(|y| y.nom.clone()).unwrap_or_default()),
                    "client" => Cellule::texte(de.map(|y| y.client.clone()).unwrap_or_default()),
                    "marque" => marque(Some(x.page)),
                    "personne" => Cellule::texte(&x.personne),
                    "activite" => Cellule::texte(&x.activite),
                    "jours" => en_jours(x.minutes),
                    "heures" => Cellule::Nombre(x.minutes as f64 / 60.),
                    "etat" => Cellule::texte(etat),
                    _ => Cellule::Vide,
                });
            }
        }
    }
    t
}

/// Le jour qui range un dossier dans une période : sa dernière pièce, sinon son échéance.
fn dernier_jour(d: &Donnees, x: &DossierExport) -> Option<i64> {
    let p = Some(x.page);
    let devis = d.devis.iter().filter(|q| q.project == p).map(|q| q.date);
    let factures = d.factures.iter().filter(|i| i.project == p).map(|i| i.date);
    devis.chain(factures).max().or(x.echeance)
}

impl Base {
    pub fn enregistrer_modele(&mut self, mut m: Modele, maintenant: i64) {
        if m.id.is_empty() {
            m.id = crate::new_id();
            m.cree = maintenant;
        }
        m.modifie = maintenant;
        self.noter_fiche(&m);
        self.modeles.insert(m.id.clone(), m);
    }

    pub fn supprimer_modele(&mut self, id: &str) {
        if self.modeles.remove(id).is_some() {
            self.effacer(Modele::SORTE, id.to_owned());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::facturation::{Line, LineKind, Step, Unit, doc_id};
    use crate::jours::days;

    fn ligne(prix: i64) -> Line {
        Line {
            kind: LineKind::Text,
            unit: Unit::Flat,
            qty: 1000,
            price: prix,
            vat: 2000,
            ..Default::default()
        }
    }

    fn facture(numero: &str, date: i64, kind: InvoiceKind, etat: InvoiceState) -> Invoice {
        Invoice {
            id: doc_id(),
            number: numero.into(),
            kind,
            date,
            due: date + 30,
            lines: vec![ligne(100_000)],
            steps: vec![Step {
                state: etat,
                ..Default::default()
            }],
            ..Default::default()
        }
    }

    fn donnees<'a>(base: &'a Base, factures: Vec<&'a Invoice>, aujourdhui: i64) -> Donnees<'a> {
        Donnees {
            base,
            dossiers: vec![],
            devis: vec![],
            factures,
            achats: vec![],
            temps: vec![],
            minutes_par_jour: 420,
            aujourdhui,
        }
    }

    #[test]
    fn factures_du_mois_dernier() {
        let base = Base::default();
        let a = facture(
            "F-1",
            days(2026, 11, 30),
            InvoiceKind::Full,
            InvoiceState::Sent,
        );
        let b = facture(
            "A-2",
            days(2026, 11, 2),
            InvoiceKind::Credit(a.id),
            InvoiceState::Issued,
        );
        let b = Invoice {
            lines: crate::facturation::credit_lines(&a),
            ..b
        };
        let c = facture(
            "F-3",
            days(2026, 12, 1),
            InvoiceKind::Full,
            InvoiceState::Sent,
        );
        let d = facture(
            "",
            days(2026, 11, 3),
            InvoiceKind::Full,
            InvoiceState::Draft,
        );
        let mut m = Modele {
            contenu: Contenu::Factures,
            colonnes: vec!["ttc".into(), "numero".into(), "date".into()],
            etats: vec!["Envoyée".into(), "Émise".into()],
            periode: Periode::MoisDernier,
            ..Default::default()
        };
        let t = tableau(
            &m,
            &donnees(&base, vec![&a, &b, &c, &d], days(2026, 12, 23)),
        );
        assert_eq!(t.titres, ["N° facture", "Date", "Total TTC"]);
        let v: Vec<Vec<String>> = t
            .lignes
            .iter()
            .map(|l| l.iter().map(Cellule::en_texte).collect())
            .collect();
        assert_eq!(
            v,
            [
                ["F-1", "30/11/2026", "1200,00"],
                ["A-2", "02/11/2026", "-1200,00"]
            ]
        );
        // Sans choix : toutes les colonnes, toutes les lignes.
        m = Modele {
            contenu: Contenu::Factures,
            ..Default::default()
        };
        let t = tableau(&m, &donnees(&base, vec![&a, &b, &c, &d], 0));
        assert_eq!((t.titres.len(), t.lignes.len()), (16, 4));
    }

    #[test]
    fn marges_cachees_a_qui_ne_les_voit_pas() {
        let base = Base::default();
        let mut d = donnees(&base, vec![], 0);
        for voit_marge in [true, false] {
            d.dossiers.push(DossierExport {
                page: PageId::new(),
                numero: "1".into(),
                nom: "Film".into(),
                client: String::new(),
                responsable: String::new(),
                etat: ProjectStatus::InProduction,
                echeance: None,
                chiffres: Figures {
                    quoted: 100_000,
                    objectif: Some(75_000),
                    sold: 630,
                    ..Default::default()
                },
                voit_marge,
            });
        }
        let m = Modele {
            colonnes: vec!["prevue".into(), "vendu".into()],
            ..Default::default()
        };
        let t = tableau(&m, &d);
        assert_eq!(t.lignes[0][0], Cellule::Nombre(1.5));
        assert_eq!(t.lignes[0][1], Cellule::Montant(25_000));
        assert_eq!(t.lignes[1][1], Cellule::Vide);
        assert_eq!(t.lignes[0][0].en_texte(), "1,5");
    }

    #[test]
    fn periodes() {
        let j = days(2026, 1, 15);
        let b = |p: Periode| p.bornes(j, 11);
        assert_eq!(b(Periode::Tout), None);
        assert_eq!(
            b(Periode::Mois),
            Some((days(2026, 1, 1), days(2026, 1, 31)))
        );
        assert_eq!(
            b(Periode::MoisDernier),
            Some((days(2025, 12, 1), days(2025, 12, 31)))
        );
        assert_eq!(
            b(Periode::TroisMois),
            Some((days(2025, 10, 1), days(2025, 12, 31)))
        );
        assert_eq!(
            b(Periode::ExerciceDernier),
            Some((days(2024, 11, 1), days(2025, 10, 31)))
        );
    }

    #[test]
    fn modeles_enregistres() {
        let mut b = Base::default();
        b.enregistrer_modele(
            Modele {
                nom: "Comptable".into(),
                ..Default::default()
            },
            5,
        );
        let id = b.modeles.keys().next().unwrap().clone();
        assert_eq!(b.a_ecrire.last().unwrap().0, "r.export");
        b.supprimer_modele(&id);
        assert!(b.modeles.is_empty());
        assert_eq!(b.a_effacer, [("r.export", id)]);
    }
}
