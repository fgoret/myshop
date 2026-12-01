//! The `s=` store-dimension framework glue shared by the shop
//! (`m=shop`, tickets 08/09) and office (`m=office`, tickets 08/12)
//! modules (myshop-port ticket 08, spec §3.1–§3.2 + §4.6): the request's
//! DB open (spider7's `framework::bank::open` shape — the site's registered db name
//! with the `MYSHOP_DB_NAME` env override ahead, every DB failure
//! degrades to the no-DB shape, never a 500), the store resolution off
//! the `s=` param (slug match; absent or unknown → the default store,
//! spec §3.1), the store's pinned theme key off `theme_settings` (the
//! storefront's server-rendered `data-theme`, spec §4.6; the `default`
//! house fallback when the store has no settings row), and the
//! published-store list the office store switcher builds.
//!
//! The modules keep their own `c`/`a` dispatch; this module only carries
//! the store dimension they share.

use std::collections::HashSet;

use common::database::connection::{Database, DbConfig};
use core::coreutils::myshop_site::{MyshopSite, PRODUCTION_DB_NAME_ENV};
use core::models::shop::shop_database::ShopDatabase;
use core::models::shop::store::Store;
use core::models::shop::theme_settings::ThemeSettings;

/// The house theme key (spec §4.6): the `<html data-theme>` value every
/// surface renders when no other theme resolves — a store without a
/// `theme_settings` row, the office server baseline, the landing.
pub const DEFAULT_THEME: &str = "default";

/// Open this request's DB (spider7's `framework::bank::open` shape): the
/// `MYSHOP_DB_NAME` env override ahead of the site's registered db name,
/// the `DbConfig::test` connect. `None` when the site is unknown or the
/// connect fails — eprintln'd, never a 500 (the no-DB degrade).
pub fn open_db(site_name: &str) -> Option<Database> {
    let Ok(site) = MyshopSite::for_name(site_name) else {
        eprintln!("myshop: db open: unknown site '{site_name}'");
        return None;
    };
    let db_name = std::env::var(PRODUCTION_DB_NAME_ENV)
        .unwrap_or_else(|_| ShopDatabase::new().db_name(site.site_name()));
    match Database::connect(&DbConfig::test(&db_name)) {
        Ok(db) => Some(db),
        Err(e) => {
            eprintln!("myshop: db open: db connect failed: {}", e.msg);
            None
        }
    }
}

/// The `s=` param's resolved store (spec §3.1): a slug match on
/// `store_slug`, absent/empty/unknown → the default store (the first
/// seeded, deterministic). `None` when the DB is empty / the lookup
/// fails.
pub fn resolve_store(db: &mut Database, slug: Option<&str>) -> Option<Store> {
    match slug {
        Some(s) if !s.trim().is_empty() => Store::find_by_slug(db, s.trim(), &HashSet::new())
            .ok()
            .flatten()
            .or_else(|| default_store(db)),
        _ => default_store(db),
    }
}

/// The default store (spec §3.1) — the smallest-id published row.
fn default_store(db: &mut Database) -> Option<Store> {
    Store::default_store(db, &HashSet::new()).ok().flatten()
}

/// The store's pinned theme key (spec §4.6): the `theme_settings`
/// `theme_key`, the `default` house fallback when the store has no
/// settings row.
pub fn theme_key(db: &mut Database, store: &Store) -> String {
    ThemeSettings::find_by_store(db, store.id, &HashSet::new())
        .ok()
        .flatten()
        .map(|ts| ts.theme_key)
        .unwrap_or_else(|| DEFAULT_THEME.into())
}

/// The published stores in seed (`id`) order — the office store
/// switcher's list (spec §3.2).
pub fn published_stores(db: &mut Database) -> Option<Vec<Store>> {
    Store::published(db, &HashSet::new()).ok()
}

/// The resolved store's slug (`""` on the no-DB degrade — an absent
/// `s=` resolves the default store, the degrade's shape). Shared by the
/// shop and office view `href` builders (the store dimension both
/// surfaces carry).
pub fn slug_of(store: Option<&Store>) -> &str {
    store.map(|s| s.store_slug.as_str()).unwrap_or("")
}

/// The inter-page link's `&s=<slug>` store-scoping param (`""` for a
/// slug-less link, which stays on the resolved / default store). The
/// shared `href` seam the shop and office view builders both append.
pub fn s_param(slug: &str) -> String {
    if slug.is_empty() {
        String::new()
    } else {
        format!("&s={slug}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The no-settings arm of spec §4.6: a store without a
    /// `theme_settings` row renders the `default` house palette (the
    /// empty sentinel has no row — the independent expected literal is
    /// `"default"`, spec §4.6).
    #[test]
    fn a_store_without_a_settings_row_resolves_the_default_theme() {
        let store = Store {
            id: 42,
            store_name: "No Theme Demo".into(),
            ..Default::default()
        };
        let mut db = Database::empty();
        assert_eq!(theme_key(&mut db, &store), "default");
    }

    /// `resolve_store` with a slug absent from the DB degrades to the
    /// default store (spec §3.1: unknown `s` → the default store) — on
    /// the empty sentinel both arms return `None` (no rows at all).
    #[test]
    fn an_unknown_slug_degrades_to_the_default_store() {
        let mut db = Database::empty();
        assert!(
            resolve_store(&mut db, Some("nosuch-slug")).is_none(),
            "empty DB: no slug match and no default row"
        );
        assert!(
            resolve_store(&mut db, None).is_none(),
            "empty DB: the absent-slug arm finds no default row either"
        );
    }
}
