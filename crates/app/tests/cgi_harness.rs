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
use core::models::shop::store::{store_table, Store};
use core::models::shop::theme_settings::ThemeSettings;
use std::collections::HashSet;
use std::process::{Command, Stdio};

/// Spawn the built binary with a cleared environment carrying only the
/// given `QUERY_STRING` (absent → no `QUERY_STRING` var at all).
/// `extra_env` overrides any default CGI var (e.g.
/// `MYSHOP_SEND_MINIFIED_LIBS`, `HTTP_REFERER`). `CONTENT_LENGTH=0` + null
/// stdin mean an empty body; no `mshop` cookie means no session read.
fn spawn_cgi(query: Option<&str>, extra_env: &[(&str, &str)]) -> std::process::Output {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_myshop"));
    cmd.env_clear()
        .env("REQUEST_METHOD", "GET")
        .env("SCRIPT_NAME", "/myshop")
        .env("PATH_INFO", "")
        .env("CONTENT_LENGTH", "0")
        .env("HTTP_HOST", "myshop");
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

/// Spec §3.2: the landing is the MyShop wordmark + the links into the
/// default store's storefront and the office.
#[test]
fn the_landing_carries_the_wordmark_and_the_store_and_office_links() {
    let out = spawn_cgi(None, &[]);
    let (_headers, body) = wire::split_out(out);
    assert!(body.contains("MyShop"), "the wordmark: {body}");
    assert!(
        body.contains(r#"href="?m=shop&c=home""#),
        "the link into the default store's storefront: {body}"
    );
    assert!(
        body.contains(r#"href="?m=office&c=home""#),
        "the link into the office: {body}"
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
