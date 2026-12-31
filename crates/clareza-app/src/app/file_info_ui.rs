//! "File information" window: everything the header says, where the file is, and
//! the people, organizations and programs it names, with their roles and
//! addresses. What is empty also shows, and everything can be edited.

use clareza_core::typed::{changed_attrs, collect_attr_ops};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use eframe::egui::{self, Key, RichText, Ui};
use egui_phosphor::regular as icon;
use glam::DVec3;

use clareza_core::coordinates::{self, Fact};
use clareza_edit::{EditOp, editable_attributes, header_ops, part_fields, part_lists};
use clareza_federation::ModelSurvey;
use clareza_i18n::t;
use clareza_model::{EntityId, HeaderField, IfcModel};

use super::edit_ui::{left_label, render_schema_attrs_grid};
use super::{ClarezaApp, attribute_rows, nothing};
use crate::scene::ModelId;
use crate::theme;

/// A file can have one organization per element; more than this at a time only
/// slows the window down.
const MAX_LISTED: usize = 20;

/// By the name of the attribute.
type Drafts = HashMap<String, String>;

#[derive(Default)]
pub(super) struct FileInfo {
    pub(super) model: Option<ModelId>,
    /// Which file the texts came from.
    read: Option<Arc<IfcModel>>,
    texts: HashMap<(&'static str, usize), String>,
    /// Where the file is, and what is typed in place of each value.
    facts: Vec<(Fact, String)>,
    /// What is typed in each entity, by its owner: two people can have the same
    /// role. A person or organization is its own owner.
    drafts: HashMap<(EntityId, EntityId), Drafts>,
    /// Roles and addresses still to create.
    added: Vec<Added>,
    /// Owner and part to remove.
    removed: HashSet<(EntityId, EntityId)>,
    /// How many of each class show, when more than the first ones.
    shown: HashMap<&'static str, usize>,
}

struct Added {
    owner: EntityId,
    class: &'static str,
    drafts: Drafts,
}

impl FileInfo {
    fn sync(&mut self, model: &Arc<IfcModel>, survey: &ModelSurvey) {
        if (self.read.as_ref()).is_some_and(|m| Arc::ptr_eq(m, model)) {
            return;
        }
        self.texts = (model.header_fields().into_iter())
            .map(|f| ((f.record, f.index), f.text))
            .collect();
        self.facts = (coordinates::facts(model, survey).into_iter())
            .map(|f| (f.shown(), f))
            .map(|(text, f)| (f, text))
            .collect();
        self.drafts.clear();
        self.added.clear();
        self.removed.clear();
        self.read = Some(model.clone());
    }

    /// The coordinates that changed, or why what is typed does not work.
    fn moved(&self) -> Result<Option<EditOp>, String> {
        let changed = self.facts.iter().filter(|(f, text)| f.shown() != *text);
        let values = changed
            .map(|(f, text)| Ok((f.key.to_owned(), f.typed(text)?)))
            .collect::<Result<Vec<_>, String>>()?;
        let to = (!values.is_empty()).then(|| coordinates::change(&values));
        Ok(to.transpose()?.map(EditOp::SetCoordinates))
    }

    /// What takes the model from what it is to what is typed.
    fn ops(&self, model: &IfcModel) -> Vec<EditOp> {
        let texts = self.texts.iter().map(|((r, i), t)| (*r, *i, t.as_str()));
        let mut ops = header_ops(model, texts);
        ops.extend(self.moved().ok().flatten());
        let mut keys: Vec<_> = self.drafts.keys().copied().collect();
        keys.sort_unstable();
        for (owner, id) in keys {
            let (attrs, drafts) = (editable_attributes(model, id), &self.drafts[&(owner, id)]);
            if owner == id {
                ops.extend(collect_attr_ops(id, &attrs, drafts));
                continue;
            }
            let fields = changed_attrs(&attrs, drafts);
            let class = model.entity(id).map(|e| e.class().to_owned());
            if let Some(class) = class.filter(|_| !self.removed.contains(&(owner, id))) {
                let part = Some(id);
                ops.extend((!fields.is_empty()).then_some(EditOp::SetPart {
                    owner,
                    class,
                    part,
                    fields,
                }));
            }
        }
        for &(owner, part) in &self.removed {
            if let Some(e) = model.entity(part) {
                let class = e.class().to_owned();
                ops.push(EditOp::RemovePart { owner, class, part });
            }
        }
        ops.extend(self.added.iter().map(|a| EditOp::SetPart {
            owner: a.owner,
            class: a.class.to_owned(),
            part: None,
            fields: changed_attrs(&part_fields(model, a.class), &a.drafts),
        }));
        ops
    }

    fn header(&mut self, ui: &mut Ui, fields: &[HeaderField], locked: bool) {
        for record in fields.chunk_by(|a, b| a.record == b.record) {
            let title = record[0].record;
            egui::CollapsingHeader::new(title)
                .default_open(true)
                .show(ui, |ui| {
                    egui::Grid::new(title)
                        .num_columns(2)
                        .spacing([8.0, 4.0])
                        .show(ui, |ui| {
                            for f in record {
                                self.field(ui, f, locked);
                                ui.end_row();
                            }
                        });
                });
        }
    }

    fn field(&mut self, ui: &mut Ui, f: &HeaderField, locked: bool) {
        let name = left_label(ui, 160.0, egui::Label::new(RichText::new(f.name).weak()));
        let text = self.texts.entry((f.record, f.index)).or_default();
        if locked {
            match f.text.trim().is_empty() {
                true => nothing(ui),
                false => ui.add(egui::Label::new(&f.text).wrap()),
            };
            return;
        }
        let field = match f.list {
            true => egui::TextEdit::multiline(text).desired_rows(1),
            false => egui::TextEdit::singleline(text),
        };
        let field = ui.add(field.desired_width(ui.available_width() - 8.0));
        let field = field.labelled_by(name.id);
        if f.record == "FILE_SCHEMA" {
            field.on_hover_text(t!("file-info-schema-tip"));
        } else if f.list {
            field.on_hover_text(t!("file-info-lines"));
        }
    }

    /// Where the file is. `true`: Enter was pressed in one of the fields.
    fn coordinates(&mut self, ui: &mut Ui, origin: DVec3, locked: bool) -> bool {
        let mut submit = false;
        let title = t!("coord-title");
        let section = egui::CollapsingHeader::new(title).default_open(true);
        section.show(ui, |ui| {
            // Rotation and scale only exist with a georeference.
            if self
                .facts
                .iter()
                .all(|(f, _)| f.key != "eastings" || f.said.is_none())
            {
                ui.label(t!("coord-none"));
                if !locked {
                    ui.label(RichText::new(t!("coord-create")).weak());
                }
                ui.add_space(4.0);
            }
            let grid = egui::Grid::new("coordinates").num_columns(3);
            grid.spacing([8.0, 4.0]).show(ui, |ui| {
                for (f, text) in &mut self.facts {
                    let label = egui::Label::new(RichText::new(f.label()).weak());
                    let name = left_label(ui, 210.0, label);
                    if !locked {
                        let field = egui::TextEdit::singleline(text);
                        let size = [170.0, ui.spacing().interact_size.y];
                        let field = ui.add_sized(size, field).labelled_by(name.id);
                        submit |= field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                        field.on_hover_text(f.about());
                    } else if f.said.is_none() {
                        nothing(ui);
                    } else {
                        ui.label(text.as_str()).on_hover_text(f.about());
                    }
                    let from = RichText::new(f.source().unwrap_or_default()).small().weak();
                    ui.add(egui::Label::new(from).truncate());
                    ui.end_row();
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(t!("coord-distance")).weak());
                ui.label(coordinates::distance_text(origin))
                    .on_hover_text(t!("coord-distance-about"));
            });
        });
        submit
    }

    /// The instances of a class, with all their attributes. `true`: Enter was
    /// pressed in one of them.
    fn instances(
        &mut self,
        ui: &mut Ui,
        model: &IfcModel,
        (title, class): (&str, &'static str),
        locked: bool,
    ) -> bool {
        let all = model.instances_of(class, true);
        let shown = *self.shown.get(class).unwrap_or(&MAX_LISTED);
        let mut submit = false;
        egui::CollapsingHeader::new(format!("{title}  ·  {}", all.len()))
            .id_salt(class)
            .default_open(all.len() <= 3)
            .show(ui, |ui| {
                if all.is_empty() {
                    nothing(ui);
                }
                for e in all.iter().take(shown) {
                    ui.label(RichText::new(format!("{} · #{}", e.class(), e.id())).strong());
                    if locked {
                        egui::Grid::new((class, e.id()))
                            .num_columns(2)
                            .striped(true)
                            .show(ui, |ui| attribute_rows(ui, &model.attributes(e.id())));
                    } else {
                        submit |= ui.push_id(e.id(), |ui| self.actor(ui, model, e.id())).inner;
                    }
                    ui.add_space(8.0);
                }
                if all.len() > shown {
                    let more = t!("file-info-more", count = all.len() - shown);
                    if ui.button(more).clicked() {
                        self.shown.insert(class, shown + MAX_LISTED);
                    }
                }
            });
        submit
    }

    /// The fields of a person, organization or program, and its lists.
    fn actor(&mut self, ui: &mut Ui, model: &IfcModel, id: EntityId) -> bool {
        let lists = part_lists(model, id);
        let mut all = model.attributes(id);
        all.retain(|a| lists.iter().all(|l| l.attr != a.property.name));
        let attrs = editable_attributes(model, id);
        let drafts = self.drafts.entry((id, id)).or_default();
        let mut submit = render_schema_attrs_grid(ui, "own", None, &all, &attrs, drafts);
        for list in &lists {
            ui.add_space(2.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new(list.attr).weak());
                for &class in &list.classes {
                    let (name, tip) = match class {
                        "IfcActorRole" => (t!("file-info-role"), t!("file-info-role-tip")),
                        "IfcTelecomAddress" => {
                            (t!("file-info-contact"), t!("file-info-contact-tip"))
                        }
                        _ => (t!("file-info-postal"), t!("file-info-postal-tip")),
                    };
                    let button = format!("{}  {name}", icon::PLUS);
                    if ui.small_button(button).on_hover_text(tip).clicked() {
                        self.added.push(Added {
                            owner: id,
                            class,
                            drafts: Drafts::new(),
                        });
                    }
                }
            });
            ui.indent(list.attr, |ui| {
                for p in &list.parts {
                    let key = (id, p.id);
                    let gone = self.removed.contains(&key);
                    let title = RichText::new(format!("{} · #{}", p.class, p.id));
                    ui.horizontal(|ui| {
                        let (title, icon, tip) = match gone {
                            true => (
                                title.strikethrough().weak(),
                                icon::ARROW_COUNTER_CLOCKWISE,
                                t!("file-info-keep"),
                            ),
                            false => (title, icon::TRASH, t!("file-info-remove")),
                        };
                        ui.label(title);
                        if ui.small_button(icon).on_hover_text(tip).clicked()
                            && !self.removed.remove(&key)
                        {
                            self.removed.insert(key);
                        }
                    });
                    if !gone {
                        let drafts = self.drafts.entry(key).or_default();
                        submit |= render_schema_attrs_grid(ui, p.id, None, &[], &p.fields, drafts);
                    }
                }
                let mut dropped = None;
                for (k, a) in self.added.iter_mut().enumerate() {
                    if a.owner != id || !list.classes.contains(&a.class) {
                        continue;
                    }
                    ui.horizontal(|ui| {
                        ui.label(format!("{} · {}", a.class, t!("file-info-new")));
                        let button = ui.small_button(icon::TRASH);
                        if button.on_hover_text(t!("file-info-remove")).clicked() {
                            dropped = Some(k);
                        }
                    });
                    let fields = part_fields(model, a.class);
                    submit |=
                        render_schema_attrs_grid(ui, ("new", k), None, &[], &fields, &mut a.drafts);
                }
                if let Some(k) = dropped {
                    self.added.remove(k);
                }
            });
        }
        submit
    }
}

impl ClarezaApp {
    pub(super) fn file_info_window(&mut self, ctx: &egui::Context) {
        let Some(id) = self.file_info.model else {
            return;
        };
        let Some(entry) = self.project.scene.model(id) else {
            self.file_info = FileInfo::default();
            return;
        };
        let (model, locked) = (entry.model.clone(), entry.reference);
        let names: Vec<(ModelId, String)> = (self.project.scene.models.iter())
            .map(|m| (m.id, m.name.clone()))
            .collect();
        let info = &mut self.file_info;
        info.sync(&model, &entry.survey);
        let origin = entry.origin;
        let fields = model.header_fields();

        let (mut open, mut apply, mut chosen) = (true, false, id);
        let screen = ctx.content_rect();
        let height = (screen.height() - 200.0).clamp(240.0, 620.0);
        egui::Window::new(format!("{}  {}", icon::INFO, t!("file-info")))
            .id(egui::Id::unique("clareza-file-info"))
            .open(&mut open)
            .collapsible(false)
            .default_width(560.0)
            .default_height(height)
            .default_pos(egui::pos2(screen.center().x - 280.0, screen.top() + 120.0))
            .show(ctx, |ui| {
                let own = names.iter().find(|(m, _)| *m == id);
                let own = own.map_or("", |(_, n)| n.as_str());
                if names.len() > 1 {
                    egui::ComboBox::from_id_salt("file_info_model")
                        .width(ui.available_width() - 8.0)
                        .truncate()
                        .selected_text(own)
                        .show_ui(ui, |ui| {
                            for (m, name) in &names {
                                ui.selectable_value(&mut chosen, *m, name);
                            }
                        });
                } else {
                    ui.label(RichText::new(own).strong());
                }
                ui.separator();
                egui::Panel::bottom("file_info_footer").show(ui, |ui| {
                    ui.add_space(4.0);
                    let wrong = info.moved().err();
                    let changed = !locked && wrong.is_none() && !info.ops(&model).is_empty();
                    let button = format!("{}  {}", icon::CHECK, t!("file-info-apply"));
                    ui.horizontal_wrapped(|ui| {
                        apply = ui
                            .add_enabled(changed, egui::Button::new(button))
                            .on_hover_text(t!("file-info-apply-tip"))
                            .clicked();
                        if let Some(why) = wrong {
                            ui.label(RichText::new(why).color(theme::error()));
                        }
                    });
                });
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        info.header(ui, &fields, locked);
                        ui.separator();
                        apply |= info.coordinates(ui, origin, locked);
                        ui.separator();
                        for (title, class) in [
                            (t!("file-info-people"), "IfcPerson"),
                            (t!("file-info-organizations"), "IfcOrganization"),
                            (t!("file-info-programs"), "IfcApplication"),
                        ] {
                            apply |= info.instances(ui, &model, (title, class), locked);
                        }
                    });
            });
        if apply && info.moved().is_ok() {
            let ops = info.ops(&model);
            self.apply_edit_step(t!("file-info-step"), vec![(id, ops)]);
        }
        if !open {
            self.file_info = FileInfo::default();
        } else if chosen != id {
            self.file_info.model = Some(chosen);
        }
    }
}
