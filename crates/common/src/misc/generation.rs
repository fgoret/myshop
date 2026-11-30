//! Birth-decade generation labels, ported from spider6 `misc.Generation`.

use chrono::{Datelike, Months, NaiveDate};

use crate::framework::date_utils;

/// Marketing generations by birth year. Mirrors the `Generation` enum.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Generation {
    /// Empty range (code 1). Mirrors `Unknown`.
    Unknown,
    /// 1880–1945 (code 2). Mirrors `Silent`.
    Silent,
    /// 1946–1964 (code 3). Mirrors `BabyBoomers`.
    BabyBoomers,
    /// 1965–1980 (code 4). Mirrors `GenX`.
    GenX,
    /// 1981–1996 (code 5). Mirrors `Millennials`.
    Millennials,
    /// 1997–2009 (code 6). Mirrors `GenZ`.
    GenZ,
    /// 2010–2024 (code 7). Mirrors `Alpha`.
    Alpha,
    /// 2025–2039 (code 8). Mirrors `Beta`.
    Beta,
}

impl Generation {
    /// The numeric code. Mirrors the enum's `cde` field.
    pub fn code(&self) -> i32 {
        match self {
            Generation::Unknown => 1,
            Generation::Silent => 2,
            Generation::BabyBoomers => 3,
            Generation::GenX => 4,
            Generation::Millennials => 5,
            Generation::GenZ => 6,
            Generation::Alpha => 7,
            Generation::Beta => 8,
        }
    }

    /// The description. Mirrors the enum's `description` field.
    pub fn description(&self) -> &'static str {
        match self {
            Generation::Unknown => "Unknown",
            Generation::Silent => "Silent / retirees",
            Generation::BabyBoomers => "Baby Boomers",
            Generation::GenX => "Gen X",
            Generation::Millennials => "Millennials",
            Generation::GenZ => "Gen Z",
            Generation::Alpha => "Alpha",
            Generation::Beta => "Beta",
        }
    }

    /// Inclusive `[min, max]` birth-year range; `Unknown` is empty. Mirrors the
    /// enum's `range` field.
    fn year_range(&self) -> Option<(i32, i32)> {
        match self {
            Generation::Unknown => None,
            Generation::Silent => Some((1880, 1945)),
            Generation::BabyBoomers => Some((1946, 1964)),
            Generation::GenX => Some((1965, 1980)),
            Generation::Millennials => Some((1981, 1996)),
            Generation::GenZ => Some((1997, 2009)),
            Generation::Alpha => Some((2010, 2024)),
            Generation::Beta => Some((2025, 2039)),
        }
    }

    /// Look up a generation from a birth date. Mirrors `Generation.forBirthDate`.
    pub fn for_birth_date(birth: NaiveDate) -> Generation {
        for g in [
            Generation::Unknown,
            Generation::Silent,
            Generation::BabyBoomers,
            Generation::GenX,
            Generation::Millennials,
            Generation::GenZ,
            Generation::Alpha,
            Generation::Beta,
        ] {
            if let Some((lo, hi)) = g.year_range() {
                if (lo..=hi).contains(&birth.year()) {
                    return g;
                }
            }
        }
        Generation::Unknown
    }

    /// Look up a generation from an age relative to an explicit `today`.
    /// Mirrors `Generation.forAge(age, today)` (`today.minusYears(age)`).
    pub fn for_age_on(age: i32, today: NaiveDate) -> Generation {
        Self::for_birth_date(today - Months::new((age as u32).wrapping_mul(12)))
    }

    /// Look up a generation from an age (using today). Mirrors the default-arg
    /// form of `forAge`.
    pub fn for_age(age: i32) -> Generation {
        Self::for_age_on(age, date_utils::today())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn code_and_description() {
        assert_eq!(Generation::BabyBoomers.code(), 3);
        assert_eq!(Generation::Beta.code(), 8);
        assert_eq!(Generation::GenX.description(), "Gen X");
    }

    #[test]
    fn for_birth_date_boundaries() {
        let d = |y: i32| NaiveDate::from_ymd_opt(y, 6, 15).unwrap();
        assert_eq!(Generation::for_birth_date(d(1945)), Generation::Silent);
        assert_eq!(Generation::for_birth_date(d(1946)), Generation::BabyBoomers);
        assert_eq!(Generation::for_birth_date(d(1964)), Generation::BabyBoomers);
        assert_eq!(Generation::for_birth_date(d(1965)), Generation::GenX);
        assert_eq!(Generation::for_birth_date(d(1996)), Generation::Millennials);
        assert_eq!(Generation::for_birth_date(d(1997)), Generation::GenZ);
        assert_eq!(Generation::for_birth_date(d(2009)), Generation::GenZ);
        assert_eq!(Generation::for_birth_date(d(2010)), Generation::Alpha);
        assert_eq!(Generation::for_birth_date(d(2024)), Generation::Alpha);
        assert_eq!(Generation::for_birth_date(d(2025)), Generation::Beta);
        // Out of range.
        assert_eq!(Generation::for_birth_date(d(1870)), Generation::Unknown);
        assert_eq!(Generation::for_birth_date(d(2045)), Generation::Unknown);
    }

    #[test]
    fn for_age_uses_explicit_today() {
        let today = NaiveDate::from_ymd_opt(2026, 10, 10).unwrap();
        // 30 years old in 2026 → born 1996 → Millennials.
        assert_eq!(Generation::for_age_on(30, today), Generation::Millennials);
        // 45 years old in 2026 → born 1981 → Millennials.
        assert_eq!(Generation::for_age_on(45, today), Generation::Millennials);
    }
}
