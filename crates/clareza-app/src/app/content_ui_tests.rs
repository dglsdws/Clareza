use super::*;

fn text(g: &Grid) -> Vec<String> {
    let rows = g.sheet.rows.iter();
    rows.map(|r| r.iter().map(cell_text).collect::<Vec<_>>().join("|"))
        .collect()
}

fn grid(value: &Value) -> Grid {
    Grid::of(value).unwrap().unwrap()
}

#[test]
fn a_result_the_window_cannot_take_says_so() {
    let long = "x".repeat(MAX_TEXT);
    let texts = vec![json!(long); MAX_LETTERS / MAX_TEXT];
    // One that fits in letters, but not with so many pieces.
    let pieces = vec![json!(["a", "b"]); MAX_LETTERS / PER_TEXT];
    let options = vec!["y"; MAX_LETTERS];
    for content in [
        json!(texts),
        json!([{ "fields": pieces }]),
        json!([{ "input": "a", "options": options }]),
        json!([{ "input": "a", "value": "z".repeat(MAX_LETTERS + 1) }]),
    ] {
        let e = Content::read(&content).unwrap_err();
        assert!(e.contains("too much text"), "{e}");
    }
    assert!(Content::read(&json!(texts[1..])).is_ok());

    // Each row with its own column.
    let rows: Vec<_> = (0..=MAX_COLUMNS)
        .map(|i| Value::Object(Map::from_iter([(format!("c{i}"), json!(1))])))
        .collect();
    assert!(Content::table_of(&json!(rows[1..])).is_ok());
    let columns: Vec<_> = (0..MAX_COLUMNS).collect();
    let many = vec![0; MAX_CELLS / MAX_COLUMNS + 1];
    let half = json!({ "table": { "columns": columns, "rows": many[many.len() / 2..] } });
    for wrong in [
        Content::table_of(&json!(rows)),
        Content::table_of(&json!({ "columns": columns, "rows": many })),
        Content::read(&json!([half, half])).map(Some),
    ] {
        let e = wrong.unwrap_err();
        assert!(e.contains("table is too big"), "{e}");
    }
    assert_eq!(clipped(&"é".repeat(MAX_CELL + 1)), "é".repeat(MAX_CELL));
}

#[test]
fn a_list_of_elements_becomes_a_table() {
    let found = json!({ "total": 2, "items": [
        { "guid": "A", "id": "#1", "class": "IfcDoor", "area": 1.5 },
        { "guid": "B", "id": "#2", "class": "IfcWall", "name": "P1", "ok": true },
    ]});
    let g = grid(&found);
    assert_eq!(
        g.sheet.headers,
        ["Class", "Name", "area", "ok", "id", "GlobalId"]
    );
    assert_eq!(text(&g), ["IfcDoor||1.5||#1|A", "IfcWall|P1||Yes|#2|B"]);
    assert_eq!(g.elements[1].as_ref().unwrap().element, "B");
}

#[test]
fn chosen_columns_keep_their_order() {
    let g = grid(&json!({ "columns": ["Z", "A"], "rows": [
        ["x", 1], ["só um"], { "A": 2, "Z": "nome" }, { "2": 3 },
    ]}));
    assert_eq!(g.sheet.headers, ["Z", "A"]);
    assert_eq!(text(&g), ["x|1", "só um|", "nome|2", "|3"]);
}

#[test]
fn other_values_are_shown_as_text() {
    assert_eq!(Grid::of(&json!({ "a": 1 })), Ok(None));
    assert_eq!(Grid::of(&json!([])), Ok(None));
    assert_eq!(text(&grid(&json!([1, "b"]))), ["1", "b"]);
}
fn read(content: Value) -> Result<Content, String> {
    Content::of(&json!({ "content": content })).map(Option::unwrap)
}

fn error(content: Value) -> String {
    read(content).unwrap_err()
}

/// One of each block.
fn everything() -> Value {
    json!([
        "Só um texto",
        { "title": "Doors" },
        { "text": "Vencida", "tone": "error" },
        { "line": true },
        { "fields": [["Name", "P1"], ["Vão", 0.9, "ok"], { "1": "Fogo", "3": "warn" }] },
        { "row": [{ "number": 12, "label": "Doors" }, { "number": "3", "tone": "warn" }] },
        { "progress": 0.25, "label": "Preenchidas" },
        { "table": [{ "guid": "A", "class": "IfcDoor" }] },
        { "table": [] },
        { "input": "nome", "label": "Name", "hint": "Opcional" },
        { "input": "nota", "lines": 3, "value": "x", "keep": false },
        { "input": "largura", "value": 0.8 },
        { "input": "todas", "value": true },
        { "input": "nível", "options": ["Térreo", 2], "value": 2 },
        { "group": "Mais", "closed": true, "content": { "input": "dentro" } },
        { "row": [
            { "button": "Numerar", "action": "number", "value": { "de": 1 }, "strong": true },
            { "button": "Apagar", "confirm": "Apagar tudo?" },
        ]},
    ])
}

#[test]
fn a_result_is_a_screen_only_when_it_says_so() {
    assert_eq!(Content::of(&json!([{ "title": "x" }])), Ok(None));
    assert_eq!(Content::of(&json!("x")), Ok(None));
    let one = read(json!({ "title": "x" })).unwrap();
    assert_eq!(one, read(json!([{ "title": "x" }])).unwrap());
    assert_eq!(read(json!({})).unwrap(), Content::default());
    assert!(Content::of(&json!({ "content": [], "rows": [] })).is_err());
}

#[test]
fn what_a_condition_left_out_does_not_count() {
    let a = read(json!([false, { "title": "x" }, null])).unwrap();
    // A list with holes arrives from Lua like this.
    let b = read(json!({ "10": "fim", "2": { "title": "x" } })).unwrap();
    assert_eq!(a.text(), "x");
    assert_eq!(b.text(), "x\nfim");
}

#[test]
fn a_wrong_block_says_where_and_what_would_do() {
    for (content, why) in [
        (json!([{ "titulo": "x" }]), "block 1: say what it is"),
        (
            json!(["a", { "text": "x", "cor": 1 }]),
            "block 2 (text): there is no cor. There are tone",
        ),
        (
            json!([{ "title": "x", "text": "y" }]),
            "title and text are separate blocks",
        ),
        (
            json!([{ "text": "x", "tone": "red" }]),
            "tone can be ok, warn",
        ),
        (
            json!([{ "row": [{ "progress": "x" }] }]),
            "block 1 (row), block 1 (progress)",
        ),
        (json!([{ "input": "" }]), "the name of the field is missing"),
        (
            json!([{ "input": "a" }, { "input": "a" }]),
            "there is already a field \"a\"",
        ),
        (
            json!([{ "input": "a", "options": [] }]),
            "options is a list",
        ),
        (json!([{ "input": "a", "value": [1] }]), "value is a text"),
        (json!([{ "fields": ["x"] }]), "{ name, value }"),
        (json!([{ "table": 3 }]), "table is a list"),
        (json!([{ "text": { "a": 1 } }]), "text must be a text"),
        (json!(vec!["x"; MAX_BLOCKS + 1]), "too many blocks"),
    ] {
        let e = error(content);
        assert!(e.contains(why), "{e}");
    }
    let mut deep = json!("x");
    for _ in 0..=MAX_DEPTH {
        deep = json!([{ "row": deep }]);
    }
    assert!(error(deep).contains("too many groups"));
}

#[test]
fn what_the_person_wrote_stays_when_the_screen_comes_back() {
    let c = read(everything()).unwrap();
    let mut fields = c.fields(&Fields::new(), false);
    assert_eq!(
        Value::Object(fields.clone().into_iter().collect()),
        json!({
            "nome": "", "nota": "x", "largura": 0.8, "todas": true, "nível": 2, "dentro": "",
        })
    );
    for (name, value) in [
        ("nome", json!("Ana")),
        ("nota", json!("y")),
        ("nível", json!("Subsolo")),
        ("largura", json!("texto")),
        ("de antes", json!(1)),
    ] {
        fields.insert(name.into(), value);
    }
    let again = c.fields(&fields, false);
    assert_eq!(again["nome"], "Ana");
    assert_eq!(again["nota"], "y");
    // What is no longer valid goes back to the start, and what left the
    // screen disappears.
    assert_eq!(again["nível"], 2);
    assert_eq!(again["largura"], 0.8);
    assert!(!again.contains_key("de antes"));
    // After a button, what is not kept does too.
    let pressed = c.fields(&fields, true);
    assert_eq!(
        (&pressed["nome"], &pressed["nota"]),
        (&json!("Ana"), &json!("x"))
    );

    let press = Press {
        action: "number".into(),
        value: json!({ "de": 1 }),
    };
    let args = Value::Object(press.args(&pressed));
    assert_eq!(args["action"], "number");
    assert_eq!(args["value"]["de"], 1);
    assert_eq!(args["values"]["nome"], "Ana");
    assert_eq!(
        Value::Object(no_press(&Fields::new())),
        json!({ "values": {} })
    );
}

#[test]
fn a_button_that_asks_first_needs_two_clicks() {
    let c = read(json!([{ "button": "Apagar", "confirm": "Tudo?" }, { "text": "fim" }]));
    let c = c.unwrap();
    let ctx = egui::Context::default();
    theme::install(&ctx, Default::default());
    let mut fields = Fields::new();
    let mut frame = |events: Vec<egui::Event>, can_press: bool| {
        let mut did = Did::default();
        let size = vec2(400.0, 300.0);
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
            events,
            ..Default::default()
        };
        let mut at = None;
        let mut out = ctx.run_ui(input, |ui| {
            c.show(ui, &mut fields, can_press, &mut did);
            at = Some(ui.min_rect());
        });
        out.textures_delta.clear();
        // The last button with this name that was drawn.
        let mut found = None;
        for s in &out.shapes {
            if let egui::Shape::Text(t) = &s.shape
                && t.galley.text() == "Apagar"
            {
                found = Some(t.pos + t.galley.size() / 2.0);
            }
        }
        (did.press, found.unwrap())
    };
    let mut click = |can_press: bool| {
        let (_, pos) = frame(vec![], can_press);
        frame(vec![egui::Event::PointerMoved(pos)], can_press);
        let mut pressed = None;
        for down in [true, false] {
            let event = egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: down,
                modifiers: egui::Modifiers::NONE,
            };
            pressed = pressed.or(frame(vec![event], can_press).0);
        }
        frame(vec![], can_press);
        pressed
    };
    assert_eq!(click(false), None);
    assert_eq!(click(true), None);
    assert_eq!(click(true).unwrap().action, "Apagar");
    // And asks again.
    assert_eq!(click(true), None);
}

#[test]
fn a_table_with_no_rows_says_so() {
    for table in [
        json!([]),
        json!({}),
        json!({ "columns": ["A"], "rows": {} }),
        json!({ "columns": ["A"], "rows": [] }),
        json!({ "items": [], "total": 0 }),
    ] {
        let c = Content::read(&json!([{ "table": table }])).unwrap();
        assert_eq!(c.text(), empty_list(), "{table}");
    }
    assert!(Content::read(&json!([{ "table": { "columns": ["A"] } }])).is_err());
}

#[test]
fn every_block_can_be_drawn() {
    let c = read(everything()).unwrap();
    let ctx = egui::Context::default();
    theme::install(&ctx, Default::default());
    let mut fields = c.fields(&Fields::new(), false);
    let before = fields.clone();
    for width in [120.0, 900.0] {
        let size = vec2(width, 600.0);
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
            ..Default::default()
        };
        let mut did = Did::default();
        let mut out = ctx.run_ui(input, |ui| c.show(ui, &mut fields, true, &mut did));
        out.textures_delta.clear();
        assert!(did.press.is_none());
    }
    assert_eq!(fields, before);
    assert!(c.text().contains("Vão\t0.9"));
    assert!(c.text().contains("Preenchidas\t25%"));
}

/// What the script sends has a limit, but not how many times it asks to see it.
#[test]
fn a_table_does_not_multiply_its_text() {
    let long = "x".repeat(MAX_TABLE_TEXT / MAX_COLUMNS + 1);
    let of = |n: usize| json!({ "columns": vec!["a"; n], "rows": [{ "a": long }] });
    let e = Grid::of(&of(MAX_COLUMNS)).unwrap_err();
    assert!(e.contains("too much text"), "{e}");
    assert!(Grid::of(&of(2)).is_ok());
    // The same in several tables of a screen.
    let half = json!({ "table": of(MAX_COLUMNS / 2) });
    assert!(read(json!([half])).is_ok());
    let e = error(json!([half, half, half]));
    assert!(e.contains("too much text"), "{e}");
}

/// What does not fit beside the others goes under them, and no button becomes a
/// column of letters.
#[test]
fn a_row_too_wide_for_the_window_has_more_lines() {
    let c = read(json!([{ "row": [
        { "input": "a", "label": "Storey", "options": ["First Floor", "A very long name of a storey"] },
        { "input": "b", "label": "Longest distance (m)", "value": 15 },
        { "button": "Select those at risk" },
    ] }]))
    .unwrap();
    let ctx = egui::Context::default();
    theme::install(&ctx, Default::default());
    let mut fields = c.fields(&Fields::new(), false);
    let mut lines = |width: f32| {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                vec2(width, 600.0),
            )),
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ui| {
            c.show(ui, &mut fields, true, &mut Did::default());
        });
        out.textures_delta.clear();
        let mut tops: Vec<i32> = Vec::new();
        for s in &out.shapes {
            if let egui::Shape::Text(t) = &s.shape {
                let text = t.galley.text();
                assert_eq!(t.galley.rows.len(), 1, "{width}: {text}");
                if ["Storey", "Longest distance (m)", "Select those at risk"].contains(&text) {
                    assert!(t.pos.x + t.galley.size().x <= width, "{width}: {text}");
                    tops.push((t.pos.y / 10.0).round() as i32);
                }
            }
        }
        assert_eq!(tops.len(), 3, "{width}");
        tops.dedup();
        tops.len()
    };
    assert_eq!(lines(1000.0), 1);
    assert_eq!(lines(600.0), 2);
    assert_eq!(lines(330.0), 3);
}
