//! Fitting one model onto another: by the grid axes in common or by the same
//! points on both. The result is a position adjustment of the model, for whoever
//! asked to record.

use clareza_federation::AxesFit;
use clareza_i18n::t;
use clareza_model::signed;
use glam::{DMat3, DVec3};

use crate::scene::{ManualAdjust, ModelEntry, ModelId, Scene};

/// Closer than this to the first point (m), the second one does not define a
/// rotation.
const MIN_ARM: f64 = 0.05;

/// The next point to give. In absolute scene coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Step {
    MoveFrom,
    MoveTo { from: DVec3 },
    TurnFrom { pivot: DVec3 },
    TurnTo { pivot: DVec3, from: DVec3 },
}

/// What a point did.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Fitted {
    /// Too close to the first one: it still needs another.
    Again,
    /// Noted; the next one is missing.
    Next,
    /// The model moves like this. It can still turn, or stay.
    Moved(ManualAdjust),
    /// The model turns by this angle (radians) and the fitting is over.
    Turned(ManualAdjust, f64),
}

/// Fitting by points, in progress: one on the model that moves and the same one
/// on the other, which is enough when it only needs to be moved; two more for
/// the direction.
#[derive(Debug, Clone, PartialEq)]
pub struct PointFit {
    pub moving: ModelId,
    pub target: ModelId,
    step: Step,
}

impl PointFit {
    pub fn new(moving: ModelId, target: ModelId) -> Self {
        Self {
            moving,
            target,
            step: Step::MoveFrom,
        }
    }

    pub fn step(&self) -> Step {
        self.step
    }

    /// Model on which the next point has to be.
    pub fn on(&self) -> ModelId {
        match self.step {
            Step::MoveFrom | Step::TurnFrom { .. } => self.moving,
            Step::MoveTo { .. } | Step::TurnTo { .. } => self.target,
        }
    }

    /// Goes back one point. False: there is none to go back to.
    pub fn back(&mut self) -> bool {
        self.step = match self.step {
            Step::MoveTo { .. } => Step::MoveFrom,
            Step::TurnTo { pivot, .. } => Step::TurnFrom { pivot },
            Step::MoveFrom | Step::TurnFrom { .. } => return false,
        };
        true
    }

    /// The next point, in absolute scene coordinates.
    pub fn give(&mut self, scene: &Scene, p: DVec3) -> Fitted {
        let Some(moving) = scene.model(self.moving) else {
            return Fitted::Again;
        };
        match self.step {
            Step::MoveFrom => {
                self.step = Step::MoveTo { from: p };
                Fitted::Next
            }
            Step::MoveTo { from } => {
                self.step = Step::TurnFrom { pivot: p };
                Fitted::Moved(scene.moved(moving, 0.0, p - from))
            }
            Step::TurnFrom { pivot } => {
                if (p - pivot).truncate().length() <= MIN_ARM {
                    return Fitted::Again;
                }
                self.step = Step::TurnTo { pivot, from: p };
                Fitted::Next
            }
            Step::TurnTo { pivot, from } => {
                let Some(angle) = turn(pivot, from, p) else {
                    return Fitted::Again;
                };
                let shift = pivot - DMat3::from_rotation_z(angle) * pivot;
                Fitted::Turned(scene.moved(moving, angle, shift), angle)
            }
        }
    }
}

/// The same with all the points at hand: one pair `(on the model that moves, on
/// the other)`, or two, the second one for the direction. `None`: the points of
/// a side are on top of each other.
pub fn by_points(
    scene: &Scene,
    moving: &ModelEntry,
    first: (DVec3, DVec3),
    second: Option<(DVec3, DVec3)>,
) -> Option<ManualAdjust> {
    let (from, to) = first;
    let angle = match second {
        // The direction of the second pair, from the first one.
        Some((a, b)) => turn(DVec3::ZERO, a - from, b - to)?,
        None => 0.0,
    };
    let shift = to - DMat3::from_rotation_z(angle) * from;
    Some(scene.moved(moving, angle, shift))
}

/// Rotation in plan, around `pivot`, that brings `from` to the direction of
/// `to`.
fn turn(pivot: DVec3, from: DVec3, to: DVec3) -> Option<f64> {
    let (a, b) = ((from - pivot).truncate(), (to - pivot).truncate());
    (a.length() > MIN_ARM && b.length() > MIN_ARM).then(|| a.angle_to(b))
}

/// What the fitting by points did, in words.
pub fn turned_text(angle: f64) -> String {
    t!("align-note-points", degrees = signed(angle.to_degrees(), 3))
}

/// What the fitting by axes did, in words.
pub fn axes_text(fit: &AxesFit) -> String {
    let still = fit.motion.angle.abs() < 1e-7;
    let n = fit.matched;
    let mut text = match still && fit.motion.shift.length() < 5e-4 {
        true => t!("align-note-same", n = n),
        false => t!("align-note-axes", n = n),
    };
    if !fit.off.is_empty() {
        text.push(' ');
        text += &t!("align-note-off", names = fit.off.join(", "));
    }
    text
}

/// The boxes of the two do not touch: it is not possible to see both up close.
pub fn apart(scene: &Scene, a: ModelId, b: ModelId) -> bool {
    let bounds = |id| scene.model(id).and_then(|m| scene.model_bounds(m));
    let (Some((alo, ahi)), Some((blo, bhi))) = (bounds(a), bounds(b)) else {
        return false;
    };
    (alo - bhi).max(blo - ahi).max_element() > 0.0
}

/// The adjustment that puts `old` in the same place where the manual adjustment
/// put `new` (each model rotates around its own pivot).
pub fn same_adjust(scene: &Scene, old: ModelId, new: ModelId) -> Option<ManualAdjust> {
    let (a, b) = (scene.model(old)?, scene.model(new)?);
    let rot = DMat3::from_rotation_z(b.adjust.rotation_deg.to_radians());
    let arm = |m: &ModelEntry| {
        let c = scene
            .target_placement(&m.survey, m.pivot, &ManualAdjust::default())
            .transform_point3(m.pivot);
        c - rot * c
    };
    Some(ManualAdjust {
        offset: b.adjust.offset + arm(b) - arm(a),
        rotation_deg: b.adjust.rotation_deg,
    })
}

#[cfg(test)]
#[path = "align_tests.rs"]
mod tests;
