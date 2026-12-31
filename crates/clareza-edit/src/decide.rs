//! What only a person can decide: the file says two things, or a value that its
//! type does not accept. A [`Decision`] is the answer, and nothing is lost
//! without showing up in [`Decided`].

use std::collections::{BTreeMap, HashMap, HashSet};

use clareza_model::{EntityId, IfcModel, unit_symbol};
use clareza_schema::AttrType;
use clareza_step::OwnedValue;

use crate::EditError;
use crate::context::{PatchBuilder, list_refs, owned_str};
use crate::guid::new_ifc_guid;
use crate::material::{detach_entity_from_mat_rel, occurrence_material_rels};
use crate::rewrite::{
    changes, contents, covers, holders, is_blank, name_of, refs, release_all, same, sets_of, unlink,
};

/// What there is more than one of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Twice {
    /// Properties in a set, or property sets in an object, with the same name.
    Property,
    /// Materials of an element.
    Material,
    /// Units for the same measure.
    Unit,
}

/// Which one stays, in the order of the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Keep {
    First,
    Last,
    /// All of them, with different names. Only for [`Twice::Property`].
    All,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Decision {
    /// The number stays, in a type of measure that accepts it.
    Number,
    /// The value goes away.
    Blank,
    Keep(Twice, Keep),
}

/// What came of a name with more than one answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Kept {
    /// Property or kind of unit. Empty: there is only one thing it can be.
    pub name: String,
    /// The value that stays or, in `renamed`, the new name.
    pub kept: String,
    pub out: Vec<String>,
    pub renamed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decided {
    pub entity: EntityId,
    /// Attribute, before and after.
    pub attributes: Vec<(&'static str, String, String)>,
    pub kept: Vec<Kept>,
}

/// Whether `decision` works for `id`.
pub fn can_decide(model: &IfcModel, decision: Decision, id: EntityId) -> bool {
    decide(&mut PatchBuilder::new(model), decision, &[id]).is_ok_and(|d| !d.is_empty())
}

/// What changes in those of `ids` for which `decision` works.
pub fn plan_decision(
    model: &IfcModel,
    decision: Decision,
    ids: &[EntityId],
) -> Result<Vec<Decided>, EditError> {
    decide(&mut PatchBuilder::new(model), decision, ids)
}

pub(crate) fn decide(
    pb: &mut PatchBuilder<'_>,
    decision: Decision,
    ids: &[EntityId],
) -> Result<Vec<Decided>, EditError> {
    let mut out = Vec::new();
    let mut add = |entity, kept: Vec<Kept>| {
        if !kept.is_empty() {
            out.push(Decided {
                entity,
                attributes: Vec::new(),
                kept,
            });
        }
    };
    match decision {
        Decision::Number | Decision::Blank => {
            for &id in ids {
                if measure(pb, id, decision == Decision::Number)? {
                    let attributes = changes(pb, id).attributes;
                    out.push(Decided {
                        entity: id,
                        attributes,
                        kept: Vec::new(),
                    });
                }
            }
        }
        Decision::Keep(Twice::Property, keep) => {
            let (objects, sets): (Vec<_>, Vec<_>) =
                (ids.iter().copied()).partition(|&id| pb.is_a(id, "IfcObjectDefinition"));
            let mut copies = HashMap::new();
            for id in sets {
                let kept = properties(pb, id, keep, &mut copies)?;
                add(id, kept);
            }
            for (id, kept) in property_sets(pb, &objects, keep)? {
                add(id, kept);
            }
        }
        Decision::Keep(_, Keep::All) => {}
        Decision::Keep(Twice::Material, keep) => {
            for &id in ids {
                let kept = material(pb, id, keep)?;
                add(id, kept);
            }
        }
        Decision::Keep(Twice::Unit, keep) => {
            for &id in ids {
                let kept = units(pb, id, keep)?;
                add(id, kept);
            }
        }
    }
    Ok(out)
}

// ------------------------------------------------------------------- measures

/// The common type of a measure that does not accept every number, and whether
/// it accepts `v`.
fn limited(ty: &str, v: f64) -> Option<(&'static str, bool)> {
    Some(match ty.to_ascii_uppercase().as_str() {
        "IFCPOSITIVELENGTHMEASURE" => ("IFCLENGTHMEASURE", v > 0.0),
        "IFCNONNEGATIVELENGTHMEASURE" => ("IFCLENGTHMEASURE", v >= 0.0),
        "IFCPOSITIVERATIOMEASURE" => ("IFCRATIOMEASURE", v > 0.0),
        "IFCNORMALISEDRATIOMEASURE" => ("IFCRATIOMEASURE", (0.0..=1.0).contains(&v)),
        "IFCPOSITIVEPLANEANGLEMEASURE" => ("IFCPLANEANGLEMEASURE", v > 0.0),
        _ => return None,
    })
}

/// Whether a rule of [`limited`] is the one of this type.
pub fn is_limited_measure(ty: &str) -> bool {
    limited(ty, 1.0).is_some()
}

fn as_number(v: &OwnedValue) -> Option<f64> {
    match v {
        OwnedValue::Real(r) => Some(*r),
        OwnedValue::Integer(i) => Some(*i as f64),
        _ => None,
    }
}

/// The type of `v` when the number does not fit in it.
fn refused<'a>(v: &'a OwnedValue, declared: Option<&'a str>) -> Option<&'a str> {
    let (ty, number) = match v {
        OwnedValue::Typed(ty, inner) => (ty.as_str(), as_number(inner)?),
        v => (declared?, as_number(v)?),
    };
    limited(ty, number).filter(|(_, ok)| !ok).map(|_| ty)
}

/// Of a door or window: one makes no sense without the other, and the standard
/// asks for both or none.
const TOGETHER: [[&str; 2]; 4] = [
    ["LiningDepth", "LiningThickness"],
    ["ThresholdDepth", "ThresholdThickness"],
    ["TransomOffset", "TransomThickness"],
    ["CasingDepth", "CasingThickness"],
];

fn measure(pb: &mut PatchBuilder<'_>, id: EntityId, number: bool) -> Result<bool, EditError> {
    let Some(def) = pb.entity_def(id) else {
        return Ok(false);
    };
    let mut args = pb.get_args(id)?;
    let old = args.clone();
    if number {
        // Only a property says the type of its value. All the values of a
        // property are of the same type.
        if !pb.is_a(id, "IfcProperty") {
            return Ok(false);
        }
        let mut wrong = HashSet::new();
        for v in &args {
            let each = match v {
                OwnedValue::List(items) => &items[..],
                v => std::slice::from_ref(v),
            };
            wrong.extend(
                each.iter()
                    .filter_map(|v| refused(v, None))
                    .map(str::to_owned),
            );
        }
        let fit = |v: &mut OwnedValue| {
            if let OwnedValue::Typed(ty, _) = v
                && wrong.contains(ty)
                && let Some((common, _)) = limited(ty, 1.0)
            {
                *ty = common.into();
            }
        };
        for v in &mut args {
            match v {
                OwnedValue::List(items) => items.iter_mut().for_each(fit),
                v => fit(v),
            }
        }
    } else {
        for (v, attr) in args.iter_mut().zip(def.attributes) {
            let declared = match attr.ty {
                AttrType::Type(t) => Some(pb.schema.type_def(t).name),
                _ => None,
            };
            let wrong = match &*v {
                // Only a list with nothing good in it goes away.
                OwnedValue::List(all) => {
                    !all.is_empty() && all.iter().all(|v| refused(v, None).is_some())
                }
                v => refused(v, declared).is_some(),
            };
            if attr.optional && wrong {
                *v = OwnedValue::Null;
            }
        }
        for pair in TOGETHER {
            let at = pair.map(|name| pb.attr_idx(id, name));
            if let [Some(a), Some(b)] = at
                && (args[a] != old[a] || args[b] != old[b])
            {
                args[a] = OwnedValue::Null;
                args[b] = OwnedValue::Null;
            }
        }
    }
    let changed = args != old;
    if changed {
        pb.set_args(id, args);
    }
    Ok(changed)
}

// ----------------------------------------------------------------- properties

/// What a property, quantity, material or unit says, for a line.
fn value_text(pb: &PatchBuilder<'_>, id: EntityId) -> String {
    const LONG: usize = 60;
    let args = pb.get_args(id).unwrap_or_default();
    let at = |name: &str| pb.attr_idx(id, name).and_then(|i| args.get(i));
    let value = at("NominalValue").or_else(|| {
        // The value of a quantity comes after the name, description and unit.
        (pb.is_a(id, "IfcPhysicalSimpleQuantity")
            .then(|| args.get(3)))
        .flatten()
    });
    let mut text = match value {
        Some(v) => plain(v),
        None => {
            let mut all = String::new();
            OwnedValue::List(args).format_step(&mut all);
            format!("{}{all}", pb.entity_def(id).map_or("", |d| d.name))
        }
    };
    if text.trim().is_empty() {
        text = "—".into();
    }
    cut(text, LONG)
}

fn cut(text: String, long: usize) -> String {
    match text.char_indices().nth(long) {
        Some((at, _)) => format!("{}…", &text[..at]),
        None => text,
    }
}

fn plain(v: &OwnedValue) -> String {
    match v {
        OwnedValue::Typed(_, inner) => plain(inner),
        OwnedValue::String(s) => s.clone(),
        OwnedValue::Null => String::new(),
        v => {
            let mut out = String::new();
            v.format_step(&mut out);
            out
        }
    }
}

/// The first free name after `base`: `Fire (2)`.
fn free_name(base: &str, used: &mut HashSet<String>) -> String {
    let name = (2..)
        .map(|n| format!("{base} ({n})").trim().to_owned())
        .find(|n| !used.contains(n))
        .unwrap_or_default();
    used.insert(name.clone());
    name
}

/// The same name, in the order of the file.
fn by_name(pb: &PatchBuilder<'_>, all: &[EntityId]) -> Vec<(Option<String>, Vec<EntityId>)> {
    let mut out: Vec<(Option<String>, Vec<EntityId>)> = Vec::new();
    let mut at = HashMap::new();
    for &id in all {
        let name = name_of(pb, id);
        let k = *at.entry(name.clone()).or_insert_with(|| {
            out.push((name, Vec::new()));
            out.len() - 1
        });
        out[k].1.push(id);
    }
    out
}

/// Whether every one can be read: one with fields missing or left over has to
/// be solved first, or what leaves would not show.
fn readable(pb: &PatchBuilder<'_>, all: &[EntityId]) -> bool {
    all.iter().all(|&p| pb.get_args(p).is_ok())
}

/// Without the copies, nor the blank ones when another one says something.
fn different(pb: &PatchBuilder<'_>, all: &[EntityId]) -> Vec<EntityId> {
    let mut out: Vec<EntityId> = Vec::new();
    for &p in all {
        if !out.iter().any(|&k| same(pb, k, p, 0)) {
            out.push(p);
        }
    }
    if out.iter().any(|&p| !is_blank(pb, p)) {
        out.retain(|&p| !is_blank(pb, p));
    }
    out
}

/// Which of the different ones stays, and the line about it.
fn pick(pb: &PatchBuilder<'_>, name: &str, all: &[EntityId], keep: Keep) -> (EntityId, Kept) {
    let at = match keep {
        Keep::Last => all.len() - 1,
        _ => 0,
    };
    let out = (all.iter().enumerate()).filter(|(i, _)| *i != at);
    let line = Kept {
        name: name.to_owned(),
        kept: value_text(pb, all[at]),
        out: out.map(|(_, &p)| value_text(pb, p)).collect(),
        renamed: false,
    };
    (all[at], line)
}

fn renamed(from: &str, to: &str) -> Kept {
    Kept {
        name: from.to_owned(),
        kept: to.to_owned(),
        out: Vec::new(),
        renamed: true,
    }
}

type Copies = HashMap<(EntityId, String), EntityId>;

/// `id` with another name. What other sets also use gets a copy.
fn with_name(
    pb: &mut PatchBuilder<'_>,
    id: EntityId,
    name: &str,
    own: bool,
    copies: &mut Copies,
) -> Result<EntityId, EditError> {
    let key = (id, name.to_owned());
    if let Some(&copy) = copies.get(&key) {
        return Ok(copy);
    }
    let mut args = pb.get_args(id)?;
    if let Some(at) = pb.attr_idx(id, "Name") {
        args[at] = OwnedValue::String(name.to_owned());
    }
    if own {
        pb.set_args(id, args);
        return Ok(id);
    }
    let class = pb.class_name(id).unwrap_or_default().to_owned();
    let copy = pb.insert(&class, args);
    copies.insert(key, copy);
    Ok(copy)
}

/// Properties of the set, quantity set or complex property `id`.
fn properties(
    pb: &mut PatchBuilder<'_>,
    id: EntityId,
    keep: Keep,
    copies: &mut Copies,
) -> Result<Vec<Kept>, EditError> {
    let mut args = pb.get_args(id)?;
    let Some(at) = contents(pb, id) else {
        return Ok(Vec::new());
    };
    let all = list_refs(&args[at]);
    if !readable(pb, &all) {
        return Ok(Vec::new());
    }
    let groups = by_name(pb, &all);
    let mut used: HashSet<String> = groups.iter().filter_map(|(n, _)| n.clone()).collect();
    let (mut new, mut lines) = (Vec::new(), Vec::new());
    for (name, group) in &groups {
        let name = name.as_deref().unwrap_or_default();
        let real = different(pb, group);
        if real.len() < 2 {
            new.extend(real);
        } else if keep == Keep::All {
            new.push(real[0]);
            for &p in &real[1..] {
                let to = free_name(name, &mut used);
                let own = pb.referrers_of(p) == [id];
                new.push(with_name(pb, p, &to, own, copies)?);
                lines.push(renamed(name, &to));
            }
        } else {
            let (stays, line) = pick(pb, name, &real, keep);
            new.push(stays);
            lines.push(line);
        }
    }
    if lines.is_empty() {
        return Ok(lines);
    }
    args[at] = refs(new);
    pb.set_args(id, args);
    release_all(pb, &refs(all));
    Ok(lines)
}

// -------------------------------------------------------------- property sets

/// Objects with the same sets go together: what is made for one is for all.
fn property_sets(
    pb: &mut PatchBuilder<'_>,
    objects: &[EntityId],
    keep: Keep,
) -> Result<Vec<(EntityId, Vec<Kept>)>, EditError> {
    let mut jobs: BTreeMap<Vec<EntityId>, Vec<EntityId>> = BTreeMap::new();
    let mut lines: BTreeMap<EntityId, Vec<Kept>> = BTreeMap::new();
    for &id in objects {
        let mut groups = by_name(pb, &sets_of(pb, id).unwrap_or_default());
        groups.retain(|(_, all)| all.len() > 1);
        let mut conflict = false;
        let mut sound = true;
        for (_, all) in &mut groups {
            let mut seen = HashSet::new();
            all.retain(|s| seen.insert(*s));
            let same_class = all
                .iter()
                .all(|&s| pb.class_name(s) == pb.class_name(all[0]));
            sound &= same_class && all.iter().all(|&s| contents(pb, s).is_some());
            let properties = all.iter().flat_map(|&s| inside(pb, s)).collect::<Vec<_>>();
            sound &= readable(pb, &properties);
            conflict |= (by_name(pb, &properties).iter()).any(|(_, p)| different(pb, p).len() > 1);
        }
        if sound && conflict {
            for (_, all) in groups {
                jobs.entry(all).or_default().push(id);
            }
        }
    }
    for (sets, who) in jobs {
        let made = match keep {
            Keep::All => name_apart(pb, &sets, &who)?,
            _ => merge(pb, &sets, &who, keep)?,
        };
        for id in who {
            lines.entry(id).or_default().extend(made.iter().cloned());
        }
    }
    Ok(lines.into_iter().collect())
}

fn inside(pb: &PatchBuilder<'_>, set: EntityId) -> Vec<EntityId> {
    let list = contents(pb, set).and_then(|at| pb.get_args(set).ok()?.into_iter().nth(at));
    list.map_or(vec![], |v| list_refs(&v))
}

/// Only those in `who` have the set.
fn is_only_of(pb: &PatchBuilder<'_>, set: EntityId, who: &[EntityId]) -> bool {
    holders(pb, set).is_some_and(|h| h.iter().all(|o| who.contains(o)))
}

/// The set takes a `GlobalId` of its own and goes to `who`.
fn give_copy(
    pb: &mut PatchBuilder<'_>,
    set: EntityId,
    who: &[EntityId],
    change: impl Fn(&PatchBuilder<'_>, &mut Vec<OwnedValue>),
) -> Result<EntityId, EditError> {
    let mut args = pb.get_args(set)?;
    if let Some(at) = pb.attr_idx(set, "GlobalId") {
        args[at] = OwnedValue::String(new_ifc_guid());
    }
    change(pb, &mut args);
    let class = pb.class_name(set).unwrap_or_default().to_owned();
    let copy = pb.insert(&class, args);
    let mut objects = Vec::new();
    for &id in who {
        let Some(at) = pb.attr_idx(id, "HasPropertySets") else {
            objects.push(id);
            continue;
        };
        let mut args = pb.get_args(id)?;
        let mut sets = list_refs(&args[at]);
        sets.push(copy);
        args[at] = refs(sets);
        pb.set_args(id, args);
    }
    if !objects.is_empty() {
        let fields = [
            ("GlobalId", OwnedValue::String(new_ifc_guid())),
            ("OwnerHistory", pb.owner_history()),
            ("RelatedObjects", refs(objects)),
            ("RelatingPropertyDefinition", OwnedValue::Ref(copy)),
        ];
        let rel = pb.build_args("IfcRelDefinesByProperties", &fields)?;
        pb.insert("IFCRELDEFINESBYPROPERTIES", rel);
    }
    Ok(copy)
}

/// Takes away from `who` all of `sets` but `stays`, which is linked once.
fn leave_only(
    pb: &mut PatchBuilder<'_>,
    sets: &[EntityId],
    who: &[EntityId],
    stays: Option<EntityId>,
) -> Result<(), EditError> {
    for &set in sets {
        for &id in who {
            unlink(pb, id, set, usize::from(Some(set) == stays))?;
        }
        if Some(set) != stays && !pb.is_used(set) {
            let properties = inside(pb, set);
            pb.delete(set);
            release_all(pb, &refs(properties));
        }
    }
    Ok(())
}

/// One set with everything: only the properties with two values lose one.
fn merge(
    pb: &mut PatchBuilder<'_>,
    sets: &[EntityId],
    who: &[EntityId],
    keep: Keep,
) -> Result<Vec<Kept>, EditError> {
    let all: Vec<EntityId> = sets.iter().flat_map(|&s| inside(pb, s)).collect();
    let (mut whole, mut lines) = (Vec::new(), Vec::new());
    for (name, group) in by_name(pb, &all) {
        let real = different(pb, &group);
        if real.len() < 2 {
            whole.extend(real);
            continue;
        }
        let (stays, line) = pick(pb, name.as_deref().unwrap_or_default(), &real, keep);
        whole.push(stays);
        lines.push(line);
    }
    let ready = (sets.iter().copied()).find(|&s| covers(pb, &inside(pb, s), &whole));
    let own = (sets.iter().copied()).find(|&s| is_only_of(pb, s, who));
    let write = |pb: &PatchBuilder<'_>, args: &mut Vec<OwnedValue>| {
        if let Some(at) = contents(pb, sets[0]) {
            args[at] = refs(whole.clone());
        }
    };
    let stays = match (ready, own) {
        (Some(s), _) => Some(s),
        (None, Some(s)) => {
            let mut args = pb.get_args(s)?;
            write(pb, &mut args);
            pb.set_args(s, args);
            Some(s)
        }
        (None, None) => {
            give_copy(pb, sets[0], who, write)?;
            None
        }
    };
    leave_only(pb, sets, who, stays)?;
    release_all(pb, &refs(all));
    if lines.is_empty() {
        // Joined without a choice: the set is worth a line all the same.
        let name = name_of(pb, sets[0]).unwrap_or_default();
        lines.push(renamed(&name, &name));
    }
    Ok(lines)
}

/// All the sets stay, each one with its name.
fn name_apart(
    pb: &mut PatchBuilder<'_>,
    sets: &[EntityId],
    who: &[EntityId],
) -> Result<Vec<Kept>, EditError> {
    let mut used: HashSet<String> = (who.iter())
        .flat_map(|&id| sets_of(pb, id).unwrap_or_default())
        .filter_map(|s| name_of(pb, s))
        .collect();
    let mut lines = Vec::new();
    for &id in who {
        unlink(pb, id, sets[0], 1)?;
    }
    for &set in &sets[1..] {
        let name = name_of(pb, set).unwrap_or_default();
        let to = free_name(&name, &mut used);
        let rename = |pb: &PatchBuilder<'_>, args: &mut Vec<OwnedValue>| {
            if let Some(at) = pb.attr_idx(set, "Name") {
                args[at] = OwnedValue::String(to.clone());
            }
        };
        if is_only_of(pb, set, who) {
            let mut args = pb.get_args(set)?;
            rename(pb, &mut args);
            pb.set_args(set, args);
            for &id in who {
                unlink(pb, id, set, 1)?;
            }
        } else {
            give_copy(pb, set, who, rename)?;
            leave_only(pb, &[set], who, None)?;
        }
        lines.push(renamed(&name, &to));
    }
    Ok(lines)
}

// -------------------------------------------------------- materials and units

/// What a material or a unit is made of. With nothing that uses it, it is left
/// over data.
const PARTS: [&str; 15] = [
    "IfcMaterial",
    "IfcMaterialLayerSetUsage",
    "IfcMaterialLayerSet",
    "IfcMaterialLayer",
    "IfcMaterialProfileSetUsage",
    "IfcMaterialProfileSet",
    "IfcMaterialProfile",
    "IfcMaterialConstituentSet",
    "IfcMaterialConstituent",
    "IfcMaterialList",
    "IfcNamedUnit",
    "IfcDerivedUnit",
    "IfcDerivedUnitElement",
    "IfcMeasureWithUnit",
    "IfcDimensionalExponents",
];

/// Removes `id` and what only it used.
fn release_parts(pb: &mut PatchBuilder<'_>, id: EntityId) {
    let mut left = vec![id];
    while let Some(id) = left.pop() {
        if !PARTS.iter().any(|c| pb.is_a(id, c)) || pb.is_used(id) {
            continue;
        }
        let args = pb.get_args(id).unwrap_or_default();
        pb.delete(id);
        for v in &args {
            match v {
                OwnedValue::Ref(part) => left.push(*part),
                v => left.extend(list_refs(v)),
            }
        }
    }
}

/// Names of the materials in a set of layers, profiles or constituents.
fn material_text(pb: &PatchBuilder<'_>, id: EntityId) -> String {
    const LONG: usize = 80;
    let (mut names, mut left, mut seen) = (Vec::new(), vec![id], HashSet::new());
    while let Some(id) = left.pop() {
        if !seen.insert(id) {
            continue;
        }
        if pb.is_a(id, "IfcMaterial") {
            names.push(name_of(pb, id).unwrap_or_else(|| format!("#{id}")));
            continue;
        }
        let args = pb.get_args(id).unwrap_or_default();
        for v in args.iter().rev() {
            match v {
                OwnedValue::Ref(part) => left.push(*part),
                v => left.extend(list_refs(v).into_iter().rev()),
            }
        }
    }
    let class = pb.entity_def(id).map_or("", |d| d.name);
    match class {
        "IfcMaterial" => cut(names.concat(), LONG),
        _ => cut(format!("{class}: {}", names.join(" + ")), LONG),
    }
}

fn material(pb: &mut PatchBuilder<'_>, id: EntityId, keep: Keep) -> Result<Vec<Kept>, EditError> {
    let rels = occurrence_material_rels(pb, id);
    if rels.len() < 2 {
        return Ok(Vec::new());
    }
    let at = if keep == Keep::Last {
        rels.len() - 1
    } else {
        0
    };
    let line = Kept {
        name: String::new(),
        kept: material_text(pb, rels[at].1),
        out: (rels.iter().enumerate())
            .filter(|(i, _)| *i != at)
            .map(|(_, (_, m))| material_text(pb, *m))
            .collect(),
        renamed: false,
    };
    for (i, (rel, material)) in rels.into_iter().enumerate() {
        if i != at {
            detach_entity_from_mat_rel(pb, rel, id)?;
            release_parts(pb, material);
        }
    }
    Ok(vec![line])
}

/// What a unit measures. Named and derived units are counted apart, and there
/// is a single currency.
fn measures(pb: &PatchBuilder<'_>, unit: EntityId) -> Option<(bool, String)> {
    if pb.is_a(unit, "IfcMonetaryUnit") {
        return Some((false, "IfcMonetaryUnit".into()));
    }
    let args = pb.get_args(unit).ok()?;
    match args.get(pb.attr_idx(unit, "UnitType")?)? {
        OwnedValue::Enum(kind) if kind != "USERDEFINED" => {
            Some((pb.is_a(unit, "IfcDerivedUnit"), kind.clone()))
        }
        _ => None,
    }
}

fn units(pb: &mut PatchBuilder<'_>, id: EntityId, keep: Keep) -> Result<Vec<Kept>, EditError> {
    let mut args = pb.get_args(id)?;
    let Some(at) = pb.attr_idx(id, "Units") else {
        return Ok(Vec::new());
    };
    let all = list_refs(&args[at]);
    let mut kinds: BTreeMap<(bool, String), Vec<EntityId>> = BTreeMap::new();
    for &unit in &all {
        if let Some(kind) = measures(pb, unit) {
            kinds.entry(kind).or_default().push(unit);
        }
    }
    let text = |pb: &PatchBuilder<'_>, u: EntityId| {
        let symbol = pb.model.entity(u).and_then(|e| unit_symbol(&e));
        let name = pb.get_args(u).ok().zip(pb.attr_idx(u, "Name"));
        let name = name.and_then(|(a, i)| owned_str(&a[i]).map(str::to_owned));
        symbol.or(name).unwrap_or_else(|| format!("#{u}"))
    };
    let (mut lines, mut out) = (Vec::new(), HashSet::new());
    for ((_, kind), units) in kinds.into_iter().filter(|(_, u)| u.len() > 1) {
        let stays = match keep {
            Keep::Last => units[units.len() - 1],
            _ => units[0],
        };
        let leave = || units.iter().copied().filter(|&u| u != stays);
        out.extend(leave());
        lines.push(Kept {
            name: kind,
            kept: text(pb, stays),
            out: leave().map(|u| text(pb, u)).collect(),
            renamed: false,
        });
    }
    if lines.is_empty() {
        return Ok(lines);
    }
    args[at] = refs(all.into_iter().filter(|u| !out.contains(u)).collect());
    pb.set_args(id, args);
    for unit in out {
        release_parts(pb, unit);
    }
    Ok(lines)
}
