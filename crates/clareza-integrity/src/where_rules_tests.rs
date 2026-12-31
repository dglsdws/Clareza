use super::*;

fn model() -> IfcModel {
    let src = "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION(('x'),'2;1');\nFILE_NAME('a.ifc','2026-01-01T10:00:00',('A'),('O'),'P','A','');\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\nENDSEC;\nEND-ISO-10303-21;\n";
    IfcModel::from_bytes(src.as_bytes().to_vec()).expect("empty model")
}

fn eval(model: &IfcModel, src: &str, self_val: EvalVal) -> EvalVal {
    let expr = parse_expr(src).expect("valid expression");
    let gap = Cell::new(false);
    EvalCtx {
        model,
        schema: model.schema(),
        self_val,
        locals: Vec::new(),
        memo: None,
        gap: &gap,
    }
    .eval(&expr)
}

/// No rule of the three schemas may depend on something the evaluator does
/// not know: it would be silently skipped.
/// Derived attributes that some WHERE rule reads. A test checks that no rule of
/// the three schemas uses a name not listed here.
const DERIVED: &[&str] = &[
    "Dim",
    "ClosedCurve",
    "Scl",
    "Scl2",
    "Scl3",
    "Ne",
    "EdgeStart",
    "EdgeEnd",
    "Dimensions",
    "Z",
    "NumberOfHeadings",
    "UpperIndexOnKnots",
    "UpperIndexOnControlPoints",
    "UUpper",
    "VUpper",
    "KnotUUpper",
    "KnotVUpper",
    "BasisSurface",
    "TrueNorth",
    // From an `IfcVector` returned by `IfcCrossProduct`.
    "Magnitude",
];

#[test]
fn every_schema_rule_can_be_evaluated() {
    fn walk(e: &Expr, vars: &mut Vec<String>, f: &mut impl FnMut(&Expr, &[String])) {
        f(e, vars);
        match e {
            Expr::List(items) | Expr::Call(_, items) => {
                items.iter().for_each(|i| walk(i, vars, f));
            }
            Expr::Interval { lo, mid, hi, .. } => {
                [lo, mid, hi].into_iter().for_each(|i| walk(i, vars, f));
            }
            Expr::Unary(_, a) | Expr::GroupQual(a, _) | Expr::Member(a, _) => {
                walk(a, vars, f);
            }
            Expr::Binary(_, a, b) | Expr::Index(a, b) => {
                walk(a, vars, f);
                walk(b, vars, f);
            }
            Expr::Query { var, source, pred } => {
                walk(source, vars, f);
                vars.push(var.clone());
                walk(pred, vars, f);
                vars.pop();
            }
            _ => {}
        }
    }

    let same = |a: &str, b: &str| a.eq_ignore_ascii_case(b);
    let mut missing = Vec::new();
    for name in ["IFC2X3", "IFC4", "IFC4X3_ADD2"] {
        let src = format!(
            "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION((''),'2;1');\nFILE_NAME('','',(''),(''),'','','');\nFILE_SCHEMA(('{name}'));\nENDSEC;\nDATA;\nENDSEC;\nEND-ISO-10303-21;\n"
        );
        let model = IfcModel::from_bytes(src.into_bytes()).expect("empty model");
        let schema = model.schema();
        assert_eq!(schema.name, name);
        let is_member = |n: &str| {
            schema.entities.iter().any(|e| {
                e.attributes.iter().any(|a| same(a.name, n))
                    || e.inverses.iter().any(|i| same(i.name, n))
            }) || DERIVED.iter().any(|d| same(d, n))
        };
        let is_literal = |n: &str| {
            schema.types.iter().any(|t| match &t.kind {
                TypeKind::Enumeration(items) => items.iter().any(|i| same(i, n)),
                _ => false,
            })
        };
        let is_type = |n: &str| schema.type_idx(n).is_some();

        let rules = (schema.entities.iter().map(|e| (e.name, e.where_rules)))
            .chain(schema.types.iter().map(|t| (t.name, t.where_rules)));
        let mut count = 0;
        for (owner, wr) in rules.flat_map(|(o, rs)| rs.iter().map(move |r| (o, r))) {
            count += 1;
            let mut miss = |what: &str| {
                missing.push(format!("{name} {owner}.{}: {what}", wr.name));
            };
            let Some(expr) = parse_expr(wr.expression) else {
                miss("não foi lida");
                continue;
            };
            walk(&expr, &mut Vec::new(), &mut |e, vars| match e {
                Expr::Call(f, _) => {
                    // Empty entities that only complete a `||` are not
                    // evaluated.
                    if same(f, "IfcRepresentationItem") || same(f, "IfcGeometricRepresentationItem")
                    {
                        return;
                    }
                    let gap = Cell::new(false);
                    EvalCtx {
                        model: &model,
                        schema,
                        self_val: EvalVal::Null,
                        locals: Vec::new(),
                        memo: None,
                        gap: &gap,
                    }
                    .eval_call(f, &[]);
                    if gap.get() {
                        miss(&format!("função {f}"));
                    }
                }
                Expr::Ident(n)
                    if !vars.iter().any(|v| same(v, n))
                        && !is_member(n)
                        && !is_literal(n)
                        && !is_type(n) =>
                {
                    miss(&format!("nome {n}"));
                }
                Expr::Member(_, n) if !is_member(n) && !is_literal(n) => {
                    miss(&format!("atributo {n}"));
                }
                _ => {}
            });
        }
        assert!(count > 300, "{name}: only {count} rules");
    }
    assert!(missing.is_empty(), "{missing:#?}");
}

#[test]
fn typeof_sobe_a_cadeia_de_tipos_definidos() {
    let m = model();
    let v = EvalVal::Typed(
        "IFCPOSITIVELENGTHMEASURE".into(),
        Box::new(EvalVal::Real(2.0)),
    );
    assert!(matches!(
        eval(&m, "'IFC4.IFCLENGTHMEASURE' IN TYPEOF(SELF)", v.clone()),
        EvalVal::Bool(true)
    ));
    assert!(matches!(
        eval(
            &m,
            "'IFC4.IFCPOSITIVELENGTHMEASURE' IN TYPEOF(SELF)",
            v.clone()
        ),
        EvalVal::Bool(true)
    ));
    assert!(matches!(
        eval(&m, "'IFC4.IFCAREAMEASURE' IN TYPEOF(SELF)", v),
        EvalVal::Bool(false)
    ));
}

/// Large list traversed with `lista[1]` inside: it has to be linear.
#[test]
fn query_does_not_reread_the_list_for_each_item() {
    let m = model();
    let mut items = vec![EvalVal::Str("0FF00".into()); 60_000];
    let rule = "SIZEOF(QUERY(t <* SELF | (t = SELF[1]) AND (SIZEOF(SELF) > 1))) = SIZEOF(SELF)";
    let start = std::time::Instant::now();
    assert!(matches!(
        eval(&m, rule, EvalVal::List(items.clone())),
        EvalVal::Bool(true)
    ));
    items[59_999] = EvalVal::Str("0FF01".into());
    assert!(matches!(
        eval(&m, rule, EvalVal::List(items)),
        EvalVal::Bool(false)
    ));
    assert!(start.elapsed().as_secs() < 20, "{:?}", start.elapsed());
}

/// What depends on the item, of the inner or the outer `QUERY`, is
/// recomputed.
#[test]
fn a_query_inside_a_query_uses_the_right_item() {
    let m = model();
    let l = |v: &[i64]| EvalVal::List(v.iter().map(|i| EvalVal::Int(*i)).collect());
    let v = EvalVal::List(vec![l(&[1, 1]), l(&[2, 2, 2]), l(&[3, 4])]);
    let rule = "SIZEOF(QUERY(a <* SELF | SIZEOF(QUERY(b <* a | b = a[1])) = SIZEOF(a)))";
    assert!(matches!(eval(&m, rule, v), EvalVal::Int(2)));
}

#[test]
fn sizeof_of_indeterminate_is_unknown() {
    let m = model();
    assert!(matches!(
        eval(&m, "SIZEOF(SELF)", EvalVal::Null),
        EvalVal::Unknown
    ));
    assert!(matches!(
        eval(&m, "SIZEOF(SELF) = 0", EvalVal::Null),
        EvalVal::Unknown
    ));
}

#[test]
fn integer_arithmetic_stays_integer() {
    let m = model();
    assert!(matches!(eval(&m, "2 + 3", EvalVal::Null), EvalVal::Int(5)));
    assert!(matches!(eval(&m, "2 * 3", EvalVal::Null), EvalVal::Int(6)));
    assert!(matches!(eval(&m, "2 - 3", EvalVal::Null), EvalVal::Int(-1)));
    assert!(matches!(
        eval(&m, "2 + 3.5", EvalVal::Null),
        EvalVal::Real(_)
    ));
    assert!(matches!(eval(&m, "7 / 2", EvalVal::Null), EvalVal::Real(_)));
}

#[test]
fn in_with_indeterminate_is_unknown() {
    let m = model();
    assert!(matches!(
        eval(&m, "SELF IN [1, 2]", EvalVal::Null),
        EvalVal::Unknown
    ));
    assert!(matches!(
        eval(&m, "3 IN [1, 2]", EvalVal::Null),
        EvalVal::Bool(false)
    ));
    assert!(matches!(
        eval(&m, "2 IN [1, 2]", EvalVal::Null),
        EvalVal::Bool(true)
    ));
    assert!(matches!(
        eval(&m, "3 IN [1, SELF]", EvalVal::Null),
        EvalVal::Unknown
    ));
}
