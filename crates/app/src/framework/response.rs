//! The `app` HTML binary's response type — a prepared CGI response.
//!
//! Copied from spider7's `crates/app/src/framework/response.rs`
//! (myshop-port ticket 05); the wire shape is unchanged (spider7's own
//! provenance: the `api` crate's `Response::to_cgi_stdout` wire, ADR-0001).
//!
//! Three shapes: an HTML page or fragment ([`AppResponse::Html`]), a 302
//! redirect ([`AppResponse::Redirect`]), and inline binary bytes with a
//! content type ([`AppResponse::Binary`] — the storefront `c=media`
//! product-image serving, spec §3.1). [`AppResponse::to_cgi_output`]
//! renders the exact bytes written to stdout: a `Status:` line, a
//! `Content-Type:` line, then (redirects) a `Location:` and an optional
//! `Set-Cookie:` line, (htmx responses, ADR-0008) optional `Set-Cookie:` and
//! `HX-Redirect:` lines, a blank CRLF line, and the body — mirroring the
//! `api` crate's `Response::to_cgi_stdout` wire (ADR-0001). The `Html` and
//! `Redirect` bodies are strings; the `Binary` body is raw bytes, so the
//! byte-exact wire is [`AppResponse::to_cgi_bytes`] (`to_cgi_output` stays
//! string-shaped via a lossless-for-UTF-8 conversion).

/// The content type every response in this file carries (HTML pages and the
/// redirect's empty body).
const HTML: &str = "text/html; charset=utf-8";

/// A prepared CGI response for the `app` HTML binary.
#[derive(Debug, Clone)]
pub enum AppResponse {
    /// An HTML page or htmx fragment; `status` is the HTTP status (200 for
    /// the normal page, 404 for the router's not-found arm). `set_cookie`
    /// and `hx_redirect` are the ADR-0008 htmx wire: when `Some`, each is
    /// emitted as a `Set-Cookie:` / `HX-Redirect:` header line — htmx checks
    /// `HX-Redirect` before its swap logic and navigates the whole page.
    /// Classic responses carry both `None`.
    Html {
        status: u16,
        body: String,
        set_cookie: Option<String>,
        hx_redirect: Option<String>,
    },
    /// A 302 redirect to `url`; `set_cookie` (when `Some`) is emitted as a
    /// `Set-Cookie:` header line (e.g. establishing the `mshop` session).
    Redirect {
        url: String,
        set_cookie: Option<String>,
    },
    /// Inline binary bytes served under `content_type` (the storefront
    /// `c=media` product-image route, spec §3.1; spider4's `send_data`
    /// `disposition: 'inline'` analog). `body` is raw, not UTF-8, so the
    /// byte-exact wire is [`to_cgi_bytes`](Self::to_cgi_bytes). No
    /// `Set-Cookie` line: the image serving runs on an established session
    /// (the `mshop` cookie is already with the browser). The media route
    /// lands in ticket 09; the bin-target dead-code lint is allowed until
    /// then.
    #[allow(dead_code)]
    Binary {
        status: u16,
        content_type: String,
        body: Vec<u8>,
    },
}

impl AppResponse {
    /// A 200 HTML page (or fragment; the ADR-0008 htmx lines are `None`).
    pub fn html(body: impl Into<String>) -> Self {
        AppResponse::Html {
            status: 200,
            body: body.into(),
            set_cookie: None,
            hx_redirect: None,
        }
    }

    /// An HTML page with an explicit status (e.g. the router's 404 arm).
    pub fn html_status(status: u16, body: impl Into<String>) -> Self {
        AppResponse::Html {
            status,
            body: body.into(),
            set_cookie: None,
            hx_redirect: None,
        }
    }

    /// A 200 htmx response (ADR-0008): `body` (empty or a minimal page),
    /// optionally establishing the `mshop` session and telling htmx to
    /// navigate the whole page to `hx_redirect`. Note `main`'s stats
    /// injection appends the `<!-- stats: … -->` comment even to an empty
    /// body — inert in htmx's swap and kept (ADR-0008).
    pub fn html_hx(
        body: impl Into<String>,
        set_cookie: Option<String>,
        hx_redirect: Option<String>,
    ) -> Self {
        AppResponse::Html {
            status: 200,
            body: body.into(),
            set_cookie,
            hx_redirect,
        }
    }

    /// A 302 redirect to `url`, optionally establishing the `mshop` session.
    pub fn redirect(url: impl Into<String>, set_cookie: Option<String>) -> Self {
        AppResponse::Redirect {
            url: url.into(),
            set_cookie,
        }
    }

    /// A 200 inline binary body under `content_type` (the `c=media`
    /// route; e.g. a product image as `image/png`). Ticket 09 lands the
    /// consumer; the bin-target dead-code lint is allowed until then.
    #[allow(dead_code)]
    pub fn binary(content_type: impl Into<String>, body: impl Into<Vec<u8>>) -> Self {
        AppResponse::Binary {
            status: 200,
            content_type: content_type.into(),
            body: body.into(),
        }
    }

    /// An inline binary body with an explicit status (e.g. a 404 image).
    /// Ticket 09 lands the consumer; the bin-target dead-code lint is
    /// allowed until then.
    #[allow(dead_code)]
    pub fn binary_status(
        status: u16,
        content_type: impl Into<String>,
        body: impl Into<Vec<u8>>,
    ) -> Self {
        AppResponse::Binary {
            status,
            content_type: content_type.into(),
            body: body.into(),
        }
    }

    /// Serialize to the byte-exact CGI wire written to stdout.
    ///
    /// Header order: `Status`, `Content-Type`, then (redirects) `Location`
    /// and the optional `Set-Cookie`, (htmx `Html`) the optional
    /// `Set-Cookie` and `HX-Redirect` lines, a blank CRLF line, then the
    /// body. All header lines are CRLF-terminated; no trailing newline is
    /// added beyond the body.
    pub fn to_cgi_bytes(&self) -> Vec<u8> {
        match self {
            AppResponse::Html {
                status,
                body,
                set_cookie,
                hx_redirect,
            } => {
                let mut out = format!("Status: {status}\r\nContent-Type: {HTML}\r\n").into_bytes();
                push_header_bytes(&mut out, "Set-Cookie", set_cookie.as_deref());
                push_header_bytes(&mut out, "HX-Redirect", hx_redirect.as_deref());
                out.extend_from_slice(b"\r\n");
                out.extend_from_slice(body.as_bytes());
                out
            }
            AppResponse::Redirect { url, set_cookie } => {
                let mut out = format!("Status: 302\r\nContent-Type: {HTML}\r\nLocation: {url}\r\n")
                    .into_bytes();
                push_header_bytes(&mut out, "Set-Cookie", set_cookie.as_deref());
                out.extend_from_slice(b"\r\n");
                out
            }
            AppResponse::Binary {
                status,
                content_type,
                body,
            } => {
                let mut out = format!("Status: {status}\r\nContent-Type: {content_type}\r\n\r\n")
                    .into_bytes();
                out.extend_from_slice(body);
                out
            }
        }
    }

    /// The string view of the CGI wire: [`to_cgi_bytes`](Self::to_cgi_bytes)
    /// through a UTF-8 conversion (byte-identical for the `Html`/`Redirect`
    /// arms; `main` writes `to_cgi_bytes` directly so a `Binary` body's
    /// non-UTF-8 bytes never pass through here).
    #[allow(dead_code)]
    // The string view for the test/router asserts; the wire itself goes
    // through `to_cgi_bytes` (bank 01).
    pub fn to_cgi_output(&self) -> String {
        String::from_utf8_lossy(&self.to_cgi_bytes()).into_owned()
    }
}

/// Append a `{name}: {value}\r\n` header line when `value` is `Some` — the
/// shared shape of the optional `Set-Cookie:` / `HX-Redirect:` lines.
fn push_header_bytes(out: &mut Vec<u8>, name: &str, value: Option<&str>) {
    if let Some(value) = value {
        out.extend_from_slice(format!("{name}: {value}\r\n").as_bytes());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn html_serializes_status_content_type_blank_line_and_body() {
        let resp = AppResponse::html("<html><body>hi</body></html>");
        assert_eq!(
            resp.to_cgi_output(),
            "Status: 200\r\nContent-Type: text/html; charset=utf-8\r\n\r\n<html><body>hi</body></html>"
        );
    }

    #[test]
    fn html_status_404_serializes_the_404_status_line() {
        let resp = AppResponse::html_status(404, "nope");
        assert_eq!(
            resp.to_cgi_output(),
            "Status: 404\r\nContent-Type: text/html; charset=utf-8\r\n\r\nnope"
        );
    }

    #[test]
    fn html_hx_serializes_set_cookie_and_hx_redirect_lines() {
        // ADR-0008: an htmx success is `200 + Set-Cookie + HX-Redirect` on
        // an `Html` response — htmx checks `HX-Redirect` before its swap
        // logic and navigates the whole page.
        let resp = AppResponse::html_hx(
            "",
            Some("mshop=abc; Path=/; HttpOnly".into()),
            Some("?m=home&c=home&a=home".into()),
        );
        assert_eq!(
            resp.to_cgi_output(),
            "Status: 200\r\nContent-Type: text/html; charset=utf-8\r\nSet-Cookie: mshop=abc; Path=/; HttpOnly\r\nHX-Redirect: ?m=home&c=home&a=home\r\n\r\n"
        );
    }

    #[test]
    fn html_without_hx_fields_serializes_unchanged() {
        let resp = AppResponse::html("<body>page</body>");
        let out = resp.to_cgi_output();
        assert!(!out.contains("Set-Cookie:") && !out.contains("HX-Redirect:"));
        assert_eq!(
            out,
            "Status: 200\r\nContent-Type: text/html; charset=utf-8\r\n\r\n<body>page</body>"
        );
    }

    /// Bank 01: the inline binary variant — raw bytes under an explicit
    /// content type (the title-deed picture, spec §3). The exact wire is
    /// `to_cgi_bytes` (the body is not guaranteed UTF-8).

    #[test]
    fn binary_serializes_status_content_type_blank_line_and_raw_bytes() {
        // JPEG magic + a non-UTF-8 byte (0xD8 alone is not valid UTF-8) so
        // the raw-byte path is exercised, not a String round trip.
        let body: Vec<u8> = vec![0xFF, 0xD8, 0xFF, 0xE0, 0x80];
        let resp = AppResponse::binary("image/jpeg", body.clone());
        let mut expected = b"Status: 200\r\nContent-Type: image/jpeg\r\n\r\n".to_vec();
        expected.extend_from_slice(&body);
        assert_eq!(resp.to_cgi_bytes(), expected, "binary wire");
    }

    #[test]
    fn binary_status_serializes_the_explicit_status_line() {
        let resp = AppResponse::binary_status(404, "image/jpeg", vec![1u8, 2]);
        assert!(resp
            .to_cgi_bytes()
            .starts_with(b"Status: 404\r\nContent-Type: image/jpeg\r\n\r\n"));
    }

    #[test]
    fn binary_to_cgi_output_is_lossless_for_utf8_bodies() {
        // The existing string API must keep working (the `Html`/`Redirect`
        // arms are byte-identical; a UTF-8 binary body survives verbatim).
        let resp = AppResponse::binary("image/jpeg", b"abc".to_vec());
        assert_eq!(
            resp.to_cgi_output(),
            "Status: 200\r\nContent-Type: image/jpeg\r\n\r\nabc"
        );
    }

    #[test]
    fn redirect_without_cookie_serializes_location_then_blank_line() {
        let resp = AppResponse::redirect("?m=home&c=home&a=home", None);
        assert_eq!(
            resp.to_cgi_output(),
            "Status: 302\r\nContent-Type: text/html; charset=utf-8\r\nLocation: ?m=home&c=home&a=home\r\n\r\n"
        );
    }

    #[test]
    fn redirect_with_cookie_emits_set_cookie_line_before_the_blank_line() {
        let resp = AppResponse::redirect("/x", Some("mshop=abc; Path=/; HttpOnly".into()));
        assert_eq!(
            resp.to_cgi_output(),
            "Status: 302\r\nContent-Type: text/html; charset=utf-8\r\nLocation: /x\r\nSet-Cookie: mshop=abc; Path=/; HttpOnly\r\n\r\n"
        );
    }
}
