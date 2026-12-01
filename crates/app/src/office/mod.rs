//! The `m=office` back-office routing module — the office chrome shell
//! (myshop-port ticket 08, spec §3.2 / §4.5–§4.6) ahead of the office
//! screens (ticket 12): `c=home` (and the absent/empty-`c` default)
//! renders the office chrome — the MyShop wordmark, the **light/dark
//! theme select** (`localStorage`, the office head IIFE — the spider7
//! mechanism), the `en`/`th` switcher, and the **store switcher** (the
//! published stores, `?m=office&c=home&s=<slug>`) — with the office
//! light theme (`default`) server-rendered; the visitor's dark
//! preference applies pre-paint from `localStorage`.

mod office_controller;

use office_controller::OfficeController;

use crate::framework::request::AppRequest;
use crate::framework::response::AppResponse;

/// Dispatch an `m=office` request to the office controller.
pub fn route(req: &AppRequest) -> AppResponse {
    OfficeController::dispatch(req)
}
