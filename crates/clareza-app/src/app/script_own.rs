//! What a script has only in the window: the files that the user chooses, and
//! the settings and the images of its extension.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;

use clareza_core::actions::Export;
use clareza_core::chosen::{self, READ, ToRead, ToWrite, WRITE};
use clareza_core::extensions::{Home, LOAD_SETTINGS, SAVE_SETTINGS};
use clareza_core::locate::same_file;
use clareza_core::work::By;
use clareza_i18n::t;
use clareza_script::PICTURE;
use eframe::egui::{self, Color32, Mesh, Pos2, Shape, TextureHandle, TextureOptions, pos2};
use serde_json::{Value, json};

use super::ClarezaApp;
use super::script_ui::{Reply, Running};
use crate::file_dialog::FileDialog;
use crate::mark::{Picture, fit};

/// Of all the images of a script, in millions of pixels.
const MAX_PIXELS: usize = 64;
/// How many times in a row the user can give up on choosing before the script
/// hears an error: one that insisted would leave no way out of the dialogs.
const MAX_CANCELED: u32 = 3;

/// The functions that scripts see, besides those of the program.
pub(super) const NAMES: [&str; 4] = [READ, WRITE, LOAD_SETTINGS, SAVE_SETTINGS];

/// Answered at any moment, even by a panel.
pub(super) fn is_free(name: &str) -> bool {
    [LOAD_SETTINGS, PICTURE].contains(&name)
}

/// Only when the user did something.
pub(super) fn is_act(name: &str) -> bool {
    [READ, WRITE, SAVE_SETTINGS].contains(&name)
}

struct Loaded {
    picture: Arc<Picture>,
    texture: Option<TextureHandle>,
}

/// What belongs to a script while it runs.
#[derive(Default)]
pub(super) struct Own {
    /// Of an extension that is already saved.
    home: Option<Home>,
    pictures: Mutex<BTreeMap<String, Loaded>>,
}

impl Own {
    pub fn new(home: Option<Home>) -> Arc<Self> {
        Arc::new(Self {
            home,
            pictures: Mutex::default(),
        })
    }

    /// The answer to what [`is_free`].
    pub fn answer(&self, name: &str, args: &Value) -> Option<Reply> {
        match name {
            LOAD_SETTINGS => {
                let saved = self.home.as_ref().map(Home::load_settings);
                Some(Ok(saved.unwrap_or_else(|| json!({}))))
            }
            PICTURE => Some(self.picture(args.as_str().unwrap_or_default())),
            _ => None,
        }
    }

    fn save(&self, args: &Value) -> Reply {
        let home = self.home.as_ref().ok_or(t!("settings-only-extension"))?;
        home.save_settings(args)?;
        Ok(Value::Null)
    }

    /// Reads an image of the folder, once. Gives its size.
    fn picture(&self, file: &str) -> Reply {
        let home = self.home.as_ref().ok_or(t!("picture-only-extension"))?;
        let mut all = self.pictures.lock().unwrap_or_else(PoisonError::into_inner);
        if !all.contains_key(file) {
            let image = Arc::new(home.picture(file)?);
            let size = |p: &Picture| p.image.width * p.image.height;
            let picture = Picture::new(image);
            let used: usize = all.values().map(|l| size(&l.picture)).sum();
            if used + size(&picture) > MAX_PIXELS * 1_000_000 {
                return Err(t!("picture-many", n = MAX_PIXELS));
            }
            let texture = None;
            all.insert(file.to_owned(), Loaded { picture, texture });
        }
        let image = &all[file].picture.image;
        Ok(json!([image.width, image.height]))
    }

    /// The image in these corners: the first one of the image, and around it.
    pub fn draw(
        &self,
        ctx: &egui::Context,
        file: &str,
        corners: [Pos2; 4],
        tint: Color32,
    ) -> Option<Shape> {
        let mut all = self.pictures.lock().unwrap_or_else(PoisonError::into_inner);
        let loaded = all.get_mut(file)?;
        let texture = loaded.texture.get_or_insert_with(|| {
            let image = &loaded.picture.image;
            let most = ctx.input(|i| i.max_texture_side);
            let image = fit(image, image.width.max(image.height).min(most));
            ctx.load_texture("script-picture", image, TextureOptions::LINEAR)
        });
        let mut mesh = Mesh::with_texture(texture.id());
        let whole = [
            pos2(0.0, 0.0),
            pos2(1.0, 0.0),
            pos2(1.0, 1.0),
            pos2(0.0, 1.0),
        ];
        for (pos, uv) in corners.into_iter().zip(whole) {
            let color = tint;
            mesh.vertices.push(egui::epaint::Vertex { pos, uv, color });
        }
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(0, 2, 3);
        Some(mesh.into())
    }
}

impl ClarezaApp {
    /// Answers what [`is_act`].
    pub(super) fn answer_own(&mut self, running: &mut Running, name: &str, args: &Value) -> Reply {
        if name == SAVE_SETTINGS {
            return running.own.save(args);
        }
        let by = self.project.work.by;
        let owner = match by {
            By::Ai | By::AiScript => return Err(t!("file-ai").into()),
            By::Extension => self.extensions.running_name(),
            By::Script => "Script".to_owned(),
        };
        if running.canceled >= MAX_CANCELED {
            return Err(t!("file-many-canceled").into());
        }
        // The user always sees who asks.
        let dialog = |title: Option<&String>, default: &str, types: &[String]| {
            let title = title.map_or(default, |t| t);
            let dialog = FileDialog::new().set_title(format!("{title} · {owner}"));
            match types.is_empty() {
                true => dialog,
                false => dialog.add_filter(t!("file-kinds"), types),
            }
        };
        let asked = Instant::now();
        let mut choose = |path: Option<PathBuf>| {
            running.paused += asked.elapsed();
            running.canceled = match path {
                Some(_) => 0,
                None => running.canceled + 1,
            };
            path
        };
        if name == READ {
            let ask = ToRead::read(args)?;
            let dialog = dialog(ask.title.as_ref(), t!("file-read-title"), &ask.types);
            return match choose(dialog.pick_file()) {
                Some(path) => ask.open(&path),
                None => Ok(Value::Null),
            };
        }
        let new = ToWrite::read(args)?;
        let types = new.types();
        let mut dialog = dialog(new.title.as_ref(), t!("file-write-title"), &types[..1])
            .set_file_name(new.name.clone());
        for other in &types[1..] {
            dialog = dialog.add_filter(other.to_uppercase(), &[other]);
        }
        let Some(path) = choose(dialog.save_file()) else {
            return Ok(Value::Null);
        };
        let (at, bytes) = new.ready(&path)?;
        if at != path {
            // The system asked about replacing only the name that was typed.
            // It never hears where the folder is.
            let name = at.file_name().unwrap_or_default().to_string_lossy();
            Export::check_new(&at).map_err(|_| t!("act-file-exists", path = name))?;
        }
        let path = at;
        self.check_not_open(&path)?;
        chosen::write(&path, &bytes)
    }

    /// Writing over what is open here would leave the window with something
    /// that no longer exists.
    fn check_not_open(&self, path: &Path) -> Result<(), String> {
        let models = self.project.scene.models.iter().map(|m| &*m.path);
        let ids = self.project.ids.iter().map(|f| &*f.path);
        let mut open = models.chain(ids).chain(self.project.session_path());
        match open.any(|o| same_file(o, path)) {
            true => {
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                Err(t!("file-is-open", name = name))
            }
            false => Ok(()),
        }
    }
}

#[cfg(test)]
#[path = "script_own_tests.rs"]
mod tests;
