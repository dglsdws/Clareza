//! Alignments described without a ready-made curve: by the design data (radii,
//! gradients and lengths of `IfcAlignmentSegment`) or by the classes of the IFC
//! 4.x drafts (`IfcAlignmentCurve`), which the final version replaced.

use clareza_i18n::t;
use clareza_model::{Entity, Value};
use glam::DVec2;

use crate::alignment::{Alignment, Blend, CantStep};
use crate::curve::plane_angle_to_radians;
use crate::linear::Args;
use crate::placement::point;
use crate::planar::{Curvature, Segment, Shape};
use crate::{GeomResult, invalid, unsupported};

/// Builds the segments with the declared angle unit or, if only that way the
/// segments touch each other, in radians or degrees: some files declare one
/// unit and write another.
pub(crate) fn joined(
    build: impl Fn(&dyn Fn(f64) -> f64) -> GeomResult<Vec<Segment>>,
) -> GeomResult<Vec<Segment>> {
    let gap = |segs: &[Segment]| -> f64 {
        (segs.windows(2))
            .map(|w| w[0].at(w[0].length).0.distance(w[1].origin()))
            .sum()
    };
    let declared = build(&plane_angle_to_radians)?;
    let whole: f64 = declared.iter().map(|s| s.length).sum();
    let mut best = (gap(&declared), declared);
    if best.0 > whole * 1e-3 {
        for other in [|v: f64| v, |v: f64| v.to_radians()] {
            let segs = build(&other)?;
            let miss = gap(&segs);
            if miss < best.0 * 0.01 {
                best = (miss, segs);
            }
        }
    }
    Ok(best.1)
}

/// Curvature of a signed radius; zero or absent is a straight line.
fn curvature(radius: f64) -> f64 {
    if radius == 0.0 || !radius.is_finite() {
        0.0
    } else {
        1.0 / radius
    }
}

/// Plan segment from curvature `k0` to `k1`, with the shape of type `kind`.
fn plan_segments(
    kind: &str,
    origin: DVec2,
    angle: f64,
    (k0, k1): (f64, f64),
    length: f64,
) -> GeomResult<Vec<Segment>> {
    let one = |k: Curvature| Ok(vec![Segment::curved(origin, angle, k, 0.0, length)]);
    let shaped = |s: Shape| one(Curvature::transition(k0, k1, length, s));
    match kind {
        "LINE" => one(Curvature::default()),
        "CIRCULARARC" => one(Curvature::constant(if k0 == 0.0 { k1 } else { k0 })),
        "CLOTHOID" | "CLOTHOIDCURVE" => shaped(Shape::Linear),
        "BLOSSCURVE" => shaped(Shape::Bloss),
        "COSINECURVE" => shaped(Shape::Cosine),
        "SINECURVE" => shaped(Shape::Sine),
        "VIENNESEBEND" => shaped(Shape::Viennese),
        "HELMERTCURVE" | "BIQUADRATICPARABOLA" => {
            let half = length / 2.0;
            let piece = |shape, origin, angle, from| {
                let k = Curvature::transition(k0, k1, length, shape);
                Segment::curved(origin, angle, k, from, half)
            };
            let first = piece(Shape::HelmertStart, origin, angle, 0.0);
            let (p, a) = first.at(half);
            Ok(vec![first, piece(Shape::HelmertEnd, p, a, half)])
        }
        // y = x³/(6RL): the curvature grows with x starting from where it is
        // zero.
        "CUBIC" | "CUBICPARABOLA" if k0 != k1 => {
            let rate = (k1 - k0) / length;
            Ok(vec![Segment::polynomial_by_length(
                origin,
                angle,
                &[0.0, 1.0],
                &[0.0, 0.0, 0.0, rate / 6.0],
                k0 / rate,
                length,
            )])
        }
        "CUBIC" | "CUBICPARABOLA" => one(Curvature::constant(k0)),
        other => Err(unsupported(&t!("geo-transition", other = other))),
    }
}

/// Constant gradient `g`, from distance `d` to `d + length`.
fn grade(d: f64, height: f64, length: f64, g: f64) -> Segment {
    let run = length * g.hypot(1.0);
    Segment::curved(
        DVec2::new(d, height),
        g.atan(),
        Curvature::default(),
        0.0,
        run,
    )
}

fn parabola(d: f64, height: f64, length: f64, g0: f64, g1: f64) -> Segment {
    let y = [0.0, g0, (g1 - g0) / (2.0 * length)];
    let origin = DVec2::new(d, height);
    Segment::polynomial(origin, g0.atan(), &[0.0, 1.0], &y, 0.0, length)
}

/// Circular arc of the profile, from gradient `g0` to `g1`.
fn vertical_arc(d: f64, height: f64, length: f64, g0: f64, g1: f64) -> Segment {
    let (a0, a1) = (g0.atan(), g1.atan());
    let k = (a1.sin() - a0.sin()) / length;
    if k.abs() < 1e-12 {
        return grade(d, height, length, g0);
    }
    Segment::curved(
        DVec2::new(d, height),
        a0,
        Curvature::constant(k),
        0.0,
        (a1 - a0) / k,
    )
}

// --- IFC 4.3 design data
// -------------------------------------------

/// What is inside `e`, in file order.
fn children(e: Entity<'_>) -> Vec<Entity<'_>> {
    ["IsNestedBy", "IsDecomposedBy"]
        .iter()
        .flat_map(|i| e.inverse(i))
        .flat_map(|r| r.get_entities("RelatedObjects"))
        .collect()
}

/// The design data (`class`) of the segments of a plan, profile or cant.
fn parameters<'m>(layout: Entity<'m>, class: &str) -> Vec<Entity<'m>> {
    let nested: Vec<Entity<'m>> = (children(layout).into_iter())
        .filter_map(|s| s.get_entity("DesignParameters"))
        .filter(|p| p.is_a(class))
        .collect();
    if !nested.is_empty() {
        return nested;
    }
    // The first 4.3 draft kept the list in the element itself.
    (layout.args().iter().filter_map(Value::as_list).flatten())
        .filter_map(|v| layout.model().entity(v.as_ref_id()?))
        .filter(|p| p.is_a(class))
        .collect()
}

struct Layout<'m> {
    horizontal: Entity<'m>,
    vertical: Option<Entity<'m>>,
    cant: Option<Entity<'m>>,
}

/// Plan, profile and cant of an `IfcAlignment`. A child alignment uses the
/// parent's plan, which in that case has no shape of its own.
fn layout(alignment: Entity<'_>) -> Option<Layout<'_>> {
    if !alignment.is_a("IfcAlignment") {
        return None;
    }
    let own = children(alignment);
    let find = |list: &[Entity<'_>], class: &str| list.iter().position(|e| e.is_a(class));
    let vertical = find(&own, "IfcAlignmentVertical").map(|i| own[i]);
    let horizontal = match find(&own, "IfcAlignmentHorizontal") {
        Some(_) if vertical.is_none() && find(&own, "IfcAlignment").is_some() => return None,
        Some(i) => own[i],
        None => {
            let parent = (["Decomposes", "Nests"].iter())
                .flat_map(|i| alignment.inverse(i))
                .find_map(|r| r.get_entity("RelatingObject"))
                .filter(|p| p.is_a("IfcAlignment"))?;
            let siblings = children(parent);
            siblings[find(&siblings, "IfcAlignmentHorizontal")?]
        }
    };
    Some(Layout {
        horizontal,
        vertical,
        cant: find(&own, "IfcAlignmentCant").map(|i| own[i]),
    })
}

/// Does the alignment have the design data to be drawn without a
/// representation?
pub fn has_design(alignment: Entity<'_>) -> bool {
    layout(alignment)
        .is_some_and(|l| !parameters(l.horizontal, "IfcAlignmentHorizontalSegment").is_empty())
}

/// Last argument: the segment type changes position between drafts.
fn kind(e: Entity<'_>) -> String {
    (e.args().last().and_then(|v| v.untyped().as_enum()))
        .unwrap_or_default()
        .to_ascii_uppercase()
}

/// Alignment computed from the design data.
pub fn from_design(alignment: Entity<'_>) -> GeomResult<Alignment> {
    let l = layout(alignment).ok_or_else(|| invalid(t!("geo-align-no-plan")))?;
    let station = start_station(l.horizontal);
    let length: f64 = (parameters(l.horizontal, "IfcAlignmentHorizontalSegment").iter())
        .filter_map(|p| p.get_f64("SegmentLength"))
        .sum();
    let mut cant = l.cant.map(design_cant).unwrap_or_default();
    let spans: Spans = cant.iter().map(|c| (c.start, c.start + c.length)).collect();
    let profile = l.vertical.map(vertical_spans).unwrap_or_default();
    let zero = first_station(&[spans, profile], length, station);
    for c in &mut cant {
        c.start -= zero;
    }
    let plan = joined(|to_radians| design_plan(l.horizontal, &cant, to_radians))?;
    let profile = match l.vertical {
        Some(v) => design_profile(v, zero)?,
        None => Vec::new(),
    };
    Alignment::new(plan, profile, cant)
}

fn design_plan(
    horizontal: Entity<'_>,
    cant: &[CantStep],
    to_radians: &dyn Fn(f64) -> f64,
) -> GeomResult<Vec<Segment>> {
    let mut plan = Vec::new();
    let mut at = 0.0;
    for p in parameters(horizontal, "IfcAlignmentHorizontalSegment") {
        let num = |name: &str| p.get_f64(name).unwrap_or(0.0);
        let length = num("SegmentLength");
        if length <= 0.0 {
            continue;
        }
        let origin = (p.get_entity("StartPoint"))
            .ok_or_else(|| invalid(t!("geo-plan-no-start")))
            .and_then(point)?
            .truncate();
        let angle = to_radians(num("StartDirection"));
        let radii = (
            curvature(num("StartRadiusOfCurvature")),
            curvature(num("EndRadiusOfCurvature")),
        );
        let kind = kind(p);
        if kind == "VIENNESEBEND" {
            let k = viennese(radii, length, num("GravityCenterLineHeight"), cant, at);
            plan.push(Segment::curved(origin, angle, k, 0.0, length));
        } else {
            plan.extend(plan_segments(&kind, origin, angle, radii, length)?);
        }
        at += length;
    }
    Ok(plan)
}

/// The Viennese bend compensates for the vehicle's roll at the height of the
/// center of gravity.
fn viennese(
    (k0, k1): (f64, f64),
    length: f64,
    height: f64,
    cant: &[CantStep],
    at: f64,
) -> Curvature {
    let mut k = Curvature::transition(k0, k1, length, Shape::Viennese);
    let near = |c: &&CantStep| (c.start - at).abs() < length * 0.01;
    if let Some(c) = cant.iter().find(near) {
        let turned = c.to.1 - c.from.1;
        let f = -420.0 * height / length * turned;
        for (i, a) in [(2, 1.0), (3, -4.0), (4, 5.0), (5, -2.0)] {
            k.poly[i] += a * f / length.powi(i as i32 + 1);
        }
    }
    k
}

/// `StartDistAlong` of the plan, when the draft has it.
fn start_station(horizontal: Entity<'_>) -> f64 {
    let args = horizontal.args();
    (args.get(7).and_then(|v| v.untyped().as_f64())).unwrap_or(0.0)
}

/// Start and end of each segment of the profile or cant.
type Spans = Vec<(f64, f64)>;

/// Where the profile and cant counting starts: zero, or the start station when
/// the distance is that of the whole road. `station` is the one declared in the
/// plan, of length `plan`. Without it, uses the start of the one whose length
/// is closest to the plan's.
fn first_station(layouts: &[Spans], plan: f64, station: f64) -> f64 {
    let ends = |s: &Spans| {
        let first = s.iter().map(|s| s.0).fold(f64::INFINITY, f64::min);
        (first, s.iter().map(|s| s.1).fold(0.0, f64::max))
    };
    let miss = |(a, b): (f64, f64)| (b - a - plan).abs();
    let Some((first, last)) = (layouts.iter())
        .filter(|s| !s.is_empty())
        .map(ends)
        .min_by(|a, b| miss(*a).total_cmp(&miss(*b)))
    else {
        return 0.0;
    };
    if first <= 0.0 {
        0.0
    } else if station > 0.0 && first >= station * (1.0 - 1e-6) {
        station
    } else if first >= plan || miss((first, last)) < plan * 1e-3 {
        first
    } else {
        0.0
    }
}

fn vertical_spans(vertical: Entity<'_>) -> Spans {
    (parameters(vertical, "IfcAlignmentVerticalSegment").iter())
        .filter_map(|p| Some((p.get_f64("StartDistAlong")?, p.get_f64("HorizontalLength")?)))
        .map(|(d, l)| (d, d + l))
        .collect()
}

fn design_profile(vertical: Entity<'_>, zero: f64) -> GeomResult<Vec<Segment>> {
    let params = parameters(vertical, "IfcAlignmentVerticalSegment");
    let num = |p: &Entity<'_>, name: &str| p.get_f64(name).unwrap_or(0.0);
    let mut out = Vec::new();
    let mut previous = String::new();
    for p in &params {
        let length = num(p, "HorizontalLength");
        let kind = kind(*p);
        if length <= 0.0 {
            continue;
        }
        let d = num(p, "StartDistAlong") - zero;
        let h = num(p, "StartHeight");
        let (g0, g1) = (num(p, "StartGradient"), num(p, "EndGradient"));
        out.push(match kind.as_str() {
            "CONSTANTGRADIENT" => grade(d, h, length, g0),
            "PARABOLICARC" => parabola(d, h, length, g0, g1),
            "CIRCULARARC" => vertical_arc(d, h, length, g0, g1),
            "CLOTHOID" => {
                // Goes from the gradient to the arc, or back from it: turns
                // half of what the arc would turn.
                let (a0, a1) = (g0.atan(), g1.atan());
                let run = length / ((a0 + a1) / 2.0).cos();
                let k = 2.0 * (a1 - a0) / run;
                let (k0, k1) = match previous.as_str() {
                    "CIRCULARARC" | "PARABOLICARC" => (k, 0.0),
                    _ => (0.0, k),
                };
                let k = Curvature::transition(k0, k1, run, Shape::Linear);
                Segment::curved(DVec2::new(d, h), a0, k, 0.0, run)
            }
            other => return Err(unsupported(&t!("geo-profile-seg", other = other))),
        });
        previous = kind;
    }
    Ok(out)
}

fn design_cant(cant: Entity<'_>) -> Vec<CantStep> {
    let gauge = cant.get_f64("RailHeadDistance").unwrap_or(0.0);
    let value = |left: f64, right: f64| {
        let sine = if gauge > 0.0 {
            ((right - left) / gauge).clamp(-1.0, 1.0)
        } else {
            0.0
        };
        ((left + right) / 2.0, sine)
    };
    let mut out = Vec::new();
    for p in parameters(cant, "IfcAlignmentCantSegment") {
        let num = |name: &str| p.get_f64(name);
        let length = num("HorizontalLength").unwrap_or(0.0);
        if length <= 0.0 {
            continue;
        }
        let start = num("StartDistAlong").unwrap_or(0.0);
        let (l0, r0) = (
            num("StartCantLeft").unwrap_or(0.0),
            num("StartCantRight").unwrap_or(0.0),
        );
        let from = value(l0, r0);
        let to = value(
            num("EndCantLeft").unwrap_or(l0),
            num("EndCantRight").unwrap_or(r0),
        );
        let mut push = |start, length, from, to, blend| {
            out.push(CantStep {
                start,
                length,
                from,
                to,
                blend,
            });
        };
        let shaped = |s, a, b| Blend::Shape(Curvature::transition(0.0, 1.0, length, s), a, b);
        match kind(p).as_str() {
            "CONSTANTCANT" => push(start, length, from, from, Blend::Constant),
            "BLOSSCURVE" => push(start, length, from, to, shaped(Shape::Bloss, 0.0, length)),
            "COSINECURVE" => push(start, length, from, to, shaped(Shape::Cosine, 0.0, length)),
            "SINECURVE" => push(start, length, from, to, shaped(Shape::Sine, 0.0, length)),
            "VIENNESEBEND" => {
                push(
                    start,
                    length,
                    from,
                    to,
                    shaped(Shape::Viennese, 0.0, length),
                );
            }
            "HELMERTCURVE" => {
                let half = length / 2.0;
                let mid = ((from.0 + to.0) / 2.0, (from.1 + to.1) / 2.0);
                push(
                    start,
                    half,
                    from,
                    mid,
                    shaped(Shape::HelmertStart, 0.0, half),
                );
                push(
                    start + half,
                    half,
                    mid,
                    to,
                    shaped(Shape::HelmertEnd, half, length),
                );
            }
            _ => push(start, length, from, to, Blend::Linear),
        }
    }
    out
}

// --- drafts (IFC4X1 and early 4X3)
// ------------------------------------

/// `IfcAlignmentCurve`, which the final schema does not know.
pub fn is_draft_curve(e: Entity<'_>) -> bool {
    e.class().eq_ignore_ascii_case("IFCALIGNMENTCURVE")
}

pub fn draft_curve(e: Entity<'_>) -> GeomResult<Alignment> {
    let curve = Args::of(e);
    let horizontal = Args::of(
        curve
            .entity(0)
            .ok_or_else(|| invalid(t!("geo-align-curve-no-plan")))?,
    );
    let plan = joined(|to_radians| {
        let mut plan = Vec::new();
        for s in horizontal.list(1) {
            let geometry = (Args::of(s).entity(3)).ok_or_else(|| invalid(t!("geo-plan-empty")))?;
            plan.extend(draft_plan(geometry, to_radians)?);
        }
        Ok(plan)
    })?;
    let profile = match curve.entity(1) {
        Some(v) => {
            let length = plan.iter().map(|s| s.length).sum();
            draft_profile(&Args::of(v).list(0), length, horizontal.num(0))?
        }
        None => Vec::new(),
    };
    Alignment::new(plan, profile, Vec::new())
}

fn draft_plan(e: Entity<'_>, to_radians: &dyn Fn(f64) -> f64) -> GeomResult<Vec<Segment>> {
    let a = Args::of(e);
    let origin = (a.entity(0))
        .ok_or_else(|| invalid(t!("geo-plan-no-first")))
        .and_then(point)?
        .truncate();
    let (angle, length) = (to_radians(a.num(1)), a.num(2));
    if length <= 0.0 {
        return Ok(Vec::new());
    }
    let turn = |i: usize| if a.flag(i) { 1.0 } else { -1.0 };
    match e.class().to_ascii_uppercase().as_str() {
        "IFCLINESEGMENT2D" => plan_segments("LINE", origin, angle, (0.0, 0.0), length),
        "IFCCIRCULARARCSEGMENT2D" => {
            let k = turn(4) * curvature(a.num(3));
            plan_segments("CIRCULARARC", origin, angle, (k, k), length)
        }
        "IFCTRANSITIONCURVESEGMENT2D" => {
            let radii = (turn(5) * curvature(a.num(3)), turn(6) * curvature(a.num(4)));
            plan_segments(&kind(e), origin, angle, radii, length)
        }
        other => Err(unsupported(other)),
    }
}

fn draft_profile(segs: &[Entity<'_>], plan: f64, station: f64) -> GeomResult<Vec<Segment>> {
    let all: Vec<Args<'_>> = segs.iter().map(|s| Args::of(*s)).collect();
    let spans: Spans = (all.iter())
        .map(|s| (s.num(3), s.num(3) + s.num(4)))
        .collect();
    let zero = first_station(&[spans], plan, station);
    let mut out = Vec::new();
    for (i, s) in all.iter().enumerate() {
        let (length, h, g0) = (s.num(4), s.num(5), s.num(6));
        if length <= 0.0 {
            continue;
        }
        let d = s.num(3) - zero;
        let class = s.0.class().to_ascii_uppercase();
        let circular = class == "IFCALIGNMENT2DVERSEGCIRCULARARC";
        // Gradient at the end of the arc, up (1) or down (-1).
        let end = |turn: f64| {
            let change = turn * length * curvature(s.num(7));
            if circular {
                (g0.atan().sin() + change).clamp(-0.99, 0.99).asin().tan()
            } else {
                g0 + change
            }
        };
        out.push(match class.as_str() {
            "IFCALIGNMENT2DVERSEGLINE" => grade(d, h, length, g0),
            "IFCALIGNMENT2DVERSEGPARABOLICARC" | "IFCALIGNMENT2DVERSEGCIRCULARARC" => {
                // Some write `IsConvex` swapped: the next gradient is what
                // decides.
                let turn = match all.get(i + 1) {
                    Some(n) => {
                        let miss = |t: f64| (end(t) - n.num(6)).abs();
                        if miss(1.0) < miss(-1.0) { 1.0 } else { -1.0 }
                    }
                    None if s.flag(8) => -1.0,
                    None => 1.0,
                };
                if circular {
                    vertical_arc(d, h, length, g0, end(turn))
                } else {
                    parabola(d, h, length, g0, end(turn))
                }
            }
            other => return Err(unsupported(other)),
        });
    }
    Ok(out)
}
