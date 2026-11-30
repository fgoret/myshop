//! The `app` binary's i18n layer (ticket 13): the string helper [`t`] that
//! picks one half of an inline en/th label pair, plus the date-picker
//! name tables ported verbatim from spider4
//! `framework/localization.rb` (the bank-module's selectors consume the
//! month/weekday names later).
//!
//! Provenance: the month/full-month/day-of-week tables are ported verbatim
//! from spider4 `framework/localization.rb` (`@@l10s['en'|'th'][:months]` /
//! `[:full_months]` / `[:abbr_dow]`); the [`t`] helper is myshop's own
//! (the source's per-string `l10n` lookups are not ported — views carry the
//! en/th pair at the call site instead).
//!
//! The convention: views carry every user-facing label as an en/th pair at
//! the call site — `t(lang, "Sign in", "เข้าสู่ระบบ")` — with **no hidden
//! translation table**; [`t`] just selects the half for the request's
//! [`Language`] (the `mshop_lang` cookie, default `en`).

use common::framework::language::Language;

/// The abbreviated month names, ported verbatim from spider4
/// `Localization.months` (the source's `@@l10s['th'/:en'][:months]`), with
/// the Thai strings byte-pinned by [`the_month_tables_port_spider4_verbatim`].
/// Consumed by the bank module's date selectors (ticket 13 lands the table
/// ahead of that work), so it is not yet called by the home screens.
#[allow(dead_code)]
pub fn months(lang: Language) -> &'static [&'static str] {
    match lang {
        Language::Th => &TH_MONTHS,
        Language::En => &EN_MONTHS,
    }
}

/// The full month names, ported verbatim from spider4
/// `Localization.full_months` (`@@l10s[lang][:full_months]`). Consumed by the
/// bank module's date selectors (ticket 13 lands the table ahead of that
/// work), so it is not yet called by the home screens.
#[allow(dead_code)]
pub fn full_months(lang: Language) -> &'static [&'static str] {
    match lang {
        Language::Th => &TH_FULL_MONTHS,
        Language::En => &EN_FULL_MONTHS,
    }
}

/// The abbreviated day-of-week names, ported verbatim from spider4
/// `Localization.abbr_dow` (`@@l10s[lang][:abbr_dow]`), in the source's
/// Sunday-first order. Consumed by the bank module's date selectors
/// (ticket 13 lands the table ahead of that work), so it is not yet called
/// by the home screens.
#[allow(dead_code)]
pub fn abbr_dow(lang: Language) -> &'static [&'static str] {
    match lang {
        Language::Th => &TH_ABBR_DOW,
        Language::En => &EN_ABBR_DOW,
    }
}

/// Pick the requested language's half of an inline en/th label pair.
///
/// `en`/`th` are the two literal halves the view carries; the caller chooses
/// which to emit via `lang` — there is no lookup table, so a call site shows
/// both languages side by side.
pub fn t<'a>(lang: Language, en: &'a str, th: &'a str) -> &'a str {
    match lang {
        Language::Th => th,
        Language::En => en,
    }
}

/// The spider4 `@@l10s['th'][:months]` values, byte-pinned.
const TH_MONTHS: [&str; 12] = [
    "ม.ค.",
    "ก.พ.",
    "มี.ค.",
    "เม.ย.",
    "พ.ค.",
    "มิ.ย.",
    "ก.ค.",
    "ส.ค.",
    "ก.ย.",
    "ต.ค.",
    "พ.ย.",
    "ธ.ค.",
];

/// The spider4 `@@l10s['en'][:months]` values.
const EN_MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// The spider4 `@@l10s['th'][:full_months]` values, byte-pinned.
const TH_FULL_MONTHS: [&str; 12] = [
    "มกราคม",
    "กุมภาพันธ์",
    "มีนาคม",
    "เมษายน",
    "พฤษภาคม",
    "มิถุนายน",
    "กรกฎาคม",
    "สิงหาคม",
    "กันยายน",
    "ตุลาคม",
    "พฤศจิกายน",
    "ธันวาคม",
];

/// The spider4 `@@l10s['en'][:full_months]` values.
const EN_FULL_MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

/// The spider4 `@@l10s['th'][:abbr_dow]` values (Sunday-first), byte-pinned.
const TH_ABBR_DOW: [&str; 7] = ["อา", "จ", "อ", "พ", "พฤ", "ศ", "ส"];

/// The spider4 `@@l10s['en'][:abbr_dow]` values (Sunday-first).
const EN_ABBR_DOW: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];

#[cfg(test)]
mod tests {
    use super::*;

    /// `t` picks the requested half of the pair.
    #[test]
    fn t_picks_the_right_half_of_the_pair() {
        assert_eq!(t(Language::En, "Sign in", "เข้าสู่ระบบ"), "Sign in");
        assert_eq!(t(Language::Th, "Sign in", "เข้าสู่ระบบ"), "เข้าสู่ระบบ");
        // Both halves are the same literal when a label is language-neutral.
        assert_eq!(t(Language::Th, "MyShop", "MyShop"), "MyShop");
    }

    /// The month/weekday tables pin spider4's exact bytes — the Thai and
    /// English strings verbatim from `framework/localization.rb`, in the
    /// source's order and cardinality (12 / 12 / 7). Each value is compared
    /// against an independently-typed literal (not re-derived from the const
    /// the accessor returns), so a mid-table byte drift fails the pin.
    #[test]
    fn the_month_tables_port_spider4_verbatim() {
        // spider4 `@@l10s['th'][:months]` / `[:full_months]` / `[:abbr_dow]`.
        assert_eq!(
            months(Language::Th),
            &[
                "ม.ค.",
                "ก.พ.",
                "มี.ค.",
                "เม.ย.",
                "พ.ค.",
                "มิ.ย.",
                "ก.ค.",
                "ส.ค.",
                "ก.ย.",
                "ต.ค.",
                "พ.ย.",
                "ธ.ค."
            ][..]
        );
        assert_eq!(
            full_months(Language::Th),
            &[
                "มกราคม",
                "กุมภาพันธ์",
                "มีนาคม",
                "เมษายน",
                "พฤษภาคม",
                "มิถุนายน",
                "กรกฎาคม",
                "สิงหาคม",
                "กันยายน",
                "ตุลาคม",
                "พฤศจิกายน",
                "ธันวาคม"
            ][..]
        );
        // Sunday-first, per the source.
        assert_eq!(
            abbr_dow(Language::Th),
            &["อา", "จ", "อ", "พ", "พฤ", "ศ", "ส"][..]
        );

        // spider4 `@@l10s['en'][...]`.
        assert_eq!(
            months(Language::En),
            &["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"][..]
        );
        assert_eq!(
            full_months(Language::En),
            &[
                "January",
                "February",
                "March",
                "April",
                "May",
                "June",
                "July",
                "August",
                "September",
                "October",
                "November",
                "December"
            ][..]
        );
        assert_eq!(
            abbr_dow(Language::En),
            &["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"][..]
        );

        // Cardinality.
        assert_eq!(months(Language::Th).len(), 12);
        assert_eq!(full_months(Language::En).len(), 12);
        assert_eq!(abbr_dow(Language::Th).len(), 7);
    }
}
