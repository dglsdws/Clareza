//! Fits one model onto another using the grid axes with the same name.
//!
//! In plan only: the height is left as is, because structure and architecture
//! usually use different elevations on the same storey (structural and
//! finished).

use clareza_i18n::t;
use std::collections::BTreeMap;
use std::f64::consts::PI;

use glam::{DMat2, DVec2};

use crate::checks::{GRID_ANGLE_TOLERANCE, GRID_DISTANCE_TOLERANCE};
use crate::survey::GridAxis;

/// Sine of the smallest angle between two axes that still fixes both
/// directions.
const CROSSING: f64 = 0.1;
/// Axes used to form hypotheses; all of them take part in the check.
const SEEDS: usize = 40;

/// Motion in plan: rotates around the origin and then translates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlanarMotion {
    /// Radians, counterclockwise.
    pub angle: f64,
    pub shift: DVec2,
}

/// Fit found.
#[derive(Debug, Clone, PartialEq)]
pub struct AxesFit {
    pub motion: PlanarMotion,
    /// Axes that come to coincide.
    pub matched: usize,
    /// Common axes that remain out of place.
    pub off: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AxesError {
    /// Fewer than two axes with the same name.
    NothingInCommon,
    /// All parallel: the position along them is unknown.
    OneDirection,
    /// The distances between the axes do not match.
    Disagree,
}

impl AxesError {
    pub fn message(self) -> &'static str {
        match self {
            AxesError::NothingInCommon => {
                t!("align-no-common")
            }
            AxesError::OneDirection => {
                t!("align-parallel")
            }
            AxesError::Disagree => {
                t!("align-disagree")
            }
        }
    }
}

/// Axis in plan: midpoint and direction.
#[derive(Clone, Copy)]
struct Line {
    mid: DVec2,
    dir: DVec2,
}

struct Pair {
    tag: String,
    fixed: Line,
    moving: Line,
}

/// Motion that takes the `moving` axes to those with the same name in `fixed`,
/// both already in scene coordinates.
///
/// An axis drawn in the wrong place does not spoil the result: the motion that
/// makes the most axes coincide wins.
pub fn fit_axes(fixed: &[GridAxis], moving: &[GridAxis]) -> Result<AxesFit, AxesError> {
    let (fixed, moving) = (by_tag(fixed), by_tag(moving));
    let mut pairs: Vec<Pair> = moving
        .into_iter()
        .filter_map(|(tag, moving)| {
            Some(Pair {
                fixed: *fixed.get(&tag)?,
                tag,
                moving,
            })
        })
        .collect();
    if pairs.len() < 2 {
        return Err(AxesError::NothingInCommon);
    }
    // Close to zero, so as not to lose precision with map coordinates.
    let n = pairs.len() as f64;
    let from = pairs.iter().map(|p| p.moving.mid).sum::<DVec2>() / n;
    let to = pairs.iter().map(|p| p.fixed.mid).sum::<DVec2>() / n;
    for p in &mut pairs {
        p.moving.mid -= from;
        p.fixed.mid -= to;
    }

    let mut best: Option<(usize, PlanarMotion)> = None;
    let mut crossing = false;
    let step = pairs.len().div_ceil(SEEDS);
    let seeds: Vec<&Pair> = pairs.iter().step_by(step).collect();
    for (i, a) in seeds.iter().enumerate() {
        for b in &seeds[i + 1..] {
            if a.moving.dir.perp_dot(b.moving.dir).abs() < CROSSING {
                continue;
            }
            crossing = true;
            // An axis has no orientation: the rotation also works with an extra
            // half turn.
            let turn = turn(a);
            for angle in [turn, turn - PI * turn.signum()] {
                let Some(shift) = solve(&[a, b], angle) else {
                    continue;
                };
                let m = PlanarMotion { angle, shift };
                let count = pairs.iter().filter(|p| matches(p, &m)).count();
                // In a tie, the smallest rotation.
                if best.is_none_or(|(c, o)| {
                    count > c || (count == c && angle.abs() < o.angle.abs() - 1e-6)
                }) {
                    best = Some((count, m));
                }
            }
        }
    }
    if !crossing {
        return Err(AxesError::OneDirection);
    }
    let (count, seed) = best.ok_or(AxesError::OneDirection)?;
    if count < 2 || count * 2 < pairs.len() {
        return Err(AxesError::Disagree);
    }

    // All those that coincide decide the final value together.
    let good: Vec<&Pair> = pairs.iter().filter(|p| matches(p, &seed)).collect();
    let extra: f64 = good
        .iter()
        .map(|p| {
            let d = turn(p) - seed.angle;
            d - PI * (d / PI).round()
        })
        .sum();
    let angle = seed.angle + extra / good.len() as f64;
    let shift = solve(&good, angle).unwrap_or(seed.shift);
    let motion = PlanarMotion { angle, shift };
    let off: Vec<String> = pairs
        .iter()
        .filter(|p| !matches(p, &motion))
        .map(|p| p.tag.clone())
        .collect();
    Ok(AxesFit {
        matched: pairs.len() - off.len(),
        off,
        motion: PlanarMotion {
            angle,
            shift: shift + to - DMat2::from_angle(angle) * from,
        },
    })
}

/// Axes by name. A name repeated within the same model does not tell which is
/// which.
fn by_tag(axes: &[GridAxis]) -> BTreeMap<String, Line> {
    let mut found: BTreeMap<String, Option<Line>> = BTreeMap::new();
    for a in axes {
        let tag = a.tag.trim();
        let (s, e) = (a.start.truncate(), a.end.truncate());
        let Some(dir) = (e - s).try_normalize().filter(|_| !tag.is_empty()) else {
            continue;
        };
        let line = Line {
            mid: (s + e) / 2.0,
            dir,
        };
        (found.entry(tag.to_owned()))
            .and_modify(|l| *l = None)
            .or_insert(Some(line));
    }
    (found.into_iter())
        .filter_map(|(tag, l)| Some((tag, l?)))
        .collect()
}

/// Rotation that makes the axis parallel to the one with the same name, between
/// −90° and 90°.
fn turn(p: &Pair) -> f64 {
    let a = p.moving.dir.angle_to(p.fixed.dir);
    a - PI * (a / PI).round()
}

/// Translation that best puts each axis, already rotated, onto the one with the
/// same name. Each axis only fixes the direction perpendicular to it.
fn solve(pairs: &[&Pair], angle: f64) -> Option<DVec2> {
    let r = DMat2::from_angle(angle);
    let (mut a, mut b) = (DMat2::ZERO, DVec2::ZERO);
    for p in pairs {
        let n = p.fixed.dir.perp();
        a += DMat2::from_cols(n * n.x, n * n.y);
        b += n * n.dot(p.fixed.mid - r * p.moving.mid);
    }
    (a.determinant() > 1e-6).then(|| a.inverse() * b)
}

fn matches(p: &Pair, m: &PlanarMotion) -> bool {
    let r = DMat2::from_angle(m.angle);
    let dir = r * p.moving.dir;
    let mid = r * p.moving.mid + m.shift;
    let sin = dir.perp_dot(p.fixed.dir).abs();
    let off = p.fixed.dir.perp_dot(mid - p.fixed.mid).abs();
    sin <= GRID_ANGLE_TOLERANCE.to_radians().sin() && off <= GRID_DISTANCE_TOLERANCE
}

#[cfg(test)]
#[path = "align_tests.rs"]
mod tests;
