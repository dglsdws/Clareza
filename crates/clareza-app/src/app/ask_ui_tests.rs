use std::sync::mpsc::channel;

use serde_json::json;

use super::*;

#[test]
fn the_answer_has_the_button_and_the_fields() {
    let args = json!({ "title": "Vistoria", "ok": "Criar", "content": [
        { "input": "nome", "value": "Ana" }, { "button": "Clear", "action": "clear" },
    ]});
    let mut ask = Ask::read(&args).unwrap();
    assert_eq!(
        (&*ask.title, ask.ok.as_deref()),
        ("Vistoria", Some("Criar"))
    );
    assert_eq!(ask.cancel, "Cancel");
    assert!(!ask.is_waiting());
    let (send, receive) = channel();
    ask.reply = Some(send.clone());
    let press = Press {
        action: OK.into(),
        value: Value::Null,
    };
    ask.answer(Some(&press));
    let got = receive.recv().unwrap().unwrap();
    assert_eq!(got["action"], "ok");
    assert_eq!(got["values"]["nome"], "Ana");
    assert!(!ask.is_waiting());
    ask.reply = Some(send);
    ask.answer(None);
    assert_eq!(receive.recv().unwrap(), Ok(Value::Null));
}

#[test]
fn a_window_can_have_no_main_button_and_says_what_is_wrong() {
    assert_eq!(Ask::read(&json!({ "ok": false })).unwrap().ok, None);
    assert_eq!(Ask::read(&Value::Null).unwrap().title, "Script");
    for (args, why) in [
        (json!({ "titulo": "x" }), "there is no titulo"),
        (json!({ "title": 1 }), "title must be a text"),
        (
            json!({ "content": [{ "x": 1 }] }),
            "clareza.window: block 1",
        ),
        (json!("x"), "takes a table"),
    ] {
        let e = Ask::read(&args).err().unwrap();
        assert!(e.contains(why), "{e}");
    }
}
