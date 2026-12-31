use std::path::PathBuf;

use clareza_core::sheets::{read_xlsx, to_xlsx};
use clareza_i18n::t;
use serde_json::json;

use crate::app::live_ui::tests::Stage;
use crate::file_dialog::will_choose;

const ROUND: &str = "
    local g = clareza.graphics
    local w = clareza.open{ content = {
      { row = { { button = 'Read', action = 'read' }, { button = 'Write', action = 'write' },
        { button = 'Count', action = 'count' } } },
      { canvas = true, height = 100 },
    } }
    local said = 'count ' .. (clareza.load_settings().count or 0)
    function w.action(name)
      if name == 'read' then
        local file = clareza.read_file{ title = 'Doors', types = { 'csv' } }
        said = file and file.name .. ' ' .. #file.sheets[1].rows or 'gave up'
      elseif name == 'write' then
        local name = clareza.write_file{ name = 'doors.csv', rows = { { 'a', 1 }, { 'b', 2 } } }
        said = name and 'wrote ' .. name or 'gave up'
      else
        local s = clareza.load_settings()
        s.count = (s.count or 0) + 1
        clareza.save_settings(s)
        said = 'count ' .. s.count
      end
    end
    function w.draw()
      g.print(said, 10, 10)
      if w.width > 0 then
        local ok, why = pcall(clareza.save_settings, { count = 100 })
        g.print(ok and 'saved while drawing' or 'only queries', 10, 40)
      end
    end";

fn beside(s: &Stage, name: &str) -> PathBuf {
    s.dir.join(name)
}

#[test]
fn the_user_chooses_the_files_of_a_script() {
    let mut s = Stage::new("own-files", ROUND);
    s.shows("only queries");
    will_choose(Some(beside(&s, "doors")));
    s.r.click("Write");
    s.shows("wrote doors.csv");
    let text = std::fs::read_to_string(beside(&s, "doors.csv")).unwrap();
    assert_eq!(text.trim_start_matches('\u{feff}'), "a,1\r\nb,2\r\n");
    // With the end that was missing, it is a name that nobody asked about.
    will_choose(Some(beside(&s, "doors")));
    s.r.click("Write");
    let error = s.r.app.lives.error().unwrap_or_default();
    assert!(error.contains("doors.csv already exists"), "{error}");
    let folder = s.dir.file_name().unwrap().to_string_lossy();
    assert!(!error.contains(&*folder), "{error}");
    will_choose(Some(beside(&s, "doors.csv")));
    s.r.click("Read");
    s.shows("doors.csv 2");
    assert_eq!(s.r.app.lives.error(), None);

    // Each click counts from the start: giving up does not block the window.
    for _ in 0..4 {
        will_choose(None);
        s.r.click("Read");
        s.shows("gave up");
    }
    assert_eq!(s.r.app.lives.error(), None);
}

#[test]
fn a_script_does_not_write_over_what_is_open() {
    let write = "local w = clareza.open{ content = { { button = 'Write', action = 'w' } } }
        function w.action() clareza.write_file{ name = 'a.ifc', text = 'nothing' } end";
    let mut s = Stage::new("own-open", write);
    let model = beside(&s, "a.ifc");
    let before = std::fs::read(&model).unwrap();
    will_choose(Some(model.clone()));
    s.r.click("Write");
    let error = s.r.app.lives.error().unwrap_or_default().to_owned();
    assert!(
        error.contains(&t!("file-is-open", name = "a.ifc")),
        "{error}"
    );
    assert_eq!(std::fs::read(&model).unwrap(), before);
}

#[test]
fn a_script_that_insists_stops_asking() {
    let insist = "local w = clareza.open{ content = { { button = 'Read', action = 'r' } } }
        function w.action() repeat until clareza.read_file() end";
    let mut s = Stage::new("own-insist", insist);
    for _ in 0..3 {
        will_choose(None);
    }
    s.r.click("Read");
    let error = s.r.app.lives.error().unwrap_or_default().to_owned();
    assert!(error.contains(t!("file-many-canceled")), "{error}");
}

#[test]
fn settings_stay_from_one_time_to_the_next() {
    let mut s = Stage::new("own-settings", ROUND);
    s.shows("count 0");
    s.r.click("Count");
    s.r.click("Count");
    s.shows("count 2");
    s.press_again();
    s.shows("count 2");
    assert!(beside(&s, ".settings/live.json").is_file());
}

#[test]
fn an_image_of_the_folder_appears_in_the_drawing() {
    let draws = "local w = clareza.open{}
        local g = clareza.graphics
        local ok, why = pcall(g.newImage, '../a.ifc')
        local size = 'waiting'
        function w.draw()
          local map = g.newImage('map.png')
          size = map:getWidth() .. ' x ' .. map:getHeight()
          g.draw(map, 0, 0)
          g.print(size .. (ok and ' out' or ' in'), 10, 40)
        end";
    let mut s = Stage::new("own-image", draws);
    assert!(
        s.r.app
            .lives
            .error()
            .unwrap_or_default()
            .contains("map.png")
    );
    let png = clareza_core::session::encode_png(4, 2, &[255; 32]).unwrap();
    std::fs::write(beside(&s, "live/map.png"), png).unwrap();
    s.press_again();
    s.shows("4 x 2 in");
}

/// The example, in the two languages: out to a spreadsheet, filled in there,
/// and back to the model after a review.
#[test]
fn a_spreadsheet_goes_out_and_comes_back() {
    let of = |pt| match pt {
        true => (
            include_str!("scripts/pt-BR/sheet.lua"),
            "Salvar planilha",
            "Ler planilha",
        ),
        false => (
            include_str!("scripts/en/sheet.lua"),
            "Save spreadsheet",
            "Read spreadsheet",
        ),
    };
    for (name, pt) in [("own-sheet", false), ("own-sheet-pt", true)] {
        let (script, save, read) = of(pt);
        let mut s = Stage::new(name, script);
        let path = beside(&s, "doors.xlsx");
        will_choose(Some(path.clone()));
        s.r.click(save);
        assert_eq!(s.r.app.lives.error(), None);
        let mut pages = read_xlsx(&std::fs::read(&path).unwrap()).unwrap();
        let rows = &mut pages[0].rows;
        assert_eq!((rows.len(), &rows[0][3]), (2, &json!("FireRating")));
        rows[1][3] = json!("P30");
        rows.push(["not here", "", "", "P60"].map(|c| json!(c)).to_vec());
        std::fs::write(&path, to_xlsx(&pages).unwrap()).unwrap();
        will_choose(Some(path.clone()));
        s.r.click(read);
        assert_eq!(s.r.app.lives.error(), None);
        s.r.click(t!("ai-apply"));
        // Out again: the model has what came from the spreadsheet.
        will_choose(Some(path.clone()));
        s.r.click(save);
        let pages = read_xlsx(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(
            (pages[0].rows.len(), &pages[0].rows[1][3]),
            (2, &json!("P30"))
        );
    }
}

/// A script that takes the drawing out of the window is not asked for it.
#[test]
fn without_a_place_nothing_is_drawn() {
    let code = "local w = clareza.open{ title = 'Late' }
        local data
        function w.draw() clareza.graphics.print('Drawn ' .. data.n, 5, 5) end
        w:show{ 'Nothing yet', { button = 'Go', action = 'go' } }
        function w.action()
          data = { n = 7 }
          w:show{ 'Ready', { canvas = true } }
        end";
    let mut s = Stage::new("own-late", code);
    s.shows("Nothing yet");
    assert_eq!(s.r.app.lives.error(), None);
    s.r.click("Go");
    s.shows("Ready");
    s.shows("Drawn 7");
    assert_eq!(s.r.app.lives.error(), None);
}
