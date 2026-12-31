//! What the window adds to the work of a script ([`clareza_core::work`]): the
//! changes to the models go through the user's review, and a model may be closed
//! while it runs.

use clareza_i18n::t;

use super::ClarezaApp;
use crate::scene::ModelId;

impl ClarezaApp {
    /// Steps of the AI program being served.
    pub(super) fn ai_made(&mut self, steps: impl IntoIterator<Item = u64>) {
        let client = self.ai.client().to_owned();
        self.ai.made(&client, steps);
    }

    /// Steps of the script that an AI program asked for: meanwhile, another one
    /// may be being served.
    pub(super) fn ai_script_made(&mut self, steps: Option<u64>) {
        if let Some(a) = &self.script.asked {
            self.ai.made(&a.client, steps);
        }
    }

    /// A model is about to be removed or replaced (`gone`), or all of them.
    pub(super) fn script_loses(&mut self, gone: Option<ModelId>) {
        if gone.is_none() && self.script.is_running() {
            // It would go on in a project it was not started for.
            self.script.stop();
            self.project.work.fail(t!("script-all-closed"));
            return;
        }
        let waiting = self.project.work.waiting();
        let building = (self.edit.review.as_ref())
            .is_some_and(|r| r.is_building() && gone.is_none_or(|id| r.has_model(id)));
        let waiting = match gone {
            Some(id) => waiting.has_model(id),
            None => !waiting.is_empty(),
        };
        if building || waiting {
            self.project.work.fail(t!("script-model-closed"));
        }
    }
}
