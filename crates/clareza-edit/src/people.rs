//! People, organizations and programs the file names, and what the first two
//! have in lists: roles (`IfcActorRole`) and addresses (`IfcAddress`).

use clareza_i18n::t;
use clareza_model::{Entity, EntityId, IfcModel};
use clareza_schema::{AttrType, EntityDef, Schema};
use clareza_step::OwnedValue;

use crate::address::{check, fill};
use crate::attrs::{AttrValue, EditableAttr, editable_attributes, editable_of};
use crate::context::PatchBuilder;
use crate::{EditError, EditOp};

const PERSON: &str = "IfcPerson";

/// A list of a person or organization.
#[derive(Debug, Clone, PartialEq)]
pub struct PartList {
    /// `Roles`
    pub attr: &'static str,
    /// What can go in it.
    pub classes: Vec<&'static str>,
    pub parts: Vec<Part>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Part {
    pub id: EntityId,
    pub class: &'static str,
    pub fields: Vec<EditableAttr>,
}

/// Not an element, but its attributes can be edited all the same.
pub fn is_actor(e: Entity<'_>) -> bool {
    [
        PERSON,
        "IfcOrganization",
        "IfcPersonAndOrganization",
        "IfcApplication",
    ]
    .iter()
    .any(|c| e.is_a(c))
}

/// The classes of a list of roles or addresses.
fn classes_of(schema: &Schema, ty: &AttrType) -> Vec<&'static str> {
    let AttrType::Aggregate(list) = ty else {
        return Vec::new();
    };
    let AttrType::Entity(idx) = list.element else {
        return Vec::new();
    };
    let def = schema.entity(idx);
    match def.name {
        "IfcActorRole" => vec![def.name],
        "IfcAddress" => (def.subtypes.iter())
            .map(|&s| schema.entity(s).name)
            .collect(),
        _ => Vec::new(),
    }
}

/// The lists of roles and addresses of an entity, also the empty ones. None if
/// its class has no such lists.
pub fn part_lists(model: &IfcModel, owner: EntityId) -> Vec<PartList> {
    let Some(e) = model.entity(owner) else {
        return Vec::new();
    };
    let Some(def) = e.def().filter(|_| is_actor(e)) else {
        return Vec::new();
    };
    let lists = def.attributes.iter().filter_map(|a| {
        let classes = classes_of(model.schema(), &a.ty);
        if classes.is_empty() {
            return None;
        }
        let parts = (e.get_entities(a.name).into_iter())
            .filter_map(|p| {
                let class = p.def()?.name;
                classes.contains(&class).then(|| Part {
                    id: p.id(),
                    class,
                    fields: editable_attributes(model, p.id()),
                })
            })
            .collect();
        Some(PartList {
            attr: a.name,
            classes,
            parts,
        })
    });
    lists.collect()
}

/// The fields of a role or address that does not exist yet.
pub fn part_fields(model: &IfcModel, class: &str) -> Vec<EditableAttr> {
    let schema = model.schema();
    let def = schema.entity_idx(class).map(|i| schema.entity(i));
    def.map_or_else(Vec::new, |d| editable_of(schema, d, &[]))
}

/// Position of the list of `owner` that takes this class.
fn list_for(schema: &Schema, owner: &EntityDef, class: &str) -> Result<usize, EditError> {
    let takes = |ty| {
        let all = classes_of(schema, ty);
        all.iter().any(|c| c.eq_ignore_ascii_case(class))
    };
    let at = owner.attributes.iter().position(|a| takes(&a.ty));
    at.ok_or_else(|| EditError::UnknownAttribute {
        class: owner.name.to_owned(),
        attr: class.to_owned(),
    })
}

/// The arguments of the owner, the position of the list and what is in it.
type Listed = (Vec<OwnedValue>, usize, Vec<OwnedValue>);

fn listed(pb: &PatchBuilder<'_>, owner: EntityId, class: &str) -> Result<Listed, EditError> {
    let def = pb
        .entity_def(owner)
        .ok_or(EditError::EntityNotFound(owner))?;
    let at = list_for(pb.schema, def, class)?;
    let args = pb.get_args(owner)?;
    let items = match args.get(at) {
        Some(OwnedValue::List(items)) => items.clone(),
        _ => Vec::new(),
    };
    Ok((args, at, items))
}

/// Where a part is in the list. An earlier change of the same batch may have
/// put a copy in its place.
fn place(
    pb: &PatchBuilder<'_>,
    owner: EntityId,
    items: &[OwnedValue],
    part: EntityId,
) -> Result<(usize, EntityId), EditError> {
    let now = *pb.copies.get(&(owner, part)).unwrap_or(&part);
    let at = items.iter().position(|v| *v == OwnedValue::Ref(now));
    at.map(|i| (i, now)).ok_or(EditError::EntityNotFound(part))
}

/// Changes fields of a role or address; without `part`, creates it at the end
/// of the list. One that others also use is copied.
pub(crate) fn set_part(
    pb: &mut PatchBuilder<'_>,
    owner: EntityId,
    class: &str,
    part: Option<EntityId>,
    fields: &[(String, AttrValue)],
) -> Result<(), EditError> {
    let (mut owner_args, at, mut items) = listed(pb, owner, class)?;
    let idx =
        (pb.schema.entity_idx(class)).ok_or_else(|| EditError::UnknownClass(class.to_owned()))?;
    let def = pb.schema.entity(idx);
    let current = part.map(|p| place(pb, owner, &items, p)).transpose()?;
    let mut args = match current {
        Some((_, id)) if pb.entity_def(id).is_some_and(|d| d.name == def.name) => {
            pb.get_args(id)?
        }
        Some((_, id)) => return Err(EditError::EntityNotFound(id)),
        None => pb.build_args(class, &[])?,
    };
    fill(pb.schema, def, &mut args, fields)?;
    check(def, &args)?;
    if let Some((_, id)) = current.filter(|(_, id)| pb.referrer_count(*id) < 2) {
        pb.set_args(id, args);
        return Ok(());
    }
    let new = pb.insert(def.name, args);
    match (current, part) {
        (Some((i, _)), Some(part)) => {
            items[i] = OwnedValue::Ref(new);
            pb.copies.insert((owner, part), new);
        }
        _ => items.push(OwnedValue::Ref(new)),
    }
    owner_args[at] = OwnedValue::List(items);
    pb.set_args(owner, owner_args);
    Ok(())
}

/// Takes a role or address out of the list. One that nothing else uses leaves
/// the file.
pub(crate) fn remove_part(
    pb: &mut PatchBuilder<'_>,
    owner: EntityId,
    class: &str,
    part: EntityId,
) -> Result<(), EditError> {
    let (mut owner_args, at, mut items) = listed(pb, owner, class)?;
    let (i, id) = place(pb, owner, &items, part)?;
    items.remove(i);
    owner_args[at] = match items.is_empty() {
        // The standard has no empty list.
        true => OwnedValue::Null,
        false => OwnedValue::List(items),
    };
    pb.set_args(owner, owner_args);
    if pb.referrer_count(id) == 0 {
        pb.delete(id);
    }
    Ok(())
}

/// A person needs a name. Only at the end: a name can move from one field to
/// another in two operations. One that was already without a name stays
/// editable.
pub(crate) fn check_people(pb: &PatchBuilder<'_>, ops: &[EditOp]) -> Result<(), EditError> {
    for op in ops {
        let EditOp::SetAttribute { entity, .. } = op else {
            continue;
        };
        if !pb.is_a(*entity, PERSON) {
            continue;
        }
        let Some(def) = pb.entity_def(*entity) else {
            continue;
        };
        let named = |args: &[OwnedValue]| {
            let has = |name: &str| {
                let i = def.attributes.iter().position(|a| a.name == name);
                (i.and_then(|i| args.get(i))).is_some_and(|v| *v != OwnedValue::Null)
            };
            let name = has("FamilyName") || has("GivenName");
            // In IFC2x3 the identification, there called Id, is not enough.
            name || has("Identification") && !has("MiddleNames")
        };
        let before = PatchBuilder::new(pb.model).get_args(*entity);
        if before.is_ok_and(|a| named(&a)) && !named(&pb.get_args(*entity)?) {
            return Err(EditError::InvalidValue(t!("edit-err-person").into()));
        }
    }
    Ok(())
}
