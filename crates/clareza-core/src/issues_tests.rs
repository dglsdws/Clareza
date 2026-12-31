use super::*;

#[test]
fn a_due_date_has_to_be_clear() {
    let due = parse_due("2026-12-31").unwrap();
    assert!(due.starts_with("2026-12-31T00:00:00"), "{due}");
    assert_eq!(due_text(&due), "2026-12-31");
    // "5/8" doesn't say whether it is May or August.
    for bad in ["", "2026-02-31", "31/12/2026", "5/8", "abc", "2026"] {
        assert!(parse_due(bad).is_none(), "{bad}");
    }
    clareza_i18n::with("pt-BR", clareza_i18n::Decimal::Auto, || {
        assert_eq!(parse_due("31/12/2026").as_ref(), Some(&due));
        assert_eq!(parse_due("2026-12-31").as_ref(), Some(&due));
        assert_eq!(due_text(&due), "31/12/2026");
        assert_eq!(due_text(&parse_due("1/2/27").unwrap()), "01/02/2027");
        assert!(parse_due("5/8").is_some());
        for bad in ["", "31/02/2026", "abc", "1/2/3/4", "2026"] {
            assert!(parse_due(bad).is_none(), "{bad}");
        }
    });
    // Month first, as in the US.
    let day = |t| parse_day(t, "%m/%d/%Y").map(|d| d.to_string());
    for text in ["12/31/2026", "12-31-26", "2026-12-31"] {
        assert_eq!(day(text).as_deref(), Some("2026-12-31"), "{text}");
    }
    assert_eq!(day("31/12/2026"), None);
    // Midnight written in another time zone is still that day.
    assert_eq!(due_text("2026-12-31T00:00:00Z"), "2026-12-31");
    assert_eq!(due_text("2026-12-31T00:00:00+09:00"), "2026-12-31");
    assert_eq!(due_text(""), "");
}

#[test]
fn a_due_date_stays_on_its_day_in_any_time_zone() {
    let due = |y, m, d, zone: &str| {
        let day = jiff::civil::date(y, m, d);
        let text = due_in(day, TimeZone::get(zone).unwrap());
        assert_eq!(due_day(&text), Some(day), "{text}");
        text
    };
    assert_eq!(
        due(2026, 12, 31, "America/Sao_Paulo"),
        "2026-12-31T00:00:00-03:00"
    );
    // Midnight did not exist: daylight saving time started.
    assert_eq!(
        due(2018, 11, 4, "America/Sao_Paulo"),
        "2018-11-04T00:00:00Z"
    );
    assert_eq!(due(1905, 1, 1, "America/Sao_Paulo"), "1905-01-01T00:00:00Z");
}

#[test]
fn late_only_while_open() {
    let mut t = Topic {
        due: parse_due("2026-12-10").unwrap(),
        status: "Open".into(),
        ..Default::default()
    };
    let at = |d| jiff::civil::date(2026, 12, d);
    assert!(!is_late(&t, at(10)));
    assert!(is_late(&t, at(11)));
    t.status = "Closed".into();
    assert!(!is_late(&t, at(11)));
}

#[test]
fn standard_values_are_translated_and_others_kept() {
    assert_eq!(status_label("in progress"), "In progress");
    assert_eq!(status_label("Aguardando cliente"), "Aguardando cliente");
    assert_eq!(priority_label("High"), "High");
    assert!(is_closed("Closed") && is_closed("Fechado") && !is_closed("Active"));
    assert_eq!(parse_labels(" a, b;a ,, c"), ["a", "b", "c"]);
}

#[test]
fn import_adds_updates_and_reports_conflicts() {
    let mut list = vec![Issue::new("ana")];
    list[0].topic.title = "Duto".into();
    list[0].base = Some(Base::synced(&list[0].topic));
    let mut reply = list[0].topic.clone();
    reply.status = "Closed".into();
    reply.modified = "2099-01-01T00:00:00Z".into();
    let other = Issue::new("beto").topic;
    let mut out = Imported::default();
    import(&mut list, vec![reply.clone(), other], &mut out);
    assert_eq!((out.added, out.updated, out.unchanged), (1, 1, 0));
    assert_eq!(list[0].topic.status, "Closed");
    assert!(out.conflicts.is_empty());

    // Now both change the status.
    list[0].topic.status = "In Progress".into();
    reply.status = "Resolved".into();
    reply.modified = "2099-01-02T00:00:00Z".into();
    let mut out = Imported::default();
    import(&mut list, vec![reply], &mut out);
    assert_eq!(out.conflicts.len(), 1);
    assert_eq!(list[0].topic.status, "Resolved");
    flip_conflict(&mut list, &mut out.conflicts[0], "ana");
    assert_eq!(list[0].topic.status, "In Progress");
}

#[test]
fn json_is_flat_and_old_sessions_still_open() {
    let mut i = Issue::new("ana");
    i.source = Some(IssueSource::Integrity {
        code: "GUID_DUP".into(),
    });
    let json = serde_json::to_string(&i).unwrap();
    assert!(json.contains("\"topic_type\"") && !json.contains("\"topic\""));
    assert_eq!(serde_json::from_str::<Issue>(&json).unwrap(), i);
}

#[test]
fn a_date_with_hyphens_and_a_short_year() {
    let day = |t, f| parse_day(t, f).map(|d| d.to_string());
    for (text, format) in [("25-12-26", "%d/%m/%Y"), ("12-25-26", "%m/%d/%Y")] {
        assert_eq!(day(text, format).as_deref(), Some("2026-12-25"), "{text}");
    }
}
