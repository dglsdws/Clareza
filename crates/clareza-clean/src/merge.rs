//! Unification of what is written the same way several times: geometry (points,
//! directions, profiles, solids and meshes), materials and styles, properties
//! and quantities. Only one of each remains.

use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::Write as _;

use clareza_schema::{AggregateKind, AttrType, Schema, TypeKind};
use clareza_step::OwnedValue;
use rayon::prelude::*;

use crate::graph::{Graph, Role, Token, scan, walk_refs};
use crate::{CleanOptions, CleanReport};

/// Result of the unification (by position in the file).
#[derive(Default)]
pub(crate) struct Merge {
    /// For each position, the one that takes its place (itself, if it is not a
    /// copy). Empty when nothing was unified.
    canon: Vec<u32>,
    /// Instances that are removed: the copies and their repeated styles.
    removed: Vec<bool>,
    copies: Vec<usize>,
}

impl Merge {
    fn new(len: usize) -> Self {
        Self {
            canon: (0..len as u32).collect(),
            removed: vec![false; len],
            copies: Vec::new(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.copies.is_empty()
    }

    /// Which one represents `p` after the unification.
    pub fn target(&self, p: usize) -> usize {
        self.canon.get(p).map_or(p, |&c| c as usize)
    }

    pub fn is_removed(&self, p: usize) -> bool {
        self.removed.get(p).copied().unwrap_or(false)
    }
}

/// What can be unified, each at the user's choice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Geometry,
    Material,
    Property,
}

/// Classes compared by content. Left out are object placements and
/// representations (each element has its own) and advanced BREP topology, where
/// the identity of edges and vertices means adjacency.
const MERGED: [(&str, Kind); 21] = [
    ("IfcGeometricRepresentationItem", Kind::Geometry),
    ("IfcMappedItem", Kind::Geometry),
    ("IfcProfileDef", Kind::Geometry),
    ("IfcPolyLoop", Kind::Geometry),
    ("IfcFaceBound", Kind::Geometry),
    ("IfcFace", Kind::Geometry),
    ("IfcConnectedFaceSet", Kind::Geometry),
    ("IfcMaterial", Kind::Material),
    ("IfcMaterialDefinition", Kind::Material),
    ("IfcMaterialUsageDefinition", Kind::Material),
    ("IfcMaterialLayerSet", Kind::Material),
    ("IfcMaterialLayerSetUsage", Kind::Material),
    ("IfcMaterialList", Kind::Material),
    ("IfcPresentationStyle", Kind::Material),
    ("IfcPresentationStyleAssignment", Kind::Material),
    ("IfcSurfaceStyleShading", Kind::Material),
    ("IfcSurfaceStyleLighting", Kind::Material),
    ("IfcSurfaceStyleRefraction", Kind::Material),
    ("IfcColourSpecification", Kind::Material),
    ("IfcProperty", Kind::Property),
    ("IfcPhysicalQuantity", Kind::Property),
];
const NOT_MERGED: [&str; 5] = [
    "IfcAdvancedFace",
    "IfcFaceSurface",
    "IfcEdge",
    "IfcVertex",
    "IfcStyledItem",
];

/// They belong to a single owner (the schema says so, in the inverse
/// attributes), and are only unified together with it.
const PARTS: [&str; 5] = [
    "IfcMaterialLayer",
    "IfcMaterialProfile",
    "IfcMaterialConstituent",
    "IfcStyledRepresentation",
    "IfcStyledItem",
];

/// What is inside these belongs only to them.
const OWNERS: [&str; 2] = ["IfcComplexProperty", "IfcPhysicalComplexQuantity"];

/// What describes something and is compared together with it.
const DESCRIPTIONS: [&str; 4] = [
    "IfcStyledItem",
    "IfcMaterialProperties",
    "IfcMaterialDefinitionRepresentation",
    "IfcMaterialClassificationRelationship",
];

/// Attempts to resolve conflicts before giving up on the unification.
const MAX_ROUNDS: usize = 8;

/// Parts inside parts, when comparing.
const MAX_DEPTH: usize = 8;

pub(crate) fn merge(
    g: &Graph<'_>,
    live: &[bool],
    opts: &CleanOptions,
    report: &mut CleanReport,
) -> Merge {
    let merger = Merger::new(g, live, opts);
    let mut pinned: HashSet<usize> = HashSet::new();
    for _ in 0..MAX_ROUNDS {
        let m = merger.run(&pinned);
        let conflicts = conflicts(g, live, &m);
        if conflicts.is_empty() {
            for &p in &m.copies {
                let to = match merger.kind(p) {
                    Some(Kind::Material) => &mut report.merged_materials,
                    Some(Kind::Property) => &mut report.merged_properties,
                    _ => &mut report.merged,
                };
                *to.entry(g.entity(p).class().to_owned()).or_default() += 1;
            }
            return m;
        }
        pinned.extend(conflicts);
    }
    Merge::default()
}

struct Merger<'a, 'm> {
    g: &'a Graph<'m>,
    live: &'a [bool],
    attached: HashMap<usize, Vec<usize>>,
    /// By class.
    kinds: Vec<Option<Kind>>,
    parts: Vec<bool>,
    owners: Vec<bool>,
    descriptions: Vec<bool>,
}

impl<'a, 'm> Merger<'a, 'm> {
    fn new(g: &'a Graph<'m>, live: &'a [bool], opts: &CleanOptions) -> Self {
        let parts = g.class_set(&PARTS);
        let mut kinds = vec![None; parts.len()];
        for (class, kind) in MERGED {
            let wanted = match kind {
                Kind::Geometry => opts.merge_geometry,
                Kind::Material => opts.merge_materials,
                Kind::Property => opts.merge_properties,
            };
            for (k, is) in kinds.iter_mut().zip(g.class_set(&[class])) {
                if is && wanted && k.is_none() {
                    *k = Some(kind);
                }
            }
        }
        let not = g.class_set(&NOT_MERGED);
        for ((k, not), part) in kinds.iter_mut().zip(not).zip(&parts) {
            if not || *part {
                *k = None;
            }
        }
        Self {
            g,
            live,
            attached: g.attachments(),
            kinds,
            parts,
            owners: g.class_set(&OWNERS),
            descriptions: g.class_set(&DESCRIPTIONS),
        }
    }

    fn is(&self, set: &[bool], p: usize) -> bool {
        (self.g.entity(p).class_idx()).is_some_and(|c| set[c as usize])
    }

    fn kind(&self, p: usize) -> Option<Kind> {
        self.kinds[self.g.entity(p).class_idx()? as usize]
    }

    /// Who still refers to `p`.
    fn referrers(&self, p: usize) -> impl Iterator<Item = usize> {
        let all = self.g.entity(p).referenced_by();
        all.map(|(r, _)| r.position())
            .filter(|&r| !self.g.deleted[r])
    }

    /// Inside a complex property or quantity.
    fn is_inside(&self, p: usize) -> bool {
        self.kind(p) == Some(Kind::Property) && self.referrers(p).any(|r| self.is(&self.owners, r))
    }

    fn is_mergeable(&self, p: usize) -> bool {
        self.live[p]
            && !self.g.overlay.contains_key(&p)
            && self.kind(p).is_some()
            && !self.is_inside(p)
    }

    /// Part of a single owner, with nothing that tells it apart.
    fn is_part(&self, p: usize) -> bool {
        let alone = || {
            let mut all = self.referrers(p);
            let first = all.next();
            first.is_some() && all.all(|r| Some(r) == first)
        };
        self.live[p]
            && (self.is(&self.parts, p) || self.is_inside(p))
            && !self.g.overlay.contains_key(&p)
            && !self.attached.contains_key(&p)
            // The style of a solid belongs to the solid.
            && match self.g.role(p) {
                Role::Attached(item) => self.g.attr_refs(p, item).is_empty(),
                _ => true,
            }
            && alone()
    }

    /// Everything whose number is in the comparison of `p`: what it refers to,
    /// also through its parts and descriptions.
    fn compared(&self, p: usize, depth: usize, f: &mut impl FnMut(usize)) {
        if depth > MAX_DEPTH {
            return;
        }
        let mut refs = Vec::new();
        self.g.refs(p, &mut |t| refs.push(t));
        for t in refs {
            f(t);
            if self.is_part(t) {
                self.compared(t, depth + 1, f);
            }
        }
        for &a in self.attached.get(&p).into_iter().flatten() {
            if self.is(&self.descriptions, a) {
                self.compared(a, depth + 1, f);
            }
        }
    }

    fn run(&self, pinned: &HashSet<usize>) -> Merge {
        let mergeable = |p: usize| !pinned.contains(&p) && self.is_mergeable(p);
        let len = self.live.len();
        let mut m = Merge::new(len);
        let mut done = vec![false; len];
        // On the way to being compared: in a malformed file, it can lead to
        // itself.
        let mut open = vec![false; len];
        let mut seen: HashMap<u64, Vec<usize>> = HashMap::new();
        let mut key = Vec::new();
        let mut other = Vec::new();
        for root in 0..len {
            if done[root] || !mergeable(root) {
                continue;
            }
            // First the content, then what uses it: this way two equal solids
            // already point to the same profile when they are compared.
            let mut stack = vec![(root, false)];
            while let Some((p, ready)) = stack.pop() {
                if done[p] {
                    continue;
                }
                if !ready {
                    if std::mem::replace(&mut open[p], true) {
                        continue;
                    }
                    stack.push((p, true));
                    self.compared(p, 0, &mut |t| {
                        if !open[t] && mergeable(t) {
                            stack.push((t, false));
                        }
                    });
                    continue;
                }
                done[p] = true;
                if !self.content_key(&m, p, &mut key) {
                    continue;
                }
                let mut h = DefaultHasher::new();
                key.hash(&mut h);
                let bucket = seen.entry(h.finish()).or_default();
                let twin = (bucket.iter().copied())
                    .find(|&q| self.content_key(&m, q, &mut other) && other == key);
                match twin {
                    Some(q) => {
                        m.canon[p] = q as u32;
                        m.copies.push(p);
                        self.drop_copy(&mut m, p);
                    }
                    None => bucket.push(p),
                }
            }
        }
        m
    }

    /// The copy leaves with its parts and descriptions, which are the same as
    /// those of the one that stays.
    fn drop_copy(&self, m: &mut Merge, p: usize) {
        if std::mem::replace(&mut m.removed[p], true) {
            return;
        }
        let mut parts = Vec::new();
        self.g.refs(p, &mut |t| parts.push(t));
        parts.retain(|&t| self.is_part(t));
        let all = self.attached.get(&p).into_iter().flatten();
        parts.extend(all.filter(|&&a| matches!(self.g.role(a), Role::Attached(_))));
        for t in parts {
            self.drop_copy(m, t);
        }
    }

    /// Content of an instance in comparable form: class, arguments without
    /// spaces or comments and with references already unified, descriptions and
    /// layers. `false` if something else describes it (it can't be swapped for
    /// another).
    fn content_key(&self, m: &Merge, p: usize, out: &mut Vec<u8>) -> bool {
        out.clear();
        if self.g.entity(p).class_idx().is_none() {
            return false;
        }
        self.write(m, p, None, 0, out);

        let Some(list) = self.attached.get(&p) else {
            return true;
        };
        let mut texts: Vec<Vec<u8>> = Vec::new();
        for &a in list {
            match self.g.role(a) {
                Role::Attached(_)
                    if self.is(&self.descriptions, a)
                        && self.referrers(a).next().is_none()
                        && !self.attached.contains_key(&a)
                        && !self.g.overlay.contains_key(&a) =>
                {
                    let mut s = vec![b'S'];
                    self.write(m, a, Some(p), 0, &mut s);
                    texts.push(s);
                }
                Role::Layer(_) => texts.push(format!("L{a}").into_bytes()),
                _ => return false,
            }
        }
        texts.sort_unstable();
        for s in texts {
            out.push(0);
            out.extend_from_slice(&s);
        }
        true
    }

    /// Class and arguments. `itself`: what `p` describes.
    fn write(&self, m: &Merge, p: usize, itself: Option<usize>, depth: usize, out: &mut Vec<u8>) {
        if let Some(class) = self.g.entity(p).class_idx() {
            out.extend_from_slice(&class.to_le_bytes());
        }
        scan(self.g.raw_args(p), &mut |t| match t {
            Token::Ref(id) => {
                out.push(b'#');
                match self.g.pos(id) {
                    // Broken reference: compared by number, with its own marker.
                    None => {
                        let _ = write!(out, "?{id}");
                    }
                    pos if pos == itself => {}
                    Some(q) if depth < MAX_DEPTH && self.is_part(q) => {
                        out.push(b'<');
                        self.write(m, q, None, depth + 1, out);
                        out.push(b'>');
                    }
                    Some(q) => {
                        let _ = write!(out, "{}", m.target(q));
                    }
                }
            }
            Token::Text(b, false) => out.extend_from_slice(b),
            Token::Text(_, true) | Token::Comment(_) => {}
        });
    }
}

/// Instances that can't be unified: in a `SET` (faces of a solid, items of a
/// representation) two became the same one, which would repeat the item.
fn conflicts(g: &Graph<'_>, live: &[bool], m: &Merge) -> Vec<usize> {
    if m.is_empty() {
        return Vec::new();
    }
    (0..live.len())
        .into_par_iter()
        .filter(|&p| live[p] && !m.is_removed(p))
        .filter(|&p| !matches!(g.role(p), Role::Layer(_)))
        .flat_map_iter(|p| {
            let mut refs = Vec::new();
            g.refs(p, &mut |t| refs.push(t));
            if refs.iter().all(|&t| m.target(t) == t) {
                return Vec::new();
            }
            // It stays as it is in the file, with the same references.
            let Some(def) = g.entity(p).def() else {
                return refs;
            };
            // Cheap first: only parses the arguments if something is repeated.
            let mut mapped: Vec<usize> = refs.iter().map(|&t| m.target(t)).collect();
            mapped.sort_unstable();
            if mapped.windows(2).all(|w| w[0] != w[1]) {
                return Vec::new();
            }
            let mut out = Vec::new();
            for (v, a) in g.args(p).iter().zip(def.attributes) {
                if is_set(g.schema, &a.ty) {
                    clashes_in_set(g, m, v, &mut out);
                }
            }
            out
        })
        .collect()
}

fn clashes_in_set(g: &Graph<'_>, m: &Merge, v: &OwnedValue, out: &mut Vec<usize>) {
    let mut by_target: HashMap<usize, Vec<usize>> = HashMap::new();
    walk_refs(v, &mut |id| {
        if let Some(t) = g.pos(id) {
            let list = by_target.entry(m.target(t)).or_default();
            if !list.contains(&t) {
                list.push(t);
            }
        }
    });
    out.extend(by_target.into_values().filter(|l| l.len() > 1).flatten());
}

fn is_set(schema: &Schema, ty: &AttrType) -> bool {
    match ty {
        AttrType::Aggregate(a) => {
            a.kind == AggregateKind::Set || a.unique || is_set(schema, &a.element)
        }
        AttrType::Type(t) => match &schema.type_def(*t).kind {
            TypeKind::Defined(inner) => is_set(schema, inner),
            _ => false,
        },
        _ => false,
    }
}
