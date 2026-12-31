//! View in the BCF model (BCF API field names): camera, clipping planes and
//! components (selection, visibility and colors) by GlobalId.

use glam::DVec3;
use serde::{Deserialize, Serialize};

use crate::topic::Bitmap;

fn yes() -> bool {
    true
}

/// Element referenced by GlobalId (`ifc_guid`, as in BCF).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Component {
    pub ifc_guid: String,
    /// Source model (file name). With two revisions open, the same GUID exists
    /// in both: this picks the right one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub originating_system: Option<String>,
    /// STEP `#id`, for elements without a GlobalId (together with
    /// `originating_system`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub authoring_tool_id: Option<String>,
}

/// Viewpoint in the BCF model, with our own extensions in `clareza`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Viewpoint {
    pub guid: String,
    #[serde(default)]
    pub title: String,
    /// Creation date (ISO 8601, UTC).
    #[serde(default)]
    pub created: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub perspective_camera: Option<PerspectiveCamera>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub orthogonal_camera: Option<OrthogonalCamera>,
    #[serde(default)]
    pub clipping_planes: Vec<ClippingPlane>,
    #[serde(default)]
    pub components: Components,
    /// Lines and images drawn by other programs (only preserved).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lines: Vec<Line>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bitmaps: Vec<Bitmap>,
    #[serde(default)]
    pub clareza: ViewExtras,
    /// Image (PNG or JPEG in base64).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snapshot: Option<String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Point {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

impl From<DVec3> for Point {
    fn from(v: DVec3) -> Self {
        Self {
            x: v.x,
            y: v.y,
            z: v.z,
        }
    }
}

impl From<Point> for DVec3 {
    fn from(p: Point) -> Self {
        DVec3::new(p.x, p.y, p.z)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PerspectiveCamera {
    pub camera_view_point: Point,
    pub camera_direction: Point,
    pub camera_up_vector: Point,
    /// Vertical field of view (degrees).
    pub field_of_view: f64,
    /// Width ÷ height of the view (does not exist in BCF 2.1).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aspect_ratio: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OrthogonalCamera {
    pub camera_view_point: Point,
    pub camera_direction: Point,
    pub camera_up_vector: Point,
    /// Visible height of the view (m).
    pub view_to_world_scale: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aspect_ratio: Option<f64>,
}

/// Clipping plane: `direction` points to the side that disappears (as in BCF).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ClippingPlane {
    pub location: Point,
    pub direction: Point,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Line {
    pub start: Point,
    pub end: Point,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Components {
    #[serde(default)]
    pub selection: Vec<Component>,
    #[serde(default)]
    pub visibility: Visibility,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub coloring: Vec<Coloring>,
}

/// Elements with a color (`RRGGBB` or `AARRGGBB`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Coloring {
    pub color: String,
    pub components: Vec<Component>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Visibility {
    /// `true`: everything visible except the exceptions; `false`: only the
    /// exceptions.
    pub default_visibility: bool,
    #[serde(default)]
    pub exceptions: Vec<Component>,
    #[serde(default)]
    pub view_setup_hints: ViewSetupHints,
}

impl Default for Visibility {
    fn default() -> Self {
        Self {
            default_visibility: true,
            exceptions: Vec::new(),
            view_setup_hints: ViewSetupHints::default(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ViewSetupHints {
    #[serde(default)]
    pub spaces_visible: bool,
    #[serde(default)]
    pub space_boundaries_visible: bool,
    #[serde(default = "yes")]
    pub openings_visible: bool,
}

/// What BCF does not store and Clareza needs to get back to exactly the same
/// view.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ViewExtras {
    /// Distance to the point the camera orbits around (m).
    #[serde(default)]
    pub target_distance: Option<f64>,
    /// The planes form a Section Box (rather than loose planes).
    #[serde(default)]
    pub section_box: bool,
    #[serde(default)]
    pub show_box: bool,
    #[serde(default)]
    pub xray: bool,
    /// What is outside the isolation shows as transparent instead of
    /// disappearing.
    #[serde(default)]
    pub focus: bool,
    /// Reference frames of the models at capture time: the 1st is that of the
    /// saved coordinates; the others lead from it to each model's file. If the
    /// 1st is not open on restore, another model in the list serves as a
    /// bridge.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub frames: Vec<ModelFrame>,
}

impl Viewpoint {
    /// Elements that gave way to others: `to` says which one, if any, takes the
    /// place of each.
    pub fn replace_elements(&mut self, to: impl Fn(&Component) -> Option<Component>) {
        let lists = [
            &mut self.components.selection,
            &mut self.components.visibility.exceptions,
        ];
        let colors = self.components.coloring.iter_mut();
        for list in lists.into_iter().chain(colors.map(|c| &mut c.components)) {
            let mut changed = false;
            for c in list.iter_mut() {
                if let Some(new) = to(c) {
                    *c = new;
                    changed = true;
                }
            }
            if changed {
                let mut seen = Vec::with_capacity(list.len());
                for c in list.drain(..) {
                    if !seen.contains(&c) {
                        seen.push(c);
                    }
                }
                *list = seen;
            }
        }
    }
}

/// Transformation from the saved reference frame to a model's file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModelFrame {
    pub model: String,
    /// `DAffine3::to_cols_array`.
    pub ref_to_model: [f64; 12],
}
