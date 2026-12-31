//! The issue ("topic" in BCF) and what it carries.

use serde::{Deserialize, Serialize};

use crate::viewpoint::{Point, Viewpoint};

/// An issue. Dates in ISO 8601; empty text fields = not provided.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Topic {
    pub guid: String,
    /// Number assigned by a server: read-only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server_id: Option<String>,
    #[serde(default)]
    pub topic_type: String,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub title: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub priority: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub labels: Vec<String>,
    #[serde(default)]
    pub created: String,
    #[serde(default)]
    pub author: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub modified: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub modified_author: String,
    /// Due date, with the time zone of whoever wrote it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub due: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub assigned_to: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub stage: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reference_links: Vec<String>,
    /// GUIDs of related issues.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub related: Vec<String>,
    /// Models the issue refers to.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<FileRef>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub documents: Vec<Document>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snippet: Option<Snippet>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub comments: Vec<Comment>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub viewpoints: Vec<Viewpoint>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Comment {
    pub guid: String,
    pub date: String,
    pub author: String,
    #[serde(default)]
    pub text: String,
    /// GUID of the view the comment refers to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub viewpoint: Option<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub modified: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub modified_author: String,
}

/// Model listed in the issue header.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct FileRef {
    #[serde(default)]
    pub filename: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub date: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub reference: String,
    /// GlobalId of the `IfcProject`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub ifc_project: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub ifc_spatial: String,
}

/// Document attached or referenced by address.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Document {
    pub guid: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    /// Address, if the document is outside the BCF.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub url: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub filename: String,
    /// Content (base64), if it is inside the BCF.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<String>,
}

/// Attached piece of data (e.g. an IFC with provisions for voids).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Snippet {
    pub kind: String,
    /// File name in the BCF, or address (without `data`).
    pub reference: String,
    #[serde(default)]
    pub schema: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<String>,
}

/// Image placed in the view space.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Bitmap {
    pub filename: String,
    /// Content (base64).
    pub data: String,
    pub location: Point,
    pub normal: Point,
    pub up: Point,
    pub height: f64,
}

/// The status says the issue asks nothing more of anyone.
pub fn is_closed(status: &str) -> bool {
    matches!(
        status.to_lowercase().as_str(),
        "closed" | "resolved" | "done" | "fechado" | "fechada" | "resolvido" | "resolvida"
    )
}

/// Fields that people edit (what can conflict).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Fields {
    pub title: String,
    pub topic_type: String,
    pub status: String,
    pub priority: String,
    pub assigned_to: String,
    pub due: String,
    pub labels: Vec<String>,
    pub stage: String,
    pub description: String,
}

impl Topic {
    pub fn fields(&self) -> Fields {
        Fields {
            title: self.title.clone(),
            topic_type: self.topic_type.clone(),
            status: self.status.clone(),
            priority: self.priority.clone(),
            assigned_to: self.assigned_to.clone(),
            due: self.due.clone(),
            labels: self.labels.clone(),
            stage: self.stage.clone(),
            description: self.description.clone(),
        }
    }

    pub fn set_fields(&mut self, f: Fields) {
        self.title = f.title;
        self.topic_type = f.topic_type;
        self.status = f.status;
        self.priority = f.priority;
        self.assigned_to = f.assigned_to;
        self.due = f.due;
        self.labels = f.labels;
        self.stage = f.stage;
        self.description = f.description;
    }

    /// Date of the last change (the creation date, if it never changed).
    pub fn last_change(&self) -> &str {
        if self.modified.is_empty() {
            &self.created
        } else {
            &self.modified
        }
    }
}
