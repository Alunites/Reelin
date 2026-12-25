//! Interface language (audit U-9, D-71): English in the code, French from `i18n/fr.json`
//! (English text → French text). The interface of Reelin is in French; only a document may be
//! written in another language (`scoped`). `tr` gives the text in the current language;
//! `trf!` fills `{}` (or `{0}`, `{1}`…) in a translated template. A text missing from the file
//! stays in English. The same English word with two meanings carries its context after `@@`
//! (`Copy@@place`: a copy, not the verb), shown without it.

use std::collections::HashMap;
use std::fmt::Display;
use std::sync::LazyLock;

static FR: LazyLock<HashMap<&'static str, &'static str>> = LazyLock::new(|| {
    let map: HashMap<String, String> =
        serde_json::from_str(include_str!("../i18n/fr.json")).unwrap_or_default();
    map.into_iter()
        .map(|(k, v)| -> (&'static str, &'static str) { (k.leak(), v.leak()) })
        .collect()
});

thread_local! {
    /// The language of a document being written on this thread (see [`scoped`]).
    static DOC: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

/// Put back when dropped: a document written in another language than the interface's (an
/// invoice in French, 11/12/2026), on this thread only.
pub struct Scoped(Option<bool>);

/// Writes in `tag`'s language, on this thread, until the value returned is dropped.
pub fn scoped(tag: &str) -> Scoped {
    let fr = tag
        .split(['-', '_'])
        .next()
        .is_some_and(|p| p.eq_ignore_ascii_case("fr"));
    Scoped(DOC.with(|d| d.replace(Some(fr))))
}

impl Drop for Scoped {
    fn drop(&mut self) {
        DOC.with(|d| d.set(self.0));
    }
}

/// The tag of the language shown (`en` or `fr`).
pub fn current_tag() -> &'static str {
    if is_french() { "fr" } else { "en" }
}

pub fn is_french() -> bool {
    DOC.with(|d| d.get()).unwrap_or(true)
}

/// The text in the chosen language.
pub fn tr(s: &'static str) -> &'static str {
    let plain = s.split("@@").next().unwrap_or(s);
    if is_french() {
        FR.get(s).copied().unwrap_or(plain)
    } else {
        plain
    }
}

/// A text known only at run time (a label from a list): translated when the file has it.
pub fn tr_owned(s: &str) -> String {
    let plain = s.split("@@").next().unwrap_or(s);
    if is_french() {
        FR.get(s)
            .map_or_else(|| plain.to_owned(), |t| (*t).to_owned())
    } else {
        plain.to_owned()
    }
}

/// French text → its English key (the first one, when two keys share a translation).
static EN: LazyLock<HashMap<&'static str, &'static str>> = LazyLock::new(|| {
    let mut m = HashMap::new();
    for (k, v) in FR.iter() {
        m.entry(*v).or_insert(k.split("@@").next().unwrap_or(k));
    }
    m
});

/// The English text a shown text came from (itself when it is English or unknown): for what is
/// looked up by its English name after being translated (a sub-section's icon).
pub fn english_of(s: &str) -> &str {
    EN.get(s).copied().unwrap_or(s)
}

/// Fills `{}` in order, or `{0}`, `{1}`… by position.
pub fn fill(template: &str, args: &[&dyn Display]) -> String {
    let mut out = String::with_capacity(template.len() + 16);
    let mut next = 0;
    let mut rest = template;
    while let Some(i) = rest.find('{') {
        out.push_str(&rest[..i]);
        let after = &rest[i + 1..];
        match after.find('}') {
            Some(j) if after[..j].chars().all(|c| c.is_ascii_digit()) => {
                let at = if j == 0 {
                    next += 1;
                    next - 1
                } else {
                    after[..j].parse().unwrap_or(usize::MAX)
                };
                if let Some(a) = args.get(at) {
                    out.push_str(&a.to_string());
                }
                rest = &after[j + 1..];
            }
            _ => {
                out.push('{');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// A message made elsewhere (an error from another crate): the same text in the chosen
/// language, its one `{0}` or `{}` part kept (`the server cannot be reached: {0}`).
pub fn tr_dynamic(s: &str) -> String {
    if is_french() {
        dynamic_in(&FR, s).unwrap_or_else(|| s.to_owned())
    } else {
        s.to_owned()
    }
}

fn dynamic_in(map: &HashMap<&'static str, &'static str>, s: &str) -> Option<String> {
    if let Some(t) = map.get(s) {
        return Some((*t).to_owned());
    }
    // The template whose fixed text matches the most wins (the map has no order).
    map.iter()
        .filter_map(|(en, fr)| {
            let parts = matches(en, s)?;
            let fixed = en.len() - 2 * parts.len();
            let args: Vec<&dyn Display> = parts.iter().map(|p| p as &dyn Display).collect();
            Some((fixed, fill(fr, &args)))
        })
        .max_by_key(|(fixed, _)| *fixed)
        .map(|(_, t)| t)
}

/// The parts of `s` standing for the placeholders of `template` (`{}` or `{N}`, in order),
/// when the fixed text around them matches; none when the template has no placeholder or
/// less than four fixed characters.
fn matches<'a>(template: &str, s: &'a str) -> Option<Vec<&'a str>> {
    let mut fixed = Vec::new();
    let mut rest = template;
    while let Some(i) = rest.find('{') {
        let j = rest[i..].find('}')? + i;
        if !rest[i + 1..j].chars().all(|c| c.is_ascii_digit()) {
            return None;
        }
        fixed.push(&rest[..i]);
        rest = &rest[j + 1..];
    }
    fixed.push(rest);
    if fixed.len() < 2 || fixed.iter().map(|f| f.len()).sum::<usize>() < 4 {
        return None;
    }
    let mut at = s.strip_prefix(fixed[0])?;
    let mut parts = Vec::new();
    for (k, f) in fixed.iter().enumerate().skip(1) {
        let end = if k == fixed.len() - 1 {
            at.strip_suffix(f).map(str::len)?
        } else {
            // A placeholder takes at least one character.
            at.get(1..)?.find(f)? + 1
        };
        if end == 0 {
            return None;
        }
        parts.push(&at[..end]);
        at = &at[end + f.len()..];
    }
    Some(parts)
}

/// A space's name as shown: the default names of the personal vault and contacts, and those an
/// organization's own spaces were made with in English (Cleis, Reelin before 25/12/2026), are
/// translated.
pub fn space(name: &str) -> String {
    if matches!(
        name,
        "My vault" | "My contacts" | "Billing" | "Calendar" | "Admins"
    ) {
        tr_owned(name)
    } else {
        name.to_owned()
    }
}

/// `trf!("Remove {}?", name)`: the template translated, then filled.
/// `one` for a single thing, else `many`, the number put in (D-183: « 1 contacts »).
pub fn plural(n: usize, one: &'static str, many: &'static str) -> String {
    fill(tr(if n == 1 { one } else { many }), &[&n as &dyn Display])
}

#[macro_export]
macro_rules! trf {
    ($t:literal $(, $a:expr)* $(,)?) => {
        $crate::i18n::fill($crate::i18n::tr($t), &[$(&$a as &dyn ::std::fmt::Display),*])
    };
}

#[cfg(test)]
mod tests {
    #[test]
    fn les_espaces_d_origine_se_lisent_en_francais() {
        let _fr = super::scoped("fr");
        assert_eq!(super::space("Billing"), "Facturation");
        assert_eq!(super::space("Calendar"), "Calendrier");
        // Un nom choisi par quelqu'un reste tel quel.
        assert_eq!(super::space("Billing 2027"), "Billing 2027");
    }

    #[test]
    fn a_document_in_its_own_language() {
        let fr = super::scoped("fr");
        assert_eq!(super::tr("Deposit invoice"), "Facture d'acompte");
        {
            let _en = super::scoped("en");
            assert_eq!(super::tr("Deposit invoice"), "Deposit invoice");
        }
        assert!(super::is_french());
        drop(fr);
        assert_eq!(super::DOC.with(|d| d.get()), None);
    }

    use super::*;

    #[test]
    fn translates_messages_from_elsewhere() {
        let d = |s: &str| dynamic_in(&FR, s);
        assert_eq!(d("wrong password").unwrap(), "mot de passe erroné");
        assert_eq!(
            d("the server cannot be reached: timed out").unwrap(),
            "le serveur est injoignable : timed out"
        );
        assert_eq!(d("something else"), None);
        assert_eq!(
            d("Price: price “a lot” not understood").unwrap(),
            "Price : prix « a lot » non compris"
        );
    }

    #[test]
    fn context_after_two_ats() {
        let _en = scoped("en");
        // English shows the word alone; French has its own text for this meaning.
        assert_eq!(tr("Copy@@place"), "Copy");
        assert_eq!(FR.get("Copy@@place").copied(), Some("Copie"));
        assert_eq!(FR.get("Copy").copied(), Some("Copier"));
    }

    #[test]
    fn fills_and_translates() {
        assert_eq!(fill("Remove {}?", &[&"Hugo"]), "Remove Hugo?");
        assert_eq!(fill("{1} then {0}", &[&1, &2]), "2 then 1");
        assert_eq!(fill("a {b} c", &[]), "a {b} c");
        // Every French template keeps the placeholders of its English one.
        for (en, fr) in FR.iter() {
            let count = |s: &str| s.matches("{}").count();
            let indexed = fr.contains("{0}") || fr.contains("{1}");
            assert!(
                indexed || count(en) == count(fr),
                "placeholders differ: {en:?} → {fr:?}"
            );
        }
    }
}
