use std::borrow::Cow;

/// Decodes the content of a STEP string (without the outer quotes).
///
/// Handles, according to ISO 10303-21:
/// - `''` → `'` and `\\` → `\`
/// - `\S\c` → character `c + 128` (ISO 8859-1)
/// - `\X\hh` → byte `hh` in ISO 8859-1
/// - `\X2\hhhh…\X0\` → UTF-16; `\X4\hhhhhhhh…\X0\` → UTF-32
/// - `\Px\` (code page switch) is ignored
///
/// Bytes outside these escapes are read as UTF-8 (many exporters write UTF-8
/// directly); if they are not valid UTF-8, as ISO 8859-1.
pub fn decode_string(raw: &[u8]) -> Cow<'_, str> {
    let needs_work = raw.contains(&b'\\') || raw.windows(2).any(|w| w == b"''");
    if !needs_work {
        return match std::str::from_utf8(raw) {
            Ok(s) => Cow::Borrowed(s),
            Err(_) => Cow::Owned(latin1(raw)),
        };
    }

    let mut out = String::with_capacity(raw.len());
    let mut run_start = 0usize; // start of the pending run of ordinary bytes
    let mut i = 0usize;

    let flush = |out: &mut String, bytes: &[u8]| {
        if bytes.is_empty() {
            return;
        }
        match std::str::from_utf8(bytes) {
            Ok(s) => out.push_str(s),
            Err(_) => out.push_str(&latin1(bytes)),
        }
    };

    while i < raw.len() {
        let b = raw[i];
        if b == b'\'' && raw.get(i + 1) == Some(&b'\'') {
            flush(&mut out, &raw[run_start..i]);
            out.push('\'');
            i += 2;
            run_start = i;
            continue;
        }
        if b != b'\\' {
            i += 1;
            continue;
        }

        // Escape started by '\'.
        let rest = &raw[i..];
        if let Some((decoded, consumed)) = decode_escape(rest) {
            flush(&mut out, &raw[run_start..i]);
            out.push_str(&decoded);
            i += consumed;
            run_start = i;
        } else {
            // Stray backslash: keep it literally.
            i += 1;
        }
    }
    flush(&mut out, &raw[run_start..]);
    Cow::Owned(out)
}

/// Tries to decode an escape at the start of `s` (which begins with `\`).
/// Returns the decoded text and how many bytes were consumed.
fn decode_escape(s: &[u8]) -> Option<(String, usize)> {
    match s.get(1)? {
        b'\\' => Some(("\\".to_string(), 2)),
        b'S' if s.get(2) == Some(&b'\\') => {
            let c = *s.get(3)?;
            // `\S\'` appears as `\S\''` (doubled quote): consume both.
            let consumed = if c == b'\'' && s.get(4) == Some(&b'\'') {
                5
            } else {
                4
            };
            Some((char::from(c | 0x80).to_string(), consumed))
        }
        b'P' if s.get(3) == Some(&b'\\') => Some((String::new(), 4)),
        b'X' => match s.get(2)? {
            b'\\' => {
                let byte = hex_byte(s.get(3..5)?)?;
                Some((char::from(byte).to_string(), 5))
            }
            b'2' if s.get(3) == Some(&b'\\') => decode_wide(s, 4, 4),
            b'4' if s.get(3) == Some(&b'\\') => decode_wide(s, 4, 8),
            _ => None,
        },
        _ => None,
    }
}

/// Decodes `\X2\…\X0\` (`digits = 4`, UTF-16) or `\X4\…\X0\` (`digits = 8`,
/// UTF-32).
fn decode_wide(s: &[u8], start: usize, digits: usize) -> Option<(String, usize)> {
    let end_marker = b"\\X0\\";
    // Only as far as the digits go: looking for the end in the whole text, at
    // each start without one, would take forever.
    let digit = |b: &&u8| b.is_ascii_hexdigit();
    let body_len = s[start..].iter().take_while(digit).count();
    let (body, rest) = s[start..].split_at(body_len);
    if !rest.starts_with(end_marker) || !body.len().is_multiple_of(digits) {
        return None;
    }
    let mut text = String::new();
    if digits == 4 {
        let units: Option<Vec<u16>> = body
            .chunks(4)
            .map(|c| u16::from_str_radix(std::str::from_utf8(c).ok()?, 16).ok())
            .collect();
        text.extend(char::decode_utf16(units?).map(|r| r.unwrap_or('\u{FFFD}')));
    } else {
        for c in body.chunks(8) {
            let cp = u32::from_str_radix(std::str::from_utf8(c).ok()?, 16).ok()?;
            text.push(char::from_u32(cp).unwrap_or('\u{FFFD}'));
        }
    }
    Some((text, start + body_len + end_marker.len()))
}

fn hex_byte(h: &[u8]) -> Option<u8> {
    u8::from_str_radix(std::str::from_utf8(h).ok()?, 16).ok()
}

fn latin1(bytes: &[u8]) -> String {
    bytes.iter().map(|&b| char::from(b)).collect()
}

/// Encodes UTF-8 text in the STEP string format (ISO 10303-21), **without** the
/// outer single quotes:
/// - `'` → `''`
/// - `\` → `\\`
/// - printable ASCII (`0x20..=0x7E`) stays literal
/// - non-ASCII characters in the BMP (`U+0080..=U+FFFF`, e.g.: pt-BR accents)
///   are grouped into `\X2\HHHH…\X0\` blocks
/// - characters above the BMP (`> U+FFFF`) use `\X4\HHHHHHHH…\X0\`
pub fn encode_string(s: &str) -> String {
    use std::fmt::Write as _;

    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '\'' => out.push_str("''"),
            '\\' => out.push_str("\\\\"),
            '\x20'..='\x7E' => out.push(ch),
            c if (c as u32) <= 0xFFFF => {
                out.push_str("\\X2\\");
                let _ = write!(out, "{:04X}", c as u32);
                while let Some(&next) = chars.peek() {
                    if !matches!(next, '\'' | '\\' | '\x20'..='\x7E') && (next as u32) <= 0xFFFF {
                        chars.next();
                        let _ = write!(out, "{:04X}", next as u32);
                    } else {
                        break;
                    }
                }
                out.push_str("\\X0\\");
            }
            c => {
                out.push_str("\\X4\\");
                let _ = write!(out, "{:08X}", c as u32);
                while let Some(&next) = chars.peek() {
                    if (next as u32) > 0xFFFF {
                        chars.next();
                        let _ = write!(out, "{:08X}", next as u32);
                    } else {
                        break;
                    }
                }
                out.push_str("\\X0\\");
            }
        }
    }
    out
}
