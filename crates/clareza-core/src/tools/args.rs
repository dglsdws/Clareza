//! The arguments of a tool, read and checked.

use super::*;

pub(super) type Args = Map<String, Value>;

#[derive(Deserialize)]
pub(super) struct ConditionArgs {
    pub(super) field: Option<String>,
    pub(super) set: Option<String>,
    pub(super) property: Option<String>,
    pub(super) op: Option<Op>,
    #[serde(default)]
    pub(super) value: Value,
    #[serde(flatten)]
    pub(super) others: Args,
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct SearchArgs {
    pub(super) text: String,
    pub(super) conditions: Vec<ConditionArgs>,
    pub(super) any: bool,
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct Point {
    pub(super) x: Option<f64>,
    pub(super) y: Option<f64>,
    pub(super) z: Option<f64>,
}

impl Point {
    pub(super) fn array(&self) -> [Option<f64>; 3] {
        [self.x, self.y, self.z]
    }
}

pub(super) fn read<T: DeserializeOwned>(args: Args) -> Result<T, String> {
    serde_json::from_value(Value::Object(args)).map_err(|e| t!("mcp-args", e = e))
}

/// Takes out an argument; `null` is the same as not having been sent.
pub(super) fn take<T: DeserializeOwned>(args: &mut Args, name: &str) -> Result<Option<T>, String> {
    match args.remove(name) {
        None => Ok(None),
        Some(v) => serde_json::from_value(v).map_err(|e| format!("{name}: {e}")),
    }
}

pub(super) fn take_page(args: &mut Args, asker: Asker) -> Result<Page, String> {
    let limit: Option<usize> = take(args, "limit")?;
    let offset = take(args, "offset")?.unwrap_or_default();
    Ok(match asker {
        Asker::Ai => Page {
            offset,
            limit: limit.unwrap_or(Page::default().limit).clamp(1, Page::MAX),
            whole: false,
        },
        Asker::Script => Page {
            offset,
            limit: limit.unwrap_or(Page::WHOLE.limit),
            whole: true,
        },
    })
}

/// The entities a question is about: cited, or all those of a class.
pub(super) fn take_chosen(args: &mut Args) -> Result<Chosen, String> {
    let elements: Vec<String> = take(args, "elements")?.unwrap_or_default();
    let class: Option<String> = take(args, "class")?;
    let model: Option<String> = take(args, "model")?;
    if elements.is_empty() == class.is_none() {
        return Err(t!("data-elements-or-class").into());
    }
    Ok(Chosen {
        refs: refs(elements, model.clone()),
        class,
        model,
    })
}

pub(super) fn column(
    field: Option<String>,
    set: Option<String>,
    property: Option<String>,
) -> Result<Column, String> {
    match (field, property) {
        (None, Some(prop)) => Ok(Column::Prop { pset: set, prop }),
        (Some(_), None) if set.is_some() => Err(t!("mcp-set-alone").into()),
        (Some(f), None) => pick(&FIELDS, "field", &f),
        _ => Err(t!("mcp-field-or-property").into()),
    }
}

/// One side of a clash test.
#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct SideArgs {
    pub(super) disciplines: Vec<String>,
    pub(super) models: Vec<String>,
    pub(super) systems: Vec<String>,
    pub(super) classes: Vec<String>,
    pub(super) storeys: Vec<String>,
}

pub(super) fn discipline(argument: &str, wanted: &str) -> Result<Discipline, String> {
    Discipline::named(wanted).ok_or_else(|| {
        let all = Discipline::ALL.map(Discipline::label);
        t!(
            "mcp-no-discipline",
            name = argument,
            d = wanted,
            all = all.join(", ")
        )
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct DisciplineArgs {
    pub(super) model: String,
    pub(super) discipline: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct AdjustArgs {
    pub(super) model: String,
    pub(super) east: Option<f64>,
    pub(super) north: Option<f64>,
    pub(super) height: Option<f64>,
    pub(super) rotation: Option<f64>,
    pub(super) axes_of: Option<String>,
    #[serde(default)]
    pub(super) points: Vec<PairArgs>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct PairArgs {
    pub(super) from: [f64; 3],
    pub(super) to: [f64; 3],
}

pub(super) fn take_side(args: &mut Args, name: &str) -> Result<Option<SetFilter>, String> {
    let Some(s) = take::<SideArgs>(args, name)? else {
        return Ok(None);
    };
    let known = |d: &String| discipline(name, d);
    Ok(Some(SetFilter {
        disciplines: s.disciplines.iter().map(known).collect::<Result<_, _>>()?,
        models: s.models,
        systems: s.systems,
        classes: s.classes,
        storeys: s.storeys,
    }))
}

/// Conditions of a rule.
pub(super) fn take_filter(args: &mut Args, name: &str) -> Result<Option<Filter>, String> {
    let Some(s) = take::<SearchArgs>(args, name)? else {
        return Ok(None);
    };
    if !s.text.is_empty() {
        return Err(t!("mcp-only-conditions", name = name));
    }
    Ok(Some(s.search()?.filter))
}

pub(super) fn take_space(args: &mut Args) -> Result<Option<Space>, String> {
    const KNOWN: [&str; 9] = [
        "around",
        "sides",
        "access",
        "access_width",
        "access_height",
        "above",
        "below",
        "skip_connected",
        "ignore",
    ];
    let Some(mut space) = take::<Args>(args, "space")? else {
        return Ok(None);
    };
    if let Some(k) = space.keys().find(|k| !KNOWN.contains(&k.as_str())) {
        return Err(t!("mcp-space-unknown", k = k, known = KNOWN.join(", ")));
    }
    let ignore = take_filter(&mut space, "ignore")?.unwrap_or_default();
    // A null value is the same as not having been sent.
    space.retain(|_, v| !v.is_null());
    let space: Space =
        serde_json::from_value(Value::Object(space)).map_err(|e| format!("space: {e}"))?;
    if !(1..=4).contains(&space.sides) {
        return Err(t!("mcp-space-sides").into());
    }
    Ok(Some(Space { ignore, ..space }))
}

pub(super) fn take_cleaning(args: &mut Args) -> Result<Asked, String> {
    let only_ids = take_flag(args, "only_ids")?;
    let policy = IdsPolicy {
        uncovered_elements: take_flag(args, "ids_all_elements")?,
        quantities: take_flag(args, "ids_quantities")?,
    };
    if !only_ids && policy != IdsPolicy::default() {
        return Err(t!("mcp-cleaning-ids-first").into());
    }
    let mut options = CleanOptions {
        empty_storeys: take_flag(args, "empty_storeys")?,
        only_ids: only_ids.then_some(policy),
        ..CleanOptions::default()
    };
    for name in take::<Vec<String>>(args, "keep")?.unwrap_or_default() {
        *clean::item(&mut options, &name)
            .ok_or_else(|| t!("mcp-keep-options", names = clean::ITEMS.join(", ")))? = false;
    }
    Ok(Asked {
        model: take(args, "model")?,
        options,
        sets: take(args, "sets")?.unwrap_or_default(),
    })
}

pub(super) fn take_file(args: &mut Args) -> Result<Exported, String> {
    let what: String = take(args, "what")?.ok_or_else(|| t!("mcp-missing", name = "what"))?;
    let out = match what.as_str() {
        "report" => {
            let level: Option<String> = take(args, "level")?;
            let parts: Vec<String> = take(args, "sections")?.unwrap_or_default();
            let parts = parts.iter().map(|p| pick(&PARTS, "sections", p));
            Exported::Report(ReportAsk {
                level: level.map(|l| pick(&LEVELS, "level", &l)).transpose()?,
                parts: parts.collect::<Result<_, _>>()?,
            })
        }
        "issues" => {
            let bcf: Option<String> = take(args, "bcf")?;
            Exported::Issues {
                guids: take(args, "issues")?,
                v3: match bcf.as_deref() {
                    None | Some("2.1") => false,
                    Some("3.0") => true,
                    Some(_) => return Err(t!("mcp-bcf-version").into()),
                },
            }
        }
        "elements" => Exported::Elements {
            target: take_target(args)?,
            columns: take(args, "columns")?.unwrap_or_default(),
        },
        "changes" => Exported::Changes,
        "rules" => Exported::Rules(take(args, "group")?),
        "cleaned" => {
            let mut asked: Args = take(args, "clean")?.unwrap_or_default();
            let out = take_cleaning(&mut asked)?;
            if let Some(k) = asked.keys().next() {
                return Err(t!("mcp-not-valid-for", k = k, what = what));
            }
            Exported::Cleaned(Box::new(out))
        }
        _ => return Err(t!("mcp-what-options", names = EXPORTS.join(", "))),
    };
    args.retain(|_, v| !v.is_null());
    match args.keys().next() {
        Some(k) => Err(t!("mcp-not-valid-for", k = k, what = what)),
        None => Ok(out),
    }
}

pub(super) fn take_value(args: &mut Args) -> Result<Option<PropScalar>, String> {
    take::<Value>(args, "value")?.map(scalar).transpose()
}

pub(super) fn scalar(value: Value) -> Result<PropScalar, String> {
    Ok(match value {
        Value::Bool(b) => PropScalar::Bool(b),
        Value::String(s) => PropScalar::String(s),
        Value::Number(n) => match (n.as_i64(), n.as_f64()) {
            (Some(i), _) => PropScalar::Integer(i),
            (None, Some(r)) => PropScalar::Real(r),
            _ => return Err(t!("mcp-value-range", n = n)),
        },
        _ => return Err(t!("mcp-value-kind").into()),
    })
}

/// Fields of a role or address: `null` clears one, and a list has several
/// texts.
pub(super) fn take_values(args: &mut Args) -> Result<Vec<(String, PropScalar)>, String> {
    let all: Args = take(args, "values")?.unwrap_or_default();
    let read = |v| match v {
        Value::Null => Ok(PropScalar::Null),
        Value::Array(items) => {
            let texts = items.into_iter().map(|v| match v {
                Value::String(s) => Ok(s),
                _ => Err(t!("mcp-value-kind").to_owned()),
            });
            let texts: Vec<String> = texts.collect::<Result<_, _>>()?;
            Ok(PropScalar::String(texts.join("\n")))
        }
        v => scalar(v),
    };
    (all.into_iter())
        .map(|(name, v)| Ok((name, read(v)?)))
        .collect()
}

/// What a change is called, for the person.
pub(super) fn take_title(args: &mut Args, asker: Asker, default: &str) -> Result<String, String> {
    let title: Option<String> = take(args, "title")?;
    let title = match asker {
        Asker::Ai => title.ok_or_else(|| t!("mcp-missing", name = "title"))?,
        Asker::Script => title.unwrap_or_else(|| default.into()),
    };
    let title = one_line(&title, MAX_TITLE);
    match title.is_empty() {
        true => Err(t!("mcp-missing", name = "title")),
        false => Ok(title),
    }
}

/// One change of `edit_model`.
pub(super) fn take_change(mut args: Args) -> Result<ModelChange, String> {
    let target = need(take_target(&mut args)?)?;
    let field: String =
        take(&mut args, "field")?.ok_or_else(|| t!("mcp-missing", name = "field"))?;
    let on_type = take_flag(&mut args, "on_type")?;
    if on_type && !matches!(&*field, "attribute" | "property") {
        return Err(t!("mcp-not-valid-for", k = "on_type", what = field));
    }
    let remove = take_flag(&mut args, "remove")?;
    let mut some = |name: &str| -> Result<Option<String>, String> {
        let text: Option<String> = take(&mut args, name)?;
        Ok(text.map(|t| t.trim().to_owned()).filter(|t| !t.is_empty()))
    };
    let (set, name, ifc_type) = (some("set")?, some("name")?, some("type")?);
    let (category, part) = (some("category")?, some("part")?);
    let (add, everywhere) = (
        take_flag(&mut args, "add")?,
        take_flag(&mut args, "whole_file")?,
    );
    let values = take_values(&mut args)?;
    let value = take_value(&mut args)?;
    args.retain(|_, v| !v.is_null());
    if let Some(k) = args.keys().next() {
        return Err(t!("mcp-change-unknown", k = k));
    }
    let lacks = |what: &str| t!("mcp-field-lacks", field = field, what = what);
    let text = |v: Option<PropScalar>| match v {
        Some(PropScalar::String(s)) => Some(s.trim().to_owned()).filter(|s| !s.is_empty()),
        Some(PropScalar::Integer(i)) => Some(i.to_string()),
        Some(PropScalar::Real(r)) => Some(r.to_string()),
        _ => None,
    };
    // What is not used would be ignored without anyone knowing.
    let unused = |all: &[(&str, bool)]| match all.iter().find(|(_, came)| *came) {
        Some((k, _)) => Err(t!("mcp-not-valid-here", k = k, field = field)),
        None => Ok(()),
    };
    let (has_set, has_type, has_value) = (set.is_some(), ifc_type.is_some(), value.is_some());
    if field != "property" {
        unused(&[("type", has_type)])?;
    }
    let class = match &*field {
        "role" => Some("IfcActorRole"),
        "postal_address" => Some("IfcPostalAddress"),
        "telecom_address" => Some("IfcTelecomAddress"),
        _ => None,
    };
    if class.is_none() {
        unused(&[("part", part.is_some())])?;
        if field != "coordinates" {
            unused(&[("values", !values.is_empty())])?;
        }
    }
    if field != "material" || remove {
        unused(&[
            ("category", category.is_some()),
            ("add", add),
            ("whole_file", everywhere),
        ])?;
    }
    let field = match (&*field, remove) {
        ("role" | "postal_address" | "telecom_address", _) => {
            unused(&[
                ("set", has_set),
                ("name", name.is_some()),
                ("value", has_value),
                ("values", remove && !values.is_empty()),
            ])?;
            let class = class.unwrap_or_default().to_owned();
            match remove {
                true => Field::RemovePart {
                    class,
                    part: part.ok_or_else(|| lacks("part"))?,
                },
                false if values.is_empty() => return Err(lacks("values")),
                false => Field::Part {
                    class,
                    part,
                    values,
                },
            }
        }
        ("coordinates", false) => {
            unused(&[
                ("set", has_set),
                ("name", name.is_some()),
                ("value", has_value),
            ])?;
            if values.is_empty() {
                return Err(lacks("values"));
            }
            Field::Coordinates(values)
        }
        ("position", _) => {
            unused(&[
                ("set", has_set),
                ("name", name.is_some()),
                ("value", has_value),
                ("remove", remove),
            ])?;
            Field::Position
        }
        ("attribute" | "address" | "header", _) => {
            unused(&[("set", has_set), ("value", remove && has_value)])?;
            let name = name.ok_or_else(|| lacks("name"))?;
            let value = match remove {
                true => PropScalar::Null,
                false => value.ok_or_else(|| lacks(t!("mcp-value-or-remove")))?,
            };
            match &*field {
                "address" => Field::Address { name, value },
                "header" => Field::Header { name, value },
                _ => Field::Attribute { name, value },
            }
        }
        ("property", false) => Field::Property {
            set: set.ok_or_else(|| lacks("set"))?,
            name: name.ok_or_else(|| lacks("name"))?,
            value: value.ok_or_else(|| lacks(t!("mcp-value-or-remove")))?,
            ifc_type,
        },
        ("property", true) => {
            unused(&[("type", has_type), ("value", has_value)])?;
            Field::RemoveProperty {
                set: set.ok_or_else(|| lacks("set"))?,
                name,
            }
        }
        ("classification", false) => Field::Classification {
            system: set,
            code: text(value).ok_or_else(|| lacks("value"))?,
            name,
        },
        ("classification", true) => {
            unused(&[("name", name.is_some())])?;
            Field::RemoveClassification {
                system: set,
                code: text(value),
            }
        }
        ("class", false) => {
            unused(&[("set", has_set)])?;
            Field::Class {
                class: text(value).ok_or_else(|| lacks("value"))?,
                predefined: name,
            }
        }
        ("material", true) => {
            unused(&[("set", has_set), ("value", has_value)])?;
            Field::RemoveMaterial(name)
        }
        ("material", false) => {
            unused(&[("set", has_set)])?;
            let new = text(value);
            match name {
                Some(from) => {
                    unused(&[("add", add)])?;
                    if new.is_none() && category.is_none() {
                        return Err(lacks("value"));
                    }
                    Field::ChangeMaterial {
                        from,
                        name: new,
                        category,
                        everywhere,
                    }
                }
                None => {
                    unused(&[("whole_file", everywhere)])?;
                    Field::Material {
                        name: new.ok_or_else(|| lacks("value"))?,
                        category,
                        add,
                    }
                }
            }
        }
        ("container" | "system", _) => {
            unused(&[("set", has_set), ("name", name.is_some())])?;
            let value = text(value).ok_or_else(|| lacks("value"));
            match (&*field, remove) {
                ("system", true) => Field::RemoveSystem(value?),
                ("system", false) => Field::System(value?),
                ("container", false) => Field::Container(value?),
                _ => return Err(t!("mcp-not-valid-for", k = "remove", what = field)),
            }
        }
        ("class", true) => return Err(t!("mcp-not-valid-for", k = "remove", what = field)),
        _ => return Err(t!("mcp-field-options", names = CHANGED.join(", "))),
    };
    Ok(ModelChange {
        target,
        on_type,
        field,
    })
}

pub(super) fn take_flag(args: &mut Args, name: &str) -> Result<bool, String> {
    Ok(take(args, name)?.unwrap_or_default())
}

pub(super) fn take_ids(args: &mut Args, asker: Asker) -> Result<Option<Vec<u32>>, String> {
    let ids: Option<Vec<u32>> = take(args, "clashes")?;
    if asker == Asker::Ai && ids.as_ref().is_some_and(|c| c.len() > MAX_CLASHES) {
        return Err(t!("mcp-clashes-limit", max = MAX_CLASHES));
    }
    Ok(ids)
}

pub(super) fn take_issue(args: &mut Args) -> Result<IssueFields, String> {
    Ok(IssueFields {
        title: take(args, "title")?,
        description: take(args, "description")?,
        kind: take(args, "type")?,
        status: take(args, "status")?,
        priority: take(args, "priority")?,
        due: take(args, "due")?,
        assigned_to: take(args, "assigned_to")?,
        labels: take(args, "labels")?,
    })
}

impl SearchArgs {
    pub(super) fn search(self) -> Result<Search, String> {
        if self.conditions.len() > MAX_CONDITIONS {
            return Err(t!("mcp-conditions-limit", max = MAX_CONDITIONS));
        }
        let conditions: Result<_, String> = (self.conditions.into_iter())
            .map(|c| {
                if let Some(name) = c.others.keys().next() {
                    return Err(t!("mcp-condition-unknown", name = name));
                }
                Ok(Condition {
                    column: column(c.field, c.set, c.property)?,
                    op: c.op.unwrap_or(Op::Equals),
                    // An unquoted number or true/false counts as text.
                    value: match c.value {
                        Value::Null => String::new(),
                        Value::String(s) => s,
                        v @ (Value::Number(_) | Value::Bool(_)) => v.to_string(),
                        _ => return Err(t!("mcp-condition-text").into()),
                    },
                })
            })
            .collect();
        Ok(Search {
            text: self.text,
            filter: Filter {
                conditions: conditions?,
                any: self.any,
            },
        })
    }
}

pub(super) fn take_show(args: &mut Args) -> Result<Vec<String>, String> {
    let show: Vec<String> = take(args, "show")?.unwrap_or_default();
    if show.len() > MAX_SHOW {
        return Err(t!("mcp-show-limit", max = MAX_SHOW));
    }
    Ok(show)
}

/// How much work it is to find what is meant.
pub(super) fn effort(target: &Target) -> usize {
    match target {
        Target::Refs(_) => 0,
        Target::Search(s) => s.filter.conditions.len().max(1),
        _ => 1,
    }
}

pub(super) fn refs(elements: Vec<String>, model: Option<String>) -> Vec<ElementRef> {
    (elements.into_iter())
        .map(|element| ElementRef {
            element,
            model: model.clone(),
        })
        .collect()
}

/// Takes from the arguments which elements are meant.
pub(super) fn take_target(args: &mut Args) -> Result<Option<Target>, String> {
    let model: Option<String> = take(args, "model")?;
    let elements: Option<Vec<String>> = take(args, "elements")?;
    if model.is_some() && elements.is_none() {
        return Err(t!("mcp-model-alone").into());
    }
    let mut found = Vec::new();
    if let Some(e) = elements {
        found.push(Target::Refs(refs(e, model)));
    }
    if let Some(s) = take::<SearchArgs>(args, "search")? {
        let search = s.search()?;
        if search == Search::default() {
            return Err(t!("mcp-search-empty").into());
        }
        found.push(Target::Search(search));
    }
    if let Some(s) = take::<Section>(args, "problems")? {
        found.push(Target::Problems(s));
    }
    if take::<bool>(args, "selection")? == Some(true) {
        found.push(Target::Selection);
    }
    if found.len() > 1 {
        return Err(t!("mcp-one-way").into());
    }
    Ok(found.pop())
}

pub(super) fn need(target: Option<Target>) -> Result<Target, String> {
    target.ok_or_else(|| t!("mcp-say-which").into())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct InformationArgs {
    pub(super) set: String,
    #[serde(default)]
    pub(super) name: String,
}

pub(super) fn take_information(
    args: &mut Args,
    name: &str,
) -> Result<Vec<(String, String)>, String> {
    let all: Vec<InformationArgs> = take(args, name)?.unwrap_or_default();
    if all.iter().any(|i| i.set.trim().is_empty()) {
        return Err(t!("mcp-missing", name = "set"));
    }
    Ok(all.into_iter().map(|i| (i.set, i.name)).collect())
}
