//! The `BIGINT`-typed integer column for the shop model (myshop-port
//! ticket 06). Spec §5 re-types the source's `numeric(20,0)` columns to
//! `BIGINT`; the ORM's integer pipeline (`Value::Int`, `i32`) is unchanged
//! — the framework's own `decode_row` maps a live MySQL `bigint` column
//! onto the int pipeline (`common::database::field::decode_row`), so this
//! field is the DDL-faithful half of that mapping: it emits `bigint` in
//! the generated `CREATE TABLE` while round-tripping through the same
//! `Value::Int` / `i32` value pipeline as [`common::database::field::IntField`].
//!
//! Where the source column is a plain `integer` (the `products.id`,
//! `store_products.product_id`, and `order_items.product_id` references),
//! the spec's typing table leaves it as `INT` and the stock `IntField` is
//! used instead.
//!
//! Provenance: the ORM's `IntField` (`common::database::field`), with the
//! DDL fragment re-typed per spec §5 (`numeric(20,0)` → `BIGINT`,
//! sequences → `AUTO_INCREMENT`).

use std::any::Any;
use std::fmt;

use common::database::field::{DBField, IndexMode};
use common::database::row::NamedRow;
use common::framework::json::JSon;
use common::framework::model::{Model, Value};
use common::framework::stuff::scan_int;
use common::framework::validation::Validation;
use common::misc::DbException;

/// A `BIGINT`-typed integer column on the ORM's `i32` int pipeline (see
/// the module docs).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BigIntField {
    name: String,
    index_mode: IndexMode,
    js_name: Option<String>,
    default: i32,
}

impl BigIntField {
    /// Build a `BIGINT` column. Mirrors `IntField::new`.
    pub fn new(name: impl Into<String>, index_mode: IndexMode) -> Self {
        Self {
            name: name.into(),
            index_mode,
            js_name: None,
            default: 0,
        }
    }

    /// Set the JSON field name. Mirrors `IntField::js_name`.
    pub fn js_name(mut self, js: Option<String>) -> Self {
        self.js_name = js;
        self
    }

    /// Set the column default. Mirrors `IntField::default`.
    pub fn default(mut self, d: i32) -> Self {
        self.default = d;
        self
    }
}

impl DBField for BigIntField {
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
            format!(
                "{} bigint {} primary key auto_increment",
                self.name, not_null
            )
        } else {
            format!("{} bigint {} default {}", self.name, not_null, self.default)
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

impl fmt::Display for BigIntField {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ddl_fragments_match_the_spec_bigint_typing() {
        // Byte-for-byte pin of the generated fragments (spec §5:
        // `numeric(20,0)` → `BIGINT`, sequences → `AUTO_INCREMENT`).
        assert_eq!(
            BigIntField::new("id", IndexMode::Primary).ddl(false),
            "id bigint  not null  primary key auto_increment"
        );
        assert_eq!(
            BigIntField::new("store_id", IndexMode::Multiple).ddl(false),
            "store_id bigint  not null  default 0"
        );
        assert_eq!(
            BigIntField::new("quantity", IndexMode::NotIndexed)
                .default(1)
                .ddl(false),
            "quantity bigint  not null  default 1"
        );
    }
}
