//! Public types of clash detection: test matrix, exclusion rules, findings,
//! status across runs and grouping.

use clareza_i18n::t;
use clareza_model::Discipline;
use clareza_model::display;
use serde::{Deserialize, Serialize};

/// Type of clash check and tolerance/clearance in meters.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ClashKind {
    /// Physical intersection, measured by the overlap region:
    /// there is a clash when it exceeds `tolerance_m` in plan (smallest width)
    /// **and** `vertical_m` in height. Without `vertical_m`, the same tolerance
    /// applies in both directions.
    Hard {
        tolerance_m: f32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        vertical_m: Option<f32>,
    },
    /// Minimum clearance (a distance smaller than `clearance_m` is already a
    /// clash).
    Soft { clearance_m: f32 },
    /// Duplicate elements: same shape in the same place, with the surfaces at
    /// most `tolerance_m` apart at any point.
    Duplicate { tolerance_m: f32 },
}

/// Meters as whole millimeters, for texts.
fn mm(m: f32) -> String {
    display::measure(display::Kind::Length, m.into(), "mm", 0)
}

impl ClashKind {
    /// Hard with the same tolerance in both directions.
    pub fn hard(tolerance_m: f32) -> Self {
        ClashKind::Hard {
            tolerance_m,
            vertical_m: None,
        }
    }

    /// Tolerances (horizontal, vertical) of a Hard test, in meters.
    pub fn hard_tolerances(self) -> Option<(f32, f32)> {
        match self {
            ClashKind::Hard {
                tolerance_m,
                vertical_m,
            } => Some((
                tolerance_m.max(0.0),
                vertical_m.unwrap_or(tolerance_m).max(0.0),
            )),
            ClashKind::Soft { .. } | ClashKind::Duplicate { .. } => None,
        }
    }

    pub fn label(self) -> String {
        match self {
            ClashKind::Hard { .. } => {
                let (h, v) = self.hard_tolerances().unwrap_or_default();
                if (h - v).abs() < 1e-6 {
                    t!("clash-kind-hard", tol = mm(h))
                } else {
                    t!("clash-kind-hard-hv", h = mm(h), v = mm(v))
                }
            }
            ClashKind::Soft { clearance_m } => {
                t!("clash-kind-soft", tol = mm(clearance_m))
            }
            ClashKind::Duplicate { tolerance_m } => {
                t!("clash-kind-duplicate", tol = mm(tolerance_m))
            }
        }
    }
}

/// Lightweight metadata of an element in the scene (same index as the
/// `ElementMesh` list).
#[derive(Debug, Clone)]
pub struct ClashElement {
    pub index: usize,
    pub model_id: u32,
    pub model_name: String,
    pub discipline: Discipline,
    pub entity_id: u32,
    pub guid: String,
    pub class: String,
    pub name: String,
    pub storey: String,
    pub systems: Vec<String>,
    /// Optional identifier of a common assembly/host (e.g. wall + door or same
    /// `IfcElementAssembly`).
    pub host_key: Option<(u32, u32)>,
    /// Left out of all tests (e.g. element of a previous revision opened only
    /// for comparison).
    pub excluded: bool,
}

impl ClashElement {
    /// Stable identity of the element within the model: the `GlobalId`, or the
    /// STEP `#id` when the element has no GUID (avoids all elements without a
    /// GUID colliding on the same key).
    pub fn ident(&self) -> String {
        if self.guid.is_empty() {
            format!("#{}", self.entity_id)
        } else {
            self.guid.clone()
        }
    }

    pub fn display_label(&self) -> String {
        if self.name.is_empty() {
            format!("{} #{}", self.class, self.entity_id)
        } else {
            format!("{} ({})", self.name, self.class)
        }
    }
}

/// Filter for one side (`A` or `B`) of a matrix test. Empty lists mean "any".
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetFilter {
    #[serde(default)]
    pub models: Vec<String>,
    #[serde(default)]
    pub disciplines: Vec<Discipline>,
    #[serde(default)]
    pub systems: Vec<String>,
    #[serde(default)]
    pub classes: Vec<String>,
    #[serde(default)]
    pub storeys: Vec<String>,
}

impl SetFilter {
    pub fn matches(&self, e: &ClashElement) -> bool {
        if e.excluded {
            return false;
        }
        if !self.models.is_empty()
            && !self
                .models
                .iter()
                .any(|m| m.eq_ignore_ascii_case(&e.model_name))
        {
            return false;
        }
        if !self.disciplines.is_empty() && !self.disciplines.contains(&e.discipline) {
            return false;
        }
        if !self.systems.is_empty()
            && !self
                .systems
                .iter()
                .any(|s| e.systems.iter().any(|es| es.eq_ignore_ascii_case(s)))
        {
            return false;
        }
        if !self.classes.is_empty()
            && !self
                .classes
                .iter()
                .any(|c| c.eq_ignore_ascii_case(&e.class))
        {
            return false;
        }
        if !self.storeys.is_empty()
            && !self
                .storeys
                .iter()
                .any(|st| st.eq_ignore_ascii_case(&e.storey))
        {
            return false;
        }
        true
    }

    pub fn summary(&self) -> String {
        let mut parts = Vec::new();
        if !self.disciplines.is_empty() {
            let names: Vec<_> = self.disciplines.iter().map(|d| d.label()).collect();
            parts.push(names.join(", "));
        }
        if !self.models.is_empty() {
            parts.push(self.models.join(", "));
        }
        if !self.systems.is_empty() {
            parts.push(t!("clash-set-systems", names = self.systems.join(", ")));
        }
        if !self.classes.is_empty() {
            parts.push(self.classes.join(", "));
        }
        if !self.storeys.is_empty() {
            parts.push(self.storeys.join(", "));
        }
        if parts.is_empty() {
            t!("clash-all").into()
        } else {
            parts.join(" · ")
        }
    }
}

/// False positive exclusion rule.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "rule", rename_all = "snake_case")]
pub enum ExclusionRule {
    /// Ignores clashes between two elements of the same file/model.
    SameModel,
    /// Ignores clashes between elements of the same discipline.
    SameDiscipline,
    /// Ignores clashes between elements of the same system (`IfcSystem`).
    SameSystem,
    /// Ignores elements that belong to the same assembly or host/opening
    /// relationship.
    SameHost,
    /// Ignores the whole against its own parts (roof × slab that composes it,
    /// with the same geometry), but not the parts against each other.
    WholePart,
    /// Ignores any element belonging to one of these classes (e.g. `IfcSpace`,
    /// `IfcOpeningElement`).
    IgnoreClasses { classes: Vec<String> },
    /// Ignores pairs of a class with itself (e.g. `IfcWall × IfcWall`).
    SameClass { class: String },
    /// Ignores pairs between two specific classes (e.g. `IfcPipeSegment ×
    /// IfcPipeFitting`).
    ClassPair { a: String, b: String },
}

impl ExclusionRule {
    /// Recommended default set for BIM coordination.
    pub fn defaults() -> Vec<Self> {
        vec![
            ExclusionRule::IgnoreClasses {
                classes: vec![
                    "IfcSpace".into(),
                    "IfcSpatialZone".into(),
                    "IfcExternalSpatialElement".into(),
                    "IfcOpeningElement".into(),
                    "IfcGrid".into(),
                    "IfcAnnotation".into(),
                    "IfcVirtualElement".into(),
                    "IfcSite".into(),
                ],
            },
            ExclusionRule::SameHost,
            ExclusionRule::ClassPair {
                a: "IfcWall".into(),
                b: "IfcDoor".into(),
            },
            ExclusionRule::ClassPair {
                a: "IfcWall".into(),
                b: "IfcWindow".into(),
            },
            ExclusionRule::ClassPair {
                a: "IfcWallStandardCase".into(),
                b: "IfcDoor".into(),
            },
            ExclusionRule::ClassPair {
                a: "IfcWallStandardCase".into(),
                b: "IfcWindow".into(),
            },
            ExclusionRule::ClassPair {
                a: "IfcPipeSegment".into(),
                b: "IfcPipeFitting".into(),
            },
            ExclusionRule::ClassPair {
                a: "IfcDuctSegment".into(),
                b: "IfcDuctFitting".into(),
            },
            ExclusionRule::ClassPair {
                a: "IfcCableCarrierSegment".into(),
                b: "IfcCableCarrierFitting".into(),
            },
        ]
    }

    /// Exclusions of the duplicates test: the classes without a physical body
    /// and the whole against its own parts. The door × wall or pipe × fitting
    /// pairs of the clash rules are not included: there the overlap is
    /// expected, a copy is not.
    pub fn for_duplicates() -> Vec<Self> {
        let mut rules = Self::defaults();
        rules.retain(|r| matches!(r, ExclusionRule::IgnoreClasses { .. }));
        rules.push(ExclusionRule::WholePart);
        rules
    }

    pub fn label(&self) -> String {
        match self {
            ExclusionRule::SameModel => t!("clash-excl-model").into(),
            ExclusionRule::SameDiscipline => t!("clash-excl-discipline").into(),
            ExclusionRule::SameSystem => t!("clash-excl-system").into(),
            ExclusionRule::SameHost => t!("clash-excl-host").into(),
            ExclusionRule::WholePart => t!("clash-excl-parts").into(),
            ExclusionRule::IgnoreClasses { classes } => classes.join(", "),
            ExclusionRule::SameClass { class } => format!("{class} × {class}"),
            ExclusionRule::ClassPair { a, b } => format!("{a} × {b}"),
        }
    }

    pub fn excludes_single(&self, e: &ClashElement) -> bool {
        match self {
            ExclusionRule::IgnoreClasses { classes } => {
                classes.iter().any(|c| c.eq_ignore_ascii_case(&e.class))
            }
            _ => false,
        }
    }

    pub fn excludes_pair(&self, a: &ClashElement, b: &ClashElement) -> bool {
        match self {
            ExclusionRule::SameModel => a.model_id == b.model_id,
            ExclusionRule::SameDiscipline => a.discipline == b.discipline,
            ExclusionRule::SameSystem => {
                !a.systems.is_empty()
                    && a.systems
                        .iter()
                        .any(|sa| b.systems.iter().any(|sb| sa.eq_ignore_ascii_case(sb)))
            }
            ExclusionRule::SameHost => a.host_key.is_some() && a.host_key == b.host_key,
            ExclusionRule::WholePart => a.host_key.is_some_and(|(_, whole)| {
                a.host_key == b.host_key && (a.entity_id == whole || b.entity_id == whole)
            }),
            ExclusionRule::IgnoreClasses { classes } => classes
                .iter()
                .any(|c| c.eq_ignore_ascii_case(&a.class) || c.eq_ignore_ascii_case(&b.class)),
            ExclusionRule::SameClass { class } => {
                a.class.eq_ignore_ascii_case(class) && b.class.eq_ignore_ascii_case(class)
            }
            ExclusionRule::ClassPair { a: ca, b: cb } => {
                (a.class.eq_ignore_ascii_case(ca) && b.class.eq_ignore_ascii_case(cb))
                    || (a.class.eq_ignore_ascii_case(cb) && b.class.eq_ignore_ascii_case(ca))
            }
        }
    }
}

/// A definition in the clash test matrix.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ClashTest {
    pub id: String,
    pub name: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    pub set_a: SetFilter,
    pub set_b: SetFilter,
    pub kind: ClashKind,
    #[serde(default = "ExclusionRule::defaults")]
    pub exclusions: Vec<ExclusionRule>,
}

impl ClashTest {
    /// A model changed its name.
    pub fn rename_model(&mut self, old: &str, new: &str) {
        for m in self.set_a.models.iter_mut().chain(&mut self.set_b.models) {
            if m.eq_ignore_ascii_case(old) {
                *m = new.to_owned();
            }
        }
    }
}

fn default_true() -> bool {
    true
}

/// Lifecycle status of a clash across runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClashStatus {
    New,
    Active,
    Resolved,
    Approved,
}

impl ClashStatus {
    pub fn label(self) -> &'static str {
        match self {
            ClashStatus::New => t!("clash-status-new"),
            ClashStatus::Active => t!("clash-status-active"),
            ClashStatus::Resolved => t!("clash-status-resolved"),
            ClashStatus::Approved => t!("clash-status-approved"),
        }
    }
}

/// Stable identity of a clash across revisions/runs (based on `GlobalId`,
/// independent of `#id` renumbering or reloading of the files).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct ClashKey {
    pub test_id: String,
    pub first_model: String,
    pub first_guid: String,
    pub second_model: String,
    pub second_guid: String,
}

impl ClashKey {
    /// Replaces the name of a model (file saved under another name), keeping
    /// the canonical order of the two sides.
    pub fn rename_model(&mut self, old: &str, new: &str) {
        for m in [&mut self.first_model, &mut self.second_model] {
            if m == old {
                *m = new.to_owned();
            }
        }
        if (&self.first_model, &self.first_guid) > (&self.second_model, &self.second_guid) {
            std::mem::swap(&mut self.first_model, &mut self.second_model);
            std::mem::swap(&mut self.first_guid, &mut self.second_guid);
        }
    }

    pub fn new(test_id: &str, a: &ClashElement, b: &ClashElement) -> Self {
        let ka = (a.model_name.clone(), a.ident());
        let kb = (b.model_name.clone(), b.ident());
        let ((first_model, first_guid), (second_model, second_guid)) =
            if ka <= kb { (ka, kb) } else { (kb, ka) };
        Self {
            test_id: test_id.to_owned(),
            first_model,
            first_guid,
            second_model,
            second_guid,
        }
    }
}

/// Individual result of a clash (persistable across runs and sessions).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClashRecord {
    pub id: u32,
    pub key: ClashKey,
    pub test_id: String,
    pub test_name: String,
    pub kind: ClashKind,
    /// Current global indices in the scene (not serialized; reassigned after
    /// reload).
    #[serde(skip)]
    pub elem_a: Option<usize>,
    #[serde(skip)]
    pub elem_b: Option<usize>,
    pub model_a: String,
    pub model_b: String,
    /// Identity of the element in the model (`GlobalId`, or STEP `#id` if it
    /// has no GUID).
    pub guid_a: String,
    pub guid_b: String,
    pub label_a: String,
    pub label_b: String,
    pub class_a: String,
    pub class_b: String,
    pub storey: String,
    /// Central 3D point of the clash (meters), relative to `origin`.
    pub point: [f32; 3],
    /// Scene origin (absolute coordinates, m) that `point` refers to. `None` in
    /// old records (the current reference frame is assumed). Allows recomputing
    /// the point when the origin changes (realigning, opening a session without
    /// the 1st model).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<[f64; 3]>,
    /// Minimum distance between the elements (0 on Hard intersection; >0 on
    /// Soft). On duplicates, the largest gap between the two surfaces.
    pub distance_m: f32,
    /// Smallest dimension of the overlap in meters (>0 on Hard; 0 on Soft).
    pub penetration_m: f32,
    /// Overlap dimensions `[width in plan, length in plan, height]`, in meters
    /// (Hard; zeros on Soft and in old records).
    #[serde(default)]
    pub overlap_m: [f32; 3],
    pub status: ClashStatus,
    #[serde(default)]
    pub note: String,
    pub first_seen_round: u32,
    pub last_seen_round: u32,
}

impl ClashRecord {
    /// A model changed its name.
    pub fn rename_model(&mut self, old: &str, new: &str) {
        for m in [&mut self.model_a, &mut self.model_b] {
            if m == old {
                *m = new.to_owned();
            }
        }
        self.key.rename_model(old, new);
    }

    /// Short measure for lists: overlap dimensions (width in plan × length ×
    /// height) on Hard, distance on Soft.
    pub fn metric_label(&self) -> String {
        match self.kind {
            ClashKind::Hard { .. } if self.overlap_m.iter().any(|v| *v > 0.0) => {
                let size = match display::chosen(display::Kind::Length, 0.0) {
                    Some(_) => self.overlap_m.map(mm).join(" × "),
                    None => {
                        let [w, l, h] = self.overlap_m.map(|v| (v * 1000.0).round());
                        format!("{w:.0}×{l:.0}×{h:.0} mm")
                    }
                };
                t!("clash-overlap", size = size)
            }
            ClashKind::Hard { .. } => t!("clash-penetration", v = mm(self.penetration_m)),
            ClashKind::Soft { .. } => t!("clash-distance", v = mm(self.distance_m)),
            // Below half a millimeter is file rounding.
            ClashKind::Duplicate { .. } if self.distance_m < 0.0005 => t!("clash-identical").into(),
            ClashKind::Duplicate { .. } => {
                t!("clash-deviation", v = mm(self.distance_m.max(0.001)))
            }
        }
    }
}

/// Clash grouping criterion.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "by", rename_all = "snake_case")]
pub enum GroupBy {
    None,
    Storey,
    Element,
    Proximity { radius_m: f32 },
}

/// A group of clashes ready for display or export.
#[derive(Debug, Clone, Serialize)]
pub struct ClashGroup {
    pub title: String,
    /// Indices within the `ClashRecord` slice passed to `group_clashes`.
    pub items: Vec<usize>,
}

impl ClashRecord {
    /// Absolute coordinates of the point (origin + point), if the origin is
    /// known.
    pub fn absolute_point(&self) -> Option<[f64; 3]> {
        self.origin.map(|o| {
            [
                o[0] + f64::from(self.point[0]),
                o[1] + f64::from(self.point[1]),
                o[2] + f64::from(self.point[2]),
            ]
        })
    }
}

/// Re-expresses the points of the records relative to the new scene origin.
/// Records without a recorded origin are assumed from now on to have the new
/// one (current reference frame).
pub fn rebase_records(records: &mut [ClashRecord], new_origin: [f64; 3]) {
    for r in records {
        if let Some(o) = r.origin {
            for k in 0..3 {
                r.point[k] += (o[k] - new_origin[k]) as f32;
            }
        }
        r.origin = Some(new_origin);
    }
}
