//! Montants en centimes, affichés à la française.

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
