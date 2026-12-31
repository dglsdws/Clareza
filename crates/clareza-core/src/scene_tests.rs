use std::sync::atomic::{AtomicUsize, Ordering};

use super::*;

/// A model made of these entities.
pub(crate) fn loaded(name: &str, data: &str) -> LoadedModel {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let text = format!(
        "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION((''),'2;1');\n\
         FILE_NAME('','',(''),(''),'','','');\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n\
         {data}\nENDSEC;\nEND-ISO-10303-21;\n"
    );
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let name = format!("{name}-{}-{n}.ifc", std::process::id());
    let path = std::env::temp_dir().join(name);
    std::fs::write(&path, text).unwrap();
    let loaded = LoadedModel::load(path.clone()).unwrap();
    let _ = std::fs::remove_file(path);
    loaded
}

/// A wall with this length, in metres.
pub(crate) fn block(length: &str) -> LoadedModel {
    let text = format!(
        "#1=IFCCARTESIANPOINT((0.,0.,0.));
#2=IFCAXIS2PLACEMENT3D(#1,$,$);
#3=IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,1.E-5,#2,$);
#4=IFCSIUNIT(*,.LENGTHUNIT.,$,.METRE.);
#5=IFCUNITASSIGNMENT((#4));
#6=IFCPROJECT('0000000000000000000001',$,'P',$,$,$,$,(#3),#5);
#7=IFCLOCALPLACEMENT($,#2);
#8=IFCRECTANGLEPROFILEDEF(.AREA.,$,$,{length},0.33333);
#9=IFCDIRECTION((0.,0.,1.));
#10=IFCEXTRUDEDAREASOLID(#8,#2,#9,2.71828);
#11=IFCSHAPEREPRESENTATION(#3,'Body','SweptSolid',(#10));
#12=IFCPRODUCTDEFINITIONSHAPE($,$,(#11));
#13=IFCWALL('0000000000000000000002',$,'W',$,$,#7,#12,$,$);"
    );
    let loaded = loaded(&format!("clareza-block-{length}"), &text);
    assert_eq!(loaded.geometry.elements.len(), 1);
    loaded
}

/// Brought back from far away, the model returns with its exact
/// measurements.
#[test]
fn a_distant_model_keeps_its_precision() {
    let mut near = Scene::default();
    near.add(block("0.2"));
    near.add(block("12.34567"));
    let far = DVec3::new(680_000.4, 7_400_000.7, 0.0);
    // Far away already on opening, or moved far away later.
    for later in [false, true] {
        let mut scene = Scene::default();
        scene.add(block("0.2"));
        let adjust = |offset| ManualAdjust {
            offset,
            rotation_deg: 0.0,
        };
        let first = adjust(if later { DVec3::ZERO } else { far });
        let b = scene.next_id;
        scene.next_id += 1;
        let model = block("12.34567");
        let pivot = model.geometry.origin;
        scene.insert_adjusted(1, b, model, Some((first, pivot)));
        if later {
            scene.model_mut(b).unwrap().adjust = adjust(far);
            scene.realign();
        }
        assert!(scene.model(b).unwrap().exact.is_some());
        scene.model_mut(b).unwrap().adjust = ManualAdjust::default();
        scene.realign();
        assert!(scene.model(b).unwrap().exact.is_none());
        assert_eq!(scene.geometry.elements.len(), 2);
        for (x, y) in (scene.geometry.elements.iter()).zip(&near.geometry.elements) {
            for (p, q) in x.parts.iter().zip(&y.parts) {
                for (a, b) in p.positions.iter().zip(&q.positions) {
                    let off = Vec3::from(*a).distance(Vec3::from(*b));
                    assert!(off < 1e-4, "{off} m");
                }
            }
        }
    }
}
