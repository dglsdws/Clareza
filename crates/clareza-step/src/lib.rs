//! Reading of STEP physical files (ISO 10303-21), the text format of IFC.
//!
//! Reading is done in two phases:
//! 1. [`StepFile::from_bytes`] scans the file once and builds a lightweight
//!    index of all instances (`#id = TYPE(...)`), without parsing the
//!    arguments.
//! 2. [`StepFile::args`] parses the arguments of an instance on demand,
//!    returning [`Value`]s that point to the file's bytes whenever possible.
//!
//! Errors in individual instances do not stop reading: they become
//! [`Diagnostic`]s, which feed the integrity check.

mod args;
mod cursor;
mod error;
mod file;
mod string;
mod value;
mod writer;
mod zip;

pub use cursor::string_end;
pub use error::{Diagnostic, ErrorKind, Severity, StepError};
pub use file::{EntityId, EntityRecord, HeaderRecord, StepFile, TypeId};
pub use string::{decode_string, encode_string};
pub use value::Value;
pub use writer::{
    OwnedValue, StepPatch, WriteError, format_args, format_step_real, save_step_atomic,
    write_atomic,
};
pub use zip::pack_ifc_zip;
