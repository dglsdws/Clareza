//! Naming patterns, in a notation that doesn't require regular expressions:
//! `*-[ARC|STR]-###_R<##>`.

use clareza_i18n::t;
use std::cmp::Ordering;

/// Symbols of a pattern: more than any file name has.
const MAX_SYMBOLS: usize = 500;
/// Characters of a name compared with a pattern.
const MAX_NAME: usize = 2000;

/// Pattern symbols, for the help text.
pub fn legend() -> [(&'static str, &'static str); 9] {
    [
        ("#", t!("pattern-digit")),
        ("@", t!("pattern-letter")),
        ("?", t!("pattern-any-character")),
        ("*", t!("pattern-any-text")),
        ("#+  @+", t!("pattern-several")),
        (t!("pattern-options-example"), t!("pattern-options")),
        ("<##>", t!("pattern-revision")),
        ("\\", t!("pattern-escape")),
        (t!("pattern-other"), t!("pattern-other-tip")),
    ]
}

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Literal(char),
    Digit,
    Letter,
    Any,
    Digits,
    Letters,
    Text,
    OneOf(Vec<String>),
    RevisionStart,
    RevisionEnd,
}

impl Token {
    fn describe(&self) -> String {
        match self {
            Token::Literal(' ') => t!("pattern-want-space").into(),
            Token::Literal(c) => format!("\"{c}\""),
            Token::Digit | Token::Digits => t!("pattern-digit").into(),
            Token::Letter | Token::Letters => t!("pattern-letter").into(),
            Token::Any | Token::Text => t!("pattern-want-text").into(),
            Token::OneOf(all) => match all.split_last() {
                Some((last, rest)) if !rest.is_empty() => {
                    format!("{} {} {last}", rest.join(", "), t!("or-word"))
                }
                _ => all.concat(),
            },
            Token::RevisionStart | Token::RevisionEnd => t!("pattern-want-revision").into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Pattern(Vec<Token>);

/// Name that follows the pattern.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Match {
    pub revision: Option<Revision>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Revision {
    /// "02", "B", "P01".
    pub text: String,
    /// The name without it, the same across all revisions of the same file.
    pub document: String,
}

impl Revision {
    /// Order between two revisions; `None` if they are from different series
    /// (P01 and C01), where the name doesn't say which is newer.
    pub fn compare(&self, other: &Self) -> Option<Ordering> {
        let split = |s: &str| {
            let at = s.trim_end_matches(|c: char| c.is_ascii_digit()).len();
            let number: Option<u64> = s[at..].parse().ok();
            (s[..at].to_lowercase(), number)
        };
        match (split(&self.text), split(&other.text)) {
            ((a, Some(m)), (b, Some(n))) if a == b => Some(m.cmp(&n)),
            // After Z comes AA.
            ((a, None), (b, None)) => {
                Some((a.chars().count(), a).cmp(&(b.chars().count(), b.clone())))
            }
            _ => None,
        }
    }
}

impl Pattern {
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut out = Vec::new();
        let mut chars = text.trim().chars().peekable();
        let (mut open, mut done) = (None, false);
        while let Some(c) = chars.next() {
            let token = match c {
                '#' if chars.next_if_eq(&'+').is_some() => Token::Digits,
                '#' => Token::Digit,
                '@' if chars.next_if_eq(&'+').is_some() => Token::Letters,
                '@' => Token::Letter,
                '?' => Token::Any,
                '*' => Token::Text,
                '\\' => Token::Literal(chars.next().ok_or(t!("pattern-symbol"))?),
                '[' => {
                    let mut options = vec![String::new()];
                    loop {
                        match chars.next().ok_or(t!("pattern-open-bracket"))? {
                            ']' => break,
                            '|' => options.push(String::new()),
                            '\\' => options
                                .last_mut()
                                .unwrap()
                                .push(chars.next().ok_or(t!("pattern-open-bracket"))?),
                            c => options.last_mut().unwrap().push(c),
                        }
                    }
                    for o in &mut options {
                        *o = o.trim().to_owned();
                    }
                    if options.iter().any(String::is_empty) {
                        return Err(t!("pattern-empty-option").into());
                    }
                    Token::OneOf(options)
                }
                ']' => return Err(t!("pattern-no-bracket").into()),
                '<' if open.is_some() || done => {
                    return Err(t!("pattern-one-revision").into());
                }
                '<' => {
                    open = Some(out.len());
                    Token::RevisionStart
                }
                '>' => {
                    let start = open.take().ok_or(t!("pattern-no-angle"))?;
                    if out.len() == start + 1 {
                        return Err(t!("pattern-no-revision").into());
                    }
                    done = true;
                    Token::RevisionEnd
                }
                c => Token::Literal(c),
            };
            out.push(token);
            if out.len() > MAX_SYMBOLS {
                return Err(t!("pattern-too-long", max = MAX_SYMBOLS));
            }
        }
        if open.is_some() {
            return Err(t!("pattern-open-angle").into());
        }
        if out.is_empty() {
            return Err(t!("pattern-blank").into());
        }
        Ok(Self(out))
    }

    /// Initial pattern from an existing name: the digits may vary and the
    /// revision at the end ("_R01", "-Rev02") is marked.
    pub fn from_name(name: &str) -> String {
        let chars: Vec<char> = name.trim().chars().collect();
        let digits = chars
            .iter()
            .rev()
            .take_while(|c| c.is_ascii_digit())
            .count();
        let start = chars.len() - digits;
        let head: String = chars[..start].iter().collect::<String>().to_lowercase();
        let marked = digits > 0
            && ["r", "rev", "rev.", "revisao", "revisão"].iter().any(|r| {
                head.strip_suffix(r)
                    .is_some_and(|h| h.chars().last().is_some_and(|c| !c.is_alphanumeric()))
            });
        let mut out = String::new();
        for (i, c) in chars.iter().enumerate() {
            if marked && i == start {
                out.push('<');
            }
            match c {
                '0'..='9' => out.push('#'),
                '#' | '@' | '?' | '*' | '[' | ']' | '<' | '>' | '\\' => out.extend(['\\', *c]),
                // After # or @, the + repeats it.
                '+' if out.ends_with('#') => out.push_str("\\+"),
                c => out.push(*c),
            }
        }
        if marked {
            out.push('>');
        }
        out
    }

    /// A name that follows the pattern.
    pub fn example(&self) -> String {
        let mut out = String::new();
        let mut letters = ('A'..='Z').cycle();
        for (i, t) in self.0.iter().enumerate() {
            match t {
                Token::Literal(c) => out.push(*c),
                // 001: only the last one in the sequence is 1.
                Token::Digit => match self.0.get(i + 1) {
                    Some(Token::Digit | Token::Digits) => out.push('0'),
                    _ => out.push('1'),
                },
                Token::Digits => out.push_str("12"),
                Token::Letter => out.extend(letters.next()),
                Token::Letters => out.push_str("Abc"),
                Token::Any => out.push('x'),
                Token::Text => out.push_str(t!("pattern-sample")),
                Token::OneOf(all) => out.push_str(&all[0]),
                Token::RevisionStart | Token::RevisionEnd => {}
            }
        }
        out
    }

    pub fn marks_revision(&self) -> bool {
        self.0.contains(&Token::RevisionStart)
    }

    #[cfg(test)]
    fn is_match(&self, name: &str) -> bool {
        self.check(name).is_ok()
    }

    /// `Err`: where the name stops following the pattern.
    pub fn check(&self, name: &str) -> Result<Match, String> {
        let name: Vec<char> = name.trim().chars().collect();
        if name.len() > MAX_NAME {
            return Err(t!("pattern-err-name-too-long", max = MAX_NAME));
        }
        let mut run = Run::new(&self.0, &name, false);
        if run.go(0, 0) {
            let [a, b] = run.revision;
            let revision = self.marks_revision().then(|| Revision {
                text: name[a..b].iter().collect(),
                document: name[..a].iter().chain(&name[b..]).collect(),
            });
            return Ok(Match { revision });
        }
        // Again with the short *: the error shows up at the first possible
        // place.
        let mut run = Run::new(&self.0, &name, true);
        run.go(0, 0);
        let (index, at) = run.stuck;
        let rest: String = name[at..].iter().collect();
        let Some(token) = self.0.get(index) else {
            return Err(t!("pattern-err-left", rest = rest));
        };
        let want = token.describe();
        let marker = |t: &&Token| !matches!(t, Token::RevisionStart | Token::RevisionEnd);
        if self.0[..index].iter().rev().find(marker) == Some(&Token::Text)
            && !matches!(token, Token::OneOf(_))
        {
            // The * accepts any text: what comes after it is nowhere to be
            // found.
            let text: String = name[at - 1..].iter().collect();
            return Err(t!("pattern-err-missing", text = text, want = want));
        }
        if rest.is_empty() {
            return Err(t!("pattern-err-short", want = want));
        }
        let starts = |o: &str| rest.to_lowercase().starts_with(&o.to_lowercase());
        let case = match token {
            Token::Literal(c) => starts(&c.to_string()),
            Token::OneOf(all) => all.iter().any(|o| starts(o)),
            _ => false,
        };
        let want = match case {
            true => t!("pattern-err-case", want = want),
            false => want,
        };
        if at == 0 {
            // The whole name already appears next to the message.
            return Err(t!("pattern-err-start", want = want));
        }
        Err(t!("pattern-err-at", rest = rest, want = want))
    }
}

struct Run<'a> {
    tokens: &'a [Token],
    name: &'a [char],
    /// (symbol, position) pairs already tried.
    seen: Vec<bool>,
    /// The farthest point reached in the pattern, and where in the name.
    stuck: (usize, usize),
    revision: [usize; 2],
    /// The * starts with the shortest text.
    short: bool,
}

impl<'a> Run<'a> {
    fn new(tokens: &'a [Token], name: &'a [char], short: bool) -> Self {
        Self {
            tokens,
            name,
            seen: vec![false; (tokens.len() + 1) * (name.len() + 1)],
            stuck: (0, 0),
            revision: [0; 2],
            short,
        }
    }

    fn go(&mut self, token: usize, at: usize) -> bool {
        let slot = token * (self.name.len() + 1) + at;
        if std::mem::replace(&mut self.seen[slot], true) {
            return false;
        }
        if token > self.stuck.0 {
            self.stuck = (token, at);
        }
        let rest = &self.name[at..];
        let Some(t) = self.tokens.get(token) else {
            return rest.is_empty();
        };
        let first = |ok: fn(&char) -> bool| usize::from(rest.first().is_some_and(ok));
        let many = |ok: fn(&char) -> bool| rest.iter().take_while(|c| ok(c)).count();
        let digit = |c: &char| c.is_ascii_digit();
        let letter = |c: &char| c.is_alphabetic();
        let longest = match t {
            Token::Literal(c) => usize::from(rest.first() == Some(c)),
            Token::Digit => first(digit),
            Token::Letter => first(letter),
            Token::Any => first(|_| true),
            Token::Digits => many(digit),
            Token::Letters => many(letter),
            Token::Text => rest.len(),
            Token::OneOf(all) => {
                let fits: Vec<usize> = all
                    .iter()
                    .filter(|o| {
                        let mut it = rest.iter();
                        o.chars().all(|c| it.next() == Some(&c))
                    })
                    .map(|o| o.chars().count())
                    .collect();
                return fits.into_iter().any(|n| self.go(token + 1, at + n));
            }
            Token::RevisionStart | Token::RevisionEnd => {
                let i = usize::from(*t == Token::RevisionEnd);
                let ok = self.go(token + 1, at);
                if ok {
                    self.revision[i] = at;
                }
                return ok;
            }
        };
        if self.short && *t == Token::Text {
            return (1..=longest).any(|n| self.go(token + 1, at + n));
        }
        (1..=longest).rev().any(|n| self.go(token + 1, at + n))
    }
}

/// File name without the `.ifc`.
pub fn stem(name: &str) -> &str {
    let lower = name.to_ascii_lowercase();
    [".ifczip", ".ifcxml", ".ifc"]
        .iter()
        .find(|e| lower.ends_with(*e))
        .map_or(name, |e| &name[..name.len() - e.len()])
}

/// The name without the revision, in lowercase, to recognize another revision
/// of the same file without a pattern that marks it: `ARQ-Torre_R01` and
/// `ARQ-Torre_R02`. A number alone doesn't count: "Bloco 01" and "Bloco 02" are
/// different files.
pub fn without_revision(stem: &str) -> String {
    split_revision(stem).0
}

/// The name without the revision, and the revision, if any.
fn split_revision(stem: &str) -> (String, Option<String>) {
    const MARKS: [&str; 6] = ["r", "rev", "revisao", "revisão", "v", "rv"];
    let lower = stem.to_lowercase();
    let parts: Vec<&str> = lower
        .split(['-', '_', '.', ' '])
        .filter(|p| !p.is_empty())
        .collect();
    let number = |s: &str| (1..=3).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit());
    let mut out: Vec<&str> = Vec::new();
    let mut revision = None;
    let mut i = 0;
    while i < parts.len() {
        let p = parts[i];
        if MARKS.contains(&p)
            && let Some(n) = parts.get(i + 1)
            && (number(n) || n.chars().count() == 1)
        {
            revision = Some(*n);
            i += 2;
            continue;
        }
        let marked = (MARKS.iter())
            .filter_map(|m| p.strip_prefix(m))
            .find(|n| number(n));
        match marked {
            Some(n) => revision = Some(n),
            None => out.push(p),
        }
        i += 1;
    }
    if out.is_empty() {
        (lower, None)
    } else {
        (out.join("-"), revision.map(str::to_owned))
    }
}

/// What one file is to another, by name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kin {
    Newer,
    Older,
    /// Of the same document, but the name doesn't say which is newer.
    Unordered,
}

/// Is `name` another revision of `of`? Patterns that mark the revision take
/// precedence over automatic recognition. It's a guess: the caller needs to
/// confirm it.
pub fn kinship(name: &str, of: &str, patterns: &[Pattern]) -> Option<Kin> {
    let (a, b) = (stem(name).trim(), stem(of).trim());
    if a.to_lowercase() == b.to_lowercase() {
        return None;
    }
    let order = |o: Option<Ordering>| match o {
        Some(Ordering::Greater) => Some(Kin::Newer),
        Some(Ordering::Less) => Some(Kin::Older),
        // The same revision written another way ("R1" and "R01").
        Some(Ordering::Equal) => None,
        None => Some(Kin::Unordered),
    };
    for p in patterns {
        let revision = |n: &str| p.check(n).ok().and_then(|m| m.revision);
        if let (Some(x), Some(y)) = (revision(a), revision(b)) {
            return match x.document == y.document {
                true => order(x.compare(&y)),
                false => None,
            };
        }
    }
    let ((da, ra), (db, rb)) = (split_revision(a), split_revision(b));
    if da != db {
        return None;
    }
    match (ra, rb) {
        (Some(x), Some(y)) => {
            let revision = |text| Revision {
                text,
                document: String::new(),
            };
            order(revision(x).compare(&revision(y)))
        }
        // "Torre - 1" and "Torre_1": only the punctuation changes.
        (None, None) => None,
        _ => Some(Kin::Unordered),
    }
}

/// The newest revision of `name` among `others`.
pub fn newest<'a>(
    name: &str,
    others: impl IntoIterator<Item = &'a str>,
    patterns: &[Pattern],
) -> Option<&'a str> {
    others
        .into_iter()
        .filter(|o| kinship(o, name, patterns) == Some(Kin::Newer))
        .reduce(|best, o| match kinship(o, best, patterns) {
            Some(Kin::Newer) => o,
            _ => best,
        })
}

#[cfg(test)]
#[path = "naming_tests.rs"]
mod tests;
