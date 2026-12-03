//! The `products` table descriptor + `Product` domain type — the spec §5
//! faithful-minimal port of the source `public.products` (DDL source of
//! record: the source app's test-resources `schema.sql`),
//! re-typed for MySQL on the common ORM (myshop-port ticket 06).
//!
//! Source `products` columns kept (spec §5): `id`, `product_id`, `name`,
//! `description`, `price` (`DECIMAL(15,2)`), `billing`, `image`, `file`,
//! `created_at`, `updated_at`. Dropped (out-of-scope reference, spec §5):
//! `seller_id` (→ `public.users`).
//!
//! Porting notes:
//! - **Price units** (spec §5): `products.price` stays in **major** units
//!   (`DECIMAL(15,2)`) — the order amounts are all minor units; the checkout
//!   converts at order placement via [`super::price::major_to_minor`].
//! - **Product → image link** (spec §5 note, source semantics per research
//!   01): `products.image` carries `storefront-media:<media row id>` — **not**
//!   the media `storage_key` (one media row per product, `slot = 'product'`);
//!   the storefront detail page (ticket 09) resolves the row id from that
//!   reference string.
//! - The source `price CHECK (price >= 0)` is a column check with no ORM
//!   analog; non-negative prices are the office's validation concern (the
//!   conversion helper already refuses negatives).
//! - **`id` typing**: unlike the other catalog tables, the source
//!   `products.id` is a plain `integer` (not `numeric(20,0)`), so the spec
//!   §5 typing table leaves it `INT` (the stock `IntField`) rather than
//!   `BIGINT` (the source's `products__id__seq` is a `bigint` sequence, but
//!   the spec's "sequences → AUTO_INCREMENT" rule drops the sequence type).
//!
//! Write path (spec §5): the office writes `products`; everything is read at
//! both surfaces.

use std::collections::HashSet;
use std::rc::Rc;

use chrono::NaiveDateTime;
use common::database::connection::Database;
use common::database::db_model::DBModel;
use common::database::field::{
    IndexMode, IntField, OptDateTimeField, OptDecimalField, OptStringField, TextField,
};
use common::database::table::RegularTable;
use common::framework::model::{Model, Value};
use common::misc::DbException;
use rust_decimal::Decimal;

/// The `products` table proto name. Unchanged from the source (the source
/// `products` table never carried the `external_` prefix).
pub const PROTO_NAME: &str = "products";

/// The source column-name constants, in spec §5 order.
pub const ID: &str = "id";
pub const PRODUCT_ID: &str = "product_id";
pub const NAME: &str = "name";
pub const DESCRIPTION: &str = "description";
pub const PRICE: &str = "price";
pub const BILLING: &str = "billing";
pub const IMAGE: &str = "image";
pub const FILE: &str = "file";
pub const CREATED_AT: &str = "created_at";
pub const UPDATED_AT: &str = "updated_at";

/// The `storefront_media` reference prefix carried in `products.image`
/// (spec §5 note): the column holds `<prefix><media row id>`, resolved
/// against `storefront_media` at the detail page (ticket 09).
pub const IMAGE_MEDIA_PREFIX: &str = "storefront-media:";

/// A `products` row. Mirrors the spec §5 `products` column list.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Product {
    /// Primary key. Mirrors column `id`.
    pub id: i32,
    /// The source external product reference (nullable in the source).
    /// Mirrors column `product_id`.
    pub product_id: Option<String>,
    /// The product display name (nullable in the source). Mirrors column
    /// `name`.
    pub name: Option<String>,
    /// The product description. Mirrors column `description` (the source
    /// column is nullable; the framework's `TextField` carries an empty
    /// string for absent text).
    pub description: String,
    /// The product price in **major** currency units (`DECIMAL(15,2)`), or
    /// `None` when the source column is `NULL`. Mirrors column `price`.
    pub price: Option<Decimal>,
    /// The billing type (source values like `'one-time'`; nullable in the
    /// source). Mirrors column `billing`.
    pub billing: Option<String>,
    /// The product image reference: `storefront-media:<media row id>` (spec
    /// §5 note), or `None` when the source column is `NULL`. Mirrors column
    /// `image`.
    pub image: Option<String>,
    /// The delivery file key for digital products. Mirrors column `file`.
    pub file: Option<String>,
    /// The row creation timestamp (nullable in the source). Mirrors column
    /// `created_at`.
    pub created_at: Option<NaiveDateTime>,
    /// The last-update timestamp (nullable in the source). Mirrors column
    /// `updated_at`.
    pub updated_at: Option<NaiveDateTime>,
}

/// Builds the `storefront-media:<id>` image reference for a media row (spec
/// §5 note) — the office's product create (ticket 13) writes the reference
/// with this helper.
pub fn image_reference(media_id: i32) -> String {
    format!("{IMAGE_MEDIA_PREFIX}{media_id}")
}

/// Resolves a `products.image` reference to the `storefront_media` row id —
/// `Some(id)` when the column holds the `storefront-media:<id>` form,
/// `None` for an absent or differently-shaped value (spec §5 note; the
/// detail page, ticket 09, uses this).
pub fn image_reference_id(image: &str) -> Option<i32> {
    image.strip_prefix(IMAGE_MEDIA_PREFIX)?.parse().ok()
}

/// The `products` table descriptor. The spec §5 column list re-typed for the
/// common ORM: a primary `IntField` `id`; the source-nullable `varchar`
/// columns as `OptStringField`; `description` as a `TextField`; `price` as
/// `DECIMAL(15,2)` (`OptDecimalField` — the source column is nullable); and
/// the source-nullable `created_at` / `updated_at` datetimes.
pub fn product_table() -> RegularTable<Product> {
    RegularTable::new(
        PROTO_NAME,
        vec![
            Rc::new(IntField::new(ID, IndexMode::Primary)),
            Rc::new(OptStringField::new(PRODUCT_ID, 50).varchar(true)),
            Rc::new(OptStringField::new(NAME, 255).varchar(true)),
            Rc::new(TextField::new(DESCRIPTION)),
            Rc::new(OptDecimalField::new(PRICE, 15, 2)),
            Rc::new(OptStringField::new(BILLING, 24).varchar(true)),
            Rc::new(OptStringField::new(IMAGE, 255).varchar(true)),
            Rc::new(OptStringField::new(FILE, 500).varchar(true)),
            Rc::new(OptDateTimeField::new(CREATED_AT)),
            Rc::new(OptDateTimeField::new(UPDATED_AT)),
        ],
        Product::default,
    )
}

impl Product {
    /// Find a `products` row by id. A `RegularTable::find` pass-through —
    /// `Product` has no cross-table dependents of its own. `Ok(None)` when
    /// absent.
    pub fn find(
        db: &mut Database,
        id: i32,
        deps: &HashSet<&'static str>,
    ) -> Result<Option<Product>, DbException> {
        product_table().find(db, id, deps)
    }
}

impl Model for Product {
    fn get_field(&self, name: &str) -> Value {
        match name {
            ID => Value::Int(self.id),
            PRODUCT_ID => Value::OptString(self.product_id.clone()),
            NAME => Value::OptString(self.name.clone()),
            DESCRIPTION => Value::String(self.description.clone()),
            PRICE => Value::OptDecimal(self.price),
            BILLING => Value::OptString(self.billing.clone()),
            IMAGE => Value::OptString(self.image.clone()),
            FILE => Value::OptString(self.file.clone()),
            CREATED_AT => Value::OptDateTime(self.created_at),
            UPDATED_AT => Value::OptDateTime(self.updated_at),
            _ => Value::String(String::new()),
        }
    }

    fn set_field(&mut self, name: &str, value: Value) {
        match (name, value) {
            (ID, Value::Int(i)) => self.id = i,
            (PRODUCT_ID, Value::OptString(s)) => self.product_id = s,
            (NAME, Value::OptString(s)) => self.name = s,
            (DESCRIPTION, Value::String(s)) => self.description = s,
            (PRICE, Value::OptDecimal(d)) => self.price = d,
            (BILLING, Value::OptString(s)) => self.billing = s,
            (IMAGE, Value::OptString(s)) => self.image = s,
            (FILE, Value::OptString(s)) => self.file = s,
            (CREATED_AT, Value::OptDateTime(d)) => self.created_at = d,
            (UPDATED_AT, Value::OptDateTime(d)) => self.updated_at = d,
            _ => {}
        }
    }

    fn opt_field(&self, name: &str) -> Option<Value> {
        match name {
            ID => Some(Value::Int(self.id)),
            PRODUCT_ID => Some(Value::OptString(self.product_id.clone())),
            NAME => Some(Value::OptString(self.name.clone())),
            DESCRIPTION => Some(Value::String(self.description.clone())),
            PRICE => Some(Value::OptDecimal(self.price)),
            BILLING => Some(Value::OptString(self.billing.clone())),
            IMAGE => Some(Value::OptString(self.image.clone())),
            FILE => Some(Value::OptString(self.file.clone())),
            CREATED_AT => Some(Value::OptDateTime(self.created_at)),
            UPDATED_AT => Some(Value::OptDateTime(self.updated_at)),
            _ => None,
        }
    }
}

impl DBModel for Product {}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    #[test]
    fn ddl_pins_the_generated_create_table_statement() {
        // Byte-for-byte pin of the generated DDL (myshop-port ticket 06):
        // the spec §5 `products` column list — `price DECIMAL(15,2)`, the
        // source-nullable `varchar` columns, the `text` `description`, and
        // the nullable timestamps.
        assert_eq!(
            product_table().ddl_create(false, false),
            "create table products (\n    \
             id int  not null  primary key auto_increment,\n    \
             product_id varchar(50) default null,\n    \
             name varchar(255) default null,\n    \
             description text not null,\n    \
             price decimal(15, 2) default null,\n    \
             billing varchar(24) default null,\n    \
             image varchar(255) default null,\n    \
             file varchar(500) default null,\n    \
             created_at datetime,\n    \
             updated_at datetime\n\
             ) default character set utf8 engine=InnoDB"
        );
    }

    #[test]
    fn field_list_matches_the_spec_column_set() {
        let tbl = product_table();
        assert_eq!(tbl.proto_name(), "products");
        let fs = tbl.fields();
        assert_eq!(fs.len(), 10, "spec §5 keeps exactly 10 products columns");
        // The `seller_id` reference column is dropped (out of scope, →
        // `public.users` in the source).
        let names: Vec<String> = fs.iter().map(|f| f.name().to_string()).collect();
        assert_eq!(
            names,
            vec![
                "id",
                "product_id",
                "name",
                "description",
                "price",
                "billing",
                "image",
                "file",
                "created_at",
                "updated_at"
            ]
        );
        assert!(
            fs[4].as_any().downcast_ref::<OptDecimalField>()
                == Some(&OptDecimalField::new(PRICE, 15, 2))
        );
    }

    #[test]
    fn the_image_reference_is_a_media_row_id_not_a_storage_key() {
        // Spec §5 note (research 01 source semantics): `products.image`
        // carries `storefront-media:<media row id>` — one media row per
        // product, `slot = 'product'`.
        assert_eq!(image_reference(42), "storefront-media:42");
        assert_eq!(image_reference_id("storefront-media:42"), Some(42));
        assert_eq!(
            image_reference_id("media/abc123.png"),
            None,
            "a raw storage key is not a media reference"
        );
        assert_eq!(image_reference_id(""), None);
        assert_eq!(
            image_reference_id("storefront-media:"),
            None,
            "an empty id is not a reference"
        );
        assert_eq!(
            image_reference_id("storefront-media:42x"),
            None,
            "a malformed id is not a reference"
        );
    }

    #[test]
    fn defaults_leave_the_source_nullable_columns_absent() {
        let p = Product::default();
        assert!(p.product_id.is_none());
        assert!(p.name.is_none());
        assert!(p.price.is_none());
        assert!(p.image.is_none());
        assert!(p.created_at.is_none());
        assert!(p.updated_at.is_none());
    }

    #[test]
    fn populate_null_cells_leaves_the_option_columns_none() {
        use common::database::row::NamedRow;

        // A `products` row whose nullable columns are SQL NULL: the `Opt*`
        // fields must land as `None` on the model (not empty strings or
        // sentinels) — this is the `RegularTable::populate` pass-through
        // that `Product::find` runs for every row it reads.
        let row = NamedRow::new(&[
            (ID.into(), Some("1".into())),
            (PRODUCT_ID.into(), None),
            (NAME.into(), None),
            (DESCRIPTION.into(), Some("Lamp".into())),
            (PRICE.into(), None),
            (BILLING.into(), None),
            (IMAGE.into(), None),
            (FILE.into(), None),
            (CREATED_AT.into(), Some("2018-04-10 12:34:56".into())),
            (UPDATED_AT.into(), None),
        ]);
        let mut p = Product::default();
        product_table().populate(&row, &mut p).unwrap();
        assert_eq!(p.id, 1);
        assert!(p.product_id.is_none());
        assert!(p.name.is_none());
        assert_eq!(p.description, "Lamp");
        assert!(p.price.is_none());
        assert!(p.billing.is_none());
        assert!(p.image.is_none());
        assert!(p.file.is_none());
        assert!(p.created_at.is_some());
        assert!(p.updated_at.is_none());

        // The non-NULL arms land real values.
        let row = NamedRow::new(&[
            (ID.into(), Some("2".into())),
            (PRODUCT_ID.into(), Some("ext-9".into())),
            (NAME.into(), Some("Widget".into())),
            (DESCRIPTION.into(), Some("A widget".into())),
            (PRICE.into(), Some("19.99".into())),
            (BILLING.into(), Some("one-time".into())),
            (IMAGE.into(), Some("storefront-media:42".into())),
            (FILE.into(), None),
            (CREATED_AT.into(), Some("2018-04-10 12:34:56".into())),
            (UPDATED_AT.into(), Some("2018-04-10 12:34:56".into())),
        ]);
        let mut p = Product::default();
        product_table().populate(&row, &mut p).unwrap();
        assert_eq!(p.product_id, Some("ext-9".into()));
        assert_eq!(p.name, Some("Widget".into()));
        assert_eq!(p.price, Some(Decimal::new(1999, 2)));
        assert_eq!(p.billing, Some("one-time".into()));
        assert_eq!(p.image, Some(image_reference(42)));
        assert!(p.file.is_none());
        assert!(p.updated_at.is_some());
    }

    #[test]
    fn get_set_field_round_trips_every_column() {
        let mut p = Product::default();
        let ts = NaiveDate::from_ymd_opt(2026, 5, 1)
            .unwrap()
            .and_hms_opt(10, 0, 0)
            .unwrap();
        p.set_field(ID, Value::Int(3));
        p.set_field(PRODUCT_ID, Value::OptString(Some("ext-9".into())));
        p.set_field(NAME, Value::OptString(Some("Widget".into())));
        p.set_field(DESCRIPTION, Value::String("A widget".into()));
        p.set_field(PRICE, Value::OptDecimal(Some(Decimal::new(1999, 2))));
        p.set_field(BILLING, Value::OptString(Some("one-time".into())));
        p.set_field(IMAGE, Value::OptString(Some(image_reference(42))));
        p.set_field(FILE, Value::OptString(Some("files/widget.zip".into())));
        p.set_field(CREATED_AT, Value::OptDateTime(Some(ts)));
        p.set_field(UPDATED_AT, Value::OptDateTime(Some(ts)));
        assert_eq!(p.get_field(ID), Value::Int(3));
        assert_eq!(
            p.get_field(PRODUCT_ID),
            Value::OptString(Some("ext-9".into()))
        );
        assert_eq!(p.get_field(NAME), Value::OptString(Some("Widget".into())));
        assert_eq!(p.get_field(DESCRIPTION), Value::String("A widget".into()));
        assert_eq!(
            p.get_field(PRICE),
            Value::OptDecimal(Some(Decimal::new(1999, 2)))
        );
        assert_eq!(
            p.get_field(BILLING),
            Value::OptString(Some("one-time".into()))
        );
        assert_eq!(
            p.get_field(IMAGE),
            Value::OptString(Some("storefront-media:42".into()))
        );
        assert_eq!(
            p.get_field(FILE),
            Value::OptString(Some("files/widget.zip".into()))
        );
        assert_eq!(p.get_field(CREATED_AT), Value::OptDateTime(Some(ts)));
        assert_eq!(p.get_field(UPDATED_AT), Value::OptDateTime(Some(ts)));
    }
}
