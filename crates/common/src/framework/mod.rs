//! `framework` types ported from spider6 `common/src/main/scala/framework`.
//!
//! Batch 1 ports the date/time types and the small pieces they depend on:
//! `Bag`, `DateUtils`/`Day`/`Month`/`Year`, `TimeUtils`, `DateTimeUtils`,
//! `PartialDate`, `DateRange`, `OpenDateRange`, and `Period`.
//!
//! Batch 2 ports the model/report/prototype layer: `JSon` (the value-type
//! stub), `Model`/`Value`/`ModelEmpty`, `OpenModel`,
//! `Prototype`/`EmptyPrototype` (the two DB-mapping methods are deferred to
//! ticket 07 / batch 4), and the `Report`/`ReportLine`/`TreeLine`/
//! `TreeBuilder`/`ReportDescriptor` scaffolding.
//!
//! Batch 3 completes `JSon` (the recursive-descent parser, `JObject`'s
//! `check_keys` strict/silent semantics, `~>` navigation, `pp`/`pprint`,
//! `JSCodec`/`StdCodecs`), adds `ParamsBag`, `Bag::from_json` (the source's
//! `Bag.apply`), and ports the session/request-response layer (`Session`,
//! `ModuleSession`, `Request`, `Response`, `Part`) together with their
//! prerequisites pulled forward from later batches (`Language`, `Logger`,
//! `misc.B64`, `misc.URIUtils`, `misc.IPAddress`, `misc.ContentType`,
//! `misc.LoggedIn.User`). `ReportDescriptor.encode/decode_selection` are
//! restored now that `JSon::parse` and `misc.B64` exist.
//!
//! Batch 4 completes `Stuff` (number/currency formatting, string
//! padding/casing, HTML/JS/SQL quoting, SQL fragments, md5, unicode-script
//! detection, line breaking), and ports `Validation`/`ValidationError`/
//! `Level`, the `UnitKind`/`MUnit`/`PackageInfos`/`QtyUnit` units processor,
//! and `ContainedAttribute`. `Prototype`'s `open2_db_model`/`db2_open_model`
//! wait for the concrete `database.DBField` hierarchy in ticket 07.

pub mod bag;
pub mod contained_attribute;
pub mod date_range;
pub mod date_utils;
pub mod datetime_utils;
pub mod json;
pub mod language;
pub mod logger;
pub mod model;
pub mod open_date_range;
pub mod open_model;
pub mod params_bag;
pub mod part;
pub mod partial_date;
pub mod period;
pub mod prototype;
pub mod report;
pub mod request;
pub mod response;
pub mod session;
pub mod stuff;
pub mod time_utils;
pub mod units;
pub mod validation;

pub use bag::Bag;
pub use contained_attribute::ContainedAttribute;
pub use date_range::DateRange;
pub use json::{JArray, JObject, JSon};
pub use language::Language;
pub use logger::Logger;
pub use model::{ClonableModel, Model, ModelEmpty, Value};
pub use open_date_range::OpenDateRange;
pub use open_model::OpenModel;
pub use params_bag::ParamsBag;
pub use part::Part;
pub use partial_date::PartialDate;
pub use period::Period;
pub use prototype::{EmptyPrototype, Prototype};
pub use report::{
    get, get_model, is_selected, is_selected_model, Report, ReportDescriptor, ReportLine,
    SelectAttribute, SelectedModel, SelectedValue, Selection, SubReport, TreeBuilder, TreeLine,
};
pub use request::{Method, Parameters, Request};
pub use response::Response;
pub use session::{ModuleSession, Session, SessionStore};
pub use units::{MUnit, PackageInfos, QtyUnit, UnitKind};
pub use validation::{Level, Validation, ValidationError};
