//! MyShop's domain models (spec §5) — the `shop` module's eight table
//! descriptors + domain types (`stores`, `products`, `store_products`,
//! `storefront_media`, `orders`, `order_items`, `checkout_sessions`,
//! `theme_settings`; myshop-port ticket 06), plus the shared
//! `product_image` media generator seam (ticket 09).

pub mod shop;
