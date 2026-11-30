//! A bag of `(String, String)` pairs, ported from spider6 `framework.Bag`.
//!
//! In spider6 `type Bag = Seq[(String, String)]`; the accompanying `object Bag`
//! offers `empty`, `mergeInto`, and `apply(JSon)`.

use crate::framework::json::{JObject, JSon};
use crate::misc::SpiderException;

/// An ordered collection of (key, value) string pairs. Mirrors `framework.Bag`.
pub type Bag = Vec<(String, String)>;

/// Mirrors `Bag.empty`.
pub fn empty() -> Bag {
    Vec::new()
}

/// Build a `Bag` from a JSON object: every field's value is stringified via its
/// `to_string`. Errors (mirrors the source's thrown `SpiderException`) if the
/// value is not a `JObject`. Mirrors `Bag.apply(js)`.
pub fn from_json(js: &JSon) -> Result<Bag, SpiderException> {
    match js {
        JSon::Object(obj) => Ok(bag_from_object(obj)),
        _ => Err(SpiderException::new(format!(
            "Invalid JSon for a bag: {js}"
        ))),
    }
}

fn bag_from_object(obj: &JObject) -> Bag {
    obj.iter()
        .map(|(k, v)| (k.clone(), v.to_string()))
        .collect()
}

/// Mirrors `Bag.mergeInto(b, elems*)`: drop any `b` entry whose key appears in
/// `elems`, then append `elems` (in order).
pub fn merge_into(b: &Bag, elems: &[(String, String)]) -> Bag {
    let keys: std::collections::HashSet<&str> = elems.iter().map(|(k, _)| k.as_str()).collect();
    let mut out: Bag = b
        .iter()
        .filter(|(k, _)| !keys.contains(k.as_str()))
        .cloned()
        .collect();
    out.extend(elems.iter().cloned());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pair(s: &str) -> (String, String) {
        (s.to_string(), s.to_string())
    }

    #[test]
    fn empty_is_empty() {
        assert!(empty().is_empty());
    }

    #[test]
    fn merge_into_adds_new_keys_and_replaces_existing() {
        let base: Bag = vec![pair("a"), pair("b"), pair("c")];
        let merged = merge_into(&base, &[pair("b"), pair("d")]);
        // "b" replaced (old dropped, new appended at end), order: a, c, b, d
        assert_eq!(
            merged.iter().map(|(k, _)| k.as_str()).collect::<Vec<_>>(),
            vec!["a", "c", "b", "d"]
        );
    }

    #[test]
    fn merge_into_empty_base() {
        let merged = merge_into(&empty(), &[pair("x")]);
        assert_eq!(merged, vec![(String::from("x"), String::from("x"))]);
    }

    #[test]
    fn from_json_stringifies_values() {
        let js =
            crate::framework::json::JSon::parse("{\"a\":12, \"b\":\"hi\", \"c\":true}").unwrap();
        let bag = from_json(&js).unwrap();
        assert_eq!(
            bag,
            vec![
                (String::from("a"), String::from("12")),
                (String::from("b"), String::from("hi")),
                (String::from("c"), String::from("true")),
            ]
        );
    }

    #[test]
    fn from_json_rejects_non_object() {
        let js = crate::framework::json::JSon::Int(5);
        assert!(from_json(&js).is_err());
    }
}
