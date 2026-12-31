//! Postal address of the site and of the building (`IfcPostalAddress`).

use clareza_i18n::t;
use clareza_model::{EntityId, IfcModel};
use clareza_schema::{AttrType, EntityDef, Schema};
use clareza_step::{OwnedValue, Value};

use crate::attrs::{AttrValue, EditableAttr, editable_of, encode_for_type};
use crate::context::PatchBuilder;
use crate::{EditError, EditOp};

const CLASS: &str = "IfcPostalAddress";

/// The standard asks for at least one of these.
const PLACE: [&str; 7] = [
    "InternalLocation",
    "AddressLines",
    "PostalBox",
    "Town",
    "Region",
    "PostalCode",
    "Country",
];

const CONTACT: [&str; 6] = [
    "TelephoneNumbers",
    "FacsimileNumbers",
    "PagerNumber",
    "ElectronicMailAddresses",
    "WWWHomePageURL",
    "MessagingIDs",
];

/// Position of the attribute that takes an address (`SiteAddress`,
/// `BuildingAddress`).
fn place_of(schema: &Schema, def: &EntityDef) -> Option<usize> {
    let class = schema.entity_idx(CLASS)?;
    (def.attributes.iter()).position(|a| matches!(a.ty, AttrType::Entity(c) if c == class))
}

/// The fields of the address of an entity, also when it has none yet. `None` if
/// its class takes no address.
pub fn address_attributes(model: &IfcModel, entity: EntityId) -> Option<Vec<EditableAttr>> {
    let e = model.entity(entity)?;
    let schema = model.schema();
    let at = place_of(schema, e.def()?)?;
    let address = (e.get_entity(e.attr_name(at)?)).filter(|a| a.is_a(CLASS));
    let args: Vec<Value<'_>> = address.map(|a| a.args()).unwrap_or_default();
    let def = schema.entity(schema.entity_idx(CLASS)?);
    Some(editable_of(schema, def, &args))
}

/// Changes the given fields of the address: creates it if there is none, and
/// removes it if nothing is left. An address that others also use is copied.
pub(crate) fn set_address(
    pb: &mut PatchBuilder<'_>,
    entity: EntityId,
    fields: &[(String, AttrValue)],
) -> Result<(), EditError> {
    let owner = pb
        .entity_def(entity)
        .ok_or(EditError::EntityNotFound(entity))?;
    let at = place_of(pb.schema, owner).ok_or_else(|| EditError::UnknownAttribute {
        class: owner.name.to_owned(),
        attr: CLASS.to_owned(),
    })?;
    let mut owner_args = pb.get_args(entity)?;
    let current = match owner_args.get(at) {
        // In a malformed file it can be something else: it stays as it is, and
        // the address is created.
        Some(OwnedValue::Ref(id)) => Some(*id).filter(|&id| pb.is_a(id, CLASS)),
        _ => None,
    };
    let idx =
        (pb.schema.entity_idx(CLASS)).ok_or_else(|| EditError::UnknownClass(CLASS.to_owned()))?;
    let def = pb.schema.entity(idx);
    let mut args = match current {
        Some(id) => pb.get_args(id)?,
        None => pb.build_args(CLASS, &[])?,
    };
    fill(pb.schema, def, &mut args, fields)?;
    let shared = current.is_some_and(|id| pb.referrer_count(id) > 1);
    if args.iter().all(|v| matches!(v, OwnedValue::Null)) {
        owner_args[at] = OwnedValue::Null;
        pb.set_args(entity, owner_args);
        if let Some(id) = current.filter(|_| !shared) {
            pb.delete(id);
        }
        return Ok(());
    }
    check(def, &args)?;
    match current {
        Some(id) if !shared => pb.set_args(id, args),
        _ => {
            let id = pb.insert(CLASS, args);
            owner_args[at] = OwnedValue::Ref(id);
            pb.set_args(entity, owner_args);
        }
    }
    Ok(())
}

fn position(def: &EntityDef, name: &str) -> Option<usize> {
    let mut all = def.attributes.iter();
    all.position(|a| a.name.eq_ignore_ascii_case(name))
}

/// Puts the given fields in the arguments of a `def`. A blank text clears the
/// field.
pub(crate) fn fill(
    schema: &'static Schema,
    def: &EntityDef,
    args: &mut [OwnedValue],
    fields: &[(String, AttrValue)],
) -> Result<(), EditError> {
    for (name, value) in fields {
        let i = position(def, name).ok_or_else(|| EditError::UnknownAttribute {
            class: def.name.to_owned(),
            attr: name.clone(),
        })?;
        let value = match value {
            AttrValue::Text(s) if s.trim().is_empty() => &AttrValue::Null,
            v => v,
        };
        let a = &def.attributes[i];
        args[i] = encode_for_type(schema, &a.ty, a.optional, a.name, value)?;
    }
    Ok(())
}

/// What the standard asks of an address or role as a whole.
pub(crate) fn check(def: &EntityDef, args: &[OwnedValue]) -> Result<(), EditError> {
    let value = |name: &str| {
        let value = position(def, name).and_then(|i| args.get(i));
        value.filter(|v| !matches!(v, OwnedValue::Null))
    };
    let any = |names: &[&str]| names.iter().any(|n| value(n).is_some());
    // Of its own choice, but not said which.
    let unsaid = |name: &str, own: &str| {
        let user_defined = matches!(value(name), Some(OwnedValue::Enum(p)) if p == "USERDEFINED");
        user_defined && value(own).is_none()
    };
    let wrong = match def.name {
        CLASS if !any(&PLACE) => t!("edit-err-address"),
        "IfcTelecomAddress" if !any(&CONTACT) => t!("edit-err-contact"),
        "IfcActorRole" if value("Role").is_none() => t!("edit-err-role"),
        "IfcActorRole" if unsaid("Role", "UserDefinedRole") => t!("edit-err-role-own"),
        _ if unsaid("Purpose", "UserDefinedPurpose") => t!("edit-err-address-purpose"),
        _ => return Ok(()),
    };
    Err(EditError::InvalidValue(wrong.into()))
}

/// Changes a field of the header. A list takes one text per line, and never
/// stays without any.
pub(crate) fn set_header(
    pb: &mut PatchBuilder<'_>,
    record: &str,
    index: usize,
    text: &str,
) -> Result<(), EditError> {
    let mut args = pb.header_args(record)?;
    let Some(slot) = args.get_mut(index) else {
        return Err(EditError::InvalidModel(t!(
            "edit-err-header",
            record = record
        )));
    };
    let own = |s: &str| OwnedValue::String(s.trim().to_owned());
    let list = (pb.model.header_fields().into_iter())
        .any(|f| f.record.eq_ignore_ascii_case(record) && f.index == index && f.list);
    *slot = match list {
        false => own(text),
        true => {
            let mut all: Vec<_> = (text.lines())
                .filter(|l| !l.trim().is_empty())
                .map(own)
                .collect();
            if all.is_empty() {
                all.push(own(""));
            }
            OwnedValue::List(all)
        }
    };
    pb.set_header_args(record, args);
    Ok(())
}

/// The operations that take the header from what it is to these texts.
pub fn header_ops<'a>(
    model: &IfcModel,
    texts: impl IntoIterator<Item = (&'a str, usize, &'a str)>,
) -> Vec<EditOp> {
    let now = model.header_fields();
    // Spaces around and empty lines are not kept: by themselves, they change
    // nothing.
    let kept = |text: &str| {
        let all = text.lines().map(str::trim).filter(|l| !l.is_empty());
        all.map(str::to_owned).collect::<Vec<_>>()
    };
    let changed = |record: &str, index: usize, text: &str| {
        (now.iter()).any(|f| {
            f.record == record && f.index == index && f.text != text && kept(&f.text) != kept(text)
        })
    };
    (texts.into_iter())
        .filter(|(record, index, text)| changed(record, *index, text))
        .map(|(record, index, text)| EditOp::SetHeader {
            record: record.to_owned(),
            index,
            text: text.to_owned(),
        })
        .collect()
}
