//! Coordinate systems: points, directions, `IfcAxis2Placement*`,
//! `IfcLocalPlacement` and `IfcCartesianTransformationOperator*`.

use clareza_i18n::t;
use clareza_model::{Entity, Value};
use glam::{DMat3, DMat4, DVec3};

use crate::grid::grid_placement;
use crate::linear::linear_placement;
use crate::{DepthGuard, GeomResult, invalid, unsupported};

/// Reads a list of numbers (`(1.,2.,3.)`) as a `DVec3`; missing components are
/// 0.
pub fn vec3_from_list(v: &Value<'_>) -> Option<DVec3> {
    let items = v.as_list()?;
    let c = |i: usize| {
        items
            .get(i)
            .and_then(|x| x.untyped().as_f64())
            .unwrap_or(0.0)
    };
    (!items.is_empty()).then(|| DVec3::new(c(0), c(1), c(2)))
}

/// `IfcCartesianPoint` → 3D point (2D points get z = 0).
pub fn point(e: Entity<'_>) -> GeomResult<DVec3> {
    e.get("Coordinates")
        .as_ref()
        .and_then(vec3_from_list)
        .ok_or_else(|| invalid(t!("geo-no-coords", id = e.id())))
}

/// `IfcDirection` → vector (not normalized).
pub fn direction(e: Entity<'_>) -> GeomResult<DVec3> {
    e.get("DirectionRatios")
        .as_ref()
        .and_then(vec3_from_list)
        .ok_or_else(|| {
            invalid(t!(
                "geo-missing",
                what = format!("#{}", e.id()),
                attr = "DirectionRatios"
            ))
        })
}

/// Optional direction from an attribute, normalized; `None` if missing or zero.
fn opt_dir(e: Entity<'_>, attr: &str) -> GeomResult<Option<DVec3>> {
    match e.get_entity(attr) {
        Some(d) => Ok(direction(d)?.try_normalize()),
        None => Ok(None),
    }
}

/// Any vector perpendicular to `z`.
fn any_perpendicular(z: DVec3) -> DVec3 {
    let candidate = if z.x.abs() < 0.9 { DVec3::X } else { DVec3::Y };
    (candidate - z * candidate.dot(z)).normalize()
}

/// Builds the orthonormal basis from Z and a reference direction for X.
fn basis(z: DVec3, x_ref: Option<DVec3>) -> (DVec3, DVec3, DVec3) {
    let z = z.try_normalize().unwrap_or(DVec3::Z);
    let x = x_ref
        .map(|r| r - z * r.dot(z))
        .and_then(DVec3::try_normalize)
        .unwrap_or_else(|| any_perpendicular(z));
    let y = z.cross(x);
    (x, y, z)
}

/// `IfcAxis2Placement3D`, `IfcAxis2Placement2D` or `IfcAxis1Placement` →
/// matrix.
pub fn axis_placement(e: Entity<'_>) -> GeomResult<DMat4> {
    let loc = match e.get_entity("Location") {
        Some(p) => point(p)?,
        None => DVec3::ZERO,
    };
    if e.is_a("IfcAxis2Placement3D") {
        let z = opt_dir(e, "Axis")?.unwrap_or(DVec3::Z);
        let (x, y, z) = basis(z, opt_dir(e, "RefDirection")?.or(Some(DVec3::X)));
        Ok(DMat4::from_cols(
            x.extend(0.0),
            y.extend(0.0),
            z.extend(0.0),
            loc.extend(1.0),
        ))
    } else if e.is_a("IfcAxis2Placement2D") {
        let x = opt_dir(e, "RefDirection")?
            .map(|d| DVec3::new(d.x, d.y, 0.0))
            .and_then(DVec3::try_normalize)
            .unwrap_or(DVec3::X);
        let y = DVec3::Z.cross(x);
        Ok(DMat4::from_cols(
            x.extend(0.0),
            y.extend(0.0),
            DVec3::Z.extend(0.0),
            loc.extend(1.0),
        ))
    } else if e.is_a("IfcAxis1Placement") {
        let z = opt_dir(e, "Axis")?.unwrap_or(DVec3::Z);
        let (x, y, z) = basis(z, None);
        Ok(DMat4::from_cols(
            x.extend(0.0),
            y.extend(0.0),
            z.extend(0.0),
            loc.extend(1.0),
        ))
    } else {
        Err(unsupported(e.class()))
    }
}

/// `IfcObjectPlacement` → matrix in the file's global system.
///
/// `IfcLocalPlacement` is resolved recursively (with a depth limit against
/// cycles), `IfcLinearPlacement` by the distance along the curve, and
/// `IfcGridPlacement` by the intersection of two grid axes.
pub fn object_placement(e: Entity<'_>) -> GeomResult<DMat4> {
    // Counted per thread: a grid or a curve in the middle of the chain comes back
    // here.
    let _depth = DepthGuard::enter(e.class()).map_err(|_| invalid(t!("geo-placement-chain")))?;
    if e.is_a("IfcLocalPlacement") {
        let relative = match e.get_entity("RelativePlacement") {
            Some(p) => axis_placement(p)?,
            None => DMat4::IDENTITY,
        };
        match e.get_entity("PlacementRelTo") {
            Some(parent) => Ok(object_placement(parent)? * relative),
            None => Ok(relative),
        }
    } else if e.is_a("IfcLinearPlacement") {
        linear_placement(e)
    } else if e.is_a("IfcGridPlacement") {
        grid_placement(e)
    } else {
        Err(unsupported(e.class()))
    }
}

/// `IfcCartesianTransformationOperator3D` (and `...NonUniform`) → matrix. Also
/// accepts the 2D operators, treating them in the XY plane.
pub fn transformation_operator(e: Entity<'_>) -> GeomResult<DMat4> {
    let origin = match e.get_entity("LocalOrigin") {
        Some(p) => point(p)?,
        None => DVec3::ZERO,
    };
    let scale = e.get_f64("Scale").unwrap_or(1.0);
    let scale2 = e.get_f64("Scale2").unwrap_or(scale);
    let scale3 = e.get_f64("Scale3").unwrap_or(scale);

    // IfcBaseAxis: Z = Axis3; X = Axis1 projected; Y = Axis2 projected.
    let z = opt_dir(e, "Axis3")?.unwrap_or(DVec3::Z);
    let (x, _, z) = basis(z, opt_dir(e, "Axis1")?.or(Some(DVec3::X)));
    let y = match opt_dir(e, "Axis2")? {
        Some(a2) => (a2 - z * a2.dot(z) - x * a2.dot(x))
            .try_normalize()
            .unwrap_or(z.cross(x)),
        None => z.cross(x),
    };
    let rot = DMat3::from_cols(x * scale, y * scale2, z * scale3);
    Ok(DMat4::from_cols(
        rot.x_axis.extend(0.0),
        rot.y_axis.extend(0.0),
        rot.z_axis.extend(0.0),
        origin.extend(1.0),
    ))
}
