//! The shop controller — the storefront's `c`/`a` dispatch
//! (myshop-port ticket 08 shell + ticket 09 read surface; spec §3.1).
//!
//! - `c=home` (and the absent/empty-`c` default): the store home — the
//!   themed banner (store name, business name, currency) + the two-tab
//!   bar (ticket myshop-ui 01): the `&tab=` param, `"all"` the store's
//!   full one-shot products table, absent / any other value the
//!   "Featured" first-8 launcher-card grid (the default — research
//!   01(e)'s Standard-theme home skeleton; the empty state when the
//!   store has no visible products, on either tab).
//! - `c=products`: retired (ticket myshop-ui 01) — a 302-forward to
//!   `c=home&tab=all` (the catalog now lives on the home's "All
//!   products" tab; old URLs forward, no "No such screen" 404).
//! - `c=search` + `q`: the store-scoped `LIKE` over name + description
//!   (research 01(d) case/diacritic semantics via the schema's
//!   default-`ci` collation), reusing the products table fragment.
//! - `c=product` + `id`: the detail — image (the `c=media` route URL
//!   resolved through `storefront_media`, spec §5 note / research 01(c)),
//!   name, description, price in the store's currency, the add-to-cart
//!   CTA (`c=cart&a=do_add`, the ticket-10 action target), back link.
//!   Unknown / hidden / other-store `id` → a 404 full page.
//! - `c=media` + `id`: the `AppResponse::Binary` image route —
//!   **disk-first** (product-media spec §2.4): the row's picture file
//!   under the media root (`MYSHOP_MEDIA_DIR` / `$HOME/myshop/media`,
//!   resolved via [`media_file_path`]) when it reads back, the bytes
//!   re-derived from the media row's `storage_key` (the deterministic
//!   generator, `core::models::shop::product_image` — the ticket-09
//!   seam; no blob column, spec §5) otherwise; under the row's
//!   `mime_type`; unknown `id` → the binary 404.
//! - `c=cart`: the cart page — the bag's lines resolved against the
//!   store catalog (image, name, unit price, the qty steppers, remove),
//!   the minor-unit subtotal in the store's currency, the checkout CTA
//!   (`c=checkout`, ticket 11), the empty state.
//! - `c=cart` + `a=do_add` / `a=do_remove`: the cart mutations,
//!   htmx-aware (ADR-0008): the `#cart-region` fragment for the hx
//!   wire, the classic 302 back to `c=cart` for no-JS — both carry the
//!   `Set-Cookie` session write-back (the guest session, spec §4.4).
//!   Validation: the product exists, is visible, belongs to the
//!   resolved store (unknown → flash, no line created); qty bounds
//!   1–99 (research 01(a)); lines are store-scoped in the session bag
//!   (`shop::cart`).
//! - `c=checkout`: the checkout form (name + email, the order preview's
//!   lines + total); empty cart → back to the store (302 to
//!   `c=products`).
//! - `c=checkout` + `a=do_place`: the validated placement (spec §3.1,
//!   research 01(b)): the current-catalog major→minor re-derivation +
//!   the `ST-` order number + the `orders` / `order_items` /
//!   `checkout_sessions` transaction (`shop::checkout`), the cart
//!   cleared, the 302 to `c=order` + `num`; a validation / placement
//!   failure flashes + re-renders the form card (htmx-aware,
//!   ADR-0008).
//! - `c=order` + `num`: the order confirmation / lookup (research
//!   01(f)) — authenticated by the unguessable `ST-` number alone
//!   (no store scoping), the page's store context is the order's own
//!   store; unknown `num` → the friendly 404.
//! - any other `c`: a 404 full page on the storefront shell.
//!
//! Provenance: the store dimension is the shared
//! [`crate::framework::store_context`] (spec §3.1: `s=` absent or
//! unknown → the default store; the `theme_settings` lookup with the
//! `default` house fallback). The no-DB degrade follows spider7's
//! access-layer convention (every DB failure degrades to the no-DB
//! shape, never a 500).

use std::collections::HashSet;

use chrono::Utc;
use common::database::connection::Database;
use common::framework::language::Language;
use core::models::shop::order::Order;
use core::models::shop::order_item::{order_item_table, ORDER_ID};
use core::models::shop::product_image::product_image_bytes;
use core::models::shop::store::Store;
use core::models::shop::storefront_media::StorefrontMedia;

use crate::framework::i18n::t;
use crate::framework::page::{render_page, PageShell, Pre};
use crate::framework::request::{media_file_path, AppRequest};
use crate::framework::response::AppResponse;
use crate::framework::session_bag;
use crate::framework::store_context;
use crate::shop::cart::{self, CartLine, ResolvedLine};
use crate::shop::catalog::{self, Listing};
use crate::shop::checkout;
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
            // `c=products` is absorbed into the home's "All products"
            // tab (ticket myshop-ui 01): old URLs 302-forward to the
            // catalog tab (no "No such screen" 404).
            Some("products") => {
                AppResponse::redirect(views::home_catalog_href(ctx.store.as_ref()), None)
            }
            Some("search") => search_page(ctx),
            Some("product") => product_page(ctx),
            Some("media") => media_route(ctx),
            Some("cart") => cart(ctx),
            Some("checkout") => checkout(ctx),
            Some("order") => order_page(ctx),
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
        // The storefront's rightmost header control (myshop-ui 03): the
        // "View Cart (N)" chip, spliced into `.header-controls` after the
        // language switcher (the new `header_trailing` slot).
        let trailing =
            views::cart_header_button(self.lang(), self.store.as_ref(), self.cart_count());
        render_page(
            self.lang(),
            title,
            self.req.session.as_ref(),
            &PageShell::Storefront {
                store_name: self.store_label(),
            },
            &self.theme,
            None,
            Some(trailing),
            content,
        )
        .into_string()
    }

    /// The store's visible listings in `sort_order` (the home's
    /// "Featured" first-8 grid + "All products" table source); the
    /// no-DB / no-store degrade is the empty list (the screens' empty
    /// state).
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

    /// Re-point the resolved-store context at another store (the
    /// `c=order` screen: the page's store context is the order's own
    /// store — research 01(f)) + re-resolve its pinned theme.
    fn use_store(&mut self, store: Store) {
        let theme = self
            .db
            .as_mut()
            .map(|d| store_context::theme_key(d, &store))
            .unwrap_or_else(|| store_context::DEFAULT_THEME.to_string());
        self.store = Some(store);
        self.theme = theme;
    }

    /// The request's bag lines for the resolved store (the `shop::cart`
    /// keying) — the empty bag on the no-DB / no-store degrade (the
    /// screens' empty state).
    fn bag(&mut self) -> Vec<CartLine> {
        self.store
            .as_ref()
            .map(|s| cart::load_lines(self.req, &s.store_slug))
            .unwrap_or_default()
    }

    /// The header "View Cart (N)" chip's total-quantity count (myshop-ui
    /// 03): the sum of `qty` over the resolved store's bag lines —
    /// **including** the unavailable / delisted lines (the count answers
    /// "how many items did you put in the cart," independent of current
    /// availability — the cart subtotal's resolvable-only rule does not
    /// apply here); `0` when the store is absent (the no-DB / no-store
    /// degrade). The bag read is cheap + a fresh per-request value under
    /// true-CGI.
    fn cart_count(&self) -> usize {
        match self.store.as_ref() {
            Some(store) => cart::load_lines(self.req, &store.store_slug)
                .iter()
                .map(|l| l.qty as usize)
                .sum(),
            None => 0,
        }
    }

    /// The checkout screens' empty-bag arm (spec §3.1: empty cart → back
    /// to the store): the 302 to the store-scoped home screen (the
    /// "Featured" default — ticket myshop-ui 01). `note` is the caller
    /// arm's eprintln diagnostic.
    fn empty_bag_back_to_store(&self, note: &str) -> AppResponse {
        eprintln!("myshop: shop: {note} → the store home screen");
        AppResponse::redirect(views::home_href(self.store.as_ref()), None)
    }

    /// The bag's lines resolved against the store catalog (the `c=cart`
    /// row source): one join-free `listing_for_product` round trip per
    /// line; the no-DB / no-store degrade is every line's unavailable
    /// shape.
    fn resolve_cart(&mut self, lines: &[CartLine]) -> Vec<ResolvedLine> {
        match (&mut self.db, self.store.as_ref()) {
            (Some(db), Some(store)) => cart::resolve_lines(db, store.id, lines),
            _ => lines
                .iter()
                .map(|line| ResolvedLine {
                    line: line.clone(),
                    listing: None,
                })
                .collect(),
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
/// The two-tab bar (ticket myshop-ui 01): the `&tab=` param — `"all"`
/// renders the store's full one-shot products table, absent / any other
/// value the "Featured" first-8 launcher-card grid (the default).
fn home_page(mut ctx: ShopEnv) -> AppResponse {
    let lang = ctx.lang();
    let listings = ctx.listings();
    let active = match ctx.req.params.get("tab").map(|s| s.as_str()) {
        Some("all") => views::HomeTab::All,
        _ => views::HomeTab::Featured,
    };
    // The page title: the resolved store's name, the same localized
    // placeholder the header's context slot degrades to.
    let title = ctx.store_label();
    AppResponse::html(ctx.render(
        title,
        views::home(lang, ctx.store.as_ref(), active, &listings),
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

/// `c=media` + `id`: the binary image route (spec §3.1 / §4.2,
/// product-media spec §2.4): **disk-first** — the row's picture file
/// (`media_file_path` resolves the `storage_key` to
/// `<media root>/<slug>/<file>`) when it reads back; the bytes
/// re-derived from the `storage_key` (the deterministic generator —
/// the stored `sha256` / `byte_size` pins stay authoritative) when the
/// file is absent, the media root unresolvable, or the key malformed
/// (the generated placeholder, exactly as before). Under the row's
/// `mime_type` either way; unknown `id` → the binary 404. The route
/// ignores `deleted_at`: product deletion keeps the file (the row
/// soft-deletes with it), so pinned URLs keep serving. No session /
/// store chrome: the `<img>` tag's plain GET.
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
            // The disk-first arm (product-media ticket 04): the row's
            // picture file under the request's media root when it
            // reads back; any miss (no root, malformed key, absent or
            // unreadable file) degrades to the generated placeholder —
            // the route never 500s on a media-read failure.
            let disk = ctx
                .req
                .media_root
                .as_deref()
                .and_then(|root| media_file_path(root, &media.storage_key))
                .and_then(|path| std::fs::read(path).ok());
            let bytes = disk.unwrap_or_else(|| product_image_bytes(&media.storage_key));
            AppResponse::binary(media.mime_type, bytes)
        }
        None => {
            eprintln!("myshop: shop: media {id:?} not found");
            AppResponse::binary_status(404, "text/plain", "Media not found")
        }
    }
}

/// `c=cart` (spec §3.1, ticket 10): the absent-`a` / unknown-`a` arm is
/// the cart page; `a=do_add` / `a=do_remove` are the cart mutations
/// (htmx-aware, ADR-0008).
fn cart(ctx: ShopEnv) -> AppResponse {
    match ctx.req.action.as_deref() {
        Some("do_add") => cart_action(ctx, true),
        Some("do_remove") => cart_action(ctx, false),
        _ => cart_page(ctx),
    }
}

/// The cart page: the bag's lines (store-scoped, `shop::cart`) resolved
/// against the catalog — the `#cart-region` fragment inside the page
/// skin; the session's flash rides the framework hook outside the
/// region. No-DB / no-store degrade: the empty state.
fn cart_page(mut ctx: ShopEnv) -> AppResponse {
    let lang = ctx.lang();
    let lines = ctx.bag();
    let resolved = ctx.resolve_cart(&lines);
    AppResponse::html(ctx.render(
        t(lang, "Cart", "ตะกร้า"),
        views::cart(lang, ctx.store.as_ref(), &resolved),
    ))
}

/// `c=cart` + `a=do_add` / `a=do_remove` (spec §3.1, research 01(a)):
/// the validated mutation of the resolved store's bag.
///
/// **`do_add`** (GET — the ticket-09 pinned product-page CTA, and POST —
/// the stepper): the product must resolve to a visible listing of the
/// resolved store; unknown → flash, no line created. Absent `qty`
/// upserts by increment (new line at 1, existing +1 capped at 99 — the
/// source's `addToCart`); a present `qty` clamps to 1–99 and upserts
/// (the stepper's set-to-target).
///
/// **`do_remove`** (POST — the stepper's down arm + the line's remove
/// control): the line is addressed by `id` alone (a remove never
/// validates the catalog — the bag is what stands). Absent `qty` (or
/// `qty ≤ 0`) drops the line; a positive `qty` clamps to 1–99 and sets
/// the line only if it is in the bag.
///
/// The lines live in the bag until an explicit `do_remove` (or
/// checkout clears the bag — ticket 11): a delisted line is **not**
/// pruned on write — it renders the row's "no longer available" shape
/// on reads and stays out of the minor-unit totals, nothing else.
///
/// Both arms save the store's key back to the session bag (creating the
/// guest session on a first write — spec §4.4: the session carries the
/// cart) + the optional flash, and answer per the wire:
/// - **htmx** (`HX-Request: true`): 200 + `Set-Cookie` + the
///   `#cart-region` fragment (the in-place swap, ADR-0008);
/// - **classic**: 302 back to `c=cart` (store-scoped) + `Set-Cookie`.
fn cart_action(mut ctx: ShopEnv, is_add: bool) -> AppResponse {
    let lang = ctx.lang();
    let slug = ctx
        .store
        .as_ref()
        .map(|s| s.store_slug.clone())
        .unwrap_or_default();
    let id = positive_id(ctx.req);
    let qty_param = ctx
        .req
        .params
        .get("qty")
        .and_then(|s| s.trim().parse::<i32>().ok());

    let unavailable = t(
        lang,
        "That product is no longer available.",
        "สินค้านี้ไม่พร้อมจำหน่ายแล้ว",
    );

    let mut flash: Option<&str> = None;
    let mut lines = ctx.bag();

    if let Some(pid) = id {
        if is_add {
            // The validation arm: exists, visible, belongs to the
            // resolved store (the join-free ticket-09 catalog seam).
            match ctx.listing_for(pid) {
                Some(_listing) => match qty_param {
                    None => cart::add_one(&mut lines, pid),
                    Some(q) => cart::set_qty(&mut lines, pid, q),
                },
                None => flash = Some(unavailable),
            }
        } else {
            match qty_param {
                Some(q) if q > 0 => cart::set_qty_if_present(&mut lines, pid, q),
                // Absent `qty`, or a clamped-to-0 target (≤ 0): the line
                // drops; an absent id is a silent no-op.
                _ => cart::remove_line(&mut lines, pid),
            }
        }
    } else if is_add {
        // An absent / malformed `id` on `do_add` is the unknown-product
        // arm: the flash, no line.
        flash = Some(unavailable);
    }

    let session_id = if ctx.store.is_some() {
        cart::save_cart(ctx.req, &slug, &lines, flash)
    } else {
        // No resolved store: no slug to key the bag under — the flash
        // (if any) still rides back to the redirected page.
        cart::save_flash(ctx.req, flash)
    };
    let cookie = session_bag::session_cookie(&session_id);

    if ctx.req.hx_request {
        let resolved = ctx.resolve_cart(&lines);
        let body = views::cart_region(lang, ctx.store.as_ref(), flash, &resolved).into_string();
        AppResponse::html_hx(body, Some(cookie), None)
    } else {
        AppResponse::redirect(views::cart_href(ctx.store.as_ref()), Some(cookie))
    }
}

/// `c=checkout` (spec §3.1, ticket 11): the absent-`a` / unknown-`a`
/// arm is the checkout page; `a=do_place` is the order placement.
fn checkout(ctx: ShopEnv) -> AppResponse {
    match ctx.req.action.as_deref() {
        Some("do_place") => place_order_action(ctx),
        _ => checkout_page(ctx),
    }
}

/// The checkout page (spec §3.1): the name/email form (the
/// `#checkout-region` htmx swap target — ticket 11's `do_place`
/// validation failure) + the order preview (the bag's lines at their
/// current catalog prices, the minor-unit total). **Empty cart → back
/// to the store** (the products screen, store-scoped; the no-DB /
/// no-store degrade takes the same arm — there is no bag without a
/// resolved store).
fn checkout_page(mut ctx: ShopEnv) -> AppResponse {
    let lang = ctx.lang();
    let lines = ctx.bag();
    if lines.is_empty() {
        return ctx.empty_bag_back_to_store("checkout with the empty cart");
    }
    let resolved = ctx.resolve_cart(&lines);
    AppResponse::html(ctx.render(
        t(lang, "Checkout", "ชำระเงิน"),
        views::checkout(lang, ctx.store.as_ref(), "", "", &resolved),
    ))
}

/// `c=checkout` + `a=do_place` (spec §3.1, ticket 11, research
/// 01(b)): the validated placement of the resolved store's cart.
///
/// **Validation** (the form's name + email — no auth / no payment,
/// spec §3.3): name non-empty; email non-empty + the shape check
/// ([`checkout::valid_email_shape`]). A failure keeps the cart, lands
/// the error in the framework flash, and re-renders the form card —
/// htmx-aware (ADR-0008): the `#checkout-region` fragment (the one-shot
/// error flash in the region + the re-prefilled values) on the htmx
/// wire, the classic 302 back to `c=checkout` (the flash rides the
/// full-page hook) otherwise; both carry the `Set-Cookie` write-back
/// (the flash save).
///
/// **Placement**: one transaction across `orders` + `order_items` +
/// `checkout_sessions` ([`checkout::place_order`] — the current-catalog
/// major→minor re-derivation, the fresh `ST-` number, spec §9.12's
/// statuses, the `'manual'` checkout session), then the cart is
/// cleared (the bag key rewritten to `""` — ticket 10's clear seam)
/// and the response navigates to `c=order` + `num` with the `Set-
/// Cookie` write-back — classic 302 / htmx 200 + `HX-Redirect`
/// (ADR-0008, the office `success` seam's shape — the bare-302
/// htmx arm's nested-document swap is the ticket-15 e2e fix). A
/// placement failure (the amounts out of the i32 pipeline / the
/// transaction error) flashes + re-renders like a validation
/// failure — the cart stands.
fn place_order_action(mut ctx: ShopEnv) -> AppResponse {
    let lang = ctx.lang();
    let slug = ctx
        .store
        .as_ref()
        .map(|s| s.store_slug.clone())
        .unwrap_or_default();
    let lines = ctx.bag();
    if lines.is_empty() {
        return ctx.empty_bag_back_to_store("do_place with the empty cart");
    }
    let resolved = ctx.resolve_cart(&lines);
    let name = ctx
        .req
        .params
        .get("name")
        .map(|s| s.trim().to_string())
        .unwrap_or_default();
    let email = ctx
        .req
        .params
        .get("email")
        .map(|s| s.trim().to_string())
        .unwrap_or_default();

    let mut errors: Vec<&str> = Vec::new();
    if name.is_empty() {
        errors.push(t(lang, "Please enter your name.", "กรุณากรอกชื่อของคุณ"));
    }
    if email.is_empty() {
        errors.push(t(
            lang,
            "Please enter your email address.",
            "กรุณากรอกอีเมลของคุณ",
        ));
    } else if !checkout::valid_email_shape(&email) {
        errors.push(t(
            lang,
            "Please enter a valid email address.",
            "กรุณากรอกอีเมลที่ถูกต้อง",
        ));
    }

    if errors.is_empty() {
        if let (Some(db), Some(store)) = (&mut ctx.db, ctx.store.as_ref()) {
            match checkout::place_order(
                db,
                store,
                &resolved,
                &name,
                &email,
                Utc::now().naive_local(),
            ) {
                Ok(number) => {
                    let session_id = cart::save_cart(ctx.req, &slug, &[], None);
                    let cookie = session_bag::session_cookie(&session_id);
                    let target = views::order_href(&number, ctx.store.as_ref());
                    // Htmx-aware navigation (ADR-0008, the office
                    // `success` seam's shape): the htmx wire answers
                    // 200 + Set-Cookie + HX-Redirect on the empty body
                    // — htmx navigates the whole page to the order
                    // location. A bare 302 over the htmx wire would be
                    // followed and its full order document swapped
                    // into `#checkout-region` (the nested-document DOM
                    // anomaly the ticket-15 e2e exposed).
                    return if ctx.req.hx_request {
                        AppResponse::html_hx("", Some(cookie), Some(target))
                    } else {
                        AppResponse::redirect(target, Some(cookie))
                    };
                }
                Err(checkout::PlaceError::AmountTooLarge) => {
                    eprintln!("myshop: shop: the cart's amounts are out of the i32 pipeline");
                }
                Err(checkout::PlaceError::Db(e)) => {
                    eprintln!("myshop: shop: the order placement rolled back: {}", e.msg);
                }
            }
        }
    }
    // The failure arm: the flash + the form card re-render,
    // htmx-aware (the fragment carries the one-shot error + the
    // re-prefilled values; the classic 302's flash rides the full-page
    // hook). The cart stands — the save rewrites it unchanged.
    let msg: String = if errors.is_empty() {
        t(
            lang,
            "Your order could not be placed. Please try again.",
            "ไม่สามารถสร้างคำสั่งซื้อได้ กรุณาลองใหม่อีกครั้ง",
        )
        .to_string()
    } else {
        errors.join(" ")
    };
    let session_id = cart::save_cart(ctx.req, &slug, &lines, Some(&msg));
    let cookie = session_bag::session_cookie(&session_id);
    if ctx.req.hx_request {
        let body = views::checkout_region(lang, ctx.store.as_ref(), Some(&msg), &name, &email)
            .into_string();
        AppResponse::html_hx(body, Some(cookie), None)
    } else {
        AppResponse::redirect(views::checkout_href(ctx.store.as_ref()), Some(cookie))
    }
}

/// `c=order` + `num` (spec §3.1, ticket 11, research 01(f)): the order
/// confirmation / lookup. **The lookup authenticates by the unguessable
/// `ST-` order number alone** (no store scoping — the `s=` param is
/// inert on this screen), so a shared order link resolves on any
/// store's storefront; **the page's store context is the order's own
/// store** (the controller re-resolves the store + the pinned theme
/// off the order's `store_id`). Unknown / absent `num` → the friendly
/// 404 ("Order not found.", no order leakage).
fn order_page(mut ctx: ShopEnv) -> AppResponse {
    let lang = ctx.lang();
    let num = ctx
        .req
        .params
        .get("num")
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_default();
    let order = if num.is_empty() {
        None
    } else {
        ctx.db.as_mut().and_then(|db| {
            Order::find_by_number(db, &num, &HashSet::new())
                .ok()
                .flatten()
        })
    };
    let Some(order) = order else {
        eprintln!("myshop: shop: order '{num}' not found");
        return AppResponse::html_status(
            404,
            ctx.render(
                t(lang, "Not found", "ไม่พบ"),
                views::order_missing(lang, ctx.store.as_ref()),
            ),
        );
    };
    // The order's own store becomes the page context (the theme + the
    // header label + the store-scoped links all follow it).
    if let Some(db) = &mut ctx.db {
        if let Ok(Some(store)) = Store::find(db, order.store_id, &HashSet::new()) {
            ctx.use_store(store);
        }
    }
    let items = ctx
        .db
        .as_mut()
        .map(|db| {
            order_item_table()
                .find_by(db, ORDER_ID, order.id, None, Some("id"), &HashSet::new())
                .unwrap_or_default()
        })
        .unwrap_or_default();
    AppResponse::html(ctx.render(
        &order.order_number,
        views::order(lang, ctx.store.as_ref(), &order, &items),
    ))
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

    /// The no-DB degrade tests' process-env override (the spider7
    /// `bank::open` shape: `store_context::open_db` reads the *process*
    /// `MYSHOP_DB_NAME` env, not the request's env map) — the absent
    /// schema the tests' request envs name, so a DB-opening degrade test
    /// does not depend on whether the production `myshop` carries the
    /// census (ticket 15 seeds it). The guard's `Drop` unsets the env
    /// even on a mid-test panic.
    struct NoDbEnv;
    impl NoDbEnv {
        fn new() -> Self {
            std::env::set_var(
                core::coreutils::myshop_site::PRODUCTION_DB_NAME_ENV,
                "myshop-port-test-no-db",
            );
            Self
        }
    }
    impl Drop for NoDbEnv {
        fn drop(&mut self) {
            std::env::remove_var(core::coreutils::myshop_site::PRODUCTION_DB_NAME_ENV);
        }
    }

    /// The `c` dispatch on the no-DB degrade (the absent schema env
    /// override keeps the socket untouched): every read screen renders
    /// its degrade shape — home / products / search the 200 empty
    /// states, `c=product` the 404 page (no product resolves without a
    /// store), `c=media` the binary 404 (no media row), the unknown `c`
    /// the 404 page.
    #[test]
    fn the_c_dispatch_degrades_every_read_screen_without_the_db() {
        let _no_db = NoDbEnv::new();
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
            302,
            "products → the home's All tab (the 302-forward)"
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
        // The ticket-11 arms on the no-DB degrade: the checkout page's
        // empty-cart arm is the 302 back to the store (no store → the
        // bare products screen), and `c=order` is the 404 (no rows
        // resolve without the DB).
        assert_eq!(
            status_of(&ShopController::dispatch(&spawn("m=shop&c=checkout"))),
            302,
            "checkout: empty cart → the store home"
        );
        assert_eq!(
            status_of(&ShopController::dispatch(&spawn(
                "m=shop&c=checkout&a=do_place"
            ))),
            302,
            "do_place: empty cart → the store home"
        );
        assert_eq!(
            status_of(&ShopController::dispatch(&spawn(
                "m=shop&c=order&num=ST-0123456789AB"
            ))),
            404,
            "order: no rows without the DB"
        );
        assert_eq!(
            status_of(&ShopController::dispatch(&spawn("m=shop&c=order"))),
            404,
            "order: absent num → the 404"
        );
        assert_eq!(
            status_of(&ShopController::dispatch(&spawn("m=shop&c=nosuch"))),
            404,
            "unknown c → 404"
        );
    }

    /// The no-DB `c=cart` arms: the page degrades to the 200 empty state
    /// (the region + the empty message, no lines), and `do_add` answers
    /// the classic 302 + the `mshop` guest-session `Set-Cookie` (the
    /// store is unresolved — the `Location` carries no `s=`; the flash
    /// rides the session back to the redirected page).
    #[test]
    fn the_no_db_cart_degrades_the_page_and_the_action_shapes() {
        let _no_db = NoDbEnv::new();
        let dir =
            std::env::temp_dir().join(format!("myshop_ctrl_cart_no_db_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dir = dir.to_str().unwrap().to_string();

        fn spawn(req_query: &str, sessions_dir: &str) -> AppRequest {
            AppRequest::from_env(
                vec![
                    ("QUERY_STRING".to_string(), req_query.to_string()),
                    ("HTTP_HOST".to_string(), "myshop".to_string()),
                    (
                        "MYSHOP_DB_NAME".to_string(),
                        "myshop-port-test-no-db".to_string(),
                    ),
                    ("MYSHOP_SESSIONS_DIR".to_string(), sessions_dir.to_string()),
                ],
                "",
            )
        }
        // The page: the 200 empty state.
        let resp = ShopController::dispatch(&spawn("m=shop&c=cart", &dir));
        let AppResponse::Html { status, body, .. } = resp else {
            panic!("expected the Html arm: {resp:?}");
        };
        assert_eq!(status, 200, "the no-DB cart page is a 200");
        assert!(
            body.contains(r#"id="cart-region""#) && body.contains("Your cart is empty"),
            "the empty-state region: {body}"
        );
        // The action: the classic 302 (no `s=` — no resolved store) +
        // the guest session's `Set-Cookie`.
        let resp = ShopController::dispatch(&spawn("m=shop&c=cart&a=do_add&id=1", &dir));
        let AppResponse::Redirect { url, set_cookie } = resp else {
            panic!("expected the Redirect arm: {resp:?}");
        };
        assert_eq!(url, "?m=shop&c=cart", "the no-store cart target");
        let cookie = set_cookie.expect("the session write-back rides the cookie");
        assert!(
            cookie.starts_with("mshop=")
                && cookie.ends_with("; Path=/; HttpOnly")
                && cookie.len() > "mshop=; Path=/; HttpOnly".len(),
            "the mshop guest-session cookie: {cookie}"
        );
        // The htmx arm of the same action: the 200 fragment, no redirect.
        let mut req = spawn("m=shop&c=cart&a=do_add&id=1", &dir);
        req.hx_request = true;
        let resp = ShopController::dispatch(&req);
        let AppResponse::Html {
            status,
            body,
            set_cookie,
            hx_redirect,
        } = resp
        else {
            panic!("expected the Html arm: {resp:?}");
        };
        assert_eq!(status, 200);
        assert!(set_cookie.is_some(), "the fragment carries the cookie");
        assert!(hx_redirect.is_none(), "no navigation on the in-place swap");
        assert!(
            body.starts_with(r#"<div id="cart-region">"#),
            "the fragment is the cart region alone: {body}"
        );
        assert!(
            body.contains("That product is no longer available."),
            "the unknown-product flash in the fragment: {body}"
        );
    }

    /// The no-DB storefront shell: the `default` theme attribute + the
    /// localized placeholder store label, no theme select, no IIFE, and
    /// the home's empty state.
    #[test]
    fn the_no_db_storefront_shell_degrades_to_the_default_theme() {
        let _no_db = NoDbEnv::new();
        let req = AppRequest::from_env(
            vec![
                ("QUERY_STRING".to_string(), "m=shop&c=home".to_string()),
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

    /// The no-DB `c=search` / `c=home&tab=all` degrade (ticket myshop-ui
    /// 01): the search renders the products table region with its
    /// "No products found" empty state + the form wired to the bare CGI
    /// with the hidden routing fields (the research-03(b) GET-form
    /// shape); the home's "All products" tab with no products degrades to
    /// the banner + the "Products arrive here" empty state (no tab bar,
    /// no table — the same shape as the "Featured" default).
    #[test]
    fn the_no_db_search_and_home_all_tab_degrade_the_table_and_the_empty_state() {
        let _no_db = NoDbEnv::new();
        fn spawn(req_query: &str) -> AppRequest {
            AppRequest::from_env(
                vec![
                    ("QUERY_STRING".to_string(), req_query.to_string()),
                    ("HTTP_HOST".to_string(), "myshop".to_string()),
                    (
                        "MYSHOP_DB_NAME".to_string(),
                        "myshop-port-test-no-db".to_string(),
                    ),
                ],
                "",
            )
        }
        // `c=search` (no products): the list-table region + the miss
        // empty state + the search form (the research-03(b) GET shape:
        // the bare CGI action + the hidden routing fields + the echoed
        // query).
        let resp = ShopController::dispatch(&spawn("m=shop&c=search&q=lamp"));
        let AppResponse::Html { body, .. } = resp else {
            panic!("expected the Html arm: {resp:?}");
        };
        assert!(
            body.contains(r#"class="myshop-table""#),
            "the list-table region: {body}"
        );
        assert!(
            body.contains("No products found"),
            "the search miss empty state: {body}"
        );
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
        // `c=home&tab=all` (no products): the banner + the "Products
        // arrive here" empty state — no tab bar, no table.
        let resp = ShopController::dispatch(&spawn("m=shop&c=home&tab=all"));
        let AppResponse::Html { body, .. } = resp else {
            panic!("expected the Html arm: {resp:?}");
        };
        assert!(
            body.contains("Products arrive here"),
            "the All tab degrades to the empty state: {body}"
        );
        assert!(
            !body.contains("shop-tabs") && !body.contains("myshop-table"),
            "no tab bar, no table without products: {body}"
        );
    }
}
