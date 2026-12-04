//! The `m=shop` storefront routing module (myshop-port ticket 08 shell +
//! ticket 09 read surface, spec §3.1 / §4.5–§4.6): the per-store theme
//! shell (the MyShop wordmark, the store name as the current-context
//! label, the `en`/`th` switcher, **no theme select** — the store's
//! pinned theme resolved from `theme_settings` server-rendered as the
//! `<html data-theme>` attribute, the `default` house fallback for a
//! store without a settings row) plus the read screens:
//!
//! - `c=home` (and the absent/empty-`c` default) — the store banner
//!   (name, business name, currency) + the two-tab bar (ticket
//!   myshop-ui 01): the "Featured" first-8 grid (the default) or the
//!   "All products" one-shot table (`&tab=all`, the retired `c=products`
//!   surface);
//! - `c=products` — retired (ticket myshop-ui 01): a 302-forward to
//!   `c=home&tab=all`;
//! - `c=search` + `q` — the store-scoped `LIKE` over name + description;
//! - `c=product` + `id` — the detail (image via the `c=media` route URL
//!   resolved through `storefront_media`, price in the store's currency,
//!   the add-to-cart CTA);
//! - `c=cart` (+ `a=do_add` / `a=do_remove`) — the session-bag cart
//!   (ticket 10: the store-scoped lines, the qty steppers, the
//!   minor-unit total, the checkout CTA; htmx-aware per ADR-0008);
//! - `c=media` + `id` — the binary image route (the re-derived bytes +
//!   the row's `Content-Type`; unknown id → 404);
//! - `c=checkout` (+ `a=do_place`) — the checkout form (name + email,
//!   the cart's lines and total) and the order placement (the
//!   transaction across `orders` + `order_items` + `checkout_sessions`,
//!   ticket 11; htmx-aware per ADR-0008);
//! - `c=order` + `num` — the order confirmation / lookup (authenticated
//!   by the unguessable `ST-` order number alone; the page's store
//!   context is the order's own store — ticket 11).

pub(crate) mod cart;
mod catalog;
pub(crate) mod checkout;
// `pub(crate)`: the office product list (ticket 13) renders the price
// cells through the same `fmt_price` seam the storefront screens use.
pub(crate) mod format;
mod shop_controller;
// `pub(crate)`: the landing directory (ticket 17) builds its row links
// through the shared `views::home_href` seam.
pub(crate) mod views;

use shop_controller::ShopController;

use crate::framework::request::AppRequest;
use crate::framework::response::AppResponse;

/// Dispatch an `m=shop` request to the shop controller.
pub fn route(req: &AppRequest) -> AppResponse {
    ShopController::dispatch(req)
}
