//! Parse definitions returned by "blood show". A successful Blood check
//! comes first. A name that isn't local stands for a constant, a type or a
//! free function of the package, read from its own definition and put in its
//! place. Never guess the meaning of a type, method, attribute or effect.
use crate::expr::{BOOL, Enum, Expr, Field, IS, Kind, PREFIX, Struct, TAG, Ty, prec, run};
use anyhow::{Context, Result, bail, ensure};
use std::{
    collections::{BTreeMap, BTreeSet},
    rc::Rc,
};

#[derive(Debug)]
pub struct Function {
    pub name: String,
    pub signature: String,
    pub params: Vec<(String, Ty)>,
    /// The parameters, if each is one word. A companion specification needs that.
    pub args: Vec<(String, u8)>,
    /// The width of the result. Zero if it is more than one word.
    pub ret: u8,
    pub requires: String,
    pub ensures: String,
    pub pre: Option<Expr>,
    pub post: Option<Expr>,
    pub body: Expr,
    /// The definitions that the signature and the two clauses refer to, directly or not. Part of what the contract means.
    pub meaning: Vec<String>,
    /// Which definition refers to which. Blood has to confirm each pair.
    pub edges: BTreeSet<(String, String)>,
    /// Whether a called function has a contract of its own.
    pub obliged: bool,
}

impl Function {
    /// Whether a specification in AnTT can stand beside it, with a word for each parameter.
    pub fn plain(&self) -> bool {
        self.ret > 0 && self.args.len() == self.params.len()
    }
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

fn width(token: &str) -> Option<u8> {
    Some(match token {
        "bool" => 1,
        "u8" => 8,
        "u16" => 16,
        "u32" => 32,
        "u64" => 64,
        _ => return None,
    })
}

fn numeral(token: &str) -> Result<Expr> {
    let (s, w) = if let Some((s, suffix)) = token.split_once('u') { (s, width(&format!("u{suffix}")).context("unsupported numeral")?) } else { (token, 0) };
    let (digits, radix) = if let Some(t) = s.strip_prefix("0x") {
        (t, 16)
    } else if let Some(t) = s.strip_prefix("0b") {
        (t, 2)
    } else {
        (s, 10)
    };
    let e = Expr::number(u64::from_str_radix(&digits.replace('_', ""), radix).with_context(|| format!("unrecognized numeral {token:?}"))?);
    if w == 0 { Ok(e) } else { e.resolve(&Ty::Word(w)) }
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
    Ok(Expr::number(value.into()))
}

const LONG: [&str; 20] = ["<<=", ">>=", "->", "=>", "==", "!=", "<=", ">=", "&&", "||", "<<", ">>", "+=", "-=", "*=", "/=", "%=", "|=", "&=", "^="];

/// The tokens, and whether each is the first on its line.
fn tokens(mut source: &str) -> Result<(Vec<&str>, Vec<bool>)> {
    let (mut out, mut first) = (Vec::new(), Vec::new());
    let mut fresh = true;
    while !source.is_empty() {
        let rest = source.trim_start_matches([' ', '\t', '\r', '\n']);
        fresh |= source[..source.len() - rest.len()].contains('\n');
        source = rest;
        if source.is_empty() {
            break;
        }
        if source.starts_with("//") {
            source = source.split_once('\n').map(|t| t.1).unwrap_or("");
            fresh = true;
            continue;
        }
        let b = source.as_bytes()[0];
        let len = if b.is_ascii_alphanumeric() || b == b'_' {
            let len = source.bytes().take_while(|c| c.is_ascii_alphanumeric() || *c == b'_').count();
            ensure!(source.as_bytes().get(len) != Some(&b'"'), "unsupported raw string");
            len
        } else if b == b'\'' {
            let inside = if source[1..].starts_with('\\') { 2 } else { 1 };
            ensure!(source.as_bytes().get(1 + inside) == Some(&b'\'') && source.is_char_boundary(1 + inside), "unsupported character");
            2 + inside
        } else if b == b'"' {
            // Only the default of a field that has no model can be a string.
            let len = source[1..].find('"').context("unclosed string")? + 2;
            ensure!(!source[..len].contains(['\\', '$', '\n']) && !source.starts_with("\"\"\""), "unsupported string");
            len
        } else if let Some(t) = LONG.iter().find(|t| source.starts_with(**t)) {
            t.len()
        } else {
            ensure!(b"@.(),:;{}[]!=~<>&|^+-*/%?".contains(&b), "unsupported syntax at {:?}", source.chars().take(20).collect::<String>());
            1
        };
        out.push(&source[..len]);
        first.push(std::mem::take(&mut fresh));
        ensure!(out.len() <= 2048, "definition over 2048 tokens");
        source = &source[len..];
    }
    Ok((out, first))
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
    types: BTreeMap<String, Ty>,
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

#[derive(Clone)]
struct Name<'a> {
    text: &'a str,
    /// The present value. An assignment takes a new slot.
    value: Expr,
    /// How many slots there were at that point.
    base: usize,
}

struct Reader<'a, 's> {
    shared: &'s mut Shared<'a>,
    space: String,
    ts: Vec<&'a str>,
    first: Vec<bool>,
    pos: usize,
    /// Whether the first half of a `>>` is read.
    half: bool,
    names: Vec<Name<'a>>,
    slots: usize,
    frames: Vec<Frame>,
    /// Names before this one can't be assigned here, since the change would be lost.
    fence: usize,
    /// The type of the function, where a return can stand.
    ret: Option<Ty>,
}

/// One definition, with its parameters in the slots from `base` on.
struct Read {
    short: String,
    signature: String,
    params: Vec<(String, Ty)>,
    ret: Ty,
    requires: String,
    ensures: String,
    pre: Option<Expr>,
    post: Option<Expr>,
    body: Expr,
    meaning: Vec<String>,
}

/// What a name outside the function stands for.
enum Outside {
    Value(Expr),
    Type(String, Ty),
}

fn is_name(t: &str) -> bool {
    t.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_') && t != "_"
}

fn both(a: Option<Expr>, b: Option<Expr>) -> Result<Option<Expr>> {
    Ok(match (a, b) {
        (Some(a), Some(b)) => Some(a.binary("&&", b)?),
        (a, b) => a.or(b),
    })
}

impl<'a, 's> Reader<'a, 's> {
    fn open(shared: &'s mut Shared<'a>, name: &str, text: &'a str, slots: usize) -> Result<Self> {
        let (ts, first) = tokens(text)?;
        let mut r = Reader { shared, space: String::new(), ts, first, pos: 0, half: false, names: vec![], slots, frames: vec![], fence: 0, ret: None };
        if r.eat("namespace") {
            r.space = r.path()?;
            r.need(";")?;
        }
        ensure!(r.space.is_empty() || name.strip_prefix(&r.space).is_some_and(|rest| rest.starts_with('.')), "unexpected namespace for {name}");
        Ok(r)
    }

    fn full(&self, short: &str) -> String {
        if self.space.is_empty() { short.to_owned() } else { format!("{}.{short}", self.space) }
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
        ensure!(is_name(s), "expected a name, found {s:?}");
        Ok(s)
    }
    fn path(&mut self) -> Result<String> {
        let mut path = self.ident()?.to_owned();
        while self.peek() == "." && is_name(self.ahead(1)) {
            self.pos += 1;
            path = format!("{path}.{}", self.ident()?);
        }
        Ok(path)
    }
    fn slot(&mut self) -> usize {
        self.slots += 1;
        self.slots - 1
    }
    fn name(&mut self, text: &'a str, value: Expr) -> Result<()> {
        ensure!(!self.names.iter().any(|n| n.text == text), "shadowed binding {text}");
        self.names.push(Name { text, value, base: self.slots });
        Ok(())
    }
    fn local_value(&self, n: &Name) -> Expr {
        n.value.clone().shift(n.base, self.slots - n.base)
    }
    fn bind(&mut self, s: &'a str, ty: Ty) -> Result<()> {
        let slot = self.slot();
        self.name(s, Expr::var(slot, ty))
    }
    fn deeper(&mut self) -> Result<()> {
        self.shared.depth += 1;
        self.shared.steps += 1;
        ensure!(self.shared.depth <= 96, "the definition is nested too deeply");
        ensure!(self.shared.steps <= 20_000, "the definition has too many paths");
        Ok(())
    }

    /// Pass over a balanced group that starts here.
    fn group(&mut self) -> Result<()> {
        let mut level = 0i32;
        loop {
            level += match self.take()? {
                "(" | "[" | "{" | "<" => 1,
                "<<" => 2,
                ")" | "]" | "}" | ">" => -1,
                ">>" => -2,
                _ => 0,
            };
            ensure!(level >= 0, "unbalanced type");
            if level == 0 {
                return Ok(());
            }
        }
    }

    /// The end of type arguments. Two of them can share one token.
    fn closing(&mut self) -> Result<()> {
        if self.peek() == ">>" {
            self.half = !self.half;
            self.pos += usize::from(!self.half);
            return Ok(());
        }
        self.need(">")
    }

    /// A type. What Box can't read is opaque, under the name that it has in the source.
    fn ty(&mut self) -> Result<Ty> {
        let start = self.pos;
        let opaque = |r: &Self| Ok(Ty::Opaque(format!("{} in {}", spelling(&r.ts[start..r.pos]), r.space)));
        match self.peek() {
            "(" => {
                self.pos += 1;
                let mut items = vec![];
                while !self.eat(")") {
                    items.push(self.ty()?);
                    if !self.eat(",") {
                        self.need(")")?;
                        break;
                    }
                }
                ensure!(items.len() > 1, "unsupported type {}", spelling(&self.ts[start..self.pos]));
                Ok(Ty::Tuple(items))
            }
            "[" => {
                self.pos += 1;
                let ty = self.ty()?;
                if self.eat("]") {
                    return Ok(Ty::Seq(Rc::new(ty)));
                }
                self.pos = start;
                self.group()?;
                opaque(self)
            }
            "view" => {
                self.pos += 1;
                // Reading through a view is reading the value.
                self.ty()
            }
            t => {
                if let Some(w) = width(t) {
                    self.pos += 1;
                    return Ok(Ty::Word(w));
                }
                ensure!(is_name(t) && t != "fn", "unsupported Blood type {t:?}");
                if t == "Option" && self.ahead(1) == "<" && matches!(self.reference(t)?, (_, Err(_))) {
                    self.pos += 2;
                    let ty = self.ty()?;
                    self.closing()?;
                    let value = Field { name: "value".into(), ty: ty.clone(), default: None };
                    let variants = vec![("None".into(), vec![]), ("Some".into(), vec![value])];
                    return Ok(Ty::Enum(Rc::new(Enum { name: format!("Option<{ty}>"), variants, eq: true })));
                }
                if t == "Vec" && self.ahead(1) == "<" && matches!(self.reference(t)?, (_, Err(_))) {
                    self.pos += 2;
                    let ty = self.ty()?;
                    self.closing()?;
                    return Ok(Ty::Seq(Rc::new(ty)));
                }
                let path = self.path()?;
                if self.peek() == "<" {
                    self.group()?;
                    return opaque(self);
                }
                match self.reference(&path)? {
                    (name, Ok(text)) => Ok(self.declared(&name, text)?.unwrap_or(Ty::Opaque(name))),
                    (_, Err(_)) => opaque(self),
                }
            }
        }
    }

    /// The definition that a name stands for: first in this namespace, then by its full path.
    fn reference(&mut self, t: &str) -> Result<(String, Result<&'a str, String>)> {
        let near = self.full(t);
        let mut name = near.clone();
        let mut found = self.shared.known.get(&near).ok_or_else(|| Needs(near.clone()))?;
        if found.is_err() && t.contains('.') {
            name = t.to_owned();
            found = self.shared.known.get(t).ok_or_else(|| Needs(t.to_owned()))?;
        }
        if found.is_ok() {
            let from = self.shared.open.last().context("no open definition")?.clone();
            if from != name {
                self.shared.edges.insert((from, name.clone()));
            }
        }
        Ok((name, found.as_deref().map_err(Clone::clone)))
    }

    /// The definition of a member, by the full name of its type.
    fn absolute(&mut self, name: &str) -> Result<(String, Result<&'a str, String>)> {
        let space = std::mem::take(&mut self.space);
        let found = self.reference(name);
        self.space = space;
        found
    }

    /// Read a struct or an enum. Nothing if the text declares something else, or a type of another shape.
    fn declared(&mut self, name: &str, text: &'a str) -> Result<Option<Ty>> {
        if let Some(ty) = self.shared.types.get(name) {
            return Ok(Some(ty.clone()));
        }
        ensure!(!self.shared.open.iter().any(|n| n == name), "{name} contains itself");
        ensure!(self.shared.open.len() < 16, "definitions are nested too deeply");
        self.shared.open.push(name.to_owned());
        let read = Reader::open(self.shared, name, text, 0).and_then(|mut r| r.declaration(name));
        self.shared.open.pop();
        let (ty, spelled) = match read {
            Ok(Some(found)) => found,
            Ok(None) => return Ok(None),
            Err(e) if e.is::<Needs>() => return Err(e),
            // Its values can still be handed on.
            Err(_) => return Ok(None),
        };
        self.shared.used.insert(name.to_owned(), format!("{name}: {spelled}"));
        self.shared.types.insert(name.to_owned(), ty.clone());
        Ok(Some(ty))
    }

    fn declaration(&mut self, name: &str) -> Result<Option<(Ty, String)>> {
        let mut eq = false;
        while self.eat("@") {
            self.need("derive")?;
            self.need("(")?;
            while !self.eat(")") {
                eq |= self.path()? == "Eq";
                self.eat(",");
            }
        }
        let head = self.pos;
        if !self.eat("pub") {
            self.eat("priv");
        }
        let kind = self.take()?;
        if !matches!(kind, "struct" | "enum") {
            return Ok(None);
        }
        let short = self.path()?;
        ensure!(self.full(&short) == name, "unexpected binding for {name}");
        let ty = if kind == "struct" {
            Ty::Struct(Rc::new(Struct { name: name.to_owned(), fields: self.fields()?, eq }))
        } else {
            self.need("{")?;
            let mut variants = vec![];
            while !self.eat("}") {
                let variant = self.ident()?.to_owned();
                let fields = match self.peek() {
                    "{" => self.fields()?,
                    "(" => {
                        self.pos += 1;
                        let mut fields = vec![];
                        while !self.eat(")") {
                            fields.push(Field { name: fields.len().to_string(), ty: self.ty()?, default: None });
                            if !self.eat(",") {
                                self.need(")")?;
                                break;
                            }
                        }
                        fields
                    }
                    _ => vec![],
                };
                variants.push((variant, fields));
                self.eat(",");
            }
            ensure!((1..=256).contains(&variants.len()), "unsupported number of variants");
            Ty::Enum(Rc::new(Enum { name: name.to_owned(), variants, eq }))
        };
        ensure!(self.pos == self.ts.len(), "trailing tokens after {name}");
        Ok(Some((ty, spelling(&self.ts[head..]))))
    }

    fn fields(&mut self) -> Result<Vec<Field>> {
        self.need("{")?;
        let mut fields = vec![];
        while !self.eat("}") {
            if !self.eat("pub") {
                self.eat("priv");
            }
            let name = self.ident()?.to_owned();
            self.need(":")?;
            let ty = self.ty()?;
            let mut default = None;
            if self.eat("=") {
                if ty.modelled() {
                    default = Some(self.expr(1)?.resolve(&ty)?);
                } else {
                    // The value can't matter, so only find its end.
                    while !matches!(self.peek(), "," | "}") {
                        if matches!(self.peek(), "(" | "[" | "{") {
                            self.group()?;
                        } else {
                            self.take()?;
                        }
                    }
                }
            }
            fields.push(Field { name, ty, default });
            self.eat(",");
        }
        Ok(fields)
    }

    /// An expression whose patterns bind names only inside it.
    fn whole(&mut self) -> Result<Expr> {
        let names = self.names.len();
        let e = self.expr(1)?;
        self.names.truncate(names);
        Ok(e)
    }

    /// The names of a pattern hold where Blood says so: after `&&`, and after `||` if the left side is negated.
    /// Anywhere else the same name can stand for a constant.
    fn expr(&mut self, min: u8) -> Result<Expr> {
        self.deeper()?;
        let names = self.names.len();
        let negated = |r: &Self| r.peek() == "!" && r.ahead(1) == "(";
        let mut denied = negated(self);
        // The next arm of a match can begin with a dot, so nothing follows a block.
        let block = matches!(self.peek(), "if" | "match" | "{");
        let mut a = self.atom()?;
        loop {
            if block {
                break;
            }
            if self.eat(".") {
                a = self.member(a)?;
            } else if matches!(a.ty, Ty::Seq(_)) && !self.first.get(self.pos).is_none_or(|f| *f) && self.eat("[") {
                let index = self.whole()?;
                ensure!(self.peek() != ".", "unsupported slice");
                self.need("]")?;
                a = a.at(index)?;
            } else {
                break;
            }
        }
        loop {
            let op = self.peek();
            if op == "is" && min <= IS {
                self.pos += 1;
                self.names.truncate(names);
                a = self.is(a)?;
                denied = false;
            } else if prec(op) >= min {
                self.pos += 1;
                if !(op == "&&" && !denied || op == "||" && denied) {
                    self.names.truncate(names);
                }
                let held = self.names.len();
                let also = negated(self);
                let b = self.expr(prec(op) + 1)?;
                match op {
                    "&&" => denied = false,
                    "||" if denied && also => {}
                    "||" => {
                        self.names.truncate(if denied { held } else { names });
                    }
                    _ => {
                        self.names.truncate(names);
                        denied = false;
                    }
                }
                a = a.binary(op, b)?;
            } else {
                break;
            }
        }
        // What a negation denies holds only in the rest of an `||`.
        if denied && self.peek() != "||" {
            self.names.truncate(names);
        }
        self.shared.depth -= 1;
        Ok(a)
    }

    fn member(&mut self, a: Expr) -> Result<Expr> {
        let method = self.take()?;
        if self.peek() != "(" || self.first[self.pos] {
            return a.field(method);
        }
        if let Ty::Struct(_) | Ty::Enum(_) = &a.ty {
            let name = format!("{}.{method}", a.ty);
            let (name, text) = self.absolute(&name)?;
            let text = text.map_err(|why| anyhow::anyhow!("unsupported method {name}: {why}"))?;
            return self.call(&name, text, Some(a));
        }
        self.need("(")?;
        if let Ty::Seq(_) = &a.ty {
            self.need(")")?;
            return match method {
                "len" => Ok(a.len()),
                "is_empty" => a.len().binary("==", Expr::number(0)),
                "clone" | "view_of" => Ok(a),
                _ => bail!("unsupported method {method} of {}", a.ty),
            };
        }
        ensure!(matches!(a.ty, Ty::Word(_)), "unsupported method {method} of {}", a.ty);
        let w = a.word()?;
        let value = if let Some(dest) = method.strip_prefix("to_") {
            let to = width(dest).with_context(|| format!("unsupported method {method}"))?;
            ensure!(w > 1 && to > 1, "cast must be between unsigned words of known width");
            a.cast(to)
        } else if matches!(method, "wrapping_add" | "wrapping_sub" | "wrapping_mul") {
            ensure!(w > 1, "{method} needs a word of known width");
            a.binary(method, self.whole()?)?
        } else {
            bail!("unsupported method {method}")
        };
        self.need(")")?;
        Ok(value)
    }

    fn atom(&mut self) -> Result<Expr> {
        let t = self.take()?;
        Ok(match t {
            "(" => {
                // `(x is .A(b)) && b > 1` is the same as without the parentheses.
                let names = self.names.len();
                let a = self.expr(1)?;
                if self.eat(")") {
                    return Ok(a);
                }
                self.names.truncate(names);
                let mut items = vec![a];
                while self.eat(",") {
                    if self.peek() == ")" {
                        break;
                    }
                    items.push(self.whole()?);
                }
                self.need(")")?;
                ensure!(items.len() > 1, "unsupported tuple of one part");
                Expr::tuple(items)
            }
            "{" => {
                self.pos -= 1;
                self.inner()?
            }
            "." => {
                let name = self.ident()?.to_owned();
                let given = self.given()?;
                Expr { ty: Ty::Variant, kind: Kind::Open(name, given) }
            }
            "!" | "~" => {
                let a = self.expr(PREFIX)?;
                let w = a.word()?;
                ensure!(if t == "!" { w == 1 } else { w > 1 }, "unsupported unary operand");
                Expr { ty: a.ty.clone(), kind: Kind::Unary(t.into(), Box::new(a)) }
            }
            "if" => {
                let names = self.names.len();
                let c = self.expr(1)?.resolve(&BOOL)?;
                let a = self.inner()?;
                self.names.truncate(names);
                self.need("else")?;
                self.deeper()?;
                let b = if self.peek() == "if" { self.atom()? } else { self.inner()? };
                self.shared.depth -= 1;
                Expr::choose(c, a, b)?
            }
            "match" => {
                self.pos -= 1;
                let ret = self.ret.take();
                let fence = std::mem::replace(&mut self.fence, self.names.len());
                let (frames, slots) = (std::mem::take(&mut self.frames), self.slots);
                let value = self.matching(None)?;
                self.fence = fence;
                self.frames = frames;
                self.slots = slots;
                self.ret = ret;
                value
            }
            "true" | "false" => Expr::truth(t == "true"),
            "for" | "while" | "loop" | "fail" | "try" | "break" | "continue" | "defer" | "provide" | "unsafe" | "dbg" | "return" => {
                bail!("unsupported {t}")
            }
            _ if t.as_bytes()[0].is_ascii_digit() => numeral(t)?,
            _ if t.starts_with('\'') => character(t)?,
            _ => match self.names.iter().find(|n| n.text == t) {
                Some(n) => self.local_value(n),
                None => {
                    ensure!(is_name(t), "unsupported expression at {t:?}");
                    self.pos -= 1;
                    match self.outside()? {
                        Outside::Value(value) => value,
                        Outside::Type(_, Ty::Struct(s)) if self.peek() == "{" => self.literal(&s)?,
                        Outside::Type(name, ty) => {
                            self.need(".")?;
                            let member = self.ident()?;
                            match &ty {
                                Ty::Enum(e) if e.index(member).is_ok() => {
                                    let given = self.given()?;
                                    e.build(member, given)?
                                }
                                _ => {
                                    let (name, text) = self.absolute(&format!("{name}.{member}"))?;
                                    let text = text.map_err(|why| anyhow::anyhow!("unsupported expression {name}: {why}"))?;
                                    ensure!(self.peek() == "(", "unsupported expression {name}");
                                    self.call(&name, text, None)?
                                }
                            }
                        }
                    }
                }
            },
        })
    }

    /// The fields of a variant, if it has any here.
    fn given(&mut self) -> Result<Vec<(Option<String>, Expr)>> {
        let mut given = vec![];
        let end = match self.peek() {
            "(" => ")",
            // `.None {` can also be the end of a condition.
            "{" if is_name(self.ahead(1)) && matches!(self.ahead(2), ":" | ",") => "}",
            _ => return Ok(given),
        };
        self.pos += 1;
        while !self.eat(end) {
            if end == ")" {
                given.push((None, self.whole()?));
            } else {
                given.push(self.named()?);
            }
            if !self.eat(",") {
                self.need(end)?;
                break;
            }
        }
        Ok(given)
    }

    /// `name: value`, or a local of that name.
    fn named(&mut self) -> Result<(Option<String>, Expr)> {
        let name = self.ident()?;
        let value = if self.eat(":") {
            self.whole()?
        } else {
            let local = self.names.iter().find(|n| n.text == name).with_context(|| format!("unsupported field {name}"))?;
            self.local_value(local)
        };
        Ok((Some(name.to_owned()), value))
    }

    fn literal(&mut self, s: &Rc<Struct>) -> Result<Expr> {
        self.need("{")?;
        let mut given = vec![];
        while !self.eat("}") {
            if self.eat(".") {
                self.need(".")?;
                let rest = self.whole()?;
                ensure!(rest.ty == Ty::Struct(s.clone()) && rest.place(), "unsupported source of the other fields");
                for f in &s.fields {
                    if !given.iter().any(|(name, _): &(Option<String>, Expr)| name.as_ref() == Some(&f.name)) {
                        given.push((Some(f.name.clone()), rest.clone().field(&f.name)?));
                    }
                }
                self.eat(",");
                self.need("}")?;
                break;
            }
            given.push(self.named()?);
            if !self.eat(",") {
                self.need("}")?;
                break;
            }
        }
        s.build(given)
    }

    /// A name of the package: its own namespace first, then a full path to a function.
    fn outside(&mut self) -> Result<Outside> {
        let t = self.ident()?;
        let (mut name, mut found) = self.reference(t)?;
        if let Err(why) = &found {
            let missing = format!("unsupported expression or nonlocal name {name}: {why}");
            ensure!(self.peek() == ".", "{missing}");
            if t == "Option" {
                self.pos += 1;
                let variant = self.ident()?.to_owned();
                let given = self.given()?;
                return Ok(Outside::Value(Expr { ty: Ty::Variant, kind: Kind::Open(variant, given) }));
            }
            self.pos -= 1;
            let path = self.path()?;
            ensure!(self.peek() == "(", "unsupported expression {path}");
            (name, found) = self.reference(&path)?;
            if found.is_err() && matches!(path.as_str(), "std.num.max" | "std.num.min") {
                return Ok(Outside::Value(self.extreme(path == "std.num.max")?));
            }
        }
        let text = found.map_err(|why| anyhow::anyhow!("unsupported expression or nonlocal name {name}: {why}"))?;
        if self.peek() == "(" {
            return Ok(Outside::Value(self.call(&name, text, None)?));
        }
        if let Some(ty) = self.declared(&name, text)? {
            return Ok(Outside::Type(name, ty));
        }
        ensure!(!self.shared.open.contains(&name), "{name} needs itself");
        ensure!(self.shared.open.len() < 16, "definitions are nested too deeply");
        self.shared.open.push(name.clone());
        // A constant sees no names from here, so its own slots start at zero.
        let mut r = Reader::open(self.shared, &name, text, 0)?;
        let head = r.pos;
        if !r.eat("pub") {
            r.eat("priv");
        }
        ensure!(r.eat("const"), "{name} isn't a constant or a call");
        let short = r.path()?;
        ensure!(r.full(&short) == name, "unexpected binding for {name}");
        r.need(":")?;
        let ty = r.ty()?;
        ensure!(matches!(ty, Ty::Word(_)), "unsupported constant {name}: {ty}");
        r.need("=")?;
        let value = r.expr(1)?.resolve(&ty)?;
        ensure!(r.pos == r.ts.len(), "trailing tokens after {name}");
        // The bits decide, so a product or a quotient by a constant has a short proof.
        let n = run(&value, &mut vec![]).with_context(|| format!("{name} has no value"))?;
        let text = format!("{name}: {}", spelling(&r.ts[head..]));
        self.shared.used.insert(name, text);
        self.shared.open.pop();
        Ok(Outside::Value(Expr { ty, kind: Kind::Lit(n) }))
    }

    /// The larger or the smaller of two words, by the documented rule of Blood 0.0.25.
    fn extreme(&mut self, larger: bool) -> Result<Expr> {
        let base = self.slots;
        self.need("(")?;
        let mut given = vec![];
        while !self.eat(")") {
            self.eat("move");
            given.push(self.whole()?);
            self.slot();
            if !self.eat(",") {
                self.need(")")?;
                break;
            }
        }
        self.slots = base;
        let (Some(b), Some(a), true) = (given.pop(), given.pop(), given.is_empty()) else { bail!("expected two arguments") };
        let ty = Ty::Word(a.word()?.max(b.word()?));
        ensure!(ty != BOOL, "unsupported comparison of bool");
        let (a, b) = (a.resolve(&ty)?, b.resolve(&ty)?);
        let [x, y] = [base, base + 1].map(|slot| Expr::var(slot, ty.clone()));
        let c = y.clone().binary(if larger { ">" } else { "<" }, x.clone())?;
        Ok(Expr::bind(a, Expr::bind(b, Expr::choose(c, y, x)?)))
    }

    /// Put a function in the place of its call. A receiver is the first argument.
    fn call(&mut self, name: &str, text: &'a str, receiver: Option<Expr>) -> Result<Expr> {
        ensure!(!self.shared.open.iter().any(|n| n == name), "{name} calls itself");
        ensure!(self.shared.open.len() < 16, "calls are nested too deeply");
        self.shared.open.push(name.to_owned());
        let base = self.slots;
        let read = definition(self.shared, name, text, base)?;
        // The arguments still belong to the caller.
        self.shared.open.pop();
        self.need("(")?;
        let mut given = vec![];
        let mut receiver = receiver;
        for (_, ty) in &read.params {
            if let Some(first) = receiver.take() {
                given.push(first.resolve(ty)?);
            } else {
                if !given.is_empty() && self.ts[self.pos - 1] != "(" {
                    self.need(",")?;
                }
                self.eat("move");
                given.push(self.whole()?.resolve(ty)?);
            }
            self.slot();
        }
        self.eat(",");
        self.need(")")?;
        self.slots = base;
        self.shared.obliged |= read.pre.is_some() || read.post.is_some();
        // The result has the slot after the parameters.
        let mut value = read.body;
        if let Some(post) = read.post {
            value = Expr::bind(value, Expr::assert(post, Expr::var(base + read.params.len(), read.ret)));
        }
        if let Some(pre) = read.pre {
            value = Expr::assert(pre, value);
        }
        Ok(given.into_iter().rev().fold(value, |body, init| Expr::bind(init, body)))
    }

    /// `value is pattern`. Its names hold in the rest of the condition and in the first arm.
    fn is(&mut self, a: Expr) -> Result<Expr> {
        if a.place() {
            return Ok(self.pattern(&a)?.unwrap_or(Expr::truth(true)));
        }
        let names = self.names.len();
        let slot = self.slot();
        let place = Expr::var(slot, a.ty.clone());
        ensure!(!a.ty.open(), "a pattern needs a value of known type");
        let test = self.pattern(&place)?.unwrap_or(Expr::truth(true));
        self.slots = slot;
        // Nothing here has an effect, so a name can stand for a part of the value read again.
        for n in &mut self.names[names..] {
            n.value = n.value.clone().within(slot, &a);
            n.base = slot;
        }
        Ok(Expr::bind(a, test))
    }

    /// Names for the parts of a value, and what has to hold for the pattern to fit. Nothing if it always fits.
    fn pattern(&mut self, place: &Expr) -> Result<Option<Expr>> {
        let names = self.names.len();
        let mut test = self.single(place)?;
        while self.eat("|") {
            let more = self.single(place)?;
            ensure!(self.names.len() == names, "unsupported names in a pattern with alternatives");
            test = match (test, more) {
                (Some(a), Some(b)) => Some(a.binary("||", b)?),
                _ => None,
            };
        }
        Ok(test)
    }

    fn single(&mut self, place: &Expr) -> Result<Option<Expr>> {
        self.deeper()?;
        let t = self.peek();
        let test = if t == "_" {
            self.pos += 1;
            None
        } else if t == "(" {
            ensure!(matches!(place.ty, Ty::Tuple(_)), "unsupported pattern for {}", place.ty);
            self.parts(place)?
        } else if matches!(t, "true" | "false") || t.starts_with(|c: char| c.is_ascii_digit() || c == '\'') {
            let value = self.atom()?;
            Some(place.clone().binary("==", value)?)
        } else {
            self.eat(".");
            let path = self.path()?;
            let name = self.ts[self.pos - 1];
            match &place.ty {
                Ty::Enum(e) if e.index(name).is_ok() => {
                    let index = e.index(name)?;
                    let tag = Expr { ty: TAG, kind: Kind::Lit(index as u64) };
                    let test = place.clone().part(0)?.binary("==", tag)?;
                    let inside = place.clone().part(index + 1)?;
                    let fields = match self.peek() {
                        "(" => self.parts(&inside)?,
                        // The brace after a condition opens its block.
                        "{" if self.braced() => self.members(&inside, &e.variants[index].1)?,
                        _ => None,
                    };
                    both(Some(test), fields)?
                }
                Ty::Struct(s) if self.peek() == "{" => self.members(place, &s.fields)?,
                _ => {
                    ensure!(t == path && t.starts_with(|c: char| c.is_ascii_lowercase()), "unsupported pattern {path} for {}", place.ty);
                    self.name(t, place.clone())?;
                    None
                }
            }
        };
        self.shared.depth -= 1;
        Ok(test)
    }

    /// Whether the brace here holds fields and not statements.
    fn braced(&self) -> bool {
        // Blood takes a single name for the block unless the pattern has to go on.
        let alone = self.ahead(2) == "}" && matches!(self.ahead(3), "=>" | "=" | "|" | "if" | ")" | "," | "&&" | "||");
        self.ahead(1) == "." && self.ahead(2) == "." || is_name(self.ahead(1)) && (alone || matches!(self.ahead(2), "," | ":"))
    }

    fn parts(&mut self, place: &Expr) -> Result<Option<Expr>> {
        self.need("(")?;
        let count = place.ty.parts().len();
        let mut test = None;
        for i in 0..count {
            if i > 0 {
                self.need(",")?;
            }
            let part = place.clone().part(i)?;
            test = both(test, self.pattern(&part)?)?;
        }
        self.eat(",");
        self.need(")")?;
        Ok(test)
    }

    fn members(&mut self, place: &Expr, fields: &[Field]) -> Result<Option<Expr>> {
        self.need("{")?;
        let mut test = None;
        while !self.eat("}") {
            if self.eat(".") {
                self.need(".")?;
                self.eat(",");
                self.need("}")?;
                break;
            }
            let name = self.ident()?;
            let index = fields.iter().position(|f| f.name == name).with_context(|| format!("unsupported field {name} in a pattern"))?;
            let part = place.clone().part(index)?;
            if self.eat(":") {
                test = both(test, self.pattern(&part)?)?;
            } else {
                self.name(name, part)?;
            }
            if !self.eat(",") {
                self.need("}")?;
                break;
            }
        }
        Ok(test)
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

    /// The next of these tokens outside of any brackets.
    fn find(&self, mut at: usize, wanted: &[&str]) -> Result<usize> {
        let mut level = 0i32;
        loop {
            let t = *self.ts.get(at).with_context(|| format!("expected {}", wanted.join(" or ")))?;
            if level == 0 && wanted.contains(&t) {
                return Ok(at);
            }
            ensure!(level > 0 || t != "}", "unsupported pattern");
            level += i32::from(matches!(t, "(" | "{")) - i32::from(matches!(t, ")" | "}"));
            at += 1;
        }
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
        let value = self.arm(None, names.len())?;
        self.frames = frames;
        self.names = names;
        self.slots = slots;
        self.pos = end + 1;
        Ok(value)
    }

    /// Read a block, and go on where it says. Names after the first `names` end with it.
    fn arm(&mut self, resume: Option<usize>, names: usize) -> Result<Expr> {
        self.need("{")?;
        self.frames.push(Frame { names, resume });
        self.run()
    }

    fn returned(&mut self) -> Result<Expr> {
        self.need("return")?;
        let ret = self.ret.clone().context("unsupported return inside an expression")?;
        self.whole()?.resolve(&ret)
    }

    /// Everything from here to the end of the region, as one expression.
    fn run(&mut self) -> Result<Expr> {
        self.deeper()?;
        let value = match self.peek() {
            "}" => {
                let frame = self.frames.pop().context("unexpected end of a block")?;
                self.pos = frame.resume.context("a block without a value")?;
                self.names.truncate(frame.names);
                self.run()?
            }
            "let" => self.local()?,
            "return" => {
                let value = self.returned()?;
                self.eat(";");
                ensure!(self.peek() == "}", "code after a return");
                value
            }
            "if" => {
                let after = self.after_if()?;
                self.branch(self.goes_on(after))?
            }
            "match" => {
                let after = self.after(self.pos + 1)?;
                self.matching(self.goes_on(after))?
            }
            name if self.assigns() => {
                let index = self.names.iter().position(|n| n.text == name).with_context(|| format!("unsupported assignment to {name}"))?;
                ensure!(index >= self.fence, "unsupported assignment to {name} inside an expression");
                self.pos += 1;
                let old = self.local_value(&self.names[index]);
                let mut target = old.clone();
                let mut path = vec![];
                while self.eat(".") {
                    target = target.field(self.take()?)?;
                    if let Kind::Field(_, i) = target.kind {
                        path.push(i);
                    }
                }
                let op = self.take()?;
                let mut value = self.whole()?;
                if op != "=" {
                    value = target.clone().binary(&op[..op.len() - 1], value)?;
                }
                let value = old.with(&path, value)?;
                self.names[index].value = Expr::var(self.slot(), value.ty.clone());
                self.names[index].base = self.slots;
                self.eat(";");
                Expr::bind(value, self.run()?)
            }
            _ => {
                let value = self.whole()?;
                ensure!(self.peek() == "}", "expected the end of a block, found {:?}", self.peek());
                ensure!(self.frames.last().is_some_and(|f| f.resume.is_none()), "unsupported value of a statement");
                value
            }
        };
        self.shared.depth -= 1;
        Ok(value)
    }

    /// Where the code goes on after a statement that ends before `after`. Nothing if it is the value of the block.
    fn goes_on(&self, after: usize) -> Option<usize> {
        let last = self.ts.get(after) == Some(&"}") && self.frames.last().is_some_and(|f| f.resume.is_none());
        (!last).then_some(after)
    }

    fn assigns(&self) -> bool {
        let mut n = 1;
        while self.ahead(n) == "." && self.ahead(n + 1).starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_') {
            n += 2;
        }
        let op = self.ahead(n);
        is_name(self.peek()) && (op == "=" || (op.len() > 1 && op.ends_with('=') && prec(&op[..op.len() - 1]) >= 6))
    }

    fn local(&mut self) -> Result<Expr> {
        self.need("let")?;
        if is_name(self.peek()) && matches!(self.ahead(1), "=" | ":") {
            let name = self.ident()?;
            let annotation = if self.eat(":") { Some(self.ty()?) } else { None };
            self.need("=")?;
            self.eat("move");
            let init = self.whole()?;
            let ty = annotation.unwrap_or_else(|| init.ty.clone());
            let init = init.resolve(&ty)?;
            self.bind(name, ty)?;
            self.eat(";");
            return Ok(Expr::bind(init, self.run()?));
        }
        // The pattern needs the type of the value, which comes after it.
        let start = self.pos;
        self.pos = self.find(start, &["=", ":"])?;
        let end = self.pos;
        let annotation = if self.eat(":") { Some(self.ty()?) } else { None };
        self.need("=")?;
        self.eat("move");
        let init = self.whole()?;
        let ty = annotation.unwrap_or_else(|| init.ty.clone());
        let init = init.resolve(&ty)?;
        let after = self.pos;
        let names = self.names.clone();
        let place = Expr::var(self.slot(), ty);
        self.pos = start;
        let test = self.pattern(&place)?;
        ensure!(self.pos == end, "unsupported pattern");
        self.pos = after;
        let Some(test) = test else {
            self.eat(";");
            return Ok(Expr::bind(init, self.run()?));
        };
        self.need("else")?;
        let open = self.pos;
        let (frames, slots) = (self.frames.clone(), self.slots);
        self.pos = self.close(open)? + 1;
        let fits = self.run()?;
        self.names = names;
        self.frames = frames;
        self.slots = slots;
        self.pos = open;
        // Blood lets this block only leave the function, so it goes on nowhere.
        let count = self.names.len();
        let other = self.arm(Some(self.ts.len()), count)?;
        Ok(Expr::bind(init, Expr::choose(test, fits, other)?))
    }

    /// The position after a whole if with all its arms.
    fn after_if(&mut self) -> Result<usize> {
        let mut at = self.pos;
        loop {
            at = self.after(at + 1)?;
            if self.ts.get(at) != Some(&"else") {
                return Ok(at);
            }
            at += 1;
            if self.ts.get(at) != Some(&"if") {
                return Ok(self.close(at)? + 1);
            }
        }
    }

    /// The position after the block that follows the condition or value at `at`.
    /// A pattern can have braces too, so read the expression itself.
    fn after(&mut self, at: usize) -> Result<usize> {
        let (pos, slots, names) = (self.pos, self.slots, self.names.clone());
        self.pos = at;
        self.expr(1)?;
        let end = self.close(self.pos)? + 1;
        (self.pos, self.slots, self.names) = (pos, slots, names);
        Ok(end)
    }

    /// Each arm goes on with the code after the whole if, unless it returns.
    fn branch(&mut self, resume: Option<usize>) -> Result<Expr> {
        self.deeper()?;
        self.need("if")?;
        let (names, frames, slots) = (self.names.clone(), self.frames.clone(), self.slots);
        let c = self.expr(1)?.resolve(&BOOL)?;
        let end = self.close(self.pos)?;
        let a = self.arm(resume, names.len())?;
        self.names = names.clone();
        self.frames = frames.clone();
        self.slots = slots;
        self.pos = end + 1;
        let b = if self.eat("else") {
            if self.peek() == "if" { self.branch(resume)? } else { self.arm(resume, names.len())? }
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

    /// The first arm that fits. Blood has checked that one does, so the last needs no test.
    fn matching(&mut self, resume: Option<usize>) -> Result<Expr> {
        self.deeper()?;
        self.need("match")?;
        let value = self.whole()?;
        ensure!(!value.ty.open(), "a match needs a value of known type");
        let place = if value.place() { value.clone() } else { Expr::var(self.slot(), value.ty.clone()) };
        let (names, frames, slots) = (self.names.clone(), self.frames.clone(), self.slots);
        self.need("{")?;
        let mut arms = vec![];
        let mut guarded = false;
        while !self.eat("}") {
            let mut test = self.pattern(&place)?;
            guarded = self.eat("if");
            if guarded {
                test = both(test, Some(self.expr(1)?.resolve(&BOOL)?))?;
            }
            self.need("=>")?;
            let body = match self.peek() {
                "{" => {
                    let end = self.close(self.pos)?;
                    let body = self.arm(resume, names.len())?;
                    self.pos = end + 1;
                    body
                }
                "return" => self.returned()?,
                _ => {
                    ensure!(resume.is_none(), "unsupported statement in a match");
                    self.whole()?
                }
            };
            self.names = names.clone();
            self.frames = frames.clone();
            self.slots = slots;
            if !self.eat(",") {
                self.eat(";");
            }
            arms.push((test, body));
        }
        ensure!(!guarded, "unsupported condition on the last arm of a match");
        let mut all = arms.pop().context("a match without arms")?.1;
        for (test, body) in arms.into_iter().rev() {
            all = if let Some(test) = test { Expr::choose(test, body, all)? } else { body };
        }
        self.shared.depth -= 1;
        Ok(if value.place() { all } else { Expr::bind(value, all) })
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
    let short = r.path()?;
    ensure!(r.full(&short) == name, "unexpected binding for {name}");
    r.need("(")?;
    let mut params = vec![];
    while !r.eat(")") {
        r.eat("move");
        ensure!(r.peek() != "mut", "unsupported mut parameter");
        let nm = r.ident()?;
        r.need(":")?;
        let ty = r.ty()?;
        r.bind(nm, ty.clone())?;
        params.push((nm.to_owned(), ty));
        if !r.eat(",") {
            r.need(")")?;
            break;
        }
    }
    ensure!(params.len() <= 12, "too many parameters");
    ensure!(r.eat("->"), "a function without a result");
    let ret = r.ty()?;
    ensure!(ret.modelled(), "unsupported result {ret}");
    let signature = spelling(&r.ts[head..r.pos]);
    let start = r.pos;
    let pre = if r.eat("requires") { Some(r.whole()?.resolve(&BOOL)?) } else { None };
    let requires = spelling(&r.ts[start..r.pos]);
    let start = r.pos;
    let post = if r.eat("ensures") {
        r.need("{")?;
        let (names, slots) = (r.names.len(), r.slots);
        let result = r.ident()?;
        r.bind(result, ret.clone())?;
        r.need("=>")?;
        let e = r.whole()?.resolve(&BOOL)?;
        r.need("}")?;
        r.names.truncate(names);
        r.slots = slots;
        Some(e)
    } else {
        None
    };
    let ensures = spelling(&r.ts[start..r.pos]);
    let meaning = r.shared.used.values().cloned().collect();
    r.ret = Some(ret.clone());
    let body = r.region()?.resolve(&ret)?;
    ensure!(r.pos == r.ts.len(), "trailing tokens after {name}");
    let whole = format!("{name}: {}", spelling(&r.ts[head..]));
    r.shared.used.insert(name.to_owned(), whole);
    let short = short.rsplit('.').next().unwrap_or(&short).to_owned();
    Ok(Read { short, signature, params, ret, requires, ensures, pre, post, body, meaning })
}

/// Read a function, with every definition of the package that it refers to.
/// The error is `Needs` as long as `known` lacks one of them.
pub fn read(name: &str, text: &str, known: &Known) -> Result<Function> {
    let mut shared = Shared {
        known,
        open: vec![name.to_owned()],
        types: BTreeMap::new(),
        used: BTreeMap::new(),
        edges: BTreeSet::new(),
        obliged: false,
        depth: 0,
        steps: 0,
    };
    let Read { short, signature, params, ret: result, requires, ensures, pre, post, body, meaning } = definition(&mut shared, name, text, 0)?;
    let args = params.iter().filter_map(|(name, ty)| if let Ty::Word(w) = ty { Some((name.clone(), *w)) } else { None }).collect();
    let ret = if let Ty::Word(w) = result { w } else { 0 };
    let Shared { edges, obliged, .. } = shared;
    Ok(Function { name: short, signature, params, args, ret, requires, ensures, pre, post, body, meaning, edges, obliged })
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
            "{ let y = x if y is .Var { return 1 } y }",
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
