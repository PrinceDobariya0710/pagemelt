//! Document languages: the one list the app offers, and the chosen one.
//!
//! The readable ones are those of the bundled PP-OCRv6 small model (PaddlePaddle's
//! list: Chinese, English, Japanese and 46 Latin-script languages), less any its
//! character dictionary cannot spell, such as Vietnamese.

use serde::{Deserialize, Serialize};

/// How far a language can be relied on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum Support {
    /// Has passed the benchmark.
    Tested,
    /// The model has its letters; accuracy has not been measured.
    Experimental,
    /// The bundled model cannot read it; it cannot be chosen yet.
    NeedsPack,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct LanguageInfo {
    pub name: &'static str,
    pub support: Support,
}

const TABLE: &[(&str, Support)] = &[
    ("Auto", Support::Tested),
    ("English", Support::Tested),
    ("Chinese", Support::Experimental),
    ("Japanese", Support::Experimental),
    ("Afrikaans", Support::Experimental),
    ("Albanian", Support::Experimental),
    ("Azerbaijani", Support::Experimental),
    ("Basque", Support::Experimental),
    ("Bosnian", Support::Experimental),
    ("Catalan", Support::Experimental),
    ("Croatian", Support::Experimental),
    ("Czech", Support::Experimental),
    ("Danish", Support::Experimental),
    ("Dutch", Support::Experimental),
    ("Estonian", Support::Experimental),
    ("Finnish", Support::Experimental),
    ("French", Support::Experimental),
    ("Galician", Support::Experimental),
    ("German", Support::Experimental),
    ("Hungarian", Support::Experimental),
    ("Icelandic", Support::Experimental),
    ("Indonesian", Support::Experimental),
    ("Irish", Support::Experimental),
    ("Italian", Support::Experimental),
    ("Kurdish", Support::Experimental),
    ("Latin", Support::Experimental),
    ("Latvian", Support::Experimental),
    ("Lithuanian", Support::Experimental),
    ("Luxembourgish", Support::Experimental),
    ("Malay", Support::Experimental),
    ("Maltese", Support::Experimental),
    ("Maori", Support::Experimental),
    ("Norwegian", Support::Experimental),
    ("Occitan", Support::Experimental),
    ("Polish", Support::Experimental),
    ("Portuguese", Support::Experimental),
    ("Quechua", Support::Experimental),
    ("Romanian", Support::Experimental),
    ("Romansh", Support::Experimental),
    ("Serbian (Latin)", Support::Experimental),
    ("Slovak", Support::Experimental),
    ("Slovenian", Support::Experimental),
    ("Spanish", Support::Experimental),
    ("Swahili", Support::Experimental),
    ("Swedish", Support::Experimental),
    ("Tagalog", Support::Experimental),
    ("Turkish", Support::Experimental),
    ("Uzbek", Support::Experimental),
    ("Welsh", Support::Experimental),
    ("Amharic", Support::NeedsPack),
    ("Arabic", Support::NeedsPack),
    ("Armenian", Support::NeedsPack),
    ("Belarusian", Support::NeedsPack),
    ("Bengali", Support::NeedsPack),
    ("Bulgarian", Support::NeedsPack),
    ("Burmese", Support::NeedsPack),
    ("Georgian", Support::NeedsPack),
    ("Greek", Support::NeedsPack),
    ("Gujarati", Support::NeedsPack),
    ("Hebrew", Support::NeedsPack),
    ("Hindi", Support::NeedsPack),
    ("Kannada", Support::NeedsPack),
    ("Kazakh", Support::NeedsPack),
    ("Khmer", Support::NeedsPack),
    ("Korean", Support::NeedsPack),
    ("Lao", Support::NeedsPack),
    ("Macedonian", Support::NeedsPack),
    ("Malayalam", Support::NeedsPack),
    ("Marathi", Support::NeedsPack),
    ("Mongolian", Support::NeedsPack),
    ("Nepali", Support::NeedsPack),
    ("Odia", Support::NeedsPack),
    ("Persian", Support::NeedsPack),
    ("Punjabi", Support::NeedsPack),
    ("Russian", Support::NeedsPack),
    ("Sanskrit", Support::NeedsPack),
    ("Serbian (Cyrillic)", Support::NeedsPack),
    ("Sinhala", Support::NeedsPack),
    ("Tamil", Support::NeedsPack),
    ("Telugu", Support::NeedsPack),
    ("Thai", Support::NeedsPack),
    ("Tibetan", Support::NeedsPack),
    ("Ukrainian", Support::NeedsPack),
    ("Urdu", Support::NeedsPack),
    ("Vietnamese", Support::NeedsPack),
];

/// Every language, in the order shown: "Auto" first.
pub fn languages() -> Vec<LanguageInfo> {
    TABLE
        .iter()
        .map(|&(name, support)| LanguageInfo { name, support })
        .collect()
}

/// A language that can be chosen. Anything else, such as one that needs a pack
/// or a name from an older settings file, becomes "Auto".
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "String", into = "String")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Language(String);

impl Language {
    pub fn name(&self) -> &str {
        &self.0
    }
}

impl Default for Language {
    fn default() -> Self {
        Self("Auto".into())
    }
}

impl From<String> for Language {
    fn from(name: String) -> Self {
        let offered = TABLE
            .iter()
            .any(|&(n, support)| n == name && support != Support::NeedsPack);
        if offered { Self(name) } else { Self::default() }
    }
}

impl From<Language> for String {
    fn from(language: Language) -> Self {
        language.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_readable_languages_can_be_chosen() {
        let chosen = |name: &str| Language::from(name.to_owned()).name().to_owned();
        assert_eq!(chosen("French"), "French");
        for refused in ["Hindi", "Vietnamese", "Klingon", ""] {
            assert_eq!(chosen(refused), "Auto", "{refused}");
        }
    }

    #[test]
    fn auto_is_first_names_are_unique_and_only_english_is_tested() {
        let all = languages();
        assert_eq!(all[0].name, "Auto");
        let tested: Vec<_> = all
            .iter()
            .filter(|l| l.support == Support::Tested)
            .collect();
        assert_eq!(tested.len(), 2, "Auto and English");
        let mut names: Vec<_> = all.iter().map(|l| l.name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), all.len());
    }
}
