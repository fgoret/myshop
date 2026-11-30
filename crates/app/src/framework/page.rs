//! The full-page HTML template for `app` — every page is rendered as a
//! complete document: the pinned `<head>` (charset, viewport, title, and the
//! local `/myshop/static/` asset links — `myshop.css`, Inter, Font
//! Awesome, htmx, and the deferred `table-observer.js` after it (the
//! list-table's on-demand chunk trigger); the two vendored
//! third-party libs — htmx and Font Awesome — are each carried in both their
//! minified and un-minified builds, and [`send_minified_libs`] picks which
//! pair the head references off the `MYSHOP_SEND_MINIFIED_LIBS` env var —
//! plus the synchronous
//! inline theme IIFE), the
//! `.site-header` top nav (the header brand — "MyShop" by default,
//! overridable per-module; the theme
//! `<select id="themeSelect">`; the header title or extra controls), and a
//! `<main>` that splices the view fragment next
//! to the `.flash-message` hook.
//!
//! Copied from spider7's `crates/app/src/framework/page.rs` (myshop-port
//! ticket 05), re-prefixed (`/myshop/static/` assets, `MYSHOP_*` env,
//! "MyShop" brand). Dropped from the spider7 copy, per spec §4.5:
//! the password eye-toggle and the bank/fo sidebar-accordion head
//! scripts (their targets — the login form and the module sub-navs —
//! are bank/fo chrome myshop does not carry; ticket 08 re-adds what the
//! shop/office surfaces need), and the header's session user name +
//! logout link (no auth, spec §3.3). Ticket 08 reshapes this shell into
//! the per-surface chrome (storefront / office / landing).
//!
//! The flash hook reads the session's flash message under the pinned tag
//! [`FLASH_TAG`] (`"flash"`) — the shop/office `do_*` POST actions set
//! their messages on this same tag.
//!
//! The theme is client-side only: the choice persists in the
//! browser's `localStorage` under the key `"theme"` and applies `data-theme`
//! and the `.dark` family class before first paint — the head IIFE is the
//! deliberate exception to the "HTMX-only JS" standing preference.
//!
//! The language is request-driven: the `mshop_lang` cookie parses
//! to [`AppRequest`]'s `lang`, which `render_page` renders into `<html lang>`
//! and the header's language switcher, and which every view label passes
//! through the framework [`t`] helper. The switcher toggles the cookie on the
//! server (the home controller's `a=switch_lang`) and bounces back to the
//! referring page.

use common::framework::language::Language;
use common::framework::session::Session;
use maud::html;

use crate::framework::i18n::t;

/// Maud 0.27's renderable type (`PreEscaped<String>`); the alias keeps the
/// ticket's "returns `Pre`" wording true.
pub type Pre = maud::Markup;

/// Concatenate render fragments into one [`Pre`] (bank 02): maud 0.27's
/// `Markup` is `PreEscaped<String>` and carries no `FromIterator`, so the
/// list screens (the ADR-0010 50-row chunks) build their row
/// fragments per-item and join them here. The join lands ahead of the
/// list screens (tickets 09 / 13), so the bin-target dead-code lint is
/// allowed until then.
#[allow(dead_code)]
pub fn join<I>(items: I) -> Pre
where
    I: IntoIterator<Item = Pre>,
{
    let s: String = items.into_iter().map(|i| i.0).collect();
    maud::PreEscaped(s)
}

/// The flash tag the page template reads (ticket 03 writes to the same tag).
pub const FLASH_TAG: &str = "flash";

/// The language switcher's action target (ticket 13) — the home controller's
/// `a=switch_lang`, which `Set-Cookie`s `mshop_lang` and bounces to `Referer`.
/// The template appends the target language's `&lang=<th|en>` (the current
/// language's opposite) and splices the whole href as `maud::PreEscaped`.
pub const SWITCH_LANG_HREF: &str = "?m=home&c=home&a=switch_lang";

/// The synchronous inline theme script (ticket 05), ported from the
/// dboards2026 `mgr-board.html` IIFE with the chart re-render hook dropped
/// (no myshop charts yet — marked at the drop point inside the script).
///
/// It must stay a synchronous `<head>` script: applying
/// `document.documentElement.dataset.theme` + the `.dark` family class
/// **before first paint** is what kills the light→dark flash, and the
/// `localStorage` read of the stored slug needs no DOM. The select's initial
/// `value` is set by this script from the resolved slug (no server-rendered
/// `selected` — the CGI process can't know the browser's storage).
pub const THEME_SCRIPT: &str = r##"
(function () {
  var KEY = "theme";
  var SLUGS = ["std-light", "std-dark", "nordic-chill", "earthy-botanical",
    "deep-ocean", "neo-brutalist", "monochrome-slate", "sunset-copper"];
  // Dark family — these get the .dark class (the family flag chart
  // palettes will key off, when charts land).
  var DARK_SLUGS = { "std-dark": 1, "nordic-chill": 1, "deep-ocean": 1,
    "monochrome-slate": 1, "sunset-copper": 1 };
  function applyTheme(slug) {
    document.documentElement.dataset.theme = slug;
    document.documentElement.classList.toggle("dark", !!DARK_SLUGS[slug]);
  }

  // Resolve the slug to apply on load: legacy "light"/"dark" values map to
  // the standards; a valid stored slug wins; otherwise fall back to the
  // system colour preference (first-visit default).
  var saved = localStorage.getItem(KEY);
  var slug;
  if (saved === "light") slug = "std-light";
  else if (saved === "dark") slug = "std-dark";
  else if (SLUGS.indexOf(saved) !== -1) slug = saved;
  else {
    var prefersDark = window.matchMedia && window.matchMedia("(prefers-color-scheme: dark)").matches;
    slug = prefersDark ? "std-dark" : "std-light";
  }
  applyTheme(slug);

  // The select lives in <body>: this IIFE runs in <head> (pre-paint), where
  // it is not parsed yet, so wire it on DOM-ready — the reference wires it
  // at end-of-body, where immediate wiring works. Syncs select.value from
  // the resolved slug (no server-rendered `selected`).
  function wireSelect() {
    var select = document.getElementById("themeSelect");
    if (!select) return;
    select.value = slug;
    select.addEventListener("change", function () {
      var next = select.value;
      if (SLUGS.indexOf(next) === -1) return;
      applyTheme(next);
      localStorage.setItem(KEY, next);
      // Chart re-render hook dropped here: the reference re-invoked four
      // per-chart renderers on theme change; myshop has no charts yet.
    });
  }
  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", wireSelect);
  } else {
    wireSelect();
  }
})();
"##;

/// Render a full HTML document around a view fragment.
///
/// `content` is a concrete [`Pre`] (`maud::Markup`) fragment (built with
/// `html!`) spliced raw via `(content)`; one concrete fragment type keeps
/// view composition simple (no `impl Render` boundary to document or
/// type-juggle).
///
/// `lang` drives `<html lang>` and the header's language switcher; it is
/// also threaded into every view fragment's labels by the caller. The
/// switcher chip links to `a=switch_lang&lang=<target>` where `<target>`
/// is the current language's opposite.
///
/// `header_extra`: an optional extra control rendered inside
/// `.header-controls` **before** the language switcher (the office layout's
/// store switcher rides the site top bar there; the landing passes `None`).
///
/// `brand`: an optional override of the top-left header brand text.
/// `None` keeps the product name "MyShop"; a surface may pass its
/// localized module name so the header identifies the surface in use.
/// The brand div's markup shape is unchanged (`div class="brand"`).
///
/// `header_title`: an optional replacement for the header's middle slot.
/// `Some(t)` renders `div class="header-title"` carrying `t` — the
/// screen's existing localized `title` string; `None` leaves the slot
/// empty (myshop has no session user name + logout link — no auth,
/// spec §3.3).
///
/// The env var name (the app's standing `MYSHOP_*_ENV` const pattern).
const SEND_MINIFIED_LIBS_ENV: &str = "MYSHOP_SEND_MINIFIED_LIBS";

/// The `MYSHOP_SEND_MINIFIED_LIBS` toggle (web-port 14): exactly `"1"`
/// serves the minified builds of the two vendored third-party libs (htmx
/// `htmx.min.js` + Font Awesome `all.min.css`); absent / empty / any other
/// value serves the un-minified pair (`htmx.js` + `all.css`) — the default,
/// so production keeps minified via Apache's `SetEnv
/// MYSHOP_SEND_MINIFIED_LIBS 1` (no Apache conf lives in the repo). Read at
/// the point of use inside [`render_page`] (the single asset-emission site).
fn send_minified_libs() -> bool {
    std::env::var(SEND_MINIFIED_LIBS_ENV)
        .map(|v| v == "1")
        .unwrap_or(false)
}

/// The two vendored third-party lib refs (web-port 14): the head's htmx
/// `<script>` and the Font Awesome `<link>` carry the minified or the
/// un-minified build off [`send_minified_libs`] — no argument, so every
/// call site (login, launcher, bank screens, 404) respects the var
/// automatically; the choice belongs to the template.
///
/// The caller finishes with `.into_string()` into `AppResponse::html(…)`.
pub fn render_page(
    lang: Language,
    title: &str,
    session: Option<&Session>,
    header_extra: Option<Pre>,
    brand: Option<&str>,
    header_title: Option<&str>,
    content: Pre,
) -> Pre {
    // Web-port 14: one decision point, the two asset refs off it — both
    // builds are vendored, so only the filename varies (the FA webfonts
    // are shared by both css variants and never swap).
    let minified = send_minified_libs();
    let fa_css = if minified {
        "/myshop/static/fontawesome/css/all.min.css"
    } else {
        "/myshop/static/fontawesome/css/all.css"
    };
    let htmx_js = if minified {
        "/myshop/static/htmx.min.js"
    } else {
        "/myshop/static/htmx.js"
    };
    let flash = session.and_then(|s| s.get_flash_message(FLASH_TAG));
    // `<html lang>` follows the request's language; any client-side i18n
    // (the theme select labels' document `lang` reads) keys off it.
    let html_lang = lang.code();
    // The switcher chip's target = the current language's opposite: an
    // English page offers "TH" (href `&lang=th`) and a Thai page offers "EN".
    let target = Language::switcher(lang);
    let switch_href = format!("{SWITCH_LANG_HREF}&lang={}", target.code());
    html! {
        (maud::DOCTYPE)
        html lang=(html_lang) {
            head {
                meta charset="utf-8";
                meta name="viewport" content="width=device-width, initial-scale=1.0";
                title { (title) }
                link rel="stylesheet" href="/myshop/static/css/myshop.css";
                link rel="stylesheet" href="/myshop/static/fonts/inter.css";
                // Noto Sans Thai (ticket 13) — the Thai-only @font-face subset;
                // the base stack in myshop.css lists it after Inter.
                link rel="stylesheet" href="/myshop/static/fonts/noto-thai.css";
                // Web-port 14: the FA css variant off MYSHOP_SEND_MINIFIED_LIBS
                // (`all.min.css` when exactly "1", the un-minified `all.css`
                // otherwise — the webfonts are shared by both).
                link rel="stylesheet" href=(maud::PreEscaped(fa_css));
                // Synchronous inline theme IIFE (ticket 05) — must run before
                // first paint, hence a plain (non-deferred) script in head.
                script { (maud::PreEscaped(THEME_SCRIPT)) }
                // Web-port 14: the htmx build off MYSHOP_SEND_MINIFIED_LIBS
                // (`htmx.min.js` when exactly "1", `htmx.js` otherwise).
                script src=(maud::PreEscaped(htmx_js)) defer {}
                // The list-table's on-demand chunk trigger (the ADR-0010
                // 2026-11-24 amendment) — deferred after htmx (document
                // order): it dispatches the sentinel's
                // `hx-trigger="intersect"` event on scroll proximity. A
                // no-op off list screens.
                script src="/myshop/static/table-observer.js" defer {}
            }
            body {
                header class="site-header" {
                    div class="brand" { (brand.unwrap_or("MyShop")) }
                    // `@if` is maud 0.27's control-flow spelling: a bare `if`
                    // emits a soft "should this be @if?" diagnostic whose
                    // stable-codegen `core::compile_error!` is shadowed by
                    // this workspace's `core` crate (E0433).
                    // The header title replaces the header's middle slot;
                    // `None` keeps the middle slot empty (the session user
                    // name + logout link are bank/fo login chrome myshop
                    // does not carry — spec §3.3, no auth).
                    @if let Some(t) = header_title {
                        div class="header-title" { (t) }
                    }
                    // Header controls (ticket 13): the language switcher chip
                    // (toggles the `mshop_lang` cookie on `a=switch_lang`, then
                    // bounces to the referring page) sits beside the theme
                    // selector — both work pre-login and post-login, since
                    // this header renders on every page.
                    div class="header-controls" {
                        // Bank 30: the bank layout's company-kind switcher
                        // (absent on non-bank pages — home / the bank 404
                        // pass `None`) renders here, before the language
                        // switcher, styled as `.theme-select`.
                        @if let Some(extra) = header_extra {
                            (extra)
                        }
                        // The chip shows the language to switch TO (the
                        // current language's opposite), so an English page
                        // offers "TH" and a Thai page offers "EN".
                        a class="lang-switch"
                           href=(maud::PreEscaped(switch_href.as_str()))
                           aria-label=(t(lang, "Change language", "เปลี่ยนภาษา")) {
                            i class="fa-solid fa-language" {};
                            (target.cde())
                        }
                        // Theme selector (ticket 05) — the 8 dboards reference
                        // options, in the reference's order; labels localized
                        // (ticket 13); the head IIFE sets its `value` from the
                        // resolved slug on load.
                        select id="themeSelect" class="theme-select" aria-label=(t(lang, "Theme", "ธีม")) {
                            option value="std-light" { (t(lang, "Standard Light", "มาตรฐาน (สว่าง)")) }
                            option value="std-dark" { (t(lang, "Standard Dark", "มาตรฐาน (มืด)")) }
                            option value="nordic-chill" { (t(lang, "Nordic Chill", "นอร์ดิก ชิลล์")) }
                            option value="earthy-botanical" { (t(lang, "Earthy Botanical", "เอิร์ธตี้ บอทานิคอล")) }
                            option value="deep-ocean" { (t(lang, "Deep Ocean", "มหาสมุทรลึก")) }
                            option value="neo-brutalist" { (t(lang, "Neo-Brutalist / Pop", "นีโอ-บรูทัลลิสต์ / โปป")) }
                            option value="monochrome-slate" { (t(lang, "Monochrome Slate", "โมโนโครม")) }
                            option value="sunset-copper" { (t(lang, "Sunset Copper", "ซันเซ็ต คอปเปอร์")) }
                        }
                    }
                }
                main {
                    div class="flash-message" { (flash.as_deref().unwrap_or_default()) }
                    (content)
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use common::framework::session::{SessionStore, SessionStrategy};

    /// A view fragment a controller would splice into the page.
    fn fragment() -> maud::Markup {
        html! {
            div class="home-fragment" {
                h1 { "Fragment Heading" }
                p { "fragment body" }
            }
        }
    }

    /// A session for the logged-in renders; a temp OnDisk dir so nothing
    /// touches the real sessions directory.
    fn session_with_flash(with_flash: bool) -> Session {
        let dir = std::env::temp_dir().join(format!("myshop_page_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let user = common::misc::logged_in::User {
            employee_number: "E001".into(),
            full_name: "Test User".into(),
            access_level_code: "1".into(),
            accessible_modules: vec![],
            external_employee: false,
        };
        let store = SessionStore::with_dir(SessionStrategy::OnDisk, dir.to_str().unwrap());
        let mut s = store.create(&user);
        if with_flash {
            s.set_immediate_message(FLASH_TAG, "Welcome back");
        }
        s
    }

    #[test]
    fn render_page_without_session_emits_document_and_assets_but_no_user_nav() {
        let html =
            render_page(Language::En, "Home", None, None, None, None, fragment()).into_string();
        // Document skeleton.
        assert!(html.starts_with("<!DOCTYPE html>"), "doctype: {html}");
        // Ticket 13: `<html lang>` reflects the request's language (en here),
        // and the header carries the language switcher chip — an English page
        // offers the *opposite* language ("TH") via `a=switch_lang&lang=th`.
        assert!(html.contains(r#"<html lang="en">"#), "html lang=en: {html}");
        assert!(
            html.contains(r##"href="?m=home&c=home&a=switch_lang&lang=th""##),
            "the en page's switcher offers th: {html}"
        );
        assert!(
            html.contains(r#"</i>TH</a>"#),
            "the switcher chip shows the target TH: {html}"
        );
        assert!(
            html.contains(r#"<meta charset="utf-8">"#),
            "charset: {html}"
        );
        assert!(
            html.contains(
                r#"<meta name="viewport" content="width=device-width, initial-scale=1.0">"#
            ),
            "viewport: {html}"
        );
        assert!(html.contains(r#"<title>Home</title>"#), "title: {html}");
        // The four local asset links.
        assert!(
            html.contains(r#"href="/myshop/static/css/myshop.css""#),
            "myshop.css: {html}"
        );
        assert!(
            html.contains(r#"href="/myshop/static/fonts/inter.css""#),
            "inter.css: {html}"
        );
        assert!(
            html.contains(r#"href="/myshop/static/fonts/noto-thai.css""#),
            "noto-thai.css: {html}"
        );
        // Web-port 14: with `MYSHOP_SEND_MINIFIED_LIBS` unset in the test
        // process the default is the un-minified pair — htmx `htmx.js` + the
        // FA `all.css` (the min twins are absent from this render).
        assert!(
            html.contains(r#"href="/myshop/static/fontawesome/css/all.css""#),
            "fontawesome (un-minified default): {html}"
        );
        assert!(
            !html.contains("all.min.css"),
            "the minified FA css must not be served by default: {html}"
        );
        assert!(
            html.contains(r#"src="/myshop/static/htmx.js" defer"#),
            "htmx (deferred): {html}"
        );
        assert!(
            !html.contains("htmx.min.js"),
            "the minified htmx must not be served by default: {html}"
        );
        // Bank 27: the on-demand chunk trigger script, deferred after htmx.
        assert!(
            html.contains(r#"src="/myshop/static/table-observer.js" defer"#),
            "table-observer.js (deferred, after htmx): {html}"
        );
        // Header + brand, flash hook, fragment.
        assert!(
            html.contains(r#"class="site-header""#),
            "site-header: {html}"
        );
        assert!(html.contains("MyShop"), "brand: {html}");
        assert!(
            html.contains(r#"<select id="themeSelect" class="theme-select" aria-label="Theme">"#),
            "theme select: {html}"
        );
        assert!(
            html.contains(r##"<option value="std-dark">Standard Dark</option>"##),
            "theme option slugs: {html}"
        );
        assert!(
            html.contains(r#"var KEY = "theme";"#) && html.contains("localStorage.getItem(KEY)"),
            "theme IIFE marker: {html}"
        );
        // The flash hook + fragment.
        assert!(
            html.contains(r#"class="flash-message""#),
            "flash hook: {html}"
        );
        assert!(html.contains("fragment body"), "fragment: {html}");
        // No session: no user name, no logout link.
        assert!(
            !html.contains("Test User"),
            "user name must be absent: {html}"
        );
        assert!(
            !html.contains("do_logout"),
            "logout link must be absent: {html}"
        );
    }

    /// Bank 30: a `header_extra` fragment renders inside
    /// `.header-controls` **before** the language switcher; `None` renders
    /// nothing (no stray control on the non-bank pages that pass it).
    #[test]
    fn render_page_header_extra_sits_before_the_lang_switch_in_the_header_controls() {
        let extra = html! {
            span class="header-extra-pin" { "extra-control" }
        };
        let html = render_page(
            Language::En,
            "Home",
            None,
            Some(extra.clone()),
            None,
            None,
            fragment(),
        )
        .into_string();
        // The extra sits inside the `.header-controls` box.
        let controls_start = html
            .find(r#"<div class="header-controls">"#)
            .expect("header-controls open");
        let controls_end = html[controls_start..]
            .find("</div>")
            .expect("header-controls close");
        let controls = &html[controls_start..controls_start + controls_end];
        assert!(
            controls.contains("extra-control"),
            "extra inside controls: {controls}"
        );
        // … and it precedes the language switcher chip.
        assert!(
            controls.find("header-extra-pin").expect("extra")
                < controls
                    .find(r#"class="lang-switch""#)
                    .expect("lang-switch"),
            "the extra precedes the lang switch: {controls}"
        );
        // `None` leaves no extra control.
        let html_none =
            render_page(Language::En, "Home", None, None, None, None, fragment()).into_string();
        assert!(
            !html_none.contains("extra-control"),
            "no extra: {html_none}"
        );
    }

    /// Bank 33: a `brand` override replaces the product name as the header
    /// brand text; the div's shape is unchanged (`div class="brand"`).
    /// `None` keeps "MyShop".
    #[test]
    fn render_page_brand_override_replaces_the_product_name() {
        let html = render_page(
            Language::En,
            "Home",
            None,
            None,
            Some("Bank"),
            None,
            fragment(),
        )
        .into_string();
        assert!(
            html.contains(r#"<div class="brand">Bank</div>"#),
            "the module-name brand: {html}"
        );
        assert!(
            !html.contains(r#"<div class="brand">MyShop</div>"#),
            "no product brand when overridden: {html}"
        );
        let html_default =
            render_page(Language::En, "Home", None, None, None, None, fragment()).into_string();
        assert!(
            html_default.contains(r#"<div class="brand">MyShop</div>"#),
            "the default brand: {html_default}"
        );
    }

    /// The `header_title` replaces the header's middle slot — the
    /// session user name + logout link are **absent from the markup
    /// entirely** (myshop has no auth chrome, spec §3.3; even with a
    /// session present). `None` leaves the middle slot empty.
    #[test]
    fn render_page_header_title_replaces_the_nav_links_slot() {
        let s = session_with_flash(false);
        let html = render_page(
            Language::En,
            "Home",
            Some(&s),
            None,
            None,
            Some("Report Title"),
            fragment(),
        )
        .into_string();
        assert!(
            html.contains(r#"<div class="header-title">Report Title</div>"#),
            "the header title: {html}"
        );
        // The negative side: no user span, no logout link, no nav-links.
        assert!(!html.contains("nav-links"), "no nav-links: {html}");
        assert!(!html.contains(r#"class="user""#), "no user span: {html}");
        assert!(!html.contains("do_logout"), "no logout link: {html}");
        // `None` leaves the middle slot empty, session or not.
        let html_default =
            render_page(Language::En, "Home", Some(&s), None, None, None, fragment()).into_string();
        assert!(
            !html_default.contains("nav-links"),
            "no nav-links: {html_default}"
        );
        assert!(
            !html_default.contains("Test User"),
            "no user name: {html_default}"
        );
    }

    /// Spec §3.3 — no auth: a session-bearing page carries the flash hook
    /// but no user name and no logout link in the header.
    #[test]
    fn render_page_with_session_carries_no_user_name_or_logout_chrome() {
        let s = session_with_flash(false);
        let html =
            render_page(Language::En, "Home", Some(&s), None, None, None, fragment()).into_string();
        assert!(!html.contains("Test User"), "user name absent: {html}");
        assert!(!html.contains("do_logout"), "logout link absent: {html}");
    }

    /// Ticket 13: a Thai request renders `<html lang="th">`, the switcher chip
    /// offers the opposite language ("EN", `&lang=en`), and the header's
    /// chrome labels localize (logout title, theme `aria-label` + option).
    #[test]
    fn render_page_th_localizes_the_header_chrome_and_switcher_target() {
        let s = session_with_flash(false);
        let html =
            render_page(Language::Th, "Home", Some(&s), None, None, None, fragment()).into_string();
        assert!(html.contains(r#"<html lang="th">"#), "html lang=th: {html}");
        // The Thai page's switcher offers the opposite language, EN.
        assert!(
            html.contains(r##"href="?m=home&c=home&a=switch_lang&lang=en""##),
            "the th page's switcher offers en: {html}"
        );
        assert!(
            html.contains(r#"</i>EN</a>"#),
            "the switcher chip shows the target EN: {html}"
        );
        // The header's chrome labels localize.
        assert!(
            html.contains(r#"aria-label="ธีม""#),
            "the theme select's aria-label is Thai: {html}"
        );
        assert!(
            html.contains(r##"<option value="std-dark">มาตรฐาน (มืด)</option>"##),
            "the theme option labels are Thai: {html}"
        );
    }

    #[test]
    fn render_page_with_session_shows_flash_message_under_pinned_tag() {
        let s = session_with_flash(true);
        let html =
            render_page(Language::En, "Home", Some(&s), None, None, None, fragment()).into_string();
        assert!(html.contains("Welcome back"), "flash text: {html}");
        // The message lives inside the flash div.
        let start = html
            .find(r#"class="flash-message""#)
            .and_then(|i| html[i..].find('>').map(|j| j + i + 1));
        let start = start.expect("flash div open");
        let end = html[start..].find("</div>").expect("flash div close");
        assert!(html[start..start + end].contains("Welcome back"));
    }

    #[test]
    fn render_page_with_session_and_no_flash_keeps_an_empty_flash_div() {
        let s = session_with_flash(false);
        let html =
            render_page(Language::En, "Home", Some(&s), None, None, None, fragment()).into_string();
        assert!(
            html.contains(r#"<div class="flash-message"></div>"#),
            "empty flash div must stay in the DOM: {html}"
        );
    }
}
