//! MyShop's `coreutils` — re-keyed for the single-site local box
//! (myshop-port ticket 05, spec §4.3): the [`MyshopSite`] registry plus the
//! DB plumbing (`DbConfiguration` + `ModelChecker`, copied from spider7's
//! `crates/core/src/coreutils/`). Spider7's site flavors
//! (front/stock/rest), the access-utility task tags, the sales selector,
//! and the spider6-specific helpers (`external_link`, `redchop_site`,
//! `sub_module`) are dropped — myshop has no flavor dispatch and a single
//! site.

pub mod db_configuration;
pub mod model_checker;
pub mod myshop_site;

pub use db_configuration::{DbConfiguration, DbParams};
pub use model_checker::{check_for, ErrorLevel, ModelError};
pub use myshop_site::{MyshopSite, PRODUCTION_DB_NAME_ENV, TEST_DB_NAME_ENV};
