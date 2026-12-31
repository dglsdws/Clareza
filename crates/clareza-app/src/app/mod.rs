//! Main window: ribbon, navigator (tree and selection sets), 3D viewport with
//! orientation cube and tool panel, properties panel and status bar.

mod about_ui;
mod actions_ui;
mod added_ui;
mod ai_model;
mod ai_ui;
mod align_ui;
mod ask_ui;
mod background;
mod canvas_ui;
mod changed_ui;
mod clash_ui;
mod clean_ui;
mod close_ui;
mod content_ui;
mod diff_ui;
mod discard;
mod dock_ui;
mod edit_ui;
mod extensions_ui;
mod failures_ui;
mod file_info_ui;
mod files_ui;
mod fix_ui;
mod help_ui;
mod ids_ui;
mod integrity_ui;
mod issue_draft;
mod issues_ui;
mod live_ui;
mod menu_ui;
mod models_ui;
mod navigator;
mod panels_ui;
mod reclass_ui;
mod report_ui;
mod revision_ui;
mod ribbon;
#[cfg(test)]
mod robot;
mod rules_ui;
mod script_ai;
mod script_own;
mod script_ui;
mod script_work;
mod session_ui;
mod settings_ui;
mod shortcuts;
#[cfg(test)]
mod shots;
mod table_ui;
mod tools;
mod undo_ui;
mod units_ui;
mod update_ui;
mod verify_ui;
mod viewport_ui;
mod walk_ui;
mod welcome_ui;
#[cfg(test)]
mod window_tests;

use clareza_core::bench::Bench as _;
use clareza_core::typed::file_text;
use clareza_i18n::t;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, mpsc};

use clareza_core::actions::{Action, Change};
use clareza_core::project::{Project, Shown};
use clareza_core::table::{Sheet, measure_key, write_csv, write_xlsx};
use clareza_core::undo;
use clareza_geometry::style::ColorOrigin;
use clareza_model::whole_note;
use clareza_model::{Attribute, ElementInfo, LocationStep, Property, display, number};
use eframe::egui::{self, Pos2, Rect, RichText, Sense};
use glam::Vec3;

use self::undo_ui::quoted;
use crate::camera::OrbitCamera;
use crate::colorize::{ColorMode, ColorScheme};
use crate::dock::Pane;
use crate::index::{ElementRecord, SearchFilter, Shape, TreeMode};
use crate::measure::{MeasureMode, MeasureState};
use crate::prefs::Prefs;
use crate::renderer::SceneRenderer;
use crate::scene::ManualAdjust;
use crate::scene::{ElemKey, LoadProgress, LoadedModel, ModelId, Scene, SelectionSet, ViewState};
use crate::section::{SectionMode, SectionState};
use crate::theme;
use crate::viewcube::ViewCube;
use crate::walk::Walker;
use background::{Job, Poll};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum RibbonTab {
    #[default]
    Home,
    Inspect,
    Verify,
    Coordinate,
    Data,
    View,
    Extensions,
    /// One that extensions made; which, is in [`ExtensionsState`].
    Own,
}

/// File being read in the background.
struct Loading {
    path: PathBuf,
    job: Job<Result<LoadedModel, String>>,
    progress: Arc<LoadProgress>,
    /// Reload: replaces this model when done.
    replaces: Option<ModelId>,
    /// Model `n` of the session being opened.
    slot: Option<usize>,
    /// Previous revision to compare with this model.
    compare_with: Option<ModelId>,
    /// Already read, waiting for the earlier requests (the scene follows the
    /// requested order).
    result: Option<Result<LoadedModel, String>>,
}

/// Performance measurement enabled by the `CLAREZA_BENCH=<file>` variable:
/// after opening the models, rotates the camera for a few frames, writes the
/// times to the file and closes the window.
struct Bench {
    out: PathBuf,
    frames: Vec<f32>,
    last: Option<std::time::Instant>,
}

impl Bench {
    const WARMUP: usize = 60;
    const FRAMES: usize = 600;

    fn tick(&mut self, app_scene: &Scene, camera: &mut OrbitCamera, ctx: &egui::Context) {
        let now = std::time::Instant::now();
        if let Some(last) = self.last {
            self.frames.push((now - last).as_secs_f32() * 1000.0);
        }
        self.last = Some(now);
        camera.orbit(3.0, 0.0);
        ctx.request_repaint();
        if self.frames.len() < Self::WARMUP + Self::FRAMES {
            return;
        }
        let mut f = self.frames[Self::WARMUP..].to_vec();
        f.sort_by(f32::total_cmp);
        let avg = f.iter().sum::<f32>() / f.len() as f32;
        let p = |q: f32| f[((f.len() - 1) as f32 * q) as usize];
        let report = format!(
            "modelos: {}\nelementos: {}\ntriangulos: {}\nquadros: {}\nmedia_ms: {avg:.2}\nmediana_ms: {:.2}\np95_ms: {:.2}\nmax_ms: {:.2}\nfps_medio: {:.0}\n",
            app_scene.models.len(),
            app_scene.geometry.elements.len(),
            app_scene.triangle_count(),
            f.len(),
            p(0.5),
            p(0.95),
            p(1.0),
            1000.0 / avg
        );
        let _ = std::fs::write(&self.out, report);
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }
}

pub struct ClarezaApp {
    ctx: egui::Context,
    bench: Option<Bench>,
    /// What is open and what was made from it.
    project: Project,
    /// Session being opened (models still being read or not found).
    pending_session: Option<session_ui::PendingSession>,
    /// Files that arrived along with a session: opened when it finishes.
    queued_paths: Vec<PathBuf>,
    revisions: revision_ui::RevisionState,
    /// Last folder chosen in an open dialog (so the next one starts there).
    last_dir: Option<PathBuf>,
    /// Same, for the IDS dialogs.
    ids_last_dir: Option<PathBuf>,
    view_thumbs: session_ui::ViewThumbs,
    /// Last view saved or restored (highlighted in the list).
    active_view: Option<String>,
    new_view_name: String,
    /// View being renamed: (GUID, text, whether it is still to get the keyboard).
    vp_rename: Option<(String, String, bool)>,
    snap_tx: mpsc::Sender<session_ui::Snapshot>,
    snap_rx: mpsc::Receiver<session_ui::Snapshot>,
    /// 3D area in the last frame (for the view thumbnails).
    viewport_rect: Rect,
    window_title: String,
    /// Frames without floating panels or the cube (view thumbnails).
    clean_frames: u8,
    /// An alignment adjustment changed; apply when the mouse is released.
    realign_pending: bool,
    /// The adjustment of a model before it started to be dragged in the panel.
    adjust_before: Option<(ModelId, ManualAdjust)>,
    /// Alignment mode changed: reframe after applying.
    realign_refit: bool,
    /// Checks between models (recomputed when the scene changes).
    checks: Option<Vec<clareza_federation::Finding>>,
    /// "Check all".
    verify: verify_ui::VerifyState,
    /// IFC × IDS 1.0 check.
    ids: ids_ui::IdsState,
    /// Custom rules.
    rules: rules_ui::RulesState,
    /// IFC file integrity check.
    integrity: integrity_ui::IntegrityState,
    /// 3D clash detection (Hard/Soft, matrix and runs).
    clash: clash_ui::ClashState,
    /// Editing of IFC information (attributes, Psets, spatial, batch,
    /// undo/redo).
    edit: edit_ui::EditState,
    /// "Clean data" window.
    clean: clean_ui::CleanState,
    /// Project issues and BCF exchange.
    issues: issues_ui::IssuesState,
    /// Revision comparison.
    diff: diff_ui::DiffState,
    /// Data table (bottom panel).
    table: table_ui::TableState,
    /// Properties whose number without a unit counts as a slope.
    slopes: Vec<(String, String)>,
    renderer: Option<SceneRenderer>,
    /// The scene changed and the geometry must be sent to the GPU.
    upload_pending: bool,
    /// Files being read in the background.
    loading: Vec<Loading>,
    /// Action that would discard unsaved IFC edits, waiting for confirmation.
    confirm_discard: Option<discard::Discard>,
    changed_on_disk: Option<changed_ui::ChangedOnDisk>,
    /// Models checked in the window that closes several at once.
    closing: Option<HashSet<ModelId>>,
    /// Drawing of the screen with no project.
    macaw: Option<welcome_ui::Macaw>,
    /// The user already confirmed exiting: the next close request goes through.
    allow_exit: bool,
    error: Option<String>,
    /// The session was saved without the edits of the models; it no longer
    /// matters once they are saved or undone.
    edits_left_out: bool,
    /// Information of the selected element (cache) and its model.
    info: Option<(ModelId, ElementInfo)>,
    /// Expand the tree down to this element (selection made in 3D).
    reveal_in_tree: Option<ElemKey>,

    // Layout: ribbon and panels
    dock: dock_ui::Dock,
    /// The user's preferences, outside the session.
    prefs: Prefs,
    settings: settings_ui::Settings,
    graphics: Option<crate::gpu::InUse>,
    about: about_ui::About,
    file_info: file_info_ui::FileInfo,
    /// Fix of integrity findings, before applying.
    fix: Option<fix_ui::FixWindow>,
    updates: update_ui::Updates,
    menu: menu_ui::Menu,
    failures: failures_ui::Failures,
    script: script_ui::ScriptState,
    extensions: extensions_ui::ExtensionsState,
    panels: panels_ui::PanelsState,
    lives: live_ui::LivesState,
    /// Connected AI programs.
    ai: ai_ui::AiState,
    report: report_ui::ReportState,
    /// Fly and Walk.
    walker: Walker,
    /// Model point around which the current drag rotates the view.
    orbit_pivot: Option<Vec3>,
    /// The same, for the orientation cube.
    cube_pivot: Option<Vec3>,
    ribbon_tab: RibbonTab,
    ribbon_collapsed: bool,
    show_tools: bool,
    show_status: bool,
    show_viewcube: bool,
    /// 3D only: hides the panels and collapses the ribbon.
    focus_mode: bool,

    // Navigator
    nav: Option<navigator::NavTree>,
    nav_key: Option<navigator::NavKey>,
    /// Nodes whose open state differs from the default.
    nav_toggled: std::collections::HashSet<u64>,

    // Search, filters and grouping
    tree_mode: TreeMode,
    filter: SearchFilter,
    cached_filter: SearchFilter,
    search_results: Vec<usize>,
    search_dirty: bool,
    /// Increments on each new search (to rebuild the tree).
    search_gen: u64,

    // Saved selection sets
    new_set_name: String,

    // Fitting one model onto another
    align_points: Option<align_ui::PointAlign>,
    /// Fitted model, what happened and whether it worked.
    align_notice: Option<(ModelId, String, bool)>,
    /// Asking whether to write the position adjustment of this model in its IFC.
    position_dialog: Option<ModelId>,
    /// Which other model each one fits onto, if chosen.
    align_to: HashMap<ModelId, ModelId>,

    // Color by property
    color_scheme: ColorScheme,
    color_dirty: bool,
    prop_filter: String,
    /// Expand/collapse all property sections in the next frame.
    props_fold: Option<bool>,
    /// Orientation cube in the corner of the viewport.
    view_cube: ViewCube,
    /// Box selection in progress in the viewport `(start, current)` in screen
    /// coordinates.
    box_select: Option<(Pos2, Pos2)>,
}

/// File dialog that starts in a folder.
fn dialog_at(folder: Option<&std::path::Path>) -> crate::file_dialog::FileDialog {
    let dialog = crate::file_dialog::FileDialog::new();
    match folder {
        // The Windows dialog ignores folders written with `/`, as in sessions
        // and on the command line.
        Some(d) => dialog.set_directory(d.components().collect::<PathBuf>()),
        None => dialog,
    }
}

/// The file chosen to save, with one of these extensions: the first, when it
/// has none of them. The system asked about replacing the name that was typed,
/// so the one with the extension cannot be there already.
fn named(mut path: PathBuf, extensions: &[&str]) -> Result<PathBuf, String> {
    let has = |e: &std::ffi::OsStr| extensions.iter().any(|x| e.eq_ignore_ascii_case(x));
    if !path.extension().is_some_and(has) {
        path.as_mut_os_string().push(format!(".{}", extensions[0]));
        clareza_core::actions::Export::check_new(&path)?;
    }
    Ok(path)
}

impl ClarezaApp {
    pub fn new(cc: &eframe::CreationContext<'_>, initial: Vec<PathBuf>) -> Self {
        let prefs = settings_ui::load(cc.storage);
        crate::theme::install(&cc.egui_ctx, prefs.view.colors);
        let (snap_tx, snap_rx) = mpsc::channel();
        let mut app = Self {
            ctx: cc.egui_ctx.clone(),
            graphics: cc
                .wgpu_render_state
                .as_ref()
                .map(|rs| crate::gpu::InUse::new(rs, prefs.view.gpu)),
            confirm_discard: None,
            changed_on_disk: None,
            closing: None,
            macaw: None,
            allow_exit: false,
            project: Project::default(),
            pending_session: None,
            queued_paths: Vec::new(),
            revisions: Default::default(),
            last_dir: None,
            ids_last_dir: None,
            view_thumbs: Default::default(),
            active_view: None,
            new_view_name: String::new(),
            vp_rename: None,
            snap_tx,
            snap_rx,
            viewport_rect: Rect::NOTHING,
            window_title: String::new(),
            clean_frames: 0,
            realign_pending: false,
            adjust_before: None,
            realign_refit: false,
            checks: None,
            verify: Default::default(),
            ids: ids_ui::IdsState::default(),
            rules: rules_ui::RulesState::default(),
            integrity: integrity_ui::IntegrityState::default(),
            clash: clash_ui::ClashState::default(),
            edit: edit_ui::EditState::default(),
            clean: clean_ui::CleanState::default(),
            issues: issues_ui::IssuesState::new(cc),
            diff: diff_ui::DiffState::default(),
            table: table_ui::TableState::default(),
            slopes: Vec::new(),
            bench: std::env::var_os("CLAREZA_BENCH").map(|out| Bench {
                out: out.into(),
                frames: Vec::new(),
                last: None,
            }),
            renderer: cc.wgpu_render_state.as_ref().map(SceneRenderer::new),
            upload_pending: false,
            loading: Vec::new(),
            error: None,
            edits_left_out: false,
            info: None,
            reveal_in_tree: None,
            dock: dock_ui::Dock::new(cc.storage),
            settings: settings_ui::Settings::default(),
            about: about_ui::About::default(),
            file_info: Default::default(),
            fix: None,
            updates: Default::default(),
            menu: Default::default(),
            failures: failures_ui::Failures::default(),
            script: script_ui::ScriptState::default(),
            extensions: Default::default(),
            panels: Default::default(),
            lives: Default::default(),
            ai: Default::default(),
            report: Default::default(),
            walker: Walker::default(),
            orbit_pivot: None,
            cube_pivot: None,
            ribbon_tab: RibbonTab::Home,
            ribbon_collapsed: false,
            show_tools: prefs.view.tools,
            show_status: prefs.view.status_bar,
            show_viewcube: prefs.view.viewcube,
            prefs,
            focus_mode: false,
            nav: None,
            nav_key: None,
            nav_toggled: Default::default(),
            tree_mode: TreeMode::Spatial,
            filter: SearchFilter::default(),
            cached_filter: SearchFilter::default(),
            search_results: Vec::new(),
            search_dirty: true,
            search_gen: 0,
            new_set_name: String::new(),
            align_points: None,
            align_notice: None,
            position_dialog: None,
            align_to: HashMap::new(),
            color_scheme: ColorScheme::default(),
            color_dirty: true,
            prop_filter: String::new(),
            props_fold: None,
            view_cube: ViewCube::default(),
            box_select: None,
        };
        app.project.author = issues_ui::load_author(cc.storage);
        app.apply_language();
        clareza_model::display::set_defaults(app.prefs.units.clone());
        app.set_default_tolerance(app.prefs.checks.compare_mm);
        app.open_paths(initial, &cc.egui_ctx);
        app
    }

    /// Reads a file in the background; when done, it enters the scene. Several
    /// files are read at the same time.
    fn start_loading(&mut self, path: PathBuf, ctx: &egui::Context) {
        self.spawn_load(path, None, None, ctx);
    }

    /// Reads a model's file again (changed outside Clareza).
    fn reload_model(&mut self, id: ModelId, ctx: &egui::Context) {
        if self.loading.iter().any(|l| l.replaces == Some(id)) {
            return;
        }
        if let Some(path) = self.project.scene.model(id).map(|m| m.path.clone()) {
            self.spawn_load(path, Some(id), None, ctx);
        }
    }

    fn spawn_load(
        &mut self,
        path: PathBuf,
        replaces: Option<ModelId>,
        slot: Option<usize>,
        ctx: &egui::Context,
    ) {
        let p = path.clone();
        let progress = Arc::new(LoadProgress::default());
        let pr = progress.clone();
        let job = Job::start(ctx, move || LoadedModel::load_with_progress(p, &pr));
        self.loading.push(Loading {
            path,
            job,
            progress,
            replaces,
            slot,
            compare_with: None,
            result: None,
        });
        self.error = None;
    }

    /// Receives the files read in the background and opens those that were
    /// waiting their turn.
    fn poll_opening(&mut self, ctx: &egui::Context) {
        self.poll_session_search(ctx);
        self.poll_loading(ctx);
        if self.realign_pending && !ctx.input(|i| i.pointer.any_down()) {
            self.settle_adjustment();
        }
        if self.pending_session.is_none() && !self.queued_paths.is_empty() {
            let queued = std::mem::take(&mut self.queued_paths);
            self.open_paths_now(queued, ctx);
        }
    }

    fn poll_loading(&mut self, ctx: &egui::Context) {
        for l in &mut self.loading {
            if l.result.is_none() {
                match l.job.poll() {
                    Poll::Ready(r) => l.result = Some(r),
                    Poll::Waiting => {}
                    Poll::Crashed => {
                        l.result = Some(Err(t!("window-read-interrupted").into()));
                    }
                }
            }
        }
        // Files opened together enter in the order they were requested (the 1st
        // one defines the title and the scene origin), not in the order they
        // finish: a ready one waits for those requested before it.
        let mut done = Vec::new();
        let mut waiting_earlier = false;
        for mut l in std::mem::take(&mut self.loading) {
            let plain_add = l.slot.is_none() && l.replaces.is_none();
            if l.result.is_some() && !(plain_add && waiting_earlier) {
                let r = l.result.take().expect("checked above");
                done.push((l.path, l.replaces, l.slot, l.compare_with, r));
            } else {
                waiting_earlier |= plain_add;
                self.loading.push(l);
            }
        }
        for (path, replaces, slot, compare_with, result) in done {
            if let Some(slot) = slot {
                self.session_model_loaded(slot, result);
                continue;
            }
            match (result, replaces) {
                (Ok(loaded), None) => match compare_with {
                    Some(new) => self.add_previous_revision(loaded, new),
                    None => self.add_opened_model(loaded),
                },
                (Ok(loaded), Some(id)) => self.swap_model(id, loaded),
                (Err(e), _) => {
                    self.error = Some(format!("{}: {e}", file_name(&path)));
                    self.ai.unread.push((path, e));
                }
            }
        }
        if !self.loading.is_empty() {
            // Updates the progress bar.
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
    }

    /// Replaces the model with another read, which may be from another file
    /// (the cleaned one, the new revision): saved clashes identify the model by
    /// name.
    fn swap_model(&mut self, id: ModelId, loaded: LoadedModel) {
        let old_names = self.clash_model_names();
        self.replace_model(id, loaded);
        self.after_model_renamed(&old_names);
    }

    /// Reload finished: replaces the model and restores selection, hidden and
    /// isolation for the elements that still exist.
    fn replace_model(&mut self, id: ModelId, loaded: LoadedModel) {
        if !self.swap_in(id, loaded) {
            return;
        }
        self.info = self.info_of(self.project.view.primary);
        self.cancel_review(Some(id));
        self.project.edits.forget(id);
        self.edit.clear_model(id);
        self.diff.model_reloaded(id, &mut self.project);
        self.after_scene_change();
        self.refresh_section_bounds();
    }

    /// Applies the alignment mode and the pending manual adjustments.
    fn apply_alignment(&mut self) {
        self.realign_pending = false;
        let refit = std::mem::take(&mut self.realign_refit);
        let Some(shift) = self.project.scene.realign() else {
            return;
        };
        // The scene origin may have changed: camera and clipping follow.
        let shift = shift.as_vec3();
        self.project.camera.target += shift;
        self.project.section.translate(shift);
        self.refresh_section_bounds();
        self.project.measure = MeasureState::default();
        self.upload_pending = true;
        self.project.view.dirty = true;
        self.checks = None;
        self.verify.mark_dirty();
        self.clash.mark_dirty(&self.project);
        // Clearances and the link between spaces and windows depend on
        // position.
        self.project.rule_results.clear();
        self.rules.mark_dirty();
        self.table.mark_dirty();
        self.color_dirty = true;
        self.rebind_clashes();
        if refit {
            self.fit_all();
            if let Some((lo, hi)) = self.project.scene.geometry.bounds() {
                self.project
                    .section
                    .reset_to_bounds(Vec3::from(lo), Vec3::from(hi));
            }
        }
        // The stored cameras are from the old position.
        self.project.previous.clear();
    }

    /// Notifies the parts that depend on the element list.
    fn after_scene_change(&mut self) {
        self.align_points = None;
        self.align_notice = None;
        self.project.previous.clear();
        self.checks = None;
        self.ids.dirty = true;
        self.integrity.mark_dirty();
        self.verify.mark_dirty();
        self.clash.mark_dirty(&self.project);
        self.rebind_clashes();
        self.upload_pending = true;
        self.search_dirty = true;
        self.table.mark_dirty();
        self.project.rule_results.clear();
        self.rules.mark_dirty();
        self.edit.reclass.mark_dirty();
        self.nav = None;
        self.color_dirty = true;
        self.sync_model_visibility();
    }

    /// Passes the turned-off models on to the view state.
    fn sync_model_visibility(&mut self) {
        self.project.view.meshless = self.project.scene.meshless();
        self.project.view.hidden_models = self.project.scene.hidden_ranges();
        self.project.view.superseded = self.superseded_elements();
        self.project.view.dirty = true;
    }

    /// Puts a model that was read into the scene.
    fn add_model(&mut self, loaded: LoadedModel) {
        let first = self.project.scene.is_empty();
        self.project.scene.add(loaded);
        self.after_scene_change();
        if let Some((lo, hi)) = self.project.scene.geometry.bounds() {
            let (lo, hi) = (Vec3::from(lo), Vec3::from(hi));
            if first {
                self.project.camera = OrbitCamera {
                    aspect: self.project.camera.aspect,
                    ..Default::default()
                };
                self.project.camera.fit(lo, hi);
            }
            if first || self.project.section.mode == SectionMode::Off {
                self.project.section = SectionState::default();
                self.project.section.reset_to_bounds(lo, hi);
            } else {
                self.project.section.update_bounds(lo, hi);
            }
        }
    }

    /// The clipping limits follow the current scene (reload, removal,
    /// realignment).
    fn refresh_section_bounds(&mut self) {
        if let Some((lo, hi)) = self.project.scene.geometry.bounds() {
            let (lo, hi) = (Vec3::from(lo), Vec3::from(hi));
            if self.project.section.mode == SectionMode::Off {
                self.project.section.reset_to_bounds(lo, hi);
            } else {
                self.project.section.update_bounds(lo, hi);
            }
        }
    }

    /// Removes a model from the scene, keeping the selection and visibility of
    /// the others.
    fn remove_model(&mut self, id: ModelId) {
        let clash_dirty = self.clash.dirty;
        let was_reference = self.project.scene.model(id).is_some_and(|m| m.reference);
        if !self.take_out(id) {
            return;
        }
        self.comparison_model_removed(id);
        if self.info.as_ref().is_some_and(|(m, _)| *m == id) {
            self.info = None;
        }
        // A reload in progress for this model no longer has anywhere to go.
        self.loading
            .retain(|l| l.replaces != Some(id) && l.compare_with != Some(id));
        self.cancel_review(Some(id));
        self.project.edits.forget(id);
        self.edit.clear_model(id);
        self.after_scene_change();
        if was_reference {
            // The previous revision is not part of the clashes.
            self.clash.dirty = clash_dirty;
        }
        if self.project.scene.is_empty() {
            // Closed the last one: clears the state, but a file the user asked
            // to add and that is still loading keeps coming.
            self.reset_all(true);
        } else {
            self.refresh_section_bounds();
        }
    }

    /// Closes all models and goes back to the initial state, also canceling
    /// everything still being read.
    fn close_all(&mut self) {
        self.reset_all(false);
    }

    fn reset_all(&mut self, keep_pending_adds: bool) {
        if let Some(d) = self.dialog_dir() {
            self.last_dir = Some(d);
        }
        self.project.session = None;
        self.pending_session = None;
        self.queued_paths.clear();
        self.revisions.reset(keep_pending_adds);
        // Canceled reads: the thread ends on its own and the result is
        // discarded.
        self.loading
            .retain(|l| keep_pending_adds && l.slot.is_none() && l.replaces.is_none());
        self.project.views.clear();
        self.view_thumbs.clear();
        self.active_view = None;
        self.vp_rename = None;
        self.project.scene.reset();
        self.project.view = ViewState {
            dirty: true,
            ..Default::default()
        };
        self.info = None;
        self.filter.clear();
        self.cached_filter.clear();
        self.search_results.clear();
        self.search_dirty = true;
        self.project.sets.clear();
        self.nav = None;
        self.nav_toggled.clear();
        self.project.measure = MeasureState::default();
        self.project.section = SectionState::default();
        self.project.colors = ColorMode::Original;
        self.color_scheme = ColorScheme::default();
        self.color_dirty = true;
        self.project.clear_ids_reports();
        self.ids.clear_reports();
        self.project.integrity.clear();
        self.integrity.clear();
        self.project.tests.clear();
        self.project.clear_clashes();
        self.clash.clear();
        if keep_pending_adds {
            // Closed the last model (maybe to open the new revision): the
            // issues stay, now with no session to hold them.
            self.issues.dirty |= !self.project.issues.is_empty();
            self.rules.dirty |= !self.project.rules.is_empty();
            self.project.rule_results.clear();
            self.rules.mark_dirty();
            self.verify.clear_result();
            self.project
                .steps
                .retain(|c| matches!(c, undo::Change::Issue(_) | undo::Change::Rules(_)));
            // Views, clashes and sets went away with it: there is nothing to
            // save.
            self.project.steps.set_saved();
        } else {
            self.project.steps.clear();
            self.project.history = Default::default();
            self.project.missing.clear();
            self.verify = Default::default();
            self.report.reset();
            self.project.issues.clear();
            self.issues.clear();
            self.project.rules.clear();
            self.project.rule_results.clear();
            self.rules.reset();
        }
        self.project.compare = None;
        self.project.diff = None;
        self.project.ignored.clear();
        self.diff.clear();
        self.set_default_tolerance(self.prefs.checks.compare_mm);
        self.cancel_review(None);
        self.project.edits.clear();
        self.edit.clear_all();
        self.project.table.conditions.clear();
        self.project.table.sort = None;
        self.table.reset();
        self.set_unit_choices(Vec::new());
        self.upload_pending = true;
    }

    /// Initial folder for the dialogs: the session's, the open models' or the
    /// last one chosen (instead of the Desktop every time).
    pub(super) fn dialog_dir(&self) -> Option<PathBuf> {
        self.session_path()
            .or_else(|| self.project.scene.models.first().map(|m| m.path.as_path()))
            .and_then(std::path::Path::parent)
            .map(std::path::Path::to_path_buf)
            .or_else(|| self.last_dir.clone())
    }

    /// Asks where to save a table and writes it: where it is, or nothing if the
    /// user gave up. `name`: suggested, given the extension.
    pub(super) fn save_sheet(
        &self,
        xlsx: bool,
        title: &str,
        name: impl FnOnce(&str) -> String,
        sheet: impl FnOnce() -> Sheet,
    ) -> Option<Result<PathBuf, String>> {
        let (ext, kind) = if xlsx {
            ("xlsx", "Excel")
        } else {
            ("csv", "CSV")
        };
        let path = self
            .file_dialog()
            .set_title(title)
            .add_filter(kind, &[ext])
            .set_file_name(name(ext))
            .save_file()?;
        let path = match named(path, &[ext]) {
            Ok(path) => path,
            Err(e) => return Some(Err(e)),
        };
        let write = if xlsx { write_xlsx } else { write_csv };
        Some(write(&path, &sheet()).map(|()| path))
    }

    /// File dialog already pointing to [`Self::dialog_dir`].
    pub(super) fn file_dialog(&self) -> crate::file_dialog::FileDialog {
        dialog_at(self.dialog_dir().as_deref())
    }

    /// Right-click menu in 3D, for what is selected.
    fn element_menu(&mut self, ui: &mut egui::Ui) {
        use egui_phosphor::regular as icon;
        let any = !self.project.view.selected.is_empty();
        let mut item = |glyph: &str, name: &str, enabled: bool| {
            let button = egui::Button::new(format!("{glyph}  {name}"));
            ui.add_enabled(enabled, button).clicked()
        };
        let fit = item(icon::FRAME_CORNERS, t!("fit"), any);
        let isolate = item(icon::CUBE_FOCUS, t!("isolate"), any);
        let hide = item(icon::EYE_SLASH, t!("hide"), any);
        let all = item(icon::EYE, t!("show-all"), true);
        let items = self.extension_menu();
        let free = !self.script.is_running();
        let pressed = extensions_ui::menu_items(ui, &items, free);
        if fit {
            self.fit_selection();
        }
        if isolate {
            self.isolate_selection();
        }
        if hide {
            self.hide_selection();
        }
        if all {
            self.run(Change::ShowAll);
        }
        if let Some(at) = pressed {
            self.press_button(at);
        }
    }

    /// Stores the folder of what was chosen in a dialog.
    pub(super) fn remember_dir(&mut self, picked: &std::path::Path) {
        let dir = if picked.is_dir() {
            Some(picked)
        } else {
            picked.parent()
        };
        self.last_dir = dir.map(std::path::Path::to_path_buf);
    }

    /// Picks files to open along with the current ones.
    fn open_dialog(&mut self, ctx: &egui::Context) {
        let Some(paths) = self
            .file_dialog()
            .set_title(t!("open-models"))
            .add_filter(
                t!("window-models-and-sessions"),
                &["ifc", "ifczip", "IFC", "IFCZIP", crate::session::EXTENSION],
            )
            .pick_files()
        else {
            return;
        };
        if let Some(p) = paths.first() {
            self.remember_dir(p);
        }
        self.open_paths(paths, ctx);
    }

    fn ensure_search_cache(&mut self) {
        if self.search_dirty || self.filter != self.cached_filter {
            self.search_results = self.project.scene.index.search(&self.filter);
            let scene = &self.project.scene;
            self.search_results.retain(|&i| !scene.is_reference(i));
            self.cached_filter = self.filter.clone();
            self.search_dirty = false;
            self.search_gen += 1;
        }
    }

    pub(super) fn compute_active_colors(&mut self) -> ColorScheme {
        match self.project.colors {
            ColorMode::ByIds => self.ensure_ids_reports(),
            ColorMode::ByRules => self.ensure_rules(),
            ColorMode::ByIntegrity => self.ensure_integrity_reports(),
            _ => {}
        }
        let clash = &self.clash;
        // Focus isolated in X-Ray: only the pair has color; the other clashes,
        // in the background, turned into a red veil behind it.
        let focus_only = clash.active_clash.is_some() && self.project.view.focus;
        let shown = Shown {
            spec: self.ids.focus_spec,
            rule: self.rules.focus(),
            clash: &|r| !focus_only && clash.matches_test_filter(&self.project.tests, r),
            active_clash: clash.active_clash,
            change: &|i| self.diff.main_kind(i),
            old: self.diff.shows_old(),
        };
        let mut scheme = (self.project).color_scheme(&shown, &self.project.view.superseded);
        self.paint_from_scripts(&mut scheme);
        scheme
    }

    fn info_of(&self, key: Option<ElemKey>) -> Option<(ModelId, ElementInfo)> {
        let key = key?;
        Some((key.model, self.project.scene.element_info(key)?))
    }

    fn save_selection_set(&mut self, name: String, geom_indices: &[usize]) {
        let mut keys: Vec<ElemKey> = geom_indices
            .iter()
            .filter_map(|&i| self.project.scene.key_of(i))
            .collect();
        keys.sort_unstable();
        keys.dedup();
        if keys.is_empty() {
            return;
        }
        let name = if name.trim().is_empty() {
            t!("window-set-name", number = self.project.sets.len() + 1)
        } else {
            name.trim().to_string()
        };
        let before = self.project.sets.clone();
        let label = t!("window-save-set", name = quoted(&name));
        self.project.sets.push(SelectionSet {
            name,
            elements: keys,
        });
        self.project
            .steps
            .record(label, vec![undo::Change::Sets(before)]);
        self.new_set_name.clear();
    }

    fn toggle_focus_mode(&mut self) {
        self.focus_mode = !self.focus_mode;
        self.ribbon_collapsed = self.focus_mode;
    }

    // ---------------------------------------------------------------- top bar

    fn status_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            for l in &self.loading {
                ui.spinner();
                ui.label(format!("{} · {}", file_name(&l.path), l.progress.label()))
                    .on_hover_text(l.path.display().to_string());
                ui.add(
                    egui::ProgressBar::new(l.progress.fraction())
                        .desired_width(80.0)
                        .desired_height(8.0),
                );
                ui.separator();
            }
            self.extension_status(ui);
            self.ai_status(ui);
            self.edits_left_out &= self.edit.has_unsaved(&self.project.edits);
            if self.edits_left_out {
                self.edits_left_out =
                    !navigator::icon_button(ui, egui_phosphor::regular::X, t!("window-dismiss"));
                ui.colored_label(theme::warn(), t!("session-saved-with-edits"));
                ui.separator();
            }
            if let Some(err) = &self.error {
                // Before the text, which may not fit.
                let dismissed =
                    navigator::icon_button(ui, egui_phosphor::regular::X, t!("window-dismiss"));
                ui.colored_label(theme::error(), t!("window-error", err = err));
                ui.separator();
                if dismissed {
                    self.error = None;
                }
            }
            let sc = &self.project.scene;
            if sc.is_empty() {
                if self.loading.is_empty() {
                    ui.label(t!("window-no-model"));
                }
                return;
            }
            let summary = if let [m] = sc.models.as_slice() {
                t!(
                    "window-model-summary",
                    name = m.name.as_str(),
                    schema = m.model.schema().name,
                    elements = m.range.len(),
                    triangles = m.triangles,
                    time = fmt_duration(m.load_time)
                )
            } else {
                t!(
                    "window-models-summary",
                    models = sc.models.len(),
                    elements = sc.geometry.elements.len(),
                    triangles = sc.triangle_count()
                )
            };
            let r = ui.label(summary);
            let meshless = self.project.view.meshless.len();
            if sc.models.len() > 1 || meshless > 0 {
                r.on_hover_ui(|ui| {
                    if meshless > 0 {
                        ui.label(t!("window-meshless", meshless = meshless));
                    }
                    if sc.models.len() == 1 {
                        return;
                    }
                    for m in &sc.models {
                        ui.label(t!(
                            "window-model-line",
                            name = m.name.as_str(),
                            schema = m.model.schema().name,
                            elements = m.range.len(),
                            time = fmt_duration(m.load_time)
                        ));
                    }
                });
            }
            if !self.project.view.selected.is_empty() {
                ui.separator();
                ui.label(t!(
                    "selected-count",
                    count = self.project.view.selected.len()
                ));
            }
            if let Some(at) = self.project.view.nothing_isolated {
                let left = std::time::Duration::from_secs(8).saturating_sub(at.elapsed());
                if left.is_zero() {
                    self.project.view.nothing_isolated = None;
                } else {
                    ui.separator();
                    ui.colored_label(theme::warn(), t!("window-nothing-to-isolate"));
                    ui.ctx().request_repaint_after(left);
                }
            }
            if self.project.measure.mode != MeasureMode::Off {
                ui.separator();
                let hint = match self.project.measure.mode {
                    MeasureMode::PointToPoint => {
                        if self.project.measure.pending_point.is_some() {
                            t!("window-measure-second-point")
                        } else {
                            t!("window-measure-first-point")
                        }
                    }
                    MeasureMode::ElementToElement => {
                        if self.project.measure.pending_element.is_some() {
                            t!("window-measure-second-element")
                        } else {
                            t!("window-measure-first-element")
                        }
                    }
                    MeasureMode::Elevation => t!("window-measure-elevation"),
                    MeasureMode::Coordinates => t!("window-measure-coordinates"),
                    MeasureMode::Off => "",
                };
                ui.colored_label(theme::accent_text(), hint);
            }
            let failures = sc.failure_count();
            if failures > 0 {
                ui.separator();
                let text = format!(
                    "{}  {}",
                    egui_phosphor::regular::WARNING,
                    t!("window-geometry-failures", count = failures)
                );
                let r = ui
                    .add(egui::Button::new(RichText::new(text).color(theme::warn())).frame(false))
                    .on_hover_ui(|ui| {
                        failure_summary(ui, sc);
                        ui.label(RichText::new(t!("window-click-to-see")).weak());
                    });
                if r.clicked() {
                    self.failures.open = !self.failures.open;
                }
            }
            let cut: Vec<&str> = (sc.models.iter())
                .filter(|m| m.model.step().is_cut_short())
                .map(|m| m.name.as_str())
                .collect();
            if !cut.is_empty() {
                ui.separator();
                let text = format!(
                    "{}  {}",
                    egui_phosphor::regular::WARNING,
                    t!("window-cut-short", count = cut.len())
                );
                ui.colored_label(theme::warn(), text).on_hover_text(format!(
                    "{}\n{}",
                    cut.join("\n"),
                    t!("nav-cut-short-tip")
                ));
            }
            if self.edit.has_unsaved(&self.project.edits) {
                ui.separator();
                ui.colored_label(
                    theme::warn(),
                    format!(
                        "{}  {}",
                        egui_phosphor::regular::WARNING,
                        t!("window-unsaved-ifc")
                    ),
                );
            }
            if let Some(msg) = self.edit.active_notice() {
                ui.separator();
                ui.colored_label(theme::ok(), msg);
            }
        });
    }

    // ---------------------------------------------------------------- properties

    fn properties_panel(&mut self, ui: &mut egui::Ui) {
        use egui_phosphor::regular as icon;
        let Some((info_model, info)) = self.info.clone() else {
            ui.add_space(24.0);
            ui.vertical_centered(|ui| {
                ui.label(
                    RichText::new(icon::CURSOR_CLICK)
                        .size(28.0)
                        .color(theme::text_disabled()),
                );
                ui.label(RichText::new(t!("window-click-an-element")).color(theme::text_dim()));
            });
            return;
        };
        let elem_key = ElemKey {
            model: info_model,
            id: info.id,
        };
        // Element header.
        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
        ui.label(
            RichText::new(info.name.clone().unwrap_or_else(|| format!("#{}", info.id)))
                .size(15.0)
                .color(theme::strong()),
        );
        // The count comes first: at the end of the line it disappeared in the
        // truncation when the file name is long.
        let mut sub = info.class.clone();
        if self.project.view.selected.len() > 1 {
            sub = t!(
                "window-selected-and-class",
                count = self.project.view.selected.len(),
                sub = sub
            );
        }
        let shape = self
            .project
            .scene
            .global_of(elem_key)
            .and_then(|i| self.project.scene.index.records.get(i))
            .map(|r| r.shape);
        match shape {
            Some(Shape::None) => sub += &format!("  ·  {}", t!("window-no-geometry")),
            Some(Shape::Parts) => sub += &format!("  ·  {}", t!("window-geometry-in-parts")),
            _ => {}
        }
        if let Some(m) = self.project.scene.model(info_model) {
            sub = format!("{sub}  ·  {}", m.name);
        }
        ui.label(RichText::new(sub).color(theme::text_dim()));
        ui.add_space(4.0);
        let previous = self
            .project
            .scene
            .model(info_model)
            .is_some_and(|m| m.reference);
        if previous {
            ui.colored_label(theme::warn(), t!("window-previous-version"));
        } else {
            self.properties_edit_toolbar(ui, info_model);
        }
        if info.class.eq_ignore_ascii_case("IfcProject") {
            let text = format!("{}  {}", icon::INFO, t!("file-info"));
            if ui.button(text).on_hover_text(t!("file-info-tip")).clicked() {
                self.file_info.model = Some(info_model);
            }
        }
        ui.style_mut().wrap_mode = None;
        let mut fold = Fold {
            force: self.props_fold.take(),
            request: None,
        };
        let r = ui.interact(
            ui.available_rect_before_wrap(),
            ui.make_persistent_id("props_bg"),
            Sense::click(),
        );
        fold_menu(&r, &mut fold);
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                self.properties_ids_section(ui, elem_key);
                self.properties_rules_section(ui, elem_key);
                self.properties_integrity_section(ui, elem_key);
                self.properties_clash_section(ui, elem_key);
                self.properties_diff_section(ui, elem_key);
                if self.edit.enabled && !previous {
                    if self.project.view.selected.len() > 1 {
                        self.edit_batch_panel(ui);
                    } else {
                        self.edit_single_panel(ui, elem_key, &info);
                    }
                } else {
                    let rec = self
                        .project
                        .scene
                        .global_of(elem_key)
                        .and_then(|i| self.project.scene.index.records.get(i));
                    let of = |id| {
                        let m = self.project.scene.model(info_model);
                        m.map(|m| m.model.attributes(id)).unwrap_or_default()
                    };
                    let own = of(info.id);
                    let of_type = info.type_object.as_ref().map(|t| of(t.id));
                    let attributes = (&own[..], of_type.as_deref().unwrap_or_default());
                    let whole = (self.project.scene.model(info_model))
                        .and_then(|m| m.model.materials_of_whole(info.id));
                    let colors = self.project.scene.color_origins(elem_key);
                    let look = (whole, &colors[..]);
                    if properties_ui(ui, &info, attributes, look, rec, &mut fold)
                        && let Some(rec) = rec
                    {
                        let linked: Vec<usize> = (rec.room.linked.iter())
                            .filter_map(|&k| self.project.scene.global_of(k))
                            .collect();
                        self.select_many(&linked);
                        self.reveal_for_focus(&linked);
                        self.fit_selection();
                    }
                }
                self.extension_sections(ui, &mut fold);
            });
        if let Some(open) = fold.request {
            self.props_fold = Some(open);
            ui.ctx().request_repaint();
        }
    }

    // ---------------------------------------------------------------- 3D viewport
}

impl eframe::App for ClarezaApp {
    fn logic(&mut self, _ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_ai();
        self.poll_script();
        self.poll_panels();
        self.poll_lives();
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if self.clean_frames > 0 {
            // One more frame, so the panels come back after the snapshot.
            self.clean_frames -= 1;
            ctx.request_repaint();
        }
        // Everything a script changes in the view is a single step.
        if !self.script.is_running() {
            self.project.previous.new_step();
        }
        self.poll_opening(&ctx);
        if let Some(b) = &mut self.bench
            && self.loading.is_empty()
            && !self.project.scene.is_empty()
        {
            b.tick(&self.project.scene, &mut self.project.camera, &ctx);
        }

        // File dragged onto the window. Dragged files enter the scene along
        // with those already open.
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .collect()
        });
        self.open_paths(dropped, &ctx);
        self.open_paths(crate::open_files::take(), &ctx);
        self.poll_snapshots(&ctx);
        self.poll_work(&ctx);
        self.poll_report(&ctx);
        let kb_free = !ctx.egui_wants_keyboard_input();
        let covered = shortcuts::is_covered(&ctx);
        let (open, save, save_as, undo, redo) = ctx.input_mut(|i| {
            if covered {
                return Default::default();
            }
            let open = i.consume_key(egui::Modifiers::COMMAND, egui::Key::O);
            let save_as = i.consume_key(
                egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
                egui::Key::S,
            );
            let save = !save_as && i.consume_key(egui::Modifiers::COMMAND, egui::Key::S);
            let redo = kb_free
                && (i.consume_key(egui::Modifiers::COMMAND, egui::Key::Y)
                    || i.consume_key(
                        egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
                        egui::Key::Z,
                    ));
            let undo = kb_free && !redo && i.consume_key(egui::Modifiers::COMMAND, egui::Key::Z);
            (open, save, save_as, undo, redo)
        });
        if open {
            self.open_dialog(&ctx);
        }
        if undo {
            self.undo();
        } else if redo {
            self.redo();
        }
        if save {
            if self.edit.has_unsaved(&self.project.edits) {
                self.save_modified_ifcs();
            } else {
                self.save_session(false);
            }
        } else if save_as {
            self.save_session(true);
        }
        self.handle_shortcuts(&ctx);
        self.intercept_exit(&ctx);
        self.search_dialog(&ctx);
        self.servers_dialog(&ctx);
        self.missing_models_dialog(&ctx);
        self.close_models_dialog(&ctx);
        self.discard_dialog(&ctx);
        self.changed_on_disk_dialog(&ctx);
        self.clean_over_dialog(&ctx);
        self.remove_duplicates_dialog(&ctx);
        self.write_position_dialog(&ctx);
        self.revision_dialog(&ctx);
        self.search_newer_revisions(&ctx);
        self.clean_window(&ctx);
        self.settings_window(&ctx);
        self.apply_unit_pick(&ctx);
        self.about_window(&ctx);
        self.file_info_window(&ctx);
        self.fix_window(&ctx);
        self.menu_dialog(&ctx);
        self.watch_updates(&ctx);
        self.failures_window(&ctx);
        self.watch_extensions(&ctx);
        self.script_window(&ctx);
        self.extensions_window(&ctx);
        self.extension_result_window(&ctx);
        self.live_windows(&ctx);
        self.ask_window(&ctx);
        self.report_window(&ctx);
        self.rule_window(&ctx);
        self.issue_windows(&ctx);
        self.review_window(&ctx);
        self.code_window(&ctx);
        self.save_button_dialog(&ctx);
        self.extension_dialog(&ctx);
        self.ai_dialog(&ctx);
        self.update_window_title(&ctx);

        let focus = self.focus_mode;
        egui::Panel::top("ribbon")
            .frame(
                egui::Frame::new()
                    .fill(theme::bg_deep())
                    .inner_margin(egui::Margin::symmetric(6, 4)),
            )
            .show(ui, |ui| self.ribbon(ui));
        if self.show_status && !focus {
            egui::Panel::bottom("status")
                .frame(
                    egui::Frame::new()
                        .fill(theme::bg_deep())
                        .inner_margin(egui::Margin::symmetric(8, 3)),
                )
                .show(ui, |ui| self.status_bar(ui));
        }
        egui::CentralPanel::no_frame().show(ui, |ui| self.panes(ui, frame));
        // With no field being edited and no drag, the next change is another
        // step.
        if !ctx.egui_wants_keyboard_input() && !ctx.input(|i| i.pointer.any_down()) {
            self.project.steps.seal();
        }
        // After the 3D: the geometry is already on the GPU.
        self.poll_issue_snapshots(&ctx);
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        issues_ui::save_author(&self.project.author, storage);
        self.dock.save(storage);
        self.prefs.view.viewcube = self.show_viewcube;
        self.prefs.view.tools = self.show_tools;
        self.prefs.view.status_bar = self.show_status;
        settings_ui::save(&self.prefs, storage);
    }
}

// ------------------------------------------------------------------- helpers

fn file_name(p: &std::path::Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Request to expand/collapse all sections of the properties panel.
#[derive(Default)]
struct Fold {
    /// State imposed on all sections in this frame.
    force: Option<bool>,
    /// Request made in this frame, applied in the next.
    request: Option<bool>,
}

/// Right-click menu with Expand/Collapse all.
fn fold_menu(resp: &egui::Response, fold: &mut Fold) {
    use egui_phosphor::regular as icon;
    let _ = resp.context_menu(|ui| {
        if ui
            .button(format!("{}  {}", icon::CARET_DOUBLE_DOWN, t!("expand-all")))
            .clicked()
        {
            fold.request = Some(true);
        }
        if ui
            .button(format!("{}  {}", icon::CARET_DOUBLE_UP, t!("collapse-all")))
            .clicked()
        {
            fold.request = Some(false);
        }
    });
}

fn section(
    ui: &mut egui::Ui,
    fold: &mut Fold,
    title: impl Into<String>,
    salt: impl std::hash::Hash + std::fmt::Debug,
    add: impl FnOnce(&mut egui::Ui, &mut Fold),
) {
    let force = fold.force;
    let r = egui::CollapsingHeader::new(title.into())
        .id_salt(salt)
        .default_open(true)
        .open(force)
        .show(ui, |ui| add(ui, fold));
    fold_menu(&r.header_response, fold);
}

/// Value, and where it came from: highlighted if it is not in the IFC.
fn sourced_row(
    ui: &mut egui::Ui,
    key: (&str, &str),
    value: &str,
    origin: &str,
    derived: bool,
    tip: &str,
) {
    let (key, id) = key;
    ui.label(RichText::new(key).weak());
    let shown = display::show("", id, value);
    ui.add(egui::Label::new(shown.as_ref()).sense(Sense::click()))
        .context_menu(|ui| value_menu(ui, "", id, value, &shown));
    let color = if derived {
        theme::warn()
    } else {
        theme::text_dim()
    };
    ui.add(egui::Label::new(RichText::new(origin).small().color(color)).truncate())
        .on_hover_text(tip);
    ui.end_row();
}

/// Returns whether selecting the linked elements was requested: the doors and
/// windows of a space, or the spaces of one of them.
fn properties_ui(
    ui: &mut egui::Ui,
    info: &ElementInfo,
    (own, of_type): (&[Attribute], &[Attribute]),
    (whole, colors): (Option<(LocationStep, Vec<String>)>, &[ColorOrigin]),
    rec: Option<&ElementRecord>,
    fold: &mut Fold,
) -> bool {
    let mut select_linked = false;
    let dimensions = rec.map_or(&[][..], |r| &r.dimensions);
    section(ui, fold, t!("window-identification"), "ident", |ui, _| {
        egui::Grid::new("ident")
            .num_columns(2)
            .striped(true)
            .show(ui, |ui| {
                key_value(ui, t!("class"), &info.class);
                key_value(ui, "Id", format!("#{}", info.id));
                attribute_rows(ui, own);
            });
    });
    if let Some(t) = &info.type_object {
        section(ui, fold, t!("type"), "type", |ui, _| {
            egui::Grid::new("type")
                .num_columns(2)
                .striped(true)
                .show(ui, |ui| {
                    key_value(ui, t!("class"), &t.class);
                    key_value(ui, "Id", format!("#{}", t.id));
                    attribute_rows(ui, of_type);
                });
        });
    }
    if !dimensions.is_empty() {
        section(ui, fold, t!("window-dimensions"), "dimensions", |ui, _| {
            egui::Grid::new("dimensions")
                .num_columns(3)
                .striped(true)
                .show(ui, |ui| {
                    for d in dimensions {
                        let tip = match &d.source {
                            Some(s) => t!("window-stated", s = s),
                            None => t!("window-measured").into(),
                        };
                        let label = crate::table::measure_label(d.measure);
                        let derived = d.source.is_none();
                        sourced_row(
                            ui,
                            (label, measure_key(d.measure)),
                            &d.text,
                            d.origin(),
                            derived,
                            &tip,
                        );
                    }
                });
        });
    }
    if let Some(room) = rec.map(|r| &r.room)
        && !(room.facts.is_empty() && room.linked.is_empty())
    {
        section(ui, fold, t!("window-space"), "room", |ui, _| {
            egui::Grid::new("room")
                .num_columns(3)
                .striped(true)
                .show(ui, |ui| {
                    for f in &room.facts {
                        let (label, tip) = (f.field.label(), f.field.hint());
                        sourced_row(
                            ui,
                            (label, f.field.key()),
                            &f.text,
                            f.origin,
                            f.deduced,
                            tip,
                        );
                    }
                });
            let n = room.linked.len();
            let what = if info.class.eq_ignore_ascii_case("IfcSpace") {
                t!("window-select-openings", count = n)
            } else {
                t!("window-select-spaces", count = n)
            };
            if n > 0 {
                select_linked = ui
                    .small_button(format!("{}  {what}", egui_phosphor::regular::CURSOR_CLICK))
                    .clicked();
            }
        });
    }
    if !info.location.is_empty() {
        section(ui, fold, t!("window-location"), "location", |ui, _| {
            for (depth, step) in info.location.iter().enumerate() {
                ui.label(format!(
                    "{}{}  ·  {}",
                    "   ".repeat(depth),
                    step.name.clone().unwrap_or_default(),
                    step.class
                ));
            }
        });
    }
    for (title, sets) in [
        ("Property Sets", &info.property_sets),
        (t!("window-quantities"), &info.quantity_sets),
    ] {
        if sets.is_empty() {
            continue;
        }
        section(ui, fold, title, title, |ui, fold| {
            for set in sets {
                let name = if set.from_type {
                    t!("window-from-type", set = set.name.as_str())
                } else {
                    set.name.clone()
                };
                section(ui, fold, name, set.id, |ui, _| {
                    egui::Grid::new(("pset", set.id))
                        .num_columns(2)
                        .striped(true)
                        .show(ui, |ui| {
                            for p in &set.properties {
                                property_row(ui, &set.name, "", p, 0);
                            }
                        });
                });
            }
        });
    }
    let mut list = |ui: &mut egui::Ui, title: &str, items: Vec<String>| {
        if !items.is_empty() {
            section(ui, fold, title, title, |ui, _| {
                for i in items {
                    ui.label(i);
                }
            });
        }
    };
    let thickness = |m: &String| display::show_in_parentheses("material_thickness", m);
    let materials = info.materials.iter().map(thickness).collect();
    list(ui, t!("window-materials"), materials);
    if let Some((whole, materials)) = &whole {
        section(ui, fold, t!("window-materials"), "materials", |ui, _| {
            whole_materials(ui, whole, materials);
        });
    }
    if !colors.is_empty() {
        section(ui, fold, t!("color"), "color", |ui, _| {
            color_rows(ui, colors)
        });
    }
    let mut list = |ui: &mut egui::Ui, title: &str, items: Vec<String>| {
        if !items.is_empty() {
            section(ui, fold, title, title, |ui, _| {
                for i in items {
                    ui.label(i);
                }
            });
        }
    };
    list(
        ui,
        t!("window-classifications"),
        info.classifications
            .iter()
            .map(|c| {
                [c.system.as_deref(), c.code.as_deref(), c.name.as_deref()]
                    .into_iter()
                    .flatten()
                    .collect::<Vec<_>>()
                    .join(" · ")
            })
            .collect(),
    );
    list(
        ui,
        t!("window-systems"),
        info.systems
            .iter()
            .map(|g| format!("{} · {}", g.name.clone().unwrap_or_default(), g.class))
            .collect(),
    );
    list(ui, "Layers", info.layers.clone());
    select_linked
}

/// The materials of the element that this one is part of, saying whose they
/// are.
fn whole_materials(ui: &mut egui::Ui, whole: &LocationStep, materials: &[String]) {
    let note = RichText::new(whole_note(whole)).small();
    ui.label(note.color(theme::text_dim()))
        .on_hover_text(t!("window-material-whole-tip"));
    for m in materials {
        ui.label(display::show_in_parentheses("material_thickness", m));
    }
}

/// The colors of the element, and who gives each one.
fn color_rows(ui: &mut egui::Ui, colors: &[ColorOrigin]) {
    for c in colors {
        ui.horizontal(|ui| {
            let (sw, _) = ui.allocate_exact_size(egui::Vec2::splat(12.0), Sense::hover());
            let radius = egui::CornerRadius::same(2);
            ui.painter().rect_filled(sw, radius, theme::rgba(c.bytes()));
            if let Some(name) = &c.name {
                ui.label(name);
            }
            let from = RichText::new(c.from.label()).small();
            ui.add(egui::Label::new(from.color(theme::text_dim())).truncate())
                .on_hover_text(t!("window-color-tip"));
        });
    }
}

/// "name | value" row of a two-column grid. What does not fit is cut with "…"
/// (full text on hover); the name uses at most half the width, so the value
/// always shows.
fn key_value(ui: &mut egui::Ui, key: &str, value: impl Into<egui::WidgetText>) -> egui::Response {
    let max = ui.max_rect().width() * 0.5;
    let text = egui::WidgetText::from(RichText::new(key).weak());
    let w = text
        .clone()
        .into_galley(
            ui,
            Some(egui::TextWrapMode::Extend),
            f32::INFINITY,
            egui::TextStyle::Body,
        )
        .size()
        .x
        .ceil();
    ui.allocate_ui_with_layout(
        egui::vec2(w.min(max), ui.spacing().interact_size.y),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.set_width(w.min(max));
            ui.add(egui::Label::new(text).truncate());
        },
    );
    let r = ui.add(egui::Label::new(value).truncate().sense(Sense::click()));
    ui.end_row();
    r
}

/// Where a value would be: nobody has to wonder whether it is missing.
const EMPTY: &str = "—";

fn nothing(ui: &mut egui::Ui) -> egui::Response {
    ui.label(RichText::new(EMPTY).color(theme::text_disabled()))
}

/// All the attributes, in the order of the standard, for a two-column grid.
/// What is missing and may not be is in red.
fn attribute_rows(ui: &mut egui::Ui, attributes: &[Attribute]) {
    for a in attributes {
        let p = &a.property;
        if a.required && a.is_empty() {
            let missing = RichText::new(EMPTY).color(theme::error()).strong();
            key_value(ui, &p.name, missing).on_hover_text(t!("window-attribute-missing"));
        } else {
            property_row(ui, "", "", p, 0);
        }
    }
}

/// Menu of a value: its unit, and copying what is on screen.
fn value_menu(ui: &mut egui::Ui, set: &str, name: &str, file: &str, shown: &str) {
    units_ui::unit_menu(ui, &[(set.to_owned(), name.to_owned())], file);
    let copy = format!("{}  {}", egui_phosphor::regular::COPY, t!("copy"));
    if ui.button(copy).clicked() {
        ui.ctx().copy_text(shown.to_owned());
        ui.close();
    }
}

/// `parent`: the property this one is a part of, as the table names it.
pub(super) fn property_row(ui: &mut egui::Ui, set: &str, parent: &str, p: &Property, depth: usize) {
    let name = match parent {
        "" => p.name.clone(),
        _ => format!("{parent}.{}", p.name),
    };
    let file = file_text(p);
    let shown = display::show(set, &name, &file);
    let value = match file.is_empty() && p.children.is_empty() {
        true => RichText::new(EMPTY).color(theme::text_disabled()),
        false => RichText::new(&*shown),
    };
    let mut r = key_value(ui, &format!("{}{}", "  ".repeat(depth), p.name), value);
    if shown != file {
        r = r.on_hover_text(t!("unit-in-file", value = &file));
    }
    if !file.is_empty() {
        r.context_menu(|ui| value_menu(ui, set, &name, &file, &shown));
    }
    for c in &p.children {
        property_row(ui, set, &name, c, depth + 1);
    }
}

fn failure_summary(ui: &mut egui::Ui, scene: &Scene) {
    for m in &scene.models {
        if m.failures.is_empty() {
            continue;
        }
        if scene.models.len() > 1 {
            ui.label(RichText::new(&m.name).strong());
        }
        let mut kinds: std::collections::BTreeMap<String, usize> = Default::default();
        for f in &m.failures {
            *kinds.entry(f.error.to_string()).or_default() += 1;
        }
        for (k, n) in kinds {
            ui.label(format!("{n} × {k}"));
        }
    }
}

/// Short readable time: "45 ms" below 1 s ("0.0 s" hid that), "1.3 s" above.
pub(super) fn fmt_duration(d: std::time::Duration) -> String {
    if d.as_secs_f64() < 1.0 {
        format!("{} ms", d.as_millis())
    } else {
        format!("{} s", number(d.as_secs_f64(), 1))
    }
}
