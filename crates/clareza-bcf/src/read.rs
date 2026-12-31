//! Reading of `.bcf`/`.bcfzip` (2.1 and 3.0; 2.0 is handled where it is the
//! same).
//!
//! Programs differ in details (backslashes, capitalization of names, dates
//! without a time zone, UTF-16), so reading is lenient: what can't be used
//! becomes a warning, without losing the rest of the file.

use clareza_i18n::t;
use std::collections::HashMap;
use std::io::{Read, Seek};

use clareza_xml::Element;
use jiff::tz::TimeZone;
use zip::ZipArchive;

use crate::BcfError;
use crate::topic::{Bitmap, Comment, Document, FileRef, Snippet, Topic};
use crate::util::{base64_encode, local_if_before, new_guid, normalize_date, normalize_guid};
use crate::viewpoint::{
    ClippingPlane, Coloring, Component, Components, Line, OrthogonalCamera, PerspectiveCamera,
    Point, ViewSetupHints, Viewpoint, Visibility,
};

/// Largest content accepted per zip item (protects against malformed files).
const MAX_ENTRY: u64 = 256 << 20;

/// Largest content accepted in the whole file, counting repeated reads: many
/// topics can point to the same image.
const MAX_TOTAL: u64 = 1 << 30;

/// Images do not shrink in the zip: what expands more than this, above
/// `FREE_SIZE`, was made to fill the memory.
const MAX_RATIO: u64 = 100;
const FREE_SIZE: u64 = 16 << 20;

/// Contents of a BCF file.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct BcfFile {
    /// Declared version ("2.1", "3.0"…).
    pub version: String,
    pub topics: Vec<Topic>,
    /// What could not be read.
    pub warnings: Vec<String>,
}

pub fn read(source: impl Read + Seek) -> Result<BcfFile, BcfError> {
    let mut zip = Archive::new(ZipArchive::new(source)?);
    let mut out = BcfFile::default();
    if let Some(v) = zip.bytes("bcf.version").and_then(|b| parse(&b).ok()) {
        out.version = attr(&v, "VersionId").unwrap_or_default().to_owned();
    }
    if out.version.starts_with('1') {
        return Err(BcfError::Invalid(t!("bcf-old").into()));
    }
    let mut folders: Vec<String> = zip
        .names
        .keys()
        .filter_map(|n| n.strip_suffix("/markup.bcf"))
        .map(str::to_owned)
        .collect();
    folders.sort();
    if folders.is_empty() && out.version.is_empty() {
        return Err(BcfError::Invalid(t!("bcf-empty").into()));
    }
    let documents = zip
        .bytes("documents.xml")
        .and_then(|b| parse(&b).ok())
        .map(|x| document_names(&x))
        .unwrap_or_default();

    let mut order = Vec::new();
    for folder in folders {
        match read_topic(&mut zip, &folder, &documents, &mut out.warnings) {
            Ok((index, t)) => order.push((index, t)),
            Err(e) => out.warnings.push(format!("{folder}: {e}")),
        }
    }
    // The order is that of `Index` (2.1) or of creation.
    order.sort_by(|(a, x), (b, y)| {
        let key = |i: &Option<i64>| i.unwrap_or(i64::MAX);
        key(a)
            .cmp(&key(b))
            .then_with(|| x.created.cmp(&y.created))
            .then_with(|| x.guid.cmp(&y.guid))
    });
    out.topics = order.into_iter().map(|(_, t)| t).collect();
    if zip.refused {
        out.warnings.push(t!("bcf-too-big").into());
    }
    Ok(out)
}

// ----------------------------------------------------------------- file

struct Archive<R> {
    zip: ZipArchive<R>,
    /// Path (lowercase, with `/`) → position in the zip.
    names: HashMap<String, usize>,
    /// Bytes that can still be read.
    left: u64,
    /// Something was left out because of its size.
    refused: bool,
}

impl<R: Read + Seek> Archive<R> {
    fn new(zip: ZipArchive<R>) -> Self {
        let names = (0..zip.len())
            .filter_map(|i| Some((resolve("", &zip.name_for_index(i)?.ok()?), i)))
            .collect();
        Self {
            zip,
            names,
            left: MAX_TOTAL,
            refused: false,
        }
    }

    fn bytes(&mut self, path: &str) -> Option<Vec<u8>> {
        let i = *self.names.get(path)?;
        let out = self.extract(i);
        if out.is_none() {
            // Each issue that points to it would try again.
            self.names.remove(path);
        }
        out
    }

    fn extract(&mut self, i: usize) -> Option<Vec<u8>> {
        let f = self.zip.by_index(i).ok()?;
        let most = (f.compressed_size().saturating_mul(MAX_RATIO))
            .clamp(FREE_SIZE, MAX_ENTRY)
            .min(self.left);
        let mut out = Vec::new();
        f.take(most + 1).read_to_end(&mut out).ok()?;
        // What was refused also took time to expand.
        self.left = self.left.saturating_sub(out.len() as u64);
        if out.len() as u64 > most {
            self.refused = true;
            return None;
        }
        Some(out)
    }
}

/// Path of `name` starting from the folder `folder`, as an index key.
fn resolve(folder: &str, name: &str) -> String {
    let mut parts: Vec<&str> = folder.split('/').filter(|p| !p.is_empty()).collect();
    let name = name.replace('\\', "/").to_lowercase();
    for p in name.split('/') {
        match p {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            p => parts.push(p),
        }
    }
    parts.join("/")
}

/// Just the file name, without folders.
pub(crate) fn base_name(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

fn parse(bytes: &[u8]) -> Result<Element, String> {
    let text = match bytes {
        [0xFF, 0xFE, rest @ ..] => utf16(rest, u16::from_le_bytes),
        [0xFE, 0xFF, rest @ ..] => utf16(rest, u16::from_be_bytes),
        _ => String::from_utf8_lossy(bytes).into_owned(),
    };
    clareza_xml::parse(text.trim_start_matches('\u{feff}'))
}

fn utf16(bytes: &[u8], unit: fn([u8; 2]) -> u16) -> String {
    let units: Vec<u16> = bytes.as_chunks().0.iter().map(|&c| unit(c)).collect();
    String::from_utf16_lossy(&units)
}

// ------------------------------------------------------------------ markup

/// Case-insensitive attribute (`isExternal` in 2.1, `IsExternal` in 3.0).
fn attr<'a>(e: &'a Element, name: &str) -> Option<&'a str> {
    e.attrs
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(name))
        .map(|(_, v)| v.trim())
}

fn flag(e: &Element, name: &str) -> Option<bool> {
    match attr(e, name)? {
        "true" | "1" | "True" => Some(true),
        "false" | "0" | "False" => Some(false),
        _ => None,
    }
}

fn text(e: &Element, name: &str) -> String {
    e.child_text(name).unwrap_or_default()
}

fn date(e: &Element, name: &str) -> String {
    normalize_date(&text(e, name))
}

/// Date and author of the last change. They stay empty if nothing changed after
/// creation: some programs repeat the creation date or write a dummy date
/// (BIMcollab uses 01/01/2001).
fn modification(e: &Element, created: &str) -> (String, String) {
    let at = date(e, "ModifiedDate");
    if crate::parse_date(&at) > crate::parse_date(created) {
        (at, text(e, "ModifiedAuthor"))
    } else {
        Default::default()
    }
}

/// Items of a list: repeated directly in the parent (2.1) or inside a grouping
/// element (3.0).
fn items<'a>(parent: &'a Element, group: &'a str, item: &'a str) -> Vec<&'a Element> {
    let mut out: Vec<&Element> = parent.children_named(item).collect();
    for g in parent.children_named(group) {
        out.extend(g.children_named(item));
    }
    out
}

/// Document GUID → (file name, description).
fn document_names(x: &Element) -> HashMap<String, (String, String)> {
    items(x, "Documents", "Document")
        .into_iter()
        .filter_map(|d| {
            let guid = normalize_guid(attr(d, "Guid")?)?;
            Some((guid, (text(d, "Filename"), text(d, "Description"))))
        })
        .collect()
}

fn read_topic<R: Read + Seek>(
    zip: &mut Archive<R>,
    folder: &str,
    documents: &HashMap<String, (String, String)>,
    warnings: &mut Vec<String>,
) -> Result<(Option<i64>, Topic), String> {
    let bytes = zip
        .bytes(&format!("{folder}/markup.bcf"))
        .ok_or(t!("bcf-no-markup"))?;
    let root = parse(&bytes)?;
    let x = root.child("Topic").ok_or(t!("bcf-no-topic"))?;
    let guid = attr(x, "Guid")
        .and_then(normalize_guid)
        .or_else(|| normalize_guid(base_name(folder)))
        .ok_or(t!("bcf-no-guid"))?;
    let opt = |name| attr(x, name).unwrap_or_default().to_owned();
    let list = |v: Vec<&Element>| -> Vec<String> {
        v.into_iter()
            .map(|e| e.text.trim().to_owned())
            .filter(|t| !t.is_empty())
            .collect()
    };
    let mut labels = list(items(x, "Labels", "Label"));
    // In 2.1 each `Labels` is one label.
    labels.extend(list(
        x.children_named("Labels")
            .filter(|l| l.children.is_empty())
            .collect(),
    ));
    let created = date(x, "CreationDate");
    let (modified, modified_author) = modification(x, &created);
    let mut t = Topic {
        server_id: attr(x, "ServerAssignedId")
            .filter(|s| !s.is_empty())
            .map(str::to_owned),
        topic_type: opt("TopicType"),
        status: opt("TopicStatus"),
        title: text(x, "Title"),
        priority: text(x, "Priority"),
        labels,
        created,
        author: text(x, "CreationAuthor"),
        modified,
        modified_author,
        due: date(x, "DueDate"),
        assigned_to: text(x, "AssignedTo"),
        stage: text(x, "Stage"),
        description: text(x, "Description"),
        reference_links: list(items(x, "ReferenceLinks", "ReferenceLink")),
        related: items(x, "RelatedTopics", "RelatedTopic")
            .into_iter()
            .chain(items(x, "RelatedTopics", "RelatedTopics"))
            .filter_map(|e| attr(e, "Guid").and_then(normalize_guid))
            .collect(),
        guid,
        ..Default::default()
    };
    if let Some(h) = root.child("Header") {
        t.files = items(h, "Files", "File")
            .into_iter()
            .map(|f| FileRef {
                filename: text(f, "Filename"),
                date: date(f, "Date"),
                reference: text(f, "Reference"),
                ifc_project: attr(f, "IfcProject").unwrap_or_default().into(),
                ifc_spatial: attr(f, "IfcSpatialStructureElement")
                    .unwrap_or_default()
                    .into(),
            })
            .collect();
    }
    for d in items(x, "DocumentReferences", "DocumentReference") {
        t.documents
            .push(read_document(zip, folder, d, documents, &t.title, warnings));
    }
    if let Some(s) = x.child("BimSnippet") {
        let reference = text(s, "Reference");
        let external = flag(s, "IsExternal").unwrap_or(false);
        let data = (!external)
            .then(|| zip.bytes(&resolve(folder, &reference)))
            .flatten();
        t.snippet = Some(Snippet {
            kind: attr(s, "SnippetType").unwrap_or_default().into(),
            schema: text(s, "ReferenceSchema"),
            data: data.map(|d| base64_encode(&d)),
            reference,
        });
    }

    // Comments: in 2.1 they are in Markup; in 3.0, in Topic/Comments.
    let comments = root
        .children_named("Comment")
        .chain(items(x, "Comments", "Comment"));
    for c in comments {
        // Without text there is nothing to read: BIMcollab creates one of these
        // per view, and the view already comes in its list.
        let body = text(c, "Comment");
        if body.trim().is_empty() {
            continue;
        }
        // A comment can't be older than the issue.
        let written = local_if_before(&text(c, "Date"), &t.created, &TimeZone::system())
            .unwrap_or_else(|| date(c, "Date"));
        let (modified, modified_author) = modification(c, &written);
        t.comments.push(Comment {
            guid: attr(c, "Guid")
                .and_then(normalize_guid)
                .unwrap_or_else(new_guid),
            date: written,
            author: text(c, "Author"),
            text: body,
            viewpoint: c
                .child("Viewpoint")
                .and_then(|v| attr(v, "Guid"))
                .and_then(normalize_guid),
            modified,
            modified_author,
        });
    }
    t.comments.sort_by_key(|c| crate::parse_date(&c.date));

    let mut views = Vec::new();
    let viewpoints = root
        .children_named("Viewpoints")
        .chain(items(x, "Viewpoints", "ViewPoint"));
    for v in viewpoints {
        let index = text(v, "Index").parse::<i64>().unwrap_or(i64::MAX);
        views.push((index, read_viewpoint(zip, folder, v, &t.title, warnings)));
    }
    if views.is_empty() {
        // Some programs just leave the files in the folder, without referencing
        // them.
        let mut v = Element::default();
        for (name, file) in [
            ("Viewpoint", "viewpoint.bcfv"),
            ("Snapshot", "snapshot.png"),
        ] {
            if zip.names.contains_key(&format!("{folder}/{file}")) {
                v.children.push(Element {
                    name: name.into(),
                    text: file.into(),
                    ..Default::default()
                });
            }
        }
        if !v.children.is_empty() {
            views.push((0, read_viewpoint(zip, folder, &v, &t.title, warnings)));
        }
    }
    views.sort_by_key(|(i, _)| *i);
    t.viewpoints = views.into_iter().map(|(_, v)| v).collect();
    for v in &mut t.viewpoints {
        v.created = t.created.clone();
    }
    Ok((text(x, "Index").parse().ok(), t))
}

fn read_document<R: Read + Seek>(
    zip: &mut Archive<R>,
    folder: &str,
    d: &Element,
    names: &HashMap<String, (String, String)>,
    title: &str,
    warnings: &mut Vec<String>,
) -> Document {
    let mut out = Document {
        guid: attr(d, "Guid")
            .and_then(normalize_guid)
            .unwrap_or_else(new_guid),
        description: text(d, "Description"),
        url: text(d, "Url"),
        ..Default::default()
    };
    // 3.0: the file is in Documents/<guid> and its name, in documents.xml. 2.1:
    // path relative to the issue folder, or an address.
    let path = if let Some(g) = d
        .child_text("DocumentGuid")
        .and_then(|g| normalize_guid(&g))
    {
        if let Some((name, description)) = names.get(&g) {
            out.filename = base_name(name).to_owned();
            if out.description.is_empty() {
                out.description = description.clone();
            }
        }
        format!("documents/{g}")
    } else {
        let reference = text(d, "ReferencedDocument");
        if reference.is_empty() {
            return out;
        }
        if flag(d, "IsExternal").unwrap_or(false) {
            out.url = reference;
            return out;
        }
        out.filename = base_name(&reference).to_owned();
        resolve(folder, &reference)
    };
    match zip.bytes(&path) {
        Some(b) => out.data = Some(base64_encode(&b)),
        None => warnings.push(t!("bcf-no-document", title = title, file = out.filename)),
    }
    out
}

// ------------------------------------------------------------------- view

fn read_viewpoint<R: Read + Seek>(
    zip: &mut Archive<R>,
    folder: &str,
    v: &Element,
    title: &str,
    warnings: &mut Vec<String>,
) -> Viewpoint {
    let mut out = Viewpoint::default();
    let guid = attr(v, "Guid").and_then(normalize_guid);
    let file = text(v, "Viewpoint");
    if !file.is_empty() {
        let info = zip
            .bytes(&resolve(folder, &file))
            .ok_or_else(|| t!("bcf-not-in-file").to_owned())
            .and_then(|b| parse(&b));
        match info {
            Ok(x) => {
                out = visualization(&x);
                for b in items(&x, "Bitmaps", "Bitmap") {
                    if let Some(b) = read_bitmap(zip, folder, b) {
                        out.bitmaps.push(b);
                    }
                }
            }
            Err(e) => warnings.push(t!("bcf-bad-view", title = title, file = file, e = e)),
        }
    }
    if let Some(g) = guid {
        out.guid = g;
    } else if out.guid.is_empty() {
        out.guid = new_guid();
    }
    let image = text(v, "Snapshot");
    if !image.is_empty() {
        match zip.bytes(&resolve(folder, &image)) {
            Some(b) => out.snapshot = Some(base64_encode(&b)),
            None => warnings.push(t!("bcf-no-image", title = title, image = image)),
        }
    }
    out
}

fn number(e: &Element, name: &str) -> Option<f64> {
    e.child_text(name)?
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
}

fn point(e: &Element, name: &str) -> Option<Point> {
    let p = e.child(name)?;
    Some(Point {
        x: number(p, "X")?,
        y: number(p, "Y")?,
        z: number(p, "Z")?,
    })
}

fn component(e: &Element) -> Option<Component> {
    let opt = |s: String| (!s.is_empty()).then_some(s);
    let c = Component {
        ifc_guid: attr(e, "IfcGuid").unwrap_or_default().to_owned(),
        originating_system: opt(text(e, "OriginatingSystem")),
        authoring_tool_id: opt(text(e, "AuthoringToolId")),
    };
    (!c.ifc_guid.is_empty() || c.authoring_tool_id.is_some()).then_some(c)
}

fn component_list(e: Option<&Element>) -> Vec<Component> {
    e.into_iter()
        .flat_map(|e| e.children_named("Component"))
        .filter_map(component)
        .collect()
}

fn visualization(x: &Element) -> Viewpoint {
    let mut out = Viewpoint {
        guid: attr(x, "Guid").and_then(normalize_guid).unwrap_or_default(),
        ..Default::default()
    };
    let aspect = |c: &Element| number(c, "AspectRatio").filter(|a| *a > 0.0);
    out.perspective_camera = x.child("PerspectiveCamera").and_then(|c| {
        Some(PerspectiveCamera {
            camera_view_point: point(c, "CameraViewPoint")?,
            camera_direction: point(c, "CameraDirection")?,
            camera_up_vector: point(c, "CameraUpVector")?,
            field_of_view: number(c, "FieldOfView")?,
            aspect_ratio: aspect(c),
        })
    });
    out.orthogonal_camera = x.child("OrthogonalCamera").and_then(|c| {
        Some(OrthogonalCamera {
            camera_view_point: point(c, "CameraViewPoint")?,
            camera_direction: point(c, "CameraDirection")?,
            camera_up_vector: point(c, "CameraUpVector")?,
            view_to_world_scale: number(c, "ViewToWorldScale")?,
            aspect_ratio: aspect(c),
        })
    });
    out.clipping_planes = items(x, "ClippingPlanes", "ClippingPlane")
        .into_iter()
        .filter_map(|p| {
            Some(ClippingPlane {
                location: point(p, "Location")?,
                direction: point(p, "Direction")?,
            })
        })
        .collect();
    out.lines = items(x, "Lines", "Line")
        .into_iter()
        .filter_map(|l| {
            Some(Line {
                start: point(l, "StartPoint")?,
                end: point(l, "EndPoint")?,
            })
        })
        .collect();
    if let Some(c) = x.child("Components") {
        out.components = components(c);
    }
    out
}

fn components(c: &Element) -> Components {
    // 2.0: a single list, with the attributes `Selected`, `Visible` and
    // `Color`.
    if c.child("Component").is_some() {
        let mut out = Components::default();
        for e in c.children_named("Component") {
            let Some(comp) = component(e) else { continue };
            if flag(e, "Selected").unwrap_or(false) {
                out.selection.push(comp.clone());
            }
            if flag(e, "Visible") == Some(false) {
                out.visibility.exceptions.push(comp);
            }
        }
        return out;
    }
    let vis = c.child("Visibility");
    let exceptions = component_list(vis.and_then(|v| v.child("Exceptions")));
    // Without the attribute it is `false` (only the exceptions); but an empty
    // list would hide everything, which no program means.
    let default_visibility = vis
        .and_then(|v| flag(v, "DefaultVisibility"))
        .unwrap_or(exceptions.is_empty());
    // The hints moved from `Components` (2.1) to `Visibility` (3.0).
    let hints = vis
        .and_then(|v| v.child("ViewSetupHints"))
        .or_else(|| c.child("ViewSetupHints"));
    let hint = |name| hints.and_then(|h| flag(h, name)).unwrap_or(false);
    Components {
        selection: component_list(c.child("Selection")),
        visibility: Visibility {
            default_visibility,
            exceptions,
            view_setup_hints: ViewSetupHints {
                spaces_visible: hint("SpacesVisible"),
                space_boundaries_visible: hint("SpaceBoundariesVisible"),
                openings_visible: hint("OpeningsVisible"),
            },
        },
        coloring: items(c, "Coloring", "Color")
            .into_iter()
            .map(|k| Coloring {
                color: attr(k, "Color").unwrap_or_default().to_owned(),
                components: items(k, "Components", "Component")
                    .into_iter()
                    .filter_map(component)
                    .collect(),
            })
            .filter(|k| !k.color.is_empty() && !k.components.is_empty())
            .collect(),
    }
}

fn read_bitmap<R: Read + Seek>(zip: &mut Archive<R>, folder: &str, b: &Element) -> Option<Bitmap> {
    let reference = text(b, "Reference");
    Some(Bitmap {
        data: base64_encode(&zip.bytes(&resolve(folder, &reference))?),
        filename: base_name(&reference).to_owned(),
        location: point(b, "Location")?,
        normal: point(b, "Normal")?,
        up: point(b, "Up")?,
        height: number(b, "Height")?,
    })
}
