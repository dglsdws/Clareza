//! Identifiers, dates and base64.

use jiff::fmt::temporal::Pieces;
use jiff::tz::{Offset, TimeZone};
use jiff::{Timestamp, ZonedDateTime};

/// Random identifier in UUID v4 format (like BCF GUIDs).
pub fn new_guid() -> String {
    use std::hash::BuildHasher;
    let s = std::collections::hash_map::RandomState::new();
    let t = std::time::SystemTime::now();
    let a = s.hash_one((t, 1u8));
    let b = s.hash_one((t, 2u8));
    format!(
        "{:08x}-{:04x}-4{:03x}-{:04x}-{:012x}",
        a >> 32,
        (a >> 16) & 0xffff,
        a & 0x0fff,
        0x8000 | ((b >> 48) & 0x3fff),
        b & 0xffff_ffff_ffff
    )
}

/// Current date and time (UTC) in ISO 8601.
pub fn now_iso() -> String {
    iso_seconds(Timestamp::now())
}

fn iso_seconds(t: Timestamp) -> String {
    t.strftime("%Y-%m-%dT%H:%M:%SZ").to_string()
}

/// ISO 8601 with the time zone it was written in; fractions of a second only
/// when there are any.
fn iso(d: &ZonedDateTime) -> String {
    let nanos = d.subsec_nanosecond();
    let fraction = match nanos {
        0 => String::new(),
        n if n % 1_000_000 == 0 => format!(".{:03}", n / 1_000_000),
        n if n % 1_000 == 0 => format!(".{:06}", n / 1_000),
        n => format!(".{n:09}"),
    };
    let zone = match d.offset().is_zero() {
        true => "Z".to_owned(),
        false => d.strftime("%:z").to_string(),
    };
    format!("{}{fraction}{zone}", d.strftime("%Y-%m-%dT%H:%M:%S"))
}

/// BCF date (`xs:dateTime`): the time zone is optional and, without it, it is
/// UTC.
pub fn parse_date(text: &str) -> Option<ZonedDateTime> {
    let p = Pieces::parse(text.trim()).ok()?;
    let zone = p.to_numeric_offset().unwrap_or(Offset::UTC).to_time_zone();
    let written = p.date().to_datetime(p.time().unwrap_or_default());
    written.to_zoned_datetime(zone).ok()
}

/// Date read from a file, with an explicit time zone; what can't be interpreted
/// is left empty.
pub(crate) fn normalize_date(text: &str) -> String {
    parse_date(text).as_ref().map_or(String::new(), iso)
}

/// A date without a time zone that, read as UTC, would fall before `floor`
/// (when it could not exist) was written in local time, as Bonsai does. Assumes
/// the time zone `zone`; if it still doesn't fit, it stays as it was.
pub(crate) fn local_if_before(text: &str, floor: &str, zone: &TimeZone) -> Option<String> {
    let p = Pieces::parse(text.trim()).ok()?;
    if p.offset().is_some() {
        return None;
    }
    let written = p.date().to_datetime(p.time()?);
    let floor = parse_date(floor)?.timestamp();
    let at = |zone: &TimeZone| zone.to_ambiguous_timestamp(written).earlier().ok();
    if at(&TimeZone::UTC)? >= floor {
        return None;
    }
    let local = at(zone)?;
    (local >= floor).then(|| iso(&local.to_zoned_datetime(TimeZone::UTC)))
}

/// IFC `GlobalId`: 22 characters from its own alphabet.
pub fn is_ifc_guid(s: &str) -> bool {
    s.len() == 22
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'$'))
}

/// BCF GUID: lowercase and without braces (3.0 requires it; 2.1 accepts it).
pub(crate) fn normalize_guid(s: &str) -> Option<String> {
    let s = s.trim().trim_matches(['{', '}']).to_ascii_lowercase();
    let ok = s.len() == 36
        && s.bytes().enumerate().all(|(i, c)| {
            if matches!(i, 8 | 13 | 18 | 23) {
                c == b'-'
            } else {
                c.is_ascii_hexdigit()
            }
        });
    ok.then_some(s)
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn base64_encode(data: &[u8]) -> String {
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let n = (u32::from(chunk[0]) << 16)
            | (u32::from(*chunk.get(1).unwrap_or(&0)) << 8)
            | u32::from(*chunk.get(2).unwrap_or(&0));
        for k in 0..4 {
            if k <= chunk.len() {
                out.push(B64[(n >> (18 - 6 * k)) as usize & 63] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

pub fn base64_decode(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let mut acc = 0u32;
    let mut bits = 0;
    for c in text.bytes().filter(|c| !c.is_ascii_whitespace()) {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => continue,
            _ => return None,
        };
        acc = (acc << 6) | u32::from(v);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    Some(out)
}

#[cfg(test)]
#[path = "util_tests.rs"]
mod tests;
