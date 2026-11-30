//! `misc` primitives ported from spider6 `common/src/main/scala/misc`.
//!
//! The port lands in batches:
//!
//! - **Batch 1** (date/time): the exception types and the generic
//!   `ClosedInterval` trait the framework date/time types depend on.
//! - **Batch 3** (session / request-response): `b64`, `uri`, `ip_address`,
//!   `content_type`, `logged_in`, `access_level`.
//! - **Batch 4** (`Stuff` / `UnitsProcessor` deps): `accounting_data_access`
//!   and `float_comparators`.
//! - **Ticket 06** (pure `misc` utilities): the remaining self-contained
//!   helpers — `AlphaNumUtilities`, `ApiException`, `AgeGroup`, `Generation`,
//!   `AccessControl`, `BooleanConvertors`, `Benchmark`, `ColorString`,
//!   `CreateModifyUser`, `DatePolicy`, `Debug`, `EpsonPrinter`, `HtmlPatterns`,
//!   `Matrix`, `NumberSpelling`, `Timer`, `TimesInt`, `Unicode`, `UserTask`
//!   and `UsingResource`.

pub mod access_control;
pub mod access_level;
pub mod accounting_data_access;
pub mod age_group;
pub mod alpha_num_utilities;
pub mod api_exception;
pub mod b64;
pub mod benchmark;
pub mod boolean_convertors;
pub mod closed_interval;
pub mod color_string;
pub mod content_type;
pub mod create_modify_user;
pub mod date_policy;
pub mod debug;
pub mod epson_printer;
pub mod exception;
pub mod float_comparators;
pub mod generation;
pub mod html_patterns;
pub mod image_utils;
pub mod ip_address;
pub mod logged_in;
pub mod matrix;
pub mod number_spelling;
pub mod spider4_cached_reports;
pub mod timer;
pub mod times_int;
pub mod unicode;
pub mod uri;
pub mod user_task;
pub mod using_resource;

pub use access_control::{AccessControl, Level};
pub use access_level::AccessLevel;
pub use accounting_data_access::{AccountingDataAccess, RequiredLevel};
pub use age_group::AgeGroup;
pub use alpha_num_utilities::{cmp, lt};
pub use api_exception::{ApiConstants, ApiException};
pub use closed_interval::ClosedInterval;
pub use color_string::{bold, green, red, yellow};
pub use content_type::ContentType;
pub use create_modify_user::CreateModifyUser;
pub use date_policy::{DatePolicy, NoRestriction, OneMonth, TwoMonths};
pub use epson_printer::EpsonPrinter;
pub use exception::{DbException, DebugException, SpiderException};
pub use generation::Generation;
pub use ip_address::IPAddress;
pub use logged_in::{
    Processor as LoggedInProcessor, Result as LoggedInResult, Unconfigured as LoggedInUnconfigured,
    User as LoggedInUser,
};
pub use matrix::Matrix;
pub use number_spelling::{spell, spell_thb_amount};
pub use spider4_cached_reports::Spider4CachedReports;
pub use timer::Timer;
pub use unicode::Unicode;
pub use user_task::UserTask;
pub use using_resource::{using, Closeable};
