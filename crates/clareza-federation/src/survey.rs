//! Survey of a model: what it declares and needs to match the other models
//! (units, georeference, storeys and grid axes).
//!
//! Coordinates in meters, in the file system (before any alignment).

use clareza_geometry::curve::curve_points;
use clareza_geometry::placement::object_placement;
use clareza_geometry::{model_settings, with_settings};
use clareza_model::{EntityId, IfcModel};
use glam::DVec3;

use crate::georef::{
    MapConversion, SiteLocation, TrueNorth, read_map_conversion, read_site_location,
    read_true_north,
};

/// Storey and its elevation.
#[derive(Debug, Clone, PartialEq)]
pub struct StoreyLevel {
    pub id: EntityId,
    pub name: String,
    /// Elevation from the storey placement (m).
    pub elevation: f64,
    /// Elevation declared in the `Elevation` attribute (m), if any.
    pub declared: Option<f64>,
}

/// Grid axis (straight line between the first and last points of the curve).
#[derive(Debug, Clone, PartialEq)]
pub struct GridAxis {
    pub tag: String,
    pub start: DVec3,
    pub end: DVec3,
}

/// What a model declares.
#[derive(Debug, Clone, Default)]
pub struct ModelSurvey {
    /// Length unit symbol (e.g. `mm`, `ft`).
    pub length_unit: String,
    pub length_scale: f64,
    pub angle_unit: Option<String>,
    pub map: Option<MapConversion>,
    pub site: Option<SiteLocation>,
    pub true_north: Option<TrueNorth>,
    pub storeys: Vec<StoreyLevel>,
    /// Distinct axes (the same axis repeated on several storeys appears once).
    pub grid_axes: Vec<GridAxis>,
}

impl ModelSurvey {
    /// Only the units and where the file says it is: no geometry is read.
    pub fn declared(model: &IfcModel) -> Self {
        let units = model.units();
        Self {
            length_unit: units.symbol("LENGTHUNIT").unwrap_or("m").to_string(),
            length_scale: units.length_scale,
            angle_unit: units.symbol("PLANEANGLEUNIT").map(str::to_string),
            map: read_map_conversion(model),
            site: read_site_location(model),
            true_north: read_true_north(model),
            ..Self::default()
        }
    }

    pub fn of(model: &IfcModel) -> Self {
        let scale = model.units().length_scale;
        let storeys = model
            .instances_of("IfcBuildingStorey", true)
            .into_iter()
            .map(|s| {
                let placed = s
                    .get_entity("ObjectPlacement")
                    .and_then(|p| object_placement(p).ok())
                    .map(|m| m.w_axis.z * scale);
                let declared = s.get_f64("Elevation").map(|e| e * scale);
                StoreyLevel {
                    id: s.id(),
                    name: s.name().unwrap_or_default(),
                    elevation: placed.or(declared).unwrap_or(0.0),
                    declared,
                }
            })
            .collect();

        let settings = model_settings(model);
        let mut grid_axes: Vec<GridAxis> = Vec::new();
        for grid in model.instances_of("IfcGrid", true) {
            // `ObjectPlacement` is optional: without it, the grid is at the
            // origin.
            let place = match grid.get_entity("ObjectPlacement") {
                Some(p) => match object_placement(p) {
                    Ok(m) => m,
                    Err(_) => continue,
                },
                None => glam::DMat4::IDENTITY,
            };
            for list in ["UAxes", "VAxes", "WAxes"] {
                for axis in grid.get_entities(list) {
                    let Some(curve) = axis.get_entity("AxisCurve") else {
                        continue;
                    };
                    let Ok(pts) = with_settings(settings, || curve_points(curve)) else {
                        continue;
                    };
                    let (Some(a), Some(b)) = (pts.first(), pts.last()) else {
                        continue;
                    };
                    let ax = GridAxis {
                        tag: axis.get_str("AxisTag").unwrap_or_default(),
                        start: place.transform_point3(*a) * scale,
                        end: place.transform_point3(*b) * scale,
                    };
                    if !grid_axes
                        .iter()
                        .any(|g| g.tag == ax.tag && same_line_xy(g, &ax, 1e-3))
                    {
                        grid_axes.push(ax);
                    }
                }
            }
        }

        Self {
            storeys,
            grid_axes,
            ..Self::declared(model)
        }
    }
}

/// Deviation between two axes in plan: (angle in degrees, distance in meters
/// from the midpoint of `b` to the line of `a`).
pub fn axis_deviation(a: &GridAxis, b: &GridAxis) -> (f64, f64) {
    let da = (a.end - a.start).truncate();
    let db = (b.end - b.start).truncate();
    let (Some(ua), Some(ub)) = (da.try_normalize(), db.try_normalize()) else {
        return (0.0, (a.start - b.start).truncate().length());
    };
    // Axes may be drawn in opposite directions.
    let angle = ua.perp_dot(ub).abs().atan2(ua.dot(ub).abs()).to_degrees();
    let mid = ((b.start + b.end) / 2.0).truncate();
    let dist = ua.perp_dot(mid - a.start.truncate()).abs();
    (angle, dist)
}

fn same_line_xy(a: &GridAxis, b: &GridAxis, tol: f64) -> bool {
    let (angle, dist) = axis_deviation(a, b);
    angle < 1e-3 && dist < tol
}

#[cfg(test)]
#[path = "survey_tests.rs"]
mod tests;
