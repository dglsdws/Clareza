//! Scripts the AI writes. They run like the user's, but the result goes back to
//! the AI, what they change in the project goes through the same authorization
//! as its other requests, and the user can see the code and stop.

use clareza_core::actions::{Action, Level, Outcome as Done, Page, Reply, ScriptReport, ScriptRun};
use clareza_core::bench::Bench;
use clareza_core::work::By;
use clareza_i18n::t;
use clareza_mcp::Answer;
use clareza_script::{ErrorKind, Outcome};
use eframe::egui::{self, RichText, Ui};
use egui_phosphor::regular as icon;

use super::ClarezaApp;
use super::ai_ui::Want;
use crate::theme;

/// The last script an AI had run.
pub(super) struct Asked {
    pub client: String,
    pub run: ScriptRun,
    /// Empty while it runs.
    report: Option<ScriptReport>,
    /// What came of the model review.
    models: Option<String>,
}

impl Asked {
    pub fn reviewed(&mut self, text: String) {
        self.models = Some(text);
    }

    fn answer(&self, page: Page) -> Option<Answer> {
        let mut report = self.report.clone()?;
        report.changed.extend(self.models.clone());
        let failed = report.error.is_some();
        let Reply { text, data, .. } = report.answer(page);
        Some(Answer {
            text,
            data,
            failed,
            ..Default::default()
        })
    }
}

/// A piece of code opened for the user to read.
#[derive(Clone)]
pub(super) struct Viewing {
    title: String,
    code: String,
}

impl Viewing {
    pub fn new(title: &str, code: &str) -> Self {
        Self {
            title: title.to_owned(),
            code: code.to_owned(),
        }
    }
}

impl ClarezaApp {
    /// The AI asked to run a script. Whoever asked waits in `ai_ui`.
    pub(super) fn run_requested(&mut self, run: ScriptRun) -> Done {
        if self.script.is_running() {
            return Err(t!("ai-script-busy").into());
        }
        if self.edit.reviews_ai_script() {
            return Err(t!("ai-script-pending").into());
        }
        if run.changes && self.edit.review.is_some() {
            return Err(t!("ai-review-busy").into());
        }
        self.start_script(
            run.code.clone().into(),
            By::AiScript,
            Some(run.title.clone()),
            super::content_ui::no_press(&Default::default()),
        )
        .map_err(|e| t!("ai-script-not-run", e = e))?;
        self.script.asked = Some(Asked {
            client: self.ai.client().to_owned(),
            run,
            report: None,
            models: None,
        });
        Ok(Reply::text(""))
    }

    /// Someone asked for the result of the last script.
    pub(super) fn result_requested(&self) -> Done {
        match &self.script.asked {
            Some(a) if a.client == self.ai.client() => Ok(Reply::text("")),
            _ => Err(t!("ai-script-none").into()),
        }
    }

    /// `None`: it is still running, or the user is still reviewing what it
    /// changed.
    pub(super) fn script_answer(&self, page: Page) -> Option<Answer> {
        if self.edit.reviews_ai_script() {
            return None;
        }
        self.script.asked.as_ref()?.answer(page)
    }

    /// Why the answer has not come yet.
    pub(super) fn script_doing(&self) -> &'static str {
        if self.edit.reviews_ai_script() {
            t!("ai-script-reviewing")
        } else if self.ai.is_asking() {
            t!("ai-script-asking")
        } else {
            t!("ai-script-wait")
        }
    }

    /// What is missing for a script to do this: nothing (`true`), or the user
    /// saying so.
    pub(super) fn script_may(&mut self, actions: &mut [Action]) -> Result<bool, String> {
        if self.project.work.by == By::Extension {
            return self.extensions.refuses(actions).map(|()| true);
        }
        let Some(a) = (self.script.asked.as_ref()).filter(|_| self.project.work.by == By::AiScript)
        else {
            return Ok(true);
        };
        if !a.run.changes && actions.iter().any(|x| x.level() > Level::View) {
            return Err(t!("ai-script-reads").into());
        }
        let client = a.client.clone();
        let what = t!("ai-run-script", title = a.run.title);
        match self.ai.check(&client, actions)? {
            None => Ok(true),
            Some(want) => {
                self.ask_for_script(client, want, what);
                Ok(false)
            }
        }
    }

    fn ask_for_script(&mut self, client: String, want: Want, what: String) {
        if self.ai.question(client, want, vec![what]) {
            self.call_person();
        }
    }

    /// The AI's script finished, or stopped.
    pub(super) fn report_script(&mut self, out: Outcome, changed: Vec<String>) {
        let Some(a) = &mut self.script.asked else {
            return;
        };
        let (result, error) = match out.result {
            Ok(value) => (value, None),
            Err(e) if e.kind == ErrorKind::Stopped => {
                let text = t!("ai-script-stopped");
                (Default::default(), Some(text.to_owned()))
            }
            Err(e) => (Default::default(), Some(e.to_string())),
        };
        a.report = Some(ScriptReport {
            result,
            printed: out.output,
            omitted: out.omitted,
            error,
            changed,
        });
    }

    /// The user turned off the AI connection: its script does not continue.
    pub(super) fn drop_ai_script(&mut self) {
        if self.script.stop_if(&self.project.work, By::AiScript) {
            self.undo_work();
        }
        if !self.edit.reviews_ai_script() {
            self.script.asked = None;
        }
    }

    /// In the status bar, while an AI script runs.
    pub(super) fn ai_script_status(&mut self, ui: &mut Ui) {
        let Some(a) = (self.script.asked.as_ref())
            .filter(|_| self.script.runs(&self.project.work, By::AiScript))
        else {
            return;
        };
        let text = format!(
            "{}  {}",
            icon::ROBOT,
            t!(
                "ai-running-script",
                client = a.client,
                title = short(&a.run.title)
            )
        );
        ui.label(RichText::new(text).color(theme::accent_text()));
        let see = ui
            .small_button(t!("ext-see-script"))
            .clicked()
            .then(|| Viewing::new(&a.run.title, &a.run.code));
        if see.is_some() {
            self.script.viewing = see;
        }
        if ui
            .small_button(format!("{}  {}", icon::STOP, t!("script-stop")))
            .on_hover_text(t!("ai-stop-tip"))
            .clicked()
        {
            self.script.stop();
        }
        ui.separator();
    }

    /// The code of a script, only to read, copy and save as a button.
    pub(super) fn code_window(&mut self, ctx: &egui::Context) {
        let Some(v) = &self.script.viewing else {
            return;
        };
        let mut open = true;
        let mut save = false;
        egui::Window::new(format!("{}  {}", icon::CODE, t!("ai-script-code")))
            .id(egui::Id::unique("clareza-script-code"))
            .open(&mut open)
            .collapsible(false)
            .default_size([620.0, 420.0])
            .min_size([320.0, 200.0])
            .default_pos(ctx.content_rect().center() - egui::vec2(310.0, 210.0))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .button(format!("{}  {}", icon::COPY, t!("copy")))
                            .clicked()
                        {
                            ui.ctx().copy_text(v.code.clone());
                        }
                        save = ui.button(t!("ext-save-as")).clicked();
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            ui.add(egui::Label::new(RichText::new(&v.title).strong()).truncate());
                        });
                    });
                });
                ui.separator();
                egui::ScrollArea::both()
                    .id_salt("ai-script-code")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.add(egui::Label::new(RichText::new(&v.code).monospace()).extend());
                    });
            });
        if save {
            let (code, title) = (v.code.clone(), v.title.clone());
            self.save_as_button(code, Some(title));
        }
        if !open || save {
            self.script.viewing = None;
        }
    }
}

/// A title on screen, in one line.
pub(super) fn short(title: &str) -> String {
    clareza_core::actions::cut(title, 50)
}

#[cfg(test)]
#[path = "script_ai_tests.rs"]
mod tests;
