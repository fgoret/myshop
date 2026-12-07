//! The `app` HTML binary's request type — the CGI request as Apache
//! delivers it, plus the parsed `m`/`c`/`a` route params and the OnDisk
//! session loaded from the `mshop` cookie.
//!
//! Copied from spider7's `crates/app/src/framework/request.rs`
//! (myshop-port ticket 05), re-prefixed: the `mshop` / `mshop_lang`
//! cookies, the `MYSHOP_SESSIONS_DIR` env, the
//! `/opt/www/myshop/sessions` default dir.
//! [`AppRequest::from_env`] is a
//! **pure** parse of the CGI environment + body: no site resolution, no
//! database. It reads `HTTP_HOST` (the site key), the `QUERY_STRING`, the
//! POST body (form-encoded, or `multipart/form-data` carrying file parts —
//! bank 17's title-deed picture upload, read from stdin by the caller and
//! passed in), and
//! the `mshop` cookie; it loads the session via [`SessionStore`] (OnDisk)
//! **only** when a cookie is present — an absent cookie means no filesystem
//! read. `m`/`c`/`a` take the `"home"` default when absent **or empty**
//! (api parity, ticket 08): a bare request routes to the home module, and
//! only a present-but-unknown value (e.g. `m=garbage`) is a 404.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use common::framework::language::Language;
use common::framework::part::Part;
use common::framework::session::{Session, SessionStore, SessionStrategy};
use common::uri;

/// The session cookie name (the map-locked value; the on-disk filename uses a
/// different internal prefix — the cookie value is just the bare session id).
const COOKIE_NAME: &str = "mshop";

/// The language cookie name (ticket 13): the value is the two-letter
/// language code in lowercase (`en` / `th`); an absent or unrecognized value
/// yields [`Language::En`] (the default).
const LANG_COOKIE_NAME: &str = "mshop_lang";

/// The default OnDisk sessions directory; overridden by `MYSHOP_SESSIONS_DIR`.
const DEFAULT_SESSIONS_DIR: &str = "/opt/www/myshop/sessions";

/// The env var that overrides the OnDisk sessions directory.
pub const SESSIONS_DIR_ENV: &str = "MYSHOP_SESSIONS_DIR";

/// The env var that overrides the media root (product-media ticket 02);
/// the default is `$HOME/myshop/media`, resolved from the `HOME` env.
pub const MEDIA_DIR_ENV: &str = "MYSHOP_MEDIA_DIR";

/// A full request parsed from the CGI environment + body.
///
/// `module`/`controller`/`action` mirror the `m`/`c`/`a` query params and
/// carry the `"home"` default when a param is absent or empty (api parity,
/// ticket 08); a present-but-unknown value stays as-is and 404s at the
/// router. `session` is `Some` only when a `mshop` cookie was present and its
/// OnDisk file read back.
#[derive(Debug, Clone)]
pub struct AppRequest {
    /// The request host, from `HTTP_HOST`; the key for
    /// `MyshopSite::for_name` (coreutils resolves the site's schema from it).
    /// The schema consumers land in tickets 09–11; the bin-target
    /// dead-code lint is allowed until then.
    #[allow(dead_code)]
    pub site_name: String,
    /// From param `m`; `"home"` when absent or empty (the routing dispatch
    /// key).
    pub module: Option<String>,
    /// From param `c`; `"home"` when absent or empty. Under `m=home` every
    /// `c` falls through to the home controller; under `m=shop` / `m=office`
    /// the module dispatches on it (spec §3.1–3.2). The shop/office
    /// dispatch lands in tickets 09 / 12; the bin-target dead-code lint is
    /// allowed until then.
    #[allow(dead_code)]
    pub controller: Option<String>,
    /// From param `a`; `"home"` when absent or empty (the home
    /// controller's dispatch key).
    pub action: Option<String>,
    /// The loaded OnDisk session, if the `mshop` cookie named one that exists.
    pub session: Option<Session>,
    /// The request's [`Language`], parsed from the `mshop_lang` cookie (ticket
    /// 13): `th` → [`Language::Th`], otherwise (absent / `en` / any other
    /// value) → [`Language::En`]. A cookie, not session state, so the choice
    /// works on the pre-login sign-in screen.
    pub lang: Language,
    /// The `HTTP_REFERER` header, if Apache delivered one — `switch_lang`
    /// redirects back to it (falling back to the bare home link when absent).
    pub referer: Option<String>,
    /// The OnDisk sessions directory (`MYSHOP_SESSIONS_DIR` or the default);
    /// carried so [`AppRequest::store`] can build a store to save/delete.
    pub sessions_dir: String,
    /// The media root (product-media spec §2.2) — the directory holding one
    /// subdirectory per store slug with the product picture files: the
    /// `MYSHOP_MEDIA_DIR` override when set, else `$HOME/myshop/media` from
    /// the `HOME` env, else `None` (unresolvable — no second hardcoded
    /// fallback, no crash; uploads are rejected and the media route serves
    /// generated pictures only). Consumed by the office picture upload
    /// (product-media ticket 03 — the office controller's validation + the
    /// `create` / `update` write paths) and the media route's disk-first leg
    /// (product-media ticket 04 — `shop_controller`'s `c=media` route).
    pub media_root: Option<String>,
    /// `true` when Apache delivered htmx's `HX-Request: true` XHR marker as
    /// `HTTP_HX_REQUEST` (compared case-insensitively; htmx sends
    /// lowercase) — the request wants an htmx-shaped response (ADR-0008):
    /// fragments for in-place swaps, `200 + Set-Cookie + HX-Redirect` for
    /// navigations. Absent or any other value → `false` (the classic wire).
    pub hx_request: bool,
    /// All decoded request params (query + body merged, body wins on
    /// conflict; first occurrence wins within each source; empty values
    /// dropped). `m`/`c`/`a` live here too; the module screens read their
    /// form fields from this map.
    pub params: HashMap<String, String>,
    /// The multipart body's **file** parts, keyed by the part's form
    /// `name`, first part winning on a duplicate name. Empty for
    /// form-encoded bodies and GETs (the text parts of a multipart body
    /// merge into [`params`] under the same rules). Copied wholesale from
    /// spider7 (bank 17's title-deed upload was its consumer); the office
    /// product form's `picture` upload (product-media ticket 03) reads it
    /// through the office controller's `save_product`.
    pub files: HashMap<String, Part>,
}

impl AppRequest {
    /// Build an [`AppRequest`] from the CGI environment + body.
    ///
    /// `vars` is any iterable of `(key, value)` pairs — `std::env::vars()` in
    /// production, a controlled iterator in tests. `body` is the raw request
    /// body (the caller reads it from stdin; empty for a GET) — a `&str`
    /// (form-encoded test bodies) or raw bytes (a `multipart/form-data`
    /// body's file parts may carry non-UTF-8 bytes). For a form-encoded body
    /// the query string and body are parsed with the same form-decoding rules
    /// ([`parse_query`]). For a `multipart/form-data` body (`CONTENT_TYPE`
    /// carrying a `boundary` param) the text parts merge into [`params`]
    /// under the same rules and the file parts land in
    /// [`files`](Self::files) (bank 17 — the title-deed picture upload; the
    /// ported `common::framework::request::scan_multipart` scanner). The
    /// merged params carry `m`/`c`/`a`.
    pub fn from_env<I, B>(vars: I, body: B) -> Self
    where
        I: IntoIterator<Item = (String, String)>,
        B: AsRef<[u8]>,
    {
        let body = body.as_ref();
        let map: HashMap<String, String> = vars.into_iter().collect();
        let get = |k: &str| -> Option<String> { map.get(k).filter(|s| !s.is_empty()).cloned() };

        let site_name = get("HTTP_HOST").unwrap_or_default();
        let query = get("QUERY_STRING").unwrap_or_default();
        let cookie_header = get("HTTP_COOKIE");
        let sessions_dir =
            get(SESSIONS_DIR_ENV).unwrap_or_else(|| DEFAULT_SESSIONS_DIR.to_string());
        // The media root (product-media ticket 02, spec §2.2): the
        // `MYSHOP_MEDIA_DIR` override when set; else `$HOME/myshop/media`
        // from the `HOME` env; else `None` (unresolvable — no second
        // hardcoded fallback, no crash). An empty value reads as absent
        // (the `get` rule), so `MYSHOP_MEDIA_DIR=` falls through to `HOME`.
        let media_root = get(MEDIA_DIR_ENV).or_else(|| {
            get("HOME").map(|home| {
                Path::new(&home)
                    .join("myshop")
                    .join("media")
                    .to_string_lossy()
                    .into_owned()
            })
        });
        // htmx sets `HX-Request: true` on its XHRs; Apache passes it through
        // as `HTTP_HX_REQUEST` (standard CGI env naming, same mechanism as
        // `HTTP_HOST`). Value comparison is case-insensitive; any value
        // other than "true" is a classic request.
        let hx_request = get("HTTP_HX_REQUEST").is_some_and(|v| v.eq_ignore_ascii_case("true"));

        // No cookie → no session load: an absent id means no filesystem read.
        let session_id = cookie_header.as_deref().and_then(extract_mshop_cookie);
        let session = if let Some(id) = &session_id {
            let store = SessionStore::with_dir(SessionStrategy::OnDisk, sessions_dir.clone());
            store.read(id)
        } else {
            None
        };

        // The `mshop_lang` cookie → the request's [`Language`] (ticket 13):
        // `th` → `Th`, everything else (absent / `en` / unrecognized) → `En`.
        // The value is matched case-insensitively so a capitalized cookie
        // still reads; `Language::find` is the source's code lookup.
        let lang = cookie_header
            .as_deref()
            .and_then(extract_lang_cookie)
            .map(|v| Language::find(v.trim().to_uppercase().as_str()))
            .unwrap_or(Language::En);
        // `HTTP_REFERER`, if Apache delivered one — `switch_lang` bounces back
        // to it (falling back to the bare home link when absent).
        let referer = get("HTTP_REFERER");

        // Merge the query params with the body params; on a key conflict the
        // body (the POST form) wins. A `multipart/form-data` body is
        // scanned for its text / file parts (bank 17); a form-encoded body
        // (or no `CONTENT_TYPE`) keeps the [`parse_query`] path with no
        // file parts.
        let (body_params, files) = match multipart_boundary(&get("CONTENT_TYPE")) {
            Some(boundary) => {
                let parsed = common::framework::request::scan_multipart(&boundary, body);
                let mut bp: HashMap<String, String> = HashMap::new();
                for (k, values) in parsed.fields() {
                    // The form-encoded rules: the first occurrence wins;
                    // an empty value is dropped.
                    if let Some(v) = values.first().filter(|s| !s.is_empty()) {
                        bp.insert(k.clone(), v.clone());
                    }
                }
                let mut fs: HashMap<String, Part> = HashMap::new();
                for (k, part) in parsed.uploads() {
                    fs.entry(k.clone()).or_insert_with(|| part.clone());
                }
                (bp, fs)
            }
            None => (parse_query(&String::from_utf8_lossy(body)), HashMap::new()),
        };
        let mut params = parse_query(&query);
        for (k, v) in body_params {
            params.insert(k, v);
        }

        // Home defaulting, api-parity (ticket 08): absent **or empty**
        // `m`/`c`/`a` take `"home"` — `parse_query` drops empty values, so
        // both cases read as absent here. A present-but-unknown value (e.g.
        // `m=garbage`) stays as-is and 404s at the router.
        AppRequest {
            site_name,
            module: params.get("m").cloned().or(Some("home".to_string())),
            controller: params.get("c").cloned().or(Some("home".to_string())),
            action: params.get("a").cloned().or(Some("home".to_string())),
            session,
            lang,
            referer,
            sessions_dir,
            media_root,
            hx_request,
            params,
            files,
        }
    }

    /// The OnDisk [`SessionStore`] for this request's sessions directory —
    /// the handle `do_login` / `do_logout` use to save/delete sessions.
    pub fn store(&self) -> SessionStore {
        SessionStore::with_dir(SessionStrategy::OnDisk, self.sessions_dir.clone())
    }
}

/// Resolve a `storefront_media` row's `storage_key` to its picture file
/// under the media root (product-media ticket 02, spec §2.1). The key is
/// `media/<slug>/<file>` — the leading `media/` segment plus exactly two
/// remaining non-empty segments, no separators inside them (both the
/// census's `media/<slug>/product-NN.png` and the office's
/// `media/<slug>/office-<id>.png` shapes) — and the file is
/// `<root>/<slug>/<file>`. A key that is not `media/<slug>/<file>`-shaped
/// returns `None`; callers degrade to the generated placeholder. Consumed
/// by the office picture upload (product-media ticket 03 — the office
/// `products` write paths) and the media route's disk-first leg (product-media
/// ticket 04 — `shop_controller`'s `c=media` route).
pub fn media_file_path(root: &str, storage_key: &str) -> Option<PathBuf> {
    let mut segments = storage_key.split('/');
    if segments.next()? != "media" {
        return None;
    }
    let slug = segments.next()?;
    let file = segments.next()?;
    if slug.is_empty() || file.is_empty() || segments.next().is_some() {
        return None;
    }
    Some(Path::new(root).join(slug).join(file))
}

/// Extract the `mshop` cookie value from an `HTTP_COOKIE` header string.
///
/// Splits on `;`, then the first `=` in each part; returns the first non-empty
/// value keyed `mshop`. `None` when the cookie is absent or empty.
fn extract_mshop_cookie(cookie_header: &str) -> Option<String> {
    extract_cookie(cookie_header, COOKIE_NAME)
}

/// Extract the `mshop_lang` cookie value from an `HTTP_COOKIE` header string
/// (ticket 13); the same split-and-match as the session cookie, keyed
/// `mshop_lang`.
fn extract_lang_cookie(cookie_header: &str) -> Option<String> {
    extract_cookie(cookie_header, LANG_COOKIE_NAME)
}

/// Shared cookie-value extractor: find the first non-empty value for `name`
/// in an `HTTP_COOKIE` header. Splits on `;`, then the first `=` in each part.
fn extract_cookie(cookie_header: &str, name: &str) -> Option<String> {
    for part in cookie_header.split(';') {
        let part = part.trim();
        let Some((key, value)) = part.split_once('=') else {
            continue;
        };
        let key = key.trim();
        let value = value.trim();
        if key == name && !value.is_empty() {
            return Some(value.to_string());
        }
    }
    None
}

/// The `multipart/form-data` boundary param, when `content_type` is a
/// `multipart/form-data` media type carrying a non-empty `boundary` — the
/// bank 17 multipart arm's gate. The media-type match is
/// case-insensitive (Apache delivers the browser's
/// `multipart/form-data; boundary=…` verbatim, but the comparison is
/// normalized so a capitalized value still parses); a quoted boundary
/// (`boundary="X"`) has its quotes stripped. `None` otherwise (the
/// form-encoded / absent-`CONTENT_TYPE` arms).
fn multipart_boundary(content_type: &Option<String>) -> Option<String> {
    let ct = content_type.as_ref()?;
    let mut boundary: Option<String> = None;
    for (i, param) in ct.split(';').enumerate() {
        let param = param.trim();
        if i == 0 {
            // The media type: `multipart/form-data` (case-insensitive).
            if !param.eq_ignore_ascii_case("multipart/form-data") {
                return None;
            }
            continue;
        }
        let Some((key, value)) = param.split_once('=') else {
            continue;
        };
        if key.trim().eq_ignore_ascii_case("boundary") {
            let value = value.trim().trim_matches('"').to_string();
            if !value.is_empty() {
                boundary = Some(value);
            }
        }
    }
    boundary
}

/// Parse a raw form string (a `QUERY_STRING` or an `application/x-
/// www-form-urlencoded` body) into its decoded params. Splits on `&` then the
/// first `=` (a keyless pair is dropped); the first occurrence wins; keys
/// **and** values are percent-decoded via [`common::uri::decode`]
/// (`+`→space) — the key decode mirrors the value decode (ticket 24: browsers
/// percent-encode urlencoded field *names* carrying brackets, so
/// `user%5Bfull_name%5D` lands under the literal-bracket key the bank
/// controllers look up; flat keys decode to themselves, so nothing regresses);
/// an empty value is dropped so absent and empty params are indistinguishable.
fn parse_query(query: &str) -> HashMap<String, String> {
    let mut out = HashMap::new();
    for pair in query.split('&') {
        let Some((k, v)) = pair.split_once('=') else {
            continue;
        };
        let decoded_key = uri::decode(k);
        let decoded = uri::decode(v);
        if !decoded.is_empty() {
            out.entry(decoded_key).or_insert(decoded);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vars(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    // `parse_query` — the form-decode the `api` crate's `parse_query` pins.

    #[test]
    fn parse_query_first_occurrence_wins_for_duplicate_keys() {
        let p = parse_query("m=home&m=st");
        assert_eq!(p.get("m").map(String::as_str), Some("home"));
    }

    #[test]
    fn parse_query_drops_empty_values_and_keyless_pairs() {
        let p = parse_query("m=home&id=&naked&c=home");
        assert_eq!(p.get("m").map(String::as_str), Some("home"));
        assert_eq!(p.get("c").map(String::as_str), Some("home"));
        assert!(!p.contains_key("id"));
        assert!(!p.contains_key("naked"));
    }

    #[test]
    fn parse_query_decodes_plus_and_percent_escapes() {
        // `+` -> space, `%26` -> `&` (via `common::uri::decode`).
        let p = parse_query("msg=a+b%26c");
        assert_eq!(p.get("msg").map(String::as_str), Some("a b&c"));
    }

    #[test]
    fn parse_query_decodes_percent_escaped_keys_like_the_values() {
        // Browsers percent-encode urlencoded field *names* carrying
        // brackets (`user[full_name]` → `user%5Bfull_name%5D`); the key
        // gets the same decode as the value, so the pair lands under
        // the literal-bracket key the controllers look up.
        let p = parse_query("user%5Bfull_name%5D=Home+Only+RENAMED");
        assert_eq!(
            p.get("user[full_name]").map(String::as_str),
            Some("Home Only RENAMED")
        );
        assert!(!p.contains_key("user%5Bfull_name%5D"));
    }

    // `extract_mshop_cookie` — the `mshop` cookie from an `HTTP_COOKIE` header.

    #[test]
    fn extract_mshop_cookie_reads_value_among_other_cookies() {
        assert_eq!(
            extract_mshop_cookie("other=x; mshop=AbC123; y=2"),
            Some("AbC123".to_string())
        );
    }

    #[test]
    fn extract_mshop_cookie_trims_whitespace_around_pairs() {
        assert_eq!(
            extract_mshop_cookie(" a =1 ;  mshop = abc ;"),
            Some("abc".to_string())
        );
    }

    #[test]
    fn extract_mshop_cookie_none_when_absent_or_empty() {
        assert_eq!(extract_mshop_cookie("other=x"), None);
        assert_eq!(extract_mshop_cookie("mshop="), None);
        assert_eq!(extract_mshop_cookie(""), None);
    }

    // `extract_lang_cookie` — the `mshop_lang` cookie from an `HTTP_COOKIE`
    // header (ticket 13), the same split-and-match as the session cookie.

    #[test]
    fn extract_lang_cookie_reads_value_among_other_cookies() {
        assert_eq!(
            extract_lang_cookie("mshop=AbC123; mshop_lang=th; y=2"),
            Some("th".to_string())
        );
        assert_eq!(
            extract_lang_cookie("mshop_lang=en; other=x"),
            Some("en".to_string())
        );
    }

    #[test]
    fn extract_lang_cookie_none_when_absent_or_empty() {
        assert_eq!(extract_lang_cookie("mshop=AbC123"), None);
        assert_eq!(extract_lang_cookie("mshop_lang="), None);
        assert_eq!(extract_lang_cookie(""), None);
    }

    // `AppRequest::from_env` — the pure CGI parse.

    #[test]
    fn from_env_parses_m_c_a_present_or_absent() {
        let req = AppRequest::from_env(vars(&[("QUERY_STRING", "m=home&c=home&a=stub")]), "");
        assert_eq!(req.module.as_deref(), Some("home"));
        assert_eq!(req.controller.as_deref(), Some("home"));
        assert_eq!(req.action.as_deref(), Some("stub"));
    }

    #[test]
    fn from_env_absent_query_defaults_route_params_to_home() {
        // Api parity (ticket 08): a bare request has no `m`/`c`/`a`, so all
        // three take the `"home"` default — the router's home arm matches
        // them.
        let req = AppRequest::from_env(vars(&[]), "");
        assert_eq!(req.module.as_deref(), Some("home"));
        assert_eq!(req.controller.as_deref(), Some("home"));
        assert_eq!(req.action.as_deref(), Some("home"));
    }

    #[test]
    fn from_env_empty_params_take_the_home_defaults_too() {
        // `parse_query` drops empty values, so `m=` is indistinguishable from
        // absent — both take the `"home"` default (mirrors api's
        // `from_env_empty_param_values_take_the_defaults_too`).
        let req = AppRequest::from_env(vars(&[("QUERY_STRING", "m=&c=&a=")]), "");
        assert_eq!(req.module.as_deref(), Some("home"));
        assert_eq!(req.controller.as_deref(), Some("home"));
        assert_eq!(req.action.as_deref(), Some("home"));
    }

    #[test]
    fn from_env_body_params_merge_with_body_winning_on_conflict() {
        let req = AppRequest::from_env(
            vars(&[("QUERY_STRING", "m=home&user=a")]),
            "user=b&password=pw",
        );
        // Query keeps `m`; the body's `user=b` overrides the query's `user=a`;
        // the body adds `password`.
        assert_eq!(req.params.get("m").map(String::as_str), Some("home"));
        assert_eq!(req.params.get("user").map(String::as_str), Some("b"));
        assert_eq!(req.params.get("password").map(String::as_str), Some("pw"));
    }

    #[test]
    fn from_env_no_cookie_leaves_session_none_and_default_dir() {
        let req = AppRequest::from_env(vars(&[("HTTP_HOST", "myshop")]), "");
        assert!(req.session.is_none());
        assert_eq!(req.site_name, "myshop");
        assert_eq!(req.sessions_dir, DEFAULT_SESSIONS_DIR);
    }

    #[test]
    fn from_env_sessions_dir_env_overrides_default() {
        let req = AppRequest::from_env(vars(&[(SESSIONS_DIR_ENV, "/tmp/elsewhere")]), "");
        assert_eq!(req.sessions_dir, "/tmp/elsewhere");
    }

    #[test]
    fn from_env_hx_request_true_when_http_hx_request_is_true() {
        // htmx sets `HX-Request: true` on its XHRs; Apache delivers it as
        // `HTTP_HX_REQUEST` (the same mechanism as `HTTP_HOST`). ADR-0008:
        // these requests get htmx-shaped responses.
        let req = AppRequest::from_env(vars(&[("HTTP_HX_REQUEST", "true")]), "");
        assert!(req.hx_request, "HTTP_HX_REQUEST=true must set hx_request");
        // The comparison is case-insensitive (htmx sends lowercase).
        let upper = AppRequest::from_env(vars(&[("HTTP_HX_REQUEST", "TRUE")]), "");
        assert!(
            upper.hx_request,
            "case variants of true must set hx_request"
        );
    }

    #[test]
    fn from_env_hx_request_false_when_absent_or_not_true() {
        let absent = AppRequest::from_env(vars(&[]), "");
        assert!(!absent.hx_request, "absent HTTP_HX_REQUEST must be false");
        let other = AppRequest::from_env(vars(&[("HTTP_HX_REQUEST", "false")]), "");
        assert!(!other.hx_request, "any value other than true must be false");
    }

    // `mshop_lang` cookie → `AppRequest.lang` (ticket 13): `th` → `Th`,
    // absent / `en` / unrecognized → `En`; the value is case-insensitive.

    #[test]
    fn from_env_parses_mshop_lang_th_cookie_to_th() {
        let req = AppRequest::from_env(vars(&[("HTTP_COOKIE", "mshop_lang=th")]), "");
        assert_eq!(req.lang, Language::Th, "th cookie must yield Language::Th");
    }

    #[test]
    fn from_env_defaults_lang_to_en_when_absent() {
        let req = AppRequest::from_env(vars(&[]), "");
        assert_eq!(req.lang, Language::En, "absent cookie must default to En");
    }

    #[test]
    fn from_env_lang_en_value_yields_en() {
        let req = AppRequest::from_env(vars(&[("HTTP_COOKIE", "mshop_lang=en")]), "");
        assert_eq!(req.lang, Language::En);
    }

    #[test]
    fn from_env_lang_unrecognized_value_yields_en() {
        let req = AppRequest::from_env(vars(&[("HTTP_COOKIE", "mshop_lang=fr")]), "");
        assert_eq!(req.lang, Language::En, "anything but th must yield En");
    }

    #[test]
    fn from_env_lang_cookie_is_case_insensitive() {
        // A capitalized cookie value still reads as the language.
        let req = AppRequest::from_env(vars(&[("HTTP_COOKIE", "mshop_lang=TH")]), "");
        assert_eq!(req.lang, Language::Th);
    }

    #[test]
    fn from_env_lang_cookie_is_isolated_from_the_session_cookie() {
        // Two cookies on the same header: the lang comes from `mshop_lang`, the
        // (absent-on-disk) session id from `mshop` — the names don't collide.
        let req = AppRequest::from_env(vars(&[("HTTP_COOKIE", "mshop=abc; mshop_lang=th")]), "");
        assert_eq!(req.lang, Language::Th);
    }

    // `HTTP_REFERER` → `AppRequest.referer` (ticket 13's switch_lang bounce
    // target): carried verbatim when present, `None` when Apache omits it.

    #[test]
    fn from_env_reads_http_referer_when_present() {
        let req = AppRequest::from_env(
            vars(&[(
                "HTTP_REFERER",
                "http://marina6/myshop/myshop.cgi?m=home&c=home&a=login",
            )]),
            "",
        );
        assert_eq!(
            req.referer.as_deref(),
            Some("http://marina6/myshop/myshop.cgi?m=home&c=home&a=login")
        );
    }

    #[test]
    fn from_env_referer_none_when_absent() {
        let req = AppRequest::from_env(vars(&[]), "");
        assert!(req.referer.is_none(), "absent HTTP_REFERER must be None");
    }

    // `media_root` resolution (product-media ticket 02): the
    // `MYSHOP_MEDIA_DIR` override wins; else `$HOME/myshop/media` from
    // `HOME`; else unresolvable (`None`) — no second hardcoded fallback.
    // Driven by the controlled env iterator (no real-env mutation).

    #[test]
    fn from_env_media_root_prefers_the_env_override() {
        // The override wins even when `HOME` is present.
        let req = AppRequest::from_env(
            vars(&[(MEDIA_DIR_ENV, "/srv/myshop-media"), ("HOME", "/home/fg")]),
            "",
        );
        assert_eq!(req.media_root.as_deref(), Some("/srv/myshop-media"));
    }

    #[test]
    fn from_env_media_root_defaults_to_home_myshop_media() {
        let req = AppRequest::from_env(vars(&[("HOME", "/home/fg")]), "");
        assert_eq!(req.media_root.as_deref(), Some("/home/fg/myshop/media"));
    }

    #[test]
    fn from_env_media_root_none_when_env_and_home_absent() {
        let req = AppRequest::from_env(vars(&[]), "");
        assert!(
            req.media_root.is_none(),
            "no override and no HOME must leave the media root unresolvable"
        );
    }

    // `media_file_path` (product-media ticket 02, spec §2.1): the
    // `storage_key` `media/<slug>/<file>` resolves to `<root>/<slug>/<file>`;
    // a malformed key returns `None` (the callers degrade to the generated
    // placeholder).

    #[test]
    fn media_file_path_joins_the_slug_and_file_under_the_root() {
        // Both census shapes pin: the census's `media/<slug>/product-NN.png`
        // and the office's `media/<slug>/office-<id>.png`.
        assert_eq!(
            media_file_path("/srv/myshop-media", "media/altura/product-05.png"),
            Some(PathBuf::from("/srv/myshop-media/altura/product-05.png"))
        );
        assert_eq!(
            media_file_path("/srv/myshop-media", "media/altura/office-234.png"),
            Some(PathBuf::from("/srv/myshop-media/altura/office-234.png"))
        );
    }

    #[test]
    fn media_file_path_none_for_malformed_keys() {
        // No `media/` prefix, an extra segment, an empty segment, an empty
        // key: all unresolvable → the placeholder degradation.
        assert_eq!(media_file_path("/srv/myshop-media", "product-05.png"), None);
        assert_eq!(
            media_file_path("/srv/myshop-media", "media/altura/sub/x.png"),
            None
        );
        assert_eq!(media_file_path("/srv/myshop-media", "media//x.png"), None);
        assert_eq!(media_file_path("/srv/myshop-media", ""), None);
    }

    // `from_env`'s `multipart/form-data` body (bank 17): the fields merge
    // into `params` under the form-encoded rules (empty values dropped,
    // first occurrence wins) and the file parts land in `files`.

    /// A minimal multipart body: two text fields (one empty), one file.
    fn multipart_body(boundary: &str) -> String {
        format!(
            "--{boundary}\r\n\
             Content-Disposition: form-data; name=\"title_deed[province]\"\r\n\
             \r\n\
             Phuket\r\n\
             --{boundary}\r\n\
             Content-Disposition: form-data; name=\"title_deed[area]\"\r\n\
             \r\n\
             \r\n\
             --{boundary}\r\n\
             Content-Disposition: form-data; name=\"title_deed[picture]\"; filename=\"td.jpg\"\r\n\
             Content-Type: image/jpeg\r\n\
             \r\n\
             JPEG-BYTES\r\n\
             --{boundary}--\r\n"
        )
    }

    #[test]
    fn from_env_multipart_merges_fields_and_collects_the_file_parts() {
        let vars = vars(&[
            ("CONTENT_TYPE", "multipart/form-data; boundary=B"),
            ("QUERY_STRING", "m=bank&c=title_deeds&a=update&id=1"),
        ]);
        let body = multipart_body("B");
        let req = AppRequest::from_env(vars, body.as_bytes());
        assert_eq!(
            req.params.get("title_deed[province]").map(String::as_str),
            Some("Phuket")
        );
        assert!(
            !req.params.contains_key("title_deed[area]"),
            "the empty text part is dropped (the form-encoded rule)"
        );
        // The route params merge in too (query wins nothing here; the
        // body's fields are the form's).
        assert_eq!(req.params.get("c").map(String::as_str), Some("title_deeds"));
        let file = req
            .files
            .get("title_deed[picture]")
            .expect("the file part under its form name");
        assert_eq!(file.file_name(), "td.jpg");
        assert_eq!(file.content(), b"JPEG-BYTES");
        assert_eq!(file.content_type(), common::misc::ContentType::Jpeg);
    }

    #[test]
    fn from_env_multipart_first_occurrence_wins_for_duplicate_keys() {
        let boundary = "B";
        let dup = format!(
            "--{boundary}\r\n\
             Content-Disposition: form-data; name=\"title_deed[province]\"\r\n\
             \r\n\
             first\r\n\
             --{boundary}\r\n\
             Content-Disposition: form-data; name=\"title_deed[province]\"\r\n\
             \r\n\
             second\r\n\
             --{boundary}--\r\n"
        );
        let vars = vars(&[("CONTENT_TYPE", "multipart/form-data; boundary=B")]);
        let req = AppRequest::from_env(vars, dup.as_bytes());
        assert_eq!(
            req.params.get("title_deed[province]").map(String::as_str),
            Some("first")
        );
    }

    #[test]
    fn from_env_multipart_body_wins_over_the_query_on_key_conflict() {
        let vars = vars(&[
            ("CONTENT_TYPE", "multipart/form-data; boundary=B"),
            (
                "QUERY_STRING",
                "m=bank&c=title_deeds&a=update&title_deed[owner]=query-owner",
            ),
        ]);
        let owner_part = "--B\r\n\
                         Content-Disposition: form-data; name=\"title_deed[owner]\"\r\n\
                         \r\n\
                         body-owner\r\n\
                         --B--\r\n";
        let req = AppRequest::from_env(vars, owner_part.as_bytes());
        assert_eq!(
            req.params.get("title_deed[owner]").map(String::as_str),
            Some("body-owner"),
            "the body (the POST form) wins on conflict"
        );
    }

    #[test]
    fn from_env_multipart_boundary_param_is_case_and_quote_tolerant() {
        let vars = vars(&[("CONTENT_TYPE", "Multipart/Form-Data; boundary=\"Q\"")]);
        let part = "--Q\r\n\
                   Content-Disposition: form-data; name=\"k\"\r\n\
                   \r\n\
                   v\r\n\
                   --Q--\r\n";
        let req = AppRequest::from_env(vars, part.as_bytes());
        assert_eq!(
            req.params.get("k").map(String::as_str),
            Some("v"),
            "the media type match is case-insensitive; the quoted boundary is stripped"
        );
    }

    #[test]
    fn from_env_form_encoded_body_leaves_files_empty() {
        let vars = vars(&[("CONTENT_TYPE", "application/x-www-form-urlencoded")]);
        let req = AppRequest::from_env(vars, b"user=b&password=pw");
        assert_eq!(req.params.get("user").map(String::as_str), Some("b"));
        assert!(req.files.is_empty(), "no file parts on a form-encoded body");
    }

    #[test]
    fn from_env_loads_on_disk_session_for_a_present_cookie() {
        // Create + save a session in a temp dir, then drive `from_env` with a
        // matching `mshop` cookie: the request must carry the loaded session.
        let dir = std::env::temp_dir().join(format!("myshop_app_req_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let user = common::misc::logged_in::User {
            employee_number: "E001".into(),
            full_name: "Test User".into(),
            access_level_code: "1".into(),
            accessible_modules: vec!["Marina".into()],
            external_employee: false,
        };
        let store = SessionStore::with_dir(SessionStrategy::OnDisk, dir.to_str().unwrap());
        let mut s = store.create(&user);
        let id = s.session_id().to_string();
        s.save(&store);
        let path = store.session_file_name(&id);
        let cookie = format!("mshop={id}");

        let req = AppRequest::from_env(
            vars(&[
                (SESSIONS_DIR_ENV, dir.to_str().unwrap()),
                ("HTTP_COOKIE", cookie.as_str()),
            ]),
            "",
        );
        assert!(
            req.session.is_some(),
            "cookie should load the OnDisk session"
        );
        assert_eq!(req.session.as_ref().unwrap().user_name(), "Test User");
        let _ = std::fs::remove_file(&path);
    }
}
