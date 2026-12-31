//! How to fix what the integrity check finds, without the author's help.
//!
//! [`fix_for`] says what solves a finding; [`plan`] turns the person's answer
//! into the edits, with a line for each change, to be seen before applying. A
//! broken reference or a badly written file has no fix here: only whoever
//! exported it knows what was there.
//!
//! The window asks step by step; the terminal, the AI and the scripts say
//! everything at once in a [`Request`], with the names that [`groups`] lists.

use std::collections::{BTreeMap, HashMap, HashSet};

pub use clareza_edit::Twice;
use clareza_edit::{
    AttrValue, Decided, Decision, EditOp, Keep, Reclassify, RelocationKind, Rewrite, Rewritten,
    can_decide, can_rewrite, class_of_type, editable_attributes, is_limited_measure, plan_decision,
    plan_fit_types, plan_reclassify, plan_rewrite, plan_separate_shapes, rewrite_targets,
};
use clareza_i18n::t;
use clareza_integrity::{
    CheckOptions, Finding, IntegrityReport, Severity, check_with_options, is_valid_ifc_guid,
    values_fit,
};
use clareza_model::{Entity, EntityId, IfcModel, type_of};

use crate::actions::{container, entity};

/// What solves a finding.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Fix {
    /// Another `GlobalId`.
    GlobalId,
    /// The class of the element or of its type.
    TypeClass,
    /// A place in the spatial structure, for an element or for a storey,
    /// building or space that is outside of it.
    Place,
    /// The text or the option of an empty attribute.
    Fill(&'static str),
    /// The file's `IfcOwnerHistory`.
    Owner,
    /// One owner for each shape.
    Shape,
    /// The same thing in the form the standard asks for.
    Rewrite(Rewrite),
    /// A number that its type of measure does not accept.
    Measure,
    /// One of the things that should be a single one.
    Twice(Twice),
    /// `IfcWallStandardCase` without what makes it standard: `IfcWall`.
    CommonClass,
    /// Data that nothing uses: the cleaning removes it.
    Clean,
}

/// What the person chose.
#[derive(Debug, Clone, PartialEq)]
pub enum Answer {
    GlobalId,
    /// The type follows the element.
    ChangeType,
    /// The element follows the type.
    ChangeElement,
    Place(EntityId),
    Fill(&'static str, AttrValue),
    Owner,
    Shape,
    Rewrite(Rewrite),
    Decide(Decision),
    CommonClass,
}

/// An answer that is one of a few, by name. The others take a place or a value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    /// The type follows the element.
    Type,
    /// The element follows the type.
    Element,
    Number,
    Blank,
    First,
    Last,
    All,
}

pub const CHOICES: [(&str, Choice); 7] = [
    ("type", Choice::Type),
    ("element", Choice::Element),
    ("number", Choice::Number),
    ("blank", Choice::Blank),
    ("first", Choice::First),
    ("last", Choice::Last),
    ("all", Choice::All),
];

impl Choice {
    pub fn name(self) -> &'static str {
        let all = CHOICES.iter().find(|(_, c)| *c == self);
        all.map_or("", |(name, _)| name)
    }

    /// `None`: not an answer to this fix.
    pub fn answer(self, fix: Fix) -> Option<Answer> {
        Some(match (fix, self) {
            (Fix::TypeClass, Self::Type) => Answer::ChangeType,
            (Fix::TypeClass, Self::Element) => Answer::ChangeElement,
            (Fix::Measure, Self::Number) => Answer::Decide(Decision::Number),
            (Fix::Measure, Self::Blank) => Answer::Decide(Decision::Blank),
            (Fix::Twice(what), Self::First) => Answer::Decide(Decision::Keep(what, Keep::First)),
            (Fix::Twice(what), Self::Last) => Answer::Decide(Decision::Keep(what, Keep::Last)),
            (Fix::Twice(Twice::Property), Self::All) => {
                Answer::Decide(Decision::Keep(Twice::Property, Keep::All))
            }
            _ => return None,
        })
    }
}

/// What can be chosen for these entities. Empty: this fix is not one of a few.
pub fn choices(model: &IfcModel, fix: Fix, entities: &[EntityId]) -> Vec<Choice> {
    let mut all: Vec<Choice> = (CHOICES.iter().map(|(_, c)| *c))
        .filter(|c| c.answer(fix).is_some())
        .collect();
    if fix == Fix::Measure {
        all.retain(|c| match c.answer(fix) {
            Some(Answer::Decide(d)) => entities.iter().any(|&id| can_decide(model, d, id)),
            _ => false,
        });
    }
    all
}

/// Edits that solve the findings.
#[derive(Debug, Clone, Default)]
pub struct Plan {
    pub ops: Vec<EditOp>,
    /// One per change.
    pub lines: Vec<String>,
    /// What is lost, or stays as it is.
    pub notes: Vec<String>,
}

/// `unused` comes from `clareza_clean::unused`.
pub fn fix_for(model: &IfcModel, f: &Finding, unused: &HashSet<EntityId>) -> Option<Fix> {
    let id = f.entity?;
    if unused.contains(&id) {
        return Some(Fix::Clean);
    }
    let e = model.entity(id)?;
    let rule = f.rule.as_deref().unwrap_or_default();
    // With attributes missing or left over, there is no telling which is which.
    let whole = e.def()?.attributes.len() == e.args().len();
    let asked = || asked_attribute(where_text(model, rule)?);
    match f.code {
        "WRONG_ARITY" if values_fit(model, e) => rewritten(model, Rewrite::Ending, id, None),
        _ if !whole => None,
        "INVALID_GUID" | "DUPLICATE_GUID" => Some(Fix::GlobalId),
        "MISSING_REQUIRED" if rule == "GlobalId" => Some(Fix::GlobalId),
        "MISSING_REQUIRED" if rule == "OwnerHistory" => Some(Fix::Owner),
        "MISSING_REQUIRED" | "AGGREGATE_BOUNDS" => fillable(model, id, rule)
            .filter(|_| f.code == "MISSING_REQUIRED")
            .or_else(|| rewritten(model, Rewrite::Notation, id, Some(rule)))
            .or_else(|| rewritten(model, Rewrite::EmptyLink, id, None)),
        "DERIVED_ATTR" | "UNEXPECTED_DERIVED" | "INVALID_ENUM" | "TYPE_MISMATCH" => {
            rewritten(model, Rewrite::Notation, id, Some(rule))
        }
        // In `IfcEvent`, the rule with this name asks for an attribute.
        "WHERE_RULE" if rule.ends_with(".CorrectTypeAssigned") && asked().is_none() => {
            type_of(e).map(|_| Fix::TypeClass)
        }
        "WHERE_RULE" if rule == "IfcShapeModel.WR11" => (owners(e) > 1).then_some(Fix::Shape),
        "WHERE_RULE" => match rewrite_of(rule).and_then(|how| rewritten(model, how, id, None)) {
            Some(fix) => Some(fix),
            None => chosen(model, e, rule).or_else(|| fillable(model, id, asked()?)),
        },
        "WHERE_TYPE" => (rule.split('.').next().is_some_and(is_limited_measure)
            && [Decision::Number, Decision::Blank]
                .iter()
                .any(|d| can_decide(model, *d, id)))
        .then_some(Fix::Measure),
        "UNPLACED_PRODUCT" | "UNPLACED_SPATIAL" => {
            is_placeable(loose_root(e)).then_some(Fix::Place)
        }
        "ORPHAN_ENTITY" => ["IfcTypeObject", "IfcPropertySetDefinition", "IfcMaterial"]
            .iter()
            .any(|c| e.is_a(c))
            .then_some(Fix::Clean),
        _ => None,
    }
}

fn rewritten(model: &IfcModel, how: Rewrite, id: EntityId, attr: Option<&str>) -> Option<Fix> {
    can_rewrite(model, how, id, attr).then_some(Fix::Rewrite(how))
}

/// What solves each `WHERE` rule that has a single answer. The names change
/// from one schema to the other.
fn rewrite_of(rule: &str) -> Option<Rewrite> {
    Some(match rule {
        "IfcDerivedUnit.WR1" | "IfcNamedUnit.WR1" => Rewrite::Unit,
        "IfcUnitAssignment.WR01" => Rewrite::UnitKind,
        "IfcGeometricRepresentationContext.North2D" => Rewrite::North,
        "IfcOwnerHistory.CorrectChangeAction" => Rewrite::Date,
        "IfcPostalAddress.WR1" => Rewrite::Address,
        "IfcPropertySet.WR32"
        | "IfcPropertySet.UniquePropertyNames"
        | "IfcElementQuantity.UniqueQuantityNames"
        | "IfcComplexProperty.WR22"
        | "IfcPhysicalComplexQuantity.UniqueQuantityNames"
        | "IfcObject.UniquePropertySetNames"
        | "IfcTypeObject.UniquePropertySetNames" => Rewrite::Repeated,
        "IfcPresentationLayerWithStyle.ApplicableOnlyToItems" => Rewrite::Layer,
        "IfcShapeRepresentation.CorrectItemsForType" | "IfcShapeRepresentation.WR24" => {
            Rewrite::ShapeType
        }
        "IfcAdvancedFace.ApplicableEdgeCurves" => Rewrite::Trim,
        "IfcProduct.PlacementForShapeRepresentation" | "IfcProduct.WR1" => Rewrite::Origin,
        "IfcRelContainedInSpatialStructure.WR31" | "IfcSpatialStructureElement.WR41" => {
            Rewrite::SpaceLink
        }
        _ => return None,
    })
}

/// What is for a person to choose.
fn chosen(model: &IfcModel, e: Entity<'_>, rule: &str) -> Option<Fix> {
    let (class, name) = rule.split_once('.')?;
    let twice = |what| {
        let decision = Decision::Keep(what, Keep::First);
        can_decide(model, decision, e.id()).then_some(Fix::Twice(what))
    };
    match rule {
        "IfcUnitAssignment.WR01" => twice(Twice::Unit),
        "IfcPerson.WR1" | "IfcPerson.IdentifiablePerson" => fillable(model, e.id(), "FamilyName"),
        "IfcSpatialStructureElement.WR41" => {
            (loose_root(e).id() == e.id() && is_placeable(e)).then_some(Fix::Place)
        }
        _ if rewrite_of(rule) == Some(Rewrite::Repeated) => twice(Twice::Property),
        _ if name == "MaxOneMaterialAssociation" => twice(Twice::Material),
        _ if class.ends_with(STANDARD) && (name == "WR1" || name.starts_with("HasMaterial")) => {
            common_class(e).map(|_| Fix::CommonClass)
        }
        _ => None,
    }
}

const STANDARD: &str = "StandardCase";

fn common_class(e: Entity<'_>) -> Option<&'static str> {
    e.def()?.name.strip_suffix(STANDARD)
}

/// How many products, types and aspects have the shape. Without any, the file
/// does not say whose it is.
pub(crate) fn owners(shape: Entity<'_>) -> usize {
    [
        "OfProductRepresentation",
        "RepresentationMap",
        "OfShapeAspect",
    ]
    .iter()
    .map(|inverse| shape.inverse(inverse).len())
    .sum()
}

/// An empty attribute that is written in place.
fn fillable(model: &IfcModel, id: EntityId, attr: &str) -> Option<Fix> {
    editable_attributes(model, id)
        .into_iter()
        .find(|a| a.name.eq_ignore_ascii_case(attr) && a.current.is_none())
        .map(|a| Fix::Fill(a.name))
}

/// Text of the rule `IfcClass.Rule`.
fn where_text(model: &IfcModel, rule: &str) -> Option<&'static str> {
    let (class, name) = rule.split_once('.')?;
    let schema = model.schema();
    let def = schema.entity(schema.entity_idx(class)?);
    (def.where_rules.iter())
        .find(|r| r.name == name)
        .map(|r| r.expression)
}

/// The attribute that a rule only wants filled in: always, or when
/// `PredefinedType` is `USERDEFINED`.
fn asked_attribute(rule: &str) -> Option<&str> {
    let (before, after) = rule.rsplit_once("EXISTS")?;
    let inside = after.trim_start().strip_prefix('(')?;
    let (path, rest) = inside.split_once(')')?;
    let last = rest.chars().all(|c| c == ')' || c.is_whitespace());
    let always = before.chars().all(|c| c == '(' || c.is_whitespace());
    let custom = before.contains("USERDEFINED") && before.trim_end().ends_with("AND");
    let attr = path.rsplit('.').next()?.trim();
    (last && (always || custom)).then_some(attr)
}

fn is_spatial(e: Entity<'_>) -> bool {
    e.is_a("IfcSpatialElement") || e.is_a("IfcSpatialStructureElement")
}

/// Analysis models, ports and openings are not in a storey by themselves.
fn is_placeable(e: Entity<'_>) -> bool {
    e.is_a("IfcProduct")
        && !["IfcStructuralItem", "IfcStructuralActivity", "IfcPort"]
            .iter()
            .any(|c| e.is_a(c))
        && !e.is_a("IfcFeatureElement")
}

/// Who holds `e`: whatever is inside something goes along with it.
fn holder(e: Entity<'_>) -> Option<Entity<'_>> {
    const INSIDE: [(&str, &str, &str); 6] = [
        ("IfcRelAggregates", "RelatedObjects", "RelatingObject"),
        ("IfcRelNests", "RelatedObjects", "RelatingObject"),
        (
            "IfcRelContainedInSpatialStructure",
            "RelatedElements",
            "RelatingStructure",
        ),
        (
            "IfcRelFillsElement",
            "RelatedBuildingElement",
            "RelatingOpeningElement",
        ),
        (
            "IfcRelVoidsElement",
            "RelatedOpeningElement",
            "RelatingBuildingElement",
        ),
        (
            "IfcRelProjectsElement",
            "RelatedFeatureElement",
            "RelatingElement",
        ),
    ];
    INSIDE.iter().find_map(|(rel, part, whole)| {
        e.referrers_via_name(rel, part)
            .iter()
            .find_map(|r| r.get_entity(whole))
    })
}

/// The outermost thing that holds `e` and is not in the structure. A place in
/// a smaller one, such as a site in a storey, is out of the structure by itself.
fn loose_root(e: Entity<'_>) -> Entity<'_> {
    let mut seen = HashSet::from([e.id()]);
    let mut root = e;
    while let Some(up) = holder(root)
        .filter(|h| !is_spatial(root) || level(*h) <= level(root))
        .filter(|h| seen.insert(h.id()))
    {
        root = up;
    }
    root
}

/// Level in the spatial structure: a place only holds what is below it.
fn level(e: Entity<'_>) -> Option<u8> {
    const LEVELS: [(&str, u8); 7] = [
        ("IfcProject", 0),
        ("IfcSite", 1),
        ("IfcBuilding", 2),
        ("IfcFacility", 2),
        ("IfcBuildingStorey", 3),
        ("IfcFacilityPart", 3),
        ("IfcSpatialStructureElement", 4),
    ];
    let found = LEVELS.iter().find(|(c, _)| e.is_a(c)).map(|(_, l)| *l);
    found.or(is_spatial(e).then_some(4))
}

fn fits(model: &IfcModel, place: EntityId, e: Entity<'_>) -> bool {
    let at = model.entity(place).and_then(level);
    at.is_some_and(|at| match is_spatial(e) {
        true => level(e).is_some_and(|l| at < l),
        false => at > 0,
    })
}

/// Can any of `entities` go into `place`? The others stay as they are.
pub fn can_hold(model: &IfcModel, place: EntityId, entities: &[EntityId]) -> bool {
    let mut all = entities.iter().filter_map(|&id| model.entity(id));
    all.any(|e| fits(model, place, e))
}

/// What has to change so that all these findings are solved.
pub fn targets(
    model: &IfcModel,
    fix: Fix,
    findings: impl IntoIterator<Item = EntityId>,
) -> Vec<EntityId> {
    let mut seen = HashSet::new();
    let ids: Vec<EntityId> = (findings.into_iter())
        .flat_map(|id| match fix {
            Fix::Place => (model.entity(id).map(|e| loose_root(e).id()).into_iter()).collect(),
            Fix::Rewrite(how) => rewrite_targets(model, how, id),
            _ => vec![id],
        })
        .filter(|id| seen.insert(*id))
        .collect();
    match fix {
        Fix::GlobalId => renewed(model, ids),
        _ => ids,
    }
}

/// When every owner of a repeated `GlobalId` is here, the first one in the file
/// keeps it: issues and revisions stay linked to something.
fn renewed(model: &IfcModel, ids: Vec<EntityId>) -> Vec<EntityId> {
    let mut owners: HashMap<String, Vec<EntityId>> = HashMap::new();
    for e in model.instances_of("IfcRoot", true) {
        if let Some(guid) = e.guid().filter(|g| is_valid_ifc_guid(g)) {
            owners.entry(guid).or_default().push(e.id());
        }
    }
    let chosen: HashSet<EntityId> = ids.iter().copied().collect();
    let kept: HashSet<EntityId> = (owners.values())
        .filter(|all| all.len() > 1 && all.iter().all(|id| chosen.contains(id)))
        .filter_map(|all| {
            (all.iter().copied()).min_by_key(|&id| model.entity(id).map(|e| e.position()))
        })
        .collect();
    ids.into_iter().filter(|id| !kept.contains(id)).collect()
}

fn title(e: Entity<'_>) -> String {
    match e.name().filter(|n| !n.trim().is_empty()) {
        Some(name) => format!("#{} {} · {name}", e.id(), e.class()),
        None => format!("#{} {}", e.id(), e.class()),
    }
}

/// Edits for `entities`, which come from [`targets`].
pub fn plan(model: &IfcModel, entities: &[EntityId], answer: &Answer) -> Result<Plan, String> {
    let mut out = Plan::default();
    let each = entities.iter().filter_map(|&id| model.entity(id));
    match answer {
        Answer::GlobalId => {
            for e in each {
                let old = e.guid().unwrap_or_else(|| "—".into());
                out.lines
                    .push(t!("fix-line-id", what = title(e), old = old));
                out.ops.push(EditOp::NewGlobalId { entity: e.id() });
            }
        }
        Answer::Owner => {
            for e in each {
                out.lines.push(title(e));
                out.ops.push(EditOp::SetOwnerHistory { entity: e.id() });
            }
        }
        Answer::Shape => {
            let changes = plan_separate_shapes(model, entities).map_err(|e| e.to_string())?;
            for c in &changes {
                let what = model.entity(c.shape).map(title).unwrap_or_default();
                out.lines.push(match (c.removed, c.copies) {
                    (n, 0) => t!("fix-line-shape-extra", what = what, n = n),
                    (0, n) => t!("fix-line-shape-copy", what = what, n = n),
                    (extra, n) => t!("fix-line-shape-both", what = what, extra = extra, n = n),
                });
            }
            if !changes.is_empty() {
                out.ops.push(EditOp::SeparateShapes {
                    entities: entities.to_vec(),
                });
            }
        }
        Answer::Rewrite(how) => {
            let changes = plan_rewrite(model, *how, entities).map_err(|e| e.to_string())?;
            for c in &changes {
                let what = model.entity(c.entity).map(title).unwrap_or_default();
                out.lines.push(rewritten_line(what, *how, c));
            }
            let left = entities.len() - changes.len();
            if left > 0 {
                out.notes.push(t!("rewrite-stay", n = left));
            }
            if !changes.is_empty() {
                out.ops.push(EditOp::Rewrite {
                    how: *how,
                    entities: entities.to_vec(),
                });
            }
        }
        Answer::Decide(decision) => {
            let changes = plan_decision(model, *decision, entities).map_err(|e| e.to_string())?;
            for c in &changes {
                let what = model.entity(c.entity).map(title).unwrap_or_default();
                out.lines.push(decided_line(&what, c));
            }
            let left = entities.len() - changes.len();
            if left > 0 {
                out.notes.push(t!("rewrite-stay", n = left));
            }
            if !changes.is_empty() {
                out.ops.push(EditOp::Decide {
                    decision: *decision,
                    entities: entities.to_vec(),
                });
            }
        }
        Answer::CommonClass => {
            change_classes(
                model,
                entities,
                |id| common_class(model.entity(id)?),
                &mut out,
            )?;
        }
        Answer::Fill(attr, value) => {
            let text = match value {
                AttrValue::Text(s) | AttrValue::Enum(s) => s.clone(),
                AttrValue::Integer(i) => i.to_string(),
                AttrValue::Real(r) => r.to_string(),
                AttrValue::Bool(b) => b.to_string(),
                AttrValue::Null => String::new(),
            };
            for e in each {
                out.lines.push(format!("{}: {attr} = {text}", title(e)));
                out.ops.push(EditOp::SetAttribute {
                    entity: e.id(),
                    attr: (*attr).to_owned(),
                    value: value.clone(),
                });
            }
        }
        Answer::Place(place) => {
            let at = model.entity(*place).map(title).unwrap_or_default();
            let (fit, out_of_it): (Vec<_>, Vec<_>) = each.partition(|&e| fits(model, *place, e));
            if fit.is_empty() {
                return Err(t!("fix-err-cannot-hold", place = at));
            }
            if !out_of_it.is_empty() {
                let n = out_of_it.len();
                out.notes.push(t!("fix-place-left", n = n, place = at));
            }
            for e in fit {
                out.lines.push(format!("{} → {at}", title(e)));
                out.ops.push(EditOp::RelocateSpatial {
                    entity: e.id(),
                    target_container: *place,
                    kind: RelocationKind::Contain,
                    adjust_placement: true,
                });
            }
        }
        Answer::ChangeType => change_types(model, entities, &mut out)?,
        Answer::ChangeElement => change_elements(model, entities, &mut out)?,
    }
    Ok(out)
}

fn attribute_changes(all: &[(&'static str, String, String)]) -> String {
    let changes: Vec<String> = (all.iter())
        .map(|(attr, old, new)| match (&old[..], &new[..]) {
            ("", new) => format!("{attr} → {new}"),
            (old, "") => format!("{attr}: {old}"),
            (old, new) => format!("{attr}: {old} → {new}"),
        })
        .collect();
    changes.join("; ")
}

fn decided_line(what: &str, c: &Decided) -> String {
    let mut parts: Vec<String> = (c.kept.iter())
        .map(|k| {
            if k.renamed {
                return match k.name == k.kept {
                    true => k.name.clone(),
                    false => format!("{} → {}", k.name, k.kept),
                };
            }
            let text = t!("decide-line", kept = &k.kept, out = k.out.join(" | "));
            match k.name.is_empty() {
                true => text,
                false => format!("{}: {text}", k.name),
            }
        })
        .collect();
    if !c.attributes.is_empty() {
        parts.push(attribute_changes(&c.attributes));
    }
    format!("{what}: {}", parts.join("; "))
}

fn rewritten_line(what: String, how: Rewrite, c: &Rewritten) -> String {
    if c.removed {
        return t!("rewrite-line-removed", what = what);
    }
    let changes = attribute_changes(&c.attributes);
    match (changes.is_empty(), how) {
        (false, _) => format!("{what}: {changes}"),
        (true, Rewrite::Repeated) => t!("rewrite-line-joined", what = what),
        (true, _) => what,
    }
}

/// What a [`Rewrite`] does, for the person to decide.
pub fn about_rewrite(how: Rewrite) -> &'static str {
    match how {
        Rewrite::Notation => t!("rewrite-notation"),
        Rewrite::Ending => t!("rewrite-ending"),
        Rewrite::Unit => t!("rewrite-unit"),
        Rewrite::UnitKind => t!("rewrite-unit-kind"),
        Rewrite::North => t!("rewrite-north"),
        Rewrite::Date => t!("rewrite-date"),
        Rewrite::Address => t!("rewrite-address"),
        Rewrite::Repeated => t!("rewrite-repeated"),
        Rewrite::Layer => t!("rewrite-layer"),
        Rewrite::ShapeType => t!("rewrite-shape-type"),
        Rewrite::EmptyLink => t!("rewrite-empty-link"),
        Rewrite::Trim => t!("rewrite-trim"),
        Rewrite::Origin => t!("rewrite-origin"),
        Rewrite::SpaceLink => t!("rewrite-space-link"),
    }
}

/// Name of the fix for the AI and the scripts.
pub fn rewrite_name(how: Rewrite) -> &'static str {
    match how {
        Rewrite::Notation => "notation",
        Rewrite::Ending => "ending",
        Rewrite::Unit => "unit",
        Rewrite::UnitKind => "unit_kind",
        Rewrite::North => "true_north",
        Rewrite::Date => "date",
        Rewrite::Address => "empty_address",
        Rewrite::Repeated => "join_repeated",
        Rewrite::Layer => "layer_items",
        Rewrite::ShapeType => "shape_type",
        Rewrite::EmptyLink => "empty_link",
        Rewrite::Trim => "edge_curve",
        Rewrite::Origin => "placement",
        Rewrite::SpaceLink => "space_in_storey",
    }
}

/// Name of what there is more than one of, for the AI and the scripts.
pub fn twice_name(what: Twice) -> &'static str {
    match what {
        Twice::Property => "same_name",
        Twice::Material => "one_material",
        Twice::Unit => "one_unit",
    }
}

fn lost_note<'a>(lost: impl Iterator<Item = &'a str>) -> Option<String> {
    let mut names: Vec<&str> = lost.collect();
    names.sort_unstable();
    names.dedup();
    (!names.is_empty()).then(|| t!("fix-lost", names = names.join(", ")))
}

fn change_types(model: &IfcModel, entities: &[EntityId], out: &mut Plan) -> Result<(), String> {
    let changes = plan_fit_types(model, entities).map_err(|e| e.to_string())?;
    for c in &changes {
        let what = model.entity(c.type_id).map(title).unwrap_or_default();
        out.lines.push(match c.copied {
            true => t!("fix-line-type-copy", what = what, to = c.to, n = c.elements),
            false => t!("fix-line-type", what = what, to = c.to, n = c.elements),
        });
    }
    (out.notes).extend(lost_note(
        changes.iter().flat_map(|c| c.lost.iter().copied()),
    ));
    if !changes.is_empty() {
        out.ops.push(EditOp::FitTypes {
            entities: entities.to_vec(),
        });
    }
    Ok(())
}

fn change_elements(model: &IfcModel, entities: &[EntityId], out: &mut Plan) -> Result<(), String> {
    let of_type = |id| {
        let ty = model.entity(id).and_then(type_of)?;
        class_of_type(model, ty.id())
    };
    change_classes(model, entities, of_type, out)
}

fn change_classes(
    model: &IfcModel,
    entities: &[EntityId],
    to: impl Fn(EntityId) -> Option<&'static str>,
    out: &mut Plan,
) -> Result<(), String> {
    let mut by_class: BTreeMap<&'static str, Vec<EntityId>> = BTreeMap::new();
    let mut stay = 0;
    for &id in entities {
        match to(id) {
            Some(class) => by_class.entry(class).or_default().push(id),
            None => stay += 1,
        }
    }
    let mut lost = Vec::new();
    for (class, ids) in by_class {
        let mut request = Reclassify {
            entities: ids,
            class: class.to_owned(),
            rename_psets: true,
            ..Default::default()
        };
        let plan = plan_reclassify(model, &request).map_err(|e| e.to_string())?;
        stay += plan.blocked.len();
        lost.extend(plan.lost.into_keys().chain(plan.lost_in_types.into_keys()));
        for e in plan.entities.iter().filter_map(|&id| model.entity(id)) {
            out.lines.push(format!("{} → {class}", title(e)));
        }
        request.entities = plan.entities;
        if !request.entities.is_empty() {
            out.ops.push(EditOp::Reclassify(request));
        }
    }
    out.notes.extend(lost_note(lost.into_iter()));
    if stay > 0 {
        out.notes.push(t!("fix-stay", n = stay));
    }
    Ok(())
}

// --------------------------------------------------------- all in one request

/// Equal findings, and what solves them.
#[derive(Debug, Clone)]
pub struct Group {
    /// `DUPLICATE_GUID`, `WHERE_RULE · IfcWall.CorrectTypeAssigned`…
    pub finding: String,
    pub severity: Severity,
    /// What the rule asks, in plain words.
    pub about: Option<&'static str>,
    /// `None`: no automatic fix.
    pub fix: Option<Fix>,
    /// What can be chosen: see [`choices`].
    pub choices: Vec<Choice>,
    /// How many, also those of the file itself, which have no entity.
    pub count: usize,
    pub entities: Vec<EntityId>,
}

/// What was found, with the fix of each group. Part of a group may be in data
/// that nothing uses: that part is a group of its own.
pub fn groups(
    model: &IfcModel,
    report: &IntegrityReport,
    unused: &HashSet<EntityId>,
) -> Vec<Group> {
    let mut at: HashMap<(String, Option<Fix>), usize> = HashMap::new();
    let mut out: Vec<Group> = Vec::new();
    for f in &report.findings {
        let (finding, fix) = (f.group(), fix_for(model, f, unused));
        let k = *at.entry((finding.clone(), fix)).or_insert_with(|| {
            out.push(Group {
                finding,
                severity: f.severity,
                about: f.about(),
                fix,
                choices: Vec::new(),
                count: 0,
                entities: Vec::new(),
            });
            out.len() - 1
        });
        out[k].count += 1;
        out[k].entities.extend(f.entity);
    }
    for g in &mut out {
        if let Some(fix) = g.fix {
            g.choices = choices(model, fix, &g.entities);
        }
    }
    out.sort_by(|a, b| (a.severity, &a.finding).cmp(&(b.severity, &b.finding)));
    out
}

/// A whole fix, by name.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Request {
    /// As in [`Group::finding`], or only a part: the code or the rule.
    pub finding: String,
    /// GlobalId or `#123`; empty: everything with this finding.
    pub elements: Vec<String>,
    /// One of [`choices`].
    pub choice: Option<Choice>,
    /// Name, GlobalId or `#123`.
    pub place: Option<String>,
    pub value: Option<AttrValue>,
}

impl Request {
    fn asks_for(&self, f: &Finding) -> bool {
        let wanted = self.finding.trim();
        [f.code, &f.detail(), &f.group()]
            .iter()
            .any(|n| n.eq_ignore_ascii_case(wanted))
    }

    fn options(&self) -> CheckOptions {
        let code = self.finding.split('·').next().unwrap_or_default().trim();
        match code.contains(['.', ' ']) || !code.contains('_') {
            true => CheckOptions::default(),
            false => CheckOptions::only(&code.to_ascii_uppercase()),
        }
    }

    /// The entities that change and how. `None`: the model has no such finding.
    pub fn plan(&self, model: &IfcModel) -> Result<Option<(Vec<EntityId>, Plan)>, String> {
        let mut only = HashSet::new();
        for name in &self.elements {
            match entity(model, name.trim()) {
                Some(e) => only.insert(e.id()),
                None => return Err(t!("act-not-found", names = name)),
            };
        }
        let report = check_with_options(model, &self.options());
        let found: Vec<&Finding> = (report.findings.iter())
            .filter(|f| self.asks_for(f))
            .filter(|f| only.is_empty() || f.entity.is_some_and(|id| only.contains(&id)))
            .collect();
        if found.is_empty() {
            return Ok(None);
        }
        let unused = clareza_clean::unused(model);
        let mut by_fix: Vec<(Fix, String, Vec<EntityId>)> = Vec::new();
        let mut to_clean = false;
        for f in found {
            let (Some(fix), Some(id)) = (fix_for(model, f, &unused), f.entity) else {
                continue;
            };
            if fix == Fix::Clean {
                to_clean = true;
                continue;
            }
            match by_fix.iter_mut().find(|(x, ..)| *x == fix) {
                Some((.., ids)) => ids.push(id),
                None => by_fix.push((fix, f.group(), vec![id])),
            }
        }
        // The same finding can have a part with a single answer and another to
        // choose: what was said tells them apart.
        let single_name = by_fix.iter().all(|(_, name, _)| *name == by_fix[0].1);
        if single_name && by_fix.iter().any(|(fix, ..)| self.answers(*fix)) {
            by_fix.retain(|(fix, ..)| self.answers(*fix));
        }
        let (fix, ids) = match &mut by_fix[..] {
            [(fix, _, ids)] => (*fix, std::mem::take(ids)),
            [] if to_clean => return Err(t!("fix-err-clean").into()),
            [] => return Err(t!("fix-err-no-fix").into()),
            many => {
                let mut names: Vec<&str> = many.iter().map(|(_, n, _)| n.as_str()).collect();
                names.dedup();
                return Err(t!("fix-err-many", names = names.join(", ")));
            }
        };
        let change = targets(model, fix, ids);
        let answer = self.answer(model, fix, &change)?;
        let plan = plan(model, &change, &answer)?;
        Ok(Some((change, plan)))
    }

    /// Whether what was said is exactly what `fix` asks.
    fn answers(&self, fix: Fix) -> bool {
        match fix {
            Fix::Place => self.place.is_some(),
            Fix::Fill(_) => self.value.is_some(),
            Fix::TypeClass | Fix::Measure | Fix::Twice(_) => {
                self.choice.is_some_and(|c| c.answer(fix).is_some())
            }
            _ => self.choice.is_none() && self.place.is_none() && self.value.is_none(),
        }
    }

    fn answer(&self, model: &IfcModel, fix: Fix, change: &[EntityId]) -> Result<Answer, String> {
        Ok(match fix {
            Fix::GlobalId => Answer::GlobalId,
            Fix::Owner => Answer::Owner,
            Fix::Shape => Answer::Shape,
            Fix::Rewrite(how) => Answer::Rewrite(how),
            Fix::CommonClass => Answer::CommonClass,
            Fix::TypeClass | Fix::Measure | Fix::Twice(_) => {
                let all = choices(model, fix, change);
                (self.choice.filter(|c| all.contains(c)))
                    .and_then(|c| c.answer(fix))
                    .ok_or_else(|| {
                        let names: Vec<_> = all.iter().map(|c| c.name()).collect();
                        t!("fix-err-choice", names = names.join(", "))
                    })?
            }
            Fix::Fill(attr) => {
                let value = self.value.clone();
                Answer::Fill(attr, value.ok_or_else(|| t!("fix-err-value", attr = attr))?)
            }
            Fix::Place => {
                let name = self.place.as_deref().ok_or(t!("fix-err-place"))?.trim();
                let place = match container(model, &model.spatial_tree(), name) {
                    Ok(id) if can_hold(model, id, change) => id,
                    // The project is not in that list.
                    other => match project(model, name) {
                        Some(id) => id,
                        None => other?,
                    },
                };
                Answer::Place(place)
            }
            Fix::Clean => return Err(t!("fix-err-clean").into()),
        })
    }
}

/// The project, by name, `GlobalId` or `#123`.
fn project(model: &IfcModel, wanted: &str) -> Option<EntityId> {
    let same = |n: Option<String>| n.is_some_and(|n| n.to_lowercase() == wanted.to_lowercase());
    let by_id = entity(model, wanted).map(|e| e.id());
    (model.instances_of("IfcProject", true).into_iter())
        .find(|p| Some(p.id()) == by_id || same(p.name()) || same(p.get_str("LongName")))
        .map(|p| p.id())
}
