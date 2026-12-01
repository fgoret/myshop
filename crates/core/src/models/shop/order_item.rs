//! The `order_items` table descriptor + `OrderItem` domain type — the spec §5
//! faithful-minimal port of the source `public.external_order_items` (DDL
//! source of record: `tonkla/vendiac-website/app/src/test/resources/schema.sql`),
//! re-typed for MySQL on the common ORM (myshop-port ticket 06).
//!
//! Source `external_order_items` columns kept (spec §5): `id`, `order_id`,
//! `product_id`, `product_name`, `billing_type`, `quantity`,
//! `unit_price_minor`, `line_total_minor`, `delivery_file_key`,
//! `created_at`. No dropped columns.
//!
//! Porting notes:
//! - **Price units** (spec §5): `unit_price_minor` / `line_total_minor` are
//!   minor currency units (the source `numeric(20,0)` unsigned CHECK columns
//!   → `BigIntField`, `BIGINT` per the spec §5 typing, on the ORM's `i32`
//!   int value pipeline); `product_name` / `billing_type` /
//!   `delivery_file_key` are the denormalized item snapshot the storefront
//!   order detail renders without joining `products` again.
//! - `id` / `order_id` are source `numeric(20,0)` and `quantity` source
//!   `bigint` → `BigIntField` (`BIGINT`, spec §5). `product_id` is the
//!   source's nullable plain `integer` reference → the stock `IntField`
//!   (`INT`) with its `default 0` DDL and the `0`-sentinel for absent
//!   (there is no nullable int field in the ORM; the source `CHECK …
//!   BETWEEN 0 AND …` makes `0` a valid sentinel value).
//! - `quantity` carries the source `DEFAULT '1'`; `billing_type` the source
//!   `DEFAULT 'one-time'` (spec §9.12 order items).
//!
//! Seeding convention (spec §5): `order_items` is seeded read-only by the
//! census (ticket 07); the app only inserts alongside its `orders` row
//! (the checkout `do_place`, ticket 10). Everything is read at both
//! surfaces.

use std::collections::HashSet;
use std::rc::Rc;

use super::bigint_field::BigIntField;
use chrono::NaiveDateTime;
use common::database::connection::Database;
use common::database::db_model::DBModel;
use common::database::field::{DateTimeField, IndexMode, IntField, StringField};
use common::database::table::RegularTable;
use common::framework::datetime_utils::ZERO;
use common::framework::model::{Model, Value};
use common::misc::DbException;

/// The `order_items` table proto name. Spec §5 (renamed from the source
/// `external_order_items` by dropping the `external_` prefix).
pub const PROTO_NAME: &str = "order_items";

/// The source column-name constants, in spec §5 order.
pub const ID: &str = "id";
pub const ORDER_ID: &str = "order_id";
pub const PRODUCT_ID: &str = "product_id";
pub const PRODUCT_NAME: &str = "product_name";
pub const BILLING_TYPE: &str = "billing_type";
pub const QUANTITY: &str = "quantity";
pub const UNIT_PRICE_MINOR: &str = "unit_price_minor";
pub const LINE_TOTAL_MINOR: &str = "line_total_minor";
pub const DELIVERY_FILE_KEY: &str = "delivery_file_key";
pub const CREATED_AT: &str = "created_at";

/// An `order_items` row. Mirrors the spec §5 `order_items` column list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OrderItem {
    /// Primary key. Mirrors column `id`.
    pub id: i32,
    /// The item's order. Mirrors column `order_id`.
    pub order_id: i32,
    /// The catalog product the item snapshots, or `0` when the source
    /// column was `NULL` (the `IntField` `0`-sentinel, see the module
    /// docs). Mirrors column `product_id`.
    pub product_id: i32,
    /// The product display name at purchase time (source NOT NULL).
    /// Mirrors column `product_name`.
    pub product_name: String,
    /// The billing type at purchase time (source default `'one-time'`).
    /// Mirrors column `billing_type`.
    pub billing_type: String,
    /// The purchased quantity (source default `1`). Mirrors column
    /// `quantity`.
    pub quantity: i32,
    /// The per-unit price in **minor** units (source default `0`). Mirrors
    /// column `unit_price_minor`.
    pub unit_price_minor: i32,
    /// The line total in **minor** units (source default `0`). Mirrors
    /// column `line_total_minor`.
    pub line_total_minor: i32,
    /// The delivery file key for digital items (source NOT NULL, default
    /// `''`). Mirrors column `delivery_file_key`.
    pub delivery_file_key: String,
    /// The row creation timestamp. Mirrors column `created_at`.
    pub created_at: NaiveDateTime,
}

impl Default for OrderItem {
    fn default() -> Self {
        Self {
            id: 0,
            order_id: 0,
            product_id: 0,
            product_name: String::new(),
            // Source DDL defaults: `billing_type … DEFAULT 'one-time'`,
            // `quantity … DEFAULT '1'`.
            billing_type: "one-time".into(),
            quantity: 1,
            unit_price_minor: 0,
            line_total_minor: 0,
            delivery_file_key: String::new(),
            created_at: ZERO,
        }
    }
}

/// The `order_items` table descriptor. The spec §5 column list re-typed for
/// the common ORM: a primary `BigIntField` `id`; `order_id` as a plain
/// indexed `BigIntField`; the `product_id` sentinel `INT`; the snapshot
/// string columns
/// with their source defaults; the minor-unit amount columns; and the NOT
/// NULL `created_at` datetime.
pub fn order_item_table() -> RegularTable<OrderItem> {
    RegularTable::new(
        PROTO_NAME,
        vec![
            Rc::new(BigIntField::new(ID, IndexMode::Primary)),
            Rc::new(BigIntField::new(ORDER_ID, IndexMode::Multiple)),
            Rc::new(IntField::new(PRODUCT_ID, IndexMode::NotIndexed)),
            Rc::new(StringField::new(PRODUCT_NAME, 180).varchar(true)),
            Rc::new(
                StringField::new(BILLING_TYPE, 24)
                    .varchar(true)
                    .default(Some("one-time".into())),
            ),
            Rc::new(BigIntField::new(QUANTITY, IndexMode::NotIndexed).default(1)),
            Rc::new(BigIntField::new(UNIT_PRICE_MINOR, IndexMode::NotIndexed)),
            Rc::new(BigIntField::new(LINE_TOTAL_MINOR, IndexMode::NotIndexed)),
            Rc::new(StringField::new(DELIVERY_FILE_KEY, 500).varchar(true)),
            Rc::new(DateTimeField::new(CREATED_AT)),
        ],
        OrderItem::default,
    )
}

impl OrderItem {
    /// Find an `order_items` row by id. A `RegularTable::find`
    /// pass-through — `OrderItem` has no cross-table dependents of its own.
    /// `Ok(None)` when absent.
    pub fn find(
        db: &mut Database,
        id: i32,
        deps: &HashSet<&'static str>,
    ) -> Result<Option<OrderItem>, DbException> {
        order_item_table().find(db, id, deps)
    }
}

impl Model for OrderItem {
    fn get_field(&self, name: &str) -> Value {
        match name {
            ID => Value::Int(self.id),
            ORDER_ID => Value::Int(self.order_id),
            PRODUCT_ID => Value::Int(self.product_id),
            PRODUCT_NAME => Value::String(self.product_name.clone()),
            BILLING_TYPE => Value::String(self.billing_type.clone()),
            QUANTITY => Value::Int(self.quantity),
            UNIT_PRICE_MINOR => Value::Int(self.unit_price_minor),
            LINE_TOTAL_MINOR => Value::Int(self.line_total_minor),
            DELIVERY_FILE_KEY => Value::String(self.delivery_file_key.clone()),
            CREATED_AT => Value::DateTime(self.created_at),
            _ => Value::String(String::new()),
        }
    }

    fn set_field(&mut self, name: &str, value: Value) {
        match (name, value) {
            (ID, Value::Int(i)) => self.id = i,
            (ORDER_ID, Value::Int(i)) => self.order_id = i,
            (PRODUCT_ID, Value::Int(i)) => self.product_id = i,
            (PRODUCT_NAME, Value::String(s)) => self.product_name = s,
            (BILLING_TYPE, Value::String(s)) => self.billing_type = s,
            (QUANTITY, Value::Int(i)) => self.quantity = i,
            (UNIT_PRICE_MINOR, Value::Int(i)) => self.unit_price_minor = i,
            (LINE_TOTAL_MINOR, Value::Int(i)) => self.line_total_minor = i,
            (DELIVERY_FILE_KEY, Value::String(s)) => self.delivery_file_key = s,
            (CREATED_AT, Value::DateTime(d)) => self.created_at = d,
            _ => {}
        }
    }

    fn opt_field(&self, name: &str) -> Option<Value> {
        match name {
            ID => Some(Value::Int(self.id)),
            ORDER_ID => Some(Value::Int(self.order_id)),
            PRODUCT_ID => Some(Value::Int(self.product_id)),
            PRODUCT_NAME => Some(Value::String(self.product_name.clone())),
            BILLING_TYPE => Some(Value::String(self.billing_type.clone())),
            QUANTITY => Some(Value::Int(self.quantity)),
            UNIT_PRICE_MINOR => Some(Value::Int(self.unit_price_minor)),
            LINE_TOTAL_MINOR => Some(Value::Int(self.line_total_minor)),
            DELIVERY_FILE_KEY => Some(Value::String(self.delivery_file_key.clone())),
            CREATED_AT => Some(Value::DateTime(self.created_at)),
            _ => None,
        }
    }
}

impl DBModel for OrderItem {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ddl_pins_the_generated_create_table_statement() {
        // Byte-for-byte pin of the generated DDL (myshop-port ticket 06):
        // the spec §5 `order_items` column list — the snapshot string
        // columns with their source defaults (`'one-time'`, quantity `1`),
        // the minor-unit amount columns, and the NOT NULL `created_at`.
        assert_eq!(
            order_item_table().ddl_create(false, false),
            "create table order_items (\n    \
             id bigint  not null  primary key auto_increment,\n    \
             order_id bigint  not null  default 0,\n    \
             product_id int  not null  default 0,\n    \
             product_name varchar(180) not null default '',\n    \
             billing_type varchar(24) not null default 'one-time',\n    \
             quantity bigint  not null  default 1,\n    \
             unit_price_minor bigint  not null  default 0,\n    \
             line_total_minor bigint  not null  default 0,\n    \
             delivery_file_key varchar(500) not null default '',\n    \
             created_at datetime  not null default '1970-01-01 00:00:00',\n     \
             index order_id(order_id)\n\
             ) default character set utf8 engine=InnoDB"
        );
    }

    #[test]
    fn field_list_matches_the_spec_column_set() {
        let tbl = order_item_table();
        assert_eq!(tbl.proto_name(), "order_items");
        let fs = tbl.fields();
        assert_eq!(fs.len(), 10, "spec §5 keeps exactly 10 order_items columns");
        let names: Vec<String> = fs.iter().map(|f| f.name().to_string()).collect();
        assert_eq!(
            names,
            vec![
                "id",
                "order_id",
                "product_id",
                "product_name",
                "billing_type",
                "quantity",
                "unit_price_minor",
                "line_total_minor",
                "delivery_file_key",
                "created_at"
            ]
        );
        assert!(
            fs[1].as_any().downcast_ref::<BigIntField>()
                == Some(&BigIntField::new(ORDER_ID, IndexMode::Multiple))
        );
        // The source `product_id` reference is a plain nullable `integer`
        // → `INT` (the spec §5 typing table), not a `numeric(20,0)`.
        assert!(
            fs[2].as_any().downcast_ref::<IntField>()
                == Some(&IntField::new(PRODUCT_ID, IndexMode::NotIndexed))
        );
    }

    #[test]
    fn fresh_item_defaults_carry_the_source_snapshot_values() {
        let i = OrderItem::default();
        assert_eq!(i.billing_type, "one-time");
        assert_eq!(i.quantity, 1);
        assert_eq!(i.unit_price_minor, 0);
        assert_eq!(i.line_total_minor, 0);
        assert_eq!(
            i.product_id, 0,
            "absent product reference is the 0 sentinel"
        );
        assert!(i.delivery_file_key.is_empty());
    }

    #[test]
    fn get_set_field_round_trips_every_column() {
        let mut i = OrderItem::default();
        let ts = chrono::NaiveDate::from_ymd_opt(2026, 11, 30)
            .unwrap()
            .and_hms_opt(20, 5, 9)
            .unwrap();
        i.set_field(ID, Value::Int(4));
        i.set_field(ORDER_ID, Value::Int(9));
        i.set_field(PRODUCT_ID, Value::Int(3));
        i.set_field(PRODUCT_NAME, Value::String("Widget".into()));
        i.set_field(BILLING_TYPE, Value::String("one-time".into()));
        i.set_field(QUANTITY, Value::Int(2));
        i.set_field(UNIT_PRICE_MINOR, Value::Int(1999));
        i.set_field(LINE_TOTAL_MINOR, Value::Int(3998));
        i.set_field(DELIVERY_FILE_KEY, Value::String("files/widget.zip".into()));
        i.set_field(CREATED_AT, Value::DateTime(ts));
        assert_eq!(i.get_field(ID), Value::Int(4));
        assert_eq!(i.get_field(ORDER_ID), Value::Int(9));
        assert_eq!(i.get_field(PRODUCT_ID), Value::Int(3));
        assert_eq!(i.get_field(PRODUCT_NAME), Value::String("Widget".into()));
        assert_eq!(i.get_field(BILLING_TYPE), Value::String("one-time".into()));
        assert_eq!(i.get_field(QUANTITY), Value::Int(2));
        assert_eq!(i.get_field(UNIT_PRICE_MINOR), Value::Int(1999));
        assert_eq!(i.get_field(LINE_TOTAL_MINOR), Value::Int(3998));
        assert_eq!(
            i.get_field(DELIVERY_FILE_KEY),
            Value::String("files/widget.zip".into())
        );
        assert_eq!(i.get_field(CREATED_AT), Value::DateTime(ts));
    }
}
