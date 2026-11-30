//! Access control, ported from spider6 `misc.AccessControl`.
//!
//! Models a user's rights to tasks and reports: per-task read-only / read-write
//! gates, a super-user override, internet access, and developer recognition.
//!
//! The source is a `trait` (mix-in) plus a companion `object` carrying an
//! `empty` instance and a nested `Level` enum. This port models the shared
//! state as a concrete [`AccessControl`] struct so the read/write predicates
//! are testable without the `database.DBModel` composition the source's
//! `EmptyAccess` uses (that plumbing arrives with the ORM, ticket 07).

use std::collections::HashSet;
use std::fmt;

use crate::framework::bag::Bag;
use crate::framework::report::ReportDescriptor;
use crate::misc::user_task::UserTask;

/// A task's access level for a user. Mirrors `AccessControl.Level`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    /// No access. Mirrors `Blocked` (code `""`).
    Blocked,
    /// Read only. Mirrors `ReadOnly` (code `"RO"`).
    ReadOnly,
    /// Read / write. Mirrors `ReadWrite` (code `"RW"`).
    ReadWrite,
}

impl Level {
    /// The code string. Mirrors the enum's `cde` field.
    pub fn code(&self) -> &'static str {
        match self {
            Level::Blocked => "",
            Level::ReadOnly => "RO",
            Level::ReadWrite => "RW",
        }
    }

    /// The human-readable description. Mirrors the enum's `description` field.
    pub fn description(&self) -> &'static str {
        match self {
            Level::Blocked => "No Access",
            Level::ReadOnly => "Read Only",
            Level::ReadWrite => "Read Write",
        }
    }

    /// Decode a code into a level; unknown codes map to `Blocked`. Mirrors
    /// `Level.apply`.
    pub fn decode(cde: &str) -> Level {
        match cde {
            "RO" => Level::ReadOnly,
            "RW" => Level::ReadWrite,
            _ => Level::Blocked,
        }
    }

    /// All levels, in declaration order. Mirrors `Level.all`.
    pub fn all() -> [Level; 3] {
        [Level::Blocked, Level::ReadOnly, Level::ReadWrite]
    }

    /// A `description -> code` bag. Mirrors `Level.bag`.
    pub fn bag() -> Bag {
        Level::all()
            .iter()
            .map(|l| (l.description().to_string(), l.code().to_string()))
            .collect()
    }
}

/// A user's access-control state. Mirrors the `AccessControl` trait's field
/// set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccessControl {
    /// Mirrors `id`.
    pub id: i32,
    /// Has internet access. Mirrors `internetAccess`.
    pub internet_access: bool,
    /// Administrator: same as full rights. Mirrors `superUser`.
    pub super_user: bool,
    /// The module's home task; everybody can see it. Mirrors `homeTask`.
    pub home_task: UserTask,
    /// Read-only task ids (space-separated). Mirrors `roTasksSet`.
    pub ro_tasks_set: String,
    /// Read/write task ids (space-separated). Mirrors `rwTasksSet`.
    pub rw_tasks_set: String,
    /// All module tasks. Mirrors `moduleTasks`.
    pub module_tasks: Vec<UserTask>,
    /// Accessible report names. Mirrors `reports`.
    pub reports: HashSet<String>,
    /// Mirrors `employeeNumber`.
    pub employee_number: String,
    /// Mirrors `fullName`.
    pub full_name: String,
    /// Mirrors `shortName`.
    pub short_name: String,
}

impl AccessControl {
    /// The empty/default control. Mirrors `AccessControl.empty`.
    pub fn empty() -> Self {
        Self {
            id: 0,
            internet_access: false,
            super_user: false,
            home_task: UserTask::top_home().clone(),
            ro_tasks_set: String::new(),
            rw_tasks_set: String::new(),
            module_tasks: Vec::new(),
            reports: HashSet::new(),
            employee_number: String::new(),
            full_name: String::new(),
            short_name: String::new(),
        }
    }

    /// Internet access, including the super-user override. Mirrors
    /// `internetAccessRight`.
    pub fn internet_access_right(&self) -> bool {
        self.internet_access || self.super_user
    }

    /// Read-only tasks. Mirrors `roTasks`.
    pub fn ro_tasks(&self) -> HashSet<UserTask> {
        self.tasks2_set(&self.ro_tasks_set)
    }

    /// Read/write tasks. Mirrors `rwTasks`.
    pub fn rw_tasks(&self) -> HashSet<UserTask> {
        self.tasks2_set(&self.rw_tasks_set)
    }

    /// Resolve a space-separated id string to the matching module tasks.
    /// Mirrors `tasks2Set`.
    pub fn tasks2_set(&self, tasks: &str) -> HashSet<UserTask> {
        tasks
            .split(' ')
            .filter_map(|t| self.module_tasks.iter().find(|m| m.id == t).cloned())
            .collect()
    }

    /// Serialize a task set back to sorted, space-joined ids. Mirrors
    /// `set2Tasks`.
    pub fn set2_tasks(&self, s: &HashSet<UserTask>) -> String {
        let mut ids: Vec<&str> = s.iter().map(|t| t.id.as_str()).collect();
        ids.sort();
        ids.join(" ")
    }

    /// Grant or revoke a task at the given level. Mirrors `setAccessLevel`.
    pub fn set_access_level(&mut self, task: UserTask, level: Level) {
        let ro = self.ro_tasks();
        let rw = self.rw_tasks();
        match level {
            Level::Blocked => {
                self.ro_tasks_set = self.set2_tasks(&remove_task(&ro, &task));
                self.rw_tasks_set = self.set2_tasks(&remove_task(&rw, &task));
            }
            Level::ReadOnly => {
                self.ro_tasks_set = self.set2_tasks(&add_task(ro, &task));
                self.rw_tasks_set = self.set2_tasks(&remove_task(&rw, &task));
            }
            Level::ReadWrite => {
                self.ro_tasks_set = self.set2_tasks(&remove_task(&ro, &task));
                self.rw_tasks_set = self.set2_tasks(&add_task(rw, &task));
            }
        }
    }

    /// Whether the user can write to a task. Mirrors `canWrite`.
    pub fn can_write(&self, t: &UserTask) -> bool {
        self.super_user || self.rw_tasks().contains(t)
    }

    /// Whether the user can read a task. Mirrors `canRead`.
    pub fn can_read(&self, t: &UserTask) -> bool {
        self.ro_tasks().contains(t)
            || *t == self.home_task
            || *t == *UserTask::top_home()
            || self.can_write(t)
    }

    /// Whether any of `tasks` is accessible. Mirrors
    /// `canAccess(tasks, needWrite, isInternalIp)`.
    pub fn can_access_tasks(
        &self,
        tasks: &HashSet<UserTask>,
        need_write: bool,
        is_internal_ip: bool,
    ) -> bool {
        if self.internet_access_right() || is_internal_ip {
            if need_write {
                tasks.iter().any(|t| self.can_write(t))
            } else {
                tasks.iter().any(|t| self.can_read(t))
            }
        } else {
            false
        }
    }

    /// Whether the user can access a report. Mirrors `canAccess(rpt)`.
    pub fn can_access_report(&self, rpt: &dyn ReportDescriptor) -> bool {
        self.super_user || self.reports.contains(rpt.rpt_name())
    }

    /// Tasks the user can write. Mirrors `computedTasksRW`.
    pub fn computed_tasks_rw(&self, all_tasks: &[UserTask]) -> Vec<UserTask> {
        all_tasks
            .iter()
            .filter(|t| self.can_write(t))
            .cloned()
            .collect()
    }

    /// Tasks the user can read but not write. Mirrors `computedTasksRO`.
    pub fn computed_tasks_ro(&self, all_tasks: &[UserTask]) -> Vec<UserTask> {
        all_tasks
            .iter()
            .filter(|t| self.can_read(t) && !self.can_write(t))
            .cloned()
            .collect()
    }

    /// The effective level for a task. Mirrors `accessLevel`.
    pub fn access_level(&self, task: &UserTask) -> Level {
        if self.can_write(task) {
            Level::ReadWrite
        } else if self.can_read(task) {
            Level::ReadOnly
        } else {
            Level::Blocked
        }
    }

    /// Recognised developers. Mirrors `isDeveloper`.
    pub fn is_developer(&self) -> bool {
        let up = self.employee_number.to_uppercase();
        up == "MPR0001" || up == "SEC18" || up == "SEC23"
    }
}

fn add_task(set: HashSet<UserTask>, task: &UserTask) -> HashSet<UserTask> {
    let mut s = set;
    s.insert(task.clone());
    s
}

fn remove_task(set: &HashSet<UserTask>, task: &UserTask) -> HashSet<UserTask> {
    let mut s = set.clone();
    s.remove(task);
    s
}

impl fmt::Display for AccessControl {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let ro: HashSet<String> = self.ro_tasks().iter().map(|t| t.id.clone()).collect();
        let rw: HashSet<String> = self.rw_tasks().iter().map(|t| t.id.clone()).collect();
        write!(
            f,
            "\nAccess Control:\n  employeeNumber = {}\n  fullName = {}\n  internetAccess = {}\n  moduleTasks = {:?}\n  roTasksSet = {}\n  rwTasksSet = {}\n  roTasks = {:?}\n  rwTasks = {:?}\n",
            self.employee_number,
            self.full_name,
            self.internet_access,
            self.module_tasks,
            self.ro_tasks_set,
            self.rw_tasks_set,
            ro,
            rw
        )
    }
}

impl Default for AccessControl {
    fn default() -> Self {
        Self::empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn task(id: &str) -> UserTask {
        UserTask::new(id, id)
    }

    /// A control with three module tasks and some grants.
    fn sample() -> AccessControl {
        let mut c = AccessControl::empty();
        c.module_tasks = vec![task("A"), task("B"), task("C")];
        c.ro_tasks_set = "A B".into();
        c.rw_tasks_set = "C".into();
        c
    }

    #[test]
    fn level_code_description_decode() {
        assert_eq!(Level::Blocked.code(), "");
        assert_eq!(Level::ReadOnly.code(), "RO");
        assert_eq!(Level::ReadWrite.code(), "RW");
        assert_eq!(Level::ReadOnly.description(), "Read Only");
        assert_eq!(Level::decode("RW"), Level::ReadWrite);
        assert_eq!(Level::decode("XX"), Level::Blocked);
        assert_eq!(
            Level::all(),
            [Level::Blocked, Level::ReadOnly, Level::ReadWrite]
        );
        let bag = Level::bag();
        assert_eq!(bag[0].1, "");
        assert_eq!(bag.len(), 3);
    }

    #[test]
    fn empty_defaults() {
        let c = AccessControl::empty();
        assert_eq!(c.id, 0);
        assert!(!c.internet_access);
        assert!(!c.super_user);
        assert_eq!(c.home_task.id, "TOP");
        assert!(c.module_tasks.is_empty());
        assert!(c.reports.is_empty());
    }

    #[test]
    fn tasks_resolve_against_module() {
        let c = sample();
        // Only ids present in module_tasks survive.
        let ro = c.tasks2_set("A B ZZZ");
        assert_eq!(ro.len(), 2);
        let ids: Vec<&str> = ro.iter().map(|t| t.id.as_str()).collect();
        assert!(ids.contains(&"A"));
        assert!(ids.contains(&"B"));
        // set2_tasks re-serialises sorted and space-joined.
        assert_eq!(c.set2_tasks(&c.ro_tasks()), "A B");
    }

    #[test]
    fn can_read_and_write() {
        let c = sample();
        assert!(c.can_read(&task("A"))); // RO
        assert!(c.can_read(&task("B"))); // RO
        assert!(c.can_read(&task("C"))); // RW implies read
        assert!(!c.can_read(&task("X"))); // ungranted task
        assert!(c.can_write(&task("C")));
        assert!(!c.can_write(&task("A")));
        // Home / top tasks are always readable.
        assert!(c.can_read(UserTask::top_home()));
    }

    #[test]
    fn super_user_writes_all() {
        let mut c = sample();
        c.super_user = true;
        assert!(c.can_write(&task("A")));
        assert!(c.can_write(&task("B")));
        assert!(c.internet_access_right());
    }

    #[test]
    fn set_access_level_moves_tasks() {
        let mut c = sample();
        // Promote B to RW: leaves RO, enters RW.
        c.set_access_level(task("B"), Level::ReadWrite);
        assert_eq!(c.ro_tasks_set, "A");
        assert!(c.rw_tasks().contains(&task("B")));
        // Demote C to Blocked: leaves both sets.
        c.set_access_level(task("C"), Level::Blocked);
        assert_eq!(c.rw_tasks_set, "B");
        assert!(!c.rw_tasks().contains(&task("C")));
        // Grant A as ReadOnly only: stays RO, not RW.
        c.set_access_level(task("A"), Level::ReadOnly);
        assert_eq!(c.ro_tasks_set, "A");
        assert!(!c.rw_tasks().contains(&task("A")));
    }

    #[test]
    fn can_access_tasks_respects_gate() {
        let c = sample();
        let tasks: HashSet<UserTask> = vec![task("A"), task("X")].into_iter().collect();
        // No internet access, not internal → denied even though A is readable.
        assert!(!c.can_access_tasks(&tasks, false, false));
        // Internal IP, read → A satisfies.
        assert!(c.can_access_tasks(&tasks, false, true));
        // Internal IP, write → only C can write, not in set → denied.
        assert!(!c.can_access_tasks(&tasks, true, true));
        // C set for write.
        let write_tasks: HashSet<UserTask> = vec![task("C")].into_iter().collect();
        assert!(c.can_access_tasks(&write_tasks, true, true));
    }

    #[test]
    fn computed_and_level() {
        let c = sample();
        let all = vec![task("A"), task("B"), task("C")];
        let rw = c.computed_tasks_rw(&all);
        assert_eq!(rw.len(), 1);
        assert_eq!(rw[0].id, "C");
        let ro = c.computed_tasks_ro(&all);
        let ro_ids: Vec<&str> = ro.iter().map(|t| t.id.as_str()).collect();
        assert!(ro_ids.contains(&"A"));
        assert!(!ro_ids.contains(&"C"));
        assert_eq!(c.access_level(&task("C")), Level::ReadWrite);
        assert_eq!(c.access_level(&task("A")), Level::ReadOnly);
        assert_eq!(c.access_level(&task("X")), Level::Blocked);
    }

    #[test]
    fn is_developer() {
        let mut c = AccessControl::empty();
        c.employee_number = "mpr0001".into();
        assert!(c.is_developer());
        c.employee_number = "sec23".into();
        assert!(c.is_developer());
        c.employee_number = "emp9".into();
        assert!(!c.is_developer());
    }
}
