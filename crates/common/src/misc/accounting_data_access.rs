//! Accounting-data access door, ported from spider6
//! `misc.AccountingDataAccess` (batch 4 of the rust-port effort).
//!
//! A gate that decides whether an operation may proceed based on the user's
//! [`AccessLevel`].

use crate::misc::access_level::AccessLevel;

/// The access door state. Mirrors the `AccountingDataAccess` enum
/// (`Denied` / `Allowed`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccountingDataAccess {
    Denied,
    Allowed,
}

impl AccountingDataAccess {
    /// Mirrors the enum's `pass` field.
    pub fn pass(&self) -> bool {
        matches!(self, AccountingDataAccess::Allowed)
    }
}

/// A lock that requires a minimum [`AccessLevel`] to pass. Mirrors
/// `AccountingDataAccess.RequiredLevel`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RequiredLevel {
    min_level: AccessLevel,
}

impl RequiredLevel {
    /// Mirrors `RequiredLevel(minLevel)`.
    pub fn new(min_level: AccessLevel) -> Self {
        Self { min_level }
    }

    /// Mirrors `pass(userLevel)`: denied when the user level's code is
    /// lexically smaller than the required level's code (`"0"`..`"3"`).
    pub fn pass(&self, user_level: AccessLevel) -> AccountingDataAccess {
        if user_level.code() < self.min_level.code() {
            AccountingDataAccess::Denied
        } else {
            AccountingDataAccess::Allowed
        }
    }
}

/// Mirrors `AccountingDataAccess.mustBe(level)`.
pub fn must_be(level: AccessLevel) -> RequiredLevel {
    RequiredLevel::new(level)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pass_flag() {
        assert!(AccountingDataAccess::Allowed.pass());
        assert!(!AccountingDataAccess::Denied.pass());
    }

    #[test]
    fn required_level_gates() {
        let top = must_be(AccessLevel::Top);
        assert_eq!(top.pass(AccessLevel::Top), AccountingDataAccess::Allowed);
        assert_eq!(top.pass(AccessLevel::Regular), AccountingDataAccess::Denied);
        let reg = must_be(AccessLevel::Regular);
        assert_eq!(
            reg.pass(AccessLevel::DptManager),
            AccountingDataAccess::Allowed
        );
        assert_eq!(reg.pass(AccessLevel::Blocked), AccountingDataAccess::Denied);
    }
}
