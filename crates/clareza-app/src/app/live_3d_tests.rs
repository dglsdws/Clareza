use eframe::egui::{Key, Modifiers, PointerButton};

use super::*;
use crate::app::live_ui::tests::Stage;

/// A door with a shape: 1 × 0.2 × 2 m.
fn stage(name: &str, script: &str) -> Stage {
    let shape = "#1=IFCPROJECT('0000000000000000000001',$,'P',$,$,$,$,(#2),#6);
#2=IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,1.E-5,#3,$);
#3=IFCAXIS2PLACEMENT3D(#4,$,$);
#4=IFCCARTESIANPOINT((0.,0.,0.));
#5=IFCSIUNIT(*,.LENGTHUNIT.,$,.METRE.);
#6=IFCUNITASSIGNMENT((#5));
#7=IFCLOCALPLACEMENT($,#3);
#11=IFCCARTESIANPOINT((0.,0.));
#12=IFCAXIS2PLACEMENT2D(#11,$);
#13=IFCRECTANGLEPROFILEDEF(.AREA.,$,#12,1.,0.2);
#14=IFCDIRECTION((0.,0.,1.));
#15=IFCEXTRUDEDAREASOLID(#13,#3,#14,2.);
#16=IFCSHAPEREPRESENTATION(#2,'Body','SweptSolid',(#15));
#17=IFCPRODUCTDEFINITIONSHAPE($,$,(#16));
#10=IFCDOOR('0000000000000000000010',$,'A',$,$,#7,#17,$,$,$,$,$,$);";
    let door = crate::app::window_tests::DOOR;
    let (head, rest) = door.split_once("#1=").unwrap();
    let (_, end) = rest.split_once("ENDSEC;").unwrap();
    Stage::with(name, script, &format!("{head}{shape}\nENDSEC;{end}"))
}

/// Where the door is in the window.
fn door(s: &Stage) -> Pos2 {
    let app = &s.r.app;
    let (lo, hi) = app.project.scene.geometry.elements[0].bounds;
    let middle = (Vec3::from(lo) + Vec3::from(hi)) / 2.0;
    let view = app.viewport_rect;
    let camera = &app.project.camera;
    let (x, y) = camera.project(middle, view.width(), view.height()).unwrap();
    view.min + vec2(x, y)
}

const SCRIPT: &str = "
    local w = clareza.open{ title = 'Frame', width = 260, height = 160, content = {
      { button = 'Draw' }, { button = 'Clear' }, { button = 'Pick' }, { button = 'Many' } } }
    local door = clareza.find{ conditions = { { field = 'class', value = 'IfcDoor' } } }.items[1]
    function w.action(name)
      if name == 'Draw' then
        local missing = w:draw_3d{
          { line = { { 0, 0, 0 }, { 1, 0, 0 } }, on_top = true },
          { elements = { door.guid, 'nobody' }, color = { 1, 0, 0 } },
        }
        w:show{ { button = 'Clear' }, { button = 'Pick' }, { text = 'missing ' .. missing[1] } }
      elseif name == 'Clear' then w:draw_3d()
      else w:pick{ what = 'point', text = 'Choose the hinge', keep = name == 'Many' } end
    end
    local n = 0
    function w.picked(hit)
      n = n + 1
      if hit then
        clareza.create_issue{ title = hit.class .. ' ' .. #hit.point, elements = { hit.guid } }
      else
        w:show{ { text = 'gave up after ' .. n } }
      end
    end";

#[test]
fn the_drawing_and_the_colors_belong_to_the_window() {
    let mut s = stage("over", SCRIPT);
    let red = pack_rgba8([255, 0, 0, 255]);
    let color = |s: &mut Stage| s.r.app.compute_active_colors().overrides[0];
    assert_eq!(color(&mut s), 0);
    assert!(s.r.app.new_strokes().is_none());

    s.r.click("Draw");
    s.shows("missing nobody");
    assert!(s.r.app.painted_changed());
    assert!(!s.r.app.painted_changed());
    assert_eq!(color(&mut s), red);
    assert_eq!(s.r.app.new_strokes().unwrap().sizes(), [[0, 0], [1, 0]]);
    assert!(s.r.app.new_strokes().is_none());
    // In the panel of what is on, with the name of the extension.
    assert_eq!(s.r.app.lives.drawing_names(), ["Frame · Mine"]);
    s.shows(t!("tools-drawing-note"));

    // The user turns it off, and on again, without closing the window.
    s.r.app.lives.hide_drawings();
    s.r.settle();
    assert_eq!(color(&mut s), 0);
    assert_eq!(s.r.app.new_strokes().unwrap().sizes(), [[0, 0]; 2]);
    assert!(s.r.find(t!("tools-drawing-note")).is_none());
    s.r.click(t!("live-in-3d"));
    assert_eq!(color(&mut s), red);

    let at = s.r.app.lives.all[0].owner.ran.as_ref().unwrap().at.clone();
    s.r.app.lives.close(&at);
    s.r.settle();
    assert_eq!(color(&mut s), 0);
    assert!(s.r.app.painted_changed());
}

#[test]
fn a_click_in_the_model_goes_to_the_script() {
    let mut s = stage("pick", SCRIPT);
    s.r.click("Pick");
    assert!(s.r.app.lives.is_picking());
    let esc = t!("align-esc-cancel");
    s.shows(&format!("Mine: Choose the hinge · {esc}"));
    let at = door(&s);
    s.r.press(at, PointerButton::Primary);
    // What it does then is like any other click: it can change the project.
    assert_eq!(s.r.app.lives.error(), None);
    assert_eq!(s.r.app.project.issues[0].topic.title, "IfcDoor 3");
    assert!(s.r.app.project.view.selected.is_empty());
    // Only one. The next click is the user's own.
    assert!(!s.r.app.lives.is_picking());
    s.r.press(at, PointerButton::Primary);
    assert_eq!(s.r.app.project.view.selected.len(), 1);
    assert_eq!(s.r.app.project.issues.len(), 1);

    s.r.click("Many");
    s.r.press(at, PointerButton::Primary);
    s.r.press(at, PointerButton::Primary);
    assert_eq!(s.r.app.project.issues.len(), 3);
    s.r.key(Key::Escape, Modifiers::NONE);
    s.shows("gave up after 4");
    assert!(!s.r.app.lives.is_picking());
}

#[test]
fn it_only_asks_for_a_click_when_the_user_did_something() {
    let s = Stage::new(
        "greedy",
        "local w = clareza.open{}
         function w.picked() end
         function w.draw()
           local ok, why = pcall(w.pick, w, {})
           clareza.graphics.print(ok and 'it could' or why, 5, 5)
         end",
    );
    s.shows(&t!("live-only-asks", name = "pick"));
    assert!(!s.r.app.lives.is_picking());
}

#[test]
fn the_tools_panel_appears_behind_the_window_that_drew() {
    let script = "
    local w = clareza.open{ title = 'Mine' }
    w:show{ { button = 'Draw', action = 'Draw' } }
    function w.action()
      w:draw_3d{ { line = { { 0, 0, 0 }, { 1, 0, 0 } } } }
    end";
    let mut s = Stage::new("tools-behind", script);
    s.r.click("Draw");
    s.r.settle();
    let tools = egui::Id::unique("clareza-tools");
    let order: Vec<egui::Id> = s.r.ctx.memory(|m| {
        let all = m.layer_ids().filter(|l| m.areas().is_visible(l));
        let all = all.filter(|l| l.order == egui::Order::Middle);
        all.map(|l| l.id).collect()
    });
    let at = order.iter().position(|id| *id == tools);
    assert_eq!((at, order.len()), (Some(0), 2), "{order:?}");
}
