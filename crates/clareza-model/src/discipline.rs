//! Project disciplines.

use std::path::Path;

use clareza_i18n::t;
use serde::{Deserialize, Serialize};

/// Discipline of a model (guessed from the file name; the user can change it).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Discipline {
    Architecture,
    Structure,
    Plumbing,
    Mechanical,
    Electrical,
    FireProtection,
    Other,
}

impl Discipline {
    pub const ALL: [Discipline; 7] = [
        Discipline::Architecture,
        Discipline::Structure,
        Discipline::Plumbing,
        Discipline::Mechanical,
        Discipline::Electrical,
        Discipline::FireProtection,
        Discipline::Other,
    ];

    /// Neutral name, the same in all languages and in saved files.
    pub fn key(self) -> &'static str {
        match self {
            Discipline::Architecture => "architecture",
            Discipline::Structure => "structure",
            Discipline::Plumbing => "plumbing",
            Discipline::Mechanical => "mechanical",
            Discipline::Electrical => "electrical",
            Discipline::FireProtection => "fire_protection",
            Discipline::Other => "other",
        }
    }

    /// The one for a name written by someone: the neutral one or the one shown
    /// on screen.
    pub fn named(name: &str) -> Option<Self> {
        let name = name.trim().to_lowercase();
        (Self::ALL.into_iter()).find(|d| name == d.key() || name == d.label().to_lowercase())
    }

    pub fn label(self) -> &'static str {
        match self {
            Discipline::Architecture => t!("discipline-architecture"),
            Discipline::Structure => t!("discipline-structure"),
            Discipline::Plumbing => t!("discipline-plumbing"),
            Discipline::Mechanical => t!("discipline-mechanical"),
            Discipline::Electrical => t!("discipline-electrical"),
            Discipline::FireProtection => t!("discipline-fire"),
            Discipline::Other => t!("discipline-other"),
        }
    }

    /// Discipline color, in the spirit of the usual coordination conventions.
    pub fn color(self) -> [u8; 4] {
        match self {
            Discipline::Architecture => [196, 190, 178, 255],
            // Terracotta: stands apart well from architecture (light beige) in
            // 3D.
            Discipline::Structure => [196, 128, 84, 255],
            Discipline::Plumbing => [52, 130, 220, 255],
            Discipline::Mechanical => [60, 170, 90, 255],
            Discipline::Electrical => [235, 190, 40, 255],
            Discipline::FireProtection => [215, 50, 45, 255],
            Discipline::Other => [170, 110, 200, 255],
        }
    }

    /// Guesses from the file naming convention (pt-BR and English).
    pub fn guess(path: &Path) -> Self {
        let name = path
            .file_stem()
            .map(|n| n.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        let words: Vec<&str> = name
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty())
            .collect();
        // Short keys only count as a whole word ("ar", "str"); long ones, as
        // the start of a word ("struct" → "structural").
        let has = |keys: &[&str]| {
            keys.iter().any(|k| {
                words.iter().any(|w| {
                    if k.chars().count() < 4 {
                        w == k
                    } else {
                        w.starts_with(k)
                    }
                })
            })
        };
        if has(&["incend", "incênd", "fire", "sprink", "ppci", "hidrante"]) {
            Discipline::FireProtection
        } else if has(&["estr", "str", "stru", "struct", "fund", "found", "est"]) {
            Discipline::Structure
        } else if has(&[
            "hid", "hidr", "plumb", "sanit", "esgot", "agua", "água", "pluv", "drain", "san",
        ]) {
            Discipline::Plumbing
        } else if has(&["hvac", "mec", "mech", "clim", "ventil", "duct", "ar"]) {
            Discipline::Mechanical
        } else if has(&[
            "ele", "elé", "elet", "elét", "elec", "light", "ilum", "spda",
        ]) {
            Discipline::Electrical
        } else if has(&["arq", "arqu", "arch", "arc", "interior"]) {
            Discipline::Architecture
        } else {
            Discipline::Other
        }
    }
}

#[cfg(test)]
#[path = "discipline_tests.rs"]
mod tests;
