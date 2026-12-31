//! Profiles (`IfcProfileDef`) → 2D polygons with holes.
//!
//! Coverage: rectangle (solid, hollow and rounded), circle (solid and hollow),
//! ellipse, I (symmetric and asymmetric), L, T, U, C, Z and trapezium profiles;
//! arbitrary closed profiles (with or without voids), composite, derived and
//! mirrored profiles, and `IfcCenterLineProfileDef`. Fillet radii of rolled
//! profiles are ignored.
//!
//! Parametric profiles have their origin at the center of the bounding box (the
//! trapezium, at the center of the base and of the height; the Z, at the center
//! of the web; the asymmetric I, at mid-height) and receive `Position` when
//! present.

use clareza_i18n::t;
use std::f64::consts::{FRAC_PI_2, TAU};

use clareza_model::Entity;
use glam::{DMat4, DVec2, DVec3};

use crate::curve::{arc_segments, curve_points_2d, fine_arc_segments};
use crate::placement::{axis_placement, transformation_operator};
use crate::triangulate::{clean_ring2, signed_area};
use crate::{GeomResult, invalid, unsupported};

/// Closed 2D area: outline and holes (any orientation; the triangulator fixes
/// it).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Profile {
    pub outer: Vec<DVec2>,
    pub holes: Vec<Vec<DVec2>>,
}

impl Profile {
    pub fn transformed(mut self, m: &DMat4) -> Self {
        let f = |p: &mut DVec2| *p = m.transform_point3(p.extend(0.0)).truncate();
        self.outer.iter_mut().for_each(f);
        self.holes.iter_mut().flatten().for_each(f);
        self
    }

    fn solid(outer: Vec<DVec2>) -> Self {
        Self {
            outer,
            holes: Vec::new(),
        }
    }
}

/// Converts a profile into one or more closed areas (composite profiles produce
/// several).
pub fn profile(e: Entity<'_>) -> GeomResult<Vec<Profile>> {
    profile_depth(e, 0)
}

fn profile_depth(e: Entity<'_>, depth: usize) -> GeomResult<Vec<Profile>> {
    if depth > 16 {
        return Err(invalid(t!("geo-profile-nested")));
    }
    crate::budget::weigh(64)?;
    let class = e.class();
    // Subtypes first: several profiles inherit from others (e.g. hollow ⊂
    // rectangle).
    let shape = if e.is_a("IfcRoundedRectangleProfileDef") {
        let (hx, hy) = (dim(e, "XDim")? / 2.0, dim(e, "YDim")? / 2.0);
        let r = dim(e, "RoundingRadius")?;
        if r > hx.min(hy) + 1e-9 {
            return Err(invalid(t!("geo-rounding-big", id = e.id())));
        }
        Profile::solid(rounded_rect(hx, hy, r))
    } else if e.is_a("IfcRectangleHollowProfileDef") {
        let (x, y, t) = (dim(e, "XDim")?, dim(e, "YDim")?, dim(e, "WallThickness")?);
        if 2.0 * t >= x.min(y) {
            return Err(invalid(t!("geo-wall-big", id = e.id())));
        }
        let fillet = |a: &str| e.get_f64(a).unwrap_or(0.0).max(0.0);
        Profile {
            outer: rounded_rect(x / 2.0, y / 2.0, fillet("OuterFilletRadius")),
            holes: vec![rounded_rect(
                x / 2.0 - t,
                y / 2.0 - t,
                fillet("InnerFilletRadius"),
            )],
        }
    } else if e.is_a("IfcRectangleProfileDef") {
        let (x, y) = (dim(e, "XDim")? / 2.0, dim(e, "YDim")? / 2.0);
        Profile::solid(rect(x, y))
    } else if e.is_a("IfcCircleHollowProfileDef") {
        let (r, t) = (dim(e, "Radius")?, dim(e, "WallThickness")?);
        if t >= r {
            return Err(invalid(format!("#{}: WallThickness >= Radius", e.id())));
        }
        Profile {
            outer: circle(r, arc_segments(r, TAU)),
            holes: vec![circle(r - t, arc_segments(r, TAU))],
        }
    } else if e.is_a("IfcCircleProfileDef") {
        let r = dim(e, "Radius")?;
        Profile::solid(circle(r, arc_segments(r, TAU)))
    } else if e.is_a("IfcEllipseProfileDef") {
        let (a, b) = (dim(e, "SemiAxis1")?, dim(e, "SemiAxis2")?);
        Profile::solid(
            circle(1.0, fine_arc_segments(a.max(b), TAU))
                .into_iter()
                .map(|p| DVec2::new(p.x * a, p.y * b))
                .collect(),
        )
    } else if e.is_a("IfcAsymmetricIShapeProfileDef") {
        asymmetric_i(e)?
    } else if e.is_a("IfcIShapeProfileDef") {
        let (w, d) = (dim(e, "OverallWidth")?, dim(e, "OverallDepth")?);
        let (tw, tf) = (dim(e, "WebThickness")?, dim(e, "FlangeThickness")?);
        Profile::solid(i_shape(w, w, d, tw, tf, tf, e)?)
    } else if e.is_a("IfcLShapeProfileDef") {
        let d = dim(e, "Depth")?;
        let w = e.get_f64("Width").filter(|v| *v > 0.0).unwrap_or(d);
        let t = dim(e, "Thickness")?;
        if t >= w || t >= d {
            return Err(invalid(t!("geo-thickness-big", id = e.id())));
        }
        let (x, y) = (w / 2.0, d / 2.0);
        Profile::solid(vec![
            DVec2::new(-x, -y),
            DVec2::new(x, -y),
            DVec2::new(x, -y + t),
            DVec2::new(-x + t, -y + t),
            DVec2::new(-x + t, y),
            DVec2::new(-x, y),
        ])
    } else if e.is_a("IfcTShapeProfileDef") {
        let (d, fw) = (dim(e, "Depth")?, dim(e, "FlangeWidth")?);
        let (tw, tf) = (dim(e, "WebThickness")?, dim(e, "FlangeThickness")?);
        if tw >= fw || tf >= d {
            return Err(invalid(t!("geo-bad-thickness", id = e.id())));
        }
        let (y, f, w) = (d / 2.0, fw / 2.0, tw / 2.0);
        Profile::solid(vec![
            DVec2::new(-w, -y),
            DVec2::new(w, -y),
            DVec2::new(w, y - tf),
            DVec2::new(f, y - tf),
            DVec2::new(f, y),
            DVec2::new(-f, y),
            DVec2::new(-f, y - tf),
            DVec2::new(-w, y - tf),
        ])
    } else if e.is_a("IfcUShapeProfileDef") {
        let (d, fw) = (dim(e, "Depth")?, dim(e, "FlangeWidth")?);
        let (tw, tf) = (dim(e, "WebThickness")?, dim(e, "FlangeThickness")?);
        if tw >= fw || 2.0 * tf >= d {
            return Err(invalid(t!("geo-bad-thickness", id = e.id())));
        }
        // Web on the left (minimum x), flanges facing +X.
        let (x, y) = (fw / 2.0, d / 2.0);
        Profile::solid(vec![
            DVec2::new(-x, -y),
            DVec2::new(x, -y),
            DVec2::new(x, -y + tf),
            DVec2::new(-x + tw, -y + tf),
            DVec2::new(-x + tw, y - tf),
            DVec2::new(x, y - tf),
            DVec2::new(x, y),
            DVec2::new(-x, y),
        ])
    } else if e.is_a("IfcCShapeProfileDef") {
        let (d, w) = (dim(e, "Depth")?, dim(e, "Width")?);
        let (t, g) = (dim(e, "WallThickness")?, dim(e, "Girth")?);
        if 2.0 * t >= w.min(d) || g <= t || 2.0 * g >= d {
            return Err(invalid(t!("geo-bad-girth", id = e.id())));
        }
        // Web on the left, flanges with lips facing the center.
        let (x, y) = (w / 2.0, d / 2.0);
        Profile::solid(vec![
            DVec2::new(-x, -y),
            DVec2::new(x, -y),
            DVec2::new(x, -y + g),
            DVec2::new(x - t, -y + g),
            DVec2::new(x - t, -y + t),
            DVec2::new(-x + t, -y + t),
            DVec2::new(-x + t, y - t),
            DVec2::new(x - t, y - t),
            DVec2::new(x - t, y - g),
            DVec2::new(x, y - g),
            DVec2::new(x, y),
            DVec2::new(-x, y),
        ])
    } else if e.is_a("IfcZShapeProfileDef") {
        let (d, fw) = (dim(e, "Depth")?, dim(e, "FlangeWidth")?);
        let (tw, tf) = (dim(e, "WebThickness")?, dim(e, "FlangeThickness")?);
        if tw >= fw || 2.0 * tf >= d {
            return Err(invalid(t!("geo-bad-thickness", id = e.id())));
        }
        // Origin at the center of the web; each flange has width FlangeWidth
        // measured from the outer face of the web. Top flange toward -X, bottom
        // one toward +X.
        let (y, w) = (d / 2.0, tw / 2.0);
        Profile::solid(vec![
            DVec2::new(-w, -y),
            DVec2::new(fw - w, -y),
            DVec2::new(fw - w, -y + tf),
            DVec2::new(w, -y + tf),
            DVec2::new(w, y),
            DVec2::new(w - fw, y),
            DVec2::new(w - fw, y - tf),
            DVec2::new(-w, y - tf),
        ])
    } else if e.is_a("IfcTrapeziumProfileDef") {
        let (b, t, h) = (dim(e, "BottomXDim")?, dim(e, "TopXDim")?, dim(e, "YDim")?);
        let off = e.get_f64("TopXOffset").unwrap_or(0.0);
        let (x0, y) = (-b / 2.0, h / 2.0);
        Profile::solid(vec![
            DVec2::new(x0, -y),
            DVec2::new(x0 + b, -y),
            DVec2::new(x0 + off + t, y),
            DVec2::new(x0 + off, y),
        ])
    } else if e.is_a("IfcArbitraryClosedProfileDef") {
        // Includes IfcArbitraryProfileDefWithVoids (InnerCurves).
        let outer = curve_points_2d(
            e.get_entity("OuterCurve")
                .ok_or_else(|| invalid(t!("geo-no-attr", attr = "OuterCurve")))?,
        )?;
        let holes = e
            .get_entities("InnerCurves")
            .into_iter()
            .map(curve_points_2d)
            .collect::<GeomResult<Vec<_>>>()?;
        // Arbitrary profiles are already in the item's system: there is no
        // Position.
        return Ok(vec![Profile { outer, holes }]);
    } else if e.is_a("IfcCenterLineProfileDef") {
        let curve = e.get_entity("Curve").ok_or_else(|| {
            invalid(t!(
                "geo-missing",
                what = "IfcCenterLineProfileDef",
                attr = "Curve"
            ))
        })?;
        let t = dim(e, "Thickness")?;
        return Ok(vec![center_line(&curve_points_2d(curve)?, t)?]);
    } else if e.is_a("IfcCompositeProfileDef") {
        let mut out = Vec::new();
        for p in e.get_entities("Profiles") {
            out.extend(profile_depth(p, depth + 1)?);
        }
        if out.is_empty() {
            return Err(invalid(t!("geo-composite-none")));
        }
        return Ok(out);
    } else if e.is_a("IfcMirroredProfileDef") {
        // Mirror about the Y axis (x → -x); the operator is derived.
        let parent = parent_profile(e, depth)?;
        let m = DMat4::from_scale(DVec3::new(-1.0, 1.0, 1.0));
        return Ok(parent.into_iter().map(|p| p.transformed(&m)).collect());
    } else if e.is_a("IfcDerivedProfileDef") {
        let parent = parent_profile(e, depth)?;
        let m = transformation_operator(e.get_entity("Operator").ok_or_else(|| {
            invalid(t!(
                "geo-missing",
                what = "IfcDerivedProfileDef",
                attr = "Operator"
            ))
        })?)?;
        return Ok(parent.into_iter().map(|p| p.transformed(&m)).collect());
    } else {
        // Includes IfcArbitraryOpenProfileDef without thickness: it is not an
        // area.
        return Err(unsupported(class));
    };
    apply_position(e, vec![shape])
}

fn parent_profile(e: Entity<'_>, depth: usize) -> GeomResult<Vec<Profile>> {
    let parent = e
        .get_entity("ParentProfile")
        .ok_or_else(|| invalid(t!("geo-no-attr", attr = "ParentProfile")))?;
    profile_depth(parent, depth + 1)
}

/// `IfcAsymmetricIShapeProfileDef`: IFC2X3 names (`OverallWidth`,
/// `FlangeThickness`) or IFC4 names (`BottomFlange*`). Origin at mid-height.
fn asymmetric_i(e: Entity<'_>) -> GeomResult<Profile> {
    let first = |a: &str, b: &str| dim(e, a).or_else(|_| dim(e, b));
    let bw = first("BottomFlangeWidth", "OverallWidth")?;
    let bt = first("BottomFlangeThickness", "FlangeThickness")?;
    let tw_flange = dim(e, "TopFlangeWidth")?;
    let tt = e
        .get_f64("TopFlangeThickness")
        .filter(|v| *v > 0.0)
        .unwrap_or(bt);
    Ok(Profile::solid(i_shape(
        bw,
        tw_flange,
        dim(e, "OverallDepth")?,
        dim(e, "WebThickness")?,
        bt,
        tt,
        e,
    )?))
}

/// Outline of an I profile with flanges of different widths/thicknesses (`bw`,
/// `bt` at the bottom; `tw`, `tt` at the top), web centered at x = 0.
fn i_shape(
    bw: f64,
    tw: f64,
    depth: f64,
    web: f64,
    bt: f64,
    tt: f64,
    e: Entity<'_>,
) -> GeomResult<Vec<DVec2>> {
    if web >= bw.min(tw) || bt + tt >= depth {
        return Err(invalid(t!(
            "geo-bad-thickness-of",
            class = e.class(),
            id = e.id()
        )));
    }
    let (y, w) = (depth / 2.0, web / 2.0);
    let (b, t) = (bw / 2.0, tw / 2.0);
    Ok(vec![
        DVec2::new(-b, -y),
        DVec2::new(b, -y),
        DVec2::new(b, -y + bt),
        DVec2::new(w, -y + bt),
        DVec2::new(w, y - tt),
        DVec2::new(t, y - tt),
        DVec2::new(t, y),
        DVec2::new(-t, y),
        DVec2::new(-t, y - tt),
        DVec2::new(-w, y - tt),
        DVec2::new(-w, -y + bt),
        DVec2::new(-b, -y + bt),
    ])
}

/// Center line with thickness: closed outline made by offsetting the polyline
/// to both sides (with mitered corners). Closed curves become a ring (outer
/// outline + hole).
fn center_line(raw: &[DVec2], thickness: f64) -> GeomResult<Profile> {
    let closed = raw.len() >= 4 && raw[0].distance_squared(raw[raw.len() - 1]) <= 1e-18;
    let pts = clean_ring2(raw);
    if pts.len() < 2 {
        return Err(invalid(t!("geo-centerline-flat")));
    }
    let h = thickness / 2.0;
    if closed && pts.len() >= 3 {
        let a = offset_polyline(&pts, h, true);
        let b = offset_polyline(&pts, -h, true);
        let (outer, hole) = if signed_area(&a).abs() >= signed_area(&b).abs() {
            (a, b)
        } else {
            (b, a)
        };
        return Ok(Profile {
            outer,
            holes: vec![hole],
        });
    }
    let mut outer = offset_polyline(&pts, h, false);
    let mut right = offset_polyline(&pts, -h, false);
    right.reverse();
    outer.extend(right);
    Ok(Profile::solid(outer))
}

/// Offsets a polyline by `d` to the left, with a (limited) miter at the inner
/// vertices.
fn offset_polyline(pts: &[DVec2], d: f64, closed: bool) -> Vec<DVec2> {
    let n = pts.len();
    let seg_normal = |i: usize| (pts[(i + 1) % n] - pts[i]).normalize_or_zero().perp();
    (0..n)
        .map(|i| {
            let (n1, n2) = if closed {
                (seg_normal((i + n - 1) % n), seg_normal(i))
            } else {
                (seg_normal(i.saturating_sub(1)), seg_normal(i.min(n - 2)))
            };
            let k = 1.0 + n1.dot(n2);
            // Almost a full turn back: no miter.
            let off = if k > 0.1 { (n1 + n2) / k } else { n1 };
            pts[i] + off * d
        })
        .collect()
}

/// Applies `Position` (IfcAxis2Placement2D, optional in IFC4) to parametric
/// profiles.
pub fn apply_position(e: Entity<'_>, shapes: Vec<Profile>) -> GeomResult<Vec<Profile>> {
    match e.get_entity("Position") {
        Some(p) => {
            let m = axis_placement(p)?;
            Ok(shapes.into_iter().map(|s| s.transformed(&m)).collect())
        }
        None => Ok(shapes),
    }
}

/// Required, positive numeric attribute.
pub fn dim(e: Entity<'_>, attr: &str) -> GeomResult<f64> {
    match e.get_f64(attr) {
        Some(v) if v > 0.0 && v.is_finite() => Ok(v),
        _ => Err(invalid(t!(
            "geo-attr-missing",
            class = e.class(),
            id = e.id(),
            attr = attr
        ))),
    }
}

/// Circle of radius `r` centered at the origin, counterclockwise.
pub fn circle(r: f64, segments: usize) -> Vec<DVec2> {
    (0..segments)
        .map(|i| {
            let a = TAU * i as f64 / segments as f64;
            DVec2::new(r * a.cos(), r * a.sin())
        })
        .collect()
}

/// Centered rectangle `[-hx, hx] × [-hy, hy]`, counterclockwise.
fn rect(hx: f64, hy: f64) -> Vec<DVec2> {
    vec![
        DVec2::new(-hx, -hy),
        DVec2::new(hx, -hy),
        DVec2::new(hx, hy),
        DVec2::new(-hx, hy),
    ]
}

/// Centered rectangle with rounded corners of radius `r` (limited to half the
/// side).
fn rounded_rect(hx: f64, hy: f64, r: f64) -> Vec<DVec2> {
    let r = r.min(hx).min(hy);
    if r <= 1e-12 {
        return rect(hx, hy);
    }
    let n = arc_segments(r, FRAC_PI_2);
    let corners = [
        (DVec2::new(hx - r, -(hy - r)), -FRAC_PI_2),
        (DVec2::new(hx - r, hy - r), 0.0),
        (DVec2::new(-(hx - r), hy - r), FRAC_PI_2),
        (DVec2::new(-(hx - r), -(hy - r)), 2.0 * FRAC_PI_2),
    ];
    let mut out = Vec::new();
    for (c, a0) in corners {
        for i in 0..=n {
            let a = a0 + FRAC_PI_2 * i as f64 / n as f64;
            out.push(c + DVec2::new(a.cos(), a.sin()) * r);
        }
    }
    out
}

/// Convenience for code that works in 3D.
pub fn to3(p: DVec2) -> DVec3 {
    p.extend(0.0)
}
