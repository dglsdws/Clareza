use serde_json::json;

use super::*;

#[test]
fn a_panel_only_reads_until_a_button_is_pressed() {
    assert!(only_reads("find", json!({}), "no").is_ok());
    for (name, args) in [
        ("create_issue", json!({ "title": "x" })),
        ("view_elements", json!({ "do": "show" })),
        ("run_checks", json!({})),
        (WINDOW, json!({})),
    ] {
        let e = only_reads(name, args, "no").unwrap_err();
        assert_eq!(e, "no", "{name}");
    }
    assert!(only_reads("nada", json!({}), "no").is_err());
}

#[test]
fn the_result_window_keeps_its_size() {
    let rows: Vec<Value> = (0..400)
        .map(|i| json!({ "name": i, "guid": "x" }))
        .collect();
    let many = "linha\n".repeat(300);
    let screen = json!({ "content": [{ "title": "T" }, { "table": rows }] });
    for result in [json!(rows), json!("pouco"), json!(many), screen] {
        let out = Outcome {
            result: Ok(result),
            output: Vec::new(),
            omitted: 0,
            live: None,
        };
        let mut shown = Shown::new(out, Duration::ZERO).with_fields(None, false);
        let ctx = egui::Context::default();
        theme::install(&ctx, Default::default());
        let mut sizes = Vec::new();
        for _ in 0..60 {
            let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400., 900.));
            let input = egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| {
                let r = egui::Window::new("w")
                    .default_size([640.0, 420.0])
                    .show(ui.ctx(), |ui| {
                        shown.show_filling(ui, true, &mut None);
                    });
                sizes.push(r.unwrap().response.rect.size());
            });
            out.textures_delta.clear();
        }
        assert_eq!(sizes[5], sizes[59], "{sizes:?}");
        assert!(sizes[59].y < 520.0, "{:?}", sizes[59]);
    }
}

#[test]
fn a_wrong_screen_is_an_error_and_keeps_what_was_written() {
    let shown = |result: Value| {
        let out = Outcome {
            result: Ok(result),
            output: Vec::new(),
            omitted: 0,
            live: None,
        };
        Shown::new(out, Duration::ZERO)
    };
    let screen = |block: Value| shown(json!({ "content": [block] }));
    let mut first = screen(json!({ "input": "nome" })).with_fields(None, false);
    first.fields.insert("nome".into(), "Ana".into());
    let wrong = screen(json!({ "inputt": "nome" })).with_fields(Some(&first), false);
    assert!(wrong.brief().contains("block 1"), "{}", wrong.brief());
    let again = screen(json!({ "input": "nome" })).with_fields(Some(&wrong), false);
    assert_eq!(again.fields["nome"], "Ana");
    // A screen with nothing does not open a window.
    assert!(!shown(json!({ "content": [] })).is_worth_a_window());
}

#[test]
fn an_empty_list_says_so() {
    for value in [json!({}), json!([])] {
        let out = Outcome {
            result: Ok(value),
            output: vec!["antes".into()],
            omitted: 0,
            live: None,
        };
        assert_eq!(
            Shown::new(out, Duration::ZERO).text(),
            "antes\n(empty list)"
        );
    }
}
