//! EXPRESS tokenizer. Comments are replaced with spaces in the clean text,
//! preserving positions, so that WHERE parts can be cut from the source.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Ident,
    Int,
    Real,
    Str,
    Sym,
}

#[derive(Debug, Clone)]
pub struct Tok {
    pub kind: Kind,
    pub text: String,
    pub start: usize,
    pub end: usize,
}

pub fn lex(input: &str) -> Result<(String, Vec<Tok>), String> {
    let b = input.as_bytes();
    let mut clean = b.to_vec();
    let mut toks = Vec::new();
    let mut i = 0;
    let blank = |clean: &mut Vec<u8>, from: usize, to: usize| {
        for c in &mut clean[from..to] {
            if *c != b'\n' {
                *c = b' ';
            }
        }
    };
    while i < b.len() {
        let c = b[i];
        if c.is_ascii_whitespace() {
            i += 1;
        } else if c == b'(' && b.get(i + 1) == Some(&b'*') && b.get(i + 2) != Some(&b')') {
            let mut j = i + 2;
            let mut depth = 1;
            while j < b.len() && depth > 0 {
                if b[j] == b'(' && b.get(j + 1) == Some(&b'*') {
                    depth += 1;
                    j += 2;
                } else if b[j] == b'*' && b.get(j + 1) == Some(&b')') {
                    depth -= 1;
                    j += 2;
                } else {
                    j += 1;
                }
            }
            if depth > 0 {
                return Err("unterminated (* comment".into());
            }
            blank(&mut clean, i, j);
            i = j;
        } else if c == b'-' && b.get(i + 1) == Some(&b'-') {
            let mut j = i;
            while j < b.len() && b[j] != b'\n' {
                j += 1;
            }
            blank(&mut clean, i, j);
            i = j;
        } else if c == b'\'' || c == b'"' {
            let mut j = i + 1;
            loop {
                if j >= b.len() {
                    return Err("unterminated string".into());
                }
                if b[j] == c {
                    if b.get(j + 1) == Some(&c) {
                        j += 2;
                        continue;
                    }
                    j += 1;
                    break;
                }
                j += 1;
            }
            toks.push(Tok {
                kind: Kind::Str,
                text: input[i..j].to_string(),
                start: i,
                end: j,
            });
            i = j;
        } else if c.is_ascii_alphabetic() || c == b'_' {
            let mut j = i + 1;
            while j < b.len() && (b[j].is_ascii_alphanumeric() || b[j] == b'_') {
                j += 1;
            }
            toks.push(Tok {
                kind: Kind::Ident,
                text: input[i..j].to_string(),
                start: i,
                end: j,
            });
            i = j;
        } else if c.is_ascii_digit() {
            let mut j = i;
            while j < b.len() && b[j].is_ascii_digit() {
                j += 1;
            }
            let mut kind = Kind::Int;
            if b.get(j) == Some(&b'.') && b.get(j + 1) != Some(&b'.') {
                kind = Kind::Real;
                j += 1;
                while j < b.len() && b[j].is_ascii_digit() {
                    j += 1;
                }
                if matches!(b.get(j), Some(b'e' | b'E')) {
                    let mut k = j + 1;
                    if matches!(b.get(k), Some(b'+' | b'-')) {
                        k += 1;
                    }
                    if b.get(k).is_some_and(|d| d.is_ascii_digit()) {
                        while k < b.len() && b[k].is_ascii_digit() {
                            k += 1;
                        }
                        j = k;
                    }
                }
            }
            toks.push(Tok {
                kind,
                text: input[i..j].to_string(),
                start: i,
                end: j,
            });
            i = j;
        } else {
            let two = input.get(i..i + 2).unwrap_or("");
            let len = if matches!(two, ":=" | "<>" | "<=" | ">=" | "<*" | "||" | "**" | "->") {
                2
            } else {
                // one character (possibly multibyte outside comments/strings)
                input[i..].chars().next().map_or(1, char::len_utf8)
            };
            toks.push(Tok {
                kind: Kind::Sym,
                text: input[i..i + len].to_string(),
                start: i,
                end: i + len,
            });
            i += len;
        }
    }
    let clean = String::from_utf8(clean).map_err(|e| e.to_string())?;
    Ok((clean, toks))
}
