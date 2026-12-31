//! The Properties panel with several elements, being edited: what is typed goes
//! to all of them.

use std::collections::BTreeMap;

use clareza_core::typed::{AUTOMATIC, NewValues, batch_values};
use clareza_edit::{
    AttrValue, EditOp, EditableAttrKind, RelocationKind, common_prop_types, editable_attributes,
};
use clareza_i18n::t;
use clareza_model::EntityId;
use eframe::egui::{self, Align, CornerRadius, Frame, Layout, Margin, RichText, Ui};
use egui_phosphor::regular as icon;

use super::{field, non_empty_trimmed};
use crate::app::ClarezaApp;
use crate::app::reclass_ui::{ByModel, EditStep};
use crate::scene::ModelId;
use crate::theme;

/// What a section wants done.
type Step = Option<EditStep>;

/// The same operation in all of them.
fn each(by_model: &ByModel, op: impl Fn(EntityId) -> EditOp) -> Vec<(ModelId, Vec<EditOp>)> {
    (by_model.iter())
        .map(|(&mid, ids)| (mid, ids.iter().map(|&id| op(id)).collect()))
        .collect()
}

fn count(by_model: &ByModel) -> usize {
    by_model.values().map(Vec::len).sum()
}

/// Width of the fields that have a label beside them.
fn field_width(ui: &Ui) -> f32 {
    (ui.available_width() - 100.0).max(60.0)
}

impl ClarezaApp {
    /// Batch edit form for all selected elements (`selected.len() > 1`).
    pub(in crate::app) fn edit_batch_panel(&mut self, ui: &mut Ui) {
        let mut by_model: BTreeMap<ModelId, Vec<EntityId>> = BTreeMap::new();
        for &gi in &self.project.view.selected {
            if let Some(k) = self.project.scene.key_of(gi)
                && !self.project.scene.is_reference(gi)
            {
                by_model.entry(k.model).or_default().push(k.id);
            }
        }
        for ids in by_model.values_mut() {
            ids.sort_unstable();
            ids.dedup();
        }
        let by_model = &by_model;
        let total = count(by_model);
        if total == 0 {
            return;
        }

        Frame::new()
            .fill(theme::accent().gamma_multiply(0.16))
            .corner_radius(CornerRadius::same(theme::RADIUS))
            .inner_margin(Margin::symmetric(8, 5))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    RichText::new(format!(
                        "{}  {}",
                        icon::STACK_SIMPLE,
                        t!("edit-batch", total = total)
                    ))
                    .strong()
                    .color(theme::strong()),
                );
            });
        ui.add_space(4.0);

        let w = field_width(ui);
        let mut pending = self.batch_attribute(ui, w, by_model);
        pending = self.reclass_section(ui, by_model).or(pending);
        pending = self.batch_pset(ui, w, by_model).or(pending);
        pending = self.batch_move(ui, by_model).or(pending);
        pending = self.batch_material(ui, w, by_model).or(pending);
        pending = self.batch_system(ui, w, by_model).or(pending);
        if let Some((label, per)) = pending {
            self.apply_edit_step(label, per);
        }
    }

    /// Whose attribute changes: the elements, or their types.
    fn attribute_targets(&self, by_model: &ByModel) -> ByModel {
        if !self.edit.batch.attr_on_type {
            return by_model.clone();
        }
        let types = |(&mid, ids): (&ModelId, &Vec<EntityId>)| {
            let m = self.project.scene.model(mid)?;
            let mut out: Vec<EntityId> = (ids.iter())
                .filter_map(|&eid| m.model.element_info(eid)?.type_object.map(|t| t.id))
                .collect();
            out.sort_unstable();
            out.dedup();
            (!out.is_empty()).then_some((mid, out))
        };
        by_model.iter().filter_map(types).collect()
    }

    /// An attribute, on the elements or on their types.
    fn batch_attribute(&mut self, ui: &mut Ui, w: f32, by_model: &ByModel) -> Step {
        let batch_targets = self.attribute_targets(by_model);
        let target_count = count(&batch_targets);

        // Collects all editable schema attributes available in the selected
        // targets.
        let mut avail_attrs: BTreeMap<&'static str, Option<EditableAttrKind>> = BTreeMap::new();
        for (&mid, ids) in &batch_targets {
            if let Some(m) = self.project.scene.model(mid) {
                for &eid in ids.iter().take(64) {
                    for a in editable_attributes(&m.model, eid) {
                        avail_attrs
                            .entry(a.name)
                            .and_modify(|prev| {
                                if *prev != Some(a.kind) {
                                    *prev = None;
                                }
                            })
                            .or_insert(Some(a.kind));
                    }
                }
            }
        }
        if !avail_attrs.is_empty()
            && !avail_attrs.contains_key(self.edit.batch.attr_name.as_str())
            && let Some(&first) = avail_attrs.keys().next()
        {
            self.edit.batch.attr_name = first.to_owned();
            self.edit.batch.attr_value.clear();
        }
        let selected_kind = avail_attrs
            .get(self.edit.batch.attr_name.as_str())
            .copied()
            .flatten();

        let mut pending = None;
        egui::CollapsingHeader::new(t!("edit-batch-attribute"))
            .id_salt("batch_attr")
            .default_open(true)
            .show(ui, |ui| {
                if ui
                    .checkbox(&mut self.edit.batch.attr_on_type, t!("edit-batch-on-type"))
                    .on_hover_text(t!("edit-batch-on-type-tip"))
                    .changed()
                {
                    self.edit.batch.attr_value.clear();
                }
                self.attribute_fields(ui, w, &avail_attrs, selected_kind);
                let on_type = self.edit.batch.attr_on_type;
                let targets = |n: usize| match on_type {
                    true => t!("edit-type-count", total = n),
                    false => t!("element-count", total = n),
                };
                ui.add_enabled_ui(target_count > 0, |ui| {
                    if ui
                        .button(format!(
                            "{}  {}",
                            icon::CHECK,
                            t!("edit-apply-to", target = targets(target_count))
                        ))
                        .clicked()
                    {
                        let is_enum = matches!(selected_kind, Some(EditableAttrKind::Enum(_)));
                        pending = self.attribute_step(&batch_targets, is_enum);
                    }
                });
            });
        pending
    }

    fn attribute_fields(
        &mut self,
        ui: &mut Ui,
        w: f32,
        avail_attrs: &BTreeMap<&'static str, Option<EditableAttrKind>>,
        selected_kind: Option<EditableAttrKind>,
    ) {
        egui::Grid::new("batch_attr_grid")
            .num_columns(2)
            .spacing([6.0, 4.0])
            .show(ui, |ui| {
                ui.label(RichText::new(t!("edit-batch-field")).weak());
                egui::ComboBox::from_id_salt("batch_attr_cb")
                    .width(w)
                    .truncate()
                    .selected_text(&self.edit.batch.attr_name)
                    .show_ui(ui, |ui| {
                        for &name in avail_attrs.keys() {
                            if ui
                                .selectable_value(
                                    &mut self.edit.batch.attr_name,
                                    name.to_owned(),
                                    name,
                                )
                                .changed()
                            {
                                self.edit.batch.attr_value.clear();
                            }
                        }
                    });
                ui.end_row();
                ui.label(RichText::new(t!("value")).weak());
                match selected_kind {
                    Some(EditableAttrKind::Enum(variants)) => {
                        let cur = if self.edit.batch.attr_value.is_empty() {
                            t!("edit-empty-null")
                        } else {
                            self.edit.batch.attr_value.as_str()
                        };
                        egui::ComboBox::from_id_salt("batch_attr_enum_val")
                            .width(w)
                            .truncate()
                            .selected_text(cur)
                            .show_ui(ui, |ui| {
                                ui.selectable_value(
                                    &mut self.edit.batch.attr_value,
                                    String::new(),
                                    t!("edit-empty-null"),
                                );
                                for &v in variants {
                                    ui.selectable_value(
                                        &mut self.edit.batch.attr_value,
                                        v.to_owned(),
                                        v,
                                    );
                                }
                            });
                    }
                    _ => {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.edit.batch.attr_value)
                                .hint_text(t!("edit-empty-clears"))
                                .clip_text(true)
                                .desired_width(w),
                        );
                    }
                }
                ui.end_row();
            });
    }

    /// The chosen attribute with the typed value, in all the `batch_targets`.
    fn attribute_step(&self, batch_targets: &ByModel, is_enum: bool) -> Step {
        let on_type = self.edit.batch.attr_on_type;
        let targets = |n: usize| match on_type {
            true => t!("edit-type-count", total = n),
            false => t!("element-count", total = n),
        };
        let target_count = count(batch_targets);
        let attr = self.edit.batch.attr_name.clone();
        let raw = self.edit.batch.attr_value.clone();
        let val = if raw.is_empty() {
            AttrValue::Null
        } else if is_enum || attr == "PredefinedType" {
            AttrValue::Enum(raw)
        } else {
            AttrValue::Text(raw)
        };
        // Mixed classes: those without the attribute are left
        // out, instead of failing the whole batch.
        let mut skipped = 0usize;
        let per: Vec<(ModelId, Vec<EditOp>)> = batch_targets
            .iter()
            .map(|(&mid, ids)| {
                let model = self.project.scene.model(mid).map(|m| &*m.model);
                let ops: Vec<EditOp> = ids
                    .iter()
                    .filter(|&&eid| {
                        let has = model
                            .and_then(|m| m.entity(eid))
                            .is_some_and(|e| e.attr_index(&attr).is_some());
                        skipped += usize::from(!has);
                        has
                    })
                    .map(|&eid| EditOp::SetAttribute {
                        entity: eid,
                        attr: attr.clone(),
                        value: val.clone(),
                    })
                    .collect();
                (mid, ops)
            })
            .filter(|(_, ops)| !ops.is_empty())
            .collect();
        let applied = target_count - skipped;
        let label = if skipped > 0 {
            t!(
                "edit-step-batch-attribute-some",
                attr = attr,
                target = targets(applied),
                skipped = skipped
            )
        } else {
            t!(
                "edit-step-batch-attribute",
                attr = attr,
                target = targets(target_count)
            )
        };
        (!per.is_empty()).then_some((label, per))
    }

    /// A property, with the value typed, or removed.
    fn batch_pset(&mut self, ui: &mut Ui, w: f32, by_model: &ByModel) -> Step {
        let total = count(by_model);
        let mut pending = None;
        egui::CollapsingHeader::new(t!("edit-batch-pset"))
            .id_salt("batch_pset")
            .default_open(true)
            .show(ui, |ui| {
                egui::Grid::new("batch_pset_grid")
                    .num_columns(2)
                    .spacing([6.0, 4.0])
                    .show(ui, |ui| {
                        field(
                            ui,
                            w,
                            "Pset",
                            &mut self.edit.batch.pset_name,
                            t!("edit-pset-hint"),
                        );
                        field(
                            ui,
                            w,
                            t!("edit-batch-prop"),
                            &mut self.edit.batch.prop_name,
                            t!("edit-property-hint"),
                        );
                        ui.label(RichText::new(t!("type")).weak());
                        let ty = &self.edit.batch.prop_type;
                        let shown = match ty.as_str() {
                            AUTOMATIC => t!("type-automatic"),
                            ty => ty,
                        };
                        egui::ComboBox::from_id_salt("batch_prop_type")
                            .width(w)
                            .truncate()
                            .selected_text(shown)
                            .show_ui(ui, |ui| {
                                ui.selectable_value(
                                    &mut self.edit.batch.prop_type,
                                    AUTOMATIC.to_owned(),
                                    t!("type-automatic"),
                                )
                                .on_hover_text(t!("type-automatic-tip"));
                                for (ty, label) in common_prop_types() {
                                    ui.selectable_value(
                                        &mut self.edit.batch.prop_type,
                                        ty.to_owned(),
                                        label,
                                    );
                                }
                            })
                            .response
                            .on_hover_text(t!("type-automatic-tip"));
                        ui.end_row();
                        field(ui, w, t!("value"), &mut self.edit.batch.prop_value, "");
                    });
                let ok = !self.edit.batch.pset_name.trim().is_empty()
                    && !self.edit.batch.prop_name.trim().is_empty();
                ui.horizontal_wrapped(|ui| {
                    ui.add_enabled_ui(ok, |ui| {
                        if ui
                            .button(format!(
                                "{}  {}",
                                icon::CHECK,
                                t!("edit-batch-set", total = total)
                            ))
                            .clicked()
                        {
                            match self.property_step(by_model) {
                                Ok(step) => pending = Some(step),
                                Err(e) => self.error = Some(e),
                            }
                        }
                        if ui
                            .button(format!(
                                "{}  {}",
                                icon::TRASH,
                                t!("edit-batch-remove", total = total)
                            ))
                            .clicked()
                        {
                            let scope = self.edit.batch.pset_scope;
                            let pset = self.edit.batch.pset_name.trim().to_owned();
                            let prop = self.edit.batch.prop_name.trim().to_owned();
                            let per = each(by_model, |eid| EditOp::RemoveProperty {
                                entity: eid,
                                pset: pset.clone(),
                                prop: prop.clone(),
                                scope,
                            });
                            pending = Some((
                                t!(
                                    "edit-step-batch-remove",
                                    pset = pset,
                                    prop = prop,
                                    total = total
                                ),
                                per,
                            ));
                        }
                    });
                });
            });
        pending
    }

    fn property_step(&self, by_model: &ByModel) -> Result<EditStep, String> {
        let total = count(by_model);
        let b = &self.edit.batch;
        let pset = b.pset_name.trim().to_owned();
        let prop = b.prop_name.trim().to_owned();
        let models: Vec<_> = (by_model.iter())
            .filter_map(|(&mid, ids)| {
                let m = self.project.scene.model(mid)?;
                Some((mid, &*m.model, ids.as_slice()))
            })
            .collect();
        let key = (pset.as_str(), prop.as_str());
        let scope = b.pset_scope;
        let ops = |values: NewValues| {
            (values.into_iter())
                .map(|(entity, value)| EditOp::SetProperty {
                    entity,
                    pset: pset.clone(),
                    prop: prop.clone(),
                    value,
                    scope,
                })
                .collect()
        };
        let per = batch_values(&models, key, &b.prop_type, &b.prop_value)?;
        let per = per
            .into_iter()
            .map(|(mid, values)| (mid, ops(values)))
            .collect();
        let label = t!(
            "edit-step-batch-set",
            pset = pset,
            prop = prop,
            total = total
        );
        Ok((label, per))
    }

    /// To another place, when all belong to the same model.
    fn batch_move(&mut self, ui: &mut Ui, by_model: &ByModel) -> Step {
        let total = count(by_model);
        let mut models = by_model.iter();
        let (Some((&only_mid, ids)), None) = (models.next(), models.next()) else {
            return None;
        };
        let containers = self.project.scene.containers(only_mid);
        if containers.is_empty() {
            return None;
        }
        let mut pending = None;
        egui::CollapsingHeader::new(t!("edit-batch-move"))
            .id_salt("batch_spatial")
            .default_open(false)
            .show(ui, |ui| {
                let cur_label = self
                    .edit
                    .batch
                    .target_spatial
                    .and_then(|cid| containers.iter().find(|c| c.0 == cid).map(|c| c.1.as_str()))
                    .unwrap_or(t!("edit-pick-container"));
                egui::ComboBox::from_id_salt("batch_spatial_cb")
                    .width((ui.available_width() - 8.0).max(120.0))
                    .truncate()
                    .selected_text(cur_label)
                    .show_ui(ui, |ui| {
                        for (cid, label) in &containers {
                            ui.selectable_value(
                                &mut self.edit.batch.target_spatial,
                                Some(*cid),
                                label,
                            );
                        }
                    });
                ui.checkbox(
                    &mut self.edit.batch.adjust_placement,
                    t!("edit-keep-position"),
                );
                ui.add_enabled_ui(self.edit.batch.target_spatial.is_some(), |ui| {
                    if ui
                        .button(format!(
                            "{}  {}",
                            icon::ARROWS_OUT_CARDINAL,
                            t!("edit-batch-move-apply", total = total)
                        ))
                        .clicked()
                        && let Some(target) = self.edit.batch.target_spatial
                    {
                        let ops = ids
                            .iter()
                            .filter(|&&eid| eid != target)
                            .map(|&eid| EditOp::RelocateSpatial {
                                entity: eid,
                                target_container: target,
                                // Spaces, storeys etc. become aggregation in the
                                // editing core (see `relocate_spatial`).
                                kind: RelocationKind::Contain,
                                adjust_placement: self.edit.batch.adjust_placement,
                            })
                            .collect();
                        pending = Some((
                            t!("edit-step-batch-move", total = total),
                            vec![(only_mid, ops)],
                        ));
                    }
                });
            });
        pending
    }

    fn batch_material(&mut self, ui: &mut Ui, w: f32, by_model: &ByModel) -> Step {
        let total = count(by_model);
        let mut pending = None;
        egui::CollapsingHeader::new(t!("edit-batch-material"))
            .id_salt("batch_material")
            .default_open(false)
            .show(ui, |ui| {
                egui::Grid::new("batch_mat_grid")
                    .num_columns(2)
                    .spacing([6.0, 4.0])
                    .show(ui, |ui| {
                        field(
                            ui,
                            w,
                            t!("material"),
                            &mut self.edit.batch.mat_name,
                            t!("edit-material-hint"),
                        );
                        field(
                            ui,
                            w,
                            t!("edit-category"),
                            &mut self.edit.batch.mat_cat,
                            t!("edit-optional"),
                        );
                    });
                let ok_mat = !self.edit.batch.mat_name.trim().is_empty();
                ui.horizontal_wrapped(|ui| {
                    ui.add_enabled_ui(ok_mat, |ui| {
                        if ui
                            .button(format!(
                                "{}  {}",
                                icon::CHECK,
                                t!("edit-batch-assign", total = total)
                            ))
                            .on_hover_text(t!("edit-batch-assign-tip"))
                            .clicked()
                        {
                            let name = self.edit.batch.mat_name.trim().to_owned();
                            let cat = non_empty_trimmed(&self.edit.batch.mat_cat);
                            let per = each(by_model, |eid| EditOp::AssignMaterial {
                                entity: eid,
                                name: name.clone(),
                                category: cat.clone(),
                                replace_existing: true,
                            });
                            pending = Some((
                                t!("edit-step-batch-assign", name = name, total = total),
                                per,
                            ));
                        }
                        if ui
                            .button(format!(
                                "{}  {}",
                                icon::PLUS,
                                t!("edit-batch-add", total = total)
                            ))
                            .on_hover_text(t!("edit-material-add-tip"))
                            .clicked()
                        {
                            let name = self.edit.batch.mat_name.trim().to_owned();
                            let cat = non_empty_trimmed(&self.edit.batch.mat_cat);
                            let per = each(by_model, |eid| EditOp::AssignMaterial {
                                entity: eid,
                                name: name.clone(),
                                category: cat.clone(),
                                replace_existing: false,
                            });
                            pending =
                                Some((t!("edit-step-batch-add", name = name, total = total), per));
                        }
                    });
                });
            });
        pending
    }

    /// System and classification.
    fn batch_system(&mut self, ui: &mut Ui, w: f32, by_model: &ByModel) -> Step {
        let total = count(by_model);
        let mut pending = None;
        egui::CollapsingHeader::new(t!("edit-batch-system"))
            .id_salt("batch_sys_cls")
            .default_open(false)
            .show(ui, |ui| {
                ui.allocate_ui_with_layout(
                    egui::vec2(ui.available_width(), 22.0),
                    Layout::right_to_left(Align::Center),
                    |ui| {
                        let ok = !self.edit.batch.system_name.trim().is_empty();
                        ui.add_enabled_ui(ok, |ui| {
                            if ui.small_button(t!("edit-batch-link")).clicked() {
                                let name = self.edit.batch.system_name.trim().to_owned();
                                let per = each(by_model, |eid| EditOp::AssignSystem {
                                    entity: eid,
                                    system_name: name.clone(),
                                });
                                pending = Some((
                                    t!("edit-step-batch-link", total = total, name = name),
                                    per,
                                ));
                            }
                        });
                        ui.add(
                            egui::TextEdit::singleline(&mut self.edit.batch.system_name)
                                .hint_text(t!("edit-batch-system-hint"))
                                .clip_text(true)
                                .desired_width(ui.available_width().max(40.0)),
                        );
                    },
                );
                ui.add_space(6.0);
                egui::Grid::new("batch_cls_grid")
                    .num_columns(2)
                    .spacing([6.0, 4.0])
                    .show(ui, |ui| {
                        field(
                            ui,
                            w,
                            t!("system"),
                            &mut self.edit.batch.cls_system,
                            t!("edit-batch-class-hint"),
                        );
                        field(
                            ui,
                            w,
                            t!("edit-class-code"),
                            &mut self.edit.batch.cls_code,
                            t!("edit-class-code-hint"),
                        );
                        field(
                            ui,
                            w,
                            t!("edit-class-title"),
                            &mut self.edit.batch.cls_name,
                            t!("edit-optional"),
                        );
                    });
                let ok_cls = !self.edit.batch.cls_code.trim().is_empty();
                ui.add_enabled_ui(ok_cls, |ui| {
                    if ui
                        .button(format!(
                            "{}  {}",
                            icon::TAG,
                            t!("edit-batch-classify", total = total)
                        ))
                        .clicked()
                    {
                        let code = self.edit.batch.cls_code.trim().to_owned();
                        let sys = non_empty_trimmed(&self.edit.batch.cls_system);
                        let name = non_empty_trimmed(&self.edit.batch.cls_name);
                        let per = each(by_model, |eid| EditOp::AssignClassification {
                            entity: eid,
                            system: sys.clone(),
                            code: code.clone(),
                            name: name.clone(),
                        });
                        pending = Some((
                            t!("edit-step-batch-classify", total = total, code = code),
                            per,
                        ));
                    }
                });
            });
        pending
    }
}
