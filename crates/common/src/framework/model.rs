//! The generic `Model` interface and its `Value` union, ported from
//! spider6 `framework.Model`.
//!
//! A `Model` is "basically a `Map[String, Value]`" — it backs SQL table
//! records and form values. `Model::Value` is the union of every type a
//! model field may carry: scalars, date/time (batch 1), `PartialDate`,
//! their `Option` forms, and the JSON value types (batch-2 `JSon` stub).
//!
//! Fidelity notes:
//! - `Decimal` maps to `rust_decimal::Decimal` (arbitrary precision, like
//!   Scala's `BigDecimal`).
//! - `class_name` uses `std::any::type_name` rather than Scala's
//!   `getClass.getName`; the fully-qualified module path is returned.
//!
//! Provenance: spider6 `common/src/main/scala/framework/Model`.

use std::fmt;

use chrono::{NaiveDate, NaiveDateTime, NaiveTime};
use rust_decimal::Decimal;

use crate::framework::json::{double_to_string, float_to_string, JSon};
use crate::framework::partial_date::PartialDate;

/// The type of a single model field value. Mirrors `framework.Model.Value`.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Int(i32),
    Float(f32),
    Double(f64),
    Boolean(bool),
    Decimal(Decimal),
    String(String),
    Date(NaiveDate),
    DateTime(NaiveDateTime),
    Time(NaiveTime),
    PartialDate(PartialDate),
    OptInt(Option<i32>),
    OptBoolean(Option<bool>),
    OptString(Option<String>),
    OptDecimal(Option<Decimal>),
    OptDate(Option<NaiveDate>),
    OptDateTime(Option<NaiveDateTime>),
    OptTime(Option<NaiveTime>),
    OptDouble(Option<f64>),
    OptFloat(Option<f32>),
    Json(JSon),
    OptJson(Option<JSon>),
}

impl fmt::Display for Value {
    /// Mirrors Scala's `value.toString`. Option variants follow Scala
    /// `Option` semantics (`None` / `Some(inner.toString)`); whole-valued
    /// floats keep a decimal point to match `Float`/`Double.toString`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        use Value::*;
        match self {
            Int(i) => write!(f, "{i}"),
            Float(x) => write!(f, "{}", float_to_string(*x)),
            Double(d) => write!(f, "{}", double_to_string(*d)),
            Boolean(b) => write!(f, "{b}"),
            Decimal(d) => write!(f, "{d}"),
            String(s) => write!(f, "{s}"),
            Date(d) => write!(f, "{d}"),
            DateTime(dt) => write!(f, "{dt}"),
            Time(t) => write!(f, "{t}"),
            PartialDate(p) => write!(f, "{p}"),
            OptInt(v) => write!(f, "{}", option_to_string(v, |x| x.to_string())),
            OptBoolean(v) => write!(f, "{}", option_to_string(v, |x| x.to_string())),
            OptString(v) => write!(f, "{}", option_to_string(v, |s| s.to_string())),
            OptDecimal(v) => write!(f, "{}", option_to_string(v, |x| x.to_string())),
            OptDate(v) => write!(f, "{}", option_to_string(v, |x| x.to_string())),
            OptDateTime(v) => write!(f, "{}", option_to_string(v, |x| x.to_string())),
            OptTime(v) => write!(f, "{}", option_to_string(v, |x| x.to_string())),
            OptDouble(v) => write!(f, "{}", option_to_string(v, |x| double_to_string(*x))),
            OptFloat(v) => write!(f, "{}", option_to_string(v, |x| float_to_string(*x))),
            Json(js) => write!(f, "{js}"),
            OptJson(v) => write!(f, "{}", option_to_string(v, |js| js.to_string())),
        }
    }
}

fn option_to_string<T, F>(v: &Option<T>, f: F) -> String
where
    F: Fn(&T) -> String,
{
    match v {
        Some(x) => format!("Some({})", f(x)),
        None => "None".to_string(),
    }
}

/// The generic model interface. Mirrors `abstract class Model`.
pub trait Model {
    /// Get a field value. Mirrors `getField`: returns the value, or panics
    /// (Scala `NoSuchElementException`) when the name is absent.
    fn get_field(&self, name: &str) -> Value;

    /// Set a field value, replacing any existing one. Mirrors `setField`.
    fn set_field(&mut self, name: &str, value: Value);

    /// Optional field lookup. Mirrors `optField`: `Some(value)` or `None`
    /// when absent.
    ///
    /// Note: the Scala source provides a default implementation
    /// (`Try(getField(name)).toOption`). Rust makes this a required method
    /// because catching a panic from `get_field` would be heavyweight; each
    /// implementor provides the correct lookup directly.
    fn opt_field(&self, name: &str) -> Option<Value>;

    /// The runtime type name. Mirrors `className` (`getClass.getName` with
    /// `$` stripped); Rust returns the fully-qualified module path.
    fn class_name(&self) -> String {
        std::any::type_name::<Self>().replace('$', "")
    }
}

/// A `Model` that can be deep-cloned into a fresh `Box<dyn ClonableModel>`. A
/// Rust-enabling companion with no source counterpart — the ported
/// framework already carries the `Prototype::clone_box` idiom for type
/// erasure; this is the `Model` analogue, blanket-implemented so the
/// ~390 concrete `impl Model for` sites stay untouched.
pub trait ClonableModel: Model {
    /// Deep-clone the model into a fresh `Box<dyn ClonableModel>`.
    fn clone_box(&self) -> Box<dyn ClonableModel>;
}

impl<T: Model + Clone + 'static> ClonableModel for T {
    fn clone_box(&self) -> Box<dyn ClonableModel> {
        Box::new(self.clone())
    }
}

/// The empty model. Mirrors `Model.Empty`: `get_field` returns `""`,
/// `set_field` is a no-op, `opt_field` returns `None`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ModelEmpty;

impl Model for ModelEmpty {
    fn get_field(&self, _name: &str) -> Value {
        Value::String(String::new())
    }
    fn set_field(&mut self, _name: &str, _value: Value) {}
    fn opt_field(&self, _name: &str) -> Option<Value> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::str::FromStr;

    #[test]
    fn empty_model_get_returns_empty_string() {
        let m = ModelEmpty;
        assert_eq!(m.get_field("anything"), Value::String(String::new()));
    }

    #[test]
    fn clonable_model_blanket_impl_deep_clones() {
        let boxed: Box<dyn ClonableModel> = Box::new(ModelEmpty);
        let copy = boxed.clone_box();
        assert!(copy.opt_field("x").is_none());
    }

    #[test]
    fn empty_model_opt_field_is_none_and_set_is_noop() {
        let mut m = ModelEmpty;
        assert_eq!(m.opt_field("x"), None);
        m.set_field("x", Value::Int(5));
        assert_eq!(m.get_field("x"), Value::String(String::new()));
        assert_eq!(m.opt_field("x"), None);
    }

    #[test]
    fn value_display_matches_scala_tostring() {
        assert_eq!(Value::Int(42).to_string(), "42");
        assert_eq!(Value::Boolean(true).to_string(), "true");
        assert_eq!(Value::String("hi".into()).to_string(), "hi");
        assert_eq!(Value::Float(2.0).to_string(), "2.0");
        assert_eq!(Value::Double(12.5).to_string(), "12.5");
        assert_eq!(Value::Double(3.0).to_string(), "3.0");
        assert_eq!(
            Value::Decimal(Decimal::from_str("10.55").unwrap()).to_string(),
            "10.55"
        );
        let d = NaiveDate::from_ymd_opt(2023, 5, 15).unwrap();
        assert_eq!(Value::Date(d).to_string(), "2023-05-15");
        assert_eq!(Value::OptInt(None).to_string(), "None");
        assert_eq!(Value::OptInt(Some(7)).to_string(), "Some(7)");
        assert_eq!(Value::OptString(Some("hi".into())).to_string(), "Some(hi)");
        assert_eq!(Value::Json(JSon::String("x".into())).to_string(), "x");
        assert_eq!(Value::OptJson(None).to_string(), "None");
    }
}
