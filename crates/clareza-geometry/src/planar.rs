//! Segments of an alignment in a plane: in plan (x, y) or in profile (distance,
//! height). Line, arc and transitions are the same thing, a curvature that
//! varies with length; only the polynomial curve is given by x(t), y(t).

use std::f64::consts::{PI, TAU};

use glam::DVec2;

/// Curvature along the length `t`: Σ aᵢ·tⁱ + c·cos(πt/L) + s·sin(2πt/L).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Curvature {
    pub poly: [f64; 8],
    pub cos: f64,
    pub sin: f64,
    /// `L`, only for the cosine and sine terms.
    pub length: f64,
}

impl Curvature {
    pub fn constant(k: f64) -> Self {
        let mut c = Self::default();
        c.poly[0] = k;
        c
    }

    /// From `k0` to `k1` over the length `length`, with the shape `shape`.
    pub fn transition(k0: f64, k1: f64, length: f64, shape: Shape) -> Self {
        let d = k1 - k0;
        let mut c = Self::constant(k0);
        c.length = length;
        let mut set = |terms: &[(usize, f64)]| {
            for &(i, a) in terms {
                c.poly[i] += a * d / length.powi(i as i32);
            }
        };
        match shape {
            Shape::Linear => set(&[(1, 1.0)]),
            Shape::Bloss => set(&[(2, 3.0), (3, -2.0)]),
            Shape::HelmertStart => set(&[(2, 2.0)]),
            Shape::HelmertEnd => set(&[(0, -1.0), (1, 4.0), (2, -2.0)]),
            Shape::Viennese => set(&[(4, 35.0), (5, -84.0), (6, 70.0), (7, -20.0)]),
            Shape::Cosine => {
                set(&[(0, 0.5)]);
                c.cos = -0.5 * d;
            }
            Shape::Sine => {
                set(&[(1, 1.0)]);
                c.sin = -d / TAU;
            }
        }
        c
    }

    pub fn at(&self, t: f64) -> f64 {
        let poly = self.poly.iter().rev().fold(0.0, |acc, a| acc * t + a);
        if self.length <= 0.0 {
            return poly;
        }
        poly + self.cos * (PI * t / self.length).cos() + self.sin * (TAU * t / self.length).sin()
    }

    /// Accumulated direction since `t = 0`: the integral of [`Self::at`].
    fn angle(&self, t: f64) -> f64 {
        let poly = (self.poly.iter().enumerate().rev())
            .fold(0.0, |acc, (i, a)| acc * t + a / (i + 1) as f64)
            * t;
        if self.length <= 0.0 {
            return poly;
        }
        let (c, s) = (PI / self.length, TAU / self.length);
        poly + self.cos * (c * t).sin() / c + self.sin * (1.0 - (s * t).cos()) / s
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    Linear,
    Bloss,
    /// The first and second halves of the same transition, both measured from
    /// its start.
    HelmertStart,
    HelmertEnd,
    Viennese,
    Cosine,
    Sine,
}

#[derive(Debug, Clone)]
enum Form {
    /// Traversed from `start` in the direction `dir` (1 or -1).
    Curved {
        curvature: Curvature,
        start: f64,
        dir: f64,
    },
    /// Coefficients of x(t) and y(t), from `t0` to `t1`.
    Polynomial {
        x: Vec<f64>,
        y: Vec<f64>,
        t0: f64,
        t1: f64,
    },
}

/// Segment with a given start and direction, traversed from 0 to
/// [`Self::length`].
#[derive(Debug, Clone)]
pub struct Segment {
    pub length: f64,
    origin: DVec2,
    angle: f64,
    form: Form,
    /// Positions already summed, at equal intervals (of length or of `t`).
    nodes: Vec<Node>,
}

#[derive(Debug, Clone, Copy)]
struct Node {
    /// Length traveled.
    s: f64,
    /// Position with the start at zero and the initial direction along X.
    p: DVec2,
}

/// 5-point Gauss-Legendre quadrature over `a..b`.
fn integrate<T: std::ops::Add<Output = T> + std::ops::Mul<f64, Output = T>>(
    a: f64,
    b: f64,
    zero: T,
    f: impl Fn(f64) -> T,
) -> T {
    const X: [f64; 3] = [0.0, 0.538_469_310_105_683_1, 0.906_179_845_938_664];
    const W: [f64; 3] = [
        0.568_888_888_888_888_9,
        0.478_628_670_499_366_47,
        0.236_926_885_056_189_08,
    ];
    let (m, h) = ((a + b) / 2.0, (b - a) / 2.0);
    let mut sum = zero + f(m) * W[0];
    for k in 1..3 {
        sum = sum + f(m - h * X[k]) * W[k] + f(m + h * X[k]) * W[k];
    }
    sum * h
}

fn horner(c: &[f64], t: f64) -> f64 {
    c.iter().rev().fold(0.0, |acc, a| acc * t + a)
}

fn slope(c: &[f64], t: f64) -> f64 {
    (c.iter().enumerate().skip(1).rev()).fold(0.0, |acc, (i, a)| acc * t + a * i as f64)
}

/// Limit of points stored per segment.
const MAX_NODES: usize = 4096;

impl Segment {
    /// Segment of length `length` (signed: negative traverses the curve
    /// backwards) starting at `start` on a curve with curvature `curvature`.
    pub fn curved(
        origin: DVec2,
        angle: f64,
        curvature: Curvature,
        start: f64,
        length: f64,
    ) -> Self {
        let dir = if length < 0.0 { -1.0 } else { 1.0 };
        let length = length.abs();
        let mut out = Self {
            length,
            origin,
            angle,
            form: Form::Curved {
                curvature,
                start,
                dir,
            },
            nodes: Vec::new(),
        };
        // Up to 0.1 rad per interval, the quadrature error is smaller than
        // rounding.
        let peak = (0..=32)
            .map(|i| {
                curvature
                    .at(start + dir * length * f64::from(i) / 32.0)
                    .abs()
            })
            .fold(0.0, f64::max);
        let n = ((peak * length / 0.1).ceil() as usize).clamp(1, MAX_NODES);
        out.fill(n, |out, a, b| {
            let p = integrate(a, b, DVec2::ZERO, |s| DVec2::from_angle(out.turn(s)));
            (p, b - a)
        });
        out
    }

    /// Segment of a curve x(t), y(t), from `t0` to `t1`.
    pub fn polynomial(origin: DVec2, angle: f64, x: &[f64], y: &[f64], t0: f64, t1: f64) -> Self {
        let mut out = Self {
            length: (t1 - t0).abs(),
            origin,
            angle,
            form: Form::Polynomial {
                x: x.to_vec(),
                y: y.to_vec(),
                t0,
                t1,
            },
            nodes: Vec::new(),
        };
        let (at, dir) = out.local(t0);
        let back = DVec2::from_angle(-dir);
        out.fill(64, |out, a, b| {
            let (t0, t1) = (out.param(a), out.param(b));
            let step = back.rotate(out.local(t1).0 - at) - back.rotate(out.local(t0).0 - at);
            let s = integrate(t0, t1, 0.0, |t| {
                DVec2::new(slope(x, t), slope(y, t)).length()
            });
            (step, s.abs())
        });
        out.length = out.nodes[out.nodes.len() - 1].s;
        out
    }

    /// Like [`Self::polynomial`], with start and size given as lengths.
    pub fn polynomial_by_length(
        origin: DVec2,
        angle: f64,
        x: &[f64],
        y: &[f64],
        start: f64,
        length: f64,
    ) -> Self {
        // `t` at a distance `d` along the curve, starting from `t0`.
        let walk = |t0: f64, d: f64| {
            let steps = 64;
            let speed = |t: f64| DVec2::new(slope(x, t), slope(y, t)).length().max(1e-12);
            (0..steps).fold(t0, |t, _| {
                let h = d / f64::from(steps);
                let a = h / speed(t);
                let b = h / speed(t + a / 2.0);
                let c = h / speed(t + b / 2.0);
                let d = h / speed(t + c);
                t + (a + 2.0 * b + 2.0 * c + d) / 6.0
            })
        };
        let t0 = walk(0.0, start);
        Self::polynomial(origin, angle, x, y, t0, walk(t0, length))
    }

    pub fn origin(&self) -> DVec2 {
        self.origin
    }

    fn fill(&mut self, n: usize, step: impl Fn(&Self, f64, f64) -> (DVec2, f64)) {
        let mut at = Node {
            s: 0.0,
            p: DVec2::ZERO,
        };
        let mut nodes = Vec::with_capacity(n + 1);
        nodes.push(at);
        for i in 0..n {
            let (a, b) = (i as f64 / n as f64, (i + 1) as f64 / n as f64);
            let (p, s) = step(self, a * self.length, b * self.length);
            at.p += p;
            at.s += s;
            nodes.push(at);
        }
        self.nodes = nodes;
    }

    /// Turn since the start of the segment, at `s` from it.
    fn turn(&self, s: f64) -> f64 {
        match &self.form {
            Form::Curved {
                curvature,
                start,
                dir,
            } => curvature.angle(start + dir * s) - curvature.angle(*start),
            Form::Polynomial { t0, .. } => {
                let d = self.local(self.param_at(s)).1 - self.local(*t0).1;
                (d + PI).rem_euclid(TAU) - PI
            }
        }
    }

    /// Polynomial only: point and direction on the curve itself.
    fn local(&self, t: f64) -> (DVec2, f64) {
        let Form::Polynomial { x, y, t0, t1 } = &self.form else {
            return (DVec2::ZERO, 0.0);
        };
        let d = DVec2::new(slope(x, t), slope(y, t)) * if t1 < t0 { -1.0 } else { 1.0 };
        (DVec2::new(horner(x, t), horner(y, t)), d.to_angle())
    }

    /// `t` of the polynomial at a fraction `q` of the interval (measured in `t1
    /// - t0`).
    fn param(&self, q: f64) -> f64 {
        match &self.form {
            Form::Polynomial { t0, t1, .. } => t0 + q * (t1 - t0).signum(),
            Form::Curved { .. } => q,
        }
    }

    /// `t` of the polynomial at a length `s` from the start.
    fn param_at(&self, s: f64) -> f64 {
        let Form::Polynomial { x, y, t0, t1 } = &self.form else {
            return s;
        };
        let n = self.nodes.len() - 1;
        let i = self.nodes.partition_point(|k| k.s <= s).clamp(1, n) - 1;
        let step = (t1 - t0) / n as f64;
        let from = t0 + step * i as f64;
        let speed = |t: f64| DVec2::new(slope(x, t), slope(y, t)).length();
        let mut t = from + step * ((s - self.nodes[i].s) / (self.nodes[i + 1].s - self.nodes[i].s));
        for _ in 0..4 {
            let done = integrate(from, t, 0.0, speed) * step.signum();
            t -= (done - (s - self.nodes[i].s)) * step.signum() / speed(t).max(1e-12);
        }
        t
    }

    /// Point and direction (radians) at `s` from the start; outside the
    /// segment, continues straight.
    pub fn at(&self, s: f64) -> (DVec2, f64) {
        let inside = s.clamp(0.0, self.length);
        let (p, turn) = if self.length <= 0.0 {
            (DVec2::ZERO, 0.0)
        } else {
            match &self.form {
                Form::Curved { .. } => {
                    let n = self.nodes.len() - 1;
                    let i = ((inside / self.length * n as f64) as usize).min(n - 1);
                    let from = self.nodes[i].s;
                    let rest = integrate(from, inside, DVec2::ZERO, |s| {
                        DVec2::from_angle(self.turn(s))
                    });
                    (self.nodes[i].p + rest, self.turn(inside))
                }
                Form::Polynomial { t0, .. } => {
                    let (from, dir) = self.local(*t0);
                    let to = self.local(self.param_at(inside)).0;
                    (DVec2::from_angle(-dir).rotate(to - from), self.turn(inside))
                }
            }
        };
        let p = p + DVec2::from_angle(turn) * (s - inside);
        (
            self.origin + DVec2::from_angle(self.angle).rotate(p),
            self.angle + turn,
        )
    }

    /// Curvature (signed: positive to the left) at `s` from the start.
    pub fn curvature(&self, s: f64) -> f64 {
        match &self.form {
            Form::Curved {
                curvature,
                start,
                dir,
            } => dir * curvature.at(start + dir * s),
            Form::Polynomial { .. } => {
                let h = (self.length * 1e-3).max(1e-9);
                let (a, b) = ((s - h).max(0.0), (s + h).min(self.length));
                (self.turn(b) - self.turn(a)) / (b - a).max(1e-12)
            }
        }
    }

    /// `s` where the curve passes through `x` (in profiles, `x` always
    /// increases).
    pub fn at_x(&self, x: f64) -> f64 {
        let (mut lo, mut hi) = (0.0, self.length);
        let mut s = ((x - self.origin.x) / self.angle.cos().max(0.1)).clamp(lo, hi);
        for _ in 0..60 {
            let (p, a) = self.at(s);
            let miss = p.x - x;
            if miss.abs() < 1e-12 * x.abs().max(1.0) {
                break;
            }
            if miss > 0.0 {
                hi = s
            } else {
                lo = s
            }
            let next = s - miss / a.cos().max(1e-3);
            s = if next > lo && next < hi {
                next
            } else {
                (lo + hi) / 2.0
            };
            if hi - lo < 1e-12 * self.length.max(1.0) {
                break;
            }
        }
        s
    }

    /// How many equal parts to split into so the chord deviates at most `tol`.
    pub fn divisions(&self, tol: f64) -> usize {
        let peak = (0..=16)
            .map(|i| self.curvature(self.length * f64::from(i) / 16.0).abs())
            .fold(0.0, f64::max);
        let n = self.length * (peak / (8.0 * tol.max(1e-9))).sqrt();
        (n.ceil() as usize).clamp(1, MAX_NODES)
    }
}

#[cfg(test)]
#[path = "planar_tests.rs"]
mod tests;
