//! `OpenDateRange`, ported from spider6 `framework.OpenDateRange`.
//!
//! An interval `[first, last)` — includes `first`, excludes `last`. Used for
//! check-in / check-out dates. The overlap/contain predicates are open at the
//! upper bound (touching at a boundary counts as *not* overlapping), unlike the
//! closed `DateRange`.

use chrono::{NaiveDate, TimeDelta};
use std::fmt;

/// A half-open range of dates: `[first, last)`. Mirrors `OpenDateRange`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OpenDateRange {
    pub first: NaiveDate,
    pub last: NaiveDate,
}

impl OpenDateRange {
    pub fn new(first: NaiveDate, last: NaiveDate) -> Self {
        Self { first, last }
    }

    /// Whether `dt` is inside the half-open interval. Mirrors `contains`.
    pub fn contains(&self, dt: NaiveDate) -> bool {
        dt == self.first || (dt > self.first && dt < self.last)
    }

    /// Before the other interval with no overlap (touching counts as before).
    /// Mirrors the `<` operator.
    pub fn before(&self, other: &OpenDateRange) -> bool {
        self.last <= other.first
    }

    /// After the other interval with no overlap (touching counts as after).
    /// Mirrors the `>` operator.
    pub fn after(&self, other: &OpenDateRange) -> bool {
        other.last <= self.first
    }

    /// Whether the two intervals overlap. Mirrors the `==` operator
    /// (`!(< || >)`), so touching ranges count as overlapping.
    pub fn overlaps(&self, other: &OpenDateRange) -> bool {
        !(self.before(other) || self.after(other))
    }

    /// Number of days in `[first, last)` (excludes `last`). Mirrors `size`.
    pub fn size(&self) -> i64 {
        (self.last - self.first).num_days()
    }

    /// The days in `[first, last)` (excludes `last`). Mirrors `daysList`.
    pub fn days_list(&self) -> Vec<NaiveDate> {
        let mut res = Vec::new();
        let mut dt = self.first;
        while dt < self.last {
            res.push(dt);
            dt += TimeDelta::days(1);
        }
        res
    }
}

impl fmt::Display for OpenDateRange {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{}..{}[", self.first, self.last)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(y: i32, m: u32, dd: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, dd).unwrap()
    }

    fn r(a: NaiveDate, b: NaiveDate) -> OpenDateRange {
        OpenDateRange::new(a, b)
    }

    #[test]
    fn contains_respects_open_end() {
        let r = r(d(2023, 5, 1), d(2023, 5, 5));
        assert!(r.contains(d(2023, 5, 1)));
        assert!(r.contains(d(2023, 5, 3)));
        assert!(!r.contains(d(2023, 5, 5)));
        assert!(!r.contains(d(2023, 4, 30)));
    }

    #[test]
    fn before_after_touching_counts_as_separate() {
        // Touching at a boundary is "before"/"after" (no overlap).
        assert!(r(d(2023, 5, 1), d(2023, 5, 5)).before(&r(d(2023, 5, 5), d(2023, 5, 10))));
        assert!(r(d(2023, 5, 5), d(2023, 5, 10)).after(&r(d(2023, 5, 1), d(2023, 5, 5))));
        // Strictly separated.
        assert!(r(d(2023, 5, 1), d(2023, 5, 4)).before(&r(d(2023, 5, 5), d(2023, 5, 10))));
    }

    #[test]
    fn overlaps_when_sharing_a_day() {
        assert!(r(d(2023, 5, 1), d(2023, 5, 5)).overlaps(&r(d(2023, 5, 3), d(2023, 5, 7))));
        // Touching does NOT overlap (open interval).
        assert!(!r(d(2023, 5, 1), d(2023, 5, 5)).overlaps(&r(d(2023, 5, 5), d(2023, 5, 9))));
        // Containment.
        assert!(r(d(2023, 5, 1), d(2023, 5, 10)).overlaps(&r(d(2023, 5, 2), d(2023, 5, 4))));
    }

    #[test]
    fn size_is_open_count() {
        assert_eq!(r(d(2023, 5, 1), d(2023, 5, 5)).size(), 4);
    }

    #[test]
    fn days_list_excludes_last() {
        let r = r(d(2023, 5, 1), d(2023, 5, 4));
        assert_eq!(
            r.days_list(),
            vec![d(2023, 5, 1), d(2023, 5, 2), d(2023, 5, 3)]
        );
    }

    #[test]
    fn display_half_open() {
        assert_eq!(
            r(d(2023, 5, 1), d(2023, 5, 5)).to_string(),
            "[2023-05-01..2023-05-05["
        );
    }
}
