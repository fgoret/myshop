//! Integration test (ticket 07): exercises the ported `database` layer against a
//! live MySQL `test` schema. It connects, creates a table through the ported
//! schema/DDL code, writes a row through `save_record`, reads it back through
//! both the raw `named_query` row accessors and the `RegularTable::find`
//! layer, then drops the table.
//!
//! The connect is the local unix socket (`DbConfig::test`); set
//! `SPIDER7_TEST_DB_NAME` to point at a different schema than the default
//! `test`.

use std::collections::HashSet;
use std::rc::Rc;

use chrono::{NaiveDate, NaiveDateTime};
use rust_decimal::Decimal;

use common::database::connection::{Database, DbConfig};
use common::database::db_model::DBModel;
use common::database::field::{
    DateField, DateTimeField, DecimalField, IndexMode, IntField, StringField,
};
use common::database::table::RegularTable;
use common::framework::model::{Model, Value};

/// Read the live-DB schema from the environment, defaulting to the local
/// `test` schema.
fn test_config() -> DbConfig {
    let env_or = |key, default: &str| -> String {
        std::env::var(key).unwrap_or_else(|_| default.to_string())
    };
    DbConfig::test(&env_or("SPIDER7_TEST_DB_NAME", "test"))
}

/// A minimal model with an auto-increment primary key, mirroring the
/// conventions of spider6's table models. Includes `DATE` and `DATETIME`
/// columns to exercise the read-back path the code review flagged as untested.
#[derive(Debug, Clone, PartialEq)]
struct Widget {
    id: i32,
    name: String,
    price: Decimal,
    created_date: NaiveDate,
    created_at: NaiveDateTime,
}

impl Model for Widget {
    fn get_field(&self, name: &str) -> Value {
        match name {
            "id" => Value::Int(self.id),
            "name" => Value::String(self.name.clone()),
            "price" => Value::Decimal(self.price),
            "created_date" => Value::Date(self.created_date),
            "created_at" => Value::DateTime(self.created_at),
            other => panic!("unknown field {other}"),
        }
    }

    fn set_field(&mut self, name: &str, value: Value) {
        match (name, value) {
            ("id", Value::Int(i)) => self.id = i,
            ("name", Value::String(s)) => self.name = s,
            ("price", Value::Decimal(d)) => self.price = d,
            ("created_date", Value::Date(d)) => self.created_date = d,
            ("created_at", Value::DateTime(dt)) => self.created_at = dt,
            _ => panic!("unexpected value for field {name}"),
        }
    }

    fn opt_field(&self, name: &str) -> Option<Value> {
        Some(self.get_field(name))
    }
}

impl DBModel for Widget {}

fn widget_table() -> RegularTable<Widget> {
    RegularTable::new(
        "widgets_ticket07",
        vec![
            Rc::new(IntField::new("id", IndexMode::Primary)),
            Rc::new(StringField::new("name", 50)),
            Rc::new(DecimalField::new("price", 10, 2).default(Decimal::ZERO)),
            Rc::new(DateField::new("created_date")),
            Rc::new(DateTimeField::new("created_at")),
        ],
        || Widget {
            id: 0,
            name: String::new(),
            price: Decimal::ZERO,
            created_date: NaiveDate::from_ymd_opt(1970, 1, 1).unwrap(),
            created_at: NaiveDate::from_ymd_opt(1970, 1, 1)
                .unwrap()
                .and_hms_opt(0, 0, 0)
                .unwrap(),
        },
    )
}

/// Ticket 147: `reconnect()` connects over the unix socket — `socket_path`
/// is the sole connect mechanism (`host`/`port` were deleted at ticket 148).
/// Point it at a missing socket: the connect must fail even though a live
/// MySQL server listens on 127.0.0.1:3306 — proof that the socket field,
/// not a TCP fallback, drives the connection.
#[test]
fn reconnect_uses_the_socket_field_not_host_port() {
    let cfg = DbConfig {
        socket_path: "/run/mysqld/spider7_no_such_socket.sock".into(),
        ..Default::default()
    };
    let err = Database::connect(&cfg).expect_err("bogus socket path must fail");
    assert!(
        err.msg.contains("connect to 'test' failed"),
        "expected a connect failure naming the db, got: {err}"
    );
}

#[test]
fn create_write_read_and_drop_through_ported_layer() {
    let table = widget_table();
    let mut db = Database::connect(&test_config()).expect("connect to test DB");

    // Clean slate: drop any leftover table from a prior run.
    db.execute(&format!("drop table if exists {}", table.proto_name()))
        .expect("drop table if exists");

    // 1. Create the table via the ported DDL generation.
    table
        .create_sql_table(&mut db, false, false)
        .expect("create table");

    // 2. Write a row through save_record (INSERT), including DATE and
    //    DATETIME values to exercise the driver's value-to-string path.
    let created_date = NaiveDate::from_ymd_opt(2018, 4, 10).unwrap();
    let created_at = NaiveDate::from_ymd_opt(2018, 4, 10)
        .unwrap()
        .and_hms_opt(12, 34, 56)
        .unwrap(); // 2018-04-10 12:34:56
    let mut w = Widget {
        id: 0,
        name: "Bamboo".into(),
        price: "12.50".parse().unwrap(),
        created_date,
        created_at,
    };
    table
        .save_record(&mut db, &mut w, true)
        .expect("save record");
    assert!(w.id > 0, "id should be populated from last insert id");

    // 3. Read the row back through the raw named_query row accessors.
    let rows = db
        .named_query(
            &format!(
                "select id, name, price, created_date, created_at from {} where id = {}",
                table.proto_name(),
                w.id
            ),
            0,
        )
        .expect("select by id");
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].get_string("name").unwrap(), "Bamboo");
    assert_eq!(rows[0].get_int("id").unwrap(), w.id);
    assert_eq!(rows[0].get_decimal("price").unwrap(), w.price);
    assert_eq!(rows[0].get_date("created_date").unwrap(), created_date);
    assert_eq!(rows[0].get_datetime("created_at").unwrap(), created_at);

    // 4. Read the row back through the RegularTable layer (populate path).
    let found = table
        .find(&mut db, w.id, &HashSet::new())
        .expect("find")
        .expect("row exists");
    assert_eq!(found.name, "Bamboo");
    assert_eq!(found.price, w.price);
    assert_eq!(found.created_date, created_date);
    assert_eq!(found.created_at, created_at);

    // 5. Clean up.
    db.execute(&format!("drop table {}", table.proto_name()))
        .expect("drop table");
}
