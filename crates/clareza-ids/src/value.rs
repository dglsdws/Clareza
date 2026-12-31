//! IDS values (`simpleValue` or `xs:restriction`) and the comparison with IFC
//! values.

use std::collections::HashMap;

use clareza_i18n::t;
use clareza_model::decimal_mark;
use regex::{Regex, RegexBuilder};

/// Value required by a facet.
#[derive(Debug, Clone)]
pub enum IdsValue {
    Simple(String),
    Restriction(Box<Restriction>),
}

#[derive(Debug, Clone, Default)]
pub struct Restriction {
    /// `xs:string`, `xs:double`, `xs:integer`...
    pub base: String,
    pub enumeration: Vec<String>,
    /// XSD patterns (the original text and the already translated expression).
    pub patterns: Vec<(String, Regex)>,
    pub min_inclusive: Option<f64>,
    pub min_exclusive: Option<f64>,
    pub max_inclusive: Option<f64>,
    pub max_exclusive: Option<f64>,
    pub length: Option<usize>,
    pub min_length: Option<usize>,
    pub max_length: Option<usize>,
    pub total_digits: Option<usize>,
    pub fraction_digits: Option<usize>,
}

/// Value read from the IFC, ready to compare.
#[derive(Debug, Clone, PartialEq)]
pub enum Candidate {
    Str(String),
    Int(i64),
    Real(f64),
    Bool(bool),
}

impl std::fmt::Display for Candidate {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Candidate::Str(s) => write!(f, "\"{s}\""),
            Candidate::Int(i) => write!(f, "{i}"),
            Candidate::Real(r) => f.write_str(&decimal_mark(r)),
            Candidate::Bool(b) => write!(f, "{b}"),
        }
    }
}

/// Tolerance of IDS numeric comparisons (1e-6 relative + 1e-6 absolute).
fn tolerance(x: f64) -> f64 {
    match x.abs() * 1e-6 + 1e-6 {
        t if t.is_finite() => t,
        // Infinity minus infinity would be no number at all.
        _ => 0.0,
    }
}

/// Slack proportional to the size of the operands to make up for floating-point
/// (`f64`) rounding error.
fn fp_slack(x: f64, v: f64) -> f64 {
    match 1e-15 * x.abs().max(v.abs()) {
        slack if slack.is_finite() => slack,
        // Infinity (`1E400` in the file) would be close to everything.
        _ => 0.0,
    }
}

/// Number in XSD format (`42`, `-4.2`, `.5`, `4.2e1`). A comma is not allowed.
pub fn parse_number(s: &str) -> Option<f64> {
    let t = s.trim();
    let body = t.strip_prefix(['+', '-']).unwrap_or(t);
    let (mantissa, exp) = match body.find(['e', 'E']) {
        Some(i) => (&body[..i], Some(&body[i + 1..])),
        None => (body, None),
    };
    let (int, frac) = match mantissa.split_once('.') {
        Some((a, b)) => (a, Some(b)),
        None => (mantissa, None),
    };
    let digits = |x: &str| x.chars().all(|c| c.is_ascii_digit());
    let ok_mantissa = digits(int)
        && frac.is_none_or(digits)
        && !(int.is_empty() && frac.is_none_or(str::is_empty));
    let ok_exp = exp.is_none_or(|e| {
        let e = e.strip_prefix(['+', '-']).unwrap_or(e);
        !e.is_empty() && digits(e)
    });
    if ok_mantissa && ok_exp {
        t.parse().ok()
    } else {
        None
    }
}

/// Integer in XSD format (`42`, `-7`; no decimal point).
pub fn parse_integer(s: &str) -> Option<i64> {
    let t = s.trim();
    let body = t.strip_prefix(['+', '-']).unwrap_or(t);
    if !body.is_empty() && body.chars().all(|c| c.is_ascii_digit()) {
        t.parse().ok()
    } else {
        None
    }
}

/// A simple IDS value (text) compared with an IFC value.
fn simple_matches(expected: &str, v: &Candidate) -> bool {
    match v {
        Candidate::Str(s) => s == expected,
        // Integers are exact: the 1e-6 relative tolerance only applies to reals
        // (otherwise 1000000001 would match 1000000000).
        Candidate::Int(i) => match parse_integer(expected) {
            Some(x) => x == *i,
            None => parse_number(expected).is_some_and(|x| x == *i as f64),
        },
        Candidate::Real(r) => {
            parse_number(expected).is_some_and(|x| (r - x).abs() <= tolerance(x) + fp_slack(x, *r))
        }
        Candidate::Bool(b) => expected == if *b { "true" } else { "false" },
    }
}

/// How many digits a number has, in all and after the decimal point.
fn digits(v: &Candidate) -> Option<(usize, usize)> {
    /// The ones after it are only noise of the conversion to binary.
    const SURE: usize = 14;
    let text = match v {
        Candidate::Int(i) => i.unsigned_abs().to_string(),
        Candidate::Real(r) if r.is_finite() => {
            let sure: f64 = format!("{:.SURE$e}", r.abs()).parse().ok()?;
            sure.to_string()
        }
        _ => return None,
    };
    let (whole, fraction) = text.split_once('.').unwrap_or((&text, ""));
    let whole = whole.trim_start_matches('0');
    let leading = match whole.is_empty() {
        true => fraction.len() - fraction.trim_start_matches('0').len(),
        false => 0,
    };
    Some((whole.len() + fraction.len() - leading, fraction.len()))
}

impl IdsValue {
    /// Compares a name (class, set, property, attribute...).
    pub fn matches_str(&self, s: &str) -> bool {
        self.matches(&Candidate::Str(s.to_owned()))
    }

    pub fn matches(&self, v: &Candidate) -> bool {
        match self {
            IdsValue::Simple(expected) => simple_matches(expected, v),
            IdsValue::Restriction(r) => r.matches(v),
        }
    }

    /// Fixed values (simple value or enumeration), if there is only that.
    pub fn fixed_values(&self) -> Option<Vec<&str>> {
        match self {
            IdsValue::Simple(s) => Some(vec![s.as_str()]),
            IdsValue::Restriction(r)
                if !r.enumeration.is_empty()
                    && r.patterns.is_empty()
                    && r.length.is_none()
                    && r.min_length.is_none()
                    && r.max_length.is_none()
                    && r.total_digits.is_none()
                    && r.fraction_digits.is_none()
                    && !r.has_bounds() =>
            {
                Some(r.enumeration.iter().map(String::as_str).collect())
            }
            IdsValue::Restriction(_) => None,
        }
    }

    /// Readable text of what is required.
    pub fn describe(&self) -> String {
        match self {
            IdsValue::Simple(s) => format!("\"{s}\""),
            IdsValue::Restriction(r) => r.describe(),
        }
    }
}

impl Restriction {
    pub fn has_bounds(&self) -> bool {
        self.min_inclusive.is_some()
            || self.min_exclusive.is_some()
            || self.max_inclusive.is_some()
            || self.max_exclusive.is_some()
    }

    fn matches(&self, v: &Candidate) -> bool {
        if !self.enumeration.is_empty() && !self.enumeration.iter().any(|e| simple_matches(e, v)) {
            return false;
        }
        if !self.patterns.is_empty() {
            let Candidate::Str(s) = v else {
                return false;
            };
            if !self.patterns.iter().any(|(_, re)| re.is_match(s)) {
                return false;
            }
        }
        if self.has_bounds() {
            let (n, exact) = match v {
                Candidate::Int(i) => (*i as f64, true),
                // It is outside any bounds.
                Candidate::Real(r) if r.is_nan() => return false,
                Candidate::Real(r) => (*r, r.is_infinite()),
                _ => return false,
            };
            // Integers compare exactly (no tolerance).
            let below = |m: f64| match exact {
                true => n < m,
                false => n < m - tolerance(m) - fp_slack(m, n),
            };
            let above = |m: f64| match exact {
                true => n > m,
                false => n > m + tolerance(m) + fp_slack(m, n),
            };
            // Exclusive bounds: the tolerance pushes the bound inward, accepting
            // v >= m + tol (or v <= m - tol for the upper bound).
            let not_over = |m: f64| match exact {
                true => n <= m,
                false => n < m + tolerance(m) - fp_slack(m, n),
            };
            let not_under = |m: f64| match exact {
                true => n >= m,
                false => n > m - tolerance(m) + fp_slack(m, n),
            };
            if self.min_inclusive.is_some_and(below)
                || self.min_exclusive.is_some_and(not_over)
                || self.max_inclusive.is_some_and(above)
                || self.max_exclusive.is_some_and(not_under)
            {
                return false;
            }
        }
        if self.length.is_some() || self.min_length.is_some() || self.max_length.is_some() {
            let Candidate::Str(s) = v else {
                return false;
            };
            let n = s.chars().count();
            if self.length.is_some_and(|l| n != l)
                || self.min_length.is_some_and(|l| n < l)
                || self.max_length.is_some_and(|l| n > l)
            {
                return false;
            }
        }
        if self.total_digits.is_some() || self.fraction_digits.is_some() {
            let Some((total, fraction)) = digits(v) else {
                return false;
            };
            if self.total_digits.is_some_and(|n| total > n)
                || self.fraction_digits.is_some_and(|n| fraction > n)
            {
                return false;
            }
        }
        true
    }

    fn describe(&self) -> String {
        let mut parts = Vec::new();
        if !self.enumeration.is_empty() {
            let list: Vec<String> = self
                .enumeration
                .iter()
                .map(|e| format!("\"{e}\""))
                .collect();
            parts.push(t!("ids-value-one-of", list = list.join(", ")));
        }
        for (p, _) in &self.patterns {
            parts.push(t!("ids-value-pattern", p = p));
        }
        if let Some(m) = self.min_inclusive {
            parts.push(format!("≥ {}", decimal_mark(m)));
        }
        if let Some(m) = self.min_exclusive {
            parts.push(format!("> {}", decimal_mark(m)));
        }
        if let Some(m) = self.max_inclusive {
            parts.push(format!("≤ {}", decimal_mark(m)));
        }
        if let Some(m) = self.max_exclusive {
            parts.push(format!("< {}", decimal_mark(m)));
        }
        if let Some(l) = self.length {
            parts.push(t!("ids-value-length", l = l));
        }
        if let Some(l) = self.min_length {
            parts.push(t!("ids-value-min-length", l = l));
        }
        if let Some(l) = self.max_length {
            parts.push(t!("ids-value-max-length", l = l));
        }
        if let Some(n) = self.total_digits {
            parts.push(t!("ids-value-total-digits", n = n));
        }
        if let Some(n) = self.fraction_digits {
            parts.push(t!("ids-value-fraction-digits", n = n));
        }
        parts.join(", ")
    }
}

/// Memory, in bytes, that the patterns of a file can take up.
const PATTERNS_SIZE: usize = 256 << 20;

/// What the patterns of a file can still take up. A short one can become a
/// machine of several megabytes, and a file can have thousands of them.
pub struct PatternRoom {
    left: usize,
    /// The same pattern usually comes many times, and takes up only once.
    done: HashMap<String, Regex>,
}

impl Default for PatternRoom {
    fn default() -> Self {
        Self {
            left: PATTERNS_SIZE,
            done: HashMap::new(),
        }
    }
}

impl PatternRoom {
    /// Translates an XSD pattern into `regex` syntax (matching the whole text),
    /// taking its size from what is left.
    pub fn regex(&mut self, pattern: &str) -> Result<Regex, String> {
        if let Some(done) = self.done.get(pattern) {
            return Ok(done.clone());
        }
        let text = regex_text(pattern);
        // The library only says whether it fits in a size, not how much it took.
        for step in 0..=8 {
            let size = (64 << 10) << step;
            let last = step == 8;
            match RegexBuilder::new(&text).size_limit(size).build() {
                Err(regex::Error::CompiledTooBig(_)) if !last => {}
                Err(e) => {
                    return Err(t!("ids-value-bad-pattern", pattern = pattern, e = e));
                }
                Ok(done) => {
                    let left = self.left.checked_sub(size);
                    self.left = left.ok_or(t!("ids-value-too-many-patterns"))?;
                    self.done.insert(pattern.to_owned(), done.clone());
                    return Ok(done);
                }
            }
        }
        unreachable!("the last size always answers")
    }
}

type Chars<'a> = std::iter::Peekable<std::str::Chars<'a>>;

/// The XSD pattern in the notation of `regex`. Both look the same, but mean
/// different things in some places: above all, inside brackets.
fn regex_text(pattern: &str) -> String {
    let mut out = String::with_capacity(pattern.len() + 8);
    out.push_str("^(?:");
    let mut chars = pattern.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' => escape(&mut chars, &mut out),
            '[' => brackets(&mut chars, &mut out),
            // In XSD, ^ and $ outside classes are ordinary characters.
            '^' | '$' => out.extend(['\\', c]),
            '.' => out.push_str(r"[^\n\r]"),
            _ => out.push(c),
        }
    }
    out.push_str(")$");
    out
}

/// What comes after a `\`. The classes come out in brackets, which also work
/// inside others.
fn escape(chars: &mut Chars<'_>, out: &mut String) {
    let class = match chars.next() {
        // Name start and name character of XML.
        Some('i') => r"[_:\p{L}\p{Nl}]",
        Some('I') => r"[^_:\p{L}\p{Nl}]",
        Some('c') => r"[\-._:\p{L}\p{Nl}\p{Nd}\p{M}\x{B7}]",
        Some('C') => r"[^\-._:\p{L}\p{Nl}\p{Nd}\p{M}\x{B7}]",
        // Unlike in other notations, `_` is punctuation, and `+` is not.
        Some('w') => r"[^\p{P}\p{Z}\p{C}]",
        Some('W') => r"[\p{P}\p{Z}\p{C}]",
        Some('s') => r"[ \t\n\r]",
        Some('S') => r"[^ \t\n\r]",
        // `\p{Lu}`: up to the end of the name.
        Some(c @ ('p' | 'P')) => {
            out.extend(['\\', c]);
            while let Some(c) = chars.next_if(|c| *c != '}') {
                out.push(c);
            }
            return out.extend(chars.next());
        }
        Some(c) => return out.extend(['\\', c]),
        None => r"\\",
    };
    out.push_str(class);
}

/// A class, after its `[`. `[a-z-[aeiou]]` takes the second one away from the
/// first, and can go on: `[a-z-[a-m-[c]]]`.
fn brackets(chars: &mut Chars<'_>, out: &mut String) {
    let mut open = 0;
    loop {
        let mut own = String::from("[");
        let takes_away = class_items(chars, &mut own);
        if !takes_away {
            out.push_str(&own);
            break;
        }
        // In brackets of its own: a `^` applies before taking away.
        out.push('[');
        out.push_str(&own);
        out.push_str("--");
        open += 1;
    }
    for _ in 0..open {
        out.extend(chars.next_if_eq(&']'));
    }
}

/// The items of a class and its `]`. `true`: a `-[` comes instead of the end.
/// A class without an end stays without one, and `regex` refuses it.
fn class_items(chars: &mut Chars<'_>, out: &mut String) -> bool {
    out.extend(chars.next_if_eq(&'^'));
    // Whether the last item can start a range.
    let mut single = false;
    while let Some(c) = chars.next() {
        match (c, chars.peek()) {
            (']', _) => {
                out.push(']');
                return false;
            }
            ('-', Some('[')) => {
                chars.next();
                out.push(']');
                return true;
            }
            ('-', Some(end)) if single && *end != ']' => {
                out.push('-');
                match chars.next() {
                    Some('\\') => escape(chars, out),
                    Some(end) => out.push_str(&regex::escape(end.encode_utf8(&mut [0; 4]))),
                    None => {}
                }
                single = false;
            }
            ('\\', next) => {
                single = next.is_some_and(|n| "nrt".contains(*n) || n.is_ascii_punctuation());
                escape(chars, out);
            }
            _ => {
                out.push_str(&regex::escape(c.encode_utf8(&mut [0; 4])));
                single = true;
            }
        }
    }
    false
}

#[cfg(test)]
#[path = "value_tests.rs"]
mod tests;
