//! Extraction of the `.ifc` file contained in an `.ifczip` (standard ZIP:
//! Stored or Deflate).

use clareza_i18n::t;
use std::io::{Read, Write};

use flate2::read::DeflateDecoder;
use flate2::write::DeflateEncoder;
use flate2::{Compression, Crc};

use crate::error::ErrorKind;

const SIG_LOCAL: u32 = 0x0403_4b50;
const SIG_CENTRAL: u32 = 0x0201_4b50;
const SIG_EOCD: u32 = 0x0605_4b50;
const SIG_ZIP64_LOCATOR: u32 = 0x0706_4b50;
const SIG_ZIP64_EOCD: u32 = 0x0606_4b50;

/// An `.ifczip` that expands more than this is not a model: IFC text shrinks
/// some 5 to 20 times. Below `FREE_SIZE` the ratio does not matter.
const MAX_RATIO: u64 = 100;
const FREE_SIZE: u64 = 256 << 20;

fn is_bomb(packed: u64, size: u64) -> bool {
    size > FREE_SIZE && size / packed.max(1) > MAX_RATIO
}

/// Checks whether the bytes start with the signature of a ZIP file.
pub(crate) fn is_zip(data: &[u8]) -> bool {
    data.starts_with(b"PK\x03\x04") || data.starts_with(b"PK\x05\x06")
}

struct Entry {
    name: String,
    method: u16,
    crc32: u32,
    compressed_size: u64,
    uncompressed_size: u64,
    local_offset: u64,
}

/// Extracts the first `.ifc` file from an `.ifczip` along with the entry name.
pub(crate) fn extract_ifc_with_name(data: &[u8]) -> Result<(Vec<u8>, String), ErrorKind> {
    let eocd_pos = find_eocd(data).ok_or_else(|| ErrorKind::InvalidZip(t!("zip-no-end").into()))?;

    let mut cd_entries = read_u16(data, eocd_pos + 10)? as u64;
    let mut cd_size = read_u32(data, eocd_pos + 12)? as u64;
    let mut cd_offset = read_u32(data, eocd_pos + 16)? as u64;

    // ZIP64 support when some EOCD field is saturated.
    if (cd_entries == 0xFFFF || cd_size == 0xFFFF_FFFF || cd_offset == 0xFFFF_FFFF)
        && eocd_pos >= 20
        && read_u32(data, eocd_pos - 20)? == SIG_ZIP64_LOCATOR
    {
        let z64_offset = usize::try_from(read_u64(data, eocd_pos - 12)?)
            .map_err(|_| ErrorKind::InvalidZip(t!("zip-bad-zip64").into()))?;
        if z64_offset
            .checked_add(56)
            .is_none_or(|end| end > data.len())
            || read_u32(data, z64_offset)? != SIG_ZIP64_EOCD
        {
            return Err(ErrorKind::InvalidZip(t!("zip-bad-zip64").into()));
        }
        cd_entries = read_u64(data, z64_offset + 32)?;
        cd_size = read_u64(data, z64_offset + 40)?;
        cd_offset = read_u64(data, z64_offset + 48)?;
    }

    let cd_start = usize::try_from(cd_offset)
        .map_err(|_| ErrorKind::InvalidZip(t!("zip-bad-dir-offset").into()))?;
    let cd_end = cd_start
        .checked_add(
            usize::try_from(cd_size)
                .map_err(|_| ErrorKind::InvalidZip(t!("zip-bad-dir-size").into()))?,
        )
        .filter(|&end| end <= data.len())
        .ok_or_else(|| ErrorKind::InvalidZip(t!("zip-cut-dir").into()))?;

    let mut entries = Vec::new();
    let mut pos = cd_start;
    for _ in 0..cd_entries {
        if pos.checked_add(46).is_none_or(|end| end > cd_end) || read_u32(data, pos)? != SIG_CENTRAL
        {
            return Err(ErrorKind::InvalidZip(t!("zip-bad-dir-entry").into()));
        }
        let method = read_u16(data, pos + 10)?;
        let crc32 = read_u32(data, pos + 16)?;
        let mut compressed_size = read_u32(data, pos + 20)? as u64;
        let mut uncompressed_size = read_u32(data, pos + 24)? as u64;
        let name_len = read_u16(data, pos + 28)? as usize;
        let extra_len = read_u16(data, pos + 30)? as usize;
        let comment_len = read_u16(data, pos + 32)? as usize;
        let mut local_offset = read_u32(data, pos + 42)? as u64;

        let name_start = pos + 46;
        let extra_start = name_start + name_len;
        let next = extra_start + extra_len + comment_len;
        if next > cd_end {
            return Err(ErrorKind::InvalidZip(t!("zip-cut-dir-entry").into()));
        }

        let name = decode_name(&data[name_start..extra_start]);
        if uncompressed_size == 0xFFFF_FFFF
            || compressed_size == 0xFFFF_FFFF
            || local_offset == 0xFFFF_FFFF
        {
            parse_zip64_extra(
                &data[extra_start..extra_start + extra_len],
                &mut uncompressed_size,
                &mut compressed_size,
                &mut local_offset,
            )?;
        }

        entries.push(Entry {
            name,
            method,
            crc32,
            compressed_size,
            uncompressed_size,
            local_offset,
        });
        pos = next;
    }

    let entry =
        pick_ifc_entry(&entries).ok_or_else(|| ErrorKind::InvalidZip(t!("zip-no-ifc").into()))?;

    if entry.uncompressed_size > u32::MAX as u64 {
        return Err(ErrorKind::FileTooLarge);
    }
    if entry.method != 0 && is_bomb(entry.compressed_size, entry.uncompressed_size) {
        return Err(ErrorKind::InvalidZip(t!(
            "zip-bomb",
            mb = entry.uncompressed_size >> 20
        )));
    }

    let local = usize::try_from(entry.local_offset)
        .map_err(|_| ErrorKind::InvalidZip(t!("zip-bad-local-offset").into()))?;
    if local.checked_add(30).is_none_or(|end| end > data.len())
        || read_u32(data, local)? != SIG_LOCAL
    {
        return Err(ErrorKind::InvalidZip(t!("zip-bad-local-header").into()));
    }
    let local_name_len = read_u16(data, local + 26)? as usize;
    let local_extra_len = read_u16(data, local + 28)? as usize;
    let payload_start = local + 30 + local_name_len + local_extra_len;
    if payload_start > data.len() {
        return Err(ErrorKind::InvalidZip(t!("zip-cut-local-header").into()));
    }
    let comp_len = usize::try_from(entry.compressed_size)
        .map_err(|_| ErrorKind::InvalidZip(t!("zip-bad-packed-size").into()))?;
    let payload_end = payload_start
        .checked_add(comp_len)
        .filter(|&end| end <= data.len())
        .ok_or_else(|| ErrorKind::InvalidZip(t!("zip-cut-data").into()))?;
    let payload = &data[payload_start..payload_end];

    let out = match entry.method {
        0 => payload.to_vec(),
        8 => {
            // Reads at most the declared size + 1 byte: if more comes, the size
            // does not match and the error below is reported (anti zip-bomb).
            let mut decoder = DeflateDecoder::new(payload).take(entry.uncompressed_size + 1);
            let mut buf =
                Vec::with_capacity(entry.uncompressed_size.min(64 * 1024 * 1024) as usize);
            decoder
                .read_to_end(&mut buf)
                .map_err(|e| ErrorKind::InvalidZip(t!("zip-deflate-failed", e = e)))?;
            if buf.len() > u32::MAX as usize {
                return Err(ErrorKind::FileTooLarge);
            }
            buf
        }
        other => {
            return Err(ErrorKind::InvalidZip(t!("zip-method", other = other)));
        }
    };

    if out.len() as u64 != entry.uncompressed_size {
        return Err(ErrorKind::InvalidZip(t!(
            "zip-size-differs",
            got = out.len(),
            want = entry.uncompressed_size
        )));
    }

    let mut crc = Crc::new();
    crc.update(&out);
    if crc.sum() != entry.crc32 {
        return Err(ErrorKind::InvalidZip(t!("zip-crc").into()));
    }

    Ok((out, entry.name.clone()))
}

/// Compresses the bytes of an `.ifc` into a standard `.ifczip` file (Deflate +
/// CRC-32).
pub fn pack_ifc_zip(entry_name: &str, ifc_bytes: &[u8]) -> std::io::Result<Vec<u8>> {
    // Never with folders: some programs would extract it somewhere else.
    let entry_name = match entry_name.rsplit(['/', '\\']).next() {
        None | Some("" | "." | "..") => "model.ifc",
        Some(name) => name,
    };
    let mut crc = Crc::new();
    crc.update(ifc_bytes);
    let crc32 = crc.sum();

    let mut enc = DeflateEncoder::new(Vec::new(), Compression::default());
    enc.write_all(ifc_bytes)?;
    let compressed = enc.finish()?;

    let name_bytes = entry_name.as_bytes();
    let name_len = u16::try_from(name_bytes.len())
        .map_err(|_| std::io::Error::new(std::io::ErrorKind::InvalidInput, t!("zip-long-name")))?;
    let comp_len = u32::try_from(compressed.len()).map_err(|_| {
        std::io::Error::new(std::io::ErrorKind::InvalidInput, t!("zip-packed-too-big"))
    })?;
    let uncomp_len = u32::try_from(ifc_bytes.len()).map_err(|_| {
        std::io::Error::new(std::io::ErrorKind::InvalidInput, t!("zip-ifc-too-big"))
    })?;

    let mut out =
        Vec::with_capacity(30 + name_bytes.len() + compressed.len() + 46 + name_bytes.len() + 22);

    // Local File Header (30 bytes + name)
    let local_offset = out.len() as u32;
    out.extend_from_slice(&SIG_LOCAL.to_le_bytes());
    out.extend_from_slice(&20u16.to_le_bytes()); // version needed (2.0)
    out.extend_from_slice(&0x0800u16.to_le_bytes()); // flags: UTF-8 filename
    out.extend_from_slice(&8u16.to_le_bytes()); // method: Deflate
    out.extend_from_slice(&0u16.to_le_bytes()); // mod time
    out.extend_from_slice(&0u16.to_le_bytes()); // mod date
    out.extend_from_slice(&crc32.to_le_bytes());
    out.extend_from_slice(&comp_len.to_le_bytes());
    out.extend_from_slice(&uncomp_len.to_le_bytes());
    out.extend_from_slice(&name_len.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes()); // extra len
    out.extend_from_slice(name_bytes);
    out.extend_from_slice(&compressed);

    // Central Directory Header (46 bytes + name)
    let cd_offset = out.len() as u32;
    out.extend_from_slice(&SIG_CENTRAL.to_le_bytes());
    out.extend_from_slice(&20u16.to_le_bytes()); // version made by
    out.extend_from_slice(&20u16.to_le_bytes()); // version needed
    out.extend_from_slice(&0x0800u16.to_le_bytes()); // flags: UTF-8
    out.extend_from_slice(&8u16.to_le_bytes()); // method: Deflate
    out.extend_from_slice(&0u16.to_le_bytes()); // mod time
    out.extend_from_slice(&0u16.to_le_bytes()); // mod date
    out.extend_from_slice(&crc32.to_le_bytes());
    out.extend_from_slice(&comp_len.to_le_bytes());
    out.extend_from_slice(&uncomp_len.to_le_bytes());
    out.extend_from_slice(&name_len.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes()); // extra len
    out.extend_from_slice(&0u16.to_le_bytes()); // comment len
    out.extend_from_slice(&0u16.to_le_bytes()); // disk start
    out.extend_from_slice(&0u16.to_le_bytes()); // internal attrs
    out.extend_from_slice(&0u32.to_le_bytes()); // external attrs
    out.extend_from_slice(&local_offset.to_le_bytes());
    out.extend_from_slice(name_bytes);
    let cd_size = (out.len() as u32) - cd_offset;

    // End of Central Directory (22 bytes)
    out.extend_from_slice(&SIG_EOCD.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes()); // disk number
    out.extend_from_slice(&0u16.to_le_bytes()); // cd start disk
    out.extend_from_slice(&1u16.to_le_bytes()); // entries on this disk
    out.extend_from_slice(&1u16.to_le_bytes()); // total entries
    out.extend_from_slice(&cd_size.to_le_bytes());
    out.extend_from_slice(&cd_offset.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes()); // comment len

    Ok(out)
}

/// CP437 (0x80..=0xFF): code page used by ZIP without the UTF-8 flag.
const CP437_HIGH: [char; 128] = [
    'Ç', 'ü', 'é', 'â', 'ä', 'à', 'å', 'ç', 'ê', 'ë', 'è', 'ï', 'î', 'ì', 'Ä', 'Å', 'É', 'æ', 'Æ',
    'ô', 'ö', 'ò', 'û', 'ù', 'ÿ', 'Ö', 'Ü', '¢', '£', '¥', '₧', 'ƒ', 'á', 'í', 'ó', 'ú', 'ñ', 'Ñ',
    'ª', 'º', '¿', '⌐', '¬', '½', '¼', '¡', '«', '»', '░', '▒', '▓', '│', '┤', '╡', '╢', '╖', '╕',
    '╣', '║', '╗', '╝', '╜', '╛', '┐', '└', '┴', '┬', '├', '─', '┼', '╞', '╟', '╚', '╔', '╩', '╦',
    '╠', '═', '╬', '╧', '╨', '╤', '╥', '╙', '╘', '╒', '╓', '╫', '╪', '┘', '┌', '█', '▄', '▌', '▐',
    '▀', 'α', 'ß', 'Γ', 'π', 'Σ', 'σ', 'µ', 'τ', 'Φ', 'Θ', 'Ω', 'δ', '∞', 'φ', 'ε', '∩', '≡', '±',
    '≥', '≤', '⌠', '⌡', '÷', '≈', '°', '∙', '·', '√', 'ⁿ', '²', '■', ' ',
];

/// Decodes an entry name: UTF-8 when valid (flag 11 or not); otherwise CP437,
/// which is how Windows Explorer writes accented names.
fn decode_name(raw: &[u8]) -> String {
    match std::str::from_utf8(raw) {
        Ok(s) => s.to_owned(),
        Err(_) => raw
            .iter()
            .map(|&b| {
                if b < 0x80 {
                    char::from(b)
                } else {
                    CP437_HIGH[usize::from(b - 0x80)]
                }
            })
            .collect(),
    }
}

fn pick_ifc_entry(entries: &[Entry]) -> Option<&Entry> {
    let is_regular = |e: &&Entry| {
        !e.name.is_empty()
            && !e.name.ends_with('/')
            && !e.name.starts_with("__MACOSX/")
            && !e
                .name
                .rsplit('/')
                .next()
                .is_some_and(|f| f.starts_with("._"))
    };
    if let Some(ifc) = entries.iter().filter(is_regular).find(|e| {
        e.name
            .rsplit('.')
            .next()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("ifc"))
            && e.name.contains('.')
    }) {
        return Some(ifc);
    }
    let mut regular = entries.iter().filter(is_regular);
    let first = regular.next()?;
    regular.next().is_none().then_some(first)
}

fn find_eocd(data: &[u8]) -> Option<usize> {
    if data.len() < 22 {
        return None;
    }
    let min_pos = data.len().saturating_sub(22 + 65_535);
    for pos in (min_pos..=data.len() - 22).rev() {
        if read_u32(data, pos).ok() == Some(SIG_EOCD) {
            let comment_len = read_u16(data, pos + 20).ok()? as usize;
            if pos + 22 + comment_len == data.len() {
                return Some(pos);
            }
        }
    }
    None
}

fn parse_zip64_extra(
    extra: &[u8],
    uncompressed: &mut u64,
    compressed: &mut u64,
    local_offset: &mut u64,
) -> Result<(), ErrorKind> {
    let mut pos = 0;
    while pos + 4 <= extra.len() {
        let header_id = read_u16(extra, pos)?;
        let size = read_u16(extra, pos + 2)? as usize;
        pos += 4;
        if pos + size > extra.len() {
            return Err(ErrorKind::InvalidZip(t!("zip-cut-extra").into()));
        }
        if header_id == 0x0001 {
            let field = &extra[pos..pos + size];
            let mut f = 0;
            if *uncompressed == 0xFFFF_FFFF {
                *uncompressed = read_u64(field, f)?;
                f += 8;
            }
            if *compressed == 0xFFFF_FFFF {
                *compressed = read_u64(field, f)?;
                f += 8;
            }
            if *local_offset == 0xFFFF_FFFF {
                *local_offset = read_u64(field, f)?;
            }
            return Ok(());
        }
        pos += size;
    }
    Ok(())
}

fn read_u16(data: &[u8], offset: usize) -> Result<u16, ErrorKind> {
    let bytes: [u8; 2] = data
        .get(offset..offset + 2)
        .and_then(|s| s.try_into().ok())
        .ok_or_else(|| ErrorKind::InvalidZip(t!("zip-cut-file").into()))?;
    Ok(u16::from_le_bytes(bytes))
}

fn read_u32(data: &[u8], offset: usize) -> Result<u32, ErrorKind> {
    let bytes: [u8; 4] = data
        .get(offset..offset + 4)
        .and_then(|s| s.try_into().ok())
        .ok_or_else(|| ErrorKind::InvalidZip(t!("zip-cut-file").into()))?;
    Ok(u32::from_le_bytes(bytes))
}

fn read_u64(data: &[u8], offset: usize) -> Result<u64, ErrorKind> {
    let bytes: [u8; 8] = data
        .get(offset..offset + 8)
        .and_then(|s| s.try_into().ok())
        .ok_or_else(|| ErrorKind::InvalidZip(t!("zip-cut-file").into()))?;
    Ok(u64::from_le_bytes(bytes))
}
