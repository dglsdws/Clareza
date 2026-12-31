//! Whether a file is still the one that was read, so that what another window
//! or program saved in it is not lost.

use std::path::Path;
use std::time::SystemTime;

/// The version of a file on the disk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stamp {
    size: u64,
    modified: SystemTime,
}

impl Stamp {
    /// Taken before reading the file: what is saved meanwhile counts as another
    /// version.
    pub fn of(path: &Path) -> Option<Self> {
        let meta = std::fs::metadata(path).ok()?;
        Some(Self {
            size: meta.len(),
            modified: meta.modified().ok()?,
        })
    }

    /// The file has something that whoever took this stamp did not see. One
    /// that is gone has nothing to lose.
    pub fn is_old(was: Option<Self>, path: &Path) -> bool {
        let now = Self::of(path);
        was.is_some() && now.is_some() && was != now
    }
}
