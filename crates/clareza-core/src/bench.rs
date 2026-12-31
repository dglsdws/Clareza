//! Where the actions are performed: a project that is open, in the window or
//! without one.
//!
//! [`Bench::act`] is the single entry point. Whoever has the project lends its
//! [`Parts`] and says what is different there: the window animates, asks and
//! has panels to refresh; [`crate::project::Project`] just does it. Everything
//! else is the same for all of them and is written only once, here.

use clareza_i18n::t;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

use clareza_bcf::{Base, Version, Written};
use clareza_clash::{ClashKind, ClashStatus, DUPLICATES_TOLERANCE_M};
use serde_json::{Value, json};

use crate::actions::edit::arranged;
use crate::actions::loaded::{named_ids, named_models, split_lost};
use crate::actions::{
    Action, Board, Change, Desk, Edit, Export, Exported, Field, FileAction, Level, Loaded,
    ModelChange, ModelEdit, NewIssue, Outcome, Page, Pairing, Place, Query, Reply, ReportAsk,
    Revision, ScriptRun, Search, Summary, Target, ViewHistory, list_folder, named_columns, shown,
    single_model, with_missing,
};
use crate::clashes::focus_box;
use crate::clean::Asked;
use crate::colorize::ColorMode;
use crate::draft::{Draft, Picture, Screen};
use crate::duplicates;
use crate::issues::{self, Imported, Issue};
use crate::locate::same_file;
use crate::measure::MeasureState;
use crate::model_edits::{ModelEdits, ModelOps, Trial, editable};
use crate::position;
use crate::project::{Project, file_name};
use crate::revision::changes_sheet;
use crate::rules::{self, RuleGroup};
use crate::scene::{ElemKey, LoadedModel, ManualAdjust, ModelId, Scene, bounds_of};
use crate::session::{self, Restored, Viewpoint};
use crate::table::{sheet, write_csv, write_xlsx};
use crate::tools::script_actions;
use crate::undo::{self, Arrangement, Data, History, Moved, Touched, quoted};
use crate::verify::Verification;
use crate::work::{By, ModelWork, Work};

/// What the actions read and change. All of it is lent together.
pub struct Parts<'a> {
    pub desk: Desk<'a>,
    pub data: Data<'a>,
    pub history: &'a mut History,
    pub models: &'a mut ModelEdits,
    /// "Back to previous view".
    pub previous: &'a mut ViewHistory,
    /// The script that is running.
    pub work: &'a mut Work,
}

/// How the view was before a change.
pub struct Seen {
    pub colors: ColorMode,
    pub primary: Option<ElemKey>,
}

/// A change to the models already made in memory.
pub struct Made {
    pub title: String,
    /// Text of the step.
    pub label: String,
    pub models: Vec<ModelId>,
    /// The models as they were.
    pub trial: Trial,
    pub summary: Summary,
}

/// Performs the actions of a call and gathers what to answer.
pub fn answers(
    actions: Vec<Action>,
    mut act: impl FnMut(Action) -> Outcome,
) -> Result<Value, String> {
    let mut out = Value::Null;
    for action in actions {
        match act(action)? {
            r if !r.data.is_null() => out = r.data,
            r if !out.is_object() => out = r.text.into(),
            _ => {}
        }
    }
    Ok(out)
}

/// What was missing from a saved view.
pub fn view_note(title: &str, r: &Restored) -> Option<String> {
    (r.missing > 0).then(|| t!("session-view-missing", view = title, count = r.missing))
}

/// The same, in the view of an issue. Only the elements it points out: other
/// programs also list everything that was visible, even what does not go into
/// the IFC.
pub fn issue_note(r: &Restored) -> Option<String> {
    if r.missing_selected > 0 {
        Some(t!("issue-missing-elements", n = r.missing_selected))
    } else if r.reframed {
        Some(t!("issue-reframed").into())
    } else {
        None
    }
}

/// What came of reading a file of rules.
pub fn rules_read(added: usize, total: usize, path: &Path) -> String {
    let file = path.file_name().unwrap_or_default().to_string_lossy();
    t!("act-rules-read", added = added, total = total, file = file)
}

/// And of reading BCF files.
pub fn issues_read(r: &Imported) -> Vec<String> {
    let mut said = vec![t!(
        "act-issues-read",
        added = r.added,
        updated = r.updated,
        same = r.unchanged
    )];
    if !r.conflicts.is_empty() {
        said.push(t!("act-issues-conflict", n = r.conflicts.len()));
    }
    said
}

/// For what only the window does.
fn window_only() -> Outcome {
    Err(t!("act-window-only").into())
}

/// Spreadsheet by the extension of the file.
fn is_csv(path: &Path) -> bool {
    (path.extension()).is_some_and(|e| e.eq_ignore_ascii_case("csv"))
}

impl Parts<'_> {
    fn select_and_frame(&mut self, key: ElemKey, items: &[usize]) {
        let d = &mut self.desk;
        crate::actions::show_models(d.scene, d.view, items);
        d.view.reveal(&d.scene.geometry, items);
        d.view.select(Some(key), items.iter().copied());
        if let Some((lo, hi)) = bounds_of(&d.scene.geometry, items.iter().copied()) {
            d.camera.fit(lo, hi);
        }
    }

    fn show_clash(&mut self, id: u32, isolate: bool) {
        let Some(rec) = self.data.clashes.iter().find(|r| r.id == id) else {
            return;
        };
        let d = &mut self.desk;
        let n = d.scene.geometry.elements.len();
        let mut pair: Vec<usize> = (rec.elem_a.into_iter().chain(rec.elem_b))
            .filter(|&i| i < n)
            .collect();
        pair.dedup();
        crate::actions::show_models(d.scene, d.view, &pair);
        d.view.reveal(&d.scene.geometry, &pair);
        let primary = pair.first().and_then(|&i| d.scene.key_of(i));
        d.view.select(primary, pair.iter().copied());
        if isolate {
            d.view.focus_indices(pair.iter().copied());
        } else {
            d.view.leave_focus();
        }
        let (lo, hi) = focus_box(d.scene, rec, &pair);
        d.camera.fit(lo, hi);
        *d.colors = ColorMode::ByClash;
    }

    fn restore(&mut self, v: &Viewpoint) -> Restored {
        let d = &mut self.desk;
        *d.measure = MeasureState::default();
        session::restore(v, d.scene, d.view, d.camera, d.section)
    }
}

pub trait Bench {
    // ------------------------------------------------- what each one has

    fn project(&self) -> &Project;
    fn project_mut(&mut self) -> &mut Project;

    fn parts(&mut self) -> Parts<'_> {
        self.project_mut().parts()
    }

    /// Who asked for the action being done.
    fn by(&self) -> By {
        self.project().by
    }

    /// Changes who is asking and returns who was.
    fn set_by(&mut self, by: By) -> By {
        std::mem::replace(&mut self.project_mut().by, by)
    }

    /// The previous revision and the new one being compared.
    fn pair(&self) -> Option<[ModelId; 2]> {
        self.project().compare.map(|c| [c.old, c.new])
    }

    /// Who signs the issues and comments they ask for.
    fn author(&self) -> String;

    fn answer(&mut self, query: &Query) -> Outcome;
    /// The last results still valid, saying what was not done.
    fn results(&mut self) -> Verification;
    /// "Check all". It may take a while: the reply may come before the end.
    fn check(&mut self) -> Outcome;
    /// The revision comparison, or why there is none.
    fn revision(&mut self) -> Result<Revision<'_>, String>;
    /// Scene the clash results correspond to, if they are still valid.
    fn clash_scene(&self) -> Option<u64>;

    /// A change to the models that did not come from a script.
    fn change_models(&mut self, edit: ModelEdit) -> Outcome;
    /// Makes, in memory, changes of a script that is still running.
    fn try_out(&mut self, ops: ModelOps) -> Result<(), String>;
    /// The script finished: what [`Self::try_out`] did stays, or goes to
    /// review. False: nothing changed.
    fn end_trial(&mut self, work: ModelWork) -> bool;
    /// It did not finish: the models go back to what they were. False: it had
    /// not changed anything.
    fn drop_trial(&mut self) -> bool;

    fn open_files(
        &mut self,
        paths: Vec<PathBuf>,
        replace: bool,
        previous_of: Option<String>,
    ) -> Outcome;
    fn write_report(&mut self, path: PathBuf, ask: ReportAsk) -> Outcome;
    /// Hard clash of the suggested tests.
    fn hard(&self) -> ClashKind;
    fn compare(&mut self, old: ModelId, new: ModelId);
    /// What only the comparison opened is closed.
    fn end_comparing(&mut self);
    /// Saves the session in this file, which becomes the open one.
    fn write_session(&mut self, path: PathBuf) -> Result<(), String>;
    /// What was not saved, in words.
    fn unsaved(&self) -> Vec<&'static str>;

    fn close_ids(&mut self, at: usize);
    fn close_model(&mut self, id: ModelId);
    /// Reads the files again. The reply may come before the end.
    fn reload(&mut self, models: Vec<ModelId>) -> Outcome;
    /// Discipline, alignment or position adjustment changed.
    fn models_arranged(&mut self, moved: Moved);
    fn write_cleaned(&mut self, path: PathBuf, asked: Asked) -> Outcome;

    // -------------------------------------------- what only the window has

    /// Image of the 3D view.
    fn capture(&mut self, _width: u32) -> Outcome {
        window_only()
    }

    fn save_models(&mut self, _names: Option<Vec<String>>) -> Outcome {
        window_only()
    }

    fn run_code(&mut self, _run: ScriptRun) -> Outcome {
        window_only()
    }

    fn code_result(&mut self) -> Outcome {
        window_only()
    }

    /// Makes a view change in another way. `None`: in the usual one.
    fn look(&mut self, _change: &Change) -> Option<Reply> {
        None
    }

    /// Width / height of the 3D area.
    fn aspect(&self) -> f64 {
        crate::draft::ASPECT
    }

    /// PNG of the current view, for its thumbnail.
    fn thumbnail(&mut self) -> Option<Vec<u8>> {
        None
    }

    /// Images to draw for the views of issues.
    fn add_pictures(&mut self, _pictures: Vec<Picture>) {}

    /// Draws the ones still missing, before writing a file with them.
    fn draw_pictures(&mut self) {}

    // --------------------------------------------- what may be in the way

    fn may_edit(&self, _edit: &Edit) -> Result<(), String> {
        Ok(())
    }

    fn may_export(&self, _what: &Exported) -> Result<(), String> {
        Ok(())
    }

    fn may_change_models(&self, _ops: &ModelOps) -> Result<(), String> {
        Ok(())
    }

    fn may_undo(&mut self) -> Result<(), String> {
        Ok(())
    }

    fn may_change_loaded(&self) -> Result<(), String> {
        Ok(())
    }

    /// Whether the changes a script asks for can wait to be made.
    fn may_queue(&self) -> Result<(), String> {
        Ok(())
    }

    // -------------------------------------- what is left to do afterwards

    fn view_changed(&mut self, _change: &Change, _was: &Seen) {}
    fn before_going_back(&mut self) {}
    fn went_back(&mut self) {}
    fn before_step(&mut self) {}
    /// A step was made, undone or redone. The IFC data comes afterwards
    /// ([`Self::models_changed`]).
    fn stepped(&mut self, _touched: &Touched) {}
    /// Undone (or redone) up to the end.
    fn walked(&mut self, _label: &str, _forward: bool) {}
    fn walk_failed(&mut self, _why: String) {}
    fn models_changed(&mut self) {}
    /// Elements left the scene or came back: the global indices are others.
    fn elements_moved(&mut self) {}
    fn issues_changed(&mut self) {}
    fn rules_changed(&mut self) {}
    /// This saved view is the one on screen.
    fn view_kept(&mut self, _guid: &str) {}
    /// A step asked for by the AI, not by a script.
    fn kept_by_ai(&mut self, _step: u64) {}
    /// A script finished, with this step.
    fn kept_by_script(&mut self, _by: By, _step: Option<u64>) {}

    // --------------------------------------------------------------- act

    /// Performs an action and says what happened.
    fn act(&mut self, action: Action) -> Outcome {
        debug_assert!(!action.is_recorded() || action.level() == Level::View);
        let mut p = self.parts();
        // Without a model there is no view to go back to.
        let before = (action.is_recorded() && !p.desk.scene.is_empty())
            .then(|| p.previous.begin(&p.desk))
            .flatten();
        let out = match action {
            Action::Ask(q) => self.answer(&q),
            Action::View(c) => self.change_view(c),
            Action::Go(p) => self.go(&p),
            Action::Capture(width) => self.capture(width),
            Action::Back => self.step_view(false),
            Action::Forward => self.step_view(true),
            Action::Check => self.check(),
            Action::CreateIssue(n) => self.create_issue(*n),
            Action::Edit(e) => self.edit_project(*e),
            Action::Undo => self.undo_asked(),
            Action::File(f) => self.use_files(*f),
            Action::Loaded(l) => self.change_loaded(*l),
            Action::Model(e) => self.change_models(*e),
            Action::Script(run) => self.run_code(*run),
            Action::ScriptResult(_) => self.code_result(),
            Action::Save(names) => self.save_models(names),
        };
        p = self.parts();
        p.previous.end(before, out.is_ok());
        out
    }

    /// Replaces "the ones with problems" with the elements.
    fn resolve(&mut self, target: &mut Target) -> Result<(), String> {
        if let Target::Problems(section) = *target {
            *target = Target::Items(self.results().problem_elements(section)?);
        }
        Ok(())
    }

    // -------------------------------------------------------------- view

    fn change_view(&mut self, mut change: Change) -> Outcome {
        if let Some(t) = change.target_mut() {
            self.resolve(t)?;
        }
        let desk = self.parts().desk;
        let was = Seen {
            colors: desk.colors.clone(),
            primary: desk.view.primary,
        };
        let reply = match self.look(&change) {
            Some(reply) => reply,
            None => self.parts().desk.apply(&change)?,
        };
        self.view_changed(&change, &was);
        Ok(reply)
    }

    fn step_view(&mut self, forward: bool) -> Outcome {
        self.before_going_back();
        let mut p = self.parts();
        let done = if forward {
            p.previous.forward(&mut p.desk)
        } else {
            p.previous.back(&mut p.desk)
        };
        if !done {
            return Err(if forward {
                t!("act-no-next").into()
            } else {
                t!("act-no-previous-view").into()
            });
        }
        // Saved while walking through the model: returns to the same place, but
        // with the regular camera.
        if std::mem::take(&mut p.desk.camera.first_person) {
            p.desk.camera.reset_fov();
        }
        self.went_back();
        Ok(Reply::text(if forward {
            t!("act-next")
        } else {
            t!("act-previous")
        }))
    }

    /// Saves the current view for "back to previous view".
    fn remember_view(&mut self) {
        let p = self.parts();
        if !p.desk.scene.is_empty() {
            let before = p.previous.begin(&p.desk);
            p.previous.end(before, true);
        }
    }

    fn go(&mut self, place: &Place) -> Outcome {
        let mut text = self.find_place(place)?;
        let note = self.show_place(place);
        if matches!(place, Place::View(_) | Place::Issue { .. })
            && let Some(e) = note
        {
            text = t!("act-restored-but", e = e);
        }
        Ok(Reply::text(text))
    }

    /// What it is, in a sentence, if it exists.
    fn find_place(&mut self, place: &Place) -> Result<String, String> {
        if let Place::Change(i) = place {
            let label = self.revision().ok().and_then(|r| r.label(*i));
            return label.ok_or_else(|| t!("act-no-change-listed", i = i));
        }
        let p = self.parts();
        match place {
            Place::Element(key) => {
                let info = (p.desk.scene.element_info(*key)).ok_or(t!("act-element-gone"))?;
                Ok(format!("{} {}", info.class, info.name.unwrap_or_default()))
            }
            Place::Clash { id, .. } => (p.data.clashes.iter())
                .find(|r| r.id == *id)
                .map(|r| format!("{} × {}: {}.", r.label_a, r.label_b, r.metric_label()))
                .ok_or_else(|| t!("act-no-clash", id = id)),
            Place::Change(i) => Err(t!("act-no-change-listed", i = i)),
            Place::View(guid) => (p.data.views.iter().any(|v| v.guid == *guid))
                .then(|| t!("act-restored").into())
                .ok_or(t!("act-view-gone").into()),
            Place::Issue { guid, view } => {
                let issue = (p.data.issues.iter().find(|i| i.topic.guid == *guid))
                    .ok_or(t!("act-issue-gone"))?;
                if *view >= issue.topic.viewpoints.len() {
                    return Err(t!("act-issue-no-view").into());
                }
                if p.desk.scene.is_empty() {
                    return Err(t!("no-model-open").into());
                }
                Ok(t!("act-restored").into())
            }
        }
    }

    /// Shows a place that exists. Returns what was missing from a saved view.
    fn show_place(&mut self, place: &Place) -> Option<String> {
        let changed = match place {
            Place::Change(i) => self.revision().ok().and_then(|r| r.elements(*i)),
            Place::Element(key) => Some(vec![*key]),
            _ => None,
        };
        let mut p = self.parts();
        match place {
            Place::Element(_) | Place::Change(_) => {
                let keys = changed?;
                let items = p.desk.scene.globals_of(&keys);
                p.select_and_frame(*keys.first()?, &items);
                None
            }
            Place::Clash { id, isolate } => {
                p.show_clash(*id, *isolate);
                None
            }
            Place::View(guid) => {
                let v = p.data.views.iter().find(|v| v.guid == *guid)?.clone();
                view_note(&v.title, &p.restore(&v))
            }
            Place::Issue { guid, view } => {
                let issue = p.data.issues.iter().find(|i| i.topic.guid == *guid)?;
                let v = issue.topic.viewpoints.get(*view)?.clone();
                let r = p.restore(&v);
                let items: Vec<usize> = p.desk.view.selected.iter().copied().collect();
                crate::actions::show_models(p.desk.scene, p.desk.view, &items);
                issue_note(&r)
            }
        }
    }

    // ----------------------------------------------------------- history

    /// Moves through the history (or makes a new step), except the IFC data.
    fn step(
        &mut self,
        step: impl FnOnce(&mut History, &mut Data<'_>) -> Option<Touched>,
    ) -> Option<Touched> {
        self.before_step();
        let mut p = self.parts();
        let touched = step(p.history, &mut p.data)?;
        let arranged = touched.arranged.iter().map(|a| a.apply(p.desk.scene));
        if let Some(moved) = arranged.max() {
            self.models_arranged(moved);
        }
        self.stepped(&touched);
        Some(touched)
    }

    /// Alignment, disciplines or adjustments chosen on the screen.
    fn arrange(&mut self, wanted: Arrangement) {
        let (label, changes) = arranged(self.parts().desk.scene, wanted);
        self.step(|h, d| h.run(label, changes, d).map(|(_, touched)| touched));
    }

    /// Undoes or redoes, with the IFC data. `None`: nothing changed; if that is
    /// because a model failed, the rest of the step has also gone back.
    fn walk(
        &mut self,
        step: impl FnOnce(&mut History, &mut Data<'_>) -> Option<Touched>,
        forward: bool,
    ) -> Option<String> {
        let touched = self.step(step)?;
        if !touched.ifc.is_empty() {
            let p = self.parts();
            if let Err(e) = p.models.step(p.desk.scene, &touched.ifc, forward) {
                self.step(|h, d| if forward { h.undo(d) } else { h.redo(d) });
                self.walk_failed(e);
                return None;
            }
            self.models_edited();
        }
        self.walked(&touched.label, forward);
        Some(touched.label)
    }

    /// Undoes only the last step; returns its text, if it had an effect.
    fn undo_last(&mut self) -> Option<String> {
        self.walk(|h, d| h.undo_last(d), false)
    }

    /// Undoes the last change of whoever is asking.
    fn undo_asked(&mut self) -> Outcome {
        self.may_undo()?;
        let label = self.undo_last().ok_or(t!("act-undo-gone"))?;
        Ok(Reply::text(t!("act-undone", label = label)))
    }

    /// A step that the AI or a script added to the history.
    fn keep(&mut self, number: u64) {
        match self.by() {
            By::Ai => self.kept_by_ai(number),
            By::Script | By::AiScript | By::Extension => {
                let p = self.parts();
                p.work.keep(p.history, number);
            }
        }
    }

    // ----------------------------------------------------------- project

    /// The view on screen, as it goes into an issue.
    fn viewpoint(&mut self) -> Viewpoint {
        let aspect = self.aspect();
        let d = self.parts().desk;
        let on = Screen {
            scene: d.scene,
            view: d.view,
            camera: d.camera,
            section: d.section,
            aspect,
        };
        on.viewpoint()
    }

    /// The view on screen, with its thumbnail, as it goes into the saved ones.
    fn view_with_image(&mut self) -> Viewpoint {
        let d = self.parts().desk;
        let mut v = session::capture(String::new(), d.scene, d.view, d.camera, d.section);
        v.snapshot = self.thumbnail().map(|png| session::base64_encode(&png));
        v
    }

    /// Change to the project: one step in the history, like a button's.
    fn edit_project(&mut self, mut edit: Edit) -> Outcome {
        if let Some(t) = edit.target_mut() {
            self.resolve(t)?;
        }
        self.may_edit(&edit)?;
        let empty = self.parts().desk.scene.is_empty();
        let now = match &edit {
            e if !e.needs_view() || empty => None,
            Edit::View(_) => Some(self.view_with_image()),
            _ => Some(self.viewpoint()),
        };
        let seen = now.as_ref().map(|v| v.guid.clone());
        let (author, clash_scene, by) = (self.author(), self.clash_scene(), self.by());
        let (hard, comparing) = (self.hard(), self.pair().is_some());
        let Parts { desk, data, .. } = self.parts();
        let plan = edit.plan(&Board {
            scene: desk.scene,
            view: desk.view,
            issues: data.issues,
            groups: data.rules,
            tests: data.tests,
            clashes: data.clashes,
            round: *data.round,
            clash_scene,
            views: data.views,
            sets: data.sets,
            comparing,
            ignored: data.ignored,
            tolerance_mm: *data.tolerance_mm,
            hard,
            author: &author,
            now,
        })?;
        let label = plan.label + by.mark();
        let mut number = 0;
        self.step(|h, d| {
            let (n, touched) = h.run(label, plan.changes, d)?;
            number = n;
            Some(touched)
        })
        .ok_or(t!("act-nothing-changed"))?;
        self.keep(number);
        match (&edit, seen) {
            (Edit::Issue { guid, .. }, Some(view)) => {
                self.add_pictures(vec![Picture::of_screen(guid, &view)]);
            }
            // Replaced by the view on screen, it keeps the GUID it had.
            (Edit::View(v), Some(new)) => self.view_kept(v.id.as_ref().unwrap_or(&new)),
            _ => {}
        }
        Ok(plan.reply)
    }

    /// Issue requested by the AI or a script: the same one the buttons create.
    fn create_issue(&mut self, mut n: NewIssue) -> Outcome {
        /// Issues quoted in the response.
        const SHOWN: usize = 50;
        if let Some(t) = &mut n.target {
            self.resolve(t)?;
        }
        let Parts { desk, data, .. } = self.parts();
        let (d, missing) = Draft::requested(desk.scene, desk.view, data.clashes, n)?;
        let elements = d.items.iter().map(|i| i.elements.len()).sum();
        let (author, mark) = (self.author(), self.by().mark());
        let (step, created) = self.add_issues(d, author, mark);
        self.keep(step);
        self.parts().work.charge(elements);
        let shown: Vec<_> = (created.iter().take(SHOWN))
            .map(|(guid, title)| json!({ "guid": guid, "title": title }))
            .collect();
        let mut data = json!({ "issues": shown });
        if created.len() > SHOWN {
            data["issues_total"] = json!(created.len());
        }
        let text = match created.as_slice() {
            [(_, title)] => t!("issue-created", title = quoted(title)),
            many => t!("issue-created-many", n = many.len()),
        };
        Ok(with_missing(Reply::new(text, data), &missing))
    }

    /// Creates and records a step, with `mark` at the end of its text. Returns
    /// the step number and the GUID and title of each issue.
    fn add_issues(&mut self, d: Draft, author: String, mark: &str) -> (u64, Vec<(String, String)>) {
        let aspect = self.aspect();
        let Parts {
            desk,
            data,
            history,
            ..
        } = self.parts();
        let on = Screen {
            scene: desk.scene,
            view: desk.view,
            camera: desk.camera,
            section: desk.section,
            aspect,
        };
        let (created, pictures) = d.create(&on, author);
        let label = match created.as_slice() {
            [one] => t!("issue-create-step", title = quoted(&one.topic.title)),
            many => t!("issue-create-many", count = many.len()),
        };
        let changes = (created.iter())
            .map(|i| undo::Change::issue_added(&i.topic.guid))
            .collect();
        let step = history.record(label + mark, changes);
        let names = (created.iter())
            .map(|i| (i.topic.guid.clone(), i.topic.title.clone()))
            .collect();
        data.issues.extend(created);
        self.add_pictures(pictures);
        self.issues_changed();
        (step, names)
    }

    // ------------------------------------------------------------ files

    fn use_files(&mut self, action: FileAction) -> Outcome {
        match action {
            FileAction::List { folder, page } => list_folder(&folder, page),
            FileAction::Open {
                paths,
                replace,
                previous_of,
            } => self.open_files(paths, replace, previous_of),
            FileAction::Export(e) => self.export(e),
            FileAction::SaveSession(to) => {
                let own = self.project().session_path().map(Path::to_path_buf);
                let to = match (own, to) {
                    (Some(own), None) => own,
                    (Some(own), Some(to)) if same_file(&own, &to) => own,
                    (_, Some(to)) => {
                        Export::check_new(&to)?;
                        to
                    }
                    (None, None) => return Err(t!("act-session-where").into()),
                };
                self.write_session(to.clone())?;
                let mut text = t!("act-session-saved", path = shown(&to));
                let p = self.parts();
                if p.models.models().any(|id| p.models.is_dirty(id)) {
                    text = format!("{text} {}", t!("session-saved-with-edits"));
                }
                Ok(Reply::new(text, json!({ "path": to })))
            }
        }
    }

    /// Closes or reads again what is open. What was not saved is not lost.
    fn change_loaded(&mut self, what: Loaded) -> Outcome {
        self.may_change_loaded()?;
        let open: Vec<_> = (self.project().ids.iter())
            .map(|f| file_name(&f.path))
            .collect();
        let lost: Vec<String> = (self.project().left_out().into_iter())
            .map(str::to_owned)
            .collect();
        let p = self.parts();
        let scene = &*p.desk.scene;
        let changed = |ids: &[ModelId]| -> Vec<String> {
            (ids.iter().filter(|id| p.models.is_dirty(**id)))
                .filter_map(|id| scene.model(*id).map(|m| m.name.clone()))
                .collect()
        };
        match what {
            Loaded::Close { models, ids } => {
                let ((lost_models, models), (lost_ids, ids)) =
                    (split_lost(&lost, models), split_lost(&lost, ids));
                let lost = [lost_models, lost_ids].concat();
                let models = named_models(scene, &models)?;
                let ids = named_ids(&open, &ids)?;
                if models.is_empty() && ids.is_empty() && lost.is_empty() {
                    return Err(t!("act-which-files").into());
                }
                let changed = changed(&models);
                if !changed.is_empty() {
                    return Err(t!("act-close-changed", names = changed.join(", ")));
                }
                // With the last model go the views, the sets and the clashes.
                let last = !models.is_empty() && models.len() == scene.models.len();
                let unsaved = self.unsaved();
                if last && !unsaved.is_empty() {
                    return Err(t!("act-close-last", names = unsaved.join(", ")));
                }
                let n = models.len() + ids.len();
                let mut said = Vec::new();
                if !lost.is_empty() {
                    let names = lost.iter().map(|l| file_name(Path::new(l)));
                    let names = names.collect::<Vec<_>>().join(", ");
                    said.push(t!("act-files-dropped", names = names));
                }
                for path in &lost {
                    self.project_mut().drop_left_out(path);
                }
                for at in ids.into_iter().rev() {
                    self.close_ids(at);
                }
                for id in models {
                    self.close_model(id);
                }
                if n > 0 {
                    said.insert(0, t!("act-files-closed", n = n));
                }
                Ok(Reply::text(said.join(" ")))
            }
            Loaded::Reload(names) => {
                let models = match names.is_empty() {
                    true => scene.models.iter().map(|m| m.id).collect(),
                    false => named_models(scene, &names)?,
                };
                if models.is_empty() {
                    return Err(t!("no-model-open").into());
                }
                let changed = changed(&models);
                if !changed.is_empty() {
                    return Err(t!("act-close-changed", names = changed.join(", ")));
                }
                self.reload(models)
            }
            Loaded::Compare(Pairing::End) => {
                self.pair().ok_or(t!("compare-not-open"))?;
                self.end_comparing();
                Ok(Reply::text(t!("act-compare-ended")))
            }
            Loaded::Compare(pairing) => {
                let [old, new] = match pairing {
                    Pairing::Start { old, new } => [
                        single_model(scene, Some(&old))?.id,
                        single_model(scene, Some(&new))?.id,
                    ],
                    _ => {
                        let [old, new] = self.pair().ok_or(t!("compare-not-open"))?;
                        [new, old]
                    }
                };
                if old == new {
                    return Err(t!("act-same-file").into());
                }
                self.compare(old, new);
                let scene = &*self.parts().desk.scene;
                let name = |id| scene.model(id).map_or("", |m| &m.name);
                let text = t!("act-compared-with", old = name(old), new = name(new));
                Ok(Reply::text(text))
            }
        }
    }

    /// Takes a model out of the scene; the selection, the view and the sets of
    /// the others stay.
    fn take_out(&mut self, id: ModelId) -> bool {
        let p = self.parts();
        let Some(range) = p.desk.scene.remove(id) else {
            return false;
        };
        let view = p.desk.view;
        view.remove_range(range);
        if view.primary.is_some_and(|k| k.model == id) {
            view.primary = None;
        }
        for set in p.data.sets.iter_mut().chain(p.history.sets_mut()) {
            set.elements.retain(|k| k.model != id);
        }
        *p.desk.measure = MeasureState::default();
        p.models.forget(id);
        p.history.drop_model(id);
        true
    }

    /// Another reading of a model takes its place; selection, hidden and
    /// isolated continue for the elements that still exist.
    fn swap_in(&mut self, id: ModelId, loaded: LoadedModel) -> bool {
        let p = self.parts();
        let (scene, view) = (p.desk.scene, p.desk.view);
        let Some(old) = scene.model(id).map(|m| m.range.clone()) else {
            return false; // closed while being read
        };
        // Another export of the same project numbers the elements differently.
        let same = scene.correspondence(id, &loaded);
        let follow = |k: ElemKey| -> Option<ElemKey> {
            let id = *same.get(&k.id)?;
            Some(ElemKey { id, ..k })
        };
        let keys_in = |set: &HashSet<usize>, scene: &Scene| -> Vec<ElemKey> {
            (set.iter().filter(|i| old.contains(i)))
                .filter_map(|&i| follow(scene.key_of(i)?))
                .collect()
        };
        let selected = keys_in(&view.selected, scene);
        let hidden = keys_in(&view.hidden, scene);
        let isolated = view.isolated.as_ref().map(|iso| keys_in(iso, scene));

        // The changes that were not saved end here: an adjustment written among
        // them is not in the file, unless this one was made from what is open.
        if let Some(m) = scene.model(id) {
            let (mut adjust, pivot) = p.models.saved_adjustment(m);
            let there = position::landing_as_is(scene, &loaded.survey, &loaded.model);
            if position::is_there(there, position::landing(scene, m)) {
                adjust = ManualAdjust::default();
            }
            if let Some(m) = scene.model_mut(id) {
                (m.adjust, m.pivot) = (adjust, pivot);
            }
        }
        let Some((old, new)) = scene.replace(id, loaded) else {
            return false;
        };
        view.remove_range(old.clone());
        view.insert_range(old.start, new.len());
        view.selected.extend(scene.globals_of(&selected));
        view.hidden.extend(scene.globals_of(&hidden));
        if let Some(keys) = isolated {
            let back = scene.globals_of(&keys);
            // With no isolated element surviving, an empty isolation would hide
            // the whole scene: in that case the isolation simply ends.
            if !back.is_empty() {
                view.isolated.get_or_insert_default().extend(back);
            }
        }
        if let Some(k) = view.primary.filter(|k| k.model == id) {
            view.primary = follow(k);
        }
        for set in p.data.sets.iter_mut().chain(p.history.sets_mut()) {
            set.elements = (set.elements.iter())
                .filter_map(|&k| if k.model == id { follow(k) } else { Some(k) })
                .collect();
        }
        p.desk.measure.pending_element = None;
        p.models.forget(id);
        p.history.forget_model(id);
        true
    }

    /// Merges the issues of BCF files into the project's, in one step, with
    /// `mark` at the end of its text.
    fn import_issues(&mut self, paths: &[PathBuf], mark: &str) -> (Imported, u64) {
        let mut out = Imported::default();
        let Parts { data, history, .. } = self.parts();
        let before = data.issues.clone();
        for p in paths {
            let name = p.file_name().unwrap_or_default().to_string_lossy();
            let read = std::fs::File::open(p)
                .map_err(clareza_bcf::BcfError::from)
                .and_then(|f| clareza_bcf::read(std::io::BufReader::new(f)));
            match read {
                Ok(f) => {
                    (out.warnings).extend(f.warnings.iter().map(|w| format!("{name}: {w}")));
                    issues::import(data.issues, f.topics, &mut out);
                    out.files.push(name.into_owned());
                }
                Err(e) => out.warnings.push(format!("{name}: {e}")),
            }
        }
        let changes = undo::Change::issues(&before, data.issues);
        let label = t!(
            "issue-step-import",
            files = out.files.join(", "),
            mark = mark
        );
        let step = history.record(label, changes);
        if out.added + out.updated > 0 {
            self.issues_changed();
        }
        (out, step)
    }

    /// How many groups came in, how many the file has and the history step,
    /// which carries `mark` at the end of its text.
    fn import_rules(
        &mut self,
        path: &Path,
        mark: &str,
    ) -> Result<(usize, usize, Option<u64>), String> {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let new = rules::read(path).map_err(|e| format!("{name}: {e}"))?;
        let total = new.len();
        let list = self.parts().data.rules;
        let before = list.clone();
        let added = rules::merge(list, new);
        let step = (added > 0)
            .then(|| self.record_rules(t!("rules-step-import", name = name, mark = mark), before));
        Ok((added, total, step))
    }

    /// The rules were changed; `before` is how they were.
    fn record_rules(&mut self, label: String, before: Vec<RuleGroup>) -> u64 {
        let changes = vec![undo::Change::Rules(before)];
        let step = self.parts().history.record(label, changes);
        self.rules_changed();
        step
    }

    /// Writes issues to a BCF and notes what the file took, to merge the
    /// replies later.
    fn write_issues(
        &mut self,
        path: &Path,
        chosen: &[usize],
        version: Version,
    ) -> Result<Written, String> {
        // Images still missing go into the file.
        self.draw_pictures();
        let Parts { data, history, .. } = self.parts();
        let done = issues::write_bcf(path, data.issues, chosen, version)?;
        let mut bases = std::collections::HashMap::new();
        for &k in chosen {
            let i: &mut Issue = &mut data.issues[k];
            let base = Base::synced(&i.topic);
            bases.insert(i.topic.guid.clone(), base.clone());
            i.base = Some(base);
        }
        // Undoing an edit does not undo what the file already took.
        for i in history.issues_mut() {
            if let Some(base) = bases.get(&i.topic.guid) {
                i.base = Some(base.clone());
            }
        }
        self.issues_changed();
        Ok(done)
    }

    /// Writes all changes between the revisions; returns how many there are.
    fn write_changes(&mut self, path: &Path) -> Result<usize, String> {
        let ignored = self.parts().data.ignored.clone();
        let r = self.revision()?;
        let all: Vec<usize> = (0..r.diff.changes.len()).collect();
        let sheet = changes_sheet(r.diff, &all, &ignored);
        let write = if is_csv(path) { write_csv } else { write_xlsx };
        write(path, &sheet).map_err(|e| t!("write-failed", e = e))?;
        Ok(all.len())
    }

    /// Writes a new file; an existing one is never replaced.
    fn export(&mut self, e: Export) -> Outcome {
        self.may_export(&e.what)?;
        Export::check_new(&e.path)?;
        self.write_export(e)
    }

    /// Writes the file, also over one that exists: whoever calls it knows that
    /// the path was chosen by a person.
    fn write_export(&mut self, e: Export) -> Outcome {
        let Export { path, what } = e;
        let failed = |e: String| t!("act-write-failed", e = e);
        let mut missing = Vec::new();
        let text = match what {
            Exported::Report(ask) => {
                if self.parts().desk.scene.is_empty() {
                    return Err(t!("no-model-open").into());
                }
                return self.write_report(path, ask);
            }
            Exported::Issues { guids, v3 } => {
                let list = self.parts().data.issues;
                let rows: Vec<usize> = match guids {
                    None => (0..list.len()).collect(),
                    Some(guids) => (guids.into_iter())
                        .filter_map(|g| {
                            let at = list.iter().position(|i| i.topic.guid == g);
                            if at.is_none() {
                                missing.push(g);
                            }
                            at
                        })
                        .collect(),
                };
                if rows.is_empty() {
                    return Err(t!("act-no-issues").into());
                }
                let version = if v3 { Version::V3_0 } else { Version::V2_1 };
                let done = self.write_issues(&path, &rows, version).map_err(failed)?;
                t!("act-wrote-issues", n = done.topics, views = done.viewpoints)
            }
            Exported::Elements {
                mut target,
                columns,
            } => {
                if let Some(t) = &mut target {
                    self.resolve(t)?;
                }
                let own = self.project().table.columns.clone();
                let d = self.parts().desk;
                let rows = match target {
                    None => Search::default().find(d.scene)?,
                    Some(t) => {
                        let found = t.find(d.scene, d.view)?;
                        missing = found.missing;
                        found.items
                    }
                };
                if rows.is_empty() {
                    return Err(t!("act-no-elements").into());
                }
                let columns = match columns.is_empty() {
                    true => own,
                    false => named_columns(d.scene, &columns)?,
                };
                let model = |i| d.scene.model_at(i).map_or("", |m| m.name.as_str());
                let data = sheet(&d.scene.index, &columns, &rows, model);
                let write = if is_csv(&path) { write_csv } else { write_xlsx };
                write(&path, &data).map_err(failed)?;
                t!("element-count", total = rows.len())
            }
            Exported::Cleaned(asked) => return self.write_cleaned(path, *asked),
            Exported::Changes => {
                let n = self.write_changes(&path)?;
                t!("act-wrote-changes", n = n)
            }
            Exported::Rules(group) => {
                let all = &*self.parts().data.rules;
                let groups = match &group {
                    None => &all[..],
                    Some(name) => {
                        let at = (all.iter().position(|g| g.name == *name))
                            .ok_or_else(|| t!("act-no-group-named", name = name))?;
                        std::slice::from_ref(&all[at])
                    }
                };
                if groups.is_empty() {
                    return Err(t!("act-no-rules").into());
                }
                rules::write(&path, groups).map_err(failed)?;
                t!("act-wrote-rules", n = groups.len())
            }
        };
        let reply = Reply::new(
            t!("act-written", path = shown(&path), text = text),
            json!({ "path": path }),
        );
        Ok(with_missing(reply, &missing))
    }

    // ----------------------------------------------------------- models

    /// Changes the models, all or none; returns the ones that changed. The
    /// caller records it in the history.
    fn edit_models(&mut self, label: &str, ops: ModelOps) -> Result<Vec<ModelId>, String> {
        let ops = editable(self.parts().desk.scene, ops);
        if ops.is_empty() {
            return Ok(Vec::new());
        }
        self.may_change_models(&ops)?;
        let p = self.parts();
        let touched = p.models.edit(p.desk.scene, label, ops)?;
        self.models_edited();
        Ok(touched)
    }

    /// Some elements may have left the scene, or come back.
    fn models_edited(&mut self) {
        let p = self.parts();
        if let Some(moves) = p.desk.scene.take_moves() {
            p.desk.view.follow(&moves, p.desk.scene);
            p.desk.measure.pending_element = None;
            self.elements_moved();
        }
        self.models_changed();
    }

    /// Records in the history a change to the models that is already in memory,
    /// with what pointed to the elements that left.
    fn record_models(&mut self, label: String, models: Vec<ModelId>) -> u64 {
        let author = self.author();
        let mut p = self.parts();
        let followed = duplicates::follow(p.desk.scene, p.models, &models, &mut p.data, &author);
        let any = !followed.is_empty();
        let changes = std::iter::once(undo::Change::Ifc(models)).chain(followed);
        let number = p.history.record(label, changes.collect());
        if any {
            self.issues_changed();
        }
        number
    }

    /// The pairs of a change that removes copies, in the scene as it is. What
    /// the person approved is there on purpose, and only goes if asked for.
    fn resolve_change(&mut self, c: &mut ModelChange) -> Result<(), String> {
        self.resolve(&mut c.target)?;
        let Field::RemoveDuplicates { elements, pairs } = &mut c.field else {
            return Ok(());
        };
        let model = match &c.target {
            Target::Refs(refs) => refs.first().and_then(|r| r.model.as_deref()),
            _ => None,
        };
        let p = self.parts();
        let tolerance = (p.data.tests.iter()).find_map(|t| match t.kind {
            ClashKind::Duplicate { tolerance_m } => Some(tolerance_m),
            _ => None,
        });
        let scene = &*p.desk.scene;
        let mut found = duplicates::find(scene, tolerance.unwrap_or(DUPLICATES_TOLERANCE_M));
        if elements.is_empty() {
            let approved: HashSet<[Option<usize>; 2]> = (p.data.clashes.iter())
                .filter(|r| r.status == ClashStatus::Approved)
                .flat_map(|r| [[r.elem_a, r.elem_b], [r.elem_b, r.elem_a]])
                .collect();
            let at = |k| scene.global_of(k);
            found.retain(|&(a, b)| !approved.contains(&[at(a), at(b)]));
        }
        *pairs = duplicates::asked(scene, &found, elements, model)?;
        Ok(())
    }

    /// Makes the change in memory, outside the history. Without [`Made`],
    /// nothing changed.
    fn make_change(&mut self, mut edit: ModelEdit) -> Result<(Reply, Option<Made>), String> {
        if self.parts().desk.scene.is_empty() {
            return Err(t!("no-model-open").into());
        }
        for c in &mut edit.changes {
            self.resolve_change(c)?;
        }
        let p = self.parts();
        let plan = edit.plan(p.desk.scene, p.desk.view)?;
        if plan.ops.is_empty() {
            return Ok((Summary::default().reply(&plan), None));
        }
        let title = edit.title.trim().to_owned();
        let mut trial = Trial::default();
        trial.include(p.desk.scene, p.models, &plan.ops);
        let label = title.clone() + self.by().mark();
        let models = self.edit_models(&label, plan.ops.clone())?;
        let summary = trial.summary(self.parts().desk.scene, &plan.touched);
        let reply = summary.reply(&plan);
        if summary.changed.is_empty() {
            self.put_back(trial, None);
            return Ok((reply, None));
        }
        let made = Made {
            title,
            label,
            models,
            trial,
            summary,
        };
        Ok((reply, Some(made)))
    }

    /// Goes back to the models before the changes; `gone` is no longer the
    /// same.
    fn put_back(&mut self, trial: Trial, gone: Option<ModelId>) {
        let p = self.parts();
        trial.put_back(p.desk.scene, p.models, gone);
        self.models_edited();
    }

    // ----------------------------------------------------------- scripts

    /// Performs an action requested by the script that is running.
    fn act_for_script(&mut self, action: Action) -> Outcome {
        if self.parts().work.batch.is_seen_by(&action) {
            self.make_pending()?;
        }
        let work = self.parts().work;
        if let Some(e) = work.failure() {
            return Err(e.to_owned());
        }
        work.check(&action)?;
        let by = work.by;
        let before = self.set_by(by);
        let out = match action {
            Action::Model(e) => self.queue_change(*e),
            other => self.act(other),
        };
        self.set_by(before);
        out
    }

    /// Does what a script function says, waiting for the checks if it asks for
    /// them.
    fn call_by_script(&mut self, name: &str, args: Value) -> Result<Value, String> {
        let actions = script_actions(name, args)?;
        let mut out = answers(actions, |a| self.act_for_script(a))?;
        if name == "run_checks" {
            // The whole of it: a script has no pages.
            let all = Action::Ask(Query::Results(None, Page::WHOLE));
            out = self.act_for_script(all)?.data;
        }
        Ok(out)
    }

    /// Checks a change to the models and queues it: applied one at a time, they
    /// would be slow.
    fn queue_change(&mut self, mut edit: ModelEdit) -> Outcome {
        self.may_queue()?;
        if self.parts().desk.scene.is_empty() {
            return Err(t!("no-model-open").into());
        }
        for c in &mut edit.changes {
            self.resolve_change(c)?;
        }
        let p = self.parts();
        let mut plan = edit.plan(p.desk.scene, p.desk.view)?;
        if let Err(e) = plan.check(p.desk.scene) {
            if !p.work.batch.overlaps(&plan) {
                return Err(e);
            }
            // It may depend on one that is still in the queue.
            self.make_pending()?;
            let d = self.parts().desk;
            plan = edit.plan(d.scene, d.view)?;
            plan.check(d.scene)?;
        }
        if !plan.ops.is_empty() {
            let p = self.parts();
            p.work.queue(&edit, &plan, p.desk.scene);
        }
        Ok(plan.reply())
    }

    /// Makes, in memory, the pending changes to the models.
    fn make_pending(&mut self) -> Result<(), String> {
        let ops = self.parts().work.batch.take_ops();
        if ops.is_empty() {
            return Ok(());
        }
        self.try_out(ops).map_err(|e| {
            let text = t!("script-models-failed", e = e);
            self.parts().work.fail(text.clone());
            text
        })
    }

    /// The script finished. Returns what to say, or why it failed.
    fn close_work(&mut self) -> Result<Vec<String>, String> {
        self.make_pending()?;
        let work = self.parts().work;
        if let Some(e) = work.failure() {
            return Err(e.to_owned());
        }
        let work = std::mem::take(work);
        self.kept_by_script(work.by, work.step().number());
        let mut said: Vec<String> = work.said().into_iter().collect();
        if let Some(models) = work.models()
            && !self.end_trial(models)
        {
            said.push(t!("script-nothing-new").into());
        }
        Ok(said)
    }

    /// The script did not finish: goes back to how things were before it.
    /// Returns what to say.
    fn undo_work(&mut self) -> Option<String> {
        let work = std::mem::take(self.parts().work);
        let models = self.drop_trial();
        let Some(number) = work.step().number() else {
            let touched = models || work.touches_models();
            return touched.then(|| t!("script-models-untouched").into());
        };
        let undone = self.parts().history.is_last(number) && self.undo_last().is_some();
        if undone {
            // Redo would bring back half-done work.
            self.parts().history.forget_redo();
        }
        Some(if undone && !work.is_split() {
            t!("script-undone").into()
        } else {
            t!("script-partly-kept").into()
        })
    }
}
