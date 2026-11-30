//! `ParamsBag`, ported from spider6 `framework.ParamsBag`.
//!
//! A common trait to map `String -> Parameter` where the parameter is either a
//! form field or the contents of a JSON `JObject`. Implemented by `JObject`
//! and by the ported `Request`.

use chrono::{NaiveDate, NaiveDateTime, NaiveTime};
use rust_decimal::Decimal;

use crate::framework::date_utils;
use crate::framework::datetime_utils;
use crate::framework::json::JSon;
use crate::framework::stuff;
use crate::framework::time_utils;

pub trait ParamsBag {
    /// True if the bag contains the field.
    fn contains(&self, fld: &str) -> bool;

    /// Fetch `Option<String>`.
    fn opt_string(&self, tag_name: &str) -> Option<String>;

    /// Fetch `Option<i32>` — plain parse of the raw string (no trimming, no
    /// comma-stripping), mirroring `optInt`.
    fn opt_int(&self, tag_name: &str) -> Option<i32> {
        self.opt_string(tag_name).and_then(|s| s.parse().ok())
    }

    /// Fetch `Option<i64>`, mirroring `optLong`.
    fn opt_long(&self, tag_name: &str) -> Option<i64> {
        self.opt_string(tag_name).and_then(|s| s.parse().ok())
    }

    /// Fetch `Option<f64>` via `stuff::scan_opt_double` (trim + comma-strip),
    /// mirroring `optDouble`.
    fn opt_double(&self, tag_name: &str) -> Option<f64> {
        self.opt_string(tag_name)
            .and_then(|s| stuff::scan_opt_double(&s))
    }

    /// Fetch `Option<bool>` — "true"/"false" case-insensitive, mirroring
    /// `optBoolean` (`_.toBooleanOption`).
    fn opt_bool(&self, tag_name: &str) -> Option<bool> {
        self.opt_string(tag_name)
            .and_then(|s| match s.to_lowercase().as_str() {
                "true" => Some(true),
                "false" => Some(false),
                _ => None,
            })
    }

    /// Get string, returning `default` if not found.
    fn get_string(&self, tag_name: &str, default: &str) -> String {
        self.opt_string(tag_name)
            .unwrap_or_else(|| default.to_string())
    }

    /// Get int, returning `default` if not found / unparseable. Mirrors
    /// `getInt`.
    fn get_int(&self, tag_name: &str, default: i32) -> i32 {
        self.opt_int(tag_name).unwrap_or(default)
    }

    /// Get long, returning `default` if not found / unparseable. Mirrors
    /// `getLong`.
    fn get_long(&self, tag_name: &str, default: i64) -> i64 {
        self.opt_long(tag_name).unwrap_or(default)
    }

    /// Get double, returning `default` if not found / unparseable. Mirrors
    /// `getDouble`.
    fn get_double(&self, tag_name: &str, default: f64) -> f64 {
        self.opt_double(tag_name).unwrap_or(default)
    }

    /// Get bool, returning `default` if not found / unparseable. Mirrors
    /// `getBoolean`.
    fn get_bool(&self, tag_name: &str, default: bool) -> bool {
        self.opt_bool(tag_name).unwrap_or(default)
    }

    /// Parse a date; `None` on missing/invalid input. Mirrors `optDate`
    /// (`DateUtils.tryParse(getString(tagName))`).
    fn opt_date(&self, tag_name: &str) -> Option<NaiveDate> {
        date_utils::try_parse(&self.get_string(tag_name, "")).ok()
    }

    fn get_date(&self, tag_name: &str, default: NaiveDate) -> NaiveDate {
        self.opt_date(tag_name).unwrap_or(default)
    }

    /// Mirrors the source's `optBigDecimal(str) = Try(BigDecimal(str)).toOption`
    /// — note the source's `getBigDecimal` applies it to the *tag name*, not the
    /// stored value (a source quirk preserved here).
    fn opt_big_decimal(&self, str: &str) -> Option<Decimal> {
        str.parse::<Decimal>().ok()
    }

    fn get_big_decimal(&self, tag_name: &str, default: &Decimal) -> Decimal {
        self.opt_big_decimal(tag_name).unwrap_or(*default)
    }

    /// Mirrors `optDateTime` (`DateTimeUtils.tryParse(getString(tagName))`).
    fn opt_date_time(&self, tag_name: &str) -> Option<NaiveDateTime> {
        datetime_utils::try_parse(&self.get_string(tag_name, "")).ok()
    }

    fn get_date_time(&self, tag_name: &str, default: NaiveDateTime) -> NaiveDateTime {
        self.opt_date_time(tag_name).unwrap_or(default)
    }

    /// Mirrors `optTime` (`TimeUtils.tryParse(getString(tagName))`).
    fn opt_time(&self, tag_name: &str) -> Option<NaiveTime> {
        time_utils::try_parse(&self.get_string(tag_name, "")).ok()
    }

    fn get_time(&self, tag_name: &str, default: NaiveTime) -> NaiveTime {
        self.opt_time(tag_name).unwrap_or(default)
    }

    /// Parse a JSON value from the string value of the tag; `None` when the
    /// value is missing or unparseable. Mirrors `optJSon`.
    fn opt_js_on(&self, tag_name: &str) -> Option<JSon> {
        JSon::parse(&self.get_string(tag_name, "")).ok()
    }

    /// Mirrors `getJSon(tagName, default = JNull)`.
    fn get_js_on(&self, tag_name: &str) -> JSon {
        self.opt_js_on(tag_name).unwrap_or(JSon::Null)
    }
}
