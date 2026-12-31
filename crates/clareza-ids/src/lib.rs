//! Checks IFC models against IDS 1.0 (Information Delivery Specification).
//!
//! ```no_run
//! let ids = clareza_ids::read("rules.ids").unwrap();
//! let model = clareza_model::IfcModel::open("model.ifc").unwrap();
//! let report = clareza_ids::check(&ids, &model);
//! println!("{}", if report.passed() { "ok" } else { "failed" });
//! ```

use clareza_i18n::t;
mod audit;
mod check;
mod spec;
mod value;

pub use audit::{AuditIssue, audit};
pub use check::{ElementFailure, IdsReport, SpecReport, SpecStatus, check, version_applies};
pub use spec::{
    Cardinality, EntityFacet, Facet, Ids, Info, Requirement, SpecUsage, Specification, parse_ids,
};
pub use value::{Candidate, IdsValue, Restriction};

/// Reads an IDS file from disk.
pub fn read(path: impl AsRef<std::path::Path>) -> Result<Ids, String> {
    let path = path.as_ref();
    let text = std::fs::read_to_string(path)
        .map_err(|e| t!("ids-err-read", file = path.display(), e = e))?;
    parse_ids(text.trim_start_matches('\u{feff}'))
}
