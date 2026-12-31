//! Federated scene (several IFC models in the same coordinate system), saved
//! selection sets and view state (selection, visibility, X-Ray).
//!
//! The elements of all models are kept in a single list
//! (`Scene::geometry.elements`); the "global index" of an element is its
//! position in that list. Renderer, picking, search and colors work on it
//! without knowing about models. To identify an element in a stable way (for
//! example in selection sets), [`ElemKey`] is used: model + id.

use clareza_i18n::t;
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use clareza_federation::{AxesError, AxesFit, GridAxis, ModelSurvey};
use clareza_geometry::style::{ColorOrigin, color_origins};
use clareza_geometry::{
    BuildProgress, ElementMesh, GeomFailure, ModelGeometry, build_model_with_progress,
};
use clareza_model::spatial::SpatialTree;
use clareza_model::{ElementInfo, Entity, EntityId, IfcModel, SpatialNode, display, signed};
use glam::{DAffine3, DMat3, DVec3, Vec3};
use rayon::prelude::*;

use crate::coordinates::Place;
use crate::disk::Stamp;
use crate::index::{ElementIndex, Shape};
use crate::repair::{self, Group};
use crate::rooms;
use crate::taken::{Moves, Taken};

/// State bits per element (the same as in the app's shader).
pub const STATE_HIDDEN: u32 = 1;
pub const STATE_SELECTED: u32 = 2;
pub const STATE_GHOST: u32 = 4;

/// Identifier of a model in the session (does not change when others are
/// removed).
pub type ModelId = u32;

/// Element of a specific model: the same `#123` exists in several files.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ElemKey {
    pub model: ModelId,
    pub id: EntityId,
}

/// Named set of elements saved by the user.
#[derive(Debug, Clone, PartialEq)]
pub struct SelectionSet {
    pub name: String,
    pub elements: Vec<ElemKey>,
}

/// Result of reading a file (done in the background), before it goes into the
/// scene.
pub struct LoadedModel {
    pub path: PathBuf,
    pub model: IfcModel,
    pub geometry: ModelGeometry,
    pub meshless: Meshless,
    pub tree: SpatialTree,
    pub index: ElementIndex,
    pub survey: ModelSurvey,
    pub load_time: Duration,
    /// The version that was read.
    pub disk: Option<Stamp>,
}

/// Elements without a mesh of their own → their parts that have a mesh. A
/// curtain wall is drawn by its panels; an opening has nothing to draw (empty
/// list).
pub type Meshless = HashMap<EntityId, Vec<EntityId>>;

/// Appends to the geometry, without a mesh, the elements and spaces that have
/// none, so that the table, rules, IDS and search see them too.
fn add_meshless(model: &IfcModel, geometry: &mut ModelGeometry) -> Meshless {
    let drawn: HashSet<EntityId> = geometry.elements.iter().map(|e| e.id).collect();
    let mut out = Meshless::new();
    for class in ["IfcElement", "IfcSpace"] {
        for e in model.instances_of(class, true) {
            if drawn.contains(&e.id()) || e.is_a("IfcFeatureElementSubtraction") {
                continue;
            }
            geometry.elements.push(ElementMesh {
                id: e.id(),
                class: e.class().to_string(),
                parts: Vec::new(),
                lines: Vec::new(),
                default_visible: !e.is_a("IfcSpace"),
                far_away: false,
                bounds: EMPTY_BOX,
            });
            out.insert(e.id(), drawn_parts(e, &drawn));
        }
    }
    out
}

/// The parts of an element, and the parts of these, that have a mesh.
pub(crate) fn drawn_parts(whole: Entity<'_>, drawn: &HashSet<EntityId>) -> Vec<EntityId> {
    let mut parts = Vec::new();
    let mut seen = HashSet::from([whole.id()]);
    let mut stack = vec![whole];
    while let Some(e) = stack.pop() {
        for inv in ["IsDecomposedBy", "IsNestedBy"] {
            for rel in e.inverse(inv) {
                for child in rel.get_entities("RelatedObjects") {
                    if seen.insert(child.id()) {
                        if drawn.contains(&child.id()) {
                            parts.push(child.id());
                        }
                        stack.push(child);
                    }
                }
            }
        }
    }
    parts
}

/// Box of anything with no mesh and no parts: does not change the union with
/// others.
const EMPTY_BOX: ([f32; 3], [f32; 3]) = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);

/// The box of something without a mesh is that of its parts. `elements` is the
/// range of a model and `local` gives the position of each element in it.
pub(crate) fn box_meshless(
    elements: &mut [ElementMesh],
    meshless: &Meshless,
    local: impl Fn(EntityId) -> Option<usize>,
) {
    for (&id, parts) in meshless {
        let (mut lo, mut hi) = (Vec3::INFINITY, Vec3::NEG_INFINITY);
        for i in parts.iter().filter_map(|&p| local(p)) {
            lo = lo.min(elements[i].bounds.0.into());
            hi = hi.max(elements[i].bounds.1.into());
        }
        if let Some(i) = local(id) {
            elements[i].bounds = (lo.to_array(), hi.to_array());
        }
    }
}

/// Stage of reading a file, to show progress.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoadStage {
    Reading,
    Geometry,
    Indexing,
}

/// Reading progress, shared with the UI.
#[derive(Debug, Default)]
pub struct LoadProgress {
    stage: AtomicU8,
    pub geometry: BuildProgress,
}

impl LoadProgress {
    pub fn stage(&self) -> LoadStage {
        match self.stage.load(Ordering::Relaxed) {
            0 => LoadStage::Reading,
            1 => LoadStage::Geometry,
            _ => LoadStage::Indexing,
        }
    }

    fn set_stage(&self, s: LoadStage) {
        self.stage.store(s as u8, Ordering::Relaxed);
    }

    /// Approximate fraction of the total (0..1): geometry weighs the most.
    pub fn fraction(&self) -> f32 {
        match self.stage() {
            LoadStage::Reading => 0.0,
            LoadStage::Geometry => {
                let total = self.geometry.total.load(Ordering::Relaxed).max(1);
                let done = self.geometry.done.load(Ordering::Relaxed);
                0.1 + 0.8 * done as f32 / total as f32
            }
            LoadStage::Indexing => 0.9,
        }
    }

    /// Short description of the current stage.
    pub fn label(&self) -> String {
        match self.stage() {
            LoadStage::Reading => t!("window-reading").into(),
            LoadStage::Geometry => t!(
                "window-geometry",
                done = self.geometry.done.load(Ordering::Relaxed),
                total = self.geometry.total.load(Ordering::Relaxed)
            ),
            LoadStage::Indexing => t!("window-indexing").into(),
        }
    }
}

impl LoadedModel {
    pub fn load(path: PathBuf) -> Result<Self, String> {
        Self::load_with_progress(path, &LoadProgress::default())
    }

    pub fn load_with_progress(path: PathBuf, progress: &LoadProgress) -> Result<Self, String> {
        let t0 = std::time::Instant::now();
        progress.set_stage(LoadStage::Reading);
        let disk = Stamp::of(&path);
        let model = IfcModel::open(&path).map_err(|e| e.to_string())?;
        progress.set_stage(LoadStage::Geometry);
        let mut geometry = build_model_with_progress(&model, Some(&progress.geometry));
        progress.set_stage(LoadStage::Indexing);
        let tree = model.spatial_tree();
        let meshless = add_meshless(&model, &mut geometry);
        let at: HashMap<EntityId, usize> = (geometry.elements.iter().map(|e| e.id))
            .enumerate()
            .map(|(i, id)| (id, i))
            .collect();
        box_meshless(&mut geometry.elements, &meshless, |id| at.get(&id).copied());
        let mut index = ElementIndex::build(&model, &geometry);
        for r in &mut index.records {
            r.shape = match meshless.get(&r.id) {
                None => Shape::Own,
                Some(parts) if parts.is_empty() => Shape::None,
                Some(_) => Shape::Parts,
            };
        }
        let survey = ModelSurvey::of(&model);
        Ok(Self {
            path,
            model,
            geometry,
            meshless,
            tree,
            index,
            survey,
            load_time: t0.elapsed(),
            disk,
        })
    }
}

pub use clareza_model::Discipline;

/// Initial color of each model, by opening order.
const MODEL_COLORS: [[u8; 4]; 8] = [
    [66, 133, 244, 255],
    [234, 134, 40, 255],
    [52, 168, 83, 255],
    [219, 68, 55, 255],
    [156, 104, 210, 255],
    [32, 178, 190, 255],
    [214, 112, 180, 255],
    [175, 160, 50, 255],
];

/// How the models are positioned relative to each other.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AlignMode {
    /// The file's own coordinates (shared coordinates).
    #[default]
    File,
    /// Map coordinates (`IfcMapConversion`, `IfcRigidOperation`); models
    /// without georeferencing stay in file coordinates.
    Georef,
}

impl AlignMode {
    pub fn label(self) -> &'static str {
        match self {
            AlignMode::File => t!("align-file"),
            AlignMode::Georef => t!("align-georef"),
        }
    }
}

/// Farther than this from the scene origin (m), `f32` positions lose precision:
/// 0.06 mm at 1 km, 2 mm at 20 km, half a meter at 7,000 km.
const FAR: f64 = 1000.0;

/// Manual adjustment of a model, applied after the automatic alignment.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ManualAdjust {
    /// Offset (m).
    pub offset: DVec3,
    /// Rotation in plan around the pivot (degrees, counterclockwise).
    pub rotation_deg: f64,
}

impl ManualAdjust {
    pub fn is_identity(&self) -> bool {
        self.offset == DVec3::ZERO && self.rotation_deg == 0.0
    }
}

/// Model inside the scene.
pub struct ModelEntry {
    pub id: ModelId,
    /// File name, for display.
    pub name: String,
    pub discipline: Discipline,
    /// Color used in the "Colors by model" mode.
    pub color: [u8; 4],
    /// Turned off in the Models tab: no element shows up or can be clicked.
    pub visible: bool,
    /// Previous revision, opened only for comparison: left out of clash, IDS,
    /// integrity, table and search.
    pub reference: bool,
    pub path: PathBuf,
    /// The version of the file that was read or written here.
    pub disk: Option<Stamp>,
    /// Shared so that IDS, integrity and clash can run in the background
    /// without copying the model.
    pub model: Arc<IfcModel>,
    pub tree: SpatialTree,
    /// The model's own origin (meters, file coordinates).
    pub origin: DVec3,
    /// Declared units, georeferencing, storeys and grid axes.
    pub survey: ModelSurvey,
    pub adjust: ManualAdjust,
    /// What the adjustment turns around (m, file coordinates): the center of the
    /// model when it was opened. Another reading of the file, with another
    /// center, stays in the same place.
    pub pivot: DVec3,
    /// Transform already applied to the geometry: file (m) → scene (m, before
    /// subtracting the scene origin).
    pub placement: DAffine3,
    /// How far the edits moved the whole model from where it was read: file (m)
    /// → file (m).
    moved: DAffine3,
    /// Meshes as they were read, relative to `origin`, while the model is far
    /// from the scene origin: the ones in the scene are rounded, and a model
    /// brought closer needs the exact ones.
    pub(crate) exact: Option<Vec<ElementMesh>>,
    /// What the edits took out, from the first to the last.
    pub(crate) taken: Vec<Taken>,
    pub failures: Vec<GeomFailure>,
    pub triangles: usize,
    pub load_time: Duration,
    /// Range of its elements in the global list.
    pub range: Range<usize>,
    /// `EntityId` → global index.
    pub geometry_index: HashMap<EntityId, usize>,
    pub meshless: Meshless,
}

impl ModelEntry {
    /// Another window or program saved the file since it was read or written
    /// here.
    pub fn changed_on_disk(&self) -> bool {
        Stamp::is_old(self.disk, &self.path)
    }

    /// The file now has the model in another place, and the scene stays as it
    /// is.
    fn follow(&mut self, moved: DAffine3) {
        if moved == self.moved {
            return;
        }
        let step = moved * self.moved.inverse();
        let origin = step.transform_point3(self.origin);
        if let Some(read) = &mut self.exact {
            transform_elements(read, step, self.origin, origin);
        }
        self.origin = origin;
        self.pivot = step.transform_point3(self.pivot);
        self.placement *= step.inverse();
        self.moved = moved;
    }
}

/// All open models.
#[derive(Default)]
pub struct Scene {
    pub models: Vec<ModelEntry>,
    /// Elements of all models, relative to `geometry.origin`.
    pub geometry: ModelGeometry,
    /// Search index of all elements (same order as the geometry).
    pub index: ElementIndex,
    pub align_mode: AlignMode,
    next_id: ModelId,
    changes: u64,
    fixes: FixCache,
    pub(crate) moves: Option<Moves>,
}

/// What the integrity check found in each model since the last change.
type FixCache = Mutex<(u64, HashMap<ModelId, Arc<Vec<Group>>>)>;

/// Part of the spatial structure: site, building, storey, bridge, zone…
pub fn is_spatial(model: &IfcModel, id: EntityId) -> bool {
    let is = |class| model.entity(id).is_some_and(|e| e.is_a(class));
    is("IfcSpatialElement") || is("IfcSpatialStructureElement")
}

impl Scene {
    /// Properties and quantities of the open models. The ones only a previous
    /// revision has are left out.
    pub fn properties(&self) -> Cow<'_, [(String, String)]> {
        let all = &self.index.pset_keys;
        if self.models.iter().all(|m| !m.reference) {
            return Cow::Borrowed(all);
        }
        let used: HashSet<(&str, &str)> = (self.active())
            .flat_map(|m| &self.index.records[m.range.clone()])
            .flat_map(|r| r.props.iter().map(|(set, prop, _)| (&**set, &**prop)))
            .collect();
        let used = |(set, prop): &&(String, String)| used.contains(&(&**set, &**prop));
        Cow::Owned(all.iter().filter(used).cloned().collect())
    }

    /// The integrity findings of a model and their fixes. Checking a large file
    /// takes a while, and the list is read page by page.
    pub fn fixes(&self, m: &ModelEntry) -> Arc<Vec<Group>> {
        let read = || {
            let report = clareza_integrity::check(&m.model);
            let unused = clareza_clean::unused(&m.model);
            Arc::new(repair::groups(&m.model, &report, &unused))
        };
        let Ok(mut cache) = self.fixes.lock() else {
            return read();
        };
        if cache.0 != self.changes {
            *cache = (self.changes, HashMap::new());
        }
        cache.1.entry(m.id).or_insert_with(read).clone()
    }

    /// Where an element can be: sites, buildings, storeys and rooms, in the
    /// order of the tree.
    pub fn containers(&self, mid: ModelId) -> Vec<(EntityId, String)> {
        let Some(m) = self.model(mid) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        let scale = m.model.units().length_scale;
        fn walk(n: &SpatialNode, depth: usize, scale: f64, out: &mut Vec<(EntityId, String)>) {
            if n.is_spatial && n.class != "IfcProject" {
                let indent = "  ".repeat(depth.saturating_sub(1));
                let elev = n
                    .elevation
                    .map(|z| {
                        format!(
                            " ({})",
                            display::chosen(display::Kind::Length, z * scale)
                                .unwrap_or_else(|| signed(z, 2))
                        )
                    })
                    .unwrap_or_default();
                out.push((n.id, format!("{indent}{} [{}]{elev}", n.label(), n.class)));
            }
            for c in &n.children {
                if c.is_spatial {
                    walk(c, depth + 1, scale, out);
                }
            }
        }
        if let Some(root) = &m.tree.root {
            walk(root, 0, scale, &mut out);
        }
        out
    }

    /// What depends on the elements is out of date.
    pub fn touch(&mut self) {
        self.changes += 1;
    }

    /// A different number: a model was added, removed or changed since then.
    pub fn changes(&self) -> u64 {
        self.changes
    }

    pub fn is_empty(&self) -> bool {
        self.models.is_empty()
    }

    /// Appends a model at the end; the scene origin is that of the first model
    /// opened.
    pub fn add(&mut self, loaded: LoadedModel) -> ModelId {
        let id = self.next_id;
        self.next_id += 1;
        let entry = self.insert(self.models.len(), id, loaded);
        entry.discipline = Discipline::guess(&entry.path);
        entry.color = MODEL_COLORS[id as usize % MODEL_COLORS.len()];
        self.link_rooms();
        id
    }

    /// Rebuilds the links between spaces, doors, windows and glazing, which may
    /// be in different files. A revision opened for comparison links only to
    /// itself.
    pub fn link_rooms(&mut self) {
        self.changes += 1;
        let (old, open): (Vec<&ModelEntry>, Vec<&ModelEntry>) =
            self.models.iter().partition(|m| m.reference);
        let (elements, origin) = (&self.geometry.elements, self.geometry.origin);
        for files in std::iter::once(open).chain(old.into_iter().map(|m| vec![m])) {
            rooms::link(&mut self.index.records, elements, origin, &files);
        }
    }

    /// From each element of model `id` to the same element in `other`, another
    /// reading of it. The GlobalId is what counts: `#123` changes with each
    /// export, and only decides among those that have no GlobalId or repeat it.
    pub fn correspondence(&self, id: ModelId, other: &LoadedModel) -> HashMap<EntityId, EntityId> {
        let Some(m) = self.model(id) else {
            return HashMap::new();
        };
        let (mut by_id, mut by_guid) = (HashMap::new(), HashMap::new());
        for r in &other.index.records {
            by_id.insert(r.id, r);
            if !r.guid.is_empty() {
                by_guid.entry(r.guid.as_str()).or_insert(r.id);
            }
        }
        (self.index.records[m.range.clone()].iter())
            .filter_map(|r| {
                let same = (by_id.get(&r.id))
                    .filter(|n| n.guid == r.guid && n.class == r.class)
                    .map(|n| n.id);
                Some((
                    r.id,
                    same.or_else(|| by_guid.get(r.guid.as_str()).copied())?,
                ))
            })
            .collect()
    }

    /// Replaces a model with the new reading of the same file, keeping id,
    /// position, color, discipline and visibility. Returns the old and new
    /// global ranges (to adjust selection and visibility).
    pub fn replace(
        &mut self,
        id: ModelId,
        loaded: LoadedModel,
    ) -> Option<(Range<usize>, Range<usize>)> {
        let pos = self.models.iter().position(|m| m.id == id)?;
        let (discipline, color, visible, reference, adjust) = {
            let m = &self.models[pos];
            let adjust = (m.adjust, m.pivot);
            (m.discipline, m.color, m.visible, m.reference, adjust)
        };
        let old = self.remove_at(pos);
        let entry = self.insert_adjusted(pos, id, loaded, Some(adjust));
        entry.discipline = discipline;
        entry.color = color;
        entry.visible = visible;
        entry.reference = reference;
        let new = entry.range.clone();
        self.link_rooms();
        Some((old, new))
    }

    /// Updates the [`IfcModel`], the spatial tree, the survey and the search
    /// index of a model after editing information, without rebuilding the 3D
    /// geometry. The elements that left it, or came back, do so here too
    /// ([`Self::take_moves`]).
    pub fn update_model_metadata(
        &mut self,
        id: ModelId,
        new_model: impl Into<Arc<IfcModel>>,
        moved: DAffine3,
    ) -> bool {
        let new_model = new_model.into();
        let Some(pos) = self.models.iter().position(|m| m.id == id) else {
            return false;
        };
        self.models[pos].follow(moved);
        self.models[pos].tree = new_model.spatial_tree();
        self.models[pos].survey = ModelSurvey::of(&new_model);
        self.models[pos].model = new_model;
        self.follow_elements(pos);
        let range = self.models[pos].range.clone();
        self.index.refresh_range(range, &self.models[pos].model);
        self.link_rooms();
        true
    }

    /// Writes the values stored in the index again, after switching the
    /// language or the decimal mark.
    pub fn refresh_texts(&mut self) {
        self.fixes = FixCache::default();
        for m in &self.models {
            self.index.refresh_range(m.range.clone(), &m.model);
        }
        self.link_rooms();
    }

    /// Desired transform of a model: automatic alignment (scene mode) and, on
    /// top of it, the manual adjustment.
    pub fn target_placement(
        &self,
        survey: &ModelSurvey,
        pivot: DVec3,
        adjust: &ManualAdjust,
    ) -> DAffine3 {
        let base = self.base_placement(survey);
        let center = base.transform_point3(pivot);
        let manual = DAffine3::from_translation(adjust.offset + center)
            * DAffine3::from_mat3(DMat3::from_rotation_z(adjust.rotation_deg.to_radians()))
            * DAffine3::from_translation(-center);
        manual * base
    }

    /// Where a model should be now.
    pub fn target(&self, m: &ModelEntry) -> DAffine3 {
        self.target_placement(&m.survey, m.pivot, &m.adjust)
    }

    /// Position of the model by the alignment mode, without the manual
    /// adjustment.
    fn base_placement(&self, survey: &ModelSurvey) -> DAffine3 {
        match (self.align_mode, &survey.map) {
            (AlignMode::Georef, Some(map)) => map.transform(),
            _ => DAffine3::IDENTITY,
        }
    }

    /// The point of the scene with these coordinates in the file of the model.
    pub fn point_at(&self, m: &ModelEntry, file: DVec3) -> Vec3 {
        let point = self.base_placement(&m.survey).transform_point3(file);
        (point - self.geometry.origin).as_vec3()
    }

    /// Where a point of the scene is, for the model it belongs to.
    pub fn place_of(&self, m: &ModelEntry, point: Vec3) -> Place {
        let point = self.geometry.origin + point.as_dvec3();
        let file = (self.base_placement(&m.survey).inverse()).transform_point3(point);
        let map = m.survey.map.as_ref().map(|map| map.on_map(file));
        Place { file, map }
    }

    /// The manual adjustment of the model plus a movement: rotates in plan
    /// around the origin of the scene coordinates (radians) and then offsets.
    pub fn moved(&self, m: &ModelEntry, angle: f64, shift: DVec3) -> ManualAdjust {
        let center = self.base_placement(&m.survey).transform_point3(m.pivot);
        let turned = DMat3::from_rotation_z(angle) * (center + m.adjust.offset);
        let offset = turned + shift - center;
        let degrees = m.adjust.rotation_deg + angle.to_degrees();
        ManualAdjust {
            offset,
            rotation_deg: (degrees + 180.0).rem_euclid(360.0) - 180.0,
        }
    }

    /// The manual adjustment that fits `moving` onto `target` by the grid axes
    /// with the same name. In plan only.
    pub fn fitted_by_axes(
        &self,
        moving: &ModelEntry,
        target: &ModelEntry,
    ) -> Result<(ManualAdjust, AxesFit), AxesError> {
        let axes = |m: &ModelEntry| {
            let placed = self.target(m);
            m.survey
                .grid_axes
                .iter()
                .map(|a| GridAxis {
                    tag: a.tag.clone(),
                    start: placed.transform_point3(a.start),
                    end: placed.transform_point3(a.end),
                })
                .collect::<Vec<_>>()
        };
        let fit = clareza_federation::fit_axes(&axes(target), &axes(moving))?;
        let adjust = self.moved(moving, fit.motion.angle, fit.motion.shift.extend(0.0));
        Ok((adjust, fit))
    }

    /// Reapplies the alignment of all models (after switching the mode or a
    /// manual adjustment). On a mode switch, the scene origin becomes that of
    /// the first model once aligned. Returns the offset of the scene origin (to
    /// move camera and section along), or `None` if nothing changed.
    pub fn realign(&mut self) -> Option<DVec3> {
        let first = self.models.first()?;
        let old_origin = self.geometry.origin;
        let first_target = self.target(first);
        let new_origin = if first_target.abs_diff_eq(first.placement, 1e-9) {
            old_origin
        } else {
            first_target.transform_point3(first.origin).round()
        };
        let new_origin = if (new_origin - old_origin).length() > 1e4 {
            new_origin
        } else {
            old_origin
        };
        let mut changed = new_origin != old_origin;
        let targets: Vec<DAffine3> = self.models.iter().map(|m| self.target(m)).collect();
        for (m, target) in self.models.iter_mut().zip(targets) {
            let delta = target * m.placement.inverse();
            let moved = !target.abs_diff_eq(m.placement, 1e-9);
            if moved || new_origin != old_origin {
                let placed = &mut self.geometry.elements[m.range.clone()];
                let far = target.transform_point3(m.origin).distance(new_origin) > FAR;
                if far && m.exact.is_none() {
                    let mut read = placed.to_vec();
                    transform_elements(&mut read, m.placement.inverse(), old_origin, m.origin);
                    m.exact = Some(read);
                }
                if let Some(read) = &m.exact {
                    placed.clone_from_slice(read);
                    transform_elements(placed, target, m.origin, new_origin);
                } else {
                    transform_elements(placed, delta, old_origin, new_origin);
                }
                if !far {
                    m.exact = None;
                }
                box_meshless(
                    &mut self.geometry.elements[m.range.clone()],
                    &m.meshless,
                    |id| m.geometry_index.get(&id).map(|i| i - m.range.start),
                );
                m.placement = target;
                changed = true;
            }
        }
        self.geometry.origin = new_origin;
        if changed && self.models.len() > 1 {
            self.link_rooms();
        }
        changed.then_some(old_origin - new_origin)
    }

    /// A model is not where its georeference now puts it: [`Self::realign`] is
    /// still to be called.
    pub fn is_out_of_place(&self) -> bool {
        self.models.iter().any(|m| {
            let target = self.target(m);
            !target.abs_diff_eq(m.placement, 1e-9)
        })
    }

    /// Bounding box of a model, in absolute scene coordinates (m).
    pub fn model_bounds(&self, m: &ModelEntry) -> Option<(DVec3, DVec3)> {
        bounds_of(&self.geometry, m.range.clone()).map(|(lo, hi)| {
            (
                self.geometry.origin + lo.as_dvec3(),
                self.geometry.origin + hi.as_dvec3(),
            )
        })
    }

    /// Checks between the models, as they are positioned now.
    pub fn check(&self) -> Vec<clareza_federation::Finding> {
        let aligned: Vec<clareza_federation::AlignedModel<'_>> = self
            .active()
            .map(|m| clareza_federation::AlignedModel {
                name: &m.name,
                survey: &m.survey,
                transform: m.placement,
                bounds: self.model_bounds(m),
                uses_map: self.align_mode == AlignMode::Georef && m.survey.map.is_some(),
            })
            .collect();
        clareza_federation::check_models(&aligned)
    }

    /// Puts `loaded` at position `pos` of the model list (and at the matching
    /// position of the global list), shifting the following ones.
    fn insert(&mut self, pos: usize, id: ModelId, loaded: LoadedModel) -> &mut ModelEntry {
        self.insert_adjusted(pos, id, loaded, None)
    }

    fn insert_adjusted(
        &mut self,
        pos: usize,
        id: ModelId,
        loaded: LoadedModel,
        adjust: Option<(ManualAdjust, DVec3)>,
    ) -> &mut ModelEntry {
        let LoadedModel {
            path,
            model,
            mut geometry,
            meshless,
            tree,
            mut index,
            survey,
            load_time,
            disk,
        } = loaded;
        let origin = geometry.origin;
        // Without an adjustment, the next one turns around the new center.
        let (adjust, pivot) =
            (adjust.filter(|(a, _)| !a.is_identity())).unwrap_or((ManualAdjust::default(), origin));
        let placement = self.target_placement(&survey, pivot, &adjust);
        if self.models.is_empty() && self.geometry.elements.is_empty() {
            self.geometry = ModelGeometry {
                origin: placement.transform_point3(origin).round(),
                length_scale: 1.0,
                ..Default::default()
            };
            self.index = ElementIndex::default();
        }
        // The meshes arrive relative to the model origin, in file coordinates.
        let away = placement.transform_point3(origin) - self.geometry.origin;
        let exact = (away.length() > FAR).then(|| geometry.elements.clone());
        transform_elements(
            &mut geometry.elements,
            placement,
            origin,
            self.geometry.origin,
        );

        let start = self
            .models
            .get(pos)
            .map_or(self.geometry.elements.len(), |m| m.range.start);
        let len = geometry.elements.len();
        let geometry_index: HashMap<EntityId, usize> = geometry
            .elements
            .iter()
            .enumerate()
            .map(|(i, e)| (e.id, start + i))
            .collect();
        // The boxes of the parts have moved.
        box_meshless(&mut geometry.elements, &meshless, |id| {
            geometry_index.get(&id).map(|i| i - start)
        });
        let triangles = geometry.triangle_count();
        self.geometry
            .elements
            .splice(start..start, geometry.elements.drain(..));
        index.shift(start);
        self.index.insert(start, index);
        for m in &mut self.models[pos..] {
            m.range = m.range.start + len..m.range.end + len;
            for v in m.geometry_index.values_mut() {
                *v += len;
            }
        }
        self.models.insert(
            pos,
            ModelEntry {
                id,
                name: path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                discipline: Discipline::Other,
                color: MODEL_COLORS[0],
                visible: true,
                reference: false,
                path,
                disk,
                model: Arc::new(model),
                tree,
                origin,
                survey,
                adjust,
                pivot,
                placement,
                moved: DAffine3::IDENTITY,
                exact,
                taken: Vec::new(),
                failures: geometry.failures,
                triangles,
                load_time,
                range: start..start + len,
                geometry_index,
                meshless,
            },
        );
        &mut self.models[pos]
    }

    /// Empties the scene without reusing the `ModelId`s already used: a reload
    /// still in progress for a closed model must not land on a new model that
    /// inherited the same id.
    pub fn reset(&mut self) {
        *self = Scene {
            next_id: self.next_id,
            changes: self.changes + 1,
            ..Default::default()
        };
    }

    /// Removes a model and returns the global range it occupied (the indices
    /// after it move back by the size of the range).
    pub fn remove(&mut self, id: ModelId) -> Option<Range<usize>> {
        let pos = self.models.iter().position(|m| m.id == id)?;
        let range = self.remove_at(pos);
        if self.models.is_empty() {
            *self = Scene {
                next_id: self.next_id,
                align_mode: self.align_mode,
                changes: self.changes,
                ..Default::default()
            };
        }
        self.link_rooms();
        Some(range)
    }

    fn remove_at(&mut self, pos: usize) -> Range<usize> {
        let entry = self.models.remove(pos);
        let range = entry.range.clone();
        let len = range.len();
        self.geometry.elements.drain(range.clone());
        self.index.remove_range(range.clone());
        for m in &mut self.models[pos..] {
            m.range = m.range.start - len..m.range.end - len;
            for v in m.geometry_index.values_mut() {
                *v -= len;
            }
        }
        range
    }

    pub fn model_mut(&mut self, id: ModelId) -> Option<&mut ModelEntry> {
        self.models.iter_mut().find(|m| m.id == id)
    }

    /// Global ranges of the models turned off. The project models, without the
    /// previous revisions.
    pub fn active(&self) -> impl Iterator<Item = &ModelEntry> {
        self.models.iter().filter(|m| !m.reference)
    }

    /// Is the element from a previous revision?
    pub fn is_reference(&self, i: usize) -> bool {
        self.model_at(i).is_some_and(|m| m.reference)
    }

    /// [`Meshless`] of all models, in global indices.
    pub fn meshless(&self) -> HashMap<usize, Vec<usize>> {
        self.models
            .iter()
            .flat_map(|m| {
                let at = |id| m.geometry_index.get(id).copied();
                m.meshless.iter().filter_map(move |(id, parts)| {
                    Some((at(id)?, parts.iter().filter_map(at).collect()))
                })
            })
            .collect()
    }

    pub fn hidden_ranges(&self) -> Vec<Range<usize>> {
        self.models
            .iter()
            .filter(|m| !m.visible)
            .map(|m| m.range.clone())
            .collect()
    }

    pub fn model(&self, id: ModelId) -> Option<&ModelEntry> {
        self.models.iter().find(|m| m.id == id)
    }

    /// Model that owns global element `i`.
    pub fn model_at(&self, i: usize) -> Option<&ModelEntry> {
        let pos = self.models.partition_point(|m| m.range.end <= i);
        self.models.get(pos).filter(|m| m.range.contains(&i))
    }

    pub fn key_of(&self, i: usize) -> Option<ElemKey> {
        let m = self.model_at(i)?;
        Some(ElemKey {
            model: m.id,
            id: self.geometry.elements[i].id,
        })
    }

    pub fn global_of(&self, key: ElemKey) -> Option<usize> {
        self.model(key.model)?.geometry_index.get(&key.id).copied()
    }

    /// Global indices of the given elements (those that still exist).
    pub fn globals_of(&self, keys: &[ElemKey]) -> Vec<usize> {
        keys.iter().filter_map(|&k| self.global_of(k)).collect()
    }

    pub fn element_info(&self, key: ElemKey) -> Option<ElementInfo> {
        self.model(key.model)?.model.element_info(key.id)
    }

    /// Where the colors of an element on screen come from.
    pub fn color_origins(&self, key: ElemKey) -> Vec<ColorOrigin> {
        (self.model(key.model))
            .and_then(|m| m.model.entity(key.id))
            .map(color_origins)
            .unwrap_or_default()
    }

    /// Global indices of a node and all its descendants.
    pub fn geometry_of_subtree(&self, model: ModelId, node: &SpatialNode) -> Vec<usize> {
        let Some(m) = self.model(model) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        node.walk(&mut |n| {
            if let Some(&i) = m.geometry_index.get(&n.id) {
                out.push(i);
            }
        });
        out
    }

    pub fn triangle_count(&self) -> usize {
        self.models.iter().map(|m| m.triangles).sum()
    }

    pub fn failure_count(&self) -> usize {
        self.models.iter().map(|m| m.failures.len()).sum()
    }
}

/// View state of a model.
#[derive(Default)]
pub struct ViewState {
    /// Element whose properties are shown.
    pub primary: Option<ElemKey>,
    /// Highlighted elements (geometry indices).
    pub selected: HashSet<usize>,
    pub hidden: HashSet<usize>,
    /// If set, only these stay visible (or opaque, with `focus`).
    pub isolated: Option<HashSet<usize>>,
    /// The isolation is the focus on a clash or change: the rest shows
    /// transparent around it instead of disappearing.
    pub focus: bool,
    pub xray: bool,
    pub show_spaces: bool,
    /// Global ranges of the models turned off in the Models tab.
    pub hidden_models: Vec<Range<usize>>,
    /// Elements of the other revision that the comparison keeps out of view.
    pub superseded: HashSet<usize>,
    /// Elements without a mesh of their own → the parts that draw them.
    pub meshless: HashMap<usize, Vec<usize>>,
    /// When asked to isolate only elements that have nothing to show.
    pub nothing_isolated: Option<std::time::Instant>,
    /// The states need to be sent to the GPU again.
    pub dirty: bool,
}

impl ViewState {
    pub fn select(&mut self, primary: Option<ElemKey>, elements: impl IntoIterator<Item = usize>) {
        self.primary = primary;
        self.selected = elements.into_iter().collect();
        self.dirty = true;
    }

    /// Toggles an element in the selection (Ctrl+click for multiple selection).
    pub fn toggle_select(&mut self, id: ElemKey, geom_idx: usize) {
        if self.selected.remove(&geom_idx) {
            if self.primary == Some(id) {
                self.primary = None;
            }
        } else {
            self.selected.insert(geom_idx);
            self.primary = Some(id);
        }
        self.dirty = true;
    }

    /// The elements and, for those without a mesh, their parts too.
    fn with_parts(&self, indices: impl IntoIterator<Item = usize>) -> HashSet<usize> {
        let mut set: HashSet<usize> = indices.into_iter().collect();
        let parts: Vec<usize> = set
            .iter()
            .filter_map(|i| self.meshless.get(i))
            .flatten()
            .copied()
            .collect();
        set.extend(parts);
        set
    }

    /// There is nothing to show for this element in 3D, not even through parts.
    pub fn is_bare(&self, i: usize) -> bool {
        self.meshless.get(&i).is_some_and(Vec::is_empty)
    }

    /// Level that each part inherits from the element it draws, when it has
    /// none of its own (`levels[i] == 0`).
    pub fn inherited_levels(&self, levels: &[u8]) -> HashMap<usize, u8> {
        let mut out: HashMap<usize, u8> = HashMap::new();
        for (&i, parts) in &self.meshless {
            let Some(&level) = levels.get(i).filter(|&&l| l > 0) else {
                continue;
            };
            for &p in parts {
                if levels.get(p) == Some(&0) {
                    let v = out.entry(p).or_default();
                    *v = level.max(*v);
                }
            }
        }
        out
    }

    pub fn hide_indices(&mut self, indices: impl IntoIterator<Item = usize>) {
        let set = self.with_parts(indices);
        self.hidden.extend(set.iter().copied());
        if let Some(iso) = &mut self.isolated {
            iso.retain(|i| !set.contains(i));
        }
        self.selected.retain(|i| !set.contains(i));
        self.dirty = true;
    }

    /// Isolating only what does not show in 3D would leave the screen empty: in
    /// that case the view stays as it is. Returns whether it isolated.
    fn set_isolated(&mut self, set: HashSet<usize>) -> bool {
        if set.is_empty() {
            return false;
        }
        if set.iter().all(|&i| self.is_bare(i)) {
            self.nothing_isolated = Some(std::time::Instant::now());
            return false;
        }
        self.nothing_isolated = None;
        self.isolated = Some(set);
        self.focus = false;
        self.dirty = true;
        true
    }

    /// Isolates, leaving the rest transparent around. Returns whether it
    /// isolated.
    pub fn focus_indices(&mut self, indices: impl IntoIterator<Item = usize>) -> bool {
        let done = self.isolate_indices(indices);
        self.focus |= done;
        done
    }

    /// Undoes the isolation, if it came from a focus.
    pub fn leave_focus(&mut self) {
        if std::mem::take(&mut self.focus) {
            self.isolated = None;
            self.dirty = true;
        }
    }

    /// Returns whether it isolated.
    pub fn isolate_indices(&mut self, indices: impl IntoIterator<Item = usize>) -> bool {
        let set = self.with_parts(indices);
        let done = self.set_isolated(set);
        if done && let Some(iso) = &self.isolated {
            self.hidden.retain(|i| !iso.contains(i));
        }
        done
    }

    /// Makes sure the elements show up: unhides the hidden ones (and includes
    /// them in the isolation) and turns spaces on if any of them is one.
    pub fn reveal(&mut self, geom: &ModelGeometry, items: &[usize]) {
        self.show_indices(items.iter().copied());
        self.show_spaces |= items
            .iter()
            .any(|&i| geom.elements.get(i).is_some_and(|e| !e.default_visible));
    }

    /// Shows the given elements again (and includes them in the isolation, if
    /// there is one).
    pub fn show_indices(&mut self, indices: impl IntoIterator<Item = usize>) {
        let set = self.with_parts(indices);
        self.hidden.retain(|i| !set.contains(i));
        if let Some(iso) = &mut self.isolated {
            iso.extend(set);
        }
        self.dirty = true;
    }

    /// Makes room for `len` new elements starting at `at` (the following
    /// indices move forward).
    pub fn insert_range(&mut self, at: usize, len: usize) {
        let shift = |set: &mut HashSet<usize>| {
            *set = set
                .iter()
                .map(|&i| if i >= at { i + len } else { i })
                .collect();
        };
        shift(&mut self.selected);
        shift(&mut self.hidden);
        if let Some(iso) = &mut self.isolated {
            shift(iso);
        }
        self.dirty = true;
    }

    fn model_hidden(&self, i: usize) -> bool {
        self.hidden_models.iter().any(|r| r.contains(&i))
    }

    /// Adjusts the indices after the `removed` range left the scene.
    pub fn remove_range(&mut self, removed: Range<usize>) {
        let len = removed.len();
        let remap = |set: &mut HashSet<usize>| {
            *set = set
                .iter()
                .filter(|i| !removed.contains(i))
                .map(|&i| if i >= removed.end { i - len } else { i })
                .collect();
        };
        remap(&mut self.selected);
        remap(&mut self.hidden);
        if let Some(iso) = &mut self.isolated {
            remap(iso);
            if iso.is_empty() {
                self.isolated = None;
                self.focus = false;
            }
        }
        self.dirty = true;
    }

    pub fn show_all(&mut self) {
        self.hidden.clear();
        self.isolated = None;
        self.focus = false;
        self.dirty = true;
    }

    /// Is element `i` visible (and can it be clicked)?
    pub fn is_visible(&self, i: usize, geom: &ModelGeometry) -> bool {
        let base = !self.hidden.contains(&i)
            && !self.model_hidden(i)
            && !self.superseded.contains(&i)
            && (geom.elements[i].default_visible || self.show_spaces);
        let isolated = self.isolated.as_ref().is_none_or(|s| s.contains(&i));
        base && isolated
    }

    /// State vector for the shader.
    pub fn states(&self, geom: &ModelGeometry) -> Vec<u32> {
        let highlighted = self.with_parts(self.selected.iter().copied());
        // With spaces shown, the building around them becomes transparent.
        let rooms = self.show_spaces && geom.elements.iter().any(|e| !e.default_visible);
        (0..geom.elements.len())
            .map(|i| {
                let el = &geom.elements[i];
                let mut s = 0;
                if self.hidden.contains(&i)
                    || self.model_hidden(i)
                    || self.superseded.contains(&i)
                    || (!el.default_visible && !self.show_spaces)
                {
                    s |= STATE_HIDDEN;
                }
                let selected = highlighted.contains(&i);
                if selected {
                    s |= STATE_SELECTED;
                }
                let outside_isolation = self.isolated.as_ref().is_some_and(|iso| !iso.contains(&i));
                if outside_isolation {
                    s |= if self.focus {
                        STATE_GHOST
                    } else {
                        STATE_HIDDEN
                    };
                } else if !self.focus && !selected && (self.xray || (rooms && el.default_visible)) {
                    // X-Ray: only the selection stays opaque.
                    s |= STATE_GHOST;
                }
                s
            })
            .collect()
    }
}

/// Applies the rigid transform `t` to the meshes and lines: each point `p`
/// (relative to `from`) goes to `t(from + p) - to`. Normals rotate along; the
/// boxes are recomputed. Computes in `f64` so as not to lose precision with
/// large coordinates.
pub(crate) fn transform_elements(
    elements: &mut [ElementMesh],
    t: DAffine3,
    from: DVec3,
    to: DVec3,
) {
    let rot = t.matrix3;
    let offset = t.transform_point3(from) - to;
    let identity = rot == DMat3::IDENTITY;
    elements.par_iter_mut().for_each(|el| {
        let mut lo = [f32::INFINITY; 3];
        let mut hi = [f32::NEG_INFINITY; 3];
        let mut place = |p: &mut [f32; 3]| {
            let q = rot * DVec3::from(p.map(f64::from)) + offset;
            *p = q.as_vec3().to_array();
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        };
        for line in &mut el.lines {
            line.points.iter_mut().for_each(&mut place);
        }
        for part in &mut el.parts {
            part.positions.iter_mut().for_each(&mut place);
            if !identity {
                for n in &mut part.normals {
                    let m = (rot * DVec3::from(n.map(f64::from))).normalize_or_zero();
                    *n = m.as_vec3().to_array();
                }
            }
        }
        if lo[0].is_finite() {
            el.bounds = (lo, hi);
        }
    });
}

/// Bounding box of a set of elements. Those stranded kilometers away from the
/// model only count if there are no others.
pub fn bounds_of(
    geom: &ModelGeometry,
    items: impl IntoIterator<Item = usize>,
) -> Option<(Vec3, Vec3)> {
    let mut boxes = [None; 2];
    for i in items {
        let el = &geom.elements[i];
        let (lo, hi) = (Vec3::from(el.bounds.0), Vec3::from(el.bounds.1));
        // With no mesh and no parts, the box is empty.
        if lo.x <= hi.x {
            let b = &mut boxes[usize::from(el.far_away)];
            *b = Some(b.map_or((lo, hi), |(l, h): (Vec3, Vec3)| (l.min(lo), h.max(hi))));
        }
    }
    boxes[0].or(boxes[1])
}

#[cfg(test)]
#[path = "scene_tests.rs"]
pub(crate) mod tests;
