//! The office controller — the office's `c`/`a` dispatch
//! (myshop-port ticket 08 shell; ticket 12 screens; spec §3.2).
//!
//! - `c=home` (and the absent/empty-`c` default): the office landing —
//!   the current store + the launcher cards into settings / themes /
//!   products (the products screen lands in ticket 13; its href is
//!   ready).
//! - `c=settings`: the store settings form (`store_name`,
//!   `business_name`, `currency`, `support_email`), prefilled from the
//!   resolved store's `stores` row.
//! - `c=settings` + `a=do_save`: the validated save (spec §3.2 —
//!   non-empty, the currency shape, the email shape;
//!   [`crate::office::settings`]) — the office writes `stores`
//!   (spec §5).
//! - `c=themes`: the theme picker — the six available store themes
//!   (the five Standard keys + `default`) as CSS-variable
//!   palette swatches, the store's current pick marked.
//! - `c=themes` + `a=do_select`: the `theme_settings` upsert for the
//!   resolved store (the `UNIQUE(store_id)` row —
//!   [`crate::office::themes::upsert`]).
//! - any other `c`: a 404 full page on the office shell.
//!
//! **The ADR-0008 wire (the ticket-10/11 shape, both actions):**
//! - **success** — the one-shot flash + the redirect back to the
//!   screen: the classic wire is the 302 + `Set-Cookie` (the flash
//!   rides the full-page hook on the landed page); the htmx wire is
//!   the ADR-0008 navigation shape — 200 + `Set-Cookie` +
//!   `HX-Redirect` on the empty body (htmx navigates the whole page).
//! - **failure** (a validation / write error) — classic: the 302 +
//!   `Set-Cookie` (the joined errors flash on the hook); htmx: 200 +
//!   `Set-Cookie` + the region fragment alone (the in-view
//!   `flash-message error` box + the re-prefilled values — the
//!   spider7 `banks_controller` shape, ticket-11's `#checkout-region`
//!   wire). Both wires carry the exact `Set-Cookie` write-back.
//!
//! The office theme is the visitor's local choice (spec §4.6): the
//! server always renders `default` (light) — the head IIFE
//! ([`crate::framework::page::OFFICE_THEME_SCRIPT`]) applies the stored
//! `dark` pre-paint and persists the select's changes.
//!
//! Provenance: the store dimension is the shared
//! [`crate::framework::store_context`] (spec §3.2: the same `s=`
//! selector + switcher); the no-DB degrade follows spider7's
//! access-layer convention (never a 500); the flash write reuses
//! [`crate::shop::cart::save_flash`] (the app's one-shot framework
//! flash seam, ticket 10).

use chrono::Utc;
use common::database::connection::Database;
use common::framework::language::Language;
use core::models::shop::store::Store;
use maud::html;

use crate::framework::i18n::t;
use crate::framework::page::{render_page, PageShell, Pre};
use crate::framework::request::AppRequest;
use crate::framework::response::AppResponse;
use crate::framework::session_bag::session_cookie;
use crate::framework::store_context;
use crate::office::{settings, themes, views};
use crate::shop::cart::save_flash;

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
        let ctx = OfficeEnv::new(req);
        match req.controller.as_deref() {
            // `c` absent or empty parses to `"home"` — the office landing.
            Some("home") | None => home(ctx),
            Some("settings") => settings_screen(ctx),
            Some("themes") => themes_screen(ctx),
            Some(other) => unknown_controller(ctx, other),
        }
    }
}

/// The office's request env (the ticket-09 `ShopEnv` shape): the
/// request's DB open (the no-DB degrade — every DB failure lands
/// `None`, never a 500), the `s=` resolved store (spec §3.2: the same
/// selector as the storefront), and the header's store switcher (built
/// once per request from the published stores).
pub(crate) struct OfficeEnv<'a> {
    req: &'a AppRequest,
    db: Option<Database>,
    store: Option<Store>,
    switcher: Option<Pre>,
}

impl<'a> OfficeEnv<'a> {
    fn new(req: &'a AppRequest) -> Self {
        let mut db = store_context::open_db(&req.site_name);
        let store = db
            .as_mut()
            .and_then(|d| store_context::resolve_store(d, req.params.get("s").map(|s| s.as_str())));
        let switcher = db
            .as_mut()
            .and_then(|d| store_switcher(req.lang, d, store.as_ref()));
        Self {
            req,
            db,
            store,
            switcher,
        }
    }

    fn lang(&self) -> Language {
        self.req.lang
    }

    fn render(&self, title: &str, content: Pre) -> String {
        render_page(
            self.lang(),
            title,
            self.req.session.as_ref(),
            &PageShell::Office,
            OFFICE_THEME,
            self.switcher.clone(),
            content,
        )
        .into_string()
    }

    /// The resolved store's pinned theme key (the `c=themes` picker's
    /// current-mark source; the `default` house fallback on the no-DB /
    /// no-store degrade and for a store without a settings row — spec
    /// §4.6).
    fn current_theme(&mut self) -> String {
        self.db
            .as_mut()
            .and_then(|d| self.store.as_ref().map(|s| store_context::theme_key(d, s)))
            .unwrap_or_else(|| store_context::DEFAULT_THEME.to_string())
    }

    /// The success wire (both actions): the flash + the redirect —
    /// classic 302 / htmx 200 + `HX-Redirect`, the exact `Set-Cookie`
    /// write-back (ADR-0008).
    fn success(&self, flash: &str, target: String) -> AppResponse {
        let cookie = session_cookie(&save_flash(self.req, Some(flash)));
        if self.req.hx_request {
            AppResponse::html_hx("", Some(cookie), Some(target))
        } else {
            AppResponse::redirect(target, Some(cookie))
        }
    }

    /// The failure wire (both actions): the flash — classic 302 (the
    /// errors ride the full-page hook) / htmx the region fragment alone
    /// (the in-view error box, ADR-0008), the exact `Set-Cookie`
    /// write-back.
    fn failure(&self, flash: &str, target: String, fragment: Pre) -> AppResponse {
        let cookie = session_cookie(&save_flash(self.req, Some(flash)));
        if self.req.hx_request {
            AppResponse::html_hx(fragment.into_string(), Some(cookie), None)
        } else {
            AppResponse::redirect(target, Some(cookie))
        }
    }
}

/// The flash both write actions carry when the request resolves no
/// store (the no-DB degrade — the ticket-11 "no store" copy the
/// office's two actions share, one seam).
fn no_store_flash(lang: Language) -> String {
    t(lang, "No store is available.", "ไม่พบร้านที่จะแก้ไข").to_string()
}

/// The office's store switcher (spec §3.2): the published stores as the
/// top-bar `<select id="storeSwitch">` (the `header_extra` slot, before
/// the language switcher), the current store's option `selected`
/// (server-rendered — the switcher's value is request state, unlike the
/// theme select's browser-local state). The head IIFE wires the change
/// (ticket 08). `None` when no store is published — a zero-option
/// switcher is useless, and the no-DB degrade carries no switcher.
fn store_switcher(lang: Language, db: &mut Database, current: Option<&Store>) -> Option<Pre> {
    let stores = store_context::published_stores(db).unwrap_or_default();
    if stores.is_empty() {
        return None;
    }
    let current_slug = current.map(|s| s.store_slug.clone());
    Some(html! {
        select id="storeSwitch" class="store-switch"
               aria-label=(t(lang, "Store", "ร้านค้า")) {
            @for s in &stores {
                @if current_slug.as_deref() == Some(s.store_slug.as_str()) {
                    option value=(s.store_slug.clone()) selected=("selected") {
                        (s.store_name.clone())
                    }
                } @else {
                    option value=(s.store_slug.clone()) {
                        (s.store_name.clone())
                    }
                }
            }
        }
    })
}

/// `c=home` (and the absent-`c` default): the office landing (spec
/// §3.2) — the current store + the launcher cards into the settings /
/// themes / products screens (products is ticket 13; its href is ready
/// and 404s gracefully until then).
fn home(ctx: OfficeEnv) -> AppResponse {
    let lang = ctx.lang();
    AppResponse::html(ctx.render(
        t(lang, "Office", "สำนักงาน"),
        views::home(lang, ctx.store.as_ref()),
    ))
}

/// `c=settings` (spec §3.2, ticket 12): the absent-`a` / unknown-`a`
/// arm is the settings page; `a=do_save` is the validated save.
fn settings_screen(ctx: OfficeEnv) -> AppResponse {
    match ctx.req.action.as_deref() {
        Some("do_save") => save_settings(ctx),
        _ => {
            let lang = ctx.lang();
            let values = settings::SettingsValues::of(ctx.store.as_ref());
            AppResponse::html(ctx.render(
                t(lang, "Store settings", "การตั้งค่าร้าน"),
                views::settings(lang, ctx.store.as_ref(), &values, None),
            ))
        }
    }
}

/// `c=settings` + `a=do_save` (spec §3.2): the validated save to
/// `stores` — non-empty, the currency shape, the email shape
/// ([`settings::validate`]); a store-less request (the no-DB degrade)
/// flashes the "no store" arm without writing.
fn save_settings(mut ctx: OfficeEnv) -> AppResponse {
    let lang = ctx.lang();
    let get = |k: &str| {
        ctx.req
            .params
            .get(k)
            .map(|s| s.trim().to_string())
            .unwrap_or_default()
    };
    let values = settings::SettingsValues {
        store_name: get("store_name"),
        business_name: get("business_name"),
        currency: get("currency"),
        support_email: get("support_email"),
    };
    let target = views::office_c_href("settings", ctx.store.as_ref());

    let outcome = match ctx.store.as_mut() {
        None => {
            eprintln!("myshop: office: do_save without a resolved store → the no-store arm");
            Err(no_store_flash(lang))
        }
        Some(store) => {
            let errors = settings::validate(lang, &values);
            if errors.is_empty() {
                match settings::save(
                    ctx.db.as_mut().expect("the store resolved from this db"),
                    store,
                    &values,
                    Utc::now().naive_local(),
                ) {
                    Ok(()) => Ok(t(lang, "Settings saved.", "บันทึกการตั้งค่าแล้ว").to_string()),
                    Err(e) => {
                        eprintln!("myshop: office: the settings save failed: {}", e.msg);
                        Err(t(
                            lang,
                            "Settings could not be saved.",
                            "ไม่สามารถบันทึกการตั้งค่าได้",
                        )
                        .to_string())
                    }
                }
            } else {
                Err(errors.join(" "))
            }
        }
    };

    // The outcome is decided (the borrow ends); re-render the fragments
    // off the env.
    match outcome {
        Ok(flash) => ctx.success(&flash, target),
        Err(flash) => ctx.failure(
            &flash,
            target,
            views::settings_region(lang, ctx.store.as_ref(), Some(&flash), &values),
        ),
    }
}

/// `c=themes` (spec §3.2, ticket 12): the absent-`a` / unknown-`a` arm
/// is the picker; `a=do_select` is the `theme_settings` upsert.
fn themes_screen(mut ctx: OfficeEnv) -> AppResponse {
    match ctx.req.action.as_deref() {
        Some("do_select") => select_theme(ctx),
        _ => {
            let lang = ctx.lang();
            let current = ctx.current_theme();
            AppResponse::html(ctx.render(
                t(lang, "Store theme", "ธีมของร้าน"),
                views::themes(lang, ctx.store.as_ref(), &current, None),
            ))
        }
    }
}

/// `c=themes` + `a=do_select` (spec §3.2): the POST's `theme` key is
/// validated against the picker's catalog; a valid key upserts the
/// resolved store's `theme_settings` row (the storefront's next render
/// picks the new key up — no cache, spec §4.6). A store-less request
/// flashes the "no store" arm without writing.
fn select_theme(mut ctx: OfficeEnv) -> AppResponse {
    let lang = ctx.lang();
    let key = ctx
        .req
        .params
        .get("theme")
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .unwrap_or("");
    let target = views::office_c_href("themes", ctx.store.as_ref());

    let unknown = t(lang, "Unknown theme.", "ไม่พบธีมนี้");
    let outcome = match (ctx.store.as_ref(), themes::is_available(key)) {
        (None, _) => {
            eprintln!("myshop: office: do_select without a resolved store → the no-store arm");
            Err(no_store_flash(lang))
        }
        (_, false) => {
            eprintln!("myshop: office: do_select with the unknown theme key '{key}'");
            Err(unknown.to_string())
        }
        (Some(store), true) => match themes::upsert(
            ctx.db.as_mut().expect("the store resolved from this db"),
            store.id,
            key,
            Utc::now().naive_local(),
        ) {
            Ok(()) => Ok(format!(
                "{} {}",
                t(lang, "Theme set to", "ตั้งค่าธีมเป็น"),
                themes::label(key, lang)
            )),
            Err(e) => {
                eprintln!("myshop: office: the theme upsert failed: {}", e.msg);
                Err(t(lang, "Theme could not be saved.", "ไม่สามารถบันทึกธีมได้").to_string())
            }
        },
    };

    let current = ctx.current_theme();
    match outcome {
        Ok(flash) => ctx.success(&flash, target),
        Err(flash) => ctx.failure(
            &flash,
            target,
            views::themes_region(lang, ctx.store.as_ref(), &current, Some(&flash)),
        ),
    }
}

/// An unknown `c` under the office controller: a 404 full page on the
/// office shell (the store dimension still resolves — the 404 reads in
/// the office chrome; `c=products` takes this arm until ticket 13).
fn unknown_controller(ctx: OfficeEnv, controller: &str) -> AppResponse {
    let lang = ctx.lang();
    eprintln!("myshop: office: unknown controller '{controller}'");
    let content = html! {
        div class="office-404" {
            h1 { "404" }
            p { (t(lang, "No such screen.", "ไม่พบหน้านี้.")) }
        }
    };
    AppResponse::html_status(404, ctx.render(t(lang, "Not found", "ไม่พบ"), content))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spawn(req_query: &str, extra: &[(&str, &str)]) -> AppRequest {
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
            ]
            .into_iter()
            .chain(extra.iter().map(|(k, v)| (k.to_string(), v.to_string()))),
            "",
        )
    }

    fn status_of(resp: &AppResponse) -> u16 {
        match resp {
            AppResponse::Html { status, .. } | AppResponse::Binary { status, .. } => *status,
            AppResponse::Redirect { .. } => 302,
        }
    }

    /// The `c` dispatch on the no-DB degrade (spec §3.2): `c` absent /
    /// empty → the office landing, the settings / themes screens render
    /// their no-store shapes, `c=products` (ticket 13) and an unknown
    /// `c` take the 404 arm.
    #[test]
    fn the_c_dispatch_defaults_to_home_and_404s_unknown_controllers() {
        assert_eq!(
            status_of(&OfficeController::dispatch(&spawn("m=office", &[]))),
            200,
            "absent c → home"
        );
        assert_eq!(
            status_of(&OfficeController::dispatch(&spawn("m=office&c=", &[]))),
            200,
            "empty c → home"
        );
        assert_eq!(
            status_of(&OfficeController::dispatch(&spawn(
                "m=office&c=settings",
                &[]
            ))),
            200,
            "settings degrade"
        );
        assert_eq!(
            status_of(&OfficeController::dispatch(&spawn(
                "m=office&c=themes",
                &[]
            ))),
            200,
            "themes degrade"
        );
        assert_eq!(
            status_of(&OfficeController::dispatch(&spawn(
                "m=office&c=products",
                &[]
            ))),
            404,
            "products is ticket 13"
        );
        assert_eq!(
            status_of(&OfficeController::dispatch(&spawn(
                "m=office&c=nosuch",
                &[]
            ))),
            404,
            "unknown c → 404"
        );
    }

    /// The no-DB office shell: the light theme attribute + the
    /// light/dark select + the head IIFE; no store switcher (the no-DB
    /// degrade carries no switcher).
    #[test]
    fn the_no_db_office_shell_carries_the_theme_select_and_the_iife() {
        let resp = OfficeController::dispatch(&spawn("m=office&c=home", &[]));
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

    /// The no-DB settings screen: the 200 degrade — the `#settings-
    /// region` card with the empty-prefilled fields, the store-less
    /// `do_save` answers the 302 + the guest session's `Set-Cookie`
    /// (the flash rides the session back to the landed page).
    #[test]
    fn the_no_db_settings_screen_degrades_the_form_and_the_save_shape() {
        let dir = std::env::temp_dir().join(format!(
            "myshop_office_settings_no_db_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dir = dir.to_str().unwrap().to_string();

        let resp = OfficeController::dispatch(&spawn(
            "m=office&c=settings",
            &[("MYSHOP_SESSIONS_DIR", dir.as_str())],
        ));
        let AppResponse::Html { status, body, .. } = resp else {
            panic!("expected the Html arm: {resp:?}");
        };
        assert_eq!(status, 200, "the no-DB settings page is a 200");
        assert!(
            body.contains(r#"id="settings-region""#)
                && body.contains(r#"action="?m=office&c=settings&a=do_save""#)
                && body.contains(r#"name="store_name" type="text" value="""#)
                && body.contains(r#"name="currency" type="text" value="""#),
            "the empty-prefilled form card: {body}"
        );

        // The store-less save: the classic 302 to the bare settings
        // screen + the guest session's write-back.
        let resp = OfficeController::dispatch(&spawn(
            "m=office&c=settings&a=do_save&store_name=A&business_name=B&currency=THB&support_email=a@b.co",
            &[("MYSHOP_SESSIONS_DIR", dir.as_str())],
        ));
        let AppResponse::Redirect { url, set_cookie } = resp else {
            panic!("expected the Redirect arm: {resp:?}");
        };
        assert_eq!(url, "?m=office&c=settings", "the no-store target: {url}");
        let cookie = set_cookie.expect("the session write-back rides the cookie");
        assert!(
            cookie.starts_with("mshop=") && cookie.ends_with("; Path=/; HttpOnly"),
            "the mshop guest-session cookie: {cookie}"
        );

        // The store-less htmx save: the 200 + the region fragment alone
        // (the failure wire — the no-store degrade lands the in-view
        // error box, ADR-0008); the empty-body HX-Redirect navigation
        // shape is the live-DB success's, pinned by the spawn test.
        let mut req = spawn(
            "m=office&c=settings&a=do_save&store_name=A",
            &[("MYSHOP_SESSIONS_DIR", dir.as_str())],
        );
        req.hx_request = true;
        let resp = OfficeController::dispatch(&req);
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
        assert!(set_cookie.is_some(), "the htmx wire carries the cookie");
        assert!(
            hx_redirect.is_none(),
            "the failure wire carries no navigation: {hx_redirect:?}"
        );
        assert!(
            body.contains(r#"id="settings-region""#)
                && body.contains(r#"class="flash-message error""#)
                && body.contains("No store is available."),
            "the in-region error fragment: {body}"
        );
    }

    /// The no-DB themes screen: the 200 degrade — the `#themes-region`
    /// swatch grid (the six catalog keys, `default` marked current —
    /// the no-store fallback) + the store-less `do_select`'s 302 /
    /// htmx shapes.
    #[test]
    fn the_no_db_themes_screen_degrades_the_picker_and_the_select_shape() {
        let dir =
            std::env::temp_dir().join(format!("myshop_office_themes_no_db_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dir = dir.to_str().unwrap().to_string();

        let resp = OfficeController::dispatch(&spawn(
            "m=office&c=themes",
            &[("MYSHOP_SESSIONS_DIR", dir.as_str())],
        ));
        let AppResponse::Html { status, body, .. } = resp else {
            panic!("expected the Html arm: {resp:?}");
        };
        assert_eq!(status, 200, "the no-DB themes page is a 200");
        assert!(
            body.contains(r#"id="themes-region""#)
                && body.contains(r#"action="?m=office&c=themes&a=do_select""#),
            "the picker card: {body}"
        );
        for key in [
            "default", "altura", "sundial", "pepita", "hedgerow", "kinema",
        ] {
            // The no-store degrade marks `default` current (the house
            // fallback) — its tile carries the `is-active` class.
            let class = if key == "default" {
                "theme-swatch is-active"
            } else {
                "theme-swatch"
            };
            assert!(
                body.contains(&format!(r#"<label class="{class}" data-theme="{key}">"#)),
                "the swatch tile {key}: {body}"
            );
            assert!(
                body.contains(&format!(r#"name="theme" value="{key}""#)),
                "the radio {key}: {body}"
            );
        }
        // The no-store degrade marks `default` current (the house
        // fallback — the census-less picker's baseline).
        assert!(
            body.contains(r#"<label class="theme-swatch is-active" data-theme="default">"#),
            "the default swatch is marked current: {body}"
        );

        // The store-less select: the classic 302 + the guest session's
        // write-back.
        let resp = OfficeController::dispatch(&spawn(
            "m=office&c=themes&a=do_select&theme=kinema",
            &[("MYSHOP_SESSIONS_DIR", dir.as_str())],
        ));
        let AppResponse::Redirect { url, set_cookie } = resp else {
            panic!("expected the Redirect arm: {resp:?}");
        };
        assert_eq!(url, "?m=office&c=themes", "the no-store target: {url}");
        assert!(
            set_cookie
                .as_deref()
                .is_some_and(|c| c.starts_with("mshop=")),
            "the mshop guest-session cookie"
        );

        // The htmx select of the unknown key: the 200 fragment with the
        // in-view error box (the no-store arm flashes first — the store
        // resolution precedes the key check).
        let mut req = spawn(
            "m=office&c=themes&a=do_select&theme=nosuch",
            &[("MYSHOP_SESSIONS_DIR", dir.as_str())],
        );
        req.hx_request = true;
        let resp = OfficeController::dispatch(&req);
        let AppResponse::Html { status, body, .. } = resp else {
            panic!("expected the Html arm: {resp:?}");
        };
        assert_eq!(status, 200);
        assert!(
            body.starts_with(r#"<div id="themes-region">"#)
                && body.contains(r#"class="flash-message error""#)
                && body.contains("No store is available."),
            "the no-store fragment: {body}"
        );
    }
}
