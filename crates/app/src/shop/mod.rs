//! The `m=shop` storefront routing module — the per-store theme shell
//! (myshop-port ticket 08, spec §3.1 / §4.5–§4.6) ahead of the storefront
//! screens (ticket 09): `c=home` (and the absent/empty-`c` default)
//! renders the storefront chrome — the MyShop wordmark, the store name as
//! the current-context label, the `en`/`th` switcher, **no theme select**
//! — with the store's pinned theme resolved from `theme_settings`
//! server-rendered as the `<html data-theme>` attribute (the `default`
//! house fallback for a store without a settings row).

mod shop_controller;

use shop_controller::ShopController;

use crate::framework::request::AppRequest;
use crate::framework::response::AppResponse;

/// Dispatch an `m=shop` request to the shop controller.
pub fn route(req: &AppRequest) -> AppResponse {
    ShopController::dispatch(req)
}
