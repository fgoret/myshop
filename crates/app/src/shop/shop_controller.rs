//! The shop controller — the storefront's `c`/`a` dispatch (myshop-port
//! ticket 08; spec §3.1).
//!
//! - `c=home` (and the absent/empty-`c` default): the themed store shell —
//!   the storefront chrome (spec §4.5) with the store's pinned theme
//!   (spec §4.6) server-rendered as the `<html data-theme>` attribute.
//!   The storefront's content screens (home banner / products / product /
//!   search / cart / checkout / order / media) land in ticket 09; until
//!   then the `main` carries the placeholder card.
//! - any other `c`: a 404 full page on the same storefront shell
//!   (the controller-level unknown-`c` arm).
//!
//! Provenance: the store dimension is the shared
//! [`crate::framework::store_context`] (spec §3.1: `s=` absent or unknown
//! → the default store; the `theme_settings` lookup with the `default`
//! house fallback). The no-DB degrade follows spider7's access-layer
//! convention (every DB failure degrades to the no-DB shape, never a
//! 500).

use maud::html;

use crate::framework::i18n::t;
use crate::framework::page::{render_page, PageShell};
use crate::framework::request::AppRequest;
use crate::framework::response::AppResponse;
use crate::framework::store_context;

/// The shop controller — dispatches `m=shop` requests on the `c`
/// controller.
pub struct ShopController;

impl ShopController {
    /// Route a request to the shop controller's action.
    pub fn dispatch(req: &AppRequest) -> AppResponse {
        match req.controller.as_deref() {
            // `c` absent or empty parses to `"home"` — the store shell.
            Some("home") | None => home(req),
            Some(other) => unknown_controller(req, other),
        }
    }
}

/// The storefront's context pair: the resolved store's name (the
/// header-title context label) + its pinned theme key (the
/// server-rendered `data-theme`). The no-DB / no-store degrade: the
/// `default` theme + the localized placeholder label.
fn context(req: &AppRequest) -> (String, String) {
    let lang = req.lang;
    let mut db = store_context::open_db(&req.site_name);
    let store = db
        .as_mut()
        .and_then(|d| store_context::resolve_store(d, req.params.get("s").map(|s| s.as_str())));
    let theme = db
        .as_mut()
        .and_then(|d| store.as_ref().map(|s| store_context::theme_key(d, s)))
        .unwrap_or_else(|| store_context::DEFAULT_THEME.to_string());
    let name = store
        .map(|s| s.store_name)
        .unwrap_or_else(|| t(lang, "Store", "ร้านค้า").to_string());
    (name, theme)
}

/// `c=home` (and the absent-`c` default): the themed store shell (spec
/// §3.1 / §4.5). The placeholder card stands in for ticket 09's content.
fn home(req: &AppRequest) -> AppResponse {
    let lang = req.lang;
    let (name, theme) = context(req);
    let content = html! {
        div class="shop-home" {
            div class="card" {
                div class="card-title" {
                    i class="fa-solid fa-bag-shopping" {};
                    (t(lang, "Storefront", "หน้าร้าน"))
                }
                p {
                    (t(
                        lang,
                        "Product, cart, and checkout screens land with the storefront module (ticket 09).",
                        "หน้าสินค้า ตะกร้า และชำระเงินจะมากับโมดูลหน้าร้าน (ใบงาน 09)."
                    ))
                }
            }
        }
    };
    AppResponse::html(
        render_page(
            lang,
            t(lang, "Storefront", "หน้าร้าน"),
            req.session.as_ref(),
            &PageShell::Storefront { store_name: &name },
            &theme,
            None,
            content,
        )
        .into_string(),
    )
}

/// An unknown `c` under the shop controller: a 404 full page on the
/// storefront shell (the store dimension still resolves — the 404 reads
/// in the store's theme).
fn unknown_controller(req: &AppRequest, controller: &str) -> AppResponse {
    let lang = req.lang;
    eprintln!("myshop: shop: unknown controller '{controller}'");
    let (name, theme) = context(req);
    let content = html! {
        div class="shop-404" {
            h1 { "404" }
            p { (t(lang, "No such screen.", "ไม่พบหน้านี้.")) }
        }
    };
    AppResponse::html_status(
        404,
        render_page(
            lang,
            t(lang, "Not found", "ไม่พบ"),
            req.session.as_ref(),
            &PageShell::Storefront { store_name: &name },
            &theme,
            None,
            content,
        )
        .into_string(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The `c` absent / empty default lands on `home` (spec §3.1); an
    /// unknown `c` takes the 404 arm — both on the storefront shell, no DB
    /// needed (the degrade shape).
    #[test]
    fn the_c_dispatch_defaults_to_home_and_404s_unknown_controllers() {
        fn status(ctl: Option<&str>) -> i32 {
            let qs = match ctl {
                Some(c) => format!("m=shop&c={c}"),
                None => "m=shop".to_string(),
            };
            let req = AppRequest::from_env(
                vec![
                    ("QUERY_STRING".to_string(), qs),
                    ("HTTP_HOST".to_string(), "myshop".to_string()),
                    // The env override points at the absent schema: the
                    // no-DB degrade without touching the real socket.
                    (
                        "MYSHOP_DB_NAME".to_string(),
                        "myshop-port-test-no-db".to_string(),
                    ),
                ],
                "",
            );
            let resp = ShopController::dispatch(&req);
            match resp {
                AppResponse::Html { status, .. } => status.into(),
                other => panic!("expected the Html arm, got {other:?}"),
            }
        }
        assert_eq!(status(None), 200, "absent c → home");
        assert_eq!(status(Some("")), 200, "empty c → home");
        assert_eq!(status(Some("nosuch")), 404, "unknown c → 404");
    }

    /// The no-DB storefront shell: the `default` theme attribute + the
    /// localized placeholder store label, no theme select, no IIFE.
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
    }
}
