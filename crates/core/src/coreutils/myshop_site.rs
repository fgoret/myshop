//! The single-site registry for the local box (myshop-port ticket 05,
//! spec §4.3) — the `HTTP_HOST` resolution reduced to one site entry.
//!
//! Mirrors spider7's `coreutils.site6.Site6` enum shape (variant order,
//! `for_name`'s miss error, the `all_sites` registry) re-keyed to myshop's
//! one production site: the local box, host `myshop` (the Apache vhost's
//! `ServerName`, ticket 04), production schema `myshop`. Spider7's site
//! flavors (front / stock / rest) are dropped — myshop has no spider6
//! flavor dispatch.
//!
//! The schema names here honor the `MYSHOP_DB_NAME` / `MYSHOP_TEST_DB_NAME`
//! env overrides ahead of the site's registered names (spider7's
//! `DbConfig::test` pattern: spawn/live tests point at dedicated schemas
//! without re-registering the site).

use std::collections::HashMap;
use std::sync::LazyLock;

use common::misc::SpiderException;

/// The env override of the site's production schema, honored ahead of the
/// registered name (`myshop`).
pub const PRODUCTION_DB_NAME_ENV: &str = "MYSHOP_DB_NAME";

/// The env override of the site's test schema, honored ahead of the
/// registered test name (`test-myshop`).
pub const TEST_DB_NAME_ENV: &str = "MYSHOP_TEST_DB_NAME";

/// All MyShop deployment sites — the single-site registry (spec §4.3).
///
/// Variant order mirrors spider7's `Site6` (`Empty` first, production
/// entries after).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum MyshopSite {
    /// No site (absent / unknown host) — mirrors `Site6::Empty`.
    Empty,
    /// The local box: host `myshop` (ticket 04's Apache vhost), production
    /// schema `myshop`, test schema `test-myshop`.
    Local,
}

impl MyshopSite {
    /// The site's host name — the `HTTP_HOST` key `for_name` resolves.
    /// `"myshop"` for `Local` (the dedicated vhost's `ServerName`); `""`
    /// for `Empty`.
    pub fn site_name(&self) -> &'static str {
        match self {
            MyshopSite::Empty => "",
            MyshopSite::Local => "myshop",
        }
    }

    /// The site's description.
    pub fn description(&self) -> &'static str {
        match self {
            MyshopSite::Empty => "",
            MyshopSite::Local => "MyShop local box",
        }
    }

    /// Whether mock data is permitted for this site (`MockMyshop` seeds
    /// non-production schemas — the guard is on the db's `production` flag,
    /// this flag on the site; mirrors `Site6::allow_mock`).
    pub fn allow_mock(&self) -> bool {
        matches!(self, MyshopSite::Local)
    }

    /// The production schema this site resolves to: the
    /// [`PRODUCTION_DB_NAME_ENV`] (`MYSHOP_DB_NAME`) override ahead of the
    /// registered site name (`myshop`); `""` for `Empty` (no schema).
    pub fn db_name(&self) -> String {
        match self {
            MyshopSite::Empty => String::new(),
            MyshopSite::Local => {
                std::env::var(PRODUCTION_DB_NAME_ENV).unwrap_or_else(|_| "myshop".to_string())
            }
        }
    }

    /// The test schema this site resolves to: the
    /// [`TEST_DB_NAME_ENV`] (`MYSHOP_TEST_DB_NAME`) override ahead of the
    /// registered test name (`test-myshop`); `""` for `Empty`.
    pub fn test_db_name(&self) -> String {
        match self {
            MyshopSite::Empty => String::new(),
            MyshopSite::Local => {
                std::env::var(TEST_DB_NAME_ENV).unwrap_or_else(|_| "test-myshop".to_string())
            }
        }
    }

    /// Every site keyed by its site name — the registry `for_name` looks
    /// up (mirrors `Site6::allSites`).
    pub fn all_sites() -> &'static HashMap<String, MyshopSite> {
        static MAP: LazyLock<HashMap<String, MyshopSite>> = LazyLock::new(|| {
            [MyshopSite::Empty, MyshopSite::Local]
                .into_iter()
                .filter(|s| !s.site_name().is_empty())
                .map(|s| (s.site_name().to_string(), s))
                .collect()
        });
        &MAP
    }

    /// Look up a site by its host name (`HTTP_HOST`). Mirrors
    /// `Site6.forName`, which throws `SpiderException("Invalid site name:
    /// {name}")` on a miss and does **not** fall back to `Empty`.
    pub fn for_name(name: &str) -> Result<MyshopSite, SpiderException> {
        MyshopSite::all_sites()
            .get(name)
            .copied()
            .ok_or_else(|| SpiderException::new(format!("Invalid site name: {name}")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_sites_registers_the_single_local_box_site() {
        let all = MyshopSite::all_sites();
        assert_eq!(all.len(), 1, "one site entry for the local box");
        assert_eq!(all.get("myshop"), Some(&MyshopSite::Local));
    }

    #[test]
    fn for_name_hits_the_local_site_and_misses_others() {
        assert_eq!(MyshopSite::for_name("myshop"), Ok(MyshopSite::Local));
        let err = MyshopSite::for_name("nosuchsite").unwrap_err();
        assert_eq!(err.msg, "Invalid site name: nosuchsite");
    }

    #[test]
    fn the_local_site_carries_the_production_and_test_schemas() {
        // The env overrides are honored ahead of the site names (spec §4.3;
        // single-threaded test harness — the env var is mutated only here).
        let site = MyshopSite::Local;
        assert_eq!(site.db_name(), "myshop");
        assert_eq!(site.test_db_name(), "test-myshop");
        std::env::set_var(PRODUCTION_DB_NAME_ENV, "alt-prod");
        std::env::set_var(TEST_DB_NAME_ENV, "alt-test");
        assert_eq!(site.db_name(), "alt-prod");
        assert_eq!(site.test_db_name(), "alt-test");
        std::env::remove_var(PRODUCTION_DB_NAME_ENV);
        std::env::remove_var(TEST_DB_NAME_ENV);
        assert_eq!(site.db_name(), "myshop");
    }

    #[test]
    fn the_empty_site_carries_no_schema() {
        assert_eq!(MyshopSite::Empty.site_name(), "");
        assert_eq!(MyshopSite::Empty.db_name(), "");
        assert_eq!(MyshopSite::Empty.test_db_name(), "");
        assert!(!MyshopSite::Empty.allow_mock());
    }

    #[test]
    fn the_local_site_allows_mock() {
        assert!(MyshopSite::Local.allow_mock());
    }
}
