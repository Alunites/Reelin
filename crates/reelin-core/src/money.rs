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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn affichage() {
        assert_eq!(euros(2_480_000), "24\u{202f}800\u{a0}€");
        assert_eq!(euros(744_050), "7\u{202f}440,50\u{a0}€");
        assert_eq!(euros(5), "0,05\u{a0}€");
    }
}
