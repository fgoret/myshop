//! Opt-in production census seed (myshop-port ticket 15 — the e2e host
//! pin). The deployed binary (`/opt/www/myshop/myshop.cgi` behind the
//! user-managed `myshop` vhost) resolves host `myshop` to the production
//! schema `myshop`; until that schema carries the census the installed
//! app serves its no-DB-shaped degrade (200 pages, `data-theme="default"`,
//! the placeholder store label). The Playwright suite (`e2e/`) drives the
//! installed binary against the census, so the seed is a prerequisite.
//!
//! **Opt-in**: the test runs `MockMyshop::generate` only when
//! `MYSHOP_SEED_PROD=1` — a plain `cargo test --workspace` never opens
//! the production schema (the live-DB tests all key off `test-myshop`).
//! The guard trick: the mock's production guard keys off the `DbConfig`
//! `production` flag, not the schema name, so the production schema is
//! opened through the non-production `DbConfig::test` constructor —
//! exactly what `generate` requires ("any open non-production schema").
//!
//! **Repeatable**: `generate` drops + recreates + re-seeds, and the
//! census is deterministic (ticket 07), so re-running the seed resets
//! `myshop` to the clean spec §6 census (any e2e-placed orders /
//! office-created products are swept).
//!
//! Run: `MYSHOP_SEED_PROD=1 cargo test -p mock --test seed_production`

use common::database::connection::{Database, DbConfig};

/// The production schema name (ticket 04's db; the `MyshopSite::Local`
/// registered production name — spelled out here: the opt-in path names
/// its target explicitly and does not ride an env override).
const PROD_SCHEMA: &str = "myshop";

#[test]
fn seed_the_production_census_on_opt_in() {
    let opted_in = std::env::var("MYSHOP_SEED_PROD")
        .map(|v| v == "1")
        .unwrap_or(false);
    if !opted_in {
        eprintln!(
            "MYSHOP_SEED_PROD unset — skipping the production census seed \
             (run: MYSHOP_SEED_PROD=1 cargo test -p mock --test seed_production)"
        );
        return;
    }

    // Non-production DbConfig against the production schema name: the
    // mock's production guard keys off the config flag, not the schema.
    let mut db = match Database::connect(&DbConfig::test(PROD_SCHEMA)) {
        Ok(db) => db,
        Err(e) => {
            eprintln!("live MySQL unavailable ({e}); skipping the production seed");
            return;
        }
    };

    let mut mock = mock::MockMyshop::new();
    mock.generate(&mut db).expect("the production census seed");

    // The post-state the e2e suite drives against (spec §6 counts; the
    // default store is the first seeded — `altura`).
    let mut count = |table: &str| -> i32 {
        db.query(&format!("select count(*) from {table}"), 0)
            .expect("count query")
            .first()
            .map(|r| r.get_int(1, 0))
            .unwrap_or(-1)
    };
    assert_eq!(count("stores"), 5, "5 stores");
    assert_eq!(count("theme_settings"), 5, "5 theme_settings");
    assert_eq!(count("products"), 120, "120 products");
    assert_eq!(count("storefront_media"), 120, "120 media rows");
    assert_eq!(count("store_products"), 120, "120 listings");
    assert_eq!(count("orders"), 5, "5 seeded orders");
    println!(
        "seeded production `{PROD_SCHEMA}`: the spec §6 census \
         (5 stores / 120 products / 5 orders; default store `altura`)"
    );
    db.close();
}
