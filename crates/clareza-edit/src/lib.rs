//! Surgical editing of information in IFC files (IFC2x3, IFC4 and IFC4.3)
//! without changing the geometry:
//!
//! - simple attributes (`Name`, `Description`, `ObjectType`, `Tag`,
//!   `PredefinedType`, …), the address of the site and of the building and the
//!   file's header;
//! - the georeference, the location of the site and the true north;
//! - Property Sets (`IfcPropertySet` / `IfcPropertySingleValue`), with
//!   copy-on-write for Psets that are shared or inherited from `IfcTypeObject`;
//! - spatial reassignment (`IfcRelContainedInSpatialStructure` and
//!   `IfcRelAggregates`), with automatic adjustment of the relative
//!   `IfcLocalPlacement`;
//! - linking and unlinking systems (`IfcSystem`) and classifications
//!   (`IfcClassificationReference`);
//! - reclassification (`IfcBuildingElementProxy` → `IfcWall`), with type and
//!   Psets;
//! - repair of what the integrity check finds (repeated `GlobalId`, type of the
//!   wrong class, what is written in a way the standard does not accept);
//! - removal of an element that is a copy of another, which is the only thing
//!   here that takes an element out;
//! - batch execution and Undo / Redo stack (`ModelHistory`).

mod address;
mod attrs;
mod context;
mod coordinates;
mod decide;
mod duplicate;
mod guid;
mod history;
mod material;
mod motion;
mod people;
mod pset;
mod reclass;
mod relations;
mod rewrite;
mod shapes;
mod spatial;

use clareza_i18n::t;
use clareza_model::{EntityId, IfcModel};
use clareza_step::{OwnedValue, StepPatch, WriteError};
use glam::DVec3;
use thiserror::Error;

pub use address::{address_attributes, header_ops};
pub use attrs::{AttrValue, EditableAttr, EditableAttrKind, editable_attributes, enum_variants};
pub use coordinates::Coordinates;
pub use decide::{
    Decided, Decision, Keep, Kept, Twice, can_decide, is_limited_measure, plan_decision,
};
pub use duplicate::{Duplicate, Removed, Tie, plan_remove_duplicates};
pub use guid::new_ifc_guid;
pub use history::{EditBatch, ModelHistory, ReadyBatch, ReadyStep};
pub use material::{
    ElementMaterial, MaterialScope, ModelMaterial, element_materials, model_materials,
};
pub use motion::motion;
pub use people::{Part, PartList, is_actor, part_fields, part_lists};
pub use pset::{PropScalar, PropValue, PropertyScope, common_prop_types};
pub use reclass::{
    ClassTarget, ReclassPlan, Reclassify, TypeChange, can_reclassify, class_of_type,
    plan_fit_types, plan_reclassify, reclass_targets,
};
pub use rewrite::{Rewrite, Rewritten, can_rewrite, plan_rewrite, rewrite_targets};
pub use shapes::{ShapeChange, plan_separate_shapes};
pub use spatial::RelocationKind;

/// Error while validating or applying an edit operation on an [`IfcModel`].
#[derive(Debug, Error)]
pub enum EditError {
    #[error("{}", t!("edit-err-no-entity", id = .0))]
    EntityNotFound(EntityId),
    #[error("{}", t!("edit-err-class", class = .0))]
    UnknownClass(String),
    #[error("{}", t!("edit-err-attribute", class = .class, attr = .attr))]
    UnknownAttribute { class: String, attr: String },
    #[error("{}", t!("edit-err-invalid", why = .0))]
    InvalidValue(String),
    #[error("{}", t!("edit-err-model", why = .0))]
    InvalidModel(String),
    /// The operation cannot be done here, and this is why.
    #[error("{0}")]
    Stuck(String),
    #[error("{}", t!("edit-err-step", why = .0))]
    StepWrite(#[from] WriteError),
}

/// Where the position adjustment of a model goes in its file.
#[derive(Debug, Clone, PartialEq)]
pub enum Position {
    /// Everything moves: turns in plan around the origin of the file (radians)
    /// and then moves (m).
    Placements { angle: f64, shift: DVec3 },
    /// The file says it is somewhere else on the map, and nothing moves.
    Georeference(Coordinates),
}

/// A high-level edit operation on one or more elements of the model.
#[derive(Debug, Clone)]
pub enum EditOp {
    /// Sets or clears a direct attribute (e.g. `Name`, `Description`,
    /// `ObjectType`, `Tag`, `PredefinedType`).
    SetAttribute {
        entity: EntityId,
        attr: String,
        value: AttrValue,
    },
    /// Changes fields of the address of a site or building.
    SetAddress {
        entity: EntityId,
        fields: Vec<(String, AttrValue)>,
    },
    /// Changes fields of a role or address of a person or organization; without
    /// `part`, adds one.
    SetPart {
        owner: EntityId,
        /// `IfcActorRole`, `IfcPostalAddress` or `IfcTelecomAddress`
        class: String,
        part: Option<EntityId>,
        fields: Vec<(String, AttrValue)>,
    },
    RemovePart {
        owner: EntityId,
        class: String,
        part: EntityId,
    },
    /// Changes a field of the file's header; a list takes one text per line.
    SetHeader {
        /// `FILE_NAME`
        record: String,
        index: usize,
        text: String,
    },
    /// Changes where the file says the project is.
    SetCoordinates(Coordinates),
    /// Writes in the file the position adjustment that the program had for the
    /// whole model.
    WritePosition {
        to: Position,
        /// The adjustment: east, north, height (m) and degrees. In the file, it
        /// no longer applies; it comes back when this is undone.
        shown: [f64; 4],
    },
    /// Sets or adds a property in an `IfcPropertySet`.
    SetProperty {
        entity: EntityId,
        pset: String,
        prop: String,
        value: PropValue,
        scope: PropertyScope,
    },
    /// Removes a property from an `IfcPropertySet`.
    RemoveProperty {
        entity: EntityId,
        pset: String,
        prop: String,
        scope: PropertyScope,
    },
    /// Removes an entire `IfcPropertySet` from the element.
    RemovePropertySet {
        entity: EntityId,
        pset: String,
        scope: PropertyScope,
    },
    /// Moves the element to another spatial container (storey, space, building,
    /// site) or aggregation.
    RelocateSpatial {
        entity: EntityId,
        target_container: EntityId,
        kind: RelocationKind,
        adjust_placement: bool,
    },
    /// Links the element to an `IfcSystem` (an existing one by name, or creates
    /// a new one).
    AssignSystem {
        entity: EntityId,
        system_name: String,
    },
    /// Links the element to an existing `IfcGroup`/`IfcSystem` by ID.
    AssignSystemById {
        entity: EntityId,
        group_id: EntityId,
    },
    /// Removes the element from an `IfcGroup`/`IfcSystem`.
    RemoveFromSystem {
        entity: EntityId,
        group_id: EntityId,
    },
    /// Associates a classification (`IfcClassificationReference` + optional
    /// `IfcClassification`).
    AssignClassification {
        entity: EntityId,
        system: Option<String>,
        code: String,
        name: Option<String>,
    },
    /// Removes a classification association from the element.
    RemoveClassification {
        entity: EntityId,
        system: Option<String>,
        code: Option<String>,
    },
    /// Assigns or adds an `IfcMaterial` (existing by name or created) to the
    /// element.
    AssignMaterial {
        entity: EntityId,
        name: String,
        category: Option<String>,
        replace_existing: bool,
    },
    /// Renames/edits an existing `IfcMaterial` (on this element only or shared
    /// across the model).
    RenameMaterial {
        entity: EntityId,
        material_id: EntityId,
        new_name: String,
        new_category: Option<String>,
        scope: MaterialScope,
    },
    /// Removes a material link (`material_id`, or all if `None`) from the
    /// element.
    RemoveMaterial {
        entity: EntityId,
        material_id: Option<EntityId>,
    },
    /// Changes the class of a group of elements (type and standard Psets
    /// follow).
    Reclassify(Reclassify),
    /// Changes the class of the types of these elements to the one the elements
    /// ask for; the elements stay as they are.
    FitTypes { entities: Vec<EntityId> },
    /// Replaces a repeated or invalid `GlobalId`.
    NewGlobalId { entity: EntityId },
    /// Points to the file's `IfcOwnerHistory`, or to a new one.
    SetOwnerHistory { entity: EntityId },
    /// Leaves each of these `IfcShapeRepresentation` with a single owner.
    SeparateShapes { entities: Vec<EntityId> },
    /// What a person chose where the file has two answers, or a wrong one.
    Decide {
        decision: Decision,
        entities: Vec<EntityId>,
    },
    /// Writes these records in the form the standard asks for.
    Rewrite {
        how: Rewrite,
        entities: Vec<EntityId>,
    },
    /// Takes out an element that is a copy of another. What ties it to the rest
    /// of the building passes to the one that stays.
    RemoveDuplicate {
        what: Duplicate,
        /// `GlobalId` of each element that goes and of the one that takes its
        /// place, for what points to them from outside the model (issues).
        guids: Vec<(String, String)>,
    },
}

/// Builds a surgical [`StepPatch`] for a batch of operations on `model`.
pub fn build_patch(model: &IfcModel, ops: &[EditOp]) -> Result<StepPatch, EditError> {
    let mut pb = context::PatchBuilder::new(model);
    for op in ops {
        match op {
            EditOp::SetAttribute {
                entity,
                attr,
                value,
            } => attrs::set_attribute(&mut pb, *entity, attr, value)?,
            EditOp::SetAddress { entity, fields } => {
                address::set_address(&mut pb, *entity, fields)?
            }
            EditOp::SetPart {
                owner,
                class,
                part,
                fields,
            } => people::set_part(&mut pb, *owner, class, *part, fields)?,
            EditOp::RemovePart { owner, class, part } => {
                people::remove_part(&mut pb, *owner, class, *part)?
            }
            EditOp::SetHeader {
                record,
                index,
                text,
            } => address::set_header(&mut pb, record, *index, text)?,
            EditOp::SetCoordinates(to) => coordinates::set_coordinates(&mut pb, to)?,
            EditOp::WritePosition { to, .. } => match to {
                Position::Placements { angle, shift } => {
                    motion::move_model(&mut pb, *angle, *shift)?
                }
                Position::Georeference(to) => coordinates::set_coordinates(&mut pb, to)?,
            },
            EditOp::SetProperty {
                entity,
                pset,
                prop,
                value,
                scope,
            } => pset::set_property(&mut pb, *entity, pset, prop, value, *scope)?,
            EditOp::RemoveProperty {
                entity,
                pset,
                prop,
                scope,
            } => pset::remove_property(&mut pb, *entity, pset, prop, *scope)?,
            EditOp::RemovePropertySet {
                entity,
                pset,
                scope,
            } => pset::remove_property_set(&mut pb, *entity, pset, *scope)?,
            EditOp::RelocateSpatial {
                entity,
                target_container,
                kind,
                adjust_placement,
            } => spatial::relocate_spatial(
                &mut pb,
                *entity,
                *target_container,
                *kind,
                *adjust_placement,
            )?,
            EditOp::AssignSystem {
                entity,
                system_name,
            } => relations::assign_system_by_name(&mut pb, *entity, system_name)?,
            EditOp::AssignSystemById { entity, group_id } => {
                relations::assign_system_id(&mut pb, *entity, *group_id)?
            }
            EditOp::RemoveFromSystem { entity, group_id } => {
                relations::remove_from_system(&mut pb, *entity, *group_id)?
            }
            EditOp::AssignClassification {
                entity,
                system,
                code,
                name,
            } => relations::assign_classification(
                &mut pb,
                *entity,
                system.as_deref(),
                code,
                name.as_deref(),
            )?,
            EditOp::RemoveClassification {
                entity,
                system,
                code,
            } => relations::remove_classification(
                &mut pb,
                *entity,
                system.as_deref(),
                code.as_deref(),
            )?,
            EditOp::AssignMaterial {
                entity,
                name,
                category,
                replace_existing,
            } => material::assign_material(
                &mut pb,
                *entity,
                name,
                category.as_deref(),
                *replace_existing,
            )?,
            EditOp::RenameMaterial {
                entity,
                material_id,
                new_name,
                new_category,
                scope,
            } => material::rename_material(
                &mut pb,
                *entity,
                *material_id,
                new_name,
                new_category.as_deref(),
                *scope,
            )?,
            EditOp::RemoveMaterial {
                entity,
                material_id,
            } => material::remove_material(&mut pb, *entity, *material_id)?,
            EditOp::Reclassify(req) => reclass::reclassify(&mut pb, req)?,
            EditOp::FitTypes { entities } => reclass::fit_types(&mut pb, entities)?,
            EditOp::SeparateShapes { entities } => {
                shapes::separate(&mut pb, entities)?;
            }
            EditOp::Decide { decision, entities } => {
                decide::decide(&mut pb, *decision, entities)?;
            }
            EditOp::Rewrite { how, entities } => {
                for &id in entities {
                    rewrite::rewrite(&mut pb, *how, id)?;
                }
            }
            EditOp::RemoveDuplicate { what, .. } => {
                duplicate::remove_duplicate(&mut pb, *what)?;
            }
            EditOp::NewGlobalId { entity } => {
                let guid = OwnedValue::String(new_ifc_guid());
                attrs::replace(&mut pb, *entity, "GlobalId", guid)?
            }
            EditOp::SetOwnerHistory { entity } => {
                let owner = pb.owner_history();
                attrs::replace(&mut pb, *entity, "OwnerHistory", owner)?
            }
        }
    }
    people::check_people(&pb, ops)?;
    Ok(pb.into_patch())
}

/// Applies a batch of operations to `model` and returns the new STEP bytes.
pub fn apply_ops_to_bytes(model: &IfcModel, ops: &[EditOp]) -> Result<Vec<u8>, EditError> {
    let patch = build_patch(model, ops)?;
    Ok(patch.apply(model.step())?)
}

/// Applies a batch of operations to `model` and returns the new reindexed
/// [`IfcModel`].
pub fn apply_ops_to_model(model: &IfcModel, ops: &[EditOp]) -> Result<IfcModel, EditError> {
    let bytes = apply_ops_to_bytes(model, ops)?;
    IfcModel::from_bytes(bytes).map_err(|e| EditError::InvalidModel(e.to_string()))
}
