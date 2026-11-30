//! Login identity + processors, ported from spider6 `misc.LoggedIn`.
//!
//! Mirrors the source `object LoggedIn`, which holds:
//!
//! - `Result = Either[Validation, User]` — a successful login carries a
//!   `User`; a failed login carries a `Validation` with the reason(s).
//! - `case class User` — the logged-in identity.
//! - `abstract class Processor(fldName, fldPassword)` — the abstract login
//!   handler, keyed by its two labelled form fields (name + password).
//! - `case class Unconfigured` — the default handler, which reports the site
//!   as missing a login configuration.
//!
//! The source's `logIn` signature is `(siteName, employeeNumber, password)`.
//! HR-auth processors (e.g. `models.hr.LoginWithHR`) open the per-site HR
//! database from `siteName` via `models.hr.HRDatabase`. Because that
//! site→database resolver is not part of `misc`, this port passes the already
//! opened HR [`Database`] through to `log_in` (as `dbHR` in the source's
//! `HRDatabase(siteName) { dbHR => … }` block); `site_name` is retained for
//! the handlers that build messages from it (as `Unconfigured` does).

use crate::database::connection::Database;
use crate::framework::validation::Validation;
use crate::misc::exception::DbException;

/// Mirrors `LoggedIn.Result = Either[Validation, User]`. `Ok(User)` on
/// success, `Err(Validation)` on failure.
pub type Result = std::result::Result<User, Validation>;

/// Mirrors `LoggedIn.User`. A logged-in identity.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct User {
    /// Mirrors `employeeNumber`.
    pub employee_number: String,
    /// Mirrors `fullName`.
    pub full_name: String,
    /// Mirrors `accessLevelCode`.
    pub access_level_code: String,
    /// Mirrors `accessibleModules`.
    pub accessible_modules: Vec<String>,
    /// Mirrors `externalEmployee`.
    pub external_employee: bool,
}

impl User {
    /// All-default user. Mirrors `LoggedIn.User()` (every field has a default).
    pub fn new() -> Self {
        Self::default()
    }
}

/// Mirrors the source's `abstract class
/// Processor(val fldName: String, val fldPassword: String)`. A login handler
/// bound to two labelled form fields (name + password).
///
/// `log_in` mirrors `def logIn(siteName, employeeNumber, password): Result`:
/// it receives the already-opened per-site HR database (`dbHR` in the source,
/// which `HRDatabase(siteName) { dbHR => … }` provides) and returns
/// `Result<LoggedIn::Result, DbException>` — the outer `Err` models the
/// source's unchecked `DbException` throw; the inner value is the
/// success/failure `Either`.
pub trait Processor {
    /// The labelled name field. Mirrors `val fldName`.
    fn fld_name(&self) -> &str;
    /// The labelled password field. Mirrors `val fldPassword`.
    fn fld_password(&self) -> &str;
    /// Mirrors `logIn(siteName, employeeNumber, password)`.
    fn log_in(
        &mut self,
        site_name: &str,
        hr_db: &mut Database,
        employee_number: &str,
        password: &str,
    ) -> std::result::Result<Result, DbException>;
}

/// Mirrors `case class Unconfigured(override val fldName, override val
/// fldPassword) extends Processor`. The default login handler: it never reads
/// the database and always reports the site as missing a login configuration.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Unconfigured {
    fld_name: String,
    fld_password: String,
}

impl Unconfigured {
    /// Construct with the two labelled field names. Mirrors the source
    /// `case class` apply.
    pub fn new(fld_name: impl Into<String>, fld_password: impl Into<String>) -> Self {
        Self {
            fld_name: fld_name.into(),
            fld_password: fld_password.into(),
        }
    }
}

impl Processor for Unconfigured {
    fn fld_name(&self) -> &str {
        &self.fld_name
    }
    fn fld_password(&self) -> &str {
        &self.fld_password
    }
    fn log_in(
        &mut self,
        site_name: &str,
        _hr_db: &mut Database,
        _employee_number: &str,
        _password: &str,
    ) -> std::result::Result<Result, DbException> {
        // Mirrors the source body: a fresh `Validation` tagged `""` with the
        // "$siteName is missing login configuration" message, returned as the
        // `Left` (failure) side.
        let mut errors = Validation::new();
        errors.add_pair("", &format!("{site_name} is missing login configuration"));
        Ok(Err(errors))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn user_defaults() {
        let u = User::new();
        assert!(u.employee_number.is_empty());
        assert!(u.accessible_modules.is_empty());
        assert!(!u.external_employee);
    }

    #[test]
    fn result_success_carries_user() {
        let user = User {
            employee_number: "E1".into(),
            ..Default::default()
        };
        let r: Result = Ok(user.clone());
        assert_eq!(r, Ok(user));
    }

    #[test]
    fn result_failure_carries_validation() {
        let mut v = Validation::new();
        v.add_pair("name", "bad");
        let r: Result = Err(v);
        assert!(matches!(r, Err(ref e) if e.has_errors()));
    }

    #[test]
    fn unconfigured_always_fails_with_missing_configuration() {
        let mut unconfigured = Unconfigured::new("user", "pass");
        let mut db = Database::empty();
        let outer = unconfigured
            .log_in("test", &mut db, "E1", "pw")
            .expect("Unconfigured never throws a DbException");
        let err = outer.expect_err("Unconfigured is always a failure");
        assert!(err.has_errors());
        // The source tags the message with `""`.
        assert_eq!(err.messages()[0].tag, "");
        assert_eq!(
            err.message_for_field(""),
            "test is missing login configuration"
        );
    }

    #[test]
    fn unconfigured_field_accessors_mirror_source() {
        let u = Unconfigured::new("nameFld", "pwFld");
        assert_eq!(Processor::fld_name(&u), "nameFld");
        assert_eq!(Processor::fld_password(&u), "pwFld");
    }
}
