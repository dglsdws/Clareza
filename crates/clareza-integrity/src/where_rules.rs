//! Evaluator of the `WHERE` rules of the EXPRESS schema (entities and defined
//! types).
//!
//! Compiles each `WhereRule` expression only once per class/type and evaluates
//! the instances in parallel with EXPRESS three-valued logic (ISO 10303-11): a
//! rule only fails when it results strictly in `FALSE` (`TRUE` and `UNKNOWN`
//! produce no false positives).

use clareza_i18n::t;
mod functions;

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashSet};

use clareza_model::{Entity, EntityId, IfcModel, Value};
use clareza_schema::{AttrType, EntityIdx, Schema, TypeIdx, TypeKind};
use rayon::prelude::*;

use crate::{Category, Finding, Severity};

#[derive(Debug, Default)]
pub struct WhereStats {
    /// With an answer: satisfied or violated.
    pub evaluated: usize,
    /// The standard says not to conclude (empty optional field, for example).
    /// Does not fail.
    pub undetermined: usize,
    /// The program could not compute it, with the number of occurrences per
    /// rule.
    pub unchecked: BTreeMap<RuleId, usize>,
}

/// Class or type that owns the rule, and the rule name.
type RuleId = (&'static str, &'static str);

/// Count for one instance, before adding everything up.
#[derive(Default)]
struct Tally {
    evaluated: usize,
    undetermined: usize,
    unchecked: Vec<RuleId>,
}

/// Result of a rule on an instance.
enum Outcome {
    Passed,
    Violated,
    Undetermined,
    Unchecked,
}

struct CompiledRule {
    owner: &'static str,
    name: &'static str,
    expr: Option<Expr>,
}

impl CompiledRule {
    /// Evaluates the rule and counts the result. `true` if it was violated.
    fn violated(
        &self,
        model: &IfcModel,
        schema: &'static Schema,
        self_val: EvalVal,
        tally: &mut Tally,
    ) -> bool {
        match self.run(model, schema, self_val) {
            Outcome::Passed => tally.evaluated += 1,
            Outcome::Violated => {
                tally.evaluated += 1;
                return true;
            }
            Outcome::Undetermined => tally.undetermined += 1,
            Outcome::Unchecked => tally.unchecked.push((self.owner, self.name)),
        }
        false
    }

    fn run(&self, model: &IfcModel, schema: &'static Schema, self_val: EvalVal) -> Outcome {
        let Some(expr) = &self.expr else {
            return Outcome::Unchecked;
        };
        let gap = Cell::new(false);
        let ctx = EvalCtx {
            model,
            schema,
            self_val,
            locals: Vec::new(),
            memo: None,
            gap: &gap,
        };
        match ctx.eval(expr) {
            EvalVal::Bool(true) => Outcome::Passed,
            EvalVal::Bool(false) => Outcome::Violated,
            _ if gap.get() => Outcome::Unchecked,
            _ => Outcome::Undetermined,
        }
    }
}

pub fn check(model: &IfcModel, out: &mut Vec<Finding>) -> WhereStats {
    let schema = model.schema();

    // Compiles the rules of each schema class only once (own + inherited).
    let mut entity_rules: Vec<Vec<CompiledRule>> =
        (0..schema.entities.len()).map(|_| Vec::new()).collect();
    for idx in 0..schema.entities.len() as EntityIdx {
        let mut chain = Vec::new();
        let mut cur = Some(idx);
        while let Some(c) = cur {
            chain.push(c);
            cur = schema.entity(c).supertype;
        }
        chain.reverse();
        let mut rules = Vec::new();
        for c in chain {
            let def = schema.entity(c);
            for wr in def.where_rules {
                rules.push(CompiledRule {
                    owner: def.name,
                    name: wr.name,
                    expr: parse_expr(wr.expression),
                });
            }
        }
        entity_rules[idx as usize] = rules;
    }

    // Compiles WHERE rules of defined types (e.g. IfcPositiveLengthMeasure >
    // 0).
    let mut type_rules: Vec<Vec<CompiledRule>> =
        (0..schema.types.len()).map(|_| Vec::new()).collect();
    for idx in 0..schema.types.len() as TypeIdx {
        let td = schema.type_def(idx);
        if !td.where_rules.is_empty() {
            type_rules[idx as usize] = td
                .where_rules
                .iter()
                .map(|wr| CompiledRule {
                    owner: td.name,
                    name: wr.name,
                    expr: parse_expr(wr.expression),
                })
                .collect();
        }
    }

    let parse_err_ids: HashSet<EntityId> = model.parse_errors().iter().map(|(id, _)| *id).collect();

    let per_entity: Vec<(Tally, Vec<Finding>)> = (0..model.len())
        .into_par_iter()
        .map(|pos| {
            let e = model.entity_at(pos);
            if parse_err_ids.contains(&e.id()) {
                return (Tally::default(), Vec::new());
            }
            let Some(cidx) = e.class_idx() else {
                return (Tally::default(), Vec::new());
            };
            let mut local = Vec::new();
            let mut tally = Tally::default();

            // 1. WHERE rules of the entity (own + inherited).
            for rule in &entity_rules[cidx as usize] {
                if rule.violated(model, schema, EvalVal::Entity(e.id()), &mut tally) {
                    local.push(Finding {
                        severity: Severity::Error,
                        category: Category::WhereRule,
                        code: "WHERE_RULE",
                        entity: Some(e.id()),
                        class: Some(e.class().to_owned()),
                        rule: Some(format!("{}.{}", rule.owner, rule.name)),
                        line: None,
                        message: t!("integrity-where", owner = rule.owner, rule = rule.name),
                    });
                }
            }

            // 2. WHERE rules of defined types in the filled attributes.
            if let Some(def) = e.def() {
                let args = e.args();
                for (attr, val) in def.attributes.iter().zip(&args) {
                    if matches!(val, Value::Null | Value::Derived) {
                        continue;
                    }
                    check_type_where(
                        model,
                        schema,
                        &type_rules,
                        e,
                        attr.name,
                        val,
                        &attr.ty,
                        &mut tally,
                        &mut local,
                    );
                }
            }

            (tally, local)
        })
        .collect();

    let mut stats = WhereStats::default();
    for (tally, batch) in per_entity {
        stats.evaluated += tally.evaluated;
        stats.undetermined += tally.undetermined;
        for rule in tally.unchecked {
            *stats.unchecked.entry(rule).or_default() += 1;
        }
        out.extend(batch);
    }
    stats
}

#[expect(clippy::too_many_arguments)]
fn check_type_where(
    model: &IfcModel,
    schema: &'static Schema,
    type_rules: &[Vec<CompiledRule>],
    entity: Entity<'_>,
    attr_name: &str,
    val: &Value<'_>,
    ty: &AttrType,
    tally: &mut Tally,
    out: &mut Vec<Finding>,
) {
    match ty {
        AttrType::Type(tidx) => {
            let td = schema.type_def(*tidx);
            match &td.kind {
                TypeKind::Defined(inner) => {
                    let raw = val.untyped();
                    let rules = &type_rules[*tidx as usize];
                    if !rules.is_empty() {
                        let ev = value_to_eval(raw);
                        for rule in rules {
                            if rule.violated(model, schema, ev.clone(), tally) {
                                out.push(Finding {
                                    severity: Severity::Error,
                                    category: Category::WhereRule,
                                    code: "WHERE_TYPE",
                                    entity: Some(entity.id()),
                                    class: Some(entity.class().to_owned()),
                                    rule: Some(format!("{}.{}", rule.owner, rule.name)),
                                    line: None,
                                    message: t!(
                                        "integrity-where-type",
                                        attr_name = attr_name,
                                        owner = rule.owner,
                                        rule = rule.name
                                    ),
                                });
                            }
                        }
                    }
                    check_type_where(
                        model, schema, type_rules, entity, attr_name, raw, inner, tally, out,
                    );
                }
                TypeKind::Select(_) => {
                    if let Value::Typed(name, inner) = val
                        && let Some(sub_idx) = schema.type_idx(name)
                    {
                        check_type_where(
                            model,
                            schema,
                            type_rules,
                            entity,
                            attr_name,
                            inner,
                            &AttrType::Type(sub_idx),
                            tally,
                            out,
                        );
                    }
                }
                TypeKind::Enumeration(_) => {}
            }
        }
        AttrType::Aggregate(agg) => {
            if let Value::List(items) = val {
                for item in items {
                    if !matches!(item, Value::Null) {
                        check_type_where(
                            model,
                            schema,
                            type_rules,
                            entity,
                            attr_name,
                            item,
                            &agg.element,
                            tally,
                            out,
                        );
                    }
                }
            }
        }
        _ => {}
    }
}

// ============================================================================
// AST and parser of EXPRESS WHERE expressions
// ============================================================================

#[derive(Debug, Clone)]
enum Expr {
    SelfRef,
    Ident(String),
    Int(i64),
    Real(f64),
    Str(String),
    Bool(bool),
    List(Vec<Expr>),
    Interval {
        lo: Box<Expr>,
        op1: BinOp,
        mid: Box<Expr>,
        op2: BinOp,
        hi: Box<Expr>,
    },
    Unary(UnaryOp, Box<Expr>),
    Binary(BinOp, Box<Expr>, Box<Expr>),
    Member(Box<Expr>, String),
    GroupQual(Box<Expr>, String),
    Index(Box<Expr>, Box<Expr>),
    Call(String, Vec<Expr>),
    Query {
        var: String,
        source: Box<Expr>,
        pred: Box<Expr>,
    },
}

#[derive(Debug, Clone, Copy)]
enum UnaryOp {
    Not,
    Neg,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BinOp {
    Or,
    Xor,
    And,
    Eq,
    Ne,
    InstEq,
    InstNe,
    Lt,
    Le,
    Gt,
    Ge,
    In,
    Add,
    Sub,
    Mul,
    Div,
    IntDiv,
    Mod,
    /// `a || b`: builds an instance from the parts of each supertype.
    Compose,
}

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Ident(String),
    Int(i64),
    Real(f64),
    Str(String),
    LParen,
    RParen,
    LBrack,
    RBrack,
    LBrace,
    RBrace,
    Dot,
    Comma,
    Backslash,
    Pipe,
    LtStar,
    Eq,
    Ne,
    InstEq,
    InstNe,
    Lt,
    Le,
    Gt,
    Ge,
    Plus,
    Minus,
    Star,
    Slash,
    Concat,
}

fn tokenize(src: &str) -> Option<Vec<Tok>> {
    let b = src.as_bytes();
    let mut i = 0;
    let mut out = Vec::new();
    while i < b.len() {
        let c = b[i];
        if c.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        match c {
            b'(' => {
                out.push(Tok::LParen);
                i += 1;
            }
            b')' => {
                out.push(Tok::RParen);
                i += 1;
            }
            b'[' => {
                out.push(Tok::LBrack);
                i += 1;
            }
            b']' => {
                out.push(Tok::RBrack);
                i += 1;
            }
            b'{' => {
                out.push(Tok::LBrace);
                i += 1;
            }
            b'}' => {
                out.push(Tok::RBrace);
                i += 1;
            }
            b'.' => {
                out.push(Tok::Dot);
                i += 1;
            }
            b',' => {
                out.push(Tok::Comma);
                i += 1;
            }
            b'\\' => {
                out.push(Tok::Backslash);
                i += 1;
            }
            b'+' => {
                out.push(Tok::Plus);
                i += 1;
            }
            b'-' => {
                out.push(Tok::Minus);
                i += 1;
            }
            b'*' => {
                out.push(Tok::Star);
                i += 1;
            }
            b'/' => {
                out.push(Tok::Slash);
                i += 1;
            }
            b'=' => {
                out.push(Tok::Eq);
                i += 1;
            }
            b'|' => {
                if b.get(i + 1) == Some(&b'|') {
                    out.push(Tok::Concat);
                    i += 2;
                } else {
                    out.push(Tok::Pipe);
                    i += 1;
                }
            }
            b'<' => match b.get(i + 1) {
                Some(&b'>') => {
                    out.push(Tok::Ne);
                    i += 2;
                }
                Some(&b'=') => {
                    out.push(Tok::Le);
                    i += 2;
                }
                Some(&b'*') => {
                    out.push(Tok::LtStar);
                    i += 2;
                }
                _ => {
                    out.push(Tok::Lt);
                    i += 1;
                }
            },
            b'>' => {
                if b.get(i + 1) == Some(&b'=') {
                    out.push(Tok::Ge);
                    i += 2;
                } else {
                    out.push(Tok::Gt);
                    i += 1;
                }
            }
            b':' => {
                if src[i..].starts_with(":=:") {
                    out.push(Tok::InstEq);
                    i += 3;
                } else if src[i..].starts_with(":<>:") {
                    out.push(Tok::InstNe);
                    i += 4;
                } else {
                    return None;
                }
            }
            b'\'' => {
                i += 1;
                let mut s = String::new();
                loop {
                    if i >= b.len() {
                        return None;
                    }
                    if b[i] == b'\'' {
                        if b.get(i + 1) == Some(&b'\'') {
                            s.push('\'');
                            i += 2;
                        } else {
                            i += 1;
                            break;
                        }
                    } else {
                        let ch = src[i..].chars().next()?;
                        s.push(ch);
                        i += ch.len_utf8();
                    }
                }
                out.push(Tok::Str(s));
            }
            b'0'..=b'9' => {
                let start = i;
                while i < b.len() && b[i].is_ascii_digit() {
                    i += 1;
                }
                let mut is_real = false;
                if b.get(i) == Some(&b'.') {
                    is_real = true;
                    i += 1;
                    while i < b.len() && b[i].is_ascii_digit() {
                        i += 1;
                    }
                }
                if matches!(b.get(i), Some(b'e' | b'E')) {
                    is_real = true;
                    i += 1;
                    if matches!(b.get(i), Some(b'+' | b'-')) {
                        i += 1;
                    }
                    while i < b.len() && b[i].is_ascii_digit() {
                        i += 1;
                    }
                }
                let text = &src[start..i];
                if is_real {
                    out.push(Tok::Real(text.parse().ok()?));
                } else {
                    out.push(Tok::Int(text.parse().ok()?));
                }
            }
            b'A'..=b'Z' | b'a'..=b'z' | b'_' => {
                let start = i;
                while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
                    i += 1;
                }
                out.push(Tok::Ident(src[start..i].to_owned()));
            }
            _ => return None,
        }
    }
    Some(out)
}

fn parse_expr(src: &str) -> Option<Expr> {
    let toks = tokenize(src)?;
    let mut p = Parser { toks: &toks, i: 0 };
    let e = p.parse_or()?;
    (p.i == toks.len()).then_some(e)
}

struct Parser<'a> {
    toks: &'a [Tok],
    i: usize,
}

impl<'a> Parser<'a> {
    fn peek(&self) -> Option<&'a Tok> {
        self.toks.get(self.i)
    }

    fn next(&mut self) -> Option<&'a Tok> {
        let t = self.toks.get(self.i)?;
        self.i += 1;
        Some(t)
    }

    fn eat(&mut self, expected: &Tok) -> bool {
        if self.peek() == Some(expected) {
            self.i += 1;
            true
        } else {
            false
        }
    }

    fn eat_kw(&mut self, kw: &str) -> bool {
        if let Some(Tok::Ident(s)) = self.peek()
            && s.eq_ignore_ascii_case(kw)
        {
            self.i += 1;
            return true;
        }
        false
    }

    fn parse_or(&mut self) -> Option<Expr> {
        let mut lhs = self.parse_and()?;
        loop {
            let op = if self.eat_kw("OR") {
                BinOp::Or
            } else if self.eat_kw("XOR") {
                BinOp::Xor
            } else {
                break;
            };
            let rhs = self.parse_and()?;
            lhs = Expr::Binary(op, Box::new(lhs), Box::new(rhs));
        }
        Some(lhs)
    }

    fn parse_and(&mut self) -> Option<Expr> {
        let mut lhs = self.parse_rel()?;
        while self.eat_kw("AND") {
            let rhs = self.parse_rel()?;
            lhs = Expr::Binary(BinOp::And, Box::new(lhs), Box::new(rhs));
        }
        Some(lhs)
    }

    fn parse_rel(&mut self) -> Option<Expr> {
        let lhs = self.parse_add()?;
        let op = match self.peek() {
            Some(Tok::Eq) => {
                self.next();
                BinOp::Eq
            }
            Some(Tok::Ne) => {
                self.next();
                BinOp::Ne
            }
            Some(Tok::InstEq) => {
                self.next();
                BinOp::InstEq
            }
            Some(Tok::InstNe) => {
                self.next();
                BinOp::InstNe
            }
            Some(Tok::Lt) => {
                self.next();
                BinOp::Lt
            }
            Some(Tok::Le) => {
                self.next();
                BinOp::Le
            }
            Some(Tok::Gt) => {
                self.next();
                BinOp::Gt
            }
            Some(Tok::Ge) => {
                self.next();
                BinOp::Ge
            }
            _ if self.eat_kw("IN") => BinOp::In,
            _ => return Some(lhs),
        };
        let rhs = self.parse_add()?;
        Some(Expr::Binary(op, Box::new(lhs), Box::new(rhs)))
    }

    fn parse_add(&mut self) -> Option<Expr> {
        let mut lhs = self.parse_mul()?;
        loop {
            let op = match self.peek() {
                Some(Tok::Plus) => {
                    self.next();
                    BinOp::Add
                }
                Some(Tok::Minus) => {
                    self.next();
                    BinOp::Sub
                }
                Some(Tok::Concat) => {
                    self.next();
                    BinOp::Compose
                }
                _ => break,
            };
            let rhs = self.parse_mul()?;
            lhs = Expr::Binary(op, Box::new(lhs), Box::new(rhs));
        }
        Some(lhs)
    }

    fn parse_mul(&mut self) -> Option<Expr> {
        let mut lhs = self.parse_unary()?;
        loop {
            let op = match self.peek() {
                Some(Tok::Star) => {
                    self.next();
                    BinOp::Mul
                }
                Some(Tok::Slash) => {
                    self.next();
                    BinOp::Div
                }
                _ if self.eat_kw("DIV") => BinOp::IntDiv,
                _ if self.eat_kw("MOD") => BinOp::Mod,
                _ => break,
            };
            let rhs = self.parse_unary()?;
            lhs = Expr::Binary(op, Box::new(lhs), Box::new(rhs));
        }
        Some(lhs)
    }

    fn parse_unary(&mut self) -> Option<Expr> {
        if self.eat_kw("NOT") {
            return Some(Expr::Unary(UnaryOp::Not, Box::new(self.parse_unary()?)));
        }
        if self.eat(&Tok::Minus) {
            return Some(Expr::Unary(UnaryOp::Neg, Box::new(self.parse_unary()?)));
        }
        if self.eat(&Tok::Plus) {
            return self.parse_unary();
        }
        self.parse_postfix()
    }

    fn parse_postfix(&mut self) -> Option<Expr> {
        let mut expr = self.parse_primary()?;
        loop {
            if self.eat(&Tok::Dot) {
                let Tok::Ident(name) = self.next()? else {
                    return None;
                };
                expr = Expr::Member(Box::new(expr), name.clone());
            } else if self.eat(&Tok::Backslash) {
                let Tok::Ident(name) = self.next()? else {
                    return None;
                };
                expr = Expr::GroupQual(Box::new(expr), name.clone());
            } else if self.eat(&Tok::LBrack) {
                let idx = self.parse_or()?;
                if !self.eat(&Tok::RBrack) {
                    return None;
                }
                expr = Expr::Index(Box::new(expr), Box::new(idx));
            } else {
                break;
            }
        }
        Some(expr)
    }

    fn parse_primary(&mut self) -> Option<Expr> {
        match self.next()? {
            Tok::Int(v) => Some(Expr::Int(*v)),
            Tok::Real(v) => Some(Expr::Real(*v)),
            Tok::Str(s) => Some(Expr::Str(type_name(s))),
            Tok::LParen => {
                let e = self.parse_or()?;
                self.eat(&Tok::RParen).then_some(e)
            }
            Tok::LBrack => {
                let mut items = Vec::new();
                if !self.eat(&Tok::RBrack) {
                    loop {
                        items.push(self.parse_or()?);
                        if !self.eat(&Tok::Comma) {
                            break;
                        }
                    }
                    if !self.eat(&Tok::RBrack) {
                        return None;
                    }
                }
                Some(Expr::List(items))
            }
            Tok::LBrace => {
                // EXPRESS interval: `{ lo <= mid <= hi }`
                let lo = self.parse_add()?;
                let op1 = match self.next()? {
                    Tok::Lt => BinOp::Lt,
                    Tok::Le => BinOp::Le,
                    _ => return None,
                };
                let mid = self.parse_add()?;
                let op2 = match self.next()? {
                    Tok::Lt => BinOp::Lt,
                    Tok::Le => BinOp::Le,
                    _ => return None,
                };
                let hi = self.parse_add()?;
                self.eat(&Tok::RBrace).then_some(Expr::Interval {
                    lo: Box::new(lo),
                    op1,
                    mid: Box::new(mid),
                    op2,
                    hi: Box::new(hi),
                })
            }
            Tok::Ident(name) => {
                if name.eq_ignore_ascii_case("SELF") {
                    return Some(Expr::SelfRef);
                }
                if name.eq_ignore_ascii_case("TRUE") {
                    return Some(Expr::Bool(true));
                }
                if name.eq_ignore_ascii_case("FALSE") {
                    return Some(Expr::Bool(false));
                }
                if name.eq_ignore_ascii_case("QUERY") && self.eat(&Tok::LParen) {
                    let Tok::Ident(var) = self.next()? else {
                        return None;
                    };
                    if !self.eat(&Tok::LtStar) {
                        return None;
                    }
                    let source = self.parse_or()?;
                    if !self.eat(&Tok::Pipe) {
                        return None;
                    }
                    let pred = self.parse_or()?;
                    if !self.eat(&Tok::RParen) {
                        return None;
                    }
                    return Some(Expr::Query {
                        var: var.clone(),
                        source: Box::new(source),
                        pred: Box::new(pred),
                    });
                }
                if self.eat(&Tok::LParen) {
                    let mut args = Vec::new();
                    if !self.eat(&Tok::RParen) {
                        loop {
                            args.push(self.parse_or()?);
                            if !self.eat(&Tok::Comma) {
                                break;
                            }
                        }
                        if !self.eat(&Tok::RParen) {
                            return None;
                        }
                    }
                    return Some(Expr::Call(name.clone(), args));
                }
                Some(Expr::Ident(name.clone()))
            }
            _ => None,
        }
    }
}

// ============================================================================
// Evaluator of EXPRESS expressions
// ============================================================================

#[derive(Debug, Clone)]
enum EvalVal {
    Unknown,
    Null,
    Bool(bool),
    Int(i64),
    Real(f64),
    Str(String),
    Enum(String),
    Entity(EntityId),
    Typed(String, Box<EvalVal>),
    List(Vec<EvalVal>),
    /// `IfcDirection` computed by a function, with no instance in the file.
    Direction(Vec<f64>),
    /// Computed `IfcVector`; the rules only care about its length.
    Vector(f64),
    /// Computed `IfcDimensionalExponents`.
    Dims([i64; 7]),
}

impl EvalVal {
    /// No value: `$`, attribute that does not exist or indeterminate result.
    fn is_missing(&self) -> bool {
        matches!(self.unwrap_typed(), EvalVal::Unknown | EvalVal::Null)
    }

    fn as_f64(&self) -> Option<f64> {
        match self {
            EvalVal::Int(i) => Some(*i as f64),
            EvalVal::Real(r) => Some(*r),
            EvalVal::Typed(_, inner) => inner.as_f64(),
            _ => None,
        }
    }

    fn as_i64(&self) -> Option<i64> {
        match self {
            EvalVal::Int(i) => Some(*i),
            EvalVal::Typed(_, inner) => inner.as_i64(),
            _ => None,
        }
    }

    fn unwrap_typed(&self) -> &EvalVal {
        match self {
            EvalVal::Typed(_, inner) => inner.unwrap_typed(),
            other => other,
        }
    }
}

fn value_to_eval(v: &Value<'_>) -> EvalVal {
    match v {
        Value::Null | Value::Derived => EvalVal::Null,
        Value::Integer(i) => EvalVal::Int(*i),
        Value::Real(r) => EvalVal::Real(*r),
        Value::String(s) => EvalVal::Str(s.to_string()),
        Value::Enum("T") => EvalVal::Bool(true),
        Value::Enum("F") => EvalVal::Bool(false),
        Value::Enum("U") => EvalVal::Unknown,
        Value::Enum(e) => EvalVal::Enum(e.to_ascii_uppercase()),
        Value::Binary(b) => EvalVal::Str((*b).to_owned()),
        Value::Ref(id) => EvalVal::Entity(*id),
        Value::List(items) => EvalVal::List(items.iter().map(value_to_eval).collect()),
        Value::Typed(name, inner) => {
            EvalVal::Typed(name.to_ascii_uppercase(), Box::new(value_to_eval(inner)))
        }
    }
}

/// Values of a `QUERY` that are the same for all items. Without this,
/// `Pixel[1]` inside `QUERY(temp <* Pixel | …)` rereads the whole list for each
/// item.
struct Memo {
    var: String,
    /// Address of the expression in the rule; `None` if it depends on the item.
    seen: RefCell<Vec<(*const Expr, Option<EvalVal>)>>,
}

impl Expr {
    /// Whether the expression uses the variable `var` (when in doubt, yes).
    fn mentions(&self, var: &str) -> bool {
        match self {
            Expr::Ident(n) => n.eq_ignore_ascii_case(var),
            Expr::SelfRef | Expr::Int(_) | Expr::Real(_) | Expr::Str(_) | Expr::Bool(_) => false,
            Expr::List(items) | Expr::Call(_, items) => items.iter().any(|e| e.mentions(var)),
            Expr::Interval { lo, mid, hi, .. } => {
                lo.mentions(var) || mid.mentions(var) || hi.mentions(var)
            }
            Expr::Unary(_, a) | Expr::Member(a, _) | Expr::GroupQual(a, _) => a.mentions(var),
            Expr::Binary(_, a, b) | Expr::Index(a, b) => a.mentions(var) || b.mentions(var),
            Expr::Query { source, pred, .. } => source.mentions(var) || pred.mentions(var),
        }
    }

    /// Item of a list or its size: reads the whole list to give a single value.
    fn reads_whole_list(&self) -> bool {
        match self {
            Expr::Index(..) => true,
            Expr::Call(name, _) => {
                name.eq_ignore_ascii_case("SIZEOF") || name.eq_ignore_ascii_case("HIINDEX")
            }
            _ => false,
        }
    }
}

struct EvalCtx<'m> {
    model: &'m IfcModel,
    schema: &'static Schema,
    self_val: EvalVal,
    locals: Vec<(String, EvalVal)>,
    /// What has already been computed in this `QUERY` and does not depend on
    /// the current item.
    memo: Option<Memo>,
    /// Set when the expression uses something we cannot compute. Separates "the
    /// standard is inconclusive" from "we did not check".
    gap: &'m Cell<bool>,
}

impl<'m> EvalCtx<'m> {
    /// Result unknown because of a gap of ours, not of the file.
    fn unsupported(&self) -> EvalVal {
        self.gap.set(true);
        EvalVal::Unknown
    }

    /// Compares two present values; types we cannot compare are a gap of ours.
    fn compare(&self, op: BinOp, a: &EvalVal, b: &EvalVal) -> EvalVal {
        match eval_rel(op, a, b) {
            EvalVal::Unknown if !a.is_missing() && !b.is_missing() => self.unsupported(),
            v => v,
        }
    }

    fn eval(&self, expr: &Expr) -> EvalVal {
        let Some(memo) = self.memo.as_ref().filter(|_| expr.reads_whole_list()) else {
            return self.eval_now(expr);
        };
        let key: *const Expr = expr;
        let known = (memo.seen.borrow().iter())
            .find(|(k, _)| std::ptr::eq(*k, key))
            .map(|(_, v)| v.clone());
        match known {
            Some(Some(v)) => v,
            Some(None) => self.eval_now(expr),
            None => {
                let v = self.eval_now(expr);
                let keep = (!expr.mentions(&memo.var)).then(|| v.clone());
                memo.seen.borrow_mut().push((key, keep));
                v
            }
        }
    }

    fn eval_now(&self, expr: &Expr) -> EvalVal {
        match expr {
            Expr::SelfRef => self.self_val.clone(),
            Expr::Int(i) => EvalVal::Int(*i),
            Expr::Real(r) => EvalVal::Real(*r),
            Expr::Str(s) => EvalVal::Str(s.clone()),
            Expr::Bool(b) => EvalVal::Bool(*b),
            Expr::List(items) => EvalVal::List(items.iter().map(|e| self.eval(e)).collect()),
            Expr::Interval {
                lo,
                op1,
                mid,
                op2,
                hi,
            } => {
                let v_lo = self.eval(lo);
                let v_mid = self.eval(mid);
                let v_hi = self.eval(hi);
                let c1 = self.compare(*op1, &v_lo, &v_mid);
                let c2 = self.compare(*op2, &v_mid, &v_hi);
                eval_and(c1, c2)
            }
            Expr::Ident(name) => self.resolve_ident(name),
            Expr::GroupQual(base, _group) => self.eval(base),
            Expr::Member(base, field) => {
                // Enumeration constant: `IfcWallTypeEnum.USERDEFINED`.
                if let Expr::Ident(type_name) = base.as_ref()
                    && self
                        .locals
                        .iter()
                        .all(|(k, _)| !k.eq_ignore_ascii_case(type_name))
                    && let Some(tidx) = self.schema.type_idx(type_name)
                    && matches!(self.schema.type_def(tidx).kind, TypeKind::Enumeration(_))
                {
                    return EvalVal::Enum(field.to_ascii_uppercase());
                }
                let obj = self.eval(base);
                self.member(&obj, field).unwrap_or(EvalVal::Unknown)
            }
            Expr::Index(base, idx) => {
                let arr = self.eval(base);
                let Some(i) = self.eval(idx).as_i64() else {
                    return EvalVal::Unknown;
                };
                if i < 1 {
                    return EvalVal::Null;
                }
                match arr.unwrap_typed() {
                    EvalVal::List(items) => items
                        .get((i - 1) as usize)
                        .cloned()
                        .unwrap_or(EvalVal::Null),
                    _ => EvalVal::Unknown,
                }
            }
            Expr::Unary(UnaryOp::Not, inner) => match self.eval(inner) {
                EvalVal::Bool(b) => EvalVal::Bool(!b),
                _ => EvalVal::Unknown,
            },
            Expr::Unary(UnaryOp::Neg, inner) => match self.eval(inner) {
                EvalVal::Int(i) => EvalVal::Int(-i),
                EvalVal::Real(r) => EvalVal::Real(-r),
                _ => EvalVal::Unknown,
            },
            Expr::Binary(op, l, r) => self.eval_binary(*op, l, r),
            Expr::Call(name, args) => self.eval_call(name, args),
            Expr::Query { var, source, pred } => {
                let source = self.eval(source);
                let EvalVal::List(items) = source.unwrap_typed() else {
                    return EvalVal::Unknown;
                };
                let mut kept = Vec::new();
                let mut locals = self.locals.clone();
                locals.push((var.clone(), EvalVal::Null));
                let mut sub = EvalCtx {
                    model: self.model,
                    schema: self.schema,
                    self_val: self.self_val.clone(),
                    locals,
                    memo: Some(Memo {
                        var: var.clone(),
                        seen: RefCell::default(),
                    }),
                    gap: self.gap,
                };
                for item in items {
                    if let Some((_, value)) = sub.locals.last_mut() {
                        *value = item.clone();
                    }
                    match sub.eval(pred) {
                        EvalVal::Bool(true) => kept.push(item.clone()),
                        EvalVal::Bool(false) => {}
                        _ => return EvalVal::Unknown,
                    }
                }
                EvalVal::List(kept)
            }
        }
    }

    fn resolve_ident(&self, name: &str) -> EvalVal {
        // 1. QUERY local variable.
        for (k, v) in self.locals.iter().rev() {
            if k.eq_ignore_ascii_case(name) {
                return v.clone();
            }
        }
        // 2. Attribute or inverse of SELF (when SELF is an entity).
        if let EvalVal::Entity(_) = &self.self_val
            && let Some(v) = self.member(&self.self_val, name)
        {
            return v;
        }
        // 3. Unqualified enumeration literal (e.g. `AREA`, `USERDEFINED`).
        if name
            .chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
        {
            return EvalVal::Enum(name.to_owned());
        }
        // Some are written with lowercase letters in the official text
        // (`Discontinuous`).
        let is_literal = self.schema.types.iter().any(|t| match &t.kind {
            TypeKind::Enumeration(items) => items.iter().any(|i| i.eq_ignore_ascii_case(name)),
            _ => false,
        });
        if is_literal {
            return EvalVal::Enum(name.to_ascii_uppercase());
        }
        self.unsupported()
    }

    /// Attribute, inverse or derived attribute of `obj`. `None` if the class
    /// does not have that name; `Some(Unknown)` if it does, but with no value
    /// set.
    fn member(&self, obj: &EvalVal, field: &str) -> Option<EvalVal> {
        let id = match obj.unwrap_typed() {
            EvalVal::Entity(id) => id,
            EvalVal::Direction(d) if field.eq_ignore_ascii_case("DirectionRatios") => {
                return Some(EvalVal::List(
                    d.iter().copied().map(EvalVal::Real).collect(),
                ));
            }
            EvalVal::Direction(d) if field.eq_ignore_ascii_case("Dim") => {
                return Some(EvalVal::Int(d.len() as i64));
            }
            EvalVal::Vector(m) if field.eq_ignore_ascii_case("Magnitude") => {
                return Some(EvalVal::Real(*m));
            }
            _ => return None,
        };
        let e = self.model.entity(*id)?;
        match e.get(field) {
            // `*`: the value is computed in this subtype
            // (`IfcSIUnit.Dimensions`).
            Some(Value::Derived) => {
                return Some(
                    self.derived(&e, field)
                        .unwrap_or_else(|| self.unsupported()),
                );
            }
            Some(v) => return Some(value_to_eval(&v)),
            None => {}
        }
        // Checks whether it is an inverse relationship defined in the schema.
        if let Some(def) = e.def()
            && def
                .inverses
                .iter()
                .any(|inv| inv.name.eq_ignore_ascii_case(field))
        {
            let refs = e.inverse(field);
            return Some(EvalVal::List(
                refs.into_iter().map(|r| EvalVal::Entity(r.id())).collect(),
            ));
        }
        self.derived(&e, field)
    }

    fn eval_binary(&self, op: BinOp, l: &Expr, r: &Expr) -> EvalVal {
        match op {
            BinOp::Or => {
                let lv = self.eval(l);
                if matches!(lv, EvalVal::Bool(true)) {
                    return EvalVal::Bool(true);
                }
                eval_or(lv, self.eval(r))
            }
            BinOp::And => {
                let lv = self.eval(l);
                if matches!(lv, EvalVal::Bool(false)) {
                    return EvalVal::Bool(false);
                }
                eval_and(lv, self.eval(r))
            }
            BinOp::Xor => match (self.eval(l), self.eval(r)) {
                (EvalVal::Bool(a), EvalVal::Bool(b)) => EvalVal::Bool(a ^ b),
                _ => EvalVal::Unknown,
            },
            BinOp::In => {
                let lv = self.eval(l);
                let rv = self.eval(r);
                let EvalVal::List(items) = rv else {
                    return EvalVal::Unknown;
                };
                // EXPRESS: `x IN lista` with indeterminate `x` (`$`/`?`) is
                // UNKNOWN; if not found, indeterminate elements in the list
                // also make the result UNKNOWN.
                if matches!(lv.unwrap_typed(), EvalVal::Unknown | EvalVal::Null) {
                    return EvalVal::Unknown;
                }
                if items.iter().any(|x| values_equal(&lv, x) == Some(true)) {
                    return EvalVal::Bool(true);
                }
                if items
                    .iter()
                    .any(|x| matches!(x.unwrap_typed(), EvalVal::Unknown | EvalVal::Null))
                {
                    return EvalVal::Unknown;
                }
                EvalVal::Bool(false)
            }
            BinOp::Mul => {
                let lv = self.eval(l);
                let rv = self.eval(r);
                // Set intersection (`['A','B'] * TYPEOF(x)`).
                if let (EvalVal::List(a), EvalVal::List(b)) = (&lv, &rv) {
                    let inter: Vec<EvalVal> = a
                        .iter()
                        .filter(|x| b.iter().any(|y| values_equal(x, y) == Some(true)))
                        .cloned()
                        .collect();
                    return EvalVal::List(inter);
                }
                // INTEGER * INTEGER stays INTEGER (promotes to REAL only if one
                // side is REAL).
                if let (Some(a), Some(b)) = (lv.as_i64(), rv.as_i64()) {
                    return a.checked_mul(b).map_or(EvalVal::Unknown, EvalVal::Int);
                }
                match (lv.as_f64(), rv.as_f64()) {
                    (Some(a), Some(b)) => EvalVal::Real(a * b),
                    _ => EvalVal::Unknown,
                }
            }
            BinOp::Add | BinOp::Sub | BinOp::Div | BinOp::IntDiv | BinOp::Mod => {
                let lv = self.eval(l);
                let rv = self.eval(r);
                if let (BinOp::Add, EvalVal::Str(a), EvalVal::Str(b)) = (op, &lv, &rv) {
                    return EvalVal::Str(format!("{a}{b}"));
                }
                if let (BinOp::Add | BinOp::Sub, Some(a), Some(b)) = (op, lv.as_i64(), rv.as_i64())
                {
                    let res = if op == BinOp::Add {
                        a.checked_add(b)
                    } else {
                        a.checked_sub(b)
                    };
                    return res.map_or(EvalVal::Unknown, EvalVal::Int);
                }
                match (op, lv.as_f64(), rv.as_f64()) {
                    (BinOp::Add, Some(a), Some(b)) => EvalVal::Real(a + b),
                    (BinOp::Sub, Some(a), Some(b)) => EvalVal::Real(a - b),
                    (BinOp::Div, Some(a), Some(b)) if b != 0.0 => EvalVal::Real(a / b),
                    // Integer division: the divisor is truncated first (0 < |b|
                    // < 1 becomes 0) and `i64::MIN / -1` overflows; `checked_*`
                    // returns UNKNOWN in these cases.
                    (BinOp::IntDiv, Some(a), Some(b)) => (a as i64)
                        .checked_div(b as i64)
                        .map_or(EvalVal::Unknown, EvalVal::Int),
                    (BinOp::Mod, Some(a), Some(b)) => (a as i64)
                        .checked_rem(b as i64)
                        .map_or(EvalVal::Unknown, EvalVal::Int),
                    _ => EvalVal::Unknown,
                }
            }
            // The rules only build `IfcRepresentationItem() || … ||
            // IfcDirection([…])`: what counts is the last part.
            BinOp::Compose => self.eval(r),
            _ => self.compare(op, &self.eval(l), &self.eval(r)),
        }
    }

    fn eval_call(&self, name: &str, args: &[Expr]) -> EvalVal {
        let up = name.to_ascii_uppercase();
        match up.as_str() {
            "EXISTS" => {
                let Some(a) = args.first() else {
                    return EvalVal::Unknown;
                };
                match self.eval(a) {
                    EvalVal::Null => EvalVal::Bool(false),
                    EvalVal::Unknown => EvalVal::Unknown,
                    _ => EvalVal::Bool(true),
                }
            }
            "SIZEOF" => {
                let Some(a) = args.first() else {
                    return EvalVal::Unknown;
                };
                match self.eval(a).unwrap_typed() {
                    EvalVal::List(items) => EvalVal::Int(items.len() as i64),
                    // SIZEOF of an indeterminate value (`$`) is indeterminate,
                    // not 0.
                    _ => EvalVal::Unknown,
                }
            }
            "HIINDEX" => {
                let Some(a) = args.first() else {
                    return EvalVal::Unknown;
                };
                match self.eval(a).unwrap_typed() {
                    EvalVal::List(items) => EvalVal::Int(items.len() as i64),
                    _ => EvalVal::Unknown,
                }
            }
            "LOINDEX" => EvalVal::Int(1),
            "NVL" => {
                if args.len() != 2 {
                    return EvalVal::Unknown;
                }
                match self.eval(&args[0]) {
                    EvalVal::Null => self.eval(&args[1]),
                    other => other,
                }
            }
            "TYPEOF" => {
                let Some(a) = args.first() else {
                    return EvalVal::Unknown;
                };
                self.typeof_val(&self.eval(a))
            }
            "ABS" => args
                .first()
                .and_then(|a| self.eval(a).as_f64())
                .map(|v| EvalVal::Real(v.abs()))
                .unwrap_or(EvalVal::Unknown),
            "SQRT" => args
                .first()
                .and_then(|a| self.eval(a).as_f64())
                .filter(|v| *v >= 0.0)
                .map(|v| EvalVal::Real(v.sqrt()))
                .unwrap_or(EvalVal::Unknown),
            "LENGTH" => match args.first().map(|a| self.eval(a)) {
                Some(EvalVal::Str(s)) => EvalVal::Int(s.chars().count() as i64),
                _ => EvalVal::Unknown,
            },
            "ODD" => args
                .first()
                .and_then(|a| self.eval(a).as_i64())
                .map(|i| EvalVal::Bool(i % 2 != 0))
                .unwrap_or(EvalVal::Unknown),
            "BLENGTH" => match args.first() {
                Some(a) => functions::binary_bits(&self.eval(a)),
                None => EvalVal::Unknown,
            },
            "USEDIN" => match args {
                [target, role] => self.used_in(&self.eval(target), &self.eval(role)),
                _ => EvalVal::Unknown,
            },
            "IFCDIRECTION" => match args.first().map(|a| self.eval(a)) {
                Some(EvalVal::List(d)) => d
                    .iter()
                    .map(EvalVal::as_f64)
                    .collect::<Option<Vec<_>>>()
                    .map_or(EvalVal::Unknown, EvalVal::Direction),
                _ => EvalVal::Unknown,
            },
            _ => {
                let args: Vec<EvalVal> = args.iter().map(|a| self.eval(a)).collect();
                self.schema_function(&up, &args)
                    .unwrap_or_else(|| self.unsupported())
            }
        }
    }

    fn typeof_val(&self, v: &EvalVal) -> EvalVal {
        let prefix = self.schema.name.to_ascii_uppercase();
        let mut names = Vec::new();
        match v {
            EvalVal::Entity(id) => {
                let Some(e) = self.model.entity(*id) else {
                    return EvalVal::Unknown;
                };
                let mut cur = e.class_idx();
                while let Some(c) = cur {
                    let def = self.schema.entity(c);
                    names.push(EvalVal::Str(format!(
                        "{prefix}.{}",
                        def.name.to_ascii_uppercase()
                    )));
                    cur = def.supertype;
                }
            }
            EvalVal::Typed(t, inner) => {
                names.push(EvalVal::Str(format!("{prefix}.{t}")));
                // Walks up the chain of defined types
                // (`IfcPositiveLengthMeasure` → `IfcLengthMeasure` → REAL),
                // like EXPRESS TYPEOF.
                let mut cur = self.schema.type_idx(t);
                let mut guard = 0;
                while let Some(idx) = cur {
                    guard += 1;
                    if guard > 32 {
                        break;
                    }
                    cur = match &self.schema.type_def(idx).kind {
                        TypeKind::Defined(AttrType::Type(parent)) => {
                            let pd = self.schema.type_def(*parent);
                            if matches!(pd.kind, TypeKind::Defined(_)) {
                                names.push(EvalVal::Str(format!(
                                    "{prefix}.{}",
                                    pd.name.to_ascii_uppercase()
                                )));
                                Some(*parent)
                            } else {
                                None
                            }
                        }
                        _ => None,
                    };
                }
                if let EvalVal::List(more) = self.typeof_val(inner) {
                    names.extend(more);
                }
            }
            EvalVal::Int(_) => {
                names.push(EvalVal::Str("INTEGER".into()));
                names.push(EvalVal::Str("NUMBER".into()));
            }
            EvalVal::Real(_) => {
                names.push(EvalVal::Str("REAL".into()));
                names.push(EvalVal::Str("NUMBER".into()));
            }
            EvalVal::Str(_) => names.push(EvalVal::Str("STRING".into())),
            EvalVal::Bool(_) => names.push(EvalVal::Str("BOOLEAN".into())),
            EvalVal::List(_) => names.push(EvalVal::Str("AGGREGATE".into())),
            // EXPRESS: the TYPEOF of an empty value is the empty set.
            EvalVal::Null => {}
            EvalVal::Unknown => return EvalVal::Unknown,
            _ => return self.unsupported(),
        }
        EvalVal::List(names)
    }
}

fn eval_or(a: EvalVal, b: EvalVal) -> EvalVal {
    match (a, b) {
        (EvalVal::Bool(true), _) | (_, EvalVal::Bool(true)) => EvalVal::Bool(true),
        (EvalVal::Bool(false), EvalVal::Bool(false)) => EvalVal::Bool(false),
        _ => EvalVal::Unknown,
    }
}

fn eval_and(a: EvalVal, b: EvalVal) -> EvalVal {
    match (a, b) {
        (EvalVal::Bool(false), _) | (_, EvalVal::Bool(false)) => EvalVal::Bool(false),
        (EvalVal::Bool(true), EvalVal::Bool(true)) => EvalVal::Bool(true),
        _ => EvalVal::Unknown,
    }
}

fn eval_rel(op: BinOp, a: &EvalVal, b: &EvalVal) -> EvalVal {
    match op {
        BinOp::Eq | BinOp::InstEq => values_equal(a, b)
            .map(EvalVal::Bool)
            .unwrap_or(EvalVal::Unknown),
        BinOp::Ne | BinOp::InstNe => values_equal(a, b)
            .map(|eq| EvalVal::Bool(!eq))
            .unwrap_or(EvalVal::Unknown),
        BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
            let (Some(x), Some(y)) = (a.as_f64(), b.as_f64()) else {
                return EvalVal::Unknown;
            };
            let tol = 1e-9 * x.abs().max(y.abs()).max(1.0);
            let res = match op {
                BinOp::Lt => x < y,
                BinOp::Le => x <= y + tol,
                BinOp::Gt => x > y,
                BinOp::Ge => x + tol >= y,
                _ => unreachable!(),
            };
            EvalVal::Bool(res)
        }
        _ => EvalVal::Unknown,
    }
}

fn values_equal(a: &EvalVal, b: &EvalVal) -> Option<bool> {
    let a = a.unwrap_typed();
    let b = b.unwrap_typed();
    match (a, b) {
        // EXPRESS: comparing with an indeterminate value (`?`, empty optional
        // or derived attribute) gives UNKNOWN, and only FALSE fails a rule.
        (EvalVal::Unknown, _) | (_, EvalVal::Unknown) | (EvalVal::Null, _) | (_, EvalVal::Null) => {
            None
        }
        (EvalVal::Bool(x), EvalVal::Bool(y)) => Some(x == y),
        (EvalVal::Int(x), EvalVal::Int(y)) => Some(x == y),
        (EvalVal::Int(_) | EvalVal::Real(_), EvalVal::Int(_) | EvalVal::Real(_)) => {
            let (x, y) = (a.as_f64()?, b.as_f64()?);
            Some((x - y).abs() <= 1e-9 * x.abs().max(y.abs()).max(1.0))
        }
        (EvalVal::Str(x), EvalVal::Str(y)) => Some(x == y),
        (EvalVal::Enum(x), EvalVal::Enum(y)) => Some(x.eq_ignore_ascii_case(y)),
        (EvalVal::Entity(x), EvalVal::Entity(y)) => Some(x == y),
        (EvalVal::List(x), EvalVal::List(y)) => {
            if x.len() != y.len() {
                return Some(false);
            }
            // One different pair decides; without that, one indeterminate pair
            // prevents a conclusion.
            let pairs: Vec<_> = x.iter().zip(y).map(|(p, q)| values_equal(p, q)).collect();
            if pairs.contains(&Some(false)) {
                Some(false)
            } else if pairs.contains(&None) {
                None
            } else {
                Some(true)
            }
        }
        _ => None,
    }
}

/// Type name quoted in a rule (`'IFC4X3_ADD2.IfcMappedItem'`): EXPRESS is
/// case-insensitive, and the standard writes it both ways.
fn type_name(s: &str) -> String {
    let is_type = s
        .split_once('.')
        .is_some_and(|(schema, name)| schema.starts_with("IFC") && name.starts_with("Ifc"));
    if is_type {
        s.to_ascii_uppercase()
    } else {
        s.to_owned()
    }
}

#[cfg(test)]
#[path = "where_rules_tests.rs"]
mod tests;
