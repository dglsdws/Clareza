//! Writes the position adjustment of a model in its IFC, so that it opens in
//! the right place in any program. The right thing is for the author to correct
//! the model; this is for when there is no time.

use clareza_edit::{Coordinates, EditOp, Position};
use clareza_geometry::placement::object_placement;
use clareza_i18n::t;
use clareza_model::{IfcModel, display, short_number};
use glam::{DAffine3, DVec3};

use crate::scene::{AlignMode, ManualAdjust, ModelEntry, Scene};
use clareza_federation::ModelSurvey;

/// What writing the adjustment does.
pub struct Written {
    pub op: EditOp,
    /// What it is, before and after.
    pub changes: Vec<(&'static str, String, String)>,
    /// What else to know.
    pub notes: Vec<String>,
}

fn turn_of(m: &DAffine3) -> f64 {
    m.matrix3.x_axis.y.atan2(m.matrix3.x_axis.x).to_degrees()
}

/// Between -180 and 180.
fn degrees(v: f64) -> f64 {
    180.0 - (180.0 - v).rem_euclid(360.0)
}

fn text(m: &DAffine3) -> String {
    let at = m.translation.to_array().map(display::metres).join("; ");
    format!("{at} · {}°", short_number(turn_of(m), 6))
}

/// Where the site is in the file, or the building, or whatever is placed first.
fn placement(model: &IfcModel) -> Option<DAffine3> {
    let first = |class: &str| {
        (model.instances_of(class, true).into_iter())
            .find_map(|e| object_placement(e.get_entity("ObjectPlacement")?).ok())
    };
    let place = ["IfcSite", "IfcBuilding", "IfcProduct"].into_iter();
    let mut place = DAffine3::from_mat4(place.map(first).find_map(|p| p)?);
    place.translation *= model.units().length_scale;
    Some(place)
}

/// Where the model ends up in the scene, by this alignment: the same in the file
/// with the adjustment written in it. East, north, height (m) and degrees.
pub fn landing(scene: &Scene, m: &ModelEntry) -> Option<[f64; 4]> {
    let at = scene.target(m) * placement(&m.model)?;
    let [x, y, z] = at.translation.to_array();
    Some([x, y, z, turn_of(&at)])
}

/// The same for a file that is still not in the scene, without an adjustment.
pub fn landing_as_is(scene: &Scene, survey: &ModelSurvey, model: &IfcModel) -> Option<[f64; 4]> {
    let at = scene.target_placement(survey, DVec3::ZERO, &ManualAdjust::default());
    let at = at * placement(model)?;
    let [x, y, z] = at.translation.to_array();
    Some([x, y, z, turn_of(&at)])
}

/// The model is there without any adjustment: it is already in its file.
pub fn is_there(now: Option<[f64; 4]>, wanted: Option<[f64; 4]>) -> bool {
    now.zip(wanted).is_some_and(|(a, b)| {
        let near = |i: usize| (a[i] - b[i]).abs() < 1e-5;
        near(0) && near(1) && near(2) && degrees(a[3] - b[3]).abs() < 1e-6
    })
}

/// The place of the model in the file, to tell two versions apart.
pub fn shown(model: &IfcModel) -> Option<String> {
    placement(model).map(|p| text(&p))
}

/// The adjustment of `m` as a change to its file. By the coordinates of the
/// file, everything in it moves; by the georeference, what changes is where the
/// file says it is on the map.
pub fn write(scene: &Scene, m: &ModelEntry) -> Result<Written, String> {
    if m.adjust.is_identity() {
        return Err(t!("position-none", name = m.name.as_str()));
    }
    let to = scene.target(m);
    let origin = to.transform_point3(DVec3::ZERO);
    let mut notes = Vec::new();
    let (to, changes) = match scene.align_mode {
        AlignMode::File => {
            let changes = placement(&m.model)
                .map(|now| (t!("position-in-file"), text(&now), text(&(to * now))));
            let to = Position::Placements {
                angle: m.adjust.rotation_deg.to_radians(),
                shift: origin,
            };
            if m.survey.map.is_some() {
                notes.push(t!("position-keeps-georef").to_owned());
            }
            (to, changes.into_iter().collect())
        }
        AlignMode::Georef => {
            let map = m.survey.map.as_ref();
            let turned = map.map_or(0.0, |map| map.rotation.to_degrees());
            let crs = match map {
                Some(_) => None,
                None => {
                    let crs = only_crs(scene)?;
                    notes.push(t!("position-new-georef", crs = crs.as_str()));
                    Some(crs)
                }
            };
            let rotation = degrees(turned + m.adjust.rotation_deg);
            let metres = |v: Option<f64>| v.map_or(String::new(), display::metres);
            let angle = |v: f64| format!("{}°", short_number(v, 6));
            let mut changes = vec![
                (
                    t!("coord-eastings"),
                    metres(map.map(|m| m.eastings)),
                    metres(Some(origin.x)),
                ),
                (
                    t!("coord-northings"),
                    metres(map.map(|m| m.northings)),
                    metres(Some(origin.y)),
                ),
                (
                    t!("coord-height"),
                    metres(map.map(|m| m.height)),
                    metres(Some(origin.z)),
                ),
                (
                    t!("coord-rotation"),
                    map.map_or(String::new(), |_| angle(turned)),
                    angle(rotation),
                ),
            ];
            changes.retain(|(_, a, b)| a != b);
            let to = Coordinates {
                crs,
                eastings: Some(origin.x),
                northings: Some(origin.y),
                height: Some(origin.z),
                // Not all of them have where to write it.
                rotation: (map.is_none() || m.adjust.rotation_deg != 0.0).then_some(rotation),
                ..Default::default()
            };
            (Position::Georeference(to), changes)
        }
    };
    notes.push(t!("position-next-file").to_owned());
    let [x, y, z] = m.adjust.offset.to_array();
    let shown = [x, y, z, m.adjust.rotation_deg];
    Ok(Written {
        op: EditOp::WritePosition { to, shown },
        changes,
        notes,
    })
}

/// The coordinate system of the other models, for one that has none.
fn only_crs(scene: &Scene) -> Result<String, String> {
    let mut all: Vec<&str> = (scene.active())
        .filter_map(|m| m.survey.map.as_ref()?.crs.as_deref())
        .collect();
    all.sort_unstable();
    all.dedup();
    match all[..] {
        [one] => Ok(one.to_owned()),
        _ => Err(t!("position-which-crs").into()),
    }
}
