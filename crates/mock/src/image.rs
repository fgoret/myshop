//! The deterministic demo product-image generator — **moved to
//! [`core::models::shop::product_image`] in myshop-port ticket 09** so the
//! storefront `c=media` route (the `app` binary) and the office product
//! create (ticket 13) share the exact bytes this census pins, with the
//! `mock` crate staying in the app's dev-dependency graph (ADR-0011: the
//! single source of *test data*, not a production dep).
//!
//! This module is the ticket-07 path re-exported from core — the census
//! (`mock_myshop.rs`) and the census determinism test
//! (`tests/census_integration.rs`) keep their `mock::image::…` references
//! verbatim.

pub use core::models::shop::product_image::{
    product_image_bytes, sha256_hex, PNG_HEIGHT, PNG_MIME, PNG_WIDTH,
};
