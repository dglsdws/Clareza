use clareza_edit::{PropertyScope, apply_ops_to_model};

use super::*;

/// Three doors: a width in the file's unit, none, and an empty one.
const DOORS: &str = "ISO-10303-21;
HEADER;
FILE_DESCRIPTION((''),'2;1');
FILE_NAME('','',(''),(''),'','','');
FILE_SCHEMA(('IFC4'));
ENDSEC;
DATA;
#1=IFCPROJECT('0000000000000000000001',$,'P',$,$,$,$,$,#2);
#2=IFCUNITASSIGNMENT((#3));
#3=IFCSIUNIT(*,.LENGTHUNIT.,.MILLI.,.METRE.);
#10=IFCDOOR('0000000000000000000010',$,'A',$,$,$,$,$,$,$,$,$,$);
#11=IFCDOOR('0000000000000000000011',$,'B',$,$,$,$,$,$,$,$,$,$);
#12=IFCDOOR('0000000000000000000012',$,'C',$,$,$,$,$,$,$,$,$,$);
#20=IFCPROPERTYSINGLEVALUE('Width',$,IFCLENGTHMEASURE(900.),$);
#21=IFCPROPERTYSET('0000000000000000000021',$,'P',$,(#20));
#22=IFCRELDEFINESBYPROPERTIES('0000000000000000000022',$,$,$,(#10),#21);
#23=IFCPROPERTYSINGLEVALUE('Width',$,$,$);
#24=IFCPROPERTYSET('0000000000000000000024',$,'P',$,(#23));
#25=IFCRELDEFINESBYPROPERTIES('0000000000000000000025',$,$,$,(#12),#24);
ENDSEC;
END-ISO-10303-21;
";

fn set_in_all(name: &str, ty: &str, raw: &str) -> Result<Vec<(Option<f64>, String)>, String> {
    let model = IfcModel::from_bytes(DOORS.into()).unwrap();
    let ids = [10, 11, 12];
    let per = batch_values(&[((), &model, &ids[..])], ("P", name), ty, raw)?;
    let ops: Vec<_> = (per.into_iter().flat_map(|(_, values)| values))
        .map(|(entity, value)| EditOp::SetProperty {
            entity,
            pset: "P".into(),
            prop: name.into(),
            value,
            scope: PropertyScope::OccurrenceOnly,
        })
        .collect();
    let edited = apply_ops_to_model(&model, &ops).unwrap();
    let read = |id| edited.single_value(id, "P", name).unwrap();
    Ok((ids.iter().map(|&id| read(id)))
        .map(|(p, ty)| (p.number, ty))
        .collect())
}

#[test]
fn a_batch_keeps_the_type_of_the_property() {
    display::with_units(display::si(), Vec::new(), || {
        let length = (Some(1200.0), "IFCLENGTHMEASURE".to_owned());
        assert_eq!(set_in_all("Width", AUTOMATIC, "1.2 m"), Ok(vec![length; 3]));
        assert!(set_in_all("Width", AUTOMATIC, "wide").is_err());
        let text = (None, "IFCLABEL".to_owned());
        assert_eq!(set_in_all("New", AUTOMATIC, "wide"), Ok(vec![text; 3]));
        let text = (None, "IFCTEXT".to_owned());
        assert_eq!(set_in_all("Width", "IFCTEXT", "wide"), Ok(vec![text; 3]));
    });
}

#[test]
fn a_new_property_keeps_the_text_as_typed() {
    display::with_units(display::si(), Vec::new(), || {
        let model = IfcModel::from_bytes(DOORS.into()).unwrap();
        for raw in ["007", "1:50", "1/2", "2 h", "100 mm"] {
            let per = batch_values(&[((), &model, &[10][..])], ("P", "New"), AUTOMATIC, raw);
            let text = PropScalar::String(raw.into());
            let kept = PropValue::of_type(model.schema(), "IFCLABEL", text).unwrap();
            assert_eq!(per, Ok(vec![((), vec![(10, kept)])]), "{raw}");
        }
    });
}

#[test]
fn a_measure_with_three_decimals_is_not_ambiguous() {
    display::with_units(display::si(), Vec::new(), || {
        let metres = DOORS.replace(".MILLI.", "$").replace("(900.)", "(0.9)");
        let model = IfcModel::from_bytes(metres.into()).unwrap();
        for raw in ["1234 mm", "1,234 m", "10 ft"] {
            for ty in [AUTOMATIC, "IFCLENGTHMEASURE"] {
                let per = batch_values(&[((), &model, &[10][..])], ("P", "Width"), ty, raw);
                let value = per.unwrap().remove(0).1.remove(0).1;
                let op = EditOp::SetProperty {
                    entity: 10,
                    pset: "P".into(),
                    prop: "Width".into(),
                    value,
                    scope: PropertyScope::OccurrenceOnly,
                };
                let done = apply_ops_to_model(&model, &[op]).map(|_| ());
                assert!(done.is_ok(), "{raw} {ty}: {done:?}");
            }
        }
    });
}

#[test]
fn a_property_is_edited_in_the_unit_shown() {
    let p = Property {
        name: "Width".into(),
        value: "900".into(),
        number: Some(900.0),
        unit: Some("mm".into()),
        children: Vec::new(),
    };
    display::with_units(display::si(), Vec::new(), || {
        assert_eq!(draft_of("P", &p), "0.9 m");
        assert_eq!(typed_for("P", &p, "1,2"), Ok("1200".into()));
        assert_eq!(typed_for("P", &p, "5 mm"), Ok("5".into()));
        assert!(typed_for("P", &p, "5 kg").is_err());
    });
    let text = Property {
        value: "EI 30".into(),
        number: None,
        unit: None,
        ..p
    };
    assert_eq!(draft_of("P", &text), "EI 30");
    assert_eq!(typed_for("P", &text, "30"), Ok("30".into()));
}
