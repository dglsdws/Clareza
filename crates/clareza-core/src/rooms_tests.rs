use super::*;
use crate::scene::{LoadedModel, Scene};
use crate::table::{Column, compare_numbers};
use std::cmp::Ordering;

fn space(n: u32, name: &str, x: f64, w: f64) -> String {
    format!(
        "#{n}0=IFCSPACE('00000000000000000000{n}',$,'{n}',$,$,#3,#{n}5,'{name}',.ELEMENT.,$,$);\n\
                 #{n}1=IFCCARTESIANPOINT(({x:.1},1500.));\n\
                 #{n}2=IFCAXIS2PLACEMENT2D(#{n}1,$);\n\
                 #{n}3=IFCRECTANGLEPROFILEDEF(.AREA.,$,#{n}2,{w:.1},3000.);\n\
                 #{n}4=IFCEXTRUDEDAREASOLID(#{n}3,#5,#6,2700.);\n\
                 #{n}5=IFCPRODUCTDEFINITIONSHAPE($,$,(#{n}6));\n\
                 #{n}6=IFCSHAPEREPRESENTATION(#8,'Body','SweptSolid',(#{n}4));\n"
    )
}

/// Door and window without a mesh: the placement and the attributes are
/// what count.
fn filler(n: u32, class: &str, at: &str, x_axis: &str, h: f64, w: f64) -> String {
    format!(
        "#{n}0={class}('00000000000000000000{n}',$,'{n}',$,$,#{n}1,$,$,{h:.1},{w:.1},$,$,$);\n\
                 #{n}1=IFCLOCALPLACEMENT(#3,#{n}2);\n\
                 #{n}2=IFCAXIS2PLACEMENT3D(#{n}3,#6,#{n}4);\n\
                 #{n}3=IFCCARTESIANPOINT(({at}));\n\
                 #{n}4=IFCDIRECTION(({x_axis}));\n"
    )
}

/// 2 cm curtain wall plate in the YZ plane, from y = 0 to 3 m.
fn plate(n: u32, x: f64, z: f64, h: f64, material: &str) -> String {
    format!(
        "#{n}0=IFCPLATE('00000000000000000000{n}',$,'{n}',$,$,#{n}7,#{n}5,$,.CURTAIN_PANEL.);\n\
             #{n}1=IFCCARTESIANPOINT(({x:.1},1500.));\n\
             #{n}2=IFCAXIS2PLACEMENT2D(#{n}1,$);\n\
             #{n}3=IFCRECTANGLEPROFILEDEF(.AREA.,$,#{n}2,20.,3000.);\n\
             #{n}4=IFCEXTRUDEDAREASOLID(#{n}3,#5,#6,{h:.1});\n\
             #{n}5=IFCPRODUCTDEFINITIONSHAPE($,$,(#{n}6));\n\
             #{n}6=IFCSHAPEREPRESENTATION(#8,'Body','SweptSolid',(#{n}4));\n\
             #{n}7=IFCLOCALPLACEMENT(#3,#{n}8);\n\
             #{n}8=IFCAXIS2PLACEMENT3D(#{n}9,$,$);\n\
             #{n}9=IFCCARTESIANPOINT((0.,0.,{z:.1}));\n\
             #1{n}0=IFCMATERIAL('{material}',$,$);\n\
             #1{n}1=IFCRELASSOCIATESMATERIAL('00000000000000000001{n}',$,$,$,(#{n}0),#1{n}0);\n"
    )
}

fn file(name: &str, parts: &[String]) -> LoadedModel {
    let src = [
        "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION((''),'2;1');\n\
             FILE_NAME('u.ifc','2026-01-01T00:00:00',(''),(''),'','','');\n\
             FILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n\
             #1=IFCPROJECT('0000000000000000000001',$,'P',$,$,$,$,(#8),#2);\n\
             #2=IFCUNITASSIGNMENT((#7));\n\
             #3=IFCLOCALPLACEMENT($,#5);\n\
             #4=IFCCARTESIANPOINT((0.,0.,0.));\n\
             #5=IFCAXIS2PLACEMENT3D(#4,$,$);\n\
             #6=IFCDIRECTION((0.,0.,1.));\n\
             #7=IFCSIUNIT(*,.LENGTHUNIT.,.MILLI.,.METRE.);\n\
             #8=IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,1.E-5,#5,$);\n"
            .to_owned(),
        parts.concat(),
        "ENDSEC;\nEND-ISO-10303-21;\n".to_owned(),
    ]
    .concat();
    let path = std::env::temp_dir().join(format!("clareza-{name}-{}.ifc", std::process::id()));
    std::fs::write(&path, src).unwrap();
    let loaded = LoadedModel::load(path.clone());
    std::fs::remove_file(&path).unwrap();
    loaded.unwrap()
}

/// A 4 × 3 m living room and a 2 × 3 m bedroom, with 20 cm between them; a
/// door between the two, a window in the south wall of the living room and
/// another that the file links to the bedroom, despite being far from it. A
/// storage room with nothing. Millimeters.
fn house() -> LoadedModel {
    let boundary = "#900=IFCRELSPACEBOUNDARY('0000000000000000000900',$,$,$,#200,#500,$,\
                        .PHYSICAL.,.EXTERNAL.);\n";
    file(
        "rooms",
        &[
            space(10, "Sala", 2000.0, 4000.0),
            space(20, "Quarto", 5200.0, 2000.0),
            space(60, "Depósito", 20000.0, 2000.0),
            filler(30, "IFCDOOR", "4100.,1000.,0.", "0.,1.,0.", 2100.0, 800.0),
            filler(
                40,
                "IFCWINDOW",
                "1000.,-100.,1000.",
                "1.,0.,0.",
                1000.0,
                2000.0,
            ),
            filler(
                50,
                "IFCWINDOW",
                "9000.,9000.,1000.",
                "1.,0.,0.",
                1000.0,
                600.0,
            ),
            boundary.to_owned(),
        ],
    )
}

/// Value of an element: `None` if there is none.
fn value(s: &Scene, model: usize, id: u32, f: RoomField) -> Option<String> {
    let records = &s.index.records[s.models[model].range.clone()];
    let r = records.iter().find(|r| r.id == id).unwrap();
    r.room_fact(f).map(|f| f.text.clone())
}

#[test]
fn rooms_and_windows_in_different_files() {
    let mut s = Scene::default();
    let rooms = s.add(file(
        "only-rooms",
        &[
            space(10, "Sala", 2000.0, 4000.0),
            space(20, "Quarto", 5200.0, 2000.0),
        ],
    ));
    let is = |s: &Scene, m, id, f, v: Option<&str>| {
        assert_eq!(value(s, m, id, f).as_deref(), v, "{m} #{id} {f:?}");
    };
    // With no window open, nothing is said.
    is(&s, 0, 100, RoomField::Windows, None);
    let window = || {
        filler(
            40,
            "IFCWINDOW",
            "1000.,-100.,1000.",
            "1.,0.,0.",
            1000.0,
            2000.0,
        )
    };
    let facade = s.add(file(
        "facade",
        &[
            window(),
            // East of the bedroom: glass up to the floor above and an
            // opaque sheet.
            plate(50, 6300.0, 0.0, 5400.0, "Vidro laminado"),
            plate(51, 6300.0, -900.0, 900.0, "Lã de vidro"),
            "#900=IFCCURTAINWALL('0000000000000000000900',$,'F',$,$,$,$,$,$);\n\
                 #901=IFCRELAGGREGATES('0000000000000000000901',$,$,$,#900,(#500,#510));\n"
                .to_owned(),
        ],
    ));
    let linked = |s: &Scene| {
        is(s, 1, 400, RoomField::Room, Some("Sala"));
        is(s, 1, 500, RoomField::Room, Some("Quarto"));
        is(s, 1, 510, RoomField::Room, None);
        is(s, 0, 100, RoomField::Windows, Some("1"));
        is(s, 0, 100, RoomField::WindowArea, Some("2 m²"));
        is(s, 0, 100, RoomField::CurtainGlass, Some("0 m²"));
        is(s, 0, 200, RoomField::Windows, Some("0"));
    };
    linked(&s);
    // 3 m × 2.7 m ceiling height; the glass above the ceiling does not
    // count.
    let glass = value(&s, 0, 200, RoomField::CurtainGlass).unwrap();
    let glass = clareza_model::parse_number(glass.trim_end_matches(" m²")).unwrap();
    assert!((glass - 8.1).abs() < 0.5, "{glass}");
    let sala = &s.index.records[s
        .global_of(ElemKey {
            model: rooms,
            id: 100,
        })
        .unwrap()];
    assert_eq!(
        sala.room.linked,
        [ElemKey {
            model: facade,
            id: 400
        }]
    );

    // The same curtain wall in one more file does not count twice.
    let copy = s.add(file("copy", &[window()]));
    linked(&s);
    is(&s, 2, 400, RoomField::Room, Some("Sala"));
    // Far from the spaces, it stops counting; back again, it counts.
    s.remove(copy);
    s.model_mut(facade).unwrap().adjust.offset = DVec3::new(0.0, -50.0, 0.0);
    s.realign();
    is(&s, 0, 100, RoomField::Windows, None);
    is(&s, 1, 400, RoomField::Room, None);
    s.model_mut(facade).unwrap().adjust.offset = DVec3::ZERO;
    s.realign();
    linked(&s);
    // Revision opened only for comparison: it is not mixed in.
    s.model_mut(facade).unwrap().reference = true;
    s.link_rooms();
    is(&s, 0, 100, RoomField::Windows, None);
}

#[test]
fn rooms_and_their_openings() {
    let mut m = Scene::default();
    let id = m.add(house());
    let check = |m: &Scene| {
        let get = |id: u32, f: RoomField| {
            let r = m.index.records.iter().find(|r| r.id == id).unwrap();
            let c = Column::Room(f);
            (c.value(r, "").into_owned(), c.is_derived(r))
        };
        let yes = |t: &str| (t.to_owned(), true);
        let no = |t: &str| (t.to_owned(), false);
        assert_eq!(get(100, RoomField::Room), no("Sala"));
        assert_eq!(get(100, RoomField::Narrowest), yes("3 m"));
        assert_eq!(get(200, RoomField::Narrowest), yes("2 m"));
        assert_eq!(get(100, RoomField::Doors), yes("1"));
        assert_eq!(get(200, RoomField::Doors), yes("1"));
        assert_eq!(get(300, RoomField::Room), yes("Quarto, Sala"));
        assert_eq!(get(400, RoomField::Room), yes("Sala"));
        // 2 m² of window for 12 m² of floor.
        assert_eq!(get(100, RoomField::WindowArea), yes("2 m²"));
        assert_eq!(get(100, RoomField::Daylight), yes("16.7 %"));
        // What the file states holds even when far; the door is inferred.
        assert_eq!(get(500, RoomField::Room), no("Quarto"));
        assert_eq!(get(200, RoomField::Windows).0, "1");
        assert_eq!(get(200, RoomField::Daylight).0, "10 %");
        assert_eq!(get(600, RoomField::Windows).0, "0");
        assert_eq!(get(600, RoomField::WindowArea).0, "0 m²");
        assert_eq!(get(600, RoomField::Daylight).0, "0 %");
    };
    check(&m);
    // After editing information, the data is still there.
    let again = house().model;
    assert!(m.update_model_metadata(id, again, DAffine3::IDENTITY));
    check(&m);
}

/// Spaces of the files in `CLAREZA_IFC`, separated by `;`.
#[test]
#[ignore = "needs a file"]
fn prints_what_is_known_of_real_rooms() {
    let mut s = Scene::default();
    for f in std::env::var("CLAREZA_IFC").unwrap().split(';') {
        s.add(LoadedModel::load(f.into()).unwrap());
    }
    let start = std::time::Instant::now();
    s.link_rooms();
    println!("ligar: {:?}", start.elapsed());
    for m in &s.models {
        for r in &s.index.records[m.range.clone()] {
            let facts: Vec<String> = (r.room.facts.iter())
                .map(|f| format!("{} {}", f.field.label(), f.text))
                .collect();
            if !facts.is_empty() {
                println!("{} #{} {}: {}", r.class, r.id, r.name, facts.join(" | "));
            }
        }
    }
}

#[test]
fn ratios_accept_fractions() {
    let cmp = |want| compare_numbers("16.7 %", want);
    assert_eq!(cmp("1/6"), Some(Ordering::Equal));
    assert_eq!(cmp("1/8"), Some(Ordering::Greater));
    assert_eq!(cmp("12,5%"), Some(Ordering::Greater));
    assert_eq!(cmp("20 %"), Some(Ordering::Less));
    assert_eq!(compare_numbers("2 m", "1/6"), None);
    assert_eq!(cmp("1/0"), None);
}
