//! The session file a project came from, and how the project goes back to it.
//!
//! What could not be opened (a file that was moved, a computer that is off)
//! stays in the session, where it was.

use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::path::{Path, PathBuf};

use clareza_clash::{ClashRecord, ClashTest};
use clareza_diff::Change;
use clareza_i18n::t;

use crate::camera::OrbitCamera;
use crate::colorize::ColorMode;
use crate::disk::Stamp;
use crate::issues::Issue;
use crate::locate::same_file;
use crate::model_edits::ModelEdits;
use crate::report;
use crate::rules::RuleGroup;
use crate::scene::{ElemKey, ModelId, Scene, SelectionSet, ViewState};
use crate::section::SectionState;
use crate::session::{
    self, GuidIndex, SavedSet, SessionCompare, SessionFile, SessionPath, Viewpoint, moved_path,
};
use crate::table::TableConfig;
use crate::undo::Ignored;
use crate::verify::History;

/// The two models being compared.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Compare {
    pub old: ModelId,
    pub new: ModelId,
    /// The one that was opened by the comparison, and leaves with it.
    pub opened: Option<ModelId>,
}

impl Compare {
    pub fn has(self, id: ModelId) -> bool {
        self.old == id || self.new == id
    }

    /// Where an element is in the previous revision and in the new one.
    pub fn geometry_of(self, scene: &Scene, c: &Change) -> (Option<usize>, Option<usize>) {
        let at = |model, id: Option<_>| scene.global_of(ElemKey { model, id: id? });
        (at(self.old, c.old), at(self.new, c.new))
    }
}

/// What the project has now.
pub struct Contents<'a> {
    pub scene: &'a Scene,
    pub edits: &'a ModelEdits,
    pub sets: &'a [SelectionSet],
    pub views: &'a [Viewpoint],
    pub ids: Vec<&'a Path>,
    pub rules: &'a [RuleGroup],
    pub tests: &'a [ClashTest],
    pub clashes: &'a [ClashRecord],
    pub clash_round: u32,
    pub history: &'a History,
    pub issues: &'a [Issue],
    pub compare: Option<Compare>,
    pub ignored: &'a Ignored,
    pub tolerance_mm: f32,
    /// `None`: stays as it is in the file.
    pub screen: Option<Screen<'a>>,
}

/// What the user sees and how.
pub struct Screen<'a> {
    pub view: &'a ViewState,
    pub camera: &'a OrbitCamera,
    pub section: &'a SectionState,
    pub colors: &'a ColorMode,
    pub report: &'a report::Options,
    pub table: &'a TableConfig,
}

/// A session file that was opened or written.
pub struct SavedSession {
    path: PathBuf,
    file: SessionFile,
    /// The open model of each one in the file; `None`: it could not be opened.
    places: Vec<Option<ModelId>>,
    lost_ids: Vec<SessionPath>,
    /// Models that could not be opened and leave when it is saved.
    dropped: Vec<usize>,
    drops: bool,
}

fn same_name(a: &str, b: &Path) -> bool {
    let a = Path::new(a).file_name();
    a.is_some() && a == b.file_name()
}

impl SavedSession {
    pub fn new(
        path: PathBuf,
        file: SessionFile,
        places: Vec<Option<ModelId>>,
        lost_ids: Vec<SessionPath>,
    ) -> Self {
        Self {
            path,
            file,
            places,
            lost_ids,
            dropped: Vec::new(),
            drops: false,
        }
    }

    /// The models and IDS files that could not be opened, as the file says
    /// where they are.
    pub fn lost(&self) -> impl Iterator<Item = &str> {
        let models = (self.file.models.iter().zip(&self.places).enumerate())
            .filter(|(i, (_, id))| id.is_none() && !self.dropped.contains(i))
            .map(|(_, (m, _))| m.path.as_str());
        models.chain(self.lost_ids.iter().map(|i| i.path.as_str()))
    }

    /// Takes out a file that could not be opened. It leaves when the session is
    /// saved.
    pub fn drop_lost(&mut self, path: &str) -> bool {
        let models = (self.file.models.iter().zip(&self.places).enumerate())
            .filter(|(i, (m, id))| id.is_none() && m.path == path && !self.dropped.contains(i))
            .map(|(i, _)| i);
        let models: Vec<usize> = models.collect();
        let ids = self.lost_ids.len();
        self.lost_ids.retain(|i| i.path != path);
        let any = !models.is_empty() || self.lost_ids.len() < ids;
        self.dropped.extend(models);
        self.drops |= any;
        any
    }

    /// A file was taken out and the session was not saved since.
    pub fn has_dropped(&self) -> bool {
        self.drops
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// As it was opened or last written.
    pub fn file(&self) -> &SessionFile {
        &self.file
    }

    /// Another window or program saved the file since it was read or written
    /// here.
    pub fn changed_on_disk(&self) -> bool {
        Stamp::is_old(self.file.disk, &self.path)
    }

    /// The next [`Self::write`] replaces the file as it is now.
    pub fn save_over(&mut self) {
        self.file.disk = Stamp::of(&self.path);
    }

    /// Writes the project to this session file. `was`: the one it came from,
    /// which is not replaced if it [changed on the disk](Self::changed_on_disk).
    pub fn write(was: Option<&Self>, path: &Path, now: &Contents<'_>) -> Result<Self, String> {
        let path = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
        let dir = path.parent().unwrap_or(Path::new(""));
        if was.is_some_and(|w| same_file(&w.path, &path) && w.changed_on_disk()) {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            return Err(t!("disk-changed", name = name));
        }
        let mut file = was.map_or_else(SessionFile::empty, |w| w.file.clone());
        let was_places = was.map_or(&[][..], |w| &w.places);
        let was_dir = was.and_then(|w| w.path.parent()).unwrap_or(dir);
        let save = |id| {
            let m = now.scene.model(id)?;
            Some(session::save_model(now.scene, now.edits, m, dir))
        };

        // Opened later, by hand, from where it is now.
        let mut added: Vec<&Path> = (now.scene.models.iter())
            .filter(|m| !was_places.contains(&Some(m.id)))
            .map(|m| m.path.as_path())
            .collect();
        let mut at: HashMap<ModelId, usize> = HashMap::new();
        let mut kept: HashMap<usize, usize> = HashMap::new();
        let before = std::mem::take(&mut file.models);
        for (i, (mut saved, id)) in before.into_iter().zip(was_places).enumerate() {
            match id {
                None if was.is_some_and(|w| w.dropped.contains(&i)) => {}
                None => {
                    if let Some(k) = added.iter().position(|p| same_name(&saved.path, p)) {
                        added.swap_remove(k);
                        continue;
                    }
                    saved.path = moved_path(&saved.path, was_dir, dir);
                    kept.insert(i, file.models.len());
                    file.models.push(saved);
                }
                Some(id) => {
                    if let Some(m) = save(*id) {
                        at.insert(*id, file.models.len());
                        file.models.push(m);
                    }
                }
            }
        }
        for m in &now.scene.models {
            if let Entry::Vacant(e) = at.entry(m.id)
                && let Some(m) = save(m.id)
            {
                e.insert(file.models.len());
                file.models.push(m);
            }
        }

        let place = |i: usize| match was_places.get(i)? {
            Some(id) => at.get(id).copied(),
            None => kept.get(&i).copied(),
        };
        let lost = |i: usize| kept.contains_key(&i);
        file.compare = match (now.compare, file.compare) {
            (Some(c), _) => at.get(&c.old).zip(at.get(&c.new)).map(|(&old, &new)| {
                let ignored = now.ignored.iter().cloned().collect();
                SessionCompare {
                    old,
                    new,
                    opened: c.opened == Some(c.old),
                    tolerance_mm: now.tolerance_mm,
                    ignored,
                }
            }),
            // One of the two could not be opened.
            (None, Some(c)) if lost(c.old) || lost(c.new) => {
                (place(c.old).zip(place(c.new))).map(|(old, new)| SessionCompare { old, new, ..c })
            }
            _ => None,
        };

        let mut lost_ids = was.map_or_else(Vec::new, |w| w.lost_ids.clone());
        lost_ids.retain(|l| !now.ids.iter().any(|p| same_name(&l.path, p)));
        for l in &mut lost_ids {
            l.path = moved_path(&l.path, was_dir, dir);
        }
        file.ids_files = (now.ids.iter().map(|p| session::save_path(p, dir)))
            .chain(lost_ids.iter().cloned())
            .collect();

        file.selection_sets = save_sets(now, file.selection_sets, !kept.is_empty());
        file.align_mode = now.scene.align_mode;
        file.viewpoints = now.views.to_vec();
        file.rules = now.rules.to_vec();
        file.clash_tests = now.tests.to_vec();
        file.clash_records = now.clashes.to_vec();
        file.clash_round = now.clash_round;
        file.history = now.history.clone();
        file.issues = now.issues.to_vec();
        if let Some(s) = &now.screen {
            file.color_mode = s.colors.clone();
            file.units = clareza_model::display::choices();
            file.report = s.report.clone();
            file.table = s.table.clone();
            file.current_view = Some(session::capture(
                t!("session-current-view").into(),
                now.scene,
                s.view,
                s.camera,
                s.section,
            ));
        }
        session::write(&path, &file)?;
        file.disk = Stamp::of(&path);

        let mut places = vec![None; file.models.len()];
        for (id, i) in at {
            places[i] = Some(id);
        }
        Ok(Self::new(path, file, places, lost_ids))
    }
}

/// The sets as they go in the file. The elements of a model that could not be
/// opened are only in what was `saved`; `lost`: there is such a model.
fn save_sets(now: &Contents<'_>, saved: Vec<SavedSet>, lost: bool) -> Vec<SavedSet> {
    let guids = GuidIndex::new(now.scene);
    let mut saved: Vec<(SelectionSet, SavedSet)> = (saved.into_iter())
        .map(|s| (session::load_set(now.scene, &guids, &s), s))
        .collect();
    let mut out = Vec::new();
    for set in now.sets {
        // Unchanged, or only with another name.
        let same = |(s, _): &(SelectionSet, SavedSet)| s.elements == set.elements;
        let at = (saved.iter().position(|s| same(s) && s.0.name == set.name))
            .or_else(|| saved.iter().position(same));
        out.push(match at {
            Some(i) => SavedSet {
                name: set.name.clone(),
                elements: saved.remove(i).1.elements,
            },
            None => session::save_set(now.scene, set),
        });
    }
    // With nothing to show, whoever opened it may have left them out.
    let hidden =
        |(s, f): &(SelectionSet, SavedSet)| s.elements.is_empty() && !f.elements.is_empty();
    out.extend(saved.into_iter().filter(|s| lost && hidden(s)).map(|s| s.1));
    out
}
