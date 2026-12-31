//! "Back to previous view": camera, visibility, clipping and colors. Selection
//! and measurements are left out: they change all the time and are not the
//! view.

use std::collections::HashSet;

use crate::camera::OrbitCamera;
use crate::colorize::ColorMode;
use crate::scene::ModelId;
use crate::section::SectionState;

use super::Desk;

/// Views kept in each direction.
const MAX: usize = 50;

/// The view at a given moment. Valid while the element list does not change.
#[derive(Debug, Clone, PartialEq)]
pub struct Shot {
    hidden: HashSet<usize>,
    isolated: Option<HashSet<usize>>,
    focus: bool,
    xray: bool,
    show_spaces: bool,
    models: Vec<(ModelId, bool)>,
    camera: OrbitCamera,
    section: SectionState,
    colors: ColorMode,
}

impl Shot {
    pub fn take(d: &Desk<'_>) -> Self {
        let mut section = d.section.clone();
        section.dragging_face = None;
        Self {
            hidden: d.view.hidden.clone(),
            isolated: d.view.isolated.clone(),
            focus: d.view.focus,
            xray: d.view.xray,
            show_spaces: d.view.show_spaces,
            models: d.scene.models.iter().map(|m| (m.id, m.visible)).collect(),
            camera: d.camera.clone(),
            section,
            colors: d.colors.clone(),
        }
    }

    fn put(self, d: &mut Desk<'_>) {
        d.view.hidden = self.hidden;
        d.view.isolated = self.isolated;
        d.view.focus = self.focus;
        d.view.xray = self.xray;
        d.view.show_spaces = self.show_spaces;
        d.view.dirty = true;
        for (id, visible) in self.models {
            if let Some(m) = d.scene.model_mut(id) {
                m.visible = visible;
            }
        }
        d.view.hidden_models = d.scene.hidden_ranges();
        *d.camera = self.camera;
        *d.section = self.section;
        *d.colors = self.colors;
    }
}

#[derive(Debug, Default)]
pub struct ViewHistory {
    back: Vec<Shot>,
    forward: Vec<Shot>,
    /// The step in progress has already saved the view from before it.
    recorded: bool,
}

impl ViewHistory {
    /// Starts another step. Everything that happens until the next one is
    /// reverted at once (isolate and frame, in a single click).
    pub fn new_step(&mut self) {
        self.recorded = false;
    }

    /// Snapshots the view before changing it. `None`: the step has already
    /// saved its own.
    pub fn begin(&mut self, d: &Desk<'_>) -> Option<Shot> {
        (!std::mem::replace(&mut self.recorded, true)).then(|| Shot::take(d))
    }

    /// Saves what [`Self::begin`] snapshotted, if the change was made.
    pub fn end(&mut self, before: Option<Shot>, done: bool) {
        let Some(shot) = before else { return };
        if done {
            self.forward.clear();
            push(&mut self.back, shot);
        } else {
            self.recorded = false;
        }
    }

    /// The elements moved within the list: what was saved is no longer valid.
    pub fn clear(&mut self) {
        self.back.clear();
        self.forward.clear();
    }

    pub fn can_go_back(&self) -> bool {
        !self.back.is_empty()
    }

    pub fn can_go_forward(&self) -> bool {
        !self.forward.is_empty()
    }

    /// `false`: there was no view different from this one.
    pub fn back(&mut self, d: &mut Desk<'_>) -> bool {
        step(&mut self.back, &mut self.forward, d)
    }

    pub fn forward(&mut self, d: &mut Desk<'_>) -> bool {
        step(&mut self.forward, &mut self.back, d)
    }
}

fn step(from: &mut Vec<Shot>, to: &mut Vec<Shot>, d: &mut Desk<'_>) -> bool {
    let now = Shot::take(d);
    // A step that changed nothing does not count.
    while let Some(shot) = from.pop() {
        if shot != now {
            push(to, now);
            shot.put(d);
            return true;
        }
    }
    false
}

fn push(list: &mut Vec<Shot>, shot: Shot) {
    if list.len() == MAX {
        list.remove(0);
    }
    list.push(shot);
}
