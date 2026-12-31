//! The Properties panel with one element, being edited: one section at a time,
//! in the same order as when it is only read.

use std::collections::BTreeMap;

use clareza_core::scene::is_spatial;
use clareza_core::typed::{
    changed_attrs, collect_attr_ops, draft_of, typed_for, typed_prop, unit_in_file,
};
use clareza_edit::{
    EditOp, ElementMaterial, MaterialScope, PropValue, PropertyScope, RelocationKind,
    address_attributes, common_prop_types, editable_attributes, element_materials, model_materials,
};
use clareza_i18n::t;
use clareza_model::{ElementInfo, IfcModel, PropertySet};
use eframe::egui::{self, Align, Layout, RichText, Ui};
use egui_phosphor::regular as icon;

use super::{field, non_empty_trimmed, render_schema_attrs_grid};
use crate::app::navigator::icon_button;
use crate::app::units_ui::typed_note;
use crate::app::{ClarezaApp, property_row};
use crate::scene::ElemKey;
use crate::theme;

/// What a section wants done: the name of the step and the operations.
type Step = Option<(String, Vec<EditOp>)>;

/// The element being edited.
#[derive(Clone, Copy)]
struct One<'a> {
    key: ElemKey,
    info: &'a ElementInfo,
    model: &'a IfcModel,
}

impl ClarezaApp {
    /// Edit form for a single selected element (same section order as the view
    /// mode).
    pub(in crate::app) fn edit_single_panel(
        &mut self,
        ui: &mut Ui,
        key: ElemKey,
        info: &ElementInfo,
    ) {
        let Some(model) = self.project.scene.model(key.model).map(|m| m.model.clone()) else {
            return;
        };
        if self.edit.single.key != Some(key) {
            self.edit.single.sync_from(key, info, Some(&model));
        }
        let one = One {
            key,
            info,
            model: &model,
        };
        let mut pending = self.identification_section(ui, one);
        pending = self.address_section(ui, one).or(pending);

        // Element class (the linked type follows)
        let class = BTreeMap::from([(key.model, vec![key.id])]);
        if let Some((label, per)) = self.reclass_section(ui, &class) {
            self.apply_edit_step(label, per);
            return;
        }

        pending = self.type_section(ui, one).or(pending);
        pending = self.location_section(ui, one).or(pending);
        pending = self.psets_section(ui, one).or(pending);
        quantities_section(ui, one);
        pending = self.materials_section(ui, one).or(pending);
        pending = self.classifications_section(ui, one).or(pending);
        pending = self.systems_section(ui, one).or(pending);
        layers_section(ui, one);
        let colors = self.project.scene.color_origins(key);
        if !colors.is_empty() {
            egui::CollapsingHeader::new(t!("color"))
                .id_salt(("edit_color", key.model, key.id))
                .default_open(true)
                .show(ui, |ui| super::super::color_rows(ui, &colors));
        }

        if let Some((label, ops)) = pending {
            self.apply_edit_step(label, vec![(key.model, ops)]);
        }
    }

    /// All the simple and enum attributes of the schema of this class.
    fn identification_section(&mut self, ui: &mut Ui, one: One<'_>) -> Step {
        let One { key, info, model } = one;
        let mut pending = None;
        let elem_schema_attrs = editable_attributes(model, key.id);
        egui::CollapsingHeader::new(t!("window-identification"))
            .id_salt(("edit_ident", key.model, key.id))
            .default_open(true)
            .show(ui, |ui| {
                let submit = render_schema_attrs_grid(
                    ui,
                    ("edit_ident_grid", key.model, key.id),
                    Some((&info.class, info.id)),
                    &model.attributes(key.id),
                    &elem_schema_attrs,
                    &mut self.edit.single.elem_attrs,
                );
                ui.add_space(4.0);
                if ui
                    .button(format!("{}  {}", icon::CHECK, t!("edit-apply-attributes")))
                    .clicked()
                    || submit
                {
                    let ops =
                        collect_attr_ops(key.id, &elem_schema_attrs, &self.edit.single.elem_attrs);
                    if !ops.is_empty() {
                        pending = Some((t!("edit-step-attributes").into(), ops));
                    }
                }
            });
        pending
    }

    /// Address of the site and of the building.
    fn address_section(&mut self, ui: &mut Ui, one: One<'_>) -> Step {
        let One { key, model, .. } = one;
        let fields = address_attributes(model, key.id)?;
        let mut pending = None;
        egui::CollapsingHeader::new(t!("edit-address"))
            .id_salt(("edit_address", key.model, key.id))
            .default_open(true)
            .show(ui, |ui| {
                let grid = ("edit_address_grid", key.model, key.id);
                let draft = &mut self.edit.single.address;
                let submit = render_schema_attrs_grid(ui, grid, None, &[], &fields, draft);
                ui.add_space(4.0);
                let button = format!("{}  {}", icon::CHECK, t!("edit-apply-address"));
                if ui.button(button).clicked() || submit {
                    let fields = changed_attrs(&fields, draft);
                    if !fields.is_empty() {
                        let entity = key.id;
                        let op = EditOp::SetAddress { entity, fields };
                        pending = Some((t!("edit-step-address").into(), vec![op]));
                    }
                }
            });
        pending
    }

    /// The type (`IfcTypeObject`), with all the attributes of its schema (e.g.
    /// AssemblyPlace).
    fn type_section(&mut self, ui: &mut Ui, one: One<'_>) -> Step {
        let One { key, info, model } = one;
        let t = info.type_object.as_ref()?;
        let type_schema_attrs = editable_attributes(model, t.id);
        let mut pending = None;
        let has_missing_req = type_schema_attrs.iter().any(|a| a.is_missing_required);
        let title = if has_missing_req {
            RichText::new(t!("edit-type-missing")).color(theme::error())
        } else {
            RichText::new(t!("type"))
        };
        egui::CollapsingHeader::new(title)
            .id_salt(("edit_type", key.model, key.id, t.id))
            .default_open(true)
            .show(ui, |ui| {
                let submit_type = render_schema_attrs_grid(
                    ui,
                    ("edit_type_grid", key.model, t.id),
                    Some((&t.class, t.id)),
                    &model.attributes(t.id),
                    &type_schema_attrs,
                    &mut self.edit.single.type_attrs,
                );
                ui.add_space(4.0);
                if ui
                    .button(format!("{}  {}", icon::CHECK, t!("edit-apply-type")))
                    .on_hover_text(t!("edit-apply-type-tip"))
                    .clicked()
                    || submit_type
                {
                    let ops =
                        collect_attr_ops(t.id, &type_schema_attrs, &self.edit.single.type_attrs);
                    if !ops.is_empty() {
                        pending = Some((t!("edit-step-type").into(), ops));
                    }
                }
            });
        pending
    }

    /// Where the element is, and moving it to another place.
    fn location_section(&mut self, ui: &mut Ui, one: One<'_>) -> Step {
        let One { key, info, .. } = one;
        // The project is the top of the structure: there is nowhere to move it.
        let containers = match one.is_project() {
            true => Vec::new(),
            false => self.project.scene.containers(key.model),
        };
        if info.location.is_empty() && containers.is_empty() {
            return None;
        }
        let mut pending = None;
        egui::CollapsingHeader::new(t!("window-location"))
            .id_salt(("edit_spatial", key.model, key.id))
            .default_open(true)
            .show(ui, |ui| {
                for (depth, step) in info.location.iter().enumerate() {
                    ui.label(
                        RichText::new(format!(
                            "{}{}  ·  {}",
                            "   ".repeat(depth),
                            step.name.clone().unwrap_or_default(),
                            step.class
                        ))
                        .small()
                        .color(theme::text_dim()),
                    );
                }
                if !containers.is_empty() {
                    ui.add_space(4.0);
                    let cur_label = self
                        .edit
                        .single
                        .target_spatial
                        .and_then(|cid| {
                            containers.iter().find(|c| c.0 == cid).map(|c| c.1.as_str())
                        })
                        .unwrap_or(t!("edit-pick-container"));
                    egui::ComboBox::from_id_salt(("edit_spatial_cb", key.model, key.id))
                        .width((ui.available_width() - 8.0).max(120.0))
                        .truncate()
                        .selected_text(cur_label)
                        .show_ui(ui, |ui| {
                            for (cid, label) in &containers {
                                ui.selectable_value(
                                    &mut self.edit.single.target_spatial,
                                    Some(*cid),
                                    label,
                                );
                            }
                        });
                    ui.horizontal_wrapped(|ui| {
                        ui.selectable_value(
                            &mut self.edit.single.reloc_kind,
                            RelocationKind::Contain,
                            t!("edit-containment"),
                        )
                        .on_hover_text(t!("edit-containment-tip"));
                        ui.selectable_value(
                            &mut self.edit.single.reloc_kind,
                            RelocationKind::Aggregate,
                            t!("edit-aggregation"),
                        )
                        .on_hover_text(t!("edit-aggregation-tip"));
                    });
                    ui.checkbox(
                        &mut self.edit.single.adjust_placement,
                        t!("edit-keep-position"),
                    );
                    let cur_parent = info.location.last().map(|s| s.id);
                    let can_move = self
                        .edit
                        .single
                        .target_spatial
                        .is_some_and(|t| t != key.id && Some(t) != cur_parent);
                    ui.add_enabled_ui(can_move, |ui| {
                        if ui
                            .button(format!(
                                "{}  {}",
                                icon::ARROWS_OUT_CARDINAL,
                                t!("edit-move")
                            ))
                            .clicked()
                            && let Some(target) = self.edit.single.target_spatial
                        {
                            pending = Some((
                                t!("edit-step-move").into(),
                                vec![EditOp::RelocateSpatial {
                                    entity: key.id,
                                    target_container: target,
                                    kind: self.edit.single.reloc_kind,
                                    adjust_placement: self.edit.single.adjust_placement,
                                }],
                            ));
                        }
                    });
                }
            });
        pending
    }

    /// Property sets: edit, remove, add.
    fn psets_section(&mut self, ui: &mut Ui, one: One<'_>) -> Step {
        let One { key, info, .. } = one;
        let mut pending = None;
        egui::CollapsingHeader::new("Property Sets")
            .id_salt(("edit_psets", key.model, key.id))
            .default_open(true)
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new(t!("edit-scope"))
                            .small()
                            .color(theme::text_dim()),
                    );
                    ui.selectable_value(
                        &mut self.edit.single.pset_scope,
                        PropertyScope::OccurrenceOnly,
                        t!("edit-scope-this"),
                    )
                    .on_hover_text(t!("edit-scope-this-tip"));
                    ui.selectable_value(
                        &mut self.edit.single.pset_scope,
                        PropertyScope::Shared,
                        t!("edit-scope-shared"),
                    )
                    .on_hover_text(t!("edit-scope-shared-tip"));
                });
                ui.add_space(2.0);

                for set in &info.property_sets {
                    let header = if set.from_type {
                        t!("window-from-type", set = set.name)
                    } else {
                        set.name.clone()
                    };
                    egui::CollapsingHeader::new(header)
                        .id_salt(("edit_pset", key.model, key.id, set.id))
                        .default_open(true)
                        .show(ui, |ui| {
                            pending = self.pset_rows(ui, key, set).or(pending.take());
                        });
                }
                pending = self.new_property(ui, one).or(pending.take());
            });
        pending
    }

    fn pset_rows(&mut self, ui: &mut Ui, key: ElemKey, set: &PropertySet) -> Step {
        let scope = self.edit.single.pset_scope;
        let mut pending = None;
        for p in &set.properties {
            if !p.children.is_empty() {
                ui.label(format!("{}: {}", p.name, p.value));
                continue;
            }
            let map_key = (set.name.clone(), p.name.clone());
            let draft = self
                .edit
                .single
                .props
                .entry(map_key)
                .or_insert_with(|| draft_of(&set.name, p));
            let changed = *draft != draft_of(&set.name, p);
            ui.label(RichText::new(&p.name).small().color(theme::text_dim()));
            let mut apply_prop = false;
            let mut del_prop = false;
            ui.allocate_ui_with_layout(
                egui::vec2(ui.available_width(), 22.0),
                Layout::right_to_left(Align::Center),
                |ui| {
                    if icon_button(ui, icon::TRASH, t!("edit-property-remove")) {
                        del_prop = true;
                    }
                    ui.add_enabled_ui(changed, |ui| {
                        if icon_button(ui, icon::CHECK, t!("edit-value-apply")) {
                            apply_prop = true;
                        }
                    });
                    let r = ui.add(
                        egui::TextEdit::singleline(draft)
                            .clip_text(true)
                            .desired_width(ui.available_width().max(40.0)),
                    );
                    if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) && changed {
                        apply_prop = true;
                    }
                },
            );
            if apply_prop {
                match typed_for(&set.name, p, draft) {
                    Ok(value) => {
                        pending = Some((
                            t!("edit-step-value", pset = set.name, prop = p.name),
                            vec![EditOp::SetProperty {
                                entity: key.id,
                                pset: set.name.clone(),
                                prop: p.name.clone(),
                                value: PropValue::Auto(value),
                                scope,
                            }],
                        ));
                    }
                    Err(e) => self.error = Some(e),
                }
            } else if del_prop {
                pending = Some((
                    t!("edit-step-remove-property", pset = set.name, prop = p.name),
                    vec![EditOp::RemoveProperty {
                        entity: key.id,
                        pset: set.name.clone(),
                        prop: p.name.clone(),
                        scope,
                    }],
                ));
            }
        }
        ui.add_space(2.0);
        if ui
            .small_button(format!("{} {}", icon::TRASH, t!("edit-pset-remove")))
            .clicked()
        {
            pending = Some((
                t!("edit-step-remove", name = set.name),
                vec![EditOp::RemovePropertySet {
                    entity: key.id,
                    pset: set.name.clone(),
                    scope,
                }],
            ));
        }
        pending
    }

    /// Form for adding a new property or property set.
    fn new_property(&mut self, ui: &mut Ui, one: One<'_>) -> Step {
        let One { key, info, model } = one;
        let scope = self.edit.single.pset_scope;
        let mut pending = None;
        ui.add_space(4.0);
        egui::CollapsingHeader::new(format!("{}  {}", icon::PLUS, t!("edit-new-property")))
            .id_salt(("edit_new_prop", key.model, key.id))
            .default_open(info.property_sets.is_empty())
            .show(ui, |ui| {
                let w = (ui.available_width() - 96.0).max(60.0);
                egui::Grid::new(("edit_new_prop_grid", key.model, key.id))
                    .num_columns(2)
                    .spacing([6.0, 4.0])
                    .show(ui, |ui| {
                        field(
                            ui,
                            w,
                            "Pset",
                            &mut self.edit.new_prop.pset,
                            t!("edit-pset-hint"),
                        );

                        field(
                            ui,
                            w,
                            t!("name"),
                            &mut self.edit.new_prop.prop,
                            t!("edit-property-hint"),
                        );

                        ui.label(RichText::new(t!("type")).weak());
                        egui::ComboBox::from_id_salt(("new_prop_type", key.model, key.id))
                            .width(w)
                            .truncate()
                            .selected_text(&self.edit.new_prop.ifc_type)
                            .show_ui(ui, |ui| {
                                for (ty, label) in common_prop_types() {
                                    ui.selectable_value(
                                        &mut self.edit.new_prop.ifc_type,
                                        ty.to_owned(),
                                        label,
                                    );
                                }
                            });
                        ui.end_row();

                        field(ui, w, t!("value"), &mut self.edit.new_prop.value, "");
                        let p = &self.edit.new_prop;
                        let (set, name) = (p.pset.trim(), p.prop.trim());
                        let unit = unit_in_file(model, key.id, set, name, &p.ifc_type);
                        typed_note(ui, set, name, &unit, &p.value);
                    });

                let ok = !self.edit.new_prop.pset.trim().is_empty()
                    && !self.edit.new_prop.prop.trim().is_empty();
                ui.add_enabled_ui(ok, |ui| {
                    if ui
                        .button(format!("{}  {}", icon::PLUS, t!("edit-property-add")))
                        .clicked()
                    {
                        let p = &self.edit.new_prop;
                        match typed_prop(
                            Some(model),
                            key.id,
                            (p.pset.trim(), p.prop.trim()),
                            &p.ifc_type,
                            &p.value,
                        ) {
                            Ok(val) => {
                                pending = Some((
                                    t!(
                                        "edit-step-add-property",
                                        pset = self.edit.new_prop.pset.trim(),
                                        prop = self.edit.new_prop.prop.trim()
                                    ),
                                    vec![EditOp::SetProperty {
                                        entity: key.id,
                                        pset: self.edit.new_prop.pset.trim().to_owned(),
                                        prop: self.edit.new_prop.prop.trim().to_owned(),
                                        value: val,
                                        scope,
                                    }],
                                ));
                                self.edit.new_prop.prop.clear();
                                self.edit.new_prop.value.clear();
                            }
                            Err(e) => self.error = Some(e),
                        }
                    }
                });
            });
        pending
    }

    /// Materials (`IfcMaterial` and `IfcRelAssociatesMaterial`).
    fn materials_section(&mut self, ui: &mut Ui, one: One<'_>) -> Step {
        let One { key, model, .. } = one;
        let cur_mats = element_materials(model, key.id);
        // The standard has no material for the project nor for places.
        if (one.is_project() || is_spatial(model, key.id)) && cur_mats.is_empty() {
            return None;
        }
        let mut pending = None;
        egui::CollapsingHeader::new(t!("window-materials"))
            .id_salt(("edit_materials", key.model, key.id))
            .default_open(true)
            .show(ui, |ui| {
                if !cur_mats.is_empty() {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            RichText::new(t!("edit-material-rename"))
                                .small()
                                .color(theme::text_dim()),
                        );
                        ui.selectable_value(
                            &mut self.edit.single.mat_scope,
                            MaterialScope::OccurrenceOnly,
                            t!("edit-scope-this"),
                        )
                        .on_hover_text(t!("edit-material-this-tip"));
                        ui.selectable_value(
                            &mut self.edit.single.mat_scope,
                            MaterialScope::Shared,
                            t!("edit-material-model"),
                        )
                        .on_hover_text(t!("edit-material-model-tip"));
                    });
                    ui.add_space(2.0);
                }

                if let Some((whole, materials)) = model.materials_of_whole(key.id) {
                    super::super::whole_materials(ui, &whole, &materials);
                }
                pending = self.material_rows(ui, key, &cur_mats);
                pending = self
                    .new_material(ui, one, cur_mats.is_empty())
                    .or(pending.take());
            });
        pending
    }

    fn material_rows(&mut self, ui: &mut Ui, key: ElemKey, cur_mats: &[ElementMaterial]) -> Step {
        let mut pending = None;
        let mscope = self.edit.single.mat_scope;
        for em in cur_mats {
            let mut note = Vec::new();
            if em.from_type {
                note.push(t!("edit-from-type"));
            }
            if em.from_set {
                note.push(t!("edit-from-set"));
            }
            if let Some(cat) = &em.category {
                note.push(cat.as_str());
            }
            if !note.is_empty() {
                ui.label(
                    RichText::new(format!("#{} · {}", em.material_id, note.join(" · ")))
                        .small()
                        .color(theme::text_dim()),
                );
            }
            let draft = self
                .edit
                .single
                .mat_names
                .entry(em.material_id)
                .or_insert_with(|| em.name.clone());
            let changed = draft.trim() != em.name.as_str() && !draft.trim().is_empty();
            let mut apply_mat = false;
            let mut del_mat = false;
            ui.allocate_ui_with_layout(
                egui::vec2(ui.available_width(), 22.0),
                Layout::right_to_left(Align::Center),
                |ui| {
                    if !em.from_type && icon_button(ui, icon::TRASH, t!("edit-material-remove-tip"))
                    {
                        del_mat = true;
                    }
                    ui.add_enabled_ui(changed, |ui| {
                        if icon_button(ui, icon::CHECK, t!("edit-material-rename-tip")) {
                            apply_mat = true;
                        }
                    });
                    let r = ui.add(
                        egui::TextEdit::singleline(draft)
                            .clip_text(true)
                            .desired_width(ui.available_width().max(40.0)),
                    );
                    if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) && changed {
                        apply_mat = true;
                    }
                },
            );
            if apply_mat {
                let new_name = draft.trim().to_owned();
                pending = Some((
                    t!("edit-step-material", new_name = new_name),
                    vec![EditOp::RenameMaterial {
                        entity: key.id,
                        material_id: em.material_id,
                        new_name,
                        new_category: None,
                        scope: mscope,
                    }],
                ));
            } else if del_mat {
                pending = Some((
                    t!("edit-step-material-remove", name = em.name),
                    vec![EditOp::RemoveMaterial {
                        entity: key.id,
                        material_id: Some(em.material_id),
                    }],
                ));
            }
        }
        pending
    }

    /// Choose an existing material from the model or type a new one. `first`:
    /// the element has none.
    fn new_material(&mut self, ui: &mut Ui, one: One<'_>, first: bool) -> Step {
        let One { key, model, .. } = one;
        let all_mats = model_materials(model);
        let mut pending = None;
        ui.add_space(4.0);
        if !all_mats.is_empty() {
            egui::ComboBox::from_id_salt(("pick_existing_mat", key.model, key.id))
                .width((ui.available_width() - 8.0).max(120.0))
                .truncate()
                .selected_text(t!("edit-material-pick"))
                .show_ui(ui, |ui| {
                    for mm in &all_mats {
                        let lbl = match &mm.category {
                            Some(c) => format!("{} ({c})", mm.name),
                            None => mm.name.clone(),
                        };
                        if ui.selectable_label(false, lbl).clicked() {
                            self.edit.single.new_mat_name = mm.name.clone();
                            self.edit.single.new_mat_cat = mm.category.clone().unwrap_or_default();
                        }
                    }
                });
        }
        let w = (ui.available_width() - 78.0).max(80.0);
        egui::Grid::new(("edit_new_mat_grid", key.model, key.id))
            .num_columns(2)
            .spacing([6.0, 4.0])
            .show(ui, |ui| {
                field(
                    ui,
                    w,
                    t!("material"),
                    &mut self.edit.single.new_mat_name,
                    t!("edit-material-hint"),
                );
                field(
                    ui,
                    w,
                    t!("edit-category"),
                    &mut self.edit.single.new_mat_cat,
                    t!("edit-category-hint"),
                );
            });
        let ok_mat = !self.edit.single.new_mat_name.trim().is_empty();
        ui.horizontal_wrapped(|ui| {
            ui.add_enabled_ui(ok_mat, |ui| {
                let btn_lbl = if first {
                    format!("{}  {}", icon::PLUS, t!("edit-material-assign"))
                } else {
                    format!(
                        "{}  {}",
                        icon::ARROWS_CLOCKWISE,
                        t!("edit-material-replace")
                    )
                };
                if ui.button(btn_lbl).clicked() {
                    let name = self.edit.single.new_mat_name.trim().to_owned();
                    let cat = non_empty_trimmed(&self.edit.single.new_mat_cat);
                    pending = Some((
                        t!("edit-step-material-assign", name = name),
                        vec![EditOp::AssignMaterial {
                            entity: key.id,
                            name,
                            category: cat,
                            replace_existing: true,
                        }],
                    ));
                    self.edit.single.new_mat_name.clear();
                    self.edit.single.new_mat_cat.clear();
                }
                if !first
                    && ui
                        .button(format!("{}  {}", icon::PLUS, t!("add")))
                        .on_hover_text(t!("edit-material-add-tip"))
                        .clicked()
                {
                    let name = self.edit.single.new_mat_name.trim().to_owned();
                    let cat = non_empty_trimmed(&self.edit.single.new_mat_cat);
                    pending = Some((
                        t!("edit-step-material-add", name = name),
                        vec![EditOp::AssignMaterial {
                            entity: key.id,
                            name,
                            category: cat,
                            replace_existing: false,
                        }],
                    ));
                    self.edit.single.new_mat_name.clear();
                    self.edit.single.new_mat_cat.clear();
                }
            });
        });
        pending
    }

    /// Classifications (`IfcClassificationReference`).
    fn classifications_section(&mut self, ui: &mut Ui, one: One<'_>) -> Step {
        let One { key, info, .. } = one;
        let mut pending = None;
        egui::CollapsingHeader::new(t!("window-classifications"))
            .id_salt(("edit_cls", key.model, key.id))
            .default_open(!info.classifications.is_empty())
            .show(ui, |ui| {
                for c in &info.classifications {
                    let label = [c.system.as_deref(), c.code.as_deref(), c.name.as_deref()]
                        .into_iter()
                        .flatten()
                        .collect::<Vec<_>>()
                        .join(" · ");
                    ui.horizontal(|ui| {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if icon_button(ui, icon::X, t!("edit-class-remove")) {
                                pending = Some((
                                    t!("edit-step-class-remove", label = label),
                                    vec![EditOp::RemoveClassification {
                                        entity: key.id,
                                        system: c.system.clone(),
                                        code: c.code.clone(),
                                    }],
                                ));
                            }
                            // The button comes first: a long name gets cut
                            // instead of pushing it out.
                            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                                ui.add(egui::Label::new(RichText::new(&label).small()).truncate());
                            });
                        });
                    });
                }
                let w = (ui.available_width() - 78.0).max(80.0);
                egui::Grid::new(("edit_cls_grid", key.model, key.id))
                    .num_columns(2)
                    .spacing([6.0, 4.0])
                    .show(ui, |ui| {
                        field(
                            ui,
                            w,
                            t!("system"),
                            &mut self.edit.rel.cls_system,
                            t!("edit-class-system-hint"),
                        );
                        field(
                            ui,
                            w,
                            t!("edit-class-code"),
                            &mut self.edit.rel.cls_code,
                            t!("edit-class-code-hint"),
                        );
                        field(
                            ui,
                            w,
                            t!("edit-class-title"),
                            &mut self.edit.rel.cls_name,
                            t!("edit-optional"),
                        );
                    });
                let ok = !self.edit.rel.cls_code.trim().is_empty();
                ui.add_enabled_ui(ok, |ui| {
                    if ui
                        .button(format!("{}  {}", icon::PLUS, t!("edit-class-add")))
                        .clicked()
                    {
                        let code = self.edit.rel.cls_code.trim().to_owned();
                        let sys = non_empty_trimmed(&self.edit.rel.cls_system);
                        let name = non_empty_trimmed(&self.edit.rel.cls_name);
                        pending = Some((
                            t!("edit-step-class-add", code = code),
                            vec![EditOp::AssignClassification {
                                entity: key.id,
                                system: sys,
                                code,
                                name,
                            }],
                        ));
                        self.edit.rel.cls_code.clear();
                        self.edit.rel.cls_name.clear();
                    }
                });
            });
        pending
    }

    /// Systems (`IfcSystem`).
    fn systems_section(&mut self, ui: &mut Ui, one: One<'_>) -> Step {
        let One { key, info, .. } = one;
        if one.is_project() {
            return None;
        }
        let mut pending = None;
        egui::CollapsingHeader::new(t!("window-systems"))
            .id_salt(("edit_systems", key.model, key.id))
            .default_open(!info.systems.is_empty())
            .show(ui, |ui| {
                for g in &info.systems {
                    let gname = g.name.as_deref().unwrap_or(&g.class);
                    ui.horizontal(|ui| {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if icon_button(ui, icon::X, t!("edit-system-remove")) {
                                pending = Some((
                                    t!("edit-step-system-remove", gname = gname),
                                    vec![EditOp::RemoveFromSystem {
                                        entity: key.id,
                                        group_id: g.id,
                                    }],
                                ));
                            }
                            // The button comes first: a long name gets cut
                            // instead of pushing it out.
                            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                                ui.add(egui::Label::new(gname).truncate());
                            });
                        });
                    });
                }
                ui.allocate_ui_with_layout(
                    egui::vec2(ui.available_width(), 22.0),
                    Layout::right_to_left(Align::Center),
                    |ui| {
                        let ok = !self.edit.rel.system_name.trim().is_empty();
                        ui.add_enabled_ui(ok, |ui| {
                            if icon_button(ui, icon::PLUS, t!("edit-system-add")) {
                                let name = self.edit.rel.system_name.trim().to_owned();
                                pending = Some((
                                    t!("edit-step-system-add", name = name),
                                    vec![EditOp::AssignSystem {
                                        entity: key.id,
                                        system_name: name,
                                    }],
                                ));
                                self.edit.rel.system_name.clear();
                            }
                        });
                        ui.add(
                            egui::TextEdit::singleline(&mut self.edit.rel.system_name)
                                .hint_text(t!("edit-system-hint"))
                                .clip_text(true)
                                .desired_width(ui.available_width().max(40.0)),
                        );
                    },
                );
            });
        pending
    }
}

impl One<'_> {
    fn is_project(self) -> bool {
        (self.model.entity(self.key.id)).is_some_and(|e| e.is_a("IfcProject"))
    }
}

/// Quantities only show: they come from the shape.
fn quantities_section(ui: &mut Ui, one: One<'_>) {
    let One { key, info, .. } = one;
    if !info.quantity_sets.is_empty() {
        egui::CollapsingHeader::new(t!("window-quantities"))
            .id_salt(("edit_qtos", key.model, key.id))
            .default_open(false)
            .show(ui, |ui| {
                for set in &info.quantity_sets {
                    let name = if set.from_type {
                        t!("window-from-type", set = set.name)
                    } else {
                        set.name.clone()
                    };
                    egui::CollapsingHeader::new(name)
                        .id_salt(("edit_qto", key.model, set.id))
                        .default_open(true)
                        .show(ui, |ui| {
                            egui::Grid::new(("edit_qto_grid", set.id))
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
}

fn layers_section(ui: &mut Ui, one: One<'_>) {
    let One { key, info, .. } = one;
    if !info.layers.is_empty() {
        egui::CollapsingHeader::new("Layers")
            .id_salt(("edit_layers", key.model, key.id))
            .default_open(false)
            .show(ui, |ui| {
                for l in &info.layers {
                    ui.label(l);
                }
            });
    }
}
