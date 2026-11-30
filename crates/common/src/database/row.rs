//! Query result rows, ported from spider6 `database.IndexedRow` and
//! `database.NamedRow`.
//!
//! Both rows buffer every column as an `Option<String>` (a `None` cell is a
//! SQL `NULL`) and offer typed accessors that parse / default on top of that
//! buffer, mirroring the source. `IndexedRow` addresses columns by 1-based
//! position; `NamedRow` addresses them by column label (the source relies on
//! callers aliasing every selected column with `as`).

use chrono::{NaiveDate, NaiveDateTime, NaiveTime};
use rust_decimal::Decimal;

use crate::framework::date_utils;
use crate::framework::datetime_utils;
use crate::framework::time_utils;
use crate::misc::exception::DbException;

/// A query result row addressed by 1-based column position.
/// Mirrors `database.IndexedRow`.
#[derive(Debug, Clone, PartialEq)]
pub struct IndexedRow {
    buffer: Vec<Option<String>>,
}

impl IndexedRow {
    /// Wrap a row of raw cell strings. A `None` cell is a SQL `NULL`.
    pub fn new(buffer: Vec<Option<String>>) -> Self {
        Self { buffer }
    }

    /// The raw cell at 1-based position `pos`, `None` when out of range or
    /// `NULL`. Mirrors `optString(pos)`.
    pub fn opt_string(&self, pos: usize) -> Option<&str> {
        self.buffer
            .get(pos.checked_sub(1)?)
            .and_then(|c| c.as_deref())
    }

    /// The cell at `pos` or `default`. Mirrors `getString(pos, default)`.
    pub fn get_string(&self, pos: usize, default: &str) -> String {
        self.opt_string(pos).unwrap_or(default).to_string()
    }

    /// Parse the cell at `pos` as an `i32`; `None` when `NULL` / unparsable.
    /// Mirrors `optInt(pos)`.
    pub fn opt_int(&self, pos: usize) -> Option<i32> {
        self.opt_string(pos).and_then(|s| s.parse::<i32>().ok())
    }

    /// `opt_int` or `default`. Mirrors `getInt(pos, default)`.
    pub fn get_int(&self, pos: usize, default: i32) -> i32 {
        self.opt_int(pos).unwrap_or(default)
    }

    /// `getInt(pos, 0) == 1`. Mirrors `getBoolean(pos)`.
    pub fn get_boolean(&self, pos: usize) -> bool {
        self.get_int(pos, 0) == 1
    }

    /// Parse the cell at `pos` as a `Decimal`; `None` when `NULL` / unparsable.
    /// Mirrors `getBigDecimal(pos, default)`'s underlying parse.
    pub fn opt_decimal(&self, pos: usize) -> Option<Decimal> {
        self.opt_string(pos).and_then(|s| s.parse::<Decimal>().ok())
    }

    /// `opt_decimal` or `default`. Mirrors `getBigDecimal(pos, default)`.
    pub fn get_decimal(&self, pos: usize, default: Decimal) -> Decimal {
        self.opt_decimal(pos).unwrap_or(default)
    }

    /// Parse the cell at `pos` with [`date_utils::try_parse`]. Mirrors
    /// `optDate(pos)`.
    pub fn opt_date(&self, pos: usize) -> Option<NaiveDate> {
        self.opt_string(pos)
            .and_then(|s| date_utils::try_parse(s).ok())
    }

    /// `opt_date` or `default`. Mirrors `getDate(pos, default)`.
    pub fn get_date(&self, pos: usize, default: NaiveDate) -> NaiveDate {
        self.opt_date(pos).unwrap_or(default)
    }

    /// Parse the cell at `pos` with [`datetime_utils::try_parse`]. Mirrors
    /// `optDateTime(pos)`.
    pub fn opt_datetime(&self, pos: usize) -> Option<NaiveDateTime> {
        self.opt_string(pos)
            .and_then(|s| datetime_utils::try_parse(s).ok())
    }

    /// `opt_datetime` or `default`. Mirrors `getDateTime(pos, default)`.
    pub fn get_datetime(&self, pos: usize, default: NaiveDateTime) -> NaiveDateTime {
        self.opt_datetime(pos).unwrap_or(default)
    }

    /// Parse the cell at `pos` as an `f32`. Mirrors `optFloat(pos)`.
    pub fn opt_float(&self, pos: usize) -> Option<f32> {
        self.opt_string(pos).and_then(|s| s.parse::<f32>().ok())
    }

    /// `opt_float` or `default`. Mirrors `getFloat(pos, default)`.
    pub fn get_float(&self, pos: usize, default: f32) -> f32 {
        self.opt_float(pos).unwrap_or(default)
    }

    /// Parse the cell at `pos` as an `f64`. Mirrors `optDouble(pos)`.
    pub fn opt_double(&self, pos: usize) -> Option<f64> {
        self.opt_string(pos).and_then(|s| s.parse::<f64>().ok())
    }

    /// `opt_double` or `default`. Mirrors `getDouble(pos, default)`.
    pub fn get_double(&self, pos: usize, default: f64) -> f64 {
        self.opt_double(pos).unwrap_or(default)
    }

    /// Number of buffered cells. Mirrors the source's implicit row width.
    pub fn len(&self) -> usize {
        self.buffer.len()
    }

    pub fn is_empty(&self) -> bool {
        self.buffer.is_empty()
    }
}

impl std::fmt::Display for IndexedRow {
    /// Mirrors the source `toString`: `IRow["v", NULL, ...]`, strings double
    /// quoted, `NULL` for missing cells.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let cells: Vec<String> = self
            .buffer
            .iter()
            .map(|c| match c {
                Some(s) => format!("\"{s}\""),
                None => "NULL".to_string(),
            })
            .collect();
        write!(f, "IRow[{}]", cells.join(", "))
    }
}

/// A query result row addressed by column label. Mirrors `database.NamedRow`.
#[derive(Debug, Clone, PartialEq)]
pub struct NamedRow {
    /// column label -> 0-based index. Mirrors the source `fields` map.
    fields: indexmap::IndexMap<String, usize>,
    buffer: Vec<Option<String>>,
}

impl NamedRow {
    /// Build from an ordered `(label, value)` cell list. Labels that repeat
    /// keep the *first* index, matching the source's `Map` (last-wins there is
    /// avoided by inserting labels in query order and keeping the first
    /// position, which is what JDBC column order provides).
    pub fn new(cells: &[(String, Option<String>)]) -> Self {
        let mut fields = indexmap::IndexMap::new();
        for (i, (label, _)) in cells.iter().enumerate() {
            fields.entry(label.clone()).or_insert(i);
        }
        let buffer = cells.iter().map(|(_, v)| v.clone()).collect();
        Self { fields, buffer }
    }

    fn idx(&self, name: &str) -> Result<usize, DbException> {
        self.fields.get(name).copied().ok_or_else(|| {
            let all: Vec<&str> = self.fields.keys().map(|s| s.as_str()).collect();
            DbException::new(format!(
                "Invalid field name: {name}.\nValid names: {}",
                all.join(", ")
            ))
        })
    }

    fn cell(&self, name: &str) -> Result<Option<&str>, DbException> {
        Ok(self.buffer.get(self.idx(name)?).and_then(|c| c.as_deref()))
    }

    pub fn opt_string(&self, name: &str) -> Result<Option<String>, DbException> {
        Ok(self.cell(name)?.map(|s| s.to_string()))
    }

    pub fn get_string(&self, name: &str) -> Result<String, DbException> {
        Ok(self.cell(name)?.unwrap_or("").to_string())
    }

    pub fn get_int(&self, name: &str) -> Result<i32, DbException> {
        Ok(self
            .cell(name)?
            .and_then(|s| s.parse::<i32>().ok())
            .unwrap_or(0))
    }

    pub fn get_float(&self, name: &str) -> Result<f32, DbException> {
        Ok(self.cell(name)?.and_then(|s| s.parse().ok()).unwrap_or(0.0))
    }

    pub fn get_double(&self, name: &str) -> Result<f64, DbException> {
        Ok(self.cell(name)?.and_then(|s| s.parse().ok()).unwrap_or(0.0))
    }

    pub fn opt_double(&self, name: &str) -> Result<Option<f64>, DbException> {
        Ok(self.cell(name)?.and_then(|s| s.parse().ok()))
    }

    pub fn get_boolean(&self, name: &str) -> Result<bool, DbException> {
        self.get_int(name).map(|i| i == 1)
    }

    pub fn get_decimal(&self, name: &str) -> Result<Decimal, DbException> {
        Ok(self
            .cell(name)?
            .and_then(|s| s.parse().ok())
            .unwrap_or(Decimal::ZERO))
    }

    pub fn opt_decimal(&self, name: &str) -> Result<Option<Decimal>, DbException> {
        Ok(self.cell(name)?.and_then(|s| s.parse().ok()))
    }

    pub fn opt_date(&self, name: &str) -> Result<Option<NaiveDate>, DbException> {
        Ok(self.cell(name)?.and_then(|s| date_utils::try_parse(s).ok()))
    }

    pub fn get_date(&self, name: &str) -> Result<NaiveDate, DbException> {
        self.opt_date(name).map(|d| d.unwrap_or(date_utils::ZERO))
    }

    pub fn opt_datetime(&self, name: &str) -> Result<Option<NaiveDateTime>, DbException> {
        Ok(self
            .cell(name)?
            .and_then(|s| datetime_utils::try_parse(s).ok()))
    }

    pub fn get_datetime(&self, name: &str) -> Result<NaiveDateTime, DbException> {
        self.opt_datetime(name)
            .map(|d| d.unwrap_or(datetime_utils::ZERO))
    }

    pub fn opt_time(&self, name: &str) -> Result<Option<NaiveTime>, DbException> {
        Ok(self.cell(name)?.and_then(|s| time_utils::try_parse(s).ok()))
    }

    pub fn get_time(&self, name: &str) -> Result<NaiveTime, DbException> {
        self.opt_time(name)
            .map(|d| d.unwrap_or(time_utils::MID_DAY))
    }

    /// The known column labels in query order.
    pub fn labels(&self) -> Vec<String> {
        self.fields.keys().cloned().collect()
    }

    /// The raw cells in column order (a `None` is a `NULL`).
    pub fn cells(&self) -> &[Option<String>] {
        &self.buffer
    }
}

impl std::fmt::Display for NamedRow {
    /// Mirrors the source `toString`: `[n='v', m='null', ...]`.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let items: Vec<String> = self
            .fields
            .iter()
            .map(|(n, i)| {
                let v = self
                    .buffer
                    .get(*i)
                    .and_then(|c| c.as_deref())
                    .unwrap_or("null");
                format!("{n}='{v}'")
            })
            .collect();
        write!(f, "[{}]", items.join(", "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(cells: &[Option<&str>]) -> IndexedRow {
        IndexedRow::new(cells.iter().map(|c| c.map(|s| s.to_string())).collect())
    }

    #[test]
    fn indexed_positional_accessors() {
        // positions: 1=42, 2=NULL, 3=12.5, 4=Y, 5=2018-04-10, 6=1
        let r = row(&[
            Some("42"),
            None,
            Some("12.5"),
            Some("Y"),
            Some("2018-04-10"),
            Some("1"),
        ]);
        assert_eq!(r.get_int(1, 0), 42);
        assert_eq!(r.opt_int(2), None);
        assert_eq!(r.get_int(2, 7), 7);
        assert_eq!(r.get_string(2, ""), "");
        assert!(!r.get_boolean(2)); // NULL -> 0 -> false
        assert_eq!(r.get_string(4, ""), "Y");
        // get_boolean parses an int, so "Y" is not boolean-true; "1" is.
        assert!(!r.get_boolean(4));
        assert!(r.get_boolean(6));
        assert_eq!(r.get_double(3, 0.0), 12.5);
        assert_eq!(
            r.get_decimal(3, Decimal::ZERO),
            "12.5".parse::<Decimal>().unwrap()
        );
        let d = NaiveDate::from_ymd_opt(2018, 4, 10).unwrap();
        assert_eq!(r.get_date(5, date_utils::ZERO), d);
        assert_eq!(r.opt_string(5), Some("2018-04-10"));
    }

    #[test]
    fn indexed_out_of_range_defaults() {
        let r = row(&[Some("1")]);
        assert_eq!(r.get_int(9, 3), 3);
        assert_eq!(r.get_string(9, "d"), "d");
        assert!(r.opt_string(9).is_none());
    }

    #[test]
    fn indexed_display_quotes_and_nulls() {
        let r = row(&[Some("a"), None]);
        assert_eq!(r.to_string(), "IRow[\"a\", NULL]");
    }

    #[test]
    fn named_accessors_by_label() {
        let n = NamedRow::new(&[
            ("id".into(), Some("5".into())),
            ("name".into(), Some("Bamboo".into())),
            ("price".into(), Some("12.50".into())),
            ("flag".into(), None),
        ]);
        assert_eq!(n.get_int("id").unwrap(), 5);
        assert_eq!(n.get_string("name").unwrap(), "Bamboo");
        assert_eq!(
            n.get_decimal("price").unwrap(),
            "12.50".parse::<Decimal>().unwrap()
        );
        assert!(!n.get_boolean("flag").unwrap());
        assert_eq!(n.get_string("flag").unwrap(), "");
    }

    #[test]
    fn named_invalid_field_errors_with_labels() {
        let n = NamedRow::new(&[("a".into(), Some("1".into()))]);
        let err = n.get_int("b").unwrap_err();
        assert!(err.msg.contains("Invalid field name: b"));
        assert!(err.msg.contains("a"));
    }

    #[test]
    fn named_display_lists_nulls() {
        let n = NamedRow::new(&[("a".into(), Some("x".into())), ("b".into(), None)]);
        assert_eq!(n.to_string(), "[a='x', b='null']");
    }
}
