//! Languages, ported from spider6 `framework.Language`.
//!
//! Mirrors the source's minimal two-language enum (EN / TH). `Language` is
//! pulled forward here as a `Session` prerequisite; it was nominally a
//! batch-4 item.

/// Mirrors the `Language` sealed enum.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Language {
    En,
    Th,
}

impl Language {
    /// The two-letter code. Mirrors the enum's `cde` field.
    pub fn cde(&self) -> &'static str {
        match self {
            Language::En => "EN",
            Language::Th => "TH",
        }
    }

    /// The lowercase code — the `<html lang>` attribute, the `spd7_lang`
    /// cookie value, and the header switcher's `&lang=` param all use the
    /// lowercase form, so this is a `cde()` companion (the source carries
    /// only the uppercase `cde`).
    pub fn code(&self) -> &'static str {
        match self {
            Language::En => "en",
            Language::Th => "th",
        }
    }

    /// The human-readable language name. Mirrors the enum's `name` field.
    pub fn name(&self) -> &'static str {
        match self {
            Language::En => "English",
            Language::Th => "Thai",
        }
    }

    /// Look up a language by its two-letter code; anything but "TH" yields EN.
    /// Mirrors `Language.find`.
    pub fn find(cde: &str) -> Language {
        if cde == "TH" {
            Language::Th
        } else {
            Language::En
        }
    }

    /// Toggle EN \<-\> TH. Mirrors `Language.switcher`.
    pub fn switcher(current: Language) -> Language {
        if current == Language::En {
            Language::Th
        } else {
            Language::En
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_and_names() {
        assert_eq!(Language::En.cde(), "EN");
        assert_eq!(Language::En.name(), "English");
        assert_eq!(Language::Th.cde(), "TH");
        assert_eq!(Language::Th.name(), "Thai");
        // The lowercase code (html lang / spd7_lang cookie / switcher &lang=).
        assert_eq!(Language::En.code(), "en");
        assert_eq!(Language::Th.code(), "th");
    }

    #[test]
    fn find_defaults_to_en() {
        assert_eq!(Language::find("TH"), Language::Th);
        assert_eq!(Language::find("EN"), Language::En);
        assert_eq!(Language::find("fr"), Language::En);
    }

    #[test]
    fn switcher_toggles() {
        assert_eq!(Language::switcher(Language::En), Language::Th);
        assert_eq!(Language::switcher(Language::Th), Language::En);
    }
}
