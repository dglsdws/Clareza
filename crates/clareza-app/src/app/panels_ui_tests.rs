use super::*;

fn stamp(data: u64, id: u32) -> Stamp {
    let element = Some(ElemKey { model: 0, id });
    Stamp { data, element }
}

#[test]
fn a_panel_waits_for_the_data_to_settle() {
    let mut l = Live::new(stamp(1, 7));
    assert_eq!(l.due(), Some(Duration::ZERO));
    l.seen = Some(stamp(1, 7));
    assert_eq!(l.due(), None);
    l.follow(stamp(2, 7));
    assert!(l.due().unwrap() > Duration::ZERO);
    l.now.1 = Instant::now().checked_sub(SETTLE).unwrap();
    l.follow(stamp(2, 7));
    assert_eq!(l.due(), Some(Duration::ZERO));
    // A slow one waits for the user to ask.
    l.slow = true;
    assert!(l.is_old());
    assert_eq!(l.due(), None);
    l.seen = None;
    assert_eq!(l.due(), Some(Duration::ZERO));
}

#[test]
fn another_element_starts_over() {
    let mut l = Live::new(stamp(1, 7));
    l.seen = Some(stamp(1, 7));
    l.failed = Some("x".into());
    l.shown = Some(Shown::not_started("y".into()));
    l.follow(stamp(1, 8));
    assert!(l.failed.is_none() && l.shown.is_none());
    assert_eq!(l.due(), Some(Duration::ZERO));
}
