//! Relancer une facture impayée (F8) : quand le faire, et le texte proposé, à relire. Chaque
//! relance est une fiche à part (`r.reminder`) : une facture émise ne change plus.

use crate::facturation::DocId;
use crate::ids::{MemberId, SpaceId};
use crate::jours::ymd;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Niveau {
    #[default]
    Rappel,
    Ferme,
    Demeure,
}

impl Niveau {
    pub const TOUS: [Niveau; 3] = [Niveau::Rappel, Niveau::Ferme, Niveau::Demeure];
    pub fn nom(self) -> &'static str {
        match self {
            Niveau::Rappel => "Rappel",
            Niveau::Ferme => "Relance ferme",
            Niveau::Demeure => "Mise en demeure",
        }
    }
    fn suivant(self) -> Niveau {
        match self {
            Niveau::Rappel => Niveau::Ferme,
            _ => Niveau::Demeure,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Relance {
    pub id: String,
    pub space: SpaceId,
    pub facture: DocId,
    /// Jours depuis 1970.
    pub jour: i64,
    pub niveau: Niveau,
    pub par: Option<MemberId>,
    pub updated: i64,
}

/// Retard toléré avant le premier rappel, puis attente entre deux relances (jours).
pub const TOLERANCE: i64 = 3;
pub const ATTENTE: i64 = 10;

/// La dernière relance d'une facture.
pub fn derniere<'a>(
    relances: impl IntoIterator<Item = &'a Relance>,
    facture: DocId,
) -> Option<&'a Relance> {
    relances
        .into_iter()
        .filter(|r| r.facture == facture)
        .max_by_key(|r| (r.jour, r.niveau))
}

/// Le niveau à proposer : on monte d'un cran à chaque fois, sans jamais en sauter.
pub fn niveau(derniere: Option<&Relance>) -> Niveau {
    derniere.map_or(Niveau::Rappel, |r| r.niveau.suivant())
}

/// C'est le moment de relancer.
pub fn a_relancer(retard: Option<i64>, derniere: Option<&Relance>, aujourdhui: i64) -> bool {
    retard.is_some_and(|j| j >= TOLERANCE)
        && derniere.is_none_or(|r| aujourdhui - r.jour >= ATTENTE)
}

/// Ce que le texte cite, montants déjà écrits.
pub struct Faits<'a> {
    pub numero: &'a str,
    pub date: i64,
    pub echeance: i64,
    pub retard: i64,
    pub reste: &'a str,
    /// Une partie est déjà réglée.
    pub entamee: bool,
    pub personne: &'a str,
    pub emetteur: &'a str,
    /// Les pénalités, telles que la facture les dit.
    pub penalites: &'a str,
    pub anglais: bool,
}

fn date(jour: i64, anglais: bool) -> String {
    let (a, m, j) = ymd(jour);
    if anglais {
        const MOIS: [&str; 12] = [
            "January",
            "February",
            "March",
            "April",
            "May",
            "June",
            "July",
            "August",
            "September",
            "October",
            "November",
            "December",
        ];
        format!("{j} {} {a}", MOIS[m as usize - 1])
    } else {
        format!("{j:02}/{m:02}/{a}")
    }
}

/// L'objet et le texte proposés.
pub fn texte(n: Niveau, f: &Faits) -> (String, String) {
    let (num, du, le) = (
        f.numero,
        date(f.date, f.anglais),
        date(f.echeance, f.anglais),
    );
    let (reste, co) = (f.reste, f.emetteur);
    let qui = f.personne.trim();
    if f.anglais {
        let bonjour = if qui.is_empty() {
            "Hello,".to_owned()
        } else {
            format!("Hello {qui},")
        };
        let solde = if f.entamee {
            format!("the balance of {reste}")
        } else {
            format!("the amount of {reste}")
        };
        let jours = if f.retard > 1 { "days" } else { "day" };
        return match n {
            Niveau::Rappel => (
                format!("Invoice {num}: payment reminder"),
                format!(
                    "{bonjour}\n\nUnless we are mistaken, invoice {num} of {du} was due on {le} \
                     and {solde} is still open.\n\nIt may simply have slipped through. Could you \
                     tell us when payment is planned? If it has already been sent, please ignore \
                     this message.\n\nThank you,\n{co}"
                ),
            ),
            Niveau::Ferme => (
                format!("Invoice {num}: {} {jours} overdue", f.retard),
                format!(
                    "{bonjour}\n\nDespite our reminder, {solde} of invoice {num} of {du}, due on \
                     {le}, has not reached us. It is now {} {jours} overdue.\n\nPlease arrange \
                     payment within 8 days, or tell us what is holding it up.\n\nRegards,\n{co}",
                    f.retard
                ),
            ),
            Niveau::Demeure => (
                format!("Formal notice: invoice {num}"),
                format!(
                    "{bonjour}\n\nOur previous reminders have gone unanswered. We hereby give you \
                     formal notice to pay {solde} of invoice {num} of {du}, due on {le}, within 8 \
                     days of receiving this message.\n\nLate payment penalties apply from the day \
                     after the due date: {}.\n\nWithout payment by then, we reserve the right to \
                     take the matter to court.\n\nRegards,\n{co}",
                    f.penalites
                ),
            ),
        };
    }
    let bonjour = if qui.is_empty() {
        "Bonjour,".to_owned()
    } else {
        format!("Bonjour {qui},")
    };
    let solde = if f.entamee {
        format!("le solde de {reste}")
    } else {
        format!("la somme de {reste}")
    };
    let jours = if f.retard > 1 { "jours" } else { "jour" };
    match n {
        Niveau::Rappel => (
            format!("Facture {num} : rappel de règlement"),
            format!(
                "{bonjour}\n\nSauf erreur de notre part, la facture {num} du {du} est arrivée à \
                 échéance le {le} et {solde} reste à régler.\n\nIl s'agit peut-être d'un simple \
                 oubli : pouvez-vous nous dire quand le règlement est prévu ? S'il est déjà parti, \
                 ne tenez pas compte de ce message.\n\nMerci d'avance,\n{co}"
            ),
        ),
        Niveau::Ferme => (
            format!("Facture {num} : {} {jours} de retard", f.retard),
            format!(
                "{bonjour}\n\nMalgré notre rappel, nous n'avons pas reçu {solde} pour la facture \
                 {num} du {du}, échue le {le}. Le retard est de {} {jours}.\n\nMerci de procéder \
                 au règlement sous 8 jours, ou de nous dire ce qui le bloque.\n\nCordialement,\n{co}",
                f.retard
            ),
        ),
        Niveau::Demeure => (
            format!("Mise en demeure de payer : facture {num}"),
            format!(
                "{bonjour}\n\nNos relances sont restées sans effet. Nous vous mettons en demeure \
                 de régler {solde} pour la facture {num} du {du}, échue le {le}, sous 8 jours à \
                 compter de la réception de ce message.\n\nLes pénalités de retard sont dues depuis \
                 le lendemain de l'échéance (article L441-10 du Code de commerce) : {}.\n\nSans \
                 règlement dans ce délai, nous nous réservons le droit de saisir le tribunal \
                 compétent.\n\nCordialement,\n{co}",
                f.penalites
            ),
        ),
    }
}

/// L'adresse qui ouvre un brouillon dans la messagerie de la personne (RFC 6068).
pub fn brouillon(a: &str, objet: &str, corps: &str) -> String {
    let code = |s: &str| {
        s.replace("\r\n", "\n")
            .replace('\n', "\r\n")
            .bytes()
            .map(|b| match b {
                b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'@' => {
                    (b as char).to_string()
                }
                _ => format!("%{b:02X}"),
            })
            .collect::<String>()
    };
    format!(
        "mailto:{}?subject={}&body={}",
        code(a.trim()),
        code(objet),
        code(corps)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(jour: i64, niveau: Niveau) -> Relance {
        Relance {
            jour,
            niveau,
            ..Default::default()
        }
    }

    #[test]
    fn on_relance_au_bon_rythme() {
        assert!(!a_relancer(None, None, 100));
        assert!(!a_relancer(Some(2), None, 100));
        assert!(a_relancer(Some(3), None, 100));
        let v = [r(80, Niveau::Rappel), r(95, Niveau::Ferme)];
        let d = derniere(&v, DocId::default());
        assert_eq!(d.map(|x| x.jour), Some(95));
        assert!(!a_relancer(Some(40), d, 104));
        assert!(a_relancer(Some(41), d, 105));
        assert_eq!(niveau(None), Niveau::Rappel);
        assert_eq!(niveau(v.first()), Niveau::Ferme);
        assert_eq!(niveau(d), Niveau::Demeure);
        assert_eq!(niveau(Some(&r(0, Niveau::Demeure))), Niveau::Demeure);
    }

    #[test]
    fn le_texte_dit_les_faits() {
        let mut f = Faits {
            numero: "F-2027-0004",
            date: 20_800,
            echeance: 20_830,
            retard: 12,
            reste: "1 200,00 €",
            entamee: false,
            personne: "Camille",
            emetteur: "Studio Essai",
            penalites: "3 fois le taux légal",
            anglais: false,
        };
        for n in Niveau::TOUS {
            for anglais in [false, true] {
                f.anglais = anglais;
                let (o, c) = texte(n, &f);
                assert!(o.contains("F-2027-0004"));
                for x in ["F-2027-0004", "1 200,00 €", "Camille", "Studio Essai"] {
                    assert!(c.contains(x), "{n:?} {x}");
                }
                assert!(!c.contains('\u{2014}') && !c.contains("  "), "{c}");
                assert_eq!(c.contains("3 fois"), n == Niveau::Demeure);
            }
        }
        f.anglais = false;
        f.entamee = true;
        assert!(texte(Niveau::Ferme, &f).1.contains("le solde de"));
    }

    #[test]
    fn le_brouillon_ne_laisse_passer_aucun_champ() {
        let l = brouillon("a@exemple.fr", "Été & co", "Ligne 1\nLigne 2?cc=x");
        assert_eq!(
            l,
            "mailto:a@exemple.fr?subject=%C3%89t%C3%A9%20%26%20co&body=Ligne%201%0D%0ALigne%202%3Fcc%3Dx"
        );
    }
}
