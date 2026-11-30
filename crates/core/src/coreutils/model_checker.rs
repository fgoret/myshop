//! Model-vs-database checker, ported from spider6 `coreutils.ModelChecker`.
//!
//! `ModelChecker` diffs a module's declared model/view columns against the
//! tables that actually exist in a live database, reporting mismatches as
//! [`ModelError`]s. It is the schema-drift check that the source's
//! `checkdb` command runs per app/site (see spider6 `SKILL.md` §6).
//!
//! The source is a Scala `object` with two entry points (`checkFor`, private
//! `checkTable`) plus the `ErrorLevel` / `ModelError` types. This port keeps
//! that shape: [`ErrorLevel`] (the three severity objects with their ANSI
//! `paint`), [`ModelError`] (the reported mismatch, `Display` mirroring the
//! source `toString`), and the free [`check_for`] function.
//!
//! `check_for` opens its connection through `DbConfiguration::with_site`, so
//! the DB is closed on every exit path (the source's `try/finally`). The
//! field-by-field comparison goes through [`fields_equal`] — the ported
//! `database.DBField` structural equality that mirrors the source's
//! case-class `equals`.
//!
//! Provenance: spider6 `core/src/main/scala/coreutils/ModelChecker.scala`.

use std::collections::HashSet;
use std::fmt;
use std::io::Write;
use std::rc::Rc;

use common::database::field::DBField;
use common::database::fields_equal;
use common::database::{AnyTable, Database, SqlTableDescription};
use common::framework::Prototype;
use common::misc::exception::DbException;
use common::misc::{bold, green, red, yellow};

use crate::coreutils::db_configuration::DbConfiguration;

/// Severity of a model/database mismatch. Mirrors the source
/// `sealed abstract class ErrorLevel` + its three objects.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ErrorLevel {
    /// A blocking mismatch (e.g. no table, field type drift). Mirrors `Fatal`.
    Fatal,
    /// A soft mismatch (e.g. an extra SQL column with no model field).
    /// Mirrors `Warning`.
    Warning,
    /// An informational "clean" line. Mirrors `Message`.
    Message,
}

impl ErrorLevel {
    /// Render `msg` in this level's ANSI color. Mirrors `paint`:
    /// `Fatal` = red + bold, `Warning` = yellow, `Message` = green.
    pub fn paint(&self, msg: &str) -> String {
        match self {
            ErrorLevel::Fatal => bold(&red(msg)),
            ErrorLevel::Warning => yellow(msg),
            ErrorLevel::Message => green(msg),
        }
    }
}

/// A single model/DB mismatch report. Mirrors the source `case class
/// ModelError`.
///
/// `db_name` is the checked database's name (the source retains the whole
/// `Database` in the case class but only ever uses `db.name` in its
/// `toString`); `model`/`field` carry the `Display`-able context of which
/// column diverged.
#[derive(Debug)]
pub struct ModelError {
    pub level: ErrorLevel,
    pub db_name: String,
    pub model: Option<Box<dyn Prototype>>,
    pub field: Option<Rc<dyn DBField>>,
    pub msg: String,
}

impl Clone for ModelError {
    fn clone(&self) -> Self {
        Self {
            level: self.level,
            db_name: self.db_name.clone(),
            model: self.model.as_deref().map(|m| m.clone_box()),
            field: self.field.clone(),
            msg: self.msg.clone(),
        }
    }
}

impl fmt::Display for ModelError {
    /// Mirrors the source `toString`: the painted
    /// `"<model.className> -> <db.name>.<protoName|->>: <field>"` header
    /// followed by the (unpainted) `msg`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let class_name = self
            .model
            .as_deref()
            .map(|m| m.class_name())
            .unwrap_or_default();
        let proto = self
            .model
            .as_deref()
            .map(|m| m.proto_name().to_string())
            .unwrap_or_else(|| "-".into());
        let field = self
            .field
            .as_deref()
            .map(|x| x.name().to_string())
            .unwrap_or_default();
        let prefix = format!("{class_name} -> {}.{proto}: {field}", self.db_name);
        write!(f, "{}{}", self.level.paint(&prefix), self.msg)
    }
}

/// Diff a module's models/views against a live database. Mirrors the source
/// `ModelChecker.checkFor`.
///
/// The connection is opened and closed via `DbConfiguration::with_site` (the
/// source's `apply` + `try/finally`). Returns the errors in the source's final
/// order (its internal `::`-prepend accumulation is reversed at the end, which
/// this port reproduces by pushing in order). `only_for_table` restricts the
/// check to one table (matched on the model whose `class_name` ends in
/// `.<only_for_table>`, else used verbatim as the SQL table name); `""` checks
/// everything. `verbose` mirrors the source's `println` to stderr.
pub fn check_for(
    db_config: &DbConfiguration,
    app_name: &str,
    site: &str,
    only_for_table: &str,
    verbose: bool,
) -> Result<Vec<ModelError>, DbException> {
    let errors = db_config
        .with_site(site, |db| {
            check_for_body(db_config, app_name, site, db, only_for_table, verbose)
        })
        .and_then(|inner| inner)?;

    if verbose {
        if errors.is_empty() {
            eprintln!("{}", green("--- No Errors"));
        } else {
            eprintln!("{}", yellow("--- Errors"));
            for err in &errors {
                let _ = writeln!(std::io::stderr(), "{err}");
            }
        }
    }

    Ok(errors)
}

/// Body of [`check_for`], running on an open (or empty) [`Database`]. Split
/// out so the connection's lifecycle stays owned by `with_site`.
fn check_for_body(
    db_config: &DbConfiguration,
    app_name: &str,
    site: &str,
    db: &mut Database,
    only_for_table: &str,
    verbose: bool,
) -> Result<Vec<ModelError>, DbException> {
    let db_name = db.name().to_string();

    if verbose {
        eprintln!("Check app = {app_name}, site = {site}, db = {db_name}");
    }

    // Resolve the SQL table to restrict the scan to ("" = all). Mirrors the
    // source `sqlTable`.
    let all: Vec<&dyn AnyTable> = db_config
        .models()
        .iter()
        .chain(db_config.views().iter())
        .map(|b| b.as_ref())
        .collect();
    let sql_table = if only_for_table.trim().is_empty() {
        String::new()
    } else {
        let suffix = format!(".{only_for_table}");
        all.iter()
            .copied()
            .find(|t| t.class_name().ends_with(&suffix))
            .map(|t| t.proto_name().to_string())
            .unwrap_or_else(|| only_for_table.to_string())
    };

    // The tables that actually exist, optionally filtered to `sql_table`.
    // `show full tables`: column 1 = table name.
    let mut table_names: HashSet<String> = db
        .query("show full tables", 0)?
        .iter()
        .map(|r| r.get_string(1, ""))
        .filter(|s| sql_table.is_empty() || *s == sql_table)
        .collect();

    // The declared models/views, filtered to `sql_table` and sorted by
    // protoName. Mirrors `allTables`.
    let mut all_tables: Vec<&dyn AnyTable> = all
        .iter()
        .copied()
        .filter(|t| sql_table.is_empty() || sql_table == t.proto_name())
        .collect();
    all_tables.sort_by(|a, b| a.proto_name().cmp(b.proto_name()));

    let mut errors: Vec<ModelError> = Vec::new();

    if all_tables.is_empty() {
        errors.push(ModelError {
            level: ErrorLevel::Fatal,
            db_name: db_name.clone(),
            model: None,
            field: None,
            msg: format!("Can't find model or table named {only_for_table}"),
        });
    } else {
        for t in all_tables.iter().copied() {
            let proto = t.proto_name();
            if table_names.remove(proto) {
                // Present in the DB: diff this table's columns.
                errors.extend(check_table(t, db)?);
            } else {
                errors.push(ModelError {
                    level: ErrorLevel::Fatal,
                    db_name: db_name.clone(),
                    model: Some(Prototype::clone_box(t)),
                    field: None,
                    msg: "No table in database".into(),
                });
            }
        }
    }

    // Tables in the DB that no model claimed and that aren't ignored.
    let mut remaining: Vec<&String> = table_names.iter().collect();
    remaining.sort();
    for t_name in remaining {
        if !db_config.ignored_tables().contains(t_name) {
            errors.push(ModelError {
                level: ErrorLevel::Warning,
                db_name: db_name.clone(),
                model: None,
                field: None,
                msg: format!("Missing scala model for table {t_name}"),
            });
        }
    }

    Ok(errors)
}

/// Diff one model/view's declared columns against the live table. Mirrors the
/// source `private def checkTable`.
fn check_table(tbl: &dyn Prototype, db: &mut Database) -> Result<Vec<ModelError>, DbException> {
    let db_name = db.name().to_string();
    let mut errors: Vec<ModelError> = Vec::new();

    let sql_tbl = SqlTableDescription::scan_table(db, tbl.proto_name())?;
    let mut all_columns: Vec<Rc<dyn DBField>> = sql_tbl.columns();

    for fld in tbl.db_fields() {
        match sql_tbl.field(fld.name()) {
            Some(db_rec) => {
                // Consume this SQL column; it can't be an "extra".
                all_columns.retain(|c| c.name() != fld.name());
                if !fields_equal(fld.as_ref(), db_rec) {
                    errors.push(ModelError {
                        level: ErrorLevel::Fatal,
                        db_name: db_name.to_string(),
                        model: Some(tbl.clone_box()),
                        field: Some(fld.clone()),
                        msg: yellow(&format!("\n--- Model    : {fld}"))
                            + &yellow(&format!("\n--- Sql table: {db_rec}")),
                    });
                }
            }
            None => {
                errors.push(ModelError {
                    level: ErrorLevel::Fatal,
                    db_name: db_name.to_string(),
                    model: Some(tbl.clone_box()),
                    field: None,
                    msg: format!("Attr '{}' not in sql", fld.name()),
                });
            }
        }
    }

    // Leftover SQL columns the model doesn't declare (minus ignored) -> a
    // soft warning each, in name order.
    let extra: Vec<Rc<dyn DBField>> = all_columns
        .iter()
        .filter(|c| !tbl.ignored_field_names().contains(c.name()))
        .cloned()
        .collect();
    let mut extra_sorted = extra;
    extra_sorted.sort_by(|a, b| a.name().cmp(b.name()));
    for row in &extra_sorted {
        errors.push(ModelError {
            level: ErrorLevel::Warning,
            db_name: db_name.to_string(),
            model: Some(tbl.clone_box()),
            field: None,
            msg: format!("Field '{}' is not on model", row.name()),
        });
    }

    if errors.is_empty() {
        errors.push(ModelError {
            level: ErrorLevel::Message,
            db_name: db_name.to_string(),
            model: Some(tbl.clone_box()),
            field: None,
            msg: green("OK"),
        });
    }

    Ok(errors)
}

#[cfg(test)]
mod tests {
    use super::*;
    use common::database::db_model::DBModel;
    use common::database::field::{IndexMode, IntField, StringField};
    use common::database::table::RegularTable;
    use common::framework::model::{Model, Value};
    use std::rc::Rc;

    /// A minimal DBModel so tests can build a `RegularTable`.
    #[derive(Debug, Clone, Default, PartialEq)]
    struct Item {
        id: i32,
        name: String,
    }
    impl Model for Item {
        fn get_field(&self, n: &str) -> Value {
            match n {
                "id" => Value::Int(self.id),
                "name" => Value::String(self.name.clone()),
                _ => Value::String(String::new()),
            }
        }
        fn set_field(&mut self, n: &str, v: Value) {
            match (n, v) {
                ("id", Value::Int(i)) => self.id = i,
                ("name", Value::String(s)) => self.name = s,
                _ => {}
            }
        }
        fn opt_field(&self, n: &str) -> Option<Value> {
            Some(self.get_field(n))
        }
    }
    impl DBModel for Item {}

    fn item_table() -> RegularTable<Item> {
        RegularTable::new(
            "items",
            vec![
                Rc::new(IntField::new("id", IndexMode::Primary)),
                Rc::new(StringField::new("name", 50)),
            ],
            Item::default,
        )
    }

    #[test]
    fn error_level_paint_exact_ansi() {
        // Message = green, Warning = yellow, Fatal = red + bold (bold wraps red).
        assert_eq!(ErrorLevel::Message.paint("OK"), "\u{1b}[32mOK\u{1b}[0m");
        assert_eq!(ErrorLevel::Warning.paint("warn"), "\u{1b}[33mwarn\u{1b}[0m");
        assert_eq!(
            ErrorLevel::Fatal.paint("bad"),
            "\u{1b}[1m\u{1b}[31mbad\u{1b}[0m\u{1b}[0m"
        );
    }

    #[test]
    fn model_error_display_with_model_and_field() {
        let err = ModelError {
            level: ErrorLevel::Message,
            db_name: "test".into(),
            model: Some(Box::new(item_table()) as Box<dyn Prototype>),
            field: Some(Rc::new(StringField::new("name", 50)) as Rc<dyn DBField>),
            msg: "OK".into(),
        };
        // The header is `<className> -> test.items: name`, painted green, then
        // the unpainted msg.
        let s = err.to_string();
        assert!(s.ends_with(".items: name\x1b[0mOK"), "got: {s}");
        assert!(s.contains(" -> test."));
        assert!(s.starts_with("\u{1b}[32m"), "Message level is green");
    }

    #[test]
    fn model_error_display_without_model_or_field() {
        let err = ModelError {
            level: ErrorLevel::Fatal,
            db_name: "prod".into(),
            model: None,
            field: None,
            msg: "boom".into(),
        };
        // No model -> className "" and protoName "-"; no field -> "".
        let s = err.to_string();
        assert!(s.ends_with("\u{1b}[0mboom"), "got: {s:?}");
        assert!(s.contains(" -> prod.-: "));
    }

    #[test]
    fn check_for_no_models_reports_named_table_missing() {
        // Empty configuration, no models/views: `allTables` is empty, so the
        // source's `Can't find model or table` Fatal is the only error. No
        // live DB needed (the site is unconfigured -> EmptyDB).
        let cfg = DbConfiguration::new();
        let errors = check_for(&cfg, "app", "site", "", false).expect("EmptyDB never errors");
        assert_eq!(errors.len(), 1);
        assert_eq!(errors[0].level, ErrorLevel::Fatal);
        assert_eq!(errors[0].msg, "Can't find model or table named ");
        assert!(errors[0].model.is_none());
    }

    #[test]
    fn check_for_model_without_backing_table_reports_no_table() {
        // A configured model but an unconfigured site -> EmptyDB, so the model
        // has no backing table: a single `No table in database` Fatal.
        let cfg = DbConfiguration::new().add_model(Box::new(item_table()) as Box<dyn AnyTable>);
        let errors = check_for(&cfg, "app", "site", "", false).expect("EmptyDB never errors");
        assert_eq!(errors.len(), 1);
        assert_eq!(errors[0].level, ErrorLevel::Fatal);
        assert_eq!(errors[0].msg, "No table in database");
        assert!(errors[0].model.is_some());
    }
}
