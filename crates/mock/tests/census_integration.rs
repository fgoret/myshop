//! Live-MySQL census test (myshop-port ticket 07 acceptance):
//! `MockMyshop::generate` against the dedicated `test-myshop` schema
//! (ticket 04's empty test db). Asserts the spec §6 census:
//! - the table counts (5 stores / 5 theme settings / 120 products /
//!   120 media rows / 120 listings / 5 orders / 10 items /
//!   5 checkout sessions);
//! - the census invariants the future live tests rely on: the slugs are
//!   the five theme keys in seed order (the first seeded store is the
//!   default store, spec §3.1), `status = 'published'`, mixed
//!   `THB` / `USD` currencies, each `theme_settings` row pins its own
//!   store's theme key; every product image is a `product`-slot media
//!   row in the same store with the generated 640×480 PNG pinned by
//!   `sha256` / `byte_size` / `width` / `height` (the bytes re-derived
//!   from the `storage_key` must match the pins); every order's number
//!   is `ST-` + 12 uppercase hex, `status` stays `'pending'` (the source
//!   vocabulary: payment flips `payment_status` alone), the amounts are
//!   consistent
//!   (order total = Σ item lines; item unit price = the product's major
//!   price ×100; the snapshot columns match the catalog), and each
//!   order carries exactly one `checkout_sessions` row
//!   (`provider = 'manual'`, unique token hashes).
//! - determinism: a second `generate` run (drop + recreate) reproduces
//!   the census byte-for-byte — every table's id-keyed content,
//!   including the media `sha256` / `byte_size` pins, is identical.
//!
//! Graceful skip: when the local MySQL socket is down the test prints a
//! note and passes (the spider7 live-test convention). Note: the test
//! leaves `test-myshop` seeded — the intended post-state for tickets
//! 09–13's live tests.

use std::sync::{Mutex, MutexGuard, OnceLock};

use common::database::connection::{Database, DbConfig};
use core::coreutils::myshop_site::MyshopSite;
use mock::MockMyshop;

static DB_LOCK: OnceLock<Mutex<()>> = OnceLock::new();

fn lock() -> MutexGuard<'static, ()> {
    // Recover a poisoned lock (a sibling test's panic).
    DB_LOCK
        .get_or_init(|| Mutex::new(()))
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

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
            eprintln!("live MySQL unavailable ({e}); skipping the census test");
            None
        }
    }
}

fn count(db: &mut Database, table: &str) -> i32 {
    db.query(&format!("select count(*) from {table}"), 0)
        .expect("count query")
        .first()
        .map(|r| r.get_int(1, 0)) // IndexedRow positions are 1-based
        .unwrap_or(-1)
}

fn mismatches(db: &mut Database, sql: &str) -> i32 {
    db.query(&format!("select count(*) from ({sql}) m"), 0)
        .expect("invariant query")
        .first()
        .map(|r| r.get_int(1, 0))
        .unwrap_or(-1)
}

/// A string vector of the census table's id-keyed content (every census
/// column except the auto-increment-free ones the seed fixes). The
/// snapshot the two `generate` runs are compared against.
fn snapshot(db: &mut Database) -> Vec<(&'static str, Vec<Vec<String>>)> {
    let specs: [(&'static str, &'static str); 8] = [
        (
            "stores",
            "id, store_name, tagline, store_slug, business_name, support_email, \
             currency, status, subscription_status, setup_completed, published_at",
        ),
        ("theme_settings", "id, store_id, theme_key, design_status"),
        (
            "products",
            "id, name, description, price, billing, image, file",
        ),
        (
            "storefront_media",
            "id, store_id, slot, storage_key, original_name, mime_type, byte_size, \
             width, height, sha256, alt_text",
        ),
        (
            "store_products",
            "id, store_id, product_id, is_visible, sort_order, external_slug, seo_title",
        ),
        (
            "orders",
            "id, store_id, order_number, status, payment_status, delivery_status, \
             currency, subtotal_minor, total_minor, customer_email, customer_name, paid_at",
        ),
        (
            "order_items",
            "id, order_id, product_id, product_name, billing_type, quantity, \
             unit_price_minor, line_total_minor",
        ),
        (
            "checkout_sessions",
            "id, store_id, order_id, provider, public_token_hash, status, expires_at",
        ),
    ];
    specs
        .iter()
        .map(|(table, cols)| {
            let rows = db
                .query(&format!("select {cols} from {table} order by id"), 0)
                .expect("snapshot query");
            let n_cols = cols.split(',').count();
            let out = rows
                .iter()
                .map(|r| (1..=n_cols).map(|p| r.get_string(p, "")).collect())
                .collect();
            (*table, out)
        })
        .collect()
}

/// The census the seed step must leave on `test-myshop`.
#[test]
fn generate_seeds_the_spec_6_census() {
    let _g = lock();
    let Some(mut db) = bootstrap() else {
        return; // live MySQL unavailable — graceful skip
    };

    let mut mock = MockMyshop::new();
    mock.generate(&mut db).expect("generate");

    // ---- counts (spec §6) ----
    assert_eq!(count(&mut db, "stores"), 5, "5 stores");
    assert_eq!(count(&mut db, "theme_settings"), 5, "5 theme_settings");
    assert_eq!(count(&mut db, "products"), 120, "24 products x 5 stores");
    assert_eq!(
        count(&mut db, "storefront_media"),
        120,
        "one media row per product"
    );
    assert_eq!(
        count(&mut db, "store_products"),
        120,
        "one listing per product"
    );
    assert_eq!(count(&mut db, "orders"), 5, "5 seeded orders");
    assert_eq!(count(&mut db, "order_items"), 10, "2 items x 5 orders");
    assert_eq!(
        count(&mut db, "checkout_sessions"),
        5,
        "one session per order"
    );

    // ---- stores: slugs = the five theme keys, in seed order (the first
    // seeded store is the default store, spec §3.1) ----
    let slugs: Vec<String> = db
        .query("select store_slug from stores order by id", 0)
        .expect("slugs")
        .iter()
        .map(|r| r.get_string(1, ""))
        .collect();
    assert_eq!(
        slugs,
        vec!["altura", "sundial", "pepita", "hedgerow", "kinema"],
        "slugs are the five theme keys, seed order deterministic"
    );
    assert_eq!(
        mismatches(&mut db, "select id from stores where status <> 'published'"),
        0,
        "every census store is published"
    );
    // The landing-directory taglines are seeded into `stores.tagline`
    // (ticket 16): non-empty, within the `varchar(160)` column, and pinned
    // per store in seed order.
    assert_eq!(
        mismatches(
            &mut db,
            "select id from stores \
             where tagline = '' or char_length(tagline) > 160"
        ),
        0,
        "every census store's tagline is non-empty and fits the column"
    );
    let taglines: Vec<String> = db
        .query("select tagline from stores order by id", 0)
        .expect("taglines")
        .iter()
        .map(|r| r.get_string(1, ""))
        .collect();
    assert_eq!(
        taglines,
        vec![
            "Everyday essentials for a well-kept home.",
            "Small-batch roasts, ground and shipped fresh.",
            "Stationery, paper, and print for the curious.",
            "Tools, soil, and plants for growing things.",
            "Retro film gear and pop-culture collectibles.",
        ],
        "the census taglines, seed order"
    );
    let currencies: Vec<String> = db
        .query("select distinct currency from stores", 0)
        .expect("currencies")
        .iter()
        .map(|r| r.get_string(1, ""))
        .collect();
    let mut sorted = currencies.clone();
    sorted.sort();
    assert_eq!(
        sorted,
        vec!["THB", "USD"],
        "mixed THB/USD currencies, both present"
    );

    // ---- theme_settings pin each store's own theme key ----
    assert_eq!(
        mismatches(
            &mut db,
            "select t.id from theme_settings t \
             join stores s on s.id = t.store_id where t.theme_key <> s.store_slug"
        ),
        0,
        "each store's theme row pins its own theme key"
    );

    // ---- media rows: product slot, PNG mime, 640x480, plausible size,
    // a 64-hex sha pin on every row ----
    assert_eq!(
        mismatches(
            &mut db,
            "select id from storefront_media \
             where slot <> 'product' or mime_type <> 'image/png' \
               or width <> 640 or height <> 480 or byte_size <= 0 \
               or char_length(sha256) <> 64"
        ),
        0,
        "every media row is a 640x480 PNG with a sha256/byte_size pin"
    );

    // ---- products.image resolves to a media row in the same store, and
    // the re-derived bytes match the stored pins (determinism of the
    // generator against the stored sha256 / byte_size) ----
    assert_eq!(
        mismatches(
            &mut db,
            "select p.id from products p \
             join store_products sp on sp.product_id = p.id \
             left join storefront_media m \
               on m.id = cast(substring(p.image, 18) as signed) \
             where p.image not like 'storefront-media:%' \
                or m.id is null \
                or m.store_id <> sp.store_id"
        ),
        0,
        "every image reference resolves to a media row in the listing's store"
    );
    let media: Vec<(String, i32, String)> = db
        .query(
            "select storage_key, byte_size, sha256 from storefront_media order by id",
            0,
        )
        .expect("media pins")
        .iter()
        .map(|r| (r.get_string(1, ""), r.get_int(2, 0), r.get_string(3, "")))
        .collect();
    for (storage_key, byte_size, sha256) in &media {
        let bytes = mock::image::product_image_bytes(storage_key);
        assert_eq!(
            bytes.len() as i32,
            *byte_size,
            "{storage_key}: re-derived bytes match the byte_size pin"
        );
        assert_eq!(
            mock::image::sha256_hex(&bytes),
            *sha256,
            "{storage_key}: re-derived bytes match the sha256 pin"
        );
    }

    // ---- listings: one visible row per product, sorted, deduped ----
    assert_eq!(
        mismatches(
            &mut db,
            "select id from store_products where is_visible = 0"
        ),
        0,
        "every census listing is visible"
    );
    assert_eq!(
        mismatches(
            &mut db,
            "select sp.id from store_products sp \
             join products p on p.id = sp.product_id \
             where p.image is null or sp.sort_order < 0"
        ),
        0,
        "listings reference products with an image and a non-negative sort"
    );

    // ---- orders: ST- shape, currency follows the store, amounts are
    // consistent with the item lines and the catalog ----
    let numbers: Vec<String> = db
        .query("select order_number from orders order by id", 0)
        .expect("order numbers")
        .iter()
        .map(|r| r.get_string(1, ""))
        .collect();
    assert_eq!(numbers.len(), 5, "five distinct order numbers");
    for n in &numbers {
        assert_eq!(n.len(), 15, "{n}: ST- + 12 hex");
        assert!(n.starts_with("ST-"), "{n}: the ST- prefix");
        assert!(
            n[3..]
                .chars()
                .all(|c| c.is_ascii_hexdigit() && (c.is_ascii_digit() || c.is_ascii_uppercase())),
            "{n}: 12 uppercase hex chars"
        );
    }
    assert_eq!(
        mismatches(
            &mut db,
            "select o.id from orders o \
             join stores s on s.id = o.store_id \
             where o.currency <> s.currency"
        ),
        0,
        "an order's currency follows its store"
    );
    assert_eq!(
        mismatches(&mut db, "select id from orders where status <> 'pending'"),
        0,
        "the source vocabulary: status stays 'pending' even on paid orders"
    );
    assert_eq!(
        mismatches(
            &mut db,
            "select o.id from orders o \
             left join order_items oi on oi.order_id = o.id \
             group by o.id, o.total_minor \
             having o.total_minor <> coalesce(sum(oi.line_total_minor), 0)"
        ),
        0,
        "an order's total is the sum of its item lines"
    );
    assert_eq!(
        mismatches(
            &mut db,
            "select oi.id from order_items oi \
             join products p on p.id = oi.product_id \
             where oi.unit_price_minor <> cast(p.price * 100 as unsigned) \
                or oi.product_name <> p.name \
                or oi.line_total_minor <> oi.unit_price_minor * oi.quantity"
        ),
        0,
        "item snapshots match the catalog: major price x100, name, line = unit x qty"
    );
    let paid = db
        .query("select payment_status from orders order by id", 0)
        .expect("payment statuses")
        .iter()
        .map(|r| r.get_string(1, ""))
        .collect::<Vec<_>>();
    assert_eq!(
        paid.iter().filter(|s| **s == "paid").count(),
        2,
        "the census carries a paid/unpaid mix"
    );
    assert_eq!(
        paid.iter().filter(|s| **s == "unpaid").count(),
        3,
        "the census carries a paid/unpaid mix"
    );

    // ---- checkout sessions: one per order, manual provider, unique
    // token hashes ----
    assert_eq!(
        mismatches(
            &mut db,
            "select cs.id from checkout_sessions cs \
             join orders o on o.id = cs.order_id \
             where cs.provider <> 'manual' or cs.store_id <> o.store_id"
        ),
        0,
        "sessions are manual-provider rows in the order's store"
    );
    assert_eq!(
        mismatches(
            &mut db,
            "select order_id from checkout_sessions group by order_id having count(*) <> 1"
        ),
        0,
        "exactly one session per order"
    );
    assert_eq!(
        mismatches(
            &mut db,
            "select public_token_hash from checkout_sessions group by public_token_hash having count(*) <> 1"
        ),
        0,
        "unique token hashes"
    );

    // ---- determinism: a second generate reproduces the census
    // byte-for-byte (the drop + recreate resets the auto-increment ids,
    // so the id-keyed snapshot is the full determinism check) ----
    let first = snapshot(&mut db);
    mock.generate(&mut db).expect("generate (second run)");
    let second = snapshot(&mut db);
    assert_eq!(
        first, second,
        "the census is identical across two generate runs"
    );

    db.close();
}

/// The production guard (the spider7 mock convention — the guard test
/// lives here, against the flagged test schema, not as a live-I/O unit
/// test): flagging a live schema as production must be refused before
/// any DDL runs.
#[test]
fn generate_refuses_the_production_database() {
    let _g = lock();
    let mut cfg = test_config();
    cfg.production = true;
    let mut db = match Database::connect(&cfg) {
        Ok(db) => db,
        Err(e) => {
            eprintln!("live MySQL unavailable ({e}); skipping the production-guard test");
            return;
        }
    };
    let mut mock = MockMyshop::new();
    let err = mock
        .generate(&mut db)
        .expect_err("production must be refused");
    assert!(
        err.to_string()
            .contains("Cannot mock data on production database"),
        "the guard names the schema: {err}"
    );
    db.close();
}

/// Re-running `generate` on an already-seeded schema is idempotent: the
/// post-state of run N+1 equals the post-state of run N.
#[test]
fn generate_is_idempotent_on_a_seeded_schema() {
    let _g = lock();
    let Some(mut db) = bootstrap() else {
        return; // live MySQL unavailable — graceful skip
    };

    let mut mock = MockMyshop::new();
    mock.generate(&mut db).expect("generate");
    let a = snapshot(&mut db);
    mock.generate(&mut db).expect("generate again");
    mock.generate(&mut db).expect("generate a third time");
    let b = snapshot(&mut db);
    assert_eq!(a, b, "drop + recreate leaves the census unchanged");

    db.close();
}
