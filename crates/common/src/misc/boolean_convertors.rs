//! Boolean / "Y"-"N" / 0-1 conversions, ported from spider6
//! `misc.BooleanConvertors`.
//!
//! The source defines extension methods on `Boolean`, `String` and `Int`; Rust
//! exposes them as free functions. Unrecognized inputs throw a
//! [`SpiderException`], matching the source.

use crate::misc::SpiderException;

/// `true` → `"Y"`, `false` → `"N"`. Mirrors the `Boolean.toYN` extension.
pub fn to_yn(b: bool) -> &'static str {
    if b {
        "Y"
    } else {
        "N"
    }
}

/// `true` → `1`, `false` → `0`. Mirrors the `Boolean.toInt` extension.
pub fn bool_to_int(b: bool) -> i32 {
    if b {
        1
    } else {
        0
    }
}

/// Parse a string as a boolean. Accepted: `"Y"|"y"|"true"|"TRUE"` → true,
/// `"N"|"n"|"false"|"FALSE"` → false. Mirrors the `String.toBoolean`
/// extension.
pub fn string_to_boolean(s: &str) -> Result<bool, SpiderException> {
    match s {
        "Y" | "y" | "true" | "TRUE" => Ok(true),
        "N" | "n" | "false" | "FALSE" => Ok(false),
        _ => Err(SpiderException::new(format!(
            "Invalid String to Boolean: |{s}|"
        ))),
    }
}

/// Convert an int to a boolean. Accepted: `1` → true, `0` → false. Mirrors the
/// `Int.toBoolean` extension.
pub fn int_to_boolean(i: i32) -> Result<bool, SpiderException> {
    match i {
        1 => Ok(true),
        0 => Ok(false),
        _ => Err(SpiderException::new(format!(
            "Invalid Int to Boolean: |{i}|"
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn yn_and_int() {
        assert_eq!(to_yn(true), "Y");
        assert_eq!(to_yn(false), "N");
        assert_eq!(bool_to_int(true), 1);
        assert_eq!(bool_to_int(false), 0);
    }

    #[test]
    fn string_to_boolean_parses() {
        assert!(string_to_boolean("Y").unwrap());
        assert!(string_to_boolean("y").unwrap());
        assert!(string_to_boolean("true").unwrap());
        assert!(string_to_boolean("TRUE").unwrap());
        assert!(!string_to_boolean("N").unwrap());
        assert!(!string_to_boolean("false").unwrap());
        assert!(string_to_boolean("maybe").is_err());
    }

    #[test]
    fn int_to_boolean_parses() {
        assert!(int_to_boolean(1).unwrap());
        assert!(!int_to_boolean(0).unwrap());
        assert!(int_to_boolean(2).is_err());
    }
}
