//! The `m=home` routing module — the landing placeholder (myshop-port
//! ticket 05, spec §3.2): the MyShop wordmark + the links into the default
//! store's storefront and the office. Spider7's home module was the
//! login/launcher; myshop has no auth (spec §3.3), so the controller
//! carries the landing action + the header language switcher only. The
//! storefront (`m=shop`, ticket 09) and office (`m=office`, ticket 12)
//! modules land as sibling top-level modules.

mod home_controller;

use home_controller::HomeController;

use crate::framework::request::AppRequest;
use crate::framework::response::AppResponse;

/// Dispatch an `m=home` request to the home controller.
pub fn route(req: &AppRequest) -> AppResponse {
    HomeController::dispatch(req)
}
