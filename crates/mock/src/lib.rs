//! `mock` — the MyShop test-data crate (ADR-0011: `MockMyshop` is the
//! single source of test data — the demo census the live-DB tests and the
//! spawn/e2e suites seed off).
//!
//! Follows the spider7 mock convention (ticket 53 reference,
//! `crates/mock/src/lib.rs`): each `MockX` exposes a `new(...)`
//! constructor and a `generate(&mut self, db)` that runs the production
//! guard → `drop_all_tables` → DDL → census on any open non-production
//! schema.

pub mod image;
pub mod mock_myshop;

pub use mock_myshop::MockMyshop;
