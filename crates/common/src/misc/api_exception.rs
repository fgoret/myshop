//! API error codes and the `ApiException` type, ported from spider6
//! `misc.ApiException` (the `ApiConstants` object + `ApiException` case class).

/// API status/field constants. Mirrors the `ApiConstants` object.
#[allow(non_snake_case)]
pub mod ApiConstants {
    /// Other error.
    pub const OTHER: i32 = 0;
    /// Invalid / expired session.
    pub const INVALID_SESSION: i32 = 1;
    /// Login error.
    pub const INVALID_LOGIN: i32 = 2;
    /// Bad API request (program bug).
    pub const INVALID_REQUEST: i32 = 3;
    /// Access rights problem: user can't do operation.
    pub const INVALID_ACCESS: i32 = 4;
    /// Wrong id sent to a request (program bug).
    pub const BAD_ID: i32 = 5;
    /// No data to send back.
    pub const EMPTY: i32 = 6;
    /// Bad configuration.
    pub const CONFIGURATION_BUG: i32 = 7;

    pub const OK: &str = "ok";
    pub const ERROR: &str = "error";
    pub const MSG: &str = "msg";
    pub const DATA: &str = "data";
    pub const STATUS: &str = "status";
}

/// An API error carrying a numeric `code` and a `msg`. Mirrors
/// `case class ApiException(code, msg)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApiException {
    pub code: i32,
    pub msg: String,
}

impl ApiException {
    /// Construct an `ApiException`. Mirrors `ApiException(code, msg)`.
    pub fn new(code: i32, msg: impl Into<String>) -> Self {
        Self {
            code,
            msg: msg.into(),
        }
    }
}

impl std::fmt::Display for ApiException {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.msg)
    }
}

impl std::error::Error for ApiException {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constants_match_source() {
        assert_eq!(ApiConstants::OTHER, 0);
        assert_eq!(ApiConstants::INVALID_LOGIN, 2);
        assert_eq!(ApiConstants::CONFIGURATION_BUG, 7);
        assert_eq!(ApiConstants::OK, "ok");
        assert_eq!(ApiConstants::ERROR, "error");
        assert_eq!(ApiConstants::STATUS, "status");
        assert_eq!(ApiConstants::DATA, "data");
    }

    #[test]
    fn carries_code_and_msg() {
        let e = ApiException::new(ApiConstants::INVALID_REQUEST, "bad");
        assert_eq!(e.code, 3);
        assert_eq!(e.msg, "bad");
        assert_eq!(e.to_string(), "bad");
    }
}
