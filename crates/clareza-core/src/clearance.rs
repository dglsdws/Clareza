//! Rules for clearance around elements. The math is in
//! [`clareza_clash::Obstacles`]; here, what is required and what is not an
//! obstacle.

use clareza_i18n::t;
use std::collections::{HashMap, HashSet};

use clareza_clash::{Access, Clearance, Obstacles, Side, Zone, host_map};
use clareza_model::{Entity, Measure, display, is_opening_filler};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use crate::index::Dimension;
use crate::rules::{Filter, Report, Rule};
use crate::scene::Scene;
use crate::table::{Condition, length_m, passes};

/// Obstacles listed per space.
const MAX_NAMED: usize = 3;

/// Required clearance. Distances are kept as typed ("80 cm"); empty: not
/// required.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Space {
    #[serde(skip_serializing_if = "String::is_empty")]
    pub around: String,
    /// On how many sides the clearance around is required.
    #[serde(skip_serializing_if = "all_sides")]
    pub sides: u8,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub access: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub access_width: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub access_height: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub above: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub below: String,
    /// Pipes and ducts connected to the element are not obstacles.
    pub skip_connected: bool,
    /// Elements that are not obstacles.
    pub ignore: Filter,
}

fn all_sides(n: &u8) -> bool {
    *n == 4
}

impl Default for Space {
    fn default() -> Self {
        Self {
            around: String::new(),
            sides: 4,
            access: String::new(),
            access_width: String::new(),
            access_height: String::new(),
            above: String::new(),
            below: String::new(),
            skip_connected: true,
            ignore: Filter::default(),
        }
    }
}

/// Result for one element.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SpaceCheck {
    /// Empty: the element has no geometry of its own.
    pub zones: Vec<Zone>,
    pub reasons: Vec<String>,
}

impl SpaceCheck {
    /// What occupies the failed clearances.
    pub fn blockers(&self) -> Vec<usize> {
        let mut out: Vec<usize> = self
            .zones
            .iter()
            .filter(|z| z.fails())
            .flat_map(|z| z.blockers.iter().map(|b| b.0))
            .collect();
        out.sort_unstable();
        out.dedup();
        out
    }
}

impl Space {
    fn fields(&self) -> [(&'static str, &str); 6] {
        [
            (t!("space-around"), &self.around),
            (t!("space-access"), &self.access),
            (t!("space-access-width"), &self.access_width),
            (t!("space-access-height"), &self.access_height),
            (t!("space-above"), &self.above),
            (t!("space-below"), &self.below),
        ]
    }

    pub fn problem(&self) -> Option<String> {
        for (title, text) in self.fields() {
            if !text.trim().is_empty() && length_m(text).is_none_or(|m| m <= 0.0) {
                return Some(t!("space-bad-distance", title = title));
            }
        }
        if [&self.around, &self.access, &self.above, &self.below]
            .iter()
            .all(|s| s.trim().is_empty())
        {
            return Some(t!("space-missing").into());
        }
        self.ignore.problem()
    }

    /// The file may bring any number.
    fn sides(&self) -> usize {
        usize::from(self.sides.clamp(1, 4))
    }

    pub fn describe(&self) -> String {
        let mut out = Vec::new();
        if !self.around.trim().is_empty() {
            let sides = match self.sides() {
                4 => t!("space-text-around").to_owned(),
                n => t!("space-text-sides", n = n),
            };
            out.push(format!("{} {sides}", self.around.trim()));
        }
        if !self.access.trim().is_empty() {
            let mut text = t!("space-text-access", distance = self.access.trim());
            let (width, height) = (self.access_width.trim(), self.access_height.trim());
            if !width.is_empty() {
                text += ", ";
                text += &t!("space-text-width", distance = width);
            }
            if !height.is_empty() {
                text += ", ";
                text += &t!("space-text-height", distance = height);
            }
            out.push(text);
        }
        let (above, below) = (self.above.trim(), self.below.trim());
        if !above.is_empty() {
            out.push(t!("space-text-above", distance = above));
        }
        if !below.is_empty() {
            out.push(t!("space-text-below", distance = below));
        }
        out.join("; ")
    }

    fn wanted(&self) -> Clearance {
        let m = |s: &str| length_m(s).map(|v| v as f32);
        Clearance {
            around: m(&self.around).map(|d| (d, self.sides())),
            access: m(&self.access).map(|depth| Access {
                depth,
                width: m(&self.access_width).unwrap_or(0.0),
                height: m(&self.access_height).unwrap_or(0.0),
            }),
            above: m(&self.above),
            below: m(&self.below),
        }
    }
}

/// Doesn't take up any real room.
fn is_empty_space(e: Entity<'_>) -> bool {
    [
        "IfcSpatialElement",
        "IfcSpatialStructureElement",
        "IfcFeatureElement",
        "IfcVirtualElement",
        "IfcAnnotation",
        "IfcGrid",
        "IfcPort",
    ]
    .iter()
    .any(|c| e.is_a(c))
}

/// Pipe, duct, fitting or valve.
fn is_run(e: Entity<'_>) -> bool {
    ["IfcFlowSegment", "IfcFlowFitting", "IfcFlowController"]
        .iter()
        .any(|c| e.is_a(c))
}

fn meters(v: f32) -> String {
    let v = f64::from(v);
    display::chosen(display::Kind::Length, v)
        .unwrap_or_else(|| Dimension::format(Measure::Length, (v * 1000.0).round() / 1000.0))
}

/// Checks all elements the rule applies to.
pub fn evaluate(rule: &Rule, scene: &Scene) -> Report {
    let mut out = Report::default();
    let Some(space) = rule.space.as_ref().filter(|s| s.problem().is_none()) else {
        return out;
    };
    let records = &scene.index.records;
    let targets: Vec<usize> = scene
        .active()
        .flat_map(|m| m.range.clone().map(move |i| (i, m)))
        .filter(|(i, m)| rule.applies(&records[*i], &m.name))
        .map(|(i, _)| i)
        .collect();
    if targets.is_empty() {
        return out;
    }

    let ignored: Vec<&Condition> = space.ignore.conditions.iter().collect();
    let mut solid = HashSet::new();
    let mut runs = HashSet::new();
    let mut fillers = HashSet::new();
    // Door and wall, panel and curtain wall: (model, main element).
    let mut hosts: HashMap<usize, (u32, u32)> = HashMap::new();
    for m in scene.active() {
        let roots = host_map(&m.model);
        for i in m.range.clone() {
            let rec = &records[i];
            let Some(e) = m.model.entity(rec.id) else {
                continue;
            };
            if let Some(&root) = roots.get(&rec.id) {
                hosts.insert(i, (m.id, root));
            }
            if is_opening_filler(e) {
                fillers.insert(i);
            }
            if space.skip_connected && is_run(e) {
                runs.insert(i);
            }
            let left_out = !ignored.is_empty() && passes(&ignored, space.ignore.any, rec, &m.name);
            if !left_out && !is_empty_space(e) {
                solid.insert(i);
            }
        }
    }
    let obstacles = Obstacles::new(&scene.geometry.elements, |i| solid.contains(&i));
    let want = space.wanted();
    let several = scene.active().count() > 1;
    let name = |i: usize| {
        let r = &records[i];
        let mut text = format!("{} \"{}\" #{}", r.class, r.name, r.id);
        if let Some(m) = scene.model_at(i).filter(|_| several) {
            text.push_str(&format!(" ({})", m.name));
        }
        text
    };
    let checks: Vec<(usize, SpaceCheck)> = targets
        .par_iter()
        .map(|&i| {
            let zones = obstacles.zones(
                i,
                &want,
                |o| {
                    // Two doors in the same wall still count.
                    hosts.get(&i).is_some_and(|h| hosts.get(&o) == Some(h))
                        && !(fillers.contains(&i) && fillers.contains(&o))
                },
                |o| runs.contains(&o),
            );
            let Some(zones) = zones else {
                let reasons = vec![t!("space-no-geometry").to_owned()];
                return (
                    i,
                    SpaceCheck {
                        zones: Vec::new(),
                        reasons,
                    },
                );
            };
            let reasons = zones
                .iter()
                .filter(|z| z.fails())
                .map(|z| {
                    let side = match z.side {
                        Side::Around if space.sides() == 4 => t!("space-around").to_owned(),
                        Side::Around => t!("space-around-sides", n = space.sides()),
                        Side::Access => t!("space-access-best").to_owned(),
                        Side::Above => t!("space-above").to_owned(),
                        Side::Below => t!("space-below").to_owned(),
                    };
                    let mut by: Vec<String> = z
                        .blockers
                        .iter()
                        .take(MAX_NAMED)
                        .map(|b| name(b.0))
                        .collect();
                    if z.blockers.len() > MAX_NAMED {
                        by.push(t!("space-more", n = z.blockers.len() - MAX_NAMED));
                    }
                    let free = match z.free {
                        f if f < 0.0005 => t!("space-none-free").to_owned(),
                        f => t!("space-free", distance = meters(f)),
                    };
                    t!(
                        "space-why",
                        side = side,
                        free = free,
                        wanted = meters(z.required),
                        by = by.join(", ")
                    )
                })
                .collect();
            (i, SpaceCheck { zones, reasons })
        })
        .collect();
    for (i, c) in checks {
        if c.zones.is_empty() {
            out.no_data.push(i);
        } else if c.reasons.is_empty() {
            out.passed.push(i);
        } else {
            out.failed.push(i);
        }
        out.spaces.insert(i, c);
    }
    out
}

#[cfg(test)]
#[path = "clearance_tests.rs"]
mod tests;
