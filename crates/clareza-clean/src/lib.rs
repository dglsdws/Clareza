//! Data cleanup of IFC files, always as a new file: the open model is never
//! changed.
//!
//! - **Safe** (loses no information): empty properties and Psets, unused types,
//!   materials and styles, orphan entities; identical geometry, materials and
//!   properties unified;
//! - **By policy** (the user decides): storeys with nothing in them, Psets
//!   chosen by name and properties that no IDS requires.
//!
//! [`clean`] returns the finished bytes and the report of what was removed;
//! [`unused`] says what no part of the file uses;
//! [`verify`] checks that no element went missing or lost data nobody asked to
//! remove, and that the geometry stayed identical.

mod graph;
mod merge;
mod policy;
mod remove;
mod verify;

use clareza_i18n::t;
use std::collections::{BTreeMap, BTreeSet, HashSet};

use clareza_ids::Ids;
use clareza_model::{EntityId, IfcModel};
use clareza_step::WriteError;
use serde::Serialize;
use thiserror::Error;

pub use policy::{PsetSummary, pset_summary};
pub use verify::{Verification, verify};

/// What to clean.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CleanOptions {
    /// Properties without a value and sets left with none.
    pub empty_properties: bool,
    /// Types (`IfcTypeObject`) with no occurrences.
    pub unused_types: bool,
    /// Materials and styles that nothing uses.
    pub unused_materials: bool,
    /// Other entities that nothing refers to (including loose Psets).
    pub orphans: bool,
    /// Identical geometry stored only once.
    pub merge_geometry: bool,
    /// Identical materials and styles stored only once.
    pub merge_materials: bool,
    /// Identical properties and quantities stored only once.
    pub merge_properties: bool,
    /// Storeys with nothing in them.
    pub empty_storeys: bool,
    /// Exact names of Psets/quantity sets to remove from the whole model.
    pub remove_psets: BTreeSet<String>,
    /// Removes the properties that `ids` does not require (see [`IdsPolicy`]).
    pub only_ids: Option<IdsPolicy>,
}

/// How to treat properties that the IDS does not require. Applicability is rule
/// by rule: a property stays if some rule that applies to *that* element cites
/// it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct IdsPolicy {
    /// Also cleans elements to which no property rule applies.
    pub uncovered_elements: bool,
    /// Includes the quantity sets (`IfcElementQuantity`).
    pub quantities: bool,
}

impl Default for CleanOptions {
    /// All safe items, no policy.
    fn default() -> Self {
        Self {
            empty_properties: true,
            unused_types: true,
            unused_materials: true,
            orphans: true,
            merge_geometry: true,
            merge_materials: true,
            merge_properties: true,
            empty_storeys: false,
            remove_psets: BTreeSet::new(),
            only_ids: None,
        }
    }
}

impl CleanOptions {
    /// Nothing checked.
    pub fn none() -> Self {
        Self {
            empty_properties: false,
            unused_types: false,
            unused_materials: false,
            orphans: false,
            merge_geometry: false,
            merge_materials: false,
            merge_properties: false,
            empty_storeys: false,
            remove_psets: BTreeSet::new(),
            only_ids: None,
        }
    }

    /// Is there anything to do?
    pub fn any(&self) -> bool {
        self.empty_properties
            || self.unused_types
            || self.unused_materials
            || self.orphans
            || self.merge_geometry
            || self.merge_materials
            || self.merge_properties
            || self.empty_storeys
            || !self.remove_psets.is_empty()
            || self.only_ids.is_some()
    }
}

/// A named entity that was removed from the file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RemovedItem {
    pub id: EntityId,
    pub class: String,
    pub name: String,
}

/// What the cleanup removed or unified.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct CleanReport {
    pub bytes_before: usize,
    pub bytes_after: usize,
    pub instances_before: usize,
    pub instances_after: usize,
    /// Properties without a value.
    pub empty_properties: usize,
    /// Sets that were empty or were left without any property.
    pub empty_sets: usize,
    /// Sets removed by name → how many.
    pub removed_sets: BTreeMap<String, usize>,
    /// Chosen sets kept, fully or partly, because the IDS requires them.
    pub sets_kept_by_ids: BTreeMap<String, usize>,
    /// `Pset.Property` that no IDS requires → how many.
    pub not_in_ids: BTreeMap<String, usize>,
    pub unused_types: Vec<RemovedItem>,
    pub unused_materials: Vec<RemovedItem>,
    /// Unused presentation style entities.
    pub unused_styles: usize,
    /// Class → entities that nothing referred to.
    pub orphans: BTreeMap<String, usize>,
    /// Entities that only existed because of the items above.
    pub dependents: usize,
    /// Class → instances of repeated geometry unified.
    pub merged: BTreeMap<String, usize>,
    /// The same, for materials and styles.
    pub merged_materials: BTreeMap<String, usize>,
    /// The same, for properties and quantities.
    pub merged_properties: BTreeMap<String, usize>,
    /// Storeys with nothing in them.
    pub empty_storeys: Vec<RemovedItem>,
    /// Set and property that left by choice: by the name of the set or because
    /// no IDS requires it. For [`verify`].
    #[serde(skip)]
    pub chosen: HashSet<(EntityId, String)>,
}

impl CleanReport {
    /// The cleanup found nothing.
    pub fn is_empty(&self) -> bool {
        self.instances_before == self.instances_after && self.bytes_before == self.bytes_after
    }
}

#[derive(Debug, Error)]
pub enum CleanError {
    #[error("{}", t!("clean-err-unreadable", n = .0))]
    Unreadable(usize),
    #[error("{}", t!("clean-err-step", e = .0))]
    Write(WriteError),
}

impl From<WriteError> for CleanError {
    fn from(e: WriteError) -> Self {
        Self::Write(e)
    }
}

/// Cleaned file and what changed.
#[derive(Debug, Clone)]
pub struct Cleaned {
    pub bytes: Vec<u8>,
    pub report: CleanReport,
}

/// What nothing in the file uses, and the cleaning removes as orphans. Empty
/// when an unreadable argument may hide who uses it.
pub fn unused(model: &IfcModel) -> HashSet<EntityId> {
    if !model.parse_errors().is_empty() {
        return HashSet::new();
    }
    let live = graph::Graph::new(model).sweep(&[]);
    (live.iter().enumerate())
        .filter(|(_, live)| !**live)
        .map(|(pos, _)| model.entity_at(pos).id())
        .collect()
}

/// Cleans `model` according to `opts`. `ids` are the loaded rules: with
/// [`CleanOptions::only_ids`] they define what stays, and in any case they
/// protect what they require from the removal of Psets by name.
pub fn clean(model: &IfcModel, opts: &CleanOptions, ids: &[&Ids]) -> Result<Cleaned, CleanError> {
    // An unreadable argument may hide references: without them, something in
    // use would look orphaned.
    let unreadable = model.parse_errors().len();
    if unreadable > 0 {
        return Err(CleanError::Unreadable(unreadable));
    }

    let mut report = CleanReport {
        bytes_before: model.step().bytes().len(),
        instances_before: model.len(),
        ..CleanReport::default()
    };
    let mut g = graph::Graph::new(model);
    let before = g.sweep(&[]);
    policy::apply(&mut g, opts, ids, &mut report);
    if opts.empty_properties {
        remove::empty_properties(&mut g, &mut report);
    }
    if opts.empty_storeys {
        remove::empty_storeys(&mut g, &mut report);
    }
    remove::loose_sets_and_types(&mut g, opts, &mut report);
    let live = remove::sweep_unused(&mut g, opts, &before, &mut report);
    let merge = if opts.merge_geometry || opts.merge_materials || opts.merge_properties {
        merge::merge(&g, &live, opts, &mut report)
    } else {
        merge::Merge::default()
    };
    let patch = g.into_patch(&live, &merge);
    let bytes = patch.apply(model.step())?;
    report.instances_after = report.instances_before - patch.delete.len();
    report.bytes_after = bytes.len();
    Ok(Cleaned { bytes, report })
}
