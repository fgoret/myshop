//! `Stuff`, ported from spider6 `framework.Stuff`.
//!
//! Batch 3 ported the numeric `scan_*` helpers the session/request layers use.
//! **Batch 4 completes the object** with the string/number formatting,
//! quoting, SQL-fragment, and small-utility helpers.
//!
//! Notes on fidelity:
//! - Scala's `BigDecimal` maps to `rust_decimal::Decimal`; `HALF_UP` rounding
//!   maps to `RoundingStrategy::HalfAwayFromZero`.
//! - `md5` mirrors the source's `new BigInteger(1, digest).toString(16)`, which
//!   drops leading zeros; the hex here is likewise trimmed.
//! - `resource_as_stream` reads from a directory named by the
//!   `SPIDER7_RESOURCE_DIR` env var (the source uses the context
//!   classloader); it returns the bytes rather than a stream.
//! - `unicode_contents` / `unicode_script` approximate `Character.UnicodeScript`
//!   with a small [`UnicodeScript`] set (the only in-scope consumer detects
//!   Thai vs Latin names).

use std::collections::HashMap;

use rust_decimal::prelude::ToPrimitive;
use rust_decimal::{Decimal, RoundingStrategy};

use crate::misc::accounting_data_access::AccountingDataAccess;

// ---------------------------------------------------------------------------
// Numeric scanners (batch 3, kept verbatim)
// ---------------------------------------------------------------------------

/// Mirrors `Stuff.scanOptInt`: trim, drop commas, then read a `Float` and round
/// to an `Int`.
pub fn scan_opt_int(s: &str) -> Option<i32> {
    s.trim()
        .replace(',', "")
        .parse::<f32>()
        .ok()
        .map(|f| f.round() as i32)
}

/// Mirrors `Stuff.scanInt(str, default)`.
pub fn scan_int(s: &str, default: i32) -> i32 {
    scan_opt_int(s).unwrap_or(default)
}

/// Mirrors `Stuff.scanOptDouble`: trim, drop commas, then read a `Double`.
pub fn scan_opt_double(s: &str) -> Option<f64> {
    s.trim().replace(',', "").parse::<f64>().ok()
}

/// Mirrors `Stuff.scanDouble(str, default)`.
pub fn scan_double(s: &str, default: f64) -> f64 {
    scan_opt_double(s).unwrap_or(default)
}

/// Mirrors `Stuff.scanBoolean(str, default)`: "1"/"true"/"y" → true,
/// "0"/"false"/"n" → false, anything else → `default`.
pub fn scan_bool(s: &str, default: bool) -> bool {
    match s.trim().to_lowercase().as_str() {
        "1" | "true" | "y" => true,
        "0" | "false" | "n" => false,
        _ => default,
    }
}

/// Mirrors `Stuff.scanOptFloat`: trim, drop commas, then read a `Float`.
pub fn scan_opt_float(s: &str) -> Option<f32> {
    s.trim().replace(',', "").parse::<f32>().ok()
}

/// Mirrors `Stuff.scanFloat(str, default)`.
pub fn scan_float(s: &str, default: f32) -> f32 {
    scan_opt_float(s).unwrap_or(default)
}

/// Mirrors `Stuff.scanOptBigDecimal`: trim, drop commas, then parse a
/// `BigDecimal` (`None` on failure).
pub fn scan_opt_big_decimal(s: &str) -> Option<Decimal> {
    s.trim().replace(',', "").parse::<Decimal>().ok()
}

/// Mirrors `Stuff.scanBigDecimal(str, default)`.
pub fn scan_big_decimal(s: &str, default: Decimal) -> Decimal {
    scan_opt_big_decimal(s).unwrap_or(default)
}

// ---------------------------------------------------------------------------
// Number / currency formatting
// ---------------------------------------------------------------------------

/// Display scale for manager-level formatting. Mirrors the source's
/// `DisplayThousands` sealed hierarchy (the `divider` field is cosmetic here).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DisplayThousands {
    /// Satang (cent) scale.
    ShowSatangs,
    /// Baht (whole-unit) scale.
    ShowBahts,
    /// Thousand scale.
    ShowThousands,
}

/// Format an integer with comma thousands-grouping. Mirrors `Stuff.fi`.
pub fn fi(i: i64, blank_if_zero: bool) -> String {
    if i == 0 && blank_if_zero {
        return String::new();
    }
    let sign = if i < 0 { "-" } else { "" };
    format!("{sign}{}", group_thousands(&i.unsigned_abs().to_string()))
}

/// Insert a comma every 3 digits from the right. Mirrors the source's
/// `.reverse.grouped(3).mkString(",").reverse`.
fn group_thousands(digits: &str) -> String {
    let reversed: String = digits.chars().rev().collect();
    let grouped: Vec<&str> = reversed
        .as_bytes()
        .chunks(3)
        .map(|c| std::str::from_utf8(c).unwrap())
        .collect();
    grouped.join(",").chars().rev().collect()
}

/// `true` when the decimal is an integral value. Mirrors `isValidInt`.
fn is_valid_int(v: &Decimal) -> bool {
    v.fract().is_zero()
}

/// Mirrors the source's `small100` / `small10000` thresholds.
fn small_100() -> Decimal {
    Decimal::new(1, 2) // 0.01
}

fn small_10000() -> Decimal {
    Decimal::new(1, 4) // 0.0001
}

/// Format a decimal to two decimal places. Mirrors `Stuff.fc`.
pub fn fc(v: &Decimal, blank_if_zero: bool) -> String {
    let zeroed = if v.abs() < small_100() {
        Decimal::ZERO
    } else {
        *v
    };
    if blank_if_zero && zeroed.is_zero() {
        return String::new();
    }
    let vabs = zeroed.abs();
    let rounded = vabs.round_dp_with_strategy(2, RoundingStrategy::MidpointAwayFromZero);
    let i = rounded.trunc();
    let f = ((rounded - i) * Decimal::from(100)).round();
    let frac = f.to_u32().unwrap_or(0);
    let sign = if zeroed < Decimal::ZERO { "-" } else { "" };
    format!("{sign}{}.{frac:02}", fi(i.to_i64().unwrap_or(0), false))
}

/// Format to four decimal places. Mirrors `Stuff.fc4`.
pub fn fc4(v: &Decimal, blank_if_zero: bool) -> String {
    let zeroed = if v.abs() < small_10000() {
        Decimal::ZERO
    } else {
        *v
    };
    if blank_if_zero && zeroed.is_zero() {
        return String::new();
    }
    let vabs = zeroed.abs();
    let rounded = vabs.round_dp_with_strategy(4, RoundingStrategy::MidpointAwayFromZero);
    let i = rounded.trunc();
    let f = ((rounded - i) * Decimal::from(10000)).round();
    let frac = f.to_u64().unwrap_or(0);
    let sign = if zeroed < Decimal::ZERO { "-" } else { "" };
    format!("{sign}{}.{frac:04}", fi(i.to_i64().unwrap_or(0), false))
}

/// Try to format a decimal as an integer, else as currency (2dp). Mirrors
/// `Stuff.fqty`.
pub fn fqty(v: &Decimal, blank_if_zero: bool) -> String {
    let zeroed = if v.abs() < small_100() {
        Decimal::ZERO
    } else {
        *v
    };
    if is_valid_int(&zeroed) {
        fi(zeroed.to_i64().unwrap_or(0), blank_if_zero)
    } else {
        fc(&zeroed, blank_if_zero)
    }
}

/// Try to format a decimal as an integer, else to 4dp. Mirrors `Stuff.fqty4`.
pub fn fqty4(v: &Decimal, blank_if_zero: bool) -> String {
    let zeroed = if v.abs() < small_10000() {
        Decimal::ZERO
    } else {
        *v
    };
    if is_valid_int(&zeroed) {
        fi(zeroed.to_i64().unwrap_or(0), blank_if_zero)
    } else {
        fc4(&zeroed, blank_if_zero)
    }
}

/// Format to currency, or the hidden text, gated on an access door. Mirrors
/// `Stuff.checkedFc`.
pub fn checked_fc(
    v: &Decimal,
    blank_if_zero: bool,
    hidden_text: &str,
    ada: &AccountingDataAccess,
) -> String {
    if ada.pass() {
        fc(v, blank_if_zero)
    } else {
        hidden_text.to_string()
    }
}

/// Manager-scale formatting. Mirrors `Stuff.fmgr`.
pub fn fmgr(v: &Decimal, blank_if_zero: bool, mode: DisplayThousands) -> String {
    match mode {
        DisplayThousands::ShowSatangs => fc(v, blank_if_zero),
        DisplayThousands::ShowBahts => {
            let vi = v.round_dp_with_strategy(0, RoundingStrategy::MidpointAwayFromZero);
            fi(vi.to_i64().unwrap_or(0), blank_if_zero)
        }
        DisplayThousands::ShowThousands => {
            let vi = (v / Decimal::from(1000))
                .round_dp_with_strategy(0, RoundingStrategy::MidpointAwayFromZero);
            fi(vi.to_i64().unwrap_or(0), blank_if_zero)
        }
    }
}

/// Gate on an access door, then format. Mirrors `Stuff.checkedFMgr`.
pub fn checked_fmgr(
    v: &Decimal,
    blank_if_zero: bool,
    hidden_text: &str,
    mode: DisplayThousands,
    ada: &AccountingDataAccess,
) -> String {
    if ada.pass() {
        fmgr(v, blank_if_zero, mode)
    } else {
        hidden_text.to_string()
    }
}

/// Format a percent value `v * 100 / base`. Mirrors `Stuff.fpc`.
pub fn fpc(v: &Decimal, base: &Decimal, show_decimals: bool, na_string: &str) -> String {
    if base.is_zero() {
        return na_string.to_string();
    }
    let pc = (*v * Decimal::from(100)) / *base;
    if show_decimals {
        fc(&pc, false)
    } else {
        fi(pc.trunc().to_i64().unwrap_or(0), false)
    }
}

// ---------------------------------------------------------------------------
// String padding / casing
// ---------------------------------------------------------------------------

/// Left-align to width `w`. Mirrors `Stuff.left`.
pub fn left(s: &str, w: i32) -> String {
    if w <= 0 {
        return String::new();
    }
    let n = s.chars().count();
    if s.is_empty() {
        " ".repeat(w as usize)
    } else if n >= w as usize {
        s.chars().take(w as usize).collect()
    } else {
        format!("{s}{}", " ".repeat(w as usize - n))
    }
}

/// Centre-align to width `w`. Mirrors `Stuff.center`.
pub fn center(s: &str, w: i32) -> String {
    if w <= 0 {
        return String::new();
    }
    let n = s.chars().count();
    if s.is_empty() {
        " ".repeat(w as usize)
    } else if n >= w as usize {
        s.chars().take(w as usize).collect()
    } else {
        let total = w as usize - n;
        let lb = total / 2;
        let rb = total - lb;
        format!("{}{}{}", " ".repeat(lb), s, " ".repeat(rb))
    }
}

/// Right-align to width `w`. Mirrors `Stuff.right`.
pub fn right(s: &str, w: i32) -> String {
    if w <= 0 {
        return String::new();
    }
    let n = s.chars().count();
    if s.is_empty() {
        " ".repeat(w as usize)
    } else if n >= w as usize {
        s.chars().take(w as usize).collect()
    } else {
        format!("{}{s}", " ".repeat(w as usize - n))
    }
}

/// `i` spaces. Mirrors `Stuff.blanks`.
pub fn blanks(i: i32) -> String {
    " ".repeat(i.max(0) as usize)
}

/// Capitalise the first letter only. Mirrors `Stuff.capitalize`.
pub fn capitalize(s: &str) -> String {
    if s.is_empty() {
        return s.to_string();
    }
    let mut chars = s.chars();
    let first = chars.next().unwrap().to_uppercase();
    format!("{first}{}", chars.collect::<String>())
}

/// Convert to camelCase, collapsing non-alphanumeric runs. Mirrors
/// `Stuff.camelCase`.
pub fn camel_case(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut capitalize_next = false;
    let mut first = true;
    for c in input.chars() {
        if !c.is_alphanumeric() {
            if !first {
                capitalize_next = true;
            }
        } else {
            let up: String = c.to_uppercase().collect();
            let low: String = c.to_lowercase().collect();
            out.push_str(if capitalize_next { &up } else { &low });
            capitalize_next = false;
            first = false;
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Quoting (HTML / JS / SQL / JSON)
// ---------------------------------------------------------------------------

/// Quote an HTML string. Mirrors `Stuff.qh`.
pub fn qh(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 2);
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '"' => out.push_str("&quot;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(c),
        }
    }
    out
}

/// Quote a JS string. Mirrors `Stuff.qjs`.
pub fn qjs(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 2);
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\'' => out.push_str("\\'"),
            '\u{0008}' => out.push_str("\\b"),
            '\n' => out.push_str("\\n"),
            '\u{000C}' => out.push_str("\\f"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\\' => out.push_str("\\\\"),
            _ => out.push(c),
        }
    }
    out
}

/// Quote a SQL string literal. Mirrors `Stuff.qs`.
pub fn qs(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 2);
    for c in s.chars() {
        match c {
            '\u{0000}' => out.push_str("\\0"),
            '\'' => out.push_str("\\'"),
            '"' => out.push_str("\\\""),
            '\u{0008}' => out.push_str("\\b"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\\' => out.push_str("\\\\"),
            _ => out.push(c),
        }
    }
    out
}

// ---------------------------------------------------------------------------
// SQL fragments
// ---------------------------------------------------------------------------

/// `fld in (v1,v2...)`. Mirrors `Stuff.sqlIntIn`.
pub fn sql_int_in(fld_name: &str, values: &[i32], allow_empty: bool) -> String {
    if values.is_empty() {
        allow_empty.to_string()
    } else {
        let list: Vec<String> = values.iter().map(|v| v.to_string()).collect();
        format!("{fld_name} in ({})", list.join(","))
    }
}

/// `fld not in (v1,v2...)`. Mirrors `Stuff.sqlIntNotIn`.
pub fn sql_int_not_in(fld_name: &str, values: &[i32], allow_empty: bool) -> String {
    if values.is_empty() {
        allow_empty.to_string()
    } else {
        let list: Vec<String> = values.iter().map(|v| v.to_string()).collect();
        format!("{fld_name} not in ({})", list.join(","))
    }
}

/// `fld in ('v1','v2'...)` with SQL-quoted values. Mirrors `Stuff.sqlStrIn`.
pub fn sql_str_in(fld_name: &str, values: &[&str], allow_empty: bool) -> String {
    if values.is_empty() {
        allow_empty.to_string()
    } else {
        let list: Vec<String> = values.iter().map(|v| format!("'{}'", qs(v))).collect();
        format!("{fld_name} in ({})", list.join(","))
    }
}

/// `fld not in ('v1','v2'...)` with SQL-quoted values. Mirrors `Stuff.sqlStrNotIn`.
pub fn sql_str_not_in(fld_name: &str, values: &[&str], allow_empty: bool) -> String {
    if values.is_empty() {
        allow_empty.to_string()
    } else {
        let list: Vec<String> = values.iter().map(|v| format!("'{}'", qs(v))).collect();
        format!("{fld_name} not in ({})", list.join(","))
    }
}

// ---------------------------------------------------------------------------
// Small utilities
// ---------------------------------------------------------------------------

/// Map a boolean to `"Y"` / `"N"`. Mirrors `Stuff.bool2YN`.
pub fn bool2_yn(b: bool) -> &'static str {
    if b {
        "Y"
    } else {
        "N"
    }
}

/// Map a Y/N string to a boolean. Mirrors `Stuff.yn2Bool`.
pub fn yn2_bool(yn: &str) -> bool {
    yn == "Y" || yn == "y"
}

/// MD5 hex digest. Mirrors `Stuff.md5` (leading zeros dropped, as with the
/// source's `BigInteger(...).toString(16)`).
pub fn md5(s: &str) -> String {
    let hex = format!("{:x}", md5::compute(s.as_bytes()));
    let trimmed = hex.trim_start_matches('0');
    if trimmed.is_empty() {
        "0".to_string()
    } else {
        trimmed.to_string()
    }
}

/// A small approximation of `Character.UnicodeScript`. Mirrors the subset the
/// source's `unicodeScript`/`unicodeContents` actually need to detect Thai.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UnicodeScript {
    Latin,
    Thai,
    Other,
}

fn script_of(c: char) -> UnicodeScript {
    match c {
        '\u{0E00}'..='\u{0E7F}' => UnicodeScript::Thai,
        'A'..='Z' | 'a'..='z' => UnicodeScript::Latin,
        '\u{00C0}'..='\u{024F}' => UnicodeScript::Latin, // Latin-1 supp / Ext-A
        '\u{1E00}'..='\u{1EFF}' => UnicodeScript::Latin, // Extended-B
        _ => UnicodeScript::Other,
    }
}

/// Per-script letter counts. Mirrors `Stuff.unicodeContents`.
pub fn unicode_contents(s: &str) -> HashMap<UnicodeScript, i32> {
    let mut m: HashMap<UnicodeScript, i32> = HashMap::new();
    for c in s.chars().filter(|c| c.is_alphabetic()) {
        *m.entry(script_of(c)).or_insert(0) += 1;
    }
    m
}

/// The dominant script (non-Latin preferred on ties). Mirrors
/// `Stuff.unicodeScript`.
pub fn unicode_script(s: &str) -> UnicodeScript {
    let counts = unicode_contents(s);
    let max = counts.values().copied().max().unwrap_or(0);
    if max == 0 {
        return UnicodeScript::Latin;
    }
    for (scr, cnt) in &counts {
        if *cnt == max && *scr != UnicodeScript::Latin {
            return *scr;
        }
    }
    UnicodeScript::Latin
}

/// Reverse key and value of a map. Mirrors `Stuff.reverseMap`.
pub fn reverse_map<K, V>(m: &HashMap<K, V>) -> HashMap<V, K>
where
    K: std::hash::Hash + Eq + Clone,
    V: std::hash::Hash + Eq + Clone,
{
    m.iter().map(|(k, v)| (v.clone(), k.clone())).collect()
}

/// Break a string into lines of at most `line_length` chars, always returning
/// at least one (possibly empty) line. Mirrors `Stuff.breakLines`.
pub fn break_lines(s: &str, line_length: usize) -> Vec<String> {
    if s.is_empty() {
        return vec![String::new()];
    }
    if line_length == 0 {
        return vec![s.to_string()];
    }
    s.chars()
        .collect::<Vec<char>>()
        .chunks(line_length)
        .map(|chunk| chunk.iter().collect::<String>())
        .collect()
}

/// Read a classpath-style resource by name. Mirrors `Stuff.resourceAsStream`,
/// with the context classloader replaced by the `SPIDER7_RESOURCE_DIR`
/// directory; returns the bytes.
pub fn resource_as_stream(res: &str) -> Option<Vec<u8>> {
    let base = std::env::var("SPIDER7_RESOURCE_DIR").ok()?;
    std::fs::read(std::path::Path::new(&base).join(res)).ok()
}

/// True if the text contains a character in the Thai Unicode block. Mirrors
/// `Stuff.containsThaiCharacters`.
pub fn contains_thai_characters(text: &str) -> bool {
    if text.is_empty() {
        return false;
    }
    text.chars().any(|c| ('\u{0E00}'..='\u{0E7F}').contains(&c))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scan_int_works() {
        assert_eq!(scan_int("12", 0), 12);
        assert_eq!(scan_int("1,234", 0), 1234);
        assert_eq!(scan_int("3.7", 0), 4); // round
        assert_eq!(scan_int("  5 ", 0), 5);
        assert_eq!(scan_int("abc", 7), 7);
        assert_eq!(scan_int("", 9), 9);
    }

    #[test]
    fn scan_double_works() {
        assert_eq!(scan_double("3.5", 0.0), 3.5);
        assert_eq!(scan_double("1,234.5", 0.0), 1234.5);
        assert_eq!(scan_opt_double("xyz"), None);
        assert_eq!(scan_double("xyz", 1.5), 1.5);
    }

    #[test]
    fn scan_bool_works() {
        assert!(scan_bool("true", false));
        assert!(scan_bool("TRUE", false));
        assert!(scan_bool("1", false));
        assert!(scan_bool("y", false));
        assert!(!scan_bool("false", true));
        assert!(!scan_bool("0", true));
        assert!(!scan_bool("n", true));
        // Default on unknown.
        assert!(scan_bool("maybe", true));
        assert!(!scan_bool("maybe", false));
    }

    #[test]
    fn scan_float_and_big_decimal() {
        assert_eq!(scan_opt_float("3.5"), Some(3.5));
        assert_eq!(scan_float("1,2", 0.0), 12.0);
        assert_eq!(
            scan_big_decimal("1,234.5", Decimal::ZERO),
            "1234.5".parse::<Decimal>().unwrap()
        );
        assert_eq!(scan_big_decimal("oops", Decimal::from(7)), Decimal::from(7));
    }

    #[test]
    fn fi_groups_thousands() {
        assert_eq!(fi(1234567, false), "1,234,567");
        assert_eq!(fi(-1234567, false), "-1,234,567");
        assert_eq!(fi(0, false), "0");
        assert_eq!(fi(0, true), "");
        assert_eq!(fi(999, false), "999");
        assert_eq!(fi(1000, false), "1,000");
    }

    fn d(s: &str) -> Decimal {
        s.parse::<Decimal>().unwrap()
    }

    #[test]
    fn fc_formats_currency() {
        assert_eq!(fc(&d("3.456"), false), "3.46");
        assert_eq!(fc(&d("-1234.5"), false), "-1,234.50");
        assert_eq!(fc(&d("0.004"), false), "0.00"); // zeroed below 0.01
        assert_eq!(fc(&d("0.004"), true), "");
        assert_eq!(fc(&d("0"), true), "");
        assert_eq!(fc(&d("0"), false), "0.00");
    }

    #[test]
    fn fc4_formats_four_dp() {
        assert_eq!(fc4(&d("3.45678"), false), "3.4568");
        assert_eq!(fc4(&d("0.00004"), false), "0.0000"); // zeroed below 0.0001
    }

    #[test]
    fn fqty_switches_between_int_and_currency() {
        assert_eq!(fqty(&d("3"), false), "3");
        assert_eq!(fqty(&d("1234"), false), "1,234");
        assert_eq!(fqty(&d("3.5"), false), "3.50");
        assert_eq!(fqty(&d("3.0"), false), "3"); // integral
        assert_eq!(fqty(&d("0.004"), false), "0");
    }

    #[test]
    fn fmgr_scales() {
        assert_eq!(
            fmgr(&d("1234.56"), false, DisplayThousands::ShowSatangs),
            "1,234.56"
        );
        assert_eq!(
            fmgr(&d("1234.5"), false, DisplayThousands::ShowBahts),
            "1,235"
        );
        assert_eq!(
            fmgr(&d("1234500"), false, DisplayThousands::ShowThousands),
            "1,235"
        );
    }

    #[test]
    fn checked_gates_on_access() {
        let allowed = AccountingDataAccess::Allowed;
        let denied = AccountingDataAccess::Denied;
        assert_eq!(checked_fc(&d("3.5"), false, "HIDDEN", &allowed), "3.50");
        assert_eq!(checked_fc(&d("3.5"), false, "HIDDEN", &denied), "HIDDEN");
        assert_eq!(
            checked_fmgr(
                &d("1234"),
                false,
                "HIDDEN",
                DisplayThousands::ShowBahts,
                &allowed
            ),
            "1,234"
        );
        assert_eq!(
            checked_fmgr(
                &d("1234"),
                false,
                "HIDDEN",
                DisplayThousands::ShowBahts,
                &denied
            ),
            "HIDDEN"
        );
    }

    #[test]
    fn fpc_computes_percent() {
        assert_eq!(fpc(&d("1"), &d("4"), false, "N/A"), "25");
        assert_eq!(fpc(&d("1"), &d("4"), true, "N/A"), "25.00");
        assert_eq!(fpc(&d("1"), &d("0"), false, "N/A"), "N/A");
    }

    #[test]
    fn padding_helpers() {
        assert_eq!(left("abc", 5), "abc  ");
        assert_eq!(left("abcdef", 3), "abc");
        assert_eq!(left("", 3), "   ");
        assert_eq!(right("abc", 5), "  abc");
        assert_eq!(center("ab", 6), "  ab  "); // lb=2, rb=2
        assert_eq!(center("abc", 7), "  abc  "); // total=4, lb=2, rb=2
        assert_eq!(blanks(3), "   ");
    }

    #[test]
    fn casing() {
        assert_eq!(capitalize("hello"), "Hello");
        assert_eq!(capitalize(""), "");
        assert_eq!(camel_case("hello world"), "helloWorld");
        assert_eq!(camel_case("foo-bar_baz"), "fooBarBaz");
        assert_eq!(camel_case("HelloWorld"), "helloworld");
    }

    #[test]
    fn quoting() {
        assert_eq!(qh("<a>&b\"c"), "&lt;a&gt;&amp;b&quot;c");
        assert_eq!(qjs("a\"b'c\nd"), "a\\\"b\\'c\\nd");
        assert_eq!(qs("it's \"a\"\n100%"), "it\\'s \\\"a\\\"\\n100%");
    }

    #[test]
    fn sql_fragments() {
        assert_eq!(sql_int_in("id", &[1, 2, 3], false), "id in (1,2,3)");
        assert_eq!(sql_int_in("id", &[], true), "true");
        assert_eq!(sql_int_in("id", &[], false), "false");
        assert_eq!(sql_int_not_in("id", &[4], false), "id not in (4)");
        assert_eq!(
            sql_str_in("name", &["a", "b c"], false),
            "name in ('a','b c')"
        );
        assert_eq!(sql_str_not_in("name", &[], true), "true");
    }

    #[test]
    fn yn_mapping() {
        assert_eq!(bool2_yn(true), "Y");
        assert_eq!(bool2_yn(false), "N");
        assert!(yn2_bool("Y"));
        assert!(yn2_bool("y"));
        assert!(!yn2_bool("n"));
        assert!(!yn2_bool("X"));
    }

    #[test]
    fn md5_digest() {
        // Well-known MD5 of "abc".
        assert_eq!(md5("abc"), "900150983cd24fb0d6963f7d28e17f72");
        // Empty string.
        assert_eq!(md5(""), "d41d8cd98f00b204e9800998ecf8427e");
    }

    #[test]
    fn unicode_detection() {
        assert_eq!(unicode_script("hello"), UnicodeScript::Latin);
        assert_eq!(unicode_script("สวัสดี"), UnicodeScript::Thai);
        // "สวัสดี" is 6 alphabetic Thai chars (incl. vowel marks) →
        // dominant Thai.
        assert!(contains_thai_characters("สวัสดี"));
        assert!(!contains_thai_characters("hello"));
        assert!(!contains_thai_characters(""));
        // Counts.
        let counts = unicode_contents("สวัสดี");
        assert_eq!(counts.get(&UnicodeScript::Thai), Some(&6));
    }

    #[test]
    fn reverse_map_and_break_lines() {
        let m: HashMap<String, String> = [
            ("a".to_string(), "1".to_string()),
            ("b".to_string(), "2".to_string()),
        ]
        .into_iter()
        .collect();
        let rev = reverse_map(&m);
        assert_eq!(rev.get("1"), Some(&"a".to_string()));
        assert_eq!(break_lines("", 3), vec![""]);
        assert_eq!(break_lines("abcdefgh", 3), vec!["abc", "def", "gh"]);
        assert_eq!(break_lines("abc", 5), vec!["abc"]);
    }
}
