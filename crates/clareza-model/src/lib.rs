//! IFC model: combines the STEP file that was read ([`clareza_step`]) with the
//! corresponding schema ([`clareza_schema`]) and offers navigation by attribute
//! name, inverse relationships, an index by GlobalId and the spatial structure.
//!
//! ```no_run
//! let model = clareza_model::IfcModel::open("model.ifc").unwrap();
//! for wall in model.instances_of("IfcWall", true) {
//!     println!("{} {:?}", wall.guid().unwrap_or_default(), wall.name());
//! }
//! ```

mod attributes;
mod discipline;
pub mod display;
mod entity;
mod format;
mod measures;
mod model;
mod properties;
pub mod spatial;
mod units;

pub use attributes::{Attribute, HeaderField, angle_text, header_fields, lines, parse_angle};
pub use discipline::Discipline;
pub use entity::Entity;
pub use format::{
    decimal_mark, format_value, logical, number, numbers, parse_number, short_number, signed,
    thousands, typed_logical,
};
pub use measures::{Measure, is_opening_filler, stated_measures, stated_rooms};
pub use model::{DanglingRef, IfcModel, ModelError};
pub use properties::*;
pub use spatial::{SpatialNode, SpatialTree};
pub use units::{
    ProjectUnits, UnitConversion, measure_unit_type, unit_conversion_to_si, unit_symbol, unit_to_si,
};

pub use clareza_schema as schema;
pub use clareza_step as step;
pub use clareza_step::{EntityId, Value};
