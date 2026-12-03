//! `Database` connection manager, ported from spider6 `database.Database`.
//!
//! Wraps the synchronous [`mysql`](https://crates.io/crates/mysql) driver. The
//! source uses JDBC; this port keeps the same public surface — connect,
//! `execute`, `query` (positional rows), `named_query` (label-keyed rows),
//! `single` / `int_list` / `string_list` / `found_rows`, transactions,
//! advisory locks, the table registry, and the id-based record cache — with
//! the connection parameters made explicit via [`DbConfig`] rather than baked
//! into a JDBC URL. The connect path is the MySQL unix socket
//! (`DbConfig::socket_path`) — the source's `jdbc:mysql://localhost` was a
//! socket URL; `host`/`port` are not part of the config, the source baked
//! them into the URL.
//!
//! ## Opening a connection and running a query
//!
//! A later MySQL-backed operation would look like:
//!
//! ```no_run
//! use common::database::connection::{Database, DbConfig};
//! use common::database::db_model::DBModel;
//! use common::database::table::RegularTable;
//! use common::framework::model::{Model, Value};
//! use common::misc::exception::DbException;
//!
//! #[derive(Clone)]
//! struct MyModel;
//! impl Model for MyModel {
//!     fn get_field(&self, n: &str) -> Value { Value::String(n.into()) }
//!     fn set_field(&mut self, _n: &str, _v: Value) {}
//!     fn opt_field(&self, _n: &str) -> Option<Value> { None }
//! }
//! impl DBModel for MyModel {}
//!
//! fn run(cfg: &DbConfig, my_table: &RegularTable<MyModel>) -> Result<(), DbException> {
//!     let mut db = Database::connect(cfg)?;
//!     let _rows = db.query("select id, name from shops", 0)?; // positional
//!     let _named = db.named_query("select id, name from shops", 0)?; // by label
//!     let _found = my_table.find(&mut db, 42, &std::collections::HashSet::new())?;
//!     Ok(())
//! }
//! ```
//!
//! Driver notes (fidelity to the source):
//! - The source's `fetchSize` argument is accepted for API parity but is a no-op
//!   on this synchronous driver (there is no streaming cursor to size).
//! - Column labels are read from each row's metadata, so `named_query` needs no
//!   separate `describe` round-trip.

use std::any::Any;
use std::sync::atomic::{AtomicBool, Ordering};

use indexmap::IndexMap;
use mysql::prelude::Queryable;
use mysql::{Conn, Opts, OptsBuilder, Row};

use crate::database::row::{IndexedRow, NamedRow};
use crate::database::table::AnyTable;
use crate::framework::logger::Logger;
use crate::framework::stuff::qs;
use crate::misc::exception::DbException;

/// Global flag mirroring the source's `Database.printQueries`.
static PRINT_QUERIES: AtomicBool = AtomicBool::new(false);

/// Turn on/off printing of every issued query (gated by [`Logger::log`]).
pub fn set_print_queries(v: bool) {
    PRINT_QUERIES.store(v, Ordering::SeqCst);
}

fn print_queries() -> bool {
    PRINT_QUERIES.load(Ordering::SeqCst)
}

/// Connection parameters for a [`Database`]. All fields are configurable;
/// the in-process tests build theirs via [`DbConfig::test`]. The connect is
/// made over the unix `socket_path` (see the module note).
#[derive(Debug, Clone)]
pub struct DbConfig {
    pub socket_path: String,
    pub db_name: String,
    pub user: String,
    pub password: String,
    pub production: bool,
}

impl Default for DbConfig {
    fn default() -> Self {
        Self {
            socket_path: "/run/mysqld/mysqld.sock".into(),
            db_name: "test".into(),
            user: "fg".into(),
            password: String::new(),
            production: false,
        }
    }
}

impl DbConfig {
    /// A local test-DB config: the given schema (`db_name`), user `fg`, empty
    /// password, not production, over the default unix socket — the shape the
    /// source's `Database` baked in (`jdbc:mysql://localhost` +
    /// `Params{user="fg", password=""}`). The single constructor the
    /// in-process tests use (ticket 148 swept the ~120 test files onto it).
    pub fn test(schema: &str) -> Self {
        Self {
            db_name: schema.to_string(),
            ..Default::default()
        }
    }
}

/// A MySQL connection plus bookkeeping. Mirrors the source `case class
/// Database` + `object Database`.
pub struct Database {
    config: DbConfig,
    conn: Option<Conn>,
    /// EmptyDB mode: never connect, queries return nothing.
    no_conn: bool,
    query_count: i64,
    tables: IndexMap<String, Box<dyn AnyTable>>,
    int_cache: IndexMap<String, IndexMap<i32, Option<Box<dyn Any>>>>,
    string_cache: IndexMap<String, IndexMap<String, Option<Box<dyn Any>>>>,
}

impl Database {
    fn new_unconnected(config: DbConfig, no_conn: bool) -> Self {
        Self {
            config,
            conn: None,
            no_conn,
            query_count: 0,
            tables: IndexMap::new(),
            int_cache: IndexMap::new(),
            string_cache: IndexMap::new(),
        }
    }

    /// Open a connection using `cfg` (the source's `object Database.apply`).
    pub fn connect(cfg: &DbConfig) -> Result<Database, DbException> {
        let mut db = Self::new_unconnected(cfg.clone(), false);
        db.reconnect()?;
        Ok(db)
    }

    /// The `EmptyDB` sentinel: no live connection, no-op `execute`, empty
    /// queries. Mirrors `object EmptyDB` (named `"No Connection"`).
    pub fn empty() -> Self {
        Self::new_unconnected(
            DbConfig {
                db_name: "No Connection".into(),
                ..Default::default()
            },
            true,
        )
    }

    /// Open two databases (same credentials as `cfg`, second one
    /// named `db2`) for the duration of `block`, then close both. Mirrors the
    /// source's `Database.connect2`.
    pub fn connect2<R>(
        cfg: &DbConfig,
        db2: &str,
        block: impl FnOnce(&mut Database, &mut Database) -> Result<R, DbException>,
    ) -> Result<R, DbException> {
        let mut c1 = Self::connect(cfg)?;
        let mut cfg2 = cfg.clone();
        cfg2.db_name = db2.to_string();
        let mut c2 = Self::connect(&cfg2)?;
        let r = block(&mut c1, &mut c2)?;
        c1.close();
        c2.close();
        Ok(r)
    }

    /// Open three databases (same credentials as `cfg`, other two
    /// named `db2`/`db3`) for the duration of `block`, then close all three.
    /// Mirrors the source's `Database.connect3`.
    pub fn connect3<R>(
        cfg: &DbConfig,
        db2: &str,
        db3: &str,
        block: impl FnOnce(&mut Database, &mut Database, &mut Database) -> Result<R, DbException>,
    ) -> Result<R, DbException> {
        let mut c1 = Self::connect(cfg)?;
        let mut cfg2 = cfg.clone();
        cfg2.db_name = db2.to_string();
        let mut c2 = Self::connect(&cfg2)?;
        let mut cfg3 = cfg.clone();
        cfg3.db_name = db3.to_string();
        let mut c3 = Self::connect(&cfg3)?;
        let r = block(&mut c1, &mut c2, &mut c3)?;
        c1.close();
        c2.close();
        c3.close();
        Ok(r)
    }

    /// Open (or re-open) the connection. Mirrors the source `connect()`.
    ///
    /// Connects over the unix `config.socket_path` (`Stream::connect_socket`),
    /// which is what the source's `jdbc:mysql://localhost` URL did.
    pub fn reconnect(&mut self) -> Result<&mut Self, DbException> {
        if self.no_conn {
            return Ok(self);
        }
        if self.conn.is_some() {
            self.close();
        }
        let opts: Opts = OptsBuilder::new()
            .socket(Some(self.config.socket_path.clone()))
            .user(Some(self.config.user.clone()))
            .pass(Some(self.config.password.clone()))
            .db_name(Some(self.config.db_name.clone()))
            .prefer_socket(true)
            .into();
        let conn = Conn::new(opts).map_err(|e| {
            DbException::new(format!("connect to '{}' failed: {e}", self.config.db_name))
        })?;
        self.conn = Some(conn);
        Ok(self)
    }

    /// The database name. Mirrors `name`.
    pub fn name(&self) -> &str {
        &self.config.db_name
    }

    /// The connection parameters. Mirrors the source's `name`/`user`/... fields.
    pub fn config(&self) -> &DbConfig {
        &self.config
    }

    pub fn user(&self) -> &str {
        &self.config.user
    }

    pub fn is_production(&self) -> bool {
        self.config.production
    }

    pub fn query_count(&self) -> i64 {
        self.query_count
    }

    /// Whether a live connection is open. Mirrors `isConnected`.
    pub fn is_connected(&self) -> bool {
        !self.no_conn && self.conn.is_some()
    }

    /// Close the connection. Mirrors `close()`.
    pub fn close(&mut self) {
        if self.no_conn {
            return;
        }
        self.conn.take();
    }

    fn conn_ref(&mut self) -> Result<&mut Conn, DbException> {
        if self.conn.is_none() {
            return Err(DbException::new("Database not connected"));
        }
        Ok(self.conn.as_mut().unwrap())
    }

    /// Execute a SQL command (DDL/DML). Mirrors `execute(sql)`.
    pub fn execute(&mut self, sql: &str) -> Result<(), DbException> {
        self.query_count += 1;
        if print_queries() {
            Logger::log(&format!("Execute({}): {sql}", self.config.db_name));
        }
        if self.no_conn {
            return Ok(());
        }
        let conn = self.conn_ref()?;
        conn.query_drop(sql)
            .map_err(|e| DbException::new(format!("Sql error: {e}\nThe sql was:\n{sql}")))
    }

    /// Run a query, returning positional [`IndexedRow`]s. Mirrors `query`.
    /// `fetch_size` is accepted for source-compat but is a no-op here.
    pub fn query(&mut self, sql: &str, _fetch_size: i32) -> Result<Vec<IndexedRow>, DbException> {
        self.query_count += 1;
        if print_queries() {
            Logger::log(&format!("Query({}): {sql}", self.config.db_name));
        }
        if self.no_conn {
            return Ok(Vec::new());
        }
        let conn = self.conn_ref()?;
        let rows: Vec<Row> = conn
            .query(sql)
            .map_err(|e| DbException::new(format!("Sql error: {e} Sql: {sql}")))?;
        Ok(rows
            .into_iter()
            .map(|r| IndexedRow::new(row_to_cells(&r)))
            .collect())
    }

    /// Run a query, returning label-keyed [`NamedRow`]s. Mirrors `namedQuery`.
    pub fn named_query(
        &mut self,
        sql: &str,
        _fetch_size: i32,
    ) -> Result<Vec<NamedRow>, DbException> {
        self.query_count += 1;
        if print_queries() {
            Logger::log(&format!("NamedQuery({}): {sql}", self.config.db_name));
        }
        if self.no_conn {
            return Ok(Vec::new());
        }
        let conn = self.conn_ref()?;
        let rows: Vec<Row> = conn
            .query(sql)
            .map_err(|e| DbException::new(format!("Sql error: {e} \nSql: {sql}")))?;
        if rows.is_empty() {
            return Ok(Vec::new());
        }
        // Every row carries its column metadata; read the labels once.
        let labels: Vec<String> = rows[0]
            .columns_ref()
            .iter()
            .map(|c| c.name_str().into_owned())
            .collect();
        Ok(rows
            .into_iter()
            .map(|r| {
                let cells = row_to_cells(&r);
                NamedRow::new(&labels.iter().cloned().zip(cells).collect::<Vec<_>>())
            })
            .collect())
    }

    /// The first value of the first row of a query. Mirrors `single`.
    pub fn single(&mut self, sql: &str) -> Result<Option<String>, DbException> {
        Ok(self
            .query(sql, 0)?
            .into_iter()
            .next()
            .and_then(|r| r.opt_string(1).map(String::from)))
    }

    /// A single integer. Mirrors `singleInt`.
    pub fn single_int(&mut self, sql: &str) -> Result<Option<i32>, DbException> {
        Ok(self.single(sql)?.and_then(|s| s.parse::<i32>().ok()))
    }

    /// A list of integers from a one-column select. Mirrors `intList`.
    pub fn int_list(&mut self, sql: &str) -> Result<Vec<i32>, DbException> {
        Ok(self
            .query(sql, 10000)?
            .iter()
            .map(|r| r.get_int(1, 0))
            .collect())
    }

    /// A list of strings from a one-column select. Mirrors `stringList`.
    pub fn string_list(&mut self, sql: &str) -> Result<Vec<String>, DbException> {
        Ok(self
            .query(sql, 10000)?
            .iter()
            .map(|r| r.get_string(1, ""))
            .collect())
    }

    /// `FOUND_ROWS()` after a `SQL_CALC_FOUND_ROWS` select. Mirrors
    /// `foundRows`.
    pub fn found_rows(&mut self) -> Result<i64, DbException> {
        Ok(self
            .single("select FOUND_ROWS()")?
            .map(|s| s.parse::<i64>().unwrap_or(0))
            .unwrap_or(0))
    }

    /// Bind a source-level prepared statement: `prepare stmt from` + one
    /// `set @vN = '…'` per argument. Mirrors the common preamble of the
    /// source's `preparedQuery` / `preparedNamedQuery` / `preparedExecute`.
    fn prepare_and_bind(&mut self, sql: &str, args: &[String]) -> Result<Vec<String>, DbException> {
        self.execute(&format!("prepare stmt from '{}'", qs(sql)))?;
        let mut vlist = Vec::new();
        for (i, param) in args.iter().enumerate() {
            let vname = format!("@v{i}");
            self.execute(&format!("set {vname}='{}';", qs(param)))?;
            vlist.push(vname);
        }
        Ok(vlist)
    }

    /// Execute a source-level prepared query. Mirrors `preparedQuery`.
    pub fn prepared_query(
        &mut self,
        sql: &str,
        args: &[String],
    ) -> Result<Vec<IndexedRow>, DbException> {
        let vlist = self.prepare_and_bind(sql, args)?;
        let res = self.query(&format!("execute stmt using {}", vlist.join(", ")), 0);
        let _ = self.execute("deallocate prepare stmt");
        res
    }

    /// Execute a source-level prepared query returning named rows. Mirrors
    /// `preparedNamedQuery`.
    pub fn prepared_named_query(
        &mut self,
        sql: &str,
        args: &[String],
    ) -> Result<Vec<NamedRow>, DbException> {
        let vlist = self.prepare_and_bind(sql, args)?;
        let res = self.named_query(&format!("execute stmt using {}", vlist.join(", ")), 0);
        let _ = self.execute("deallocate prepare stmt");
        res
    }

    /// `prepare` + named args, then execute. Mirrors `preparedExecute`.
    pub fn prepared_execute(&mut self, sql: &str, args: &[String]) -> Result<(), DbException> {
        let vlist = self.prepare_and_bind(sql, args)?;
        let res = self.execute(&format!("execute stmt using {}", vlist.join(", ")));
        let _ = self.execute("deallocate prepare stmt");
        res
    }

    // ------------------------------------------------------------------
    // Table registry
    // ------------------------------------------------------------------

    /// Register a table for DDL management. Mirrors `addTable`.
    pub fn add_table(&mut self, tbl: &dyn AnyTable) {
        self.tables
            .insert(tbl.proto_name().to_string(), AnyTable::clone_box(tbl));
    }

    /// Recover the concrete table by name. Mirrors `getTable`.
    pub fn get_table<T: AnyTable + 'static>(&self, name: &str) -> Option<&T> {
        self.tables
            .get(name)
            .and_then(|b| b.as_any().downcast_ref())
    }

    /// Drop and recreate every registered table. Mirrors `createAllTables`.
    pub fn create_all_tables(
        &mut self,
        in_memory: bool,
        temporary: bool,
    ) -> Result<(), DbException> {
        if self.config.production {
            return Err(DbException::new(format!(
                "Create all tables called on prod. database {self}"
            )));
        }
        // Collect first: `execute` mutably borrows `self`, so we can't hold
        // the registry's immutable iterator across it.
        let ddls: Vec<(String, String)> = self
            .tables
            .values()
            .map(|t| {
                (
                    t.proto_name().to_string(),
                    t.ddl_create(in_memory, temporary),
                )
            })
            .collect();
        for (name, ddl) in ddls {
            self.execute(&format!("drop table if exists {name}"))?;
            self.execute(&ddl)?;
        }
        Ok(())
    }

    /// Drop all tables/views (skipping temp views). Mirrors `dropAllTables`.
    pub fn drop_all_tables(&mut self) -> Result<(), DbException> {
        if self.config.production {
            return Err(DbException::new(format!(
                "Drop all tables called on production database {self}"
            )));
        }
        let rows = self.query("show full tables", 0)?;
        let mut opt_error: Option<DbException> = None;
        for row in &rows {
            let name = row.get_string(1, "");
            let kind = row.get_string(2, "");
            if name.starts_with(crate::database::table::TableView::TMP_NAME_PREFIX) {
                continue;
            }
            let sql = match kind.as_str() {
                "VIEW" => format!("drop view if exists `{name}`"),
                "BASE TABLE" => format!("drop table if exists `{name}`"),
                _ => continue,
            };
            if let Err(e) = self.execute(&sql) {
                opt_error = Some(e);
            }
        }
        match opt_error {
            Some(e) => Err(e),
            None => Ok(()),
        }
    }

    // ------------------------------------------------------------------
    // Caching
    // ------------------------------------------------------------------

    /// Enable id/string caching for a table. Mirrors `cacheOn`.
    pub fn cache_on(&mut self, name: &str, int_index: bool) {
        if int_index && !self.int_cache.contains_key(name) {
            self.int_cache.insert(name.to_string(), IndexMap::new());
        } else if !self.string_cache.contains_key(name) {
            self.string_cache.insert(name.to_string(), IndexMap::new());
        }
    }

    /// Disable caching for a table. Mirrors `cacheOff`.
    pub fn cache_off(&mut self, name: &str) {
        self.int_cache.shift_remove(name);
        self.string_cache.shift_remove(name);
    }

    /// Whether an id cache is enabled for this table.
    pub fn int_cache_enabled(&self, name: &str) -> bool {
        self.int_cache.contains_key(name)
    }

    /// Read a cached record by id (`None` outer = not enabled; inner `None` =
    /// looked up, absent). Returns a borrow; the caller downcasts and clones.
    pub fn peek_int_cache(&self, name: &str, id: i32) -> Option<Option<&dyn Any>> {
        self.int_cache
            .get(name)
            .and_then(|m| m.get(&id))
            .map(|o| o.as_deref())
    }

    /// Store a cached record by id.
    pub fn store_int_cache(&mut self, name: &str, id: i32, val: Option<Box<dyn Any>>) {
        self.int_cache
            .entry(name.to_string())
            .or_default()
            .insert(id, val);
    }

    /// A lightweight connectivity probe.
    pub fn ping(&mut self) -> Result<(), DbException> {
        self.query("select 1", 0)?;
        Ok(())
    }

    // ------------------------------------------------------------------
    // Transactions / locks
    // ------------------------------------------------------------------

    /// `start transaction with consistent snapshot`. Mirrors `startTransaction`.
    pub fn start_transaction(&mut self) -> Result<(), DbException> {
        self.execute("start transaction with consistent snapshot")
    }

    /// `commit`.
    pub fn commit(&mut self) -> Result<(), DbException> {
        self.execute("commit")
    }

    /// `rollback`.
    pub fn rollback(&mut self) -> Result<(), DbException> {
        self.execute("rollback")
    }

    /// `do get_lock(...)`. Mirrors `acquireLock`.
    pub fn acquire_lock(&mut self, lock_name: &str) -> Result<(), DbException> {
        self.execute(&format!("do get_lock('{lock_name}', 9999)"))
    }

    /// `do release_lock(...)`. Mirrors `releaseLock`.
    pub fn release_lock(&mut self, lock_name: &str) -> Result<(), DbException> {
        self.execute(&format!("do release_lock('{lock_name}')"))
    }

    /// Run `block` inside a SQL transaction; commit on success, rollback +
    /// rethrow on error. Mirrors `transaction`.
    pub fn transaction<R>(
        &mut self,
        block: impl FnOnce(&mut Database) -> Result<R, DbException>,
    ) -> Result<R, DbException> {
        self.start_transaction()?;
        let res = block(self);
        match &res {
            Ok(_) => {
                self.commit()?;
                res
            }
            Err(e) => {
                let _ = self.rollback();
                Err(e.clone())
            }
        }
    }

    /// Run `block` under an advisory lock. Mirrors `lock`.
    pub fn lock<R>(
        &mut self,
        lock_name: &str,
        block: impl FnOnce(&mut Database) -> Result<R, DbException>,
    ) -> Result<R, DbException> {
        self.acquire_lock(lock_name)?;
        let res = block(self);
        self.release_lock(lock_name)?;
        res
    }

    /// Run `block` under a lock and a transaction. Mirrors `lockedTransaction`.
    pub fn locked_transaction<R>(
        &mut self,
        lock_name: &str,
        block: impl FnOnce(&mut Database) -> Result<R, DbException>,
    ) -> Result<R, DbException> {
        self.acquire_lock(lock_name)?;
        self.start_transaction()?;
        let res = block(self);
        let result = match &res {
            Ok(_) => {
                self.commit()?;
                res
            }
            Err(e) => {
                let _ = self.rollback();
                Err(e.clone())
            }
        };
        self.release_lock(lock_name)?;
        result
    }

    /// Whether a table exists in this database. Mirrors `hasTable`.
    pub fn has_table(&mut self, tbl_name: &str) -> Result<bool, DbException> {
        let sql = format!(
            "select count(*)\n from information_schema.tables\n where table_schema like '{}'\n   and table_name like '{}'",
            qs(&self.config.db_name),
            qs(tbl_name)
        );
        Ok(self
            .single(&sql)?
            .and_then(|s| s.parse::<i32>().ok())
            .unwrap_or(0)
            != 0)
    }

    /// A fresh `uuid()` string. Mirrors `uuid`.
    pub fn uuid(&mut self) -> Result<String, DbException> {
        self.query("select uuid()", 0)?
            .into_iter()
            .next()
            .map(|r| r.get_string(1, ""))
            .ok_or_else(|| DbException::new("no uuid row"))
    }
}

impl std::fmt::Debug for Database {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let prod = if self.config.production {
            "(production)"
        } else {
            "(test)"
        };
        let connected = if self.conn.is_some() {
            "connected"
        } else {
            "not connected"
        };
        f.debug_struct("Database")
            .field("name", &self.config.db_name)
            .field("prod", &prod)
            .field("user", &self.config.user)
            .field("connected", &connected)
            .finish()
    }
}

impl std::fmt::Display for Database {
    /// Mirrors the source `toString`.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let prod = if self.config.production {
            "(production)"
        } else {
            "(test)"
        };
        let connected = if self.conn.is_some() {
            "connected"
        } else {
            "not connected"
        };
        write!(
            f,
            "Database {} {} User: {} {connected}",
            self.config.db_name, prod, self.config.user
        )
    }
}

/// Convert a `mysql::Row` into a cell buffer of `Option<String>` (a `None`
/// cell is a SQL `NULL`).
fn row_to_cells(row: &Row) -> Vec<Option<String>> {
    let n = row.len();
    // A SQL `NULL` cell must be `None` (the source's `IndexedRow` buffers
    // `Option(rs.getString(i + 1))` — JDBC `getString` returns `null` for a
    // `NULL` column, i.e. `Option(null)` = `None`). This is what makes
    // `Database.single` / `IndexedRow.opt_string` yield `None` for a `NULL`
    // scalar, e.g. a `max(date)` probe over an empty set.
    (0..n)
        .map(|i| {
            row.as_ref(i)
                .filter(|v| !matches!(v, mysql::Value::NULL))
                .map(value_to_str)
        })
        .collect()
}

/// Textualise a single `Value` the way a JDBC `getString` would for the common
/// column types.
fn value_to_str(v: &mysql::Value) -> String {
    match v {
        mysql::Value::NULL => String::new(),
        mysql::Value::Bytes(b) => String::from_utf8_lossy(b).into_owned(),
        mysql::Value::Int(i) => i.to_string(),
        mysql::Value::UInt(u) => u.to_string(),
        mysql::Value::Float(f) => f.to_string(),
        mysql::Value::Double(d) => d.to_string(),
        // `Date` covers both pure dates and datetimes: a MySQL `DATE` column
        // arrives with all-zero time components, while a `DATETIME` carries the
        // real time. Emit `YYYY-MM-DD` for pure dates (the form
        // `date_utils::try_parse` round-trips) and a full timestamp otherwise.
        mysql::Value::Date(y, mo, d, h, mi, s, us) => {
            let date = format!("{y:04}-{mo:02}-{d:02}");
            if *h == 0 && *mi == 0 && *s == 0 && *us == 0 {
                date
            } else {
                match us {
                    0 => format!("{date} {h:02}:{mi:02}:{s:02}"),
                    _ => format!("{date} {h:02}:{mi:02}:{s:02}.{us:06}"),
                }
            }
        }
        mysql::Value::Time(neg, days, h, m, s, _us) => {
            let sign = if *neg { "-" } else { "" };
            let hours: u32 = *days * 24 + (*h as u32); // JDBC renders extra days as part of the hour field
            format!("{sign}{hours:02}:{m:02}:{s:02}")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn db_config_defaults_point_at_test_db() {
        let cfg = DbConfig::default();
        assert_eq!(cfg.db_name, "test");
        assert_eq!(cfg.user, "fg");
        assert!(!cfg.production);
        // Ticket 147: the connect path is the unix socket, defaulting to the
        // local MySQL socket.
        assert_eq!(cfg.socket_path, "/run/mysqld/mysqld.sock");
    }

    #[test]
    fn db_config_test_pins_the_source_credentials_and_defaults() {
        // The source's `Database` baked `jdbc:mysql://localhost` (a socket) +
        // `Params{user="fg", password=""}`; `DbConfig::test` is the single
        // in-process-test constructor for that shape (ticket 147; ticket 148
        // swept the ~120 test files onto it).
        let cfg = DbConfig::test("some_schema");
        assert_eq!(cfg.db_name, "some_schema");
        assert_eq!(cfg.user, "fg");
        assert_eq!(cfg.password, "");
        assert!(!cfg.production);
        assert_eq!(cfg.socket_path, "/run/mysqld/mysqld.sock");
    }

    #[test]
    fn empty_db_is_not_connected_and_queries_empty() {
        let mut db = Database::empty();
        assert!(!db.is_connected());
        assert_eq!(db.name(), "No Connection");
        db.execute("select 1").unwrap(); // no-op
        assert_eq!(db.query("select 1", 0).unwrap().len(), 0);
        assert_eq!(db.named_query("select 1", 0).unwrap().len(), 0);
        assert_eq!(db.single("select 1").unwrap(), None);
        db.close(); // no-op
    }

    #[test]
    fn value_to_str_maps_scalars_and_nulls() {
        assert_eq!(value_to_str(&mysql::Value::Bytes(b"abc".to_vec())), "abc");
        assert_eq!(value_to_str(&mysql::Value::Int(42)), "42");
        assert_eq!(value_to_str(&mysql::Value::UInt(42)), "42");
        assert_eq!(value_to_str(&mysql::Value::NULL), "");
    }

    #[test]
    fn row_to_cells_maps_null_cells_to_none() {
        // `NULL` cells must buffer as `None`, not `Some("")`: this is the
        // JDBC-faithful `Option(rs.getString(i))` semantics that makes
        // `Database::single` / `NamedRow::opt_string` yield `None` for a
        // NULL scalar.
        let columns: [mysql::Column; 4] = [
            mysql::Column::new(mysql::consts::ColumnType::MYSQL_TYPE_LONG),
            mysql::Column::new(mysql::consts::ColumnType::MYSQL_TYPE_NULL),
            mysql::Column::new(mysql::consts::ColumnType::MYSQL_TYPE_VAR_STRING),
            mysql::Column::new(mysql::consts::ColumnType::MYSQL_TYPE_DATE),
        ];
        let row = mysql_common::row::new_row(
            vec![
                mysql::Value::Int(42),
                mysql::Value::NULL,
                mysql::Value::Bytes(b"abc".to_vec()),
                mysql::Value::Date(2018, 4, 10, 0, 0, 0, 0),
            ],
            columns.into(),
        );
        assert_eq!(
            row_to_cells(&row),
            vec![
                Some("42".into()),
                None,
                Some("abc".into()),
                Some("2018-04-10".into())
            ]
        );
    }

    #[test]
    fn value_to_str_splits_date_from_datetime() {
        // A MySQL `DATE` column arrives with all-zero time components and must
        // textualise as `YYYY-MM-DD` so `date_utils::try_parse` round-trips it
        // (the review-flagged bug: it used to emit a full timestamp that a date
        // field then mis-parsed as the 1970 sentinel).
        assert_eq!(
            value_to_str(&mysql::Value::Date(2018, 4, 10, 0, 0, 0, 0)),
            "2018-04-10"
        );
        // A `DATETIME` value with a real time keeps the timestamp form.
        assert_eq!(
            value_to_str(&mysql::Value::Date(2018, 4, 10, 12, 34, 56, 0)),
            "2018-04-10 12:34:56"
        );
        assert_eq!(
            value_to_str(&mysql::Value::Date(2018, 4, 10, 12, 34, 56, 500)),
            "2018-04-10 12:34:56.000500"
        );
        // A plain `TIME` value.
        assert_eq!(
            value_to_str(&mysql::Value::Time(false, 0, 9, 30, 0, 0)),
            "09:30:00"
        );
    }

    #[test]
    fn add_and_get_table_round_trip() {
        let mut db = Database::empty();
        let tbl =
            crate::database::table::RegularTable::<crate::database::db_model::DbModelEmpty>::new(
                "sh",
                vec![],
                || crate::database::db_model::DbModelEmpty,
            );
        db.add_table(&tbl);
        let back: Option<
            &crate::database::table::RegularTable<crate::database::db_model::DbModelEmpty>,
        > = db.get_table("sh");
        assert!(back.is_some());
    }
}
