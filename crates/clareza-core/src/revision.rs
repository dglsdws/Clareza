//! The changes between two revisions, by kind and as a sheet.

use clareza_diff::{Change, Diff, PropDiff, shown as named};
use clareza_i18n::t;
use clareza_model::{display, number};

use crate::table::{Cell, Sheet};
use crate::undo::Ignored;

/// Kind of change, from most to least important when choosing the color.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    Added,
    Removed,
    Reshaped,
    Moved,
    Info,
}

impl Kind {
    pub const ALL: [Self; 5] = [
        Self::Added,
        Self::Removed,
        Self::Reshaped,
        Self::Moved,
        Self::Info,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Added => t!("compare-added"),
            Self::Removed => t!("compare-removed"),
            Self::Reshaped => t!("compare-reshaped"),
            Self::Moved => t!("compare-moved"),
            Self::Info => t!("compare-info"),
        }
    }

    pub fn short(self) -> &'static str {
        match self {
            Self::Reshaped => t!("compare-shape"),
            Self::Info => t!("compare-information"),
            _ => self.label(),
        }
    }

    pub fn color(self) -> [u8; 4] {
        match self {
            Self::Added => [52, 168, 83, 255],
            Self::Removed => [222, 62, 56, 255],
            // Far from the selection orange.
            Self::Reshaped => [236, 200, 40, 255],
            Self::Moved => [50, 130, 230, 255],
            Self::Info => [160, 100, 215, 255],
        }
    }
}

pub fn is_ignored(ignored: &Ignored, p: &PropDiff) -> bool {
    ignored
        .iter()
        .any(|(set, name)| *set == p.set && (name.is_empty() || *name == p.name))
}

/// Kinds of change of an element, in priority order.
pub fn kinds(c: &Change, ignored: &Ignored) -> Vec<Kind> {
    if c.is_added() {
        return vec![Kind::Added];
    }
    if c.is_removed() {
        return vec![Kind::Removed];
    }
    let mut out = Vec::new();
    if c.reshape.is_some() {
        out.push(Kind::Reshaped);
    }
    if c.motion.is_some() {
        out.push(Kind::Moved);
    }
    if c.has_prop_change(|p| is_ignored(ignored, p)) {
        out.push(Kind::Info);
    }
    out
}

pub fn counted<'a>(c: &'a Change, ignored: &'a Ignored) -> impl Iterator<Item = &'a PropDiff> {
    c.props.iter().filter(|p| !is_ignored(ignored, p))
}

/// One row per geometry change and one per changed piece of information.
pub fn changes_sheet(d: &Diff, listed: &[usize], ignored: &Ignored) -> Sheet {
    let headers: [&str; 17] = [
        t!("compare-change"),
        t!("class"),
        t!("name"),
        "GlobalId",
        t!("storey"),
        t!("compare-col-shift"),
        "ΔX [m]",
        "ΔY [m]",
        "ΔZ [m]",
        t!("compare-col-rotation"),
        t!("compare-col-volume-old"),
        t!("compare-col-volume-new"),
        t!("compare-col-volume-diff"),
        t!("compare-col-set"),
        t!("compare-information"),
        t!("compare-col-old"),
        t!("compare-col-new"),
    ];
    let round = |v: f64| Cell::Number((v * 1e4).round() / 1e4);
    let mut rows = Vec::new();
    for &i in listed {
        let c = &d.changes[i];
        let base = |k: Kind| -> Vec<Cell> {
            let mut r: Vec<Cell> = [k.label(), &c.class, &c.name, &c.guid, &c.container]
                .map(|t| Cell::Text(t.to_owned()))
                .into();
            r.resize(headers.len(), Cell::Text(String::new()));
            r
        };
        for k in kinds(c, ignored) {
            let mut row = base(k);
            match k {
                Kind::Added | Kind::Removed => rows.push(row),
                Kind::Moved => {
                    if let Some(m) = c.motion {
                        let [x, y, z] = m.offset;
                        for (at, v) in [m.distance(), x, y, z, m.angle_deg].into_iter().enumerate()
                        {
                            row[5 + at] = round(v);
                        }
                    }
                    rows.push(row);
                }
                Kind::Reshaped => {
                    if let Some(r) = c.reshape {
                        row[10] = round(r.old_volume);
                        row[11] = round(r.new_volume);
                        row[12] = round(r.new_volume - r.old_volume);
                    }
                    rows.push(row);
                }
                Kind::Info => {
                    for p in counted(c, ignored) {
                        let mut row = row.clone();
                        let text = |t: &str| Cell::Text(t.to_owned());
                        row[13] = text(named(&p.set));
                        row[14] = text(named(&p.name));
                        let (old, new) = p.sides();
                        row[15] = text(old.as_deref().unwrap_or(""));
                        row[16] = text(new.as_deref().unwrap_or(""));
                        rows.push(row);
                    }
                }
            }
        }
    }
    Sheet {
        headers: headers.map(str::to_owned).into(),
        rows,
    }
}

pub fn title_of(c: &Change) -> String {
    if c.name.is_empty() {
        format!("{} {}", c.class, c.guid)
    } else {
        c.name.clone()
    }
}

pub fn motion_text(m: clareza_diff::Motion) -> String {
    let d = m.distance();
    match (d >= 0.0005, m.angle_deg >= 0.005) {
        (true, true) => format!("{} · {}°", display::metres(d), number(m.angle_deg, 2)),
        (false, true) => t!("compare-rotation", angle = number(m.angle_deg, 2)),
        _ => display::metres(d),
    }
}

pub fn percent(old: f64, new: f64) -> Option<String> {
    let p = (new - old) / old * 100.0;
    (old > 1e-9 && p.abs() >= 0.05).then(|| {
        let sign = if p > 0.0 { "+" } else { "" };
        format!("{sign}{}%", number(p, 1))
    })
}

/// Short summary for the list.
pub fn summary(c: &Change, kinds: &[Kind], ignored: &Ignored) -> String {
    let mut out = Vec::new();
    if let Some(r) = c.reshape {
        out.extend(percent(r.old_volume, r.new_volume));
    }
    out.extend(c.motion.map(motion_text));
    if kinds.contains(&Kind::Info) {
        let mut props = counted(c, ignored);
        out.push(match (props.next(), props.count()) {
            (Some(p), 0) => named(&p.name).to_owned(),
            (_, n) => t!("compare-n-info", n = n + 1),
        });
    }
    out.join(" · ")
}

#[cfg(test)]
#[path = "revision_tests.rs"]
mod tests;
