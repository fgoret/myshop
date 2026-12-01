//! The MyShop store domain — the spec §5 faithful-minimal port of the eight
//! source catalog/order tables as the common ORM's table descriptors +
//! domain types (myshop-port ticket 06):
//! `stores`, `products`, `store_products`, `storefront_media`, `orders`,
//! `order_items`, `checkout_sessions`, `theme_settings` — plus the major↔minor
//! price conversion ([`price`]), the deterministic demo product-image
//! generator the media bytes re-derive from ([`product_image`]; the
//! `mock::image` ticket-07 path re-exports it), and the module's
//! [`shop_database::ShopDatabase`] registry (the `ShopDatabase` analog of
//! spider7's `BankDatabase`: the registered schema names + the owned model
//! tables) that the app's shop/office modules and the mock's
//! `MockMyshop::generate` seed through.
//!
//! DDL source of record: the source app's test-resources `schema.sql`
//! (read-only); the spec §5 column lists are the keep/drop authority.

pub mod bigint_field;
pub mod checkout_session;
pub mod order;
pub mod order_item;
pub mod price;
pub mod product;
pub mod product_image;
pub mod shop_database;
pub mod store;
pub mod store_product;
pub mod storefront_media;
pub mod theme_settings;
