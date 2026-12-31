//! Screens described by a script: `return { content = {...} }`,
//! `clareza.window` and the panels and sections of extensions.
//!
//! The script says what appears; the drawing, colors and spacing are the
//! program's. An error in the description says which block is wrong.

use clareza_i18n::t;
use clareza_model::decimal_mark;
use std::collections::BTreeMap;

use clareza_core::actions::ElementRef;
use clareza_core::table::{Cell, Sheet};
use eframe::egui::{self, Align, Color32, Layout, RichText, Sense, Ui, vec2};
use egui_extras::{Column as Col, TableBuilder};
use serde_json::{Map, Value, json};

use super::script_ui::size;
use crate::theme;

const ROW_H: f32 = 20.0;
const HEADER_H: f32 = 22.0;
/// Height of a table that shares the screen with other things.
const TABLE_H: f32 = 300.0;
/// A screen with more than this cannot be read, and would weigh on every frame.
const MAX_BLOCKS: usize = 1000;
const MAX_DEPTH: usize = 8;
const MAX_TEXT: usize = 20_000;
/// Letters in the whole screen, without the tables: laying out text costs a lot
/// of memory for each one.
const MAX_LETTERS: usize = 200_000;
/// What each text costs besides its letters.
const PER_TEXT: usize = 20;
/// Tables only draw the rows in view, but all the columns.
const MAX_COLUMNS: usize = 200;
/// Cells in all the tables of a screen.
const MAX_CELLS: usize = 5_000_000;
/// Text in all the tables of a screen. What the script sends has a limit, but
/// the same column can be asked for many times.
const MAX_TABLE_TEXT: usize = 128 * 1024 * 1024;
/// Smallest drawing without a height of its own.
const CANVAS_H: f32 = 160.0;
/// Letters of a cell shown on screen. Copying and exporting take them all.
const MAX_CELL: usize = 300;

pub(super) fn empty_list() -> &'static str {
    t!("content-empty")
}

/// What each block accepts besides its name.
const KINDS: [(&str, &[&str]); 12] = [
    ("title", &[]),
    ("text", &["tone"]),
    ("fields", &[]),
    ("table", &[]),
    ("number", &["label", "tone"]),
    ("progress", &["label", "tone"]),
    ("button", &["action", "value", "confirm", "strong"]),
    (
        "input",
        &[
            "label", "value", "options", "lines", "hint", "keep", "action",
        ],
    ),
    ("row", &[]),
    ("group", &["content", "closed"]),
    ("line", &[]),
    ("canvas", &["height"]),
];

/// What the user filled in, by the name of each field.
pub(super) type Fields = BTreeMap<String, Value>;

/// A button that the user pressed.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Press {
    pub action: String,
    pub value: Value,
}

impl Press {
    /// What the script receives in `clareza.args`.
    pub fn args(&self, fields: &Fields) -> Map<String, Value> {
        let mut args = no_press(fields);
        args.insert("action".into(), self.action.clone().into());
        args.insert("value".into(), self.value.clone());
        args
    }
}

/// `clareza.args` for a run where nothing was pressed.
pub(super) fn no_press(fields: &Fields) -> Map<String, Value> {
    let values = fields.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
    Map::from_iter([("values".into(), Value::Object(values))])
}

/// What the user did on screen in this frame.
#[derive(Default)]
pub(super) struct Did {
    pub press: Option<Press>,
    /// Wants to see this element in 3D.
    pub show: Option<ElementRef>,
    /// Pressed Enter in a single-line field.
    pub enter: bool,
    /// A field was changed.
    pub changed: bool,
    /// Where the drawing of the script goes.
    pub canvas: Option<(egui::Response, egui::Painter)>,
    /// The drawing uses the wheel: the screen does not scroll over it.
    pub keeps_wheel: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Tone {
    Ok,
    Warn,
    Error,
    Dim,
    Accent,
}

impl Tone {
    const ALL: [(&str, Self); 5] = [
        ("ok", Self::Ok),
        ("warn", Self::Warn),
        ("error", Self::Error),
        ("dim", Self::Dim),
        ("accent", Self::Accent),
    ];

    fn color(self) -> Color32 {
        match self {
            Self::Ok => theme::ok(),
            Self::Warn => theme::warn(),
            Self::Error => theme::error(),
            Self::Dim => theme::text_dim(),
            Self::Accent => theme::accent_text(),
        }
    }
}

fn toned(text: impl Into<String>, tone: Option<Tone>) -> RichText {
    let text = RichText::new(text);
    match tone {
        Some(t) => text.color(t.color()),
        None => text,
    }
}

#[derive(Debug, PartialEq)]
enum Block {
    Title(String),
    Text(String, Option<Tone>),
    Fields(Vec<(String, String, Option<Tone>)>),
    Table(Grid),
    Number(String, String, Option<Tone>),
    Progress(f32, String, Option<Tone>),
    Button {
        label: String,
        press: Press,
        /// The question before it takes effect.
        confirm: Option<String>,
        strong: bool,
    },
    Input(Input),
    Row(Vec<Block>),
    Group {
        title: String,
        closed: bool,
        blocks: Vec<Block>,
    },
    Line,
    /// The drawing of the script, with this height, or all there is.
    Canvas(Option<f32>),
}

impl Block {
    /// What its texts cost to draw. Tables have their own limit.
    fn weight(&self) -> usize {
        let text = |t: &str| t.len() + PER_TEXT;
        let plain = |v: &Value| v.as_str().map_or(PER_TEXT, text);
        match self {
            Self::Title(t) | Self::Text(t, _) | Self::Progress(_, t, _) => text(t),
            Self::Fields(all) => all.iter().map(|(n, v, _)| text(n) + text(v)).sum(),
            Self::Number(a, b, _) => text(a) + text(b),
            Self::Button { label, confirm, .. } => text(label) + confirm.as_deref().map_or(0, text),
            Self::Input(i) => {
                let kind = match &i.kind {
                    Entry::Text { hint, .. } => text(hint),
                    Entry::Choice(options) => options.iter().map(plain).sum(),
                    Entry::Number | Entry::Check => 0,
                };
                text(&i.label) + plain(&i.default) + kind
            }
            Self::Row(blocks) => blocks.iter().map(Self::weight).sum(),
            Self::Group { title, blocks, .. } => {
                text(title) + blocks.iter().map(Self::weight).sum::<usize>()
            }
            Self::Table(_) | Self::Line | Self::Canvas(_) => 0,
        }
    }
}

#[derive(Debug, PartialEq)]
struct Input {
    name: String,
    label: String,
    kind: Entry,
    default: Value,
    /// What the user typed remains after a button.
    keep: bool,
    /// Changing the field counts as pressing a button.
    action: Option<String>,
}

#[derive(Debug, PartialEq)]
enum Entry {
    Text { lines: usize, hint: String },
    Number,
    Check,
    Choice(Vec<Value>),
}

impl Entry {
    fn accepts(&self, value: &Value) -> bool {
        match self {
            Self::Text { .. } => value.is_string(),
            Self::Number => value.is_number(),
            Self::Check => value.is_boolean(),
            Self::Choice(options) => options.contains(value),
        }
    }
}

/// A whole screen.
#[derive(Debug, Default, PartialEq)]
pub(super) struct Content(Vec<Block>);

impl Content {
    /// The screen that a script returned, if it was a screen.
    pub fn of(value: &Value) -> Result<Option<Self>, String> {
        let Some(content) = value.get("content") else {
            return Ok(None);
        };
        if let Some(k) = value
            .as_object()
            .and_then(|o| o.keys().find(|k| *k != "content"))
        {
            return Err(t!("content-beside", key = k));
        }
        Self::read(content).map(Some)
    }

    /// Only the list of blocks.
    pub fn read(content: &Value) -> Result<Self, String> {
        Self::with(content, Reader::default())
    }

    /// The screen of a window that stays (`clareza.open`), where the script can
    /// draw. Without blocks, it is all for the drawing.
    pub fn of_window(content: &Value) -> Result<Self, String> {
        if content.is_null() {
            return Ok(Self(vec![Block::Canvas(None)]));
        }
        let reader = Reader {
            draws: true,
            ..Reader::default()
        };
        Self::with(content, reader)
    }

    fn with(content: &Value, mut reader: Reader) -> Result<Self, String> {
        let blocks = reader.blocks(content, "", 0)?;
        if blocks.iter().map(Block::weight).sum::<usize>() > MAX_LETTERS {
            return Err(t!("content-heavy", max = MAX_LETTERS));
        }
        Ok(Self(blocks))
    }

    fn inputs(&self) -> Vec<&Input> {
        fn walk<'a>(blocks: &'a [Block], out: &mut Vec<&'a Input>) {
            for b in blocks {
                match b {
                    Block::Input(i) => out.push(i),
                    Block::Row(blocks) | Block::Group { blocks, .. } => walk(blocks, out),
                    _ => {}
                }
            }
        }
        let mut out = Vec::new();
        walk(&self.0, &mut out);
        out
    }

    /// The fields of this screen, with what the user had already typed in the
    /// same ones. `pressed`: the user pressed a button, and those that are not
    /// kept go back to the start.
    pub fn fields(&self, before: &Fields, pressed: bool) -> Fields {
        let value = |i: &Input| {
            let old = before.get(&i.name).filter(|v| i.kind.accepts(v));
            let old = old.filter(|_| i.keep || !pressed);
            old.unwrap_or(&i.default).clone()
        };
        (self.inputs().into_iter())
            .map(|i| (i.name.clone(), value(i)))
            .collect()
    }

    /// A result that is a table.
    pub fn table_of(value: &Value) -> Result<Option<Self>, String> {
        let grid = Grid::of(value)?;
        Ok(grid.map(|g| Self(vec![Block::Table(g)])))
    }

    /// Only a table.
    pub fn is_table(&self) -> bool {
        matches!(self.0[..], [Block::Table(_)])
    }

    /// It has a place for the drawing of the script.
    pub fn has_canvas(&self) -> bool {
        fn any(blocks: &[Block]) -> bool {
            blocks.iter().any(|b| match b {
                Block::Canvas(_) => true,
                Block::Row(blocks) | Block::Group { blocks, .. } => any(blocks),
                _ => false,
            })
        }
        any(&self.0)
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn has_table(&self) -> bool {
        self.sheet().is_some()
    }

    /// The first table, which is the one that gets exported.
    pub fn sheet(&self) -> Option<&Sheet> {
        self.0.iter().find_map(|b| match b {
            Block::Table(g) => Some(&g.sheet),
            _ => None,
        })
    }

    /// Draws the screen. Without `can_press`, the buttons wait.
    pub fn show(&self, ui: &mut Ui, fields: &mut Fields, can_press: bool, did: &mut Did) {
        if let [Block::Table(grid)] = &self.0[..] {
            // On its own, it uses all the space, and only it scrolls.
            grid.show(ui, None, &mut did.show);
            return;
        }
        if let [Block::Canvas(None)] = &self.0[..] {
            canvas(ui, ui.available_size(), did);
            return;
        }
        egui::ScrollArea::vertical()
            .id_salt("content")
            .auto_shrink([false, true])
            .show(ui, |ui| self.show_inline(ui, fields, can_press, did));
    }

    /// With whatever height it has: what scrolls is the place where this is.
    pub fn show_inline(&self, ui: &mut Ui, fields: &mut Fields, can_press: bool, did: &mut Did) {
        show(ui, &self.0, fields, can_press, did);
    }

    /// Everything as text, to copy.
    pub fn text(&self) -> String {
        fn walk(blocks: &[Block], out: &mut Vec<String>) {
            for b in blocks {
                match b {
                    Block::Title(t) | Block::Text(t, _) => out.push(t.clone()),
                    Block::Fields(all) => {
                        out.extend(
                            all.iter()
                                .map(|(name, value, _)| format!("{name}\t{value}")),
                        );
                    }
                    Block::Table(g) => out.push(g.text()),
                    Block::Number(value, label, _) => out.push(format!("{label}\t{value}")),
                    Block::Progress(part, label, _) => {
                        out.push(format!("{label}\t{}", percent(*part)));
                    }
                    Block::Row(blocks) => walk(blocks, out),
                    Block::Group { title, blocks, .. } => {
                        out.push(title.clone());
                        walk(blocks, out);
                    }
                    Block::Button { .. } | Block::Input(_) | Block::Line | Block::Canvas(_) => {}
                }
            }
        }
        let mut out = Vec::new();
        walk(&self.0, &mut out);
        out.join("\n")
    }
}

// ------------------------------------------------------------------ reading

#[derive(Default)]
struct Reader {
    count: usize,
    cells: usize,
    table_text: usize,
    inputs: Vec<String>,
    /// It can have a drawing, and only one.
    draws: bool,
}

/// The items of a list. In Lua, `cond and {...}` can leave `false` or a hole in
/// it, and with a hole it arrives with the positions as names.
fn items(value: &Value) -> Option<Vec<&Value>> {
    let all: Vec<&Value> = match value {
        Value::Array(a) => a.iter().collect(),
        Value::Object(o) => {
            let mut at: Vec<(usize, &Value)> = (o.iter())
                .map(|(k, v)| Some((k.parse().ok()?, v)))
                .collect::<Option<_>>()?;
            at.sort_by_key(|(i, _)| *i);
            at.into_iter().map(|(_, v)| v).collect()
        }
        _ => return None,
    };
    let kept = |v: &&Value| !matches!(v, Value::Null | Value::Bool(false));
    Some(all.into_iter().filter(kept).collect())
}

/// A text, number or yes/no, as written on screen.
fn plain(value: &Value) -> Option<String> {
    match value {
        Value::Array(_) | Value::Object(_) => None,
        v => Some(cell_text(&cell(v))),
    }
}

/// A block, to read its fields.
struct Parts<'a> {
    /// "block 2 (button)".
    at: String,
    map: &'a Map<String, Value>,
}

impl Parts<'_> {
    fn text(&self, key: &str) -> Result<Option<String>, String> {
        let Some(v) = self.map.get(key).filter(|v| !v.is_null()) else {
            return Ok(None);
        };
        let text = plain(v).ok_or_else(|| t!("content-text", at = self.at, key = key))?;
        if text.len() > MAX_TEXT {
            return Err(t!("content-long", at = self.at, key = key));
        }
        Ok(Some(text))
    }

    fn flag(&self, key: &str) -> Result<Option<bool>, String> {
        match self.map.get(key) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::Bool(b)) => Ok(Some(*b)),
            Some(_) => Err(t!("content-flag", at = self.at, key = key)),
        }
    }

    fn tone(&self) -> Result<Option<Tone>, String> {
        (self.map.get("tone")).map_or(Ok(None), |t| tone(t, &self.at))
    }
}

fn tone(value: &Value, at: &str) -> Result<Option<Tone>, String> {
    if value.is_null() {
        return Ok(None);
    }
    let known = Tone::ALL
        .iter()
        .find(|(n, _)| value.as_str() == Some(n))
        .map(|(_, t)| *t);
    known.map(Some).ok_or_else(|| {
        let names = Tone::ALL.map(|(n, _)| n).join(", ");
        t!("content-tone", at = at, names = names)
    })
}

impl Reader {
    fn blocks(&mut self, value: &Value, inside: &str, depth: usize) -> Result<Vec<Block>, String> {
        if depth > MAX_DEPTH {
            return Err(t!("content-deep", at = inside));
        }
        let one = [value];
        let list = items(value);
        // A single block, without the list around it.
        let list = list.as_deref().unwrap_or(&one);
        (list.iter().enumerate())
            .map(|(i, v)| {
                let mut at = t!("content-block", n = i + 1);
                if !inside.is_empty() {
                    at = format!("{inside}, {at}");
                }
                self.block(v, at, depth)
            })
            .collect()
    }

    fn block(&mut self, value: &Value, at: String, depth: usize) -> Result<Block, String> {
        self.count += 1;
        if self.count > MAX_BLOCKS {
            return Err(t!("content-many", max = MAX_BLOCKS));
        }
        let names = || KINDS.map(|(n, _)| n).join(", ");
        let Some(map) = value.as_object() else {
            let map = Map::from_iter([("text".into(), value.clone())]);
            let text = Parts { at, map: &map }.text("text")?;
            return Ok(Block::Text(text.unwrap_or_default(), None));
        };
        let mut found = KINDS.iter().filter(|(n, _)| map.contains_key(*n));
        let (kind, others) = match (found.next(), found.next()) {
            (Some(k), None) => *k,
            (Some((a, _)), Some((b, _))) => {
                return Err(t!("content-two", at = at, a = a, b = b));
            }
            _ => return Err(t!("content-which", at = at, names = names())),
        };
        let at = format!("{at} ({kind})");
        if let Some(k) = map.keys().find(|k| *k != kind && !others.contains(&&***k)) {
            return Err(match others {
                [] => t!("content-no-key", at = at, key = k),
                _ => t!(
                    "content-has-keys",
                    at = at,
                    key = k,
                    names = others.join(", ")
                ),
            });
        }
        let p = Parts { at, map };
        let main = &map[kind];
        let own = || Ok::<_, String>(p.text(kind)?.unwrap_or_default());
        Ok(match kind {
            "title" => Block::Title(own()?),
            "text" => Block::Text(own()?, p.tone()?),
            "line" => Block::Line,
            "canvas" => {
                if !std::mem::take(&mut self.draws) {
                    return Err(t!("content-canvas", at = p.at));
                }
                let height = map.get("height").filter(|h| !h.is_null());
                let height = height.map(|h| {
                    (h.as_f64().filter(|h| (1.0..=10_000.0).contains(h)))
                        .ok_or_else(|| t!("content-height", at = p.at))
                });
                Block::Canvas(height.transpose()?.map(|h| h as f32))
            }
            "number" => Block::Number(own()?, p.text("label")?.unwrap_or_default(), p.tone()?),
            "progress" => {
                let part = (main.as_f64()).ok_or_else(|| t!("content-progress", at = p.at))?;
                let label = p.text("label")?.unwrap_or_default();
                Block::Progress((part as f32).clamp(0.0, 1.0), label, p.tone()?)
            }
            "fields" => Block::Fields(fields(main, &p.at)?),
            "table" => match [main, &main["rows"], &main["items"]] {
                all if (all.iter()).any(|v| items(v).is_some_and(|i| i.is_empty())) => {
                    Block::Text(empty_list().into(), Some(Tone::Dim))
                }
                _ => {
                    let grid = match Grid::of(main)? {
                        Some(g) => g,
                        None => Grid::of(&main["items"])?
                            .ok_or_else(|| t!("content-table", at = p.at))?,
                    };
                    self.cells += grid.sheet.headers.len() * grid.sheet.rows.len();
                    fits(0, self.cells)?;
                    self.table_text += grid.weight();
                    light(self.table_text)?;
                    Block::Table(grid)
                }
            },
            "button" => {
                let label = own()?;
                Block::Button {
                    press: Press {
                        action: p.text("action")?.unwrap_or_else(|| label.clone()),
                        value: map.get("value").cloned().unwrap_or_default(),
                    },
                    label,
                    confirm: p.text("confirm")?,
                    strong: p.flag("strong")?.unwrap_or_default(),
                }
            }
            "input" => Block::Input(self.input(&p)?),
            "row" => Block::Row(self.blocks(main, &p.at, depth + 1)?),
            _ => Block::Group {
                title: own()?,
                closed: p.flag("closed")?.unwrap_or_default(),
                blocks: match map.get("content") {
                    Some(c) => self.blocks(c, &p.at, depth + 1)?,
                    None => Vec::new(),
                },
            },
        })
    }

    fn input(&mut self, p: &Parts<'_>) -> Result<Input, String> {
        let at = &p.at;
        let name = p.text("input")?.unwrap_or_default();
        if name.is_empty() {
            return Err(t!("content-field-name", at = at));
        }
        if self.inputs.contains(&name) {
            return Err(t!("content-field-twice", at = at, name = name));
        }
        self.inputs.push(name.clone());
        let value = p.map.get("value").filter(|v| !v.is_null());
        let kind = match (p.map.get("options"), value) {
            (Some(options), _) => {
                let options: Vec<Value> = (items(options).into_iter().flatten()).cloned().collect();
                if options.is_empty() || options.iter().any(|o| plain(o).is_none()) {
                    return Err(t!("content-options", at = at));
                }
                Entry::Choice(options)
            }
            (None, Some(Value::Bool(_))) => Entry::Check,
            (None, Some(Value::Number(_))) => Entry::Number,
            (None, None | Some(Value::String(_))) => Entry::Text {
                lines: match p.map.get("lines") {
                    None => 1,
                    Some(n) => (n.as_u64().filter(|n| (1..=40).contains(n)))
                        .ok_or_else(|| t!("content-lines", at = at))?
                        as usize,
                },
                hint: p.text("hint")?.unwrap_or_default(),
            },
            _ => {
                return Err(t!("content-value", at = at));
            }
        };
        let default = match (&kind, value) {
            (Entry::Choice(options), v) => (v.filter(|v| options.contains(v)))
                .unwrap_or(&options[0])
                .clone(),
            (_, Some(v)) => v.clone(),
            _ => "".into(),
        };
        Ok(Input {
            label: p.text("label")?.unwrap_or_else(|| name.clone()),
            keep: p.flag("keep")?.unwrap_or(true),
            action: p.text("action")?,
            name,
            kind,
            default,
        })
    }
}

/// `{ {"Name", "Value"}, {"Status", "Overdue", "error"} }`.
fn fields(value: &Value, at: &str) -> Result<Vec<(String, String, Option<Tone>)>, String> {
    let wrong = || t!("content-field", at = at);
    (items(value).ok_or_else(wrong)?.into_iter())
        .map(|f| {
            // A missing value leaves a hole.
            let part = |i: usize| match f {
                Value::Array(a) => a.get(i),
                Value::Object(o) => o.get(&(i + 1).to_string()),
                _ => None,
            };
            let name = part(0).and_then(plain).ok_or_else(wrong)?;
            let value = part(1).map_or(Some(String::new()), plain);
            let tone = part(2).map_or(Ok(None), |t| tone(t, at))?;
            Ok((name, value.ok_or_else(wrong)?, tone))
        })
        .collect()
}

// ------------------------------------------------------------------ drawing

fn percent(part: f32) -> String {
    format!("{:.0}%", part * 100.0)
}

fn show(ui: &mut Ui, blocks: &[Block], fields: &mut Fields, can_press: bool, did: &mut Did) {
    let mut at = 0;
    while let Some(block) = blocks.get(at) {
        // Consecutive fields are aligned.
        let inputs = blocks[at..].iter().map_while(|b| match b {
            Block::Input(i) => Some(i),
            _ => None,
        });
        let inputs: Vec<&Input> = inputs.collect();
        ui.push_id(at, |ui| {
            if inputs.is_empty() {
                show_block(ui, block, fields, can_press, did);
            } else {
                let width = ui.available_width().min(520.0);
                show_inputs(ui, &inputs, width, fields, can_press, did);
            }
        });
        at += inputs.len().max(1);
    }
}

fn show_block(ui: &mut Ui, block: &Block, fields: &mut Fields, can_press: bool, did: &mut Did) {
    match block {
        Block::Title(text) => {
            ui.add_space(4.0);
            ui.add(egui::Label::new(RichText::new(text).size(15.0).color(theme::strong())).wrap());
        }
        Block::Text(text, tone) => {
            ui.add(egui::Label::new(toned(text, *tone)).wrap());
        }
        Block::Line => {
            ui.separator();
        }
        Block::Canvas(height) => {
            // Without a height, what is left of the window.
            let left = ui.clip_rect().bottom() - ui.cursor().top() - 4.0;
            let height = height.unwrap_or(left.max(CANVAS_H));
            canvas(ui, vec2(ui.available_width(), height), did);
        }
        Block::Fields(all) => {
            egui::Grid::new("fields")
                .num_columns(2)
                .striped(true)
                .show(ui, |ui| {
                    for (name, value, tone) in all {
                        super::key_value(ui, name, toned(value, *tone));
                    }
                });
        }
        Block::Table(grid) => grid.show(ui, Some(TABLE_H), &mut did.show),
        Block::Number(value, label, tone) => {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                let value = RichText::new(value).size(22.0).strong();
                let color = tone.map_or(theme::strong(), Tone::color);
                ui.add(egui::Label::new(value.color(color)).truncate());
                let label = RichText::new(label).small().color(theme::text_dim());
                ui.add(egui::Label::new(label).wrap());
            });
        }
        Block::Progress(part, label, tone) => {
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(toned(percent(*part), *tone));
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        ui.add(egui::Label::new(label).truncate());
                    });
                });
            });
            let fill = tone.map_or(theme::accent(), Tone::color);
            ui.add(egui::ProgressBar::new(*part).desired_height(6.0).fill(fill));
        }
        Block::Button {
            label,
            press,
            confirm,
            strong,
        } => {
            let text = match strong {
                true => RichText::new(label).strong(),
                false => RichText::new(label),
            };
            if let Some(question) = confirm {
                if confirmed(ui, text, question, can_press) {
                    did.press = Some(press.clone());
                }
            } else if ui.add_enabled(can_press, egui::Button::new(text)).clicked() {
                did.press = Some(press.clone());
            }
        }
        Block::Input(i) => {
            let width = ui.available_width().min(520.0);
            show_inputs(ui, &[i], width, fields, can_press, did);
        }
        Block::Row(blocks) => {
            let numbers = blocks.iter().all(|b| matches!(b, Block::Number(..)));
            if numbers && !blocks.is_empty() {
                ui.columns(blocks.len(), |uis| {
                    for (ui, b) in uis.iter_mut().zip(blocks) {
                        show_block(ui, b, fields, can_press, did);
                    }
                });
            } else {
                let line = ui.available_width();
                ui.horizontal_wrapped(|ui| {
                    let mut left = line;
                    for (i, b) in blocks.iter().enumerate() {
                        let width = natural_width(ui, b).min(line);
                        // What does not fit goes to the next line whole.
                        if i > 0 && width > left {
                            ui.end_row();
                            left = line;
                        }
                        let from = ui.cursor().left();
                        ui.push_id(i, |ui| match b {
                            Block::Input(i) => {
                                show_inputs(ui, &[i], width, fields, can_press, did);
                            }
                            b => show_block(ui, b, fields, can_press, did),
                        });
                        left -= (ui.cursor().left() - from).max(width);
                    }
                });
            }
        }
        Block::Group {
            title,
            closed,
            blocks,
        } => {
            egui::CollapsingHeader::new(title)
                .default_open(!closed)
                .show(ui, |ui| show(ui, blocks, fields, can_press, did));
        }
    }
}

/// How much room a button or a field asks for beside others. Zero: whatever is
/// left.
fn natural_width(ui: &Ui, block: &Block) -> f32 {
    let measure = |text: &str| {
        let font = egui::TextStyle::Body.resolve(ui.style());
        let text = text.to_owned();
        let g = ui.painter().layout_no_wrap(text, font, theme::text());
        g.size().x.ceil()
    };
    let space = ui.spacing();
    match block {
        Block::Button { label, .. } => measure(label) + 2.0 * space.button_padding.x + 1.0,
        Block::Input(i) => {
            let label = measure(&i.label) + space.item_spacing.x;
            let field = match &i.kind {
                Entry::Check => return label + space.icon_width + space.icon_spacing,
                Entry::Number => 90.0,
                Entry::Text { lines: 1, .. } => 170.0,
                Entry::Text { .. } => 320.0,
                Entry::Choice(options) => {
                    let texts = options.iter().filter_map(plain);
                    let widest = texts.map(|t| measure(&t)).fold(0.0, f32::max);
                    (widest + space.icon_width + 24.0).clamp(90.0, 280.0)
                }
            };
            label + field
        }
        _ => 0.0,
    }
}

/// The place of the drawing. Whoever asked for the screen fills it.
fn canvas(ui: &mut Ui, size: egui::Vec2, did: &mut Did) {
    let size = size.max(vec2(1.0, 1.0));
    let (response, painter) = ui.allocate_painter(size, Sense::click_and_drag());
    if did.keeps_wheel && response.contains_pointer() {
        ui.input_mut(|i| i.smooth_scroll_delta = egui::Vec2::ZERO);
    }
    did.canvas = Some((response, painter));
}

/// A button that asks first.
fn confirmed(ui: &mut Ui, text: RichText, question: &str, can_press: bool) -> bool {
    let id = ui.scope_id().with("confirm");
    let asking = ui.data(|d| d.get_temp::<bool>(id).unwrap_or_default());
    if !asking {
        if ui.add_enabled(can_press, egui::Button::new(text)).clicked() {
            ui.data_mut(|d| d.insert_temp(id, true));
        }
        return false;
    }
    let mut yes = false;
    ui.horizontal_wrapped(|ui| {
        ui.colored_label(theme::warn(), question);
        yes = ui.add_enabled(can_press, egui::Button::new(text)).clicked();
        if yes || ui.button(t!("cancel")).clicked() {
            ui.data_mut(|d| d.remove::<bool>(id));
        }
    });
    yes
}

fn show_inputs(
    ui: &mut Ui,
    inputs: &[&Input],
    all: f32,
    fields: &mut Fields,
    can_press: bool,
    did: &mut Did,
) {
    let font = egui::TextStyle::Body.resolve(ui.style());
    let widest = (inputs.iter())
        .filter(|i| i.kind != Entry::Check)
        .map(|i| {
            let label = i.label.clone();
            let g = ui
                .painter()
                .layout_no_wrap(label, font.clone(), theme::text());
            g.size().x.ceil()
        })
        .fold(0.0, f32::max);
    // Room for the field, and a label as long as it needs.
    let label_w = widest.min((all - 90.0).max(all * 0.45));
    let gap = ui.spacing().item_spacing.x;
    let w = (all - label_w - gap).max(60.0);
    let h = ui.spacing().interact_size.y;
    for i in inputs {
        let value = (fields.entry(i.name.clone())).or_insert_with(|| i.default.clone());
        let before = value.clone();
        let mut changed = false;
        if let (Entry::Check, Value::Bool(on)) = (&i.kind, &mut *value) {
            changed = ui.checkbox(on, &i.label).changed();
        } else {
            ui.horizontal(|ui| {
                let layout = Layout::left_to_right(Align::Center);
                ui.allocate_ui_with_layout(vec2(label_w, h), layout, |ui| {
                    ui.set_width(label_w);
                    ui.add(egui::Label::new(&i.label).truncate());
                });
                changed = show_entry(ui, i, value, w);
            });
        }
        did.changed |= *value != before;
        let Some(action) = &i.action else {
            let line = matches!(i.kind, Entry::Text { lines: 1, .. });
            did.enter |= changed && line && ui.input(|i| i.key_pressed(egui::Key::Enter));
            continue;
        };
        if changed && can_press {
            did.press = Some(Press {
                action: action.clone(),
                value: value.clone(),
            });
        }
    }
}

/// Says whether the user has finished changing the field.
fn show_entry(ui: &mut Ui, i: &Input, value: &mut Value, w: f32) -> bool {
    match (&i.kind, value) {
        (Entry::Text { lines: 1, hint }, Value::String(text)) => {
            let edit = egui::TextEdit::singleline(text).hint_text(hint);
            ui.add(edit.desired_width(w - 8.0)).lost_focus()
        }
        (Entry::Text { lines, hint }, Value::String(text)) => {
            let edit = egui::TextEdit::multiline(text).hint_text(hint);
            ui.add(edit.desired_width(w - 8.0).desired_rows(*lines))
                .lost_focus()
        }
        (Entry::Number, value) => {
            let mut n = value.as_f64().unwrap_or_default();
            let drag = theme::drag(&mut n)
                .speed(0.0)
                .custom_formatter(|n, _| decimal_mark(n));
            let r = ui.add_sized(vec2(w.min(120.0), 20.0), drag);
            if r.changed() {
                *value = number(n);
            }
            r.lost_focus()
        }
        (Entry::Choice(options), value) => {
            let before = value.clone();
            egui::ComboBox::from_id_salt(&i.name)
                .width(w)
                .truncate()
                .selected_text(plain(value).unwrap_or_default())
                .show_ui(ui, |ui| {
                    for o in options {
                        let text = plain(o).unwrap_or_default();
                        ui.selectable_value(value, o.clone(), text);
                    }
                });
            *value != before
        }
        _ => false,
    }
}

/// 5.0 reaches the script as 5.
fn number(n: f64) -> Value {
    if n.fract() == 0.0 && n.abs() < 1e15 {
        json!(n as i64)
    } else {
        json!(n)
    }
}

// ------------------------------------------------------------------- table

/// A table that a script returned.
#[derive(Debug, PartialEq)]
struct Grid {
    sheet: Sheet,
    /// The element of each row, when the row says which one it is.
    elements: Vec<Option<ElementRef>>,
}

/// Whether the window can take a table of this size.
fn fits(columns: usize, cells: usize) -> Result<(), String> {
    if columns > MAX_COLUMNS || cells > MAX_CELLS {
        return Err(t!(
            "content-table-big",
            columns = MAX_COLUMNS,
            cells = MAX_CELLS
        ));
    }
    Ok(())
}

/// Whether the tables can have this much text.
fn light(bytes: usize) -> Result<(), String> {
    if bytes > MAX_TABLE_TEXT {
        let max = MAX_TABLE_TEXT / (1024 * 1024);
        return Err(t!("content-table-heavy", max = max));
    }
    Ok(())
}

impl Grid {
    /// How much text it has.
    fn weight(&self) -> usize {
        let cells = self.sheet.rows.iter().flatten();
        let text = cells.map(|c| match c {
            Cell::Text(s) => s.len(),
            _ => 8,
        });
        text.sum()
    }

    /// A list of items, what `clareza.find` returns (`items`), or a table with
    /// the chosen columns (`columns` and `rows`).
    fn of(value: &Value) -> Result<Option<Self>, String> {
        if let (Some(columns), Some(rows)) = (value["columns"].as_array(), value["rows"].as_array())
        {
            fits(columns.len(), columns.len() * rows.len())?;
            return Self::chosen(columns, rows).map(Some);
        }
        let items = value.as_array().or_else(|| value["items"].as_array());
        let Some(items) = items.filter(|i| !i.is_empty()) else {
            return Ok(None);
        };
        let objects: Option<Vec<&Map<String, Value>>> =
            items.iter().map(Value::as_object).collect();
        let Some(objects) = objects else {
            return Ok(Some(Self {
                sheet: Sheet {
                    headers: vec![t!("value").into()],
                    rows: items.iter().map(|v| vec![cell(v)]).collect(),
                },
                elements: vec![None; items.len()],
            }));
        };
        let headers = columns(&objects);
        fits(headers.len(), headers.len() * objects.len())?;
        let rows = (objects.iter())
            .map(|o| {
                let cells = headers.iter().map(|h| o.get(h).map_or_else(empty, cell));
                cells.collect()
            })
            .collect();
        Ok(Some(Self {
            sheet: Sheet {
                headers: headers.iter().map(|h| label(h).to_owned()).collect(),
                rows,
            },
            elements: objects.iter().map(|o| element(o)).collect(),
        }))
    }

    fn chosen<'a>(columns: &[Value], rows: &'a [Value]) -> Result<Self, String> {
        let keys: Vec<String> = columns.iter().map(|c| cell_text(&cell(c))).collect();
        let row = |r: &'a Value| {
            let keys = keys.iter().enumerate();
            keys.map(move |(i, key)| match r {
                Value::Array(a) => a.get(i),
                Value::Object(o) => (o.get(key))
                    // A row with a hole arrives with the positions as names.
                    .or_else(|| o.get(&(i + 1).to_string())),
                other => (i == 0).then_some(other),
            })
        };
        // Before any copy.
        light(rows.iter().flat_map(row).flatten().map(size).sum())?;
        let cells = |r| row(r).map(|v| v.map_or_else(empty, cell)).collect();
        Ok(Self {
            sheet: Sheet {
                rows: rows.iter().map(cells).collect(),
                headers: keys.clone(),
            },
            elements: rows.iter().map(|r| element(r.as_object()?)).collect(),
        })
    }

    /// Draws the table, in the whole space or up to this height.
    fn show(&self, ui: &mut Ui, height: Option<f32>, clicked: &mut Option<ElementRef>) {
        let Some(max) = height else {
            return self.show_all(ui, clicked);
        };
        let gap = ui.spacing().item_spacing.y;
        let rows = self.sheet.rows.len() as f32 * (ROW_H + gap);
        // With room for the scroll bar at the bottom.
        let h = (HEADER_H + gap + rows + 12.0).min(max);
        ui.allocate_ui(vec2(ui.available_width(), h), |ui| {
            ui.set_height(h);
            self.show_all(ui, clicked);
        });
    }

    fn show_all(&self, ui: &mut Ui, clicked: &mut Option<ElementRef>) {
        let sheet = &self.sheet;
        // In a narrow panel, the columns squeeze a little to fit.
        let count = sheet.headers.len().max(1) as f32;
        let fits = (ui.available_width() - 14.0) / count - ui.spacing().item_spacing.x;
        let width = if fits < 90.0 { 150.0 } else { fits.min(150.0) };
        egui::ScrollArea::horizontal()
            .id_salt("script-table")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.style_mut().interaction.selectable_labels = false;
                let mut b = TableBuilder::new(ui)
                    .id_salt(("script", &sheet.headers))
                    .striped(true)
                    .resizable(true)
                    .auto_shrink([false, false])
                    .min_scrolled_height(0.0)
                    .sense(Sense::click())
                    .cell_layout(Layout::left_to_right(Align::Center));
                for _ in &sheet.headers {
                    b = b.column(Col::initial(width).at_least(50.0).clip(true));
                }
                b.header(HEADER_H, |mut row| {
                    for h in &sheet.headers {
                        row.col(|ui| {
                            ui.add(egui::Label::new(RichText::new(clipped(h)).strong()).truncate());
                        });
                    }
                })
                .body(|body| {
                    body.rows(ROW_H, sheet.rows.len(), |mut row| {
                        let i = row.index();
                        for c in &sheet.rows[i] {
                            row.col(|ui| {
                                ui.add(egui::Label::new(clipped(&cell_text(c))).truncate());
                            });
                        }
                        let response = row.response();
                        if let Some(e) = &self.elements[i]
                            && (response.on_hover_text(t!("table-click-3d"))).clicked()
                        {
                            *clicked = Some(e.clone());
                        }
                    });
                });
            });
    }

    /// Tab-separated, the way spreadsheets paste.
    fn text(&self) -> String {
        let rows = (self.sheet.rows.iter())
            .map(|r| r.iter().map(cell_text).collect::<Vec<_>>().join("\t"));
        let all: Vec<_> = std::iter::once(self.sheet.headers.join("\t"))
            .chain(rows)
            .collect();
        all.join("\n")
    }
}

/// The keys that appear in any item: first the ones that say what it is, at the
/// end the ones that only identify it.
fn columns(items: &[&Map<String, Value>]) -> Vec<String> {
    const FIRST: [&str; 5] = ["class", "name", "type", "storey", "model"];
    const LAST: [&str; 2] = ["id", "guid"];
    let mut all: Vec<&String> = items.iter().flat_map(|o| o.keys()).collect();
    all.sort_unstable();
    all.dedup();
    let place = |k: &str| {
        let first = FIRST.iter().position(|f| *f == k);
        let last = LAST.iter().position(|l| *l == k);
        first.or(last.map(|i| 100 + i)).unwrap_or(50)
    };
    all.sort_by_key(|k| place(k));
    all.into_iter().cloned().collect()
}

/// The names that come from our functions, as the rest of the window calls
/// them.
fn label(key: &str) -> &str {
    match key {
        "class" => t!("class"),
        "name" => t!("name"),
        "type" => t!("type"),
        "storey" => t!("storey"),
        "model" => t!("model"),
        "guid" => "GlobalId",
        other => other,
    }
}

fn element(item: &Map<String, Value>) -> Option<ElementRef> {
    Some(ElementRef {
        element: item.get("guid")?.as_str()?.to_owned(),
        model: item.get("model").and_then(Value::as_str).map(str::to_owned),
    })
}

fn empty() -> Cell {
    Cell::Text(String::new())
}

fn cell(value: &Value) -> Cell {
    match value {
        Value::Null => empty(),
        Value::String(s) => Cell::Text(s.clone()),
        Value::Bool(b) => Cell::Text(if *b { t!("yes") } else { t!("no") }.into()),
        Value::Number(n) => n
            .as_f64()
            .map_or_else(|| Cell::Text(n.to_string()), Cell::Number),
        // A list or table inside a cell.
        other => Cell::Text(other.to_string()),
    }
}

pub(super) fn cell_text(cell: &Cell) -> String {
    match cell {
        Cell::Text(t) => t.clone(),
        Cell::Number(n) => decimal_mark(n),
    }
}

/// The start of a text, enough for a cell.
fn clipped(text: &str) -> &str {
    let end = text.char_indices().nth(MAX_CELL);
    end.map_or(text, |(end, _)| &text[..end])
}

#[cfg(test)]
#[path = "content_ui_tests.rs"]
mod tests;
