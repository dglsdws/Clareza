//! The file as a reference graph: what is in use, what was removed and which
//! arguments changed.

use std::collections::HashMap;

use clareza_model::{Entity, EntityId, IfcModel};
use clareza_schema::{EntityIdx, Schema};
use clareza_step::{OwnedValue, StepPatch};
use rayon::prelude::*;

use crate::merge::Merge;

/// How a class takes part in the sweep for what is in use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Role {
    /// In use by itself (objects, relationships, contexts).
    Root,
    /// In use only if something in use references it.
    Plain,
    /// Points to what it describes (style of a solid, properties of a
    /// material): in use if the target, in the given attribute, is.
    Attached(u16),
    /// Relationship between resources: in use if any of them is.
    AttachedAny,
    /// Presentation layer: like `Attached`, but loses the unused items.
    Layer(u16),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Category {
    Material,
    Style,
    Other,
}

pub(crate) struct Graph<'m> {
    pub model: &'m IfcModel,
    pub schema: &'static Schema,
    roles: Vec<Role>,
    categories: Vec<Category>,
    /// Instances removed so far (by position in the file).
    pub deleted: Vec<bool>,
    /// Arguments changed so far.
    pub overlay: HashMap<usize, Vec<OwnedValue>>,
}

impl<'m> Graph<'m> {
    pub fn new(model: &'m IfcModel) -> Self {
        let schema = model.schema();
        let n = schema.entities.len() as EntityIdx;
        Self {
            model,
            schema,
            roles: (0..n).map(|c| role_of(schema, c)).collect(),
            categories: (0..n).map(|c| category_of(schema, c)).collect(),
            deleted: vec![false; model.len()],
            overlay: HashMap::new(),
        }
    }

    /// Classes (by index) that are `name` or a subtype, for quick tests.
    pub fn class_set(&self, names: &[&str]) -> Vec<bool> {
        class_set(self.schema, names)
    }

    pub fn entity(&self, pos: usize) -> Entity<'m> {
        self.model.entity_at(pos)
    }

    pub fn pos(&self, id: EntityId) -> Option<usize> {
        self.model.step().index_of(id)
    }

    pub fn role(&self, pos: usize) -> Role {
        // Complex instances or instances of an unknown class: when in doubt, in
        // use.
        self.entity(pos)
            .class_idx()
            .map_or(Role::Root, |c| self.roles[c as usize])
    }

    pub fn category(&self, pos: usize) -> Category {
        self.entity(pos)
            .class_idx()
            .map_or(Category::Other, |c| self.categories[c as usize])
    }

    /// Text of the arguments in the file (of the whole statement, for complex
    /// instances).
    pub fn raw_args(&self, pos: usize) -> &'m [u8] {
        let step = self.model.step();
        let rec = &step.records()[pos];
        let (s, e) = if rec.type_id.is_some() {
            rec.args_span()
        } else {
            rec.stmt_span()
        };
        &step.bytes()[s..e]
    }

    /// Current arguments, with the changes made so far.
    pub fn args(&self, pos: usize) -> Vec<OwnedValue> {
        match self.overlay.get(&pos) {
            Some(a) => a.clone(),
            None => OwnedValue::from_slice(&self.entity(pos).args()),
        }
    }

    /// Positions that `pos` refers to (with repetition).
    pub fn refs(&self, pos: usize, f: &mut impl FnMut(usize)) {
        let own = self.model.step().records()[pos].id;
        let complex = self.model.step().records()[pos].type_id.is_none();
        let mut visit = |id: EntityId| {
            if !(complex && id == own)
                && let Some(p) = self.pos(id)
            {
                f(p);
            }
        };
        match self.overlay.get(&pos) {
            Some(args) => args.iter().for_each(|v| walk_refs(v, &mut visit)),
            None => scan(self.raw_args(pos), &mut |t| {
                if let Token::Ref(id) = t {
                    visit(id);
                }
            }),
        }
    }

    /// Positions referenced by the attribute `attr`.
    pub fn attr_refs(&self, pos: usize, attr: u16) -> Vec<usize> {
        let mut out = Vec::new();
        if let Some(v) = self.args(pos).get(attr as usize) {
            walk_refs(v, &mut |id| out.extend(self.pos(id)));
        }
        out
    }

    /// For each target, what describes it (styles, layers, properties).
    pub fn attachments(&self) -> HashMap<usize, Vec<usize>> {
        let pairs: Vec<(usize, usize)> = (0..self.model.len())
            .into_par_iter()
            .filter(|&p| !self.deleted[p])
            .flat_map_iter(|p| {
                let mut targets = match self.role(p) {
                    Role::Attached(attr) | Role::Layer(attr) => self.attr_refs(p, attr),
                    Role::AttachedAny => {
                        let mut v = Vec::new();
                        self.refs(p, &mut |t| v.push(t));
                        v
                    }
                    Role::Root | Role::Plain => Vec::new(),
                };
                targets.sort_unstable();
                targets.dedup();
                targets.into_iter().map(move |t| (t, p))
            })
            .collect();
        let mut out: HashMap<usize, Vec<usize>> = HashMap::new();
        for (t, p) in pairs {
            out.entry(t).or_default().push(p);
        }
        out
    }

    /// What is in use: everything reachable from the roots (and from `extra`),
    /// plus whatever describes something in use.
    pub fn sweep(&self, extra: &[usize]) -> Vec<bool> {
        let attached = self.attachments();
        let n = self.model.len();
        let mut live = vec![false; n];
        let mut stack: Vec<usize> = (0..n)
            .filter(|&p| self.role(p) == Role::Root)
            .chain(extra.iter().copied())
            .filter(|&p| !self.deleted[p])
            .collect();
        for &p in &stack {
            live[p] = true;
        }
        while let Some(p) = stack.pop() {
            let mut reach = |t: usize| {
                if !live[t] && !self.deleted[t] {
                    live[t] = true;
                    stack.push(t);
                }
            };
            if let Role::Layer(items) = self.role(p) {
                // Items are not in use just because they are on a layer.
                for (i, v) in self.args(p).iter().enumerate() {
                    if i != items as usize {
                        walk_refs(v, &mut |id| {
                            if let Some(t) = self.pos(id) {
                                reach(t);
                            }
                        });
                    }
                }
            } else {
                self.refs(p, &mut reach);
            }
            for &a in attached.get(&p).into_iter().flatten() {
                reach(a);
            }
        }
        live
    }

    /// Changes to the file: removes what is not in `live` and applies the
    /// unification from `merge`.
    pub fn into_patch(self, live: &[bool], merge: &Merge) -> StepPatch {
        let step = self.model.step();
        let id = |p: usize| step.records()[p].id;
        let mut patch = StepPatch::default();
        let gone = |p: usize| !live[p] || merge.is_removed(p);
        for p in (0..self.model.len()).filter(|&p| gone(p)) {
            patch.delete.insert(id(p));
        }

        enum Change {
            Args(Vec<OwnedValue>),
            Raw(Vec<u8>),
        }
        let target = |i: EntityId| -> EntityId {
            match self.pos(i).map(|p| (p, merge.target(p))) {
                Some((p, c)) if p != c => id(c),
                _ => i,
            }
        };
        let changes: Vec<(EntityId, Change)> = (0..self.model.len())
            .into_par_iter()
            .filter(|&p| !gone(p))
            .filter_map(|p| {
                if let Role::Layer(_) = self.role(p) {
                    let old = self.args(p);
                    let mut new = old.clone();
                    // The items, and the styles of the layer itself.
                    for v in &mut new {
                        let OwnedValue::List(list) = v else { continue };
                        let mut seen = std::collections::HashSet::new();
                        list.retain_mut(|v| {
                            let OwnedValue::Ref(i) = v else { return true };
                            *i = target(*i);
                            self.pos(*i).is_none_or(|t| !gone(t)) && seen.insert(*i)
                        });
                    }
                    return (new != old || self.overlay.contains_key(&p))
                        .then(|| (id(p), Change::Args(new)));
                }
                if let Some(args) = self.overlay.get(&p) {
                    let mut args = args.clone();
                    for v in &mut args {
                        map_refs(v, &target);
                    }
                    return Some((id(p), Change::Args(args)));
                }
                if merge.is_empty() || step.records()[p].type_id.is_none() {
                    return None;
                }
                remap_raw(self.raw_args(p), &target).map(|raw| (id(p), Change::Raw(raw)))
            })
            .collect();
        for (i, c) in changes {
            match c {
                Change::Args(a) => patch.replace(i, a),
                Change::Raw(r) => {
                    patch.replace_raw.insert(i, r);
                }
            }
        }
        patch
    }
}

fn class_set(schema: &Schema, names: &[&str]) -> Vec<bool> {
    let mut out = vec![false; schema.entities.len()];
    for n in names {
        if let Some(idx) = schema.entity_idx(n) {
            for c in schema.subtypes_recursive(idx) {
                out[c as usize] = true;
            }
        }
    }
    out
}

fn is_any(schema: &Schema, class: EntityIdx, names: &[&str]) -> bool {
    names.iter().any(|n| {
        schema
            .entity_idx(n)
            .is_some_and(|a| schema.is_subtype_of(class, a))
    })
}

fn role_of(schema: &Schema, class: EntityIdx) -> Role {
    let def = schema.entity(class);
    let attr = |name: &str| {
        def.attributes
            .iter()
            .position(|a| a.name.eq_ignore_ascii_case(name))
            .map(|i| i as u16)
    };
    if is_any(
        schema,
        class,
        &[
            "IfcRoot",
            // The project lists the others that count.
            "IfcGeometricRepresentationSubContext",
            "IfcCoordinateOperation",
        ],
    ) {
        return Role::Root;
    }
    if is_any(schema, class, &["IfcPresentationLayerAssignment"]) {
        return attr("AssignedItems").map_or(Role::Root, Role::Layer);
    }
    // Class → attribute holding what it describes.
    const DESCRIBES: [(&str, &str); 9] = [
        ("IfcStyledItem", "Item"),
        ("IfcShapeAspect", "PartOfProductDefinitionShape"),
        ("IfcMaterialDefinitionRepresentation", "RepresentedMaterial"),
        ("IfcMaterialProperties", "Material"),
        ("IfcProfileProperties", "ProfileDefinition"),
        ("IfcIndexedColourMap", "MappedTo"),
        ("IfcTextureMap", "MappedTo"),
        ("IfcIndexedTextureMap", "MappedTo"),
        (
            "IfcMaterialClassificationRelationship",
            "ClassifiedMaterial",
        ),
    ];
    for (name, target) in DESCRIBES {
        if is_any(schema, class, &[name]) {
            return attr(target).map_or(Role::AttachedAny, Role::Attached);
        }
    }
    if is_any(
        schema,
        class,
        &[
            "IfcResourceLevelRelationship",
            "IfcExtendedProperties",
            "IfcTextureCoordinate",
        ],
    ) || def.name.ends_with("Relationship")
    {
        return Role::AttachedAny;
    }
    Role::Plain
}

fn category_of(schema: &Schema, class: EntityIdx) -> Category {
    if is_any(
        schema,
        class,
        &[
            "IfcMaterial",
            "IfcMaterialDefinition",
            "IfcMaterialUsageDefinition",
            "IfcMaterialList",
            "IfcMaterialLayer",
            "IfcMaterialLayerSet",
            "IfcMaterialLayerSetUsage",
            "IfcMaterialProperties",
            "IfcMaterialDefinitionRepresentation",
            "IfcMaterialRelationship",
            "IfcMaterialClassificationRelationship",
        ],
    ) {
        Category::Material
    } else if is_any(
        schema,
        class,
        &[
            "IfcPresentationStyle",
            "IfcPresentationStyleAssignment",
            "IfcPresentationItem",
            "IfcStyledItem",
            "IfcStyledRepresentation",
            "IfcSurfaceStyleShading",
            "IfcSurfaceStyleLighting",
            "IfcSurfaceStyleRefraction",
            "IfcSurfaceStyleWithTextures",
            "IfcColourSpecification",
            "IfcPresentationLayerAssignment",
        ],
    ) {
        Category::Style
    } else {
        Category::Other
    }
}

pub(crate) fn walk_refs(v: &OwnedValue, f: &mut impl FnMut(EntityId)) {
    match v {
        OwnedValue::Ref(id) => f(*id),
        OwnedValue::List(items) => items.iter().for_each(|i| walk_refs(i, f)),
        OwnedValue::Typed(_, inner) => walk_refs(inner, f),
        _ => {}
    }
}

fn map_refs(v: &mut OwnedValue, f: &impl Fn(EntityId) -> EntityId) {
    match v {
        OwnedValue::Ref(id) => *id = f(*id),
        OwnedValue::List(items) => items.iter_mut().for_each(|i| map_refs(i, f)),
        OwnedValue::Typed(_, inner) => map_refs(inner, f),
        _ => {}
    }
}

/// Piece of the argument text: a reference or arbitrary bytes.
pub(crate) enum Token<'a> {
    Ref(EntityId),
    /// Text outside comments; `true` if it is whitespace between values.
    Text(&'a [u8], bool),
    Comment(&'a [u8]),
}

/// Walks the STEP text, telling `#n` references apart from strings, binaries
/// and comments, without interpreting the values.
pub(crate) fn scan<'a>(raw: &'a [u8], f: &mut impl FnMut(Token<'a>)) {
    let mut i = 0;
    while i < raw.len() {
        let start = i;
        match raw[i] {
            b'\'' => {
                i = clareza_step::string_end(raw, i).map_or(raw.len(), |q| q + 1);
                f(Token::Text(&raw[start..i], false));
            }
            b'"' => {
                i += 1;
                while i < raw.len() && raw[i] != b'"' {
                    i += 1;
                }
                i = (i + 1).min(raw.len());
                f(Token::Text(&raw[start..i], false));
            }
            b'/' if raw.get(i + 1) == Some(&b'*') => {
                i += 2;
                while i < raw.len() && !raw[i..].starts_with(b"*/") {
                    i += 1;
                }
                i = (i + 2).min(raw.len());
                f(Token::Comment(&raw[start..i]));
            }
            b'#' => {
                i += 1;
                let mut id: EntityId = 0;
                while let Some(d) = raw.get(i).filter(|d| d.is_ascii_digit()) {
                    id = id.wrapping_mul(10).wrapping_add(EntityId::from(d - b'0'));
                    i += 1;
                }
                f(Token::Ref(id));
            }
            c if c.is_ascii_whitespace() => {
                while raw.get(i).is_some_and(u8::is_ascii_whitespace) {
                    i += 1;
                }
                f(Token::Text(&raw[start..i], true));
            }
            _ => {
                while raw
                    .get(i)
                    .is_some_and(|c| !matches!(c, b'\'' | b'"' | b'#') && !c.is_ascii_whitespace())
                    && !raw[i..].starts_with(b"/*")
                {
                    i += 1;
                }
                f(Token::Text(&raw[start..i], false));
            }
        }
    }
}

/// The same text with the references replaced; `None` if none changed.
fn remap_raw(raw: &[u8], target: &impl Fn(EntityId) -> EntityId) -> Option<Vec<u8>> {
    let mut changed = false;
    scan(raw, &mut |t| {
        if let Token::Ref(id) = t {
            changed |= target(id) != id;
        }
    });
    if !changed {
        return None;
    }
    let mut out = Vec::with_capacity(raw.len());
    scan(raw, &mut |t| match t {
        Token::Ref(id) => out.extend_from_slice(format!("#{}", target(id)).as_bytes()),
        Token::Text(b, _) | Token::Comment(b) => out.extend_from_slice(b),
    });
    Some(out)
}

#[cfg(test)]
#[path = "graph_tests.rs"]
mod tests;
