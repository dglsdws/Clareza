//! Parametric surfaces used by the faces of `IfcAdvancedBrep`.
//!
//! Each surface exposes a *scaled* (u, v) space (roughly in length units, so
//! the Delaunay triangulation has good quality), with:
//! - [`Surface::to_uv`]: projection of a 3D point onto the surface;
//! - [`Surface::eval`]: 3D point of a (u, v);
//! - [`Surface::u_period`]: period in u, for surfaces closed around an axis
//!   (cylinder, revolution);
//! - [`Surface::steps`]: spacing of interior (Steiner) points needed in the
//!   curved directions that the outline alone does not describe.
//!
//! Coverage: `IfcPlane` (treated as a plane by the caller),
//! `IfcCylindricalSurface`, `IfcSurfaceOfRevolution`,
//! `IfcSurfaceOfLinearExtrusion`, `IfcBSplineSurfaceWithKnots` and
//! `IfcRationalBSplineSurfaceWithKnots`.

use clareza_i18n::t;
use std::f64::consts::TAU;

use clareza_model::{Entity, Value};
use glam::{DMat4, DVec2, DVec3, DVec4};

use crate::curve::{MAX_DEGREE, arc_segments, chord_tolerance, curve_points};
use crate::placement::{axis_placement, direction, point};
use crate::{GeomResult, invalid, unsupported};

/// Parametric (non-planar) surface.
pub enum Surface {
    Cylinder { m: DMat4, inv: DMat4, r: f64 },
    Revolution(Revolution),
    Extrusion(Extrusion),
    BSpline(Box<BSplineSurface>),
}

impl Surface {
    /// Builds the surface; `Ok(None)` for `IfcPlane`.
    pub fn new(e: Entity<'_>) -> GeomResult<Option<Self>> {
        if e.is_a("IfcPlane") {
            return Ok(None);
        }
        let s = if e.is_a("IfcCylindricalSurface") {
            let m = placement_of(e)?;
            let r = e
                .get_f64("Radius")
                .filter(|r| *r > 0.0 && r.is_finite())
                .ok_or_else(|| invalid(t!("geo-cylinder-radius")))?;
            Surface::Cylinder {
                m,
                inv: m.inverse(),
                r,
            }
        } else if e.is_a("IfcSurfaceOfRevolution") {
            Surface::Revolution(Revolution::new(e)?)
        } else if e.is_a("IfcSurfaceOfLinearExtrusion") {
            Surface::Extrusion(Extrusion::new(e)?)
        } else if e.is_a("IfcBSplineSurfaceWithKnots") {
            Surface::BSpline(Box::new(BSplineSurface::new(e)?))
        } else {
            return Err(unsupported(e.class()));
        };
        Ok(Some(s))
    }

    pub fn u_period(&self) -> Option<f64> {
        match self {
            Surface::Cylinder { r, .. } => Some(TAU * r),
            Surface::Revolution(rv) => Some(TAU * rv.scale),
            _ => None,
        }
    }

    /// Outline of the whole surface, if it closes on itself and `uv` only runs
    /// along the seam.
    pub fn whole_domain(&self, uv: &[DVec2]) -> Option<Vec<DVec2>> {
        match self {
            Surface::BSpline(bs) => bs.whole_domain(uv),
            _ => None,
        }
    }

    /// The `v` values where the surface closes into a point on the axis (tip of
    /// a dome), at the start and end of the profile.
    pub fn poles(&self) -> (Option<f64>, Option<f64>) {
        let Surface::Revolution(rv) = self else {
            return (None, None);
        };
        let on_axis = |p: &DVec3| p.y <= POLE * rv.scale;
        let path = &rv.profile;
        (
            path.pts.first().is_some_and(on_axis).then_some(0.0),
            (path.pts.last().is_some_and(on_axis)).then(|| path.length()),
        )
    }

    /// Scaled (u, v) of point `p`. On periodic surfaces, `u` is in `(-P/2,
    /// P/2]`; it may be `NaN` on the axis of revolution.
    pub fn to_uv(&self, p: DVec3) -> DVec2 {
        match self {
            Surface::Cylinder { inv, r, .. } => {
                let l = inv.transform_point3(p);
                DVec2::new(l.y.atan2(l.x) * r, l.z)
            }
            Surface::Revolution(rv) => rv.to_uv(p),
            Surface::Extrusion(ex) => ex.to_uv(p),
            Surface::BSpline(bs) => bs.to_uv(p),
        }
    }

    pub fn eval(&self, uv: DVec2) -> DVec3 {
        match self {
            Surface::Cylinder { m, r, .. } => {
                let t = uv.x / r;
                m.transform_point3(DVec3::new(r * t.cos(), r * t.sin(), uv.y))
            }
            Surface::Revolution(rv) => rv.eval(uv),
            Surface::Extrusion(ex) => ex.eval(uv),
            Surface::BSpline(bs) => bs.eval_scaled(uv),
        }
    }

    /// Spacing (in scaled u, v) of the interior points; `None` in a straight
    /// direction, where the outline is enough.
    pub fn steps(&self) -> (Option<f64>, Option<f64>) {
        match self {
            Surface::Cylinder { .. } | Surface::Extrusion(_) => (None, None),
            Surface::Revolution(rv) => (
                Some(TAU * rv.scale / arc_segments(rv.scale, TAU) as f64),
                Some(rv.profile.step()),
            ),
            Surface::BSpline(bs) => (bs.step_u, bs.step_v),
        }
    }
}

fn placement_of(e: Entity<'_>) -> GeomResult<DMat4> {
    match e.get_entity("Position") {
        Some(p) => axis_placement(p),
        None => Ok(DMat4::IDENTITY),
    }
}

/// Generating curve of an `IfcSweptSurface`, already positioned (`Position`).
fn swept_curve(e: Entity<'_>) -> GeomResult<(Vec<DVec3>, DMat4)> {
    let m = placement_of(e)?;
    let profile = e
        .get_entity("SweptCurve")
        .ok_or_else(|| invalid(t!("geo-swept-no-curve")))?;
    let curve = profile
        .get_entity("Curve")
        .or_else(|| profile.get_entity("OuterCurve"))
        .ok_or_else(|| unsupported(profile.class()))?;
    let pts: Vec<DVec3> = curve_points(curve)?
        .into_iter()
        .map(|p| m.transform_point3(p))
        .collect();
    Ok((pts, m))
}

// ---------------------------------------------------------------------------
// Polyline parameterized by arc length
// ---------------------------------------------------------------------------

pub struct Path {
    pts: Vec<DVec3>,
    cum: Vec<f64>,
}

impl Path {
    fn new(mut pts: Vec<DVec3>) -> Option<Self> {
        pts.dedup_by(|a, b| a.distance_squared(*b) < 1e-24);
        if pts.len() < 2 {
            return None;
        }
        let mut cum = Vec::with_capacity(pts.len());
        let mut acc = 0.0;
        cum.push(0.0);
        for w in pts.windows(2) {
            acc += w[0].distance(w[1]);
            cum.push(acc);
        }
        (acc > 0.0).then_some(Self { pts, cum })
    }

    fn length(&self) -> f64 {
        *self.cum.last().expect("not empty")
    }

    fn step(&self) -> f64 {
        self.length() / (self.pts.len() - 1) as f64
    }

    fn at(&self, s: f64) -> DVec3 {
        let s = s.clamp(0.0, self.length());
        let i = match self.cum.binary_search_by(|c| c.total_cmp(&s)) {
            Ok(i) => return self.pts[i],
            Err(i) => i.clamp(1, self.pts.len() - 1),
        };
        let (s0, s1) = (self.cum[i - 1], self.cum[i]);
        let t = if s1 > s0 { (s - s0) / (s1 - s0) } else { 0.0 };
        self.pts[i - 1].lerp(self.pts[i], t)
    }

    /// Arc length of the polyline point closest to `p`.
    fn project(&self, p: DVec3) -> f64 {
        let mut best = (f64::INFINITY, 0.0);
        for (i, w) in self.pts.windows(2).enumerate() {
            let d = w[1] - w[0];
            let len2 = d.length_squared();
            let t = if len2 > 0.0 {
                ((p - w[0]).dot(d) / len2).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let dist = (w[0] + d * t).distance_squared(p);
            if dist < best.0 {
                best = (dist, self.cum[i] + t * (self.cum[i + 1] - self.cum[i]));
            }
        }
        best.1
    }
}

// ---------------------------------------------------------------------------
// Surface of revolution
// ---------------------------------------------------------------------------

/// Radius, relative to the largest one, below which the point is on the axis.
const POLE: f64 = 1e-6;

/// u = angle × `scale` (largest radius of the profile); v = arc length of the
/// profile in the (height, radius) plane.
pub struct Revolution {
    origin: DVec3,
    axis: DVec3,
    x: DVec3,
    y: DVec3,
    /// Profile in coordinates (height on the axis, radius, 0).
    profile: Path,
    scale: f64,
}

impl Revolution {
    fn new(e: Entity<'_>) -> GeomResult<Self> {
        let (pts, m) = swept_curve(e)?;
        let ax = axis_placement(e.get_entity("AxisPosition").ok_or_else(|| {
            invalid(t!(
                "geo-missing",
                what = "IfcSurfaceOfRevolution",
                attr = "AxisPosition"
            ))
        })?)?;
        let ax = m * ax;
        let origin = ax.w_axis.truncate();
        let axis = ax
            .z_axis
            .truncate()
            .try_normalize()
            .ok_or_else(|| invalid(t!("geo-null-axis")))?;
        // Angle zero in the profile plane.
        let radial = |p: DVec3| {
            let d = p - origin;
            d - axis * d.dot(axis)
        };
        let x = pts
            .iter()
            .map(|p| radial(*p))
            .max_by(|a, b| a.length_squared().total_cmp(&b.length_squared()))
            .and_then(|v| v.try_normalize())
            .unwrap_or_else(|| any_perpendicular(axis));
        let y = axis.cross(x);
        let hr: Vec<DVec3> = pts
            .iter()
            .map(|p| DVec3::new((*p - origin).dot(axis), radial(*p).length(), 0.0))
            .collect();
        let scale = hr.iter().map(|p| p.y).fold(0.0, f64::max);
        let profile = Path::new(hr).ok_or_else(|| invalid(t!("geo-revolved-flat")))?;
        if scale <= 0.0 {
            return Err(invalid(t!("geo-revolved-on-axis")));
        }
        Ok(Self {
            origin,
            axis,
            x,
            y,
            profile,
            scale,
        })
    }

    fn to_uv(&self, p: DVec3) -> DVec2 {
        let d = p - self.origin;
        let h = d.dot(self.axis);
        let rad = d - self.axis * h;
        let r = rad.length();
        let u = if r > POLE * self.scale {
            rad.dot(self.y).atan2(rad.dot(self.x)) * self.scale
        } else {
            f64::NAN
        };
        DVec2::new(u, self.profile.project(DVec3::new(h, r, 0.0)))
    }

    fn eval(&self, uv: DVec2) -> DVec3 {
        let t = uv.x / self.scale;
        let hr = self.profile.at(uv.y);
        self.origin + self.axis * hr.x + (self.x * t.cos() + self.y * t.sin()) * hr.y
    }
}

fn any_perpendicular(z: DVec3) -> DVec3 {
    let a = if z.x.abs() < 0.9 { DVec3::X } else { DVec3::Y };
    (a - z * a.dot(z)).normalize()
}

// ---------------------------------------------------------------------------
// Surface of linear extrusion
// ---------------------------------------------------------------------------

/// u = arc length of the curve projected onto a plane ⟂ to the direction; v =
/// distance along the direction.
pub struct Extrusion {
    dir: DVec3,
    curve: Vec<DVec3>,
    projected: Path,
}

impl Extrusion {
    fn new(e: Entity<'_>) -> GeomResult<Self> {
        let (curve, m) = swept_curve(e)?;
        let dir = e.get_entity("ExtrudedDirection").ok_or_else(|| {
            invalid(t!(
                "geo-missing",
                what = "IfcSurfaceOfLinearExtrusion",
                attr = "ExtrudedDirection"
            ))
        })?;
        let dir = m
            .transform_vector3(direction(dir)?)
            .try_normalize()
            .ok_or_else(|| invalid(t!("geo-null-extrusion")))?;
        // The curve and the projected one must have the same points (`curve_at`
        // walks them by the same index): first drops the points whose
        // projection coincides with the previous one's (stretch parallel to the
        // extrusion, or repeated).
        let mut curve_kept: Vec<DVec3> = Vec::with_capacity(curve.len());
        for p in curve {
            let q = p - dir * p.dot(dir);
            if curve_kept
                .last()
                .is_none_or(|l| (*l - dir * l.dot(dir)).distance_squared(q) >= 1e-24)
            {
                curve_kept.push(p);
            }
        }
        let curve = curve_kept;
        let projected = Path::new(curve.iter().map(|p| *p - dir * p.dot(dir)).collect())
            .ok_or_else(|| invalid(t!("geo-extrusion-flat")))?;
        if projected.cum.len() != curve.len() {
            return Err(invalid(t!("geo-extrusion-flat")));
        }
        Ok(Self {
            dir,
            curve,
            projected,
        })
    }

    /// Point of the original curve at parameter `s` of the projected one.
    fn curve_at(&self, s: f64) -> DVec3 {
        let q = self.projected.at(s);
        // The projection does not change the order of the points: recovers the
        // component along the direction by interpolating between the original
        // neighbors.
        let i = self
            .projected
            .cum
            .partition_point(|c| *c < s)
            .clamp(1, self.curve.len() - 1);
        let (s0, s1) = (self.projected.cum[i - 1], self.projected.cum[i]);
        let t = if s1 > s0 {
            ((s - s0) / (s1 - s0)).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let h = self.curve[i - 1].dot(self.dir) * (1.0 - t) + self.curve[i].dot(self.dir) * t;
        q + self.dir * h
    }

    fn to_uv(&self, p: DVec3) -> DVec2 {
        let s = self.projected.project(p - self.dir * p.dot(self.dir));
        DVec2::new(s, (p - self.curve_at(s)).dot(self.dir))
    }

    fn eval(&self, uv: DVec2) -> DVec3 {
        self.curve_at(uv.x) + self.dir * uv.y
    }
}

// ---------------------------------------------------------------------------
// B-spline (NURBS) surface
// ---------------------------------------------------------------------------

pub struct BSplineSurface {
    pu: usize,
    pv: usize,
    /// Homogeneous control points, `[i][j]` (i in u, j in v).
    ctrl: Vec<Vec<DVec4>>,
    ku: Vec<f64>,
    kv: Vec<f64>,
    /// Parameter scale → approximate length.
    su: f64,
    sv: f64,
    step_u: Option<f64>,
    step_v: Option<f64>,
    /// Samples (scaled u, v, point) for the initial guess of the projection.
    grid: Vec<(DVec2, DVec3)>,
}

/// Knots with their repetitions; there must be `count` of them.
fn knot_vector(e: Entity<'_>, mults: &str, knots: &str, count: usize) -> GeomResult<Vec<f64>> {
    let list = |name: &str| -> GeomResult<Vec<Value<'_>>> {
        match e.get(name) {
            Some(Value::List(l)) => Ok(l),
            _ => Err(invalid(t!("geo-missing", what = "B-spline", attr = name))),
        }
    };
    let m = list(mults)?;
    let k = list(knots)?;
    if m.len() != k.len() {
        return Err(invalid(t!("geo-bspline-knots-mults")));
    }
    let times = |m: &Value<'_>| m.untyped().as_i64().unwrap_or(0).max(0) as usize;
    // Before repeating: the multiplicity is just a number written in the file.
    if m.iter().fold(0, |n: usize, m| n.saturating_add(times(m))) != count {
        return Err(invalid(t!("geo-bspline-bad-knots")));
    }
    let out: Vec<f64> = (k.iter().zip(&m))
        .flat_map(|(k, m)| std::iter::repeat_n(k.untyped().as_f64().unwrap_or(0.0), times(m)))
        .collect();
    if out.iter().any(|k| !k.is_finite()) || out.windows(2).any(|w| w[1] < w[0]) {
        return Err(invalid(t!("geo-bspline-knots-down")));
    }
    Ok(out)
}

/// Span `span` with `knots[span] <= t < knots[span+1]` (algorithm A2.1).
fn find_span(n: usize, p: usize, t: f64, knots: &[f64]) -> usize {
    if t >= knots[n] {
        return n - 1;
    }
    if t <= knots[p] {
        return p;
    }
    let (mut lo, mut hi) = (p, n);
    let mut mid = (lo + hi) / 2;
    while t < knots[mid] || t >= knots[mid + 1] {
        if t < knots[mid] {
            hi = mid;
        } else {
            lo = mid;
        }
        mid = (lo + hi) / 2;
    }
    mid
}

/// Nonzero basis functions in span `span` (algorithm A2.2).
fn basis(span: usize, t: f64, p: usize, knots: &[f64]) -> Vec<f64> {
    let mut n = vec![0.0; p + 1];
    let mut left = vec![0.0; p + 1];
    let mut right = vec![0.0; p + 1];
    n[0] = 1.0;
    for j in 1..=p {
        left[j] = t - knots[span + 1 - j];
        right[j] = knots[span + j] - t;
        let mut saved = 0.0;
        for r in 0..j {
            let den = right[r + 1] + left[j - r];
            let tmp = if den.abs() > 0.0 { n[r] / den } else { 0.0 };
            n[r] = saved + right[r + 1] * tmp;
            saved = left[j - r] * tmp;
        }
        n[j] = saved;
    }
    n
}

impl BSplineSurface {
    fn new(e: Entity<'_>) -> GeomResult<Self> {
        let degree = |name: &str| {
            let degree = (e.get(name))
                .and_then(|v| v.untyped().as_i64())
                .filter(|d| *d >= 1)
                .map(|d| d as usize)
                .ok_or_else(|| invalid(t!("geo-missing", what = "B-spline", attr = name)))?;
            if degree > MAX_DEGREE {
                return Err(unsupported(&t!("geo-bspline-degree", degree = degree)));
            }
            Ok(degree)
        };
        let (pu, pv) = (degree("UDegree")?, degree("VDegree")?);
        let model = e.model();
        let rows = match e.get("ControlPointsList") {
            Some(Value::List(rows)) => rows,
            _ => {
                return Err(invalid(t!(
                    "geo-missing",
                    what = "B-spline",
                    attr = "ControlPointsList"
                )));
            }
        };
        let mut pts: Vec<Vec<DVec3>> = Vec::with_capacity(rows.len());
        for row in &rows {
            let row = row
                .untyped()
                .as_list()
                .ok_or_else(|| invalid(t!("geo-control-bad-list")))?;
            let r = row
                .iter()
                .map(|v| {
                    let id = v
                        .as_ref_id()
                        .ok_or_else(|| invalid(t!("geo-control-bad")))?;
                    point(
                        model
                            .entity(id)
                            .ok_or_else(|| invalid(t!("geo-control-none")))?,
                    )
                })
                .collect::<GeomResult<Vec<_>>>()?;
            pts.push(r);
        }
        let nu = pts.len();
        let nv = pts.first().map_or(0, Vec::len);
        if nu <= pu || nv <= pv || pts.iter().any(|r| r.len() != nv) {
            return Err(invalid(t!("geo-control-net")));
        }
        let weights: Vec<Vec<f64>> = match e.get("WeightsData") {
            Some(Value::List(w)) => w
                .iter()
                .map(|row| {
                    row.untyped()
                        .as_list()
                        .map(|l| {
                            l.iter()
                                .map(|v| v.untyped().as_f64().unwrap_or(1.0))
                                .collect()
                        })
                        .unwrap_or_default()
                })
                .collect(),
            _ => vec![vec![1.0; nv]; nu],
        };
        if weights.len() != nu || weights.iter().any(|r| r.len() != nv) {
            return Err(invalid(t!("geo-bspline-weights")));
        }
        let ctrl: Vec<Vec<DVec4>> = pts
            .iter()
            .zip(&weights)
            .map(|(r, w)| r.iter().zip(w).map(|(p, w)| (*p * *w).extend(*w)).collect())
            .collect();
        let ku = knot_vector(e, "UMultiplicities", "UKnots", nu + pu + 1)?;
        let kv = knot_vector(e, "VMultiplicities", "VKnots", nv + pv + 1)?;
        let mut s = Self {
            pu,
            pv,
            ctrl,
            ku,
            kv,
            su: 1.0,
            sv: 1.0,
            step_u: None,
            step_v: None,
            grid: Vec::new(),
        };
        let (u0, u1, v0, v1) = s.domain();
        if u1 <= u0 || v1 <= v0 {
            return Err(invalid(t!("geo-bspline-empty")));
        }
        // Scales: average length of the lines of the control net.
        let len_u = (0..nv)
            .map(|j| {
                pts.windows(2)
                    .map(|w| w[0][j].distance(w[1][j]))
                    .sum::<f64>()
            })
            .sum::<f64>()
            / nv as f64;
        let len_v = pts
            .iter()
            .map(|r| r.windows(2).map(|w| w[0].distance(w[1])).sum::<f64>())
            .sum::<f64>()
            / nu as f64;
        s.su = (len_u / (u1 - u0)).max(1e-9);
        s.sv = (len_v / (v1 - v0)).max(1e-9);
        // Divisions per direction from the curvature of the control net: with
        // second difference D in m steps, n divisions give a deviation ~
        // D·m²/(8n²).
        let tol = chord_tolerance();
        let second_diff = |get: &dyn Fn(usize, usize) -> DVec3, outer: usize, inner: usize| {
            let mut d: f64 = 0.0;
            for a in 0..outer {
                for b in 1..inner.saturating_sub(1) {
                    d = d.max((get(a, b - 1) - get(a, b) * 2.0 + get(a, b + 1)).length());
                }
            }
            d
        };
        let du = second_diff(&|j, i| pts[i][j], nv, nu);
        let dv = second_diff(&|i, j| pts[i][j], nu, nv);
        let divisions = |d: f64, m: usize| -> usize {
            if tol <= 0.0 {
                return 12;
            }
            (((m - 1) as f64 * (d / (8.0 * tol)).sqrt()).ceil() as usize).clamp(1, 24)
        };
        // Twist (straight lines in both directions, but a non-planar face):
        // with n divisions, the deviation is ~ T/(4n²).
        let (ul, vl) = (nu - 1, nv - 1);
        let twist = (pts[0][0] - pts[ul][0] - pts[0][vl] + pts[ul][vl]).length();
        let ct = if tol > 0.0 {
            ((twist / (4.0 * tol)).sqrt().ceil() as usize).clamp(1, 24)
        } else {
            1
        };
        let (cu, cv) = (divisions(du, nu).max(ct), divisions(dv, nv).max(ct));
        s.step_u = (cu > 1).then(|| (u1 - u0) * s.su / cu as f64);
        s.step_v = (cv > 1).then(|| (v1 - v0) * s.sv / cv as f64);
        let g = 16;
        for i in 0..=g {
            for j in 0..=g {
                let u = u0 + (u1 - u0) * i as f64 / g as f64;
                let v = v0 + (v1 - v0) * j as f64 / g as f64;
                s.grid.push((DVec2::new(u * s.su, v * s.sv), s.eval(u, v)));
            }
        }
        Ok(s)
    }

    /// Surface that closes on itself (tube, thread) with the whole outline on
    /// the seam: each of its points has two positions in (u, v), and what it
    /// encloses is the entire surface. Returns the outline of the domain,
    /// counterclockwise.
    fn whole_domain(&self, uv: &[DVec2]) -> Option<Vec<DVec2>> {
        let (u0, u1, v0, v1) = self.domain();
        let (lo, hi) = (
            DVec2::new(u0 * self.su, v0 * self.sv),
            DVec2::new(u1 * self.su, v1 * self.sv),
        );
        let size = hi - lo;
        let tol = size.length() * 1e-4;
        let near = |a: f64, b: f64| (a - b).abs() <= tol;
        let same = |a: DVec2, b: DVec2| self.eval_scaled(a).distance(self.eval_scaled(b)) <= tol;
        let at = |s: f64, t: f64| lo + DVec2::new(size.x * s, size.y * t);
        let closed = [0.2, 0.5, 0.8]
            .iter()
            .all(|t| same(at(0.0, *t), at(1.0, *t)))
            || [0.2, 0.5, 0.8]
                .iter()
                .all(|t| same(at(*t, 0.0), at(*t, 1.0)));
        let on_edge =
            |q: &DVec2| near(q.x, lo.x) || near(q.x, hi.x) || near(q.y, lo.y) || near(q.y, hi.y);
        // Almost all: the projection of a seam point sometimes does not
        // converge.
        let outside = uv.iter().filter(|q| !on_edge(q)).count();
        if !closed || outside * 10 > uv.len() {
            return None;
        }
        let count =
            |len: f64, step: Option<f64>| step.map_or(1, |s| (len / s).round().max(1.0) as usize);
        let (nu, nv) = (count(size.x, self.step_u), count(size.y, self.step_v));
        let side =
            |a: DVec2, b: DVec2, n: usize| (0..n).map(move |i| a.lerp(b, i as f64 / n as f64));
        let c = [at(0.0, 0.0), at(1.0, 0.0), at(1.0, 1.0), at(0.0, 1.0)];
        Some(
            side(c[0], c[1], nu)
                .chain(side(c[1], c[2], nv))
                .chain(side(c[2], c[3], nu))
                .chain(side(c[3], c[0], nv))
                .collect(),
        )
    }

    fn domain(&self) -> (f64, f64, f64, f64) {
        let nu = self.ctrl.len();
        let nv = self.ctrl[0].len();
        (self.ku[self.pu], self.ku[nu], self.kv[self.pv], self.kv[nv])
    }

    fn eval(&self, u: f64, v: f64) -> DVec3 {
        let nu = self.ctrl.len();
        let nv = self.ctrl[0].len();
        let su = find_span(nu, self.pu, u, &self.ku);
        let sv = find_span(nv, self.pv, v, &self.kv);
        let bu = basis(su, u, self.pu, &self.ku);
        let bv = basis(sv, v, self.pv, &self.kv);
        let mut h = DVec4::ZERO;
        for (i, nu_i) in bu.iter().enumerate() {
            let row = &self.ctrl[su - self.pu + i];
            for (j, nv_j) in bv.iter().enumerate() {
                h += row[sv - self.pv + j] * (nu_i * nv_j);
            }
        }
        if h.w.abs() > 1e-15 {
            h.truncate() / h.w
        } else {
            h.truncate()
        }
    }

    fn eval_scaled(&self, uv: DVec2) -> DVec3 {
        let (u0, u1, v0, v1) = self.domain();
        self.eval(
            (uv.x / self.su).clamp(u0, u1),
            (uv.y / self.sv).clamp(v0, v1),
        )
    }

    /// Gauss-Newton projection starting from the closest sample; if it does not
    /// reach the surface, tries from the next ones.
    fn to_uv(&self, p: DVec3) -> DVec2 {
        const STARTS: usize = 6;
        let (u0, u1, v0, v1) = self.domain();
        let size = (u1 - u0) * self.su + (v1 - v0) * self.sv;
        let mut starts: Vec<(f64, DVec2)> = (self.grid.iter())
            .map(|(uv, q)| (q.distance_squared(p), *uv))
            .collect();
        starts.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut best = (f64::INFINITY, DVec2::new(u0 * self.su, v0 * self.sv));
        for (_, start) in starts.into_iter().take(STARTS) {
            let uv = self.project_from(start, p);
            let dist = self.eval_scaled(uv).distance(p);
            if dist < best.0 {
                best = (dist, uv);
            }
            if dist <= size * 1e-7 {
                break;
            }
        }
        best.1
    }

    fn project_from(&self, start: DVec2, p: DVec3) -> DVec2 {
        let (u0, u1, v0, v1) = self.domain();
        let (mut u, mut v) = (start.x / self.su, start.y / self.sv);
        let (hu, hv) = ((u1 - u0) * 1e-6, (v1 - v0) * 1e-6);
        for _ in 0..12 {
            let s = self.eval(u, v);
            let r = p - s;
            let su = (self.eval((u + hu).min(u1), v) - self.eval((u - hu).max(u0), v))
                / ((u + hu).min(u1) - (u - hu).max(u0));
            let sv = (self.eval(u, (v + hv).min(v1)) - self.eval(u, (v - hv).max(v0)))
                / ((v + hv).min(v1) - (v - hv).max(v0));
            let (a, b, c) = (su.dot(su), su.dot(sv), sv.dot(sv));
            let det = a * c - b * b;
            if det.abs() < 1e-30 {
                break;
            }
            let (ru, rv) = (su.dot(r), sv.dot(r));
            let mut du = (c * ru - b * rv) / det;
            let mut dv = (a * rv - b * ru) / det;
            // On the domain border, with the step pointing outward: moves only
            // along it.
            if (u <= u0 && du < 0.0) || (u >= u1 && du > 0.0) {
                du = 0.0;
                dv = rv / c;
            } else if (v <= v0 && dv < 0.0) || (v >= v1 && dv > 0.0) {
                dv = 0.0;
                du = ru / a;
            }
            u = (u + du).clamp(u0, u1);
            v = (v + dv).clamp(v0, v1);
            if du.abs() < (u1 - u0) * 1e-10 && dv.abs() < (v1 - v0) * 1e-10 {
                break;
            }
        }
        DVec2::new(u * self.su, v * self.sv)
    }
}

#[cfg(test)]
#[path = "surface_tests.rs"]
mod tests;
