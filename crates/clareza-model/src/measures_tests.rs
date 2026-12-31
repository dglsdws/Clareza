use super::*;
use crate::IfcModel;

#[test]
fn same_meaning_in_every_class() {
    let src = "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION((''),'2;1');\n\
             FILE_NAME('u.ifc','2026-01-01T00:00:00',(''),(''),'','','');\n\
             FILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n\
             #1=IFCPROJECT('0000000000000000000001',$,'P',$,$,$,$,$,#2);\n\
             #2=IFCUNITASSIGNMENT((#3));\n\
             #3=IFCSIUNIT(*,.LENGTHUNIT.,.MILLI.,.METRE.);\n\
             #10=IFCWALL('0000000000000000000010',$,'A',$,$,$,$,$,$);\n\
             #11=IFCWALL('0000000000000000000011',$,'B',$,$,$,$,$,$);\n\
             #12=IFCDOOR('0000000000000000000012',$,'C',$,$,$,$,$,2100.,900.,$,$,$);\n\
             #20=IFCQUANTITYLENGTH('Width',$,$,200.,$);\n\
             #21=IFCELEMENTQUANTITY('0000000000000000000021',$,'Qto',$,$,(#20));\n\
             #22=IFCRELDEFINESBYPROPERTIES('0000000000000000000022',$,$,$,(#10,#12),#21);\n\
             #30=IFCMATERIALLAYER($,12.5,$,$,$,$,$);\n\
             #31=IFCMATERIALLAYER($,70.,$,$,$,$,$);\n\
             #32=IFCMATERIALLAYERSET((#30,#31,#30),$,$);\n\
             #33=IFCMATERIALLAYERSETUSAGE(#32,.AXIS2.,.POSITIVE.,0.,$);\n\
             #34=IFCRELASSOCIATESMATERIAL('0000000000000000000034',$,$,$,(#10,#11),#33);\n\
             ENDSEC;\nEND-ISO-10303-21;\n";
    let model = IfcModel::from_bytes(src.as_bytes().to_vec()).unwrap();
    let of = |id| {
        stated_measures(model.entity(id).unwrap(), &model.units())
            .into_iter()
            .map(|(m, v, s)| (m, (v * 1e6).round() / 1e6, s))
            .collect::<Vec<_>>()
    };
    let one = |m, v, s: &str| (m, v, s.to_owned());
    // The quantity takes priority over the layers.
    assert_eq!(of(10), [one(Measure::Thickness, 0.2, "Qto.Width")]);
    assert_eq!(of(11), [one(Measure::Thickness, 0.095, "material layers")]);
    // In a door, the same quantity is the width, and takes priority over
    // the attribute.
    assert_eq!(
        of(12),
        [
            one(Measure::Width, 0.2, "Qto.Width"),
            one(Measure::Height, 2.1, "OverallHeight"),
            one(Measure::Area, 0.42, "width × height")
        ]
    );
}
