//! Comparison of two revisions of an IFC model.
//!
//! Elements are matched by `GlobalId`; those left over on both sides, by `Tag`
//! or by shape in the same place (some programs change the GlobalIds on every
//! export). Each pair gets three independent questions: did it move, did its
//! shape change, did its information change?
//!
//! Shape is compared by surfaces, not by vertices: a different triangulation of
//! the same solid does not count as a change.

mod compare;
mod pairs;
pub mod props;
mod shape;

use clareza_geometry::ElementMesh;
use clareza_model::{EntityId, IfcModel};
use glam::{DAffine3, DVec3};
use serde::{Deserialize, Serialize};

pub use compare::{Progress, compare};
pub use props::{PropDiff, PropKind, compare as compare_info, kept, shown};
pub use shape::{Motion, Reshape};

/// Difference in position or shape accepted by default (m).
pub const DEFAULT_TOLERANCE_M: f32 = 0.001;

/// One of the revisions, with the geometry already placed in the scene.
#[derive(Clone, Copy)]
pub struct Side<'a> {
    pub model: &'a IfcModel,
    /// Meshes relative to `origin`.
    pub elements: &'a [ElementMesh],
    /// File (m) → scene (m, absolute).
    pub placement: DAffine3,
    /// Scene origin; the same in both revisions.
    pub origin: DVec3,
}

/// Element that changed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Change {
    /// Number in the previous revision; `None` = added.
    pub old: Option<EntityId>,
    /// Number in the new revision; `None` = removed.
    pub new: Option<EntityId>,
    pub guid: String,
    pub class: String,
    pub name: String,
    /// Storey (or whatever contains the element).
    pub container: String,
    pub motion: Option<Motion>,
    pub reshape: Option<Reshape>,
    pub props: Vec<PropDiff>,
}

impl Change {
    pub fn is_added(&self) -> bool {
        self.old.is_none()
    }

    pub fn is_removed(&self) -> bool {
        self.new.is_none()
    }

    /// Did any information change? Quantities that just follow a shape change
    /// don't count.
    pub fn has_prop_change(&self, ignored: impl Fn(&PropDiff) -> bool) -> bool {
        self.props
            .iter()
            .any(|p| !(p.kind == PropKind::Quantity && self.reshape.is_some()) && !ignored(p))
    }
}

/// Result of the comparison.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Diff {
    pub changes: Vec<Change>,
    /// Elements that are the same in both revisions.
    pub unchanged: usize,
    /// Offset of the whole model between the revisions (m), already discounted
    /// from the changes.
    pub shift: Option<[f64; 3]>,
    /// Pairs recognized by Tag or by shape, with different GlobalIds.
    pub reidentified: Vec<(EntityId, EntityId)>,
    /// GlobalIds repeated within the same revision (previous, new).
    pub repeated_guids: (usize, usize),
}
