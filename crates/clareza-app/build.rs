//! Puts the icon, the name and the version inside the `.exe`. Windows takes from
//! the icon the drawing made for each size: in Explorer, on the taskbar and,
//! through `app_icon`, in the window. The name appears in "Open with" and in the
//! Task Manager. The command line (`clareza-cli`) uses this same file.

use std::path::PathBuf;

const RT_ICON: u16 = 3;
const RT_GROUP_ICON: u16 = 14;
const RT_VERSION: u16 = 16;

fn main() {
    let here = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("set by cargo"));
    let ico = here.join("../../images/clareza/clareza-icon.ico");
    println!("cargo:rerun-if-changed=../clareza-app/build.rs");
    let name = here.join("../../images/clareza/name.txt");
    for file in [&ico, &name] {
        println!("cargo:rerun-if-changed={}", file.display());
    }
    let target = |k: &str| std::env::var(k).unwrap_or_default();
    if target("CARGO_CFG_TARGET_OS") != "windows" || target("CARGO_CFG_TARGET_ENV") != "msvc" {
        return;
    }
    let data = std::fs::read(&ico).expect("images/clareza/clareza-icon.ico");
    let out = PathBuf::from(std::env::var("OUT_DIR").expect("set by cargo")).join("app.res");
    let product = std::fs::read_to_string(&name).expect("images/clareza/name.txt");
    let product = product.trim();
    let name = match target("CARGO_PKG_NAME").as_str() {
        "clareza-cli" => format!("{product} (command line)"),
        _ => product.to_owned(),
    };
    let mut res = resources(&data);
    push(&mut res, RT_VERSION, 1, &version(product, &name));
    std::fs::write(&out, res).expect("write app.res");
    println!("cargo:rustc-link-arg-bins={}", out.display());
}

/// The `.ico` in the compiled resource format (`.res`), which the linker
/// accepts: each image is a resource and group 1 says which one serves each
/// size.
fn resources(ico: &[u8]) -> Vec<u8> {
    let u16_at = |i: usize| u16::from_le_bytes([ico[i], ico[i + 1]]);
    let u32_at = |i: usize| u32::from_le_bytes([ico[i], ico[i + 1], ico[i + 2], ico[i + 3]]);
    let count = u16_at(4);
    let mut out = Vec::new();
    push(&mut out, 0, 0, &[]);
    let mut group = ico[..6].to_vec();
    for n in 0..count {
        // Image header: 12 bytes equal to the group's, and its position.
        let entry = 6 + 16 * usize::from(n);
        let (len, at) = (u32_at(entry + 8) as usize, u32_at(entry + 12) as usize);
        push(&mut out, RT_ICON, n + 1, &ico[at..at + len]);
        group.extend(&ico[entry..entry + 12]);
        group.extend((n + 1).to_le_bytes());
    }
    push(&mut out, RT_GROUP_ICON, 1, &group);
    out
}

/// Name and version (`VS_VERSIONINFO`).
fn version(product: &str, name: &str) -> Vec<u8> {
    let part = |k: &str| -> u32 {
        let text = std::env::var(format!("CARGO_PKG_VERSION_{k}")).unwrap_or_default();
        text.parse().unwrap_or(0)
    };
    let high = part("MAJOR") << 16 | part("MINOR");
    let low = part("PATCH") << 16;
    // Signature, structure, file and product versions, mask, flags, system
    // (Windows NT) and type (program).
    let fixed = [
        0xFEEF_04BD,
        0x1_0000,
        high,
        low,
        high,
        low,
        0x3F,
        0,
        0x4_0004,
        1,
        0,
        0,
        0,
    ];
    let fixed: Vec<u8> = fixed.iter().flat_map(|v: &u32| v.to_le_bytes()).collect();
    let full = std::env::var("CARGO_PKG_VERSION").unwrap_or_default();
    let texts = [
        ("FileDescription", name),
        ("FileVersion", &full),
        ("ProductName", product),
        ("ProductVersion", &full),
    ];
    let texts: Vec<_> = texts
        .iter()
        .map(|(k, v)| block(k, Some(v), &[], &[]))
        .collect();
    // English, Unicode.
    let table = block("040904B0", None, &[], &texts);
    let strings = block("StringFileInfo", None, &[], &[table]);
    let translation = block("Translation", None, &[0x09, 0x04, 0xB0, 0x04], &[]);
    let var = block("VarFileInfo", None, &[], &[translation]);
    block("VS_VERSION_INFO", None, &fixed, &[strings, var])
}

/// Piece of `VS_VERSIONINFO`: sizes, key, value (text or bytes) and the pieces
/// inside it, each aligned to 4 bytes.
fn block(key: &str, text: Option<&str>, bytes: &[u8], inside: &[Vec<u8>]) -> Vec<u8> {
    let wide = |s: &str| -> Vec<u8> {
        let units = s.encode_utf16().chain([0]);
        units.flat_map(u16::to_le_bytes).collect()
    };
    let align = |v: &mut Vec<u8>| v.resize(v.len().next_multiple_of(4), 0);
    let value = text.map_or_else(|| bytes.to_vec(), wide);
    // A text is counted in characters.
    let count = if text.is_some() {
        value.len() / 2
    } else {
        value.len()
    };
    let mut out = vec![0; 2];
    for v in [count, usize::from(text.is_some() || value.is_empty())] {
        out.extend(u16::try_from(v).expect("short").to_le_bytes());
    }
    out.extend(wide(key));
    align(&mut out);
    out.extend(value);
    for piece in inside {
        align(&mut out);
        out.extend(piece);
    }
    let size = u16::try_from(out.len()).expect("short").to_le_bytes();
    out[..2].copy_from_slice(&size);
    out
}

fn push(out: &mut Vec<u8>, kind: u16, id: u16, data: &[u8]) {
    let len = u32::try_from(data.len()).expect("small icon");
    out.extend(len.to_le_bytes());
    out.extend(32u32.to_le_bytes()); // size of this header
    for v in [0xFFFF, kind, 0xFFFF, id] {
        out.extend(v.to_le_bytes());
    }
    // Version, options, language and characteristics: the default.
    out.extend([0; 16]);
    out.extend(data);
    out.resize(out.len().next_multiple_of(4), 0);
}
