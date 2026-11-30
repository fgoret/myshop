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
/// copied framework's pinned head; ticket 08 reshapes the shell).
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
