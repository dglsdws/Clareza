//! `.clz` session (open and save) and viewpoints (Views tab).

use clareza_core::actions::{FileKind, Place, shown};
use clareza_core::bench::view_note;
use clareza_core::project::Missing;
use clareza_i18n::{NAME, t};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use clareza_core::locate::{Found, locate, same_file, server_of};
use clareza_core::saved::SavedSession;
use clareza_core::undo::Change;
use eframe::egui::{self, Align, CornerRadius, Layout, RichText, Ui, vec2};
use egui_phosphor::regular as icon;
use glam::Vec3;

use super::background::{Job, Poll};
use super::changed_ui::Saving;
use super::navigator::{empty_state, icon_button};
use super::undo_ui::quoted;
use super::{ClarezaApp, file_name};
use crate::measure::MeasureState;
use crate::scene::LoadedModel;
use crate::session::{self, SessionFile, Viewpoint};
use crate::theme;

/// Maximum width of the saved thumbnail (pixels).
pub(super) const THUMB_WIDTH: usize = 320;

/// Thumbnails of the saved views already sent to the GPU, by GUID. `None`: it
/// could not be read, don't try again.
#[derive(Default)]
pub(super) struct ViewThumbs(HashMap<String, Option<egui::TextureHandle>>);

impl ViewThumbs {
    pub fn clear(&mut self) {
        self.0.clear();
    }

    fn put(&mut self, guid: &str, size: [usize; 2], rgba: &[u8], ctx: &egui::Context) {
        let image = egui::ColorImage::from_rgba_unmultiplied(size, rgba);
        let name = format!("view-{guid}");
        let texture = ctx.load_texture(name, image, egui::TextureOptions::LINEAR);
        self.0.insert(guid.to_owned(), Some(texture));
    }

    fn of(&mut self, v: &Viewpoint, ctx: &egui::Context) -> Option<&egui::TextureHandle> {
        if !self.0.contains_key(&v.guid) {
            let decoded = (v.snapshot.as_deref())
                .and_then(session::base64_decode)
                .and_then(|png| session::decode_image(&png));
            match decoded {
                Some((w, h, rgba)) => self.put(&v.guid, [w, h], &rgba, ctx),
                None => _ = self.0.insert(v.guid.clone(), None),
            }
        }
        self.0.get(&v.guid)?.as_ref()
    }
}

/// Finished thumbnail: (view guid, PNG, width, height, RGBA).
pub(super) type Snapshot = (String, Vec<u8>, usize, usize, Vec<u8>);

/// Session being opened: the models enter the scene in the saved order (the
/// first one defines the origin), after all of them have been read.
pub(super) struct PendingSession {
    path: PathBuf,
    file: SessionFile,
    slots: Vec<Slot>,
    /// Where each IDS file is.
    ids: Vec<Option<PathBuf>>,
    /// Looking for the files: position (models, then IDS) and what was found.
    search: Option<Job<Vec<(usize, Found)>>>,
    search_began: Instant,
    /// Files on computers that need the user's permission.
    elsewhere: Vec<(usize, String)>,
    /// Allowed only for this opening.
    allowed: Vec<String>,
    /// "Don't ask again", in the dialog.
    remember: bool,
    /// Models that leave the session, by position.
    dropped: Vec<usize>,
}

impl PendingSession {
    #[cfg(test)]
    pub fn is_searching(&self) -> bool {
        self.search.is_some()
    }

    /// Places where file `n` can be.
    fn places(&self, n: usize) -> Vec<PathBuf> {
        let dir = self.path.parent().map(Path::to_path_buf);
        let dir = dir.unwrap_or_default();
        match n.checked_sub(self.file.models.len()) {
            None => session::model_candidates(&self.file.models[n], &dir),
            Some(i) => session::path_candidates(&self.file.ids_files[i], &dir),
        }
    }

    fn name(&self, n: usize) -> String {
        let path = match n.checked_sub(self.file.models.len()) {
            None => &self.file.models[n].path,
            Some(i) => &self.file.ids_files[i].path,
        };
        file_name(Path::new(path))
    }
}

enum Slot {
    Loading,
    Ready(Box<LoadedModel>),
    Missing,
    Failed(String),
    Skipped,
}

impl ClarezaApp {
    /// Opens files that were chosen, dragged in or passed on the command line:
    /// a session replaces everything; `.ids` files go into the check; IFCs go
    /// into the scene, along with those already open.
    pub(super) fn open_paths(&mut self, paths: Vec<PathBuf>, ctx: &egui::Context) {
        if paths.is_empty() {
            return;
        }
        let paths = self.expand_folders(paths);
        if paths.is_empty() {
            return;
        }
        self.guarded(super::discard::Discard::OpenPaths(paths), ctx);
    }

    /// A folder becomes the IFC/IFCZIP/IDS files in it (no subfolders).
    fn expand_folders(&mut self, paths: Vec<PathBuf>) -> Vec<PathBuf> {
        let mut out = Vec::new();
        for p in paths {
            if !p.is_dir() {
                out.push(p);
                continue;
            }
            let mut found: Vec<PathBuf> = std::fs::read_dir(&p)
                .into_iter()
                .flatten()
                .flatten()
                .map(|e| e.path())
                .filter(|f| {
                    f.is_file()
                        && f.extension().is_some_and(|e| {
                            ["ifc", "ifczip", "ids"]
                                .iter()
                                .any(|x| e.eq_ignore_ascii_case(x))
                        })
                })
                .collect();
            if found.is_empty() {
                self.error = Some(t!("session-empty-folder", file = file_name(&p)));
            }
            found.sort();
            out.extend(found);
        }
        out
    }

    /// [`Self::open_paths`] after confirming that edits can be discarded.
    pub(super) fn open_paths_now(&mut self, paths: Vec<PathBuf>, ctx: &egui::Context) {
        if let Some(s) = paths.iter().find(|p| FileKind::Session.is(p)).cloned() {
            // Only one session at a time; the rest (IFC/IDS) goes in after it.
            let rest: Vec<PathBuf> = paths
                .into_iter()
                .filter(|p| !FileKind::Session.is(p))
                .collect();
            self.open_session(s, ctx);
            if self.pending_session.is_some() {
                self.queued_paths = rest;
            } else if !rest.is_empty() {
                self.open_paths_now(rest, ctx);
            }
            return;
        }
        let (ids_paths, model_paths): (Vec<_>, Vec<_>) =
            paths.into_iter().partition(|p| FileKind::Ids.is(p));
        if !ids_paths.is_empty() {
            self.load_ids_paths(ids_paths);
        }
        let (bcf_paths, model_paths): (Vec<_>, Vec<_>) = model_paths
            .into_iter()
            .partition(|p| FileKind::Issues.is(p));
        if !bcf_paths.is_empty() {
            self.import_bcf(bcf_paths, "");
        }
        let mut again = Vec::new();
        for path in model_paths {
            if self.is_open(&path) {
                again.push(file_name(&path));
            } else {
                self.start_loading(path, ctx);
            }
        }
        // A second copy would clash with the first one.
        if let Some(file) = again.first() {
            self.error = Some(t!("session-already-open", n = again.len(), file = file));
        }
    }

    /// This file is a model that is already here, or on its way.
    pub(super) fn is_open(&self, path: &Path) -> bool {
        let name = |p: &Path| p.file_name().map(|n| n.to_string_lossy().to_lowercase());
        let wanted = name(path);
        (self.project.scene.models.iter().map(|m| &*m.path))
            .chain(self.loading.iter().map(|l| &*l.path))
            // Looking at the disk is slow in a folder of the network.
            .any(|p| name(p) == wanted && same_file(p, path))
            || self.revisions.holds(path)
    }

    // ------------------------------------------------------------- session

    pub(super) fn open_session(&mut self, path: PathBuf, ctx: &egui::Context) {
        let file = match session::read(&path) {
            Ok(f) => f,
            Err(e) => {
                self.error = Some(format!("{}: {e}", file_name(&path)));
                return;
            }
        };
        self.close_all();
        self.clear_ids();
        let (models, ids) = (file.models.len(), file.ids_files.len());
        self.pending_session = Some(PendingSession {
            allowed: server_of(&path).into_iter().collect(),
            path,
            file,
            slots: (0..models).map(|_| Slot::Loading).collect(),
            ids: vec![None; ids],
            search: None,
            search_began: Instant::now(),
            elsewhere: Vec::new(),
            remember: false,
            dropped: Vec::new(),
        });
        self.search_session_files((0..models + ids).collect(), ctx);
    }

    /// Looks for the files in the background: a computer that does not answer
    /// takes a long time.
    fn search_session_files(&mut self, which: Vec<usize>, ctx: &egui::Context) {
        let Some(p) = &mut self.pending_session else {
            return;
        };
        let places: Vec<_> = which.iter().map(|&n| p.places(n)).collect();
        let allowed = [&p.allowed[..], &self.prefs.servers].concat();
        p.search_began = Instant::now();
        p.search = Some(Job::start(ctx, move || {
            let found = locate(&places, &allowed);
            which.into_iter().zip(found).collect()
        }));
    }

    pub(super) fn poll_session_search(&mut self, ctx: &egui::Context) {
        let Some(p) = &mut self.pending_session else {
            return;
        };
        let found = match p.search.as_ref().map(Job::poll) {
            None | Some(Poll::Waiting) => return,
            Some(Poll::Ready(found)) => found,
            Some(Poll::Crashed) => {
                let all = p.slots.len() + p.ids.len();
                (0..all).map(|n| (n, Found::Missing)).collect()
            }
        };
        p.search = None;
        let mut load = Vec::new();
        for (n, found) in found {
            match (found, n.checked_sub(p.slots.len())) {
                (Found::At(path), None) => load.push((n, path)),
                (Found::At(path), Some(i)) => p.ids[i] = Some(path),
                (Found::Missing, None) => p.slots[n] = Slot::Missing,
                (Found::Missing, Some(_)) => {}
                (Found::Elsewhere(server), _) => p.elsewhere.push((n, server)),
            }
        }
        for (n, path) in load {
            self.spawn_load(path, None, Some(n), ctx);
        }
        self.try_finish_session();
    }

    /// Shows that the search is taking long, with a way out.
    pub(super) fn search_dialog(&mut self, ctx: &egui::Context) {
        /// Below this it would only flash on the screen.
        const PATIENCE: Duration = Duration::from_millis(700);
        let Some(p) = (self.pending_session.as_ref()).filter(|p| p.search.is_some()) else {
            return;
        };
        let elapsed = p.search_began.elapsed();
        if elapsed < PATIENCE {
            ctx.request_repaint_after(PATIENCE - elapsed);
            return;
        }
        let modal = egui::Modal::new(egui::Id::unique("clareza-search"));
        let cancel = modal.show(ctx, |ui| {
            ui.set_width(380.0);
            ui.horizontal(|ui| {
                ui.spinner();
                ui.heading(t!("session-search"));
            });
            ui.label(t!("session-search-note"));
            ui.add_space(8.0);
            let right = Layout::right_to_left(Align::Center);
            (ui.with_layout(right, |ui| ui.button(t!("session-cancel-open")).clicked())).inner
        });
        if cancel.inner {
            self.cancel_session();
        }
    }

    /// Asks before contacting other computers named by the session.
    pub(super) fn servers_dialog(&mut self, ctx: &egui::Context) {
        let Some(p) = (self.pending_session.as_mut()).filter(|p| !p.elsewhere.is_empty()) else {
            return;
        };
        let mut servers: Vec<(String, Vec<String>)> = Vec::new();
        for (n, server) in &p.elsewhere {
            let name = p.name(*n);
            match servers.iter_mut().find(|(s, _)| s == server) {
                Some((_, names)) => names.push(name),
                None => servers.push((server.clone(), vec![name])),
            }
        }
        let session_name = file_name(&p.path);
        let (mut allow, mut skip, mut cancel) = (false, false, false);
        egui::Modal::new(egui::Id::unique("clareza-servers")).show(ctx, |ui| {
            ui.set_width(460.0);
            ui.heading(format!("{}  {}", icon::WARNING, t!("session-servers")));
            ui.label(t!("session-servers-note", session_name = session_name));
            ui.add_space(6.0);
            let area = egui::ScrollArea::vertical().max_height(220.0);
            area.show(ui, |ui| {
                for (server, names) in &servers {
                    let server = shown(Path::new(server));
                    // The end of the name is what says whose it is.
                    ui.add(egui::Label::new(RichText::new(server).strong()).wrap());
                    let names = shown(Path::new(&names.join(", ")));
                    let names = RichText::new(names).small().color(theme::text_dim());
                    ui.add(egui::Label::new(names).truncate());
                    ui.add_space(4.0);
                }
            });
            ui.checkbox(&mut p.remember, t!("session-servers-remember"));
            ui.add_space(8.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                allow = ui.button(t!("session-servers-allow")).clicked();
                skip = ui.button(t!("session-servers-skip")).clicked();
                cancel = ui.button(t!("session-cancel-open")).clicked();
            });
        });
        if cancel {
            self.cancel_session();
        } else if allow || skip {
            let elsewhere = std::mem::take(&mut p.elsewhere);
            if skip {
                for (n, _) in elsewhere {
                    if let Some(s) = p.slots.get_mut(n) {
                        *s = Slot::Skipped;
                    }
                }
                self.try_finish_session();
                return;
            }
            let servers = servers.into_iter().map(|(s, _)| s);
            if p.remember {
                self.prefs.servers.extend(servers);
                self.prefs.servers.sort();
                self.prefs.servers.dedup();
            } else {
                p.allowed.extend(servers);
            }
            let which = elsewhere.into_iter().map(|(n, _)| n).collect();
            self.search_session_files(which, ctx);
        }
    }

    fn cancel_session(&mut self) {
        self.pending_session = None;
        self.loading.retain(|l| l.slot.is_none());
    }

    /// Reading of a session model finished.
    pub(super) fn session_model_loaded(
        &mut self,
        slot: usize,
        result: Result<LoadedModel, String>,
    ) {
        if let Some(p) = &mut self.pending_session
            && let Some(s) = p.slots.get_mut(slot)
        {
            *s = match result {
                Ok(m) => Slot::Ready(Box::new(m)),
                Err(e) => Slot::Failed(e),
            };
        }
        self.try_finish_session();
    }

    /// With all models read (or set aside), builds the scene.
    fn try_finish_session(&mut self) {
        let done = self.pending_session.as_ref().is_some_and(|p| {
            p.search.is_none()
                && p.elsewhere.is_empty()
                && (p.slots.iter())
                    .all(|s| matches!(s, Slot::Ready(_) | Slot::Failed(_) | Slot::Skipped))
        });
        if !done {
            return;
        }
        let Some(PendingSession {
            path,
            file,
            slots,
            ids,
            dropped,
            ..
        }) = self.pending_session.take()
        else {
            return;
        };
        let mut problems = Vec::new();
        let mut missing = Vec::new();
        let name_of = |p: &str| file_name(Path::new(p));
        // Position in the session → open model.
        let mut opened = Vec::new();
        for (i, (slot, m)) in slots.into_iter().zip(&file.models).enumerate() {
            match slot {
                Slot::Ready(loaded) => {
                    self.add_model(*loaded);
                    if let Some(id) = self.project.scene.models.last().map(|e| e.id) {
                        m.restore(&mut self.project.scene, id, file.align_mode);
                        opened.push(Some(id));
                        continue;
                    }
                }
                Slot::Failed(err) => {
                    problems.push(format!("{}: {err}", m.path));
                    missing.push(Missing {
                        name: name_of(&m.path),
                        why: err,
                    });
                }
                // Taken out by the user: nothing to tell.
                Slot::Skipped if dropped.contains(&i) => {}
                Slot::Missing | Slot::Skipped | Slot::Loading => {
                    problems.push(t!("session-problem-not-opened", path = m.path.as_str()));
                    missing.push(Missing {
                        name: name_of(&m.path),
                        why: t!("session-not-opened").into(),
                    });
                }
            }
            opened.push(None);
        }

        // Saved alignment and adjustments; then the clip and the camera.
        self.project.scene.align_mode = file.align_mode;
        self.realign_refit = false;
        self.apply_alignment();
        if let Some(c) = &file.compare {
            self.restore_comparison(c, &opened);
        }
        self.sync_model_visibility();
        if let Some((lo, hi)) = self.project.scene.geometry.bounds() {
            self.project
                .section
                .reset_to_bounds(Vec3::from(lo), Vec3::from(hi));
            self.fit_all();
        }

        let mut ids_to_load = Vec::new();
        let mut lost_ids = Vec::new();
        for (p, found) in file.ids_files.iter().zip(ids) {
            match found {
                Some(found) => ids_to_load.push((found, p)),
                None => {
                    problems.push(t!("session-problem-ids", path = p.path.as_str()));
                    lost_ids.push(p.clone());
                    missing.push(Missing {
                        name: name_of(&p.path),
                        why: t!("session-ids-not-found").into(),
                    });
                }
            }
        }
        if !ids_to_load.is_empty() {
            let layout = self.dock.layout.clone();
            self.load_ids_paths(ids_to_load.iter().map(|(at, _)| at.clone()).collect());
            // One that could not be read.
            let read = |at: &PathBuf| self.project.ids.iter().any(|f| f.path == *at);
            let unread = ids_to_load.iter().filter(|(at, _)| !read(at));
            lost_ids.extend(unread.map(|(_, p)| (*p).clone()));
            self.dock.layout = layout;
            self.ensure_ids_reports();
        }
        self.project.take_from(&file);
        self.project.sets.retain(|s| !s.elements.is_empty());
        self.view_thumbs.clear();
        self.project.missing = missing;
        self.report.options = file.report.clone();
        self.issues.list_replaced();
        self.set_unit_choices(file.units.clone());
        self.project.rule_results.clear();
        self.rules.reset();
        self.clash.matrix_initialized =
            !self.project.tests.is_empty() || self.project.clash_round > 0;
        self.clash.dirty = false;
        // The session's disciplines are the starting point, not a change.
        self.clash.disc_snapshot = None;
        self.clash.active_clash = None;
        self.rebind_clashes();
        self.set_color_mode(file.color_mode.clone());
        self.color_dirty = true;
        if let Some(vp) = &file.current_view {
            session::restore(
                vp,
                &self.project.scene,
                &mut self.project.view,
                &mut self.project.camera,
                &mut self.project.section,
            );
            self.info = self.info_of(self.project.view.primary);
        }
        // Opening the session is not a view change.
        self.project.previous.clear();
        self.project.steps.clear();
        let dropped = dropped.into_iter().map(|i| file.models[i].path.clone());
        let dropped: Vec<String> = dropped.collect();
        self.project.session = Some(SavedSession::new(path, file, opened, lost_ids));
        for path in dropped {
            self.project.drop_left_out(&path);
        }
        if !problems.is_empty() {
            self.error = Some(t!("session-opened-without", problems = problems.join("; ")));
        }
    }

    /// Session files the user needs to locate, when that is all that's missing.
    pub(super) fn session_missing(&self) -> Vec<String> {
        let Some(p) = &self.pending_session else {
            return Vec::new();
        };
        if !p.elsewhere.is_empty() {
            return p.elsewhere.iter().map(|(n, _)| p.name(*n)).collect();
        }
        if p.search.is_some() || p.slots.iter().any(|s| matches!(s, Slot::Loading)) {
            return Vec::new();
        }
        (p.slots.iter().zip(&p.file.models))
            .filter(|(s, _)| matches!(s, Slot::Missing))
            .map(|(_, m)| file_name(Path::new(&m.path)))
            .collect()
    }

    /// Asks where the session models that were not found are.
    pub(super) fn missing_models_dialog(&mut self, ctx: &egui::Context) {
        let Some(p) = (self.pending_session.as_ref()).filter(|p| p.elsewhere.is_empty()) else {
            return;
        };
        let missing: Vec<(usize, String, String)> = p
            .slots
            .iter()
            .enumerate()
            .filter(|(_, s)| matches!(s, Slot::Missing))
            .map(|(i, _)| {
                let m = &p.file.models[i];
                let name = Path::new(&m.path)
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| m.path.clone());
                (i, name, m.absolute.clone())
            })
            .collect();
        if missing.is_empty() {
            return;
        }
        let session_name = file_name(&p.path);
        let dir = p.path.parent().map(Path::to_path_buf);
        let (mut locate, mut skip, mut drop, mut cancel) = (None, None, None, false);
        egui::Modal::new(egui::Id::unique("clareza-missing-models")).show(ctx, |ui| {
            ui.set_width(560.0);
            ui.heading(format!("{}  {}", icon::WARNING, t!("session-missing")));
            ui.label(t!("session-missing-note", session_name = session_name));
            ui.add_space(6.0);
            for (i, name, abs) in &missing {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(270.0);
                        ui.add(egui::Label::new(RichText::new(name).strong()).truncate());
                        ui.add(
                            egui::Label::new(RichText::new(abs).small().color(theme::text_dim()))
                                .truncate(),
                        );
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let button = ui.button(t!("session-drop"));
                        if button.on_hover_text(t!("session-drop-tip")).clicked() {
                            drop = Some(*i);
                        }
                        let button = ui.button(t!("session-ignore"));
                        if button.on_hover_text(t!("session-ignore-tip")).clicked() {
                            skip = Some(*i);
                        }
                        if ui
                            .button(format!("{}  {}", icon::FOLDER_OPEN, t!("session-locate")))
                            .clicked()
                        {
                            locate = Some((*i, name.clone()));
                        }
                    });
                });
                ui.separator();
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button(t!("session-cancel-open")).clicked() {
                    cancel = true;
                }
            });
        });

        if cancel {
            self.cancel_session();
            return;
        }
        if let Some((i, name)) = locate {
            let dlg = super::dialog_at(dir.as_deref())
                .set_title(t!("session-locate-title", name = name))
                .add_filter(t!("ifc-models"), &["ifc", "ifczip", "IFC", "IFCZIP"]);
            if let Some(path) = dlg.pick_file() {
                if let Some(p) = &mut self.pending_session {
                    p.slots[i] = Slot::Loading;
                }
                self.spawn_load(path, None, Some(i), ctx);
            }
        }
        if let Some(i) = skip.or(drop) {
            if let Some(p) = &mut self.pending_session {
                p.slots[i] = Slot::Skipped;
                p.dropped.extend(drop);
            }
            self.try_finish_session();
        }
    }

    pub(super) fn session_path(&self) -> Option<&Path> {
        self.project.session.as_ref().map(SavedSession::path)
    }

    /// Whether the session can be saved (there is something to keep and nothing
    /// being read).
    pub(super) fn can_save_session(&self) -> bool {
        (!self.project.scene.is_empty()
            || !self.project.issues.is_empty()
            || !self.project.rules.is_empty()
            || self.project.session.is_some())
            && self.loading.is_empty()
            && !self.revisions.is_waiting()
            && self.pending_session.is_none()
    }

    /// Saves the session (`save_as`, or no file yet: asks where).
    pub(super) fn save_session(&mut self, save_as: bool) {
        if !self.can_save_session() {
            return;
        }
        let path = match (self.session_path(), save_as) {
            (Some(p), false) => p.to_path_buf(),
            _ => {
                let suggested = self.session_path().map(file_name).unwrap_or_else(|| {
                    let stem = self
                        .project
                        .scene
                        .models
                        .first()
                        .and_then(|m| m.path.file_stem())
                        .map(|s| s.to_string_lossy().into_owned())
                        .unwrap_or_else(|| t!("session-file-name").into());
                    format!("{stem}.{}", session::EXTENSION)
                });
                let dir = (self.session_path())
                    .or(self.project.scene.models.first().map(|m| m.path.as_path()))
                    .and_then(|p| p.parent());
                let dlg = super::dialog_at(dir)
                    .set_title(t!("save-session"))
                    .add_filter(t!("session-file"), &[session::EXTENSION])
                    .set_file_name(suggested);
                let Some(p) = dlg.save_file() else {
                    return;
                };
                match super::named(p, &[session::EXTENSION]) {
                    Ok(p) => p,
                    Err(e) => return self.error = Some(e),
                }
            }
        };
        let own = self.session_path().is_some_and(|p| same_file(p, &path));
        if own && self.asks_before_saving(&[], true, Saving::Session) {
            return;
        }
        if let Err(e) = self.write_session_file(path) {
            self.error = Some(t!("session-save-failed", e = e));
            return;
        }
        // The session points to the IFC files on disk: what exists only in
        // memory doesn't go with it.
        self.edits_left_out = self.edit.has_unsaved(&self.project.edits);
        self.error = None;
    }

    pub(super) fn write_session_file(&mut self, path: PathBuf) -> Result<(), String> {
        // Issue images still in the queue go into the session.
        self.render_shots(None);
        let screen = self.project.screen(&self.report.options);
        self.project.session = Some(self.project.write_to(&path, Some(screen))?);
        self.issues.dirty = false;
        self.rules.dirty = false;
        self.project.steps.set_saved();
        Ok(())
    }

    /// Window title: session or open models.
    pub(super) fn update_window_title(&mut self, ctx: &egui::Context) {
        let n = self.project.scene.models.len();
        let mut title = match (self.session_path(), self.project.scene.models.first()) {
            (Some(p), _) => format!("{NAME} — {}", file_name(p)),
            (None, Some(m)) if n > 1 => format!("{NAME} — {} (+{})", m.name, n - 1),
            (None, Some(m)) => format!("{NAME} — {}", m.name),
            (None, None) => NAME.into(),
        };
        if self.edit.has_unsaved(&self.project.edits) || self.has_unsaved_session_data() {
            title.push_str(" *");
        }
        if title != self.window_title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.window_title = title;
        }
    }

    // ------------------------------------------------------ viewpoints

    /// Stores the current view (camera, clip, visibility and selection).
    pub(super) fn save_viewpoint(&mut self, ctx: &egui::Context) {
        if self.project.scene.is_empty() {
            return;
        }
        let name = std::mem::take(&mut self.new_view_name);
        let title = if name.trim().is_empty() {
            t!("session-view-name", number = self.project.views.len() + 1)
        } else {
            name.trim().to_owned()
        };
        let vp = session::capture(
            title,
            &self.project.scene,
            &self.project.view,
            &self.project.camera,
            &self.project.section,
        );
        let guid = vp.guid.clone();
        let label = t!("session-save-view", name = quoted(&vp.title));
        self.project
            .steps
            .record(label, vec![Change::view_added(&vp.guid)]);
        self.project.views.push(vp);
        self.active_view = Some(guid.clone());
        self.request_snapshot(guid, ctx);
    }

    /// Replaces the content of a view with the current view (keeps name and
    /// GUID).
    fn update_viewpoint(&mut self, k: usize, ctx: &egui::Context) {
        let Some(old) = self.project.views.get(k) else {
            return;
        };
        let mut vp = session::capture(
            old.title.clone(),
            &self.project.scene,
            &self.project.view,
            &self.project.camera,
            &self.project.section,
        );
        vp.guid = old.guid.clone();
        let guid = vp.guid.clone();
        let label = t!("session-update-view", name = quoted(&vp.title));
        let change = Change::view(old.clone(), &vp);
        self.project.steps.record(label, vec![change]);
        self.project.views[k] = vp;
        self.view_thumbs.0.remove(&guid);
        self.active_view = Some(guid.clone());
        self.request_snapshot(guid, ctx);
    }

    /// Returns what was missing from the view.
    pub(super) fn restore_viewpoint(&mut self, guid: &str) -> Option<String> {
        let vp = self.project.views.iter().find(|v| v.guid == guid)?;
        let r = session::restore(
            vp,
            &self.project.scene,
            &mut self.project.view,
            &mut self.project.camera,
            &mut self.project.section,
        );
        self.error = view_note(&vp.title, &r);
        self.info = self.info_of(self.project.view.primary);
        self.project.measure = MeasureState::default();
        self.active_view = Some(guid.to_owned());
        self.error.clone()
    }

    /// Captures the viewport in the next frame (thumbnail of view `guid`).
    fn request_snapshot(&mut self, guid: String, ctx: &egui::Context) {
        // No floating panels or cube in the captured frames.
        self.clean_frames = 2;
        let tx = self.snap_tx.clone();
        // Centered crop in the thumbnail's aspect ratio (16:10).
        let full = self.viewport_rect;
        let size = if full.width() / full.height() > 1.6 {
            vec2(full.height() * 1.6, full.height())
        } else {
            vec2(full.width(), full.width() / 1.6)
        };
        let rect = egui::Rect::from_center_size(full.center(), size);
        let ppp = ctx.pixels_per_point();
        let repaint = ctx.clone();
        ctx.request_screenshot(move |img| {
            let px = [
                (rect.min.x * ppp).max(0.0) as usize,
                (rect.min.y * ppp).max(0.0) as usize,
                (rect.width() * ppp) as usize,
                (rect.height() * ppp) as usize,
            ];
            let (w, h, rgba) = session::thumbnail(img.resolution(), img.as_raw(), px, THUMB_WIDTH);
            if let Some(png) = session::encode_png(w as u32, h as u32, &rgba) {
                let _ = tx.send((guid, png, w, h, rgba));
                repaint.request_repaint();
            }
        });
        ctx.request_repaint();
    }

    /// Receives the captured thumbnails.
    pub(super) fn poll_snapshots(&mut self, ctx: &egui::Context) {
        while let Ok((guid, png, w, h, rgba)) = self.snap_rx.try_recv() {
            if let Some(v) = self.project.views.iter_mut().find(|v| v.guid == guid) {
                v.snapshot = Some(session::base64_encode(&png));
                self.view_thumbs.put(&guid, [w, h], &rgba, ctx);
            }
        }
    }

    pub(super) fn viewpoints_tab(&mut self, ui: &mut Ui) {
        if self.project.scene.is_empty() {
            empty_state(ui, icon::CAMERA, t!("session-views-need-model"));
            return;
        }
        let ctx = ui.ctx().clone();
        let row_w = ui.available_width();
        ui.allocate_ui_with_layout(
            vec2(row_w, ui.spacing().interact_size.y),
            Layout::right_to_left(Align::Center),
            |ui| {
                if ui
                    .button(format!("{} {}", icon::CAMERA_PLUS, t!("save")))
                    .on_hover_text(t!("session-keep-view-tip"))
                    .clicked()
                {
                    self.save_viewpoint(&ctx);
                }
                let r = ui.add(
                    egui::TextEdit::singleline(&mut self.new_view_name)
                        .hint_text(t!("session-view-name-hint"))
                        .clip_text(true)
                        .desired_width(ui.available_width().max(40.0)),
                );
                if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    self.save_viewpoint(&ctx);
                }
            },
        );
        ui.label(
            RichText::new(t!("session-views-note"))
                .small()
                .color(theme::text_dim()),
        );
        ui.separator();
        if self.project.views.is_empty() {
            empty_state(ui, icon::CAMERA, t!("session-no-views"));
            return;
        }

        enum Act {
            Restore(usize),
            Update(usize),
            Rename(usize),
            Delete(usize),
            EndRename { keep: bool },
        }
        let mut acts = Vec::new();
        let active = self.active_view.clone();
        let rename = &mut self.vp_rename;
        egui::ScrollArea::vertical()
            .id_salt("viewpoints")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for (k, v) in self.project.views.iter().enumerate() {
                    let is_active = active.as_deref() == Some(v.guid.as_str());
                    let frame = egui::Frame::new()
                        .fill(theme::bg_widget().gamma_multiply(0.45))
                        .stroke(if is_active {
                            egui::Stroke::new(1.0, theme::accent())
                        } else {
                            egui::Stroke::NONE
                        })
                        .corner_radius(CornerRadius::same(theme::RADIUS))
                        .inner_margin(egui::Margin::symmetric(6, 5));
                    frame.show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            // Thumbnail (click returns to the view).
                            let size = vec2(96.0, 54.0);
                            let clicked = match self.view_thumbs.of(v, &ctx) {
                                Some(t) => {
                                    let ts = t.resolution_vec2();
                                    let scale = (size.x / ts.x).min(size.y / ts.y);
                                    ui.add(
                                        egui::Image::from_texture(
                                            egui::load::SizedTexture::from_handle(t),
                                        )
                                        .fit_to_exact_size(ts * scale)
                                        .corner_radius(CornerRadius::same(3))
                                        .sense(egui::Sense::click()),
                                    )
                                    .on_hover_text(t!("session-go-to-view"))
                                    .clicked()
                                }
                                None => {
                                    let (rect, resp) =
                                        ui.allocate_exact_size(size, egui::Sense::click());
                                    ui.painter().rect_filled(
                                        rect,
                                        CornerRadius::same(3),
                                        theme::bg_deep(),
                                    );
                                    ui.painter().text(
                                        rect.center(),
                                        egui::Align2::CENTER_CENTER,
                                        icon::CAMERA,
                                        egui::FontId::proportional(20.0),
                                        theme::text_disabled(),
                                    );
                                    resp.on_hover_text(t!("session-go-to-view")).clicked()
                                }
                            };
                            if clicked {
                                acts.push(Act::Restore(k));
                            }
                            ui.vertical(|ui| {
                                match rename {
                                    Some((guid, text, focus)) if *guid == v.guid => {
                                        let r = ui.add(
                                            egui::TextEdit::singleline(text)
                                                .desired_width(ui.available_width()),
                                        );
                                        if std::mem::take(focus) {
                                            r.request_focus();
                                        }
                                        if r.lost_focus() {
                                            let escape = egui::Key::Escape;
                                            let keep = !ui.input(|i| i.key_pressed(escape));
                                            acts.push(Act::EndRename { keep });
                                        }
                                    }
                                    _ => {
                                        let r = ui.add(
                                            egui::Label::new(RichText::new(&v.title).strong())
                                                .truncate()
                                                .sense(egui::Sense::click()),
                                        );
                                        if r.double_clicked() {
                                            acts.push(Act::Rename(k));
                                        } else if r.clicked() {
                                            acts.push(Act::Restore(k));
                                        }
                                    }
                                }
                                ui.label(
                                    RichText::new(session::short_date(&v.created))
                                        .small()
                                        .color(theme::text_dim()),
                                );
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(summary(v)).small().color(theme::text_dim()),
                                    )
                                    .truncate(),
                                );
                                ui.horizontal(|ui| {
                                    if icon_button(
                                        ui,
                                        icon::ARROWS_CLOCKWISE,
                                        t!("session-update-tip"),
                                    ) {
                                        acts.push(Act::Update(k));
                                    }
                                    if icon_button(ui, icon::PENCIL_SIMPLE, t!("rename")) {
                                        acts.push(Act::Rename(k));
                                    }
                                    if icon_button(ui, icon::TRASH, t!("delete")) {
                                        acts.push(Act::Delete(k));
                                    }
                                });
                            });
                        });
                    });
                    ui.add_space(4.0);
                }
            });

        for a in acts {
            match a {
                Act::Restore(k) => {
                    let guid = self.project.views[k].guid.clone();
                    self.go_to(Place::View(guid));
                }
                Act::Update(k) => self.update_viewpoint(k, &ctx),
                Act::Rename(k) => {
                    let vp = &self.project.views[k];
                    self.vp_rename = Some((vp.guid.clone(), vp.title.clone(), true));
                }
                Act::EndRename { keep } => {
                    if let Some((guid, text, _)) = self.vp_rename.take()
                        && keep
                        && let Some(v) = self.project.views.iter_mut().find(|v| v.guid == guid)
                        && !text.trim().is_empty()
                        && text.trim() != v.title
                    {
                        let before = v.clone();
                        v.title = text.trim().to_owned();
                        let label = t!("session-rename-view", name = quoted(&before.title));
                        let change = Change::view(before, v);
                        self.project.steps.record(label, vec![change]);
                    }
                }
                Act::Delete(k) => {
                    let removed = self.project.views.remove(k);
                    if self.active_view.as_deref() == Some(removed.guid.as_str()) {
                        self.active_view = None;
                    }
                    let label = t!("session-delete-view", name = quoted(&removed.title));
                    let change = Change::view_removed(k, removed);
                    self.project.steps.record(label, vec![change]);
                }
            }
        }
    }
}

/// Summary of a view: camera, clip, visibility, selection.
fn summary(vp: &Viewpoint) -> String {
    let mut parts = vec![if vp.orthogonal_camera.is_some() {
        t!("orthographic").to_owned()
    } else {
        t!("session-perspective").to_owned()
    }];
    match vp.clipping_planes.len() {
        0 => {}
        _ if vp.clareza.section_box => parts.push(t!("session-section-box").into()),
        n => parts.push(t!("session-section-count", count = n)),
    }
    let vis = &vp.components.visibility;
    if !vis.default_visibility {
        parts.push(t!("session-isolated-count", count = vis.exceptions.len()));
    } else if !vis.exceptions.is_empty() {
        parts.push(t!("session-hidden-count", count = vis.exceptions.len()));
    }
    if !vp.components.selection.is_empty() {
        parts.push(t!("selected-count", count = vp.components.selection.len()));
    }
    parts.join(" · ")
}
