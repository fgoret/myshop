//! `DateRange`, ported from spider6 `framework.DateRange`.
//!
//! A closed `[first, last]` interval of dates, extending `ClosedInterval`.
//! Also provides the factory logic of the Scala `object DateRange`
//! (construction from a `PartialDate`, `thisMonth`, `thisYear`, `today`).

use chrono::{Datelike, Months, NaiveDate, TimeDelta};

use crate::framework::date_utils;
use crate::framework::partial_date::PartialDate;
use crate::misc::closed_interval::ClosedInterval;

/// A closed interval of calendar dates, inclusive of both `first` and `last`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DateRange {
    pub first: NaiveDate,
    pub last: NaiveDate,
}

impl DateRange {
    /// Construct ensuring `first <= last` (swaps if needed). Mirrors
    /// `DateRange.apply(first, last)`.
    pub fn new(first: NaiveDate, last: NaiveDate) -> Self {
        if first > last {
            Self {
                first: last,
                last: first,
            }
        } else {
            Self { first, last }
        }
    }

    /// Build a range from a `PartialDate` (year-only, month-only, or full).
    /// Mirrors `DateRange.apply(pdate)`.
    pub fn from_partial_date(p: &PartialDate) -> Self {
        if p.month == 0 && p.day == 0 && p.year > 0 {
            let d1 = NaiveDate::from_ymd_opt(p.year, 1, 1).unwrap();
            let d2 = d1 + Months::new(12) - TimeDelta::days(1);
            Self::new(d1, d2)
        } else if p.day == 0 && p.year > 0 && (1..=12).contains(&p.month) {
            let d1 = NaiveDate::from_ymd_opt(p.year, p.month, 1).unwrap();
            let d2 = d1 + Months::new(1) - TimeDelta::days(1);
            Self::new(d1, d2)
        } else {
            let d = NaiveDate::from_ymd_opt(p.year, p.month, p.day).unwrap();
            Self::new(d, d)
        }
    }

    /// This month as a range. Mirrors `DateRange.thisMonth`.
    pub fn this_month() -> Self {
        Self::from_partial_date(&PartialDate::this_month())
    }

    /// This year as a range. Mirrors `DateRange.thisYear`.
    pub fn this_year() -> Self {
        Self::from_partial_date(&PartialDate::this_year())
    }

    /// Today as a single-day range. Mirrors `DateRange.today`.
    pub fn today() -> Self {
        Self::from_partial_date(&PartialDate::today())
    }

    /// "Wed 15 May 23 - Fri 17 May 23" style description. Mirrors `describe`.
    pub fn describe(&self) -> String {
        let d1 = truncate3(date_utils::day_name(self.first));
        let d2 = truncate3(date_utils::day_name(self.last));
        format!(
            "{} {} - {} {}",
            d1,
            date_utils::fmt_medium(self.first),
            d2,
            date_utils::fmt_medium(self.last)
        )
    }

    /// SQL `between '<first>' and '<last>'`. Mirrors `between`.
    pub fn between(&self) -> String {
        format!("between '{}' and '{}'", self.first, self.last)
    }

    /// SQL `between` covering the full day range (midnight to end-of-day).
    /// Mirrors `timeBetween`.
    pub fn time_between(&self) -> String {
        format!(
            "between '{} 00:00:00' and '{} 23:59:59.99999'",
            self.first, self.last
        )
    }

    /// Number of days inclusive of both endpoints. Mirrors `daysCount`.
    pub fn days_count(&self) -> i64 {
        (self.last - self.first).num_days() + 1
    }

    /// The intersection with `other`, or `None` if they do not overlap.
    /// Mirrors `intersection`.
    pub fn intersection(&self, other: &DateRange) -> Option<DateRange> {
        if !self.overlaps(other) {
            return None;
        }
        let start = if self.includes(&other.first) {
            other.first
        } else {
            self.first
        };
        let end = if self.includes(&other.last) {
            other.last
        } else {
            self.last
        };
        Some(DateRange::new(start, end))
    }

    /// All days from `first` to `last` inclusive. Mirrors `allDays`;
    /// delegates to `date_utils::day_list` (the same source function).
    pub fn all_days(&self) -> Vec<NaiveDate> {
        date_utils::day_list(self.first, self.last)
    }

    /// Monthly steps starting from `first` (day preserved), up to `last`.
    /// Mirrors `allMonths`; delegates to `date_utils::month_list`.
    pub fn all_months(&self) -> Vec<NaiveDate> {
        date_utils::month_list(self.first, self.last)
    }

    /// Yearly steps starting from `first`, up to `last`. Mirrors `allYears`.
    pub fn all_years(&self) -> Vec<NaiveDate> {
        let mut res = Vec::new();
        let mut curr = self.first;
        while curr <= self.last {
            res.push(curr);
            curr = curr + Months::new(12);
        }
        res
    }

    /// The month containing `first`, as a month-only `PartialDate`.
    /// Mirrors `month`.
    pub fn month(&self) -> PartialDate {
        PartialDate::new(self.first.year(), self.first.month(), 0)
    }

    /// The year containing `first`, as a year-only `PartialDate`.
    /// Mirrors `year`.
    pub fn year(&self) -> PartialDate {
        PartialDate::new(self.first.year(), 0, 0)
    }

    /// True when the range is a single day. Mirrors `isOneDay`.
    pub fn is_one_day(&self) -> bool {
        self.first == self.last
    }
}

fn truncate3(s: &str) -> String {
    s.chars().take(3).collect()
}

impl ClosedInterval for DateRange {
    type Element = NaiveDate;
    fn interval_start(&self) -> NaiveDate {
        self.first
    }
    fn interval_end(&self) -> NaiveDate {
        self.last
    }
}

impl std::fmt::Display for DateRange {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "[{}, {}]", self.first, self.last)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    fn d(y: i32, m: u32, dd: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, dd).unwrap()
    }

    #[test]
    fn new_swaps_when_first_after_last() {
        let r = DateRange::new(d(2023, 5, 10), d(2023, 5, 1));
        assert_eq!(r.first, d(2023, 5, 1));
        assert_eq!(r.last, d(2023, 5, 10));
        let r2 = DateRange::new(d(2023, 5, 1), d(2023, 5, 10));
        assert_eq!(r2.first, d(2023, 5, 1));
        assert_eq!(r2.last, d(2023, 5, 10));
    }

    #[test]
    fn from_partial_date_full() {
        let r = DateRange::from_partial_date(&PartialDate::new(2023, 5, 15));
        assert_eq!(r.first, d(2023, 5, 15));
        assert_eq!(r.last, d(2023, 5, 15));
    }

    #[test]
    fn from_partial_date_month() {
        let r = DateRange::from_partial_date(&PartialDate::year_month(2023, 5));
        assert_eq!(r.first, d(2023, 5, 1));
        assert_eq!(r.last, d(2023, 5, 31));
    }

    #[test]
    fn from_partial_date_year() {
        let r = DateRange::from_partial_date(&PartialDate::year_only(2023));
        assert_eq!(r.first, d(2023, 1, 1));
        assert_eq!(r.last, d(2023, 12, 31));
    }

    #[test]
    fn days_count() {
        let r = DateRange::new(d(2023, 5, 1), d(2023, 5, 10));
        assert_eq!(r.days_count(), 10);
        assert_eq!(DateRange::new(d(2023, 5, 5), d(2023, 5, 5)).days_count(), 1);
    }

    #[test]
    fn between_and_time_between() {
        let r = DateRange::new(d(2023, 5, 1), d(2023, 5, 31));
        assert_eq!(r.between(), "between '2023-05-01' and '2023-05-31'");
        assert_eq!(
            r.time_between(),
            "between '2023-05-01 00:00:00' and '2023-05-31 23:59:59.99999'"
        );
    }

    #[test]
    fn intersection_overlapping() {
        let a = DateRange::new(d(2023, 5, 1), d(2023, 5, 31));
        let b = DateRange::new(d(2023, 5, 15), d(2023, 6, 15));
        let inter = a.intersection(&b).unwrap();
        assert_eq!(inter.first, d(2023, 5, 15));
        assert_eq!(inter.last, d(2023, 5, 31));
    }

    #[test]
    fn intersection_disjoint() {
        let a = DateRange::new(d(2023, 1, 1), d(2023, 1, 31));
        let b = DateRange::new(d(2023, 2, 1), d(2023, 2, 28));
        assert!(a.intersection(&b).is_none());
    }

    #[test]
    fn all_days() {
        let r = DateRange::new(d(2023, 5, 3), d(2023, 5, 5));
        assert_eq!(
            r.all_days(),
            vec![d(2023, 5, 3), d(2023, 5, 4), d(2023, 5, 5)]
        );
    }

    #[test]
    fn all_months_preserves_day() {
        let r = DateRange::new(d(2023, 1, 15), d(2023, 4, 15));
        assert_eq!(
            r.all_months(),
            vec![
                d(2023, 1, 15),
                d(2023, 2, 15),
                d(2023, 3, 15),
                d(2023, 4, 15)
            ]
        );
    }

    #[test]
    fn month_and_year_accessors() {
        let r = DateRange::new(d(2023, 5, 15), d(2023, 5, 31));
        assert_eq!(r.month(), PartialDate::year_month(2023, 5));
        assert_eq!(r.year(), PartialDate::year_only(2023));
    }

    #[test]
    fn is_one_day() {
        assert!(DateRange::new(d(2023, 5, 5), d(2023, 5, 5)).is_one_day());
        assert!(!DateRange::new(d(2023, 5, 5), d(2023, 5, 6)).is_one_day());
    }

    #[test]
    fn describe_shape() {
        // 2023-05-15 is a Monday.
        let r = DateRange::new(d(2023, 5, 15), d(2023, 5, 17));
        assert_eq!(r.describe(), "Mon 15 May 23 - Wed 17 May 23");
    }
}
