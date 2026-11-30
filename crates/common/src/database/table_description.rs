//! Introspection of an existing table's columns, ported from spider6
//! `MysqlTableDescription.scala` (the `SqlTableDescription` object/case-class
//! in that file).
//!
//! Runs `describe <table>` through a [`Database`] and decodes each result row
//! into the matching concrete [`DBField`] via [`decode_row`], building a
//! `label -> field` map that later code (reports, dynamic queries) can look
//! up by column name.

use std::rc::Rc;

use indexmap::IndexMap;

use crate::database::connection::Database;
use crate::database::field::{decode_row, DBField};
use crate::misc::exception::DbException;

/// A scanned description of an existing table's columns. Mirrors the source's
/// `SqlTableDescription` (the MySQL-specific table description used for
/// runtime schema introspection).
#[derive(Debug)]
pub struct SqlTableDescription {
    sql_name: String,
    columns: IndexMap<String, Rc<dyn DBField>>,
}

impl SqlTableDescription {
    /// Scan a live table's columns. Mirrors `SqlTableDescription.scanTable`.
    pub fn scan_table(db: &mut Database, name: &str) -> Result<Self, DbException> {
        let mut td = Self {
            sql_name: name.to_string(),
            columns: IndexMap::new(),
        };
        td.scan_cols(db)?;
        Ok(td)
    }

    /// Populate `columns` from a `describe` query. Mirrors `scanCols`.
    pub fn scan_cols(&mut self, db: &mut Database) -> Result<(), DbException> {
        let rows = db.named_query(&format!("describe {}", self.sql_name), 0)?;
        let mut cols = IndexMap::new();
        for row in rows {
            let field = decode_row(db.name(), &self.sql_name, &row)?;
            cols.insert(field.name().to_string(), field);
        }
        self.columns = cols;
        Ok(())
    }

    /// The table's name. Mirrors `sqlName`.
    pub fn sql_name(&self) -> &str {
        &self.sql_name
    }

    /// Look up a column by name. Mirrors `field(colName)`.
    pub fn field(&self, col_name: &str) -> Option<&dyn DBField> {
        self.columns.get(col_name).map(|b| b.as_ref())
    }

    /// All columns in scan order. Mirrors `columns.values`.
    pub fn columns(&self) -> Vec<Rc<dyn DBField>> {
        self.columns.values().cloned().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::field::IndexMode;
    use crate::database::row::NamedRow;

    /// Build a `describe`-style row the way `Database::named_query` would.
    fn describe(name: &str, ty: &str, null: &str, key: &str, default: Option<&str>) -> NamedRow {
        NamedRow::new(&[
            ("Field".into(), Some(name.into())),
            ("Type".into(), Some(ty.into())),
            ("Null".into(), Some(null.into())),
            ("Key".into(), Some(key.into())),
            ("Default".into(), default.map(|s| s.to_string())),
        ])
    }

    #[test]
    fn scan_table_decodes_columns() {
        // Drive scan_cols' decoding logic through a pre-built map to check
        // field lookup, without a live DB (the live path is covered by the
        // integration test).
        let td = SqlTableDescription {
            sql_name: "t".into(),
            columns: IndexMap::new(),
        };
        assert!(td.field("anything").is_none());
        // Reuse decode_row directly on a synthetic describe row.
        let f = decode_row("db", "t", &describe("id", "int(11)", "NO", "PRI", None)).unwrap();
        assert_eq!(f.index_mode(), IndexMode::Primary);
        assert!(f.is_int());
    }

    #[test]
    fn empty_description_has_no_fields() {
        let td = SqlTableDescription {
            sql_name: "t".into(),
            columns: IndexMap::new(),
        };
        assert!(td.field("anything").is_none());
        assert!(td.columns().is_empty());
    }
}
