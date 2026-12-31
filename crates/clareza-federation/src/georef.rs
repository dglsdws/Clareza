//! Georeference of a model.

use clareza_model::{Entity, EntityId, IfcModel, PropertySet, Value, unit_to_si};
use glam::{DAffine3, DMat3, DVec3};

/// Difference of the map scale from 1 above which it is a mistake.
pub const SCALE_LIMIT: f64 = 0.01;

/// How the model is positioned in the map coordinate system.
///
/// The values are already in meters and radians. The transformation takes file
/// coordinates (in meters) to map coordinates (in meters).
#[derive(Debug, Clone, PartialEq)]
pub struct MapConversion {
    /// Name of the coordinate system (`IfcProjectedCRS.Name`, e.g.
    /// `EPSG:31983`).
    pub crs: Option<String>,
    pub eastings: f64,
    pub northings: f64,
    pub height: f64,
    /// Rotation of the project X axis relative to East, in radians.
    pub rotation: f64,
    /// Horizontal scale factor beyond the unit conversion (1 = none). It is not
    /// applied to the geometry; it shows up in the checks when ≠ 1.
    pub extra_scale: f64,
    /// Where it came from: `IfcMapConversion`, `IfcRigidOperation` or
    /// `ePset_MapConversion`.
    pub source: &'static str,
    /// The entity (or property set) it was read from.
    pub id: EntityId,
    /// Meters per unit of the coordinates in the file.
    pub map_unit: f64,
}

impl MapConversion {
    /// The scale of the map projection, which the drawing leaves out. Beyond 1%
    /// it is a unit declared wrong, which the checks point out: it is ignored.
    fn grid_scale(&self) -> f64 {
        match (self.extra_scale - 1.0).abs() <= SCALE_LIMIT {
            true => self.extra_scale,
            false => 1.0,
        }
    }

    /// Where a point of the file (m) is on the map (m), with the scale.
    pub fn on_map(&self, point: DVec3) -> DVec3 {
        self.transform().transform_point3(point * self.grid_scale())
    }

    /// File coordinates (m) → map coordinates (m), as the model is drawn.
    pub fn transform(&self) -> DAffine3 {
        DAffine3::from_mat3_translation(
            DMat3::from_rotation_z(self.rotation),
            DVec3::new(self.eastings, self.northings, self.height),
        )
    }
}

/// Geographic location declared in the `IfcSite`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SiteLocation {
    /// The `IfcSite`.
    pub id: EntityId,
    pub latitude: f64,
    pub longitude: f64,
    /// Meters.
    pub elevation: Option<f64>,
}

/// Direction of the true north declared in the file.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TrueNorth {
    /// The `IfcGeometricRepresentationContext`.
    pub id: EntityId,
    /// Radians from the Y axis of the file, clockwise.
    pub angle: f64,
}

/// Reads the true north of the project. Without one, the standard takes the Y
/// axis.
pub fn read_true_north(model: &IfcModel) -> Option<TrueNorth> {
    // Of the subcontexts it is derived.
    let all = model.instances_of("IfcGeometricRepresentationContext", false);

    all.into_iter().find_map(|c| {
        let north = c.get_entity("TrueNorth")?.get("DirectionRatios")?;
        let at = |i: usize| north.as_list()?.get(i)?.untyped().as_f64();
        let (x, y) = (at(0)?, at(1)?);
        (x != 0.0 || y != 0.0).then(|| TrueNorth {
            id: c.id(),
            angle: x.atan2(y),
        })
    })
}

/// Reads the model georeference, if any.
pub fn read_map_conversion(model: &IfcModel) -> Option<MapConversion> {
    let length_scale = model.units().length_scale;
    if let Some(mc) = model.instances_of("IfcMapConversion", true).first() {
        return Some(from_entity(*mc, length_scale));
    }
    if let Some(found) = (model.instances_of("IfcRigidOperation", true).into_iter())
        .find_map(|op| from_rigid_operation(op, length_scale))
    {
        return Some(found);
    }
    from_pset(model)
}

/// Map unit: that of the CRS, or that of the project if not declared.
fn map_unit(crs: Option<Entity<'_>>, length_scale: f64) -> f64 {
    crs.and_then(|c| c.get_entity("MapUnit"))
        .and_then(|u| unit_to_si(&u))
        .unwrap_or(length_scale)
}

/// `IfcRigidOperation` (IFC 4.3, used by Civil 3D): only translates. In
/// latitude and longitude it cannot be used to align, because they are not
/// meters.
fn from_rigid_operation(op: Entity<'_>, length_scale: f64) -> Option<MapConversion> {
    let crs = op.get_entity("TargetCRS");
    let map_unit = map_unit(crs, length_scale);
    let coordinate = |name: &str| match op.get(name)? {
        Value::Typed(t, _) if t.eq_ignore_ascii_case("IFCPLANEANGLEMEASURE") => None,
        v => Some(v.untyped().as_f64()? * map_unit),
    };
    Some(MapConversion {
        crs: crs.and_then(|c| c.get_str("Name")),
        eastings: coordinate("FirstCoordinate")?,
        northings: coordinate("SecondCoordinate")?,
        height: op.get_f64("Height").unwrap_or(0.0) * map_unit,
        rotation: 0.0,
        extra_scale: 1.0,
        source: "IfcRigidOperation",
        id: op.id(),
        map_unit,
    })
}

fn from_entity(mc: Entity<'_>, length_scale: f64) -> MapConversion {
    let crs = mc.get_entity("TargetCRS");
    let map_unit = map_unit(crs, length_scale);
    let f = |name: &str| mc.get_f64(name).unwrap_or(0.0);
    let abscissa = mc.get_f64("XAxisAbscissa").unwrap_or(1.0);
    let ordinate = mc.get_f64("XAxisOrdinate").unwrap_or(0.0);
    let scale = mc.get_f64("Scale").unwrap_or(1.0);
    // IFC4.3 `IfcMapConversionScaled`: separate factors in X/Y (the horizontal
    // one goes into the reported factor; the geometry stays 1:1).
    let factor = if mc.is_a("IfcMapConversionScaled") {
        let fx = mc.get_f64("FactorX").unwrap_or(1.0);
        let fy = mc.get_f64("FactorY").unwrap_or(1.0);
        (fx * fy).abs().sqrt()
    } else {
        1.0
    };
    MapConversion {
        crs: crs.and_then(|c| c.get_str("Name")),
        eastings: f("Eastings") * map_unit,
        northings: f("Northings") * map_unit,
        height: f("OrthogonalHeight") * map_unit,
        rotation: ordinate.atan2(abscissa),
        // `Scale` converts project units to map units; whatever remains after
        // that conversion is actual scale.
        extra_scale: scale * factor * map_unit / length_scale,
        source: "IfcMapConversion",
        id: mc.id(),
        map_unit,
    }
}

/// IFC2x3: georeference in the `ePset_MapConversion` of the `IfcSite`.
fn from_pset(model: &IfcModel) -> Option<MapConversion> {
    let site = model.instances_of("IfcSite", true).into_iter().next()?;
    let info = model.element_info(site.id())?;
    let named = |name: &str| {
        let mut sets = info.property_sets.iter();
        sets.find(|s| s.name.eq_ignore_ascii_case(name))
    };
    let text = |set: &PropertySet, name: &str| {
        let mut all = set.properties.iter();
        let p = all.find(|p| p.name.eq_ignore_ascii_case(name))?;
        Some((p.number, p.value.clone()))
    };
    let set = named("ePset_MapConversion")?;
    let num = |name: &str| -> Option<f64> {
        let (number, text) = text(set, name)?;
        // Some write the numbers as text.
        number.or_else(|| {
            let digits = |c: &char| c.is_ascii_digit() || matches!(c, '-' | '+' | '.' | 'e' | 'E');
            let start: String = text.chars().take_while(digits).collect();
            start.parse().ok()
        })
    };
    let of_crs = |name: &str| Some(text(named("ePset_ProjectedCRS")?, name)?.1);
    // Eastings/Northings/OrthogonalHeight are in the map unit (that of the CRS,
    // `ePset_ProjectedCRS.MapUnit`), not in that of the project: a project in
    // mm with UTM coordinates in meters would end up thousands of km away.
    let map_unit = (of_crs("MapUnit").and_then(|u| unit_name_scale(&u))).unwrap_or(1.0);
    let abscissa = num("XAxisAbscissa").unwrap_or(1.0);
    let ordinate = num("XAxisOrdinate").unwrap_or(0.0);
    let scale = num("Scale").unwrap_or(1.0);
    Some(MapConversion {
        crs: of_crs("Name"),
        eastings: num("Eastings")? * map_unit,
        northings: num("Northings")? * map_unit,
        height: num("OrthogonalHeight").unwrap_or(0.0) * map_unit,
        rotation: ordinate.atan2(abscissa),
        extra_scale: scale,
        source: "ePset_MapConversion",
        id: set.id,
        map_unit,
    })
}

/// Meters per unit from the name (`METRE`, `MILLIMETRE`, `FOOT`, `US survey
/// foot`…).
fn unit_name_scale(text: &str) -> Option<f64> {
    let t = text
        .trim()
        .trim_matches('.')
        .to_ascii_uppercase()
        .replace(['_', ' '], "");
    Some(match t.as_str() {
        "METRE" | "METER" | "M" => 1.0,
        "MILLIMETRE" | "MILLIMETER" | "MM" => 0.001,
        "CENTIMETRE" | "CENTIMETER" | "CM" => 0.01,
        "KILOMETRE" | "KILOMETER" | "KM" => 1000.0,
        "FOOT" | "FEET" | "FT" => 0.3048,
        "USSURVEYFOOT" | "USFOOT" => 1200.0 / 3937.0,
        "INCH" | "IN" => 0.0254,
        _ => return None,
    })
}

/// Latitude/longitude of the first `IfcSite` (decimal degrees).
pub fn read_site_location(model: &IfcModel) -> Option<SiteLocation> {
    let site = model.instances_of("IfcSite", true).into_iter().next()?;
    let angle = |name: &str| -> Option<f64> {
        let v = site.get(name)?;
        let parts: Vec<f64> = v
            .as_list()?
            .iter()
            .filter_map(|x| x.as_f64().or_else(|| x.as_i64().map(|i| i as f64)))
            .collect();
        compound_angle(&parts)
    };
    Some(SiteLocation {
        id: site.id(),
        latitude: angle("RefLatitude")?,
        longitude: angle("RefLongitude")?,
        elevation: read_site_elevation(model),
    })
}

/// Elevation of the first `IfcSite`, in meters. It may have only this.
pub fn read_site_elevation(model: &IfcModel) -> Option<f64> {
    let site = model.instances_of("IfcSite", true).into_iter().next()?;
    Some(site.get_f64("RefElevation")? * model.units().length_scale)
}

/// `IfcCompoundPlaneAngleMeasure` (degrees, minutes, seconds, millionths of a
/// second; all with the same sign) → decimal degrees.
pub fn compound_angle(parts: &[f64]) -> Option<f64> {
    let d = *parts.first()?;
    let m = parts.get(1).copied().unwrap_or(0.0);
    let s = parts.get(2).copied().unwrap_or(0.0);
    let u = parts.get(3).copied().unwrap_or(0.0);
    Some(d + m / 60.0 + s / 3600.0 + u / 3.6e9)
}

#[cfg(test)]
#[path = "georef_tests.rs"]
mod tests;
