//! The MyShop store domain — placeholder (myshop-port ticket 05).
//!
//! Ticket 06 fills this with the spec §5 faithful-minimal port of the eight
//! source catalog/order tables as the common ORM's table descriptors +
//! domain types:
//! `stores`, `products`, `store_products`, `storefront_media`, `orders`,
//! `order_items`, `checkout_sessions`, `theme_settings` — plus the module's
//! `DbConfiguration` (the `ShopDatabase` analog of spider7's
//! `BankDatabase` / `FODatabase`: the registered schema names + the owned
//! model tables) that the app's shop/office modules and the mock's
//! `MockMyshop::generate` seed through.
