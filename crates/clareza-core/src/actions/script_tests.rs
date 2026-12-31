use super::*;

fn whole() -> Page {
    Page {
        limit: Page::MAX,
        ..Page::default()
    }
}

fn report(result: Value, printed: &[&str]) -> ScriptReport {
    ScriptReport {
        result,
        printed: printed.iter().map(|l| (*l).to_owned()).collect(),
        ..Default::default()
    }
}

/// Everything received by following `next_offset`.
fn follow(r: &ScriptReport) -> (Vec<Value>, Vec<Value>) {
    let (mut printed, mut items) = (Vec::new(), Vec::new());
    let mut page = whole();
    loop {
        let data = r.answer(page).data;
        assert!(data.to_string().len() < Page::BYTES * 3 / 2);
        printed.extend(data["printed"].as_array().cloned().unwrap_or_default());
        items.extend(data["items"].as_array().cloned().unwrap_or_default());
        match data["next_offset"].as_u64() {
            Some(n) => page.offset = usize::try_from(n).unwrap(),
            None => return (printed, items),
        }
    }
}

#[test]
fn an_enormous_text_does_not_become_an_item_per_line() {
    let text = "\n".repeat(3 * MAX_LINES);
    let all = pieces(&text);
    assert_eq!(all.len(), MAX_LINES - 1 + 2 * MAX_LINES / PIECE + 1);
    assert_eq!(
        all.iter().map(String::len).sum::<usize>(),
        2 * MAX_LINES + 1
    );
}

#[test]
fn a_small_answer_comes_whole() {
    let a = report(json!({ "columns": ["A"], "rows": [[1], [2]] }), &["oi"]).answer(whole());
    assert_eq!(
        a.data,
        json!({
            "total": 3, "offset": 0, "printed": ["oi"], "items": [[1], [2]], "items_total": 2,
            "result": { "columns": ["A"] },
        })
    );
    let found = json!({ "total": 1, "offset": 0, "items": [{ "id": "#1" }] });
    let a = report(found, &[]).answer(whole());
    assert_eq!(
        a.data,
        json!({ "total": 1, "offset": 0, "items": [{ "id": "#1" }] })
    );
    assert_eq!(
        report(json!(5), &[]).answer(whole()).data,
        json!({ "result": 5 })
    );
    let empty = report(json!([]), &[]).answer(whole()).data;
    assert_eq!(empty, json!({ "items": [] }));
    let nothing = report(Value::Null, &[]).answer(whole());
    assert_eq!(nothing.data, Value::Null);
    assert!(nothing.text.contains("return"), "{}", nothing.text);
}

#[test]
fn a_long_answer_is_split_and_nothing_is_lost() {
    let rows: Vec<Value> = (0..3000).map(|i| json!([i, "Parede externa"])).collect();
    let lines: Vec<String> = (0..700).map(|i| format!("line {i}")).collect();
    let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
    let r = report(json!({ "columns": ["N", "Type"], "rows": rows }), &lines);
    let (printed, items) = follow(&r);
    assert_eq!(printed.len(), 700);
    assert_eq!(items, rows);
}

#[test]
fn a_big_value_goes_as_text() {
    let long = "ção ".repeat(20_000);
    let (printed, items) = follow(&report(json!({ "a": { "b": long } }), &[&long]));
    let join = |all: Vec<Value>, by: &str| {
        let all: Vec<&str> = all.iter().filter_map(Value::as_str).collect();
        all.join(by)
    };
    assert_eq!(join(printed, ""), long);
    assert!(join(items, "").contains(&long));
    // A huge line in the middle of a list too.
    let r = report(json!([1, { "x": "y".repeat(50_000) }]), &[]);
    assert_eq!(r.answer(whole()).data["result_as_text"], true);
    assert!(join(follow(&r).1, "").contains(&"y".repeat(50_000)));
}

#[test]
fn an_error_keeps_what_was_printed() {
    let mut r = report(Value::Null, &["antes"]);
    r.error = Some("line 2: parou".into());
    r.changed = vec!["What it had already changed was undone.".into()];
    let a = r.answer(whole());
    assert_eq!(
        a.text,
        "The script did not finish: line 2: parou. What it had already changed was undone."
    );
    assert_eq!(a.data["printed"], json!(["antes"]));
}
