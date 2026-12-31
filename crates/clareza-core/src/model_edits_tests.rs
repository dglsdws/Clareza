use clareza_edit::AttrValue;

use super::*;
use crate::scene::tests::block;

fn rename(id: ModelId, name: &str) -> ModelOps {
    let op = EditOp::SetAttribute {
        entity: 13,
        attr: "Name".into(),
        value: AttrValue::Text(name.into()),
    };
    vec![(id, vec![op])]
}

fn name(scene: &Scene, id: ModelId) -> String {
    let m = scene.model(id).unwrap();
    m.model.entity(13).unwrap().get_str("Name").unwrap()
}

#[test]
fn a_trial_goes_back_to_what_was_there() {
    let mut scene = Scene::default();
    let id = scene.add(block("0.21"));
    let mut edits = ModelEdits::default();
    let done = edits.edit(&mut scene, "one", rename(id, "A")).unwrap();
    assert_eq!((done, edits.is_dirty(id)), (vec![id], true));

    let mut trial = Trial::default();
    for n in ["B", "C"] {
        let ops = rename(id, n);
        trial.include(&scene, &edits, &ops);
        edits.edit(&mut scene, n, ops).unwrap();
    }
    assert_eq!(trial.models(), [id]);
    let key = ElemKey { model: id, id: 13 };
    assert_eq!(trial.summary(&scene, &[key]).changed, [key]);

    // Kept, the two are a single step.
    trial.join(&mut edits, "both");
    edits.step(&mut scene, &[id], false).unwrap();
    assert_eq!(name(&scene, id), "A");
    edits.step(&mut scene, &[id], true).unwrap();
    assert_eq!(name(&scene, id), "C");

    // Dropped, not even the history has them.
    trial.put_back(&mut scene, &mut edits, None);
    assert_eq!(name(&scene, id), "A");
    edits.step(&mut scene, &[id], false).unwrap();
    assert_eq!(name(&scene, id), "W");
    assert!(!edits.is_dirty(id));
}

#[test]
fn the_previous_revision_does_not_change() {
    let mut scene = Scene::default();
    let id = scene.add(block("0.22"));
    scene.model_mut(id).unwrap().reference = true;
    let mut edits = ModelEdits::default();
    let done = edits.edit(&mut scene, "one", rename(id, "A"));
    assert_eq!(done, Ok(Vec::new()));
    assert_eq!(name(&scene, id), "W");
}

#[test]
fn writes_what_changed() {
    let mut scene = Scene::default();
    let id = scene.add(block("0.23"));
    let mut edits = ModelEdits::default();
    edits.edit(&mut scene, "one", rename(id, "Nova")).unwrap();
    let dir = std::env::temp_dir().join(format!("clareza-write-{}", std::process::id()));
    let dest = dir.join("new").join("a.ifc");
    edits.write(&mut scene, id, &dest).unwrap();
    assert!(!edits.is_dirty(id));
    let text = std::fs::read_to_string(&dest).unwrap();
    std::fs::remove_dir_all(dir).unwrap();
    assert!(text.contains("'Nova'"), "{text}");
}
