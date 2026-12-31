//! "Reclassify" section of the Properties panel (one or several elements).

use clareza_core::classes::{class_label, common_targets, describe};
use clareza_i18n::t;
use std::collections::BTreeMap;

use clareza_edit::{
    ClassTarget, EditOp, ReclassPlan, Reclassify, can_reclassify, plan_reclassify, reclass_targets,
};
use clareza_model::EntityId;
use eframe::egui::{self, Popup, PopupCloseBehavior, RichText, Ui};
use egui_phosphor::regular as icon;

use super::ClarezaApp;
use super::navigator::found_list;
use crate::scene::ModelId;
use crate::theme;

pub(super) type ByModel = BTreeMap<ModelId, Vec<EntityId>>;

/// Edit step: label and operations per model.
pub(super) type EditStep = (String, Vec<(ModelId, Vec<EditOp>)>);
type Plans = Vec<(ModelId, ReclassPlan)>;

/// What the plan depends on: elements, class, `PredefinedType` and Psets.
type PlanKey = (ByModel, String, String, bool);

pub(super) struct ReclassDraft {
    class: String,
    /// Empty keeps the current one, when it exists in the new class.
    predefined: String,
    object_type: String,
    rename_psets: bool,
    query: String,
    plan: Option<(PlanKey, Result<Plans, String>)>,
    /// Outside request (table) to open the section.
    reveal: bool,
}

impl Default for ReclassDraft {
    fn default() -> Self {
        Self {
            class: String::new(),
            predefined: String::new(),
            object_type: String::new(),
            rename_psets: true,
            query: String::new(),
            plan: None,
            reveal: false,
        }
    }
}

impl ReclassDraft {
    /// The model changed: the preview is rebuilt.
    pub fn mark_dirty(&mut self) {
        self.plan = None;
    }

    pub fn reveal(&mut self) {
        self.reveal = true;
    }

    fn request(&self, entities: Vec<EntityId>) -> Reclassify {
        Reclassify {
            entities,
            class: self.class.clone(),
            predefined: (!self.predefined.is_empty()).then(|| self.predefined.clone()),
            object_type: Some(self.object_type.trim().to_owned()).filter(|s| !s.is_empty()),
            rename_psets: self.rename_psets,
        }
    }
}

fn class_picker(ui: &mut Ui, query: &mut String, targets: &[ClassTarget]) -> Option<&'static str> {
    ui.set_width(300.0);
    ui.add(
        egui::TextEdit::singleline(query)
            .hint_text(t!("reclass-search"))
            .align(egui::Align2::LEFT_CENTER)
            .desired_width(f32::INFINITY),
    )
    .request_focus();
    let q = query.trim().to_lowercase();
    let found: Vec<(&ClassTarget, String)> = targets
        .iter()
        .map(|t| (t, class_label(t.class)))
        .filter(|(t, label)| {
            q.is_empty() || t.class.to_lowercase().contains(&q) || label.to_lowercase().contains(&q)
        })
        .collect();
    if found.is_empty() {
        ui.label(RichText::new(t!("reclass-none")).color(theme::text_dim()));
    }
    let mut picked = None;
    found_list(ui, found.len(), |ui, range| {
        for (t, label) in &found[range] {
            ui.horizontal(|ui| {
                if ui.selectable_label(false, t.class).clicked() {
                    picked = Some(t.class);
                }
                // With no translation, the label is the class itself
                // without `Ifc`.
                if t.class.strip_prefix("Ifc") != Some(label) {
                    ui.label(RichText::new(label).small().color(theme::text_dim()));
                }
            });
        }
    });
    picked
}

impl ClarezaApp {
    /// Draws the section and returns the requested edit step.
    pub(super) fn reclass_section(&mut self, ui: &mut Ui, by_model: &ByModel) -> Option<EditStep> {
        let possible = by_model.iter().any(|(mid, ids)| {
            self.project
                .scene
                .model(*mid)
                .is_some_and(|m| ids.iter().any(|&id| can_reclassify(&m.model, id)))
        });
        let mut d = std::mem::take(&mut self.edit.reclass);
        let reveal = std::mem::take(&mut d.reveal);
        let mut out = None;
        if possible {
            let r = egui::CollapsingHeader::new(t!("reclassify"))
                .id_salt("reclass")
                .default_open(false)
                .open(reveal.then_some(true))
                .show(ui, |ui| self.reclass_body(ui, by_model, &mut d));
            if reveal {
                r.header_response.scroll_to_me(Some(egui::Align::TOP));
            }
            out = r.body_returned.flatten();
        }
        self.edit.reclass = d;
        out
    }

    fn reclass_body(
        &self,
        ui: &mut Ui,
        by_model: &ByModel,
        d: &mut ReclassDraft,
    ) -> Option<EditStep> {
        let targets = common_targets(
            by_model
                .keys()
                .filter_map(|mid| self.project.scene.model(*mid))
                .map(|m| reclass_targets(&m.model)),
        );
        let target = targets.iter().find(|t| t.class == d.class).copied();

        ui.label(
            RichText::new(t!("reclass-new"))
                .small()
                .color(theme::text_dim()),
        );
        let text = target.map_or(t!("reclass-pick"), |t| t.class);
        let btn = ui.add(
            egui::Button::new(format!("{text}  {}", icon::CARET_DOWN))
                .truncate()
                .min_size(egui::vec2(120.0, 0.0)),
        );
        let mut picked = None;
        Popup::menu(&btn)
            .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| {
                picked = class_picker(ui, &mut d.query, &targets);
                if picked.is_some() {
                    ui.close();
                }
            });
        if let Some(c) = picked {
            d.class = c.to_owned();
            d.predefined.clear();
            d.query.clear();
            return None;
        }
        let target = target?;

        if !target.predefined.is_empty() {
            ui.label(
                RichText::new("PredefinedType")
                    .small()
                    .color(theme::text_dim()),
            );
            if !target.predefined.contains(&d.predefined.as_str()) {
                d.predefined.clear();
            }
            let keep = t!("reclass-keep");
            egui::ComboBox::from_id_salt("reclass_predefined")
                .width((ui.available_width() - 8.0).clamp(120.0, 260.0))
                .truncate()
                .selected_text(if d.predefined.is_empty() {
                    keep
                } else {
                    &d.predefined
                })
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut d.predefined, String::new(), keep);
                    for v in target.predefined {
                        ui.selectable_value(&mut d.predefined, (*v).to_owned(), *v);
                    }
                });
        } else {
            d.predefined.clear();
        }
        let user_defined = d.predefined == "USERDEFINED";
        if user_defined {
            ui.add(
                egui::TextEdit::singleline(&mut d.object_type)
                    .hint_text(t!("reclass-object-type"))
                    .desired_width(f32::INFINITY),
            );
        }
        ui.checkbox(&mut d.rename_psets, t!("reclass-psets"))
            .on_hover_text(t!("reclass-psets-tip"));

        let key: PlanKey = (
            by_model.clone(),
            d.class.clone(),
            d.predefined.clone(),
            d.rename_psets,
        );
        if d.plan.as_ref().is_none_or(|(k, _)| *k != key) {
            let plans = by_model
                .iter()
                .filter_map(|(mid, ids)| Some((*mid, self.project.scene.model(*mid)?, ids)))
                .map(|(mid, m, ids)| {
                    plan_reclassify(&m.model, &d.request(ids.clone()))
                        .map(|p| (mid, p))
                        .map_err(|e| e.to_string())
                })
                .collect();
            d.plan = Some((key, plans));
        }
        let plans = match &d.plan.as_ref()?.1 {
            Ok(p) => p,
            Err(e) => {
                ui.label(RichText::new(e).color(theme::error()));
                return None;
            }
        };
        // The line for blocked elements is the last one; the reasons are in the
        // tooltip.
        let why: Vec<String> = plans
            .iter()
            .flat_map(|(_, p)| &p.blocked)
            .take(8)
            .map(|(id, w)| format!("#{id}: {w}"))
            .collect();
        let lines = describe(plans, target.class);
        let last = lines.len().saturating_sub(1);
        for (i, (warn, line)) in lines.iter().enumerate() {
            let color = if *warn {
                theme::warn()
            } else {
                theme::text_dim()
            };
            let r = ui.add(
                egui::Label::new(RichText::new(format!("• {line}")).small().color(color)).wrap(),
            );
            if i == last && !why.is_empty() {
                r.on_hover_text(why.join("\n"));
            }
        }
        let n: usize = plans.iter().map(|(_, p)| p.entities.len()).sum();
        let ready = n > 0 && (!user_defined || !d.object_type.trim().is_empty());
        let label = t!("reclass-count", n = n);
        let clicked = ui
            .add_enabled(
                ready,
                egui::Button::new(format!("{}  {}", icon::SWAP, t!("reclass-button", n = n)))
                    .truncate(),
            )
            .on_disabled_hover_text(if n == 0 {
                t!("reclass-nothing")
            } else {
                t!("reclass-user-defined")
            })
            .clicked();
        clicked.then(|| {
            let ops = plans
                .iter()
                .filter(|(_, p)| !p.entities.is_empty())
                .map(|(mid, p)| {
                    (
                        *mid,
                        vec![EditOp::Reclassify(d.request(p.entities.clone()))],
                    )
                })
                .collect();
            (t!("reclass-step", label = label, class = target.class), ops)
        })
    }
}
