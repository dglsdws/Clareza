//! Visual theme of Clareza: palette, spacing and icon font.
//!
//! Every color used by the interface comes from this module, so that new
//! screens stay consistent with existing ones. The whole palette is computed
//! from two colors, background and accent; the text moves away from the
//! background until it is legible.

use std::sync::RwLock;

use eframe::egui::{
    self, Color32, CornerRadius, FontId, Margin, Shadow, Stroke, TextStyle, Theme, Vec2,
};

use crate::prefs::Colors;

#[derive(Debug, Clone, Copy)]
struct Palette {
    dark: bool,
    bg_deep: Color32,
    bg_panel: Color32,
    bg_float: Color32,
    bg_faint: Color32,
    bg_widget: Color32,
    bg_hover: Color32,
    /// Pressed widget.
    bg_active: Color32,
    border: Color32,
    accent: Color32,
    accent_text: Color32,
    accent_bg: Color32,
    on_accent: Color32,
    strong: Color32,
    text: Color32,
    text_dim: Color32,
    text_disabled: Color32,
    ok: Color32,
    warn: Color32,
    error: Color32,
}

/// Minimum contrast of colored text over the panels.
const MIN_CONTRAST: f32 = 4.0;
/// Size of small text.
const SMALL: f32 = 11.0;

const fn rgb(c: [u8; 3]) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

const fn lerp(a: u8, b: u8, t: f32) -> u8 {
    (a as f32 + (b as f32 - a as f32) * t + 0.5) as u8
}

const fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    Color32::from_rgb(
        lerp(a.r(), b.r(), t),
        lerp(a.g(), b.g(), t),
        lerp(a.b(), b.b(), t),
    )
}

/// Relative luminance (WCAG).
fn luminance(c: Color32) -> f32 {
    let f = |v: u8| {
        let v = f32::from(v) / 255.0;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * f(c.r()) + 0.7152 * f(c.g()) + 0.0722 * f(c.b())
}

fn contrast(a: Color32, b: Color32) -> f32 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// Black or white, whichever reads better over `bg`.
fn ink(bg: Color32) -> Color32 {
    if contrast(bg, Color32::WHITE) >= contrast(bg, Color32::BLACK) {
        Color32::WHITE
    } else {
        Color32::BLACK
    }
}

/// Moves `c` away from the background only as much as needed to reach contrast
/// `min`.
fn readable(c: Color32, bg: Color32, min: f32) -> Color32 {
    let ink = ink(bg);
    (0..=20)
        .map(|k| mix(c, ink, k as f32 / 20.0))
        .find(|c| contrast(*c, bg) >= min)
        .unwrap_or(ink)
}

impl Palette {
    fn new(colors: Colors) -> Self {
        let base = rgb(colors.base);
        let accent = rgb(colors.accent);
        let ink = ink(base);
        let dark = ink == Color32::WHITE;
        // How far each surface moves from the panel toward the text color.
        let [border, widget, hover] = if dark {
            [0.10, 0.125, 0.17]
        } else {
            [0.18, 0.11, 0.17]
        };
        // In the light theme, fields and windows are lighter than the panel.
        let (bg_deep, bg_float) = if dark {
            (mix(base, Color32::BLACK, 0.28), mix(base, ink, 0.026))
        } else {
            (
                mix(base, Color32::WHITE, 0.85),
                mix(base, Color32::WHITE, 0.5),
            )
        };
        let text = |t, min| readable(mix(base, ink, t), base, min);
        let status = |c| readable(rgb(c), base, MIN_CONTRAST);
        Self {
            dark,
            bg_deep,
            bg_panel: base,
            bg_float,
            bg_faint: mix(base, ink, 0.02),
            bg_widget: mix(base, ink, widget),
            bg_hover: mix(base, ink, hover),
            bg_active: mix(base, accent, 0.45),
            border: mix(base, ink, border),
            accent,
            accent_text: status(colors.accent),
            accent_bg: Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 76),
            // White whenever possible: it is what people expect on a colored
            // button.
            on_accent: if contrast(accent, Color32::WHITE) >= 3.0 {
                Color32::WHITE
            } else {
                Color32::BLACK
            },
            strong: ink,
            text: text(0.82, 7.0),
            text_dim: text(0.48, 4.5),
            text_disabled: text(0.26, 2.0),
            ok: status([0x4a, 0xb8, 0x66]),
            warn: status([0xe0, 0xa2, 0x30]),
            error: status([0xe0, 0x5a, 0x50]),
        }
    }
}

static PALETTE: RwLock<Option<Palette>> = RwLock::new(None);

fn palette() -> Palette {
    if let Some(p) = PALETTE.read().ok().and_then(|p| *p) {
        return p;
    }
    let p = Palette::new(Colors::default());
    if let Ok(mut slot) = PALETTE.write() {
        slot.get_or_insert(p);
    }
    p
}

macro_rules! colors {
    ($($(#[$doc:meta])* $name:ident)*) => {
        $($(#[$doc])* pub fn $name() -> Color32 { palette().$name })*
    };
}

colors! {
    /// Tab strip and text fields.
    bg_deep
    /// Panel background.
    bg_panel
    /// Background of windows and floating panels.
    bg_float
    /// Background of widgets at rest.
    bg_widget
    /// Background of hovered widgets.
    bg_hover
    /// Divider lines.
    border
    /// Accent color for fills and lines.
    accent
    /// Accent for text and icons, always legible over the panels.
    accent_text
    /// Translucent accent for backgrounds of active/selected items.
    accent_bg
    /// Text over the accent color.
    on_accent
    /// Heavier text (titles, hovered item).
    strong
    text
    text_dim
    text_disabled
    ok
    warn
    error
}

/// Version of a legend color that reads as text over the panels.
pub fn legible(c: Color32) -> Color32 {
    readable(c, bg_panel(), MIN_CONTRAST)
}

/// The background calls for light text.
pub fn is_dark(background: [u8; 3]) -> bool {
    ink(rgb(background)) == Color32::WHITE
}

/// Text color for writing directly over any background.
pub fn ink_on(background: [u8; 3]) -> Color32 {
    let bg = rgb(background);
    mix(bg, ink(bg), 0.85)
}

/// Default corner radius.
pub const RADIUS: u8 = 4;

/// Installs the icon font and applies the theme.
pub fn install(ctx: &egui::Context, colors: Colors) {
    let mut fonts = egui::FontDefinitions::default();
    egui_phosphor::add_to_fonts(&mut fonts, egui_phosphor::Variant::Regular);
    ctx.set_fonts(fonts);

    apply(ctx, colors);
}

/// Numeric field: accepts comma or point, whatever the language.
pub fn drag<N: egui::emath::Numeric>(value: &mut N) -> egui::DragValue<'_> {
    egui::DragValue::new(value).custom_parser(clareza_model::parse_number)
}

/// Changes the interface colors.
pub fn apply(ctx: &egui::Context, colors: Colors) {
    let p = Palette::new(colors);
    if let Ok(mut slot) = PALETTE.write() {
        *slot = Some(p);
    }
    let theme = if p.dark { Theme::Dark } else { Theme::Light };
    ctx.set_theme(theme);
    ctx.style_mut_of(theme, |style| {
        style.number_formatter = egui::style::NumberFormatter::new(|v, decimals| {
            clareza_model::decimal_mark(egui::emath::format_with_decimals_in_range(v, decimals))
        });
        let s = &mut style.spacing;
        s.item_spacing = Vec2::new(6.0, 4.0);
        s.button_padding = Vec2::new(8.0, 3.0);
        // egui's default small size (9) is hard to read.
        style
            .text_styles
            .insert(TextStyle::Small, FontId::proportional(SMALL));
        let s = &mut style.spacing;
        s.interact_size.y = 22.0;
        s.window_margin = Margin::same(8);
        s.menu_margin = Margin::same(4);
        s.indent = 14.0;
        // Solid scroll bar with an inner margin so it never overlaps buttons on
        // the right (e.g. "X" in IDS, eye in the Tree, icons in
        // Models/Properties).
        s.scroll = egui::style::ScrollStyle {
            floating: false,
            bar_width: 8.0,
            bar_inner_margin: 6.0,
            bar_outer_margin: 2.0,
            ..egui::style::ScrollStyle::solid()
        };

        let v = &mut style.visuals;
        v.panel_fill = p.bg_panel;
        v.window_fill = p.bg_float;
        v.window_stroke = Stroke::new(1.0, p.border);
        v.window_corner_radius = CornerRadius::same(6);
        v.menu_corner_radius = CornerRadius::same(6);
        v.window_shadow = Shadow {
            offset: [0, 4],
            blur: 14,
            spread: 0,
            color: Color32::from_black_alpha(if p.dark { 90 } else { 50 }),
        };
        v.popup_shadow = v.window_shadow;
        v.extreme_bg_color = p.bg_deep;
        v.faint_bg_color = p.bg_faint;
        v.hyperlink_color = p.accent_text;
        v.warn_fg_color = p.warn;
        v.error_fg_color = p.error;
        v.selection.bg_fill = p.accent_bg;
        v.selection.stroke = Stroke::new(1.0, p.accent_text);

        let r = CornerRadius::same(RADIUS);
        let w = &mut v.widgets;
        w.noninteractive.bg_fill = p.bg_panel;
        w.noninteractive.weak_bg_fill = p.bg_panel;
        w.noninteractive.bg_stroke = Stroke::new(1.0, p.border);
        w.noninteractive.fg_stroke = Stroke::new(1.0, p.text);
        w.noninteractive.corner_radius = r;
        // egui uses the `active` color in all strong text: it has to be legible
        // on the panel.
        for (wv, bg, fg) in [
            (&mut w.inactive, p.bg_widget, p.text),
            (&mut w.hovered, p.bg_hover, p.strong),
            (&mut w.active, p.bg_active, p.strong),
            (&mut w.open, p.bg_hover, p.strong),
        ] {
            wv.bg_fill = bg;
            wv.weak_bg_fill = bg;
            wv.bg_stroke = Stroke::NONE;
            wv.fg_stroke = Stroke::new(1.0, fg);
            wv.corner_radius = r;
            wv.expansion = 0.0;
        }
        w.hovered.bg_stroke = Stroke::new(1.0, p.border);
    });
}

/// Solid color from the RGBA stored in the legends.
pub fn rgba(c: [u8; 4]) -> Color32 {
    Color32::from_rgba_unmultiplied(c[0], c[1], c[2], c[3])
}

#[cfg(test)]
#[path = "theme_tests.rs"]
mod tests;
