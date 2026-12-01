//! The `theme_settings` table descriptor + `ThemeSettings` domain type — the
//! spec §5 faithful-minimal port of the source `public.external_theme_settings`
//! (DDL source of record: the source app's test-resources `schema.sql`),
//! re-typed for MySQL on the common ORM (myshop-port ticket 06).
//!
//! Source `external_theme_settings` columns kept (spec §5): `id`, `store_id`
//! (UNIQUE), `theme_key`, `design_status`, `settings_json`, `sections_json`,
//! `created_at`, `updated_at`. No dropped columns.
//!
//! Porting notes:
//! - `id` / `store_id` are source `numeric(20,0)` → `BigIntField`
//!   (`BIGINT`, spec §5; the value pipeline is the ORM's `i32` int
//!   pipeline).
//! - `theme_key` default re-keyed off the source's vendor-default key →
//!   `'default'` (the source's key carries the source branding; the theme
//!   picker, ticket 12, resolves keys against the ported theme catalog,
//!   ticket 08, where `'default'` is the canonical key).
//! - `settings_json` / `sections_json` are source-nullable `text` columns;
//!   the ORM has no nullable text field, so they map to the `TextField`
//!   pipeline (`NULL` reads back as the empty string — ticket 06 decision,
//!   same as `products.description`).
//! - The source `UNIQUE(store_id)` (one theme row per store) is kept as the
//!   ORM's single-column unique; [`ThemeSettings::find_by_store`] is the
//!   storefront theme resolution's lookup seam (tickets 08 / 12).
//!
//! Write path (spec §5): the office writes `theme_settings` (the theme
//! picker, ticket 12); everything is read at both surfaces.

use std::collections::HashSet;
use std::rc::Rc;

use super::bigint_field::BigIntField;
use chrono::NaiveDateTime;
use common::database::connection::Database;
use common::database::db_model::DBModel;
use common::database::field::{DateTimeField, IndexMode, StringField, TextField};
use common::database::table::RegularTable;
use common::framework::datetime_utils::ZERO;
use common::framework::model::{Model, Value};
use common::misc::DbException;

/// The `theme_settings` table proto name. Spec §5 (renamed from the source
/// `external_theme_settings` by dropping the `external_` prefix).
pub const PROTO_NAME: &str = "theme_settings";

/// The source column-name constants, in spec §5 order.
pub const ID: &str = "id";
pub const STORE_ID: &str = "store_id";
pub const THEME_KEY: &str = "theme_key";
pub const DESIGN_STATUS: &str = "design_status";
pub const SETTINGS_JSON: &str = "settings_json";
pub const SECTIONS_JSON: &str = "sections_json";
pub const CREATED_AT: &str = "created_at";
pub const UPDATED_AT: &str = "updated_at";

/// A `theme_settings` row. Mirrors the spec §5 `theme_settings` column
/// list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThemeSettings {
    /// Primary key. Mirrors column `id`.
    pub id: i32,
    /// The theme row's store (UNIQUE in the source — one theme per store).
    /// Mirrors column `store_id`.
    pub store_id: i32,
    /// The theme key (re-keyed default `'default'`, see the module docs).
    /// Mirrors column `theme_key`.
    pub theme_key: String,
    /// The design status (source default `'default'`). Mirrors column
    /// `design_status`.
    pub design_status: String,
    /// The theme settings JSON (source-nullable `text`; absent reads as
    /// `""`). Mirrors column `settings_json`.
    pub settings_json: String,
    /// The theme sections JSON (source-nullable `text`; absent reads as
    /// `""`). Mirrors column `sections_json`.
    pub sections_json: String,
    /// The row creation timestamp. Mirrors column `created_at`.
    pub created_at: NaiveDateTime,
    /// The last-update timestamp. Mirrors column `updated_at`.
    pub updated_at: NaiveDateTime,
}

impl Default for ThemeSettings {
    fn default() -> Self {
        Self {
            id: 0,
            store_id: 0,
            // Re-keyed off the source's vendor-default key (module docs).
            theme_key: "default".into(),
            // Source DDL default: `design_status … DEFAULT 'default'`.
            design_status: "default".into(),
            settings_json: String::new(),
            sections_json: String::new(),
            created_at: ZERO,
            updated_at: ZERO,
        }
    }
}

/// The `theme_settings` table descriptor. The spec §5 column list re-typed
/// for the common ORM: a primary `BigIntField` `id`; `store_id` as a UNIQUE
/// `BigIntField` (one theme row per store, the source constraint); the
/// `varchar` key/status columns with their defaults; the two `text` JSON
/// columns; and the NOT NULL `created_at` / `updated_at` datetimes.
pub fn theme_settings_table() -> RegularTable<ThemeSettings> {
    RegularTable::new(
        PROTO_NAME,
        vec![
            Rc::new(BigIntField::new(ID, IndexMode::Primary)),
            Rc::new(BigIntField::new(STORE_ID, IndexMode::Uniq)),
            Rc::new(
                StringField::new(THEME_KEY, 80)
                    .varchar(true)
                    .default(Some("default".into())),
            ),
            Rc::new(
                StringField::new(DESIGN_STATUS, 24)
                    .varchar(true)
                    .default(Some("default".into())),
            ),
            Rc::new(TextField::new(SETTINGS_JSON)),
            Rc::new(TextField::new(SECTIONS_JSON)),
            Rc::new(DateTimeField::new(CREATED_AT)),
            Rc::new(DateTimeField::new(UPDATED_AT)),
        ],
        ThemeSettings::default,
    )
}

impl ThemeSettings {
    /// Find a `theme_settings` row by id. A `RegularTable::find`
    /// pass-through — `ThemeSettings` has no cross-table dependents of its
    /// own. `Ok(None)` when absent.
    pub fn find(
        db: &mut Database,
        id: i32,
        deps: &HashSet<&'static str>,
    ) -> Result<Option<ThemeSettings>, DbException> {
        theme_settings_table().find(db, id, deps)
    }

    /// Find a store's theme row (the source's `UNIQUE(store_id)` makes the
    /// match at most one; the storefront theme resolution, tickets 08 / 12,
    /// uses this). `Ok(None)` when the store has no theme row yet.
    pub fn find_by_store(
        db: &mut Database,
        store_id: i32,
        deps: &HashSet<&'static str>,
    ) -> Result<Option<ThemeSettings>, DbException> {
        let rows = theme_settings_table().find_by(db, STORE_ID, store_id, None, None, deps)?;
        Ok(rows.into_iter().next())
    }
}

impl Model for ThemeSettings {
    fn get_field(&self, name: &str) -> Value {
        match name {
            ID => Value::Int(self.id),
            STORE_ID => Value::Int(self.store_id),
            THEME_KEY => Value::String(self.theme_key.clone()),
            DESIGN_STATUS => Value::String(self.design_status.clone()),
            SETTINGS_JSON => Value::String(self.settings_json.clone()),
            SECTIONS_JSON => Value::String(self.sections_json.clone()),
            CREATED_AT => Value::DateTime(self.created_at),
            UPDATED_AT => Value::DateTime(self.updated_at),
            _ => Value::String(String::new()),
        }
    }

    fn set_field(&mut self, name: &str, value: Value) {
        match (name, value) {
            (ID, Value::Int(i)) => self.id = i,
            (STORE_ID, Value::Int(i)) => self.store_id = i,
            (THEME_KEY, Value::String(s)) => self.theme_key = s,
            (DESIGN_STATUS, Value::String(s)) => self.design_status = s,
            (SETTINGS_JSON, Value::String(s)) => self.settings_json = s,
            (SECTIONS_JSON, Value::String(s)) => self.sections_json = s,
            (CREATED_AT, Value::DateTime(d)) => self.created_at = d,
            (UPDATED_AT, Value::DateTime(d)) => self.updated_at = d,
            _ => {}
        }
    }

    fn opt_field(&self, name: &str) -> Option<Value> {
        match name {
            ID => Some(Value::Int(self.id)),
            STORE_ID => Some(Value::Int(self.store_id)),
            THEME_KEY => Some(Value::String(self.theme_key.clone())),
            DESIGN_STATUS => Some(Value::String(self.design_status.clone())),
            SETTINGS_JSON => Some(Value::String(self.settings_json.clone())),
            SECTIONS_JSON => Some(Value::String(self.sections_json.clone())),
            CREATED_AT => Some(Value::DateTime(self.created_at)),
            UPDATED_AT => Some(Value::DateTime(self.updated_at)),
            _ => None,
        }
    }
}

impl DBModel for ThemeSettings {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ddl_pins_the_generated_create_table_statement() {
        // Byte-for-byte pin of the generated DDL (myshop-port ticket 06):
        // the spec §5 `theme_settings` column list — the kept
        // `UNIQUE(store_id)` constraint, the re-keyed `'default'`
        // `theme_key` default, and the two `text` JSON columns.
        assert_eq!(
            theme_settings_table().ddl_create(false, false),
            "create table theme_settings (\n    \
             id bigint  not null  primary key auto_increment,\n    \
             store_id bigint  not null  default 0,\n    \
             theme_key varchar(80) not null default 'default',\n    \
             design_status varchar(24) not null default 'default',\n    \
             settings_json text not null,\n    \
             sections_json text not null,\n    \
             created_at datetime  not null default '1970-01-01 00:00:00',\n    \
             updated_at datetime  not null default '1970-01-01 00:00:00',\n     \
             unique store_id(store_id)\n\
             ) default character set utf8 engine=InnoDB"
        );
    }

    #[test]
    fn field_list_matches_the_spec_column_set() {
        let tbl = theme_settings_table();
        assert_eq!(tbl.proto_name(), "theme_settings");
        let fs = tbl.fields();
        assert_eq!(
            fs.len(),
            8,
            "spec §5 keeps exactly 8 theme_settings columns"
        );
        let names: Vec<String> = fs.iter().map(|f| f.name().to_string()).collect();
        assert_eq!(
            names,
            vec![
                "id",
                "store_id",
                "theme_key",
                "design_status",
                "settings_json",
                "sections_json",
                "created_at",
                "updated_at"
            ]
        );
        assert!(
            fs[1].as_any().downcast_ref::<BigIntField>()
                == Some(&BigIntField::new(STORE_ID, IndexMode::Uniq))
        );
    }

    #[test]
    fn fresh_theme_defaults_carry_the_rekeyed_theme_key() {
        let t = ThemeSettings::default();
        assert_eq!(t.theme_key, "default");
        assert_eq!(t.design_status, "default");
        assert!(t.settings_json.is_empty());
        assert!(t.sections_json.is_empty());
    }

    #[test]
    fn get_set_field_round_trips_every_column() {
        let mut t = ThemeSettings::default();
        let ts = chrono::NaiveDate::from_ymd_opt(2026, 11, 30)
            .unwrap()
            .and_hms_opt(20, 5, 9)
            .unwrap();
        t.set_field(ID, Value::Int(2));
        t.set_field(STORE_ID, Value::Int(1));
        t.set_field(THEME_KEY, Value::String("default".into()));
        t.set_field(DESIGN_STATUS, Value::String("draft".into()));
        t.set_field(SETTINGS_JSON, Value::String("{}".into()));
        t.set_field(SECTIONS_JSON, Value::String("[]".into()));
        t.set_field(CREATED_AT, Value::DateTime(ts));
        t.set_field(UPDATED_AT, Value::DateTime(ts));
        assert_eq!(t.get_field(ID), Value::Int(2));
        assert_eq!(t.get_field(STORE_ID), Value::Int(1));
        assert_eq!(t.get_field(THEME_KEY), Value::String("default".into()));
        assert_eq!(t.get_field(DESIGN_STATUS), Value::String("draft".into()));
        assert_eq!(t.get_field(SETTINGS_JSON), Value::String("{}".into()));
        assert_eq!(t.get_field(SECTIONS_JSON), Value::String("[]".into()));
        assert_eq!(t.get_field(CREATED_AT), Value::DateTime(ts));
        assert_eq!(t.get_field(UPDATED_AT), Value::DateTime(ts));
    }
}
