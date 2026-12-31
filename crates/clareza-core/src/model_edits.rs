//! Changes to the data of the open models, in memory, with the history of each
//! one. Writing the files is a separate step ([`ModelEdits::write`]).

use clareza_i18n::t;
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use clareza_edit::{EditBatch, EditOp, ModelHistory, ReadyBatch};
use clareza_model::IfcModel;

use crate::actions::Summary;
use crate::disk::Stamp;
use crate::locate::same_file;
use crate::scene::{ElemKey, ManualAdjust, ModelEntry, ModelId, Scene};
use glam::{DAffine3, DVec3};

/// Operations of each model.
pub type ModelOps = Vec<(ModelId, Vec<EditOp>)>;

/// The history of each model that was changed.
#[derive(Default)]
pub struct ModelEdits(HashMap<ModelId, ModelHistory>);

/// Leaves out what changes nothing and the previous revision, which is only for
/// comparison.
pub fn editable(scene: &Scene, per_model: ModelOps) -> ModelOps {
    (per_model.into_iter())
        .filter(|(id, ops)| !ops.is_empty() && scene.model(*id).is_none_or(|m| !m.reference))
        .collect()
}

impl ModelEdits {
    pub fn get(&self, id: ModelId) -> Option<&ModelHistory> {
        self.0.get(&id)
    }

    pub fn models(&self) -> impl Iterator<Item = ModelId> {
        self.0.keys().copied()
    }

    pub fn is_dirty(&self, id: ModelId) -> bool {
        self.get(id).is_some_and(ModelHistory::is_dirty)
    }

    pub fn forget(&mut self, id: ModelId) {
        self.0.remove(&id);
    }

    /// Its file already has the edits, written by someone else.
    pub fn mark_saved(&mut self, id: ModelId) {
        if let Some(h) = self.0.get_mut(&id) {
            h.mark_saved();
        }
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }

    /// Changes the models, all or none; returns the ones that changed. The
    /// caller records it in the project history.
    pub fn edit(
        &mut self,
        scene: &mut Scene,
        label: &str,
        per_model: ModelOps,
    ) -> Result<Vec<ModelId>, String> {
        // The histories only change once all of them have worked.
        let mut ready = Vec::new();
        for (id, ops) in editable(scene, per_model) {
            let Some(m) = scene.model(id) else {
                continue;
            };
            let label = label.to_owned();
            let batch = ReadyBatch::new(&m.model, EditBatch { label, ops })
                .map_err(|e| t!("edit-failed", e = e))?;
            ready.push((id, batch));
        }
        let mut touched = Vec::new();
        for (id, batch) in ready {
            let Some(m) = scene.model(id) else {
                continue;
            };
            let history = (self.0.entry(id)).or_insert_with(|| ModelHistory::from_model(&m.model));
            let before = history.written();
            let model = history.push(batch);
            scene.update_model_metadata(id, model, history.motion());
            settle(scene, id, before, history.written());
            touched.push(id);
        }
        Ok(touched)
    }

    /// Moves one step in the history of each model. If one fails, none moves.
    pub fn step(
        &mut self,
        scene: &mut Scene,
        models: &[ModelId],
        forward: bool,
    ) -> Result<(), String> {
        let mut ready = Vec::new();
        for &id in models {
            let Some(h) = self.get(id) else {
                continue;
            };
            let step = h.prepare_step(forward).map_err(|e| match forward {
                true => t!("edit-redo-failed", e = e),
                false => t!("edit-undo-failed", e = e),
            })?;
            ready.extend(step.map(|s| (id, s)));
        }
        for (id, step) in ready {
            if let Some(h) = self.0.get_mut(&id) {
                let before = h.written();
                let model = h.take_step(step);
                scene.update_model_metadata(id, model, h.motion());
                settle(scene, id, before, h.written());
            }
        }
        Ok(())
    }

    /// The position adjustment of a model and what it turns around, for the
    /// file as it was last saved: what was written in it since then may be lost.
    pub fn saved_adjustment(&self, m: &ModelEntry) -> (ManualAdjust, DVec3) {
        let Some(h) = self.get(m.id) else {
            return (m.adjust, m.pivot);
        };
        let (written, motion) = h.saved_position();
        let pivot = (motion * h.motion().inverse()).transform_point3(m.pivot);
        (balance(m.adjust, h.written(), written), pivot)
    }

    /// Writes the model to `dest`, creating its folder. The model in the scene
    /// keeps the path it had. Its own file is not replaced if another program
    /// saved it since it was read ([`ModelEntry::changed_on_disk`]).
    pub fn write(&mut self, scene: &mut Scene, id: ModelId, dest: &Path) -> Result<(), String> {
        let m = scene.model(id).ok_or(t!("model-not-found"))?;
        let name = dest.file_name().unwrap_or_default().to_string_lossy();
        let own = same_file(&m.path, dest);
        if own && m.changed_on_disk() {
            return Err(t!("disk-changed", name = name));
        }
        let failed = |e: &dyn std::fmt::Display| t!("edit-save-failed", file = name, e = e);
        let zip_entry = (self.get(id))
            .and_then(|h| h.zip_entry_name().map(str::to_owned))
            .or_else(|| m.model.step().zip_entry_name().map(str::to_owned));
        if let Some(dir) = dest.parent() {
            std::fs::create_dir_all(dir).map_err(|e| failed(&e))?;
        }
        clareza_step::save_step_atomic(dest, m.model.step().bytes(), zip_entry.as_deref())
            .map_err(|e| failed(&e))?;
        if let Some(h) = self.0.get_mut(&id) {
            h.mark_saved();
        }
        if own && let Some(m) = scene.model_mut(id) {
            m.disk = Stamp::of(dest);
        }
        Ok(())
    }
}

/// An adjustment that is in the file no longer applies on top of it, and one
/// that left the file does: the model stays where it is.
fn settle(scene: &mut Scene, id: ModelId, before: [f64; 4], after: [f64; 4]) {
    if let Some(m) = scene.model_mut(id).filter(|_| before != after) {
        m.adjust = balance(m.adjust, before, after);
    }
}

fn balance(a: ManualAdjust, before: [f64; 4], after: [f64; 4]) -> ManualAdjust {
    let [x, y, z] = a.offset.to_array();
    let mut all = [x, y, z, a.rotation_deg];
    for (v, (before, after)) in all.iter_mut().zip(before.into_iter().zip(after)) {
        *v += before - after;
        // What is left of adding and taking away.
        if v.abs() < 1e-9 {
            *v = 0.0;
        }
    }
    let [x, y, z, rotation_deg] = all;
    ManualAdjust {
        offset: DVec3::new(x, y, z),
        rotation_deg,
    }
}

/// A model before the changes.
struct Before {
    id: ModelId,
    model: Arc<IfcModel>,
    history: Option<ModelHistory>,
}

/// Changes that can still go back all at once: under review, or of a script
/// that is still running.
#[derive(Default)]
pub struct Trial(Vec<Before>);

impl Trial {
    /// Stores the models that `ops` will change as they are now, if they are not
    /// stored yet.
    pub fn include(&mut self, scene: &Scene, edits: &ModelEdits, ops: &ModelOps) {
        for (id, _) in ops {
            if let Some(m) = scene.model(*id).filter(|_| !self.has(*id)) {
                self.0.push(Before {
                    id: *id,
                    model: m.model.clone(),
                    history: edits.get(*id).cloned(),
                });
            }
        }
    }

    pub fn has(&self, id: ModelId) -> bool {
        self.0.iter().any(|b| b.id == id)
    }

    pub fn models(&self) -> Vec<ModelId> {
        self.0.iter().map(|b| b.id).collect()
    }

    /// The model's history without these changes; `None`: it is not one of
    /// their models.
    pub fn history_before(&self, id: ModelId) -> Option<Option<&ModelHistory>> {
        let b = self.0.iter().find(|b| b.id == id)?;
        Some(b.history.as_ref())
    }

    /// What changed in these elements.
    pub fn summary(&self, scene: &Scene, touched: &[ElemKey]) -> Summary {
        let old = self.0.iter().map(|b| (b.id, b.model.clone())).collect();
        let new = (self.0.iter())
            .filter_map(|b| Some((b.id, scene.model(b.id)?.model.clone())))
            .collect();
        Summary::of(&old, &new, touched)
    }

    /// In each model, everything becomes a single step, even though made little
    /// by little.
    pub fn join(&self, edits: &mut ModelEdits, label: &str) {
        for b in &self.0 {
            let position = b.history.as_ref().map_or(0, ModelHistory::position);
            if let Some(h) = edits.0.get_mut(&b.id) {
                h.join_since(position, label);
            }
        }
    }

    /// Goes back to the previous models, except `gone`, which is no longer the
    /// same.
    pub fn put_back(self, scene: &mut Scene, edits: &mut ModelEdits, gone: Option<ModelId>) {
        for b in self.0 {
            let moved = (b.history.as_ref()).map_or(DAffine3::IDENTITY, ModelHistory::motion);
            let written = |h: Option<&ModelHistory>| h.map_or([0.0; 4], ModelHistory::written);
            let (now, before) = (written(edits.get(b.id)), written(b.history.as_ref()));
            if Some(b.id) == gone || !scene.update_model_metadata(b.id, b.model, moved) {
                continue;
            }
            settle(scene, b.id, now, before);
            match b.history {
                Some(h) => edits.0.insert(b.id, h),
                None => edits.0.remove(&b.id),
            };
        }
    }
}

#[cfg(test)]
#[path = "model_edits_tests.rs"]
mod tests;
