//! Screen with no project: the macaw is the button that opens models.

use clareza_i18n::t;
use eframe::egui::{
    self, Color32, ColorImage, CursorIcon, Rect, Sense, TextureHandle, TextureOptions, Ui,
    UiBuilder, WidgetInfo, pos2, vec2,
};

use super::ClarezaApp;
use crate::theme;

const ON_LIGHT: &[u8] = include_bytes!("../../../../images/clareza/png/clareza-logomark-light.png");
const ON_DARK: &[u8] = include_bytes!("../../../../images/clareza/png/clareza-logomark-dark.png");

/// Width of the macaw on screen, in points.
const WIDTH: f32 = 160.0;
/// How much it grows on mouse hover.
const GROW: f32 = 0.06;

/// Drawing already downscaled to the screen size. Shrunk by the graphics card,
/// the large image would look jagged.
pub(super) struct Macaw {
    dark: bool,
    pixels: usize,
    texture: TextureHandle,
}

impl Macaw {
    fn new(ctx: &egui::Context, dark: bool, pixels: usize) -> Option<Self> {
        let png = if dark { ON_DARK } else { ON_LIGHT };
        let (w, h, rgba) = clareza_core::session::decode_image(png)?;
        let full = ColorImage::from_rgba_unmultiplied([w, h], &rgba);
        Some(Self {
            dark,
            pixels,
            texture: ctx.load_texture("mara", shrink(&full, pixels), TextureOptions::LINEAR),
        })
    }
}

/// Downscales to about `width` pixels, by block averaging. The colors already
/// come multiplied by alpha: the edge doesn't darken.
pub(super) fn shrink(image: &ColorImage, width: usize) -> ColorImage {
    let [w, h] = image.resolution();
    let step = (w as f32 / width.max(1) as f32).round().max(1.0) as usize;
    let (tw, th) = ((w / step).max(1), (h / step).max(1));
    let mut pixels = Vec::with_capacity(tw * th);
    for ty in 0..th {
        for tx in 0..tw {
            let mut sum = [0u32; 4];
            let mut n = 0;
            for y in (ty * step)..((ty + 1) * step).min(h) {
                for x in (tx * step)..((tx + 1) * step).min(w) {
                    let c = image.pixels()[y * w + x].to_array();
                    for k in 0..4 {
                        sum[k] += u32::from(c[k]);
                    }
                    n += 1;
                }
            }
            let [r, g, b, a] = sum.map(|s| ((s + n / 2) / n) as u8);
            pixels.push(Color32::from_rgba_premultiplied(r, g, b, a));
        }
    }
    ColorImage::new([tw, th], pixels)
}

impl ClarezaApp {
    /// The macaw in the middle of the empty view: clicking it opens models.
    pub(super) fn welcome(&mut self, ui: &mut Ui, view: Rect) {
        let background = self.prefs.view.background;
        let dark = theme::is_dark(background);
        let pixels = (WIDTH * (1.0 + GROW) * ui.ctx().pixels_per_point()).round() as usize;
        if (self.macaw.as_ref()).is_none_or(|m| m.dark != dark || m.pixels != pixels) {
            self.macaw = Macaw::new(ui.ctx(), dark, pixels);
        }
        let Some(macaw) = &self.macaw else {
            return;
        };
        let texture = &macaw.texture;
        let [w, h] = texture.resolution();
        let bird = Rect::from_center_size(view.center(), vec2(WIDTH, WIDTH * h as f32 / w as f32));

        let mut ui = ui.new_child(UiBuilder::new().max_rect(view));
        ui.set_clip_rect(ui.clip_rect().intersect(view));
        let response = ui
            .interact(bird, ui.scope_id().with("welcome-open"), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        response.widget_info(|| WidgetInfo::labeled(egui::Role::Button, true, t!("open-models")));
        let lit = response.hovered() || response.has_focus();
        let grown = ui.ctx().animate_bool(response.id, lit);
        let bird = Rect::from_center_size(bird.center(), bird.size() * (1.0 + GROW * grown));

        ui.painter().image(
            texture.id(),
            bird,
            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
            Color32::WHITE,
        );
        let ctx = ui.ctx().clone();
        if response.clicked() {
            self.open_dialog(&ctx);
        }
    }
}

#[cfg(test)]
#[path = "welcome_ui_tests.rs"]
mod tests;
