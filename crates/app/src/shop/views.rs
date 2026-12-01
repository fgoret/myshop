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
//! **Store scoping on the wire**: every inter-page link carries the
//! resolved store's `&s=<slug>` (spec §3.1), so navigation on a
//! non-default store never falls back to the default store.

use common::framework::language::Language;
use core::models::shop::store::Store;
use maud::html;

use crate::framework::dynamic_table::BARE_CGI;
use crate::framework::i18n::t;
use crate::framework::page::Pre;
use crate::shop::catalog::Listing;
use crate::shop::format::fmt_price;

/// The featured grid's cap (research 01(e): the source's Standard themes
/// show the first 8 products; at the census volume every product carries
/// a photo, so the source's photo-first ordering is this same first-8
/// slice of the `sort_order` listing).
pub const FEATURED_COUNT: usize = 8;

fn s_param(slug: &str) -> String {
    if slug.is_empty() {
        String::new()
    } else {
        format!("&s={slug}")
    }
}

/// The store slug the inter-page links carry (`""` on the no-DB degrade —
/// an absent `s=` resolves the default store, the degrade's shape).
fn slug_of(store: Option<&Store>) -> &str {
    store.map(|s| s.store_slug.as_str()).unwrap_or("")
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

pub(crate) fn products_href(store: Option<&Store>) -> String {
    format!("?m=shop&c=products{}", s_param(slug_of(store)))
}

pub(crate) fn home_href(store: Option<&Store>) -> String {
    format!("?m=shop&c=home{}", s_param(slug_of(store)))
}

pub(crate) fn media_href(media_id: i32) -> String {
    format!("?m=shop&c=media&id={media_id}")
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

/// `c=home` (spec §3.1): the themed store banner (name, business name,
/// currency) + the featured-products grid (the launcher-card pattern;
/// the source's home skeleton, research 01(e) — the banner stands in
/// for the source's hero, the first-8 grid for its featured section).
/// The no-DB / no-catalog degrade: the empty state
/// ("Products arrive here", research 01(e)).
pub fn home(lang: Language, store: Option<&Store>, listings: &[Listing]) -> Pre {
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
                    div class="shop-currency" { (s.currency.as_str()) }
                }
            }
            @if featured.is_empty() {
                div class="card shop-empty" {
                    (t(lang, "Products arrive here", "สินค้าจะปรากฏที่นี่"))
                }
            } @else {
                div class="module-group" {
                    h2 class="group-title" { (t(lang, "Featured", "สินค้าเด่น")) }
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
        }
    }
}

/// `c=products` (spec §3.1): all visible products in `sort_order` — the
/// simple one-shot list (the census volume is under the ADR-0010 chunk
/// size; the ticket-09 call, documented in the ticket's Answer).
pub fn products(lang: Language, store: Option<&Store>, listings: &[Listing]) -> Pre {
    html! {
        div class="shop-products" {
            (product_table(
                lang,
                store,
                listings,
                t(lang, "Products arrive here", "สินค้าจะปรากฏที่นี่"),
            ))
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
                    a class="btn-ghost" href=(maud::PreEscaped(products_href(store))) {
                        (t(lang, "Back to products", "กลับหน้าสินค้าทั้งหมด"))
                    }
                }
            }
        }
    }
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
        &products_href(store),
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
