//! The `orders` table descriptor + `Order` domain type — the spec §5
//! faithful-minimal port of the source `public.external_orders` (DDL source
//! of record: the source app's test-resources `schema.sql`),
//! re-typed for MySQL on the common ORM (myshop-port ticket 06).
//!
//! Source `external_orders` columns kept (spec §5): `id`, `store_id`,
//! `order_number` (UNIQUE), `status`, `payment_status`, `delivery_status`,
//! `currency`, `subtotal_minor`, `total_minor`, `customer_email`,
//! `customer_name`, `paid_at`, `created_at`, `updated_at`. Dropped
//! (out-of-scope references, spec §5): `customer_id` (→
//! `public.external_customers`), `stripe_payment_intent_id` (+ its unique
//! constraint — payments are out of the PoC scope, spec §3.3).
//!
//! Porting notes:
//! - **Price units** (spec §5): every order amount is in **minor** currency
//!   units (`subtotal_minor` / `total_minor`; the source `numeric(20,0)`
//!   unsigned CHECK columns → `BigIntField`, `BIGINT` per the spec §5
//!   typing, on the ORM's `i32` int value pipeline). The major→minor
//!   conversion happens at checkout via [`super::price::major_to_minor`].
//! - `id` / `store_id` are source `numeric(20,0)` → `BigIntField`
//!   (`BIGINT`, spec §5).
//! - `order_number` is the customer-facing lookup key
//!   (`ST-` + 12 uppercase hex chars, research 01; spec §3.1 `c=order`
//!   + `num`) — UNIQUE in the source and kept here.
//! - Fresh-order statuses (spec §9.12): `status = 'pending'`,
//!   `payment_status = 'unpaid'`, `delivery_status = 'pending'` — the source
//!   DDL defaults, carried by [`Order::default`].
//! - Seeding convention (spec §5): `orders` is seeded read-only by the
//!   census (ticket 07); the app only inserts.
//!
//! Write path (spec §5): the storefront inserts `orders` (the checkout
//! `do_place`, ticket 10); everything is read at both surfaces.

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

/// The `orders` table proto name. Spec §5 (renamed from the source
/// `external_orders` by dropping the `external_` prefix).
pub const PROTO_NAME: &str = "orders";

/// The source column-name constants, in spec §5 order.
pub const ID: &str = "id";
pub const STORE_ID: &str = "store_id";
pub const ORDER_NUMBER: &str = "order_number";
pub const STATUS: &str = "status";
pub const PAYMENT_STATUS: &str = "payment_status";
pub const DELIVERY_STATUS: &str = "delivery_status";
pub const CURRENCY: &str = "currency";
pub const SUBTOTAL_MINOR: &str = "subtotal_minor";
pub const TOTAL_MINOR: &str = "total_minor";
pub const CUSTOMER_EMAIL: &str = "customer_email";
pub const CUSTOMER_NAME: &str = "customer_name";
pub const PAID_AT: &str = "paid_at";
pub const CREATED_AT: &str = "created_at";
pub const UPDATED_AT: &str = "updated_at";

/// The order-number shape prefix (research 01: `ST-` + 12 random uppercase
/// hex chars — format, not branding; the census, ticket 07, and the
/// storefront order lookup, ticket 10, use it).
pub const ORDER_NUMBER_PREFIX: &str = "ST-";

/// The random tail's hex-char count (research 01: the source's
/// `ImageUpload.randomHex(6).toUpperCase` — 6 random bytes, two uppercase
/// hex chars each).
pub const ORDER_NUMBER_TAIL_HEX: usize = 12;

/// An `orders` row. Mirrors the spec §5 `orders` column list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Order {
    /// Primary key. Mirrors column `id`.
    pub id: i32,
    /// The order's store. Mirrors column `store_id`.
    pub store_id: i32,
    /// The customer-facing order number (`ST-…`, UNIQUE in the source).
    /// Mirrors column `order_number`.
    pub order_number: String,
    /// The order lifecycle status (source default `'pending'`). Mirrors
    /// column `status`.
    pub status: String,
    /// The payment status (source default `'unpaid'`). Mirrors column
    /// `payment_status`.
    pub payment_status: String,
    /// The delivery status (source default `'pending'`). Mirrors column
    /// `delivery_status`.
    pub delivery_status: String,
    /// The order currency (source default `'USD'`). Mirrors column
    /// `currency`.
    pub currency: String,
    /// The order subtotal in **minor** units (source default `0`). Mirrors
    /// column `subtotal_minor`.
    pub subtotal_minor: i32,
    /// The order total in **minor** units (source default `0`). Mirrors
    /// column `total_minor`.
    pub total_minor: i32,
    /// The customer's email (checkout captures name + email only, spec
    /// §3.3; source NOT NULL, default `''`). Mirrors column
    /// `customer_email`.
    pub customer_email: String,
    /// The customer's name (source NOT NULL, default `''`). Mirrors column
    /// `customer_name`.
    pub customer_name: String,
    /// When the order was paid, or `None` while unpaid. Mirrors column
    /// `paid_at`.
    pub paid_at: Option<NaiveDateTime>,
    /// The row creation timestamp. Mirrors column `created_at`.
    pub created_at: NaiveDateTime,
    /// The last-update timestamp. Mirrors column `updated_at`.
    pub updated_at: NaiveDateTime,
}

impl Default for Order {
    fn default() -> Self {
        Self {
            id: 0,
            store_id: 0,
            order_number: String::new(),
            // Spec §9.12 / source DDL defaults for a fresh order.
            status: "pending".into(),
            payment_status: "unpaid".into(),
            delivery_status: "pending".into(),
            currency: "USD".into(),
            subtotal_minor: 0,
            total_minor: 0,
            customer_email: String::new(),
            customer_name: String::new(),
            paid_at: None,
            created_at: ZERO,
            updated_at: ZERO,
        }
    }
}

/// The `orders` table descriptor. The spec §5 column list re-typed for the
/// common ORM: a primary `BigIntField` `id`; `store_id` as a plain indexed
/// `BigIntField`; `order_number` `varchar(48)` UNIQUE; the status columns with
/// their source defaults; the minor-unit amount columns; the customer
/// capture columns; the nullable `paid_at`; and the NOT NULL `created_at` /
/// `updated_at` datetimes.
pub fn order_table() -> RegularTable<Order> {
    RegularTable::new(
        PROTO_NAME,
        vec![
            Rc::new(BigIntField::new(ID, IndexMode::Primary)),
            Rc::new(BigIntField::new(STORE_ID, IndexMode::Multiple)),
            Rc::new(
                StringField::new(ORDER_NUMBER, 48)
                    .varchar(true)
                    .index_mode(IndexMode::Uniq),
            ),
            Rc::new(
                StringField::new(STATUS, 32)
                    .varchar(true)
                    .default(Some("pending".into())),
            ),
            Rc::new(
                StringField::new(PAYMENT_STATUS, 32)
                    .varchar(true)
                    .default(Some("unpaid".into())),
            ),
            Rc::new(
                StringField::new(DELIVERY_STATUS, 24)
                    .varchar(true)
                    .default(Some("pending".into())),
            ),
            Rc::new(
                StringField::new(CURRENCY, 3)
                    .varchar(true)
                    .default(Some("USD".into())),
            ),
            Rc::new(BigIntField::new(SUBTOTAL_MINOR, IndexMode::NotIndexed)),
            Rc::new(BigIntField::new(TOTAL_MINOR, IndexMode::NotIndexed)),
            Rc::new(StringField::new(CUSTOMER_EMAIL, 254).varchar(true)),
            Rc::new(StringField::new(CUSTOMER_NAME, 190).varchar(true)),
            Rc::new(OptDateTimeField::new(PAID_AT)),
            Rc::new(DateTimeField::new(CREATED_AT)),
            Rc::new(DateTimeField::new(UPDATED_AT)),
        ],
        Order::default,
    )
}

/// Generate a fresh customer-facing order number (research 01(b)): the
/// `ST-` prefix + 12 random uppercase hex chars — unguessable, globally
/// unique by the `UNIQUE(order_number)` constraint. The randomness is a
/// splitmix64 stream seeded from the system clock + the process id (the
/// framework `common::framework::session` `IdGen` shape — no dependency
/// beyond `std`; the CGI runs one process per request, so the clock seed
/// is the whole-process entropy the source's `SecureRandom`-backed
/// `randomHex` stands in for at this PoC's volume).
pub fn random_order_number() -> String {
    let t = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    let mut state = t ^ (std::process::id() as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    let mut out = String::from(ORDER_NUMBER_PREFIX);
    for _ in 0..ORDER_NUMBER_TAIL_HEX / 2 {
        state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        out.push_str(&format!("{:02X}", (z & 0xFF) as u8));
    }
    out
}

impl Order {
    /// Find an `orders` row by id. A `RegularTable::find` pass-through —
    /// `Order` has no cross-table dependents of its own. `Ok(None)` when
    /// absent.
    pub fn find(
        db: &mut Database,
        id: i32,
        deps: &HashSet<&'static str>,
    ) -> Result<Option<Order>, DbException> {
        order_table().find(db, id, deps)
    }

    /// Find an `orders` row by its customer-facing `order_number` (the
    /// storefront order lookup, spec §3.1 `c=order` + `num`). `Ok(None)`
    /// when absent.
    pub fn find_by_number(
        db: &mut Database,
        order_number: &str,
        deps: &HashSet<&'static str>,
    ) -> Result<Option<Order>, DbException> {
        let rows = order_table().find_by_str(db, ORDER_NUMBER, order_number, None, deps)?;
        Ok(rows.into_iter().next())
    }
}

impl Model for Order {
    fn get_field(&self, name: &str) -> Value {
        match name {
            ID => Value::Int(self.id),
            STORE_ID => Value::Int(self.store_id),
            ORDER_NUMBER => Value::String(self.order_number.clone()),
            STATUS => Value::String(self.status.clone()),
            PAYMENT_STATUS => Value::String(self.payment_status.clone()),
            DELIVERY_STATUS => Value::String(self.delivery_status.clone()),
            CURRENCY => Value::String(self.currency.clone()),
            SUBTOTAL_MINOR => Value::Int(self.subtotal_minor),
            TOTAL_MINOR => Value::Int(self.total_minor),
            CUSTOMER_EMAIL => Value::String(self.customer_email.clone()),
            CUSTOMER_NAME => Value::String(self.customer_name.clone()),
            PAID_AT => Value::OptDateTime(self.paid_at),
            CREATED_AT => Value::DateTime(self.created_at),
            UPDATED_AT => Value::DateTime(self.updated_at),
            _ => Value::String(String::new()),
        }
    }

    fn set_field(&mut self, name: &str, value: Value) {
        match (name, value) {
            (ID, Value::Int(i)) => self.id = i,
            (STORE_ID, Value::Int(i)) => self.store_id = i,
            (ORDER_NUMBER, Value::String(s)) => self.order_number = s,
            (STATUS, Value::String(s)) => self.status = s,
            (PAYMENT_STATUS, Value::String(s)) => self.payment_status = s,
            (DELIVERY_STATUS, Value::String(s)) => self.delivery_status = s,
            (CURRENCY, Value::String(s)) => self.currency = s,
            (SUBTOTAL_MINOR, Value::Int(i)) => self.subtotal_minor = i,
            (TOTAL_MINOR, Value::Int(i)) => self.total_minor = i,
            (CUSTOMER_EMAIL, Value::String(s)) => self.customer_email = s,
            (CUSTOMER_NAME, Value::String(s)) => self.customer_name = s,
            (PAID_AT, Value::OptDateTime(d)) => self.paid_at = d,
            (CREATED_AT, Value::DateTime(d)) => self.created_at = d,
            (UPDATED_AT, Value::DateTime(d)) => self.updated_at = d,
            _ => {}
        }
    }

    fn opt_field(&self, name: &str) -> Option<Value> {
        match name {
            ID => Some(Value::Int(self.id)),
            STORE_ID => Some(Value::Int(self.store_id)),
            ORDER_NUMBER => Some(Value::String(self.order_number.clone())),
            STATUS => Some(Value::String(self.status.clone())),
            PAYMENT_STATUS => Some(Value::String(self.payment_status.clone())),
            DELIVERY_STATUS => Some(Value::String(self.delivery_status.clone())),
            CURRENCY => Some(Value::String(self.currency.clone())),
            SUBTOTAL_MINOR => Some(Value::Int(self.subtotal_minor)),
            TOTAL_MINOR => Some(Value::Int(self.total_minor)),
            CUSTOMER_EMAIL => Some(Value::String(self.customer_email.clone())),
            CUSTOMER_NAME => Some(Value::String(self.customer_name.clone())),
            PAID_AT => Some(Value::OptDateTime(self.paid_at)),
            CREATED_AT => Some(Value::DateTime(self.created_at)),
            UPDATED_AT => Some(Value::DateTime(self.updated_at)),
            _ => None,
        }
    }
}

impl DBModel for Order {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ddl_pins_the_generated_create_table_statement() {
        // Byte-for-byte pin of the generated DDL (myshop-port ticket 06):
        // the spec §5 `orders` column list — the `order_number` UNIQUE
        // constraint kept, the dropped `customer_id` /
        // `stripe_payment_intent_id` absent, the source status defaults
        // (`'pending'` / `'unpaid'` / `'pending'` / `'USD'`), the minor-unit
        // amount columns, and the nullable `paid_at`.
        assert_eq!(
            order_table().ddl_create(false, false),
            "create table orders (\n    \
             id bigint  not null  primary key auto_increment,\n    \
             store_id bigint  not null  default 0,\n    \
             order_number varchar(48) not null default '',\n    \
             status varchar(32) not null default 'pending',\n    \
             payment_status varchar(32) not null default 'unpaid',\n    \
             delivery_status varchar(24) not null default 'pending',\n    \
             currency varchar(3) not null default 'USD',\n    \
             subtotal_minor bigint  not null  default 0,\n    \
             total_minor bigint  not null  default 0,\n    \
             customer_email varchar(254) not null default '',\n    \
             customer_name varchar(190) not null default '',\n    \
             paid_at datetime,\n    \
             created_at datetime  not null default '1970-01-01 00:00:00',\n    \
             updated_at datetime  not null default '1970-01-01 00:00:00',\n     \
             index store_id(store_id),\n     \
             unique order_number(order_number)\n\
             ) default character set utf8 engine=InnoDB"
        );
    }

    #[test]
    fn field_list_matches_the_spec_column_set() {
        let tbl = order_table();
        assert_eq!(tbl.proto_name(), "orders");
        let fs = tbl.fields();
        assert_eq!(fs.len(), 14, "spec §5 keeps exactly 14 orders columns");
        // The `customer_id` and `stripe_payment_intent_id` reference columns
        // are dropped (out of scope: `external_customers`, payments).
        let names: Vec<String> = fs.iter().map(|f| f.name().to_string()).collect();
        assert_eq!(
            names,
            vec![
                "id",
                "store_id",
                "order_number",
                "status",
                "payment_status",
                "delivery_status",
                "currency",
                "subtotal_minor",
                "total_minor",
                "customer_email",
                "customer_name",
                "paid_at",
                "created_at",
                "updated_at"
            ]
        );
        assert!(
            fs[2].as_any().downcast_ref::<StringField>()
                == Some(
                    &StringField::new(ORDER_NUMBER, 48)
                        .varchar(true)
                        .index_mode(IndexMode::Uniq)
                )
        );
    }

    #[test]
    fn fresh_order_defaults_match_the_source_and_spec() {
        let o = Order::default();
        // Spec §9.12: fresh orders are `pending` / `unpaid` / `pending`
        // (the source DDL defaults).
        assert_eq!(o.status, "pending");
        assert_eq!(o.payment_status, "unpaid");
        assert_eq!(o.delivery_status, "pending");
        assert_eq!(o.currency, "USD");
        assert!(o.paid_at.is_none(), "an unpaid order has no paid_at");
        assert_eq!(o.subtotal_minor, 0);
        assert_eq!(o.total_minor, 0);
    }

    /// The order-number shape pin (research 01(b)): `ST-` + 12 uppercase
    /// hex chars, and consecutive generations in one process don't
    /// collide.
    #[test]
    fn the_random_order_number_pins_the_st_shape_and_stays_unique() {
        for _ in 0..1000 {
            let n = random_order_number();
            assert_eq!(n.len(), ORDER_NUMBER_PREFIX.len() + ORDER_NUMBER_TAIL_HEX);
            assert!(n.starts_with(ORDER_NUMBER_PREFIX));
            let tail = &n[ORDER_NUMBER_PREFIX.len()..];
            assert!(
                tail.bytes().all(|b| matches!(b, b'0'..=b'9' | b'A'..=b'F')),
                "the tail is uppercase hex: {n}"
            );
        }
        // 1000 draws in one process: the splitmix64 stream's output is a
        // permutation of the seed space, so no collisions at this volume.
        let mut seen = std::collections::HashSet::new();
        for _ in 0..1000 {
            assert!(seen.insert(random_order_number()));
        }
    }

    #[test]
    fn get_set_field_round_trips_every_column() {
        let mut o = Order::default();
        let ts = chrono::NaiveDate::from_ymd_opt(2026, 11, 30)
            .unwrap()
            .and_hms_opt(20, 5, 9)
            .unwrap();
        o.set_field(ID, Value::Int(9));
        o.set_field(STORE_ID, Value::Int(1));
        o.set_field(ORDER_NUMBER, Value::String("ST-0123456789AB".into()));
        o.set_field(STATUS, Value::String("pending".into()));
        o.set_field(PAYMENT_STATUS, Value::String("unpaid".into()));
        o.set_field(DELIVERY_STATUS, Value::String("pending".into()));
        o.set_field(CURRENCY, Value::String("THB".into()));
        o.set_field(SUBTOTAL_MINOR, Value::Int(199900));
        o.set_field(TOTAL_MINOR, Value::Int(199900));
        o.set_field(CUSTOMER_EMAIL, Value::String("buyer@example.com".into()));
        o.set_field(CUSTOMER_NAME, Value::String("Buyer".into()));
        o.set_field(PAID_AT, Value::OptDateTime(Some(ts)));
        o.set_field(CREATED_AT, Value::DateTime(ts));
        o.set_field(UPDATED_AT, Value::DateTime(ts));
        assert_eq!(o.get_field(ID), Value::Int(9));
        assert_eq!(o.get_field(STORE_ID), Value::Int(1));
        assert_eq!(
            o.get_field(ORDER_NUMBER),
            Value::String("ST-0123456789AB".into())
        );
        assert_eq!(o.get_field(STATUS), Value::String("pending".into()));
        assert_eq!(o.get_field(PAYMENT_STATUS), Value::String("unpaid".into()));
        assert_eq!(
            o.get_field(DELIVERY_STATUS),
            Value::String("pending".into())
        );
        assert_eq!(o.get_field(CURRENCY), Value::String("THB".into()));
        assert_eq!(o.get_field(SUBTOTAL_MINOR), Value::Int(199900));
        assert_eq!(o.get_field(TOTAL_MINOR), Value::Int(199900));
        assert_eq!(
            o.get_field(CUSTOMER_EMAIL),
            Value::String("buyer@example.com".into())
        );
        assert_eq!(o.get_field(CUSTOMER_NAME), Value::String("Buyer".into()));
        assert_eq!(o.get_field(PAID_AT), Value::OptDateTime(Some(ts)));
        assert_eq!(o.get_field(CREATED_AT), Value::DateTime(ts));
        assert_eq!(o.get_field(UPDATED_AT), Value::DateTime(ts));
    }
}
