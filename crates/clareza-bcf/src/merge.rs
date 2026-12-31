//! Merges the version of an issue that came from a file into the local version.
//!
//! Comments and views are combined by GUID. Fields (status, assignee, due
//! date…) are compared with what was last exchanged ([`Base`]), to know who
//! changed what. There is a conflict only when both sides changed the same
//! field; then the most recent one wins, and the difference is reported.

use clareza_i18n::id;
use serde::{Deserialize, Serialize};

use crate::topic::{Fields, Topic, is_closed};
use crate::util::parse_date;

/// How the issue was in the last file exchanges.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Base {
    /// Last version that left here (or the first one that arrived). It is the
    /// starting point of whoever replies.
    exported: Fields,
    /// Last values received: if they equal the local ones, nobody has touched
    /// them since.
    imported: Fields,
}

impl Base {
    /// Both sides are the same now (just exported or received).
    pub fn synced(topic: &Topic) -> Self {
        Self {
            exported: topic.fields(),
            imported: topic.fields(),
        }
    }
}

/// Field changed on both sides.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Difference {
    /// On screen, `clareza_i18n::text(field)`.
    pub field: &'static str,
    pub local: String,
    pub incoming: String,
    /// The value from the file was kept.
    pub took_incoming: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Merged {
    pub new_comments: usize,
    pub new_viewpoints: usize,
    /// Fields updated with the value from the file.
    pub updated: Vec<&'static str>,
    pub conflicts: Vec<Difference>,
    /// Other information added (documents, links, models).
    pub others: usize,
}

impl Merged {
    pub fn changed(&self) -> bool {
        self.new_comments + self.new_viewpoints + self.others > 0 || !self.updated.is_empty()
    }
}

// Fields are named after the message that holds their text.
pub const STATUS: &str = id!("issue-status");
pub const PRIORITY: &str = id!("issue-priority");
pub const DUE: &str = id!("issue-due");

/// Access to the fields by name, to treat them all the same way.
type Field = (
    &'static str,
    fn(&Fields) -> String,
    // Copies the field from the second to the first.
    fn(&mut Fields, &Fields),
);

const FIELDS: [Field; 9] = [
    (
        id!("issue-title"),
        |f| f.title.clone(),
        |a, b| a.title.clone_from(&b.title),
    ),
    (
        id!("type"),
        |f| f.topic_type.clone(),
        |a, b| a.topic_type.clone_from(&b.topic_type),
    ),
    (
        STATUS,
        |f| f.status.clone(),
        |a, b| a.status.clone_from(&b.status),
    ),
    (
        PRIORITY,
        |f| f.priority.clone(),
        |a, b| a.priority.clone_from(&b.priority),
    ),
    (
        id!("issue-assignee"),
        |f| f.assigned_to.clone(),
        |a, b| a.assigned_to.clone_from(&b.assigned_to),
    ),
    (DUE, |f| f.due.clone(), |a, b| a.due.clone_from(&b.due)),
    (
        id!("issue-labels"),
        |f| f.labels.join(", "),
        |a, b| a.labels.clone_from(&b.labels),
    ),
    (
        id!("issue-stage"),
        |f| f.stage.clone(),
        |a, b| a.stage.clone_from(&b.stage),
    ),
    (
        id!("description"),
        |f| f.description.clone(),
        |a, b| a.description.clone_from(&b.description),
    ),
];

impl Difference {
    /// Swaps the value that was kept for the other one (`local` and `incoming`
    /// are the fields before the merge).
    pub fn flip(&mut self, topic: &mut Topic, local: &Fields, incoming: &Fields) {
        self.took_incoming = !self.took_incoming;
        let from = if self.took_incoming { incoming } else { local };
        if let Some((_, _, copy)) = FIELDS.iter().find(|(n, ..)| *n == self.field) {
            let mut now = topic.fields();
            copy(&mut now, from);
            topic.set_fields(now);
        }
    }
}

/// Same value, even if written differently (date time zone, line breaks and
/// leading or trailing spaces).
fn same(field: &str, a: &str, b: &str) -> bool {
    if a == b {
        return true;
    }
    if field == DUE {
        return matches!((parse_date(a), parse_date(b)), (Some(x), Some(y)) if x == y);
    }
    let lines = |s: &str| s.trim().replace("\r\n", "\n");
    lines(a) == lines(b)
}

/// The reply says nothing new. Some programs (BIMcollab) only know "Active" and
/// replace the status of every open issue with it, even when nobody touched it.
fn repeats(field: &str, reply: &str, known: &str) -> bool {
    let vague = field == STATUS && reply.trim().eq_ignore_ascii_case("Active");
    same(field, reply, known) || vague && !is_closed(known)
}

/// Merges `incoming` into `local` and updates the base. Without a base (an
/// issue that never left here), every difference counts as a change on both
/// sides.
pub fn merge_topic(local: &mut Topic, base: &mut Option<Base>, incoming: &Topic) -> Merged {
    let mut out = Merged::default();
    let when = |t: &Topic| parse_date(t.last_change());
    let newer = when(incoming) > when(local);
    let theirs = incoming.fields();
    let mut now = local.fields();
    let mut seen = base.clone().unwrap_or_else(|| Base {
        exported: now.clone(),
        imported: now.clone(),
    });
    for (field, get, copy) in FIELDS {
        let (l, i) = (get(&now), get(&theirs));
        if !repeats(field, &i, &l) {
            let (mine_changed, theirs_changed) = match base.as_ref() {
                Some(b) => (
                    !same(field, &l, &get(&b.exported)) && !same(field, &l, &get(&b.imported)),
                    !repeats(field, &i, &get(&b.exported)),
                ),
                None => (true, true),
            };
            let take = theirs_changed && (!mine_changed || newer);
            // The local value came from another reply and the file has the old
            // one: either its author did not see the change, or undid it. Only
            // the user knows.
            let undone = !theirs_changed && !mine_changed && newer;
            if take {
                copy(&mut now, &theirs);
                out.updated.push(field);
            }
            if (mine_changed && theirs_changed) || undone {
                out.conflicts.push(Difference {
                    field,
                    local: l,
                    incoming: i,
                    took_incoming: take,
                });
            }
            if !take {
                continue;
            }
        }
        copy(&mut seen.imported, &theirs);
    }
    local.set_fields(now);
    *base = Some(seen);

    if newer {
        local.modified = incoming.last_change().to_owned();
        local.modified_author = if incoming.modified_author.is_empty() {
            incoming.author.clone()
        } else {
            incoming.modified_author.clone()
        };
    }
    if incoming.server_id.is_some() {
        local.server_id = incoming.server_id.clone();
    }

    for c in &incoming.comments {
        match local.comments.iter_mut().find(|x| x.guid == c.guid) {
            None => {
                local.comments.push(c.clone());
                out.new_comments += 1;
            }
            // Comment corrected by its author.
            Some(x) if parse_date(&c.modified) > parse_date(&x.modified) => {
                *x = c.clone();
                out.new_comments += 1;
            }
            Some(_) => {}
        }
    }
    local.comments.sort_by_key(|c| parse_date(&c.date));

    for v in &incoming.viewpoints {
        // Views don't change once created: the local one has more information.
        match local.viewpoints.iter_mut().find(|x| x.guid == v.guid) {
            None => {
                local.viewpoints.push(v.clone());
                out.new_viewpoints += 1;
            }
            Some(x) if x.snapshot.is_none() => x.snapshot = v.snapshot.clone(),
            Some(_) => {}
        }
    }

    out.others = add_missing(
        &mut local.reference_links,
        &incoming.reference_links,
        |a, b| a == b,
    ) + add_missing(&mut local.related, &incoming.related, |a, b| a == b)
        + add_missing(&mut local.files, &incoming.files, |a, b| {
            a.filename == b.filename
        })
        + add_missing(&mut local.documents, &incoming.documents, |a, b| {
            a.guid == b.guid
        });
    if local.snippet.is_none() && incoming.snippet.is_some() {
        local.snippet = incoming.snippet.clone();
        out.others += 1;
    }
    out
}

/// Adds what is missing and returns how many were added.
fn add_missing<T: Clone>(to: &mut Vec<T>, from: &[T], equal: fn(&T, &T) -> bool) -> usize {
    let before = to.len();
    for x in from {
        if !to.iter().any(|y| equal(x, y)) {
            to.push(x.clone());
        }
    }
    to.len() - before
}
