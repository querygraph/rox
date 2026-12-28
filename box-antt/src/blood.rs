//! Parse exactly one definition returned by "blood show". A successful Blood
//! check comes first. Only primitives and local bindings can be resolved here.
//! In particular, don't guess meanings of user methods, attributes or calls.
use anyhow::{Context, Result, bail, ensure};

#[derive(Debug)]
pub struct Function {
    pub name: String,
    pub signature: String,
    pub args: Vec<(String, u8)>,
    pub ret: u8,
    pub requires: String,
    pub ensures: String,
    pub pre: Option<Expr>,
    pub post: Option<Expr>,
    pub body: Expr,
}

#[derive(Debug)]
pub struct Expr {
    pub width: u8, // 1 is bool. Zero is an unresolved integer literal during parsing.
    pub kind: Kind,
}

#[derive(Debug)]
pub enum Kind {
    Var(usize),
    Lit(u64),
    Unary(String, Box<Expr>),
    Binary(String, Box<Expr>, Box<Expr>),
    If(Box<Expr>, Box<Expr>, Box<Expr>),
    Let(Box<Expr>, Box<Expr>),
}

fn ty(token: &str) -> Result<u8> {
    Ok(match token {
        "bool" => 1,
        "u8" => 8,
        "u16" => 16,
        "u32" => 32,
        "u64" => 64,
        _ => bail!("unsupported Blood type {token:?}"),
    })
}

fn prec(op: &str) -> u8 {
    match op {
        "||" => 1,
        "&&" => 2,
        "==" | "!=" | "<" | ">" | "<=" | ">=" => 3,
        "|" => 4,
        "^" => 5,
        "&" => 6,
        "<<" | ">>" => 7,
        "+" | "-" => 8,
        _ => 0,
    }
}

fn numeral(token: &str) -> Result<Expr> {
    let (s, width) = if let Some((s, suffix)) = token.split_once('u') { (s, ty(&format!("u{suffix}"))?) } else { (token, 0) };
    let (digits, radix) = if let Some(t) = s.strip_prefix("0x") {
        (t, 16)
    } else if let Some(t) = s.strip_prefix("0b") {
        (t, 2)
    } else {
        (s, 10)
    };
    let value = u64::from_str_radix(&digits.replace('_', ""), radix).with_context(|| format!("unrecognized numeral {token:?}"))?;
    let mut e = Expr { width: 0, kind: Kind::Lit(value) };
    if width != 0 {
        e = e.resolve(width)?;
    }
    Ok(e)
}

impl Expr {
    fn resolve(mut self, w: u8) -> Result<Self> {
        ensure!(w != 0, "ambiguous integer width, add a type suffix");
        if self.width == 0 {
            ensure!(w > 1, "expected a Boolean expression");
            match self.kind {
                Kind::Lit(x) => ensure!(x <= u64::MAX >> (64 - w), "literal is outside u{w}"),
                Kind::If(c, a, b) => self.kind = Kind::If(c, Box::new(a.resolve(w)?), Box::new(b.resolve(w)?)),
                Kind::Let(v, b) => self.kind = Kind::Let(v, Box::new(b.resolve(w)?)),
                _ => bail!("untyped expression"),
            }
            self.width = w;
        }
        ensure!(self.width == w, "inconsistent widths, expected {w} bits, got {}", self.width);
        Ok(self)
    }
    fn binary(self, op: &str, rhs: Self) -> Result<Self> {
        if matches!(op, "<<" | ">>") {
            // Blood can widen a smaller unsigned count. Never infer the
            // shifted word's width from the count or truncate a count.
            let width = self.width;
            ensure!(width > 1, "a shift needs a word of known width");
            let rhs = if rhs.width == 0 { rhs.resolve(width)? } else { rhs };
            ensure!(rhs.width > 1 && rhs.width <= width, "unsupported shift count type");
            return Ok(Expr { width, kind: Kind::Binary(op.into(), Box::new(self), Box::new(rhs)) });
        }
        let w = self.width.max(rhs.width);
        if matches!(op, "&&" | "||") {
            ensure!(w == 1, "logical operands must be Boolean");
        } else if !matches!(op, "==" | "!=") {
            ensure!(w > 1, "{op} requires an unsigned word");
        }
        let a = self.resolve(w)?;
        let b = rhs.resolve(w)?;
        Ok(Expr { width: if prec(op) == 3 { 1 } else { w }, kind: Kind::Binary(op.into(), Box::new(a), Box::new(b)) })
    }
}

fn tokens(mut source: &str) -> Result<Vec<&str>> {
    let mut out = Vec::new();
    while !source.is_empty() {
        source = source.trim_start_matches([' ', '\t', '\r', '\n']);
        if source.is_empty() {
            break;
        }
        if source.starts_with("//") {
            source = source.split_once('\n').map(|t| t.1).unwrap_or("");
            continue;
        }
        let b = source.as_bytes()[0];
        let len = if b.is_ascii_alphanumeric() || b == b'_' {
            source.bytes().take_while(|c| c.is_ascii_alphanumeric() || *c == b'_').count()
        } else if ["->", "=>", "==", "!=", "<=", ">=", "&&", "||", "<<", ">>"].iter().any(|t| source.starts_with(t)) {
            2
        } else {
            ensure!(b"@.(),:;{}!=~<>&|^+-".contains(&b), "unsupported syntax at {:?}", source.chars().take(20).collect::<String>());
            1
        };
        out.push(&source[..len]);
        ensure!(out.len() <= 1024, "definition over 1024 tokens");
        source = &source[len..];
    }
    Ok(out)
}

// Keep the portable claim stable across formatting and comment edits.
fn spelling(tokens: &[&str]) -> String {
    let mut s = String::new();
    let mut prev = "";
    for &token in tokens {
        let method = token == "(" && prev.starts_with(|c: char| c.is_ascii_alphabetic()) && prev != "requires";
        if !prev.is_empty() && !matches!(token, "." | ")" | "," | ":") && !matches!(prev, "." | "(") && !method {
            s.push(' ');
        }
        s.push_str(token);
        prev = token;
    }
    s
}

struct Reader<'a> {
    ts: Vec<&'a str>,
    pos: usize,
    vars: Vec<(&'a str, u8)>,
    depth: usize,
}

impl<'a> Reader<'a> {
    fn peek(&self) -> &'a str {
        self.ts.get(self.pos).copied().unwrap_or("")
    }
    fn take(&mut self) -> Result<&'a str> {
        let s = self.peek();
        ensure!(!s.is_empty(), "unexpected end of declaration");
        self.pos += 1;
        Ok(s)
    }
    fn eat(&mut self, s: &str) -> bool {
        if self.peek() != s {
            return false;
        }
        self.pos += 1;
        true
    }
    fn need(&mut self, s: &str) -> Result<()> {
        ensure!(self.eat(s), "expected {s:?}, found {:?}", self.peek());
        Ok(())
    }
    fn ident(&mut self) -> Result<&'a str> {
        let s = self.take()?;
        ensure!(s.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_') && s != "_", "expected a name, found {s:?}");
        Ok(s)
    }
    fn bind(&mut self, s: &'a str, w: u8) -> Result<()> {
        ensure!(!self.vars.iter().any(|(k, _)| *k == s), "shadowed binding {s}");
        self.vars.push((s, w));
        Ok(())
    }
    fn expr(&mut self, min: u8) -> Result<Expr> {
        self.depth += 1;
        ensure!(self.depth <= 64, "expression nesting is too deep");
        let mut a = self.atom()?;
        while self.eat(".") {
            let method = self.ident()?;
            self.need("(")?;
            if let Some(dest) = method.strip_prefix("to_") {
                let w = ty(dest)?;
                ensure!(a.width > 1 && w > 1, "cast must be between unsigned words of known width");
                a = Expr { width: w, kind: Kind::Unary("cast".into(), Box::new(a)) };
            } else if matches!(method, "wrapping_add" | "wrapping_sub") {
                a = a.binary(method, self.expr(1)?)?;
            } else {
                bail!("unsupported method {method}")
            }
            self.need(")")?;
        }
        while prec(self.peek()) >= min {
            let op = self.take()?;
            let b = self.expr(prec(op) + 1)?;
            a = a.binary(op, b)?;
        }
        self.depth -= 1;
        Ok(a)
    }

    fn atom(&mut self) -> Result<Expr> {
        let t = self.take()?;
        Ok(match t {
            "(" => {
                let a = self.expr(1)?;
                self.need(")")?;
                a
            }
            "!" | "~" => {
                let a = self.expr(9)?;
                ensure!(if t == "!" { a.width == 1 } else { a.width > 1 }, "unsupported unary operand");
                Expr { width: a.width, kind: Kind::Unary(t.into(), Box::new(a)) }
            }
            "if" => {
                let c = self.expr(1)?.resolve(1)?;
                let a = self.block()?;
                self.need("else")?;
                let b = if self.peek() == "if" { self.expr(9)? } else { self.block()? };
                let w = a.width.max(b.width);
                let (a, b) = if w == 0 { (a, b) } else { (a.resolve(w)?, b.resolve(w)?) };
                Expr { width: w, kind: Kind::If(Box::new(c), Box::new(a), Box::new(b)) }
            }
            "true" | "false" => Expr { width: 1, kind: Kind::Lit(u64::from(t == "true")) },
            _ if t.as_bytes()[0].is_ascii_digit() => numeral(t)?,
            _ => {
                let index = self.vars.iter().position(|&(k, _)| k == t).with_context(|| format!("unsupported expression or nonlocal name {t:?}"))?;
                Expr { width: self.vars[index].1, kind: Kind::Var(index) }
            }
        })
    }

    fn block(&mut self) -> Result<Expr> {
        self.need("{")?;
        let prev = self.vars.len();
        let mut lets = vec![];
        while self.eat("let") {
            let name = self.ident()?;
            let annotation = if self.eat(":") { Some(ty(self.take()?)?) } else { None };
            self.need("=")?;
            let init = self.expr(1)?;
            let w = annotation.unwrap_or(init.width);
            lets.push(init.resolve(w)?);
            self.bind(name, w)?;
            self.eat(";");
            ensure!(lets.len() <= 32, "too many let bindings");
        }
        let mut value = self.expr(1)?;
        self.need("}")?;
        self.vars.truncate(prev);
        for init in lets.into_iter().rev() {
            value = Expr { width: value.width, kind: Kind::Let(Box::new(init), Box::new(value)) };
        }
        Ok(value)
    }
}
pub fn parse(name: &str, text: &str) -> Result<Function> {
    let mut r = Reader { ts: tokens(text)?, pos: 0, vars: vec![], depth: 0 };
    let mut path = Vec::new();
    if r.eat("namespace") {
        path.push(r.ident()?);
        while r.eat(".") {
            path.push(r.ident()?);
        }
        r.need(";")?;
    }
    while r.eat("@") {
        r.need("inline")?;
    }
    let head = r.pos;
    if !r.eat("pub") {
        r.eat("priv");
    }
    r.need("fn")?;
    let short = r.ident()?;
    path.push(short);
    ensure!(path.join(".") == name, "unexpected binding for {name}");
    r.need("(")?;
    let mut args = vec![];
    while !r.eat(")") {
        let nm = r.ident()?;
        r.need(":")?;
        let w = ty(r.take()?)?;
        r.bind(nm, w)?;
        args.push((nm.to_owned(), w));
        if !r.eat(",") {
            r.need(")")?;
            break;
        }
    }
    ensure!(args.len() <= 12 && args.iter().map(|(_, w)| usize::from(*w)).sum::<usize>() <= 256, "too many input bits");
    r.need("->")?;
    let ret = ty(r.take()?)?;
    let signature = spelling(&r.ts[head..r.pos]);
    let start = r.pos;
    let pre = if r.eat("requires") { Some(r.expr(1)?.resolve(1)?) } else { None };
    let requires = spelling(&r.ts[start..r.pos]);
    let start = r.pos;
    let post = if r.eat("ensures") {
        r.need("{")?;
        let result = r.ident()?;
        r.bind(result, ret)?;
        r.need("=>")?;
        let e = r.expr(1)?.resolve(1)?;
        r.need("}")?;
        r.vars.pop();
        Some(e)
    } else {
        None
    };
    let ensures = spelling(&r.ts[start..r.pos]);
    let body = r.block()?.resolve(ret)?;
    ensure!(r.pos == r.ts.len(), "trailing tokens after {name}");
    Ok(Function { name: short.to_owned(), signature, args, ret, requires, ensures, pre, post, body })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_assumptions_about_skipped_code() {
        let base = "namespace test; pub fn f(x: u64) -> u64";
        for s in [
            "{ x } trailing",
            "{ x + 1 } { x }",
            "{ x.abs() }",
            "{ x / 2 }",
            "{ return x }",
            "{ f(x) }",
            "{ x + 1u32 }",
            "{ if true { x } else { bad() } }",
            "{ let x = 0u64 x }",
            "{ let y = 1 x + y }",
            "ensures { y => y } { x }",
            "{ x /* z */ }",
        ] {
            assert!(parse("test.f", &format!("{base} {s}")).is_err(), "{s}");
        }
        assert!(parse("test.g", &format!("{base} {{ x }}")).is_err());
        assert!(parse("test.f", "namespace test; @overflow(wrap) fn f(x:u64)->u64{x+1}").is_err());
    }
    #[test]
    fn grouping_and_clauses() {
        let f = parse(
            "ns.f",
            "namespace ns; // fn nope
            @inline pub fn f(x:u32,y:u32)->u64 requires x!=0
                ensures { k => (k>>32)==x.to_u64() && (k & 0xffff_ffff)==y.to_u64() }
            { let z=x.to_u64() << 32
              z | y.to_u64() }",
        )
        .unwrap();
        assert!(matches!(f.post.unwrap().kind,Kind::Binary(ref op,_,_) if op=="&&"));
        assert!(matches!(f.body.kind, Kind::Let(..)));
        assert!(matches!(parse("f","fn f(a:u64)->u64 { a+1 << 3 | 5u64 & 6 }").unwrap().body.kind,Kind::Binary(ref op,_,_) if op=="|"));
    }
}
