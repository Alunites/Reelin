//! Montants en centimes, affichés à la française.

use crate::{Devis, Ligne};

/// Total HT d'une ligne en centimes (quantité en centièmes, arrondi au centime).
pub fn ligne_ht(l: &Ligne) -> i64 {
    arrondi(l.prix as i128 * l.quantite as i128, 100)
}

fn arrondi(n: i128, d: i128) -> i64 {
    let q = if n >= 0 {
        (n + d / 2) / d
    } else {
        (n - d / 2) / d
    };
    q as i64
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Totaux {
    pub ht: i64,
    pub tva: i64,
    pub ttc: i64,
}

/// Totaux d'un devis : la TVA est calculée par taux, sur le total HT de chaque taux.
pub fn totaux(d: &Devis) -> Totaux {
    let mut par_taux: std::collections::BTreeMap<i64, i64> = Default::default();
    for l in &d.lignes {
        *par_taux.entry(l.tva).or_default() += ligne_ht(l);
    }
    let ht: i64 = par_taux.values().sum();
    let tva: i64 = par_taux
        .iter()
        .map(|(taux, base)| arrondi(*base as i128 * *taux as i128, 10_000))
        .sum();
    Totaux {
        ht,
        tva,
        ttc: ht + tva,
    }
}

/// Acompte TTC à la signature.
pub fn acompte(d: &Devis) -> i64 {
    arrondi(totaux(d).ttc as i128 * d.acompte as i128, 100)
}

/// `24 800 €` (sans centimes s'ils sont nuls), espaces fines insécables.
pub fn euros(c: i64) -> String {
    let neg = c < 0;
    let c = c.abs();
    let (e, cts) = (c / 100, c % 100);
    let mut s = String::new();
    let digits = e.to_string();
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            s.push('\u{202f}');
        }
        s.push(ch);
    }
    if cts != 0 {
        s.push_str(&format!(",{cts:02}"));
    }
    format!("{}{s}\u{a0}€", if neg { "-" } else { "" })
}

/// Lit `1 234,56`, `1234.5` ou `1234` en centimes.
pub fn lire_euros(s: &str) -> Option<i64> {
    let t: String = s
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '€' && *c != '\u{202f}' && *c != '\u{a0}')
        .map(|c| if c == ',' { '.' } else { c })
        .collect();
    if t.is_empty() {
        return None;
    }
    let (e, f) = t.split_once('.').unwrap_or((&t, ""));
    if f.len() > 2 || !e.chars().all(|c| c.is_ascii_digit() || c == '-') {
        return None;
    }
    let e: i64 = if e.is_empty() || e == "-" {
        0
    } else {
        e.parse().ok()?
    };
    let f: i64 = if f.is_empty() {
        0
    } else {
        format!("{f:0<2}").parse().ok()?
    };
    Some(if t.starts_with('-') {
        e * 100 - f
    } else {
        e * 100 + f
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn l(prix: i64, q: i64, tva: i64) -> Ligne {
        Ligne {
            prix,
            quantite: q,
            tva,
            ..Default::default()
        }
    }

    #[test]
    fn totaux_par_taux() {
        let d = Devis {
            lignes: vec![
                l(150_000, 300, 2000),
                l(1_000, 150, 2000),
                l(10_000, 100, 550),
            ],
            acompte: 30,
            ..Default::default()
        };
        let t = totaux(&d);
        assert_eq!(t.ht, 450_000 + 1_500 + 10_000);
        assert_eq!(t.tva, 90_300 + 550);
        assert_eq!(t.ttc, t.ht + t.tva);
        assert_eq!(acompte(&d), (t.ttc * 30 + 50) / 100);
    }

    #[test]
    fn affichage() {
        assert_eq!(euros(2_480_000), "24\u{202f}800\u{a0}€");
        assert_eq!(euros(744_050), "7\u{202f}440,50\u{a0}€");
        assert_eq!(euros(5), "0,05\u{a0}€");
        assert_eq!(lire_euros("1 234,5"), Some(123_450));
        assert_eq!(lire_euros("18400"), Some(1_840_000));
        assert_eq!(lire_euros("abc"), None);
        assert_eq!(lire_euros("1,234"), None);
    }
}
