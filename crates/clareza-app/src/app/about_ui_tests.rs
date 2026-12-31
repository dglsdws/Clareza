use super::*;

#[test]
fn the_credits_have_an_author() {
    let author: Vec<_> = people(CREDITS, "Author and maintainer").collect();
    assert_eq!(author, ["Douglas Wellington dos Santos"]);
    // The window looks for these.
    for section in ["Code", "Translations", "Documentation"] {
        assert!(CREDITS.contains(&format!("\n### {section}")));
    }
}

#[test]
fn each_list_of_the_credits_has_its_own_people() {
    let text = "## Author\n\n- A ([a](x))\n\n## Contributors\n\nBy name.\n\n### Code\n\n\
                    - B ([b](x))\n- C\n\n### Translations\n\n- Portuguese (Portugal): D ([d](x))\n";
    let of = |section| people(text, section).collect::<Vec<_>>();
    assert_eq!(of("Author"), ["A"]);
    assert_eq!(of("Code"), ["B", "C"]);
    assert_eq!(of("Translations"), ["Portuguese (Portugal): D"]);
    assert!(of("Contributors").is_empty() && of("Other").is_empty());
}

#[test]
fn every_drawing_opens() {
    for what in [Picture::Name, Picture::Mara] {
        for dark in [false, true] {
            assert!(clareza_core::session::decode_image(what.png(dark)).is_some());
        }
    }
}
