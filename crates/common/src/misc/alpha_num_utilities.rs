//! Natural (alphabetic-numeric) string ordering, ported from spider6
//! `misc.AlphaNumUtilities`.
//!
//! Unlike lexicographic order, embedded numbers compare by their *value* (so
//! `file2` comes before `file10`). Leading zeros are ignored (`item002` and
//! `item2` are equal on that segment); a Numeric chunk sorts before an Alpha
//! chunk at the same position.

use std::cmp::Ordering;

/// A contiguous run of either digits or non-digits.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Chunk {
    /// Digits with leading zeros stripped (an all-zero run becomes `"0"`).
    Numeric(String),
    /// A run of non-digit characters (original case preserved).
    Alpha(String),
}

/// Decompose `s` into alternating Numeric / Alpha chunks. Mirrors `break`.
fn break_str(s: &str) -> Vec<Chunk> {
    let chars: Vec<char> = s.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i].is_numeric() {
            let start = i;
            while i < chars.len() && chars[i].is_numeric() {
                i += 1;
            }
            let num: String = chars[start..i].iter().collect();
            let trimmed = num.trim_start_matches('0');
            let cleaned = if trimmed.is_empty() { "0" } else { trimmed };
            out.push(Chunk::Numeric(cleaned.to_string()));
        } else {
            let start = i;
            while i < chars.len() && !chars[i].is_numeric() {
                i += 1;
            }
            let sub: String = chars[start..i].iter().collect();
            out.push(Chunk::Alpha(sub));
        }
    }
    out
}

fn lt_chunks(ca: &[Chunk], cb: &[Chunk]) -> bool {
    match (ca.first(), cb.first()) {
        (None, None) => false,
        (None, Some(_)) => true,
        (Some(_), None) => false,
        (Some(c1), Some(c2)) => match (c1, c2) {
            (Chunk::Numeric(_), Chunk::Alpha(_)) => true,
            (Chunk::Alpha(_), Chunk::Numeric(_)) => false,
            (Chunk::Alpha(x), Chunk::Alpha(y)) => {
                if x == y {
                    lt_chunks(&ca[1..], &cb[1..])
                } else {
                    x < y
                }
            }
            (Chunk::Numeric(x), Chunk::Numeric(y)) => {
                if x.len() == y.len() {
                    if x == y {
                        lt_chunks(&ca[1..], &cb[1..])
                    } else {
                        x < y
                    }
                } else {
                    x.len() < y.len()
                }
            }
        },
    }
}

/// `true` if, under natural order, `a` sorts before `b`. Mirrors `lt`.
pub fn lt(a: &str, b: &str) -> bool {
    lt_chunks(&break_str(a), &break_str(b))
}

/// Natural-order comparator for sorting. Mirrors `ordering`
/// (`Ordering.fromLessThan(lt)`).
pub fn cmp(a: &str, b: &str) -> Ordering {
    if lt(a, b) {
        Ordering::Less
    } else if lt(b, a) {
        Ordering::Greater
    } else {
        Ordering::Equal
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_compare_by_value() {
        assert!(lt("file2", "file10"));
        assert!(!lt("file10", "file2"));
        let mut v = vec!["file10", "file2", "file1", "file9"];
        v.sort_by(|a, b| cmp(a, b));
        assert_eq!(v, vec!["file1", "file2", "file9", "file10"]);
    }

    #[test]
    fn leading_zeros_ignored() {
        // item002 and item2 are equal on the numeric segment.
        assert_eq!(cmp("item002", "item2"), Ordering::Equal);
        assert_eq!(cmp("item003", "item2"), Ordering::Greater);
    }

    #[test]
    fn numeric_chunk_sorts_before_alpha_at_same_position() {
        assert!(lt("a1", "ab")); // at position after "a": Numeric "1" < Alpha "b"
        assert!(!lt("ab", "a1"));
    }

    #[test]
    fn alpha_segments_compare_lexicographically() {
        assert!(lt("abc", "abd"));
        assert!(!lt("abd", "abc"));
        assert_eq!(cmp("abc", "abc"), Ordering::Equal);
    }

    #[test]
    fn shorter_is_before_longer_prefix() {
        assert!(lt("a", "ab"));
        assert!(!lt("ab", "a"));
    }

    #[test]
    fn empty_string_sorts_first() {
        assert!(lt("", "x"));
        assert!(!lt("x", ""));
    }
}
