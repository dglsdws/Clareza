use super::*;

fn findings(n: usize) -> Vec<Finding> {
    (0..n)
        .map(|i| (format!("#{i}"), "is empty".to_owned(), None))
        .collect()
}

#[test]
fn long_lists_are_cut() {
    let lines = (0..MAX_LISTED + 5).map(|i| i.to_string()).collect();
    assert!(truncate_list(lines, |n| t!("more-elements", n = n)).ends_with("and 5 more elements."));
}

#[test]
fn a_result_brings_its_title_and_the_rule_only_once() {
    let scene = Scene::default();
    let of = |n| Draft::from_findings(&scene, 0, "WR11", findings(n), Some("The rule."));
    assert!(of(0).is_none());
    let one = of(1).unwrap();
    assert_eq!(one.issue.topic.title, "WR11: #0");
    assert_eq!(
        one.issue.topic.description,
        "#0 ()\n  • is empty\n\nThe rule."
    );
    let many = of(3).unwrap();
    let text = &many.issue.topic.description;
    assert_eq!(text.matches("The rule.").count(), 1, "{text}");
    assert!(
        text.starts_with("1. #0") && text.contains("\n3. #2"),
        "{text}"
    );
}

#[test]
fn one_for_all_or_one_for_each() {
    let (scene, view, camera, section) = Default::default();
    let on = Screen {
        scene: &scene,
        view: &view,
        camera: &camera,
        section: &section,
        aspect: 1.0,
    };
    let mut d = Draft::from_findings(&scene, 0, "WR11", findings(3), None).unwrap();
    d.labels = "a, b".into();
    let (all, pictures) = d.clone().create(&on, "Ana".into());
    assert_eq!((all.len(), pictures.len()), (1, 0));
    assert_eq!(all[0].topic.author, "Ana");
    d.split = true;
    assert_eq!(d.count(), 3);
    let (each, _) = d.create(&on, "Ana".into());
    let titles: Vec<_> = each.iter().map(|i| i.topic.title.as_str()).collect();
    assert_eq!(titles, ["WR11: #0", "WR11: #1", "WR11: #2"]);
    assert_ne!(each[0].topic.guid, each[1].topic.guid);
    assert!(each.iter().all(|i| i.topic.labels == ["a", "b"]));
    assert!(each.iter().all(|i| i.source.is_some()));
}

#[test]
fn says_what_is_missing() {
    let mut d = Draft::new(Vec::new(), Vec::new(), TYPE_OTHER);
    assert!(d.problem(" ").is_some());
    assert!(d.problem("Ana").is_some());
    d.issue.topic.title = "Door".into();
    assert_eq!(d.problem("Ana"), None);
    d.due = "never".into();
    assert!(d.problem("Ana").is_some());
    d.due.clear();
    d.items = vec![DraftItem::default(); MAX_SPLIT + 1];
    assert_eq!(d.problem("Ana"), None);
    d.split = true;
    assert!(d.problem("Ana").is_some());
}
