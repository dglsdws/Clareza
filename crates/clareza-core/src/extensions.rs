//! Extensions: each one is a folder with a [`MANIFEST`] (who it is, what it may
//! do and what it adds to the window) and the scripts. A script saved as a
//! button is the simplest extension.
//!
//! This only reads and writes the files. Running a script, and holding back
//! what it may not do, is up to whoever has the window.

use clareza_i18n::t;
use std::collections::BTreeMap;
use std::fs;
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::actions::{Level, one_line};
use crate::sha256;

pub const MANIFEST: &str = "extension.json";
/// [`MANIFEST`] version. Changes only when an old one no longer works.
pub const FORMAT: u32 = 1;
/// A script doesn't come close to this; it just avoids reading forever.
const MAX_FILE: u64 = 1 << 20;
/// All the scripts of an extension, which are read again whenever the user
/// comes back to the window, in MB.
const MAX_ALL: usize = 16;
/// Files and folders in an extension, scripts or not.
const MAX_ENTRIES: usize = 5000;
/// Side of the image of an icon, in pixels.
const MAX_ICON: usize = 512;
/// The images that it draws in its windows.
const MAX_PICTURE: usize = 4096;
const MAX_PICTURE_FILE: u64 = 16 << 20;
/// Images of an extension: they are also read again.
const MAX_ICONS: usize = 200;

/// Every extension may query the models and change the view; anything else it
/// must ask for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Permission {
    /// Issues, clashes, rules, saved views and sets.
    Project,
    /// The model data, with the user's review.
    Models,
}

impl Permission {
    pub const ALL: [Self; 2] = [Self::Project, Self::Models];

    /// What an action of this level requires.
    pub fn for_level(level: Level) -> Option<Self> {
        match level {
            Level::Read | Level::View => None,
            Level::Project | Level::Files => Some(Self::Project),
            Level::Model => Some(Self::Models),
        }
    }

    /// How it is written in the [`MANIFEST`].
    pub fn key(self) -> &'static str {
        match self {
            Self::Project => "project",
            Self::Models => "models",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Project => t!("ext-may-project"),
            Self::Models => t!("ext-may-models"),
        }
    }

    pub fn about(self) -> &'static str {
        match self {
            Self::Project => {
                t!("ext-may-project-note")
            }
            Self::Models => {
                t!("ext-may-models-note")
            }
        }
    }
}

/// Where the button shows up.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Place {
    /// In the Extensions tab.
    Tab,
    /// In the right-click menu of elements.
    Menu,
}

/// What an extension can add.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Kind {
    /// Runs when the user presses it.
    Button,
    /// A panel like the program's own. The script says what it shows.
    Panel,
    /// A section in the Properties panel, about the selected element.
    Section,
    /// Runs with the program's own in "Check all" ([`crate::added`]).
    Check,
}

impl Kind {
    pub const ALL: [Self; 4] = [Self::Button, Self::Panel, Self::Section, Self::Check];

    pub fn label(self) -> &'static str {
        match self {
            Self::Button => t!("ext-kind-button"),
            Self::Panel => t!("ext-kind-panel"),
            Self::Section => t!("ext-kind-section"),
            Self::Check => t!("ext-kind-check"),
        }
    }

    fn unnamed(self) -> &'static str {
        match self {
            Self::Button => t!("ext-a-button"),
            Self::Panel => t!("ext-a-panel"),
            Self::Section => t!("ext-a-section"),
            Self::Check => t!("ext-a-check"),
        }
    }
}

/// How a button looks in the ribbon.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Size {
    /// The icon above the name.
    Big,
    /// Side by side, two in the height of a big one.
    Small,
}

/// A button that opens a menu, with the ones that say they are in it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Menu {
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub about: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub icon: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub icon_dark: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<Size>,
    #[serde(flatten)]
    pub other: Map<String, Value>,
}

/// A button, a panel, a section or a check.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Part {
    pub name: String,
    /// File inside the extension folder.
    pub script: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub about: String,
    /// Name of a Phosphor icon, or an image in the folder (`icons/beam.png`).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub icon: String,
    /// The image for the dark theme, if it is another one.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub icon_dark: String,
    /// The group in the ribbon. If none, the one with the name of the
    /// extension.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub group: String,
    /// It is inside this button, which opens a menu.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub menu: String,
    /// If none, it depends on how many there are in the group.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<Size>,
    /// For buttons only.
    #[serde(default = "tab", skip_serializing_if = "is_tab")]
    pub places: Vec<Place>,
    /// The panel also refreshes when the selection changes.
    #[serde(default, skip_serializing_if = "is_false")]
    pub selection: bool,
    /// Classes that have the section, including derived ones. If none, all of
    /// them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub classes: Vec<String>,
    /// What we don't know goes back to the file as it was.
    #[serde(flatten)]
    pub other: Map<String, Value>,
}

fn tab() -> Vec<Place> {
    vec![Place::Tab]
}

fn is_tab(places: &[Place]) -> bool {
    places == [Place::Tab]
}

fn is_false(value: &bool) -> bool {
    !value
}

fn format() -> u32 {
    FORMAT
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Manifest {
    #[serde(default = "format")]
    pub format: u32,
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub about: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub author: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub version: String,
    #[serde(default)]
    pub permissions: Vec<Permission>,
    /// The tab in the ribbon, shared by those that say the same name. If none,
    /// Extensions.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub tab: String,
    /// How the menus look. One that is not here has the look of its first
    /// button.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub menus: Vec<Menu>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub buttons: Vec<Part>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub panels: Vec<Part>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sections: Vec<Part>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub checks: Vec<Part>,
    #[serde(flatten)]
    pub other: Map<String, Value>,
}

impl Manifest {
    fn read(folder: &Path) -> Result<Self, String> {
        let text = read_text(&folder.join(MANIFEST))?;
        // First only the version: a newer one may have other fields.
        let value: Value = serde_json::from_str(&text).map_err(|e| {
            t!(
                "ext-bad-json",
                file = MANIFEST,
                line = e.line(),
                column = e.column()
            )
        })?;
        if value["format"].as_u64().is_some_and(|f| f > FORMAT.into()) {
            return Err(t!("ext-newer").into());
        }
        let mut m: Self = serde_json::from_value(value).map_err(|e| wrong_field(&e.to_string()))?;
        m.permissions.sort_unstable();
        m.permissions.dedup();
        let tidy = |text: &mut String| *text = one_line(text, usize::MAX).trim().to_owned();
        for text in [&mut m.name, &mut m.author, &mut m.version] {
            *text = one_line(text, usize::MAX);
        }
        tidy(&mut m.tab);
        for menu in &mut m.menus {
            tidy(&mut menu.name);
        }
        for kind in Kind::ALL {
            for p in m.parts_mut(kind) {
                p.name = one_line(&p.name, usize::MAX);
                tidy(&mut p.group);
                tidy(&mut p.menu);
            }
        }
        if m.name.trim().is_empty() {
            return Err(t!("ext-name-missing-in", file = MANIFEST));
        }
        for (kind, b) in m.all() {
            if b.name.trim().is_empty() {
                return Err(t!(
                    "ext-unnamed-part",
                    what = kind.unnamed(),
                    file = MANIFEST
                ));
            }
            let path = inside(folder, &b.script)
                .ok_or_else(|| t!("ext-script-outside-of", name = b.name))?;
            if !path.is_file() {
                return Err(t!("ext-file-missing-of", file = b.script, name = b.name));
            }
            let real = |p: &Path| fs::canonicalize(p).ok();
            if real(&path) == real(&folder.join(MANIFEST)) {
                return Err(t!("ext-script-manifest", file = MANIFEST, name = b.name));
            }
        }
        Ok(m)
    }

    pub fn parts(&self, kind: Kind) -> &[Part] {
        match kind {
            Kind::Button => &self.buttons,
            Kind::Panel => &self.panels,
            Kind::Section => &self.sections,
            Kind::Check => &self.checks,
        }
    }

    fn parts_mut(&mut self, kind: Kind) -> &mut Vec<Part> {
        match kind {
            Kind::Button => &mut self.buttons,
            Kind::Panel => &mut self.panels,
            Kind::Section => &mut self.sections,
            Kind::Check => &mut self.checks,
        }
    }

    /// Everything it adds.
    pub fn all(&self) -> impl Iterator<Item = (Kind, &Part)> {
        (Kind::ALL.into_iter()).flat_map(|k| self.parts(k).iter().map(move |p| (k, p)))
    }

    /// Every image that some icon asks for.
    fn images(&self) -> impl Iterator<Item = &String> {
        let parts = self.all().flat_map(|(_, p)| [&p.icon, &p.icon_dark]);
        let menus = self.menus.iter().flat_map(|m| [&m.icon, &m.icon_dark]);
        parts.chain(menus).filter(|i| is_image(i))
    }

    fn uses(&self, script: &str) -> usize {
        self.all().filter(|(_, p)| p.script == script).count()
    }

    fn write(&self, folder: &Path) -> Result<(), String> {
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        write(&folder.join(MANIFEST), (text + "\n").as_bytes())
    }
}

/// The text of each script by its path in the folder (`common/texts.lua`), or
/// why it could not be read.
pub type Texts = BTreeMap<String, Result<String, String>>;

/// An icon is a file, not a name.
pub fn is_image(icon: &str) -> bool {
    icon.contains('.')
}

/// An image read from the folder of an extension.
#[derive(Clone, PartialEq)]
pub struct Image {
    pub width: usize,
    pub height: usize,
    /// Four bytes for each pixel.
    pub rgba: Vec<u8>,
}

impl std::fmt::Debug for Image {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Image({} x {})", self.width, self.height)
    }
}

/// Each image by the name that the [`MANIFEST`] gives it, or why it cannot be
/// used: the extension works without it.
pub type Images = BTreeMap<String, Result<Arc<Image>, String>>;

/// Reads an image for an icon.
pub fn read_icon(path: &Path) -> Result<Image, String> {
    read_image(path, MAX_FILE, MAX_ICON)
}

fn read_image(path: &Path, size: u64, side: usize) -> Result<Image, String> {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let bytes = read_up_to(path, size)?;
    let bad = || t!("ext-icon-bad", name = name);
    // The size is in the file: a huge one is refused before it is opened.
    let (w, h) = crate::session::png_size(&bytes).ok_or_else(bad)?;
    if w.max(h) > side {
        return Err(t!("ext-icon-big", name = name, max = side));
    }
    let (width, height, rgba) = crate::session::decode_png(&bytes).ok_or_else(bad)?;
    Ok(Image {
        width,
        height,
        rgba,
    })
}

/// The functions of a script that keep the settings of its extension.
pub const LOAD_SETTINGS: &str = "load_settings";
pub const SAVE_SETTINGS: &str = "save_settings";
/// Beside the extensions, so that updating one of them does not take its
/// settings away. [`scan`] skips it.
const SETTINGS: &str = ".settings";

fn is_table(value: &Value) -> bool {
    value.is_object() || value.is_array()
}

/// Where an extension lives, for what it keeps and shows.
#[derive(Debug, Clone, PartialEq)]
pub struct Home {
    id: String,
    folder: PathBuf,
}

impl Home {
    fn settings(&self) -> PathBuf {
        let all = self.folder.parent().unwrap_or(&self.folder);
        all.join(SETTINGS).join(format!("{}.json", self.id))
    }

    /// What it saved; nothing, if it never did.
    pub fn load_settings(&self) -> Value {
        let text = read_text(&self.settings()).unwrap_or_default();
        let value = serde_json::from_str(&text).ok();
        value.filter(is_table).unwrap_or_else(|| Map::new().into())
    }

    pub fn save_settings(&self, value: &Value) -> Result<(), String> {
        if !is_table(value) {
            return Err(t!("settings-table").into());
        }
        let bytes = serde_json::to_vec_pretty(value).map_err(|e| e.to_string())?;
        if bytes.len() as u64 > MAX_FILE {
            return Err(t!("settings-big", n = MAX_FILE >> 20));
        }
        let path = self.settings();
        let folder = path.parent().unwrap_or(&path);
        fs::create_dir_all(folder)
            .and_then(|()| clareza_step::write_atomic(&path, &bytes))
            .map_err(|e| t!("settings-failed", e = e))
    }

    /// An image of its folder.
    pub fn picture(&self, file: &str) -> Result<Image, String> {
        let path = inside(&self.folder, file).ok_or(t!("ext-file-outside"))?;
        read_image(&path, MAX_PICTURE_FILE, MAX_PICTURE)
    }
}

/// A script, and the others that it can bring with `require`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Code {
    pub text: String,
    /// Its own path in the folder.
    pub file: String,
    /// `None`: it is not in a folder, such as the one being written.
    pub others: Option<Arc<Texts>>,
    pub home: Option<Home>,
}

impl From<String> for Code {
    fn from(text: String) -> Self {
        Self {
            text,
            ..Self::default()
        }
    }
}

/// An extension ready to use.
#[derive(Debug, Clone, PartialEq)]
pub struct Extension {
    /// The folder name, which is what identifies it.
    pub id: String,
    pub folder: PathBuf,
    pub manifest: Manifest,
    /// Every script in the folder. What runs is what the user authorized, even
    /// if the file has changed since.
    pub texts: Arc<Texts>,
    /// The images of its icons.
    pub images: Images,
    /// Changes when a script or what it asks for changes: what the user
    /// authorized was the previous one.
    pub print: String,
}

impl Extension {
    /// One in any folder, such as those of the command line.
    pub fn open(folder: &Path) -> Result<Self, String> {
        let folder = fs::canonicalize(folder).map_err(|e| failed(folder, &e))?;
        let id = folder.file_name().unwrap_or_default().to_string_lossy();
        Self::read(id.into_owned(), folder.clone())
    }

    fn read(id: String, folder: PathBuf) -> Result<Self, String> {
        let manifest = Manifest::read(&folder)?;
        let texts = read_texts(&folder, &manifest)?;
        let mut images = Images::new();
        for icon in manifest.images().take(MAX_ICONS) {
            images.entry(icon.clone()).or_insert_with(|| {
                let path = inside(&folder, icon).ok_or(t!("ext-file-outside"))?;
                read_icon(&path).map(Arc::new)
            });
        }
        let mut all: Vec<String> = (manifest.permissions.iter())
            .map(|p| p.key().into())
            .collect();
        for (path, text) in &texts {
            all.push(sha256::of_text(path));
            all.push(text.as_ref().map_or("?".into(), |t| sha256::of_text(t)));
        }
        Ok(Self {
            id,
            folder,
            manifest,
            texts: Arc::new(texts),
            images,
            print: sha256::of_text(&all.join("\n")),
        })
    }

    /// The code of a part.
    pub fn code(&self, part: &Part) -> Result<Code, String> {
        let file = in_folder(&part.script);
        let text = self.texts.get(&file).ok_or(t!("ext-script-outside"))?;
        Ok(Code {
            text: text.clone()?,
            others: Some(self.texts.clone()),
            home: Some(Home {
                id: self.id.clone(),
                folder: self.folder.clone(),
            }),
            file,
        })
    }

    /// Another script brings this one.
    fn is_required(&self, script: &str) -> bool {
        let path = in_folder(script);
        let name = path.strip_suffix(".lua").unwrap_or(&path);
        let names = [name.to_owned(), name.replace('/', ".")];
        let brings = |text: &str| {
            (names.iter()).any(|n| {
                [("'", "'"), ("\"", "\""), ("[[", "]]")]
                    .iter()
                    .any(|(open, close)| text.contains(&format!("{open}{n}{close}")))
            })
        };
        (self.texts.iter())
            .filter(|(p, _)| **p != path)
            .any(|(_, text)| text.as_ref().is_ok_and(|t| brings(t)))
    }
}

/// How `require` finds this file: with `/`, on any system.
fn in_folder(script: &str) -> String {
    let names = Path::new(script).components();
    let names: Vec<_> = names.map(|c| c.as_os_str().to_string_lossy()).collect();
    names.join("/")
}

/// Every script of the extension, whether or not something uses it. Links are
/// left out, except for the ones in the [`MANIFEST`], which it has checked.
fn read_texts(folder: &Path, manifest: &Manifest) -> Result<Texts, String> {
    let mut texts = Texts::new();
    let mut size = 0;
    let mut put = |file: String, path: &Path| {
        let text = read_text(path);
        size += text.as_ref().map_or(0, String::len);
        texts.insert(file, text);
        match size > MAX_ALL << 20 {
            true => Err(t!("ext-too-big", max = MAX_ALL)),
            false => Ok(()),
        }
    };
    let mut seen = 0;
    let mut folders = vec![(folder.to_owned(), String::new())];
    while let Some((dir, at)) = folders.pop() {
        for entry in fs::read_dir(&dir).map_err(|e| failed(&dir, &e))? {
            let entry = entry.map_err(|e| failed(&dir, &e))?;
            seen += 1;
            if seen > MAX_ENTRIES {
                return Err(t!("ext-too-many", max = MAX_ENTRIES));
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            let kind = entry.file_type().map_err(|e| failed(&entry.path(), &e))?;
            // Those of other programs (.git).
            if name.starts_with('.') || kind.is_symlink() {
                continue;
            }
            let (path, at) = (entry.path(), format!("{at}{name}"));
            if kind.is_dir() {
                folders.push((path, at + "/"));
            } else if is_lua(&path) {
                put(at, &path)?;
            }
        }
    }
    for (_, part) in manifest.all() {
        if let Some(path) = inside(folder, &part.script) {
            put(in_folder(&part.script), &path)?;
        }
    }
    Ok(texts)
}

fn is_lua(path: &Path) -> bool {
    (path.extension()).is_some_and(|e| e.eq_ignore_ascii_case("lua"))
}

/// A script in the folder of another, which asked for it with `require`.
pub fn read_beside(folder: &Path, file: &str) -> Result<String, String> {
    match inside(folder, file) {
        Some(path) if path.is_file() => read_text(&path),
        Some(_) => Err(no_file(file)),
        None => Err(t!("ext-script-outside").into()),
    }
}

/// `require` asked for a file that is not there.
pub fn no_file(file: &str) -> String {
    t!("script-no-file", file = file)
}

/// A folder that couldn't be used, and why.
#[derive(Debug, Clone, PartialEq)]
pub struct Broken {
    pub id: String,
    pub error: String,
}

/// What is in the extensions folder.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Found {
    pub extensions: Vec<Extension>,
    pub broken: Vec<Broken>,
    /// Scripts left there without a description: they are not buttons yet.
    pub loose: Vec<PathBuf>,
}

impl Found {
    pub fn get(&self, id: &str) -> Option<&Extension> {
        self.extensions.iter().find(|e| e.id == id)
    }

    fn named(&self, name: &str) -> Option<&Extension> {
        let name = name.trim().to_lowercase();
        (self.extensions.iter()).find(|e| e.manifest.name.trim().to_lowercase() == name)
    }
}

/// Reads the extensions folder. Without it, there are none.
pub fn scan(dir: &Path) -> Found {
    let mut found = Found::default();
    let mut paths: Vec<PathBuf> = (fs::read_dir(dir).into_iter().flatten())
        .filter_map(|e| Some(e.ok()?.path()))
        .collect();
    paths.sort_by_key(|p| p.to_string_lossy().to_lowercase());
    for path in paths {
        let id = path.file_name().unwrap_or_default().to_string_lossy();
        // Those of other programs (.git) and the ones turned off by hand.
        if id.starts_with('.') {
            continue;
        }
        if path.is_file() {
            if is_lua(&path) {
                found.loose.push(path);
            }
            continue;
        }
        let id = id.into_owned();
        match Extension::read(id.clone(), path) {
            Ok(e) => found.extensions.push(e),
            Err(error) => found.broken.push(Broken { id, error }),
        }
    }
    (found.extensions).sort_by_key(|e| e.manifest.name.to_lowercase());
    found
}

/// A script to save into an extension.
#[derive(Debug, Clone, PartialEq)]
pub struct NewPart {
    pub kind: Kind,
    /// Extension name. If it doesn't exist, it is created.
    pub extension: String,
    pub name: String,
    pub about: String,
    pub icon: String,
    /// A file outside the folder, to copy into it as the icon.
    pub image: Option<PathBuf>,
    pub group: String,
    pub menu: String,
    pub places: Vec<Place>,
    pub selection: bool,
    pub classes: Vec<String>,
    pub permissions: Vec<Permission>,
    pub code: String,
}

/// Where it ended up.
#[derive(Debug, Clone, PartialEq)]
pub struct Saved {
    pub id: String,
    /// The extension was just created.
    pub created: bool,
}

/// There is already a part of this kind with this name in this
/// extension.
pub fn has_part(found: &Found, extension: &str, kind: Kind, name: &str) -> bool {
    (found.named(extension)).is_some_and(|e| position(&e.manifest, kind, name).is_some())
}

fn position(m: &Manifest, kind: Kind, name: &str) -> Option<usize> {
    let name = name.trim().to_lowercase();
    (m.parts(kind).iter()).position(|b| b.name.trim().to_lowercase() == name)
}

/// Saves a script into an extension. One with the same name is replaced.
pub fn save_part(dir: &Path, new: &NewPart) -> Result<Saved, String> {
    let (name, title) = (new.name.trim(), new.extension.trim());
    if name.is_empty() || title.is_empty() {
        return Err(t!("ext-name-missing").into());
    }
    let found = scan(dir);
    let old = found.named(title);
    let (folder, mut manifest) = match old {
        Some(e) => (e.folder.clone(), e.manifest.clone()),
        None => {
            let folder = dir.join(folder_name(title));
            if folder.exists() {
                let id = folder.file_name().unwrap_or_default().to_string_lossy();
                return Err(t!("ext-folder-taken", id = id));
            }
            let manifest = Manifest {
                format: FORMAT,
                name: title.into(),
                about: String::new(),
                author: String::new(),
                version: String::new(),
                permissions: Vec::new(),
                tab: String::new(),
                menus: Vec::new(),
                buttons: Vec::new(),
                panels: Vec::new(),
                sections: Vec::new(),
                checks: Vec::new(),
                other: Map::new(),
            };
            (folder, manifest)
        }
    };
    fs::create_dir_all(&folder).map_err(|e| failed(&folder, &e))?;
    // First, because it may be no good.
    let icon = match &new.image {
        Some(image) => copy_icon(&folder, image)?,
        None => new.icon.clone(),
    };
    let at = position(&manifest, new.kind, name);
    let old_part = at.map(|i| &manifest.parts(new.kind)[i]);
    let script = match old_part.map(|p| &p.script) {
        // A file that another part also uses doesn't change.
        Some(s) if manifest.uses(s) == 1 => s.clone(),
        _ => free_name(&folder, &file_stem(name)),
    };
    let path = inside(&folder, &script).ok_or(t!("ext-script-outside"))?;
    write(&path, new.code.as_bytes())?;
    let part = Part {
        name: name.into(),
        script,
        about: new.about.trim().into(),
        // The one for the dark theme goes with the other.
        icon_dark: (old_part.filter(|p| p.icon == icon))
            .map_or_else(String::new, |p| p.icon_dark.clone()),
        icon,
        group: new.group.trim().into(),
        menu: new.menu.trim().into(),
        size: old_part.and_then(|p| p.size),
        places: if new.kind == Kind::Button {
            new.places.clone()
        } else {
            tab()
        },
        selection: new.selection,
        classes: new.classes.clone(),
        other: old_part.map_or_else(Map::new, |p| p.other.clone()),
    };
    let parts = manifest.parts_mut(new.kind);
    match at {
        Some(i) => parts[i] = part,
        None => parts.push(part),
    }
    // Another part may need the ones that were already there.
    manifest.permissions.extend(&new.permissions);
    manifest.permissions.sort_unstable();
    manifest.permissions.dedup();
    manifest.write(&folder)?;
    Ok(Saved {
        id: (folder.file_name().unwrap_or_default().to_string_lossy()).into_owned(),
        created: old.is_none(),
    })
}

/// Copies the image into the folder of the extension, and gives its new name.
fn copy_icon(folder: &Path, image: &Path) -> Result<String, String> {
    read_icon(image)?;
    let bytes = read_small(image)?;
    let stem = file_stem(&image.file_stem().unwrap_or_default().to_string_lossy());
    for n in 1.. {
        let name = match n {
            1 => format!("icons/{stem}.png"),
            n => format!("icons/{stem}-{n}.png"),
        };
        let path = inside(folder, &name).ok_or(t!("ext-file-outside"))?;
        match fs::read(&path) {
            Ok(same) if same == bytes => return Ok(name),
            // Another one, or something that is not a file.
            Ok(_) => {}
            Err(_) if path.symlink_metadata().is_ok() => {}
            Err(_) => {
                let icons = folder.join("icons");
                fs::create_dir_all(&icons).map_err(|e| failed(&icons, &e))?;
                write(&path, &bytes)?;
                return Ok(name);
            }
        }
    }
    unreachable!("the numbers do not end")
}

/// Creates a ready-made extension, with these files.
pub fn create(dir: &Path, name: &str, files: &[(&str, &[u8])]) -> Result<(), String> {
    let folder = dir.join(folder_name(name));
    if folder.exists() {
        return Err(t!("ext-folder-exists", name = name));
    }
    fs::create_dir_all(&folder).map_err(|e| failed(&folder, &e))?;
    for (file, bytes) in files {
        let path = inside(&folder, file).ok_or(t!("ext-file-outside"))?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| failed(parent, &e))?;
        }
        write(&path, bytes)?;
    }
    Ok(())
}

/// Removes a part, and the script if nothing else uses it.
pub fn remove_part(ext: &Extension, kind: Kind, name: &str) -> Result<(), String> {
    // As it is in the file now, not as it was when it was read.
    let ext = Extension::read(ext.id.clone(), ext.folder.clone())?;
    let mut m = ext.manifest.clone();
    let i = position(&m, kind, name).ok_or(t!("ext-gone"))?;
    let gone = m.parts_mut(kind).remove(i);
    m.write(&ext.folder)?;
    if m.uses(&gone.script) == 0
        && !ext.is_required(&gone.script)
        && let Some(path) = inside(&ext.folder, &gone.script)
    {
        fs::remove_file(&path).map_err(|e| failed(&path, &e))?;
    }
    Ok(())
}

/// What the JSON reader says about a field, for whoever wrote the file.
fn wrong_field(said: &str) -> String {
    let said = (said.replace("missing field", t!("ext-json-missing")))
        .replace("unknown variant", t!("ext-json-unknown"))
        .replace("expected one of", t!("ext-json-expected"))
        .replace("invalid type:", t!("ext-json-type"))
        .replace(", expected ", &format!("; {} ", t!("ext-json-works")))
        .replace(" or ", &format!(" {} ", t!("or-word")));
    t!("ext-manifest-bad", file = MANIFEST, why = said)
}

/// A path written in the [`MANIFEST`], if it really stays inside the folder.
fn inside(folder: &Path, relative: &str) -> Option<PathBuf> {
    let path = Path::new(relative);
    let plain = path.components().all(|c| matches!(c, Component::Normal(_)));
    if !plain || relative.trim().is_empty() || relative.contains(':') {
        return None;
    }
    let full = folder.join(path);
    // A link in the folder can lead out of it. What does not exist yet is where
    // its folder is.
    let real = full.ancestors().find_map(|p| fs::canonicalize(p).ok())?;
    let home = fs::canonicalize(folder).ok()?;
    real.starts_with(home).then_some(full)
}

fn read_small(path: &Path) -> Result<Vec<u8>, String> {
    read_up_to(path, MAX_FILE)
}

fn read_up_to(path: &Path, most: u64) -> Result<Vec<u8>, String> {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let mut bytes = Vec::new();
    let file = fs::File::open(path).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => t!("ext-file-missing", name = name),
        _ => failed(path, &e),
    })?;
    (file.take(most + 1).read_to_end(&mut bytes)).map_err(|e| failed(path, &e))?;
    if bytes.len() as u64 > most {
        return Err(t!("ext-file-big", name = name, max = most >> 20));
    }
    Ok(bytes)
}

/// The text of a small file, without the mark that Notepad adds.
pub fn read_text(path: &Path) -> Result<String, String> {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let bytes = read_small(path)?;
    let text = String::from_utf8(bytes).map_err(|_| t!("ext-file-not-text", name = name))?;
    Ok(match text.strip_prefix('\u{feff}') {
        Some(rest) => rest.to_owned(),
        None => text,
    })
}

/// Writes the whole thing or leaves what was there unchanged.
fn write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    // What is there may be a link to a file elsewhere: it is not written to.
    let _ = fs::remove_file(&tmp);
    let done = (fs::File::create_new(&tmp))
        .and_then(|mut f| f.write_all(bytes))
        .and_then(|()| fs::rename(&tmp, path));
    done.map_err(|e| {
        let _ = fs::remove_file(&tmp);
        failed(path, &e)
    })
}

fn failed(path: &Path, e: &std::io::Error) -> String {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    format!("{name}: {e}")
}

/// A name that Windows accepts as a folder.
fn folder_name(title: &str) -> String {
    let clean: String = (title.chars())
        .map(|c| match c {
            c if c.is_control() || r#"\/:*?"<>|"#.contains(c) => '-',
            c => c,
        })
        .take(80)
        .collect();
    let clean = clean.trim_matches(|c: char| c == '.' || c.is_whitespace());
    if clean.is_empty() || is_reserved(clean) {
        return format!("{} {clean}", t!("ext-one")).trim_end().to_owned();
    }
    clean.to_owned()
}

/// "CON", "COM1.txt": device names, which can't be used for files.
pub fn is_reserved(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or(name).trim().to_uppercase();
    let port = |p: &str| {
        (stem.strip_prefix(p))
            .is_some_and(|n| n.len() == 1 && n.chars().all(|c| c.is_ascii_digit()))
    };
    matches!(&*stem, "CON" | "PRN" | "AUX" | "NUL") || port("COM") || port("LPT")
}

/// "Numerar portas (P01)" → "numerar-portas-p01".
fn file_stem(name: &str) -> String {
    let mut out = String::new();
    for c in name.to_lowercase().chars().take(60) {
        if c.is_alphanumeric() {
            out.push(c);
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    let out = out.trim_end_matches('-');
    if out.is_empty() || is_reserved(out) {
        return "script".into();
    }
    out.to_owned()
}

fn free_name(folder: &Path, stem: &str) -> String {
    let names =
        std::iter::once(format!("{stem}.lua")).chain((2..).map(|n| format!("{stem}-{n}.lua")));
    (names.into_iter())
        .find(|n| folder.join(n).symlink_metadata().is_err())
        .unwrap_or_default()
}

#[cfg(test)]
#[path = "extensions_tests.rs"]
mod tests;
