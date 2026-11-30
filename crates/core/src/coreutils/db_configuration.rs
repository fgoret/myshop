//! DB configuration — copied from spider7's `crates/core/src/coreutils/db_configuration.rs`
//! (myshop-port ticket 05), which itself ports spider6
//! `coreutils.DBConfiguration`; the `Site6` overloads are re-keyed to the
//! single-site [`MyshopSite`] registry.
//!
//! The source is an `abstract class DBConfiguration` that each module's
//! `object` extends to supply its own `sites` map (site name -> connection
//! params), the list of model tables it owns, the list of view tables, and the
//! table names to ignore when diffing the schema. It then offers the
//! connect/close lifecycle (`apply`, `ifConfigured`, `connectTo`), a `dbName`
//! lookup, and `mapTables` (register the owned tables on a live [`Database`]).
//!
//! Rust has no inheritance, so the concrete "module object" shape is kept as a
//! plain [`DbConfiguration`] struct the module owns; the source's
//! `DBConfiguration.Empty` object becomes [`DbConfiguration::empty`].
//!
//! Provenance: spider6 `core/src/main/scala/coreutils/DBConfiguration.scala`.

use std::collections::HashMap;
use std::fmt;

use common::database::connection::{Database, DbConfig};
use common::database::AnyTable;
use common::misc::exception::DbException;

use crate::coreutils::myshop_site::MyshopSite;

/// Per-site connection parameters. Mirrors the source `DBConfiguration.Params`
/// case class (`dbName`, `user = "fg"`, `password = ""`, `production`).
///
/// The source bakes a fixed `jdbc:mysql://localhost` URL into `Database` — a
/// unix socket — so `socket_path` (default `/run/mysqld/mysqld.sock`) is the
/// connect mechanism; `host`/`port` are not part of the source `Params` and
/// not of the ported [`DbConfig`] either (ticket 148).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DbParams {
    socket_path: String,
    db_name: String,
    user: String,
    password: String,
    production: bool,
}

impl DbParams {
    /// Build params with the source's defaults (`user = "fg"`,
    /// `password = ""`) and the local unix socket.
    pub fn new(db_name: impl Into<String>, production: bool) -> Self {
        Self {
            socket_path: "/run/mysqld/mysqld.sock".into(),
            db_name: db_name.into(),
            user: "fg".into(),
            password: String::new(),
            production,
        }
    }

    /// Set the unix socket path the connect uses (the source's
    /// `jdbc:mysql://localhost` was a socket URL). Mirrors the
    /// `socket_path` component of the ported `DbConfig`.
    pub fn socket_path(mut self, socket_path: impl Into<String>) -> Self {
        self.socket_path = socket_path.into();
        self
    }

    /// Set the user; overrides the source default `"fg"`. Mirrors `Params.user`.
    pub fn user(mut self, user: impl Into<String>) -> Self {
        self.user = user.into();
        self
    }

    /// Set the password; overrides the source default `""`. Mirrors
    /// `Params.password`.
    pub fn password(mut self, password: impl Into<String>) -> Self {
        self.password = password.into();
        self
    }

    /// The configured database name. Mirrors `Params.dbName`.
    pub fn db_name(&self) -> &str {
        &self.db_name
    }

    /// The configured production flag. Mirrors `Params.production`.
    pub fn production(&self) -> bool {
        self.production
    }

    /// The configured user. Mirrors the source `Params.user` (defaults to
    /// `"fg"` unless overridden). Named `user_name` so the `user(..)`
    /// builder keeps the source field name.
    pub fn user_name(&self) -> &str {
        &self.user
    }

    /// Build the connection parameters used to open a [`Database`].
    fn to_config(&self) -> DbConfig {
        DbConfig {
            socket_path: self.socket_path.clone(),
            db_name: self.db_name.clone(),
            user: self.user.clone(),
            password: self.password.clone(),
            production: self.production,
        }
    }
}

/// A module's database configuration: which sites it can connect to, which
/// tables/views it owns, and which tables to ignore. Mirrors the source
/// `abstract class DBConfiguration` (concrete form chosen per the ticket).
#[derive(Default)]
pub struct DbConfiguration {
    sites: HashMap<String, DbParams>,
    models: Vec<Box<dyn AnyTable>>,
    views: Vec<Box<dyn AnyTable>>,
    ignored_tables: Vec<String>,
}

impl fmt::Debug for DbConfiguration {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DbConfiguration")
            .field("sites", &self.sites)
            .field("models", &self.models.len())
            .field("views", &self.views.len())
            .field("ignored_tables", &self.ignored_tables)
            .finish()
    }
}

impl DbConfiguration {
    /// An empty configuration (no sites, models, views, or ignored tables).
    /// Mirrors `DBConfiguration.Empty`.
    pub fn empty() -> Self {
        Self::default()
    }

    /// A fresh empty configuration.
    pub fn new() -> Self {
        Self::default()
    }

    // ------------------------------------------------------------------
    // Builders
    // ------------------------------------------------------------------

    /// Add a site and its connection params. Mirrors a `sites` entry.
    pub fn add_site(mut self, name: impl Into<String>, params: DbParams) -> Self {
        self.sites.insert(name.into(), params);
        self
    }

    /// Add a model table the module owns. Mirrors the source `models` list.
    pub fn add_model(mut self, model: Box<dyn AnyTable>) -> Self {
        self.models.push(model);
        self
    }

    /// Add a view the module owns. Mirrors the source `views` list.
    pub fn add_view(mut self, view: Box<dyn AnyTable>) -> Self {
        self.views.push(view);
        self
    }

    /// Add a table name to ignore when diffing the schema. Mirrors the
    /// source `ignoredTables` list.
    pub fn add_ignored_table(mut self, name: impl Into<String>) -> Self {
        self.ignored_tables.push(name.into());
        self
    }

    // ------------------------------------------------------------------
    // Accessors
    // ------------------------------------------------------------------

    /// The configured sites keyed by site name. Mirrors `val sites`.
    pub fn sites(&self) -> &HashMap<String, DbParams> {
        &self.sites
    }

    /// The owned model tables. Mirrors `val models`.
    pub fn models(&self) -> &[Box<dyn AnyTable>] {
        &self.models
    }

    /// The owned view tables. Mirrors `val views`.
    pub fn views(&self) -> &[Box<dyn AnyTable>] {
        &self.views
    }

    /// The table names to ignore when diffing. Mirrors `val ignoredTables`.
    pub fn ignored_tables(&self) -> &[String] {
        &self.ignored_tables
    }

    /// Whether a site is configured. Mirrors `isConfigured`.
    pub fn is_configured(&self, site_name: &str) -> bool {
        self.sites.contains_key(site_name)
    }

    /// The database name for a site, or `""` when unconfigured. Mirrors
    /// `dbName`.
    pub fn db_name(&self, site_name: &str) -> String {
        self.sites
            .get(site_name)
            .map(|p| p.db_name.clone())
            .unwrap_or_default()
    }

    // ------------------------------------------------------------------
    // Connect / lifecycle
    // ------------------------------------------------------------------

    /// Open a [`Database`] for a site, or the [`Database::empty`] sentinel
    /// when the site is unconfigured. The caller owns the returned handle
    /// (and its [`Database::close`]). Mirrors `connectTo`.
    pub fn connect_to(&self, site_name: &str) -> Result<Database, DbException> {
        self.open(site_name)
    }

    /// `connect_to` by [`MyshopSite`] (uses the site's `site_name`). Mirrors spider7's
    /// `connect_to_site6` re-keyed to the single-site registry (myshop-port ticket 05).
    pub fn connect_to_myshop_site(&self, site: MyshopSite) -> Result<Database, DbException> {
        self.connect_to(site.site_name())
    }

    /// Open a [`Database`], run `f` on it, and close it when the block returns
    /// **or panics** (the source's `try/finally`). Unconfigured sites run the
    /// block on the [`Database::empty`] sentinel. Mirrors `apply`.
    pub fn with_site<R>(
        &self,
        site_name: &str,
        f: impl FnOnce(&mut Database) -> R,
    ) -> Result<R, DbException> {
        let mut db = self.open(site_name)?;
        // `DbCloseGuard` releases the connection on drop, so both the block's
        // normal return and a panic close it (the source's `try/finally`).
        let guard = DbCloseGuard { db: &mut db };
        let out = f(guard.db);
        Ok(out)
    }

    /// `with_site` by [`MyshopSite`] (uses the site's `site_name`). Mirrors spider7's
    /// `with_site6` re-keyed to the single-site registry (myshop-port ticket 05).
    pub fn with_myshop_site<R>(
        &self,
        site: MyshopSite,
        f: impl FnOnce(&mut Database) -> R,
    ) -> Result<R, DbException> {
        self.with_site(site.site_name(), f)
    }

    /// Run `f` only when the site is configured; `Ok(None)` otherwise.
    /// Mirrors `ifConfigured`.
    pub fn if_configured<R>(
        &self,
        site_name: &str,
        f: impl FnOnce(&mut Database) -> R,
    ) -> Result<Option<R>, DbException> {
        if self.is_configured(site_name) {
            Ok(Some(self.with_site(site_name, f)?))
        } else {
            Ok(None)
        }
    }

    /// `if_configured` by [`MyshopSite`] (uses the site's `site_name`). Mirrors spider7's
    /// `if_configured_site6` re-keyed to the single-site registry (myshop-port ticket 05).
    pub fn if_configured_myshop_site<R>(
        &self,
        site: MyshopSite,
        f: impl FnOnce(&mut Database) -> R,
    ) -> Result<Option<R>, DbException> {
        self.if_configured(site.site_name(), f)
    }

    /// Register every owned model table on a live [`Database`]. Mirrors
    /// `mapTables` (views are read-only and not registered).
    pub fn map_tables(&self, db: &mut Database) {
        for m in &self.models {
            db.add_table(m.as_ref());
        }
    }

    /// Open a [`Database`] for a site, or the empty sentinel when unconfigured.
    pub fn open(&self, site_name: &str) -> Result<Database, DbException> {
        match self.sites.get(site_name) {
            Some(params) => Database::connect(&params.to_config()),
            None => Ok(Database::empty()),
        }
    }
}

/// Closes a [`Database`] when it goes out of scope, including on panic. This
/// is the Rust equivalent of the source's `try { block } finally { db.close() }`
/// in `DBConfiguration.apply`.
struct DbCloseGuard<'a> {
    db: &'a mut Database,
}

impl Drop for DbCloseGuard<'_> {
    fn drop(&mut self) {
        self.db.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::panic::{catch_unwind, AssertUnwindSafe};

    #[test]
    fn db_params_defaults() {
        // Mirrors source Params: user defaults to "fg", password to ""; the
        // connect path is the local unix socket (ticket 147).
        let p = DbParams::new("testdb", true);
        let c = p.to_config();
        assert_eq!(c.db_name, "testdb");
        assert_eq!(c.user, "fg");
        assert_eq!(c.password, "");
        assert!(c.production);
        assert_eq!(c.socket_path, "/run/mysqld/mysqld.sock");
        // Builder overrides.
        let c = DbParams::new("db", false)
            .user("alice")
            .password("pw")
            .socket_path("/tmp/myshop.sock")
            .to_config();
        assert_eq!(c.user, "alice");
        assert_eq!(c.password, "pw");
        assert_eq!(c.socket_path, "/tmp/myshop.sock");
        assert!(!c.production);
    }

    #[test]
    fn empty_configuration_shape() {
        let cfg = DbConfiguration::empty();
        assert!(cfg.sites().is_empty());
        assert!(cfg.models().is_empty());
        assert!(cfg.views().is_empty());
        assert!(cfg.ignored_tables().is_empty());
        assert!(!cfg.is_configured("marina"));
        assert_eq!(cfg.db_name("marina"), "");
    }

    #[test]
    fn db_name_returns_empty_when_unconfigured() {
        let cfg = DbConfiguration::new().add_site("test", DbParams::new("testdb", false));
        assert_eq!(cfg.db_name("test"), "testdb");
        assert_eq!(cfg.db_name("nope"), "");
        assert!(cfg.is_configured("test"));
        assert!(!cfg.is_configured("nope"));
    }

    #[test]
    fn with_site_runs_block_on_empty_db_when_unconfigured() {
        // Unconfigured site -> Database::empty() ("No Connection"), block still
        // runs and the sentinel is closed.
        let cfg = DbConfiguration::new();
        let out = cfg
            .with_site("absent", |db| (db.name().to_string(), db.is_connected()))
            .expect("empty site must not error");
        assert_eq!(out, ("No Connection".to_string(), false));
    }

    #[test]
    fn with_site_guard_runs_on_panic() {
        // Unconfigured site -> EmptyDB, so this needs no live connection. It
        // still exercises the `DbCloseGuard` Drop-on-panic path (the Rust form
        // of the source `try/finally`); a live-connection variant lives in the
        // integration test.
        let cfg = DbConfiguration::new();
        let res = catch_unwind(AssertUnwindSafe(|| {
            cfg.with_site("absent", |_db| -> String { panic!("boom") })
        }));
        assert!(res.is_err(), "block panic must propagate through with_site");
    }

    #[test]
    fn if_configured_none_when_unconfigured() {
        let cfg = DbConfiguration::new();
        assert_eq!(
            cfg.if_configured("absent", |db| db.name().to_string())
                .expect("empty site"),
            None
        );
    }

    #[test]
    fn myshop_site_overloads_forward_to_site_name() {
        // `MyshopSite::Empty` has an empty site name -> unconfigured, like any
        // missing site. This exercises the forwarding to the `&str` methods.
        let cfg = DbConfiguration::new();
        assert_eq!(
            cfg.with_myshop_site(MyshopSite::Empty, |db| db.name().to_string())
                .expect("empty site must not error"),
            "No Connection".to_string()
        );
        assert!(cfg.connect_to_myshop_site(MyshopSite::Empty).is_ok());
    }
}
