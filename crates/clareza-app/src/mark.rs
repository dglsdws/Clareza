//! What goes before a name, on a button or a panel of an extension: one of the
//! icons of the program or an image of its own.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use clareza_core::extensions::Image;
use eframe::egui::{
    Color32, ColorImage, Painter, Pos2, Rect, Response, TextureHandle, TextureOptions, Ui, Vec2,
    pos2, vec2,
};
use egui_phosphor::regular as icon;

use crate::theme;

/// Every icon of Phosphor: its name and the letter that draws it.
const NAMES: &str = include_str!("phosphor.txt");
/// Room in a text for an image, which is painted over it.
const BLANK: &str = "     ";
/// Side of an image beside a text.
const SMALL: f32 = 15.0;

/// The icon with this name.
pub fn glyph(name: &str) -> Option<&'static str> {
    static ALL: OnceLock<HashMap<&str, &str>> = OnceLock::new();
    let all = ALL.get_or_init(|| NAMES.lines().filter_map(|l| l.split_once(' ')).collect());
    all.get(name).copied()
}

/// An image, and the textures of the sizes in which it has been shown.
pub struct Picture {
    pub image: Arc<Image>,
    textures: Mutex<Vec<(usize, TextureHandle)>>,
}

impl std::fmt::Debug for Picture {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.image.fmt(f)
    }
}

impl Picture {
    pub fn new(image: Arc<Image>) -> Arc<Self> {
        Arc::new(Self {
            image,
            textures: Mutex::default(),
        })
    }

    fn paint(&self, p: &Painter, center: Pos2, side: f32, enabled: bool) {
        let scale = p.ctx().pixels_per_point();
        let pixels = (side * scale).round().max(1.0) as usize;
        let mut all = self.textures.lock().unwrap_or_else(PoisonError::into_inner);
        let texture = match all.iter().find(|(n, _)| *n == pixels) {
            Some((_, t)) => t,
            None => {
                let image = fit(&self.image, pixels);
                let t = (p.ctx()).load_texture("extension-icon", image, TextureOptions::LINEAR);
                all.push((pixels, t));
                &all[all.len() - 1].1
            }
        };
        // Pixel by pixel, for it to be sharp.
        let size = texture.resolution_vec2() / scale;
        let min = ((center - size / 2.0).to_vec2() * scale).round() / scale;
        let rect = Rect::from_min_size(min.to_pos2(), size);
        let whole = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
        let tint = Color32::from_white_alpha(if enabled { 255 } else { 90 });
        p.image(texture.id(), rect, whole, tint);
    }
}

/// The image with its largest side in `side` pixels: each one is the average of
/// what it covers, and the transparent ones do not darken the edge.
pub fn fit(image: &Image, side: usize) -> ColorImage {
    let from = [image.width, image.height];
    let ratio = from[0].max(from[1]) as f32 / side as f32;
    let to = from.map(|n| ((n as f32 / ratio).round() as usize).max(1));
    // Where each pixel begins and ends in the original, never less than one.
    let span = |i: usize, axis: usize| {
        let step = from[axis] as f32 / to[axis] as f32;
        let (a, b) = (i as f32 * step, (i + 1) as f32 * step);
        let first = (a as usize).min(from[axis] - 1);
        let last = (b.ceil() as usize).clamp(first + 1, from[axis]);
        (first..last).map(move |n| {
            let part = b.min(n as f32 + 1.0) - a.max(n as f32);
            (n, part.max(1e-3))
        })
    };
    let mut pixels = Vec::with_capacity(to[0] * to[1]);
    for y in 0..to[1] {
        for x in 0..to[0] {
            let (mut sum, mut all) = ([0.0; 4], 0.0);
            for (v, tall) in span(y, 1) {
                for (u, wide) in span(x, 0) {
                    let at = (v * from[0] + u) * 4;
                    let [r, g, b, a] = [0, 1, 2, 3].map(|k| f32::from(image.rgba[at + k]));
                    let part = tall * wide;
                    for (s, c) in sum.iter_mut().zip([r * a, g * a, b * a, a]) {
                        *s += c * part;
                    }
                    all += part;
                }
            }
            let a = sum[3] / all;
            let [r, g, b] = [0, 1, 2].map(|k| match sum[3] > 0.0 {
                true => (sum[k] / sum[3]).round() as u8,
                false => 0,
            });
            pixels.push(Color32::from_rgba_unmultiplied(r, g, b, a.round() as u8));
        }
    }
    ColorImage::new(to, pixels)
}

#[derive(Debug, Clone)]
pub enum Mark {
    Glyph(&'static str),
    Image {
        light: Arc<Picture>,
        dark: Arc<Picture>,
    },
}

impl Default for Mark {
    fn default() -> Self {
        Self::Glyph(icon::PUZZLE_PIECE)
    }
}

impl Mark {
    /// What goes in the text, before the name.
    pub fn text(&self) -> &'static str {
        match self {
            Self::Glyph(g) => g,
            Self::Image { .. } => BLANK,
        }
    }

    /// The image, if it is one, in the middle of this point.
    pub fn paint(&self, p: &Painter, center: Pos2, side: f32, enabled: bool) {
        let Self::Image { light, dark } = self else {
            return;
        };
        let [r, g, b, _] = theme::bg_panel().to_array();
        let picture = match theme::is_dark([r, g, b]) {
            true => dark,
            false => light,
        };
        picture.paint(p, center, side, enabled);
    }

    /// The same, at the beginning of a text.
    pub fn before(&self, p: &Painter, left: Pos2, enabled: bool) {
        self.paint(p, left + vec2(SMALL / 2.0, 0.0), SMALL, enabled);
    }

    /// The same, in a button that has [`Self::text`].
    pub fn on_button(&self, ui: &Ui, r: &Response) {
        let inside = Vec2::new(ui.spacing().button_padding.x, 0.0);
        self.before(ui.painter(), r.rect.left_center() + inside, r.enabled());
    }

    /// The same, in a label.
    pub fn on_label(&self, ui: &Ui, r: &Response) {
        self.before(ui.painter(), r.rect.left_center(), true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_has_a_name() {
        assert_eq!(NAMES.lines().count(), 1530);
        assert_eq!(glyph("door"), Some(icon::DOOR));
        assert_eq!(glyph("chart-pie-slice"), Some(icon::CHART_PIE_SLICE));
        assert_eq!(glyph("does-not-exist"), None);
    }

    #[test]
    fn an_image_keeps_its_shape_and_its_colors() {
        // Red on the left; on the right, transparent, and black underneath.
        let rgba = (0..8 * 4).flat_map(|i| match i % 8 < 4 {
            true => [255, 0, 0, 255],
            false => [0, 0, 0, 0],
        });
        let image = Image {
            width: 8,
            height: 4,
            rgba: rgba.collect(),
        };
        let small = fit(&image, 2);
        assert_eq!(small.resolution(), [2, 1]);
        assert_eq!(small.pixels(), [Color32::RED, Color32::TRANSPARENT]);
        // Half of the pixel in the middle is red, not a dark one.
        let odd = fit(&image, 3);
        assert_eq!(odd.pixels()[1].to_srgba_unmultiplied()[..3], [255, 0, 0]);
        assert_eq!(fit(&image, 16).resolution(), [16, 8]);
        // A thin one does not vanish.
        let line = Image {
            width: 200,
            height: 1,
            rgba: vec![255; 800],
        };
        assert_eq!(fit(&line, 20).resolution(), [20, 1]);
    }
}
