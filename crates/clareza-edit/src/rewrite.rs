//! What has a single right way to be written: each [`Rewrite`] says the same
//! thing as before, in the form the standard asks for. Whatever could mean
//! something else stays as it is, for a person to decide.

use std::collections::{HashMap, HashSet};

use clareza_i18n::t;
use clareza_model::{Entity, EntityId, IfcModel};
use clareza_schema::{Aggregate, AttrType, AttributeDef, Schema, SimpleType, TypeKind};
use clareza_step::OwnedValue;

use crate::EditError;
use crate::context::{PatchBuilder, list_refs, owned_str};
use crate::spatial::{RelocationKind, relocate_spatial};

/// What is written again.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Rewrite {
    /// The value in the form its attribute asks for: `*`, `$`, `()`, number,
    /// option.
    Notation,
    /// Attributes left over or missing at the end, all empty.
    Ending,
    /// Dimensions of a unit.
    Unit,
    /// A unit says that it measures something else: `ft²` as a length.
    UnitKind,
    /// `TrueNorth` with two ratios.
    North,
    /// Date of the last change of what was only created.
    Date,
    /// An address with nothing in it.
    Address,
    /// The same property twice, or the same property set.
    Repeated,
    /// Items of a layer instead of whole shapes.
    Layer,
    /// `RepresentationType` that matches the items.
    ShapeType,
    /// A relationship with nothing on one side.
    EmptyLink,
    /// The curve of an edge without a second trim.
    Trim,
    /// The placement of what is at the origin without saying so.
    Origin,
    /// A space is part of the storey, not contained in it.
    SpaceLink,
}

/// What changed in a record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rewritten {
    pub entity: EntityId,
    /// Attribute, before and after. Empty: the record was removed, or what
    /// changed is around it.
    pub attributes: Vec<(&'static str, String, String)>,
    pub removed: bool,
}

/// Whether `how` solves what was found in `attr` of `id` (`None`: in all of
/// it).
pub fn can_rewrite(model: &IfcModel, how: Rewrite, id: EntityId, attr: Option<&str>) -> bool {
    let mut pb = PatchBuilder::new(model);
    if let (Rewrite::Notation, Some(name)) = (how, attr) {
        return pb.attr_idx(id, name).is_some_and(|i| {
            pb.get_args(id)
                .is_ok_and(|args| noted(&pb, id, &args, i).is_some())
        });
    }
    let targets = rewrite_targets(model, how, id);
    !targets.is_empty()
        && (targets.into_iter()).all(|id| rewrite(&mut pb, how, id).is_ok_and(|done| done))
}

/// The records that change to solve a finding of `id`.
pub fn rewrite_targets(model: &IfcModel, how: Rewrite, id: EntityId) -> Vec<EntityId> {
    match how {
        Rewrite::Trim => trimmed_edges(model, id),
        Rewrite::UnitKind => mistaken_units(model, id),
        // The finding is in the space or in the relationship.
        Rewrite::SpaceLink => model.entity(id).map_or(vec![], |e| {
            match e.is_a("IfcRelContainedInSpatialStructure") {
                true => (e.get_entities("RelatedElements").iter())
                    .filter(|e| e.is_a("IfcSpatialStructureElement"))
                    .map(|e| e.id())
                    .collect(),
                false => vec![id],
            }
        }),
        _ => vec![id],
    }
}

/// What changes in each of `ids`, which come from [`rewrite_targets`].
pub fn plan_rewrite(
    model: &IfcModel,
    how: Rewrite,
    ids: &[EntityId],
) -> Result<Vec<Rewritten>, EditError> {
    let mut pb = PatchBuilder::new(model);
    let mut done = Vec::new();
    for &id in ids {
        if rewrite(&mut pb, how, id)? {
            done.push(id);
        }
    }
    Ok(done.into_iter().map(|id| changes(&pb, id)).collect())
}

pub(crate) fn changes(pb: &PatchBuilder<'_>, id: EntityId) -> Rewritten {
    let mut attributes = Vec::new();
    let now = pb.get_args(id);
    if let (Ok(now), Some(e), Some(def)) = (&now, pb.model.entity(id), pb.entity_def(id)) {
        let old = OwnedValue::from_slice(&e.args());
        for (i, attr) in def.attributes.iter().enumerate() {
            if old.get(i) != now.get(i) {
                let show = |v: Option<&OwnedValue>| v.map_or(String::new(), |v| shown(pb, v));
                attributes.push((attr.name, show(old.get(i)), show(now.get(i))));
            }
        }
    }
    Rewritten {
        entity: id,
        attributes,
        removed: now.is_err(),
    }
}

/// STEP text of a value, short enough for a line. What this batch created has
/// no number yet that anyone knows: its content says more.
fn shown(pb: &PatchBuilder<'_>, v: &OwnedValue) -> String {
    const LONG: usize = 60;
    let text = |v: &OwnedValue| {
        let mut out = String::new();
        v.format_step(&mut out);
        out
    };
    let full = match v {
        OwnedValue::List(items) if items.len() > 3 => {
            return t!("rewrite-items", n = items.len());
        }
        OwnedValue::Ref(id) if pb.model.entity(*id).is_none() => {
            let args = pb.get_args(*id).unwrap_or_default();
            let args: Vec<String> = args.iter().map(text).collect();
            let class = pb.entity_def(*id).map_or("", |d| d.name);
            format!("{class}({})", args.join(","))
        }
        v => text(v),
    };
    match full.char_indices().nth(LONG) {
        Some((at, _)) => format!("{}…", &full[..at]),
        None => full,
    }
}

/// `false`: nothing to do, or not in a way that is certain.
pub(crate) fn rewrite(
    pb: &mut PatchBuilder<'_>,
    how: Rewrite,
    id: EntityId,
) -> Result<bool, EditError> {
    if pb.class_name(id).is_none() {
        return Ok(false);
    }
    if how == Rewrite::Ending {
        return Ok(ending(pb, id));
    }
    let args = pb.get_args(id)?;
    let done = match how {
        Rewrite::Ending => false,
        Rewrite::Notation => notation(pb, id, args),
        Rewrite::Unit => unit(pb, id, args)?.is_some(),
        Rewrite::UnitKind => unit_kind(pb, id, args)?,
        Rewrite::North => north(pb, id, args)?.is_some(),
        Rewrite::Date => date(pb, id, args).is_some(),
        Rewrite::Address => empty_address(pb, id, &args)?,
        Rewrite::Repeated if pb.is_a(id, "IfcObjectDefinition") => repeated_sets(pb, id)?,
        Rewrite::Repeated => repeated_properties(pb, id, args)?,
        Rewrite::Layer => layer(pb, id, args)?,
        Rewrite::ShapeType => shape_type(pb, id, args).is_some(),
        Rewrite::EmptyLink => empty_link(pb, id, &args),
        Rewrite::Trim => trim(pb, id, args)?.is_some(),
        Rewrite::Origin => origin(pb, id, args)?.is_some(),
        Rewrite::SpaceLink => space_link(pb, id)?,
    };
    Ok(done)
}

// ------------------------------------------------------------------- notation

fn notation(pb: &mut PatchBuilder<'_>, id: EntityId, mut args: Vec<OwnedValue>) -> bool {
    let new: Vec<_> = (0..args.len())
        .filter_map(|i| Some((i, noted(pb, id, &args, i)?)))
        .collect();
    let any = !new.is_empty();
    for (i, v) in new {
        args[i] = v;
    }
    if any {
        pb.set_args(id, args);
    }
    any
}

/// The argument `i` as its attribute asks. `None`: it is already so, or there
/// is no telling what it should be.
fn noted(pb: &PatchBuilder<'_>, id: EntityId, args: &[OwnedValue], i: usize) -> Option<OwnedValue> {
    let attr = &pb.entity_def(id)?.attributes[i];
    let v = args.get(i)?;
    if attr.derived {
        return (*v != OwnedValue::Derived && same_as_derived(pb, id, args, i))
            .then_some(OwnedValue::Derived);
    }
    let list = aggregate(pb.schema, &attr.ty);
    let empty = match v {
        OwnedValue::Derived => true,
        OwnedValue::Typed(_, inner) => **inner == OwnedValue::Null,
        OwnedValue::List(items) => items.is_empty() && list.is_some_and(|l| l.lower > 0),
        _ => false,
    };
    let blank = || match attr.optional {
        true => Some(OwnedValue::Null),
        false => list
            .filter(|l| l.lower == 0)
            .map(|_| OwnedValue::List(vec![])),
    };
    match v {
        _ if empty => blank(),
        OwnedValue::Null if !attr.optional => blank(),
        _ => typed(pb.schema, v, &attr.ty),
    }
}

/// What is written in a derived attribute adds nothing: it is empty, or it is
/// what the standard derives.
fn same_as_derived(pb: &PatchBuilder<'_>, id: EntityId, args: &[OwnedValue], i: usize) -> bool {
    let v = &args[i];
    if matches!(v, OwnedValue::Null | OwnedValue::Integer(0)) {
        return true;
    }
    let from = |attr: &str, name: &str| -> Option<OwnedValue> {
        let OwnedValue::Ref(other) = args[pb.attr_idx(id, attr)?] else {
            return None;
        };
        let value = pb.get_args(other).ok()?;
        value.into_iter().nth(pb.attr_idx(other, name)?)
    };
    let name = pb.entity_def(id).map_or("", |d| d.attributes[i].name);
    let derived = if pb.is_a(id, "IfcOrientedEdge") {
        let turned =
            pb.attr_idx(id, "Orientation").map(|o| &args[o]) == Some(&OwnedValue::Enum("F".into()));
        match (name, turned) {
            ("EdgeStart", false) | ("EdgeEnd", true) => from("EdgeElement", "EdgeStart"),
            ("EdgeEnd", false) | ("EdgeStart", true) => from("EdgeElement", "EdgeEnd"),
            _ => None,
        }
    } else if pb.is_a(id, "IfcGeometricRepresentationSubContext") {
        from("ParentContext", name)
    } else {
        None
    };
    derived.as_ref() == Some(v)
}

fn aggregate(schema: &'static Schema, ty: &'static AttrType) -> Option<&'static Aggregate> {
    match ty {
        AttrType::Aggregate(a) => Some(a),
        AttrType::Type(t) => match &schema.type_def(*t).kind {
            TypeKind::Defined(inner) => aggregate(schema, inner),
            _ => None,
        },
        _ => None,
    }
}

/// A number or an option in the form that `ty` asks for.
fn typed(schema: &'static Schema, v: &OwnedValue, ty: &AttrType) -> Option<OwnedValue> {
    match (ty, v) {
        (AttrType::Aggregate(a), OwnedValue::List(items)) => {
            let new: Vec<_> = (items.iter())
                .map(|i| typed(schema, i, &a.element))
                .collect();
            new.iter().any(Option::is_some).then(|| {
                let kept = new.into_iter().zip(items);
                OwnedValue::List(kept.map(|(n, old)| n.unwrap_or(old.clone())).collect())
            })
        }
        (AttrType::Simple(s), _) => number(*s, v),
        (AttrType::Type(t), _) => {
            let def = schema.type_def(*t);
            match (&def.kind, v) {
                (TypeKind::Defined(inner), OwnedValue::Typed(name, value)) => {
                    let value = typed(schema, value, inner)?;
                    Some(OwnedValue::Typed(name.clone(), Box::new(value)))
                }
                (TypeKind::Defined(inner), _) => typed(schema, v, inner),
                (TypeKind::Enumeration(all), OwnedValue::String(text)) => {
                    let text = text.trim_matches('.');
                    let known = all.iter().find(|a| a.eq_ignore_ascii_case(text))?;
                    Some(OwnedValue::Enum((*known).to_owned()))
                }
                // In a select, the value says its type.
                (TypeKind::Select(_), OwnedValue::Typed(name, _)) => {
                    let own = schema.type_idx(name)?;
                    typed(schema, v, &AttrType::Type(own))
                }
                _ => None,
            }
        }
        _ => None,
    }
}

fn number(ty: SimpleType, v: &OwnedValue) -> Option<OwnedValue> {
    /// Above it, not every integer fits in an `f64`.
    const EXACT: f64 = 9_007_199_254_740_992.0;
    // `inf` and `nan` are also numbers for Rust.
    let digits = |s: &str| {
        s.chars().any(|c| c.is_ascii_digit())
            && (s.chars()).all(|c| c.is_ascii_digit() || matches!(c, '+' | '-' | '.' | 'e' | 'E'))
    };
    match (ty, v) {
        (SimpleType::Integer, OwnedValue::Real(r)) => {
            (r.fract() == 0.0 && r.abs() < EXACT).then_some(OwnedValue::Integer(*r as i64))
        }
        (SimpleType::Integer, OwnedValue::String(s)) => {
            let whole = s.trim().parse().ok()?;
            Some(OwnedValue::Integer(whole))
        }
        (SimpleType::Real | SimpleType::Number, OwnedValue::String(s)) if digits(s.trim()) => {
            let value: f64 = s.trim().parse().ok()?;
            value.is_finite().then_some(OwnedValue::Real(value))
        }
        _ => None,
    }
}

/// Only empty attributes come off or go in at the end: the others are still
/// each in its place.
fn ending(pb: &mut PatchBuilder<'_>, id: EntityId) -> bool {
    let (Some(e), Some(def)) = (pb.model.entity(id), pb.entity_def(id)) else {
        return false;
    };
    let mut args = OwnedValue::from_slice(&e.args());
    let wanted = def.attributes.len();
    let blank = |a: &AttributeDef| match a.derived {
        true => OwnedValue::Derived,
        false => OwnedValue::Null,
    };
    let ok = match args.len() > wanted {
        true => args[wanted..].iter().all(|v| *v == OwnedValue::Null),
        false => (def.attributes[args.len()..].iter()).all(|a| a.optional || a.derived),
    };
    if !ok || args.len() == wanted {
        return false;
    }
    args.truncate(wanted);
    let missing = def.attributes[args.len()..].iter().map(blank);
    args.extend(missing);
    pb.set_args(id, args);
    true
}

// ---------------------------------------------------------------------- units

fn text(s: &str) -> OwnedValue {
    OwnedValue::Enum(s.to_owned())
}

/// The `IfcSIUnit` of the file with this name and prefix, or a new one.
fn si_unit(
    pb: &mut PatchBuilder<'_>,
    kind: &str,
    prefix: OwnedValue,
    name: &str,
) -> Result<OwnedValue, EditError> {
    let args = pb.build_args(
        "IfcSIUnit",
        &[
            ("UnitType", text(kind)),
            ("Prefix", prefix),
            ("Name", text(name)),
        ],
    )?;
    let found = (pb.live_instances_of("IfcSIUnit", false).into_iter())
        .find(|&u| pb.get_args(u).is_ok_and(|a| a == args));
    Ok(OwnedValue::Ref(match found {
        Some(id) => id,
        None => pb.insert("IFCSIUNIT", args),
    }))
}

fn unit(
    pb: &mut PatchBuilder<'_>,
    id: EntityId,
    args: Vec<OwnedValue>,
) -> Result<Option<()>, EditError> {
    match pb.is_a(id, "IfcDerivedUnit") {
        true => derived_unit(pb, id, args),
        false => dimensions(pb, id, args),
    }
}

/// A derived unit has two elements or an exponent: `Pa` alone is `N/m²`, and
/// `W` alone is `J/s`.
fn derived_unit(
    pb: &mut PatchBuilder<'_>,
    id: EntityId,
    mut args: Vec<OwnedValue>,
) -> Result<Option<()>, EditError> {
    const SAME: [(&str, &str, [&str; 4], i64); 4] = [
        ("SOUNDPRESSUREUNIT", "PASCAL", NEWTON_METRE, -2),
        ("MODULUSOFELASTICITYUNIT", "PASCAL", NEWTON_METRE, -2),
        ("SHEARMODULUSUNIT", "PASCAL", NEWTON_METRE, -2),
        ("SOUNDPOWERUNIT", "WATT", JOULE_SECOND, -1),
    ];
    const NEWTON_METRE: [&str; 4] = ["FORCEUNIT", "NEWTON", "LENGTHUNIT", "METRE"];
    const JOULE_SECOND: [&str; 4] = ["ENERGYUNIT", "JOULE", "TIMEUNIT", "SECOND"];
    let get = |pb: &PatchBuilder<'_>, id, name: &str| -> Option<OwnedValue> {
        let at = pb.attr_idx(id, name)?;
        pb.get_args(id).ok()?.into_iter().nth(at)
    };
    let Some(at) = pb.attr_idx(id, "Elements") else {
        return Ok(None);
    };
    let (Some(OwnedValue::Enum(kind)), [element]) =
        (get(pb, id, "UnitType"), &list_refs(&args[at])[..])
    else {
        return Ok(None);
    };
    let element = *element;
    let (Some(OwnedValue::Integer(1)), Some(OwnedValue::Ref(si))) =
        (get(pb, element, "Exponent"), get(pb, element, "Unit"))
    else {
        return Ok(None);
    };
    if !pb.is_a(si, "IfcSIUnit") {
        return Ok(None);
    }
    let (Some(OwnedValue::Enum(name)), Some(prefix)) = (get(pb, si, "Name"), get(pb, si, "Prefix"))
    else {
        return Ok(None);
    };
    let same = (SAME.iter()).find(|(k, n, ..)| *k == kind && *n == name);
    let Some(&(_, _, [top_kind, top, base_kind, base], exponent)) = same else {
        return Ok(None);
    };
    let top = si_unit(pb, top_kind, prefix, top)?;
    let base = si_unit(pb, base_kind, OwnedValue::Null, base)?;
    let mut elements = Vec::new();
    for (unit, exponent) in [(top, 1), (base, exponent)] {
        let fields = [("Unit", unit), ("Exponent", OwnedValue::Integer(exponent))];
        let new = pb.build_args("IfcDerivedUnitElement", &fields)?;
        elements.push(OwnedValue::Ref(pb.insert("IFCDERIVEDUNITELEMENT", new)));
    }
    args[at] = OwnedValue::List(elements);
    pb.set_args(id, args);
    release(pb, element);
    release(pb, si);
    Ok(Some(()))
}

/// A converted unit has the dimensions of its kind, and the SI unit it is
/// converted to confirms the kind.
fn dimensions(
    pb: &mut PatchBuilder<'_>,
    id: EntityId,
    mut args: Vec<OwnedValue>,
) -> Result<Option<()>, EditError> {
    const KINDS: [(&str, [i64; 7]); 9] = [
        ("LENGTHUNIT", [1, 0, 0, 0, 0, 0, 0]),
        ("AREAUNIT", [2, 0, 0, 0, 0, 0, 0]),
        ("VOLUMEUNIT", [3, 0, 0, 0, 0, 0, 0]),
        ("MASSUNIT", [0, 1, 0, 0, 0, 0, 0]),
        ("TIMEUNIT", [0, 0, 1, 0, 0, 0, 0]),
        ("PLANEANGLEUNIT", [0, 0, 0, 0, 0, 0, 0]),
        ("FORCEUNIT", [1, 1, -2, 0, 0, 0, 0]),
        ("PRESSUREUNIT", [-1, 1, -2, 0, 0, 0, 0]),
        ("ENERGYUNIT", [2, 1, -2, 0, 0, 0, 0]),
    ];
    let kind_of = |pb: &PatchBuilder<'_>, id| -> Option<String> {
        let at = pb.attr_idx(id, "UnitType")?;
        match pb.get_args(id).ok()?.into_iter().nth(at)? {
            OwnedValue::Enum(k) => Some(k),
            _ => None,
        }
    };
    let si = pb.model.entity(id).and_then(|e| {
        (e.get_entity("ConversionFactor")?
            .get_entity("UnitComponent"))
        .filter(|u| u.is_a("IfcSIUnit"))
        .map(|u| u.id())
    });
    let Some(kind) =
        kind_of(pb, id).filter(|k| si.and_then(|u| kind_of(pb, u)).as_ref() == Some(k))
    else {
        return Ok(None);
    };
    let Some((_, exponents)) = KINDS.iter().find(|(k, _)| *k == kind) else {
        return Ok(None);
    };
    let Some(at) = pb.attr_idx(id, "Dimensions") else {
        return Ok(None);
    };
    let new: Vec<_> = exponents.iter().map(|&n| OwnedValue::Integer(n)).collect();
    let old = args[at].clone();
    if let OwnedValue::Ref(d) = old
        && pb.get_args(d).is_ok_and(|a| a == new)
    {
        return Ok(None);
    }
    args[at] = OwnedValue::Ref(pb.insert("IFCDIMENSIONALEXPONENTS", new));
    pb.set_args(id, args);
    release_all(pb, &old);
    Ok(Some(()))
}

/// What the SI unit measures, or the one that a converted unit comes from.
fn kind_by_name(unit: Entity<'_>) -> Option<&'static str> {
    const KINDS: [(&str, &str); 11] = [
        ("METRE", "LENGTHUNIT"),
        ("SQUARE_METRE", "AREAUNIT"),
        ("CUBIC_METRE", "VOLUMEUNIT"),
        ("GRAM", "MASSUNIT"),
        ("SECOND", "TIMEUNIT"),
        ("RADIAN", "PLANEANGLEUNIT"),
        ("STERADIAN", "SOLIDANGLEUNIT"),
        ("NEWTON", "FORCEUNIT"),
        ("PASCAL", "PRESSUREUNIT"),
        ("JOULE", "ENERGYUNIT"),
        ("WATT", "POWERUNIT"),
    ];
    let si = match unit.is_a("IfcConversionBasedUnit") {
        true => (unit.get_entity("ConversionFactor")?).get_entity("UnitComponent")?,
        false => unit,
    };
    let name = si.get_enum("Name").filter(|_| si.is_a("IfcSIUnit"))?;
    KINDS.iter().find(|(n, _)| *n == name).map(|(_, k)| *k)
}

/// The units of an `IfcUnitAssignment` with the kind of another one. None if
/// two would still measure the same: then it is for a person to choose.
fn mistaken_units(model: &IfcModel, id: EntityId) -> Vec<EntityId> {
    let units = (model.entity(id)).map_or(vec![], |e| e.get_entities("Units"));
    let (mut wrong, mut seen) = (Vec::new(), HashSet::new());
    for unit in units.into_iter().filter(|u| u.is_a("IfcNamedUnit")) {
        let said = unit.get_enum("UnitType");
        let kind = kind_by_name(unit).or(said);
        if kind != said {
            wrong.push(unit.id());
        }
        if kind.is_some_and(|k| k != "USERDEFINED" && !seen.insert(k)) {
            return Vec::new();
        }
    }
    wrong
}

fn unit_kind(
    pb: &mut PatchBuilder<'_>,
    id: EntityId,
    mut args: Vec<OwnedValue>,
) -> Result<bool, EditError> {
    let kind = pb.model.entity(id).and_then(kind_by_name);
    let (Some(kind), Some(at)) = (kind, pb.attr_idx(id, "UnitType")) else {
        return Ok(false);
    };
    args[at] = text(kind);
    pb.set_args(id, args.clone());
    if pb.is_a(id, "IfcConversionBasedUnit") {
        dimensions(pb, id, args)?;
    }
    Ok(true)
}

/// Removes a record that nothing refers to any more.
fn release(pb: &mut PatchBuilder<'_>, id: EntityId) {
    if pb.class_name(id).is_some() && !pb.is_used(id) {
        pb.delete(id);
    }
}

pub(crate) fn release_all(pb: &mut PatchBuilder<'_>, v: &OwnedValue) {
    for id in list_refs(v) {
        release(pb, id);
    }
}

// ------------------------------------------------------------- simple records

fn north(
    pb: &mut PatchBuilder<'_>,
    id: EntityId,
    mut args: Vec<OwnedValue>,
) -> Result<Option<()>, EditError> {
    let Some(at) = pb.attr_idx(id, "TrueNorth") else {
        return Ok(None);
    };
    let OwnedValue::Ref(old) = args[at] else {
        return Ok(None);
    };
    let ratios = pb.get_args(old)?;
    let Some(OwnedValue::List(ratios)) = ratios.first() else {
        return Ok(None);
    };
    let zero = |v: &OwnedValue| matches!(v, OwnedValue::Real(0.0) | OwnedValue::Integer(0));
    let [x, y, z] = &ratios[..] else {
        return Ok(None);
    };
    // Pointing up, it is not a north.
    if !zero(z) || zero(x) && zero(y) {
        return Ok(None);
    }
    let flat = OwnedValue::List(vec![x.clone(), y.clone()]);
    args[at] = OwnedValue::Ref(pb.insert("IFCDIRECTION", vec![flat]));
    pb.set_args(id, args);
    release(pb, old);
    Ok(Some(()))
}

fn date(pb: &mut PatchBuilder<'_>, id: EntityId, mut args: Vec<OwnedValue>) -> Option<()> {
    let action = pb.attr_idx(id, "ChangeAction")?;
    let last = pb.attr_idx(id, "LastModifiedDate")?;
    let created = pb.attr_idx(id, "CreationDate")?;
    let added = args[action] == text("ADDED") && args[last] == OwnedValue::Null;
    if !added || !matches!(args[created], OwnedValue::Integer(_)) {
        return None;
    }
    args[last] = args[created].clone();
    pb.set_args(id, args);
    Some(())
}

fn says_nothing(v: &OwnedValue) -> bool {
    match v {
        OwnedValue::Null => true,
        OwnedValue::String(s) => s.trim().is_empty(),
        OwnedValue::List(items) => items.iter().all(says_nothing),
        OwnedValue::Typed(_, inner) => says_nothing(inner),
        _ => false,
    }
}

fn empty_address(
    pb: &mut PatchBuilder<'_>,
    id: EntityId,
    args: &[OwnedValue],
) -> Result<bool, EditError> {
    if !args.iter().all(says_nothing) {
        return Ok(false);
    }
    let mut new = Vec::new();
    for by in pb.referrers_of(id) {
        let Some(def) = pb.entity_def(by) else {
            return Ok(false);
        };
        let mut args = pb.get_args(by)?;
        for (v, attr) in args.iter_mut().zip(def.attributes) {
            if !list_refs(v).contains(&id) {
                continue;
            }
            if let OwnedValue::List(items) = v {
                items.retain(|i| *i != OwnedValue::Ref(id));
                if !items.is_empty() {
                    continue;
                }
            }
            if !attr.optional {
                return Ok(false);
            }
            *v = OwnedValue::Null;
        }
        new.push((by, args));
    }
    for (by, args) in new {
        pb.set_args(by, args);
    }
    pb.delete(id);
    Ok(true)
}

/// A relationship is nothing by itself: without the list of one side, it can
/// go.
fn empty_link(pb: &mut PatchBuilder<'_>, id: EntityId, args: &[OwnedValue]) -> bool {
    let Some(def) = pb.entity_def(id) else {
        return false;
    };
    let empty = def.attributes.iter().zip(args).any(|(a, v)| {
        a.name.starts_with("Related")
            && !a.optional
            && aggregate(pb.schema, &a.ty).is_some_and(|l| l.lower > 0)
            && says_nothing(v)
    });
    let go = empty && pb.is_a(id, "IfcRelationship") && !pb.is_used(id);
    if go {
        pb.delete(id);
    }
    go
}

fn origin(
    pb: &mut PatchBuilder<'_>,
    id: EntityId,
    mut args: Vec<OwnedValue>,
) -> Result<Option<()>, EditError> {
    // An alignment is where its curve is, which the drafts wrote elsewhere.
    let along = ["IfcPositioningElement", "IfcLinearElement"];
    let Some(at) = pb.attr_idx(id, "ObjectPlacement") else {
        return Ok(None);
    };
    if args[at] != OwnedValue::Null || along.iter().any(|c| pb.is_a(id, c)) {
        return Ok(None);
    }
    let zero = OwnedValue::List(vec![OwnedValue::Real(0.0); 3]);
    let point = OwnedValue::Ref(pb.insert("IFCCARTESIANPOINT", vec![zero]));
    let axis = pb.build_args("IfcAxis2Placement3D", &[("Location", point)])?;
    let axis = OwnedValue::Ref(pb.insert("IFCAXIS2PLACEMENT3D", axis));
    let place = pb.build_args("IfcLocalPlacement", &[("RelativePlacement", axis)])?;
    args[at] = OwnedValue::Ref(pb.insert("IFCLOCALPLACEMENT", place));
    pb.set_args(id, args);
    Ok(Some(()))
}

fn space_link(pb: &mut PatchBuilder<'_>, id: EntityId) -> Result<bool, EditError> {
    // A site in a storey is something else that went wrong.
    if !pb.is_a(id, "IfcSpace") {
        return Ok(false);
    }
    let holder = pb.referrers_of(id).into_iter().find_map(|rel| {
        let at = (pb.is_a(rel, "IfcRelContainedInSpatialStructure"))
            .then(|| pb.attr_idx(rel, "RelatingStructure"))??;
        match pb.get_args(rel).ok()?.get(at) {
            Some(OwnedValue::Ref(place)) => Some(*place),
            _ => None,
        }
    });
    let parts = ["IfcBuildingStorey", "IfcBuilding", "IfcSite", "IfcSpace"];
    let Some(place) = holder.filter(|&p| parts.iter().any(|c| pb.is_a(p, c))) else {
        return Ok(false);
    };
    relocate_spatial(pb, id, place, RelocationKind::Aggregate, true)?;
    Ok(true)
}

// --------------------------------------------------------------------- shapes

const LAYER: &str = "IfcPresentationLayerAssignment";

fn layer(
    pb: &mut PatchBuilder<'_>,
    id: EntityId,
    mut args: Vec<OwnedValue>,
) -> Result<bool, EditError> {
    let Some(at) = pb.attr_idx(id, "AssignedItems") else {
        return Ok(false);
    };
    let (mut items, mut seen) = (Vec::new(), HashSet::new());
    for old in list_refs(&args[at]) {
        let its = match pb.is_a(old, "IfcRepresentation") {
            true => {
                let at = pb.attr_idx(old, "Items");
                let shape = pb.get_args(old)?;
                at.map_or(vec![], |i| list_refs(&shape[i]))
            }
            false => vec![old],
        };
        items.extend(its.into_iter().filter(|&i| seen.insert(i)));
    }
    // An item is on one layer at most.
    let fits = |&item: &EntityId| {
        ["IfcGeometricRepresentationItem", "IfcMappedItem"]
            .iter()
            .any(|c| pb.is_a(item, c))
            && (pb.referrers_of(item).iter()).all(|&r| r == id || !pb.is_a(r, LAYER))
    };
    if items.is_empty() || !items.iter().all(fits) {
        return Ok(false);
    }
    let new = OwnedValue::List(items.into_iter().map(OwnedValue::Ref).collect());
    if new == args[at] {
        return Ok(false);
    }
    args[at] = new;
    pb.set_args(id, args);
    Ok(true)
}

/// The first type that takes all the items, from the narrowest.
fn shape_type(pb: &mut PatchBuilder<'_>, id: EntityId, mut args: Vec<OwnedValue>) -> Option<()> {
    let old = pb.schema.name.eq_ignore_ascii_case("IFC2X3");
    let latest = pb.schema.entity_idx("IfcSegment").is_some();
    let types: [(&str, &[&str], bool); 15] = [
        ("Clipping", &["IfcBooleanClippingResult"], true),
        ("CSG", &["IfcBooleanResult"], true),
        ("CSG", &["IfcCsgSolid", "IfcCsgPrimitive3D"], !old),
        ("MappedRepresentation", &["IfcMappedItem"], true),
        ("Tessellation", &["IfcTessellatedItem"], !old),
        (
            "SweptSolid",
            &["IfcExtrudedAreaSolid", "IfcRevolvedAreaSolid"],
            true,
        ),
        (
            "AdvancedSweptSolid",
            &["IfcSurfaceCurveSweptAreaSolid", "IfcSweptDiskSolid"],
            true,
        ),
        (
            "AdvancedSweptSolid",
            &["IfcSweptAreaSolid", "IfcSweptDiskSolid"],
            !old,
        ),
        (
            "AdvancedSweptSolid",
            &["IfcSectionedSolidHorizontal"],
            latest,
        ),
        ("Brep", &["IfcFacetedBrep"], true),
        ("AdvancedBrep", &["IfcAdvancedBrep"], !old),
        (
            "SurfaceModel",
            &["IfcShellBasedSurfaceModel", "IfcFaceBasedSurfaceModel"],
            true,
        ),
        ("SolidModel", &["IfcSolidModel"], true),
        (
            "SurfaceOrSolidModel",
            &[
                "IfcTessellatedItem",
                "IfcShellBasedSurfaceModel",
                "IfcFaceBasedSurfaceModel",
                "IfcSolidModel",
            ],
            !old,
        ),
        ("Segment", &["IfcSegment"], latest),
    ];
    let items = list_refs(&args[pb.attr_idx(id, "Items")?]);
    let tapered = |i| {
        ["IfcExtrudedAreaSolidTapered", "IfcRevolvedAreaSolidTapered"]
            .iter()
            .any(|c| pb.is_a(i, c))
    };
    let (name, ..) = types.iter().find(|(name, classes, exists)| {
        *exists
            && (items.iter()).all(|&i| {
                classes.iter().any(|c| pb.is_a(i, c)) && !(*name == "SweptSolid" && tapered(i))
            })
    })?;
    let at = pb.attr_idx(id, "RepresentationType")?;
    if items.is_empty() || owned_str(&args[at]).is_none_or(|t| t.eq_ignore_ascii_case(name)) {
        return None;
    }
    args[at] = OwnedValue::String((*name).to_owned());
    pb.set_args(id, args);
    Some(())
}

fn trimmed_edges(model: &IfcModel, face: EntityId) -> Vec<EntityId> {
    let mut seen = HashSet::new();
    let Some(face) = model.entity(face) else {
        return Vec::new();
    };
    (face.get_entities("Bounds").iter())
        .filter_map(|b| b.get_entity("Bound"))
        .flat_map(|l| l.get_entities("EdgeList"))
        .filter_map(|o| o.get_entity("EdgeElement"))
        .filter(|e| {
            (e.get_entity("EdgeGeometry")).is_some_and(|c| {
                !["IfcLine", "IfcConic", "IfcPolyline", "IfcBSplineCurve"]
                    .iter()
                    .any(|k| c.is_a(k))
            })
        })
        .map(|e| e.id())
        .filter(|id| seen.insert(*id))
        .collect()
}

/// The vertices already say where the edge starts and ends.
fn trim(
    pb: &mut PatchBuilder<'_>,
    edge: EntityId,
    mut args: Vec<OwnedValue>,
) -> Result<Option<()>, EditError> {
    let (Some(at), Some(sense)) = (
        pb.attr_idx(edge, "EdgeGeometry"),
        pb.attr_idx(edge, "SameSense"),
    ) else {
        return Ok(None);
    };
    let OwnedValue::Ref(curve) = args[at] else {
        return Ok(None);
    };
    if !pb.is_a(curve, "IfcTrimmedCurve") {
        return Ok(None);
    }
    let trimmed = pb.get_args(curve)?;
    let get = |name| pb.attr_idx(curve, name).and_then(|i| trimmed.get(i));
    let (Some(OwnedValue::Ref(basis)), Some(OwnedValue::Enum(along)), OwnedValue::Enum(same)) =
        (get("BasisCurve"), get("SenseAgreement"), &args[sense])
    else {
        return Ok(None);
    };
    let whole = ["IfcLine", "IfcConic"].iter().any(|c| pb.is_a(*basis, c));
    if !whole {
        return Ok(None);
    }
    let same = if along == same { "T" } else { "F" };
    args[at] = OwnedValue::Ref(*basis);
    args[sense] = text(same);
    pb.set_args(edge, args);
    release(pb, curve);
    Ok(Some(()))
}

// ------------------------------------------------------------------- repeated

/// Same class and same content, all the way down.
pub(crate) fn same(pb: &PatchBuilder<'_>, a: EntityId, b: EntityId, depth: u8) -> bool {
    const DEEP: u8 = 12;
    fn equal(pb: &PatchBuilder<'_>, a: &OwnedValue, b: &OwnedValue, depth: u8) -> bool {
        match (a, b) {
            (OwnedValue::Ref(a), OwnedValue::Ref(b)) => same(pb, *a, *b, depth + 1),
            (OwnedValue::List(a), OwnedValue::List(b)) => {
                a.len() == b.len() && a.iter().zip(b).all(|(a, b)| equal(pb, a, b, depth))
            }
            (OwnedValue::Typed(n, a), OwnedValue::Typed(m, b)) => {
                n.eq_ignore_ascii_case(m) && equal(pb, a, b, depth)
            }
            (a, b) => a == b,
        }
    }
    if a == b {
        return true;
    }
    let (Ok(x), Ok(y)) = (pb.get_args(a), pb.get_args(b)) else {
        return false;
    };
    depth < DEEP
        && pb.class_name(a).map(str::to_ascii_uppercase)
            == pb.class_name(b).map(str::to_ascii_uppercase)
        && x.len() == y.len()
        && x.iter().zip(&y).all(|(a, b)| equal(pb, a, b, depth))
}

/// Attribute with the properties or quantities of `id`.
pub(crate) fn contents(pb: &PatchBuilder<'_>, id: EntityId) -> Option<usize> {
    ["HasProperties", "Quantities", "HasQuantities"]
        .iter()
        .find_map(|a| pb.attr_idx(id, a))
}

pub(crate) fn name_of(pb: &PatchBuilder<'_>, id: EntityId) -> Option<String> {
    let args = pb.get_args(id).ok()?;
    owned_str(&args[pb.attr_idx(id, "Name")?]).map(str::to_owned)
}

/// A property with a name and nothing else.
pub(crate) fn is_blank(pb: &PatchBuilder<'_>, id: EntityId) -> bool {
    pb.is_a(id, "IfcPropertySingleValue")
        && (pb.get_args(id)).is_ok_and(|args| args.iter().skip(1).all(says_nothing))
}

/// `all` without the copies, nor the blank ones when another one says
/// something. `None`: the same name says different things.
fn without_copies(pb: &PatchBuilder<'_>, all: &[EntityId]) -> Option<Vec<EntityId>> {
    let mut kept: Vec<EntityId> = Vec::new();
    let mut at = HashMap::new();
    for &p in all {
        let k = *at.entry(name_of(pb, p)).or_insert(kept.len());
        match kept.get(k) {
            None => kept.push(p),
            Some(&old) if same(pb, old, p, 0) || is_blank(pb, p) => {}
            Some(&old) if is_blank(pb, old) => kept[k] = p,
            Some(_) => return None,
        }
    }
    Some(kept)
}

/// Whether `set` has exactly what is in `whole`.
pub(crate) fn covers(pb: &PatchBuilder<'_>, set: &[EntityId], whole: &[EntityId]) -> bool {
    let named: HashMap<_, _> = set.iter().map(|&p| (name_of(pb, p), p)).collect();
    set.len() == whole.len()
        && (whole.iter())
            .all(|&p| (named.get(&name_of(pb, p))).is_some_and(|&own| same(pb, own, p, 0)))
}

pub(crate) fn refs(ids: Vec<EntityId>) -> OwnedValue {
    OwnedValue::List(ids.into_iter().map(OwnedValue::Ref).collect())
}

fn repeated_properties(
    pb: &mut PatchBuilder<'_>,
    id: EntityId,
    mut args: Vec<OwnedValue>,
) -> Result<bool, EditError> {
    let Some(at) = contents(pb, id) else {
        return Ok(false);
    };
    let all = list_refs(&args[at]);
    let Some(kept) = without_copies(pb, &all).filter(|k| k.len() < all.len()) else {
        return Ok(false);
    };
    args[at] = refs(kept);
    pb.set_args(id, args);
    for p in all {
        release(pb, p);
    }
    Ok(true)
}

/// Who has a property set: objects by relationships, types by their list.
/// `None`: something else refers to it.
pub(crate) fn holders(pb: &PatchBuilder<'_>, set: EntityId) -> Option<HashSet<EntityId>> {
    let mut out = HashSet::new();
    for by in pb.referrers_of(set) {
        if pb.is_a(by, "IfcRelDefinesByProperties") {
            let args = pb.get_args(by).ok()?;
            out.extend(list_refs(&args[pb.attr_idx(by, "RelatedObjects")?]));
        } else if pb.is_a(by, "IfcTypeObject") {
            out.insert(by);
        } else {
            return None;
        }
    }
    Some(out)
}

/// Property sets of an object or type, in the order of the file. A set that is
/// linked twice comes twice.
pub(crate) fn sets_of(pb: &PatchBuilder<'_>, id: EntityId) -> Option<Vec<EntityId>> {
    if let Some(at) = pb.attr_idx(id, "HasPropertySets") {
        return Some(list_refs(&pb.get_args(id).ok()?[at]));
    }
    let mut out = Vec::new();
    for rel in pb.referrers_of(id) {
        if pb.is_a(rel, "IfcRelDefinesByProperties") {
            let args = pb.get_args(rel).ok()?;
            // Several sets at once (IFC4) or something that is not one.
            match args[pb.attr_idx(rel, "RelatingPropertyDefinition")?] {
                OwnedValue::Ref(set) => out.push(set),
                _ => return None,
            }
        }
    }
    Some(out)
}

/// Takes `set` away from `id` in all links but the first `keep`.
pub(crate) fn unlink(
    pb: &mut PatchBuilder<'_>,
    id: EntityId,
    set: EntityId,
    mut keep: usize,
) -> Result<(), EditError> {
    if let Some(at) = pb.attr_idx(id, "HasPropertySets") {
        let mut args = pb.get_args(id)?;
        let mut left = list_refs(&args[at]);
        left.retain(|&s| {
            let stays = s != set || keep > 0;
            keep = keep.saturating_sub(usize::from(s == set));
            stays
        });
        args[at] = refs(left);
        pb.set_args(id, args);
        return Ok(());
    }
    for rel in pb.referrers_of(set) {
        let Some(at) = pb.attr_idx(rel, "RelatedObjects") else {
            continue;
        };
        let mut args = pb.get_args(rel)?;
        let mut objects = list_refs(&args[at]);
        if !pb.is_a(rel, "IfcRelDefinesByProperties") || !objects.contains(&id) {
            continue;
        }
        if keep > 0 {
            keep -= 1;
            continue;
        }
        objects.retain(|&o| o != id);
        if objects.is_empty() {
            pb.delete(rel);
        } else {
            args[at] = refs(objects);
            pb.set_args(rel, args);
        }
    }
    Ok(())
}

/// Everything in `args` other than the identity and the properties.
fn head(pb: &PatchBuilder<'_>, set: EntityId) -> Option<Vec<OwnedValue>> {
    let mut args = pb.get_args(set).ok()?;
    let own = [
        contents(pb, set),
        pb.attr_idx(set, "GlobalId"),
        pb.attr_idx(set, "OwnerHistory"),
    ];
    for i in own.into_iter().flatten() {
        args[i] = OwnedValue::Null;
    }
    Some(args)
}

/// Joins the property sets with the same name when no property has two values.
/// All or nothing: with one conflict, the finding would stay.
fn repeated_sets(pb: &mut PatchBuilder<'_>, id: EntityId) -> Result<bool, EditError> {
    let Some(sets) = sets_of(pb, id) else {
        return Ok(false);
    };
    let mut groups: Vec<(Option<String>, Vec<EntityId>)> = Vec::new();
    for set in sets {
        let name = name_of(pb, set);
        match groups.iter_mut().find(|(n, _)| *n == name) {
            Some((_, all)) => all.push(set),
            None => groups.push((name, vec![set])),
        }
    }
    groups.retain(|(_, all)| all.len() > 1);

    // First, only what is going to be done.
    struct Join {
        into: EntityId,
        with: Vec<EntityId>,
        properties: Vec<EntityId>,
        grows: bool,
    }
    let mut joins = Vec::new();
    for (_, all) in &groups {
        let mut different: Vec<EntityId> = Vec::new();
        for &s in all {
            if !different.contains(&s) {
                different.push(s);
            }
        }
        let mut properties = Vec::new();
        for &s in &different {
            let (Some(at), true) = (contents(pb, s), pb.class_name(s) == pb.class_name(all[0]))
            else {
                return Ok(false);
            };
            if head(pb, s) != head(pb, all[0]) {
                return Ok(false);
            }
            properties.push(list_refs(&pb.get_args(s)?[at]));
        }
        let Some(union) = without_copies(pb, &properties.concat()) else {
            return Ok(false);
        };
        // The one that has it all stays; if none has, one that can grow without
        // giving anything to whoever does not have the others.
        let whole = (0..different.len()).find(|&i| covers(pb, &properties[i], &union));
        let mut into = whole.map(|i| (different[i], false));
        if into.is_none() {
            let who: Option<Vec<_>> = different.iter().map(|&s| holders(pb, s)).collect();
            let Some(who) = who else {
                return Ok(false);
            };
            into = (0..different.len())
                .find(|&i| who.iter().all(|w| who[i].is_subset(w)))
                .map(|i| (different[i], true));
        }
        let Some((into, grows)) = into else {
            return Ok(false);
        };
        joins.push(Join {
            into,
            with: different,
            properties: union,
            grows,
        });
    }
    let any = !joins.is_empty();
    for join in joins {
        if join.grows {
            let mut args = pb.get_args(join.into)?;
            if let Some(at) = contents(pb, join.into) {
                args[at] = refs(join.properties);
                pb.set_args(join.into, args);
            }
        }
        for set in join.with {
            unlink(pb, id, set, usize::from(set == join.into))?;
            if set != join.into && !pb.is_used(set) {
                let properties =
                    contents(pb, set).map(|at| pb.get_args(set).map(|a| a[at].clone()));
                pb.delete(set);
                if let Some(properties) = properties {
                    release_all(pb, &properties?);
                }
            }
        }
    }
    Ok(any)
}
