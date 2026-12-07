//! The office's view fragments (myshop-port ticket 12, spec §3.2).
//!
//! Every label is an inline en/th pair through the framework [`t`]
//! helper (spec §4.5). The office landing is the launcher-card pattern
//! (the ticket-08 placeholder reshaped: the current-store card + the
//! settings / themes / products cards).
//!
//! The settings and themes screens follow the ticket-10/11
//! card-and-region shape: the full page renders the `#settings-region`
//! / `#themes-region` fragment inside the page skin, the `do_save` /
//! `do_select` htmx responses return the region alone (the in-view
//! error flash + the re-prefilled values / the re-marked swatch —
//! ADR-0008), the classic wire is the 302 + the one-shot flash on the
//! full-page hook.
//!
//! The products screens (ticket 13, spec §3.2) follow the research-03
//! split: the **list** is the shared `dynamic_table` ADR-0010 chunk
//! contract (the `#product-list` container — at the census volume the
//! first page renders every row + the end marker in one request; the
//! row's delete form targets the container, its failure re-render is
//! the flash + the re-rendered container); the **create / edit form**
//! is the banks shape on the ticket-12 card-and-region seam (the
//! `#product-region` div → the in-view `flash-message error` → the
//! card + `h2` → the POST form with the htmx twin → the `div.field`
//! set → the `office-form-buttons` submit).
//!
//! **The swatch decision (the map's not-yet-specified note)**: each
//! picker tile previews its theme by scoping that theme's own
//! `html[data-theme]` token block to the tile — the
//! `.theme-swatch[data-theme="…"]` selector arm in `myshop.css` (single
//! source of truth: the swatch renders the palette's CSS variables
//! without loading the theme on the page; no per-theme value
//! duplication, no iframe thumbnail requests).

use common::framework::language::Language;
use core::models::shop::store::Store;
use maud::html;

use crate::framework::dynamic_table;
use crate::framework::i18n::t;
use crate::framework::page::{join, Pre};
use crate::framework::store_context::{s_param, slug_of};
use crate::office::products::{self, OfficeListing, ProductValues};
use crate::office::settings::SettingsValues;
use crate::office::themes;
use crate::shop::format::fmt_price;

/// The store-scoped href into an office screen (`c=` literal + the
/// resolved store's `&s=<slug>` — the one seam the office's inter-page
/// links and the write actions' redirect targets both build through;
/// ticket 13's products screen takes the same seam).
pub(crate) fn office_c_href(c: &str, store: Option<&Store>) -> String {
    format!("?m=office&c={c}{}", s_param(slug_of(store)))
}

/// `c=home` (spec §3.2): the office landing — the current store (name,
/// slug + currency) + the launcher cards into the settings / themes /
/// products screens. The no-DB / no-store degrade: the placeholder
/// store card + the bare (no-`s`) links.
pub fn home(lang: Language, store: Option<&Store>) -> Pre {
    html! {
        div class="office-home" {
            div class="card" {
                div class="card-title" {
                    i class="fa-solid fa-store" {};
                    (t(lang, "Store", "ร้านค้า"))
                }
                h1 {
                    @if let Some(s) = store {
                        (s.store_name.clone())
                    } @else {
                        (t(lang, "Store", "ร้านค้า"))
                    }
                }
                @if let Some(s) = store {
                    p { (format!("{}/{}", s.store_slug, s.currency)) }
                } @else {
                    p { (t(lang, "No store is available.", "ไม่พบร้าน")) }
                }
            }
            div class="module-group" {
                h2 class="group-title" {
                    (t(lang, "Manage your store", "จัดการร้านค้าของคุณ"))
                }
                div class="cards" {
                    a class="card module-card"
                       href=(maud::PreEscaped(office_c_href("settings", store))) {
                        i class="fa-solid fa-sliders" {};
                        div class="module-label" {
                            (t(lang, "Settings", "การตั้งค่า"))
                        }
                        p {
                            (t(
                                lang,
                                "Store name, business, currency, contact.",
                                "ชื่อร้าน ธุรกิจ สกุลเงิน และติดต่อ",
                            ))
                        }
                    }
                    a class="card module-card"
                       href=(maud::PreEscaped(office_c_href("themes", store))) {
                        i class="fa-solid fa-palette" {};
                        div class="module-label" {
                            (t(lang, "Themes", "ธีม"))
                        }
                        p {
                            (t(
                                lang,
                                "Pick the storefront palette.",
                                "เลือกพาเลตของหน้าร้าน",
                            ))
                        }
                    }
                    a class="card module-card"
                       href=(maud::PreEscaped(office_c_href("products", store))) {
                        i class="fa-solid fa-boxes-stacked" {};
                        div class="module-label" {
                            (t(lang, "Products", "สินค้า"))
                        }
                        p {
                            (t(
                                lang,
                                "Catalog management.",
                                "จัดการสินค้า",
                            ))
                        }
                    }
                }
            }
        }
    }
}

/// `c=settings` (spec §3.2): the page skin around the `#settings-
/// region` (the form card — the htmx swap target for the `do_save`
/// validation failure). The full-page flash rides the framework hook
/// outside the region.
pub fn settings(
    lang: Language,
    store: Option<&Store>,
    values: &SettingsValues,
    flash: Option<&str>,
) -> Pre {
    html! {
        div class="office-settings" {
            (settings_region(lang, store, flash, values))
        }
    }
}

/// The `#settings-region` fragment: the in-view error flash when the
/// `do_save` htmx arm answers, the store settings form card targeting
/// `c=settings` + `a=do_save` (the classic POST + the htmx in-place
/// swap — the ticket-10/11 wire; the values re-prefill after a failure).
pub fn settings_region(
    lang: Language,
    store: Option<&Store>,
    flash: Option<&str>,
    values: &SettingsValues,
) -> Pre {
    let url = format!("?m=office&c=settings&a=do_save{}", s_param(slug_of(store)));
    html! {
        div id="settings-region" {
            @if let Some(f) = flash {
                div class="flash-message error" { (f.to_string()) }
            }
            div class="card office-settings-form" {
                h2 { (t(lang, "Store settings", "การตั้งค่าร้าน")) }
                form method="post" action=(maud::PreEscaped(url.clone()))
                    hx-post=(url.clone()) hx-target="#settings-region" hx-swap="outerHTML" {
                    div class="field" {
                        label class="lbl" for="office-store-name" {
                            (t(lang, "Store name", "ชื่อร้าน"))
                        }
                        input id="office-store-name" class="field"
                               name="store_name" type="text"
                               value=(values.store_name.clone()) {}
                    }
                    div class="field" {
                        label class="lbl" for="office-tagline" {
                            (t(lang, "Tagline", "คำโปรย"))
                        }
                        input id="office-tagline" class="field"
                               name="tagline" type="text"
                               value=(values.tagline.clone())
                               maxlength="160" {}
                    }
                    div class="field" {
                        label class="lbl" for="office-business-name" {
                            (t(lang, "Business name", "ชื่อธุรกิจ"))
                        }
                        input id="office-business-name" class="field"
                               name="business_name" type="text"
                               value=(values.business_name.clone()) {}
                    }
                    div class="field" {
                        label class="lbl" for="office-currency" {
                            (t(lang, "Currency", "สกุลเงิน"))
                        }
                        input id="office-currency" class="field"
                               name="currency" type="text"
                               value=(values.currency.clone())
                               placeholder="THB" maxlength="3" {}
                    }
                    div class="field" {
                        label class="lbl" for="office-support-email" {
                            (t(lang, "Support email", "อีเมลติดต่อ"))
                        }
                        input id="office-support-email" class="field"
                               name="support_email" type="email"
                               value=(values.support_email.clone()) {}
                    }
                    div class="office-form-buttons" {
                        button class="btn-primary" type="submit" {
                            (t(lang, "Save settings", "บันทึกการตั้งค่า"))
                        }
                    }
                }
            }
        }
    }
}

/// `c=themes` (spec §3.2): the page skin around the `#themes-region`
/// (the picker — the htmx swap target for the `do_select` failure).
/// `current` is the resolved store's pinned key (the no-DB / no-store
/// degrade is the `default` house fallback).
pub fn themes(lang: Language, store: Option<&Store>, current: &str, flash: Option<&str>) -> Pre {
    html! {
        div class="office-themes" {
            (themes_region(lang, store, current, flash))
        }
    }
}

/// The `#themes-region` fragment: the in-view error flash when the
/// `do_select` htmx arm answers, the picker form — the six available
/// store themes as CSS-variable palette swatches (the decision in the
/// module docs), the current pick marked, one radio + the save button.
pub fn themes_region(
    lang: Language,
    store: Option<&Store>,
    current: &str,
    flash: Option<&str>,
) -> Pre {
    let url = format!("?m=office&c=themes&a=do_select{}", s_param(slug_of(store)));
    html! {
        div id="themes-region" {
            @if let Some(f) = flash {
                div class="flash-message error" { (f.to_string()) }
            }
            div class="card office-themes-card" {
                h2 { (t(lang, "Store theme", "ธีมของร้าน")) }
                p class="office-themes-intro" {
                    (t(
                        lang,
                        "Pick the palette the storefront renders in. Changes show on the storefront with its next page load.",
                        "เลือกพาเลตที่หน้าร้านจะแสดง การเปลี่ยนแปลงจะเห็นบนหน้าร้านเมื่อโหลดหน้าถัดไป",
                    ))
                }
                form method="post" action=(maud::PreEscaped(url.clone()))
                    hx-post=(url.clone()) hx-target="#themes-region" hx-swap="outerHTML" {
                    div class="theme-swatches" {
                        @for theme in themes::THEMES {
                            (swatch(lang, theme, current))
                        }
                    }
                    div class="office-form-buttons" {
                        button class="btn-primary" type="submit" {
                            (t(lang, "Save theme", "บันทึกธีม"))
                        }
                    }
                }
            }
        }
    }
}

/// One picker swatch tile: the radio (the form's `theme` value), the
/// palette preview (the tile's scoped `data-theme` carries that theme's
/// own token block — `myshop.css`), and the label (the current pick's
/// "Current" mark).
fn swatch(lang: Language, theme: &themes::Theme, current: &str) -> Pre {
    let active = theme.key == current;
    let cls = if active {
        "theme-swatch is-active"
    } else {
        "theme-swatch"
    };
    html! {
        label class=(cls.to_string()) data-theme=(theme.key.to_string()) {
            @if active {
                input type="radio" name="theme"
                       value=(theme.key.to_string()) checked {}
            } @else {
                input type="radio" name="theme"
                       value=(theme.key.to_string()) {}
            }
            div class="theme-swatch-preview" {
                div class="swatch-card" {
                    div class="swatch-line" {}
                    div class="swatch-line muted" {}
                    div class="swatch-accent" {}
                }
            }
            span class="theme-swatch-label" {
                (themes::label(theme.key, lang))
                @if active {
                    span class="theme-swatch-current" {
                        (t(lang, "Current", "ปัจจุบัน"))
                    }
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// The products screens (ticket 13, spec §3.2): the `#product-list`
// dynamic-table contract (the ADR-0010 three renderings, the
// research-03 recommendation — at the census volume the first page
// renders every row + the end marker in one request) and the
// `#product-region` create / edit form (the ticket-12 card shape, the
// `do_save` htmx swap target).
// ---------------------------------------------------------------------------

/// The list's base URL (the dynamic-table contract's `base_url` — the
/// sentinel's `hx-get` appends `&offset=`).
pub fn products_list_href(store: Option<&Store>) -> String {
    office_c_href("products", store)
}

/// The form's href: the create arm (absent `id`) / the edit arm
/// (`&id=<listing id>`) + the store-scoped `s=`.
pub fn product_form_href(store: Option<&Store>, id: Option<i32>) -> String {
    format!(
        "?m=office&c=products&a=do_new{}{}",
        id.map(|i| format!("&id={i}")).unwrap_or_default(),
        s_param(slug_of(store))
    )
}

/// The delete form's action URL: the routing + the listing's `id` in
/// the query (the storefront `do_add` CTA's address shape — the form
/// body stays empty, the handler reads the merged params).
fn product_delete_href(store: Option<&Store>, listing_id: i32) -> String {
    format!(
        "?m=office&c=products&a=do_delete&id={listing_id}{}",
        s_param(slug_of(store))
    )
}

/// The thumbnail's storefront media URL (the `c=media` route — the
/// office list and the storefront share the serving seam; no store
/// scoping, the media id is the address).
fn office_media_href(media_id: i32) -> String {
    format!("?m=shop&c=media&id={media_id}")
}

/// The list's header row: product, price, visible, sort, actions (the
/// [`products::LIST_COLUMNS`] `colspan` source).
pub fn products_thead(lang: Language) -> Pre {
    html! {
        tr {
            th { (t(lang, "Product", "สินค้า")) }
            th class="num" { (t(lang, "Price", "ราคา")) }
            th { (t(lang, "Visible", "แสดง")) }
            th class="num" { (t(lang, "Sort", "ลำดับ")) }
            th { (t(lang, "Actions", "ดำเนินการ")) }
        }
    }
}

/// The list's data-row body (the ADR-0010 chunk's row source): one
/// `myshop-row` per listing — the thumbnail (the storefront `c=media`
/// URL, the 4:3-scaled 48×36 arm; absent media renders the name
/// alone), the name, the store-currency price, the visibility, the
/// sort order, the edit link + the delete form.
pub fn product_rows(lang: Language, store: Option<&Store>, rows: &[OfficeListing]) -> Pre {
    join(rows.iter().map(|l| product_row(lang, store, l)))
}

/// One list row (the `myshop-row` contract — the spawn pins' byte
/// shape; the delete form's `hx-target` is the list container, its
/// failure re-render is the flash + the re-rendered container).
fn product_row(lang: Language, store: Option<&Store>, l: &OfficeListing) -> Pre {
    let currency = store.map(|s| s.currency.as_str()).unwrap_or("USD");
    html! {
        tr class="myshop-row" {
            td {
                @if let Some(mid) = l.media_id {
                    img class="office-product-thumb"
                        src=(maud::PreEscaped(office_media_href(mid)))
                        width="48" height="36" alt=(l.name.as_str()) {}
                }
                (l.name.clone())
            }
            td class="num" {
                span class="num" {
                    (fmt_price(l.price, currency))
                }
            }
            td {
                @if l.is_visible {
                    (t(lang, "Visible", "แสดง"))
                } @else {
                    (t(lang, "Hidden", "ซ่อน"))
                }
            }
            td class="num" { (l.sort_order) }
            td class="office-product-actions" {
                a class="office-edit-link"
                   href=(maud::PreEscaped(product_form_href(store, Some(l.listing_id)))) {
                    (t(lang, "Edit", "แก้ไข"))
                }
                (product_delete_form(store, l.listing_id, lang))
            }
        }
    }
}

/// The row's delete form: the classic POST (the full `?m=…` action,
/// the routing + `id` in the query) + the htmx twin targeting the list
/// container (the success wire is the ADR-0008 `HX-Redirect`
/// navigation; the failure re-render is the flash + the container).
fn product_delete_form(store: Option<&Store>, listing_id: i32, lang: Language) -> Pre {
    let url = product_delete_href(store, listing_id);
    html! {
        form method="post" action=(maud::PreEscaped(url.clone()))
             hx-post=(url) hx-target=(format!("#{}", products::LIST_CONTAINER))
             hx-swap="outerHTML" {
            button type="submit" class="btn-ghost office-delete-btn" {
                (t(lang, "Delete", "ลบ"))
            }
        }
    }
}

/// The list's sticky footer (the ADR-0010 bank-36 row): the
/// "Add product" primary link to the create arm.
pub fn product_foot_row(lang: Language, store: Option<&Store>) -> Pre {
    dynamic_table::add_foot_row(
        lang,
        products::LIST_COLUMNS,
        "Add product",
        "เพิ่มสินค้า",
        &product_form_href(store, None),
    )
}

/// The list's page skin (the classic GET's full-page content): the
/// `#product-list` container (the ADR-0010 first-page rendering — the
/// census volume under the chunk size renders every row + the end
/// marker in this one request; the no-DB / empty-store degrade is the
/// end marker alone). `flash` is `None` on the full page (the one-shot
/// flash rides the framework hook outside the container) and the
/// delete-failure htmx arm's (the in-region error box ahead of the
/// re-rendered container — the container's `outerHTML` swap replaces
/// it with the flash + the fresh container).
pub fn product_list(
    lang: Language,
    store: Option<&Store>,
    flash: Option<&str>,
    rows: &[OfficeListing],
) -> Pre {
    let base = products_list_href(store);
    html! {
        @if let Some(f) = flash {
            div class="flash-message error" { (f.to_string()) }
        }
        div class="office-products" {
            (dynamic_table::first_page(
                products::LIST_CONTAINER,
                &base,
                products::LIST_COLUMNS,
                // The list's selector form is bare (no fields — the
                // `.myshop-selector:empty` CSS arm collapses it).
                maud::PreEscaped(String::new()),
                products_thead(lang),
                product_rows(lang, store, rows),
                rows.len(),
                Some(product_foot_row(lang, store)),
            ))
        }
    }
}

/// The `c=products` + `a=do_new` screen (spec §3.2): the create / edit
/// form page skin around the `#product-region` (the `do_save` htmx swap
/// target — the validation failure re-renders the region alone with the
/// in-view error box + the re-prefilled values). `id` is the listing's
/// address (the edit arm); the absent / unknown-id arm is the blank
/// create form (the spider7 `banks_controller` load shape — never a
/// 500).
pub fn product_form(
    lang: Language,
    store: Option<&Store>,
    id: Option<i32>,
    values: &ProductValues,
) -> Pre {
    html! {
        div class="office-product" {
            (product_form_region(lang, store, None, id, values))
        }
    }
}

/// The `#product-region` fragment: the in-view error flash when the
/// `do_save` htmx arm answers, the form card targeting
/// `c=products` + `a=do_save` (the classic POST + the htmx in-place
/// swap — the ticket-12 wire; the values re-prefill after a failure).
/// The checkbox's presence is the `is_visible` value (a checked
/// checkbox POSTs `is_visible=1`; an unchecked one POSTs nothing —
/// the handler's `contains_key` arm).
///
/// The picture field (product-media ticket 03, spec §2.3): the form is
/// `enctype="multipart/form-data"` with the `picture` file input
/// (`accept="image/png"` — the server re-detects by content); the edit
/// arm shows the product's current picture (the `c=media` thumbnail,
/// the list row's shape) beside the replace input — replace-only, no
/// revert control.
pub fn product_form_region(
    lang: Language,
    store: Option<&Store>,
    flash: Option<&str>,
    id: Option<i32>,
    values: &ProductValues,
) -> Pre {
    let url = format!(
        "?m=office&c=products&a=do_save{}{}",
        id.map(|i| format!("&id={i}")).unwrap_or_default(),
        s_param(slug_of(store))
    );
    let title = match id {
        Some(_) => t(lang, "Edit product", "แก้ไขสินค้า"),
        None => t(lang, "New product", "สินค้าใหม่"),
    };
    html! {
        div id="product-region" {
            @if let Some(f) = flash {
                div class="flash-message error" { (f.to_string()) }
            }
            div class="card office-product-form" {
                h2 { (title) }
                form method="post" action=(maud::PreEscaped(url.clone()))
                    hx-post=(url.clone()) hx-target="#product-region" hx-swap="outerHTML"
                    enctype="multipart/form-data" {
                    div class="field" {
                        label class="lbl" for="office-product-name" {
                            (t(lang, "Product name", "ชื่อสินค้า"))
                        }
                        input id="office-product-name" class="field"
                               name="name" type="text"
                               value=(values.name.clone()) maxlength="255" {}
                    }
                    div class="field" {
                        label class="lbl" for="office-product-description" {
                            (t(lang, "Description", "คำอธิบาย"))
                        }
                        textarea id="office-product-description" class="field"
                            name="description" rows="3" { (values.description.clone()) }
                    }
                    div class="field" {
                        label class="lbl" for="office-product-price" {
                            (t(lang, "Price", "ราคา"))
                        }
                        input id="office-product-price" class="field"
                               name="price" type="text"
                               value=(values.price.clone())
                               placeholder="0.00" {}
                    }
                    div class="field" {
                        label class="lbl" for="office-product-sort" {
                            (t(lang, "Sort order", "ลำดับการแสดง"))
                        }
                        input id="office-product-sort" class="field"
                               name="sort_order" type="number"
                               value=(values.sort_order) min="0" {}
                    }
                    div class="field" {
                        label for="office-product-visible" {
                            @if values.is_visible {
                                input id="office-product-visible" type="checkbox"
                                       name="is_visible" value="1" checked {}
                            } @else {
                                input id="office-product-visible" type="checkbox"
                                       name="is_visible" value="1" {}
                            }
                            (t(lang, "Show on the storefront", "แสดงบนหน้าร้าน"))
                        }
                    }
                    div class="field" {
                        label class="lbl" for="office-product-picture" {
                            (t(lang, "Picture", "รูปภาพ"))
                        }
                        @if let Some(mid) = values.media_id {
                            img class="office-product-thumb"
                                src=(maud::PreEscaped(office_media_href(mid)))
                                width="48" height="36" alt=(values.name.as_str()) {}
                        }
                        input id="office-product-picture" class="field"
                               name="picture" type="file" accept="image/png" {}
                    }
                    div class="office-form-buttons" {
                        button class="btn-primary" type="submit" {
                            (t(lang, "Save product", "บันทึกสินค้า"))
                        }
                    }
                }
            }
        }
    }
}
