//! Devise d'une pièce, régime de TVA du client et langue du document (décision privée D-64).
//!
//! Un devis ou une facture porte sa devise et son cours (dix-millièmes d'unité pour un euro,
//! 10 412 : 1 € = 1,0412 $), notés sur la pièce. Le catalogue, les coûts, les marges et le
//! Pilotage restent en euros : ils lisent la pièce au cours noté.

use crate::facturation::{Invoice, Line, LineKind, Operation, Party, Quote, Totals, arrondi};
use crate::ids::{SpaceId, Timestamp};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;

/// Les devises proposées.
pub const DEVISES: [(&str, &str); 4] = [
    ("EUR", "Euro"),
    ("USD", "Dollar américain"),
    ("GBP", "Livre sterling"),
    ("CHF", "Franc suisse"),
];

/// Quelques pays, le code à deux lettres et le nom imprimé.
pub const PAYS: [(&str, &str); 34] = [
    ("FR", "France"),
    ("DE", "Allemagne"),
    ("AT", "Autriche"),
    ("BE", "Belgique"),
    ("BG", "Bulgarie"),
    ("CY", "Chypre"),
    ("HR", "Croatie"),
    ("DK", "Danemark"),
    ("ES", "Espagne"),
    ("EE", "Estonie"),
    ("FI", "Finlande"),
    ("GR", "Grèce"),
    ("HU", "Hongrie"),
    ("IE", "Irlande"),
    ("IT", "Italie"),
    ("LV", "Lettonie"),
    ("LT", "Lituanie"),
    ("LU", "Luxembourg"),
    ("MT", "Malte"),
    ("NL", "Pays-Bas"),
    ("PL", "Pologne"),
    ("PT", "Portugal"),
    ("CZ", "Tchéquie"),
    ("RO", "Roumanie"),
    ("SK", "Slovaquie"),
    ("SI", "Slovénie"),
    ("SE", "Suède"),
    ("CA", "Canada"),
    ("US", "États-Unis"),
    ("JP", "Japon"),
    ("MC", "Monaco"),
    ("GB", "Royaume-Uni"),
    ("CH", "Suisse"),
    ("AE", "Émirats arabes unis"),
];

/// Les pays de l'Union dans `PAYS` (France et Monaco, au régime français, à part).
const UNION: [&str; 26] = [
    "DE", "AT", "BE", "BG", "CY", "HR", "DK", "ES", "EE", "FI", "GR", "HU", "IE", "IT", "LV", "LT",
    "LU", "MT", "NL", "PL", "PT", "CZ", "RO", "SK", "SI", "SE",
];

pub fn pays_nom(code: &str) -> &str {
    let code = if code.is_empty() { "FR" } else { code };
    PAYS.iter()
        .find(|(c, _)| *c == code)
        .map_or(code, |(_, n)| *n)
}

/// La TVA d'un client.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RegimeTva {
    /// TVA française, au taux de la ligne.
    #[default]
    France,
    /// Professionnel de l'Union européenne : autoliquidation.
    Union,
    /// Hors de l'Union européenne.
    Hors,
    /// Une autre exonération : sa mention se tape.
    Autre,
}

impl RegimeTva {
    pub const TOUS: [RegimeTva; 4] = [
        RegimeTva::France,
        RegimeTva::Union,
        RegimeTva::Hors,
        RegimeTva::Autre,
    ];
    pub fn nom(self) -> &'static str {
        match self {
            RegimeTva::France => "TVA française",
            RegimeTva::Union => "Union européenne, autoliquidation",
            RegimeTva::Hors => "Hors Union européenne",
            RegimeTva::Autre => "Autre exonération",
        }
    }
    pub fn cle(self) -> &'static str {
        match self {
            RegimeTva::France => "france",
            RegimeTva::Union => "union",
            RegimeTva::Hors => "hors",
            RegimeTva::Autre => "autre",
        }
    }
    pub fn de_cle(c: &str) -> RegimeTva {
        Self::TOUS
            .into_iter()
            .find(|r| r.cle() == c)
            .unwrap_or_default()
    }
    /// Ce que propose le pays d'un client professionnel.
    pub fn du_pays(code: &str) -> RegimeTva {
        match code {
            "" | "FR" | "MC" => RegimeTva::France,
            c if UNION.contains(&c) => RegimeTva::Union,
            _ => RegimeTva::Hors,
        }
    }
    /// La mention imprimée ; vide : aucune.
    pub fn mention(self, operation: Operation, tapee: &str) -> String {
        if !tapee.trim().is_empty() && self != RegimeTva::France {
            return tapee.trim().to_owned();
        }
        match (self, operation) {
            (RegimeTva::Union, Operation::Goods) => {
                "Exonération de TVA, article 262 ter, I du CGI".into()
            }
            (RegimeTva::Union, _) => "Autoliquidation, article 283-2 du CGI".into(),
            (RegimeTva::Hors, Operation::Goods) => {
                "Exonération de TVA, article 262, I du CGI".into()
            }
            (RegimeTva::Hors, _) => "TVA non applicable, article 259-1 du CGI".into(),
            _ => String::new(),
        }
    }
    /// La mention d'un document en anglais.
    pub fn mention_anglaise(self, operation: Operation, tapee: &str) -> String {
        if !tapee.trim().is_empty() {
            return self.mention(operation, tapee);
        }
        match (self, operation) {
            (RegimeTva::Union, Operation::Goods) => {
                "VAT exempt intra-Community supply, article 262 ter, I of the French Tax Code"
            }
            (RegimeTva::Union, _) => "Reverse charge, article 283-2 of the French Tax Code",
            (RegimeTva::Hors, Operation::Goods) => {
                "VAT exempt export, article 262, I of the French Tax Code"
            }
            (RegimeTva::Hors, _) => {
                "Not subject to French VAT, article 259-1 of the French Tax Code"
            }
            _ => "",
        }
        .into()
    }
    /// La catégorie de TVA du Factur-X (UNTDID 5305) d'une ligne à 0 %.
    pub fn categorie(self, operation: Operation) -> &'static str {
        match (self, operation) {
            (RegimeTva::Union, Operation::Goods) => "K",
            (RegimeTva::Union, _) => "AE",
            (RegimeTva::Hors, Operation::Goods) => "G",
            (RegimeTva::Hors, _) => "O",
            (RegimeTva::Autre, _) => "E",
            (RegimeTva::France, _) => "Z",
        }
    }
}

/// Ce que Reelin sait d'un client en plus de sa fiche de contact (sorte `r.terms`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Conditions {
    /// Le contact.
    pub id: String,
    pub space: SpaceId,
    /// Deux lettres ; vide : France.
    pub pays: String,
    pub regime: RegimeTva,
    pub mention: String,
    /// Vide : l'euro.
    pub devise: String,
    /// `fr`, `en` ; vide : celle de l'entreprise.
    pub langue: String,
    /// Son délai de paiement ; absent : celui de l'entreprise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub delai: Option<crate::facturer::Delai>,
    pub updated: Timestamp,
}

impl Conditions {
    pub fn sur(&self, p: &mut Party) {
        p.pays = if self.pays == "FR" {
            String::new()
        } else {
            self.pays.clone()
        };
        p.regime = self.regime;
        p.mention_tva = self.mention.trim().to_owned();
        p.delai = self.delai;
    }
}

/// Un cours tapé (« 1,0412 ») en dix-millièmes.
pub fn lire_cours(v: &str) -> Option<i64> {
    let v = v.trim().replace(',', ".");
    let (e, d) = v.split_once('.').unwrap_or((&v, ""));
    if e.is_empty() || d.len() > 4 || !(e.to_owned() + d).chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let n: i64 = format!("{e}{d:0<4}").parse().ok()?;
    (1..=100_000_000).contains(&n).then_some(n)
}

pub fn cours_fr(c: i64) -> String {
    format!("{},{:04}", c / 10_000, c % 10_000)
}

fn cours_ou_un(c: i64) -> i128 {
    if c <= 0 { 10_000 } else { i128::from(c) }
}

/// Des euros vers la devise, et retour.
pub fn vers_devise(cents: i64, cours: i64) -> i64 {
    arrondi(i128::from(cents) * cours_ou_un(cours), 10_000)
}
pub fn vers_euros(cents: i64, cours: i64) -> i64 {
    arrondi(i128::from(cents) * 10_000, cours_ou_un(cours))
}

/// Change les prix des lignes d'un cours à l'autre.
pub fn convertir(lignes: &mut [Line], de: i64, a: i64) {
    if cours_ou_un(de) == cours_ou_un(a) {
        return;
    }
    for l in lignes {
        l.price = arrondi(i128::from(l.price) * cours_ou_un(a), cours_ou_un(de));
    }
}

/// Le taux des lignes suit le régime du client : 0 hors de la TVA française, sinon `taux`.
pub fn suivre_regime(lignes: &mut [Line], avant: RegimeTva, client: &Party, taux: u32) {
    if avant == client.regime {
        return;
    }
    for l in lignes
        .iter_mut()
        .filter(|l| !matches!(l.kind, LineKind::Section | LineKind::Note))
    {
        l.vat = if client.regime == RegimeTva::France {
            taux
        } else {
            0
        };
    }
}

/// Le taux d'une nouvelle ligne.
pub fn taux_de(client: &Party, taux: u32) -> u32 {
    if client.regime == RegimeTva::France {
        taux
    } else {
        0
    }
}

impl Totals {
    /// Les mêmes totaux en euros. Chaque part est convertie, les sommes restent exactes.
    pub fn en_euros(&self, cours: i64) -> Totals {
        let vat: Vec<(u32, i64, i64)> = self
            .vat
            .iter()
            .map(|(r, b, v)| (*r, vers_euros(*b, cours), vers_euros(*v, cours)))
            .collect();
        let excl = vers_euros(self.excl, cours);
        Totals {
            excl,
            incl: excl + vat.iter().map(|v| v.2).sum::<i64>(),
            vat,
            remise: vers_euros(self.remise, cours),
            options: vers_euros(self.options, cours),
        }
    }
}

fn en_devise(d: &str) -> bool {
    !d.is_empty() && !d.eq_ignore_ascii_case("EUR")
}

impl Quote {
    pub fn devise(&self) -> &str {
        if self.devise.is_empty() {
            "EUR"
        } else {
            &self.devise
        }
    }
    pub fn etrangere(&self) -> bool {
        en_devise(&self.devise)
    }
    /// Un montant du devis, en euros.
    pub fn eur(&self, cents: i64) -> i64 {
        if self.etrangere() {
            vers_euros(cents, self.cours)
        } else {
            cents
        }
    }
    pub fn totaux_eur(&self) -> Totals {
        if self.etrangere() {
            self.totals().en_euros(self.cours)
        } else {
            self.totals()
        }
    }
    /// Le devis avec ses prix en euros, pour les marges et les objectifs de coût.
    pub fn en_euros(&self) -> Cow<'_, Quote> {
        if !self.etrangere() {
            return Cow::Borrowed(self);
        }
        let mut q = self.clone();
        convertir(&mut q.lines, self.cours, 0);
        q.devise.clear();
        q.cours = 0;
        Cow::Owned(q)
    }
    /// Change la devise d'un brouillon : les prix suivent le cours.
    pub fn changer_devise(&mut self, devise: &str, cours: i64) {
        let (de, a) = (
            if self.etrangere() { self.cours } else { 0 },
            if en_devise(devise) { cours } else { 0 },
        );
        convertir(&mut self.lines, de, a);
        self.devise = if en_devise(devise) {
            devise.to_owned()
        } else {
            String::new()
        };
        self.cours = a;
    }
}

impl Invoice {
    pub fn devise(&self) -> &str {
        if self.devise.is_empty() {
            "EUR"
        } else {
            &self.devise
        }
    }
    pub fn etrangere(&self) -> bool {
        en_devise(&self.devise)
    }
    pub fn eur(&self, cents: i64) -> i64 {
        if self.etrangere() {
            vers_euros(cents, self.cours)
        } else {
            cents
        }
    }
    pub fn totaux_eur(&self) -> Totals {
        if self.etrangere() {
            self.totals().en_euros(self.cours)
        } else {
            self.totals()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::facturation::Unit;

    fn ligne(prix: i64) -> Line {
        Line {
            kind: LineKind::Text,
            unit: Unit::Flat,
            qty: 2000,
            price: prix,
            vat: 2000,
            ..Default::default()
        }
    }

    #[test]
    fn un_devis_change_de_devise_et_revient() {
        let mut q = Quote {
            lines: vec![ligne(95_000), ligne(57_233)],
            ..Default::default()
        };
        let avant = q.lines.clone();
        q.changer_devise("USD", lire_cours("1,0412").unwrap());
        assert_eq!(q.lines[0].price, 98_914);
        assert_eq!(q.devise(), "USD");
        assert_eq!(q.en_euros().lines, avant);
        assert_eq!(q.totaux_eur().excl, 304_466);
        let t = q.totaux_eur();
        assert_eq!(t.incl, t.excl + t.vat_total());
        q.changer_devise("EUR", 0);
        assert_eq!((q.lines, q.cours), (avant, 0));
    }

    #[test]
    fn cours_tapes() {
        assert_eq!(lire_cours("1.0412"), Some(10_412));
        assert_eq!(lire_cours("0,83"), Some(8_300));
        assert_eq!(lire_cours("2"), Some(20_000));
        for v in ["", "0", "abc", "1,04123", "-1", "1,0,4"] {
            assert_eq!(lire_cours(v), None, "{v}");
        }
        assert_eq!(cours_fr(8_297), "0,8297");
    }

    #[test]
    fn le_taux_suit_le_client() {
        let mut l = vec![ligne(100)];
        let mut p = Party {
            regime: RegimeTva::du_pays("GB"),
            ..Default::default()
        };
        assert_eq!(p.regime, RegimeTva::Hors);
        assert!(p.regime.mention(Operation::Services, "").contains("259-1"));
        assert_eq!(p.regime.mention(Operation::Services, " x "), "x");
        suivre_regime(&mut l, RegimeTva::France, &p, 2000);
        assert_eq!(l[0].vat, 0);
        p.regime = RegimeTva::France;
        suivre_regime(&mut l, RegimeTva::Hors, &p, 2000);
        assert_eq!(l[0].vat, 2000);
        assert!(UNION.iter().all(|u| PAYS.iter().any(|(c, _)| c == u)));
    }
}
