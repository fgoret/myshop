//! The `stores` table descriptor + `Store` domain type — the spec §5
//! faithful-minimal port of the source `public.external_stores` (DDL source of
//! record: the source app's test-resources `schema.sql`),
//! re-typed for MySQL on the common ORM (myshop-port ticket 06).
//!
//! Source `external_stores` columns kept (spec §5): `id`, `plan_key`,
//! `store_name`, `store_slug` (UNIQUE), `business_name`, `support_email`,
//! `currency`, `status`, `subscription_status`, `setup_completed`,
//! `published_at`, `created_at`, `updated_at`. Dropped (out-of-scope
//! reference, spec §5): `owner_user_id` (→ `public.users`). `tagline` is
//! not a source column: it is a port-added display column for the landing
//! store directory (myshop-port ticket 16), `varchar(160) not null
//! default ''`, placed right after `store_name` to group the store's
//! display fields.
//!
//! Retyping notes against the source DDL:
//! - `id numeric(20,0)` + the `external_stores__id__seq` sequence →
//!   `BigIntField` primary (`BIGINT … AUTO_INCREMENT`, the spec §5 typing
//!   rules; the value pipeline is the ORM's single `i32` int pipeline —
//!   `decode_row` classifies a live MySQL `bigint` onto that pipeline too).
//! - `setup_completed smallint CHECK (… BETWEEN -128 AND 127)` →
//!   `BooleanField` (the framework's 0/1-typed column; default `false`,
//!   mirroring the source `DEFAULT '0'`).
//! - `timestamp … DEFAULT NULL` → `OptDateTimeField`; the NOT NULL
//!   `created_at` / `updated_at` → `DateTimeField` (the spec §5
//!   `timestamp → DATETIME` rule).
//! - `tagline` (port-added, ticket 16) has no source counterpart: a
//!   `varchar(160)` display column, `not null default ''`.
//!
//! Write path (spec §5): the office writes `stores`; everything is read at
//! both surfaces.

use std::collections::HashSet;
use std::rc::Rc;

use super::bigint_field::BigIntField;
use chrono::NaiveDateTime;
use common::database::connection::Database;
use common::database::db_model::DBModel;
use common::database::field::{
    BooleanField, DateTimeField, IndexMode, OptDateTimeField, StringField,
};
use common::database::table::RegularTable;
use common::framework::datetime_utils::ZERO;
use common::framework::model::{Model, Value};
use common::misc::DbException;

/// The `stores` table proto name. Spec §5 (renamed from the source
/// `external_stores` by dropping the `external_` prefix).
pub const PROTO_NAME: &str = "stores";

/// The source column-name constants, in spec §5 order.
pub const ID: &str = "id";
pub const PLAN_KEY: &str = "plan_key";
pub const STORE_NAME: &str = "store_name";
pub const TAGLINE: &str = "tagline";
pub const STORE_SLUG: &str = "store_slug";
pub const BUSINESS_NAME: &str = "business_name";
pub const SUPPORT_EMAIL: &str = "support_email";
pub const CURRENCY: &str = "currency";
pub const STATUS: &str = "status";
pub const SUBSCRIPTION_STATUS: &str = "subscription_status";
pub const SETUP_COMPLETED: &str = "setup_completed";
pub const PUBLISHED_AT: &str = "published_at";
pub const CREATED_AT: &str = "created_at";
pub const UPDATED_AT: &str = "updated_at";

/// A `stores` row. Mirrors the spec §5 `stores` column list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Store {
    /// Primary key. Mirrors column `id`.
    pub id: i32,
    /// The plan key (source default `'basic'`). Mirrors column `plan_key`.
    pub plan_key: String,
    /// The store display name. Mirrors column `store_name`.
    pub store_name: String,
    /// The store's landing-directory tagline (a short description). A
    /// port-added display column for the landing store directory (ticket
    /// 16); the source `external_stores` has no such column. Lands in
    /// `stores.tagline`.
    pub tagline: String,
    /// The unique URL slug — the `s=` param address of the store. Mirrors
    /// column `store_slug` (UNIQUE).
    pub store_slug: String,
    /// The business display name. Mirrors column `business_name`.
    pub business_name: String,
    /// The store's support/checkout contact email. Mirrors column
    /// `support_email`.
    pub support_email: String,
    /// The store currency (ISO 4217, source default `'USD'`). Mirrors column
    /// `currency`.
    pub currency: String,
    /// The store publication status (source default `'draft'`). Mirrors
    /// column `status`.
    pub status: String,
    /// The billing/subscription status (source default `'not_started'`).
    /// Mirrors column `subscription_status`.
    pub subscription_status: String,
    /// Whether the store's setup was completed (source default `0`).
    /// Mirrors column `setup_completed`.
    pub setup_completed: bool,
    /// When the store was published, or `None`. Mirrors column
    /// `published_at`.
    pub published_at: Option<NaiveDateTime>,
    /// The row creation timestamp. Mirrors column `created_at`.
    pub created_at: NaiveDateTime,
    /// The last-update timestamp. Mirrors column `updated_at`.
    pub updated_at: NaiveDateTime,
}

impl Default for Store {
    fn default() -> Self {
        Self {
            id: 0,
            // The source DDL default: `plan_key … DEFAULT 'basic'`.
            plan_key: "basic".into(),
            store_name: String::new(),
            tagline: String::new(),
            store_slug: String::new(),
            business_name: String::new(),
            support_email: String::new(),
            // The source DDL default: `currency … DEFAULT 'USD'`.
            currency: "USD".into(),
            // The source DDL default: `status … DEFAULT 'draft'`.
            status: "draft".into(),
            // The source DDL default: `subscription_status … DEFAULT 'not_started'`.
            subscription_status: "not_started".into(),
            // The source DDL default: `setup_completed … DEFAULT '0'`.
            setup_completed: false,
            published_at: None,
            created_at: ZERO,
            updated_at: ZERO,
        }
    }
}

/// The `stores` table descriptor. The spec §5 column list re-typed for the
/// common ORM: a primary `BigIntField` `id` (`BIGINT … AUTO_INCREMENT`), the
/// source-defaulted `varchar`
/// string columns, the boolean `setup_completed`, the nullable
/// `published_at`, and the NOT NULL `created_at` / `updated_at` datetimes;
/// `store_slug` carries the source UNIQUE constraint.
pub fn store_table() -> RegularTable<Store> {
    RegularTable::new(
        PROTO_NAME,
        vec![
            Rc::new(BigIntField::new(ID, IndexMode::Primary)),
            Rc::new(
                StringField::new(PLAN_KEY, 32)
                    .varchar(true)
                    .default(Some("basic".into())),
            ),
            Rc::new(StringField::new(STORE_NAME, 120).varchar(true)),
            Rc::new(
                StringField::new(TAGLINE, 160)
                    .varchar(true)
                    .default(Some("".into())),
            ),
            Rc::new(
                StringField::new(STORE_SLUG, 120)
                    .varchar(true)
                    .index_mode(IndexMode::Uniq),
            ),
            Rc::new(StringField::new(BUSINESS_NAME, 160).varchar(true)),
            Rc::new(StringField::new(SUPPORT_EMAIL, 254).varchar(true)),
            Rc::new(
                StringField::new(CURRENCY, 3)
                    .varchar(true)
                    .default(Some("USD".into())),
            ),
            Rc::new(
                StringField::new(STATUS, 24)
                    .varchar(true)
                    .default(Some("draft".into())),
            ),
            Rc::new(
                StringField::new(SUBSCRIPTION_STATUS, 32)
                    .varchar(true)
                    .default(Some("not_started".into())),
            ),
            Rc::new(BooleanField::new(SETUP_COMPLETED, IndexMode::NotIndexed)),
            Rc::new(OptDateTimeField::new(PUBLISHED_AT)),
            Rc::new(DateTimeField::new(CREATED_AT)),
            Rc::new(DateTimeField::new(UPDATED_AT)),
        ],
        Store::default,
    )
}

impl Store {
    /// Find a `stores` row by id. A `RegularTable::find` pass-through —
    /// `Store` has no cross-table dependents of its own. `Ok(None)` when
    /// absent.
    pub fn find(
        db: &mut Database,
        id: i32,
        deps: &HashSet<&'static str>,
    ) -> Result<Option<Store>, DbException> {
        store_table().find(db, id, deps)
    }

    /// Find a `stores` row by its unique `store_slug` (the `s=` param
    /// address, spec §3.1). `Ok(None)` when absent.
    pub fn find_by_slug(
        db: &mut Database,
        slug: &str,
        deps: &HashSet<&'static str>,
    ) -> Result<Option<Store>, DbException> {
        Ok(store_table()
            .find_by_str(db, STORE_SLUG, slug, Some(ID), deps)?
            .into_iter()
            .next())
    }

    /// The published `stores` in seed (`id`) order — the office store
    /// switcher's list (spec §3.2).
    pub fn published(
        db: &mut Database,
        deps: &HashSet<&'static str>,
    ) -> Result<Vec<Store>, DbException> {
        store_table().find_by_str(db, STATUS, "published", Some(ID), deps)
    }

    /// The default store (spec §3.1: `s=` absent or unknown → the default
    /// store, the first seeded, deterministic — the smallest-id published
    /// row). `Ok(None)` when no store is published.
    pub fn default_store(
        db: &mut Database,
        deps: &HashSet<&'static str>,
    ) -> Result<Option<Store>, DbException> {
        Ok(Self::published(db, deps)?.into_iter().next())
    }
}

impl Model for Store {
    fn get_field(&self, name: &str) -> Value {
        match name {
            ID => Value::Int(self.id),
            PLAN_KEY => Value::String(self.plan_key.clone()),
            STORE_NAME => Value::String(self.store_name.clone()),
            TAGLINE => Value::String(self.tagline.clone()),
            STORE_SLUG => Value::String(self.store_slug.clone()),
            BUSINESS_NAME => Value::String(self.business_name.clone()),
            SUPPORT_EMAIL => Value::String(self.support_email.clone()),
            CURRENCY => Value::String(self.currency.clone()),
            STATUS => Value::String(self.status.clone()),
            SUBSCRIPTION_STATUS => Value::String(self.subscription_status.clone()),
            SETUP_COMPLETED => Value::Boolean(self.setup_completed),
            PUBLISHED_AT => Value::OptDateTime(self.published_at),
            CREATED_AT => Value::DateTime(self.created_at),
            UPDATED_AT => Value::DateTime(self.updated_at),
            _ => Value::String(String::new()),
        }
    }

    fn set_field(&mut self, name: &str, value: Value) {
        match (name, value) {
            (ID, Value::Int(i)) => self.id = i,
            (PLAN_KEY, Value::String(s)) => self.plan_key = s,
            (STORE_NAME, Value::String(s)) => self.store_name = s,
            (TAGLINE, Value::String(s)) => self.tagline = s,
            (STORE_SLUG, Value::String(s)) => self.store_slug = s,
            (BUSINESS_NAME, Value::String(s)) => self.business_name = s,
            (SUPPORT_EMAIL, Value::String(s)) => self.support_email = s,
            (CURRENCY, Value::String(s)) => self.currency = s,
            (STATUS, Value::String(s)) => self.status = s,
            (SUBSCRIPTION_STATUS, Value::String(s)) => self.subscription_status = s,
            (SETUP_COMPLETED, Value::Boolean(b)) => self.setup_completed = b,
            (PUBLISHED_AT, Value::OptDateTime(d)) => self.published_at = d,
            (CREATED_AT, Value::DateTime(d)) => self.created_at = d,
            (UPDATED_AT, Value::DateTime(d)) => self.updated_at = d,
            _ => {}
        }
    }
}

impl DBModel for Store {}

#[cfg(test)]
mod tests {
    use super::*;
    use common::database::field::{BooleanField, DateTimeField, OptDateTimeField, StringField};

    #[test]
    fn ddl_pins_the_generated_create_table_statement() {
        // Byte-for-byte pin of the generated DDL (myshop-port ticket 06):
        // every line derives from the spec §5 `stores` column list — the
        // source defaults (`'basic'`, `'USD'`, `'draft'`, `'not_started'`,
        // `setup_completed = false`), the `store_slug` UNIQUE constraint,
        // the nullable `published_at`, and the NOT NULL `created_at` /
        // `updated_at` datetimes.
        assert_eq!(
            store_table().ddl_create(false, false),
            "create table stores (\n    \
             id bigint  not null  primary key auto_increment,\n    \
             plan_key varchar(32) not null default 'basic',\n    \
             store_name varchar(120) not null default '',\n    \
             tagline varchar(160) not null default '',\n    \
             store_slug varchar(120) not null default '',\n    \
             business_name varchar(160) not null default '',\n    \
             support_email varchar(254) not null default '',\n    \
             currency varchar(3) not null default 'USD',\n    \
             status varchar(24) not null default 'draft',\n    \
             subscription_status varchar(32) not null default 'not_started',\n    \
             setup_completed boolean not null default false,\n    \
             published_at datetime,\n    \
             created_at datetime  not null default '1970-01-01 00:00:00',\n    \
             updated_at datetime  not null default '1970-01-01 00:00:00',\n     \
             unique store_slug(store_slug)\n\
             ) default character set utf8 engine=InnoDB"
        );
    }

    #[test]
    fn field_list_matches_the_spec_column_set() {
        let tbl = store_table();
        assert_eq!(tbl.proto_name(), "stores");
        let fs = tbl.fields();
        assert_eq!(fs.len(), 14, "spec §5 keeps exactly 14 stores columns");
        // The `owner_user_id` reference column is dropped (out of scope, →
        // `public.users` in the source).
        let names: Vec<String> = fs.iter().map(|f| f.name().to_string()).collect();
        assert_eq!(
            names,
            vec![
                "id",
                "plan_key",
                "store_name",
                "tagline",
                "store_slug",
                "business_name",
                "support_email",
                "currency",
                "status",
                "subscription_status",
                "setup_completed",
                "published_at",
                "created_at",
                "updated_at"
            ]
        );
        assert!(
            fs[3].as_any().downcast_ref::<StringField>()
                == Some(
                    &StringField::new(TAGLINE, 160)
                        .varchar(true)
                        .default(Some("".into()))
                )
        );
        assert!(
            fs[4].as_any().downcast_ref::<StringField>()
                == Some(
                    &StringField::new(STORE_SLUG, 120)
                        .varchar(true)
                        .index_mode(IndexMode::Uniq)
                )
        );
        assert!(
            fs[10].as_any().downcast_ref::<BooleanField>()
                == Some(&BooleanField::new(SETUP_COMPLETED, IndexMode::NotIndexed))
        );
        assert!(
            fs[11].as_any().downcast_ref::<OptDateTimeField>()
                == Some(&OptDateTimeField::new(PUBLISHED_AT))
        );
        assert!(
            fs[12].as_any().downcast_ref::<DateTimeField>()
                == Some(&DateTimeField::new(CREATED_AT))
        );
    }

    #[test]
    fn defaults_match_the_source_ddl() {
        let s = Store::default();
        assert_eq!(s.plan_key, "basic", "source default 'basic'");
        assert_eq!(s.tagline, "", "tagline defaults to the empty string");
        assert_eq!(s.currency, "USD", "source default 'USD'");
        assert_eq!(s.status, "draft", "source default 'draft'");
        assert_eq!(
            s.subscription_status, "not_started",
            "source default 'not_started'"
        );
        assert!(!s.setup_completed, "source default 0");
        assert!(s.published_at.is_none(), "source column is nullable");
        assert_eq!(s.created_at, ZERO);
        assert_eq!(s.updated_at, ZERO);
    }

    #[test]
    fn get_set_field_round_trips_every_column() {
        let mut s = Store::default();
        let published = chrono::NaiveDate::from_ymd_opt(2026, 5, 1)
            .unwrap()
            .and_hms_opt(9, 30, 0)
            .unwrap();
        s.set_field(ID, Value::Int(7));
        s.set_field(PLAN_KEY, Value::String("advanced".into()));
        s.set_field(STORE_NAME, Value::String("Demo Store".into()));
        s.set_field(TAGLINE, Value::String("Demo tagline".into()));
        s.set_field(STORE_SLUG, Value::String("demo".into()));
        s.set_field(BUSINESS_NAME, Value::String("Demo Co".into()));
        s.set_field(SUPPORT_EMAIL, Value::String("support@example.com".into()));
        s.set_field(CURRENCY, Value::String("THB".into()));
        s.set_field(STATUS, Value::String("published".into()));
        s.set_field(SUBSCRIPTION_STATUS, Value::String("active".into()));
        s.set_field(SETUP_COMPLETED, Value::Boolean(true));
        s.set_field(PUBLISHED_AT, Value::OptDateTime(Some(published)));
        s.set_field(CREATED_AT, Value::DateTime(published));
        s.set_field(UPDATED_AT, Value::DateTime(published));
        assert_eq!(s.get_field(ID), Value::Int(7));
        assert_eq!(s.get_field(PLAN_KEY), Value::String("advanced".into()));
        assert_eq!(s.get_field(STORE_NAME), Value::String("Demo Store".into()));
        assert_eq!(s.get_field(TAGLINE), Value::String("Demo tagline".into()));
        assert_eq!(s.get_field(STORE_SLUG), Value::String("demo".into()));
        assert_eq!(s.get_field(BUSINESS_NAME), Value::String("Demo Co".into()));
        assert_eq!(
            s.get_field(SUPPORT_EMAIL),
            Value::String("support@example.com".into())
        );
        assert_eq!(s.get_field(CURRENCY), Value::String("THB".into()));
        assert_eq!(s.get_field(STATUS), Value::String("published".into()));
        assert_eq!(
            s.get_field(SUBSCRIPTION_STATUS),
            Value::String("active".into())
        );
        assert_eq!(s.get_field(SETUP_COMPLETED), Value::Boolean(true));
        assert_eq!(
            s.get_field(PUBLISHED_AT),
            Value::OptDateTime(Some(published))
        );
        assert_eq!(s.get_field(CREATED_AT), Value::DateTime(published));
        assert_eq!(s.get_field(UPDATED_AT), Value::DateTime(published));
    }

    #[test]
    fn opt_value_covers_the_columns_and_misses_others() {
        let s = Store::default();
        let tbl = store_table();
        assert_eq!(
            tbl.opt_value(&s, STORE_SLUG),
            Some(Value::String(String::new()))
        );
        assert!(
            tbl.opt_value(&s, "owner_user_id").is_none(),
            "the dropped reference column is not a field"
        );
    }
}
