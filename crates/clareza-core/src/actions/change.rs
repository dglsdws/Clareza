//! View changes.

use clareza_i18n::t;
use clareza_model::{display, number};
use glam::{DVec3, Vec3};
use serde_json::{Value, json};

use super::{Found, Outcome, Reply, Target, element_label, elements};
use crate::camera::{OrbitCamera, StandardView};
use crate::colorize::ColorMode;
use crate::coordinates::Place;
use crate::measure::{DistanceMeasurement, MeasureState, PlacePin, min_distance_elements};
use crate::scene::{ElemKey, Scene, ViewState, bounds_of};
use crate::section::{SectionMode, SectionState};

/// What the changes alter. The window lends its parts.
pub struct Desk<'a> {
    pub scene: &'a mut Scene,
    pub view: &'a mut ViewState,
    pub camera: &'a mut OrbitCamera,
    pub section: &'a mut SectionState,
    pub measure: &'a mut MeasureState,
    pub colors: &'a mut ColorMode,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Pick {
    #[default]
    Replace,
    Add,
    /// Ctrl+click: added if it is out, removed if it is in.
    Toggle,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Cut {
    Off,
    /// Turns on a mode with the values it already had.
    Mode(SectionMode),
    /// Section Box around elements.
    Around(Target),
    /// Section Box in project coordinates (m); with no value, the model bounds.
    Box {
        min: [Option<f64>; 3],
        max: [Option<f64>; 3],
    },
    /// Goes back to the model bounds.
    Reset,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Change {
    Select {
        target: Target,
        pick: Pick,
        /// The element shown in Properties; without it, the first one.
        primary: Option<ElemKey>,
    },
    Isolate {
        target: Target,
        /// Turns on the models and spaces that are hiding any of them.
        reveal: bool,
    },
    Hide(Target),
    /// Shows again.
    Show {
        target: Target,
        /// Also turns on the models that are off.
        reveal: bool,
    },
    ShowAll,
    /// Frames; with no target, everything visible.
    Frame(Option<Target>),
    Look(StandardView),
    Ortho(bool),
    Xray(bool),
    /// Spaces (`IfcSpace`).
    Spaces(bool),
    Cut(Cut),
    Color(ColorMode),
    /// Minimum distance between two elements, or the coordinates of one.
    Measure(Target),
}

impl Change {
    /// Goes into the view history.
    pub fn is_recorded(&self) -> bool {
        !matches!(self, Change::Select { .. } | Change::Measure(_))
    }

    /// The target, to replace [`Target::Problems`] with the elements.
    pub fn target_mut(&mut self) -> Option<&mut Target> {
        match self {
            Change::Select { target, .. }
            | Change::Isolate { target, .. }
            | Change::Hide(target)
            | Change::Show { target, .. }
            | Change::Frame(Some(target))
            | Change::Cut(Cut::Around(target))
            | Change::Measure(target) => Some(target),
            _ => None,
        }
    }
}

impl Desk<'_> {
    pub fn apply(&mut self, change: &Change) -> Outcome {
        match change {
            Change::Select {
                target,
                pick,
                primary,
            } => self.select(target, *pick, *primary),
            Change::Isolate { target, reveal } => self.isolate(target, *reveal),
            Change::Hide(target) => {
                let found = self.find_some(target)?;
                self.hide(&found.items);
                Ok(self.changed(t!("act-hidden", n = found.items.len()), &found))
            }
            Change::Show { target, reveal } => {
                let found = self.find_some(target)?;
                if *reveal {
                    show_models(self.scene, self.view, &found.items);
                }
                let geometry = &self.scene.geometry.elements;
                if found.items.iter().all(|&i| !geometry[i].default_visible) {
                    self.view.show_spaces = true;
                }
                self.view.show_indices(found.items.iter().copied());
                Ok(self.changed(t!("act-shown", n = found.items.len()), &found))
            }
            Change::ShowAll => {
                self.view.show_all();
                let n = self.visible();
                Ok(Reply::new(
                    t!("act-all-visible", n = elements(n)),
                    json!({ "visible": n }),
                ))
            }
            Change::Frame(target) => self.frame(target.as_ref()),
            Change::Look(v) => {
                self.camera.set_view(*v);
                Ok(Reply::text(t!("act-view", name = v.label().to_lowercase())))
            }
            Change::Ortho(on) => {
                self.camera.ortho = *on;
                Ok(Reply::text(if *on {
                    t!("act-ortho")
                } else {
                    t!("act-perspective")
                }))
            }
            Change::Xray(on) => {
                self.view.xray = *on;
                self.view.dirty = true;
                Ok(Reply::text(if *on {
                    t!("act-xray-on")
                } else {
                    t!("act-xray-off")
                }))
            }
            Change::Spaces(on) => {
                self.view.show_spaces = *on;
                self.view.dirty = true;
                Ok(Reply::text(if *on {
                    t!("act-spaces-on")
                } else {
                    t!("act-spaces-off")
                }))
            }
            Change::Cut(cut) => self.cut(cut),
            Change::Color(mode) => {
                *self.colors = mode.clone();
                Ok(Reply::text(match mode {
                    ColorMode::Original => t!("act-colors-original").into(),
                    m => t!("act-colors-by", name = m.label().to_lowercase()),
                }))
            }
            Change::Measure(target) => self.measure(target),
        }
    }

    fn find(&self, target: &Target) -> Result<Found, String> {
        target.find(self.scene, self.view)
    }

    /// For what makes no sense without any element.
    fn find_some(&self, target: &Target) -> Result<Found, String> {
        let found = self.find(target)?;
        if !found.items.is_empty() {
            return Ok(found);
        }
        Err(match target {
            Target::Selection => t!("act-nothing-selected").into(),
            _ if !found.missing.is_empty() => {
                t!("act-not-found", names = found.missing.join(", "))
            }
            _ => t!("act-no-element").into(),
        })
    }

    fn visible(&self) -> usize {
        let geom = &self.scene.geometry;
        (0..geom.elements.len())
            .filter(|&i| self.view.is_visible(i, geom))
            .count()
    }

    fn changed(&self, mut text: String, found: &Found) -> Reply {
        let n = found.items.len();
        if !found.missing.is_empty() {
            text += &t!("act-also-not-found", names = found.missing.join(", "));
        }
        let mut data = json!({ "elements": n, "visible": self.visible() });
        if !found.missing.is_empty() {
            data["missing"] = json!(found.missing);
        }
        Reply::new(text + ".", data)
    }

    fn select(&mut self, target: &Target, pick: Pick, primary: Option<ElemKey>) -> Outcome {
        let found = self.find(target)?;
        if found.items.is_empty() && !found.missing.is_empty() {
            return Err(t!("act-not-found", names = found.missing.join(", ")));
        }
        let first = primary.or_else(|| self.scene.key_of(*found.items.first()?));
        match pick {
            Pick::Replace => self.view.select(first, found.items.iter().copied()),
            Pick::Add => {
                self.view.selected.extend(&found.items);
                self.view.primary = self.view.primary.or(first);
                self.view.dirty = true;
            }
            Pick::Toggle => {
                for &i in &found.items {
                    if let Some(key) = self.scene.key_of(i) {
                        self.view.toggle_select(key, i);
                    }
                }
                // If the primary one left, another takes over.
                if self.view.primary.is_none() {
                    let next = self.view.selected.iter().min().copied();
                    self.view.primary = next.and_then(|i| self.scene.key_of(i));
                }
            }
        }
        let n = self.view.selected.len();
        let mut data = json!({ "selected": n });
        let mut text = match n {
            0 => t!("act-none-selected").to_owned(),
            n => t!("act-selected", n = n),
        };
        if !found.missing.is_empty() {
            text += &t!("act-also-not-found", names = found.missing.join(", "));
            data["missing"] = json!(found.missing);
        }
        Ok(Reply::new(text + ".", data))
    }

    /// Hides; if the one shown in Properties is among them, it is removed from
    /// there.
    fn hide(&mut self, items: &[usize]) {
        let primary = self.view.primary.and_then(|k| self.scene.global_of(k));
        self.view.hide_indices(items.iter().copied());
        if primary.is_some_and(|i| items.contains(&i)) {
            self.view.primary = None;
        }
    }

    fn isolate(&mut self, target: &Target, reveal: bool) -> Outcome {
        let found = self.find_some(target)?;
        if !self.view.isolate_indices(found.items.iter().copied()) {
            return Err(t!("act-no-geometry").into());
        }
        if reveal {
            show_models(self.scene, self.view, &found.items);
            self.view.reveal(&self.scene.geometry, &found.items);
        }
        Ok(self.changed(t!("act-isolated", n = found.items.len()), &found))
    }

    fn frame(&mut self, target: Option<&Target>) -> Outcome {
        let geom = &self.scene.geometry;
        let (bounds, what) = match target {
            Some(t) => {
                let found = self.find_some(t)?;
                let n = found.items.len();
                (bounds_of(geom, found.items), t!("act-framed", n = n))
            }
            None => {
                let all = (0..geom.elements.len()).filter(|&i| self.view.is_visible(i, geom));
                (bounds_of(geom, all), t!("act-all-framed").into())
            }
        };
        let (lo, hi) = bounds.ok_or(t!("act-frame-empty"))?;
        self.camera.fit(lo, hi);
        Ok(Reply::text(what))
    }

    fn cut(&mut self, cut: &Cut) -> Outcome {
        match cut {
            Cut::Off => self.section.mode = SectionMode::Off,
            Cut::Mode(m) => self.section.mode = *m,
            Cut::Around(target) => {
                let found = self.find_some(target)?;
                let (lo, hi) =
                    bounds_of(&self.scene.geometry, found.items).ok_or(t!("act-cut-empty"))?;
                self.section.fit_box(lo, hi);
            }
            Cut::Box { min, max } => {
                let origin = self.scene.geometry.origin;
                let (mut lo, mut hi) = self.section.model_bounds;
                for a in 0..3 {
                    let local = |v: f64| (v - origin[a]) as f32;
                    lo[a] = min[a].map_or(lo[a], local);
                    hi[a] = max[a].map_or(hi[a], local);
                    if lo[a] >= hi[a] {
                        let (l, h) = self.section.model_bounds;
                        return Err(t!(
                            "act-cut-nothing",
                            axis = ["X", "Y", "Z"][a],
                            low = number(origin[a] + f64::from(l[a]), 2),
                            high = number(origin[a] + f64::from(h[a]), 2)
                        ));
                    }
                }
                self.section.box_min = lo;
                self.section.box_max = hi;
                self.section.mode = SectionMode::Box;
            }
            Cut::Reset => {
                let (lo, hi) = (self.scene.geometry.bounds()).ok_or(t!("no-model-open"))?;
                self.section.reset_to_bounds(Vec3::from(lo), Vec3::from(hi));
            }
        }
        let data = cut_data(self.section, self.scene.geometry.origin);
        Ok(Reply::new(
            match self.section.mode {
                SectionMode::Off => t!("act-section-off"),
                SectionMode::Box => t!("act-section-box"),
                SectionMode::Planes => t!("act-section-planes"),
            },
            data,
        ))
    }

    /// Where an element is: its box in the axes of the file and on the map.
    fn locate(&mut self, i: usize) -> Outcome {
        let scene = &*self.scene;
        let m = scene.model_at(i).ok_or(t!("act-measure-none"))?;
        let elements = &scene.geometry.elements;
        // What has no mesh is where its parts are.
        let parts = m.meshless.get(&elements[i].id);
        let own: Vec<usize> = match parts {
            Some(p) => (p.iter().filter_map(|id| m.geometry_index.get(id)).copied()).collect(),
            None => vec![i],
        };
        let points = own.iter().map(|&i| &elements[i]).flat_map(|e| {
            let meshes = e.parts.iter().flat_map(|p| p.positions.iter());
            meshes.chain(e.lines.iter().flat_map(|l| l.points.iter()))
        });
        let mut ends: Option<(Place, Place)> = None;
        for p in points {
            let at = scene.place_of(m, Vec3::from(*p));
            ends = Some(match ends {
                Some((lo, hi)) => (lo.with(at, DVec3::min), hi.with(at, DVec3::max)),
                None => (at, at),
            });
        }
        let (lo, hi) = ends.ok_or(t!("act-measure-none"))?;
        let file = (lo.file + hi.file) / 2.0;
        let map = m.survey.map.as_ref().map(|map| map.on_map(file));
        let place = Place { file, map };
        let point = scene.point_at(m, file);
        let data = json!({ "center": place.data(), "min": lo.data(), "max": hi.data() });
        let lines: Vec<_> = place.lines().into_iter().map(|(text, _)| text).collect();
        let label = element_label(scene, i);
        let text = t!("act-measure-place", label = label, at = lines.join("; "));
        self.measure.places.push(PlacePin { point, place });
        Ok(Reply::new(text, data))
    }

    fn measure(&mut self, target: &Target) -> Outcome {
        let found = self.find_some(target)?;
        if let [one] = found.items[..] {
            return self.locate(one);
        }
        let [a, b] = found.items[..] else {
            return Err(t!("act-measure-two", n = found.items.len()));
        };
        let geom = &self.scene.geometry.elements;
        let (dist, pa, pb) =
            min_distance_elements(&geom[a], &geom[b]).ok_or(t!("act-measure-none"))?;
        let label = [a, b].map(|i| element_label(self.scene, i)).join(" – ");
        let m = DistanceMeasurement {
            a: pa,
            b: pb,
            label: Some(label.clone()),
            intersecting: dist <= 1e-4,
        };
        let text = if m.intersecting {
            t!("act-measure-touch", label = label)
        } else {
            t!(
                "act-measure",
                label = label,
                value = display::metres(m.distance().into())
            )
        };
        let data = json!({ "distance_m": m.distance(), "touching": m.intersecting });
        self.measure.distances.push(m);
        Ok(Reply::new(text, data))
    }
}

/// Turns on the models of these elements that are off. Returns whether any was.
pub fn show_models(scene: &mut Scene, view: &mut ViewState, items: &[usize]) -> bool {
    let mut changed = false;
    for &i in items {
        let off = scene.model_at(i).filter(|m| !m.visible).map(|m| m.id);
        if let Some(m) = off.and_then(|id| scene.model_mut(id)) {
            m.visible = true;
            changed = true;
        }
    }
    if changed {
        view.hidden_models = scene.hidden_ranges();
        view.dirty = true;
    }
    changed
}

/// Clip in project coordinates.
pub(super) fn cut_data(s: &SectionState, origin: DVec3) -> Value {
    let round = |v: f64| (v * 1000.0).round() / 1000.0;
    let world = |p: Vec3| (origin + p.as_dvec3()).to_array().map(round);
    match s.mode {
        SectionMode::Off => json!({ "mode": "off" }),
        SectionMode::Box => json!({
            "mode": "box",
            "min": world(s.box_min),
            "max": world(s.box_max),
        }),
        SectionMode::Planes => {
            let planes: Vec<Value> = (s.planes.iter().enumerate())
                .filter(|(_, p)| p.enabled)
                .map(|(a, p)| {
                    json!({
                        "axis": (["x", "y", "z"][a]),
                        "at": round(origin[a] + f64::from(p.position)),
                        "keeps": if p.inverted { "above" } else { "below" },
                    })
                })
                .collect();
            json!({ "mode": "planes", "planes": planes })
        }
    }
}
