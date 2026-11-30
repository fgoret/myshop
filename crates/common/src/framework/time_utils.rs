//! Time utilities, ported from spider6 `framework.TimeUtils`.

use chrono::{Local, NaiveTime, Timelike};
use regex::Regex;

use crate::misc::SpiderException;

/// `00:00` sentinel. Mirrors `TimeUtils.midNight`.
pub const MID_NIGHT: NaiveTime = NaiveTime::from_hms_opt(0, 0, 0).unwrap();

/// `12:00` sentinel. Mirrors `TimeUtils.midday`.
pub const MID_DAY: NaiveTime = NaiveTime::from_hms_opt(12, 0, 0).unwrap();

/// Current local time. Mirrors `TimeUtils.now`.
pub fn now() -> NaiveTime {
    Local::now().time()
}

/// "HH:MM". Mirrors `TimeUtils.fmtMedium`.
pub fn fmt_medium(t: NaiveTime) -> String {
    format!("{:02}:{:02}", t.hour(), t.minute())
}

/// Mirrors `TimeUtils.fmtMedium(Option[Time], default)`.
pub fn fmt_medium_opt(t: Option<NaiveTime>, default: &str) -> String {
    t.map(fmt_medium).unwrap_or_else(|| default.to_string())
}

/// Parse "HH:MM:SS" or "HH:MM" (anchored, whole string) into a `NaiveTime`.
/// Out-of-range components fall back to `MID_DAY` (mirrors the Scala `.max`
/// fallback to `midday`); an unrecognised string errors. Mirrors
/// `TimeUtils.tryParse`.
pub fn try_parse(input: &str) -> Result<NaiveTime, SpiderException> {
    let re_sql = Regex::new(r"^(\d{2}):(\d{2}):(\d{2})$").unwrap();
    if let Some(c) = re_sql.captures(input) {
        let h: u32 = c[1].parse().unwrap();
        let mi: u32 = c[2].parse().unwrap();
        let sec: u32 = c[3].parse().unwrap();
        return if h < 24 && mi < 60 && sec < 60 {
            Ok(NaiveTime::from_hms_opt(h, mi, sec).unwrap())
        } else {
            Ok(MID_DAY)
        };
    }
    let re_min = Regex::new(r"^(\d{2}):(\d{2})$").unwrap();
    if let Some(c) = re_min.captures(input) {
        let h: u32 = c[1].parse().unwrap();
        let mi: u32 = c[2].parse().unwrap();
        return if h < 24 && mi < 60 {
            Ok(NaiveTime::from_hms_opt(h, mi, 0).unwrap())
        } else {
            Ok(MID_DAY)
        };
    }
    Err(SpiderException::new(format!(
        "Invalid time format: {input}"
    )))
}

/// Mirrors `TimeUtils.parse`: `try_parse`, else `default`.
pub fn parse(input: &str, default: NaiveTime) -> NaiveTime {
    try_parse(input).unwrap_or(default)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fmt_medium_hhmm() {
        let t = NaiveTime::from_hms_opt(9, 5, 0).unwrap();
        assert_eq!(fmt_medium(t), "09:05");
        let t2 = NaiveTime::from_hms_opt(23, 59, 1).unwrap();
        assert_eq!(fmt_medium(t2), "23:59");
    }

    #[test]
    fn fmt_medium_opt_falls_back() {
        assert_eq!(fmt_medium_opt(None, "-"), "-");
        assert_eq!(
            fmt_medium_opt(Some(NaiveTime::from_hms_opt(14, 30, 0).unwrap()), "-"),
            "14:30"
        );
    }

    #[test]
    fn parse_sql_time() {
        assert_eq!(
            try_parse("11:30:25").unwrap(),
            NaiveTime::from_hms_opt(11, 30, 25).unwrap()
        );
    }

    #[test]
    fn parse_minutes() {
        assert_eq!(
            try_parse("11:30").unwrap(),
            NaiveTime::from_hms_opt(11, 30, 0).unwrap()
        );
    }

    #[test]
    fn out_of_range_falls_back_to_midday() {
        assert_eq!(try_parse("25:30").unwrap(), MID_DAY);
        assert_eq!(try_parse("11:60").unwrap(), MID_DAY);
        assert_eq!(try_parse("11:30:60").unwrap(), MID_DAY);
    }

    #[test]
    fn invalid_format_errors() {
        assert!(try_parse("11:3").is_err());
        assert!(try_parse("11:30:25:9").is_err());
        assert!(try_parse("noon").is_err());
    }

    #[test]
    fn parse_uses_default_on_failure() {
        let default = NaiveTime::from_hms_opt(8, 0, 0).unwrap();
        assert_eq!(parse("garbage", default), default);
    }
}
