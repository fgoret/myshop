//! `Prototype`, ported from spider6 `framework.Prototype`.
//!
//! A `Prototype` describes how to build a concrete `Model` for a database
//! table: it carries the table's field descriptions and knows how to map
//! between an `OpenModel` (string form data) and a `DBModel` (typed record).
//!
//! The structure (`proto_name`, `class_name`, `db_fields`,
//! `virtual_fields`, `ignored_field_names`, `search_field`, `build`,
//! `clone_box`) plus the `EmptyPrototype` used by `ReportDescriptor` as its
//! `Invalid` sentinel.
//!
//! **Ticket 07 completes the mapping methods** `open2_db_model` and
//! `db2_open_model`, which now dispatch per-type through the concrete
//! `database.DBField` hierarchy's `open_to_model` / `model_to_open`.

use std::collections::HashSet;
use std::fmt;
use std::rc::Rc;
use std::sync::LazyLock;

use crate::database::DBField;
use crate::framework::model::{Model, ModelEmpty, Value};
use crate::framework::open_model::OpenModel;
use crate::framework::validation::Validation;

/// A model builder / table descriptor. Mirrors `abstract class Prototype`.
///
/// `Debug` is a supertrait so `Box<dyn Prototype>` can be used in
/// `SelectAttribute`; `clone_box` is the standard Rust idiom for cloning a
/// trait object.
pub trait Prototype: fmt::Debug {
    /// The prototype name. Mirrors the `protoName` constructor param.
    fn proto_name(&self) -> &str;

    /// The runtime type name. Mirrors `className`
    /// (`getClass.getName` with `$` stripped); Rust returns the
    /// fully-qualified module path.
    fn class_name(&self) -> String {
        std::any::type_name::<Self>().replace('$', "")
    }

    /// The table's concrete columns. Mirrors `val dbFields: Seq[DBField]`.
    fn db_fields(&self) -> &[Rc<dyn DBField>] {
        EMPTY_FIELDS
    }

    /// Computed/pseudo columns. Mirrors `val virtualFields: Seq[DBField]`.
    fn virtual_fields(&self) -> &[Rc<dyn DBField>] {
        EMPTY_FIELDS
    }

    /// Field names to ignore when mapping. Mirrors `val
    /// ignoredFieldNames: Set[String]`.
    fn ignored_field_names(&self) -> &HashSet<String> {
        &EMPTY_IGNORED
    }

    /// Case-insensitively find a field by name among `db_fields`. Mirrors
    /// `searchField`.
    fn search_field(&self, name: &str) -> Option<&dyn DBField> {
        self.db_fields()
            .iter()
            .find(|f| f.name().eq_ignore_ascii_case(name))
            .map(|b| b.as_ref())
    }

    /// Build a fresh model instance. Mirrors `protected def build: M`.
    fn build(&self) -> Box<dyn Model>;

    /// Clone this trait object. Required for `SelectAttribute::Clone`.
    fn clone_box(&self) -> Box<dyn Prototype>;

    /// Read data from an `OpenModel` (string form data) into a `Model`,
    /// reporting parse/validation problems. Mirrors `open2DbModel`.
    ///
    /// For every `fname`/`value` in `data` (skipping `ignored_keys`) that has
    /// a matching field in `db_fields + virtual_fields + dynamic_fields`, the
    /// field's `open_to_model` conversion is applied.
    fn open2_db_model(
        &self,
        data: &OpenModel,
        ignored_keys: &[String],
        rec: &mut dyn Model,
        dynamic_fields: &[Rc<dyn DBField>],
    ) -> Validation {
        let mut validation = Validation::new();
        let all: Vec<&dyn DBField> = self
            .db_fields()
            .iter()
            .chain(self.virtual_fields().iter())
            .chain(dynamic_fields.iter())
            .map(|b| b.as_ref())
            .collect();
        for (fname, value) in data.fields() {
            if ignored_keys.iter().any(|k| k == &fname) {
                continue;
            }
            if let Some(field) = all.iter().find(|f| f.name() == fname.as_str()) {
                field.open_to_model(&value, rec, &mut validation);
            }
        }
        validation
    }

    /// Write a record's values (as strings) into an `OpenModel`. Mirrors
    /// `db2OpenModel`.
    ///
    /// For every key in `data` that has a matching field in
    /// `db_fields + virtual_fields + dynamic_fields`, the record's value is
    /// read and its string form written back into `data`.
    fn db2_open_model(
        &self,
        rec: &dyn Model,
        data: &mut OpenModel,
        dynamic_fields: &[Rc<dyn DBField>],
    ) {
        let all: Vec<&dyn DBField> = self
            .db_fields()
            .iter()
            .chain(self.virtual_fields().iter())
            .chain(dynamic_fields.iter())
            .map(|b| b.as_ref())
            .collect();
        // Snapshot the keys first: we mutate `data` as we go.
        let keys: Vec<String> = data.fields().into_iter().map(|(k, _)| k).collect();
        for fname in keys {
            if let Some(field) = all.iter().find(|f| f.name() == fname.as_str()) {
                let value = rec.get_field(&fname);
                let s = field.model_to_open(&value);
                data.set_field(&fname, Value::String(s));
            }
        }
    }
}

/// `'static` empty slice so `db_fields`/`virtual_fields` don't reference a
/// temporary.
const EMPTY_FIELDS: &[Rc<dyn DBField>] = &[];
static EMPTY_IGNORED: LazyLock<HashSet<String>> = LazyLock::new(HashSet::new);

/// The empty prototype. Mirrors `Prototype.Empty`
/// (`class Empty extends Prototype[Model.Empty]("")`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EmptyPrototype;

impl Prototype for EmptyPrototype {
    fn proto_name(&self) -> &str {
        ""
    }
    fn build(&self) -> Box<dyn Model> {
        Box::new(ModelEmpty)
    }
    fn clone_box(&self) -> Box<dyn Prototype> {
        Box::new(EmptyPrototype)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::framework::model::Value;

    #[test]
    fn empty_prototype_names() {
        let p = EmptyPrototype;
        assert_eq!(p.proto_name(), "");
        assert!(p.class_name().contains("EmptyPrototype"));
    }

    #[test]
    fn empty_prototype_builds_model_empty() {
        let p = EmptyPrototype;
        let m = p.build();
        assert_eq!(m.get_field("x"), Value::String(String::new()));
        assert!(m.class_name().contains("ModelEmpty"));
    }

    #[test]
    fn default_field_lists_are_empty() {
        let p = EmptyPrototype;
        assert!(p.db_fields().is_empty());
        assert!(p.virtual_fields().is_empty());
        assert!(p.ignored_field_names().is_empty());
        assert!(p.search_field("anything").is_none());
    }

    #[test]
    fn search_field_is_case_insensitive() {
        #[derive(Debug, Clone)]
        struct StubField {
            name: String,
        }
        impl DBField for StubField {
            fn name(&self) -> &str {
                &self.name
            }
            fn as_any(&self) -> &dyn std::any::Any {
                self
            }
            fn populate(
                &self,
                _rs: &crate::database::row::NamedRow,
                _record: &mut dyn Model,
            ) -> Result<(), crate::misc::exception::DbException> {
                Ok(())
            }
            fn extract(
                &self,
                _record: &dyn Model,
            ) -> Result<String, crate::misc::exception::DbException> {
                Ok(format!("{} = ''", self.name))
            }
            fn ddl(&self, _in_memory: bool) -> String {
                format!("{} char(1) not null", self.name)
            }
            fn to_js(&self, record: &dyn Model) -> crate::framework::json::JSon {
                crate::framework::json::JSon::String(record.get_field(&self.name).to_string())
            }
            fn open_to_model(
                &self,
                value: &str,
                record: &mut dyn Model,
                _validation: &mut Validation,
            ) {
                record.set_field(&self.name, Value::String(value.to_string()));
            }
            fn model_to_open(&self, value: &Value) -> String {
                value.to_string()
            }
        }
        impl fmt::Display for StubField {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, "{}", self.name)
            }
        }

        #[derive(Debug)]
        struct WithField {
            field: Rc<dyn DBField>,
        }
        impl Prototype for WithField {
            fn proto_name(&self) -> &str {
                "wf"
            }
            fn db_fields(&self) -> &[Rc<dyn DBField>] {
                std::slice::from_ref(&self.field)
            }
            fn build(&self) -> Box<dyn Model> {
                Box::new(ModelEmpty)
            }
            fn clone_box(&self) -> Box<dyn Prototype> {
                unimplemented!() // only search_field is exercised in this test
            }
        }

        let w = WithField {
            field: Rc::new(StubField {
                name: "Name".into(),
            }),
        };
        assert!(w.search_field("name").is_some());
        assert!(w.search_field("NAME").is_some());
        assert!(w.search_field("other").is_none());
    }
}
