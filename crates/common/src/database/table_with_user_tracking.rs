//! `TableWithUserTracking`, ported from spider6 `database.TableWithUserTracking`.
//!
//! A [`RegularTable`] for records that carry create/modify audit columns.
//! Before writing, `save_record` / `create` / `update` stamp the record's audit
//! fields from an [`AccessControl`]; `create_first_access` bootstraps the very
//! first user record (whose id then becomes its own `create_user_id`).
//!
//! The source bounds the record type as `P <: DBModel & CreateModifyUser`,
//! where `CreateModifyUser` is a mix-in *trait*. The Rust port already models
//! the audit *fields* as the concrete [`CreateModifyUser`](crate::misc::create_modify_user::CreateModifyUser)
//! struct, so the capability the table needs is captured by the
//! [`CreateModifyRecord`] trait defined here.

use std::rc::Rc;

use crate::database::connection::Database;
use crate::database::db_model::DBModel;
use crate::database::table::AnyTable;
use crate::misc::access_control::AccessControl;
use crate::misc::exception::DbException;

/// A record that carries create/modify audit fields and its own id. Mirrors
/// the source's `CreateModifyUser` trait (the struct of the same name in this
/// port only holds the fields; this trait is the behaviour a table needs).
pub trait CreateModifyRecord: DBModel {
    /// Stamp the audit fields from an access context. Mirrors
    /// `CreateModifyUser.setModifyTime`.
    fn set_modify_time(&mut self, access: &AccessControl, new_record: bool);

    /// The record's primary id. Mirrors `AccessControl.id`.
    fn id(&self) -> i32;

    /// Set `create_user_id` to the given value. Mirrors `createUserId_=`.
    fn set_create_user_id(&mut self, id: i32);
}

/// A [`RegularTable`]-backed table for records with create/modify audit
/// columns. Mirrors `abstract class TableWithUserTracking[P]`.
pub struct TableWithUserTracking<P: CreateModifyRecord + 'static> {
    inner: crate::database::table::RegularTable<P>,
}

impl<P> TableWithUserTracking<P>
where
    P: CreateModifyRecord + 'static,
{
    pub fn new(
        proto_name: impl Into<String>,
        db_fields: Vec<Rc<dyn crate::database::field::DBField>>,
        factory: fn() -> P,
    ) -> Self {
        Self {
            inner: crate::database::table::RegularTable::new(proto_name, db_fields, factory),
        }
    }

    /// The underlying read/DDL table.
    pub fn inner(&self) -> &crate::database::table::RegularTable<P> {
        &self.inner
    }

    /// Create the table (dropping any existing one when not in-memory).
    /// Mirrors the source-inherited `TableDescription.createSqlTable` — in
    /// the source class chain `TableWithUserTracking` extends
    /// `RegularTable`, which extends `TableDescription`, so the DDL-create
    /// is inherited by user-tracking tables as-is; delegates to the inner
    /// [`RegularTable`](crate::database::table::RegularTable).
    pub fn create_sql_table(
        &self,
        db: &mut Database,
        in_memory: bool,
        temporary: bool,
    ) -> Result<(), DbException> {
        self.inner.create_sql_table(db, in_memory, temporary)
    }

    /// Set the virtual (computed) fields. Builder-style. Mirrors
    /// `RegularTable::virtual_fields`.
    pub fn virtual_fields(mut self, fields: Vec<Rc<dyn crate::database::field::DBField>>) -> Self {
        self.inner = self.inner.virtual_fields(fields);
        self
    }

    /// Write a record, stamping the audit fields from `access` first.
    /// Mirrors `saveRecord(rec, newRecord)(using access)(using db)`.
    pub fn save_record(
        &self,
        db: &mut Database,
        rec: &mut P,
        new_record: bool,
        access: &AccessControl,
    ) -> Result<(), DbException> {
        if *access != AccessControl::empty() {
            rec.set_modify_time(access, new_record);
        }
        self.inner.save_record(db, rec, new_record)
    }

    /// Create records with audit stamping. Mirrors `create(records*)`.
    pub fn create(
        &self,
        db: &mut Database,
        rec: &mut P,
        access: &AccessControl,
    ) -> Result<(), DbException> {
        self.save_record(db, rec, true, access)
    }

    /// Update records with audit stamping. Mirrors `update(records*)`.
    pub fn update(
        &self,
        db: &mut Database,
        rec: &mut P,
        access: &AccessControl,
    ) -> Result<(), DbException> {
        self.save_record(db, rec, false, access)
    }

    /// Create the first user in a table: insert it, then point its
    /// `create_user_id` at its own (new) id and write it back. Mirrors
    /// `createFirstAccess`.
    pub fn create_first_access(&self, db: &mut Database, rec: &mut P) -> Result<(), DbException> {
        let mut self_access = AccessControl::empty();
        self_access.id = rec.id();
        rec.set_modify_time(&self_access, true);
        self.inner.save_record(db, rec, true)?;

        let new_id = rec.id();
        rec.set_create_user_id(new_id);
        self_access.id = new_id;
        rec.set_modify_time(&self_access, false);
        self.inner.save_record(db, rec, false)?;
        Ok(())
    }

    /// Create without audit stamping. Mirrors `saveWithoutAccessControl`.
    pub fn save_without_access_control(
        &self,
        db: &mut Database,
        rec: &mut P,
        new_record: bool,
    ) -> Result<(), DbException> {
        self.inner.save_record(db, rec, new_record)
    }
}

impl<P: CreateModifyRecord + 'static> crate::framework::prototype::Prototype
    for TableWithUserTracking<P>
{
    fn proto_name(&self) -> &str {
        self.inner.proto_name()
    }
    fn class_name(&self) -> String {
        self.inner.class_name()
    }
    fn db_fields(&self) -> &[std::rc::Rc<dyn crate::database::field::DBField>] {
        self.inner.db_fields()
    }
    fn virtual_fields(&self) -> &[std::rc::Rc<dyn crate::database::field::DBField>] {
        // `RegularTable` has an inherent builder named `virtual_fields` that
        // shadows the trait accessor, so call the trait method explicitly.
        crate::framework::prototype::Prototype::virtual_fields(&self.inner)
    }
    fn ignored_field_names(&self) -> &std::collections::HashSet<String> {
        self.inner.ignored_field_names()
    }
    fn build(&self) -> Box<dyn crate::framework::model::Model> {
        self.inner.build()
    }
    fn clone_box(&self) -> Box<dyn crate::framework::prototype::Prototype> {
        Box::new(self.clone())
    }
}

impl<P: CreateModifyRecord + 'static> AnyTable for TableWithUserTracking<P> {
    fn ddl_create(&self, in_memory: bool, temporary: bool) -> String {
        self.inner.ddl_create(in_memory, temporary)
    }
    fn clone_box(&self) -> Box<dyn AnyTable> {
        Box::new(self.clone())
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

impl<P: CreateModifyRecord + 'static> Clone for TableWithUserTracking<P> {
    fn clone(&self) -> Self {
        Self {
            inner: self.inner.clone(),
        }
    }
}

impl<P: CreateModifyRecord + 'static> std::fmt::Debug for TableWithUserTracking<P> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.inner.fmt(f)
    }
}

/// The `CreateModifyUsers` table alias. Mirrors `TableWithUserTracking.CreateModifyUsers`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreateModifyUsers;

impl CreateModifyUsers {
    /// The canonical tag. Mirrors `CreateModifyUsers extends TableAlias`.
    pub const TAG: &'static str = "";
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::field::{IndexMode, IntField, StringField};
    use crate::framework::model::Value;
    use crate::misc::create_modify_user::CreateModifyUser;

    struct AuditModel {
        id: i32,
        name: String,
        cmu: CreateModifyUser,
    }

    impl AuditModel {
        fn new() -> Self {
            Self {
                id: 0,
                name: String::new(),
                cmu: CreateModifyUser::new(),
            }
        }
    }

    impl CreateModifyRecord for AuditModel {
        fn set_modify_time(&mut self, access: &AccessControl, new_record: bool) {
            self.cmu.set_modify_time(access, new_record, None);
        }
        fn id(&self) -> i32 {
            self.id
        }
        fn set_create_user_id(&mut self, id: i32) {
            self.cmu.create_user_id = id;
        }
    }
    impl DBModel for AuditModel {}
    impl std::fmt::Debug for AuditModel {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.debug_struct("AuditModel").field("id", &self.id).finish()
        }
    }
    impl Clone for AuditModel {
        fn clone(&self) -> Self {
            Self {
                id: self.id,
                name: self.name.clone(),
                cmu: self.cmu.clone(),
            }
        }
    }
    impl crate::framework::model::Model for AuditModel {
        fn get_field(&self, name: &str) -> Value {
            match name {
                "id" => Value::Int(self.id),
                "name" => Value::String(self.name.clone()),
                _ => Value::String(String::new()),
            }
        }
        fn set_field(&mut self, name: &str, value: Value) {
            match (name, value) {
                ("id", Value::Int(i)) => self.id = i,
                ("name", Value::String(s)) => self.name = s,
                _ => {}
            }
        }
        fn opt_field(&self, name: &str) -> Option<Value> {
            match name {
                "id" => Some(Value::Int(self.id)),
                "name" => Some(Value::String(self.name.clone())),
                _ => None,
            }
        }
    }

    fn table() -> TableWithUserTracking<AuditModel> {
        TableWithUserTracking::new(
            "users",
            vec![
                Rc::new(IntField::new("id", IndexMode::Primary)),
                Rc::new(StringField::new("name", 50)),
            ],
            AuditModel::new,
        )
    }

    #[test]
    fn save_record_stamps_audit_when_access_present() {
        let mut db = Database::empty();
        let mut rec = AuditModel::new();
        rec.name = "Bamboo".into();
        let access = AccessControl {
            id: 7,
            ..Default::default()
        };
        table()
            .save_record(&mut db, &mut rec, true, &access)
            .unwrap();
        assert_eq!(rec.cmu.modify_user_id, 7);
        assert_eq!(rec.cmu.create_user_id, 7); // new_record = true
        assert!(rec.cmu.dt_last_edit.is_some());
    }

    #[test]
    fn save_record_noop_when_access_empty() {
        let mut db = Database::empty();
        let mut rec = AuditModel::new();
        table()
            .save_record(&mut db, &mut rec, true, &AccessControl::empty())
            .unwrap();
        assert_eq!(rec.cmu.modify_user_id, 0);
        assert!(rec.cmu.dt_last_edit.is_none());
    }

    #[test]
    fn create_first_access_points_create_user_at_own_id() {
        let mut db = Database::empty();
        let mut rec = AuditModel::new();
        rec.name = "first".into();
        // EmptyDB makes execute() a no-op, so the id stays 0 here; the point
        // is that set_create_user_id is called with the record's id.
        table().create_first_access(&mut db, &mut rec).unwrap();
        assert_eq!(rec.cmu.create_user_id, rec.id());
    }

    #[test]
    fn create_modify_users_alias_tag() {
        assert_eq!(CreateModifyUsers::TAG, "");
    }
}
