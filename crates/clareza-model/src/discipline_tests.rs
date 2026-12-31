use super::*;

#[test]
fn names_are_the_same_in_files_and_any_language() {
    for d in Discipline::ALL {
        assert_eq!(serde_json::to_value(d).unwrap(), d.key());
        assert_eq!(Discipline::named(d.key()), Some(d));
        clareza_i18n::with("pt-BR", clareza_i18n::Decimal::Auto, || {
            assert_eq!(Discipline::named(d.label()), Some(d));
        });
    }
    assert_eq!(
        Discipline::named(" electrical "),
        Some(Discipline::Electrical)
    );
    assert_eq!(Discipline::named("x"), None);
}

#[test]
fn discipline_is_guessed_from_the_file_name() {
    let g = |n: &str| Discipline::guess(Path::new(n));
    assert_eq!(
        g("Snowdon Towers Sample Architectural.ifc"),
        Discipline::Architecture
    );
    assert_eq!(
        g("Snowdon Towers Sample Structural.ifc"),
        Discipline::Structure
    );
    assert_eq!(
        g("Snowdon Towers Sample Plumbing.ifc"),
        Discipline::Plumbing
    );
    assert_eq!(g("PRJ-ARQ-EXE-001.ifc"), Discipline::Architecture);
    assert_eq!(g("PRJ_EST_R02.ifc"), Discipline::Structure);
    assert_eq!(g("Projeto Elétrico.ifc"), Discipline::Electrical);
    assert_eq!(g("Ar condicionado.ifc"), Discipline::Mechanical);
    assert_eq!(g("Arquitetura.ifc"), Discipline::Architecture);
    assert_eq!(g("modelo.ifc"), Discipline::Other);
}
