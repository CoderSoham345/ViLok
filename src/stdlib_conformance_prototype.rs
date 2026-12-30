#![forbid(unsafe_code)]

#[allow(dead_code)]
#[path = "csv_prototype.rs"]
pub mod csv_proto;
#[allow(dead_code)]
#[path = "date_prototype.rs"]
pub mod date_proto;
#[allow(dead_code)]
#[path = "json_prototype.rs"]
pub mod json_proto;
#[allow(dead_code)]
#[path = "resource_accounting_prototype.rs"]
pub mod resource_proto;

pub use date_proto::CalendarDate;
pub use json_proto::{format_json, parse_json};
pub use resource_proto::{ResourceAccountant, ResourceLimits};
