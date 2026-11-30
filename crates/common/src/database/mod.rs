//! `database` types ported from spider6 `common/src/main/scala/database`.
//!
//! Ticket 07 completes the port of spider6's **own** ORM layer over the
//! synchronous [`mysql`](https://crates.io/crates/mysql) driver:
//!
//! - [`field`] — the `DBField` trait, `IndexMode`, the ~25 concrete column
//!   types, and the `decode_row` factory that turns a `describe` row into a
//!   field;
//! - [`row`] — `NamedRow` / `IndexedRow`, the typed query-result row accessors;
//! - [`db_model`] — the `DBModel` marker + empty sentinel;
//! - [`find_result`] — `FindResult` (rows + `found_rows`);
//! - [`table`] — `RegularTable` (DDL + SQL building + row population),
//!   `View` (read-only SQL views with a fixed DDL string), the `AnyTable`
//!   registry trait, `TableAlias`, `TableView`;
//! - [`table_description`] — `SqlTableDescription`, the live `describe`
//!   introspector;
//! - [`table_with_user_tracking`] — `TableWithUserTracking` and the
//!   `CreateModifyRecord` capability;
//! - [`connection`] — `Database` (the connection manager: `execute` /
//!   `query` / `named_query` / transactions / locks / caches), `DbConfig`,
//!   and `EmptyDB`.
//!
//! The `framework.Prototype` `open2_db_model` / `db2_open_model` mappings
//! (batch-4 deferrals) now dispatch per-type through the `DBField` trait.

pub mod connection;
pub mod db_model;
pub mod field;
pub mod find_result;
pub mod row;
pub mod table;
pub mod table_description;
pub mod table_with_user_tracking;

pub use connection::{Database, DbConfig};
pub use db_model::{DBModel, DbModelEmpty};
pub use field::{
    decode_row, fields_equal, BlobField, BooleanField, DBField, DateField, DecimalField,
    DoubleField, EnumField, FloatField, IndexMode, IntField, JSonField, LongBlobField,
    LongTextField, MediumBlobField, MediumTextField, OptDateField, OptDateTimeField,
    OptDecimalField, OptDoubleField, OptFloatField, OptStringField, OptTimeField, StringField,
    TextField, TimeField, YNBooleanField,
};
pub use find_result::FindResult;
pub use row::{IndexedRow, NamedRow};
pub use table::{AnyTable, FindAllOpts, RegularTable, TableAlias, TableView, View};
pub use table_description::SqlTableDescription;
pub use table_with_user_tracking::{CreateModifyRecord, CreateModifyUsers, TableWithUserTracking};
