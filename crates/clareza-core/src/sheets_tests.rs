use super::*;
use clareza_i18n::{Decimal, with};
use serde_json::json;
use std::io::Write;

fn csv(text: &str) -> Value {
    json!(read_csv("x", text).unwrap().rows)
}

fn page(rows: Value) -> Page {
    let rows = rows.as_array().unwrap().iter();
    Page {
        name: "Doors".into(),
        rows: rows.map(|r| r.as_array().unwrap().clone()).collect(),
        dress: Dress::default(),
    }
}

#[test]
fn a_csv_is_read_with_any_separator_and_stays_as_it_is() {
    let same = json!([["a", "1,5"], ["b", "007"]]);
    assert_eq!(csv("a;1,5\r\nb;007\r\n"), same);
    assert_eq!(csv("a\t1,5\nb\t007"), same);
    assert_eq!(csv("a,\"1,5\"\nb,007\n"), same);
    assert_eq!(csv("sep=|\na|1,5\nb|007"), same);
    // Quotes, breaks inside a cell and a measure in inches.
    assert_eq!(
        csv("x;\"say \"\"hi\"\"\nthere\"\n3\" pipe;\n\n"),
        json!([["x", "say \"hi\"\nthere"], ["3\" pipe", ""]])
    );
    assert_eq!(csv(""), json!([]));
    assert_eq!(csv("only"), json!([["only"]]));
}

#[test]
fn what_goes_to_a_csv_comes_back_the_same() {
    let rows = json!([
        ["=1+1", "-x", "a;b,\"c\""],
        ["\tz", "\u{200b}=1", "'quoted'"]
    ]);
    for (language, mark) in [("en", Decimal::Auto), ("en", Decimal::Comma)] {
        let text = with(language, mark, || to_csv(&page(rows.clone())));
        assert!(text.contains("'=1+1"), "{text}");
        assert_eq!(csv(text.trim_start_matches('\u{feff}')), rows);
    }
    let numbers = page(json!([[1.5, 2, true, null]]));
    let text = |d| with("en", d, || to_csv(&numbers));
    assert_eq!(text(Decimal::Auto), "\u{feff}1.5,2,TRUE,\r\n");
    assert_eq!(text(Decimal::Comma), "\u{feff}1,5;2;TRUE;\r\n");
}

#[test]
fn what_goes_to_an_xlsx_comes_back_with_its_types() {
    let first = page(json!([
        ["Name", "Width"],
        ["", null],
        ["=1+1 é", 0.9],
        [true, 12]
    ]));
    let second = Page {
        name: "a/b[1]: a very long name that Excel refuses".into(),
        ..page(json!([[null, 7]]))
    };
    let bytes = to_xlsx(&[first, second, Page::default()]).unwrap();
    let back = read_xlsx(&bytes).unwrap();
    assert_eq!(back.len(), 3);
    assert_eq!(back[0].name, "Doors");
    assert_eq!(
        json!(back[0].rows),
        json!([["Name", "Width"], ["", ""], ["=1+1 é", 0.9], [true, 12]])
    );
    assert_eq!(back[1].name, "ab1 a very long name that Excel");
    assert_eq!(json!(back[1].rows), json!([["", 7]]));
    assert!(back[2].rows.is_empty());
}

/// The parts of a file made by another program.
fn book(sheet: &str) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let mut put = |path: &str, text: &str| {
        let options = zip::write::SimpleFileOptions::default();
        zip.start_file(path, options).unwrap();
        zip.write_all(text.as_bytes()).unwrap();
    };
    put(
        "xl/workbook.xml",
        r#"<workbook xmlns:r="r"><sheets><sheet name="Chart" r:id="c"/>
        <sheet name="A &amp; B" sheetId="1" r:id="s"/></sheets></workbook>"#,
    );
    put(
        "xl/_rels/workbook.xml.rels",
        r#"<Relationships><Relationship Id="s" Target="/xl/worksheets/one.xml"/>
        <Relationship Id="c" Target="chartsheets/sheet1.xml"/></Relationships>"#,
    );
    put(
        "xl/sharedStrings.xml",
        "<sst><si><t>plain\r\nbreak</t></si><si><r><t>two </t></r><r><t>parts</t></r>
        <rPh><t>aid</t></rPh></si></sst>",
    );
    put(
        "xl/styles.xml",
        r#"<styleSheet><numFmts><numFmt numFmtId="164" formatCode="dd/mm/yyyy"/>
        <numFmt numFmtId="165" formatCode="0.0 &quot;days&quot;"/></numFmts>
        <cellStyleXfs><xf numFmtId="14"/></cellStyleXfs>
        <cellXfs><xf numFmtId="0"/><xf numFmtId="164"/><xf numFmtId="165"/><xf numFmtId="22"/>
        </cellXfs></styleSheet>"#,
    );
    let sheet = format!("<worksheet><sheetData>{sheet}</sheetData></worksheet>");
    put("xl/worksheets/one.xml", &sheet);
    zip.finish().unwrap().into_inner()
}

#[test]
fn an_xlsx_of_another_program_is_read() {
    let sheet = r#"
        <row r="2"><c r="B2" t="s"><v>0</v></c><c t="s"><v>1</v></c></row>
        <row><c s="1"><v>46386</v></c><c s="2"><v>3.5</v></c><c s="3"><v>46386.75</v></c></row>
        <row r="5"><c r="A5" t="str"><f>A1&amp;"x"</f><v>result</v></c><c t="e"><v>#N/A</v></c>
        <c t="inlineStr"><is><t>own &lt;text&gt;</t></is></c><c r="AA5" t="b"><v>1</v></c></row>"#;
    let pages = read_xlsx(&book(sheet)).unwrap();
    // A sheet that is only a chart has no cells.
    assert_eq!(pages.len(), 1);
    assert_eq!(pages[0].name, "A & B");
    let rows = &pages[0].rows;
    assert_eq!((rows.len(), rows[0].len()), (5, 27));
    let start = |i: usize| json!(rows[i][..3]);
    assert_eq!(start(0), json!(["", "", ""]));
    assert_eq!(start(1), json!(["", "plain\nbreak", "two parts"]));
    assert_eq!(start(2), json!(["2026-12-30", 3.5, "2026-12-30 18:00:00"]));
    assert_eq!(start(4), json!(["result", "#N/A", "own <text>"]));
    assert_eq!(rows[4][26], true);
}

#[test]
fn a_file_that_is_too_big_or_broken_is_refused() {
    // Two cells, but a table of 17 billion.
    let far = r#"<row><c r="A1"><v>1</v></c><c r="XFD1048576"><v>1</v></c></row>"#;
    let why = read_xlsx(&book(far)).unwrap_err();
    assert_eq!(why, t!("sheet-big", n = MAX_CELLS));
    // A place that does not exist does not take the reading down.
    let odd = r#"<row r="99999999999"><c r="ZZZZZZZZZZZ9"><v>1</v></c></row>"#;
    assert!(read_xlsx(&book(odd)).is_err());
    assert_eq!(read_xlsx(b"PK no").unwrap_err(), t!("sheet-bad"));
    assert!(read_xlsx(&book("<row>")).is_err());
}

#[test]
fn only_a_format_with_days_or_hours_is_a_date() {
    for yes in ["dd/mm/yy", "[$-416]d mmm", "[h]:mm", "\"em\" yyyy"] {
        assert!(is_date(yes), "{yes}");
    }
    for no in [
        "0.00",
        "[Red]0",
        "0 \"days\"",
        "0\\d",
        "#,##0_m",
        "General;dd",
    ] {
        assert!(!is_date(no), "{no}");
    }
}
