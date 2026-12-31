use clareza_i18n::t;
use std::collections::HashMap;
use std::path::Path;

use crate::args::{param_offsets, parse_complex, parse_param_at, parse_params};
use crate::cursor::Cursor;
use crate::error::{Diagnostic, ErrorKind, Severity, StepError, line_of};
use crate::value::Value;

/// Number of an instance (`#123` → `123`).
pub type EntityId = u32;

/// Index of a type name in the file's type table.
pub type TypeId = u16;

/// Indexed instance: stores only the position of the arguments in the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EntityRecord {
    pub id: EntityId,
    /// `None` for complex instances (`#1=(IFCA() IFCB());`).
    pub type_id: Option<TypeId>,
    /// Start of the statement (`#`).
    stmt_start: u32,
    /// End of the statement (right after `;`).
    stmt_end: u32,
    /// Start of the arguments (right after the `(`).
    start: u32,
    /// End of the arguments (position of the `)`).
    end: u32,
}

impl EntityRecord {
    /// Byte offset of the arguments in the file.
    pub fn offset(&self) -> usize {
        self.start as usize
    }

    /// Byte range of the arguments `(start..end)` (without the outer
    /// parentheses).
    pub fn args_span(&self) -> (usize, usize) {
        (self.start as usize, self.end as usize)
    }

    /// Byte range of the whole statement (`#id=...;`).
    pub fn stmt_span(&self) -> (usize, usize) {
        (self.stmt_start as usize, self.stmt_end as usize)
    }
}

/// Instance of the HEADER section (`FILE_DESCRIPTION`, `FILE_NAME`,
/// `FILE_SCHEMA`...).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeaderRecord {
    pub name: String,
    start: usize,
    end: usize,
}

impl HeaderRecord {
    /// Byte range of the arguments, without the outer parentheses.
    pub fn args_span(&self) -> (usize, usize) {
        (self.start, self.end)
    }
}

/// Index id → position in `records`.
#[derive(Debug)]
enum IdIndex {
    /// Dense ids: `slots[id] = position + 1` (0 = absent).
    Dense(Vec<u32>),
    Sparse(HashMap<EntityId, u32>),
}

/// STEP file loaded in memory and indexed.
#[derive(Debug)]
pub struct StepFile {
    data: Vec<u8>,
    header: Vec<HeaderRecord>,
    records: Vec<EntityRecord>,
    type_names: Vec<Box<str>>,
    type_lookup: HashMap<Box<str>, TypeId>,
    id_index: IdIndex,
    max_id: EntityId,
    diagnostics: Vec<Diagnostic>,
    /// Position right before the `ENDSEC;` of the `DATA;` section (where new
    /// instances go).
    data_end: usize,
    /// See [`StepFile::is_cut_short`].
    cut_short: bool,
    /// If the file was opened from an `.ifczip`, stores the internal name of
    /// the `.ifc`.
    zip_entry_name: Option<String>,
    /// Start of each argument of the large instances already queried by
    /// [`StepFile::arg`], by record position. Relationships with thousands of
    /// members are queried once per member; without this, each query would walk
    /// the whole list again.
    arg_offsets: std::sync::RwLock<HashMap<u32, std::sync::Arc<[u32]>>>,
}

/// Instances above this size (bytes) have their argument starts stored.
const BIG_RECORD: u32 = 1024;

impl StepFile {
    /// Reads and indexes a file from disk.
    pub fn open(path: impl AsRef<Path>) -> std::io::Result<Result<Self, StepError>> {
        let data = std::fs::read(path)?;
        Ok(Self::from_bytes(data))
    }

    /// Indexes a file already loaded in memory (`.ifc` or `.ifczip`).
    pub fn from_bytes(data: Vec<u8>) -> Result<Self, StepError> {
        let (data, zip_entry_name) = if crate::zip::is_zip(&data) {
            let (raw, name) =
                crate::zip::extract_ifc_with_name(&data).map_err(|kind| StepError {
                    kind,
                    offset: 0,
                    line: 1,
                })?;
            (raw, Some(name))
        } else {
            (data, None)
        };
        if data.len() > u32::MAX as usize {
            return Err(StepError {
                kind: ErrorKind::FileTooLarge,
                offset: 0,
                line: 1,
            });
        }
        let mut idx = Indexer::default();
        if let Err((kind, offset)) = idx.run(&data) {
            return Err(StepError {
                kind,
                offset,
                line: line_of(&data, offset),
            });
        }

        let Indexer {
            header,
            records,
            type_names,
            type_lookup,
            mut diagnostics,
            data_end,
        } = idx;
        let cut_short = (diagnostics.iter()).any(|d| d.kind == ErrorKind::MissingEndSection);
        let id_index = build_id_index(&records, &mut diagnostics);
        let max_id = records.iter().map(|r| r.id).max().unwrap_or(0);
        fill_lines(&data, &mut diagnostics);

        Ok(Self {
            data,
            header,
            records,
            type_names,
            type_lookup,
            id_index,
            max_id,
            diagnostics,
            data_end,
            cut_short,
            zip_entry_name,
            arg_offsets: Default::default(),
        })
    }

    pub fn bytes(&self) -> &[u8] {
        &self.data
    }

    pub fn header(&self) -> &[HeaderRecord] {
        &self.header
    }

    /// Arguments of a HEADER instance, e.g. `"FILE_SCHEMA"`.
    pub fn header_args(&self, name: &str) -> Option<Vec<Value<'_>>> {
        let rec = self
            .header
            .iter()
            .find(|h| h.name.eq_ignore_ascii_case(name))?;
        parse_params(&self.data, rec.start, rec.end).ok()
    }

    /// Identifiers declared in `FILE_SCHEMA`, e.g. `["IFC4"]`.
    pub fn schema_identifiers(&self) -> Vec<String> {
        let Some(args) = self.header_args("FILE_SCHEMA") else {
            return Vec::new();
        };
        args.first()
            .and_then(Value::as_list)
            .map(|l| {
                l.iter()
                    .filter_map(|v| v.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// All instances, in file order.
    pub fn records(&self) -> &[EntityRecord] {
        &self.records
    }

    pub fn len(&self) -> usize {
        self.records.len()
    }

    pub fn is_empty(&self) -> bool {
        self.records.is_empty()
    }

    /// Instance by number (`#id`).
    pub fn get(&self, id: EntityId) -> Option<&EntityRecord> {
        self.records.get(self.index_of(id)?)
    }

    /// Position of instance `#id` in [`StepFile::records`].
    pub fn index_of(&self, id: EntityId) -> Option<usize> {
        let pos = match &self.id_index {
            IdIndex::Dense(slots) => slots.get(id as usize).copied().filter(|&p| p != 0)? - 1,
            IdIndex::Sparse(map) => *map.get(&id)?,
        };
        Some(pos as usize)
    }

    /// Type names found in the file, in uppercase. The index is the [`TypeId`].
    pub fn type_names(&self) -> &[Box<str>] {
        &self.type_names
    }

    pub fn type_name(&self, type_id: TypeId) -> &str {
        &self.type_names[type_id as usize]
    }

    /// [`TypeId`] of a type name (case-insensitive).
    pub fn type_id(&self, name: &str) -> Option<TypeId> {
        self.type_lookup
            .get(name.to_ascii_uppercase().as_str())
            .copied()
    }

    /// Type name of an instance, or `None` if it is complex.
    pub fn record_type_name(&self, rec: &EntityRecord) -> Option<&str> {
        rec.type_id.map(|t| self.type_name(t))
    }

    /// Parses the arguments of an instance.
    ///
    /// For complex instances, returns a list of `Typed(nome, List(params))`.
    pub fn args(&self, rec: &EntityRecord) -> Result<Vec<Value<'_>>, StepError> {
        let (start, end) = (rec.start as usize, rec.end as usize);
        let result = match rec.type_id {
            Some(_) => parse_params(&self.data, start, end),
            None => parse_complex(&self.data, start, end),
        };
        result.map_err(|(kind, offset)| StepError {
            kind,
            offset,
            line: line_of(&self.data, offset),
        })
    }

    /// Only the argument at position `index` (0-based). Cheaper than
    /// [`StepFile::args`] when the instance has large lists before it.
    /// `Ok(None)` if the instance has fewer arguments.
    pub fn arg(&self, rec: &EntityRecord, index: usize) -> Result<Option<Value<'_>>, StepError> {
        let (start, end) = (rec.start as usize, rec.end as usize);
        let result = match rec.type_id {
            Some(_) if rec.end - rec.start > BIG_RECORD => {
                self.big_offsets(rec)
                    .and_then(|offs| match offs.get(index) {
                        Some(&at) => parse_param_at(&self.data, at as usize, end, 0),
                        None => Ok(None),
                    })
            }
            Some(_) => parse_param_at(&self.data, start, end, index),
            None => parse_complex(&self.data, start, end).map(|v| v.into_iter().nth(index)),
        };
        result.map_err(|(kind, offset)| StepError {
            kind,
            offset,
            line: line_of(&self.data, offset),
        })
    }

    fn big_offsets(&self, rec: &EntityRecord) -> Result<std::sync::Arc<[u32]>, (ErrorKind, usize)> {
        if let Some(o) = self
            .arg_offsets
            .read()
            .ok()
            .and_then(|m| m.get(&rec.start).cloned())
        {
            return Ok(o);
        }
        let offs: std::sync::Arc<[u32]> =
            param_offsets(&self.data, rec.start as usize, rec.end as usize)?.into();
        if let Ok(mut m) = self.arg_offsets.write() {
            m.insert(rec.start, offs.clone());
        }
        Ok(offs)
    }

    /// Non-fatal problems found during indexing.
    pub fn diagnostics(&self) -> &[Diagnostic] {
        &self.diagnostics
    }

    /// The file ends in the middle of the data (a download or a copy that
    /// stopped halfway): what came after is lost. When only the last line of
    /// the file is missing, nothing is.
    pub fn is_cut_short(&self) -> bool {
        self.cut_short
    }

    /// Line (1-based) of a file offset.
    pub fn line_of(&self, offset: usize) -> usize {
        line_of(&self.data, offset)
    }

    /// Byte offset of the start of the `ENDSEC;` of the `DATA;` section (or end
    /// of the file).
    pub fn data_end(&self) -> usize {
        self.data_end
    }

    /// Largest `EntityId` present in the file (`0` if empty).
    pub fn max_entity_id(&self) -> EntityId {
        self.max_id
    }

    /// Name of the `.ifc` entry inside the `.ifczip`, when applicable.
    pub fn zip_entry_name(&self) -> Option<&str> {
        self.zip_entry_name.as_deref()
    }
}

#[derive(Default)]
struct Indexer {
    header: Vec<HeaderRecord>,
    records: Vec<EntityRecord>,
    type_names: Vec<Box<str>>,
    type_lookup: HashMap<Box<str>, TypeId>,
    diagnostics: Vec<Diagnostic>,
    data_end: usize,
}

type Fatal = (ErrorKind, usize);

impl Indexer {
    fn diag(&mut self, severity: Severity, kind: ErrorKind, offset: usize) {
        // The line is filled in later, in a single pass (see `fill_lines`).
        self.diagnostics.push(Diagnostic {
            severity,
            kind,
            offset,
            line: 0,
        });
    }

    fn run(&mut self, data: &[u8]) -> Result<(), Fatal> {
        let start = if data.starts_with(&[0xEF, 0xBB, 0xBF]) {
            3
        } else {
            0
        };
        let mut c = Cursor::new(data, start);

        c.skip_ws().map_err(|k| (k, c.pos))?;
        if !c.keyword_is("ISO-10303-21") {
            return Err((ErrorKind::MissingMagic, c.pos));
        }
        expect_semicolon(&mut c)?;

        c.skip_ws().map_err(|k| (k, c.pos))?;
        let header_pos = c.pos;
        if !c.keyword_is("HEADER") {
            return Err((ErrorKind::MissingHeader, header_pos));
        }
        expect_semicolon(&mut c)?;
        self.header_section(&mut c)?;

        let mut saw_data = false;
        loop {
            if let Err(k) = c.skip_ws() {
                self.diag(Severity::Error, k, c.err_pos);
            }
            if c.at_end() {
                self.diag(Severity::Warning, ErrorKind::MissingEnd, c.pos);
                break;
            }
            let pos = c.pos;
            match c.keyword().map(str::to_ascii_uppercase).as_deref() {
                Some("DATA") => {
                    // IFC uses `DATA;`; the form with parameters (`DATA(...)`)
                    // is also accepted.
                    if c.skip_ws().is_ok() && c.eat(b'(') {
                        c.skip_balanced().map_err(|k| (k, c.pos))?;
                    }
                    expect_semicolon(&mut c)?;
                    saw_data = true;
                    self.data_section(&mut c);
                }
                Some("END-ISO-10303-21") => break,
                Some(other @ ("ANCHOR" | "REFERENCE" | "SIGNATURE")) => {
                    self.diag(
                        Severity::Warning,
                        ErrorKind::UnknownSection(other.into()),
                        pos,
                    );
                    skip_section(&mut c);
                }
                Some(other) => {
                    self.diag(
                        Severity::Error,
                        ErrorKind::UnknownSection(other.into()),
                        pos,
                    );
                    break;
                }
                None => {
                    let found = c.describe_here();
                    self.diag(
                        Severity::Error,
                        ErrorKind::Expected {
                            expected: t!("read-want-data"),
                            found,
                        },
                        pos,
                    );
                    break;
                }
            }
        }
        if !saw_data {
            return Err((ErrorKind::MissingDataSection, c.pos));
        }
        Ok(())
    }

    fn header_section(&mut self, c: &mut Cursor<'_>) -> Result<(), Fatal> {
        loop {
            c.skip_ws().map_err(|k| (k, c.pos))?;
            let pos = c.pos;
            let Some(name) = c.keyword() else {
                if c.at_end() {
                    return Err((ErrorKind::MissingEndSection, pos));
                }
                let found = c.describe_here();
                return Err((
                    ErrorKind::Expected {
                        expected: t!("read-want-header"),
                        found,
                    },
                    pos,
                ));
            };
            if name.eq_ignore_ascii_case("ENDSEC") {
                return expect_semicolon(c);
            }
            c.skip_ws().map_err(|k| (k, c.pos))?;
            if !c.eat(b'(') {
                let found = c.describe_here();
                return Err((
                    ErrorKind::Expected {
                        expected: "'('",
                        found,
                    },
                    c.pos,
                ));
            }
            let start = c.pos;
            let end = match c.skip_balanced() {
                Ok(end) => end,
                // Unterminated text: loses only this header statement.
                Err(k @ ErrorKind::UnterminatedString) if !c.at_end() => {
                    self.diag(Severity::Error, k, pos);
                    continue;
                }
                Err(k) => return Err((k, c.pos)),
            };
            expect_semicolon(c)?;
            self.header.push(HeaderRecord {
                name: name.to_ascii_uppercase(),
                start,
                end,
            });
        }
    }

    fn data_section(&mut self, c: &mut Cursor<'_>) {
        loop {
            if let Err(k) = c.skip_ws() {
                self.diag(Severity::Error, k, c.err_pos);
            }
            let pos = c.pos;
            match c.peek() {
                None => {
                    self.data_end = pos;
                    self.diag(Severity::Error, ErrorKind::MissingEndSection, pos);
                    return;
                }
                Some(b'#') => {
                    if let Err(kind) = self.record(c) {
                        // `;` missing and the next instance has already
                        // started: recovery does not consume the following
                        // line.
                        let next_stmt = matches!(
                            kind,
                            ErrorKind::Expected {
                                expected: "';'",
                                ..
                            }
                        ) && c.peek() == Some(b'#');
                        // Unterminated text: `c` is already at the next
                        // statement.
                        let next_stmt = next_stmt || kind == ErrorKind::UnterminatedString;
                        self.diag(Severity::Error, kind, pos);
                        if !next_stmt {
                            c.recover_to_semicolon();
                        }
                    }
                }
                Some(_) => {
                    if c.keyword_is("ENDSEC") {
                        self.data_end = pos;
                        if expect_semicolon(c).is_err() {
                            self.diag(
                                Severity::Warning,
                                ErrorKind::Expected {
                                    expected: "';'",
                                    found: c.describe_here(),
                                },
                                c.pos,
                            );
                        }
                        return;
                    }
                    c.pos = pos;
                    let found = c.describe_here();
                    self.diag(
                        Severity::Error,
                        ErrorKind::Expected {
                            expected: t!("read-want-instance"),
                            found,
                        },
                        pos,
                    );
                    c.recover_to_semicolon();
                }
            }
        }
    }

    /// Reads `#id = TYPE(...);` or `#id = (TYPEA(...) TYPEB(...));`.
    fn record(&mut self, c: &mut Cursor<'_>) -> Result<(), ErrorKind> {
        let stmt_start = c.pos;
        c.pos += 1; // '#'
        let id = c.digits_u32().ok_or(ErrorKind::InvalidEntityId)?;
        c.skip_ws()?;
        if !c.eat(b'=') {
            return Err(ErrorKind::Expected {
                expected: "'='",
                found: c.describe_here(),
            });
        }
        c.skip_ws()?;

        let type_id = if c.eat(b'(') {
            None
        } else {
            let name = c.keyword().ok_or_else(|| ErrorKind::Expected {
                expected: t!("read-want-entity-name"),
                found: c.describe_here(),
            })?;
            c.skip_ws()?;
            if !c.eat(b'(') {
                return Err(ErrorKind::Expected {
                    expected: "'('",
                    found: c.describe_here(),
                });
            }
            Some(self.intern(name)?)
        };

        let start = c.pos;
        let end = c.skip_balanced()?;
        c.skip_ws()?;
        let has_semicolon = c.eat(b';');
        if !has_semicolon && c.peek() != Some(b'#') {
            return Err(ErrorKind::Expected {
                expected: "';'",
                found: c.describe_here(),
            });
        }
        let stmt_end = c.pos;
        self.records.push(EntityRecord {
            id,
            type_id,
            stmt_start: stmt_start as u32,
            stmt_end: stmt_end as u32,
            start: start as u32,
            end: end as u32,
        });
        if has_semicolon {
            Ok(())
        } else {
            // `;` missing before the next instance: the instance is kept, but
            // the error is recorded.
            Err(ErrorKind::Expected {
                expected: "';'",
                found: c.describe_here(),
            })
        }
    }

    fn intern(&mut self, name: &str) -> Result<TypeId, ErrorKind> {
        if let Some(&t) = self.type_lookup.get(name) {
            return Ok(t);
        }
        let upper = name.to_ascii_uppercase();
        if let Some(&t) = self.type_lookup.get(upper.as_str()) {
            // Same type written in lowercase: registers this spelling too.
            self.type_lookup.insert(name.into(), t);
            return Ok(t);
        }
        let t = TypeId::try_from(self.type_names.len()).map_err(|_| ErrorKind::TooManyTypes)?;
        self.type_names.push(upper.clone().into());
        self.type_lookup.insert(upper.into(), t);
        if name != self.type_names[t as usize].as_ref() {
            self.type_lookup.insert(name.into(), t);
        }
        Ok(t)
    }
}

fn expect_semicolon(c: &mut Cursor<'_>) -> Result<(), Fatal> {
    c.skip_ws().map_err(|k| (k, c.pos))?;
    if c.eat(b';') {
        Ok(())
    } else {
        Err((
            ErrorKind::Expected {
                expected: "';'",
                found: c.describe_here(),
            },
            c.pos,
        ))
    }
}

/// Skips an unsupported section up to the `ENDSEC;`.
fn skip_section(c: &mut Cursor<'_>) {
    loop {
        if c.at_end() {
            return;
        }
        let _ = c.skip_ws();
        if c.keyword_is("ENDSEC") {
            let _ = expect_semicolon(c);
            return;
        }
        c.recover_to_semicolon();
    }
}

fn build_id_index(records: &[EntityRecord], diagnostics: &mut Vec<Diagnostic>) -> IdIndex {
    let max_id = records.iter().map(|r| r.id).max().unwrap_or(0) as usize;
    let dense = max_id <= records.len().saturating_mul(4) + 1024;

    let mut report_dup = |rec: &EntityRecord| {
        diagnostics.push(Diagnostic {
            severity: Severity::Error,
            kind: ErrorKind::DuplicateEntityId(rec.id),
            offset: rec.start as usize,
            line: 0,
        });
    };

    if dense {
        let mut slots = vec![0u32; max_id + 1];
        for (pos, rec) in records.iter().enumerate() {
            let slot = &mut slots[rec.id as usize];
            if *slot == 0 {
                *slot = pos as u32 + 1;
            } else {
                report_dup(rec);
            }
        }
        IdIndex::Dense(slots)
    } else {
        let mut map = HashMap::with_capacity(records.len());
        for (pos, rec) in records.iter().enumerate() {
            if let std::collections::hash_map::Entry::Vacant(e) = map.entry(rec.id) {
                e.insert(pos as u32);
            } else {
                report_dup(rec);
            }
        }
        IdIndex::Sparse(map)
    }
}

/// Fills in the line numbers of the diagnostics in a single pass over the file.
fn fill_lines(data: &[u8], diagnostics: &mut [Diagnostic]) {
    if diagnostics.is_empty() {
        return;
    }
    diagnostics.sort_by_key(|d| d.offset);
    let mut line = 1usize;
    let mut pos = 0usize;
    for d in diagnostics.iter_mut() {
        let target = d.offset.min(data.len());
        line += data[pos..target].iter().filter(|&&b| b == b'\n').count();
        pos = target;
        d.line = line;
    }
}
