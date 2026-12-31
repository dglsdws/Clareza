//! 3D clash detection (Hard and Soft) for federated IFC models:
//!
//! - **Hard**: real triangle intersection with a penetration tolerance (ignores
//!   faces that only touch);
//! - **Soft**: minimum 3D distance between meshes below the configured
//!   clearance;
//! - **Duplicates**: same shape in the same place, by the largest gap between
//!   the surfaces;
//! - **Test matrix** by discipline, model, system, class or storey + exclusion
//!   rules;
//! - **Grouping** by storey, pivot element or spatial proximity (3D
//!   clustering);
//! - **Lifecycle across runs**: `Novo`, `Ativo`, `Resolvido` and `Aprovado`
//!   (keyed by `GlobalId`).

mod bvh;
mod clearance;
mod duplicate;
mod engine;
mod geom;
mod grouping;
mod overlap;
mod presets;
mod types;

pub use clearance::{Access, Clearance, Obstacles, Side, Zone};
pub use duplicate::Shape;
pub use engine::{
    DetectedClash, participating_elements, rebind_element_indices, reconcile_round,
    reconcile_round_at, run_tests, run_tests_cancellable,
};
pub use geom::{Tri, closest_point_on_triangle, closest_points_segments, closest_points_triangles};
pub use grouping::group_clashes;
pub use presets::{
    DUPLICATES_TEST_ID, DUPLICATES_TOLERANCE_M, duplicates_test, host_map, suggested_matrix,
    unique_test_id,
};
pub use types::{
    ClashElement, ClashGroup, ClashKey, ClashKind, ClashRecord, ClashStatus, ClashTest,
    ExclusionRule, GroupBy, SetFilter, rebase_records,
};
