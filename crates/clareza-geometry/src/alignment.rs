//! Curve of an alignment (road, railway): the plan, the profile and the
//! superelevation, queried by the distance along the plan.
//!
//! The IFC 4.3 curves live here (`IfcCompositeCurve` of `IfcCurveSegment`,
//! `IfcGradientCurve`, `IfcSegmentedReferenceCurve`); the drafts of the format
//! and the alignments that only carry the design data are in [`crate::design`].

use clareza_i18n::t;
use clareza_model::{Entity, Value};
use glam::{DVec2, DVec3};

use crate::curve::curve_points;
use crate::placement::axis_placement;
use crate::planar::{Curvature, Segment};
use crate::{GeomResult, design, invalid, unsupported};

#[derive(Debug, Clone, Default)]
pub struct Alignment {
    /// Plan segments with the distance at which they start, in order.
    plan: Vec<(f64, Segment)>,
    /// Profile segments: x is the distance along the plan, y is the height.
    profile: Vec<Segment>,
    cant: Vec<CantStep>,
}

/// Position and axes at a point of the alignment.
#[derive(Debug, Clone, Copy)]
pub struct Frame {
    pub origin: DVec3,
    pub along: DVec3,
    pub left: DVec3,
    pub up: DVec3,
}

impl Frame {
    /// The upright axes: without the grade or the superelevation.
    pub fn upright(self) -> Self {
        let along = self.along.with_z(0.0).normalize_or(self.along);
        Self {
            origin: self.origin,
            along,
            left: DVec3::Z.cross(along).normalize_or(self.left),
            up: DVec3::Z,
        }
    }
}

/// Superelevation segment: `(height, sine of the roll)` from start to end. The
/// sine is what follows the rail height.
#[derive(Debug, Clone)]
pub(crate) struct CantStep {
    pub start: f64,
    pub length: f64,
    pub from: (f64, f64),
    pub to: (f64, f64),
    pub blend: Blend,
}

/// How the superelevation goes from one value to the other.
#[derive(Debug, Clone)]
pub(crate) enum Blend {
    /// Stays at the start value.
    Constant,
    Linear,
    /// Follows the variation of this curvature, from one of its points to
    /// another.
    Shape(Curvature, f64, f64),
}

impl CantStep {
    fn at(&self, d: f64) -> (f64, f64) {
        let t = ((d - self.start) / self.length).clamp(0.0, 1.0);
        let q = match &self.blend {
            Blend::Constant => 0.0,
            Blend::Linear => t,
            Blend::Shape(k, a, b) => (k.at(a + t * (b - a)) - k.at(*a)) / (k.at(*b) - k.at(*a)),
        };
        let mix = |a: f64, b: f64| a + q * (b - a);
        (mix(self.from.0, self.to.0), mix(self.from.1, self.to.1))
    }
}

impl Alignment {
    pub(crate) fn new(
        plan: impl IntoIterator<Item = Segment>,
        mut profile: Vec<Segment>,
        mut cant: Vec<CantStep>,
    ) -> GeomResult<Self> {
        let mut at = 0.0;
        let plan: Vec<(f64, Segment)> = (plan.into_iter())
            .filter(|s| s.length > 0.0)
            .map(|s| {
                let start = at;
                at += s.length;
                (start, s)
            })
            .collect();
        if plan.is_empty() {
            return Err(invalid(t!("geo-align-no-plan-segs")));
        }
        profile.retain(|s| s.length > 0.0);
        profile.sort_by(|a, b| a.origin().x.total_cmp(&b.origin().x));
        cant.retain(|c| c.length > 0.0);
        cant.sort_by(|a, b| a.start.total_cmp(&b.start));
        Ok(Self {
            plan,
            profile,
            cant,
        })
    }

    /// Is this curve an alignment (and not an ordinary curve)?
    pub fn is_alignment(e: Entity<'_>) -> bool {
        e.is_a("IfcGradientCurve")
            || e.is_a("IfcSegmentedReferenceCurve")
            || design::is_draft_curve(e)
            || (e.is_a("IfcCompositeCurve")
                && (e.get_entities("Segments").iter()).any(|s| s.is_a("IfcCurveSegment")))
    }

    pub fn from_curve(e: Entity<'_>) -> GeomResult<Self> {
        let _depth = crate::DepthGuard::enter(e.class())?;
        if design::is_draft_curve(e) {
            return design::draft_curve(e);
        }
        let base = || {
            e.get_entity("BaseCurve")
                .ok_or_else(|| invalid(t!("geo-missing", what = e.class(), attr = "BaseCurve")))
        };
        if e.is_a("IfcSegmentedReferenceCurve") {
            let mut out = Self::from_curve(base()?)?;
            out.cant = cant_steps(e)?;
            return Ok(out);
        }
        if e.is_a("IfcGradientCurve") {
            let out = Self::from_curve(base()?)?;
            return Self::new(out.plan.into_iter().map(|p| p.1), segments(e)?, Vec::new());
        }
        if Self::is_alignment(e) {
            return Self::new(segments(e)?, Vec::new(), Vec::new());
        }
        let points = curve_points(e)?;
        let straight = points.windows(2).map(|w| {
            let d = (w[1] - w[0]).truncate();
            Segment::curved(
                w[0].truncate(),
                d.to_angle(),
                Curvature::default(),
                0.0,
                d.length(),
            )
        });
        Self::new(straight, Vec::new(), Vec::new())
    }

    /// Distances at which the alignment starts and ends: where there is both
    /// plan and profile.
    pub fn range(&self) -> (f64, f64) {
        let last = &self.plan[self.plan.len() - 1];
        let plan = (0.0, last.0 + last.1.length);
        let (Some(a), Some(b)) = (self.profile.first(), self.profile.last()) else {
            return plan;
        };
        let both = (plan.0.max(a.origin().x), plan.1.min(b.at(b.length).0.x));
        if both.1 > both.0 { both } else { plan }
    }

    /// Point and axes at distance `d` along the plan.
    pub fn frame(&self, d: f64) -> Frame {
        let i = self.plan.partition_point(|(s, _)| *s <= d).max(1) - 1;
        let (start, seg) = &self.plan[i];
        let (p, heading) = seg.at(d - start);
        let (z, slope) = match self.profile.partition_point(|s| s.origin().x <= d).max(1) {
            i if i <= self.profile.len() => {
                let seg = &self.profile[i - 1];
                let (p, slope) = seg.at(seg.at_x(d));
                // Past the profile, the last grade continues.
                (p.y + (d - p.x) * slope.tan(), slope)
            }
            _ => (0.0, 0.0),
        };
        let (raised, sine) = match self.cant.partition_point(|c| c.start <= d).max(1) {
            i if i <= self.cant.len() => self.cant[i - 1].at(d),
            _ => (0.0, 0.0),
        };
        let roll = sine.clamp(-1.0, 1.0).asin();
        let ahead = DVec2::from_angle(heading);
        let along = (ahead * slope.cos()).extend(slope.sin());
        let left = ahead.perp().extend(0.0);
        let up = along.cross(left);
        Frame {
            origin: p.extend(z + raised),
            along,
            left: left * roll.cos() - up * roll.sin(),
            up: up * roll.cos() + left * roll.sin(),
        }
    }

    /// Distances that are enough for the chord to stay within `tol` of the
    /// curve, unordered.
    pub fn marks(&self, tol: f64) -> Vec<f64> {
        let mut at = Vec::new();
        let mut add = |n: usize, d: &dyn Fn(f64) -> f64| {
            at.extend((0..=n).map(|i| d(i as f64 / n as f64)));
        };
        for (start, seg) in &self.plan {
            add(seg.divisions(tol), &|q| start + q * seg.length);
        }
        for seg in &self.profile {
            add(seg.divisions(tol), &|q| seg.at(q * seg.length).0.x);
        }
        for c in &self.cant {
            let n = if c.from.0 == c.to.0 { 1 } else { 16 };
            add(n, &|q| c.start + q * c.length);
        }
        at
    }
}

/// Measure of an `IfcCurveSegment`: length or curve parameter.
#[derive(Debug, Clone, Copy)]
struct Measure {
    value: f64,
    parameter: bool,
}

fn measure(e: Entity<'_>, name: &str) -> GeomResult<Measure> {
    let v = e.get(name);
    let parameter = matches!(
        &v,
        Some(Value::Typed(t, _)) if t.eq_ignore_ascii_case("IFCPARAMETERVALUE")
    );
    let value = match v {
        None | Some(Value::Null) => 0.0,
        Some(v) => (v.untyped().as_f64())
            .ok_or_else(|| invalid(t!("geo-align-not-number", name = name)))?,
    };
    Ok(Measure { value, parameter })
}

/// Drawn segments of a composite curve; zero-length ones, which only mark the
/// end, are left out.
fn segments(e: Entity<'_>) -> GeomResult<Vec<Segment>> {
    design::joined(|to_radians| {
        let mut out = Vec::new();
        for s in e.get_entities("Segments") {
            if s.is_a("IfcCurveSegment") {
                out.extend(curve_segment(s, to_radians)?);
            } else {
                return Err(unsupported(s.class()));
            }
        }
        Ok(out)
    })
}

fn curve_segment(e: Entity<'_>, to_radians: &dyn Fn(f64) -> f64) -> GeomResult<Option<Segment>> {
    let start = measure(e, "SegmentStart")?;
    let length = measure(e, "SegmentLength")?;
    if length.value == 0.0 {
        return Ok(None);
    }
    let placement = (e.get_entity("Placement"))
        .ok_or_else(|| invalid(t!("geo-align-seg-no-placement")))
        .and_then(axis_placement)?;
    let origin = placement.w_axis.truncate().truncate();
    let angle = placement.x_axis.truncate().truncate().to_angle();
    let parent =
        (e.get_entity("ParentCurve")).ok_or_else(|| invalid(t!("geo-align-seg-no-parent")))?;

    if parent.is_a("IfcPolynomialCurve") {
        let terms = |name: &str| -> Vec<f64> {
            (parent.get(name).as_ref().and_then(|v| v.as_list()))
                .map(|l| l.iter().filter_map(|v| v.untyped().as_f64()).collect())
                .unwrap_or_default()
        };
        let (x, y) = (terms("CoefficientsX"), terms("CoefficientsY"));
        if x.len() < 2 && y.len() < 2 {
            return Err(invalid(t!("geo-poly-no-coefs")));
        }
        let (a, l) = (start.value, length.value);
        return Ok(Some(if length.parameter {
            Segment::polynomial(origin, angle, &x, &y, a, a + l)
        } else {
            Segment::polynomial_by_length(origin, angle, &x, &y, a, l)
        }));
    }

    // Curve length per parameter unit.
    let mut unit = 1.0;
    let curvature = if parent.is_a("IfcLine") {
        let vector = parent.get_entity("Dir");
        unit = (vector.and_then(|d| d.get_f64("Magnitude"))).unwrap_or(1.0);
        Curvature::default()
    } else if parent.is_a("IfcCircle") {
        let radius = parent.get_f64("Radius").unwrap_or(0.0);
        if radius <= 0.0 {
            return Err(invalid(t!("geo-align-no-radius")));
        }
        Curvature::constant(1.0 / radius)
    } else {
        spiral(parent, length.value.abs())?.ok_or_else(|| unsupported(parent.class()))?
    };
    let along = |m: Measure| match m.parameter {
        true if parent.is_a("IfcCircle") => {
            to_radians(m.value) * parent.get_f64("Radius").unwrap_or(0.0)
        }
        true => m.value * unit,
        false => m.value,
    };
    Ok(Some(Segment::curved(
        origin,
        angle,
        curvature,
        along(start),
        along(length),
    )))
}

/// Curvature of a transition, or `None` if the class is not one.
///
/// Each `A` term is a length: in the standard it is worth `1/A` in the constant
/// term, `1/A²` in the linear one, `1/A³` in the quadratic one and so on, with
/// the sign of `A`. In the RC drafts the exponent is one less and the constant
/// is the curvature itself.
fn spiral(e: Entity<'_>, length: f64) -> GeomResult<Option<Curvature>> {
    let signed = |a: f64, power: i32| match a {
        0.0 => 0.0,
        a => a.signum() * a.abs().powi(-power),
    };
    let mut out = Curvature {
        length,
        ..Curvature::default()
    };
    // The draft names, with the terms in another order and already in
    // curvature.
    let class = e.class();
    if class.eq_ignore_ascii_case("IFCCOSINE") || class.eq_ignore_ascii_case("IFCSINE") {
        let args = e.args();
        let term = |i: usize| (args.get(i).and_then(|v| v.untyped().as_f64())).unwrap_or(0.0);
        if class.eq_ignore_ascii_case("IFCCOSINE") {
            out.cos = term(1);
            out.poly[0] = term(2);
        } else {
            out.sin = term(1);
            out.poly[1] = signed(term(2), 1);
            out.poly[0] = term(3);
        }
        return Ok(Some(out));
    }
    if e.is_a("IfcClothoid") {
        out.poly[1] = signed(e.get_f64("ClothoidConstant").unwrap_or(0.0), 2);
        return Ok(Some(out));
    }
    if !e.is_a("IfcSpiral") {
        return Ok(None);
    }
    const TERMS: [&str; 8] = [
        "ConstantTerm",
        "LinearTerm",
        "QuadraticTerm",
        "CubicTerm",
        "QuarticTerm",
        "QuinticTerm",
        "SexticTerm",
        "SepticTerm",
    ];
    let draft = (e.model().declared_schema())
        .to_ascii_uppercase()
        .contains("_RC");
    let term = |name: &str| e.get_f64(name).unwrap_or(0.0);
    for (i, name) in TERMS.iter().enumerate() {
        out.poly[i] = match (draft, i) {
            (true, 0) => term(name),
            (true, _) => signed(term(name), i as i32),
            (false, _) => signed(term(name), i as i32 + 1),
        };
    }
    out.cos = signed(term("CosineTerm"), 1);
    out.sin = signed(term("SineTerm"), 1);
    if out
        == (Curvature {
            length,
            ..Curvature::default()
        })
    {
        return Err(invalid(t!("geo-spiral-no-terms", class = class)));
    }
    Ok(Some(out))
}

/// Superelevation: each segment goes from the value of its `Placement` to that
/// of the next one, with the variation of its curve. The roll comes from the
/// `Axis` direction.
fn cant_steps(e: Entity<'_>) -> GeomResult<Vec<CantStep>> {
    struct Mark {
        d: f64,
        value: (f64, f64),
        slope: f64,
    }
    let mark = |p: Entity<'_>| -> GeomResult<Mark> {
        let m = axis_placement(p)?;
        // A roll of more than 45° does not exist: whoever writes it swapped the
        // Z axis for Y (without roll, `(0, 1, 0)` comes through).
        let (y, z) = (m.z_axis.y, m.z_axis.z);
        let sine = if y.abs() > z.abs() { -z } else { y } / y.hypot(z);
        Ok(Mark {
            d: m.w_axis.x,
            value: (m.w_axis.y, sine),
            slope: m.x_axis.y / m.x_axis.x,
        })
    };
    let segs = e.get_entities("Segments");
    let mut marks = Vec::with_capacity(segs.len() + 1);
    for s in &segs {
        let p = (s.get_entity("Placement")).ok_or_else(|| invalid(t!("geo-cant-no-placement")))?;
        marks.push(mark(p)?);
    }
    if let Some(p) = e.get_entity("EndPoint") {
        marks.push(mark(p)?);
    }
    let mut out = Vec::new();
    for (i, s) in segs.iter().enumerate() {
        let from = &marks[i];
        let (start, length) = (measure(*s, "SegmentStart")?, measure(*s, "SegmentLength")?);
        if length.value == 0.0 {
            continue;
        }
        let shape = (s.get_entity("ParentCurve"))
            .map(|c| spiral(c, length.value.abs()))
            .transpose()?
            .flatten()
            .map(|k| Blend::Shape(k, start.value, start.value + length.value))
            .filter(|b| match b {
                Blend::Shape(k, a, b) => (k.at(*b) - k.at(*a)).abs() > 1e-15,
                _ => false,
            });
        let next = marks.get(i + 1);
        let to = next.map_or(from.value, |m| m.value);
        // The length is that of the inclined curve; the distance is that of the
        // next segment.
        let run = (next.map(|m| m.d - from.d))
            .filter(|run| (run / length.value.abs() - 1.0).abs() < 0.1)
            .unwrap_or(length.value.abs());
        // A flat line stays at its value; if the next one differs, it is a
        // step.
        let flat = from.slope.abs() < 1e-9 && (to.0 - from.value.0).abs() > 1e-9;
        out.push(CantStep {
            start: from.d,
            length: run,
            from: from.value,
            to,
            blend: match shape {
                Some(shape) => shape,
                None if flat => Blend::Constant,
                None => Blend::Linear,
            },
        });
    }
    Ok(out)
}
