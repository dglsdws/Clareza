//! What is positioned by distance along a curve: objects
//! (`IfcLinearPlacement`), offset curves (`IfcOffsetCurveByDistances`) and the
//! sections of solids that run along an alignment.
//!
//! In the IFC 4.3 drafts the same entities have other attributes; that is why
//! they are read by position.

use clareza_i18n::t;
use clareza_model::{Entity, Value};
use glam::{DMat4, DVec2, DVec3, Vec3Swizzles};

use crate::alignment::{Alignment, Frame};
use crate::curve::curve_points;
use crate::placement::{axis_placement, direction, object_placement};
use crate::{GeomResult, invalid, unsupported};

/// Curve traversed by distance.
#[derive(Debug, Clone)]
pub enum Directrix {
    Alignment(Alignment),
    /// Ordinary curve: points with the accumulated distance.
    Points(Vec<(f64, DVec3)>),
    /// Parallel to another one. The distances are those of the basis curve,
    /// with the lateral (to the left) and vertical offset at each one.
    Offset(Box<Directrix>, Vec<(f64, DVec2)>),
}

impl Directrix {
    /// Curves whose points are given by distance, not by a parameter.
    pub fn is_by_distance(e: Entity<'_>) -> bool {
        e.is_a("IfcOffsetCurveByDistances") || Alignment::is_alignment(e)
    }

    pub fn from_curve(e: Entity<'_>) -> GeomResult<Self> {
        let _depth = crate::DepthGuard::enter(e.class())?;
        if e.is_a("IfcOffsetCurveByDistances") {
            let args = Args::of(e);
            let base = args
                .entity(0)
                .ok_or_else(|| invalid(t!("geo-no-attr", attr = "BasisCurve")))?;
            let mut at = Vec::new();
            for p in args.list(1) {
                let spot = Spot::read(p)?;
                at.push((spot.distance, spot.offset.yz()));
            }
            if at.is_empty() {
                return Err(invalid(t!("geo-offset-none")));
            }
            at.sort_by(|a, b| a.0.total_cmp(&b.0));
            return Ok(Self::Offset(Box::new(Self::from_curve(base)?), at));
        }
        if Alignment::is_alignment(e) {
            return Ok(Self::Alignment(Alignment::from_curve(e)?));
        }
        let mut out: Vec<(f64, DVec3)> = Vec::new();
        for p in curve_points(e)? {
            let d = out.last().map_or(0.0, |(d, q)| d + q.distance(p));
            if out.last().is_none_or(|(before, _)| d > *before) {
                out.push((d, p));
            }
        }
        if out.len() < 2 {
            return Err(invalid(t!("geo-curve-no-length")));
        }
        Ok(Self::Points(out))
    }

    pub fn range(&self) -> (f64, f64) {
        match self {
            Self::Alignment(a) => a.range(),
            Self::Points(p) => (0.0, p[p.len() - 1].0),
            Self::Offset(base, _) => base.range(),
        }
    }

    /// Point and axes at distance `d`. Beyond the curve, continues straight.
    pub fn frame(&self, d: f64) -> Frame {
        match self {
            Self::Alignment(a) => a.frame(d),
            Self::Points(p) => {
                let i = (p.partition_point(|(s, _)| *s <= d)).clamp(1, p.len() - 1);
                let ((s, a), (_, b)) = (p[i - 1], p[i]);
                let along = (b - a).normalize();
                // At a vertex, the section lies on the bisector.
                let bent = match i >= 2 && d - s < 1e-9 {
                    true => (along + (a - p[i - 2].1).normalize()).normalize_or(along),
                    false => along,
                };
                facing(a + along * (d - s), bent)
            }
            Self::Offset(base, at) => {
                let side = |d: f64| {
                    let f = base.frame(d);
                    let o = lerp_at(at, d, |a, b, q| a.lerp(*b, q));
                    (f, f.origin + f.left * o.x + f.up * o.y)
                };
                let (f, origin) = side(d);
                // Where the offset changes, the parallel points another way.
                const H: f64 = 1e-3;
                let along = (side(d + H).1 - side(d - H).1).normalize_or(f.along);
                let left = (f.left - along * f.left.dot(along)).normalize_or(f.left);
                Frame {
                    origin,
                    along,
                    left,
                    up: along.cross(left),
                }
            }
        }
    }

    /// Distances between `from` and `to`, inclusive, enough for the chord not
    /// to stray more than `tol` from the curve.
    pub fn marks(&self, from: f64, to: f64, tol: f64) -> Vec<f64> {
        let mut at = vec![from, to];
        self.add_marks(&mut at, tol);
        at.retain(|d| (from..=to).contains(d));
        at.sort_by(f64::total_cmp);
        let near = (to - from) * 1e-9;
        at.dedup_by(|b, a| *b - *a <= near);
        at
    }

    fn add_marks(&self, out: &mut Vec<f64>, tol: f64) {
        match self {
            Self::Alignment(a) => out.extend(a.marks(tol)),
            Self::Points(p) => out.extend(p.iter().map(|p| p.0)),
            Self::Offset(base, at) => {
                base.add_marks(out, tol);
                out.extend(at.iter().map(|p| p.0));
            }
        }
    }

    pub fn points(&self, tol: f64) -> Vec<DVec3> {
        let (from, to) = self.range();
        (self.marks(from, to, tol).into_iter())
            .map(|d| self.frame(d).origin)
            .collect()
    }
}

/// Axes of someone looking toward `along`, with the lateral one horizontal.
fn facing(origin: DVec3, along: DVec3) -> Frame {
    let left = DVec3::Z.cross(along).normalize_or(DVec3::Y);
    Frame {
        origin,
        along,
        left,
        up: along.cross(left),
    }
}

/// Value at distance `d` among those in the list; before the first and after
/// the last, theirs is kept.
pub fn lerp_at<T: Clone>(at: &[(f64, T)], d: f64, mix: impl Fn(&T, &T, f64) -> T) -> T {
    let i = at.partition_point(|(s, _)| *s <= d);
    if i == 0 {
        return at[0].1.clone();
    }
    let (s, a) = &at[i - 1];
    match at.get(i) {
        Some((e, b)) => mix(a, b, (d - s) / (e - s)),
        None => a.clone(),
    }
}

/// A position along a curve.
pub struct Spot<'m> {
    pub distance: f64,
    /// Forward, left and up.
    pub offset: DVec3,
    pub curve: Option<Entity<'m>>,
    /// Z and X axes given in place of those of the curve, in file coordinates.
    axis: Option<DVec3>,
    reference: Option<DVec3>,
}

impl<'m> Spot<'m> {
    /// `IfcAxis2PlacementLinear`, `IfcPointByDistanceExpression` or, in the
    /// drafts, `IfcDistanceExpression`.
    pub fn read(e: Entity<'m>) -> GeomResult<Self> {
        let args = Args::of(e);
        if e.is_a("IfcAxis2PlacementLinear") {
            let location = args
                .entity(0)
                .ok_or_else(|| invalid(t!("geo-no-attr", attr = "Location")))?;
            let given = |i: usize| args.entity(i).map(direction).transpose();
            return Ok(Self {
                axis: given(1)?,
                reference: given(2)?,
                ..Self::point(location)?
            });
        }
        Self::point(e)
    }

    fn point(e: Entity<'m>) -> GeomResult<Self> {
        let args = Args::of(e);
        let class = e.class();
        let known = ["IFCPOINTBYDISTANCEEXPRESSION", "IFCDISTANCEEXPRESSION"];
        if !known.iter().any(|k| class.eq_ignore_ascii_case(k)) {
            return Err(unsupported(class));
        }
        let distance = (args.1.first().and_then(|v| v.untyped().as_f64())).ok_or_else(|| {
            invalid(t!(
                "geo-missing",
                what = format!("#{}", e.id()),
                attr = "DistanceAlong"
            ))
        })?;
        Ok(Self {
            distance,
            offset: DVec3::new(args.num(3), args.num(1), args.num(2)),
            curve: args.entity(4),
            axis: None,
            reference: None,
        })
    }

    /// Only the distance, on the curve.
    pub fn at(distance: f64) -> Self {
        Self {
            distance,
            offset: DVec3::ZERO,
            curve: None,
            axis: None,
            reference: None,
        }
    }

    /// Point and axes on the curve, with the offsets already applied.
    pub fn frame(&self, curve: &Directrix) -> Frame {
        let f = curve.frame(self.distance);
        let o = self.offset;
        let origin = f.origin + f.along * o.x + f.left * o.y + f.up * o.z;
        if self.axis.is_none() && self.reference.is_none() {
            return Frame { origin, ..f };
        }
        oriented(origin, self.reference, self.axis.unwrap_or(f.up), &f)
    }
}

/// Axes with Z along `up` and X as close as possible to `x`.
fn oriented(origin: DVec3, x: Option<DVec3>, up: DVec3, curve: &Frame) -> Frame {
    let up = up.normalize_or(curve.up);
    let x = x.unwrap_or(curve.along);
    let along = (x - up * x.dot(up)).normalize_or(curve.along);
    Frame {
        origin,
        along,
        left: up.cross(along),
        up,
    }
}

fn matrix(f: &Frame) -> DMat4 {
    DMat4::from_cols(
        f.along.extend(0.0),
        f.left.extend(0.0),
        f.up.extend(0.0),
        f.origin.extend(1.0),
    )
}

/// `IfcLinearPlacement` → matrix in the file system.
///
/// `CartesianPosition`, the position already computed by the exporter, only
/// counts when the computation is not possible: in some files it is just a
/// placeholder.
pub fn linear_placement(e: Entity<'_>) -> GeomResult<DMat4> {
    let args = Args::of(e);
    // Final: parent, position, cartesian. Drafts: [parent,] curve, distance,
    // orientation, cartesian.
    let parent = args.linear_parent();
    let first = usize::from(matches!(args.1.len(), 3 | 5));
    // Before summing the distances, which therefore need not fear a cycle.
    let base = match parent {
        Some(p) => curve_system(p)?,
        None => DMat4::IDENTITY,
    };
    let placed = || -> GeomResult<DMat4> {
        let missing = || invalid(t!("geo-no-linear-spot", id = e.id()));
        if args.1.len() == 3 {
            let mut spot = Spot::read(args.entity(1).ok_or_else(missing)?)?;
            let curve = spot.curve.ok_or_else(missing)?;
            for at in parents_on(curve, parent) {
                let at = at?;
                spot.distance += at.distance;
                spot.offset += at.offset;
            }
            return Ok(matrix(&spot.frame(&Directrix::from_curve(curve)?)));
        }
        let curve = Directrix::from_curve(args.entity(first).ok_or_else(missing)?)?;
        let spot = Spot::read(args.entity(first + 1).ok_or_else(missing)?)?;
        let mut f = spot.frame(&curve);
        if let Some(o) = args.entity(first + 2) {
            let o = Args::of(o);
            let given = |i: usize| o.entity(i).map(direction).transpose();
            f = oriented(f.origin, given(0)?, given(1)?.unwrap_or(DVec3::Z), &f);
        }
        Ok(matrix(&f))
    };
    let own = placed().or_else(|error| {
        let ready = args.1.len().checked_sub(1).and_then(|i| args.entity(i));
        match ready.filter(|p| p.is_a("IfcAxis2Placement3D")) {
            Some(p) => axis_placement(p),
            None => Err(error),
        }
    })?;
    Ok(base * own)
}

/// Parents positioned on the same curve: the child's distance and offsets count
/// from theirs.
fn parents_on<'m>(
    curve: Entity<'m>,
    parent: Option<Entity<'m>>,
) -> impl Iterator<Item = GeomResult<Spot<'m>>> {
    let mut at = parent;
    std::iter::from_fn(move || {
        let args = Args::of(at.filter(|p| p.is_a("IfcLinearPlacement"))?);
        let spot = Spot::read(args.entity(1)?);
        at = args.linear_parent();
        match &spot {
            Ok(s) if s.curve.map(|c| c.id()) != Some(curve.id()) => None,
            _ => Some(spot),
        }
    })
}

/// System the curve is in: that of the first parent outside the alignments.
fn curve_system(parent: Entity<'_>) -> GeomResult<DMat4> {
    let mut at = parent;
    for _ in 0..64 {
        if !at.is_a("IfcLinearPlacement") {
            return object_placement(at);
        }
        let args = Args::of(at);
        match args.linear_parent() {
            Some(p) => at = p,
            None => return Ok(DMat4::IDENTITY),
        }
    }
    Err(invalid(t!("geo-linear-cyclic")))
}

/// Attributes by position.
pub struct Args<'m>(pub Entity<'m>, pub Vec<Value<'m>>);

impl<'m> Args<'m> {
    pub fn of(e: Entity<'m>) -> Self {
        Self(e, e.args())
    }

    /// What an `IfcLinearPlacement` is relative to: some drafts do not have it.
    fn linear_parent(&self) -> Option<Entity<'m>> {
        self.entity(0).filter(|_| matches!(self.1.len(), 3 | 5))
    }

    pub fn num(&self, i: usize) -> f64 {
        (self.1.get(i).and_then(|v| v.untyped().as_f64())).unwrap_or(0.0)
    }

    pub fn flag(&self, i: usize) -> bool {
        self.1.get(i).and_then(|v| v.untyped().as_bool()) == Some(true)
    }

    pub fn entity(&self, i: usize) -> Option<Entity<'m>> {
        self.0.model().entity(self.1.get(i)?.as_ref_id()?)
    }

    pub fn list(&self, i: usize) -> Vec<Entity<'m>> {
        (self.1.get(i).and_then(Value::as_list).into_iter().flatten())
            .filter_map(|v| self.0.model().entity(v.as_ref_id()?))
            .collect()
    }
}
