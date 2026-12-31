//! IFC numbers and values written for the user to read. Every number with
//! decimals shown in the program goes through here; whoever compares or
//! computes accepts both forms ([`parse_number`]).

use clareza_i18n::t;
use clareza_step::Value;

/// Display text of a value: numbers without extra zeros, logicals in the chosen
/// language.
pub fn format_value(v: &Value<'_>) -> String {
    match v {
        Value::Null | Value::Derived => String::new(),
        Value::Integer(i) => i.to_string(),
        Value::Real(r) => format_real(*r),
        Value::String(s) => s.to_string(),
        Value::Enum("T") => t!("yes").into(),
        Value::Enum("F") => t!("no").into(),
        Value::Enum("U") => t!("unknown").into(),
        Value::Enum(e) => (*e).to_string(),
        Value::Binary(b) => (*b).to_string(),
        Value::Ref(id) => format!("#{id}"),
        Value::List(items) => {
            let real = |v: &Value<'_>| matches!(v.untyped(), Value::Real(_));
            let texts: Vec<String> = items.iter().map(format_value).collect();
            texts.join(if items.iter().any(real) { "; " } else { ", " })
        }
        Value::Typed(_, inner) => format_value(inner),
    }
}

/// Reads a logical written by [`format_value`] or by a person, in any of the
/// program's languages; `Some(None)` is the undefined one.
pub fn logical(text: &str) -> Option<Option<bool>> {
    let text = text.trim();
    // A table asks this of every cell: hardly any is a logical.
    if text.is_empty() || text.len() > 40 {
        return None;
    }
    let low = text.to_lowercase();
    let own = |t: &str| low == t.to_lowercase();
    match low.as_str() {
        "sim" | "yes" | "true" => Some(Some(true)),
        "não" | "nao" | "no" | "false" => Some(Some(false)),
        "indefinido" | "desconhecido" | "unknown" => Some(None),
        _ if own(t!("yes")) => Some(Some(true)),
        _ if own(t!("no")) => Some(Some(false)),
        _ if own(t!("unknown")) => Some(None),
        _ => None,
    }
}

/// The same for what is typed into a logical field, where STEP (`.T.`, `F`,
/// `U`) and 1 and 0 are also accepted.
pub fn typed_logical(text: &str) -> Option<Option<bool>> {
    let text = text.trim().trim_matches('.');
    match text {
        "T" | "t" | "1" => Some(Some(true)),
        "F" | "f" | "0" => Some(Some(false)),
        "U" | "u" => Some(None),
        _ => logical(text),
    }
}

/// Puts the chosen decimal mark in an already written number ("1.5" → "1,5").
pub fn decimal_mark(number: impl ToString) -> String {
    let mark = clareza_i18n::decimal().to_string();
    number.to_string().replace(['.', ','], &mark)
}

/// Number with a fixed number of decimals.
pub fn number(v: f64, decimals: usize) -> String {
    let s = format!("{v:.decimals$}");
    // "-0.000" says nothing.
    match s.strip_prefix('-') {
        Some(r) if r.chars().all(|c| c == '0' || c == '.') => decimal_mark(r),
        _ => decimal_mark(s),
    }
}

/// The same, always with the sign: for offsets, rotations and elevations.
pub fn signed(v: f64, decimals: usize) -> String {
    let s = number(v, decimals);
    match s.starts_with('-') {
        true => s,
        false => format!("+{s}"),
    }
}

/// Up to `decimals` places, without trailing zeros.
pub fn short_number(v: f64, decimals: usize) -> String {
    let s = format!("{v:.decimals$}");
    let s = match s.contains('.') {
        true => s.trim_end_matches('0').trim_end_matches('.'),
        false => &s,
    };
    decimal_mark(if s == "-0" { "0" } else { s })
}

/// Whole number with a thousands separator.
pub fn thousands(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(clareza_i18n::thousands());
        }
        out.push(c);
    }
    out
}

/// Points and sizes: numbers separated by `sep`, with the same decimals.
pub fn numbers<const N: usize>(v: [f64; N], decimals: usize, sep: &str) -> String {
    v.map(|v| number(v, decimals)).join(sep)
}

/// Number written with a comma or a point.
pub fn parse_number(text: &str) -> Option<f64> {
    let t: String = (text.chars().filter(|c| !c.is_whitespace()))
        .map(|c| match c {
            '−' => '-',
            ',' => '.',
            c => c,
        })
        .collect();
    t.parse().ok().filter(|v: &f64| v.is_finite())
}

/// Up to 6 decimal places, without trailing zeros.
pub(crate) fn format_real(r: f64) -> String {
    short_number(r, 6)
}

#[cfg(test)]
#[path = "format_tests.rs"]
mod tests;
