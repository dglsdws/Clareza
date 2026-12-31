use super::*;

#[test]
fn editor_follows_its_rule() {
    let rule = |name: &str| Rule {
        name: name.into(),
        ..Default::default()
    };
    let mut group = RuleGroup::new("G");
    group.rules = vec![rule("a"), rule("b")];
    let mut st = RulesState::default();
    let old = [group];
    let origin_after = |st: &mut RulesState, names: &[&str]| {
        st.editor = Some(Editor {
            group: 0,
            origin: Some((0, 1)),
            rule: rule("em edição"),
            query: String::new(),
            preview: None,
            focus_name: false,
        });
        st.before_undo(&old);
        let mut new = old.clone();
        new[0].rules = names.iter().map(|n| rule(n)).collect();
        st.after_undo(&new);
        st.editor.take().unwrap().origin
    };
    assert_eq!(origin_after(&mut st, &["a", "b", "c"]), Some((0, 1)));
    assert_eq!(origin_after(&mut st, &["x", "a", "b"]), Some((0, 2)));
    // It no longer exists: saving creates another one, instead of replacing
    // the wrong one.
    assert_eq!(origin_after(&mut st, &["a", "c"]), None);
}
