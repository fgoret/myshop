//! Shared wire assertions for the `myshop` binary's spawn harness
//! (myshop-port ticket 05).
//!
//! Mirrors the source `spider7` crate `app`'s `tests/wire.rs` (spider7's
//! own provenance: the `api` crate's `tests/wire/mod.rs` twin). The
//! binary's CGI stdout is `Status:`/`Content-Type:` (and, for redirects,
//! `Location:`/`Set-Cookie:`) header lines, a blank CRLF line, then the
//! HTML body. These helpers pin that shape so the spawn tests read like
//! a spec.

/// Assert the spawn output exited 0 and split stdout into `(headers, body)`
/// on the blank-line separator, returning the pair for further asserts.
pub fn split_out(out: std::process::Output) -> (String, String) {
    assert!(
        out.status.success(),
        "binary should exit 0; stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8(out.stdout).expect("stdout is UTF-8");
    let (headers, body) = stdout
        .split_once("\r\n\r\n")
        .expect("stdout has a blank-line separator between headers and body");
    (headers.to_string(), body.to_string())
}

/// Assert a 200 HTML page: `Status: 200`, a `Content-Type: text/html` header,
/// and a non-empty body.
pub fn assert_html_200(out: std::process::Output) {
    let (headers, body) = split_out(out);
    assert!(headers.starts_with("Status: 200\r\n"), "headers: {headers}");
    assert!(
        headers.contains("Content-Type: text/html"),
        "headers: {headers}"
    );
    assert!(!body.trim().is_empty(), "body is non-empty");
}

/// Assert the 404 status line (the router's not-found arm).
pub fn assert_status_404(out: std::process::Output) {
    let (headers, _body) = split_out(out);
    assert!(headers.starts_with("Status: 404\r\n"), "headers: {headers}");
}

/// Assert the spawn output exited 0 and split stdout into `(headers,
/// raw-body-bytes)` on the blank-line separator — the binary twin of
/// [`split_out`] for the routes that serve raw bytes (the storefront
/// `c=media` image route, ticket 09): the headers are a lossy-UTF-8
/// string, the body keeps its exact bytes.
pub fn split_out_binary(out: std::process::Output) -> (String, Vec<u8>) {
    assert!(
        out.status.success(),
        "binary should exit 0; stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = out.stdout;
    let sep = b"\r\n\r\n";
    let idx = stdout
        .windows(sep.len())
        .position(|w| w == sep)
        .expect("stdout has a blank-line separator between headers and body");
    let headers = String::from_utf8_lossy(&stdout[..idx]).into_owned();
    (headers, stdout[idx + sep.len()..].to_vec())
}

/// Assert a 302 redirect carrying exactly the given `Location` header value.
/// Line-matched (not a suffix of the header block) so the assertion still
/// holds when a `Set-Cookie` line follows the `Location`.
pub fn assert_redirect(out: std::process::Output, location: &str) {
    let (headers, _body) = split_out(out);
    assert!(headers.starts_with("Status: 302\r\n"), "headers: {headers}");
    let expected = format!("Location: {location}");
    assert!(
        headers.split("\r\n").any(|line| line == expected),
        "missing {expected:?} in headers: {headers}"
    );
}
