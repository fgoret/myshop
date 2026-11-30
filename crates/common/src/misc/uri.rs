//! URL percent-encoding utilities, ported from spider6 `misc.URIUtils`.
//!
//! See <https://en.wikipedia.org/wiki/Percent-encoding>. `decode` turns
//! `+` into a space and resolves every `%XX` escape, then reinterprets the
//! byte sequence as UTF-8 (mirroring the source's `ISO-8859-1 -> UTF-8` step
//!, which lets a single percent-escape carry a whole Unicode code point's
//! UTF-8 bytes).

/// Decode percent-escapes and `+` into a UTF-8 string. Mirrors `URIUtils.decode`.
pub fn decode(s: &str) -> String {
    // `+` -> space first, then collect percent-encoded byte pairs.
    let mut out: Vec<u8> = Vec::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '+' {
            out.push(b' ');
        } else if c == '%' {
            // Grab up to two following characters. Only a valid `%XX` hex pair
            // is rewritten; everything else is kept literally, matching the
            // source regex which rewrites only valid `%XX`.
            let rest: Vec<char> = chars.by_ref().take(2).collect();
            match (rest.first().copied(), rest.get(1).copied()) {
                (Some(x), Some(y)) => match (hex_val(x), hex_val(y)) {
                    (Some(hi), Some(lo)) => out.push(hi * 16 + lo),
                    _ => {
                        out.push(b'%');
                        push_utf8(&mut out, x);
                        push_utf8(&mut out, y);
                    }
                },
                (Some(x), None) => {
                    out.push(b'%');
                    push_utf8(&mut out, x);
                }
                (None, _) => out.push(b'%'),
            }
        } else {
            push_utf8(&mut out, c);
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Append a char's UTF-8 bytes to the output buffer.
fn push_utf8(out: &mut Vec<u8>, c: char) {
    let mut buf = [0u8; 4];
    out.extend_from_slice(c.encode_utf8(&mut buf).as_bytes());
}

fn hex_val(c: char) -> Option<u8> {
    match c {
        '0'..='9' => Some((c as u8) - b'0'),
        'A'..='F' => Some((c as u8) - b'A' + 10),
        'a'..='f' => Some((c as u8) - b'a' + 10),
        _ => None,
    }
}

/// Encode a UTF-8 string, percent-encoding every byte that is not an
/// unreserved character (`A-Z a-z 0-9 - _ . ~`). Mirrors `URIUtils.encode`.
pub fn encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 3);
    for &b in s.as_bytes() {
        if matches!(b, b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push('%');
            out.push_str(&format!("{:02x}", b));
        }
    }
    out
}

/// TIS-620/UTF-8 decode — the source's `decodeTIS`. Used (later, in the API
/// layer) to recover a UTF-8 string from a percent-encoded query segment.
/// Identical to [`decode`] for valid UTF-8; kept distinct for source parity.
pub fn decode_tis(s: &str) -> String {
    decode(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decode_plus_and_hex() {
        assert_eq!(decode("a+b"), "a b");
        assert_eq!(decode("%41%42"), "AB");
        assert_eq!(decode("%41b"), "Ab");
    }

    #[test]
    fn decode_invalid_percent_kept() {
        // A lone '%' with no two hex digits is kept literally.
        assert_eq!(decode("100%"), "100%");
        assert_eq!(decode("%GG"), "%GG");
    }

    #[test]
    fn decode_utf8_escaped_bytes() {
        // 'ล' = E0 B8 A5 in UTF-8 -> percent escapes -> back to the char.
        let s = encode("ล");
        assert_eq!(decode(&s), "ล");
    }

    #[test]
    fn encode_unreserved_pass_through() {
        assert_eq!(encode("abc-123._~"), "abc-123._~");
        assert_eq!(encode("a b"), "a%20b");
        assert_eq!(encode("&="), "%26%3d");
    }

    #[test]
    fn encode_decode_round_trip() {
        for s in ["hello", "a b+c", "ไทย", "100%"] {
            assert_eq!(decode(&encode(s)), s);
        }
    }

    #[test]
    fn decode_tis_matches_decode() {
        assert_eq!(decode_tis("%41%42"), "AB");
    }
}
