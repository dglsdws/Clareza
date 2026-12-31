//! Extensions in the window: the buttons on the tab and in the right-click
//! menu, the authorization, the manager and "Save as extension".
//!
//! A button runs its script like the ones in the Script window, with what the
//! extension declares and the user authorized. The files are handled with
//! [`clareza_core::extensions`].

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use clareza_core::actions::Action;
use clareza_core::extensions::{
    self, Broken, Code, Extension, Found, Image, Kind, Menu, NewPart, Part, Permission, Place,
    Size, has_part,
};
use clareza_core::work::By;
use clareza_core::{locate, tools};
use clareza_i18n::t;
use clareza_script::ErrorKind;
use eframe::egui::{self, Align, Layout, Popup, RichText, Ui, vec2};
use egui_phosphor::regular as icon;
use serde_json::{Map, Value};

use super::ai_ui::is_ready;
use super::content_ui::{Fields, Press, no_press};
use super::report_ui::open_file;
use super::ribbon::{big, group, image_on, small, tab_header, tabs_that_fit};
use super::script_ai::{Viewing, short};
use super::script_ui::Shown;
use super::script_ui::example;
use super::{ClarezaApp, RibbonTab, file_name};
use crate::dock::{ExtPane, Pane};
use crate::mark::{self, Mark, Picture};
use crate::prefs::{self, Prefs};
use crate::theme;

/// Large buttons of an extension on the tab; with more, they all become small.
const BIG: usize = 4;
/// Buttons directly in the right-click menu; with more, they go in a submenu.
const IN_MENU: usize = 6;
/// Where a script saved as a button goes, if the user does not say.
fn mine() -> &'static str {
    t!("ext-mine")
}

/// The name of the example extension, which is also the name of its folder.
fn example_name() -> &'static str {
    t!("ext-example")
}

/// What goes in its folder.
fn example_files() -> [(&'static str, &'static [u8]); 7] {
    let about = example!("example/extension.json").text();
    let section = example!("example/section.lua").text();
    let check = example!("example/check.lua").text();
    [
        (extensions::MANIFEST, about.as_bytes()),
        ("window.lua", example!("window.lua").text().as_bytes()),
        ("chart.lua", example!("chart.lua").text().as_bytes()),
        ("panel.lua", example!("panel.lua").text().as_bytes()),
        ("section.lua", section.as_bytes()),
        ("check.lua", check.as_bytes()),
        ("icons/chart.png", include_bytes!("scripts/chart.png")),
    ]
}

/// The icons to choose from, by their name in Phosphor. Any other can be
/// written.
const ICONS: [&str; 40] = [
    "code",
    "play",
    "lightning",
    "magic-wand",
    "wrench",
    "gear",
    "robot",
    "star",
    "check-circle",
    "list-checks",
    "warning",
    "magnifying-glass",
    "funnel",
    "eye",
    "cube-focus",
    "palette",
    "pencil-simple",
    "tag",
    "hash",
    "text-aa",
    "ruler",
    "table",
    "chart-bar",
    "file-text",
    "flag",
    "chat-text",
    "calendar",
    "stack",
    "buildings",
    "house",
    "door",
    "stairs",
    "wall",
    "cube",
    "columns",
    "pipe",
    "fan",
    "drop",
    "plug",
    "fire",
];

#[cfg(test)]
thread_local! {
    /// In place of the one of this computer.
    pub(super) static TEST_FOLDER: std::cell::RefCell<Option<PathBuf>> =
        const { std::cell::RefCell::new(None) };
}

/// The extensions folder. Next to the connection files, outside `AppData`: the
/// user works in it, and there some programs would see a different one.
fn folder() -> Option<PathBuf> {
    #[cfg(test)]
    if let Some(d) = TEST_FOLDER.with_borrow(Clone::clone) {
        return Some(d);
    }
    locate::user_dir().map(|d| d.join("Extensions"))
}

/// A button, a panel, a section or a check of an extension.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(super) struct At {
    /// The name of its folder.
    pub id: String,
    pub kind: Kind,
    pub name: String,
}

impl At {
    fn new(e: &Extension, kind: Kind, p: &Part) -> Self {
        Self {
            id: e.id.clone(),
            kind,
            name: p.name.clone(),
        }
    }

    pub fn panel(pane: ExtPane) -> Self {
        let info = pane.info();
        Self {
            id: info.extension.clone(),
            kind: Kind::Panel,
            name: info.name.clone(),
        }
    }

    fn pane(&self) -> ExtPane {
        ExtPane::new(&self.id, &self.name)
    }
}

/// A button in the right-click menu.
pub(super) struct MenuItem {
    at: At,
    mark: Mark,
    text: String,
    about: String,
}

/// The last button pressed.
#[derive(Clone)]
pub(super) struct Ran {
    pub at: At,
    pub extension: String,
    code: String,
    /// What it declares. It is already authorized.
    may: Vec<Permission>,
}

/// "Save as extension", open.
struct Form {
    new: NewPart,
    tab: bool,
    menu: bool,
    /// The classes of a section, separated by commas.
    classes: String,
    /// The image chosen for the icon.
    mark: Option<Mark>,
    error: Option<String>,
}

#[derive(Default)]
pub(super) struct ExtensionsState {
    found: Found,
    /// The images of their icons, ready to show.
    pictures: Vec<Arc<Picture>>,
    /// The open tab, among the ones that extensions made.
    pub tab: String,
    loaded: bool,
    /// The window was in front in the previous frame.
    focused: bool,
    pub open: bool,
    /// What is waiting for authorization, with the arguments, and since when.
    asking: Option<(At, Map<String, Value>, Option<Instant>)>,
    form: Option<Form>,
    /// Button the user asked to delete, waiting for confirmation.
    removing: Option<At>,
    error: Option<String>,
    pub ran: Option<Ran>,
    pub shown: Option<Shown>,
}

impl ExtensionsState {
    /// The name of whoever is changing the project.
    pub fn running_name(&self) -> String {
        (self.ran.as_ref()).map_or_else(|| t!("ext-one").into(), |r| r.extension.clone())
    }

    /// The code of the last button pressed, for the user to read.
    pub fn viewing(&self) -> Option<Viewing> {
        let r = self.ran.as_ref()?;
        Some(Viewing::new(&r.at.name, &r.code))
    }

    /// Why the extension cannot do this, if it cannot.
    pub fn refuses(&self, actions: &[Action]) -> Result<(), String> {
        let may = self.ran.as_ref().map_or(&[][..], |r| &r.may);
        let missing = (actions.iter())
            .filter_map(|a| Permission::for_level(a.level()))
            .find(|p| !may.contains(p));
        match missing {
            None => Ok(()),
            Some(p) => Err(t!(
                "ext-no-permission",
                what = p.label().to_lowercase(),
                key = p.key(),
                file = extensions::MANIFEST
            )),
        }
    }

    pub fn part(&self, at: &At) -> Option<(&Extension, &Part)> {
        let e = self.found.get(&at.id)?;
        let b = (e.manifest.parts(at.kind).iter()).find(|b| b.name == at.name)?;
        Some((e, b))
    }

    pub fn extensions(&self) -> impl Iterator<Item = &Extension> {
        self.found.extensions.iter()
    }

    pub fn extension(&self, id: &str) -> Option<&Extension> {
        self.found.get(id)
    }

    /// An icon as it is in the description.
    fn mark(&self, e: &Extension, icon: &str, dark: &str) -> Mark {
        if !extensions::is_image(icon) {
            return mark::glyph(icon).map_or_else(Mark::default, Mark::Glyph);
        }
        let read = |name: &str| {
            let image = e.images.get(name)?.as_ref().ok()?;
            self.pictures.iter().find(|p| p.image == *image).cloned()
        };
        let Some(light) = read(icon) else {
            return Mark::default();
        };
        let dark = read(dark).unwrap_or_else(|| light.clone());
        Mark::Image { light, dark }
    }

    /// Those that did not change are kept, with what was already drawn.
    fn read_pictures(&mut self) {
        let mut old = std::mem::take(&mut self.pictures);
        let all = self.found.extensions.iter().flat_map(|e| e.images.values());
        let images: Vec<Arc<Image>> = all.flatten().cloned().collect();
        for image in images {
            if self.pictures.iter().any(|p| p.image == image) {
                continue;
            }
            let kept = old.iter().position(|p| p.image == image);
            let picture = kept.map_or_else(|| Picture::new(image), |i| old.swap_remove(i));
            self.pictures.push(picture);
        }
    }

    /// The script of a part.
    pub fn code(&self, at: &At) -> Result<Code, String> {
        let (e, p) = self.part(at).ok_or(t!("ext-part-gone"))?;
        e.code(p)
    }

    /// Leaves out those installed on this computer.
    #[cfg(test)]
    pub fn skip(&mut self) {
        self.loaded = true;
        self.focused = true;
    }

    /// The last script run by a button belongs to it.
    pub fn is_running(&self, at: &At) -> bool {
        self.ran.as_ref().is_some_and(|r| r.at == *at)
    }

    /// The sections of the enabled extensions that apply to these classes.
    pub fn sections(&self, prefs: &Prefs, fits: impl Fn(&[String]) -> bool) -> Vec<At> {
        (self.found.extensions.iter())
            .filter(|e| is_on(prefs, &e.id))
            .flat_map(|e| e.manifest.sections.iter().map(move |s| (e, s)))
            .filter(|(_, s)| fits(&s.classes))
            .map(|(e, s)| At::new(e, Kind::Section, s))
            .collect()
    }
}

/// Each script of the extension, with the parts that use it, or its file. The
/// one of `pressed` comes first, and the ones that no part uses come last.
fn scripts_of(e: &Extension, pressed: &Part) -> Vec<(String, String)> {
    let mut files: Vec<(&str, Vec<&str>)> = vec![(&pressed.script, Vec::new())];
    for (_, p) in e.manifest.all() {
        match files.iter_mut().find(|(f, _)| *f == p.script) {
            Some((_, names)) => names.push(&p.name),
            None => files.push((&p.script, vec![&p.name])),
        }
    }
    let mut used = Vec::new();
    let mut out = Vec::new();
    for (file, names) in files {
        let part = e.manifest.all().find(|(_, p)| p.script == file);
        if let Some(code) = part.map(|(_, p)| e.code(p)) {
            let code = code.map(|c| {
                used.push(c.file);
                c.text
            });
            out.push((names.join(", "), code.unwrap_or_else(|e| e)));
        }
    }
    let others = e.texts.iter().filter(|(file, _)| !used.contains(file));
    out.extend(others.map(|(file, text)| {
        let text = text.as_ref().unwrap_or_else(|e| e);
        (file.clone(), text.clone())
    }));
    out
}

/// What a script needs to be allowed to do, based on the functions it mentions.
fn needs(code: &str) -> Vec<Permission> {
    let mut all: Vec<Permission> = (tools::functions().iter())
        .filter(|f| cites(code, f.name))
        .filter_map(|f| Permission::for_level(f.level))
        .collect();
    all.sort_unstable();
    all.dedup();
    all
}

/// The name appears whole, not as part of another.
fn cites(code: &str, name: &str) -> bool {
    let part = |c: char| c.is_alphanumeric() || c == '_';
    code.match_indices(name)
        .any(|(at, _)| !code[..at].ends_with(part) && !code[at + name.len()..].starts_with(part))
}

/// The tab where the extension is; none, the common one. One with the name of a
/// tab of the program would pass for it.
fn tab_of(e: &Extension) -> String {
    let own = clareza_core::actions::cut(&e.manifest.tab, 30);
    let program = [
        t!("ribbon-file"),
        t!("ribbon-home"),
        t!("ribbon-inspect"),
        t!("ribbon-check"),
        t!("ribbon-coordinate"),
        t!("ribbon-data"),
        t!("ribbon-view"),
        t!("ribbon-extensions"),
    ];
    let taken = |t: &&str| t.to_lowercase() == own.to_lowercase();
    match program.iter().any(taken) {
        true => String::new(),
        false => own,
    }
}

/// It has something in the ribbon.
fn has_buttons(e: &Extension) -> bool {
    !groups_of(e).is_empty()
}

/// What takes one place in a group.
enum Item<'a> {
    One(Kind, &'a Part),
    Menu {
        name: &'a str,
        /// How it looks, if the extension says it.
        look: Option<&'a Menu>,
        parts: Vec<(Kind, &'a Part)>,
    },
}

/// The groups in the ribbon, in the order in which they first appear.
fn groups_of(e: &Extension) -> Vec<(&str, Vec<Item<'_>>)> {
    let m = &e.manifest;
    let panels = m.panels.iter().map(|p| (Kind::Panel, p));
    let buttons = m.buttons.iter().map(|b| (Kind::Button, b));
    let buttons = buttons.filter(|(_, b)| b.places.contains(&Place::Tab));
    let mut groups: Vec<(&str, Vec<Item>)> = Vec::new();
    for (kind, part) in panels.chain(buttons) {
        let title = match &*part.group {
            "" => &*m.name,
            own => own,
        };
        let at = groups.iter().position(|(t, _)| *t == title);
        let at = at.unwrap_or_else(|| {
            groups.push((title, Vec::new()));
            groups.len() - 1
        });
        let items = &mut groups[at].1;
        if part.menu.is_empty() {
            items.push(Item::One(kind, part));
            continue;
        }
        let same = items.iter_mut().find_map(|i| match i {
            Item::Menu { name, parts, .. } if *name == part.menu => Some(parts),
            _ => None,
        });
        match same {
            Some(parts) => parts.push((kind, part)),
            None => items.push(Item::Menu {
                name: &part.menu,
                look: m.menus.iter().find(|look| look.name == part.menu),
                parts: vec![(kind, part)],
            }),
        }
    }
    groups
}

/// What the person pressed in the ribbon.
enum Pressed {
    Button(At),
    Panel(Pane),
    Stop,
}

/// Draws the buttons of the extensions in the ribbon.
struct Buttons<'a> {
    app: &'a ClarezaApp,
    running: Option<At>,
    did: Option<Pressed>,
}

impl Buttons<'_> {
    /// All of a group.
    fn items(&self, ui: &mut Ui, e: &Extension, title: &str, all: &[Item]) -> Option<Pressed> {
        let size = |i: &Item| match i {
            Item::One(_, p) => p.size,
            Item::Menu { look, parts, .. } => match look {
                Some(look) => look.size,
                None => parts[0].1.size,
            },
        };
        let is_big = |i: &Item| match size(i) {
            Some(size) => size == Size::Big,
            None => all.len() <= BIG,
        };
        let mut did = None;
        for run in all.chunk_by(|a, b| is_big(a) == is_big(b)) {
            if is_big(&run[0]) {
                for i in run {
                    did = did.or(self.item(ui, e, title, i, true));
                }
                continue;
            }
            for column in run.chunks(2) {
                ui.vertical(|ui| {
                    for i in column {
                        let now = self.item(ui, e, title, i, false);
                        did = did.take().or(now);
                    }
                });
            }
        }
        did
    }

    fn item(
        &self,
        ui: &mut Ui,
        e: &Extension,
        title: &str,
        item: &Item,
        is_big: bool,
    ) -> Option<Pressed> {
        let ext = &self.app.extensions;
        // Whose it is, when the group does not say it.
        let whose = match title == e.manifest.name {
            true => String::new(),
            false => format!("\n{}", t!("ext-from", name = short(&e.manifest.name))),
        };
        let draw = |ui: &mut Ui, mark: &Mark, name: &str, on: bool, enabled: bool| {
            let draw = if is_big { big } else { small };
            let glyph = match mark {
                Mark::Glyph(g) => g,
                Mark::Image { .. } => "",
            };
            let r = draw(ui, glyph, name, on, enabled);
            let (at, side) = image_on(&r, is_big);
            mark.paint(ui.painter(), at, side, enabled);
            r
        };
        match item {
            Item::One(kind, p) => {
                let s = self.state(e, *kind, p);
                let r = draw(ui, &s.mark, &short(&p.name), s.on, s.enabled);
                (r.on_hover_text(s.tip + &whose).clicked()).then_some(s.press)
            }
            Item::Menu { name, look, parts } => {
                let all: Vec<State> = parts.iter().map(|(k, p)| self.state(e, *k, p)).collect();
                if all.iter().any(|s| matches!(s.press, Pressed::Stop)) {
                    let r = draw(ui, &Mark::Glyph(icon::STOP), &short(name), true, true);
                    let r = r.on_hover_text(t!("ribbon-extension-stop-tip"));
                    return r.clicked().then_some(Pressed::Stop);
                }
                let mark = match look {
                    Some(l) if !l.icon.is_empty() => ext.mark(e, &l.icon, &l.icon_dark),
                    _ => ext.mark(e, &parts[0].1.icon, &parts[0].1.icon_dark),
                };
                let r = draw(ui, &mark, &short(name), all.iter().any(|s| s.on), true);
                let about = look.map_or("", |l| &l.about);
                let r = match format!("{about}{whose}").trim() {
                    "" => r,
                    tip => r.on_hover_text(tip),
                };
                let mut did = None;
                Popup::menu(&r).show(|ui| {
                    for (s, (_, p)) in all.into_iter().zip(parts) {
                        let text = format!("{}  {}", s.mark.text(), short(&p.name));
                        let r = ui.add_enabled(s.enabled, egui::Button::selectable(s.on, text));
                        s.mark.on_button(ui, &r);
                        if r.on_hover_text(s.tip).clicked() {
                            did = Some(s.press);
                        }
                    }
                });
                did
            }
        }
    }

    fn state(&self, e: &Extension, kind: Kind, p: &Part) -> State {
        let at = At::new(e, kind, p);
        let mark = self.app.extensions.mark(e, &p.icon, &p.icon_dark);
        if kind == Kind::Panel {
            let pane = Pane::Extension(at.pane());
            let about = match &*p.about {
                "" => "",
                about => &format!("\n{about}"),
            };
            return State {
                mark,
                on: self.app.pane_visible(pane),
                enabled: true,
                tip: t!("ribbon-extension-panel-tip", about = about),
                press: Pressed::Panel(pane),
            };
        }
        let runs = self.running.as_ref() == Some(&at);
        let stays = !runs && self.app.lives.has(&at);
        let tip = match (runs, &*p.about) {
            (true, _) => t!("ribbon-extension-stop-tip"),
            _ if stays => t!("ribbon-extension-close-tip"),
            (_, "") => &p.name,
            (_, about) => about,
        };
        State {
            mark: if runs { Mark::Glyph(icon::STOP) } else { mark },
            on: runs || stays,
            enabled: runs || stays || !self.app.script.is_running(),
            tip: tip.to_owned(),
            press: if runs {
                Pressed::Stop
            } else {
                Pressed::Button(at)
            },
        }
    }
}

/// A button as it is now.
struct State {
    mark: Mark,
    on: bool,
    enabled: bool,
    tip: String,
    press: Pressed,
}

/// The extension buttons at the end of a menu. Returns the one pressed.
pub(super) fn menu_items(ui: &mut Ui, items: &[MenuItem], enabled: bool) -> Option<At> {
    if items.is_empty() {
        return None;
    }
    let list = |ui: &mut Ui| {
        let mut pressed = None;
        for i in items {
            let r = ui.add_enabled(enabled, egui::Button::new(&i.text));
            i.mark.on_button(ui, &r);
            let r = match &*i.about {
                "" => r,
                about => r.on_hover_text(about),
            };
            if r.clicked() {
                pressed = Some(i.at.clone());
            }
        }
        pressed
    };
    ui.separator();
    if items.len() <= IN_MENU {
        return list(ui);
    }
    let title = format!("{}  {}", icon::PUZZLE_PIECE, t!("ribbon-extensions"));
    ui.menu_button(title, |ui| {
        egui::ScrollArea::vertical().show(ui, list).inner
    })
    .inner
    .flatten()
}

pub(super) fn is_on(prefs: &Prefs, id: &str) -> bool {
    prefs.extensions.get(id).is_none_or(|p| !p.off)
}

fn dim(text: impl Into<String>) -> RichText {
    RichText::new(text).small().color(theme::text_dim())
}

impl ClarezaApp {
    /// Reads the folder on open and when the user comes back from another
    /// window, where they may have changed the files.
    pub(super) fn watch_extensions(&mut self, ctx: &egui::Context) {
        let focused = ctx.input(|i| i.focused);
        if !self.extensions.loaded || (focused && !self.extensions.focused) {
            self.reload_extensions();
        }
        self.extensions.focused = focused;
    }

    pub(super) fn reload_extensions(&mut self) {
        self.extensions.found = folder().map_or_else(Found::default, |d| extensions::scan(&d));
        self.extensions.loaded = true;
        self.extensions.read_pictures();
        for e in &self.extensions.found.extensions {
            for p in &e.manifest.panels {
                let mark = self.extensions.mark(e, &p.icon, &p.icon_dark);
                At::new(e, Kind::Panel, p).pane().set_mark(mark);
            }
        }
        let now = &self.extensions;
        self.panels.reloaded(|at| now.code(at).ok());
    }

    /// The panels of the enabled extensions.
    pub(super) fn extension_panes(&self) -> Vec<Pane> {
        (self.extensions.found.extensions.iter())
            .filter(|e| self.is_on(&e.id))
            .flat_map(|e| (e.manifest.panels.iter()).map(|p| At::new(e, Kind::Panel, p)))
            .map(|at| Pane::Extension(at.pane()))
            .collect()
    }

    /// The extension name, if it is enabled and really has this part.
    pub(super) fn extension_on(&self, at: &At) -> Option<String> {
        let (e, _) = self.extensions.part(at).filter(|_| self.is_on(&at.id))?;
        Some(e.manifest.name.clone())
    }

    /// Opens the folder in Explorer, creating it the first time.
    pub(super) fn open_extensions_folder(&mut self) {
        let made = folder()
            .ok_or_else(|| t!("ext-no-user-folder").to_owned())
            .and_then(|d| match std::fs::create_dir_all(&d) {
                Ok(()) => Ok(d),
                Err(e) => Err(e.to_string()),
            });
        match made {
            Ok(d) => open_file(&d),
            Err(e) => self.error = Some(t!("ext-folder-failed", e = e)),
        }
    }

    /// Where script dialogs start.
    pub(super) fn scripts_folder(&self) -> Option<PathBuf> {
        folder().filter(|d| d.is_dir())
    }

    fn is_on(&self, id: &str) -> bool {
        is_on(&self.prefs, id)
    }

    /// The user did not withdraw what this one was authorized to do.
    pub(super) fn still_may(&self, ran: &Ran) -> bool {
        let now = self.prefs.extensions.get(&ran.at.id);
        (ran.may.iter()).all(|p| now.is_some_and(|n| n.allowed.contains(p)))
    }

    /// What it asks for and the user has not yet authorized.
    fn missing(&self, e: &Extension) -> Vec<Permission> {
        let allowed = (self.prefs.extensions.get(&e.id))
            .filter(|p| p.print == e.print)
            .map(|p| &p.allowed);
        (e.manifest.permissions.iter())
            .filter(|p| allowed.is_none_or(|a| !a.contains(p)))
            .copied()
            .collect()
    }

    // ---------------------------------------------------------------- buttons

    pub(super) fn extensions_tab(&mut self, ui: &mut Ui) {
        group(ui, t!("ribbon-scripts"), |ui| {
            if big(ui, icon::CODE, t!("ribbon-script"), self.script.open, true)
                .on_hover_text(t!("ribbon-script-tip"))
                .clicked()
            {
                self.script.open = !self.script.open;
            }
            let open = self.extensions.open;
            if big(ui, icon::PUZZLE_PIECE, t!("ribbon-manage"), open, true)
                .on_hover_text(t!("ribbon-manage-tip"))
                .clicked()
            {
                self.extensions.open = !open;
                self.reload_extensions();
            }
            if big(
                ui,
                icon::FOLDER_OPEN,
                t!("ribbon-extensions-folder"),
                false,
                true,
            )
            .on_hover_text(t!("ribbon-extensions-folder-tip"))
            .clicked()
            {
                self.open_extensions_folder();
            }
        });
        self.extension_groups(ui, "");
    }

    /// The tab whose name is in [`ExtensionsState::tab`].
    pub(super) fn own_tab(&mut self, ui: &mut Ui) {
        let tab = self.extensions.tab.clone();
        self.extension_groups(ui, &tab);
    }

    /// The tabs that the enabled extensions made.
    pub(super) fn own_tabs(&self) -> Vec<String> {
        let mut all: Vec<String> = Vec::new();
        for e in &self.extensions.found.extensions {
            let tab = tab_of(e);
            let same = |t: &String| t.to_lowercase() == tab.to_lowercase();
            if !tab.is_empty() && has_buttons(e) && self.is_on(&e.id) && !all.iter().any(same) {
                all.push(tab);
            }
        }
        all
    }

    /// Of the extension that is running, if it is not in the common one.
    pub(super) fn running_tab(&self) -> Option<String> {
        let ran = self.extensions.ran.as_ref();
        let ran = ran.filter(|_| self.script.runs(&self.project.work, By::Extension))?;
        let tab = tab_of(self.extensions.found.get(&ran.at.id)?);
        (!tab.is_empty()).then_some(tab)
    }

    /// Their titles, after the ones of the program.
    pub(super) fn own_tab_headers(&mut self, ui: &mut Ui, all: &[String], runs: Option<&str>) {
        // What is at the end of the row comes first.
        let fit = tabs_that_fit(ui, all, ui.available_width() - 70.0);
        let same = |a: &str, b: &str| a.to_lowercase() == b.to_lowercase();
        let on = |app: &Self, tab: &str| {
            app.ribbon_tab == RibbonTab::Own
                && !app.ribbon_collapsed
                && same(&app.extensions.tab, tab)
        };
        let mut go = None;
        for tab in &all[..fit] {
            let dot = runs.is_some_and(|r| same(r, tab));
            let r = tab_header(ui, tab, on(self, tab), dot);
            if r.double_clicked() {
                self.ribbon_collapsed = !self.ribbon_collapsed;
            } else if r.clicked() {
                go = Some(tab);
            }
        }
        let rest = &all[fit..];
        if !rest.is_empty() {
            let any = rest.iter().any(|t| on(self, t));
            let r = tab_header(ui, icon::CARET_DOUBLE_RIGHT, any, false);
            let r = r.on_hover_text(t!("ribbon-more-tabs"));
            Popup::menu(&r).show(|ui| {
                for tab in rest {
                    if ui.selectable_label(on(self, tab), tab).clicked() {
                        go = Some(tab);
                    }
                }
            });
        }
        if let Some(tab) = go {
            self.extensions.tab.clone_from(tab);
            self.ribbon_tab = RibbonTab::Own;
            self.ribbon_collapsed = false;
        }
    }

    /// The groups of the extensions of this tab.
    fn extension_groups(&mut self, ui: &mut Ui, tab: &str) {
        let running = (self.extensions.ran.as_ref())
            .filter(|_| self.script.runs(&self.project.work, By::Extension))
            .map(|r| r.at.clone());
        let mut hand = Buttons {
            app: self,
            running,
            did: None,
        };
        egui::ScrollArea::horizontal()
            .id_salt(("extensions-tab", tab))
            .show(ui, |ui| {
                ui.horizontal_top(|ui| {
                    for e in &hand.app.extensions.found.extensions {
                        if !hand.app.is_on(&e.id) || tab_of(e).to_lowercase() != tab.to_lowercase()
                        {
                            continue;
                        }
                        for (title, items) in groups_of(e) {
                            ui.push_id((&e.id, title), |ui| {
                                group(ui, &short(title), |ui| {
                                    hand.did = hand.did.take().or(hand.items(ui, e, title, &items));
                                });
                            });
                        }
                    }
                });
            });
        match hand.did {
            Some(Pressed::Stop) => self.script.stop(),
            Some(Pressed::Panel(p)) => self.toggle_pane(p),
            Some(Pressed::Button(at)) if self.lives.has(&at) => self.lives.close(&at),
            Some(Pressed::Button(at)) => self.press_button(at),
            None => {}
        }
    }

    /// The buttons that go in the right-click menu.
    pub(super) fn extension_menu(&self) -> Vec<MenuItem> {
        let on = (self.extensions.found.extensions.iter()).filter(|e| self.is_on(&e.id));
        on.flat_map(|e| {
            let menu = |b: &&Part| b.places.contains(&Place::Menu);
            (e.manifest.buttons.iter()).filter(menu).map(|b| {
                let mark = self.extensions.mark(e, &b.icon, &b.icon_dark);
                MenuItem {
                    at: At::new(e, Kind::Button, b),
                    text: format!("{}  {}", mark.text(), short(&b.name)),
                    mark,
                    about: b.about.clone(),
                }
            })
        })
        .collect()
    }

    /// A button on the tab or menu.
    pub(super) fn press_button(&mut self, at: At) {
        self.press_extension(at, no_press(&Fields::new()));
    }

    /// A button on the screen returned by the last one.
    pub(super) fn press_result(&mut self, press: &Press) {
        let at = self.extensions.ran.as_ref().map(|r| r.at.clone());
        if let (Some(at), Some(shown)) = (at, &self.extensions.shown) {
            let args = press.args(&shown.fields);
            self.press_extension(at, args);
        }
    }

    /// Runs a script, or asks first whether the extension may do what it asks.
    pub(super) fn press_extension(&mut self, at: At, args: Map<String, Value>) {
        if self.script.is_running() {
            return;
        }
        // The files may have changed without the window noticing.
        self.reload_extensions();
        let Some((e, _)) = self.extensions.part(&at) else {
            return;
        };
        if self.missing(e).is_empty() {
            self.run_extension(at, args);
        } else {
            self.extensions.asking = Some((at, args, None));
        }
    }

    fn run_extension(&mut self, at: At, args: Map<String, Value>) {
        let Some((e, b)) = self.extensions.part(&at) else {
            return;
        };
        // Another one can start while the person answers the question. What it
        // may do comes from `ran`, which stays its own.
        if self.script.is_running() {
            let text = format!("{}: {}", at.name, t!("ai-script-busy"));
            return self.edit.set_notice(text);
        }
        let code = e.code(b);
        self.extensions.ran = Some(Ran {
            extension: e.manifest.name.clone(),
            may: e.manifest.permissions.clone(),
            code: code.clone().unwrap_or_default().text,
            at: at.clone(),
        });
        // Through a button on its screen, it stays visible until the next one.
        if at.kind != Kind::Button || !args.contains_key("action") {
            self.extensions.shown = None;
        }
        let begun = code.and_then(|code| {
            // Everything it changes in the view is reverted with a single
            // "Previous view".
            self.project.previous.new_step();
            self.settle_camera();
            self.start_script(code, By::Extension, Some(at.name), args)
        });
        if let Err(e) = begun {
            self.show_extension(Shown::not_started(e), false);
        }
    }

    /// A button's script has finished. Only opens a window if there is
    /// something to see in it; a panel or a section is already where you see
    /// it. `stays`: it left a window open.
    pub(super) fn show_extension(&mut self, shown: Shown, stays: bool) {
        let at = self.extensions.ran.as_ref().map(|r| r.at.clone());
        let place = at.as_ref().filter(|a| a.kind != Kind::Button);
        let stopped = shown.error().is_some_and(|e| e.kind == ErrorKind::Stopped);
        let tell = match place {
            Some(_) => stopped || shown.has_changed(),
            None => !shown.is_worth_a_window(),
        };
        // The window that opened already says it worked.
        let tell = tell && (!stays || shown.has_changed());
        if tell && !self.edit.reviews_extension() {
            let name = at.as_ref().map_or("", |a| &a.name);
            let text = format!("{name}: {}", shown.brief());
            self.edit.set_notice(text);
        }
        if let Some(at) = place {
            return self.panel_pressed(at, shown);
        }
        let before = self.extensions.shown.take();
        let shown = shown.with_fields(before.as_ref(), before.is_some());
        self.extensions.shown = Some(shown);
    }

    /// The result of the last button.
    pub(super) fn extension_result_window(&mut self, ctx: &egui::Context) {
        // While the user reviews the models, the 3D stays visible.
        if self.edit.reviews_extension() {
            return;
        }
        let free = !self.script.is_running();
        let Some(mut shown) = (self.extensions.shown).take_if(|s| s.is_worth_a_window()) else {
            return;
        };
        let name = self.extensions.ran.as_ref().map_or("", |r| &r.at.name);
        let mut open = true;
        let mut command = None;
        let size = vec2(640.0, if shown.has_screen() { 420.0 } else { 220.0 });
        let at = self.viewport_rect;
        egui::Window::new(format!("{}  {}", icon::PUZZLE_PIECE, short(name)))
            .id(egui::Id::unique(("clareza-extension-result", name)))
            .open(&mut open)
            .collapsible(true)
            .default_size(size)
            .min_size([320.0, 120.0])
            .default_pos(at.min + vec2(16.0, 16.0))
            .show(ctx, |ui| {
                shown.show_filling(ui, free, &mut command);
            });
        if open {
            self.extensions.shown = Some(shown);
        }
        if let Some(c) = command {
            self.script_command(c, By::Extension);
        }
    }

    /// In the status bar, while a button runs.
    pub(super) fn extension_status(&mut self, ui: &mut Ui) {
        if !self.script.runs(&self.project.work, By::Extension) {
            return;
        }
        let name = (self.extensions.ran.as_ref()).map_or_else(String::new, |r| short(&r.at.name));
        ui.add(egui::Spinner::new().size(12.0));
        ui.label(RichText::new(t!("window-running", name = name)).color(theme::accent_text()));
        self.stop_button(ui);
        ui.separator();
    }

    pub(super) fn stop_button(&mut self, ui: &mut Ui) {
        if ui
            .small_button(format!("{}  {}", icon::STOP, t!("window-stop")))
            .on_hover_text(t!("window-stop-tip"))
            .clicked()
        {
            self.script.stop();
        }
    }

    // ----------------------------------------------------------- authorization

    pub(super) fn extension_dialog(&mut self, ctx: &egui::Context) {
        let Some((at, args, since)) = &mut self.extensions.asking else {
            return;
        };
        let ready = is_ready(since, ctx);
        let (at, args) = (at.clone(), args.clone());
        let Some((e, b)) = self.extensions.part(&at) else {
            self.extensions.asking = None;
            return;
        };
        let missing = self.missing(e);
        let before = self.prefs.extensions.get(&e.id);
        let changed = before.is_some_and(|p| !p.allowed.is_empty() && p.print != e.print);
        let print = e.print.clone();
        let mut allowed = None;
        egui::Modal::new(egui::Id::unique("clareza-extension-permission")).show(ctx, |ui| {
            ui.set_width(460.0);
            ui.heading(format!(
                "{}  {}",
                icon::PUZZLE_PIECE,
                t!("ext-allow-title", name = short(&e.manifest.name))
            ));
            if !e.manifest.author.is_empty() {
                let who = short(&e.manifest.author);
                ui.label(dim(t!("ext-by", who = who)));
            }
            if changed {
                ui.add_space(6.0);
                ui.colored_label(theme::warn(), t!("ext-changed"));
            }
            ui.add_space(6.0);
            ui.label(t!("ext-asks-to"));
            for p in &missing {
                ui.add_space(2.0);
                ui.label(format!("•  {}", p.label()));
                ui.indent(p.key(), |ui| ui.label(dim(p.about())));
            }
            ui.add_space(6.0);
            ui.label(dim(t!("ext-allow-note")));
            ui.add_space(4.0);
            // The "yes" is for all of them, not only for the one pressed.
            ui.collapsing(t!("ext-see-scripts"), |ui| {
                egui::ScrollArea::both().max_height(240.0).show(ui, |ui| {
                    for (names, code) in scripts_of(e, b) {
                        ui.label(RichText::new(names).strong());
                        ui.add(egui::Label::new(RichText::new(code).monospace()).extend());
                        ui.add_space(8.0);
                    }
                });
            });
            ui.add_space(10.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_enabled_ui(ready, |ui| {
                    if ui.button(RichText::new(t!("ext-allow")).strong()).clicked() {
                        allowed = Some(true);
                    }
                    if ui.button(t!("cancel")).clicked() {
                        allowed = Some(false);
                    }
                });
            });
        });
        let Some(yes) = allowed else {
            return;
        };
        self.extensions.asking = None;
        if yes {
            self.allow(&at.id, &print, &missing);
            // The script may have changed while the question was open: what was
            // authorized was the previous one.
            self.reload_extensions();
            let part = self.extensions.part(&at);
            if part.is_some_and(|(e, _)| !self.missing(e).is_empty()) {
                self.extensions.asking = Some((at, args, None));
            } else {
                self.run_extension(at, args);
            }
        }
    }

    fn allow(&mut self, id: &str, print: &str, more: &[Permission]) {
        let p = self.prefs.extensions.entry(id.to_owned()).or_default();
        if p.print != print {
            p.allowed.clear();
            p.own = false;
            print.clone_into(&mut p.print);
        }
        p.allowed.extend(more);
        p.allowed.sort_unstable();
        p.allowed.dedup();
    }

    /// What each extension may do as it is in the folder now.
    fn allowed_now(&self) -> BTreeMap<String, prefs::Extension> {
        let same = |e: &&Extension| {
            let p = self.prefs.extensions.get(&e.id);
            p.is_some_and(|p| p.print == e.print)
        };
        (self.extensions.found.extensions.iter().filter(same))
            .map(|e| (e.id.clone(), self.prefs.extensions[&e.id].clone()))
            .collect()
    }

    /// The user has just changed this extension here: it may still do what it
    /// could `before`. What it now asks for as well also reaches the scripts
    /// that were already in it, so only one made here gets it without asking.
    fn keep_allowed(&mut self, id: &str, before: &prefs::Extension) {
        let Some(e) = self.extensions.found.get(id) else {
            return;
        };
        let (print, mut may) = (e.print.clone(), e.manifest.permissions.clone());
        may.retain(|p| before.own || before.allowed.contains(p));
        self.allow(id, &print, &may);
        if let Some(p) = self.prefs.extensions.get_mut(id) {
            p.own = before.own;
        }
    }

    // ------------------------------------------------------------- manage

    pub(super) fn extensions_window(&mut self, ctx: &egui::Context) {
        if !self.extensions.open {
            return;
        }
        let mut open = true;
        let mut act = None;
        let found = std::mem::take(&mut self.extensions.found);
        egui::Window::new(format!(
            "{}  {}",
            icon::PUZZLE_PIECE,
            t!("ribbon-extensions")
        ))
        .id(egui::Id::unique("clareza-extensions"))
        .open(&mut open)
        .collapsible(false)
        .default_size([560.0, 460.0])
        .min_size([380.0, 240.0])
        .default_pos(ctx.content_rect().center() - vec2(280.0, 230.0))
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                if ui
                    .button(format!("{}  {}", icon::FOLDER_OPEN, t!("ext-open-folder")))
                    .clicked()
                {
                    act = Some(Act::Folder);
                }
                ui.label(dim(t!("ext-install-tip")));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let has = found.get(example_name()).is_some();
                    if ui
                        .add_enabled(!has, egui::Button::new(t!("ext-make-example")))
                        .on_hover_text(t!("ext-make-example-tip"))
                        .on_disabled_hover_text(t!("ext-has-example"))
                        .clicked()
                    {
                        act = Some(Act::Example);
                    }
                });
            });
            if let Some(e) = &self.extensions.error {
                ui.colored_label(theme::error(), e);
            }
            ui.separator();
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    if found == Found::default() {
                        ui.label(t!("ext-none"));
                    }
                    for e in &found.extensions {
                        ui.push_id(&e.id, |ui| self.extension_row(ui, e, &mut act));
                        ui.separator();
                    }
                    broken_rows(ui, &found.broken);
                    loose_rows(ui, &found.loose, &mut act);
                });
        });
        self.extensions.found = found;
        self.extensions.open = open;
        match act {
            Some(Act::Folder) => self.open_extensions_folder(),
            Some(Act::Example) => self.create_example(),
            Some(Act::Edit(at)) => self.edit_extension(&at),
            Some(Act::Remove(at)) => self.remove_extension_button(&at),
            Some(Act::Load(path)) => self.load_script_from(&path),
            None => {}
        }
    }

    fn extension_row(&mut self, ui: &mut Ui, e: &Extension, act: &mut Option<Act>) {
        let m = &e.manifest;
        let missing = self.missing(e);
        ui.horizontal_wrapped(|ui| {
            let mut on = self.is_on(&e.id);
            if ui
                .checkbox(&mut on, RichText::new(short(&m.name)).strong())
                .on_hover_text(t!("ext-toggle-tip"))
                .changed()
            {
                self.prefs.extensions.entry(e.id.clone()).or_default().off = !on;
            }
            if !m.version.is_empty() {
                ui.label(dim(short(&m.version)));
            }
            if !m.author.is_empty() {
                ui.label(dim(t!("ext-by", who = short(&m.author))));
            }
        });
        ui.indent("about", |ui| {
            if !m.about.is_empty() {
                ui.label(&m.about);
            }
            ui.horizontal_wrapped(|ui| {
                let names: Vec<_> = m.permissions.iter().map(|p| p.label()).collect();
                let text = match (names.is_empty(), missing.is_empty()) {
                    (true, _) => t!("ext-only-reads").to_owned(),
                    (_, true) => t!("ext-allowed", what = names.join("; ").to_lowercase()),
                    (_, false) => t!("ext-will-ask", what = names.join("; ").to_lowercase()),
                };
                ui.label(dim(text));
                if !names.is_empty()
                    && missing.is_empty()
                    && ui.small_button(t!("ext-withdraw")).clicked()
                    && let Some(p) = self.prefs.extensions.get_mut(&e.id)
                {
                    p.allowed.clear();
                    p.own = false;
                    // Its open windows end on their own (`poll_lives`).
                    let ran = self.extensions.ran.as_ref();
                    if ran.is_some_and(|r| r.at.id == e.id)
                        && self.script.runs(&self.project.work, By::Extension)
                    {
                        self.script.stop();
                    }
                }
            });
            for (kind, b) in m.all() {
                self.part_row(ui, e, kind, b, act);
            }
            icon_problems(ui, e);
            if m.all().next().is_none() {
                ui.label(dim(t!("ext-empty")));
            }
        });
    }

    fn part_row(
        &mut self,
        ui: &mut Ui,
        e: &Extension,
        kind: Kind,
        b: &Part,
        act: &mut Option<Act>,
    ) {
        let at = At::new(e, kind, b);
        if self.extensions.removing.as_ref() == Some(&at) {
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(theme::warn(), t!("ext-delete-ask", name = short(&b.name)));
                if ui.small_button(t!("delete")).clicked() {
                    *act = Some(Act::Remove(at));
                }
                if ui.small_button(t!("cancel")).clicked() {
                    self.extensions.removing = None;
                }
            });
            return;
        }
        let mark = self.extensions.mark(e, &b.icon, &b.icon_dark);
        ui.horizontal(|ui| {
            let r = ui.label(format!("{}  {}", mark.text(), short(&b.name)));
            mark.on_label(ui, &r);
            r.on_hover_text(if b.about.is_empty() {
                &b.script
            } else {
                &b.about
            });
            let places = match kind {
                Kind::Panel => t!("ext-at-panel").to_owned(),
                Kind::Section if b.classes.is_empty() => t!("ext-at-properties").to_owned(),
                Kind::Section => t!("ext-at-properties-of", classes = b.classes.join(", ")),
                Kind::Check => t!("ext-at-checks").to_owned(),
                Kind::Button => match (
                    b.places.contains(&Place::Tab),
                    b.places.contains(&Place::Menu),
                ) {
                    (true, true) => t!("ext-at-both"),
                    (true, false) => t!("ext-at-tab"),
                    (false, true) => t!("ext-at-menu"),
                    (false, false) => t!("ext-at-none"),
                }
                .to_owned(),
            };
            ui.label(dim(places));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.small_button(t!("ext-delete-dialog")).clicked() {
                    self.extensions.removing = Some(at.clone());
                }
                if ui
                    .small_button(t!("edit"))
                    .on_hover_text(t!("ext-edit-tip"))
                    .clicked()
                {
                    *act = Some(Act::Edit(at.clone()));
                }
            });
        });
    }

    fn edit_extension(&mut self, at: &At) {
        let Some((e, b)) = self.extensions.part(at) else {
            return;
        };
        match e.code(b) {
            Ok(code) => {
                let origin = (e.manifest.name.clone(), at.kind, b.clone());
                self.put_script(code.text, short(&b.name));
                self.script.origin = Some(origin);
                self.extensions.error = None;
            }
            Err(e) => self.extensions.error = Some(t!("ext-open-failed", e = e)),
        }
    }

    fn load_script_from(&mut self, path: &Path) {
        match extensions::read_text(path) {
            Ok(code) => {
                self.put_script(code, file_name(path));
                self.extensions.error = None;
            }
            Err(e) => self.extensions.error = Some(t!("ext-open-failed", e = e)),
        }
    }

    fn remove_extension_button(&mut self, at: &At) {
        self.extensions.removing = None;
        // Whether it is authorized is about what is in the folder now.
        self.reload_extensions();
        let Some((e, _)) = self.extensions.part(at) else {
            return;
        };
        let before = self.allowed_now().remove(&at.id);
        let done = extensions::remove_part(e, at.kind, &at.name);
        self.extensions.error = (done.err()).map(|e| t!("ext-delete-failed", e = e));
        self.reload_extensions();
        if let Some(before) = before {
            self.keep_allowed(&at.id, &before);
        }
    }

    /// A small extension that shows everything that can be added.
    fn create_example(&mut self) {
        let made = folder()
            .ok_or_else(|| t!("ext-no-user-folder").to_owned())
            .and_then(|d| extensions::create(&d, example_name(), &example_files()));
        self.extensions.error = (made.err()).map(|e| t!("ext-create-failed", e = e));
        self.reload_extensions();
    }

    // ----------------------------------------------------- save to extension

    /// Opens the window for saving this script to an extension.
    pub(super) fn save_as_button(&mut self, code: String, title: Option<String>) {
        let origin = self.script.origin.as_ref().filter(|_| title.is_none());
        let new = NewPart {
            kind: origin.map_or(Kind::Button, |(_, k, _)| *k),
            extension: origin.map_or(mine(), |(e, ..)| e).to_owned(),
            name: (origin.map(|(.., b)| b.name.clone()))
                .or(title)
                .unwrap_or_default(),
            about: origin.map_or_else(String::new, |(.., b)| b.about.clone()),
            icon: origin.map_or_else(|| "code".into(), |(.., b)| b.icon.clone()),
            image: None,
            group: origin.map_or_else(String::new, |(.., b)| b.group.clone()),
            menu: origin.map_or_else(String::new, |(.., b)| b.menu.clone()),
            places: Vec::new(),
            selection: match origin {
                Some((_, Kind::Panel, b)) => b.selection,
                _ => cites(&code, "selected"),
            },
            classes: Vec::new(),
            permissions: needs(&code),
            code,
        };
        let mark = origin.and_then(|(e, _, b)| {
            let mut all = self.extensions.found.extensions.iter();
            let e = all.find(|x| x.manifest.name == *e)?;
            let mark = self.extensions.mark(e, &b.icon, &b.icon_dark);
            matches!(mark, Mark::Image { .. }).then_some(mark)
        });
        let button = origin.filter(|(_, k, _)| *k == Kind::Button);
        let has = |p| button.is_some_and(|(.., b)| b.places.contains(&p));
        let classes = origin.map_or_else(String::new, |(.., b)| b.classes.join(", "));
        self.extensions.form = Some(Form {
            new,
            tab: button.is_none() || has(Place::Tab),
            menu: has(Place::Menu),
            classes,
            mark,
            error: None,
        });
    }

    pub(super) fn save_button_dialog(&mut self, ctx: &egui::Context) {
        let Some(form) = &mut self.extensions.form else {
            return;
        };
        let found = &self.extensions.found;
        let mut done = None;
        let mut pick = false;
        let modal = egui::Modal::new(egui::Id::unique("clareza-save-button"));
        let response = modal.show(ctx, |ui| {
            ui.set_width(460.0);
            ui.heading(format!("{}  {}", icon::PUZZLE_PIECE, t!("ext-save-title")));
            ui.add_space(6.0);
            pick = form.fields(ui, found);
            ui.add_space(10.0);
            let new = &form.new;
            let ready = !new.name.trim().is_empty()
                && !new.extension.trim().is_empty()
                && (form.tab || form.menu || new.kind != Kind::Button);
            let replaces = has_part(found, &new.extension, new.kind, &new.name);
            if replaces {
                let text = format!("{}  {}", icon::WARNING, t!("ext-replaces"));
                ui.colored_label(theme::warn(), text);
            }
            if let Some(e) = &form.error {
                ui.colored_label(theme::error(), e);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let text = if replaces {
                    t!("ext-replace")
                } else {
                    t!("save")
                };
                let save = egui::Button::new(RichText::new(text).strong());
                if ui.add_enabled(ready, save).clicked() {
                    done = Some(true);
                }
                if ui.button(t!("cancel")).clicked() {
                    done = Some(false);
                }
            });
        });
        match done {
            Some(true) => self.save_button_now(),
            Some(false) => self.extensions.form = None,
            None if response.should_close() => self.extensions.form = None,
            None if pick => self.pick_icon(),
            None => {}
        }
    }

    /// An image of this computer, which goes to the folder when it is saved.
    fn pick_icon(&mut self) {
        let dialog = self.file_dialog().set_title(t!("ext-icon-pick"));
        let picked = dialog.add_filter("PNG", &["png"]).pick_file();
        if let (Some(form), Some(path)) = (&mut self.extensions.form, picked) {
            form.set_image(path);
        }
    }

    fn save_button_now(&mut self) {
        let Some(mut form) = self.extensions.form.take() else {
            return;
        };
        form.new.places = [(form.tab, Place::Tab), (form.menu, Place::Menu)]
            .into_iter()
            .filter_map(|(on, p)| on.then_some(p))
            .collect();
        form.new.classes = match form.new.kind {
            Kind::Section => (form.classes.split(','))
                .map(|c| c.trim().to_owned())
                .filter(|c| !c.is_empty())
                .collect(),
            _ => Vec::new(),
        };
        form.new.selection &= form.new.kind == Kind::Panel;
        if form.new.kind == Kind::Check {
            form.new.permissions.clear();
        }
        // Someone else's extension still needs authorization, and one that
        // changed in the folder too.
        self.reload_extensions();
        let mut before = self.allowed_now();
        let saved = folder()
            .ok_or_else(|| t!("ext-no-user-folder").to_owned())
            .and_then(|d| extensions::save_part(&d, &form.new));
        match saved {
            Err(e) => {
                form.error = Some(t!("ext-save-failed", e = e));
                self.extensions.form = Some(form);
            }
            Ok(s) => {
                self.reload_extensions();
                let made = s.created.then(|| prefs::Extension {
                    own: true,
                    ..Default::default()
                });
                if let Some(before) = made.or(before.remove(&s.id)) {
                    self.keep_allowed(&s.id, &before);
                }
                if form.new.kind == Kind::Check {
                    self.open_pane(Pane::Checks);
                } else {
                    let e = self.extensions.found.get(&s.id);
                    self.extensions.tab = e.map_or_else(String::new, tab_of);
                    self.ribbon_tab = match self.extensions.tab.is_empty() {
                        true => RibbonTab::Extensions,
                        false => RibbonTab::Own,
                    };
                }
                self.script
                    .saved_as(t!("saved-in", name = form.new.extension.trim()));
                self.edit
                    .set_notice(t!("ext-saved-notice", name = form.new.name.trim()));
                if form.new.kind == Kind::Panel {
                    let name = form.new.name.trim();
                    self.open_pane(Pane::Extension(ExtPane::new(&s.id, name)));
                }
            }
        }
    }
}

/// What the user asked to do in the manager.
enum Act {
    Folder,
    Example,
    Edit(At),
    Remove(At),
    Load(PathBuf),
}

/// Icons that are not shown, and why: the extension works without them.
fn icon_problems(ui: &mut Ui, e: &Extension) {
    let say = |ui: &mut Ui, why: &str| {
        let text = format!("{}  {}", icon::WARNING, t!("ext-icon-out", why = why));
        ui.add(egui::Label::new(RichText::new(text).color(theme::warn())).wrap());
    };
    for why in e.images.values().filter_map(|i| i.as_ref().err()) {
        say(ui, why);
    }
    let parts = e.manifest.all().map(|(_, p)| &p.icon);
    let menus = e.manifest.menus.iter().map(|m| &m.icon);
    for name in parts.chain(menus) {
        let is_name = !name.is_empty() && !extensions::is_image(name);
        if is_name && mark::glyph(name).is_none() {
            say(ui, &t!("ext-icon-unknown", name = short(name)));
        }
    }
}

fn broken_rows(ui: &mut Ui, broken: &[Broken]) {
    if broken.is_empty() {
        return;
    }
    ui.strong(t!("ext-unusable"));
    for b in broken {
        let text = format!("{}  {}: {}.", icon::WARNING, b.id, b.error);
        ui.add(egui::Label::new(RichText::new(text).color(theme::warn())).wrap());
    }
    ui.separator();
}

fn loose_rows(ui: &mut Ui, loose: &[PathBuf], act: &mut Option<Act>) {
    if loose.is_empty() {
        return;
    }
    ui.strong(t!("ext-loose"));
    for path in loose {
        ui.horizontal(|ui| {
            ui.label(format!("{}  {}", icon::CODE, file_name(path)));
            if ui
                .small_button(t!("open"))
                .on_hover_text(t!("ext-open-tip"))
                .clicked()
            {
                *act = Some(Act::Load(path.clone()));
            }
        });
    }
}

impl Form {
    fn set_image(&mut self, path: PathBuf) {
        match extensions::read_icon(&path) {
            Ok(image) => {
                let one = Picture::new(Arc::new(image));
                self.mark = Some(Mark::Image {
                    light: one.clone(),
                    dark: one,
                });
                self.new.icon = file_name(&path);
                self.new.image = Some(path);
                self.error = None;
            }
            Err(e) => self.error = Some(e),
        }
    }

    /// True: the person wants to choose an image.
    fn fields(&mut self, ui: &mut Ui, found: &Found) -> bool {
        let mut pick = false;
        let new = &mut self.new;
        egui::Grid::new("save-button")
            .num_columns(2)
            .spacing([12.0, 8.0])
            .show(ui, |ui| {
                ui.label(t!("type"));
                ui.horizontal(|ui| {
                    for (kind, tip) in [
                        (Kind::Button, t!("ext-kind-button-tip")),
                        (Kind::Panel, t!("ext-kind-panel-tip")),
                        (Kind::Section, t!("ext-kind-section-tip")),
                        (Kind::Check, t!("ext-kind-check-tip")),
                    ] {
                        ui.radio_value(&mut new.kind, kind, kind.label())
                            .on_hover_text(tip);
                    }
                });
                ui.end_row();

                ui.label(t!("name"));
                ui.add(
                    egui::TextEdit::singleline(&mut new.name)
                        .hint_text(match new.kind {
                            Kind::Button => t!("ext-name-button"),
                            Kind::Panel => t!("ext-name-panel"),
                            Kind::Section => t!("ext-name-section"),
                            Kind::Check => t!("ext-name-check"),
                        })
                        .desired_width(320.0),
                );
                ui.end_row();

                ui.label(t!("ext-one")).on_hover_text(t!("ext-group-tip"));
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut new.extension).desired_width(286.0));
                    ui.menu_button(icon::CARET_DOWN, |ui| {
                        for e in &found.extensions {
                            if ui.button(&e.manifest.name).clicked() {
                                new.extension.clone_from(&e.manifest.name);
                            }
                        }
                        if found.get(mine()).is_none() && ui.button(mine()).clicked() {
                            mine().clone_into(&mut new.extension);
                        }
                    });
                });
                ui.end_row();

                ui.label(t!("description"));
                ui.add(
                    egui::TextEdit::singleline(&mut new.about)
                        .hint_text(t!("ext-about-hint"))
                        .desired_width(320.0),
                );
                ui.end_row();

                // The others have only the title.
                if matches!(new.kind, Kind::Button | Kind::Panel) {
                    ui.label(t!("ext-icon"));
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing = vec2(2.0, 2.0);
                        for row in ICONS.chunks(10) {
                            ui.horizontal(|ui| {
                                for name in row {
                                    let glyph = mark::glyph(name).unwrap_or_default();
                                    let text = RichText::new(glyph).size(18.0);
                                    let b = egui::Button::selectable(new.icon == *name, text);
                                    if ui.add_sized([31.0, 26.0], b).clicked() {
                                        (*name).clone_into(&mut new.icon);
                                        (new.image, self.mark) = (None, None);
                                    }
                                }
                            });
                        }
                        ui.add_space(2.0);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            let known = mark::glyph(&new.icon);
                            let mark = (self.mark.clone())
                                .unwrap_or_else(|| known.map_or_else(Mark::default, Mark::Glyph));
                            let (room, _) =
                                ui.allocate_exact_size(vec2(24.0, 24.0), egui::Sense::hover());
                            match &mark {
                                Mark::Glyph(g) => {
                                    ui.painter().text(
                                        room.center(),
                                        egui::Align2::CENTER_CENTER,
                                        g,
                                        egui::FontId::proportional(18.0),
                                        theme::text(),
                                    );
                                }
                                Mark::Image { .. } => {
                                    mark.paint(ui.painter(), room.center(), 22.0, true);
                                }
                            }
                            let wrong = known.is_none() && self.mark.is_none();
                            let wrong = wrong && !new.icon.is_empty();
                            let mut field = egui::TextEdit::singleline(&mut new.icon)
                                .hint_text(t!("ext-icon-name"))
                                .desired_width(170.0);
                            if wrong {
                                field = field.text_color(theme::warn());
                            }
                            let r = ui.add(field).on_hover_text(t!("ext-icon-name-tip"));
                            if r.changed() {
                                (new.image, self.mark) = (None, None);
                            }
                            let image = format!("{}  {}", icon::IMAGE, t!("ext-icon-image"));
                            pick = (ui.button(image))
                                .on_hover_text(t!("ext-icon-image-tip"))
                                .clicked();
                        });
                    });
                    ui.end_row();
                }

                match new.kind {
                    Kind::Panel => {
                        ui.label(t!("ext-updates"));
                        ui.checkbox(&mut new.selection, t!("ext-on-selection"));
                        ui.end_row();
                    }
                    Kind::Section => {
                        ui.label(t!("ext-classes"));
                        ui.add(
                            egui::TextEdit::singleline(&mut self.classes)
                                .hint_text(t!("ext-classes-hint"))
                                .desired_width(320.0),
                        );
                        ui.end_row();
                    }
                    Kind::Button | Kind::Check => {}
                }

                if new.kind == Kind::Button {
                    ui.label(t!("ext-where"));
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut self.tab, t!("ext-tab"));
                        ui.checkbox(&mut self.menu, t!("ext-menu"))
                            .on_hover_text(t!("ext-menu-tip"));
                    });
                    ui.end_row();
                }

                if new.kind == Kind::Panel || (new.kind == Kind::Button && self.tab) {
                    ui.label(t!("ext-group"));
                    ui.add(
                        egui::TextEdit::singleline(&mut new.group)
                            .hint_text(&new.extension)
                            .desired_width(320.0),
                    );
                    ui.end_row();
                    ui.label(t!("ext-in-menu"));
                    ui.add(
                        egui::TextEdit::singleline(&mut new.menu)
                            .hint_text(t!("ext-in-menu-hint"))
                            .desired_width(320.0),
                    );
                    ui.end_row();
                }

                // It only queries.
                if new.kind == Kind::Check {
                    return;
                }
                ui.label(t!("ext-may"));
                ui.vertical(|ui| {
                    ui.label(t!("ext-may-read"));
                    for p in Permission::ALL {
                        let mut on = new.permissions.contains(&p);
                        let r = ui.checkbox(&mut on, p.label()).on_hover_text(p.about());
                        if r.changed() {
                            new.permissions.retain(|x| *x != p);
                            if on {
                                new.permissions.push(p);
                            }
                        }
                    }
                    ui.label(dim(t!("ext-may-note")));
                });
                ui.end_row();
            });
        pick
    }
}

#[cfg(test)]
#[path = "extensions_ui_tests.rs"]
mod tests;
