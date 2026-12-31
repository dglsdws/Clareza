//! Model changes that a script requests one by one and that are made together.
//!
//! Each change made reads the whole model again. A script that changes 500
//! doors, one per call, would be very slow; here they wait until the script
//! asks for something that depends on them ([`Batch::is_seen_by`]) or finishes.

use std::collections::HashSet;

use clareza_edit::EditOp;

use super::{Action, Change, Edit, ElementRef, Field, ModelEdit, ModelPlan, Query, Target};
use crate::scene::{ElemKey, ModelId, Scene};

#[derive(Debug, Default)]
pub struct Batch {
    ops: Vec<(ModelId, Vec<EditOp>)>,
    touched: HashSet<ElemKey>,
    /// The same ones, as they are cited: GlobalId and `#123`.
    cited: HashSet<String>,
    /// Also changes what is read from other elements: a type, a storey.
    wide: bool,
}

impl Batch {
    pub fn is_empty(&self) -> bool {
        self.ops.is_empty()
    }

    pub fn has_model(&self, id: ModelId) -> bool {
        self.ops.iter().any(|(m, _)| *m == id)
    }

    /// Queues what `edit` planned.
    pub fn add(&mut self, edit: &ModelEdit, plan: &ModelPlan, scene: &Scene) {
        for (id, ops) in &plan.ops {
            match self.ops.iter_mut().find(|(m, _)| m == id) {
                Some((_, all)) => all.extend(ops.iter().cloned()),
                None => self.ops.push((*id, ops.clone())),
            }
        }
        self.wide |= (edit.changes.iter()).any(|c| {
            c.on_type
                || matches!(
                    c.field,
                    Field::Class { .. } | Field::Fix(_) | Field::RemoveDuplicates { .. }
                )
        });
        for &key in &plan.touched {
            if !self.touched.insert(key) {
                continue;
            }
            self.cited.insert(format!("#{}", key.id));
            match scene.global_of(key) {
                Some(i) => {
                    self.cited.insert(scene.index.records[i].guid.clone());
                }
                None => self.wide = true,
            }
        }
    }

    /// Some pending change is on one of these elements.
    pub fn overlaps(&self, plan: &ModelPlan) -> bool {
        self.wide || plan.touched.iter().any(|k| self.touched.contains(k))
    }

    /// The action would give a different result with the changes already made.
    pub fn is_seen_by(&self, action: &Action) -> bool {
        if self.is_empty() {
            return false;
        }
        match action {
            // Changing the same element again does not depend on what it has,
            // unless it is to leave a system: it has to be in it.
            Action::Model(e) => {
                self.wide
                    || (e.changes.iter()).any(|c| match &c.target {
                        // It depends on what is wrong at the moment.
                        _ if matches!(c.field, Field::Fix(_) | Field::RemoveDuplicates { .. }) => {
                            true
                        }
                        Target::Refs(refs) => {
                            matches!(c.field, Field::RemoveSystem(_)) && self.cites(refs)
                        }
                        _ => true,
                    })
            }
            Action::Ask(Query::Elements { refs, .. }) => self.wide || self.cites(refs),
            Action::CreateIssue(n) => n.target.as_ref().is_some_and(|t| match t {
                Target::Refs(refs) => self.wide || self.cites(refs),
                _ => true,
            }),
            Action::Edit(e) => match &**e {
                Edit::Set(s) => s.target.as_ref().is_some_and(by_data),
                // The answer counts the elements they apply to.
                Edit::Rule(_) | Edit::Test(_) => true,
                // The position adjustment may be waiting to be written.
                Edit::Models(_) => true,
                _ => false,
            },
            Action::View(
                Change::Select { target, .. }
                | Change::Isolate { target, .. }
                | Change::Hide(target)
                | Change::Show { target, .. }
                | Change::Frame(Some(target)),
            ) => by_data(target),
            Action::Go(_) | Action::Back | Action::Forward => false,
            _ => true,
        }
    }

    fn cites(&self, refs: &[ElementRef]) -> bool {
        refs.iter().any(|r| self.cited.contains(r.element.trim()))
    }

    pub fn take_ops(&mut self) -> Vec<(ModelId, Vec<EditOp>)> {
        std::mem::take(self).ops
    }
}

/// Which elements they are depends on their data.
fn by_data(target: &Target) -> bool {
    matches!(target, Target::Search(_) | Target::Problems(_))
}
