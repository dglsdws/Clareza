//! "Fix findings" window of the integrity check: the person chooses, sees what
//! changes and how many findings are left, and only then applies. The fix is
//! tried on a copy, in the background.

use clareza_core::typed::changed_attrs;
use std::collections::HashMap;
use std::sync::Arc;

use clareza_core::repair::{
    Answer, Choice, Fix, Plan, Twice, about_rewrite, can_hold, choices, plan,
};
use clareza_edit::{EditableAttr, apply_ops_to_model, editable_attributes};
use clareza_i18n::t;
use clareza_integrity::{CheckOptions, IntegrityReport};
use clareza_model::{EntityId, IfcModel};
use eframe::egui::{self, RichText, Ui};
use egui_phosphor::regular as icon;

use super::ClarezaApp;
use super::background::{Job, Poll};
use super::edit_ui::render_schema_attrs_grid;
use crate::scene::ModelId;
use crate::theme;

/// Changes listed; the count says how many there are.
const LISTED: usize = 200;

/// Errors and warnings.
type Counts = (usize, usize);

/// The fix tried on a copy of the model.
struct Trial {
    /// Of which model and answer.
    of: (Arc<IfcModel>, Answer),
    job: Job<Result<Counts, String>>,
    result: Option<Result<Counts, String>>,
}

impl Trial {
    fn start(
        of: (Arc<IfcModel>, Answer),
        plan: &Plan,
        opts: CheckOptions,
        ctx: &egui::Context,
    ) -> Self {
        let (model, ops) = (of.0.clone(), plan.ops.clone());
        let job = Job::start(ctx, move || {
            let after = apply_ops_to_model(&model, &ops).map_err(|e| e.to_string());
            after.map(|m| counts(&clareza_integrity::check_with_options(&m, &opts)))
        });
        Self {
            of,
            job,
            result: None,
        }
    }

    fn poll(&mut self) {
        if self.result.is_none() {
            self.result = match self.job.poll() {
                Poll::Ready(r) => Some(r),
                Poll::Waiting => None,
                Poll::Crashed => Some(Err(t!("fix-crashed").into())),
            };
        }
    }
}

fn counts(r: &IntegrityReport) -> Counts {
    (r.error_count(), r.warning_count())
}

pub(super) struct FixWindow {
    model: ModelId,
    /// Title of the group of findings.
    what: String,
    fix: Fix,
    /// What changes.
    entities: Vec<EntityId>,
    /// An owner of the repeated `GlobalId` keeps it.
    kept: bool,
    answer: Option<Answer>,
    /// What can be chosen in this model.
    choices: Option<(Arc<IfcModel>, Vec<Choice>)>,
    texts: HashMap<String, String>,
    plan: Option<(Arc<IfcModel>, Answer, Result<Plan, String>)>,
    trial: Option<Trial>,
}

/// Name of the option, and what it does.
fn option(choice: Choice) -> (&'static str, &'static str) {
    match choice {
        Choice::Type => (t!("fix-type"), t!("fix-type-tip")),
        Choice::Element => (t!("fix-element"), t!("fix-element-tip")),
        Choice::Number => (t!("fix-number"), t!("fix-number-tip")),
        Choice::Blank => (t!("fix-blank"), t!("fix-blank-tip")),
        Choice::First => (t!("fix-first"), t!("fix-first-tip")),
        Choice::Last => (t!("fix-last"), t!("fix-last-tip")),
        Choice::All => (t!("fix-all"), t!("fix-all-tip")),
    }
}

impl FixWindow {
    pub(super) fn new(
        model: ModelId,
        what: String,
        fix: Fix,
        entities: Vec<EntityId>,
        findings: usize,
    ) -> Self {
        let answer = match fix {
            Fix::GlobalId => Some(Answer::GlobalId),
            Fix::Owner => Some(Answer::Owner),
            Fix::Shape => Some(Answer::Shape),
            Fix::Rewrite(how) => Some(Answer::Rewrite(how)),
            Fix::TypeClass => Some(Answer::ChangeType),
            Fix::CommonClass => Some(Answer::CommonClass),
            Fix::Measure | Fix::Twice(_) | Fix::Place | Fix::Fill(_) | Fix::Clean => None,
        };
        Self {
            model,
            what,
            fix,
            kept: fix == Fix::GlobalId && entities.len() < findings,
            entities,
            answer,
            choices: None,
            texts: HashMap::new(),
            plan: None,
            trial: None,
        }
    }

    /// Redoes the plan and the trial when the model or the answer changed.
    fn refresh(&mut self, model: &Arc<IfcModel>, opts: &CheckOptions, ctx: &egui::Context) {
        if let Some(t) = &mut self.trial {
            t.poll();
        }
        if !(self.choices.as_ref()).is_some_and(|(m, _)| Arc::ptr_eq(m, model)) {
            let all = choices(model, self.fix, &self.entities);
            // With a single way out, there is nothing to choose.
            if let [only] = all[..] {
                self.answer = only.answer(self.fix);
            }
            self.choices = Some((model.clone(), all));
        }
        let Some(answer) = &self.answer else {
            self.plan = None;
            return;
        };
        let current = |m: &Arc<IfcModel>, a: &Answer| Arc::ptr_eq(m, model) && a == answer;
        if !(self.plan.as_ref()).is_some_and(|(m, a, _)| current(m, a)) {
            let made = plan(model, &self.entities, answer);
            self.plan = Some((model.clone(), answer.clone(), made));
        }
        let Some((_, _, Ok(plan))) = &self.plan else {
            return;
        };
        let go = match &self.trial {
            // One at a time: the next starts when this one finishes.
            Some(t) => t.result.is_some() && !current(&t.of.0, &t.of.1),
            None => true,
        };
        if go && !plan.ops.is_empty() {
            let of = (model.clone(), answer.clone());
            self.trial = Some(Trial::start(of, plan, opts.clone(), ctx));
        }
    }

    /// Result of the trial of what is on the screen.
    fn tried(&self) -> Option<&Result<Counts, String>> {
        let (m, a, _) = self.plan.as_ref()?;
        let t = self.trial.as_ref()?;
        (Arc::ptr_eq(m, &t.of.0) && *a == t.of.1)
            .then_some(t.result.as_ref())
            .flatten()
    }

    /// Its button waits for this.
    #[cfg(test)]
    pub fn is_trying(&self) -> bool {
        self.trial.as_ref().is_some_and(|t| t.result.is_none())
    }

    fn question(&mut self, ui: &mut Ui, places: &[(EntityId, String)], attr: &[EditableAttr]) {
        let text = match self.fix {
            Fix::GlobalId if self.kept => t!("fix-what-id-kept"),
            Fix::GlobalId => t!("fix-what-id"),
            Fix::TypeClass => t!("fix-what-type"),
            Fix::Place if places.is_empty() => t!("fix-place-none"),
            Fix::Place => t!("fix-what-place"),
            Fix::Fill(_) => t!("fix-what-fill"),
            Fix::Owner => t!("fix-what-owner"),
            Fix::Shape => t!("fix-what-shape"),
            Fix::Rewrite(how) => about_rewrite(how),
            Fix::Measure => t!("fix-what-measure"),
            Fix::Twice(Twice::Property) => t!("fix-what-name"),
            Fix::Twice(Twice::Material) => t!("fix-what-material"),
            Fix::Twice(Twice::Unit) => t!("fix-what-unit"),
            Fix::CommonClass => t!("fix-what-common"),
            Fix::Clean => t!("fix-clean-tip"),
        };
        ui.add(egui::Label::new(text).wrap());
        ui.add_space(6.0);
        match self.fix {
            Fix::TypeClass | Fix::Measure | Fix::Twice(_) => {
                let all = self.choices.as_ref().map_or(&[][..], |(_, all)| all);
                ui.horizontal_wrapped(|ui| {
                    for choice in all {
                        let (text, tip) = option(*choice);
                        ui.radio_value(&mut self.answer, choice.answer(self.fix), text)
                            .on_hover_text(tip);
                    }
                });
            }
            Fix::Place if !places.is_empty() => {
                let chosen = match &self.answer {
                    Some(Answer::Place(id)) => places.iter().find(|(p, _)| p == id),
                    _ => None,
                };
                let shown = chosen.map_or(t!("fix-place-pick"), |(_, l)| l.trim());
                egui::ComboBox::from_id_salt("fix_place")
                    .width(ui.available_width() - 8.0)
                    .truncate()
                    .selected_text(shown)
                    .show_ui(ui, |ui| {
                        for (id, label) in places {
                            let answer = Some(Answer::Place(*id));
                            ui.selectable_value(&mut self.answer, answer, label);
                        }
                    });
            }
            Fix::Fill(name) => {
                render_schema_attrs_grid(ui, "fix_fill", None, &[], attr, &mut self.texts);
                let typed = changed_attrs(attr, &self.texts).pop();
                self.answer = typed.map(|(_, value)| Answer::Fill(name, value));
            }
            _ => {}
        }
    }

    fn outcome(&self, ui: &mut Ui, before: Counts) {
        let Some((_, _, made)) = &self.plan else {
            return;
        };
        let small = |text: &str| RichText::new(text).small();
        let wrapped = |ui: &mut Ui, text: RichText| {
            ui.add(egui::Label::new(text).wrap());
        };
        let plan = match made {
            Ok(p) => p,
            Err(e) => return wrapped(ui, small(e).color(theme::error())),
        };
        ui.separator();
        if plan.ops.is_empty() {
            wrapped(ui, small(t!("fix-nothing")).color(theme::text_dim()));
        } else {
            ui.label(RichText::new(t!("fix-changes", n = plan.lines.len())).strong());
        }
        egui::ScrollArea::vertical()
            .id_salt("fix_changes")
            .max_height(220.0)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                for line in plan.lines.iter().take(LISTED) {
                    wrapped(ui, small(&line.replace('→', icon::ARROW_RIGHT)));
                }
                let more = plan.lines.len().saturating_sub(LISTED);
                if more > 0 {
                    ui.label(small(&t!("fix-more", n = more)).italics());
                }
            });
        for note in &plan.notes {
            let text = format!("{}  {note}", icon::WARNING);
            wrapped(ui, small(&text).color(theme::warn()));
        }
        if plan.ops.is_empty() {
            return;
        }
        ui.add_space(6.0);
        match self.tried() {
            None => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(small(t!("fix-testing")).color(theme::text_dim()));
                });
            }
            Some(Err(e)) => wrapped(ui, small(e).color(theme::error())),
            Some(Ok(after)) => {
                let better = *after < before;
                let text = t!(
                    "fix-result",
                    errors = t!("error-count", n = after.0),
                    warnings = t!("warning-count", n = after.1),
                    errors_before = t!("error-count", n = before.0),
                    warnings_before = t!("warning-count", n = before.1),
                );
                let (glyph, color) = match better {
                    true => (icon::CHECK_CIRCLE, theme::ok()),
                    false => (icon::WARNING, theme::warn()),
                };
                wrapped(ui, RichText::new(format!("{glyph}  {text}")).color(color));
            }
        }
    }
}

impl ClarezaApp {
    pub(super) fn fix_window(&mut self, ctx: &egui::Context) {
        let Some(mut w) = self.fix.take() else {
            return;
        };
        let Some(entry) = self.project.scene.model(w.model) else {
            return;
        };
        let model = entry.model.clone();
        let report = self.project.integrity.iter().find(|r| r.model == w.model);
        let before = report.map_or((0, 0), |r| counts(&r.report));
        let mut places = Vec::new();
        if matches!(w.fix, Fix::Place) {
            // The project is not in the list of containers of the panel.
            let project = model.instances_of("IfcProject", false);
            let project = (project.first())
                .map(|p| (p.id(), p.name().unwrap_or_else(|| p.class().to_owned())));
            places = (project.into_iter())
                .chain(self.project.scene.containers(w.model))
                .filter(|(id, _)| can_hold(&model, *id, &w.entities))
                .collect();
        }
        let mut attr = Vec::new();
        if let (Fix::Fill(name), Some(&id)) = (w.fix, w.entities.first()) {
            attr = editable_attributes(&model, id);
            attr.retain(|a| a.name == name);
        }
        w.refresh(&model, &self.integrity.options(), ctx);

        let (mut open, mut apply, mut cancel) = (true, false, false);
        let at = self.viewport_rect.min + egui::vec2(24.0, 24.0);
        egui::Window::new(format!("{}  {}", icon::WRENCH, t!("fix-title")))
            .id(egui::Id::unique("clareza-fix"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_pos(at)
            .show(ctx, |ui| {
                ui.set_width(440.0);
                ui.add(egui::Label::new(RichText::new(&w.what).strong()).wrap());
                if self.project.scene.models.len() > 1
                    && let Some(m) = self.project.scene.model(w.model)
                {
                    ui.label(RichText::new(&m.name).small().color(theme::text_dim()));
                }
                ui.add_space(4.0);
                w.question(ui, &places, &attr);
                w.outcome(ui, before);
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(t!("fix-undo"))
                            .small()
                            .color(theme::text_dim()),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let ready = w.answer.is_some() && matches!(w.tried(), Some(Ok(_)));
                        let yes = format!("{}  {}", icon::CHECK, t!("fix-apply"));
                        let yes = egui::Button::new(RichText::new(yes).strong());
                        apply = ui.add_enabled(ready, yes).clicked();
                        cancel = ui.button(t!("cancel")).clicked();
                    });
                });
            });
        if apply && let Some((_, _, Ok(plan))) = w.plan {
            let label = t!("fix-step", what = w.what);
            self.apply_edit_step(label, vec![(w.model, plan.ops)]);
        } else if open && !cancel {
            self.fix = Some(w);
        }
    }
}
