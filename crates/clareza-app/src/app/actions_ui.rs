//! The window as a place where the actions are performed ([`Bench`]). The core
//! does what is common to everyone; here is what only the window has: the
//! panels, the animation, the review and what has to be redone afterwards.

use std::path::PathBuf;

use clareza_clash::ClashKind;
use clareza_core::actions::{
    Action, Change, Edit, Exported, ModelEdit, Outcome, Pick, Place, Query, Reply, ReportAsk,
    Revision, ScriptRun, SessionFacts, Target,
};
use clareza_core::bench::{Bench, Seen};
use clareza_core::clean::Asked;
use clareza_core::draft::Picture;
use clareza_core::model_edits::ModelOps;
use clareza_core::project::Project;
use clareza_core::undo::{Moved, Touched};
use clareza_core::verify::Verification;
use clareza_core::work::{By, ModelWork};
use clareza_i18n::t;

use super::ClarezaApp;
use super::file_name;
use super::session_ui::THUMB_WIDTH;
use crate::colorize::ColorMode;
use crate::renderer::Shot;
use crate::scene::{ElemKey, ModelId};
use crate::session;

impl Bench for ClarezaApp {
    fn project(&self) -> &Project {
        &self.project
    }

    fn project_mut(&mut self) -> &mut Project {
        &mut self.project
    }

    fn author(&self) -> String {
        self.requested_author()
    }

    fn answer(&mut self, query: &Query) -> Outcome {
        self.answer_now(query)
    }

    fn results(&mut self) -> Verification {
        self.ensure_rules();
        self.results_now()
    }

    /// Starts checking; whoever asked waits in `ai_ui` or `script_ui`.
    fn check(&mut self) -> Outcome {
        if self.project.scene.is_empty() {
            return Err(t!("no-model-open").into());
        }
        if self.current_verification().is_none() {
            self.start_verification();
        }
        Ok(Reply::text(t!("act-checking")))
    }

    fn revision(&mut self) -> Result<Revision<'_>, String> {
        let why = if self.diff.is_pending(&self.project) {
            t!("compare-still-running")
        } else {
            t!("compare-not-open")
        };
        self.project.revision_found().ok_or_else(|| why.into())
    }

    fn clash_scene(&self) -> Option<u64> {
        self.clash.results_scene()
    }

    fn change_models(&mut self, edit: ModelEdit) -> Outcome {
        match self.project.by {
            By::Ai => self.propose_change(edit),
            By::Script | By::AiScript | By::Extension => self.queue_change(edit),
        }
    }

    fn try_out(&mut self, ops: ModelOps) -> Result<(), String> {
        self.build_review(ops)
    }

    fn end_trial(&mut self, work: ModelWork) -> bool {
        self.close_review(work)
    }

    fn drop_trial(&mut self) -> bool {
        self.drop_building()
    }

    fn open_files(
        &mut self,
        paths: Vec<PathBuf>,
        replace: bool,
        previous_of: Option<String>,
    ) -> Outcome {
        self.open_requested(paths, replace, previous_of)
    }

    fn write_report(&mut self, path: PathBuf, ask: ReportAsk) -> Outcome {
        self.start_report(path, &ask)
    }

    fn hard(&self) -> ClashKind {
        self.prefs.checks.hard()
    }

    /// In the background: `revision_changes` says when it is not ready.
    fn compare(&mut self, old: ModelId, new: ModelId) {
        self.compare_open(old, new);
    }

    fn end_comparing(&mut self) {
        self.end_comparison();
    }

    fn write_session(&mut self, path: PathBuf) -> Result<(), String> {
        if !self.can_save_session() {
            return Err(match self.is_opening() {
                true => t!("act-still-opening").into(),
                false => t!("no-model-open").into(),
            });
        }
        self.write_session_file(path)
    }

    fn unsaved(&self) -> Vec<&'static str> {
        self.session_facts().unsaved
    }

    fn close_ids(&mut self, at: usize) {
        self.remove_ids(at);
    }

    fn close_model(&mut self, id: ModelId) {
        self.remove_model(id);
    }

    /// In the background; whoever asked waits in `ai_ui`.
    fn reload(&mut self, models: Vec<ModelId>) -> Outcome {
        self.ai.unread.clear();
        let ctx = self.ctx.clone();
        for id in models {
            self.reload_model(id, &ctx);
        }
        Ok(Reply::text(""))
    }

    fn models_arranged(&mut self, moved: Moved) {
        self.models_recolored();
        self.align_notice = None;
        self.checks = None;
        if moved != Moved::No {
            self.diff.outdated();
            self.realign_refit |= moved == Moved::Realigned;
            self.apply_alignment();
        }
    }

    fn write_cleaned(&mut self, path: PathBuf, asked: Asked) -> Outcome {
        self.start_cleaning(path, asked)
    }

    /// The 3D view as it is on screen, without panels or dimensions.
    fn capture(&mut self, width: u32) -> Outcome {
        if self.project.scene.is_empty() {
            return Err(t!("no-model-open").into());
        }
        let rs = (self.issues.gpu.clone()).ok_or(t!("act-no-3d"))?;
        self.sync_gpu(&rs);
        let rect = self.viewport_rect;
        let aspect = rect.width() / rect.height();
        // With no frame on screen yet, there is no aspect ratio.
        let aspect = if rect.is_positive() && aspect.is_finite() {
            aspect.clamp(0.5, 3.0)
        } else {
            16.0 / 9.0
        };
        let size = [width, (width as f32 / aspect).round() as u32];
        let shot = Shot {
            view_proj: self.project.camera.view_proj(aspect),
            eye: self.project.camera.eye(),
            ghost_alpha: self.prefs.view.ghost_alpha,
            inside: self.project.camera.first_person,
            background: self.prefs.view.background,
            clip_planes: &self.project.section.active_planes(),
            strokes: Some(size[1] as f32 / rect.height().max(1.0)),
        };
        let png = (self.renderer.as_ref())
            .and_then(|r| r.snapshot(&rs, size, &shot))
            .and_then(|rgba| session::encode_png(size[0], size[1], &rgba))
            .ok_or(t!("act-no-image"))?;
        let mut reply = Reply::text(t!("act-shot", w = size[0], h = size[1]));
        reply.image = Some(png);
        Ok(reply)
    }

    fn save_models(&mut self, names: Option<Vec<String>>) -> Outcome {
        self.save_requested(names)
    }

    fn run_code(&mut self, run: ScriptRun) -> Outcome {
        self.run_requested(run)
    }

    fn code_result(&mut self) -> Outcome {
        self.result_requested()
    }

    /// Rotates gradually, around what is on screen.
    fn look(&mut self, change: &Change) -> Option<Reply> {
        let Change::Look(v) = change else {
            return None;
        };
        let mut to = self.project.camera.clone();
        to.set_view(*v);
        (self.view_cube).go_to(&self.project.camera, to.yaw, to.pitch, &self.ctx);
        let text = t!("act-view", name = v.label().to_lowercase());
        Some(Reply::text(text))
    }

    fn aspect(&self) -> f64 {
        let r = self.viewport_rect;
        f64::from(r.width() / r.height().max(1.0))
    }

    /// Without capturing the window, which may be minimized.
    fn thumbnail(&mut self) -> Option<Vec<u8>> {
        self.capture(THUMB_WIDTH as u32).ok()?.image
    }

    fn add_pictures(&mut self, pictures: Vec<Picture>) {
        self.issues.shots.extend(pictures);
    }

    fn draw_pictures(&mut self) {
        self.render_shots(None);
    }

    fn may_edit(&self, edit: &Edit) -> Result<(), String> {
        let of_clashes = matches!(
            edit,
            Edit::Test(_) | Edit::SuggestTests | Edit::ClearClashes(_)
        );
        if of_clashes && self.clash.is_running() {
            return Err(t!("act-clash-running").into());
        }
        Ok(())
    }

    /// The models already have what the person has not accepted yet.
    fn may_export(&self, what: &Exported) -> Result<(), String> {
        let of_models = !matches!(what, Exported::Issues { .. } | Exported::Rules(_));
        if of_models && self.edit.review.is_some() {
            return Err(t!("ai-decide-first").into());
        }
        Ok(())
    }

    /// A reload in progress would replace the model and take the edit with it.
    fn may_change_models(&self, ops: &ModelOps) -> Result<(), String> {
        let reloading = |id| self.loading.iter().any(|l| l.replaces == Some(id));
        match (ops.iter())
            .find_map(|(id, _)| self.project.scene.model(*id).filter(|_| reloading(*id)))
        {
            Some(m) => Err(t!("edit-reloading", name = m.name)),
            None => Ok(()),
        }
    }

    fn may_change_loaded(&self) -> Result<(), String> {
        if self.edit.review.is_some() {
            return Err(t!("ai-decide-first").into());
        }
        if self.is_opening() || self.revisions.is_waiting() {
            return Err(t!("act-still-opening").into());
        }
        Ok(())
    }

    /// The AI only undoes what it did itself.
    fn may_undo(&mut self) -> Result<(), String> {
        if self.edit.review.is_some() {
            return Err(t!("act-undo-pending").into());
        }
        if !self.ai.take_own(|n| self.project.steps.is_last(n)) {
            return Err(t!("act-not-yours").into());
        }
        Ok(())
    }

    fn may_queue(&self) -> Result<(), String> {
        match self.edit.review.as_ref().filter(|r| !r.is_building()) {
            Some(r) => Err(r.held().into()),
            None => Ok(()),
        }
    }

    fn view_changed(&mut self, change: &Change, was: &Seen) {
        if was.colors != self.project.colors {
            self.color_dirty = true;
            if [&was.colors, &self.project.colors].contains(&&ColorMode::ByDiff) {
                // The previous revision only appears in the comparison colors.
                self.sync_model_visibility();
            }
        }
        match change {
            // The focused clash only has its own color in X-Ray.
            Change::Xray(_) => self.color_dirty = true,
            Change::Select { .. } => self.info = self.info_of(self.project.view.primary),
            _ if was.primary != self.project.view.primary => {
                self.info = self.info_of(self.project.view.primary)
            }
            _ => {}
        }
    }

    fn before_going_back(&mut self) {
        if self.walking() {
            self.stop_walking();
        }
    }

    fn went_back(&mut self) {
        self.view_cube.stop();
        self.active_view = None;
        self.color_dirty = true;
        self.sync_model_visibility();
    }

    /// The panels follow.
    fn show_place(&mut self, place: &Place) -> Option<String> {
        match place {
            Place::Element(key) => self.goto_element(*key),
            Place::Clash { id, isolate } => self.focus_clash(*id, *isolate),
            Place::Change(i) => self.focus_change(*i),
            Place::View(guid) => return self.restore_viewpoint(guid),
            Place::Issue { guid, view } => return self.go_to_issue_view(guid, *view),
        }
        None
    }

    fn before_step(&mut self) {
        self.rules.before_undo(&self.project.rules);
    }

    fn stepped(&mut self, touched: &Touched) {
        self.refresh_after(touched);
    }

    fn walked(&mut self, label: &str, forward: bool) {
        // The points given may be where the model no longer is.
        self.align_points = None;
        self.edit.set_notice(if forward {
            t!("window-redone", label = label)
        } else {
            t!("window-undone", label = label)
        });
    }

    fn walk_failed(&mut self, why: String) {
        self.error = Some(why);
    }

    fn elements_moved(&mut self) {
        let compared = self.project.compare.map(|c| [c.old, c.new]);
        for id in compared.into_iter().flatten() {
            self.diff.model_reloaded(id, &mut self.project);
        }
        self.after_scene_change();
        self.refresh_section_bounds();
    }

    fn models_changed(&mut self) {
        self.after_metadata_edit();
    }

    fn issues_changed(&mut self) {
        self.issues.dirty = true;
    }

    fn rules_changed(&mut self) {
        self.rules.changed();
    }

    fn view_kept(&mut self, guid: &str) {
        self.active_view = Some(guid.to_owned());
    }

    fn kept_by_ai(&mut self, step: u64) {
        self.ai_made([step]);
    }

    fn kept_by_script(&mut self, by: By, step: Option<u64>) {
        if by == By::AiScript {
            self.ai_script_made(step);
        }
    }
}

impl ClarezaApp {
    /// The color or the discipline of a model changed.
    pub(super) fn models_recolored(&mut self) {
        if matches!(
            self.project.colors,
            ColorMode::ByModel | ColorMode::ByDiscipline
        ) {
            self.color_dirty = true;
        }
    }

    /// Change requested by a button: the response is what appears on screen.
    pub(super) fn run(&mut self, change: Change) {
        let _ = self.act(Action::View(change));
    }

    // ------------------------------------------------------------- query

    /// The last check, if still valid; otherwise, what each panel has now.
    fn results_now(&self) -> Verification {
        match self.current_verification() {
            Some(v) => v.clone(),
            None => self.collect_results(),
        }
    }

    fn answer_now(&mut self, query: &Query) -> Outcome {
        if matches!(query, Query::Legend(_)) && self.color_dirty {
            self.color_scheme = self.compute_active_colors();
        }
        if matches!(query, Query::Revision { .. }) && self.diff.is_pending(&self.project) {
            return Err(t!("act-comparing-still").into());
        }
        // It may have changed within this same request.
        self.ensure_rules();
        let results = query.needs_results().then(|| self.results_now());
        let stale = self.clash_round_needed();
        let session = self.session_facts();
        (self.project).answer_with(query, session, &self.color_scheme, results.as_ref(), stale)
    }

    pub(super) fn session_facts(&self) -> SessionFacts {
        let mut busy: Vec<String> = (self.loading.iter())
            .map(|l| t!("act-busy-reading", name = file_name(&l.path)))
            .collect();
        for (on, what) in [
            (self.realign_pending, t!("act-busy-alignment")),
            (self.integrity.is_running(), t!("act-busy-integrity")),
            (self.ids.is_running(), "IDS"),
            (self.clash.is_running(), t!("act-busy-clashes")),
            (
                self.diff.is_running() || self.diff.is_pending(&self.project),
                t!("act-busy-comparison"),
            ),
            (self.verify.is_running(), t!("act-busy-checks")),
            (self.script.is_running(), t!("act-busy-script")),
        ] {
            if on {
                busy.push(what.into());
            }
        }
        let unsaved = [
            (
                self.edit.has_unsaved(&self.project.edits),
                t!("act-unsaved-ifc"),
            ),
            (self.has_unsaved_issues(), t!("act-unsaved-issues")),
            (self.has_unsaved_rules(), t!("act-unsaved-rules")),
            (self.project.steps.is_unsaved(), t!("act-unsaved-others")),
            (self.project.has_dropped(), t!("act-unsaved-files")),
        ];
        let mut facts = self.project.session_facts_with(unsaved, busy);
        facts.model_change = self.ai.last_change.clone();
        facts
    }

    // ------------------------------------------------- shortcuts for the buttons

    pub(super) fn set_color_mode(&mut self, mode: ColorMode) {
        if self.project.colors != mode {
            self.run(Change::Color(mode));
        }
    }

    /// Selects by tree node: the element itself and everything below it.
    pub(super) fn select_node(&mut self, key: ElemKey, additive: bool) {
        if additive && let Some(i) = self.project.scene.global_of(key) {
            self.toggle_selected(i);
            return;
        }
        // With nothing in 3D, there is nothing to add to the selection.
        if additive && !self.project.view.selected.is_empty() {
            return;
        }
        // Only the item itself, even if it has nothing to show in 3D: its
        // contents would send the editing to the batch.
        let own = self.project.scene.global_of(key).into_iter().collect();
        self.run(Change::Select {
            target: Target::Items(own),
            pick: Pick::Replace,
            primary: Some(key),
        });
    }

    pub(super) fn select_geometry(&mut self, index: Option<usize>, additive: bool) {
        match index {
            Some(i) if additive => self.toggle_selected(i),
            Some(i) => self.select_many(&[i]),
            None => {
                self.leave_clash();
                self.leave_change_focus();
                self.select_many(&[]);
            }
        }
        if let Some(key) = index.and_then(|i| self.project.scene.key_of(i)) {
            self.reveal_in_tree = Some(key);
        }
    }

    /// Ctrl+click.
    fn toggle_selected(&mut self, i: usize) {
        self.run(Change::Select {
            target: Target::Items(vec![i]),
            pick: Pick::Toggle,
            primary: None,
        });
    }

    pub(super) fn select_many(&mut self, indices: &[usize]) {
        self.run(Change::Select {
            target: indices.into(),
            pick: Pick::Replace,
            primary: None,
        });
    }

    /// Everything in a group. `additive` (Ctrl+click): added to the selection
    /// or, if all of it is already there, removed.
    pub(super) fn select_group(&mut self, indices: &[usize], additive: bool) {
        let selected = &self.project.view.selected;
        let pick = match additive {
            false => Pick::Replace,
            true if indices.iter().all(|i| selected.contains(i)) => Pick::Toggle,
            true => Pick::Add,
        };
        self.run(Change::Select {
            target: indices.into(),
            pick,
            primary: None,
        });
    }

    pub(super) fn hide_selection(&mut self) {
        self.run(Change::Hide(Target::Selection));
    }

    pub(super) fn hide_elements(&mut self, indices: &[usize]) {
        self.run(Change::Hide(indices.into()));
    }

    pub(super) fn isolate_selection(&mut self) {
        self.run(Change::Isolate {
            target: Target::Selection,
            reveal: false,
        });
    }

    pub(super) fn isolate_elements(&mut self, indices: &[usize]) {
        self.run(Change::Isolate {
            target: indices.into(),
            reveal: false,
        });
    }

    /// Isolates the results of a check, which have to appear even if their
    /// model is turned off, and frames them.
    pub(super) fn isolate_results(&mut self, indices: &[usize]) {
        self.run(Change::Isolate {
            target: indices.into(),
            reveal: true,
        });
        self.fit_indices(indices);
    }

    pub(super) fn fit_all(&mut self) {
        self.run(Change::Frame(None));
    }

    /// With nothing selected (or only what has no geometry), frames everything.
    pub(super) fn fit_selection(&mut self) {
        if self
            .act(Action::View(Change::Frame(Some(Target::Selection))))
            .is_err()
        {
            self.fit_all();
        }
    }

    pub(super) fn fit_indices(&mut self, indices: &[usize]) {
        self.run(Change::Frame(Some(indices.into())));
    }

    pub(super) fn go_to(&mut self, place: Place) {
        let _ = self.act(Action::Go(place));
    }
}
