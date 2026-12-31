//! A deliberately oversized model: no reply exceeds the size, and everything
//! that did not fit can be requested next.

use std::collections::HashSet;
use std::fmt::Write;

use clareza_bcf::{Comment, Component, Viewpoint};
use clareza_clash::{ClashKey, ClashKind, ClashRecord, ClashStatus, ClashTest};
use clareza_diff::{Diff, PropDiff, PropKind};

use super::*;
use crate::camera::OrbitCamera;
use crate::colorize::{ColorMode, ColorScheme, LegendEntry};
use crate::issues::Issue;
use crate::rules::{Results, Rule, RuleGroup, Severity};
use crate::scene::LoadedModel;
use crate::section::SectionState;
use crate::table::{Column, Op};
use crate::verify::{self, Sources, Verification};

const WALLS: usize = 3000;
const SPACES: usize = 1200;
/// In each of the three sets of the first wall.
const PROPS: usize = 1500;
const MANY: usize = 900;
const HARD: ClashKind = ClashKind::Hard {
    tolerance_m: 0.01,
    vertical_m: None,
};

/// 22 characters that are valid for a GlobalId.
fn guid(n: usize) -> String {
    format!("0{n:021}")
}

fn long(what: &str, n: usize) -> String {
    format!("{what} {n} - {}", "nome comprido ".repeat(8))
}

fn ifc() -> String {
    let mut s = String::from(
        "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION((''),'2;1');\n\
         FILE_NAME('','',(''),(''),'','','');\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n\
         #5=IFCSIUNIT(*,.LENGTHUNIT.,$,.METRE.);\n#6=IFCUNITASSIGNMENT((#5));\n",
    );
    let list = |ids: std::ops::Range<usize>| {
        let all: Vec<String> = ids.map(|i| format!("#{i}")).collect();
        all.join(",")
    };
    let (walls, spaces) = (10_000..10_000 + WALLS, 20_000..20_000 + SPACES);
    let g = guid;
    let _ = write!(
        s,
        "#1=IFCPROJECT('{}',$,'P',$,$,$,$,$,#6);\n\
         #2=IFCBUILDING('{}',$,'B',$,$,$,$,$,.ELEMENT.,$,$,$);\n\
         #3=IFCBUILDINGSTOREY('{}',$,'T',$,$,$,$,$,.ELEMENT.,0.);\n\
         #11=IFCRELAGGREGATES('{}',$,$,$,#1,(#2));\n\
         #12=IFCRELAGGREGATES('{}',$,$,$,#2,(#3));\n\
         #13=IFCRELAGGREGATES('{}',$,$,$,#3,({}));\n\
         #14=IFCRELCONTAINEDINSPATIALSTRUCTURE('{}',$,$,$,({}),#3);\n",
        g(1),
        g(2),
        g(3),
        g(11),
        g(12),
        g(13),
        list(spaces.clone()),
        g(14),
        list(walls.clone()),
    );
    for i in walls {
        let name = long("Parede", i);
        let _ = writeln!(s, "#{i}=IFCWALL('{}',$,'{name}',$,$,$,$,$,$);", g(i));
    }
    for i in spaces {
        let name = long("Sala", i);
        let _ = writeln!(
            s,
            "#{i}=IFCSPACE('{}',$,'{name}',$,$,$,$,$,.ELEMENT.,$,$);",
            g(i)
        );
    }
    for set in 0..3 {
        let first = 30_000 + set * 5000;
        for p in 0..PROPS {
            let _ = writeln!(
                s,
                "#{}=IFCPROPERTYSINGLEVALUE('P{set}_{p}',$,IFCLABEL('valor {p}'),$);",
                first + p
            );
        }
        let (a, b) = (100 + set, 110 + set);
        let props = list(first..first + PROPS);
        let _ = write!(
            s,
            "#{a}=IFCPROPERTYSET('{}',$,'Pset_{set}',$,({props}));\n\
             #{b}=IFCRELDEFINESBYPROPERTIES('{}',$,$,$,(#10000),#{a});\n",
            g(a),
            g(b),
        );
    }
    s + "ENDSEC;\nEND-ISO-10303-21;\n"
}

struct Big {
    scene: Scene,
    view: ViewState,
    results: Verification,
    tests: Vec<ClashTest>,
    clashes: Vec<ClashRecord>,
    groups: Vec<RuleGroup>,
    rules: Results,
    issues: Vec<Issue>,
    diff: Diff,
    scheme: ColorScheme,
}

fn big_scene(name: &str) -> Scene {
    let path = std::env::temp_dir().join(format!("clareza-{name}-{}.ifc", std::process::id()));
    std::fs::write(&path, ifc()).unwrap();
    let mut scene = Scene::default();
    scene.add(LoadedModel::load(path.clone()).unwrap());
    let _ = std::fs::remove_file(path);
    scene
}

impl Big {
    fn new(name: &str) -> Self {
        let scene = big_scene(name);

        let failing = |n| Rule {
            name: long("Regra", n),
            require: Filter {
                conditions: vec![Condition {
                    column: Column::Class,
                    op: Op::Equals,
                    value: "IfcDoor".into(),
                }],
                any: false,
            },
            ..Default::default()
        };
        let groups = vec![RuleGroup {
            name: "Grupo".into(),
            enabled: true,
            rules: (0..300).map(failing).collect(),
        }];
        let mut rules = Results::default();
        let one = crate::rules::evaluate(&groups[0].rules[0], &scene);
        // One rule with too many problems and too many rules, but not both at
        // once: that would be over a million problems.
        let mut few = one.clone();
        few.failed.truncate(5);
        let first = &groups[0].rules[0].name;
        rules.update(&groups, |r| {
            if r.name == *first { &one } else { &few }.clone()
        });
        let mut results = verify::collect(&Sources {
            scene: &scene,
            missing: &[],
            integrity: None,
            orphans: true,
            where_rules: true,
            ids: Vec::new(),
            groups: &groups,
            rules: &rules,
            tests: &[],
            clashes: None,
            added: &[],
            added_ran: false,
            revision: None,
        });
        // A single problem with all the elements.
        let checks = results.checks.iter_mut();
        let item = (checks.flat_map(|c| &mut c.items).next()).expect("failing rule");
        item.elements = (0..WALLS).collect();

        let clash = |n: usize| {
            let (a, b) = (guid(10_000 + n), guid(10_001 + n));
            ClashRecord {
                id: n as u32,
                key: ClashKey {
                    test_id: "t".into(),
                    first_model: String::new(),
                    first_guid: a.clone(),
                    second_model: String::new(),
                    second_guid: b.clone(),
                },
                test_id: "t".into(),
                test_name: "Teste".into(),
                kind: HARD,
                elem_a: None,
                elem_b: None,
                model_a: "a.ifc".into(),
                model_b: "a.ifc".into(),
                guid_a: a,
                guid_b: b,
                label_a: long("Parede", n),
                label_b: long("Parede", n + 1),
                class_a: "IfcWall".into(),
                class_b: "IfcWall".into(),
                storey: format!("Nível {}", n % 40),
                point: [0.0; 3],
                origin: None,
                distance_m: 0.0,
                penetration_m: 0.1,
                overlap_m: [0.1; 3],
                status: ClashStatus::New,
                note: String::new(),
                first_seen_round: 1,
                last_seen_round: 1,
            }
        };
        let change = |n: usize| clareza_diff::Change {
            old: Some(1),
            new: Some(1),
            guid: guid(10_000 + n),
            class: "IfcWall".into(),
            name: long("Parede", n),
            container: "T".into(),
            motion: None,
            reshape: None,
            props: (0..if n == 0 { MANY } else { 1 })
                .map(|p| PropDiff {
                    kind: PropKind::Property,
                    set: "Pset".into(),
                    name: long("Prop", p),
                    old: Some("a".into()),
                    new: Some("b".into()),
                })
                .collect(),
        };
        let mut issue = Issue::default();
        issue.topic.guid = "i".into();
        issue.topic.comments = (0..MANY)
            .map(|n| Comment {
                text: long("Comentário", n),
                ..Default::default()
            })
            .collect();
        let mut vp = Viewpoint::default();
        vp.components.selection = (0..MANY)
            .map(|n| Component {
                ifc_guid: guid(n),
                originating_system: None,
                authoring_tool_id: None,
            })
            .collect();
        issue.topic.viewpoints = vec![vp];
        let test = ClashTest {
            id: "t".into(),
            name: long("Teste", 0),
            enabled: true,
            set_a: Default::default(),
            set_b: Default::default(),
            kind: HARD,
            exclusions: Vec::new(),
        };
        let color = |n| LegendEntry {
            label: long("Cor", n),
            color: [1, 2, 3, 255],
            elements: Vec::new(),
        };
        Self {
            view: ViewState {
                selected: (0..WALLS).collect(),
                ..Default::default()
            },
            scene,
            results,
            tests: vec![test; MANY],
            clashes: (0..WALLS).map(clash).collect(),
            groups,
            rules,
            issues: vec![issue; MANY],
            diff: Diff {
                changes: (0..WALLS).map(change).collect(),
                ..Default::default()
            },
            scheme: ColorScheme {
                legend: (0..MANY).map(color).collect(),
                ..Default::default()
            },
        }
    }

    fn ask(&self, q: &Query) -> Value {
        let (data, size) = self.answer(q);
        // Slack for what goes around the list (the summary).
        assert!(size < Page::BYTES * 5 / 4, "{q:?}: {size} bytes");
        data
    }

    /// The response and its size, without checking the cap.
    fn answer(&self, q: &Query) -> (Value, usize) {
        let named = |what: &str| -> Vec<Named> {
            (0..MANY)
                .map(|n| Named {
                    id: guid(n),
                    name: long(what, n),
                    elements: None,
                })
                .collect()
        };
        let reply = q
            .answer(&Facts {
                session: Default::default(),
                ids: Vec::new(),
                scene: &self.scene,
                view: &self.view,
                camera: &OrbitCamera::default(),
                section: &SectionState::default(),
                colors: &ColorMode::ByClass,
                scheme: &self.scheme,
                results: Some(&self.results),
                tests: &self.tests,
                clashes: &self.clashes,
                clashes_stale: false,
                groups: &self.groups,
                rules: &self.rules,
                issues: &self.issues,
                revision: Some(Revision {
                    old: "a.ifc".into(),
                    new: "b.ifc".into(),
                    models: [1, 2],
                    diff: &self.diff,
                    kinds: vec![vec!["informação"]; WALLS],
                    tolerance_mm: 1.0,
                    ignored: &Default::default(),
                }),
                views: named("Vista"),
                sets: named("Conjunto"),
            })
            .unwrap_or_else(|e| panic!("{q:?}: {e}"));
        let size = reply.text.len() + reply.data.to_string().len();
        (reply.data, size)
    }

    /// Follows `next_offset` to the end. `list` finds the list in the response.
    fn walk(&self, list: &str, q: impl Fn(Page) -> Query) -> Vec<Value> {
        let mut out = Vec::new();
        loop {
            let data = self.ask(&q(Page {
                offset: out.len(),
                limit: Page::MAX,
                whole: false,
            }));
            let l = data.pointer(list).unwrap();
            let items = l["items"].as_array().unwrap();
            assert!(
                !items.is_empty(),
                "stopped at {} of {}",
                out.len(),
                l["total"]
            );
            out.extend(items.iter().cloned());
            if l["next_offset"].is_null() {
                assert_eq!(l["total"], out.len());
                return out;
            }
            assert_eq!(l["next_offset"], out.len());
        }
    }
}

/// They are gathered in parts, and by several processors.
#[test]
fn the_problems_of_a_rule_come_whole_and_in_order() {
    let scene = big_scene("parts");
    let rule = |name: &str| Rule {
        name: name.into(),
        require: Filter {
            conditions: vec![Condition {
                column: Column::Name,
                op: Op::Equals,
                value: "x".into(),
            }],
            any: false,
        },
        ..Default::default()
    };
    let mut few = rule("few");
    few.filter = few.require.clone();
    let mut group = RuleGroup::new("g");
    group.rules = vec![rule("many"), few];
    let groups = [group];
    let all = WALLS + SPACES;
    let mut rules = Results::default();
    rules.update(&groups, |r| crate::rules::Report {
        failed: if r.name == "many" { 0..2000 } else { 5..8 }.collect(),
        no_data: if r.name == "many" { 2000..all } else { 8..9 }.collect(),
        ..Default::default()
    });
    let found = verify::collect(&Sources {
        scene: &scene,
        missing: &[],
        integrity: None,
        orphans: true,
        where_rules: true,
        ids: Vec::new(),
        groups: &groups,
        rules: &rules,
        tests: &[],
        clashes: None,
        added: &[],
        added_ran: false,
        revision: None,
    });
    let of = |name: &str| -> Vec<(usize, bool)> {
        let c = found.checks.iter().find(|c| c.name == name).unwrap();
        let one = |i: &verify::Item| (i.elements[0], i.severity == Severity::Error);
        c.items.iter().map(one).collect()
    };
    let expected: Vec<_> = (0..all).map(|i| (i, i < 2000)).collect();
    assert_eq!(of("many"), expected);
    assert_eq!(of("few"), [(5, true), (6, true), (7, true), (8, false)]);
}

fn distinct(items: &[Value], key: &str) -> usize {
    let all: HashSet<String> = items.iter().map(|v| v[key].to_string()).collect();
    all.len()
}

#[test]
fn big_answers_are_split_and_nothing_is_lost() {
    let big = Big::new("listas");
    let everything = big.scene.index.records.len();
    assert!(everything >= WALLS);

    // Simple lists.
    let found = big.walk("", |page| Query::Find {
        search: Search::default(),
        selected: false,
        show: Vec::new(),
        page,
    });
    assert_eq!(distinct(&found, "guid"), everything);
    let selected = big.walk("", |page| Query::Find {
        search: Search::default(),
        selected: true,
        show: Vec::new(),
        page,
    });
    assert_eq!(distinct(&selected, "guid"), WALLS);
    let names = big.walk("", |page| Query::Values {
        column: Column::Name,
        search: Search::default(),
        page,
    });
    assert_eq!(names.len(), everything);
    let fields = big.walk("", |page| Query::Fields {
        text: String::new(),
        page,
    });
    assert_eq!(distinct(&fields, "property"), 3 * PROPS);
    assert_eq!(
        big.walk("", |page| Query::Rules {
            group: None,
            rule: None,
            page,
        })
        .len(),
        300
    );
    assert_eq!(big.walk("", Query::ClashTests).len(), MANY);
    assert_eq!(big.walk("", Query::Issues).len(), MANY);
    assert_eq!(big.walk("", Query::Saved).len(), 2 * MANY);
    assert_eq!(big.walk("", Query::Legend).len(), MANY);
    assert!(big.walk("", |p| Query::Results(None, p)).len() >= 300);
    big.ask(&Query::State);

    // The structure counts the spaces, and lists them when asked.
    let tree = |inside: Option<&str>| {
        let inside = inside.map(String::from);
        big.walk("", |page| Query::Structure {
            model: None,
            inside: inside.clone(),
            spaces: false,
            page,
        })
    };
    let short = tree(None);
    assert_eq!(short.len(), 3);
    assert_eq!(short[2]["spaces"], SPACES);
    assert_eq!(tree(Some("#3")).len(), SPACES + 1);

    // A problem with too many elements.
    let problems = |item| {
        big.walk("", |page| Query::Problems {
            section: Section::Rules,
            check: None,
            only_new: false,
            item,
            page: Page { limit: 200, ..page },
        })
    };
    let first = big.ask(&Query::Problems {
        section: Section::Rules,
        check: None,
        only_new: false,
        item: None,
        page: Page::default(),
    });
    let first = &first["items"][0];
    assert_eq!(first["elements"].as_array().unwrap().len(), Page::INNER);
    assert_eq!(first["elements_total"], WALLS);
    assert_eq!(problems(Some(0)).len(), WALLS);

    // Clashes: the summary adds up, and the filter finds the piece.
    let clashes = |storey: Option<&str>| {
        let storey = storey.map(String::from);
        let filter = ClashFilter {
            storey,
            ..Default::default()
        };
        big.walk("", |page| Query::Clashes(filter.clone(), page))
    };
    assert_eq!(distinct(&clashes(None), "id"), WALLS);
    assert_eq!(clashes(Some("Nível 7")).len(), WALLS / 40);
    let page = Page::default();
    let summary = &big.ask(&Query::Clashes(ClashFilter::default(), page))["summary"]["storey"];
    let summary = summary.as_array().unwrap();
    assert_eq!(summary.last().unwrap()["other_values"], 25);
    let counted: u64 = summary.iter().filter_map(|v| v["count"].as_u64()).sum();
    assert_eq!(counted, WALLS as u64);

    // Revisions and issues: the inner list can be paged through too.
    let revision = |change| {
        big.walk("", |page| Query::Revision {
            kind: None,
            change,
            page,
        })
    };
    let changes = revision(None);
    assert_eq!(changes.len(), WALLS);
    assert_eq!(changes[0]["information_total"], MANY);
    assert_eq!(distinct(&revision(Some(0)), "name"), MANY);
    let issue = |list, view| {
        big.walk(list, |page| Query::Issue {
            guid: "i".into(),
            view,
            page,
        })
    };
    assert_eq!(distinct(&issue("/comments", None), "text"), MANY);
    assert_eq!(distinct(&issue("", Some(0)), "guid"), MANY);
}

#[test]
fn an_element_with_too_many_properties_is_read_to_the_end() {
    let big = Big::new("propriedades");
    let wall = ElementRef {
        element: guid(10_000),
        model: None,
    };
    let ask = |refs: Vec<ElementRef>, show: &[&str], skip| {
        big.ask(&Query::Elements {
            refs,
            show: show.iter().map(|s| s.to_string()).collect(),
            skip,
            page: Page::default(),
        })
    };
    let (mut skip, mut seen) = (0, HashSet::new());
    loop {
        let data = ask(vec![wall.clone()], &[], skip as usize);
        let e = &data["items"][0];
        for set in e["property_sets"].as_array().unwrap() {
            for p in set["properties"].as_array().unwrap() {
                let new = seen.insert(format!("{}.{}", set["name"], p["name"]));
                assert!(new, "repetida: {p}");
            }
        }
        match e["next_property"].as_u64() {
            Some(n) => {
                assert!(n > skip);
                assert_eq!(e["properties_total"], 3 * PROPS);
                skip = n;
            }
            None => break,
        }
    }
    assert_eq!(seen.len(), 3 * PROPS);

    // Only the requested ones, and what doesn't exist is reported.
    let other = ElementRef {
        element: guid(10_001),
        model: None,
    };
    let data = ask(vec![wall, other], &["p2_1499", "Pset_0.P0_3", "Cor"], 0);
    let (a, b) = (&data["items"][0], &data["items"][1]);
    assert_eq!(a["properties"].as_array().unwrap().len(), 2);
    assert_eq!(a["properties"][0]["value"], "valor 3");
    assert_eq!(a["absent"], json!(["Cor"]));
    assert_eq!(b["absent"].as_array().unwrap().len(), 3);
}

#[test]
fn a_script_gets_everything_at_once() {
    let big = Big::new("script");
    let ask = |q: Query| big.answer(&q).0;
    let page = Page::WHOLE;
    let everything = big.scene.index.records.len();
    let found = ask(Query::Find {
        search: Search::default(),
        selected: false,
        show: Vec::new(),
        page,
    });
    assert_eq!(found["items"].as_array().unwrap().len(), everything);
    assert!(found["next_offset"].is_null());

    let one = ask(Query::Elements {
        refs: vec![ElementRef {
            element: guid(10_000),
            model: None,
        }],
        show: Vec::new(),
        skip: 0,
        page,
    });
    let sets = one["items"][0]["property_sets"].as_array().unwrap();
    let props: usize = (sets.iter())
        .map(|s| s["properties"].as_array().unwrap().len())
        .sum();
    assert_eq!(props, 3 * PROPS);
    assert!(one["items"][0]["next_property"].is_null());

    // The inner lists also come back whole.
    let problems = ask(Query::Problems {
        section: Section::Rules,
        check: None,
        only_new: false,
        item: None,
        page,
    });
    let first = &problems["items"][0];
    assert_eq!(first["elements"].as_array().unwrap().len(), WALLS);
}
