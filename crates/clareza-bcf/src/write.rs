//! Writing of BCF 2.1 and 3.0, with elements in the order of the official
//! schemas.

use clareza_i18n::t;
use std::collections::{BTreeSet, HashSet};
use std::io::{Seek, Write};

use clareza_xml::Writer;
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

use crate::read::base_name;
use crate::topic::{Comment, Document, Topic};
use crate::util::{base64_decode, is_ifc_guid, new_guid, normalize_guid, now_iso};
use crate::viewpoint::{Component, Point, Viewpoint};
use crate::{BcfError, Version};

/// Limit beyond which programs get slow when opening a view (recommendation
/// from the BCF documentation).
const MANY_COMPONENTS: usize = 1000;

/// Result of writing.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Written {
    pub topics: usize,
    pub viewpoints: usize,
    pub warnings: Vec<String>,
}

/// Writes the issues to a BCF zip of the requested version.
pub fn write<'a>(
    target: impl Write + Seek,
    topics: impl IntoIterator<Item = &'a Topic>,
    version: Version,
) -> Result<Written, BcfError> {
    let topics: Vec<&Topic> = topics.into_iter().collect();
    let mut out = Package {
        zip: ZipWriter::new(target),
        version,
        done: Written::default(),
        documents: Vec::new(),
    };
    let mut w = Writer::new();
    w.node("Version", &[("VersionId", version.id())], |w| {
        if version == Version::V2_1 {
            w.text("DetailedVersion", version.id());
        }
    });
    out.file("bcf.version", w.finish().as_bytes())?;
    if version == Version::V3_0 {
        out.file("extensions.xml", extensions(&topics).as_bytes())?;
    }
    let mut seen = HashSet::new();
    for (i, t) in topics.iter().enumerate() {
        let guid = normalize_guid(&t.guid)
            .ok_or_else(|| BcfError::Invalid(t!("bcf-bad-guid", title = t.title)))?;
        if seen.insert(guid.clone()) {
            out.topic(&guid, i, t)?;
        }
    }
    out.finish()
}

/// Project value lists (required in 3.0): what the issues use.
fn extensions(topics: &[&Topic]) -> String {
    let collect = |f: &dyn Fn(&Topic) -> Vec<String>| -> BTreeSet<String> {
        topics
            .iter()
            .flat_map(|t| f(t))
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
            .collect()
    };
    let mut statuses = collect(&|t| vec![status(t).to_owned()]);
    statuses.extend(["Open", "In Progress", "Resolved", "Closed"].map(String::from));
    let mut priorities = collect(&|t| vec![t.priority.clone()]);
    priorities.extend(["Low", "Normal", "High", "Critical"].map(String::from));
    let mut w = Writer::new();
    w.node("Extensions", &[], |w| {
        for (group, item, values) in [
            (
                "TopicTypes",
                "TopicType",
                collect(&|t| vec![topic_type(t).to_owned()]),
            ),
            ("TopicStatuses", "TopicStatus", statuses),
            ("Priorities", "Priority", priorities),
            ("TopicLabels", "TopicLabel", collect(&|t| t.labels.clone())),
            (
                "Users",
                "User",
                collect(&|t| {
                    let mut v = vec![author(&t.author).to_owned(), t.assigned_to.clone()];
                    v.extend(t.comments.iter().map(|c| author(&c.author).to_owned()));
                    v
                }),
            ),
            (
                "SnippetTypes",
                "SnippetType",
                collect(&|t| t.snippet.iter().map(|s| s.kind.clone()).collect()),
            ),
            ("Stages", "Stage", collect(&|t| vec![t.stage.clone()])),
        ] {
            w.node(group, &[], |w| {
                for v in &values {
                    w.text(item, v);
                }
            });
        }
    });
    w.finish()
}

/// Type, status, author and title are required and can't be empty.
fn topic_type(t: &Topic) -> &str {
    or(&t.topic_type, "Issue")
}

fn status(t: &Topic) -> &str {
    or(&t.status, "Open")
}

fn author(a: &str) -> &str {
    or(a, t!("bcf-no-author"))
}

fn or<'a>(v: &'a str, default: &'a str) -> &'a str {
    if v.trim().is_empty() { default } else { v }
}

struct Package<W: Write + Seek> {
    zip: ZipWriter<W>,
    version: Version,
    done: Written,
    /// Attached documents (3.0): written once, in the shared folder.
    documents: Vec<Document>,
}

impl<W: Write + Seek> Package<W> {
    fn file(&mut self, name: &str, data: &[u8]) -> Result<(), BcfError> {
        self.zip.start_file(name, SimpleFileOptions::default())?;
        self.zip.write_all(data)?;
        Ok(())
    }

    /// Attachment in the issue folder, with a name not yet used there.
    fn attach(
        &mut self,
        folder: &str,
        used: &mut HashSet<String>,
        name: &str,
        data: &str,
    ) -> Result<Option<String>, BcfError> {
        let Some(bytes) = base64_decode(data) else {
            return Ok(None);
        };
        let clean: String = base_name(name)
            .chars()
            .map(|c| {
                if c.is_control() || "<>:\"|?*".contains(c) {
                    '_'
                } else {
                    c
                }
            })
            .collect();
        let clean = match clean.trim_matches(['.', ' ']) {
            "" => t!("bcf-attachment"),
            c => c,
        };
        let mut name = clean.to_owned();
        let mut n = 1;
        while !used.insert(name.to_lowercase()) {
            n += 1;
            name = format!("{n}_{clean}");
        }
        self.file(&format!("{folder}/{name}"), &bytes)?;
        Ok(Some(name))
    }

    fn topic(&mut self, guid: &str, index: usize, t: &Topic) -> Result<(), BcfError> {
        let v3 = self.version == Version::V3_0;
        // Folder entries: the documentation asks for them, and some programs
        // depend on them.
        self.zip.add_directory(guid, SimpleFileOptions::default())?;
        let mut used: HashSet<String> = HashSet::from(["markup.bcf".to_owned()]);

        // Attachments before the markup, which needs the final names.
        let mut views = Vec::new();
        let mut seen = HashSet::new();
        for (k, v) in t.viewpoints.iter().enumerate() {
            let Some(vg) = normalize_guid(&v.guid).filter(|g| seen.insert(g.clone())) else {
                continue;
            };
            views.push(self.viewpoint(guid, &mut used, k, &vg, v, &t.title)?);
        }
        let mut documents = Vec::new();
        for d in &t.documents {
            // It becomes a file name: something else in its place could lead
            // out of the folder.
            let id = normalize_guid(&d.guid).unwrap_or_else(new_guid);
            let name = match &d.data {
                Some(data) if !v3 => self.attach(guid, &mut used, &d.filename, data)?,
                Some(_) => {
                    if !self.documents.iter().any(|x| x.guid == id) {
                        self.documents.push(Document {
                            guid: id.clone(),
                            ..d.clone()
                        });
                    }
                    None
                }
                None => None,
            };
            documents.push((d, id, name));
        }
        let snippet = match &t.snippet {
            Some(s) => {
                let file = match &s.data {
                    Some(data) => self.attach(guid, &mut used, &s.reference, data)?,
                    None => None,
                };
                Some((s, file))
            }
            None => None,
        };

        let comments: Vec<&Comment> = t
            .comments
            .iter()
            // A comment needs text or a view.
            .filter(|c| !c.text.trim().is_empty() || c.viewpoint.is_some())
            .collect();
        let has_view = |g: &str| views.iter().any(|v| v.guid == g);
        let write_comments = |w: &mut Writer| {
            for c in &comments {
                let Some(cg) = normalize_guid(&c.guid) else {
                    continue;
                };
                let view = c.viewpoint.as_deref().filter(|g| has_view(g));
                if v3 && view.is_none() && c.text.trim().is_empty() {
                    continue;
                }
                w.node("Comment", &[("Guid", &cg)], |w| {
                    w.text("Date", date_or_now(&c.date).as_str());
                    w.text("Author", author(&c.author));
                    if v3 {
                        w.text_if("Comment", &c.text);
                    } else {
                        w.text("Comment", &c.text);
                    }
                    if let Some(g) = view {
                        w.empty("Viewpoint", &[("Guid", g)]);
                    }
                    w.text_if("ModifiedDate", &c.modified);
                    w.text_if("ModifiedAuthor", &c.modified_author);
                });
            }
        };
        let write_views = |w: &mut Writer, name: &str| {
            for (k, v) in views.iter().enumerate() {
                w.node(name, &[("Guid", &v.guid)], |w| {
                    if let Some(f) = &v.file {
                        w.text("Viewpoint", f);
                    }
                    if let Some(f) = &v.snapshot {
                        w.text("Snapshot", f);
                    }
                    w.text("Index", &k.to_string());
                });
            }
        };

        let mut w = Writer::new();
        w.node("Markup", &[], |w| {
            if !t.files.is_empty() {
                w.node("Header", &[], |w| {
                    group(w, v3, "Files", |w| {
                        for f in &t.files {
                            let external = if v3 { "IsExternal" } else { "isExternal" };
                            let mut attrs = Vec::new();
                            if is_ifc_guid(&f.ifc_project) {
                                attrs.push(("IfcProject", f.ifc_project.as_str()));
                            }
                            if is_ifc_guid(&f.ifc_spatial) {
                                attrs.push(("IfcSpatialStructureElement", &f.ifc_spatial));
                            }
                            attrs.push((external, "true"));
                            w.node("File", &attrs, |w| {
                                w.text_if("Filename", &f.filename);
                                w.text_if("Date", &f.date);
                                w.text_if("Reference", &f.reference);
                            });
                        }
                    });
                });
            }
            let mut attrs = vec![("Guid", guid)];
            if let Some(id) = t.server_id.as_deref().filter(|_| v3) {
                attrs.push(("ServerAssignedId", id));
            }
            attrs.push(("TopicType", topic_type(t)));
            attrs.push(("TopicStatus", status(t)));
            w.node("Topic", &attrs, |w| {
                let list = |w: &mut Writer, name: &str, item: &str, values: &[String]| {
                    if values.iter().any(|v| !v.trim().is_empty()) {
                        group(w, v3, name, |w| {
                            for v in values {
                                w.text_if(item, v);
                            }
                        });
                    }
                };
                list(w, "ReferenceLinks", "ReferenceLink", &t.reference_links);
                w.text("Title", or(&t.title, t!("bcf-untitled")));
                w.text_if("Priority", &t.priority);
                w.text("Index", &index.to_string());
                list(w, "Labels", if v3 { "Label" } else { "Labels" }, &t.labels);
                w.text("CreationDate", date_or_now(&t.created).as_str());
                w.text("CreationAuthor", author(&t.author));
                w.text_if("ModifiedDate", &t.modified);
                w.text_if("ModifiedAuthor", &t.modified_author);
                w.text_if("DueDate", &t.due);
                w.text_if("AssignedTo", &t.assigned_to);
                w.text_if("Stage", &t.stage);
                w.text_if("Description", &t.description);
                if let Some((s, file)) = &snippet {
                    let external = if v3 { "IsExternal" } else { "isExternal" };
                    let flag = if file.is_some() { "false" } else { "true" };
                    let attrs = [("SnippetType", or(&s.kind, "IFC")), (external, flag)];
                    w.node("BimSnippet", &attrs, |w| {
                        w.text(
                            "Reference",
                            file.as_deref().unwrap_or(or(&s.reference, "-")),
                        );
                        w.text("ReferenceSchema", or(&s.schema, "-"));
                    });
                }
                if !documents.is_empty() {
                    group(w, v3, "DocumentReferences", |w| {
                        for (d, id, file) in &documents {
                            document(w, v3, d, id, file.as_deref());
                        }
                    });
                }
                let related: Vec<String> =
                    t.related.iter().filter_map(|g| normalize_guid(g)).collect();
                if !related.is_empty() {
                    group(w, v3, "RelatedTopics", |w| {
                        for g in &related {
                            w.empty("RelatedTopic", &[("Guid", g)]);
                        }
                    });
                }
                if v3 {
                    w.node("Comments", &[], write_comments);
                    w.node("Viewpoints", &[], |w| write_views(w, "ViewPoint"));
                }
            });
            if !v3 {
                write_comments(w);
                write_views(w, "Viewpoints");
            }
        });
        self.file(&format!("{guid}/markup.bcf"), w.finish().as_bytes())?;
        self.done.topics += 1;
        self.done.viewpoints += views.len();
        Ok(())
    }

    fn viewpoint(
        &mut self,
        folder: &str,
        used: &mut HashSet<String>,
        k: usize,
        guid: &str,
        v: &Viewpoint,
        title: &str,
    ) -> Result<ViewFiles, BcfError> {
        let v3 = self.version == Version::V3_0;
        // The first view has the fixed name that simpler programs look for.
        let name = |fixed: &str, prefix: &str, ext: &str| {
            if k == 0 {
                format!("{fixed}.{ext}")
            } else {
                format!("{prefix}_{guid}.{ext}")
            }
        };
        let mut out = ViewFiles {
            guid: guid.to_owned(),
            file: None,
            snapshot: None,
        };
        if let Some(data) = v.snapshot.as_deref().and_then(base64_decode) {
            let ext = if data.starts_with(&[0xFF, 0xD8]) {
                "jpg"
            } else {
                "png"
            };
            let n = name("snapshot", "Snapshot", ext);
            self.file(&format!("{folder}/{n}"), &data)?;
            used.insert(n.to_lowercase());
            out.snapshot = Some(n);
        }
        if v.perspective_camera.is_none() && v.orthogonal_camera.is_none() {
            if v3 {
                // 3.0 requires a camera; making one up would lead nowhere.
                self.done.warnings.push(t!("bcf-no-camera", title = title));
                return Ok(out);
            }
            if v == &(Viewpoint {
                guid: v.guid.clone(),
                title: v.title.clone(),
                created: v.created.clone(),
                snapshot: v.snapshot.clone(),
                ..Default::default()
            }) {
                return Ok(out);
            }
        }
        let c = &v.components;
        let listed = c.selection.len().max(c.visibility.exceptions.len());
        if listed > MANY_COMPONENTS {
            self.done.warnings.push(t!(
                "bcf-many-elements",
                title = title,
                n = listed,
                max = MANY_COMPONENTS
            ));
        }
        let mut bitmaps = Vec::new();
        for b in &v.bitmaps {
            if let Some(n) = self.attach(folder, used, &b.filename, &b.data)? {
                bitmaps.push((b, n));
            }
        }

        let mut w = Writer::new();
        w.node("VisualizationInfo", &[("Guid", guid)], |w| {
            w.node("Components", &[], |w| {
                let h = &c.visibility.view_setup_hints;
                let hints = |w: &mut Writer| {
                    w.empty(
                        "ViewSetupHints",
                        &[
                            ("SpacesVisible", bool_str(h.spaces_visible)),
                            (
                                "SpaceBoundariesVisible",
                                bool_str(h.space_boundaries_visible),
                            ),
                            ("OpeningsVisible", bool_str(h.openings_visible)),
                        ],
                    );
                };
                if !v3 {
                    hints(w);
                }
                if !c.selection.is_empty() {
                    w.node("Selection", &[], |w| components(w, &c.selection));
                }
                let default = bool_str(c.visibility.default_visibility);
                w.node("Visibility", &[("DefaultVisibility", default)], |w| {
                    if v3 {
                        hints(w);
                    }
                    if !c.visibility.exceptions.is_empty() {
                        w.node("Exceptions", &[], |w| {
                            components(w, &c.visibility.exceptions);
                        });
                    }
                });
                if !c.coloring.is_empty() {
                    w.node("Coloring", &[], |w| {
                        for k in &c.coloring {
                            // 2.1 only accepts uppercase.
                            let color = k.color.trim_start_matches('#').to_ascii_uppercase();
                            w.node("Color", &[("Color", &color)], |w| {
                                group(w, v3, "Components", |w| components(w, &k.components));
                            });
                        }
                    });
                }
            });
            let camera = |w: &mut Writer, at: Point, dir: Point, up: Point| {
                point(w, "CameraViewPoint", at);
                point(w, "CameraDirection", dir);
                point(w, "CameraUpVector", up);
            };
            let aspect = |w: &mut Writer, a: Option<f64>| {
                if v3 {
                    w.text("AspectRatio", &a.unwrap_or(1.0).to_string());
                }
            };
            if let Some(o) = &v.orthogonal_camera {
                w.node("OrthogonalCamera", &[], |w| {
                    camera(
                        w,
                        o.camera_view_point,
                        o.camera_direction,
                        o.camera_up_vector,
                    );
                    w.text("ViewToWorldScale", &o.view_to_world_scale.to_string());
                    aspect(w, o.aspect_ratio);
                });
            } else if let Some(p) = &v.perspective_camera {
                w.node("PerspectiveCamera", &[], |w| {
                    camera(
                        w,
                        p.camera_view_point,
                        p.camera_direction,
                        p.camera_up_vector,
                    );
                    w.text("FieldOfView", &p.field_of_view.to_string());
                    aspect(w, p.aspect_ratio);
                });
            }
            if !v.lines.is_empty() {
                w.node("Lines", &[], |w| {
                    for l in &v.lines {
                        w.node("Line", &[], |w| {
                            point(w, "StartPoint", l.start);
                            point(w, "EndPoint", l.end);
                        });
                    }
                });
            }
            if !v.clipping_planes.is_empty() {
                w.node("ClippingPlanes", &[], |w| {
                    for p in &v.clipping_planes {
                        w.node("ClippingPlane", &[], |w| {
                            point(w, "Location", p.location);
                            point(w, "Direction", p.direction);
                        });
                    }
                });
            }
            if !bitmaps.is_empty() {
                group(w, v3, "Bitmaps", |w| {
                    for (b, file) in &bitmaps {
                        let jpg = file.to_lowercase().ends_with("jpg");
                        w.node("Bitmap", &[], |w| {
                            if v3 {
                                w.text("Format", if jpg { "jpg" } else { "png" });
                            } else {
                                w.text("Bitmap", if jpg { "JPG" } else { "PNG" });
                            }
                            w.text("Reference", file);
                            point(w, "Location", b.location);
                            point(w, "Normal", b.normal);
                            point(w, "Up", b.up);
                            w.text("Height", &b.height.to_string());
                        });
                    }
                });
            }
        });
        let n = name("viewpoint", "Viewpoint", "bcfv");
        self.file(&format!("{folder}/{n}"), w.finish().as_bytes())?;
        used.insert(n.to_lowercase());
        out.file = Some(n);
        Ok(out)
    }

    fn finish(mut self) -> Result<Written, BcfError> {
        let documents = std::mem::take(&mut self.documents);
        if !documents.is_empty() {
            let mut w = Writer::new();
            w.node("DocumentInfo", &[], |w| {
                w.node("Documents", &[], |w| {
                    for d in &documents {
                        w.node("Document", &[("Guid", &d.guid)], |w| {
                            w.text("Filename", or(base_name(&d.filename), t!("issue-document")));
                            w.text_if("Description", &d.description);
                        });
                    }
                });
            });
            self.file("documents.xml", w.finish().as_bytes())?;
            self.zip
                .add_directory("Documents", SimpleFileOptions::default())?;
            for d in &documents {
                if let Some(data) = d.data.as_deref().and_then(base64_decode) {
                    self.file(&format!("Documents/{}", d.guid), &data)?;
                }
            }
        }
        self.zip.finish()?;
        Ok(self.done)
    }
}

/// File names of a view already written.
struct ViewFiles {
    guid: String,
    file: Option<String>,
    snapshot: Option<String>,
}

/// Grouping element that only exists in 3.0 (in 2.1 the items are repeated in
/// the parent).
fn group(w: &mut Writer, v3: bool, name: &str, items: impl FnOnce(&mut Writer)) {
    if v3 {
        w.node(name, &[], items);
    } else {
        items(w);
    }
}

fn document(w: &mut Writer, v3: bool, d: &Document, id: &str, file: Option<&str>) {
    if v3 {
        w.node("DocumentReference", &[("Guid", id)], |w| {
            if d.data.is_some() {
                w.text("DocumentGuid", id);
            } else {
                w.text_if("Url", &d.url);
            }
            w.text_if("Description", &d.description);
        });
    } else {
        let external = bool_str(file.is_none());
        let attrs = [("Guid", id), ("isExternal", external)];
        w.node("DocumentReference", &attrs, |w| {
            w.text_if("ReferencedDocument", file.unwrap_or(&d.url));
            w.text_if("Description", or(&d.description, &d.filename));
        });
    }
}

fn components(w: &mut Writer, list: &[Component]) {
    for c in list {
        let mut attrs = Vec::new();
        let mut tool = c.authoring_tool_id.as_deref().unwrap_or_default();
        if is_ifc_guid(&c.ifc_guid) {
            attrs.push(("IfcGuid", c.ifc_guid.as_str()));
        } else if tool.is_empty() {
            tool = &c.ifc_guid;
        }
        if attrs.is_empty() && tool.is_empty() {
            continue;
        }
        w.node("Component", &attrs, |w| {
            w.text_if(
                "OriginatingSystem",
                c.originating_system.as_deref().unwrap_or_default(),
            );
            w.text_if("AuthoringToolId", tool);
        });
    }
}

fn point(w: &mut Writer, name: &str, p: Point) {
    w.node(name, &[], |w| {
        w.text("X", &p.x.to_string());
        w.text("Y", &p.y.to_string());
        w.text("Z", &p.z.to_string());
    });
}

fn bool_str(v: bool) -> &'static str {
    if v { "true" } else { "false" }
}

fn date_or_now(d: &str) -> String {
    if d.trim().is_empty() {
        now_iso()
    } else {
        d.to_owned()
    }
}
