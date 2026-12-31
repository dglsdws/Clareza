use clareza_geometry::ModelGeometry;

use super::*;
use crate::scene::ViewState;

fn mesh(visible: bool) -> ElementMesh {
    ElementMesh {
        id: 1,
        class: "IfcSpace".into(),
        parts: Vec::new(),
        lines: Vec::new(),
        default_visible: visible,
        far_away: false,
        bounds: ([0.0; 3], [1.0; 3]),
    }
}

#[test]
fn focus_reveals_hidden_isolated_out_and_space_elements() {
    let geom = ModelGeometry {
        elements: vec![mesh(true), mesh(false)],
        ..Default::default()
    };
    let mut view = ViewState::default();
    view.hide_indices([0]);
    view.isolated = Some([1].into_iter().collect());
    assert!(!view.is_visible(0, &geom));
    assert!(!view.is_visible(1, &geom));
    view.reveal(&geom, &[0, 1]);
    assert!(view.is_visible(0, &geom));
    assert!(view.is_visible(1, &geom));
}
