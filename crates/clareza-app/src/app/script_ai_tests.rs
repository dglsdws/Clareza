use serde_json::json;

use super::*;

#[test]
fn the_answer_waits_for_the_script_and_tells_the_review() {
    let mut a = Asked {
        client: "a".into(),
        run: ScriptRun {
            title: "t".into(),
            code: String::new(),
            changes: true,
        },
        report: None,
        models: None,
    };
    assert!(a.answer(Page::default()).is_none());
    a.report = Some(ScriptReport {
        result: json!(3),
        ..Default::default()
    });
    a.reviewed("Aplicado.".into());
    let got = a.answer(Page::default()).unwrap();
    assert_eq!(got.text, "The script finished. Aplicado.");
    assert_eq!((got.data, got.failed), (json!({ "result": 3 }), false));
}
