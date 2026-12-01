//! The office's view fragments (myshop-port ticket 12, spec §3.2).
//!
//! Every label is an inline en/th pair through the framework [`t`]
//! helper (spec §4.5). The office landing is the launcher-card pattern
//! (the ticket-08 placeholder reshaped: the current-store card + the
//! settings / themes / products cards — the products screen lands in
//! ticket 13, its href is ready here).
//!
//! The settings and themes screens follow the ticket-10/11
//! card-and-region shape: the full page renders the `#settings-region`
//! / `#themes-region` fragment inside the page skin, the `do_save` /
//! `do_select` htmx responses return the region alone (the in-view
//! error flash + the re-prefilled values / the re-marked swatch —
//! ADR-0008), the classic wire is the 302 + the one-shot flash on the
//! full-page hook.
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

use crate::framework::i18n::t;
use crate::framework::page::Pre;
use crate::office::settings::SettingsValues;
use crate::office::themes;

fn s_param(slug: &str) -> String {
    if slug.is_empty() {
        String::new()
    } else {
        format!("&s={slug}")
    }
}

/// The resolved store's slug (`""` on the no-DB degrade — an absent
/// `s=` resolves the default store, the degrade's shape).
fn slug_of(store: Option<&Store>) -> &str {
    store.map(|s| s.store_slug.as_str()).unwrap_or("")
}

pub(crate) fn settings_href(store: Option<&Store>) -> String {
    format!("?m=office&c=settings{}", s_param(slug_of(store)))
}

pub(crate) fn themes_href(store: Option<&Store>) -> String {
    format!("?m=office&c=themes{}", s_param(slug_of(store)))
}

/// The products screen's href (ticket 13 implements the screen; the
/// launcher card's target is ready here).
pub(crate) fn products_href(store: Option<&Store>) -> String {
    format!("?m=office&c=products{}", s_param(slug_of(store)))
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
                       href=(maud::PreEscaped(settings_href(store))) {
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
                       href=(maud::PreEscaped(themes_href(store))) {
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
                       href=(maud::PreEscaped(products_href(store))) {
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
