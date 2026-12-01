//! The `app` HTML binary's top-level router — dispatches on the `m` module
//! param to the per-module handlers.
//!
//! Copied from spider7's `crates/app/src/framework/router.rs`
//! (myshop-port ticket 05): spider7's `bank` / `fo` module arms and their
//! framework helpers are dropped (myshop's `shop` / `office` modules land
//! in tickets 09 / 12).
//!
//! The parse layer defaults an absent or empty `m` to `"home"` (the web-port
//! ticket 08 behavior): a bare request lands on the home arm; any
//! present-but-unknown value of `m` answers a 404 HTML page.

use maud::html;

use common::framework::language::Language;

use crate::framework::i18n::t;
use crate::framework::request::AppRequest;
use crate::framework::response::AppResponse;
use crate::home;
use crate::office;
use crate::shop;

/// The top-level router.
pub struct Router;

impl Router {
    /// Dispatch a parsed request to its module handler.
    pub fn route(req: &AppRequest) -> AppResponse {
        match req.module.as_deref() {
            Some("home") => home::route(req),
            Some("shop") => shop::route(req),
            Some("office") => office::route(req),
            // Present-but-unknown `m`: the 404 arm (spec §3.2).
            _ => not_found(req.lang),
        }
    }
}

/// The 404 response for a missing or unknown `m` module: the labels follow
/// the request's language.
fn not_found(lang: Language) -> AppResponse {
    let body = html! {
        (maud::DOCTYPE)
        html lang=(lang.code()) {
            head {
                meta charset="utf-8";
                title { (t(lang, "Not found", "ไม่พบ")) }
            }
            body {
                h1 { "404 " (t(lang, "Not Found", "ไม่พบ")) }
                p { (t(lang, "No such module.", "ไม่พบโมดูลนี้.")) }
            }
        }
    }
    .into_string();
    AppResponse::html_status(404, body)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::framework::request::AppRequest;

    fn app_req(module: &str) -> AppRequest {
        AppRequest::from_env(
            vec![("QUERY_STRING".to_string(), format!("m={module}"))],
            "",
        )
    }

    #[test]
    fn home_module_renders_the_200_landing() {
        // Spec §3.2: `m=home` (no session) renders the landing page — the
        // wordmark + the links into the default store and the office.
        let resp = Router::route(&app_req("home"));
        match &resp {
            AppResponse::Html { status, .. } => assert_eq!(*status, 200, "landing: {resp:?}"),
            other => panic!("expected the 200 landing, got {other:?}"),
        }
    }

    #[test]
    fn bare_request_defaults_to_the_home_arm() {
        // Absent `m` parses to the `"home"` default, so a bare request
        // reaches the home arm instead of the 404 arm.
        let bare = Router::route(&AppRequest::from_env(vec![], ""));
        assert!(
            matches!(&bare, AppResponse::Html { status, .. } if *status == 200),
            "bare request must reach the home arm, got {bare:?}",
        );
    }

    #[test]
    fn unknown_module_is_404() {
        // Present-but-unknown `m`: the wire must say 404.
        let resp = Router::route(&app_req("bogus"));
        match &resp {
            AppResponse::Html { status, body, .. } => {
                assert_eq!(*status, 404);
                assert!(body.contains("404"));
            }
            other => panic!("expected a 404 Html page, got {other:?}"),
        }
        assert!(
            resp.to_cgi_output().starts_with("Status: 404\r\n"),
            "wire must say 404"
        );
    }
}
