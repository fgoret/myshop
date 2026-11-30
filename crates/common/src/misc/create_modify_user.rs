//! Created/modified audit fields, ported from spider6 `misc.CreateModifyUser`.
//!
//! The source is a mix-in `trait` that `TableWithUserTracking` objects carry;
//! this port captures the same state and the two derived operations (`setModifyTime`
//! and `createModifyMessage`) as a concrete struct. The corresponding user and
//! timestamp columns are populated by the ORM layer (ticket 07).

use chrono::NaiveDateTime;

use crate::framework::datetime_utils;
use crate::misc::access_control::AccessControl;

/// Audit-field holder: who created/modified a record and when. Mirrors the
/// `CreateModifyUser` trait's fields.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CreateModifyUser {
    /// Mirrors `createUserId`.
    pub create_user_id: i32,
    /// Mirrors `modifyUserId`.
    pub modify_user_id: i32,
    /// Mirrors `createUser`.
    pub create_user: Option<AccessControl>,
    /// Mirrors `modifyUser`.
    pub modify_user: Option<AccessControl>,
    /// Mirrors `dtCreation`.
    pub dt_creation: Option<NaiveDateTime>,
    /// Mirrors `dtLastEdit`.
    pub dt_last_edit: Option<NaiveDateTime>,
}

impl CreateModifyUser {
    /// All-default instance (zero ids, no users, no timestamps).
    pub fn new() -> Self {
        Self::default()
    }

    /// Stamp the audit fields from an access context. Mirrors `setModifyTime`.
    ///
    /// - `create_user_id` is set only for a new record.
    /// - `modify_user_id` is always set.
    /// - `dt_creation` is set only if not already set.
    /// - `dt_last_edit` is always set (to `time`, or now when `time` is `None`).
    pub fn set_modify_time(
        &mut self,
        access: &AccessControl,
        new_record: bool,
        time: Option<NaiveDateTime>,
    ) {
        if new_record {
            self.create_user_id = access.id;
        }
        self.modify_user_id = access.id;
        let now = datetime_utils::now();
        if self.dt_creation.is_none() {
            self.dt_creation = Some(time.unwrap_or(now));
        }
        self.dt_last_edit = Some(time.unwrap_or(now));
    }

    /// `"Created by: …, last modified by: … on …"`. Mirrors
    /// `createModifyMessage`.
    pub fn create_modify_message(&self) -> String {
        let cu = Self::fmt_user(&self.create_user);
        let mu = Self::fmt_user(&self.modify_user);
        let dt = self
            .dt_last_edit
            .map(datetime_utils::fmt_medium)
            .unwrap_or_default();
        let dt_create = self
            .dt_creation
            .map(|d| format!(" on {}", datetime_utils::fmt_medium(d)))
            .unwrap_or_default();
        format!("Created by: {cu}{dt_create}, last modified by: {mu} on {dt}")
    }

    fn fmt_user(u: &Option<AccessControl>) -> String {
        u.as_ref()
            .map(|u| format!("{} ({})", u.employee_number, u.short_name))
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    fn access(id: i32, emp: &str, short: &str) -> AccessControl {
        let mut a = AccessControl::empty();
        a.id = id;
        a.employee_number = emp.to_string();
        a.short_name = short.to_string();
        a
    }

    fn at(y: i32, mo: u32, d: u32, h: u32, mi: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(y, mo, d)
            .unwrap()
            .and_hms_opt(h, mi, 0)
            .unwrap()
    }

    #[test]
    fn set_modify_time_new_record_sets_both_ids_and_times() {
        let mut m = CreateModifyUser::new();
        let a = access(7, "EMP007", "Bob");
        m.set_modify_time(&a, true, Some(at(2024, 1, 2, 9, 30)));
        assert_eq!(m.create_user_id, 7);
        assert_eq!(m.modify_user_id, 7);
        assert_eq!(m.dt_creation, Some(at(2024, 1, 2, 9, 30)));
        assert_eq!(m.dt_last_edit, Some(at(2024, 1, 2, 9, 30)));
    }

    #[test]
    fn set_modify_time_edit_keeps_creation_and_updates_edit() {
        let mut m = CreateModifyUser::new();
        let a1 = access(7, "EMP007", "Bob");
        m.set_modify_time(&a1, true, Some(at(2024, 1, 2, 9, 0)));

        let a2 = access(9, "EMP009", "Amy");
        m.set_modify_time(&a2, false, Some(at(2024, 5, 3, 14, 0)));

        // create_user_id unchanged; modify_user_id updated.
        assert_eq!(m.create_user_id, 7);
        assert_eq!(m.modify_user_id, 9);
        // creation time preserved; last edit updated.
        assert_eq!(m.dt_creation, Some(at(2024, 1, 2, 9, 0)));
        assert_eq!(m.dt_last_edit, Some(at(2024, 5, 3, 14, 0)));
    }

    #[test]
    fn creation_time_not_overwritten_when_some() {
        let mut m = CreateModifyUser::new();
        let a = access(1, "EMP001", "A");
        m.set_modify_time(&a, false, Some(at(2024, 1, 1, 0, 0)));
        let first = m.dt_creation.unwrap();
        m.set_modify_time(&a, false, Some(at(2024, 2, 1, 0, 0)));
        assert_eq!(m.dt_creation, Some(first));
        assert_eq!(m.dt_last_edit, Some(at(2024, 2, 1, 0, 0)));
    }

    #[test]
    fn message_format() {
        let mut m = CreateModifyUser::new();
        let c = access(7, "EMP007", "Bob");
        let mo = access(9, "EMP009", "Amy");
        m.set_modify_time(&c, true, Some(at(2024, 1, 2, 9, 30)));
        m.dt_last_edit = Some(at(2024, 5, 3, 14, 0));
        m.create_user = Some(c);
        m.modify_user = Some(mo);

        let msg = m.create_modify_message();
        assert!(msg.starts_with("Created by: EMP007 (Bob) on "));
        assert!(msg.contains(", last modified by: EMP009 (Amy) on "));
        // "on <date> <time>" tail for the last edit.
        assert!(msg.ends_with(" on 03 May 24 14:00"), "got: {msg}");
    }

    #[test]
    fn message_omits_missing_users_and_times() {
        let m = CreateModifyUser::new();
        // No users, no times → names/seconds empty.
        let msg = m.create_modify_message();
        assert_eq!(msg, "Created by: , last modified by:  on ");
    }
}
