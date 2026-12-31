//! Parsing of an instance's arguments into [`Value`]s.

use crate::cursor::Cursor;
use crate::error::ErrorKind;
use crate::string::decode_string;
use crate::value::Value;
use clareza_i18n::t;

/// Parses the parameter list `data[start..end]` (without the outer
/// parentheses). On error, returns the kind and the offset where it occurred.
pub(crate) fn parse_params(
    data: &[u8],
    start: usize,
    end: usize,
) -> Result<Vec<Value<'_>>, (ErrorKind, usize)> {
    let mut p = Parser {
        c: Cursor::new(&data[..end], start),
        depth: 0,
    };
    let items = p.items(None)?;
    Ok(items)
}

/// Parses only the parameter at position `index` (0-based) of
/// `data[start..end]`, skipping the previous ones without building [`Value`]s.
/// `None` if the instance has fewer parameters. Reading an attribute after a
/// huge list (e.g. `RelatingGroup` after the thousands of `RelatedObjects` of a
/// group) does not allocate the whole list on every query.
pub(crate) fn parse_param_at(
    data: &[u8],
    start: usize,
    end: usize,
    index: usize,
) -> Result<Option<Value<'_>>, (ErrorKind, usize)> {
    let mut p = Parser {
        c: Cursor::new(&data[..end], start),
        depth: 0,
    };
    for _ in 0..index {
        if !p.skip_param()? {
            return Ok(None);
        }
    }
    p.ws()?;
    if p.c.at_end() {
        return Ok(None);
    }
    p.value().map(Some)
}

/// Start (after spaces) of each top-level parameter of `data[start..end]`.
pub(crate) fn param_offsets(
    data: &[u8],
    start: usize,
    end: usize,
) -> Result<Vec<u32>, (ErrorKind, usize)> {
    let mut p = Parser {
        c: Cursor::new(&data[..end], start),
        depth: 0,
    };
    let mut out = Vec::new();
    p.ws()?;
    if p.c.at_end() {
        return Ok(out);
    }
    loop {
        p.ws()?;
        out.push(p.c.pos as u32);
        if !p.skip_param()? {
            return Ok(out);
        }
    }
}

/// Parses the body of a complex instance: `IFCA(...) IFCB(...)` (without the
/// outer parentheses). Each part becomes `Typed(nome, List(params))`.
pub(crate) fn parse_complex(
    data: &[u8],
    start: usize,
    end: usize,
) -> Result<Vec<Value<'_>>, (ErrorKind, usize)> {
    let mut p = Parser {
        c: Cursor::new(&data[..end], start),
        depth: 0,
    };
    let mut parts = Vec::new();
    loop {
        p.ws()?;
        if p.c.at_end() {
            return Ok(parts);
        }
        let name =
            p.c.keyword()
                .ok_or_else(|| p.expected(t!("read-want-entity-name")))?;
        p.ws()?;
        if !p.c.eat(b'(') {
            return Err(p.expected("'('"));
        }
        let params = p.items(Some(b')'))?;
        parts.push(Value::Typed(name, Box::new(Value::List(params))));
    }
}

/// Maximum nesting of lists/typed parameters. Real IFC does not go beyond 4–5
/// levels; the limit exists only so that a malformed file does not overflow the
/// stack (which would crash the whole program).
const MAX_DEPTH: usize = 100;

struct Parser<'a> {
    c: Cursor<'a>,
    depth: usize,
}

impl<'a> Parser<'a> {
    fn ws(&mut self) -> Result<(), (ErrorKind, usize)> {
        self.c.skip_ws().map_err(|k| (k, self.c.pos))
    }

    fn expected(&self, what: &'static str) -> (ErrorKind, usize) {
        (
            ErrorKind::Expected {
                expected: what,
                found: self.c.describe_here(),
            },
            self.c.pos,
        )
    }

    /// Reads comma-separated items until `close` (consuming it) or to the end
    /// of the slice when `close` is `None`.
    fn items(&mut self, close: Option<u8>) -> Result<Vec<Value<'a>>, (ErrorKind, usize)> {
        if self.depth >= MAX_DEPTH {
            return Err((ErrorKind::TooDeep(MAX_DEPTH), self.c.pos));
        }
        self.depth += 1;
        let r = self.items_inner(close);
        self.depth -= 1;
        r
    }

    fn items_inner(&mut self, close: Option<u8>) -> Result<Vec<Value<'a>>, (ErrorKind, usize)> {
        let mut items = Vec::new();
        self.ws()?;
        if self.at_close(close) {
            self.consume_close(close)?;
            return Ok(items);
        }
        loop {
            self.ws()?;
            items.push(self.value()?);
            self.ws()?;
            if self.c.eat(b',') {
                continue;
            }
            if self.at_close(close) {
                self.consume_close(close)?;
                return Ok(items);
            }
            return Err(self.expected(t!("read-want-comma")));
        }
    }

    /// Advances past a top-level parameter and the following comma. `false` if
    /// the slice ended before the comma was found.
    fn skip_param(&mut self) -> Result<bool, (ErrorKind, usize)> {
        let mut depth = 0usize;
        loop {
            // Skips straight through ordinary bytes (`#123`, digits, spaces);
            // stops only at the ones that change the state. Large lists are
            // almost nothing but these.
            let rest = &self.c.data[self.c.pos..];
            let skip = rest
                .iter()
                .position(|b| matches!(b, b'\'' | b'"' | b'(' | b')' | b',' | b'/'))
                .unwrap_or(rest.len());
            self.c.pos += skip;
            let Some(b) = self.c.peek() else {
                return Ok(false);
            };
            match b {
                b'/' => {
                    if self.c.peek_at(1) == Some(b'*') {
                        self.ws()?;
                    } else {
                        self.c.pos += 1;
                    }
                }
                b'\'' => {
                    let pos = self.c.pos;
                    self.c.skip_string().map_err(|k| (k, pos))?;
                }
                b'"' => {
                    let pos = self.c.pos;
                    self.c.skip_binary().map_err(|k| (k, pos))?;
                }
                b'(' => {
                    depth += 1;
                    self.c.pos += 1;
                }
                b')' => {
                    if depth == 0 {
                        return Err(self.expected(t!("read-want-param")));
                    }
                    depth -= 1;
                    self.c.pos += 1;
                }
                b',' if depth == 0 => {
                    self.c.pos += 1;
                    return Ok(true);
                }
                _ => self.c.pos += 1,
            }
        }
    }

    fn at_close(&self, close: Option<u8>) -> bool {
        match close {
            Some(b) => self.c.peek() == Some(b),
            None => self.c.at_end(),
        }
    }

    fn consume_close(&mut self, close: Option<u8>) -> Result<(), (ErrorKind, usize)> {
        if let Some(b) = close
            && !self.c.eat(b)
        {
            return Err((ErrorKind::UnexpectedEof, self.c.pos));
        }
        Ok(())
    }

    fn value(&mut self) -> Result<Value<'a>, (ErrorKind, usize)> {
        let Some(b) = self.c.peek() else {
            return Err((ErrorKind::UnexpectedEof, self.c.pos));
        };
        match b {
            b'$' => {
                self.c.pos += 1;
                Ok(Value::Null)
            }
            b'*' => {
                self.c.pos += 1;
                Ok(Value::Derived)
            }
            b'#' => {
                self.c.pos += 1;
                let id = self
                    .c
                    .digits_u32()
                    .ok_or((ErrorKind::InvalidEntityId, self.c.pos))?;
                Ok(Value::Ref(id))
            }
            b'\'' => {
                let pos = self.c.pos;
                let range = self.c.skip_string().map_err(|k| (k, pos))?;
                Ok(Value::String(decode_string(&self.c.data[range])))
            }
            b'"' => {
                let pos = self.c.pos;
                let range = self.c.skip_binary().map_err(|k| (k, pos))?;
                Ok(Value::Binary(ascii(&self.c.data[range])))
            }
            b'.' if self
                .c
                .peek_at(1)
                .is_some_and(|n| n.is_ascii_alphabetic() || n == b'_') =>
            {
                self.enumeration()
            }
            b'(' => {
                self.c.pos += 1;
                Ok(Value::List(self.items(Some(b')'))?))
            }
            b'+' | b'-' | b'.' | b'0'..=b'9' => self.number(),
            b if b.is_ascii_alphabetic() || b == b'_' => {
                let name = self
                    .c
                    .keyword()
                    .ok_or_else(|| self.expected(t!("read-want-param")))?;
                self.ws()?;
                if !self.c.eat(b'(') {
                    return Err(self.expected(t!("read-want-paren")));
                }
                let mut inner = self.items(Some(b')'))?;
                let inner = if inner.len() == 1 {
                    inner.remove(0)
                } else {
                    Value::List(inner)
                };
                Ok(Value::Typed(name, Box::new(inner)))
            }
            _ => Err(self.expected(t!("read-want-param"))),
        }
    }

    fn enumeration(&mut self) -> Result<Value<'a>, (ErrorKind, usize)> {
        let start = self.c.pos;
        self.c.pos += 1;
        let body_start = self.c.pos;
        while let Some(b) = self.c.peek() {
            if b.is_ascii_alphanumeric() || b == b'_' {
                self.c.pos += 1;
            } else {
                break;
            }
        }
        let body_end = self.c.pos;
        if !self.c.eat(b'.') {
            return Err((ErrorKind::UnterminatedEnum, start));
        }
        Ok(Value::Enum(ascii(&self.c.data[body_start..body_end])))
    }

    fn number(&mut self) -> Result<Value<'a>, (ErrorKind, usize)> {
        let start = self.c.pos;
        let mut is_real = false;
        while let Some(b) = self.c.peek() {
            match b {
                b'0'..=b'9' => {}
                b'+' | b'-' => {
                    // Sign only at the start or right after the exponent.
                    let prev = (self.c.pos > start).then(|| self.c.data[self.c.pos - 1]);
                    if !matches!(prev, None | Some(b'E' | b'e')) {
                        break;
                    }
                }
                b'.' | b'E' | b'e' => is_real = true,
                _ => break,
            }
            self.c.pos += 1;
        }
        let text = ascii(&self.c.data[start..self.c.pos]);
        let bad = || (ErrorKind::InvalidNumber(text.to_string()), start);
        if !is_real && let Ok(i) = text.parse::<i64>() {
            return Ok(Value::Integer(i));
        }
        // Real, or integer too large for i64.
        text.parse::<f64>().map(Value::Real).map_err(|_| bad())
    }
}

/// The slices passed here only contain ASCII bytes validated by the caller,
/// except malformed binaries, which become an empty string.
fn ascii(bytes: &[u8]) -> &str {
    std::str::from_utf8(bytes).unwrap_or("")
}
