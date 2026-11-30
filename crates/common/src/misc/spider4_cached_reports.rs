//! `Spider4CachedReports`, ported from spider6 `misc.Spider4CachedReports`.
//!
//! The source is an `object` with a single `create(forRT: Boolean = false)`
//! method that issues the `cached_reports` table DDL verbatim. The table is
//! in every registry's `ignoredTables` and is dropped first by
//! `db.drop_all_tables()`, so the plain `create table` (no `if not exists`)
//! is source-faithful. `forRT = true` adds the `modul` / `host` /
//! `restaurant_id` columns.
//!
//! Provenance: spider6 `common/src/main/scala/misc/Spider4CachedReports.scala`.

use crate::database::connection::Database;
use crate::misc::exception::DbException;

/// Mirrors the source `object Spider4CachedReports`.
pub struct Spider4CachedReports;

impl Spider4CachedReports {
    /// Mirrors the source `def create(forRT: Boolean = false)(using db:
    /// Database): Unit`: executes the [`cached_reports_sql`] DDL.
    pub fn create(db: &mut Database, for_rt: bool) -> Result<(), DbException> {
        db.execute(cached_reports_sql(for_rt))
    }
}

/// Mirrors the source's `val sql = if forRT then … else …`: the source DDL,
/// `stripMargin`'d verbatim (leading newline included; the `forRT` branch's
/// extra `modul` / `host` / `restaurant_id` columns are the only difference
/// between the two arms).
pub fn cached_reports_sql(for_rt: bool) -> &'static str {
    if for_rt {
        r#"
create table cached_reports(
  id int not null primary key auto_increment,
  klass varchar(50) not null default '',
  title varchar(255) not null default '',
  rpt mediumblob not null,
  status varchar(20) not null default '',
  creation_time datetime not null default '2000-01-01',
  modul char(10) not null default '',
  host char(10) not null default '',
  restaurant_id int not null default 0
)"#
    } else {
        r#"
create table cached_reports(
  id int not null primary key auto_increment,
  klass varchar(50) not null default '',
  title varchar(255) not null default '',
  rpt mediumblob not null,
  status varchar(20) not null default '',
  creation_time datetime not null default '2000-01-01'
)"#
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Pin the default-arm DDL against an escaped-literal rendering
    /// (independent of the raw-string source, so a drift in either is caught).
    #[test]
    fn default_ddl_matches_source_verbatim() {
        assert_eq!(
            cached_reports_sql(false),
            "\ncreate table cached_reports(\n  id int not null primary key auto_increment,\n  klass varchar(50) not null default '',\n  title varchar(255) not null default '',\n  rpt mediumblob not null,\n  status varchar(20) not null default '',\n  creation_time datetime not null default '2000-01-01'\n)"
        );
    }

    #[test]
    fn rt_ddl_adds_modul_host_and_restaurant_id() {
        assert_eq!(
            cached_reports_sql(true),
            "\ncreate table cached_reports(\n  id int not null primary key auto_increment,\n  klass varchar(50) not null default '',\n  title varchar(255) not null default '',\n  rpt mediumblob not null,\n  status varchar(20) not null default '',\n  creation_time datetime not null default '2000-01-01',\n  modul char(10) not null default '',\n  host char(10) not null default '',\n  restaurant_id int not null default 0\n)"
        );
        // The default arm must NOT carry the forRT columns.
        assert!(!cached_reports_sql(false).contains("modul"));
    }
}
