use crate::error::ErrorKind;
use clareza_i18n::t;

/// Cursor over the file's bytes, with the basic STEP lexical operations.
pub(crate) struct Cursor<'a> {
    pub data: &'a [u8],
    pub pos: usize,
    /// Where the last lexical error started (e.g. the `/*` of an unterminated
    /// comment), since in these cases `pos` advances to the end of the file.
    pub err_pos: usize,
}

impl<'a> Cursor<'a> {
    pub fn new(data: &'a [u8], pos: usize) -> Self {
        Self {
            data,
            pos,
            err_pos: pos,
        }
    }

    /// Reads a keyword and compares it case-insensitively.
    pub fn keyword_is(&mut self, expected: &str) -> bool {
        self.keyword()
            .is_some_and(|k| k.eq_ignore_ascii_case(expected))
    }

    #[inline]
    pub fn peek(&self) -> Option<u8> {
        self.data.get(self.pos).copied()
    }

    #[inline]
    pub fn peek_at(&self, ahead: usize) -> Option<u8> {
        self.data.get(self.pos + ahead).copied()
    }

    #[inline]
    pub fn at_end(&self) -> bool {
        self.pos >= self.data.len()
    }

    /// Consumes `b` if it is the next byte.
    #[inline]
    pub fn eat(&mut self, b: u8) -> bool {
        if self.peek() == Some(b) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    /// Skips spaces, line breaks and `/* ... */` comments.
    pub fn skip_ws(&mut self) -> Result<(), ErrorKind> {
        loop {
            match self.peek() {
                // Spaces and stray control characters (files with invisible
                // junk).
                Some(b' ' | 0x00..=0x1F | 0x7F) => self.pos += 1,
                Some(b'/') if self.peek_at(1) == Some(b'*') => self.skip_comment()?,
                _ => return Ok(()),
            }
        }
    }

    /// Skips a comment; the cursor must be at `/*`.
    fn skip_comment(&mut self) -> Result<(), ErrorKind> {
        let body = &self.data[self.pos + 2..];
        match body.windows(2).position(|w| w == b"*/") {
            Some(i) => {
                self.pos += 2 + i + 2;
                Ok(())
            }
            None => {
                self.err_pos = self.pos;
                self.pos = self.data.len();
                Err(ErrorKind::UnterminatedComment)
            }
        }
    }

    /// Reads a keyword (`IFCWALL`, `ENDSEC`, `END-ISO-10303-21`).
    pub fn keyword(&mut self) -> Option<&'a str> {
        let start = self.pos;
        match self.peek() {
            Some(b) if b.is_ascii_alphabetic() || b == b'_' => self.pos += 1,
            _ => return None,
        }
        while let Some(b) = self.peek() {
            if b.is_ascii_alphanumeric() || b == b'_' || b == b'-' {
                self.pos += 1;
            } else {
                break;
            }
        }
        // Only ASCII bytes were accepted above.
        std::str::from_utf8(&self.data[start..self.pos]).ok()
    }

    /// Reads decimal digits as `u32`. `None` if there are no digits or if it
    /// overflows.
    pub fn digits_u32(&mut self) -> Option<u32> {
        let start = self.pos;
        let mut value: u32 = 0;
        let mut overflow = false;
        while let Some(b) = self.peek() {
            if b.is_ascii_digit() {
                match value
                    .checked_mul(10)
                    .and_then(|v| v.checked_add(u32::from(b - b'0')))
                {
                    Some(v) => value = v,
                    None => overflow = true,
                }
                self.pos += 1;
            } else {
                break;
            }
        }
        (self.pos > start && !overflow).then_some(value)
    }

    /// Skips a `'...'` string (doubled single quotes are an escape). The cursor
    /// must be at the opening quote. Returns the range of the content.
    ///
    /// If the closing quote is missing, stops at the start of the next
    /// statement instead of taking the rest of the file.
    pub fn skip_string(&mut self) -> Result<std::ops::Range<usize>, ErrorKind> {
        match string_end(self.data, self.pos) {
            Ok(q) => {
                let start = self.pos + 1;
                self.pos = q + 1;
                Ok(start..q)
            }
            Err(at) => {
                self.pos = at;
                Err(ErrorKind::UnterminatedString)
            }
        }
    }

    /// Skips a `"..."` binary. The cursor must be at the opening quote.
    pub fn skip_binary(&mut self) -> Result<std::ops::Range<usize>, ErrorKind> {
        let start = self.pos + 1;
        match self.data[start..].iter().position(|&b| b == b'"') {
            Some(off) => {
                self.pos = start + off + 1;
                Ok(start..start + off)
            }
            None => {
                self.pos = self.data.len();
                Err(ErrorKind::UnterminatedBinary)
            }
        }
    }

    /// With the cursor right after a `(`, advances to the matching `)`,
    /// respecting strings, binaries and comments. Returns the position of the
    /// `)` and leaves the cursor after it.
    ///
    /// A `;` outside a string before the closing one indicates unbalanced
    /// parentheses: the cursor stays on that `;` to allow recovery.
    pub fn skip_balanced(&mut self) -> Result<usize, ErrorKind> {
        let mut depth = 1usize;
        loop {
            let Some(b) = self.peek() else {
                return Err(ErrorKind::UnexpectedEof);
            };
            match b {
                b'\'' => {
                    self.skip_string()?;
                }
                b'"' => {
                    self.skip_binary()?;
                }
                b'/' if self.peek_at(1) == Some(b'*') => self.skip_comment()?,
                b'(' => {
                    depth += 1;
                    self.pos += 1;
                }
                b')' => {
                    depth -= 1;
                    self.pos += 1;
                    if depth == 0 {
                        return Ok(self.pos - 1);
                    }
                }
                b';' => return Err(ErrorKind::UnbalancedParens),
                _ => self.pos += 1,
            }
        }
    }

    /// Error recovery: advances past the next `;` outside strings.
    pub fn recover_to_semicolon(&mut self) {
        while let Some(b) = self.peek() {
            match b {
                b'\'' => {
                    if self.skip_string().is_err() {
                        return;
                    }
                }
                b'/' if self.peek_at(1) == Some(b'*') => {
                    if self.skip_comment().is_err() {
                        return;
                    }
                }
                b';' => {
                    self.pos += 1;
                    return;
                }
                _ => self.pos += 1,
            }
        }
    }

    /// Short description of what is at the current position, for error
    /// messages.
    pub fn describe_here(&self) -> String {
        match self.peek() {
            None => t!("read-eof").to_string(),
            Some(_) => {
                let end = (self.pos + 20).min(self.data.len());
                let snippet = String::from_utf8_lossy(&self.data[self.pos..end]);
                let snippet = snippet.lines().next().unwrap_or("");
                format!("'{snippet}'")
            }
        }
    }
}

/// Position of the quote that closes the string opened at `data[open]`. Without
/// it, `Err` with the start of the next statement (or the end of the data).
///
/// In `\S\'` the apostrophe is the escape's letter, not the end of the text: it
/// appears alone in Japanese files, and doubled (`\S\''`) in those that double
/// every apostrophe.
pub fn string_end(data: &[u8], open: usize) -> Result<usize, usize> {
    let ends_value = |at: usize| {
        let next = data[at.min(data.len())..]
            .iter()
            .find(|b| !b.is_ascii_whitespace());
        matches!(next, None | Some(b',' | b')'))
    };
    let start = open + 1;
    let mut i = start;
    loop {
        let Some(off) = data[i..]
            .iter()
            .position(|&b| matches!(b, b'\'' | b';' | b'\n'))
        else {
            return Err(data.len());
        };
        let q = i + off;
        if data[q] != b'\'' {
            // Skipped at once: thousands of blank lines would be read again at
            // each one.
            let blank = (data[q + 1..].iter())
                .take_while(|b| b.is_ascii_whitespace())
                .count();
            if starts_statement(&data[q + 1 + blank..]) {
                return Err(q + 1);
            }
            i = q + 1 + blank;
            continue;
        }
        let doubled = data.get(q + 1) == Some(&b'\'');
        i = if is_s_escape(&data[start..q]) {
            match (doubled, ends_value(q + if doubled { 2 } else { 1 })) {
                (true, false) => q + 2,
                (false, true) => return Ok(q),
                _ => q + 1,
            }
        } else if doubled {
            q + 2
        } else {
            return Ok(q);
        };
    }
}

/// `true` if `text` ends in `\S\` (and the first backslash is not part of a
/// `\\`).
fn is_s_escape(text: &[u8]) -> bool {
    text.strip_suffix(b"S\\").is_some_and(|t| {
        let bars = t.iter().rev().take_while(|b| **b == b'\\').count();
        bars % 2 == 1
    })
}

/// `true` if another statement starts here (`#12=IFC…`, `ENDSEC;`,
/// `FILE_NAME`).
fn starts_statement(rest: &[u8]) -> bool {
    let rest = rest.trim_ascii_start();
    let has_prefix =
        |s: &[u8], p: &[u8]| s.get(..p.len()).is_some_and(|h| h.eq_ignore_ascii_case(p));
    let Some(after) = rest.strip_prefix(b"#") else {
        return has_prefix(rest, b"ENDSEC;") || has_prefix(rest, b"FILE_");
    };
    let digits = after.iter().take_while(|b| b.is_ascii_digit()).count();
    let after = after[digits..].trim_ascii_start();
    digits > 0
        && after
            .strip_prefix(b"=")
            .is_some_and(|a| has_prefix(a.trim_ascii_start(), b"IFC"))
}
