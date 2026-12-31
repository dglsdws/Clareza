//! What the windows of the scripts draw over the model (`w:draw_3d`), and what
//! the user picks in the 3D view for them (`w:pick`).
//!
//! It all belongs to the window: when it closes, the model is as it was. The
//! user can also turn off the drawing and keep the window.

use std::time::Instant;

use clareza_core::colorize::{ColorScheme, pack_rgba8};
use clareza_core::project::Project;
use eframe::egui::{CornerRadius, FontId, Painter, Pos2, Rect, Stroke, StrokeKind};
use glam::{DVec3, Vec3};

use super::*;
use crate::app::align_ui::{banner, point_under};
use crate::app::canvas_ui::rgba;
use crate::overlay::{Overlay, Seen, is_cut};
use crate::renderer::Strokes;

#[derive(Clone, Copy, PartialEq, Eq)]
enum What {
    Element,
    Point,
    /// Something the script drew, by its `id`.
    Item,
}

struct Pick {
    what: What,
    text: Option<String>,
    /// Goes on after the first one.
    keep: bool,
    since: Instant,
}

/// What a window has in the 3D view.
#[derive(Default)]
pub(super) struct Over {
    overlay: Overlay,
    /// Goes up when the drawing changes, and when the colors do.
    version: (u64, u64),
    pub hidden: bool,
    pick: Option<Pick>,
}

impl Over {
    pub fn is_empty(&self) -> bool {
        self.overlay.is_empty()
    }

    fn is_shown(&self) -> bool {
        !self.hidden && !self.is_empty()
    }

    /// Returns the elements that do not exist.
    pub fn draw(&mut self, items: &Value, project: &Project) -> Reply {
        let new = Overlay::read(items)?;
        self.version.0 += 1;
        self.version.1 += u64::from(new.painted != self.overlay.painted);
        self.overlay = new;
        let mut missing = Vec::new();
        for p in &self.overlay.painted {
            let found = Target::Refs(p.elements.clone()).find(&project.scene, &project.view)?;
            missing.extend(found.missing);
        }
        Ok(json!({ "missing": missing }))
    }

    /// `asks`: the user did something, or has just opened it. By itself, a
    /// script would take the mouse whenever it wanted.
    pub fn pick(&mut self, args: &Value, asks: bool) -> Reply {
        if !asks {
            return Err(t!("live-only-asks", name = "pick"));
        }
        let map = args.as_object().ok_or_else(|| t!("pick-table"))?;
        let known = ["what", "text", "keep"];
        let mut names = map.keys().filter(|k| !["do", "window"].contains(&&***k));
        if let Some(k) = names.find(|k| !known.contains(&&***k)) {
            let names = known.join(", ");
            return Err(t!("content-has-keys", at = "pick", key = k, names = names));
        }
        let what = match map.get("what").and_then(Value::as_str) {
            None if map.get("what").is_none_or(Value::is_null) => What::Element,
            Some("element") => What::Element,
            Some("point") => What::Point,
            Some("item") => What::Item,
            _ => return Err(t!("pick-what").into()),
        };
        let text = match map.get("text") {
            None | Some(Value::Null) => None,
            Some(Value::String(s)) => Some(s.trim().chars().take(TITLE).collect()),
            Some(_) => return Err(t!("content-text", at = "pick", key = "text")),
        };
        self.pick = Some(Pick {
            what,
            text,
            keep: map.get("keep") == Some(&Value::Bool(true)),
            since: Instant::now(),
        });
        Ok(Value::Null)
    }

    pub fn stop_picking(&mut self) {
        self.pick = None;
    }
}

/// What is under the mouse, for whoever is picking.
struct Under {
    at: Vec3,
    /// Pulled to a corner.
    corner: bool,
    label: Option<String>,
    found: Value,
}

/// What the graphics card has, and where the mouse is.
#[derive(Default)]
pub(super) struct Shown3d {
    drawn: Vec<(u64, u64, u64)>,
    origin: DVec3,
    painted: Vec<(u64, u64, u64)>,
    hover: Option<Under>,
}

impl LivesState {
    fn over(&self) -> impl Iterator<Item = (&Life, u64, &Over)> {
        let of = |l| {
            let l: &Life = l;
            l.screens.iter().map(move |(id, s)| (l, *id, &s.over))
        };
        self.all.iter().flat_map(of)
    }

    /// Whose drawings are over the model now.
    pub fn drawing_names(&self) -> Vec<String> {
        let mut all = Vec::new();
        for (l, id, _) in self.over().filter(|(_, _, o)| o.is_shown()) {
            let title = &l.screens[&id].title;
            all.push(match &l.owner.ran {
                Some(r) => format!("{title} · {}", r.extension),
                None => title.clone(),
            });
        }
        all
    }

    pub fn hide_drawings(&mut self) {
        let screens = self.all.iter_mut().flat_map(|l| l.screens.values_mut());
        screens.for_each(|s| s.over.hidden = true);
    }

    /// The window that the user is picking for: the last one that asked.
    fn picking(&self) -> Option<(u64, u64, &Pick)> {
        self.over()
            .filter(|(l, ..)| l.session.is_some())
            .filter_map(|(l, id, o)| Some((l.id, id, o.pick.as_ref()?)))
            .max_by_key(|(.., p)| p.since)
    }

    pub fn is_picking(&self) -> bool {
        self.picking().is_some()
    }

    /// `None`: the user gave up.
    fn picked(&mut self, found: Option<Value>) {
        let Some((life, window, pick)) = self.picking() else {
            return;
        };
        let ends = found.is_none() || !pick.keep;
        let Some(l) = self.all.iter_mut().find(|l| l.id == life) else {
            return;
        };
        if ends && let Some(s) = l.screens.get_mut(&window) {
            s.over.pick = None;
        }
        l.happened(window, ("picked", found.into_iter().collect()));
    }

    pub fn cancel_pick(&mut self) {
        self.picked(None);
    }
}

impl ClarezaApp {
    /// What changed since the last time, for the graphics card.
    pub(in crate::app) fn new_strokes(&mut self) -> Option<Strokes> {
        let empty = self.project.scene.is_empty();
        let shown = || (self.lives.over()).filter(|(_, _, o)| o.is_shown() && !empty);
        let now: Vec<_> = shown().map(|(l, id, o)| (l.id, id, o.version.0)).collect();
        let origin = self.project.scene.geometry.origin;
        let seen = &self.lives.shown;
        if now == seen.drawn && (origin == seen.origin || now.is_empty()) {
            return None;
        }
        let mut out = Strokes::default();
        shown().for_each(|(_, _, o)| o.overlay.strokes(origin, &mut out));
        self.lives.shown.drawn = now;
        self.lives.shown.origin = origin;
        Some(out)
    }

    /// The colors the scripts gave are no longer the same.
    pub(in crate::app) fn painted_changed(&mut self) -> bool {
        let now: Vec<_> = (self.lives.over())
            .filter(|(_, _, o)| o.is_shown() && !o.overlay.painted.is_empty())
            .map(|(l, id, o)| (l.id, id, o.version.1))
            .collect();
        let changed = now != self.lives.shown.painted;
        self.lives.shown.painted = now;
        changed
    }

    /// Over the colors of the program, except in what it is pointing at.
    pub(in crate::app) fn paint_from_scripts(&self, scheme: &mut ColorScheme) {
        let mut spared: Option<Vec<usize>> = None;
        for (_, _, o) in self.lives.over().filter(|(_, _, o)| o.is_shown()) {
            for p in &o.overlay.painted {
                let target = Target::Refs(p.elements.clone());
                let Ok(found) = target.find(&self.project.scene, &self.project.view) else {
                    continue;
                };
                let spared = spared.get_or_insert_with(|| {
                    let clash = self.clash_focus_pair().into_iter();
                    clash.chain(self.diff_focus()).collect()
                });
                for i in found.items.into_iter().filter(|i| !spared.contains(i)) {
                    if let Some(o) = scheme.overrides.get_mut(i) {
                        *o = pack_rgba8(p.color);
                    }
                }
            }
        }
    }

    /// The element, as `clareza.find` gives it, and where the click was.
    fn picked_element(&self, i: usize, at: Vec3, corner: bool) -> Option<Under> {
        let r = self.project.scene.index.records.get(i)?;
        let model = self.project.scene.model_at(i)?;
        let kind = clareza_core::classes::class_label(&r.class);
        Some(Under {
            at,
            corner,
            label: Some(match r.name.is_empty() {
                true => kind,
                false => format!("{kind}: {}", r.name),
            }),
            found: json!({
                "guid": r.guid,
                "id": format!("#{}", r.id),
                "class": r.class,
                "name": r.name,
                "model": model.name,
                "corner": corner,
            }),
        })
    }

    fn under_pick(&self, (x, y): (f32, f32), w: f32, h: f32) -> Option<Under> {
        let (life, window, pick) = self.lives.picking()?;
        let origin = self.project.scene.geometry.origin;
        let clips = self.project.section.active_planes();
        let mut under = match pick.what {
            What::Element => {
                let (i, at) = self.pick_at(x, y, w, h)?;
                self.picked_element(i, at, false)?
            }
            What::Point => {
                let geom = &self.project.scene.geometry;
                let visible = |i: usize| self.project.view.is_visible(i, geom);
                let camera = &self.project.camera;
                let elements = &geom.elements;
                let (i, at, corner) =
                    point_under(elements, camera, (x, y), (w, h), &clips, visible)?;
                self.picked_element(i, at, corner)?
            }
            What::Item => {
                let over = &self.lives.all.iter().find(|l| l.id == life)?.screens[&window].over;
                let seen = Seen {
                    camera: &self.project.camera,
                    at: glam::vec2(x, y),
                    size: glam::vec2(w, h),
                    planes: &clips,
                    origin,
                };
                let eye = self.project.camera.ray(x, y, w, h);
                let front = self
                    .pick_at(x, y, w, h)
                    .map(|(_, p)| (p - eye.origin).dot(eye.dir));
                let (id, at) = (over.overlay.under(&seen, front)).filter(|_| over.is_shown())?;
                Under {
                    at,
                    corner: false,
                    label: None,
                    found: json!({ "item": id }),
                }
            }
        };
        let at = (origin + under.at.as_dvec3()).to_array();
        under.found["point"] = json!(at.map(|v| (v * 1e5).round() / 1e5));
        Some(under)
    }

    pub(in crate::app) fn hover_pick(&mut self, at: Option<(f32, f32)>, w: f32, h: f32) {
        self.lives.shown.hover = at.and_then(|at| self.under_pick(at, w, h));
    }

    pub(in crate::app) fn click_pick(&mut self, at: (f32, f32), w: f32, h: f32) {
        if let Some(under) = self.under_pick(at, w, h) {
            self.lives.shown.hover = None;
            self.lives.picked(Some(under.found));
            self.ctx.request_repaint();
        }
    }

    /// The texts of the scripts, and what the user is picking for them.
    pub(in crate::app) fn draw_from_scripts(
        &self,
        painter: &Painter,
        rect: Rect,
        to_screen: impl Fn(Vec3) -> Option<Pos2>,
    ) {
        let origin = self.project.scene.geometry.origin;
        let clips = self.project.section.active_planes();
        for (_, _, o) in self.lives.over().filter(|(_, _, o)| o.is_shown()) {
            for label in o.overlay.texts() {
                let at = (label.at - origin).as_vec3();
                let Some(p) = to_screen(at).filter(|p| rect.contains(*p) && !is_cut(at, &clips))
                else {
                    continue;
                };
                let (font, ink) = (FontId::proportional(label.size), rgba(label.color));
                let text = painter.layout_no_wrap(label.text.clone(), font, ink);
                let place = Rect::from_center_size(p, text.size());
                if let Some(back) = label.back {
                    let around = place.expand2(vec2(5.0, 2.0));
                    painter.rect_filled(around, CornerRadius::same(4), rgba(back));
                }
                painter.galley(place.min, text, ink);
            }
        }
        let Some((life, _, pick)) = self.lives.picking() else {
            return;
        };
        if let Some(u) = &self.lives.shown.hover
            && let Some(p) = to_screen(u.at)
        {
            let mark = Rect::from_center_size(p, Vec2::splat(13.0));
            for (width, ink) in [
                (4.0, egui::Color32::from_black_alpha(140)),
                (2.0, egui::Color32::from_rgb(255, 130, 20)),
            ] {
                let stroke = Stroke::new(width, ink);
                match u.corner {
                    // Square: snapped to a corner.
                    true => painter.rect_stroke(mark, 0.0, stroke, StrokeKind::Middle),
                    false => painter.circle_stroke(p, 6.0, stroke),
                };
            }
            if let Some(label) = u.label.as_ref().filter(|_| pick.what == What::Element) {
                let white = egui::Color32::WHITE;
                let text = painter.layout_no_wrap(label.clone(), FontId::proportional(12.0), white);
                let place = Rect::from_min_size(p + vec2(14.0, 10.0), text.size());
                let dark = egui::Color32::from_rgba_unmultiplied(20, 24, 32, 220);
                painter.rect_filled(place.expand2(vec2(6.0, 3.0)), CornerRadius::same(4), dark);
                painter.galley(place.min, text, white);
            }
        }
        // Whoever asks is always said.
        let owner = self.lives.all.iter().find(|l| l.id == life);
        let owner = match owner.and_then(|l| l.owner.ran.as_ref()) {
            Some(r) => r.extension.clone(),
            None => t!("pick-script").into(),
        };
        let asked = pick.text.as_deref().filter(|t| !t.is_empty());
        let asked = asked.unwrap_or(match pick.what {
            What::Element => t!("pick-element"),
            What::Point => t!("pick-point"),
            What::Item => t!("pick-item"),
        });
        let esc = match pick.keep {
            true => t!("align-esc-finish"),
            false => t!("align-esc-cancel"),
        };
        let text = format!("{}  {owner}: {asked} · {esc}", icon::PUZZLE_PIECE);
        if self.align_points.is_none() {
            banner(painter, rect, text);
        }
    }
}

#[cfg(test)]
#[path = "live_3d_tests.rs"]
mod tests;
