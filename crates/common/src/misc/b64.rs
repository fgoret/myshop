//! Base64 utilities, ported from spider6 `misc.B64`.
//!
//! Mirrors `java.util.Base64.getEncoder` (standard alphabet, **with** `=`
//! padding) and `getDecoder` (standard, padding required). Decoding invalid
//! input surfaces `base64::DecodeError`, which `decode_string`/`decode_bytes`
//! map to a `SpiderException` to match the source's thrown
//! `IllegalArgumentException`.

use base64::engine::general_purpose::STANDARD;
use base64::Engine;

use crate::misc::SpiderException;

/// Standard-alphabet, padded Base64. Mirrors `misc.B64.encodeString`.
pub fn encode_string(s: &str) -> String {
    STANDARD.encode(s.as_bytes())
}

/// Standard-alphabet, padded Base64. Mirrors `misc.B64.encodeBytes`.
pub fn encode_bytes(s: &[u8]) -> String {
    STANDARD.encode(s)
}

/// Decode a Base64 string to UTF-8. Mirrors `misc.B64.decodeString` (default
/// charset UTF-8). Returns `Err` on invalid Base64 (source throws
/// `IllegalArgumentException`).
pub fn decode_string(b64_input: &str) -> Result<String, SpiderException> {
    let bytes = decode_bytes(b64_input)?;
    String::from_utf8(bytes).map_err(|e| SpiderException::new(e.to_string()))
}

/// Decode a Base64 string to raw bytes. Mirrors `misc.B64.decodeBytes`.
/// Returns `Err` on invalid Base64.
pub fn decode_bytes(s: &str) -> Result<Vec<u8>, SpiderException> {
    STANDARD
        .decode(s)
        .map_err(|e| SpiderException::new(format!("Invalid Base64: {}", e)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encode_string_ascii() {
        assert_eq!(encode_string("Hello World"), "SGVsbG8gV29ybGQ=");
        assert_eq!(encode_string(""), "");
    }

    #[test]
    fn encode_string_unicode_round_trips() {
        let original = "Scala 3 🚀";
        assert_eq!(decode_string(&encode_string(original)).unwrap(), original);
    }

    #[test]
    fn encode_bytes_raw() {
        assert_eq!(encode_bytes(&[0x48, 0x65, 0x6c, 0x6c, 0x6f]), "SGVsbG8=");
        assert_eq!(encode_bytes(&[]), "");
    }

    #[test]
    fn decode_string_valid() {
        assert_eq!(decode_string("SGVsbG8=").unwrap(), "Hello");
    }

    #[test]
    fn decode_string_invalid_errors() {
        assert!(decode_string("!!!invalid-base64!!!").is_err());
    }

    #[test]
    fn decode_bytes_valid() {
        assert_eq!(
            decode_bytes("VGVzdA==").unwrap(),
            vec![0x54, 0x65, 0x73, 0x74]
        );
    }

    #[test]
    fn decode_bytes_invalid_errors() {
        assert!(decode_bytes("***invalid***").is_err());
    }

    #[test]
    fn round_trip_preserves() {
        for s in ["simple", "with spaces & symbols!@#$%", "unicode: 🌍🔥", ""] {
            assert_eq!(decode_string(&encode_string(s)).unwrap(), s);
        }
        let cases: Vec<&[u8]> = vec![b"\x00\x01\xff", b"", b"mixed content"];
        for bytes in &cases {
            assert_eq!(decode_bytes(&encode_bytes(bytes)).unwrap(), *bytes);
        }
    }
}
