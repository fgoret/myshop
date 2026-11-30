//! Shared utilities used across all spider7 crates.
//!
//! Holds the ported spider6 `framework` types (date/time from batch 1; the
//! model/report/prototype layer and the completed `JSon` module,
//! `ParamsBag`, and the session/request-response layer from batch 3), the
//! `misc` primitives they depend on, and the `database` seam that
//! `framework::Prototype` carries (its concrete field types arrive with
//! ticket 07). See the module docs for provenance.

pub mod acctutils;
pub mod database;
pub mod framework;
pub mod misc;

// Convenience re-exports for the foundational date/time types.
pub use framework::date_range::DateRange;
pub use framework::json::{JArray, JObject, JSon};
pub use framework::open_date_range::OpenDateRange;
pub use framework::params_bag::ParamsBag;
pub use framework::partial_date::PartialDate;
pub use framework::period::Period;
pub use misc::b64;
pub use misc::ip_address::IPAddress;
pub use misc::uri;
