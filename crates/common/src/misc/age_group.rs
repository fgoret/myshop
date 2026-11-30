//! Age-based customer segmentation, ported from spider6 `misc.AgeGroup`.

use chrono::{Datelike, NaiveDate};

use crate::framework::date_utils;

/// Age brackets. Mirrors the `AgeGroup` enum.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgeGroup {
    /// Empty range (code 1). Mirrors `Unknown`.
    Unknown,
    /// 0–3 (code 2). Mirrors `Toddler`.
    Toddler,
    /// 4–12 (code 3). Mirrors `Child`.
    Child,
    /// 13–17 (code 4). Mirrors `Teenager`.
    Teenager,
    /// 18–24 (code 5). Mirrors `YoungAdult`.
    YoungAdult,
    /// 25–34 (code 6). Mirrors `YoungProfessional`.
    YoungProfessional,
    /// 35–49 (code 7). Mirrors `MidCareer`.
    MidCareer,
    /// 50–64 (code 8). Mirrors `OlderProfessional`.
    OlderProfessional,
    /// 65–999 (code 9). Mirrors `Retiree`.
    Retiree,
}

impl AgeGroup {
    /// The numeric code. Mirrors the enum's `cde` field.
    pub fn code(&self) -> i32 {
        match self {
            AgeGroup::Unknown => 1,
            AgeGroup::Toddler => 2,
            AgeGroup::Child => 3,
            AgeGroup::Teenager => 4,
            AgeGroup::YoungAdult => 5,
            AgeGroup::YoungProfessional => 6,
            AgeGroup::MidCareer => 7,
            AgeGroup::OlderProfessional => 8,
            AgeGroup::Retiree => 9,
        }
    }

    /// The description. Mirrors the enum's `description` field.
    pub fn description(&self) -> &'static str {
        match self {
            AgeGroup::Unknown => "Unknown",
            AgeGroup::Toddler => "Toddler",
            AgeGroup::Child => "Child",
            AgeGroup::Teenager => "Teenager",
            AgeGroup::YoungAdult => "Young Adult / Student",
            AgeGroup::YoungProfessional => "Young Professional",
            AgeGroup::MidCareer => "Mid-career professional / Families",
            AgeGroup::OlderProfessional => "Older professional / Pre-retirees",
            AgeGroup::Retiree => "Retirees / Senior",
        }
    }

    /// Inclusive `[min, max]` age range; `Unknown` is empty. Mirrors the
    /// enum's `range` field.
    fn age_range(&self) -> Option<(i32, i32)> {
        match self {
            AgeGroup::Unknown => None,
            AgeGroup::Toddler => Some((0, 3)),
            AgeGroup::Child => Some((4, 12)),
            AgeGroup::Teenager => Some((13, 17)),
            AgeGroup::YoungAdult => Some((18, 24)),
            AgeGroup::YoungProfessional => Some((25, 34)),
            AgeGroup::MidCareer => Some((35, 49)),
            AgeGroup::OlderProfessional => Some((50, 64)),
            AgeGroup::Retiree => Some((65, 999)),
        }
    }

    /// All variants in declaration order. Mirrors `AgeGroup.values`.
    pub fn all() -> [AgeGroup; 9] {
        [
            AgeGroup::Unknown,
            AgeGroup::Toddler,
            AgeGroup::Child,
            AgeGroup::Teenager,
            AgeGroup::YoungAdult,
            AgeGroup::YoungProfessional,
            AgeGroup::MidCareer,
            AgeGroup::OlderProfessional,
            AgeGroup::Retiree,
        ]
    }

    /// Look up a group by age. Mirrors `AgeGroup.forAge`.
    pub fn for_age(age: i32) -> AgeGroup {
        for g in AgeGroup::all() {
            if let Some((lo, hi)) = g.age_range() {
                if (lo..=hi).contains(&age) {
                    return g;
                }
            }
        }
        AgeGroup::Unknown
    }

    /// Look up a group from a birth date (using today). Mirrors
    /// `AgeGroup.forBirthDate` with its default `today`.
    pub fn for_birth_date(birth: NaiveDate) -> AgeGroup {
        Self::for_birth_date_on(birth, date_utils::today())
    }

    /// Look up a group from a birth date relative to an explicit `today`.
    /// Mirrors `AgeGroup.forBirthDate(birth, today)`.
    pub fn for_birth_date_on(birth: NaiveDate, today: NaiveDate) -> AgeGroup {
        Self::for_age(years_between(birth, today))
    }
}

/// Whole years elapsed between `birth` and `today`, mirroring
/// `Period.between(birth, today).getYears`.
fn years_between(birth: NaiveDate, today: NaiveDate) -> i32 {
    let mut years = today.year() - birth.year();
    // If today has not yet reached this year's birthday, subtract one.
    if (today.month(), today.day()) < (birth.month(), birth.day()) {
        years -= 1;
    }
    years
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn code_and_description() {
        assert_eq!(AgeGroup::Toddler.code(), 2);
        assert_eq!(AgeGroup::Retiree.code(), 9);
        assert_eq!(
            AgeGroup::MidCareer.description(),
            "Mid-career professional / Families"
        );
        assert_eq!(AgeGroup::Unknown.description(), "Unknown");
    }

    #[test]
    fn for_age_boundaries() {
        assert_eq!(AgeGroup::for_age(0), AgeGroup::Toddler);
        assert_eq!(AgeGroup::for_age(3), AgeGroup::Toddler);
        assert_eq!(AgeGroup::for_age(4), AgeGroup::Child);
        assert_eq!(AgeGroup::for_age(12), AgeGroup::Child);
        assert_eq!(AgeGroup::for_age(13), AgeGroup::Teenager);
        assert_eq!(AgeGroup::for_age(17), AgeGroup::Teenager);
        assert_eq!(AgeGroup::for_age(18), AgeGroup::YoungAdult);
        assert_eq!(AgeGroup::for_age(24), AgeGroup::YoungAdult);
        assert_eq!(AgeGroup::for_age(25), AgeGroup::YoungProfessional);
        assert_eq!(AgeGroup::for_age(34), AgeGroup::YoungProfessional);
        assert_eq!(AgeGroup::for_age(35), AgeGroup::MidCareer);
        assert_eq!(AgeGroup::for_age(49), AgeGroup::MidCareer);
        assert_eq!(AgeGroup::for_age(50), AgeGroup::OlderProfessional);
        assert_eq!(AgeGroup::for_age(64), AgeGroup::OlderProfessional);
        assert_eq!(AgeGroup::for_age(65), AgeGroup::Retiree);
        assert_eq!(AgeGroup::for_age(100), AgeGroup::Retiree);
        // Out of range.
        assert_eq!(AgeGroup::for_age(-1), AgeGroup::Unknown);
        assert_eq!(AgeGroup::for_age(1000), AgeGroup::Unknown);
    }

    #[test]
    fn years_between_computes_completed_years() {
        let birth = NaiveDate::from_ymd_opt(1990, 6, 15).unwrap();
        assert_eq!(
            years_between(birth, NaiveDate::from_ymd_opt(2020, 6, 15).unwrap()),
            30
        );
        // One day before the birthday: still 29.
        assert_eq!(
            years_between(birth, NaiveDate::from_ymd_opt(2020, 6, 14).unwrap()),
            29
        );
        // One day after: 30.
        assert_eq!(
            years_between(birth, NaiveDate::from_ymd_opt(2020, 6, 16).unwrap()),
            30
        );
    }

    #[test]
    fn for_birth_date_on_uses_explicit_today() {
        let birth = NaiveDate::from_ymd_opt(1990, 1, 1).unwrap();
        // 30 years old at 2020-06-01.
        assert_eq!(
            AgeGroup::for_birth_date_on(birth, NaiveDate::from_ymd_opt(2020, 6, 1).unwrap()),
            AgeGroup::YoungProfessional
        );
    }
}
