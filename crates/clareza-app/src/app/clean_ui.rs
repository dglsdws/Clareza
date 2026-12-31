//! "Clean data" window: options, preview and writing to a new file.
//!
//! The preview is the cleaned file itself, generated and checked in the
//! background: what you see is exactly what will be written. The open model
//! only changes if the person chooses its own file, and confirms.

use clareza_i18n::t;
use std::path::PathBuf;
use std::sync::{Arc, mpsc};

use clareza_clean::{
    CleanOptions, Cleaned, IdsPolicy, PsetSummary, Verification, clean, pset_summary,
};
use clareza_core::clean::{
    lines, megabytes, problems, recheck, reduction, save, save_over, sorted, suggested_name,
};
use clareza_core::locate::same_file;
use clareza_ids::Ids;
use clareza_model::{IfcModel, thousands};
use eframe::egui::{self, RichText, Ui};
use egui_phosphor::regular as icon;

use super::discard::Discard;
use super::{ClarezaApp, file_name};
use crate::scene::ModelId;
use crate::theme;

/// Items listed in each expanded row of the preview.
const MAX_DETAILS: usize = 200;

/// What the preview depends on. The model is included through the `Arc`:
/// editing creates another one.
struct Key {
    model: Arc<IfcModel>,
    options: CleanOptions,
    ids: Vec<PathBuf>,
}

impl PartialEq for Key {
    fn eq(&self, o: &Self) -> bool {
        Arc::ptr_eq(&self.model, &o.model) && self.options == o.options && self.ids == o.ids
    }
}

enum Message {
    Cleaned(Box<Result<Cleaned, String>>),
    Verified(Result<Verification, String>),
}

/// Preview ready or in progress.
struct Preview {
    key: Key,
    rx: mpsc::Receiver<Message>,
    cleaned: Option<Result<Cleaned, String>>,
    check: Option<Result<Verification, String>>,
}

impl Preview {
    fn running(&self) -> bool {
        match &self.cleaned {
            None => true,
            Some(Err(_)) => false,
            Some(Ok(_)) => self.check.is_none(),
        }
    }

    fn start(key: Key, ids: Vec<Ids>, ctx: &egui::Context) -> Self {
        let (tx, rx) = mpsc::channel();
        let (model, options, ctx) = (key.model.clone(), key.options.clone(), ctx.clone());
        std::thread::spawn(move || {
            let ids: Vec<&Ids> = ids.iter().collect();
            let result = clean(&model, &options, &ids).map_err(|e| e.to_string());
            let done = result.as_ref().ok().cloned();
            let _ = tx.send(Message::Cleaned(Box::new(result)));
            ctx.request_repaint();
            let Some(done) = done else { return };
            let _ = tx.send(Message::Verified(recheck(&model, &done, &ids)));
            ctx.request_repaint();
        });
        Self {
            key,
            rx,
            cleaned: None,
            check: None,
        }
    }

    fn poll(&mut self) {
        loop {
            match self.rx.try_recv() {
                Ok(Message::Cleaned(r)) => self.cleaned = Some(*r),
                Ok(Message::Verified(r)) => self.check = Some(r),
                Err(mpsc::TryRecvError::Empty) => return,
                Err(mpsc::TryRecvError::Disconnected) => {
                    if self.running() {
                        let e = t!("clean-crashed").to_owned();
                        match self.cleaned {
                            None => self.cleaned = Some(Err(e)),
                            Some(_) => self.check = Some(Err(e)),
                        }
                    }
                    return;
                }
            }
        }
    }
}

struct Over {
    model: ModelId,
    /// Keep a copy of the original.
    keep: bool,
}

#[derive(Default)]
pub(super) struct CleanState {
    pub open: bool,
    model: Option<ModelId>,
    options: CleanOptions,
    pset_query: String,
    /// Psets of the model shown (and of which version of it).
    psets: Option<(Arc<IfcModel>, Vec<PsetSummary>)>,
    preview: Option<Preview>,
    /// Last file written, to open it: source model and path.
    saved: Option<(ModelId, PathBuf)>,
    /// The person chose the file of this model, and is being asked.
    over: Option<Over>,
    /// Why the last write failed.
    save_error: Option<String>,
}

impl CleanState {
    /// Releases the preview (which keeps the whole file in memory).
    fn close(&mut self) {
        self.open = false;
        self.preview = None;
        self.psets = None;
        self.saved = None;
        self.over = None;
        self.save_error = None;
    }
}

impl ClarezaApp {
    pub(super) fn toggle_clean_window(&mut self) {
        if self.clean.open {
            self.clean.close();
        } else {
            self.clean.open = true;
            self.clean.model = self.project.view.primary.map(|k| k.model);
        }
    }

    /// Opens the window on this model.
    pub(super) fn open_clean_window(&mut self, model: ModelId) {
        self.clean.open = true;
        self.clean.model = Some(model);
    }

    pub(super) fn clean_window(&mut self, ctx: &egui::Context) {
        if !self.clean.open {
            return;
        }
        let id = self
            .clean
            .model
            .filter(|&id| self.project.scene.model(id).is_some())
            .or_else(|| self.project.scene.active().next().map(|m| m.id));
        let Some(id) = id else {
            self.clean.close();
            return;
        };
        self.clean.model = Some(id);
        self.refresh_preview(id, ctx);

        let mut open = true;
        let screen = ctx.content_rect();
        let height = (screen.height() - 260.0).clamp(240.0, 440.0);
        egui::Window::new(format!("{}  {}", icon::BROOM, t!("ribbon-clean")))
            .id(egui::Id::unique("clareza-clean"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_pos(egui::pos2(screen.center().x - 380.0, screen.top() + 150.0))
            .show(ctx, |ui| {
                // Fixed height: the separator would take up everything to the
                // bottom of the screen.
                let size = egui::vec2(350.0 + 370.0 + 30.0, height);
                let layout = egui::Layout::left_to_right(egui::Align::TOP);
                ui.allocate_ui_with_layout(size, layout, |ui| {
                    ui.vertical(|ui| {
                        ui.set_width(350.0);
                        ui.set_height(height);
                        egui::ScrollArea::vertical()
                            .id_salt("clean_options")
                            .auto_shrink([false, false])
                            .show(ui, |ui| self.clean_options(ui, id));
                    });
                    ui.separator();
                    ui.vertical(|ui| {
                        ui.set_width(370.0);
                        ui.set_height(height);
                        self.clean_preview(ui);
                    });
                });
                ui.separator();
                self.clean_footer(ui, id, ctx);
            });
        if !open {
            self.clean.close();
        }
    }

    /// Receives what is ready and redoes the preview when something changed.
    fn refresh_preview(&mut self, id: ModelId, ctx: &egui::Context) {
        let Some(model) = self.project.scene.model(id).map(|m| m.model.clone()) else {
            return;
        };
        let st = &mut self.clean;
        if st
            .psets
            .as_ref()
            .is_none_or(|(m, _)| !Arc::ptr_eq(m, &model))
        {
            let list = pset_summary(&model);
            // Names that this model does not have do not stay marked unnoticed.
            st.options
                .remove_psets
                .retain(|n| list.iter().any(|p| p.name == *n));
            st.psets = Some((model.clone(), list));
        }
        if self.project.ids.is_empty() {
            st.options.only_ids = None;
        }
        if let Some(p) = &mut st.preview {
            p.poll();
        }
        let key = Key {
            model,
            options: st.options.clone(),
            ids: self.project.ids.iter().map(|f| f.path.clone()).collect(),
        };
        match &st.preview {
            Some(p) if p.key == key => {}
            // One at a time: the next starts when this one finishes.
            Some(p) if p.running() => {}
            _ => {
                let ids = self.project.ids.iter().map(|f| f.ids.clone()).collect();
                st.saved = None;
                st.save_error = None;
                st.preview = Some(Preview::start(key, ids, ctx));
            }
        }
    }

    /// Preview that matches the current model and options.
    fn current_preview(&self) -> Option<&Preview> {
        let p = self.clean.preview.as_ref()?;
        let model = &self.project.scene.model(self.clean.model?)?.model;
        let same_ids = p.key.ids.len() == self.project.ids.len()
            && p.key
                .ids
                .iter()
                .zip(&self.project.ids)
                .all(|(a, b)| *a == b.path);
        (Arc::ptr_eq(&p.key.model, model) && p.key.options == self.clean.options && same_ids)
            .then_some(p)
    }

    fn clean_options(&mut self, ui: &mut Ui, id: ModelId) {
        let heading = |ui: &mut Ui, text: &str| {
            ui.add_space(4.0);
            ui.label(RichText::new(text).strong());
        };
        let has_ids = !self.project.ids.is_empty();
        let models: Vec<_> = self.project.scene.active().collect();
        let st = &mut self.clean;
        if models.len() > 1 {
            let name = models.iter().find(|m| m.id == id).map_or("", |m| &m.name);
            egui::ComboBox::from_id_salt("clean_model")
                .width(320.0)
                .truncate()
                .selected_text(name)
                .show_ui(ui, |ui| {
                    for m in &models {
                        ui.selectable_value(&mut st.model, Some(m.id), &m.name);
                    }
                });
        } else if let Some(m) = models.first() {
            ui.add(egui::Label::new(RichText::new(&m.name).color(theme::text_dim())).truncate());
        }

        let o = &mut st.options;
        heading(ui, t!("clean-safe"));
        for (flag, text, tip) in [
            (
                &mut o.empty_properties,
                t!("clean-empty"),
                t!("clean-empty-tip"),
            ),
            (
                &mut o.unused_types,
                t!("clean-types"),
                t!("clean-types-tip"),
            ),
            (
                &mut o.unused_materials,
                t!("clean-materials"),
                t!("clean-materials-tip"),
            ),
            (&mut o.orphans, t!("clean-orphans"), t!("clean-orphans-tip")),
            (
                &mut o.merge_geometry,
                t!("clean-merge"),
                t!("clean-merge-tip"),
            ),
            (
                &mut o.merge_materials,
                t!("clean-merge-materials"),
                t!("clean-merge-materials-tip"),
            ),
            (
                &mut o.merge_properties,
                t!("clean-merge-properties"),
                t!("clean-merge-properties-tip"),
            ),
        ] {
            ui.checkbox(flag, text).on_hover_text(tip);
        }

        heading(ui, t!("clean-choice"));
        ui.checkbox(&mut o.empty_storeys, t!("clean-storeys"))
            .on_hover_text(t!("clean-storeys-tip"));

        heading(ui, t!("clean-ids-title"));
        ui.add_enabled_ui(has_ids, |ui| {
            let mut on = o.only_ids.is_some();
            let r = (ui.checkbox(&mut on, t!("clean-ids")))
                .on_hover_text(t!("clean-ids-tip"))
                .on_disabled_hover_text(t!("clean-ids-none"));
            if r.changed() {
                o.only_ids = on.then(IdsPolicy::default);
            }
        });
        if let Some(policy) = &mut o.only_ids {
            ui.indent("clean_ids", |ui| {
                ui.checkbox(&mut policy.uncovered_elements, t!("clean-ids-uncovered"))
                    .on_hover_text(t!("clean-ids-uncovered-tip"));
                ui.checkbox(&mut policy.quantities, t!("clean-ids-quantities"));
            });
        }

        heading(ui, t!("clean-by-name"));
        let Some((_, psets)) = &st.psets else { return };
        if psets.is_empty() {
            ui.label(RichText::new(t!("clean-no-sets")).weak());
            return;
        }
        if has_ids {
            ui.label(
                RichText::new(t!("clean-ids-kept"))
                    .small()
                    .color(theme::text_dim()),
            );
        }
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut st.pset_query)
                    .hint_text(t!("clean-filter-sets"))
                    .align(egui::Align2::LEFT_CENTER)
                    .desired_width(170.0),
            );
            let custom = psets.iter().filter(|p| !p.standard);
            if ui
                .add_enabled(
                    custom.clone().next().is_some(),
                    egui::Button::new(t!("clean-software")),
                )
                .on_hover_text(t!("clean-software-tip"))
                .on_disabled_hover_text(t!("clean-software-none"))
                .clicked()
            {
                o.remove_psets.extend(custom.map(|p| p.name.clone()));
            }
            if ui
                .add_enabled(
                    !o.remove_psets.is_empty(),
                    egui::Button::new(t!("clean-none")),
                )
                .clicked()
            {
                o.remove_psets.clear();
            }
        });
        let q = st.pset_query.trim().to_lowercase();
        // Software ones first: they are the candidates.
        let mut shown: Vec<&PsetSummary> = psets
            .iter()
            .filter(|p| q.is_empty() || p.name.to_lowercase().contains(&q))
            .collect();
        shown.sort_by_key(|p| p.standard);
        for p in shown {
            let mut on = o.remove_psets.contains(&p.name);
            let label = if p.name.is_empty() {
                t!("no-name")
            } else {
                &p.name
            };
            let r = ui
                .horizontal(|ui| {
                    let r = ui
                        .scope(|ui| {
                            // A long name does not push the count out.
                            ui.set_max_width(270.0);
                            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
                            ui.checkbox(&mut on, label)
                        })
                        .inner;
                    ui.label(
                        RichText::new(thousands(p.elements))
                            .small()
                            .color(theme::text_dim()),
                    );
                    r
                })
                .inner
                .on_hover_text(format!(
                    "{}\n{}",
                    t!(
                        "clean-set-tip",
                        elements = thousands(p.elements),
                        props = p.properties
                    ),
                    if p.standard {
                        t!("clean-set-standard")
                    } else {
                        t!("clean-set-own")
                    }
                ));
            if r.changed() {
                if on {
                    o.remove_psets.insert(p.name.clone());
                } else {
                    o.remove_psets.remove(&p.name);
                }
            }
        }
    }

    fn clean_preview(&self, ui: &mut Ui) {
        ui.label(RichText::new(t!("clean-preview")).strong());
        let cleaned = match self.current_preview().and_then(|p| p.cleaned.as_ref()) {
            None => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(t!("clean-calculating"));
                });
                return;
            }
            Some(Err(e)) => {
                ui.add(egui::Label::new(RichText::new(e).color(theme::error())).wrap());
                return;
            }
            Some(Ok(c)) => c,
        };
        let r = &cleaned.report;
        if r.is_empty() {
            ui.label(t!("clean-nothing-options"));
            return;
        }
        egui::Grid::new("clean_sizes")
            .num_columns(3)
            .spacing([12.0, 4.0])
            .show(ui, |ui| {
                for (name, a, b, red) in [
                    (
                        t!("clean-size"),
                        megabytes(r.bytes_before),
                        megabytes(r.bytes_after),
                        reduction(r.bytes_before, r.bytes_after),
                    ),
                    (
                        t!("clean-entities"),
                        thousands(r.instances_before),
                        thousands(r.instances_after),
                        reduction(r.instances_before, r.instances_after),
                    ),
                ] {
                    ui.label(RichText::new(name).color(theme::text_dim()));
                    ui.label(format!("{a}  {}  {b}", icon::ARROW_RIGHT));
                    ui.label(RichText::new(red).color(theme::ok()).strong());
                    ui.end_row();
                }
            });
        ui.add_space(6.0);
        egui::ScrollArea::vertical()
            .id_salt("clean_preview")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for l in lines(r) {
                    let text = format!("{} {}", thousands(l.count), l.text);
                    if l.details.is_empty() {
                        // Aligned with the text of the expandable rows.
                        ui.horizontal(|ui| {
                            ui.add_space(ui.spacing().indent);
                            ui.label(text);
                        });
                        continue;
                    }
                    egui::CollapsingHeader::new(text)
                        .id_salt(&l.text)
                        .show(ui, |ui| {
                            for d in l.details.iter().take(MAX_DETAILS) {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(d).small().color(theme::text_dim()),
                                    )
                                    .truncate(),
                                );
                            }
                            if l.details.len() > MAX_DETAILS {
                                ui.label(
                                    RichText::new(t!(
                                        "more",
                                        n = thousands(l.details.len() - MAX_DETAILS)
                                    ))
                                    .small(),
                                );
                            }
                        });
                }
                if !r.sets_kept_by_ids.is_empty() {
                    ui.add_space(4.0);
                    let n: usize = r.sets_kept_by_ids.values().sum();
                    ui.add(
                        egui::Label::new(
                            RichText::new(t!("clean-sets-kept", n = thousands(n)))
                                .color(theme::warn()),
                        )
                        .wrap(),
                    )
                    .on_hover_text(sorted(&r.sets_kept_by_ids).join("\n"));
                }
            });
    }

    fn clean_footer(&mut self, ui: &mut Ui, id: ModelId, ctx: &egui::Context) {
        let mut save = false;
        let mut replace = None;
        let preview = self.current_preview();
        let changes = preview
            .and_then(|p| p.cleaned.as_ref()?.as_ref().ok())
            .is_some_and(|c| !c.report.is_empty());
        let check = preview.and_then(|p| p.check.as_ref());
        let ok = matches!(check, Some(Ok(v)) if v.ok());
        if let Some(e) = &self.clean.save_error {
            ui.add(egui::Label::new(RichText::new(e).color(theme::error())).wrap());
        } else if let Some((_, path)) = &self.clean.saved {
            let text = format!(
                "{}  {}",
                icon::CHECK,
                t!("clean-saved", file = file_name(path))
            );
            ui.add(egui::Label::new(RichText::new(text).color(theme::ok())).truncate())
                .on_hover_text(path.display().to_string());
        }
        ui.horizontal(|ui| {
            match check {
                Some(Ok(v)) if v.ok() => {
                    ui.label(
                        RichText::new(format!("{}  {}", icon::CHECK_CIRCLE, t!("clean-verified")))
                            .color(theme::ok()),
                    )
                    .on_hover_text(t!(
                        "clean-verified-tip",
                        objects = thousands(v.objects),
                        shapes = thousands(v.meshes)
                    ));
                }
                Some(Ok(v)) => {
                    ui.label(
                        RichText::new(format!("{}  {}", icon::WARNING, t!("clean-rejected")))
                            .color(theme::error()),
                    )
                    .on_hover_text(problems(v).join("\n"));
                }
                Some(Err(e)) => {
                    ui.label(RichText::new(e).color(theme::error()));
                }
                None if changes => {
                    ui.spinner();
                    ui.label(t!("clean-verifying"));
                }
                None => {}
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                save = ui
                    .add_enabled(
                        ok && changes,
                        egui::Button::new(format!("{}  {}", icon::FLOPPY_DISK, t!("clean-save"))),
                    )
                    .on_hover_text(t!("clean-save-tip"))
                    .on_disabled_hover_text(if changes {
                        t!("clean-save-wait")
                    } else {
                        t!("clean-nothing")
                    })
                    .clicked();
                if let Some((mid, path)) = &self.clean.saved
                    && *mid == id
                    && ui
                        .button(t!("clean-replace"))
                        .on_hover_text(t!("clean-replace-tip", file = file_name(path)))
                        .clicked()
                {
                    replace = Some(path.clone());
                }
            });
        });
        if save {
            self.save_cleaned(id);
        }
        if let Some(path) = replace {
            self.clean.close();
            self.guarded(Discard::ReplaceModel(id, path), ctx);
        }
    }

    fn save_cleaned(&mut self, id: ModelId) {
        let Some(m) = self.project.scene.model(id) else {
            return;
        };
        let dialog = super::dialog_at(m.path.parent())
            .set_title(t!("clean-save-title"))
            .add_filter("IFC", &["ifc", "IFC"])
            .add_filter(t!("clean-compressed"), &["ifczip", "IFCZIP"])
            .set_file_name(suggested_name(&m.name));
        let Some(dest) = dialog.save_file() else {
            return;
        };
        let dest = match super::named(dest, &["ifc", "ifczip"]) {
            Ok(dest) => dest,
            Err(e) => return self.error = Some(e),
        };
        let mut same = (self.project.scene.models.iter()).filter(|m| same_file(&m.path, &dest));
        match (same.next(), same.next()) {
            (None, _) => {}
            (Some(m), None) if m.id == id => {
                self.clean.over = Some(Over {
                    model: id,
                    keep: true,
                });
                return;
            }
            (Some(m), _) => {
                self.clean.save_error = Some(t!("clean-save-open", model = m.name));
                return;
            }
        }
        let Some(Ok(c)) = self.current_preview().and_then(|p| p.cleaned.as_ref()) else {
            return;
        };
        match save(&dest, c) {
            Ok(()) => {
                self.clean.save_error = None;
                self.clean.saved = Some((id, dest));
            }
            Err(e) => self.clean.save_error = Some(e),
        }
    }

    /// Asks before the cleaned file takes the place of the original.
    pub(super) fn clean_over_dialog(&mut self, ctx: &egui::Context) {
        let Some(over) = &mut self.clean.over else {
            return;
        };
        let id = over.model;
        let Some(name) = self.project.scene.model(id).map(|m| m.name.clone()) else {
            self.clean.over = None;
            return;
        };
        let changed = self.project.model_changed_on_disk(id);
        let (mut go, mut cancel) = (false, false);
        let modal = egui::Modal::new(egui::Id::unique("clareza-clean-over")).show(ctx, |ui| {
            ui.set_width(460.0);
            ui.heading(format!("{}  {}", icon::WARNING, t!("clean-over-title")));
            ui.label(t!("clean-over-about", file = name));
            if changed {
                ui.colored_label(theme::warn(), t!("clean-over-changed"));
            }
            ui.add_space(6.0);
            ui.checkbox(&mut over.keep, t!("clean-over-keep"));
            ui.add_space(8.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                cancel = ui.button(t!("cancel")).clicked();
                go = ui
                    .button(RichText::new(t!("clean-over-go")).strong())
                    .clicked();
            });
        });
        if go {
            let keep = over.keep;
            self.clean.over = None;
            match self.clean_over(id, keep) {
                // The edits are in the file too: there is nothing to discard.
                Ok(path) => {
                    self.clean.close();
                    self.spawn_load(path, Some(id), None, ctx);
                }
                Err(e) => self.clean.save_error = Some(e),
            }
        } else if cancel || modal.should_close() {
            self.clean.over = None;
        }
    }

    fn clean_over(&mut self, id: ModelId, keep: bool) -> Result<PathBuf, String> {
        if let Some(r) = self.edit.review.as_ref().filter(|r| r.has_model(id)) {
            return Err(r.held().into());
        }
        let m = (self.project.scene.model(id)).ok_or(t!("model-not-found"))?;
        let path = m.path.clone();
        // Only what is on screen, and passed the check.
        let preview = self.current_preview().ok_or(t!("clean-save-wait"))?;
        let (Some(Ok(done)), Some(Ok(check))) = (&preview.cleaned, &preview.check) else {
            return Err(t!("clean-save-wait").into());
        };
        if !check.ok() || !Arc::ptr_eq(&preview.key.model, &m.model) {
            return Err(t!("clean-save-wait").into());
        }
        let copy = save_over(&path, done, keep)?;
        self.project.save_over_model(id);
        // The edits are in it: saving them before it is read again would write
        // the file that was not cleaned over this one.
        self.project.edits.mark_saved(id);
        self.edit.set_notice(match copy {
            Some(copy) => t!(
                "clean-over-done-copy",
                file = file_name(&path),
                copy = file_name(&copy)
            ),
            None => t!("clean-over-done", file = file_name(&path)),
        });
        Ok(path)
    }
}
