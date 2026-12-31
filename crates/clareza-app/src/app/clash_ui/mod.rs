//! 3D clash detection (Hard and Soft) in the viewer: test matrix between
//! disciplines/models/systems/classes, exclusion rules, grouping (storey,
//! element or proximity), lifecycle across runs (new, active, resolved,
//! approved), X-Ray isolation and 3D marker over the viewport.

mod list;
mod matrix;
mod remove;

use clareza_core::project::Project;
use clareza_i18n::t;
use std::collections::HashSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use clareza_clash::{
    ClashElement, ClashKey, ClashKind, ClashRecord, ClashStatus, ClashTest, DUPLICATES_TEST_ID,
    DetectedClash, GroupBy, duplicates_test, participating_elements, rebase_records,
    rebind_element_indices, reconcile_round_at, run_tests_cancellable,
};
use clareza_core::actions::{self, Place};
use clareza_core::project::prepare_tests;
use clareza_core::undo::{self, Touched};
use clareza_geometry::ElementMesh;
use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, RichText, Stroke, Ui, Vec2};
use egui_phosphor::regular as icon;
use glam::Vec3;

use self::matrix::NewTestDraft;
use super::ClarezaApp;
use super::background::{Job, Poll};
use crate::camera::OrbitCamera;
use crate::clashes;
use crate::colorize::ColorMode;
use crate::dock::Pane;
use crate::scene::{Discipline, ElemKey};
use crate::theme;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
enum TestFilter {
    /// Only clashes from tests enabled in the matrix (or all, if the matrix is
    /// empty).
    #[default]
    EnabledOnly,
    /// All recorded clashes, including those from disabled tests.
    All,
    /// Only one specific test (`test_id`).
    Only(String),
}

pub(super) struct ClashState {
    pub last_ms: u128,
    pub dirty: bool,
    pub active_clash: Option<u32>,
    /// What can be selected without leaving the active clash.
    focus_items: HashSet<usize>,
    /// Colors from before focusing a clash turned on the clash colors.
    colors_before: Option<ColorMode>,
    pub group_by: GroupBy,
    pub proximity_radius_m: f32,
    pub show_new: bool,
    pub show_active: bool,
    pub show_resolved: bool,
    pub show_approved: bool,
    test_filter: TestFilter,
    pub query: String,
    pub matrix_initialized: bool,
    show_matrix: bool,
    show_new_form: bool,
    draft: NewTestDraft,
    /// Run executing on a separate thread (the interface keeps responding).
    running: Option<RunningRound>,
    /// Changes on every change to the scene; a run started before it is
    /// discarded.
    scene_gen: u64,
    /// Records removed by the user while the run was going: they must not come
    /// back when the result arrives.
    removed_during_round: Vec<RemovedMark>,
    /// Disciplines of the models at the last observation: changing the
    /// discipline changes the result of the tests (filters and exclusions), so
    /// the results become stale.
    pub disc_snapshot: Option<Vec<(u32, Discipline)>>,
    /// Scene (`scene_gen`) and tolerance of the last duplicate check: the
    /// ribbon button only repeats the check if something changed.
    duplicates_ran: Option<(u64, ClashKind)>,
    /// Scene and tests of the last complete run.
    full_round: Option<(u64, Vec<ClashTest>)>,
    /// So far only the duplicate check has run, not the matrix.
    only_partial_rounds: bool,
    /// Marked in the list to create issues.
    marked: HashSet<u32>,
    /// Duplicates that the person is about to remove.
    removal: Option<remove::Removal>,
}

/// Removal made by the user during a background run.
enum RemovedMark {
    Record(ClashKey),
    Test(String),
}

/// Detection run in progress.
struct RunningRound {
    job: Job<Vec<DetectedClash>>,
    /// Set when the run is discarded: the thread stops using CPU.
    cancel: Arc<AtomicBool>,
    /// Scene origin (m) that the detected points refer to.
    origin: [f64; 3],
    elements: Vec<ClashElement>,
    tests: Vec<ClashTest>,
    /// Only part of the matrix was tested (duplicate check).
    partial: bool,
    scene_gen: u64,
    started: Instant,
}

impl Drop for RunningRound {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

impl Default for ClashState {
    fn default() -> Self {
        Self {
            last_ms: 0,
            dirty: false,
            active_clash: None,
            focus_items: HashSet::new(),
            colors_before: None,
            group_by: GroupBy::Storey,
            proximity_radius_m: 2.0,
            show_new: true,
            show_active: true,
            show_resolved: false,
            show_approved: false,
            test_filter: TestFilter::EnabledOnly,
            query: String::new(),
            matrix_initialized: false,
            show_matrix: true,
            show_new_form: false,
            draft: NewTestDraft::default(),
            running: None,
            scene_gen: 0,
            removed_during_round: Vec::new(),
            disc_snapshot: None,
            duplicates_ran: None,
            full_round: None,
            only_partial_rounds: false,
            marked: HashSet::new(),
            removal: None,
        }
    }
}

impl ClashState {
    pub fn clear(&mut self) {
        self.matrix_initialized = false;
        self.clear_results();
    }

    /// Clears the results and restarts the run count, keeping the configured
    /// matrix.
    pub fn clear_results(&mut self) {
        self.running = None;
        self.last_ms = 0;
        self.dirty = false;
        self.active_clash = None;
        self.duplicates_ran = None;
        self.full_round = None;
        self.only_partial_rounds = false;
        self.marked.clear();
        self.test_filter = TestFilter::EnabledOnly;
        self.query.clear();
        self.show_matrix = true;
        self.show_new_form = false;
    }

    /// Scene that the results correspond to, if they are still valid.
    pub fn results_scene(&self) -> Option<u64> {
        (!self.dirty).then_some(self.scene_gen)
    }

    /// Is a run being computed in the background?
    pub fn is_running(&self) -> bool {
        self.running.is_some()
    }

    pub fn mark_dirty(&mut self, p: &Project) {
        self.scene_gen = self.scene_gen.wrapping_add(1);
        if p.clash_round > 0 || !p.clashes.is_empty() || self.running.is_some() {
            self.dirty = true;
        }
    }

    /// Checks whether a record passes the current test filter (enabled / all /
    /// single test).
    pub fn matches_test_filter(&self, tests: &[ClashTest], rec: &ClashRecord) -> bool {
        match &self.test_filter {
            TestFilter::All => true,
            TestFilter::Only(id) => &rec.test_id == id,
            TestFilter::EnabledOnly => {
                if tests.is_empty() {
                    true
                } else {
                    tests.iter().any(|t| t.enabled && t.id == rec.test_id)
                }
            }
        }
    }

    pub fn open_count(&self, p: &Project) -> usize {
        p.clashes
            .iter()
            .filter(|r| {
                self.matches_test_filter(&p.tests, r)
                    && matches!(r.status, ClashStatus::New | ClashStatus::Active)
            })
            .count()
    }

    pub fn status_counts(&self, p: &Project) -> (usize, usize, usize, usize) {
        let (mut n, mut a, mut r, mut ap) = (0, 0, 0, 0);
        for rec in &p.clashes {
            if !self.matches_test_filter(&p.tests, rec) {
                continue;
            }
            match rec.status {
                ClashStatus::New => n += 1,
                ClashStatus::Active => a += 1,
                ClashStatus::Resolved => r += 1,
                ClashStatus::Approved => ap += 1,
            }
        }
        (n, a, r, ap)
    }
}

/// "Clash" or "Duplicate", for titles.
fn record_noun(rec: &ClashRecord) -> &'static str {
    match rec.kind {
        ClashKind::Duplicate { .. } => t!("clash-duplicate"),
        _ => t!("clash-clash"),
    }
}

/// Row of one of the elements in the list. Between different models it also
/// shows the file: copies usually have the same name on both sides.
fn side_label(rec: &ClashRecord, side_a: bool) -> String {
    let (letter, label, model) = if side_a {
        ("A", &rec.label_a, &rec.model_a)
    } else {
        ("B", &rec.label_b, &rec.model_b)
    };
    if rec.model_a == rec.model_b {
        format!("{letter}: {label}")
    } else {
        format!("{letter}: {label} · {model}")
    }
}

fn status_color(status: ClashStatus) -> Color32 {
    match status {
        ClashStatus::New => Color32::from_rgb(235, 82, 76),
        ClashStatus::Active => Color32::from_rgb(240, 162, 56),
        ClashStatus::Resolved => Color32::from_rgb(82, 196, 114),
        ClashStatus::Approved => Color32::from_rgb(92, 168, 240),
    }
}

fn status_glyph(status: ClashStatus) -> &'static str {
    match status {
        ClashStatus::New => icon::WARNING_CIRCLE,
        ClashStatus::Active => icon::WARNING,
        ClashStatus::Resolved => icon::CHECK_CIRCLE,
        ClashStatus::Approved => icon::SEAL_CHECK,
    }
}

impl ClarezaApp {
    /// Model names in the clashes.
    pub(super) fn clash_model_names(&self) -> Vec<String> {
        clashes::model_names(&self.project.scene)
    }

    /// Current disciplines of the open models.
    fn clash_discipline_snapshot(&self) -> Vec<(u32, Discipline)> {
        self.project
            .scene
            .models
            .iter()
            .map(|m| (m.id, m.discipline))
            .collect()
    }

    /// Generates the suggested matrix from the open models/disciplines.
    pub(super) fn generate_suggested_clash_matrix(&mut self) {
        let hard = self.prefs.checks.hard();
        let tests = clashes::suggested_again(&self.project.scene, hard, &self.project.tests);
        if !tests.is_empty() {
            self.project.tests = tests;
            self.clash.matrix_initialized = true;
        }
    }

    /// Matrix and duplicate test for "Check all"; what already exists, enabled
    /// or not, stays as it is.
    pub(super) fn prepare_clash_tests(&mut self) {
        let c = &self.prefs.checks;
        prepare_tests(
            &mut self.project.tests,
            &self.project.scene,
            c.hard(),
            c.duplicates_mm / 1000.0,
        );
        self.clash.matrix_initialized = true;
    }

    /// Are the results not from a complete run of this scene with these tests?
    pub(super) fn clash_round_needed(&self) -> bool {
        let st = &self.clash;
        let current = |(scene, tests): &(u64, Vec<ClashTest>)| {
            *scene == st.scene_gen && *tests == self.project.tests
        };
        self.project.tests.iter().any(|t| t.enabled)
            && (st.dirty || !st.full_round.as_ref().is_some_and(current))
    }

    /// Relinks `elem_a`/`elem_b` after loading a session or reloading models. A
    /// model changed its name ("Save IFC as…"): clashes, test sets, colors and
    /// reports start using the new name.
    pub(super) fn after_model_renamed(&mut self, old_names: &[String]) {
        self.project.models_renamed(old_names);
        self.rebind_clashes();
        self.color_dirty = true;
    }

    pub(super) fn rebind_clashes(&mut self) {
        if self.project.clashes.is_empty() {
            return;
        }
        // The points follow the scene origin (which changes on realigning or on
        // opening the session without the 1st model).
        rebase_records(
            &mut self.project.clashes,
            self.project.scene.geometry.origin.to_array(),
        );
        let elements = clashes::elements(&self.project.scene);
        rebind_element_indices(&mut self.project.clashes, &elements);
        if self.project.colors == ColorMode::ByClash {
            self.color_dirty = true;
        }
    }

    /// Runs a clash detection run with the current matrix.
    pub(super) fn run_clash_round(&mut self) {
        self.start_round(None);
    }

    /// "Detect" button on the ribbon: opens the tab and runs the matrix if it
    /// has not run yet or if the scene changed.
    pub(super) fn open_clashes(&mut self) {
        self.show_clashes_tab();
        if matches!(&self.clash.test_filter, TestFilter::Only(id) if id == DUPLICATES_TEST_ID) {
            self.set_test_filter(TestFilter::EnabledOnly);
        }
        if self.project.clash_round == 0 || self.clash.dirty || self.clash.only_partial_rounds {
            self.run_clash_round();
        }
    }

    /// "Duplicates" button on the ribbon: ensures the test is in the matrix,
    /// runs only that one and filters the list. The test becomes part of the
    /// following runs.
    pub(super) fn find_duplicates(&mut self) {
        self.show_clashes_tab();
        if !self.clash.matrix_initialized && self.project.tests.is_empty() {
            self.generate_suggested_clash_matrix();
        }
        let tests = &mut self.project.tests;
        let kind = match tests.iter_mut().find(|t| t.id == DUPLICATES_TEST_ID) {
            Some(t) => {
                t.enabled = true;
                t.kind
            }
            None => {
                let t = duplicates_test(self.prefs.checks.duplicates_mm / 1000.0);
                let kind = t.kind;
                tests.push(t);
                kind
            }
        };
        self.set_test_filter(TestFilter::Only(DUPLICATES_TEST_ID.into()));
        if self.clash.duplicates_ran != Some((self.clash.scene_gen, kind)) {
            self.start_round(Some(DUPLICATES_TEST_ID));
        }
    }

    /// Is the list showing the results of the duplicate check?
    pub(super) fn showing_duplicates(&self) -> bool {
        matches!(&self.clash.test_filter, TestFilter::Only(id) if id == DUPLICATES_TEST_ID)
    }

    fn show_clashes_tab(&mut self) {
        self.open_pane(Pane::Clashes);
    }

    fn set_test_filter(&mut self, filter: TestFilter) {
        self.clash.test_filter = filter;
        if self.project.colors == ColorMode::ByClash {
            self.color_dirty = true;
        }
    }

    /// Starts a run with the whole matrix or only with the test `only`.
    fn start_round(&mut self, only: Option<&str>) {
        if self.project.scene.is_empty() {
            return;
        }
        if !self.clash.matrix_initialized && self.project.tests.is_empty() {
            self.generate_suggested_clash_matrix();
        }
        if !self.project.tests.iter().any(|t| t.enabled) {
            self.clash.show_matrix = true;
            return;
        }
        if self.clash.running.is_some() {
            return;
        }
        // Detection runs on a separate thread, with copies of the meshes and of
        // the matrix: in large models the interface does not freeze while it
        // works. Only the meshes of elements that take part in some test are
        // copied.
        let elements = clashes::elements(&self.project.scene);
        let mut tests = self.project.tests.clone();
        if let Some(id) = only {
            tests.retain(|t| t.id == id);
        }
        let part = participating_elements(&elements, &tests);
        let meshes: Vec<ElementMesh> = self
            .project
            .scene
            .geometry
            .elements
            .iter()
            .enumerate()
            .map(|(i, m)| {
                if part.get(i).copied().unwrap_or(false) {
                    m.clone()
                } else {
                    placeholder_mesh(m)
                }
            })
            .collect();
        let origin = self.project.scene.geometry.origin.to_array();
        let cancel = Arc::new(AtomicBool::new(false));
        let job = {
            let elements = elements.clone();
            let tests = tests.clone();
            let cancel = Arc::clone(&cancel);
            Job::start(&self.ctx, move || {
                run_tests_cancellable(&meshes, &elements, &tests, &cancel)
            })
        };
        self.clash.removed_during_round.clear();
        self.clash.disc_snapshot = Some(self.clash_discipline_snapshot());
        self.clash.running = Some(RunningRound {
            job,
            cancel,
            origin,
            elements,
            tests,
            partial: only.is_some(),
            scene_gen: self.clash.scene_gen,
            started: Instant::now(),
        });
        self.clash.show_matrix = false;
    }

    /// Collects the result of the background run, if it has finished.
    pub(super) fn poll_clash_round(&mut self, ctx: &egui::Context) {
        // Changing a model's discipline changes which pairs the tests cover.
        let snapshot = self.clash_discipline_snapshot();
        if self
            .clash
            .disc_snapshot
            .as_ref()
            .is_some_and(|prev| *prev != snapshot)
        {
            self.clash.mark_dirty(&self.project);
        }
        self.clash.disc_snapshot = Some(snapshot);
        let Some(run) = &self.clash.running else {
            return;
        };
        let mut detected = match run.job.poll() {
            Poll::Ready(d) => d,
            Poll::Waiting => {
                ctx.request_repaint_after(Duration::from_millis(100));
                return;
            }
            Poll::Crashed => {
                // The thread failed: frees the button to try again.
                self.clash.running = None;
                return;
            }
        };
        let Some(run) = self.clash.running.take() else {
            return;
        };
        if run.scene_gen != self.clash.scene_gen {
            // The scene changed during the run (model opened/closed,
            // realigned...): the indices are no longer valid. It stays marked
            // to run again.
            self.clash.dirty = true;
            return;
        }
        // The user deleted records during the run: do not bring them back.
        if !self.clash.removed_during_round.is_empty() {
            let removed = std::mem::take(&mut self.clash.removed_during_round);
            detected.retain(|d| {
                let key =
                    ClashKey::new(&d.test_id, &run.elements[d.elem_a], &run.elements[d.elem_b]);
                !removed.iter().any(|m| match m {
                    RemovedMark::Record(k) => *k == key,
                    RemovedMark::Test(id) => *id == d.test_id,
                })
            });
        }
        self.project.clash_round += 1;
        self.project.clashes = reconcile_round_at(
            &self.project.clashes,
            &detected,
            &run.elements,
            &run.tests,
            self.project.clash_round,
            Some(run.origin),
        );
        self.clash.last_ms = run.started.elapsed().as_millis();
        // A duplicates-only check does not update the other tests.
        if run.partial {
            self.clash.only_partial_rounds |= self.project.clash_round == 1;
            let others = |r: &ClashRecord| run.tests.iter().all(|t| t.id != r.test_id);
            self.clash.dirty &= self.project.clashes.iter().any(others);
        } else {
            self.clash.only_partial_rounds = false;
            self.clash.dirty = false;
            self.clash.full_round = Some((run.scene_gen, run.tests.clone()));
        }
        if let Some(t) = run
            .tests
            .iter()
            .find(|t| t.id == DUPLICATES_TEST_ID && t.enabled)
        {
            self.clash.duplicates_ran = Some((run.scene_gen, t.kind));
        }
        self.clash.show_matrix = false;
        if let Some(active) = self.clash.active_clash
            && !self.project.clashes.iter().any(|r| r.id == active)
        {
            self.leave_clash();
        }
        if self.project.colors == ColorMode::ByClash {
            self.color_dirty = true;
        }
    }

    /// Focuses the camera on the two elements of a clash and selects them
    /// (optionally in isolated X-Ray).
    pub(super) fn focus_clash(&mut self, clash_id: u32, isolate_xray: bool) {
        let Some(rec) = self
            .project
            .clashes
            .iter()
            .find(|r| r.id == clash_id)
            .cloned()
        else {
            return;
        };
        self.clash.active_clash = Some(clash_id);
        let mut pair = Vec::new();
        if let Some(a) = rec.elem_a
            && a < self.project.scene.geometry.elements.len()
        {
            pair.push(a);
        }
        if let Some(b) = rec.elem_b
            && b < self.project.scene.geometry.elements.len()
            && !pair.contains(&b)
        {
            pair.push(b);
        }
        if !pair.is_empty() {
            // Model turned off, element hidden or IfcSpace not shown: the focus
            // would frame something invisible.
            self.reveal_for_focus(&pair);
            self.select_many(&pair);
            if isolate_xray {
                self.project.view.focus_indices(pair.clone());
            } else {
                self.project.view.leave_focus();
            }
        }
        self.hold_clash(&pair);
        let (lo, hi) = clashes::focus_box(&self.project.scene, &rec, &pair);
        self.project.camera.fit(lo, hi);

        if self.project.colors != ColorMode::ByClash {
            self.clash.colors_before = Some(self.project.colors.clone());
            self.set_color_mode(ColorMode::ByClash);
        } else {
            self.color_dirty = true;
        }
    }

    /// Stores what is part of the focused clash: choosing something else leaves
    /// it.
    pub(super) fn hold_clash(&mut self, pair: &[usize]) {
        self.clash.focus_items = pair
            .iter()
            .chain(&self.project.view.selected)
            .copied()
            .collect();
    }

    /// Leaves the focused clash: removes the symbol, the name and the pair's
    /// colors, and undoes the isolation and colors that the focus itself turned
    /// on.
    pub(super) fn leave_clash(&mut self) {
        if self.clash.active_clash.take().is_none() {
            return;
        }
        self.clash.focus_items.clear();
        self.project.view.leave_focus();
        self.project.view.dirty = true;
        self.color_dirty = true;
        if let Some(mode) = self.clash.colors_before.take()
            && self.project.colors == ColorMode::ByClash
        {
            self.set_color_mode(mode);
        }
    }

    /// Another element was chosen (in 3D, in the tree, in a table): the focused
    /// clash leaves the screen.
    pub(super) fn check_clash_focus(&mut self) {
        if self.clash.active_clash.is_some()
            && !self
                .project
                .view
                .selected
                .is_subset(&self.clash.focus_items)
        {
            self.leave_clash();
        }
    }

    /// Makes visible the elements to be framed (model turned off, hidden ones,
    /// spaces).
    pub(super) fn reveal_for_focus(&mut self, pair: &[usize]) {
        self.show_models_of(pair);
        self.project.view.reveal(&self.project.scene.geometry, pair);
    }

    /// Turns on the models of these elements that are turned off.
    pub(super) fn show_models_of(&mut self, pair: &[usize]) {
        if actions::show_models(&mut self.project.scene, &mut self.project.view, pair) {
            self.sync_model_visibility();
        }
    }

    /// Clears all clash results, keeping the configured matrix.
    pub(super) fn clear_clash_results(&mut self) {
        self.leave_clash();
        let removed = self.take_records(|_| true);
        self.project
            .steps
            .record(t!("clash-clear-all-step"), removed);
        self.project.clear_clashes();
        self.clash.clear_results();
        if self.project.colors == ColorMode::ByClash {
            self.set_color_mode(ColorMode::Original);
        }
    }

    /// Removes the clashes belonging to a specific test (`test_id`).
    fn clear_test_records(&mut self, test_id: &str) -> Vec<undo::Change> {
        let active_removed = self.clash.active_clash.is_some_and(|aid| {
            self.project
                .clashes
                .iter()
                .any(|r| r.id == aid && r.test_id == test_id)
        });
        let removed = self.take_records(|r| r.test_id == test_id);
        if !removed.is_empty() {
            // "Check all" would take the shorter list as up to date.
            self.clash.full_round = None;
        }
        if test_id == DUPLICATES_TEST_ID {
            self.clash.duplicates_ran = None;
        }
        if self.clash.running.is_some() {
            self.clash
                .removed_during_round
                .push(RemovedMark::Test(test_id.to_owned()));
        }
        if active_removed {
            self.leave_clash();
        }
        if matches!(&self.clash.test_filter, TestFilter::Only(id) if id == test_id) {
            self.clash.test_filter = TestFilter::EnabledOnly;
        }
        if self.project.clashes.is_empty() {
            self.project.clash_round = 0;
            self.clash.last_ms = 0;
        }
        if self.project.colors == ColorMode::ByClash {
            self.color_dirty = true;
        }
        removed
    }

    /// Takes clashes off the list and returns the change for the history.
    fn take_records(&mut self, out: impl Fn(&ClashRecord) -> bool) -> Vec<undo::Change> {
        let (mut taken, mut kept) = (Vec::new(), Vec::new());
        for (at, r) in std::mem::take(&mut self.project.clashes)
            .into_iter()
            .enumerate()
        {
            if out(&r) {
                taken.push((at, r));
            } else {
                kept.push(r);
            }
        }
        self.project.clashes = kept;
        if taken.is_empty() {
            return Vec::new();
        }
        let scene = self.clash.results_scene();
        let round = self.project.clash_round;
        vec![undo::Change::results_removed(taken, round, scene)]
    }

    /// Undo or redo touched the tests or the results.
    pub(super) fn clashes_after_undo(&mut self, t: &Touched) {
        let st = &mut self.clash;
        if t.tests {
            st.matrix_initialized = true;
            if let TestFilter::Only(id) = &st.test_filter
                && !self.project.tests.iter().any(|t| t.id == *id)
            {
                st.test_filter = TestFilter::EnabledOnly;
            }
        }
        if t.clashes {
            let here: HashSet<u32> = self.project.clashes.iter().map(|r| r.id).collect();
            let gone = st.active_clash.is_some_and(|id| !here.contains(&id));
            st.marked.retain(|id| here.contains(id));
            if !t.removed.is_empty() {
                st.duplicates_ran = None;
                // "Check all" would take the shorter list as up to date.
                st.full_round = None;
            }
            if let Some(scene) = t.restored {
                st.dirty |= scene != Some(st.scene_gen);
            }
            if st.running.is_some() {
                // What came back can be found again; what was removed cannot.
                let keys: HashSet<&ClashKey> =
                    self.project.clashes.iter().map(|r| &r.key).collect();
                st.removed_during_round.retain(|m| match m {
                    RemovedMark::Record(k) => !keys.contains(k),
                    RemovedMark::Test(id) => !self.project.clashes.iter().any(|r| r.test_id == *id),
                });
                let gone = t.removed.iter().cloned().map(RemovedMark::Record);
                st.removed_during_round.extend(gone);
            }
            self.rebind_clashes();
            if gone {
                self.leave_clash();
            }
        }
        self.color_dirty |= self.project.colors == ColorMode::ByClash;
    }

    /// Isolates in 3D the active clash (in X-Ray) or all elements with open
    /// clashes (in the current filter).
    pub(super) fn isolate_clashes(&mut self) {
        if let Some(id) = self.clash.active_clash {
            self.go_to(Place::Clash { id, isolate: true });
            return;
        }
        let mut indices: Vec<usize> = Vec::new();
        for r in &self.project.clashes {
            if self.clash.matches_test_filter(&self.project.tests, r)
                && matches!(r.status, ClashStatus::New | ClashStatus::Active)
            {
                if let Some(a) = r.elem_a {
                    indices.push(a);
                }
                if let Some(b) = r.elem_b {
                    indices.push(b);
                }
            }
        }
        indices.sort_unstable();
        indices.dedup();
        if !indices.is_empty() {
            self.isolate_elements(&indices);
            self.project.view.focus = self.project.view.isolated.is_some();
            self.fit_indices(&indices);
        }
    }

    /// 3D color scheme for `ColorMode::ByClash`. Elements of the focused clash,
    /// when the clash colors are on.
    pub(super) fn clash_focus_pair(&self) -> Vec<usize> {
        if self.project.colors != ColorMode::ByClash {
            return Vec::new();
        }
        self.clash
            .active_clash
            .and_then(|id| self.project.clashes.iter().find(|r| r.id == id))
            .map(|r| r.elem_a.into_iter().chain(r.elem_b).collect())
            .unwrap_or_default()
    }

    /// 3D marker in the viewport pointing to the exact point of the selected
    /// clash.
    pub(super) fn draw_clash_overlay(
        &self,
        painter: &egui::Painter,
        to_screen: &impl Fn(&OrbitCamera, Vec3) -> Option<Pos2>,
    ) {
        let Some(active_id) = self.clash.active_clash else {
            return;
        };
        let Some(rec) = self.project.clashes.iter().find(|r| r.id == active_id) else {
            return;
        };
        let Some(p) = to_screen(&self.project.camera, Vec3::from(rec.point)) else {
            return;
        };
        let col = status_color(rec.status);
        painter.circle_stroke(p, 14.0, Stroke::new(3.0, Color32::from_black_alpha(180)));
        painter.circle_stroke(p, 14.0, Stroke::new(2.0, col));
        painter.circle_filled(p, 4.0, col);
        painter.circle_stroke(p, 4.0, Stroke::new(1.5, Color32::WHITE));
        let tick = 6.0;
        let gap = 16.0;
        for (dx, dy) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
            let a = p + Vec2::new(dx * gap, dy * gap);
            let b = p + Vec2::new(dx * (gap + tick), dy * (gap + tick));
            painter.line_segment([a, b], Stroke::new(2.0, col));
        }

        let metric = rec.metric_label();
        let text = format!(
            "{} #{} · {} · {metric}",
            record_noun(rec),
            rec.id,
            rec.status.label()
        );
        let font = egui::FontId::proportional(12.0);
        let galley = painter.layout_no_wrap(text, font, Color32::WHITE);
        let pad = Vec2::new(7.0, 3.0);
        let pill = Rect::from_center_size(p + Vec2::new(0.0, -28.0), galley.size() + pad * 2.0);
        painter.rect_filled(
            pill,
            CornerRadius::same(4),
            Color32::from_rgba_unmultiplied(24, 24, 30, 230),
        );
        painter.rect_stroke(
            pill,
            CornerRadius::same(4),
            Stroke::new(1.0, col),
            egui::StrokeKind::Inside,
        );
        painter.galley(pill.min + pad, galley, Color32::WHITE);
    }

    /// Compact clash section in the Properties panel for the selected element.
    pub(super) fn properties_clash_section(&mut self, ui: &mut Ui, key: ElemKey) {
        let Some(geom_idx) = self.project.scene.global_of(key) else {
            return;
        };
        let mine = |r: &&ClashRecord| r.elem_a == Some(geom_idx) || r.elem_b == Some(geom_idx);
        // Follows the test filter of the Clashes tab; those from other tests
        // are only counted, so it does not look like the filter did not apply
        // here.
        let hidden_by_filter = self
            .project
            .clashes
            .iter()
            .filter(mine)
            .filter(|r| !self.clash.matches_test_filter(&self.project.tests, r))
            .count();
        let related: Vec<(u32, ClashStatus, String, String)> = self
            .project
            .clashes
            .iter()
            .filter(mine)
            .filter(|r| self.clash.matches_test_filter(&self.project.tests, r))
            .map(|r| {
                let other = if r.elem_a == Some(geom_idx) {
                    r.label_b.clone()
                } else {
                    r.label_a.clone()
                };
                let metric = r.metric_label();
                (r.id, r.status, other, metric)
            })
            .collect();
        if related.is_empty() && hidden_by_filter == 0 {
            return;
        }
        let open = related
            .iter()
            .filter(|(_, s, _, _)| matches!(s, ClashStatus::New | ClashStatus::Active))
            .count();
        let hdr_col = if open > 0 {
            theme::error()
        } else {
            theme::ok()
        };
        let hdr = RichText::new(format!(
            "{}  {}",
            icon::INTERSECT,
            t!("clash-of-element", n = related.len(), open = open)
        ))
        .color(hdr_col)
        .strong();

        let mut focus_id = None;
        egui::CollapsingHeader::new(hdr)
            .id_salt(("props_clashes", key.model, key.id))
            .default_open(open > 0)
            .show(ui, |ui| {
                for (id, status, other, metric) in related.iter().take(12) {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(status_glyph(*status))
                                .color(theme::legible(status_color(*status))),
                        );
                        let btn = ui.add(
                            egui::Button::new(
                                RichText::new(format!("#{id} · {metric} × {other}")).small(),
                            )
                            .frame(false)
                            .truncate(),
                        );
                        if btn.on_hover_text(t!("clash-focus-tip")).clicked() {
                            focus_id = Some(*id);
                        }
                    });
                }
                if related.len() > 12 {
                    ui.label(
                        RichText::new(t!("more", n = related.len() - 12))
                            .small()
                            .color(theme::text_dim()),
                    );
                }
                if hidden_by_filter > 0 {
                    ui.label(
                        RichText::new(t!("clash-hidden", hidden_by_filter = hidden_by_filter))
                            .small()
                            .color(theme::text_dim()),
                    );
                }
            });
        if let Some(id) = focus_id {
            self.go_to(Place::Clash { id, isolate: true });
        }
    }
}

/// Empty mesh in place of an element that takes part in no test (keeps the
/// indices aligned without copying the geometry).
fn placeholder_mesh(m: &ElementMesh) -> ElementMesh {
    ElementMesh {
        id: m.id,
        class: m.class.clone(),
        parts: Vec::new(),
        lines: Vec::new(),
        default_visible: m.default_visible,
        far_away: m.far_away,
        bounds: m.bounds,
    }
}

#[cfg(test)]
mod tests;
