//! What goes to the terminal. A name in a received file may bring codes that the
//! terminal obeys: they clear the screen, or write over what was said. Here they
//! come out as they are written in JSON (`\u001b`), which is also right when the
//! output is JSON.

use std::io::{BufWriter, Result, Write};

pub struct Plain<W: Write> {
    out: BufWriter<W>,
    /// The first half of what may be a code, waiting for the second.
    held: Option<u8>,
}

/// Writes all at once.
pub fn write<W: Write>(out: W, f: impl FnOnce(&mut Plain<W>) -> Result<()>) -> Result<()> {
    let mut plain = Plain {
        out: BufWriter::new(out),
        held: None,
    };
    f(&mut plain)?;
    plain.flush()
}

/// Starts U+0080 to U+009F in UTF-8, codes that some terminals also obey.
const HIGH: u8 = 0xc2;

impl<W: Write> Write for Plain<W> {
    fn write(&mut self, bytes: &[u8]) -> Result<usize> {
        for &b in bytes {
            match (self.held.take(), b) {
                (Some(HIGH), 0x80..=0x9f) => {
                    write!(self.out, "\\u{b:04x}")?;
                    continue;
                }
                (Some(HIGH), _) => self.out.write_all(&[HIGH])?,
                (Some(_), b'\n') => self.out.write_all(b"\r")?,
                // Alone, it goes back to the start of the line.
                (Some(_), _) => self.out.write_all(b"\\u000d")?,
                (None, _) => {}
            }
            match b {
                HIGH | b'\r' => self.held = Some(b),
                b'\n' | b'\t' => self.out.write_all(&[b])?,
                _ if b.is_ascii_control() => write!(self.out, "\\u{b:04x}")?,
                _ => self.out.write_all(&[b])?,
            }
        }
        Ok(bytes.len())
    }

    fn flush(&mut self) -> Result<()> {
        self.out.flush()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(parts: &[&[u8]]) -> String {
        let mut out = Vec::new();
        write(&mut out, |w| parts.iter().try_for_each(|p| w.write_all(p))).unwrap();
        String::from_utf8(out).unwrap()
    }

    #[test]
    fn the_terminal_receives_no_codes() {
        let codes = "\u{1b}[2J a\rb \u{7f} \u{9b}31m \u{7}";
        let plain = r"\u001b[2J a\u000db \u007f \u009b31m \u0007";
        assert_eq!(said(&[codes.as_bytes()]), plain);
        let one_by_one: Vec<&[u8]> = codes.as_bytes().chunks(1).collect();
        assert_eq!(said(&one_by_one), plain);
    }

    #[test]
    fn the_rest_stays_as_it_is() {
        let text = "é ° \u{a0}» 日本 🦜\tx\r\ny\n";
        assert_eq!(said(&[text.as_bytes()]), text);
    }
}
