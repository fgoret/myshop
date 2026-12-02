//! The `m=office` routing module — the office chrome shell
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
//!   products;
//! - `c=settings`: the store settings form (`store_name`,
//!   `business_name`, `currency`, `support_email`);
//!   `c=settings` + `a=do_save`: the validated save to `stores`
//!   (htmx-aware, ADR-0008);
//! - `c=themes`: the theme picker — the six available store themes
//!   (the five Standard keys + `default`) as palette swatches
//!   (the CSS-variable preview — the map's not-yet-specified note,
//!   decided here); `c=themes` + `a=do_select`: the `theme_settings`
//!   upsert for the store (htmx-aware, ADR-0008);
//! - `c=products`: the store's product list (the research-03
//!   recommendation's shared `dynamic_table` ADR-0010 chunk contract —
//!   at the census volume the first page renders every row + the end
//!   marker in one request); `a=do_new` the create / edit form,
//!   `a=do_save` the validated create (the product + the
//!   placeholder-image media row + the listing link) / update,
//!   `a=do_delete` the listing + product removal with the media row's
//!   `deleted_at` soft delete (all htmx-aware, ADR-0008).
//!
//! The office light theme (`default`) is always server-rendered; the
//! visitor's dark preference applies pre-paint from `localStorage`
//! (the office head IIFE, ticket 08).

mod office_controller;
mod products;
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
