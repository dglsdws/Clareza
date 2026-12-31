use std::io::{Cursor, Read};
use std::path::Path;

use serde_json::json;

use super::*;
use crate::chosen::ToWrite;
use crate::sheets::read_xlsx;

fn written(args: Value) -> Result<Vec<u8>, String> {
    Ok(ToWrite::read(&args)?.ready(Path::new("a.xlsx"))?.1)
}

/// A part of the file, as Excel reads it.
fn part(bytes: &[u8], name: &str) -> String {
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    let mut out = String::new();
    zip.by_name(name).unwrap().read_to_string(&mut out).unwrap();
    out
}

#[test]
fn a_sheet_goes_out_with_its_look() {
    let bytes = written(json!({
        "rows": [
            ["Name", "Area", "Rating", "Day"],
            ["A", 12.5, "", "2026-12-30"],
            [{ "value": "Total", "bold": true, "fill": "#ff8800", "align": "right" }, 12.5],
        ],
        "columns": [{ "width": 30 }, { "format": "0.00 \"m²\"" }, { "options": ["F30", "F60"] },
            { "format": "dd/mm/yyyy" }],
        "header": { "bold": true, "color": "#ffffff", "fill": "#2f80ed", "border": true },
        "freeze": 1,
        "filter": true,
    }))
    .unwrap();
    let sheet = part(&bytes, "xl/worksheets/sheet1.xml");
    for has in [
        "width=\"30.",
        "<autoFilter ref=\"A1:D3\"/>",
        "ySplit=\"1\"",
        "sqref=\"C2:C3\"",
        "\"F30,F60\"",
    ] {
        assert!(sheet.contains(has), "{has}: {sheet}");
    }
    let styles = part(&bytes, "xl/styles.xml");
    for has in ["FFFF8800", "FF2F80ED", "0.00 &quot;m²&quot;", "dd/mm/yyyy"] {
        assert!(styles.contains(has), "{has}: {styles}");
    }
    // The look does not change what is inside, and the day is a real date.
    let back = read_xlsx(&bytes).unwrap();
    assert_eq!(
        json!(back[0].rows),
        json!([
            ["Name", "Area", "Rating", "Day"],
            ["A", 12.5, "", "2026-12-30"],
            ["Total", 12.5, "", ""]
        ])
    );
    assert!(!part(&bytes, "xl/sharedStrings.xml").contains("2026"));
}

#[test]
fn merged_cells_keep_only_the_first_one() {
    let bytes = written(json!({ "sheets": [{
        "name": "One",
        "rows": [["A long title over all of it", "lost"], ["x", "y"]],
        "merge": ["A1:B1"],
        "freeze": [2, 1],
        "columns": [null, { "options": ["never used"] }],
    }] }))
    .unwrap();
    let sheet = part(&bytes, "xl/worksheets/sheet1.xml");
    assert!(sheet.contains("<mergeCell ref=\"A1:B1\"/>"), "{sheet}");
    assert!(
        sheet.contains("xSplit=\"1\" ySplit=\"2\""),
        "no frozen part: {sheet}"
    );
    let back = read_xlsx(&bytes).unwrap();
    assert_eq!(
        json!(back[0].rows),
        json!([["A long title over all of it", ""], ["x", "y"]])
    );
}

#[test]
fn the_cell_wins_over_the_header_and_the_header_over_the_column() {
    let map = json!({
        "columns": [{ "bold": true, "italic": true, "color": "#111111" }],
        "header": { "italic": false, "color": "#222222" },
    });
    let mut dress = Dress::read(map.as_object().unwrap(), "x").unwrap();
    let (value, own) = cell(&json!({ "value": 3, "color": "#333333" }), "x").unwrap();
    assert_eq!(value, json!(3));
    dress.cells.insert((0, 0), own);
    let first = dress.style(0, 0);
    assert_eq!(first.bold, Some(true));
    assert_eq!(first.italic, Some(false));
    assert_eq!(first.color, Some(0x333333));
    assert_eq!(dress.style(1, 0).color, Some(0x111111));
    assert!(dress.style(1, 1).is_plain());
}

#[test]
fn a_mistake_in_the_look_says_where_it_is() {
    let error = |look: Value| {
        let mut args = json!({ "rows": [["a", "b"]] });
        let all = args.as_object_mut().unwrap();
        all.extend(look.as_object().unwrap().clone());
        written(args).expect_err(&look.to_string())
    };
    assert!(error(json!({ "columns": [{}, { "widht": 3 }] })).contains("columns[2]"));
    assert!(error(json!({ "rows": [["a", { "vale": 1 }]] })).contains("rows[1][2]"));
    for bad in [
        json!({ "header": { "color": "red" } }),
        json!({ "header": { "fill": "#ééé" } }),
        json!({ "header": { "size": 0 } }),
        json!({ "header": 1 }),
        json!({ "columns": [{ "width": 300 }] }),
        json!({ "columns": [{ "options": ["a,b"] }] }),
        json!({ "columns": [{ "options": ["a".repeat(256)] }] }),
        json!({ "freeze": -1 }),
        json!({ "freeze": 1.5 }),
        json!({ "merge": ["A1"] }),
        json!({ "merge": ["B2:A1"] }),
        json!({ "merge": ["A1:B1", "B1:C1"] }),
        json!({ "filter": "yes" }),
        json!({ "rows": [[{ "value": {} }]] }),
    ] {
        error(bad);
    }
    // A text has no look, and a CSV leaves it out.
    assert!(ToWrite::read(&json!({ "text": "a", "freeze": 1 })).is_err());
    let csv = ToWrite::read(&json!({ "rows": [[{ "value": "a", "bold": true }]], "freeze": 1 }));
    let (_, bytes) = csv.unwrap().ready(Path::new("a.csv")).unwrap();
    assert_eq!(String::from_utf8(bytes).unwrap(), "\u{feff}a\r\n");
}
