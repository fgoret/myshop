//! `MockMyshop` — the MyShop demo census (ADR-0011's single source of test
//! data), scaffold (myshop-port ticket 05); ticket 07 fills the census.
//!
//! Follows the spider7 mock convention (ticket 53 reference,
//! `crates/mock/src/lib.rs`): `generate(&mut self, db)` = production guard
//! → `drop_all_tables` → DDL → census, on any open non-production schema.

use common::database::connection::Database;
use common::misc::exception::DbException;

/// The MyShop census seeder: five stores (one of the five demo
/// store-themes each), ~24 products per store with generated PNG media,
/// five seeded orders (spec §6). Ticket 07 implements the seed steps.
#[derive(Default)]
pub struct MockMyshop;

impl MockMyshop {
    /// The census seeder's constructor (no construction params — myshop's
    /// census is fully deterministic off the spec §6 shape).
    pub fn new() -> Self {
        Self
    }

    /// Seed the connected database: the production guard, then
    /// `drop_all_tables` → DDL → census (ticket 07). Mirrors spider7's
    /// `MockBank::generate` opening sequence (the `is_connected` early
    /// return + the production guard's `DbException`).
    pub fn generate(&mut self, db: &mut Database) -> Result<(), DbException> {
        if !db.is_connected() {
            return Ok(());
        }
        if db.is_production() {
            return Err(DbException::new(format!(
                "Cannot mock data on production database {}",
                db.name()
            )));
        }
        // Ticket 07: `drop_all_tables` → the spec §5 DDL → the census.
        Ok(())
    }
}
