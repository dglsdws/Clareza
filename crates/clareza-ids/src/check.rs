//! Check of an IFC model against an IDS.

use std::collections::HashSet;

use clareza_i18n::t;
use clareza_model::schema::AttrType;
use clareza_model::{
    Entity, EntityId, IfcModel, ProjectUnits, Value, measure_unit_type, unit_conversion_to_si,
};
use rayon::prelude::*;
use serde::Serialize;

use crate::spec::{Cardinality, EntityFacet, Facet, Ids, SpecUsage, Specification};
use crate::value::{Candidate, IdsValue};

/// Result of an IDS against a model.
#[derive(Debug, Clone, Serialize)]
pub struct IdsReport {
    pub title: String,
    pub specifications: Vec<SpecReport>,
}

impl IdsReport {
    /// All specifications that apply to the model passed.
    pub fn passed(&self) -> bool {
        self.specifications
            .iter()
            .all(|s| s.status != SpecStatus::Fail)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SpecStatus {
    Pass,
    Fail,
    /// The specification does not apply to the model's schema (`ifcVersion`).
    Skipped,
}

#[derive(Debug, Clone, Serialize)]
pub struct SpecReport {
    pub name: String,
    pub identifier: Option<String>,
    pub description: Option<String>,
    pub instructions: Option<String>,
    pub usage: SpecUsage,
    pub status: SpecStatus,
    /// Problem with the specification as a whole (nothing applicable, or
    /// applicable elements in a prohibited specification).
    pub message: Option<String>,
    /// Applicable elements.
    pub applicable: Vec<EntityId>,
    /// Applicable elements that do not meet the requirements.
    pub failures: Vec<ElementFailure>,
}

impl SpecReport {
    pub fn passed_count(&self) -> usize {
        self.applicable.len() - self.failures.len()
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct ElementFailure {
    pub id: EntityId,
    pub guid: Option<String>,
    pub class: String,
    pub name: Option<String>,
    pub reasons: Vec<String>,
}

/// Checks a model against an IDS.
pub fn check(ids: &Ids, model: &IfcModel) -> IdsReport {
    let checker = Checker::new(model, true);
    let finder = Checker::new(model, false);
    IdsReport {
        title: ids.info.title.clone(),
        specifications: ids
            .specifications
            .iter()
            .map(|s| checker.check_spec(&finder, s))
            .collect(),
    }
}

/// Is the model's schema among the specification's `ifcVersion`?
pub fn version_applies(spec: &Specification, model: &IfcModel) -> bool {
    let norm = |s: &str| {
        let s = s.trim().to_ascii_uppercase();
        if s.starts_with("IFC4X3") {
            "IFC4X3".to_owned()
        } else if s.starts_with("IFC2X3") {
            "IFC2X3".to_owned()
        } else if s.starts_with("IFC4") {
            "IFC4".to_owned()
        } else {
            s
        }
    };
    let schema = norm(model.schema().name);
    spec.ifc_versions.iter().any(|v| norm(v) == schema)
}

/// Result of a facet for an element.
enum Outcome {
    Match,
    /// What the facet looks for does not exist on the element.
    Absent(String),
    /// It exists, but does not meet the requirement.
    Mismatch(String),
}

struct Checker<'m> {
    model: &'m IfcModel,
    /// Writes the reason for each failure. When looking for the elements the
    /// specification applies to, nobody reads it, and there are many of them.
    explain: bool,
    units: ProjectUnits,
    /// "Relating" side already read from each relation: (position of the
    /// relation, attribute) → instance. A system with thousands of members has
    /// `RelatingGroup` after the whole list; without the cache, each member
    /// would reread the list.
    relating: std::sync::RwLock<std::collections::HashMap<(usize, &'static str), Option<EntityId>>>,
}

impl<'m> Checker<'m> {
    fn new(model: &'m IfcModel, explain: bool) -> Self {
        Self {
            model,
            explain,
            units: model.units(),
            relating: Default::default(),
        }
    }

    fn why(&self, text: impl FnOnce() -> String) -> String {
        if self.explain { text() } else { String::new() }
    }

    /// The "wholes" of `e` through relation `rel` (`e` in attribute `related`).
    fn parents_via(
        &self,
        e: &Entity<'m>,
        rel: &str,
        related: &str,
        relating: &'static str,
    ) -> Vec<Entity<'m>> {
        e.referrers_via_name(rel, related)
            .iter()
            .filter_map(|r| {
                let key = (r.position(), relating);
                let cached = self.relating.read().ok().and_then(|m| m.get(&key).copied());
                let id = cached.unwrap_or_else(|| {
                    let id = r.get_entity(relating).map(|x| x.id());
                    if let Ok(mut m) = self.relating.write() {
                        m.insert(key, id);
                    }
                    id
                });
                self.model.entity(id?)
            })
            .collect()
    }

    fn check_spec(&self, finder: &Self, spec: &Specification) -> SpecReport {
        let mut report = SpecReport {
            name: spec.name.clone(),
            identifier: spec.identifier.clone(),
            description: spec.description.clone(),
            instructions: spec.instructions.clone(),
            usage: spec.usage(),
            status: SpecStatus::Pass,
            message: None,
            applicable: Vec::new(),
            failures: Vec::new(),
        };
        if !version_applies(spec, self.model) {
            report.status = SpecStatus::Skipped;
            report.message = Some(t!(
                "ids-skipped",
                schema = self.model.schema().name,
                versions = spec.ifc_versions.join(" ")
            ));
            return report;
        }

        let applicable: Vec<Entity<'m>> = self
            .candidates(spec)
            .into_par_iter()
            .filter(|e| {
                spec.applicability
                    .iter()
                    .all(|f| matches!(finder.facet(e, f), Outcome::Match))
            })
            .collect();
        report.applicable = applicable.iter().map(Entity::id).collect();

        match spec.usage() {
            SpecUsage::Prohibited => {
                if !applicable.is_empty() {
                    report.status = SpecStatus::Fail;
                    report.message = Some(t!("ids-prohibited-count", n = applicable.len()));
                    report.failures = applicable
                        .iter()
                        .map(|e| self.failure(e, vec![t!("ids-should-not-exist").into()]))
                        .collect();
                }
                return report;
            }
            SpecUsage::Required if applicable.is_empty() => {
                report.status = SpecStatus::Fail;
                report.message = Some(t!("ids-none-applicable").into());
                return report;
            }
            _ => {}
        }

        let mut failures: Vec<ElementFailure> = applicable
            .par_iter()
            .filter_map(|e| {
                let reasons: Vec<String> = spec
                    .requirements
                    .iter()
                    .filter_map(|r| {
                        let outcome = self.facet(e, &r.facet);
                        match (r.cardinality, outcome) {
                            (Cardinality::Required, Outcome::Match) => None,
                            (
                                Cardinality::Required,
                                Outcome::Absent(why) | Outcome::Mismatch(why),
                            ) => Some(why),
                            (Cardinality::Optional, Outcome::Match | Outcome::Absent(_)) => None,
                            (Cardinality::Optional, Outcome::Mismatch(why)) => Some(why),
                            (Cardinality::Prohibited, Outcome::Match) => {
                                Some(t!("ids-prohibited", facet = r.facet.describe()))
                            }
                            (Cardinality::Prohibited, _) => None,
                        }
                    })
                    .collect();
                (!reasons.is_empty()).then(|| self.failure(e, reasons))
            })
            .collect();
        failures.sort_by_key(|f| f.id);
        if !failures.is_empty() {
            report.status = SpecStatus::Fail;
        }
        report.failures = failures;
        report
    }

    fn failure(&self, e: &Entity<'m>, reasons: Vec<String>) -> ElementFailure {
        ElementFailure {
            id: e.id(),
            guid: e.guid(),
            class: e.class().to_owned(),
            name: e.name(),
            reasons,
        }
    }

    /// Where to look for the applicable ones: the classes named in the
    /// applicability, or everything.
    fn candidates(&self, spec: &Specification) -> Vec<Entity<'m>> {
        let schema = self.model.schema();
        for f in &spec.applicability {
            if let Facet::Entity(EntityFacet { name, .. }) = f
                && let Some(names) = name.fixed_values()
            {
                let mut out = Vec::new();
                // Repeated names in the enumeration (or differing only in case)
                // must not duplicate the candidates: each element is evaluated
                // only once.
                let mut seen = std::collections::HashSet::new();
                for n in names {
                    // Only uppercase names match the class.
                    if n.chars().any(|c| c.is_ascii_lowercase()) {
                        continue;
                    }
                    if let Some(idx) = schema.entity_idx(n) {
                        out.extend(
                            self.model
                                .instances_of(schema.entity(idx).name, false)
                                .into_iter()
                                .filter(|e| seen.insert(e.id())),
                        );
                    }
                }
                return out;
            }
        }
        (0..self.model.len())
            .map(|p| self.model.entity_at(p))
            .collect()
    }

    fn facet(&self, e: &Entity<'m>, f: &Facet) -> Outcome {
        match f {
            Facet::Entity(ef) => self.entity(e, ef),
            Facet::Attribute { name, value } => self.attribute(e, name, value.as_ref()),
            Facet::Property {
                property_set,
                base_name,
                value,
                data_type,
            } => self.property(
                e,
                property_set,
                base_name,
                value.as_ref(),
                data_type.as_deref(),
            ),
            Facet::Classification { value, system } => {
                self.classification(e, value.as_ref(), system.as_ref())
            }
            Facet::Material { value } => self.material(e, value.as_ref()),
            Facet::PartOf { entity, relation } => self.part_of(e, entity, relation.as_deref()),
        }
    }

    // ------------------------------------------------------------ entity

    fn entity(&self, e: &Entity<'m>, f: &EntityFacet) -> Outcome {
        let class = e.class().to_ascii_uppercase();
        if !f.name.matches_str(&class) {
            return Outcome::Mismatch(
                self.why(|| t!("ids-why-class", class = class, want = f.name.describe())),
            );
        }
        if let Some(p) = &f.predefined_type {
            let types = predefined_types(e);
            if types.iter().any(|t| p.matches_str(t)) {
                return Outcome::Match;
            }
            return if types.is_empty() {
                Outcome::Mismatch(self.why(|| t!("ids-why-no-predefined", want = p.describe())))
            } else {
                Outcome::Mismatch(self.why(|| {
                    t!(
                        "ids-why-predefined",
                        found = types.join("\" / \""),
                        want = p.describe()
                    )
                }))
            };
        }
        Outcome::Match
    }

    // ------------------------------------------------------------ attribute

    fn attribute(&self, e: &Entity<'m>, name: &IdsValue, value: Option<&IdsValue>) -> Outcome {
        let Some(def) = e.def() else {
            return Outcome::Absent(
                self.why(|| t!("ids-why-no-attribute", name = name.describe())),
            );
        };
        let args = e.args();
        let mut mismatch = None;
        let mut absent = None;
        let mut found = false;
        for (i, a) in def.attributes.iter().enumerate() {
            if !name.matches_str(a.name) {
                continue;
            }
            found = true;
            let v = args.get(i).unwrap_or(&Value::Null);
            match attribute_value(v) {
                AttrValue::Missing => {
                    absent = Some(self.why(|| t!("ids-why-attribute-missing", name = a.name)))
                }
                AttrValue::Empty(why) => mismatch = Some(format!("{} {why}", a.name)),
                AttrValue::Present(cand) => match (value, cand) {
                    (None, _) => return Outcome::Match,
                    (Some(req), Some(c)) if req.matches(&c) => return Outcome::Match,
                    (Some(req), Some(c)) => {
                        mismatch = Some(self.why(|| {
                            t!(
                                "ids-why-attribute",
                                name = a.name,
                                c = c,
                                want = req.describe()
                            )
                        }));
                    }
                    (Some(_), None) => {
                        mismatch = Some(self.why(|| t!("ids-why-not-simple", name = a.name)));
                    }
                },
            }
        }
        if !found {
            return Outcome::Absent(
                self.why(|| t!("ids-why-no-attribute", name = name.describe())),
            );
        }
        match (mismatch, absent) {
            (Some(m), _) => Outcome::Mismatch(m),
            (None, Some(a)) => Outcome::Absent(a),
            (None, None) => {
                Outcome::Absent(self.why(|| t!("ids-why-attribute-empty", name = name.describe())))
            }
        }
    }

    // ---------------------------------------------------------- property

    fn property(
        &self,
        e: &Entity<'m>,
        pset: &IdsValue,
        base_name: &IdsValue,
        value: Option<&IdsValue>,
        data_type: Option<&str>,
    ) -> Outcome {
        let sets: Vec<PropertySet> = self
            .property_sets(e)
            .into_iter()
            .filter(|s| pset.matches_str(&s.name))
            .collect();
        if sets.is_empty() {
            return Outcome::Absent(self.why(|| t!("ids-why-no-pset", pset = pset.describe())));
        }
        let mut absent = None;
        let mut mismatch = None;
        for s in &sets {
            let props: Vec<&Prop> = s
                .props
                .iter()
                .filter(|p| base_name.matches_str(&p.name))
                .collect();
            if props.is_empty() {
                absent = Some(self.why(|| {
                    t!(
                        "ids-why-no-property",
                        pset = s.name,
                        prop = base_name.describe()
                    )
                }));
                continue;
            }
            for p in props {
                let label = format!("{}.{}", s.name, p.name);
                let vals = match &p.values {
                    Err(kind) => {
                        mismatch =
                            Some(self.why(|| t!("ids-why-kind", label = label, kind = kind)));
                        continue;
                    }
                    Ok(v) => v,
                };
                let present: Vec<&(Option<String>, Candidate)> = vals
                    .iter()
                    .flatten()
                    .filter(|(_, c)| !matches!(c, Candidate::Str(s) if s.is_empty()))
                    .collect();
                if present.is_empty() {
                    absent = Some(self.why(|| t!("ids-why-property-empty", label = label)));
                    continue;
                }
                // dataType and value apply to the SAME value: in a multivalued
                // property, the type of one item cannot "lend" itself to the
                // value of another.
                let present: Vec<&(Option<String>, Candidate)> = match data_type {
                    Some(dt) => {
                        let typed: Vec<_> = present
                            .iter()
                            .copied()
                            .filter(|(t, _)| {
                                t.as_deref().is_some_and(|t| t.eq_ignore_ascii_case(dt))
                            })
                            .collect();
                        if typed.is_empty() {
                            let got = present[0].0.as_deref().unwrap_or(t!("ids-untyped"));
                            mismatch =
                                Some(self.why(|| {
                                    t!("ids-why-datatype", label = label, got = got, dt = dt)
                                }));
                            continue;
                        }
                        typed
                    }
                    None => present,
                };
                if let Some(req) = value
                    && !present.iter().any(|(_, c)| req.matches(c))
                {
                    let got: Vec<String> = present.iter().map(|(_, c)| c.to_string()).collect();
                    mismatch = Some(self.why(|| {
                        t!(
                            "ids-why-value",
                            label = label,
                            found = got.join(" | "),
                            want = req.describe()
                        )
                    }));
                }
            }
        }
        match (mismatch, absent) {
            (Some(m), _) => Outcome::Mismatch(m),
            (None, Some(a)) => Outcome::Absent(a),
            (None, None) => Outcome::Match,
        }
    }

    /// Property and quantity sets of the element: those of the type, overridden
    /// (property by property) by those of the occurrence.
    fn property_sets(&self, e: &Entity<'m>) -> Vec<PropertySet> {
        let mut out: Vec<PropertySet> = Vec::new();
        let mut add = |def: Entity<'m>| {
            let Some(set) = self.read_set(&def) else {
                return;
            };
            match out.iter_mut().find(|s| s.name == set.name) {
                Some(existing) => {
                    for p in set.props {
                        match existing.props.iter_mut().find(|q| q.name == p.name) {
                            Some(q) => *q = p,
                            None => existing.props.push(p),
                        }
                    }
                }
                None => out.push(set),
            }
        };
        if let Some(t) = type_object(e) {
            t.get_entities("HasPropertySets")
                .into_iter()
                .for_each(&mut add);
        }
        e.get_entities("HasPropertySets")
            .into_iter()
            .for_each(&mut add);
        for rel in e.referrers_via_name("IfcRelDefinesByProperties", "RelatedObjects") {
            // One reference, or several Psets (IFC4:
            // `IFCPROPERTYSETDEFINITIONSET((...))`).
            rel.get_entities("RelatingPropertyDefinition")
                .into_iter()
                .for_each(&mut add);
        }
        out
    }

    fn read_set(&self, def: &Entity<'m>) -> Option<PropertySet> {
        let name = def.get_str("Name").unwrap_or_default();
        let props = if def.is_a("IfcPropertySet") {
            def.get_entities("HasProperties")
                .iter()
                .map(|p| self.read_property(p))
                .collect()
        } else if def.is_a("IfcElementQuantity") {
            def.get_entities("Quantities")
                .iter()
                .map(|q| self.read_quantity(q))
                .collect()
        } else if def.is_a("IfcPropertySetDefinition") {
            // Predefined sets (IfcDoorPanelProperties...): their own attributes
            // act as properties.
            self.read_predefined(def)
        } else {
            return None;
        };
        Some(PropertySet { name, props })
    }

    fn read_property(&self, p: &Entity<'m>) -> Prop {
        let name = p.get_str("Name").unwrap_or_default();
        // The unit comes from `Unit`; in a table, from
        // `DefiningUnit`/`DefinedUnit`; in an enumeration, from the referenced
        // `IfcPropertyEnumeration`.
        let unit = p.get_entity("Unit").or_else(|| {
            p.is_a("IfcPropertyEnumeratedValue")
                .then(|| p.get_entity("EnumerationReference"))
                .flatten()
                .and_then(|r| r.get_entity("Unit"))
        });
        let one = |v: Option<Value<'_>>| v.map(|v| self.typed(&v, unit.as_ref()));
        let many_with =
            |attr: &str, unit: Option<&Entity<'m>>| -> Vec<Option<(Option<String>, Candidate)>> {
                match p.get(attr) {
                    Some(Value::List(items)) => items.iter().map(|v| self.typed(v, unit)).collect(),
                    Some(v) => vec![self.typed(&v, unit)],
                    None => Vec::new(),
                }
            };
        let many = |attr: &str| many_with(attr, unit.as_ref());
        let values = if p.is_a("IfcPropertySingleValue") {
            Ok(one(p.get("NominalValue")).into_iter().collect())
        } else if p.is_a("IfcPropertyEnumeratedValue") {
            Ok(many("EnumerationValues"))
        } else if p.is_a("IfcPropertyListValue") {
            Ok(many("ListValues"))
        } else if p.is_a("IfcPropertyBoundedValue") {
            Ok(["UpperBoundValue", "LowerBoundValue", "SetPointValue"]
                .iter()
                .flat_map(|a| many(a))
                .collect())
        } else if p.is_a("IfcPropertyTableValue") {
            let defining = p.get_entity("DefiningUnit");
            let defined = p.get_entity("DefinedUnit");
            let mut vals = many_with("DefiningValues", defining.as_ref());
            vals.extend(many_with("DefinedValues", defined.as_ref()));
            Ok(vals)
        } else if p.is_a("IfcPropertyReferenceValue") {
            Err(t!("ids-kind-reference"))
        } else {
            Err(t!("ids-kind-complex"))
        };
        Prop { name, values }
    }

    fn read_quantity(&self, q: &Entity<'m>) -> Prop {
        let name = q.get_str("Name").unwrap_or_default();
        let unit = q.get_entity("Unit");
        let kinds = [
            ("IfcQuantityLength", "LengthValue", "IFCLENGTHMEASURE"),
            ("IfcQuantityArea", "AreaValue", "IFCAREAMEASURE"),
            ("IfcQuantityVolume", "VolumeValue", "IFCVOLUMEMEASURE"),
            ("IfcQuantityCount", "CountValue", "IFCCOUNTMEASURE"),
            ("IfcQuantityWeight", "WeightValue", "IFCMASSMEASURE"),
            ("IfcQuantityTime", "TimeValue", "IFCTIMEMEASURE"),
            ("IfcQuantityNumber", "NumberValue", "IFCNUMERICMEASURE"),
        ];
        let values = match kinds.iter().find(|(class, ..)| q.is_a(class)) {
            Some((_, attr, measure)) => Ok(q
                .get(attr)
                .map(|v| self.convert(v.untyped(), Some(measure), unit.as_ref()))
                .into_iter()
                .collect()),
            None => Err(t!("ids-kind-composite")),
        };
        Prop { name, values }
    }

    fn read_predefined(&self, def: &Entity<'m>) -> Vec<Prop> {
        let Some(d) = def.def() else {
            return Vec::new();
        };
        let schema = self.model.schema();
        let args = def.args();
        d.attributes
            .iter()
            .enumerate()
            .skip(4) // GlobalId, OwnerHistory, Name, Description
            .filter_map(|(i, a)| {
                let ty = match &a.ty {
                    AttrType::Type(t) => Some(schema.type_def(*t).name.to_ascii_uppercase()),
                    _ => None,
                };
                if matches!(a.ty, AttrType::Entity(_) | AttrType::Aggregate(_)) {
                    return None;
                }
                let v = args.get(i)?;
                Some(Prop {
                    name: a.name.to_owned(),
                    values: Ok(vec![self.convert(v, ty.as_deref(), None)]),
                })
            })
            .collect()
    }

    /// Property value (normally typed, `IFCLABEL('x')`).
    fn typed(
        &self,
        v: &Value<'_>,
        unit: Option<&Entity<'m>>,
    ) -> Option<(Option<String>, Candidate)> {
        match v {
            Value::Typed(t, inner) => self.convert(inner, Some(&t.to_ascii_uppercase()), unit),
            other => self.convert(other, None, unit),
        }
    }

    /// IFC value → comparable value, in SI units when it is a measure.
    fn convert(
        &self,
        v: &Value<'_>,
        ty: Option<&str>,
        unit: Option<&Entity<'m>>,
    ) -> Option<(Option<String>, Candidate)> {
        let conv = || {
            unit.and_then(unit_conversion_to_si).or_else(|| {
                ty.and_then(measure_unit_type)
                    .and_then(|u| self.units.conversion(u))
            })
        };
        let ty_owned = ty.map(str::to_owned);
        let cand = match v {
            Value::Null | Value::Derived => return None,
            Value::Real(r) => Candidate::Real(conv().map_or(*r, |c| c.to_si(*r))),
            Value::Integer(i) => match conv() {
                Some(c) if !c.is_identity() => Candidate::Real(c.to_si(*i as f64)),
                _ => Candidate::Int(*i),
            },
            Value::String(s) => Candidate::Str(s.to_string()),
            Value::Enum("T") => Candidate::Bool(true),
            Value::Enum("F") => Candidate::Bool(false),
            // Unknown logical: does not count as a value.
            Value::Enum("U") => return None,
            Value::Enum(e) => Candidate::Str((*e).to_owned()),
            Value::Typed(t, inner) => {
                return self.convert(inner, Some(&t.to_ascii_uppercase()), unit);
            }
            _ => return None,
        };
        Some((ty_owned, cand))
    }

    // ------------------------------------------------------- classification

    fn classification(
        &self,
        e: &Entity<'m>,
        value: Option<&IdsValue>,
        system: Option<&IdsValue>,
    ) -> Outcome {
        let refs = self.classifications(e);
        if refs.is_empty() {
            return Outcome::Absent(t!("ids-why-no-classification").into());
        }
        let ok = refs.iter().any(|(sys, values)| {
            system.is_none_or(|s| sys.as_deref().is_some_and(|x| s.matches_str(x)))
                && value.is_none_or(|v| values.iter().any(|x| v.matches_str(x)))
        });
        if ok {
            return Outcome::Match;
        }
        let found: Vec<String> = refs
            .iter()
            .map(|(sys, values)| {
                format!(
                    "{} {}",
                    sys.as_deref().unwrap_or(t!("ids-no-system")),
                    values.first().map(String::as_str).unwrap_or("")
                )
                .trim()
                .to_owned()
            })
            .collect();
        let mut wanted = Vec::new();
        if let Some(s) = system {
            wanted.push(t!("ids-want-system", system = s.describe()));
        }
        if let Some(v) = value {
            wanted.push(t!("ids-want-code", code = v.describe()));
        }
        Outcome::Mismatch(self.why(|| {
            t!(
                "ids-why-classification",
                found = found.join(", "),
                want = wanted.join(&format!(" {} ", t!("and-word")))
            )
        }))
    }

    /// `(system, codes of the reference and its parents)`. Those of the
    /// occurrence replace those of the type in the same system.
    fn classifications(&self, e: &Entity<'m>) -> Vec<(Option<String>, Vec<String>)> {
        let of = |x: &Entity<'m>| -> Vec<(Option<String>, Vec<String>)> {
            let mut refs: Vec<Entity<'m>> = x
                .referrers_via_name("IfcRelAssociatesClassification", "RelatedObjects")
                .iter()
                .filter_map(|r| r.get_entity("RelatingClassification"))
                .collect();
            refs.extend(
                x.referrers_via_name("IfcExternalReferenceRelationship", "RelatedResourceObjects")
                    .iter()
                    .filter_map(|r| r.get_entity("RelatingReference"))
                    .filter(|r| r.is_a("IfcClassificationReference")),
            );
            refs.iter().map(classification_info).collect()
        };
        let mut out = of(e);
        if let Some(t) = type_object(e) {
            for (sys, values) in of(&t) {
                if !out.iter().any(|(s, _)| *s == sys) {
                    out.push((sys, values));
                }
            }
        }
        out
    }

    // ------------------------------------------------------------- material

    fn material(&self, e: &Entity<'m>, value: Option<&IdsValue>) -> Outcome {
        let mut rels: Vec<Entity<'m>> = e
            .referrers_via_name("IfcRelAssociatesMaterial", "RelatedObjects")
            .iter()
            .filter_map(|r| r.get_entity("RelatingMaterial"))
            .collect();
        if rels.is_empty()
            && let Some(t) = type_object(e)
        {
            rels = t
                .referrers_via_name("IfcRelAssociatesMaterial", "RelatedObjects")
                .iter()
                .filter_map(|r| r.get_entity("RelatingMaterial"))
                .collect();
        }
        if rels.is_empty() {
            return Outcome::Absent(t!("ids-why-no-material").into());
        }
        let Some(v) = value else {
            return Outcome::Match;
        };
        let (mut names, mut seen) = (Vec::new(), HashSet::new());
        for m in &rels {
            material_names(m, &mut names, &mut seen);
        }
        if names.iter().any(|n| v.matches_str(n)) {
            Outcome::Match
        } else {
            Outcome::Mismatch(self.why(|| {
                t!(
                    "ids-why-material",
                    found = names.join(", "),
                    want = v.describe()
                )
            }))
        }
    }

    // --------------------------------------------------------------- partOf

    fn part_of(&self, e: &Entity<'m>, f: &EntityFacet, relation: Option<&str>) -> Outcome {
        let rel = relation.map(|r| r.to_ascii_uppercase());
        let wants = |r: &str| rel.as_deref().is_none_or(|x| x.contains(r));
        let mut wholes: Vec<Entity<'m>> = Vec::new();
        if wants("IFCRELAGGREGATES") {
            walk(e, &mut wholes, |x| {
                self.parents_via(x, "IfcRelAggregates", "RelatedObjects", "RelatingObject")
            });
        }
        if wants("IFCRELNESTS") {
            walk(e, &mut wholes, |x| {
                self.parents_via(x, "IfcRelNests", "RelatedObjects", "RelatingObject")
            });
        }
        if wants("IFCRELASSIGNSTOGROUP") {
            wholes.extend(self.parents_via(
                e,
                "IfcRelAssignsToGroup",
                "RelatedObjects",
                "RelatingGroup",
            ));
        }
        if wants("IFCRELCONTAINEDINSPATIALSTRUCTURE") {
            // The direct container or, for parts of an assembly, that of the
            // assembly; then the structure above it (storey → building → site).
            let mut containers = Vec::new();
            let mut cur = Some(*e);
            // An aggregation cycle (malformed file) must not trap the loop.
            let mut visited = std::collections::HashSet::new();
            while let Some(x) = cur {
                if !visited.insert(x.id()) {
                    break;
                }
                containers = self.parents_via(
                    &x,
                    "IfcRelContainedInSpatialStructure",
                    "RelatedElements",
                    "RelatingStructure",
                );
                if !containers.is_empty() {
                    break;
                }
                cur = self
                    .parents_via(&x, "IfcRelAggregates", "RelatedObjects", "RelatingObject")
                    .into_iter()
                    .next();
            }
            for c in containers {
                wholes.push(c);
                walk(&c, &mut wholes, |x| {
                    self.parents_via(x, "IfcRelAggregates", "RelatedObjects", "RelatingObject")
                });
            }
        }
        if wants("IFCRELVOIDSELEMENT") || wants("IFCRELFILLSELEMENT") {
            let openings = self.parents_via(
                e,
                "IfcRelFillsElement",
                "RelatedBuildingElement",
                "RelatingOpeningElement",
            );
            for o in openings.iter().chain(std::iter::once(e)) {
                wholes.extend(self.parents_via(
                    o,
                    "IfcRelVoidsElement",
                    "RelatedOpeningElement",
                    "RelatingBuildingElement",
                ));
            }
            wholes.extend(openings);
        }
        if wholes.is_empty() {
            return Outcome::Absent(self.why(|| {
                t!(
                    "ids-why-not-part",
                    rel = relation.unwrap_or(t!("ids-no-relation"))
                )
            }));
        }
        if wholes
            .iter()
            .any(|w| matches!(self.entity(w, f), Outcome::Match))
        {
            return Outcome::Match;
        }
        let mut found: Vec<String> = wholes
            .iter()
            .map(|w| w.class().to_ascii_uppercase())
            .collect();
        found.sort_unstable();
        found.dedup();
        Outcome::Mismatch(self.why(|| {
            t!(
                "ids-why-part",
                found = found.join(", "),
                want = f.name.describe()
            )
        }))
    }
}

struct PropertySet {
    name: String,
    props: Vec<Prop>,
}

type TypedValue = (Option<String>, Candidate);

struct Prop {
    name: String,
    /// Values (with the IFC type) or the reason it cannot be checked.
    values: Result<Vec<Option<TypedValue>>, &'static str>,
}

enum AttrValue {
    Missing,
    Empty(&'static str),
    /// `None`: it exists, but is not a simple value (object, list, select).
    Present(Option<Candidate>),
}

fn attribute_value(v: &Value<'_>) -> AttrValue {
    match v {
        Value::Null | Value::Derived => AttrValue::Missing,
        Value::String(s) if s.is_empty() => AttrValue::Empty(t!("ids-attribute-blank")),
        Value::String(s) => AttrValue::Present(Some(Candidate::Str(s.to_string()))),
        Value::Integer(i) => AttrValue::Present(Some(Candidate::Int(*i))),
        Value::Real(r) => AttrValue::Present(Some(Candidate::Real(*r))),
        Value::Enum("T") => AttrValue::Present(Some(Candidate::Bool(true))),
        Value::Enum("F") => AttrValue::Present(Some(Candidate::Bool(false))),
        Value::Enum("U") => AttrValue::Empty(t!("ids-attribute-unknown")),
        Value::Enum(e) => AttrValue::Present(Some(Candidate::Str((*e).to_owned()))),
        Value::Binary(b) => AttrValue::Present(Some(Candidate::Str((*b).to_owned()))),
        Value::List(items) if items.is_empty() => AttrValue::Empty(t!("ids-attribute-empty-list")),
        Value::List(_) | Value::Ref(_) | Value::Typed(..) => AttrValue::Present(None),
    }
}

/// Type object (`IfcRelDefinesByType`) of an occurrence.
fn type_object<'m>(e: &Entity<'m>) -> Option<Entity<'m>> {
    e.referrers_via_name("IfcRelDefinesByType", "RelatedObjects")
        .first()
        .and_then(|r| r.get_entity("RelatingType"))
}

/// Its own `PredefinedType`. When it is `USERDEFINED`, accepts both the user's
/// text (`ObjectType`/`ElementType`/`ProcessType`) and the word `USERDEFINED`
/// itself.
fn own_predefined(e: &Entity<'_>) -> Vec<String> {
    let pdt = e.get_enum("PredefinedType");
    match pdt {
        Some("USERDEFINED") | None => {
            let mut out = Vec::new();
            for attr in ["ObjectType", "ElementType", "ProcessType"] {
                if let Some(s) = e.get_str(attr).filter(|s| !s.is_empty()) {
                    out.push(s);
                    break;
                }
            }
            if let Some(p) = pdt
                && !out.iter().any(|s| s == p)
            {
                out.push(p.to_owned());
            }
            out
        }
        Some(p) => vec![p.to_owned()],
    }
}

/// Effective predefined types: those of the type, if set (and not
/// `NOTDEFINED`); otherwise, those of the occurrence.
fn predefined_types(e: &Entity<'_>) -> Vec<String> {
    if let Some(t) = type_object(e) {
        let p = own_predefined(&t);
        if !p.is_empty() && !(p.len() == 1 && p[0] == "NOTDEFINED") {
            return p;
        }
    }
    own_predefined(e)
}

/// Walks up a relationship to the top, collecting the parents.
fn walk<'m>(
    e: &Entity<'m>,
    out: &mut Vec<Entity<'m>>,
    step: impl Fn(&Entity<'m>) -> Vec<Entity<'m>>,
) {
    let mut frontier = step(e);
    let mut guard = 0;
    while let Some(p) = frontier.pop() {
        guard += 1;
        if guard > 10_000 || out.iter().any(|o| o.id() == p.id()) {
            continue;
        }
        frontier.extend(step(&p));
        out.push(p);
    }
}

fn classification_info(c: &Entity<'_>) -> (Option<String>, Vec<String>) {
    if c.is_a("IfcClassification") {
        return (c.get_str("Name"), Vec::new());
    }
    let mut values = Vec::new();
    let mut system = None;
    let mut cur = Some(*c);
    let mut guard = 0;
    while let Some(r) = cur {
        guard += 1;
        if guard > 100 {
            break;
        }
        if let Some(code) = r
            .get_str("Identification")
            .or_else(|| r.get_str("ItemReference"))
        {
            values.push(code);
        }
        cur = match r.get_entity("ReferencedSource") {
            Some(p) if p.is_a("IfcClassificationReference") => Some(p),
            Some(p) if p.is_a("IfcClassification") => {
                system = p.get_str("Name");
                None
            }
            _ => None,
        };
    }
    (system, values)
}

/// Materials, layers and sets read for one element.
const MAX_MATERIALS: usize = 1_000;

/// Names and categories of a material, set or set usage.
fn material_names(m: &Entity<'_>, out: &mut Vec<String>, seen: &mut HashSet<EntityId>) {
    // In a malformed file a list can contain itself, or be nested without end.
    if seen.len() > MAX_MATERIALS || !seen.insert(m.id()) {
        return;
    }
    let mut push = |s: Option<String>| {
        if let Some(s) = s.filter(|s| !s.is_empty()) {
            out.push(s);
        }
    };
    if m.is_a("IfcMaterial") {
        push(m.get_str("Name"));
        push(m.get_str("Category"));
        return;
    }
    for attr in ["Name", "Category", "LayerSetName"] {
        push(m.get_str(attr));
    }
    for attr in ["Material", "ForLayerSet", "ForProfileSet"] {
        if let Some(x) = m.get_entity(attr) {
            material_names(&x, out, seen);
        }
    }
    for attr in [
        "Materials",
        "MaterialLayers",
        "MaterialProfiles",
        "MaterialConstituents",
    ] {
        for x in m.get_entities(attr) {
            material_names(&x, out, seen);
        }
    }
}
