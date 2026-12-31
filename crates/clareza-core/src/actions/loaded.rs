//! Closing, reading again and comparing the files that are open.

use std::path::Path;

use clareza_i18n::t;

use super::query::single_model;
use crate::project::file_name;
use crate::scene::{ModelId, Scene};

#[derive(Debug, Clone, PartialEq)]
pub enum Loaded {
    /// By name. What was not saved is not thrown away: it has to be saved
    /// first.
    Close {
        models: Vec<String>,
        ids: Vec<String>,
    },
    /// Reads the files from the disk again. Empty: all of them.
    Reload(Vec<String>),
    Compare(Pairing),
}

/// The two revisions that are compared.
#[derive(Debug, Clone, PartialEq)]
pub enum Pairing {
    /// Two open models, by name.
    Start {
        old: String,
        new: String,
    },
    /// The previous one becomes the new one.
    Swap,
    End,
}

/// The models with these names, without repeats, in the order of the scene.
pub(crate) fn named_models(scene: &Scene, names: &[String]) -> Result<Vec<ModelId>, String> {
    let mut out = Vec::new();
    for n in names {
        out.push(single_model(scene, Some(n))?.id);
    }
    let all = scene.models.iter().map(|m| m.id);
    Ok(all.filter(|id| out.contains(id)).collect())
}

/// Among the asked `names`, the files that the session could not open, and the
/// other names.
pub(crate) fn split_lost(lost: &[String], names: Vec<String>) -> (Vec<String>, Vec<String>) {
    let named = |l: &str, n: &str| file_name(Path::new(l)).eq_ignore_ascii_case(n.trim());
    let (known, others): (Vec<_>, Vec<_>) =
        (names.into_iter()).partition(|n| lost.iter().any(|l| named(l, n)));
    let is_known = |l: &&String| known.iter().any(|n| named(l, n));
    (lost.iter().filter(is_known).cloned().collect(), others)
}

/// The position of each of these IDS files.
pub(crate) fn named_ids(open: &[String], names: &[String]) -> Result<Vec<usize>, String> {
    let mut out = Vec::new();
    for n in names {
        let at = (open.iter().position(|o| o.eq_ignore_ascii_case(n.trim())))
            .ok_or_else(|| t!("act-no-ids", name = n, names = open.join(", ")))?;
        out.push(at);
    }
    out.sort_unstable();
    out.dedup();
    Ok(out)
}
