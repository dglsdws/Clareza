//! New revision of an open model, recognized by the file name. It is only a
//! guess: nothing is replaced or compared without the user choosing to.

use clareza_i18n::t;
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};

use clareza_core::naming::{self, Kin, Pattern};
use clareza_core::rules::revision_patterns;
use eframe::egui::{self, Align, Layout, RichText};
use egui_phosphor::regular as icon;

use super::background::{Job, Poll};
use super::discard::Discard;
use super::{ClarezaApp, file_name};
use crate::scene::{LoadedModel, ModelEntry, ModelId};
use crate::theme;

#[derive(Default)]
pub(super) struct RevisionState {
    /// Read and still outside the scene, waiting for the answer. The first one
    /// is that of the question on screen.
    waiting: VecDeque<LoadedModel>,
    /// Answer to "the newest is", when the name does not tell.
    opened_is_older: bool,
    /// Replace without comparing afterwards.
    skip_comparison: bool,
    /// Newest revision in each model's folder.
    nearby: HashMap<ModelId, PathBuf>,
    /// What the last folder search looked at.
    searched: Option<Search>,
    search: Option<Job<HashMap<ModelId, PathBuf>>>,
    had_focus: bool,
}

#[derive(Clone, PartialEq)]
struct Search {
    models: Vec<(ModelId, PathBuf)>,
    patterns: Vec<Pattern>,
}

impl Search {
    /// Reads the models' folders (may be slow on a network folder).
    fn run(&self) -> HashMap<ModelId, PathBuf> {
        let mut folders: HashMap<PathBuf, Vec<String>> = HashMap::new();
        let mut found = HashMap::new();
        for (id, path) in &self.models {
            let Some(dir) = path.parent() else {
                continue;
            };
            let files = folders.entry(dir.to_path_buf()).or_insert_with(|| {
                let mut names: Vec<String> = std::fs::read_dir(dir)
                    .into_iter()
                    .flatten()
                    .flatten()
                    .map(|e| e.file_name().to_string_lossy().into_owned())
                    .filter(|n| {
                        let n = n.to_ascii_lowercase();
                        n.ends_with(".ifc") || n.ends_with(".ifczip")
                    })
                    .collect();
                names.sort();
                names
            });
            let files = files.iter().map(String::as_str);
            if let Some(n) = naming::newest(&file_name(path), files, &self.patterns) {
                found.insert(*id, dir.join(n));
            }
        }
        found
    }
}

impl RevisionState {
    pub fn is_waiting(&self) -> bool {
        !self.waiting.is_empty()
    }

    /// The file waits for the user to say what it is.
    pub fn holds(&self, path: &Path) -> bool {
        self.waiting.iter().any(|w| w.path == path)
    }

    /// The scene was closed. What was requested to be added can continue.
    pub fn reset(&mut self, keep_waiting: bool) {
        let waiting = std::mem::take(&mut self.waiting);
        *self = Self::default();
        if keep_waiting {
            self.waiting = waiting;
        }
    }
}

enum Answer {
    Replace,
    Compare,
    KeepBoth,
    Discard,
}

impl ClarezaApp {
    /// Puts into the scene a file opened by the user, or leaves it waiting if
    /// it looks like another revision of an open model.
    pub(super) fn add_opened_model(&mut self, loaded: LoadedModel) {
        let name = file_name(&loaded.path);
        let patterns = revision_patterns(&self.project.rules);
        let related = self.open_revision_of(&name).is_some()
            || (self.revisions.waiting.iter())
                .any(|w| naming::kinship(&name, &file_name(&w.path), &patterns).is_some());
        if related {
            self.revisions.waiting.push_back(loaded);
        } else {
            self.add_model(loaded);
        }
    }

    /// The open model that is another revision of the file `name` (the newest,
    /// if there are several), and what the file is to it.
    fn open_revision_of(&self, name: &str) -> Option<(ModelId, Kin)> {
        let patterns = revision_patterns(&self.project.rules);
        let kin = |m: &ModelEntry| naming::kinship(name, &m.name, &patterns);
        (self.project.scene.models.iter())
            .filter(|m| !m.reference && kin(m).is_some())
            .reduce(
                |best, m| match naming::kinship(&m.name, &best.name, &patterns) {
                    Some(Kin::Newer) => m,
                    _ => best,
                },
            )
            .and_then(|m| Some((m.id, kin(m)?)))
    }

    /// "These files are revisions of the same model": what to do.
    pub(super) fn revision_dialog(&mut self, ctx: &egui::Context) {
        if self.confirm_discard.is_some() || self.pending_session.is_some() {
            return;
        }
        let Some(name) = self.revisions.waiting.front().map(|l| file_name(&l.path)) else {
            return;
        };
        let Some((id, kin)) = self.open_revision_of(&name) else {
            // The other one was closed, or this is the first of those that were
            // waiting.
            if let Some(l) = self.revisions.waiting.pop_front() {
                self.add_model(l);
            }
            ctx.request_repaint();
            return;
        };
        let open = self
            .project
            .scene
            .model(id)
            .map(|m| m.name.clone())
            .unwrap_or_default();
        let older = match kin {
            Kin::Newer => false,
            Kin::Older => true,
            Kin::Unordered => self.revisions.opened_is_older,
        };
        let mut answer = None;
        egui::Modal::new(egui::Id::unique("clareza-new-revision")).show(ctx, |ui| {
            ui.set_width(480.0);
            ui.heading(format!("{}  {}", icon::GIT_DIFF, t!("revision-title")));
            ui.add_space(2.0);
            ui.label(t!("revision-about"));
            ui.add_space(4.0);
            egui::Grid::new("new_revision_files")
                .num_columns(2)
                .spacing([12.0, 4.0])
                .show(ui, |ui| {
                    let role = |older: bool| match (kin, older) {
                        (Kin::Unordered, _) => String::new(),
                        (_, true) => format!(" · {}", t!("revision-older")),
                        (_, false) => format!(" · {}", t!("revision-newer")),
                    };
                    for (what, file, older) in [
                        (t!("revision-open"), &open, !older),
                        (t!("revision-opening"), &name, older),
                    ] {
                        ui.label(
                            RichText::new(format!("{what}{}", role(older)))
                                .color(theme::text_dim()),
                        );
                        ui.add(egui::Label::new(RichText::new(file).strong()).truncate())
                            .on_hover_text(file);
                        ui.end_row();
                    }
                });
            if kin == Kin::Unordered {
                ui.add_space(6.0);
                ui.label(t!("revision-which"));
                let older = &mut self.revisions.opened_is_older;
                ui.radio_value(older, false, &name);
                ui.radio_value(older, true, &open);
            }
            ui.add_space(8.0);
            let hint = if older {
                t!("revision-compare-hint")
            } else {
                t!("revision-replace-hint")
            };
            ui.label(RichText::new(hint).small().color(theme::text_dim()));
            if !older {
                ui.add_space(4.0);
                let mut compare = !self.revisions.skip_comparison;
                ui.checkbox(&mut compare, t!("revision-then-compare"));
                self.revisions.skip_comparison = !compare;
            }
            ui.add_space(8.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let (label, main) = if older {
                    (
                        format!("{}  {}", icon::GIT_DIFF, t!("compare-button")),
                        Answer::Compare,
                    )
                } else {
                    (
                        format!("{}  {}", icon::SWAP, t!("revision-replace")),
                        Answer::Replace,
                    )
                };
                if ui.button(RichText::new(label).strong()).clicked() {
                    answer = Some(main);
                }
                if ui
                    .button(t!("revision-keep"))
                    .on_hover_text(t!("revision-keep-tip"))
                    .clicked()
                {
                    answer = Some(Answer::KeepBoth);
                }
                if ui
                    .button(t!("revision-skip"))
                    .on_hover_text(t!("revision-skip-tip"))
                    .clicked()
                {
                    answer = Some(Answer::Discard);
                }
            });
        });
        let Some(answer) = answer else {
            return;
        };
        match answer {
            Answer::Replace => self.guarded(Discard::TakeRevision(id), ctx),
            Answer::Compare => {
                if let Some(l) = self.revisions.waiting.pop_front() {
                    self.end_comparison();
                    self.add_previous_revision(l, id);
                }
            }
            Answer::KeepBoth => {
                if let Some(l) = self.revisions.waiting.pop_front() {
                    self.add_model(l);
                }
            }
            Answer::Discard => {
                self.revisions.waiting.pop_front();
            }
        }
        self.revisions.opened_is_older = false;
        ctx.request_repaint();
    }

    /// The revision that was waiting takes the place of model `id`.
    pub(super) fn take_revision(&mut self, id: ModelId, ctx: &egui::Context) {
        let Some(previous) = self.project.scene.model(id).map(|m| m.path.clone()) else {
            return;
        };
        let Some(loaded) = self.revisions.waiting.pop_front() else {
            return;
        };
        // A reload of the previous one, still being read, would undo the
        // replacement.
        self.loading.retain(|l| l.replaces != Some(id));
        self.end_comparison();
        self.swap_model(id, loaded);
        if !self.revisions.skip_comparison {
            self.compare_with_file(previous, id, ctx);
        }
    }

    /// Revision newer than `id` in its folder, if not open yet.
    pub(super) fn newer_revision_nearby(&self, id: ModelId) -> Option<PathBuf> {
        let path = self.revisions.nearby.get(&id)?;
        let open = self.project.scene.models.iter().any(|m| m.path == *path)
            || self.loading.iter().any(|l| l.path == *path);
        (!open).then(|| path.clone())
    }

    /// Looks for newer revisions when opening models and when returning to the
    /// window.
    pub(super) fn search_newer_revisions(&mut self, ctx: &egui::Context) {
        let focused = ctx.input(|i| i.viewport().focused.unwrap_or(true));
        if focused && !self.revisions.had_focus {
            self.revisions.searched = None;
        }
        self.revisions.had_focus = focused;
        if let Some(job) = &self.revisions.search {
            match job.poll() {
                Poll::Ready(found) => self.revisions.nearby = found,
                Poll::Waiting => return,
                Poll::Crashed => {}
            }
            self.revisions.search = None;
        }
        if self.project.scene.is_empty() {
            return;
        }
        let search = Search {
            models: (self.project.scene.models.iter())
                .filter(|m| !m.reference)
                .map(|m| (m.id, m.path.clone()))
                .collect(),
            patterns: revision_patterns(&self.project.rules),
        };
        if self.revisions.searched.as_ref() == Some(&search) {
            return;
        }
        self.revisions.searched = Some(search.clone());
        self.revisions.search = Some(Job::start(ctx, move || search.run()));
    }
}

#[cfg(test)]
#[path = "revision_ui_tests.rs"]
mod tests;
