//! Access levels, ported from spider6 `misc.AccessLevel`.
//!
//! Defines the "trust" of a user, used to limit access to history data.

/// Mirrors the `AccessLevel` enum (code + description per level).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccessLevel {
    Blocked,
    Regular,
    DptManager,
    Top,
}

impl AccessLevel {
    /// The code string. Mirrors the enum's `cde` field.
    pub fn code(&self) -> &'static str {
        match self {
            AccessLevel::Blocked => "0",
            AccessLevel::Regular => "1",
            AccessLevel::DptManager => "2",
            AccessLevel::Top => "3",
        }
    }

    /// The human-readable description. Mirrors the enum's `description` field.
    pub fn description(&self) -> &'static str {
        match self {
            AccessLevel::Blocked => "Blocked",
            AccessLevel::Regular => "Regular",
            AccessLevel::DptManager => "Dpt Manager",
            AccessLevel::Top => "Top",
        }
    }

    /// Decode a code string into an access level; unknown codes map to
    /// `Blocked`. Mirrors `AccessLevel.decode` (after `trim`).
    pub fn decode(cde: &str) -> AccessLevel {
        match cde.trim() {
            "1" => AccessLevel::Regular,
            "2" => AccessLevel::DptManager,
            "3" => AccessLevel::Top,
            _ => AccessLevel::Blocked,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decode_by_code() {
        assert_eq!(AccessLevel::decode("1"), AccessLevel::Regular);
        assert_eq!(AccessLevel::decode("2"), AccessLevel::DptManager);
        assert_eq!(AccessLevel::decode("3"), AccessLevel::Top);
        // Unknown / empty / non-matching codes all map to Blocked.
        assert_eq!(AccessLevel::decode("0"), AccessLevel::Blocked);
        assert_eq!(AccessLevel::decode(""), AccessLevel::Blocked);
        assert_eq!(AccessLevel::decode("9"), AccessLevel::Blocked);
    }

    #[test]
    fn decode_trims() {
        assert_eq!(AccessLevel::decode(" 1 "), AccessLevel::Regular);
    }

    #[test]
    fn code_and_description() {
        assert_eq!(AccessLevel::Top.code(), "3");
        assert_eq!(AccessLevel::Top.description(), "Top");
        assert_eq!(AccessLevel::DptManager.description(), "Dpt Manager");
    }
}
