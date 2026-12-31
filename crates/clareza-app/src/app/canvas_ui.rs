//! What a script draws in its window (`clareza.graphics`), and the mouse and
//! the keyboard over it.

use std::collections::BTreeSet;

use clareza_geometry::triangulate::triangulate_2d;
use clareza_script::{Lettering, Op};
use eframe::egui::text::{LayoutJob, TextFormat};
use eframe::egui::{
    self, Align, Color32, FontId, Galley, Mesh, Painter, PointerButton, Pos2, Rect, Response,
    Shape, Stroke, StrokeKind, Vec2, vec2,
};
use glam::DVec2;
use serde_json::{Value, json};

use super::script_own::Own;
use crate::theme;

/// A size between two of these does not need letters of its own.
const SIZES: f32 = 2.0;
/// A turn of the wheel, in points.
const WHEEL: f32 = 40.0;

/// What a window shows.
#[derive(Default)]
pub(super) struct Drawing {
    ops: Vec<(Op, Fill)>,
}

/// How to fill a shape.
enum Fill {
    /// With no dents, or not a shape.
    Simple,
    Triangles(Vec<[f32; 2]>, Vec<[u32; 3]>),
}

/// It bends to the same side all the way, and goes around only once.
fn is_convex(points: &[[f32; 2]]) -> bool {
    let n = points.len();
    let (mut side, mut turns, mut before) = (0.0f32, 0, 0.0f32);
    for i in 0..n {
        let [a, b, c] = [0, 1, 2].map(|k| points[(i + k) % n]);
        let (u, v) = ([b[0] - a[0], b[1] - a[1]], [c[0] - b[0], c[1] - b[1]]);
        let cross = u[0] * v[1] - u[1] * v[0];
        if cross.abs() > 1e-3 {
            if side * cross < 0.0 {
                return false;
            }
            side = cross;
        }
        if u[0].abs() > 1e-3 {
            turns += usize::from(before * u[0] < 0.0);
            before = u[0];
        }
    }
    turns <= 2
}

/// It has a corner like the point of a needle.
fn is_sharp(points: &[[f32; 2]]) -> bool {
    let n = points.len();
    (0..n).any(|i| {
        let [a, b, c] = [0, 1, 2].map(|k| Vec2::from(points[(i + k) % n]));
        let (u, v) = ((a - b).normalized(), (c - b).normalized());
        u.dot(v) > 0.9
    })
}

impl Fill {
    fn of(op: &Op) -> Self {
        let Op::Fill { points, .. } = op else {
            return Self::Simple;
        };
        // The soft edge of a triangle would leave a line between it and the one
        // beside it, in a shape made of many. In a sharp corner, it goes far
        // out of the shape.
        if points.len() == 3 {
            return Self::Triangles(points.clone(), vec![[0, 1, 2]]);
        }
        if is_convex(points) && !is_sharp(points) {
            return Self::Simple;
        }
        let outer: Vec<DVec2> = (points.iter())
            .map(|p| DVec2::new(p[0].into(), p[1].into()))
            .collect();
        let flat = triangulate_2d(&outer, &[]);
        let verts = flat.verts.iter().map(|v| [v.x as f32, v.y as f32]);
        Self::Triangles(verts.collect(), flat.triangles)
    }
}

pub(super) fn rgba(c: [u8; 4]) -> Color32 {
    Color32::from_rgba_unmultiplied(c[0], c[1], c[2], c[3])
}

fn job(text: &Lettering, color: Color32) -> LayoutJob {
    // Letters of a size of their own for each step of a zoom would fill the
    // memory of the letters.
    let size = ((text.size * SIZES).round() / SIZES).clamp(1.0, 400.0);
    let font = match text.mono {
        true => FontId::monospace(size),
        false => FontId::proportional(size),
    };
    let mut job = LayoutJob::single_section(text.text.clone(), TextFormat::simple(font, color));
    job.wrap.max_width = text.wrap.unwrap_or(f32::INFINITY);
    job
}

/// The width and the height of a text of a script.
pub(super) fn measure(ctx: &egui::Context, text: &Lettering) -> [f32; 2] {
    let job = job(text, Color32::WHITE);
    ctx.fonts_mut(|f| f.layout_job(job)).size().into()
}

impl Drawing {
    pub fn new(ops: Vec<Op>) -> Self {
        let ops = ops.into_iter().map(|op| {
            let fill = Fill::of(&op);
            (op, fill)
        });
        Self { ops: ops.collect() }
    }

    pub fn paint(&self, painter: &Painter, rect: Rect, own: &Own) {
        let whole = painter.with_clip_rect(rect.intersect(painter.clip_rect()));
        let mut painter = whole.clone();
        let at = |p: &[f32; 2]| rect.min + vec2(p[0], p[1]);
        for (op, fill) in &self.ops {
            let shape = match op {
                Op::Clip(None) => {
                    painter = whole.clone();
                    continue;
                }
                Op::Clip(Some([x, y, w, h])) => {
                    let part = Rect::from_min_size(at(&[*x, *y]), vec2(*w, *h));
                    painter = whole.with_clip_rect(part.intersect(whole.clip_rect()));
                    continue;
                }
                Op::Image {
                    file,
                    corners,
                    color,
                } => {
                    let corners = corners.each_ref().map(at);
                    match own.draw(painter.ctx(), file, corners, rgba(*color)) {
                        Some(shape) => shape,
                        None => continue,
                    }
                }
                Op::Fill { points, color } => match fill {
                    Fill::Simple => Shape::convex_polygon(
                        points.iter().map(at).collect(),
                        rgba(*color),
                        Stroke::NONE,
                    ),
                    Fill::Triangles(verts, triangles) => {
                        let mut mesh = Mesh::default();
                        for v in verts {
                            mesh.colored_vertex(at(v), rgba(*color));
                        }
                        for t in triangles {
                            mesh.add_triangle(t[0], t[1], t[2]);
                        }
                        mesh.into()
                    }
                },
                Op::Line {
                    points,
                    closed,
                    width,
                    color,
                } => {
                    let points: Vec<Pos2> = points.iter().map(at).collect();
                    let stroke = Stroke::new(*width, rgba(*color));
                    match closed {
                        true => Shape::closed_line(points, stroke),
                        false => Shape::line(points, stroke),
                    }
                }
                Op::Circle {
                    at: center,
                    radius,
                    width,
                    color,
                } => match width {
                    None => Shape::circle_filled(at(center), *radius, rgba(*color)),
                    Some(w) => {
                        Shape::circle_stroke(at(center), *radius, Stroke::new(*w, rgba(*color)))
                    }
                },
                Op::Rect {
                    at: corner,
                    size,
                    round,
                    width,
                    color,
                } => {
                    let r = Rect::from_min_size(at(corner), vec2(size[0], size[1]));
                    match width {
                        None => Shape::rect_filled(r, *round, rgba(*color)),
                        Some(w) => {
                            let stroke = Stroke::new(*w, rgba(*color));
                            Shape::rect_stroke(r, *round, stroke, StrokeKind::Middle)
                        }
                    }
                }
                Op::Text {
                    at: corner,
                    text,
                    align,
                    angle,
                    color,
                } => {
                    let mut job = job(text, rgba(*color));
                    let (side, part) = match align {
                        clareza_script::Align::Left => (Align::LEFT, 0.0),
                        clareza_script::Align::Center => (Align::Center, 0.5),
                        clareza_script::Align::Right => (Align::RIGHT, 1.0),
                    };
                    job.halign = side;
                    let galley: std::sync::Arc<Galley> = painter.layout_job(job);
                    let along = text.wrap.unwrap_or_default() * part;
                    let from = at(corner) + Vec2::angled(*angle) * along;
                    let shape = egui::epaint::TextShape::new(from, galley, rgba(*color));
                    shape.with_angle(*angle).into()
                }
            };
            painter.add(shape);
        }
    }
}

/// The colors of the program, for a drawing that wants to match it.
pub(super) fn colors() -> Value {
    let c = |c: Color32| {
        let [r, g, b, a] = c.to_srgba_unmultiplied();
        json!([r, g, b, a].map(|v| f64::from(v) / 255.0))
    };
    let back = theme::bg_float();
    json!({
        "dark": theme::is_dark([back.r(), back.g(), back.b()]),
        "background": c(back),
        "text": c(theme::text()),
        "dim": c(theme::text_dim()),
        "line": c(theme::border()),
        "accent": c(theme::accent()),
        "ok": c(theme::ok()),
        "warn": c(theme::warn()),
        "error": c(theme::error()),
    })
}

/// The mouse and the keyboard over a drawing.
#[derive(Default)]
pub(super) struct Hands {
    pub at: Vec2,
    pub buttons: BTreeSet<u8>,
    pub keys: BTreeSet<String>,
    focused: bool,
    /// The last press: which button, when, where, and how many in a row.
    last: Option<(u8, f64, Vec2, u8)>,
}

/// The name of a function of the window, and what it receives.
pub(super) type Happened = (&'static str, Vec<Value>);

fn number(button: PointerButton) -> u8 {
    match button {
        PointerButton::Primary => 1,
        PointerButton::Secondary => 2,
        PointerButton::Middle => 3,
        PointerButton::Extra1 => 4,
        PointerButton::Extra2 => 5,
    }
}

fn key_name(key: egui::Key) -> String {
    match key {
        egui::Key::Enter => "return".into(),
        egui::Key::Minus => "-".into(),
        egui::Key::Plus => "+".into(),
        egui::Key::Equals => "=".into(),
        egui::Key::Comma => ",".into(),
        egui::Key::Period => ".".into(),
        egui::Key::Slash => "/".into(),
        key => key.name().to_lowercase(),
    }
}

impl Hands {
    /// How many times in a row this button was pressed here.
    fn clicks(&mut self, button: u8, pressed: bool, now: f64) -> u8 {
        let again = self.last.filter(|(b, time, at, _)| {
            *b == button && (!pressed || now - time < 0.35) && (*at - self.at).length() < 6.0
        });
        let count = again.map_or(1, |(_, _, _, n)| n.saturating_add(u8::from(pressed)));
        if pressed {
            self.last = Some((button, now, self.at, count));
        }
        count
    }

    /// What happened over the drawing in this frame. `wheel`: the script uses
    /// it, and the place around does not scroll.
    pub fn listen(&mut self, ui: &egui::Context, r: &Response, wheel: bool) -> Vec<Happened> {
        let mut out: Vec<Happened> = Vec::new();
        let rect = r.rect;
        let over = r.contains_pointer();
        if over && ui.input(|i| i.pointer.any_pressed()) {
            r.request_focus();
        }
        let focused = r.has_focus();
        if focused != self.focused {
            self.focused = focused;
            out.push(("focus", vec![focused.into()]));
        }
        if focused {
            // Otherwise they would take the keyboard to another place.
            let all = egui::EventFilter {
                tab: true,
                horizontal_arrows: true,
                vertical_arrows: true,
                escape: true,
            };
            ui.memory_mut(|m| m.set_focus_lock_filter(r.id, all));
        }
        let (events, held) = ui.input(|i| (i.events.clone(), i.modifiers));
        let round = |n: f32| f64::from((n * 100.0).round() / 100.0);
        for e in events {
            match e {
                egui::Event::PointerMoved(pos) if over || !self.buttons.is_empty() => {
                    let at = pos - rect.min;
                    let by = at - self.at;
                    if by != Vec2::ZERO {
                        self.at = at;
                        let args = [at.x, at.y, by.x, by.y].map(round);
                        out.push(("mousemoved", args.map(Value::from).into()));
                    }
                }
                egui::Event::PointerButton {
                    pos,
                    button,
                    pressed,
                    ..
                } => {
                    let n = number(button);
                    let what = match pressed {
                        true if over && rect.contains(pos) && self.buttons.insert(n) => {
                            "mousepressed"
                        }
                        false if self.buttons.remove(&n) => "mousereleased",
                        _ => continue,
                    };
                    self.at = pos - rect.min;
                    let clicks = self.clicks(n, pressed, ui.input(|i| i.time));
                    let [x, y] = [self.at.x, self.at.y].map(round);
                    out.push((what, vec![x.into(), y.into(), n.into(), clicks.into()]));
                }
                egui::Event::MouseWheel { unit, delta, .. } if over && wheel => {
                    let step = match unit {
                        egui::MouseWheelUnit::Point => 1.0 / WHEEL,
                        egui::MouseWheelUnit::Line | egui::MouseWheelUnit::Page => 1.0,
                    };
                    let by = [delta.x, delta.y].map(|d| round(d * step));
                    out.push(("wheelmoved", by.map(Value::from).into()));
                }
                egui::Event::Key {
                    key,
                    pressed,
                    repeat,
                    ..
                } if focused || !pressed => {
                    let name = key_name(key);
                    if pressed {
                        self.keys.insert(name.clone());
                        out.push(("keypressed", vec![name.into(), repeat.into()]));
                    } else if self.keys.remove(&name) {
                        out.push(("keyreleased", vec![name.into()]));
                    }
                }
                egui::Event::Text(text) if focused => out.push(("textinput", vec![text.into()])),
                _ => {}
            }
        }
        for (name, on) in [
            ("shift", held.shift),
            ("ctrl", held.command),
            ("alt", held.alt),
        ] {
            if on && (focused || over) {
                self.keys.insert(name.into());
            } else {
                self.keys.remove(name);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shape_with_a_dent_is_filled_in_parts() {
        let square = [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]];
        assert!(is_convex(&square));
        let arrow = [[0.0, 0.0], [10.0, 5.0], [0.0, 10.0], [4.0, 5.0]];
        assert!(!is_convex(&arrow));
        // Always to the same side, but twice around.
        let star: Vec<[f32; 2]> = (0..5)
            .map(|i| (i as f32 * 4.0 * std::f32::consts::PI / 5.0).sin_cos())
            .map(|(y, x)| [x * 10.0, y * 10.0])
            .collect();
        assert!(!is_convex(&star));
        let op = Op::Fill {
            points: arrow.into(),
            color: [255; 4],
        };
        assert!(matches!(Fill::of(&op), Fill::Triangles(_, t) if t.len() == 2));
    }

    /// The soft edge is only for what it does not spoil.
    #[test]
    fn a_soft_edge_does_not_go_out_of_the_shape() {
        let fill = |points: &[[f32; 2]]| {
            let points = points.to_vec();
            Fill::of(&Op::Fill {
                points,
                color: [255; 4],
            })
        };
        let square = fill(&[[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]]);
        assert!(matches!(square, Fill::Simple));
        let needle = fill(&[[0.0, 0.0], [50.0, 1.0], [100.0, 0.0], [50.0, -1.0]]);
        assert!(matches!(needle, Fill::Triangles(_, t) if t.len() == 2));
        let triangle = fill(&[[0.0, 0.0], [10.0, 0.0], [0.0, 10.0]]);
        assert!(matches!(triangle, Fill::Triangles(_, t) if t.len() == 1));
    }
}
