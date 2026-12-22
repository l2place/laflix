//! Language vocabulary shared by the stream normalizer and the resolver.
//!
//! The normalizer stores a readable canonical label (`English`, `Russian`,
//! `Multi`, ...) on each candidate. The resolver matches preferred languages
//! (codes such as `en`/`eng` or labels such as `English`) against that label
//! and against title/description text using the same table.

use std::sync::LazyLock;

use regex::Regex;

/// One canonical language label and every token that identifies it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LanguageDef {
    /// Canonical readable label stored on candidates, e.g. `"English"`.
    pub label: &'static str,
    /// Lowercase aliases: English names, native names, ISO 639 codes and
    /// multi-language phrases. Every label in lowercase form is also an alias.
    pub aliases: &'static [&'static str],
}

/// Canonical languages recognized by LAFLIX stream metadata.
pub const LANGUAGES: &[LanguageDef] = &[
    LanguageDef {
        label: "English",
        aliases: &["english", "en", "eng"],
    },
    LanguageDef {
        label: "Russian",
        aliases: &["russian", "ru", "rus", "русский", "рус"],
    },
    LanguageDef {
        label: "Spanish",
        aliases: &["spanish", "es", "spa", "español", "espanol", "castellano"],
    },
    LanguageDef {
        label: "French",
        aliases: &["french", "fr", "fra", "fre", "français", "francais"],
    },
    LanguageDef {
        label: "German",
        aliases: &["german", "de", "deu", "ger", "deutsch"],
    },
    LanguageDef {
        label: "Italian",
        aliases: &["italian", "it", "ita", "italiano"],
    },
    LanguageDef {
        label: "Portuguese",
        aliases: &["portuguese", "pt", "por", "português", "portugues"],
    },
    LanguageDef {
        label: "Hindi",
        aliases: &["hindi", "hi", "hin"],
    },
    LanguageDef {
        label: "Japanese",
        aliases: &["japanese", "ja", "jpn", "日本語"],
    },
    LanguageDef {
        label: "Korean",
        aliases: &["korean", "ko", "kor", "한국어"],
    },
    LanguageDef {
        label: "Chinese",
        aliases: &[
            "chinese", "zh", "zho", "chi", "cmn", "mandarin", "中文", "国语", "國語",
        ],
    },
    LanguageDef {
        label: "Arabic",
        aliases: &["arabic", "ar", "ara", "العربية"],
    },
    LanguageDef {
        label: "Turkish",
        aliases: &["turkish", "tr", "tur", "türkçe", "turkce"],
    },
    LanguageDef {
        label: "Polish",
        aliases: &["polish", "pl", "pol", "polski"],
    },
    LanguageDef {
        label: "Ukrainian",
        aliases: &["ukrainian", "uk", "ukr", "українська", "украинский"],
    },
    LanguageDef {
        label: "Dutch",
        aliases: &["dutch", "nl", "nld", "dut", "nederlands"],
    },
    LanguageDef {
        label: "Swedish",
        aliases: &["swedish", "sv", "swe", "svenska"],
    },
    LanguageDef {
        label: "Nordic",
        aliases: &["nordic"],
    },
    LanguageDef {
        label: "Multi",
        aliases: &[
            "multi",
            "dual audio",
            "dual-audio",
            "multi audio",
            "multi-audio",
            "multi language",
            "multi-language",
            "multilanguage",
        ],
    },
];

/// Find the language definition matching a label or alias (case-insensitive).
pub fn language_definition(token: &str) -> Option<&'static LanguageDef> {
    let needle = token.trim().to_lowercase();
    if needle.is_empty() {
        return None;
    }
    LANGUAGES.iter().find(|def| {
        def.label.to_lowercase() == needle || def.aliases.iter().any(|alias| *alias == needle)
    })
}

/// Canonical label for a label or alias, e.g. `"en"` / `"eng"` → `"English"`.
pub fn canonical_language(token: &str) -> Option<&'static str> {
    language_definition(token).map(|def| def.label)
}

/// All lowercase forms a preferred-language token can match: the token itself,
/// the canonical label and every alias (codes, names, native names). Unknown
/// tokens yield just the trimmed lowercase token.
pub fn language_forms(token: &str) -> Vec<String> {
    let needle = token.trim().to_lowercase();
    if needle.is_empty() {
        return Vec::new();
    }
    let mut forms = vec![needle];
    if let Some(def) = language_definition(&forms[0]) {
        forms.push(def.label.to_lowercase());
        forms.extend(def.aliases.iter().map(|alias| (*alias).to_string()));
    }
    forms.sort();
    forms.dedup();
    forms
}

/// Aliases the normalizer's text detector is allowed to look for. Short ASCII
/// codes (`it`, `de`, `hi`, `eng`, ...) are excluded so ordinary words and
/// titles such as "It" are not misread as languages; they still resolve
/// through [`canonical_language`] when they appear as user preferences.
fn is_detectable_alias(alias: &str) -> bool {
    let ascii_alnum = alias.chars().all(|c| c.is_ascii_alphanumeric());
    if ascii_alnum && alias.chars().count() <= 3 {
        return false;
    }
    true
}

static DETECT_RE: LazyLock<Regex> = LazyLock::new(|| {
    let mut aliases: Vec<String> = Vec::new();
    for def in LANGUAGES {
        for alias in def.aliases {
            if is_detectable_alias(alias) {
                aliases.push((*alias).to_string());
            }
        }
    }
    // Longest alternatives first so "multi-audio" wins over "multi" at the
    // same start position.
    aliases.sort_by(|a, b| b.chars().count().cmp(&a.chars().count()).then_with(|| a.cmp(b)));
    aliases.dedup();
    let alternation = aliases
        .iter()
        .map(|alias| regex::escape(alias))
        .collect::<Vec<_>>()
        .join("|");
    Regex::new(&format!("(?i)\\b(?:{alternation})\\b")).expect("static language regex is valid")
});

/// First language mentioned in free-form stream text (title, description,
/// name, filename), as its canonical label.
pub(crate) fn detect_language(text: &str) -> Option<String> {
    if text.is_empty() {
        return None;
    }
    let matched = DETECT_RE.find(text)?;
    let token = matched.as_str().to_lowercase();
    LANGUAGES
        .iter()
        .find(|def| def.aliases.iter().any(|alias| *alias == token))
        .map(|def| def.label.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonical_lookup_handles_codes_labels_and_native_names() {
        assert_eq!(canonical_language("en"), Some("English"));
        assert_eq!(canonical_language("ENG"), Some("English"));
        assert_eq!(canonical_language("  English "), Some("English"));
        assert_eq!(canonical_language("ru"), Some("Russian"));
        assert_eq!(canonical_language("español"), Some("Spanish"));
        assert_eq!(canonical_language("Dual Audio"), Some("Multi"));
        assert_eq!(canonical_language("nordic"), Some("Nordic"));
        assert_eq!(canonical_language("klingon"), None);
        assert_eq!(canonical_language(""), None);
    }

    #[test]
    fn forms_include_codes_and_labels() {
        let forms = language_forms("en");
        assert!(forms.contains(&"en".to_string()));
        assert!(forms.contains(&"eng".to_string()));
        assert!(forms.contains(&"english".to_string()));
        assert_eq!(language_forms("xx"), vec!["xx".to_string()]);
        assert!(language_forms("  ").is_empty());
    }

    #[test]
    fn detection_ignores_short_codes_but_finds_names() {
        assert_eq!(detect_language("It.2017.1080p"), None);
        assert_eq!(detect_language("Movie.2020.English.1080p").as_deref(), Some("English"));
        assert_eq!(detect_language("Фильм (Russian) 720p").as_deref(), Some("Russian"));
        assert_eq!(detect_language("Dual Audio 1080p").as_deref(), Some("Multi"));
        assert_eq!(detect_language("Multi-Audio 1080p").as_deref(), Some("Multi"));
        assert_eq!(detect_language("Nordic 1080p").as_deref(), Some("Nordic"));
        assert_eq!(detect_language("French / German").as_deref(), Some("French"));
    }
}
