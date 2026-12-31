//! Import and export of BCF.

use crate::app::{ClarezaApp, file_name};
use crate::issues::{self, due_text, priority_label, status_label};
use crate::session;
use crate::theme;
use clareza_bcf::Version;
use clareza_bcf::{DUE, PRIORITY, STATUS};
use clareza_core::bench::Bench;
use clareza_i18n::{t, text};
use eframe::egui::{self, RichText};
use egui_phosphor::regular as icon;
use std::path::{Path, PathBuf};

use super::{Export, Show};

impl ClarezaApp {
    pub(in crate::app) fn import_bcf_dialog(&mut self) {
        if let Some(paths) = self
            .file_dialog()
            .set_title(t!("issue-import-bcf"))
            .add_filter("BCF 2.1 / 3.0", &["bcf", "bcfzip"])
            .pick_files()
        {
            self.import_bcf(paths, "");
        }
    }

    /// With `mark` at the end of the step text, which is returned.
    pub(in crate::app) fn import_bcf(&mut self, paths: Vec<PathBuf>, mark: &str) -> u64 {
        let (out, step) = self.import_issues(&paths, mark);
        // What changed may be open in the details or hidden by a filter
        // (replies usually come back resolved).
        self.issues.reset_filters();
        self.issues.show = Show::All;
        self.issues.open_detail(&self.project.issues, None);
        self.issues.import = Some(out);
        self.show_issues_tab();
        step
    }

    pub(super) fn import_window(&mut self, ctx: &egui::Context) {
        let Some(mut r) = self.issues.import.take() else {
            return;
        };
        let (mut open, mut close) = (true, false);
        let screen = ctx.content_rect();
        egui::Window::new(format!(
            "{}  {}",
            icon::DOWNLOAD_SIMPLE,
            t!("issue-import-title")
        ))
        .id(egui::Id::unique("clareza-bcf-import"))
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .default_pos(egui::pos2(screen.center().x - 260.0, screen.top() + 150.0))
        .show(ctx, |ui| {
            ui.set_width(520.0);
            if !r.files.is_empty() {
                ui.label(RichText::new(r.files.join(", ")).strong());
                ui.label(t!(
                    "issue-import-counts",
                    added = r.added,
                    updated = r.updated,
                    same = r.unchanged,
                    comments = r.comments
                ));
            }
            egui::ScrollArea::vertical()
                .id_salt("import_details")
                .max_height(320.0)
                .show(ui, |ui| {
                    if !r.conflicts.is_empty() {
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(t!("issue-conflicts"))
                                .color(theme::warn())
                                .strong(),
                        );
                    }
                    let me = self.project.author.trim().to_owned();
                    for c in &mut r.conflicts {
                        let mut flip = false;
                        ui.add(egui::Label::new(RichText::new(&c.title).strong()).truncate());
                        ui.horizontal_wrapped(|ui| {
                            ui.label(format!("{}:", text(c.diff.field)));
                            let took = c.diff.took_incoming;
                            flip |= ui
                                .radio(
                                    !took,
                                    t!(
                                        "issue-from-here",
                                        value = shown(c.diff.field, &c.diff.local)
                                    ),
                                )
                                .clicked()
                                && took;
                            flip |= ui
                                .radio(
                                    took,
                                    t!(
                                        "issue-from-file",
                                        value = shown(c.diff.field, &c.diff.incoming)
                                    ),
                                )
                                .clicked()
                                && !took;
                        });
                        if flip {
                            let list = &mut self.project.issues;
                            let at = list.iter().position(|i| i.topic.guid == c.guid);
                            let before = at.map(|k| list[k].clone());
                            issues::flip_conflict(list, c, &me);
                            self.issues.dirty = true;
                            if let (Some(k), Some(before)) = (at, before) {
                                let what = t!("issue-step-flip");
                                self.issue_edited(what, before, k);
                            }
                        }
                    }
                    if !r.warnings.is_empty() {
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(t!("issue-warnings"))
                                .color(theme::warn())
                                .strong(),
                        );
                        for w in &r.warnings {
                            ui.add(egui::Label::new(RichText::new(w).small()).wrap());
                        }
                    }
                });
            ui.add_space(6.0);
            close = ui.button(t!("close")).clicked();
        });
        if open && !close {
            self.issues.import = Some(r);
        }
    }

    pub(super) fn export_window(&mut self, ctx: &egui::Context) {
        let Some(mut e) = self.issues.export.take() else {
            return;
        };
        let (mut open, mut close, mut go) = (true, false, false);
        let total = self.project.issues.len();
        let filtered = self.issues.filtered(&self.project.issues).len();
        let screen = ctx.content_rect();
        egui::Window::new(format!(
            "{}  {}",
            icon::UPLOAD_SIMPLE,
            t!("issue-export-bcf")
        ))
        .id(egui::Id::unique("clareza-bcf-export"))
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .default_pos(egui::pos2(screen.center().x - 220.0, screen.top() + 150.0))
        .show(ctx, |ui| {
            ui.set_width(440.0);
            ui.label(t!("issue-export-about"));
            ui.add_space(6.0);
            egui::Grid::new("bcf_export")
                .num_columns(2)
                .spacing([12.0, 6.0])
                .show(ui, |ui| {
                    ui.label(t!("pane-issues"));
                    ui.vertical(|ui| {
                        ui.radio_value(
                            &mut e.filtered,
                            false,
                            t!("issue-export-all", total = total),
                        );
                        ui.radio_value(
                            &mut e.filtered,
                            true,
                            t!("issue-export-filtered", filtered = filtered),
                        );
                    });
                    ui.end_row();
                    ui.label(t!("issue-version"));
                    ui.vertical(|ui| {
                        ui.radio_value(&mut e.version, Version::V2_1, t!("issue-version-21"));
                        ui.radio_value(&mut e.version, Version::V3_0, "BCF 3.0");
                    });
                    ui.end_row();
                });
            match &e.result {
                Some(Ok(m)) => {
                    ui.label(RichText::new(m).color(theme::ok()));
                }
                Some(Err(m)) => {
                    ui.add(egui::Label::new(RichText::new(m).color(theme::error())).wrap());
                }
                None => {}
            }
            for w in e.warnings.iter().take(8) {
                ui.add(egui::Label::new(RichText::new(w).small().color(theme::warn())).wrap());
            }
            if e.warnings.len() > 8 {
                ui.label(
                    RichText::new(t!("issue-more-warnings", n = e.warnings.len() - 8)).small(),
                );
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let n = if e.filtered { filtered } else { total };
                go = ui
                    .add_enabled(
                        n > 0,
                        egui::Button::new(RichText::new(t!("issue-export-n", n = n)).strong()),
                    )
                    .clicked();
                close = ui.button(t!("close")).clicked();
            });
        });
        if go {
            self.export_bcf(&mut e);
        }
        if open && !close {
            self.issues.export = Some(e);
        }
    }

    fn export_bcf(&mut self, e: &mut Export) {
        let ext = match e.version {
            Version::V2_1 => "bcfzip",
            Version::V3_0 => "bcf",
        };
        let stem = self
            .session_path()
            .or_else(|| self.project.scene.models.first().map(|m| m.path.as_path()))
            .and_then(Path::file_stem)
            .map_or("issues".into(), |s| s.to_string_lossy().into_owned());
        let name = format!("{stem} - issues {}.{ext}", session::today());
        let Some(path) = self
            .file_dialog()
            .set_title(t!("issue-export-bcf"))
            .add_filter(format!("BCF {}", e.version.id()), &[ext])
            .set_file_name(name)
            .save_file()
        else {
            return;
        };
        let path = match crate::app::named(path, &[ext, "bcf", "bcfzip"]) {
            Ok(path) => path,
            Err(e) => return self.error = Some(e),
        };
        let chosen: Vec<usize> = if e.filtered {
            self.issues.filtered(&self.project.issues)
        } else {
            (0..self.project.issues.len()).collect()
        };
        match self.write_issues(&path, &chosen, e.version) {
            Ok(done) => {
                e.result = Some(Ok(t!(
                    "issue-exported",
                    n = done.topics,
                    views = done.viewpoints,
                    file = file_name(&path)
                )));
                e.warnings = done.warnings;
            }
            Err(m) => {
                e.result = Some(Err(t!("write-failed", e = m)));
                e.warnings.clear();
            }
        }
    }
}

/// Value of a field as it appears on screen.
fn shown(field: &str, value: &str) -> String {
    match field {
        STATUS => status_label(value).to_owned(),
        PRIORITY => priority_label(value).to_owned(),
        DUE if !value.is_empty() => due_text(value),
        _ if value.trim().is_empty() => t!("empty-value").into(),
        _ => {
            let mut s: String = value.replace('\n', " ").chars().take(80).collect();
            if s.chars().count() < value.chars().count() {
                s.push('…');
            }
            s
        }
    }
}
