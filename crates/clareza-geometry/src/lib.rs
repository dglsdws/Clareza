//! Clareza's geometry kernel: converts IFC representations into triangle meshes
//! ready for rendering and for clash detection.
//!
//! All computation is done in `f64`, in file units; at the end, the meshes are
//! converted to meters and to `f32`, relative to [`ModelGeometry::origin`]
//! (avoids precision loss in georeferenced models, with large coordinates).
//!
//! Organization:
//! - [`mesh`]: working mesh in `f64`
//! - [`placement`]: `IfcLocalPlacement`, `IfcAxis2Placement*`, transformation
//!   operators
//! - [`curve`] and [`profile`]: 2D/3D curves and profiles
//! - [`triangulate`]: triangulation of polygons with holes
//! - [`extrude`], [`solids`], [`facesets`]: geometric item types
//! - [`items`]: dispatch of each `IfcRepresentationItem`
//! - [`grid`]: position by the intersection of two project grid axes
//! - [`linear`]: what is positioned by distance along a curve
//! - [`lines`]: elements made only of lines
//! - [`style`]: colors and transparency
//! - [`measures`]: width, area, volume… taken from the mesh
//! - [`sweeps`]: the line and the section of beams, tubes…
//! - [`glass`]: curtain wall glass and the spaces it faces
//! - [`rooms`]: space floors and what is on each side of doors and windows
//! - `budget`: limits against files that multiply themselves
//! - [`build`]: geometry of the whole model, in parallel

use clareza_i18n::t;
pub mod alignment;
pub mod boolean;
pub mod brep;
mod budget;
pub mod build;
pub mod curve;
pub mod design;
pub mod extrude;
pub mod facesets;
pub mod glass;
pub mod grid;
pub mod items;
pub mod linear;
pub mod lines;
pub mod measures;
pub mod mesh;
pub mod placement;
pub mod planar;
pub mod profile;
pub mod rooms;
pub mod solids;
pub mod style;
pub mod surface;
pub mod sweeps;
pub mod triangulate;

pub(crate) use budget::DepthGuard;
pub use build::{
    BuildProgress, ElementMesh, GeomFailure, LinePart, MeshPart, ModelGeometry, build_model,
    build_model_with_progress, is_volume, model_settings,
};
pub use curve::{KernelSettings, with_settings};
pub use mesh::Mesh;

use thiserror::Error;

/// Why a geometric item could not be converted.
#[derive(Debug, Clone, PartialEq, Error)]
pub enum GeomError {
    /// Geometry type not yet supported by the kernel.
    #[error("{}", t!("geo-unsupported", what = .0))]
    Unsupported(String),
    /// Invalid or incomplete data in the IFC.
    #[error("{}", t!("geo-invalid", what = .0))]
    Invalid(String),
    /// There is a mesh, but part of it does not follow the shape described in
    /// the file.
    #[error("{}", t!("geo-approximate", what = .0))]
    Approximate(String),
    /// Element very far from the others.
    #[error("{0}")]
    FarAway(String),
}

impl GeomError {
    /// `true` if the element was drawn anyway.
    pub fn is_drawn(&self) -> bool {
        matches!(self, Self::Approximate(_) | Self::FarAway(_))
    }
}

thread_local! {
    /// Approximations made in the item being converted on this thread.
    static APPROXIMATIONS: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Records that part of the current item came out approximated (`items` turns
/// it into a warning).
pub(crate) fn approximated(what: impl Into<String>) {
    let what = what.into();
    APPROXIMATIONS.with(|a| {
        let mut a = a.borrow_mut();
        if !a.contains(&what) {
            a.push(what);
        }
    });
}

pub(crate) fn take_approximations() -> Vec<String> {
    APPROXIMATIONS.with(|a| std::mem::take(&mut *a.borrow_mut()))
}

pub type GeomResult<T> = Result<T, GeomError>;

pub(crate) fn invalid(msg: impl Into<String>) -> GeomError {
    GeomError::Invalid(msg.into())
}

pub(crate) fn unsupported(class: &str) -> GeomError {
    GeomError::Unsupported(class.to_string())
}
