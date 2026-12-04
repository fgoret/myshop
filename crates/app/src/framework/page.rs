//! The full-page HTML template for `app` — every page is rendered as a
//! complete document: the pinned `<head>` (charset, viewport, title, the
//! generated PNG mark — `logo/myshop-64.png` favicon + the
//! `og:site_name` / `og:image` metas — and the local `/myshop/static/`
//! asset links: `myshop.css`, Inter, Noto Sans Thai, Font Awesome, htmx,
//! and the deferred `table-observer.js` after it (the list-table's
//! on-demand chunk trigger); the two vendored third-party libs — htmx and
//! Font Awesome — are each carried in both their minified and un-minified
//! builds, and [`send_minified_libs`] picks which pair the head references
//! off the `MYSHOP_SEND_MINIFIED_LIBS` env var — plus, on office pages
//! only, the synchronous inline office theme IIFE), the `.site-header`
//! top bar (the MyShop wordmark — Inter 600 + the `fa-bag-shopping` mark,
//! spec §4.5; the wordmark is a home-link chip, myshop-ui 02; the
//! storefront's store-name context label; the header
//! controls: the extra control — the office store switcher — before the
//! language switcher, and the office light/dark theme `<select
//! id="themeSelect">` on office pages), and a `<main>` that splices the
//! view fragment next to the `.flash-message` hook.
//!
//! Copied from spider7's `crates/app/src/framework/page.rs` (myshop-port
//! ticket 05), re-prefixed (`/myshop/static/` assets, `MYSHOP_*` env,
//! "MyShop" brand) and reshaped in ticket 08 into the per-surface chrome
//! (spec §4.5): the spider7 8-slug visitor theme select + IIFE becomes the
//! two-surface model —
//! - **storefront** (`[PageShell::Storefront]`): the store's pinned theme
//!   arrives server-rendered as the `<html data-theme>` attribute (the
//!   `theme_settings` lookup, resolved by the shop module); no theme
//!   select, no IIFE, no `localStorage` write — the office preference
//!   cannot leak into the storefront;
//! - **office** (`[PageShell::Office]`): light/dark select,
//!   `localStorage` persistence + pre-paint application via the
//!   spider7-mechanism IIFE ([`OFFICE_THEME_SCRIPT`]), the store switcher
//!   as the `header_extra` slot;
//! - **landing** (`[PageShell::Landing]`): wordmark + the entry links
//!   (the content fragment), the house `default` theme, no select.
//!
//! The flash hook reads the session's flash message under the pinned tag
//! [`FLASH_TAG`] (`"flash"`) — the shop/office `do_*` POST actions set
//! their messages on this same tag.
//!
//! The language is request-driven: the `mshop_lang` cookie parses to
//! [`AppRequest`]'s `lang`, which `render_page` renders into `<html lang>`
//! and the header's language switcher, and which every view label passes
//! through the framework [`t`] helper. The switcher toggles the cookie on
//! the server (the home controller's `a=switch_lang`) and bounces back to
//! the referring page.

use common::framework::language::Language;
use common::framework::session::Session;
use maud::html;

use crate::framework::i18n::t;

/// Maud 0.27's renderable type (`PreEscaped<String>`); the alias keeps the
/// ticket's "returns `Pre`" wording true.
pub type Pre = maud::Markup;

/// Concatenate render fragments into one [`Pre`] (bank 02): maud 0.27's
/// `Markup` is `PreEscaped<String>` and carries no `FromIterator`, so the
/// list screens (the ADR-0010 50-row chunks) build their row fragments
/// per-item and join them here.
// The join lands ahead of the list screens (tickets 09 / 12), so the
// bin-target dead-code lint is allowed until then.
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

/// The application's home (the `m=home` landing, spec §4.5) — the
/// `.site-header` brand chip's link target (ticket myshop-ui 02).
pub const SITE_HOME_HREF: &str = "?m=home&c=home&a=home";

/// The office light/dark theme script (ticket 08; the spider7-mechanism
/// head IIFE reshaped for the two-surface model, spec §4.6):
///
/// - **pre-paint resolution** — a synchronous `<head>` script applies the
///   stored office preference (`localStorage` key `"theme"`, `default` /
///   `dark`) to `document.documentElement` **before first paint** (the
///   `data-theme` attribute + the `.dark` family class), so the
///   light→dark flash is killed; on a first visit (no stored value) the
///   system colour preference decides (`dark` when the OS asks for dark,
///   else `default`) — spider7's IIFE fallback, adapted to the two
///   office slugs; the server-rendered attribute (`default`) stays the
///   no-JS baseline.
/// - **select persistence** — the `<select id="themeSelect">` (body,
///   parsed after this head script runs) is wired on DOM-ready: its
///   `value` syncs from the resolved slug (no server-rendered
///   `selected` — the CGI process can't know the browser's storage), and
///   a change re-applies + persists.
/// - **store switcher wiring** — the office header's `<select
///   id="storeSwitch">` (the `header_extra` slot, spec §3.2) navigates to
///   `?m=office&c=home&s=<slug>` on change.
///
/// Storefront and landing pages carry no IIFE at all: the store's pinned
/// theme is the server-rendered `data-theme` attribute, and nothing on
/// those surfaces reads or writes the `"theme"` `localStorage` key — the
/// office light/dark preference cannot leak into the storefront (the
/// ADR-0001 two-surface model).
pub const OFFICE_THEME_SCRIPT: &str = r##"
(function () {
  var KEY = "theme";
  var SLUGS = ["default", "dark"];
  function apply(slug) {
    document.documentElement.dataset.theme = slug;
    document.documentElement.classList.toggle("dark", slug === "dark");
  }

  // Pre-paint: the stored office preference wins; on a first visit the
  // system colour preference decides (spider7's IIFE fallback, the two
  // office slugs); the server-rendered attribute ("default") is the no-JS
  // baseline this pre-paint step overrides.
  var saved = localStorage.getItem(KEY);
  var slug;
  if (SLUGS.indexOf(saved) !== -1) slug = saved;
  else {
    var prefersDark = window.matchMedia &&
      window.matchMedia("(prefers-color-scheme: dark)").matches;
    slug = prefersDark ? "dark" : "default";
  }
  apply(slug);

  // The selects live in <body>: this IIFE runs in <head> (pre-paint),
  // where they are not parsed yet, so wire them on DOM-ready.
  function wire() {
    var select = document.getElementById("themeSelect");
    if (select) {
      select.value = slug;
      select.addEventListener("change", function () {
        var next = select.value;
        if (SLUGS.indexOf(next) === -1) return;
        apply(next);
        localStorage.setItem(KEY, next);
      });
    }
    var sw = document.getElementById("storeSwitch");
    if (sw) {
      sw.addEventListener("change", function () {
        location.search = "?m=office&c=home&s=" + encodeURIComponent(sw.value);
      });
    }
  }
  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", wire);
  } else {
    wire();
  }
})();
"##;

/// The surface chrome the shell renders (spec §4.5, ticket 08):
///
/// - [`PageShell::Storefront`] — the MyShop wordmark, the **store name as
///   the current-context label** (`div.header-title`), the `en`/`th`
///   switcher; **no theme select** — the store's pinned theme arrives
///   server-rendered as the `<html data-theme>` attribute (ADR-0001).
/// - [`PageShell::Office`] — the wordmark, the **light/dark theme select**
///   (`localStorage`, the [`OFFICE_THEME_SCRIPT`] IIFE, spec §4.6), the
///   `en`/`th` switcher, and the store switcher as the `header_extra`
///   slot (spec §3.2; the office controller builds it from the published
///   stores).
/// - [`PageShell::Landing`] — the wordmark + the entry links (the content
///   fragment), the house `default` theme, no select.
pub enum PageShell<'a> {
    /// The storefront surface; `store_name` is the resolved store's
    /// `store_name` (the no-DB / no-store degrade is the module's
    /// localized placeholder label).
    Storefront { store_name: &'a str },
    /// The office surface.
    Office,
    /// The landing surface.
    Landing,
}

impl PageShell<'_> {
    /// The office surface is the only one that carries the theme select +
    /// the head IIFE (spec §4.6).
    pub fn is_office(&self) -> bool {
        matches!(self, Self::Office)
    }
}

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
/// `shell` selects the surface chrome (see [`PageShell`]); `theme` is the
/// resolved theme key rendered as the `<html data-theme>` attribute — the
/// storefront passes the store's `theme_settings` key (the `default`
/// fallback when the store has no settings row, spec §4.6), the office
/// passes `default` (the IIFE may override to `dark` pre-paint from
/// `localStorage`), the landing passes `default`.
///
/// `header_extra`: an optional extra control rendered inside
/// `.header-controls` **before** the language switcher (the office's
/// store switcher rides the site top bar there; the storefront and the
/// landing pass `None`).
///
/// `header_trailing`: an optional control rendered inside
/// `.header-controls` **after** the language switcher (the storefront's
/// "View Cart (N)" chip rides there, myshop-ui 03 — the storefront's new
/// rightmost control, ahead of the office theme select; the office and
/// the landing pass `None`).
#[allow(clippy::too_many_arguments)]
pub fn render_page(
    lang: Language,
    title: &str,
    session: Option<&Session>,
    shell: &PageShell<'_>,
    theme: &str,
    header_extra: Option<Pre>,
    header_trailing: Option<Pre>,
    content: Pre,
) -> Pre {
    // One decision point, the two asset refs off it — both builds are
    // vendored, so only the filename varies (the FA webfonts are shared
    // by both css variants and never swap).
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
    // `<html lang>` follows the request's language; the `<html
    // data-theme>` is the resolved theme key (spec §4.6).
    let html_lang = lang.code();
    // The switcher chip's target = the current language's opposite: an
    // English page offers "TH" (href `&lang=th`) and a Thai page offers
    // "EN".
    let target = Language::switcher(lang);
    let switch_href = format!("{SWITCH_LANG_HREF}&lang={}", target.code());
    html! {
        (maud::DOCTYPE)
        html lang=(html_lang) data-theme=(theme) {
            head {
                meta charset="utf-8";
                meta name="viewport" content="width=device-width, initial-scale=1.0";
                title { (title) }
                // The generated PNG mark (ticket 08, spec §4.7): the
                // favicon + the og image; `og:site_name` is the product
                // brand (zero source-branding strings, spec §1).
                link rel="icon" type="image/png" href="/myshop/static/logo/myshop-64.png";
                meta property="og:site_name" content="MyShop";
                meta property="og:image" content="/myshop/static/logo/myshop-512.png";
                link rel="stylesheet" href="/myshop/static/css/myshop.css";
                link rel="stylesheet" href="/myshop/static/fonts/inter.css";
                // Noto Sans Thai — the Thai-only @font-face subset; the
                // base stack in myshop.css lists it after Inter.
                link rel="stylesheet" href="/myshop/static/fonts/noto-thai.css";
                // The FA css variant off MYSHOP_SEND_MINIFIED_LIBS
                // (`all.min.css` when exactly "1", the un-minified
                // `all.css` otherwise — the webfonts are shared by both).
                link rel="stylesheet" href=(maud::PreEscaped(fa_css));
                // The office theme IIFE — office pages only (spec §4.6):
                // synchronous, before first paint; the storefront /
                // landing carry no IIFE, so the office preference cannot
                // leak into the store theme.
                @if shell.is_office() {
                    script { (maud::PreEscaped(OFFICE_THEME_SCRIPT)) }
                }
                // The htmx build off MYSHOP_SEND_MINIFIED_LIBS
                // (`htmx.min.js` when exactly "1", `htmx.js` otherwise).
                script src=(maud::PreEscaped(htmx_js)) defer {}
                // The list-table's on-demand chunk trigger — deferred
                // after htmx (document order): it dispatches the
                // sentinel's `hx-trigger="intersect"` event on scroll
                // proximity. A no-op off list screens.
                script src="/myshop/static/table-observer.js" defer {}
            }
            body {
                header class="site-header" {
                    // The MyShop brand chip (ticket myshop-ui 02): the
                    // compact, header-aligned button linking back to the
                    // app's home (the `m=home` landing, spec §4.5) — the
                    // same brand on every surface.
                    a class="brand" href=(maud::PreEscaped(SITE_HOME_HREF)) {
                        i class="fa-solid fa-bag-shopping" {};
                        "MyShop"
                    }
                    // The storefront's middle slot: the current store's
                    // name as the context label (spec §4.5). `@if` is
                    // maud 0.27's control-flow spelling (the workspace
                    // `core` crate shadows the diagnostic's
                    // `core::compile_error!`).
                    @if let PageShell::Storefront { store_name } = shell {
                        div class="header-title" { (store_name) }
                    }
                    // Header controls, in order: the extra control (the
                    // office store switcher) before the language switcher;
                    // the trailing control (the storefront's View Cart
                    // chip) after it; the office light/dark theme select
                    // last.
                    div class="header-controls" {
                        @if let Some(extra) = &header_extra {
                            (extra)
                        }
                        // The chip shows the language to switch TO (the
                        // current language's opposite), so an English
                        // page offers "TH" and a Thai page offers "EN".
                        a class="lang-switch"
                           href=(maud::PreEscaped(switch_href.as_str()))
                           aria-label=(t(lang, "Change language", "เปลี่ยนภาษา")) {
                            i class="fa-solid fa-language" {};
                            (target.cde())
                        }
                        // The storefront's trailing control (myshop-ui 03's
                        // "View Cart (N)" chip), after the language
                        // switcher and ahead of the office theme select;
                        // `None` renders nothing (office + landing).
                        @if let Some(trailing) = &header_trailing {
                            (trailing)
                        }
                        // The office light/dark theme select (spec §4.6)
                        // — the head IIFE sets its `value` from the
                        // resolved slug on load (no server-rendered
                        // `selected`).
                        @if shell.is_office() {
                            select id="themeSelect" class="theme-select"
                                   aria-label=(t(lang, "Theme", "ธีม")) {
                                option value="default" { (t(lang, "Light", "สว่าง")) }
                                option value="dark" { (t(lang, "Dark", "มืด")) }
                            }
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

/// The env var name (the app's standing `MYSHOP_*_ENV` const pattern).
const SEND_MINIFIED_LIBS_ENV: &str = "MYSHOP_SEND_MINIFIED_LIBS";

/// The `MYSHOP_SEND_MINIFIED_LIBS` toggle: exactly `"1"` serves the
/// minified builds of the two vendored third-party libs (htmx
/// `htmx.min.js` + Font Awesome `all.min.css`); absent / empty / any
/// other value serves the un-minified pair (`htmx.js` + `all.css`) —
/// the default, so production keeps minified via Apache's `SetEnv
/// MYSHOP_SEND_MINIFIED_LIBS 1` (no Apache conf lives in the repo). Read
/// at the point of use inside [`render_page`] (the single
/// asset-emission site).
fn send_minified_libs() -> bool {
    std::env::var(SEND_MINIFIED_LIBS_ENV)
        .map(|v| v == "1")
        .unwrap_or(false)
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
    fn landing_render_pins_the_document_head_assets_and_wordmark() {
        let html = render_page(
            Language::En,
            "Home",
            None,
            &PageShell::Landing,
            "default",
            None,
            None,
            fragment(),
        )
        .into_string();
        // Document skeleton: the server-set `data-theme` + `<html lang>`.
        assert!(
            html.starts_with("<!DOCTYPE html><html lang=\"en\" data-theme=\"default\">"),
            "doctype + html attrs: {html}"
        );
        // The generated mark: favicon + the og metas (spec §4.7).
        assert!(
            html.contains(
                r#"rel="icon" type="image/png" href="/myshop/static/logo/myshop-64.png""#
            ),
            "favicon: {html}"
        );
        assert!(
            html.contains(r#"property="og:site_name" content="MyShop""#),
            "og:site_name: {html}"
        );
        assert!(
            html.contains(r#"property="og:image" content="/myshop/static/logo/myshop-512.png""#),
            "og:image: {html}"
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
        // The local asset links.
        for asset in [
            r#"href="/myshop/static/css/myshop.css""#,
            r#"href="/myshop/static/fonts/inter.css""#,
            r#"href="/myshop/static/fonts/noto-thai.css""#,
            r#"href="/myshop/static/fontawesome/css/all.css""#,
            r#"src="/myshop/static/htmx.js" defer"#,
            r#"src="/myshop/static/table-observer.js" defer"#,
        ] {
            assert!(html.contains(asset), "asset {asset}: {html}");
        }
        // The header's MyShop brand chip: the bag mark + "MyShop", now a
        // link back to the app's home (the `m=home` landing; ticket
        // myshop-ui 02).
        assert!(
            html.contains(r#"class="site-header""#)
                && html.contains("fa-bag-shopping")
                && html.contains(r#"class="brand" href="?m=home&c=home&a=home""#)
                && html.contains(">MyShop</a>"),
            "brand chip: {html}"
        );
        // Landing chrome: no theme select, no office IIFE.
        assert!(!html.contains("themeSelect"), "no theme select: {html}");
        assert!(
            !html.contains("var SLUGS = [\"default\", \"dark\"];"),
            "no IIFE: {html}"
        );
        // The language switcher: an English page offers the opposite
        // language ("TH").
        assert!(
            html.contains(r##"href="?m=home&c=home&a=switch_lang&lang=th""##),
            "the en page's switcher offers th: {html}"
        );
        assert!(
            html.contains(r#"</i>TH</a>"#),
            "the switcher chip shows the target TH: {html}"
        );
        // The flash hook + fragment.
        assert!(
            html.contains(r#"class="flash-message""#),
            "flash hook: {html}"
        );
        assert!(html.contains("fragment body"), "fragment: {html}");
    }

    #[test]
    fn the_storefront_shell_carries_the_store_name_and_no_theme_select() {
        let html = render_page(
            Language::En,
            "Store",
            None,
            &PageShell::Storefront {
                store_name: "Altura Home Goods",
            },
            "altura",
            None,
            None,
            fragment(),
        )
        .into_string();
        // The store's pinned theme is the server-rendered attribute
        // (ADR-0001).
        assert!(
            html.contains(r#"<html lang="en" data-theme="altura">"#),
            "the store theme attribute: {html}"
        );
        // The store name rides the header's middle slot as the context
        // label (spec §4.5).
        assert!(
            html.contains(r#"<div class="header-title">Altura Home Goods</div>"#),
            "the store context label: {html}"
        );
        // No theme select and no IIFE: the office preference cannot leak
        // into the storefront (no `localStorage` read/write on the wire).
        assert!(!html.contains("themeSelect"), "no theme select: {html}");
        assert!(
            !html.contains("localStorage.getItem(KEY)"),
            "no IIFE: {html}"
        );
    }

    #[test]
    fn the_office_shell_carries_the_light_dark_select_and_the_iife() {
        let html = render_page(
            Language::En,
            "Office",
            None,
            &PageShell::Office,
            "default",
            None,
            None,
            fragment(),
        )
        .into_string();
        // The office ships the light theme server-side; the IIFE may
        // override it to `dark` pre-paint from localStorage.
        assert!(
            html.contains(r#"<html lang="en" data-theme="default">"#),
            "the office default attribute: {html}"
        );
        assert!(
            html.contains(r#"<select id="themeSelect" class="theme-select" aria-label="Theme">"#),
            "the office theme select: {html}"
        );
        assert!(
            html.contains(r##"<option value="default">Light</option>"##),
            "the light option: {html}"
        );
        assert!(
            html.contains(r##"<option value="dark">Dark</option>"##),
            "the dark option: {html}"
        );
        // The synchronous head IIFE (the spider7 mechanism, office-only):
        // pre-paint application, the first-visit system-preference
        // fallback, the select/store-switcher wiring.
        assert!(
            html.contains(r#"var KEY = "theme";"#)
                && html.contains("localStorage.getItem(KEY)")
                && html.contains("localStorage.setItem(KEY, next)")
                && html.contains("matchMedia(\"(prefers-color-scheme: dark)\").matches"),
            "the IIFE markers: {html}"
        );
        // No storefront context label on the office.
        assert!(!html.contains("header-title"), "no store label: {html}");
    }

    /// The `header_extra` fragment renders inside `.header-controls`
    /// **before** the language switcher (the office store switcher's slot);
    /// `None` renders nothing.
    #[test]
    fn render_page_header_extra_sits_before_the_lang_switch_in_the_header_controls() {
        let extra = html! {
            select id="storeSwitch" class="store-switch" aria-label="Store" {
                option value="altura" { "Altura" }
            }
        };
        let html = render_page(
            Language::En,
            "Office",
            None,
            &PageShell::Office,
            "default",
            Some(extra.clone()),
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
            controls.contains("storeSwitch"),
            "extra inside controls: {controls}"
        );
        // … and it precedes the language switcher chip.
        assert!(
            controls.find("storeSwitch").expect("extra")
                < controls
                    .find(r#"class="lang-switch""#)
                    .expect("lang-switch"),
            "the extra precedes the lang switch: {controls}"
        );
        // `None` leaves no extra control.
        let html_none = render_page(
            Language::En,
            "Office",
            None,
            &PageShell::Office,
            "default",
            None,
            None,
            fragment(),
        )
        .into_string();
        assert!(
            !html_none.contains(r#"id="storeSwitch""#),
            "no extra select: {html_none}"
        );
    }

    /// The `header_trailing` fragment renders inside `.header-controls`
    /// **after** the language switcher (the storefront's "View Cart (N)"
    /// chip, myshop-ui 03 — the storefront's new rightmost control);
    /// `None` renders nothing.
    #[test]
    fn render_page_header_trailing_sits_after_the_lang_switch_in_the_header_controls() {
        let trailing = html! {
            a class="cart-chip" href="?m=shop&c=cart&s=altura" {
                i class="fa-solid fa-cart-shopping" {};
                "View Cart (0)"
            }
        };
        let html = render_page(
            Language::En,
            "Store",
            None,
            &PageShell::Storefront {
                store_name: "Altura Home Goods",
            },
            "altura",
            None,
            Some(trailing),
            fragment(),
        )
        .into_string();
        // The trailing control sits inside the `.header-controls` box.
        let controls_start = html
            .find(r#"<div class="header-controls">"#)
            .expect("header-controls open");
        let controls_end = html[controls_start..]
            .find("</div>")
            .expect("header-controls close");
        let controls = &html[controls_start..controls_start + controls_end];
        assert!(
            controls.contains("cart-chip"),
            "trailing inside controls: {controls}"
        );
        // … and it follows the language switcher chip.
        assert!(
            controls
                .find(r#"class="lang-switch""#)
                .expect("lang-switch")
                < controls.find("cart-chip").expect("trailing"),
            "the trailing follows the lang switch: {controls}"
        );
        // `None` leaves no trailing control.
        let html_none = render_page(
            Language::En,
            "Store",
            None,
            &PageShell::Storefront {
                store_name: "Altura Home Goods",
            },
            "altura",
            None,
            None,
            fragment(),
        )
        .into_string();
        assert!(
            !html_none.contains("cart-chip"),
            "no trailing control: {html_none}"
        );
    }

    /// A Thai request renders `<html lang="th">`, the switcher chip offers
    /// the opposite language ("EN", `&lang=en`), and the header's chrome
    /// labels localize (the office theme select's `aria-label` + options).
    #[test]
    fn render_page_th_localizes_the_header_chrome_and_switcher_target() {
        let s = session_with_flash(false);
        let html = render_page(
            Language::Th,
            "Office",
            Some(&s),
            &PageShell::Office,
            "default",
            None,
            None,
            fragment(),
        )
        .into_string();
        assert!(
            html.contains(r#"<html lang="th" data-theme="default">"#),
            "html lang=th: {html}"
        );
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
            html.contains(r##"<option value="default">สว่าง</option>"##),
            "the light option is Thai: {html}"
        );
        assert!(
            html.contains(r##"<option value="dark">มืด</option>"##),
            "the dark option is Thai: {html}"
        );
    }

    /// Spec §3.3 — no auth: a session-bearing page carries the flash hook
    /// but no user name and no logout link in the header.
    #[test]
    fn render_page_with_session_carries_no_user_name_or_logout_chrome() {
        let s = session_with_flash(false);
        let html = render_page(
            Language::En,
            "Office",
            Some(&s),
            &PageShell::Office,
            "default",
            None,
            None,
            fragment(),
        )
        .into_string();
        assert!(!html.contains("Test User"), "user name absent: {html}");
        assert!(!html.contains("do_logout"), "logout link absent: {html}");
    }

    #[test]
    fn render_page_with_session_shows_flash_message_under_pinned_tag() {
        let s = session_with_flash(true);
        let html = render_page(
            Language::En,
            "Office",
            Some(&s),
            &PageShell::Office,
            "default",
            None,
            None,
            fragment(),
        )
        .into_string();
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
        let html = render_page(
            Language::En,
            "Office",
            Some(&s),
            &PageShell::Office,
            "default",
            None,
            None,
            fragment(),
        )
        .into_string();
        assert!(
            html.contains(r#"<div class="flash-message"></div>"#),
            "empty flash div must stay in the DOM: {html}"
        );
    }

    /// The storefront's store name is HTML-escaped (a `&` in the name must
    /// not leak raw markup into the context label).
    #[test]
    fn the_storefront_context_label_escapes_the_store_name() {
        let html = render_page(
            Language::En,
            "Store",
            None,
            &PageShell::Storefront {
                store_name: "Pepita Paper & Print",
            },
            "pepita",
            None,
            None,
            fragment(),
        )
        .into_string();
        assert!(
            html.contains(r#"<div class="header-title">Pepita Paper &amp; Print</div>"#),
            "the escaped context label: {html}"
        );
    }
}
