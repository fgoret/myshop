//! `OpenModel`, ported from spider6 `framework.OpenModel`.
//!
//! A string-only model, useful for data entry screens. Mirrors the source
//! semantics: values are stored as strings, `get_field` panics on a missing
//! key (listing the available keys), `set_field` stringifies arbitrary
//! values (joining a JSON array with the separator), and `merge` copies
//! another model's fields in.
//!
//! The fields are kept in **insertion order** (Rust `IndexMap`); spider6 used
//! an unordered `HashMap`, so `fields()` order is deterministic here and not
//! guaranteed there.

use std::fmt;

use indexmap::IndexMap;

use crate::framework::bag::Bag;
use crate::framework::json::{JObject, JSon};
use crate::framework::model::{Model, Value};

/// A model holding string values. Mirrors `class OpenModel extends Model`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenModel {
    attributes: IndexMap<String, String>,
    separator: String,
}

impl Default for OpenModel {
    fn default() -> Self {
        Self {
            attributes: IndexMap::new(),
            // The source's `var separator = ","`.
            separator: ",".into(),
        }
    }
}

impl OpenModel {
    /// Build from `(name, value)` pairs. Mirrors `OpenModel.apply(values*)`.
    pub fn from_pairs(pairs: &[(String, String)]) -> Self {
        let mut model = Self::default();
        for (name, value) in pairs {
            model.set_field(name, Value::String(value.clone()));
        }
        model
    }

    /// Build from a JSON object. Mirrors `OpenModel.apply(json)`: each value is
    /// stringified; a non-object input panics with a `SpiderException` message.
    pub fn from_json(js: &JSon) -> Self {
        match js {
            JSon::Object(obj) => {
                let mut model = Self::default();
                for (key, value) in obj.iter() {
                    model.set_field(key, Value::String(value.to_string()));
                }
                model
            }
            _ => panic!("OpenModel creation needs a JObject !"),
        }
    }

    /// The field separator, default `","`.
    pub fn separator(&self) -> &str {
        &self.separator
    }

    /// Set the field separator. Mirrors the `var separator = ","`.
    pub fn set_separator(&mut self, separator: &str) {
        self.separator = separator.to_string();
    }

    /// Set a default value only when the key is not already present. Mirrors
    /// `setFieldDefaultValue`.
    pub fn set_field_default_value(&mut self, name: &str, value: &str) {
        if !self.attributes.contains_key(name) {
            self.attributes.insert(name.to_string(), value.to_string());
        }
    }

    /// The name/value pairs in insertion order. Mirrors `fields`.
    pub fn fields(&self) -> Bag {
        self.attributes
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect()
    }

    /// Serialize to a JSON object. Mirrors `toJSon`.
    pub fn to_json(&self) -> JObject {
        let pairs: Vec<(String, JSon)> = self
            .fields()
            .iter()
            .map(|(k, v)| (k.clone(), JSon::String(v.clone())))
            .collect();
        JObject::build(&pairs)
    }

    /// True when there are no fields. Mirrors `isEmpty`.
    pub fn is_empty(&self) -> bool {
        self.attributes.is_empty()
    }

    /// Fetch a field as a string. Synonym for `get_field`. Mirrors `apply(name)`.
    pub fn apply(&self, name: &str) -> String {
        match self.get_field(name) {
            Value::String(s) => s,
            other => other.to_string(),
        }
    }

    /// Copy every field from `other` into this model. Mirrors `<<`.
    pub fn merge(&mut self, other: &OpenModel) {
        for (k, v) in other.fields() {
            self.set_field(&k, Value::String(v));
        }
    }

    /// Presence-checked field lookup: `Some(value)` when the key is set on
    /// this instance, `None` when absent — the panic-safe form of
    /// `get_field` (whose keys vary per instance).
    pub fn opt_field(&self, name: &str) -> Option<Value> {
        self.attributes.get(name).map(|v| Value::String(v.clone()))
    }
}

impl Model for OpenModel {
    fn get_field(&self, name: &str) -> Value {
        match self.attributes.get(name) {
            Some(v) => Value::String(v.clone()),
            None => {
                let mut keys: Vec<&str> = self.attributes.keys().map(|s| s.as_str()).collect();
                keys.sort();
                panic!(
                    "Open Model Key not found: {name}, available keys: {}",
                    keys.join(",")
                );
            }
        }
    }

    fn set_field(&mut self, name: &str, value: Value) {
        // Mirrors the source's `value match { case l: Seq[_] =>
        // l.mkString(separator); case _ => value.toString }`. For
        // `Model.Value` the `Seq` arm is effectively unreachable (a `JArray`
        // is a case class, not a `Seq`), so the observable behaviour is
        // `value.toString` — reproduced faithfully rather than "fixed".
        // `separator` is retained for API compatibility with the source.
        self.attributes.insert(name.to_string(), value.to_string());
    }
}

impl fmt::Display for OpenModel {
    /// Mirrors `OpenModel.toString`: pretty-printed, keys sorted.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut attrs: Vec<String> = self
            .fields()
            .iter()
            .map(|(k, v)| format!("{k} = {v}"))
            .collect();
        attrs.sort();
        let body = attrs.join(",\n");
        write!(f, "OpenModel(\n {body}\n)")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::framework::json::JArray;

    #[test]
    fn build_and_get() {
        let m =
            OpenModel::from_pairs(&[("name".into(), "Alice".into()), ("age".into(), "30".into())]);
        assert_eq!(m.get_field("name"), Value::String("Alice".into()));
        assert_eq!(m.apply("age"), "30");
        assert!(!m.is_empty());
    }

    #[test]
    #[should_panic(expected = "Open Model Key not found: missing")]
    fn missing_key_panics_and_lists_available() {
        let m = OpenModel::from_pairs(&[("a".into(), "1".into())]);
        let _ = m.get_field("missing");
    }

    #[test]
    fn set_field_default_only_when_absent() {
        let mut m = OpenModel::from_pairs(&[("a".into(), "x".into())]);
        m.set_field_default_value("a", "y");
        m.set_field_default_value("b", "z");
        assert_eq!(m.apply("a"), "x");
        assert_eq!(m.apply("b"), "z");
    }

    #[test]
    fn fields_preserves_insertion_order() {
        let m = OpenModel::from_pairs(&[("b".into(), "2".into()), ("a".into(), "1".into())]);
        assert_eq!(
            m.fields(),
            vec![("b".into(), "2".into()), ("a".into(), "1".into())]
        );
    }

    #[test]
    fn merge_copies_fields() {
        let mut a = OpenModel::from_pairs(&[("x".into(), "1".into())]);
        let b = OpenModel::from_pairs(&[("y".into(), "2".into()), ("x".into(), "9".into())]);
        a.merge(&b);
        assert_eq!(a.apply("y"), "2");
        assert_eq!(a.apply("x"), "9"); // later model wins
    }

    #[test]
    fn to_json_and_from_json_round_trip() {
        let m = OpenModel::from_pairs(&[("a".into(), "1".into()), ("b".into(), "hi".into())]);
        let obj = m.to_json();
        assert_eq!(obj.get("a"), Some(&JSon::String("1".into())));
        assert_eq!(obj.get("b"), Some(&JSon::String("hi".into())));
        let back = OpenModel::from_json(&JSon::Object(obj));
        assert_eq!(back.apply("a"), "1");
        assert_eq!(back.apply("b"), "hi");
    }

    #[test]
    #[should_panic(expected = "OpenModel creation needs a JObject")]
    fn from_json_requires_object() {
        let _ = OpenModel::from_json(&JSon::Array(JArray::empty()));
    }

    #[test]
    fn set_field_stringifies_value_faithfully() {
        // The source's `case l: Seq[_] => mkString(separator)` is unreachable
        // for Model.Value (JArray is not a Seq), so a JArray stringifies via
        // its own Display ("[1, 2]") rather than being joined.
        let mut m = OpenModel::default();
        m.set_field(
            "l",
            Value::Json(JSon::Array(JArray::build([JSon::Int(1), JSon::Int(2)]))),
        );
        assert_eq!(m.apply("l"), "[1, 2]");
        m.set_field("n", Value::Int(42));
        assert_eq!(m.apply("n"), "42");
    }

    #[test]
    fn separator_accessor() {
        let mut m = OpenModel::default();
        assert_eq!(m.separator(), ",");
        m.set_separator("|");
        assert_eq!(m.separator(), "|");
    }

    #[test]
    fn display_is_sorted_and_wrapped() {
        let m = OpenModel::from_pairs(&[("b".into(), "2".into()), ("a".into(), "1".into())]);
        assert_eq!(m.to_string(), "OpenModel(\n a = 1,\nb = 2\n)");
    }
}
