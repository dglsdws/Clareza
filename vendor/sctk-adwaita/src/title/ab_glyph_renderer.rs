//! Title renderer using ab_glyph.
//!
//! Requires no dynamically linked dependencies.
//!
//! Can fallback to a embedded Cantarell-Regular.ttf font (SIL Open Font Licence v1.1)
//! if the system font doesn't work.
//!
//! Changed in Clareza: the letters that the font lacks come from the other fonts
//! of the computer.
use crate::title::{config, font_preference::FontPreference};
use ab_glyph::{point, Font, FontRef, Glyph, PxScale, PxScaleFont, ScaleFont, VariableFont};
use std::{fmt::Write, fs::File, process::Command};
use tiny_skia::{Color, Pixmap, PremultipliedColorU8};

const CANTARELL: &[u8] = include_bytes!("Cantarell-Regular.ttf");

/// Fonts looked for in one title, for the letters that the main one lacks.
const MAX_OTHERS: usize = 4;

#[derive(Debug)]
pub struct AbGlyphTitleText {
    title: String,
    font: Option<(memmap2::Mmap, FontPreference)>,
    others: Vec<OtherFont>,
    original_px_size: f32,
    size: PxScale,
    color: Color,
    pixmap: Option<Pixmap>,
}

/// A font for the letters that the main one lacks.
#[derive(Debug)]
struct OtherFont {
    data: memmap2::Mmap,
    /// Its place in a file with several fonts.
    index: u32,
    bold: bool,
}

impl AbGlyphTitleText {
    pub fn new(color: Color) -> Self {
        let font_pref = config::titlebar_font().unwrap_or_default();
        let font_pref_pt_size = font_pref.pt_size;
        let font = font_file_matching(&font_pref)
            .and_then(|f| mmap(&f))
            .map(|mmap| (mmap, font_pref));

        let size = parse_font(&font)
            .pt_to_px_scale(font_pref_pt_size)
            .unwrap_or_else(|| {
                log::error!("invalid font units_per_em");
                PxScale { x: 17.6, y: 17.6 }
            });

        Self {
            title: <_>::default(),
            font,
            others: Vec::new(),
            original_px_size: size.x,
            size,
            color,
            pixmap: None,
        }
    }

    pub fn update_scale(&mut self, scale: u32) {
        let new_scale = PxScale::from(self.original_px_size * scale as f32);
        if (self.size.x - new_scale.x).abs() > f32::EPSILON {
            self.size = new_scale;
            self.pixmap = self.render();
        }
    }

    pub fn update_title(&mut self, title: impl Into<String>) {
        let new_title = title.into();
        if new_title != self.title {
            self.title = new_title;
            self.find_others();
            self.pixmap = self.render();
        }
    }

    pub fn update_color(&mut self, color: Color) {
        if color != self.color {
            self.color = color;
            self.pixmap = self.render();
        }
    }

    pub fn pixmap(&self) -> Option<&Pixmap> {
        self.pixmap.as_ref()
    }

    /// The main font and the others, with letters of the same size.
    fn fonts(&self) -> Vec<PxScaleFont<FontRef<'_>>> {
        let em = |f: &FontRef| Some(f.height_unscaled() / f.units_per_em()?);
        let main = parse_font(&self.font);
        let px_per_em = self.size.y / em(&main).unwrap_or(1.0);
        let others = self.others.iter().filter_map(|other| {
            let font = other.parse()?;
            let size = px_per_em * em(&font)?;
            Some(font.into_scaled(size))
        });
        std::iter::once(main.into_scaled(self.size))
            .chain(others)
            .collect()
    }

    /// Looks for fonts with the letters that the ones already in use lack.
    fn find_others(&mut self) {
        let bold = (self.font.as_ref()).map_or(false, |(_, pref)| is_bold(pref));
        for _ in 0..MAX_OTHERS {
            let fonts = self.fonts();
            let mut missing: Vec<char> = (self.title.chars())
                .filter(|c| !c.is_control() && fonts.iter().all(|f| !has(&f.font, *c)))
                .collect();
            missing.sort_unstable();
            missing.dedup();
            if missing.is_empty() {
                return;
            }
            let Some(other) = OtherFont::with(&missing, bold) else {
                return;
            };
            if !(other.parse()).map_or(false, |f| missing.iter().any(|c| has(&f, *c))) {
                return;
            }
            self.others.push(other);
        }
    }

    /// Render returning the new `Pixmap`.
    fn render(&self) -> Option<Pixmap> {
        let fonts = self.fonts();
        let font = &fonts[0];

        let glyphs = self.layout(&fonts);
        let (last_font, last_glyph) = glyphs.last()?;
        // + 2 because ab_glyph likes to draw outside of its area,
        // so we add 1px border around the pixmap
        let width = (last_glyph.position.x + fonts[*last_font].h_advance(last_glyph.id)).ceil() as u32 + 2;
        let height = font.height().ceil() as u32 + 2;

        let mut pixmap = Pixmap::new(width, height)?;

        let pixels = pixmap.pixels_mut();

        for (font, glyph) in glyphs {
            if let Some(outline) = fonts[font].outline_glyph(glyph) {
                let bounds = outline.px_bounds();
                // offset by 1, so it is in the center of the pixmap
                let left = bounds.min.x as i32 + 1;
                let top = bounds.min.y as i32 + 1;
                outline.draw(|x, y, c| {
                    // `ab_glyph` may return values greater than 1.0, but they are defined to be
                    // same as 1.0. For our purposes, we need to constrain this value.
                    let c = c.min(1.0);

                    // A letter of another font may be taller than the title.
                    let (x, y) = (left + x as i32, top + y as i32);
                    if x < 0 || y < 0 || x >= width as i32 || y >= height as i32 {
                        return;
                    }
                    let pixel = &mut pixels[y as usize * width as usize + x as usize];

                    let old_alpha_u8 = pixel.alpha();

                    let new_alpha = c + (old_alpha_u8 as f32 / 255.0);
                    if let Some(px) = PremultipliedColorU8::from_rgba(
                        (self.color.red() * new_alpha * 255.0) as _,
                        (self.color.green() * new_alpha * 255.0) as _,
                        (self.color.blue() * new_alpha * 255.0) as _,
                        (new_alpha * 255.0) as _,
                    ) {
                        *pixel = px;
                    }
                })
            }
        }

        Some(pixmap)
    }

    /// Simple single-line glyph layout. Each glyph goes with the place of its
    /// font in `fonts`.
    fn layout(&self, fonts: &[PxScaleFont<FontRef<'_>>]) -> Vec<(usize, Glyph)> {
        let mut caret = point(0.0, fonts[0].ascent());
        let mut last_glyph: Option<(usize, Glyph)> = None;
        let mut target = Vec::new();
        for c in self.title.chars() {
            if c.is_control() {
                continue;
            }
            let at = fonts.iter().position(|f| has(&f.font, c)).unwrap_or(0);
            let font = &fonts[at];
            let mut glyph = font.scaled_glyph(c);
            if let Some((_, previous)) = last_glyph.take().filter(|(last, _)| *last == at) {
                caret.x += font.kern(previous.id, glyph.id);
            }
            glyph.position = caret;

            last_glyph = Some((at, glyph.clone()));
            caret.x += font.h_advance(glyph.id);

            target.push((at, glyph));
        }
        target
    }
}

impl OtherFont {
    /// The font of the computer that has the most of these letters.
    fn with(letters: &[char], bold: bool) -> Option<Self> {
        let mut pattern = String::from(if bold { "sans-serif:bold" } else { "sans-serif" });
        pattern.push_str(":charset=");
        for (i, letter) in letters.iter().enumerate() {
            let space = if i == 0 { "" } else { " " };
            write!(pattern, "{space}{:x}", *letter as u32).ok()?;
        }
        let out = Command::new("fc-match")
            .args(["-f", "%{index} %{file}", &pattern])
            .output()
            .ok()?;
        let out = String::from_utf8(out.stdout).ok()?;
        let (index, path) = out.trim().split_once(' ')?;
        Some(Self {
            data: mmap(&File::open(path).ok()?)?,
            // The upper half is the style, in a variable font.
            index: index.parse::<u32>().ok()? & 0xffff,
            bold,
        })
    }

    fn parse(&self) -> Option<FontRef<'_>> {
        let mut font = FontRef::try_from_slice_and_index(&self.data, self.index).ok()?;
        if self.bold {
            font.set_variation(b"wght", 700.0);
        }
        Some(font)
    }
}

fn has(font: &impl Font, letter: char) -> bool {
    font.glyph_id(letter).0 != 0
}

fn is_bold(pref: &FontPreference) -> bool {
    (pref.style.as_deref()).map_or(false, |s| s.eq_ignore_ascii_case("bold"))
}

/// Parse the memmapped system font or fallback to built-in cantarell.
fn parse_font(sys_font: &Option<(memmap2::Mmap, FontPreference)>) -> FontRef<'_> {
    match sys_font {
        Some((mmap, font_pref)) => {
            FontRef::try_from_slice(mmap)
                .map(|mut f| {
                    // basic "bold" handling for variable fonts
                    if is_bold(font_pref) {
                        f.set_variation(b"wght", 700.0);
                    }
                    f
                })
                .unwrap_or_else(|_| {
                    // We control the default font, so I guess it's fine to unwrap it
                    #[allow(clippy::unwrap_used)]
                    FontRef::try_from_slice(CANTARELL).unwrap()
                })
        }
        // We control the default font, so I guess it's fine to unwrap it
        #[allow(clippy::unwrap_used)]
        _ => FontRef::try_from_slice(CANTARELL).unwrap(),
    }
}

/// Font-config without dynamically linked dependencies
fn font_file_matching(pref: &FontPreference) -> Option<File> {
    let mut pattern = pref.name.clone();
    if let Some(style) = &pref.style {
        pattern.push(':');
        pattern.push_str(style);
    }
    Command::new("fc-match")
        .arg("-f")
        .arg("%{file}")
        .arg(&pattern)
        .output()
        .ok()
        .and_then(|out| String::from_utf8(out.stdout).ok())
        .and_then(|path| File::open(path.trim()).ok())
}

fn mmap(file: &File) -> Option<memmap2::Mmap> {
    // Safety: System font files are not expected to be mutated during use
    unsafe { memmap2::Mmap::map(file).ok() }
}

#[cfg(test)]
#[path = "ab_glyph_renderer_tests.rs"]
mod tests;
