//! Live-MySQL integration test (myshop-port ticket 06): exercises the
//! `models.shop` registry ([`ShopDatabase`]) against a live MySQL
//! `test-myshop` schema — the ticket's acceptance item:
//! `create_all_tables` / `drop_all_tables` round-trip (create all eight
//! spec §5 tables, verify the set, drop them all, verify empty), plus a
//! light save/find smoke through the ORM on real rows (the `products.price`
//! `DECIMAL(15,2)` major-unit value, the image reference, the
//! NOT-NULL-default datetimes, and the SQL NULL columns — they must fetch
//! back as `None` on the `Option` fields — must survive a live round-trip).
//!
//! Self-managed on a dedicated test schema: `test-myshop` is ticket 04's
//! empty local schema (the registry's site db `myshop` is the production
//! flag-gated db — the tests never touch it). `drop_all_tables` nukes the
//! whole schema, so the test runs only against it.
//!
//! Graceful skip: when the local MySQL socket is down the test prints a
//! note and passes (the spider7 live-test convention).
//!
//! Connection parameters:
//!   MYSHOP_TEST_DB_NAME   (default `test-myshop`; the
//!   [`MyshopSite::Local::test_db_name`] resolution)
//!
//! The whole schema is manipulated, so the tests are serialised through
//! one in-process mutex (and the workspace runs integration tests with
//! `RUST_TEST_THREADS=1`).

use std::collections::HashSet;
use std::sync::{Mutex, MutexGuard, OnceLock};

use common::database::connection::{Database, DbConfig};
use core::coreutils::myshop_site::MyshopSite;
use core::models::shop::order::{order_table, Order};
use core::models::shop::product::{image_reference, product_table, Product};
use core::models::shop::shop_database::ShopDatabase;
use core::models::shop::store::{store_table, Store};
use rust_decimal::Decimal;

static DB_LOCK: OnceLock<Mutex<()>> = OnceLock::new();

fn lock() -> MutexGuard<'static, ()> {
    // Recover a poisoned lock (a sibling test's panic) so the remaining
    // tests can still run.
    DB_LOCK
        .get_or_init(|| Mutex::new(()))
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

/// The dedicated empty test schema (ticket 04), honoring the env override.
fn test_config() -> DbConfig {
    DbConfig::test(&MyshopSite::Local.test_db_name())
}

/// Open a live connection, or `None` with a note when the socket is down.
fn bootstrap() -> Option<Database> {
    match Database::connect(&test_config()) {
        Ok(db) => {
            println!("live MySQL up: schema {}", db.name());
            Some(db)
        }
        Err(e) => {
            eprintln!("live MySQL unavailable ({e}); skipping the shop round-trip test");
            None
        }
    }
}

/// The spec §5 table set the registry must create, alphabetised.
const EXPECTED_TABLES: &[&str] = &[
    "checkout_sessions",
    "order_items",
    "orders",
    "products",
    "store_products",
    "storefront_media",
    "stores",
    "theme_settings",
];

/// The live `show full tables` table names (BASE TABLE + VIEW rows).
fn live_table_names(db: &mut Database) -> Vec<String> {
    let rows = db.query("show full tables", 0).expect("show full tables");
    rows.iter().map(|r| r.get_string(1, "")).collect()
}

/// The ticket's acceptance round-trip: `create_all_tables` produces the
/// eight spec §5 tables on the dedicated test schema, a light save/find
/// smoke proves the ORM's value pipeline on real rows, and
/// `drop_all_tables` leaves the schema empty again.
#[test]
fn create_all_tables_then_drop_all_tables_round_trips() {
    let _g = lock();
    let Some(mut db) = bootstrap() else {
        return; // live MySQL unavailable — graceful skip
    };

    let shop = ShopDatabase::new();
    shop.map_tables(&mut db);
    db.create_all_tables(false, false)
        .expect("create all tables");

    let tables = live_table_names(&mut db);
    let expected: Vec<String> = EXPECTED_TABLES.iter().map(|s| s.to_string()).collect();
    assert_eq!(
        tables, expected,
        "the eight spec §5 tables and nothing else"
    );

    // ---- light save/find smoke (ticket 06: the value pipeline survives a
    // live round-trip) ----
    let ts = chrono::NaiveDate::from_ymd_opt(2026, 11, 30)
        .unwrap()
        .and_hms_opt(20, 5, 9)
        .unwrap();

    // A `stores` row.
    let mut s = Store {
        store_name: "Demo Store".into(),
        store_slug: "demo-store".into(),
        business_name: "Demo".into(),
        support_email: "support@example.com".into(),
        created_at: ts,
        updated_at: ts,
        ..Store::default()
    };
    store_table().create(&mut db, &mut s).expect("store create");
    assert!(s.id > 0, "auto-increment id written back");
    let got = Store::find(&mut db, s.id, &HashSet::new()).expect("store find");
    let got = got.expect("store row present");
    assert_eq!(got.store_name, "Demo Store");
    assert_eq!(got.currency, "USD"); // the DDL default survived
    assert_eq!(got.created_at, ts); // the datetime value survived

    // A `products` row with the `DECIMAL(15,2)` major-unit price and the
    // image reference.
    let mut p = Product {
        name: Some("Widget".into()),
        description: "A widget".into(),
        price: Some(Decimal::new(1999, 2)),
        billing: Some("one-time".into()),
        image: Some(image_reference(42)),
        created_at: Some(ts),
        updated_at: Some(ts),
        ..Product::default()
    };
    product_table()
        .create(&mut db, &mut p)
        .expect("product create");
    assert!(p.id > 0, "auto-increment id written back");
    let got = Product::find(&mut db, p.id, &HashSet::new()).expect("product find");
    let got = got.expect("product row present");
    assert_eq!(got.price, Some(Decimal::new(1999, 2))); // DECIMAL(15,2)
    assert_eq!(got.image.as_deref(), Some("storefront-media:42"));
    assert_eq!(got.created_at, Some(ts)); // the nullable datetime survived
                                          // The nullable columns left `None` on create were written as SQL NULL
                                          // (`OptStringField::extract`'s `col = null` arm) and must fetch back as
                                          // `None`, not as empty strings or sentinels.
    assert!(got.product_id.is_none());
    assert!(got.file.is_none());

    // A minimal `products` row: only `description` set, every nullable
    // column SQL NULL in the database — the live end-to-end check that all
    // the `Opt*` fields land as `None` on the fetched record.
    let mut bare = Product {
        description: "Bare".into(),
        ..Product::default()
    };
    product_table()
        .create(&mut db, &mut bare)
        .expect("bare product create");
    let got = Product::find(&mut db, bare.id, &HashSet::new()).expect("bare product find");
    let got = got.expect("bare product row present");
    assert_eq!(got.description, "Bare");
    assert!(
        got.product_id.is_none(),
        "SQL NULL product_id fetches as None"
    );
    assert!(got.name.is_none());
    assert!(got.price.is_none());
    assert!(got.billing.is_none());
    assert!(got.image.is_none());
    assert!(got.file.is_none());
    assert!(got.created_at.is_none());
    assert!(got.updated_at.is_none());

    // An `orders` row, looked back up by its customer-facing number.
    let mut o = Order {
        store_id: s.id,
        order_number: "ST-0123456789AB".into(),
        total_minor: 1999,
        customer_email: "buyer@example.com".into(),
        customer_name: "Buyer".into(),
        created_at: ts,
        updated_at: ts,
        ..Order::default()
    };
    order_table().create(&mut db, &mut o).expect("order create");
    assert!(o.id > 0, "auto-increment id written back");
    let got = Order::find_by_number(&mut db, "ST-0123456789AB", &HashSet::new())
        .expect("order find_by_number");
    let got = got.expect("order row present");
    assert_eq!(got.total_minor, 1999);
    assert_eq!(got.status, "pending"); // the DDL default survived
    assert_eq!(got.created_at, ts);

    // ---- the drop half of the round-trip ----
    db.drop_all_tables().expect("drop all tables");
    assert!(
        live_table_names(&mut db).is_empty(),
        "the schema is empty after drop_all_tables"
    );

    db.close();
}
