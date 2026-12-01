//! The home module's controller — the landing placeholder
//! (myshop-port ticket 05).
//!
//! `c`/`a` dispatch via [`HomeController::dispatch`]:
//!
//! - `a=home` (and the absent/empty-`a` default): the landing page — the
//!   MyShop wordmark + the links into the default store's storefront
//!   (`?m=shop&c=home`) and the office (`?m=office&c=home`) (spec §3.2,
//!   "Framework defaults"). A 200 full-page render; no session required
//!   (no auth, spec §3.3).
//! - `a=switch_lang` (copied from spider7's home controller): the header
//!   language switcher — `Set-Cookie`s the target language to
//!   `mshop_lang`, then navigates back to the `Referer` (the landing when
//!   no `Referer` is delivered). No database — the language choice is
//!   pure request state.
//! - any other `a`: a 404 full page (the controller-level unknown-`a` arm).
//!
//! Provenance: the landing shape is new to myshop (spider7's home was the
//! login/launcher, spec §3.3 drops it); `switch_lang` mirrors spider7's
//! `crates/app/src/home/home_controller.rs` `switch_lang` re-prefixed to
//! the `mshop_lang` cookie.

use maud::html;

use common::framework::language::Language;
use common::framework::session::Session;

use crate::framework::i18n::t;
use crate::framework::page::{render_page, PageShell, Pre};
use crate::framework::request::AppRequest;
use crate::framework::response::AppResponse;

/// The home action target — `switch_lang`'s bounce-back when no
/// `Referer` is delivered.
pub(crate) const HOME_HREF: &str = "?m=home&c=home&a=home";

/// The storefront entry target — the default store's home (spec §3.1:
/// absent `s=` → the default store).
pub(crate) const STORE_HREF: &str = "?m=shop&c=home";

/// The office entry target — the office landing (spec §3.2).
pub(crate) const OFFICE_HREF: &str = "?m=office&c=home";

/// The home controller — dispatches `m=home` requests on the `a` action.
pub struct HomeController;

impl HomeController {
    /// Route a request to the home controller's action.
    pub fn dispatch(req: &AppRequest) -> AppResponse {
        match req.action.as_deref() {
            // `a` absent or empty parses to `"home"` — the landing.
            Some("home") | None => landing(req),
            // The header language switcher — set `mshop_lang` and bounce
            // back to the referring page.
            Some("switch_lang") => switch_lang(req),
            Some(other) => unknown_action(req, other),
        }
    }
}

/// `a=home` (and the absent-`a` default): the landing page — the MyShop
/// wordmark + the links into the default store's storefront and the
/// office (spec §3.2). The launcher-card grid pattern (spec §4.5) carries
/// the two entry links.
fn landing(req: &AppRequest) -> AppResponse {
    let lang = req.lang;
    let content = html! {
        div class="home-landing" {
            div class="brand-wordmark" {
                i class="fa-solid fa-bag-shopping" {};
                (t(lang, "MyShop", "MyShop"))
            }
            p class="home-lede" {
                (t(lang, "The proof-of-concept storefront and office.",
                    "ตัวอย่างหน้าร้านและระบบจัดการ (Proof of Concept)."))
            }
            div class="cards" {
                div class="card" {
                    div class="card-title" {
                        i class="fa-solid fa-store" {};
                        (t(lang, "Storefront", "หน้าร้าน"))
                    }
                    p {
                        (t(lang, "Browse the default store's products.",
                            "ชมสินค้าของร้านค้าเริ่มต้น."))
                    }
                    a class="btn-primary" href=(maud::PreEscaped(STORE_HREF)) {
                        (t(lang, "Open the store", "เข้าหน้าร้าน"))
                    }
                }
                div class="card" {
                    div class="card-title" {
                        i class="fa-solid fa-sliders" {};
                        (t(lang, "Office", "สำนักงาน"))
                    }
                    p {
                        (t(lang, "Store settings, themes, and products.",
                            "ตั้งค่าร้านค้า ธีม และจัดการสินค้า"))
                    }
                    a class="btn-primary" href=(maud::PreEscaped(OFFICE_HREF)) {
                        (t(lang, "Open the office", "เข้าสำนักงาน"))
                    }
                }
            }
        }
    };
    AppResponse::html(html_page(
        lang,
        t(lang, "Home", "หน้าแรก"),
        req.session.as_ref(),
        content,
    ))
}

/// `a=switch_lang`: the header language switcher. `Set-Cookie`s the
/// request's target language (the `lang` param, `th`/`en`, case-
/// insensitive) to `mshop_lang`, then navigates back to the `Referer`
/// (the landing when no `Referer` is delivered). ADR-0008: an htmx
/// request gets `200 + Set-Cookie + HX-Redirect` on an empty body; a
/// classic request gets the 302 the no-JS browser follows. Mirrors
/// spider7's home controller `switch_lang` (re-prefixed).
fn switch_lang(req: &AppRequest) -> AppResponse {
    // The target language is the `lang` param; when it is absent or
    // unrecognized, fall back to toggling the current language (the switcher
    // chip always passes the target, so this is the defensive default).
    let lang_param = req.params.get("lang").map(|s| s.trim().to_lowercase());
    let target = match lang_param.as_deref() {
        Some("th") => Language::Th,
        Some("en") => Language::En,
        _ => Language::switcher(req.lang),
    };
    let cookie = format!("mshop_lang={}; Path=/", target.code());
    let referer = req.referer.clone().unwrap_or_else(|| HOME_HREF.to_string());
    if req.hx_request {
        AppResponse::html_hx("", Some(cookie), Some(referer))
    } else {
        AppResponse::redirect(referer, Some(cookie))
    }
}

/// An unknown `a` under the home controller: a 404 full page.
fn unknown_action(req: &AppRequest, action: &str) -> AppResponse {
    let lang = req.lang;
    eprintln!("myshop: home: unknown action '{action}'");
    let content = html! {
        div class="home-404" {
            h1 { "404" }
            p { (t(lang, "No such action.", "ไม่พบแอ็กชันนี้.")) }
        }
    };
    AppResponse::html_status(
        404,
        html_page(
            lang,
            t(lang, "Not found", "ไม่พบ"),
            req.session.as_ref(),
            content,
        ),
    )
}

/// A full-page render (the module's single `render_page` call site):
/// the landing chrome — wordmark + the entry links, the house
/// [`store_context::DEFAULT_THEME`] theme, no theme select (ticket 08's
/// per-surface shells, spec §4.5).
fn html_page(lang: Language, title: &str, session: Option<&Session>, fragment: Pre) -> String {
    render_page(
        lang,
        title,
        session,
        &PageShell::Landing,
        crate::framework::store_context::DEFAULT_THEME,
        None,
        fragment,
    )
    .into_string()
}
