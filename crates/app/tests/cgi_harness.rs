//! Spawn-based CGI harness for the `myshop` binary (myshop-port ticket 05,
//! spec §8) — the acceptance spawn smoke for the framework skeleton.
//!
//! Proves the built binary works end-to-end without a real web server: it
//! spawns the actual binary with a controlled CGI environment and asserts
//! on the wire written to stdout. Mirrors spider7's `app`
//! `cgi_harness` — `env_clear()` + controlled CGI vars + `Stdio::null()`
//! stdin + asserts on stdout. The binary name is `myshop` (the `[[bin]]`
//! in `app/Cargo.toml`), so cargo exposes it as `CARGO_BIN_EXE_myshop`.

mod wire;

use common::database::connection::{Database, DbConfig};
use core::coreutils::myshop_site::MyshopSite;
use core::models::shop::order::Order;
use core::models::shop::order_item::{order_item_table, OrderItem, ORDER_ID};
use core::models::shop::product::image_reference_id;
use core::models::shop::product_image::{product_image_bytes, sha256_hex};
use core::models::shop::store::{store_table, Store};
use core::models::shop::storefront_media::StorefrontMedia;
use core::models::shop::theme_settings::{theme_settings_table, ThemeSettings};
use std::collections::HashSet;
use std::io::Write;
use std::process::{Command, Stdio};

/// Spawn the built binary with a cleared environment carrying only the
/// given `QUERY_STRING` (absent → no `QUERY_STRING` var at all).
/// `extra_env` overrides any default CGI var (e.g.
/// `MYSHOP_SEND_MINIFIED_LIBS`, `HTTP_REFERER`). `CONTENT_LENGTH=0` + null
/// stdin mean an empty body; no `mshop` cookie means no session read.
/// The cleared-environment CGI command scaffold every spawn shares: the
/// built binary, `env_clear()`, the Apache routing vars, `HTTP_HOST`.
/// The method + body shape is the caller's (the GET twin's
/// `CONTENT_LENGTH=0` + null stdin; the POST twin's form body).
fn cgi_command() -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_myshop"));
    cmd.env_clear()
        .env("SCRIPT_NAME", "/myshop")
        .env("PATH_INFO", "")
        .env("HTTP_HOST", "myshop");
    cmd
}

fn spawn_cgi(query: Option<&str>, extra_env: &[(&str, &str)]) -> std::process::Output {
    let mut cmd = cgi_command();
    cmd.env("REQUEST_METHOD", "GET").env("CONTENT_LENGTH", "0");
    if let Some(q) = query {
        cmd.env("QUERY_STRING", q);
    }
    for (k, v) in extra_env {
        cmd.env(k, v);
    }
    cmd.stdin(Stdio::null())
        .output()
        .expect("spawn the built myshop binary")
}

/// One throwaway temp dir for a harness act (unique per prefix + tag +
/// pid; RUST_TEST_THREADS=1 keeps the parallel suites from sharing it):
/// any stale dir at the path is removed, the fresh dir created. Every
/// env-dir pin (`MYSHOP_MEDIA_DIR`, `MYSHOP_SESSIONS_DIR`) builds its
/// dir here — hermetic against the developer's real `$HOME`.
fn throwaway_dir(prefix: &str, tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("myshop_{prefix}_{tag}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Ticket 05 acceptance: a request with no `m`/`c`/`a` (no `QUERY_STRING`
/// at all) takes the parse-time `"home"` default and renders the 200
/// landing page (spec §3.2 "Framework defaults").
#[test]
fn no_query_string_renders_the_200_landing() {
    let out = spawn_cgi(None, &[]);
    wire::assert_html_200(out);
}

/// Ticket 05 acceptance: an explicitly-empty `m`/`c`/`a` is
/// indistinguishable from absent (the parse drops empty values) and lands
/// on the 200 landing too.
#[test]
fn empty_m_c_a_params_default_to_the_landing() {
    let out = spawn_cgi(Some("m=&c=&a="), &[]);
    wire::assert_html_200(out);
}

/// Ticket 05 acceptance: a present-but-unknown `m` answers a 404 HTML
/// page carrying the `<!-- stats: … -->` trailer (the CGI execution model,
/// spec §4.2 — the stats comment is injected at `main`'s single choke
/// point for every `Html` response).
#[test]
fn unknown_m_returns_404_html_with_the_stats_trailer() {
    let out = spawn_cgi(Some("m=bogus"), &[]);
    let (headers, body) = wire::split_out(out);
    assert!(headers.starts_with("Status: 404\r\n"), "headers: {headers}");
    assert!(
        headers.contains("Content-Type: text/html"),
        "the 404 is an HTML page: {headers}"
    );
    assert!(body.contains("404"), "the 404 page names itself: {body}");
    // The stats trailer: the last line is the injected comment.
    let trailer = body.lines().next_back().unwrap_or_default().trim_end();
    assert!(
        trailer.starts_with("<!-- stats: mem=") && trailer.ends_with(" -->"),
        "the stats trailer is missing or malformed: {body}"
    );
}

/// Spec §3.2 + §4.5 (ticket 17): the landing is the MyShop wordmark +
/// the bordered store directory + the compact link into the office. The
/// no-DB degrade (the env points at an absent schema): the directory
/// section still renders, carrying the muted empty-state line — the
/// office link stands.
#[test]
fn the_landing_no_db_degrade_carries_the_wordmark_directory_empty_state_and_the_office_link() {
    let out = spawn_cgi(None, NO_DB_ENV);
    let (_headers, body) = wire::split_out(out);
    assert!(body.contains("MyShop"), "the wordmark: {body}");
    assert!(
        body.contains("Choose a shop"),
        "the directory heading: {body}"
    );
    assert!(
        body.contains("No shops available yet."),
        "the no-DB degrade is the directory's empty-state line: {body}"
    );
    assert!(
        body.contains(r#"href="?m=office&c=home""#),
        "the link into the office: {body}"
    );
    assert!(
        !body.contains("href=\"?m=shop&c=home"),
        "no directory rows without the DB: {body}"
    );
    // The landing renders through the full-page template (the spec §4.5
    // shell — head assets, `.site-header`, the flash hook).
    assert!(body.starts_with("<!DOCTYPE html>"), "doctype: {body}");
    assert!(
        body.contains(r#"class="site-header""#),
        "site-header: {body}"
    );
    assert!(
        body.contains(r#"class="flash-message""#),
        "flash hook: {body}"
    );
}

/// Ticket 17 spawn pin (live census, spec §8): the landing directory
/// renders the five published stores in seed (`id`) order — each row a
/// whole-row link to that store's storefront home, carrying the store
/// name + the muted tagline; the "Storefront" launcher card is retired
/// (the directory's default-store row subsumes it), the office link
/// stands.
#[test]
fn the_landing_directory_pins_the_live_census_stores_in_id_order() {
    let (test_db, db) = match census_db() {
        Some(c) => c,
        None => return,
    };
    let db_env = [("MYSHOP_DB_NAME", test_db.as_str())];

    let out = spawn_cgi(Some("m=home&c=home&a=home"), &db_env);
    let (_headers, body) = wire::split_out(out);
    assert!(
        body.contains("Choose a shop"),
        "the directory heading: {body}"
    );
    let slugs: Vec<String> = {
        let mut db = db;
        Store::published(&mut db, &HashSet::new())
            .expect("the census published stores read")
            .into_iter()
            .map(|s| s.store_slug)
            .collect()
    };
    assert_eq!(
        slugs,
        ["altura", "sundial", "pepita", "hedgerow", "kinema"].to_vec(),
        "the census seed order: {slugs:?}"
    );
    // Each row: the whole-row link to the store's storefront home + the
    // store name + the census tagline.
    let mut last_row = 0usize;
    for slug in &slugs {
        let href = format!(r#"<a class="home-directory-row" href="?m=shop&c=home&s={slug}""#);
        let at = body
            .find(&href)
            .unwrap_or_else(|| panic!("row link for {slug} missing: {body}"));
        assert!(
            at > last_row,
            "the rows run in seed order: {at} after {last_row}"
        );
        last_row = at;
    }
    for (name, tagline) in [
        (
            "Altura Home Goods",
            "Everyday essentials for a well-kept home.",
        ),
        (
            "Sundial Coffee Roasters",
            "Small-batch roasts, ground and shipped fresh.",
        ),
        (
            "Pepita Paper &amp; Print",
            "Stationery, paper, and print for the curious.",
        ),
        (
            "Hedgerow Garden Supply",
            "Tools, soil, and plants for growing things.",
        ),
        (
            "Kinema Cinema Kitsch",
            "Retro film gear and pop-culture collectibles.",
        ),
    ] {
        assert!(
            body.contains(&format!("<div class=\"home-directory-name\">{name}</div>")),
            "the row's store name: {body}"
        );
        assert!(
            body.contains(&format!(
                "<div class=\"home-directory-tagline\">{tagline}</div>"
            )),
            "the row's muted tagline: {body}"
        );
    }
    // The retirements: no launcher-card grid, no "Open the store" button
    // (the directory's default-store row subsumes the Storefront card).
    assert!(
        !body.contains("home-lede") && !body.contains("class=\"cards\""),
        "the launcher-card grid is retired: {body}"
    );
    assert!(
        body.contains(r#"href="?m=office&c=home""#),
        "the office link stands: {body}"
    );
}

/// The landing's head carries the local `/myshop/static/` asset refs —
/// `myshop.css`, Inter, Font Awesome, htmx, `table-observer.js` (the
/// ticket 08 shell's pinned head — the storefront / office surfaces
/// carry the same head).
#[test]
fn the_landing_renders_full_page_template_with_static_asset_refs() {
    let out = spawn_cgi(None, &[]);
    let (_headers, body) = wire::split_out(out);
    for asset in [
        "/myshop/static/css/myshop.css",
        "/myshop/static/fonts/inter.css",
        "/myshop/static/fonts/noto-thai.css",
        "/myshop/static/fontawesome/css/all.css",
        "/myshop/static/htmx.js",
        "/myshop/static/table-observer.js",
    ] {
        assert!(
            body.contains(&format!(r#"href="{asset}""#))
                || body.contains(&format!(r#"src="{asset}""#)),
            "asset ref {asset} missing: {body}"
        );
    }
}

/// The `MYSHOP_SEND_MINIFIED_LIBS` toggle (the web-port 14 mechanic,
/// re-prefixed): exactly `"1"` serves the minified htmx + Font Awesome
/// builds; absent (the default) serves the un-minified pair. Each arm is
/// its own spawned process (the harness's `env_clear()` isolates the
/// var), and each pins the positive refs plus the negative twin absence.
#[test]
fn the_landing_libs_pair_follows_myshop_send_minified_libs() {
    // Default (var unset): the un-minified pair, no min twins.
    let out = spawn_cgi(None, &[]);
    let (_headers, body) = wire::split_out(out);
    assert!(
        body.contains(r#"src="/myshop/static/htmx.js" defer"#),
        "the default serves htmx.js: {body}"
    );
    assert!(
        body.contains(r#"href="/myshop/static/fontawesome/css/all.css""#),
        "the default serves the un-minified FA css: {body}"
    );
    assert!(
        !body.contains(r#"src="/myshop/static/htmx.min.js""#)
            && !body.contains(r#"fontawesome/css/all.min.css""#),
        "the minified twins must not be served by default: {body}"
    );

    // `MYSHOP_SEND_MINIFIED_LIBS=1`: the minified pair, no un-min twins.
    let out = spawn_cgi(None, &[("MYSHOP_SEND_MINIFIED_LIBS", "1")]);
    let (_headers, body) = wire::split_out(out);
    assert!(
        body.contains(r#"src="/myshop/static/htmx.min.js" defer"#),
        "the toggle serves htmx.min.js: {body}"
    );
    assert!(
        body.contains(r#"href="/myshop/static/fontawesome/css/all.min.css""#),
        "the toggle serves the minified FA css: {body}"
    );
    assert!(
        !body.contains(r#"src="/myshop/static/htmx.js""#)
            && !body.contains(r#"fontawesome/css/all.css""#),
        "the un-minified pair must not be served when the var is 1: {body}"
    );
}

/// The header language switcher (`a=switch_lang`, copied from spider7's
/// home controller): 302 back to the `Referer` with `Set-Cookie:
/// mshop_lang=<target>` — the classic no-JS wire.
#[test]
fn switch_lang_sets_the_mshop_lang_cookie_and_bounces_to_the_referer() {
    let out = spawn_cgi(
        Some("m=home&c=home&a=switch_lang&lang=th"),
        &[(
            "HTTP_REFERER",
            "http://myshop/myshop.cgi?m=home&c=home&a=home",
        )],
    );
    let (headers, _body) = wire::split_out(out);
    assert!(headers.starts_with("Status: 302\r\n"), "headers: {headers}");
    assert!(
        headers.contains("Location: http://myshop/myshop.cgi?m=home&c=home&a=home"),
        "bounces to the referer: {headers}"
    );
    assert!(
        headers.contains("Set-Cookie: mshop_lang=th; Path=/"),
        "the mshop_lang cookie: {headers}"
    );
}

/// `a=switch_lang` with no `Referer` bounces to the landing (the
/// defensive default); the `mshop_lang=en` cookie is pinned by the
/// referer test above.
#[test]
fn switch_lang_without_a_referer_bounces_to_the_landing() {
    let out = spawn_cgi(Some("m=home&c=home&a=switch_lang&lang=en"), &[]);
    wire::assert_redirect(out, "?m=home&c=home&a=home");
}

/// An unknown `a` under `m=home` is a controller-level 404
/// (distinct from the router's module-level 404).
#[test]
fn unknown_home_action_is_a_404() {
    let out = spawn_cgi(Some("m=home&c=home&a=nosuch"), &[]);
    wire::assert_status_404(out);
}

/// The ticket 08 no-DB spawn override: the env points the site at an
/// absent schema, so the store dimension degrades to its no-DB shape
/// without touching the real socket (hermetic in the CI-less local box
/// too — the schema is never created).
const NO_DB_ENV: &[(&str, &str)] = &[("MYSHOP_DB_NAME", "myshop-port-test-no-db")];

/// Ticket 08 spawn pin (spec §4.5/§4.6): the storefront shell carries
/// the server-rendered `data-theme` attribute (the no-DB degrade is the
/// `default` house theme), the placeholder store label in the header's
/// middle slot, the MyShop wordmark, **no theme select and no IIFE** —
/// the office preference cannot leak into the storefront.
#[test]
fn the_storefront_shell_renders_the_server_theme_without_select_or_iife() {
    let out = spawn_cgi(Some("m=shop&c=home"), NO_DB_ENV);
    let (_headers, body) = wire::split_out(out);
    assert!(
        body.contains(r#"<html lang="en" data-theme="default">"#),
        "the server-rendered theme attribute: {body}"
    );
    assert!(
        body.contains(r#"<div class="header-title">Store</div>"#),
        "the no-DB placeholder store label: {body}"
    );
    assert!(
        body.contains("fa-bag-shopping"),
        "the wordmark mark: {body}"
    );
    assert!(!body.contains("themeSelect"), "no theme select: {body}");
    assert!(
        !body.contains("localStorage.getItem(KEY)"),
        "no office IIFE on the storefront: {body}"
    );
}

/// Ticket 08 spawn pin (spec §4.6): the office shell carries the
/// light/dark theme select (`default` / `dark`) + the office head IIFE
/// (localStorage persistence + pre-paint application + the store
/// switcher wiring), on the server-rendered light theme. The no-DB
/// degrade carries no store switcher.
#[test]
fn the_office_shell_carries_the_light_dark_select_and_the_office_iife() {
    let out = spawn_cgi(Some("m=office&c=home"), NO_DB_ENV);
    let (_headers, body) = wire::split_out(out);
    assert!(
        body.contains(r#"<html lang="en" data-theme="default">"#),
        "the office ships the light theme: {body}"
    );
    assert!(
        body.contains(r#"class="theme-select" aria-label="Theme""#),
        "the theme select: {body}"
    );
    assert!(
        body.contains(r##"<option value="default">Light</option>"##)
            && body.contains(r##"<option value="dark">Dark</option>"##),
        "the light/dark options: {body}"
    );
    assert!(
        body.contains(r#"var SLUGS = ["default", "dark"];"#)
            && body.contains("localStorage.getItem(KEY)")
            && body.contains("localStorage.setItem(KEY, next)")
            && body.contains("matchMedia(\"(prefers-color-scheme: dark)\").matches"),
        "the office IIFE (persistence + pre-paint + first-visit \
         system-preference fallback): {body}"
    );
    assert!(
        body.contains("getElementById(\"storeSwitch\")"),
        "the IIFE wires the store switcher: {body}"
    );
    // The no-DB degrade: no switcher select in the header.
    assert!(
        !body.contains(r#"class="store-switch""#),
        "no store switcher without the DB: {body}"
    );
    assert!(
        body.contains("fa-bag-shopping"),
        "the wordmark mark: {body}"
    );
}

/// Ticket myshop-ui 02 spawn pin (spec §4.5): the header's MyShop brand
/// chip is a compact link back to the app's home (the `m=home` landing) —
/// the language-switcher-style button on every surface.
#[test]
fn the_header_brand_chip_links_back_to_the_app_home() {
    for q in ["m=shop&c=home", "m=office&c=home", "m=home&c=home&a=home"] {
        let out = spawn_cgi(Some(q), NO_DB_ENV);
        let (_headers, body) = wire::split_out(out);
        assert!(
            body.contains(r#"class="brand" href="?m=home&c=home&a=home""#)
                && body.contains(">MyShop</a>")
                && body.contains("fa-bag-shopping"),
            "the brand chip is a home link ({q}): {body}"
        );
    }
}

/// Ticket myshop-ui 03 spawn pin (spec §4.5): the storefront header
/// carries the "View Cart (N)" chip — the `fa-cart-shopping` mark + the
/// label + the total-quantity count in the same muted color, the
/// language-switcher's bordered-chip treatment — as the new rightmost
/// control, **after** the language switcher, linking to the store-scoped
/// cart. On the no-DB / no-store degrade the count is `(0)` and the
/// target drops the `s=` param.
#[test]
fn the_storefront_header_carries_the_view_cart_chip_after_the_lang_switch() {
    let out = spawn_cgi(Some("m=shop&c=home"), NO_DB_ENV);
    let (_headers, body) = wire::split_out(out);
    // The chip: the .cart-chip link + the fa-cart-shopping mark + the
    // label + the `(0)` count (the no-DB / no-store degrade is an empty
    // bag); the target drops the `s=` param on the degrade.
    assert!(
        body.contains(r#"class="cart-chip" href="?m=shop&c=cart""#)
            && body.contains("fa-cart-shopping")
            && body.contains("View Cart (0)"),
        "the View Cart chip on the no-DB degrade: {body}"
    );
    // The chip is inside `.header-controls`, after the language switcher
    // (the storefront's new rightmost control).
    let controls = body
        .split_once(r#"<div class="header-controls">"#)
        .expect("header-controls open")
        .1;
    assert!(
        controls
            .find(r#"class="lang-switch""#)
            .expect("lang-switch")
            < controls.find(r#"class="cart-chip""#).expect("cart-chip"),
        "the View Cart chip follows the language switcher: {controls}"
    );
}

/// Ticket myshop-ui 03 spawn pin (live census, spec §4.5): the
/// storefront's "View Cart (N)" chip targets the store-scoped cart — the
/// `s=` param resolves the default store's slug (`altura`).
#[test]
fn the_storefront_view_cart_chip_is_store_scoped_on_the_live_census() {
    let (test_db, _db) = match census_db() {
        Some(c) => c,
        None => return,
    };
    let db_env = [("MYSHOP_DB_NAME", test_db.as_str())];
    let out = spawn_cgi(Some("m=shop&c=home"), &db_env);
    let (_headers, body) = wire::split_out(out);
    assert!(
        body.contains(r#"class="cart-chip" href="?m=shop&c=cart&s=altura""#)
            && body.contains("View Cart (0)"),
        "the store-scoped View Cart chip (empty bag on the home): {body}"
    );
}

/// Ticket myshop-ui 03 spawn pin: the "View Cart (N)" chip is a
/// storefront-only control — the office + landing pass `None` for the
/// `header_trailing` slot, so the chip (and its `fa-cart-shopping` mark,
/// which nothing else on those surfaces uses) never appears there.
#[test]
fn the_view_cart_chip_is_storefront_only_not_on_office_or_landing() {
    for q in ["m=office&c=home", "m=home&c=home&a=home"] {
        let out = spawn_cgi(Some(q), NO_DB_ENV);
        let (_headers, body) = wire::split_out(out);
        assert!(
            !body.contains(r#"class="cart-chip""#) && !body.contains("fa-cart-shopping"),
            "no View Cart chip on {q}: {body}"
        );
    }
}

/// Ticket 08 spawn pin (spec §4.5): the landing renders the house
/// `default` theme, the wordmark, and no theme select / IIFE.
#[test]
fn the_landing_renders_the_default_theme_without_a_theme_select() {
    let out = spawn_cgi(Some("m=home&c=home&a=home"), &[]);
    let (_headers, body) = wire::split_out(out);
    assert!(
        body.contains(r#"<html lang="en" data-theme="default">"#),
        "the landing's default theme: {body}"
    );
    assert!(
        !body.contains("themeSelect") && !body.contains("localStorage.getItem(KEY)"),
        "no select, no IIFE on the landing: {body}"
    );
    assert!(
        body.contains(r#"property="og:site_name" content="MyShop""#)
            && body.contains(r#"href="/myshop/static/logo/myshop-64.png""#),
        "the branding metas: {body}"
    );
}

/// Ticket 08 spawn pin: the lang switch round-trip on a themed surface —
/// the `mshop_lang=th` cookie renders `<html lang="th">`, the switcher
/// offers the opposite language (`&lang=en`), and the chrome labels
/// localize (the placeholder store label, the theme select's Thai
/// option labels on the office surface).
#[test]
fn the_storefront_honors_the_mshop_lang_cookie_and_offers_the_opposite_language() {
    let out = spawn_cgi(
        Some("m=shop&c=home"),
        &[
            ("MYSHOP_DB_NAME", "myshop-port-test-no-db"),
            ("HTTP_COOKIE", "mshop_lang=th"),
        ],
    );
    let (_headers, body) = wire::split_out(out);
    assert!(
        body.contains(r#"<html lang="th" data-theme="default">"#),
        "html lang=th: {body}"
    );
    assert!(
        body.contains(r##"href="?m=home&c=home&a=switch_lang&lang=en""##)
            && body.contains(r#"</i>EN</a>"#),
        "the th page's switcher offers en: {body}"
    );
    assert!(
        body.contains(r#"<div class="header-title">ร้านค้า</div>"#),
        "the Thai placeholder store label: {body}"
    );
}

/// Ticket 08 spawn pin: the lang switch round-trip on the office — the
/// Thai office chrome's theme-select labels localize.
#[test]
fn the_office_theme_select_labels_localize_in_thai() {
    let out = spawn_cgi(
        Some("m=office&c=home"),
        &[
            ("MYSHOP_DB_NAME", "myshop-port-test-no-db"),
            ("HTTP_COOKIE", "mshop_lang=th"),
        ],
    );
    let (_headers, body) = wire::split_out(out);
    assert!(
        body.contains(r#"aria-label="ธีม""#)
            && body.contains(r##"<option value="default">สว่าง</option>"##)
            && body.contains(r##"<option value="dark">มืด</option>"##),
        "the Thai theme-select chrome: {body}"
    );
}

/// Ticket 08 spawn pin: asset links resolve — every `/myshop/static/…`
/// ref in the landing's wire must exist as a non-empty file in the
/// vendored tree (the same check the office / storefront heads pass,
/// the head is one emission site).
#[test]
fn every_landing_asset_ref_resolves_against_the_vendored_static_tree() {
    let out = spawn_cgi(Some("m=home&c=home&a=home"), &[]);
    let (_headers, body) = wire::split_out(out);
    let prefix = r#"/myshop/static/"#;
    let mut rest = body.as_str();
    let mut found = 0usize;
    while let Some(i) = rest.find(prefix) {
        let after = &rest[i + prefix.len()..];
        // The ref ends at the next quote (href="…" / src="…").
        let end = after
            .find(['"', '\''])
            .unwrap_or_else(|| panic!("unterminated asset ref at: …{after}"));
        let rel = &after[..end];
        let path = format!("{}/{}", concat!(env!("CARGO_MANIFEST_DIR"), "/static"), rel);
        let meta = std::fs::metadata(&path)
            .unwrap_or_else(|e| panic!("asset ref {rel} misses the vendored file {path}: {e}"));
        assert!(
            meta.is_file() && meta.len() > 0,
            "asset ref {rel} resolves: {path}"
        );
        found += 1;
        rest = &after[end..];
    }
    assert!(
        found >= 7,
        "the landing head carries the css/fonts/fa/htmx/observer/favicon refs: {found}"
    );
}

/// Ticket 08 spawn pin (live census, spec §8): the storefront's
/// per-store theme pin — `m=shop&c=home&s=<slug>` renders the store's
/// pinned `theme_settings` key as the server-rendered `data-theme`
/// attribute with the store name as the header's context label;
/// absent `s=` → the default (first seeded) store; a store without a
/// `theme_settings` row → the house `default` key.
///
/// Graceful skip (the spider7 live-test convention): when the local
/// MySQL socket is down the test prints a note and passes.
/// `test-myshop` stays seeded after ticket 07's mock census test. The
/// no-settings arm inserts a throwaway published store (no
/// `theme_settings` row) and deletes it again — the census rows stay
/// untouched.
#[test]
fn the_storefront_pins_the_seeded_per_store_theme_on_the_live_census() {
    // The census schema (`test-myshop`); the spawned binary is pointed at it
    // through the `MYSHOP_DB_NAME` override (the G8 mechanism) so its
    // default production schema name never shadows the seeded tables.
    let test_db = MyshopSite::Local.test_db_name();
    let db_env = [("MYSHOP_DB_NAME", test_db.as_str())];

    let mut db = match Database::connect(&DbConfig::test(&test_db)) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("live MySQL unavailable ({e}); skipping the live per-store theme pin");
            return;
        }
    };
    let no_settings: HashSet<&'static str> = HashSet::new();
    let stores = match Store::published(&mut db, &no_settings) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("census unpinnable ({e}); skipping the live per-store theme pin");
            return;
        }
    };
    assert!(
        !stores.is_empty(),
        "test-myshop must be seeded by ticket 07"
    );

    // Per-store pin: each store's `theme_settings` row renders server-
    // rendered (spec §6 pins every store to its own key).
    for s in &stores {
        let theme = ThemeSettings::find_by_store(&mut db, s.id, &no_settings)
            .expect("theme_settings read")
            .map(|ts| ts.theme_key)
            .unwrap_or_else(|| "default".into());
        let out = spawn_cgi(Some(&format!("m=shop&c=home&s={}", s.store_slug)), &db_env);
        let (_headers, body) = wire::split_out(out);
        assert!(
            body.contains(&format!(r#"data-theme="{}""#, theme)),
            "s={} pins the {} theme: {body}",
            s.store_slug,
            theme
        );
        // `render_page` HTML-escapes the store name (the `&` in
        // "Pepita Paper & Print" → `&amp;`).
        let label = s.store_name.replace('&', "&amp;");
        assert!(
            body.contains(&format!(r#"<div class="header-title">{}</div>"#, label)),
            "s={} carries the store-name context label: {body}",
            s.store_slug
        );
    }

    // Default-store fallback: absent `s=` resolves to the first seeded
    // (default) store (spec §3.1).
    let out = spawn_cgi(Some("m=shop&c=home"), &db_env);
    let (_headers, body) = wire::split_out(out);
    let first = &stores[0];
    let label = first.store_name.replace('&', "&amp;");
    assert!(
        body.contains(&format!(r#"<div class="header-title">{}</div>"#, label)),
        "absent s= resolves to the default store: {body}"
    );

    // No-settings fallback: a published store without a `theme_settings`
    // row renders the house `default` key.
    let mut tmp = Store {
        store_name: "Port 08 No Theme".into(),
        store_slug: "port08tmp".into(),
        status: "published".into(),
        ..Store::default()
    };
    store_table()
        .create(&mut db, &mut tmp)
        .expect("the no-settings throwaway store inserts");
    let out = spawn_cgi(Some("m=shop&c=home&s=port08tmp"), &db_env);
    let (_headers, body) = wire::split_out(out);
    store_table()
        .delete_record(&mut db, tmp.id)
        .expect("the throwaway store deletes");
    assert!(
        body.contains(r#"<html lang="en" data-theme="default">"#),
        "a store without settings renders the default theme: {body}"
    );
    assert!(
        body.contains(r#"<div class="header-title">Port 08 No Theme</div>"#),
        "the no-settings store label: {body}"
    );
}

// ---------------------------------------------------------------------------
// Ticket 09 spawn pins (spec §8) — the storefront read surface against the
// seeded `test-myshop` census (5 stores × 24 products; store 1 is the
// default, `altura`, THB; media row 1 is `media/altura/product-00.png`,
// `image/png`, 640×480; product 1 is "Table Lamp", ฿150.00).
// Graceful skip when the local MySQL socket is down (the spider7 live-test
// convention): `test-myshop` stays seeded after ticket 07's mock census
// test.
// ---------------------------------------------------------------------------

/// Connect to the seeded census schema; `None` (with a note) when the local
/// MySQL socket is down — the graceful-skip convention the ticket 08 live
/// pin above uses.
fn census_db() -> Option<(String, Database)> {
    let test_db = MyshopSite::Local.test_db_name();
    match Database::connect(&DbConfig::test(&test_db)) {
        Ok(d) => Some((test_db, d)),
        Err(e) => {
            eprintln!("live MySQL unavailable ({e}); skipping the ticket 09 storefront spawn pin");
            None
        }
    }
}

/// Ticket 09 spawn pin (spec §8 "storefront home", default store): absent
/// `s=` resolves the default store (`altura`) — the themed banner (store
/// name, business name, currency) and the featured grid's first-8 boundary
/// (cards 1–8 in `sort_order` with the store-scoped product hrefs and the
/// `c=media` image URLs; card 9 absent from the home).
#[test]
fn the_default_store_home_pins_the_banner_and_the_first_eight_cards() {
    let (test_db, mut db) = match census_db() {
        Some(c) => c,
        None => return,
    };
    let db_env = [("MYSHOP_DB_NAME", test_db.as_str())];

    // The census invariant the media bytes pin below rests on: media row 1
    // is the default store's product-00 image.
    let media = StorefrontMedia::find(&mut db, 1, &HashSet::new())
        .expect("media row read")
        .expect("media row 1 seeded");
    assert_eq!(
        media.storage_key, "media/altura/product-00.png",
        "the census storage_key pin"
    );

    let out = spawn_cgi(Some("m=shop&c=home"), &db_env);
    let (_headers, body) = wire::split_out(out);
    assert!(
        body.contains(r#"<html lang="en" data-theme="altura">"#),
        "the default store's pinned theme: {body}"
    );
    assert!(
        body.contains("<h1>Altura Home Goods</h1>")
            && body.contains("Altura Goods Co.")
            && body.contains(r#"class="shop-tagline">Everyday essentials for a well-kept home."#),
        "the store banner (name, business name, tagline — not the currency \
         code): {body}"
    );
    // The two-tab bar (ticket myshop-ui 01): "Featured" (the active
    // default) | "All products" — both store-scoped; the "Featured"
    // tab's href is the bare home, the "All" tab's is c=home&tab=all.
    // The inner "Featured" h2 is dropped in favor of the tab bar.
    assert!(
        body.contains(
            r#"class="shop-tab shop-tab-active" href="?m=shop&c=home&s=altura">Featured"#,
        ),
        "the active Featured tab + its bare-home href: {body}"
    );
    assert!(
        body.contains(r#"href="?m=shop&c=home&tab=all&s=altura">All products"#),
        "the All products tab + its c=home&tab=all href: {body}"
    );
    assert!(
        !body.contains("group-title"),
        "the inner Featured h2 is dropped for the tab bar: {body}"
    );
    // The featured grid: the first 8 listings in `sort_order`, each a
    // launcher card with the store-scoped product href + the `c=media`
    // image URL (640×480) + the price.
    for pid in 1..=8 {
        assert!(
            body.contains(&format!(r#"href="?m=shop&c=product&id={pid}&s=altura""#)),
            "card {pid} href: {body}"
        );
    }
    assert!(
        body.contains(r#"src="?m=shop&c=media&id=1""#)
            && body.contains(r#"width="640" height="480""#),
        "the card image through the media route: {body}"
    );
    assert!(
        body.contains("฿150.00"),
        "the price in store currency: {body}"
    );
    // The first-8 boundary: listing 9 is on the products screen, not here.
    assert!(
        !body.contains(r#"href="?m=shop&c=product&id=9&s=altura""#),
        "the 9th listing stays off the home: {body}"
    );
}

/// Ticket myshop-ui 03 spawn pin (live census): the home banner shows the
/// store's tagline **only when it is non-empty** — an empty-tagline store's
/// banner is just the store name (h1) + the business name (p), with no
/// tagline line (no blank / placeholder row).
#[test]
fn the_empty_tagline_home_banner_omits_the_tagline_line() {
    let (test_db, mut db) = match census_db() {
        Some(c) => c,
        None => return,
    };
    let db_env = test_db.as_str();

    // Empty altura's tagline through the ORM (the pin's write stays out
    // of the read pre-state; restore at the end).
    let altura_id: i32 = db
        .single("select id from stores where store_slug = 'altura'")
        .unwrap()
        .and_then(|v| v.parse::<i32>().ok())
        .expect("the altura store id");
    let census_tagline = db
        .single(&format!(
            "select tagline from stores where id = {altura_id}"
        ))
        .unwrap()
        .expect("the census tagline reads back");
    db.execute(&format!(
        "update stores set tagline = '' where id = {altura_id}"
    ))
    .expect("the tagline empties");

    let out = spawn_cgi(Some("m=shop&c=home"), &[("MYSHOP_DB_NAME", db_env)]);
    let (_headers, body) = wire::split_out(out);
    // The banner stands with the name + business name only — no tagline
    // line (the empty-tagline arm drops the div outright).
    assert!(
        body.contains("<h1>Altura Home Goods</h1>") && body.contains("Altura Goods Co."),
        "the banner's name + business name: {body}"
    );
    assert!(
        !body.contains(r#"class="shop-tagline""#),
        "no tagline line on the empty-tagline store: {body}"
    );

    // Restore the census tagline.
    let restored = common::framework::stuff::qs(&census_tagline);
    db.execute(&format!(
        "update stores set tagline = '{restored}' where id = {altura_id}"
    ))
    .expect("the census tagline restores");
}

/// Ticket 09 spawn pin (spec §8 "storefront home", per-store): an
/// explicit `s=` re-scopes the whole surface — the store's own theme,
/// banner, and the store-scoped card hrefs (product ids are the store's
/// own listing); an unknown `s=` falls back to the default store.
#[test]
fn the_explicit_store_home_re_scopes_the_surface_and_unknown_s_falls_back() {
    let (test_db, _db) = match census_db() {
        Some(c) => c,
        None => return,
    };
    let db_env = [("MYSHOP_DB_NAME", test_db.as_str())];

    let out = spawn_cgi(Some("m=shop&c=home&s=sundial"), &db_env);
    let (_headers, body) = wire::split_out(out);
    assert!(
        body.contains(r#"<html lang="en" data-theme="sundial">"#),
        "s=sundial pins its own theme: {body}"
    );
    assert!(
        body.contains("<h1>Sundial Coffee Roasters</h1>") && body.contains("Sundial Roasting Co."),
        "the sundial banner: {body}"
    );
    // Sundial's listing starts at product 25 (its own media row 25).
    assert!(
        body.contains(r#"href="?m=shop&c=product&id=25&s=sundial""#)
            && body.contains(r#"src="?m=shop&c=media&id=25""#),
        "the store-scoped cards: {body}"
    );
    assert!(
        !body.contains(r#"href="?m=shop&c=product&id=1&s=sundial""#)
            && !body.contains("Table Lamp"),
        "altura's products stay off the sundial home: {body}"
    );

    // Unknown `s=` → the default store (spec §3.1).
    let out = spawn_cgi(Some("m=shop&c=home&s=nosuchstore"), &db_env);
    let (_headers, body) = wire::split_out(out);
    assert!(
        body.contains(r#"data-theme="altura""#) && body.contains("Altura Home Goods"),
        "unknown s= resolves the default store: {body}"
    );
}

/// Ticket myshop-ui 01 spawn pin (spec §3.1 `c=home&tab=all`): the home's
/// "All products" tab — the store's full one-shot `myshop-table` products
/// list (the retired `c=products` surface), all 24 visible listings in
/// `sort_order`, each row the store-scoped detail href + the store-currency
/// price; the "All products" tab is the active one.
#[test]
fn the_home_all_tab_lists_all_twenty_four_visible_in_sort_order() {
    let (test_db, _db) = match census_db() {
        Some(c) => c,
        None => return,
    };
    let db_env = [("MYSHOP_DB_NAME", test_db.as_str())];

    let out = spawn_cgi(Some("m=shop&c=home&tab=all"), &db_env);
    let (_headers, body) = wire::split_out(out);
    assert!(
        body.contains(r#"class="shop-tab shop-tab-active" href="?m=shop&c=home&tab=all&s=altura">All products"#),
        "the All products tab is active: {body}"
    );
    assert!(
        body.contains(r#"class="myshop-table-grid""#),
        "the list-table region: {body}"
    );
    for pid in 1..=24 {
        assert!(
            body.contains(&format!(r#"href="?m=shop&c=product&id={pid}&s=altura""#)),
            "listing {pid} href: {body}"
        );
    }
    let links = body.matches(r#"class="shop-product-link""#).count();
    assert_eq!(links, 24, "exactly the 24 visible listings: {body}");
    // `sort_order` is the wire order: listing 1 ("Table Lamp") renders
    // before listing 24 ("Sideboard").
    let lamp = body
        .find(r#"href="?m=shop&c=product&id=1&s=altura""#)
        .expect("listing 1 present");
    let sideboard = body
        .find(r#"href="?m=shop&c=product&id=24&s=altura""#)
        .expect("listing 24 present");
    assert!(lamp < sideboard, "sort_order order on the wire");
    assert!(body.contains("฿150.00"), "the store-currency price: {body}");
}

/// Ticket myshop-ui 01 spawn pin (spec §3.1 `c=products`): the retired
/// standalone products route 302-forwards to the home's "All products"
/// tab (`c=home&tab=all`) — old `c=products` URLs forward, no "No such
/// screen" 404. No-DB arm: the bare forward (no resolved store); the
/// live arm: the store-scoped forward.
#[test]
fn the_retired_products_route_forwards_to_the_home_all_tab() {
    // No-DB degrade: no resolved store → the bare catalog-tab forward.
    let out = spawn_cgi(Some("m=shop&c=products"), NO_DB_ENV);
    wire::assert_redirect(out, "?m=shop&c=home&tab=all");

    let (test_db, _db) = match census_db() {
        Some(c) => c,
        None => return,
    };
    let db_env = [("MYSHOP_DB_NAME", test_db.as_str())];

    // Absent `s=` → the default store (`altura`) scoping.
    let out = spawn_cgi(Some("m=shop&c=products"), &db_env);
    wire::assert_redirect(out, "?m=shop&c=home&tab=all&s=altura");
    // An explicit `s=` carries through to the forward.
    let out = spawn_cgi(Some("m=shop&c=products&s=sundial"), &db_env);
    wire::assert_redirect(out, "?m=shop&c=home&tab=all&s=sundial");
}

/// Ticket 09 spawn pin (spec §8 "search"): the store-scoped `LIKE` over
/// name + description — `q=lamp` hits exactly "Table Lamp" (and the
/// schema `ci` collation makes `q=LAMP` the same hit), `q=zzzz` misses to
/// the empty state, an absent `q` is the full listing, and the search is
/// store-scoped (`s=sundial&q=lamp` misses). The GET form echoes the query.
#[test]
fn the_search_pins_the_store_scoped_like_hits_and_the_miss() {
    let (test_db, _db) = match census_db() {
        Some(c) => c,
        None => return,
    };
    let db_env = [("MYSHOP_DB_NAME", test_db.as_str())];

    let out = spawn_cgi(Some("m=shop&c=search&q=lamp"), &db_env);
    let (_headers, body) = wire::split_out(out);
    assert!(
        body.contains(r#"href="?m=shop&c=product&id=1&s=altura""#)
            && body.contains("Table Lamp")
            && body.contains("฿150.00"),
        "q=lamp hits the one lamp: {body}"
    );
    let links = body.matches(r#"class="shop-product-link""#).count();
    assert_eq!(links, 1, "exactly one hit: {body}");
    assert!(
        !body.contains("No products found"),
        "the hit renders the row, not the empty state: {body}"
    );
    // The schema's `ci` collation: the same hit, different case.
    let out = spawn_cgi(Some("m=shop&c=search&q=LAMP"), &db_env);
    let (_headers, body) = wire::split_out(out);
    assert!(
        body.contains(r#"href="?m=shop&c=product&id=1&s=altura""#),
        "case-insensitive hit: {body}"
    );
    // The form echoes the query (the GET-form shape, research 03(b)).
    assert!(
        body.contains(r#"name="q" type="text" value="LAMP""#),
        "the query echoes into the form: {body}"
    );

    // Miss: the empty state, no rows.
    let out = spawn_cgi(Some("m=shop&c=search&q=zzzz"), &db_env);
    let (_headers, body) = wire::split_out(out);
    assert!(
        body.contains("No products found"),
        "the miss empty state: {body}"
    );
    let links = body.matches(r#"class="shop-product-link""#).count();
    assert_eq!(links, 0, "no rows on the miss: {body}");

    // Store scoping: "lamp" exists only in the default store's listing.
    let out = spawn_cgi(Some("m=shop&c=search&s=sundial&q=lamp"), &db_env);
    let (_headers, body) = wire::split_out(out);
    assert!(
        body.contains("No products found")
            && !body.contains(r#"href="?m=shop&c=product&id=1&s=sundial""#),
        "the search is store-scoped: {body}"
    );

    // Absent `q`: the full listing (the source's `find("")` = everything).
    let out = spawn_cgi(Some("m=shop&c=search"), &db_env);
    let (_headers, body) = wire::split_out(out);
    let links = body.matches(r#"class="shop-product-link""#).count();
    assert_eq!(links, 24, "absent q is the full listing: {body}");
}

/// Ticket 09 spawn pin (spec §8 "product"): the detail — the `c=media`
/// image URL (640×480), the name, the store-currency price, the
/// add-to-cart CTA (the ticket-10 `do_add` target, store-scoped), and the
/// back link. Unknown / other-store `id` → the 404 page.
#[test]
fn the_product_detail_pins_the_image_price_and_the_add_to_cart_cta() {
    let (test_db, _db) = match census_db() {
        Some(c) => c,
        None => return,
    };
    let db_env = [("MYSHOP_DB_NAME", test_db.as_str())];

    let out = spawn_cgi(Some("m=shop&c=product&id=1"), &db_env);
    let (headers, body) = wire::split_out(out);
    assert!(headers.starts_with("Status: 200\r\n"), "headers: {headers}");
    assert!(
        body.contains("<h1>Table Lamp</h1>"),
        "the product name: {body}"
    );
    assert!(
        body.contains(r#"src="?m=shop&c=media&id=1""#)
            && body.contains(r#"width="640" height="480""#),
        "the image through the media route: {body}"
    );
    assert!(
        body.contains(r#"class="shop-product-price">฿150.00"#),
        "the price in the store currency: {body}"
    );
    assert!(
        body.contains(r#"href="?m=shop&c=cart&a=do_add&id=1&s=altura""#)
            && body.contains("Add to cart"),
        "the add-to-cart CTA targets do_add, store-scoped: {body}"
    );
    assert!(
        body.contains(r#"href="?m=shop&c=home&tab=all&s=altura""#),
        "the back link (the home's All products tab, ticket myshop-ui 01): {body}"
    );

    // Unknown product → the 404 page (never a 500).
    let out = spawn_cgi(Some("m=shop&c=product&id=9999"), &db_env);
    let (headers, body) = wire::split_out(out);
    assert!(headers.starts_with("Status: 404\r\n"), "headers: {headers}");
    assert!(body.contains("No such product."), "the 404 arm: {body}");
    assert!(
        body.contains(r#"href="?m=shop&c=home&tab=all&s=altura">Back to products"#),
        "the 404's back link (the home's All products tab, ticket myshop-ui 01): {body}"
    );

    // Another store's product id → the same 404 (store-scoped resolution).
    let out = spawn_cgi(Some("m=shop&c=product&s=sundial&id=1"), &db_env);
    let (headers, body) = wire::split_out(out);
    assert!(headers.starts_with("Status: 404\r\n"), "headers: {headers}");
    assert!(
        body.contains("No such product."),
        "store-scoped 404: {body}"
    );
}

/// Ticket 09 spawn pin (spec §8 "media (binary)"): the `c=media` route
/// serves the re-derived PNG bytes for the row's `storage_key` under the
/// row's `mime_type` — the exact bytes are the deterministic generator's
/// output for the seeded census key (and their `sha256` matches the
/// row's stored pin). Unknown `id` → the binary 404.
#[test]
fn the_media_route_serves_the_re_derived_bytes_and_404s_unknown_rows() {
    let (test_db, mut db) = match census_db() {
        Some(c) => c,
        None => return,
    };
    let db_env = [("MYSHOP_DB_NAME", test_db.as_str())];

    // The census pin: media row 1 is the default store's product-00.
    let media = StorefrontMedia::find(&mut db, 1, &HashSet::new())
        .expect("media row read")
        .expect("media row 1 seeded");
    assert_eq!(
        media.storage_key, "media/altura/product-00.png",
        "the census storage_key pin"
    );
    let expected = product_image_bytes(&media.storage_key);
    assert_eq!(
        media.byte_size as usize,
        expected.len(),
        "the stored byte_size pin"
    );

    let out = spawn_cgi(Some("m=shop&c=media&id=1"), &db_env);
    let (headers, body) = wire::split_out_binary(out);
    assert!(headers.starts_with("Status: 200\r\n"), "headers: {headers}");
    assert!(
        headers.contains("Content-Type: image/png"),
        "the row's mime_type: {headers}"
    );
    assert_eq!(
        body, expected,
        "the wire bytes are the generator's output for the seeded storage_key"
    );
    assert_eq!(sha256_hex(&body), media.sha256, "the stored sha256 pin");

    // Unknown media row → the binary 404.
    let out = spawn_cgi(Some("m=shop&c=media&id=9999"), &db_env);
    let (headers, _body) = wire::split_out_binary(out);
    assert!(
        headers.starts_with("Status: 404\r\n"),
        "the media 404: {headers}"
    );
}

// ---------------------------------------------------------------------------
// Product-media ticket 04 spawn pins (spec §2.4) — the disk-first
// `c=media` route against the seeded `test-myshop` census: the row's
// picture file under `MYSHOP_MEDIA_DIR` wins when it exists; the
// generated placeholder stands when it doesn't (the file absent / the
// root unresolvable / the `storage_key` malformed); a soft-deleted
// row keeps serving. Every act pins `MYSHOP_MEDIA_DIR` to a throwaway
// dir (hermetic against the developer's real `$HOME` — the spawn's
// cleared env never carries `HOME`, so without the pin the route has
// no root at all). Graceful skip when the socket is down.
// ---------------------------------------------------------------------------

/// A throwaway media root for one harness act (unique per name + pid;
/// `RUST_TEST_THREADS=1` keeps the parallel suites from sharing it) —
/// the `MYSHOP_MEDIA_DIR` target ticket 04's route pins and ticket
/// 03's upload acts both pin (hermetic against the developer's real
/// `$HOME`, the ticket-03 harness contract); built on [`throwaway_dir`],
/// the `MYSHOP_MEDIA_DIR` twin of [`cart_sessions_dir`].
fn media_dir(tag: &str) -> String {
    throwaway_dir("media", tag).to_str().unwrap().to_string()
}

/// Product-media ticket 04 pin (spec §2.4): a picture file placed at
/// the census media row's path (row 1's `media/altura/product-00.png`
/// → `<media dir>/altura/product-00.png`, the `media_file_path` join)
/// with distinct bytes wins over the generated placeholder — the route
/// serves the file's bytes (the sha256 diffs against the file, not the
/// generated image) under the row's `mime_type`.
#[test]
fn the_media_route_serves_the_disk_picture_when_the_file_exists() {
    let (test_db, mut db) = match census_db() {
        Some(c) => c,
        None => return,
    };
    // The census pin: media row 1 is the default store's product-00.
    let media = StorefrontMedia::find(&mut db, 1, &HashSet::new())
        .expect("media row read")
        .expect("media row 1 seeded");
    assert_eq!(
        media.storage_key, "media/altura/product-00.png",
        "the census storage_key pin"
    );

    // The throwaway media root + the row's picture file with distinct
    // bytes (not the placeholder's — the assertion below diffs the two).
    let dir = media_dir("disk_first");
    std::fs::create_dir_all(format!("{dir}/altura")).unwrap();
    let disk_bytes: Vec<u8> = (0..512u32).map(|i| (i % 251) as u8).collect();
    std::fs::write(format!("{dir}/altura/product-00.png"), &disk_bytes).unwrap();

    let out = spawn_cgi(
        Some("m=shop&c=media&id=1"),
        &[
            ("MYSHOP_DB_NAME", test_db.as_str()),
            ("MYSHOP_MEDIA_DIR", dir.as_str()),
        ],
    );
    let (headers, body) = wire::split_out_binary(out);
    assert!(headers.starts_with("Status: 200\r\n"), "headers: {headers}");
    assert!(
        headers.contains("Content-Type: image/png"),
        "the row's mime_type: {headers}"
    );
    // The sha256 diff: the wire bytes are the file's …
    assert_eq!(
        body, disk_bytes,
        "the route serves the picture file's bytes"
    );
    // … not the generated placeholder's (the distinct bytes can't
    // collide with the 640×480 PNG's encoding).
    assert_ne!(
        sha256_hex(&body),
        sha256_hex(&product_image_bytes(&media.storage_key)),
        "the bytes are the file's, not the generated placeholder's"
    );
}

/// Product-media ticket 04 pin (spec §2.4): a malformed `storage_key`
/// row (direct DB insert — the key has no `media/<slug>/<file>` shape,
/// so it never resolves to a file) degrades to the generated
/// placeholder: the route re-derives the bytes from the key under the
/// row's `mime_type` — no crash, no 500.
#[test]
fn the_media_route_falls_back_to_the_generated_bytes_for_a_malformed_storage_key() {
    use core::models::shop::storefront_media::{storefront_media_table, SLOT_PRODUCT};

    let (test_db, mut db) = match census_db() {
        Some(c) => c,
        None => return,
    };
    // The throwaway row: a bare file name — no `media/` prefix, the
    // malformed shape (the `media_file_path` join returns `None`).
    let malformed = "product-99.png";
    let generated = product_image_bytes(malformed);
    let mut media = StorefrontMedia {
        store_id: 1,
        slot: SLOT_PRODUCT.into(),
        storage_key: malformed.into(),
        original_name: malformed.into(),
        mime_type: "image/png".into(),
        byte_size: generated.len() as i32,
        width: 640,
        height: 480,
        sha256: sha256_hex(&generated),
        alt_text: "Malformed-key pin".into(),
        ..StorefrontMedia::default()
    };
    storefront_media_table()
        .create(&mut db, &mut media)
        .expect("the malformed-key media row inserts");
    let media_id = media.id;

    // An empty media root: the key is malformed anyway, but the act
    // pins the dir like every ticket-04 act.
    let dir = media_dir("malformed_key");
    let out = spawn_cgi(
        Some(&format!("m=shop&c=media&id={media_id}")),
        &[
            ("MYSHOP_DB_NAME", test_db.as_str()),
            ("MYSHOP_MEDIA_DIR", dir.as_str()),
        ],
    );
    // The row goes right after the request — the census stays clean
    // even if an assertion below panics.
    storefront_media_table()
        .delete_record(&mut db, media_id)
        .expect("the malformed-key media row deletes");

    let (headers, body) = wire::split_out_binary(out);
    assert!(headers.starts_with("Status: 200\r\n"), "headers: {headers}");
    assert!(
        headers.contains("Content-Type: image/png"),
        "the row's mime_type: {headers}"
    );
    assert_eq!(
        body, generated,
        "the malformed key degrades to the generated placeholder"
    );
}

/// Product-media ticket 04 pin (spec §2.4 / Q6): a product's deletion
/// soft-deletes its media row (the product rows go, the row stays) —
/// the route ignores `deleted_at`, so with the picture file present
/// the already-pinned URL keeps serving the disk bytes.
#[test]
fn the_media_route_keeps_serving_a_soft_deleted_row_with_the_disk_file() {
    use core::models::shop::storefront_media::{storefront_media_table, SLOT_PRODUCT};

    let (test_db, mut db) = match census_db() {
        Some(c) => c,
        None => return,
    };
    // The post-delete shape of a product's media row: the soft-delete
    // marker set (the office `delete` write's state), the key still
    // well-formed. The picture file on disk carries distinct bytes.
    let disk_bytes: Vec<u8> = (0..512u32).map(|i| (i % 199 + 7) as u8).collect();
    let mut media = StorefrontMedia {
        store_id: 1,
        slot: SLOT_PRODUCT.into(),
        storage_key: "media/altura/office-999999.png".into(),
        original_name: "office-999999.png".into(),
        mime_type: "image/png".into(),
        byte_size: disk_bytes.len() as i32,
        width: 640,
        height: 480,
        sha256: sha256_hex(&disk_bytes),
        alt_text: "Soft-deleted pin".into(),
        deleted_at: Some(chrono::Utc::now().naive_local()),
        ..StorefrontMedia::default()
    };
    storefront_media_table()
        .create(&mut db, &mut media)
        .expect("the soft-deleted media row inserts");
    let media_id = media.id;

    // The picture file at the row's path (`media_file_path` join).
    let dir = media_dir("soft_deleted");
    std::fs::create_dir_all(format!("{dir}/altura")).unwrap();
    std::fs::write(format!("{dir}/altura/office-999999.png"), &disk_bytes).unwrap();

    let out = spawn_cgi(
        Some(&format!("m=shop&c=media&id={media_id}")),
        &[
            ("MYSHOP_DB_NAME", test_db.as_str()),
            ("MYSHOP_MEDIA_DIR", dir.as_str()),
        ],
    );
    // The row goes right after the request — the census stays clean
    // even if an assertion below panics.
    storefront_media_table()
        .delete_record(&mut db, media_id)
        .expect("the soft-deleted media row deletes");

    let (headers, body) = wire::split_out_binary(out);
    assert!(headers.starts_with("Status: 200\r\n"), "headers: {headers}");
    assert_eq!(
        body, disk_bytes,
        "the soft-deleted row keeps serving the picture file's bytes"
    );
    assert_ne!(
        sha256_hex(&body),
        sha256_hex(&product_image_bytes("media/altura/office-999999.png")),
        "the bytes are the file's, not the generated placeholder's"
    );
}

// ---------------------------------------------------------------------------
// Ticket 10 spawn pins (spec §8 "cart add/remove (classic + htmx shapes)")
// — the session cart against the seeded `test-myshop` census (product 1
// "Table Lamp" ฿150.00 in `altura`; product 25 "Ethiopia Yirgacheffe
// Beans 250g" ฿150.00 in `sundial`; products 49/50 $8.99 / $12.36 in
// `pepita`). Each test owns a throwaway `MYSHOP_SESSIONS_DIR`; the on-disk
// session file is `{dir}/spd7_{id}` (the framework `common` prefix).
// Graceful skip when the socket is down.
// ---------------------------------------------------------------------------

/// The POST-body twin of [`spawn_cgi`]: the same cleared environment
/// (the ticket 11 `do_place` pin — `REQUEST_METHOD=POST` + a
/// form-encoded `CONTENT_LENGTH` + the body on the piped stdin, the way
/// Apache delivers a classic form POST; the query keeps the routing
/// fields, the body carries the form fields).
fn spawn_cgi_post(query: &str, body: &str, extra_env: &[(&str, &str)]) -> std::process::Output {
    let mut cmd = cgi_command();
    cmd.env("REQUEST_METHOD", "POST")
        .env("CONTENT_LENGTH", body.len().to_string())
        .env("CONTENT_TYPE", "application/x-www-form-urlencoded")
        .env("QUERY_STRING", query);
    for (k, v) in extra_env {
        cmd.env(k, v);
    }
    let mut child = cmd
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("spawn the built myshop binary");
    child
        .stdin
        .as_mut()
        .expect("piped stdin")
        .write_all(body.as_bytes())
        .expect("the form body writes");
    child.wait_with_output().expect("the post request exits")
}

/// A throwaway sessions dir for one test (unique per name + pid; RUST_
/// TEST_THREADS=1 keeps the parallel suites from sharing it) — built
/// on [`throwaway_dir`].
fn cart_sessions_dir(tag: &str) -> String {
    throwaway_dir("cart", tag).to_str().unwrap().to_string()
}

/// The `mshop` session id off a response header block
/// (`Set-Cookie: mshop=<id>; Path=/; HttpOnly`); `None` when the response
/// carries no `mshop` cookie.
fn mshop_session_id(headers: &str) -> Option<String> {
    headers
        .lines()
        .find_map(|l| l.strip_prefix("Set-Cookie: mshop="))
        .and_then(|v| v.split(';').next())
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(str::to_string)
}

/// The response body with the framework's `<!-- stats: … -->` trailer
/// line stripped (the empty-body HX-Redirect navigation's assert shape).
fn body_without_stats(body: &str) -> String {
    body.lines()
        .filter(|l| !l.trim_start().starts_with("<!-- stats:"))
        .collect()
}

/// The established session's on-disk file content (the bag's wire
/// shape: the per-store `cart_<slug>` keys + the `flash` bag).
fn session_file(sessions: &str, id: &str) -> String {
    std::fs::read_to_string(format!("{sessions}/spd7_{id}")).unwrap_or_else(|e| {
        panic!("session file missing after the write ({sessions}/spd7_{id}): {e}")
    })
}

/// Ticket 10 spawn pin (spec §8 "cart add … classic"): the pinned
/// product-page CTA target (`do_add`, GET) answers the classic 302 back
/// to the store-scoped cart + the guest session's `Set-Cookie`; the
/// session file carries the per-store bag line (`"cart_altura":"1:1"`),
/// and the followed cart page renders the line (image, name, unit
/// price), the qty steppers' `a=` targets, the remove form, the
/// minor-unit total, and the checkout CTA.
#[test]
fn do_add_classic_wires_the_session_and_the_line_lands_on_the_cart_page() {
    let (test_db, _db) = match census_db() {
        Some(c) => c,
        None => return,
    };
    let sessions = cart_sessions_dir("add_classic");
    let db_env = test_db.as_str();

    // The add (GET, no cookie → the guest session is created + written).
    let out = spawn_cgi(
        Some("m=shop&c=cart&a=do_add&id=1&s=altura"),
        &[
            ("MYSHOP_DB_NAME", db_env),
            ("MYSHOP_SESSIONS_DIR", sessions.as_str()),
        ],
    );
    let (headers, _body) = wire::split_out(out);
    assert!(headers.starts_with("Status: 302\r\n"), "headers: {headers}");
    assert!(
        headers
            .split("\r\n")
            .any(|l| l == "Location: ?m=shop&c=cart&s=altura"),
        "the classic add bounces back to the store-scoped cart: {headers}"
    );
    let id = mshop_session_id(&headers).expect("the mshop guest-session cookie");
    assert_eq!(id.len(), 16, "the framework session id length: {id}");
    // The session file: the per-store bag key carries the line.
    let file = session_file(&sessions, &id);
    assert!(
        file.contains(r#""cart_altura":"1:1""#),
        "the per-store bag line in the session file: {file}"
    );

    // The followed cart page: the line + the controls + the total + the
    // checkout CTA, all store-scoped.
    let out = spawn_cgi(
        Some("m=shop&c=cart&s=altura"),
        &[
            ("MYSHOP_DB_NAME", db_env),
            ("MYSHOP_SESSIONS_DIR", sessions.as_str()),
            ("HTTP_COOKIE", &format!("mshop={id}")),
        ],
    );
    let (_headers, body) = wire::split_out(out);
    assert!(
        body.contains(r#"id="cart-region""#),
        "the htmx swap target region: {body}"
    );
    assert!(
        body.contains(r#"src="?m=shop&c=media&id=1""#)
            && body.contains(r#"href="?m=shop&c=product&id=1&s=altura">Table Lamp"#),
        "the line's image + name: {body}"
    );
    assert!(
        body.contains(r#"action="?m=shop&c=cart&a=do_add&id=1&qty=2&s=altura""#)
            && body.contains(r#"action="?m=shop&c=cart&a=do_remove&id=1&qty=0&s=altura""#),
        "the qty steppers' a= targets (up set-to-2, down set-to-0): {body}"
    );
    assert!(
        body.contains(r#"action="?m=shop&c=cart&a=do_remove&id=1&s=altura""#),
        "the line's remove form: {body}"
    );
    assert!(
        body.contains(r#"<span class="qty-value">1</span>"#),
        "the qty value: {body}"
    );
    assert!(
        body.contains(r#"class="cart-total">฿150.00"#),
        "the minor-unit total in the store currency: {body}"
    );
    assert!(
        body.contains(r#"href="?m=shop&c=checkout&s=altura""#) && body.contains("Checkout"),
        "the checkout CTA targets the store-scoped c=checkout: {body}"
    );
    // The "Continue shopping" ghost (ticket myshop-ui 01): the bare home
    // href, sitting immediately left of the checkout CTA.
    let continue_shopping = body
        .find(r#"href="?m=shop&c=home&s=altura">Continue shopping"#)
        .expect("the continue-shopping ghost link");
    let checkout_cta = body
        .find(r#"href="?m=shop&c=checkout&s=altura""#)
        .expect("the checkout CTA");
    assert!(
        continue_shopping < checkout_cta,
        "the continue-shopping ghost sits left of the checkout CTA: {body}"
    );
}

/// Ticket myshop-ui 03 spawn pin (live census): the "View Cart (N)"
/// chip's count is the **total quantity** across the resolved store's
/// bag lines — including the unavailable / delisted lines (the count
/// answers "how many items did you put in the cart," independent of
/// current availability; the cart subtotal's resolvable-only rule does
/// not apply). The bag is driven through the `do_add` wire, then product
/// 1 is delisted — its qty still stands in the header count.
#[test]
fn the_view_cart_count_is_the_total_quantity_including_the_delisted_lines() {
    let (test_db, mut db) = match census_db() {
        Some(c) => c,
        None => return,
    };
    let db_env = test_db.as_str();
    let sessions = cart_sessions_dir("cart_count");

    let altura_id: i32 = db
        .single("select id from stores where store_slug = 'altura'")
        .unwrap()
        .and_then(|v| v.parse::<i32>().ok())
        .expect("the altura store id");

    // Drive the bag through the do_add wire: product 1 → qty 2, product 2
    // → qty 3 (two lines, total qty 5). A `qty` param on do_add is the
    // set-to-target upsert; a new line lands at the target.
    let out = spawn_cgi(
        Some("m=shop&c=cart&a=do_add&id=1&qty=2&s=altura"),
        &[
            ("MYSHOP_DB_NAME", db_env),
            ("MYSHOP_SESSIONS_DIR", sessions.as_str()),
        ],
    );
    let (headers, _body) = wire::split_out(out);
    let id = mshop_session_id(&headers).expect("the guest-session cookie");
    let out = spawn_cgi(
        Some("m=shop&c=cart&a=do_add&id=2&qty=3&s=altura"),
        &[
            ("MYSHOP_DB_NAME", db_env),
            ("MYSHOP_SESSIONS_DIR", sessions.as_str()),
            ("HTTP_COOKIE", &format!("mshop={id}")),
        ],
    );
    let (_headers, _body) = wire::split_out(out);
    // The bag now carries both lines (total qty 5).
    let file = session_file(&sessions, &id);
    assert!(
        file.contains(r#""cart_altura":"1:2,2:3""#),
        "the seeded bag carries both lines: {file}"
    );

    // Delist product 1 in altura (its store_products visibility off): the
    // line no longer resolves, but its qty still stands in the count.
    db.execute(&format!(
        "update store_products set is_visible = 0 \
         where product_id = 1 and store_id = {altura_id}"
    ))
    .expect("product 1 delists");

    // The cart page: the header's View Cart chip carries the total
    // quantity (5 — the delisted line's 2 + the resolvable line's 3); the
    // region shows product 1's line as "no longer available".
    let out = spawn_cgi(
        Some("m=shop&c=cart&s=altura"),
        &[
            ("MYSHOP_DB_NAME", db_env),
            ("MYSHOP_SESSIONS_DIR", sessions.as_str()),
            ("HTTP_COOKIE", &format!("mshop={id}")),
        ],
    );
    let (_headers, body) = wire::split_out(out);
    assert!(
        body.contains("View Cart (5)"),
        "the header count is the total quantity, the delisted line \
         included: {body}"
    );
    assert!(
        body.contains("No longer available"),
        "the delisted line renders its unavailable shape: {body}"
    );

    // Restore the census visibility (the pin's write stays out of the
    // read pre-state).
    db.execute(&format!(
        "update store_products set is_visible = 1 \
         where product_id = 1 and store_id = {altura_id}"
    ))
    .expect("product 1 re-lists");
}

/// Ticket 10 spawn pin (spec §8 "cart add … htmx shape"): the same
/// target with `HX-Request: true` (a POST, query + body-merged params)
/// answers 200 + the session's `Set-Cookie` + the `#cart-region`
/// fragment alone — no doctype, no `HX-Redirect` — and the upsert is
/// the increment (the re-add bumps the line 1 → 2; the total follows:
/// ฿300.00).
#[test]
fn do_add_htmx_swaps_the_cart_region_fragment_and_increments_the_line() {
    let (test_db, _db) = match census_db() {
        Some(c) => c,
        None => return,
    };
    let sessions = cart_sessions_dir("add_htmx");
    let db_env = test_db.as_str();

    // Establish the session on the classic wire.
    let out = spawn_cgi(
        Some("m=shop&c=cart&a=do_add&id=1&s=altura"),
        &[
            ("MYSHOP_DB_NAME", db_env),
            ("MYSHOP_SESSIONS_DIR", sessions.as_str()),
        ],
    );
    let id = mshop_session_id(&wire::split_out(out).0).expect("the guest-session cookie");
    let cookie = format!("mshop={id}");

    // The htmx re-add: the fragment + the increment upsert.
    let out = spawn_cgi(
        Some("m=shop&c=cart&a=do_add&id=1&s=altura"),
        &[
            ("MYSHOP_DB_NAME", db_env),
            ("MYSHOP_SESSIONS_DIR", sessions.as_str()),
            ("HTTP_COOKIE", &cookie),
            ("HTTP_HX_REQUEST", "true"),
            ("REQUEST_METHOD", "POST"),
        ],
    );
    let (headers, body) = wire::split_out(out);
    assert!(headers.starts_with("Status: 200\r\n"), "headers: {headers}");
    assert!(
        headers
            .lines()
            .any(|l| l == format!("Set-Cookie: {cookie}; Path=/; HttpOnly")),
        "the session write-back rides the Set-Cookie: {headers}"
    );
    assert!(
        !headers.contains("HX-Redirect"),
        "the in-place swap carries no navigation: {headers}"
    );
    assert!(
        body.starts_with(r#"<div id="cart-region">"#),
        "the fragment is the cart region alone: {body}"
    );
    assert!(
        !body.contains("<!DOCTYPE") && !body.contains("site-header"),
        "no document chrome in the fragment: {body}"
    );
    assert!(
        body.contains(r#"<span class="qty-value">2</span>"#),
        "the re-add incremented the line: {body}"
    );
    assert!(
        body.contains(r#"class="cart-total">฿300.00"#),
        "the 2 × ฿150.00 total in minor units: {body}"
    );
    // The bag followed suit on disk.
    assert!(
        session_file(&sessions, &id).contains(r#""cart_altura":"1:2""#),
        "the incremented line in the session file"
    );
}

/// Ticket 10 spawn pin (spec §8 "qty bounds"): the clamps land on the
/// wire — `do_add&qty=100` caps at 99 (the `+` button renders
/// `disabled` at the cap, the total is 99 × ฿150.00 = ฿14850.00), the
/// capped increment holds at 99, `do_remove&qty=2` steers back down
/// (฿300.00), an absent-`qty` `do_remove` removes the line (the empty
/// state), and the second remove is an idempotent no-op.
#[test]
fn the_qty_bounds_pin_the_clamps_the_cap_and_the_remove() {
    let (test_db, _db) = match census_db() {
        Some(c) => c,
        None => return,
    };
    let sessions = cart_sessions_dir("qty_bounds");
    let db_env = test_db.as_str();

    let out = spawn_cgi(
        Some("m=shop&c=cart&a=do_add&id=1&s=altura"),
        &[
            ("MYSHOP_DB_NAME", db_env),
            ("MYSHOP_SESSIONS_DIR", sessions.as_str()),
        ],
    );
    let id = mshop_session_id(&wire::split_out(out).0).expect("cookie");
    let cookie = format!("mshop={id}");

    fn hx_spawn(query: &str, db_env: &str, sessions: &str, cookie: &str) -> String {
        let out = spawn_cgi(
            Some(query),
            &[
                ("MYSHOP_DB_NAME", db_env),
                ("MYSHOP_SESSIONS_DIR", sessions),
                ("HTTP_COOKIE", cookie),
                ("HTTP_HX_REQUEST", "true"),
                ("REQUEST_METHOD", "POST"),
            ],
        );
        wire::split_out(out).1
    }

    // qty=100 → the cap: 99, the up button `disabled`, the total
    // ฿14850.00.
    let body = hx_spawn(
        "m=shop&c=cart&a=do_add&id=1&qty=100&s=altura",
        db_env,
        &sessions,
        &cookie,
    );
    assert!(
        body.contains(r#"<span class="qty-value">99</span>"#),
        "qty=100 clamps to 99: {body}"
    );
    assert!(
        body.contains(r#"action="?m=shop&c=cart&a=do_add&id=1&qty=100&s=altura""#),
        "the at-cap up form still targets set-to-100 (the server clamps): {body}"
    );
    assert!(
        body.contains(r#"<button class="qty-btn" type="submit" disabled"#),
        "the up button is disabled at the cap: {body}"
    );
    assert!(
        body.contains(r#"class="cart-total">฿14850.00"#),
        "the 99 × ฿150.00 total: {body}"
    );
    // The increment at the cap holds (re-adding can't overshoot).
    let body = hx_spawn(
        "m=shop&c=cart&a=do_add&id=1&s=altura",
        db_env,
        &sessions,
        &cookie,
    );
    assert!(
        body.contains(r#"<span class="qty-value">99</span>"#),
        "the capped increment holds at 99: {body}"
    );
    // Down to 2: the total follows (฿300.00).
    let body = hx_spawn(
        "m=shop&c=cart&a=do_remove&id=1&qty=2&s=altura",
        db_env,
        &sessions,
        &cookie,
    );
    assert!(
        body.contains(r#"<span class="qty-value">2</span>"#)
            && body.contains(r#"class="cart-total">฿300.00"#),
        "do_remove&qty=2 steers down: {body}"
    );
    // Remove (absent qty): the empty state.
    let body = hx_spawn(
        "m=shop&c=cart&a=do_remove&id=1&s=altura",
        db_env,
        &sessions,
        &cookie,
    );
    assert!(
        body.contains("Your cart is empty") && !body.contains("Table Lamp"),
        "the remove empties the cart: {body}"
    );
    // A second remove: the idempotent no-op (still empty, still 200).
    let body = hx_spawn(
        "m=shop&c=cart&a=do_remove&id=1&s=altura",
        db_env,
        &sessions,
        &cookie,
    );
    assert!(
        body.contains("Your cart is empty"),
        "the absent-line remove is a no-op: {body}"
    );
    assert!(
        session_file(&sessions, &id).contains(r#""cart_altura":"""#),
        "the emptied key stays in the bag (the store scoping marker)"
    );
}

/// Ticket 10 spawn pin (spec §8 "totals math (minor units, currency
/// symbol)"): a second-currency store (`pepita`, USD) — two lines of
/// distinct prices sum in minor units and render with the store's
/// symbol: 2 × $8.99 + 1 × $12.36 = $30.34.
#[test]
fn the_totals_are_minor_units_in_the_store_currency() {
    let (test_db, _db) = match census_db() {
        Some(c) => c,
        None => return,
    };
    let sessions = cart_sessions_dir("totals_usd");
    let db_env = test_db.as_str();

    let out = spawn_cgi(
        Some("m=shop&c=cart&a=do_add&id=49&s=pepita"),
        &[
            ("MYSHOP_DB_NAME", db_env),
            ("MYSHOP_SESSIONS_DIR", sessions.as_str()),
        ],
    );
    let id = mshop_session_id(&wire::split_out(out).0).expect("cookie");
    let cookie = format!("mshop={id}");

    // Increment 49 to qty 2, then add 50 (classic adds: 302s, the empty
    // bodies are not the view target).
    for add in [
        "m=shop&c=cart&a=do_add&id=49&s=pepita",
        "m=shop&c=cart&a=do_add&id=50&s=pepita",
    ] {
        let out = spawn_cgi(
            Some(add),
            &[
                ("MYSHOP_DB_NAME", db_env),
                ("MYSHOP_SESSIONS_DIR", sessions.as_str()),
                ("HTTP_COOKIE", &cookie),
            ],
        );
        wire::assert_redirect(out, "?m=shop&c=cart&s=pepita");
    }
    // The followed cart page: the totals.
    let out = spawn_cgi(
        Some("m=shop&c=cart&s=pepita"),
        &[
            ("MYSHOP_DB_NAME", db_env),
            ("MYSHOP_SESSIONS_DIR", sessions.as_str()),
            ("HTTP_COOKIE", &cookie),
        ],
    );
    let (_headers, body) = wire::split_out(out);
    assert!(
        body.contains(r#"class="cart-total">$30.34"#),
        "the minor-unit sum across the two lines: {body}"
    );
    // The line cells: 2 × $8.99 = $17.98, and the $12.36 line.
    assert!(
        body.contains(">$17.98") && body.contains(">$12.36"),
        "the per-line minor totals: {body}"
    );
    assert!(
        body.contains(">$8.99"),
        "the unit prices keep the store symbol: {body}"
    );
    // The bag: both lines, pepita-scoped, in insertion order.
    assert!(
        session_file(&sessions, &id).contains(r#""cart_pepita":"49:2,50:1""#),
        "the pepita-scoped bag value"
    );
}

/// Ticket 10 spawn pin (spec §8 "store-scoping (add in store A, view
/// store B)"): the session carries the lines per store — the add in
/// `altura` and the add in `sundial` land under their own bag keys,
/// each store's cart page shows only its own line, and an add of a
/// foreign product id flashes without creating a line in the local
/// bag.
#[test]
fn the_cart_is_scoped_per_store_in_the_session() {
    let (test_db, _db) = match census_db() {
        Some(c) => c,
        None => return,
    };
    let sessions = cart_sessions_dir("store_scope");
    let db_env = test_db.as_str();

    // Add in altura (product 1), then in sundial (product 25).
    let out = spawn_cgi(
        Some("m=shop&c=cart&a=do_add&id=1&s=altura"),
        &[
            ("MYSHOP_DB_NAME", db_env),
            ("MYSHOP_SESSIONS_DIR", sessions.as_str()),
        ],
    );
    let id = mshop_session_id(&wire::split_out(out).0).expect("cookie");
    let cookie = format!("mshop={id}");
    let out = spawn_cgi(
        Some("m=shop&c=cart&a=do_add&id=25&s=sundial"),
        &[
            ("MYSHOP_DB_NAME", db_env),
            ("MYSHOP_SESSIONS_DIR", sessions.as_str()),
            ("HTTP_COOKIE", &cookie),
        ],
    );
    wire::assert_redirect(out, "?m=shop&c=cart&s=sundial");
    // The one session file carries both stores' keys.
    let file = session_file(&sessions, &id);
    assert!(
        file.contains(r#""cart_altura":"1:1""#) && file.contains(r#""cart_sundial":"25:1""#),
        "the per-store keys in one session: {file}"
    );

    // View store B (sundial): only B's line; the default-store view
    // (absent s= → altura): only altura's line.
    fn view(query: &str, db_env: &str, sessions: &str, cookie: &str) -> String {
        let out = spawn_cgi(
            Some(query),
            &[
                ("MYSHOP_DB_NAME", db_env),
                ("MYSHOP_SESSIONS_DIR", sessions),
                ("HTTP_COOKIE", cookie),
            ],
        );
        wire::split_out(out).1
    }
    let body = view("m=shop&c=cart&s=sundial", db_env, &sessions, &cookie);
    assert!(
        body.contains("Ethiopia Yirgacheffe Beans 250g") && !body.contains("Table Lamp"),
        "the sundial cart shows only the sundial line: {body}"
    );
    assert!(
        body.contains(r#"href="?m=shop&c=checkout&s=sundial""#),
        "the checkout CTA stays store-scoped: {body}"
    );
    let body = view("m=shop&c=cart", db_env, &sessions, &cookie);
    assert!(
        body.contains("Table Lamp") && !body.contains("Ethiopia Yirgacheffe Beans 250g"),
        "the default store's cart shows only its own line: {body}"
    );

    // The foreign-product add (sundial's product 25, in altura's cart):
    // the htmx fragment carries the flash, and altura's bag gains no
    // line.
    let out = spawn_cgi(
        Some("m=shop&c=cart&a=do_add&id=25&s=altura"),
        &[
            ("MYSHOP_DB_NAME", db_env),
            ("MYSHOP_SESSIONS_DIR", sessions.as_str()),
            ("HTTP_COOKIE", &cookie),
            ("HTTP_HX_REQUEST", "true"),
            ("REQUEST_METHOD", "POST"),
        ],
    );
    let (headers, body) = wire::split_out(out);
    assert!(
        headers.starts_with("Status: 200\r\n")
            && body.contains("That product is no longer available."),
        "the unknown-for-this-store product flashes: {body}"
    );
    assert!(
        body.contains(r#"<span class="qty-value">1</span>"#)
            && !body.contains("Ethiopia Yirgacheffe Beans 250g"),
        "the flash created no line — the altura cart is unchanged: {body}"
    );
    assert!(
        session_file(&sessions, &id).contains(r#""cart_altura":"1:1""#),
        "the altura key still carries only product 1"
    );
}

// ---------------------------------------------------------------------------
// Ticket 11 spawn pins (spec §8 "checkout place, order") — the storefront
// write surface against the seeded `test-myshop` census (altura's product 1
// "Table Lamp" ฿150.00 / product 3 "Linen Throw Pillow" ฿174.00; the five
// seeded orders incl. the unpaid altura `ST-9F3A7C21B4E8` and the paid
// hedgerow `ST-8D2B5C60F417`). Each test owns a throwaway
// `MYSHOP_SESSIONS_DIR`;
// placement writes to `test-myshop` (the census stays the read pre-state,
// the placed rows are the delta this ticket asserts). Graceful skip when
// the socket is down.
// ---------------------------------------------------------------------------

/// Seed the `altura` bag with product 1 × 2 + product 3 × 1 (the
/// ticket-10 classic `do_add` wire) and return `(sessions dir, the
/// established session id, the `MYSHOP_DB_NAME` value)`. Each add
/// round-trips the previous add's `Set-Cookie` guest session — one bag
/// across the three spawns.
fn seed_altura_cart(tag: &str) -> (String, String, String) {
    let db_env = MyshopSite::Local.test_db_name();
    let sessions = cart_sessions_dir(tag);
    let mut cookie: Option<String> = None;
    for add in [
        "m=shop&c=cart&a=do_add&id=1&s=altura",
        "m=shop&c=cart&a=do_add&id=1&s=altura",
        "m=shop&c=cart&a=do_add&id=3&s=altura",
    ] {
        let out = match cookie.as_deref() {
            Some(c) => spawn_cgi(
                Some(add),
                &[
                    ("MYSHOP_DB_NAME", db_env.as_str()),
                    ("MYSHOP_SESSIONS_DIR", sessions.as_str()),
                    ("HTTP_COOKIE", c),
                ],
            ),
            None => spawn_cgi(
                Some(add),
                &[
                    ("MYSHOP_DB_NAME", db_env.as_str()),
                    ("MYSHOP_SESSIONS_DIR", sessions.as_str()),
                ],
            ),
        };
        let (headers, _body) = wire::split_out(out);
        assert!(headers.starts_with("Status: 302\r\n"), "headers: {headers}");
        assert!(
            headers
                .split("\r\n")
                .any(|l| l == "Location: ?m=shop&c=cart&s=altura"),
            "the add bounces to the store-scoped cart: {headers}"
        );
        let id = mshop_session_id(&headers).expect("the add's session write-back");
        cookie = Some(format!("mshop={id}"));
    }
    let id = cookie
        .expect("the three adds ran")
        .trim_start_matches("mshop=")
        .to_string();
    (sessions, id, db_env)
}

/// Ticket 11 spawn pin (spec §3.1 `c=checkout`): the checkout screen's
/// empty-cart arm → back to the store. No-DB shape: absent session (no
/// lines) + no resolved store → the 302 to the bare store home screen
/// (ticket myshop-ui 01: the "Continue shopping" / empty-cart default).
#[test]
fn the_checkout_empty_cart_arm_renders_back_to_the_store() {
    // No-DB arm (the ticket's no-DB pin): no session, no store.
    let out = spawn_cgi(Some("m=shop&c=checkout"), NO_DB_ENV);
    wire::assert_redirect(out, "?m=shop&c=home");
    // The no-DB `do_place` lands the same arm: the bag is keyed by the
    // resolved store's slug, so no store → no bag → the empty-cart 302
    // fires before the name/email validation (the validation failure's
    // no-DB shape is therefore the empty-cart shape, pinned here; the
    // validated arms are the live-census pins below).
    let out = spawn_cgi_post(
        "m=shop&c=checkout&a=do_place",
        "name=No%20Db&email=no@db.example",
        NO_DB_ENV,
    );
    wire::assert_redirect(out, "?m=shop&c=home");

    // Live arm (store-scoped back target): the census DB, a fresh
    // session with an empty bag.
    let (test_db, _db) = match census_db() {
        Some(c) => c,
        None => return,
    };
    let db_env = [("MYSHOP_DB_NAME", test_db.as_str())];
    let out = spawn_cgi(Some("m=shop&c=checkout&s=altura"), &db_env);
    wire::assert_redirect(out, "?m=shop&c=home&s=altura");
}

/// Ticket 11 spawn pin (spec §3.1 `c=checkout`): the form + the order
/// preview — the name/email form targeting `a=do_place` (the
/// `#checkout-region` htmx swap target, the ADR-0008 in-place re-render
/// on a validation failure), the lines at their current catalog prices,
/// the minor-unit total (2 × ฿150.00 + 1 × ฿174.00 = ฿474.00).
#[test]
fn the_checkout_page_pins_the_form_and_the_order_preview() {
    let (sessions, id, db_env) = seed_altura_cart("checkout_page");
    let cookie = format!("mshop={id}");
    let out = spawn_cgi(
        Some("m=shop&c=checkout&s=altura"),
        &[
            ("MYSHOP_DB_NAME", db_env.as_str()),
            ("MYSHOP_SESSIONS_DIR", sessions.as_str()),
            ("HTTP_COOKIE", &cookie),
        ],
    );
    let (_headers, body) = wire::split_out(out);
    assert!(
        body.contains(r#"<html lang="en" data-theme="altura">"#),
        "the resolved store's pinned theme: {body}"
    );
    // The ticket-10 `hx-post` twin's wire: the form `action` carries the
    // raw URL, the `hx-post` attribute value is HTML-escaped.
    let hx_post = "hx-post=\"?m=shop&amp;c=checkout&amp;a=do_place&amp;s=altura\"";
    assert!(
        body.contains(r#"id="checkout-region""#)
            && body.contains(r#"action="?m=shop&c=checkout&a=do_place&s=altura""#)
            && body.contains(hx_post)
            && body.contains("hx-target=\"#checkout-region\""),
        "the form card is the htmx swap target: {body}"
    );
    assert!(
        body.contains(r#"name="name""#) && body.contains(r#"name="email""#),
        "the customer capture fields: {body}"
    );
    assert!(
        body.contains("Table Lamp") && body.contains("Linen Throw Pillow"),
        "the preview's lines: {body}"
    );
    assert!(
        body.contains(r#"<span class="cart-total">฿474.00</span>"#),
        "the minor-unit total at the current catalog prices: {body}"
    );
}

/// Ticket 11 spawn pin (spec §3.1 `do_place` → spec §8 "checkout
/// place"): the classic form POST places the order in one transaction —
/// the rows land in all three tables with the correct amounts + spec
/// §9.12 statuses, the cart clears, and the response is the 302 to
/// `c=order&num=…` (the followed page renders in the order's store).
#[test]
fn do_place_places_the_order_wires_all_three_tables_and_clears_the_cart() {
    let (test_db, mut db) = match census_db() {
        Some(c) => c,
        None => return,
    };
    let db_env = test_db.as_str();
    let (sessions, id, _seed_db_env) = seed_altura_cart("do_place");
    let cookie = format!("mshop={id}");
    // The census read pre-state (the seeded orders; the placement
    // appends exactly one — the post-count is asserted below, keeping
    // the pin re-runnable on the working `test-myshop` schema).
    let pre_orders = db
        .single("select count(*) from orders")
        .unwrap()
        .and_then(|v| v.parse::<i64>().ok())
        .expect("the pre-state order count");
    assert!(pre_orders >= 5, "the census seeds its five orders");

    // The placement: the name/email in the POST body, the routing in
    // the query (Apache's classic form POST wire).
    let out = spawn_cgi_post(
        "m=shop&c=checkout&a=do_place&s=altura",
        "name=Test%20Shopper&email=tester%40example.com",
        &[
            ("MYSHOP_DB_NAME", db_env),
            ("MYSHOP_SESSIONS_DIR", sessions.as_str()),
            ("HTTP_COOKIE", &cookie),
        ],
    );
    let (headers, _body) = wire::split_out(out);
    assert!(headers.starts_with("Status: 302\r\n"), "headers: {headers}");
    let location = headers
        .lines()
        .find_map(|l| l.strip_prefix("Location: "))
        .expect("the 302 Location: {headers}");
    // The fresh order number's shape (research 01(b)): ST- + 12 hex.
    let number = location
        .strip_prefix("?m=shop&c=order&num=")
        .and_then(|rest| rest.strip_suffix("&s=altura"))
        .unwrap_or_else(|| panic!("the c=order&num location: {location}"));
    assert!(
        number.starts_with("ST-") && number.len() == 15,
        "the order-number shape: {number}"
    );
    assert!(
        number[3..]
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'A'..=b'F').contains(&b)),
        "the 12-char uppercase-hex tail: {number}"
    );
    // The session write-back rides the 302 (the cleared cart + the
    // guest-session id).
    assert!(
        headers.contains(&format!("Set-Cookie: {cookie}; Path=/; HttpOnly")),
        "the cleared-cart Set-Cookie: {headers}"
    );

    // `orders`: the fresh row — spec §9.12 statuses, the store currency,
    // the customer capture, the minor-unit amounts; the placement
    // appended exactly one order.
    let placed = Order::find_by_number(&mut db, number, &HashSet::new())
        .expect("the placed order reads back")
        .unwrap_or_else(|| panic!("the placed order row is missing"));
    let post_orders = db
        .single("select count(*) from orders")
        .unwrap()
        .and_then(|v| v.parse::<i64>().ok())
        .expect("the post-state order count");
    assert_eq!(
        post_orders,
        pre_orders + 1,
        "the placement appended exactly one order"
    );
    assert_eq!(placed.status, "pending");
    assert_eq!(placed.payment_status, "unpaid");
    assert_eq!(placed.delivery_status, "pending");
    assert_eq!(placed.currency, "THB", "the store's currency");
    assert_eq!(placed.customer_name, "Test Shopper");
    assert_eq!(placed.customer_email, "tester@example.com");
    assert_eq!(placed.subtotal_minor, 47_400, "2 × 15000 + 1 × 17400");
    assert_eq!(
        placed.total_minor, 47_400,
        "no shipping/tax: total = subtotal"
    );
    assert!(placed.id > 5, "the fresh auto-increment id");

    // `order_items`: the denormalized snapshot — the current-catalog
    // major→minor prices, the catalog `billing_type`, the line totals.
    let items = order_item_table()
        .find_by(
            &mut db,
            ORDER_ID,
            placed.id,
            None,
            Some("id"),
            &HashSet::new(),
        )
        .expect("the placed items read back");
    assert_eq!(
        items,
        vec![
            OrderItem {
                id: items[0].id,
                order_id: placed.id,
                product_id: 1,
                product_name: "Table Lamp".into(),
                billing_type: "one-time".into(),
                quantity: 2,
                unit_price_minor: 15_000,
                line_total_minor: 30_000,
                delivery_file_key: String::new(),
                created_at: items[0].created_at,
            },
            OrderItem {
                id: items[1].id,
                order_id: placed.id,
                product_id: 3,
                product_name: "Linen Throw Pillow".into(),
                billing_type: "one-time".into(),
                quantity: 1,
                unit_price_minor: 17_400,
                line_total_minor: 17_400,
                delivery_file_key: String::new(),
                created_at: items[1].created_at,
            },
        ],
        "the item snapshot rows"
    );

    // `checkout_sessions`: one row per order — the manual provider,
    // the census-shaped token hash (the order number's `sha256_hex`),
    // the source's one-hour expiry.
    let sessions_rows = db
        .named_query(
            &format!(
                "select * from checkout_sessions where order_id = {}",
                placed.id
            ),
            0,
        )
        .expect("the placed session reads back");
    assert_eq!(sessions_rows.len(), 1, "one checkout session per order");
    let row = &sessions_rows[0];
    assert_eq!(row.get_string("provider").unwrap(), "manual");
    assert_eq!(row.get_string("status").unwrap(), "created");
    assert_eq!(
        row.get_string("public_token_hash").unwrap(),
        sha256_hex(format!("myshop:token:{number}").as_bytes()),
        "the census-shaped token hash"
    );
    assert_eq!(row.get_int("order_id").unwrap(), placed.id);
    let created = row.get_datetime("created_at").expect("created_at");
    let expires = row.get_datetime("expires_at").expect("expires_at");
    assert_eq!(
        expires - created,
        chrono::Duration::hours(1),
        "the 1 h expiry"
    );

    // The cart cleared: the bag key stays, the value is `""`.
    let file = session_file(&sessions, &id);
    assert!(
        file.contains(r#""cart_altura":"""#),
        "the cleared cart bag value: {file}"
    );

    // The followed order page: the confirmation/lookup renders in the
    // order's own store (the altura theme), with the number, the
    // payment-pending banner, the customer capture, the itemized lines,
    // and the total. The `Location` value carries the CGI `?` prefix
    // that a real client drops before feeding the URL back as
    // `QUERY_STRING` — spawn it stripped.
    let location_query = location.strip_prefix('?').unwrap_or(location);
    let out = spawn_cgi(
        Some(location_query),
        &[
            ("MYSHOP_DB_NAME", db_env),
            ("MYSHOP_SESSIONS_DIR", sessions.as_str()),
            ("HTTP_COOKIE", &cookie),
        ],
    );
    let (_headers, body) = wire::split_out(out);
    assert!(
        body.contains(r#"<html lang="en" data-theme="altura">"#),
        "the order's store theme: {body}"
    );
    assert!(
        body.contains(&format!("<h1>Order {number}</h1>")),
        "the order number: {body}"
    );
    assert!(
        body.contains("Payment pending"),
        "the unpaid order's banner: {body}"
    );
    assert!(
        body.contains("Test Shopper") && body.contains("tester@example.com"),
        "the customer capture: {body}"
    );
    assert!(
        body.contains("Table Lamp") && body.contains("Linen Throw Pillow"),
        "the itemized lines: {body}"
    );
    assert!(
        body.contains(r#"<span class="cart-total">฿474.00</span>"#),
        "the order total: {body}"
    );

    // The ADR-0008 htmx arm of the success wire (the ticket-15 e2e
    // exposure): over the `HX-Request: true` marker the same placement
    // answers 200 + Set-Cookie + HX-Redirect on the empty body — htmx
    // navigates the whole page to the order location (a bare 302 over
    // the htmx wire would be followed and its full order document
    // swapped into `#checkout-region`, nesting a second document in
    // the page). The classic placement cleared the cart, so re-add one
    // line first:
    let out = spawn_cgi(
        Some("m=shop&c=cart&a=do_add&id=1&s=altura"),
        &[
            ("MYSHOP_DB_NAME", db_env),
            ("MYSHOP_SESSIONS_DIR", sessions.as_str()),
            ("HTTP_COOKIE", &cookie),
        ],
    );
    let (headers, _body) = wire::split_out(out);
    assert!(headers.starts_with("Status: 302\r\n"), "headers: {headers}");

    let out = spawn_cgi_post(
        "m=shop&c=checkout&a=do_place&s=altura",
        "name=Htmx+Shopper&email=htmx@example.com",
        &[
            ("MYSHOP_DB_NAME", db_env),
            ("MYSHOP_SESSIONS_DIR", sessions.as_str()),
            ("HTTP_COOKIE", &cookie),
            ("HTTP_HX_REQUEST", "true"),
        ],
    );
    let (headers, body) = wire::split_out(out);
    assert!(headers.starts_with("Status: 200\r\n"), "headers: {headers}");
    let hx = headers
        .lines()
        .find_map(|l| l.strip_prefix("HX-Redirect: "))
        .expect("the HX-Redirect navigation: {headers}");
    let number2 = hx
        .strip_prefix("?m=shop&c=order&num=")
        .and_then(|rest| rest.strip_suffix("&s=altura"))
        .unwrap_or_else(|| panic!("the c=order&num HX-Redirect target: {hx}"));
    assert!(
        number2.starts_with("ST-") && number2.len() == 15,
        "the second order number's shape: {number2}"
    );
    assert!(
        headers.contains(&format!("Set-Cookie: {cookie}; Path=/; HttpOnly")),
        "the cleared-cart Set-Cookie write-back: {headers}"
    );
    assert!(
        body_without_stats(&body).is_empty(),
        "the navigation is the empty body: {body}"
    );
    // The placement landed (the second order) + the cart cleared again:
    let post_orders2 = db
        .single("select count(*) from orders")
        .unwrap()
        .and_then(|v| v.parse::<i64>().ok())
        .expect("the post-state order count (htmx arm)");
    assert_eq!(post_orders2, pre_orders + 2, "the htmx arm placed an order");
    let file = session_file(&sessions, &id);
    assert!(
        file.contains(r#""cart_altura":"""#),
        "the htmx arm cleared the cart: {file}"
    );
}

/// Ticket 11 spawn pin (spec §3.1 "validation: non-empty, email shape;
/// errors via flash"): `do_place` with an empty name + a shape-failing
/// email flashes both errors, keeps the cart, creates no order — the
/// classic 302 back to `c=checkout` + the `Set-Cookie` (the followed
/// page shows the flash in the hook, the form pristine), and the htmx
/// arm answers the `#checkout-region` fragment alone (the error in the
/// region, the values re-prefilled).
#[test]
fn do_place_validation_failures_flash_and_keep_the_cart() {
    let (test_db, mut db) = match census_db() {
        Some(c) => c,
        None => return,
    };
    let db_env = test_db.as_str();
    let (sessions, id, _db_env2) = seed_altura_cart("do_place_validation");
    let cookie = format!("mshop={id}");
    let pre_orders = db
        .single("select count(*) from orders")
        .unwrap()
        .and_then(|v| v.parse::<i64>().ok())
        .expect("the pre-state order count");

    // The classic failure: empty name + a shape-failing email.
    let out = spawn_cgi_post(
        "m=shop&c=checkout&a=do_place&s=altura",
        "name=&email=not-an-email",
        &[
            ("MYSHOP_DB_NAME", db_env),
            ("MYSHOP_SESSIONS_DIR", sessions.as_str()),
            ("HTTP_COOKIE", &cookie),
        ],
    );
    let (headers, _body) = wire::split_out(out);
    assert!(headers.starts_with("Status: 302\r\n"), "headers: {headers}");
    assert!(
        headers
            .split("\r\n")
            .any(|l| l == "Location: ?m=shop&c=checkout&s=altura"),
        "the classic failure bounces back to the checkout: {headers}"
    );
    assert!(
        headers.contains(&format!("Set-Cookie: {cookie}; Path=/; HttpOnly")),
        "the flash write-back rides the Set-Cookie: {headers}"
    );
    assert_eq!(
        db.single("select count(*) from orders")
            .unwrap()
            .and_then(|v| v.parse::<i64>().ok()),
        Some(pre_orders),
        "the validation failure creates no order"
    );
    let file = session_file(&sessions, &id);
    assert!(
        file.contains(r#""cart_altura":"1:2,3:1""#),
        "the cart stands: {file}"
    );

    // The followed page: a fresh GET of the checkout — the flash in the
    // hook, the form pristine (the POSTed values are not carried over
    // the classic 302; the re-prefill is the htmx fragment's seam).
    let out = spawn_cgi(
        Some("m=shop&c=checkout&s=altura"),
        &[
            ("MYSHOP_DB_NAME", db_env),
            ("MYSHOP_SESSIONS_DIR", sessions.as_str()),
            ("HTTP_COOKIE", &cookie),
        ],
    );
    let (_headers, body) = wire::split_out(out);
    assert!(
        body.contains(
            r#"<div class="flash-message">Please enter your name. Please enter a valid email address.</div>"#
        ),
        "both errors flash in the hook: {body}"
    );
    assert!(
        body.contains(r#"name="email" type="email" value="""#),
        "the fresh page's form is pristine: {body}"
    );

    // The htmx arm: the fragment alone, the error in the region, the
    // POSTed email re-prefilled, no navigation header, the same
    // Set-Cookie write-back.
    let out = spawn_cgi_post(
        "m=shop&c=checkout&a=do_place&s=altura",
        "name=&email=not-an-email",
        &[
            ("MYSHOP_DB_NAME", db_env),
            ("MYSHOP_SESSIONS_DIR", sessions.as_str()),
            ("HTTP_COOKIE", &cookie),
            ("HTTP_HX_REQUEST", "true"),
        ],
    );
    let (headers, body) = wire::split_out(out);
    assert!(headers.starts_with("Status: 200\r\n"), "headers: {headers}");
    assert!(
        !headers.contains("HX-Redirect"),
        "the in-place swap carries no navigation: {headers}"
    );
    assert!(
        body.starts_with(r#"<div id="checkout-region">"#),
        "the fragment is the checkout region alone: {body}"
    );
    assert!(
        !body.contains("<!DOCTYPE") && !body.contains("site-header"),
        "no document chrome in the fragment: {body}"
    );
    assert!(
        body.contains(r#"class="flash-message error""#)
            && body.contains("Please enter your name.")
            && body.contains("Please enter a valid email address."),
        "the errors flash in the region: {body}"
    );
    assert!(
        body.contains(r#"name="email" type="email" value="not-an-email""#),
        "the email re-prefills in the swapped fragment: {body}"
    );
}

/// Ticket 11 spawn pin (spec §3.1 `c=order` + `num` → spec §8 "order"):
/// the lookup authenticates by the unguessable `ST-` number alone — the
/// seeded unpaid `altura` order renders on **any** store's storefront
/// (the `s=` param is inert), in the order's own store's theme, with
/// the banner + the customer + the lines + the total; the seeded paid
/// `hedgerow` order stands without the banner; an unknown `num` (and an
/// absent one) is the friendly 404.
#[test]
fn the_order_lookup_pins_the_st_key_alone_the_order_store_context_and_the_404() {
    let (test_db, _db) = match census_db() {
        Some(c) => c,
        None => return,
    };
    let db_env = [("MYSHOP_DB_NAME", test_db.as_str())];

    // The unpaid census order (altura: Nara S., 2 × ฿174.00 + 1 ×
    // ฿258.00 = ฿606.00) on the default storefront…
    let out = spawn_cgi(Some("m=shop&c=order&num=ST-9F3A7C21B4E8"), &db_env);
    let (_headers, body) = wire::split_out(out);
    assert!(
        body.contains(r#"<html lang="en" data-theme="altura">"#),
        "the order's own store theme (no s=): {body}"
    );
    assert!(
        body.contains("<h1>Order ST-9F3A7C21B4E8</h1>")
            && body.contains("Status")
            && body.contains("Payment pending"),
        "the number + the status row + the unpaid banner: {body}"
    );
    assert!(
        body.contains("Nara S.") && body.contains("nara@example.com"),
        "the customer capture: {body}"
    );
    assert!(
        body.contains("Linen Throw Pillow") && body.contains("Scented Candle"),
        "the itemized lines (the census order's catalog snapshots): {body}"
    );
    assert!(
        body.contains(r#"<span class="cart-total">฿606.00</span>"#),
        "the census order's total: {body}"
    );
    // The order's "Continue shopping" (ticket myshop-ui 01): the bare
    // home href on the order's own store.
    assert!(
        body.contains(r#"href="?m=shop&c=home&s=altura">Continue shopping"#),
        "the order continue-shopping targets the bare home: {body}"
    );
    // …and on another store's storefront (the `s=` param is inert — the
    // lookup is the ST- key alone).
    let out = spawn_cgi(
        Some("m=shop&c=order&num=ST-9F3A7C21B4E8&s=sundial"),
        &db_env,
    );
    let (_headers, body) = wire::split_out(out);
    assert!(
        body.contains(r#"data-theme="altura""#) && body.contains("Nara S."),
        "the s= param doesn't scope the lookup: {body}"
    );
    // The paid census order (hedgerow, USD: 2 × $59.54 + 1 × $22.47 =
    // $141.55) stands without the banner, in the hedgerow theme.
    let out = spawn_cgi(Some("m=shop&c=order&num=ST-8D2B5C60F417"), &db_env);
    let (_headers, body) = wire::split_out(out);
    assert!(
        body.contains(r#"data-theme="hedgerow""#)
            && body.contains("Status")
            && body.contains("Paid")
            && !body.contains("Payment pending"),
        "the paid order: the status row, no banner, the order's store: {body}"
    );
    assert!(
        body.contains("Tom B.") && body.contains(r#"<span class="cart-total">$141.55</span>"#),
        "the paid order's customer + total: {body}"
    );
    // The unknown / absent `num` arms: the friendly 404.
    for query in ["m=shop&c=order&num=ST-FFFFFFFFFFFF", "m=shop&c=order"] {
        let out = spawn_cgi(Some(query), &db_env);
        let (headers, body) = wire::split_out(out);
        assert!(headers.starts_with("Status: 404\r\n"), "headers: {headers}");
        assert!(
            body.contains("Order not found.")
                && body.contains(r#"href="?m=shop&c=home&s=altura""#),
            "the friendly 404 + the store-scoped continue-shopping link (the bare home, ticket myshop-ui 01): {body}"
        );
    }
}

/// Ticket 10 spawn pin (spec §3.1 "unknown product → flash, no line
/// created", classic wire): a `do_add` for an unseeded product id
/// answers the 302 + the session cookie; the session file's bag value
/// stays empty for the store, the flash lands in the framework `flash`
/// bag, and the redirected cart page shows the flash in the hook above
/// the empty region.
#[test]
fn do_add_unknown_product_flashes_and_creates_no_line() {
    let (test_db, _db) = match census_db() {
        Some(c) => c,
        None => return,
    };
    let sessions = cart_sessions_dir("unknown_flash");
    let db_env = test_db.as_str();

    let out = spawn_cgi(
        Some("m=shop&c=cart&a=do_add&id=9999&s=altura"),
        &[
            ("MYSHOP_DB_NAME", db_env),
            ("MYSHOP_SESSIONS_DIR", sessions.as_str()),
        ],
    );
    let (headers, _body) = wire::split_out(out);
    assert!(headers.starts_with("Status: 302\r\n"), "headers: {headers}");
    let id = mshop_session_id(&headers).expect("the session still establishes");
    // No line: the store's bag value is the empty string, and the flash
    // is in the bag.
    let file = session_file(&sessions, &id);
    assert!(
        file.contains(r#""cart_altura":"""#),
        "the unknown product creates no line: {file}"
    );
    assert!(
        file.contains("That product is no longer available."),
        "the flash rides the session bag: {file}"
    );

    // The redirected cart page: the flash in the framework hook, the
    // empty region.
    let out = spawn_cgi(
        Some("m=shop&c=cart&s=altura"),
        &[
            ("MYSHOP_DB_NAME", db_env),
            ("MYSHOP_SESSIONS_DIR", sessions.as_str()),
            ("HTTP_COOKIE", &format!("mshop={id}")),
        ],
    );
    let (_headers, body) = wire::split_out(out);
    assert!(
        body.contains(r#"<div class="flash-message">That product is no longer available.</div>"#),
        "the flash hook shows the message: {body}"
    );
    assert!(
        body.contains("Your cart is empty") && !body.contains("Table Lamp"),
        "the region stays empty: {body}"
    );
    // The empty-cart "Continue shopping" (ticket myshop-ui 01): the bare
    // home href, not the retired products screen.
    assert!(
        body.contains(r#"href="?m=shop&c=home&s=altura">Continue shopping"#),
        "the empty-cart continue-shopping targets the bare home: {body}"
    );
}

// ---------------------------------------------------------------------------
// Ticket 12 spawn pins (spec §8 "office settings save, theme pick") — the
// back office against the seeded `test-myshop` census (the five published
// stores, each with its pinned `theme_settings` row). The write tests use a
// throwaway published store (slug `port12tmp` — the census rows stay
// untouched; the row + its `theme_settings` are deleted afterwards, and any
// stray rows from an earlier interrupted run are cleared first, keeping the
// pin re-runnable). Graceful skip when the socket is down.
// ---------------------------------------------------------------------------

/// Clear any stray `port12tmp` rows (a previously interrupted run), and
/// create + return the throwaway published store the office write pins
/// use (ticket 12's theme pick: its `theme_settings` row is created by
/// the first `do_select` — the upsert's create arm; ticket 13's product
/// CRUD: its `store_products` / `products` / `storefront_media` rows are
/// the pins' deltas, cleared by the pin's cleanup). The census rows stay
/// untouched; the slug is the ticket-12 byte pin (`port12tmp`).
fn office_throwaway_store(db: &mut Database) -> Store {
    // An earlier interrupted run's stray rows are cleared first (the pin
    // stays re-runnable on the working `test-myshop` schema).
    let pre = db
        .single("select id from stores where store_slug = 'port12tmp'")
        .unwrap()
        .and_then(|v| v.parse::<i32>().ok());
    if let Some(old_id) = pre {
        // The ticket-13 delta rows first (the listings' products +
        // media outlive the store row).
        delete_office_products(db, old_id);
        if let Some(ts_id) = db
            .single(&format!(
                "select id from theme_settings where store_id = {old_id}"
            ))
            .unwrap()
            .and_then(|v| v.parse::<i32>().ok())
        {
            theme_settings_table().delete_record(db, ts_id).ok();
        }
        store_table().delete_record(db, old_id).ok();
    }
    let mut tmp = Store {
        store_name: "Port 12 Theme Lab".into(),
        store_slug: "port12tmp".into(),
        status: "published".into(),
        ..Store::default()
    };
    store_table()
        .create(db, &mut tmp)
        .expect("the throwaway store inserts");
    tmp
}

/// Delete the throwaway store's `theme_settings` row (when present) + the
/// store itself.
fn delete_throwaway_store(db: &mut Database, store_id: i32) {
    delete_office_products(db, store_id);
    if let Some(ts) =
        ThemeSettings::find_by_store(db, store_id, &HashSet::new()).expect("the theme row read")
    {
        theme_settings_table()
            .delete_record(db, ts.id)
            .expect("the theme row deletes");
    }
    store_table()
        .delete_record(db, store_id)
        .expect("the throwaway store deletes");
}

/// Delete the office product pins' delta rows on the throwaway store
/// (the ticket-13 created products + their placeholder media + their
/// listings — hard deletes: the pins' write stays out of the census
/// schema, the way the ticket-12 pins restore their store row).
fn delete_office_products(db: &mut Database, store_id: i32) {
    let sps = db
        .named_query(
            &format!("select id, product_id from store_products where store_id = {store_id}"),
            0,
        )
        .expect("the listings read");
    for sp in &sps {
        let sp_id = sp.get_int("id").expect("the listing id");
        let pid = sp.get_int("product_id").expect("the product id");
        if let Ok(Some(image)) = db.single(&format!("select image from products where id = {pid}"))
        {
            if let Some(mid) = image_reference_id(&image) {
                db.execute(&format!("delete from storefront_media where id = {mid}"))
                    .ok();
            }
        }
        db.execute(&format!("delete from products where id = {pid}"))
            .ok();
        db.execute(&format!("delete from store_products where id = {sp_id}"))
            .ok();
    }
}

/// Ticket 12 spawn pin (spec §8 "office shell + store switcher", live
/// census): the office shell renders the light theme server-side + the
/// light/dark select + the office IIFE, the **store switcher carries the
/// five published census stores** with the resolved store's option
/// `selected` (absent `s=` → the default `altura`; `s=sundial` re-scopes),
/// and the `c=home` landing names the current store + offers the settings
/// / themes / products launcher cards (the products href is ticket 13's
/// target — ready, unimplemented).
#[test]
fn the_office_live_shell_pins_the_store_switcher_and_the_home_launcher() {
    let (test_db, _db) = match census_db() {
        Some(c) => c,
        None => return,
    };
    let db_env = [("MYSHOP_DB_NAME", test_db.as_str())];

    let out = spawn_cgi(Some("m=office&c=home"), &db_env);
    let (_headers, body) = wire::split_out(out);
    assert!(
        body.contains(r#"<html lang="en" data-theme="default">"#),
        "the office ships the light theme: {body}"
    );
    assert!(
        body.contains(r#"class="theme-select""#)
            && body.contains(r##"<option value="dark">Dark</option>"##)
            && body.contains("var KEY = \"theme\";"),
        "the light/dark select + the head IIFE: {body}"
    );
    // The store switcher: the five published census stores.
    for slug in ["altura", "sundial", "pepita", "hedgerow", "kinema"] {
        assert!(
            body.contains(&format!(r#"<option value="{slug}""#)),
            "the switcher carries {slug}: {body}"
        );
    }
    assert!(
        body.contains(r#"<option value="altura" selected="selected">"#),
        "absent s= resolves the default store, marked: {body}"
    );
    // The landing: the current store card + the three launcher cards
    // (store-scoped — the products card's target is ticket 13's screen).
    assert!(
        body.contains("<h1>Altura Home Goods</h1>") && body.contains("altura/THB"),
        "the current-store card: {body}"
    );
    // The launcher cards target the resolved store (the default `altura`
    // here) — the products card's target is ticket 13's screen, ready and
    // unimplemented.
    for c in ["settings", "themes", "products"] {
        assert!(
            body.contains(&format!(r#"href="?m=office&c={c}&s=altura""#)),
            "the altura {c} launcher: {body}"
        );
    }

    // s=sundial re-scopes the office: the switcher's selected option moves,
    // the landing names the other store, the launcher cards follow the `s=`.
    let out = spawn_cgi(Some("m=office&c=home&s=sundial"), &db_env);
    let (_headers, body) = wire::split_out(out);
    assert!(
        body.contains(r#"<option value="sundial" selected="selected">"#)
            && !body.contains(r#"<option value="altura" selected="selected">"#),
        "the switcher marks sundial: {body}"
    );
    assert!(
        body.contains("<h1>Sundial Coffee Roasters</h1>") && body.contains("sundial/THB"),
        "the landing names the re-scoped store: {body}"
    );
    assert!(
        body.contains(r#"href="?m=office&c=products&s=sundial""#),
        "the launcher cards carry the re-scoped s=: {body}"
    );
}

/// Ticket 12 spawn pin (spec §8 "office settings save"): the settings
/// form prefills from the store's `stores` row; `do_save`'s validation
/// failures flash the joined field errors (classic: the 302 + the follow
/// page's hook flash; htmx: the `#settings-region` fragment with the
/// in-region error box + the POSTed values re-prefilled), and write no
/// row; a valid save writes all five fields — the tagline (ticket 17)
/// cross-surface, visible on the landing directory's next render.
#[test]
fn the_office_settings_do_save_validates_writes_and_flashes_both_wires() {
    let (test_db, mut db) = match census_db() {
        Some(c) => c,
        None => return,
    };
    let db_env = test_db.as_str();
    let sessions = cart_sessions_dir("office_settings_save");

    // The prefill: pepita's row renders into the four inputs
    // (`&` → `&amp;` — the form values are maud-escaped).
    let out = spawn_cgi(
        Some("m=office&c=settings&s=pepita"),
        &[("MYSHOP_DB_NAME", db_env)],
    );
    let (_headers, body) = wire::split_out(out);
    assert!(
        body.contains(r#"id="settings-region""#)
            && body.contains(r#"action="?m=office&c=settings&a=do_save&s=pepita""#)
            && body.contains("hx-target=\"#settings-region\""),
        "the form card is the htmx swap target: {body}"
    );
    assert!(
        body.contains(r#"name="store_name" type="text" value="Pepita Paper &amp; Print""#)
            && body.contains(
                r#"name="tagline" type="text" value="Stationery, paper, and print for the curious." maxlength="160""#
            )
            && body.contains(r#"name="business_name" type="text" value="Pepita Print Co.""#)
            && body.contains(
                r#"name="currency" type="text" value="USD" placeholder="THB" maxlength="3""#
            )
            && body
                .contains(r#"name="support_email" type="email" value="hello@pepita.example.com""#),
        "the five inputs prefill from the stores row (the tagline field
         sits right below the store name): {body}"
    );
    // The tagline field's position: directly after the store-name field.
    let name_at = body
        .find(r#"name="store_name""#)
        .expect("the store-name input");
    let tagline_at = body.find(r#"name="tagline""#).expect("the tagline input");
    let business_at = body
        .find(r#"name="business_name""#)
        .expect("the business-name input");
    assert!(
        name_at < tagline_at && tagline_at < business_at,
        "the tagline field follows the store-name field"
    );

    // The classic validation failure: empty store_name + lowercase currency
    // + a shape-failing email → the 302 back to the store-scoped settings;
    // the follow page flashes the joined errors in the hook, the row stands.
    let pepita_id: i32 = db
        .single("select id from stores where store_slug = 'pepita'")
        .unwrap()
        .and_then(|v| v.parse::<i32>().ok())
        .expect("the pepita store id");
    let pre_row = db
        .named_query(&format!("select * from stores where id = {pepita_id}"), 0)
        .expect("the pre-state row");
    let out = spawn_cgi_post(
        "m=office&c=settings&a=do_save&s=pepita",
        "store_name=&business_name=X&currency=thb&support_email=not-an-email&tagline=",
        &[
            ("MYSHOP_DB_NAME", db_env),
            ("MYSHOP_SESSIONS_DIR", sessions.as_str()),
        ],
    );
    let (headers, _body) = wire::split_out(out);
    assert!(headers.starts_with("Status: 302\r\n"), "headers: {headers}");
    assert!(
        headers
            .split("\r\n")
            .any(|l| l == "Location: ?m=office&c=settings&s=pepita"),
        "the classic failure bounces back to the settings: {headers}"
    );
    let id = mshop_session_id(&headers).expect("the guest-session cookie");
    let file = session_file(&sessions, &id);
    assert!(
        file.contains("Store name is required.")
            && file.contains("Currency must be a three-letter uppercase code (e.g. THB).")
            && file.contains("Support email must be a valid email address."),
        "the joined field errors ride the flash bag: {file}"
    );
    let out = spawn_cgi(
        Some("m=office&c=settings&s=pepita"),
        &[
            ("MYSHOP_DB_NAME", db_env),
            ("MYSHOP_SESSIONS_DIR", sessions.as_str()),
            ("HTTP_COOKIE", &format!("mshop={id}")),
        ],
    );
    let (_headers, body) = wire::split_out(out);
    assert!(
        body.contains(r#"<div class="flash-message">Store name is required. Currency must be a three-letter uppercase code (e.g. THB). Support email must be a valid email address.</div>"#),
        "the joined errors flash in the hook: {body}"
    );
    let post_row = db
        .named_query(&format!("select * from stores where id = {pepita_id}"), 0)
        .expect("the post-state row");
    assert_eq!(pre_row, post_row, "the validation failure writes no row");

    // The htmx validation failure: the `#settings-region` fragment alone —
    // the in-region error box, the POSTed values re-prefilled, no
    // navigation header, the session write-back.
    let out = spawn_cgi_post(
        "m=office&c=settings&a=do_save&s=pepita",
        "store_name=&business_name=X&currency=thb&support_email=not-an-email&tagline=",
        &[
            ("MYSHOP_DB_NAME", db_env),
            ("MYSHOP_SESSIONS_DIR", sessions.as_str()),
            ("HTTP_COOKIE", &format!("mshop={id}")),
            ("HTTP_HX_REQUEST", "true"),
        ],
    );
    let (headers, body) = wire::split_out(out);
    assert!(headers.starts_with("Status: 200\r\n"), "headers: {headers}");
    assert!(
        !headers.contains("HX-Redirect"),
        "the in-place swap carries no navigation: {headers}"
    );
    assert!(
        body.starts_with(r#"<div id="settings-region">"#),
        "the fragment is the settings region alone: {body}"
    );
    assert!(
        !body.contains("<!DOCTYPE") && !body.contains("site-header"),
        "no document chrome in the fragment: {body}"
    );
    assert!(
        body.contains(r#"class="flash-message error""#) && body.contains("Store name is required."),
        "the errors flash in the region: {body}"
    );
    assert!(
        body.contains(r#"name="currency" type="text" value="thb" placeholder="THB" maxlength="3""#)
            && body.contains(r#"name="support_email" type="email" value="not-an-email""#)
            && body.contains(r#"name="tagline" type="text" value="" maxlength="160""#),
        "the POSTed values re-prefill in the swapped fragment: {body}"
    );

    // The valid save: all five fields write to the row; the classic wire
    // is the 302 + the "Settings saved." flash, the htmx wire is the
    // empty-body HX-Redirect navigation (ADR-0008). The store's values are
    // restored afterwards (the census stays the read pre-state).
    let out = spawn_cgi_post(
        "m=office&c=settings&a=do_save&s=pepita",
        "store_name=Pepita%20Renamed&business_name=Pepita%20Co&currency=EUR&support_email=hello%40pepita.example&tagline=Fresh%20papercraft%20and%20print",
        &[
            ("MYSHOP_DB_NAME", db_env),
            ("MYSHOP_SESSIONS_DIR", sessions.as_str()),
            ("HTTP_COOKIE", &format!("mshop={id}")),
        ],
    );
    let (headers, _body) = wire::split_out(out);
    assert!(headers.starts_with("Status: 302\r\n"), "headers: {headers}");
    let saved_name = db
        .single(&format!(
            "select store_name from stores where id = {pepita_id}"
        ))
        .unwrap()
        .expect("the saved name reads back");
    assert_eq!(saved_name, "Pepita Renamed", "do_save wrote the row");
    let saved_tagline = db
        .single(&format!(
            "select tagline from stores where id = {pepita_id}"
        ))
        .unwrap()
        .expect("the saved tagline reads back");
    assert_eq!(
        saved_tagline, "Fresh papercraft and print",
        "do_save wrote the tagline"
    );
    let file = session_file(&sessions, &id);
    assert!(
        file.contains("Settings saved."),
        "the success flash rides the bag: {file}"
    );

    let out = spawn_cgi_post(
        "m=office&c=settings&a=do_save&s=pepita",
        "store_name=Pepita%20Renamed&business_name=Pepita%20Co&currency=EUR&support_email=hello%40pepita.example&tagline=Fresh%20papercraft%20and%20print",
        &[
            ("MYSHOP_DB_NAME", db_env),
            ("MYSHOP_SESSIONS_DIR", sessions.as_str()),
            ("HTTP_COOKIE", &format!("mshop={id}")),
            ("HTTP_HX_REQUEST", "true"),
        ],
    );
    let (headers, body) = wire::split_out(out);
    assert!(headers.starts_with("Status: 200\r\n"), "headers: {headers}");
    assert!(
        headers
            .lines()
            .any(|l| l.trim() == "HX-Redirect: ?m=office&c=settings&s=pepita"),
        "the htmx success is the HX-Redirect navigation: {headers}"
    );
    assert!(
        body_without_stats(&body).trim().is_empty(),
        "the navigation's empty body: {body}"
    );

    // Cross-surface visibility: the storefront's next render for pepita
    // carries the saved banner copy + tagline (office writes show on the
    // storefront with its next page load; the banner now shows the
    // tagline, not the currency — myshop-ui 03).
    let out = spawn_cgi(
        Some("m=shop&c=home&s=pepita"),
        &[("MYSHOP_DB_NAME", db_env)],
    );
    let (_headers, body) = wire::split_out(out);
    assert!(
        body.contains("<h1>Pepita Renamed</h1>")
            && body.contains(r#"class="shop-tagline">Fresh papercraft and print"#),
        "the storefront banner follows the do_save: {body}"
    );

    // Cross-surface visibility (ticket 17): the landing directory's next
    // render for pepita carries the saved tagline (office writes show on
    // the landing with its next page load).
    let out = spawn_cgi(Some("m=home&c=home&a=home"), &[("MYSHOP_DB_NAME", db_env)]);
    let (_headers, body) = wire::split_out(out);
    assert!(
        body.contains("<div class=\"home-directory-tagline\">Fresh papercraft and print</div>"),
        "the landing directory follows the do_save: {body}"
    );

    // Restore the five settings fields to the census values through the
    // ORM (the pin's write stays out of the read pre-state; the restore
    // refreshes `updated_at`, which no wire pin reads).
    let mut restored = Store::find_by_slug(&mut db, "pepita", &HashSet::new())
        .expect("the pepita row reads back")
        .expect("pepita stands");
    restored.store_name = "Pepita Paper & Print".into();
    restored.tagline = "Stationery, paper, and print for the curious.".into();
    restored.business_name = "Pepita Print Co.".into();
    restored.currency = "USD".into();
    restored.support_email = "hello@pepita.example.com".into();
    restored.updated_at = chrono::Utc::now().naive_local();
    store_table()
        .update(&mut db, &mut restored)
        .expect("the census row restores");
}

/// Ticket 12 spawn pin (spec §8 "theme pick", cross-surface visibility):
/// the theme picker on the live census — a store without a
/// `theme_settings` row marks `default` current (the house fallback), a
/// valid `do_select` upserts the store's single row (the create arm, then
/// the update arm — the `UNIQUE(store_id)` invariant: exactly one row
/// through the whole test), and the pick is visible to the storefront on
/// its next render (the `data-theme` follows the new key; the settings
/// banner copy follows a `do_save`). The classic wire is the 302 + the
/// flash; the htmx wire is the empty-body `HX-Redirect` navigation on a
/// success, the `#themes-region` fragment on a failure (an unknown key).
#[test]
fn the_office_theme_do_select_upserts_theme_settings_and_flashes() {
    let (test_db, mut db) = match census_db() {
        Some(c) => c,
        None => return,
    };
    let db_env = test_db.as_str();
    let sessions = cart_sessions_dir("office_theme_select");

    // The throwaway store (the create arm starts from no settings row).
    let tmp = office_throwaway_store(&mut db);
    let tmp_id = tmp.id;

    // The live picker: `default` current (the house fallback — the
    // store has no `theme_settings` row yet), the six swatches, the
    // form's htmx wire.
    let out = spawn_cgi(
        Some("m=office&c=themes&s=port12tmp"),
        &[("MYSHOP_DB_NAME", db_env)],
    );
    let (_headers, body) = wire::split_out(out);
    assert!(
        body.contains(r#"<html lang="en" data-theme="default">"#),
        "the office ships the light theme: {body}"
    );
    assert!(
        body.contains(r#"id="themes-region""#)
            && body.contains(r#"action="?m=office&c=themes&a=do_select&s=port12tmp""#)
            && body.contains("hx-target=\"#themes-region\""),
        "the picker card is the htmx swap target: {body}"
    );
    for key in [
        "default", "altura", "sundial", "pepita", "hedgerow", "kinema",
    ] {
        assert!(
            body.contains(&format!(
                r#"<label class="{}" data-theme="{key}">"#,
                if key == "default" {
                    "theme-swatch is-active"
                } else {
                    "theme-swatch"
                }
            )),
            "the swatch tile {key} (default marked current): {body}"
        );
        assert!(
            body.contains(&format!(r#"name="theme" value="{key}""#)),
            "the radio {key}: {body}"
        );
    }
    assert!(
        body.contains(r#"class="swatch-card""#)
            && body.contains(r#"class="swatch-line""#)
            && body.contains(r#"class="swatch-accent""#),
        "the CSS-variable palette previews: {body}"
    );

    // The classic valid pick: `kinema` → the 302 back to the store-scoped
    // themes + the guest session's `Set-Cookie`; the `theme_settings`
    // row is created (the upsert's create arm).
    let out = spawn_cgi_post(
        "m=office&c=themes&a=do_select&s=port12tmp",
        "theme=kinema",
        &[
            ("MYSHOP_DB_NAME", db_env),
            ("MYSHOP_SESSIONS_DIR", sessions.as_str()),
        ],
    );
    let (headers, _body) = wire::split_out(out);
    assert!(headers.starts_with("Status: 302\r\n"), "headers: {headers}");
    assert!(
        headers
            .split("\r\n")
            .any(|l| l == "Location: ?m=office&c=themes&s=port12tmp"),
        "the classic pick bounces back to the themes: {headers}"
    );
    let id = mshop_session_id(&headers).expect("the guest-session cookie");
    let file = session_file(&sessions, &id);
    assert!(
        file.contains("Theme set to Kinema"),
        "the success flash rides the bag: {file}"
    );
    let ts = ThemeSettings::find_by_store(&mut db, tmp_id, &HashSet::new())
        .expect("the theme row read")
        .expect("the upsert created the row");
    assert_eq!(ts.theme_key, "kinema", "the create arm wrote the pick");

    // The followed picker now marks `kinema` current.
    let out = spawn_cgi(
        Some("m=office&c=themes&s=port12tmp"),
        &[
            ("MYSHOP_DB_NAME", db_env),
            ("MYSHOP_SESSIONS_DIR", sessions.as_str()),
            ("HTTP_COOKIE", &format!("mshop={id}")),
        ],
    );
    let (_headers, body) = wire::split_out(out);
    assert!(
        body.contains(r#"<label class="theme-swatch is-active" data-theme="kinema">"#),
        "kinema is marked current after the pick: {body}"
    );
    assert!(
        !body.contains(r#"class="theme-swatch is-active" data-theme="default""#),
        "default is no longer marked: {body}"
    );

    // The htmx success: `pepita` → 200 + the empty body + the
    // `HX-Redirect` navigation (ADR-0008); the row updates (the update
    // arm) — still exactly one row.
    let out = spawn_cgi_post(
        "m=office&c=themes&a=do_select&s=port12tmp",
        "theme=pepita",
        &[
            ("MYSHOP_DB_NAME", db_env),
            ("MYSHOP_SESSIONS_DIR", sessions.as_str()),
            ("HTTP_COOKIE", &format!("mshop={id}")),
            ("HTTP_HX_REQUEST", "true"),
        ],
    );
    let (headers, body) = wire::split_out(out);
    assert!(headers.starts_with("Status: 200\r\n"), "headers: {headers}");
    assert!(
        headers
            .lines()
            .any(|l| l.trim() == "HX-Redirect: ?m=office&c=themes&s=port12tmp"),
        "the htmx success is the HX-Redirect navigation: {headers}"
    );
    assert!(
        body_without_stats(&body).trim().is_empty(),
        "the navigation's empty body: {body}"
    );
    let ts = ThemeSettings::find_by_store(&mut db, tmp_id, &HashSet::new())
        .expect("the theme row read")
        .expect("the row stands");
    assert_eq!(ts.theme_key, "pepita", "the update arm wrote the pick");
    let row_count = db
        .single(&format!(
            "select count(*) from theme_settings where store_id = {tmp_id}"
        ))
        .unwrap()
        .and_then(|v| v.parse::<i64>().ok())
        .expect("the row count");
    assert_eq!(row_count, 1, "the UNIQUE(store_id) invariant: one row");

    // The htmx failure: an unknown key → the `#themes-region` fragment
    // alone, the in-region error box, no navigation; the row stands.
    let out = spawn_cgi_post(
        "m=office&c=themes&a=do_select&s=port12tmp",
        "theme=nosuch",
        &[
            ("MYSHOP_DB_NAME", db_env),
            ("MYSHOP_SESSIONS_DIR", sessions.as_str()),
            ("HTTP_COOKIE", &format!("mshop={id}")),
            ("HTTP_HX_REQUEST", "true"),
        ],
    );
    let (headers, body) = wire::split_out(out);
    assert!(headers.starts_with("Status: 200\r\n"), "headers: {headers}");
    assert!(
        !headers.contains("HX-Redirect"),
        "the failure wire carries no navigation: {headers}"
    );
    assert!(
        body.starts_with(r#"<div id="themes-region">"#),
        "the fragment is the themes region alone: {body}"
    );
    assert!(
        !body.contains("<!DOCTYPE") && !body.contains("site-header"),
        "no document chrome in the fragment: {body}"
    );
    assert!(
        body.contains(r#"class="flash-message error""#) && body.contains("Unknown theme."),
        "the error flashes in the region: {body}"
    );
    assert!(
        body.contains(r#"<label class="theme-swatch is-active" data-theme="pepita">"#),
        "the row stands — pepita still current: {body}"
    );

    // Cross-surface visibility: the storefront's next render for the
    // store picks up the pick (the `data-theme` follows the new key) +
    // the banner copy (the store name from the `stores` row).
    let out = spawn_cgi(
        Some("m=shop&c=home&s=port12tmp"),
        &[("MYSHOP_DB_NAME", db_env)],
    );
    let (_headers, body) = wire::split_out(out);
    assert!(
        body.contains(r#"<html lang="en" data-theme="pepita">"#),
        "the storefront renders the picked theme: {body}"
    );
    assert!(
        body.contains("<h1>Port 12 Theme Lab</h1>"),
        "the storefront banner carries the store name: {body}"
    );

    // The throwaway store (its `theme_settings` row too) goes away.
    delete_throwaway_store(&mut db, tmp_id);
}

/// The ticket-13 write pins' shared delta: the classic create of the
/// throwaway store's demo product, through the office `do_save` —
/// returning the fresh `products` / `store_products` /
/// `storefront_media` ids + the guest session id (each test cleans up
/// via [`delete_throwaway_store`]).
fn office_create_demo_product(
    db: &mut Database,
    db_env: &str,
    sessions: &str,
) -> (i32, i32, i32, String) {
    let out = spawn_cgi_post(
        "m=office&c=products&a=do_save&s=port12tmp",
        "name=Demo%20Mug&description=A%20demo%20mug&price=99.50&is_visible=1&sort_order=7",
        &[
            ("MYSHOP_DB_NAME", db_env),
            ("MYSHOP_SESSIONS_DIR", sessions),
        ],
    );
    let (headers, _body) = wire::split_out(out);
    assert!(
        headers.starts_with("Status: 302\r\n"),
        "the classic create redirects: {headers}"
    );
    assert!(
        headers
            .split("\r\n")
            .any(|l| l == "Location: ?m=office&c=products&s=port12tmp"),
        "the create bounces back to the store-scoped list: {headers}"
    );
    let cookie = mshop_session_id(&headers).expect("the guest session cookie");
    let pid = db
        .single("select id from products where name = 'Demo Mug'")
        .unwrap()
        .and_then(|v| v.parse::<i32>().ok())
        .expect("the created product row");
    let sp_id = db
        .single(&format!(
            "select id from store_products where product_id = {pid}"
        ))
        .unwrap()
        .and_then(|v| v.parse::<i32>().ok())
        .expect("the created listing row");
    let mid = image_reference_id(
        &db.single(&format!("select image from products where id = {pid}"))
            .unwrap()
            .expect("the product's media reference"),
    )
    .expect("the reference ids the media row");
    (pid, sp_id, mid, cookie)
}

// The office product CRUD pins (ticket 13). The reads ride the census
// (the `altura` store's 24 listings); the writes ride the throwaway
// store, cleaned up via [`delete_throwaway_store`].
//
// Cross-surface: the office writes must show on the storefront's next
// render.

#[test]
fn the_office_products_list_pins_the_dynamic_table_first_page() {
    let (test_db, _db) = match census_db() {
        Some(c) => c,
        None => return,
    };
    let db_env = test_db.as_str();

    let out = spawn_cgi(
        Some("m=office&c=products&s=altura"),
        &[("MYSHOP_DB_NAME", db_env)],
    );
    let (headers, body) = wire::split_out(out);
    assert!(headers.starts_with("Status: 200\r\n"), "headers: {headers}");
    assert!(
        body.contains(r#"<html lang="en" data-theme="default">"#),
        "the office ships the light theme: {body}"
    );

    // The ADR-0010 first page: the container + the bare (collapsed)
    // selector form + the scroll region + the sticky header + the
    // rows + the end marker (the 24-row census set is under the 50
    // chunk size) + the sticky footer.
    assert!(
        body.contains(r##"<div id="product-list" class="myshop-table">"##)
            && body.contains(
                r##"<form id="product-list-selector" class="myshop-selector" method="get" action="myshop.cgi" hx-get="?m=office&c=products&s=altura" hx-target="#product-list"></form>"##
            )
            && body.contains(r#"<div class="myshop-table-scroll">"#),
        "the container + the bare selector form + the scroll region: {body}"
    );
    assert!(
        body.contains(
            r#"<thead class="myshop-table-head"><tr><th>Product</th><th class="num">Price</th><th>Visible</th><th class="num">Sort</th><th>Actions</th></tr></thead>"#
        ),
        "the header row: {body}"
    );
    assert_eq!(
        body.matches(r#"class="myshop-row""#).count(),
        24,
        "the census store's 24 listings render in the one request: {body}"
    );
    assert!(
        body.contains(
            r#"<tr id="myshop-table-sentinel" class="myshop-sentinel myshop-sentinel-end"><td colspan="5"></td></tr>"#
        )
            && !body.contains("&offset="),
        "the short first page carries the end marker, no continuing sentinel: {body}"
    );
    assert!(
        body.contains(
            r#"</tbody><tfoot><tr class="myshop-table-foot"><td colspan="5"><a class="btn-primary myshop-add-btn" href="?m=office&c=products&a=do_new&s=altura">Add product</a></td></tr></tfoot>"#
        ),
        "the sticky footer's add link: {body}"
    );

    // The first row (listing 1 -> the census product 1 "Table Lamp",
    // THB 150.00, media 1): the storefront media thumbnail, the
    // price, the visibility, the sort order, the edit link + the
    // htmx delete form.
    assert!(
        body.contains(
            r#"<img class="office-product-thumb" src="?m=shop&c=media&id=1" width="48" height="36" alt="Table Lamp""#
        )
            && body.contains(
                r#"<td class="num"><span class="num">฿150.00</span></td><td>Visible</td><td class="num">0</td>"#
            ),
        "the census row-1 cells: {body}"
    );
    assert!(
        body.contains(
            r#"<a class="office-edit-link" href="?m=office&c=products&a=do_new&id=1&s=altura">Edit</a>"#
        )
            && body.contains(
                r##"<form method="post" action="?m=office&c=products&a=do_delete&id=1&s=altura" hx-post="?m=office&amp;c=products&amp;a=do_delete&amp;id=1&amp;s=altura" hx-target="#product-list" hx-swap="outerHTML">"##
            )
            && body.contains(r#"<button type="submit" class="btn-ghost office-delete-btn">Delete</button>"#),
        "the row's edit link + delete form: {body}"
    );
}

#[test]
fn the_office_products_list_shell_and_chunk_arms_follow_the_adr_0010_contract() {
    let (test_db, _db) = match census_db() {
        Some(c) => c,
        None => return,
    };
    let db_env = test_db.as_str();

    // The shell arm (the selector form's htmx answer — no offset):
    // the container's inner content, the offset-0 sentinel, zero rows.
    let out = spawn_cgi(
        Some("m=office&c=products&s=altura"),
        &[("MYSHOP_DB_NAME", db_env), ("HTTP_HX_REQUEST", "true")],
    );
    let (headers, body) = wire::split_out(out);
    assert!(headers.starts_with("Status: 200\r\n"), "headers: {headers}");
    assert!(
        body.starts_with(
            r##"<form id="product-list-selector" class="myshop-selector" method="get" action="myshop.cgi" hx-get="?m=office&c=products&s=altura" hx-target="#product-list"></form>"##
        )
            && body.contains(
                r##"<tr id="myshop-table-sentinel" class="myshop-sentinel" hx-get="?m=office&c=products&s=altura&offset=0" hx-trigger="intersect" hx-target="#myshop-table-sentinel" hx-swap="outerHTML"><td colspan="5">…</td></tr>"##
            )
            && body.matches(r#"class="myshop-row""#).count() == 0,
        "the shell: the selector + the offset-0 sentinel, no rows: {body}"
    );

    // The chunk-0 arm (the htmx request with the offset): the full
    // row set + the end marker.
    let out = spawn_cgi(
        Some("m=office&c=products&s=altura&offset=0"),
        &[("MYSHOP_DB_NAME", db_env), ("HTTP_HX_REQUEST", "true")],
    );
    let (_headers, body) = wire::split_out(out);
    assert_eq!(
        body.matches(r#"class="myshop-row""#).count(),
        24,
        "the chunk-0 rows: {body}"
    );
    assert!(
        body.contains(
            r#"<tr id="myshop-table-sentinel" class="myshop-sentinel myshop-sentinel-end"><td colspan="5"></td></tr>"#
        )
            && !body.contains("&offset="),
        "the short chunk ends with the end marker: {body}"
    );

    // The past-end arm: the end marker alone.
    let out = spawn_cgi(
        Some("m=office&c=products&s=altura&offset=50"),
        &[("MYSHOP_DB_NAME", db_env), ("HTTP_HX_REQUEST", "true")],
    );
    let (_headers, body) = wire::split_out(out);
    assert_eq!(
        body_without_stats(&body),
        r#"<tr id="myshop-table-sentinel" class="myshop-sentinel myshop-sentinel-end"><td colspan="5"></td></tr>"#,
        "the past-end chunk is the end marker: {body}"
    );
}

#[test]
fn the_office_product_form_pins_the_create_and_the_edit_prefill() {
    let (test_db, _db) = match census_db() {
        Some(c) => c,
        None => return,
    };
    let db_env = test_db.as_str();

    // The create arm: the blank prefill.
    let out = spawn_cgi(
        Some("m=office&c=products&a=do_new&s=altura"),
        &[("MYSHOP_DB_NAME", db_env)],
    );
    let (headers, body) = wire::split_out(out);
    assert!(headers.starts_with("Status: 200\r\n"), "headers: {headers}");
    assert!(
        body.contains(r#"<div id="product-region">"#)
            && body.contains(r#"<h2>New product</h2>"#)
            && body.contains(
                r##"action="?m=office&c=products&a=do_save&s=altura" hx-post="?m=office&amp;c=products&amp;a=do_save&amp;s=altura" hx-target="#product-region""##
            )
            && body.contains(r#"name="name" type="text" value="" maxlength="255""#)
            && body.contains(r#"name="description" rows="3"></textarea>"#)
            && body.contains(r#"name="price" type="text" value="" placeholder="0.00""#)
            && body.contains(r#"name="sort_order" type="number" value="0" min="0""#)
            && body.contains(r##"name="is_visible" value="1"></input>Show on the storefront"##)
            && body.contains(r#"<button class="btn-primary" type="submit">Save product</button>"#),
        "the blank create form: {body}"
    );

    // The edit prefill (the census listing 1 / product 1).
    let out = spawn_cgi(
        Some("m=office&c=products&a=do_new&id=1&s=altura"),
        &[("MYSHOP_DB_NAME", db_env)],
    );
    let (_headers, body) = wire::split_out(out);
    assert!(
        body.contains(r#"<h2>Edit product</h2>"#)
            && body.contains(
                r#"action="?m=office&c=products&a=do_save&id=1&s=altura" hx-post="?m=office&amp;c=products&amp;a=do_save&amp;id=1&amp;s=altura""#
            )
            && body.contains(r#"name="name" type="text" value="Table Lamp" maxlength="255""#)
            && body.contains(
                r#"rows="3">Table Lamp. Hand-finished home goods for bright, quiet rooms. A customer favorite.</textarea>"#
            )
            && body.contains(r#"name="price" type="text" value="150.00" placeholder="0.00""#)
            && body.contains(r#"name="sort_order" type="number" value="0" min="0""#)
            && body.contains(r##"name="is_visible" value="1" checked></input>Show on the storefront"##),
        "the edit prefill: {body}"
    );
}

#[test]
fn the_office_product_do_save_create_writes_the_rows_and_shows_on_the_storefront() {
    let (test_db, mut db) = match census_db() {
        Some(c) => c,
        None => return,
    };
    let db_env = test_db.as_str();
    let sessions = cart_sessions_dir("office_product_create");
    let tmp = office_throwaway_store(&mut db);
    let tmp_id = tmp.id;

    let out = spawn_cgi_post(
        "m=office&c=products&a=do_save&s=port12tmp",
        "name=Demo%20Mug&description=A%20demo%20mug&price=99.50&is_visible=1&sort_order=7",
        &[
            ("MYSHOP_DB_NAME", db_env),
            ("MYSHOP_SESSIONS_DIR", sessions.as_str()),
        ],
    );
    let (headers, _body) = wire::split_out(out);
    assert!(headers.starts_with("Status: 302\r\n"), "headers: {headers}");
    let id = mshop_session_id(&headers).expect("the guest session cookie");
    assert!(
        session_file(&sessions, &id).contains("Product created."),
        "the flash lands in the session: {id}"
    );

    // The product row: the media reference + the census billing
    // shape + the price as stored (major units, scale 2).
    let pid = db
        .single("select id from products where name = 'Demo Mug'")
        .unwrap()
        .and_then(|v| v.parse::<i32>().ok())
        .expect("the created product row");
    assert_eq!(
        db.single("select count(*) from products where name = 'Demo Mug'")
            .unwrap()
            .as_deref(),
        Some("1"),
        "exactly one product row"
    );
    let p = db
        .named_query(&format!("select * from products where id = {pid}"), 0)
        .unwrap();
    let p = p.into_iter().next().expect("the product row");
    let mid = db
        .single(&format!(
            "select id from storefront_media where store_id = {tmp_id}"
        ))
        .unwrap()
        .and_then(|v| v.parse::<i32>().ok())
        .expect("the media id");
    assert_eq!(
        p.get_string("image").unwrap(),
        format!("storefront-media:{mid}"),
        "the image reference"
    );
    assert_eq!(
        p.get_string("billing").unwrap(),
        "one-time",
        "the census billing shape"
    );
    assert_eq!(p.get_string("price").unwrap(), "99.50");

    // The media row: the deterministic placeholder's pins.
    let m = db
        .named_query(
            &format!("select * from storefront_media where id = {mid}"),
            0,
        )
        .unwrap();
    let m = m.into_iter().next().expect("the media row");
    let key = format!("media/port12tmp/office-{pid}.png");
    let bytes = product_image_bytes(&key);
    assert_eq!(m.get_string("storage_key").unwrap(), key);
    assert_eq!(
        m.get_string("original_name").unwrap(),
        format!("office-{pid}.png")
    );
    assert_eq!(m.get_string("mime_type").unwrap(), "image/png");
    assert_eq!(m.get_string("slot").unwrap(), "product");
    assert_eq!(m.get_int("width").unwrap(), 640);
    assert_eq!(m.get_int("height").unwrap(), 480);
    assert_eq!(
        m.get_int("byte_size").unwrap() as usize,
        bytes.len(),
        "the placeholder's byte size"
    );
    assert_eq!(
        m.get_string("sha256").unwrap(),
        sha256_hex(&bytes),
        "the placeholder's hash"
    );
    assert_eq!(m.get_string("alt_text").unwrap(), "Demo Mug");
    assert!(m.opt_datetime("deleted_at").unwrap().is_none());

    // The listing: the link + the visibility / the sort / the seo
    // denormalizations.
    let sp = db
        .named_query(
            &format!("select * from store_products where product_id = {pid}"),
            0,
        )
        .unwrap();
    let sp = sp.into_iter().next().expect("the listing row");
    assert_eq!(sp.get_int("store_id").unwrap(), tmp_id);
    assert!(sp.get_boolean("is_visible").unwrap());
    assert_eq!(sp.get_int("sort_order").unwrap(), 7);
    assert!(sp.opt_string("external_slug").unwrap().is_none());
    assert_eq!(sp.get_string("seo_title").unwrap(), "Demo Mug");
    assert_eq!(sp.get_string("seo_description").unwrap(), "A demo mug");

    // Cross-surface: the office list re-render carries the row (the
    // thumbnail, the price, the visibility, the sort order).
    let out = spawn_cgi(
        Some("m=office&c=products&s=port12tmp"),
        &[("MYSHOP_DB_NAME", db_env)],
    );
    let (_headers, body) = wire::split_out(out);
    assert!(
        body.contains("Demo Mug")
            && body.contains(r#"<span class="num">$99.50</span>"#)
            && body.contains(r#"<td>Visible</td><td class="num">7</td>"#)
            && body.contains(r#"src="?m=shop&c=media&id="#),
        "the created product on the office list: {body}"
    );
    // ...and the storefront's next render shows it.
    let out = spawn_cgi(
        Some("m=shop&c=home&tab=all&s=port12tmp"),
        &[("MYSHOP_DB_NAME", db_env)],
    );
    let (_headers, body) = wire::split_out(out);
    assert!(
        body.contains(&format!(
            r#"href="?m=shop&c=product&id={pid}&s=port12tmp">Demo Mug"#
        )) && body.contains(r#"<span class="num">$99.50</span>"#),
        "the created product on the storefront: {body}"
    );

    delete_throwaway_store(&mut db, tmp_id);
}

#[test]
fn the_office_product_do_save_edit_updates_the_product_and_the_listing() {
    let (test_db, mut db) = match census_db() {
        Some(c) => c,
        None => return,
    };
    let db_env = test_db.as_str();
    let sessions = cart_sessions_dir("office_product_edit");
    let tmp = office_throwaway_store(&mut db);
    let tmp_id = tmp.id;
    let (pid, sp_id, mid, cookie) = office_create_demo_product(&mut db, db_env, &sessions);
    let cookie = format!("mshop={cookie}");
    let env = [
        ("MYSHOP_DB_NAME", db_env),
        ("MYSHOP_SESSIONS_DIR", sessions.as_str()),
        ("HTTP_COOKIE", &cookie),
    ];

    // The edit: renamed, re-priced, re-sorted, and delisted (the
    // checkbox's absence in the POST).
    let out = spawn_cgi_post(
        &format!("m=office&c=products&a=do_save&id={sp_id}&s=port12tmp"),
        "name=Renamed%20Mug&description=An%20updated%20demo%20mug&price=42.00&sort_order=9",
        &env,
    );
    let (headers, _body) = wire::split_out(out);
    assert!(headers.starts_with("Status: 302\r\n"), "headers: {headers}");
    assert!(
        session_file(&sessions, &cookie[6..]).contains("Product saved."),
        "the flash lands in the session"
    );

    // The product updated; the media reference untouched.
    let p = db
        .named_query(&format!("select * from products where id = {pid}"), 0)
        .unwrap()
        .into_iter()
        .next()
        .expect("the product row");
    assert_eq!(p.get_string("name").unwrap(), "Renamed Mug");
    assert_eq!(p.get_string("price").unwrap(), "42.00");
    assert_eq!(
        p.get_string("image").unwrap(),
        format!("storefront-media:{mid}")
    );
    // The listing: delisted, re-sorted, the seo denormalization.
    let sp = db
        .named_query(
            &format!("select * from store_products where id = {sp_id}"),
            0,
        )
        .unwrap()
        .into_iter()
        .next()
        .expect("the listing row");
    assert!(!sp.get_boolean("is_visible").unwrap());
    assert_eq!(sp.get_int("sort_order").unwrap(), 9);
    assert_eq!(sp.get_string("seo_title").unwrap(), "Renamed Mug");
    // The media row: untouched.
    let m = db
        .named_query(
            &format!("select * from storefront_media where id = {mid}"),
            0,
        )
        .unwrap()
        .into_iter()
        .next()
        .expect("the media row");
    assert!(m.opt_datetime("deleted_at").unwrap().is_none());

    // Cross-surface: the office list shows the hidden row; the
    // storefront drops the delisted product.
    let out = spawn_cgi(
        Some("m=office&c=products&s=port12tmp"),
        &[("MYSHOP_DB_NAME", db_env)],
    );
    let (_headers, body) = wire::split_out(out);
    assert!(
        body.contains("Renamed Mug") && body.contains(r#"<td>Hidden</td><td class="num">9</td>"#),
        "the edited product on the office list: {body}"
    );
    let out = spawn_cgi(
        Some("m=shop&c=home&tab=all&s=port12tmp"),
        &[("MYSHOP_DB_NAME", db_env)],
    );
    let (_headers, body) = wire::split_out(out);
    assert!(
        !body.contains("Renamed Mug"),
        "the delisted product drops off the storefront: {body}"
    );

    // The visibility toggle back on: the checkbox's presence.
    let out = spawn_cgi_post(
        &format!("m=office&c=products&a=do_save&id={sp_id}&s=port12tmp"),
        "name=Renamed%20Mug&description=An%20updated%20demo%20mug&price=42.00&is_visible=1&sort_order=9",
        &env,
    );
    let (headers, _body) = wire::split_out(out);
    assert!(
        headers.starts_with("Status: 302\r\n"),
        "the re-list redirects: {headers}"
    );
    let out = spawn_cgi(
        Some("m=shop&c=home&tab=all&s=port12tmp"),
        &[("MYSHOP_DB_NAME", db_env)],
    );
    let (_headers, body) = wire::split_out(out);
    assert!(
        body.contains("Renamed Mug") && body.contains("42.00"),
        "the re-listed product back on the storefront: {body}"
    );

    delete_throwaway_store(&mut db, tmp_id);
}

#[test]
fn the_office_product_do_delete_removes_the_rows_and_soft_deletes_the_media() {
    let (test_db, mut db) = match census_db() {
        Some(c) => c,
        None => return,
    };
    let db_env = test_db.as_str();
    let sessions = cart_sessions_dir("office_product_delete");
    let tmp = office_throwaway_store(&mut db);
    let tmp_id = tmp.id;
    let (pid, sp_id, mid, cookie) = office_create_demo_product(&mut db, db_env, &sessions);
    let cookie = format!("mshop={cookie}");
    let key = format!("media/port12tmp/office-{pid}.png");
    let bytes = product_image_bytes(&key);

    // The classic delete.
    let out = spawn_cgi_post(
        &format!("m=office&c=products&a=do_delete&id={sp_id}&s=port12tmp"),
        "",
        &[
            ("MYSHOP_DB_NAME", db_env),
            ("MYSHOP_SESSIONS_DIR", sessions.as_str()),
            ("HTTP_COOKIE", &cookie),
        ],
    );
    let (headers, _body) = wire::split_out(out);
    assert!(headers.starts_with("Status: 302\r\n"), "headers: {headers}");
    assert!(
        session_file(&sessions, &cookie[6..]).contains("Product deleted."),
        "the flash lands in the session"
    );

    // The rows: the listing + the product hard-removed; the media
    // soft-deleted (the already-pinned URL must keep serving).
    assert_eq!(
        db.single(&format!(
            "select count(*) from store_products where product_id = {pid}"
        ))
        .unwrap()
        .as_deref(),
        Some("0"),
        "the listing row removed"
    );
    assert!(
        db.single(&format!("select id from products where id = {pid}"))
            .unwrap()
            .is_none(),
        "the product row removed"
    );
    let m = db
        .named_query(
            &format!("select * from storefront_media where id = {mid}"),
            0,
        )
        .unwrap()
        .into_iter()
        .next()
        .expect("the media row");
    assert!(m.opt_datetime("deleted_at").unwrap().is_some());
    assert_eq!(m.get_string("storage_key").unwrap(), key);

    // The storefront media route keeps serving the pinned bytes
    // (it does not read `deleted_at`).
    let out = spawn_cgi(
        Some(&format!("m=shop&c=media&id={mid}")),
        &[("MYSHOP_DB_NAME", db_env)],
    );
    let (headers, img) = wire::split_out_binary(out);
    assert!(
        headers.starts_with("Status: 200\r\n") && headers.contains("Content-Type: image/png"),
        "the pinned media URL still serves: {headers}"
    );
    assert_eq!(img, bytes, "the re-derived placeholder bytes");

    // Cross-surface: the storefront drops the product.
    let out = spawn_cgi(
        Some("m=shop&c=home&tab=all&s=port12tmp"),
        &[("MYSHOP_DB_NAME", db_env)],
    );
    let (_headers, body) = wire::split_out(out);
    assert!(
        !body.contains("Demo Mug"),
        "the deleted product off the storefront: {body}"
    );

    // The htmx success arm: the empty body + the HX-Redirect
    // navigation shape (a second created product — the first is
    // gone, so the name is unique again).
    let (_pid2, sp2, _mid2, _cookie2) = office_create_demo_product(&mut db, db_env, &sessions);
    let out = spawn_cgi_post(
        &format!("m=office&c=products&a=do_delete&id={sp2}&s=port12tmp"),
        "",
        &[
            ("MYSHOP_DB_NAME", db_env),
            ("MYSHOP_SESSIONS_DIR", sessions.as_str()),
            ("HTTP_COOKIE", &cookie),
            ("HTTP_HX_REQUEST", "true"),
        ],
    );
    let (headers, body) = wire::split_out(out);
    assert!(headers.starts_with("Status: 200\r\n"), "headers: {headers}");
    assert!(
        headers
            .split("\r\n")
            .any(|l| l == "HX-Redirect: ?m=office&c=products&s=port12tmp"),
        "the htmx success navigates: {headers}"
    );
    assert_eq!(
        body_without_stats(&body),
        "",
        "the htmx success body is empty: {body}"
    );

    // The htmx failure arm: the unknown listing id -> the flash +
    // the re-rendered container fragment.
    let out = spawn_cgi_post(
        "m=office&c=products&a=do_delete&id=999999&s=port12tmp",
        "",
        &[
            ("MYSHOP_DB_NAME", db_env),
            ("MYSHOP_SESSIONS_DIR", sessions.as_str()),
            ("HTTP_COOKIE", &cookie),
            ("HTTP_HX_REQUEST", "true"),
        ],
    );
    let (headers, body) = wire::split_out(out);
    assert!(headers.starts_with("Status: 200\r\n"), "headers: {headers}");
    assert!(
        !headers.contains("HX-Redirect"),
        "the htmx failure does not navigate: {headers}"
    );
    assert!(
        body.contains("No such product.")
            && body.contains(r##"<div id="product-list" class="myshop-table">"##)
            && body.contains(r##"class="myshop-sentinel myshop-sentinel-end""##),
        "the htmx failure re-renders the list with the flash: {body}"
    );

    delete_throwaway_store(&mut db, tmp_id);
}

#[test]
fn the_office_product_do_save_validation_fails_flash_and_writes_nothing() {
    let (test_db, mut db) = match census_db() {
        Some(c) => c,
        None => return,
    };
    let db_env = test_db.as_str();
    let sessions = cart_sessions_dir("office_product_validate");
    let tmp = office_throwaway_store(&mut db);
    let tmp_id = tmp.id;

    // The classic failure: the empty name + the negative price ->
    // the 302 back to the list, the joined flash in the session.
    let out = spawn_cgi_post(
        "m=office&c=products&a=do_save&s=port12tmp",
        "name=&price=-5",
        &[
            ("MYSHOP_DB_NAME", db_env),
            ("MYSHOP_SESSIONS_DIR", sessions.as_str()),
        ],
    );
    let (headers, _body) = wire::split_out(out);
    assert!(headers.starts_with("Status: 302\r\n"), "headers: {headers}");
    assert!(
        headers
            .split("\r\n")
            .any(|l| l == "Location: ?m=office&c=products&s=port12tmp"),
        "the failure bounces back to the list: {headers}"
    );
    let id = mshop_session_id(&headers).expect("the guest session cookie");
    assert!(
        session_file(&sessions, &id)
            .contains("Product name is required. Price must be zero or more."),
        "the field-ordered flash lands in the session"
    );

    // The htmx failure: the fragment + the re-prefilled values, no
    // navigation.
    let out = spawn_cgi_post(
        "m=office&c=products&a=do_save&s=port12tmp",
        "name=&price=abc",
        &[
            ("MYSHOP_DB_NAME", db_env),
            ("MYSHOP_SESSIONS_DIR", sessions.as_str()),
            ("HTTP_COOKIE", &id),
            ("HTTP_HX_REQUEST", "true"),
        ],
    );
    let (headers, body) = wire::split_out(out);
    assert!(headers.starts_with("Status: 200\r\n"), "headers: {headers}");
    assert!(
        !headers.contains("HX-Redirect"),
        "the failure does not navigate: {headers}"
    );
    assert!(
        body.starts_with(r#"<div id="product-region">"#)
            && body.contains(
                r#"<div class="flash-message error">Product name is required. Price must be a number.</div>"#
            )
            && body.contains(r#"name="price" type="text" value="abc" placeholder="0.00""#)
            && body.contains(r#"name="name" type="text" value="" maxlength="255""#),
        "the failure fragment re-prefills: {body}"
    );

    // Nothing written: no listings, no media on the store.
    assert_eq!(
        db.single(&format!(
            "select count(*) from store_products where store_id = {tmp_id}"
        ))
        .unwrap()
        .as_deref(),
        Some("0"),
        "no listing rows"
    );
    assert_eq!(
        db.single(&format!(
            "select count(*) from storefront_media where store_id = {tmp_id}"
        ))
        .unwrap()
        .as_deref(),
        Some("0"),
        "no media rows"
    );

    delete_throwaway_store(&mut db, tmp_id);
}

// ---------------------------------------------------------------------------
// Product-media ticket 03 spawn pins (spec §2.3) — the office picture
// upload: the multipart `picture` file part through the office `do_save`
// (create + edit), the picture file under the throwaway media root + the
// `storefront_media` row's pins. Every upload act pins `MYSHOP_MEDIA_DIR`
// to a throwaway temp dir (hermetic against the developer's real `$HOME`).
// The writes ride the throwaway store (the census rows stay untouched);
// graceful skip when the socket is down (the spider7 live-test convention).
// ---------------------------------------------------------------------------

/// The harness's multipart boundary — the `CONTENT_TYPE` param the
/// multipart spawn pins and the body builder's separator (a string the
/// picture bytes cannot collide with).
const MULTIPART_BOUNDARY: &str = "----myshopPictureBoundary03";

/// One `multipart/form-data` text part (no filename — the part parses
/// text-like and merges into the request's params, the form-encoded
/// rules).
fn multipart_text(name: &str, value: &str) -> Vec<u8> {
    let mut b = format!("--{MULTIPART_BOUNDARY}\r\n").into_bytes();
    b.extend_from_slice(format!("Content-Disposition: form-data; name=\"{name}\"\r\n").as_bytes());
    b.extend_from_slice(b"\r\n");
    b.extend_from_slice(value.as_bytes());
    b.extend_from_slice(b"\r\n");
    b
}

/// One `multipart/form-data` file part — the browser's shape: the
/// `filename` + the declared content type + the bytes. An empty
/// `file_name` + empty `content` + `application/octet-stream` is the
/// browser's empty-file shape (the form submitted without choosing a
/// file).
fn multipart_file(name: &str, file_name: &str, content_type: &str, content: &[u8]) -> Vec<u8> {
    let mut b = format!("--{MULTIPART_BOUNDARY}\r\n").into_bytes();
    b.extend_from_slice(
        format!("Content-Disposition: form-data; name=\"{name}\"; filename=\"{file_name}\"\r\n")
            .as_bytes(),
    );
    b.extend_from_slice(format!("Content-Type: {content_type}\r\n").as_bytes());
    b.extend_from_slice(b"\r\n");
    b.extend_from_slice(content);
    b.extend_from_slice(b"\r\n");
    b
}

/// The `multipart/form-data` body: the parts + the closing boundary.
fn multipart_body(parts: &[Vec<u8>]) -> Vec<u8> {
    let mut b = Vec::new();
    for part in parts {
        b.extend_from_slice(part);
    }
    b.extend_from_slice(format!("--{MULTIPART_BOUNDARY}--\r\n").as_bytes());
    b
}

/// The multipart twin of [`spawn_cgi_post`]: the same cleared environment
/// and piped stdin, `CONTENT_TYPE: multipart/form-data; boundary=…` and the
/// raw binary body (the file part's bytes need not be UTF-8 — the way
/// Apache delivers the browser's file upload; the query keeps the routing
/// fields, the body carries the form's text fields and the file part).
fn spawn_cgi_multipart(
    query: &str,
    body: &[u8],
    extra_env: &[(&str, &str)],
) -> std::process::Output {
    let mut cmd = cgi_command();
    cmd.env("REQUEST_METHOD", "POST")
        .env("CONTENT_LENGTH", body.len().to_string())
        .env(
            "CONTENT_TYPE",
            format!("multipart/form-data; boundary={MULTIPART_BOUNDARY}"),
        )
        .env("QUERY_STRING", query);
    for (k, v) in extra_env {
        cmd.env(k, v);
    }
    let mut child = cmd
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("spawn the built myshop binary");
    child
        .stdin
        .as_mut()
        .expect("piped stdin")
        .write_all(body)
        .expect("the multipart body writes");
    child.wait_with_output().expect("the post request exits")
}

/// A distinctive solid-colour square PNG (100×100 — deliberately not the
/// placeholder's 4:3 box, so the crop-to-fill normaliser's 640×480 output
/// is unmistakably the upload's): the upload acts' picture input.
fn solid_picture_png(rgb: [u8; 3]) -> Vec<u8> {
    let img = image::ImageBuffer::from_pixel(100, 100, image::Rgb(rgb));
    let mut buf = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgb8(img)
        .write_to(&mut buf, image::ImageFormat::Png)
        .expect("encode the test PNG");
    buf.into_inner()
}

/// A valid JPEG (the wrong-format rejection's input — a decodable image
/// that is not a PNG, the content detection's discriminator).
fn picture_jpeg() -> Vec<u8> {
    let img = common::misc::image_utils::empty_image(0, image::Rgb([20, 200, 20]));
    common::misc::image_utils::image_to_jpg_with_quality(&img, 0.9).expect("the test JPEG")
}

/// Ticket 03 spawn pin (spec §2.3, upload-at-create): the multipart
/// `do_save` with a `picture` file part creates the product with its
/// picture — the file on disk at `<media root>/<slug>/<office key's
/// file>`, the crop-to-fill 640×480 box stored, and the media row's
/// pins = the stored bytes (`sha256` / `byte_size` / dimensions),
/// `original_name` = the client's file name, `alt_text` the product
/// name, the `storage_key` the office's.
#[test]
fn the_office_picture_upload_at_create_writes_the_file_and_pins_the_row() {
    let (test_db, mut db) = match census_db() {
        Some(c) => c,
        None => return,
    };
    let db_env = test_db.as_str();
    let sessions = cart_sessions_dir("office_picture_create");
    let media = media_dir("office_picture_create");
    let tmp = office_throwaway_store(&mut db);
    let tmp_id = tmp.id;

    // The create form POSTed multipart with a picture file part.
    let picture = solid_picture_png([200, 30, 30]);
    let body = multipart_body(&[
        multipart_text("name", "Picture Mug"),
        multipart_text("description", "A mug with a picture"),
        multipart_text("price", "12.00"),
        multipart_text("is_visible", "1"),
        multipart_text("sort_order", "3"),
        multipart_file("picture", "my-mug.png", "image/png", &picture),
    ]);
    let out = spawn_cgi_multipart(
        "m=office&c=products&a=do_save&s=port12tmp",
        &body,
        &[
            ("MYSHOP_DB_NAME", db_env),
            ("MYSHOP_SESSIONS_DIR", sessions.as_str()),
            ("MYSHOP_MEDIA_DIR", media.as_str()),
        ],
    );
    let (headers, _body) = wire::split_out(out);
    assert!(headers.starts_with("Status: 302\r\n"), "headers: {headers}");
    let cookie = mshop_session_id(&headers).expect("the guest session cookie");
    assert!(
        session_file(&sessions, &cookie).contains("Product created."),
        "the create flash lands in the session: {cookie}"
    );

    // The fresh row ids (the product's media reference ids the media
    // row — the ticket-13 create's shape).
    let pid = db
        .single("select id from products where name = 'Picture Mug'")
        .unwrap()
        .and_then(|v| v.parse::<i32>().ok())
        .expect("the created product row");
    let mid = image_reference_id(
        &db.single(&format!("select image from products where id = {pid}"))
            .unwrap()
            .expect("the product's media reference"),
    )
    .expect("the reference ids the media row");

    // The file on disk: `<media root>/<slug>/<office key's file>` — the
    // crop-to-fill normaliser's output (the exact 640×480 box, a PNG).
    let path = format!("{media}/port12tmp/office-{pid}.png");
    let stored =
        std::fs::read(&path).unwrap_or_else(|e| panic!("the picture file missing at {path}: {e}"));
    let decoded = image::load_from_memory(&stored).expect("the stored file decodes");
    assert_eq!(
        (decoded.width(), decoded.height()),
        (640, 480),
        "the stored file is the exact 640×480 box: {path}"
    );
    assert_eq!(
        common::misc::ContentType::detect(&stored),
        Some(common::misc::ContentType::Png),
        "the stored file is a PNG: {path}"
    );

    // The media row's pins = the stored bytes.
    let m = db
        .named_query(
            &format!("select * from storefront_media where id = {mid}"),
            0,
        )
        .unwrap()
        .into_iter()
        .next()
        .expect("the media row");
    assert_eq!(
        m.get_string("storage_key").unwrap(),
        format!("media/port12tmp/office-{pid}.png"),
        "the office storage key"
    );
    assert_eq!(
        m.get_string("original_name").unwrap(),
        "my-mug.png",
        "the client's file name is the original_name pin"
    );
    assert_eq!(m.get_string("mime_type").unwrap(), "image/png");
    assert_eq!(m.get_int("width").unwrap(), 640);
    assert_eq!(m.get_int("height").unwrap(), 480);
    assert_eq!(
        m.get_int("byte_size").unwrap() as usize,
        stored.len(),
        "the stored byte_size pin"
    );
    assert_eq!(
        m.get_string("sha256").unwrap(),
        sha256_hex(&stored),
        "the stored sha256 pin"
    );
    assert_eq!(m.get_string("alt_text").unwrap(), "Picture Mug");
    assert_eq!(m.get_string("slot").unwrap(), "product");
    assert!(m.opt_datetime("deleted_at").unwrap().is_none());

    // The listing row stands (the create's full shape).
    assert_eq!(
        db.single(&format!(
            "select count(*) from store_products where product_id = {pid}"
        ))
        .unwrap()
        .as_deref(),
        Some("1"),
        "the listing row"
    );

    delete_throwaway_store(&mut db, tmp_id);
}

/// Ticket 03 spawn pin (spec §2.3, upload-at-edit): the multipart edit
/// overwrites the product's picture file + updates the row's pins (the
/// `storage_key` unchanged); a save **without** a file part (the empty
/// file part — the browser's no-file shape) leaves the row + the file
/// untouched.
#[test]
fn the_office_picture_upload_at_edit_overwrites_the_file_and_updates_the_pins() {
    let (test_db, mut db) = match census_db() {
        Some(c) => c,
        None => return,
    };
    let db_env = test_db.as_str();
    let sessions = cart_sessions_dir("office_picture_edit");
    let media = media_dir("office_picture_edit");
    let tmp = office_throwaway_store(&mut db);
    let tmp_id = tmp.id;
    let base_env = || {
        [
            ("MYSHOP_DB_NAME", db_env),
            ("MYSHOP_SESSIONS_DIR", sessions.as_str()),
            ("MYSHOP_MEDIA_DIR", media.as_str()),
        ]
    };

    // The create with the first picture (a red square PNG).
    let first = solid_picture_png([200, 30, 30]);
    let out = spawn_cgi_multipart(
        "m=office&c=products&a=do_save&s=port12tmp",
        &multipart_body(&[
            multipart_text("name", "Edit Mug"),
            multipart_text("price", "20.00"),
            multipart_text("is_visible", "1"),
            multipart_file("picture", "first.png", "image/png", &first),
        ]),
        &base_env(),
    );
    let (headers, _body) = wire::split_out(out);
    assert!(headers.starts_with("Status: 302\r\n"), "headers: {headers}");
    let pid = db
        .single("select id from products where name = 'Edit Mug'")
        .unwrap()
        .and_then(|v| v.parse::<i32>().ok())
        .expect("the created product row");
    let sp_id = db
        .single(&format!(
            "select id from store_products where product_id = {pid}"
        ))
        .unwrap()
        .and_then(|v| v.parse::<i32>().ok())
        .expect("the created listing row");
    let mid = image_reference_id(
        &db.single(&format!("select image from products where id = {pid}"))
            .unwrap()
            .expect("the product's media reference"),
    )
    .expect("the reference ids the media row");
    let path = format!("{media}/port12tmp/office-{pid}.png");
    let first_stored = std::fs::read(&path).expect("the create's picture file");
    let media_pins = |db: &mut Database| {
        db.named_query(
            &format!("select * from storefront_media where id = {mid}"),
            0,
        )
        .unwrap()
        .into_iter()
        .next()
        .expect("the media row")
    };
    assert_eq!(
        media_pins(&mut db).get_string("sha256").unwrap(),
        sha256_hex(&first_stored),
        "the create's pins are the first file's"
    );

    // The edit with the second picture (a blue square PNG): the file is
    // overwritten + the pins update (the storage key unchanged).
    let second = solid_picture_png([30, 30, 200]);
    let out = spawn_cgi_multipart(
        &format!("m=office&c=products&a=do_save&id={sp_id}&s=port12tmp"),
        &multipart_body(&[
            multipart_text("name", "Edit Mug"),
            multipart_text("description", "Replaced"),
            multipart_text("price", "22.50"),
            multipart_text("is_visible", "1"),
            multipart_file("picture", "second.png", "image/png", &second),
        ]),
        &base_env(),
    );
    let (headers, _body) = wire::split_out(out);
    assert!(headers.starts_with("Status: 302\r\n"), "headers: {headers}");
    let cookie = mshop_session_id(&headers).expect("the guest session cookie");
    assert!(
        session_file(&sessions, &cookie).contains("Product saved."),
        "the edit flash lands in the session: {cookie}"
    );
    let second_stored = std::fs::read(&path).expect("the picture file stands");
    assert_ne!(
        second_stored, first_stored,
        "the edit overwrote the picture file"
    );
    let decoded = image::load_from_memory(&second_stored).expect("the stored file decodes");
    assert_eq!(
        (decoded.width(), decoded.height()),
        (640, 480),
        "the replacement is the exact 640×480 box"
    );
    let m = media_pins(&mut db);
    assert_eq!(
        m.get_string("storage_key").unwrap(),
        format!("media/port12tmp/office-{pid}.png"),
        "the storage key is unchanged"
    );
    assert_eq!(m.get_string("original_name").unwrap(), "second.png");
    assert_eq!(m.get_string("mime_type").unwrap(), "image/png");
    assert_eq!(m.get_int("width").unwrap(), 640);
    assert_eq!(m.get_int("height").unwrap(), 480);
    assert_eq!(
        m.get_int("byte_size").unwrap() as usize,
        second_stored.len()
    );
    assert_eq!(
        m.get_string("sha256").unwrap(),
        sha256_hex(&second_stored),
        "the pins are the replacement file's"
    );
    assert_eq!(m.get_string("alt_text").unwrap(), "Edit Mug");

    // The save without a file part (the empty file part — the browser's
    // no-file shape): the row + the file stand untouched.
    let out = spawn_cgi_multipart(
        &format!("m=office&c=products&a=do_save&id={sp_id}&s=port12tmp"),
        &multipart_body(&[
            multipart_text("name", "Edit Mug"),
            multipart_text("description", "Replaced"),
            multipart_text("price", "22.50"),
            multipart_text("is_visible", "1"),
            multipart_file("picture", "", "application/octet-stream", b""),
        ]),
        &base_env(),
    );
    let (headers, _body) = wire::split_out(out);
    assert!(headers.starts_with("Status: 302\r\n"), "headers: {headers}");
    let cookie = mshop_session_id(&headers).expect("the guest session cookie");
    assert!(
        session_file(&sessions, &cookie).contains("Product saved."),
        "the no-picture edit flash lands in the session: {cookie}"
    );
    let untouched = std::fs::read(&path).expect("the picture file stands");
    assert_eq!(
        untouched, second_stored,
        "the no-picture save left the file untouched"
    );
    let m = media_pins(&mut db);
    assert_eq!(
        m.get_string("sha256").unwrap(),
        sha256_hex(&second_stored),
        "the no-picture save left the pins untouched"
    );
    assert_eq!(m.get_string("original_name").unwrap(), "second.png");

    delete_throwaway_store(&mut db, tmp_id);
}

/// Ticket 03 spawn pin (spec §2.3, rejections): each upload validation
/// failure flashes its form error (the classic 302 + the session flash)
/// and writes nothing — no rows, no file under the media root:
/// - a valid JPEG (the wrong format — the content detection, not the
///   file name, is the gate);
/// - a >10 MB payload (the PNG magic passes the detection; the size cap
///   rejects);
/// - the no-media-root arm (no `MYSHOP_MEDIA_DIR`, no `HOME` in the
///   cleared env — ticket 02's unresolvable resolution);
/// - a non-creatable media root (the slug directory's `create_dir_all`
///   fails — the generic write-failure arm).
#[test]
fn the_office_picture_upload_rejections_flash_and_write_nothing() {
    let (test_db, mut db) = match census_db() {
        Some(c) => c,
        None => return,
    };
    let db_env = test_db.as_str();
    let sessions = cart_sessions_dir("office_picture_reject");
    let media = media_dir("office_picture_reject");
    let tmp = office_throwaway_store(&mut db);
    let tmp_id = tmp.id;

    // The act's flash + the nothing-written check.
    let act = |body: Vec<u8>, extra_env: &[(&str, &str)], expect_flash: &str| {
        let mut env = vec![
            ("MYSHOP_DB_NAME", db_env),
            ("MYSHOP_SESSIONS_DIR", sessions.as_str()),
        ];
        env.extend_from_slice(extra_env);
        let out = spawn_cgi_multipart("m=office&c=products&a=do_save&s=port12tmp", &body, &env);
        let (headers, _body) = wire::split_out(out);
        assert!(headers.starts_with("Status: 302\r\n"), "headers: {headers}");
        let cookie = mshop_session_id(&headers).expect("the guest session cookie");
        let file = session_file(&sessions, &cookie);
        assert!(
            file.contains(expect_flash),
            "the flash carries {expect_flash:?}: {file}"
        );
    };
    let picture_fields = |bytes: Vec<u8>, file_name: &str| {
        vec![
            multipart_text("name", "Rejected Mug"),
            multipart_text("price", "9.00"),
            multipart_file("picture", file_name, "image/png", &bytes),
        ]
    };

    // The JPEG: a valid image, the wrong format — the content detection
    // rejects it (not the file name, not the part's declared type).
    let jpeg = picture_jpeg();
    assert_eq!(
        common::misc::ContentType::detect(&jpeg),
        Some(common::misc::ContentType::Jpeg),
        "the test input is a valid JPEG"
    );
    act(
        multipart_body(&picture_fields(jpeg, "not-a-png.png")),
        &[("MYSHOP_MEDIA_DIR", media.as_str())],
        "Picture must be a PNG image.",
    );

    // The >10 MB payload: the PNG magic passes the detection; the size
    // cap rejects (10 MB + the 8-byte magic over the cap).
    let mut oversized = b"\x89PNG\r\n\x1a\n".to_vec();
    oversized.extend(std::iter::repeat_n(0u8, 10 * 1024 * 1024));
    act(
        multipart_body(&picture_fields(oversized, "huge.png")),
        &[("MYSHOP_MEDIA_DIR", media.as_str())],
        "Picture must be 10 MB or smaller.",
    );

    // The no-media-root arm: the cleared env carries no `MYSHOP_MEDIA_DIR`
    // and no `HOME` — ticket 02's unresolvable resolution.
    act(
        multipart_body(&picture_fields(
            solid_picture_png([30, 200, 30]),
            "rootless.png",
        )),
        &[],
        "Picture storage is not configured.",
    );

    // The non-creatable media root: the slug directory's `create_dir_all`
    // fails under the regular file — the generic write-failure arm.
    act(
        multipart_body(&picture_fields(
            solid_picture_png([200, 200, 30]),
            "nocreatable.png",
        )),
        &[("MYSHOP_MEDIA_DIR", "/dev/null/myshop-media")],
        "Product could not be saved.",
    );

    // Nothing written: no product row on the store, nothing under the
    // media root.
    assert!(
        db.single("select id from products where name = 'Rejected Mug'")
            .unwrap()
            .is_none(),
        "no product row on a rejected upload"
    );
    assert_eq!(
        db.single(&format!(
            "select count(*) from storefront_media where store_id = {tmp_id}"
        ))
        .unwrap()
        .as_deref(),
        Some("0"),
        "no media rows on a rejected upload"
    );
    assert!(
        std::fs::read_dir(&media).unwrap().next().is_none(),
        "nothing under the media root on a rejected upload"
    );

    delete_throwaway_store(&mut db, tmp_id);
}

/// Ticket 03 spawn pin (spec §2.3, the empty file part): the create form
/// submitted without choosing a file (the browser's empty-file shape —
/// `filename=""` + empty content) is "no picture" — the placeholder row
/// as today, no file written under the media root.
#[test]
fn the_office_picture_upload_empty_file_part_is_no_picture() {
    let (test_db, mut db) = match census_db() {
        Some(c) => c,
        None => return,
    };
    let db_env = test_db.as_str();
    let sessions = cart_sessions_dir("office_picture_empty");
    let media = media_dir("office_picture_empty");
    let tmp = office_throwaway_store(&mut db);
    let tmp_id = tmp.id;

    let out = spawn_cgi_multipart(
        "m=office&c=products&a=do_save&s=port12tmp",
        &multipart_body(&[
            multipart_text("name", "Empty Part Mug"),
            multipart_text("price", "9.00"),
            multipart_file("picture", "", "application/octet-stream", b""),
        ]),
        &[
            ("MYSHOP_DB_NAME", db_env),
            ("MYSHOP_SESSIONS_DIR", sessions.as_str()),
            ("MYSHOP_MEDIA_DIR", media.as_str()),
        ],
    );
    let (headers, _body) = wire::split_out(out);
    assert!(headers.starts_with("Status: 302\r\n"), "headers: {headers}");
    let cookie = mshop_session_id(&headers).expect("the guest session cookie");
    assert!(
        session_file(&sessions, &cookie).contains("Product created."),
        "the create flash lands in the session: {cookie}"
    );

    // The placeholder row (the ticket-13 create's pins), no file.
    let pid = db
        .single("select id from products where name = 'Empty Part Mug'")
        .unwrap()
        .and_then(|v| v.parse::<i32>().ok())
        .expect("the created product row");
    let mid = image_reference_id(
        &db.single(&format!("select image from products where id = {pid}"))
            .unwrap()
            .expect("the product's media reference"),
    )
    .expect("the reference ids the media row");
    let key = format!("media/port12tmp/office-{pid}.png");
    let bytes = product_image_bytes(&key);
    let m = db
        .named_query(
            &format!("select * from storefront_media where id = {mid}"),
            0,
        )
        .unwrap()
        .into_iter()
        .next()
        .expect("the media row");
    assert_eq!(m.get_string("storage_key").unwrap(), key);
    assert_eq!(
        m.get_string("original_name").unwrap(),
        format!("office-{pid}.png"),
        "the placeholder's original name"
    );
    assert_eq!(
        m.get_string("sha256").unwrap(),
        sha256_hex(&bytes),
        "the placeholder's hash"
    );
    assert_eq!(
        m.get_int("byte_size").unwrap() as usize,
        bytes.len(),
        "the placeholder's byte size"
    );
    assert!(
        std::fs::read_dir(&media).unwrap().next().is_none(),
        "the empty file part writes no file under the media root"
    );

    delete_throwaway_store(&mut db, tmp_id);
}

/// Ticket 03 spawn pin (spec §2.3, the form): the create and the edit
/// forms carry the multipart picture field (`enctype="multipart/form-data"`
/// and the `accept="image/png"` file input); the edit form shows the
/// product's current picture (the `c=media` thumbnail) beside the
/// replace input, the create form carries none.
#[test]
fn the_office_product_form_carries_the_picture_field_and_the_edit_thumbnail() {
    let (test_db, _db) = match census_db() {
        Some(c) => c,
        None => return,
    };
    let db_env = test_db.as_str();

    // The create arm: the multipart enctype + the file input, no
    // thumbnail (the product has no picture yet).
    let out = spawn_cgi(
        Some("m=office&c=products&a=do_new&s=altura"),
        &[("MYSHOP_DB_NAME", db_env)],
    );
    let (_headers, body) = wire::split_out(out);
    assert!(
        body.contains(r#"enctype="multipart/form-data""#)
            && body.contains(r#"name="picture" type="file" accept="image/png""#),
        "the create form carries the multipart picture field: {body}"
    );
    assert!(
        !body.contains("office-product-thumb"),
        "the create form shows no current picture: {body}"
    );

    // The edit arm (the census listing 1 / product 1, media 1): the
    // current picture's thumbnail beside the replace input.
    let out = spawn_cgi(
        Some("m=office&c=products&a=do_new&id=1&s=altura"),
        &[("MYSHOP_DB_NAME", db_env)],
    );
    let (_headers, body) = wire::split_out(out);
    assert!(
        body.contains(r#"enctype="multipart/form-data""#)
            && body.contains(r#"name="picture" type="file" accept="image/png""#),
        "the edit form carries the multipart picture field: {body}"
    );
    assert!(
        body.contains(
            r#"<img class="office-product-thumb" src="?m=shop&c=media&id=1" width="48" height="36" alt="Table Lamp""#
        ),
        "the edit form shows the current picture beside the replace input: {body}"
    );
}
