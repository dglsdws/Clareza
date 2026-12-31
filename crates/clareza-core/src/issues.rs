//! Project issues: the BCF issue plus what only matters here (where it came
//! from and how it was at the last file exchange), the Portuguese names of the
//! standard values, and the import.

use std::collections::{BTreeSet, HashMap};
use std::path::Path;

use crate::session::{date_format, today};
pub use clareza_bcf::is_closed;
use clareza_bcf::{
    Base, Difference, Fields, Topic, Version, Written, merge_topic, new_guid, now_iso, parse_date,
};
use clareza_clash::ClashKey;
use clareza_i18n::{id, t, text};
use jiff::civil::{Date, Time};
use jiff::tz::TimeZone;
use serde::{Deserialize, Serialize};

/// Status values written to the BCF (in English, which other programs
/// recognize) and the message with the on-screen name.
pub const STATUSES: [(&str, &str); 4] = [
    ("Open", id!("issue-status-open")),
    ("In Progress", id!("issue-status-progress")),
    ("Resolved", id!("issue-status-resolved")),
    ("Closed", id!("issue-status-closed")),
];

pub const PRIORITIES: [(&str, &str); 4] = [
    ("Low", id!("issue-priority-low")),
    ("Normal", id!("issue-priority-normal")),
    ("High", id!("issue-priority-high")),
    ("Critical", id!("issue-priority-critical")),
];

/// Suggested types (the messages). They are free labels in BCF: they go as they
/// appear on screen.
pub const TYPES: [&str; 6] = [
    TYPE_CLASH,
    TYPE_IDS,
    TYPE_INTEGRITY,
    TYPE_DUPLICATE,
    id!("issue-type-question"),
    TYPE_OTHER,
];
pub const TYPE_CLASH: &str = id!("clash-clash");
pub const TYPE_IDS: &str = id!("issue-type-missing");
pub const TYPE_INTEGRITY: &str = id!("integrity");
pub const TYPE_DUPLICATE: &str = id!("clash-duplicate");
pub const TYPE_OTHER: &str = id!("issue-type-pending");

/// A project issue.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Issue {
    #[serde(flatten)]
    pub topic: Topic,
    /// Result that gave rise to it (`None`: created by hand or imported).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<IssueSource>,
    /// How it was at the last export or import.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<Base>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum IssueSource {
    Clash { keys: Vec<ClashKey> },
    Ids { file: String, specification: String },
    Integrity { code: String },
    Rule { group: String, rule: String },
}

impl Issue {
    pub fn new(author: &str) -> Self {
        Self {
            topic: Topic {
                guid: new_guid(),
                topic_type: text(TYPE_OTHER).into(),
                status: "Open".into(),
                priority: "Normal".into(),
                created: now_iso(),
                author: author.to_owned(),
                ..Default::default()
            },
            ..Default::default()
        }
    }

    /// Records who changed the issue and when.
    pub fn touch(&mut self, author: &str) {
        self.topic.modified = now_iso();
        self.topic.modified_author = author.to_owned();
    }

    pub fn clash_keys(&self) -> &[ClashKey] {
        match &self.source {
            Some(IssueSource::Clash { keys }) => keys,
            _ => &[],
        }
    }

    /// A model was renamed: the origin and the views now use the new name.
    pub fn rename_model(&mut self, old: &str, new: &str) {
        if let Some(IssueSource::Clash { keys }) = &mut self.source {
            for k in keys {
                k.rename_model(old, new);
            }
        }
        for v in &mut self.topic.viewpoints {
            let c = &mut v.components;
            for c in c.selection.iter_mut().chain(&mut c.visibility.exceptions) {
                if c.originating_system.as_deref() == Some(old) {
                    c.originating_system = Some(new.to_owned());
                }
            }
            for f in &mut v.clareza.frames {
                if f.model == old {
                    f.model = new.to_owned();
                }
            }
        }
    }
}

fn label_of<'a>(table: &[(&'static str, &'static str)], value: &'a str) -> &'a str {
    table
        .iter()
        .find(|(v, _)| v.eq_ignore_ascii_case(value))
        .map_or(value, |(_, l)| text(l))
}

pub fn status_label(value: &str) -> &str {
    match value.to_ascii_lowercase().as_str() {
        "" => t!("issue-status-none"),
        // Names used by other programs.
        "active" => t!("issue-status-active"),
        "reopened" => t!("issue-status-reopened"),
        "inprogress" => t!("issue-status-progress"),
        _ => label_of(&STATUSES, value),
    }
}

pub fn priority_label(value: &str) -> &str {
    label_of(&PRIORITIES, value)
}

/// Due day. Midnight as written by the author is that very day, in any time
/// zone; any other hour is an instant, and the day in the local time zone
/// counts.
pub fn due_day(due: &str) -> Option<Date> {
    let d = parse_date(due)?;
    Some(if d.time() == Time::midnight() {
        d.date()
    } else {
        d.with_time_zone(TimeZone::system()).date()
    })
}

pub fn due_text(due: &str) -> String {
    due_day(due).map_or(String::new(), |d| d.strftime(date_format()).to_string())
}

/// The due date in the format dates are written in (without the year, it's this
/// one) or as `aaaa-mm-dd`, which is always valid → BCF due date.
pub fn parse_due(text: &str) -> Option<String> {
    parse_day(text, date_format()).map(due_on)
}

fn parse_day(text: &str, format: &str) -> Option<Date> {
    let text = text.trim();
    let year_is_ok = |d: &Date| (1900..=2200).contains(&d.year());
    // "25-12-26" also reads this way, as the year 25.
    if let Ok(day) = Date::strptime("%Y-%m-%d", text)
        && year_is_ok(&day)
    {
        return Some(day);
    }
    let text = text.replace(['-', '.'], "/");
    let parts: Vec<i16> =
        (text.split('/').map(|p| p.trim().parse().ok())).collect::<Option<_>>()?;
    let (first, second, year) = match parts[..] {
        [a, b] => (a, b, today().year()),
        [a, b, y] if y < 100 => (a, b, 2000 + y),
        [a, b, y] => (a, b, y),
        _ => return None,
    };
    // "5/8" is May or August depending on the country: the format decides.
    let (day, month) = match (format.find("%d"), format.find("%m")) {
        (Some(0), _) => (first, second),
        (_, Some(0)) => (second, first),
        _ => return None,
    };
    Date::new(year, month.try_into().ok()?, day.try_into().ok()?)
        .ok()
        .filter(year_is_ok)
}

/// Just the day, as `aaaa-mm-dd`: for programs, not for the screen.
pub fn due_iso(due: &str) -> String {
    due_day(due).map_or(String::new(), |d| d.to_string())
}

/// Due date on a given day: local midnight, with the time zone.
pub fn due_on(day: Date) -> String {
    due_in(day, TimeZone::system())
}

fn due_in(day: Date, zone: TimeZone) -> String {
    let midnight = day.to_datetime(Time::midnight());
    match zone.to_ambiguous_zoned_datetime(midnight).earlier() {
        Ok(d) if d.datetime() == midnight && d.offset().seconds() % 60 == 0 => {
            d.strftime("%Y-%m-%dT%H:%M:%S%:z").to_string()
        }
        // Daylight saving time skips midnight that day, or it is so long ago
        // that the time zone had seconds, which the format does not have.
        _ => midnight.strftime("%Y-%m-%dT%H:%M:%SZ").to_string(),
    }
}

/// Past its due date and still open.
pub fn is_late(t: &Topic, today: Date) -> bool {
    !is_closed(&t.status) && due_day(&t.due).is_some_and(|d| d < today)
}

/// Comma-separated labels, without repeats.
pub fn parse_labels(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for l in text.split([',', ';']).map(str::trim) {
        if !l.is_empty() && !out.iter().any(|x| x == l) {
            out.push(l.to_owned());
        }
    }
    out
}

/// Field changed both here and in the file, with what is needed to switch the
/// choice.
#[derive(Debug, Clone, PartialEq)]
pub struct Conflict {
    pub guid: String,
    pub title: String,
    pub diff: Difference,
    mine: Fields,
    theirs: Fields,
}

/// What an import did.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Imported {
    pub files: Vec<String>,
    pub added: usize,
    pub updated: usize,
    pub unchanged: usize,
    pub comments: usize,
    pub conflicts: Vec<Conflict>,
    pub warnings: Vec<String>,
}

/// Writes the `chosen` ones to a BCF.
pub fn write_bcf(
    path: &Path,
    list: &[Issue],
    chosen: &[usize],
    version: Version,
) -> Result<Written, String> {
    let mut file = std::io::Cursor::new(Vec::new());
    let topics = chosen.iter().map(|&k| &list[k].topic);
    let done = clareza_bcf::write(&mut file, topics, version).map_err(|e| e.to_string())?;
    clareza_step::write_atomic(path, file.get_ref()).map_err(|e| e.to_string())?;
    Ok(done)
}

/// Merges the issues from a file into the project's, by GUID.
pub fn import(list: &mut Vec<Issue>, topics: Vec<Topic>, out: &mut Imported) {
    for t in topics {
        let Some(issue) = list.iter_mut().find(|i| i.topic.guid == t.guid) else {
            out.added += 1;
            out.comments += t.comments.len();
            list.push(Issue {
                base: Some(Base::synced(&t)),
                topic: t,
                source: None,
            });
            continue;
        };
        let (mine, theirs) = (issue.topic.fields(), t.fields());
        let m = merge_topic(&mut issue.topic, &mut issue.base, &t);
        out.comments += m.new_comments;
        if m.changed() {
            out.updated += 1;
        } else {
            out.unchanged += 1;
        }
        for diff in m.conflicts {
            out.conflicts.push(Conflict {
                guid: t.guid.clone(),
                title: issue.topic.title.clone(),
                diff,
                mine: mine.clone(),
                theirs: theirs.clone(),
            });
        }
    }
}

/// Switches the choice of a conflict.
pub fn flip_conflict(list: &mut [Issue], c: &mut Conflict, author: &str) {
    if let Some(i) = list.iter_mut().find(|i| i.topic.guid == c.guid) {
        c.diff.flip(&mut i.topic, &c.mine, &c.theirs);
        i.touch(author);
    }
}

pub fn open_issues(list: &[Issue]) -> usize {
    (list.iter())
        .filter(|i| !is_closed(&i.topic.status))
        .count()
}

/// Issue of each clash (the open one, if there is more than one).
pub fn by_clash(list: &[Issue]) -> HashMap<&ClashKey, &str> {
    let mut out = HashMap::new();
    for open in [false, true] {
        for i in list {
            if is_closed(&i.topic.status) != open {
                out.extend(i.clash_keys().iter().map(|k| (k, i.topic.guid.as_str())));
            }
        }
    }
    out
}

/// Assignees and authors already used, for suggestions.
pub fn people(list: &[Issue], me: &str) -> Vec<String> {
    let mut out: BTreeSet<&str> = BTreeSet::new();
    for i in list {
        out.insert(&i.topic.assigned_to);
        out.insert(&i.topic.author);
        out.extend(i.topic.comments.iter().map(|c| c.author.as_str()));
    }
    out.insert(me.trim());
    out.into_iter()
        .filter(|p| !p.is_empty())
        .map(str::to_owned)
        .collect()
}

pub fn matches_text(t: &Topic, q: &str) -> bool {
    let has = |s: &str| s.to_lowercase().contains(q);
    has(&t.title)
        || has(&t.description)
        || has(&t.assigned_to)
        || has(&t.topic_type)
        || t.server_id.as_deref().is_some_and(has)
        || t.labels.iter().any(|l| has(l))
        || t.comments.iter().any(|c| has(&c.text))
}

/// Suggested types and those that came from other programs.
pub fn types(list: &[Issue]) -> Vec<String> {
    let mut out: Vec<String> = TYPES.iter().map(|t| text(t).to_owned()).collect();
    for i in list {
        let t = &i.topic.topic_type;
        if !t.is_empty() && !out.contains(t) {
            out.push(t.clone());
        }
    }
    out
}

#[cfg(test)]
#[path = "issues_tests.rs"]
mod tests;
