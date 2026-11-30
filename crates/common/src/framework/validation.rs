//! `Validation` / `ValidationError` / `Level`, ported from spider6
//! `framework.Validation` (batch 4 of the rust-port effort).
//!
//! A `Validation` accumulates `ValidationError`s. The source `case class
//! Validation(var messages: Seq[ValidationError] = Seq())` mutates its own
//! message list; the chained `<<` operators are modelled here as
//! [`Validation::add`], [`Validation::add_pair`], and [`Validation::merge`],
//! each returning `&mut Self` so callers can chain.
//!
//! The two JSON codecs (`ValidationErrorCodec`, `ValidationCodec`) mirror the
//! source's `given JSCodec[...]` instances.

use std::fmt;

use crate::framework::json::{JArray, JObject, JSCodec, JSon};
use crate::framework::params_bag::ParamsBag;

/// Severity of a validation message. Mirrors `Validation.Level`
/// (`Error` / `Warning` / `Ok`), ordinals 0/1/2.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Error,
    Warning,
    Ok,
}

impl Level {
    /// The source's `ordinal`.
    pub fn ordinal(&self) -> i32 {
        match self {
            Level::Error => 0,
            Level::Warning => 1,
            Level::Ok => 2,
        }
    }
}

/// Mirrors the source's `Validation.int2Level(l)`: out-of-range (`< 0` or
/// `> 2`) maps to `Error`; otherwise the ordinal is interpreted directly.
pub fn int2_level(l: i32) -> Level {
    if !(0..=2).contains(&l) {
        Level::Error
    } else {
        match l {
            0 => Level::Error,
            1 => Level::Warning,
            _ => Level::Ok,
        }
    }
}

/// A single validation message. Mirrors `case class ValidationError`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidationError {
    pub tag: String,
    pub message: String,
    pub level: Level,
}

impl ValidationError {
    /// Mirrors `ValidationError(tag, message)` (level defaults to `Error`).
    pub fn new(tag: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            tag: tag.into(),
            message: message.into(),
            level: Level::Error,
        }
    }

    /// Mirrors `ValidationError(tag, message, level)`.
    pub fn with_level(tag: impl Into<String>, message: impl Into<String>, level: Level) -> Self {
        Self {
            tag: tag.into(),
            message: message.into(),
            level,
        }
    }
}

/// An accumulating container of validation errors. Mirrors
/// `case class Validation(var messages: Seq[ValidationError])`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Validation {
    messages: Vec<ValidationError>,
}

impl Validation {
    /// Empty validation. Mirrors `Validation.empty` / `Validation()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// Construct with an existing message list.
    pub fn with_messages(messages: Vec<ValidationError>) -> Self {
        Self { messages }
    }

    /// The accumulated messages.
    pub fn messages(&self) -> &[ValidationError] {
        &self.messages
    }

    /// Append one error. Mirrors `signalErrors(ve)` / the 3-arg `<<`.
    pub fn add(&mut self, tag: &str, message: &str, level: Level) -> &mut Self {
        self.messages
            .push(ValidationError::with_level(tag, message, level));
        self
    }

    /// Append one error at [`Level::Error`]. Mirrors the 2-tuple `<<`.
    pub fn add_pair(&mut self, tag: &str, message: &str) -> &mut Self {
        self.add(tag, message, Level::Error)
    }

    /// Merge another validation's messages in. Mirrors `<<(other: Validation)`.
    pub fn merge(&mut self, other: &Validation) -> &mut Self {
        self.messages.extend(other.messages.iter().cloned());
        self
    }

    /// True when any message is at [`Level::Error`]. Mirrors `hasErrors`.
    pub fn has_errors(&self) -> bool {
        self.messages.iter().any(|m| m.level == Level::Error)
    }

    /// True when there are no messages. Mirrors `isEmpty`.
    pub fn is_empty(&self) -> bool {
        self.messages.is_empty()
    }

    /// True when there is at least one message. Mirrors `isNotEmpty`.
    pub fn is_not_empty(&self) -> bool {
        !self.messages.is_empty()
    }

    /// True when a message's tag equals `fld` (case-sensitive). Mirrors
    /// `hasErrorForField`.
    pub fn has_error_for_field(&self, fld: &str) -> bool {
        self.messages.iter().any(|m| m.tag == fld)
    }

    /// The message for the first error whose tag is `fld`, else `""`.
    /// Mirrors `messageForField`.
    pub fn message_for_field(&self, fld: &str) -> String {
        self.messages
            .iter()
            .find(|m| m.tag == fld)
            .map(|m| m.message.clone())
            .unwrap_or_default()
    }

    /// All messages joined on one line, `"tag - message"` separated by `", "`.
    /// When empty, `"OK"` if `print_ok` else `""`. Mirrors `oneLine`.
    pub fn one_line(&self, print_ok: bool) -> String {
        if self.messages.is_empty() {
            return if print_ok { "OK".into() } else { String::new() };
        }
        self.messages
            .iter()
            .map(|m| format!("{} - {}", m.tag, m.message))
            .collect::<Vec<_>>()
            .join(", ")
    }
}

impl fmt::Display for Validation {
    /// Mirrors the source's overridden `toString`: a multi-line problem list,
    /// or an empty string when there are no messages.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.messages.is_empty() {
            return Ok(());
        }
        let mut out = String::from("Please correct the following problems:\n");
        for m in &self.messages {
            out.push_str("  * ");
            out.push_str(&m.message);
            out.push('\n');
        }
        write!(f, "{out}")
    }
}

/// JSON codec for [`ValidationError`]. Mirrors the source's
/// `given JSCodec[ValidationError]`.
pub struct ValidationErrorCodec;

impl JSCodec for ValidationErrorCodec {
    type Rec = ValidationError;

    fn encode(rec: &ValidationError) -> JSon {
        JSon::Object(JObject::build(&[
            ("tag".to_string(), JSon::String(rec.tag.clone())),
            ("message".to_string(), JSon::String(rec.message.clone())),
            ("level".to_string(), JSon::Int(rec.level.ordinal())),
        ]))
    }

    fn decode(js: &JSon) -> ValidationError {
        let obj = js.as_object();
        ValidationError {
            tag: obj.get_string("tag", ""),
            message: obj.get_string("message", ""),
            level: int2_level(obj.get_int("level", 0)),
        }
    }
}

/// JSON codec for [`Validation`]. Mirrors the source's `given JSCodec[Validation]`.
pub struct ValidationCodec;

impl JSCodec for ValidationCodec {
    type Rec = Validation;

    fn encode(rec: &Validation) -> JSon {
        JSon::Object(JObject::build(&[(
            "messages".to_string(),
            ValidationErrorCodec::encode_seq(rec.messages.clone()),
        )]))
    }

    fn decode(js: &JSon) -> Validation {
        let obj = js.as_object();
        let arr: &JArray = &obj.get_array("messages");
        Validation::with_messages(ValidationErrorCodec::decode_seq(arr))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn int2_level_bounds() {
        assert_eq!(int2_level(0), Level::Error);
        assert_eq!(int2_level(1), Level::Warning);
        assert_eq!(int2_level(2), Level::Ok);
        assert_eq!(int2_level(-1), Level::Error);
        assert_eq!(int2_level(3), Level::Error);
    }

    #[test]
    fn level_ordinals() {
        assert_eq!(Level::Error.ordinal(), 0);
        assert_eq!(Level::Warning.ordinal(), 1);
        assert_eq!(Level::Ok.ordinal(), 2);
    }

    #[test]
    fn add_merges_and_chains() {
        let mut v = Validation::new();
        assert!(v.is_empty());
        v.add("a", "msg a", Level::Warning).add_pair("b", "msg b");
        assert_eq!(v.messages().len(), 2);
        // has_error_for_field matches on `tag`, regardless of level.
        assert!(v.has_error_for_field("a"));
        assert!(v.has_error_for_field("b"));
        assert!(!v.has_error_for_field("c"));
        assert!(v.has_errors()); // "b" is an Error (add_pair default)
        assert_eq!(v.message_for_field("a"), "msg a");
        assert_eq!(v.message_for_field("c"), "");
    }

    #[test]
    fn merge_appends_other() {
        let mut a = Validation::new();
        a.add("x", "px", Level::Error);
        let mut b = Validation::new();
        b.add("y", "py", Level::Ok);
        a.merge(&b);
        assert_eq!(a.messages().len(), 2);
        assert!(a.is_not_empty());
    }

    #[test]
    fn to_string_is_a_problem_list() {
        let mut v = Validation::new();
        v.add("x", "one bad thing", Level::Error);
        v.add("y", "another", Level::Warning);
        assert_eq!(
            v.to_string(),
            "Please correct the following problems:\n  * one bad thing\n  * another\n"
        );
        assert_eq!(Validation::new().to_string(), "");
    }

    #[test]
    fn one_line_formats() {
        let mut v = Validation::new();
        v.add("x", "one bad thing", Level::Error);
        v.add("y", "another", Level::Warning);
        assert_eq!(v.one_line(false), "x - one bad thing, y - another");
        assert_eq!(v.one_line(true), "x - one bad thing, y - another");
        assert_eq!(Validation::new().one_line(false), "");
        assert_eq!(Validation::new().one_line(true), "OK");
    }

    #[test]
    fn error_codec_round_trip() {
        let rec = ValidationError::with_level("tag", "hello", Level::Warning);
        let js = ValidationErrorCodec::encode(&rec);
        let back = ValidationErrorCodec::decode(&js);
        assert_eq!(back, rec);
    }

    #[test]
    fn validation_codec_round_trip() {
        let mut v = Validation::new();
        v.add("a", "msg a", Level::Warning);
        v.add_pair("b", "msg b");
        let js = ValidationCodec::encode(&v);
        let back = ValidationCodec::decode(&js);
        assert_eq!(back.messages(), v.messages());
        // Confirm the encoded shape: {"messages":[{...},{...}]}
        assert!(js.to_string().contains("\"messages\""));
    }
}
