//! The `store_products` table descriptor + `StoreProduct` domain type — the
//! spec §5 faithful-minimal port of the source `public.external_store_products`
//! (DDL source of record: `tonkla/vendiac-website/app/src/test/resources/schema.sql`),
//! re-typed for MySQL on the common ORM (myshop-port ticket 06).
//!
//! Source `external_store_products` columns kept (spec §5): `id`, `store_id`,
//! `product_id`, `is_visible`, `sort_order`, `external_slug`, `seo_title`,
//! `seo_description`, `created_at`, `updated_at`. No dropped columns.
//!
//! Constraint notes:
//! - The source `UNIQUE(store_id, product_id)` and
//!   `UNIQUE(store_id, external_slug)` are **composite** uniques. The ORM's
//!   DDL emits single-column indexes only (the `RegularTable` `index` /
//!   `unique` fragments), so the DDL carries a plain `index` on `store_id`
//!   and `product_id` and the composites are enforced at the app level by
//!   [`StoreProduct::validate`] — the established framework pattern for
//!   multi-field uniqueness (spider7's `bank` / `title_deed`
//!   2-field-uniqueness `validate` arms).
//! - `is_visible smallint CHECK (… BETWEEN -128 AND 127)` → `BooleanField`
//!   (default `false`, mirroring the source `DEFAULT '0'`).
//! - `sort_order bigint CHECK (… BETWEEN 0 AND 4294967295)` → `BigIntField`
//!   (`BIGINT`, the spec §5 typing; the value pipeline is the ORM's single
//!   `i32` int pipeline; default `0`, mirroring the source `DEFAULT '0'`).
//! - `id` / `store_id` are source `numeric(20,0)` → `BigIntField`
//!   (`BIGINT`, spec §5); `product_id` is a source plain `integer`
//!   reference → the stock `IntField` (`INT`).
//! - `external_slug` is nullable in the source (a listing may carry no
//!   slug) → `OptStringField`.
//!
//! Write path (spec §5): the office writes `store_products` (the product
//! CRUD keeps the store's listings in step); everything is read at both
//! surfaces.

use std::collections::HashSet;
use std::rc::Rc;

use super::bigint_field::BigIntField;
use chrono::NaiveDateTime;
use common::database::connection::Database;
use common::database::db_model::DBModel;
use common::database::field::{
    BooleanField, DateTimeField, IndexMode, IntField, OptStringField, StringField,
};
use common::database::table::RegularTable;
use common::framework::datetime_utils::ZERO;
use common::framework::model::{Model, Value};
use common::framework::validation::Validation;
use common::misc::DbException;

/// The `store_products` table proto name. Spec §5 (renamed from the source
/// `external_store_products` by dropping the `external_` prefix).
pub const PROTO_NAME: &str = "store_products";

/// The source column-name constants, in spec §5 order.
pub const ID: &str = "id";
pub const STORE_ID: &str = "store_id";
pub const PRODUCT_ID: &str = "product_id";
pub const IS_VISIBLE: &str = "is_visible";
pub const SORT_ORDER: &str = "sort_order";
pub const EXTERNAL_SLUG: &str = "external_slug";
pub const SEO_TITLE: &str = "seo_title";
pub const SEO_DESCRIPTION: &str = "seo_description";
pub const CREATED_AT: &str = "created_at";
pub const UPDATED_AT: &str = "updated_at";

/// A `store_products` row. Mirrors the spec §5 `store_products` column
/// list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoreProduct {
    /// Primary key. Mirrors column `id`.
    pub id: i32,
    /// The listing's store. Mirrors column `store_id`.
    pub store_id: i32,
    /// The listing's catalog product. Mirrors column `product_id`.
    pub product_id: i32,
    /// Whether the listing is visible on the storefront (source default
    /// `0`). Mirrors column `is_visible`.
    pub is_visible: bool,
    /// The storefront sort position (source default `0`). Mirrors column
    /// `sort_order`.
    pub sort_order: i32,
    /// The listing URL slug (nullable in the source). Mirrors column
    /// `external_slug`.
    pub external_slug: Option<String>,
    /// The SEO title (source NOT NULL, default `''`). Mirrors column
    /// `seo_title`.
    pub seo_title: String,
    /// The SEO description (source NOT NULL, default `''`). Mirrors column
    /// `seo_description`.
    pub seo_description: String,
    /// The row creation timestamp. Mirrors column `created_at`.
    pub created_at: NaiveDateTime,
    /// The last-update timestamp. Mirrors column `updated_at`.
    pub updated_at: NaiveDateTime,
}

impl Default for StoreProduct {
    fn default() -> Self {
        Self {
            id: 0,
            store_id: 0,
            product_id: 0,
            // The source DDL default: `is_visible … DEFAULT '0'`.
            is_visible: false,
            // The source DDL default: `sort_order … DEFAULT '0'`.
            sort_order: 0,
            external_slug: None,
            seo_title: String::new(),
            seo_description: String::new(),
            created_at: ZERO,
            updated_at: ZERO,
        }
    }
}

/// The `store_products` table descriptor. The spec §5 column list re-typed
/// for the common ORM: a primary `BigIntField` `id`; `store_id` as a
/// plain indexed `BigIntField` and `product_id` as a plain indexed
/// `IntField` (the composite uniques live in [`StoreProduct::validate`],
/// see the module docs); the boolean
/// `is_visible`; the `varchar` string columns (`external_slug` nullable);
/// and the NOT NULL `created_at` / `updated_at` datetimes.
pub fn store_product_table() -> RegularTable<StoreProduct> {
    RegularTable::new(
        PROTO_NAME,
        vec![
            Rc::new(BigIntField::new(ID, IndexMode::Primary)),
            Rc::new(BigIntField::new(STORE_ID, IndexMode::Multiple)),
            Rc::new(IntField::new(PRODUCT_ID, IndexMode::Multiple)),
            Rc::new(BooleanField::new(IS_VISIBLE, IndexMode::NotIndexed)),
            Rc::new(BigIntField::new(SORT_ORDER, IndexMode::NotIndexed)),
            Rc::new(OptStringField::new(EXTERNAL_SLUG, 200).varchar(true)),
            Rc::new(StringField::new(SEO_TITLE, 180).varchar(true)),
            Rc::new(StringField::new(SEO_DESCRIPTION, 320).varchar(true)),
            Rc::new(DateTimeField::new(CREATED_AT)),
            Rc::new(DateTimeField::new(UPDATED_AT)),
        ],
        StoreProduct::default,
    )
}

impl StoreProduct {
    /// Find a `store_products` row by id. A `RegularTable::find`
    /// pass-through — `StoreProduct` has no cross-table dependents of its
    /// own. `Ok(None)` when absent.
    pub fn find(
        db: &mut Database,
        id: i32,
        deps: &HashSet<&'static str>,
    ) -> Result<Option<StoreProduct>, DbException> {
        store_product_table().find(db, id, deps)
    }

    /// Validate this listing against the source composite uniques that the
    /// ORM's DDL cannot express (the module docs): `UNIQUE(store_id,
    /// product_id)` and `UNIQUE(store_id, external_slug)` — the framework
    /// pattern for multi-field uniqueness (spider7's 2-field-uniqueness
    /// `validate` arms). An absent/empty `external_slug` skips the slug arm
    /// (the source unique is NULL-tolerant; the DDL column is nullable).
    pub fn validate(&self, db: &mut Database) -> Result<Validation, DbException> {
        let mut err = Validation::new();
        let tbl = store_product_table();
        if tbl.has_duplicates(db, self, &[STORE_ID, PRODUCT_ID])? {
            err.add_pair(PRODUCT_ID, "This product is already listed in this store");
        }
        if matches!(self.opt_field(EXTERNAL_SLUG), Some(Value::OptString(Some(s))) if !s.is_empty())
            && tbl.has_duplicates(db, self, &[STORE_ID, EXTERNAL_SLUG])?
        {
            err.add_pair(EXTERNAL_SLUG, "This slug is already taken in this store");
        }
        Ok(err)
    }
}

impl Model for StoreProduct {
    fn get_field(&self, name: &str) -> Value {
        match name {
            ID => Value::Int(self.id),
            STORE_ID => Value::Int(self.store_id),
            PRODUCT_ID => Value::Int(self.product_id),
            IS_VISIBLE => Value::Boolean(self.is_visible),
            SORT_ORDER => Value::Int(self.sort_order),
            EXTERNAL_SLUG => Value::OptString(self.external_slug.clone()),
            SEO_TITLE => Value::String(self.seo_title.clone()),
            SEO_DESCRIPTION => Value::String(self.seo_description.clone()),
            CREATED_AT => Value::DateTime(self.created_at),
            UPDATED_AT => Value::DateTime(self.updated_at),
            _ => Value::String(String::new()),
        }
    }

    fn set_field(&mut self, name: &str, value: Value) {
        match (name, value) {
            (ID, Value::Int(i)) => self.id = i,
            (STORE_ID, Value::Int(i)) => self.store_id = i,
            (PRODUCT_ID, Value::Int(i)) => self.product_id = i,
            (IS_VISIBLE, Value::Boolean(b)) => self.is_visible = b,
            (SORT_ORDER, Value::Int(i)) => self.sort_order = i,
            (EXTERNAL_SLUG, Value::OptString(s)) => self.external_slug = s,
            (SEO_TITLE, Value::String(s)) => self.seo_title = s,
            (SEO_DESCRIPTION, Value::String(s)) => self.seo_description = s,
            (CREATED_AT, Value::DateTime(d)) => self.created_at = d,
            (UPDATED_AT, Value::DateTime(d)) => self.updated_at = d,
            _ => {}
        }
    }

    fn opt_field(&self, name: &str) -> Option<Value> {
        match name {
            ID => Some(Value::Int(self.id)),
            STORE_ID => Some(Value::Int(self.store_id)),
            PRODUCT_ID => Some(Value::Int(self.product_id)),
            IS_VISIBLE => Some(Value::Boolean(self.is_visible)),
            SORT_ORDER => Some(Value::Int(self.sort_order)),
            EXTERNAL_SLUG => Some(Value::OptString(self.external_slug.clone())),
            SEO_TITLE => Some(Value::String(self.seo_title.clone())),
            SEO_DESCRIPTION => Some(Value::String(self.seo_description.clone())),
            CREATED_AT => Some(Value::DateTime(self.created_at)),
            UPDATED_AT => Some(Value::DateTime(self.updated_at)),
            _ => None,
        }
    }
}

impl DBModel for StoreProduct {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ddl_pins_the_generated_create_table_statement() {
        // Byte-for-byte pin of the generated DDL (myshop-port ticket 06):
        // the spec §5 `store_products` column list — plain `index`es on
        // `store_id` / `product_id` (the source composite uniques are app-
        // level, see the module docs), the boolean `is_visible`, the
        // nullable `external_slug`, and the NOT NULL `created_at` /
        // `updated_at` datetimes.
        assert_eq!(
            store_product_table().ddl_create(false, false),
            "create table store_products (\n    \
             id bigint  not null  primary key auto_increment,\n    \
             store_id bigint  not null  default 0,\n    \
             product_id int  not null  default 0,\n    \
             is_visible boolean not null default false,\n    \
             sort_order bigint  not null  default 0,\n    \
             external_slug varchar(200) default null,\n    \
             seo_title varchar(180) not null default '',\n    \
             seo_description varchar(320) not null default '',\n    \
             created_at datetime  not null default '1970-01-01 00:00:00',\n    \
             updated_at datetime  not null default '1970-01-01 00:00:00',\n     \
             index store_id(store_id),\n     \
             index product_id(product_id)\n\
             ) default character set utf8 engine=InnoDB"
        );
    }

    #[test]
    fn field_list_matches_the_spec_column_set() {
        let tbl = store_product_table();
        assert_eq!(tbl.proto_name(), "store_products");
        let fs = tbl.fields();
        assert_eq!(
            fs.len(),
            10,
            "spec §5 keeps exactly 10 store_products columns"
        );
        let names: Vec<String> = fs.iter().map(|f| f.name().to_string()).collect();
        assert_eq!(
            names,
            vec![
                "id",
                "store_id",
                "product_id",
                "is_visible",
                "sort_order",
                "external_slug",
                "seo_title",
                "seo_description",
                "created_at",
                "updated_at"
            ]
        );
        assert!(
            fs[1].as_any().downcast_ref::<BigIntField>()
                == Some(&BigIntField::new(STORE_ID, IndexMode::Multiple))
        );
        // The source `product_id` reference is a plain `integer` → `INT`
        // (the spec §5 typing table), not the `numeric(20,0)` `BIGINT`s
        // used by `id` / `store_id`.
        assert!(
            fs[2].as_any().downcast_ref::<IntField>()
                == Some(&IntField::new(PRODUCT_ID, IndexMode::Multiple))
        );
        assert!(
            fs[5].as_any().downcast_ref::<OptStringField>()
                == Some(&OptStringField::new(EXTERNAL_SLUG, 200).varchar(true))
        );
    }

    #[test]
    fn validate_is_clean_on_an_empty_database() {
        // The "No Connection" sentinel: no rows exist, so neither composite
        // unique can be violated (the live-DB duplicate arm is exercised by
        // the office product CRUD, ticket 13).
        let rec = StoreProduct {
            id: 0,
            store_id: 1,
            product_id: 2,
            external_slug: Some("widget".into()),
            ..StoreProduct::default()
        };
        let mut db = Database::empty();
        let err = rec.validate(&mut db).expect("validate must not error");
        assert!(err.is_empty(), "no duplicates on an empty database");
    }

    #[test]
    fn get_set_field_round_trips_every_column() {
        let mut sp = StoreProduct::default();
        sp.set_field(ID, Value::Int(11));
        sp.set_field(STORE_ID, Value::Int(1));
        sp.set_field(PRODUCT_ID, Value::Int(7));
        sp.set_field(IS_VISIBLE, Value::Boolean(true));
        sp.set_field(SORT_ORDER, Value::Int(3));
        sp.set_field(EXTERNAL_SLUG, Value::OptString(Some("widget".into())));
        sp.set_field(SEO_TITLE, Value::String("Widget | Demo".into()));
        sp.set_field(SEO_DESCRIPTION, Value::String("A great widget".into()));
        let ts = chrono::NaiveDate::from_ymd_opt(2026, 5, 1)
            .unwrap()
            .and_hms_opt(12, 0, 0)
            .unwrap();
        sp.set_field(CREATED_AT, Value::DateTime(ts));
        sp.set_field(UPDATED_AT, Value::DateTime(ts));
        assert_eq!(sp.get_field(ID), Value::Int(11));
        assert_eq!(sp.get_field(STORE_ID), Value::Int(1));
        assert_eq!(sp.get_field(PRODUCT_ID), Value::Int(7));
        assert_eq!(sp.get_field(IS_VISIBLE), Value::Boolean(true));
        assert_eq!(sp.get_field(SORT_ORDER), Value::Int(3));
        assert_eq!(
            sp.get_field(EXTERNAL_SLUG),
            Value::OptString(Some("widget".into()))
        );
        assert_eq!(
            sp.get_field(SEO_TITLE),
            Value::String("Widget | Demo".into())
        );
        assert_eq!(
            sp.get_field(SEO_DESCRIPTION),
            Value::String("A great widget".into())
        );
        assert_eq!(sp.get_field(CREATED_AT), Value::DateTime(ts));
        assert_eq!(sp.get_field(UPDATED_AT), Value::DateTime(ts));
    }
}
