//! `.clz` session (models, alignment, sets and viewpoints) and viewpoints
//! following the BCF model: camera, section planes and components (selection
//! and visibility by GlobalId).
//!
//! Viewpoint coordinates are in the reference frame of the first model (its
//! file coordinates, in meters), as in BCF. That way they remain valid if the
//! alignment mode changes or the scene origin is different on reopening.

use clareza_i18n::t;
use std::collections::HashMap;
use std::path::{Component as PathPart, Path, PathBuf};

use glam::{DAffine3, DVec3, Vec3};
use jiff::tz::TimeZone;
use jiff::{Timestamp, ZonedDateTime};
use serde::{Deserialize, Serialize};

pub use clareza_bcf::{
    ClippingPlane, Component, Components, ModelFrame, OrthogonalCamera, PerspectiveCamera,
    ViewExtras, ViewSetupHints, Viewpoint, Visibility, base64_decode, base64_encode, new_guid,
    now_iso,
};

use crate::camera::OrbitCamera;
use crate::colorize::ColorMode;
use crate::disk::Stamp;
use clareza_model::EntityId;

use crate::model_edits::ModelEdits;
use crate::position;
use crate::scene::{
    AlignMode, Discipline, ElemKey, ManualAdjust, ModelEntry, ModelId, Scene, SelectionSet,
    ViewState, bounds_of,
};
use crate::section::{AxisPlane, SectionMode, SectionState};

pub const FORMAT: &str = "clareza-session";
pub const VERSION: u32 = 1;
pub const EXTENSION: &str = "clz";

/// Contents of the `.clz` file (JSON).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionFile {
    /// The version of the file that was read or written here.
    #[serde(skip)]
    pub disk: Option<Stamp>,
    pub format: String,
    pub version: u32,
    #[serde(default)]
    pub align_mode: AlignMode,
    pub models: Vec<SessionModel>,
    #[serde(default)]
    pub color_mode: ColorMode,
    #[serde(default)]
    pub selection_sets: Vec<SavedSet>,
    #[serde(default)]
    pub viewpoints: Vec<Viewpoint>,
    /// View at the moment the session was saved.
    #[serde(default)]
    pub current_view: Option<Viewpoint>,
    /// IDS rule files loaded in the session.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ids_files: Vec<SessionPath>,
    /// Custom rules, in groups.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rules: Vec<crate::rules::RuleGroup>,
    /// Current clash detection run.
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub clash_round: u32,
    /// Clash test matrix configured in the session.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub clash_tests: Vec<clareza_clash::ClashTest>,
    /// Clash history and status across runs.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub clash_records: Vec<clareza_clash::ClashRecord>,
    /// Latest runs of "Check all".
    #[serde(default, skip_serializing_if = "crate::verify::History::is_empty")]
    pub history: crate::verify::History,
    /// Report sections, filters and identification.
    #[serde(default)]
    pub report: crate::report::Options,
    /// Issues (as in BCF, plus the origin of each one).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub issues: Vec<crate::issues::Issue>,
    /// Columns and filters of the data table.
    #[serde(default)]
    pub table: crate::table::TableConfig,
    /// Units chosen for some properties.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub units: Vec<clareza_model::display::Choice>,
    /// Revision comparison in progress.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compare: Option<SessionCompare>,
}

impl SessionFile {
    /// One with nothing in it.
    pub fn empty() -> Self {
        Self {
            disk: None,
            format: FORMAT.into(),
            version: VERSION,
            align_mode: AlignMode::default(),
            models: Vec::new(),
            color_mode: ColorMode::Original,
            selection_sets: Vec::new(),
            viewpoints: Vec::new(),
            current_view: None,
            ids_files: Vec::new(),
            rules: Vec::new(),
            clash_round: 0,
            clash_tests: Vec::new(),
            clash_records: Vec::new(),
            history: Default::default(),
            report: Default::default(),
            issues: Vec::new(),
            table: Default::default(),
            units: Vec::new(),
            compare: None,
        }
    }
}

/// Revision comparison: the models are positions in `models`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SessionCompare {
    pub old: usize,
    pub new: usize,
    /// The previous one was opened by the comparison (and closes with it).
    #[serde(default)]
    pub opened: bool,
    pub tolerance_mm: f32,
    /// Information that does not count as a change: (property set, property);
    /// empty property = the whole set.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ignored: Vec<(String, String)>,
}

fn is_zero_u32(v: &u32) -> bool {
    *v == 0
}

/// Path saved in the session (relative + absolute as a fallback).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionPath {
    pub path: String,
    #[serde(default)]
    pub absolute: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionModel {
    /// Path relative to the session file (or absolute, if it is on another
    /// drive).
    pub path: String,
    /// Absolute path at the moment the session was saved.
    #[serde(default)]
    pub absolute: String,
    pub discipline: Discipline,
    pub color: [u8; 4],
    #[serde(default = "yes")]
    pub visible: bool,
    /// Manual adjustment (m).
    #[serde(default)]
    pub offset: [f64; 3],
    #[serde(default)]
    pub rotation_deg: f64,
    /// What it turns around, in the coordinates of the file (m).
    #[serde(default)]
    pub pivot: Option<[f64; 3]>,
    /// Where it ends up with the adjustment ([`position::landing`]): a file that
    /// is already there had it written after the session was saved.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub landing: Option<[f64; 4]>,
}

impl SessionModel {
    /// Gives the model that was opened what the session says of it.
    pub fn restore(&self, scene: &mut Scene, id: ModelId, align: AlignMode) {
        let before = std::mem::replace(&mut scene.align_mode, align);
        let landing = scene.model(id).and_then(|m| position::landing(scene, m));
        scene.align_mode = before;
        let Some(m) = scene.model_mut(id) else {
            return;
        };
        m.discipline = self.discipline;
        m.color = self.color;
        m.visible = self.visible;
        m.adjust = ManualAdjust {
            offset: DVec3::from_array(self.offset),
            rotation_deg: self.rotation_deg,
        };
        m.pivot = self.pivot.map_or(m.origin, DVec3::from_array);
        if !m.adjust.is_identity() && position::is_there(landing, self.landing) {
            (m.adjust, m.pivot) = (ManualAdjust::default(), m.origin);
        }
    }
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedSet {
    pub name: String,
    pub elements: Vec<Component>,
}

// ------------------------------------------------------------- reference frame

/// Conversion between the scene (local coordinates, in `f32`, relative to the
/// scene origin) and the reference frame of the first model (file coordinates,
/// m).
struct Frame {
    to_ref: DAffine3,
    from_ref: DAffine3,
}

impl Frame {
    fn of(scene: &Scene) -> Self {
        let placement = scene
            .models
            .first()
            .map_or(DAffine3::IDENTITY, |m| m.placement);
        // local scene → absolute scene → file of the first model
        let local_to_abs = DAffine3::from_translation(scene.geometry.origin);
        let to_ref = placement.inverse() * local_to_abs;
        Self {
            to_ref,
            from_ref: to_ref.inverse(),
        }
    }

    /// Reference frames of all models, relative to the first one (for saving).
    fn frames(scene: &Scene) -> Vec<ModelFrame> {
        let Some(first) = scene.models.first() else {
            return Vec::new();
        };
        scene
            .models
            .iter()
            .map(|m| ModelFrame {
                model: m.name.clone(),
                ref_to_model: (m.placement.inverse() * first.placement).to_cols_array(),
            })
            .collect()
    }

    /// Reference frame of a saved view: by the 1st model of the save that is
    /// open now (and not simply by the 1st in the scene).
    fn for_view(scene: &Scene, frames: &[ModelFrame]) -> Self {
        let local_to_abs = DAffine3::from_translation(scene.geometry.origin);
        for f in frames {
            // Revisions with the same file name: the project one comes first.
            let same = |m: &&crate::scene::ModelEntry| m.name == f.model;
            if let Some(m) = scene
                .active()
                .find(same)
                .or_else(|| scene.models.iter().find(same))
            {
                let ref_to_model = DAffine3::from_cols_array(&f.ref_to_model);
                // reference file → file of M → absolute → local scene
                let from_ref = local_to_abs.inverse() * m.placement * ref_to_model;
                return Self {
                    to_ref: from_ref.inverse(),
                    from_ref,
                };
            }
        }
        Self::of(scene)
    }

    fn point_to_ref(&self, p: Vec3) -> DVec3 {
        self.to_ref.transform_point3(p.as_dvec3())
    }

    fn dir_to_ref(&self, d: Vec3) -> DVec3 {
        self.to_ref
            .transform_vector3(d.as_dvec3())
            .normalize_or_zero()
    }

    fn point_from_ref(&self, p: DVec3) -> Vec3 {
        self.from_ref.transform_point3(p).as_vec3()
    }

    fn dir_from_ref(&self, d: DVec3) -> Vec3 {
        self.from_ref
            .transform_vector3(d)
            .normalize_or_zero()
            .as_vec3()
    }
}

// ------------------------------------------------------- capture and restore

/// GlobalIds of the elements `indices` (no repeats, in stable order).
fn components(scene: &Scene, indices: impl IntoIterator<Item = usize>) -> Vec<Component> {
    let mut out: Vec<Component> = indices
        .into_iter()
        .filter_map(|i| {
            let r = scene.index.records.get(i)?;
            let model = scene.model_at(i).map(|m| m.name.clone());
            Some(Component {
                ifc_guid: r.guid.clone(),
                authoring_tool_id: (r.guid.is_empty() && model.is_some())
                    .then(|| format!("#{}", r.id)),
                originating_system: model,
            })
        })
        .collect();
    out.sort_by(|a, b| {
        (&a.ifc_guid, &a.originating_system, &a.authoring_tool_id).cmp(&(
            &b.ifc_guid,
            &b.originating_system,
            &b.authoring_tool_id,
        ))
    });
    out.dedup();
    out
}

/// Index GlobalId → scene elements (the same GUID may exist in more than one
/// model).
pub struct GuidIndex<'a> {
    /// GUID → (model, global element).
    map: HashMap<&'a str, Vec<(&'a str, usize)>>,
    /// Elements of previous revisions: they only count if there is no other.
    reference: Vec<std::ops::Range<usize>>,
    /// (model, `#id`) → global element, for those without a GUID.
    by_step: HashMap<(&'a str, EntityId), usize>,
}

impl<'a> GuidIndex<'a> {
    pub fn new(scene: &'a Scene) -> Self {
        let mut map: HashMap<&str, Vec<(&str, usize)>> = HashMap::new();
        let mut by_step = HashMap::new();
        for r in &scene.index.records {
            let model = scene.model_at(r.geom_idx).map_or("", |m| m.name.as_str());
            if r.guid.is_empty() {
                by_step.insert((model, r.id), r.geom_idx);
            } else {
                map.entry(r.guid.as_str())
                    .or_default()
                    .push((model, r.geom_idx));
            }
        }
        let reference = scene
            .models
            .iter()
            .filter(|m| m.reference)
            .map(|m| m.range.clone())
            .collect();
        Self {
            map,
            by_step,
            reference,
        }
    }

    /// Elements found and how many components do not exist in the scene.
    pub fn resolve(&self, comps: &[Component]) -> (Vec<usize>, usize) {
        let mut found = Vec::with_capacity(comps.len());
        let mut missing = 0;
        for c in comps {
            let model = c.originating_system.as_deref();
            if c.ifc_guid.is_empty() {
                let id = c
                    .authoring_tool_id
                    .as_deref()
                    .and_then(|t| t.strip_prefix('#'))
                    .and_then(|t| t.parse::<EntityId>().ok());
                match model.zip(id).and_then(|k| self.by_step.get(&k)) {
                    Some(&i) => found.push(i),
                    None => missing += 1,
                }
                continue;
            }
            let Some(v) = self.map.get(c.ifc_guid.as_str()) else {
                missing += 1;
                continue;
            };
            // The one from the saved model, if it is open; otherwise, wherever
            // there is one.
            let own: Vec<usize> = v
                .iter()
                .filter(|(m, _)| Some(*m) == model)
                .map(|&(_, i)| i)
                .collect();
            let mut hits = if own.is_empty() {
                v.iter().map(|&(_, i)| i).collect()
            } else {
                own
            };
            let is_reference = |i: &usize| self.reference.iter().any(|r| r.contains(i));
            if !hits.iter().all(is_reference) {
                hits.retain(|i| !is_reference(i));
            }
            found.extend(hits);
        }
        (found, missing)
    }
}

/// Takes a snapshot of the current view.
pub fn capture(
    title: String,
    scene: &Scene,
    view: &ViewState,
    camera: &OrbitCamera,
    section: &SectionState,
) -> Viewpoint {
    let frame = Frame::of(scene);
    let eye = frame.point_to_ref(camera.eye()).into();
    let dir = frame.dir_to_ref(camera.forward()).into();
    let up = frame.dir_to_ref(camera.up()).into();
    let (perspective_camera, orthogonal_camera) = if camera.ortho {
        let height = 2.0 * camera.distance as f64 * (camera.fov_y as f64 / 2.0).tan();
        (
            None,
            Some(OrthogonalCamera {
                camera_view_point: eye,
                camera_direction: dir,
                camera_up_vector: up,
                view_to_world_scale: height,
                aspect_ratio: None,
            }),
        )
    } else {
        (
            Some(PerspectiveCamera {
                camera_view_point: eye,
                camera_direction: dir,
                camera_up_vector: up,
                field_of_view: (camera.fov_y as f64).to_degrees(),
                aspect_ratio: None,
            }),
            None,
        )
    };

    // Section planes: position and the side that disappears.
    let mut planes = Vec::new();
    let center = (section.box_min + section.box_max) / 2.0;
    let axis = |i: usize| Vec3::AXES[i];
    let mut push = |at: Vec3, clipped: Vec3| {
        planes.push(ClippingPlane {
            location: frame.point_to_ref(at).into(),
            direction: frame.dir_to_ref(clipped).into(),
        })
    };
    match section.mode {
        SectionMode::Off => {}
        SectionMode::Box => {
            for i in 0..3 {
                let mut lo = center;
                lo[i] = section.box_min[i];
                push(lo, -axis(i));
                let mut hi = center;
                hi[i] = section.box_max[i];
                push(hi, axis(i));
            }
        }
        SectionMode::Planes => {
            for (i, p) in section.planes.iter().enumerate().filter(|(_, p)| p.enabled) {
                let mut at = center;
                at[i] = p.position;
                // Normal: keeps `coord <= position`, the positive side
                // disappears.
                push(at, if p.inverted { -axis(i) } else { axis(i) });
            }
        }
    }

    // Selection: the main element first.
    let primary = view.primary.and_then(|k| scene.global_of(k));
    let mut selection = components(scene, primary);
    let first = selection.first().cloned();
    selection.extend(
        components(scene, view.selected.iter().copied())
            .into_iter()
            .filter(|c| first.as_ref() != Some(c)),
    );
    let visibility = match &view.isolated {
        Some(iso) => Visibility {
            default_visibility: false,
            exceptions: components(
                scene,
                iso.iter().copied().filter(|i| !view.hidden.contains(i)),
            ),
            view_setup_hints: hints(view),
        },
        None => Visibility {
            default_visibility: true,
            exceptions: components(scene, view.hidden.iter().copied()),
            view_setup_hints: hints(view),
        },
    };

    Viewpoint {
        guid: new_guid(),
        title,
        created: now_iso(),
        perspective_camera,
        orthogonal_camera,
        clipping_planes: planes,
        components: Components {
            selection,
            visibility,
            ..Default::default()
        },
        clareza: ViewExtras {
            target_distance: Some(camera.distance as f64),
            section_box: section.mode == SectionMode::Box,
            show_box: section.show_box,
            xray: view.xray,
            focus: view.focus,
            frames: Frame::frames(scene),
        },
        ..Default::default()
    }
}

fn hints(view: &ViewState) -> ViewSetupHints {
    ViewSetupHints {
        spaces_visible: view.show_spaces,
        space_boundaries_visible: false,
        openings_visible: true,
    }
}

/// Result of going back to a viewpoint.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Restored {
    /// GUIDs in the view that do not exist in the open models.
    pub missing: usize,
    /// Of those, the ones that were selected.
    pub missing_selected: usize,
    /// The saved camera was outside the model; the elements were framed.
    pub reframed: bool,
}

/// Is the camera in another coordinate system? Bonsai saves its views without
/// undoing the offset it applies to georeferenced models, and the camera ends
/// up kilometers from the model.
fn is_off_model(eye: Vec3, dir: Vec3, ortho: bool, (lo, hi): (Vec3, Vec3)) -> bool {
    let size = (hi - lo).length();
    let to_center = (lo + hi) / 2.0 - eye;
    // In orthographic, pulling back is legitimate; only the sideways deviation
    // counts.
    let away = if ortho {
        to_center.reject_from_normalized(dir)
    } else {
        to_center
    };
    away.length() > size * 10.0 + 1000.0
}

/// Goes back to a viewpoint: camera, section, visibility and selection.
pub fn restore(
    vp: &Viewpoint,
    scene: &Scene,
    view: &mut ViewState,
    camera: &mut OrbitCamera,
    section: &mut SectionState,
) -> Restored {
    let frame = Frame::for_view(scene, &vp.clareza.frames);
    let mut out = Restored::default();
    let guids = GuidIndex::new(scene);
    let (selected, missing) = guids.resolve(&vp.components.selection);
    out.missing += missing;
    out.missing_selected = missing;

    // Camera. The saved view is not that of someone walking.
    if std::mem::take(&mut camera.first_person) {
        camera.reset_fov();
    }
    let cam = match (&vp.perspective_camera, &vp.orthogonal_camera) {
        (Some(p), _) => Some((
            p.camera_view_point,
            p.camera_direction,
            p.camera_up_vector,
            None,
            Some(p.field_of_view),
        )),
        (None, Some(o)) => Some((
            o.camera_view_point,
            o.camera_direction,
            o.camera_up_vector,
            Some(o.view_to_world_scale),
            None,
        )),
        (None, None) => None,
    };
    if let Some((eye, dir, up, ortho_height, fov)) = cam {
        let eye = frame.point_from_ref(eye.into());
        let dir = frame.dir_from_ref(dir.into());
        if dir != Vec3::ZERO {
            camera.ortho = ortho_height.is_some();
            if let Some(fov) = fov {
                camera.fov_y = (fov as f32).clamp(10.0, 120.0).to_radians();
            }
            // Orthographic: the saved height rules (the distance that yields it
            // depends on the current fov, which may have changed since the
            // capture).
            let distance = match (vp.clareza.target_distance, ortho_height) {
                (_, Some(h)) => h as f32 / (2.0 * (camera.fov_y / 2.0).tan()),
                (Some(d), None) => d as f32,
                // Without the distance (view from another program): up to the
                // center of the selection, or of the scene, along the line of
                // sight.
                (None, None) => bounds_of(&scene.geometry, selected.iter().copied())
                    .or_else(|| {
                        let (lo, hi) = scene.geometry.bounds()?;
                        Some((Vec3::from(lo), Vec3::from(hi)))
                    })
                    .map_or(camera.distance, |(lo, hi)| ((lo + hi) / 2.0 - eye).dot(dir)),
            }
            .max(0.05);
            camera.pitch = (-dir.z).clamp(-1.0, 1.0).asin().clamp(-1.55, 1.55);
            // From the top (or bottom), the "up" vector is what tells where the
            // top of the screen points.
            let up = frame.dir_from_ref(up.into());
            let heading = if dir.truncate().length() > 0.01 {
                dir
            } else if dir.z < 0.0 {
                up
            } else {
                -up
            };
            camera.yaw = (-heading.y).atan2(-heading.x);
            camera.distance = distance;
            camera.target = eye + dir * distance;
            let scene_box = scene
                .geometry
                .bounds()
                .map(|(lo, hi)| (Vec3::from(lo), Vec3::from(hi)));
            // Only in views from other programs: the ones made here carry the
            // reference frame.
            if vp.clareza.frames.is_empty()
                && let Some(all) = scene_box
                && is_off_model(eye, dir, camera.ortho, all)
            {
                let (lo, hi) = bounds_of(&scene.geometry, selected.iter().copied()).unwrap_or(all);
                camera.fit(lo, hi);
                out.reframed = true;
            } else {
                camera.scene_radius = camera.scene_radius.max(distance / 50.0);
            }
        }
    }

    // Section.
    let planes: Vec<(usize, f32, bool)> = vp
        .clipping_planes
        .iter()
        .filter_map(|p| {
            let at = frame.point_from_ref(p.location.into());
            let clipped = frame.dir_from_ref(p.direction.into());
            // Dominant axis (Clareza's section is axis-aligned).
            let i = (0..3).max_by(|&a, &b| clipped[a].abs().total_cmp(&clipped[b].abs()))?;
            (clipped[i] != 0.0).then_some((i, at[i], clipped[i] > 0.0))
        })
        .collect();
    if planes.is_empty() {
        section.mode = SectionMode::Off;
    } else if vp.clareza.section_box || planes.len() == 6 {
        section.mode = SectionMode::Box;
        let (mut lo, mut hi) = section.model_bounds;
        for &(i, at, positive_clipped) in &planes {
            if positive_clipped {
                hi[i] = at;
            } else {
                lo[i] = at;
            }
        }
        section.box_min = lo;
        section.box_max = hi;
        section.show_box = vp.clareza.show_box;
    } else {
        section.mode = SectionMode::Planes;
        section.planes = [AxisPlane::default(); 3];
        for &(i, at, positive_clipped) in &planes {
            section.planes[i] = AxisPlane {
                enabled: true,
                position: at,
                inverted: !positive_clipped,
            };
        }
    }
    section.dragging_face = None;

    // Visibility and selection.
    let vis = &vp.components.visibility;
    let (exceptions, missing) = guids.resolve(&vis.exceptions);
    out.missing += missing;
    view.hidden.clear();
    view.isolated = None;
    view.focus = false;
    if vis.default_visibility {
        view.hide_indices(exceptions);
    } else {
        view.isolate_indices(exceptions);
        view.focus = vp.clareza.focus && view.isolated.is_some();
    }
    // Other programs mark spaces as visible in any view, and here that leaves
    // the rest transparent: for a view from another program, spaces appear only
    // if it points at one.
    let ours = vp.clareza.target_distance.is_some();
    let a_room = |i: &usize| !scene.geometry.elements[*i].default_visible;
    view.show_spaces = vis.view_setup_hints.spaces_visible
        && (ours || selected.iter().any(a_room) || view.isolated.iter().flatten().any(a_room));
    view.xray = vp.clareza.xray;
    let primary = selected.first().and_then(|&i| scene.key_of(i));
    view.select(primary, selected);
    view.dirty = true;
    out
}

// ------------------------------------------------------------------ session

/// Aspect ratio (width ÷ height) saved in the camera of a view.
pub fn view_aspect(vp: &Viewpoint) -> Option<f64> {
    vp.perspective_camera
        .as_ref()
        .and_then(|c| c.aspect_ratio)
        .or(vp.orthogonal_camera.as_ref().and_then(|c| c.aspect_ratio))
}

pub fn set_view_aspect(vp: &mut Viewpoint, aspect: f64) {
    if let Some(c) = &mut vp.perspective_camera {
        c.aspect_ratio = Some(aspect);
    }
    if let Some(c) = &mut vp.orthogonal_camera {
        c.aspect_ratio = Some(aspect);
    }
}

/// Selection set → GlobalIds.
pub fn save_set(scene: &Scene, set: &SelectionSet) -> SavedSet {
    SavedSet {
        name: set.name.clone(),
        elements: components(scene, scene.globals_of(&set.elements)),
    }
}

/// GlobalIds → selection set of the open models.
pub fn load_set(scene: &Scene, guids: &GuidIndex<'_>, set: &SavedSet) -> SelectionSet {
    let (found, _) = guids.resolve(&set.elements);
    let elements: Vec<ElemKey> = found.into_iter().filter_map(|i| scene.key_of(i)).collect();
    SelectionSet {
        name: set.name.clone(),
        elements,
    }
}

/// Model as saved in the session (path relative to the session folder `dir`).
/// The adjustment is the one for the file as it is saved: the edits do not go
/// in the session.
pub fn save_model(scene: &Scene, edits: &ModelEdits, m: &ModelEntry, dir: &Path) -> SessionModel {
    let (adjust, pivot) = edits.saved_adjustment(m);
    let moved = !adjust.is_identity();
    let absolute = std::path::absolute(&m.path).unwrap_or_else(|_| m.path.clone());
    let path = relative_path(dir, &absolute).unwrap_or_else(|| absolute.clone());
    SessionModel {
        path: slashes(&path),
        absolute: absolute.display().to_string(),
        discipline: m.discipline,
        color: m.color,
        visible: m.visible,
        offset: adjust.offset.to_array(),
        rotation_deg: adjust.rotation_deg,
        pivot: moved.then(|| pivot.to_array()),
        landing: moved.then(|| position::landing(scene, m)).flatten(),
    }
}

/// Saves a path (e.g. an `.ids` file) relative to the session folder.
pub fn save_path(file: &Path, dir: &Path) -> SessionPath {
    let absolute = std::path::absolute(file).unwrap_or_else(|_| file.to_path_buf());
    let path = relative_path(dir, &absolute).unwrap_or_else(|| absolute.clone());
    SessionPath {
        path: slashes(&path),
        absolute: absolute.display().to_string(),
    }
}

/// Full path, with no `..` in the middle (on Windows): it appears in the window
/// and in the answers to the AI.
fn from_dir(dir: &Path, relative: &str) -> PathBuf {
    let path = dir.join(relative);
    std::path::absolute(&path).unwrap_or(path)
}

/// Where to look for a file saved in [`SessionPath`].
pub fn path_candidates(p: &SessionPath, dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if !p.path.is_empty() {
        out.push(from_dir(dir, &p.path));
    }
    if !p.absolute.is_empty() {
        out.push(PathBuf::from(&p.absolute));
    }
    out
}

/// Where to look for a model file: relative to the session, then the saved
/// absolute path.
pub fn model_candidates(m: &SessionModel, dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if !m.path.is_empty() {
        out.push(from_dir(dir, &m.path));
    }
    if !m.absolute.is_empty() {
        out.push(PathBuf::from(&m.absolute));
    }
    out
}

pub fn read(path: &Path) -> Result<SessionFile, String> {
    let disk = Stamp::of(path);
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let mut file: SessionFile =
        serde_json::from_str(&text).map_err(|e| t!("session-invalid", e = e))?;
    if file.format != FORMAT {
        return Err(t!("session-not-ours").into());
    }
    if file.version > VERSION {
        return Err(t!("session-newer", v = file.version, max = VERSION));
    }
    file.disk = disk;
    Ok(file)
}

pub fn write(path: &Path, file: &SessionFile) -> Result<(), String> {
    let text = serde_json::to_string_pretty(file).map_err(|e| e.to_string())?;
    clareza_step::write_atomic(path, text.as_bytes()).map_err(|e| e.to_string())
}

/// `to` relative to folder `from` (`None` if they are on different drives).
fn relative_path(from: &Path, to: &Path) -> Option<PathBuf> {
    let from = std::path::absolute(from).ok()?;
    let to = std::path::absolute(to).ok()?;
    let a: Vec<PathPart<'_>> = from.components().collect();
    let b: Vec<PathPart<'_>> = to.components().collect();
    if a.first() != b.first() {
        return None;
    }
    let common = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let mut out = PathBuf::new();
    for _ in common..a.len() {
        out.push("..");
    }
    for part in &b[common..] {
        out.push(part.as_os_str());
    }
    Some(out)
}

/// A path saved relative to folder `from`, as seen from folder `to`.
pub(crate) fn moved_path(path: &str, from: &Path, to: &Path) -> String {
    if from == to || path.is_empty() {
        return path.to_owned();
    }
    let full = from_dir(from, path);
    slashes(&relative_path(to, &full).unwrap_or(full))
}

fn slashes(p: &Path) -> String {
    p.to_string_lossy().replace('\\', "/")
}

// --------------------------------------------------------------- helpers

/// How dates are written: what the user chose, or the language's way. A
/// translation with a format that does not exist must not crash the program.
pub fn date_format() -> &'static str {
    let f = clareza_i18n::date_format();
    match jiff::fmt::strtime::format(f, jiff::civil::date(2026, 12, 31)) {
        Ok(_) => f,
        Err(_) => "%Y-%m-%d",
    }
}

/// The date format for someone who is going to type one: "yyyy-mm-dd".
pub fn date_hint() -> String {
    date_format()
        .replace("%d", t!("date-day"))
        .replace("%m", t!("date-month"))
        .replace("%Y", t!("date-year"))
}

/// The computer's date, today.
pub fn today() -> jiff::civil::Date {
    ZonedDateTime::now().date()
}

/// Date and time, in the language.
pub fn date_time(t: &ZonedDateTime) -> String {
    t.strftime(&format!("{} %H:%M", date_format())).to_string()
}

/// ISO 8601 date (UTC) for display, with the time.
pub fn short_date(iso: &str) -> String {
    // Saved in UTC (as in BCF); shown in the computer's time zone.
    if let Ok(t) = iso.parse::<Timestamp>() {
        return date_time(&t.to_zoned_datetime(TimeZone::system()));
    }
    let (Some(date), Some(time)) = (iso.get(0..10), iso.get(11..16)) else {
        return iso.to_owned();
    };
    let p: Vec<&str> = date.split('-').collect();
    match p.as_slice() {
        [y, m, d] => format!("{d}/{m}/{y} {time} UTC"),
        _ => iso.to_owned(),
    }
}

/// RGBA8 → PNG.
pub fn encode_png(width: u32, height: u32, rgba: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, width, height);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut w = enc.write_header().ok()?;
        w.write_image_data(rgba).ok()?;
    }
    Some(out)
}

/// Largest image read (8192 × 8192, 256 MB in memory). The size is just a
/// number written in the file: a few bytes can declare several GB.
const MAX_PIXELS: usize = 1 << 26;

fn reasonable(w: usize, h: usize) -> bool {
    w.checked_mul(h).is_some_and(|n| n <= MAX_PIXELS)
}

/// The size that a PNG says it has.
pub fn png_size(bytes: &[u8]) -> Option<(usize, usize)> {
    let reader = png::Decoder::new(std::io::Cursor::new(bytes)).read_info();
    let (w, h) = reader.ok()?.info().size();
    Some((w as usize, h as usize))
}

/// PNG → `(width, height, RGBA8)`.
pub fn decode_png(bytes: &[u8]) -> Option<(usize, usize, Vec<u8>)> {
    let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
    dec.set_transformations(
        png::Transformations::EXPAND | png::Transformations::ALPHA | png::Transformations::STRIP_16,
    );
    let mut reader = dec.read_info().ok()?;
    let (w, h) = reader.info().size();
    if !reasonable(w as usize, h as usize) {
        return None;
    }
    let mut buf = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buf).ok()?;
    buf.truncate(info.buffer_size());
    let (w, h) = (info.width as usize, info.height as usize);
    match info.color_type {
        png::ColorType::Rgba => Some((w, h, buf)),
        png::ColorType::GrayscaleAlpha => Some((
            w,
            h,
            buf.chunks(2)
                .flat_map(|p| [p[0], p[0], p[0], p[1]])
                .collect(),
        )),
        _ => None,
    }
}

/// Image of a view (PNG or JPEG) → `(width, height, RGBA8)`.
pub fn decode_image(bytes: &[u8]) -> Option<(usize, usize, Vec<u8>)> {
    if !bytes.starts_with(&[0xFF, 0xD8]) {
        return decode_png(bytes);
    }
    let options = zune_jpeg::zune_core::options::DecoderOptions::default()
        .jpeg_set_out_colorspace(zune_jpeg::zune_core::colorspace::ColorSpace::RGBA);
    let cursor = zune_jpeg::zune_core::bytestream::ZCursor::new(bytes);
    let mut dec = zune_jpeg::JpegDecoder::new_with_options(cursor, options);
    dec.decode_headers().ok()?;
    let (w, h) = dec.dimensions()?;
    if !reasonable(w, h) {
        return None;
    }
    let rgba = dec.decode().ok()?;
    (rgba.len() == w * h * 4).then_some((w, h, rgba))
}

/// Thumbnail: crops `rect` (pixels) from the image and shrinks it to fit a
/// width of `max_w` (block averaging).
pub fn thumbnail(
    size: [usize; 2],
    rgba: &[u8],
    rect: [usize; 4],
    max_w: usize,
) -> (usize, usize, Vec<u8>) {
    let [x0, y0, w, h] = rect;
    let w = w.min(size[0].saturating_sub(x0)).max(1);
    let h = h.min(size[1].saturating_sub(y0)).max(1);
    let step = w.div_ceil(max_w).max(1);
    let (tw, th) = ((w / step).max(1), (h / step).max(1));
    let mut out = Vec::with_capacity(tw * th * 4);
    for ty in 0..th {
        for tx in 0..tw {
            let mut acc = [0u32; 4];
            let mut n = 0;
            for y in (y0 + ty * step)..(y0 + (ty + 1) * step).min(size[1]) {
                for x in (x0 + tx * step)..(x0 + (tx + 1) * step).min(size[0]) {
                    let p = (y * size[0] + x) * 4;
                    for k in 0..4 {
                        acc[k] += u32::from(rgba[p + k]);
                    }
                    n += 1;
                }
            }
            let n = n.max(1);
            out.extend(acc.map(|a| (a / n) as u8));
        }
    }
    (tw, th, out)
}

#[cfg(test)]
#[path = "session_tests.rs"]
mod tests;
