//! `app` — the MyShop true-CGI HTML binary (ADR-0001), binary `myshop`
//! (installed as `myshop.cgi`, spec §7).
//!
//! Copied from spider7's `crates/app/src/main.rs` (myshop-port ticket 05):
//! the dispatch, the `<!-- stats: … -->` trailer injection, and the memory
//! guard are unchanged apart from the `myshop:` log prefix and the
//! dropped `bank` / `fo` modules.
//!
//! One process per request: read the CGI environment (and, for a POST body,
//! stdin) into an [`AppRequest`], dispatch through the top-level [`Router`]
//! on the `m` module param, and write the `Status:`/`Content-Type:`/
//! `Location:`/`Set-Cookie:` header lines plus the HTML body to stdout. All
//! logging goes to stderr so stdout is clean for the web server. Every full
//! page carries a trailing `<!-- stats: … -->` HTML comment (peak heap in
//! bytes + the full-request window in ms), injected at the single `main`
//! choke point by [`with_stats`] — `render_page` and the
//! envelope builders stay pure.

mod allocator;
mod framework;
mod home;
mod office;
mod shop;

use allocator::TrackingAllocator;
use std::collections::HashMap;
use std::io::Read;
use std::io::Write;
use std::time::Instant;

use framework::request::AppRequest;
use framework::response::AppResponse;
use framework::router::Router;

/// Process-level memory guard: trips at 4 GiB live heap (or
/// `MYSHOP_MEM_LIMIT` bytes) with a stderr dump + `exit(101)`.
#[global_allocator]
static MEMORY: TrackingAllocator = TrackingAllocator;

fn main() {
    // The full-request window opens here — the very first statement, so the
    // `duration` reported later spans `init_limit` + env collect + stdin
    // read + routing + response build.
    let start = Instant::now();
    // Read the guard's limit override before the first real allocation
    // (the `env::vars` collect below); the alloc/dealloc hot path is then
    // allocation- and env-free.
    allocator::init_limit();
    let vars: Vec<(String, String)> = std::env::vars().collect();
    let body = read_stdin_body(&vars);
    let resp = run(&vars, &body);
    write_cgi(&with_stats(resp, start));
}

/// Inject the `<!-- stats: mem=… duration=… -->` HTML comment at the end of
/// an [`AppResponse::Html`] body: `mem` is the process's peak heap
/// ([`allocator::peak_usage`]); `duration` is the full-request window from
/// `start` (top of `main`) in fractional milliseconds.
///
/// Both numbers are captured *before* the comment string is built, so this
/// function's own allocations do not inflate either value.
/// [`AppResponse::Redirect`] and [`AppResponse::Binary`] carry no HTML body
/// to annotate — they pass through untouched (the comment is an `Html`-only
/// device; the binary body's raw bytes must stay byte-exact).
fn with_stats(resp: AppResponse, start: Instant) -> AppResponse {
    let mem = allocator::peak_usage();
    let duration_ms = start.elapsed().as_secs_f64() * 1000.0;
    match resp {
        AppResponse::Html {
            status,
            body,
            set_cookie,
            hx_redirect,
        } => AppResponse::Html {
            status,
            body: format!("{body}\n<!-- stats: mem={mem} duration={duration_ms} -->"),
            set_cookie,
            hx_redirect,
        },
        AppResponse::Redirect { .. } | AppResponse::Binary { .. } => resp,
    }
}

/// Build the request, dispatch it, and produce the response.
///
/// `vars` is the collected process environment; `body` is the raw request
/// body already read from stdin ([`read_stdin_body`]). Pure with respect to
/// the environment + body (the session read is a bounded OnDisk file read,
/// skipped when the `mshop` cookie is absent).
fn run(vars: &[(String, String)], body: &[u8]) -> AppResponse {
    let req = AppRequest::from_env(vars.iter().cloned(), body);
    Router::route(&req)
}

/// Read the request body from stdin, gated on a positive `CONTENT_LENGTH`.
///
/// Returns an empty byte slice when `CONTENT_LENGTH` is unset, empty, or `0`
/// (a GET with no body) so the null-stdin spawn tests never block. The bytes
/// are kept raw (no lossy-UTF-8 conversion at this boundary — a
/// `multipart/form-data` body's file parts may carry non-UTF-8 bytes, and
/// [`AppRequest::from_env`] decodes per content type).
fn read_stdin_body(vars: &[(String, String)]) -> Vec<u8> {
    let map: HashMap<String, String> = vars.iter().cloned().collect();
    let len = map
        .get("CONTENT_LENGTH")
        .and_then(|s| s.parse::<usize>().ok())
        .filter(|&n| n > 0);
    let Some(len) = len else {
        return Vec::new();
    };
    let mut buf = vec![0u8; len];
    match std::io::stdin().read_exact(&mut buf) {
        Ok(()) => buf,
        Err(e) => {
            eprintln!("myshop: failed to read request body: {e}");
            Vec::new()
        }
    }
}

/// Write a response's CGI wire bytes to stdout; a failed write/flush is the
/// one unrecoverable case, so log on stderr and exit 1. `to_cgi_bytes` (not
/// the string view) so a `Binary` body's non-UTF-8 bytes go out verbatim.
fn write_cgi(resp: &AppResponse) {
    let out = resp.to_cgi_bytes();
    let mut stdout = std::io::stdout();
    if let Err(e) = stdout.write_all(&out) {
        eprintln!("myshop: failed to write CGI response: {e}");
        std::process::exit(1);
    }
    if let Err(e) = stdout.flush() {
        eprintln!("myshop: failed to flush CGI response: {e}");
        std::process::exit(1);
    }
}

/// Unit pin for [`with_stats`]: an `Html` body gets the
/// `<!-- stats: … -->` comment appended (the original body preserved
/// verbatim before it, `mem` a positive integer), a `Redirect` passes
/// through untouched.
#[cfg(test)]
mod with_stats_tests {
    use super::{with_stats, AppResponse};

    #[test]
    fn html_body_gets_stats_comment_appended_after_the_page() {
        let resp = AppResponse::html("<html><body>page</body></html>");
        let out = with_stats(resp, std::time::Instant::now());
        let AppResponse::Html { body, .. } = out else {
            panic!("stats injection must keep the response Html: {out:?}");
        };
        let suffix = body
            .strip_prefix("<html><body>page</body></html>")
            .unwrap_or_else(|| panic!("original body must be preserved verbatim: {body}"));
        let comment = suffix
            .trim()
            .strip_prefix("<!-- stats: mem=")
            .and_then(|s| s.strip_suffix(" -->"))
            .unwrap_or_else(|| panic!("stats comment missing or malformed: {body}"));
        let mut fields = comment.split(" duration=");
        let mem = fields.next().unwrap();
        let mem: usize = mem
            .parse()
            .unwrap_or_else(|_| panic!("mem must be a positive integer: {mem}"));
        assert!(mem > 0, "mem must be positive: {mem}");
        let duration = fields.next().unwrap();
        let duration: f64 = duration
            .parse()
            .unwrap_or_else(|_| panic!("duration must be a number: {duration}"));
        assert!(duration >= 0.0, "duration must be non-negative: {duration}");
    }

    #[test]
    fn binary_passes_through_without_stats() {
        // The stats comment is `Html`-only: a binary body (the storefront
        // media route's image bytes) must survive byte-exact, no
        // `<!-- stats: -->` spliced into the raw bytes.
        let body: Vec<u8> = vec![0xFF, 0xD8, 0xFF];
        let resp = AppResponse::binary("image/jpeg", body.clone());
        let out = with_stats(resp, std::time::Instant::now());
        let wire = out.to_cgi_bytes();
        let AppResponse::Binary {
            status,
            content_type,
            body: out_body,
        } = out
        else {
            panic!("stats injection must keep the response Binary: {wire:?}");
        };
        assert_eq!(status, 200);
        assert_eq!(content_type, "image/jpeg");
        assert_eq!(out_body, body, "binary body must be byte-exact");
        assert!(
            !wire.windows(11).any(|w| w == b"<!-- stats:"),
            "no stats comment on a binary wire"
        );
    }

    #[test]
    fn redirect_passes_through_without_stats() {
        let resp = AppResponse::redirect("?m=home&c=home&a=home", Some("mshop=x; Path=/".into()));
        let out = with_stats(resp, std::time::Instant::now());
        assert_eq!(
            format!("{out:?}"),
            r#"Redirect { url: "?m=home&c=home&a=home", set_cookie: Some("mshop=x; Path=/") }"#,
            "Redirect must be untouched: {out:?}"
        );
        assert!(
            !out.to_cgi_output().contains("<!-- stats:"),
            "no stats comment on a redirect"
        );
    }
}
