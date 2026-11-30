//! Partial dates, ported from spider6 `framework.PartialDate`.
//!
//! A date that may lack day or month (year-only, month-only, or full). Mirrors
//! the Scala auto-fill / validation in the case-class constructor, the `Kind`
//! granularity hierarchy, formatting, navigation, ordering, and SQL/range
//! helpers.
//!
//! NOTE on month arithmetic: the Scala source uses `java.time` (e.g.
//! `plusMonths(1)` clamps to the month's end). Rust `chrono` clamps the same
//! way, so end-of-month behaviour matches.

use std::fmt;

use chrono::{Datelike, Local, Months, NaiveDate, NaiveDateTime, TimeDelta};
use regex::Regex;

use crate::framework::date_range::DateRange;
use crate::framework::date_utils::{self, month_index_to_date};
use crate::framework::period::Period;

/// The granularity of a `PartialDate`. Mirrors the Scala `PartialDate.Kind`
/// sealed hierarchy (`Daily` / `Monthly` / `Yearly`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PartialDateKind {
    Daily { year: i32, month: u32, day: u32 },
    Monthly { year: i32, month: u32 },
    Yearly { year: i32 },
}

impl PartialDateKind {
    /// The daily `PartialDate`s of the month this kind refers to. Mirrors
    /// `PartialDate.Kind.Monthly.days`; returns `None` for non-`Monthly` kinds.
    pub fn days(&self) -> Option<Vec<PartialDate>> {
        match self {
            PartialDateKind::Monthly { year, month } => {
                let first = NaiveDate::from_ymd_opt(*year, *month, 1)?;
                // Last day of the month = first of next month minus one day.
                let n = (first + Months::new(1) - TimeDelta::days(1)).day();
                Some(
                    (1..=n)
                        .map(|d| PartialDate::new(*year, *month, d))
                        .collect(),
                )
            }
            _ => None,
        }
    }
}

/// A date that may be incomplete (missing month and/or day). Fields are the
/// auto-filled values after construction. Mirrors the Scala `case class
/// PartialDate(var year, var month = 0, var day = 0)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PartialDate {
    pub year: i32,
    pub month: u32,
    pub day: u32,
}

impl PartialDate {
    /// Construct with spider6's auto-fill + validation. Missing components are
    /// filled from today; out-of-range components panic (Scala `require` →
    /// `IllegalArgumentException`). Mirrors the `PartialDate` case-class ctor.
    pub fn new(year: i32, month: u32, day: u32) -> Self {
        let mut y = year;
        let mut m = month;
        let d = day;
        let today = date_utils::today();
        if d != 0 {
            if m == 0 {
                m = today.month();
            }
            if y == 0 {
                y = today.year();
            }
        } else if m != 0 && y == 0 {
            y = today.year();
        }
        assert!(y >= 0, "Invalid year {y}");
        assert!((0..=12).contains(&m), "Invalid month {m}");
        assert!((0..=31).contains(&d), "Invalid day {d}");
        Self {
            year: y,
            month: m,
            day: d,
        }
    }

    /// Year-only: `PartialDate(year, 0, 0)`.
    pub fn year_only(year: i32) -> Self {
        Self::new(year, 0, 0)
    }

    /// Month-only: `PartialDate(year, month, 0)`.
    pub fn year_month(year: i32, month: u32) -> Self {
        Self::new(year, month, 0)
    }

    /// The empty partial date `2023-00-00`-style `(0,0,0)`. Mirrors
    /// `PartialDate.zero`.
    pub fn zero() -> Self {
        Self::new(0, 0, 0)
    }

    /// From a full date. Mirrors `PartialDate.apply(dt: Date)`.
    pub fn from_date(d: NaiveDate) -> Self {
        Self::new(d.year(), d.month(), d.day())
    }

    /// From a full date-time. Mirrors `PartialDate.apply(dt: DateTime)`.
    pub fn from_datetime(dt: NaiveDateTime) -> Self {
        Self::new(dt.year(), dt.month(), dt.day())
    }

    /// Month-of-date: day cleared. Mirrors `PartialDate.month(dt)`.
    pub fn month_of(d: NaiveDate) -> Self {
        Self::new(d.year(), d.month(), 0)
    }

    /// Year-of-date: month and day cleared. Mirrors `PartialDate.year(dt)`.
    pub fn year_of(d: NaiveDate) -> Self {
        Self::new(d.year(), 0, 0)
    }

    /// From a 1970-based month index. Mirrors `PartialDate.fromMonthIndex`.
    pub fn from_month_index(idx: i64) -> Self {
        Self::month_of(month_index_to_date(idx))
    }

    /// "YYYY-MM-DD", "YYYY-MM", or "YYYY". Mirrors `PartialDate.parse`.
    pub fn parse(input: &str) -> Option<Self> {
        if let Some(c) = Regex::new(r"^(\d{4})-(\d{2})-(\d{2})$")
            .unwrap()
            .captures(input)
        {
            return Some(Self::new(
                c[1].parse().unwrap(),
                c[2].parse().unwrap(),
                c[3].parse().unwrap(),
            ));
        }
        if let Some(c) = Regex::new(r"^(\d{4})-(\d{2})$").unwrap().captures(input) {
            return Some(Self::new(c[1].parse().unwrap(), c[2].parse().unwrap(), 0));
        }
        if let Some(c) = Regex::new(r"^(\d{4})$").unwrap().captures(input) {
            return Some(Self::new(c[1].parse().unwrap(), 0, 0));
        }
        None
    }

    /// Today, as a full partial date. Mirrors `PartialDate.today`.
    pub fn today() -> Self {
        Self::from_date(date_utils::today())
    }

    /// This month (day cleared). Mirrors `PartialDate.thisMonth`.
    pub fn this_month() -> Self {
        Self::month_of(date_utils::today())
    }

    /// This year (month/day cleared). Mirrors `PartialDate.thisYear`.
    pub fn this_year() -> Self {
        Self::year_of(date_utils::today())
    }

    /// Convert to a full `NaiveDate`, defaulting missing parts to year 1970 /
    /// month 1 / day 1. Mirrors `PartialDate.toDate`.
    pub fn to_date(&self) -> Option<NaiveDate> {
        let y = if self.year > 0 { self.year } else { 1970 };
        let m = if self.month > 0 { self.month } else { 1 };
        let d = if self.day > 0 { self.day } else { 1 };
        NaiveDate::from_ymd_opt(y, m, d)
    }

    /// 1970-based month index. Mirrors `PartialDate.toMonthIdx`.
    pub fn to_month_idx(&self) -> i64 {
        date_utils::month_idx_of(self.year, self.month)
    }

    /// Short form: day, else abbreviated month, else full year, else "".
    /// Mirrors `PartialDate.fmtSmall`.
    pub fn fmt_small(&self) -> String {
        if self.day > 0 {
            format!("{:02}", self.day)
        } else if self.month > 0 {
            MONTH_NAMES[self.month as usize].to_string()
        } else if self.year > 0 {
            format!("{:04}", self.year)
        } else {
            String::new()
        }
    }

    /// "DD Mon YY" (trims empty parts). Mirrors `PartialDate.fmtMed`.
    pub fn fmt_med(&self) -> String {
        let d = if self.day > 0 {
            format!("{:02}", self.day)
        } else {
            String::new()
        };
        let m = if self.month > 0 {
            MONTH_NAMES[self.month as usize].to_string()
        } else {
            String::new()
        };
        let y = if self.year > 0 {
            format!("{:02}", self.year % 100)
        } else {
            String::new()
        };
        format!("{d} {m} {y}").trim().to_string()
    }

    /// "DD Mon YYYY" (trims empty parts). Mirrors `PartialDate.fmtY4`.
    pub fn fmt_y4(&self) -> String {
        let d = if self.day > 0 {
            format!("{:02}", self.day)
        } else {
            String::new()
        };
        let m = if self.month > 0 {
            MONTH_NAMES[self.month as usize].to_string()
        } else {
            String::new()
        };
        let y = if self.year > 0 {
            format!("{:04}", self.year)
        } else {
            String::new()
        };
        format!("{d} {m} {y}").trim().to_string()
    }

    /// Abbreviated month name, or "". Mirrors `PartialDate.monthName`.
    pub fn month_name(&self) -> String {
        if self.month > 0 {
            MONTH_NAMES[self.month as usize].to_string()
        } else {
            String::new()
        }
    }

    /// True when all of year, month, day are set. Mirrors `fullDate`.
    pub fn full_date(&self) -> bool {
        self.year > 0 && self.month > 0 && self.day > 0
    }

    /// True when all components are zero. Mirrors `isEmpty`.
    pub fn is_empty(&self) -> bool {
        self.year == 0 && self.month == 0 && self.day == 0
    }

    /// Next month at month granularity. Mirrors `nextMonth`.
    pub fn next_month(&self) -> Self {
        if self.month == 12 {
            Self::new(self.year + 1, 1, 0)
        } else {
            Self::new(self.year, self.month + 1, 0)
        }
    }

    /// Previous month at month granularity. Mirrors `prevMonth`.
    pub fn prev_month(&self) -> Self {
        if self.month == 0 || self.month == 1 {
            Self::new(self.year - 1, 12, 0)
        } else {
            Self::new(self.year, self.month - 1, 0)
        }
    }

    /// Previous year, year-only. Mirrors `prevYear`.
    pub fn prev_year(&self) -> Self {
        Self::new(self.year - 1, 0, 0)
    }

    /// Next year, year-only. Mirrors `nextYear`.
    pub fn next_year(&self) -> Self {
        Self::new(self.year + 1, 0, 0)
    }

    /// The granularity of this partial date. Mirrors `kind`.
    pub fn kind(&self) -> PartialDateKind {
        if self.month == 0 && self.day == 0 {
            PartialDateKind::Yearly { year: self.year }
        } else if self.day == 0 {
            PartialDateKind::Monthly {
                year: self.year,
                month: self.month,
            }
        } else {
            PartialDateKind::Daily {
                year: self.year,
                month: self.month,
                day: self.day,
            }
        }
    }

    /// SQL `BETWEEN` or `=` clause for the given field. Mirrors `sqlSelector`.
    pub fn sql_selector(&self, field: &str) -> Option<String> {
        let start = self.to_date()?;
        if self.month == 0 && self.day == 0 {
            let end = start + Months::new(12) - TimeDelta::days(1);
            Some(format!("({field} between '{start}' and '{end}')"))
        } else if self.day == 0 {
            let end = start + Months::new(1) - TimeDelta::days(1);
            Some(format!("({field} between '{start}' and '{end}')"))
        } else {
            Some(format!("{field} = '{self}'"))
        }
    }

    /// The `Period` matching this granularity. Mirrors `period`.
    pub fn period(&self) -> Period {
        if self.month == 0 && self.day == 0 {
            Period::Yearly
        } else if self.day == 0 {
            Period::Monthly
        } else {
            Period::Daily
        }
    }

    /// A `DateRange` spanning this partial date's granularity. Mirrors
    /// `toDateRange`.
    pub fn to_date_range(&self) -> Option<DateRange> {
        let start = self.to_date()?;
        Some(match self.period() {
            Period::Daily => DateRange::new(start, start),
            Period::Monthly => DateRange::new(start, start + Months::new(1) - TimeDelta::days(1)),
            Period::Yearly => DateRange::new(start, start + Months::new(12) - TimeDelta::days(1)),
            _ => DateRange::new(start, start),
        })
    }

    /// Inclusive sequence of month-granularity partial dates. Mirrors
    /// `PartialDate.monthsSeq`.
    pub fn months_seq(start: Self, end: Self) -> Vec<Self> {
        let mut res = Vec::new();
        let mut tmp = start;
        while tmp <= end {
            res.push(tmp);
            tmp = tmp.next_month();
        }
        res
    }
}

impl fmt::Display for PartialDate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut parts: Vec<String> = Vec::new();
        if self.year > 0 {
            parts.push(format!("{:04}", self.year));
        }
        if self.month > 0 {
            parts.push(format!("{:02}", self.month));
        }
        if self.day > 0 {
            parts.push(format!("{:02}", self.day));
        }
        write!(f, "{}", parts.join("-"))
    }
}

/// Month abbreviations, index 0 = "" (mirrors `PartialDate.monthNames`).
pub const MONTH_NAMES: [&str; 13] = [
    "", "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// Day options for UI/forms: `("", "0")` then `("1","1")`..`("31","31")`.
/// Mirrors `PartialDate.days`.
pub fn days() -> crate::framework::bag::Bag {
    let mut v: Vec<(String, String)> = Vec::new();
    v.push((String::new(), "0".to_string()));
    for i in 1..=31 {
        v.push((i.to_string(), i.to_string()));
    }
    v
}

/// Month options for UI/forms. Mirrors `PartialDate.months`.
pub fn months() -> crate::framework::bag::Bag {
    MONTH_NAMES
        .iter()
        .enumerate()
        .map(|(i, m)| (m.to_string(), i.to_string()))
        .collect()
}

/// Year options for UI/forms around the current year. Mirrors
/// `PartialDate.years(reverse, before, after)`.
pub fn years(reverse: bool, before: i32, after: i32) -> crate::framework::bag::Bag {
    let cur = Local::now().year();
    let mut v: Vec<(String, String)> = ((cur - before)..=cur + after)
        .map(|y| (y.to_string(), y.to_string()))
        .collect();
    if reverse {
        v.reverse();
    }
    let mut out: Vec<(String, String)> = vec![(String::new(), "0".to_string())];
    out.append(&mut v);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::framework::period;

    fn pd(y: i32, m: u32, d: u32) -> PartialDate {
        PartialDate::new(y, m, d)
    }

    // ---- Construction & validation (from PartialDateTest) ----
    #[test]
    fn construct_components() {
        let a = pd(2023, 5, 15);
        assert_eq!((a.year, a.month, a.day), (2023, 5, 15));
        let b = pd(2023, 5, 0);
        assert_eq!((b.year, b.month, b.day), (2023, 5, 0));
        let c = pd(2023, 0, 0);
        assert_eq!((c.year, c.month, c.day), (2023, 0, 0));
    }

    #[test]
    #[should_panic]
    fn reject_invalid_year() {
        let _ = pd(-1, 5, 15);
    }

    #[test]
    #[should_panic]
    fn reject_invalid_month() {
        let _ = pd(2023, 13, 15);
    }

    #[test]
    #[should_panic]
    fn reject_invalid_day() {
        let _ = pd(2023, 5, 32);
    }

    // ---- Parsing (from PartialDateTest) ----
    #[test]
    fn parse_strings() {
        assert_eq!(PartialDate::parse("2023-05-15"), Some(pd(2023, 5, 15)));
        assert_eq!(PartialDate::parse("2023-05"), Some(pd(2023, 5, 0)));
        assert_eq!(PartialDate::parse("2023"), Some(pd(2023, 0, 0)));
        assert_eq!(PartialDate::parse(""), None);
        assert_eq!(PartialDate::parse("invalid"), None);
        assert_eq!(PartialDate::parse("2023-5"), None);
        assert_eq!(PartialDate::parse("2023/05/15"), None);
    }

    // ---- Formatting (from PartialDateTest) ----
    #[test]
    fn to_string_forms() {
        assert_eq!(pd(2023, 5, 15).to_string(), "2023-05-15");
        assert_eq!(pd(2023, 5, 0).to_string(), "2023-05");
        assert_eq!(pd(2023, 0, 0).to_string(), "2023");
    }

    #[test]
    fn fmt_small_priority() {
        assert_eq!(pd(2023, 5, 15).fmt_small(), "15");
        assert_eq!(pd(2023, 5, 0).fmt_small(), "May");
        assert_eq!(pd(2023, 0, 0).fmt_small(), "2023");
    }

    #[test]
    fn fmt_med_trims() {
        assert_eq!(pd(2023, 5, 15).fmt_med(), "15 May 23");
        assert_eq!(pd(2023, 5, 0).fmt_med(), "May 23");
        assert_eq!(pd(2023, 0, 0).fmt_med(), "23");
    }

    #[test]
    fn fmt_y4_full_year() {
        assert_eq!(pd(2023, 5, 15).fmt_y4(), "15 May 2023");
        assert_eq!(pd(2023, 5, 0).fmt_y4(), "May 2023");
        assert_eq!(pd(2023, 0, 0).fmt_y4(), "2023");
    }

    // ---- Navigation (from PartialDateTest) ----
    #[test]
    fn next_prev_month_crosses_year() {
        assert_eq!(pd(2023, 12, 0).next_month(), pd(2024, 1, 0));
        assert_eq!(pd(2024, 1, 0).prev_month(), pd(2023, 12, 0));
    }

    #[test]
    fn next_prev_year_year_only() {
        let a = pd(2023, 5, 15);
        assert_eq!(a.next_year(), pd(2024, 0, 0));
        assert_eq!(a.prev_year(), pd(2022, 0, 0));
    }

    // ---- Kind & period flags (from PartialDateTest) ----
    #[test]
    fn kind_hierarchy() {
        assert_eq!(
            pd(2023, 5, 15).kind(),
            PartialDateKind::Daily {
                year: 2023,
                month: 5,
                day: 15
            }
        );
        assert_eq!(
            pd(2023, 5, 0).kind(),
            PartialDateKind::Monthly {
                year: 2023,
                month: 5
            }
        );
        assert_eq!(
            pd(2023, 0, 0).kind(),
            PartialDateKind::Yearly { year: 2023 }
        );
    }

    #[test]
    fn monthly_kind_days() {
        let monthly = pd(2023, 5, 0).kind();
        let days = monthly.days().unwrap();
        assert_eq!(days.len(), 31);
        assert_eq!(days.first(), Some(&pd(2023, 5, 1)));
        assert_eq!(days.last(), Some(&pd(2023, 5, 31)));
        // February is 28 days (non-leap).
        assert_eq!(pd(2023, 2, 0).kind().days().unwrap().len(), 28);
        // Non-Monthly kinds have no days.
        assert_eq!(pd(2023, 5, 15).kind().days(), None);
        assert_eq!(pd(2023, 0, 0).kind().days(), None);
    }

    #[test]
    fn period_matches_kind() {
        assert_eq!(pd(2023, 5, 15).period(), period::Period::Daily);
        assert_eq!(pd(2023, 5, 0).period(), period::Period::Monthly);
        assert_eq!(pd(2023, 0, 0).period(), period::Period::Yearly);
    }

    #[test]
    fn full_date_and_is_empty() {
        assert!(pd(2023, 5, 15).full_date());
        assert!(!pd(2023, 5, 0).full_date());
        assert!(PartialDate::zero().is_empty());
        assert!(!pd(2023, 0, 0).is_empty());
    }

    // ---- Ordering & sequences (from PartialDateTest) ----
    #[test]
    fn ordering_year_month_day() {
        assert!(pd(2023, 1, 0) < pd(2023, 2, 0));
        assert!(pd(2023, 5, 0) < pd(2024, 1, 0));
        assert!(pd(2023, 5, 10) < pd(2023, 5, 20));
        assert_eq!(pd(2023, 5, 10), pd(2023, 5, 10));
    }

    #[test]
    fn months_seq_inclusive() {
        let seq = PartialDate::months_seq(pd(2023, 1, 0), pd(2023, 3, 0));
        assert_eq!(seq.len(), 3);
        assert_eq!(seq.first(), Some(&pd(2023, 1, 0)));
        assert_eq!(seq.last(), Some(&pd(2023, 3, 0)));
    }

    #[test]
    fn months_seq_single() {
        let a = pd(2023, 5, 0);
        assert_eq!(PartialDate::months_seq(a, a), vec![a]);
    }

    // ---- SQL & date ranges (from PartialDateTest) ----
    #[test]
    fn sql_selector_daily() {
        assert_eq!(
            pd(2023, 5, 15).sql_selector("created_at").as_deref(),
            Some("created_at = '2023-05-15'")
        );
    }

    #[test]
    fn sql_selector_monthly() {
        assert_eq!(
            pd(2023, 5, 0).sql_selector("updated_at").as_deref(),
            Some("(updated_at between '2023-05-01' and '2023-05-31')")
        );
    }

    #[test]
    fn sql_selector_yearly() {
        assert_eq!(
            pd(2023, 0, 0).sql_selector("created_at").as_deref(),
            Some("(created_at between '2023-01-01' and '2023-12-31')")
        );
    }

    #[test]
    fn to_date_range_granularity() {
        let daily = pd(2023, 5, 15);
        let monthly = pd(2023, 5, 0);
        let yearly = pd(2023, 0, 0);
        use chrono::NaiveDate;
        assert_eq!(
            daily.to_date_range().unwrap().first,
            NaiveDate::from_ymd_opt(2023, 5, 15).unwrap()
        );
        assert_eq!(
            monthly.to_date_range().unwrap().first,
            NaiveDate::from_ymd_opt(2023, 5, 1).unwrap()
        );
        assert_eq!(
            monthly.to_date_range().unwrap().last,
            NaiveDate::from_ymd_opt(2023, 5, 31).unwrap()
        );
        assert_eq!(
            yearly.to_date_range().unwrap().first,
            NaiveDate::from_ymd_opt(2023, 1, 1).unwrap()
        );
        assert_eq!(
            yearly.to_date_range().unwrap().last,
            NaiveDate::from_ymd_opt(2023, 12, 31).unwrap()
        );
    }

    // ---- Edge cases (from PartialDateTest) ----
    #[test]
    fn zero_behaviour() {
        let z = PartialDate::zero();
        assert_eq!((z.year, z.month, z.day), (0, 0, 0));
        assert!(z.is_empty());
        assert!(!z.full_date());
    }

    #[test]
    fn to_date_fallbacks() {
        assert_eq!(
            pd(2023, 0, 0).to_date(),
            Some(NaiveDate::from_ymd_opt(2023, 1, 1).unwrap())
        );
        assert_eq!(
            pd(2023, 5, 0).to_date(),
            Some(NaiveDate::from_ymd_opt(2023, 5, 1).unwrap())
        );
    }

    #[test]
    fn month_names_and_bags_non_empty() {
        assert_eq!(MONTH_NAMES.len(), 13);
        assert!(!days().is_empty());
        assert!(!months().is_empty());
        assert!(!years(true, 10, 3).is_empty());
    }
}
