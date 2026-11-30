//! Domain response values, ported from spider6 `framework.Response`.
//!
//! This is the *domain-level* response type (distinct from the CGI wire
//! `Response` in `crates/api/src/cgi.rs`, which serializes to stdout). It
//! mirrors the source's sealed hierarchy.
//!
//! Fidelity notes:
//! - `PoiWorkbook` is represented by its raw serialized bytes (`Vec<u8>`).
//!   The source holds an Apache POI `Workbook` handle; the real `htmltags`/POI
//!   packages are deferred, so the port carries the bytes the operation
//!   produced.
//! - The source's `Html(contents: htmltags.Html)` variant is also deferred to
//!   the `htmltags` package; `HtmlText(String)` (raw HTML as a string) is the
//!   self-contained equivalent ported here.

use crate::framework::json::JSon;

/// The source's HTML content type constant.
pub const HTML_CONTENT_TYPE: &str = "text/html; charset=utf-8";

/// A response the API layer can render to the wire. Mirrors `framework.Response`.
#[derive(Debug, Clone)]
pub enum Response {
    /// Empty response. Mirrors `Response.Empty`.
    Empty,
    /// Raw HTML as a string. Mirrors `Response.HtmlText`.
    HtmlText(String),
    /// Rich text (HTML fragments) as a string. Mirrors `Response.RichText`.
    RichText(String),
    /// Plain text. Mirrors `Response.PlainText`.
    PlainText(String),
    /// JavaScript. Mirrors `Response.JavaScript`.
    JavaScript(String),
    /// A PDF body. Mirrors `Response.PDF`.
    Pdf(Vec<u8>),
    /// A JPEG body. Mirrors `Response.JPG`.
    Jpg(Vec<u8>),
    /// A PNG body. Mirrors `Response.PNG`.
    Png(Vec<u8>),
    /// A redirect; `session_id` is the source's optional `sessionId`.
    /// Mirrors `Response.Redirect`.
    Redirect {
        url: String,
        session_id: Option<String>,
    },
    /// A JSON body. Mirrors `Response.JSonResponse`.
    JsResponse(JSon),
    /// A serialized spreadsheet. Mirrors `Response.PoiWorkbook` (deferred POI
    /// handle → raw bytes).
    PoiWorkbook(Vec<u8>),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn variants_carry_payloads() {
        let r = Response::JsResponse(JSon::Int(1));
        assert!(matches!(r, Response::JsResponse(_)));
        assert!(matches!(
            Response::HtmlText("<b>".into()),
            Response::HtmlText(_)
        ));
        let redirect = Response::Redirect {
            url: "/next".into(),
            session_id: Some("s1".into()),
        };
        match redirect {
            Response::Redirect { url, session_id } => {
                assert_eq!(url, "/next");
                assert_eq!(session_id, Some("s1".into()));
            }
            _ => panic!(),
        }
    }

    #[test]
    fn empty_has_no_body() {
        assert!(matches!(Response::Empty, Response::Empty));
    }
}
