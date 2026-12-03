//! `DBModel`, ported from spider6 `database.DBModel`.
//!
//! A `DBModel` is a [`Model`] used to represent an SQL table record. The
//! source adds an (almost always no-op) set of dependency hooks plus a
//! `validate` that returns a [`Validation`]; concrete records override
//! `validate`.

use std::collections::HashSet;

use crate::framework::model::{Model, Value};
use crate::framework::validation::Validation;

/// A model backed by an SQL table record. Mirrors `abstract class DBModel`.
pub trait DBModel: Model {
    /// Fetch all related records. Mirrors `fetchDependents(deps)` — the
    /// default is a no-op that returns self, as in the source.
    ///
    /// `deps` is the set of requested table names (each table's `proto_name`,
    /// e.g. `"employees"`); the override tests which dependents were asked for
    /// and loads them. This replaces the source's `Set[Table]` with table
    /// names so the set is hashable (a `HashSet<&dyn AnyTable>` could not be,
    /// since `Hash` is not object-safe).
    fn fetch_dependents(&mut self, _deps: &HashSet<&'static str>) -> &mut Self {
        self
    }

    /// Clear loaded dependencies. Mirrors `clearDependents` (no-op default).
    fn clear_dependents(&mut self) {}

    /// Check that the record is valid. Mirrors `validate` — the default is an
    /// empty `Validation`; concrete records override it.
    fn validate(&self) -> Validation {
        Validation::new()
    }
}

/// The empty model. Mirrors `object DBModel.empty extends DBModel`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DbModelEmpty;

impl Model for DbModelEmpty {
    fn get_field(&self, _name: &str) -> Value {
        Value::String(String::new())
    }
    fn set_field(&mut self, _name: &str, _value: Value) {}
}

impl DbModelEmpty {
    /// Presence check: no field is ever present, so every lookup is `None`.
    pub fn opt_field(&self, _name: &str) -> Option<Value> {
        None
    }
}

impl DBModel for DbModelEmpty {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_model_defaults() {
        let m = DbModelEmpty;
        assert_eq!(m.get_field("x"), Value::String(String::new()));
        assert_eq!(m.opt_field("x"), None);
        // validate() default is an empty Validation.
        assert!(m.validate().is_empty());
    }
}
