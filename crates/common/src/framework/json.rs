//! JSON value types, ported from spider6 `framework.JSon`.
//!
//! **Batch 2 delivered the value layer** — the `JSon` enum, the ordered
//! `JObject` / `JArray` containers, `quote_string`/`qjson`, and the `Display`
//! implementations that spider6's round-trip test pins.
//!
//! **Batch 3 completes the module:**
//! - the recursive-descent [`JSon::parse`] and [`JSonException`];
//! - `JObject`'s strict/silent `check_keys` fallback semantics plus its
//!   update/lookup methods (`add`/`remove`/`update`/`prepend`/`merge`/
//!   `apply_str`/`get_array`/`get_object`/`filter_keys`);
//! - `JArray::apply` / `append`;
//! - the `~>` navigation and `pp` / `pprint` extensions;
//! - [`JSCodec`] / [`StdCodecs`] (a `StringCodec` and `OptionCodec`).
//!
//! `ParamsBag` (which `JObject` implements) lives in [`crate::framework::params_bag`].
//!
//! Fidelity notes:
//! - `JObject` preserves **insertion order** (Rust `IndexMap`); spider6 uses
//!   an unordered `Map`, so `to_string` output order here is deterministic.
//! - `qjson` routes *all* control chars (0x00–0x1f) through the `\uXXXX`
//!   branch, so `\n`/`\r`/`\t`/`\b`/`\f` emit as `\u000a` etc. — matching the
//!   source, whose later match arms for those are unreachable.
//! - The strict `check_keys` objects panic on a missing/mistyped lookup to
//!   mirror the source's thrown `JSonException`. Non-checked objects return
//!   `JNull` / empty containers instead.

use std::fmt;

use indexmap::IndexMap;

use crate::framework::params_bag::ParamsBag;

/// A JSON value. Mirrors the spider6 union
/// `JObject | JArray | String | Int | Long | Double | Boolean | JNull`.
///
/// `Default` yields [`JSon::Null`], matching the source's `JNull` as the
/// natural "no value" default (used by `Parameters`, `JObject`, …).
#[derive(Debug, Clone, PartialEq, Default)]
pub enum JSon {
    #[default]
    Null,
    Boolean(bool),
    Int(i32),
    Long(i64),
    Double(f64),
    String(String),
    Array(JArray),
    Object(JObject),
}

/// Exception thrown during JSON parsing or structural validation. Mirrors
/// `framework.JSonException`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JSonException {
    pub msg: String,
}

impl JSonException {
    pub fn new(msg: impl Into<String>) -> Self {
        Self { msg: msg.into() }
    }
}

impl fmt::Display for JSonException {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.msg)
    }
}

impl std::error::Error for JSonException {}

impl JSon {
    /// `true` only for [`JSon::Null`]. Mirrors the `JNull` check.
    pub fn is_null(&self) -> bool {
        matches!(self, JSon::Null)
    }

    /// Mirrors `JSon.asString` — the string, or `""` for non-strings.
    pub fn as_string(&self) -> String {
        match self {
            JSon::String(s) => s.clone(),
            _ => String::new(),
        }
    }

    /// Mirrors `JSon.asInt` — the int, or `0` for non-Int (a `Long` is not
    /// downcast).
    pub fn as_int(&self) -> i32 {
        match self {
            JSon::Int(i) => *i,
            _ => 0,
        }
    }

    /// Mirrors `JSon.asLong` — `Int` is promoted to `Long`; else `0`.
    pub fn as_long(&self) -> i64 {
        match self {
            JSon::Int(i) => *i as i64,
            JSon::Long(l) => *l,
            _ => 0,
        }
    }

    /// Mirrors `JSon.asDouble` — the double, or `0.0` for non-Double.
    pub fn as_double(&self) -> f64 {
        match self {
            JSon::Double(d) => *d,
            _ => 0.0,
        }
    }

    /// Safely casts to `JObject`. Returns an empty object if not an object.
    /// Mirrors `JSon.asObject`.
    pub fn as_object(&self) -> JObject {
        match self {
            JSon::Object(o) => o.clone(),
            _ => JObject::empty(),
        }
    }

    /// Casts to `JObject` with strict key checking enabled. Mirrors
    /// `JSon.asCheckedObject`.
    pub fn as_checked_object(&self) -> JObject {
        match self {
            JSon::Object(o) => JObject {
                fields: o.fields.clone(),
                check_keys: true,
            },
            _ => JObject {
                fields: IndexMap::new(),
                check_keys: true,
            },
        }
    }

    /// Safely casts to `JArray`. Returns an empty array if not an array.
    /// Mirrors `JSon.asArray`.
    pub fn as_array(&self) -> JArray {
        match self {
            JSon::Array(a) => a.clone(),
            _ => JArray::empty(),
        }
    }

    /// Navigates a nested object by a key path. Returns `JNull` if the value is
    /// not an object or the key is missing (non-checked objects). Mirrors the
    /// string overload of `~>`.
    ///
    /// # Panics
    /// Propagates the source's `JSonException` when navigating a *checked*
    /// object by a missing key (strict mode throws).
    pub fn nav_str(&self, sel: &str) -> JSon {
        match self {
            JSon::Object(obj) => match obj.apply_str(sel) {
                Ok(v) => v,
                Err(e) => panic!("{}", e),
            },
            _ => JSon::Null,
        }
    }

    /// Navigates an array by index. Returns `JNull` if not an array or out of
    /// bounds. Mirrors the int overload of `~>`.
    pub fn nav_int(&self, idx: i32) -> JSon {
        match self {
            JSon::Array(arr) => arr.apply(idx),
            _ => JSon::Null,
        }
    }

    /// Returns a compact, single-line JSON representation with keys sorted.
    /// Mirrors `JSon.pp`.
    pub fn pp(&self) -> String {
        match self {
            JSon::Object(obj) => {
                let mut keys: Vec<&String> = obj.fields.keys().collect();
                keys.sort();
                let fields: Vec<String> = keys
                    .iter()
                    .map(|k| {
                        format!(
                            "{}:{}",
                            quote_string(&JSon::String((**k).clone())),
                            quote_string(obj.fields.get(k.as_str()).unwrap())
                        )
                    })
                    .collect();
                format!("{{{}}}", fields.join(", "))
            }
            _ => self.to_string(),
        }
    }

    /// Returns a pretty-printed JSON string with indentation, respecting an
    /// 80-char line limit. Mirrors `JSon.pprint`.
    pub fn pprint(&self) -> String {
        pprint_impl(self, 0)
    }

    /// Parses a JSON string into a [`JSon`]. Returns [`Err(JSonException)`] on
    /// syntax errors. Mirrors `JSon.parse` (the source's `Try[JSon]`).
    ///
    /// Only a single top-level value is parsed; trailing content after it is
    /// ignored, matching the source.
    pub fn parse(in_: &str) -> Result<JSon, JSonException> {
        let mut p = Parser::new(in_);
        p.parse_js()
    }
}

/// A recursive-descent JSON parser over the input's characters. Mirrors the
/// closures inside the source's `JSon.parse`.
struct Parser {
    input: Vec<char>,
    pos: usize,
    curr: char,
}

const EOF: char = '\0';

impl Parser {
    fn new(in_: &str) -> Self {
        let input: Vec<char> = in_.chars().collect();
        let mut p = Parser {
            input,
            pos: 0,
            curr: EOF,
        };
        // Initialize the first char — important.
        p.next_char();
        p
    }

    fn next_char(&mut self) {
        if self.pos >= self.input.len() {
            self.curr = EOF;
        } else {
            self.curr = self.input[self.pos];
            self.pos += 1;
        }
    }

    /// Skips whitespace characters (space, tab, newline, carriage return).
    fn skip_blanks(&mut self) {
        while (self.curr as u32) > 0 && self.curr <= ' ' {
            self.next_char();
        }
    }

    /// Builds a detailed parsing error with context. Mirrors `buildError`.
    fn build_error(&self, msg: &str) -> JSonException {
        let in1: String = if self.pos > 20 {
            let rest: String = self.input[self.pos - 20..].iter().collect();
            format!("... {rest}")
        } else {
            self.input.iter().collect()
        };
        let tail: String = in1.chars().take(40).collect();
        JSonException::new(format!(
            "JSon parse error at position {}: {}\n --- {} ---",
            self.pos, msg, tail
        ))
    }

    /// Entry point for recursive descent parsing. Mirrors `parseJSon`.
    fn parse_js(&mut self) -> Result<JSon, JSonException> {
        self.skip_blanks();
        match self.curr {
            '{' => Ok(JSon::Object(self.parse_object()?)),
            '[' => Ok(JSon::Array(self.parse_array()?)),
            '+' | '-' | '0'..='9' => Ok(self.parse_number()?),
            '"' => Ok(JSon::String(self.parse_string()?)),
            't' => self.parse_literal("true").map(|_| JSon::Boolean(true)),
            'f' => self.parse_literal("false").map(|_| JSon::Boolean(false)),
            'n' => self.parse_literal("null").map(|_| JSon::Null),
            EOF => Err(self.build_error("Unexpected end of string")),
            other => Err(self.build_error(&format!("Unexpected character: '{other}'"))),
        }
    }

    /// Parses a JSON object `{ "key": value, ... }`. Mirrors `parseObject`.
    fn parse_object(&mut self) -> Result<JObject, JSonException> {
        let mut fields = IndexMap::new();
        self.next_char(); // consume '{'
        while self.curr != '}' {
            self.skip_blanks();
            if self.curr != '"' {
                return Err(self.build_error("Expecting key name starting with '\"'"));
            }
            let key = self.parse_string()?;
            self.skip_blanks();
            if self.curr == ':' {
                self.next_char();
            } else {
                return Err(self.build_error(&format!(
                    "Expecting ':' between key and value, found '{}'",
                    self.curr
                )));
            }
            self.skip_blanks();
            let value = self.parse_js()?;
            fields.insert(key, value);
            self.skip_blanks();
            if self.curr == ',' {
                self.next_char();
            } else if self.curr != '}' {
                return Err(
                    self.build_error(&format!("Expecting ',' or '}}', found '{}'", self.curr))
                );
            }
        }
        self.next_char(); // consume '}'
        Ok(JObject {
            fields,
            check_keys: false,
        })
    }

    /// Parses a JSON array `[ value, ... ]`. Mirrors `parseArray`.
    fn parse_array(&mut self) -> Result<JArray, JSonException> {
        let mut items = Vec::new();
        self.next_char(); // consume '['
        while self.curr != ']' {
            self.skip_blanks();
            let value = self.parse_js()?;
            items.push(value);
            self.skip_blanks();
            if self.curr == ',' {
                self.next_char();
            }
        }
        self.next_char(); // consume ']'
        Ok(JArray { items })
    }

    /// Parses a JSON string literal with escape sequence handling. Mirrors
    /// `parseString`.
    fn parse_string(&mut self) -> Result<String, JSonException> {
        let mut sb = String::new();
        self.next_char(); // skip opening "
        while self.curr != '"' {
            if self.curr == EOF {
                return Err(self.build_error("Unclosed String Literal"));
            }
            if self.curr == '\\' {
                self.next_char();
                match self.curr {
                    '"' | '/' | '\\' => {
                        sb.push(self.curr);
                        self.next_char();
                    }
                    'b' => {
                        sb.push('\u{0008}');
                        self.next_char();
                    }
                    'f' => {
                        sb.push('\u{000C}');
                        self.next_char();
                    }
                    'n' => {
                        sb.push('\n');
                        self.next_char();
                    }
                    'r' => {
                        sb.push('\r');
                        self.next_char();
                    }
                    't' => {
                        sb.push('\t');
                        self.next_char();
                    }
                    'u' => {
                        self.next_char();
                        let mut c = 0u32;
                        for _ in 0..4 {
                            c = c * 16
                                + match self.curr {
                                    '0'..='9' => (self.curr as u32) - ('0' as u32),
                                    'A'..='F' => (self.curr as u32) - ('A' as u32) + 10,
                                    'a'..='f' => (self.curr as u32) - ('a' as u32) + 10,
                                    _ => {
                                        return Err(
                                            self.build_error("Invalid Hex Number in \\uXXXX")
                                        )
                                    }
                                };
                            self.next_char();
                        }
                        sb.push(char::from_u32(c).unwrap());
                    }
                    other => {
                        return Err(self.build_error(&format!(
                            "Invalid escape sequence: |{}| ({})",
                            other, other as u32
                        )));
                    }
                }
            } else {
                sb.push(self.curr);
                self.next_char();
            }
        }
        self.next_char(); // skip closing "
        Ok(sb)
    }

    /// Parses a JSON number. Strictly follows RFC 8259 (no leading zeros, sign
    /// only at start). Mirrors `parseNumber`.
    fn parse_number(&mut self) -> Result<JSon, JSonException> {
        let mut sb = String::new();
        let mut is_double = false;

        // Optional leading sign.
        if self.curr == '+' || self.curr == '-' {
            sb.push(self.curr);
            self.next_char();
        }

        // Integer part.
        while self.curr >= '0' && self.curr <= '9' {
            sb.push(self.curr);
            self.next_char();
        }

        // The source checks the *sign-inclusive* builder: empty, or a leading
        // zero when more than one character. (For a signed number charAt(0) is
        // the sign, so "-01" is allowed, mirroring the source.)
        if sb.is_empty() || (sb.chars().count() > 1 && sb.starts_with('0')) {
            return Err(self.build_error("Invalid number format: no digits or leading zero"));
        }

        // Fractional part.
        if self.curr == '.' {
            is_double = true;
            sb.push('.');
            self.next_char();
            while self.curr >= '0' && self.curr <= '9' {
                sb.push(self.curr);
                self.next_char();
            }
        }

        // Exponent part.
        if self.curr == 'e' || self.curr == 'E' {
            is_double = true;
            sb.push(self.curr);
            self.next_char();
            if self.curr == '+' || self.curr == '-' {
                sb.push(self.curr);
                self.next_char();
            }
            while self.curr >= '0' && self.curr <= '9' {
                sb.push(self.curr);
                self.next_char();
            }
        }

        let n = sb.clone();
        if is_double {
            n.parse::<f64>()
                .map(JSon::Double)
                .map_err(|_| self.build_error(&format!("Invalid number: {n}")))
        } else {
            match n.parse::<i32>() {
                Ok(v) => Ok(JSon::Int(v)),
                Err(_) => match n.parse::<i64>() {
                    Ok(v) => Ok(JSon::Long(v)),
                    Err(_) => Err(self.build_error(&format!("Invalid number: {n}"))),
                },
            }
        }
    }

    /// Consumes characters matching the expected literal token exactly.
    /// Mirrors `expect`.
    fn parse_literal(&mut self, s: &str) -> Result<(), JSonException> {
        for c in s.chars() {
            if c != self.curr {
                return Err(self.build_error(&format!(
                    "Invalid char '{}' when scanning for {s}",
                    self.curr
                )));
            }
            self.next_char();
        }
        Ok(())
    }
}

/// The same normalisation as [`JSon::pprint`]'s `compact` helper, shared so it
/// can be called with different indentation. Mirrors the source's inner
/// `format(js, indent)`.
fn pprint_impl(js: &JSon, indent: usize) -> String {
    fn compact(js: &JSon) -> String {
        match js {
            JSon::Null => "null".into(),
            JSon::Boolean(b) => b.to_string(),
            JSon::Int(n) => n.to_string(),
            JSon::Long(n) => n.to_string(),
            JSon::Double(d) => double_to_string(*d),
            JSon::String(s) => quote_string(&JSon::String(s.clone())),
            JSon::Object(obj) => {
                let fields: Vec<String> = obj
                    .fields
                    .iter()
                    .map(|(k, v)| format!("\"{k}\": {}", compact(v)))
                    .collect();
                format!("{{{}}}", fields.join(", "))
            }
            JSon::Array(arr) => {
                let items: Vec<String> = arr.items.iter().map(compact).collect();
                format!("[{}]", items.join(", "))
            }
        }
    }

    let pad = "  ".repeat(indent);
    let one_line = compact(js);
    // The source measures line length in UTF-16 code units
    // (`oneLine.length`); here it is counted in Unicode scalars. Identical for
    // all BMP text (incl. Thai), differing only for supplementary characters
    // (emoji) near the 80-char boundary.
    if one_line.chars().count() + pad.len() <= 80 {
        return one_line;
    }
    match js {
        JSon::Object(obj) => {
            let lines: Vec<String> = obj
                .fields
                .iter()
                .map(|(k, v)| format!("{pad}  \"{k}\": {}", pprint_impl(v, indent + 1)))
                .collect();
            format!("{{\n{}\n{pad}}}", lines.join(",\n"))
        }
        JSon::Array(arr) => {
            let lines: Vec<String> = arr
                .items
                .iter()
                .map(|v| format!("{pad}  {}", pprint_impl(v, indent + 1)))
                .collect();
            format!("[\n{}\n{pad}]", lines.join(",\n"))
        }
        _ => one_line,
    }
}

impl fmt::Display for JSon {
    /// Mirrors `JSon.toString`: primitives render as raw text; a string
    /// renders **unquoted** (quotes are added by [`quote_string`]);
    /// containers delegate to their own `Display`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            JSon::Null => write!(f, "null"),
            JSon::Boolean(b) => write!(f, "{b}"),
            JSon::Int(i) => write!(f, "{i}"),
            JSon::Long(l) => write!(f, "{l}"),
            JSon::Double(d) => write!(f, "{}", double_to_string(*d)),
            JSon::String(s) => write!(f, "{s}"),
            JSon::Array(a) => write!(f, "{a}"),
            JSon::Object(o) => write!(f, "{o}"),
        }
    }
}

/// A human-readable variant name for error messages. Mirrors the source's
/// `x.getClass.getSimpleName`.
fn js_type_name(js: &JSon) -> &'static str {
    match js {
        JSon::Null => "JNull",
        JSon::Boolean(_) => "Boolean",
        JSon::Int(_) => "Int",
        JSon::Long(_) => "Long",
        JSon::Double(_) => "Double",
        JSon::String(_) => "String",
        JSon::Array(_) => "JArray",
        JSon::Object(_) => "JObject",
    }
}

/// Scala's `Double.toString` keeps a decimal point on whole values
/// (`3.0`, `12.5`); Rust's `Display` drops it, so normalise here. Shared with
/// [`crate::framework::model::Value`] (its `Double`/`OptDouble` arms).
pub(crate) fn double_to_string(d: f64) -> String {
    if d.is_finite() && d.fract() == 0.0 {
        format!("{d}.0")
    } else {
        d.to_string()
    }
}

/// Same normalisation for `f32`. Scala's `Float.toString` also keeps a
/// decimal point on whole values. Shared with `model::Value`.
pub(crate) fn float_to_string(x: f32) -> String {
    if x.is_finite() && x.fract() == 0.0 {
        format!("{x}.0")
    } else {
        x.to_string()
    }
}

/// An ordered JSON object. Mirrors `framework.JObject`, now including the
/// `check_keys` strict/silent fallback semantics and the update/lookup
/// methods.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct JObject {
    fields: IndexMap<String, JSon>,
    check_keys: bool,
}

impl JObject {
    /// Empty object. Mirrors `JObject.empty` / `JObject()`.
    pub fn empty() -> Self {
        Self {
            fields: IndexMap::new(),
            check_keys: false,
        }
    }

    /// Build from ordered `(key, value)` pairs. Mirrors `JObject.build(*)`
    /// (relaxed key checking).
    pub fn build(pairs: &[(String, JSon)]) -> Self {
        Self {
            fields: pairs.iter().cloned().collect(),
            check_keys: false,
        }
    }

    /// Build from ordered pairs with strict key checking enabled. Mirrors
    /// `JObject.checkedKeys(*)`.
    pub fn checked_keys(pairs: &[(String, JSon)]) -> Self {
        Self {
            fields: pairs.iter().cloned().collect(),
            check_keys: true,
        }
    }

    /// Whether strict key checking is enabled. Mirrors the private
    /// `checkKeys` flag.
    pub fn check_keys(&self) -> bool {
        self.check_keys
    }

    /// True when the object has no fields. Mirrors `JObject.isEmpty`.
    pub fn is_empty(&self) -> bool {
        self.fields.is_empty()
    }

    /// Number of fields. Mirrors `JObject.size` / `length` (the source's
    /// `Map.size`).
    pub fn len(&self) -> usize {
        self.fields.len()
    }

    /// Borrow a value by key. Mirrors `JObject.get` (returns `Option`).
    pub fn get(&self, key: &str) -> Option<&JSon> {
        self.fields.get(key)
    }

    /// Retrieves value by key. Returns `JNull` if missing when
    /// `check_keys = false`; errors (mirroring the source's thrown
    /// `JSonException`) when `check_keys = true`. Mirrors `JObject.apply`.
    pub fn apply_str(&self, key: &str) -> Result<JSon, JSonException> {
        match self.get(key) {
            Some(v) => Ok(v.clone()),
            None if self.check_keys => Err(JSonException::new(format!("Key not found: {key}"))),
            None => Ok(JSon::Null),
        }
    }

    /// Navigate this object by key, returning a `JSon`. Returns `JNull` when
    /// the key is missing on a non-checked object; panics on a checked object
    /// with a missing key (mirrors `~>` on a `JObject`, which calls `apply`).
    ///
    /// # Panics
    /// Propagates the source's `JSonException` on a strict missing-key lookup.
    pub fn nav_str(&self, sel: &str) -> JSon {
        match self.apply_str(sel) {
            Ok(v) => v,
            Err(e) => panic!("{e}"),
        }
    }

    /// True when the key is present. Mirrors `JObject.contains`.
    pub fn contains(&self, key: &str) -> bool {
        self.fields.contains_key(key)
    }

    /// Ordered iterator over `(key, value)` pairs. Mirrors `JObject.iterator`.
    pub fn iter(&self) -> impl Iterator<Item = (&String, &JSon)> {
        self.fields.iter()
    }

    /// All values in insertion order. Mirrors `JObject.values`.
    pub fn values(&self) -> Vec<JSon> {
        self.fields.values().cloned().collect()
    }

    /// All keys in insertion order. Mirrors `JObject.keys`.
    pub fn keys(&self) -> Vec<String> {
        self.fields.keys().cloned().collect()
    }

    /// Returns a new object with the given key-value pair added or updated.
    /// Resets `check_keys` to `false` (mirrors the source's fresh
    /// `JObject(h + item)`). Mirrors `JObject.+`.
    pub fn add(&self, key: impl Into<String>, value: JSon) -> Self {
        let mut fields = self.fields.clone();
        fields.insert(key.into(), value);
        Self {
            fields,
            check_keys: false,
        }
    }

    /// Returns a new object without the specified key. Mirrors `JObject.-`.
    pub fn remove(&self, key: &str) -> Self {
        let mut fields = self.fields.clone();
        fields.shift_remove(key);
        Self {
            fields,
            check_keys: false,
        }
    }

    /// Updates the value for `key` if `opt_val` is defined, otherwise removes
    /// it. Mirrors `JObject.update`.
    pub fn update(&self, key: &str, opt_val: Option<JSon>) -> Self {
        match opt_val {
            Some(v) => self.add(key, v),
            None => self.remove(key),
        }
    }

    /// Prepends a key-value pair to the object. Mirrors `JObject.::` (the
    /// source's `h + item` — an insert, order-preserving for new keys).
    pub fn prepend(&self, key: impl Into<String>, value: JSon) -> Self {
        self.add(key, value)
    }

    /// Merges another `JObject` into this one; the right side wins on
    /// collision. Mirrors `JObject.:::` (the source's `h ++ other.h`).
    pub fn merge(&self, other: &Self) -> Self {
        let mut fields = self.fields.clone();
        for (k, v) in other.fields.iter() {
            fields.insert(k.clone(), v.clone());
        }
        Self {
            fields,
            check_keys: false,
        }
    }

    /// Retrieves a field as `JArray`. Returns an empty array on
    /// mismatch/missing when `check_keys = false`; panics when `check_keys =
    /// true`. Mirrors `JObject.getArray`.
    ///
    /// # Panics
    /// Panics on a mistyped or missing key when `check_keys` is enabled,
    /// mirroring the source's thrown `JSonException`.
    pub fn get_array(&self, key: &str) -> JArray {
        match self.get(key) {
            Some(JSon::Array(a)) => a.clone(),
            Some(x) if self.check_keys => panic!(
                "Invalid value for field '{key}': expected JArray, got {}",
                js_type_name(x)
            ),
            Some(_) => JArray::empty(),
            None if self.check_keys => panic!("Key not found: {key}"),
            None => JArray::empty(),
        }
    }

    /// Retrieves a field as `JObject`. Returns an empty object on
    /// mismatch/missing when `check_keys = false`; panics when `check_keys =
    /// true`. Mirrors `JObject.getObject`.
    ///
    /// # Panics
    /// Panics on a mistyped or missing key when `check_keys` is enabled.
    pub fn get_object(&self, key: &str) -> JObject {
        match self.get(key) {
            Some(JSon::Object(o)) => o.clone(),
            Some(x) if self.check_keys => panic!(
                "Invalid value for field '{key}': expected JObject, got {}",
                js_type_name(x)
            ),
            Some(_) => JObject::empty(),
            None if self.check_keys => panic!("Key not found: {key}"),
            None => JObject::empty(),
        }
    }

    /// Retrieves a field as `Option[String]`. Converts non-strings via
    /// `.to_string` if present; panics when `check_keys` and missing. Mirrors
    /// `JObject.optString` (the `ParamsBag` override).
    ///
    /// # Panics
    /// Panics on a missing key when `check_keys` is enabled.
    pub fn opt_string(&self, tag_name: &str) -> Option<String> {
        match self.get(tag_name) {
            Some(elem) => Some(elem.to_string()),
            None if self.check_keys => panic!("Key not found: {tag_name}"),
            None => None,
        }
    }

    /// Filters keys based on a predicate, returning a new `JObject`. Mirrors
    /// `JObject.filterKeys`.
    pub fn filter_keys(&self, flt: impl Fn(&str) -> bool) -> Self {
        let fields: IndexMap<String, JSon> = self
            .fields
            .iter()
            .filter(|(k, _)| flt(k))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        Self {
            fields,
            check_keys: false,
        }
    }
}

impl ParamsBag for JObject {
    fn contains(&self, fld: &str) -> bool {
        self.fields.contains_key(fld)
    }

    fn opt_string(&self, tag_name: &str) -> Option<String> {
        match self.fields.get(tag_name) {
            Some(elem) => Some(elem.to_string()),
            None if self.check_keys => panic!("Key not found: {tag_name}"),
            None => None,
        }
    }
}

impl fmt::Display for JObject {
    /// Mirrors `JObject.toString`: `{ "k":<v>, "k":<v> }` with `", "`
    /// separators, insertion order; keys always quoted, values via
    /// [`quote_string`].
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let fields: Vec<String> = self
            .fields
            .iter()
            .map(|(k, v)| {
                format!(
                    "{}:{}",
                    quote_string(&JSon::String(k.clone())),
                    quote_string(v)
                )
            })
            .collect();
        write!(f, "{{{}}}", fields.join(", "))
    }
}

/// A JSON array. Mirrors `framework.JArray`, now including `apply` /
/// `append` (the source's `:+`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct JArray {
    items: Vec<JSon>,
}

impl JArray {
    /// Empty array. Mirrors `JArray.empty`.
    pub fn empty() -> Self {
        Self { items: Vec::new() }
    }

    /// Build from values. Mirrors `JArray.build(*values)`.
    pub fn build<I: IntoIterator<Item = JSon>>(items: I) -> Self {
        Self {
            items: items.into_iter().collect(),
        }
    }

    /// True when the array has no elements. Mirrors `JArray.isEmpty`.
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Number of elements. Mirrors `JArray.size`.
    pub fn size(&self) -> usize {
        self.items.len()
    }

    /// Retrieves the element at `idx`. Returns `JNull` if out of bounds or
    /// negative. Mirrors `JArray.apply`.
    pub fn apply(&self, idx: i32) -> JSon {
        if idx < 0 {
            return JSon::Null;
        }
        self.items.get(idx as usize).cloned().unwrap_or(JSon::Null)
    }

    /// Navigate this array by index, returning a `JSon` (`JNull` out of
    /// bounds). Mirrors the int overload of `~>` on a `JArray`.
    pub fn nav_int(&self, idx: i32) -> JSon {
        self.apply(idx)
    }

    /// Borrow an element by index. Mirrors `JArray.get` (returns `Option`).
    pub fn get(&self, idx: i32) -> Option<&JSon> {
        if idx < 0 {
            return None;
        }
        self.items.get(idx as usize)
    }

    /// Appends an element, returning a new array. Mirrors `JArray.+:`.
    pub fn append(&self, value: JSon) -> JArray {
        let mut items = self.items.clone();
        items.push(value);
        JArray { items }
    }

    /// Elements in order. Mirrors `JArray.toSeq`.
    pub fn items(&self) -> &[JSon] {
        &self.items
    }
}

impl fmt::Display for JArray {
    /// Mirrors `JArray.toString`: `[<v>, <v>]` with `", "`; each element via
    /// [`quote_string`].
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let fields: Vec<String> = self.items.iter().map(quote_string).collect();
        write!(f, "[{}]", fields.join(", "))
    }
}

/// Quote a value for embedding inside JSON. Mirrors `JSon.quoteString`:
/// strings get quotes + escaping, everything else its `to_string`.
pub fn quote_string(js: &JSon) -> String {
    match js {
        JSon::String(s) => format!("\"{}\"", qjson(s)),
        _ => js.to_string(),
    }
}

/// Escape a string for use inside JSON double quotes. Mirrors `Stuff.qjson`:
/// control chars become `\uXXXX`; `"` and `\` are back-escaped; everything
/// else passes through (so non-ASCII like Thai is preserved byte-for-byte).
pub fn qjson(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 2);
    for c in s.chars() {
        let cp = c as u32;
        if (0x00..=0x1f).contains(&cp) {
            out.push_str(&format!("\\u{:04x}", cp));
        } else {
            match c {
                '"' => out.push_str("\\\""),
                '\\' => out.push_str("\\\\"),
                _ => out.push(c),
            }
        }
    }
    out
}

/// Type class for encoding/decoding domain objects to/from JSON. Mirrors
/// `abstract class JSCodec[A]`.
pub trait JSCodec: Sized {
    /// The record type this codec handles.
    type Rec;

    /// Encodes an instance of the record type into a [`JSon`] value. Mirrors
    /// `encode(rec: A): JSon`.
    fn encode(rec: &Self::Rec) -> JSon;

    /// Decodes a [`JSon`] value into an instance of the record type. Mirrors
    /// `decode(obj: JSon): A`.
    fn decode(js: &JSon) -> Self::Rec;

    /// Updates an existing record with data from a `JObject`. Panics by
    /// default. Mirrors `def update(rec: A, obj: JObject): Unit`.
    fn update(_rec: &Self::Rec, _obj: &JObject) {
        panic!("No Update operation defined for this class");
    }

    /// Encodes a sequence of records into a JSON array. Mirrors
    /// `def encode(recs: Seq[A]): JSon`.
    fn encode_seq<I>(recs: I) -> JSon
    where
        I: IntoIterator<Item = Self::Rec>,
    {
        JSon::Array(JArray::build(
            recs.into_iter()
                .map(|r| Self::encode(&r))
                .collect::<Vec<JSon>>(),
        ))
    }

    /// Decodes a JSON array into a sequence of records. Mirrors
    /// `def decode(arr: JArray): Seq[A]`.
    fn decode_seq(arr: &JArray) -> Vec<Self::Rec> {
        arr.items().iter().map(Self::decode).collect()
    }
}

/// Standard codecs, mirroring `object StdCodecs`.
pub mod std_codecs {
    use super::*;

    /// Codec for `String`. Mirrors `StdCodecs`'s `given JSCodec[String]`.
    pub struct StringCodec;

    impl JSCodec for StringCodec {
        type Rec = String;

        fn encode(rec: &String) -> JSon {
            JSon::String(rec.clone())
        }

        fn decode(js: &JSon) -> String {
            js.to_string()
        }
    }

    /// Codec for `Option<A>` given a codec for `A`. Mirrors `StdCodecs`'s
    /// `given optionCodec[A](using JSCodec[A])`.
    pub struct OptionCodec<T>(std::marker::PhantomData<T>);

    impl<T: JSCodec> JSCodec for OptionCodec<T> {
        type Rec = Option<T::Rec>;

        fn encode(rec: &Option<T::Rec>) -> JSon {
            match rec {
                Some(v) => T::encode(v),
                None => JSon::Null,
            }
        }

        fn decode(js: &JSon) -> Option<T::Rec> {
            match js {
                JSon::Null => None,
                _ => Some(T::decode(js)),
            }
        }
    }
}

/// Re-export of the standard codecs. Mirrors `object StdCodecs`.
pub use std_codecs::{OptionCodec, StringCodec};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::framework::params_bag::ParamsBag;

    #[test]
    fn primitive_display_matches_scala() {
        assert_eq!(JSon::Null.to_string(), "null");
        assert_eq!(JSon::Boolean(true).to_string(), "true");
        assert_eq!(JSon::Int(42).to_string(), "42");
        assert_eq!(JSon::Int(-100).to_string(), "-100");
        assert_eq!(JSon::Long(-100).to_string(), "-100");
        assert_eq!(JSon::Double(3.5).to_string(), "3.5");
        assert_eq!(JSon::Double(3.0).to_string(), "3.0");
        // A bare string renders unquoted (quotes come from quote_string).
        assert_eq!(JSon::String("hello".into()).to_string(), "hello");
    }

    #[test]
    fn accessor_fallbacks_match_scala() {
        assert_eq!(JSon::String("hi".into()).as_string(), "hi");
        assert_eq!(JSon::Int(7).as_string(), "");
        // asInt does not downcast a Long.
        assert_eq!(JSon::Long(7).as_int(), 0);
        assert_eq!(JSon::Int(7).as_int(), 7);
        // asLong promotes an Int.
        assert_eq!(JSon::Int(7).as_long(), 7);
        assert_eq!(JSon::Double(2.5).as_double(), 2.5);
        assert_eq!(JSon::Int(3).as_double(), 0.0);
        assert!(JSon::Null.is_null());
        assert!(!JSon::Int(0).is_null());
    }

    #[test]
    fn qjson_escapes_control_chars_as_unicode() {
        // \n (0x0a) is a control char -> \u000a, not a literal \n.
        assert_eq!(qjson("a\nb"), "a\\u000ab");
        assert_eq!(qjson("\""), "\\\"");
        assert_eq!(qjson("\\"), "\\\\");
        // Non-ASCII (Thai) passes through byte-for-byte.
        assert_eq!(qjson("ลุงหมู"), "ลุงหมู");
    }

    #[test]
    fn quote_string_only_quotes_strings() {
        assert_eq!(quote_string(&JSon::String("hi".into())), "\"hi\"");
        assert_eq!(quote_string(&JSon::Int(1)), "1");
        assert_eq!(quote_string(&JSon::Null), "null");
    }

    #[test]
    fn object_to_string_matches_scala_roundtrip() {
        // Mirrors JSonTestV0's round-trip expectation, in insertion order.
        let inner = JObject::build(&[
            ("d".into(), JSon::Int(33)),
            ("e".into(), JSon::String("Hello".into())),
        ]);
        let obj = JObject::build(&[
            ("a".into(), JSon::Int(12)),
            ("b".into(), JSon::String("ลุงหมู".into())),
            ("c".into(), JSon::Object(inner)),
            ("d".into(), JSon::Boolean(true)),
            ("e".into(), JSon::Null),
            (
                "g".into(),
                JSon::Array(JArray::build([JSon::Int(1), JSon::Int(2), JSon::Int(3)])),
            ),
            ("h".into(), JSon::Boolean(false)),
        ]);
        assert_eq!(
            obj.to_string(),
            "{\"a\":12, \"b\":\"ลุงหมู\", \"c\":{\"d\":33, \"e\":\"Hello\"}, \"d\":true, \"e\":null, \"g\":[1, 2, 3], \"h\":false}"
        );
    }

    #[test]
    fn array_to_string_and_lookup() {
        let arr = JArray::build([JSon::Int(12), JSon::String("Moo".into())]);
        assert_eq!(arr.to_string(), "[12, \"Moo\"]");
        assert_eq!(arr.size(), 2);
        assert_eq!(arr.get(1), Some(&JSon::String("Moo".into())));
        assert_eq!(arr.get(3), None);
    }

    // ---- parse ----

    #[test]
    fn parse_primitives() {
        assert_eq!(JSon::parse("true").unwrap(), JSon::Boolean(true));
        assert_eq!(JSon::parse("false").unwrap(), JSon::Boolean(false));
        assert_eq!(JSon::parse("null").unwrap(), JSon::Null);
        assert_eq!(JSon::parse("42").unwrap(), JSon::Int(42));
        assert_eq!(JSon::parse("-100").unwrap(), JSon::Int(-100));
        assert_eq!(JSon::parse("+7").unwrap(), JSon::Int(7));
        assert_eq!(JSon::parse("3.5").unwrap(), JSon::Double(3.5));
        assert_eq!(JSon::parse("2e3").unwrap(), JSon::Double(2000.0));
        assert_eq!(JSon::parse("1.5E-2").unwrap(), JSon::Double(0.015));
        assert_eq!(JSon::parse("\"hi\"").unwrap(), JSon::String("hi".into()));
        // Large number promotes to Long.
        assert_eq!(JSon::parse("9999999999").unwrap(), JSon::Long(9999999999));
    }

    #[test]
    fn parse_int_overflows_to_long() {
        assert_eq!(JSon::parse("2147483648").unwrap(), JSon::Long(2147483648));
        assert_eq!(JSon::parse("2147483647").unwrap(), JSon::Int(2147483647));
    }

    #[test]
    fn parse_string_escapes() {
        assert_eq!(
            JSon::parse(r#""a\nb\t\"\\""#).unwrap(),
            JSon::String("a\nb\t\"\\".into())
        );
        assert_eq!(
            JSon::parse(r#""\u0041\u00e9""#).unwrap(),
            JSon::String("\u{0041}\u{00E9}".into())
        );
        assert_eq!(
            JSon::parse(r#""\u0e15""#).unwrap(),
            JSon::String("\u{0E15}".into())
        );
    }

    #[test]
    fn parse_nested() {
        let js = r#"{"a":1,"b":[true,null,"x"],"c":{"d":2.5}}"#;
        let v = JSon::parse(js).unwrap();
        assert_eq!(
            v,
            JSon::Object(JObject::build(&[
                ("a".into(), JSon::Int(1)),
                (
                    "b".into(),
                    JSon::Array(JArray::build([
                        JSon::Boolean(true),
                        JSon::Null,
                        JSon::String("x".into()),
                    ]))
                ),
                (
                    "c".into(),
                    JSon::Object(JObject::build(&[("d".into(), JSon::Double(2.5))]))
                ),
            ]))
        );
    }

    #[test]
    fn parse_round_trips_to_string() {
        let v = JSon::parse(r#"{"k":"v","n":[1,2,3]}"#).unwrap();
        // `to_string` inserts ", " separators, so compare a re-parse of the
        // rendered output for stability rather than byte-identity.
        assert_eq!(JSon::parse(&v.to_string()).unwrap(), v);
    }

    #[test]
    fn parse_trailing_content_ignored() {
        // The source parses a single top-level value and stops.
        assert_eq!(JSon::parse("123 junk").unwrap(), JSon::Int(123));
    }

    #[test]
    fn parse_errors() {
        assert!(JSon::parse("").is_err());
        assert!(JSon::parse("{").is_err());
        assert!(JSon::parse("{\"a\" 1}").is_err()); // missing ':'
        assert!(JSon::parse("{\"a\":1").is_err()); // missing '}'
        assert!(JSon::parse("[1,2").is_err()); // missing ']'
        assert!(JSon::parse("\"unterminated").is_err());
        assert!(JSon::parse("01").is_err()); // leading zero
        assert!(JSon::parse("tru").is_err()); // bad literal
                                              // Trailing content after a value is ignored (single top-level parse).
        assert_eq!(JSon::parse("123x").unwrap(), JSon::Int(123));
    }

    #[test]
    fn parse_leading_zero_rejected() {
        assert!(JSon::parse("0").is_ok());
        assert!(JSon::parse("01").is_err());
    }

    // ---- JObject update/lookup ----

    #[test]
    fn object_add_remove_update() {
        let o = JObject::build(&[("a".into(), JSon::Int(1))]);
        let o2 = o.add("b", JSon::Int(2));
        assert_eq!(o2.len(), 2);
        assert_eq!(o2.get("b"), Some(&JSon::Int(2)));
        // Original is immutable.
        assert_eq!(o.len(), 1);

        let o3 = o2.remove("a");
        assert_eq!(o3.get("a"), None);
        assert_eq!(o3.get("b"), Some(&JSon::Int(2)));

        let o4 = o3.update("b", None);
        assert!(o4.is_empty());
        let o5 = o4.update("c", Some(JSon::Boolean(true)));
        assert_eq!(o5.get("c"), Some(&JSon::Boolean(true)));
    }

    #[test]
    fn object_merge_right_wins() {
        let a = JObject::build(&[("x".into(), JSon::Int(1)), ("only_a".into(), JSon::Int(0))]);
        let b = JObject::build(&[("x".into(), JSon::Int(9)), ("only_b".into(), JSon::Int(0))]);
        let m = a.merge(&b);
        assert_eq!(m.get("x"), Some(&JSon::Int(9)));
        assert_eq!(m.get("only_a"), Some(&JSon::Int(0)));
        assert_eq!(m.get("only_b"), Some(&JSon::Int(0)));
    }

    #[test]
    fn object_filter_keys() {
        let o = JObject::build(&[
            ("a1".into(), JSon::Int(1)),
            ("b2".into(), JSon::Int(2)),
            ("a3".into(), JSon::Int(3)),
        ]);
        let f = o.filter_keys(|k| k.starts_with('a'));
        assert_eq!(f.keys(), vec!["a1".to_string(), "a3".to_string()]);
    }

    #[test]
    fn apply_str_silent_vs_checked() {
        let o = JObject::build(&[("a".into(), JSon::Int(1))]);
        assert_eq!(o.apply_str("a").unwrap(), JSon::Int(1));
        assert_eq!(o.apply_str("missing").unwrap(), JSon::Null);

        let c = JObject::checked_keys(&[("a".into(), JSon::Int(1))]);
        assert!(c.check_keys());
        assert_eq!(c.apply_str("a").unwrap(), JSon::Int(1));
        assert!(c.apply_str("missing").is_err());
    }

    #[test]
    fn get_array_and_object_fallbacks() {
        let o = JObject::build(&[
            ("arr".into(), JSon::Array(JArray::build([JSon::Int(1)]))),
            ("obj".into(), JSon::Object(JObject::empty())),
            ("not_arr".into(), JSon::Int(5)),
            ("not_obj".into(), JSon::String("x".into())),
        ]);
        assert_eq!(o.get_array("arr").size(), 1);
        assert!(o.get_object("obj").is_empty());
        // Silent fallbacks for mistyped / missing.
        assert!(o.get_array("not_arr").is_empty());
        assert!(o.get_object("not_obj").is_empty());
        assert!(o.get_array("missing").is_empty());
        assert!(o.get_object("missing").is_empty());
    }

    #[test]
    #[should_panic(expected = "Key not found: missing")]
    fn checked_get_array_missing_panics() {
        let c = JObject::checked_keys(&[("a".into(), JSon::Int(1))]);
        let _ = c.get_array("missing");
    }

    #[test]
    #[should_panic(expected = "expected JArray")]
    fn checked_get_array_mistyped_panics() {
        let c = JObject::checked_keys(&[("a".into(), JSon::Int(1))]);
        let _ = c.get_array("a");
    }

    // ---- nav / pp / pprint ----

    #[test]
    fn nav_str_returns_null_for_non_object_or_missing() {
        let o = JObject::build(&[("a".into(), JSon::Int(7))]);
        assert_eq!(JSon::Object(o.clone()).nav_str("a"), JSon::Int(7));
        assert_eq!(JSon::Object(o).nav_str("missing"), JSon::Null);
        assert_eq!(JSon::Int(1).nav_str("a"), JSon::Null);
    }

    #[test]
    fn nav_int_returns_null_for_non_array_or_oob() {
        let a = JArray::build([JSon::Int(1), JSon::Int(2)]);
        assert_eq!(JSon::Array(a.clone()).nav_int(1), JSon::Int(2));
        assert_eq!(JSon::Array(a).nav_int(5), JSon::Null);
        assert_eq!(JSon::Object(JObject::empty()).nav_int(0), JSon::Null);
    }

    #[test]
    fn nav_chains_like_tilde_great() {
        // {"flash": {"msg": "hi"}}
        let inner = JObject::build(&[("msg".into(), JSon::String("hi".into()))]);
        let outer = JObject::build(&[("flash".into(), JSon::Object(inner))]);
        assert_eq!(
            JSon::Object(outer).nav_str("flash").nav_str("msg"),
            JSon::String("hi".into())
        );
    }

    #[test]
    fn pp_sorts_keys_compactly() {
        let o = JObject::build(&[
            ("b".into(), JSon::Int(2)),
            ("a".into(), JSon::String("x".into())),
        ]);
        // pp sorts keys: a, b -> {"a":"x", "b":2}
        assert_eq!(JSon::Object(o.clone()).pp(), "{\"a\":\"x\", \"b\":2}");
        // Non-objects fall back to to_string.
        assert_eq!(JSon::Int(5).pp(), "5");
    }

    #[test]
    fn pprint_compact_when_short() {
        let o = JObject::build(&[("a".into(), JSon::Int(1))]);
        assert_eq!(JSon::Object(o).pprint(), "{\"a\": 1}");
    }

    #[test]
    fn pprint_expands_when_long() {
        let inner = JObject::build(&[(
            "key".into(),
            JSon::String("a fairly long string value to force expansion".into()),
        )]);
        let o = JObject::build(&[
            ("field_one".into(), JSon::Object(inner)),
            ("field_two".into(), JSon::Int(2)),
        ]);
        let out = JSon::Object(o).pprint();
        // Expanded form has newlines + 2-space indent for members.
        assert!(out.contains('\n'), "long object must expand: {out}");
        assert!(out.starts_with('{') && out.ends_with('}'));
        assert!(out.contains("  \"field_one\""));
        assert!(out.contains("  \"field_two\""));
    }

    #[test]
    fn as_object_as_array_fallbacks() {
        let o = JObject::build(&[("a".into(), JSon::Int(1))]);
        assert_eq!(JSon::Object(o.clone()).as_object(), o);
        assert!(JSon::Int(1).as_object().is_empty());
        assert!(JSon::Int(1).as_array().is_empty());
        let checked = JSon::Object(o).as_checked_object();
        assert!(checked.check_keys());
    }

    // ---- ParamsBag on JObject ----

    #[test]
    fn jobject_is_a_params_bag() {
        let o = JObject::build(&[
            ("name".into(), JSon::String("Ada".into())),
            ("age".into(), JSon::Int(36)),
            ("score".into(), JSon::String("3,5".into())),
            ("flag".into(), JSon::Boolean(true)),
        ]);
        assert!(o.contains("name"));
        assert!(!o.contains("missing"));
        assert_eq!(o.get_string("name", ""), "Ada");
        assert_eq!(o.get_int("age", 0), 36);
        assert_eq!(o.get_int("missing", 42), 42);
        // optDouble uses scanOptDouble (trims + strips commas), so "3,5" -> 35.
        assert_eq!(o.get_double("score", 0.0), 35.0);
        assert!(o.get_bool("flag", false));
    }

    // ---- JSCodec / StdCodecs ----

    #[test]
    fn string_codec_round_trip() {
        let enc = StringCodec::encode(&"hello".to_string());
        assert_eq!(enc, JSon::String("hello".into()));
        assert_eq!(StringCodec::decode(&enc), "hello".to_string());
        // decode of a non-string uses to_string.
        assert_eq!(StringCodec::decode(&JSon::Int(5)), "5".to_string());
    }

    #[test]
    fn option_codec_round_trip() {
        assert_eq!(
            OptionCodec::<StringCodec>::encode(&Some("a".to_string())),
            JSon::String("a".into())
        );
        assert_eq!(
            OptionCodec::<StringCodec>::encode(&None::<String>),
            JSon::Null
        );
        assert_eq!(
            OptionCodec::<StringCodec>::decode(&JSon::String("a".into())),
            Some("a".to_string())
        );
        assert_eq!(
            OptionCodec::<StringCodec>::decode(&JSon::Null),
            None::<String>
        );
    }

    #[test]
    fn codec_seq_round_trip() {
        let arr = StringCodec::encode_seq(vec!["a".to_string(), "b".to_string()]);
        let a = match &arr {
            JSon::Array(a) => a,
            _ => panic!("expected array"),
        };
        assert_eq!(a.size(), 2);
        let dec = StringCodec::decode_seq(a);
        assert_eq!(dec, vec!["a".to_string(), "b".to_string()]);
    }
}
