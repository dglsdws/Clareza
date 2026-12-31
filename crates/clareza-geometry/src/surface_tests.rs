use super::*;

/// Curve with a stretch parallel to the extrusion direction: its projection
/// has fewer points than the curve. This used to misalign the indices, and
/// a parameter past the end crashed the program (index out of bounds).
#[test]
fn curve_segment_parallel_to_extrusion_does_not_panic() {
    let text = "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION((''),'2;1');\n\
            FILE_NAME('t.ifc','2024-01-01T00:00:00',(''),(''),'','','');\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n\
            #1=IFCCARTESIANPOINT((0.,0.,0.));\n#2=IFCAXIS2PLACEMENT3D(#1,$,$);\n\
            #10=IFCCARTESIANPOINT((0.,0.));\n#11=IFCCARTESIANPOINT((1.,0.));\n#12=IFCCARTESIANPOINT((1.,1.));\n\
            #13=IFCPOLYLINE((#10,#11,#12));\n#14=IFCARBITRARYOPENPROFILEDEF(.CURVE.,$,#13);\n\
            #15=IFCDIRECTION((1.,0.,0.));\n#16=IFCSURFACEOFLINEAREXTRUSION(#14,#2,#15,1.);\n\
            ENDSEC;\nEND-ISO-10303-21;\n";
    let m = clareza_model::IfcModel::from_bytes(text.as_bytes().to_vec()).unwrap();
    let ext = Extrusion::new(m.entity(16).unwrap()).unwrap();
    for s in [-1.0, 0.0, 0.5, 1.0, 10.0] {
        let p = ext.eval(DVec2::new(s, 0.3));
        assert!(p.is_finite(), "s={s}: {p:?}");
    }
    // Round trip at a point on the surface.
    let p = ext.eval(DVec2::new(0.5, 0.25));
    let back = ext.eval(ext.to_uv(p));
    assert!((back - p).length() < 1e-9, "{p:?} → {back:?}");
}
