//! How a spreadsheet that a script writes looks (only XLSX has it): the style
//! of the cells, the width of the columns, the lists to choose from.

use std::collections::BTreeMap;

use clareza_i18n::t;
use rust_xlsxwriter::{Format, FormatAlign, FormatBorder};
use serde_json::{Map, Value};

use crate::sheets::place;

/// What a sheet can have besides its cells.
pub const SHEET: [&str; 5] = ["columns", "header", "freeze", "merge", "filter"];
const STYLE: [&str; 9] = [
    "bold", "italic", "wrap", "border", "color", "fill", "size", "align", "format",
];
const MAX_MERGES: usize = 10_000;
/// Letters of a number format, and of a list to choose from, for Excel.
const MAX_LETTERS: usize = 255;

/// What is not said comes from the header or from the column.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Style {
    bold: Option<bool>,
    italic: Option<bool>,
    wrap: Option<bool>,
    border: Option<bool>,
    color: Option<u32>,
    fill: Option<u32>,
    size: Option<u16>,
    align: Option<Side>,
    pub format: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Side {
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Column {
    pub width: Option<f64>,
    /// The only values that Excel accepts, in a list.
    pub options: Vec<String>,
    pub style: Style,
}

/// The look of a whole sheet.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Dress {
    /// By row and column, only the ones with something of their own.
    pub cells: BTreeMap<(usize, usize), Style>,
    pub columns: Vec<Column>,
    /// Of the first row.
    pub header: Style,
    /// Rows and columns that stay in sight.
    pub freeze: (u32, u16),
    /// First row and column, last row and column.
    pub merge: Vec<((usize, usize), (usize, usize))>,
    pub filter: bool,
}

fn wrong(at: &str, key: &str, wants: &str) -> String {
    t!("added-wrong", at = format!("{at}: {key}"), wants = wants)
}

fn only(map: &Map<String, Value>, at: &str, known: &[&str]) -> Result<(), String> {
    match map.keys().find(|k| !known.contains(&&***k)) {
        None => Ok(()),
        Some(k) => {
            let names = known.join(", ");
            Err(t!("content-has-keys", at = at, key = k, names = names))
        }
    }
}

/// A list of Lua with holes (`{ "a", nil, 3 }`) arrives by the numbers.
pub fn slots(value: &Value, most: usize) -> Option<Vec<Value>> {
    match value {
        Value::Array(all) => (all.len() <= most).then(|| all.clone()),
        Value::Object(o) => {
            let mut out = Vec::new();
            for (key, item) in o {
                let i = key.parse::<usize>().ok()?.checked_sub(1)?;
                if i >= most {
                    return None;
                }
                if i >= out.len() {
                    out.resize(i + 1, Value::Null);
                }
                out[i] = item.clone();
            }
            Some(out)
        }
        _ => None,
    }
}

impl Style {
    fn read(map: &Map<String, Value>, at: &str) -> Result<Self, String> {
        let has = |key: &str| map.get(key).filter(|v| !v.is_null());
        let flag = |key: &str| {
            let read = |v: &Value| v.as_bool().ok_or_else(|| wrong(at, key, "true"));
            has(key).map(read).transpose()
        };
        let color = |key: &str| {
            let read = |v: &Value| {
                (v.as_str().and_then(|s| s.strip_prefix('#')))
                    .filter(|h| h.len() == 6 && h.bytes().all(|b| b.is_ascii_hexdigit()))
                    .and_then(|h| u32::from_str_radix(h, 16).ok())
                    .ok_or_else(|| wrong(at, key, "\"#2f80ed\""))
            };
            has(key).map(read).transpose()
        };
        Ok(Self {
            bold: flag("bold")?,
            italic: flag("italic")?,
            wrap: flag("wrap")?,
            border: flag("border")?,
            color: color("color")?,
            fill: color("fill")?,
            size: (has("size"))
                .map(|v| {
                    let n = v.as_f64().filter(|n| (1.0..=409.0).contains(n));
                    n.map(|n| n.round() as u16)
                        .ok_or_else(|| wrong(at, "size", "1 – 409"))
                })
                .transpose()?,
            align: (has("align"))
                .map(|v| match v.as_str() {
                    Some("left") => Ok(Side::Left),
                    Some("center") => Ok(Side::Center),
                    Some("right") => Ok(Side::Right),
                    _ => Err(wrong(at, "align", "left, center, right")),
                })
                .transpose()?,
            format: (has("format"))
                .map(|v| {
                    let text = v.as_str().filter(|s| s.chars().count() <= MAX_LETTERS);
                    text.map(str::to_owned)
                        .ok_or_else(|| wrong(at, "format", "\"0.00\""))
                })
                .transpose()?,
        })
    }

    /// This one, and what it does not say from another.
    pub fn over(&self, base: &Self) -> Self {
        Self {
            bold: self.bold.or(base.bold),
            italic: self.italic.or(base.italic),
            wrap: self.wrap.or(base.wrap),
            border: self.border.or(base.border),
            color: self.color.or(base.color),
            fill: self.fill.or(base.fill),
            size: self.size.or(base.size),
            align: self.align.or(base.align),
            format: self.format.clone().or_else(|| base.format.clone()),
        }
    }

    pub fn is_plain(&self) -> bool {
        *self == Self::default()
    }

    pub fn to_excel(&self) -> Format {
        let mut f = Format::new();
        if self.bold == Some(true) {
            f = f.set_bold();
        }
        if self.italic == Some(true) {
            f = f.set_italic();
        }
        if self.wrap == Some(true) {
            f = f.set_text_wrap();
        }
        if self.border == Some(true) {
            f = f.set_border(FormatBorder::Thin);
        }
        if let Some(c) = self.color {
            f = f.set_font_color(c);
        }
        if let Some(c) = self.fill {
            f = f.set_background_color(c);
        }
        if let Some(n) = self.size {
            f = f.set_font_size(n);
        }
        if let Some(side) = self.align {
            f = f.set_align(match side {
                Side::Left => FormatAlign::Left,
                Side::Center => FormatAlign::Center,
                Side::Right => FormatAlign::Right,
            });
        }
        match &self.format {
            Some(code) => f.set_num_format(code),
            None => f,
        }
    }
}

/// A cell with a look of its own, `{ value = 3, bold = true }`: what is in it
/// and its style.
pub fn cell(value: &Value, at: &str) -> Result<(Value, Style), String> {
    let Value::Object(map) = value else {
        return Ok((value.clone(), Style::default()));
    };
    only(map, at, &[&["value"][..], &STYLE].concat())?;
    let inside = map.get("value").cloned().unwrap_or(Value::Null);
    if inside.is_array() || inside.is_object() {
        return Err(t!("content-value", at = at));
    }
    Ok((inside, Style::read(map, at)?))
}

impl Column {
    fn read(value: &Value, at: &str) -> Result<Self, String> {
        let map = match value {
            Value::Null => return Ok(Self::default()),
            // An empty table of Lua.
            Value::Array(a) if a.is_empty() => return Ok(Self::default()),
            Value::Object(map) => map,
            _ => return Err(t!("file-table", at = at)),
        };
        only(map, at, &[&["width", "options"][..], &STYLE].concat())?;
        let has = |key: &str| map.get(key).filter(|v| !v.is_null());
        let options = match has("options") {
            None => Vec::new(),
            Some(all) => (all.as_array())
                .and_then(|all| {
                    all.iter()
                        .map(|o| o.as_str().map(str::to_owned))
                        .collect::<Option<Vec<_>>>()
                })
                .ok_or_else(|| t!("content-options", at = at))?,
        };
        // Excel keeps them in a single text, divided by commas.
        let letters: usize = options.iter().map(|o| o.chars().count() + 1).sum();
        if letters > MAX_LETTERS + 1 {
            return Err(t!("sheet-options-long", at = at, n = MAX_LETTERS));
        }
        if options.iter().any(|o| o.contains(',')) {
            return Err(t!("sheet-options-comma", at = at));
        }
        Ok(Self {
            width: (has("width"))
                .map(|v| {
                    let n = v.as_f64().filter(|n| (0.0..=255.0).contains(n));
                    n.ok_or_else(|| wrong(at, "width", "0 – 255"))
                })
                .transpose()?,
            options,
            style: Style::read(map, at)?,
        })
    }
}

impl Dress {
    /// What [`SHEET`] says, without the cells.
    pub fn read(map: &Map<String, Value>, at: &str) -> Result<Self, String> {
        let has = |key: &str| map.get(key).filter(|v| !v.is_null());
        let columns = match has("columns") {
            None => Vec::new(),
            Some(v) => (slots(v, 16_384)
                .ok_or_else(|| wrong(at, "columns", t!("added-a-list")))?)
            .iter()
            .enumerate()
            .map(|(i, c)| Column::read(c, &format!("{at}: columns[{}]", i + 1)))
            .collect::<Result<_, _>>()?,
        };
        let header = match has("header") {
            None => Style::default(),
            Some(v) => {
                let at = format!("{at}: header");
                let map = v.as_object().ok_or_else(|| t!("file-table", at = at))?;
                only(map, &at, &STYLE)?;
                Style::read(map, &at)?
            }
        };
        let bad = || wrong(at, "freeze", "1, { 1, 2 }");
        let whole = |v: &Value, most: u32| {
            let n = v.as_f64().filter(|n| n.fract() == 0.0 && *n >= 0.0);
            n.filter(|n| *n < f64::from(most)).map(|n| n as u32)
        };
        let freeze = match has("freeze") {
            None => (0, 0),
            Some(Value::Array(both)) if both.len() == 2 => (
                whole(&both[0], 1_048_576).ok_or_else(bad)?,
                whole(&both[1], 16_384).ok_or_else(bad)? as u16,
            ),
            Some(v) => (whole(v, 1_048_576).ok_or_else(bad)?, 0),
        };
        let range = |v: &Value| {
            let (a, b) = v.as_str()?.split_once(':')?;
            let (a, b) = (place(a.trim())?, place(b.trim())?);
            (a.0 <= b.0 && a.1 <= b.1 && a != b).then_some((a, b))
        };
        let merge = match has("merge") {
            None => Vec::new(),
            Some(v) => (v.as_array())
                .filter(|all| all.len() <= MAX_MERGES)
                .and_then(|all| all.iter().map(range).collect::<Option<_>>())
                .ok_or_else(|| wrong(at, "merge", "{ \"A1:C1\" }"))?,
        };
        let filter = match has("filter") {
            None => false,
            Some(v) => v.as_bool().ok_or_else(|| wrong(at, "filter", "true"))?,
        };
        Ok(Self {
            cells: BTreeMap::new(),
            columns,
            header,
            freeze,
            merge,
            filter,
        })
    }

    pub fn style(&self, row: usize, column: usize) -> Style {
        let mut style = (self.columns.get(column)).map_or_else(Style::default, |c| c.style.clone());
        if row == 0 {
            style = self.header.over(&style);
        }
        match self.cells.get(&(row, column)) {
            Some(own) => own.over(&style),
            None => style,
        }
    }

    /// The first row under what stays in sight, which is where the data starts.
    pub fn first(&self) -> usize {
        (self.freeze.0 as usize).max(1)
    }
}

#[cfg(test)]
#[path = "dress_tests.rs"]
mod tests;
