//! Data table: fixed and property columns, filters combined with AND/OR,
//! sorting and export (CSV/XLSX). No UI: the screen is in `app/table_ui.rs`.

use clareza_i18n::t;
use std::borrow::Cow;
use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::path::Path;

use clareza_model::display::{self, Kind, convert, known_unit, quantity, typed_quantity};
use clareza_model::{Measure, decimal_mark, logical};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use crate::actions::is_hidden;
use crate::index::{ElementIndex, ElementRecord};
use crate::naming::{self, Pattern};
use crate::rooms::RoomField;

/// Names of the measures in session and rule files.
#[derive(Serialize, Deserialize)]
#[serde(remote = "Measure", rename_all = "snake_case")]
enum MeasureName {
    Width,
    Height,
    Length,
    Thickness,
    Area,
    Volume,
}

/// How the unit chosen for a measure is saved.
pub fn measure_key(m: Measure) -> &'static str {
    match m {
        Measure::Width => "width",
        Measure::Height => "height",
        Measure::Length => "length",
        Measure::Thickness => "thickness",
        Measure::Area => "area",
        Measure::Volume => "volume",
    }
}

pub fn measure_label(m: Measure) -> &'static str {
    match m {
        Measure::Width => t!("measure-width"),
        Measure::Height => t!("measure-height"),
        Measure::Length => t!("measure-length"),
        Measure::Thickness => t!("measure-thickness"),
        Measure::Area => t!("measure-area"),
        Measure::Volume => t!("measure-volume"),
    }
}

/// Table column.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Column {
    Class,
    Name,
    Type,
    Storey,
    Model,
    System,
    Guid,
    /// Is there anything to show in 3D?
    Geometry,
    /// Measure stated in the IFC or, failing that, taken from the mesh.
    Measure(#[serde(with = "MeasureName")] Measure),
    /// Space data, partly inferred.
    Room(RoomField),
    /// Property or quantity. Without `pset`, the first one with that name in
    /// any set counts (`LoadBearing` is in `Pset_WallCommon`,
    /// `Pset_BeamCommon`…).
    Prop {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pset: Option<String>,
        prop: String,
    },
}

impl Column {
    pub const FIXED: [Column; 8] = [
        Column::Class,
        Column::Name,
        Column::Type,
        Column::Storey,
        Column::Model,
        Column::System,
        Column::Guid,
        Column::Geometry,
    ];

    /// Short title (header).
    pub fn title(&self) -> &str {
        match self {
            Column::Class => t!("class"),
            Column::Name => t!("name"),
            Column::Type => t!("type"),
            Column::Storey => t!("storey"),
            Column::Model => t!("model"),
            Column::System => t!("system"),
            Column::Guid => "GlobalId",
            Column::Geometry => t!("geometry"),
            Column::Measure(m) => measure_label(*m),
            Column::Room(f) => f.label(),
            Column::Prop { prop, .. } => prop,
        }
    }

    /// Full title, with the property set.
    pub fn full_title(&self) -> String {
        match self {
            Column::Prop {
                pset: Some(s),
                prop,
            } => format!("{s}.{prop}"),
            Column::Prop { pset: None, prop } => t!("table-any-pset", prop = prop),
            _ => self.title().to_owned(),
        }
    }

    /// What the column means, when the title is not enough.
    pub fn hint(&self) -> Option<&'static str> {
        match self {
            Column::Room(f) => Some(f.hint()),
            _ => None,
        }
    }

    /// Where the measure or the space data came from; `None` in the other
    /// columns.
    pub fn origin<'a>(&self, rec: &'a ElementRecord) -> Option<&'a str> {
        match self {
            Column::Measure(m) => rec.dimension(*m).map(|d| d.origin()),
            Column::Room(f) => rec.room_fact(*f).map(|r| r.origin),
            _ => None,
        }
    }

    /// The columns where the value may not be in the IFC.
    pub fn has_origin(&self) -> bool {
        matches!(self, Column::Measure(_) | Column::Room(_))
    }

    /// Was this element's value measured or derived rather than read from the
    /// IFC?
    pub fn is_derived(&self, rec: &ElementRecord) -> bool {
        match self {
            Column::Measure(m) => rec.dimension(*m).is_some_and(|d| d.source.is_none()),
            Column::Room(f) => rec.room_fact(*f).is_some_and(|r| r.deduced),
            _ => false,
        }
    }

    /// The column value for an element; empty if it does not have the data.
    pub fn value<'a>(&self, rec: &'a ElementRecord, model: &'a str) -> Cow<'a, str> {
        Cow::Borrowed(match self {
            Column::Class => &rec.class,
            Column::Name => &rec.name,
            Column::Type => &rec.type_name,
            Column::Storey => &rec.storey,
            Column::Model => model,
            Column::System if rec.systems.len() > 1 => {
                return Cow::Owned(rec.systems.join(", "));
            }
            Column::System => rec.systems.first().map_or("", String::as_str),
            Column::Guid => &rec.guid,
            Column::Geometry => rec.shape.label(),
            Column::Measure(m) => rec.dimension(*m).map_or("", |d| d.text.as_str()),
            Column::Room(f) => rec.room_fact(*f).map_or("", |r| r.text.as_str()),
            Column::Prop { .. } => match self.measure(rec) {
                Some((set, name, v)) => {
                    return display::as_ratio(set, name, v).map_or(Cow::Borrowed(v), Cow::Owned);
                }
                None => "",
            },
        })
    }

    /// Where the unit of the cell is chosen (set and name) and its text.
    fn measure<'a>(&self, rec: &'a ElementRecord) -> Option<(&'a str, &'a str, &'a str)> {
        match self {
            Column::Measure(m) => Some(("", measure_key(*m), &rec.dimension(*m)?.text)),
            Column::Room(f) => Some(("", f.key(), &rec.room_fact(*f)?.text)),
            Column::Prop { pset, prop } => rec
                .props
                .iter()
                .find(|(s, p, _)| p == prop && pset.as_ref().is_none_or(|x| x == s))
                .map(|(s, p, v)| (s.as_str(), p.as_str(), v.as_str())),
            _ => None,
        }
    }

    /// The value as it is read on screen, in the chosen unit.
    pub fn shown<'a>(&self, rec: &'a ElementRecord, model: &'a str) -> Cow<'a, str> {
        match self.measure(rec) {
            Some((set, name, v)) => display::show(set, name, v),
            None => self.value(rec, model),
        }
    }

    /// The same without rounding, for a filter to find the element again.
    pub fn exact(&self, rec: &ElementRecord, model: &str) -> String {
        match self.measure(rec) {
            Some((set, name, _)) => display::exact_text(set, name, &self.value(rec, model)),
            None => self.value(rec, model).into_owned(),
        }
    }

    /// Sets and names whose unit this column shows: "any Pset" has several.
    pub fn unit_keys(&self, index: &ElementIndex) -> Vec<(String, String)> {
        match self {
            Column::Measure(m) => vec![(String::new(), measure_key(*m).into())],
            Column::Room(f) => vec![(String::new(), f.key().into())],
            Column::Prop {
                pset: Some(s),
                prop,
            } => vec![(s.clone(), prop.clone())],
            Column::Prop { pset: None, prop } => (index.pset_keys.iter())
                .filter(|(_, p)| p == prop)
                .cloned()
                .collect(),
            _ => Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Op {
    Equals,
    NotEquals,
    Contains,
    NotContains,
    Follows,
    NotFollows,
    Greater,
    AtLeast,
    Less,
    AtMost,
    Filled,
    Empty,
}

impl Op {
    pub const ALL: [Op; 12] = [
        Op::Equals,
        Op::NotEquals,
        Op::Contains,
        Op::NotContains,
        Op::Follows,
        Op::NotFollows,
        Op::Greater,
        Op::AtLeast,
        Op::Less,
        Op::AtMost,
        Op::Filled,
        Op::Empty,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Op::Equals => t!("op-equals"),
            Op::NotEquals => t!("op-not-equals"),
            Op::Contains => t!("op-contains"),
            Op::NotContains => t!("op-not-contains"),
            Op::Follows => t!("op-follows"),
            Op::NotFollows => t!("op-not-follows"),
            Op::Greater => t!("op-greater"),
            Op::AtLeast => t!("op-at-least"),
            Op::Less => t!("op-less"),
            Op::AtMost => t!("op-at-most"),
            Op::Filled => t!("op-filled"),
            Op::Empty => t!("op-empty"),
        }
    }

    pub fn needs_value(self) -> bool {
        !matches!(self, Op::Filled | Op::Empty)
    }

    /// The value is a name pattern.
    pub fn is_pattern(self) -> bool {
        matches!(self, Op::Follows | Op::NotFollows)
    }
}

/// A table filter.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Condition {
    pub column: Column,
    pub op: Op,
    #[serde(default)]
    pub value: String,
}

impl Condition {
    /// A filter with no value yet, or with a half-written pattern, filters
    /// nothing.
    pub fn is_complete(&self) -> bool {
        match self.op {
            op if op.is_pattern() => self.pattern().is_ok(),
            op => !op.needs_value() || !self.value.trim().is_empty(),
        }
    }

    pub fn pattern(&self) -> Result<Pattern, String> {
        Pattern::parse(&self.value)
    }

    /// Where the value stops following the pattern; `None` if it follows it.
    pub fn off_pattern(&self, cell: &str) -> Option<String> {
        // Whoever writes the pattern for a file name does not think about the
        // extension.
        let name = match self.column {
            Column::Model => naming::stem(cell),
            _ => cell,
        };
        match self.pattern() {
            Ok(p) => p.check(name).err(),
            Err(e) => Some(e),
        }
    }

    /// With no data, "is not equal to" and "does not contain" are true;
    /// "greater" and "less" require a number on both sides.
    pub fn matches(&self, cell: &str) -> bool {
        let want = self.value.trim();
        match self.op {
            Op::Filled => !cell.trim().is_empty(),
            Op::Empty => cell.trim().is_empty(),
            Op::Equals => same_value(cell, want),
            Op::NotEquals => !same_value(cell, want),
            Op::Contains => contains(cell, want),
            Op::NotContains => !contains(cell, want),
            Op::Follows => self.off_pattern(cell).is_none(),
            Op::NotFollows => self.off_pattern(cell).is_some(),
            Op::Greater => compare_numbers(cell, want) == Some(Ordering::Greater),
            Op::Less => compare_numbers(cell, want) == Some(Ordering::Less),
            Op::AtLeast => compare_numbers(cell, want).is_some_and(Ordering::is_ge),
            Op::AtMost => compare_numbers(cell, want).is_some_and(Ordering::is_le),
        }
    }

    /// Unit of the typed value, if it is a number (empty: no unit).
    pub fn value_unit(&self) -> Option<&str> {
        typed_quantity(&self.value).map(|q| q.unit)
    }

    /// The value as displayed: a measure, with the language's decimal mark.
    pub fn shown_value(&self) -> String {
        let text = self.value.trim();
        let measure = match self.op {
            Op::Greater | Op::AtLeast | Op::Less | Op::AtMost => self.value_unit().is_some(),
            Op::Equals | Op::NotEquals => self.value_unit().is_some_and(|u| !u.is_empty()),
            _ => false,
        };
        match measure {
            true => decimal_mark(text),
            false => text.to_owned(),
        }
    }

    /// Completes a number typed without a unit with the one on screen, so that
    /// the filter means the same on any computer. `values`: those of the
    /// column. With several units and none chosen, each value keeps its own.
    pub fn complete_unit(&mut self, keys: &[(String, String)], values: &[(String, usize)]) {
        let equality = matches!(self.op, Op::Equals | Op::NotEquals);
        let Some((set, name)) = keys.first() else {
            return;
        };
        if !(self.op.is_numeric() || equality) || self.value_unit() != Some("") {
            return;
        }
        let units: Vec<&str> = values.iter().filter_map(|(v, _)| number_unit(v)).collect();
        if units.is_empty() || (equality && units.len() < values.len()) {
            return;
        }
        let mut done: Vec<String> = (units.iter())
            .map(|u| display::complete(set, name, u, &self.value))
            .collect();
        done.sort_unstable();
        done.dedup();
        if let [one] = &mut done[..] {
            self.value = std::mem::take(one);
        }
    }

    /// Short text: "Width greater than 200 mm".
    pub fn describe(&self) -> String {
        let (name, value) = (self.column.title(), self.shown_value());
        match self.op {
            Op::Equals => format!("{name} = {value}"),
            op if op.needs_value() => format!("{name} {} {value}", op.label()),
            op => format!("{name} {}", op.label()),
        }
    }
}

/// Whether the element passes the conditions: all of them (AND) or any of them
/// (`any`, OR).
pub fn passes(conditions: &[&Condition], any: bool, rec: &ElementRecord, model: &str) -> bool {
    let test = |c: &&Condition| c.matches(&c.column.value(rec, model));
    if any {
        conditions.iter().any(test)
    } else {
        conditions.iter().all(test)
    }
}

/// Table settings (saved in the session).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TableConfig {
    pub columns: Vec<Column>,
    pub conditions: Vec<Condition>,
    /// `true`: one matching filter is enough (OR); `false`: all of them (AND).
    pub any: bool,
    /// Sort column and whether it is ascending.
    pub sort: Option<(Column, bool)>,
}

impl Default for TableConfig {
    fn default() -> Self {
        Self {
            columns: Column::FIXED[..5].to_vec(),
            conditions: Vec::new(),
            any: false,
            sort: None,
        }
    }
}

impl TableConfig {
    pub fn toggle_column(&mut self, col: &Column) {
        match self.columns.iter().position(|c| c == col) {
            Some(i) => self.remove_column(i),
            None => self.columns.push(col.clone()),
        }
    }

    pub fn remove_column(&mut self, i: usize) {
        let col = self.columns.remove(i);
        if self.sort.as_ref().is_some_and(|(c, _)| *c == col) {
            self.sort = None;
        }
    }

    /// Header click: ascending → descending → unsorted.
    pub fn cycle_sort(&mut self, col: &Column) {
        self.sort = match self.sort.take() {
            Some((c, true)) if c == *col => Some((c, false)),
            Some((c, false)) if c == *col => None,
            _ => Some((col.clone(), true)),
        };
    }

    pub fn has_filter(&self) -> bool {
        self.conditions.iter().any(Condition::is_complete)
    }

    /// Short description of the filters (suggested name for the selection set).
    pub fn describe(&self) -> String {
        self.conditions
            .iter()
            .filter(|c| c.is_complete())
            .map(Condition::describe)
            .collect::<Vec<_>>()
            .join(&match self.any {
                true => format!(" {} ", t!("or-word")),
                false => format!(" {} ", t!("and-word")),
            })
    }

    /// Elements that pass the filters, in table order.
    pub fn rows<'a>(
        &self,
        index: &'a ElementIndex,
        model_of: impl Fn(usize) -> &'a str + Sync,
    ) -> Vec<usize> {
        let active: Vec<&Condition> = self.conditions.iter().filter(|c| c.is_complete()).collect();
        let mut rows: Vec<&ElementRecord> = index
            .records
            .par_iter()
            .filter(|r| active.is_empty() || passes(&active, self.any, r, model_of(r.geom_idx)))
            .collect();
        if let Some((col, asc)) = &self.sort {
            let mut keyed: Vec<(SortKey, usize)> = rows
                .par_iter()
                .map(|r| {
                    (
                        SortKey::new(&col.value(r, model_of(r.geom_idx))),
                        r.geom_idx,
                    )
                })
                .collect();
            keyed.par_sort_by(|(a, _), (b, _)| a.compare(b, *asc));
            return keyed.into_iter().map(|(_, i)| i).collect();
        }
        rows.drain(..).map(|r| r.geom_idx).collect()
    }
}

/// Distinct values of a column among some elements, in order, with their
/// counts.
pub fn count_values<'a>(
    records: impl IntoIterator<Item = &'a ElementRecord>,
    col: &Column,
    model_of: impl Fn(usize) -> &'a str,
) -> Vec<(String, usize)> {
    let mut map: std::collections::HashMap<Cow<'a, str>, usize> = Default::default();
    for r in records {
        let v = col.value(r, model_of(r.geom_idx));
        if !v.is_empty() {
            *map.entry(v).or_default() += 1;
        }
    }
    let mut out: Vec<(SortKey, String, usize)> = map
        .into_iter()
        .map(|(v, n)| (SortKey::new(&v), v.into_owned(), n))
        .collect();
    out.sort_by(|a, b| a.0.compare(&b.0, true).then_with(|| a.1.cmp(&b.1)));
    out.into_iter().map(|(_, v, n)| (v, n)).collect()
}

/// Sort key: numbers before texts, empty values always last.
enum SortKey {
    Number(f64),
    Text(String),
    Empty,
}

impl SortKey {
    fn new(v: &str) -> Self {
        if v.trim().is_empty() {
            return SortKey::Empty;
        }
        match quantity(v) {
            Some(q) => SortKey::Number(q.si()),
            None => SortKey::Text(v.to_lowercase()),
        }
    }

    fn compare(&self, other: &Self, asc: bool) -> Ordering {
        use SortKey::*;
        let ord = match (self, other) {
            (Empty, Empty) => return Ordering::Equal,
            (Empty, _) => return Ordering::Greater,
            (_, Empty) => return Ordering::Less,
            (Number(a), Number(b)) => a.total_cmp(b),
            (Text(a), Text(b)) => a.cmp(b),
            (Number(_), Text(_)) => Ordering::Less,
            (Text(_), Number(_)) => Ordering::Greater,
        };
        if asc { ord } else { ord.reverse() }
    }
}

/// Unit of a number (empty if written without one); `None` if it is not a
/// number.
pub fn number_unit(s: &str) -> Option<&str> {
    quantity(s).map(|q| q.unit)
}

/// Length typed with its unit, in meters.
pub fn length_m(s: &str) -> Option<f64> {
    let q = typed_quantity(s)?;
    let k = known_unit(q.unit)?;
    (k.kind == Kind::Length).then_some(q.number * k.scale)
}

/// Compares numbers. With no unit in the filter, the unit shown in the cell
/// applies. `None` also when the units cannot be converted into each other.
pub fn compare_numbers(cell: &str, want: &str) -> Option<Ordering> {
    let (c, w) = (quantity(cell)?, typed_quantity(want)?);
    let (a, b) = if w.unit.is_empty() || w.unit == c.unit {
        (c.number, w.number)
    } else if c.unit.is_empty() {
        return None;
    } else {
        (c.number, convert(w.number, w.unit, c.unit)?)
    };
    if (a - b).abs() <= 1e-9 * a.abs().max(b.abs()).max(1e-3) {
        return Some(Ordering::Equal);
    }
    a.partial_cmp(&b)
}

/// "0.25" also finds "0,25", and vice versa.
fn contains(cell: &str, want: &str) -> bool {
    cell.to_lowercase().contains(&want.to_lowercase())
        || same_logical(cell, want)
        || (want.contains(['.', ','])
            && typed_quantity(want).is_some()
            && cell.contains(&decimal_mark(want)))
}

/// "Sim" and "Yes": a filter saved in one language works in the others.
fn same_logical(cell: &str, want: &str) -> bool {
    logical(want).is_some_and(|w| logical(cell) == Some(w))
}

fn same_value(cell: &str, want: &str) -> bool {
    let cell = cell.trim();
    let same = if cell.is_ascii() && want.is_ascii() {
        cell.eq_ignore_ascii_case(want)
    } else {
        cell.to_lowercase() == want.to_lowercase()
    };
    if same || same_logical(cell, want) {
        return true;
    }
    // "200" finds "200 mm"; codes such as "01" only match in full.
    let is_code = |s: &str| {
        s.len() > 1 && s.starts_with('0') && !s.starts_with(['.', ',']) && {
            s.as_bytes()[1].is_ascii_digit()
        }
    };
    !is_code(cell) && !is_code(want) && compare_numbers(cell, want) == Some(Ordering::Equal)
}

// ------------------------------------------------------------------ export

/// Table ready to be written.
#[derive(Debug, Clone, PartialEq)]
pub struct Sheet {
    pub headers: Vec<String>,
    pub rows: Vec<Vec<Cell>>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Cell {
    Text(String),
    Number(f64),
}

/// Builds the table for export. A property column where every value is a number
/// in the same unit goes out as numbers, with the unit in the header.
pub fn sheet<'a>(
    index: &'a ElementIndex,
    columns: &[Column],
    rows: &[usize],
    model_of: impl Fn(usize) -> &'a str,
) -> Sheet {
    let mut headers = Vec::with_capacity(columns.len());
    let mut out: Vec<Vec<Cell>> = vec![Vec::with_capacity(columns.len()); rows.len()];
    for col in columns {
        let exact: Vec<Option<(f64, String)>> = rows
            .iter()
            .map(|&i| {
                let rec = &index.records[i];
                let (set, name, _) = col.measure(rec)?;
                display::exact(set, name, &col.value(rec, ""))
            })
            .collect();
        let raw = |i: usize| col.value(&index.records[i], model_of(i));
        let unit = (matches!(col, Column::Prop { .. }) || col.has_origin())
            .then(|| numeric_unit(rows.iter().map(|&i| raw(i)).zip(&exact)))
            .flatten();
        headers.push(match unit {
            Some(u) if !u.is_empty() => format!("{} [{u}]", col.full_title()),
            _ => col.full_title(),
        });
        for ((row, &i), number) in out.iter_mut().zip(rows).zip(&exact) {
            row.push(match (unit, number) {
                (Some(_), Some((v, _))) => Cell::Number(*v),
                _ => Cell::Text(col.shown(&index.records[i], model_of(i)).into_owned()),
            });
        }
        // Outside the program there is no tooltip saying whether the value was
        // measured.
        if col.has_origin() {
            headers.push(t!("table-origin-column", title = col.full_title()));
            for (row, &i) in out.iter_mut().zip(rows) {
                let origin = col.origin(&index.records[i]).unwrap_or("");
                row.push(Cell::Text(origin.to_owned()));
            }
        }
    }
    Sheet { headers, rows: out }
}

/// Common unit of an all-numeric column. A code (`"007"`) would lose its zeros
/// as a number: the column stays as text.
fn numeric_unit<'v>(
    values: impl Iterator<Item = (Cow<'v, str>, &'v Option<(f64, String)>)>,
) -> Option<&'v str> {
    let mut unit = None;
    for (v, exact) in values.filter(|(v, _)| !v.is_empty()) {
        let q = quantity(&v)?;
        let (_, shown) = exact.as_ref()?;
        let digits = v.split(' ').next().unwrap_or("");
        if decimal_mark(q.number) != decimal_mark(digits) || *unit.get_or_insert(shown) != shown {
            return None;
        }
    }
    unit.map(String::as_str)
}

/// CSV that Excel opens directly: UTF-8 with BOM. With a decimal comma, columns
/// are separated by `;`; with a decimal point, by commas.
pub fn to_csv(sheet: &Sheet) -> String {
    let separator = match clareza_i18n::decimal() {
        ',' => ";",
        _ => ",",
    };
    let mut s = String::from("\u{feff}");
    let mut line = |cells: &mut dyn Iterator<Item = String>| {
        s.push_str(&cells.collect::<Vec<_>>().join(separator));
        s.push_str("\r\n");
    };
    line(&mut sheet.headers.iter().map(|h| csv_text(h, separator)));
    for row in &sheet.rows {
        line(&mut row.iter().map(|c| match c {
            Cell::Number(n) => decimal_mark(n),
            Cell::Text(t) => csv_text(t, separator),
        }));
    }
    s
}

/// Some spreadsheets skip the spaces before a formula, and so may do with the
/// letters that nobody sees.
pub(crate) fn before_formula(c: char) -> bool {
    c.is_whitespace() || is_hidden(c)
}

/// Text that starts like a formula gets an apostrophe: IFC content must not
/// turn into a command when opened in Excel.
pub(crate) fn csv_text(t: &str, separator: &str) -> String {
    // "-1 m" is a measure; "-1 +HYPERLINK(...)" is not.
    let is_measure = |t: &str| {
        quantity(t).is_some_and(|q| {
            q.unit
                .chars()
                .all(|c| c.is_alphabetic() || "°%²³".contains(c))
                || known_unit(q.unit).is_some()
        })
    };
    let formula = (t.trim_start_matches(before_formula)).starts_with(['=', '+', '-', '@']);
    let t = if (formula || t.starts_with(['\t', '\r', '\n'])) && !is_measure(t) {
        format!("'{t}")
    } else {
        t.to_owned()
    };
    if t.contains(['"', '\n', '\r']) || t.contains(separator) {
        format!("\"{}\"", t.replace('"', "\"\""))
    } else {
        t
    }
}

pub fn write_csv(path: &Path, sheet: &Sheet) -> Result<(), String> {
    clareza_step::write_atomic(path, to_csv(sheet).as_bytes()).map_err(|e| e.to_string())
}

/// XLSX with a frozen header and autofilter.
pub fn write_xlsx(path: &Path, sheet: &Sheet) -> Result<(), String> {
    use rust_xlsxwriter::{Format, Workbook};
    const MAX_ROWS: usize = 1_048_575;
    if sheet.rows.len() > MAX_ROWS {
        return Err(t!("table-too-long").into());
    }
    let mut book = Workbook::new();
    let ws = book.add_worksheet();
    let bold = Format::new().set_bold();
    let write = |ws: &mut rust_xlsxwriter::Worksheet| -> Result<(), rust_xlsxwriter::XlsxError> {
        ws.set_name(t!("table-sheet"))?;
        for (c, h) in sheet.headers.iter().enumerate() {
            ws.write_string_with_format(0, c as u16, h, &bold)?;
            let longest = sheet
                .rows
                .iter()
                .take(500)
                .map(|r| match &r[c] {
                    Cell::Text(t) => t.chars().count(),
                    Cell::Number(_) => 10,
                })
                .chain([h.chars().count() + 3])
                .max()
                .unwrap_or(10);
            ws.set_column_width(c as u16, longest.clamp(8, 60) as f64)?;
        }
        for (r, row) in sheet.rows.iter().enumerate() {
            for (c, cell) in row.iter().enumerate() {
                let (r, c) = (r as u32 + 1, c as u16);
                match cell {
                    Cell::Number(n) => ws.write_number(r, c, *n)?,
                    Cell::Text(t) if t.is_empty() => continue,
                    // Excel's character limit per cell.
                    Cell::Text(t) if t.chars().count() > 32_767 => {
                        ws.write_string(r, c, t.chars().take(32_767).collect::<String>())?
                    }
                    Cell::Text(t) => ws.write_string(r, c, t)?,
                };
            }
        }
        ws.set_freeze_panes(1, 0)?;
        if !sheet.headers.is_empty() {
            ws.autofilter(
                0,
                0,
                sheet.rows.len() as u32,
                sheet.headers.len() as u16 - 1,
            )?;
        }
        Ok(())
    };
    write(ws).map_err(|e| e.to_string())?;
    let bytes = book.save_to_buffer().map_err(|e| e.to_string())?;
    clareza_step::write_atomic(path, &bytes).map_err(|e| e.to_string())
}

/// Fixed columns, properties present in more than one Pset (without choosing
/// the Pset) and every `Pset.Property`.
pub fn available_columns(keys: &[(String, String)]) -> Vec<Column> {
    let mut by_name: BTreeMap<&str, usize> = BTreeMap::new();
    for (_, p) in keys {
        *by_name.entry(p).or_default() += 1;
    }
    let shared = by_name
        .into_iter()
        .filter(|(_, n)| *n > 1)
        .map(|(p, _)| Column::Prop {
            pset: None,
            prop: p.to_owned(),
        });
    let exact = keys.iter().map(|(s, p)| Column::Prop {
        pset: Some(s.clone()),
        prop: p.clone(),
    });
    Column::FIXED
        .into_iter()
        .chain(Measure::ALL.map(Column::Measure))
        .chain(RoomField::ALL.map(Column::Room))
        .chain(shared)
        .chain(exact)
        .collect()
}

#[cfg(test)]
#[path = "table_tests.rs"]
mod tests;
