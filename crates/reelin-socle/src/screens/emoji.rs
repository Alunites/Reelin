//! Emoji offered for the icon of a page, a folder or a callout (D-138, D-142, D-153): every emoji
//! Windows 11 draws (Emoji 16.0, without flags, which Windows does not draw), in the categories of
//! its emoji panel, people in the skin tone chosen, found by an English or a French word
//! (Unicode CLDR, `emoji_words.rs`).

use std::sync::OnceLock;

/// The categories of Windows 11's emoji panel, in its order.
pub const CATEGORIES: [(&str, &str); 6] = [
    ("Smileys and animals", "😀"),
    ("People", "👋"),
    ("Celebrations and objects", "🎉"),
    ("Food and plants", "🍕"),
    ("Transportation and places", "🚗"),
    ("Symbols", "❤️"),
];

/// One emoji of the picker.
pub struct Item {
    pub emoji: &'static emojis::Emoji,
    pub category: usize,
    /// Words to find it, folded: its name, shortcodes, CLDR words in English and French.
    words: String,
}

impl Item {
    /// The emoji in the skin tone chosen (0: none), when it has tones.
    pub fn shown(&self, tone: u8) -> &'static str {
        let t = match tone {
            1 => emojis::SkinTone::Light,
            2 => emojis::SkinTone::MediumLight,
            3 => emojis::SkinTone::Medium,
            4 => emojis::SkinTone::MediumDark,
            5 => emojis::SkinTone::Dark,
            _ => return self.emoji.as_str(),
        };
        self.emoji
            .with_skin_tone(t)
            .map_or(self.emoji.as_str(), |e| e.as_str())
    }
}

fn words_of(e: &str) -> &'static str {
    let k: String = e.chars().filter(|c| *c != '\u{fe0f}').collect();
    crate::emoji_words::WORDS
        .binary_search_by(|(x, _)| (*x).cmp(k.as_str()))
        .map_or("", |i| crate::emoji_words::WORDS[i].1)
}

/// Every emoji offered, by category.
pub fn catalog() -> &'static [Item] {
    static C: OnceLock<Vec<Item>> = OnceLock::new();
    C.get_or_init(|| {
        use emojis::Group;
        let mut plants = false;
        let mut hearts = false;
        let mut v: Vec<Item> = emojis::iter()
            .filter(|e| e.skin_tone().is_none_or(|t| t == emojis::SkinTone::Default))
            .filter(|e| e.unicode_version() <= emojis::UnicodeVersion::new(16, 0))
            .filter_map(|e| {
                // Animals and plants are one group in Unicode, two places in Windows: the plants
                // start with the bouquet.
                if e.as_str() == "💐" {
                    plants = true;
                }
                // Hearts and the signs of emotion (💯, 💤…) are Windows' symbols: they start
                // with the love letter.
                if e.as_str() == "💌" {
                    hearts = true;
                }
                let category = match e.group() {
                    Group::SmileysAndEmotion if hearts => 5,
                    Group::SmileysAndEmotion => 0,
                    Group::AnimalsAndNature if !plants => 0,
                    Group::PeopleAndBody => 1,
                    Group::Activities | Group::Objects => 2,
                    Group::AnimalsAndNature | Group::FoodAndDrink => 3,
                    Group::TravelAndPlaces => 4,
                    Group::Symbols => 5,
                    Group::Flags => return None,
                };
                let mut words = cleis_core::text::fold(e.name());
                for sc in e.shortcodes() {
                    words.push(' ');
                    words.push_str(&sc.replace('_', " "));
                }
                words.push(' ');
                words.push_str(words_of(e.as_str()));
                Some(Item {
                    emoji: e,
                    category,
                    words,
                })
            })
            .collect();
        // Windows shows its categories in its own order; Unicode's order stays inside each one.
        v.sort_by_key(|i| i.category);
        v
    })
}

/// Cleis' own icons offered for a page (the "Cleis icons" tab).
pub const CLEIS_ICONS: &[&str] = &[
    "file",
    "table",
    "folder",
    "calendar",
    "users",
    "user",
    "key",
    "flag",
    "kanban",
    "star",
    "book",
    "journal",
    "note",
    "briefcase",
    "building",
    "globe",
    "home",
    "camera",
    "video",
    "music",
    "palette",
    "code",
    "wrench",
    "gear",
    "lock",
    "shield",
    "mail",
    "phone",
    "chain",
    "heart",
    "leaf",
    "receipt",
    "wallet",
    "euro",
    "cart",
    "car",
    "luggage",
    "server",
    "laptop",
    "pulse",
    "sparkle",
    "bell",
    "clock",
    "list",
    "checkbox",
    // D-184: more of Cleis' own icons.
    "rocket",
    "target",
    "trophy",
    "award",
    "bulb",
    "chart",
    "pie",
    "board",
    "database",
    "pin",
    "map",
    "compass",
    "send",
    "message",
    "inbox",
    "megaphone",
    "coffee",
    "cake",
    "gift",
    "film",
    "image",
    "headphones",
    "mic",
    "play",
    "gamepad",
    "bag",
    "tag",
    "ticket",
    "bookmark",
    "box",
    "archive",
    "truck",
    "clip",
    "scissors",
    "printer",
    "pen",
    "ruler",
    "cube",
    "anchor",
    "sun",
    "moon",
    "cloud",
    "umbrella",
    "tree",
    "flame",
    "bolt",
    "paw",
    "hourglass",
    "bank",
    "cap",
    "medical",
    "smile",
    "fingerprint",
];

/// Emoji found by `query`: one of their words starts with it (accents ignored); with nothing
/// typed, all of them.
pub fn find(query: &str) -> Vec<&'static Item> {
    let q = cleis_core::text::fold(query.trim());
    let all = catalog();
    if q.is_empty() {
        return all.iter().collect();
    }
    let parts: Vec<&str> = q.split_whitespace().collect();
    all.iter()
        .filter(|i| {
            parts
                .iter()
                .all(|p| i.words.split([' ', ':', '-']).any(|w| w.starts_with(p)))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn finds_in_both_languages() {
        let has = |q: &str, e: &str| super::find(q).iter().any(|i| i.emoji.as_str() == e);
        assert!(has("dossier", "📁"));
        assert!(has("folder", "📁"));
        assert!(has("velo", "🚲"));
        assert!(has("fusee", "🚀"));
        assert!(super::find("").len() > 1500);
    }

    #[test]
    fn windows_categories() {
        let c = super::catalog();
        let cat = |e: &str| c.iter().find(|i| i.emoji.as_str() == e).map(|i| i.category);
        assert_eq!(cat("😀"), Some(0));
        assert_eq!(cat("🐶"), Some(0));
        assert_eq!(cat("👋"), Some(1));
        assert_eq!(cat("🎉"), Some(2));
        assert_eq!(cat("🌷"), Some(3));
        assert_eq!(cat("🍕"), Some(3));
        assert_eq!(cat("🚗"), Some(4));
        assert_eq!(cat("❤️"), Some(5));
        // No flags, no skin-toned copies.
        assert!(!c.iter().any(|i| i.emoji.as_str() == "🇫🇷"));
        assert!(!c.iter().any(|i| i.emoji.as_str() == "👋🏽"));
        let wave = c.iter().find(|i| i.emoji.as_str() == "👋").unwrap();
        assert_eq!(wave.shown(3), "👋🏽");
    }
}
