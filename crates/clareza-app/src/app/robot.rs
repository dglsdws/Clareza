//! Uses the program with no window, through mouse and keyboard: for the images of
//! the documentation and for the tests of what people click.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use clareza_core::help;
use eframe::App;
use eframe::egui::epaint::ClippedShape;
use eframe::egui::{
    Color32, Event, Key, Modifiers, PointerButton, RawInput, Shape, Vec2, pos2, vec2,
};
use eframe::egui_wgpu::RenderState;

use super::*;

/// Size of the window, in points.
pub(super) const WINDOW: Vec2 = vec2(1280.0, 760.0);
/// The images are sharp on high-density screens too.
pub(super) const SCALE: f32 = 1.5;
/// Longest wait for a file or a check.
pub(super) const PATIENCE: Duration = Duration::from_secs(120);

/// What is written on the screen.
pub(super) struct Text {
    pub text: String,
    pub rect: Rect,
}

pub(super) struct Robot {
    pub ctx: egui::Context,
    pub app: ClarezaApp,
    pub frame: eframe::Frame,
    pub gpu: Option<RenderState>,
    pub time: f64,
    pub shapes: Vec<ClippedShape>,
    pub texts: Vec<Text>,
    /// The next step closes the window.
    closing: bool,
    /// The program asked not to close it.
    stays: bool,
    /// Numbers over the parts the page explains, from 1.
    pub marks: Vec<Pos2>,
    pub lang: &'static str,
    /// Where the images go.
    pub out: PathBuf,
}

fn pointer(pos: Pos2, button: PointerButton, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

/// Without the icon that comes before the words.
fn words(text: &str) -> &str {
    let icon = |c: char| c.is_whitespace() || ('\u{e000}'..='\u{f8ff}').contains(&c);
    text.trim_matches(icon)
}

fn texts_in(shape: &Shape, clip: Rect, out: &mut Vec<Text>) {
    match shape {
        Shape::Vec(all) => all.iter().for_each(|s| texts_in(s, clip, out)),
        Shape::Text(t) => {
            let rect = t.galley.rect.translate(t.pos.to_vec2());
            if clip.contains(rect.center()) {
                let text = words(t.galley.text()).to_owned();
                out.push(Text { text, rect });
            }
        }
        _ => {}
    }
}

fn draw_marks(ctx: &egui::Context, marks: &[Pos2]) {
    let layer = egui::LayerId::new(egui::Order::Tooltip, egui::Id::unique("shots-marks"));
    let painter = ctx.layer_painter(layer);
    for (i, at) in marks.iter().enumerate() {
        let edge = egui::Stroke::new(2.0, Color32::WHITE);
        painter.circle(*at, 14.0, Color32::from_rgb(200, 40, 40), edge);
        let font = egui::FontId::proportional(17.0);
        let number = (i + 1).to_string();
        painter.text(
            *at,
            egui::Align2::CENTER_CENTER,
            number,
            font,
            Color32::WHITE,
        );
    }
}

/// Only the settings, with the language.
pub(super) struct Stored(String);

impl Stored {
    /// The language belongs to the whole process. Without it, the program would
    /// start in that of the computer, also for the tests running at the time.
    pub fn with_language(code: &str) -> Self {
        let mut prefs = Prefs::default();
        prefs.language.code = Some(code.into());
        Self(prefs.to_json())
    }
}

impl eframe::Storage for Stored {
    fn get_string(&self, key: &str) -> Option<String> {
        (key == Prefs::KEY).then(|| self.0.clone())
    }
    fn set_string(&mut self, _: &str, _: String) {}
    fn remove_string(&mut self, _: &str) {}
    fn flush(&mut self) {}
}

impl Robot {
    /// Without a graphics card, everything but the 3D view and the images.
    pub fn new(lang: &'static str, gpu: Option<RenderState>) -> Self {
        let ctx = egui::Context::default();
        let mut cc = eframe::CreationContext::_new_kittest(ctx.clone());
        cc.wgpu_render_state = gpu.clone();
        let stored = Stored::with_language(lang);
        cc.storage = Some(&stored);
        let mut app = ClarezaApp::new(&cc, Vec::new());
        app.prefs.updates.when = crate::prefs::CheckUpdates::Never;
        app.prefs.company = "Studio".into();
        // Those installed on this computer stay out.
        app.extensions.skip();
        let mut frame = eframe::Frame::_new_kittest();
        frame.wgpu_render_state = gpu.clone();
        let mut robot = Self {
            ctx,
            app,
            frame,
            gpu,
            time: 0.0,
            shapes: Vec::new(),
            texts: Vec::new(),
            closing: false,
            stays: false,
            marks: Vec::new(),
            lang,
            out: PathBuf::new(),
        };
        robot.settle();
        robot
    }

    pub fn open(&mut self, models: &[PathBuf]) {
        self.app.open_paths(models.to_vec(), &self.ctx);
        self.settle();
    }

    /// The text in the language of the images.
    pub fn say(&self, en: &'static str, pt: &'static str) -> &'static str {
        if self.lang == "en" { en } else { pt }
    }

    pub fn step(&mut self, events: Vec<Event>) {
        self.time += 1.0 / 60.0;
        let mut input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, WINDOW)),
            max_texture_side: Some(8192),
            time: Some(self.time),
            focused: true,
            events,
            ..Default::default()
        };
        let window = input.viewports.entry(input.viewport_id).or_default();
        window.native_pixels_per_point = Some(SCALE);
        window.focused = Some(true);
        if std::mem::take(&mut self.closing) {
            window.events.push(egui::ViewportEvent::Close);
        }
        let (app, frame, marks) = (&mut self.app, &mut self.frame, &self.marks);
        let mut out = self.ctx.run_ui(input, |ui| {
            app.logic(&ui.ctx().clone(), frame);
            app.ui(ui, frame);
            draw_marks(ui.ctx(), marks);
        });
        let stays = |c: &_| matches!(c, egui::ViewportCommand::CancelClose);
        self.stays |= (out.viewport_output.values()).any(|v| v.commands.iter().any(stays));
        if let Some(gpu) = &self.gpu {
            let mut painter = gpu.renderer.write();
            for (id, deltas) in &out.textures_delta.set {
                for d in deltas {
                    painter.update_texture(&gpu.device, &gpu.queue, *id, d);
                }
            }
            for id in &out.textures_delta.free {
                painter.free_texture(id);
            }
        }
        out.textures_delta.clear();
        self.shapes = std::mem::take(&mut out.shapes);
        self.texts.clear();
        for s in &self.shapes {
            texts_in(&s.shape, s.clip_rect, &mut self.texts);
        }
    }

    pub fn busy(&self) -> bool {
        let a = &self.app;
        !a.loading.is_empty()
            || (a.pending_session.as_ref()).is_some_and(|p| p.is_searching())
            || (a.upload_pending && self.gpu.is_some())
            || a.verify.is_running()
            || a.integrity.is_running()
            || a.clash.is_running()
            || a.ids.is_running()
            || a.diff.is_running()
            || (a.script.is_running() && !a.script.is_asking())
            || a.panels.is_reading()
            || a.fix.as_ref().is_some_and(|f| f.is_trying())
            || (a.lives.is_busy() && !a.script.is_asking())
    }

    /// Until nothing is running and the animations have ended.
    pub fn settle(&mut self) {
        let start = Instant::now();
        let mut still = 0;
        while still < 30 {
            self.step(Vec::new());
            still += 1;
            if self.busy() {
                still = 0;
                assert!(start.elapsed() < PATIENCE, "something never finishes");
                std::thread::sleep(Duration::from_millis(5));
            }
        }
    }

    /// The last one drawn with these words: what opened last is on top.
    pub fn find(&self, text: &str) -> Option<Rect> {
        let found = self.texts.iter().rev().find(|t| t.text == text);
        found.map(|t| t.rect)
    }

    #[track_caller]
    pub fn place(&self, text: &str) -> Rect {
        self.find(text).unwrap_or_else(|| {
            let seen: Vec<_> = self.texts.iter().map(|t| t.text.as_str()).collect();
            panic!("“{text}” is not on the screen, only: {seen:?}")
        })
    }

    pub fn press(&mut self, pos: Pos2, button: PointerButton) {
        self.point_and_press(pos, button);
        self.settle();
    }

    /// Without waiting for what is running.
    pub fn point_and_press(&mut self, pos: Pos2, button: PointerButton) {
        self.step(vec![Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            self.step(vec![Event::PointerButton {
                pos,
                button,
                pressed,
                modifiers: Modifiers::NONE,
            }]);
        }
    }

    #[track_caller]
    pub fn click(&mut self, text: &str) {
        let at = self.place(text).center();
        self.press(at, PointerButton::Primary);
    }

    /// The highest one on the screen.
    #[track_caller]
    pub fn click_first(&mut self, text: &str) {
        let all = self.texts.iter().filter(|t| t.text == text);
        let first = all.min_by_key(|t| t.rect.top() as i32);
        let at = first.map_or_else(|| self.place(text), |t| t.rect).center();
        self.press(at, PointerButton::Primary);
    }

    /// Turns the wheel over a list until the item shows up.
    #[track_caller]
    pub fn scroll_to(&mut self, text: &str, over: &str) {
        let at = self.place(over).center();
        for _ in 0..50 {
            if self.find(text).is_some() {
                break;
            }
            self.step(vec![
                Event::PointerMoved(at),
                Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Line,
                    delta: vec2(0.0, -1.0),
                    phase: egui::TouchPhase::Move,
                    source: egui::MouseWheelSource::Unknown,
                    modifiers: Modifiers::NONE,
                },
            ]);
            self.settle();
        }
        self.place(text);
    }

    #[track_caller]
    pub fn double_click(&mut self, text: &str) {
        let at = self.place(text).center();
        self.step(vec![Event::PointerMoved(at)]);
        for pressed in [true, false, true, false] {
            self.step(vec![Event::PointerButton {
                pos: at,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            }]);
        }
        self.settle();
    }

    #[track_caller]
    pub fn right_click(&mut self, text: &str) {
        let at = self.place(text).center();
        self.press(at, PointerButton::Secondary);
    }

    /// The field on the right of these words.
    #[track_caller]
    pub fn click_beside(&mut self, text: &str) {
        let r = self.place(text);
        self.press(pos2(r.right() + 40.0, r.center().y), PointerButton::Primary);
    }

    /// Drags and does not let go: the button goes up in [`Self::release`].
    pub fn drag(&mut self, from: Pos2, to: Pos2, button: PointerButton) {
        self.step(vec![Event::PointerMoved(from)]);
        self.step(vec![pointer(from, button, true)]);
        self.step(vec![Event::PointerMoved(from + (to - from) * 0.2)]);
        self.step(vec![Event::PointerMoved(to)]);
        self.settle();
    }

    pub fn release(&mut self, at: Pos2, button: PointerButton) {
        self.step(vec![pointer(at, button, false)]);
        self.settle();
    }

    pub fn write(&mut self, text: &str) {
        self.step(vec![Event::Text(text.into())]);
        self.settle();
    }

    pub fn key(&mut self, key: Key, modifiers: Modifiers) {
        for pressed in [true, false] {
            self.step(vec![Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers,
            }]);
        }
        self.settle();
    }

    /// The person closes the window. True: the program asks it to stay open.
    pub fn quit(&mut self) -> bool {
        self.closing = true;
        self.step(Vec::new());
        let stays = std::mem::take(&mut self.stays);
        self.settle();
        stays
    }

    /// The page that the Help button opens now.
    #[track_caller]
    pub fn helps_with(&self, page: help::Page) {
        assert_eq!(self.app.help_page(), page);
    }

    pub fn whole(&self) -> Rect {
        Rect::from_min_size(Pos2::ZERO, WINDOW)
    }

    /// The panels on the left of the 3D view.
    pub fn left_panel(&self) -> Rect {
        let view = self.app.viewport_rect;
        Rect::from_min_max(pos2(0.0, view.top()), view.left_bottom())
    }

    pub fn window(&self, id: &str) -> Rect {
        let id = egui::Id::unique(id.to_owned());
        let rect = self.ctx.memory(|m| m.area_rect(id));
        rect.unwrap_or_else(|| panic!("the window {id:?} is closed"))
    }

    /// A button of a group of the ribbon. Several groups have a "Panel".
    #[track_caller]
    pub fn in_ribbon(&self, group: &str, button: &str) -> Rect {
        let bottom = self.app.viewport_rect.top();
        let named = |name: &str, near: f32| {
            (self.texts.iter())
                .filter(|t| t.rect.bottom() < bottom && t.text.replace('\n', " ") == name)
                .map(|t| t.rect)
                .min_by_key(|r| (r.center().x - near).abs() as i32)
        };
        // The title is below the buttons.
        let title = (self.texts.iter())
            .filter(|t| t.rect.bottom() < bottom && t.text == group)
            .map(|t| t.rect)
            .max_by_key(|r| r.center().y as i32);
        title
            .and_then(|t| named(button, t.center().x))
            .unwrap_or_else(|| panic!("no “{button}” in “{group}”"))
    }

    #[track_caller]
    pub fn click_in_ribbon(&mut self, group: &str, button: &str) {
        let at = self.in_ribbon(group, button).center();
        self.press(at, PointerButton::Primary);
    }

    /// The whole group, with its title.
    #[track_caller]
    pub fn ribbon_group(&self, group: &str, buttons: &[&str]) -> Rect {
        let mut around = self.in_ribbon(group, group);
        for b in buttons {
            around |= self.in_ribbon(group, b);
        }
        Rect::from_x_y_ranges(
            around.left() - 12.0..=around.right() + 12.0,
            around.top() - 40.0..=around.bottom() + 4.0,
        )
    }
}
