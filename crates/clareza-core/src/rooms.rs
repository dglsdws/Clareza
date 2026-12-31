//! Space data: floor size and each one's doors, windows and glazing. What the
//! IFC doesn't provide is deduced from the geometry, and that is stated.
//!
//! The space and the window may be in different files: they are linked with all
//! the files in place.

use clareza_i18n::t;
use std::collections::{HashMap, HashSet};

use clareza_geometry::glass::{GlassArea, GlassFace, curtain_wall, glass_areas, glass_faces};
use clareza_geometry::rooms::{
    Around, Beside, Placed, RoomKey, RoomShape, Rooms, room_shape, rooms_beside,
};
use clareza_geometry::{ElementMesh, ModelGeometry};
use clareza_model::{
    Entity, EntityId, IfcModel, Measure, decimal_mark, is_opening_filler, logical, stated_measures,
    stated_rooms,
};
use glam::{DAffine3, DVec3};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use crate::index::{Dimension, ElementRecord};
use crate::scene::{ElemKey, ModelEntry};

pub fn by_position() -> &'static str {
    t!("origin-position")
}
const BOUNDARY: &str = "IfcRelSpaceBoundary";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RoomField {
    /// The space name; for other elements, the space they are in.
    Room,
    Narrowest,
    Circle,
    Doors,
    Windows,
    CurtainGlass,
    WindowArea,
    Daylight,
}

impl RoomField {
    pub const ALL: [RoomField; 8] = [
        RoomField::Room,
        RoomField::Narrowest,
        RoomField::Circle,
        RoomField::Doors,
        RoomField::Windows,
        RoomField::CurtainGlass,
        RoomField::WindowArea,
        RoomField::Daylight,
    ];

    pub fn label(self) -> &'static str {
        match self {
            RoomField::Room => t!("room-room"),
            RoomField::Narrowest => t!("room-narrowest"),
            RoomField::Circle => t!("room-circle"),
            RoomField::Doors => t!("class-door"),
            RoomField::Windows => t!("class-window"),
            RoomField::CurtainGlass => t!("room-curtain"),
            RoomField::WindowArea => t!("room-window-area"),
            RoomField::Daylight => t!("room-daylight"),
        }
    }

    /// How the unit chosen for it is saved.
    pub fn key(self) -> &'static str {
        match self {
            RoomField::Room => "room",
            RoomField::Narrowest => "room_narrowest",
            RoomField::Circle => "room_circle",
            RoomField::Doors => "room_doors",
            RoomField::Windows => "room_windows",
            RoomField::CurtainGlass => "room_curtain_glass",
            RoomField::WindowArea => "room_window_area",
            RoomField::Daylight => "room_daylight",
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            RoomField::Room => {
                t!("room-room-tip")
            }
            RoomField::Narrowest => {
                t!("room-narrowest-tip")
            }
            RoomField::Circle => t!("room-circle-tip"),
            RoomField::Doors => t!("room-doors-tip"),
            RoomField::Windows => t!("room-windows-tip"),
            RoomField::CurtainGlass => {
                t!("room-curtain-tip")
            }
            RoomField::WindowArea => {
                t!("room-window-area-tip")
            }
            RoomField::Daylight => {
                t!("room-daylight-tip")
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoomFact {
    pub field: RoomField,
    pub text: String,
    pub origin: &'static str,
    /// Not in the IFC.
    pub deduced: bool,
}

/// What is known about an element in relation to spaces.
#[derive(Debug, Clone, Default)]
pub struct RoomData {
    pub facts: Vec<RoomFact>,
    /// For a space, its doors, windows and glazing; for one of those, its
    /// spaces.
    pub linked: Vec<ElemKey>,
    /// What came out of the geometry (kept for after an edit).
    pub shape: RoomShape,
    pub glass: Vec<GlassFace>,
}

/// Reads from a file's geometry what doesn't depend on the other files.
pub fn measure(records: &mut [ElementRecord], model: &IfcModel, geom: &ModelGeometry) {
    records.par_iter_mut().for_each(|r| {
        let Some(el) = geom.elements.get(r.geom_idx) else {
            return;
        };
        if model.entity(r.id).is_some_and(|e| e.is_a("IfcSpace")) {
            r.room.shape = room_shape(el);
        } else {
            r.room.glass = glass_faces(model, el);
        }
    });
}

/// Door, window or glazing linked to a space.
struct Opening {
    key: ElemKey,
    file: usize,
    kind: Kind,
    /// Only the exterior one counts for daylighting.
    outside: bool,
    /// For glazing, only the exterior part that faces the space.
    area: Option<f64>,
    stated: bool,
    bounds: Option<(DVec3, DVec3)>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Door,
    Window,
    Glass,
    /// Subtype that is neither one nor the other.
    Other,
}

/// Both occupy the same place: it's the same window, repeated in two files.
fn same_place(a: &Opening, b: &Opening) -> bool {
    let (Some(a), Some(b)) = (a.bounds, b.bounds) else {
        return false;
    };
    // A window without a mesh may have no thickness.
    let thick = |(lo, hi): (DVec3, DVec3)| (lo - 0.05, hi + 0.05);
    let (a, b) = (thick(a), thick(b));
    let volume = |lo: DVec3, hi: DVec3| (hi - lo).max(DVec3::ZERO).element_product();
    let common = volume(a.0.max(b.0), a.1.min(b.1));
    common > 0.5 * volume(a.0, a.1).max(volume(b.0, b.1))
}

/// Of the spaces found on the same side, those of the element's own file or, if
/// there are none, those of the first file that has any.
fn own_or_first(rooms: &[RoomKey], own: usize) -> Vec<RoomKey> {
    let has = |file: usize| rooms.iter().any(|r| r.0 == file);
    let file = match has(own) {
        true => Some(own),
        false => rooms.iter().map(|r| r.0).min(),
    };
    let of = |r: &&RoomKey| Some(r.0) == file;
    rooms.iter().filter(of).copied().collect()
}

/// Links the spaces to the doors, windows and glazing of the given files,
/// already in place, and fills in their data in `records` (global index).
pub fn link(
    records: &mut [ElementRecord],
    elements: &[ElementMesh],
    origin: DVec3,
    files: &[&ModelEntry],
) {
    for m in files {
        for r in &mut records[m.range.clone()] {
            r.room.facts.clear();
            r.room.linked.clear();
        }
    }
    let label = |e: Entity<'_>| {
        e.get_str("LongName")
            .filter(|n| !n.trim().is_empty())
            .or_else(|| e.name())
            .unwrap_or_default()
    };
    let mut names: HashMap<RoomKey, String> = HashMap::new();
    for (i, m) in files.iter().enumerate() {
        let spaces = m.model.instances_of("IfcSpace", true).into_iter();
        names.extend(spaces.map(|e| ((i, e.id()), label(e))));
    }
    if names.is_empty() {
        return;
    }
    let placed: Vec<Placed<'_>> = (files.iter())
        .map(|m| Placed {
            model: &m.model,
            elements: &elements[m.range.clone()],
            length_scale: m.survey.length_scale,
            to_mesh: DAffine3::from_translation(-origin) * m.placement,
        })
        .collect();
    let rooms = Rooms::new(&placed);
    let mut around = rooms_beside(&placed, &rooms);
    let mut glass: HashMap<RoomKey, Vec<GlassArea>> = HashMap::new();
    for (i, m) in files.iter().enumerate() {
        let panes = records[m.range.clone()].par_iter();
        glass.par_extend(panes.filter(|r| !r.room.glass.is_empty()).map(|r| {
            let areas = glass_areas(&elements[r.geom_idx], &r.room.glass, &rooms);
            ((i, r.id), areas)
        }));
    }

    let key = |(file, id): RoomKey| ElemKey {
        model: files[file].id,
        id,
    };
    let joined = |rooms: &[RoomKey]| {
        let mut all: Vec<&str> = Vec::new();
        for n in rooms.iter().filter_map(|r| names.get(r)) {
            if !n.is_empty() && !all.contains(&n.as_str()) {
                all.push(n);
            }
        }
        // Same order in both directions of the door: used for grouping.
        all.sort_unstable();
        all.join(", ")
    };

    let mut by_room: HashMap<RoomKey, Vec<Opening>> = HashMap::new();
    // Types that each file has.
    let mut present: Vec<Vec<Kind>> = vec![Vec::new(); files.len()];
    for (file, m) in files.iter().enumerate() {
        let units = m.model.units();
        let internal = internal_glass(&records[m.range.clone()], m);
        for r in &mut records[m.range.clone()] {
            let Some(e) = m.model.entity(r.id).filter(|e| !e.is_a("IfcSpace")) else {
                continue;
            };
            let own = (file, r.id);
            let mut fact = None;
            if is_opening_filler(e) {
                let kind = match (e.is_a("IfcDoor"), e.is_a("IfcWindow")) {
                    (true, _) => Kind::Door,
                    (_, true) => Kind::Window,
                    _ => Kind::Other,
                };
                present[file].push(kind);
                let stated = stated_rooms(e);
                let is_stated = !stated.is_empty();
                let (beside, bounds) = match around.remove(&own) {
                    Some(Around { beside, bounds }) => (beside, Some(bounds)),
                    None => (Beside::default(), None),
                };
                let [a, b] = &beside.sides;
                let mut shown: Vec<RoomKey> = match is_stated {
                    true => stated.iter().map(|(id, _)| (file, *id)).collect(),
                    false => [a, b].iter().flat_map(|s| own_or_first(s, file)).collect(),
                };
                // What the file says about the window itself counts more than
                // the position.
                let outside = is_external(r, &["Pset_WindowCommon", "Pset_DoorCommon"]).unwrap_or(
                    match is_stated {
                        true => stated.iter().any(|(_, ext)| *ext) || shown.len() == 1,
                        false => a.is_empty() || b.is_empty(),
                    },
                );
                let area = stated_measures(e, &units)
                    .into_iter()
                    .find(|(m, ..)| *m == Measure::Area)
                    .map(|(_, v, _)| v);
                // The same space may be in more than one file: each one gets
                // the window. What the file states applies to its own.
                let deduced = (a.iter().chain(b)).filter(|k| !(is_stated && k.0 == file));
                let stated = shown.iter().filter(|_| is_stated);
                for (room, stated) in stated.map(|k| (k, true)).chain(deduced.map(|k| (k, false))) {
                    by_room.entry(*room).or_default().push(Opening {
                        key: key(own),
                        file,
                        kind,
                        outside,
                        area,
                        stated,
                        bounds,
                    });
                }
                if shown.is_empty() {
                    shown = own_or_first(&beside.within, file);
                }
                let text = joined(&shown);
                r.room.linked = shown.into_iter().map(key).collect();
                fact = Some(match is_stated {
                    true => (text, BOUNDARY, false),
                    false => (text, by_position(), true),
                });
            } else if !r.room.glass.is_empty() {
                present[file].push(Kind::Glass);
                let areas = glass.remove(&own).unwrap_or_default();
                let outside = !internal.contains(&r.id);
                for g in &areas {
                    let b = elements[r.geom_idx].bounds;
                    by_room.entry(g.room).or_default().push(Opening {
                        key: key(own),
                        file,
                        kind: Kind::Glass,
                        outside,
                        area: Some(g.outside),
                        stated: false,
                        bounds: Some((
                            DVec3::from(b.0.map(f64::from)),
                            DVec3::from(b.1.map(f64::from)),
                        )),
                    });
                }
                let rooms: Vec<RoomKey> = areas.iter().map(|g| g.room).collect();
                let shown = own_or_first(&rooms, file);
                if !shown.is_empty() {
                    fact = Some((joined(&shown), by_position(), true));
                }
                r.room.linked = shown.into_iter().map(key).collect();
            }
            let (text, origin, deduced) = fact.unwrap_or_else(|| {
                let inside = e
                    .inverse("ContainedInStructure")
                    .into_iter()
                    .filter_map(|c| c.get_entity("RelatingStructure"))
                    .find_map(|s| names.get(&(file, s.id())));
                let text = inside.cloned().unwrap_or_default();
                (text, "IfcRelContainedInSpatialStructure", false)
            });
            if !text.is_empty() {
                r.room.facts.push(RoomFact {
                    field: RoomField::Room,
                    text,
                    origin,
                    deduced,
                });
            }
        }
    }

    // A window repeated in another file counts once; the one from the space's
    // own file takes precedence.
    for (room, all) in &mut by_room {
        all.sort_by_key(|o| o.file != room.0);
        let mut kept: Vec<Opening> = Vec::with_capacity(all.len());
        for o in all.drain(..) {
            if !(kept.iter()).any(|k| k.file != o.file && same_place(k, &o)) {
                kept.push(o);
            }
        }
        *all = kept;
        // Finding windows from another file in a space shows that the two files
        // match: in neighboring spaces, finding none means there are none.
        present[room.0].extend(all.iter().map(|o| o.kind));
    }

    for (file, m) in files.iter().enumerate() {
        let units = m.model.units();
        let any = |kind: Kind| present[file].contains(&kind);
        let (any_door, any_window, any_glass) =
            (any(Kind::Door), any(Kind::Window), any(Kind::Glass));
        for r in &mut records[m.range.clone()] {
            let Some(name) = names.get(&(file, r.id)) else {
                continue;
            };
            let mut facts = Vec::new();
            let mut add = |field, text: String, origin, deduced| {
                facts.push(RoomFact {
                    field,
                    text,
                    origin,
                    deduced,
                });
            };
            if !name.is_empty() {
                let origin = if *name == r.name { "Name" } else { "LongName" };
                add(RoomField::Room, name.clone(), origin, false);
            }
            let metres = |v| Dimension::format(Measure::Length, v);
            if let Some(v) = r.room.shape.narrowest {
                add(RoomField::Narrowest, metres(v), t!("origin-geometry"), true);
            }
            if let Some(v) = r.room.shape.circle {
                add(RoomField::Circle, metres(v), t!("origin-geometry"), true);
            }
            let openings = by_room.remove(&(file, r.id)).unwrap_or_default();
            // With no shape and no stated link, finding nothing says nothing.
            let known = !openings.is_empty() || r.room.shape.circle.is_some();
            let stated = !openings.is_empty() && openings.iter().all(|o| o.stated);
            let origin = if stated { BOUNDARY } else { by_position() };
            let of = |kind: Kind| openings.iter().filter(move |o| o.kind == kind);
            if known && any_door {
                let n = of(Kind::Door).count();
                add(RoomField::Doors, n.to_string(), origin, !stated);
            }
            if known && any_window {
                let n = of(Kind::Window).count();
                add(RoomField::Windows, n.to_string(), origin, !stated);
            }
            // A window with no area would make the sum smaller than it is. The
            // sum of nothing is -0.
            let sum = |kind: Kind| -> Option<f64> {
                let areas = of(kind).filter(|o| o.outside).map(|o| o.area);
                areas.sum::<Option<f64>>().map(|a| a + 0.0)
            };
            let square = |v| Dimension::format(Measure::Area, v);
            let glass = sum(Kind::Glass).unwrap_or(0.0);
            if known && any_glass {
                add(RoomField::CurtainGlass, square(glass), by_position(), true);
            }
            if known
                && (any_window || any_glass)
                && let Some(windows) = sum(Kind::Window)
            {
                let area = windows + glass;
                add(RoomField::WindowArea, square(area), origin, !stated);
                let floor = r.floor_area(&m.model, &units);
                if let Some(floor) = floor.filter(|f| *f > 0.0) {
                    let percent = (area / floor * 1000.0).round() / 10.0;
                    add(
                        RoomField::Daylight,
                        format!("{} %", decimal_mark(percent)),
                        origin,
                        !stated,
                    );
                }
            }
            r.room.linked = openings.iter().map(|o| o.key).collect();
            r.room.facts = facts;
        }
    }
}

/// Glazing that the file says is not external, on the panel or on the curtain
/// wall it belongs to. The opposite does not hold: many programs mark every
/// curtain wall as external, even a room partition.
fn internal_glass(records: &[ElementRecord], m: &ModelEntry) -> HashSet<EntityId> {
    let says = |r: &ElementRecord| {
        is_external(r, &["Pset_PlateCommon", "Pset_CurtainWallCommon"]) == Some(false)
    };
    let wall = |r: &ElementRecord| {
        let wall = curtain_wall(m.model.entity(r.id)?)?;
        let global = m.geometry_index.get(&wall.id())?;
        records.get(global - m.range.start)
    };
    (records.iter().filter(|r| !r.room.glass.is_empty()))
        .filter(|r| says(r) || wall(r).is_some_and(says))
        .map(|r| r.id)
        .collect()
}

/// `IsExternal` in one of these property sets, if stated.
fn is_external(r: &ElementRecord, sets: &[&str]) -> Option<bool> {
    sets.iter()
        .find_map(|set| r.property_value(set, "IsExternal"))
        .and_then(|v| logical(v)?)
}

#[cfg(test)]
#[path = "rooms_tests.rs"]
mod tests;
