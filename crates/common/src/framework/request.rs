//! HTTP request model + parameter scanners, ported from spider6
//! `framework.Request`.
//!
//! This is the *domain-level* request (distinct from the CGI wire plumbing in
//! `crates/api/src/cgi.rs`). It mirrors the source's `object Request` scanners
//! (`scanGet` / `scanJSon` / `scanPost` / `scanMultiPart`) and the abstract
//! `Request` class, which implements `ParamsBag` over its query/form fields.
//!
//! Fidelity notes:
//! - String splitting mirrors Java/Scala semantics: split on every
//!   occurrence, keeping empty internal segments but dropping *trailing* empty
//!   ones. A trailing `"&"` in a query string therefore does not yield an
//!   empty key.
//! - `scanGet` reverses the pair list and prepends, which yields the original
//!   occurrence order; `scanPost` processes in order and prepends (the source's
//!   actual behaviour — the two scanners are asymmetric).

use indexmap::IndexMap;

use crate::framework::json::JSon;
use crate::framework::params_bag::ParamsBag;
use crate::framework::part::{find_slice, Part};
use crate::framework::stuff;
use crate::misc::b64;
use crate::misc::ip_address::IPAddress;
use crate::misc::uri;

/// The request method. Mirrors `Request.Method`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    Get,
    Post,
    Put,
    Patch,
    Delete,
}

impl Method {
    /// Parse a method string, case-insensitively; unknown → `Get`. Mirrors the
    /// API layer's uppercasing convention.
    pub fn parse(s: &str) -> Method {
        match s.to_uppercase().as_str() {
            "POST" => Method::Post,
            "PUT" => Method::Put,
            "PATCH" => Method::Patch,
            "DELETE" => Method::Delete,
            _ => Method::Get,
        }
    }
}

/// Parsed request parameters. Mirrors `Request.Parameters`.
#[derive(Debug, Clone, Default)]
pub struct Parameters {
    fields: IndexMap<String, Vec<String>>,
    uploads: IndexMap<String, Part>,
    json: JSon,
}

impl Parameters {
    /// An empty parameter set.
    pub fn new() -> Self {
        Self::default()
    }

    /// The form/query fields, keyed by name, values in scan order.
    pub fn fields(&self) -> &IndexMap<String, Vec<String>> {
        &self.fields
    }

    /// The multipart uploads, keyed by field name.
    pub fn uploads(&self) -> &IndexMap<String, Part> {
        &self.uploads
    }

    /// The JSON body (if the request carried one).
    pub fn json(&self) -> &JSon {
        &self.json
    }

    /// Only single-valued fields, in order. Mirrors `Parameters.toBag`.
    pub fn to_bag(&self) -> crate::framework::bag::Bag {
        self.fields
            .iter()
            .filter(|(_, v)| v.len() == 1)
            .map(|(k, v)| (k.clone(), v[0].clone()))
            .collect()
    }

    /// A new copy with the given field keys dropped. Mirrors
    /// `Parameters.removeFields`.
    pub fn remove_fields(&self, keys: &[&str]) -> Self {
        let fields: IndexMap<String, Vec<String>> = self
            .fields
            .iter()
            .filter(|(k, _)| !keys.contains(&k.as_str()))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        Parameters {
            fields,
            uploads: self.uploads.clone(),
            json: self.json.clone(),
        }
    }
}

/// Split on every occurrence of `sep`, dropping only *trailing* empty segments
/// (mirrors `String.split` semantics from the source).
fn scala_split_drop_trailing(s: &str, sep: char) -> Vec<String> {
    let raw: Vec<&str> = s.split(sep).collect();
    let mut end = raw.len();
    while end > 0 && raw[end - 1].is_empty() {
        end -= 1;
    }
    raw[..end].iter().map(|x| x.to_string()).collect()
}

/// Parse a GET query string. Mirrors `Request.scanGet`.
pub fn scan_get(qs: &str) -> Parameters {
    let pairs: Vec<(String, String)> = scala_split_drop_trailing(qs, '&')
        .iter()
        .map(|seg| {
            let elems: Vec<String> = scala_split_drop_trailing(seg, '=')
                .iter()
                .map(|e| uri::decode(e))
                .collect();
            if elems.len() == 1 {
                (elems[0].clone(), String::new())
            } else {
                (elems[0].clone(), elems[1].clone())
            }
        })
        .collect();

    let mut fields: IndexMap<String, Vec<String>> = IndexMap::new();
    for pair in pairs.iter().rev() {
        let key = pair.0.clone();
        let value = pair.1.clone();
        match fields.get_mut(&key) {
            Some(existing) => {
                existing.insert(0, value);
            }
            None => {
                fields.insert(key, vec![value]);
            }
        }
    }
    Parameters {
        fields,
        uploads: IndexMap::new(),
        json: JSon::Null,
    }
}

/// Parse a JSON body. Mirrors `Request.scanJSon` (unparseable → `JNull`).
pub fn scan_js(qs: &str) -> Parameters {
    let data = JSon::parse(qs).unwrap_or(JSon::Null);
    Parameters {
        fields: IndexMap::new(),
        uploads: IndexMap::new(),
        json: data,
    }
}

/// Parse a urlencoded POST body. Mirrors `Request.scanPost`.
pub fn scan_post(dt: &str) -> Parameters {
    let mut fields: IndexMap<String, Vec<String>> = IndexMap::new();
    for seg in &scala_split_drop_trailing(dt, '&') {
        let decoded: Vec<String> = scala_split_drop_trailing(seg, '=')
            .iter()
            .map(|e| uri::decode(&e.replace('+', " ")))
            .collect();
        match decoded.len() {
            1 => {
                let key = decoded[0].clone();
                fields.entry(key).or_default();
            }
            2 => {
                let key = decoded[0].clone();
                let value = decoded[1].clone();
                let existing = fields.get(&key).cloned().unwrap_or_default();
                if !existing.contains(&value) {
                    let mut v = existing;
                    v.insert(0, value);
                    fields.insert(key, v);
                }
            }
            _ => {
                let mut parts: Vec<String> = decoded;
                parts.dedup();
                let joined = parts.join(", ");
                panic!("Invalid post parameter {joined}");
            }
        }
    }
    Parameters {
        fields,
        uploads: IndexMap::new(),
        json: JSon::Null,
    }
}

/// Parse a multipart body. Mirrors `Request.scanMultiPart`.
pub fn scan_multipart(boundary: &str, raw: &[u8]) -> Parameters {
    let real = format!("--{boundary}");
    let mut idx = 0usize;
    let mut finished = false;
    let mut bds: Vec<usize> = Vec::new();
    while !finished {
        match find_slice(raw, real.as_bytes(), idx) {
            Some(i) => {
                bds.push(i);
                idx = i + real.len();
            }
            None => finished = true,
        }
    }

    let mut parts: Vec<Part> = Vec::new();
    if bds.len() >= 2 {
        for part_no in 0..(bds.len() - 1) {
            let start = bds[part_no] + boundary.len() + 4;
            // Source: `end = boundaries(partNo + 1) - 2` (the CRLF before the next
            // boundary). `start.min(end)` only guards the degenerate start >= end
            // case so `Part::parse` never indexes out of range.
            let end = (bds[part_no + 1] - 2).min(u32::MAX as usize);
            let start = start.min(end);
            let part = Part::parse(raw, start, end);
            parts.push(part);
        }
    }

    let mut fields: IndexMap<String, Vec<String>> = IndexMap::new();
    for p in &parts {
        if p.is_text() {
            fields
                .entry(p.name().to_string())
                .or_default()
                .push(p.string_value());
        }
    }
    let mut uploads: IndexMap<String, Part> = IndexMap::new();
    for p in &parts {
        if !p.is_text() {
            uploads.insert(p.name().to_string(), p.clone());
        }
    }
    Parameters {
        fields,
        uploads,
        json: JSon::Null,
    }
}

/// A request, implementing `ParamsBag` over its fields. Mirrors the abstract
/// `Request` class.
#[derive(Debug, Clone)]
pub struct Request {
    method: Method,
    params: Parameters,
    url: String,
    site_name: String,
    remote_addr: IPAddress,
    authorization: Option<String>,
}

impl Request {
    /// Construct a request. Mirrors the source's abstract `Request`
    /// (the `method`/`params`/`url`/`siteName`/`remoteAddr`/`authorization` vals).
    pub fn new(
        method: Method,
        params: Parameters,
        url: impl Into<String>,
        site_name: impl Into<String>,
        remote_addr: IPAddress,
        authorization: Option<String>,
    ) -> Self {
        Self {
            method,
            params,
            url: url.into(),
            site_name: site_name.into(),
            remote_addr,
            authorization,
        }
    }

    /// The HTTP method. Mirrors `val method`.
    pub fn method(&self) -> Method {
        self.method
    }

    /// The parsed parameters. Mirrors `val params`.
    pub fn params(&self) -> &Parameters {
        &self.params
    }

    /// The request URL. Mirrors `val url`.
    pub fn url(&self) -> &str {
        &self.url
    }

    /// The site name (used for internal-IP checks). Mirrors `val siteName`.
    pub fn site_name(&self) -> &str {
        &self.site_name
    }

    /// The client IP address. Mirrors `val remoteAddr`.
    pub fn remote_addr(&self) -> IPAddress {
        self.remote_addr
    }

    /// The raw `Authorization` header, if any. Mirrors `val authorization`.
    pub fn authorization(&self) -> &Option<String> {
        &self.authorization
    }

    /// Mirrors the source's lazy `isInternalIP`.
    pub fn is_internal_ip(&self) -> bool {
        self.remote_addr.is_internal(&self.site_name)
    }

    /// Mirrors `val isGET`.
    pub fn is_get(&self) -> bool {
        self.method == Method::Get
    }

    /// Mirrors `val isPOST`.
    pub fn is_post(&self) -> bool {
        self.method == Method::Post
    }

    /// Decode a `Basic` authorization header into `(name, password)`. Mirrors
    /// `authCredentials`. `None` when not a Basic header or not exactly two
    /// colon-separated parts.
    pub fn auth_credentials(&self) -> Option<(String, String)> {
        let hdr = self.authorization.as_ref()?;
        if !hdr.starts_with("Basic ") {
            return None;
        }
        let b64 = &hdr["Basic ".len()..];
        let decoded = b64::decode_string(b64).ok()?;
        // Mirrors the source's `decoded.split(":")` (Java/Scala semantics:
        // trailing empty segments are dropped, e.g. "a:b:" -> ["a","b"]).
        let parts = scala_split_drop_trailing(&decoded, ':');
        if parts.len() == 2 {
            Some((parts[0].clone(), parts[1].clone()))
        } else {
            None
        }
    }

    /// Mirrors `optStringList`.
    pub fn opt_string_list(&self, key: &str) -> Option<Vec<String>> {
        self.params.fields().get(key).cloned()
    }

    /// Mirrors `optPart`.
    pub fn opt_part(&self, key: &str) -> Option<Part> {
        self.params.uploads().get(key).cloned()
    }

    /// Mirrors `stringList`.
    pub fn string_list(&self, key: &str) -> Vec<String> {
        self.params.fields().get(key).cloned().unwrap_or_default()
    }

    /// Mirrors `intList` (each via `Stuff.scanInt(str, 0)`).
    pub fn int_list(&self, key: &str) -> Vec<i32> {
        let list = self.string_list(key);
        list.iter().map(|s| stuff::scan_int(s, 0)).collect()
    }

    /// Mirrors `booleanList` (each via `Stuff.scanBoolean(str, false)`).
    pub fn boolean_list(&self, key: &str) -> Vec<bool> {
        let list = self.string_list(key);
        list.iter().map(|s| stuff::scan_bool(s, false)).collect()
    }

    /// Mirrors `getFormField` — the key is `<frmName>['<fldName>']`.
    pub fn get_form_field(&self, frm_name: &str, fld_name: &str, default: &str) -> String {
        let key = format!("{}['{}']", frm_name, fld_name);
        self.get_string(&key, default)
    }

    /// Mirrors `keys`.
    pub fn keys(&self) -> Vec<String> {
        self.params.fields().keys().cloned().collect()
    }

    /// Mirrors `uploads` (the upload keys).
    pub fn uploads(&self) -> Vec<String> {
        self.params.uploads().keys().cloned().collect()
    }

    /// Mirrors `json`.
    pub fn json(&self) -> JSon {
        self.params.json().clone()
    }
}

impl ParamsBag for Request {
    fn contains(&self, key: &str) -> bool {
        self.params.fields().contains_key(key)
    }

    fn opt_string(&self, key: &str) -> Option<String> {
        self.opt_string_list(key).and_then(|v| v.into_iter().next())
    }
}

impl std::fmt::Display for Request {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut field_keys: Vec<&String> = self.params.fields().keys().collect();
        field_keys.sort();
        let fields_block: String = field_keys
            .iter()
            .map(|k| {
                let values = self.params.fields().get(*k).unwrap();
                format!("{k} -> {}", values.join(" :: "))
            })
            .collect::<Vec<_>>()
            .join(", ");
        let mut upload_keys: Vec<&String> = self.params.uploads().keys().collect();
        upload_keys.sort();
        let uploads_block: String = upload_keys
            .iter()
            .map(|k| {
                let part = self.params.uploads().get(*k).unwrap();
                format!("{k} -> {part}")
            })
            .collect::<Vec<_>>()
            .join("\n");
        write!(f, "{fields_block}\n{uploads_block}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scan_get_single_and_repeated() {
        let p = scan_get("a=1&b=2");
        assert_eq!(p.fields().get("a"), Some(&vec!["1".to_string()]));
        assert_eq!(p.fields().get("b"), Some(&vec!["2".to_string()]));
    }

    #[test]
    fn scan_get_preserves_occurrence_order() {
        let p = scan_get("a=1&a=2&b=3");
        assert_eq!(
            p.fields().get("a"),
            Some(&vec!["1".to_string(), "2".to_string()])
        );
        assert_eq!(p.fields().get("b"), Some(&vec!["3".to_string()]));
    }

    #[test]
    fn scan_get_decodes_and_trailing_ampersand() {
        let p = scan_get("a=b%20c&a=x&");
        // "a" first occurrence is "b c" (decoded), then "x"; trailing "&" no empty key.
        assert_eq!(
            p.fields().get("a"),
            Some(&vec!["b c".to_string(), "x".to_string()])
        );
        assert!(!p.fields().contains_key(""));
    }

    #[test]
    fn scan_get_key_without_value() {
        let p = scan_get("a&b=1");
        assert_eq!(p.fields().get("a"), Some(&vec![String::new()]));
        assert_eq!(p.fields().get("b"), Some(&vec!["1".to_string()]));
    }

    #[test]
    fn scan_js_parses_and_nulls_on_bad() {
        let p = scan_js(r#"{"k":1}"#);
        assert_eq!(p.json(), &JSon::parse(r#"{"k":1}"#).unwrap());
        let p2 = scan_js("not json");
        assert_eq!(p2.json(), &JSon::Null);
    }

    #[test]
    fn scan_post_plus_and_decode_and_dedupe() {
        // '+' becomes space before decode; duplicate values are dropped.
        let p = scan_post("a=1&a=1&a=2");
        // original order, prepended: [2, 1]
        assert_eq!(
            p.fields().get("a"),
            Some(&vec!["2".to_string(), "1".to_string()])
        );
    }

    #[test]
    fn scan_post_key_only_registers_empty_list() {
        let p = scan_post("a&b=1");
        assert_eq!(p.fields().get("a"), Some(&Vec::<String>::new()));
        assert_eq!(p.fields().get("b"), Some(&vec!["1".to_string()]));
    }

    #[test]
    #[should_panic(expected = "Invalid post parameter")]
    fn scan_post_three_parts_errors() {
        // A segment with two '=' yields >2 decoded parts.
        let _ = scan_post("a=1=2");
    }

    #[test]
    fn parameters_to_bag_only_single_value() {
        let p = scan_post("a=1&a=2&b=3");
        let bag = p.to_bag();
        // "a" has two values -> excluded; "b" included.
        assert_eq!(bag, vec![("b".to_string(), "3".to_string())]);
    }

    #[test]
    fn parameters_remove_fields() {
        let p = scan_get("a=1&b=2");
        let p2 = p.remove_fields(&["a"]);
        assert!(!p2.fields().contains_key("a"));
        assert!(p2.fields().contains_key("b"));
    }

    #[test]
    fn method_parse() {
        assert_eq!(Method::parse("get"), Method::Get);
        assert_eq!(Method::parse("POST"), Method::Post);
        assert_eq!(Method::parse("PATCH"), Method::Patch);
        assert_eq!(Method::parse("weird"), Method::Get);
    }

    #[test]
    fn auth_credentials_basic() {
        let user = "ada";
        let pass = "secret";
        let token = b64::encode_string(&format!("{user}:{pass}"));
        let req = Request::new(
            Method::Get,
            Parameters::new(),
            "/x",
            "marina6",
            IPAddress::parse("8.8.8.8").unwrap(),
            Some(format!("Basic {token}")),
        );
        assert_eq!(
            req.auth_credentials(),
            Some((user.to_string(), pass.to_string()))
        );
    }

    #[test]
    fn auth_credentials_non_basic_or_bad_length() {
        let req = Request::new(
            Method::Get,
            Parameters::new(),
            "/x",
            "marina6",
            IPAddress::EMPTY,
            Some("Bearer abc".into()),
        );
        assert!(req.auth_credentials().is_none());

        let none = Request::new(
            Method::Get,
            Parameters::new(),
            "/x",
            "marina6",
            IPAddress::EMPTY,
            None,
        );
        assert!(none.auth_credentials().is_none());
    }

    #[test]
    fn params_bag_int_and_boolean_lists() {
        let req = Request::new(
            Method::Post,
            scan_post("n=3&n=abc&f=true&f=n"),
            "/x",
            "marina6",
            IPAddress::EMPTY,
            None,
        );
        // scanPost prepends each new value, so repeated keys come back in
        // reverse occurrence order: "abc" (->0) first, "3" after.
        assert_eq!(req.int_list("n"), vec![0, 3]);
        assert_eq!(req.boolean_list("f"), vec![false, true]);
    }

    #[test]
    fn get_form_field_bracket_key() {
        let p = scan_post("frm['fld']=7");
        let req = Request::new(Method::Post, p, "/x", "marina6", IPAddress::EMPTY, None);
        assert_eq!(req.get_form_field("frm", "fld", ""), "7");
        assert_eq!(req.get_form_field("frm", "other", "d"), "d");
    }

    #[test]
    fn request_is_a_params_bag() {
        let req = Request::new(
            Method::Get,
            scan_get("name=Ada&age=30"),
            "/x",
            "marina6",
            IPAddress::EMPTY,
            None,
        );
        assert!(req.contains("name"));
        assert_eq!(req.get_string("name", ""), "Ada");
        assert_eq!(req.get_int("age", 0), 30);
    }

    #[test]
    fn request_display_sorted_fields() {
        let req = Request::new(
            Method::Get,
            scan_get("b=2&a=1&a=9"),
            "/x",
            "marina6",
            IPAddress::EMPTY,
            None,
        );
        assert_eq!(req.to_string(), "a -> 1 :: 9, b -> 2\n");
    }
}
