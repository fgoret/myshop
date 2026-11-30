//! `Period`, ported from spider6 `framework.Period`.
//!
//! The Scala sealed-abstract `Period` class with its eight singleton objects
//! becomes a Rust enum. Each variant carries a stable `cde` code and `label`,
//! and shares the period-arithmetic methods (`period_pdate`, `sub_period`,
//! `split_date_range`, `title_for_range`, ...).

use chrono::{Datelike, Months, TimeDelta};

use crate::framework::date_range::DateRange;
use crate::framework::partial_date::PartialDate;
use crate::misc::SpiderException;

/// The period codes and their behaviour. Mirrors the Scala `Period` hierarchy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Period {
    Daily,
    FromToDate,
    Weekly,
    Monthly,
    FromToMonth,
    Yearly,
    FromToYear,
    AllTime,
}

impl Period {
    /// Stable integer code. Mirrors the `cde` constructor argument of each
    /// Scala singleton.
    pub fn cde(self) -> u32 {
        match self {
            Period::Daily => 1,
            Period::FromToDate => 2,
            Period::Weekly => 3,
            Period::Monthly => 4,
            Period::FromToMonth => 5,
            Period::Yearly => 6,
            Period::FromToYear => 7,
            Period::AllTime => 8,
        }
    }

    /// Human-readable label. Mirrors the `label` of each Scala singleton.
    pub fn label(self) -> &'static str {
        match self {
            Period::Daily => "Daily",
            Period::FromToDate => "Between Dates",
            Period::Weekly => "Weekly",
            Period::Monthly => "Monthly",
            Period::FromToMonth => "From / To",
            Period::Yearly => "Yearly",
            Period::FromToYear => "Years",
            Period::AllTime => "All Time",
        }
    }

    /// The periods offered to users, excluding `AllTime`. Mirrors
    /// `Period.allPeriods`.
    pub fn all_periods() -> Vec<Period> {
        vec![
            Period::Daily,
            Period::FromToDate,
            Period::Weekly,
            Period::Monthly,
            Period::FromToMonth,
            Period::Yearly,
            Period::FromToYear,
        ]
    }

    /// Find a period by its `cde` code among `all_periods`. Mirrors
    /// `Period.findPeriod` (note: `AllTime` is not findable, matching the
    /// Scala source).
    pub fn find(cde: u32) -> Option<Period> {
        Self::all_periods().into_iter().find(|p| p.cde() == cde)
    }

    /// A `PartialDate` at this period's granularity for the given date.
    /// Mirrors `periodPDate(year, month, day)`.
    pub fn period_pdate(self, year: i32, month: u32, day: u32) -> PartialDate {
        match self {
            Period::Daily | Period::FromToDate | Period::Weekly => {
                PartialDate::new(year, month, day)
            }
            Period::Monthly | Period::FromToMonth => PartialDate::new(year, month, 0),
            Period::Yearly | Period::FromToYear => PartialDate::new(year, 0, 0),
            Period::AllTime => PartialDate::zero(),
        }
    }

    /// The "step" sub-period used when splitting a range. Mirrors `subPeriod`.
    pub fn sub_period(self) -> Period {
        match self {
            Period::Daily | Period::FromToDate | Period::Weekly | Period::Monthly => Period::Daily,
            Period::FromToMonth | Period::Yearly => Period::Monthly,
            Period::FromToYear | Period::AllTime => Period::Yearly,
        }
    }

    /// A `PartialDate` at the *sub-period* granularity. Mirrors
    /// `subPeriodPDate(year, month, day)`.
    pub fn sub_period_pdate(self, year: i32, month: u32, day: u32) -> PartialDate {
        match self {
            Period::Daily | Period::AllTime => PartialDate::zero(),
            Period::FromToDate | Period::Weekly | Period::Monthly => {
                PartialDate::new(year, month, day)
            }
            Period::FromToMonth | Period::Yearly => PartialDate::new(year, month, 0),
            Period::FromToYear => PartialDate::new(year, 0, 0),
        }
    }

    /// Split `range` into sub-ranges at this period's step. Returns the
    /// sub-period actually used and the resulting ranges. Mirrors
    /// `splitDateRange`; `AllTime` is a bug and errors.
    pub fn split_date_range(
        &self,
        range: &DateRange,
    ) -> Result<(Period, Vec<DateRange>), SpiderException> {
        let mut res: Vec<DateRange> = Vec::new();
        let mut dt = range.first;
        let sub = match self {
            Period::Daily | Period::FromToDate | Period::Weekly | Period::Monthly => {
                while dt <= range.last {
                    res.push(DateRange::new(dt, dt));
                    dt += TimeDelta::days(1);
                }
                Period::Daily
            }
            Period::FromToMonth | Period::Yearly => {
                while dt <= range.last {
                    res.push(DateRange::new(dt, dt + Months::new(1) - TimeDelta::days(1)));
                    dt = dt + Months::new(1);
                }
                Period::Monthly
            }
            Period::FromToYear => {
                while dt <= range.last {
                    res.push(DateRange::new(
                        dt,
                        dt + Months::new(12) - TimeDelta::days(1),
                    ));
                    dt = dt + Months::new(12);
                }
                Period::Yearly
            }
            Period::AllTime => {
                return Err(SpiderException::new(
                    "BUG: Can't ask for splitDateRange on AllTime period",
                ))
            }
        };
        Ok((sub, res))
    }

    /// The sub-period `PartialDate`s covering `range`, sorted by start date.
    /// Mirrors `splitPartialDates`.
    pub fn split_partial_dates(
        &self,
        range: &DateRange,
    ) -> Result<Vec<PartialDate>, SpiderException> {
        let (sub, mut ranges) = self.split_date_range(range)?;
        ranges.sort_by_key(|r| r.first);
        let res = ranges
            .iter()
            .map(|dr| sub.period_pdate(dr.first.year(), dr.first.month(), dr.first.day()))
            .collect();
        Ok(res)
    }

    /// The title to display for a range at this period. Mirrors
    /// `titleForRange`.
    pub fn title_for_range(&self, range: &DateRange) -> String {
        use crate::framework::date_utils::{fmt_medium_y4, fmt_month};
        match self {
            Period::Daily => fmt_medium_y4(range.first),
            Period::FromToDate | Period::Weekly => {
                format!(
                    "{} to {}",
                    fmt_medium_y4(range.first),
                    fmt_medium_y4(range.last)
                )
            }
            Period::Monthly => fmt_month(range.first, false),
            Period::FromToMonth => {
                format!(
                    "{} to {}",
                    fmt_month(range.first, false),
                    fmt_month(range.last, false)
                )
            }
            Period::Yearly => range.first.year().to_string(),
            Period::FromToYear => format!("{} to {}", range.first.year(), range.last.year()),
            Period::AllTime => "All Time".to_string(),
        }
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
    fn cde_and_label() {
        assert_eq!(Period::Daily.cde(), 1);
        assert_eq!(Period::FromToDate.label(), "Between Dates");
        assert_eq!(Period::FromToYear.label(), "Years");
        assert_eq!(Period::AllTime.cde(), 8);
    }

    #[test]
    fn find_and_all_periods_exclude_all_time() {
        assert_eq!(Period::all_periods().len(), 7);
        assert_eq!(Period::find(1), Some(Period::Daily));
        assert_eq!(Period::find(4), Some(Period::Monthly));
        assert_eq!(Period::find(8), None); // AllTime not findable, as in Scala
        assert_eq!(Period::find(99), None);
    }

    #[test]
    fn period_pdate_granularity() {
        assert_eq!(
            Period::Daily.period_pdate(2023, 5, 15),
            PartialDate::new(2023, 5, 15)
        );
        assert_eq!(
            Period::FromToMonth.period_pdate(2023, 5, 15),
            PartialDate::new(2023, 5, 0)
        );
        assert_eq!(
            Period::Yearly.period_pdate(2023, 5, 15),
            PartialDate::new(2023, 0, 0)
        );
        assert_eq!(
            Period::AllTime.period_pdate(2023, 5, 15),
            PartialDate::zero()
        );
    }

    #[test]
    fn sub_period() {
        assert_eq!(Period::Weekly.sub_period(), Period::Daily);
        assert_eq!(Period::Monthly.sub_period(), Period::Daily);
        assert_eq!(Period::FromToMonth.sub_period(), Period::Monthly);
        assert_eq!(Period::Yearly.sub_period(), Period::Monthly);
        assert_eq!(Period::FromToYear.sub_period(), Period::Yearly);
        assert_eq!(Period::AllTime.sub_period(), Period::Yearly);
    }

    #[test]
    fn split_daily() {
        let range = DateRange::new(d(2023, 5, 1), d(2023, 5, 3));
        let (sub, ranges) = Period::Daily.split_date_range(&range).unwrap();
        assert_eq!(sub, Period::Daily);
        assert_eq!(ranges.len(), 3);
        assert_eq!(ranges[0].first, d(2023, 5, 1));
        assert!(ranges[0].is_one_day());
        assert_eq!(ranges[2].first, d(2023, 5, 3));
    }

    #[test]
    fn split_monthly_from_to_month() {
        let range = DateRange::new(d(2023, 1, 15), d(2023, 3, 15));
        let (sub, ranges) = Period::FromToMonth.split_date_range(&range).unwrap();
        assert_eq!(sub, Period::Monthly);
        // Source steps by +1 month from range.first, each sub-range being
        // [dt, dt + 1 month - 1 day], so the day-of-month (15) is preserved:
        // Jan15..Feb14, Feb15..Mar15, Mar15..Apr14.
        assert_eq!(ranges.len(), 3);
        assert_eq!(ranges[0].first, d(2023, 1, 15));
        assert_eq!(ranges[0].last, d(2023, 2, 14));
        assert_eq!(ranges[1].first, d(2023, 2, 15));
        assert_eq!(ranges[2].last, d(2023, 4, 14));
    }

    #[test]
    fn split_yearly_from_to_year() {
        let range = DateRange::new(d(2023, 1, 1), d(2024, 12, 31));
        let (sub, ranges) = Period::FromToYear.split_date_range(&range).unwrap();
        assert_eq!(sub, Period::Yearly);
        assert_eq!(ranges.len(), 2);
        assert_eq!(ranges[0].first, d(2023, 1, 1));
        assert_eq!(ranges[0].last, d(2023, 12, 31));
        assert_eq!(ranges[1].first, d(2024, 1, 1));
        assert_eq!(ranges[1].last, d(2024, 12, 31));
    }

    #[test]
    fn split_all_time_is_a_bug() {
        let range = DateRange::new(d(2023, 1, 1), d(2023, 1, 2));
        assert!(Period::AllTime.split_date_range(&range).is_err());
    }

    #[test]
    fn split_partial_dates_sorted() {
        let range = DateRange::new(d(2023, 5, 1), d(2023, 5, 3));
        let pds = Period::Daily.split_partial_dates(&range).unwrap();
        // Daily sub-period => period_pdate of each single-day start
        assert_eq!(pds.len(), 3);
        assert_eq!(pds[0], PartialDate::new(2023, 5, 1));
        assert_eq!(pds[2], PartialDate::new(2023, 5, 3));
    }

    #[test]
    fn title_for_range() {
        let daily_range = DateRange::new(d(2023, 5, 15), d(2023, 5, 15));
        assert_eq!(Period::Daily.title_for_range(&daily_range), "15 May 2023");

        let weekly_range = DateRange::new(d(2023, 5, 15), d(2023, 5, 17));
        assert_eq!(
            Period::Weekly.title_for_range(&weekly_range),
            "15 May 2023 to 17 May 2023"
        );

        assert_eq!(Period::AllTime.title_for_range(&weekly_range), "All Time");
        let yearly_range = DateRange::new(d(2023, 1, 1), d(2023, 12, 31));
        assert_eq!(Period::Yearly.title_for_range(&yearly_range), "2023");
    }
}
