//! Model federation: georeference, survey of what each model declares (units,
//! storeys, grid axes) and checks between models.
//!
//! - [`georef`]: `IfcMapConversion` (or `ePset_MapConversion` in IFC2x3) and
//!   the geographic location of the `IfcSite`
//! - [`survey`]: survey of a model (units, storeys, grid axes)
//! - [`checks`]: comparison between already aligned models
//! - [`align`]: fits one model onto another using the grid axes

pub mod align;
pub mod checks;
pub mod georef;
pub mod survey;

pub use align::{AxesError, AxesFit, fit_axes};
pub use checks::{AlignedModel, Category, Finding, Severity, check_models, metres};
pub use georef::{MapConversion, SiteLocation, TrueNorth};
pub use survey::{GridAxis, ModelSurvey, StoreyLevel};
