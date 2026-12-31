use serde_json::json;

use super::*;

fn dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("clareza-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    d
}

#[test]
fn a_call_reaches_the_window_and_comes_back() {
    let dir = dir("link");
    assert!(call(&dir, "teste", "state", json!({})).failed);

    let (tx, woken) = mpsc::channel();
    let host = Host::start(&dir, move || {
        let _ = tx.send(());
    })
    .unwrap();
    let window = std::thread::spawn(move || {
        woken.recv().unwrap();
        let c = host.next().unwrap();
        assert_eq!((c.client.as_str(), c.tool.as_str()), ("teste", "find"));
        let data = c.arguments.clone();
        c.answer(Answer {
            text: "Ação".into(),
            data,
            ..Default::default()
        });
        host
    });
    let a = call(&dir, "teste", "find", json!({ "text": "linha\nção" }));
    assert_eq!((a.text.as_str(), a.failed), ("Ação", false));
    assert_eq!(a.data["text"], "linha\nção");

    // When turned off, the file disappears and no one else is served.
    drop(window.join().unwrap());
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
    assert!(call(&dir, "teste", "find", json!({})).failed);
    let _ = fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn the_folder_is_only_for_the_user() {
    use std::os::unix::fs::PermissionsExt;
    let dir = dir("pasta");
    fs::create_dir_all(&dir).unwrap();
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o777)).unwrap();
    let _host = Host::start(&dir, || {}).unwrap();
    let mode = fs::metadata(&dir).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o700);
}

#[test]
fn without_the_password_nothing_happens() {
    let dir = dir("senha");
    let host = Host::start(&dir, || {}).unwrap();
    for text in [
        "POST / HTTP/1.1\r\n\r\n",
        r#"{"token":"","client":"x","tool":"state","arguments":{}}"#,
    ] {
        let mut s = connect(host.port).unwrap();
        s.write_all(text.as_bytes()).unwrap();
        s.write_all(b"\n").unwrap();
        let mut back = Vec::new();
        // Closing with data still unread counts as a dropped connection.
        let _ = s.read_to_end(&mut back);
        assert!(back.is_empty());
    }
    assert!(host.next().is_none());
    drop(host);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn whoever_connects_knows_the_language_of_the_window() {
    let dir = dir("idioma");
    assert_eq!(language(&dir), None);
    for code in ["en", "pt-BR"] {
        let host = clareza_i18n::with(code, clareza_i18n::Decimal::Auto, || {
            Host::start(&dir, || {}).unwrap()
        });
        assert_eq!(language(&dir).as_deref(), Some(code));
        assert_eq!(host.language(), code);
    }
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_leftover_file_is_ignored_and_removed() {
    let dir = dir("sobra");
    fs::create_dir_all(&dir).unwrap();
    let old = dir.join("1-1.link");
    fs::write(&old, r#"{"port":1,"token":"x","language":"en"}"#).unwrap();
    assert!(call(&dir, "teste", "state", json!({})).failed);
    assert!(!old.exists());
    let _ = fs::remove_dir_all(&dir);
}
