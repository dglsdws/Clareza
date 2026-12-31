use super::*;

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("clareza-chosen-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn write_of(args: Value) -> Result<ToWrite, String> {
    ToWrite::read(&args)
}

#[test]
fn the_script_gets_what_is_inside_and_only_the_name() {
    let dir = folder("read");
    let ask = ToRead::read(&json!({ "types": [".CSV", "json"] })).unwrap();
    assert_eq!(ask.types, ["csv", "json"]);
    let open = |name: &str, bytes: &[u8]| {
        let path = dir.join(name);
        std::fs::write(&path, bytes).unwrap();
        ask.open(&path)
    };
    let text = |name: &str, text: &str| Ok(json!({ "name": name, "text": text }));
    assert_eq!(open("a.json", b"\xef\xbb\xbf{}"), text("a.json", "{}"));
    // Windows-1252 and UTF-16.
    assert_eq!(open("b.txt", b"v\xe3o \x80"), text("b.txt", "vão €"));
    assert_eq!(open("c.txt", b"\xff\xfea\0\xe3\0"), text("c.txt", "aã"));
    let rows = json!([["name", "size"], ["vão", "1,5"]]);
    let csv = open("Doors.csv", b"name;size\nv\xe3o;1,5\n").unwrap();
    let sheet = json!([{ "name": "Doors", "rows": rows }]);
    assert_eq!(csv, json!({ "name": "Doors.csv", "sheets": sheet }));
    let raw = ToRead::read(&json!({ "as_text": true })).unwrap();
    let raw = raw.open(&dir.join("Doors.csv")).unwrap();
    assert_eq!(raw["text"], "name;size\nvão;1,5\n");

    let why = open("d.png", b"\x89PNG\0\0").unwrap_err();
    assert!(why.contains(t!("file-not-text")), "{why}");
    let gone = ask.open(&dir.join("none.txt")).unwrap_err();
    assert!(gone.contains("none.txt") && !gone.contains("clareza-chosen"));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn it_writes_what_the_name_says() {
    let new = write_of(json!({ "rows": [["a", 1], { "1": "b", "3": 2 }] })).unwrap();
    assert_eq!(
        (&*new.name, new.types()[0].as_str()),
        ("clareza.xlsx", "xlsx")
    );
    let (path, bytes) = new.ready(Path::new("x/table")).unwrap();
    assert_eq!(path, Path::new("x/table.xlsx"));
    let back = read_xlsx(&bytes).unwrap();
    assert_eq!(json!(back[0].rows), json!([["a", 1, ""], ["b", "", 2]]));
    let (_, bytes) = new.ready(Path::new("x/table.CSV")).unwrap();
    assert!(bytes.starts_with(b"\xef\xbb\xbfa"));
    let wrong = new.ready(Path::new("x/table.txt")).unwrap_err();
    assert_eq!(wrong, t!("file-sheet-kinds", name = "table.txt"));

    let two = json!({ "sheets": [{ "name": "a", "rows": [] }, { "name": "b", "rows": {} }] });
    let two = write_of(two).unwrap();
    let why = two.ready(Path::new("t.csv")).unwrap_err();
    assert_eq!(why, t!("file-csv-one", name = "t.csv"));

    let text = write_of(json!({ "text": "{}", "name": "net.inp" })).unwrap();
    assert_eq!(text.types(), ["inp"]);
    assert_eq!(text.ready(Path::new("n")).unwrap().0, Path::new("n.inp"));
    assert!(text.ready(Path::new("n.xlsx")).is_err());
}

#[test]
fn a_script_cannot_write_what_the_computer_runs() {
    let name = |name: &str| write_of(json!({ "text": "", "name": name })).map(|w| w.name);
    for bad in ["a.bat", "a.txt.CMD", "a.ps1. .", "a.url", "run.sh"] {
        assert!(name(bad).is_err(), "{bad}");
    }
    // A text that Excel would calculate, or that passes for a document.
    let csv = |text: &str| write_of(json!({ "text": text, "name": "a.csv" })).is_ok();
    for bad in [
        "a;=1+1",
        "\"=HYPERLINK(1)\"",
        "a\n@SUM(1)",
        "x,+cmd|' /C calc'!A0",
        "-1+A(1)",
        "\u{feff}=1+1",
        "a;\u{200b}=1+1",
        "sep=:\r\na:=1+1",
        "\u{feff}\"SEP=|\"\na|=1+1",
    ] {
        assert!(!csv(bad), "{bad}");
    }
    assert!(csv("a;-1.5;- none\n+3,x=1"));
    assert!(csv("sep=;\na;10:30;b=c") && csv("sep=") && csv("ação"));
    assert!(name("a.rtf").is_err());
    // Nor by what the user types.
    let new = write_of(json!({ "text": "" })).unwrap();
    assert!(new.ready(Path::new("x/a.bat")).is_err());
    assert!(new.ready(Path::new("x/a.BAT. ")).is_err());
    // It suggests a name, never a folder.
    assert_eq!(name("../../x/a.txt").unwrap(), "-..-x-a.txt");
    assert_eq!(name("C:\\a\u{202e}txt.csv").unwrap(), "C--atxt.csv");
    let long = name(&format!("{}.json", "a".repeat(500))).unwrap();
    assert!(long.ends_with("a.json") && long.len() == MAX_NAME);
}

#[test]
fn what_it_cannot_do_is_said() {
    for bad in [
        json!({}),
        json!({ "text": "a", "rows": [] }),
        json!({ "rows": [1] }),
        json!({ "rows": [[{ "a": 1 }]] }),
        json!({ "rows": [{ "a": 1 }] }),
        json!({ "text": 1 }),
        json!({ "text": "a", "path": "C:/x" }),
        json!("a.txt"),
        json!({ "rows": vec![json!({ "16384": 1 }); 200] }),
        json!({ "rows": [["a"]], "merge": ["A1:XFD1048576"] }),
    ] {
        assert!(write_of(bad.clone()).is_err(), "{bad}");
    }
    for bad in [
        json!({ "types": "csv" }),
        json!({ "types": ["*"] }),
        json!({ "path": "x" }),
    ] {
        assert!(ToRead::read(&bad).is_err(), "{bad}");
    }
}
