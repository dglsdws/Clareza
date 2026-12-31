use clareza_i18n::t;
use std::collections::HashMap;
use std::path::Path;

use clareza_schema::{EntityIdx, Schema};
use clareza_step::{EntityId, StepError, StepFile, Value};
use rayon::prelude::*;
use thiserror::Error;

use crate::entity::Entity;

/// The text already has the cause: it is not also given as `source`, or whoever
/// writes the whole chain (`{:#}`) would say it twice.
#[derive(Debug, Error)]
pub enum ModelError {
    #[error("{}", t!("model-err-read", why = .0))]
    Io(std::io::Error),
    #[error("{}", t!("model-err-ifc", why = .0))]
    Step(StepError),
    #[error("{}", t!("model-err-schema", schema = .0))]
    UnknownSchema(String),
}

impl From<std::io::Error> for ModelError {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}

impl From<StepError> for ModelError {
    fn from(e: StepError) -> Self {
        Self::Step(e)
    }
}

/// Reference to an instance that does not exist in the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DanglingRef {
    pub source: EntityId,
    /// Attribute position (0-based) in the source instance.
    pub attribute: u16,
    pub target: EntityId,
}

/// IFC model, loaded and indexed.
pub struct IfcModel {
    pub(crate) step: StepFile,
    pub(crate) schema: &'static Schema,
    /// STEP `TypeId` → schema entity (`None` if the type does not exist in the
    /// schema).
    pub(crate) type_map: Vec<Option<EntityIdx>>,
    /// Classes in the file that do not exist in the schema, with the number of
    /// instances. Those that have a replacement (`Schema::replacement_for`) are
    /// also in `type_map`.
    unknown_classes: Vec<(String, usize)>,
    /// Positions of the instances of each schema entity (exact type).
    by_class: Vec<Vec<u32>>,
    guid_index: HashMap<Box<str>, u32>,
    /// Reverse references in CSR format: for the instance at position `p`,
    /// `rev_items[rev_offsets[p]..rev_offsets[p + 1]]` lists who points to it.
    rev_offsets: Vec<u32>,
    rev_items: Vec<RevRef>,
    dangling: Vec<DanglingRef>,
    /// Instances whose arguments could not be parsed.
    parse_errors: Vec<(EntityId, StepError)>,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct RevRef {
    pub source: u32,
    pub attribute: u16,
}

/// Result of scanning a chunk of instances.
#[derive(Default)]
struct ChunkScan {
    /// `(target id, source position, attribute)`
    refs: Vec<(EntityId, u32, u16)>,
    guids: Vec<(Box<str>, u32)>,
    errors: Vec<(EntityId, StepError)>,
}

impl IfcModel {
    pub fn open(path: impl AsRef<Path>) -> Result<Self, ModelError> {
        let step = StepFile::open(path)??;
        Self::from_step(step)
    }

    pub fn from_bytes(data: Vec<u8>) -> Result<Self, ModelError> {
        Self::from_step(StepFile::from_bytes(data)?)
    }

    pub fn from_step(step: StepFile) -> Result<Self, ModelError> {
        let ident = step
            .schema_identifiers()
            .into_iter()
            .next()
            .unwrap_or_default();
        let schema =
            clareza_schema::for_identifier(&ident).ok_or(ModelError::UnknownSchema(ident))?;

        let type_map: Vec<Option<EntityIdx>> = step
            .type_names()
            .iter()
            .map(|n| schema.entity_idx(n).or_else(|| schema.replacement_for(n)))
            .collect();
        let mut per_type = vec![0usize; step.type_names().len()];
        for rec in step.records() {
            if let Some(t) = rec.type_id {
                per_type[t as usize] += 1;
            }
        }
        let unknown_classes = (step.type_names().iter().zip(per_type))
            .filter(|(n, count)| *count > 0 && schema.entity_idx(n).is_none())
            .map(|(n, count)| (n.to_string(), count))
            .collect();

        let mut by_class = vec![Vec::new(); schema.entities.len()];
        for (pos, rec) in step.records().iter().enumerate() {
            if let Some(idx) = rec.type_id.and_then(|t| type_map[t as usize]) {
                by_class[idx as usize].push(pos as u32);
            }
        }

        let root = schema.entity_idx("IfcRoot");
        let is_root: Vec<bool> = (0..schema.entities.len() as u16)
            .map(|e| root.is_some_and(|r| schema.is_subtype_of(e, r)))
            .collect();

        // Scans the arguments of all instances in parallel.
        let records = step.records();
        let chunk = 16_384;
        let scans: Vec<ChunkScan> = (0..records.len().div_ceil(chunk))
            .into_par_iter()
            .map(|c| {
                let mut scan = ChunkScan::default();
                let start = c * chunk;
                let end = (start + chunk).min(records.len());
                for (pos, rec) in records[start..end].iter().enumerate() {
                    let pos = start + pos;
                    let args = match step.args(rec) {
                        Ok(a) => a,
                        Err(e) => {
                            scan.errors.push((rec.id, e));
                            continue;
                        }
                    };
                    for (attr, v) in args.iter().enumerate() {
                        collect_refs(v, &mut |target| {
                            scan.refs.push((target, pos as u32, attr as u16));
                        });
                    }
                    let class = rec.type_id.and_then(|t| type_map[t as usize]);
                    if class.is_some_and(|c| is_root[c as usize])
                        && let Some(g) = args.first().and_then(|v| v.untyped().as_str())
                    {
                        scan.guids.push((g.into(), pos as u32));
                    }
                }
                scan
            })
            .collect();

        // Merges: GUID index, reverse references and broken references.
        let mut guid_index = HashMap::new();
        let mut dangling = Vec::new();
        let mut parse_errors = Vec::new();
        let mut counts = vec![0u32; records.len() + 1];
        let mut resolved: Vec<(u32, RevRef)> = Vec::new();
        for scan in scans {
            for (guid, pos) in scan.guids {
                guid_index.entry(guid).or_insert(pos);
            }
            for (target, source, attribute) in scan.refs {
                match step.index_of(target) {
                    Some(t) => {
                        counts[t] += 1;
                        resolved.push((t as u32, RevRef { source, attribute }));
                    }
                    None => dangling.push(DanglingRef {
                        source: records[source as usize].id,
                        attribute,
                        target,
                    }),
                }
            }
            parse_errors.extend(scan.errors);
        }

        let mut rev_offsets = vec![0u32; records.len() + 1];
        for i in 0..records.len() {
            rev_offsets[i + 1] = rev_offsets[i] + counts[i];
        }
        let mut fill = rev_offsets.clone();
        let mut rev_items = vec![
            RevRef {
                source: 0,
                attribute: 0
            };
            resolved.len()
        ];
        for (t, r) in resolved {
            let slot = &mut fill[t as usize];
            rev_items[*slot as usize] = r;
            *slot += 1;
        }

        Ok(Self {
            step,
            schema,
            type_map,
            unknown_classes,
            by_class,
            guid_index,
            rev_offsets,
            rev_items,
            dangling,
            parse_errors,
        })
    }

    pub fn step(&self) -> &StepFile {
        &self.step
    }

    pub fn schema(&self) -> &'static Schema {
        self.schema
    }

    /// Schema name as it is in the file (`IFC4X3_RC2`).
    pub fn declared_schema(&self) -> String {
        self.step
            .schema_identifiers()
            .into_iter()
            .next()
            .unwrap_or_default()
    }

    /// Classes in the file that do not exist in the schema, with the number of
    /// instances.
    pub fn unknown_classes(&self) -> &[(String, usize)] {
        &self.unknown_classes
    }

    /// Instance by number (`#id`).
    pub fn entity(&self, id: EntityId) -> Option<Entity<'_>> {
        self.step
            .index_of(id)
            .map(|pos| Entity::new(self, pos as u32))
    }

    /// Number of instances in the file.
    pub fn len(&self) -> usize {
        self.step.len()
    }

    pub fn is_empty(&self) -> bool {
        self.step.len() == 0
    }

    /// Instance by position in the file.
    pub fn entity_at(&self, pos: usize) -> Entity<'_> {
        assert!(pos < self.step.len());
        Entity::new(self, pos as u32)
    }

    /// Instance by GlobalId.
    pub fn by_guid(&self, guid: &str) -> Option<Entity<'_>> {
        self.guid_index.get(guid).map(|&pos| Entity::new(self, pos))
    }

    /// Instances of a class, optionally including subtypes.
    pub fn instances_of(&self, class: &str, include_subtypes: bool) -> Vec<Entity<'_>> {
        let Some(idx) = self.schema.entity_idx(class) else {
            return Vec::new();
        };
        let classes = if include_subtypes {
            self.schema.subtypes_recursive(idx)
        } else {
            vec![idx]
        };
        let mut positions: Vec<u32> = classes
            .iter()
            .flat_map(|&c| self.by_class[c as usize].iter().copied())
            .collect();
        positions.sort_unstable();
        positions
            .into_iter()
            .map(|p| Entity::new(self, p))
            .collect()
    }

    /// The file's `IfcProject` (there should be exactly one).
    pub fn project(&self) -> Option<Entity<'_>> {
        self.instances_of("IfcProject", true).into_iter().next()
    }

    /// References to nonexistent instances.
    pub fn dangling_refs(&self) -> &[DanglingRef] {
        &self.dangling
    }

    /// Instances whose arguments could not be parsed.
    pub fn parse_errors(&self) -> &[(EntityId, StepError)] {
        &self.parse_errors
    }

    pub(crate) fn referrers(&self, pos: u32) -> &[RevRef] {
        let p = pos as usize;
        &self.rev_items[self.rev_offsets[p] as usize..self.rev_offsets[p + 1] as usize]
    }
}

fn collect_refs(v: &Value<'_>, f: &mut impl FnMut(EntityId)) {
    match v {
        Value::Ref(id) => f(*id),
        Value::List(items) => items.iter().for_each(|i| collect_refs(i, f)),
        Value::Typed(_, inner) => collect_refs(inner, f),
        _ => {}
    }
}
