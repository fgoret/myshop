//! Date-time utilities, ported from spider6 `framework.DateTimeUtils`.
//!
//! Operates over `chrono::NaiveDateTime`. Parsing mirrors the Scala source:
//! input is lowercased, then a sequence of *anchored, whole-string* regexes are
//! tried in the source's order. Only the two SQL forms clamp month/day to a
//! minimum of 1 (`DateTime.of(...max(1)...)` in Scala); the other forms use the
//! captured digits as-is. The trailing `.*` in each time pattern absorbs a
//! fractional-seconds tail, matching the Scala regexes.

use chrono::{Datelike, Local, NaiveDate, NaiveDateTime, Timelike};
use regex::Regex;

use crate::framework::date_utils::month_no_from_abbr;
use crate::misc::SpiderException;

/// `1970-01-01 00:00:00` sentinel. Mirrors `DateTimeUtils.zero`.
pub const ZERO: NaiveDateTime = NaiveDate::from_ymd_opt(1970, 1, 1)
    .unwrap()
    .and_hms_opt(0, 0, 0)
    .unwrap();

/// Current local date-time. Mirrors `DateTimeUtils.now`.
pub fn now() -> NaiveDateTime {
    Local::now().naive_local()
}

/// Two-digit years map to the 2000s. Mirrors the source's `adjustedYear`.
fn adjust_year(y: u32) -> i32 {
    if y < 100 {
        2000 + y as i32
    } else {
        y as i32
    }
}

fn build(
    year: i32,
    month: u32,
    day: u32,
    hour: u32,
    minute: u32,
    input: &str,
) -> Result<NaiveDateTime, SpiderException> {
    NaiveDate::from_ymd_opt(year, month, day)
        .and_then(|d| d.and_hms_opt(hour, minute, 0))
        .ok_or_else(|| SpiderException::new(format!("Invalid datetime format: {input}")))
}

fn invalid_month(name: &str) -> SpiderException {
    SpiderException::new(format!("Invalid month name: {name}"))
}

/// Parse a date-time string into a `NaiveDateTime`. Mirrors
/// `DateTimeUtils.tryParse`.
pub fn try_parse(input: &str) -> Result<NaiveDateTime, SpiderException> {
    let s = input.to_lowercase();

    // 2006-01-02 15:04:05[.frac]  — month/day clamped to >=1, seconds captured.
    if let Some(c) = Regex::new(r"^(\d{4})-(\d{2})-(\d{2}).(\d{2}):(\d{2}):(\d{2}).*$")
        .unwrap()
        .captures(&s)
    {
        let month = c[2].parse::<u32>().unwrap().max(1);
        let day = c[3].parse::<u32>().unwrap().max(1);
        return NaiveDate::from_ymd_opt(c[1].parse().unwrap(), month, day)
            .and_then(|d| {
                d.and_hms_opt(
                    c[4].parse().unwrap(),
                    c[5].parse().unwrap(),
                    c[6].parse().unwrap(),
                )
            })
            .ok_or_else(|| SpiderException::new(format!("Invalid datetime format: {input}")));
    }
    // 2006-01-02 15:04 — month/day clamped to >=1, seconds default 0.
    if let Some(c) = Regex::new(r"^(\d{4})-(\d{2})-(\d{2}).(\d{2}):(\d{2}).*$")
        .unwrap()
        .captures(&s)
    {
        let month = c[2].parse::<u32>().unwrap().max(1);
        let day = c[3].parse::<u32>().unwrap().max(1);
        return build(
            c[1].parse().unwrap(),
            month,
            day,
            c[4].parse().unwrap(),
            c[5].parse().unwrap(),
            input,
        );
    }
    // 10/04/2018 15:04 — two-digit year adjusted to the 2000s.
    if let Some(c) = Regex::new(r"^(\d{1,2})/(\d{1,2})/(\d{2,4})\s*(\d{2}):(\d{2}).*$")
        .unwrap()
        .captures(&s)
    {
        return build(
            adjust_year(c[3].parse().unwrap()),
            c[2].parse().unwrap(),
            c[1].parse().unwrap(),
            c[4].parse().unwrap(),
            c[5].parse().unwrap(),
            input,
        );
    }
    // 10 Apr 18 15:04 — abbreviated month, two-digit year adjusted to 2000s.
    if let Some(c) = Regex::new(r"^(\d{1,2})\s*(\w{1,12})\s*(\d{2})\s*(\d{2}):(\d{2}).*$")
        .unwrap()
        .captures(&s)
    {
        let month = month_no_from_abbr(&c[2]).ok_or_else(|| invalid_month(&c[2]))?;
        return build(
            adjust_year(c[3].parse().unwrap()),
            month,
            c[1].parse().unwrap(),
            c[4].parse().unwrap(),
            c[5].parse().unwrap(),
            input,
        );
    }
    // 10 Apr 2018 15:04 — abbreviated month, four-digit year.
    if let Some(c) = Regex::new(r"^(\d{1,2})\s*(\w{1,12})\s*(\d{4})\s*(\d{2}):(\d{2}).*$")
        .unwrap()
        .captures(&s)
    {
        let month = month_no_from_abbr(&c[2]).ok_or_else(|| invalid_month(&c[2]))?;
        return build(
            c[3].parse().unwrap(),
            month,
            c[1].parse().unwrap(),
            c[4].parse().unwrap(),
            c[5].parse().unwrap(),
            input,
        );
    }
    Err(SpiderException::new(format!(
        "Invalid datetime format: {input}"
    )))
}

/// Mirrors `DateTimeUtils.parse`: `try_parse`, else `default`.
pub fn parse(input: &str, default: NaiveDateTime) -> NaiveDateTime {
    try_parse(input).unwrap_or(default)
}

/// "DD HH:MM". Mirrors `DateTimeUtils.fmtShort`.
pub fn fmt_short(dt: NaiveDateTime) -> String {
    format!("{:02} {:02}:{:02}", dt.day(), dt.hour(), dt.minute())
}

/// "DD Mon YY HH:MM". Mirrors `DateTimeUtils.fmtMedium(dt: DateTime)`.
pub fn fmt_medium(dt: NaiveDateTime) -> String {
    format!(
        "{} {:02}:{:02}",
        crate::framework::date_utils::fmt_medium(dt.date()),
        dt.hour(),
        dt.minute()
    )
}

/// Mirrors `DateTimeUtils.fmtMedium(Option[DateTime], default)`.
pub fn fmt_medium_opt(dt: Option<NaiveDateTime>, default: &str) -> String {
    dt.map(fmt_medium).unwrap_or_else(|| default.to_string())
}

/// "HH:MM". Mirrors `DateTimeUtils.fmtHourMinute`.
pub fn fmt_hour_minute(dt: NaiveDateTime) -> String {
    format!("{:02}:{:02}", dt.hour(), dt.minute())
}

/// Mirrors `DateTimeUtils.fmtHourMinute(Option[DateTime], default)`.
pub fn fmt_hour_minute_opt(dt: Option<NaiveDateTime>, default: &str) -> String {
    dt.map(fmt_hour_minute)
        .unwrap_or_else(|| default.to_string())
}

/// "DD Mon YYYY HH:MM". Mirrors `DateTimeUtils.fmtMediumY4(dt: DateTime)`.
pub fn fmt_medium_y4(dt: NaiveDateTime) -> String {
    format!(
        "{} {:02}:{:02}",
        crate::framework::date_utils::fmt_medium_y4(dt.date()),
        dt.hour(),
        dt.minute()
    )
}

/// Mirrors `DateTimeUtils.fmtMediumY4(Option[DateTime], default)`.
pub fn fmt_medium_y4_opt(dt: Option<NaiveDateTime>, default: &str) -> String {
    dt.map(fmt_medium_y4).unwrap_or_else(|| default.to_string())
}

/// Drop the time component. Mirrors `DateTimeUtils.removeTime`.
pub fn remove_time(dt: NaiveDateTime) -> NaiveDate {
    dt.date()
}

/// Chronological comparator (seconds resolution). Mirrors
/// `DateTimeUtils.DateTimeOrdering`. `NaiveDateTime`'s native `Ord` already
/// compares chronologically, so this is a thin named wrapper.
pub fn compare(a: &NaiveDateTime, b: &NaiveDateTime) -> std::cmp::Ordering {
    a.cmp(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dt(y: i32, mo: u32, d: u32, h: u32, mi: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(y, mo, d)
            .unwrap()
            .and_hms_opt(h, mi, 0)
            .unwrap()
    }

    #[test]
    fn parse_sql_datetime_with_seconds() {
        assert_eq!(
            try_parse("2018-04-10 11:30:25").unwrap(),
            NaiveDate::from_ymd_opt(2018, 4, 10)
                .unwrap()
                .and_hms_opt(11, 30, 25)
                .unwrap()
        );
        // ISO "T" separator and a fractional-seconds tail both parse; the first
        // SQL branch captures the seconds (25), the ".*" swallows ".123".
        assert_eq!(
            try_parse("2018-04-10T11:30:25.123").unwrap(),
            NaiveDate::from_ymd_opt(2018, 4, 10)
                .unwrap()
                .and_hms_opt(11, 30, 25)
                .unwrap()
        );
    }

    #[test]
    fn parse_sql_datetime_clamps_zero_month_day() {
        // Source clamps month/day to >=1 in the SQL branch, so 2018-00-00 -> 2018-01-01.
        assert_eq!(
            try_parse("2018-00-00 08:00:00").unwrap(),
            dt(2018, 1, 1, 8, 0)
        );
    }

    #[test]
    fn parse_two_digit_year_adjusts_to_2000s() {
        assert_eq!(
            try_parse("10 Apr 18 11:30").unwrap(),
            dt(2018, 4, 10, 11, 30)
        );
    }

    #[test]
    fn parse_four_digit_year() {
        assert_eq!(
            try_parse("10 Apr 2018 11:30").unwrap(),
            dt(2018, 4, 10, 11, 30)
        );
    }

    #[test]
    fn parse_slash_form() {
        assert_eq!(
            try_parse("10/04/2018 15:04").unwrap(),
            dt(2018, 4, 10, 15, 4)
        );
        assert_eq!(try_parse("10/4/18 09:05").unwrap(), dt(2018, 4, 10, 9, 5));
    }

    #[test]
    fn invalid_format_errors() {
        assert!(try_parse("not-a-time").is_err());
        assert!(try_parse("13 Apr 18").is_err()); // no time component
        assert!(try_parse("32 Apr 18 25:70").is_err());
    }

    #[test]
    fn parse_uses_default_on_failure() {
        assert_eq!(parse("garbage", ZERO), ZERO);
    }

    #[test]
    fn fmt_short_dd_hhmm() {
        assert_eq!(fmt_short(dt(2018, 4, 10, 9, 5)), "10 09:05");
    }

    #[test]
    fn fmt_medium_and_medium_y4() {
        assert_eq!(fmt_medium(dt(2018, 4, 10, 11, 30)), "10 Apr 18 11:30");
        assert_eq!(fmt_medium_y4(dt(2018, 4, 10, 11, 30)), "10 Apr 2018 11:30");
    }

    #[test]
    fn fmt_hour_minute_and_opt_variants() {
        assert_eq!(fmt_hour_minute(dt(2018, 4, 10, 9, 5)), "09:05");
        assert_eq!(fmt_hour_minute_opt(None, "-"), "-");
        assert_eq!(fmt_medium_opt(None, "none"), "none");
        assert_eq!(
            fmt_medium_y4_opt(Some(dt(2018, 4, 10, 11, 30)), "none"),
            "10 Apr 2018 11:30"
        );
    }

    #[test]
    fn remove_time_keeps_date() {
        assert_eq!(
            remove_time(dt(2018, 4, 10, 11, 30)),
            NaiveDate::from_ymd_opt(2018, 4, 10).unwrap()
        );
    }

    #[test]
    fn compare_orders_chronologically() {
        let a = dt(2018, 4, 10, 11, 30);
        let b = dt(2018, 4, 10, 11, 31);
        assert!(compare(&a, &b).is_lt());
        assert!(compare(&b, &a).is_gt());
        assert_eq!(compare(&a, &a), std::cmp::Ordering::Equal);
    }
}
