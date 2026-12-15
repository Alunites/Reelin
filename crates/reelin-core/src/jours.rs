//! Jours comptés depuis le 1er janvier 1970, sans fuseau ni horloge (décision D-57). Repris de
//! `cleis_core::work` et `cleis_core::entry` (algorithmes de H. Hinnant).

/// Année, mois (1 à 12) et jour d'un numéro de jour.
pub fn ymd(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// Le numéro de jour d'une date, `None` si elle n'existe pas.
pub fn days_from_ymd(y: i64, m: u32, d: u32) -> Option<i64> {
    if !(1..=12).contains(&m) || d == 0 || d > 31 {
        return None;
    }
    let day = days(y, m, d);
    (ymd(day) == (y, m, d)).then_some(day)
}

/// Le numéro de jour d'une date (0 si elle ne se lit pas).
pub fn days(y: i64, m: u32, d: u32) -> i64 {
    iso_days(&format!("{y:04}-{m:02}-{d:02}")).unwrap_or(0)
}

/// Le numéro de jour d'une date `AAAA-MM-JJ` (la suite après le jour est ignorée).
pub fn iso_days(iso: &str) -> Option<i64> {
    let mut it = iso.trim().splitn(3, '-');
    let y: i64 = it.next()?.parse().ok()?;
    let m: i64 = it.next()?.parse().ok()?;
    let d: i64 = it.next()?.get(..2)?.parse().ok()?;
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some(era * 146_097 + doe - 719_468)
}
