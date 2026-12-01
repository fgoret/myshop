//! The `checkout_sessions` table descriptor + `CheckoutSession` domain type
//! — the spec §5 faithful-minimal port of the source
//! `public.external_checkout_sessions` (DDL source of record:
//! `tonkla/vendiac-website/app/src/test/resources/schema.sql`), re-typed for
//! MySQL on the common ORM (myshop-port ticket 06).
//!
//! Source `external_checkout_sessions` columns kept (spec §5): `id`,
//! `store_id`, `order_id` (UNIQUE), `provider`, `public_token_hash`
//! (UNIQUE), `status`, `expires_at`, `created_at`, `updated_at`. Dropped
//! (out-of-scope, spec §5): `provider_session_id`, `provider_payment_id`
//! (and the source's `UNIQUE(provider, …)` composite constraints that
//! covered them — payments are out of the PoC scope, spec §3.3).
//!
//! Porting notes:
//! - `provider` re-keyed `'stripe'` → `'manual'` (spec §3.3: the PoC's
//!   checkout places the order synchronously with no payment provider; the
//!   column stays because the source schema carries it).
//! - `order_id` is UNIQUE in the source (one checkout session per order)
//!   and kept as the ORM's single-column unique.
//! - `public_token_hash` is the customer's session-proof token
//!   (hashed, 64-hex) UNIQUE in the source and kept.
//! - `id` / `store_id` / `order_id` are source `numeric(20,0)` →
//!   `BigIntField` (`BIGINT`, spec §5; the value pipeline is the ORM's
//!   `i32` int pipeline).
//!
//! Write path (spec §5): the storefront inserts `checkout_sessions` (the
//! checkout `do_place`, ticket 10); everything is read at both surfaces.

use std::collections::HashSet;
use std::rc::Rc;

use super::bigint_field::BigIntField;
use chrono::NaiveDateTime;
use common::database::connection::Database;
use common::database::db_model::DBModel;
use common::database::field::{DateTimeField, IndexMode, StringField};
use common::database::table::RegularTable;
use common::framework::datetime_utils::ZERO;
use common::framework::model::{Model, Value};
use common::misc::DbException;

/// The `checkout_sessions` table proto name. Spec §5 (renamed from the
/// source `external_checkout_sessions` by dropping the `external_` prefix).
pub const PROTO_NAME: &str = "checkout_sessions";

/// The source column-name constants, in spec §5 order.
pub const ID: &str = "id";
pub const STORE_ID: &str = "store_id";
pub const ORDER_ID: &str = "order_id";
pub const PROVIDER: &str = "provider";
pub const PUBLIC_TOKEN_HASH: &str = "public_token_hash";
pub const STATUS: &str = "status";
pub const EXPIRES_AT: &str = "expires_at";
pub const CREATED_AT: &str = "created_at";
pub const UPDATED_AT: &str = "updated_at";

/// A `checkout_sessions` row. Mirrors the spec §5 `checkout_sessions`
/// column list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckoutSession {
    /// Primary key. Mirrors column `id`.
    pub id: i32,
    /// The session's store. Mirrors column `store_id`.
    pub store_id: i32,
    /// The order the session was created for (UNIQUE in the source — one
    /// session per order). Mirrors column `order_id`.
    pub order_id: i32,
    /// The checkout provider (spec §3.3 re-key: `'manual'`; the source
    /// default was `'stripe'`). Mirrors column `provider`.
    pub provider: String,
    /// The hashed customer session token (UNIQUE in the source). Mirrors
    /// column `public_token_hash`.
    pub public_token_hash: String,
    /// The session lifecycle status (source default `'created'`). Mirrors
    /// column `status`.
    pub status: String,
    /// The session expiry. Mirrors column `expires_at`.
    pub expires_at: NaiveDateTime,
    /// The row creation timestamp. Mirrors column `created_at`.
    pub created_at: NaiveDateTime,
    /// The last-update timestamp. Mirrors column `updated_at`.
    pub updated_at: NaiveDateTime,
}

impl Default for CheckoutSession {
    fn default() -> Self {
        Self {
            id: 0,
            store_id: 0,
            order_id: 0,
            // Spec §3.3 re-key: the PoC's manual checkout provider.
            provider: "manual".into(),
            public_token_hash: String::new(),
            // Source DDL default: `status … DEFAULT 'created'`.
            status: "created".into(),
            expires_at: ZERO,
            created_at: ZERO,
            updated_at: ZERO,
        }
    }
}

/// The `checkout_sessions` table descriptor. The spec §5 column list
/// re-typed for the common ORM: a primary `BigIntField` `id`; the plain
/// indexed `store_id` `BigIntField` and the `order_id` `BigIntField`
/// (UNIQUE in the source); the re-keyed `provider` varchar with the
/// `'manual'` default; the UNIQUE `public_token_hash`; the `status`
/// varchar; and the NOT NULL `expires_at` / `created_at` / `updated_at`
/// datetimes.
pub fn checkout_session_table() -> RegularTable<CheckoutSession> {
    RegularTable::new(
        PROTO_NAME,
        vec![
            Rc::new(BigIntField::new(ID, IndexMode::Primary)),
            Rc::new(BigIntField::new(STORE_ID, IndexMode::Multiple)),
            Rc::new(BigIntField::new(ORDER_ID, IndexMode::Uniq)),
            Rc::new(
                StringField::new(PROVIDER, 24)
                    .varchar(true)
                    .default(Some("manual".into())),
            ),
            Rc::new(
                StringField::new(PUBLIC_TOKEN_HASH, 64)
                    .varchar(true)
                    .index_mode(IndexMode::Uniq),
            ),
            Rc::new(
                StringField::new(STATUS, 24)
                    .varchar(true)
                    .default(Some("created".into())),
            ),
            Rc::new(DateTimeField::new(EXPIRES_AT)),
            Rc::new(DateTimeField::new(CREATED_AT)),
            Rc::new(DateTimeField::new(UPDATED_AT)),
        ],
        CheckoutSession::default,
    )
}

impl CheckoutSession {
    /// Find a `checkout_sessions` row by id. A `RegularTable::find`
    /// pass-through — `CheckoutSession` has no cross-table dependents of
    /// its own. `Ok(None)` when absent.
    pub fn find(
        db: &mut Database,
        id: i32,
        deps: &HashSet<&'static str>,
    ) -> Result<Option<CheckoutSession>, DbException> {
        checkout_session_table().find(db, id, deps)
    }
}

impl Model for CheckoutSession {
    fn get_field(&self, name: &str) -> Value {
        match name {
            ID => Value::Int(self.id),
            STORE_ID => Value::Int(self.store_id),
            ORDER_ID => Value::Int(self.order_id),
            PROVIDER => Value::String(self.provider.clone()),
            PUBLIC_TOKEN_HASH => Value::String(self.public_token_hash.clone()),
            STATUS => Value::String(self.status.clone()),
            EXPIRES_AT => Value::DateTime(self.expires_at),
            CREATED_AT => Value::DateTime(self.created_at),
            UPDATED_AT => Value::DateTime(self.updated_at),
            _ => Value::String(String::new()),
        }
    }

    fn set_field(&mut self, name: &str, value: Value) {
        match (name, value) {
            (ID, Value::Int(i)) => self.id = i,
            (STORE_ID, Value::Int(i)) => self.store_id = i,
            (ORDER_ID, Value::Int(i)) => self.order_id = i,
            (PROVIDER, Value::String(s)) => self.provider = s,
            (PUBLIC_TOKEN_HASH, Value::String(s)) => self.public_token_hash = s,
            (STATUS, Value::String(s)) => self.status = s,
            (EXPIRES_AT, Value::DateTime(d)) => self.expires_at = d,
            (CREATED_AT, Value::DateTime(d)) => self.created_at = d,
            (UPDATED_AT, Value::DateTime(d)) => self.updated_at = d,
            _ => {}
        }
    }

    fn opt_field(&self, name: &str) -> Option<Value> {
        match name {
            ID => Some(Value::Int(self.id)),
            STORE_ID => Some(Value::Int(self.store_id)),
            ORDER_ID => Some(Value::Int(self.order_id)),
            PROVIDER => Some(Value::String(self.provider.clone())),
            PUBLIC_TOKEN_HASH => Some(Value::String(self.public_token_hash.clone())),
            STATUS => Some(Value::String(self.status.clone())),
            EXPIRES_AT => Some(Value::DateTime(self.expires_at)),
            CREATED_AT => Some(Value::DateTime(self.created_at)),
            UPDATED_AT => Some(Value::DateTime(self.updated_at)),
            _ => None,
        }
    }
}

impl DBModel for CheckoutSession {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ddl_pins_the_generated_create_table_statement() {
        // Byte-for-byte pin of the generated DDL (myshop-port ticket 06):
        // the spec §5 `checkout_sessions` column list — the kept `order_id`
        // / `public_token_hash` UNIQUE constraints, the dropped
        // `provider_session_id` / `provider_payment_id` columns (and their
        // composite uniques) absent, the re-keyed `'manual'` provider
        // default.
        assert_eq!(
            checkout_session_table().ddl_create(false, false),
            "create table checkout_sessions (\n    \
             id bigint  not null  primary key auto_increment,\n    \
             store_id bigint  not null  default 0,\n    \
             order_id bigint  not null  default 0,\n    \
             provider varchar(24) not null default 'manual',\n    \
             public_token_hash varchar(64) not null default '',\n    \
             status varchar(24) not null default 'created',\n    \
             expires_at datetime  not null default '1970-01-01 00:00:00',\n    \
             created_at datetime  not null default '1970-01-01 00:00:00',\n    \
             updated_at datetime  not null default '1970-01-01 00:00:00',\n     \
             index store_id(store_id),\n     \
             unique order_id(order_id),\n     \
             unique public_token_hash(public_token_hash)\n\
             ) default character set utf8 engine=InnoDB"
        );
    }

    #[test]
    fn field_list_matches_the_spec_column_set() {
        let tbl = checkout_session_table();
        assert_eq!(tbl.proto_name(), "checkout_sessions");
        let fs = tbl.fields();
        assert_eq!(
            fs.len(),
            9,
            "spec §5 keeps exactly 9 checkout_sessions columns"
        );
        // The `provider_session_id` / `provider_payment_id` reference
        // columns are dropped (out of scope: payments, spec §3.3).
        let names: Vec<String> = fs.iter().map(|f| f.name().to_string()).collect();
        assert_eq!(
            names,
            vec![
                "id",
                "store_id",
                "order_id",
                "provider",
                "public_token_hash",
                "status",
                "expires_at",
                "created_at",
                "updated_at"
            ]
        );
        assert!(
            fs[4].as_any().downcast_ref::<StringField>()
                == Some(
                    &StringField::new(PUBLIC_TOKEN_HASH, 64)
                        .varchar(true)
                        .index_mode(IndexMode::Uniq)
                )
        );
    }

    #[test]
    fn fresh_session_defaults_carry_the_rekeyed_provider() {
        let s = CheckoutSession::default();
        assert_eq!(
            s.provider, "manual",
            "spec §3.3 re-key, not the source 'stripe'"
        );
        assert_eq!(s.status, "created");
    }

    #[test]
    fn get_set_field_round_trips_every_column() {
        let mut s = CheckoutSession::default();
        let ts = chrono::NaiveDate::from_ymd_opt(2026, 11, 30)
            .unwrap()
            .and_hms_opt(20, 5, 9)
            .unwrap();
        s.set_field(ID, Value::Int(7));
        s.set_field(STORE_ID, Value::Int(1));
        s.set_field(ORDER_ID, Value::Int(9));
        s.set_field(PROVIDER, Value::String("manual".into()));
        s.set_field(PUBLIC_TOKEN_HASH, Value::String("ab12".into()));
        s.set_field(STATUS, Value::String("created".into()));
        s.set_field(EXPIRES_AT, Value::DateTime(ts));
        s.set_field(CREATED_AT, Value::DateTime(ts));
        s.set_field(UPDATED_AT, Value::DateTime(ts));
        assert_eq!(s.get_field(ID), Value::Int(7));
        assert_eq!(s.get_field(STORE_ID), Value::Int(1));
        assert_eq!(s.get_field(ORDER_ID), Value::Int(9));
        assert_eq!(s.get_field(PROVIDER), Value::String("manual".into()));
        assert_eq!(s.get_field(PUBLIC_TOKEN_HASH), Value::String("ab12".into()));
        assert_eq!(s.get_field(STATUS), Value::String("created".into()));
        assert_eq!(s.get_field(EXPIRES_AT), Value::DateTime(ts));
        assert_eq!(s.get_field(CREATED_AT), Value::DateTime(ts));
        assert_eq!(s.get_field(UPDATED_AT), Value::DateTime(ts));
    }
}
