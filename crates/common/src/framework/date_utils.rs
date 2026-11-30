//! Date utilities, ported from spider6 `framework.DateUtils`.
//!
//! Calendar helpers over `chrono::NaiveDate`. Behaviour mirrors the Spider6
//! Scala source: month names, sentinel dates, formatting, parsing (anchored,
//! whole-string regexes, lowercased first — matching Scala `Regex` `case`
//! semantics), day/month/year arithmetic, and the small `Day`/`Month`/`Year`
//! value types.
//!
//! NOTE on the `monday_before`/`sunday_before`/`monday_after` trio: the Scala
//! source indexes by `DayOfWeek.ordinal` where `SUNDAY == 0`, so `mondayBefore`
//! actually yields the *Sunday* on-or-before the date and the "before/after"
//! helpers are shifted one weekday from their names. We reproduce the formulas
//! faithfully rather than "fixing" the naming.

use std::sync::LazyLock;

use chrono::{Datelike, Days, Months, NaiveDate, NaiveDateTime};
use regex::Regex;

use crate::framework::date_range::DateRange;
use crate::framework::partial_date::PartialDate;
use crate::misc::SpiderException;

/// `1970-01-01` sentinel. Mirrors `DateUtils.zero`.
pub const ZERO: NaiveDate = NaiveDate::from_ymd_opt(1970, 1, 1).unwrap();

/// `3000-01-01` sentinel. Mirrors `DateUtils.max`.
pub const MAX: NaiveDate = NaiveDate::from_ymd_opt(3000, 1, 1).unwrap();

/// Full month names (lowercase), index 0 = January. Mirrors `DateUtils.months`.
pub const MONTHS: [&str; 12] = [
    "january",
    "february",
    "march",
    "april",
    "may",
    "june",
    "july",
    "august",
    "september",
    "october",
    "november",
    "december",
];

/// Capitalize the leading character (inputs here are already lowercase, so the
/// rest is left as-is). Mirrors Scala `String.capitalize` for these names.
fn capitalize(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + &chars.collect::<String>(),
        None => String::new(),
    }
}

/// Three-letter lowercase month name ("jan".."dec") for a 1-based month.
fn month_abbr_lower(month: u32) -> &'static str {
    &MONTHS[(month - 1) as usize][..3]
}

/// Capitalized three-letter month name ("Jan".."Dec"). Mirrors
/// `DateUtils.monthName` (`int2Month(month).capitalize.take(3)`).
pub fn month_name(d: NaiveDate) -> String {
    capitalize(month_abbr_lower(d.month()))
}

/// Capitalized full month name ("January".."December"). Used by `fmt_full`.
fn full_month_name(d: NaiveDate) -> String {
    capitalize(MONTHS[(d.month() - 1) as usize])
}

/// Month number (1..=12) from a 3+-letter name, case-insensitive; the key is
/// `name.take(3)`. Mirrors `DateUtils.month2Int` + the `m.take(3)` lookup.
pub fn month_no_from_abbr(name: &str) -> Option<u32> {
    let key: String = name.to_lowercase().chars().take(3).collect();
    MONTHS
        .iter()
        .position(|full| full[..3] == key)
        .map(|i| i as u32 + 1)
}

/// Month number (1..=12) from a full name, case-insensitive. Mirrors
/// `DateUtils.fullMonth2Int`.
pub fn month_no_from_full(name: &str) -> Option<u32> {
    let lower = name.to_lowercase();
    MONTHS
        .iter()
        .position(|full| *full == lower.as_str())
        .map(|i| i as u32 + 1)
}

/// Today's calendar date in the local timezone. Mirrors `DateUtils.today`.
pub fn today() -> NaiveDate {
    chrono::Local::now().date_naive()
}

/// "DD/MM/YYYY" (2-digit day/month, 4-digit year). Mirrors `DateUtils.fmtShort`.
pub fn fmt_short(d: NaiveDate) -> String {
    format!("{:02}/{:02}/{:04}", d.day(), d.month(), d.year())
}

/// "DD Mon YY" — 2-digit day, abbreviated month, 2-digit year.
/// Mirrors `DateUtils.fmtMedium(dt: Date)`.
pub fn fmt_medium(d: NaiveDate) -> String {
    format!("{:02} {} {:02}", d.day(), month_name(d), d.year() % 100)
}

/// Mirrors `DateUtils.fmtMedium(dt: Option[Date], default)` — returns `default`
/// when the date is `None`.
pub fn fmt_medium_opt(d: Option<NaiveDate>, default: &str) -> String {
    d.map(fmt_medium).unwrap_or_else(|| default.to_string())
}

/// "DD Mon" — 2-digit day and abbreviated month, no year. Mirrors
/// `DateUtils.fmtDayMonth`.
pub fn fmt_day_month(d: NaiveDate) -> String {
    format!("{:02} {}", d.day(), month_name(d))
}

/// "DD Mon YYYY" — 2-digit day, abbreviated month, 4-digit year.
/// Mirrors `DateUtils.fmtMediumY4(dt: Date)`.
pub fn fmt_medium_y4(d: NaiveDate) -> String {
    format!("{:02} {} {:04}", d.day(), month_name(d), d.year())
}

/// `PartialDate` overload of `fmt_medium_y4` (delegates to `PartialDate::fmt_y4`).
pub fn fmt_medium_y4_partial(pd: &PartialDate) -> String {
    pd.fmt_y4()
}

/// "Mon YYYY" (e.g. "Apr 1959"), or just the month abbreviation when
/// `hide_year` is set. Mirrors `DateUtils.fmtMonth(dt, hideYear)`.
pub fn fmt_month(d: NaiveDate, hide_year: bool) -> String {
    let m = month_name(d);
    if hide_year {
        m
    } else {
        format!("{m} {:04}", d.year())
    }
}

/// "DD Month YYYY" — 2-digit day, full month name, 4-digit year.
/// Mirrors `DateUtils.fmtFull`.
pub fn fmt_full(d: NaiveDate) -> String {
    format!("{:02} {} {:04}", d.day(), full_month_name(d), d.year())
}

/// Full weekday name ("Monday", "Tuesday", ...). Mirrors `DateUtils.dayName`.
pub fn day_name(d: NaiveDate) -> &'static str {
    match d.weekday() {
        chrono::Weekday::Mon => "Monday",
        chrono::Weekday::Tue => "Tuesday",
        chrono::Weekday::Wed => "Wednesday",
        chrono::Weekday::Thu => "Thursday",
        chrono::Weekday::Fri => "Friday",
        chrono::Weekday::Sat => "Saturday",
        chrono::Weekday::Sun => "Sunday",
    }
}

/// Number of days between `a` and `b` (`a - b`). Mirrors `DateUtils.diffDays`.
pub fn diff_days(a: NaiveDate, b: NaiveDate) -> i64 {
    (a - b).num_days()
}

/// Number of whole months between `a` and `b` (`a - b`), optionally adjusted
/// down by one when `b`'s day-of-month exceeds `a`'s. Mirrors
/// `DateUtils.diffMonths(dt1, dt2, compareDays)`.
pub fn diff_months(a: NaiveDate, b: NaiveDate, compare_days: bool) -> i64 {
    let mut result = (a.year() - b.year()) as i64 * 12 + (a.month() as i64 - b.month() as i64);
    if compare_days && b.day() > a.day() {
        result -= 1;
    }
    result
}

/// Number of whole years between `a` and `b`. Mirrors `DateUtils.diffYears`.
pub fn diff_years(a: NaiveDate, b: NaiveDate, compare_days: bool) -> i64 {
    diff_months(a, b, compare_days) / 12
}

/// Month index from `1970-01` = 0. Mirrors `DateUtils.dateToMonthIndex`.
pub fn date_to_month_index(d: NaiveDate) -> i64 {
    month_idx_of(d.year(), d.month())
}

/// Same as `date_to_month_index` but for arbitrary `(year, month)` (not
/// necessarily a valid `NaiveDate`). Mirrors `DateUtils.monthIdxOf`.
pub fn month_idx_of(year: i32, month: u32) -> i64 {
    (year - 1970) as i64 * 12 + (month as i64 - 1)
}

/// Inverse of `date_to_month_index`. Mirrors `DateUtils.monthIndexToDate`.
pub fn month_index_to_date(idx: i64) -> NaiveDate {
    NaiveDate::from_ymd_opt(1970 + (idx / 12) as i32, (idx % 12) as u32 + 1, 1).unwrap()
}

/// "Monday-of-the-week" helper as implemented in Spider6: because the source
/// indexes by `DayOfWeek.ordinal` (SUNDAY = 0), this returns the *Sunday*
/// on-or-before `d` — i.e. the start of a Sunday-based week. Mirrors
/// `DateUtils.mondayBefore`.
pub fn monday_before(d: NaiveDate) -> NaiveDate {
    let ordinal = d.weekday().num_days_from_monday() as i64 + 1; // MONDAY=1..SUNDAY=7
    d - Days::new(ordinal as u64)
}

/// Sunday of the week containing `d`, Sunday = first day. Mirrors
/// `DateUtils.sundayBefore`: returns `d` if `d` is Sunday, otherwise the most
/// recent Sunday strictly before `d` (per the source's `ordinal + 1` formula).
pub fn sunday_before(d: NaiveDate) -> NaiveDate {
    if d.weekday() == chrono::Weekday::Sun {
        return d;
    }
    let ordinal = d.weekday().num_days_from_monday() as i64 + 1; // MONDAY=1..SUNDAY=7
    d - Days::new((ordinal + 1) as u64)
}

/// Next Monday. Mirrors `DateUtils.mondayAfter`: returns `d` if `d` is Monday,
/// otherwise the next Sunday-anchored step per the source's `7 - ordinal`.
pub fn monday_after(d: NaiveDate) -> NaiveDate {
    if d.weekday() == chrono::Weekday::Mon {
        return d;
    }
    let ordinal = d.weekday().num_days_from_monday() as i64 + 1; // MONDAY=1..SUNDAY=7
    d + Days::new((7 - ordinal) as u64)
}

/// The `DateRange` covering the week containing `d`, starting on
/// `start_on_sunday`. Mirrors `DateUtils.weekOf`.
pub fn week_of(d: NaiveDate, start_on_sunday: bool) -> DateRange {
    let start = if start_on_sunday {
        sunday_before(d)
    } else {
        monday_before(d)
    };
    let end = start + Days::new(6);
    DateRange::new(start, end)
}

/// The `DateRange` covering the month containing `d`. Mirrors
/// `DateUtils.monthOf`.
pub fn month_of(d: NaiveDate) -> DateRange {
    let start = NaiveDate::from_ymd_opt(d.year(), d.month(), 1).unwrap();
    let end = start + Months::new(1) - Days::new(1);
    DateRange::new(start, end)
}

/// Attach a time of day to a date. Mirrors `DateUtils.addTime`
/// (`second` defaults to 0 in the source; it is a plain `u32` here).
pub fn add_time(d: NaiveDate, hour: u32, minute: u32, second: u32) -> NaiveDateTime {
    d.and_hms_opt(hour, minute, second)
        .expect("add_time: hour/minute/second out of range")
}

/// Best-effort guest date: clamp `day` down to the last day of `month`/`year`
/// when the literal date is invalid. Mirrors `DateUtils.guestDate` (tail
/// recursion in the source becomes bounded recursion here, since the day
/// decrements from at most 31).
pub fn guest_date(year: i32, month: u32, day: u32) -> Option<NaiveDate> {
    if !(0..=4000).contains(&year) || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    if let Some(d) = NaiveDate::from_ymd_opt(year, month, day) {
        return Some(d);
    }
    if day > 28 {
        return guest_date(year, month, day - 1);
    }
    None
}

/// Inclusive list of every day from `start` to `end`. Mirrors
/// `DateUtils.dayList` (and `DateRange.allDays`).
pub fn day_list(start: NaiveDate, end: NaiveDate) -> Vec<NaiveDate> {
    let mut res = Vec::new();
    let mut dt = start;
    while dt <= end {
        res.push(dt);
        dt = dt + Days::new(1);
    }
    res
}

/// Inclusive list of month-starts stepping by one calendar month from
/// `start`, up to and including `end` (day-of-month preserved). Mirrors
/// `DateUtils.monthList` (and `DateRange.allMonths`).
pub fn month_list(start: NaiveDate, end: NaiveDate) -> Vec<NaiveDate> {
    let mut res = Vec::new();
    let mut dt = start;
    while dt <= end {
        res.push(dt);
        dt = dt + Months::new(1);
    }
    res
}

/// `today_month_idx` = month index of the current date. Mirrors
/// `DateUtils.todayMonthIdx`.
pub fn today_month_idx() -> i64 {
    date_to_month_index(today())
}

/// "y years / m months" from a total month count. Mirrors
/// `DateUtils.fmtYearMonth`.
pub fn fmt_year_month(months: i64) -> String {
    let y = months / 12;
    let m = months % 12;
    let mut parts: Vec<String> = Vec::new();
    if y > 0 {
        parts.push(format!("{y} years"));
    }
    if m > 0 {
        parts.push(format!("{m} months"));
    }
    parts.join(" / ")
}

/// Compact "YYMM" used to build bill numbers. Mirrors
/// `DateUtils.fmtYearMonthCompact`.
pub fn fmt_year_month_compact(d: NaiveDate) -> String {
    format!("{:02}{:02}", d.year() % 100, d.month())
}

/// Two-digit years are interpreted in the 2000s. Mirrors the source's
/// `if year < 100 then 2000 + year else year` adjustment.
fn adjust_year(y: u32) -> u32 {
    if y < 100 {
        2000 + y
    } else {
        y
    }
}

/// The five anchored `try_parse` formats, compiled **once per process**
/// (ticket 32): `DateField::populate` calls `try_parse` per date column per
/// row, so the marina6 `Operation` load (~129k rows × 3 date fields)
/// recompiled all five `Regex`es on every call and sat at ~100% CPU with no
/// MySQL activity. `LazyLock` keeps the same patterns and the same
/// 5-format parse logic — only the compilation moves off the hot path.
static SQL_DATE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(\d{4})-(\d{2})-(\d{2})$").unwrap());
static SLASH_DATE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(\d{1,2})/(\d{1,2})/(\d{2,4})$").unwrap());
static SLASH_MONTH_DATE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(\d{1,2})\s*/\s*([a-z]{3}).*/\s*(\d{2,4})$").unwrap());
static MONTH_DATE_2DIGIT_YEAR: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(\d{1,2})\s*(\w{1,12})\s*(\d{2})$").unwrap());
static MONTH_DATE_4DIGIT_YEAR: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(\d{1,2})\s*(\w{1,12})\s*(\d{4})$").unwrap());

/// Parse a date string. Mirrors `DateUtils.tryParse` (returns `Err` on an
/// unrecognised or invalid format). Input is lowercased; each regex is anchored
/// to the whole string, matching the Scala `Regex` `case` semantics. The SQL
/// form collapses an out-of-range `0000-00-00` to [`ZERO`] rather than erroring.
pub fn try_parse(input: &str) -> Result<NaiveDate, SpiderException> {
    let s = input.to_lowercase();
    let err = || SpiderException::new(format!("Invalid date format: {input}"));

    // YYYY-MM-DD (SQL).
    if let Some(c) = SQL_DATE.captures(&s) {
        let year: i32 = c[1].parse().unwrap();
        let month: u32 = c[2].parse().unwrap();
        let day: u32 = c[3].parse().unwrap();
        if (1..=31).contains(&day) && (1..=31).contains(&month) {
            return NaiveDate::from_ymd_opt(year, month, day).ok_or_else(err);
        }
        return Ok(ZERO);
    }
    // DD/MM/YY or DD/MM/YYYY.
    if let Some(c) = SLASH_DATE.captures(&s) {
        let adj = adjust_year(c[3].parse().unwrap());
        return NaiveDate::from_ymd_opt(adj as i32, c[2].parse().unwrap(), c[1].parse().unwrap())
            .ok_or_else(err);
    }
    // DD / Mmm / YY  (slash-separated with a 3-letter month name).
    if let Some(c) = SLASH_MONTH_DATE.captures(&s) {
        let adj = adjust_year(c[3].parse().unwrap());
        let month = month_no_from_abbr(&c[2])
            .ok_or_else(|| SpiderException::new(format!("Invalid month name: {}", &c[2])))?;
        return NaiveDate::from_ymd_opt(adj as i32, month, c[1].parse().unwrap()).ok_or_else(err);
    }
    // DD Mmm YY  (2-digit year).
    if let Some(c) = MONTH_DATE_2DIGIT_YEAR.captures(&s) {
        let adj = adjust_year(c[3].parse().unwrap());
        let month = month_no_from_abbr(&c[2])
            .ok_or_else(|| SpiderException::new(format!("Invalid month name: {}", &c[2])))?;
        return NaiveDate::from_ymd_opt(adj as i32, month, c[1].parse().unwrap()).ok_or_else(err);
    }
    // DD Mmm YYYY  (4-digit year).
    if let Some(c) = MONTH_DATE_4DIGIT_YEAR.captures(&s) {
        let year: i32 = c[3].parse().unwrap();
        let month = month_no_from_abbr(&c[2])
            .ok_or_else(|| SpiderException::new(format!("Invalid month name: {}", &c[2])))?;
        return NaiveDate::from_ymd_opt(year, month, c[1].parse().unwrap()).ok_or_else(err);
    }
    Err(err())
}

/// Mirrors `DateUtils.parse`: `try_parse`, else `default`.
pub fn parse(input: &str, default: NaiveDate) -> NaiveDate {
    try_parse(input).unwrap_or(default)
}

// Small value types mirroring the inner case classes of `framework.DateUtils`.

/// A day-of-month, 1..=31. Mirrors `DateUtils.Day`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Day {
    pub day_no: u8,
}

impl Day {
    pub fn new(day_no: u8) -> Self {
        assert!((1..=31).contains(&day_no), "Invalid day number: {day_no}");
        Self { day_no }
    }
}

/// A month-of-year, 1..=12. Mirrors `DateUtils.Month`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Month {
    pub month_no: u8,
}

impl Month {
    pub fn new(month_no: u8) -> Self {
        assert!(
            (1..=12).contains(&month_no),
            "Invalid month number: {month_no}"
        );
        Self { month_no }
    }
    /// Three-letter capitalized name ("Jan".."Dec"). Mirrors `Month.name`.
    pub fn name(&self) -> String {
        capitalize(month_abbr_lower(self.month_no as u32))
    }
}

/// A year, 1900..=2100. Mirrors `DateUtils.Year`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Year {
    pub year_no: i32,
}

impl Year {
    pub fn new(year_no: i32) -> Self {
        assert!(
            (1900..=2100).contains(&year_no),
            "Improbable year number: {year_no}, should be between 1900 and 2100"
        );
        Self { year_no }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Timelike;

    fn date(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    #[test]
    fn fmt_short_matches_scala() {
        assert_eq!(fmt_short(date(1959, 4, 10)), "10/04/1959");
    }

    #[test]
    fn fmt_medium_matches_scala() {
        assert_eq!(fmt_medium(date(1959, 4, 10)), "10 Apr 59");
        assert_eq!(fmt_medium(date(2018, 4, 10)), "10 Apr 18");
    }

    #[test]
    fn fmt_medium_y4_matches_scala() {
        assert_eq!(fmt_medium_y4(date(2018, 4, 10)), "10 Apr 2018");
    }

    #[test]
    fn fmt_day_month_matches_scala() {
        assert_eq!(fmt_day_month(date(1959, 4, 10)), "10 Apr");
    }

    #[test]
    fn fmt_full_matches_scala() {
        assert_eq!(fmt_full(date(1959, 4, 10)), "10 April 1959");
    }

    #[test]
    fn fmt_month_matches_scala() {
        assert_eq!(fmt_month(date(1959, 4, 10), false), "Apr 1959");
        assert_eq!(fmt_month(date(1959, 4, 10), true), "Apr");
    }

    #[test]
    fn month_name_and_full() {
        assert_eq!(month_name(date(1959, 4, 10)), "Apr");
        assert_eq!(full_month_name(date(1959, 4, 10)), "April");
        assert_eq!(month_name(date(2000, 12, 1)), "Dec");
    }

    #[test]
    fn day_name_matches_scala() {
        // 1959-04-10 was a Friday.
        assert_eq!(day_name(date(1959, 4, 10)), "Friday");
        assert_eq!(day_name(date(2024, 2, 29)), "Thursday");
        assert_eq!(day_name(date(2023, 12, 31)), "Sunday");
    }

    #[test]
    fn parse_sql_date() {
        let dt = parse("1959-04-10", ZERO);
        assert_eq!((dt.year(), dt.month(), dt.day()), (1959, 4, 10));
    }

    #[test]
    fn parse_sql_zero_date_collapses_to_zero() {
        // 0000-00-00 production quirk: out-of-range day/month -> ZERO, not the
        // supplied default.
        assert_eq!(parse("0000-00-00", date(1971, 1, 1)), ZERO);
    }

    #[test]
    fn parse_short_date_and_compare() {
        assert_eq!(parse("10/04/1959", ZERO), date(1959, 4, 10));
        assert_eq!(parse("10/4/1959", ZERO), date(1959, 4, 10));
        assert_eq!(fmt_short(parse("10/04/1959", ZERO)), "10/04/1959");
    }

    #[test]
    fn parse_med_date_4_digit_year() {
        assert_eq!(parse("10 apr 1959", ZERO), date(1959, 4, 10));
        assert_eq!(parse("10 Apr 1959", ZERO), date(1959, 4, 10));
        assert_eq!(fmt_medium(parse("10 apr 1959", ZERO)), "10 Apr 59");
        assert_eq!(fmt_full(parse("10 apr 1959", ZERO)), "10 April 1959");
    }

    #[test]
    fn parse_med_date_2_digit_year_adjusts() {
        assert_eq!(parse("10 apr 18", ZERO), date(2018, 4, 10));
        assert_eq!(parse("10 apr 99", ZERO), date(2099, 4, 10));
    }

    #[test]
    fn parse_med_date_slash() {
        assert_eq!(parse("10/apr/1959", ZERO), date(1959, 4, 10));
    }

    #[test]
    fn parse_invalid_returns_default() {
        assert_eq!(parse("garbage", date(1999, 9, 9)), date(1999, 9, 9));
        assert!(try_parse("garbage").is_err());
        // Feb 30: passes the range gate (day<=31) but is not a real date.
        assert_eq!(parse("2023-02-30", date(1999, 9, 9)), date(1999, 9, 9));
        assert!(try_parse("2023-02-30").is_err());
    }

    #[test]
    fn month_name_lookup() {
        assert_eq!(month_no_from_abbr("apr"), Some(4));
        assert_eq!(month_no_from_abbr("April"), Some(4));
        assert_eq!(month_no_from_abbr("apr1l"), Some(4)); // take(3) key
        assert_eq!(month_no_from_abbr("ma"), None); // not an exact 3-letter key
        assert_eq!(month_no_from_full("april"), Some(4));
        assert_eq!(month_no_from_full("September"), Some(9));
        assert_eq!(month_no_from_full("foo"), None);
    }

    #[test]
    fn diff_days_matches_scala() {
        let a = date(2018, 4, 12);
        let b = date(2018, 4, 10);
        assert_eq!(diff_days(a, b), 2);
        assert_eq!(diff_days(b, a), -2);
        assert_eq!(diff_days(a, a), 0);
    }

    #[test]
    fn diff_months_matches_scala() {
        let a = date(2018, 4, 10);
        let b = date(2018, 2, 15);
        // a.month - b.month = 4-2 = 2; day 10 < 15 => -1 => 1
        assert_eq!(diff_months(a, b, true), 1);
        assert_eq!(diff_months(a, b, false), 2);
    }

    #[test]
    fn diff_years_matches_scala() {
        let c = date(2020, 1, 1);
        let d = date(2018, 1, 1);
        assert_eq!(diff_years(c, d, true), 2);
        let a = date(2018, 4, 10);
        let b = date(2018, 2, 15);
        assert_eq!(diff_years(a, b, true), 0);
    }

    #[test]
    fn month_index_round_trip() {
        let d = date(2020, 6, 15);
        let idx = date_to_month_index(d);
        assert_eq!(month_index_to_date(idx), date(2020, 6, 1));
        assert_eq!(month_idx_of(2020, 6), idx);
        assert_eq!(month_idx_of(1970, 1), 0);
    }

    #[test]
    fn add_time_combines_date_and_time() {
        let dt = add_time(date(2018, 4, 10), 11, 30, 25);
        assert_eq!((dt.hour(), dt.minute(), dt.second()), (11, 30, 25));
        assert_eq!(dt.date(), date(2018, 4, 10));
        let no_sec = add_time(date(2018, 4, 10), 9, 5, 0);
        assert_eq!((no_sec.hour(), no_sec.minute(), no_sec.second()), (9, 5, 0));
    }

    #[test]
    fn guest_date_clamps_to_month_end() {
        // Valid date passes through.
        assert_eq!(guest_date(2023, 5, 15), Some(date(2023, 5, 15)));
        // 2023-02-31 is invalid; clamps to 2023-02-28 (non-leap year).
        assert_eq!(guest_date(2023, 2, 31), Some(date(2023, 2, 28)));
        // 2024-02-31 is invalid; clamps to 2024-02-29 (leap year).
        assert_eq!(guest_date(2024, 2, 31), Some(date(2024, 2, 29)));
        // Day <= 28 can't decrement: 2023-04-30 -> 2023-04-30 is valid, so passthrough.
        assert_eq!(guest_date(2023, 4, 30), Some(date(2023, 4, 30)));
        // Out-of-range inputs return None. Guard is year<0 || year>4000 || month<1..12 || day<1..31.
        assert_eq!(guest_date(-1, 5, 15), None); // year < 0
        assert_eq!(guest_date(4001, 5, 15), None); // year > 4000
        assert_eq!(guest_date(1969, 5, 15), Some(date(1969, 5, 15))); // in range
        assert_eq!(guest_date(2023, 0, 15), None);
        assert_eq!(guest_date(2023, 13, 15), None);
        assert_eq!(guest_date(2023, 5, 0), None);
    }

    #[test]
    fn day_list_inclusive() {
        assert_eq!(
            day_list(date(2023, 5, 1), date(2023, 5, 3)),
            vec![date(2023, 5, 1), date(2023, 5, 2), date(2023, 5, 3)]
        );
        // Empty when start is after end.
        assert!(day_list(date(2023, 5, 3), date(2023, 5, 1)).is_empty());
    }

    #[test]
    fn month_list_preserves_day() {
        // Steps by calendar month from the start, preserving day-of-month.
        assert_eq!(
            month_list(date(2023, 1, 15), date(2023, 3, 15)),
            vec![date(2023, 1, 15), date(2023, 2, 15), date(2023, 3, 15)]
        );
        // Month-end clamping: Jan 31 -> Feb 28 -> Mar 28 (Feb has no 31).
        assert_eq!(
            month_list(date(2023, 1, 31), date(2023, 3, 31)),
            vec![date(2023, 1, 31), date(2023, 2, 28), date(2023, 3, 28)]
        );
    }

    #[test]
    fn today_month_idx_matches_today() {
        assert_eq!(today_month_idx(), date_to_month_index(today()));
    }

    #[test]
    fn fmt_year_month_variants() {
        assert_eq!(fmt_year_month(0), "");
        assert_eq!(fmt_year_month(12), "1 years");
        assert_eq!(fmt_year_month(13), "1 years / 1 months");
        assert_eq!(fmt_year_month(5), "5 months");
        assert_eq!(fmt_year_month(24), "2 years");
    }

    #[test]
    fn fmt_year_month_compact_works() {
        // "YYMM" for bill numbers.
        assert_eq!(fmt_year_month_compact(date(2018, 4, 10)), "1804");
        assert_eq!(fmt_year_month_compact(date(2023, 1, 1)), "2301");
    }

    #[test]
    fn monday_sunday_before_after() {
        // 2024-01-01 is a Monday; 2023-12-31 is a Sunday.
        let monday = date(2024, 1, 1);
        assert_eq!(monday_after(monday), monday);
        assert_eq!(sunday_before(date(2023, 12, 31)), date(2023, 12, 31));
        let tuesday = date(2024, 1, 2);
        // Source indexes by DayOfWeek.ordinal (SUNDAY=0): the "before/after"
        // helpers land on the Sunday/Saturday boundary, not a literal Mon/Sun.
        assert_eq!(monday_after(tuesday), date(2024, 1, 7)); // +5 = Sunday
        assert_eq!(sunday_before(tuesday), date(2023, 12, 30)); // -3 = Saturday
        assert_eq!(monday_before(monday), date(2023, 12, 31)); // -1 = Sunday
    }

    #[test]
    fn week_of_and_month_of_return_ranges() {
        let tuesday = date(2024, 1, 2);
        let week = week_of(tuesday, false);
        // week_of(_, false) anchors on monday_before, which (ordinal quirk) is the
        // Sunday on-or-before: 2024-01-02 -> 2023-12-31.
        assert_eq!(week.first, monday_before(tuesday));
        assert_eq!(week.days_count(), 7);

        let jan15 = date(2024, 1, 15);
        let m = month_of(jan15);
        assert_eq!(m.first, date(2024, 1, 1));
        assert_eq!(m.last, date(2024, 1, 31));
    }

    /// Ticket 32 behaviour pin: `try_parse` must stay byte-identical across
    /// all five anchored formats once the `Regex`es are hoisted to
    /// `LazyLock` statics — the memoization moves only the compilation off
    /// the hot path, never the parse. Covers each format's valid arm, the
    /// SQL `0000-00-00` → `ZERO` collapse, the out-of-range day/month →
    /// `ZERO` arm, the two-digit-year `adjust_year` (+2000) arms on both the
    /// slash and the month-name formats, and the error arms.
    #[test]
    fn try_parse_pins_all_five_formats_byte_identical() {
        // Format 1 — `YYYY-MM-DD` (SQL).
        assert_eq!(try_parse("1959-04-10"), Ok(date(1959, 4, 10)));
        assert_eq!(try_parse("2023-12-31"), Ok(date(2023, 12, 31)));
        // The `0000-00-00` production quirk: out-of-range day/month collapse
        // to ZERO rather than erroring.
        assert_eq!(try_parse("0000-00-00"), Ok(ZERO));
        // Any out-of-range day (0 or 32) or month collapses to ZERO.
        assert_eq!(try_parse("1999-00-15"), Ok(ZERO));
        assert_eq!(try_parse("1999-05-00"), Ok(ZERO));
        assert_eq!(try_parse("1999-05-32"), Ok(ZERO));
        // In-range but not a real calendar date → error.
        assert!(matches!(
            try_parse("2023-02-30"),
            Err(e) if e.msg == "Invalid date format: 2023-02-30"
        ));

        // Format 2 — `DD/MM/YY` or `DD/MM/YYYY` (digits only).
        assert_eq!(try_parse("10/04/1959"), Ok(date(1959, 4, 10)));
        assert_eq!(try_parse("10/4/1959"), Ok(date(1959, 4, 10)));
        // Two-digit years adjust (+2000).
        assert_eq!(try_parse("10/04/99"), Ok(date(2099, 4, 10)));
        assert_eq!(try_parse("31/12/25"), Ok(date(2025, 12, 31)));
        // Not a real calendar date → error.
        assert!(matches!(
            try_parse("31/02/2023"),
            Err(e) if e.msg == "Invalid date format: 31/02/2023"
        ));

        // Format 3 — `DD / Mmm / YY` (slash-separated, 3-letter month).
        assert_eq!(try_parse("10/apr/1959"), Ok(date(1959, 4, 10)));
        assert_eq!(try_parse("10 / may / 25"), Ok(date(2025, 5, 10)));
        assert_eq!(try_parse("31/dec/99"), Ok(date(2099, 12, 31)));
        // Unknown month name → its own error (before the format error).
        assert!(matches!(
            try_parse("10/xxx/2023"),
            Err(e) if e.msg == "Invalid month name: xxx"
        ));

        // Format 4 — `DD Mmm YY` (space-separated, 2-digit year).
        assert_eq!(try_parse("10 apr 18"), Ok(date(2018, 4, 10)));
        assert_eq!(try_parse("10 apr 99"), Ok(date(2099, 4, 10)));
        // Input is lowercased before matching (the Scala `case` semantics).
        assert_eq!(try_parse("10 APR 18"), Ok(date(2018, 4, 10)));
        assert!(matches!(
            try_parse("10 xxx 18"),
            Err(e) if e.msg == "Invalid month name: xxx"
        ));

        // Format 5 — `DD Mmm YYYY` (4-digit year, no adjust).
        assert_eq!(try_parse("10 apr 1959"), Ok(date(1959, 4, 10)));
        assert_eq!(try_parse("29 feb 2024"), Ok(date(2024, 2, 29)));
        assert!(matches!(
            try_parse("29 feb 2023"),
            Err(e) if e.msg == "Invalid date format: 29 feb 2023"
        ));

        // Nothing recognised → the format error carries the original input.
        assert!(matches!(
            try_parse("garbage"),
            Err(e) if e.msg == "Invalid date format: garbage"
        ));
    }

    #[test]
    fn day_month_year_constructors_validate() {
        assert_eq!(Day::new(31).day_no, 31);
        assert_eq!(Month::new(12).month_no, 12);
        assert_eq!(Month::new(4).name(), "Apr");
        assert_eq!(Year::new(2024).year_no, 2024);
    }

    #[test]
    #[should_panic]
    fn day_invalid_panics() {
        let _ = Day::new(0);
    }

    #[test]
    #[should_panic]
    fn month_invalid_panics() {
        let _ = Month::new(13);
    }

    #[test]
    #[should_panic]
    fn year_improbable_panics() {
        let _ = Year::new(1899);
    }
}
