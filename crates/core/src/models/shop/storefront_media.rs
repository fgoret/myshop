//! The `storefront_media` table descriptor + `StorefrontMedia` domain type —
//! the spec §5 faithful-minimal port of the source
//! `public.external_storefront_media` (DDL source of record:
//! `tonkla/vendiac-website/app/src/test/resources/schema.sql`), re-typed for
//! MySQL on the common ORM (myshop-port ticket 06).
//!
//! Source `external_storefront_media` columns kept (spec §5): `id`,
//! `store_id`, `slot`, `storage_key` (UNIQUE), `original_name`, `mime_type`,
//! `byte_size`, `width`, `height`, `sha256`, `alt_text`, `deleted_at`,
//! `created_at`, `updated_at`. No dropped columns.
//!
//! Porting notes:
//! - `storage_key` is the store-relative media path the `c=media` route
//!   (spec §3.1) serves; UNIQUE in the source and kept here (the single-
//!   column ORM unique).
//! - `id` / `store_id` / `byte_size` are source `numeric(20,0)` and
//!   `width` / `height` source `bigint` (all unsigned CHECK columns) →
//!   `BigIntField` (`BIGINT`, the spec §5 typing; the value pipeline is
//!   the ORM's single `i32` int pipeline — the media `c=media` route,
//!   ticket 09, reads them back as non-negative integers).
//! - `deleted_at` is the source's soft-delete marker (nullable) →
//!   `OptDateTimeField`.
//!
//! Write path (spec §5): the office writes `storefront_media` (the product
//! create generates the product's placeholder image row, `slot = 'product'`,
//! spec §3.2); everything is read at both surfaces.

use std::collections::HashSet;
use std::rc::Rc;

use super::bigint_field::BigIntField;
use chrono::NaiveDateTime;
use common::database::connection::Database;
use common::database::db_model::DBModel;
use common::database::field::{DateTimeField, IndexMode, OptDateTimeField, StringField};
use common::database::table::RegularTable;
use common::framework::datetime_utils::ZERO;
use common::framework::model::{Model, Value};
use common::misc::DbException;

/// The `storefront_media` table proto name. Spec §5 (renamed from the source
/// `external_storefront_media` by dropping the `external_` prefix).
pub const PROTO_NAME: &str = "storefront_media";

/// The source column-name constants, in spec §5 order.
pub const ID: &str = "id";
pub const STORE_ID: &str = "store_id";
pub const SLOT: &str = "slot";
pub const STORAGE_KEY: &str = "storage_key";
pub const ORIGINAL_NAME: &str = "original_name";
pub const MIME_TYPE: &str = "mime_type";
pub const BYTE_SIZE: &str = "byte_size";
pub const WIDTH: &str = "width";
pub const HEIGHT: &str = "height";
pub const SHA256: &str = "sha256";
pub const ALT_TEXT: &str = "alt_text";
pub const DELETED_AT: &str = "deleted_at";
pub const CREATED_AT: &str = "created_at";
pub const UPDATED_AT: &str = "updated_at";

/// The media slot of a product's image row (spec §5 note: one media row per
/// product, `slot = 'product'`).
pub const SLOT_PRODUCT: &str = "product";

/// A `storefront_media` row. Mirrors the spec §5 `storefront_media` column
/// list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StorefrontMedia {
    /// Primary key. Mirrors column `id`.
    pub id: i32,
    /// The media's store. Mirrors column `store_id`.
    pub store_id: i32,
    /// The media slot (`'product'` for a product image; the source also
    /// carries `'logo'` / `'cover'` / `'blog'` slots). Mirrors column `slot`.
    pub slot: String,
    /// The store-relative storage path (UNIQUE in the source). Mirrors
    /// column `storage_key`.
    pub storage_key: String,
    /// The uploaded original file name. Mirrors column `original_name`.
    pub original_name: String,
    /// The media MIME type (`'image/png'` for the generated product images).
    /// Mirrors column `mime_type`.
    pub mime_type: String,
    /// The media byte size. Mirrors column `byte_size`.
    pub byte_size: i32,
    /// The media pixel width. Mirrors column `width`.
    pub width: i32,
    /// The media pixel height. Mirrors column `height`.
    pub height: i32,
    /// The media content SHA-256 hex digest. Mirrors column `sha256`.
    pub sha256: String,
    /// The image alt text (source NOT NULL, default `''`). Mirrors column
    /// `alt_text`.
    pub alt_text: String,
    /// The soft-delete marker, or `None` when live. Mirrors column
    /// `deleted_at`.
    pub deleted_at: Option<NaiveDateTime>,
    /// The row creation timestamp. Mirrors column `created_at`.
    pub created_at: NaiveDateTime,
    /// The last-update timestamp. Mirrors column `updated_at`.
    pub updated_at: NaiveDateTime,
}

impl Default for StorefrontMedia {
    fn default() -> Self {
        Self {
            id: 0,
            store_id: 0,
            slot: String::new(),
            storage_key: String::new(),
            original_name: String::new(),
            mime_type: String::new(),
            byte_size: 0,
            width: 0,
            height: 0,
            sha256: String::new(),
            alt_text: String::new(),
            deleted_at: None,
            created_at: ZERO,
            updated_at: ZERO,
        }
    }
}

/// The `storefront_media` table descriptor. The spec §5 column list
/// re-typed for the common ORM: a primary `BigIntField` `id`; `store_id` as
/// a plain indexed `BigIntField`; the `varchar` string columns
/// (`storage_key` UNIQUE); the `BIGINT` size/dimension columns
/// (`byte_size` / `width` / `height`); the nullable `deleted_at`; and the
/// NOT NULL `created_at` / `updated_at` datetimes.
pub fn storefront_media_table() -> RegularTable<StorefrontMedia> {
    RegularTable::new(
        PROTO_NAME,
        vec![
            Rc::new(BigIntField::new(ID, IndexMode::Primary)),
            Rc::new(BigIntField::new(STORE_ID, IndexMode::Multiple)),
            Rc::new(StringField::new(SLOT, 32).varchar(true)),
            Rc::new(
                StringField::new(STORAGE_KEY, 64)
                    .varchar(true)
                    .index_mode(IndexMode::Uniq),
            ),
            Rc::new(StringField::new(ORIGINAL_NAME, 180).varchar(true)),
            Rc::new(StringField::new(MIME_TYPE, 32).varchar(true)),
            Rc::new(BigIntField::new(BYTE_SIZE, IndexMode::NotIndexed)),
            Rc::new(BigIntField::new(WIDTH, IndexMode::NotIndexed)),
            Rc::new(BigIntField::new(HEIGHT, IndexMode::NotIndexed)),
            Rc::new(StringField::new(SHA256, 64).varchar(true)),
            Rc::new(StringField::new(ALT_TEXT, 180).varchar(true)),
            Rc::new(OptDateTimeField::new(DELETED_AT)),
            Rc::new(DateTimeField::new(CREATED_AT)),
            Rc::new(DateTimeField::new(UPDATED_AT)),
        ],
        StorefrontMedia::default,
    )
}

impl StorefrontMedia {
    /// Find a `storefront_media` row by id. A `RegularTable::find`
    /// pass-through — `StorefrontMedia` has no cross-table dependents of
    /// its own. `Ok(None)` when absent.
    pub fn find(
        db: &mut Database,
        id: i32,
        deps: &HashSet<&'static str>,
    ) -> Result<Option<StorefrontMedia>, DbException> {
        storefront_media_table().find(db, id, deps)
    }
}

impl Model for StorefrontMedia {
    fn get_field(&self, name: &str) -> Value {
        match name {
            ID => Value::Int(self.id),
            STORE_ID => Value::Int(self.store_id),
            SLOT => Value::String(self.slot.clone()),
            STORAGE_KEY => Value::String(self.storage_key.clone()),
            ORIGINAL_NAME => Value::String(self.original_name.clone()),
            MIME_TYPE => Value::String(self.mime_type.clone()),
            BYTE_SIZE => Value::Int(self.byte_size),
            WIDTH => Value::Int(self.width),
            HEIGHT => Value::Int(self.height),
            SHA256 => Value::String(self.sha256.clone()),
            ALT_TEXT => Value::String(self.alt_text.clone()),
            DELETED_AT => Value::OptDateTime(self.deleted_at),
            CREATED_AT => Value::DateTime(self.created_at),
            UPDATED_AT => Value::DateTime(self.updated_at),
            _ => Value::String(String::new()),
        }
    }

    fn set_field(&mut self, name: &str, value: Value) {
        match (name, value) {
            (ID, Value::Int(i)) => self.id = i,
            (STORE_ID, Value::Int(i)) => self.store_id = i,
            (SLOT, Value::String(s)) => self.slot = s,
            (STORAGE_KEY, Value::String(s)) => self.storage_key = s,
            (ORIGINAL_NAME, Value::String(s)) => self.original_name = s,
            (MIME_TYPE, Value::String(s)) => self.mime_type = s,
            (BYTE_SIZE, Value::Int(i)) => self.byte_size = i,
            (WIDTH, Value::Int(i)) => self.width = i,
            (HEIGHT, Value::Int(i)) => self.height = i,
            (SHA256, Value::String(s)) => self.sha256 = s,
            (ALT_TEXT, Value::String(s)) => self.alt_text = s,
            (DELETED_AT, Value::OptDateTime(d)) => self.deleted_at = d,
            (CREATED_AT, Value::DateTime(d)) => self.created_at = d,
            (UPDATED_AT, Value::DateTime(d)) => self.updated_at = d,
            _ => {}
        }
    }

    fn opt_field(&self, name: &str) -> Option<Value> {
        match name {
            ID => Some(Value::Int(self.id)),
            STORE_ID => Some(Value::Int(self.store_id)),
            SLOT => Some(Value::String(self.slot.clone())),
            STORAGE_KEY => Some(Value::String(self.storage_key.clone())),
            ORIGINAL_NAME => Some(Value::String(self.original_name.clone())),
            MIME_TYPE => Some(Value::String(self.mime_type.clone())),
            BYTE_SIZE => Some(Value::Int(self.byte_size)),
            WIDTH => Some(Value::Int(self.width)),
            HEIGHT => Some(Value::Int(self.height)),
            SHA256 => Some(Value::String(self.sha256.clone())),
            ALT_TEXT => Some(Value::String(self.alt_text.clone())),
            DELETED_AT => Some(Value::OptDateTime(self.deleted_at)),
            CREATED_AT => Some(Value::DateTime(self.created_at)),
            UPDATED_AT => Some(Value::DateTime(self.updated_at)),
            _ => None,
        }
    }
}

impl DBModel for StorefrontMedia {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ddl_pins_the_generated_create_table_statement() {
        // Byte-for-byte pin of the generated DDL (myshop-port ticket 06):
        // the spec §5 `storefront_media` column list — the `storage_key`
        // UNIQUE constraint kept, `store_id` plainly indexed, the integer
        // size/dimension columns, the nullable `deleted_at`, and the NOT
        // NULL `created_at` / `updated_at` datetimes.
        assert_eq!(
            storefront_media_table().ddl_create(false, false),
            "create table storefront_media (\n    \
             id bigint  not null  primary key auto_increment,\n    \
             store_id bigint  not null  default 0,\n    \
             slot varchar(32) not null default '',\n    \
             storage_key varchar(64) not null default '',\n    \
             original_name varchar(180) not null default '',\n    \
             mime_type varchar(32) not null default '',\n    \
             byte_size bigint  not null  default 0,\n    \
             width bigint  not null  default 0,\n    \
             height bigint  not null  default 0,\n    \
             sha256 varchar(64) not null default '',\n    \
             alt_text varchar(180) not null default '',\n    \
             deleted_at datetime,\n    \
             created_at datetime  not null default '1970-01-01 00:00:00',\n    \
             updated_at datetime  not null default '1970-01-01 00:00:00',\n     \
             index store_id(store_id),\n     \
             unique storage_key(storage_key)\n\
             ) default character set utf8 engine=InnoDB"
        );
    }

    #[test]
    fn field_list_matches_the_spec_column_set() {
        let tbl = storefront_media_table();
        assert_eq!(tbl.proto_name(), "storefront_media");
        let fs = tbl.fields();
        assert_eq!(
            fs.len(),
            14,
            "spec §5 keeps exactly 14 storefront_media columns"
        );
        let names: Vec<String> = fs.iter().map(|f| f.name().to_string()).collect();
        assert_eq!(
            names,
            vec![
                "id",
                "store_id",
                "slot",
                "storage_key",
                "original_name",
                "mime_type",
                "byte_size",
                "width",
                "height",
                "sha256",
                "alt_text",
                "deleted_at",
                "created_at",
                "updated_at"
            ]
        );
        assert!(
            fs[3].as_any().downcast_ref::<StringField>()
                == Some(
                    &StringField::new(STORAGE_KEY, 64)
                        .varchar(true)
                        .index_mode(IndexMode::Uniq)
                )
        );
    }

    #[test]
    fn get_set_field_round_trips_every_column() {
        let mut m = StorefrontMedia::default();
        let ts = chrono::NaiveDate::from_ymd_opt(2026, 5, 1)
            .unwrap()
            .and_hms_opt(8, 15, 30)
            .unwrap();
        m.set_field(ID, Value::Int(5));
        m.set_field(STORE_ID, Value::Int(2));
        m.set_field(SLOT, Value::String(SLOT_PRODUCT.into()));
        m.set_field(STORAGE_KEY, Value::String("media/2/product-5.png".into()));
        m.set_field(ORIGINAL_NAME, Value::String("product-5.png".into()));
        m.set_field(MIME_TYPE, Value::String("image/png".into()));
        m.set_field(BYTE_SIZE, Value::Int(2048));
        m.set_field(WIDTH, Value::Int(640));
        m.set_field(HEIGHT, Value::Int(480));
        m.set_field(SHA256, Value::String("ab12".into()));
        m.set_field(ALT_TEXT, Value::String("A widget".into()));
        m.set_field(DELETED_AT, Value::OptDateTime(Some(ts)));
        m.set_field(CREATED_AT, Value::DateTime(ts));
        m.set_field(UPDATED_AT, Value::DateTime(ts));
        assert_eq!(m.get_field(ID), Value::Int(5));
        assert_eq!(m.get_field(STORE_ID), Value::Int(2));
        assert_eq!(m.get_field(SLOT), Value::String("product".into()));
        assert_eq!(
            m.get_field(STORAGE_KEY),
            Value::String("media/2/product-5.png".into())
        );
        assert_eq!(
            m.get_field(ORIGINAL_NAME),
            Value::String("product-5.png".into())
        );
        assert_eq!(m.get_field(MIME_TYPE), Value::String("image/png".into()));
        assert_eq!(m.get_field(BYTE_SIZE), Value::Int(2048));
        assert_eq!(m.get_field(WIDTH), Value::Int(640));
        assert_eq!(m.get_field(HEIGHT), Value::Int(480));
        assert_eq!(m.get_field(SHA256), Value::String("ab12".into()));
        assert_eq!(m.get_field(ALT_TEXT), Value::String("A widget".into()));
        assert_eq!(m.get_field(DELETED_AT), Value::OptDateTime(Some(ts)));
        assert_eq!(m.get_field(CREATED_AT), Value::DateTime(ts));
        assert_eq!(m.get_field(UPDATED_AT), Value::DateTime(ts));
    }
}
