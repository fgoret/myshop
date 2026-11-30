//! Exception types ported from spider6 `misc.SpiderException` / `DbException` /
//! `DebugException`. These are the "application" errors the date/time code
//! throws for unparseable input.

use std::fmt;

/// Base application exception. Mirrors `misc.SpiderException(msg: String)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpiderException {
    pub msg: String,
}

impl SpiderException {
    pub fn new(msg: impl Into<String>) -> Self {
        Self { msg: msg.into() }
    }
}

impl fmt::Display for SpiderException {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.msg)
    }
}

impl std::error::Error for SpiderException {}

/// Mirrors `misc.DbException(msg: String)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DbException {
    pub msg: String,
}

impl DbException {
    pub fn new(msg: impl Into<String>) -> Self {
        Self { msg: msg.into() }
    }
}

impl fmt::Display for DbException {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.msg)
    }
}

impl std::error::Error for DbException {}

/// Mirrors `misc.DebugException(message: String)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DebugException {
    pub message: String,
}

impl DebugException {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl fmt::Display for DebugException {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.message)
    }
}

impl std::error::Error for DebugException {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spider_exception_carries_message() {
        let e = SpiderException::new("boom".to_string());
        assert_eq!(e.msg, "boom");
        assert_eq!(e.to_string(), "boom");
        assert_eq!(e, SpiderException::new("boom"));
    }

    #[test]
    fn db_and_debug_exceptions_carry_message() {
        assert_eq!(DbException::new("db down").msg, "db down");
        assert_eq!(DebugException::new("trace").message, "trace");
    }
}
