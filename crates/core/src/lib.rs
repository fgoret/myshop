//! Domain models and shared utilities for the MyShop `core` crate
//! (ADR-0002 — the four-crate mirror of spider7).
//!
//! Currently: `coreutils` re-keyed for myshop (the single-site
//! [`MyshopSite`] registry + the `DbConfiguration` / `ModelChecker` DB
//! plumbing copied from spider7) and the `models.shop` placeholder
//! (ticket 06 fills it with the spec §5 table descriptors).
//!
//! [`MyshopSite`]: coreutils::MyshopSite

pub mod coreutils;
pub mod models;
