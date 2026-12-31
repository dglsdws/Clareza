//! `IfcGloballyUniqueId` generator (22-character IFC base64, 128 bits).

use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

const B64: &[u8; 64] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz_$";

static COUNTER: AtomicU64 = AtomicU64::new(1);

/// Generates a new valid `IfcGloballyUniqueId` (22 chars, first digit in
/// `0..=3`).
pub fn new_ifc_guid() -> String {
    let hi = random_u64();
    let lo = random_u64();
    encode_u128(((hi as u128) << 64) | (lo as u128))
}

fn random_u64() -> u64 {
    let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    let mut h = RandomState::new().build_hasher();
    h.write_u64(seq);
    h.write_u64(nanos);
    h.write_u32(std::process::id());
    h.finish()
}

fn encode_u128(v: u128) -> String {
    let mut out = [0u8; 22];
    // The 2 most significant bits in the first character (`0..=3`), followed by
    // 21 × 6 bits.
    out[0] = B64[((v >> 126) & 0x3) as usize];
    for (i, slot) in out.iter_mut().enumerate().skip(1) {
        let shift = 126 - i * 6;
        *slot = B64[((v >> shift) & 0x3F) as usize];
    }
    String::from_utf8(out.to_vec()).expect("the alphabet is ASCII")
}
