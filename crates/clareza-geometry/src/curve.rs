//! IFC curves approximated by polylines.
//!
//! Coverage: `IfcPolyline`, `IfcIndexedPolyCurve` (straight segments and
//! `IFCARCINDEX` arcs), `IfcCircle`, `IfcEllipse`, `IfcLine` (trimmed only),
//! `IfcTrimmedCurve`, `IfcCompositeCurve`, `IfcBSplineCurveWithKnots`,
//! `IfcRationalBSplineCurveWithKnots` and the 3D curve of `IfcSurfaceCurve`.
//! The rest (`IfcOffsetCurve2D`, IFC4X3 alignment curves etc.) returns
//! [`GeomError::Unsupported`](crate::GeomError::Unsupported).

use clareza_i18n::t;
use std::cell::Cell;
use std::f64::consts::{FRAC_PI_2, TAU};

use clareza_model::{Entity, Value};
use glam::{DMat4, DVec2, DVec3, DVec4};

use crate::linear::Directrix;
use crate::placement::{axis_placement, point, vec3_from_list};
use crate::{GeomResult, invalid, unsupported};

/// Segments of a full circle without chord tolerance, and the minimum for
/// primitives (cylinder, cone, sphere).
pub const CIRCLE_SEGMENTS: usize = 24;

/// Limit of segments per turn, so an absurd radius does not freeze the program.
const MAX_CIRCLE_SEGMENTS: usize = 1440;

/// Number of segments for an arc of `angle` radians: proportional to the full
/// circle, at least 2 and at most [`CIRCLE_SEGMENTS`].
pub fn arc_segment_count(angle: f64) -> usize {
    let n = (CIRCLE_SEGMENTS as f64 * angle.abs() / TAU).ceil();
    if n.is_finite() {
        (n as usize).clamp(2, CIRCLE_SEGMENTS)
    } else {
        2
    }
}

/// Kernel settings that depend on the model being converted.
///
/// They live in the current thread (they are not global), so that several
/// models can be converted at the same time, each with its own unit and
/// tolerance. Use [`with_settings`] around the conversion of each product.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct KernelSettings {
    /// Chord tolerance (maximum deviation between the curve and the segment),
    /// in file units; 0 turns it off (fixed counts).
    pub chord_tolerance: f64,
    /// Factor from the project's angle unit to radians; 0 = unknown.
    pub angle_scale: f64,
}

impl KernelSettings {
    /// Chord tolerance in file units and declared angle unit (`None` =
    /// unknown).
    pub fn new(chord_tolerance: f64, angle_scale: Option<f64>) -> Self {
        Self {
            chord_tolerance: chord_tolerance.max(0.0),
            angle_scale: angle_scale
                .filter(|s| *s > 0.0 && s.is_finite())
                .unwrap_or(0.0),
        }
    }
}

thread_local! {
    static SETTINGS: Cell<KernelSettings> = const {
        Cell::new(KernelSettings {
            chord_tolerance: 0.0,
            angle_scale: 0.0,
        })
    };
}

/// Runs `f` with the given settings on this thread, restoring the previous ones
/// at the end (also in case of panic). Works with rayon: a job "stolen" by this
/// thread during `f` applies and restores its own.
pub fn with_settings<R>(settings: KernelSettings, f: impl FnOnce() -> R) -> R {
    struct Restore(KernelSettings);
    impl Drop for Restore {
        fn drop(&mut self) {
            SETTINGS.with(|c| c.set(self.0));
        }
    }
    let _restore = Restore(SETTINGS.with(|c| c.replace(settings)));
    f()
}

fn settings() -> KernelSettings {
    SETTINGS.with(Cell::get)
}

pub fn chord_tolerance() -> f64 {
    settings().chord_tolerance
}

thread_local! {
    /// Reach of the profile around the directrix during a sweep.
    static SWEEP_REACH: Cell<f64> = const { Cell::new(0.0) };
}

/// Runs `f` (the reading of a sweep's directrix) knowing that a profile of
/// reach `reach` will travel along the curves. The chord deviation that matters
/// is that of the solid's outer edge, at `radius + reach` from the arc center:
/// a 6 mm bend with a 78 mm profile around it (Revit fittings) cannot become a
/// straight segment just because the directrix radius is small.
pub fn with_sweep_reach<R>(reach: f64, f: impl FnOnce() -> R) -> R {
    struct Restore(f64);
    impl Drop for Restore {
        fn drop(&mut self) {
            SWEEP_REACH.with(|c| c.set(self.0));
        }
    }
    let reach = if reach.is_finite() {
        reach.max(0.0)
    } else {
        0.0
    };
    let _restore = Restore(SWEEP_REACH.with(|c| c.replace(reach)));
    f()
}

/// Segments for an arc of `radius` and `angle` radians: enough to keep the
/// chord deviation below the tolerance, at least 4 per turn (proportional to
/// the angle). Without tolerance, same as [`arc_segment_count`].
pub fn arc_segments(radius: f64, angle: f64) -> usize {
    let radius = radius + SWEEP_REACH.with(Cell::get);
    let tol = chord_tolerance();
    if tol <= 0.0 || radius.is_nan() || radius <= 0.0 || !angle.is_finite() {
        return arc_segment_count(angle);
    }
    let step = if tol >= radius {
        FRAC_PI_2
    } else {
        2.0 * (1.0 - tol / radius).acos()
    };
    let step = step.clamp(TAU / MAX_CIRCLE_SEGMENTS as f64, FRAC_PI_2);
    // The margin avoids one extra segment due to rounding (e.g. 24.000001).
    ((angle.abs() / step - 1e-9).ceil() as usize).clamp(1, MAX_CIRCLE_SEGMENTS)
}

/// Like [`arc_segments`], without going below [`CIRCLE_SEGMENTS`] per turn.
pub fn fine_arc_segments(radius: f64, angle: f64) -> usize {
    arc_segments(radius, angle).max(arc_segment_count(angle))
}

/// Converts an IFC angle to radians, using the project unit.
///
/// Without a known unit (e.g. geometry converted outside `build_model`), uses a
/// heuristic: radians, except when the value exceeds `2π`, in which case it can
/// only be degrees.
pub fn plane_angle_to_radians(v: f64) -> f64 {
    let s = settings().angle_scale;
    if s > 0.0 {
        v * s
    } else if v.abs() > TAU + 1e-6 {
        v.to_radians()
    } else {
        v
    }
}

/// Approximates a curve by a sequence of 3D points (2D curves get z = 0).
///
/// Closed curves may or may not repeat the first point at the end; callers must
/// handle both cases.
pub fn curve_points(e: Entity<'_>) -> GeomResult<Vec<DVec3>> {
    let _depth = crate::DepthGuard::enter(e.class())?;
    let class = e.class();
    if e.is_a("IfcPolyline") {
        e.get_entities("Points").into_iter().map(point).collect()
    } else if e.is_a("IfcIndexedPolyCurve") {
        indexed_poly_curve(e)
    } else if e.is_a("IfcTrimmedCurve") {
        trimmed_curve(e)
    } else if e.is_a("IfcCircle") || e.is_a("IfcEllipse") {
        let (m, a, b) = conic(e)?;
        Ok(conic_arc(&m, a, b, 0.0, TAU, true))
    } else if Directrix::is_by_distance(e) {
        Ok(Directrix::from_curve(e)?.points(chord_tolerance()))
    } else if e.is_a("IfcCompositeCurve") {
        let mut out: Vec<DVec3> = Vec::new();
        for seg in e.get_entities("Segments") {
            let parent = seg
                .get_entity("ParentCurve")
                .ok_or_else(|| invalid(t!("geo-align-seg-no-parent")))?;
            let mut pts = curve_points(parent)?;
            if seg
                .get("SameSense")
                .is_some_and(|v| v.as_bool() == Some(false))
            {
                pts.reverse();
            }
            crate::budget::weigh(pts.len())?;
            append_dedup(&mut out, pts);
        }
        Ok(out)
    } else if e.is_a("IfcBSplineCurveWithKnots") {
        bspline(e)
    } else if e.is_a("IfcSurfaceCurve") {
        // `IfcIntersectionCurve` and `IfcSeamCurve` too: the 3D curve comes
        // with them.
        curve_points(
            e.get_entity("Curve3D")
                .ok_or_else(|| invalid(t!("geo-missing", what = class, attr = "Curve3D")))?,
        )
    } else {
        Err(unsupported(class))
    }
}

/// Appends `pts` to `out`, without repeating the junction point.
pub fn append_dedup(out: &mut Vec<DVec3>, pts: Vec<DVec3>) {
    for p in pts {
        if out.last().is_none_or(|q| q.distance_squared(p) > 1e-18) {
            out.push(p);
        }
    }
}

/// Points of an `IfcCartesianPointList2D/3D`.
pub fn point_list(e: Entity<'_>) -> GeomResult<Vec<DVec3>> {
    match e.get("CoordList") {
        Some(Value::List(items)) => items
            .iter()
            .map(|v| vec3_from_list(v).ok_or_else(|| invalid(t!("geo-bad-coordlist"))))
            .collect(),
        _ => Err(invalid(t!(
            "geo-missing",
            what = format!("#{}", e.id()),
            attr = "CoordList"
        ))),
    }
}

/// Position, X semi-axis and Y semi-axis of an `IfcCircle` or `IfcEllipse`.
pub(crate) fn conic(e: Entity<'_>) -> GeomResult<(DMat4, f64, f64)> {
    let m = match e.get_entity("Position") {
        Some(p) => axis_placement(p)?,
        None => DMat4::IDENTITY,
    };
    let pos = |attr: &str| {
        e.get_f64(attr)
            .filter(|v| *v > 0.0 && v.is_finite())
            .ok_or_else(|| {
                invalid(t!(
                    "geo-bad-attr",
                    class = e.class(),
                    id = e.id(),
                    attr = attr
                ))
            })
    };
    if e.is_a("IfcEllipse") {
        Ok((m, pos("SemiAxis1")?, pos("SemiAxis2")?))
    } else {
        let r = pos("Radius")?;
        Ok((m, r, r))
    }
}

/// Points of the arc `t0 .. t0 + delta` of a conic `(a cos t, b sin t)` in `m`.
/// If `drop_last`, omits the last point (full circle without repetition).
pub(crate) fn conic_arc(
    m: &DMat4,
    a: f64,
    b: f64,
    t0: f64,
    delta: f64,
    drop_last: bool,
) -> Vec<DVec3> {
    let n = arc_segments(a.max(b), delta);
    let count = if drop_last { n } else { n + 1 };
    (0..count)
        .map(|i| {
            let t = t0 + delta * i as f64 / n as f64;
            m.transform_point3(DVec3::new(a * t.cos(), b * t.sin(), 0.0))
        })
        .collect()
}

/// Trim value of an `IfcTrimmedCurve`.
#[derive(Clone, Copy)]
enum Trim {
    Param(f64),
    Point(DVec3),
}

fn parse_trims(v: Option<Value<'_>>, e: Entity<'_>) -> GeomResult<Vec<Trim>> {
    let mut out = Vec::new();
    let Some(v) = v else { return Ok(out) };
    let items: Vec<Value<'_>> = match v {
        Value::List(items) => items,
        Value::Null => Vec::new(),
        other => vec![other],
    };
    for item in &items {
        match item {
            Value::Ref(id) => {
                let p = e
                    .model()
                    .entity(*id)
                    .ok_or_else(|| invalid(t!("geo-trim-missing")))?;
                out.push(Trim::Point(point(p)?));
            }
            other => {
                if let Some(x) = other.untyped().as_f64() {
                    out.push(Trim::Param(x));
                }
            }
        }
    }
    Ok(out)
}

/// Picks the trim according to `MasterRepresentation`: with `.CARTESIAN.`
/// prefers the point; with `.PARAMETER.` prefers the parameter; with
/// `.UNSPECIFIED.` prefers the point (does not depend on the angle unit).
fn pick_trim(trims: &[Trim], prefer_param: bool) -> Option<Trim> {
    let param = trims.iter().find(|t| matches!(t, Trim::Param(_)));
    let pt = trims.iter().find(|t| matches!(t, Trim::Point(_)));
    if prefer_param {
        param.or(pt).copied()
    } else {
        pt.or(param).copied()
    }
}

fn trimmed_curve(e: Entity<'_>) -> GeomResult<Vec<DVec3>> {
    let basis = e.get_entity("BasisCurve").ok_or_else(|| {
        invalid(t!(
            "geo-missing",
            what = "IfcTrimmedCurve",
            attr = "BasisCurve"
        ))
    })?;
    let t1 = parse_trims(e.get("Trim1"), e)?;
    let t2 = parse_trims(e.get("Trim2"), e)?;
    let sense = e
        .get("SenseAgreement")
        .and_then(|v| v.as_bool())
        .unwrap_or(true);
    let prefer_param = e
        .get_enum("MasterRepresentation")
        .is_some_and(|m| m.eq_ignore_ascii_case("PARAMETER"));
    let (Some(a), Some(b)) = (pick_trim(&t1, prefer_param), pick_trim(&t2, prefer_param)) else {
        return Err(invalid(t!("geo-trim-none", id = e.id())));
    };

    if basis.is_a("IfcLine") {
        let pnt = basis
            .get_entity("Pnt")
            .map(point)
            .transpose()?
            .unwrap_or(DVec3::ZERO);
        let vector = basis
            .get_entity("Dir")
            .ok_or_else(|| invalid(t!("geo-missing", what = "IfcLine", attr = "Dir")))?;
        let orient = vector
            .get_entity("Orientation")
            .map(crate::placement::direction)
            .transpose()?
            .and_then(DVec3::try_normalize)
            .ok_or_else(|| invalid(t!("geo-line-null-dir")))?;
        let mag = vector.get_f64("Magnitude").unwrap_or(1.0);
        let dir = orient * mag;
        // Parameter t: P = Pnt + t * Dir (Dir includes the magnitude).
        let param = |t: Trim| match t {
            Trim::Param(x) => x,
            Trim::Point(p) => (p - pnt).dot(dir) / dir.length_squared(),
        };
        // The direction only matters for closed curves; on a straight segment
        // the ends are the same, in the order Trim1 → Trim2.
        Ok(vec![pnt + dir * param(a), pnt + dir * param(b)])
    } else if basis.is_a("IfcCircle") || basis.is_a("IfcEllipse") {
        let (m, ra, rb) = conic(basis)?;
        let inv = m.inverse();
        // Parametric angle of a point: P = m * (a cos t, b sin t).
        let angle_scale = settings().angle_scale;
        let param = |t: Trim, degrees: bool| match t {
            Trim::Param(x) if angle_scale > 0.0 => x * angle_scale,
            Trim::Param(x) if degrees => x.to_radians(),
            Trim::Param(x) => x,
            Trim::Point(p) => {
                let l = inv.transform_point3(p);
                (l.y / rb).atan2(l.x / ra)
            }
        };
        // Unit heuristic (see `plane_angle_to_radians`): if any parameter
        // exceeds 2π, all are degrees.
        let degrees = [a, b]
            .iter()
            .any(|t| matches!(t, Trim::Param(x) if x.abs() > TAU + 1e-6));
        let (t1, t2) = (param(a, degrees), param(b, degrees));
        // Counterclockwise if it agrees with the basis curve; otherwise,
        // clockwise.
        let delta = if sense {
            let d = (t2 - t1).rem_euclid(TAU);
            if d < 1e-9 { TAU } else { d }
        } else {
            let d = (t1 - t2).rem_euclid(TAU);
            -(if d < 1e-9 { TAU } else { d })
        };
        Ok(conic_arc(&m, ra, rb, t1, delta, false))
    } else {
        let pts = curve_points(basis)?;
        if pts.len() < 2 {
            return Err(invalid(t!("geo-trim-no-length")));
        }
        // Parameter of a curve span: on a polyline it is the span number
        // itself; on an already trimmed curve, counts from its start, in the
        // basis curve's measure.
        let last = (pts.len() - 1) as f64;
        let per_param = if basis.is_a("IfcPolyline") {
            Some(1.0)
        } else if basis.is_a("IfcTrimmedCurve") {
            let end = |name: &str| {
                (parse_trims(basis.get(name), basis).ok()?.iter()).find_map(|t| match t {
                    Trim::Param(x) => Some(*x),
                    Trim::Point(_) => None,
                })
            };
            (end("Trim1").zip(end("Trim2")))
                .map(|(a, b)| last / (b - a).abs())
                .filter(|s| s.is_finite())
        } else {
            None
        };
        let at = |t: Trim| match t {
            Trim::Point(p) => {
                let (i, t) = locate(&pts, p);
                Some((i, t))
            }
            Trim::Param(x) => {
                let x = (x * per_param?).clamp(0.0, last);
                let i = (x as usize).min(pts.len() - 2);
                Some((i, x - i as f64))
            }
        };
        let pick = |trims: &[Trim]| {
            at(pick_trim(trims, prefer_param)?).or_else(|| trims.iter().find_map(|t| at(*t)))
        };
        let (Some(a), Some(b)) = (pick(&t1), pick(&t2)) else {
            return Err(unsupported(&t!("geo-trim-by-param", class = basis.class())));
        };
        let point_at = |(i, t): (usize, f64)| pts[i].lerp(pts[i + 1], t);
        Ok(sub_polyline(&pts, point_at(a), point_at(b)))
    }
}

/// (segment, t) of the point of `pts` closest to `p`.
fn locate(pts: &[DVec3], p: DVec3) -> (usize, f64) {
    let mut best = (f64::INFINITY, 0, 0.0);
    for (i, w) in pts.windows(2).enumerate() {
        let d = w[1] - w[0];
        let len2 = d.length_squared();
        let t = if len2 > 0.0 {
            ((p - w[0]).dot(d) / len2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let dist = (w[0] + d * t).distance_squared(p);
        if dist < best.0 {
            best = (dist, i, t);
        }
    }
    (best.1, best.2)
}

/// Stretch of polyline `pts` between the points closest to `a` and `b`.
pub(crate) fn sub_polyline(pts: &[DVec3], a: DVec3, b: DVec3) -> Vec<DVec3> {
    if pts.len() < 2 {
        return vec![a, b];
    }
    let (ia, ta) = locate(pts, a);
    let (ib, tb) = locate(pts, b);
    let (pa, pb) = (ia as f64 + ta, ib as f64 + tb);
    let closed = pts[0].distance_squared(pts[pts.len() - 1]) < 1e-18;
    let mut out = vec![a];
    if pb > pa {
        out.extend_from_slice(&pts[ia + 1..=ib]);
    } else if closed {
        out.extend_from_slice(&pts[ia + 1..]);
        out.extend_from_slice(&pts[1..=ib]);
    } else {
        // Nothing if `b` is a hair past the vertex where `a` is.
        out.extend(pts.get(ib + 1..=ia).into_iter().flatten().rev());
    }
    out.push(b);
    out.dedup_by(|x, y| x.distance_squared(*y) < 1e-20);
    out
}

/// Circular arc through 3 points (from the first to the third, passing through
/// the second).
pub fn arc_through(p1: DVec3, p2: DVec3, p3: DVec3) -> Vec<DVec3> {
    let a = p2 - p1;
    let b = p3 - p1;
    let axb = a.cross(b);
    let denom = 2.0 * axb.length_squared();
    if denom < 1e-18 {
        return vec![p1, p2, p3]; // collinear
    }
    let center = p1 + (b * a.length_squared() - a * b.length_squared()).cross(axb) / denom;
    let n = axb.normalize();
    let r = (p1 - center).length();
    let u = (p1 - center) / r;
    let w = n.cross(u);
    // p1 → p2 → p3 is counterclockwise around n: the arc goes from 0 to θ3 ∈
    // (0, 2π).
    let d3 = p3 - center;
    let sweep = d3.dot(w).atan2(d3.dot(u)).rem_euclid(TAU);
    let sweep = if sweep < 1e-9 { TAU } else { sweep };
    let segs = arc_segments(r, sweep);
    let mut pts: Vec<DVec3> = (0..=segs)
        .map(|i| {
            let t = sweep * i as f64 / segs as f64;
            center + (u * t.cos() + w * t.sin()) * r
        })
        .collect();
    pts[0] = p1;
    *pts.last_mut().expect("arc with points") = p3;
    pts
}

fn indexed_poly_curve(e: Entity<'_>) -> GeomResult<Vec<DVec3>> {
    let pts = point_list(
        e.get_entity("Points")
            .ok_or_else(|| invalid(t!("geo-no-attr", attr = "Points")))?,
    )?;
    let segments = e.get("Segments");
    let Some(Value::List(segs)) = segments.as_ref().filter(|v| !v.is_null()) else {
        return Ok(pts); // no Segments: polyline through all the points
    };
    let mut out = Vec::new();
    for seg in segs {
        let Value::Typed(kind, inner) = seg else {
            return Err(invalid(t!("geo-bad-polycurve-seg")));
        };
        let is_arc = kind.eq_ignore_ascii_case("IFCARCINDEX");
        if !is_arc && !kind.eq_ignore_ascii_case("IFCLINEINDEX") {
            return Err(unsupported(&t!("geo-polycurve-with", kind = kind)));
        }
        let idx: Vec<usize> = inner
            .as_list()
            .unwrap_or_default()
            .iter()
            .filter_map(|v| v.as_i64())
            .map(|i| (i.checked_sub(1)).and_then(|i| usize::try_from(i).ok()))
            .map(|i| i.ok_or_else(|| invalid(t!("geo-index-out"))))
            .collect::<GeomResult<_>>()?;
        let seg_pts = idx
            .iter()
            .map(|&i| {
                pts.get(i)
                    .copied()
                    .ok_or_else(|| invalid(t!("geo-index-out")))
            })
            .collect::<GeomResult<Vec<_>>>()?;
        if is_arc {
            if seg_pts.len() != 3 {
                return Err(invalid(t!("geo-arcindex")));
            }
            append_dedup(&mut out, arc_through(seg_pts[0], seg_pts[1], seg_pts[2]));
        } else {
            append_dedup(&mut out, seg_pts);
        }
    }
    Ok(out)
}

/// Real ones go up to about 10; the work grows with the square.
pub(crate) const MAX_DEGREE: usize = 64;

/// B-spline evaluated with De Boor (rational in homogeneous coordinates), with
/// samples per span between distinct knots according to the tolerance.
fn bspline(e: Entity<'_>) -> GeomResult<Vec<DVec3>> {
    const SAMPLES_PER_SPAN: usize = 8;
    const MAX_SAMPLES_PER_SPAN: usize = 64;
    let degree = e
        .get("Degree")
        .and_then(|v| v.untyped().as_i64())
        .filter(|d| *d >= 1)
        .ok_or_else(|| invalid(t!("geo-missing", what = "B-spline", attr = "Degree")))?
        as usize;
    if degree > MAX_DEGREE {
        return Err(unsupported(&t!("geo-bspline-degree", degree = degree)));
    }
    let ctrl: Vec<DVec3> = e
        .get_entities("ControlPointsList")
        .into_iter()
        .map(point)
        .collect::<GeomResult<_>>()?;
    let n = ctrl.len();
    if n <= degree {
        return Err(invalid(t!("geo-bspline-few-points")));
    }
    let weights: Vec<f64> = match e.get("WeightsData") {
        Some(Value::List(w)) => w
            .iter()
            .map(|v| v.untyped().as_f64().unwrap_or(1.0))
            .collect(),
        _ => vec![1.0; n],
    };
    if weights.len() != n {
        return Err(invalid(t!("geo-bspline-weights-count")));
    }
    let mults: Vec<usize> = match e.get("KnotMultiplicities") {
        Some(Value::List(l)) => l
            .iter()
            .map(|v| v.untyped().as_i64().unwrap_or(0).max(0) as usize)
            .collect(),
        _ => {
            return Err(invalid(t!(
                "geo-missing",
                what = "B-spline",
                attr = "KnotMultiplicities"
            )));
        }
    };
    let values: Vec<f64> = match e.get("Knots") {
        Some(Value::List(l)) => l
            .iter()
            .map(|v| v.untyped().as_f64().unwrap_or(0.0))
            .collect(),
        _ => {
            return Err(invalid(t!(
                "geo-missing",
                what = "B-spline",
                attr = "Knots"
            )));
        }
    };
    if mults.len() != values.len() {
        return Err(invalid(t!("geo-bspline-knots-differ")));
    }
    // Before repeating: the multiplicity is just a number written in the file.
    if mults.iter().fold(0, |n: usize, m| n.saturating_add(*m)) != n + degree + 1 {
        return Err(invalid(t!("geo-bspline-bad-knots")));
    }
    let knots: Vec<f64> = values
        .iter()
        .zip(&mults)
        .flat_map(|(k, m)| std::iter::repeat_n(*k, *m))
        .collect();
    if knots.iter().any(|k| !k.is_finite()) || knots.windows(2).any(|w| w[1] < w[0]) {
        return Err(invalid(t!("geo-bspline-bad-knots")));
    }
    let homo: Vec<DVec4> = ctrl
        .iter()
        .zip(&weights)
        .map(|(p, w)| (*p * *w).extend(*w))
        .collect();

    let eval = |u: f64| -> DVec3 {
        // Span k with knots[k] <= u < knots[k+1], k in [degree, n-1].
        let k = (knots.partition_point(|x| *x <= u).max(1) - 1).clamp(degree, n - 1);
        let mut d: Vec<DVec4> = (0..=degree).map(|j| homo[j + k - degree]).collect();
        for r in 1..=degree {
            for j in (r..=degree).rev() {
                let lo = knots[j + k - degree];
                let hi = knots[j + 1 + k - r];
                let alpha = if hi > lo { (u - lo) / (hi - lo) } else { 0.0 };
                d[j] = d[j - 1] * (1.0 - alpha) + d[j] * alpha;
            }
        }
        let h = d[degree];
        if h.w.abs() > 1e-12 {
            DVec3::new(h.x, h.y, h.z) / h.w
        } else {
            DVec3::new(h.x, h.y, h.z)
        }
    };

    let (start, end) = (knots[degree], knots[n]);
    let mut breaks: Vec<f64> = vec![start];
    for &k in &knots[degree..=n] {
        if k > *breaks.last().expect("not empty") + 1e-12 {
            breaks.push(k);
        }
    }
    // Samples per span: from the deviation of the span's control points
    // relative to the chord (deviation ~ 1/n²).
    let tol = chord_tolerance();
    let samples = |k0: f64| -> usize {
        if tol <= 0.0 {
            return SAMPLES_PER_SPAN;
        }
        let k = knots
            .partition_point(|x| *x <= k0)
            .saturating_sub(1)
            .clamp(degree, n - 1);
        let cp = &ctrl[k - degree..=k];
        let (a, b) = (cp[0], cp[degree]);
        let ab = b - a;
        let dev = cp
            .iter()
            .map(|p| {
                let t = if ab.length_squared() > 0.0 {
                    ((*p - a).dot(ab) / ab.length_squared()).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                p.distance(a + ab * t)
            })
            .fold(0.0, f64::max);
        ((dev / tol).sqrt().ceil() as usize).clamp(1, MAX_SAMPLES_PER_SPAN)
    };
    let mut out = vec![eval(start)];
    for w in breaks.windows(2) {
        let count = samples(w[0]);
        for s in 1..=count {
            let u = w[0] + (w[1] - w[0]) * s as f64 / count as f64;
            // Avoids leaving the domain due to rounding error at the last
            // point.
            out.push(eval(u.min(end)));
        }
    }
    Ok(out)
}

/// 2D version of [`curve_points`].
pub fn curve_points_2d(e: Entity<'_>) -> GeomResult<Vec<DVec2>> {
    Ok(curve_points(e)?.into_iter().map(|p| p.truncate()).collect())
}

#[cfg(test)]
#[path = "curve_tests.rs"]
mod tests;
