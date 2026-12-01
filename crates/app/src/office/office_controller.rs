//! The office controller — the back office's `c`/`a` dispatch
//! (myshop-port ticket 08; spec §3.2).
//!
//! - `c=home` (and the absent/empty-`c` default): the office shell — the
//!   office chrome (spec §4.5) with the store switcher (the published
//!   stores, `header_extra`) and the light/dark theme select. The office
//!   screens (settings / themes / products) land in ticket 12; until
//!   then the `main` carries the placeholder card.
//! - any other `c`: a 404 full page on the same office shell
//!   (the controller-level unknown-`c` arm).
//!
//! The office theme is the visitor's local choice (spec §4.6): the
//! server always renders `default` (light) — the head IIFE
//! ([`crate::framework::page::OFFICE_THEME_SCRIPT`]) applies the stored
//! `dark` pre-paint and persists the select's changes. The storefront's
//! pinned theme is never written to that `localStorage` key (the
//! storefront carries no IIFE — ADR-0001).
//!
//! Provenance: the store dimension is the shared
//! [`crate::framework::store_context`] (spec §3.2: the same `s=`
//! selector + switcher); the no-DB degrade follows spider7's
//! access-layer convention (never a 500).

use maud::html;

use common::framework::language::Language;

use crate::framework::i18n::t;
use crate::framework::page::{render_page, PageShell};
use crate::framework::request::AppRequest;
use crate::framework::response::AppResponse;
use crate::framework::store_context;

/// The office theme the server always renders (spec §4.6: the office
/// offers `default` (light) + `dark`, the visitor's localStorage choice
/// applies `dark` pre-paint).
const OFFICE_THEME: &str = store_context::DEFAULT_THEME;

/// The office controller — dispatches `m=office` requests on the `c`
/// controller.
pub struct OfficeController;

impl OfficeController {
    /// Route a request to the office controller's action.
    pub fn dispatch(req: &AppRequest) -> AppResponse {
        match req.controller.as_deref() {
            // `c` absent or empty parses to `"home"` — the office shell.
            Some("home") | None => home(req),
            Some(other) => unknown_controller(req, other),
        }
    }
}

/// The office's store switcher (spec §3.2): the published stores as the
/// top-bar `<select id="storeSwitch">` (the `header_extra` slot, before
/// the language switcher), the current store's option `selected`
/// (server-rendered — the switcher's value is request state, unlike the
/// theme select's browser-local state). `None` when the DB is down (the
/// no-DB degrade carries no switcher).
fn store_switcher(lang: Language, req: &AppRequest) -> Option<maud::Markup> {
    let mut db = store_context::open_db(&req.site_name)?;
    let stores = store_context::published_stores(&mut db)?;
    let current = store_context::resolve_store(&mut db, req.params.get("s").map(|s| s.as_str()));
    let current_slug = current.as_ref().map(|s| s.store_slug.clone());
    Some(html! {
        select id="storeSwitch" class="store-switch"
               aria-label=(t(lang, "Store", "ร้านค้า")) {
            @for s in &stores {
                option value=(s.store_slug.clone()) {
                    @if current_slug.as_deref() == Some(s.store_slug.as_str()) {
                        selected {}
                    }
                    (s.store_name.clone())
                }
            }
        }
    })
}

/// `c=home` (and the absent-`c` default): the office shell (spec §3.2 /
/// §4.5). The placeholder card stands in for ticket 12's content.
fn home(req: &AppRequest) -> AppResponse {
    let lang = req.lang;
    let content = html! {
        div class="office-home" {
            div class="card" {
                div class="card-title" {
                    i class="fa-solid fa-sliders" {};
                    (t(lang, "Office", "สำนักงาน"))
                }
                p {
                    (t(
                        lang,
                        "Settings, theme, and product screens land with the office module (ticket 12).",
                        "หน้าตั้งค่า ธีม และสินค้าจะมากับโมดูลสำนักงาน (ใบงาน 12)."
                    ))
                }
            }
        }
    };
    AppResponse::html(
        render_page(
            lang,
            t(lang, "Office", "สำนักงาน"),
            req.session.as_ref(),
            &PageShell::Office,
            OFFICE_THEME,
            store_switcher(lang, req),
            content,
        )
        .into_string(),
    )
}

/// An unknown `c` under the office controller: a 404 full page on the
/// office shell (the store switcher still resolves — the 404 reads in
/// the office chrome).
fn unknown_controller(req: &AppRequest, controller: &str) -> AppResponse {
    let lang = req.lang;
    eprintln!("myshop: office: unknown controller '{controller}'");
    let content = html! {
        div class="office-404" {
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
            &PageShell::Office,
            OFFICE_THEME,
            store_switcher(lang, req),
            content,
        )
        .into_string(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The `c` absent / empty default lands on `home` (spec §3.2); an
    /// unknown `c` takes the 404 arm — both on the office shell, no DB
    /// needed (the degrade shape).
    #[test]
    fn the_c_dispatch_defaults_to_home_and_404s_unknown_controllers() {
        fn status(ctl: Option<&str>) -> i32 {
            let qs = match ctl {
                Some(c) => format!("m=office&c={c}"),
                None => "m=office".to_string(),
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
            let resp = OfficeController::dispatch(&req);
            match resp {
                AppResponse::Html { status, .. } => status.into(),
                other => panic!("expected the Html arm, got {other:?}"),
            }
        }
        assert_eq!(status(None), 200, "absent c → home");
        assert_eq!(status(Some("")), 200, "empty c → home");
        assert_eq!(status(Some("nosuch")), 404, "unknown c → 404");
    }

    /// The no-DB office shell: the light theme attribute + the
    /// light/dark select + the head IIFE; no store switcher (the no-DB
    /// degrade carries no switcher).
    #[test]
    fn the_no_db_office_shell_carries_the_theme_select_and_the_iife() {
        let req = AppRequest::from_env(
            vec![
                ("QUERY_STRING".to_string(), "m=office&c=home".to_string()),
                ("HTTP_HOST".to_string(), "myshop".to_string()),
                (
                    "MYSHOP_DB_NAME".to_string(),
                    "myshop-port-test-no-db".to_string(),
                ),
            ],
            "",
        );
        let resp = OfficeController::dispatch(&req);
        let AppResponse::Html { body, .. } = resp else {
            panic!("expected the Html arm: {resp:?}");
        };
        assert!(
            body.contains(r#"<html lang="en" data-theme="default">"#),
            "the office ships the light theme: {body}"
        );
        assert!(
            body.contains(r##"<option value="dark">Dark</option>"##)
                && body.contains(r#"var KEY = "theme";"#),
            "the light/dark select + the head IIFE: {body}"
        );
        assert!(
            !body.contains(r#"class="store-switch""#),
            "no store switcher on the no-DB degrade: {body}"
        );
    }
}
