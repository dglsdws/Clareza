use super::*;

#[test]
fn the_address_follows_the_language() {
    let of = |language| Page::Ids.address_in(SITE, language);
    let english = "https://dglsdws.github.io/clareza-docs/check/ids";
    assert_eq!(of(Some("en")), english);
    assert_eq!(of(None), english);
    assert_eq!(
        of(Some("pt-BR")),
        "https://dglsdws.github.io/clareza-docs/pt-BR/check/ids"
    );
}
