//! Checks between models already positioned in the scene.

use clareza_i18n::t;
use clareza_model::{display, number};
use std::collections::BTreeMap;

use glam::{DAffine3, DVec3};

use crate::georef::SCALE_LIMIT;
use crate::survey::{GridAxis, ModelSurvey, axis_deviation};

/// Storey elevations with the same name may differ by up to this (m).
pub const STOREY_TOLERANCE: f64 = 0.005;
/// Grid axes with the same tag may be apart by up to this (m)…
pub const GRID_DISTANCE_TOLERANCE: f64 = 0.010;
/// …and be rotated by up to this (degrees).
pub const GRID_ANGLE_TOLERANCE: f64 = 0.05;
/// Models whose boxes are farther than this from the others (m) are probably
/// out of position.
pub const POSITION_GAP: f64 = 50.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Severity {
    Info,
    Warning,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Category {
    Position,
    Georef,
    Units,
    Storeys,
    Grids,
}

impl Category {
    pub fn label(self) -> &'static str {
        match self {
            Category::Position => t!("fed-position"),
            Category::Georef => t!("fed-georef"),
            Category::Units => t!("fed-units"),
            Category::Storeys => t!("fed-storeys"),
            Category::Grids => t!("fed-grids"),
        }
    }
}

/// A check result.
#[derive(Debug, Clone, PartialEq)]
pub struct Finding {
    pub severity: Severity,
    pub category: Category,
    pub title: String,
    /// One line per model or value involved.
    pub details: Vec<String>,
    /// Indices (in `models`) of the models involved.
    pub models: Vec<usize>,
}

/// Model as it is in the scene.
pub struct AlignedModel<'a> {
    pub name: &'a str,
    pub survey: &'a ModelSurvey,
    /// File coordinates (m) → scene coordinates (m).
    pub transform: DAffine3,
    /// Bounding box already in the scene (m).
    pub bounds: Option<(DVec3, DVec3)>,
    /// The model was positioned by its own georeference.
    pub uses_map: bool,
}

/// Compares the models with each other. With fewer than two models it only
/// reports what applies to a single model (e.g. map scale).
pub fn check_models(models: &[AlignedModel<'_>]) -> Vec<Finding> {
    let mut out = Vec::new();
    position(models, &mut out);
    georef(models, &mut out);
    units(models, &mut out);
    storeys(models, &mut out);
    grids(models, &mut out);
    out.sort_by(|a, b| {
        b.severity
            .cmp(&a.severity)
            .then(a.category.cmp(&b.category))
    });
    out
}

fn position(models: &[AlignedModel<'_>], out: &mut Vec<Finding>) {
    if models.len() < 2 {
        return;
    }
    for (i, m) in models.iter().enumerate() {
        let Some((lo, hi)) = m.bounds else { continue };
        // Distance to the nearest model. With 3+ models, the box that joins
        // "all the others" would swallow an isolated model between them.
        let gap = models
            .iter()
            .enumerate()
            .filter(|(j, _)| *j != i)
            .filter_map(|(_, o)| o.bounds)
            .map(|(olo, ohi)| (olo - hi).max(lo - ohi).max(DVec3::ZERO).length())
            .reduce(f64::min);
        let Some(gap) = gap else { continue };
        if gap > POSITION_GAP {
            out.push(Finding {
                severity: Severity::Error,
                category: Category::Position,
                title: t!("fed-far", name = m.name, distance = metres(gap)),
                details: vec![t!("fed-far-why").into(), t!("fed-far-try").into()],
                models: vec![i],
            });
        }
    }
}

fn georef(models: &[AlignedModel<'_>], out: &mut Vec<Finding>) {
    for (i, m) in models.iter().enumerate() {
        if let Some(map) = &m.survey.map
            && (map.extra_scale - 1.0).abs() > SCALE_LIMIT
        {
            out.push(Finding {
                severity: Severity::Info,
                category: Category::Georef,
                title: t!(
                    "fed-map-scale",
                    name = m.name,
                    scale = number(map.extra_scale, 6)
                ),
                details: vec![t!("fed-map-scale-why").into()],
                models: vec![i],
            });
        }
    }
    if models.len() < 2 {
        return;
    }
    let with: Vec<usize> = (0..models.len())
        .filter(|&i| models[i].survey.map.is_some())
        .collect();
    if !with.is_empty() && with.len() < models.len() {
        let without: Vec<usize> = (0..models.len()).filter(|i| !with.contains(i)).collect();
        out.push(Finding {
            severity: Severity::Warning,
            category: Category::Georef,
            title: t!("fed-some-georef").into(),
            details: without
                .iter()
                .map(|&i| t!("fed-no-georef", name = models[i].name))
                .collect(),
            models: without,
        });
    }
    if with.len() >= 2 {
        let base = models[with[0]].survey.map.as_ref().unwrap();
        let mut differ = Vec::new();
        for &i in &with[1..] {
            let m = models[i].survey.map.as_ref().unwrap();
            let d_pos = DVec3::new(
                m.eastings - base.eastings,
                m.northings - base.northings,
                m.height - base.height,
            )
            .length();
            // 179.9° and −179.9° are almost the same direction.
            let d_rot = (((m.rotation - base.rotation).to_degrees() + 180.0).rem_euclid(360.0)
                - 180.0)
                .abs();
            if d_pos > 0.001 || d_rot > 1e-4 || m.crs != base.crs {
                differ.push(i);
            }
        }
        // Different coordinate systems cannot be combined by translation and
        // rotation: it is an error even with the georeference applied to each
        // model.
        let crs_differ: Vec<usize> = with
            .iter()
            .copied()
            .filter(|&i| {
                let m = models[i].survey.map.as_ref().unwrap();
                m.crs.is_some() && base.crs.is_some() && m.crs != base.crs
            })
            .collect();
        if !crs_differ.is_empty() {
            let mut idx = vec![with[0]];
            idx.extend(&crs_differ);
            out.push(Finding {
                severity: Severity::Error,
                category: Category::Georef,
                title: t!("fed-crs-differ").into(),
                details: idx
                    .iter()
                    .map(|&i| {
                        let m = models[i].survey.map.as_ref().unwrap();
                        format!("{}: {}", models[i].name, m.crs.as_deref().unwrap_or("?"))
                    })
                    .collect(),
                models: idx,
            });
        }
        if !differ.is_empty() {
            let mut idx = vec![with[0]];
            idx.extend(&differ);
            // Positioned by their own georeferences, the difference is only in
            // the local origin; by the file coordinates, one of the two is
            // wrong.
            let applied = idx.iter().all(|&i| models[i].uses_map);
            out.push(Finding {
                severity: if applied {
                    Severity::Info
                } else {
                    Severity::Warning
                },
                category: Category::Georef,
                title: if applied {
                    t!("fed-georef-applied").into()
                } else {
                    t!("fed-georef-differ").into()
                },
                details: idx
                    .iter()
                    .map(|&i| {
                        let m = models[i].survey.map.as_ref().unwrap();
                        t!(
                            "fed-georef-line",
                            name = models[i].name,
                            e = number(m.eastings, 3),
                            n = number(m.northings, 3),
                            h = number(m.height, 3),
                            rotation = number(m.rotation.to_degrees(), 4),
                            crs = m.crs.as_deref().unwrap_or(t!("fed-no-crs"))
                        )
                    })
                    .collect(),
                models: idx,
            });
        }
    }
    // Site location (latitude/longitude).
    let sites: Vec<(usize, _)> = models
        .iter()
        .enumerate()
        .filter_map(|(i, m)| m.survey.site.map(|s| (i, s)))
        .collect();
    if let Some(&(_, first)) = sites.first() {
        let far: Vec<usize> = sites
            .iter()
            .filter(|(_, s)| {
                (s.latitude - first.latitude).abs() > 1e-5
                    || (s.longitude - first.longitude).abs() > 1e-5
            })
            .map(|(i, _)| *i)
            .collect();
        if !far.is_empty() {
            out.push(Finding {
                severity: Severity::Info,
                category: Category::Georef,
                title: t!("fed-site-differ").into(),
                details: sites
                    .iter()
                    .map(|(i, s)| {
                        format!(
                            "{}: {}°; {}°",
                            models[*i].name,
                            number(s.latitude, 6),
                            number(s.longitude, 6)
                        )
                    })
                    .collect(),
                models: far,
            });
        }
    }
}

fn units(models: &[AlignedModel<'_>], out: &mut Vec<Finding>) {
    if models.len() < 2 {
        return;
    }
    let first = &models[0].survey;
    let length = models
        .iter()
        .any(|m| (m.survey.length_scale - first.length_scale).abs() > 1e-12);
    let angle = models
        .iter()
        .any(|m| m.survey.angle_unit != first.angle_unit);
    if length || angle {
        out.push(Finding {
            severity: Severity::Info,
            category: Category::Units,
            title: t!("fed-units-differ").into(),
            details: models
                .iter()
                .map(|m| {
                    t!(
                        "fed-units-line",
                        name = m.name,
                        length = m.survey.length_unit,
                        angle = m
                            .survey
                            .angle_unit
                            .as_deref()
                            .unwrap_or(t!("fed-undeclared"))
                    )
                })
                .collect(),
            models: (0..models.len()).collect(),
        });
    }
}

fn normalize(name: &str) -> String {
    name.trim().to_lowercase()
}

/// Storey with different elevations: name, (model, elevation) and the
/// difference.
type StoreyDiff = (String, Vec<(usize, f64)>, f64);
/// Grid axes out of tolerance (tag, rotation, offset) and how many were
/// compared.
type AxisDiffs = (Vec<(String, f64, f64)>, usize);

fn storeys(models: &[AlignedModel<'_>], out: &mut Vec<Finding>) {
    if models.len() < 2 {
        return;
    }
    // Name → (model, elevation in the scene).
    let mut by_name: BTreeMap<String, (String, Vec<(usize, f64)>)> = BTreeMap::new();
    for (i, m) in models.iter().enumerate() {
        for s in &m.survey.storeys {
            // Without a name, storeys cannot be matched across models.
            if normalize(&s.name).is_empty() {
                continue;
            }
            let z = m
                .transform
                .transform_point3(DVec3::new(0.0, 0.0, s.elevation))
                .z;
            by_name
                .entry(normalize(&s.name))
                .or_insert_with(|| (s.name.clone(), Vec::new()))
                .1
                .push((i, z));
        }
    }
    let mut unmatched = Vec::new();
    // Storeys with different elevations: (name, elevations per model,
    // difference).
    let mut differ: Vec<StoreyDiff> = Vec::new();
    for (shown, levels) in by_name.values() {
        let mut in_models: Vec<usize> = levels.iter().map(|l| l.0).collect();
        in_models.dedup();
        if in_models.len() < 2 {
            unmatched.push((shown.clone(), levels[0]));
            continue;
        }
        let lo = levels.iter().map(|l| l.1).fold(f64::INFINITY, f64::min);
        let hi = levels.iter().map(|l| l.1).fold(f64::NEG_INFINITY, f64::max);
        if hi - lo > STOREY_TOLERANCE {
            differ.push((shown.clone(), levels.clone(), hi - lo));
        }
    }
    if !differ.is_empty() {
        differ.sort_by(|a, b| a.1[0].1.total_cmp(&b.1[0].1));
        let max = differ.iter().map(|d| d.2).fold(0.0, f64::max);
        let mut idx: Vec<usize> = differ
            .iter()
            .flat_map(|d| d.1.iter().map(|l| l.0))
            .collect();
        idx.sort_unstable();
        idx.dedup();
        out.push(Finding {
            severity: Severity::Warning,
            category: Category::Storeys,
            title: t!("fed-storey-levels", count = differ.len(), max = metres(max)),
            details: differ
                .iter()
                .map(|(name, levels, d)| {
                    let each: Vec<String> = levels
                        .iter()
                        .map(|(i, z)| format!("{} {}", short(models[*i].name), level(*z)))
                        .collect();
                    format!("{name}: {} ({})", each.join(" · "), metres(*d))
                })
                .collect(),
            models: idx,
        });
    }
    if !unmatched.is_empty() {
        unmatched.sort_by(|a, b| a.1.1.total_cmp(&b.1.1));
        out.push(Finding {
            severity: Severity::Info,
            category: Category::Storeys,
            title: t!("fed-storey-single", count = unmatched.len()),
            details: unmatched
                .iter()
                .map(|(name, (i, z))| format!("{name} ({}): {}", models[*i].name, level(*z)))
                .collect(),
            models: {
                let mut v: Vec<usize> = unmatched.iter().map(|u| u.1.0).collect();
                v.sort_unstable();
                v.dedup();
                v
            },
        });
    }
}

fn grids(models: &[AlignedModel<'_>], out: &mut Vec<Finding>) {
    if models.len() < 2 {
        return;
    }
    let placed = |m: &AlignedModel<'_>, a: &GridAxis| GridAxis {
        tag: a.tag.clone(),
        start: m.transform.transform_point3(a.start),
        end: m.transform.transform_point3(a.end),
    };
    // Tag → grid axes of each model, already in the scene.
    let mut by_tag: BTreeMap<String, Vec<(usize, GridAxis)>> = BTreeMap::new();
    for (i, m) in models.iter().enumerate() {
        for a in m
            .survey
            .grid_axes
            .iter()
            .filter(|a| !a.tag.trim().is_empty())
        {
            by_tag
                .entry(a.tag.trim().to_string())
                .or_default()
                .push((i, placed(m, a)));
        }
    }
    // (reference, other) → grid axes out of tolerance (tag, angle, distance)
    // and how many were compared.
    let mut bad: BTreeMap<(usize, usize), AxisDiffs> = BTreeMap::new();
    for (tag, axes) in &by_tag {
        let ref_model = axes[0].0;
        let mut best: BTreeMap<usize, (f64, f64)> = BTreeMap::new();
        for (j, b) in axes.iter().filter(|(j, _)| *j != ref_model) {
            // The best pair among the axes with the same name in the two
            // models.
            let dev = axes
                .iter()
                .filter(|(i, _)| *i == ref_model)
                .map(|(_, a)| axis_deviation(a, b))
                .min_by(|x, y| (x.1 + x.0).total_cmp(&(y.1 + y.0)))
                .unwrap_or((0.0, 0.0));
            let e = best.entry(*j).or_insert(dev);
            if dev.1 + dev.0 < e.1 + e.0 {
                *e = dev;
            }
        }
        for (j, (ang, dist)) in best {
            let entry = bad.entry((ref_model, j)).or_default();
            entry.1 += 1;
            if ang > GRID_ANGLE_TOLERANCE || dist > GRID_DISTANCE_TOLERANCE {
                entry.0.push((tag.clone(), ang, dist));
            }
        }
    }
    // Without this, "no findings" would say that they match.
    if bad.is_empty() {
        out.push(Finding {
            severity: Severity::Info,
            category: Category::Grids,
            title: t!("fed-no-grids").into(),
            details: vec![t!("fed-no-grids-why").into()],
            models: Vec::new(),
        });
    }
    for ((r, j), (axes, compared)) in bad {
        if axes.is_empty() {
            continue;
        }
        let max = axes.iter().map(|a| a.2).fold(0.0, f64::max);
        out.push(Finding {
            severity: Severity::Warning,
            category: Category::Grids,
            title: t!(
                "fed-grids-off",
                count = axes.len(),
                compared = compared,
                a = short(models[j].name),
                b = short(models[r].name),
                max = metres(max)
            ),
            details: axes
                .iter()
                .map(|(tag, ang, dist)| {
                    t!(
                        "fed-grid-line",
                        tag = tag,
                        distance = metres(*dist),
                        angle = number(*ang, 3)
                    )
                })
                .collect(),
            models: vec![r, j],
        });
    }
}

/// Short file name (without extension).
fn short(name: &str) -> &str {
    name.rsplit_once('.').map_or(name, |(stem, _)| stem)
}

/// Readable distance: mm up to 1 m, then meters.
pub fn metres(d: f64) -> String {
    if let Some(text) = display::chosen(display::Kind::Length, d) {
        text
    } else if d < 1.0 {
        format!("{:.0} mm", d * 1000.0)
    } else if d < 1000.0 {
        format!("{} m", number(d, 2))
    } else {
        format!("{} km", number(d / 1000.0, 2))
    }
}

fn level(z: f64) -> String {
    display::signed_metres(z)
}

#[cfg(test)]
#[path = "checks_tests.rs"]
mod tests;
