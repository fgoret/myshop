//! HTML/CSS regular-expression constants, ported from spider6
//! `misc.HtmlPatterns`.
//!
//! The source compiles Java `Pattern`s and exposes a couple of Guava
//! `Predicate[String]` values. This port keeps the raw `regex::Regex` constants
//! and, where the source wraps two patterns in `matchesEither`, exposes them as
//! static closures via [`matches_either`].
//!
//! Fidelity note: Java regex possessive quantifiers (`*+`) and `Pattern.DOTALL`
//! are not supported by the `regex` crate; they are replaced by the behaviourally
//! equivalent `*` and `(?s)` respectively (possessive vs. greedy only differ in
//! backtracking cost, not in what matches).

use std::sync::LazyLock;

use regex::Regex;

/// The 16 HTML/CSS colour names. Mirrors `COLOR_NAME`.
pub static COLOR_NAME: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?:aqua|black|blue|fuchsia|gray|grey|green|lime|maroon|navy|olive|purple|red|silver|teal|white|yellow)").unwrap()
});

/// 3- or 6-digit hex colour. Mirrors `COLOR_CODE`.
pub static COLOR_CODE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?:#(?:[0-9a-fA-F]{3}(?:[0-9a-fA-F]{3})?))").unwrap());

/// Mirrors `NUMBER_OR_PERCENT`.
pub static NUMBER_OR_PERCENT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[0-9]+%?").unwrap());

/// Mirrors `PARAGRAPH`.
pub static PARAGRAPH: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?:[\p{L}\p{N},'\.\s\-\_\(\)]|&[0-9]{2};)*").unwrap());

/// Mirrors `HTML_ID`.
pub static HTML_ID: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[a-zA-Z0-9:\-\_.]+").unwrap());

/// Mirrors `HTML_TITLE`.
pub static HTML_TITLE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[\p{L}\p{N}\s\-_',:\[\]!./\\\(\)&]*").unwrap());

/// Mirrors `HTML_CLASS`.
pub static HTML_CLASS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[a-zA-Z0-9\s,\-_]+").unwrap());

/// Mirrors `ONSITE_URL`.
pub static ONSITE_URL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?:[\p{L}\p{N}\\.\#@\$%+\&;\-_~,\?=/!]+|\#(\w)+)").unwrap());

/// Mirrors `OFFSITE_URL` (Java `*+` → Rust `*`).
pub static OFFSITE_URL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\s*(?:(?:ht|f)tps?://|mailto:)[\p{L}\p{N}][\p{L}\p{N}\p{Zs}\.\#\@\$%+\&;:\-_~,\?=/!\(\)]*\s*")
        .unwrap()
});

/// Mirrors `NUMBER`.
pub static NUMBER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[+-]?(?:(?:[0-9]+(?:\.[0-9]*)?)|\.[0-9]+)").unwrap());

/// Mirrors `NAME`.
pub static NAME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[a-zA-Z0-9\-_$]+").unwrap());

/// Mirrors `ALIGN`.
pub static ALIGN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)center|left|right|justify|char").unwrap());

/// Mirrors `VALIGN`.
pub static VALIGN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)baseline|bottom|middle|top").unwrap());

/// Whole-string match — mirrors Java `Pattern.matcher(s).matches()` (the
/// pattern must consume the entire input). Rust's `Regex::is_match` is a
/// "find anywhere" search, so the source's whole-match semantics need this.
pub fn whole_match(re: &Regex, s: &str) -> bool {
    re.find(s)
        .is_some_and(|m| m.start() == 0 && m.end() == s.len())
}

/// A whole-string match predicate over two regexes. Mirrors the source's
/// `matchesEither` returning a `Predicate[String]`.
pub type EitherMatcher = Box<dyn Fn(&str) -> bool + Send + Sync>;

/// True when either `a` or `b` matches the whole string. Mirrors
/// `matchesEither`.
pub fn matches_either(a: &'static Regex, b: &'static Regex) -> EitherMatcher {
    Box::new(move |s: &str| whole_match(a, s) || whole_match(b, s))
}

/// Colour name **or** hex code. Mirrors `COLOR_NAME_OR_COLOR_CODE`.
pub static COLOR_NAME_OR_COLOR_CODE: LazyLock<EitherMatcher> =
    LazyLock::new(|| matches_either(&COLOR_NAME, &COLOR_CODE));

/// Onsite **or** offsite URL. Mirrors `ONSITE_OR_OFFSITE_URL`.
pub static ONSITE_OR_OFFSITE_URL: LazyLock<EitherMatcher> =
    LazyLock::new(|| matches_either(&ONSITE_URL, &OFFSITE_URL));

/// Mirrors `HISTORY_BACK`. Java's `\Q…\E` quoted section is not supported by
/// the Rust `regex` crate, so the literal `history.go(-1)` is escaped manually.
pub static HISTORY_BACK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?:javascript:)?history\.go\(-1\)").unwrap());

/// Mirrors `ONE_CHAR` (`Pattern.DOTALL` → `(?s)`).
pub static ONE_CHAR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?s).?").unwrap());

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn color_patterns() {
        assert!(whole_match(&COLOR_NAME, "red"));
        assert!(whole_match(&COLOR_NAME, "maroon"));
        assert!(!whole_match(&COLOR_NAME, "re"));
        assert!(whole_match(&COLOR_CODE, "#abc"));
        assert!(whole_match(&COLOR_CODE, "#aabbcc"));
        assert!(!whole_match(&COLOR_CODE, "#abcde"));
        assert!(COLOR_NAME_OR_COLOR_CODE("red"));
        assert!(COLOR_NAME_OR_COLOR_CODE("#fff"));
        assert!(!COLOR_NAME_OR_COLOR_CODE("nope"));
    }

    #[test]
    fn number_and_name() {
        assert!(whole_match(&NUMBER, "3.14"));
        assert!(whole_match(&NUMBER, "-42"));
        assert!(whole_match(&NUMBER, ".5"));
        assert!(!whole_match(&NUMBER, "abc"));
        assert!(whole_match(&NAME, "abc_1-2$"));
        assert!(!whole_match(&NAME, "ab c"));
    }

    #[test]
    fn align_valign_case_insensitive() {
        assert!(ALIGN.is_match("CENTER"));
        assert!(ALIGN.is_match("left"));
        assert!(VALIGN.is_match("Top"));
        assert!(VALIGN.is_match("middle"));
    }

    #[test]
    fn url_patterns() {
        assert!(ONSITE_URL.is_match("/about/us"));
        assert!(OFFSITE_URL.is_match("http://example.com/page"));
        assert!(OFFSITE_URL.is_match("mailto:x@y.z"));
        assert!(ONSITE_OR_OFFSITE_URL("https://spider.co/x"));
        assert!(ONSITE_OR_OFFSITE_URL("/relative/path"));
    }

    #[test]
    fn misc_patterns() {
        assert!(HISTORY_BACK.is_match("history.go(-1)"));
        assert!(HISTORY_BACK.is_match("javascript:history.go(-1)"));
        assert!(ONE_CHAR.is_match("a"));
        assert!(ONE_CHAR.is_match(""));
        assert!(PARAGRAPH.is_match("a word 123, (fine)"));
        assert!(HTML_ID.is_match("id-1.x"));
        assert!(HTML_TITLE.is_match("a \"b\" c"));
        assert!(HTML_CLASS.is_match("c1 c2"));
        assert!(NUMBER_OR_PERCENT.is_match("50%"));
        assert!(NUMBER_OR_PERCENT.is_match("123"));
    }
}
