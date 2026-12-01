//! The `m=office` back-office routing module — the office chrome shell
//! (myshop-port ticket 08, spec §3.2 / §4.5–§4.6) + the office screens
//! (ticket 12):
//!
//! - the office chrome: the MyShop wordmark, the **light/dark theme
//!   select** (`localStorage`, the office head IIFE — the spider7
//!   mechanism), the `en`/`th` switcher, and the **store switcher**
//!   (the published stores, `header_extra` slot, switching changes the
//!   `s=`);
//! - `c=home` (the absent/empty-`c` default): the office landing — the
//!   current store + the launcher cards into settings / themes /
//!   products (the products screen is ticket 13; its href is ready);
//! - `c=settings`: the store settings form (`store_name`,
//!   `business_name`, `currency`, `support_email`);
//!   `c=settings` + `a=do_save`: the validated save to `stores`
//!   (htmx-aware, ADR-0008);
//! - `c=themes`: the theme picker — the six available store themes
//!   (the five Standard keys + `default`) as palette swatches
//!   (the CSS-variable preview — the map's not-yet-specified note,
//!   decided here); `c=themes` + `a=do_select`: the `theme_settings`
//!   upsert for the store (htmx-aware, ADR-0008).
//!
//! The office light theme (`default`) is always server-rendered; the
//! visitor's dark preference applies pre-paint from `localStorage`
//! (the office head IIFE, ticket 08).

mod office_controller;
mod settings;
mod themes;
mod views;

use office_controller::OfficeController;

use crate::framework::request::AppRequest;
use crate::framework::response::AppResponse;

/// Dispatch an `m=office` request to the office controller.
pub fn route(req: &AppRequest) -> AppResponse {
    OfficeController::dispatch(req)
}
