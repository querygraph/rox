//! Parse definitions returned by "blood show". A successful Blood check
//! comes first. A name that isn't local stands for a constant or a free
//! function of the package, read from its own definition and put in its
//! place. Never guess the meaning of a type, method, attribute or effect.
use anyhow::{Context, Result, bail, ensure};
use std::collections::{BTreeMap, BTreeSet};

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
    /// The definitions that the two clauses refer to, directly or not. Part of what the contract means.
    pub meaning: Vec<String>,
    /// Which definition refers to which. Blood has to confirm each pair.
    pub edges: BTreeSet<(String, String)>,
    /// Whether a called function has a contract of its own.
    pub obliged: bool,
}

#[derive(Debug)]
pub struct Expr {
    pub width: u8, // 1 is bool. Zero is an integer without a type during parsing.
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
    /// Trap unless the first holds. The value is the second.
    Assert(Box<Expr>, Box<Expr>),
}

/// The text of each definition that was asked for, or why there is none.
pub type Known = BTreeMap<String, Result<String, String>>;

/// The parser needs this definition before it can go on.
#[derive(Debug)]
pub struct Needs(pub String);

impl std::fmt::Display for Needs {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "the definition of {} wasn't read", self.0)
    }
}
impl std::error::Error for Needs {}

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

// Blood's order, loosest first. Zero is no binary operator.
fn prec(op: &str) -> u8 {
    match op {
        "||" => 1,
        "&&" => 2,
        "==" | "!=" => 3,
        "<" | ">" | "<=" | ">=" => 4,
        "|" => 5,
        "^" => 6,
        "&" => 7,
        "<<" | ">>" => 8,
        "+" | "-" => 9,
        "*" | "/" | "%" => 10,
        _ => 0,
    }
}
const PREFIX: u8 = 11;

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

/// A character literal is an integer without a type, like a numeral.
fn character(token: &str) -> Result<Expr> {
    let value = match token.trim_start_matches('\'').strip_suffix('\'').context("unclosed character")? {
        r"\n" => 10,
        r"\r" => 13,
        r"\t" => 9,
        r"\\" => 92,
        s => match s.as_bytes() {
            [b @ b' '..=b'~'] if *b != b'\\' => *b,
            _ => bail!("unsupported character {token}"),
        },
    };
    Ok(Expr { width: 0, kind: Kind::Lit(value.into()) })
}

impl Expr {
    fn bind(init: Self, body: Self) -> Self {
        Expr { width: body.width, kind: Kind::Let(Box::new(init), Box::new(body)) }
    }

    fn assert(condition: Self, body: Self) -> Self {
        Expr { width: body.width, kind: Kind::Assert(Box::new(condition), Box::new(body)) }
    }

    fn choose(c: Self, a: Self, b: Self) -> Result<Self> {
        let w = a.width.max(b.width);
        let (a, b) = if w == 0 { (a, b) } else { (a.resolve(w)?, b.resolve(w)?) };
        Ok(Expr { width: w, kind: Kind::If(Box::new(c), Box::new(a), Box::new(b)) })
    }

    fn resolve(mut self, w: u8) -> Result<Self> {
        ensure!(w != 0, "ambiguous integer width, add a type suffix");
        if self.width == 0 {
            ensure!(w > 1, "expected a Boolean expression");
            let sub = |e: Box<Expr>| e.resolve(w).map(Box::new);
            self.kind = match self.kind {
                Kind::Lit(x) => {
                    ensure!(x <= u64::MAX >> (64 - w), "literal is outside u{w}");
                    Kind::Lit(x)
                }
                Kind::If(c, a, b) => Kind::If(c, sub(a)?, sub(b)?),
                Kind::Let(v, b) => Kind::Let(v, sub(b)?),
                Kind::Assert(c, b) => Kind::Assert(c, sub(b)?),
                Kind::Binary(op, a, b) => {
                    // Only a shift can have a count with a type of its own.
                    let b = if b.width == 0 { sub(b)? } else { b };
                    ensure!(b.width <= w, "unsupported shift count type");
                    Kind::Binary(op, sub(a)?, b)
                }
                _ => bail!("untyped expression"),
            };
            self.width = w;
        }
        ensure!(self.width == w, "inconsistent widths, expected {w} bits, got {}", self.width);
        Ok(self)
    }

    fn binary(self, op: &str, rhs: Self) -> Result<Self> {
        let make = |width, op: &str, a, b| Expr { width, kind: Kind::Binary(op.into(), Box::new(a), Box::new(b)) };
        if matches!(op, "<<" | ">>") {
            // Blood can widen a smaller unsigned count. Never infer the
            // shifted word's width from the count or truncate a count.
            let width = self.width;
            ensure!(width != 1 && rhs.width != 1, "a shift needs a word and a count");
            if width == 0 {
                return Ok(make(0, op, self, rhs));
            }
            let rhs = if rhs.width == 0 { rhs.resolve(width)? } else { rhs };
            ensure!(rhs.width <= width, "unsupported shift count type");
            return Ok(make(width, op, self, rhs));
        }
        let w = self.width.max(rhs.width);
        if matches!(op, "&&" | "||") {
            ensure!(w == 1, "logical operands must be Boolean");
        } else if !matches!(op, "==" | "!=") {
            ensure!(w != 1, "{op} requires an unsigned word");
        }
        if matches!(prec(op), 3 | 4) {
            // A comparison fills the narrower word with zeros.
            let wide = |e: Self| if e.width > 1 && e.width < w { Expr { width: w, kind: Kind::Unary("cast".into(), Box::new(e)) } } else { e };
            return Ok(make(1, op, wide(self).resolve(w)?, wide(rhs).resolve(w)?));
        }
        if matches!(op, "/" | "%") {
            // Neither can trap for a power of two. Other divisors have no model yet.
            let Kind::Lit(n) = rhs.kind else { bail!("{op} needs a power of two as its divisor") };
            ensure!(n.is_power_of_two(), "{op} needs a power of two as its divisor");
            // The divisor itself has to fit the word.
            let by = |n| Expr { width: 0, kind: Kind::Lit(n) };
            if w > 1 {
                by(n).resolve(w)?;
                ensure!(rhs.width == 0 || rhs.width == w, "inconsistent widths at {op}");
            }
            let a = if w == 0 { self } else { self.resolve(w)? };
            return if op == "/" { a.binary(">>", by(n.trailing_zeros().into())) } else { a.binary("&", by(n - 1)) };
        }
        if w == 0 {
            return Ok(make(0, op, self, rhs));
        }
        let (a, b) = (self.resolve(w)?, rhs.resolve(w)?);
        Ok(make(w, op, a, b))
    }
}

/// The value of an expression, or nothing if it traps. Box evaluates constants with it.
fn run(e: &Expr, env: &mut Vec<u64>) -> Option<u64> {
    let mask = u64::MAX >> (64 - e.width);
    Some(match &e.kind {
        Kind::Lit(x) => *x,
        Kind::Var(i) => env[*i],
        Kind::Unary(op, x) => {
            let x = run(x, env)?;
            (if op == "cast" { x } else { !x }) & mask
        }
        Kind::If(c, a, b) => {
            if run(c, env)? == 1 {
                run(a, env)?
            } else {
                run(b, env)?
            }
        }
        Kind::Let(init, body) => {
            let init = run(init, env)?;
            env.push(init);
            let value = run(body, env);
            env.pop();
            value?
        }
        Kind::Assert(c, body) => {
            if run(c, env)? == 0 {
                return None;
            }
            run(body, env)?
        }
        Kind::Binary(op, a, b) => {
            let x = run(a, env)?;
            if op == "&&" && x == 0 || op == "||" && x == 1 {
                return Some(x);
            }
            let y = run(b, env)?;
            let fits = |v: u128| (v <= u128::from(mask)).then_some(v as u64);
            match op.as_str() {
                "+" => fits(u128::from(x) + u128::from(y))?,
                "*" => fits(u128::from(x) * u128::from(y))?,
                "-" => x.checked_sub(y)?,
                "wrapping_add" => x.wrapping_add(y) & mask,
                "wrapping_sub" => x.wrapping_sub(y) & mask,
                "wrapping_mul" => x.wrapping_mul(y) & mask,
                "<<" if y < u64::from(e.width) => (x << y) & mask,
                ">>" if y < u64::from(e.width) => x >> y,
                "<<" | ">>" => return None,
                "&" | "&&" => x & y,
                "|" | "||" => x | y,
                "^" => x ^ y,
                "==" => u64::from(x == y),
                "!=" => u64::from(x != y),
                "<" => u64::from(x < y),
                "<=" => u64::from(x <= y),
                ">" => u64::from(x > y),
                ">=" => u64::from(x >= y),
                _ => return None,
            }
        }
    })
}

const LONG: [&str; 20] = ["<<=", ">>=", "->", "=>", "==", "!=", "<=", ">=", "&&", "||", "<<", ">>", "+=", "-=", "*=", "/=", "%=", "|=", "&=", "^="];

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
        } else if b == b'\'' {
            let inside = if source[1..].starts_with('\\') { 2 } else { 1 };
            ensure!(source.as_bytes().get(1 + inside) == Some(&b'\'') && source.is_char_boundary(1 + inside), "unsupported character");
            2 + inside
        } else if let Some(t) = LONG.iter().find(|t| source.starts_with(**t)) {
            t.len()
        } else {
            ensure!(b"@.(),:;{}!=~<>&|^+-*/%".contains(&b), "unsupported syntax at {:?}", source.chars().take(20).collect::<String>());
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

/// What all the definitions of one claim share.
struct Shared<'a> {
    known: &'a Known,
    /// The definitions that are being read, outermost first.
    open: Vec<String>,
    used: BTreeMap<String, String>,
    edges: BTreeSet<(String, String)>,
    obliged: bool,
    depth: usize,
    /// Code after a branch is read once for each arm, so bound the total.
    steps: usize,
}

#[derive(Clone)]
struct Frame {
    names: usize,
    /// Where the code goes on. Without it the block gives the value.
    resume: Option<usize>,
}

struct Reader<'a, 's> {
    shared: &'s mut Shared<'a>,
    space: String,
    ts: Vec<&'a str>,
    pos: usize,
    /// Each name with the slot of its present value. An assignment takes a new slot.
    names: Vec<(&'a str, usize, u8)>,
    slots: usize,
    frames: Vec<Frame>,
    /// Names before this one can't be assigned here, since the change would be lost.
    fence: usize,
    /// The type of the function, where a return can stand.
    ret: Option<u8>,
}

/// One definition, with its parameters in the slots from `base` on.
struct Read {
    short: String,
    signature: String,
    args: Vec<(String, u8)>,
    ret: u8,
    requires: String,
    ensures: String,
    pre: Option<Expr>,
    post: Option<Expr>,
    body: Expr,
    meaning: Vec<String>,
}

impl<'a, 's> Reader<'a, 's> {
    fn open(shared: &'s mut Shared<'a>, name: &str, text: &'a str, slots: usize) -> Result<Self> {
        let space = name.rsplit_once('.').map_or("", |(space, _)| space).to_owned();
        let mut r = Reader { shared, space, ts: tokens(text)?, pos: 0, names: vec![], slots, frames: vec![], fence: 0, ret: None };
        let mut path = Vec::new();
        if r.eat("namespace") {
            path.push(r.ident()?);
            while r.eat(".") {
                path.push(r.ident()?);
            }
            r.need(";")?;
        }
        ensure!(path.join(".") == r.space, "unexpected namespace for {name}");
        Ok(r)
    }

    fn peek(&self) -> &'a str {
        self.ahead(0)
    }
    fn ahead(&self, n: usize) -> &'a str {
        self.ts.get(self.pos + n).copied().unwrap_or("")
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
    fn slot(&mut self) -> usize {
        self.slots += 1;
        self.slots - 1
    }
    fn bind(&mut self, s: &'a str, w: u8) -> Result<()> {
        ensure!(!self.names.iter().any(|(k, ..)| *k == s), "shadowed binding {s}");
        let slot = self.slot();
        self.names.push((s, slot, w));
        Ok(())
    }
    fn deeper(&mut self) -> Result<()> {
        self.shared.depth += 1;
        self.shared.steps += 1;
        ensure!(self.shared.depth <= 96, "the definition is nested too deeply");
        ensure!(self.shared.steps <= 20_000, "the definition has too many paths");
        Ok(())
    }

    fn expr(&mut self, min: u8) -> Result<Expr> {
        self.deeper()?;
        let mut a = self.atom()?;
        while self.eat(".") {
            let method = self.ident()?;
            self.need("(")?;
            if let Some(dest) = method.strip_prefix("to_") {
                let w = ty(dest)?;
                ensure!(a.width > 1 && w > 1, "cast must be between unsigned words of known width");
                a = Expr { width: w, kind: Kind::Unary("cast".into(), Box::new(a)) };
            } else if matches!(method, "wrapping_add" | "wrapping_sub" | "wrapping_mul") {
                ensure!(a.width > 1, "{method} needs a word of known width");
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
        self.shared.depth -= 1;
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
                let a = self.expr(PREFIX)?;
                ensure!(if t == "!" { a.width == 1 } else { a.width > 1 }, "unsupported unary operand");
                Expr { width: a.width, kind: Kind::Unary(t.into(), Box::new(a)) }
            }
            "if" => {
                let c = self.expr(1)?.resolve(1)?;
                let a = self.inner()?;
                self.need("else")?;
                self.deeper()?;
                let b = if self.peek() == "if" { self.atom()? } else { self.inner()? };
                self.shared.depth -= 1;
                Expr::choose(c, a, b)?
            }
            "true" | "false" => Expr { width: 1, kind: Kind::Lit(u64::from(t == "true")) },
            _ if t.as_bytes()[0].is_ascii_digit() => numeral(t)?,
            _ if t.starts_with('\'') => character(t)?,
            _ => match self.names.iter().find(|(k, ..)| *k == t) {
                Some(&(_, slot, width)) => Expr { width, kind: Kind::Var(slot) },
                None => {
                    ensure!(t.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_'), "unsupported expression at {t:?}");
                    self.outside(t)?
                }
            },
        })
    }

    /// A name of the package: its own namespace first, then a full path to a function.
    fn outside(&mut self, t: &'a str) -> Result<Expr> {
        let near = if self.space.is_empty() { t.to_owned() } else { format!("{}.{t}", self.space) };
        let mut found = self.lookup(&near);
        let mut name = near;
        if found.as_ref().is_err_and(|e| !e.is::<Needs>()) && self.peek() == "." {
            let mut path = t.to_owned();
            while self.eat(".") {
                path = format!("{path}.{}", self.ident()?);
            }
            ensure!(self.peek() == "(", "unsupported expression {path}");
            found = self.lookup(&path);
            name = path;
        }
        let text = found?;
        let from = self.shared.open.last().context("no open definition")?.clone();
        ensure!(!self.shared.open.contains(&name), "{name} calls itself");
        ensure!(self.shared.open.len() < 16, "calls are nested too deeply");
        self.shared.edges.insert((from, name.clone()));
        self.shared.open.push(name.clone());
        let base = self.slots;
        let value = if self.peek() == "(" {
            let read = definition(self.shared, &name, text, base)?;
            // The arguments still belong to the caller.
            let callee = self.shared.open.pop();
            self.need("(")?;
            let mut given = vec![];
            for (i, (_, w)) in read.args.iter().enumerate() {
                if i > 0 {
                    self.need(",")?;
                }
                given.push(self.expr(1)?.resolve(*w)?);
                self.slot();
            }
            self.eat(",");
            self.need(")")?;
            self.shared.open.extend(callee);
            self.shared.obliged |= read.pre.is_some() || read.post.is_some();
            // The result has the slot after the parameters.
            let mut value = read.body;
            if let Some(post) = read.post {
                let result = Expr { width: read.ret, kind: Kind::Var(base + read.args.len()) };
                value = Expr::bind(value, Expr::assert(post, result));
            }
            if let Some(pre) = read.pre {
                value = Expr::assert(pre, value);
            }
            given.into_iter().rev().fold(value, |body, init| Expr::bind(init, body))
        } else {
            // A constant sees no names from here, so its own slots start at zero.
            let mut r = Reader::open(self.shared, &name, text, 0)?;
            let head = r.pos;
            if !r.eat("pub") {
                r.eat("priv");
            }
            ensure!(r.eat("const"), "{name} isn't a constant or a call");
            ensure!(r.ident()? == t, "unexpected binding for {name}");
            r.need(":")?;
            let w = ty(r.take()?)?;
            r.need("=")?;
            let value = r.expr(1)?.resolve(w)?;
            ensure!(r.pos == r.ts.len(), "trailing tokens after {name}");
            // The bits decide, so a product or a quotient by a constant has a short proof.
            let n = run(&value, &mut vec![]).with_context(|| format!("{name} has no value"))?;
            let value = Expr { width: w, kind: Kind::Lit(n) };
            let text = format!("{name}: {}", spelling(&r.ts[head..]));
            self.shared.used.insert(name, text);
            value
        };
        self.shared.open.pop();
        self.slots = base;
        Ok(value)
    }

    fn lookup(&self, name: &str) -> Result<&'a str> {
        match self.shared.known.get(name) {
            None => Err(Needs(name.to_owned()).into()),
            Some(Ok(text)) => Ok(text),
            Some(Err(why)) => bail!("unsupported expression or nonlocal name {name}: {why}"),
        }
    }

    /// The position of the brace that closes the one at `at`.
    fn close(&self, at: usize) -> Result<usize> {
        ensure!(self.ts.get(at) == Some(&"{"), "expected a block");
        let mut level = 0usize;
        for (i, t) in self.ts.iter().enumerate().skip(at) {
            match *t {
                "{" => level += 1,
                "}" => level -= 1,
                _ => {}
            }
            if level == 0 {
                return Ok(i);
            }
        }
        bail!("unclosed block")
    }

    /// A block inside an expression. It can't return or change a name outside.
    fn inner(&mut self) -> Result<Expr> {
        let ret = self.ret.take();
        let fence = std::mem::replace(&mut self.fence, self.names.len());
        let value = self.region()?;
        self.fence = fence;
        self.ret = ret;
        Ok(value)
    }

    fn region(&mut self) -> Result<Expr> {
        let end = self.close(self.pos)?;
        let (names, slots) = (self.names.clone(), self.slots);
        let frames = std::mem::take(&mut self.frames);
        let value = self.arm(None)?;
        self.frames = frames;
        self.names = names;
        self.slots = slots;
        self.pos = end + 1;
        Ok(value)
    }

    fn arm(&mut self, resume: Option<usize>) -> Result<Expr> {
        self.need("{")?;
        self.frames.push(Frame { names: self.names.len(), resume });
        self.run()
    }

    /// Everything from here to the end of the region, as one expression.
    fn run(&mut self) -> Result<Expr> {
        self.deeper()?;
        let assigned = |op: &str| op == "=" || (op.len() > 1 && op.ends_with('=') && prec(&op[..op.len() - 1]) >= 5);
        let value = match self.peek() {
            "}" => {
                let frame = self.frames.pop().context("unexpected end of a block")?;
                self.pos = frame.resume.context("a block without a value")?;
                self.names.truncate(frame.names);
                self.run()?
            }
            "let" => {
                self.pos += 1;
                let name = self.ident()?;
                let annotation = if self.eat(":") { Some(ty(self.take()?)?) } else { None };
                self.need("=")?;
                let init = self.expr(1)?;
                let w = annotation.unwrap_or(init.width);
                let init = init.resolve(w)?;
                self.bind(name, w)?;
                self.eat(";");
                Expr::bind(init, self.run()?)
            }
            "return" => {
                self.pos += 1;
                let ret = self.ret.context("unsupported return inside an expression")?;
                let value = self.expr(1)?.resolve(ret)?;
                self.eat(";");
                ensure!(self.peek() == "}", "code after a return");
                value
            }
            "if" => {
                let after = self.after(self.pos)?;
                let last = self.ts.get(after) == Some(&"}") && self.frames.last().is_some_and(|f| f.resume.is_none());
                self.branch(if last { None } else { Some(after) })?
            }
            name if assigned(self.ahead(1)) => {
                let index = self.names.iter().position(|(k, ..)| *k == name).with_context(|| format!("unsupported assignment to {name}"))?;
                ensure!(index >= self.fence, "unsupported assignment to {name} inside an expression");
                let (_, slot, width) = self.names[index];
                self.pos += 1;
                let op = self.take()?;
                let mut value = self.expr(1)?;
                if op != "=" {
                    value = Expr { width, kind: Kind::Var(slot) }.binary(&op[..op.len() - 1], value)?;
                }
                let value = value.resolve(width)?;
                self.names[index].1 = self.slot();
                self.eat(";");
                Expr::bind(value, self.run()?)
            }
            _ => {
                let value = self.expr(1)?;
                ensure!(self.peek() == "}", "expected the end of a block, found {:?}", self.peek());
                ensure!(self.frames.last().is_some_and(|f| f.resume.is_none()), "unsupported value of a statement");
                value
            }
        };
        self.shared.depth -= 1;
        Ok(value)
    }

    /// The position after a whole if with all its arms.
    fn after(&self, mut at: usize) -> Result<usize> {
        loop {
            at += 1;
            let mut level = 0i32;
            while level > 0 || self.ts.get(at) != Some(&"{") {
                match self.ts.get(at).copied() {
                    Some("(") => level += 1,
                    Some(")") => level -= 1,
                    Some("if" | "match") if level == 0 => bail!("unsupported condition"),
                    None => bail!("unclosed condition"),
                    _ => {}
                }
                at += 1;
            }
            at = self.close(at)? + 1;
            if self.ts.get(at) != Some(&"else") {
                return Ok(at);
            }
            at += 1;
            if self.ts.get(at) != Some(&"if") {
                return Ok(self.close(at)? + 1);
            }
        }
    }

    /// Each arm goes on with the code after the whole if, unless it returns.
    fn branch(&mut self, resume: Option<usize>) -> Result<Expr> {
        self.deeper()?;
        self.need("if")?;
        let c = self.expr(1)?.resolve(1)?;
        let end = self.close(self.pos)?;
        let (names, frames, slots) = (self.names.clone(), self.frames.clone(), self.slots);
        let a = self.arm(resume)?;
        self.names = names.clone();
        self.frames = frames.clone();
        self.slots = slots;
        self.pos = end + 1;
        let b = if self.eat("else") {
            if self.peek() == "if" { self.branch(resume)? } else { self.arm(resume)? }
        } else {
            ensure!(resume.is_some(), "an if without else has no value");
            self.run()?
        };
        self.names = names;
        self.frames = frames;
        self.slots = slots;
        self.shared.depth -= 1;
        Expr::choose(c, a, b)
    }
}

fn definition<'a>(shared: &mut Shared<'a>, name: &str, text: &'a str, base: usize) -> Result<Read> {
    let mut r = Reader::open(shared, name, text, base)?;
    while r.eat("@") {
        r.need("inline")?;
        if r.eat("(") {
            ensure!(matches!(r.take()?, "always" | "never"), "unsupported attribute");
            r.need(")")?;
        }
    }
    let head = r.pos;
    if !r.eat("pub") {
        r.eat("priv");
    }
    r.need("fn")?;
    let short = r.ident()?;
    ensure!(name.rsplit('.').next() == Some(short), "unexpected binding for {name}");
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
        let (names, slots) = (r.names.len(), r.slots);
        let result = r.ident()?;
        r.bind(result, ret)?;
        r.need("=>")?;
        let e = r.expr(1)?.resolve(1)?;
        r.need("}")?;
        r.names.truncate(names);
        r.slots = slots;
        Some(e)
    } else {
        None
    };
    let ensures = spelling(&r.ts[start..r.pos]);
    let meaning = r.shared.used.values().cloned().collect();
    r.ret = Some(ret);
    let body = r.region()?.resolve(ret)?;
    ensure!(r.pos == r.ts.len(), "trailing tokens after {name}");
    let whole = format!("{name}: {}", spelling(&r.ts[head..]));
    r.shared.used.insert(name.to_owned(), whole);
    Ok(Read { short: short.to_owned(), signature, args, ret, requires, ensures, pre, post, body, meaning })
}

/// Read a function, with every definition of the package that it refers to.
/// The error is `Needs` as long as `known` lacks one of them.
pub fn read(name: &str, text: &str, known: &Known) -> Result<Function> {
    let mut shared = Shared { known, open: vec![name.to_owned()], used: BTreeMap::new(), edges: BTreeSet::new(), obliged: false, depth: 0, steps: 0 };
    let Read { short, signature, args, ret, requires, ensures, pre, post, body, meaning } = definition(&mut shared, name, text, 0)?;
    Ok(Function { name: short, signature, args, ret, requires, ensures, pre, post, body, meaning, edges: shared.edges, obliged: shared.obliged })
}

#[cfg(test)]
pub fn parse(name: &str, text: &str) -> Result<Function> {
    read(name, text, &Known::new())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn known(items: &[(&str, &str)]) -> Known {
        items.iter().map(|(name, text)| (format!("ns.{name}"), Ok(format!("namespace ns;\n\n{text}")))).collect()
    }

    fn value(f: &Function, args: &[u64]) -> Option<u64> {
        run(&f.body, &mut args.to_vec())
    }

    #[test]
    fn no_assumptions_about_skipped_code() {
        let base = "namespace test; pub fn f(x: u64) -> u64";
        for s in [
            "{ x } trailing",
            "{ x + 1 } { x }",
            "{ x.abs() }",
            "{ x / 3 }",
            "{ x / 0 }",
            "{ 8 / x }",
            "{ f(x) }",
            "{ g(x) }",
            "{ x + LIMIT }",
            "{ x + 1u32 }",
            "{ if true { x } else { bad() } }",
            "{ let x = 0u64 x }",
            "{ let y = 1 x + y }",
            "ensures { y => y } { x }",
            "{ x /* z */ }",
            "{ return x x }",
            "{ if x > 1 { return x } }",
            "{ if x > 1 { x } x }",
            "{ let y = if x > 1 { return x } else { 2 } y }",
            "{ let y = x let z = if x > 1 { y = 1 y } else { 2 } y + z }",
            "{ y = 1 x }",
            "{ let y = x y = 1u32 y }",
            "{ while x > 1 { } x }",
            "{ let y = x if y is 1 { return 1 } y }",
        ] {
            assert!(parse("test.f", &format!("{base} {s}")).is_err(), "{s}");
        }
        assert!(parse("test.g", &format!("{base} {{ x }}")).is_err());
        assert!(parse("other.f", &format!("{base} {{ x }}")).is_err());
        assert!(parse("test.f", "namespace test; @overflow(wrap) fn f(x:u64)->u64{x+1}").is_err());
        assert!(parse("test.f", "namespace test; @inline(maybe) fn f(x:u64)->u64{x}").is_err());
        assert!(parse("test.f", "namespace test; fn f(x:u64)->u64 fails { E } {x}").is_err());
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
        // Blood compares sizes before it compares for equality.
        assert!(matches!(parse("f","fn f(a:u8, b:u8)->bool { true == a < b }").unwrap().body.kind,Kind::Binary(ref op,_,_) if op=="=="));
        assert_eq!(value(&parse("f", "fn f(a:u8)->u8 { a - 2 * 3 % 4 }").unwrap(), &[9]), Some(7));
    }

    #[test]
    fn literals_and_widths() {
        let f = |s: &str| parse("f", s).unwrap();
        assert_eq!(value(&f("fn f(n:u32)->u64 { (1 << n) - 1 }"), &[40]), Some((1 << 40) - 1));
        assert_eq!(value(&f("fn f(i:u32, x:u64)->bool { i < x }"), &[7, 1 << 40]), Some(1));
        assert_eq!(value(&f("fn f(x:u64, i:u8)->bool { x == i }"), &[263, 7]), Some(0));
        let marks = f(r"fn f(c:u8)->bool { c == '}' || c == ' ' || c == '\n' || c == '\\' || c >= 'a' && c <= 'c' }");
        for c in 0..=255u8 {
            assert_eq!(value(&marks, &[c.into()]), Some(matches!(c, b'}' | b' ' | b'\n' | b'\\' | b'a'..=b'c').into()), "{c}");
        }
        for bad in ["fn f(c:u8)->bool { c == 'ab' }", "fn f(c:u8)->bool { c == 'é' }", "fn f(c:u8)->bool { c == 'a }", r"fn f(c:u8)->bool { c == '\q' }"] {
            assert!(parse("f", bad).is_err(), "{bad}");
        }
        assert!(parse("f", "fn f(n:u64)->u32 { 1 << n }").is_err());
        assert!(parse("f", "fn f(b:bool)->bool { b == 1 }").is_err());
        assert!(parse("f", "fn f(b:bool, x:u8)->bool { b == x }").is_err());
        assert!(parse("f", "fn f(x:u8)->u8 { x / 256 }").is_err());
    }

    #[test]
    fn statements() {
        let f = parse(
            "f",
            "fn f(x:u8, y:u8)->u8 {
                if x == 0 { return y }
                let a = x
                let n: u8 = 0
                if y > 100 { a -= 1; n = 5 } else if y > 50 { let t = a a = t ^ 3 } else { if y == 7 { return 9 } n += 2 }
                n |= 64
                if a < y { a } else { n }
            }",
        )
        .unwrap();
        for x in 0..=255u8 {
            for y in 0..=255u8 {
                let expected = (|| {
                    if x == 0 {
                        return y;
                    }
                    let (mut a, mut n) = (x, 0);
                    if y > 100 {
                        a -= 1;
                        n = 5;
                    } else if y > 50 {
                        a ^= 3;
                    } else {
                        if y == 7 {
                            return 9;
                        }
                        n += 2;
                    }
                    n |= 64;
                    if a < y { a } else { n }
                })();
                assert_eq!(value(&f, &[x.into(), y.into()]), Some(expected.into()), "{x} {y}");
            }
        }
        // Every if doubles the paths.
        let many = "if x > 1 { n += 1 } ".repeat(40);
        assert!(parse("f", &format!("fn f(x:u8)->u8 {{ let n: u8 = 0 {many} n }}")).is_err());
    }

    #[test]
    fn constants_and_calls() {
        let known = known(&[
            ("LOW", "priv const LOW: u32 = (1 << 4) - 1"),
            ("MASK", "const MASK: u32 = LOW | 64 // two parts"),
            ("half", "@inline(always)\npriv fn half(x: u32, by: u32) -> u32 requires by < 4 ensures { r => r <= x } { let y = x >> by y }"),
            ("again", "fn again(x: u32) -> u32 { if x == 0 { 0 } else { back(x - 1) } }"),
            ("back", "fn back(x: u32) -> u32 { again(x) }"),
            ("CALLED", "const CALLED: u32 = half(LOW, 2)"),
            ("BROKEN", "const BROKEN: u32 = LOW - 16"),
        ]);
        let read = |s: &str| super::read("ns.f", &format!("namespace ns;\n{s}"), &known);
        let f = read(
            "fn f(y: u32, x: u32) -> u32 ensures { r => r <= MASK } { let t = x let u = half(t + half(y, 1), if y > 5 { 2 } else { 9 },) (u & MASK) ^ (t & LOW) }",
        )
        .unwrap();
        for y in 0..12 {
            for x in 0..200 {
                let expected = (y > 5).then(|| (((x + (y >> 1)) >> 2) & 79) ^ (x & 15));
                assert_eq!(value(&f, &[y, x]), expected);
            }
        }
        assert!(f.obliged);
        let edge = |a: &str, b: &str| (format!("ns.{a}"), format!("ns.{b}"));
        assert_eq!(f.edges, BTreeSet::from([edge("MASK", "LOW"), edge("f", "LOW"), edge("f", "MASK"), edge("f", "half")]));
        // Only what the clause names is part of its meaning.
        assert_eq!(f.meaning, ["ns.LOW: priv const LOW: u32 = (1 << 4) - 1", "ns.MASK: const MASK: u32 = LOW | 64"]);
        assert!(read("fn f(x: u32) -> u32 { again(x) }").unwrap_err().to_string().contains("calls itself"));
        assert!(read("fn f(x: u32) -> u32 { half(x) }").is_err());
        assert!(read("fn f(x: u32) -> u32 { half(x, 1, 2) }").is_err());
        assert!(read("fn f(x: u32) -> u32 { half }").is_err());
        assert!(read("fn f(x: u32) -> u32 { LOW(x) }").is_err());
        assert_eq!(read("fn f(x: u32) -> u32 { x + gone(x) }").unwrap_err().downcast::<Needs>().unwrap().0, "ns.gone");
        assert_eq!(value(&read("fn f(x: u32) -> u32 { let y = x y + CALLED }").unwrap(), &[1]), Some(4));
        assert!(read("fn f(x: u32) -> u32 { x + BROKEN }").unwrap_err().to_string().contains("no value"));
        // A parameter hides the constant of the same name.
        assert_eq!(value(&read("fn f(LOW: u32) -> u32 { LOW }").unwrap(), &[3]), Some(3));
        // The callee sees its own names, never the caller's.
        assert!(read("fn f(secret: u32) -> u32 { back(secret) }").is_err());
    }
}
