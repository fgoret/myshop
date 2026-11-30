//! Development-time source/value introspection, ported from spider6
//! `misc.Debug`.
//!
//! The Scala version is a `scala.quoted` macro that captures both the source
//! text of an expression and its value. Rust approximates this cheaply: the
//! call site supplies the source label (often `stringify!(expr)`) and a value;
//! [`pos_in_file`] mirrors the macro's `file:line` reporting via the built-in
//! `file!`/`line!`.

use crate::misc::exception::DebugException;

/// The call-site position as `"file:line"`. Mirrors `Debug.posInFile()`.
pub fn pos_in_file() -> String {
    format!("{}:{}", file!(), line!())
}

/// Print a labelled value (source + value) to stdout. Mirrors `Debug.puts`.
pub fn puts<T: std::fmt::Debug>(src: &str, value: &T) {
    println!("{}\n{} = {:?}\n", pos_in_file(), src, value);
}

/// Build a [`DebugException`] carrying a labelled value. Mirrors `Debug.raise`,
/// which throws a `DebugException` of the same `pos\n src = value` shape.
pub fn raise<T: std::fmt::Debug>(src: &str, value: &T) -> DebugException {
    DebugException::new(format!("{}\n{} = {:?}", pos_in_file(), src, value))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pos_in_file_has_location() {
        let p = pos_in_file();
        assert!(p.contains(".rs"), "expected a .rs file path, got {p}");
        assert!(p.contains(':'), "expected file:line, got {p}");
    }

    #[test]
    fn raise_captures_label_and_value() {
        let x = 17;
        let e = raise("x", &x);
        assert!(e.message.contains("x = 17"));
        assert!(e.message.contains(".rs"));
    }
}
