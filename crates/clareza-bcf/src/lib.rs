//! Issues in BCF (BIM Collaboration Format) 2.1 and 3.0.
//!
//! A `.bcf`/`.bcfzip` file is a zip with one folder per issue ("topic"):
//! `markup.bcf` (texts, status, comments), the views (`.bcfv`) and the images.
//! [`read`] returns the issues; [`write`] writes the requested version.
//! [`merge_topic`] merges another person's reply into the local issue.

use clareza_i18n::t;
mod merge;
mod read;
mod topic;
mod util;
mod viewpoint;
mod write;

pub use merge::{Base, DUE, Difference, Merged, PRIORITY, STATUS, merge_topic};
pub use read::{BcfFile, read};
pub use topic::{Bitmap, Comment, Document, Fields, FileRef, Snippet, Topic, is_closed};
pub use util::{base64_decode, base64_encode, is_ifc_guid, new_guid, now_iso, parse_date};
pub use viewpoint::{
    ClippingPlane, Coloring, Component, Components, Line, ModelFrame, OrthogonalCamera,
    PerspectiveCamera, Point, ViewExtras, ViewSetupHints, Viewpoint, Visibility,
};
pub use write::{Written, write};

/// Format version.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Version {
    /// The recommended one: some programs still do not read 3.0.
    V2_1,
    V3_0,
}

impl Version {
    pub fn id(self) -> &'static str {
        match self {
            Version::V2_1 => "2.1",
            Version::V3_0 => "3.0",
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum BcfError {
    #[error("{0}")]
    Io(#[from] std::io::Error),
    #[error("{}", t!("bcf-err-zip", e = .0))]
    Zip(#[from] zip::result::ZipError),
    #[error("{0}")]
    Invalid(String),
}
