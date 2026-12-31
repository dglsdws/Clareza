//! Spreadsheets that a script reads and writes: CSV and XLSX, only the values.
//! Formulas give their last result, and formats, charts and merged cells are
//! left out.

use std::collections::HashMap;
use std::io::{Cursor, Read, Seek};

use clareza_i18n::t;
use clareza_model::decimal_mark;
use clareza_xml::{Step, walk};
use jiff::ToSpan;
use jiff::civil::{DateTime, date};
use serde_json::{Number, Value};
use zip::ZipArchive;

use crate::dress::{Dress, Style};
use crate::table::{before_formula, csv_text};

/// Cells of a file, counting the empty ones between the others.
pub const MAX_CELLS: usize = 2_000_000;
/// What an XLSX can expand to.
const MAX_TOTAL: u64 = 512 << 20;
/// Of an XLSX.
const MAX_ROW: usize = 1_048_576;
const MAX_COLUMN: usize = 16_384;
/// Letters in a cell, and in the name of a sheet, for Excel.
const MAX_TEXT: usize = 32_767;
const MAX_NAME: usize = 31;

/// A sheet: a cell is a text, a number or a boolean, and an empty one is an
/// empty text.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Page {
    pub name: String,
    pub rows: Vec<Vec<Value>>,
    /// Only to write.
    pub dress: Dress,
}

fn empty() -> Value {
    Value::String(String::new())
}

fn is_empty(cell: &Value) -> bool {
    cell.is_null() || cell == ""
}

/// All the rows with the same number of cells, without the empty ones at the
/// end.
fn squared(mut rows: Vec<Vec<Value>>) -> Result<Vec<Vec<Value>>, String> {
    let used = |r: &Vec<Value>| r.iter().rposition(|c| !is_empty(c)).map_or(0, |i| i + 1);
    let width = rows.iter().map(used).max().unwrap_or(0);
    let height = rows.iter().rposition(|r| used(r) > 0).map_or(0, |i| i + 1);
    if width.saturating_mul(height) > MAX_CELLS {
        return Err(t!("sheet-big", n = MAX_CELLS));
    }
    rows.truncate(height);
    for row in &mut rows {
        row.resize(width, empty());
    }
    Ok(rows)
}

// ---------------------------------------------------------------------- CSV

/// The separator that appears the most in the first line with something.
fn separator_of(text: &str) -> char {
    let mut counts = [('\t', 0), (';', 0), (',', 0)];
    let mut quoted = false;
    let mut any = false;
    for c in text.chars() {
        match c {
            '"' => quoted = !quoted,
            '\n' if !quoted && any => break,
            _ if !quoted => {
                any |= !c.is_whitespace();
                if let Some(n) = counts.iter_mut().find(|n| n.0 == c) {
                    n.1 += 1;
                }
            }
            _ => {}
        }
    }
    // In a tie, the first: a comma may be of a number.
    let most = counts.iter().map(|n| n.1).max().unwrap_or(0);
    counts.iter().find(|n| n.1 == most).map_or(',', |n| n.0)
}

/// Every cell is a text, just as it is in the file: only whoever made it knows
/// whether `1.234` is one or one thousand.
pub fn read_csv(name: &str, text: &str) -> Result<Page, String> {
    // A first line that Excel uses to say which one it is.
    let first = text.lines().next().unwrap_or_default().trim_end();
    let said = first.strip_prefix("sep=").and_then(|s| {
        let mut all = s.chars();
        all.next().filter(|_| all.next().is_none())
    });
    let (separator, text) = match said {
        Some(c) => (c, text.split_once('\n').map_or("", |(_, rest)| rest)),
        None => (separator_of(text), text),
    };
    let (mut rows, mut row, mut cell) = (Vec::new(), Vec::new(), String::new());
    let (mut quoted, mut cells) = (false, 0);
    let mut end = |row: &mut Vec<Value>, cell: &mut String| {
        cells += 1;
        row.push(Value::String(without_guard(std::mem::take(cell))));
        match cells > MAX_CELLS {
            true => Err(t!("sheet-big", n = MAX_CELLS)),
            false => Ok(()),
        }
    };
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                chars.next();
                cell.push('"');
            }
            '"' if quoted => quoted = false,
            _ if quoted => cell.push(c),
            // In the middle of a text, it is only a letter: 3" pipe.
            '"' if cell.is_empty() => quoted = true,
            '\r' if chars.peek() == Some(&'\n') => {}
            '\n' | '\r' => {
                end(&mut row, &mut cell)?;
                rows.push(std::mem::take(&mut row));
            }
            _ if c == separator => end(&mut row, &mut cell)?,
            _ => cell.push(c),
        }
    }
    if !row.is_empty() || !cell.is_empty() {
        end(&mut row, &mut cell)?;
        rows.push(row);
    }
    Ok(Page {
        name: name.to_owned(),
        rows: squared(rows)?,
        dress: Dress::default(),
    })
}

/// Takes out the mark that [`csv_text`] adds, so that a text that goes and
/// comes back is the same.
fn without_guard(cell: String) -> String {
    match cell.strip_prefix('\'') {
        Some(rest)
            if rest
                .trim_start_matches(before_formula)
                .starts_with(['=', '+', '-', '@']) =>
        {
            rest.to_owned()
        }
        Some(rest) if rest.starts_with(['\t', '\r', '\n']) => rest.to_owned(),
        _ => cell,
    }
}

/// With the separator and the decimal mark that the spreadsheets of this
/// language expect.
pub fn to_csv(page: &Page) -> String {
    let separator = match clareza_i18n::decimal() {
        ',' => ";",
        _ => ",",
    };
    let mut out = String::from("\u{feff}");
    for row in &page.rows {
        for (i, cell) in row.iter().enumerate() {
            if i > 0 {
                out.push_str(separator);
            }
            match cell {
                Value::Number(n) => out.push_str(&decimal_mark(n)),
                Value::Bool(b) => out.push_str(if *b { "TRUE" } else { "FALSE" }),
                Value::String(s) => out.push_str(&csv_text(s, separator)),
                _ => {}
            }
        }
        out.push_str("\r\n");
    }
    out
}

// --------------------------------------------------------------------- XLSX

struct Book<R> {
    zip: ZipArchive<R>,
    left: u64,
}

impl<R: Read + Seek> Book<R> {
    fn part(&mut self, path: &str) -> Result<Option<String>, String> {
        let Ok(file) = self.zip.by_name(path) else {
            return Ok(None);
        };
        let mut bytes = Vec::new();
        file.take(self.left + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| e.to_string())?;
        self.left = (self.left.checked_sub(bytes.len() as u64))
            .ok_or_else(|| t!("sheet-big", n = MAX_CELLS))?;
        let text = String::from_utf8_lossy(&bytes);
        Ok(Some(text.trim_start_matches('\u{feff}').to_owned()))
    }

    fn need(&mut self, path: &str) -> Result<String, String> {
        self.part(path)?.ok_or_else(|| t!("sheet-bad").into())
    }
}

pub fn read_xlsx(bytes: &[u8]) -> Result<Vec<Page>, String> {
    let zip = ZipArchive::new(Cursor::new(bytes)).map_err(|_| t!("sheet-bad"))?;
    let mut book = Book {
        zip,
        left: MAX_TOTAL,
    };
    let (mut sheets, mut from_1904) = (Vec::new(), false);
    walk(&book.need("xl/workbook.xml")?, |step| {
        if let Step::Open(tag) = step {
            if tag.is("sheet") {
                // A chart has a sheet of its own, but no cells.
                sheets.push((tag.attr("name"), tag.attr("id")));
            } else if tag.is("workbookPr") {
                from_1904 = tag
                    .attr("date1904")
                    .is_some_and(|v| v == "1" || v == "true");
            }
        }
        Ok(())
    })?;
    let mut places = Vec::new();
    walk(&book.need("xl/_rels/workbook.xml.rels")?, |step| {
        if let Step::Open(tag) = step
            && tag.is("Relationship")
            && let (Some(id), Some(target)) = (tag.attr("Id"), tag.attr("Target"))
        {
            let path = match target.strip_prefix('/') {
                Some(whole) => whole.to_owned(),
                None => format!("xl/{target}"),
            };
            places.push((id, path));
        }
        Ok(())
    })?;
    let words = match book.part("xl/sharedStrings.xml")? {
        Some(xml) => shared(&xml)?,
        None => Vec::new(),
    };
    let dates = match book.part("xl/styles.xml")? {
        Some(xml) => date_styles(&xml)?,
        None => Vec::new(),
    };
    let mut pages = Vec::new();
    let mut cells = 0;
    for (name, id) in sheets {
        let place = places.iter().find(|(i, _)| Some(i) == id.as_ref());
        let Some((_, path)) = place.filter(|(_, p)| p.contains("worksheets/")) else {
            continue;
        };
        let look = Look {
            words: &words,
            dates: &dates,
            from_1904,
        };
        let rows = look.rows(&book.need(path)?)?;
        cells += rows.iter().map(Vec::len).sum::<usize>();
        if cells > MAX_CELLS {
            return Err(t!("sheet-big", n = MAX_CELLS));
        }
        pages.push(Page {
            name: name.unwrap_or_default(),
            rows,
            dress: Dress::default(),
        });
    }
    Ok(pages)
}

/// XML has one kind of line break, whatever the file was written with.
fn push(all: &mut String, text: &str) {
    match text.contains('\r') {
        true => all.push_str(&text.replace("\r\n", "\n")),
        false => all.push_str(text),
    }
}

/// The texts that the cells point to.
fn shared(xml: &str) -> Result<Vec<String>, String> {
    let mut all: Vec<String> = Vec::new();
    // How deep it is inside a text, and inside the reading aid of Japanese.
    let (mut path, mut aid) = (Vec::new(), 0);
    walk(xml, |step| {
        match step {
            Step::Open(tag) => {
                let kind = ["si", "t", "rPh"].into_iter().find(|n| tag.is(n));
                match kind {
                    Some("si") => all.push(String::new()),
                    Some("rPh") => aid += 1,
                    _ => {}
                }
                path.push(kind);
            }
            Step::Text(text) if aid == 0 && path.last() == Some(&Some("t")) => {
                if let Some(last) = all.last_mut() {
                    push(last, text);
                }
            }
            Step::Text(_) => {}
            Step::Close => {
                if path.pop() == Some(Some("rPh")) {
                    aid -= 1;
                }
            }
        }
        Ok(())
    })?;
    Ok(all)
}

/// For each style of a cell, whether its number is a date.
fn date_styles(xml: &str) -> Result<Vec<bool>, String> {
    let (mut own, mut out) = (Vec::new(), Vec::new());
    let (mut depth, mut inside) = (0, None);
    walk(xml, |step| {
        match step {
            Step::Open(tag) => {
                depth += 1;
                if tag.is("numFmt") {
                    let id = tag.attr("numFmtId").and_then(|n| n.parse::<u32>().ok());
                    let code = tag.attr("formatCode").unwrap_or_default();
                    own.extend(id.filter(|_| is_date(&code)));
                } else if tag.is("cellXfs") {
                    inside = Some(depth);
                } else if tag.is("xf") && inside.is_some() {
                    let id = tag.attr("numFmtId").and_then(|n| n.parse().ok());
                    out.push(id.is_some_and(|id: u32| {
                        matches!(id, 14..=22 | 27..=36 | 45..=47 | 50..=58) || own.contains(&id)
                    }));
                }
            }
            Step::Text(_) => {}
            Step::Close => {
                if inside == Some(depth) {
                    inside = None;
                }
                depth -= 1;
            }
        }
        Ok(())
    })?;
    Ok(out)
}

/// A number format with a day, a month, a year or an hour, outside of what it
/// only repeats: `"dias"`, `\d`, `[Red]`.
fn is_date(code: &str) -> bool {
    let mut chars = code.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => while chars.next().is_some_and(|c| c != '"') {},
            '\\' | '_' | '*' => {
                chars.next();
            }
            '[' => {
                let inside: String = chars.by_ref().take_while(|c| *c != ']').collect();
                // Hours that go past 24: [h]:mm.
                if !inside.is_empty() && inside.chars().all(|c| "hmsHMS".contains(c)) {
                    return true;
                }
            }
            // The second part is for negative numbers.
            ';' => return false,
            c if "dmyhsDMYHS".contains(c) => return true,
            _ => {}
        }
    }
    false
}

/// `C5` → (4, 2).
pub fn place(text: &str) -> Option<(usize, usize)> {
    let digits = text.find(|c: char| c.is_ascii_digit())?;
    let (letters, digits) = text.split_at(digits);
    let mut column = 0usize;
    for c in letters.bytes() {
        let n = c
            .to_ascii_uppercase()
            .checked_sub(b'A')
            .filter(|n| *n < 26)?;
        column = column.checked_mul(26)?.checked_add(usize::from(n) + 1)?;
    }
    let row: usize = digits.parse().ok()?;
    let (row, column) = (row.checked_sub(1)?, column.checked_sub(1)?);
    (row < MAX_ROW && column < MAX_COLUMN).then_some((row, column))
}

/// What the cells of a file need to be understood.
struct Look<'a> {
    words: &'a [String],
    dates: &'a [bool],
    from_1904: bool,
}

/// The cell being read.
#[derive(Default)]
struct Cell {
    at: (usize, usize),
    kind: String,
    is_date: bool,
    text: String,
}

impl Look<'_> {
    fn rows(&self, xml: &str) -> Result<Vec<Vec<Value>>, String> {
        let mut found: Vec<((usize, usize), Value)> = Vec::new();
        let mut path: Vec<Option<&str>> = Vec::new();
        let mut cell = Cell::default();
        // Where the next one goes, if it does not say.
        let (mut row, mut column) = (0, 0);
        let mut started = false;
        walk(xml, |step| {
            match step {
                Step::Open(tag) => {
                    let known = ["row", "c", "v", "t", "rPh"];
                    let kind = known.into_iter().find(|n| tag.is(n));
                    match kind {
                        Some("row") => {
                            let said = tag.attr("r").and_then(|r| r.parse::<usize>().ok());
                            let next = if started { row + 1 } else { 0 };
                            row = said.map_or(next, |r| r.saturating_sub(1)).min(MAX_ROW);
                            (started, column) = (true, 0);
                        }
                        Some("c") => {
                            let at = tag.attr("r").and_then(|r| place(&r));
                            let style = tag.attr("s").and_then(|s| s.parse::<usize>().ok());
                            cell = Cell {
                                at: at.unwrap_or((row, column)),
                                kind: tag.attr("t").unwrap_or_default(),
                                is_date: style
                                    .is_some_and(|s| self.dates.get(s).is_some_and(|d| *d)),
                                text: String::new(),
                            };
                            column = cell.at.1 + 1;
                        }
                        _ => {}
                    }
                    path.push(kind);
                }
                Step::Text(text) => {
                    let inline = cell.kind == "inlineStr";
                    let wanted = if inline { "t" } else { "v" };
                    if path.last() == Some(&Some(wanted)) && !path.contains(&Some("rPh")) {
                        push(&mut cell.text, text);
                    }
                }
                Step::Close => {
                    if path.pop() == Some(Some("c")) {
                        let cell = std::mem::take(&mut cell);
                        let at = cell.at;
                        if at.0 >= MAX_ROW || at.1 >= MAX_COLUMN {
                            return Err(t!("sheet-bad").into());
                        }
                        let value = self.value(cell);
                        if !is_empty(&value) {
                            found.push((at, value));
                        }
                        if found.len() > MAX_CELLS {
                            return Err(t!("sheet-big", n = MAX_CELLS));
                        }
                    }
                }
            }
            Ok(())
        })?;
        let height = found.iter().map(|(at, _)| at.0 + 1).max().unwrap_or(0);
        let width = found.iter().map(|(at, _)| at.1 + 1).max().unwrap_or(0);
        if height.saturating_mul(width) > MAX_CELLS {
            return Err(t!("sheet-big", n = MAX_CELLS));
        }
        let mut rows = vec![vec![empty(); width]; height];
        for ((row, column), value) in found {
            rows[row][column] = value;
        }
        Ok(rows)
    }

    fn value(&self, cell: Cell) -> Value {
        match &*cell.kind {
            "s" => {
                let i = cell.text.trim().parse::<usize>().ok();
                let word = i.and_then(|i| self.words.get(i));
                word.map_or_else(empty, |w| w.as_str().into())
            }
            "b" => Value::Bool(cell.text.trim() == "1"),
            // The result of a formula, a text of its own, an error (`#N/A`) and
            // a date already written.
            "str" | "inlineStr" | "e" | "d" => cell.text.into(),
            _ => {
                let Ok(n) = cell.text.trim().parse::<f64>() else {
                    return cell.text.into();
                };
                let date = (cell.is_date).then(|| self.date(n)).flatten();
                date.map_or_else(|| number(n), Value::from)
            }
        }
    }

    /// Days since 1900 (or 1904) → `2026-12-30`, `2026-12-30 14:30:00`, or only
    /// `14:30:00`.
    fn date(&self, n: f64) -> Option<String> {
        let start: DateTime = match self.from_1904 {
            true => date(1904, 1, 1).into(),
            // Excel counts a February 29, 1900, which did not exist.
            false if n < 60.0 => date(1899, 12, 31).into(),
            false => date(1899, 12, 30).into(),
        };
        if !(0.0..3_000_000.0).contains(&n) {
            return None;
        }
        let days = n.trunc() as i64;
        let seconds = (n.fract() * 86_400.0).round() as i64;
        let at = start.checked_add(days.days()).ok()?;
        let at = at.checked_add(seconds.seconds()).ok()?;
        Some(match (days, seconds) {
            (0, s) if s > 0 => at.strftime("%H:%M:%S").to_string(),
            (_, 0) => at.strftime("%Y-%m-%d").to_string(),
            _ => at.strftime("%Y-%m-%d %H:%M:%S").to_string(),
        })
    }
}

/// `5`, and not `5.0`.
fn number(n: f64) -> Value {
    if n.fract() == 0.0 && n.abs() < 9e15 {
        return Value::from(n as i64);
    }
    Number::from_f64(n).map_or(Value::Null, Value::Number)
}

/// A sheet name that Excel takes.
fn sheet_name(name: &str, i: usize) -> String {
    let clean: String = (name.chars())
        .filter(|c| !r"[]:*?/\".contains(*c) && !c.is_control())
        .take(MAX_NAME)
        .collect();
    let clean = clean.trim().trim_matches('\'').trim();
    match clean.is_empty() {
        true => format!("{} {}", t!("sheet-name"), i + 1),
        false => clean.to_owned(),
    }
}

/// A date or a time as [`Look::date`] writes it.
fn iso(text: &str) -> Option<&str> {
    let is_date = |t: &str| t.len() == 10 && t.parse::<jiff::civil::Date>().is_ok();
    let is_time = |t: &str| t.len() == 8 && t.parse::<jiff::civil::Time>().is_ok();
    let good = match text.split_once(' ') {
        Some((day, time)) => is_date(day) && is_time(time),
        None => is_date(text) || is_time(text),
    };
    good.then_some(text)
}

pub fn to_xlsx(pages: &[Page]) -> Result<Vec<u8>, String> {
    use rust_xlsxwriter::{DataValidation, ExcelDateTime, Format, Workbook, XlsxError};
    let mut book = Workbook::new();
    for (i, page) in pages.iter().enumerate() {
        if page.rows.len() > MAX_ROW || page.rows.iter().any(|r| r.len() > MAX_COLUMN) {
            return Err(t!("table-too-long").into());
        }
        let mut write = || -> Result<(), XlsxError> {
            let ws = book.add_worksheet();
            ws.set_name(sheet_name(&page.name, i))?;
            let dress = &page.dress;
            let mut looks: HashMap<Style, Format> = HashMap::new();
            let mut look = |r: usize, c: usize| {
                let style = dress.style(r, c);
                if style.is_plain() {
                    return None;
                }
                let new = || style.to_excel();
                let format = looks.entry(style.clone()).or_insert_with(new).clone();
                Some((format, style.format.is_some_and(|f| is_date(&f))))
            };
            // First, because it also writes the first cell.
            for &(a, b) in &dress.merge {
                let format = look(a.0, a.1).map_or_else(Format::new, |f| f.0);
                let [r, c, r2, c2] = [a.0 as u32, a.1 as u32, b.0 as u32, b.1 as u32];
                ws.merge_range(r, c as u16, r2, c2 as u16, "", &format)?;
            }
            let mut widths: Vec<usize> = Vec::new();
            for (r, row) in page.rows.iter().enumerate() {
                widths.resize(widths.len().max(row.len()), 0);
                let merged: Vec<_> = (dress.merge.iter())
                    .filter(|(a, b)| (a.0..=b.0).contains(&r))
                    .collect();
                for (c, cell) in row.iter().enumerate() {
                    let merged = merged.iter().find(|(a, b)| (a.1..=b.1).contains(&c));
                    // Only the first one of them has something inside.
                    if merged.is_some_and(|(a, _)| (r, c) != *a) {
                        continue;
                    }
                    let (format, is_date) = look(r, c).unwrap_or_default();
                    let (r, column) = (r as u32, c as u16);
                    let letters = match cell {
                        Value::Number(n) => {
                            let n = n.as_f64().unwrap_or_default();
                            ws.write_number_with_format(r, column, n, &format)?;
                            10
                        }
                        Value::Bool(b) => {
                            ws.write_boolean_with_format(r, column, *b, &format)?;
                            6
                        }
                        // As it comes from a spreadsheet, it goes back as a date.
                        Value::String(s) if is_date && let Some(at) = iso(s) => {
                            let at = ExcelDateTime::parse_from_str(at)?;
                            ws.write_datetime_with_format(r, column, &at, &format)?;
                            10
                        }
                        Value::String(s) if !s.is_empty() => {
                            let cut: String = s.chars().take(MAX_TEXT).collect();
                            let letters = cut.chars().count();
                            ws.write_string_with_format(r, column, cut, &format)?;
                            letters
                        }
                        _ => {
                            ws.write_blank(r, column, &format)?;
                            0
                        }
                    };
                    // The start is enough to know the width, and what is merged
                    // is wider than its column.
                    if r < 500 && merged.is_none() {
                        widths[c] = widths[c].max(letters);
                    }
                }
            }
            for (c, width) in widths.into_iter().enumerate() {
                ws.set_column_width(c as u16, (width + 2).clamp(8, 60) as f64)?;
            }
            for (c, column) in dress.columns.iter().enumerate() {
                if let Some(width) = column.width {
                    ws.set_column_width(c as u16, width)?;
                }
                if !column.options.is_empty() && page.rows.len() > dress.first() {
                    let list = DataValidation::new().allow_list_strings(&column.options)?;
                    let (from, to) = (dress.first() as u32, page.rows.len() as u32 - 1);
                    ws.add_data_validation(from, c as u16, to, c as u16, &list)?;
                }
            }
            if dress.freeze != (0, 0) {
                ws.set_freeze_panes(dress.freeze.0, dress.freeze.1)?;
            }
            let width = page.rows.iter().map(Vec::len).max().unwrap_or(0);
            if dress.filter && width > 0 {
                let top = dress.first() as u32 - 1;
                let end = (page.rows.len() as u32 - 1).max(top);
                ws.autofilter(top, 0, end, width as u16 - 1)?;
            }
            Ok(())
        };
        write().map_err(|e| e.to_string())?;
    }
    book.save_to_buffer().map_err(|e| e.to_string())
}

#[cfg(test)]
#[path = "sheets_tests.rs"]
mod tests;
