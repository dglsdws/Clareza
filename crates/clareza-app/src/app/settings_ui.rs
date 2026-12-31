//! "Settings" window. Each change takes effect immediately and is saved with
//! the program, not with the session.

use std::path::{Path, PathBuf};

use clareza_i18n::{LANGUAGES, t, text};
use clareza_model::{display, parse_number};
use eframe::egui::{self, Color32, RichText, Ui, vec2};
use egui_phosphor::regular as icon;

use super::ClarezaApp;
use super::units_ui::length_drag;
use crate::gpu::Choice;
use crate::prefs::{Checks, Colors, Dates, Decimals, Language, Prefs, View};
use crate::{session, theme};

const FIELD_W: f32 = 270.0;
const LOGO_BOX: egui::Vec2 = vec2(180.0, 64.0);
/// Interface scales offered (Ctrl + and Ctrl − go through others).
const SCALES: [f32; 7] = [0.8, 0.9, 1.0, 1.1, 1.25, 1.5, 1.75];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Page {
    #[default]
    Identity,
    Checks,
    View,
    Navigation,
    Language,
    Units,
    Ai,
    Updates,
}

#[derive(Default)]
pub(super) struct Settings {
    pub open: bool,
    page: Page,
    /// Logo already read: the path and the image, or `None` if it could not be
    /// read.
    logo: Option<(PathBuf, Option<egui::TextureHandle>)>,
    /// What is wrong with the translation under test; `Err`: the folder is not
    /// usable.
    translation: Option<Result<Vec<String>, ()>>,
}

impl Settings {
    pub fn open_identity(&mut self) {
        self.open = true;
        self.page = Page::Identity;
    }

    pub fn open_ai(&mut self) {
        self.open = true;
        self.page = Page::Ai;
    }
}

pub(super) fn load(storage: Option<&dyn eframe::Storage>) -> Prefs {
    storage
        .and_then(|s| s.get_string(Prefs::KEY))
        .map(|t| Prefs::from_json(&t))
        .unwrap_or_default()
}

pub(super) fn save(prefs: &Prefs, storage: &mut dyn eframe::Storage) {
    storage.set_string(Prefs::KEY, prefs.to_json());
}

fn read_logo(path: &Path, ctx: &egui::Context) -> Option<egui::TextureHandle> {
    let (w, h, rgba) = session::decode_image(&std::fs::read(path).ok()?)?;
    let max = ctx.input(|i| i.max_texture_side);
    (w <= max && h <= max).then(|| {
        ctx.load_texture(
            "logo",
            egui::ColorImage::from_rgba_unmultiplied([w, h], &rgba),
            egui::TextureOptions::LINEAR,
        )
    })
}

pub(super) fn grid(ui: &mut Ui, id: &str, add: impl FnOnce(&mut Ui)) {
    egui::Grid::new(id)
        .num_columns(2)
        .spacing(vec2(16.0, 8.0))
        .min_col_width(150.0)
        .show(ui, add);
}

pub(super) fn heading(ui: &mut Ui, title: &str, note: &str) {
    ui.label(RichText::new(title).size(15.0).strong());
    ui.label(RichText::new(note).small().color(theme::text_dim()));
    ui.add_space(8.0);
}

fn mm(ui: &mut Ui, label: &str, tip: &str, v: &mut f32, range: std::ops::RangeInclusive<f32>) {
    ui.label(label);
    ui.add(length_drag(v, "mm").range(range).speed(0.5).max_decimals(1))
        .on_hover_text(tip);
    ui.end_row();
}

fn percent(ui: &mut Ui, label: &str, v: &mut f32, range: std::ops::RangeInclusive<f32>) {
    ui.label(label);
    ui.add(
        egui::Slider::new(v, range)
            .step_by(0.01)
            .custom_formatter(|v, _| format!("{:.0}%", v * 100.0))
            .custom_parser(|t| parse_number(t.trim().trim_end_matches('%')).map(|v| v / 100.0)),
    );
    ui.end_row();
}

/// Resets a page to the default; disabled when it is already there.
fn reset_button(ui: &mut Ui, changed: bool) -> bool {
    ui.add_space(12.0);
    let text = format!(
        "{}  {}",
        icon::ARROW_COUNTER_CLOCKWISE,
        t!("settings-reset")
    );
    ui.add_enabled(changed, egui::Button::new(text))
        .on_hover_text(t!("settings-reset-tip"))
        .clicked()
}

/// Button for a preset theme: sample of the two colors and the name.
fn theme_button(ui: &mut Ui, name: &str, c: Colors, on: bool) -> bool {
    let color = |[r, g, b]: [u8; 3]| Color32::from_rgb(r, g, b);
    let (rect, resp) = ui.allocate_exact_size(vec2(100.0, 48.0), egui::Sense::click());
    super::ribbon::a11y(&resp, name, on, true);
    let radius = egui::CornerRadius::same(theme::RADIUS);
    let p = ui.painter();
    let (sample, label) = rect.split_top_bottom_at_y(rect.top() + 28.0);
    p.rect_filled(sample, radius, color(c.base));
    let bar = egui::Rect::from_min_size(sample.min + vec2(8.0, 10.0), vec2(34.0, 8.0));
    p.rect_filled(bar, egui::CornerRadius::same(3), color(c.accent));
    p.text(
        sample.right_center() - vec2(8.0, 0.0),
        egui::Align2::RIGHT_CENTER,
        "Aa",
        egui::FontId::proportional(13.0),
        theme::ink_on(c.base),
    );
    let (width, line) = if on {
        (2.0, theme::accent())
    } else if resp.hovered() {
        (1.0, theme::text())
    } else {
        (1.0, theme::border())
    };
    let stroke = egui::Stroke::new(width, line);
    p.rect_stroke(sample, radius, stroke, egui::StrokeKind::Outside);
    p.text(
        label.center(),
        egui::Align2::CENTER_CENTER,
        name,
        egui::FontId::proportional(11.5),
        if on {
            theme::strong()
        } else {
            theme::text_dim()
        },
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}

impl ClarezaApp {
    pub(super) fn settings_window(&mut self, ctx: &egui::Context) {
        if !self.settings.open {
            return;
        }
        let mut open = true;
        let screen = ctx.content_rect();
        let height = (screen.height() - 260.0).clamp(220.0, 380.0);
        egui::Window::new(format!("{}  {}", icon::GEAR, t!("settings")))
            .id(egui::Id::unique("clareza-settings"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_pos(screen.center() - vec2(340.0, height / 2.0))
            .show(ctx, |ui| {
                let size = vec2(680.0, height);
                let layout = egui::Layout::left_to_right(egui::Align::TOP);
                ui.allocate_ui_with_layout(size, layout, |ui| {
                    ui.vertical(|ui| {
                        ui.set_width(150.0);
                        ui.set_height(height);
                        for (page, glyph, label) in [
                            (
                                Page::Identity,
                                icon::IDENTIFICATION_CARD,
                                t!("settings-identity"),
                            ),
                            (Page::Checks, icon::CHECK_SQUARE, t!("settings-checks")),
                            (Page::View, icon::PALETTE, t!("settings-view")),
                            (Page::Navigation, icon::MOUSE, t!("settings-navigation")),
                            (Page::Language, icon::TRANSLATE, t!("settings-language")),
                            (Page::Units, icon::RULER, t!("settings-units")),
                            (Page::Ai, icon::PLUGS_CONNECTED, "MCP"),
                            (Page::Updates, icon::DOWNLOAD_SIMPLE, t!("settings-updates")),
                        ] {
                            let on = self.settings.page == page;
                            let text = format!("{glyph}  {label}");
                            let button = egui::Button::selectable(on, text)
                                .min_size(vec2(150.0, 26.0))
                                .right_text("");
                            if ui.add(button).clicked() {
                                self.settings.page = page;
                            }
                        }
                    });
                    ui.separator();
                    ui.vertical(|ui| {
                        ui.set_width(490.0);
                        ui.set_height(height);
                        egui::ScrollArea::vertical()
                            .id_salt(("settings", self.settings.page as u8))
                            .auto_shrink([false, false])
                            .show(ui, |ui| match self.settings.page {
                                Page::Identity => self.identity_page(ui),
                                Page::Checks => self.checks_page(ui),
                                Page::View => self.view_page(ui),
                                Page::Navigation => self.navigation_page(ui),
                                Page::Language => self.language_page(ui),
                                Page::Units => self.units_page(ui),
                                Page::Updates => self.updates_page(ui),
                                Page::Ai => {
                                    heading(ui, "MCP", t!("settings-mcp-note"));
                                    self.ai_page(ui);
                                }
                            });
                    });
                });
            });
        self.settings.open = open;
    }

    fn identity_page(&mut self, ui: &mut Ui) {
        heading(ui, t!("settings-identity"), t!("settings-identity-note"));
        let mut pick = false;
        grid(ui, "settings_identity", |ui| {
            ui.label(t!("settings-your-name"));
            ui.add(
                egui::TextEdit::singleline(&mut self.project.author)
                    .desired_width(FIELD_W)
                    .hint_text(t!("settings-your-name-hint")),
            );
            ui.end_row();
            ui.label(t!("settings-company"));
            ui.add(
                egui::TextEdit::singleline(&mut self.prefs.company)
                    .desired_width(FIELD_W)
                    .hint_text(t!("settings-company-hint")),
            );
            ui.end_row();
            ui.label(t!("settings-logo"));
            ui.vertical(|ui| {
                if let Some(path) = self.prefs.logo.clone() {
                    self.logo_preview(ui, &path);
                }
                ui.horizontal(|ui| {
                    pick = ui
                        .button(format!("{}  {}", icon::IMAGE, t!("settings-logo-pick")))
                        .on_hover_text(t!("settings-logo-formats"))
                        .clicked();
                    if self.prefs.logo.is_some() && ui.button(t!("remove")).clicked() {
                        self.prefs.logo = None;
                        self.settings.logo = None;
                    }
                });
            });
            ui.end_row();
        });
        if pick {
            let dlg = super::dialog_at(self.prefs.logo.as_deref().and_then(Path::parent))
                .set_title(t!("settings-logo-title"))
                .add_filter(t!("settings-logo-filter"), &["png", "jpg", "jpeg"]);
            if let Some(p) = dlg.pick_file() {
                self.prefs.logo = Some(p);
                self.settings.logo = None;
            }
        }
    }

    fn logo_preview(&mut self, ui: &mut Ui, path: &Path) {
        if self.settings.logo.as_ref().is_none_or(|(p, _)| p != path) {
            let image = read_logo(path, ui.ctx());
            self.settings.logo = Some((path.to_path_buf(), image));
        }
        match self.settings.logo.as_ref().and_then(|(_, i)| i.as_ref()) {
            Some(t) => {
                let k = (LOGO_BOX / t.resolution_vec2()).min_elem().min(1.0);
                // Light background, as on paper.
                egui::Frame::new()
                    .fill(Color32::WHITE)
                    .inner_margin(6)
                    .corner_radius(theme::RADIUS)
                    .show(ui, |ui| {
                        ui.image((t.id(), t.resolution_vec2() * k));
                    });
            }
            None => {
                ui.colored_label(
                    theme::warn(),
                    format!("{}  {}", icon::WARNING, t!("settings-logo-unreadable")),
                );
            }
        }
        ui.add(
            egui::Label::new(
                RichText::new(path.display().to_string())
                    .small()
                    .color(theme::text_dim()),
            )
            .truncate(),
        );
    }

    fn checks_page(&mut self, ui: &mut Ui) {
        heading(ui, t!("settings-checks"), t!("settings-checks-note"));
        let c = &mut self.prefs.checks;
        let before = c.compare_mm;
        let mut pick = false;
        grid(ui, "settings_checks", |ui| {
            let any = 0.0..=Checks::MAX_MM;
            mm(
                ui,
                t!("settings-hard"),
                t!("settings-hard-tip"),
                &mut c.hard_mm,
                any.clone(),
            );
            mm(
                ui,
                t!("settings-hard-vertical"),
                t!("settings-hard-vertical-tip"),
                &mut c.hard_vertical_mm,
                any.clone(),
            );
            mm(
                ui,
                t!("settings-soft"),
                t!("settings-soft-tip"),
                &mut c.soft_mm,
                any.clone(),
            );
            mm(
                ui,
                t!("settings-duplicates"),
                t!("settings-duplicates-tip"),
                &mut c.duplicates_mm,
                any,
            );
            mm(
                ui,
                t!("settings-compare"),
                t!("settings-compare-tip"),
                &mut c.compare_mm,
                Checks::COMPARE_MM,
            );
            ui.label(t!("settings-ids-folder"));
            ui.vertical(|ui| {
                if let Some(d) = &c.ids_dir {
                    ui.add(egui::Label::new(d.display().to_string()).truncate());
                }
                ui.horizontal(|ui| {
                    pick = ui
                        .button(format!(
                            "{}  {}",
                            icon::FOLDER_OPEN,
                            t!("settings-ids-folder-pick")
                        ))
                        .on_hover_text(t!("settings-ids-folder-tip"))
                        .clicked();
                    if c.ids_dir.is_some() && ui.button(t!("remove")).clicked() {
                        c.ids_dir = None;
                    }
                });
            });
            ui.end_row();
        });
        if pick {
            let dlg = super::dialog_at(c.ids_dir.as_deref());
            let dlg = dlg.set_title(t!("settings-ids-folder-title"));
            if let Some(d) = dlg.pick_folder() {
                c.ids_dir = Some(d);
            }
        }
        if reset_button(ui, *c != Checks::default()) {
            *c = Checks::default();
        }
        let compare = c.compare_mm;
        if !self.prefs.servers.is_empty() {
            ui.add_space(12.0);
            heading(ui, t!("settings-servers"), t!("settings-servers-note"));
            self.prefs.servers.retain(|s| {
                let row = ui.horizontal(|ui| {
                    ui.label(clareza_core::actions::shown(Path::new(s)));
                    ui.button(t!("remove")).clicked()
                });
                !row.inner
            });
        }
        if compare != before {
            self.set_default_tolerance(compare);
        }
    }

    fn view_page(&mut self, ui: &mut Ui) {
        heading(ui, t!("settings-view"), t!("settings-view-note"));
        let default = View::default();
        let mut scale = ui.ctx().zoom_factor();
        let v = &mut self.prefs.view;
        let before = v.clone();
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(12.0, 8.0);
            for (name, colors) in Colors::PRESETS {
                if theme_button(ui, text(name), colors, v.colors == colors) {
                    v.colors = colors;
                }
            }
        });
        ui.add_space(8.0);
        grid(ui, "settings_view", |ui| {
            ui.label(t!("settings-colors"));
            ui.horizontal(|ui| {
                ui.color_edit_button_srgb(&mut v.colors.base)
                    .on_hover_text(t!("settings-colors-base-tip"));
                ui.label(t!("settings-colors-base"));
                ui.add_space(12.0);
                ui.color_edit_button_srgb(&mut v.colors.accent)
                    .on_hover_text(t!("settings-colors-accent-tip"));
                ui.label(t!("settings-colors-accent"));
            });
            ui.end_row();

            ui.label(t!("settings-scale"));
            egui::ComboBox::from_id_salt("settings_scale")
                .selected_text(format!("{:.0}%", scale * 100.0))
                .show_ui(ui, |ui| {
                    for s in SCALES {
                        ui.selectable_value(&mut scale, s, format!("{:.0}%", s * 100.0));
                    }
                })
                .response
                .on_hover_text(t!("settings-scale-tip"));
            ui.end_row();

            ui.label(t!("settings-background"));
            ui.horizontal(|ui| {
                for (name, rgb) in View::BACKGROUNDS {
                    let name = text(name);
                    let [r, g, b] = rgb;
                    let on = v.background == rgb;
                    let stroke = if on {
                        egui::Stroke::new(2.0, theme::accent())
                    } else {
                        egui::Stroke::new(1.0, theme::border())
                    };
                    let button = egui::Button::new("")
                        .fill(Color32::from_rgb(r, g, b))
                        .stroke(stroke)
                        .min_size(vec2(34.0, 22.0));
                    let resp = ui.add(button).on_hover_text(name);
                    resp.widget_info(|| {
                        egui::WidgetInfo::selected(egui::Role::Button, true, on, name)
                    });
                    if resp.clicked() {
                        v.background = rgb;
                    }
                }
                ui.separator();
                ui.color_edit_button_srgb(&mut v.background)
                    .on_hover_text(t!("settings-background-other"));
            });
            ui.end_row();

            percent(
                ui,
                t!("settings-ghost"),
                &mut v.ghost_alpha,
                View::GHOST_ALPHA,
            );

            ui.label(t!("settings-graphics"));
            ui.vertical(|ui| {
                // Without two kinds of card there is nothing to choose: the box
                // only shows what there is, and the preference stays as it was.
                let mut only = match self.graphics.as_ref().map(|g| g.choice) {
                    Some(Choice::Both) => None,
                    Some(Choice::OnlyDedicated) => Some(true),
                    Some(Choice::NoDedicated) | None => Some(false),
                };
                let fixed = only.is_some();
                let on = only.as_mut().unwrap_or(&mut v.gpu);
                ui.add_enabled(!fixed, egui::Checkbox::new(on, t!("settings-gpu")))
                    .on_hover_text(t!("settings-gpu-tip"));
                let note = match &self.graphics {
                    Some(g) if fixed => t!("settings-gpu-only", name = g.name),
                    Some(g) if g.at_start != v.gpu => t!("settings-gpu-restart").into(),
                    Some(g) => t!("settings-gpu-in-use", name = g.name),
                    None => String::new(),
                };
                ui.label(RichText::new(note).small().color(theme::text_dim()));
            });
            ui.end_row();
        });
        // Without a choice on the screen, there is nothing to reset either.
        let gpu = (self.graphics.as_ref()).is_some_and(|g| g.choice == Choice::Both);
        let look = |v: &View| (v.colors, v.background, v.ghost_alpha, gpu && v.gpu);
        let changed = look(v) != look(&default) || (scale - 1.0).abs() > 1e-3;
        if reset_button(ui, changed) {
            v.colors = default.colors;
            v.background = default.background;
            v.ghost_alpha = default.ghost_alpha;
            if gpu {
                v.gpu = default.gpu;
            }
            scale = 1.0;
        }
        if v.colors != before.colors {
            theme::apply(ui.ctx(), v.colors);
        }
        if *v != before {
            ui.ctx().request_repaint();
        }
        if (scale - ui.ctx().zoom_factor()).abs() > 1e-3 {
            ui.ctx().set_zoom_factor(scale);
        }
        self.menu_setting(ui);
    }

    fn navigation_page(&mut self, ui: &mut Ui) {
        heading(
            ui,
            t!("settings-navigation"),
            t!("settings-navigation-note"),
        );
        let default = View::default();
        let v = &mut self.prefs.view;
        grid(ui, "settings_navigation", |ui| {
            percent(
                ui,
                t!("settings-orbit-speed"),
                &mut v.orbit_speed,
                View::SPEED,
            );
            percent(
                ui,
                t!("settings-zoom-speed"),
                &mut v.zoom_speed,
                View::SPEED,
            );
            ui.label(t!("settings-wheel"));
            ui.checkbox(&mut v.invert_zoom, t!("settings-wheel-invert"));
            ui.end_row();
            ui.label(t!("settings-eye-height"));
            ui.add(
                egui::Slider::new(&mut v.eye_height, View::EYE_HEIGHT)
                    .step_by(0.05)
                    .custom_formatter(|v, _| display::measure(display::Kind::Length, v, "m", 2))
                    .custom_parser(|t| display::typed_length(t, "m")),
            )
            .on_hover_text(t!("settings-eye-height-tip"));
            ui.end_row();
            ui.label(t!("settings-field-of-view"));
            ui.add(
                egui::Slider::new(&mut v.walk_fov, View::WALK_FOV)
                    .step_by(1.0)
                    .suffix("°"),
            )
            .on_hover_text(t!("settings-field-of-view-tip"));
            ui.end_row();
        });
        ui.add_space(8.0);
        ui.separator();
        grid(ui, "settings_mouse", |ui| {
            for (what, how) in [
                (t!("settings-mouse-orbit"), t!("settings-mouse-orbit-how")),
                (t!("settings-mouse-pan"), t!("settings-mouse-pan-how")),
                (t!("settings-mouse-zoom"), t!("settings-mouse-zoom-how")),
                (t!("settings-mouse-fit"), t!("settings-mouse-fit-how")),
                (t!("settings-mouse-area"), t!("settings-mouse-area-how")),
            ] {
                ui.label(RichText::new(what).color(theme::text_dim()));
                ui.label(how);
                ui.end_row();
            }
        });
        let nav = |v: &View| {
            (
                (v.orbit_speed, v.zoom_speed, v.invert_zoom),
                (v.eye_height, v.walk_fov),
            )
        };
        if reset_button(ui, nav(v) != nav(&default)) {
            v.orbit_speed = default.orbit_speed;
            v.zoom_speed = default.zoom_speed;
            v.invert_zoom = default.invert_zoom;
            v.eye_height = default.eye_height;
            v.walk_fov = default.walk_fov;
        }
    }

    fn language_page(&mut self, ui: &mut Ui) {
        heading(ui, t!("settings-language"), t!("settings-language-note"));
        let before = self.prefs.language.clone();
        let l = &mut self.prefs.language;
        let mut reload = false;
        grid(ui, "settings_language", |ui| {
            ui.label(t!("settings-language-label"));
            let auto = t!("settings-language-auto").to_owned();
            let shown = match (&l.folder, &l.code) {
                (Some(dir), _) => folder_name(dir),
                (None, Some(code)) => (LANGUAGES.iter())
                    .find(|x| x.code == code)
                    .map_or(auto.clone(), |x| x.name.to_owned()),
                (None, None) => auto.clone(),
            };
            egui::ComboBox::from_id_salt("settings_language_code")
                .width(FIELD_W)
                .selected_text(shown)
                .show_ui(ui, |ui| {
                    let all = LANGUAGES.iter().map(|x| (Some(x.code), x.name));
                    for (code, name) in std::iter::once((None, auto.as_str())).chain(all) {
                        let on = l.folder.is_none() && l.code.as_deref() == code;
                        if ui.selectable_label(on, name).clicked() {
                            l.code = code.map(str::to_owned);
                            l.folder = None;
                        }
                    }
                });
            ui.end_row();

            ui.label(t!("settings-decimals"));
            let name = |d: Decimals| match d {
                Decimals::Auto => t!("settings-decimals-auto").to_owned(),
                Decimals::Comma => t!("settings-decimals-comma", example = "1,5"),
                Decimals::Point => t!("settings-decimals-point", example = "1.5"),
            };
            egui::ComboBox::from_id_salt("settings_decimals")
                .width(FIELD_W)
                .selected_text(name(l.decimals))
                .show_ui(ui, |ui| {
                    for d in [Decimals::Auto, Decimals::Comma, Decimals::Point] {
                        ui.selectable_value(&mut l.decimals, d, name(d));
                    }
                })
                .response
                .on_hover_text(t!("settings-decimals-tip"));
            ui.end_row();

            ui.label(t!("settings-dates"));
            // With day 31, the example leaves no doubt between day and month.
            let sample = jiff::civil::date(2026, 12, 31);
            let name = |d: Dates| match d.format() {
                None => t!("settings-decimals-auto").to_owned(),
                Some(f) => sample.strftime(f).to_string(),
            };
            egui::ComboBox::from_id_salt("settings_dates")
                .width(FIELD_W)
                .selected_text(name(l.dates))
                .show_ui(ui, |ui| {
                    for d in Dates::ALL {
                        ui.selectable_value(&mut l.dates, d, name(d));
                    }
                })
                .response
                .on_hover_text(t!("settings-dates-tip"));
            ui.end_row();
        });

        ui.add_space(12.0);
        ui.separator();
        ui.add_space(4.0);
        ui.label(RichText::new(t!("settings-translate")).strong());
        ui.label(
            RichText::new(t!("settings-translate-note"))
                .small()
                .color(theme::text_dim()),
        );
        ui.add_space(4.0);
        if let Some(dir) = &l.folder {
            ui.add(egui::Label::new(dir.display().to_string()).truncate());
        }
        ui.horizontal(|ui| {
            let pick = format!("{}  {}", icon::FOLDER_OPEN, t!("settings-translate-pick"));
            if ui.button(pick).clicked() {
                let dlg = super::dialog_at(l.folder.as_deref());
                let dlg = dlg.set_title(t!("settings-translate-title"));
                if let Some(d) = dlg.pick_folder() {
                    l.folder = Some(d);
                    reload = true;
                }
            }
            if l.folder.is_some() {
                reload |= ui.button(t!("settings-translate-reload")).clicked();
                if ui.button(t!("remove")).clicked() {
                    l.folder = None;
                }
            }
        });
        if l.folder.is_some() {
            match &self.settings.translation {
                Some(Err(())) => {
                    ui.colored_label(theme::warn(), t!("settings-translate-failed"));
                }
                Some(Ok(problems)) if !problems.is_empty() => {
                    let count = t!("settings-translate-problems", count = problems.len());
                    ui.colored_label(theme::warn(), count);
                    for p in problems {
                        ui.label(RichText::new(p).small());
                    }
                }
                _ => {}
            }
        }
        if reset_button(ui, *l != Language::default()) {
            *l = Language::default();
        }
        if *l != before || reload {
            let dues = self.issues.typed_dues();
            self.apply_language();
            self.issues.rewrite_dues(dues);
            // What had already been written with the previous texts.
            self.project.scene.refresh_texts();
            self.after_metadata_edit();
            ui.ctx().request_repaint();
        }
    }

    pub(super) fn apply_language(&mut self) {
        self.settings.translation = Some(self.prefs.language.apply().map_err(|_| ()));
    }
}

fn folder_name(dir: &Path) -> String {
    let name = dir.file_name().unwrap_or(dir.as_os_str());
    name.display().to_string()
}
