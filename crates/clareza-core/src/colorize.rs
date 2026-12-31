//! Dynamic coloring (model, discipline, class, storey, system or Pset/Qto) with
//! legend generation and an RGBA8 override vector for the GPU.

use clareza_i18n::t;
use std::collections::BTreeMap;

use clareza_geometry::ModelGeometry;

use crate::index::ElementIndex;
use crate::scene::{Scene, ViewState};

#[derive(Debug, Clone, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum ColorMode {
    #[default]
    Original,
    /// One color per file (chosen in the Models tab).
    ByModel,
    /// One color per discipline (architecture, structure…).
    ByDiscipline,
    ByClass,
    ByStorey,
    BySystem,
    ByProperty {
        pset: String,
        prop: String,
    },
    /// IDS check status (passed, failed, not applicable).
    ByIds,
    /// Result of the custom rules (passed, failed, no data).
    ByRules,
    /// Integrity check status (error, warning, no findings).
    ByIntegrity,
    /// Clash detection status (active/new/approved/resolved or focused pair).
    ByClash,
    /// What changed between the compared revisions.
    ByDiff,
}

impl ColorMode {
    pub fn label(&self) -> &str {
        match self {
            ColorMode::Original => t!("colors-original"),
            ColorMode::ByModel => t!("model"),
            ColorMode::ByDiscipline => t!("discipline"),
            ColorMode::ByClass => t!("class"),
            ColorMode::ByStorey => t!("storey"),
            ColorMode::BySystem => t!("system"),
            ColorMode::ByProperty { prop, .. } => prop,
            ColorMode::ByIds => "IDS",
            ColorMode::ByRules => t!("rules"),
            ColorMode::ByIntegrity => t!("integrity"),
            ColorMode::ByClash => t!("pane-clashes"),
            ColorMode::ByDiff => t!("revisions"),
        }
    }
}

#[derive(Debug, Clone)]
pub struct LegendEntry {
    pub label: String,
    pub color: [u8; 4],
    pub elements: Vec<usize>,
}

#[derive(Debug, Clone, Default)]
pub struct ColorScheme {
    /// One entry per element: `0` = original IFC color; otherwise packed RGBA8.
    pub overrides: Vec<u32>,
    pub legend: Vec<LegendEntry>,
}

/// Curated palette of 16 easily distinguishable colors (sRGB).
const PALETTE: [[u8; 3]; 16] = [
    [31, 119, 180],  // blue
    [255, 127, 14],  // orange
    [44, 160, 44],   // green
    [214, 39, 40],   // red
    [148, 103, 189], // purple
    [23, 190, 207],  // cyan
    [227, 119, 194], // magenta
    [188, 189, 34],  // olive
    [140, 86, 75],   // brown
    [57, 106, 177],  // steel blue
    [218, 124, 48],  // amber
    [62, 150, 81],   // emerald
    [204, 37, 41],   // carmine
    [107, 76, 154],  // violet
    [146, 36, 40],   // wine
    [148, 139, 61],  // mustard
];

const MISSING_COLOR: [u8; 4] = [155, 160, 168, 255];

pub fn pack_rgba8(c: [u8; 4]) -> u32 {
    (c[0] as u32) | ((c[1] as u32) << 8) | ((c[2] as u32) << 16) | ((c[3] as u32) << 24)
}

/// Color scheme of the scene: model and discipline come from the model list;
/// the other modes, from the property index.
pub fn compute_scene_colors(scene: &Scene, mode: &ColorMode) -> ColorScheme {
    let n = scene.geometry.elements.len();
    let mut groups: Vec<(String, [u8; 4], Vec<usize>)> = Vec::new();
    match mode {
        ColorMode::ByModel => {
            for m in &scene.models {
                groups.push((m.name.clone(), m.color, m.range.clone().collect()));
            }
        }
        ColorMode::ByDiscipline => {
            let mut by: BTreeMap<_, Vec<usize>> = BTreeMap::new();
            for m in &scene.models {
                by.entry(m.discipline).or_default().extend(m.range.clone());
            }
            for (d, elements) in by {
                groups.push((d.label().to_string(), d.color(), elements));
            }
        }
        _ => return compute_color_scheme(&scene.index, mode),
    }
    color_scheme_from_groups(n, groups)
}

/// Space color: more opaque than the file's and, where the color mode gives
/// none, different from the neighbors'. A zone goes around spaces: it stays
/// faint, or they could not be seen inside it.
pub fn tint_rooms(geom: &ModelGeometry, overrides: &mut [u32]) {
    const ALPHA: u8 = 165;
    const ZONE_ALPHA: u8 = 45;
    // Distance between the spaces on the two sides of a wall or slab (m).
    const GAP: f32 = 0.6;
    let (zones, mut rooms): (Vec<usize>, Vec<usize>) =
        (0..geom.elements.len().min(overrides.len()))
            .filter(|&i| !geom.elements[i].default_visible && !geom.elements[i].parts.is_empty())
            .partition(|&i| geom.elements[i].is_zone());
    for i in zones {
        let [r, g, b] = match overrides[i] {
            0 => (geom.elements[i].parts[0].color).map(|c| (c * 255.0).round() as u8)[..3]
                .try_into()
                .unwrap_or_default(),
            o => [o as u8, (o >> 8) as u8, (o >> 16) as u8],
        };
        overrides[i] = pack_rgba8([r, g, b, ZONE_ALPHA]);
    }
    rooms.sort_by(|&a, &b| {
        let x = |i: usize| geom.elements[i].bounds.0[0];
        x(a).total_cmp(&x(b)).then(a.cmp(&b))
    });
    let widest = (rooms.iter())
        .map(|&i| geom.elements[i].bounds.1[0] - geom.elements[i].bounds.0[0])
        .fold(0.0, f32::max);
    let mut chosen: Vec<usize> = Vec::with_capacity(rooms.len());
    let mut uses = [0usize; ROOM_COLORS.len()];
    for (k, &i) in rooms.iter().enumerate() {
        let (lo, hi) = geom.elements[i].bounds;
        let mut near = [0usize; ROOM_COLORS.len()];
        for j in (0..k).rev() {
            let (l, h) = geom.elements[rooms[j]].bounds;
            if l[0] + widest + GAP < lo[0] {
                break;
            }
            if (0..3).all(|a| l[a] <= hi[a] + GAP && h[a] + GAP >= lo[a]) {
                near[chosen[j]] += 1;
            }
        }
        let c = (0..ROOM_COLORS.len())
            .min_by_key(|&c| (near[c], uses[c]))
            .unwrap_or(0);
        uses[c] += 1;
        chosen.push(c);
        let [r, g, b] = match overrides[i] {
            0 => ROOM_COLORS[c],
            o => [o as u8, (o >> 8) as u8, (o >> 16) as u8],
        };
        overrides[i] = pack_rgba8([r, g, b, ALPHA]);
    }
}

/// Space colors: light and clearly distinct from each other.
const ROOM_COLORS: [[u8; 3]; 8] = [
    [66, 135, 245],  // blue
    [245, 166, 35],  // orange
    [80, 190, 110],  // green
    [214, 84, 150],  // pink
    [240, 214, 70],  // yellow
    [130, 100, 220], // violet
    [60, 195, 205],  // turquoise
    [225, 95, 75],   // coral
];

/// Builds a [`ColorScheme`] from `(label, RGBA8, global indices)` groups.
pub fn color_scheme_from_groups(
    n: usize,
    groups: Vec<(String, [u8; 4], Vec<usize>)>,
) -> ColorScheme {
    let mut overrides = vec![0u32; n];
    let mut legend = Vec::with_capacity(groups.len());
    for (label, color, elements) in groups {
        if elements.is_empty() {
            continue;
        }
        let packed = pack_rgba8(color);
        for &i in &elements {
            if i < n {
                overrides[i] = packed;
            }
        }
        legend.push(LegendEntry {
            label,
            color,
            elements,
        });
    }
    ColorScheme { overrides, legend }
}

/// Colors per result level, from neutral (0) to worst. The parts of an element
/// without a mesh show its level when they don't have one of their own; the
/// legend counts each element at its own level.
pub fn color_scheme_from_levels(
    levels: &[u8],
    names: &[(&str, [u8; 4])],
    view: &ViewState,
) -> ColorScheme {
    let groups = names.iter().enumerate().rev().map(|(l, (name, color))| {
        let of = (0..levels.len()).filter(|&i| usize::from(levels[i]) == l);
        (name.to_string(), *color, of.collect())
    });
    let mut scheme = color_scheme_from_groups(levels.len(), groups.collect());
    for (i, level) in view.inherited_levels(levels) {
        scheme.overrides[i] = pack_rgba8(names[usize::from(level)].1);
    }
    scheme
}

/// Values in the unit of the screen; two that would read the same stay as in
/// the file.
fn in_chosen_unit(entries: &mut [(String, Vec<usize>)], pset: &str, prop: &str) {
    let shown: Vec<String> = (entries.iter())
        .map(|(v, _)| clareza_model::display::show(pset, prop, v).into_owned())
        .collect();
    let mut times: std::collections::HashMap<&str, usize> = Default::default();
    for s in &shown {
        *times.entry(s).or_default() += 1;
    }
    for ((v, _), s) in entries.iter_mut().zip(&shown) {
        if times[s.as_str()] == 1 {
            v.clone_from(s);
        }
    }
}

/// Why the legend says little: no element is in a system of the IFC, and the
/// name may be written as a property.
pub fn legend_note(scheme: &ColorScheme, mode: &ColorMode) -> Option<&'static str> {
    let nobody = matches!(scheme.legend.as_slice(), [one] if one.label == t!("no-system"));
    (*mode == ColorMode::BySystem && nobody).then(|| t!("colors-no-system"))
}

/// Computes the color scheme and the legend for the selected mode.
pub fn compute_color_scheme(index: &ElementIndex, mode: &ColorMode) -> ColorScheme {
    let n = index.records.len();
    if matches!(
        mode,
        ColorMode::Original
            | ColorMode::ByIds
            | ColorMode::ByRules
            | ColorMode::ByIntegrity
            | ColorMode::ByClash
            | ColorMode::ByDiff
    ) {
        return ColorScheme {
            overrides: vec![0u32; n],
            legend: Vec::new(),
        };
    }

    let missing_label = match mode {
        ColorMode::Original
        | ColorMode::ByModel
        | ColorMode::ByDiscipline
        | ColorMode::ByIds
        | ColorMode::ByRules
        | ColorMode::ByIntegrity
        | ColorMode::ByClash
        | ColorMode::ByDiff => "",
        ColorMode::ByClass => t!("no-class"),
        ColorMode::ByStorey => t!("no-storey"),
        ColorMode::BySystem => t!("no-system"),
        ColorMode::ByProperty { .. } => t!("no-value"),
    };

    let mut groups: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for r in &index.records {
        let key = match mode {
            ColorMode::Original
            | ColorMode::ByModel
            | ColorMode::ByDiscipline
            | ColorMode::ByIds
            | ColorMode::ByRules
            | ColorMode::ByIntegrity
            | ColorMode::ByClash
            | ColorMode::ByDiff => {
                unreachable!("handled in compute_scene_colors")
            }
            ColorMode::ByClass => non_empty(&r.class, missing_label),
            ColorMode::ByStorey => non_empty(&r.storey, missing_label),
            ColorMode::BySystem => r
                .systems
                .first()
                .map(|s| non_empty(s, missing_label))
                .unwrap_or_else(|| missing_label.to_string()),
            ColorMode::ByProperty { pset, prop } => r
                .property_value(pset, prop)
                .map(|v| non_empty(v, missing_label))
                .unwrap_or_else(|| missing_label.to_string()),
        };
        groups.entry(key).or_default().push(r.geom_idx);
    }

    let mut entries: Vec<(String, Vec<usize>)> = groups.into_iter().collect();
    if let ColorMode::ByProperty { pset, prop } = mode {
        in_chosen_unit(&mut entries, pset, prop);
    }
    // Sorts by descending count, always leaving the "missing" group last.
    entries.sort_by(|a, b| {
        let am = a.0 == missing_label;
        let bm = b.0 == missing_label;
        am.cmp(&bm)
            .then_with(|| b.1.len().cmp(&a.1.len()))
            .then_with(|| a.0.cmp(&b.0))
    });

    let mut overrides = vec![0u32; n];
    let mut legend = Vec::with_capacity(entries.len());
    let mut palette_idx = 0usize;

    for (label, elements) in entries {
        let color = if label == missing_label {
            MISSING_COLOR
        } else {
            let rgb = color_for_index(palette_idx);
            palette_idx += 1;
            [rgb[0], rgb[1], rgb[2], 255]
        };
        let packed = pack_rgba8(color);
        for &i in &elements {
            overrides[i] = packed;
        }
        legend.push(LegendEntry {
            label,
            color,
            elements,
        });
    }

    ColorScheme { overrides, legend }
}

fn non_empty(s: &str, fallback: &str) -> String {
    if s.trim().is_empty() {
        fallback.to_string()
    } else {
        s.to_string()
    }
}

fn color_for_index(i: usize) -> [u8; 3] {
    if i < PALETTE.len() {
        return PALETTE[i];
    }
    // Golden angle distribution in HSL space for additional categories.
    let h = ((i as f32 * 0.618_034) % 1.0) * 360.0;
    hsl_to_rgb(h, 0.62, 0.50)
}

fn hsl_to_rgb(h: f32, s: f32, l: f32) -> [u8; 3] {
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = l - c * 0.5;
    let (r, g, b) = match h as u32 {
        0..=59 => (c, x, 0.0),
        60..=119 => (x, c, 0.0),
        120..=179 => (0.0, c, x),
        180..=239 => (0.0, x, c),
        240..=299 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    [
        ((r + m) * 255.0).round().clamp(0.0, 255.0) as u8,
        ((g + m) * 255.0).round().clamp(0.0, 255.0) as u8,
        ((b + m) * 255.0).round().clamp(0.0, 255.0) as u8,
    ]
}

#[cfg(test)]
#[path = "colorize_tests.rs"]
mod tests;
