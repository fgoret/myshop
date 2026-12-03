//! Table schema description and query building, ported from spider6
//! `database.TableDescription`, `database.RegularTable`, `database.Table`,
//! `database.TableAlias`, and `database.TableView`.
//!
//! The source is a three-level class hierarchy (`TableDescription` →
//! `RegularTable` → `Table`). Rust collapses it into one generic struct,
//! [`RegularTable`], carrying the field descriptions and a stateless record
//! factory, with every "interesting" method (DDL + SQL fragments + row
//! population) implemented on it. The object-safe [`AnyTable`] trait is what a
//! [`Database`](super::connection::Database) stores in its table registry; the
//! concrete type is recovered via `Database::get_table::<P>`.
//!
//! **Testability seam:** the pure SQL-building methods are exposed as
//! `*_sql(...)` variants that take no `Database`, so the query generation can
//! be unit-tested without a live connection. The database-bound methods call
//! these and then run the statement.

use std::any::Any;
use std::collections::HashSet;
use std::rc::Rc;

use rust_decimal::Decimal;

use crate::database::connection::Database;
use crate::database::db_model::DBModel;
use crate::database::field::DBField;
use crate::database::find_result::FindResult;
use crate::database::row::NamedRow;
use crate::framework::model::Value;
use crate::framework::prototype::Prototype;
use crate::misc::exception::DbException;

/// The database-registry view of a table: enough to drop/recreate it and to
/// recover the concrete type. Mirrors the `Table[DBModel]` objects the source
/// keeps in `Database.tables`.
///
/// Subtrait of [`Prototype`] so a single `dyn AnyTable` object can both be
/// registered on a live `Database` (`add_table`) and be introspected by
/// `ModelChecker` (`proto_name`, `class_name`, `db_fields`,
/// `ignored_field_names`).
pub trait AnyTable: crate::framework::prototype::Prototype {
    fn ddl_create(&self, in_memory: bool, temporary: bool) -> String;
    fn clone_box(&self) -> Box<dyn AnyTable>;
    fn as_any(&self) -> &dyn Any;
}

/// A schema-described table with its records. Mirrors the combined
/// `TableDescription[P]` + `RegularTable[P]` + `Table[P]` source classes.
pub struct RegularTable<P: DBModel + 'static> {
    proto_name: String,
    db_fields: Vec<Rc<dyn DBField>>,
    virtual_fields: Vec<Rc<dyn DBField>>,
    factory: fn() -> P,
}

/// Options for `find_all`. Mirrors the source `findAll` parameter list.
#[derive(Debug, Clone, Default)]
pub struct FindAllOpts {
    pub conditions: Option<String>,
    pub order: Option<String>,
    pub descending: bool,
    pub offset: Option<i32>,
    pub count: Option<i32>,
    pub compute_found_rows: bool,
}

impl<P: DBModel + 'static> RegularTable<P> {
    /// Build a table: its name, its concrete fields, and a stateless factory
    /// that returns a fresh record. Mirrors the `build` requirement of the
    /// source's `RegularTable`.
    pub fn new(
        proto_name: impl Into<String>,
        db_fields: Vec<Rc<dyn DBField>>,
        factory: fn() -> P,
    ) -> Self {
        Self {
            proto_name: proto_name.into(),
            db_fields,
            virtual_fields: Vec::new(),
            factory,
        }
    }

    /// Set the virtual (computed) fields. Builder-style. Mirrors
    /// `val virtualFields: Seq[DBField]`.
    pub fn virtual_fields(mut self, fields: Vec<Rc<dyn DBField>>) -> Self {
        self.virtual_fields = fields;
        self
    }

    pub fn proto_name(&self) -> &str {
        &self.proto_name
    }

    pub fn fields(&self) -> &[Rc<dyn DBField>] {
        &self.db_fields
    }

    fn primary(&self) -> Result<&dyn DBField, DbException> {
        self.db_fields
            .iter()
            .find(|f| f.index_mode() == crate::database::field::IndexMode::Primary)
            .map(|b| b.as_ref())
            .ok_or_else(|| {
                DbException::new(format!(
                    "Table {} doesn't have a primary index",
                    self.proto_name
                ))
            })
    }

    fn numeric_index(&self) -> bool {
        matches!(self.primary(), Ok(f) if f.is_int())
    }

    /// Build a fresh record. Mirrors `protected def build: M`.
    fn build(&self) -> P {
        (self.factory)()
    }

    /// Move every field from a query row into a record. Mirrors
    /// `TableDescription.populate`.
    pub fn populate(&self, rs: &NamedRow, rec: &mut P) -> Result<(), DbException> {
        for f in &self.db_fields {
            f.populate(rs, rec)?;
        }
        Ok(())
    }

    /// Presence-checked field lookup: `Some(rec.get_field(name))` when this
    /// table carries a field named `name` (case-insensitive, the
    /// `Prototype::search_field` semantics), `None` when it does not — the
    /// table's field list decides presence, so a record type need not
    /// restate its own column names.
    pub fn opt_value(&self, rec: &P, name: &str) -> Option<Value> {
        if self.search_field(name).is_some() {
            Some(rec.get_field(name))
        } else {
            None
        }
    }

    // ------------------------------------------------------------------
    // Pure SQL builders (unit-testable, no DB needed)
    // ------------------------------------------------------------------

    /// The `CREATE TABLE` statement generated from the field definitions.
    /// Mirrors `RegularTable.ddlCreate`.
    pub fn ddl_create(&self, in_memory: bool, temporary: bool) -> String {
        let mut ddl = String::from("create ");
        if temporary {
            ddl.push_str("temporary ");
        }
        ddl.push_str("table ");
        ddl.push_str(&self.proto_name);
        ddl.push_str(" (\n    ");
        let mut first = true;
        for f in &self.db_fields {
            if first {
                first = false;
            } else {
                ddl.push_str(",\n    ");
            }
            ddl.push_str(&f.ddl(in_memory));
        }
        for f in &self.db_fields {
            let mode = f.index_mode();
            if mode == crate::database::field::IndexMode::Multiple {
                ddl.push_str(&format!(",\n     index {}({})", f.name(), f.name()));
            } else if mode == crate::database::field::IndexMode::Uniq {
                ddl.push_str(&format!(",\n     unique {}({})", f.name(), f.name()));
            }
        }
        ddl.push_str("\n) default character set utf8 engine=");
        ddl.push_str(if in_memory { "memory" } else { "InnoDB" });
        ddl
    }

    /// The `select` for `find_all`. Mirrors the query-building block of the
    /// source `findAll`.
    pub fn find_all_sql(&self, opts: &FindAllOpts) -> String {
        let calc = if opts.compute_found_rows {
            "SQL_CALC_FOUND_ROWS "
        } else {
            ""
        };
        let mut q = format!("select {calc}* from {}", self.proto_name);
        if let Some(c) = &opts.conditions {
            q.push_str(&format!(" where {c}"));
        }
        if let Some(o) = &opts.order {
            q.push_str(&format!(" order by {o}"));
            if opts.descending {
                q.push_str(" desc");
            }
        }
        if let Some(count) = opts.count {
            let limit = match opts.offset {
                Some(off) => format!("{off}, {count}"),
                None => format!("{count}"),
            };
            q.push_str(&format!(" limit {limit}"));
        }
        q
    }

    /// The `insert`/`update` statement for a record. Mirrors
    /// `RegularTable.saveRecord`'s SQL building.
    pub fn save_record_sql(&self, rec: &P, new_record: bool) -> Result<String, DbException> {
        let mut sql = String::new();
        sql.push_str(if new_record { "insert " } else { "update " });
        sql.push_str(&self.proto_name);
        sql.push_str(" set ");
        let mut primary_value: Option<String> = None;
        let mut add_comma = false;
        for f in &self.db_fields {
            let mut write_field = true;
            if f.index_mode() == crate::database::field::IndexMode::Primary {
                // Only string and int primary keys yield a usable WHERE value;
                // other primary types are left without one ("better do nothing").
                if f.is_string() || f.is_int() {
                    primary_value = Some(f.extract(rec)?);
                }
                write_field = new_record;
            }
            if write_field {
                if add_comma {
                    sql.push_str(", ");
                } else {
                    add_comma = true;
                }
                sql.push_str(&f.extract(rec)?);
            }
        }
        if let Some(pv) = &primary_value {
            if !new_record {
                sql.push_str(&format!(" where {pv}"));
            }
        }
        Ok(sql)
    }

    /// The `select` for a single record by primary key. Mirrors `find`'s query.
    pub fn find_sql(&self, id: i32) -> Result<String, DbException> {
        let primary = self.primary()?;
        Ok(format!(
            "select * from {} where {} = {}",
            self.proto_name,
            primary.name(),
            id
        ))
    }

    /// The `update` for a single attribute. Mirrors `Table.updateAttribute`.
    pub fn update_attribute_sql(&self, rec: &P, field_name: &str) -> Result<String, DbException> {
        let primary_fragment = self.primary()?.extract(rec)?;
        let field = self
            .db_fields
            .iter()
            .find(|f| f.name() == field_name)
            .ok_or_else(|| {
                DbException::new(format!(
                    "Unknown field name {field_name} for table {}",
                    self.proto_name
                ))
            })?;
        let setter = field.extract(rec)?;
        Ok(format!(
            "update {} set {} where {}",
            self.proto_name, setter, primary_fragment
        ))
    }

    /// The `select count(*)` for duplicate detection. Mirrors
    /// `RegularTable.countDuplicates`'s SQL.
    fn count_duplicates_sql(
        &self,
        rec: &P,
        fld_names: &[&str],
        extra_cond: Option<&str>,
    ) -> Result<String, DbException> {
        let idx = self.primary()?.name().to_string();
        let mut comparators = Vec::new();
        for &name in fld_names {
            let f = self
                .db_fields
                .iter()
                .find(|f| f.name() == name)
                .ok_or_else(|| DbException::new(format!("Unknown field {name}")))?;
            comparators.push(f.extract(rec)?);
        }
        let comparators = comparators.join(" and ");
        let with_extras = match extra_cond {
            Some(e) => format!("{comparators} and {e}"),
            None => comparators,
        };
        let id_val = rec.get_field(&idx).to_string();
        Ok(format!(
            " select count(*) from {}\n  where {idx} != {id_val}\n    and {with_extras}",
            self.proto_name
        ))
    }

    // ------------------------------------------------------------------
    // Database-bound operations
    // ------------------------------------------------------------------

    /// Create the table (dropping any existing one when not in-memory).
    /// Mirrors `TableDescription.createSqlTable`.
    pub fn create_sql_table(
        &self,
        db: &mut Database,
        in_memory: bool,
        temporary: bool,
    ) -> Result<(), DbException> {
        if !in_memory {
            db.execute(&format!("drop table if exists {}", self.proto_name))?;
        }
        let ddl = self.ddl_create(in_memory, temporary);
        if !ddl.trim().is_empty() {
            db.execute(&ddl)?;
        }
        Ok(())
    }

    /// Find all matching records. Mirrors `TableDescription.findAll`.
    pub fn find_all(
        &self,
        db: &mut Database,
        opts: &FindAllOpts,
        deps: &HashSet<&'static str>,
    ) -> Result<FindResult<P>, DbException> {
        let sql = self.find_all_sql(opts);
        let rows = db.named_query(&sql, 0)?;
        let mut models: Vec<P> = rows
            .iter()
            .map(|r| {
                let mut rec = self.build();
                self.populate(r, &mut rec).map(|_| rec)
            })
            .collect::<Result<Vec<_>, DbException>>()?;
        let found_rows = if opts.compute_found_rows {
            db.found_rows()?
        } else {
            0
        };
        if !deps.is_empty() {
            for m in &mut models {
                m.fetch_dependents(deps);
            }
        }
        Ok(FindResult::new(models, found_rows))
    }

    /// Find all by an integer field value. Mirrors `findBy`.
    pub fn find_by(
        &self,
        db: &mut Database,
        fld_name: &str,
        value: i32,
        conditions: Option<&str>,
        order: Option<&str>,
        deps: &HashSet<&'static str>,
    ) -> Result<Vec<P>, DbException> {
        let conds = match conditions {
            Some(c) => format!("{fld_name} = {value} and ({c})"),
            None => format!("{fld_name} = {value}"),
        };
        let opts = FindAllOpts {
            conditions: Some(conds),
            order: order.map(|s| s.to_string()),
            ..Default::default()
        };
        Ok(self.find_all(db, &opts, deps)?.models)
    }

    /// Find all records whose field is in the given int sequence.
    /// Mirrors the source `findBySeq`: the `sql_int_in` condition
    /// delegated to `findAll` — an empty `values` + `allow_empty =
    /// false` is the literal `false` condition (`WHERE false`, zero
    /// rows, no error).
    pub fn find_by_seq(
        &self,
        db: &mut Database,
        fld_name: &str,
        values: &[i32],
        allow_empty: bool,
        order: Option<&str>,
        deps: &HashSet<&'static str>,
    ) -> Result<Vec<P>, DbException> {
        let conds = crate::framework::stuff::sql_int_in(fld_name, values, allow_empty);
        let opts = FindAllOpts {
            conditions: Some(conds),
            order: order.map(String::from),
            ..Default::default()
        };
        Ok(self.find_all(db, &opts, deps)?.models)
    }

    /// Find all by a string field value. Mirrors `findByStr`.
    pub fn find_by_str(
        &self,
        db: &mut Database,
        fld_name: &str,
        value: &str,
        order: Option<&str>,
        deps: &HashSet<&'static str>,
    ) -> Result<Vec<P>, DbException> {
        let conds = format!("{fld_name} = '{}'", crate::framework::stuff::qs(value));
        let opts = FindAllOpts {
            conditions: Some(conds),
            order: order.map(|s| s.to_string()),
            ..Default::default()
        };
        Ok(self.find_all(db, &opts, deps)?.models)
    }

    /// Find all by a sub-select of ids. Mirrors `findBySql`.
    pub fn find_by_sql(
        &self,
        db: &mut Database,
        fld_name: &str,
        sql_select: &str,
        order: Option<&str>,
        count: Option<i32>,
        deps: &HashSet<&'static str>,
    ) -> Result<Vec<P>, DbException> {
        let sel = format!("{fld_name} in ({sql_select})");
        let opts = FindAllOpts {
            conditions: Some(sel),
            order: order.map(|s| s.to_string()),
            count,
            ..Default::default()
        };
        Ok(self.find_all(db, &opts, deps)?.models)
    }

    /// Find one record by its primary key. Mirrors `find`. `P: Clone` is
    /// required only for the id-based cache.
    pub fn find(
        &self,
        db: &mut Database,
        id: i32,
        deps: &HashSet<&'static str>,
    ) -> Result<Option<P>, DbException>
    where
        P: Clone,
    {
        if !self.numeric_index() {
            return Err(DbException::new(format!(
                "Table {} has String primary index, cannot call find with an Int",
                self.proto_name
            )));
        }
        if id == 0 {
            return Ok(None);
        }
        let has_cache = db.int_cache_enabled(&self.proto_name);
        if has_cache {
            if let Some(cached) = db.peek_int_cache(&self.proto_name, id) {
                return Ok(match cached {
                    Some(b) => Some(
                        b.downcast_ref::<P>()
                            .ok_or_else(|| DbException::new("cache type mismatch"))?
                            .clone(),
                    ),
                    None => None,
                });
            }
        }
        let sql = self.find_sql(id)?;
        let rows = db.named_query(&sql, 0)?;
        let mut rec: Option<P> = None;
        if let Some(row) = rows.first() {
            let mut m = self.build();
            self.populate(row, &mut m)?;
            rec = Some(m);
        }
        if !deps.is_empty() {
            if let Some(r) = rec.as_mut() {
                r.fetch_dependents(deps);
            }
        }
        if has_cache {
            let boxed: Option<Box<dyn Any>> =
                rec.as_ref().map(|r| Box::new(r.clone()) as Box<dyn Any>);
            db.store_int_cache(&self.proto_name, id, boxed);
        }
        Ok(rec)
    }

    /// Refresh an existing record from the database. Mirrors `refresh`.
    pub fn refresh(&self, db: &mut Database, id: i32, rec: &mut P) -> Result<(), DbException> {
        if !self.numeric_index() {
            return Err(DbException::new(format!(
                "Table {} has String primary index, cannot call find with an Int",
                self.proto_name
            )));
        }
        if id > 0 {
            let sql = self.find_sql(id)?;
            let rows = db.named_query(&sql, 0)?;
            match rows.first() {
                Some(row) => self.populate(row, rec)?,
                None => {
                    return Err(DbException::new(format!(
                        "Cannot find record id = {id} in table {}",
                        self.proto_name
                    )));
                }
            }
        }
        Ok(())
    }

    /// Write a record. Mirrors `RegularTable.saveRecord`.
    pub fn save_record(
        &self,
        db: &mut Database,
        rec: &mut P,
        new_record: bool,
    ) -> Result<(), DbException> {
        let sql = self.save_record_sql(rec, new_record)?;
        let numeric = self.numeric_index();
        // A PK-free junction table (e.g. `poop_links`) has no primary index
        // to write `lastInsertId` back to — mirrors the source's
        // `primaryValue.isDefined && numericIndex` guard.
        let primary_name = self.primary().ok().map(|f| f.name().to_string());
        match db.execute(&sql) {
            Ok(()) => {
                if new_record && numeric {
                    let last = self.fetch_last_insert_id(db)?;
                    if let Some(name) = &primary_name {
                        rec.set_field(name, crate::framework::model::Value::Int(last));
                    }
                }
                Ok(())
            }
            Err(e) => {
                let msg = if new_record {
                    "Cannot save new record: "
                } else {
                    "Cannot update record: "
                };
                Err(DbException::new(format!(
                    "Table: {} -- {} {}",
                    self.proto_name, msg, e.msg
                )))
            }
        }
    }

    /// Create one or more records. Mirrors `Table.create`.
    pub fn create(&self, db: &mut Database, rec: &mut P) -> Result<(), DbException> {
        self.save_record(db, rec, true)
    }

    /// Update one or more records. Mirrors `Table.update`.
    pub fn update(&self, db: &mut Database, rec: &mut P) -> Result<(), DbException> {
        self.save_record(db, rec, false)
    }

    /// Update a single field. Mirrors `Table.updateAttribute`.
    pub fn update_attribute(
        &self,
        db: &mut Database,
        rec: &P,
        field_name: &str,
    ) -> Result<(), DbException> {
        let sql = self.update_attribute_sql(rec, field_name)?;
        db.execute(&sql)
    }

    /// Delete a record by id. Mirrors `RegularTable.deleteRecord`.
    pub fn delete_record(&self, db: &mut Database, rec_id: i32) -> Result<(), DbException> {
        let primary = self.primary()?;
        let sql = format!(
            "delete from {} where {} = {}",
            self.proto_name,
            primary.name(),
            rec_id
        );
        db.execute(&sql)
    }

    /// Delete all records, optionally resetting auto-increment. Mirrors
    /// `RegularTable.deleteAll`.
    pub fn delete_all(
        &self,
        db: &mut Database,
        reset_auto_increment: bool,
    ) -> Result<(), DbException> {
        db.execute(&format!("delete from {}", self.proto_name))?;
        if reset_auto_increment {
            db.execute(&format!(
                "alter table {} auto_increment = 0",
                self.proto_name
            ))?;
        }
        Ok(())
    }

    /// The last auto-increment id. Mirrors `fetchLastInsertId`.
    pub fn fetch_last_insert_id(&self, db: &mut Database) -> Result<i32, DbException> {
        Ok(db
            .query("select last_insert_id()", 0)?
            .into_iter()
            .next()
            .map(|r| r.get_int(1, 0))
            .unwrap_or(0))
    }

    /// Turn on caching for this table. Mirrors `cacheOn`.
    pub fn cache_on(&self, db: &mut Database) {
        db.cache_on(&self.proto_name, self.numeric_index());
    }

    /// Turn off caching. Mirrors `cacheOff`.
    pub fn cache_off(&self, db: &mut Database) {
        db.cache_off(&self.proto_name);
    }

    /// Walk parent links to collect sub-ids by depth. Mirrors `findSubIds`.
    pub fn find_sub_ids(
        &self,
        db: &mut Database,
        id_field: &str,
        parent_field: &str,
        id: i32,
    ) -> Result<Vec<Vec<i32>>, DbException> {
        self.find_sub_ids_loop(db, id_field, parent_field, &[vec![id]], 20)
    }

    fn find_sub_ids_loop(
        &self,
        db: &mut Database,
        id_field: &str,
        parent_field: &str,
        ids: &[Vec<i32>],
        max_depth: i32,
    ) -> Result<Vec<Vec<i32>>, DbException> {
        let last = ids
            .last()
            .ok_or_else(|| DbException::new("find_sub_ids: empty depth list"))?;
        let in_list = last
            .iter()
            .map(|x| x.to_string())
            .collect::<Vec<_>>()
            .join(",");
        let sql = format!(
            "select {id_field}\n  from {}\n where {parent_field} in ({in_list})",
            self.proto_name
        );
        let new_ids: Vec<i32> = db.query(&sql, 0)?.iter().map(|r| r.get_int(1, 0)).collect();
        if !new_ids.is_empty() && max_depth > 0 {
            let mut next = ids.to_vec();
            next.push(new_ids);
            self.find_sub_ids_loop(db, id_field, parent_field, &next, max_depth - 1)
        } else {
            Ok(ids.to_vec())
        }
    }

    /// Count duplicates of a record on the given fields. Mirrors
    /// `countDuplicates`.
    pub fn count_duplicates(
        &self,
        db: &mut Database,
        rec: &P,
        fld_names: &[&str],
        extra_cond: Option<&str>,
    ) -> Result<i32, DbException> {
        if !self.numeric_index() {
            return Err(DbException::new("countDuplicate works only on Int indexes"));
        }
        let sql = self.count_duplicates_sql(rec, fld_names, extra_cond)?;
        Ok(db
            .single(&sql)?
            .and_then(|s| s.parse::<i32>().ok())
            .unwrap_or(0))
    }

    /// Whether the record has duplicates. Mirrors `hasDuplicates`.
    pub fn has_duplicates(
        &self,
        db: &mut Database,
        rec: &P,
        fld_names: &[&str],
    ) -> Result<bool, DbException> {
        Ok(self.count_duplicates(db, rec, fld_names, None)? > 0)
    }

    /// The maximum value of a string field, or `None`. Mirrors `max`.
    pub fn max(
        &self,
        db: &mut Database,
        field_name: &str,
        conditions: &str,
    ) -> Result<Option<String>, DbException> {
        let where_ = if conditions.is_empty() {
            String::new()
        } else {
            format!(" where {conditions}")
        };
        let sql = format!(
            "select max({field_name}) from `{}` {where_}",
            self.proto_name
        );
        Ok(db
            .query(&sql, 0)?
            .into_iter()
            .next()
            .map(|r| r.get_string(1, "")))
    }

    /// The minimum value of a string field, or `None`. Mirrors `min`.
    pub fn min(
        &self,
        db: &mut Database,
        field_name: &str,
        conditions: &str,
    ) -> Result<Option<String>, DbException> {
        let where_ = if conditions.is_empty() {
            String::new()
        } else {
            format!(" where {conditions}")
        };
        let sql = format!(
            "select min({field_name}) from `{}` {where_}",
            self.proto_name
        );
        Ok(db
            .query(&sql, 0)?
            .into_iter()
            .next()
            .map(|r| r.get_string(1, "")))
    }

    /// The maximum value of an INT field, or 0. Mirrors `maxInt`.
    pub fn max_int(
        &self,
        db: &mut Database,
        field_name: &str,
        conditions: &str,
    ) -> Result<i32, DbException> {
        let where_ = if conditions.is_empty() {
            String::new()
        } else {
            format!(" where {conditions}")
        };
        let sql = format!(
            "select max({field_name}) from `{}` {where_}",
            self.proto_name
        );
        Ok(db
            .query(&sql, 0)?
            .into_iter()
            .next()
            .map(|r| r.get_int(1, 0))
            .unwrap_or(0))
    }

    /// Count the records matching a condition. Mirrors `count`.
    pub fn count(&self, db: &mut Database, conditions: &str) -> Result<i32, DbException> {
        let where_ = if conditions.is_empty() {
            String::new()
        } else {
            format!(" where {conditions}")
        };
        let sql = format!("select count(*) from `{}` {where_}", self.proto_name);
        Ok(db
            .query(&sql, 0)?
            .into_iter()
            .next()
            .map(|r| r.get_int(1, 0))
            .unwrap_or(0))
    }

    /// Sum an expression over the matching records. Mirrors `sum`.
    pub fn sum(
        &self,
        db: &mut Database,
        expression: &str,
        conditions: &str,
    ) -> Result<Decimal, DbException> {
        let where_ = if conditions.is_empty() {
            String::new()
        } else {
            format!(" where {conditions}")
        };
        let sql = format!(
            "select sum({expression}) from `{}` {where_}",
            self.proto_name
        );
        Ok(db
            .query(&sql, 0)?
            .into_iter()
            .next()
            .map(|r| r.get_decimal(1, Decimal::ZERO))
            .unwrap_or(Decimal::ZERO))
    }

    /// Run a block in a transaction. Mirrors `TableDescription.transaction`.
    pub fn transaction<R>(
        &self,
        db: &mut Database,
        block: impl FnOnce(&mut Database) -> Result<R, DbException>,
    ) -> Result<R, DbException> {
        db.transaction(block)
    }

    /// Run a block under a lock. Mirrors `TableDescription.lock`.
    pub fn lock<R>(
        &self,
        db: &mut Database,
        block: impl FnOnce(&mut Database) -> Result<R, DbException>,
    ) -> Result<R, DbException> {
        db.lock(&format!("{}-{}", db.name(), self.proto_name), block)
    }

    /// Run a block under a lock and a transaction. Mirrors `lockedTransaction`.
    pub fn locked_transaction<R>(
        &self,
        db: &mut Database,
        block: impl FnOnce(&mut Database) -> Result<R, DbException>,
    ) -> Result<R, DbException> {
        db.locked_transaction(&format!("{}-{}", db.name(), self.proto_name), block)
    }
}

impl<P: DBModel + 'static> Clone for RegularTable<P> {
    fn clone(&self) -> Self {
        Self {
            proto_name: self.proto_name.clone(),
            db_fields: self.db_fields.clone(),
            virtual_fields: self.virtual_fields.clone(),
            factory: self.factory,
        }
    }
}

impl<P: DBModel + 'static> std::fmt::Debug for RegularTable<P> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RegularTable")
            .field("proto_name", &self.proto_name)
            .field("db_fields", &self.db_fields.len())
            .field("virtual_fields", &self.virtual_fields.len())
            .finish()
    }
}

impl<P: DBModel + 'static> crate::framework::prototype::Prototype for RegularTable<P> {
    fn proto_name(&self) -> &str {
        &self.proto_name
    }
    fn db_fields(&self) -> &[Rc<dyn DBField>] {
        &self.db_fields
    }
    fn virtual_fields(&self) -> &[Rc<dyn DBField>] {
        &self.virtual_fields
    }
    fn build(&self) -> Box<dyn crate::framework::model::Model> {
        Box::new((self.factory)())
    }
    fn clone_box(&self) -> Box<dyn crate::framework::prototype::Prototype> {
        Box::new(self.clone())
    }
}

impl<P: DBModel + 'static> AnyTable for RegularTable<P> {
    fn ddl_create(&self, in_memory: bool, temporary: bool) -> String {
        // Inherent `RegularTable::ddl_create` shadows the trait method.
        RegularTable::ddl_create(self, in_memory, temporary)
    }
    fn clone_box(&self) -> Box<dyn AnyTable> {
        Box::new(self.clone())
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// A table alias: a marker table for dependencies when several depend on the
/// same model. Mirrors `abstract class TableAlias`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableAlias {
    tag: String,
}

impl TableAlias {
    pub fn new(tag: impl Into<String>) -> Self {
        Self { tag: tag.into() }
    }
    pub fn tag(&self) -> &str {
        &self.tag
    }
}

/// An SQL view: no DDL to create, no caching, no data modification. Mirrors
/// `abstract class TableView`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableView {
    proto_name: String,
}

impl TableView {
    /// Temporary view names start with this; mock generation skips them.
    /// Mirrors `TableView.tmpNamePrefix`.
    pub const TMP_NAME_PREFIX: &'static str = "tmp_view";

    pub fn new(proto_name: impl Into<String>) -> Self {
        Self {
            proto_name: proto_name.into(),
        }
    }

    /// Prefix a view name with the temporary prefix. Mirrors
    /// `TableView.createTmpName`.
    pub fn create_tmp_name(name: &str) -> String {
        format!("{}_{name}", Self::TMP_NAME_PREFIX)
    }

    pub fn proto_name(&self) -> &str {
        &self.proto_name
    }
}

/// Views are schema descriptors, so they participate in the `Prototype` /
/// `AnyTable` pair exactly like `RegularTable` does — this is what lets
/// `DBConfiguration` hold a uniform `models` / `views` list and lets
/// `ModelChecker` diff a view's declared columns against the live table.
/// Mirrors the source's `abstract class TableView extends TableDescription`.
impl crate::framework::prototype::Prototype for TableView {
    fn proto_name(&self) -> &str {
        &self.proto_name
    }
    fn build(&self) -> Box<dyn crate::framework::model::Model> {
        Box::new(crate::framework::model::ModelEmpty)
    }
    fn clone_box(&self) -> Box<dyn crate::framework::prototype::Prototype> {
        Box::new(self.clone())
    }
}

impl AnyTable for TableView {
    /// A view has no `CREATE TABLE` DDL. Mirrors the source note that "the
    /// poor view doesn't have anything to do".
    fn ddl_create(&self, _in_memory: bool, _temporary: bool) -> String {
        String::new()
    }
    fn clone_box(&self) -> Box<dyn AnyTable> {
        Box::new(self.clone())
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// A database-backed SQL view carrying its record type, its projected
/// column descriptions, and the fixed `CREATE [OR REPLACE] VIEW` DDL the
/// source emits. Mirrors the source's concrete `object … extends
/// TableView[…](…)` view objects (e.g. `EmployeesView`), each of which
/// overrides `ddlCreate` with real view SQL and carries a `dbFields` list
/// plus a `build` factory.
///
/// Views are read-only: no insert/update/delete DDL, no auto-increment
/// primary-key handling. [`View::ddl_create`] returns the stored DDL
/// verbatim — the source ignores the `in_memory` / `temporary` flags on
/// views. Unlike the minimal marker [`TableView`], this concrete type holds
/// the fields and DDL so a view can be registered in a
/// [`Database`](super::connection::Database) and its rows populated into a
/// typed record.
pub struct View<P: DBModel + 'static> {
    proto_name: String,
    db_fields: Vec<Rc<dyn DBField>>,
    view_ddl: String,
    factory: fn() -> P,
}

impl<P: DBModel + 'static> View<P> {
    /// Build a view descriptor: its name, its projected column fields, the
    /// source-faithful `CREATE [OR REPLACE] VIEW` DDL, and a stateless
    /// factory returning a fresh record.
    pub fn new(
        proto_name: impl Into<String>,
        db_fields: Vec<Rc<dyn DBField>>,
        view_ddl: impl Into<String>,
        factory: fn() -> P,
    ) -> Self {
        Self {
            proto_name: proto_name.into(),
            db_fields,
            view_ddl: view_ddl.into(),
            factory,
        }
    }

    pub fn proto_name(&self) -> &str {
        &self.proto_name
    }

    pub fn fields(&self) -> &[Rc<dyn DBField>] {
        &self.db_fields
    }

    /// The source-faithful `CREATE [OR REPLACE] VIEW` statement.
    pub fn view_ddl(&self) -> &str {
        &self.view_ddl
    }

    fn build(&self) -> P {
        (self.factory)()
    }

    /// Move every projected field from a query row into a record. Mirrors
    /// `TableDescription.populate`.
    pub fn populate(&self, rs: &NamedRow, rec: &mut P) -> Result<(), DbException> {
        for f in &self.db_fields {
            f.populate(rs, rec)?;
        }
        Ok(())
    }

    /// The `CREATE [OR REPLACE] VIEW` statement. Mirrors the source's
    /// overridden `ddlCreate` — the `in_memory` / `temporary` flags are
    /// ignored, as in the source.
    pub fn ddl_create(&self, _in_memory: bool, _temporary: bool) -> String {
        self.view_ddl.clone()
    }

    /// Create the view against a live database. Mirrors
    /// `TableDescription.createSqlTable`'s DDL path for views: the DDL is
    /// self-sufficient (`create or replace`), so no `drop` is issued first.
    pub fn create_sql_view(&self, db: &mut Database) -> Result<(), DbException> {
        db.execute(&self.view_ddl)
    }

    /// Find all matching rows. Mirrors `TableDescription.findAll`.
    pub fn find_all(
        &self,
        db: &mut Database,
        opts: &FindAllOpts,
        deps: &HashSet<&'static str>,
    ) -> Result<FindResult<P>, DbException> {
        let sql = self.find_all_sql(opts);
        let rows = db.named_query(&sql, 0)?;
        let mut models: Vec<P> = rows
            .iter()
            .map(|r| {
                let mut rec = self.build();
                self.populate(r, &mut rec).map(|_| rec)
            })
            .collect::<Result<Vec<_>, DbException>>()?;
        let found_rows = if opts.compute_found_rows {
            db.found_rows()?
        } else {
            0
        };
        if !deps.is_empty() {
            for m in &mut models {
                m.fetch_dependents(deps);
            }
        }
        Ok(FindResult::new(models, found_rows))
    }

    /// The `select` for `find_all`. Mirrors the source `findAll` query.
    pub fn find_all_sql(&self, opts: &FindAllOpts) -> String {
        let calc = if opts.compute_found_rows {
            "SQL_CALC_FOUND_ROWS "
        } else {
            ""
        };
        let mut q = format!("select {calc}* from {}", self.proto_name);
        if let Some(c) = &opts.conditions {
            q.push_str(&format!(" where {c}"));
        }
        if let Some(o) = &opts.order {
            q.push_str(&format!(" order by {o}"));
            if opts.descending {
                q.push_str(" desc");
            }
        }
        if let Some(count) = opts.count {
            let limit = match opts.offset {
                Some(off) => format!("{off}, {count}"),
                None => format!("{count}"),
            };
            q.push_str(&format!(" limit {limit}"));
        }
        q
    }
}

impl<P: DBModel + 'static> Clone for View<P> {
    fn clone(&self) -> Self {
        Self {
            proto_name: self.proto_name.clone(),
            db_fields: self.db_fields.clone(),
            view_ddl: self.view_ddl.clone(),
            factory: self.factory,
        }
    }
}

impl<P: DBModel + 'static> std::fmt::Debug for View<P> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("View")
            .field("proto_name", &self.proto_name)
            .field("db_fields", &self.db_fields.len())
            .finish()
    }
}

impl<P: DBModel + 'static> crate::framework::prototype::Prototype for View<P> {
    fn proto_name(&self) -> &str {
        &self.proto_name
    }
    fn db_fields(&self) -> &[Rc<dyn DBField>] {
        &self.db_fields
    }
    fn build(&self) -> Box<dyn crate::framework::model::Model> {
        Box::new((self.factory)())
    }
    fn clone_box(&self) -> Box<dyn crate::framework::prototype::Prototype> {
        Box::new(self.clone())
    }
}

impl<P: DBModel + 'static> AnyTable for View<P> {
    fn ddl_create(&self, in_memory: bool, temporary: bool) -> String {
        // The inherent `View::ddl_create` shadows the trait method.
        View::ddl_create(self, in_memory, temporary)
    }
    fn clone_box(&self) -> Box<dyn AnyTable> {
        Box::new(self.clone())
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::field::{
        IndexMode, IntField, OptDateTimeField, OptDecimalField, OptStringField, StringField,
    };
    use crate::framework::model::{Model, Value};

    /// A map-backed model so tests can set arbitrary field values.
    #[derive(Debug, Clone, Default)]
    struct M {
        data: indexmap::IndexMap<String, Value>,
    }
    impl M {
        fn with(pairs: &[(&str, Value)]) -> Self {
            let mut m = M::default();
            for (k, v) in pairs {
                m.data.insert((*k).to_string(), v.clone());
            }
            m
        }
    }
    impl crate::framework::model::Model for M {
        fn get_field(&self, name: &str) -> Value {
            self.data
                .get(name)
                .cloned()
                .unwrap_or(Value::String(String::new()))
        }
        fn set_field(&mut self, name: &str, value: Value) {
            self.data.insert(name.to_string(), value);
        }
    }
    impl DBModel for M {}

    fn table() -> RegularTable<M> {
        RegularTable::new(
            "shops",
            vec![
                Rc::new(IntField::new("id", IndexMode::Primary)),
                Rc::new(StringField::new("name", 50)),
            ],
            M::default,
        )
    }

    #[test]
    fn ddl_create_matches_source_layout() {
        let t = table();
        assert_eq!(
            t.ddl_create(false, false),
            "create table shops (\n    id int  not null  primary key auto_increment,\n    name char(50) not null default ''\n) default character set utf8 engine=InnoDB"
        );
        // in-memory variant switches the engine.
        let mem = t.ddl_create(true, false);
        assert!(mem.ends_with("engine=memory"));
        // temporary prefix.
        assert!(t
            .ddl_create(false, true)
            .starts_with("create temporary table shops"));
    }

    #[test]
    fn find_all_sql_assembles_clauses() {
        let t = table();
        let o = FindAllOpts {
            conditions: Some("price > 0".into()),
            order: Some("name".into()),
            descending: true,
            count: Some(10),
            offset: Some(5),
            compute_found_rows: true,
        };
        assert_eq!(
            t.find_all_sql(&o),
            "select SQL_CALC_FOUND_ROWS * from shops where price > 0 order by name desc limit 5, 10"
        );
        assert_eq!(
            t.find_all_sql(&FindAllOpts::default()),
            "select * from shops"
        );
    }

    #[test]
    fn find_by_seq_pins_the_where_false_empty_list_path() {
        let t = table();
        let mut db = Database::empty();
        // The empty-list + `allow_empty = false` arm is the literal
        // `false` condition (`WHERE false`): zero rows, no error — the
        // source `findBySeq` delegation to `findAll(Some(Stuff.sqlIntIn(…)))`.
        let got = t
            .find_by_seq(&mut db, "id", &[], false, None, &HashSet::new())
            .expect("the WHERE false arm does not error");
        assert!(got.is_empty(), "WHERE false yields no rows");
        // The `allow_empty = true` empty-list arm (`WHERE true`) runs
        // through the same delegation without error either.
        let got = t
            .find_by_seq(&mut db, "id", &[], true, None, &HashSet::new())
            .expect("the WHERE true arm does not error");
        assert!(got.is_empty(), "no rows over the empty db");
        // The non-empty arm delegates to `find_all` with the
        // `sql_int_in` condition + the `order` clause — the exact query
        // the source `findBySeq` builds (`select * … where id in (3,1)
        // order by id`).
        t.find_by_seq(&mut db, "id", &[3, 1], false, Some("id"), &HashSet::new())
            .expect("find_by_seq non-empty");
        assert_eq!(
            t.find_all_sql(&FindAllOpts {
                conditions: Some("id in (3,1)".into()),
                order: Some("id".into()),
                ..Default::default()
            }),
            "select * from shops where id in (3,1) order by id"
        );
    }

    #[test]
    fn save_record_sql_insert_and_update() {
        let t = table();
        let rec = M::with(&[
            ("id", Value::Int(0)),
            ("name", Value::String("Bamboo".into())),
        ]);
        assert_eq!(
            t.save_record_sql(&rec, true).unwrap(),
            "insert shops set id = 0, name = 'Bamboo'"
        );
        let rec = M::with(&[
            ("id", Value::Int(7)),
            ("name", Value::String("Bamboo".into())),
        ]);
        assert_eq!(
            t.save_record_sql(&rec, false).unwrap(),
            "update shops set name = 'Bamboo' where id = 7"
        );
    }

    #[test]
    fn find_and_update_attribute_sql() {
        let t = table();
        assert_eq!(t.find_sql(9).unwrap(), "select * from shops where id = 9");
        let rec = M::with(&[("id", Value::Int(3)), ("name", Value::String("X".into()))]);
        assert_eq!(
            t.update_attribute_sql(&rec, "name").unwrap(),
            "update shops set name = 'X' where id = 3"
        );
    }

    #[test]
    fn update_attribute_unknown_field_errors() {
        let t = table();
        let rec = M::with(&[("id", Value::Int(3)), ("name", Value::String("X".into()))]);
        let err = t.update_attribute_sql(&rec, "nope").unwrap_err();
        assert!(err.msg.contains("Unknown field name nope"));
    }

    #[test]
    fn prototype_trait_object_builds_record() {
        let t: Box<dyn crate::framework::prototype::Prototype> = Box::new(table());
        assert_eq!(t.proto_name(), "shops");
        assert_eq!(t.db_fields().len(), 2);
        let rec = t.build();
        // The built record is a Model; building works and class_name resolves.
        assert!(!rec.class_name().is_empty());
        // Search by field name works through the trait object.
        assert!(t.search_field("id").is_some());
    }

    /// A table carrying nullable `Opt*` fields, to pin the NULL-populate path
    /// no other table.rs test exercises.
    fn nullable_table() -> RegularTable<M> {
        RegularTable::new(
            "widgets",
            vec![
                Rc::new(IntField::new("id", IndexMode::Primary)),
                Rc::new(OptStringField::new("product_id", 50).varchar(true)),
                Rc::new(OptDecimalField::new("price", 15, 2)),
                Rc::new(OptDateTimeField::new("created_at")),
            ],
            M::default,
        )
    }

    #[test]
    fn populate_maps_null_cells_to_opt_none() {
        let t = nullable_table();
        // SQL NULL cells must land as `Opt*(None)`, not as `""` / `0` / a
        // sentinel date — the pass-through every `find` / `find_all` row
        // goes through.
        let row = NamedRow::new(&[
            ("id".into(), Some("7".into())),
            ("product_id".into(), None),
            ("price".into(), None),
            ("created_at".into(), Some("2018-04-10 12:34:56".into())),
        ]);
        let mut rec = M::default();
        t.populate(&row, &mut rec).unwrap();
        assert_eq!(rec.get_field("id"), Value::Int(7));
        assert_eq!(rec.get_field("product_id"), Value::OptString(None));
        assert_eq!(rec.get_field("price"), Value::OptDecimal(None));
        assert!(matches!(
            rec.get_field("created_at"),
            Value::OptDateTime(Some(_))
        ));
        // The non-NULL arms keep their values (and a NULL datetime is `None`).
        let row = NamedRow::new(&[
            ("id".into(), Some("7".into())),
            ("product_id".into(), Some("ext-9".into())),
            ("price".into(), Some("19.99".into())),
            ("created_at".into(), None),
        ]);
        let mut rec = M::default();
        t.populate(&row, &mut rec).unwrap();
        assert_eq!(
            rec.get_field("product_id"),
            Value::OptString(Some("ext-9".into()))
        );
        assert_eq!(
            rec.get_field("price"),
            Value::OptDecimal(Some(Decimal::new(1999, 2)))
        );
        assert_eq!(rec.get_field("created_at"), Value::OptDateTime(None));
    }

    #[test]
    fn anytable_roundtrip_and_downcast() {
        let t = table();
        let b: Box<dyn AnyTable> = Box::new(t.clone());
        assert_eq!(b.proto_name(), "shops");
        let back: &RegularTable<M> = b.as_any().downcast_ref().unwrap();
        assert_eq!(back.proto_name(), "shops");
        assert_eq!(back.fields().len(), 2);
    }
}
