//! "About" window: the name, the version and the copyright, with a page for the
//! license and the credits. The macaw in the name is a hidden button, which
//! swaps the window for the profile of Mara, the mascot.

use std::path::{Path, PathBuf};

use eframe::egui::{
    self, Align, Color32, ColorImage, CursorIcon, Image, Layout, Rect, RichText, Sense, TextFormat,
    TextureHandle, TextureOptions, Ui, Vec2, WidgetInfo, pos2, vec2,
};

use clareza_i18n::{NAME, t};

use super::ClarezaApp;
use super::report_ui::open_file;
use super::welcome_ui::shrink;
use crate::theme;

const CREDITS: &str = include_str!("../../../../CREDITS.md");
const LICENSE: &str = "https://www.gnu.org/licenses/gpl-3.0.html";

/// The names in one section of the credits, without the links. A translator
/// comes after the language: "French: Name".
fn people<'a>(credits: &'a str, section: &str) -> impl Iterator<Item = &'a str> {
    credits
        .lines()
        .skip_while(move |l| !(l.starts_with('#') && l.trim_start_matches(['#', ' ']) == section))
        .skip(1)
        .take_while(|l| !l.starts_with('#'))
        .filter_map(|l| l.strip_prefix("- "))
        .map(|l| l.split(" ([").next().unwrap_or(l).trim())
}

/// The licenses of what others made: next to the program; in an AppImage, at the
/// top of its folders; in the app of macOS, with the resources.
fn third_party() -> Option<PathBuf> {
    let program = std::env::current_exe().ok()?;
    let folders = [(1, ""), (3, ""), (2, "Resources")];
    (folders.into_iter())
        .filter_map(|(up, inside)| Some(program.ancestors().nth(up)?.join(inside)))
        .map(|f| f.join("THIRD-PARTY.txt"))
        .find(|f| f.is_file())
}

#[derive(Clone, Copy, Default, PartialEq)]
enum Page {
    #[default]
    Program,
    License,
    Mara,
}

#[derive(Clone, Copy, PartialEq)]
enum Picture {
    Name,
    Mara,
}

impl Picture {
    fn png(self, dark: bool) -> &'static [u8] {
        match (self, dark) {
            (Self::Name, false) => {
                include_bytes!("../../../../images/clareza/png/clareza-logotype-light.png")
            }
            (Self::Name, true) => {
                include_bytes!("../../../../images/clareza/png/clareza-logotype-dark.png")
            }
            (Self::Mara, false) => {
                include_bytes!("../../../../images/clareza/png/clareza-mara-light.png")
            }
            (Self::Mara, true) => {
                include_bytes!("../../../../images/clareza/png/clareza-mara-dark.png")
            }
        }
    }

    /// Width in the window, in points.
    fn width(self) -> f32 {
        match self {
            Self::Name => 300.0,
            Self::Mara => 223.0,
        }
    }
}

/// Where the macaw sits inside the name, as a fraction of the drawing.
const BIRD: Rect = Rect {
    min: pos2(0.398, 0.275),
    max: pos2(0.543, 0.95),
};

#[derive(Default)]
pub(super) struct About {
    pub(super) open: bool,
    page: Page,
    third_party: Option<PathBuf>,
    /// The drawing on display, which theme it is for and its width in pixels.
    drawn: Option<((Picture, bool, usize), TextureHandle)>,
}

impl About {
    fn picture(&mut self, ui: &Ui, what: Picture, dark: bool) -> Option<(TextureHandle, Vec2)> {
        let pixels = (what.width() * ui.ctx().pixels_per_point()).round() as usize;
        let key = (what, dark, pixels);
        if (self.drawn.as_ref()).is_none_or(|(k, _)| *k != key) {
            let (w, h, rgba) = clareza_core::session::decode_image(what.png(dark))?;
            let full = ColorImage::from_rgba_unmultiplied([w, h], &rgba);
            let small = shrink(&full, pixels);
            let texture = (ui.ctx()).load_texture("about", small, TextureOptions::LINEAR);
            self.drawn = Some((key, texture));
        }
        let (_, texture) = self.drawn.as_ref()?;
        let [w, h] = texture.resolution();
        let size = vec2(what.width(), what.width() * h as f32 / w as f32);
        Some((texture.clone(), size))
    }

    fn program(&mut self, ui: &mut Ui, dark: bool) {
        ui.add_space(18.0);
        if let Some((t, size)) = self.picture(ui, Picture::Name, dark) {
            let name = ui.add(Image::new((t.id(), size)).alt_text(NAME)).rect;
            let bird = Rect::from_min_max(
                name.min + BIRD.min.to_vec2() * size,
                name.min + BIRD.max.to_vec2() * size,
            );
            let bird = ui
                .interact(bird, ui.scope_id().with("mara"), Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand);
            bird.widget_info(|| WidgetInfo::labeled(egui::Role::Button, true, t!("about-mara")));
            if bird.clicked() {
                self.page = Page::Mara;
            }
        }
        ui.add_space(14.0);
        title(
            ui,
            &t!("about-version", version = env!("CARGO_PKG_VERSION")),
        );
        dim(ui, t!("about-tagline"));
        ui.add_space(10.0);
        let author = people(CREDITS, "Author and maintainer")
            .next()
            .unwrap_or_default();
        dim(ui, &t!("about-copyright", author = author));
        ui.add_space(14.0);
    }

    fn license(&self, ui: &mut Ui) {
        ui.add_space(4.0);
        title(ui, t!("about-license"));
        ui.add_space(8.0);
        ui.label(t!("about-free"));
        ui.add_space(6.0);
        ui.label(t!("about-no-warranty"));
        ui.add_space(6.0);
        if ui.link(t!("about-read-license")).clicked() {
            open_file(Path::new(LICENSE));
        }
        if let Some(file) = &self.third_party
            && ui.link(t!("about-third-party")).clicked()
        {
            open_file(file);
        }
        ui.add_space(12.0);
        egui::ScrollArea::vertical()
            .max_height(220.0)
            .show(ui, |ui| {
                for (label, section) in [
                    (t!("about-author"), "Author and maintainer"),
                    (t!("about-code"), "Code"),
                    (t!("about-translations"), "Translations"),
                    (t!("about-documentation"), "Documentation"),
                ] {
                    let mut names = people(CREDITS, section).peekable();
                    if names.peek().is_some() {
                        dim(ui, label);
                        for name in names {
                            ui.label(name);
                        }
                        ui.add_space(8.0);
                    }
                }
            });
    }

    fn mascot(&mut self, ui: &mut Ui, dark: bool) {
        ui.add_space(14.0);
        if let Some((t, size)) = self.picture(ui, Picture::Mara, dark) {
            ui.add(Image::new((t.id(), size)).alt_text(t!("about-mara-picture")));
        }
        ui.add_space(12.0);
        title(ui, t!("about-mara"));
        motto(ui);
        ui.add_space(6.0);
        dim(ui, t!("about-mara-birth"));
        let mut species = egui::text::LayoutJob::default();
        let font = egui::TextStyle::Body.resolve(ui.style());
        for (text, italics) in [
            (t!("about-mara-species"), false),
            (" (", false),
            ("Anodorhynchus hyacinthinus", true),
            (")", false),
        ] {
            let format = TextFormat {
                font_id: font.clone(),
                color: theme::text_dim(),
                italics,
                ..Default::default()
            };
            species.append(text, 0.0, format);
        }
        ui.label(species);
        ui.add_space(14.0);
    }
}

/// What the letters of Mara stand for: stays in English in any language.
fn motto(ui: &mut Ui) {
    let font = egui::TextStyle::Body.resolve(ui.style());
    let line = |rest: Color32| {
        let mut job = egui::text::LayoutJob::default();
        for (initial, word) in [
            ("M", "odel "),
            ("A", "nalysis, "),
            ("R", "eview & "),
            ("A", "udit"),
        ] {
            job.append(
                initial,
                0.0,
                TextFormat::simple(font.clone(), theme::accent_text()),
            );
            job.append(word, 0.0, TextFormat::simple(font.clone(), rest));
        }
        job
    };
    let at = ui.label(line(theme::text())).rect.min;
    // The program's font has no bold: the initials are drawn again, slightly to
    // the side.
    let again = ui.painter().layout_job(line(Color32::TRANSPARENT));
    ui.painter()
        .galley(at + vec2(0.6, 0.0), again, theme::accent_text());
}

fn title(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).size(15.0).color(theme::strong()));
}

fn dim(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).color(theme::text_dim()));
}

impl ClarezaApp {
    pub(super) fn about_window(&mut self, ctx: &egui::Context) {
        if !self.about.open {
            return;
        }
        let dark = theme::is_dark(self.prefs.view.colors.base);
        let about = &mut self.about;
        let page = about.page;
        let mut close = false;
        let modal = egui::Modal::new(egui::Id::unique("clareza-about")).show(ctx, |ui| {
            ui.set_width(380.0);
            match page {
                Page::Program => {
                    ui.vertical_centered(|ui| about.program(ui, dark));
                }
                Page::License => about.license(ui),
                Page::Mara => {
                    ui.vertical_centered(|ui| about.mascot(ui, dark));
                }
            }
            // Height of one line: without this, the window does not shrink when
            // coming back from a taller page.
            let row = vec2(ui.available_width(), ui.spacing().interact_size.y);
            ui.allocate_ui_with_layout(row, Layout::right_to_left(Align::Center), |ui| {
                close = ui.button(t!("close")).clicked();
                if page == Page::Program {
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        if ui.button(t!("about-license")).clicked() {
                            about.third_party = third_party();
                            about.page = Page::License;
                        }
                    });
                }
            });
        });
        if close || modal.should_close() {
            if page != Page::Program {
                // From another page, goes back to the program.
                about.page = Page::Program;
            } else {
                *about = About::default();
            }
        }
    }
}

#[cfg(test)]
#[path = "about_ui_tests.rs"]
mod tests;
