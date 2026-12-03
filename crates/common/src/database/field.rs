//! Concrete `DBField` types and the `decode_row` factory, ported from spider6
//! `database.DBField`.
//!
//! The source is a `sealed abstract class DBField` with ~25 case-class
//! subclasses (one per column kind) plus a `decodeRow` factory that turns a
//! MySQL `describe` row into the matching field type. Rust models the sealed
//! hierarchy as the object-safe [`DBField`] trait; each subclass becomes a
//! concrete struct implementing the trait.
//!
//! Each field carries:
//! - `name` / `index_mode` / `nullable` / `js_name` — description;
//! - `populate` — SQL row → in-memory record (typed read via [`NamedRow`]);
//! - `extract` — in-memory record → SQL setter fragment (`name = value`);
//! - `ddl` — the `CREATE TABLE` column fragment (`in_memory` switches some
//!   column types to `char(255)`);
//! - `from_js` / `to_js` — `JObject` <-> record;
//! - `open_to_model` / `model_to_open` — string-form `OpenModel` <-> record,
//!   used by `Prototype::open2_db_model` / `db2_open_model`.
//!
//! Fidelity notes:
//! - `decode_row` reproduces the source's **match order and prefix regexes**
//!   verbatim. That means a MySQL `datetime` column type classifies under the
//!   `^date` arm and a `timestamp` column under `^time` — the same (quirky)
//!   behaviour the source has, preserved rather than "fixed".
//! - The source's `int usigned(N)` arm (a typo of `unsigned`) is reproduced so
//!   the same input strings classify the same way.
//! - `extract`/`to_js` downcast the record's [`Value`] and raise a
//!   [`DbException`] on a mismatch, mirroring the source's `asInstanceOf`
//!   throwing a `ClassCastException`.

use std::any::Any;
use std::fmt;
use std::rc::Rc;

use chrono::{NaiveDate, NaiveDateTime, NaiveTime};
use rust_decimal::prelude::ToPrimitive;
use rust_decimal::Decimal;

use crate::database::row::NamedRow;
use crate::framework::date_utils;
use crate::framework::datetime_utils;
use crate::framework::json::{double_to_string, float_to_string, JSon};
use crate::framework::model::{Model, Value};
use crate::framework::stuff::{
    bool2_yn, qs, scan_big_decimal, scan_int, scan_opt_big_decimal, yn2_bool,
};
use crate::framework::time_utils;
use crate::framework::validation::Validation;
use crate::misc::exception::DbException;

/// Index mode for a field. Mirrors `database.IndexMode` and its four objects.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum IndexMode {
    NotIndexed,
    Primary,
    Uniq,
    Multiple,
}

impl IndexMode {
    /// The source's `toString` code. Mirrors `IndexMode(code)`.
    pub fn code(&self) -> &'static str {
        match self {
            IndexMode::NotIndexed => "NotIndexed",
            IndexMode::Primary => "PrimaryIndex",
            IndexMode::Uniq => "UniqIndex",
            IndexMode::Multiple => "MultipleIndex",
        }
    }
}

impl fmt::Display for IndexMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.code())
    }
}

/// A database column description and its conversion behaviour. Mirrors
/// `sealed abstract class DBField`.
///
/// The trait is object-safe (no `Self` by value, no method generics). Concrete
/// field types live behind `Rc<dyn DBField>`: cloning is a cheap refcount
/// bump, so the sealed-hierarchy `clone` is not exposed through the vtable.
pub trait DBField: fmt::Debug + fmt::Display + 'static {
    /// The column name. Mirrors `DBField.name`.
    fn name(&self) -> &str;

    /// The index mode. Mirrors `DBField.indexMode` (default `NotIndexed`).
    fn index_mode(&self) -> IndexMode {
        IndexMode::NotIndexed
    }

    /// Whether the column is nullable. Mirrors `DBField.nullable`
    /// (default `false`).
    fn nullable(&self) -> bool {
        false
    }

    /// Optional JSON field name. Mirrors `DBField.jsName` (default `None`).
    fn js_name(&self) -> Option<&str> {
        None
    }

    /// The enclosing table name, set when attached to a table. Mirrors the
    /// `ContainedAttribute.containerName` the source mixes into `DBField`.
    fn container_name(&self) -> Option<&str> {
        None
    }

    /// True when the field is an integer (used to detect a numeric primary
    /// key in `save_record`). Mirrors the source's `case _: IntField` check.
    fn is_int(&self) -> bool {
        false
    }

    /// True when the field is a plain string. Mirrors the source's
    /// `case _: StringField` check: only string and int primary keys get a
    /// usable `primaryValue` (for the `WHERE` clause) in `saveRecord`.
    fn is_string(&self) -> bool {
        false
    }

    /// Move this field's data from a SQL row into a record. Mirrors
    /// `populate(rs, record)`.
    fn populate(&self, rs: &NamedRow, record: &mut dyn Model) -> Result<(), DbException>;

    /// The SQL setter fragment for this field's value in a record. Mirrors
    /// `extract(record)`.
    fn extract(&self, record: &dyn Model) -> Result<String, DbException>;

    /// The `CREATE TABLE` column fragment for this field. Mirrors `ddl`.
    fn ddl(&self, in_memory: bool) -> String;

    /// Pull this field's value out of a JSON object into a record. Mirrors
    /// `fromJS(js, record)` (no-op when the key is absent).
    #[allow(clippy::wrong_self_convention)] // faithful to the source's `fromJS` naming
    fn from_js(&self, _js: &JSon, _record: &mut dyn Model) {}

    /// This field's value in a record, as JSON. Mirrors `toJS(record)`.
    fn to_js(&self, record: &dyn Model) -> JSon;

    /// Convert a string-form open-model value into this field's typed value.
    /// Mirrors the per-type arm of `Prototype.open2DbModel`.
    fn open_to_model(&self, value: &str, record: &mut dyn Model, validation: &mut Validation);

    /// Convert this field's typed value back to its string form for an
    /// open model. Mirrors the per-type arm of `Prototype.db2OpenModel`.
    fn model_to_open(&self, value: &Value) -> String;

    /// Downcast hook used by [`fields_equal`] to compare two fields for
    /// structural identity. Mirrors the source's case-class `equals` on the
    /// sealed `DBField` hierarchy (used by `ModelChecker`, ticket 12).
    fn as_any(&self) -> &dyn Any;
}

// ---------------------------------------------------------------------------
// Small downcast helpers shared by the concrete impls
// ---------------------------------------------------------------------------

fn downcast_opt_string(v: &Value, field: &str) -> Result<Option<String>, DbException> {
    match v {
        Value::OptString(s) => Ok(s.clone()),
        Value::String(s) => Ok(Some(s.clone())),
        other => Err(DbException::new(format!(
            "field '{field}' expected an optional string, got {other:?}"
        ))),
    }
}

fn downcast_bool(v: &Value, field: &str) -> Result<bool, DbException> {
    match v {
        Value::Boolean(b) => Ok(*b),
        other => Err(DbException::new(format!(
            "field '{field}' expected a boolean, got {other:?}"
        ))),
    }
}

fn downcast_float(v: &Value, field: &str) -> Result<f32, DbException> {
    match v {
        Value::Float(f) => Ok(*f),
        other => Err(DbException::new(format!(
            "field '{field}' expected a float, got {other:?}"
        ))),
    }
}

fn downcast_opt_float(v: &Value, field: &str) -> Result<Option<f32>, DbException> {
    match v {
        Value::OptFloat(f) => Ok(*f),
        Value::Float(f) => Ok(Some(*f)),
        other => Err(DbException::new(format!(
            "field '{field}' expected an optional float, got {other:?}"
        ))),
    }
}

fn downcast_double(v: &Value, field: &str) -> Result<f64, DbException> {
    match v {
        Value::Double(d) => Ok(*d),
        other => Err(DbException::new(format!(
            "field '{field}' expected a double, got {other:?}"
        ))),
    }
}

fn downcast_opt_double(v: &Value, field: &str) -> Result<Option<f64>, DbException> {
    match v {
        Value::OptDouble(d) => Ok(*d),
        Value::Double(d) => Ok(Some(*d)),
        other => Err(DbException::new(format!(
            "field '{field}' expected an optional double, got {other:?}"
        ))),
    }
}

fn downcast_decimal(v: &Value, field: &str) -> Result<Decimal, DbException> {
    match v {
        Value::Decimal(d) => Ok(*d),
        other => Err(DbException::new(format!(
            "field '{field}' expected a decimal, got {other:?}"
        ))),
    }
}

fn downcast_opt_decimal(v: &Value, field: &str) -> Result<Option<Decimal>, DbException> {
    match v {
        Value::OptDecimal(d) => Ok(*d),
        Value::Decimal(d) => Ok(Some(*d)),
        other => Err(DbException::new(format!(
            "field '{field}' expected an optional decimal, got {other:?}"
        ))),
    }
}

fn downcast_date(v: &Value, field: &str) -> Result<NaiveDate, DbException> {
    match v {
        Value::Date(d) => Ok(*d),
        other => Err(DbException::new(format!(
            "field '{field}' expected a date, got {other:?}"
        ))),
    }
}

fn downcast_opt_date(v: &Value, field: &str) -> Result<Option<NaiveDate>, DbException> {
    match v {
        Value::OptDate(d) => Ok(*d),
        Value::Date(d) => Ok(Some(*d)),
        other => Err(DbException::new(format!(
            "field '{field}' expected an optional date, got {other:?}"
        ))),
    }
}

fn downcast_datetime(v: &Value, field: &str) -> Result<NaiveDateTime, DbException> {
    match v {
        Value::DateTime(dt) => Ok(*dt),
        other => Err(DbException::new(format!(
            "field '{field}' expected a datetime, got {other:?}"
        ))),
    }
}

fn downcast_opt_datetime(v: &Value, field: &str) -> Result<Option<NaiveDateTime>, DbException> {
    match v {
        Value::OptDateTime(dt) => Ok(*dt),
        Value::DateTime(dt) => Ok(Some(*dt)),
        other => Err(DbException::new(format!(
            "field '{field}' expected an optional datetime, got {other:?}"
        ))),
    }
}

fn downcast_time(v: &Value, field: &str) -> Result<NaiveTime, DbException> {
    match v {
        Value::Time(t) => Ok(*t),
        other => Err(DbException::new(format!(
            "field '{field}' expected a time, got {other:?}"
        ))),
    }
}

fn downcast_opt_time(v: &Value, field: &str) -> Result<Option<NaiveTime>, DbException> {
    match v {
        Value::OptTime(t) => Ok(*t),
        Value::Time(t) => Ok(Some(*t)),
        other => Err(DbException::new(format!(
            "field '{field}' expected an optional time, got {other:?}"
        ))),
    }
}

/// `from_js` for the plain-string family: set `name` from the JSON object when
/// present, else leave the record untouched.
fn string_from_js(js: &JSon, name: &str, record: &mut dyn Model) {
    if let JSon::Object(o) = js {
        if o.contains(name) {
            let v = o.get(name).map(|x| x.to_string()).unwrap_or_default();
            record.set_field(name, Value::String(v));
        }
    }
}

// ---------------------------------------------------------------------------
// String-like fields (text / blob / medium / long) — identical behaviour,
// different DDL keyword.
// ---------------------------------------------------------------------------

macro_rules! string_like_field {
    ($name:ident, $keyword:expr) => {
        #[derive(Debug, Clone, PartialEq, Eq)]
        pub struct $name {
            name: String,
        }

        impl $name {
            pub fn new(name: impl Into<String>) -> Self {
                Self { name: name.into() }
            }
        }

        impl DBField for $name {
            fn name(&self) -> &str {
                &self.name
            }
            fn as_any(&self) -> &dyn Any {
                self
            }
            fn populate(&self, rs: &NamedRow, record: &mut dyn Model) -> Result<(), DbException> {
                let v = rs.get_string(&self.name)?;
                record.set_field(&self.name, Value::String(v));
                Ok(())
            }
            fn extract(&self, record: &dyn Model) -> Result<String, DbException> {
                let v = record.get_field(&self.name).to_string();
                Ok(format!("{} = '{}'", self.name, qs(&v)))
            }
            fn ddl(&self, in_memory: bool) -> String {
                if in_memory {
                    format!("{} char(255) not null", self.name)
                } else {
                    format!("{} {} not null", self.name, $keyword)
                }
            }
            fn from_js(&self, js: &JSon, record: &mut dyn Model) {
                string_from_js(js, &self.name, record);
            }
            fn to_js(&self, record: &dyn Model) -> JSon {
                JSon::String(record.get_field(&self.name).to_string())
            }
            fn open_to_model(
                &self,
                value: &str,
                record: &mut dyn Model,
                _validation: &mut Validation,
            ) {
                record.set_field(&self.name, Value::String(value.to_string()));
            }
            fn model_to_open(&self, value: &Value) -> String {
                value.to_string()
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, "{}", self.name)
            }
        }
    };
}

string_like_field!(TextField, "text");
string_like_field!(BlobField, "blob");
string_like_field!(MediumBlobField, "mediumblob");
string_like_field!(MediumTextField, "mediumtext");
string_like_field!(LongBlobField, "longblob");
string_like_field!(LongTextField, "longtext");

// ---------------------------------------------------------------------------
// StringField
// ---------------------------------------------------------------------------

/// A fixed-size or `varchar` string column. Mirrors `case class StringField`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StringField {
    name: String,
    size: i32,
    varchar: bool,
    index_mode: IndexMode,
    default: Option<String>,
}

impl StringField {
    pub fn new(name: impl Into<String>, size: i32) -> Self {
        Self {
            name: name.into(),
            size,
            varchar: false,
            index_mode: IndexMode::NotIndexed,
            default: None,
        }
    }

    /// Set the index mode (builder-style). Mirrors the `indexMode` param.
    pub fn index_mode(mut self, mode: IndexMode) -> Self {
        self.index_mode = mode;
        self
    }

    /// Set the column default (builder-style). Mirrors the source
    /// `StringField` `default` param; when unset the DDL keeps the
    /// `default ''` behaviour.
    pub fn default(mut self, d: Option<String>) -> Self {
        self.default = d;
        self
    }

    /// Mark as `varchar` (else `char`). Mirrors the `varchar` param.
    pub fn varchar(mut self, v: bool) -> Self {
        self.varchar = v;
        self
    }
}

impl DBField for StringField {
    fn name(&self) -> &str {
        &self.name
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn index_mode(&self) -> IndexMode {
        self.index_mode
    }
    fn is_string(&self) -> bool {
        true
    }
    fn populate(&self, rs: &NamedRow, record: &mut dyn Model) -> Result<(), DbException> {
        let v = rs.get_string(&self.name)?.trim().to_string();
        record.set_field(&self.name, Value::String(v));
        Ok(())
    }
    fn extract(&self, record: &dyn Model) -> Result<String, DbException> {
        let v = record.get_field(&self.name).to_string();
        let v: String = v.chars().take(self.size as usize).collect();
        Ok(format!("{} = '{}'", self.name, qs(&v)))
    }
    fn ddl(&self, _in_memory: bool) -> String {
        let kind = if self.varchar { "varchar" } else { "char" };
        let df = match &self.default {
            Some(d) => format!("default '{}'", qs(d)),
            None => "default ''".to_string(),
        };
        if self.index_mode == IndexMode::Primary {
            format!(
                "{} {kind}({}) primary key not null {}",
                self.name, self.size, df
            )
        } else {
            format!("{} {kind}({}) not null {}", self.name, self.size, df)
        }
    }
    fn from_js(&self, js: &JSon, record: &mut dyn Model) {
        string_from_js(js, &self.name, record);
    }
    fn to_js(&self, record: &dyn Model) -> JSon {
        JSon::String(record.get_field(&self.name).to_string())
    }
    fn open_to_model(&self, value: &str, record: &mut dyn Model, _validation: &mut Validation) {
        record.set_field(&self.name, Value::String(value.trim().to_string()));
    }
    fn model_to_open(&self, value: &Value) -> String {
        value.to_string()
    }
}

impl fmt::Display for StringField {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.name)
    }
}

// ---------------------------------------------------------------------------
// OptStringField
// ---------------------------------------------------------------------------

/// A nullable string column. Mirrors `case class OptStringField`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OptStringField {
    name: String,
    size: i32,
    varchar: bool,
    index_mode: IndexMode,
    default: Option<String>,
}

impl OptStringField {
    pub fn new(name: impl Into<String>, size: i32) -> Self {
        Self {
            name: name.into(),
            size,
            varchar: false,
            index_mode: IndexMode::NotIndexed,
            default: None,
        }
    }
    pub fn index_mode(mut self, mode: IndexMode) -> Self {
        self.index_mode = mode;
        self
    }
    pub fn varchar(mut self, v: bool) -> Self {
        self.varchar = v;
        self
    }
    pub fn default(mut self, d: Option<String>) -> Self {
        self.default = d;
        self
    }
}

impl DBField for OptStringField {
    fn name(&self) -> &str {
        &self.name
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn index_mode(&self) -> IndexMode {
        self.index_mode
    }
    fn populate(&self, rs: &NamedRow, record: &mut dyn Model) -> Result<(), DbException> {
        record.set_field(&self.name, Value::OptString(rs.opt_string(&self.name)?));
        Ok(())
    }
    fn extract(&self, record: &dyn Model) -> Result<String, DbException> {
        let v = downcast_opt_string(&record.get_field(&self.name), &self.name)?;
        match v {
            None => Ok(format!("{} = null", self.name)),
            Some(s) => {
                let s: String = s.chars().take(self.size as usize).collect();
                Ok(format!("{} = '{}'", self.name, qs(&s)))
            }
        }
    }
    fn ddl(&self, _in_memory: bool) -> String {
        let kind = if self.varchar { "varchar" } else { "char" };
        if self.index_mode == IndexMode::Primary {
            format!(
                "{} {kind}({}) primary key not null default ''",
                self.name, self.size
            )
        } else {
            let df = match &self.default {
                None => "null".to_string(),
                Some(d) => format!("'{}'", qs(d)),
            };
            format!("{} {kind}({}) default {}", self.name, self.size, df)
        }
    }
    fn from_js(&self, js: &JSon, record: &mut dyn Model) {
        if let JSon::Object(o) = js {
            if o.contains(&self.name) {
                let v = match o.get(&self.name) {
                    Some(JSon::Null) | None => None,
                    Some(x) => Some(x.to_string()),
                };
                record.set_field(&self.name, Value::OptString(v));
            }
        }
    }
    fn to_js(&self, record: &dyn Model) -> JSon {
        match downcast_opt_string(&record.get_field(&self.name), &self.name) {
            Ok(Some(s)) => JSon::String(s),
            _ => JSon::Null,
        }
    }
    fn open_to_model(&self, value: &str, record: &mut dyn Model, _validation: &mut Validation) {
        let v = value.trim();
        record.set_field(
            &self.name,
            Value::OptString(if v.is_empty() {
                None
            } else {
                Some(v.to_string())
            }),
        );
    }
    fn model_to_open(&self, value: &Value) -> String {
        match value {
            Value::OptString(s) => s.clone().unwrap_or_default(),
            Value::String(s) => s.clone(),
            other => other.to_string(),
        }
    }
}

impl fmt::Display for OptStringField {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.name)
    }
}

// ---------------------------------------------------------------------------
// EnumField
// ---------------------------------------------------------------------------

/// An `enum(...)` column with a known value set. Mirrors `case class
/// EnumField`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnumField {
    name: String,
    values: Vec<String>,
    index_mode: IndexMode,
    default: Option<String>,
    container: Option<String>,
}

impl EnumField {
    pub fn new(name: impl Into<String>, values: Vec<String>) -> Self {
        Self {
            name: name.into(),
            values,
            index_mode: IndexMode::NotIndexed,
            default: None,
            container: None,
        }
    }
    pub fn index_mode(mut self, mode: IndexMode) -> Self {
        self.index_mode = mode;
        self
    }
    pub fn default(mut self, d: Option<String>) -> Self {
        self.default = d;
        self
    }
    /// Attach to a named container. Mirrors `ContainedAttribute.attachTo`.
    pub fn container(mut self, c: impl Into<String>) -> Self {
        self.container = Some(c.into());
        self
    }
    fn err(&self, value: &str) -> DbException {
        let tbl = self.container.as_deref().unwrap_or("???");
        DbException::new(format!(
            "Invalid value {value} for field {}, table {}\n   should be one of {}",
            self.name,
            tbl,
            self.values.join(", ")
        ))
    }
}

impl DBField for EnumField {
    fn name(&self) -> &str {
        &self.name
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn index_mode(&self) -> IndexMode {
        self.index_mode
    }
    fn container_name(&self) -> Option<&str> {
        self.container.as_deref()
    }
    fn populate(&self, rs: &NamedRow, record: &mut dyn Model) -> Result<(), DbException> {
        let v = rs.get_string(&self.name)?.trim().to_string();
        if self.values.iter().any(|x| x == &v) {
            record.set_field(&self.name, Value::String(v));
            Ok(())
        } else {
            Err(self.err(&v))
        }
    }
    fn extract(&self, record: &dyn Model) -> Result<String, DbException> {
        let v = record.get_field(&self.name).to_string();
        if self.values.iter().any(|x| x == &v) {
            Ok(format!("{} = '{}'", self.name, qs(&v)))
        } else {
            Err(self.err(&v))
        }
    }
    fn ddl(&self, _in_memory: bool) -> String {
        let vl = self
            .values
            .iter()
            .map(|v| format!("'{v}'"))
            .collect::<Vec<_>>()
            .join(",");
        let df = self
            .default
            .as_ref()
            .map(|d| format!("default '{d}'"))
            .unwrap_or_default();
        format!("{} enum({vl}) not null {df}", self.name)
    }
    fn from_js(&self, js: &JSon, record: &mut dyn Model) {
        if let JSon::Object(o) = js {
            if o.contains(&self.name) {
                let v = o
                    .get(&self.name)
                    .map(|x| x.to_string())
                    .unwrap_or_default()
                    .trim()
                    .to_string();
                if self.values.iter().any(|x| x == &v) {
                    record.set_field(&self.name, Value::String(v));
                }
            }
        }
    }
    fn to_js(&self, record: &dyn Model) -> JSon {
        JSon::String(record.get_field(&self.name).to_string())
    }
    fn open_to_model(&self, value: &str, record: &mut dyn Model, validation: &mut Validation) {
        match self.values.iter().find(|v| v.eq_ignore_ascii_case(value)) {
            Some(target) => record.set_field(&self.name, Value::String(target.clone())),
            None => {
                validation.add_pair(&self.name, &format!("Invalid choice: {value}"));
            }
        }
    }
    fn model_to_open(&self, value: &Value) -> String {
        value.to_string()
    }
}

impl fmt::Display for EnumField {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.name)
    }
}

// ---------------------------------------------------------------------------
// IntField
// ---------------------------------------------------------------------------

/// An integer column; also the type used for auto-increment primary keys.
/// Mirrors `case class IntField`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IntField {
    name: String,
    index_mode: IndexMode,
    js_name: Option<String>,
    default: i32,
}

impl IntField {
    pub fn new(name: impl Into<String>, index_mode: IndexMode) -> Self {
        Self {
            name: name.into(),
            index_mode,
            js_name: None,
            default: 0,
        }
    }
    pub fn js_name(mut self, js: Option<String>) -> Self {
        self.js_name = js;
        self
    }
    pub fn default(mut self, d: i32) -> Self {
        self.default = d;
        self
    }
}

impl DBField for IntField {
    fn name(&self) -> &str {
        &self.name
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn index_mode(&self) -> IndexMode {
        self.index_mode
    }
    fn js_name(&self) -> Option<&str> {
        self.js_name.as_deref()
    }
    fn is_int(&self) -> bool {
        true
    }
    fn populate(&self, rs: &NamedRow, record: &mut dyn Model) -> Result<(), DbException> {
        record.set_field(&self.name, Value::Int(rs.get_int(&self.name)?));
        Ok(())
    }
    fn extract(&self, record: &dyn Model) -> Result<String, DbException> {
        match record.get_field(&self.name) {
            Value::Boolean(b) => Ok(format!("{} = {b}", self.name)),
            Value::Int(i) => Ok(format!("{} = {i}", self.name)),
            other => Err(DbException::new(format!(
                "Int field '{}' don't have proper value: {other:?}",
                self.name
            ))),
        }
    }
    fn ddl(&self, _in_memory: bool) -> String {
        let not_null = if self.nullable() { "" } else { " not null " };
        if self.index_mode == IndexMode::Primary {
            format!("{} int {} primary key auto_increment", self.name, not_null)
        } else {
            format!("{} int {} default {}", self.name, not_null, self.default)
        }
    }
    fn from_js(&self, js: &JSon, record: &mut dyn Model) {
        let jsn = self.js_name.as_deref().unwrap_or(&self.name);
        if let JSon::Object(o) = js {
            if o.contains(jsn) {
                record.set_field(
                    &self.name,
                    Value::Int(o.get(jsn).map(|v| v.as_int()).unwrap_or(0)),
                );
            }
        }
    }
    fn to_js(&self, record: &dyn Model) -> JSon {
        match record.get_field(&self.name) {
            Value::Int(i) => JSon::Int(i),
            Value::Boolean(b) => JSon::Boolean(b),
            other => panic!(
                "Int field '{}' don't have proper value: {other:?}",
                self.name
            ),
        }
    }
    fn open_to_model(&self, value: &str, record: &mut dyn Model, _validation: &mut Validation) {
        record.set_field(&self.name, Value::Int(scan_int(value, self.default)));
    }
    fn model_to_open(&self, value: &Value) -> String {
        value.to_string()
    }
}

impl fmt::Display for IntField {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.name)
    }
}

// ---------------------------------------------------------------------------
// Float / Double fields
// ---------------------------------------------------------------------------

/// A non-nullable `float` column. Mirrors `case class FloatField`.
#[derive(Debug, Clone, PartialEq)]
pub struct FloatField {
    name: String,
    default: f32,
}

impl FloatField {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            default: 0.0,
        }
    }
    pub fn default(mut self, d: f32) -> Self {
        self.default = d;
        self
    }
}

impl DBField for FloatField {
    fn name(&self) -> &str {
        &self.name
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn populate(&self, rs: &NamedRow, record: &mut dyn Model) -> Result<(), DbException> {
        record.set_field(&self.name, Value::Float(rs.get_float(&self.name)?));
        Ok(())
    }
    fn extract(&self, record: &dyn Model) -> Result<String, DbException> {
        let v = downcast_float(&record.get_field(&self.name), &self.name)?;
        Ok(format!("{} = {}", self.name, float_to_string(v)))
    }
    fn ddl(&self, _in_memory: bool) -> String {
        format!(
            "{} float not null default {}",
            self.name,
            float_to_string(self.default)
        )
    }
    fn from_js(&self, js: &JSon, record: &mut dyn Model) {
        if let JSon::Object(o) = js {
            if o.contains(&self.name) {
                record.set_field(
                    &self.name,
                    Value::Float(
                        o.get(&self.name)
                            .map(|v| v.as_double() as f32)
                            .unwrap_or(0.0),
                    ),
                );
            }
        }
    }
    fn to_js(&self, record: &dyn Model) -> JSon {
        JSon::Double(
            downcast_float(&record.get_field(&self.name), &self.name)
                .map(|f| f as f64)
                .unwrap_or(0.0),
        )
    }
    fn open_to_model(&self, value: &str, record: &mut dyn Model, _validation: &mut Validation) {
        let f = value.trim().parse::<f32>().ok().unwrap_or(self.default);
        record.set_field(&self.name, Value::Float(f));
    }
    fn model_to_open(&self, value: &Value) -> String {
        value.to_string()
    }
}

impl fmt::Display for FloatField {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.name)
    }
}

/// A nullable `float` column. Mirrors `case class OptFloatField`.
#[derive(Debug, Clone, PartialEq)]
pub struct OptFloatField {
    name: String,
    default: Option<f32>,
}

impl OptFloatField {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            default: None,
        }
    }
}

impl DBField for OptFloatField {
    fn name(&self) -> &str {
        &self.name
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn populate(&self, rs: &NamedRow, record: &mut dyn Model) -> Result<(), DbException> {
        record.set_field(
            &self.name,
            Value::OptFloat(rs.opt_double(&self.name)?.map(|d| d as f32)),
        );
        Ok(())
    }
    fn extract(&self, record: &dyn Model) -> Result<String, DbException> {
        let v = downcast_opt_float(&record.get_field(&self.name), &self.name)?;
        match v {
            None => Ok(format!("{} = null", self.name)),
            Some(f) => Ok(format!("{} = {}", self.name, float_to_string(f))),
        }
    }
    fn ddl(&self, _in_memory: bool) -> String {
        let v = self
            .default
            .map(float_to_string)
            .unwrap_or_else(|| "null".into());
        format!("{} float default {v}", self.name)
    }
    fn from_js(&self, js: &JSon, record: &mut dyn Model) {
        if let JSon::Object(o) = js {
            if o.contains(&self.name) {
                let v = match o.get(&self.name) {
                    Some(JSon::Null) | None => None,
                    Some(x) => Some(x.as_double() as f32),
                };
                record.set_field(&self.name, Value::OptFloat(v));
            }
        }
    }
    fn to_js(&self, record: &dyn Model) -> JSon {
        match downcast_opt_float(&record.get_field(&self.name), &self.name) {
            Ok(Some(f)) => JSon::Double(f as f64),
            _ => JSon::Null,
        }
    }
    fn open_to_model(&self, value: &str, record: &mut dyn Model, _validation: &mut Validation) {
        record.set_field(
            &self.name,
            Value::OptFloat(value.trim().parse::<f32>().ok()),
        );
    }
    fn model_to_open(&self, value: &Value) -> String {
        match value {
            Value::OptFloat(f) => f.map(float_to_string).unwrap_or_default(),
            Value::Float(f) => float_to_string(*f),
            other => other.to_string(),
        }
    }
}

impl fmt::Display for OptFloatField {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.name)
    }
}

/// A non-nullable `double` column. Mirrors `case class DoubleField`.
#[derive(Debug, Clone, PartialEq)]
pub struct DoubleField {
    name: String,
    default: f64,
}

impl DoubleField {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            default: 0.0,
        }
    }
    pub fn default(mut self, d: f64) -> Self {
        self.default = d;
        self
    }
}

impl DBField for DoubleField {
    fn name(&self) -> &str {
        &self.name
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn populate(&self, rs: &NamedRow, record: &mut dyn Model) -> Result<(), DbException> {
        record.set_field(&self.name, Value::Double(rs.get_double(&self.name)?));
        Ok(())
    }
    fn extract(&self, record: &dyn Model) -> Result<String, DbException> {
        let v = downcast_double(&record.get_field(&self.name), &self.name)?;
        Ok(format!("{} = {}", self.name, double_to_string(v)))
    }
    fn ddl(&self, _in_memory: bool) -> String {
        format!(
            "{} double not null default {}",
            self.name,
            double_to_string(self.default)
        )
    }
    fn from_js(&self, js: &JSon, record: &mut dyn Model) {
        if let JSon::Object(o) = js {
            if o.contains(&self.name) {
                record.set_field(
                    &self.name,
                    Value::Double(o.get(&self.name).map(|v| v.as_double()).unwrap_or(0.0)),
                );
            }
        }
    }
    fn to_js(&self, record: &dyn Model) -> JSon {
        JSon::Double(downcast_double(&record.get_field(&self.name), &self.name).unwrap_or(0.0))
    }
    fn open_to_model(&self, value: &str, record: &mut dyn Model, _validation: &mut Validation) {
        let d = value.trim().parse::<f64>().ok().unwrap_or(self.default);
        record.set_field(&self.name, Value::Double(d));
    }
    fn model_to_open(&self, value: &Value) -> String {
        value.to_string()
    }
}

impl fmt::Display for DoubleField {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.name)
    }
}

/// A nullable `double` column. Mirrors `case class OptDoubleField`.
#[derive(Debug, Clone, PartialEq)]
pub struct OptDoubleField {
    name: String,
    default: Option<f64>,
}

impl OptDoubleField {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            default: None,
        }
    }
}

impl DBField for OptDoubleField {
    fn name(&self) -> &str {
        &self.name
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn populate(&self, rs: &NamedRow, record: &mut dyn Model) -> Result<(), DbException> {
        record.set_field(&self.name, Value::OptDouble(rs.opt_double(&self.name)?));
        Ok(())
    }
    fn extract(&self, record: &dyn Model) -> Result<String, DbException> {
        let v = downcast_opt_double(&record.get_field(&self.name), &self.name)?;
        match v {
            None => Ok(format!("{} = null", self.name)),
            Some(d) => Ok(format!("{} = {}", self.name, double_to_string(d))),
        }
    }
    fn ddl(&self, _in_memory: bool) -> String {
        let v = self
            .default
            .map(double_to_string)
            .unwrap_or_else(|| "null".into());
        format!("{} double default {v}", self.name)
    }
    fn from_js(&self, js: &JSon, record: &mut dyn Model) {
        if let JSon::Object(o) = js {
            if o.contains(&self.name) {
                let v = match o.get(&self.name) {
                    Some(JSon::Null) | None => None,
                    Some(x) => Some(x.as_double()),
                };
                record.set_field(&self.name, Value::OptDouble(v));
            }
        }
    }
    fn to_js(&self, record: &dyn Model) -> JSon {
        match downcast_opt_double(&record.get_field(&self.name), &self.name) {
            Ok(Some(d)) => JSon::Double(d),
            _ => JSon::Null,
        }
    }
    fn open_to_model(&self, value: &str, record: &mut dyn Model, _validation: &mut Validation) {
        record.set_field(
            &self.name,
            Value::OptDouble(value.trim().parse::<f64>().ok()),
        );
    }
    fn model_to_open(&self, value: &Value) -> String {
        match value {
            Value::OptDouble(d) => d.map(double_to_string).unwrap_or_default(),
            Value::Double(d) => double_to_string(*d),
            other => other.to_string(),
        }
    }
}

impl fmt::Display for OptDoubleField {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.name)
    }
}

// ---------------------------------------------------------------------------
// Decimal fields
// ---------------------------------------------------------------------------

/// A non-nullable `decimal(p,s)` column. Mirrors `case class DecimalField`.
#[derive(Debug, Clone, PartialEq)]
pub struct DecimalField {
    name: String,
    size: i32,
    decimals: i32,
    default: Decimal,
}

impl DecimalField {
    pub fn new(name: impl Into<String>, size: i32, decimals: i32) -> Self {
        Self {
            name: name.into(),
            size,
            decimals,
            default: Decimal::ZERO,
        }
    }
    pub fn default(mut self, d: Decimal) -> Self {
        self.default = d;
        self
    }
}

impl DBField for DecimalField {
    fn name(&self) -> &str {
        &self.name
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn populate(&self, rs: &NamedRow, record: &mut dyn Model) -> Result<(), DbException> {
        record.set_field(&self.name, Value::Decimal(rs.get_decimal(&self.name)?));
        Ok(())
    }
    fn extract(&self, record: &dyn Model) -> Result<String, DbException> {
        let v = downcast_decimal(&record.get_field(&self.name), &self.name)?;
        Ok(format!("{} = '{v}'", self.name))
    }
    fn ddl(&self, _in_memory: bool) -> String {
        format!(
            "{} decimal({}, {}) not null default {}",
            self.name, self.size, self.decimals, self.default
        )
    }
    fn from_js(&self, js: &JSon, record: &mut dyn Model) {
        if let JSon::Object(o) = js {
            if o.contains(&self.name) {
                let d = o
                    .get(&self.name)
                    .map(|v| Decimal::try_from(v.as_double()).unwrap_or(Decimal::ZERO))
                    .unwrap_or(Decimal::ZERO)
                    .round_dp(self.decimals as u32);
                record.set_field(&self.name, Value::Decimal(d));
            }
        }
    }
    fn to_js(&self, record: &dyn Model) -> JSon {
        JSon::Double(
            downcast_decimal(&record.get_field(&self.name), &self.name)
                .ok()
                .and_then(|d| d.to_f64())
                .unwrap_or(0.0),
        )
    }
    fn open_to_model(&self, value: &str, record: &mut dyn Model, _validation: &mut Validation) {
        record.set_field(
            &self.name,
            Value::Decimal(scan_big_decimal(value, self.default)),
        );
    }
    fn model_to_open(&self, value: &Value) -> String {
        value.to_string()
    }
}

impl fmt::Display for DecimalField {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.name)
    }
}

/// A nullable `decimal(p,s)` column. Mirrors `case class OptDecimalField`.
#[derive(Debug, Clone, PartialEq)]
pub struct OptDecimalField {
    name: String,
    size: i32,
    decimals: i32,
    default: Option<Decimal>,
}

impl OptDecimalField {
    pub fn new(name: impl Into<String>, size: i32, decimals: i32) -> Self {
        Self {
            name: name.into(),
            size,
            decimals,
            default: None,
        }
    }

    pub fn default(mut self, d: Option<Decimal>) -> Self {
        self.default = d;
        self
    }
}

impl DBField for OptDecimalField {
    fn name(&self) -> &str {
        &self.name
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn populate(&self, rs: &NamedRow, record: &mut dyn Model) -> Result<(), DbException> {
        record.set_field(&self.name, Value::OptDecimal(rs.opt_decimal(&self.name)?));
        Ok(())
    }
    fn extract(&self, record: &dyn Model) -> Result<String, DbException> {
        let v = downcast_opt_decimal(&record.get_field(&self.name), &self.name)?;
        match v {
            None => Ok(format!("{} = null", self.name)),
            Some(d) => Ok(format!("{} = '{d}'", self.name)),
        }
    }
    fn ddl(&self, _in_memory: bool) -> String {
        let df = self
            .default
            .as_ref()
            .map(|v| format!(" default {v}"))
            .unwrap_or_else(|| " default null".into());
        format!(
            "{} decimal({}, {}){}",
            self.name, self.size, self.decimals, df
        )
    }
    fn from_js(&self, js: &JSon, record: &mut dyn Model) {
        if let JSon::Object(o) = js {
            if o.contains(&self.name) {
                let v = match o.get(&self.name) {
                    Some(JSon::Null) | None => None,
                    Some(x) => Some(
                        Decimal::try_from(x.as_double())
                            .unwrap_or(Decimal::ZERO)
                            .round_dp(self.decimals as u32),
                    ),
                };
                record.set_field(&self.name, Value::OptDecimal(v));
            }
        }
    }
    fn to_js(&self, record: &dyn Model) -> JSon {
        match downcast_opt_decimal(&record.get_field(&self.name), &self.name) {
            Ok(Some(d)) => JSon::Double(d.to_f64().unwrap_or(0.0)),
            _ => JSon::Null,
        }
    }
    fn open_to_model(&self, value: &str, record: &mut dyn Model, _validation: &mut Validation) {
        if value.trim().is_empty() {
            record.set_field(&self.name, Value::OptDecimal(None));
        } else {
            let d = scan_opt_big_decimal(value).unwrap_or(Decimal::ZERO);
            record.set_field(&self.name, Value::OptDecimal(Some(d)));
        }
    }
    fn model_to_open(&self, value: &Value) -> String {
        match value {
            Value::OptDecimal(d) => d.map(|d| d.to_string()).unwrap_or_default(),
            Value::Decimal(d) => d.to_string(),
            other => other.to_string(),
        }
    }
}

impl fmt::Display for OptDecimalField {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.name)
    }
}

// ---------------------------------------------------------------------------
// Boolean fields
// ---------------------------------------------------------------------------

/// A `boolean` / `tinyint` column. Mirrors `case class BooleanField`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BooleanField {
    name: String,
    index_mode: IndexMode,
    default: bool,
}

impl BooleanField {
    pub fn new(name: impl Into<String>, index_mode: IndexMode) -> Self {
        Self {
            name: name.into(),
            index_mode,
            default: false,
        }
    }
    pub fn default(mut self, d: bool) -> Self {
        self.default = d;
        self
    }
}

impl DBField for BooleanField {
    fn name(&self) -> &str {
        &self.name
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn index_mode(&self) -> IndexMode {
        self.index_mode
    }
    fn populate(&self, rs: &NamedRow, record: &mut dyn Model) -> Result<(), DbException> {
        record.set_field(&self.name, Value::Boolean(rs.get_boolean(&self.name)?));
        Ok(())
    }
    fn extract(&self, record: &dyn Model) -> Result<String, DbException> {
        let v = downcast_bool(&record.get_field(&self.name), &self.name)?;
        Ok(format!(
            "{} = {}",
            self.name,
            if v { "true" } else { "false" }
        ))
    }
    fn ddl(&self, _in_memory: bool) -> String {
        let d = if self.default { "true" } else { "false" };
        format!("{} boolean not null default {d}", self.name)
    }
    fn from_js(&self, js: &JSon, record: &mut dyn Model) {
        if let JSon::Object(o) = js {
            if o.contains(&self.name) {
                record.set_field(
                    &self.name,
                    Value::Boolean(
                        o.get(&self.name)
                            .map(|v| matches!(v, JSon::Boolean(true)))
                            .unwrap_or(false),
                    ),
                );
            }
        }
    }
    fn to_js(&self, record: &dyn Model) -> JSon {
        JSon::Boolean(downcast_bool(&record.get_field(&self.name), &self.name).unwrap_or(false))
    }
    fn open_to_model(&self, value: &str, record: &mut dyn Model, _validation: &mut Validation) {
        record.set_field(
            &self.name,
            Value::Boolean(value.trim().to_lowercase() == "true"),
        );
    }
    fn model_to_open(&self, value: &Value) -> String {
        value.to_string()
    }
}

impl fmt::Display for BooleanField {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.name)
    }
}

/// An `enum('N','Y')` boolean column. Mirrors `case class YNBooleanField`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct YNBooleanField {
    name: String,
    default: bool,
}

impl YNBooleanField {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            default: false,
        }
    }
    pub fn default(mut self, d: bool) -> Self {
        self.default = d;
        self
    }
}

impl DBField for YNBooleanField {
    fn name(&self) -> &str {
        &self.name
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn populate(&self, rs: &NamedRow, record: &mut dyn Model) -> Result<(), DbException> {
        let v = yn2_bool(&rs.get_string(&self.name)?);
        record.set_field(&self.name, Value::Boolean(v));
        Ok(())
    }
    fn extract(&self, record: &dyn Model) -> Result<String, DbException> {
        let v = downcast_bool(&record.get_field(&self.name), &self.name)?;
        Ok(format!("{} = '{}'", self.name, bool2_yn(v)))
    }
    fn ddl(&self, _in_memory: bool) -> String {
        let df = bool2_yn(self.default);
        format!("{} enum('N', 'Y') not null default '{df}'", self.name)
    }
    fn from_js(&self, js: &JSon, record: &mut dyn Model) {
        if let JSon::Object(o) = js {
            if o.contains(&self.name) {
                record.set_field(
                    &self.name,
                    Value::Boolean(
                        o.get(&self.name)
                            .map(|v| matches!(v, JSon::Boolean(true)))
                            .unwrap_or(false),
                    ),
                );
            }
        }
    }
    fn to_js(&self, record: &dyn Model) -> JSon {
        JSon::Boolean(downcast_bool(&record.get_field(&self.name), &self.name).unwrap_or(false))
    }
    fn open_to_model(&self, value: &str, record: &mut dyn Model, _validation: &mut Validation) {
        record.set_field(
            &self.name,
            Value::Boolean(value.trim().to_lowercase() == "y"),
        );
    }
    fn model_to_open(&self, value: &Value) -> String {
        match value {
            Value::Boolean(b) => bool2_yn(*b).to_lowercase(),
            other => other.to_string(),
        }
    }
}

impl fmt::Display for YNBooleanField {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.name)
    }
}

// ---------------------------------------------------------------------------
// Date / DateTime / Time fields
// ---------------------------------------------------------------------------

/// A non-nullable `date` column. Mirrors `case class DateField`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DateField {
    name: String,
    index_mode: IndexMode,
    js_name: Option<String>,
}

impl DateField {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            index_mode: IndexMode::NotIndexed,
            js_name: None,
        }
    }
    pub fn index_mode(mut self, m: IndexMode) -> Self {
        self.index_mode = m;
        self
    }
    pub fn js_name(mut self, js: Option<String>) -> Self {
        self.js_name = js;
        self
    }
}

impl DBField for DateField {
    fn name(&self) -> &str {
        &self.name
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn index_mode(&self) -> IndexMode {
        self.index_mode
    }
    fn js_name(&self) -> Option<&str> {
        self.js_name.as_deref()
    }
    fn populate(&self, rs: &NamedRow, record: &mut dyn Model) -> Result<(), DbException> {
        record.set_field(&self.name, Value::Date(rs.get_date(&self.name)?));
        Ok(())
    }
    fn extract(&self, record: &dyn Model) -> Result<String, DbException> {
        let v = downcast_date(&record.get_field(&self.name), &self.name)?;
        Ok(format!("{} = '{v}'", self.name))
    }
    fn ddl(&self, _in_memory: bool) -> String {
        format!("{} date not null default '1970-01-01'", self.name)
    }
    fn from_js(&self, js: &JSon, record: &mut dyn Model) {
        let jsn = self.js_name.as_deref().unwrap_or(&self.name);
        if let JSon::Object(o) = js {
            if o.contains(jsn) {
                let v = o
                    .get(jsn)
                    .map(|x| date_utils::try_parse(&x.to_string()).unwrap_or(date_utils::ZERO));
                record.set_field(&self.name, Value::Date(v.unwrap_or(date_utils::ZERO)));
            }
        }
    }
    fn to_js(&self, record: &dyn Model) -> JSon {
        JSon::String(
            downcast_date(&record.get_field(&self.name), &self.name)
                .map(|d| d.to_string())
                .unwrap_or_default(),
        )
    }
    fn open_to_model(&self, value: &str, record: &mut dyn Model, validation: &mut Validation) {
        match date_utils::try_parse(value.trim()) {
            Ok(d) => record.set_field(&self.name, Value::Date(d)),
            Err(_) => {
                validation.add_pair(&self.name, &format!("Invalid date format: {value}"));
            }
        }
    }
    fn model_to_open(&self, value: &Value) -> String {
        match value {
            Value::Date(d) => date_utils::fmt_medium_y4(*d),
            other => other.to_string(),
        }
    }
}

impl fmt::Display for DateField {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.name)
    }
}

/// A nullable `date` column. Mirrors `case class OptDateField`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OptDateField {
    name: String,
    index_mode: IndexMode,
}

impl OptDateField {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            index_mode: IndexMode::NotIndexed,
        }
    }
    pub fn index_mode(mut self, m: IndexMode) -> Self {
        self.index_mode = m;
        self
    }
}

impl DBField for OptDateField {
    fn name(&self) -> &str {
        &self.name
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn index_mode(&self) -> IndexMode {
        self.index_mode
    }
    fn populate(&self, rs: &NamedRow, record: &mut dyn Model) -> Result<(), DbException> {
        record.set_field(&self.name, Value::OptDate(rs.opt_date(&self.name)?));
        Ok(())
    }
    fn extract(&self, record: &dyn Model) -> Result<String, DbException> {
        let v = downcast_opt_date(&record.get_field(&self.name), &self.name)?;
        match v {
            None => Ok(format!("{} = null", self.name)),
            Some(d) => Ok(format!("{} = '{d}'", self.name)),
        }
    }
    fn ddl(&self, _in_memory: bool) -> String {
        format!("{} date", self.name)
    }
    fn from_js(&self, js: &JSon, record: &mut dyn Model) {
        if let JSon::Object(o) = js {
            if o.contains(&self.name) {
                let v = match o.get(&self.name) {
                    Some(JSon::Null) | None => None,
                    Some(x) => {
                        Some(date_utils::try_parse(&x.to_string()).unwrap_or(date_utils::ZERO))
                    }
                };
                record.set_field(&self.name, Value::OptDate(v));
            }
        }
    }
    fn to_js(&self, record: &dyn Model) -> JSon {
        match downcast_opt_date(&record.get_field(&self.name), &self.name) {
            Ok(Some(d)) => JSon::String(d.to_string()),
            _ => JSon::Null,
        }
    }
    fn open_to_model(&self, value: &str, record: &mut dyn Model, validation: &mut Validation) {
        if value.trim().is_empty() {
            record.set_field(&self.name, Value::OptDate(None));
        } else {
            match date_utils::try_parse(value.trim()) {
                Ok(d) => record.set_field(&self.name, Value::OptDate(Some(d))),
                Err(_) => {
                    record.set_field(&self.name, Value::OptDate(None));
                    validation.add_pair(&self.name, &format!("Invalid date format: {value}"));
                }
            }
        }
    }
    fn model_to_open(&self, value: &Value) -> String {
        match value {
            Value::OptDate(d) => d.map(date_utils::fmt_medium_y4).unwrap_or_default(),
            Value::Date(d) => date_utils::fmt_medium_y4(*d),
            other => other.to_string(),
        }
    }
}

impl fmt::Display for OptDateField {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.name)
    }
}

/// A `datetime` / `timestamp` column. Mirrors `case class DateTimeField`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DateTimeField {
    name: String,
    index_mode: IndexMode,
    js_name: Option<String>,
    time_stamp: bool,
}

impl DateTimeField {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            index_mode: IndexMode::NotIndexed,
            js_name: None,
            time_stamp: false,
        }
    }
    pub fn index_mode(mut self, m: IndexMode) -> Self {
        self.index_mode = m;
        self
    }
    pub fn js_name(mut self, js: Option<String>) -> Self {
        self.js_name = js;
        self
    }
    pub fn timestamp(mut self, ts: bool) -> Self {
        self.time_stamp = ts;
        self
    }
}

impl DBField for DateTimeField {
    fn name(&self) -> &str {
        &self.name
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn index_mode(&self) -> IndexMode {
        self.index_mode
    }
    fn js_name(&self) -> Option<&str> {
        self.js_name.as_deref()
    }
    fn populate(&self, rs: &NamedRow, record: &mut dyn Model) -> Result<(), DbException> {
        record.set_field(&self.name, Value::DateTime(rs.get_datetime(&self.name)?));
        Ok(())
    }
    fn extract(&self, record: &dyn Model) -> Result<String, DbException> {
        let v = downcast_datetime(&record.get_field(&self.name), &self.name)?;
        Ok(format!("{} = '{v}'", self.name))
    }
    fn ddl(&self, _in_memory: bool) -> String {
        let not_null = if self.nullable() { "" } else { " not null " };
        format!(
            "{} datetime {not_null}default '1970-01-01 00:00:00'",
            self.name
        )
    }
    fn from_js(&self, js: &JSon, record: &mut dyn Model) {
        let jsn = self.js_name.as_deref().unwrap_or(&self.name);
        if let JSon::Object(o) = js {
            if o.contains(jsn) {
                let v = o.get(jsn).map(|x| {
                    datetime_utils::try_parse(&x.to_string()).unwrap_or(datetime_utils::ZERO)
                });
                record.set_field(
                    &self.name,
                    Value::DateTime(v.unwrap_or(datetime_utils::ZERO)),
                );
            }
        }
    }
    fn to_js(&self, record: &dyn Model) -> JSon {
        JSon::String(
            downcast_datetime(&record.get_field(&self.name), &self.name)
                .map(|d| d.to_string())
                .unwrap_or_default(),
        )
    }
    fn open_to_model(&self, value: &str, record: &mut dyn Model, validation: &mut Validation) {
        match datetime_utils::try_parse(value.trim()) {
            Ok(d) => record.set_field(&self.name, Value::DateTime(d)),
            Err(_) => {
                validation.add_pair(&self.name, &format!("Invalid date / time format: {value}"));
            }
        }
    }
    fn model_to_open(&self, value: &Value) -> String {
        match value {
            Value::DateTime(d) => datetime_utils::fmt_medium_y4(*d),
            other => other.to_string(),
        }
    }
}

impl fmt::Display for DateTimeField {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.name)
    }
}

/// A nullable `datetime` / `timestamp` column. Mirrors `case class
/// OptDateTimeField`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OptDateTimeField {
    name: String,
    index_mode: IndexMode,
    js_name: Option<String>,
    time_stamp: bool,
}

impl OptDateTimeField {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            index_mode: IndexMode::NotIndexed,
            js_name: None,
            time_stamp: false,
        }
    }
    pub fn index_mode(mut self, m: IndexMode) -> Self {
        self.index_mode = m;
        self
    }
    pub fn js_name(mut self, js: Option<String>) -> Self {
        self.js_name = js;
        self
    }
    pub fn timestamp(mut self, ts: bool) -> Self {
        self.time_stamp = ts;
        self
    }
}

impl DBField for OptDateTimeField {
    fn name(&self) -> &str {
        &self.name
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn index_mode(&self) -> IndexMode {
        self.index_mode
    }
    fn js_name(&self) -> Option<&str> {
        self.js_name.as_deref()
    }
    fn populate(&self, rs: &NamedRow, record: &mut dyn Model) -> Result<(), DbException> {
        record.set_field(&self.name, Value::OptDateTime(rs.opt_datetime(&self.name)?));
        Ok(())
    }
    fn extract(&self, record: &dyn Model) -> Result<String, DbException> {
        let v = downcast_opt_datetime(&record.get_field(&self.name), &self.name)?;
        match v {
            None => Ok(format!("{} = null", self.name)),
            Some(d) => Ok(format!("{} = '{d}'", self.name)),
        }
    }
    fn ddl(&self, _in_memory: bool) -> String {
        if self.time_stamp {
            format!("{} timestamp", self.name)
        } else {
            format!("{} datetime", self.name)
        }
    }
    fn from_js(&self, js: &JSon, record: &mut dyn Model) {
        let jsn = self.js_name.as_deref().unwrap_or(&self.name);
        if let JSon::Object(o) = js {
            if o.contains(jsn) {
                let v = match o.get(jsn) {
                    Some(JSon::Null) | None => None,
                    Some(x) => Some(
                        datetime_utils::try_parse(&x.to_string()).unwrap_or(datetime_utils::ZERO),
                    ),
                };
                record.set_field(&self.name, Value::OptDateTime(v));
            }
        }
    }
    fn to_js(&self, record: &dyn Model) -> JSon {
        match downcast_opt_datetime(&record.get_field(&self.name), &self.name) {
            Ok(Some(d)) => JSon::String(d.to_string()),
            _ => JSon::Null,
        }
    }
    fn open_to_model(&self, value: &str, record: &mut dyn Model, validation: &mut Validation) {
        if value.trim().is_empty() {
            record.set_field(&self.name, Value::OptDateTime(None));
        } else {
            match datetime_utils::try_parse(value.trim()) {
                Ok(d) => record.set_field(&self.name, Value::OptDateTime(Some(d))),
                Err(_) => {
                    record.set_field(&self.name, Value::OptDateTime(None));
                    validation
                        .add_pair(&self.name, &format!("Invalid date / time format: {value}"));
                }
            }
        }
    }
    fn model_to_open(&self, value: &Value) -> String {
        match value {
            Value::OptDateTime(d) => d.map(datetime_utils::fmt_medium_y4).unwrap_or_default(),
            Value::DateTime(d) => datetime_utils::fmt_medium_y4(*d),
            other => other.to_string(),
        }
    }
}

impl fmt::Display for OptDateTimeField {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.name)
    }
}

/// A `time` or `char(8)`-stored time column. Mirrors `case class TimeField`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimeField {
    name: String,
    use_sql_time: bool,
    index_mode: IndexMode,
}

impl TimeField {
    pub fn new(name: impl Into<String>, use_sql_time: bool) -> Self {
        Self {
            name: name.into(),
            use_sql_time,
            index_mode: IndexMode::NotIndexed,
        }
    }
    pub fn index_mode(mut self, m: IndexMode) -> Self {
        self.index_mode = m;
        self
    }
}

impl DBField for TimeField {
    fn name(&self) -> &str {
        &self.name
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn index_mode(&self) -> IndexMode {
        self.index_mode
    }
    fn populate(&self, rs: &NamedRow, record: &mut dyn Model) -> Result<(), DbException> {
        let v = if self.use_sql_time {
            rs.get_time(&self.name)?
        } else {
            time_utils::parse(&rs.get_string(&self.name)?, time_utils::MID_DAY)
        };
        record.set_field(&self.name, Value::Time(v));
        Ok(())
    }
    fn extract(&self, record: &dyn Model) -> Result<String, DbException> {
        let v = downcast_time(&record.get_field(&self.name), &self.name)?;
        Ok(format!("{} = '{v}'", self.name))
    }
    fn ddl(&self, _in_memory: bool) -> String {
        if self.use_sql_time {
            format!("{} time not null default '00:00:00'", self.name)
        } else {
            format!("{} char(8) not null default '00:00:00'", self.name)
        }
    }
    fn from_js(&self, js: &JSon, record: &mut dyn Model) {
        if let JSon::Object(o) = js {
            if o.contains(&self.name) {
                let v = o
                    .get(&self.name)
                    .map(|x| time_utils::parse(&x.to_string(), time_utils::MID_DAY));
                record.set_field(&self.name, Value::Time(v.unwrap_or(time_utils::MID_DAY)));
            }
        }
    }
    fn to_js(&self, record: &dyn Model) -> JSon {
        JSon::String(
            downcast_time(&record.get_field(&self.name), &self.name)
                .map(|t| t.to_string())
                .unwrap_or_default(),
        )
    }
    fn open_to_model(&self, value: &str, record: &mut dyn Model, validation: &mut Validation) {
        match time_utils::try_parse(value.trim()) {
            Ok(t) => record.set_field(&self.name, Value::Time(t)),
            Err(_) => {
                validation.add_pair(&self.name, &format!("Invalid time format: {value}"));
            }
        }
    }
    fn model_to_open(&self, value: &Value) -> String {
        match value {
            Value::Time(t) => time_utils::fmt_medium(*t),
            other => other.to_string(),
        }
    }
}

impl fmt::Display for TimeField {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.name)
    }
}

/// A nullable `time` / `char(8)`-stored time column. Mirrors `case class
/// OptTimeField`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OptTimeField {
    name: String,
    use_sql_time: bool,
    index_mode: IndexMode,
}

impl OptTimeField {
    pub fn new(name: impl Into<String>, use_sql_time: bool) -> Self {
        Self {
            name: name.into(),
            use_sql_time,
            index_mode: IndexMode::NotIndexed,
        }
    }
    pub fn index_mode(mut self, m: IndexMode) -> Self {
        self.index_mode = m;
        self
    }
}

impl DBField for OptTimeField {
    fn name(&self) -> &str {
        &self.name
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn index_mode(&self) -> IndexMode {
        self.index_mode
    }
    fn populate(&self, rs: &NamedRow, record: &mut dyn Model) -> Result<(), DbException> {
        let v = if self.use_sql_time {
            rs.opt_time(&self.name)?
        } else {
            time_utils::try_parse(&rs.get_string(&self.name)?).ok()
        };
        record.set_field(&self.name, Value::OptTime(v));
        Ok(())
    }
    fn extract(&self, record: &dyn Model) -> Result<String, DbException> {
        let v = downcast_opt_time(&record.get_field(&self.name), &self.name)?;
        match v {
            None => Ok(format!("{} = ''", self.name)),
            Some(t) => Ok(format!("{} = '{t}'", self.name)),
        }
    }
    fn ddl(&self, _in_memory: bool) -> String {
        if self.use_sql_time {
            format!("{} time ", self.name)
        } else {
            format!("{} char(8) default ''", self.name)
        }
    }
    fn from_js(&self, js: &JSon, record: &mut dyn Model) {
        if let JSon::Object(o) = js {
            if o.contains(&self.name) {
                let v = match o.get(&self.name) {
                    Some(JSon::Null) | None => None,
                    Some(x) => Some(time_utils::parse(&x.to_string(), time_utils::MID_DAY)),
                };
                record.set_field(&self.name, Value::OptTime(v));
            }
        }
    }
    fn to_js(&self, record: &dyn Model) -> JSon {
        match downcast_opt_time(&record.get_field(&self.name), &self.name) {
            Ok(Some(t)) => JSon::String(t.to_string()),
            _ => JSon::Null,
        }
    }
    fn open_to_model(&self, value: &str, record: &mut dyn Model, validation: &mut Validation) {
        if value.trim().is_empty() {
            record.set_field(&self.name, Value::OptTime(None));
        } else {
            match time_utils::try_parse(value.trim()) {
                Ok(t) => record.set_field(&self.name, Value::OptTime(Some(t))),
                Err(_) => {
                    record.set_field(&self.name, Value::OptTime(None));
                    validation.add_pair(&self.name, &format!("Invalid time format: {value}"));
                }
            }
        }
    }
    fn model_to_open(&self, value: &Value) -> String {
        match value {
            Value::OptTime(t) => t.map(time_utils::fmt_medium).unwrap_or_default(),
            Value::Time(t) => time_utils::fmt_medium(*t),
            other => other.to_string(),
        }
    }
}

impl fmt::Display for OptTimeField {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.name)
    }
}

// ---------------------------------------------------------------------------
// JSonField
// ---------------------------------------------------------------------------

/// A JSON column. Mirrors `case class JSonField`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JSonField {
    name: String,
}

impl JSonField {
    pub fn new(name: impl Into<String>) -> Self {
        Self { name: name.into() }
    }
}

impl DBField for JSonField {
    fn name(&self) -> &str {
        &self.name
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn populate(&self, rs: &NamedRow, record: &mut dyn Model) -> Result<(), DbException> {
        let s = rs.get_string(&self.name)?;
        record.set_field(
            &self.name,
            Value::Json(JSon::parse(&s).unwrap_or(JSon::Null)),
        );
        Ok(())
    }
    fn extract(&self, record: &dyn Model) -> Result<String, DbException> {
        match record.get_field(&self.name) {
            Value::Json(js) => Ok(format!("{} = '{}'", self.name, qs(&js.to_string()))),
            other => Err(DbException::new(format!(
                "field '{}' expected JSON, got {other:?}",
                self.name
            ))),
        }
    }
    fn ddl(&self, _in_memory: bool) -> String {
        format!("{} json not null default ('null')", self.name)
    }
    fn from_js(&self, js: &JSon, record: &mut dyn Model) {
        if let JSon::Object(o) = js {
            if o.contains(&self.name) {
                record.set_field(
                    &self.name,
                    Value::Json(o.get(&self.name).cloned().unwrap_or(JSon::Null)),
                );
            }
        }
    }
    fn to_js(&self, record: &dyn Model) -> JSon {
        match record.get_field(&self.name) {
            Value::Json(js) => js,
            _ => JSon::Null,
        }
    }
    fn open_to_model(&self, value: &str, record: &mut dyn Model, _validation: &mut Validation) {
        record.set_field(&self.name, Value::String(value.to_string()));
    }
    fn model_to_open(&self, value: &Value) -> String {
        value.to_string()
    }
}

impl fmt::Display for JSonField {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.name)
    }
}

// ---------------------------------------------------------------------------
// decodeRow factory
// ---------------------------------------------------------------------------

/// The `decode_row` column-type patterns, compiled once for the process. The
/// source inlines `Regex` literals (which the Scala runtime caches); `LazyLock`
/// reproduces that so `decode_row` does not recompile a pattern per column.
mod decode_re {
    use std::sync::LazyLock;

    use regex::Regex;

    // Per-pattern statics, lazily compiled on first use.
    pub static INT_UNSIGNED: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^int usigned\((\d+)\)").unwrap());
    pub static INT_N: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^int\((\d+)\)").unwrap());
    pub static INT_UNSIGNED_D: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^int unsigned$").unwrap());
    pub static INT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^int$").unwrap());
    pub static BIGINT_UNSIGNED: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^bigint unsigned").unwrap());
    pub static BIGINT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^bigint").unwrap());
    pub static TINYINT1: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^tinyint\(1\)").unwrap());
    pub static FLOAT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^float").unwrap());
    pub static DOUBLE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^double").unwrap());
    pub static ENUM_YN: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^enum\('Y','N'\)").unwrap());
    pub static ENUM_NY: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^enum\('N','Y'\)").unwrap());
    pub static CHAR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^char\((\d+)\)").unwrap());
    pub static TEXT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^text").unwrap());
    pub static BLOB: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^blob").unwrap());
    pub static MEDIUMBLOB: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^mediumblob").unwrap());
    pub static MEDIUMTEXT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^mediumtext").unwrap());
    pub static LOGBLOB: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^longblob").unwrap());
    pub static LONGTEXT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^longtext").unwrap());
    pub static VARCHAR: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^varchar\((\d+)\)").unwrap());
    pub static ENUM: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^enum\(([^)]*)\)").unwrap());
    pub static DATE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^date").unwrap());
    pub static DATETIME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^datetime").unwrap());
    pub static TIME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^time").unwrap());
    pub static TIMESTAMP: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^timestamp").unwrap());
    pub static DECIMAL: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^decimal\((\d+),(\d+)\)").unwrap());
    pub static JSON: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^json").unwrap());
}

/// Build a `DBField` from a MySQL `describe` row. Mirrors `DBField.decodeRow`.
///
/// The column type string is matched against the source's regexes in the
/// source's order; see the module docs for the `datetime`/`timestamp` prefix
/// quirks this preserves.
pub fn decode_row(
    db_name: &str,
    tbl_name: &str,
    row: &NamedRow,
) -> Result<Rc<dyn DBField>, DbException> {
    use decode_re::*;
    let fname = row.get_string("Field")?;
    let ftype = row.get_string("Type")?;
    let default: Option<String> = row.opt_string("Default")?;
    let nullable = row.get_string("Null")? == "YES";
    let key = row.get_string("Key")?;

    let index_mode = match key.as_str() {
        "PRI" => IndexMode::Primary,
        "UNI" => IndexMode::Uniq,
        "MUL" => IndexMode::Multiple,
        "" => IndexMode::NotIndexed,
        x => {
            return Err(DbException::new(format!(
                "Unknown Key setting {x}, field: {fname}, tbl: {tbl_name}, db: {db_name}"
            )))
        }
    };

    // int unsigned (with digits) — the source's typo arm (`int usigned(N)`).
    if let Some(c) = INT_UNSIGNED.captures(&ftype) {
        let sz: i32 = c[1].parse().unwrap();
        let df = parse_opt_int(default.as_deref()).unwrap_or(0);
        return Ok(if sz > 1 {
            box_field(IntField::new(&fname, index_mode).default(df))
        } else {
            box_field(BooleanField::new(&fname, index_mode).default(df == 1))
        });
    }
    // int(N)
    if let Some(c) = INT_N.captures(&ftype) {
        let sz: i32 = c[1].parse().unwrap();
        let df = parse_opt_int(default.as_deref()).unwrap_or(0);
        return Ok(if sz > 1 {
            box_field(IntField::new(&fname, index_mode).default(df))
        } else {
            box_field(BooleanField::new(&fname, index_mode).default(df == 1))
        });
    }
    // int / int unsigned
    if INT_UNSIGNED_D.is_match(&ftype) || INT.is_match(&ftype) {
        let df = parse_opt_int(default.as_deref()).unwrap_or(0);
        return Ok(box_field(IntField::new(&fname, index_mode).default(df)));
    }
    // bigint / bigint unsigned
    if BIGINT_UNSIGNED.is_match(&ftype) || BIGINT.is_match(&ftype) {
        let df = parse_opt_int(default.as_deref()).unwrap_or(0);
        return Ok(box_field(IntField::new(&fname, index_mode).default(df)));
    }
    // tinyint(1) -> boolean
    if TINYINT1.is_match(&ftype) {
        let df = parse_opt_int(default.as_deref()).unwrap_or(0);
        return Ok(box_field(
            BooleanField::new(&fname, index_mode).default(df == 1),
        ));
    }
    // float
    if FLOAT.is_match(&ftype) {
        return Ok(if nullable {
            box_field(OptFloatField::new(&fname))
        } else {
            box_field(FloatField::new(&fname))
        });
    }
    // double
    if DOUBLE.is_match(&ftype) {
        return Ok(if nullable {
            box_field(OptDoubleField::new(&fname))
        } else {
            box_field(DoubleField::new(&fname))
        });
    }
    // enum('Y','N') / enum('N','Y') -> YNBooleanField
    if ENUM_YN.is_match(&ftype) || ENUM_NY.is_match(&ftype) {
        let df = default
            .as_deref()
            .map(|c| c == "Y" || c == "y")
            .unwrap_or(false);
        return Ok(box_field(YNBooleanField::new(&fname).default(df)));
    }
    // char(8) nullable -> OptTimeField (char(8) else string family)
    if let Some(c) = CHAR.captures(&ftype) {
        let size: i32 = c[1].parse().unwrap();
        if size == 8 && nullable {
            return Ok(box_field(
                OptTimeField::new(&fname, false).index_mode(index_mode),
            ));
        }
        if nullable {
            return Ok(box_field(
                OptStringField::new(&fname, size)
                    .index_mode(index_mode)
                    .default(default),
            ));
        }
        return Ok(box_field(
            StringField::new(&fname, size).index_mode(index_mode),
        ));
    }
    // text
    if TEXT.is_match(&ftype) {
        return Ok(box_field(TextField::new(&fname)));
    }
    // blob
    if BLOB.is_match(&ftype) {
        return Ok(box_field(BlobField::new(&fname)));
    }
    // mediumblob
    if MEDIUMBLOB.is_match(&ftype) {
        return Ok(box_field(MediumBlobField::new(&fname)));
    }
    // mediumtext
    if MEDIUMTEXT.is_match(&ftype) {
        return Ok(box_field(MediumTextField::new(&fname)));
    }
    // longblob
    if LOGBLOB.is_match(&ftype) {
        return Ok(box_field(LongBlobField::new(&fname)));
    }
    // longtext
    if LONGTEXT.is_match(&ftype) {
        return Ok(box_field(LongTextField::new(&fname)));
    }
    // varchar(N)
    if let Some(c) = VARCHAR.captures(&ftype) {
        let size: i32 = c[1].parse().unwrap();
        return Ok(box_field(
            StringField::new(&fname, size)
                .varchar(true)
                .index_mode(index_mode),
        ));
    }
    // enum('a','b',...)
    if let Some(c) = ENUM.captures(&ftype) {
        let lst = c[1]
            .split(',')
            .map(|s| s.trim().trim_matches('\'').to_string())
            .collect();
        return Ok(box_field(EnumField::new(&fname, lst).default(default)));
    }
    // date
    if DATE.is_match(&ftype) {
        return Ok(if nullable {
            box_field(OptDateField::new(&fname).index_mode(index_mode))
        } else {
            box_field(DateField::new(&fname).index_mode(index_mode))
        });
    }
    // datetime (prefix-matches `^date`, so this arm is rarely reached — faithful)
    if DATETIME.is_match(&ftype) {
        return Ok(if nullable {
            box_field(OptDateTimeField::new(&fname).index_mode(index_mode))
        } else {
            box_field(DateTimeField::new(&fname).index_mode(index_mode))
        });
    }
    // time
    if TIME.is_match(&ftype) {
        return Ok(if nullable {
            box_field(OptTimeField::new(&fname, true).index_mode(index_mode))
        } else {
            box_field(TimeField::new(&fname, true).index_mode(index_mode))
        });
    }
    // timestamp (prefix-matches `^time`, so this arm is rarely reached — faithful)
    if TIMESTAMP.is_match(&ftype) {
        return Ok(if nullable {
            box_field(
                OptDateTimeField::new(&fname)
                    .index_mode(index_mode)
                    .timestamp(true),
            )
        } else {
            box_field(
                DateTimeField::new(&fname)
                    .index_mode(index_mode)
                    .timestamp(true),
            )
        });
    }
    // decimal(p,s)
    if let Some(c) = DECIMAL.captures(&ftype) {
        let size: i32 = c[1].parse().unwrap();
        let decimals: i32 = c[2].parse().unwrap();
        if nullable {
            let d = default.as_deref().and_then(|s| s.parse::<Decimal>().ok());
            return Ok(box_field(
                OptDecimalField::new(&fname, size, decimals).default(d),
            ));
        }
        let d = default
            .as_deref()
            .and_then(|s| s.parse::<Decimal>().ok())
            .unwrap_or(Decimal::ZERO);
        return Ok(box_field(
            DecimalField::new(&fname, size, decimals).default(d),
        ));
    }
    // json
    if JSON.is_match(&ftype) {
        return Ok(box_field(JSonField::new(&fname)));
    }
    Err(DbException::new(format!(
        "Unknown type: {ftype}, field: {fname}, tbl: {tbl_name}, db: {db_name}"
    )))
}

fn parse_opt_int(s: Option<&str>) -> Option<i32> {
    s.and_then(|s| s.trim().parse::<i32>().ok())
}

fn box_field<F: DBField + 'static>(f: F) -> Rc<dyn DBField> {
    Rc::new(f)
}

/// Structural equality for two column descriptions. Mirrors the source's
/// `DBField.equals` — the comparison the source's `ModelChecker.checkTable`
/// relies on to decide whether a declared model field matches its live SQL
/// column.
///
/// The source subclasses are Scala case classes whose default `equals` is
/// same-type + all-fields, but three override it with special semantics that
/// this function reproduces exactly (directional, like `a.equals(b)` in the
/// source):
/// - `EnumField` ignores `indexMode` and `container`, comparing only
///   `name`, `default` and the `values` list ("no good list comparison").
/// - `BooleanField` additionally matches an `IntField` of the same
///   `name`/`indexMode` whose integer `default` equals its boolean `default`
///   (`1`/`0`); the `IntField`'s `jsName` is not compared.
/// - `TimeField` with `useSqlTime = false` matches a `StringField` of
///   `size 8`, `varchar = false` and the same `name`/`indexMode`.
///
/// Every other field type falls back to same-concrete-type + full field
/// equality (the derived `PartialEq`).
pub fn fields_equal(a: &dyn DBField, b: &dyn DBField) -> bool {
    let (aa, ab) = (a.as_any(), b.as_any());

    // EnumField vs EnumField: ignore index_mode + container (source override).
    if let (Some(x), Some(y)) = (
        aa.downcast_ref::<EnumField>(),
        ab.downcast_ref::<EnumField>(),
    ) {
        return x.name == y.name && x.default == y.default && x.values == y.values;
    }
    // BooleanField: same-type compare, or cross-type against IntField.
    if let Some(x) = aa.downcast_ref::<BooleanField>() {
        if let Some(y) = ab.downcast_ref::<BooleanField>() {
            return x.name == y.name && x.index_mode == y.index_mode && x.default == y.default;
        }
        if let Some(y) = ab.downcast_ref::<IntField>() {
            let expected: i32 = if x.default { 1 } else { 0 };
            return y.name == x.name && y.index_mode == x.index_mode && y.default == expected;
        }
        return false;
    }
    // TimeField: useSqlTime -> full same-type compare; else equals a
    // StringField of size 8 (not varchar) sharing name/index_mode.
    if let Some(x) = aa.downcast_ref::<TimeField>() {
        if x.use_sql_time {
            return ab
                .downcast_ref::<TimeField>()
                .map(|y| {
                    y.name == x.name
                        && y.use_sql_time == x.use_sql_time
                        && y.index_mode == x.index_mode
                })
                .unwrap_or(false);
        }
        return ab
            .downcast_ref::<StringField>()
            .map(|y| y.name == x.name && y.size == 8 && !y.varchar && y.index_mode == x.index_mode)
            .unwrap_or(false);
    }
    // Default: same concrete type + full derived `PartialEq`.
    if aa.type_id() != ab.type_id() {
        return false;
    }
    macro_rules! cmp {
        ($t:ty) => {
            if let Some(x) = aa.downcast_ref::<$t>() {
                return x == ab.downcast_ref::<$t>().unwrap();
            }
        };
    }
    cmp!(TextField);
    cmp!(BlobField);
    cmp!(MediumBlobField);
    cmp!(MediumTextField);
    cmp!(LongBlobField);
    cmp!(LongTextField);
    cmp!(StringField);
    cmp!(OptStringField);
    cmp!(IntField);
    cmp!(FloatField);
    cmp!(OptFloatField);
    cmp!(DoubleField);
    cmp!(OptDoubleField);
    cmp!(DecimalField);
    cmp!(OptDecimalField);
    cmp!(YNBooleanField);
    cmp!(DateField);
    cmp!(OptDateField);
    cmp!(DateTimeField);
    cmp!(OptDateTimeField);
    cmp!(OptTimeField);
    cmp!(JSonField);
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn describe_row(fld: &str, ty: &str, nul: &str, key: &str, default: Option<&str>) -> NamedRow {
        let mut cells: Vec<(String, Option<String>)> = vec![
            ("Field".into(), Some(fld.into())),
            ("Type".into(), Some(ty.into())),
            ("Null".into(), Some(nul.into())),
            ("Key".into(), Some(key.into())),
        ];
        cells.push(("Default".into(), default.map(|s| s.to_string())));
        NamedRow::new(&cells)
    }

    #[test]
    fn index_mode_codes_match_source() {
        assert_eq!(IndexMode::NotIndexed.code(), "NotIndexed");
        assert_eq!(IndexMode::Primary.code(), "PrimaryIndex");
        assert_eq!(IndexMode::Uniq.code(), "UniqIndex");
        assert_eq!(IndexMode::Multiple.code(), "MultipleIndex");
    }

    #[test]
    fn decode_int_variants() {
        let f = decode_row("db", "t", &describe_row("a", "int(11)", "NO", "", None)).unwrap();
        assert!(f.as_ref().is_int());
        let f = decode_row("db", "t", &describe_row("a", "int", "NO", "", None)).unwrap();
        assert!(f.as_ref().is_int());
        let f = decode_row("db", "t", &describe_row("a", "bigint", "NO", "", None)).unwrap();
        assert!(f.as_ref().is_int());
        // int(1) -> boolean
        let f = decode_row("db", "t", &describe_row("a", "int(1)", "NO", "", None)).unwrap();
        assert!(!f.as_ref().is_int());
    }

    #[test]
    fn decode_string_variants() {
        let f = decode_row(
            "db",
            "t",
            &describe_row("a", "varchar(120)", "NO", "", None),
        )
        .unwrap();
        assert_eq!(f.ddl(false), "a varchar(120) not null default ''");
        // A nullable char of size != 8 is an OptStringField.
        let f = decode_row("db", "t", &describe_row("a", "char(20)", "YES", "", None)).unwrap();
        assert_eq!(f.ddl(false), "a char(20) default null");
        let f = decode_row("db", "t", &describe_row("a", "char(8)", "NO", "", None)).unwrap();
        assert_eq!(f.ddl(false), "a char(8) not null default ''");
        let f = decode_row("db", "t", &describe_row("a", "text", "NO", "", None)).unwrap();
        assert_eq!(f.ddl(false), "a text not null");
        // The source special-cases a nullable `char(8)` as a *time* field
        // (times stored in an 8-char column), not a string field.
        let f = decode_row("db", "t", &describe_row("a", "char(8)", "YES", "", None)).unwrap();
        assert_eq!(f.ddl(false), "a char(8) default ''");
    }

    #[test]
    fn decode_datetime_prefix_quirk() {
        // "datetime" matches the `^date` arm first -> a date field (faithful).
        let f = decode_row("db", "t", &describe_row("a", "datetime", "NO", "", None)).unwrap();
        assert_eq!(f.ddl(false), "a date not null default '1970-01-01'");
    }

    #[test]
    fn decode_decimal_and_enum() {
        let f = decode_row(
            "db",
            "t",
            &describe_row("a", "decimal(10,2)", "NO", "", Some("3.5")),
        )
        .unwrap();
        assert_eq!(f.ddl(false), "a decimal(10, 2) not null default 3.5");
        let f = decode_row(
            "db",
            "t",
            &describe_row("a", "enum('Y','N')", "NO", "", None),
        )
        .unwrap();
        assert!(f.ddl(false).contains("enum('N', 'Y')"));
        let f = decode_row(
            "db",
            "t",
            &describe_row("a", "enum('A','B','C')", "NO", "", None),
        )
        .unwrap();
        assert_eq!(f.ddl(false), "a enum('A','B','C') not null ");
    }

    #[test]
    fn decode_unknown_key_errors() {
        let err =
            decode_row("db", "t", &describe_row("a", "int", "NO", "WEIRD", None)).unwrap_err();
        assert!(err.msg.contains("Unknown Key setting WEIRD"));
    }

    #[test]
    fn decode_unknown_type_errors() {
        let err =
            decode_row("db", "t", &describe_row("a", "geometry", "NO", "", None)).unwrap_err();
        assert!(err.msg.contains("Unknown type: geometry"));
    }

    #[test]
    fn int_field_extract_and_ddl() {
        #[derive(Debug, Default)]
        struct M(i32);
        impl Model for M {
            fn get_field(&self, _n: &str) -> Value {
                Value::Int(self.0)
            }
            fn set_field(&mut self, _n: &str, v: Value) {
                self.0 = match v {
                    Value::Int(i) => i,
                    _ => 0,
                };
            }
            fn opt_field(&self, _n: &str) -> Option<Value> {
                Some(Value::Int(self.0))
            }
        }
        let f = IntField::new("id", IndexMode::Primary);
        let m = M(42);
        assert_eq!(f.extract(&m).unwrap(), "id = 42");
        // " not null " has a leading AND trailing space, so the joined string
        // carries double spaces (matches the source's format string verbatim).
        assert_eq!(f.ddl(false), "id int  not null  primary key auto_increment");
        let f = IntField::new("qty", IndexMode::NotIndexed).default(7);
        assert_eq!(f.ddl(false), "qty int  not null  default 7");
    }

    #[test]
    fn string_field_trims_and_caps_size() {
        #[derive(Debug, Default)]
        struct M(String);
        impl Model for M {
            fn get_field(&self, _n: &str) -> Value {
                Value::String(self.0.clone())
            }
            fn set_field(&mut self, _n: &str, v: Value) {
                self.0 = match v {
                    Value::String(s) => s,
                    _ => String::new(),
                };
            }
            fn opt_field(&self, _n: &str) -> Option<Value> {
                Some(Value::String(self.0.clone()))
            }
        }
        let f = StringField::new("name", 3);
        let m = M("  hello  ".into());
        // extract takes(3) of the RAW value (no trim at extract — trimming
        // happens on populate/fromJs): "  hello  ".take(3) == "  h".
        assert_eq!(f.extract(&m).unwrap(), "name = '  h'");
        assert_eq!(f.ddl(false), "name char(3) not null default ''");
        let f = StringField::new("name", 3).varchar(true);
        assert_eq!(f.ddl(false), "name varchar(3) not null default ''");
    }

    #[test]
    fn yn_boolean_round_trip() {
        let f = YNBooleanField::new("active").default(true);
        assert_eq!(f.ddl(false), "active enum('N', 'Y') not null default 'Y'");
        let mut validation = Validation::new();
        #[derive(Debug, Default)]
        struct M(bool);
        impl Model for M {
            fn get_field(&self, _n: &str) -> Value {
                Value::Boolean(self.0)
            }
            fn set_field(&mut self, _n: &str, v: Value) {
                self.0 = match v {
                    Value::Boolean(b) => b,
                    _ => false,
                };
            }
            fn opt_field(&self, _n: &str) -> Option<Value> {
                Some(Value::Boolean(self.0))
            }
        }
        let mut m = M(false);
        f.open_to_model("y", &mut m, &mut validation);
        assert!(m.0, "a 'y' input should set the flag true");
        assert_eq!(f.extract(&m).unwrap(), "active = 'Y'");
        assert_eq!(f.model_to_open(&Value::Boolean(true)), "y");
    }

    #[test]
    fn enum_open_to_model_validates_choice() {
        let f = EnumField::new("status", vec!["open".into(), "closed".into()]);
        let mut validation = Validation::new();
        #[derive(Debug, Default)]
        struct M(String);
        impl Model for M {
            fn get_field(&self, _n: &str) -> Value {
                Value::String(self.0.clone())
            }
            fn set_field(&mut self, _n: &str, v: Value) {
                self.0 = match v {
                    Value::String(s) => s,
                    _ => String::new(),
                };
            }
            fn opt_field(&self, _n: &str) -> Option<Value> {
                Some(Value::String(self.0.clone()))
            }
        }
        let mut m = M(String::new());
        f.open_to_model("OPEN", &mut m, &mut validation);
        assert_eq!(
            m.0, "open",
            "case-insensitive match sets the canonical value"
        );
        assert!(validation.is_empty());
        f.open_to_model("paused", &mut m, &mut validation);
        assert!(!validation.is_empty());
        assert_eq!(
            validation.message_for_field("status"),
            "Invalid choice: paused"
        );
    }

    #[test]
    fn fields_equal_default_same_type_partial_eq() {
        // Same type + identical params -> equal; differ in one param -> not.
        let a = StringField::new("name", 50);
        let b = StringField::new("name", 50);
        assert!(fields_equal(&a, &b));
        assert!(!fields_equal(
            &StringField::new("name", 50),
            &StringField::new("name", 100)
        ));
        // Different concrete types -> not equal.
        assert!(!fields_equal(
            &StringField::new("x", 8),
            &TextField::new("x")
        ));
    }

    #[test]
    fn fields_equal_enum_ignores_index_mode_and_container() {
        // Mirrors source: EnumField.equals ignores indexMode + container.
        let a = EnumField::new("status", vec!["a".into(), "b".into()])
            .index_mode(IndexMode::Uniq)
            .container("tbl")
            .default(Some("a".into()));
        let b = EnumField::new("status", vec!["a".into(), "b".into()]).default(Some("a".into()));
        assert!(fields_equal(&a, &b));
        // But values/default/name still matter.
        assert!(!fields_equal(
            &a,
            &EnumField::new("status", vec!["b".into(), "a".into()])
        ));
    }

    #[test]
    fn fields_equal_boolean_cross_matches_int() {
        // BooleanField(default=true) matches IntField(default=1) of same
        // name/index; IntField's jsName is not compared. Directional: the
        // BooleanField side drives the comparison.
        let b = BooleanField::new("flag", IndexMode::NotIndexed).default(true);
        let i = IntField::new("flag", IndexMode::NotIndexed).default(1);
        assert!(fields_equal(&b, &i));
        assert!(!fields_equal(
            &b,
            &IntField::new("flag", IndexMode::NotIndexed).default(0)
        ));
        // Two BooleanFields still compare all three params.
        assert!(!fields_equal(
            &b,
            &BooleanField::new("flag", IndexMode::NotIndexed).default(false)
        ));
    }

    #[test]
    fn fields_equal_time_char8_matches_string() {
        // TimeField(useSqlTime=false) equals a non-varchar StringField of size 8.
        let t = TimeField::new("t", false);
        let s = StringField::new("t", 8);
        assert!(fields_equal(&t, &s));
        assert!(!fields_equal(&t, &StringField::new("t", 8).varchar(true)));
        // useSqlTime=true falls back to full same-type compare.
        let ts = TimeField::new("t", true);
        assert!(fields_equal(&ts, &TimeField::new("t", true)));
        assert!(!fields_equal(&ts, &StringField::new("t", 8)));
    }

    #[test]
    fn opt_string_null_extract_populate_and_json() {
        #[derive(Debug, Default)]
        struct M(Option<String>);
        impl Model for M {
            fn get_field(&self, _n: &str) -> Value {
                Value::OptString(self.0.clone())
            }
            fn set_field(&mut self, _n: &str, v: Value) {
                self.0 = match v {
                    Value::OptString(s) => s,
                    _ => None,
                };
            }
            fn opt_field(&self, _n: &str) -> Option<Value> {
                Some(Value::OptString(self.0.clone()))
            }
        }
        let f = OptStringField::new("x", 50);
        // A NULL record value emits the `col = null` fragment (the `None` arm
        // no other extract test reaches — non-Opt fields cannot be null).
        assert_eq!(f.extract(&M(None)).unwrap(), "x = null");
        // The `Some` arm: `take(size)` of the RAW value (no trim), quoted.
        let f5 = OptStringField::new("x", 5);
        assert_eq!(
            f5.extract(&M(Some("  hello  ".into()))).unwrap(),
            "x = '  hel'"
        );

        // A NULL cell populates `OptString(None)`, a value populates `Some`.
        let mut m = M(Default::default());
        f.populate(&NamedRow::new(&[("x".into(), None)]), &mut m).unwrap();
        assert!(m.0.is_none());
        f.populate(
            &NamedRow::new(&[("x".into(), Some("abc".into()))]),
            &mut m,
        )
        .unwrap();
        assert_eq!(m.0, Some("abc".into()));

        // JSON null <-> None, JSON string <-> Some.
        let mut m = M(Default::default());
        f.from_js(&JSon::parse(r#"{"x": null}"#).unwrap(), &mut m);
        assert!(m.0.is_none());
        assert!(matches!(f.to_js(&m), JSon::Null));
        f.from_js(&JSon::parse(r#"{"x": "abc"}"#).unwrap(), &mut m);
        assert_eq!(m.0, Some("abc".into()));
        assert_eq!(f.to_js(&m), JSon::String("abc".into()));

        // An empty open-model value is NULL.
        let mut validation = Validation::new();
        let mut m = M(Default::default());
        f.open_to_model("", &mut m, &mut validation);
        assert!(m.0.is_none());
    }

    #[test]
    fn opt_double_null_extract() {
        #[derive(Debug, Default)]
        struct M(Option<f64>);
        impl Model for M {
            fn get_field(&self, _n: &str) -> Value {
                Value::OptDouble(self.0)
            }
            fn set_field(&mut self, _n: &str, v: Value) {
                self.0 = match v {
                    Value::OptDouble(d) => d,
                    _ => None,
                };
            }
            fn opt_field(&self, _n: &str) -> Option<Value> {
                Some(Value::OptDouble(self.0))
            }
        }
        let f = OptDoubleField::new("d");
        assert_eq!(f.extract(&M(None)).unwrap(), "d = null");
        assert_eq!(f.extract(&M(Some(3.5))).unwrap(), "d = 3.5");
        // Whole values keep the Scala-style decimal point (`double_to_string`).
        assert_eq!(f.extract(&M(Some(4.0))).unwrap(), "d = 4.0");
    }

    #[test]
    fn opt_datetime_null_extract() {
        #[derive(Debug, Default)]
        struct M(Option<NaiveDateTime>);
        impl Model for M {
            fn get_field(&self, _n: &str) -> Value {
                Value::OptDateTime(self.0)
            }
            fn set_field(&mut self, _n: &str, v: Value) {
                self.0 = match v {
                    Value::OptDateTime(d) => d,
                    _ => None,
                };
            }
            fn opt_field(&self, _n: &str) -> Option<Value> {
                Some(Value::OptDateTime(self.0))
            }
        }
        let f = OptDateTimeField::new("t");
        assert_eq!(f.extract(&M(None)).unwrap(), "t = null");
        let dt = datetime_utils::try_parse("2018-04-10 12:34:56").unwrap();
        assert_eq!(
            f.extract(&M(Some(dt))).unwrap(),
            "t = '2018-04-10 12:34:56'"
        );
    }
}
