//! The shop controller — the storefront's `c`/`a` dispatch
//! (myshop-port ticket 08 shell + ticket 09 read surface; spec §3.1).
//!
//! - `c=home` (and the absent/empty-`c` default): the store home — the
//!   themed banner (store name, business name, currency) + the
//!   featured-products grid (the launcher-card pattern, first 8 of the
//!   `sort_order` listing — research 01(e)'s Standard-theme home
//!   skeleton; the empty state when the store has no visible products).
//! - `c=products`: all visible products in `sort_order` — the simple
//!   one-shot list (the ticket-09 rendering call, spec §3.1).
//! - `c=search` + `q`: the store-scoped `LIKE` over name + description
//!   (research 01(d) case/diacritic semantics via the schema's
//!   default-`ci` collation), reusing the products table fragment.
//! - `c=product` + `id`: the detail — image (the `c=media` route URL
//!   resolved through `storefront_media`, spec §5 note / research 01(c)),
//!   name, description, price in the store's currency, the add-to-cart
//!   CTA (`c=cart&a=do_add`, the ticket-10 action target), back link.
//!   Unknown / hidden / other-store `id` → a 404 full page.
//! - `c=media` + `id`: the `AppResponse::Binary` image route — the
//!   bytes re-derived from the media row's `storage_key` (the
//!   deterministic generator, `core::models::shop::product_image` —
//!   the ticket-09 seam; no blob column, spec §5) under the row's
//!   `mime_type`; unknown `id` → the binary 404.
//! - any other `c`: a 404 full page on the storefront shell.
//!
//! Provenance: the store dimension is the shared
//! [`crate::framework::store_context`] (spec §3.1: `s=` absent or
//! unknown → the default store; the `theme_settings` lookup with the
//! `default` house fallback). The no-DB degrade follows spider7's
//! access-layer convention (every DB failure degrades to the no-DB
//! shape, never a 500).

use std::collections::HashSet;

use common::database::connection::Database;
use common::framework::language::Language;
use core::models::shop::product_image::product_image_bytes;
use core::models::shop::store::Store;
use core::models::shop::storefront_media::StorefrontMedia;

use crate::framework::i18n::t;
use crate::framework::page::{render_page, PageShell, Pre};
use crate::framework::request::AppRequest;
use crate::framework::response::AppResponse;
use crate::framework::store_context;
use crate::shop::catalog::{self, Listing};
use crate::shop::views;

/// The shop controller — dispatches `m=shop` requests on the `c`
/// controller.
pub struct ShopController;

impl ShopController {
    /// Route a request to the shop controller's action.
    pub fn dispatch(req: &AppRequest) -> AppResponse {
        let ctx = ShopEnv::new(req);
        match req.controller.as_deref() {
            // `c` absent or empty parses to `"home"` — the store home.
            Some("home") | None => home_page(ctx),
            Some("products") => products_page(ctx),
            Some("search") => search_page(ctx),
            Some("product") => product_page(ctx),
            Some("media") => media_route(ctx),
            Some(other) => unknown_controller(ctx, other),
        }
    }
}

/// The storefront's request env: the request's DB open (the no-DB
/// degrade — every DB failure lands here, never a 500), the `s=`
/// resolved store (spec §3.1: absent or unknown → the default store),
/// and the store's pinned theme key (the server-rendered `data-theme`,
/// spec §4.6; the `default` house fallback for a store without a
/// settings row).
pub(crate) struct ShopEnv<'a> {
    req: &'a AppRequest,
    db: Option<Database>,
    store: Option<Store>,
    theme: String,
}

impl<'a> ShopEnv<'a> {
    fn new(req: &'a AppRequest) -> Self {
        let mut db = store_context::open_db(&req.site_name);
        let store = db
            .as_mut()
            .and_then(|d| store_context::resolve_store(d, req.params.get("s").map(|s| s.as_str())));
        let theme = db
            .as_mut()
            .and_then(|d| store.as_ref().map(|s| store_context::theme_key(d, s)))
            .unwrap_or_else(|| store_context::DEFAULT_THEME.to_string());
        Self {
            req,
            db,
            store,
            theme,
        }
    }

    fn lang(&self) -> Language {
        self.req.lang
    }

    /// The header's current-context label (spec §4.5): the resolved
    /// store's name, the localized placeholder on the no-DB / no-store
    /// degrade (ticket 08's shape).
    fn store_label(&self) -> &str {
        self.store
            .as_ref()
            .map(|s| s.store_name.as_str())
            .unwrap_or_else(|| t(self.lang(), "Store", "ร้านค้า"))
    }

    fn render(&self, title: &str, content: Pre) -> String {
        render_page(
            self.lang(),
            title,
            self.req.session.as_ref(),
            &PageShell::Storefront {
                store_name: self.store_label(),
            },
            &self.theme,
            None,
            content,
        )
        .into_string()
    }

    /// The store's visible listings in `sort_order` (the home +
    /// `c=products` source); the no-DB / no-store degrade is the empty
    /// list (the screens' empty state).
    fn listings(&mut self) -> Vec<Listing> {
        match (&mut self.db, self.store.as_ref()) {
            (Some(db), Some(store)) => catalog::visible_listings(db, store.id).unwrap_or_default(),
            _ => Vec::new(),
        }
    }

    /// The store's search hit for `q` (the `c=search` source); the empty
    /// list on the no-DB / no-store degrade (the empty state).
    fn search_hits(&mut self, q: &str) -> Vec<Listing> {
        match (&mut self.db, self.store.as_ref()) {
            (Some(db), Some(store)) => {
                catalog::search_listings(db, store.id, q).unwrap_or_default()
            }
            _ => Vec::new(),
        }
    }

    /// One product's listing for the resolved store (the `c=product`
    /// source); `None` on the no-DB / no-store degrade or when the
    /// product is absent / hidden / other-store.
    fn listing_for(&mut self, product_id: i32) -> Option<Listing> {
        match (&mut self.db, self.store.as_ref()) {
            (Some(db), Some(store)) => catalog::listing_for_product(db, store.id, product_id)
                .ok()
                .flatten(),
            _ => None,
        }
    }
}

/// The request's `id` param when it parses to a positive integer (the
/// `c=product` / `c=media` addressing; a non-positive / malformed id is
/// the same as absent — the 404 arm).
fn positive_id(req: &AppRequest) -> Option<i32> {
    req.params
        .get("id")
        .and_then(|s| s.trim().parse::<i32>().ok())
        .filter(|i| *i > 0)
}

/// `c=home` (and the absent-`c` default): the store home (spec §3.1).
fn home_page(mut ctx: ShopEnv) -> AppResponse {
    let lang = ctx.lang();
    let listings = ctx.listings();
    // The page title: the resolved store's name, the same localized
    // placeholder the header's context slot degrades to.
    let title = ctx.store_label();
    AppResponse::html(ctx.render(title, views::home(lang, ctx.store.as_ref(), &listings)))
}

/// `c=products`: all visible products in `sort_order` (spec §3.1) — the
/// simple one-shot list at the census volume.
fn products_page(mut ctx: ShopEnv) -> AppResponse {
    let lang = ctx.lang();
    let listings = ctx.listings();
    AppResponse::html(ctx.render(
        t(lang, "Products", "สินค้า"),
        views::products(lang, ctx.store.as_ref(), &listings),
    ))
}

/// `c=search` + `q`: the store-scoped `LIKE` over name + description
/// (spec §3.1; the collation's case/diacritic-insensitive match,
/// research 01(d)) — reusing the products table fragment.
fn search_page(mut ctx: ShopEnv) -> AppResponse {
    let lang = ctx.lang();
    let q = ctx
        .req
        .params
        .get("q")
        .map(|s| s.as_str())
        .unwrap_or("")
        .to_string();
    let listings = ctx.search_hits(&q);
    AppResponse::html(ctx.render(
        t(lang, "Search", "ค้นหา"),
        views::search(lang, ctx.store.as_ref(), &q, &listings),
    ))
}

/// `c=product` + `id`: the product detail (spec §3.1). The `id` must
/// parse to a positive integer and be a visible listing of the resolved
/// store; otherwise the 404 full page (the "No such product." arm).
fn product_page(mut ctx: ShopEnv) -> AppResponse {
    let lang = ctx.lang();
    let id = positive_id(ctx.req);
    match id.and_then(|id| ctx.listing_for(id)) {
        Some(listing) => AppResponse::html(ctx.render(
            &listing.name,
            views::product_detail(lang, ctx.store.as_ref(), &listing),
        )),
        None => {
            eprintln!("myshop: shop: product {id:?} not found in the resolved store");
            AppResponse::html_status(
                404,
                ctx.render(
                    t(lang, "Not found", "ไม่พบ"),
                    views::product_missing(lang, ctx.store.as_ref()),
                ),
            )
        }
    }
}

/// `c=media` + `id`: the binary image route (spec §3.1 / §4.2): the
/// media row's bytes re-derived from its `storage_key` (the
/// deterministic generator — the stored `sha256` / `byte_size` pins
/// stay authoritative) under the row's `mime_type`; unknown `id` → the
/// binary 404. No session / store chrome: the `<img>` tag's plain
/// GET.
fn media_route(mut ctx: ShopEnv) -> AppResponse {
    let id = positive_id(ctx.req);
    let media = id.and_then(|id| {
        ctx.db.as_mut().and_then(|db| {
            StorefrontMedia::find(db, id, &HashSet::new())
                .ok()
                .flatten()
        })
    });
    match media {
        Some(media) => {
            AppResponse::binary(media.mime_type, product_image_bytes(&media.storage_key))
        }
        None => {
            eprintln!("myshop: shop: media {id:?} not found");
            AppResponse::binary_status(404, "text/plain", "Media not found")
        }
    }
}

/// An unknown `c` under the shop controller: a 404 full page on the
/// storefront shell (the store dimension still resolves — the 404 reads
/// in the store's theme).
fn unknown_controller(ctx: ShopEnv, controller: &str) -> AppResponse {
    let lang = ctx.lang();
    eprintln!("myshop: shop: unknown controller '{controller}'");
    let content = views::screen_missing(lang, ctx.store.as_ref());
    AppResponse::html_status(404, ctx.render(t(lang, "Not found", "ไม่พบ"), content))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The `c` dispatch on the no-DB degrade (the absent schema env
    /// override keeps the socket untouched): every read screen renders
    /// its degrade shape — home / products / search the 200 empty
    /// states, `c=product` the 404 page (no product resolves without a
    /// store), `c=media` the binary 404 (no media row), the unknown `c`
    /// the 404 page.
    #[test]
    fn the_c_dispatch_degrades_every_read_screen_without_the_db() {
        fn spawn(req_query: &str) -> AppRequest {
            AppRequest::from_env(
                vec![
                    ("QUERY_STRING".to_string(), req_query.to_string()),
                    ("HTTP_HOST".to_string(), "myshop".to_string()),
                    // The env override points at the absent schema: the
                    // no-DB degrade without touching the real socket.
                    (
                        "MYSHOP_DB_NAME".to_string(),
                        "myshop-port-test-no-db".to_string(),
                    ),
                ],
                "",
            )
        }
        fn status_of(resp: &AppResponse) -> u16 {
            match resp {
                AppResponse::Html { status, .. } | AppResponse::Binary { status, .. } => *status,
                AppResponse::Redirect { .. } => 302,
            }
        }
        assert_eq!(
            status_of(&ShopController::dispatch(&spawn("m=shop"))),
            200,
            "absent c → home"
        );
        assert_eq!(
            status_of(&ShopController::dispatch(&spawn("m=shop&c="))),
            200,
            "empty c → home"
        );
        assert_eq!(
            status_of(&ShopController::dispatch(&spawn("m=shop&c=products"))),
            200,
            "products degrade"
        );
        assert_eq!(
            status_of(&ShopController::dispatch(&spawn("m=shop&c=search&q=lamp"))),
            200,
            "search degrade"
        );
        assert_eq!(
            status_of(&ShopController::dispatch(&spawn("m=shop&c=product&id=1"))),
            404,
            "product: no store, no listing"
        );
        assert_eq!(
            status_of(&ShopController::dispatch(&spawn("m=shop&c=media&id=1"))),
            404,
            "media: no row"
        );
        assert_eq!(
            status_of(&ShopController::dispatch(&spawn("m=shop&c=media"))),
            404,
            "media: absent id"
        );
        assert_eq!(
            status_of(&ShopController::dispatch(&spawn("m=shop&c=media&id=abc"))),
            404,
            "media: malformed id"
        );
        assert_eq!(
            status_of(&ShopController::dispatch(&spawn("m=shop&c=nosuch"))),
            404,
            "unknown c → 404"
        );
    }

    /// The no-DB storefront shell: the `default` theme attribute + the
    /// localized placeholder store label, no theme select, no IIFE, and
    /// the home's empty state.
    #[test]
    fn the_no_db_storefront_shell_degrades_to_the_default_theme() {
        let req = AppRequest::from_env(
            vec![
                ("QUERY_STRING".to_string(), "m=shop&c=home".to_string()),
                ("HTTP_HOST".to_string(), "myshop".to_string()),
                (
                    "MYSHOP_DB_NAME".to_string(),
                    "myshop-port-no-db".to_string(),
                ),
            ],
            "",
        );
        let resp = ShopController::dispatch(&req);
        let AppResponse::Html { body, .. } = resp else {
            panic!("expected the Html arm: {resp:?}");
        };
        assert!(
            body.contains(r#"<html lang="en" data-theme="default">"#),
            "the no-DB degrade renders the default theme: {body}"
        );
        assert!(
            body.contains(r#"<div class="header-title">Store</div>"#),
            "the placeholder store label: {body}"
        );
        assert!(
            !body.contains("themeSelect") && !body.contains("localStorage"),
            "no theme select, no IIFE on the storefront: {body}"
        );
        assert!(
            body.contains("Products arrive here"),
            "the home's empty state: {body}"
        );
    }

    /// The no-DB `c=products` / `c=search` degrade: the products table
    /// region with its empty state, the search form wired to the bare
    /// CGI with the hidden routing fields (the research-03(b) GET-form
    /// shape).
    #[test]
    fn the_no_db_products_and_search_render_the_table_region_and_the_form() {
        for (query, marker) in [
            ("m=shop&c=products", "Products arrive here"),
            ("m=shop&c=search&q=lamp", "No products found"),
        ] {
            let req = AppRequest::from_env(
                vec![
                    ("QUERY_STRING".to_string(), query.to_string()),
                    ("HTTP_HOST".to_string(), "myshop".to_string()),
                    (
                        "MYSHOP_DB_NAME".to_string(),
                        "myshop-port-test-no-db".to_string(),
                    ),
                ],
                "",
            );
            let resp = ShopController::dispatch(&req);
            let AppResponse::Html { body, .. } = resp else {
                panic!("expected the Html arm: {resp:?}");
            };
            assert!(
                body.contains(r#"class="myshop-table""#),
                "the list-table region: {body}"
            );
            assert!(body.contains(marker), "{query} empty state: {body}");
        }
        let req = AppRequest::from_env(
            vec![
                (
                    "QUERY_STRING".to_string(),
                    "m=shop&c=search&q=lamp".to_string(),
                ),
                ("HTTP_HOST".to_string(), "myshop".to_string()),
                (
                    "MYSHOP_DB_NAME".to_string(),
                    "myshop-port-test-no-db".to_string(),
                ),
            ],
            "",
        );
        let resp = ShopController::dispatch(&req);
        let AppResponse::Html { body, .. } = resp else {
            panic!("expected the Html arm: {resp:?}");
        };
        assert!(
            body.contains(r##"action="myshop.cgi""##),
            "the GET form targets the bare CGI: {body}"
        );
        assert!(
            body.contains(r#"<input type="hidden" name="m" value="shop">"#)
                && body.contains(r#"<input type="hidden" name="c" value="search">"#),
            "the routing hidden fields: {body}"
        );
        assert!(
            body.contains(r#"name="q" type="text" value="lamp""#),
            "the query echoes into the form: {body}"
        );
    }
}
