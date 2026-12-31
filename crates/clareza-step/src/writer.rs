//! Surgical STEP writer: modifies only the changed parts, keeping all untouched
//! instances byte for byte (geometry, comments, header and line breaks), with
//! atomic saving to disk.

use clareza_i18n::t;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::io::Write as _;
use std::path::Path;

use crate::file::{EntityId, StepFile};
use crate::string::encode_string;
use crate::value::Value;
use crate::zip::pack_ifc_zip;

/// Owned version of [`Value`], used to edit and serialize STEP instances.
#[derive(Debug, Clone, PartialEq)]
pub enum OwnedValue {
    Null,
    Derived,
    Integer(i64),
    Real(f64),
    String(String),
    Enum(String),
    Binary(String),
    Ref(EntityId),
    List(Vec<OwnedValue>),
    Typed(String, Box<OwnedValue>),
}

impl OwnedValue {
    pub fn from_value(v: &Value<'_>) -> Self {
        match v {
            Value::Null => OwnedValue::Null,
            Value::Derived => OwnedValue::Derived,
            Value::Integer(i) => OwnedValue::Integer(*i),
            Value::Real(r) => OwnedValue::Real(*r),
            Value::String(s) => OwnedValue::String(s.as_ref().to_owned()),
            Value::Enum(e) => OwnedValue::Enum((*e).to_owned()),
            Value::Binary(b) => OwnedValue::Binary((*b).to_owned()),
            Value::Ref(id) => OwnedValue::Ref(*id),
            Value::List(items) => {
                OwnedValue::List(items.iter().map(OwnedValue::from_value).collect())
            }
            Value::Typed(name, inner) => {
                OwnedValue::Typed((*name).to_owned(), Box::new(OwnedValue::from_value(inner)))
            }
        }
    }

    pub fn from_slice(args: &[Value<'_>]) -> Vec<Self> {
        args.iter().map(OwnedValue::from_value).collect()
    }

    pub fn format_step(&self, out: &mut String) {
        match self {
            OwnedValue::Null => out.push('$'),
            OwnedValue::Derived => out.push('*'),
            OwnedValue::Integer(i) => {
                let _ = write!(out, "{i}");
            }
            OwnedValue::Real(r) => format_step_real(*r, out),
            OwnedValue::String(s) => {
                out.push('\'');
                out.push_str(&encode_string(s));
                out.push('\'');
            }
            OwnedValue::Enum(e) => {
                out.push('.');
                out.push_str(&e.to_ascii_uppercase());
                out.push('.');
            }
            OwnedValue::Binary(b) => {
                out.push('"');
                out.push_str(b);
                out.push('"');
            }
            OwnedValue::Ref(id) => {
                let _ = write!(out, "#{id}");
            }
            OwnedValue::List(items) => {
                out.push('(');
                format_args(items, out);
                out.push(')');
            }
            OwnedValue::Typed(name, inner) => {
                out.push_str(&name.to_ascii_uppercase());
                out.push('(');
                inner.format_step(out);
                out.push(')');
            }
        }
    }
}

/// Formats a comma-separated argument list (without outer parentheses).
pub fn format_args(args: &[OwnedValue], out: &mut String) {
    for (i, v) in args.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        v.format_step(out);
    }
}

/// Formats a real number in the STEP standard (always containing `.`, never
/// `NaN`/`inf`).
pub fn format_step_real(v: f64, out: &mut String) {
    if !v.is_finite() {
        out.push_str("0.");
        return;
    }
    let v = if v == 0.0 { 0.0 } else { v };
    let abs = v.abs();
    if abs != 0.0 && !(1e-6..1e15).contains(&abs) {
        let s = format!("{v:E}");
        if let Some((mant, exp)) = s.split_once('E') {
            if mant.contains('.') {
                out.push_str(mant);
            } else {
                out.push_str(mant);
                out.push('.');
            }
            out.push('E');
            out.push_str(exp);
        } else {
            out.push_str(&s);
        }
        return;
    }
    let s = format!("{v}");
    out.push_str(&s);
    if !s.contains('.') && !s.contains('E') && !s.contains('e') {
        out.push('.');
    }
}

/// Errors when applying a [`StepPatch`] to a [`StepFile`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WriteError {
    EntityNotFound(EntityId),
    ComplexEntityUnsupported(EntityId),
    DuplicateInsertId(EntityId),
    NoHeaderRecord(String),
}

impl std::fmt::Display for WriteError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            WriteError::EntityNotFound(id) => f.write_str(&t!("write-no-instance", id = id)),
            WriteError::ComplexEntityUnsupported(id) => f.write_str(&t!("write-complex", id = id)),
            WriteError::DuplicateInsertId(id) => f.write_str(&t!("write-instance-exists", id = id)),
            WriteError::NoHeaderRecord(name) => f.write_str(&t!("write-no-header", name = name)),
        }
    }
}

impl std::error::Error for WriteError {}

/// Surgical set of changes (replacements, removals and insertions) to a
/// [`StepFile`].
#[derive(Debug, Clone, Default)]
pub struct StepPatch {
    /// Replaces only the inner arguments `(...)` of existing instances.
    pub replace_args: BTreeMap<EntityId, Vec<OwnedValue>>,
    /// Like `replace_args`, with the STEP text already prepared: preserves the
    /// spelling of the values that did not change (numbers, encoded texts).
    pub replace_raw: BTreeMap<EntityId, Vec<u8>>,
    /// New class of existing instances (also present in `replace_args`, with
    /// the arguments of that class).
    pub reclass: BTreeMap<EntityId, String>,
    /// Completely removes the listed instances (`#id=...;`).
    pub delete: BTreeSet<EntityId>,
    /// New instances `(id, CLASS_NAME, args)` inserted before `ENDSEC;`.
    pub insert: Vec<(EntityId, String, Vec<OwnedValue>)>,
    /// New arguments of records of the header (`FILE_NAME`).
    pub header: BTreeMap<String, Vec<OwnedValue>>,
}

impl StepPatch {
    pub fn is_empty(&self) -> bool {
        self.replace_args.is_empty()
            && self.replace_raw.is_empty()
            && self.delete.is_empty()
            && self.insert.is_empty()
            && self.header.is_empty()
    }

    pub fn replace(&mut self, id: EntityId, args: Vec<OwnedValue>) {
        self.delete.remove(&id);
        self.replace_raw.remove(&id);
        self.replace_args.insert(id, args);
    }

    pub fn delete_entity(&mut self, id: EntityId) {
        self.replace_args.remove(&id);
        self.replace_raw.remove(&id);
        self.delete.insert(id);
    }

    pub fn insert_entity(&mut self, id: EntityId, class: impl Into<String>, args: Vec<OwnedValue>) {
        self.insert
            .push((id, class.into().to_ascii_uppercase(), args));
    }

    /// Applies the patch to `file`, keeping all untouched bytes intact.
    pub fn apply(&self, file: &StepFile) -> Result<Vec<u8>, WriteError> {
        let raw = file.bytes();
        if self.is_empty() {
            return Ok(raw.to_vec());
        }

        let newline = detect_newline(raw);
        let mut edits: Vec<(usize, usize, Vec<u8>)> = Vec::with_capacity(
            self.replace_args.len() + self.replace_raw.len() + self.delete.len() + 1,
        );

        // 1. Argument replacements in existing instances.
        for (&id, args) in &self.replace_args {
            if self.delete.contains(&id) {
                continue;
            }
            let rec = file.get(id).ok_or(WriteError::EntityNotFound(id))?;
            if rec.type_id.is_none() {
                return Err(WriteError::ComplexEntityUnsupported(id));
            }
            let mut buf = String::new();
            if let Some(class) = self.reclass.get(&id) {
                let (start, end) = rec.stmt_span();
                let _ = write!(buf, "#{id}={class}(");
                format_args(args, &mut buf);
                buf.push_str(");");
                edits.push((start, end, buf.into_bytes()));
            } else {
                let (start, end) = rec.args_span();
                format_args(args, &mut buf);
                edits.push((start, end, buf.into_bytes()));
            }
        }

        for (&id, raw_args) in &self.replace_raw {
            if self.delete.contains(&id) || self.replace_args.contains_key(&id) {
                continue;
            }
            let rec = file.get(id).ok_or(WriteError::EntityNotFound(id))?;
            if rec.type_id.is_none() {
                return Err(WriteError::ComplexEntityUnsupported(id));
            }
            let (start, end) = rec.args_span();
            edits.push((start, end, raw_args.clone()));
        }

        for (name, args) in &self.header {
            let rec = (file.header().iter())
                .find(|h| h.name.eq_ignore_ascii_case(name))
                .ok_or_else(|| WriteError::NoHeaderRecord(name.clone()))?;
            let mut buf = String::new();
            format_args(args, &mut buf);
            let (start, end) = rec.args_span();
            edits.push((start, end, buf.into_bytes()));
        }

        // 2. Removals of existing instances (also removes the following line
        //    break).
        for &id in &self.delete {
            let rec = file.get(id).ok_or(WriteError::EntityNotFound(id))?;
            let (start, mut end) = rec.stmt_span();
            if raw.get(end) == Some(&b'\r') && raw.get(end + 1) == Some(&b'\n') {
                end += 2;
            } else if raw.get(end) == Some(&b'\n') {
                end += 1;
            }
            edits.push((start, end, Vec::new()));
        }

        // 3. New instances before the `ENDSEC;` of the `DATA;` section.
        if !self.insert.is_empty() {
            let mut seen_new = BTreeSet::new();
            let mut block = String::new();
            let data_end = file.data_end().min(raw.len());
            // If the text before ENDSEC; does not end in a line break, inserts
            // one.
            if data_end > 0 && raw[data_end - 1] != b'\n' {
                block.push_str(newline);
            }
            for (id, class, args) in &self.insert {
                if (file.get(*id).is_some() && !self.delete.contains(id)) || !seen_new.insert(*id) {
                    return Err(WriteError::DuplicateInsertId(*id));
                }
                let _ = write!(block, "#{id}={}(", class.to_ascii_uppercase());
                format_args(args, &mut block);
                block.push_str(");");
                block.push_str(newline);
            }
            edits.push((data_end, data_end, block.into_bytes()));
        }

        edits.sort_by_key(|(s, e, _)| (*s, *e));

        let delta: isize = edits
            .iter()
            .map(|(s, e, rep)| rep.len() as isize - (e - s) as isize)
            .sum();
        let cap = (raw.len() as isize + delta).max(0) as usize;
        let mut out = Vec::with_capacity(cap);
        let mut cursor = 0usize;
        for (start, end, rep) in edits {
            if start > cursor {
                out.extend_from_slice(&raw[cursor..start]);
            }
            out.extend_from_slice(&rep);
            cursor = end;
        }
        if cursor < raw.len() {
            out.extend_from_slice(&raw[cursor..]);
        }
        Ok(out)
    }
}

fn detect_newline(raw: &[u8]) -> &'static str {
    let sample = &raw[..raw.len().min(4096)];
    if sample.windows(2).any(|w| w == b"\r\n") {
        "\r\n"
    } else {
        "\n"
    }
}

/// Writes `bytes` to `path` atomically: writes to a temporary file in the same
/// folder, forces `sync_all` and replaces the destination via `rename`. A
/// read-only file is not replaced.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    // Outside Windows, `rename` only asks for permission to write in the folder.
    if std::fs::metadata(path).is_ok_and(|m| m.permissions().readonly()) {
        return Err(std::io::ErrorKind::PermissionDenied.into());
    }
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let stem = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "model.ifc".to_owned());
    let pid = std::process::id();
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tmp = parent.join(format!(".{stem}.clareza.{pid}.{nanos}.tmp"));

    let write_res = (|| -> std::io::Result<()> {
        // Only a new one: in a shared folder, another person could have left a
        // link there with this name.
        let mut f = std::fs::File::create_new(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        Ok(())
    })();
    if let Err(e) = write_res {
        if e.kind() != std::io::ErrorKind::AlreadyExists {
            let _ = std::fs::remove_file(&tmp);
        }
        return Err(e);
    }
    if let Err(e) = std::fs::rename(&tmp, path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    Ok(())
}

/// Saves IFC bytes to `path` atomically, compressing into `.ifczip` if the
/// destination extension is `.ifczip`.
pub fn save_step_atomic(
    path: &Path,
    ifc_bytes: &[u8],
    zip_entry_name: Option<&str>,
) -> std::io::Result<()> {
    let is_zip = path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("ifczip"));
    if is_zip {
        let default_name = path
            .file_stem()
            .map(|s| format!("{}.ifc", s.to_string_lossy()))
            .unwrap_or_else(|| "model.ifc".to_owned());
        let name = zip_entry_name.unwrap_or(&default_name);
        let zipped = pack_ifc_zip(name, ifc_bytes)?;
        write_atomic(path, &zipped)
    } else {
        write_atomic(path, ifc_bytes)
    }
}
