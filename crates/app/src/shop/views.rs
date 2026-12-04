//! The storefront's view fragments (myshop-port ticket 09, spec §3.1).
//!
//! Every label is an inline en/th pair through the framework [`t`]
//! helper (spec §4.5). The fragments render from the kept component set
//! (spec §4.7): `.card`, `.btn-primary` / `.btn-ghost`, `.field`, the
//! `myshop-table*` list-table region, and the launcher-card grid
//! (`.module-group` / `.cards` / `.module-card`) — the page-scoped skin
//! (`.shop-banner`, `.shop-empty`, …) is the token-only block in
//! `static/css/myshop.css` (the storefront screens' section).
//!
//! The ticket-10 cart fragments (`cart` / `cart_region` / `cart_line`)
//! carry the `#cart-region` htmx swap target (ADR-0008): the full page
//! renders the region inside `.shop-cart`, the `do_add` / `do_remove`
//! htmx responses return the region alone.
//!
//! The ticket-11 checkout fragments (`checkout` / `checkout_region`)
//! carry the `#checkout-region` htmx swap target the same way: the full
//! page renders the form card inside `.shop-checkout`, the `do_place`
//! validation-failure htmx response returns the region alone (the
//! one-shot flash in the region + the form's re-prefilled values). The
//! order-lookup screen (`order` / `order_missing`) reuses the cart
//! table / total skin for its itemized lines.
//!
//! **Store scoping on the wire**: every inter-page link carries the
//! resolved store's `&s=<slug>` (spec §3.1), so navigation on a
//! non-default store never falls back to the default store.

use common::framework::language::Language;
use core::models::shop::order::Order;
use core::models::shop::order_item::OrderItem;
use core::models::shop::price::minor_to_major;
use core::models::shop::store::Store;
use maud::html;

use crate::framework::dynamic_table::BARE_CGI;
use crate::framework::i18n::t;
use crate::framework::page::Pre;
use crate::framework::store_context::{s_param, slug_of};
use crate::shop::cart::{self, ResolvedLine};
use crate::shop::catalog::Listing;
use crate::shop::format::fmt_price;

/// The featured grid's cap (research 01(e): the source's Standard themes
/// show the first 8 products; at the census volume every product carries
/// a photo, so the source's photo-first ordering is this same first-8
/// slice of the `sort_order` listing).
pub const FEATURED_COUNT: usize = 8;

/// The store home's two tabs (ticket myshop-ui 01): `Featured` is the
/// default (the first-8 launcher-card grid), `All` is the store's full
/// one-shot products table (the retired `c=products` surface, now
/// `c=home&tab=all`). The controller's `&tab=` param: absent / unknown
/// → `Featured`, `"all"` → `All`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HomeTab {
    Featured,
    All,
}

fn currency_of(store: Option<&Store>) -> &str {
    store.map(|s| s.currency.as_str()).unwrap_or("USD")
}

pub(crate) fn product_href(product_id: i32, store: Option<&Store>) -> String {
    format!(
        "?m=shop&c=product&id={product_id}{}",
        s_param(slug_of(store))
    )
}

pub(crate) fn home_href(store: Option<&Store>) -> String {
    format!("?m=shop&c=home{}", s_param(slug_of(store)))
}

/// The home's "All products" tab target (ticket myshop-ui 01): `c=home`
/// with `&tab=all` — the retired `c=products` screen now lives here (the
/// 302-forward target and the "Back to products" links). The bare
/// `home_href` stays the "Featured" default (the tab bar's other arm and
/// the "Continue shopping" links).
pub(crate) fn home_catalog_href(store: Option<&Store>) -> String {
    format!("?m=shop&c=home&tab=all{}", s_param(slug_of(store)))
}

pub(crate) fn media_href(media_id: i32) -> String {
    format!("?m=shop&c=media&id={media_id}")
}

pub(crate) fn cart_href(store: Option<&Store>) -> String {
    format!("?m=shop&c=cart{}", s_param(slug_of(store)))
}

/// The storefront header's "View Cart (N)" chip (myshop-ui 03): a compact
/// bordered link to the store-scoped cart (`fa-cart-shopping` mark + the
/// label + the total-quantity count in parentheses, the count riding the
/// label's muted color — no separate badge / accent). `count` is the
/// total-quantity value the caller computes (the `cart_count` seam — the
/// "includes delisted lines" rule lives there); an empty bag is `(0)`.
pub fn cart_header_button(lang: Language, store: Option<&Store>, count: usize) -> Pre {
    html! {
        a class="cart-chip"
           href=(maud::PreEscaped(cart_href(store))) {
            i class="fa-solid fa-cart-shopping" {};
            (format!("{} ({count})", t(lang, "View Cart", "ดูตะกร้า")))
        }
    }
}

/// The checkout CTA's target (spec §3.1's `c=checkout` — ticket 11): the
/// store-scoped cart's next step.
pub(crate) fn checkout_href(store: Option<&Store>) -> String {
    format!("?m=shop&c=checkout{}", s_param(slug_of(store)))
}

/// The order confirmation / lookup target (spec §3.1's `c=order` +
/// `num`, ticket 11): the store-scoped order number. The lookup itself
/// ignores `s=` (authenticated by the unguessable `ST-` key alone —
/// research 01(f)); the `s=` is the page's default-store context before
/// the order's own store re-resolves it.
pub(crate) fn order_href(number: &str, store: Option<&Store>) -> String {
    format!("?m=shop&c=order&num={number}{}", s_param(slug_of(store)))
}

/// The cart mutation's action URL (the ticket-10 `a=` convention, the
/// same param surface the pinned product-page `do_add` CTA carries):
/// `?m=shop&c=cart&a=<do_add|do_remove>&id=<pid>` + the optional
/// `&qty=<n>` (the stepper's set-to-target) + the store.
pub(crate) fn cart_action_url(
    action: &str,
    product_id: i32,
    qty: Option<i32>,
    store: Option<&Store>,
) -> String {
    let mut url = format!("?m=shop&c=cart&a={action}&id={product_id}");
    if let Some(q) = qty {
        url.push_str(&format!("&qty={q}"));
    }
    url.push_str(&s_param(slug_of(store)));
    url
}

/// The add-to-cart CTA target (spec §3.1: `c=cart` + `do_add`, the
/// ticket-10 action) — the classic wire is a GET link carrying the
/// product id + the store; the ticket-10 handler reads the same params
/// (query + body merge) in both the classic and the htmx shapes.
pub(crate) fn add_to_cart_href(product_id: i32, store: Option<&Store>) -> String {
    format!(
        "?m=shop&c=cart&a=do_add&id={product_id}{}",
        s_param(slug_of(store))
    )
}

/// The listing's product image (the `c=media` URL resolved through
/// `storefront_media`, spec §5 note / research 01(c), the media row's
/// pixel dimensions as the `<img>` attributes). A `Pre`, so a listing
/// without a resolvable media row renders nothing where the image would
/// be — the card / detail just stands without it.
fn product_image(l: &Listing) -> Pre {
    html! {
        @if let (Some(mid), Some(w), Some(h)) = (l.media_id, l.media_width, l.media_height) {
            img src=(maud::PreEscaped(media_href(mid)))
                width=(w) height=(h) alt=(l.name.as_str()) {}
        }
    }
}

/// `c=home` (spec §3.1, ticket myshop-ui 01): the themed store banner
/// (name, business name, currency) + the two-tab bar ("Featured" |
/// "All products", server-side — a full-page request per tab, no htmx /
/// client JS this ticket). `Featured` (the default — absent / unknown
/// `&tab=`) is the first-8 launcher-card grid (`FEATURED_COUNT`); the
/// inner "Featured" `h2` is dropped in favor of the tab bar. `All` is
/// the store's full one-shot `myshop-table` products list (`sort_order`)
/// — the fragment the retired `c=products` page rendered, the same
/// "Products arrive here" empty message as that page / `c=search`. The
/// tab bar renders only when the store has products; an empty store
/// shows the banner + the "Products arrive here" empty state (no tab
/// bar) on either tab. The no-DB / no-catalog degrade: the empty state
/// (research 01(e)).
pub fn home(lang: Language, store: Option<&Store>, active: HomeTab, listings: &[Listing]) -> Pre {
    let currency = currency_of(store);
    let name = store
        .map(|s| s.store_name.as_str())
        .unwrap_or_else(|| t(lang, "Store", "ร้านค้า"));
    let featured = &listings[..listings.len().min(FEATURED_COUNT)];
    html! {
        div class="shop-home" {
            div class="card shop-banner" {
                h1 { (name) }
                @if let Some(s) = store {
                    p { (s.business_name.as_str()) }
                    @if !s.tagline.is_empty() {
                        div class="shop-tagline" { (s.tagline.as_str()) }
                    }
                }
            }
            @if listings.is_empty() {
                div class="card shop-empty" {
                    (t(lang, "Products arrive here", "สินค้าจะปรากฏที่นี่"))
                }
            } @else {
                div class="shop-tabs" {
                    a class=(if active == HomeTab::Featured { "shop-tab shop-tab-active" } else { "shop-tab" })
                       href=(maud::PreEscaped(home_href(store))) {
                        (t(lang, "Featured", "สินค้าเด่น"))
                    }
                    a class=(if active == HomeTab::All { "shop-tab shop-tab-active" } else { "shop-tab" })
                       href=(maud::PreEscaped(home_catalog_href(store))) {
                        (t(lang, "All products", "สินค้าทั้งหมด"))
                    }
                }
                @match active {
                    HomeTab::Featured => {
                        div class="module-group" {
                            div class="cards" {
                                @for l in featured {
                                    a class="card module-card"
                                       href=(maud::PreEscaped(product_href(l.product_id, store))) {
                                        (product_image(l))
                                        div class="module-label" { (l.name.clone()) }
                                        div class="shop-card-price" { (fmt_price(l.price, currency)) }
                                    }
                                }
                            }
                        }
                    }
                    HomeTab::All => {
                        (product_table(
                            lang,
                            store,
                            listings,
                            t(lang, "Products arrive here", "สินค้าจะปรากฏที่นี่"),
                        ))
                    }
                }
            }
        }
    }
}

/// `c=search` (spec §3.1): the store-scoped `LIKE` results — the
/// products table under the search form (the research-03(b) GET-form
/// shape: the bare CGI action, the routing in hidden `m`/`c` fields, the
/// store preserved in a hidden `s`). An absent/empty `q` is the full
/// listing (the source's `find("")` = everything).
pub fn search(lang: Language, store: Option<&Store>, q: &str, listings: &[Listing]) -> Pre {
    let slug = slug_of(store);
    let no_results = t(lang, "No products found", "ไม่พบสินค้า");
    html! {
        div class="shop-search" {
            form method="get" action=(maud::PreEscaped(BARE_CGI)) {
                input type="hidden" name="m" value="shop" {}
                input type="hidden" name="c" value="search" {}
                @if !slug.is_empty() {
                    input type="hidden" name="s" value=(slug.to_string()) {}
                }
                div class="field" {
                    label class="lbl" for="q" {
                        (t(lang, "Search products", "ค้นหาสินค้า"))
                    }
                    input id="q" class="field" name="q" type="text"
                           value=(q.to_string())
                           placeholder=(t(lang, "Search the catalog…", "ค้นหาคาทาโลจ…")) {}
                }
                button class="btn-primary" type="submit" {
                    (t(lang, "Search", "ค้นหา"))
                }
            }
            (product_table(lang, store, listings, no_results))
        }
    }
}

/// `c=product` (spec §3.1): the detail — the image (the `c=media` route
/// URL resolved through `storefront_media`, spec §5 note / research
/// 01(c)), the name, the description, the price in the store's currency,
/// the add-to-cart CTA (the ticket-10 `do_add` target), and the back
/// link.
pub fn product_detail(lang: Language, store: Option<&Store>, l: &Listing) -> Pre {
    let currency = currency_of(store);
    html! {
        div class="shop-product" {
            div class="card shop-product-detail" {
                (product_image(l))
                h1 { (l.name.clone()) }
                @if !l.description.is_empty() {
                    p class="shop-product-desc" { (l.description.clone()) }
                }
                div class="shop-product-price" { (fmt_price(l.price, currency)) }
                div class="shop-product-actions" {
                    a class="btn-primary"
                       href=(maud::PreEscaped(add_to_cart_href(l.product_id, store))) {
                        i class="fa-solid fa-cart-plus" {};
                        (t(lang, "Add to cart", "เพิ่มลงตะกร้า"))
                    }
                    a class="btn-ghost" href=(maud::PreEscaped(home_catalog_href(store))) {
                        (t(lang, "Back to products", "กลับหน้าสินค้าทั้งหมด"))
                    }
                }
            }
        }
    }
}

/// `c=cart` (spec §3.1, ticket 10): the page skin around the
/// `#cart-region` — the region is the htmx swap target (ADR-0008); the
/// full-page render's flash rides the framework hook **outside** the
/// region (`render_page`), so this passes no flash of its own.
pub fn cart(lang: Language, store: Option<&Store>, resolved: &[ResolvedLine]) -> Pre {
    html! {
        div class="shop-cart" {
            (cart_region(lang, store, None, resolved))
        }
    }
}

/// The `#cart-region` fragment: the lines (image, name, unit price, the
/// qty steppers, remove), the minor-unit total in the store's currency,
/// the checkout CTA, or the empty state. The `do_add` / `do_remove`
/// htmx responses return exactly this fragment (the in-place
/// `outerHTML` swap; the fragment's own flash arm is the mutation's
/// feedback on that wire — the full page's hook already shows the
/// flash on the classic 302).
pub fn cart_region(
    lang: Language,
    store: Option<&Store>,
    flash: Option<&str>,
    resolved: &[ResolvedLine],
) -> Pre {
    let currency = currency_of(store);
    html! {
        div id="cart-region" {
            @if let Some(f) = flash {
                div class="flash-message" { (f.to_string()) }
            }
            @if resolved.is_empty() {
                (cart_empty(lang, store))
            } @else {
                div class="card" {
                    table class="cart-table" {
                        thead {
                            tr {
                                th { (t(lang, "Product", "สินค้า")) }
                                th class="num" { (t(lang, "Price", "ราคา")) }
                                th class="num" { (t(lang, "Quantity", "จำนวน")) }
                                th class="num" { (t(lang, "Total", "ยอดรวม")) }
                                th class="cart-line-end" {}
                            }
                        }
                        tbody {
                            @for r in resolved {
                                (cart_line(lang, store, r, currency))
                            }
                        }
                    }
                    div class="cart-totals" {
                        span { (t(lang, "Total", "ยอดรวม")) }
                        span class="cart-total" {
                            (fmt_price(
                                Some(minor_to_major(cart::subtotal_minor(resolved))),
                                currency,
                            ))
                        }
                    }
                    div class="cart-actions" {
                        a class="btn-ghost" href=(maud::PreEscaped(home_href(store))) {
                            (t(lang, "Continue shopping", "เลือกซื้อต่อ"))
                        }
                        a class="btn-primary" href=(maud::PreEscaped(checkout_href(store))) {
                            i class="fa-solid fa-lock" {};
                            (t(lang, "Checkout", "ชำระเงิน"))
                        }
                    }
                }
            }
        }
    }
}

/// The empty-cart state (no lines in this store's bag — including the
/// no-DB / no-store degrade): the message + the back-to-shopping link.
fn cart_empty(lang: Language, store: Option<&Store>) -> Pre {
    html! {
        div class="card shop-empty" {
            p { (t(lang, "Your cart is empty", "ตะกร้าของคุณว่างเปล่า")) }
            a class="btn-ghost" href=(maud::PreEscaped(home_href(store))) {
                (t(lang, "Continue shopping", "เลือกซื้อต่อ"))
            }
        }
    }
}

/// The qty stepper's set-to-target form (the ticket-10 `a=` convention,
/// the htmx in-place swap onto `#cart-region` / the classic POST):
/// `action` is `"do_add"` (the up arm) or `"do_remove"` (the down arm,
/// `target` 0 = the line drops); the up form's button is `disabled` at
/// the 99 cap (the server clamps either way — the pin target).
fn qty_form(
    store: Option<&Store>,
    action: &str,
    pid: i32,
    target: i32,
    disabled: bool,
    label: &str,
) -> Pre {
    let url = cart_action_url(action, pid, Some(target), store);
    let glyph = if action == "do_add" { "+" } else { "−" };
    html! {
        form method="post" action=(maud::PreEscaped(url.clone()))
            hx-post=(url) hx-target="#cart-region" hx-swap="outerHTML" {
            @match disabled {
                true => button class="qty-btn" type="submit" disabled
                    aria-label=(label) {
                    (glyph.to_string())
                },
                false => button class="qty-btn" type="submit" aria-label=(label) {
                    (glyph.to_string())
                },
            }
        }
    }
}

/// One cart row: the product (image + name link; the unavailable shape
/// when the line no longer resolves), the unit price, the qty steppers
/// (the `do_add` / `do_remove` set-to-target forms — htmx-swapped into
/// `#cart-region`, classic-POSTed for no-JS), the line total (minor
/// units, the store's currency), and the remove form (`do_remove`
/// absent-`qty`).
fn cart_line(lang: Language, store: Option<&Store>, r: &ResolvedLine, currency: &str) -> Pre {
    let pid = r.line.product_id;
    let at_cap = r.line.qty >= cart::CART_QTY_MAX;
    let remove_url = cart_action_url("do_remove", pid, None, store);
    html! {
        tr class="cart-line" {
            td {
                @match &r.listing {
                    Some(l) => {
                        div class="cart-line-item" {
                            @if let (Some(mid), Some(w), Some(h)) =
                                (l.media_id, l.media_width, l.media_height)
                            {
                                img src=(maud::PreEscaped(media_href(mid)))
                                   width=(w) height=(h) alt=(l.name.as_str()) {}
                            }
                            a class="shop-product-link"
                               href=(maud::PreEscaped(product_href(pid, store))) {
                                (l.name.clone())
                            }
                        }
                    }
                    None => {
                        div class="cart-line-item cart-line-unavailable" {
                            (t(lang, "No longer available", "ไม่พร้อมจำหน่ายแล้ว"))
                        }
                    }
                }
            }
            td class="num" {
                @match &r.listing {
                    Some(l) => {
                        (fmt_price(l.price, currency))
                    }
                    None => {
                        "–"
                    }
                }
            }
            td class="num" {
                div class="cart-qty" {
                    @if r.listing.is_some() {
                        (qty_form(
                            store,
                            "do_remove",
                            pid,
                            r.line.qty - 1,
                            false,
                            t(lang, "Decrease quantity", "ลดจำนวน"),
                        ))
                        span class="qty-value" {
                            (r.line.qty.to_string())
                        }
                        (qty_form(
                            store,
                            "do_add",
                            pid,
                            r.line.qty + 1,
                            at_cap,
                            t(lang, "Increase quantity", "เพิ่มจำนวน"),
                        ))
                    } @else {
                        span class="qty-value" {
                            (r.line.qty.to_string())
                        }
                    }
                }
            }
            td class="num" {
                (line_total(r, currency))
            }
            td class="cart-line-end" {
                form method="post" action=(maud::PreEscaped(remove_url.clone()))
                    hx-post=(remove_url.clone())
                    hx-target="#cart-region" hx-swap="outerHTML" {
                    button class="cart-line-remove" type="submit"
                        aria-label=(t(lang, "Remove", "ลบ")) {
                        i class="fa-solid fa-trash-can" {}
                    }
                }
            }
        }
    }
}

/// The line total (minor units, the store's currency display): the
/// `cart::line_minor` seam × the formatter — `–` when the line has no
/// resolvable price (the unavailable shape stays out of the math, the
/// same seam the subtotal uses).
fn line_total(r: &ResolvedLine, currency: &str) -> String {
    match cart::line_minor(r) {
        Some(minor) => fmt_price(Some(minor_to_major(minor)), currency),
        None => "–".into(),
    }
}

/// `c=checkout` (spec §3.1, ticket 11): the page skin around the
/// `#checkout-region` (the form card — the htmx swap target for the
/// `do_place` validation failure) + the read-only order preview (the
/// bag's lines at their current catalog prices, the minor-unit total).
/// The full-page flash rides the framework hook outside the region.
pub fn checkout(
    lang: Language,
    store: Option<&Store>,
    name: &str,
    email: &str,
    resolved: &[ResolvedLine],
) -> Pre {
    html! {
        div class="shop-checkout" {
            (checkout_region(lang, store, None, name, email))
            (checkout_lines(lang, store, resolved))
        }
    }
}

/// The `#checkout-region` fragment: the name/email form card targeting
/// `c=checkout` + `a=do_place` (classic POST + the htmx in-place swap,
/// the ticket-10 stepper's wire pattern; the values re-prefill after a
/// validation failure), the one-shot error flash inside the region when
/// the `do_place` htmx arm answers.
pub fn checkout_region(
    lang: Language,
    store: Option<&Store>,
    flash: Option<&str>,
    name: &str,
    email: &str,
) -> Pre {
    let url = format!("?m=shop&c=checkout&a=do_place{}", s_param(slug_of(store)));
    html! {
        div id="checkout-region" {
            @if let Some(f) = flash {
                div class="flash-message error" { (f.to_string()) }
            }
            div class="card shop-checkout-form" {
                h2 { (t(lang, "Checkout", "ชำระเงิน")) }
                form method="post" action=(maud::PreEscaped(url.clone()))
                    hx-post=(url) hx-target="#checkout-region" hx-swap="outerHTML" {
                    div class="field" {
                        label class="lbl" for="checkout-name" {
                            (t(lang, "Name", "ชื่อ"))
                        }
                        input id="checkout-name" class="field" name="name" type="text"
                               value=(name.to_string()) {}
                    }
                    div class="field" {
                        label class="lbl" for="checkout-email" {
                            (t(lang, "Email", "อีเมล"))
                        }
                        input id="checkout-email" class="field" name="email" type="email"
                               value=(email.to_string()) {}
                    }
                    div class="cart-actions" {
                        button class="btn-primary" type="submit" {
                            (t(lang, "Place order", "สั่งซื้อ"))
                        }
                    }
                }
            }
        }
    }
}

/// The checkout page's order preview: the bag's lines at their current
/// catalog prices (the unavailable shape's row stays — zero price), the
/// minor-unit total. The read-only twin of the cart's region (the cart
/// table / total skin reused).
fn checkout_lines(lang: Language, store: Option<&Store>, resolved: &[ResolvedLine]) -> Pre {
    let currency = currency_of(store);
    html! {
        div class="card shop-checkout-lines" {
            h2 { (t(lang, "Your order", "คำสั่งซื้อของคุณ")) }
            table class="cart-table" {
                thead {
                    tr {
                        th { (t(lang, "Product", "สินค้า")) }
                        th class="num" { (t(lang, "Quantity", "จำนวน")) }
                        th class="num" { (t(lang, "Total", "ยอดรวม")) }
                    }
                }
                tbody {
                    @for r in resolved {
                        tr class="cart-line" {
                            td {
                                @match &r.listing {
                                    Some(l) => {
                                        (l.name.clone())
                                    }
                                    None => {
                                        span class="cart-line-unavailable" {
                                            (t(lang, "No longer available", "ไม่พร้อมจำหน่ายแล้ว"))
                                        }
                                    }
                                }
                            }
                            td class="num" {
                                (r.line.qty.to_string())
                            }
                            td class="num" {
                                (line_total(r, currency))
                            }
                        }
                    }
                }
            }
            div class="cart-totals" {
                span { (t(lang, "Total", "ยอดรวม")) }
                span class="cart-total" {
                    (fmt_price(
                        Some(minor_to_major(crate::shop::cart::subtotal_minor(resolved))),
                        currency,
                    ))
                }
            }
        }
    }
}

/// `c=order` + `num` (spec §3.1, ticket 11): the order confirmation /
/// lookup — the order number, the *payment pending* banner (the fresh /
/// unpaid order; the paid census orders stand without it), the customer
/// capture, the itemized lines, the total. The screen renders in the
/// **order's own store's** theme + context (the controller re-resolves
/// the store off the order's `store_id` — the `s=` param is inert on
/// this screen, research 01(f)).
pub fn order(lang: Language, store: Option<&Store>, o: &Order, items: &[OrderItem]) -> Pre {
    let currency = o.currency.as_str();
    html! {
        div class="shop-order" {
            div class="card shop-order-detail" {
                h1 { (format!("Order {}", o.order_number)) }
                @if o.payment_status == "unpaid" {
                    div class="flash-message shop-order-banner" {
                        i class="fa-solid fa-clock" {};
                        (t(
                            lang,
                            "Payment pending — your order has been received; it will be confirmed once payment is complete.",
                            "รอการชำระเงิน — ร้านได้รับคำสั่งซื้อของคุณแล้ว จะได้รับการยืนยันเมื่อชำระเงินเสร็จสมบูรณ์",
                        ))
                    }
                }
                div class="shop-order-meta" {
                    div class="field" {
                        span class="lbl" { (t(lang, "Status", "สถานะ")) }
                        @if o.payment_status == "paid" {
                            (t(lang, "Paid", "ชำระแล้ว"))
                        } @else {
                            (t(lang, "Payment pending", "รอการชำระเงิน"))
                        }
                    }
                    div class="field" {
                        span class="lbl" { (t(lang, "Name", "ชื่อ")) }
                        (o.customer_name.clone())
                    }
                    div class="field" {
                        span class="lbl" { (t(lang, "Email", "อีเมล")) }
                        (o.customer_email.clone())
                    }
                    div class="field" {
                        span class="lbl" { (t(lang, "Placed", "สั่งซื้อเมื่อ")) }
                        (o.created_at.format("%Y-%m-%d %H:%M").to_string())
                    }
                }
                table class="cart-table" {
                    thead {
                        tr {
                            th { (t(lang, "Product", "สินค้า")) }
                            th class="num" { (t(lang, "Quantity", "จำนวน")) }
                            th class="num" { (t(lang, "Total", "ยอดรวม")) }
                        }
                    }
                    tbody {
                        @for i in items {
                            tr class="cart-line" {
                                td {
                                    // The delisted lines' snapshot copy stands
                                    // alone ("No longer available", the
                                    // ticket-11 placement) — no styling proxy
                                    // on the zero price (a genuinely free
                                    // product would read unavailable).
                                    (i.product_name.clone())
                                }
                                td class="num" {
                                    (i.quantity.to_string())
                                }
                                td class="num" {
                                    (fmt_price(
                                        Some(minor_to_major(i.line_total_minor as i64)),
                                        currency,
                                    ))
                                }
                            }
                        }
                    }
                }
                div class="cart-totals" {
                    span { (t(lang, "Total", "ยอดรวม")) }
                    span class="cart-total" {
                        (fmt_price(Some(minor_to_major(o.total_minor as i64)), currency))
                    }
                }
            }
            div class="shop-order-actions" {
                a class="btn-ghost" href=(maud::PreEscaped(home_href(store))) {
                    (t(lang, "Continue shopping", "เลือกซื้อต่อ"))
                }
            }
        }
    }
}

/// The unknown-`num` 404 body (`c=order`): the message + the
/// continue-shopping link (research 01(f)'s "Order not found." arm).
pub fn order_missing(lang: Language, store: Option<&Store>) -> Pre {
    not_found(
        t(lang, "Order not found.", "ไม่พบคำสั่งซื้อ."),
        &home_href(store),
        t(lang, "Continue shopping", "เลือกซื้อต่อ"),
    )
}

/// The shared 404 fragment: the "404" heading, the localized message,
/// the back link (the target + the copy vary per arm).
fn not_found(msg: &str, back_href: &str, back: &str) -> Pre {
    html! {
        div class="shop-404" {
            h1 { "404" }
            p { (msg.to_string()) }
            a class="btn-ghost" href=(maud::PreEscaped(back_href.to_string())) {
                (back.to_string())
            }
        }
    }
}

/// The no-such-product 404 body (`c=product` unknown / hidden /
/// other-store id): the message + the back link.
pub fn product_missing(lang: Language, store: Option<&Store>) -> Pre {
    not_found(
        t(lang, "No such product.", "ไม่พบสินค้านี้."),
        &home_catalog_href(store),
        t(lang, "Back to products", "กลับหน้าสินค้าทั้งหมด"),
    )
}

/// The unknown-`c` 404 body: the message + the home link.
pub fn screen_missing(lang: Language, store: Option<&Store>) -> Pre {
    not_found(
        t(lang, "No such screen.", "ไม่พบหน้านี้."),
        &home_href(store),
        t(lang, "Back to the store home", "กลับหน้าแรกของร้าน"),
    )
}

/// The products table fragment — the kept `myshop-table*` list-table
/// region rendered one-shot (no chunking, no sentinel, no selector: the
/// census volume is under the ADR-0010 chunk size; the ticket-09 call).
fn product_table(
    lang: Language,
    store: Option<&Store>,
    listings: &[Listing],
    empty_msg: &str,
) -> Pre {
    let currency = currency_of(store);
    html! {
        div class="myshop-table" {
            div class="myshop-table-scroll" {
                table class="myshop-table-grid" {
                    thead {
                        tr {
                            th { (t(lang, "Product", "สินค้า")) }
                            th class="num" { (t(lang, "Price", "ราคา")) }
                        }
                    }
                    tbody {
                        @if listings.is_empty() {
                            tr {
                                td colspan="2" { (empty_msg.to_string()) }
                            }
                        }
                        @for l in listings {
                            tr class="myshop-row" {
                                td {
                                    a class="shop-product-link"
                                       href=(maud::PreEscaped(product_href(l.product_id, store))) {
                                        (l.name.clone())
                                    }
                                }
                                td class="num" {
                                    span class="num" {
                                        (fmt_price(l.price, currency))
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
