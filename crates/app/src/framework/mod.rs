//! The `app` HTML binary's CGI framework layer — copied from spider7's
//! `crates/app/src/framework/` (myshop-port ticket 05), re-prefixed:
//! the `mshop` / `mshop_lang` cookies, the `MYSHOP_*` env vars, the
//! `/myshop/static/` asset paths, the `myshop-table*` css markers.
//!
//! Pieces:
//! - [`request::AppRequest`] — the CGI environment + parsed `m`/`c`/`a` route
//!   params + the OnDisk session loaded from the `mshop` cookie + the request
//!   [`common::framework::language::Language`] (the `mshop_lang` cookie);
//! - [`response::AppResponse`] — the HTML/redirect/binary wire written to stdout;
//! - [`router::Router`] — the top-level dispatch on the `m` module param;
//! - [`page::render_page`] — the full-page HTML template (head, `.site-header`
//!   nav + the header language switcher, `<main>` + flash hook) every view
//!   fragment renders through (ticket 08 reshapes it into the per-surface
//!   chrome);
//! - [`i18n`] — the `t(lang, en, th)` string helper + the spider4
//!   month/weekday name tables;
//! - [`session_bag`] — the per-module session bag read/write helpers;
//! - [`selector`] — the session-persisted list selector (the spider4
//!   `DataSelector` port);
//! - [`dynamic_table`] — the ADR-0010 dynamic list-table contract (first
//!   page / shell / 50-row chunks + the on-demand sentinel).
//!
//! The per-module handlers live in sibling top-level modules (`home`;
//! `shop` and `office` land in tickets 09 / 12).

pub mod dynamic_table;
pub mod i18n;
pub mod page;
pub mod request;
pub mod response;
pub mod router;
pub mod selector;
pub mod session_bag;
