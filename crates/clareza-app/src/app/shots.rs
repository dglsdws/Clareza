//! Screenshots of the documentation (`cargo xtask screenshots`).
//!
//! The program runs with no window and is used through mouse and keyboard, in
//! the order of the pages: when a step of the documentation no longer works,
//! this stops and says at which one.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use clareza_core::help;
use clareza_core::rules::RuleGroup;
use clareza_core::sheets::{read_xlsx, to_xlsx};
use clareza_core::table::{Column, Condition, Op, TableConfig};
use clareza_model::Measure;
use eframe::egui::{Event, Key, Modifiers, PointerButton, Vec2, pos2, vec2};
use eframe::egui_wgpu::{
    RenderState, RendererOptions, ScreenDescriptor, WgpuConfiguration, WgpuSetup, wgpu,
};

use super::robot::{PATIENCE, Robot, SCALE, WINDOW};
use super::*;
use crate::file_dialog::will_choose;
use crate::renderer::read_image;

fn graphics() -> RenderState {
    let mut options = WgpuConfiguration::default();
    crate::gpu::configure(&mut options, true);
    let WgpuSetup::CreateNew(_) = &options.wgpu_setup else {
        unreachable!("the default creates a new one")
    };
    pollster::block_on(async {
        let instance = options.wgpu_setup.new_instance().await;
        RenderState::create(&options, &instance, None, RendererOptions::default()).await
    })
    .expect("no graphics adapter")
}

impl Robot {
    /// Saves this part of the window.
    fn shoot(&mut self, name: &str, part: Rect) {
        // No tooltip and nothing lit under the mouse.
        self.step(vec![Event::PointerGone]);
        self.settle();
        self.save(name, part);
    }

    /// As it is, with the mouse where it is.
    fn save(&mut self, name: &str, part: Rect) {
        let [w, h] = [WINDOW.x, WINDOW.y].map(|v| (v * SCALE).round() as u32);
        let screen = ScreenDescriptor {
            size_in_pixels: [w, h],
            pixels_per_point: SCALE,
        };
        let gpu = self.gpu.as_ref().expect("images need a graphics card");
        let jobs = self.ctx.tessellate(self.shapes.clone(), SCALE);
        let device = &gpu.device;
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("clareza-window"),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: gpu.target_format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = texture.create_view(&Default::default());
        let mut encoder = device.create_command_encoder(&Default::default());
        let mut painter = gpu.renderer.write();
        let extra = painter.update_buffers(device, &gpu.queue, &mut encoder, &jobs, &screen);
        gpu.queue.submit(extra);
        {
            let pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("clareza-window"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                    depth_slice: None,
                })],
                ..Default::default()
            });
            painter.render(&mut pass.forget_lifetime(), &jobs, &screen);
        }
        drop(painter);
        let image = read_image(gpu, encoder, &texture, [w, h]).unwrap();

        let part = part.intersect(Rect::from_min_size(Pos2::ZERO, WINDOW));
        let [x0, y0, x1, y1] =
            [part.left(), part.top(), part.right(), part.bottom()].map(|v| (v * SCALE) as usize);
        let mut cut = Vec::new();
        for y in y0..y1 {
            let row = y * w as usize * 4;
            cut.extend_from_slice(&image[row + x0 * 4..row + x1 * 4]);
        }
        let png = clareza_core::session::encode_png((x1 - x0) as u32, (y1 - y0) as u32, &cut);
        std::fs::write(self.out.join(format!("{name}.png")), png.unwrap()).unwrap();
    }
}

/// The page "The window".
fn the_window(r: &mut Robot, models: &[PathBuf]) {
    r.open(models);
    let view = r.app.viewport_rect;
    r.press(view.center(), PointerButton::Primary);
    assert!(
        !r.app.project.view.selected.is_empty(),
        "nothing under the mouse"
    );
    let panel = |r: &Robot, name: &str| r.place(name).right_top() + vec2(22.0, 8.0);
    r.marks = vec![
        r.place(t!("ribbon-extensions")).right_center() + vec2(30.0, 0.0),
        r.place(t!("nav-filters")).right_center() + vec2(40.0, 0.0),
        view.center_top() + vec2(0.0, 30.0),
        panel(r, t!("pane-properties")),
        pos2(view.center().x, WINDOW.y - 18.0),
    ];
    r.shoot("window", r.whole());
    r.marks.clear();

    let tab = r.place(t!("pane-properties")).center();
    let to = view.center_bottom() - vec2(0.0, 60.0);
    r.drag(tab, to, PointerButton::Primary);
    assert!(r.app.dock.dragging(), "the panel does not move");
    r.save("move-panel", r.whole());
    r.key(Key::Escape, Modifiers::NONE);
    r.release(to, PointerButton::Primary);
    r.key(Key::Escape, Modifiers::NONE);
    assert!(r.app.project.view.selected.is_empty());
}

type Page = fn(&mut Robot, &[PathBuf]);

const PAGES: [(&str, Page); 33] = [
    ("file-information", file_information),
    ("install", install),
    ("window", the_window),
    ("first-project", first_project),
    ("open-and-save", open_and_save),
    ("settings", settings),
    ("camera", camera),
    ("walk", walk),
    ("selection", selection),
    ("section", section_page),
    ("measurement", measurement),
    ("colors", colors),
    ("check-all", check_all),
    ("report", report),
    ("ids", ids),
    ("rules", rules),
    ("integrity", integrity),
    ("duplicates", duplicates),
    ("clashes", clashes),
    ("issues", issues),
    ("revisions", revisions),
    ("table", table),
    ("editing", editing),
    ("cleaning", cleaning),
    ("navigator", navigator_page),
    ("models", models_page),
    ("properties", properties_page),
    ("panels", panels_page),
    ("scripts", scripts_page),
    ("drawing", drawing_page),
    ("sheet", sheet_page),
    ("extension", extension_page),
    ("connect-ai", connect_ai),
];

const RULES: &str = include_str!("shots_rules.json");
const IDS: &str = include_str!("shots.ids");

/// The page "Install".
fn install(r: &mut Robot, _: &[PathBuf]) {
    r.shoot("start", r.whole());
}

/// The page "First project".
fn first_project(r: &mut Robot, models: &[PathBuf]) {
    r.open(models);
    r.shoot("models-open", r.whole());

    let name = r.say("Minimum door width", "Largura mínima das portas");
    r.click(t!("ribbon-check"));
    r.click_in_ribbon(t!("rules"), t!("ribbon-panel"));
    r.click(t!("rules-rule"));
    r.write(name);
    r.click_first(t!("rules-condition"));
    r.click(t!("class"));
    r.click(t!("table-value-hint"));
    r.write("IfcDoor");
    r.click(t!("rules-condition"));
    r.scroll_to(t!("measure-width"), t!("storey"));
    r.click(t!("measure-width"));
    // The last one: the first condition also says it.
    r.click(t!("op-equals"));
    r.click(t!("op-at-least"));
    r.click(t!("table-value-hint"));
    r.write("90 cm");
    r.shoot("new-rule", r.window("clareza-rule"));
    r.click(t!("rules-save"));
    r.click(name);
    r.click_in_ribbon(t!("rules"), t!("ribbon-isolate-failures"));
    r.shoot("rule-failed", r.whole());
    r.key(Key::H, Modifiers::SHIFT);

    r.click(t!("check-all"));
    r.shoot("summary", r.left_panel());

    r.click_in_ribbon(t!("rules"), t!("ribbon-panel"));
    r.right_click(name);
    r.click(t!("rules-issue-failed"));
    r.click_beside(t!("issue-created-by"));
    r.write("Ana");
    r.shoot("new-issue", r.window("clareza-new-issue"));
    r.click(t!("create-issue"));
    r.shoot("issue", r.left_panel());

    r.click(t!("ribbon-check"));
    r.click_in_ribbon(t!("ribbon-session"), t!("ribbon-report"));
    r.shoot("report", r.window("clareza-report"));
    r.click_in_ribbon(t!("ribbon-session"), t!("ribbon-report"));
}

/// The page "Open and save".
fn open_and_save(r: &mut Robot, models: &[PathBuf]) {
    r.open(models);
    r.click(t!("ribbon-file"));
    let menu = r.place(t!("ribbon-save-session-as")) | r.place(t!("ribbon-exit"));
    r.shoot(
        "file-menu",
        Rect::from_min_max(Pos2::ZERO, menu.max + vec2(110.0, 24.0)),
    );
}

/// The page "Settings".
fn settings(r: &mut Robot, _: &[PathBuf]) {
    r.key(Key::Comma, Modifiers::COMMAND);
    r.helps_with(help::Page::Settings);
    for (image, page) in [
        ("settings-appearance", t!("settings-view")),
        ("settings-units", t!("settings-units")),
    ] {
        r.click(page);
        r.shoot(image, r.window("clareza-settings"));
    }
}

/// The page "Camera and views".
fn camera(r: &mut Robot, models: &[PathBuf]) {
    r.open(models);
    let fit = r.ribbon_group(t!("fit"), &[t!("ribbon-fit-all"), t!("selection")]);
    let buttons = [
        t!("ribbon-back"),
        t!("ribbon-views"),
        t!("ribbon-save-view"),
    ];
    let mut buttons = fit | r.ribbon_group(t!("ribbon-camera"), &buttons);
    buttons.min = Pos2::ZERO;
    r.helps_with(help::Page::CameraAndViews);
    r.shoot("camera-buttons", buttons);
    let save = |r: &mut Robot, name: &str| {
        if r.find(t!("session-view-name-hint")).is_none() {
            r.app.open_pane(Pane::Viewpoints);
            r.settle();
        }
        r.click(t!("session-view-name-hint"));
        r.write(name);
        r.key(Key::Enter, Modifiers::NONE);
        // It is taken from the window, which does not exist here.
        let mut view = r.app.view_with_image();
        let last = r.app.project.views.last_mut().unwrap();
        last.snapshot = view.snapshot.take();
        r.app.view_thumbs.clear();
        r.settle();
    };
    save(r, r.say("Overview", "Vista geral"));
    r.click_in_ribbon(t!("ribbon-camera"), t!("orthographic"));
    r.click_in_ribbon(t!("ribbon-camera"), t!("ribbon-views"));
    r.click(t!("view-left"));
    r.app.fit_all();
    r.settle();
    save(r, r.say("West side", "Fachada oeste"));
    r.shoot("views", r.whole());
}

/// The page "Walk and fly".
fn walk(r: &mut Robot, models: &[PathBuf]) {
    r.open(models);
    r.click_in_ribbon(t!("ribbon-move"), t!("ribbon-walk"));
    let waiting = SearchFilter {
        query: "CENTRAL WAITING".into(),
        ..Default::default()
    };
    let room = r.app.project.scene.index.search(&waiting)[0];
    let (lo, hi) = r.app.project.scene.geometry.elements[room].bounds;
    let floor = (Vec3::from(lo) + Vec3::from(hi)).with_z(2.0 * lo[2] + 0.04) / 2.0;
    r.app.walk_to(floor);
    r.settle();
    // Looks along the building.
    let at = r.app.viewport_rect.center();
    for _ in 0..4 {
        r.drag(at, at + vec2(200.0, 0.0), PointerButton::Secondary);
        r.release(at + vec2(200.0, 0.0), PointerButton::Secondary);
    }
    let right = |pressed| Event::Key {
        key: Key::D,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: Modifiers::NONE,
    };
    r.step(vec![right(true)]);
    for _ in 0..70 {
        r.step(Vec::new());
    }
    r.step(vec![right(false)]);
    r.helps_with(help::Page::WalkAndFly);
    r.shoot("walk", r.app.viewport_rect);
}

/// The page "Selection and visibility".
fn selection(r: &mut Robot, models: &[PathBuf]) {
    r.open(models);
    // The loading dock.
    let view = r.app.viewport_rect;
    let from = view.min + vec2(545.0, 545.0);
    let to = view.min + vec2(330.0, 385.0);
    r.drag(from, to, PointerButton::Primary);
    r.save("select-area", view);
    r.release(to, PointerButton::Primary);
    let save = |r: &mut Robot, name: &str| {
        r.app.open_pane(Pane::SelectionSets);
        r.settle();
        r.click(t!("nav-set-name-hint"));
        r.write(name);
        // There is a “Save” in the ribbon and in Properties too.
        let save = pos2(r.left_panel().right() - 40.0, r.place(name).center().y);
        r.press(save, PointerButton::Primary);
    };
    save(r, r.say("Loading dock", "Doca de carga"));
    r.app.open_pane(Pane::Tree);
    r.settle();
    r.scroll_to("Clinic_HVAC.ifc", "Clinic_Architectural.ifc");
    r.click("Clinic_HVAC.ifc");
    r.click_in_ribbon(t!("ribbon-visibility"), "X-Ray");
    r.shoot("x-ray", r.whole());
    save(r, r.say("Air conditioning", "Ar-condicionado"));
    let mut panel = r.left_panel();
    panel.max.y = panel.min.y + 150.0;
    r.helps_with(help::Page::Selection);
    r.shoot("selections", panel);
}

/// Types the upper limit of the section box, in the panel over the 3D view.
fn cut_above(r: &mut Robot, height: &str) {
    let panel = r.window("clareza-tools");
    let at = pos2(panel.right() - 30.0, r.place("Z").center().y);
    r.press(at, PointerButton::Primary);
    r.write(height);
    r.key(Key::Enter, Modifiers::NONE);
}

/// The page "Section".
fn section_page(r: &mut Robot, models: &[PathBuf]) {
    r.open(models);
    r.click(t!("ribbon-inspect"));
    r.click_in_ribbon(t!("section"), t!("ribbon-section-box"));
    cut_above(r, "0.6");
    r.shoot("section-box", r.app.viewport_rect);
    r.click_in_ribbon(t!("section"), t!("planes"));
    // X on and Z off.
    let box_of = |r: &Robot, axis| r.place(axis).left_center() - vec2(12.0, 0.0);
    for axis in ["X", "Z"] {
        let at = box_of(r, axis);
        r.press(at, PointerButton::Primary);
    }
    // The other side, to look at the cut from the front.
    let at = pos2(
        r.window("clareza-tools").right() - 23.0,
        r.place("X").center().y,
    );
    r.press(at, PointerButton::Primary);
    r.helps_with(help::Page::Section);
    r.shoot("section-planes", top(r, 0.72));
}

/// Without the tree, to have room for the panel beside the model.
fn wide(r: &mut Robot) {
    r.key(Key::Num1, Modifiers::COMMAND);
    r.app.fit_all();
    r.settle();
}

/// The 3D view without the empty part below the model.
fn top(r: &Robot, part: f32) -> Rect {
    let view = r.app.viewport_rect;
    Rect::from_min_size(view.min, view.size() * vec2(1.0, part))
}

/// The page "Measurement".
fn measurement(r: &mut Robot, models: &[PathBuf]) {
    r.open(models);
    wide(r);
    r.click(t!("ribbon-inspect"));
    // Closer to the loading dock, and to the right of the panel.
    let view = r.app.viewport_rect;
    let at = view.size() * vec2(0.6, 0.7);
    let (_, dock) = (r.app.pick_at(at.x, at.y, view.width(), view.height())).unwrap();
    r.app.project.camera.target = dock;
    r.app.project.camera.distance *= 0.5;
    r.app.project.camera.pan(130.0, 60.0, view.height());
    r.settle();
    let mut on = |tool: &str, points: &[Vec2]| {
        r.click_in_ribbon(t!("measurement"), tool);
        for p in points {
            r.press(view.min + *p, PointerButton::Primary);
        }
    };
    // The height of the wall, a clearance and two elevations.
    on(
        t!("point-to-point"),
        &[vec2(415.0, 210.0), vec2(415.5, 250.0)],
    );
    on(
        t!("between-elements"),
        &[vec2(557.0, 327.0), vec2(587.0, 280.0)],
    );
    on(t!("elevation"), &[vec2(367.0, 310.0), vec2(617.0, 387.0)]);
    on(t!("coord-title"), &[vec2(510.0, 360.0)]);
    assert_eq!(r.app.project.measure.places.len(), 1);
    r.helps_with(help::Page::Measurement);
    // Stops measuring, then clears the selection.
    r.key(Key::Escape, Modifiers::NONE);
    r.key(Key::Escape, Modifiers::NONE);
    r.shoot("measure", top(r, 0.8));
}

/// The page "Colors".
fn colors(r: &mut Robot, models: &[PathBuf]) {
    r.open(models);
    wide(r);
    r.click(t!("ribbon-inspect"));
    r.click_in_ribbon(t!("colors"), t!("class"));
    r.helps_with(help::Page::Colors);
    r.shoot("color-class", r.whole());
    r.click_in_ribbon(t!("section"), t!("ribbon-section-box"));
    cut_above(r, "0.6");
    r.click_in_ribbon(t!("colors"), t!("ribbon-property"));
    r.click(t!("tools-property-filter"));
    r.write("wallcommon · is");
    r.click("Pset_WallCommon · IsExternal");
    // Only the colors: the box disappears and its details are collapsed.
    r.click(t!("tools-show-box"));
    let title = r.place(t!("tools-show-box")).center() - vec2(0.0, 26.0);
    r.press(title, PointerButton::Primary);
    r.shoot("color-property", r.app.viewport_rect);
}

fn sample_rules(r: &Robot) -> Vec<RuleGroup> {
    let mut both: std::collections::HashMap<String, Vec<RuleGroup>> =
        serde_json::from_str(RULES).unwrap();
    both.remove(r.lang).unwrap()
}

/// The specification that nothing passes.
fn doors_spec(r: &Robot) -> &'static str {
    r.say(
        "Doors state their fire rating",
        "Portas têm resistência ao fogo",
    )
}

fn load_ids(r: &mut Robot) {
    let mut text = IDS.replace("{doors}", doors_spec(r));
    for (key, name) in [
        (
            "{title}",
            r.say(
                "Clinic information requirements",
                "Requisitos de informação da clínica",
            ),
        ),
        (
            "{external}",
            r.say(
                "Walls say if they are external",
                "Paredes dizem se são externas",
            ),
        ),
        (
            "{walls}",
            r.say(
                "The fire rating of walls is valid",
                "A resistência ao fogo das paredes é válida",
            ),
        ),
        (
            "{spaces}",
            r.say(
                "Spaces have a number and a name",
                "Ambientes têm número e nome",
            ),
        ),
        (
            "{columns}",
            r.say("Columns have a material", "Pilares têm material"),
        ),
    ] {
        text = text.replace(key, name);
    }
    let path = std::env::temp_dir().join("clareza-shots.ids");
    std::fs::write(&path, text).unwrap();
    r.app.load_ids_paths(vec![path]);
    r.settle();
}

/// The page "Check all".
fn check_all(r: &mut Robot, models: &[PathBuf]) {
    r.open(models);
    let mut groups = sample_rules(r);
    r.app.project.rules = groups.clone();
    r.app.project.rule_results.clear();
    r.app.rules.reset();
    load_ids(r);
    r.click(t!("ribbon-check"));
    let button = |r: &mut Robot| r.click_in_ribbon(t!("ribbon-session"), t!("check-all"));
    button(r);
    // The second time, one rule asks for less and another for more.
    let rules = &mut groups[0].rules;
    rules[0].require.conditions[0].value = "80 cm".into();
    rules[2].require.conditions[0].value = "2 m".into();
    r.app.project.rules = groups;
    r.app.project.rule_results.clear();
    r.app.rules.reset();
    r.settle();
    button(r);
    r.click(t!("checks-show-new"));
    r.helps_with(help::Page::CheckAll);
    r.shoot("check-all", r.whole());
}

/// The page "Report".
fn report(r: &mut Robot, models: &[PathBuf]) {
    r.open(models);
    r.app.project.rules = sample_rules(r);
    r.app.project.rule_results.clear();
    r.app.rules.reset();
    load_ids(r);
    let title = r.say("Medical and dental clinic", "Clínica médica e odontológica");
    r.app.report.options.project = title.into();
    r.click(t!("ribbon-check"));
    r.click_in_ribbon(t!("ribbon-session"), t!("check-all"));
    r.click_in_ribbon(t!("ribbon-session"), t!("ribbon-report"));
    r.helps_with(help::Page::Report);
    r.shoot("report-window", r.window("clareza-report"));
    // `cargo xtask screenshots` turns it into an image, with a browser.
    let path = r.out.join("report.html");
    let _ = std::fs::remove_file(&path);
    assert!(r.app.report.start_new(path, &Default::default()));
    while r.app.report.finished().is_none() {
        r.settle();
    }
    r.app.report.finished().unwrap().unwrap();
}

/// The page "IDS".
fn ids(r: &mut Robot, models: &[PathBuf]) {
    r.open(models);
    r.click(t!("ribbon-check"));
    load_ids(r);
    r.app.fit_all();
    r.click_in_ribbon("IDS", t!("ribbon-color"));
    let doors = r.place(&format!("{} (0/254)", doors_spec(r)));
    r.press(
        doors.left_center() - vec2(32.0, 0.0),
        PointerButton::Primary,
    );
    r.helps_with(help::Page::Ids);
    r.shoot("ids", r.whole());
}

/// The page "Integrity".
fn integrity(r: &mut Robot, models: &[PathBuf]) {
    r.open(models);
    r.click(t!("ribbon-check"));
    r.click_in_ribbon(t!("integrity"), t!("check"));
    r.app.fit_all();
    r.click_in_ribbon(t!("integrity"), t!("ribbon-color"));
    r.helps_with(help::Page::Integrity);
    r.shoot("integrity", r.whole());
}

/// The page "Duplicates".
fn duplicates(r: &mut Robot, models: &[PathBuf]) {
    r.open(models);
    r.click(t!("ribbon-check"));
    r.click_in_ribbon(t!("ribbon-geometry"), t!("ribbon-duplicates"));
    r.click(&format!("#12 · {}", t!("clash-identical")));
    r.helps_with(help::Page::Duplicates);
    r.shoot("duplicates", r.whole());
    r.click(&t!("n-of", n = 0, total = 34));
    r.click(t!("dup-button"));
    r.shoot("duplicates-remove", r.window("clareza-duplicates"));
    r.click(t!("cancel"));
}

/// The clash of a beam with the duct that goes through it.
fn beam_and_duct(r: &Robot) -> (u32, String) {
    let is = |label: &str, tag: &str| label.contains(tag);
    (r.app.project.clashes.iter())
        .find(|c| is(&c.label_a, "178975") && is(&c.label_b, "577357"))
        .map(|c| (c.id, format!("#{} · {}", c.id, c.metric_label())))
        .expect("the clash of the beam with the duct")
}

/// The page "Clashes".
fn clashes(r: &mut Robot, models: &[PathBuf]) {
    r.open(models);
    r.click(t!("ribbon-coordinate"));
    let buttons = [t!("ribbon-clash-detect"), t!("ribbon-color"), t!("isolate")];
    r.click_in_ribbon("Clashes", t!("ribbon-clash-detect"));
    r.shoot("clash-buttons", r.ribbon_group("Clashes", &buttons));

    let matrix = t!("clash-matrix", n = 3);
    r.click(&matrix);
    // The other ones are the status of each clash.
    r.click_first(t!("clash-test-new"));
    r.click(t!("clash-soft"));
    r.shoot("clash-matrix", r.left_panel());
    r.click(t!("cancel"));
    r.click(&matrix);

    let (_, duct) = beam_and_duct(r);
    r.click(t!("clash-search"));
    r.write("577357");
    // From the side with less in the way.
    r.app.project.camera.yaw += std::f32::consts::PI;
    r.click(&duct);
    r.helps_with(help::Page::Clashes);
    r.shoot("clash", r.whole());
}

/// The page "Issues".
fn issues(r: &mut Robot, models: &[PathBuf]) {
    r.open(models);
    r.app.project.author = "Ana".into();
    let question = r.say(
        "Does the ramp have a handrail on both sides?",
        "A rampa tem corrimão dos dois lados?",
    );
    r.app.new_manual_issue();
    r.settle();
    r.write(question);
    r.click(t!("create-issue"));

    r.click(t!("ribbon-check"));
    r.click_in_ribbon(t!("ribbon-geometry"), t!("ribbon-duplicates"));
    let copy = r.app.project.clashes[11].id;
    r.app.draft_from_clashes(&[copy]);
    r.settle();
    r.click(t!("create-issue"));

    r.click(t!("ribbon-coordinate"));
    r.click_in_ribbon("Clashes", t!("ribbon-clash-detect"));
    let (duct, _) = beam_and_duct(r);
    r.app.draft_from_clashes(&[duct]);
    r.settle();
    r.click(t!("create-issue"));

    let day = |n| clareza_core::issues::parse_due(n).unwrap();
    for (at, who, priority, due) in [
        (0, "Bruno", "Normal", "2030-03-15"),
        (1, "Carla", "Low", "2030-03-22"),
        (2, "Bruno", "High", "2030-03-08"),
    ] {
        let t = &mut r.app.project.issues[at].topic;
        t.assigned_to = who.into();
        t.priority = priority.into();
        t.due = day(due);
    }
    let last = r.app.project.issues[2].topic.guid.clone();
    r.app.open_issue(&last);
    r.settle();
    r.shoot("issue-details", r.whole());
    r.app.issues.open_detail(&r.app.project.issues, None);
    r.settle();
    r.helps_with(help::Page::Issues);
    r.shoot("issues", r.left_panel());
    r.click_in_ribbon("Issues", t!("ribbon-export"));
    r.shoot("export-bcf", r.window("clareza-bcf-export"));
}

/// Two revisions of the structure, made from the same file.
fn two_revisions(model: &Path) -> [PathBuf; 2] {
    const ADDED: [&str; 3] = [":177809'", ":162822'", ":162781'"];
    const REMOVED: [&str; 3] = [":177817'", ":162673'", ":162396'"];
    // A column to another place, a thinner slab and a property.
    const CHANGED: [(&str, &str, &str); 3] = [
        ("#95925=", "((-33.5", "((-34.5"),
        ("#90513=", ",0.11", ",0.21"),
        ("#523=", "(-0.12)", "(-0.05)"),
    ];
    let text = std::fs::read_to_string(model).unwrap();
    let without = |line: &str, tags: &[&str]| {
        let part = ["=IFCCOLUMN(", "=IFCBEAM("]
            .iter()
            .any(|c| line.contains(c));
        !(part && tags.iter().any(|t| line.contains(t)))
    };
    let mut old = String::new();
    for line in text.lines().filter(|l| without(l, &ADDED)) {
        let change = CHANGED.iter().find(|c| line.starts_with(c.0));
        match change {
            Some((_, new, before)) => {
                assert!(line.contains(new), "{line}");
                old += &line.replacen(new, before, 1);
            }
            None => old += line,
        }
        old.push('\n');
    }
    let new: Vec<&str> = text.lines().filter(|l| without(l, &REMOVED)).collect();
    let dir = std::env::temp_dir().join("clareza-shots");
    std::fs::create_dir_all(&dir).unwrap();
    [("R01", old), ("R02", new.join("\n"))].map(|(revision, text)| {
        let path = dir.join(format!("Clinic_Structural_{revision}.ifc"));
        std::fs::write(&path, text).unwrap();
        path
    })
}

/// The page "Revisions".
fn revisions(r: &mut Robot, models: &[PathBuf]) {
    let structure = |p: &&PathBuf| p.ends_with("Clinic_Structural.ifc");
    let [old, new] = two_revisions(models.iter().find(structure).unwrap());
    r.open(&[old]);
    r.open(&[new]);
    r.shoot("new-revision", r.window("clareza-new-revision"));
    r.click(t!("revision-replace"));
    r.click(t!("ribbon-coordinate"));
    r.helps_with(help::Page::Revisions);
    r.shoot("revisions", r.whole());
    r.click("M_W-Wide Flange-Column:W250X67:W250X67:162708");
    r.shoot("change", r.left_panel());
}

/// The panel on the right of the 3D view.
fn right_panel(r: &Robot) -> Rect {
    let view = r.app.viewport_rect;
    Rect::from_min_max(view.right_top(), pos2(WINDOW.x, view.bottom()))
}

/// The table with the doors of a storey.
fn doors(r: &mut Robot) {
    let any = |prop: &str| Column::Prop {
        pset: None,
        prop: prop.into(),
    };
    let equals = |column: Column, value: &str| Condition {
        column,
        op: Op::Equals,
        value: value.into(),
    };
    let width = Column::Measure(Measure::Width);
    r.click(t!("ribbon-data"));
    r.app.project.table = TableConfig {
        columns: vec![
            Column::Name,
            Column::Storey,
            width.clone(),
            Column::Measure(Measure::Height),
            any("Mark"),
            any("IsExternal"),
        ],
        conditions: vec![
            equals(Column::Class, "IfcDoor"),
            equals(Column::Storey, "Second Floor"),
        ],
        any: false,
        sort: Some((width, true)),
    };
    r.click_in_ribbon(t!("ribbon-query"), t!("table"));
}

/// The page "Table".
fn table(r: &mut Robot, models: &[PathBuf]) {
    r.open(&models[..1]);
    doors(r);
    r.click(t!("isolate"));
    r.app.fit_all();
    r.helps_with(help::Page::Table);
    r.shoot("table", r.whole());
}

/// The page "Editing".
fn editing(r: &mut Robot, models: &[PathBuf]) {
    r.open(&models[..1]);
    doors(r);
    let rows = r.app.project.table.rows(&r.app.project.scene.index, |_| "");
    let is_common = |i: &usize| {
        let name = &r.app.project.scene.index.records[*i].name;
        name.starts_with("M_Single-Flush")
    };
    let door = rows.iter().copied().find(is_common);
    r.click_in_ribbon(t!("ribbon-query"), t!("table"));
    r.app.select_geometry(door, false);
    // Seen through the walls.
    r.click(t!("ribbon-home"));
    r.click_in_ribbon(t!("ribbon-visibility"), "X-Ray");
    r.click(t!("ribbon-data"));
    r.app.fit_selection();
    r.settle();
    r.app.project.camera.distance *= 3.0;
    r.click_in_ribbon(t!("ribbon-editing"), t!("edit"));
    r.helps_with(help::Page::Editing);
    r.shoot("editing", r.whole());

    r.app.select_many(&rows);
    r.settle();
    r.click(t!("edit-pset-hint"));
    r.write("Pset_DoorCommon");
    r.click(t!("edit-property-hint"));
    r.write("FireRating");
    r.click_beside(t!("value"));
    r.write("EI 60");
    r.shoot("edit-many", right_panel(r));
}

/// The page "Cleaning".
fn cleaning(r: &mut Robot, models: &[PathBuf]) {
    // The one of the project with the most to clean, for its size.
    r.open(&[models[0].with_file_name("Clinic_Electrical.ifc")]);
    r.click(t!("ribbon-data"));
    r.click_in_ribbon(t!("ribbon-cleaning"), t!("ribbon-clean"));
    let start = Instant::now();
    while r.find(t!("clean-verified")).is_none() {
        assert!(start.elapsed() < PATIENCE, "the cleaning is not checked");
        r.settle();
    }
    r.helps_with(help::Page::Cleaning);
    r.shoot("cleaning", r.window("clareza-clean"));
}

/// The page "Navigator".
fn navigator_page(r: &mut Robot, models: &[PathBuf]) {
    r.open(&models[..1]);
    r.app.open_pane(Pane::Tree);
    r.settle();
    // Beside the name, so that the menu does not cover it.
    let at = r.place("First Floor").center() + vec2(150.0, 0.0);
    r.press(at, PointerButton::Secondary);
    let menu = r.place(t!("collapse-all")) | r.place(t!("nav-select-inside"));
    let mut part = r.left_panel();
    part.max = menu.max + vec2(24.0, 24.0);
    r.shoot("tree-menu", part);
    r.key(Key::Escape, Modifiers::NONE);

    let search = r.place(t!("nav-group-by")).center() - vec2(0.0, 26.0);
    r.press(search, PointerButton::Primary);
    r.write("IsExternal=true");
    let mut part = r.left_panel();
    part.max.y = part.min.y + 330.0;
    r.shoot("tree-search", part);
}

/// The page "Models and alignment".
fn models_page(r: &mut Robot, models: &[PathBuf]) {
    r.open(&models[..2]);
    r.app.open_pane(Pane::Models);
    r.settle();
    let mut part = r.left_panel();
    part.max.y = r.place(t!("nav-checks")).max.y + 60.0;
    r.shoot("models", part);

    // One of them came from another origin.
    let moving = r.app.project.scene.models[1].id;
    let off = Vec3::new(9.0, 0.0, 0.0);
    let mut adjust = r.app.project.scene.model(moving).unwrap().adjust;
    adjust.offset = off.as_dvec3();
    r.app.adjust_model(moving, adjust);
    r.app.set_color_mode(ColorMode::ByModel);
    r.app.show_tools = false;
    r.settle();
    let title =
        (r.texts.iter().map(|t| t.text.clone())).find(|t| t.contains("9.0") || t.contains("9,0"));
    r.click(&title.expect("the adjustment is not on the panel"));
    let before = r.app.project.scene.model(moving).unwrap().placement;
    r.click(t!("position-write"));
    let at = |r: &Robot, text: &str| r.place(text);
    let part = at(r, t!("position-title")) | at(r, t!("cancel"));
    r.shoot("write-position", part.expand(24.0));
    r.click(t!("position-write-ok"));
    let m = r.app.project.scene.model(moving).unwrap();
    assert!(m.adjust.is_identity() && !m.placement.abs_diff_eq(before, 1e-3));
    r.app.undo();
    r.settle();
    assert_eq!(r.app.project.scene.model(moving).unwrap().adjust, adjust);
    r.click(t!("nav-by-points"));
    let view = r.app.viewport_rect;
    let (w, h) = (view.width(), view.height());
    // The same corner, free in both.
    let mut corners = (0..(h as i32 / 6))
        .rev()
        .flat_map(|y| (0..(w as i32 / 6)).map(move |x| (x as f32 * 6.0, y as f32 * 6.0)));
    let found = corners.find_map(|at| {
        let (corner, true) = r.app.align_point_at(at.0, at.1, w, h)? else {
            return None;
        };
        r.app.click_point_align(at, w, h);
        let same = r
            .app
            .project
            .camera
            .project(corner - off, w, h)
            .and_then(|to| {
                // On the outline of the model, the exact place may be just outside.
                let near = [(0.0, 0.0), (0.0, -2.0), (0.0, 2.0), (-2.0, 0.0), (2.0, 0.0)];
                near.map(|(x, y)| (to.0 + x, to.1 + y))
                    .into_iter()
                    .find(|at| {
                        let there = r.app.align_point_at(at.0, at.1, w, h);
                        there.is_some_and(|(p, snapped)| snapped && p.distance(corner - off) < 0.05)
                    })
            });
        if same.is_none() {
            r.app.cancel_point_align();
        }
        same
    });
    let to = found.expect("no corner in common");
    r.step(vec![Event::PointerMoved(view.min + vec2(to.0, to.1))]);
    r.settle();
    r.save("align-points", r.whole());
}

/// The page "Properties".
fn properties_page(r: &mut Robot, models: &[PathBuf]) {
    r.open(&models[..1]);
    let pick = |r: &mut Robot, query: &str| {
        let query = SearchFilter {
            query: query.into(),
            ..Default::default()
        };
        let found = r.app.project.scene.index.search(&query)[0];
        r.app.select_geometry(Some(found), false);
        r.settle();
    };
    pick(r, "M_Single-Flush:0915 x 2134mm");
    r.shoot("properties", right_panel(r));
    pick(r, "CENTRAL WAITING");
    r.scroll_to(t!("window-location"), "GlobalId");
    r.shoot("properties-space", right_panel(r));
}

/// The page "File information".
fn file_information(r: &mut Robot, models: &[PathBuf]) {
    r.open(&models[..1]);
    let id = r.app.project.scene.models[0].id;
    let organizations = |r: &Robot| {
        let model = &r.app.project.scene.models[0].model;
        let all = model.instances_of("IfcOrganization", true);
        (all.iter())
            .map(|e| (e.name(), e.get_entities("Roles").len()))
            .collect::<Vec<_>>()
    };
    let before = organizations(r);
    r.app.file_info.model = Some(id);
    r.settle();
    r.scroll_to(t!("coord-distance"), "FILE_NAME");
    r.shoot("coordinates", r.window("clareza-file-info"));
    r.scroll_to(t!("file-info-role"), t!("coord-title"));
    r.click(t!("file-info-role"));
    r.scroll_to("Role *", "FamilyName");
    // Without saying which role, nothing is written.
    r.click(t!("file-info-apply"));
    assert!(r.app.error.take().is_some());
    r.click(t!("edit-missing-pick"));
    r.click("ARCHITECT");
    r.shoot("file-information", r.window("clareza-file-info"));
    r.click(t!("file-info-apply"));
    assert_eq!(r.app.error, None);
    let model = &r.app.project.scene.models[0].model;
    assert_eq!(model.instances_of("IfcActorRole", true).len(), 1);
    r.key(Key::Z, Modifiers::COMMAND);
    let model = &r.app.project.scene.models[0].model;
    assert!(model.instances_of("IfcActorRole", true).is_empty());
    assert_eq!(organizations(r), before);
}

/// The page "Panels and focus mode".
fn panels_page(r: &mut Robot, models: &[PathBuf]) {
    r.open(models);
    r.click(t!("ribbon-view"));
    let panels = [t!("ribbon-navigator"), t!("ribbon-all-panels")];
    let mut buttons = r.ribbon_group(t!("ribbon-panels"), &panels)
        | r.ribbon_group("Viewport", &["ViewCube", t!("ribbon-focus")]);
    buttons.min = Pos2::ZERO;
    r.helps_with(help::Page::Panels);
    r.shoot("view-buttons", buttons);
    r.key(Key::F11, Modifiers::NONE);
    r.shoot("focus-mode", r.whole());
}

/// The page "Scripts".
fn scripts_page(r: &mut Robot, models: &[PathBuf]) {
    r.open(models);
    r.click(t!("ribbon-extensions"));
    let scripts = t!("ribbon-scripts");
    r.click_in_ribbon(scripts, t!("ribbon-script"));
    r.click(t!("script-examples"));
    r.click(t!("script-example-count"));
    r.key(Key::Escape, Modifiers::NONE);
    r.click(t!("script-run"));
    r.helps_with(help::Page::Scripts);
    r.shoot("script-window", r.whole());
    r.app.prefs.script = r.app.prefs.script.replace(".items", ".itens");
    r.settle();
    r.click(t!("script-run"));
    r.shoot("script-error", r.window("clareza-script"));

    r.click(t!("script-examples"));
    r.click(t!("script-example-chart"));
    r.click(t!("script-run"));
    r.click_in_ribbon(scripts, t!("ribbon-script"));
    // One of the bars, and what it selects.
    r.click("IfcDoor");
    let chart = r.app.lives.place(&r.ctx);
    r.shoot("script-chart", chart);
}

/// What came from a spreadsheet, before it goes to the model, in the page
/// "Create an extension".
fn sheet_page(r: &mut Robot, models: &[PathBuf]) {
    r.open(&models[..1]);
    r.click(t!("ribbon-extensions"));
    let scripts = t!("ribbon-scripts");
    r.click_in_ribbon(scripts, t!("ribbon-script"));
    r.click(t!("script-examples"));
    r.click(t!("script-example-sheet"));
    r.click(t!("script-run"));
    r.click_in_ribbon(scripts, t!("ribbon-script"));
    let file = std::env::temp_dir().join(format!("clareza-shots-{}.xlsx", std::process::id()));
    will_choose(Some(file.clone()));
    r.click(r.say("Save spreadsheet", "Salvar planilha"));
    // What the user would do in Excel.
    let mut pages = read_xlsx(&std::fs::read(&file).unwrap()).unwrap();
    for row in pages[0].rows.iter_mut().skip(1).take(12) {
        row[3] = "P60".into();
    }
    std::fs::write(&file, to_xlsx(&pages).unwrap()).unwrap();
    will_choose(Some(file.clone()));
    r.click(r.say("Read spreadsheet", "Ler planilha"));
    let _ = std::fs::remove_file(file);
    assert_eq!(r.app.lives.error(), None);
    // It can only be applied after the script is done.
    std::thread::sleep(Duration::from_millis(500));
    r.settle();
    r.shoot("script-sheet", r.whole());
}

/// What a script draws over the model, in the page "Create an extension".
fn drawing_page(r: &mut Robot, models: &[PathBuf]) {
    r.open(&models[..2]);
    r.click(t!("ribbon-extensions"));
    let scripts = t!("ribbon-scripts");
    r.click_in_ribbon(scripts, t!("ribbon-script"));
    r.click(t!("script-examples"));
    r.click(t!("script-example-axes"));
    r.click(t!("script-run"));
    r.click_in_ribbon(scripts, t!("ribbon-script"));
    assert_eq!(r.app.lives.error(), None);
    r.click(r.say("Choose one in 3D", "Escolher uma no 3D"));
    let view = r.app.viewport_rect;
    // The window of the script covers the lower half.
    r.app.project.camera.distance *= 0.55;
    let row = |i: i32| view.center() + vec2(60.0, i as f32 * -4.0);
    let mut places = (0..40).map(row);
    while r.app.lives.is_picking() {
        let at = places.next().expect("no line in the middle of the view");
        r.press(at, PointerButton::Primary);
    }
    r.shoot("script-3d", r.whole());
}

/// An extension with its own tab, groups, menu and icon.
fn own_tab(r: &mut Robot, folder: &std::path::Path) {
    let about = r.say(
        r#"{ "name": "Frames", "tab": "Structure",
            "menus": [{ "name": "Export", "icon": "export" }],
            "buttons": [
                { "name": "Risk chart", "script": "a.lua", "group": "Analysis", "icon": "chart.png" },
                { "name": "Loads", "script": "a.lua", "group": "Analysis", "icon": "arrow-fat-lines-down", "size": "small" },
                { "name": "Supports", "script": "a.lua", "group": "Analysis", "icon": "triangle", "size": "small" },
                { "name": "To a table", "script": "a.lua", "group": "Results", "icon": "table", "menu": "Export" },
                { "name": "To text", "script": "a.lua", "group": "Results", "icon": "file-text", "menu": "Export" }] }"#,
        r#"{ "name": "Pórticos", "tab": "Estrutura",
            "menus": [{ "name": "Exportar", "icon": "export" }],
            "buttons": [
                { "name": "Gráfico de risco", "script": "a.lua", "group": "Análise", "icon": "chart.png" },
                { "name": "Cargas", "script": "a.lua", "group": "Análise", "icon": "arrow-fat-lines-down", "size": "small" },
                { "name": "Apoios", "script": "a.lua", "group": "Análise", "icon": "triangle", "size": "small" },
                { "name": "Para tabela", "script": "a.lua", "group": "Resultados", "icon": "table", "menu": "Exportar" },
                { "name": "Para texto", "script": "a.lua", "group": "Resultados", "icon": "file-text", "menu": "Exportar" }] }"#,
    );
    let own = folder.join("frames");
    std::fs::create_dir_all(&own).unwrap();
    std::fs::write(own.join("extension.json"), about).unwrap();
    std::fs::write(own.join("a.lua"), "return 1").unwrap();
    std::fs::write(own.join("chart.png"), include_bytes!("scripts/chart.png")).unwrap();
    r.app.reload_extensions();
    r.settle();
    r.click(r.say("Structure", "Estrutura"));
    let export = r.say("Export", "Exportar");
    r.click_in_ribbon(r.say("Results", "Resultados"), export);
    let mut area = r.whole();
    area.max = pos2(area.min.x + 760.0, area.min.y + 190.0);
    r.shoot("extension-tab", area);
    r.key(Key::Escape, Modifiers::NONE);
}

/// A check of an extension in "Check all".
fn own_check(r: &mut Robot, folder: &std::path::Path) {
    let about = r.say(
        r#"{ "name": "Escape", "checks": [{ "name": "Distance to a stair", "script": "stairs.lua",
            "about": "No space is more than 25 m from a stair" }] }"#,
        r#"{ "name": "Rotas de fuga", "checks": [{ "name": "Distância até uma escada", "script": "stairs.lua",
            "about": "Nenhum ambiente fica a mais de 25 m de uma escada" }] }"#,
    );
    let code = r.say(
        include_str!("shots_stairs_en.lua"),
        include_str!("shots_stairs_pt-BR.lua"),
    );
    let own = folder.join("escape");
    std::fs::create_dir_all(&own).unwrap();
    std::fs::write(own.join("extension.json"), about).unwrap();
    std::fs::write(own.join("stairs.lua"), code).unwrap();
    r.app.reload_extensions();
    r.settle();
    r.click(t!("ribbon-check"));
    r.click_in_ribbon(t!("ribbon-session"), t!("check-all"));
    let name = r.say(
        "Escape › Distance to a stair",
        "Rotas de fuga › Distância até uma escada",
    );
    r.click(t!("checks-show-problems"));
    r.scroll_to(name, t!("checks-show-problems"));
    let arrow = r.place(name).left_center() - vec2(30.0, 0.0);
    r.press(arrow, PointerButton::Primary);
    r.settle();
    r.click(&format!("{} (33)", t!("isolate")));
    r.shoot("extension-check", r.whole());
}

/// The page "Create an extension".
fn extension_page(r: &mut Robot, models: &[PathBuf]) {
    let folder = std::env::temp_dir().join(format!("clareza-shots-{}", r.lang));
    let _ = std::fs::remove_dir_all(&folder);
    extensions_ui::TEST_FOLDER.set(Some(folder.clone()));
    r.open(&models[..1]);
    r.click(t!("ribbon-extensions"));
    let scripts = t!("ribbon-scripts");
    r.click_in_ribbon(scripts, t!("ribbon-script"));
    r.click(t!("script-examples"));
    r.click(t!("script-example-count"));
    r.key(Key::Escape, Modifiers::NONE);
    r.click(t!("ext-save-as"));
    r.click(t!("ext-name-button"));
    r.write(r.say("Count by storey", "Contagem por pavimento"));
    r.shoot("extension-save", r.window("clareza-save-button"));
    r.click(t!("cancel"));
    r.click_in_ribbon(scripts, t!("ribbon-script"));

    r.click_in_ribbon(scripts, t!("ribbon-manage"));
    r.click(t!("ext-make-example"));
    r.shoot("extension-manage", r.window("clareza-extensions"));
    r.click_in_ribbon(scripts, t!("ribbon-manage"));

    let example = t!("ext-example");
    let button = r.say("List elements", "Listar elementos");
    let panel = r.say("Fire rating of doors", "Fogo nas portas");
    r.click_in_ribbon(example, panel);
    // Below the properties, to see both.
    let area = right_panel(r);
    let to = area.center_bottom() - vec2(0.0, 40.0);
    let tab = r.place(panel).center();
    r.drag(tab, to, PointerButton::Primary);
    r.release(to, PointerButton::Primary);
    // More room for the properties.
    let area = right_panel(r);
    let edge = pos2(area.center().x, r.place(panel).top() - 11.0);
    let to = edge + vec2(0.0, 110.0);
    r.drag(edge, to, PointerButton::Primary);
    r.release(to, PointerButton::Primary);
    let query = SearchFilter {
        query: "M_Single-Flush:0915 x 2134mm".into(),
        ..Default::default()
    };
    let door = r.app.project.scene.index.search(&query)[0];
    r.app.select_geometry(Some(door), false);
    std::thread::sleep(Duration::from_millis(300));
    r.settle();
    r.right_click(t!("window-identification"));
    r.click(t!("collapse-all"));
    let section = r.say("Data check", "Conferência");
    r.scroll_to(section, t!("window-identification"));
    r.click(section);
    r.scroll_to("Reference", section);
    let beside = |r: &Robot, name: &str| r.place(name).right_center() + vec2(22.0, 0.0);
    r.marks = vec![
        r.in_ribbon(example, button).center_top() - vec2(0.0, 30.0) + vec2(34.0, 0.0),
        beside(r, section),
        beside(r, panel),
    ];
    r.shoot("extension-parts", r.whole());
    r.marks.clear();

    r.click_in_ribbon(example, button);
    std::thread::sleep(Duration::from_secs(1));
    r.settle();
    r.shoot(
        "extension-permission",
        r.window("clareza-extension-permission"),
    );
    r.click(t!("ext-allow"));
    r.shoot("extension-question", r.whole());
    r.key(Key::Escape, Modifiers::NONE);
    own_tab(r, &folder);
    own_check(r, &folder);
    extensions_ui::TEST_FOLDER.set(None);
    let _ = std::fs::remove_dir_all(&folder);
}

/// The page "Connect an AI".
fn connect_ai(r: &mut Robot, models: &[PathBuf]) {
    r.open(&models[..1]);
    r.app.project.author = "Ana".into();
    r.key(Key::Comma, Modifiers::COMMAND);
    r.click("MCP");
    r.click(t!("settings-mcp-enabled"));
    r.shoot("ai-connect", r.window("clareza-settings"));
    r.key(Key::Comma, Modifiers::COMMAND);

    // An AI program, as far as the window can tell.
    let client = r.say("My AI", "Minha IA");
    let ask = |r: &mut Robot, tool: &'static str, arguments: serde_json::Value| {
        let folder = ai_ui::link_dir().unwrap();
        std::thread::spawn(move || clareza_mcp::link::call(&folder, client, tool, arguments));
        // Until the question is on screen and takes clicks.
        for _ in 0..10 {
            std::thread::sleep(Duration::from_millis(100));
            r.settle();
        }
    };
    let doors = serde_json::json!({ "text": "0915 x 2134mm Rated" });
    let title = r.say("Doors to check", "Portas a conferir");
    ask(
        r,
        "create_issue",
        serde_json::json!({ "title": title, "search": doors }),
    );
    r.shoot("ai-permission", r.window("clareza-ai-permission"));
    r.click(t!("ai-deny"));

    let title = r.say(
        "Fire rating of the rated doors",
        "Resistência ao fogo das portas corta-fogo",
    );
    ask(
        r,
        "edit_model",
        serde_json::json!({ "title": title, "changes": [{
            "search": doors, "field": "property", "set": "Pset_DoorCommon",
            "name": "FireRating", "value": "EI 60",
        }] }),
    );
    r.shoot("ai-review", r.whole());
}

/// The page "Rules".
fn rules(r: &mut Robot, models: &[PathBuf]) {
    r.open(models);
    r.app.project.rules = sample_rules(r);
    r.app.project.rule_results.clear();
    r.app.rules.reset();
    r.click(t!("ribbon-check"));
    r.click_in_ribbon(t!("rules"), t!("ribbon-panel"));
    r.app.fit_all();
    r.settle();
    let buttons = [
        t!("ribbon-panel"),
        t!("ribbon-color"),
        t!("ribbon-isolate-failures"),
    ];
    r.shoot("rules-buttons", r.ribbon_group(t!("rules"), &buttons));
    r.click_in_ribbon(t!("rules"), t!("ribbon-color"));
    r.helps_with(help::Page::Rules);
    r.shoot("rules-results", r.whole());
    for (image, n) in [("clearance", 0), ("file-names", 1)] {
        let name = r.app.project.rules[1].rules[n].name.clone();
        r.double_click(&name);
        r.shoot(image, r.window("clareza-rule"));
        r.click(t!("cancel"));
    }
}

#[test]
#[ignore = "makes the images of the documentation: cargo xtask screenshots"]
fn documentation() {
    let folder = |name: &str| PathBuf::from(std::env::var_os(name).expect(name));
    let models = folder("CLAREZA_SHOTS_MODELS");
    let out = folder("CLAREZA_SHOTS_OUT");
    let models = [
        "Clinic_Architectural.ifc",
        "Clinic_Structural.ifc",
        "Clinic_HVAC.ifc",
    ]
    .map(|n| models.join(n));
    let only = std::env::var("CLAREZA_SHOTS_PAGE").ok();
    let pages: Vec<_> = (PAGES.iter())
        .filter(|(name, _)| only.as_deref().is_none_or(|o| o == *name))
        .collect();
    let names = PAGES.map(|(name, _)| name);
    assert!(!pages.is_empty(), "the pages with images are {names:?}");
    // To try a page in only one of them.
    let one = std::env::var("CLAREZA_SHOTS_LANG").ok();
    let wanted = |lang: &&str| one.as_deref().is_none_or(|o| o == *lang);
    for lang in ["en", "pt-BR"].into_iter().filter(wanted) {
        // Each page starts from the beginning, so that its images are the same
        // when it is made alone.
        for (_, page) in &pages {
            let mut r = Robot::new(lang, Some(graphics()));
            r.out = out.join(lang);
            std::fs::create_dir_all(&r.out).unwrap();
            page(&mut r, &models);
        }
    }
}
