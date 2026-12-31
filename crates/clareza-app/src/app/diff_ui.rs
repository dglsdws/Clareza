//! Revision comparison (Model Diff): the previous revision enters the scene
//! only as a reference; the panel lists what changed and the 3D view colors the
//! changes.

use clareza_core::classes::class_label;
use clareza_core::project::Project;
use clareza_core::revision::{
    Kind, changes_sheet, counted, kinds, motion_text, percent, summary, title_of,
};
use clareza_i18n::t;
use std::collections::{BTreeMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

use clareza_core::actions::{Change as ViewChange, Place, TOLERANCE_MM};
use clareza_core::align;
use clareza_core::result_colors;
use clareza_core::saved::Compare;
use clareza_core::undo::{self, Ignored};
use clareza_diff::{Change, Diff, Progress, Side, compare, shown as named};
use clareza_geometry::ElementMesh;
use clareza_model::{IfcModel, display};
use eframe::egui::{
    self, Align, Color32, CornerRadius, Layout, Pos2, Rect, RichText, Sense, Stroke, Ui, Vec2, vec2,
};
use egui_phosphor::regular as icon;
use glam::{DAffine3, DVec3, Vec3};

use super::background::{Job, Poll};
use super::navigator::{empty_state, icon_button};
use super::units_ui::length_drag;
use super::{ClarezaApp, file_name};
use crate::camera::OrbitCamera;
use crate::colorize::ColorMode;
use crate::dock::Pane;
use crate::scene::{ElemKey, LoadedModel, ModelId, bounds_of};
use crate::session::SessionCompare;
use crate::theme;

const ROW_H: f32 = 22.0;

/// What appears in 3D.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Shown {
    /// The new revision and the removed ones.
    #[default]
    New,
    /// Same, with the previous position or shape of what changed.
    Both,
    /// Only the previous revision.
    Old,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Grouping {
    #[default]
    Kind,
    Container,
    Class,
}

impl Grouping {
    fn label(self) -> &'static str {
        match self {
            Self::Kind => t!("compare-change"),
            Self::Container => t!("storey"),
            Self::Class => t!("class"),
        }
    }
}

/// What the result depends on: if anything changes, the comparison runs again.
#[derive(Clone)]
struct Inputs {
    pair: Compare,
    models: [Weak<IfcModel>; 2],
    placements: [DAffine3; 2],
    tolerance_mm: f32,
}

impl PartialEq for Inputs {
    fn eq(&self, o: &Self) -> bool {
        self.pair == o.pair
            && self.tolerance_mm == o.tolerance_mm
            && self.placements == o.placements
            && self.models.iter().zip(&o.models).all(|(a, b)| a.ptr_eq(b))
    }
}

struct Running {
    inputs: Inputs,
    job: Job<Option<Diff>>,
    progress: Arc<Progress>,
    started: Instant,
}

enum Line {
    Group {
        title: String,
        count: usize,
    },
    /// Position in `Diff::changes`.
    Change(usize),
}

pub(super) struct DiffState {
    pick_old: Option<ModelId>,
    pick_new: Option<ModelId>,
    job: Option<Running>,
    /// Inputs of the last result (or of the last attempt).
    done: Option<Inputs>,
    /// Kinds of each change of the project's `diff`; empty = only ignored information.
    kinds: Vec<Vec<Kind>>,
    last_ms: u128,
    shown: Shown,
    off: HashSet<Kind>,
    grouping: Grouping,
    query: String,
    closed: HashSet<String>,
    lines: Vec<Line>,
    /// Focused change (position in `Diff::changes`).
    current: Option<usize>,
    scroll_to_current: bool,
    isolated: bool,
    /// The isolation is that of a single change.
    one: bool,
    notice: String,
}

impl Default for DiffState {
    fn default() -> Self {
        Self {
            pick_old: None,
            pick_new: None,
            job: None,
            done: None,
            kinds: Vec::new(),
            last_ms: 0,
            shown: Shown::New,
            off: HashSet::new(),
            grouping: Grouping::Kind,
            query: String::new(),
            closed: HashSet::new(),
            lines: Vec::new(),
            current: None,
            scroll_to_current: false,
            isolated: false,
            one: false,
            notice: String::new(),
        }
    }
}

impl DiffState {
    /// The previous revision is the one on screen.
    pub fn shows_old(&self) -> bool {
        self.shown == Shown::Old
    }

    pub fn change_count(&self) -> usize {
        self.kinds.iter().filter(|k| !k.is_empty()).count()
    }

    /// Open and still without any result.
    pub fn is_pending(&self, p: &Project) -> bool {
        p.compare.is_some() && self.done.is_none()
    }

    pub fn is_running(&self) -> bool {
        self.job.is_some()
    }

    /// Forgets the comparison; the grouping remains.
    pub fn clear(&mut self) {
        self.cancel();
        *self = Self {
            grouping: self.grouping,
            ..Self::default()
        };
    }

    /// What was found no longer applies; [`ClarezaApp::poll_comparison`] looks
    /// again.
    pub fn outdated(&mut self) {
        self.done = None;
    }

    fn cancel(&mut self) {
        if let Some(j) = self.job.take() {
            j.progress.cancel.store(true, Ordering::Relaxed);
        }
    }

    /// The file of one of the sides was read again: the entity numbers may be
    /// different.
    pub fn model_reloaded(&mut self, id: ModelId, p: &mut Project) {
        if p.compare.is_some_and(|c| c.has(id)) {
            self.set_result(None, p);
            self.done = None;
        }
    }

    fn set_result(&mut self, diff: Option<Diff>, p: &mut Project) {
        let guid = |d: &Diff, i: usize| {
            let c = &d.changes[i];
            (c.guid.clone(), c.is_removed())
        };
        let focused = (p.diff.as_ref()).zip(self.current).map(|(d, i)| guid(d, i));
        p.diff = diff;
        self.current = p.diff.as_ref().and_then(|d| {
            let f = focused?;
            (0..d.changes.len()).find(|&i| guid(d, i) == f)
        });
        self.classify(p);
    }

    pub fn classify(&mut self, p: &Project) {
        self.kinds = p.diff.as_ref().map_or(Vec::new(), |d| {
            d.changes.iter().map(|c| kinds(c, &p.ignored)).collect()
        });
        self.rebuild_lines(p);
    }

    fn on(&self, k: Kind) -> bool {
        !self.off.contains(&k)
    }

    /// Changes that pass the filters, in list order.
    fn listed(&self, p: &Project) -> Vec<usize> {
        let Some(d) = &p.diff else {
            return Vec::new();
        };
        let q = self.query.trim().to_lowercase();
        let mut out: Vec<usize> = (0..d.changes.len())
            .filter(|&i| self.kinds[i].iter().any(|&k| self.on(k)))
            .filter(|&i| {
                let c = &d.changes[i];
                let has = |t: &str| t.to_lowercase().contains(&q);
                q.is_empty()
                    || [&c.name, &c.class, &c.guid, &c.container]
                        .iter()
                        .any(|t| has(t))
                    || c.props
                        .iter()
                        .any(|p| has(named(&p.name)) || has(named(&p.set)))
            })
            .collect();
        out.sort_by_cached_key(|&i| {
            let c = &d.changes[i];
            (
                self.group_order(i),
                self.group_of(d, i),
                self.kinds[i].first().copied(),
                c.class.clone(),
                c.name.clone(),
                c.guid.clone(),
            )
        });
        out
    }

    fn group_order(&self, i: usize) -> Option<Kind> {
        match self.grouping {
            Grouping::Kind => self.main_kind(i),
            _ => None,
        }
    }

    /// The most important kind among those the filter shows.
    pub fn main_kind(&self, i: usize) -> Option<Kind> {
        self.kinds[i].iter().copied().find(|&k| self.on(k))
    }

    fn group_of(&self, d: &Diff, i: usize) -> String {
        let c = &d.changes[i];
        let or = |s: &str, none: &str| if s.is_empty() { none } else { s }.to_owned();
        match self.grouping {
            Grouping::Kind => self.main_kind(i).map_or("", Kind::label).to_owned(),
            Grouping::Container => or(&c.container, t!("no-storey")),
            Grouping::Class => class_label(&c.class),
        }
    }

    fn rebuild_lines(&mut self, p: &Project) {
        self.lines.clear();
        let Some(d) = &p.diff else {
            return;
        };
        let mut groups: Vec<(String, Vec<usize>)> = Vec::new();
        for i in self.listed(p) {
            let g = self.group_of(d, i);
            match groups.last_mut() {
                Some((t, v)) if *t == g => v.push(i),
                _ => groups.push((g, vec![i])),
            }
        }
        for (title, items) in groups {
            let open = !self.closed.contains(&title);
            self.lines.push(Line::Group {
                title,
                count: items.len(),
            });
            if open {
                self.lines.extend(items.into_iter().map(Line::Change));
            }
        }
    }
}

impl ClarezaApp {
    pub(super) fn show_revisions_tab(&mut self) {
        self.open_pane(Pane::Revisions);
    }

    // --------------------------------------------------------- compared pair

    /// The previous revision has finished being read.
    pub(super) fn add_previous_revision(&mut self, loaded: LoadedModel, new: ModelId) {
        let dirty = self.clash.dirty;
        self.add_model(loaded);
        let Some(old) = self.project.scene.models.last().map(|m| m.id) else {
            return;
        };
        if self.project.scene.model(new).is_none() {
            return;
        }
        let adjust = align::same_adjust(&self.project.scene, old, new);
        let discipline = self.project.scene.model(new).map(|m| m.discipline);
        if let Some(m) = self.project.scene.model_mut(old) {
            m.adjust = adjust.unwrap_or_default();
            m.discipline = discipline.unwrap_or(m.discipline);
            self.realign_pending |= !m.adjust.is_identity();
        }
        let opened = Some(old);
        self.start_comparison(Compare { old, new, opened });
        // The previous revision does not enter the clashes: they remain valid.
        self.clash.dirty = dirty;
    }

    fn start_comparison(&mut self, pair: Compare) {
        self.diff.cancel();
        self.diff.set_result(None, &mut self.project);
        self.diff.done = None;
        self.diff.isolated = false;
        self.project.compare = Some(pair);
        for m in &mut self.project.scene.models {
            m.reference = m.id == pair.old;
        }
        self.project.scene.link_rooms();
        self.after_scene_change();
        self.set_color_mode(ColorMode::ByDiff);
        self.show_revisions_tab();
    }

    /// Goes back to normal. The previous revision leaves the scene if the
    /// comparison was what opened it.
    pub(super) fn end_comparison(&mut self) {
        let Some(pair) = self.project.compare else {
            return;
        };
        let close = pair.opened == Some(pair.old);
        if self.changes_isolated() {
            self.show_all_changes();
        }
        if self.project.colors == ColorMode::ByDiff {
            self.set_color_mode(ColorMode::Original);
        }
        if close {
            self.remove_model(pair.old); // clears the comparison state
            return;
        }
        self.project.compare = None;
        self.project.diff = None;
        self.project.ignored.clear();
        self.diff.clear();
        if let Some(m) = self.project.scene.model_mut(pair.old) {
            m.reference = false;
        }
        self.project.scene.link_rooms();
        self.after_scene_change();
    }

    /// A model left the scene.
    pub(super) fn comparison_model_removed(&mut self, id: ModelId) {
        let Some(pair) = self.project.compare.filter(|p| p.has(id)) else {
            return;
        };
        self.project.compare = None;
        self.project.diff = None;
        self.project.ignored.clear();
        self.diff.clear();
        for m in &mut self.project.scene.models {
            m.reference = false;
        }
        self.project.scene.link_rooms();
        if self.project.colors == ColorMode::ByDiff {
            self.set_color_mode(ColorMode::Original);
        }
        debug_assert!(pair.old != pair.new);
    }

    /// Tolerance for the next comparisons; the one that is open stays as it is.
    pub(super) fn set_default_tolerance(&mut self, mm: f32) {
        if self.project.compare.is_none() {
            self.project.tolerance_mm = mm;
        }
    }

    /// `opened`: model opened for each one in the session.
    pub(super) fn restore_comparison(&mut self, c: &SessionCompare, opened: &[Option<ModelId>]) {
        let id = |i: usize| opened.get(i).copied().flatten();
        let (Some(old), Some(new)) = (id(c.old), id(c.new)) else {
            return;
        };
        if old == new {
            return;
        }
        self.project.tolerance_mm = c
            .tolerance_mm
            .clamp(*TOLERANCE_MM.start(), *TOLERANCE_MM.end());
        self.project.ignored = c.ignored.iter().cloned().collect();
        let opened = c.opened.then_some(old);
        let layout = self.dock.layout.clone();
        self.start_comparison(Compare { old, new, opened });
        self.dock.layout = layout;
    }

    fn pick_previous_file(&mut self, new: ModelId, ctx: &egui::Context) {
        let Some(path) = self
            .file_dialog()
            .set_title(t!("compare-older"))
            .add_filter(t!("ifc-models"), &["ifc", "ifczip", "IFC", "IFCZIP"])
            .pick_file()
        else {
            return;
        };
        self.compare_with_file(path, new, ctx);
    }

    /// Compares two models already open.
    pub(super) fn compare_open(&mut self, old: ModelId, new: ModelId) {
        let opened = self.project.compare.and_then(|c| c.opened);
        self.start_comparison(Compare { old, new, opened });
    }

    pub(super) fn compare_with_file(&mut self, path: PathBuf, new: ModelId, ctx: &egui::Context) {
        self.spawn_load(path, None, None, ctx);
        if let Some(l) = self.loading.last_mut() {
            l.compare_with = Some(new);
        }
    }

    // -------------------------------------------------------- background

    fn comparison_inputs(&self) -> Option<Inputs> {
        let pair = self.project.compare?;
        let (a, b) = (
            self.project.scene.model(pair.old)?,
            self.project.scene.model(pair.new)?,
        );
        Some(Inputs {
            pair,
            models: [Arc::downgrade(&a.model), Arc::downgrade(&b.model)],
            placements: [a.placement, b.placement],
            tolerance_mm: self.project.tolerance_mm,
        })
    }

    /// Receives the result and redoes the comparison when one of the sides
    /// changes.
    pub(super) fn poll_comparison(&mut self, ctx: &egui::Context) {
        let Some(inputs) = self.comparison_inputs() else {
            return;
        };
        if let Some(running) = &self.diff.job {
            if running.inputs != inputs {
                self.diff.cancel();
            } else {
                match running.job.poll() {
                    Poll::Ready(diff) => {
                        self.diff.last_ms = running.started.elapsed().as_millis();
                        self.diff.job = None;
                        self.diff.done = Some(inputs);
                        self.diff.set_result(diff, &mut self.project);
                        self.refresh_comparison_view();
                    }
                    Poll::Waiting => {
                        ctx.request_repaint_after(Duration::from_millis(100));
                    }
                    Poll::Crashed => {
                        self.diff.job = None;
                        self.diff.done = Some(inputs);
                        self.error = Some(t!("compare-failed").into());
                    }
                }
                return;
            }
        }
        // With the mouse button held down the value is still changing
        // (tolerance, adjustment).
        if self.diff.done.as_ref() == Some(&inputs)
            || self.realign_pending
            || ctx.input(|i| i.pointer.any_down())
        {
            return;
        }
        self.spawn_comparison(inputs);
        ctx.request_repaint_after(Duration::from_millis(50));
    }

    fn spawn_comparison(&mut self, inputs: Inputs) {
        let part = |id| {
            let m = self.project.scene.model(id)?;
            let meshes: Vec<ElementMesh> = self.project.scene.geometry.elements[m.range.clone()]
                .iter()
                .filter(|e| e.is_drawn())
                .cloned()
                .collect();
            Some((m.model.clone(), meshes, m.placement))
        };
        let (Some(old), Some(new)) = (part(inputs.pair.old), part(inputs.pair.new)) else {
            return;
        };
        let origin = self.project.scene.geometry.origin;
        let tolerance = inputs.tolerance_mm / 1000.0;
        let progress = Arc::new(Progress::default());
        let pr = progress.clone();
        let job = Job::start(&self.ctx, move || {
            fn side(p: &(Arc<IfcModel>, Vec<ElementMesh>, DAffine3), origin: DVec3) -> Side<'_> {
                Side {
                    model: &p.0,
                    elements: &p.1,
                    placement: p.2,
                    origin,
                }
            }
            compare(side(&old, origin), side(&new, origin), tolerance, &pr)
        });
        self.diff.job = Some(Running {
            inputs,
            job,
            progress,
            started: Instant::now(),
        });
    }

    // ------------------------------------------------------------------- 3D

    pub(super) fn refresh_comparison_view(&mut self) {
        self.color_dirty = true;
        self.sync_model_visibility();
    }

    /// Elements of the other revision that are not shown now.
    pub(super) fn superseded_elements(&self) -> HashSet<usize> {
        let Some((pair, old)) = self
            .project
            .compare
            .and_then(|p| Some((p, self.project.scene.model(p.old)?.range.clone())))
        else {
            return HashSet::new();
        };
        let (Some(d), true) = (&self.project.diff, self.project.colors == ColorMode::ByDiff) else {
            return old.collect();
        };
        if self.diff.shown == Shown::Old {
            let new = self.project.scene.model(pair.new).map(|m| m.range.clone());
            return new.into_iter().flatten().collect();
        }
        let shows = |i| match self.diff.main_kind(i) {
            Some(Kind::Removed) => true,
            Some(Kind::Reshaped | Kind::Moved) => {
                self.diff.shown == Shown::Both || self.diff.current == Some(i)
            }
            _ => false,
        };
        result_colors::superseded(&self.project.scene, pair, d, shows)
    }

    /// Arrow from the old place to the new one, in the focused change.
    pub(super) fn draw_diff_overlay(
        &self,
        painter: &egui::Painter,
        to_screen: &impl Fn(&OrbitCamera, Vec3) -> Option<Pos2>,
    ) {
        if self.project.colors != ColorMode::ByDiff {
            return;
        }
        let Some((pair, c)) = self.current_change() else {
            return;
        };
        let (Some(m), (Some(a), Some(b))) = (c.motion, pair.geometry_of(&self.project.scene, c))
        else {
            return;
        };
        let center = |i: usize| {
            let (lo, hi) = self.project.scene.geometry.elements[i].bounds;
            (Vec3::from(lo) + Vec3::from(hi)) / 2.0
        };
        let (Some(p), Some(q)) = (
            to_screen(&self.project.camera, center(a)),
            to_screen(&self.project.camera, center(b)),
        ) else {
            return;
        };
        let color = theme::rgba(Kind::Moved.color());
        if p.distance(q) > 4.0 {
            painter.line_segment([p, q], Stroke::new(4.0, Color32::from_black_alpha(150)));
            painter.arrow(p, q - p, Stroke::new(2.0, color));
        }
        let galley = painter.layout_no_wrap(
            motion_text(m),
            egui::FontId::proportional(12.0),
            Color32::WHITE,
        );
        let pad = Vec2::new(7.0, 3.0);
        let pill = Rect::from_center_size(q + vec2(0.0, -22.0), galley.size() + pad * 2.0);
        painter.rect_filled(
            pill,
            CornerRadius::same(4),
            Color32::from_rgba_unmultiplied(24, 24, 30, 230),
        );
        painter.galley(pill.min + pad, galley, Color32::WHITE);
    }

    // ----------------------------------------------------------------- focus

    fn current_change(&self) -> Option<(Compare, &Change)> {
        let d = self.project.diff.as_ref()?;
        Some((self.project.compare?, d.changes.get(self.diff.current?)?))
    }

    pub(super) fn focus_change(&mut self, i: usize) {
        self.diff.current = Some(i);
        let Some((pair, c)) = self.current_change() else {
            return;
        };
        let key = match (c.new, c.old) {
            (Some(id), _) => ElemKey {
                model: pair.new,
                id,
            },
            (None, Some(id)) => ElemKey {
                model: pair.old,
                id,
            },
            (None, None) => return,
        };
        let (a, b) = pair.geometry_of(&self.project.scene, c);
        let geometric = c.motion.is_some() || c.reshape.is_some();
        // What to frame: the element and, if it changed in 3D, how it was.
        let frame: Vec<usize> = b
            .into_iter()
            .chain(a.filter(|_| geometric || b.is_none()))
            .collect();
        let target: Vec<usize> = match self.diff.shown {
            Shown::Old => a.into_iter().collect(),
            _ => b.or(a).into_iter().collect(),
        };
        if self.project.colors != ColorMode::ByDiff {
            self.set_color_mode(ColorMode::ByDiff);
        }
        self.refresh_comparison_view();
        self.show_models_of(&frame);
        if frame.is_empty() {
            // Storey, building…: there is nothing to highlight in 3D.
            if self.changes_isolated() {
                self.show_all_changes();
            }
        } else {
            // In X-Ray: an element inside others would not show.
            self.project.view.focus_indices(frame.iter().copied());
            self.diff.isolated = true;
            self.diff.one = true;
        }
        self.project.view.select(Some(key), target);
        self.info = self.info_of(Some(key));
        if let Some((lo, hi)) = bounds_of(&self.project.scene.geometry, frame) {
            // With some margin, so that the surroundings can be seen.
            let half = ((hi - lo) * 0.9).max(Vec3::splat(1.0));
            let mid = (lo + hi) / 2.0;
            self.project.camera.fit(mid - half, mid + half);
        }
    }

    /// Elements of the focused change, which show its color instead of the
    /// selection orange.
    pub(super) fn diff_focus(&self) -> Vec<usize> {
        if self.project.colors != ColorMode::ByDiff || !self.changes_isolated() {
            return Vec::new();
        }
        self.current_change()
            .map(|(pair, c)| pair.geometry_of(&self.project.scene, c))
            .map_or(Vec::new(), |(a, b)| a.into_iter().chain(b).collect())
    }

    /// Previous or next change in the list.
    fn step_change(&mut self, forward: bool) {
        let listed = self.diff.listed(&self.project);
        let Some(d) = self.project.diff.as_ref().filter(|_| !listed.is_empty()) else {
            return;
        };
        let at = self
            .diff
            .current
            .and_then(|c| listed.iter().position(|&i| i == c));
        let n = listed.len();
        let next = match (at, forward) {
            (Some(k), true) => (k + 1) % n,
            (Some(k), false) => (k + n - 1) % n,
            (None, true) => 0,
            (None, false) => n - 1,
        };
        let title = self.diff.group_of(d, listed[next]);
        if self.diff.closed.remove(&title) {
            self.diff.rebuild_lines(&self.project);
        }
        self.diff.scroll_to_current = true;
        self.go_to(Place::Change(listed[next]));
    }

    /// Isolates in X-Ray the changes in the list.
    pub(super) fn isolate_changes(&mut self) {
        let Some(pair) = self.project.compare else {
            return;
        };
        self.set_color_mode(ColorMode::ByDiff);
        let mut all = Vec::new();
        if let Some(d) = &self.project.diff {
            for i in self.diff.listed(&self.project) {
                let (a, b) = pair.geometry_of(&self.project.scene, &d.changes[i]);
                all.extend(a.into_iter().chain(b));
            }
        }
        if all.is_empty() {
            self.diff.notice = t!("compare-no-geometry").into();
            return;
        }
        self.isolate_elements(&all);
        self.project.view.focus = self.project.view.isolated.is_some();
        self.diff.isolated = true;
        self.diff.one = false;
        self.fit_all();
    }

    /// The isolation in effect came from here ("Show all" may have undone it).
    fn changes_isolated(&self) -> bool {
        self.diff.isolated && self.project.view.isolated.is_some()
    }

    fn show_all_changes(&mut self) {
        self.diff.isolated = false;
        self.run(ViewChange::ShowAll);
    }

    /// Click outside or Esc with a change in focus: undoes its isolation. The
    /// one of the changes in the list was requested by a button and stays.
    pub(super) fn leave_change_focus(&mut self) {
        if self.diff.one && self.changes_isolated() {
            self.project.view.leave_focus();
            self.diff.isolated = false;
        }
        self.diff.one = false;
    }

    // ---------------------------------------------------------------- panel

    pub(super) fn revisions_tab(&mut self, ui: &mut Ui) {
        if self.project.scene.is_empty() {
            empty_state(ui, icon::GIT_DIFF, t!("compare-no-model"));
            return;
        }
        if let Some(l) = self.loading.iter().find(|l| l.compare_with.is_some()) {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.add(
                    egui::Label::new(t!("compare-reading", name = file_name(&l.path))).truncate(),
                );
            });
            return;
        }
        if self.project.compare.is_none() {
            self.revision_picker(ui);
            return;
        }
        self.comparison_header(ui);
        if self.project.diff.is_none() {
            return;
        }
        self.comparison_notices(ui);
        self.comparison_filters(ui);
        ui.separator();
        // Detail at the bottom, with adjustable height; the list gets the rest.
        if self.current_change().is_some() {
            egui::Panel::bottom("diff_detail")
                .resizable(true)
                .default_size(230.0)
                .size_range(90.0..=(ui.available_height() - 90.0).max(91.0))
                .show(ui, |ui| self.change_detail(ui));
        }
        self.change_list(ui);
    }

    /// Choice of the two sides.
    fn revision_picker(&mut self, ui: &mut Ui) {
        let models: Vec<(ModelId, String)> = self
            .project
            .scene
            .models
            .iter()
            .map(|m| (m.id, m.name.clone()))
            .collect();
        let known = |id: Option<ModelId>| id.filter(|i| models.iter().any(|(m, _)| m == i));
        let new = known(self.diff.pick_new)
            .or_else(|| known(self.project.view.primary.map(|k| k.model)))
            .unwrap_or(models[0].0);
        let mut picked_new = new;
        let mut old = known(self.diff.pick_old).filter(|&o| o != new);
        if models.len() == 2 {
            old = models.iter().map(|m| m.0).find(|&m| m != new);
        }
        let combo = |ui: &mut Ui,
                     salt: &str,
                     text: &str,
                     list: &mut dyn Iterator<Item = &(ModelId, String)>,
                     pick: &mut dyn FnMut(&mut Ui, ModelId, &str)| {
            egui::ComboBox::from_id_salt(salt)
                .width(ui.available_width() - 8.0)
                .truncate()
                .selected_text(text)
                .show_ui(ui, |ui| {
                    for (id, name) in list {
                        pick(ui, *id, name);
                    }
                });
        };
        let name = |id: ModelId| {
            models
                .iter()
                .find(|(m, _)| *m == id)
                .map_or("", |(_, n)| n.as_str())
        };
        ui.label(RichText::new(t!("compare-newer")).color(theme::text_dim()));
        combo(
            ui,
            "diff_new",
            name(new),
            &mut models.iter(),
            &mut |ui, id, n| {
                ui.selectable_value(&mut picked_new, id, n);
            },
        );
        ui.add_space(6.0);
        ui.label(RichText::new(t!("compare-older")).color(theme::text_dim()));
        let mut choose_file = false;
        if models.len() > 1 {
            combo(
                ui,
                "diff_old",
                old.map_or(t!("compare-choose"), name),
                &mut models.iter().filter(|(id, _)| *id != new),
                &mut |ui, id, n| {
                    ui.selectable_value(&mut old, Some(id), n);
                },
            );
        }
        ui.horizontal(|ui| {
            if models.len() > 1
                && ui
                    .add_enabled(
                        old.is_some(),
                        egui::Button::new(
                            RichText::new(format!("{}  {}", icon::GIT_DIFF, t!("compare-button")))
                                .strong(),
                        ),
                    )
                    .clicked()
                && let Some(old) = old
            {
                self.compare_open(old, new);
            }
            choose_file = ui
                .button(format!(
                    "{}  {}",
                    icon::FOLDER_OPEN,
                    t!("compare-choose-file")
                ))
                .on_hover_text(t!("compare-choose-file-tip"))
                .clicked();
        });
        ui.add_space(8.0);
        ui.add(
            egui::Label::new(
                RichText::new(t!("compare-about"))
                    .small()
                    .color(theme::text_dim()),
            )
            .wrap(),
        );
        self.diff.pick_new = Some(picked_new);
        self.diff.pick_old = old;
        if choose_file {
            let ctx = ui.ctx().clone();
            self.pick_previous_file(new, &ctx);
        }
    }

    /// What is being compared, and what to do with the comparison.
    fn comparison_header(&mut self, ui: &mut Ui) {
        let Some(pair) = self.project.compare else {
            return;
        };
        let name = |id| self.project.scene.model(id).map_or("", |m| m.name.as_str());
        let (old, new) = (name(pair.old).to_owned(), name(pair.new).to_owned());
        let (mut end, mut swap, mut export) = (false, false, None);
        let has = self.project.diff.is_some();
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                end = icon_button(ui, icon::X, t!("compare-end"));
                swap = icon_button(ui, icon::ARROWS_DOWN_UP, t!("compare-swap"));
                if has {
                    let r = ui
                        .add(egui::Button::new(icon::EXPORT).frame(false))
                        .on_hover_text(t!("compare-export-tip"));
                    egui::Popup::menu(&r).show(|ui| {
                        if ui.button("Excel (.xlsx)…").clicked() {
                            export = Some(true);
                        }
                        if ui.button("CSV…").clicked() {
                            export = Some(false);
                        }
                    });
                    if self.changes_isolated() {
                        if icon_button(ui, icon::EYE, t!("show-all")) {
                            self.show_all_changes();
                        }
                    } else if icon_button(ui, icon::CUBE_FOCUS, t!("compare-isolate-tip")) {
                        self.isolate_changes();
                    }
                }
                ui.with_layout(Layout::top_down(Align::Min), |ui| {
                    ui.add(egui::Label::new(RichText::new(&new).strong()).truncate())
                        .on_hover_text(t!("compare-new-name", new = new));
                    ui.add(
                        egui::Label::new(
                            RichText::new(t!("compare-against", old = old))
                                .small()
                                .color(theme::text_dim()),
                        )
                        .truncate(),
                    )
                    .on_hover_text(t!("compare-old-name", old = old));
                });
            });
        });
        if let Some(j) = &self.diff.job {
            let total = j.progress.total.load(Ordering::Relaxed);
            let done = j.progress.done.load(Ordering::Relaxed);
            ui.add(
                egui::ProgressBar::new(done as f32 / total.max(1) as f32)
                    .desired_height(14.0)
                    .text(RichText::new(t!("compare-running")).small()),
            );
        }
        if end {
            self.end_comparison();
        } else if swap {
            self.compare_open(pair.new, pair.old);
        } else if let Some(xlsx) = export {
            self.export_changes(xlsx);
        }
    }

    /// Warnings about the pair of files.
    fn comparison_notices(&mut self, ui: &mut Ui) {
        let (Some(d), Some(pair)) = (&self.project.diff, self.project.compare) else {
            return;
        };
        let warn = |ui: &mut Ui, text: String| {
            ui.add(egui::Label::new(RichText::new(text).small().color(theme::warn())).wrap());
        };
        let mut align = None;
        if let Some(s) = d.shift {
            let offset = display::point(s, 3, "; ");
            warn(
                ui,
                format!(
                    "{}  {}",
                    icon::WARNING,
                    t!("compare-shifted", offset = offset)
                ),
            );
            if ui
                .small_button(t!("compare-align"))
                .on_hover_text(t!("compare-align-tip"))
                .clicked()
            {
                align = Some(DVec3::from(s));
            }
        }
        if !d.reidentified.is_empty() {
            warn(
                ui,
                format!(
                    "{}  {}",
                    icon::WARNING,
                    t!("compare-reidentified", n = d.reidentified.len())
                ),
            );
        }
        if d.repeated_guids != (0, 0) {
            let (a, b) = d.repeated_guids;
            warn(
                ui,
                format!(
                    "{}  {}",
                    icon::WARNING,
                    t!("compare-repeated", a = a, b = b)
                ),
            );
        }
        if !self.diff.notice.is_empty() {
            ui.label(
                RichText::new(&self.diff.notice)
                    .small()
                    .color(theme::text_dim()),
            );
        }
        if let Some(s) = align
            && let Some(m) = self.project.scene.model(pair.old)
        {
            let mut adjust = m.adjust;
            adjust.offset += s;
            self.adjust_model(pair.old, adjust);
        }
    }

    fn comparison_filters(&mut self, ui: &mut Ui) {
        let mut counts: BTreeMap<Kind, usize> = BTreeMap::new();
        for k in self.diff.kinds.iter().flatten() {
            *counts.entry(*k).or_default() += 1;
        }
        let mut changed = false;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            for k in Kind::ALL {
                let n = counts.get(&k).copied().unwrap_or(0);
                let mut on = self.diff.on(k);
                let text = RichText::new(format!("{} ({n})", k.short()))
                    .small()
                    .color(theme::legible(theme::rgba(k.color())));
                if ui
                    .toggle_value(&mut on, text)
                    .on_hover_text(k.label())
                    .changed()
                {
                    if on {
                        self.diff.off.remove(&k);
                    } else {
                        self.diff.off.insert(k);
                    }
                    changed = true;
                }
            }
        });
        if let Some(d) = &self.project.diff {
            // What only changed in ignored information counts as equal.
            let same = d.unchanged + d.changes.len() - self.diff.change_count();
            ui.label(
                RichText::new(t!(
                    "compare-same-count",
                    same = same,
                    ms = self.diff.last_ms
                ))
                .small()
                .color(theme::text_dim()),
            );
        }
        let mut refilter = false;
        ui.horizontal(|ui| {
            let before = (self.diff.shown, self.diff.grouping);
            for (s, text, tip) in [
                (
                    Shown::New,
                    t!("compare-show-new"),
                    t!("compare-show-new-tip"),
                ),
                (
                    Shown::Both,
                    t!("compare-show-both"),
                    t!("compare-show-both-tip"),
                ),
                (
                    Shown::Old,
                    t!("compare-show-old"),
                    t!("compare-show-old-tip"),
                ),
            ] {
                ui.selectable_value(&mut self.diff.shown, s, text)
                    .on_hover_text(tip);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                self.comparison_options(ui, &mut changed);
                egui::ComboBox::from_id_salt("diff_group")
                    .width(88.0)
                    .selected_text(self.diff.grouping.label())
                    .show_ui(ui, |ui| {
                        for g in [Grouping::Kind, Grouping::Container, Grouping::Class] {
                            ui.selectable_value(&mut self.diff.grouping, g, g.label());
                        }
                    })
                    .response
                    .on_hover_text(t!("compare-group-tip"));
            });
            changed |= before.0 != self.diff.shown;
            refilter |= before.1 != self.diff.grouping;
        });
        refilter |= ui
            .add(
                egui::TextEdit::singleline(&mut self.diff.query)
                    .hint_text(format!(
                        "{}  {}",
                        icon::MAGNIFYING_GLASS,
                        t!("compare-search")
                    ))
                    .desired_width(f32::INFINITY),
            )
            .changed();
        if changed || refilter {
            self.diff.notice.clear();
            self.diff.classify(&self.project);
        }
        if changed {
            self.refresh_comparison_view();
        }
    }

    /// Tolerance and ignored information.
    fn comparison_options(&mut self, ui: &mut Ui, changed: &mut bool) {
        let n = self.project.ignored.len();
        let text = if n > 0 {
            RichText::new(format!("{} {n}", icon::SLIDERS_HORIZONTAL)).color(theme::accent_text())
        } else {
            RichText::new(icon::SLIDERS_HORIZONTAL)
        };
        let r = ui.button(text).on_hover_text(t!("compare-options-tip"));
        egui::Popup::menu(&r)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| {
                ui.set_min_width(260.0);
                ui.horizontal(|ui| {
                    ui.label(t!("compare-tolerance"));
                    ui.add(
                        length_drag(&mut self.project.tolerance_mm, "mm")
                            .range(TOLERANCE_MM)
                            .speed(0.1)
                            .max_decimals(1),
                    )
                    .on_hover_text(t!("compare-tolerance-tip"));
                });
                ui.separator();
                if self.project.ignored.is_empty() {
                    ui.label(
                        RichText::new(t!("compare-ignore-hint"))
                            .small()
                            .color(theme::text_dim()),
                    );
                    return;
                }
                ui.label(RichText::new(t!("compare-ignored")).strong());
                let mut back = None;
                for (set, name) in &self.project.ignored {
                    ui.horizontal(|ui| {
                        if icon_button(ui, icon::X, t!("compare-restore")) {
                            back = Some((set.clone(), name.clone()));
                        }
                        ui.label(if name.is_empty() {
                            t!("compare-whole-set", set = named(set))
                        } else {
                            format!("{} · {}", named(set), named(name))
                        });
                    });
                }
                if let Some(k) = back {
                    let before = self.project.ignored.clone();
                    self.project.ignored.remove(&k);
                    self.project.steps.record(
                        t!("compare-restore-step"),
                        vec![undo::Change::Ignored(before)],
                    );
                    *changed = true;
                }
            });
    }

    fn change_list(&mut self, ui: &mut Ui) {
        let Some(d) = &self.project.diff else {
            return;
        };
        if self.diff.lines.is_empty() {
            empty_state(
                ui,
                icon::CHECK_CIRCLE,
                if self.diff.change_count() == 0 {
                    t!("compare-equal")
                } else {
                    t!("compare-none-shown")
                },
            );
            return;
        }
        let (mut focus, mut toggle) = (None, None);
        let mut area = egui::ScrollArea::vertical()
            .id_salt("diff_list")
            .auto_shrink([false, false]);
        if std::mem::take(&mut self.diff.scroll_to_current)
            && let Some(at) = self
                .diff
                .lines
                .iter()
                .position(|l| matches!(l, Line::Change(i) if Some(*i) == self.diff.current))
        {
            let step = ROW_H + ui.spacing().item_spacing.y;
            let middle = ui.available_height() / 2.0;
            area = area.vertical_scroll_offset((at as f32 * step - middle).max(0.0));
        }
        area.show_rows(ui, ROW_H, self.diff.lines.len(), |ui, range| {
            for line in &self.diff.lines[range] {
                let (rect, resp) =
                    ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::click());
                resp.widget_info(|| match line {
                    Line::Group { title, .. } => {
                        egui::WidgetInfo::labeled(egui::Role::Button, true, title)
                    }
                    Line::Change(i) => egui::WidgetInfo::selected(
                        egui::Role::Button,
                        true,
                        self.diff.current == Some(*i),
                        title_of(&d.changes[*i]),
                    ),
                });
                let mut row = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(rect.shrink2(vec2(4.0, 0.0)))
                        .layout(Layout::right_to_left(Align::Center)),
                );
                let ui = &mut row;
                ui.style_mut().interaction.selectable_labels = false;
                match line {
                    Line::Group { title, count } => {
                        if resp.clicked() {
                            toggle = Some(title.clone());
                        }
                        let caret = if self.diff.closed.contains(title) {
                            icon::CARET_RIGHT
                        } else {
                            icon::CARET_DOWN
                        };
                        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                            let text = RichText::new(format!("{caret}  {title} ({count})"));
                            ui.add(egui::Label::new(text.strong()).truncate());
                        });
                    }
                    Line::Change(i) => {
                        let c = &d.changes[*i];
                        let kinds = &self.diff.kinds[*i];
                        let fill = if self.diff.current == Some(*i) {
                            theme::accent().gamma_multiply(0.3)
                        } else if resp.hovered() {
                            theme::bg_hover().gamma_multiply(0.5)
                        } else {
                            Color32::TRANSPARENT
                        };
                        ui.painter()
                            .rect_filled(rect, CornerRadius::same(theme::RADIUS), fill);
                        ui.label(
                            RichText::new(summary(c, kinds, &self.project.ignored))
                                .small()
                                .color(theme::text_dim()),
                        );
                        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = 3.0;
                            for k in kinds {
                                let (r, _) = ui.allocate_exact_size(vec2(8.0, 8.0), Sense::hover());
                                ui.painter()
                                    .circle_filled(r.center(), 4.0, theme::rgba(k.color()));
                            }
                            ui.add_space(3.0);
                            ui.add(egui::Label::new(title_of(c)).truncate());
                        });
                        if resp.clicked() {
                            focus = Some(*i);
                        }
                        resp.on_hover_text(format!(
                            "{}\n{} · {}\n{}",
                            title_of(c),
                            c.class,
                            c.container,
                            kinds
                                .iter()
                                .map(|k| k.label())
                                .collect::<Vec<_>>()
                                .join(", ")
                        ));
                    }
                }
            }
        });
        if let Some(t) = toggle {
            if !self.diff.closed.remove(&t) {
                self.diff.closed.insert(t);
            }
            self.diff.rebuild_lines(&self.project);
        }
        if let Some(i) = focus {
            self.go_to(Place::Change(i));
        }
    }

    /// Focused change: what it was → what it is.
    fn change_detail(&mut self, ui: &mut Ui) {
        let (mut step, mut issue) = (None, false);
        let mut ignore: Option<(String, String)> = None;
        let listed = self.diff.listed(&self.project);
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if icon_button(ui, icon::CARET_LEFT, t!("compare-previous")) {
                step = Some(false);
            }
            let at = self
                .diff
                .current
                .and_then(|c| listed.iter().position(|&i| i == c));
            ui.label(
                RichText::new(match at {
                    Some(k) => t!("n-of", n = k + 1, total = listed.len()),
                    None => t!("none-of", total = listed.len()),
                })
                .small(),
            );
            if icon_button(ui, icon::CARET_RIGHT, t!("compare-next")) {
                step = Some(true);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                issue = ui
                    .small_button(format!("{}  {}", icon::FLAG, t!("ribbon-new-issue")))
                    .on_hover_text(t!("compare-issue-tip"))
                    .clicked();
            });
        });
        if let Some((_, c)) = self.current_change() {
            egui::ScrollArea::vertical()
                .id_salt("diff_detail_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.add(egui::Label::new(RichText::new(title_of(c)).strong()).truncate());
                    ui.add(
                        egui::Label::new(
                            RichText::new(format!("{} · {}", c.class, c.container))
                                .small()
                                .color(theme::text_dim()),
                        )
                        .truncate(),
                    );
                    change_body(ui, c, &self.project.ignored, Some(&mut ignore));
                });
        }
        if let Some(k) = ignore {
            let before = self.project.ignored.clone();
            self.project.ignored.insert(k);
            self.project.steps.record(
                t!("compare-ignore-step"),
                vec![undo::Change::Ignored(before)],
            );
            self.diff.classify(&self.project);
            self.refresh_comparison_view();
        }
        if let Some(forward) = step {
            self.step_change(forward);
        }
        if issue {
            self.new_manual_issue();
        }
    }

    /// "Revision" section of the properties panel.
    pub(super) fn properties_diff_section(&mut self, ui: &mut Ui, key: ElemKey) {
        let (Some(pair), Some(d)) = (self.project.compare, &self.project.diff) else {
            return;
        };
        let found = d.changes.iter().position(|c| {
            (key.model == pair.new && c.new == Some(key.id))
                || (key.model == pair.old && c.old == Some(key.id))
        });
        let Some(i) = found.filter(|&i| !self.diff.kinds[i].is_empty()) else {
            return;
        };
        let (c, kinds) = (&d.changes[i], &self.diff.kinds[i]);
        let labels: Vec<&str> = kinds.iter().map(|k| k.label()).collect();
        let header = RichText::new(format!(
            "{}  {}",
            icon::GIT_DIFF,
            t!("compare-of-element", kinds = labels.join(", "))
        ))
        .color(theme::legible(theme::rgba(kinds[0].color())))
        .strong();
        egui::CollapsingHeader::new(header)
            .id_salt(("props_diff", key.model, key.id))
            .default_open(true)
            .show(ui, |ui| change_body(ui, c, &self.project.ignored, None));
    }

    // ------------------------------------------------------------ export

    fn export_changes(&mut self, xlsx: bool) {
        let Some(d) = &self.project.diff else {
            return;
        };
        let listed = self.diff.listed(&self.project);
        let stem = self
            .project
            .compare
            .and_then(|p| self.project.scene.model(p.new))
            .and_then(|m| m.path.file_stem())
            .map_or(t!("compare-file-model").into(), |s| {
                s.to_string_lossy().into_owned()
            });
        let done = self.save_sheet(
            xlsx,
            t!("compare-export"),
            |ext| t!("compare-file", stem = stem, ext = ext),
            || changes_sheet(d, &listed, &self.project.ignored),
        );
        match done {
            None => {}
            Some(Ok(path)) => {
                self.diff.notice = t!(
                    "compare-exported",
                    n = listed.len(),
                    file = file_name(&path)
                );
            }
            Some(Err(e)) => self.error = Some(t!("compare-export-failed", e = e)),
        }
    }
}

// ------------------------------------------------------------------- texts

/// Details of a change. With `ignore`, each piece of information has a button
/// to ignore it.
fn change_body(
    ui: &mut Ui,
    c: &Change,
    ignored: &Ignored,
    mut ignore: Option<&mut Option<(String, String)>>,
) {
    let line = |ui: &mut Ui, k: Kind, text: String| {
        let text = RichText::new(text).color(theme::legible(theme::rgba(k.color())));
        ui.add(egui::Label::new(text).wrap());
    };
    if c.is_added() {
        line(ui, Kind::Added, t!("compare-only-new").into());
    } else if c.is_removed() {
        line(ui, Kind::Removed, t!("compare-only-old").into());
    }
    if let Some(m) = c.motion {
        line(
            ui,
            Kind::Moved,
            t!("compare-moved-by", motion = motion_text(m)),
        );
        let [x, y, z] = m.offset.map(display::metres);
        ui.label(
            RichText::new(format!("ΔX {x} · ΔY {y} · ΔZ {z}"))
                .small()
                .color(theme::text_dim()),
        );
    }
    if let Some(r) = c.reshape {
        line(ui, Kind::Reshaped, t!("compare-reshaped").into());
        let size = |s: Option<[f32; 3]>| {
            s.map_or(t!("compare-without-geometry").to_owned(), |s| {
                display::point(s.map(f64::from), 3, " × ")
            })
        };
        let volume = |v: f64| display::measure(display::Kind::Volume, v, "m³", 4);
        before_after(
            ui,
            t!("compare-box"),
            Some(&size(r.old_size)),
            Some(&size(r.new_size)),
        );
        let pct = percent(r.old_volume, r.new_volume)
            .map(|p| format!("  ({p})"))
            .unwrap_or_default();
        before_after(
            ui,
            t!("compare-volume"),
            Some(&volume(r.old_volume)),
            Some(&format!("{}{pct}", volume(r.new_volume))),
        );
    }
    let mut set = None;
    for p in counted(c, ignored) {
        if set != Some(&p.set) {
            set = Some(&p.set);
            ui.add_space(3.0);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(named(&p.set))
                        .strong()
                        .color(theme::legible(theme::rgba(Kind::Info.color()))),
                );
                if let Some(out) = &mut ignore
                    && icon_button(ui, icon::EYE_SLASH, t!("compare-ignore-set"))
                {
                    **out = Some((p.set.clone(), String::new()));
                }
            });
        }
        ui.horizontal_top(|ui| {
            if let Some(out) = &mut ignore
                && icon_button(ui, icon::EYE_SLASH, t!("compare-ignore-one"))
            {
                **out = Some((p.set.clone(), p.name.clone()));
            }
            let (old, new) = p.sides();
            ui.vertical(|ui| before_after(ui, named(&p.name), old.as_deref(), new.as_deref()));
        });
    }
}

fn before_after(ui: &mut Ui, name: &str, old: Option<&str>, new: Option<&str>) {
    let show = |v: Option<&str>| match v {
        None => "—".to_owned(),
        Some("") => t!("empty-value").to_owned(),
        Some(v) => v.to_owned(),
    };
    let mut text = egui::text::LayoutJob::default();
    let font = egui::FontId::proportional(12.0);
    let mut add = |t: &str, color| {
        text.append(t, 0.0, egui::TextFormat::simple(font.clone(), color));
    };
    add(&format!("{name}: "), theme::text_dim());
    add(
        &show(old),
        theme::legible(theme::rgba(Kind::Removed.color())),
    );
    add(&format!(" {} ", icon::ARROW_RIGHT), theme::text_dim());
    add(&show(new), theme::legible(theme::rgba(Kind::Added.color())));
    ui.add(egui::Label::new(text).wrap());
}

#[cfg(test)]
#[path = "diff_ui_tests.rs"]
mod tests;
