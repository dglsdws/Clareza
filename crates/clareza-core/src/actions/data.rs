//! The model itself, for scripts and extensions: any entity of the file, the
//! shape of the elements, the line and the section of beams and pipes, and what
//! is connected to what. It only reads.
//!
//! These are the bricks for calculations and drawings that the program does not
//! know about, so nothing is summed up: an AI, which would pay for each number
//! it reads, is not offered them. Points are `[x, y, z]`, in meters and in the
//! coordinates of the scene, like the box of an element.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet};

use clareza_geometry::ElementMesh;
use clareza_geometry::placement::object_placement;
use clareza_geometry::style::Rgba;
use clareza_geometry::sweeps::{Section, Skeleton, Sweep, skeletons};
use clareza_i18n::t;
use clareza_model::schema::AttrType;
use clareza_model::{Entity, EntityId, IfcModel, Value as Raw, measure_unit_type};
use glam::{DMat4, DVec3, Vec3};
use serde_json::{Map, Value, json};

use super::model::undrawn;
use super::query::Facts;
use super::{ElementRef, Outcome, Page, Reply, Target, elements};
use crate::clashes::{model_names, models_called};
use crate::scene::{ElemKey, ModelEntry};

/// Items in a reply, and its size (JSON). A script receives everything at once,
/// and all the points of a large model would not fit in its memory.
const MAX_ITEMS: usize = 50_000;
const MAX_BYTES: usize = 40 * 1024 * 1024;
/// Triangles in a reply.
const MAX_TRIANGLES: usize = 250_000;

/// Long and thin: the way of their solid is their axis. In a wall or a slab it
/// would be the height or the thickness.
const LINEAR: [&str; 9] = [
    "IfcBeam",
    "IfcColumn",
    "IfcMember",
    "IfcPile",
    "IfcFlowSegment",
    "IfcReinforcingBar",
    "IfcTendon",
    "IfcRail",
    "IfcCableSegment",
];

/// Which entities a question is about.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Chosen {
    pub refs: Vec<ElementRef>,
    /// All those of an IFC class, with the subtypes.
    pub class: Option<String>,
    /// Only of this model.
    pub model: Option<String>,
}

fn round(v: f64, places: i32) -> f64 {
    let k = 10_f64.powi(places);
    let r = (v * k).round() / k;
    // Minus zero reads badly.
    if r == 0.0 { 0.0 } else { r }
}

/// A point, to a hundredth of a millimeter.
fn point(p: DVec3) -> Value {
    json!(p.to_array().map(|v| round(v, 5)))
}

fn way(v: DVec3) -> Value {
    json!(v.normalize_or_zero().to_array().map(|v| round(v, 9)))
}

fn number(id: EntityId) -> Value {
    json!(format!("#{id}"))
}

/// Without what is not known. An empty list stays: a script can always go
/// through it.
fn known(v: Value) -> Value {
    match v {
        Value::Object(o) => (o.into_iter())
            .filter(|(_, v)| !v.is_null() && v.as_str() != Some(""))
            .collect::<Map<_, _>>()
            .into(),
        v => v,
    }
}

/// How many items were asked for, or why they are too many.
fn asked_of(total: usize, page: Page) -> Result<usize, String> {
    let asked = total.saturating_sub(page.offset).min(page.limit);
    match asked > MAX_ITEMS {
        true => Err(t!("data-too-many", n = asked, max = MAX_ITEMS)),
        false => Ok(asked),
    }
}

fn whole<T>(all: &[T], page: Page, show: impl Fn(&T) -> Value) -> Result<Value, String> {
    let asked = asked_of(all.len(), page)?;
    let (mut items, mut size) = (Vec::with_capacity(asked), 0);
    for one in all.iter().skip(page.offset).take(asked) {
        let v = show(one);
        size += v.to_string().len();
        if size > MAX_BYTES {
            return Err(t!("data-too-large", n = items.len()));
        }
        items.push(v);
    }
    let next = page.offset.saturating_add(items.len());
    let more = (next < all.len()).then_some(next);
    Ok(known(json!({
        "total": all.len(), "offset": page.offset, "next_offset": more, "items": items,
    })))
}

impl ModelEntry {
    /// Where a point of the file, in its units, is in the scene (m).
    fn scene_point(&self, p: DVec3) -> DVec3 {
        (self.placement).transform_point3(p * self.survey.length_scale)
    }

    fn scene_way(&self, v: DVec3) -> DVec3 {
        self.placement.transform_vector3(v)
    }

    /// Origin and directions of a coordinate system of the file.
    fn frame(&self, m: &DMat4) -> Value {
        json!({
            "origin": point(self.scene_point(m.w_axis.truncate())),
            "x": way(self.scene_way(m.x_axis.truncate())),
            "y": way(self.scene_way(m.y_axis.truncate())),
            "z": way(self.scene_way(m.z_axis.truncate())),
        })
    }

    fn line(&self, points: &[DVec3]) -> Value {
        points.iter().map(|p| point(self.scene_point(*p))).collect()
    }
}

/// How an entity is cited and recognized.
fn cited(e: Entity<'_>) -> Map<String, Value> {
    let mut out = Map::new();
    out.insert("id".into(), number(e.id()));
    out.insert("class".into(), e.class().into());
    if e.is_a("IfcRoot") {
        if let Some(guid) = e.guid() {
            out.insert("guid".into(), guid.into());
        }
        if let Some(name) = e.name().filter(|n| !n.is_empty()) {
            out.insert("name".into(), name.into());
        }
    }
    out
}

/// A value as it is in the file. Another entity comes as its number and class,
/// and a value that says its own type comes with it.
fn raw(model: &IfcModel, v: &Raw<'_>) -> Value {
    match v {
        Raw::Null | Raw::Derived => Value::Null,
        Raw::Integer(n) => json!(n),
        Raw::Real(n) => json!(n),
        Raw::String(s) => json!(s),
        Raw::Enum("T") => json!(true),
        Raw::Enum("F") => json!(false),
        Raw::Enum(s) | Raw::Binary(s) => json!(s),
        Raw::Ref(id) => known(json!({
            "id": number(*id),
            "class": model.entity(*id).map(|e| e.class()),
        })),
        Raw::List(all) => all.iter().map(|v| raw(model, v)).collect(),
        Raw::Typed(name, v) => {
            let schema = model.schema();
            let known = schema.type_idx(name).map(|i| schema.type_def(i).name);
            json!({ "type": known.unwrap_or(name), "value": raw(model, v) })
        }
    }
}

fn entity_data(e: Entity<'_>, used_by: bool) -> Map<String, Value> {
    let mut out = cited(e);
    let named = |i: usize| match e.attr_name(i) {
        Some(name) => name.to_owned(),
        // A class that the schema does not have, or an attribute too many.
        None => format!("attribute_{}", i + 1),
    };
    let attributes: Map<String, Value> = (e.args().iter().enumerate())
        .map(|(i, v)| (named(i), raw(e.model(), v)))
        .filter(|(_, v)| !v.is_null())
        .collect();
    out.insert("attributes".into(), attributes.into());
    if used_by {
        let all = e.referenced_by().map(|(by, attribute)| {
            json!({
                "id": number(by.id()),
                "class": by.class(),
                "attribute": by.attr_name(attribute as usize),
            })
        });
        out.insert("used_by".into(), all.map(known).collect());
    }
    out
}

fn color(c: Rgba) -> (Value, Option<f64>) {
    let [r, g, b, a] = c.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8);
    let alpha = (a < 255).then(|| round(f64::from(c[3]), 3));
    (json!(format!("#{r:02x}{g:02x}{b:02x}")), alpha)
}

/// The measures of the section that the file gives by name (m).
fn sizes(profile: Entity<'_>, scale: f64) -> Value {
    let schema = profile.model().schema();
    let is_length = |ty: &AttrType| {
        matches!(ty, AttrType::Type(t)
            if measure_unit_type(schema.type_def(*t).name) == Some("LENGTHUNIT"))
    };
    let Some(class) = profile.def() else {
        return Value::Null;
    };
    let all: Map<String, Value> = (class.attributes.iter())
        .filter(|a| is_length(&a.ty))
        .filter_map(|a| Some((a.name.to_owned(), profile.get_f64(a.name)? * scale)))
        .map(|(name, v)| (name, json!(round(v, 6))))
        .collect();
    all.into()
}

/// A section: what the file calls it and its outline, in meters.
fn section(m: &ModelEntry, s: &Section) -> Value {
    let scale = m.survey.length_scale;
    let ring = |r: &Vec<glam::DVec2>| -> Value {
        (r.iter())
            .map(|p| json!((*p * scale).to_array().map(|v| round(v, 6))))
            .collect()
    };
    let parts: Vec<Value> = (s.shapes.iter())
        .map(|s| {
            json!({
                "outline": ring(&s.outer),
                "holes": s.holes.iter().map(ring).collect::<Vec<_>>(),
            })
        })
        .collect();
    let profile = s.profile.and_then(|p| m.model.entity(p));
    // The section of a tube is written in the solid itself.
    let e = profile.or_else(|| m.model.entity(s.source));
    json!({
        "id": profile.map(|e| number(e.id())),
        "class": e.map(|e| e.class()),
        "name": e.and_then(|e| e.get_str("ProfileName")),
        "sizes": e.map(|e| sizes(e, scale)),
        "area": round(s.area * scale * scale, 9),
        "shapes": parts,
    })
}

fn length(line: &[DVec3]) -> f64 {
    line.windows(2).map(|w| w[0].distance(w[1])).sum()
}

/// The longest of the lines.
fn longest<'a>(all: impl Iterator<Item = &'a Vec<DVec3>>) -> Option<&'a Vec<DVec3>> {
    all.max_by(|a, b| length(a).total_cmp(&length(b)))
}

fn axes_of(m: &ModelEntry, e: Entity<'_>, s: &Skeleton) -> Map<String, Value> {
    let scale = m.survey.length_scale;
    let mut out = cited(e);
    let mut put = |name: &str, v: Value| {
        out.insert(name.to_owned(), v);
    };
    if e.get_entity("ObjectPlacement").is_some() {
        put("placement", m.frame(&s.placement));
    }
    let stated = longest(s.axis.iter()).map(|line| (line, "ifc"));
    let deduced = || {
        let linear = LINEAR.iter().any(|c| e.is_a(c));
        let line = longest(s.sweeps.iter().map(|s| &s.path)).filter(|_| linear)?;
        Some((line, "body"))
    };
    if let Some((line, from)) = stated.or_else(deduced) {
        put("axis", m.line(line));
        put("axis_from", from.into());
        put("length", json!(round(length(line) * scale, 5)));
        if from == "ifc" && s.axis.len() > 1 {
            put("axis_lines", s.axis.iter().map(|l| m.line(l)).collect());
        }
    }
    let solid = |s: &Sweep| {
        let mut one = section(m, &s.section);
        one["from"] = json!("body");
        one["solid"] = number(s.item);
        one["end_id"] = json!(s.end_profile.map(|p| format!("#{p}")));
        one["start"] = json!(s.frame.as_ref().map(|f| m.frame(f)));
        one["path"] = m.line(&s.path);
        one["length"] = json!(round(length(&s.path) * scale, 5));
        known(one)
    };
    let mut sections: Vec<Value> = s.sweeps.iter().map(solid).collect();
    let problems: Vec<String> = s.failures.iter().map(ToString::to_string).collect();
    for s in &s.material {
        let mut one = section(m, s);
        one["from"] = json!("material");
        sections.push(known(one));
    }
    put("sections", sections.into());
    if !problems.is_empty() {
        put("problems", json!(problems));
    }
    out
}

/// The attributes with which a relationship points to things, and which ones.
type Ends<'m> = Vec<(&'static str, Vec<Entity<'m>>)>;

/// The relationships already read, by the number of each one: a storey is tied
/// to thousands of elements by a single one.
type Read<'m> = HashMap<EntityId, Ends<'m>>;

fn ends(rel: Entity<'_>) -> Ends<'_> {
    let mut out = Vec::new();
    for (i, v) in rel.args().iter().enumerate() {
        let Some(name) = rel.attr_name(i) else {
            continue;
        };
        let ids = match v {
            Raw::Ref(id) => vec![*id],
            Raw::List(all) => all.iter().filter_map(Raw::as_ref_id).collect(),
            _ => continue,
        };
        let all: Vec<Entity<'_>> = (ids.into_iter())
            .filter_map(|id| rel.model().entity(id))
            .filter(|e| e.is_a("IfcObjectDefinition"))
            .collect();
        if !all.is_empty() {
            out.push((name, all));
        }
    }
    out
}

/// The ports of an element: an attribute of their own in the older IFC, parts
/// of it since IFC4.
fn ports(e: Entity<'_>) -> Vec<Entity<'_>> {
    let tied = e.referrers_via_name("IfcRelConnectsPortToElement", "RelatedElement");
    let tied = tied
        .into_iter()
        .filter_map(|r| r.get_entity("RelatingPort"));
    let nested = e.referrers_via_name("IfcRelNests", "RelatingObject");
    let nested = nested
        .into_iter()
        .flat_map(|r| r.get_entities("RelatedObjects"));
    let mut out: Vec<Entity<'_>> = Vec::new();
    for p in tied.chain(nested.filter(|p| p.is_a("IfcPort"))) {
        if !out.contains(&p) {
            out.push(p);
        }
    }
    out
}

/// The element a port belongs to.
fn owner(port: Entity<'_>) -> Option<Entity<'_>> {
    let tied = port.referrers_via_name("IfcRelConnectsPortToElement", "RelatingPort");
    let nested = || port.referrers_via_name("IfcRelNests", "RelatedObjects");
    (tied
        .into_iter()
        .find_map(|r| r.get_entity("RelatedElement")))
    .or_else(|| (nested().into_iter()).find_map(|r| r.get_entity("RelatingObject")))
}

fn connections_of<'m>(m: &ModelEntry, e: Entity<'m>, read: &mut Read<'m>) -> Map<String, Value> {
    let is_port = e.is_a("IfcPort");
    let mut found: Vec<Value> = Vec::new();
    let link = |rel: Entity<'_>, mine: &str, theirs: &str, other: Entity<'_>| {
        let mut one = cited(other);
        one.insert("relation".into(), rel.class().into());
        one.insert("relation_id".into(), number(rel.id()));
        one.insert("side".into(), mine.into());
        one.insert("other_side".into(), theirs.into());
        // Which end of each wall or beam meets the other.
        let end = |side: &str| {
            let side = side.strip_suffix("Element")?;
            rel.get_enum(&format!("{side}ConnectionType"))
        };
        for (name, side) in [("end", mine), ("other_end", theirs)] {
            if let Some(v) = end(side) {
                one.insert(name.into(), v.into());
            }
        }
        one
    };
    let mut seen = HashSet::new();
    for (rel, attribute) in e.referenced_by() {
        let joins = rel.is_a("IfcRelConnects") || rel.is_a("IfcRelDecomposes");
        if !joins || !seen.insert((rel.id(), attribute)) {
            continue;
        }
        let Some(mine) = rel.attr_name(attribute as usize) else {
            continue;
        };
        let ends = read.entry(rel.id()).or_insert_with(|| ends(rel));
        // The others on the same side are not tied to this one, and the ports
        // come right below.
        for (theirs, others) in ends.iter().filter(|(theirs, _)| *theirs != mine) {
            for &other in others {
                if other != e && (is_port || !other.is_a("IfcPort")) {
                    found.push(link(rel, mine, theirs, other).into());
                }
            }
        }
    }
    let mut own = Vec::new();
    if !is_port {
        let scale = m.survey.length_scale;
        for p in ports(e) {
            let place = p.get_entity("ObjectPlacement").map(object_placement);
            let place = place.and_then(Result::ok).filter(|_| scale > 0.0);
            let at = place.map(|f| point(m.scene_point(f.w_axis.truncate())));
            let flow = p.get_enum("FlowDirection");
            let mut free = true;
            for (mine, theirs) in [
                ("RelatingPort", "RelatedPort"),
                ("RelatedPort", "RelatingPort"),
            ] {
                for rel in p.referrers_via_name("IfcRelConnectsPorts", mine) {
                    let Some(port) = rel.get_entity(theirs) else {
                        continue;
                    };
                    free = false;
                    let Some(other) = owner(port) else {
                        continue;
                    };
                    let mut one = link(rel, mine, theirs, other);
                    one.insert("port".into(), number(p.id()));
                    one.insert("other_port".into(), number(port.id()));
                    one.insert("at".into(), json!(at));
                    one.insert("flow".into(), json!(flow));
                    found.push(known(one.into()));
                }
            }
            let mut one = cited(p);
            one.insert("at".into(), json!(at));
            one.insert("flow".into(), json!(flow));
            one.insert(
                "way".into(),
                json!(place.map(|f| way(m.scene_way(f.z_axis.truncate())))),
            );
            one.insert("free".into(), free.into());
            own.push(known(one.into()));
        }
    }
    let mut out = cited(e);
    out.insert("connections".into(), found.into());
    out.insert("ports".into(), own.into());
    out
}

fn mesh_of(world: impl Fn(Vec3) -> DVec3, el: &ElementMesh) -> (Value, Value) {
    let meshes = el.parts.iter().map(|part| {
        // On the screen each triangle has its own corners; here the neighbors
        // share them, which is what tells an edge from a corner.
        let mut number: HashMap<[i64; 3], usize> = HashMap::new();
        let mut points = Vec::new();
        let place: Vec<usize> = (part.positions.iter())
            .map(|p| {
                let p = world(Vec3::from(*p));
                let key = p.to_array().map(|v| (v * 1e4).round() as i64);
                *number.entry(key).or_insert_with(|| {
                    points.push(json!(key.map(|v| v as f64 / 1e4)));
                    points.len()
                })
            })
            .collect();
        let triangles: Vec<Value> = (part.indices.as_chunks::<3>().0.iter())
            .map(|t| t.map(|i| place[i as usize]))
            // Thinner than what is told apart.
            .filter(|[a, b, c]| a != b && b != c && a != c)
            .map(|t| json!(t))
            .collect();
        let (color, alpha) = color(part.color);
        known(json!({
            "color": color, "alpha": alpha, "points": points, "triangles": triangles,
        }))
    });
    let lines = el.lines.iter().map(|l| {
        let points: Vec<Value> = (l.points.iter())
            .map(|p| point(world(Vec3::from(*p))))
            .collect();
        json!({ "color": color(l.color).0, "points": points })
    });
    (meshes.collect(), lines.collect())
}

impl Facts<'_> {
    /// The entities asked for, and the ones that do not exist.
    fn chosen_by(&self, chosen: &Chosen) -> Result<(Vec<ElemKey>, Vec<String>), String> {
        let scene = self.scene;
        let mut missing = Vec::new();
        if let Some(class) = &chosen.class {
            let models: Vec<&ModelEntry> = match &chosen.model {
                Some(n) => (models_called(scene, n, |_| true).into_iter())
                    .map(|k| &scene.models[k])
                    .collect(),
                None => scene.active().collect(),
            };
            if models.is_empty() {
                return Err(match &chosen.model {
                    Some(m) => t!("act-no-model", m = m),
                    None => t!("no-model-open").into(),
                });
            }
            let exists = |m: &&ModelEntry| {
                (m.model.schema().entity_idx(class)).is_some()
                    || (m.model.unknown_classes().iter())
                        .any(|(c, _)| c.eq_ignore_ascii_case(class))
            };
            if !models.iter().any(exists) {
                return Err(t!("data-no-class", class = class));
            }
            let keys = (models.iter()).flat_map(|m| {
                let all = m.model.instances_of(class, true).into_iter();
                all.map(|e| ElemKey {
                    model: m.id,
                    id: e.id(),
                })
            });
            return Ok((keys.collect(), missing));
        }
        let found = Target::Refs(chosen.refs.clone()).find(scene, self.view)?;
        let mut keys: Vec<ElemKey> = (found.items.iter())
            .filter_map(|&i| scene.key_of(i))
            .collect();
        if !found.missing.is_empty() {
            let mut left: HashSet<String> = found.missing.into_iter().collect();
            for r in &chosen.refs {
                let Some(name) = left.take(&r.label()) else {
                    continue;
                };
                let others = undrawn(scene, r, true);
                if others.is_empty() {
                    missing.push(name);
                }
                keys.extend(others);
            }
        }
        if keys.is_empty() {
            return Err(t!("act-not-found", names = missing.join(", ")));
        }
        Ok((keys, missing))
    }

    /// One item for each entity asked for, with the model it is from.
    fn each<'s>(
        &'s self,
        keys: &[ElemKey],
        missing: Vec<String>,
        page: Page,
        show: impl Fn(&'s ModelEntry, Entity<'s>) -> Map<String, Value>,
    ) -> Outcome {
        let names = model_names(self.scene);
        let models: BTreeMap<_, _> = (self.scene.models.iter().zip(&names))
            .map(|(m, name)| (m.id, (m, name)))
            .collect();
        let mut data = whole(keys, page, |k| {
            let Some((m, name)) = models.get(&k.model) else {
                return Value::Null;
            };
            let Some(e) = m.model.entity(k.id) else {
                return Value::Null;
            };
            let mut one = show(m, e);
            if names.len() > 1 {
                one.insert("model".into(), json!(name));
            }
            one.into()
        })?;
        if !missing.is_empty() {
            data["missing"] = json!(missing);
        }
        Ok(Reply::new(elements(keys.len()), data))
    }

    pub(super) fn entities(&self, chosen: &Chosen, used_by: bool, page: Page) -> Outcome {
        let (keys, missing) = self.chosen_by(chosen)?;
        self.each(&keys, missing, page, |_, e| entity_data(e, used_by))
    }

    pub(super) fn axes(&self, chosen: &Chosen, page: Page) -> Outcome {
        let (keys, missing) = self.chosen_by(chosen)?;
        // Before calculating any of them.
        let n = asked_of(keys.len(), page)?;
        let mut asked: BTreeMap<_, Vec<EntityId>> = BTreeMap::new();
        for k in keys.iter().skip(page.offset).take(n) {
            asked.entry(k.model).or_default().push(k.id);
        }
        let mut all: HashMap<ElemKey, Skeleton> = HashMap::new();
        for m in &self.scene.models {
            let Some(ids) = asked.get(&m.id) else {
                continue;
            };
            let read = skeletons(&m.model, ids);
            let keys = ids.iter().map(|&id| ElemKey { model: m.id, id });
            all.extend(keys.zip(read));
        }
        let none = Skeleton::default();
        self.each(&keys, missing, page, |m, e| {
            let key = ElemKey {
                model: m.id,
                id: e.id(),
            };
            axes_of(m, e, all.get(&key).unwrap_or(&none))
        })
    }

    pub(super) fn connections(&self, chosen: &Chosen, page: Page) -> Outcome {
        let (keys, missing) = self.chosen_by(chosen)?;
        let read: RefCell<BTreeMap<_, Read<'_>>> = RefCell::default();
        self.each(&keys, missing, page, |m, e| {
            let mut read = read.borrow_mut();
            connections_of(m, e, read.entry(m.id).or_default())
        })
    }

    pub(super) fn geometry(&self, chosen: &Chosen, page: Page) -> Outcome {
        let (keys, missing) = self.chosen_by(chosen)?;
        let scene = self.scene;
        let drawn = |k: &ElemKey| scene.global_of(*k).map(|i| &scene.geometry.elements[i]);
        let triangles: usize = (keys.iter().skip(page.offset).take(page.limit))
            .filter_map(drawn)
            .map(ElementMesh::triangle_count)
            .sum();
        if triangles > MAX_TRIANGLES {
            return Err(t!(
                "data-too-many-triangles",
                n = triangles,
                max = MAX_TRIANGLES
            ));
        }
        let mut problems: HashMap<ElemKey, Vec<String>> = HashMap::new();
        for m in &scene.models {
            for f in &m.failures {
                let key = ElemKey {
                    model: m.id,
                    id: f.product,
                };
                problems.entry(key).or_default().push(f.error.to_string());
            }
        }
        let world = |p: Vec3| scene.geometry.origin + p.as_dvec3();
        self.each(&keys, missing, page, |m, e| {
            let mut out = cited(e);
            let key = ElemKey {
                model: m.id,
                id: e.id(),
            };
            let (meshes, lines) = match drawn(&key) {
                Some(el) => mesh_of(world, el),
                None => (json!([]), json!([])),
            };
            out.insert("meshes".into(), meshes);
            out.insert("lines".into(), lines);
            if let Some(all) = problems.get(&key) {
                out.insert("problems".into(), json!(all));
            }
            out
        })
    }

    /// How each model was set up: units, where it is and the grid.
    pub(super) fn setup(&self, model: Option<&str>) -> Outcome {
        let scene = self.scene;
        let chosen: Vec<usize> = match model {
            Some(n) => models_called(scene, n, |_| true),
            None => (0..scene.models.len())
                .filter(|&k| !scene.models[k].reference)
                .collect(),
        };
        if chosen.is_empty() {
            return Err(match model {
                Some(m) => t!("act-no-model", m = m),
                None => t!("no-model-open").into(),
            });
        }
        let names = model_names(scene);
        let items: Vec<Value> = (chosen.iter())
            .map(|&k| set_up(&scene.models[k], &names[k]))
            .collect();
        let text = names_of(&chosen, &names);
        Ok(Reply::new(
            text,
            json!({ "total": items.len(), "items": items }),
        ))
    }
}

fn names_of(chosen: &[usize], names: &[String]) -> String {
    let all: Vec<&str> = chosen.iter().map(|&k| names[k].as_str()).collect();
    all.join(", ")
}

fn set_up(m: &ModelEntry, name: &str) -> Value {
    let units: Map<String, Value> = (m.model.units().declared().into_iter())
        .map(|(kind, symbol, to_si)| {
            let one = json!({
                "symbol": symbol,
                "to_si": to_si.map(|c| c.scale),
                "plus": to_si.map(|c| c.offset).filter(|o| *o != 0.0),
            });
            (kind.to_owned(), known(one))
        })
        .collect();
    let survey = &m.survey;
    let map = survey.map.as_ref().map(|map| {
        known(json!({
            "crs": map.crs,
            "eastings": map.eastings,
            "northings": map.northings,
            "height": map.height,
            "rotation_deg": round(map.rotation.to_degrees(), 9),
        }))
    });
    let site = survey.site.as_ref().map(|s| {
        known(json!({
            "latitude": s.latitude, "longitude": s.longitude, "elevation": s.elevation,
        }))
    });
    // In the scene, where the model may be turned.
    let north = survey.true_north.as_ref().map(|n| {
        let v = m.scene_way(DVec3::new(n.angle.sin(), n.angle.cos(), 0.0));
        way(v)
    });
    let grid: Vec<Value> = (survey.grid_axes.iter())
        .map(|a| {
            let at = |p: DVec3| point(m.placement.transform_point3(p));
            json!({ "name": a.tag, "start": at(a.start), "end": at(a.end) })
        })
        .collect();
    known(json!({
        "model": name,
        "schema": m.model.declared_schema(),
        "length_to_m": survey.length_scale,
        "units": units,
        "map": map,
        "site": site,
        "true_north": north,
        "grid": grid,
    }))
}

#[cfg(test)]
#[path = "data_tests.rs"]
mod tests;
