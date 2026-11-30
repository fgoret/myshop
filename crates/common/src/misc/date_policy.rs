//! Date-acceptance / month-window policies, ported from spider6
//! `misc.DatePolicy`.
//!
//! Policies decide which dates are acceptable and which months to list, based
//! on a "cut day" of the month: on/before the cut day the previous month is
//! still in scope; after it, only the current (or current + one) month counts.

use chrono::{Datelike, Months, NaiveDate};

use crate::framework::date_utils;
use crate::framework::partial_date::PartialDate;

/// Default cut day of the month. Mirrors `DatePolicy.DEFAULT_CUT_DAY`.
pub const DEFAULT_CUT_DAY: i32 = 15;

/// A policy over acceptable dates and month listings. Mirrors the
/// `DatePolicy` trait.
pub trait DatePolicy {
    /// Whether `dt` falls within the acceptable range. Mirrors `acceptableDate`.
    fn acceptable_date(&self, dt: NaiveDate) -> bool;

    /// The months in scope, or `None` when the policy has no bounded set.
    /// Mirrors `monthsList`.
    fn months_list(&self) -> Option<Vec<PartialDate>>;
}

/// No date restriction — every date is acceptable, no month list. Mirrors
/// `NoRestriction`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct NoRestriction;

impl DatePolicy for NoRestriction {
    fn acceptable_date(&self, _dt: NaiveDate) -> bool {
        true
    }
    fn months_list(&self) -> Option<Vec<PartialDate>> {
        None
    }
}

/// Accept the current month back to at most one prior month. Mirrors `OneMonth`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OneMonth {
    cut_day: i32,
}

impl OneMonth {
    pub fn new(cut_day: i32) -> Self {
        Self { cut_day }
    }
}

impl Default for OneMonth {
    fn default() -> Self {
        Self::new(DEFAULT_CUT_DAY)
    }
}

impl DatePolicy for OneMonth {
    fn acceptable_date(&self, dt: NaiveDate) -> bool {
        let today = date_utils::today();
        if dt >= today {
            return true;
        }
        let start_month = NaiveDate::from_ymd_opt(today.year(), today.month(), 1).unwrap();
        let low_date = if today.day() > self.cut_day as u32 {
            start_month
        } else {
            start_month - Months::new(1)
        };
        dt >= low_date
    }

    fn months_list(&self) -> Option<Vec<PartialDate>> {
        let today = date_utils::today();
        if today.day() <= self.cut_day as u32 {
            Some(vec![
                PartialDate::month_of(today - Months::new(1)),
                PartialDate::month_of(today),
            ])
        } else {
            Some(vec![PartialDate::month_of(today)])
        }
    }
}

/// Accept the current month back to at most two prior months. Mirrors
/// `TwoMonths`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TwoMonths {
    cut_day: i32,
}

impl TwoMonths {
    pub fn new(cut_day: i32) -> Self {
        Self { cut_day }
    }
}

impl Default for TwoMonths {
    fn default() -> Self {
        Self::new(DEFAULT_CUT_DAY)
    }
}

impl DatePolicy for TwoMonths {
    fn acceptable_date(&self, dt: NaiveDate) -> bool {
        let today = date_utils::today();
        if dt >= today {
            return true;
        }
        let start_month = NaiveDate::from_ymd_opt(today.year(), today.month(), 1).unwrap();
        let low_date = if today.day() > self.cut_day as u32 {
            start_month - Months::new(1)
        } else {
            start_month - Months::new(2)
        };
        dt >= low_date
    }

    fn months_list(&self) -> Option<Vec<PartialDate>> {
        let today = date_utils::today();
        if today.day() <= self.cut_day as u32 {
            Some(vec![
                PartialDate::month_of(today - Months::new(2)),
                PartialDate::month_of(today - Months::new(1)),
                PartialDate::month_of(today),
            ])
        } else {
            Some(vec![
                PartialDate::month_of(today - Months::new(1)),
                PartialDate::month_of(today),
            ])
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_restriction_accepts_all() {
        let p = NoRestriction;
        let any = NaiveDate::from_ymd_opt(2000, 1, 1).unwrap();
        assert!(p.acceptable_date(any));
        assert!(p.months_list().is_none());
    }

    #[test]
    fn one_month_window() {
        let p = OneMonth::default();
        let today = date_utils::today();
        // Today and the future are always acceptable.
        assert!(p.acceptable_date(today));
        assert!(p.acceptable_date(today + Months::new(1)));
        // Three months back is always outside the one-month window.
        assert!(!p.acceptable_date(today - Months::new(3)));
        // Month list ends on the current month and has 1 or 2 entries.
        let months = p.months_list().unwrap();
        assert!((1..=2).contains(&months.len()));
        assert_eq!(*months.last().unwrap(), PartialDate::month_of(today));
    }

    #[test]
    fn two_months_window() {
        let p = TwoMonths::default();
        let today = date_utils::today();
        assert!(p.acceptable_date(today));
        // One month back is always inside (max lookback is 2 months).
        assert!(p.acceptable_date(today - Months::new(1)));
        // Four months back is always outside, regardless of the cut day.
        assert!(!p.acceptable_date(today - Months::new(4)));
        let months = p.months_list().unwrap();
        assert!((2..=3).contains(&months.len()));
        assert_eq!(*months.last().unwrap(), PartialDate::month_of(today));
    }

    #[test]
    fn cut_day_respected() {
        let p = OneMonth::new(1);
        let today = date_utils::today();
        // A very far past date is never acceptable.
        assert!(!p.acceptable_date(today - Months::new(12)));
    }
}
