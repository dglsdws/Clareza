#[test]
fn revision_is_found_without_a_pattern() {
    let same = |a: &str, b: &str| without_revision(a) == without_revision(b);
    assert!(same("ARQ-Torre_R01", "ARQ-Torre_R02"));
    assert!(same("ARQ Torre rev 1", "ARQ-Torre-REV02"));
    assert!(same("est.v3", "EST"));
    assert!(same("HID-Rev.A", "HID-Rev.B"));
    assert!(!same("Bloco 01", "Bloco 02"));
    assert!(!same("ARQ_R01", "EST_R01"));
    assert_eq!(without_revision("R01"), "r01");
}

#[test]
fn kinship_between_file_names() {
    let kin = |a, b| kinship(a, b, &[]);
    assert_eq!(kin("ARQ_R02.ifc", "ARQ_R01.ifc"), Some(Kin::Newer));
    assert_eq!(kin("ARQ_R01.ifc", "arq-r10.ifczip"), Some(Kin::Older));
    assert_eq!(kin("HID-Rev.B.ifc", "HID-Rev.A.ifc"), Some(Kin::Newer));
    assert_eq!(kin("ARQ_R01.ifc", "ARQ.ifc"), Some(Kin::Unordered));
    assert_eq!(kin("ARQ_RB.ifc", "ARQ_R01.ifc"), None);
    assert_eq!(kin("ARQ_R B.ifc", "ARQ_R01.ifc"), Some(Kin::Unordered));
    // The same file, the same revision or another document.
    assert_eq!(kin("ARQ_R01.ifc", "ARQ_R01.ifczip"), None);
    assert_eq!(kin("ARQ_R1.ifc", "ARQ_R01.ifc"), None);
    assert_eq!(kin("EST_R02.ifc", "ARQ_R01.ifc"), None);
    assert_eq!(kin("Bloco 02.ifc", "Bloco 01.ifc"), None);

    // Only the pattern says that the last number is the revision.
    let p = [Pattern::parse("@@@-##-<##>").unwrap()];
    assert_eq!(kinship("ARQ-01-03", "ARQ-01-02", &p), Some(Kin::Newer));
    assert_eq!(kinship("ARQ-02-03", "ARQ-01-02", &p), None);
    assert_eq!(kinship("ARQ-01-03", "ARQ-01-02", &[]), None);

    let folder = ["ARQ_R03.ifc", "ARQ_R10.ifc", "EST_R20.ifc", "ARQ_R01.ifc"];
    assert_eq!(newest("ARQ_R02.ifc", folder, &[]), Some("ARQ_R10.ifc"));
    assert_eq!(newest("ARQ_R10.ifc", folder, &[]), None);
}

use super::*;

fn p(s: &str) -> Pattern {
    Pattern::parse(s).unwrap()
}

#[test]
fn a_pattern_accepts_only_its_names() {
    let file = p("*-[ARQ|EST|HID]-###_R<##>");
    let rev = |n: &str| file.check(n).unwrap().revision.unwrap();
    assert_eq!(rev("PRJ-01-ARQ-001_R02").text, "02");
    assert_eq!(rev("PRJ-01-ARQ-001_R02").document, "PRJ-01-ARQ-001_R");
    assert_eq!(
        p("*-<*>").check("A-B-C").unwrap().revision.unwrap().text,
        "C"
    );
    assert_eq!(file.example(), "Text-ARQ-001_R01");
    assert!(file.is_match(&file.example()));
    assert!(p("@+ #+").is_match("Térreo 12"));
    assert!(!p("@@").is_match("A1"));
    assert!(p("[P|PA]#").is_match("PA1"));
    assert!(p(r"\#1+").is_match("#1+"));
    assert!(!p("PAR").is_match("PAR 1") && !p("PAR").is_match(""));
    // Many wildcards must not cause a hang.
    assert!(!p("*a*a*a*a*a*a*a*b").is_match(&"a".repeat(400)));
}

#[test]
fn tells_where_it_fails() {
    let file = p("*-[ARQ|EST]-###_R<##>");
    let why = |n: &str| file.check(n).unwrap_err();
    assert_eq!(
        why("PRJ-ELE-001_R01"),
        "in \"ELE-001_R01\", ARQ or EST was expected"
    );
    assert_eq!(why("PRJ-ARQ-01_R01"), "in \"_R01\", one digit was expected");
    assert_eq!(why("PRJ-ARQ-001"), "it ends too soon: \"_\" is missing");
    assert_eq!(
        why("PRJ-ARQ-001_R01 final"),
        "\" final\" is left over at the end"
    );
    assert_eq!(
        p("[P|PJ]-##").check("M_Folha").unwrap_err(),
        "at the beginning, P or PJ was expected"
    );
    assert_eq!(why("PRJ"), "in \"PRJ\", \"-\" is missing");
    assert_eq!(
        p("@+-#").check("ABC1").unwrap_err(),
        "in \"1\", \"-\" was expected"
    );
    assert_eq!(
        why("PRJ-arq-001_R01"),
        "in \"arq-001_R01\", ARQ or EST (case matters) was expected"
    );
}

/// In a thread with little room, as those that check the names.
#[test]
fn an_endless_pattern_is_refused() {
    let run = || {
        let longest = "a".repeat(MAX_SYMBOLS);
        assert!(p(&longest).check(&longest).is_ok());
        assert!(Pattern::parse(&"a".repeat(20_000)).is_err());
        assert!(p("*").check(&"a".repeat(MAX_NAME)).is_ok());
        assert!(p("*").check(&"a".repeat(MAX_NAME + 1)).is_err());
    };
    let small = std::thread::Builder::new().stack_size(1 << 20);
    small.spawn(run).unwrap().join().unwrap();
}

#[test]
fn rejects_broken_patterns() {
    for bad in ["", "[A", "A]", "[A|]", "<##", "##>", "<>", "<#><#>", "\\"] {
        assert!(Pattern::parse(bad).is_err(), "{bad}");
    }
}

#[test]
fn revisions_and_names() {
    let r = |s: &str| Revision {
        text: s.into(),
        document: String::new(),
    };
    assert_eq!(r("02").compare(&r("10")), Some(Ordering::Less));
    assert_eq!(r("Z").compare(&r("AA")), Some(Ordering::Less));
    assert_eq!(r("P01").compare(&r("C01")), None);

    let from = Pattern::from_name;
    assert_eq!(from("PRJ-ARQ-001_R02"), "PRJ-ARQ-###_R<##>");
    assert_eq!(from("Prédio Rev 3"), "Prédio Rev #");
    assert_eq!(from("Bloco B-Rev03"), "Bloco B-Rev<##>");
    assert_eq!(from("SETOR12"), "SETOR##");
    for name in ["a+[b]*1+2", "#<x>\\@?", "PRJ_R1"] {
        assert!(p(&from(name)).is_match(name), "{name}");
    }
    assert_eq!(stem("a.b.IFC"), "a.b");
    assert_eq!(stem("ação.ifc"), "ação");
}
