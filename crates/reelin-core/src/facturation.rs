//! Facturation (décision D-57, A2) : catalogue d'activités, réglages de
//! l'entreprise, devis, factures et avoirs, achats, chiffres d'un dossier, contrôles des mentions,
//! XML Factur-X (EN 16931). Reprise de `cleis_core::billing` (Cleis 0.4.8, lot 70, D-245 de Cleis),
//! formats des fiches `b…` inchangés. Le temps passé arrive déjà converti en [`Work`] : la lecture
//! de l'agenda reste dans l'app.
//!
//! Billing (lot 70, D-245): the activity catalog (70i), the company's
//! billing settings (70h), quotes (70c), invoices and credit notes (70d), purchases (70e), and
//! what a project earns: quoted, invoiced, purchases, time spent from the Calendar, planned and
//! real margins (L-12), overruns (70a, 70b, 70j). Amounts in cents, quantities in thousandths, rates in basis
//! points (2000 = 20 %). No I/O: the app stores these records in the organization's Billing space
//! (costs in its admins' space) and lays out the documents.

use crate::catalogue::Catalogue;
use crate::couts::CoutInterne;
use crate::devises::RegimeTva;
use crate::ids::{ContactId, EventId, MemberId, PageId, SpaceId, TaskId, Timestamp};
use crate::marges::{Accord, Estimation};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

// ------------------------------------------------------------------ catalog (70i)

/// How an activity is sold.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Unit {
    #[default]
    Day,
    Hour,
    Flat,
}

impl Unit {
    pub const ALL: [Unit; 3] = [Unit::Day, Unit::Hour, Unit::Flat];
    pub fn label(self) -> &'static str {
        match self {
            Unit::Day => "Day",
            Unit::Hour => "Hour",
            Unit::Flat => "Flat",
        }
    }
}

/// An activity of the catalog: its sale prices and its section on a quote.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Activity {
    pub id: String,
    pub name: String,
    /// An icon of the app (`camera`, `film`…); `None`: the tag.
    pub icon: Option<String>,
    pub unit: Unit,
    /// Sale price per day, per hour, flat (cents).
    pub day: Option<i64>,
    pub hour: Option<i64>,
    pub flat: Option<i64>,
    /// The heading it goes under on a quote (Shooting, Post-production…).
    pub section: String,
}

impl Activity {
    /// The price for its unit.
    pub fn price(&self) -> i64 {
        match self.unit {
            Unit::Day => self.day.or(self.hour.map(|h| h * 7)).unwrap_or(0),
            Unit::Hour => self.hour.unwrap_or(0),
            Unit::Flat => self.flat.or(self.day).unwrap_or(0),
        }
    }
    /// The sale value of a number of minutes of work on it (an overrun), at `minutes_a_day`.
    pub fn value_of_minutes(&self, minutes: i64, minutes_a_day: i64) -> i64 {
        match (self.day, self.hour) {
            (Some(d), _) => d * minutes / minutes_a_day.max(1),
            (None, Some(h)) => h * minutes / 60,
            _ => 0,
        }
    }
}

/// Who sees something (70i): admins only, admins and a narrower circle (project leads, or the
/// person themselves), everyone who opens Billing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Who {
    #[default]
    Admins,
    Some,
    Everyone,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Visibility {
    /// Time per person: admins, the person too, everyone.
    pub time: Who,
    /// Project margins: admins, leads too, everyone.
    pub margins: Who,
    /// Count time from the tasks marked done only (else every planned task).
    pub done_only: bool,
}

impl Default for Visibility {
    fn default() -> Self {
        Self {
            time: Who::Some,
            margins: Who::Some,
            done_only: false,
        }
    }
}

/// The activity catalog and who sees what (record `brates`, Billing space).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rates {
    pub space: SpaceId,
    pub activities: Vec<Activity>,
    pub visibility: Visibility,
    pub updated: Timestamp,
}

impl Rates {
    pub fn activity(&self, id: &str) -> Option<&Activity> {
        self.activities.iter().find(|a| a.id == id)
    }
}

/// Kept in the organization's calendar space (everyone's): which space is its Billing space,
/// so that a member without its key knows it exists (record `bspace`, id `main`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Marker {
    /// The calendar space it is kept in.
    pub space: SpaceId,
    pub billing: SpaceId,
    pub updated: Timestamp,
}

impl Who {
    pub fn label(self, middle: &'static str) -> &'static str {
        match self {
            Who::Admins => "Admins",
            Who::Some => middle,
            Who::Everyone => "Everyone",
        }
    }
}

// ------------------------------------------------------------------ settings (70h)

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Regime {
    #[default]
    Standard,
    /// Franchise en base (art. 293 B of the CGI): no VAT charged.
    Franchise,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Operation {
    Goods,
    #[default]
    Services,
    Both,
}

impl Operation {
    pub fn label(self) -> &'static str {
        match self {
            Operation::Goods => "Goods",
            Operation::Services => "Services",
            Operation::Both => "Both",
        }
    }
}

/// The company's billing settings (record `bset`, Billing space).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub space: SpaceId,
    pub legal_name: String,
    /// Reelin (19/12/2026), pied de page des documents : forme juridique (« SAS ») et capital
    /// (« 10 000 € »). Absents des anciennes fiches : vides ; vides, absents de la fiche.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub legal_form: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub capital: String,
    /// Reelin (maquette « PdfMentions », 19/12/2026) : la ville du greffe (« RCS Lyon 900 990
    /// 042 »), mention obligatoire d'une facture.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub rcs: String,
    pub siren: String,
    pub siret: String,
    pub vat_number: String,
    pub address: String,
    /// IBAN and BIC, printed on invoices (shown masked in Cleis).
    pub iban: String,
    pub bic: String,
    pub regime: Regime,
    pub vat_on_debits: bool,
    /// Basis points (2000 = 20 %).
    pub vat_rate: u32,
    pub payment_days: u32,
    /// Reelin (30/12/2026) : l'échéance tombe à la fin du mois atteint.
    #[serde(skip_serializing_if = "non")]
    pub fin_de_mois: bool,
    pub payment_terms: String,
    pub penalties: String,
    /// Reelin (23/12/2026) : conditions d'escompte, mention obligatoire d'une facture. Absentes
    /// des anciennes fiches ; vides, absentes de la fiche.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub escompte: String,
    /// La plateforme agréée choisie (`crate::plateformes`) ; vide : aucune.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub plateforme: String,
    /// Son nom, quand elle n'est pas au catalogue.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub plateforme_nom: String,
    pub quote_pattern: String,
    pub invoice_pattern: String,
    pub credit_pattern: String,
    /// Reelin (30/12/2026) : le mois où l'année des numéros commence (11 : novembre 2026 à
    /// octobre 2027 portent 2026). Absent, 0 ou 1 : l'année civile.
    #[serde(skip_serializing_if = "zero")]
    pub annee_debut: u32,
    /// Reelin (30/12/2026) : du cachet au coût de l'entreprise, en millièmes ; 0 : 1,7.
    #[serde(skip_serializing_if = "zero")]
    pub coef_technicien: u32,
    #[serde(skip_serializing_if = "zero")]
    pub coef_artiste: u32,
    /// Hours in a working day (a day sold or spent).
    pub hours_a_day: u32,
    pub currency: String,
    pub quote_valid_days: u32,
    /// Deposit asked on signature (percent).
    pub deposit: u32,
    /// The language of quotes, invoices and their e-mails (`fr`, `en`), whatever the interface's:
    /// an invoice is written in French (11/12/2026, D-245).
    pub doc_language: String,
    pub updated: Timestamp,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            space: SpaceId::default(),
            legal_name: String::new(),
            legal_form: String::new(),
            capital: String::new(),
            rcs: String::new(),
            siren: String::new(),
            siret: String::new(),
            vat_number: String::new(),
            address: String::new(),
            iban: String::new(),
            bic: String::new(),
            regime: Regime::Standard,
            vat_on_debits: false,
            vat_rate: 2000,
            payment_days: 30,
            fin_de_mois: false,
            payment_terms: "30 days, transfer".into(),
            penalties: "3 × legal rate + €40 flat fee".into(),
            escompte: String::new(),
            plateforme: String::new(),
            plateforme_nom: String::new(),
            quote_pattern: "D-{YYYY}-{###}".into(),
            invoice_pattern: "F-{YYYY}-{####}".into(),
            credit_pattern: "A-{YYYY}-{###}".into(),
            annee_debut: 0,
            coef_technicien: 0,
            coef_artiste: 0,
            hours_a_day: 7,
            currency: "EUR".into(),
            quote_valid_days: 30,
            deposit: 30,
            doc_language: "fr".into(),
            updated: 0,
        }
    }
}

impl Settings {
    pub fn minutes_a_day(&self) -> i64 {
        i64::from(self.hours_a_day.max(1)) * 60
    }
    /// L'année que portent les devis, factures et avoirs faits ce jour.
    pub fn annee_des_numeros(&self, jour: i64) -> i32 {
        let (a, m, _) = crate::jours::ymd(jour);
        (a - i64::from(m < self.annee_debut)) as i32
    }
    /// Factures et avoirs sont dans la même suite quand leur motif est le même.
    pub fn suite_commune(&self) -> bool {
        self.invoice_pattern == self.credit_pattern
    }
    /// The VAT rate to charge (none under the franchise).
    pub fn charged_rate(&self) -> u32 {
        match self.regime {
            Regime::Standard => self.vat_rate,
            Regime::Franchise => 0,
        }
    }
}

/// `D-{YYYY}-{###}` with 2027 and 41 → `D-2027-041` (`{YY}` two digits, as many `#` as digits).
pub fn number(pattern: &str, year: i32, n: u32) -> String {
    let mut out = String::new();
    let mut rest = pattern;
    while let Some(i) = rest.find('{') {
        out.push_str(&rest[..i]);
        let Some(j) = rest[i..].find('}') else {
            out.push_str(&rest[i..]);
            return out;
        };
        let tag = &rest[i + 1..i + j];
        match tag {
            "YYYY" => out.push_str(&year.to_string()),
            "YY" => out.push_str(&format!("{:02}", year.rem_euclid(100))),
            "MM" => {}
            t if !t.is_empty() && t.chars().all(|c| c == '#') => {
                out.push_str(&format!("{n:0w$}", w = t.len()))
            }
            t => {
                out.push('{');
                out.push_str(t);
                out.push('}');
            }
        }
        rest = &rest[i + j + 1..];
    }
    out.push_str(rest);
    out
}

/// Un motif de numéro que Reelin sait remplir : un compteur, une année, rien d'autre entre
/// accolades. Le mois n'est pas pris : la série est annuelle, un mois n'y dirait rien de juste.
pub fn motif_valable(motif: &str) -> bool {
    let (mut reste, mut compteurs) = (motif, 0);
    while let Some(i) = reste.find('{') {
        let Some(j) = reste[i..].find('}') else {
            return false;
        };
        match &reste[i + 1..i + j] {
            "YYYY" | "YY" => {}
            t if !t.is_empty() && t.chars().all(|c| c == '#') => compteurs += 1,
            _ => return false,
        }
        reste = &reste[i + j + 1..];
    }
    compteurs == 1
}

/// The counter of a number made by `pattern` this year (`D-2027-041` → 41).
pub fn counter_of(pattern: &str, year: i32, s: &str) -> Option<u32> {
    // The pattern with the counter marked, the rest filled.
    let mut marked = String::new();
    let mut rest = pattern;
    let mut found = false;
    while let Some(i) = rest.find('{') {
        marked.push_str(&rest[..i]);
        let Some(j) = rest[i..].find('}') else { break };
        let tag = &rest[i + 1..i + j];
        if !found && !tag.is_empty() && tag.chars().all(|c| c == '#') {
            marked.push('\u{1}');
            found = true;
        } else {
            marked.push_str(&number(&rest[i..i + j + 1], year, 0));
        }
        rest = &rest[i + j + 1..];
    }
    marked.push_str(rest);
    let (pre, post) = marked.split_once('\u{1}')?;
    let mid = s.strip_prefix(pre)?.strip_suffix(post)?;
    (!mid.is_empty() && mid.chars().all(|c| c.is_ascii_digit()))
        .then(|| mid.parse().ok())
        .flatten()
}

/// The next number after those taken this year: one more than the highest, so numbers follow
/// without gaps.
pub fn next_number<'a>(
    pattern: &str,
    year: i32,
    taken: impl IntoIterator<Item = &'a str>,
) -> String {
    let top = taken
        .into_iter()
        .filter_map(|t| counter_of(pattern, year, t))
        .max()
        .unwrap_or(0);
    number(pattern, year, top + 1)
}

// ------------------------------------------------------------------ lines and documents

/// What a line of a quote or an invoice is.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase", tag = "t", content = "v")]
pub enum LineKind {
    /// A heading (Shooting…): no amount.
    Section,
    /// An activity of the catalog (its id).
    Activity(String),
    /// A purchase rebilled (its id, if it is one of the purchases).
    Purchase(Option<DocId>),
    /// Free text with an amount.
    #[default]
    Text,
    /// A note without amount.
    Note,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Line {
    pub id: String,
    pub kind: LineKind,
    pub description: String,
    pub unit: Unit,
    /// Thousandths (3 days = 3000).
    pub qty: i64,
    pub price: i64,
    /// Basis points.
    pub discount: u32,
    /// Basis points; the document's rate when it was made.
    pub vat: u32,
    /// Reelin (D-65, 19/12/2026) : pour une section, le dossier du catalogue d'où elle vient.
    /// Une activité de ce dossier s'y range, même si la section a été renommée. Vide : section
    /// faite à la main, ou devis d'avant (rangement par le nom).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub origine: String,
    /// Reelin (maquette « DevisEditeur2 », 19/12/2026) : le descriptif imprimé sous la ligne,
    /// ou sous le titre d'une section.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub texte: String,
    /// Section : sous-section (second niveau, dans la section qui la précède).
    #[serde(skip_serializing_if = "non")]
    pub sous: bool,
    /// Ligne offerte : son prix est imprimé, son montant est nul.
    #[serde(skip_serializing_if = "non")]
    pub offert: bool,
    /// Section en option : ses lignes ne comptent pas dans le total.
    #[serde(skip_serializing_if = "non")]
    pub option: bool,
    /// Section : un saut de page avant elle.
    #[serde(skip_serializing_if = "non")]
    pub saut: bool,
    /// Section : le client ne voit que son titre, son descriptif et son sous-total.
    #[serde(skip_serializing_if = "non")]
    pub total_seul: bool,
    /// L-09 : l'option de l'activité vendue (« Paris », « 5 CV »).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub variante: String,
    /// Section : pas de sous-total.
    #[serde(skip_serializing_if = "non")]
    pub sans_sous_total: bool,
    /// D-69 : le prix vient de l'accord-cadre du client.
    #[serde(skip_serializing_if = "non")]
    pub accord: bool,
    /// D-67 : une provision, ajustée sur justificatifs.
    #[serde(skip_serializing_if = "non")]
    pub provision: bool,
    /// Reelin (30/12/2026), sur une facture : la ligne du devis qu'elle facture.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub du_devis: String,
}

fn non(b: &bool) -> bool {
    !*b
}

fn sans_estimation(e: &Estimation) -> bool {
    *e == Estimation::default()
}

fn zero(n: &u32) -> bool {
    *n == 0
}

/// La fin (exclue) du bloc de la section `i` : ses lignes, et ses sous-sections pour une
/// section. Pour une ligne qui n'est pas une section : `i + 1`.
pub fn fin_section(lignes: &[Line], i: usize) -> usize {
    let Some(l) = lignes.get(i) else {
        return i;
    };
    if l.kind != LineKind::Section {
        return i + 1;
    }
    let mut j = i + 1;
    while j < lignes.len() {
        let x = &lignes[j];
        if x.kind == LineKind::Section && (!x.sous || l.sous) {
            break;
        }
        j += 1;
    }
    j
}

/// La section (ou sous-section) qui contient la ligne `i`, s'il y en a une.
pub fn section_de(lignes: &[Line], i: usize) -> Option<usize> {
    (0..i)
        .rev()
        .find(|&k| lignes[k].kind == LineKind::Section && fin_section(lignes, k) > i)
}

/// Déplace la ligne `from` vers la place de la ligne `to` (glisser-déposer, Alt+↑ / Alt+↓) et
/// rend sa nouvelle place. Une section emmène ses lignes et ses sous-sections, et se pose avant
/// ou après le bloc de même niveau visé, jamais au milieu (elle prendrait les lignes d'une autre
/// section). Viser son propre bloc ne fait rien.
pub fn deplacer(lignes: &mut Vec<Line>, from: usize, to: usize) -> usize {
    if from >= lignes.len() || to >= lignes.len() {
        return from;
    }
    let fin = fin_section(lignes, from);
    if to >= from && to < fin {
        return from;
    }
    let tete = &lignes[from];
    let mut t = to;
    if tete.kind == LineKind::Section {
        let sous = tete.sous;
        let k = (0..=t).rev().find(|&k| {
            let x = &lignes[k];
            x.kind == LineKind::Section && (x.sous == sous || !x.sous) && fin_section(lignes, k) > t
        });
        if let Some(k) = k.filter(|&k| !lignes[k].sous || sous) {
            // Le bloc visé, du même niveau (une sous-section ne sort pas de sa section en visant
            // le titre de celle-ci : elle se pose juste après lui).
            if lignes[k].sous == sous {
                t = if to > from {
                    fin_section(lignes, k) - 1
                } else {
                    k
                };
            } else if to < from {
                t = k + 1;
            }
        }
    }
    let n = fin - from;
    let bloc: Vec<Line> = lignes.drain(from..fin).collect();
    let pos = if t > from { t + 1 - n } else { t };
    let pos = pos.min(lignes.len());
    lignes.splice(pos..pos, bloc);
    pos
}

/// Les lignes telles qu'elles comptent : sans les sections en option (ni leurs lignes), avec la
/// remise de chaque section puis la remise commerciale du document (`remise`, points de base)
/// en lignes négatives, une par taux de TVA. `libelle` nomme la remise commerciale ; celle
/// d'une section porte le nom de la section. Les totaux, le PDF et le Factur-X partent de là.
pub fn effectives(lignes: &[Line], remise: u32, libelle: &str) -> Vec<Line> {
    let mut out = vec![];
    let mut i = 0;
    while i < lignes.len() {
        let l = &lignes[i];
        if l.kind == LineKind::Section {
            let fin = fin_section(lignes, i);
            if l.option {
                i = fin;
                continue;
            }
            let mut bloc = vec![Line {
                discount: 0,
                ..l.clone()
            }];
            bloc.extend(effectives(&lignes[i + 1..fin], 0, libelle));
            let remise_section = l.discount.min(10_000);
            let lignes_remise = remise_par_taux(&bloc, remise_section, &l.description);
            out.extend(bloc);
            out.extend(lignes_remise);
            i = fin;
        } else {
            out.push(l.clone());
            i += 1;
        }
    }
    let r = remise_par_taux(&out, remise.min(10_000), libelle);
    out.extend(r);
    out
}

/// Une remise de `bp` sur `lignes`, en lignes négatives, une par taux.
fn remise_par_taux(lignes: &[Line], bp: u32, libelle: &str) -> Vec<Line> {
    if bp == 0 {
        return vec![];
    }
    let mut par_taux: BTreeMap<u32, i64> = BTreeMap::new();
    for l in lignes {
        *par_taux.entry(l.vat).or_default() += l.amount();
    }
    par_taux
        .into_iter()
        .filter(|(_, base)| *base != 0)
        .map(|(taux, base)| Line {
            id: format!("remise-{taux}"),
            kind: LineKind::Text,
            description: libelle.to_owned(),
            unit: Unit::Flat,
            qty: 1000,
            price: -arrondi(base as i128 * bp as i128, 10_000),
            vat: taux,
            ..Default::default()
        })
        .collect()
}

/// « 5 % », « 2,5 % » : un taux en points de base, à la française.
pub fn pct_fr(bp: u32) -> String {
    if bp.is_multiple_of(100) {
        format!("{} %", bp / 100)
    } else {
        format!(
            "{},{} %",
            bp / 100,
            format!("{:02}", bp % 100).trim_end_matches('0')
        )
    }
}

/// `n / d` arrondi au plus proche (moitiés vers le haut en valeur absolue).
pub(crate) fn arrondi(n: i128, d: i128) -> i64 {
    let q = (n.abs() + d / 2) / d;
    (if n < 0 { -q } else { q }) as i64
}

/// Le sous-total de la section `i` : ses lignes, ses sous-sections (sans celles en option) et sa
/// remise ; une section en option a aussi le sien.
pub fn sous_total(lignes: &[Line], i: usize) -> i64 {
    let fin = fin_section(lignes, i);
    let mut bloc = lignes[i..fin].to_vec();
    if let Some(t) = bloc.first_mut() {
        t.option = false;
    }
    effectives(&bloc, 0, "").iter().map(Line::amount).sum()
}

/// Le total hors taxes des sections en option, non compris dans le document.
pub fn total_options(lignes: &[Line]) -> i64 {
    let mut total = 0;
    let mut i = 0;
    while i < lignes.len() {
        if lignes[i].kind == LineKind::Section && lignes[i].option {
            total += sous_total(lignes, i);
            i = fin_section(lignes, i);
        } else {
            i += 1;
        }
    }
    total
}

/// D-65 : range une ligne d'activité dans un devis. `section` : le dossier du catalogue de
/// l'activité (identifiant, nom), sinon `None`. La section de ce dossier est trouvée par son
/// origine, sinon une section du même nom sans origine (devis d'avant) l'adopte, sinon elle est
/// créée à la fin ; la ligne va après la dernière ligne de sa section.
pub fn ranger_activite(lignes: &mut Vec<Line>, ligne: Line, section: Option<(&str, &str)>) {
    let Some((origine, nom)) = section.filter(|(_, n)| !n.trim().is_empty()) else {
        lignes.push(ligne);
        return;
    };
    let est_section = |x: &Line| x.kind == LineKind::Section;
    let i = lignes
        .iter()
        .position(|x| est_section(x) && !origine.is_empty() && x.origine == origine)
        .or_else(|| {
            lignes
                .iter()
                .position(|x| est_section(x) && x.origine.is_empty() && x.description == nom)
        });
    let i = match i {
        Some(i) => {
            if lignes[i].origine.is_empty() {
                lignes[i].origine = origine.to_owned();
            }
            i
        }
        None => {
            lignes.push(Line {
                id: format!("{}-s", ligne.id),
                kind: LineKind::Section,
                description: nom.to_owned(),
                origine: origine.to_owned(),
                ..Default::default()
            });
            lignes.len() - 1
        }
    };
    let mut j = i + 1;
    while j < lignes.len() && !est_section(&lignes[j]) {
        j += 1;
    }
    lignes.insert(j, ligne);
}

impl Line {
    pub fn amount(&self) -> i64 {
        if matches!(self.kind, LineKind::Section | LineKind::Note) || self.offert {
            return 0;
        }
        // 19/12/2026 : arrondi au plus proche aussi pour une ligne négative (« + 500 » puis la
        // division vers zéro donnait un centime de moins : − 280,00 comptait − 279,99).
        let gross = arrondi(self.price as i128 * self.qty as i128, 1000) as i128;
        arrondi(gross * (10_000 - self.discount.min(10_000) as i128), 10_000)
    }
    /// Days this line sells (an hour line counts its share of a day).
    pub fn minutes(&self, minutes_a_day: i64) -> i64 {
        match (&self.kind, self.unit) {
            (LineKind::Activity(_), Unit::Day) => self.qty * minutes_a_day / 1000,
            (LineKind::Activity(_), Unit::Hour) => self.qty * 60 / 1000,
            _ => 0,
        }
    }
}

/// A document's totals: excluding VAT, VAT per rate, including VAT.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Totals {
    pub excl: i64,
    pub vat: Vec<(u32, i64, i64)>,
    pub incl: i64,
    /// Reelin : la remise commerciale du document (montant positif), comprise dans `excl`.
    pub remise: i64,
    /// Reelin : les sections en option, hors total.
    pub options: i64,
}

impl Totals {
    pub fn vat_total(&self) -> i64 {
        self.vat.iter().map(|(_, _, v)| v).sum()
    }
}

pub fn totals(lines: &[Line]) -> Totals {
    totals_remise(lines, 0)
}

/// Les totaux avec la remise commerciale du document (`remise`, points de base).
pub fn totals_remise(lines: &[Line], remise: u32) -> Totals {
    let options = total_options(lines);
    let avant: Vec<Line> = effectives(lines, 0, "");
    let lines = &effectives(lines, remise, "")[..];
    let brut: i64 = avant.iter().map(Line::amount).sum();
    let mut by_rate: BTreeMap<u32, i64> = BTreeMap::new();
    for l in lines {
        let a = l.amount();
        if a != 0 || matches!(l.kind, LineKind::Activity(_) | LineKind::Text) {
            *by_rate.entry(l.vat).or_default() += a;
        }
    }
    let excl = by_rate.values().sum();
    let vat: Vec<(u32, i64, i64)> = by_rate
        .into_iter()
        .filter(|(_, base)| *base != 0)
        .map(|(r, base)| {
            (
                r,
                base,
                // Symétrique : la TVA d'un avoir annule exactement celle de sa facture.
                arrondi(base as i128 * r as i128, 10_000),
            )
        })
        .collect();
    let incl = excl + vat.iter().map(|(_, _, v)| v).sum::<i64>();
    let remise = brut - excl;
    Totals {
        excl,
        vat,
        incl,
        remise,
        options,
    }
}

/// The client as a document prints it, kept when it is issued.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Party {
    pub contact: Option<ContactId>,
    pub name: String,
    pub legal_name: String,
    pub siren: String,
    pub vat_number: String,
    pub address: String,
    pub delivery: String,
    pub email: String,
    /// The person the document is for (`Sofia Rossi · Brand manager`).
    pub person: String,
    pub person_email: String,
    pub purchase_order: String,
    /// D-64 : le pays (deux lettres ; vide : France), la TVA et sa mention.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub pays: String,
    #[serde(skip_serializing_if = "tva_francaise")]
    pub regime: RegimeTva,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub mention_tva: String,
    /// Reelin : son délai de paiement ; absent : celui de l'entreprise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub delai: Option<crate::facturer::Delai>,
}

fn tva_francaise(r: &RegimeTva) -> bool {
    *r == RegimeTva::France
}

fn nul(n: &i64) -> bool {
    *n == 0
}

impl Party {
    pub fn shown_name(&self) -> &str {
        if self.name.is_empty() {
            &self.legal_name
        } else {
            &self.name
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum QuoteStatus {
    #[default]
    Draft,
    Sent,
    Signed,
    Refused,
}

impl QuoteStatus {
    pub fn label(self) -> &'static str {
        match self {
            QuoteStatus::Draft => "Draft",
            QuoteStatus::Sent => "Sent",
            QuoteStatus::Signed => "Signed",
            QuoteStatus::Refused => "Refused",
        }
    }
}

/// A document's id.
pub type DocId = uuid::Uuid;

/// A new document id.
pub fn doc_id() -> DocId {
    uuid::Uuid::now_v7()
}

/// A quote (record `bquote`, Billing space).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Quote {
    pub id: DocId,
    pub space: SpaceId,
    pub number: String,
    pub title: String,
    pub project: Option<PageId>,
    pub client: Party,
    /// Days since 1970.
    pub date: i64,
    pub valid_days: u32,
    pub lines: Vec<Line>,
    pub status: QuoteStatus,
    pub sent: Option<Timestamp>,
    pub signed: Option<i64>,
    pub deposit: u32,
    pub operation: Operation,
    pub vat_on_debits: bool,
    pub payment: String,
    pub notes: String,
    /// Reelin (maquette « DevisEditeur2 », 19/12/2026) : l'objet du devis, imprimé sous le
    /// client, et son introduction.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub objet: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub introduction: String,
    /// La remise commerciale sur tout le devis, en points de base (500 : 5 %).
    #[serde(skip_serializing_if = "zero")]
    pub remise: u32,
    /// Reelin (L-12) : l'objectif de coût, figé à l'envoi. Jamais imprimé.
    #[serde(skip_serializing_if = "sans_estimation")]
    pub estimation: Estimation,
    /// Reelin (L-05, L-07) : l'accord d'un responsable, demandé ou donné.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub accord: Option<Accord>,
    /// Reelin (O6) : pourquoi le client l'a refusé.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub motif: String,
    /// Reelin (D-64) : la devise (vide : l'euro), son cours en dix-millièmes, et la langue du
    /// document (vide : celle de l'entreprise).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub devise: String,
    #[serde(skip_serializing_if = "nul")]
    pub cours: i64,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub langue: String,
    /// Reelin (D-67) : le déplacement guidé dont viennent des lignes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub deplacement: Option<crate::deplacement::Deplacement>,
    /// The invoices made from it.
    pub invoices: Vec<DocId>,
    pub created: Timestamp,
    pub updated: Timestamp,
}

impl Quote {
    pub fn totals(&self) -> Totals {
        totals_remise(&self.lines, self.remise)
    }
    /// Un brouillon où rien n'a été écrit (L-20) : ni ligne, ni texte, ni remise, ni réglage de
    /// coût. Jamais vrai d'un devis parti, signé ou facturé.
    pub fn vide(&self) -> bool {
        self.status == QuoteStatus::Draft
            && self.sent.is_none()
            && self.signed.is_none()
            && self.lines.is_empty()
            && [&self.objet, &self.introduction, &self.notes]
                .iter()
                .all(|x| x.trim().is_empty())
            && self.remise == 0
            && sans_estimation(&self.estimation)
            && self.accord.is_none()
            && self.invoices.is_empty()
    }
    /// Minutes sold per activity.
    pub fn sold(&self, minutes_a_day: i64) -> BTreeMap<String, i64> {
        let mut m = BTreeMap::new();
        for l in &self.lines {
            if let LineKind::Activity(a) = &l.kind {
                *m.entry(a.clone()).or_default() += l.minutes(minutes_a_day);
            }
        }
        m
    }
}

/// What an invoice bills.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase", tag = "t", content = "v")]
pub enum InvoiceKind {
    #[default]
    Full,
    /// A share of a quote (percent).
    Deposit(u32),
    /// A step between deposit and balance (percent).
    Step(u32),
    /// What remains of the quote.
    Balance,
    /// Corrects an invoice (its id): amounts negative.
    Credit(DocId),
}

/// An invoice's state (in-house: the client's answers are recorded by hand).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum InvoiceState {
    #[default]
    Draft,
    /// Numbered and locked.
    Issued,
    /// Sent by e-mail.
    Sent,
    Approved,
    Disputed,
    Rejected,
    /// Paid in full.
    Cashed,
}

impl InvoiceState {
    pub fn label(self) -> &'static str {
        match self {
            InvoiceState::Draft => "Draft",
            InvoiceState::Issued => "Issued",
            InvoiceState::Sent => "Sent",
            InvoiceState::Approved => "Approved",
            InvoiceState::Disputed => "Disputed",
            InvoiceState::Rejected => "Rejected",
            InvoiceState::Cashed => "Cashed",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Step {
    pub state: InvoiceState,
    pub at: Timestamp,
    pub note: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Payment {
    pub day: i64,
    pub cents: i64,
    pub note: String,
}

/// An invoice or a credit note (record `binvoice`, Billing space). Never deleted once issued.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Invoice {
    pub id: DocId,
    pub space: SpaceId,
    pub number: String,
    pub kind: InvoiceKind,
    pub title: String,
    pub quote: Option<DocId>,
    pub project: Option<PageId>,
    pub client: Party,
    pub date: i64,
    pub due: i64,
    /// Reelin : un délai de paiement propre à cette facture.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub delai: Option<crate::facturer::Delai>,
    pub lines: Vec<Line>,
    pub operation: Operation,
    pub vat_on_debits: bool,
    pub steps: Vec<Step>,
    pub payments: Vec<Payment>,
    pub sent_to: String,
    pub notes: String,
    /// Purchases rebilled on it.
    pub rebilled: Vec<DocId>,
    /// Reelin : le PDF tel qu'il est parti à l'émission (fichier scellé : identifiant, nom).
    /// L'habillage ou les mentions peuvent changer ensuite, pas la facture déjà émise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pdf: Option<(String, String)>,
    /// Reelin (D-64) : comme le devis.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub devise: String,
    #[serde(skip_serializing_if = "nul")]
    pub cours: i64,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub langue: String,
    pub created: Timestamp,
    pub updated: Timestamp,
}

impl Invoice {
    pub fn state(&self) -> InvoiceState {
        self.steps.last().map_or(InvoiceState::Draft, |s| s.state)
    }
    pub fn totals(&self) -> Totals {
        totals(&self.lines)
    }
    pub fn is_credit(&self) -> bool {
        matches!(self.kind, InvoiceKind::Credit(_))
    }
    pub fn issued(&self) -> bool {
        self.state() != InvoiceState::Draft
    }
    pub fn paid(&self) -> i64 {
        self.payments.iter().map(|p| p.cents).sum()
    }
    /// Issued and standing: not a draft, not rejected (a rejected invoice is corrected by a
    /// credit note and issued again).
    pub fn counts(&self) -> bool {
        self.issued() && self.state() != InvoiceState::Rejected
    }
}

/// Ce que les avoirs changent aux factures : le reste à payer d'une facture baisse de ses avoirs,
/// et l'avoir d'une facture rejetée ne se retranche pas une seconde fois (la rejetée ne compte
/// déjà plus). À construire avec **toutes** les factures, puis à interroger une par une.
#[derive(Clone, Debug, Default)]
pub struct Avoirs {
    /// Facture → total TTC de ses avoirs émis (montant positif).
    credites: BTreeMap<DocId, i64>,
    rejetees: std::collections::BTreeSet<DocId>,
}

impl Avoirs {
    pub fn de<'a>(factures: impl IntoIterator<Item = &'a Invoice>) -> Avoirs {
        let mut a = Avoirs::default();
        for i in factures {
            match i.kind {
                InvoiceKind::Credit(de) if i.counts() => {
                    *a.credites.entry(de).or_default() -= i.totals().incl;
                }
                _ if i.state() == InvoiceState::Rejected => {
                    a.rejetees.insert(i.id);
                }
                _ => {}
            }
        }
        a
    }
    /// La pièce compte dans le chiffre d'affaires.
    pub fn compte(&self, i: &Invoice) -> bool {
        i.counts() && !matches!(i.kind, InvoiceKind::Credit(de) if self.rejetees.contains(&de))
    }
    /// Ce qui reste à payer (0 pour un avoir, un brouillon, une facture rejetée ou encaissée).
    pub fn reste(&self, i: &Invoice) -> i64 {
        if !i.counts() || i.is_credit() || i.state() == InvoiceState::Cashed {
            return 0;
        }
        (i.totals().incl - self.credite(i) - i.paid()).max(0)
    }
    /// Jours de retard (échéance passée, pas entièrement payée).
    pub fn retard(&self, i: &Invoice, aujourdhui: i64) -> Option<i64> {
        (aujourdhui > i.due && self.reste(i) > 0).then(|| aujourdhui - i.due)
    }
    /// Le total TTC de ses avoirs.
    pub fn credite(&self, i: &Invoice) -> i64 {
        self.credites.get(&i.id).copied().unwrap_or(0)
    }
    /// Entièrement annulée par ses avoirs.
    pub fn annulee(&self, i: &Invoice) -> bool {
        self.credite(i) > 0 && self.credite(i) >= i.totals().incl
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PurchaseStatus {
    #[default]
    Received,
    Approved,
    Disputed,
    Paid,
}

impl PurchaseStatus {
    pub fn label(self) -> &'static str {
        match self {
            PurchaseStatus::Received => "Received",
            PurchaseStatus::Approved => "Approved",
            PurchaseStatus::Disputed => "Disputed",
            PurchaseStatus::Paid => "Paid",
        }
    }
}

/// The categories offered for a purchase (others may be typed).
pub const CATEGORIES: [&str; 7] = [
    "Freelance",
    "Subcontracting",
    "Equipment",
    "Travel",
    "Software",
    "Supplies",
    "Overheads",
];

/// A supplier's or freelancer's invoice (record `bpurchase`, Billing space).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Purchase {
    pub id: DocId,
    pub space: SpaceId,
    pub supplier: Option<ContactId>,
    pub supplier_name: String,
    pub number: String,
    pub date: i64,
    /// Reelin : à payer avant ce jour, quand la facture le dit.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub echeance: Option<i64>,
    pub excl: i64,
    pub vat: i64,
    pub description: String,
    /// A mention printed on it (`VAT not applicable, art. 293 B of the CGI`).
    pub mention: String,
    /// `None`: overheads.
    pub project: Option<PageId>,
    pub activity: Option<String>,
    /// The person it pays for (a freelancer's days), when known.
    pub person: Option<ContactId>,
    pub category: String,
    pub status: PurchaseStatus,
    pub rebill: bool,
    /// The invoice it was rebilled on.
    pub rebilled_on: Option<DocId>,
    /// Its file, kept as a sealed blob of the Billing space (`blob id`, file name).
    pub file: Option<(String, String)>,
    /// Reelin : une note de frais (qui a payé, la ventilation par taux).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frais: Option<crate::frais::Frais>,
    /// Reelin : le cachet d'un intermittent, dont le coût est tiré.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cachet: Option<crate::intermittents::Cachet>,
    pub created: Timestamp,
    pub updated: Timestamp,
}

impl Purchase {
    /// A cost of the project (a disputed one is not counted).
    pub fn counts(&self) -> bool {
        self.status != PurchaseStatus::Disputed
    }
    /// Pas encore payée ; une facture contestée attend.
    pub fn due(&self) -> bool {
        matches!(
            self.status,
            PurchaseStatus::Received | PurchaseStatus::Approved
        )
    }
}

/// Who carries a project's overrun (70b).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Carried {
    #[default]
    Agency,
    Project,
    Client,
}

/// What Billing keeps of a project of the Library (record `bproj`, Billing space).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ProjectBill {
    /// The project's page.
    pub page: PageId,
    pub space: SpaceId,
    pub carried: Carried,
    /// Its lead (the first person of the project when not set).
    pub lead: Option<MemberId>,
    /// Reelin (D-05) : doublon, fusionné dans ce dossier. Son numéro est retiré.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fusion: Option<PageId>,
    pub updated: Timestamp,
}

/// What an admin's Cleis computes for the others (record `bshared`, Billing space): each
/// project's internal cost.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Shared {
    pub space: SpaceId,
    /// Page → (internal cost, minutes by person cost, cost per activity).
    pub projects: BTreeMap<String, SharedProject>,
    pub updated: Timestamp,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SharedProject {
    pub internal_cost: i64,
    /// Activity → cost of its internal time.
    pub by_activity: BTreeMap<String, i64>,
}

// ------------------------------------------------------------------ time spent (70f)

/// A piece of work counted on a project: who, on which activity, how long.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Work {
    pub project: PageId,
    pub activity: Option<String>,
    pub member: Option<MemberId>,
    /// A freelancer or someone named, not a member.
    pub name: String,
    pub minutes: i64,
    pub day: i64,
    pub task: Option<TaskId>,
    pub event: Option<EventId>,
}

// ------------------------------------------------------------------ a project's figures

/// One line of a project's "By activity" (70b).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ActivityLine {
    pub activity: Option<String>,
    pub sold: i64,
    pub spent: i64,
    pub sale: i64,
    /// L'objectif de coût de ses lignes au devis (L-12).
    pub objectif: i64,
    pub cost: i64,
    /// Who did it: members, names.
    pub members: Vec<MemberId>,
    pub names: Vec<String>,
}

impl ActivityLine {
    /// Days spent beyond those sold (an activity of the catalog only: time without activity is
    /// not sold, so never over).
    pub fn over(&self) -> i64 {
        if self.activity.is_none() {
            return 0;
        }
        (self.spent - self.sold).max(0)
    }
}

/// What a project earns (70a, 70b).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Figures {
    pub quote: Option<DocId>,
    pub quote_status: Option<QuoteStatus>,
    pub quoted: i64,
    pub invoiced: i64,
    pub to_invoice: i64,
    pub purchases: i64,
    /// L'objectif de coût du devis (L-12) ; `None` sans devis.
    pub objectif: Option<i64>,
    /// Internal time: minutes, and their cost (`None` when the costs are not known here).
    pub internal: i64,
    pub internal_cost: Option<i64>,
    pub sold: i64,
    pub spent: i64,
    pub lines: Vec<ActivityLine>,
    /// Purchases without activity, each (description, supplier, amount).
    pub other_purchases: Vec<(String, String, i64)>,
    pub overdue: bool,
    pub cashed: i64,
}

impl Figures {
    /// La marge prévue : le devis moins son objectif de coût.
    pub fn prevue(&self) -> Option<i64> {
        Some(self.quoted - self.objectif?)
    }
    /// Ce que le dossier a coûté à ce jour : achats, frais et temps interne (`None` : le coût
    /// moyen d'une journée n'est pas connu ici).
    pub fn depense(&self) -> Option<i64> {
        Some(self.purchases + self.internal_cost?)
    }
    /// Le dossier coûte déjà sans devis signé (D4) : un achat, une commande passée (`engage`), ou
    /// trois jours de travail (`journee` en minutes). En dessous, c'est de l'avant-vente.
    pub fn a_regulariser(&self, engage: i64, journee: i64) -> bool {
        self.quote_status != Some(QuoteStatus::Signed)
            && self.invoiced == 0
            && (self.purchases > 0 || engage > 0 || self.internal >= 3 * journee)
    }
    /// La marge réelle à ce jour : le facturé moins les dépenses. `None` tant que rien n'est
    /// facturé.
    pub fn reelle(&self) -> Option<i64> {
        (self.invoiced != 0).then_some(())?;
        Some(self.invoiced - self.depense()?)
    }
    /// Le devis est entièrement facturé : la marge réelle est celle du dossier fini.
    pub fn soldee(&self) -> bool {
        self.quoted > 0 && self.invoiced >= self.quoted
    }
    pub fn over(&self) -> i64 {
        self.lines.iter().map(ActivityLine::over).sum()
    }
}

/// A project's billing status (70a), from its quotes and invoices.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ProjectStatus {
    NoQuote,
    QuoteDraft,
    QuoteSent,
    InProduction,
    ToInvoice,
    Overdue,
    Paid,
}

impl ProjectStatus {
    pub fn label(self) -> &'static str {
        match self {
            ProjectStatus::NoQuote => "No quote",
            ProjectStatus::QuoteDraft => "Quote draft",
            ProjectStatus::QuoteSent => "Quote sent",
            ProjectStatus::InProduction => "In production",
            ProjectStatus::ToInvoice => "To invoice",
            ProjectStatus::Overdue => "Overdue",
            ProjectStatus::Paid => "Paid",
        }
    }
}

/// The quote that stands for a project: the signed one, else the newest not refused.
pub fn main_quote<'a>(quotes: &[&'a Quote]) -> Option<&'a Quote> {
    quotes
        .iter()
        .filter(|q| q.status == QuoteStatus::Signed)
        .max_by_key(|q| (q.signed, q.created))
        .or_else(|| {
            quotes
                .iter()
                .filter(|q| q.status != QuoteStatus::Refused)
                .max_by_key(|q| q.created)
        })
        .copied()
}

/// Les devis qui comptent pour un dossier : tous les signés (avenants compris) ou, sans devis
/// signé, celui du dossier. Un devis remplacé par un autre se passe en « Refusé ».
pub fn devis_retenus<'a>(quotes: &[&'a Quote]) -> Vec<&'a Quote> {
    let mut v: Vec<&Quote> = quotes
        .iter()
        .copied()
        .filter(|q| q.status == QuoteStatus::Signed)
        .collect();
    if v.is_empty() {
        v.extend(main_quote(quotes));
    }
    v
}

/// Inputs of a project's figures.
pub struct Inputs<'a> {
    pub quotes: Vec<&'a Quote>,
    pub invoices: Vec<&'a Invoice>,
    pub purchases: Vec<&'a Purchase>,
    pub work: Vec<Work>,
    pub rates: &'a Rates,
    pub settings: &'a Settings,
    pub catalogue: &'a Catalogue,
    /// Le coût moyen d'une journée interne, connu des administrateurs.
    pub interne: Option<&'a CoutInterne>,
    /// The internal cost computed by an admin (`bshared`), for the others.
    pub shared: Option<&'a SharedProject>,
    pub today: i64,
}

pub fn figures(i: &Inputs) -> Figures {
    let mad = i.settings.minutes_a_day();
    let mut f = Figures::default();
    let quote = main_quote(&i.quotes);
    if let Some(q) = quote {
        f.quote = Some(q.id);
        f.quote_status = Some(q.status);
    }
    let retenus = devis_retenus(&i.quotes);
    f.quoted = retenus.iter().map(|q| q.totaux_eur().excl).sum();
    let avoirs = Avoirs::de(i.invoices.iter().copied());
    for inv in i.invoices.iter().filter(|v| avoirs.compte(v)) {
        let t = inv.totaux_eur();
        f.invoiced += t.excl;
        if inv.state() == InvoiceState::Cashed {
            f.cashed += t.excl;
        }
        if avoirs.retard(inv, i.today).is_some() {
            f.overdue = true;
        }
    }
    f.to_invoice = (f.quoted - f.invoiced).max(0);
    let mut lines: BTreeMap<Option<String>, ActivityLine> = BTreeMap::new();
    for q in &retenus {
        for (a, m) in q.sold(mad) {
            let l = lines.entry(Some(a.clone())).or_default();
            l.activity = Some(a);
            l.sold += m;
        }
        for ql in &q.lines {
            if let LineKind::Activity(a) = &ql.kind {
                lines.entry(Some(a.clone())).or_default().sale += q.eur(ql.amount());
            }
        }
        let mut total = 0;
        for o in crate::marges::objectifs(q, i.catalogue, i.rates) {
            total += o.cout;
            if let LineKind::Activity(a) = &q.lines[o.rang].kind {
                lines.entry(Some(a.clone())).or_default().objectif += o.cout;
            }
        }
        f.objectif = Some(f.objectif.unwrap_or(0) + total);
    }
    for w in &i.work {
        let l = lines.entry(w.activity.clone()).or_default();
        l.activity = w.activity.clone();
        l.spent += w.minutes;
        match w.member {
            Some(m) => {
                if !l.members.contains(&m) {
                    l.members.push(m);
                }
                // Une personne payée sur facture est comptée dans les achats.
                if i.interne.is_none_or(|c| c.interne(m)) {
                    f.internal += w.minutes;
                }
            }
            None => {
                if !w.name.is_empty() && !l.names.contains(&w.name) {
                    l.names.push(w.name.clone());
                }
            }
        }
    }
    let calcule = i.interne.map(|c| c.du_temps(&i.work, mad));
    let interne = match &calcule {
        Some(v) => v.as_ref(),
        None => i.shared,
    };
    if let Some(sh) = interne {
        f.internal_cost = Some(sh.internal_cost);
        for (a, c) in &sh.by_activity {
            if let Some(l) = lines.get_mut(&Some(a.clone())) {
                l.cost += c;
            }
        }
    }
    for p in i.purchases.iter().filter(|p| p.counts()) {
        f.purchases += p.excl;
        match &p.activity {
            Some(a) => {
                let l = lines.entry(Some(a.clone())).or_default();
                l.activity = Some(a.clone());
                l.cost += p.excl;
                if !p.supplier_name.is_empty() && !l.names.contains(&p.supplier_name) {
                    l.names.push(p.supplier_name.clone());
                }
            }
            None => f.other_purchases.push((
                if p.description.is_empty() {
                    p.category.clone()
                } else {
                    p.description.clone()
                },
                p.supplier_name.clone(),
                p.excl,
            )),
        }
    }
    f.sold = lines.values().map(|l| l.sold).sum();
    f.spent = lines.values().map(|l| l.spent).sum();
    let order: Vec<&str> = i.rates.activities.iter().map(|a| a.id.as_str()).collect();
    let mut v: Vec<ActivityLine> = lines.into_values().collect();
    v.sort_by_key(|l| {
        l.activity
            .as_deref()
            .and_then(|a| order.iter().position(|x| *x == a))
            .unwrap_or(usize::MAX)
    });
    f.lines = v;
    f
}

/// The project's status from its figures and its quotes.
pub fn status(f: &Figures, done: bool) -> ProjectStatus {
    if f.overdue {
        return ProjectStatus::Overdue;
    }
    match f.quote_status {
        None => {
            if f.invoiced > 0 {
                ProjectStatus::Paid
            } else {
                ProjectStatus::NoQuote
            }
        }
        Some(QuoteStatus::Draft) => ProjectStatus::QuoteDraft,
        Some(QuoteStatus::Sent) | Some(QuoteStatus::Refused) => ProjectStatus::QuoteSent,
        Some(QuoteStatus::Signed) => {
            if f.quoted > 0 && f.invoiced >= f.quoted && f.cashed >= f.invoiced {
                ProjectStatus::Paid
            } else if done || (f.quoted > 0 && f.invoiced >= f.quoted) {
                ProjectStatus::ToInvoice
            } else {
                ProjectStatus::InProduction
            }
        }
    }
}

#[cfg(test)]
mod essais_dossier {
    use super::*;

    #[test]
    fn un_dossier_qui_coute_sans_devis_signe_est_a_regulariser() {
        let mut f = Figures {
            internal: 900,
            ..Default::default()
        };
        assert!(!f.a_regulariser(0, 420), "deux jours : de l'avant-vente");
        assert!(f.a_regulariser(1, 420) && f.a_regulariser(0, 300));
        f.quote_status = Some(QuoteStatus::Signed);
        assert!(!f.a_regulariser(1, 300));
    }
}

// ------------------------------------------------------------------ invoices from a quote

/// The deposit invoice of a quote: one line, the share of its total.
pub fn deposit_lines(q: &Quote, pct: u32, label: &str) -> Vec<Line> {
    let t = q.totals();
    let mut out = vec![];
    for (rate, base, _) in &t.vat {
        out.push(Line {
            id: uid(),
            kind: LineKind::Text,
            description: label.to_owned(),
            unit: Unit::Flat,
            qty: 1000,
            price: arrondi(*base as i128 * pct as i128, 100),
            discount: 0,
            vat: *rate,
            ..Default::default()
        });
    }
    out
}

/// The balance of a quote: its lines, less what was already invoiced on it (one line per rate).
/// Reelin (19/12/2026) : sans les sections en option ; les remises des sections et la remise
/// commerciale du devis deviennent des lignes (`effectives`), nommées « Remise commerciale ».
/// Les avoirs émis rendent ce qu'ils annulent : un acompte annulé est de nouveau à facturer.
/// Les brouillons en préparation comptent aussi : deux factures ne demandent pas deux fois.
pub fn balance_lines(q: &Quote, invoiced: &[&Invoice], less: &str) -> Vec<Line> {
    let deja: Vec<Line> = crate::facturer::lignes_du_devis(q.id, invoiced);
    balance_after(q, &deja, less)
}

/// Le solde d'un devis dont l'acompte (`acompte`, ses lignes) vient d'être préparé avec lui.
pub fn balance_after(q: &Quote, acompte: &[Line], less: &str) -> Vec<Line> {
    let deja = totals(acompte).vat.into_iter().map(|(r, b, _)| (r, b));
    solde(q, deja.collect(), less)
}

/// Le nom de la remise du devis sur une facture ; vide sans remise.
pub fn libelle_remise(remise: u32) -> String {
    if remise > 0 {
        format!("Remise commerciale {}", pct_fr(remise))
    } else {
        String::new()
    }
}

fn solde(q: &Quote, deja: BTreeMap<u32, i64>, less: &str) -> Vec<Line> {
    let du_devis: std::collections::BTreeSet<&str> =
        q.lines.iter().map(|l| l.id.as_str()).collect();
    let mut out: Vec<Line> = effectives(&q.lines, q.remise, &libelle_remise(q.remise))
        .into_iter()
        .map(|mut l| {
            let origine = std::mem::replace(&mut l.id, uid());
            if l.kind != LineKind::Section && du_devis.contains(origine.as_str()) {
                l.du_devis = origine;
            }
            l
        })
        .collect();
    for (rate, base) in deja {
        if base > 0 {
            out.push(Line {
                id: uid(),
                kind: LineKind::Text,
                description: less.to_owned(),
                unit: Unit::Flat,
                qty: 1000,
                price: -base,
                discount: 0,
                vat: rate,
                ..Default::default()
            });
        }
    }
    out
}

/// A credit note's lines: the invoice's, negated.
pub fn credit_lines(inv: &Invoice) -> Vec<Line> {
    inv.lines
        .iter()
        .cloned()
        .map(|mut l| {
            l.id = uid();
            l.price = -l.price;
            l
        })
        .collect()
}

/// A short random id.
pub fn uid() -> String {
    uuid::Uuid::new_v4().simple().to_string()[..12].to_owned()
}

// ------------------------------------------------------------------ checks before sending (70d)

/// A mention checked before an invoice leaves (70d), and whether it is fine.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Check {
    pub label: &'static str,
    pub value: String,
    pub ok: bool,
    /// What to do when it is not.
    pub fix: &'static str,
}

/// The mentions an invoice must carry (French rules, e-invoicing 2026-2027): the company's
/// identity, the client's SIREN (a company in France), the operation, the VAT on debits
/// option, the delivery address for goods, the number in sequence.
pub fn checks(inv: &Invoice, s: &Settings, in_sequence: bool) -> Vec<Check> {
    let digits = |v: &str| v.chars().filter(char::is_ascii_digit).count();
    let mut out = vec![
        Check {
            label: "Company",
            value: s.legal_name.clone(),
            ok: !s.legal_name.trim().is_empty() && digits(&s.siren) == 9,
            fix: "Fill the company's name and SIREN in Settings › Billing",
        },
        Check {
            label: "Client SIREN",
            value: inv.client.siren.clone(),
            ok: !inv.client.pays.is_empty()
                || digits(&inv.client.siren) == 9
                || inv.client.siren.trim().is_empty()
                    && inv.client.vat_number.trim().is_empty()
                    && inv.client.legal_name.trim().is_empty(),
            fix: "Add the client's SIREN to its contact (Billing tab)",
        },
        Check {
            label: "Operation",
            value: inv.operation.label().into(),
            ok: true,
            fix: "",
        },
        Check {
            label: "VAT on debits",
            value: if inv.vat_on_debits { "Yes" } else { "No" }.into(),
            ok: true,
            fix: "",
        },
        Check {
            label: "Delivery address",
            value: match (inv.operation, inv.client.delivery.trim().is_empty()) {
                (Operation::Services, _) => "Not needed".into(),
                (_, true) => "Same as billing".into(),
                (_, false) => inv.client.delivery.clone(),
            },
            ok: inv.operation == Operation::Services || !inv.client.address.trim().is_empty(),
            fix: "Add the client's billing or delivery address",
        },
        Check {
            label: "Number",
            value: if in_sequence {
                "In sequence"
            } else {
                "Out of sequence"
            }
            .into(),
            ok: in_sequence,
            fix: "Issue the invoices in order",
        },
        Check {
            label: "Format",
            value: "Factur-X (EN 16931)".into(),
            ok: true,
            fix: "",
        },
    ];
    // A company client needs its SIREN; a private person (no legal name, no VAT number) not.
    if inv.client.pays.is_empty()
        && (!inv.client.legal_name.trim().is_empty() || !inv.client.vat_number.trim().is_empty())
    {
        out[1].ok = digits(&inv.client.siren) == 9;
    }
    out
}

// ------------------------------------------------------------------ Factur-X (EN 16931)

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn amount(c: i64) -> String {
    let sign = if c < 0 { "-" } else { "" };
    format!("{sign}{}.{:02}", c.abs() / 100, c.abs() % 100)
}

/// Un prix unitaire en millionièmes d'euro, deux décimales au moins : un prix remisé tronqué au
/// centime ne redonnerait plus le montant de sa ligne.
fn prix_unitaire(p: i128) -> String {
    let mut s = format!("{}.{:06}", p / 1_000_000, p % 1_000_000);
    while s.ends_with('0') && s.len() > s.find('.').unwrap_or(0) + 3 {
        s.pop();
    }
    s
}

fn rate(bp: u32) -> String {
    format!("{}.{:02}", bp / 100, bp % 100)
}

/// `20270108`.
pub fn ymd_compact(day: i64) -> String {
    let (y, m, d) = crate::jours::ymd(day);
    format!("{y:04}{m:02}{d:02}")
}

/// BT-3, the document's type (UNTDID 1001): 380 an invoice, 386 a deposit invoice, 381 a credit
/// note, 503 a credit note on a deposit invoice. `corrige` : la facture que l'avoir corrige.
pub fn type_code(inv: &Invoice, corrige: Option<&Invoice>) -> &'static str {
    let acompte = corrige.is_some_and(|o| matches!(o.kind, InvoiceKind::Deposit(_)));
    match inv.kind {
        InvoiceKind::Deposit(_) => "386",
        InvoiceKind::Credit(_) if acompte => "503",
        InvoiceKind::Credit(_) => "381",
        _ => "380",
    }
}

/// BT-23, the French invoicing frame ("cadre de facturation", 11/12/2026): its letter is the
/// operation (B goods, S services, M both), its digit 4 for the final invoice after a deposit,
/// 2 for an invoice already paid (F7), else 1.
pub fn business_process(inv: &Invoice) -> String {
    let letter = match inv.operation {
        Operation::Goods => 'B',
        Operation::Services => 'S',
        Operation::Both => 'M',
    };
    let digit = if matches!(inv.kind, InvoiceKind::Balance) {
        4
    } else if !inv.is_credit() && inv.totals().incl > 0 && inv.paid() >= inv.totals().incl {
        2
    } else {
        1
    };
    format!("{letter}{digit}")
}

/// The invoice as UN/CEFACT Cross Industry Invoice XML, EN 16931 profile (Factur-X 1.0): the XML
/// a Factur-X PDF carries as `factur-x.xml`. `corrige` : la facture que l'avoir corrige, citée
/// par son numéro. Un avoir (381, 503) s'écrit en montants positifs : son type dit le sens.
pub fn cii_xml(inv: &Invoice, s: &Settings, corrige: Option<&Invoice>, marque: &str) -> String {
    let t = inv.totals();
    // D-64 : la TVA suit le client, la devise est celle de la facture.
    let regime = inv.client.regime;
    let devise = if inv.etrangere() {
        inv.devise()
    } else {
        &s.currency
    };
    let tva_en_euros = inv.etrangere() && t.vat_total() != 0;
    let categorie = |taux: u32| match taux {
        0 if s.regime == Regime::Franchise => "E",
        0 => regime.categorie(inv.operation),
        _ => "S",
    };
    let hors_champ = s.regime != Regime::Franchise
        && regime.categorie(inv.operation) == "O"
        && t.vat_total() == 0;
    let exoneration = if s.regime == Regime::Franchise {
        "TVA non applicable, art. 293 B du CGI".to_owned()
    } else {
        regime.mention(inv.operation, &inv.client.mention_tva)
    };
    // BR-O-05 : hors du champ, pas de taux du tout.
    let pourcent = |cat: &str, taux: u32| {
        if cat == "O" {
            String::new()
        } else {
            format!(
                "<ram:RateApplicablePercent>{}</ram:RateApplicablePercent>",
                rate(taux)
            )
        }
    };
    let sens = if inv.is_credit() { -1 } else { 1 };
    let type_code = type_code(inv, corrige);
    let process = business_process(inv);
    let mut x = String::new();
    x.push_str(r#"<?xml version="1.0" encoding="UTF-8"?>
<rsm:CrossIndustryInvoice xmlns:rsm="urn:un:unece:uncefact:data:standard:CrossIndustryInvoice:100" xmlns:ram="urn:un:unece:uncefact:data:standard:ReusableAggregateBusinessInformationEntity:100" xmlns:qdt="urn:un:unece:uncefact:data:standard:QualifiedDataType:100" xmlns:udt="urn:un:unece:uncefact:data:standard:UnqualifiedDataType:100">
"#);
    x.push_str(&format!(
        "<rsm:ExchangedDocumentContext><ram:BusinessProcessSpecifiedDocumentContextParameter><ram:ID>{process}</ram:ID></ram:BusinessProcessSpecifiedDocumentContextParameter><ram:GuidelineSpecifiedDocumentContextParameter><ram:ID>urn:cen.eu:en16931:2017</ram:ID></ram:GuidelineSpecifiedDocumentContextParameter></rsm:ExchangedDocumentContext>\n"
    ));
    x.push_str(&format!(
        "<rsm:ExchangedDocument><ram:ID>{}</ram:ID><ram:TypeCode>{type_code}</ram:TypeCode><ram:IssueDateTime><udt:DateTimeString format=\"102\">{}</udt:DateTimeString></ram:IssueDateTime>",
        xml_escape(&inv.number),
        ymd_compact(inv.date)
    ));
    // Les mentions, avec leur code (UNTDID 4451) quand elles en ont un : PMD pénalités de retard,
    // AAB escompte.
    let notes = [
        (!s.penalties.is_empty())
            .then(|| (format!("Pénalités de retard : {}", s.penalties), "PMD")),
        (!s.escompte.is_empty()).then(|| (s.escompte.clone(), "AAB")),
        (!exoneration.is_empty()).then(|| (exoneration.clone(), "")),
        inv.vat_on_debits.then(|| {
            (
                "Option pour le paiement de la TVA d'après les débits".to_owned(),
                "",
            )
        }),
    ];
    for (note, code) in notes.into_iter().flatten() {
        x.push_str(&format!(
            "<ram:IncludedNote><ram:Content>{}</ram:Content>",
            xml_escape(&note)
        ));
        if !code.is_empty() {
            x.push_str(&format!("<ram:SubjectCode>{code}</ram:SubjectCode>"));
        }
        x.push_str("</ram:IncludedNote>");
    }
    x.push_str("</rsm:ExchangedDocument>\n<rsm:SupplyChainTradeTransaction>\n");
    let mut n = 0;
    // Reelin (19/12/2026) : les lignes telles qu'elles comptent (sans les options, remises des
    // sections en lignes négatives) ; une ligne offerte a un prix net nul.
    let lignes = effectives(&inv.lines, 0, "Remise");
    for l in lignes
        .iter()
        .filter(|l| !matches!(l.kind, LineKind::Section | LineKind::Note))
    {
        n += 1;
        let net_price = if l.offert {
            0
        } else {
            l.price as i128 * (10_000 - l.discount.min(10_000) as i128)
        };
        // Un prix unitaire ne se met pas en négatif (EN 16931, BR-27) : une remise ou une
        // reprise passe par la quantité.
        let (net_price, qty) = match net_price * i128::from(sens) {
            p if p < 0 => (-p, -l.qty),
            p => (p, l.qty),
        };
        let cat = categorie(l.vat);
        x.push_str(&format!(
            "<ram:IncludedSupplyChainTradeLineItem><ram:AssociatedDocumentLineDocument><ram:LineID>{n}</ram:LineID></ram:AssociatedDocumentLineDocument><ram:SpecifiedTradeProduct><ram:Name>{}</ram:Name></ram:SpecifiedTradeProduct><ram:SpecifiedLineTradeAgreement><ram:NetPriceProductTradePrice><ram:ChargeAmount>{}</ram:ChargeAmount></ram:NetPriceProductTradePrice></ram:SpecifiedLineTradeAgreement><ram:SpecifiedLineTradeDelivery><ram:BilledQuantity unitCode=\"{}\">{}{}.{:03}</ram:BilledQuantity></ram:SpecifiedLineTradeDelivery><ram:SpecifiedLineTradeSettlement><ram:ApplicableTradeTax><ram:TypeCode>VAT</ram:TypeCode><ram:CategoryCode>{cat}</ram:CategoryCode>{}</ram:ApplicableTradeTax><ram:SpecifiedTradeSettlementLineMonetarySummation><ram:LineTotalAmount>{}</ram:LineTotalAmount></ram:SpecifiedTradeSettlementLineMonetarySummation></ram:SpecifiedLineTradeSettlement></ram:IncludedSupplyChainTradeLineItem>\n",
            xml_escape(if l.description.is_empty() { "-" } else { &l.description }),
            prix_unitaire(net_price),
            match l.unit {
                Unit::Day => "DAY",
                Unit::Hour => "HUR",
                Unit::Flat => "C62",
            },
            if qty < 0 { "-" } else { "" },
            qty.abs() / 1000,
            qty.abs() % 1000,
            pourcent(cat, l.vat),
            amount(l.amount() * sens)
        ));
    }
    let party = |role: &str,
                 name: &str,
                 siren: &str,
                 vat: &str,
                 address: &str,
                 email: &str,
                 pays: &str,
                 marque: &str| {
        let etranger = !pays.is_empty();
        let siren = if etranger { "" } else { siren };
        let mut p = format!("<ram:{role}><ram:Name>{}</ram:Name>", xml_escape(name));
        let siren: String = siren.chars().filter(char::is_ascii_digit).collect();
        // BT-28 : le nom commercial, sous le numéro de la société.
        let marque = marque.trim();
        if !siren.is_empty() || !marque.is_empty() {
            p.push_str("<ram:SpecifiedLegalOrganization>");
            if !siren.is_empty() {
                p.push_str(&format!("<ram:ID schemeID=\"0002\">{siren}</ram:ID>"));
            }
            if !marque.is_empty() {
                p.push_str(&format!(
                    "<ram:TradingBusinessName>{}</ram:TradingBusinessName>",
                    xml_escape(marque)
                ));
            }
            p.push_str("</ram:SpecifiedLegalOrganization>");
        }
        let (line, post, city) = split_address(address);
        p.push_str(&format!(
            "<ram:PostalTradeAddress><ram:PostcodeCode>{}</ram:PostcodeCode><ram:LineOne>{}</ram:LineOne><ram:CityName>{}</ram:CityName><ram:CountryID>{}</ram:CountryID></ram:PostalTradeAddress>",
            xml_escape(&post),
            xml_escape(&line),
            xml_escape(&city),
            pays_iso(pays)
        ));
        // L'adresse de facturation électronique d'une entreprise française est son SIREN (0225) ;
        // sans lui, l'e-mail.
        let adresse = match (siren.is_empty(), email.is_empty()) {
            (false, _) => Some(("0225", siren.as_str())),
            (true, false) => Some(("EM", email)),
            _ => None,
        };
        if let Some((schema, a)) = adresse {
            p.push_str(&format!(
                "<ram:URIUniversalCommunication><ram:URIID schemeID=\"{schema}\">{}</ram:URIID></ram:URIUniversalCommunication>",
                xml_escape(a)
            ));
        }
        // BR-O-02 : une facture hors du champ de la TVA ne porte aucun numéro de TVA.
        let vat: String = if hors_champ {
            String::new()
        } else {
            vat.chars().filter(|c| !c.is_whitespace()).collect()
        };
        if !vat.is_empty() {
            p.push_str(&format!(
                "<ram:SpecifiedTaxRegistration><ram:ID schemeID=\"VA\">{}</ram:ID></ram:SpecifiedTaxRegistration>",
                xml_escape(&vat)
            ));
        }
        p.push_str(&format!("</ram:{role}>"));
        p
    };
    x.push_str("<ram:ApplicableHeaderTradeAgreement>");
    x.push_str(&party(
        "SellerTradeParty",
        &s.legal_name,
        &s.siren,
        &s.vat_number,
        &s.address,
        "",
        "",
        marque,
    ));
    x.push_str(&party(
        "BuyerTradeParty",
        if inv.client.legal_name.is_empty() {
            &inv.client.name
        } else {
            &inv.client.legal_name
        },
        &inv.client.siren,
        &inv.client.vat_number,
        &inv.client.address,
        &inv.client.email,
        &inv.client.pays,
        "",
    ));
    if !inv.client.purchase_order.is_empty() {
        x.push_str(&format!(
            "<ram:BuyerOrderReferencedDocument><ram:IssuerAssignedID>{}</ram:IssuerAssignedID></ram:BuyerOrderReferencedDocument>",
            xml_escape(&inv.client.purchase_order)
        ));
    }
    x.push_str("</ram:ApplicableHeaderTradeAgreement>\n");
    if inv.operation != Operation::Services && !inv.client.delivery.trim().is_empty() {
        let (line, post, city) = split_address(&inv.client.delivery);
        x.push_str(&format!(
            "<ram:ApplicableHeaderTradeDelivery><ram:ShipToTradeParty><ram:PostalTradeAddress><ram:PostcodeCode>{}</ram:PostcodeCode><ram:LineOne>{}</ram:LineOne><ram:CityName>{}</ram:CityName><ram:CountryID>{}</ram:CountryID></ram:PostalTradeAddress></ram:ShipToTradeParty></ram:ApplicableHeaderTradeDelivery>\n",
            xml_escape(&post),
            xml_escape(&line),
            xml_escape(&city),
            pays_iso(&inv.client.pays)
        ));
    } else {
        x.push_str("<ram:ApplicableHeaderTradeDelivery/>\n");
    }
    x.push_str(&format!(
        "<ram:ApplicableHeaderTradeSettlement>{}<ram:InvoiceCurrencyCode>{}</ram:InvoiceCurrencyCode>",
        if tva_en_euros {
            "<ram:TaxCurrencyCode>EUR</ram:TaxCurrencyCode>"
        } else {
            ""
        },
        xml_escape(devise)
    ));
    if !s.iban.trim().is_empty() {
        x.push_str(&format!(
            "<ram:SpecifiedTradeSettlementPaymentMeans><ram:TypeCode>58</ram:TypeCode><ram:PayeePartyCreditorFinancialAccount><ram:IBANID>{}</ram:IBANID></ram:PayeePartyCreditorFinancialAccount></ram:SpecifiedTradeSettlementPaymentMeans>",
            xml_escape(&s.iban.replace(' ', ""))
        ));
    }
    for (r, base, vat) in &t.vat {
        let cat = categorie(*r);
        x.push_str(&format!(
            "<ram:ApplicableTradeTax><ram:CalculatedAmount>{}</ram:CalculatedAmount><ram:TypeCode>VAT</ram:TypeCode>{}<ram:BasisAmount>{}</ram:BasisAmount><ram:CategoryCode>{cat}</ram:CategoryCode>{}{}</ram:ApplicableTradeTax>",
            amount(*vat * sens),
            if exoneration.is_empty() || cat == "S" {
                String::new()
            } else {
                format!(
                    "<ram:ExemptionReason>{}</ram:ExemptionReason>",
                    xml_escape(&exoneration)
                )
            },
            amount(*base * sens),
            if inv.vat_on_debits && cat == "S" {
                "<ram:DueDateTypeCode>5</ram:DueDateTypeCode>"
            } else if cat == "S" {
                "<ram:DueDateTypeCode>72</ram:DueDateTypeCode>"
            } else {
                ""
            },
            pourcent(cat, *r)
        ));
    }
    x.push_str(&format!(
        "<ram:SpecifiedTradePaymentTerms><ram:Description>{}</ram:Description><ram:DueDateDateTime><udt:DateTimeString format=\"102\">{}</udt:DateTimeString></ram:DueDateDateTime></ram:SpecifiedTradePaymentTerms>",
        xml_escape(&inv.conditions_paiement(s, false)),
        ymd_compact(inv.due)
    ));
    let (excl, vat, incl) = (t.excl * sens, t.vat_total() * sens, t.incl * sens);
    let paid = inv.paid() * sens;
    x.push_str(&format!(
        "<ram:SpecifiedTradeSettlementHeaderMonetarySummation><ram:LineTotalAmount>{}</ram:LineTotalAmount><ram:TaxBasisTotalAmount>{}</ram:TaxBasisTotalAmount><ram:TaxTotalAmount currencyID=\"{}\">{}</ram:TaxTotalAmount>{}<ram:GrandTotalAmount>{}</ram:GrandTotalAmount><ram:TotalPrepaidAmount>{}</ram:TotalPrepaidAmount><ram:DuePayableAmount>{}</ram:DuePayableAmount></ram:SpecifiedTradeSettlementHeaderMonetarySummation>",
        amount(excl),
        amount(excl),
        xml_escape(devise),
        amount(vat),
        if tva_en_euros {
            format!(
                "<ram:TaxTotalAmount currencyID=\"EUR\">{}</ram:TaxTotalAmount>",
                amount(inv.totaux_eur().vat_total() * sens)
            )
        } else {
            String::new()
        },
        amount(incl),
        amount(paid),
        amount(incl - paid)
    ));
    if let Some(o) = corrige {
        x.push_str(&format!(
            "<ram:InvoiceReferencedDocument><ram:IssuerAssignedID>{}</ram:IssuerAssignedID><ram:FormattedIssueDateTime><qdt:DateTimeString format=\"102\">{}</qdt:DateTimeString></ram:FormattedIssueDateTime></ram:InvoiceReferencedDocument>",
            xml_escape(&o.number),
            ymd_compact(o.date)
        ));
    }
    x.push_str("</ram:ApplicableHeaderTradeSettlement>\n</rsm:SupplyChainTradeTransaction>\n</rsm:CrossIndustryInvoice>\n");
    x
}

fn pays_iso(p: &str) -> String {
    if p.is_empty() {
        "FR".into()
    } else {
        xml_escape(p)
    }
}

/// `8 rue de l'Exemple, 69002 Lyon` → (street, postcode, city).
pub fn split_address(a: &str) -> (String, String, String) {
    let flat = a.replace('\n', ", ");
    let parts: Vec<&str> = flat
        .split(',')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .collect();
    for (i, p) in parts.iter().enumerate().rev() {
        let mut w = p.splitn(2, ' ');
        let first = w.next().unwrap_or("");
        if first.len() == 5 && first.chars().all(|c| c.is_ascii_digit()) {
            let street = parts[..i].join(", ");
            return (street, first.into(), w.next().unwrap_or("").trim().into());
        }
    }
    (flat.trim().to_owned(), String::new(), String::new())
}

// ------------------------------------------------------------------ the company's details on a contact (70g)

/// What an invoice needs of a company, kept on its contact (70g); a freelancer's rate too.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ContactBilling {
    pub legal_name: String,
    pub siren: String,
    pub siret: String,
    pub vat_number: String,
    pub head_office: String,
    pub billing_address: String,
    /// Empty: same as billing.
    pub delivery_address: String,
    pub payment_terms: String,
    /// Where its invoices are sent (else the contact's first e-mail).
    pub invoice_email: String,
    /// Basis points; `None`: the company's default.
    pub vat_rate: Option<u32>,
    pub operation: Operation,
    pub purchase_order: bool,
    /// A freelancer's purchase rate.
    pub rate_day: Option<i64>,
    pub rate_hour: Option<i64>,
}

impl ContactBilling {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(kind: LineKind, qty: i64, price: i64, vat: u32) -> Line {
        Line {
            id: uid(),
            kind,
            description: "x".into(),
            unit: Unit::Day,
            qty,
            price,
            discount: 0,
            vat,
            ..Default::default()
        }
    }

    #[test]
    fn numbers_follow_without_gaps() {
        assert_eq!(number("D-{YYYY}-{###}", 2027, 41), "D-2027-041");
        assert_eq!(number("F-{YY}{####}", 2027, 7), "F-270007");
        assert_eq!(
            next_number("F-{YYYY}-{####}", 2027, ["F-2027-0001", "F-2027-0002"]),
            "F-2027-0003"
        );
        // After the highest, whatever came before (an earlier tool's numbers).
        assert_eq!(
            next_number("F-{YYYY}-{####}", 2027, ["F-2027-0012", "F-2026-0040"]),
            "F-2027-0013"
        );
        assert_eq!(counter_of("D-{YY}{###}", 2027, "D-27041"), Some(41));
    }

    #[test]
    fn quote_totals_and_sold_days() {
        let q = Quote {
            lines: vec![
                Line {
                    kind: LineKind::Section,
                    ..Default::default()
                },
                line(LineKind::Activity("cam".into()), 3000, 65_000, 2000),
                line(LineKind::Activity("edit".into()), 3000, 55_000, 2000),
                line(LineKind::Activity("pm".into()), 2000, 60_000, 2000),
            ],
            ..Default::default()
        };
        let t = q.totals();
        assert_eq!(t.excl, 480_000);
        assert_eq!(t.vat_total(), 96_000);
        assert_eq!(t.incl, 576_000);
        assert_eq!(q.sold(420)["cam"], 3 * 420);
        let dep = deposit_lines(&q, 30, "Deposit 30 %");
        assert_eq!(totals(&dep).incl, 172_800);
    }

    #[test]
    fn a_project_earns() {
        let settings = Settings::default();
        let rates = Rates {
            activities: vec![
                Activity {
                    id: "cam".into(),
                    name: "Camera operator".into(),
                    day: Some(65_000),
                    ..Default::default()
                },
                Activity {
                    id: "edit".into(),
                    name: "Editing".into(),
                    day: Some(55_000),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        let hugo = MemberId::new();
        let interne = CoutInterne {
            jour: Some(32_000),
            ..Default::default()
        };
        let catalogue = Catalogue::default();
        let page = PageId::new();
        let q = Quote {
            id: doc_id(),
            status: QuoteStatus::Signed,
            project: Some(page),
            lines: vec![
                line(LineKind::Activity("cam".into()), 3000, 65_000, 2000),
                line(LineKind::Activity("edit".into()), 3000, 55_000, 2000),
            ],
            ..Default::default()
        };
        let p = Purchase {
            excl: 120_000,
            activity: Some("cam".into()),
            supplier_name: "Nadia Petit".into(),
            ..Default::default()
        };
        let work = vec![Work {
            project: page,
            activity: Some("edit".into()),
            member: Some(hugo),
            name: String::new(),
            minutes: 4 * 420 + 210,
            day: 0,
            task: None,
            event: None,
        }];
        let f = figures(&Inputs {
            quotes: vec![&q],
            invoices: vec![],
            purchases: vec![&p],
            work,
            rates: &rates,
            settings: &settings,
            catalogue: &catalogue,
            interne: Some(&interne),
            shared: None,
            today: 0,
        });
        assert_eq!(f.quoted, 360_000);
        // Objectif : 75 % du devis. Rien n'est facturé, la marge réelle attend.
        assert_eq!(f.objectif, Some(270_000));
        assert_eq!(f.prevue(), Some(90_000));
        assert_eq!(f.internal_cost, Some(144_000));
        assert_eq!(f.depense(), Some(264_000));
        assert_eq!(f.reelle(), None);
        let edit = f
            .lines
            .iter()
            .find(|l| l.activity.as_deref() == Some("edit"))
            .unwrap();
        assert_eq!(edit.over(), 3 * 420 / 2);
        assert_eq!(status(&f, false), ProjectStatus::InProduction);
    }

    #[test]
    fn factur_x_xml_and_back() {
        let s = Settings {
            legal_name: "Example Studio SAS".into(),
            siren: "900990042".into(),
            vat_number: "FR 34 900990042".into(),
            address: "8 rue de l'Exemple, 69002 Lyon".into(),
            ..Default::default()
        };
        let inv = Invoice {
            number: "F-2027-0012".into(),
            date: crate::jours::days_from_ymd(2027, 1, 8).unwrap(),
            due: crate::jours::days_from_ymd(2027, 2, 7).unwrap(),
            client: Party {
                legal_name: "Example Bank SA".into(),
                siren: "900 990 001".into(),
                address: "4 rue de l'Exemple, 75002 Paris".into(),
                ..Default::default()
            },
            lines: vec![line(LineKind::Text, 1000, 144_000, 2000)],
            ..Default::default()
        };
        let x = cii_xml(&inv, &s, None, "");
        assert!(
            x.contains("<ram:GrandTotalAmount>1728.00</ram:GrandTotalAmount>"),
            "{x}"
        );
        assert!(x.contains("schemeID=\"0002\">900990001<"));
        assert!(x.contains("<ram:CityName>Paris</ram:CityName>"));
        // BT-23 before the profile, BT-3 by the kind of document.
        assert!(
            x.contains("<ram:BusinessProcessSpecifiedDocumentContextParameter><ram:ID>S1</ram:ID>")
        );
        assert!(x.contains("<ram:TypeCode>380</ram:TypeCode>"));
        let payee = Invoice {
            payments: vec![Payment {
                cents: inv.totals().incl,
                ..Default::default()
            }],
            ..inv.clone()
        };
        assert_eq!(business_process(&payee), "S2");
        let deposit = Invoice {
            kind: InvoiceKind::Deposit(30),
            ..inv.clone()
        };
        assert!(cii_xml(&deposit, &s, None, "").contains("<ram:TypeCode>386</ram:TypeCode>"));
        let balance = Invoice {
            kind: InvoiceKind::Balance,
            operation: Operation::Both,
            ..inv.clone()
        };
        assert!(cii_xml(&balance, &s, None, "").contains("<ram:ID>M4</ram:ID>"));
        let credit = Invoice {
            kind: InvoiceKind::Credit(doc_id()),
            lines: credit_lines(&inv),
            ..inv.clone()
        };
        let c = cii_xml(&credit, &s, Some(&inv), "");
        assert!(c.contains("<ram:TypeCode>381</ram:TypeCode>"));
        assert!(c.contains("<ram:GrandTotalAmount>1728.00</ram:GrandTotalAmount>"));
        assert!(c.contains("<ram:InvoiceReferencedDocument><ram:IssuerAssignedID>F-2027-0012<"));
        assert!(!c.contains(">-"), "un avoir s'écrit en positif");
        assert!(
            cii_xml(&credit, &s, None, "Superficiel")
                .contains("<ram:TradingBusinessName>Superficiel</ram:TradingBusinessName>")
        );
        assert!(
            cii_xml(&credit, &s, Some(&deposit), "").contains("<ram:TypeCode>503</ram:TypeCode>")
        );
        let p = crate::electronique::lire_cii(&x).unwrap().achat(doc_id());
        assert_eq!(p.number, "F-2027-0012");
        assert_eq!(p.supplier_name, "Example Studio SAS");
        assert_eq!((p.excl, p.vat), (144_000, 28_800));
        assert_eq!(p.date, inv.date);
        assert!(checks(&inv, &s, true).iter().all(|c| c.ok));
        let mut bad = inv.clone();
        bad.client.siren.clear();
        assert!(!checks(&bad, &s, true)[1].ok);
    }
}

/// Reelin (maquette « DevisEditeur2 », 19/12/2026) : sections, sous-sections, ligne offerte,
/// section en option, remise de section et remise commerciale.
#[cfg(test)]
mod tests_devis_editeur {
    use super::*;

    fn section(nom: &str, sous: bool) -> Line {
        Line {
            id: nom.into(),
            kind: LineKind::Section,
            description: nom.into(),
            sous,
            ..Default::default()
        }
    }
    fn ligne(nom: &str, qty: i64, prix: i64) -> Line {
        Line {
            id: nom.into(),
            kind: LineKind::Text,
            description: nom.into(),
            unit: Unit::Day,
            qty: qty * 1000,
            price: prix * 100,
            vat: 2000,
            ..Default::default()
        }
    }

    fn devis() -> Vec<Line> {
        vec![
            section("Préparation", false),
            ligne("Chef de projet", 1, 570),
            ligne("Repérages", 1, 570),
            section("Tournage", false),
            section("Équipe", true),
            ligne("Réalisateur", 2, 950),
            ligne("Chef opérateur", 2, 750),
            Line {
                offert: true,
                ..ligne("Photographe", 1, 400)
            },
            section("Matériel", true),
            ligne("Caméra", 2, 650),
            Line {
                discount: 2000,
                ..ligne("Lumière", 2, 280)
            },
            section("Post-production", false),
            ligne("Montage", 4, 550),
            ligne("Étalonnage", 1, 600),
            Line {
                option: true,
                ..section("Options", false)
            },
            Line {
                unit: Unit::Flat,
                ..ligne("Version anglaise", 1, 1200)
            },
        ]
    }

    #[test]
    fn blocs_et_sous_totaux() {
        let l = devis();
        assert_eq!(fin_section(&l, 0), 3);
        assert_eq!(fin_section(&l, 3), 11);
        assert_eq!(fin_section(&l, 4), 8);
        assert_eq!(section_de(&l, 6), Some(4));
        assert_eq!(section_de(&l, 0), None);
        assert_eq!(sous_total(&l, 0), 114_000);
        assert_eq!(sous_total(&l, 4), 340_000);
        assert_eq!(sous_total(&l, 8), 174_800);
        assert_eq!(sous_total(&l, 3), 514_800);
        assert_eq!(sous_total(&l, 14), 120_000);
    }

    #[test]
    fn totaux_de_la_maquette() {
        let l = devis();
        let t = totals_remise(&l, 500);
        // (La maquette comptait 3 100 pour la post-production ; ses deux lignes font 2 800.)
        assert_eq!(t.excl + t.remise, 908_800);
        assert_eq!(t.remise, 45_440);
        assert_eq!(t.excl, 863_360);
        assert_eq!(t.vat, vec![(2000, 863_360, 172_672)]);
        assert_eq!(t.incl, 1_036_032);
        assert_eq!(t.options, 120_000);
        // Sans remise, l'option reste hors total.
        assert_eq!(totals(&l).excl, 908_800);
    }

    #[test]
    fn remise_de_section_et_solde() {
        let mut l = devis();
        l[11].discount = 1000; // Post-production − 10 %.
        assert_eq!(sous_total(&l, 11), 280_000 - 28_000);
        let q = Quote {
            lines: l,
            remise: 500,
            ..Default::default()
        };
        let solde = balance_lines(&q, &[], "Déjà facturé");
        assert!(!solde.iter().any(|x| x.description == "Version anglaise"));
        assert!(
            solde
                .iter()
                .any(|x| x.description == "Remise commerciale 5 %")
        );
        assert_eq!(totals(&solde).excl, q.totals().excl);
        assert_eq!(pct_fr(250), "2,5 %");
    }

    fn noms(l: &[Line]) -> Vec<&str> {
        l.iter().map(|x| x.description.as_str()).collect()
    }

    #[test]
    fn une_section_emmene_ses_lignes() {
        // Post-production (11..14) glissée sur une ligne de Tournage : elle passe avant Tournage.
        let mut l = devis();
        let pos = deplacer(&mut l, 11, 6);
        assert_eq!(pos, 3);
        assert_eq!(noms(&l)[3..6], ["Post-production", "Montage", "Étalonnage"]);
        assert_eq!(l[6].description, "Tournage");
        // Préparation glissée sur Étalonnage (après Tournage) : elle se pose après Tournage.
        let mut l = devis();
        let pos = deplacer(&mut l, 0, 9);
        assert_eq!(
            noms(&l)[pos..pos + 3],
            ["Préparation", "Chef de projet", "Repérages"]
        );
        assert_eq!(l[pos - 1].description, "Lumière");
        // Une ligne seule se déplace comme avant.
        let mut l = devis();
        assert_eq!(deplacer(&mut l, 1, 2), 2);
        assert_eq!(noms(&l)[1..3], ["Repérages", "Chef de projet"]);
        // Une sous-section reste dans sa section.
        let mut l = devis();
        let pos = deplacer(&mut l, 8, 4);
        assert_eq!(pos, 4);
        assert_eq!(noms(&l)[3..6], ["Tournage", "Matériel", "Caméra"]);
        // Viser son propre bloc ne fait rien.
        let mut l = devis();
        assert_eq!(deplacer(&mut l, 3, 6), 3);
        assert_eq!(l, devis());
    }

    /// Audit du 24/12/2026 : remise et option au solde, acompte annulé, reste à payer.
    #[test]
    fn avoirs_et_solde_justes() {
        let ligne = |prix: i64| Line {
            kind: LineKind::Text,
            unit: Unit::Flat,
            qty: 1000,
            price: prix,
            vat: 2000,
            ..Default::default()
        };
        let id = doc_id();
        let emise = |kind, lines| Invoice {
            id: doc_id(),
            quote: Some(id),
            kind,
            lines,
            steps: vec![Step {
                state: InvoiceState::Issued,
                ..Default::default()
            }],
            ..Default::default()
        };
        // 1 000 € remisés de 10 %, dernière section en option : acompte 270, solde 630.
        let q = Quote {
            id,
            lines: vec![
                ligne(100_000),
                Line {
                    kind: LineKind::Section,
                    option: true,
                    ..Default::default()
                },
                ligne(50_000),
            ],
            remise: 1000,
            ..Default::default()
        };
        let dl = deposit_lines(&q, 30, "Acompte");
        assert_eq!(totals(&dl).excl, 27_000);
        assert_eq!(totals(&balance_after(&q, &dl, "Moins")).excl, 63_000);
        // L'acompte annulé par un avoir est de nouveau à facturer.
        let acompte = emise(InvoiceKind::Deposit(30), dl);
        let avoir = emise(InvoiceKind::Credit(acompte.id), credit_lines(&acompte));
        assert_eq!(totals(&balance_lines(&q, &[&acompte], "M")).excl, 63_000);
        assert_eq!(
            totals(&balance_lines(&q, &[&acompte, &avoir], "M")).excl,
            90_000
        );
        // Annulée : plus rien à encaisser, aucun retard. Un avoir partiel réduit le reste.
        let a = Avoirs::de([&acompte, &avoir]);
        assert_eq!((a.reste(&acompte), a.retard(&acompte, 99)), (0, None));
        assert!(a.annulee(&acompte));
        let geste = emise(InvoiceKind::Credit(acompte.id), vec![ligne(-7_000)]);
        assert_eq!(Avoirs::de([&acompte, &geste]).reste(&acompte), 24_000);
        // Rejetée et annulée : aucune des deux ne compte.
        let mut rejetee = acompte.clone();
        rejetee.steps.push(Step {
            state: InvoiceState::Rejected,
            ..Default::default()
        });
        let a = Avoirs::de([&rejetee, &avoir]);
        assert!(!a.compte(&rejetee) && !a.compte(&avoir));
        // Au demi-centime, l'avoir annule la TVA de sa facture.
        let f = emise(
            InvoiceKind::Full,
            vec![Line {
                vat: 1000,
                ..ligne(10_005)
            }],
        );
        let c = emise(InvoiceKind::Credit(f.id), credit_lines(&f));
        assert_eq!(f.totals().incl, -c.totals().incl);
        // Prix remisé du Factur-X : assez de décimales pour redonner la ligne.
        assert_eq!(prix_unitaire(33 * 9_000), "0.297");
        assert_eq!(prix_unitaire(65_000 * 10_000), "650.00");
    }

    #[test]
    fn factur_x_d_un_client_etranger() {
        let s = Settings {
            legal_name: "Example Studio".into(),
            siren: "900990042".into(),
            vat_number: "FR00900990042".into(),
            address: "8 rue de l'Exemple, 69002 Lyon".into(),
            ..Default::default()
        };
        let mut inv = Invoice {
            number: "F-1".into(),
            devise: "USD".into(),
            cours: 10_412,
            client: Party {
                name: "Example Ltd".into(),
                pays: "GB".into(),
                regime: RegimeTva::Hors,
                vat_number: "GB900990001".into(),
                ..Default::default()
            },
            lines: vec![Line {
                kind: LineKind::Text,
                description: "Film".into(),
                qty: 1000,
                price: 98_914,
                ..Default::default()
            }],
            ..Default::default()
        };
        let x = cii_xml(&inv, &s, None, "");
        assert!(x.contains("<ram:InvoiceCurrencyCode>USD<"));
        assert!(x.contains("<ram:CountryID>GB<") && x.contains("<ram:CountryID>FR<"));
        assert!(x.contains("<ram:CategoryCode>O<") && x.contains("article 259-1"));
        assert!(!x.contains("RateApplicablePercent") && !x.contains("schemeID=\"VA\""));
        assert!(!x.contains("TaxCurrencyCode"));
        // Un client à la TVA française qui paie en dollars : la TVA aussi en euros.
        inv.client.regime = RegimeTva::France;
        inv.lines[0].vat = 2000;
        let x = cii_xml(&inv, &s, None, "");
        assert!(x.contains("<ram:TaxCurrencyCode>EUR<"));
        assert!(x.contains("currencyID=\"USD\">197.83<"));
        assert!(x.contains("currencyID=\"EUR\">190.00<"));
        inv.client.regime = RegimeTva::Union;
        inv.lines[0].vat = 0;
        let x = cii_xml(&inv, &s, None, "");
        assert!(x.contains("<ram:CategoryCode>AE<") && x.contains("Autoliquidation"));
        assert!(x.contains("schemeID=\"VA\">FR00900990042<"));
    }
}
