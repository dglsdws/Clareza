use super::*;

/// Needs a Japanese or Chinese font in the computer: without one, there is
/// nothing to check.
#[test]
fn letters_that_the_font_lacks_come_from_another() {
    if OtherFont::with(&['建'], false)
        .and_then(|f| Some(has(&f.parse()?, '建')))
        .is_none_or(|found| !found)
    {
        return;
    }
    let mut title = AbGlyphTitleText::new(Color::BLACK);
    title.update_title("Clareza");
    assert!(title.others.is_empty());
    let latin = title.pixmap().unwrap().height();

    title.update_title("Clareza — 建物.ifc");
    let fonts = title.fonts();
    assert!("Clareza建物.ifc".chars().all(|c| fonts.iter().any(|f| has(&f.font, c))));
    let glyphs = title.layout(&fonts);
    assert!(glyphs.iter().all(|(_, g)| g.id.0 != 0));
    // Side by side, and the height of the bar stays the same.
    assert!(glyphs.windows(2).all(|g| g[0].1.position.x < g[1].1.position.x));
    assert_eq!(title.pixmap().unwrap().height(), latin);

    // The same letters do not look for the font again.
    let others = title.others.len();
    title.update_title("物建");
    assert_eq!(title.others.len(), others);
}

#[test]
fn a_letter_that_no_font_has_does_not_stop_the_title() {
    let mut title = AbGlyphTitleText::new(Color::BLACK);
    title.update_title("a\u{10fffd}b");
    assert!(title.pixmap().is_some());
}
