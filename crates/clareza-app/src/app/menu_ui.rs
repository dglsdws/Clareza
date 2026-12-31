//! Applications menu of Linux. An AppImage has no installer, so the desktop
//! does not know Clareza: it is not in the menu, its icon is a generic one and
//! `.clz` files do not open with it. Clareza asks once whether to write the files
//! that solve this, only in the person's own folder.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use clareza_i18n::{NAME, t};
use eframe::egui::{self, Align, Layout, RichText, Ui};

use super::ClarezaApp;
use crate::theme;

const ENTRY: &str = include_str!("../../../../installer/linux/clareza.desktop");
const SESSION_TYPE: &str = include_str!("../../../../installer/linux/clareza-mime.xml");
const ICONS: [(u32, &[u8]); 3] = [
    (
        48,
        include_bytes!("../../../../images/clareza/png/clareza-icon-48.png"),
    ),
    (
        128,
        include_bytes!("../../../../images/clareza/png/clareza-icon-128.png"),
    ),
    (
        256,
        include_bytes!("../../../../images/clareza/png/clareza-icon-256.png"),
    ),
];

/// The AppImage this program is running from.
pub(super) fn appimage() -> Option<PathBuf> {
    if !cfg!(target_os = "linux") {
        return None;
    }
    let var = |name| std::env::var_os(name).map(PathBuf::from);
    appimage_of(
        &std::env::current_exe().ok()?,
        &var("APPDIR")?,
        var("APPIMAGE")?,
    )
}

/// What is opened from another AppImage gets the variables of that one.
fn appimage_of(program: &Path, folder: &Path, image: PathBuf) -> Option<PathBuf> {
    // Everything is inside a folder without a name.
    let named = folder.file_name().is_some();
    (named && program.starts_with(folder)).then_some(image)
}

#[derive(Default)]
pub(super) struct Menu {
    started: bool,
    asking: bool,
    entry: Option<Entry>,
}

/// The files of one AppImage in the person's folder (`~/.local/share`).
struct Entry {
    data: PathBuf,
    text: String,
    present: bool,
}

impl Entry {
    fn new(data: PathBuf, image: &Path) -> Option<Self> {
        let text = entry_text(image.to_str()?);
        let present = data.join(DESKTOP).is_file();
        Some(Self {
            data,
            text,
            present,
        })
    }

    /// The AppImage was moved or is another version.
    fn is_old(&self) -> bool {
        self.present
            && fs::read_to_string(self.data.join(DESKTOP)).ok().as_ref() != Some(&self.text)
    }

    fn add(&mut self) -> io::Result<()> {
        let put = |name: &str, bytes: &[u8]| {
            let to = self.data.join(name);
            fs::create_dir_all(to.parent().expect("inside a folder"))?;
            fs::write(to, bytes)
        };
        for (size, png) in ICONS {
            put(&icon(size), png)?;
        }
        put(MIME, SESSION_TYPE.replace("Clareza", NAME).as_bytes())?;
        put(DESKTOP, self.text.as_bytes())?;
        self.present = true;
        self.refresh();
        Ok(())
    }

    fn remove(&mut self) -> io::Result<()> {
        let icons = ICONS.map(|(size, _)| icon(size));
        for name in [DESKTOP, MIME]
            .into_iter()
            .chain(icons.iter().map(|s| &**s))
        {
            match fs::remove_file(self.data.join(name)) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
                // The first one is what puts it in the menu.
                _ => self.present = false,
            }
        }
        self.refresh();
        Ok(())
    }

    /// The desktop keeps an index of the file types. Without these programs it
    /// finds out by itself, later.
    fn refresh(&self) {
        let run = |program: &str, folder: &str| {
            let _ = Command::new(program)
                .arg(self.data.join(folder))
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        };
        run("update-mime-database", "mime");
        run("update-desktop-database", "applications");
    }
}

const DESKTOP: &str = "applications/clareza.desktop";
const MIME: &str = "mime/packages/clareza.xml";

fn icon(size: u32) -> String {
    format!("icons/hicolor/{size}x{size}/apps/clareza.png")
}

fn data_folder() -> Option<PathBuf> {
    let absolute = |name| {
        let path = PathBuf::from(std::env::var_os(name)?);
        path.is_absolute().then_some(path)
    };
    absolute("XDG_DATA_HOME").or_else(|| Some(absolute("HOME")?.join(".local/share")))
}

/// `TryExec` makes the entry vanish from the menu if the AppImage is deleted.
fn entry_text(image: &str) -> String {
    let mut quoted = String::from("\"");
    for c in image.chars() {
        match c {
            '"' | '`' | '$' | '\\' => quoted.extend(['\\', c]),
            '%' => quoted.push_str("%%"),
            c => quoted.push(c),
        }
    }
    quoted.push('"');
    // On top of the quotes of `Exec`, every value has its own escapes.
    let value = |s: &str| {
        (s.replace('\\', "\\\\"))
            .replace('\n', "\\n")
            .replace('\r', "\\r")
            .replace('\t', "\\t")
    };
    let named = ENTRY.replace("Clareza", NAME);
    let lines = named.lines().map(|line| {
        if line.starts_with("Exec=") {
            format!("Exec={} %F\nTryExec={}\n", value(&quoted), value(image))
        } else {
            format!("{line}\n")
        }
    });
    lines.collect()
}

impl ClarezaApp {
    /// Once per opening: asks the first time, and keeps the path current.
    pub(super) fn menu_dialog(&mut self, ctx: &egui::Context) {
        if !self.menu.started {
            self.menu.started = true;
            self.menu.entry = appimage().and_then(|i| Entry::new(data_folder()?, &i));
            let Some(entry) = &mut self.menu.entry else {
                return;
            };
            if entry.is_old() {
                let done = entry.add();
                self.menu_result(done);
            } else {
                self.menu.asking = !entry.present && !self.prefs.menu_asked;
            }
        }
        if !self.menu.asking {
            return;
        }
        let (mut yes, mut no) = (false, false);
        let modal = egui::Modal::new(egui::Id::unique("clareza-menu")).show(ctx, |ui| {
            ui.set_width(420.0);
            ui.heading(t!("window-menu-title"));
            ui.add_space(4.0);
            ui.label(t!("window-menu-about"));
            ui.add_space(6.0);
            ui.label(
                RichText::new(t!("window-menu-note"))
                    .small()
                    .color(theme::text_dim()),
            );
            ui.add_space(8.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                no = ui.button(t!("window-menu-no")).clicked();
                yes = ui
                    .button(RichText::new(t!("window-menu-yes")).strong())
                    .clicked();
            });
        });
        if yes {
            self.set_in_menu(true);
        }
        if yes || no || modal.should_close() {
            self.menu.asking = false;
            self.prefs.menu_asked = true;
        }
    }

    fn set_in_menu(&mut self, on: bool) {
        if let Some(entry) = &mut self.menu.entry {
            let done = if on { entry.add() } else { entry.remove() };
            self.menu_result(done);
        }
    }

    fn menu_result(&mut self, done: io::Result<()>) {
        if let Err(e) = done {
            self.error = Some(t!("window-menu-failed", error = e.to_string()));
        }
    }

    /// Row of the settings; only for an AppImage.
    pub(super) fn menu_setting(&mut self, ui: &mut Ui) {
        let Some(entry) = &self.menu.entry else {
            return;
        };
        let mut on = entry.present;
        ui.add_space(12.0);
        let shown = ui
            .checkbox(&mut on, t!("settings-menu"))
            .on_hover_text(t!("window-menu-about"));
        if shown.changed() {
            self.prefs.menu_asked = true;
            self.set_in_menu(on);
        }
    }
}

#[cfg(test)]
#[path = "menu_ui_tests.rs"]
mod tests;
