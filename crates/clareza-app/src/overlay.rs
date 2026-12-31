//! What a script draws over the model (`w:draw_3d`): lines, faces, points,
//! texts and the colors of elements.
//!
//! Points come in the coordinates of the scene, in meters, and stay in `f64`:
//! only on the way to the graphics card do they become relative to its origin,
//! which moves when the models are realigned.

use clareza_core::actions::ElementRef;
use clareza_geometry::triangulate::triangulate_2d;
use clareza_i18n::t;
use glam::{DVec2, DVec3, Vec2, Vec3, Vec4};
use serde_json::{Map, Value};

use crate::camera::OrbitCamera;
use crate::picking::{line_under, ray_triangle};
use crate::renderer::{Strokes, Vertex};

/// Things in a drawing, and what they are made of. More than this would weigh
/// on the whole program.
const MAX_MARKS: usize = 50_000;
const MAX_POINTS: usize = 500_000;
const MAX_TEXTS: usize = 2_000;
/// Corners of a face, which is divided into triangles: the time grows much
/// faster than their number.
const MAX_CORNERS: usize = 5_000;
const MAX_LETTERS: usize = 200;
/// Farther than this (m) from zero, it is a mistake.
const FARTHEST: f64 = 1e8;
/// How far from the mouse a line, a point or a text still counts, in points.
const REACH: f32 = 6.0;

type Rgba = [u8; 4];
const BLUE: Rgba = [64, 128, 242, 255];

#[derive(Debug, Clone, PartialEq)]
enum Shape {
    Line {
        points: Vec<DVec3>,
        width: f32,
    },
    Point {
        at: DVec3,
        size: f32,
    },
    Faces {
        points: Vec<DVec3>,
        triangles: Vec<[u32; 3]>,
        /// One for each point. Without it, that of the mark.
        colors: Vec<Rgba>,
        /// With the light of the model, or the exact color.
        lit: bool,
    },
    Text(Label),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Label {
    pub at: DVec3,
    pub text: String,
    pub size: f32,
    pub color: Rgba,
    /// What is behind the letters. `None`: nothing.
    pub back: Option<Rgba>,
}

#[derive(Debug, Clone, PartialEq)]
struct Mark {
    shape: Shape,
    color: Rgba,
    /// In front of the model, even where it would be hidden.
    on_top: bool,
    /// What the script calls it, when it can be picked.
    id: Option<Value>,
}

/// Elements in another color.
#[derive(Debug, Clone, PartialEq)]
pub struct Painted {
    pub elements: Vec<ElementRef>,
    pub color: Rgba,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Overlay {
    marks: Vec<Mark>,
    pub painted: Vec<Painted>,
}

fn point(v: &Value) -> Option<DVec3> {
    let all = v.as_array().filter(|a| a.len() == 3)?;
    let mut out = DVec3::ZERO;
    for i in 0..3 {
        out[i] = all[i].as_f64().filter(|n| n.abs() <= FARTHEST)?;
    }
    Some(out)
}

fn points(v: &Value, least: usize) -> Result<Vec<DVec3>, String> {
    (v.as_array())
        .and_then(|all| all.iter().map(point).collect::<Option<Vec<_>>>())
        .filter(|all| all.len() >= least)
        .ok_or_else(|| t!("draw3d-points", n = least))
}

/// `{ 1, 0.5, 0 }`, `{ 1, 0.5, 0, 0.8 }`, `"#ff8000"` or `"#ff8000cc"`.
fn color(v: &Value) -> Result<Rgba, String> {
    let read = match v {
        Value::String(s) => (s.strip_prefix('#'))
            .filter(|h| [6, 8].contains(&h.len()) && h.bytes().all(|b| b.is_ascii_hexdigit()))
            .and_then(|h| {
                let at = |i: usize| u8::from_str_radix(&h[i * 2..i * 2 + 2], 16).ok();
                let alpha = if h.len() == 8 { at(3)? } else { 255 };
                Some([at(0)?, at(1)?, at(2)?, alpha])
            }),
        Value::Array(all) if [3, 4].contains(&all.len()) => {
            let mut out = [255; 4];
            let fits = all.iter().zip(&mut out).all(|(v, o)| {
                let n = v
                    .as_f64()
                    .map(|n| (n.clamp(0.0, 1.0) * 255.0).round() as u8);
                *o = n.unwrap_or_default();
                n.is_some()
            });
            fits.then_some(out)
        }
        _ => None,
    };
    read.ok_or_else(|| t!("draw3d-color").into())
}

fn given<'a>(map: &'a Map<String, Value>, key: &str) -> Option<&'a Value> {
    map.get(key).filter(|v| !v.is_null())
}

fn number(map: &Map<String, Value>, key: &str, default: f32, most: f32) -> Result<f32, String> {
    let Some(v) = given(map, key) else {
        return Ok(default);
    };
    (v.as_f64().map(|n| n as f32))
        .filter(|n| *n > 0.0 && *n <= most)
        .ok_or_else(|| t!("draw3d-number", key = key, most = most))
}

fn yes(map: &Map<String, Value>, key: &str, default: bool) -> Result<bool, String> {
    match given(map, key) {
        None => Ok(default),
        Some(v) => v.as_bool().ok_or_else(|| t!("draw3d-yes", key = key)),
    }
}

/// A flat outline, with holes, in triangles.
fn face(outline: &[DVec3], holes: &[Vec<DVec3>]) -> Option<(Vec<DVec3>, Vec<[u32; 3]>)> {
    let from = outline[0];
    let around = outline.iter().zip(outline.iter().cycle().skip(1));
    let normal = around
        .map(|(a, b)| (*a - from).cross(*b - from))
        .sum::<DVec3>()
        .try_normalize()?;
    let x = normal.any_orthonormal_vector();
    let y = normal.cross(x);
    let flat = |ring: &[DVec3]| -> Vec<DVec2> {
        let at = |p: &DVec3| DVec2::new((*p - from).dot(x), (*p - from).dot(y));
        ring.iter().map(at).collect()
    };
    let holes: Vec<Vec<DVec2>> = holes.iter().map(|h| flat(h)).collect();
    let cut = triangulate_2d(&flat(outline), &holes);
    let verts = cut.verts.iter().map(|p| from + x * p.x + y * p.y);
    (!cut.triangles.is_empty()).then(|| (verts.collect(), cut.triangles))
}

/// `points` and `triangles` (positions from 1), as `clareza.geometry` gives.
fn mesh(map: &Map<String, Value>) -> Result<(Vec<DVec3>, Vec<[u32; 3]>), String> {
    let points = points(map.get("points").unwrap_or(&Value::Null), 3)?;
    let corner = |v: &Value| {
        let n = v
            .as_u64()
            .filter(|n| (1..=points.len() as u64).contains(n))?;
        u32::try_from(n - 1).ok()
    };
    let triangle = |v: &Value| {
        let all = v.as_array().filter(|a| a.len() == 3)?;
        Some([corner(&all[0])?, corner(&all[1])?, corner(&all[2])?])
    };
    let triangles = (map["triangles"].as_array())
        .and_then(|all| all.iter().map(triangle).collect::<Option<Vec<_>>>())
        .ok_or_else(|| t!("draw3d-triangles"))?;
    Ok((points, triangles))
}

fn elements(map: &Map<String, Value>) -> Result<Vec<ElementRef>, String> {
    let model = match given(map, "model") {
        None => None,
        Some(v) => Some(v.as_str().ok_or_else(|| t!("draw3d-elements"))?.to_owned()),
    };
    let one = |v: &Value| {
        Some(ElementRef {
            element: v.as_str()?.to_owned(),
            model: model.clone(),
        })
    };
    (map["elements"].as_array())
        .and_then(|all| all.iter().map(one).collect())
        .ok_or_else(|| t!("draw3d-elements").into())
}

/// What says what an item is, and what goes with it.
const KINDS: [(&str, &[&str]); 6] = [
    ("line", &["closed", "width", "on_top", "id"]),
    ("point", &["size", "on_top", "id"]),
    ("face", &["holes", "light", "on_top", "id"]),
    ("triangles", &["points", "colors", "light", "on_top", "id"]),
    ("text", &["at", "size", "background", "id"]),
    ("elements", &["model"]),
];

impl Overlay {
    /// The list given to `w:draw_3d`.
    pub fn read(items: &Value) -> Result<Self, String> {
        let mut out = Self::default();
        let all = match items {
            Value::Null => return Ok(out),
            Value::Array(all) => all,
            // An empty table of Lua.
            Value::Object(m) if m.is_empty() => return Ok(out),
            _ => return Err(t!("draw3d-list").into()),
        };
        if all.len() > MAX_MARKS {
            return Err(t!("draw3d-too-much").into());
        }
        let (mut size, mut texts) = (0, 0);
        for (i, item) in all.iter().enumerate() {
            size += (out.add(item)).map_err(|e| t!("draw3d-item", n = i + 1, error = e))?;
            texts += usize::from(item.get("text").is_some());
            if size > MAX_POINTS || texts > MAX_TEXTS {
                return Err(t!("draw3d-too-much").into());
            }
        }
        Ok(out)
    }

    /// Returns how big it is.
    fn add(&mut self, item: &Value) -> Result<usize, String> {
        let kinds = || KINDS.map(|(k, _)| k).join(", ");
        let map = item
            .as_object()
            .ok_or_else(|| t!("draw3d-kind", kinds = kinds()))?;
        let mut found = KINDS.iter().filter(|(k, _)| given(map, k).is_some());
        let (Some((kind, others)), None) = (found.next(), found.next()) else {
            return Err(t!("draw3d-kind", kinds = kinds()));
        };
        let known = |k: &str| k == *kind || ["color", "alpha"].contains(&k) || others.contains(&k);
        if let Some(key) = map.keys().find(|k| !known(k)) {
            let names = [&["color", "alpha"], *others].concat().join(", ");
            return Err(t!("draw3d-key", kind = *kind, key = key, names = names));
        }
        let color_of = |default: Rgba| -> Result<Rgba, String> {
            let mut c = given(map, "color").map_or(Ok(default), color)?;
            if let Some(a) = given(map, "alpha") {
                let a = a.as_f64().ok_or_else(|| t!("draw3d-color"))?;
                c[3] = (a.clamp(0.0, 1.0) * 255.0).round() as u8;
            }
            Ok(c)
        };
        let what = &map[*kind];
        let mut paint = color_of(if *kind == "text" { [255; 4] } else { BLUE })?;
        let shape = match *kind {
            "line" => {
                let mut points = points(what, 2)?;
                if yes(map, "closed", false)? {
                    points.push(points[0]);
                }
                let width = number(map, "width", 2.0, 100.0)?;
                Shape::Line { points, width }
            }
            "point" => Shape::Point {
                at: point(what).ok_or_else(|| t!("draw3d-point"))?,
                size: number(map, "size", 8.0, 200.0)?,
            },
            "face" => {
                let holes = match given(map, "holes") {
                    None => Vec::new(),
                    Some(v) => (v.as_array().ok_or_else(|| t!("draw3d-points", n = 3))?)
                        .iter()
                        .map(|h| points(h, 3))
                        .collect::<Result<_, _>>()?,
                };
                let outline = points(what, 3)?;
                if outline.len() + holes.iter().map(Vec::len).sum::<usize>() > MAX_CORNERS {
                    return Err(t!("live-corners", n = MAX_CORNERS));
                }
                let (points, triangles) =
                    face(&outline, &holes).ok_or_else(|| t!("draw3d-flat"))?;
                Shape::Faces {
                    points,
                    triangles,
                    colors: Vec::new(),
                    lit: yes(map, "light", true)?,
                }
            }
            "triangles" => {
                let (points, triangles) = mesh(map)?;
                let colors = match given(map, "colors") {
                    None => Vec::new(),
                    Some(v) => (v.as_array().into_iter().flatten())
                        .map(color)
                        .collect::<Result<Vec<_>, _>>()?,
                };
                if given(map, "colors").is_some() && colors.len() != points.len() {
                    return Err(t!("draw3d-colors", n = points.len()));
                }
                Shape::Faces {
                    points,
                    triangles,
                    colors,
                    lit: yes(map, "light", true)?,
                }
            }
            "text" => {
                let text = match what {
                    Value::String(s) => s.clone(),
                    Value::Number(n) => n.to_string(),
                    _ => return Err(t!("draw3d-text").into()),
                };
                Shape::Text(Label {
                    at: (map.get("at").and_then(point)).ok_or_else(|| t!("draw3d-text"))?,
                    text: text.chars().take(MAX_LETTERS).collect(),
                    size: number(map, "size", 13.0, 200.0)?,
                    color: paint,
                    back: match given(map, "background") {
                        None => Some([20, 24, 32, 210]),
                        Some(Value::Bool(false)) => None,
                        Some(v) => Some(color(v)?),
                    },
                })
            }
            _ => {
                // Zero is the original color of the element.
                paint[3] = paint[3].max(1);
                let elements = elements(map)?;
                let size = elements.len();
                let color = paint;
                self.painted.push(Painted { elements, color });
                return Ok(size);
            }
        };
        let id = given(map, "id").cloned();
        if id
            .as_ref()
            .is_some_and(|v| !v.is_string() && !v.is_number())
        {
            return Err(t!("draw3d-id").into());
        }
        let size = match &shape {
            Shape::Line { points, .. } => points.len(),
            Shape::Faces {
                points, triangles, ..
            } => points.len() + triangles.len(),
            _ => 1,
        };
        self.marks.push(Mark {
            shape,
            color: paint,
            on_top: yes(map, "on_top", false)?,
            id,
        });
        Ok(size)
    }

    pub fn is_empty(&self) -> bool {
        self.marks.is_empty() && self.painted.is_empty()
    }

    pub fn texts(&self) -> impl Iterator<Item = &Label> {
        self.marks.iter().filter_map(|m| match &m.shape {
            Shape::Text(label) => Some(label),
            _ => None,
        })
    }

    /// Puts it with what goes to the graphics card.
    pub fn strokes(&self, origin: DVec3, out: &mut Strokes) {
        let local = |p: DVec3| (p - origin).as_vec3();
        for m in &self.marks {
            match &m.shape {
                Shape::Line { points, width } => {
                    for p in points.windows(2) {
                        let ends = [local(p[0]), local(p[1])];
                        out.line(ends, *width, m.color, m.on_top);
                    }
                }
                Shape::Point { at, size } => out.line([local(*at); 2], *size, m.color, m.on_top),
                Shape::Faces {
                    points,
                    triangles,
                    colors,
                    lit,
                } => {
                    for t in triangles {
                        let [a, b, c] = t.map(|i| local(points[i as usize]));
                        let normal = match lit {
                            true => (b - a).cross(c - a).normalize_or_zero(),
                            false => Vec3::ZERO,
                        };
                        let corners = t.map(|i| {
                            let color = colors.get(i as usize).unwrap_or(&m.color);
                            Vertex::of_face(local(points[i as usize]), normal, *color, m.on_top)
                        });
                        out.face(corners);
                    }
                }
                Shape::Text(_) => {}
            }
        }
    }

    /// What has a name and is under the mouse. `front`: how far the model is
    /// there. What is thin comes before the faces: they are hard to hit.
    pub fn under(&self, seen: &Seen<'_>, front: Option<f32>) -> Option<(&Value, Vec3)> {
        let ray = seen
            .camera
            .ray(seen.at.x, seen.at.y, seen.size.x, seen.size.y);
        let limit = front.map_or(f32::INFINITY, |d| d * 1.002 + 0.02);
        let local = |p: DVec3| (p - seen.origin).as_vec3();
        let mut thin: Option<(f32, &Value, Vec3)> = None;
        let mut wide: Option<(bool, f32, &Value, Vec3)> = None;
        for m in &self.marks {
            let Some(id) = &m.id else { continue };
            let mut near = |a: Vec3, b: Vec3, reach: f32, on_top: bool| {
                let Some((off, p)) =
                    line_under([a, b], seen.camera, seen.at, seen.size, seen.planes)
                else {
                    return;
                };
                let off = off - reach;
                let hidden = !on_top && (p - ray.origin).dot(ray.dir) > limit;
                if off <= REACH && !hidden && thin.is_none_or(|(o, ..)| off < o) {
                    thin = Some((off, id, p));
                }
            };
            match &m.shape {
                Shape::Line { points, width } => {
                    for p in points.windows(2) {
                        near(local(p[0]), local(p[1]), width / 2.0, m.on_top);
                    }
                }
                Shape::Point { at, size } => near(local(*at), local(*at), size / 2.0, m.on_top),
                Shape::Text(l) => near(local(l.at), local(l.at), l.size, true),
                Shape::Faces {
                    points, triangles, ..
                } => {
                    for t in triangles {
                        let [a, b, c] = t.map(|i| local(points[i as usize]));
                        let Some(far) = ray_triangle(ray.origin, ray.dir, a, b, c) else {
                            continue;
                        };
                        let p = ray.origin + ray.dir * far;
                        let first = wide.is_none_or(|(top, d, ..)| {
                            (m.on_top && !top) || (m.on_top == top && far < d)
                        });
                        if first && (m.on_top || far <= limit) && !is_cut(p, seen.planes) {
                            wide = Some((m.on_top, far, id, p));
                        }
                    }
                }
            }
        }
        (thin.map(|(_, id, p)| (id, p))).or(wide.map(|(_, _, id, p)| (id, p)))
    }
}

/// On the side that the section cuts away.
pub fn is_cut(p: Vec3, planes: &[Vec4]) -> bool {
    planes.iter().any(|pl| pl.dot(p.extend(1.0)) < 0.0)
}

/// From where the drawing is looked at.
pub struct Seen<'a> {
    pub camera: &'a OrbitCamera,
    /// The mouse, and the size of the view.
    pub at: Vec2,
    pub size: Vec2,
    pub planes: &'a [Vec4],
    /// Of the scene.
    pub origin: DVec3,
}

#[cfg(test)]
#[path = "overlay_tests.rs"]
mod tests;
