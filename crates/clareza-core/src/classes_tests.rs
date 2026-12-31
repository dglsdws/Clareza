use super::*;

#[test]
fn summary_adds_models_and_flags_losses() {
    let mut a = ReclassPlan {
        already: 1,
        types_converted: 2,
        ..Default::default()
    };
    a.lost.insert("PredefinedType", 3);
    let mut b = ReclassPlan::default();
    b.lost.insert("PredefinedType", 1);
    b.blocked.push((7, "x".into()));
    let plans = [(0, a), (1, b)];
    clareza_i18n::with("en", clareza_i18n::Decimal::Auto, || {
        let lines = describe(&plans, "IfcWall").into_iter().map(|(_, t)| t);
        assert_eq!(
            lines.collect::<Vec<_>>(),
            [
                "1 is already IfcWall",
                "2 types change too",
                "PredefinedType does not fit the new class and is lost in 4 elements",
                "1 element cannot change and stays as it is",
            ]
        );
    });
    let lines = describe(&plans, "IfcWall");
    assert_eq!(lines[0], (false, "1 is already IfcWall".to_owned()));
    assert_eq!(lines[1], (false, "2 types change too".to_owned()));
    assert!(lines[2].0 && lines[2].1.contains("PredefinedType"));
    assert!(lines[2].1.contains("4 elements"));
    assert!(lines[3].0 && lines[3].1.starts_with("1 element cannot"));
    assert_eq!(lines.len(), 4);
}

#[test]
fn models_with_different_schemas_share_only_common_classes() {
    let t = |class, predefined| ClassTarget { class, predefined };
    let got = common_targets(
        [
            vec![t("IfcWall", &["SOLIDWALL"][..]), t("IfcChimney", &[][..])],
            vec![t("IfcWall", &[][..]), t("IfcRoof", &[][..])],
        ]
        .into_iter(),
    );
    assert_eq!(got, [t("IfcWall", &[])]);
}

#[test]
fn class_labels_fall_back_to_class_without_prefix() {
    assert_eq!(class_label("IfcWall"), "Walls");
    assert_eq!(class_label("IfcTendon"), "Tendon");
}
