//! Taking out one of two elements that are the same thing in the same place.
//!
//! No shape changes: the copy leaves with what is only its own (shape,
//! placement, property sets), and what ties it to the rest of the building
//! (holes with something in them, connections, systems, its place in a curtain
//! wall) passes to the one that stays. If something cannot pass, the copy stays
//! too, and [`plan_remove_duplicates`] says why.

use std::collections::HashSet;

use clareza_i18n::t;
use clareza_model::{EntityId, IfcModel};
use clareza_step::OwnedValue;

use crate::EditError;
use crate::context::{PatchBuilder, collect_refs, list_refs, owned_str, value_contains_ref};
use crate::shapes::swap;

/// The copy, and the one that stays; without it, the other is in another file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Duplicate {
    pub gone: EntityId,
    pub keep: Option<EntityId>,
}

/// What passes from the copy to the one that stays.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Tie {
    /// The storey or space, or the whole that it is a part of.
    Place,
    Part,
    /// A hole in it.
    Opening,
    /// The hole it is in.
    Filling,
    Connection,
    /// System, zone or another assignment.
    Group,
}

/// What removing a copy does.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Removed {
    /// What passed, and the other side of each link.
    pub passed: Vec<(Tie, EntityId)>,
    /// Wholes that would be left empty (the curtain wall whose panels were all
    /// copies) and what takes the place of each.
    pub along: Vec<Duplicate>,
}

/// What happens to each copy, in this order. One that cannot leave does not
/// hold back the others.
pub fn plan_remove_duplicates(
    model: &IfcModel,
    all: &[Duplicate],
) -> Vec<Result<Removed, EditError>> {
    let mut failed: Vec<Option<EditError>> = all.iter().map(|_| None).collect();
    'again: loop {
        let mut pb = PatchBuilder::new(model);
        let mut done = Vec::new();
        for (d, failed) in all.iter().zip(&mut failed) {
            if failed.is_some() {
                done.push(Removed::default());
                continue;
            }
            match remove_duplicate(&mut pb, *d) {
                Ok(r) => done.push(r),
                Err(e) => {
                    // Half of it is already in the patch.
                    *failed = Some(e);
                    continue 'again;
                }
            }
        }
        let out = done.into_iter().zip(failed);
        return out.map(|(r, e)| e.map_or(Ok(r), Err)).collect();
    }
}

pub(crate) fn remove_duplicate(
    pb: &mut PatchBuilder<'_>,
    d: Duplicate,
) -> Result<Removed, EditError> {
    let mut out = Removed::default();
    remove(pb, d, &mut out)?;
    Ok(out)
}

fn remove(pb: &mut PatchBuilder<'_>, d: Duplicate, out: &mut Removed) -> Result<(), EditError> {
    let Duplicate { gone, keep } = d;
    for id in std::iter::once(gone).chain(keep) {
        if pb.class_name(id).is_none() {
            return Err(EditError::EntityNotFound(id));
        }
        if !pb.is_a(id, "IfcElement") || pb.is_a(id, "IfcFeatureElement") {
            return Err(EditError::Stuck(t!("edit-err-dup-class", id = id)));
        }
    }
    if keep.is_some_and(|k| k == gone || is_inside(pb, k, gone) || is_inside(pb, gone, k)) {
        return Err(EditError::Stuck(t!("edit-err-dup-inside").into()));
    }
    let emptied = place(pb, d, out)?;
    for link in pb.referrers_of(gone) {
        // One may have left along with another.
        if pb.class_name(link).is_some() {
            pass(pb, link, d, out)?;
        }
    }
    erase(pb, gone)?;
    if let Some(whole) = emptied {
        out.along.push(whole);
        remove(pb, whole, out)?;
    }
    Ok(())
}

// -------------------------------------------------------------------- place

/// The relationship that puts `id` in a whole (or in the spatial structure),
/// and what is on the other side.
fn put_by(pb: &PatchBuilder<'_>, id: EntityId, in_whole: bool) -> Option<(EntityId, EntityId)> {
    let (class, list, other) = match in_whole {
        true => ("IfcRelDecomposes", "RelatedObjects", "RelatingObject"),
        false => (
            "IfcRelContainedInSpatialStructure",
            "RelatedElements",
            "RelatingStructure",
        ),
    };
    pb.referrers_of(id).into_iter().find_map(|rel| {
        if !pb.is_a(rel, class) {
            return None;
        }
        let args = pb.get_args(rel).ok()?;
        match args[pb.attr_idx(rel, other)?] {
            OwnedValue::Ref(to) => {
                value_contains_ref(&args[pb.attr_idx(rel, list)?], id).then_some((rel, to))
            }
            _ => None,
        }
    })
}

/// `id` is a part of `whole`, or of a part of it.
fn is_inside(pb: &PatchBuilder<'_>, id: EntityId, whole: EntityId) -> bool {
    let mut seen = HashSet::from([id]);
    let mut at = id;
    while let Some((_, up)) = put_by(pb, at, true) {
        if up == whole {
            return true;
        }
        if !seen.insert(up) {
            return false;
        }
        at = up;
    }
    false
}

/// Takes the copy out of its place; the one that stays gets it if it has none.
/// Returns the whole that this left empty, with the one that has the same
/// parts.
fn place(
    pb: &mut PatchBuilder<'_>,
    d: Duplicate,
    out: &mut Removed,
) -> Result<Option<Duplicate>, EditError> {
    let Duplicate { gone, keep } = d;
    let of_keep = keep.and_then(|k| put_by(pb, k, true));
    let mut loose = keep.filter(|_| of_keep.is_none());
    let mut emptied = None;
    if let Some((rel, to)) = put_by(pb, gone, true) {
        if let Some(k) = loose.take() {
            // It cannot be a part of the whole and on its own in the storey.
            while let Some((rel, _)) = put_by(pb, k, false) {
                take_out(pb, rel, k)?;
            }
            change(pb, rel, gone, k)?;
            out.passed.push((Tie::Place, to));
        } else {
            take_out(pb, rel, gone)?;
            emptied = is_empty_whole(pb, to).then(|| Duplicate {
                gone: to,
                keep: of_keep.map(|(_, w)| w).filter(|w| *w != to),
            });
        }
    }
    while let Some((rel, to)) = put_by(pb, gone, false) {
        match loose.filter(|&k| put_by(pb, k, false).is_none()) {
            Some(k) => {
                change(pb, rel, gone, k)?;
                out.passed.push((Tie::Place, to));
            }
            None => take_out(pb, rel, gone)?,
        }
    }
    Ok(emptied)
}

/// An element that was only its parts, and has none left.
fn is_empty_whole(pb: &PatchBuilder<'_>, whole: EntityId) -> bool {
    let args = pb.get_args(whole).ok();
    let shape = (args.zip(pb.attr_idx(whole, "Representation"))).map(|(a, i)| a[i].clone());
    pb.is_a(whole, "IfcElement") && shape == Some(OwnedValue::Null) && !has_parts(pb, whole)
}

/// Without counting the ports, which belong to the equipment itself.
fn has_parts(pb: &PatchBuilder<'_>, whole: EntityId) -> bool {
    let is_part = |id: EntityId| !pb.is_a(id, "IfcPort");
    (pb.referrers_of(whole).into_iter())
        .filter(|&r| {
            pb.is_a(r, "IfcRelDecomposes") && related(pb, r).is_some_and(|(_, w)| w == whole)
        })
        .any(|r| related(pb, r).is_some_and(|(all, _)| all.into_iter().any(is_part)))
}

/// Parts and whole of an `IfcRelAggregates` or `IfcRelNests`.
fn related(pb: &PatchBuilder<'_>, rel: EntityId) -> Option<(Vec<EntityId>, EntityId)> {
    let (parts, whole) = (
        pb.attr_idx(rel, "RelatedObjects")?,
        pb.attr_idx(rel, "RelatingObject")?,
    );
    let args = pb.get_args(rel).ok()?;
    match args[whole] {
        OwnedValue::Ref(w) => Some((list_refs(&args[parts]), w)),
        _ => None,
    }
}

// -------------------------------------------------------------------- links

/// What only describes the element: the one that stays has its own.
const DATA: [&str; 4] = [
    "IfcRelDefines",
    "IfcRelAssociates",
    "IfcRelDeclares",
    "IfcRelReferencedInSpatialStructure",
];

/// Passes a link of the copy to the one that stays, or takes the copy out of
/// it.
fn pass(
    pb: &mut PatchBuilder<'_>,
    link: EntityId,
    d: Duplicate,
    out: &mut Removed,
) -> Result<(), EditError> {
    let Duplicate { gone, keep } = d;
    let is = |c: &str| pb.is_a(link, c);
    if DATA.iter().any(|c| is(c)) {
        return take_out(pb, link, gone);
    }
    // The one that stays has another of the same.
    let has_own = keep.is_some_and(|k| !links_like(pb, link, k).is_empty());
    if is("IfcRelVoidsElement") || is("IfcRelProjectsElement") {
        // An empty hole is only part of how the shape of the copy was made, and
        // the shape of the other is already the same.
        let cut = is("IfcRelVoidsElement");
        let own: Vec<_> = (opposite(pb, link, gone).into_iter())
            .filter(|&o| !cut || !is_filled(pb, o) && (has_own || keep.is_none()))
            .collect();
        if own.is_empty() {
            return hand_over(pb, link, d, Tie::Opening, out);
        }
        discard(pb, link)?;
        return own.into_iter().try_for_each(|o| leave(pb, o));
    }
    if is("IfcRelFillsElement") {
        // It is already in a hole of its own.
        return match has_own {
            true => discard(pb, link),
            false => hand_over(pb, link, d, Tie::Filling, out),
        };
    }
    if is("IfcRelConnectsPortToElement") {
        let ports = opposite(pb, link, gone);
        if ports.iter().all(|&p| goes_with_copy(pb, p, keep)) {
            discard(pb, link)?;
            return ports.into_iter().try_for_each(|p| leave(pb, p));
        }
        return hand_over(pb, link, d, Tie::Connection, out);
    }
    if let Some((all, _)) = related(pb, link).filter(|(_, whole)| *whole == gone) {
        let (own, rest): (Vec<_>, Vec<_>) =
            (all.into_iter()).partition(|&p| goes_with_copy(pb, p, keep));
        own.into_iter().try_for_each(|p| leave(pb, p))?;
        let Some(&part) = rest.iter().find(|&&p| !pb.is_a(p, "IfcPort")) else {
            return match rest.is_empty() {
                // It left with the last port.
                true => Ok(()),
                false => hand_over(pb, link, d, Tie::Connection, out),
            };
        };
        // Two wholes, each with its parts: the parts are pairs too, and leave
        // first.
        if keep.is_some_and(|k| has_parts(pb, k)) {
            let name = named(pb, part);
            return Err(EditError::Stuck(t!("edit-err-dup-parts", name = name)));
        }
        return hand_over(pb, link, d, Tie::Part, out);
    }
    let tie = match is("IfcRelAssigns") {
        true => Tie::Group,
        false => Tie::Connection,
    };
    hand_over(pb, link, d, tie, out)
}

/// The link now belongs to the one that stays, unless it already has the same.
fn hand_over(
    pb: &mut PatchBuilder<'_>,
    link: EntityId,
    d: Duplicate,
    tie: Tie,
    out: &mut Removed,
) -> Result<(), EditError> {
    let to = opposite(pb, link, d.gone);
    let Some(keep) = d.keep else {
        let name = to
            .first()
            .map_or_else(|| named(pb, link), |&o| named(pb, o));
        return Err(EditError::Stuck(match tie {
            Tie::Group => t!("edit-err-dup-group", name = name),
            Tie::Opening | Tie::Filling => t!("edit-err-dup-hole", name = name),
            Tie::Part => t!("edit-err-dup-part", name = name),
            Tie::Place | Tie::Connection => t!("edit-err-dup-link", name = name),
        }));
    };
    if to.contains(&keep) {
        // The two were connected to each other.
        return discard(pb, link);
    }
    let same = |l: EntityId| opposite(pb, l, keep) == to;
    if !to.is_empty() && links_like(pb, link, keep).into_iter().any(same)
        || pb
            .get_args(link)?
            .iter()
            .any(|v| value_contains_ref(v, keep))
    {
        // A link that has only the copy on this side would be left with none,
        // even where the schema allows it (the space boundary of IFC2x3).
        let alone = |v: &OwnedValue| matches!(v, OwnedValue::Ref(id) if *id == d.gone);
        return match pb.get_args(link)?.iter().any(alone) {
            true => discard(pb, link),
            false => take_out(pb, link, d.gone),
        };
    }
    change(pb, link, d.gone, keep)?;
    out.passed.extend(to.first().map(|&o| (tie, o)));
    Ok(())
}

/// Other links of `id` of the class of `link`.
fn links_like(pb: &PatchBuilder<'_>, link: EntityId, id: EntityId) -> Vec<EntityId> {
    let class = pb.class_name(link).unwrap_or_default().to_owned();
    let mut all = pb.referrers_of(id);
    all.retain(|&r| {
        r != link && (pb.class_name(r)).is_some_and(|c| c.eq_ignore_ascii_case(&class))
    });
    all
}

/// The objects in the attributes of `link` that do not have `id`.
fn opposite(pb: &PatchBuilder<'_>, link: EntityId, id: EntityId) -> Vec<EntityId> {
    let args = pb.get_args(link).unwrap_or_default();
    let mut all: Vec<EntityId> = (args.iter())
        .filter(|v| !value_contains_ref(v, id))
        .flat_map(list_refs)
        .filter(|&o| pb.is_a(o, "IfcRoot"))
        .collect();
    all.sort_unstable();
    all
}

/// Something fills this hole.
fn is_filled(pb: &PatchBuilder<'_>, opening: EntityId) -> bool {
    (pb.referrers_of(opening).into_iter()).any(|r| pb.is_a(r, "IfcRelFillsElement"))
}

/// A port of the copy that connects it to nothing. If the one that stays has no
/// ports, it gets it anyway.
fn goes_with_copy(pb: &PatchBuilder<'_>, port: EntityId, keep: Option<EntityId>) -> bool {
    let has_ports = |k: EntityId| {
        (pb.referrers_of(k).into_iter()).any(|r| {
            pb.is_a(r, "IfcRelConnectsPortToElement")
                || related(pb, r).is_some_and(|(all, whole)| {
                    whole == k && all.iter().any(|&p| pb.is_a(p, "IfcPort"))
                })
        })
    };
    pb.is_a(port, "IfcPort")
        && keep.is_none_or(has_ports)
        && !(pb.referrers_of(port).into_iter())
            .any(|r| pb.is_a(r, "IfcRelConnectsPorts") || pb.is_a(r, "IfcRelAssigns"))
}

fn named(pb: &PatchBuilder<'_>, id: EntityId) -> String {
    let args = pb.get_args(id).unwrap_or_default();
    let name = (pb.attr_idx(id, "Name"))
        .and_then(|i| owned_str(args.get(i)?))
        .filter(|n| !n.trim().is_empty());
    let class = pb.entity_def(id).map_or("?", |d| d.name);
    match name {
        Some(n) => format!("{class} “{n}”"),
        None => format!("{class} #{id}"),
    }
}

// ------------------------------------------------------------------ records

/// `link` has `to` where it had `from`.
fn change(
    pb: &mut PatchBuilder<'_>,
    link: EntityId,
    from: EntityId,
    to: EntityId,
) -> Result<(), EditError> {
    let mut args = pb.get_args(link)?;
    args.iter_mut().for_each(|v| swap(v, from, to));
    pb.set_args(link, args);
    Ok(())
}

/// Takes `id` out of a record that lists it. What cannot be without it goes
/// too.
fn take_out(pb: &mut PatchBuilder<'_>, record: EntityId, id: EntityId) -> Result<(), EditError> {
    let mut args = pb.get_args(record)?;
    let def = pb.entity_def(record);
    let mut emptied = false;
    for (i, v) in args.iter_mut().enumerate() {
        if !value_contains_ref(v, id) {
            continue;
        }
        match v {
            OwnedValue::List(all) if all.len() > 1 => {
                all.retain(|v| !value_contains_ref(v, id));
                emptied |= all.is_empty();
            }
            _ if def.is_some_and(|d| d.attributes[i].optional) => *v = OwnedValue::Null,
            _ => emptied = true,
        }
    }
    if emptied {
        return discard(pb, record);
    }
    pb.set_args(record, args);
    Ok(())
}

/// Deletes a record, taking it out of the ones that refer to it.
fn discard(pb: &mut PatchBuilder<'_>, record: EntityId) -> Result<(), EditError> {
    take_out_of_all(pb, record)?;
    match pb.class_name(record) {
        Some(_) => erase(pb, record),
        None => Ok(()),
    }
}

fn take_out_of_all(pb: &mut PatchBuilder<'_>, record: EntityId) -> Result<(), EditError> {
    for r in pb.referrers_of(record) {
        if pb.class_name(r).is_some() {
            take_out(pb, r, record)?;
        }
    }
    Ok(())
}

/// A hole or a port leaves with the copy, with all that is only its own.
fn leave(pb: &mut PatchBuilder<'_>, id: EntityId) -> Result<(), EditError> {
    discard(pb, id)
}

/// Deletes a record that nothing refers to, and what only it used.
fn erase(pb: &mut PatchBuilder<'_>, id: EntityId) -> Result<(), EditError> {
    let mut stack = vec![id];
    let mut first = true;
    while let Some(id) = stack.pop() {
        if pb.class_name(id).is_none() || !std::mem::take(&mut first) && !is_loose(pb, id) {
            continue;
        }
        for note in pb.referrers_of(id) {
            // The layer goes on with the others; the color of a shape and the
            // name of a part of it go with it.
            match pb.is_a(note, "IfcPresentationLayerAssignment") {
                true => take_out(pb, note, id)?,
                false => {
                    stack.extend(refs_of(&pb.get_args(note)?));
                    // A layer can list the color too.
                    take_out_of_all(pb, note)?;
                    if pb.class_name(note).is_some() {
                        pb.delete(note);
                    }
                }
            }
        }
        // It may have left with a layer that had nothing else.
        if pb.class_name(id).is_none() {
            continue;
        }
        let args = pb.get_args(id)?;
        pb.delete(id);
        stack.extend(refs_of(&args));
    }
    Ok(())
}

/// What a deleted record left with no one: nothing uses it, and it does not
/// make sense on its own.
fn is_loose(pb: &PatchBuilder<'_>, id: EntityId) -> bool {
    const NOTES: [&str; 5] = [
        "IfcStyledItem",
        "IfcShapeAspect",
        "IfcPresentationLayerAssignment",
        "IfcIndexedColourMap",
        "IfcTextureCoordinate",
    ];
    let is = |c: &str| pb.is_a(id, c);
    let on_its_own = is("IfcRoot") && !is("IfcPropertySetDefinition") && !is("IfcTypeObject")
        || is("IfcRepresentationContext");
    // The aspects of an element refer to its shape, but also have shapes: those
    // are theirs. The same with the color of a shape, which others may use.
    let is_shape = is("IfcRepresentationItem") || is("IfcRepresentation");
    let is_note = |r: EntityId| match pb.is_a(r, "IfcShapeAspect") {
        true => is("IfcProductDefinitionShape"),
        false => is_shape && NOTES.iter().any(|c| pb.is_a(r, c)),
    };
    !on_its_own && !pb.is_a(id, "IfcStyledItem") && pb.referrers_of(id).into_iter().all(is_note)
}

fn refs_of(args: &[OwnedValue]) -> HashSet<EntityId> {
    let mut out = HashSet::new();
    args.iter().for_each(|v| collect_refs(v, &mut out));
    out
}

#[cfg(test)]
#[path = "duplicate_tests.rs"]
mod tests;
