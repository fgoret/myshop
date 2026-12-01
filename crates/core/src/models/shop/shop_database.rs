//! The shop module's database registry, mirroring spider7's
//! `models.bank.BankDatabase` shape (the `ShopDatabase` analog): a
//! fully-populated [`DbConfiguration`] (ticket 05) — the spec §4.3 single
//! site (`myshop`, production db `myshop`) plus the eight ticket 06 model
//! tables. `with_site` / `connect_to` / `is_configured` / `db_name` /
//! `map_tables` are all inherited from the base.
//!
//! The source (upstream) had one schema; the spec §4.3 port collapses
//! resolution to the single local site. No views, no ignored tables.

use common::database::connection::Database;
use common::misc::DbException;

use crate::coreutils::db_configuration::{DbConfiguration, DbParams};
use crate::models::shop::{
    checkout_session, order, order_item, product, store, store_product, storefront_media,
    theme_settings,
};

/// The spec §4.3 single site, verbatim: `(siteName, dbName, production)`.
/// The production flag gates `create_all_tables` / `drop_all_tables` on the
/// site's db `myshop` (spec §4.3: "production flag gates drop/recreate").
const SITES: &[(&str, &str, bool)] = &[("myshop", "myshop", true)];

/// The shop module's database configuration. Mirrors the spec §4.3
/// single-site registry: one site, the eight ticket 06 model tables.
pub struct ShopDatabase {
    inner: DbConfiguration,
}

impl ShopDatabase {
    /// Build the fully-populated shop registry: the single site plus the
    /// eight spec §5 model tables.
    pub fn new() -> Self {
        let mut cfg = DbConfiguration::new();

        for (site, db_name, production) in SITES {
            cfg = cfg.add_site(*site, DbParams::new(*db_name, *production));
        }

        // The eight model tables, in the spec §5 order.
        cfg = cfg.add_model(Box::new(store::store_table()));
        cfg = cfg.add_model(Box::new(product::product_table()));
        cfg = cfg.add_model(Box::new(store_product::store_product_table()));
        cfg = cfg.add_model(Box::new(storefront_media::storefront_media_table()));
        cfg = cfg.add_model(Box::new(order::order_table()));
        cfg = cfg.add_model(Box::new(order_item::order_item_table()));
        cfg = cfg.add_model(Box::new(checkout_session::checkout_session_table()));
        cfg = cfg.add_model(Box::new(theme_settings::theme_settings_table()));

        Self { inner: cfg }
    }

    /// The configured sites keyed by site name. Mirrors the spec §4.3
    /// single-site registry.
    pub fn sites(&self) -> &std::collections::HashMap<String, DbParams> {
        self.inner.sites()
    }

    /// The owned model tables.
    pub fn models(&self) -> &[Box<dyn common::database::AnyTable>] {
        self.inner.models()
    }

    /// The owned view tables (none in the spec §5 port).
    pub fn views(&self) -> &[Box<dyn common::database::AnyTable>] {
        self.inner.views()
    }

    /// The table names to skip when diffing the schema (none in the spec
    /// §5 port).
    pub fn ignored_tables(&self) -> &[String] {
        self.inner.ignored_tables()
    }

    /// Whether a site is configured.
    pub fn is_configured(&self, site_name: &str) -> bool {
        self.inner.is_configured(site_name)
    }

    /// The database name for a site, or `""` when unconfigured.
    pub fn db_name(&self, site_name: &str) -> String {
        self.inner.db_name(site_name)
    }

    /// Open a [`Database`] for a site, or the empty sentinel when unconfigured.
    /// The caller owns the handle.
    pub fn connect_to(&self, site_name: &str) -> Result<Database, DbException> {
        self.inner.connect_to(site_name)
    }

    /// Open a [`Database`] for a site, run `f` on it, and close it when the
    /// block returns or panics. Unconfigured sites run the block on the
    /// empty sentinel.
    pub fn with_site<R>(
        &self,
        site_name: &str,
        f: impl FnOnce(&mut Database) -> R,
    ) -> Result<R, DbException> {
        self.inner.with_site(site_name, f)
    }

    /// Register every owned model table on a live [`Database`].
    pub fn map_tables(&self, db: &mut Database) {
        self.inner.map_tables(db)
    }
}

impl Default for ShopDatabase {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Debug for ShopDatabase {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ShopDatabase")
            .field("inner", &self.inner)
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registers_all_eight_models() {
        let db = ShopDatabase::new();
        assert_eq!(db.models().len(), 8, "spec §5 keeps exactly 8 tables");
        assert_eq!(db.views().len(), 0, "the spec §5 port owns no views");
        assert!(db.ignored_tables().is_empty());
        // Pin the registered proto names in the spec §5 order.
        let model_names: Vec<&str> = db.models().iter().map(|m| m.proto_name()).collect();
        assert_eq!(
            model_names,
            vec![
                "stores",
                "products",
                "store_products",
                "storefront_media",
                "orders",
                "order_items",
                "checkout_sessions",
                "theme_settings"
            ]
        );
    }

    #[test]
    fn the_single_site_matches_spec_4_3() {
        // The independent expected literal (spec §4.3: single local site,
        // production db `myshop`), not `SITES`, so a typo inside the list
        // under test cannot pass.
        let expected: &[(&str, &str, bool)] = &[("myshop", "myshop", true)];
        let db = ShopDatabase::new();
        assert_eq!(db.sites().len(), 1, "spec §4.3 has one site entry");
        for (name, db_name, production) in expected {
            assert!(db.is_configured(name), "{name} must be configured");
            assert_eq!(db.db_name(name), *db_name, "{name} db name");
            assert_eq!(
                db.sites().get(*name).unwrap().production(),
                *production,
                "{name} production flag"
            );
        }
        assert!(!db.is_configured("no-such-site"));
        assert_eq!(db.db_name("no-such-site"), "");
    }

    #[test]
    fn unconfigured_site_resolves_to_the_empty_sentinel() {
        // An unconfigured site resolves to the empty "No Connection"
        // sentinel, mirroring the base `connect_to` behaviour.
        let db = ShopDatabase::new();
        let conn = db
            .connect_to("absent-site")
            .expect("empty site must not error");
        assert_eq!(conn.name(), "No Connection");
        assert!(!conn.is_connected());

        let out = db
            .with_site("absent-site", |d| (d.name().to_string(), d.is_connected()))
            .expect("empty site must not error");
        assert_eq!(out, ("No Connection".to_string(), false));
    }

    #[test]
    fn configured_site_reaches_the_connect_branch() {
        // A configured site must reach the base `open` *connect* branch,
        // never the unconfigured "No Connection" sentinel (the live
        // connection is exercised by the `shop_database_integration` test).
        let db = ShopDatabase::new();
        assert!(db.is_configured("myshop"));
        assert_eq!(db.db_name("myshop"), "myshop");

        match db.connect_to("myshop") {
            Ok(conn) => assert_ne!(
                conn.name(),
                "No Connection",
                "configured site must open a real connection"
            ),
            Err(e) => {
                eprintln!("myshop site not reachable (expected in some envs): {e}");
            }
        }
    }
}
