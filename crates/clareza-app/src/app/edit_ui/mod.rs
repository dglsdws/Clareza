//! Editing of IFC information in the viewer (Properties panel, batch editing,
//! Undo/Redo history, direct atomic saving / Save as and automatic revalidation
//! of IDS and Integrity).

mod batch;
mod single;

use clareza_core::scene::is_spatial;
use clareza_core::typed::{AUTOMATIC, draft_of};
use clareza_core::work::By;
use clareza_i18n::t;
use std::collections::HashMap;
use std::path::Path;
use std::time::{Duration, Instant};

use clareza_core::bench::Bench;
use clareza_core::disk::Stamp;
use clareza_core::locate::same_file;
use clareza_core::model_edits::ModelEdits;
use clareza_edit::{
    EditOp, EditableAttr, EditableAttrKind, MaterialScope, ModelHistory, PropertyScope,
    RelocationKind, editable_attributes, element_materials,
};
use clareza_model::{Attribute, ElementInfo, EntityId, IfcModel};
use eframe::egui::{self, Align, CornerRadius, Frame, Layout, Margin, RichText, Ui};
use egui_phosphor::regular as icon;

use super::ai_model::Review;
use super::changed_ui::Saving;
use super::navigator::icon_button;
use super::reclass_ui::ReclassDraft;
use super::{ClarezaApp, file_name, nothing};
use crate::scene::{ElemKey, ModelId};
use crate::theme;

/// Instance limit for rerunning the integrity check automatically after each
/// edit; larger models are only marked as outdated, to rerun with 1 click.
const AUTO_REVALIDATE_INTEGRITY_MAX: usize = 250_000;

/// Edit draft of the attributes of a selected element.
#[derive(Default)]
struct SingleDraft {
    key: Option<ElemKey>,
    /// Editable attributes of the occurrence (`attribute_name -> text`).
    elem_attrs: HashMap<String, String>,
    address: HashMap<String, String>,
    /// Editable attributes of the associated `IfcTypeObject` (`attribute_name
    /// -> text`).
    type_attrs: HashMap<String, String>,
    /// Map `(pset_name, prop_name) -> edited text`.
    props: HashMap<(String, String), String>,
    /// Scope of the Pset editing (default: only this occurrence /
    /// copy-on-write).
    pset_scope: PropertyScope,
    /// Spatial container selected in the relocation combo box.
    target_spatial: Option<EntityId>,
    reloc_kind: RelocationKind,
    adjust_placement: bool,
    /// Rename draft by `material_id`.
    mat_names: HashMap<EntityId, String>,
    mat_scope: MaterialScope,
    new_mat_name: String,
    new_mat_cat: String,
}

impl SingleDraft {
    fn sync_from(&mut self, key: ElemKey, info: &ElementInfo, model: Option<&IfcModel>) {
        self.key = Some(key);
        self.elem_attrs.clear();
        self.address.clear();
        self.type_attrs.clear();
        if let Some(m) = model {
            for a in editable_attributes(m, key.id) {
                self.elem_attrs
                    .insert(a.name.to_owned(), a.current.unwrap_or_default());
            }
            if let Some(t) = &info.type_object {
                for a in editable_attributes(m, t.id) {
                    self.type_attrs
                        .insert(a.name.to_owned(), a.current.unwrap_or_default());
                }
            }
        }
        self.props.clear();
        for set in &info.property_sets {
            for p in &set.properties {
                if p.children.is_empty() {
                    self.props
                        .entry((set.name.clone(), p.name.clone()))
                        .or_insert_with(|| draft_of(&set.name, p));
                }
            }
        }
        self.target_spatial = info.location.last().map(|s| s.id);
        self.reloc_kind = if model.is_some_and(|m| is_spatial(m, key.id)) {
            RelocationKind::Aggregate
        } else {
            RelocationKind::Contain
        };
        self.adjust_placement = true;
        self.mat_names.clear();
        if let Some(m) = model {
            for em in element_materials(m, key.id) {
                self.mat_names.insert(em.material_id, em.name);
            }
        }
    }
}

/// Draft for adding a new property to a Pset.
struct NewPropDraft {
    pset: String,
    prop: String,
    ifc_type: String,
    value: String,
}

impl Default for NewPropDraft {
    fn default() -> Self {
        Self {
            pset: String::new(),
            prop: String::new(),
            ifc_type: "IFCLABEL".into(),
            value: String::new(),
        }
    }
}

/// Draft for linking a system or classification.
#[derive(Default)]
struct RelDraft {
    system_name: String,
    cls_system: String,
    cls_code: String,
    cls_name: String,
}

/// Batch edit draft (multiple selected elements).
struct BatchDraft {
    attr_on_type: bool,
    attr_name: String,
    attr_value: String,
    pset_name: String,
    prop_name: String,
    prop_type: String,
    prop_value: String,
    pset_scope: PropertyScope,
    target_spatial: Option<EntityId>,
    adjust_placement: bool,
    system_name: String,
    cls_system: String,
    cls_code: String,
    cls_name: String,
    mat_name: String,
    mat_cat: String,
}

impl Default for BatchDraft {
    fn default() -> Self {
        Self {
            attr_on_type: false,
            attr_name: "Description".into(),
            attr_value: String::new(),
            pset_name: String::new(),
            prop_name: String::new(),
            prop_type: AUTOMATIC.into(),
            prop_value: String::new(),
            pset_scope: PropertyScope::OccurrenceOnly,
            target_spatial: None,
            adjust_placement: true,
            system_name: String::new(),
            cls_system: String::new(),
            cls_code: String::new(),
            cls_name: String::new(),
            mat_name: String::new(),
            mat_cat: String::new(),
        }
    }
}

/// Full state of IFC information editing in the viewer.
#[derive(Default)]
pub(super) struct EditState {
    /// Edit mode active in the Properties panel.
    pub enabled: bool,
    /// Change from the AI or a script that the user has not yet applied or
    /// discarded.
    pub review: Option<Review>,
    /// Short confirmation message shown briefly after editing or saving.
    notice: Option<(String, Instant)>,
    single: SingleDraft,
    new_prop: NewPropDraft,
    rel: RelDraft,
    batch: BatchDraft,
    pub reclass: ReclassDraft,
}

impl EditState {
    pub fn clear_model(&mut self, id: ModelId) {
        if self.single.key.is_some_and(|k| k.model == id) {
            self.single.key = None;
        }
    }

    pub fn clear_all(&mut self) {
        self.single.key = None;
        self.notice = None;
    }

    /// The fields read the values again.
    pub fn forget_drafts(&mut self) {
        self.single.key = None;
    }

    pub fn is_model_dirty(&self, edits: &ModelEdits, id: ModelId) -> bool {
        let settled = match self.review.as_ref().and_then(|r| r.history_before(id)) {
            Some(before) => before,
            None => edits.get(id),
        };
        settled.is_some_and(ModelHistory::is_dirty)
    }

    pub fn has_unsaved(&self, edits: &ModelEdits) -> bool {
        edits.models().any(|id| self.is_model_dirty(edits, id))
    }

    /// The user is reviewing what one of their scripts changed.
    pub fn reviews_script(&self) -> bool {
        self.reviews_by(By::Script)
    }

    /// Or what one from the AI changed.
    pub fn reviews_ai_script(&self) -> bool {
        self.reviews_by(By::AiScript)
    }

    pub fn reviews_extension(&self) -> bool {
        self.reviews_by(By::Extension)
    }

    fn reviews_by(&self, by: By) -> bool {
        (self.review.as_ref()).is_some_and(|r| r.by() == by && !r.is_building())
    }

    pub fn is_under_review(&self, id: ModelId) -> bool {
        (self.review.as_ref()).is_some_and(|r| r.has_model(id))
    }

    pub fn active_notice(&self) -> Option<&str> {
        self.notice
            .as_ref()
            .filter(|(_, t)| t.elapsed() < Duration::from_secs(5))
            .map(|(s, _)| s.as_str())
    }

    pub fn set_notice(&mut self, msg: impl Into<String>) {
        self.notice = Some((msg.into(), Instant::now()));
    }
}

impl ClarezaApp {
    /// Applies a set of operations grouped by model as a single Undo step.
    pub(super) fn apply_edit_step(
        &mut self,
        label: impl Into<String>,
        per_model: Vec<(ModelId, Vec<EditOp>)>,
    ) {
        let label = label.into();
        if let Some(r) = &self.edit.review {
            self.error = Some(r.held().into());
            return;
        }
        match self.edit_models(&label, per_model) {
            Ok(touched) if touched.is_empty() => {}
            Ok(touched) => {
                self.record_models(label.clone(), touched);
                self.edit.set_notice(label);
            }
            Err(e) => self.error = Some(e),
        }
    }

    /// Updates UI caches and revalidates IDS and Integrity after an
    /// edit/undo/redo (without touching the 3D geometry or the GPU).
    pub(super) fn after_metadata_edit(&mut self) {
        // The panel fields read again.
        self.edit.single.key = None;
        self.error = None;
        self.checks = None;
        self.nav = None;
        self.search_dirty = true;
        self.table.mark_dirty();
        self.project.rule_results.clear();
        self.rules.mark_dirty();
        self.edit.reclass.mark_dirty();
        self.color_dirty = true;
        self.info = self.info_of(self.project.view.primary);
        // By the georeference, which can be edited.
        self.realign_pending |= self.project.scene.is_out_of_place();

        self.ids.dirty = true;
        if !self.project.ids.is_empty() {
            self.ensure_ids_reports();
        }
        self.integrity.mark_dirty();
        self.verify.mark_dirty();
        let total_entities: usize = self
            .project
            .scene
            .models
            .iter()
            .map(|m| m.model.len())
            .sum();
        if !self.project.integrity.is_empty() && total_entities <= AUTO_REVALIDATE_INTEGRITY_MAX {
            self.run_integrity_check();
        }
    }

    /// Saves all modified IFC models directly (atomic overwrite).
    pub(super) fn save_modified_ifcs(&mut self) {
        let dirty_ids: Vec<ModelId> = self
            .project
            .scene
            .models
            .iter()
            .filter(|m| self.edit.is_model_dirty(&self.project.edits, m.id))
            .map(|m| m.id)
            .collect();
        self.save_ifcs(dirty_ids);
    }

    /// Saves these models in their own files, those that still have something
    /// to save.
    pub(super) fn save_ifcs(&mut self, mut dirty_ids: Vec<ModelId>) {
        dirty_ids.retain(|&id| self.edit.is_model_dirty(&self.project.edits, id));
        if dirty_ids.is_empty()
            || self.asks_before_saving(&dirty_ids, false, Saving::Models(dirty_ids.clone()))
        {
            return;
        }
        let mut saved_names = Vec::new();
        for mid in dirty_ids {
            if let Err(e) = self.save_model_to_current_path(mid) {
                self.error = Some(e);
                return;
            }
            if let Some(m) = self.project.scene.model(mid) {
                saved_names.push(m.name.clone());
            }
        }
        // What had prevented it before.
        self.error = None;
        let msg = if saved_names.len() == 1 {
            t!("edit-saved", name = saved_names[0])
        } else {
            t!("edit-saved-files", count = saved_names.len())
        };
        self.edit.set_notice(msg);
    }

    /// Saves a specific model directly to its original file.
    pub(super) fn save_model_to_current_path(&mut self, mid: ModelId) -> Result<(), String> {
        let Some(m) = self.project.scene.model(mid) else {
            return Err(t!("model-not-found").into());
        };
        let path = m.path.clone();
        self.save_model_to(mid, &path)?;
        self.edit
            .set_notice(t!("edit-saved", name = file_name(&path)));
        Ok(())
    }

    /// Writes the model to `dest`, which becomes its file.
    pub(super) fn save_model_to(&mut self, mid: ModelId, dest: &Path) -> Result<(), String> {
        let m = self.project.scene.model(mid).ok_or(t!("model-not-found"))?;
        if let Some(r) = self.edit.review.as_ref().filter(|r| r.has_model(mid)) {
            return Err(r.held().into());
        }
        let moved = m.path != dest;
        self.project
            .edits
            .write(&mut self.project.scene, mid, dest)?;
        if moved {
            let old_names = self.clash_model_names();
            if let Some(entry) = self.project.scene.model_mut(mid) {
                entry.path = dest.to_owned();
                entry.disk = Stamp::of(dest);
                entry.name = file_name(dest);
            }
            self.after_model_renamed(&old_names);
            self.nav = None;
        }
        Ok(())
    }

    /// "Save IFC as…" dialog for the active model (or the first open one).
    pub(super) fn save_ifc_as_dialog(&mut self, target_model: Option<ModelId>) {
        let mid = target_model
            .or_else(|| self.project.view.primary.map(|k| k.model))
            .or_else(|| {
                self.project
                    .scene
                    .models
                    .iter()
                    .find(|m| self.edit.is_model_dirty(&self.project.edits, m.id))
                    .map(|m| m.id)
            })
            .or_else(|| self.project.scene.models.first().map(|m| m.id));
        let Some(mid) = mid else {
            return;
        };
        let Some(m) = self.project.scene.model(mid) else {
            return;
        };
        let dialog = super::dialog_at(m.path.parent())
            .set_title(t!("edit-save-as-title"))
            .add_filter("IFC", &["ifc", "IFC"])
            .add_filter(t!("edit-zipped-ifc"), &["ifczip", "IFCZIP"])
            .set_file_name(&m.name);
        let Some(dest) = dialog.save_file() else {
            return;
        };
        let dest = match super::named(dest, &["ifc", "ifczip"]) {
            Ok(dest) => dest,
            Err(e) => return self.error = Some(e),
        };
        let own = (self.project.scene.model(mid)).is_some_and(|m| same_file(&m.path, &dest));
        if own && self.asks_before_saving(&[mid], false, Saving::Models(vec![mid])) {
            return;
        }
        match self.save_model_to(mid, &dest) {
            Ok(()) => (self.edit).set_notice(t!("edit-saved-as", name = file_name(&dest))),
            Err(e) => self.error = Some(e),
        }
    }

    // ------------------------------------------------------------- UI in the panel

    /// Compact edit bar at the top of the Properties panel.
    pub(super) fn properties_edit_toolbar(&mut self, ui: &mut Ui, active_model: ModelId) {
        let dirty = self.edit.is_model_dirty(&self.project.edits, active_model)
            || self.edit.has_unsaved(&self.project.edits);
        ui.horizontal(|ui| {
            if ui
                .selectable_label(
                    self.edit.enabled,
                    format!("{}  {}", icon::PENCIL_SIMPLE, t!("edit")),
                )
                .on_hover_text(t!("edit-toggle-tip"))
                .clicked()
            {
                self.edit.enabled = !self.edit.enabled;
                self.edit.single.key = None;
            }
            let [undo, redo] = self.undo_buttons();
            ui.add_enabled_ui(undo.2, |ui| {
                if icon_button(ui, undo.0, &undo.1) {
                    self.undo();
                }
            });
            ui.add_enabled_ui(redo.2, |ui| {
                if icon_button(ui, redo.0, &redo.1) {
                    self.redo();
                }
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if icon_button(ui, icon::FLOPPY_DISK_BACK, t!("edit-save-as")) {
                    self.save_ifc_as_dialog(Some(active_model));
                }
                ui.add_enabled_ui(dirty, |ui| {
                    let btn_txt = if dirty {
                        RichText::new(format!("{} {}", icon::FLOPPY_DISK, t!("save")))
                            .color(theme::accent_text())
                            .strong()
                    } else {
                        RichText::new(format!("{} {}", icon::FLOPPY_DISK, t!("save")))
                    };
                    if ui
                        .button(btn_txt)
                        .on_hover_text(t!("edit-save-tip"))
                        .clicked()
                    {
                        self.save_modified_ifcs();
                    }
                });
            });
        });

        if let Some(msg) = self.edit.active_notice() {
            Frame::new()
                .fill(theme::ok().gamma_multiply(0.18))
                .corner_radius(CornerRadius::same(theme::RADIUS))
                .inner_margin(Margin::symmetric(6, 3))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(
                        RichText::new(format!("{}  {msg}", icon::CHECK_CIRCLE))
                            .small()
                            .color(theme::ok()),
                    );
                });
        }
        ui.add_space(4.0);
    }
}

fn non_empty_trimmed(s: &str) -> Option<String> {
    let t = s.trim();
    if t.is_empty() {
        None
    } else {
        Some(t.to_owned())
    }
}

/// A line of a grid: the label and the text field.
fn field(ui: &mut Ui, w: f32, label: &str, text: &mut String, hint: &str) {
    ui.label(RichText::new(label).weak());
    ui.add(
        egui::TextEdit::singleline(text)
            .hint_text(hint)
            .clip_text(true)
            .desired_width(w),
    );
    ui.end_row();
}

/// Draws a grid with the attributes of an entity (occurrence or
/// `IfcTypeObject`), highlighting missing required ones in red. Those in `all`
/// that are not edited here only show, each in its place.
pub(super) fn render_schema_attrs_grid(
    ui: &mut Ui,
    grid_id: impl std::hash::Hash + std::fmt::Debug,
    of: Option<(&str, EntityId)>,
    all: &[Attribute],
    attrs: &[EditableAttr],
    drafts: &mut HashMap<String, String>,
) -> bool {
    // Limited fixed width for the label column: long names such as
    // `ApplicableOccurrence` are truncated with a tooltip instead of pushing
    // the SidePanel.
    let label_w = (ui.available_width() * 0.42).min(104.0);
    let field_w = (ui.available_width() - label_w - 14.0).max(60.0);
    let text_w = (field_w - 8.0).max(52.0);
    let mut submit = false;
    egui::Grid::new(grid_id)
        .num_columns(2)
        .spacing([6.0, 4.0])
        .show(ui, |ui| {
            let fixed = |ui: &mut Ui, name: &str, text: &str| {
                left_label(ui, label_w, egui::Label::new(RichText::new(name).weak()))
                    .on_hover_text(name);
                match text.is_empty() {
                    true => nothing(ui),
                    false => left_label(ui, field_w, egui::Label::new(text)).on_hover_text(text),
                };
                ui.end_row();
            };
            if let Some((class, id)) = of {
                fixed(ui, t!("class"), &format!("{class}  ·  #{id}"));
            }

            let editable = |name: &str| attrs.iter().find(|a| a.name == name);
            let rows: Vec<Result<&EditableAttr, &Attribute>> = match all {
                [] => attrs.iter().map(Ok).collect(),
                all => (all.iter())
                    .map(|a| editable(&a.property.name).ok_or(a))
                    .collect(),
            };
            for row in rows {
                let a = match row {
                    Ok(a) => a,
                    Err(a) => {
                        fixed(ui, &a.property.name, &a.property.value);
                        continue;
                    }
                };
                let label_txt = if a.required {
                    format!("{} *", a.name)
                } else {
                    a.name.to_owned()
                };
                let val = drafts
                    .entry(a.name.to_owned())
                    .or_insert_with(|| a.current.clone().unwrap_or_default());
                // Also a blank text, which is there but says nothing.
                let empty = a.required && val.trim().is_empty();
                let rich = if empty {
                    RichText::new(&label_txt).color(theme::error()).strong()
                } else {
                    RichText::new(&label_txt).weak()
                };
                let tip = if empty && a.is_missing_required {
                    t!("edit-missing-tip", name = a.name)
                } else if empty {
                    t!("window-attribute-missing").to_owned()
                } else {
                    a.name.to_owned()
                };
                left_label(ui, label_w, egui::Label::new(rich)).on_hover_text(tip);

                match a.kind {
                    EditableAttrKind::Enum(variants) => {
                        let cur = if val.is_empty() {
                            if a.is_missing_required {
                                t!("edit-missing-pick")
                            } else {
                                t!("edit-empty")
                            }
                        } else {
                            val.as_str()
                        };
                        egui::ComboBox::from_id_salt(("schema_enum", a.name))
                            .width(field_w)
                            .truncate()
                            .selected_text(cur)
                            .show_ui(ui, |ui| {
                                if !a.required {
                                    ui.selectable_value(val, String::new(), t!("edit-empty"));
                                }
                                for &v in variants {
                                    ui.selectable_value(val, v.to_owned(), v);
                                }
                            });
                    }
                    EditableAttrKind::Bool | EditableAttrKind::Logical => {
                        let cur = match val.as_str() {
                            "T" => t!("edit-yes"),
                            "F" => t!("edit-no"),
                            "U" => t!("edit-unknown"),
                            "" => t!("edit-empty"),
                            other => other,
                        };
                        egui::ComboBox::from_id_salt(("schema_bool", a.name))
                            .width(field_w)
                            .truncate()
                            .selected_text(cur)
                            .show_ui(ui, |ui| {
                                if !a.required {
                                    ui.selectable_value(val, String::new(), t!("edit-empty"));
                                }
                                ui.selectable_value(val, "T".to_owned(), t!("edit-yes"));
                                ui.selectable_value(val, "F".to_owned(), t!("edit-no"));
                                if matches!(a.kind, EditableAttrKind::Logical) {
                                    ui.selectable_value(val, "U".to_owned(), t!("edit-unknown"));
                                }
                            });
                    }
                    EditableAttrKind::Lines => {
                        ui.add(
                            egui::TextEdit::multiline(val)
                                .desired_rows(1)
                                .desired_width(text_w),
                        )
                        .on_hover_text(t!("file-info-lines"));
                    }
                    EditableAttrKind::Text
                    | EditableAttrKind::Integer
                    | EditableAttrKind::Real
                    | EditableAttrKind::Angle => {
                        if ui
                            .add(
                                egui::TextEdit::singleline(val)
                                    .clip_text(true)
                                    .desired_width(text_w),
                            )
                            .lost_focus()
                            && ui.input(|i| i.key_pressed(egui::Key::Enter))
                        {
                            submit = true;
                        }
                    }
                }
                ui.end_row();
            }
        });
    submit
}

/// Left-aligned fixed-width label (`add_sized` centers), with truncation and a
/// tooltip when it does not fit.
pub(super) fn left_label(ui: &mut Ui, width: f32, label: egui::Label) -> egui::Response {
    ui.allocate_ui_with_layout(
        egui::vec2(width, 18.0),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.set_min_width(width);
            ui.add(label.truncate())
        },
    )
    .inner
}
