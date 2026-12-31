//! One owner for each `IfcShapeRepresentation`, as the rule
//! `IfcShapeModel.WR11` asks: a product, a type or a `IfcShapeAspect`.
//!
//! An extra `IfcProductDefinitionShape` that no product uses gives way to the
//! one of the product. In a shape that several share, each one gets a copy of
//! the record; the geometry in it stays shared.

use std::collections::BTreeMap;

use clareza_model::{EntityId, IfcModel};
use clareza_step::OwnedValue;

use crate::EditError;
use crate::context::{PatchBuilder, args_contain_ref, list_refs};

/// Class of each owner and its attribute with the shape, in the order in which
/// they keep the original.
const OWNERS: [(&str, &str); 3] = [
    ("IfcProductRepresentation", "Representations"),
    ("IfcRepresentationMap", "MappedRepresentation"),
    ("IfcShapeAspect", "ShapeRepresentations"),
];

/// What [`crate::EditOp::SeparateShapes`] is going to do with a shape.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShapeChange {
    pub shape: EntityId,
    /// `IfcProductDefinitionShape` that no product uses, removed.
    pub removed: usize,
    /// New records, one for each owner besides the first.
    pub copies: usize,
}

pub fn plan_separate_shapes(
    model: &IfcModel,
    shapes: &[EntityId],
) -> Result<Vec<ShapeChange>, EditError> {
    separate(&mut PatchBuilder::new(model), shapes)
}

pub(crate) fn separate(
    pb: &mut PatchBuilder<'_>,
    shapes: &[EntityId],
) -> Result<Vec<ShapeChange>, EditError> {
    let mut out = Vec::new();
    // At the end, all at once: a layer may list the whole model.
    let mut on_layers: BTreeMap<EntityId, Vec<EntityId>> = BTreeMap::new();
    for &shape in shapes {
        let mut layers = Vec::new();
        let mut owners: Vec<(usize, EntityId)> = Vec::new();
        for id in pb.referrers_of(shape) {
            let owner = OWNERS.iter().position(|(class, _)| pb.is_a(id, class));
            match owner {
                Some(rank) => owners.push((rank, id)),
                None if pb.is_a(id, "IfcPresentationLayerAssignment") => layers.push(id),
                None => {}
            }
        }
        owners.sort_unstable();
        let removed = drop_extra(pb, &mut owners)?;
        let mut copies = 0;
        for &(rank, owner) in owners.iter().skip(1) {
            let class = pb
                .class_name(shape)
                .ok_or(EditError::EntityNotFound(shape))?
                .to_owned();
            let args = pb.get_args(shape)?;
            let copy = pb.insert(&class, args);
            redirect(pb, owner, OWNERS[rank].1, shape, copy)?;
            for &layer in &layers {
                on_layers.entry(layer).or_default().push(copy);
            }
            copies += 1;
        }
        if removed + copies > 0 {
            out.push(ShapeChange {
                shape,
                removed,
                copies,
            });
        }
    }
    for (layer, copies) in on_layers {
        let mut args = pb.get_args(layer)?;
        let at = pb.attr_idx(layer, "AssignedItems");
        if let Some(OwnedValue::List(items)) = at.and_then(|i| args.get_mut(i)) {
            items.extend(copies.into_iter().map(OwnedValue::Ref));
            pb.set_args(layer, args);
        }
    }
    Ok(out)
}

/// Removes from `owners` and from the file the `IfcProductDefinitionShape` that
/// only `IfcShapeAspect` use, when the one of a product has all it has.
fn drop_extra(
    pb: &mut PatchBuilder<'_>,
    owners: &mut Vec<(usize, EntityId)>,
) -> Result<usize, EditError> {
    // Who uses each one, and whether they are all aspects.
    let mut defs: Vec<(EntityId, Vec<EntityId>, bool)> = Vec::new();
    for &(_, id) in owners.iter() {
        if pb.is_a(id, "IfcProductDefinitionShape") {
            let by = pb.referrers_of(id);
            let extra = by.iter().all(|&r| pb.is_a(r, "IfcShapeAspect"));
            defs.push((id, by, extra));
        }
    }
    let shapes_of = |pb: &PatchBuilder<'_>, id| -> Result<Vec<EntityId>, EditError> {
        let args = pb.get_args(id)?;
        let at = pb.attr_idx(id, "Representations");
        Ok(at.and_then(|i| args.get(i)).map_or(vec![], list_refs))
    };
    let mut removed = 0;
    for (id, aspects, _) in defs.iter().filter(|(.., extra)| *extra) {
        let its = shapes_of(pb, *id)?;
        let mut keeper = None;
        for (other, ..) in defs.iter().filter(|(.., extra)| !extra) {
            let all = shapes_of(pb, *other)?;
            if its.iter().all(|s| all.contains(s)) {
                keeper = Some(*other);
                break;
            }
        }
        let Some(keeper) = keeper else {
            continue;
        };
        for &aspect in aspects {
            redirect(pb, aspect, "PartOfProductDefinitionShape", *id, keeper)?;
        }
        pb.delete(*id);
        owners.retain(|(_, o)| o != id);
        removed += 1;
    }
    // One that stays is the last to keep the original.
    let extra = |id| defs.iter().any(|(d, _, extra)| *d == id && *extra);
    owners.sort_by_key(|&(rank, id)| (rank, extra(id), id));
    Ok(removed)
}

/// `attr` of `id` points to `new` where it pointed to `old`.
fn redirect(
    pb: &mut PatchBuilder<'_>,
    id: EntityId,
    attr: &str,
    old: EntityId,
    new: EntityId,
) -> Result<(), EditError> {
    let mut args = pb.get_args(id)?;
    let at = pb.attr_idx(id, attr).filter(|&i| i < args.len());
    if let Some(slot) = at
        .map(|i| &mut args[i])
        .filter(|v| args_contain_ref(std::slice::from_ref(*v), old))
    {
        swap(slot, old, new);
        pb.set_args(id, args);
    }
    Ok(())
}

pub(crate) fn swap(v: &mut OwnedValue, old: EntityId, new: EntityId) {
    match v {
        OwnedValue::Ref(id) if *id == old => *id = new,
        OwnedValue::List(items) => items.iter_mut().for_each(|i| swap(i, old, new)),
        OwnedValue::Typed(_, inner) => swap(inner, old, new),
        _ => {}
    }
}
