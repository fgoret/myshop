//! User-task identifiers, ported from spider6 `misc.UserTask`.
//!
//! A task is addressed by a short upper-case token (`id`) plus a display
//! `name`. `TopHomeTask` is the module home everyone can access; `EmptyTask`
//! is the empty sentinel.

use std::sync::LazyLock;

/// A user task. Mirrors `case class UserTask(id, name)`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct UserTask {
    /// Task token, e.g. `"HOME"` (upper-case in practice). Mirrors `id`.
    pub id: String,
    /// Display name shown on the user-access screen. Mirrors `name`.
    pub name: String,
}

impl UserTask {
    /// Construct a new task. Mirrors `UserTask(id, name)`.
    pub fn new(id: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
        }
    }

    /// The top home task — the module home everyone can access. Mirrors
    /// `TopHomeTask`.
    pub fn top_home() -> &'static Self {
        static TOP: LazyLock<UserTask> = LazyLock::new(|| UserTask::new("TOP", "Main Home Page"));
        &TOP
    }

    /// The empty-task sentinel. Mirrors `EmptyTask`.
    pub fn empty() -> &'static Self {
        static EMPTY: LazyLock<UserTask> = LazyLock::new(|| UserTask::new("", ""));
        &EMPTY
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_stores_fields() {
        let t = UserTask::new("HOME", "Home page");
        assert_eq!(t.id, "HOME");
        assert_eq!(t.name, "Home page");
    }

    #[test]
    fn sentinels_match_source() {
        let top = UserTask::top_home();
        assert_eq!(top.id, "TOP");
        assert_eq!(top.name, "Main Home Page");

        let empty = UserTask::empty();
        assert!(empty.id.is_empty());
        assert!(empty.name.is_empty());
    }
}
