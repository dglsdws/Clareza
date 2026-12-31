//! Preferences of whoever uses the program. They stay out of the session:
//! opening a colleague's session changes nothing here.

use std::collections::BTreeMap;
use std::path::PathBuf;

use clareza_clash::ClashKind;
use clareza_core::extensions::{Permission, is_reserved};
use clareza_core::report::{Level, Options, Part, Show};
use clareza_i18n::{id, t};
use clareza_model::display::Defaults;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    pub language: Language,
    /// Kinds of measure that do not follow the unit of the model.
    pub units: Defaults,
    pub company: String,
    /// PNG or JPEG image.
    pub logo: Option<PathBuf>,
    pub checks: Checks,
    /// Other computers where a session can look for files without asking.
    pub servers: Vec<String>,
    pub view: View,
    pub panel: ToolPanel,
    pub reports: Vec<ReportPreset>,
    pub ai: Ai,
    pub updates: Updates,
    /// Linux: it already asked about entering the applications menu.
    pub menu_asked: bool,
    /// What is written in the script window.
    pub script: String,
    /// What the user decided about each extension, by folder name.
    pub extensions: BTreeMap<String, Extension>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Language {
    /// Language code; `None`: the Windows one.
    pub code: Option<String>,
    pub decimals: Decimals,
    pub dates: Dates,
    /// Translation under test: instead of the language, the files in this
    /// folder.
    pub folder: Option<PathBuf>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Decimals {
    /// The language's own.
    #[default]
    Auto,
    Comma,
    Point,
}

/// Date format: varies between countries that speak the same language.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Dates {
    /// The language's own.
    #[default]
    Auto,
    DayMonthYear,
    MonthDayYear,
    YearMonthDay,
    Dots,
    Dashes,
}

impl Dates {
    pub const ALL: [Self; 6] = [
        Self::Auto,
        Self::DayMonthYear,
        Self::MonthDayYear,
        Self::YearMonthDay,
        Self::Dots,
        Self::Dashes,
    ];

    pub fn format(self) -> Option<&'static str> {
        Some(match self {
            Self::Auto => return None,
            Self::DayMonthYear => "%d/%m/%Y",
            Self::MonthDayYear => "%m/%d/%Y",
            Self::YearMonthDay => "%Y-%m-%d",
            Self::Dots => "%d.%m.%Y",
            Self::Dashes => "%d-%m-%Y",
        })
    }
}

impl Language {
    /// Switches to these choices. Returns the problems of the translation under
    /// test; `Err`: the folder is not usable, and the language applies.
    pub fn apply(&self) -> std::io::Result<Vec<String>> {
        clareza_i18n::set_decimal(match self.decimals {
            Decimals::Auto => clareza_i18n::Decimal::Auto,
            Decimals::Comma => clareza_i18n::Decimal::Comma,
            Decimals::Point => clareza_i18n::Decimal::Point,
        });
        clareza_i18n::set_date_format(self.dates.format());
        clareza_i18n::set_language(self.code.as_deref());
        match &self.folder {
            Some(dir) => clareza_i18n::load_folder(dir),
            None => Ok(Vec::new()),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Updates {
    pub when: CheckUpdates,
    /// Day of the last check that got an answer (`2026-12-25`).
    pub last: Option<String>,
}

/// When to look for a new version.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CheckUpdates {
    /// Every time the program opens.
    OnOpen,
    /// The first time it opens in the day.
    #[default]
    Daily,
    Never,
}

impl CheckUpdates {
    pub const ALL: [Self; 3] = [Self::OnOpen, Self::Daily, Self::Never];
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Extension {
    /// The buttons don't appear.
    pub off: bool,
    pub allowed: Vec<Permission>,
    /// The version that was authorized: with other files, it asks again.
    pub print: String,
    /// Made here, by saving scripts, and by nobody else.
    pub own: bool,
}

/// AI programs (MCP).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ai {
    /// Off until the user turns it on.
    pub enabled: bool,
    /// Without confirmation, each level on its own. Off until the user turns
    /// them on.
    pub auto_project: bool,
    pub auto_files: bool,
    pub auto_model: bool,
    pub auto_save: bool,
    pub save_to: SaveTo,
    copy_folder: String,
}

impl Default for Ai {
    fn default() -> Self {
        Self {
            enabled: false,
            auto_project: false,
            auto_files: false,
            auto_model: false,
            auto_save: false,
            save_to: SaveTo::Copy,
            copy_folder: String::new(),
        }
    }
}

impl Ai {
    /// Name of the copies folder when the user did not choose another.
    pub fn default_copy_folder() -> &'static str {
        t!("settings-mcp-copies")
    }

    /// Name of the copies folder, next to each file. Anything not valid as a
    /// folder name falls back to the default.
    pub fn copy_folder(&self) -> &str {
        let name = self.copy_folder.trim();
        let bad = |c: char| c.is_control() || r#"\/:*?"<>|"#.contains(c);
        if name.is_empty() || name.contains(bad) || name.ends_with('.') || is_reserved(name) {
            Self::default_copy_folder()
        } else {
            name
        }
    }

    pub fn asks_less(&self) -> bool {
        self.auto_project || self.auto_files || self.auto_model || self.auto_save
    }

    pub fn copy_folder_mut(&mut self) -> &mut String {
        &mut self.copy_folder
    }
}

/// Where the AI saves the changed models.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SaveTo {
    /// In the file itself.
    Own,
    /// In a folder alongside, with the same name.
    Copy,
}

/// Report preset: what works for any project. Filters and identification stay
/// in the session.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReportPreset {
    pub name: String,
    levels: BTreeMap<Part, Level>,
    per_check: usize,
    show: Show,
}

impl ReportPreset {
    pub fn of(name: String, o: &Options) -> Self {
        Self {
            name,
            levels: o.levels.clone(),
            per_check: o.per_check,
            show: o.show,
        }
    }

    pub fn apply(&self, o: &mut Options) {
        o.levels.clone_from(&self.levels);
        o.per_check = self.per_check;
        o.show = self.show;
    }

    pub fn matches(&self, o: &Options) -> bool {
        *self == Self::of(self.name.clone(), o)
    }
}

/// Interface colors: everything else is computed from these two (sRGB).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Colors {
    /// Panel background.
    pub base: [u8; 3],
    /// Active buttons, selection and highlights.
    pub accent: [u8; 3],
}

impl Default for Colors {
    fn default() -> Self {
        Self::PRESETS[0].1
    }
}

impl Colors {
    /// Name (translation message) and colors.
    pub const PRESETS: [(&'static str, Self); 6] = [
        // The blue of Dark and Light is the macaw's.
        (id!("theme-dark"), Self::new([32, 35, 41], [42, 108, 208])),
        (
            id!("theme-graphite"),
            Self::new([43, 43, 43], [226, 138, 62]),
        ),
        (
            id!("theme-night-blue"),
            Self::new([20, 31, 46], [77, 182, 196]),
        ),
        (
            id!("theme-light"),
            Self::new([240, 242, 245], [31, 95, 196]),
        ),
        (id!("theme-sand"), Self::new([240, 234, 222], [166, 92, 40])),
        (
            id!("theme-high-contrast"),
            Self::new([0, 0, 0], [255, 210, 30]),
        ),
    ];

    const fn new(base: [u8; 3], accent: [u8; 3]) -> Self {
        Self { base, accent }
    }
}

/// Values that new checks start with.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Checks {
    /// Hard tolerance in plan.
    pub hard_mm: f32,
    /// Hard tolerance in height.
    pub hard_vertical_mm: f32,
    /// Minimum clearance of Soft tests.
    pub soft_mm: f32,
    pub duplicates_mm: f32,
    /// Difference accepted in revision comparison.
    pub compare_mm: f32,
    /// Where the open IDS dialog starts.
    pub ids_dir: Option<PathBuf>,
}

impl Default for Checks {
    fn default() -> Self {
        Self {
            hard_mm: 10.0,
            hard_vertical_mm: 10.0,
            soft_mm: 50.0,
            duplicates_mm: clareza_clash::DUPLICATES_TOLERANCE_M * 1000.0,
            compare_mm: clareza_diff::DEFAULT_TOLERANCE_M * 1000.0,
            ids_dir: None,
        }
    }
}

impl Checks {
    pub const MAX_MM: f32 = 5000.0;
    pub const COMPARE_MM: std::ops::RangeInclusive<f32> = 0.1..=1000.0;

    pub fn hard(&self) -> ClashKind {
        let (h, v) = (self.hard_mm, self.hard_vertical_mm);
        ClashKind::Hard {
            tolerance_m: h / 1000.0,
            vertical_m: ((v - h).abs() > 1e-3).then_some(v / 1000.0),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct View {
    pub colors: Colors,
    /// 3D view background (sRGB).
    pub background: [u8; 3],
    /// Draw with the strongest graphics adapter; off, with the integrated one.
    /// Applies when the window opens.
    pub gpu: bool,
    /// Opacity of what is ghosted in X-Ray.
    pub ghost_alpha: f32,
    pub orbit_speed: f32,
    pub zoom_speed: f32,
    pub invert_zoom: bool,
    /// Eye height in Walk (m).
    pub eye_height: f32,
    /// Vertical field of view in Fly and Walk (degrees).
    pub walk_fov: f32,
    pub viewcube: bool,
    pub tools: bool,
    pub status_bar: bool,
}

impl Default for View {
    fn default() -> Self {
        Self {
            colors: Colors::default(),
            background: Self::BACKGROUNDS[0].1,
            gpu: true,
            ghost_alpha: 0.12,
            orbit_speed: 1.0,
            zoom_speed: 1.0,
            invert_zoom: false,
            eye_height: 1.65,
            walk_fov: 60.0,
            viewcube: true,
            tools: true,
            status_bar: true,
        }
    }
}

/// Floating panel for clipping, measurement and colors. egui keeps the
/// position.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ToolPanel {
    pub width: f32,
    /// Maximum height; `None`: a portion of the 3D view.
    pub height: Option<f32>,
    /// Just a bar with the icons of what is on.
    pub minimized: bool,
    /// Tools collapsed to their title.
    pub section_folded: bool,
    pub measure_folded: bool,
    pub colors_folded: bool,
    pub drawing_folded: bool,
}

impl Default for ToolPanel {
    fn default() -> Self {
        Self {
            width: 260.0,
            height: None,
            minimized: false,
            section_folded: false,
            measure_folded: false,
            colors_folded: false,
            drawing_folded: false,
        }
    }
}

impl ToolPanel {
    pub const WIDTH: std::ops::RangeInclusive<f32> = 210.0..=560.0;
    pub const MIN_HEIGHT: f32 = 110.0;

    /// Maximum height in a 3D view of this height.
    pub fn max_height(&self, viewport: f32) -> f32 {
        let most = (viewport - 20.0).max(Self::MIN_HEIGHT);
        let wanted = self.height.unwrap_or(viewport * 0.6);
        wanted.clamp(Self::MIN_HEIGHT, most)
    }
}

impl View {
    /// Name (translation message) and color.
    pub const BACKGROUNDS: [(&'static str, [u8; 3]); 4] = [
        (id!("background-blue-gray"), [158, 171, 189]),
        (id!("background-white"), [255, 255, 255]),
        (id!("background-gray"), [110, 114, 120]),
        (id!("background-dark"), [30, 33, 38]),
    ];
    pub const GHOST_ALPHA: std::ops::RangeInclusive<f32> = 0.03..=0.6;
    pub const SPEED: std::ops::RangeInclusive<f32> = 0.25..=3.0;

    pub const EYE_HEIGHT: std::ops::RangeInclusive<f32> = 1.0..=2.2;
    pub const WALK_FOV: std::ops::RangeInclusive<f32> = 40.0..=90.0;

    /// Zoom steps for a scroll of `scroll` points.
    pub fn zoom_steps(&self, scroll: f32) -> f32 {
        let sign = if self.invert_zoom { -1.0 } else { 1.0 };
        sign * scroll / 60.0 * self.zoom_speed
    }
}

impl Prefs {
    /// Where they are kept in the file the window library writes.
    pub const KEY: &str = "clareza-prefs";

    /// What was saved, read before the window exists: the choice of the
    /// graphics adapter comes before the library hands over its file.
    pub fn saved(app_id: &str) -> Self {
        eframe::storage_dir(app_id)
            .and_then(|dir| std::fs::read_to_string(dir.join("app.ron")).ok())
            .and_then(|text| Self::from_app_file(&text))
            .unwrap_or_default()
    }

    fn from_app_file(text: &str) -> Option<Self> {
        let all: BTreeMap<String, String> = ron::from_str(text).ok()?;
        Some(Self::from_json(all.get(Self::KEY)?))
    }

    /// Reads what was saved. Anything missing or invalid stays at the default.
    pub fn from_json(text: &str) -> Self {
        let mut p: Self = serde_json::from_str(text).unwrap_or_else(|_| Self::salvage(text));
        let limit = |v: &mut f32, min: f32, max: f32| *v = v.clamp(min, max);
        let c = &mut p.checks;
        for v in [
            &mut c.hard_mm,
            &mut c.hard_vertical_mm,
            &mut c.soft_mm,
            &mut c.duplicates_mm,
        ] {
            limit(v, 0.0, Checks::MAX_MM);
        }
        let (min, max) = Checks::COMPARE_MM.into_inner();
        limit(&mut c.compare_mm, min, max);
        let (min, max) = View::GHOST_ALPHA.into_inner();
        limit(&mut p.view.ghost_alpha, min, max);
        let (min, max) = View::SPEED.into_inner();
        limit(&mut p.view.orbit_speed, min, max);
        limit(&mut p.view.zoom_speed, min, max);
        let (min, max) = View::EYE_HEIGHT.into_inner();
        limit(&mut p.view.eye_height, min, max);
        let (min, max) = View::WALK_FOV.into_inner();
        limit(&mut p.view.walk_fov, min, max);
        let (min, max) = ToolPanel::WIDTH.into_inner();
        limit(&mut p.panel.width, min, max);
        p
    }

    /// Something does not fit, for example saved by another version: only that
    /// goes back to the default, not everything.
    fn salvage(text: &str) -> Self {
        fn fits(v: &Value) -> bool {
            Prefs::deserialize(v).is_ok()
        }
        fn keep(all: &mut Value, path: &str, saved: Value) {
            let Some(place) = all.pointer_mut(path) else {
                return;
            };
            let before = std::mem::replace(place, saved.clone());
            if fits(all) {
                return;
            }
            let inside = matches!((&before, &saved), (Value::Object(_), Value::Object(_)));
            if let Some(place) = all.pointer_mut(path) {
                *place = before;
            }
            let (true, Value::Object(saved)) = (inside, saved) else {
                return;
            };
            for (key, value) in saved {
                let Some(Value::Object(place)) = all.pointer_mut(path) else {
                    return;
                };
                // What the default does not have, such as an extension.
                let new = !place.contains_key(&key);
                place.entry(key.clone()).or_insert(Value::Null);
                let key_path = key.replace('~', "~0").replace('/', "~1");
                keep(all, &format!("{path}/{key_path}"), value);
                if new
                    && !fits(all)
                    && let Some(Value::Object(place)) = all.pointer_mut(path)
                {
                    place.remove(&key);
                }
            }
        }
        let Ok(saved) = serde_json::from_str(text) else {
            return Self::default();
        };
        let mut all = serde_json::to_value(Self::default()).unwrap_or_default();
        keep(&mut all, "", saved);
        Self::deserialize(&all).unwrap_or_default()
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }
}

#[cfg(test)]
#[path = "prefs_tests.rs"]
mod tests;
