//! Recursive descent parser (simplified) for EXPRESS.

use super::lexer::{Kind, Tok, lex};
use super::model::*;

type Res<T> = Result<T, String>;

pub fn parse(input: &str) -> Res<Schema> {
    let (src, toks) = lex(input)?;
    let mut p = Parser { src, toks, pos: 0 };
    p.schema()
}

struct Parser {
    src: String,
    toks: Vec<Tok>,
    pos: usize,
}

impl Parser {
    fn peek(&self) -> Option<&Tok> {
        self.toks.get(self.pos)
    }

    fn peek_at(&self, n: usize) -> Option<&Tok> {
        self.toks.get(self.pos + n)
    }

    fn err<T>(&self, msg: &str) -> Res<T> {
        let t = self.peek().map(|t| t.text.as_str()).unwrap_or("<fim>");
        let line = self
            .peek()
            .map_or(0, |t| self.src[..t.start].matches('\n').count() + 1);
        Err(format!("line {line}: {msg} (near `{t}`)"))
    }

    fn is_kw(&self, n: usize, kw: &str) -> bool {
        self.peek_at(n)
            .is_some_and(|t| t.kind == Kind::Ident && t.text.eq_ignore_ascii_case(kw))
    }

    fn is_sym(&self, n: usize, s: &str) -> bool {
        self.peek_at(n)
            .is_some_and(|t| t.kind == Kind::Sym && t.text == s)
    }

    fn eat_kw(&mut self, kw: &str) -> bool {
        let ok = self.is_kw(0, kw);
        if ok {
            self.pos += 1;
        }
        ok
    }

    fn eat_sym(&mut self, s: &str) -> bool {
        let ok = self.is_sym(0, s);
        if ok {
            self.pos += 1;
        }
        ok
    }

    fn expect_kw(&mut self, kw: &str) -> Res<()> {
        if self.eat_kw(kw) {
            Ok(())
        } else {
            self.err(&format!("expected `{kw}`"))
        }
    }

    fn expect_sym(&mut self, s: &str) -> Res<()> {
        if self.eat_sym(s) {
            Ok(())
        } else {
            self.err(&format!("expected `{s}`"))
        }
    }

    fn ident(&mut self) -> Res<String> {
        match self.peek() {
            Some(t) if t.kind == Kind::Ident => {
                let s = t.text.clone();
                self.pos += 1;
                Ok(s)
            }
            _ => self.err("expected an identifier"),
        }
    }

    /// Consumes tokens up to the level-0 `;` (inclusive).
    fn skip_statement(&mut self) -> Res<()> {
        let mut depth = 0i32;
        while let Some(t) = self.peek() {
            if t.kind == Kind::Sym {
                match t.text.as_str() {
                    "(" | "[" | "{" => depth += 1,
                    ")" | "]" | "}" => depth -= 1,
                    ";" if depth <= 0 => {
                        self.pos += 1;
                        return Ok(());
                    }
                    _ => {}
                }
            }
            self.pos += 1;
        }
        self.err("end of file inside a declaration")
    }

    /// Consumes a `kw ... END_kw;` block (accepting nesting).
    fn skip_block(&mut self, kw: &str) -> Res<()> {
        let end = format!("END_{kw}");
        let mut depth = 0;
        while let Some(t) = self.peek() {
            if t.kind == Kind::Ident {
                if t.text.eq_ignore_ascii_case(kw) {
                    depth += 1;
                } else if t.text.eq_ignore_ascii_case(&end) {
                    depth -= 1;
                    if depth == 0 {
                        self.pos += 1;
                        return self.expect_sym(";");
                    }
                }
            }
            self.pos += 1;
        }
        self.err(&format!("`{end}` not found"))
    }

    /// Consumes a balanced group that starts at `(`.
    fn skip_parens(&mut self) -> Res<()> {
        self.expect_sym("(")?;
        let mut depth = 1;
        while let Some(t) = self.peek() {
            if t.kind == Kind::Sym {
                match t.text.as_str() {
                    "(" => depth += 1,
                    ")" => depth -= 1,
                    _ => {}
                }
            }
            self.pos += 1;
            if depth == 0 {
                return Ok(());
            }
        }
        self.err("unclosed parenthesis")
    }

    fn schema(&mut self) -> Res<Schema> {
        let mut s = Schema::default();
        while let Some(t) = self.peek() {
            if t.kind != Kind::Ident {
                self.pos += 1;
                continue;
            }
            let kw = t.text.to_ascii_uppercase();
            match kw.as_str() {
                "SCHEMA" => {
                    self.pos += 1;
                    s.name = self.ident()?;
                    self.skip_statement()?;
                }
                "TYPE" => {
                    let t = self.type_decl()?;
                    s.types.push(t);
                }
                "ENTITY" => {
                    let e = self.entity()?;
                    s.entities.push(e);
                }
                "FUNCTION" | "RULE" | "PROCEDURE" | "CONSTANT" => self.skip_block(&kw)?,
                "END_SCHEMA" => break,
                _ => self.skip_statement()?,
            }
        }
        if s.name.is_empty() {
            return Err("SCHEMA not found".into());
        }
        Ok(s)
    }

    fn name_list(&mut self) -> Res<Vec<String>> {
        self.expect_sym("(")?;
        let mut out = Vec::new();
        loop {
            out.push(self.ident()?);
            if self.eat_sym(",") {
                continue;
            }
            self.expect_sym(")")?;
            return Ok(out);
        }
    }

    fn type_decl(&mut self) -> Res<TypeDecl> {
        self.expect_kw("TYPE")?;
        let name = self.ident()?;
        self.expect_sym("=")?;
        while self.is_kw(0, "EXTENSIBLE") || self.is_kw(0, "GENERIC_ENTITY") {
            self.pos += 1;
        }
        let kind = if self.eat_kw("ENUMERATION") {
            self.skip_to_paren()?;
            let vals = self.name_list()?;
            TypeKind::Enumeration(vals.into_iter().map(|v| v.to_ascii_uppercase()).collect())
        } else if self.eat_kw("SELECT") {
            self.skip_to_paren()?;
            TypeKind::Select(self.name_list()?)
        } else {
            TypeKind::Defined(self.type_ref()?)
        };
        self.expect_sym(";")?;
        let where_rules = if self.is_kw(0, "WHERE") {
            self.where_section()?
        } else {
            Vec::new()
        };
        self.expect_kw("END_TYPE")?;
        self.expect_sym(";")?;
        Ok(TypeDecl {
            name,
            kind,
            where_rules,
        })
    }

    /// Skips `OF`, `BASED_ON x WITH` etc. up to the `(`.
    fn skip_to_paren(&mut self) -> Res<()> {
        while !self.is_sym(0, "(") {
            if self.peek().is_none() || self.is_sym(0, ";") {
                return self.err("expected `(`");
            }
            self.pos += 1;
        }
        Ok(())
    }

    fn bound_value(toks: &[Tok]) -> Option<u32> {
        match toks {
            [t] if t.kind == Kind::Int => t.text.parse().ok(),
            _ => None,
        }
    }

    /// Optional `[l:u]`; returns (lower, upper).
    fn bounds(&mut self) -> Res<(u32, Option<u32>)> {
        if !self.eat_sym("[") {
            return Ok((0, None));
        }
        let mut depth = 0;
        let mut lo = Vec::new();
        let mut hi = Vec::new();
        let mut in_hi = false;
        loop {
            let Some(t) = self.peek().cloned() else {
                return self.err("`]` not found");
            };
            self.pos += 1;
            if t.kind == Kind::Sym {
                match t.text.as_str() {
                    "[" | "(" => depth += 1,
                    ")" => depth -= 1,
                    "]" if depth == 0 => break,
                    "]" => depth -= 1,
                    ":" if depth == 0 => {
                        in_hi = true;
                        continue;
                    }
                    _ => {}
                }
            }
            if in_hi { hi.push(t) } else { lo.push(t) }
        }
        Ok((Self::bound_value(&lo).unwrap_or(0), Self::bound_value(&hi)))
    }

    fn type_ref(&mut self) -> Res<TypeRef> {
        let name = self.ident()?;
        let up = name.to_ascii_uppercase();
        let agg = match up.as_str() {
            "LIST" => Some(AggKind::List),
            "SET" => Some(AggKind::Set),
            "BAG" => Some(AggKind::Bag),
            "ARRAY" => Some(AggKind::Array),
            _ => None,
        };
        if let Some(kind) = agg {
            let (lower, upper) = self.bounds()?;
            self.expect_kw("OF")?;
            let mut unique = false;
            loop {
                if self.eat_kw("UNIQUE") {
                    unique = true;
                } else if !self.eat_kw("OPTIONAL") {
                    break;
                }
            }
            let element = Box::new(self.type_ref()?);
            return Ok(TypeRef::Aggregate {
                kind,
                lower,
                upper,
                unique,
                element,
            });
        }
        let simple = match up.as_str() {
            "INTEGER" => Some(Simple::Integer),
            "REAL" => Some(Simple::Real),
            "NUMBER" => Some(Simple::Number),
            "STRING" => Some(Simple::String),
            "BOOLEAN" => Some(Simple::Boolean),
            "LOGICAL" => Some(Simple::Logical),
            "BINARY" => Some(Simple::Binary),
            _ => None,
        };
        if let Some(s) = simple {
            if self.is_sym(0, "(") {
                self.skip_parens()?;
            }
            self.eat_kw("FIXED");
            return Ok(TypeRef::Simple(s));
        }
        Ok(TypeRef::Named(name))
    }

    fn is_section_kw(&self) -> bool {
        ["DERIVE", "INVERSE", "UNIQUE", "WHERE"]
            .iter()
            .any(|k| self.is_kw(0, k))
            && !self.is_sym(1, ":")
            && !self.is_sym(1, ",")
    }

    fn entity(&mut self) -> Res<Entity> {
        self.expect_kw("ENTITY")?;
        let mut e = Entity {
            name: self.ident()?,
            ..Default::default()
        };
        // header
        loop {
            if self.eat_sym(";") {
                break;
            } else if self.eat_kw("ABSTRACT") {
                e.is_abstract = true;
            } else if self.eat_kw("SUPERTYPE") {
                self.eat_kw("OF");
                if self.is_sym(0, "(") {
                    self.skip_parens()?;
                }
            } else if self.eat_kw("SUBTYPE") {
                self.expect_kw("OF")?;
                let list = self.name_list()?;
                e.supertype = list.into_iter().next();
            } else {
                // some schemas omit the `;` when there are no header clauses
                break;
            }
        }
        #[derive(PartialEq)]
        enum Sec {
            Explicit,
            Derive,
            Inverse,
            Unique,
        }
        let mut sec = Sec::Explicit;
        loop {
            if self.eat_kw("END_ENTITY") {
                self.expect_sym(";")?;
                return Ok(e);
            }
            if self.is_section_kw() {
                if self.is_kw(0, "WHERE") {
                    e.where_rules = self.where_section()?;
                    continue;
                }
                sec = if self.is_kw(0, "DERIVE") {
                    Sec::Derive
                } else if self.is_kw(0, "INVERSE") {
                    Sec::Inverse
                } else {
                    Sec::Unique
                };
                self.pos += 1;
                continue;
            }
            if self.peek().is_none() {
                return self.err("END_ENTITY not found");
            }
            match sec {
                Sec::Explicit => self.explicit_attr(&mut e)?,
                Sec::Derive => self.derive_attr(&mut e)?,
                Sec::Inverse => self.inverse_attr(&mut e)?,
                Sec::Unique => self.skip_statement()?,
            }
        }
    }

    /// `name` or `SELF\Parent.name`; returns (name, redeclaration?).
    fn attr_ref(&mut self) -> Res<(String, bool)> {
        if self.is_kw(0, "SELF") && self.is_sym(1, "\\") {
            self.pos += 2;
            self.ident()?;
            self.expect_sym(".")?;
            Ok((self.ident()?, true))
        } else {
            Ok((self.ident()?, false))
        }
    }

    fn explicit_attr(&mut self, e: &mut Entity) -> Res<()> {
        let mut names = Vec::new();
        loop {
            names.push(self.attr_ref()?);
            if self.eat_sym(",") {
                continue;
            }
            self.expect_sym(":")?;
            break;
        }
        let optional = self.eat_kw("OPTIONAL");
        let ty = self.type_ref()?;
        self.expect_sym(";")?;
        for (name, redecl) in names {
            let a = Attribute {
                name,
                ty: ty.clone(),
                optional,
            };
            if redecl {
                e.redeclared.push(a)
            } else {
                e.attributes.push(a)
            }
        }
        Ok(())
    }

    fn derive_attr(&mut self, e: &mut Entity) -> Res<()> {
        if self.is_kw(0, "SELF") && self.is_sym(1, "\\") {
            let (name, _) = self.attr_ref()?;
            e.derived.push(name);
        }
        self.skip_statement()
    }

    fn inverse_attr(&mut self, e: &mut Entity) -> Res<()> {
        let name = self.ident()?;
        self.expect_sym(":")?;
        let mut aggregate = None;
        let kind = [
            ("SET", AggKind::Set),
            ("BAG", AggKind::Bag),
            ("LIST", AggKind::List),
            ("ARRAY", AggKind::Array),
        ]
        .into_iter()
        .find(|(k, _)| self.is_kw(0, k))
        .map(|(_, k)| k);
        if let Some(kind) = kind {
            self.pos += 1;
            let (lo, hi) = self.bounds()?;
            self.expect_kw("OF")?;
            aggregate = Some((kind, lo, hi));
        }
        let entity = self.ident()?;
        self.expect_kw("FOR")?;
        let mut attribute = self.ident()?;
        while !self.is_sym(0, ";") {
            if self.peek().is_none() {
                return self.err("expected `;` in INVERSE");
            }
            if self.peek().is_some_and(|t| t.kind == Kind::Ident) {
                attribute = self.ident()?;
            } else {
                self.pos += 1;
            }
        }
        self.expect_sym(";")?;
        e.inverses.push(Inverse {
            name,
            entity,
            attribute,
            aggregate,
        });
        Ok(())
    }

    /// Consumes `WHERE` and the rules, up to (without consuming)
    /// `END_ENTITY`/`END_TYPE`.
    fn where_section(&mut self) -> Res<Vec<WhereRule>> {
        self.expect_kw("WHERE")?;
        let mut out = Vec::new();
        while !self.is_kw(0, "END_ENTITY") && !self.is_kw(0, "END_TYPE") {
            let first = self.pos;
            let (name, expr_from) =
                if self.is_sym(1, ":") && self.peek().is_some_and(|t| t.kind == Kind::Ident) {
                    (self.toks[first].text.clone(), first + 2)
                } else {
                    (String::new(), first)
                };
            self.skip_statement()?;
            let last = self.pos - 1; // o `;`
            if expr_from >= last {
                continue;
            }
            let from = self.toks[expr_from].start;
            let to = self.toks[last - 1].end;
            let expression = self.src[from..to]
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ");
            out.push(WhereRule { name, expression });
        }
        Ok(out)
    }
}
