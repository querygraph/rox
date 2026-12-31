//! Typed expressions of the Blood subset. A struct, a tuple and an enum are
//! trees of words. An enum is its tag beside the fields of every variant.
use anyhow::{Context, Result, bail, ensure};
use std::rc::Rc;

#[derive(Clone, Debug)]
pub enum Ty {
    /// 1 is bool. Zero is an integer without a type during parsing.
    Word(u8),
    Tuple(Vec<Ty>),
    Struct(Rc<Struct>),
    Enum(Rc<Enum>),
    /// A slice or a `Vec`: a length, and an element for each index. Only for reading.
    Seq(Rc<Ty>),
    /// `[T; n]`: a sequence whose length is part of the type.
    Array(Rc<Ty>, u64),
    /// `[a, b]` before the type of its elements is known.
    List,
    /// `.Name(..)` before the enum is known.
    Variant,
    /// Box has no model of it. It can be handed on, never looked at.
    Opaque(String),
    /// A `Map` of the library. What it holds is unknown.
    Map(Rc<(Ty, Ty)>),
}

#[derive(Debug)]
pub struct Field {
    pub name: String,
    pub ty: Ty,
    pub default: Option<Expr>,
}

#[derive(Debug)]
pub struct Struct {
    pub name: String,
    pub fields: Vec<Field>,
    /// Whether `==` compares field by field. A written impl can do anything.
    pub eq: bool,
    /// Whether the hash comes from the fields too.
    pub hash: bool,
}

#[derive(Debug)]
pub struct Enum {
    pub name: String,
    pub variants: Vec<(String, Vec<Field>)>,
    pub eq: bool,
    /// Whether the hash comes from the fields too.
    pub hash: bool,
}

pub const BOOL: Ty = Ty::Word(1);
pub const TAG: Ty = Ty::Word(8);

/// `i8` to `i64`: a structure around one word that holds the bits in two's complement.
pub fn signed(w: u8) -> Ty {
    let fields = vec![Field { name: "bits".into(), ty: Ty::Word(w), default: None }];
    Ty::Struct(Rc::new(Struct { name: format!("i{w}"), fields, eq: true, hash: true }))
}

/// The value of an integer without a type, if each step fits `iW`.
fn constant(e: &Expr, w: u8) -> Option<i128> {
    let value = match &e.kind {
        Kind::Lit(x) => i128::from(*x),
        // The smallest number has no positive counterpart.
        Kind::Unary(op, x) if op == "-" => -(if let Kind::Lit(x) = x.kind { i128::from(x) } else { constant(x, w)? }),
        Kind::Binary(op, a, b) => {
            let (a, b) = (constant(a, w)?, constant(b, w)?);
            match op.as_str() {
                "+" => a + b,
                "-" => a - b,
                "*" => a * b,
                _ => return None,
            }
        }
        _ => return None,
    };
    let most = 1i128 << (w - 1);
    (-most..most).contains(&value).then_some(value)
}

impl PartialEq for Ty {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Ty::Word(a), Ty::Word(b)) => a == b,
            (Ty::Tuple(a), Ty::Tuple(b)) => a == b,
            (Ty::Struct(a), Ty::Struct(b)) => a.name == b.name,
            (Ty::Enum(a), Ty::Enum(b)) => a.name == b.name,
            (Ty::Seq(a), Ty::Seq(b)) => a == b,
            (Ty::Array(a, n), Ty::Array(b, m)) => a == b && n == m,
            (Ty::List, Ty::List) => true,
            (Ty::Opaque(a), Ty::Opaque(b)) => a == b,
            (Ty::Map(a), Ty::Map(b)) => a == b,
            _ => false,
        }
    }
}

impl std::fmt::Display for Ty {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Ty::Word(0) => write!(f, "an integer without a type"),
            Ty::Word(1) => write!(f, "bool"),
            Ty::Word(w) => write!(f, "u{w}"),
            Ty::Tuple(ts) => write!(f, "({})", ts.iter().map(Ty::to_string).collect::<Vec<_>>().join(", ")),
            Ty::Struct(s) => write!(f, "{}", s.name),
            Ty::Enum(e) => write!(f, "{}", e.name),
            Ty::Seq(t) => write!(f, "[{t}]"),
            Ty::Array(t, n) => write!(f, "[{t}; {n}]"),
            Ty::List => write!(f, "a list without a type"),
            Ty::Variant => write!(f, "a variant without a type"),
            Ty::Opaque(s) => write!(f, "{s}"),
            Ty::Map(of) => write!(f, "Map<{}, {}>", of.0, of.1),
        }
    }
}

impl Ty {
    /// The width of a signed integer.
    pub fn signed(&self) -> Option<u8> {
        let Ty::Struct(s) = self else { return None };
        ["i8", "i16", "i32", "i64"].contains(&s.name.as_str()).then(|| s.name[1..].parse().ok()).flatten()
    }

    /// The type of the elements of a sequence.
    pub fn element(&self) -> Option<&Rc<Ty>> {
        if let Ty::Seq(t) | Ty::Array(t, _) = self { Some(t) } else { None }
    }

    pub fn open(&self) -> bool {
        match self {
            Ty::Word(0) | Ty::Variant | Ty::List => true,
            Ty::Tuple(ts) => ts.iter().any(Ty::open),
            _ => false,
        }
    }

    /// The types of the parts, in the order of the tree. A word has none.
    pub fn parts(&self) -> Vec<Ty> {
        let of = |fields: &[Field]| fields.iter().map(|f| f.ty.clone()).collect::<Vec<_>>();
        match self {
            Ty::Tuple(ts) => ts.clone(),
            Ty::Struct(s) => of(&s.fields),
            Ty::Enum(e) => std::iter::once(TAG).chain(e.variants.iter().map(|(_, fields)| Ty::Tuple(of(fields)))).collect(),
            _ => vec![],
        }
    }

    pub fn modelled(&self) -> bool {
        !matches!(self, Ty::Opaque(_) | Ty::Map(_) | Ty::Seq(_) | Ty::Array(..)) && self.parts().iter().all(Ty::modelled)
    }

    pub fn comparable(&self) -> bool {
        let own = match self {
            Ty::Struct(s) => s.eq,
            Ty::Enum(e) => e.eq,
            Ty::Opaque(_) | Ty::Map(_) | Ty::Seq(_) | Ty::Array(..) => false,
            _ => true,
        };
        own && self.parts().iter().all(Ty::comparable)
    }

    pub fn zero(&self) -> Expr {
        let kind = match self {
            Ty::Word(_) => Kind::Lit(0),
            Ty::Seq(t) => Kind::Fill(Box::new(Expr { ty: Ty::Word(64), kind: Kind::Lit(0) }), Box::new(t.zero())),
            Ty::Array(t, n) => Kind::Fill(Box::new(Expr { ty: Ty::Word(64), kind: Kind::Lit(*n) }), Box::new(t.zero())),
            _ => Kind::Tuple(self.parts().iter().map(Ty::zero).collect()),
        };
        Expr { ty: self.clone(), kind }
    }
}

#[derive(Clone, Debug)]
pub struct Expr {
    pub ty: Ty,
    pub kind: Kind,
}

#[derive(Clone, Debug)]
pub enum Kind {
    Var(usize),
    Lit(u64),
    Unary(String, Box<Expr>),
    Binary(String, Box<Expr>, Box<Expr>),
    If(Box<Expr>, Box<Expr>, Box<Expr>),
    /// A value for a slot. No two locals share one.
    Let(usize, Box<Expr>, Box<Expr>),
    /// Trap unless the first holds. The value is the second.
    Assert(Box<Expr>, Box<Expr>),
    /// Every part of a tuple, struct or enum.
    Tuple(Vec<Expr>),
    /// One part. The others still count for traps.
    Field(Box<Expr>, usize),
    /// An element of a sequence. Traps outside of its length.
    Index(Box<Expr>, Box<Expr>),
    Len(Box<Expr>),
    /// This many copies of a value.
    Fill(Box<Expr>, Box<Expr>),
    /// A sequence with another element at an index. Traps outside of its length.
    Put(Box<Expr>, Box<Expr>, Box<Expr>),
    /// The same elements with another length. Those beyond the old length are only there to be written.
    Sized(Box<Expr>, Box<Expr>),
    /// The last holds for each element of the sequence in the slot. Only a clause has it, and there it is an assumption.
    Every(usize, Box<Expr>, Box<Expr>),
    /// The elements as written, before their type is known.
    List(Vec<Expr>),
    /// A variant before its enum is known, with its fields as written.
    Open(String, Vec<(Option<String>, Expr)>),
}

// Blood's order, loosest first. Zero is no binary operator, and `is` has 3.
pub fn prec(op: &str) -> u8 {
    match op {
        "||" => 1,
        "&&" => 2,
        "==" | "!=" => 4,
        "<" | ">" | "<=" | ">=" => 5,
        "|" => 6,
        "^" => 7,
        "&" => 8,
        "<<" | ">>" => 9,
        "+" | "-" => 10,
        "*" | "/" | "%" => 11,
        _ => 0,
    }
}
/// The way from a local to a part of it.
#[derive(Clone, Debug)]
pub enum At {
    Part(usize),
    Item(Expr),
}

pub const IS: u8 = 3;
pub const PREFIX: u8 = 12;

/// The given fields in the order of the declaration, with the defaults for the rest.
fn arrange(of: &str, fields: &[Field], given: Vec<(Option<String>, Expr)>) -> Result<Vec<Expr>> {
    let mut found: Vec<Option<Expr>> = fields.iter().map(|_| None).collect();
    for (i, (name, value)) in given.into_iter().enumerate() {
        let at = match name {
            Some(name) => fields.iter().position(|f| f.name == name).with_context(|| format!("{of} has no field {name}"))?,
            None => i,
        };
        let field = fields.get(at).with_context(|| format!("too many fields for {of}"))?;
        ensure!(found[at].is_none(), "field {} of {of} is given twice", field.name);
        found[at] = Some(value.resolve(&field.ty)?);
    }
    let whole = found.into_iter().zip(fields).map(|(value, f)| value.or_else(|| f.default.clone()).with_context(|| format!("{of} needs field {}", f.name)));
    whole.collect()
}

impl Struct {
    pub fn build(self: &Rc<Self>, given: Vec<(Option<String>, Expr)>) -> Result<Expr> {
        Ok(Expr { ty: Ty::Struct(self.clone()), kind: Kind::Tuple(arrange(&self.name, &self.fields, given)?) })
    }
}

impl Enum {
    pub fn index(&self, name: &str) -> Result<usize> {
        self.variants.iter().position(|(v, _)| v == name).with_context(|| format!("{} has no variant {name}", self.name))
    }

    pub fn build(self: &Rc<Self>, name: &str, given: Vec<(Option<String>, Expr)>) -> Result<Expr> {
        let ty = Ty::Enum(self.clone());
        let index = self.index(name)?;
        let mut parts = ty.parts().iter().map(Ty::zero).collect::<Vec<_>>();
        parts[0].kind = Kind::Lit(index as u64);
        parts[index + 1].kind = Kind::Tuple(arrange(name, &self.variants[index].1, given)?);
        Ok(Expr { ty, kind: Kind::Tuple(parts) })
    }
}

impl Expr {
    pub fn var(slot: usize, ty: Ty) -> Self {
        Expr { ty, kind: Kind::Var(slot) }
    }

    pub fn number(n: u64) -> Self {
        Expr { ty: Ty::Word(0), kind: Kind::Lit(n) }
    }

    pub fn truth(b: bool) -> Self {
        Expr { ty: BOOL, kind: Kind::Lit(b.into()) }
    }

    pub fn bind(slot: usize, init: Self, body: Self) -> Self {
        Expr { ty: body.ty.clone(), kind: Kind::Let(slot, Box::new(init), Box::new(body)) }
    }

    pub fn assert(condition: Self, body: Self) -> Self {
        Expr { ty: body.ty.clone(), kind: Kind::Assert(Box::new(condition), Box::new(body)) }
    }

    pub fn cast(self, w: u8) -> Self {
        Expr { ty: Ty::Word(w), kind: Kind::Unary("cast".into(), Box::new(self)) }
    }

    pub fn tuple(items: Vec<Self>) -> Self {
        Expr { ty: Ty::Tuple(items.iter().map(|e| e.ty.clone()).collect()), kind: Kind::Tuple(items) }
    }

    pub fn choose(c: Self, a: Self, b: Self) -> Result<Self> {
        let ty = if a.ty.open() { b.ty.clone() } else { a.ty.clone() };
        let (a, b) = if ty.open() {
            ensure!(
                matches!((&a.ty, &b.ty), (Ty::Word(0), Ty::Word(0)) | (Ty::Variant, Ty::Variant) | (Ty::List, Ty::List)) || a.ty == b.ty,
                "the branches need a type"
            );
            (a, b)
        } else {
            (a.resolve(&ty)?, b.resolve(&ty)?)
        };
        Ok(Expr { ty, kind: Kind::If(Box::new(c), Box::new(a), Box::new(b)) })
    }

    /// The width of a word, zero if it is still open.
    pub fn word(&self) -> Result<u8> {
        if let Ty::Word(w) = self.ty { Ok(w) } else { bail!("expected a word, found {}", self.ty) }
    }

    /// What a pattern reads or tests in this slot, as the same part of `whole`.
    pub fn within(self, slot: usize, whole: &Self) -> Self {
        match self.kind {
            Kind::Var(i) if i == slot => whole.clone(),
            Kind::Field(e, i) => Expr { ty: self.ty, kind: Kind::Field(Box::new(e.within(slot, whole)), i) },
            Kind::Unary(op, e) => Expr { ty: self.ty, kind: Kind::Unary(op, Box::new(e.within(slot, whole))) },
            Kind::Binary(op, a, b) => Expr { ty: self.ty, kind: Kind::Binary(op, Box::new(a.within(slot, whole)), Box::new(b.within(slot, whole))) },
            Kind::If(c, a, b) => {
                let [c, a, b] = [c, a, b].map(|e| Box::new(e.within(slot, whole)));
                Expr { ty: self.ty, kind: Kind::If(c, a, b) }
            }
            Kind::Let(i, a, b) => Expr { ty: self.ty, kind: Kind::Let(i, Box::new(a.within(slot, whole)), Box::new(b.within(slot, whole))) },
            kind => Expr { ty: self.ty, kind },
        }
    }

    /// The same value with each choice on the outside, as far as the values of locals go. `(if c { a } else { b }).x` hides a path.
    pub fn opened(&self) -> Self {
        let kind = match &self.kind {
            Kind::Let(slot, init, body) => Kind::Let(*slot, Box::new(init.clone().lifted().opened()), Box::new(body.opened())),
            Kind::If(c, a, b) => Kind::If(c.clone(), Box::new(a.opened()), Box::new(b.opened())),
            Kind::Assert(c, body) => Kind::Assert(c.clone(), Box::new(body.opened())),
            kind => kind.clone(),
        };
        Self { ty: self.ty.clone(), kind }
    }

    fn lifted(self) -> Self {
        let ty = self.ty;
        let Kind::Field(of, i) = self.kind else { return Self { ty, kind: self.kind } };
        let field = |of: Self| Box::new(Self { ty: ty.clone(), kind: Kind::Field(Box::new(of), i) }.lifted());
        let of = of.lifted();
        let kind = match of.kind {
            Kind::If(c, a, b) => Kind::If(c, field(*a), field(*b)),
            Kind::Let(slot, init, body) => Kind::Let(slot, init, field(*body)),
            Kind::Assert(c, body) => Kind::Assert(c, field(*body)),
            kind => Kind::Field(Box::new(Self { ty: of.ty, kind }), i),
        };
        Self { ty, kind }
    }

    pub fn at(self, index: Self) -> Result<Self> {
        let ty = (**self.ty.element().with_context(|| format!("unsupported index into {}", self.ty))?).clone();
        Ok(Expr { ty, kind: Kind::Index(Box::new(self), Box::new(index.resolve(&Ty::Word(64))?)) })
    }

    pub fn len(self) -> Self {
        Expr { ty: Ty::Word(64), kind: Kind::Len(Box::new(self)) }
    }

    /// The parts of an expression.
    pub fn inner(&self) -> Vec<&Expr> {
        match &self.kind {
            Kind::Var(_) | Kind::Lit(_) => vec![],
            Kind::Unary(_, a) | Kind::Field(a, _) | Kind::Len(a) => vec![a],
            Kind::Binary(_, a, b)
            | Kind::Let(_, a, b)
            | Kind::Assert(a, b)
            | Kind::Index(a, b)
            | Kind::Fill(a, b)
            | Kind::Sized(a, b)
            | Kind::Every(_, a, b) => {
                vec![a, b]
            }
            Kind::If(a, b, c) | Kind::Put(a, b, c) => vec![a, b, c],
            Kind::Tuple(all) | Kind::List(all) => all.iter().collect(),
            Kind::Open(_, all) => all.iter().map(|(_, e)| e).collect(),
        }
    }

    /// Whether it uses this slot.
    pub fn names(&self, slot: usize) -> bool {
        matches!(self.kind, Kind::Var(s) if s == slot) || self.inner().into_iter().any(|e| e.names(slot))
    }

    /// Whether it speaks of every element of a sequence.
    pub fn every(&self) -> bool {
        matches!(self.kind, Kind::Every(..)) || self.inner().into_iter().any(Expr::every)
    }

    /// Refuse a statement about every element unless it is only assumed. The model gives it for a few elements, which would be
    /// too little where it has to be shown. `shown` says that this expression is a condition that has to hold. Otherwise its value
    /// is used in some way, and then nothing in the value may rest on such a statement.
    pub fn assumes(&self, shown: bool) -> Result<()> {
        match &self.kind {
            Kind::Every(..) => bail!("a condition on every element stands where Box can only assume it"),
            Kind::Assert(condition, body) => {
                // Whatever becomes of the value, the condition has to hold.
                condition.assumes(true)?;
                body.assumes(shown)
            }
            Kind::Let(_, init, body) => {
                init.assumes(false)?;
                body.assumes(shown)
            }
            // Where one side is true more often, so is the whole. That isn't so under `!`, in a comparison or in a test.
            Kind::Unary(op, condition) if op == "duty" && shown => condition.assumes(true),
            Kind::Binary(op, a, b) if (op == "&&" || op == "||") && shown => {
                a.assumes(true)?;
                b.assumes(true)
            }
            Kind::If(test, yes, no) if test.every() => {
                // If it fails for the few elements, it fails for all of them. So the side where it fails may ask for nothing.
                let (clause, holds, fails) = match &test.kind {
                    Kind::Unary(op, clause) if op == "!" => (&**clause, no, yes),
                    _ => (&**test, yes, no),
                };
                clause.clause()?;
                ensure!(shown && matches!(fails.kind, Kind::Lit(1)), "a condition on every element decides about more than what may be assumed");
                holds.assumes(true)
            }
            Kind::If(test, yes, no) => {
                test.assumes(false)?;
                yes.assumes(shown)?;
                no.assumes(shown)
            }
            _ => self.inner().into_iter().try_for_each(|e| e.assumes(false)),
        }
    }

    /// Refuse a statement about every element where a weaker one would not make the whole weaker.
    pub fn clause(&self) -> Result<()> {
        self.clone().each(&mut |_, of, holds| {
            ensure!(!of.every() && !holds.every(), "unsupported place of a condition on every element");
            Ok(Expr::truth(true))
        })?;
        Ok(())
    }

    /// Whether nothing in it can trap, whatever the values are.
    pub fn quiet(&self) -> bool {
        let here = match &self.kind {
            Kind::Unary(op, _) => op != "-",
            Kind::Binary(op, a, b) if matches!(op.as_str(), "+" | "-" | "*" | "/" | "%" | "<<" | ">>") => match (&a.kind, &b.kind, &self.ty) {
                (_, Kind::Lit(n), _) if matches!(op.as_str(), "/" | "%") => *n > 0,
                (_, Kind::Lit(n), Ty::Word(w)) if matches!(op.as_str(), "<<" | ">>") => *n < u64::from(*w),
                (Kind::Lit(x), Kind::Lit(y), Ty::Word(w)) => {
                    let sum = match op.as_str() {
                        "+" => x.checked_add(*y),
                        "-" => x.checked_sub(*y),
                        _ => x.checked_mul(*y),
                    };
                    sum.is_some_and(|n| n <= u64::MAX >> (64 - *w))
                }
                _ => false,
            },
            Kind::Binary(..) | Kind::Var(_) | Kind::Lit(_) | Kind::Field(..) | Kind::Len(_) | Kind::If(..) | Kind::Let(..) | Kind::Tuple(_) => true,
            _ => false,
        };
        here && self.inner().into_iter().all(Expr::quiet)
    }

    /// Replace each statement about every element. It has to stand where a weaker one makes the whole weaker.
    pub fn each(self, f: &mut dyn FnMut(usize, Expr, Expr) -> Result<Expr>) -> Result<Self> {
        if !self.every() {
            return Ok(self);
        }
        let ty = self.ty;
        let kind = match self.kind {
            Kind::Every(slot, of, holds) => return f(slot, *of, *holds),
            Kind::Binary(op, a, b) if op == "&&" || op == "||" => Kind::Binary(op, Box::new(a.each(f)?), Box::new(b.each(f)?)),
            Kind::Let(slot, init, body) if !init.every() => Kind::Let(slot, init, Box::new(body.each(f)?)),
            _ => bail!("unsupported place of a condition on every element"),
        };
        Ok(Expr { ty, kind })
    }

    /// Whether this only names a value that is there already.
    pub fn place(&self) -> bool {
        match &self.kind {
            Kind::Var(_) => true,
            Kind::Field(e, _) => e.place(),
            _ => false,
        }
    }

    pub fn part(self, index: usize) -> Result<Self> {
        let ty = self.ty.parts().get(index).cloned().with_context(|| format!("{} has no part {index}", self.ty))?;
        Ok(Expr { ty, kind: Kind::Field(Box::new(self), index) })
    }

    /// A field of a struct or a tuple.
    pub fn field(self, name: &str) -> Result<Self> {
        let index = match &self.ty {
            Ty::Struct(s) => s.fields.iter().position(|f| f.name == name),
            Ty::Tuple(_) => name.parse().ok(),
            _ => None,
        };
        let index = index.with_context(|| format!("unsupported field {name} of {}", self.ty))?;
        self.part(index)
    }

    /// The part of this value at the end of a way.
    pub fn along(self, path: &[At]) -> Result<Self> {
        path.iter().try_fold(self, |e, at| match at {
            At::Part(i) => e.part(*i),
            At::Item(i) => e.at(i.clone()),
        })
    }

    /// This place with one part of a part replaced.
    pub fn with(self, path: &[At], value: Self) -> Result<Self> {
        let Some((first, rest)) = path.split_first() else { return value.resolve(&self.ty) };
        let first = match first {
            At::Part(first) => *first,
            At::Item(i) => {
                let value = self.clone().at(i.clone())?.with(rest, value)?;
                return self.put(i.clone(), value);
            }
        };
        let ty = self.ty.clone();
        let mut value = Some(value);
        let parts = (0..ty.parts().len()).map(|i| {
            let part = self.clone().part(i)?;
            if i == first { part.with(rest, value.take().context("a field assigned twice")?) } else { Ok(part) }
        });
        Ok(Expr { kind: Kind::Tuple(parts.collect::<Result<_>>()?), ty })
    }

    pub fn put(self, index: Self, value: Self) -> Result<Self> {
        let ty = self.ty.clone();
        let t = ty.element().with_context(|| format!("unsupported write to {ty}"))?;
        let (index, value) = (index.resolve(&Ty::Word(64))?, value.resolve(t)?);
        Ok(Expr { kind: Kind::Put(Box::new(self), Box::new(index), Box::new(value)), ty })
    }

    pub fn sized(self, len: Self) -> Self {
        Expr { ty: self.ty.clone(), kind: Kind::Sized(Box::new(self), Box::new(len)) }
    }

    /// One more element at the end.
    pub fn push(self, value: Self) -> Result<Self> {
        let len = self.clone().len();
        let more = len.clone().binary("wrapping_add", Self::number(1))?;
        self.sized(more).put(len, value)
    }

    /// `[a, b]`.
    pub fn list(items: Vec<Self>) -> Result<Self> {
        let ty = items.iter().map(|e| &e.ty).find(|t| !t.open()).cloned();
        let list = Expr { ty: Ty::List, kind: Kind::List(items) };
        if let Some(ty) = ty { list.resolve(&Ty::Seq(Rc::new(ty))) } else { Ok(list) }
    }

    pub fn resolve(self, want: &Ty) -> Result<Self> {
        // Blood has checked the lengths. A list may have got its type before the array was known, and a slice takes an array.
        if let (Ty::Seq(a), Ty::Array(b, n)) | (Ty::Array(a, n), Ty::Seq(b)) = (&self.ty, want)
            && a == b
        {
            let len = Self::number(*n).resolve(&Ty::Word(64))?;
            return Ok(Expr { ty: want.clone(), kind: Kind::Sized(Box::new(self), Box::new(len)) });
        }
        if !self.ty.open() {
            ensure!(self.ty == *want, "inconsistent types, expected {want}, got {}", self.ty);
            return Ok(self);
        }
        ensure!(!want.open(), "ambiguous type, add an annotation");
        if let Some(w) = want.signed()
            && matches!(self.kind, Kind::Lit(_) | Kind::Unary(..) | Kind::Binary(..))
        {
            let value = constant(&self, w).with_context(|| format!("a number outside {want}, or one that Box can't compute"))?;
            let bits = Expr { ty: Ty::Word(w), kind: Kind::Lit(value as u64 & (u64::MAX >> (64 - w))) };
            return Ok(Expr { ty: want.clone(), kind: Kind::Tuple(vec![bits]) });
        }
        let sub = |e: Box<Expr>| e.resolve(want).map(Box::new);
        let kind = match (self.kind, want) {
            (Kind::If(c, a, b), _) => Kind::If(c, sub(a)?, sub(b)?),
            (Kind::Let(slot, v, b), _) => Kind::Let(slot, v, sub(b)?),
            (Kind::Assert(c, b), _) => Kind::Assert(c, sub(b)?),
            (Kind::Lit(x), Ty::Word(w)) if *w > 1 => {
                ensure!(x <= u64::MAX >> (64 - w), "literal is outside u{w}");
                Kind::Lit(x)
            }
            (Kind::Binary(op, a, b), Ty::Word(w)) if *w > 1 => {
                // Only a shift can have a count with a type of its own.
                let b = if b.ty.open() { sub(b)? } else { b };
                ensure!(b.word()? <= *w, "unsupported shift count type");
                Kind::Binary(op, sub(a)?, b)
            }
            (Kind::Tuple(items), Ty::Tuple(ts)) if items.len() == ts.len() => {
                Kind::Tuple(items.into_iter().zip(ts).map(|(e, t)| e.resolve(t)).collect::<Result<_>>()?)
            }
            (Kind::Open(name, given), Ty::Enum(e)) => return e.build(&name, given),
            (Kind::Fill(n, x), Ty::Seq(t)) => Kind::Fill(n, Box::new(x.resolve(t)?)),
            (Kind::Fill(n, x), Ty::Array(t, len)) => {
                ensure!(matches!(n.kind, Kind::Lit(n) if n == *len), "an array of another length");
                Kind::Fill(n, Box::new(x.resolve(t)?))
            }
            (Kind::List(items), Ty::Array(t, len)) => {
                ensure!(items.len() as u64 == *len, "an array of another length");
                let items = items.into_iter().map(|e| e.resolve(t)).collect::<Result<_>>()?;
                return Expr { ty: Ty::List, kind: Kind::List(items) }.resolve(&Ty::Seq(t.clone()))?.resolve(want);
            }
            (Kind::List(items), Ty::Seq(t)) => {
                let len = Self::number(items.len() as u64).resolve(&Ty::Word(64))?;
                let none = Expr { ty: want.clone(), kind: Kind::Fill(Box::new(len), Box::new(t.zero())) };
                return items.into_iter().enumerate().try_fold(none, |all, (i, item)| all.put(Self::number(i as u64), item));
            }
            _ => bail!("expected {want}, found {}", self.ty),
        };
        Ok(Expr { ty: want.clone(), kind })
    }

    pub fn binary(self, op: &str, rhs: Self) -> Result<Self> {
        let make = |w, op: &str, a, b| Expr { ty: Ty::Word(w), kind: Kind::Binary(op.into(), Box::new(a), Box::new(b)) };
        let words = matches!((&self.ty, &rhs.ty), (Ty::Word(_), Ty::Word(_)));
        if matches!(op, "==" | "!=") && !words {
            let ty = if self.ty.open() { rhs.ty.clone() } else { self.ty.clone() };
            ensure!(!ty.open() && ty.comparable(), "{ty} has no {op} that Box can read");
            return Ok(make(1, op, self.resolve(&ty)?, rhs.resolve(&ty)?));
        }
        let (left, right) = (self.word()?, rhs.word()?);
        if matches!(op, "<<" | ">>") {
            // Blood can widen a smaller unsigned count. Never infer the
            // shifted word's width from the count or truncate a count.
            ensure!(left != 1 && right != 1, "a shift needs a word and a count");
            if left == 0 {
                return Ok(make(0, op, self, rhs));
            }
            let rhs = if right == 0 { rhs.resolve(&self.ty)? } else { rhs };
            ensure!(rhs.word()? <= left, "unsupported shift count type");
            return Ok(make(left, op, self, rhs));
        }
        let w = left.max(right);
        if matches!(op, "&&" | "||") {
            ensure!(w == 1, "logical operands must be Boolean");
        } else if !matches!(op, "==" | "!=") {
            ensure!(w != 1, "{op} requires an unsigned word");
        }
        let ty = Ty::Word(w);
        if matches!(prec(op), 4 | 5) {
            // A comparison fills the narrower word with zeros.
            let wide = |e: Self, own: u8| if own > 1 && own < w { e.cast(w) } else { e };
            return Ok(make(1, op, wide(self, left).resolve(&ty)?, wide(rhs, right).resolve(&ty)?));
        }
        if matches!(op, "/" | "%") {
            // Neither can trap for a power of two. Other divisors have no model yet.
            let Kind::Lit(n) = rhs.kind else { bail!("{op} needs a power of two as its divisor") };
            ensure!(n.is_power_of_two(), "{op} needs a power of two as its divisor");
            if w > 1 {
                // The divisor itself has to fit the word.
                Self::number(n).resolve(&ty)?;
                ensure!(right == 0 || right == w, "inconsistent widths at {op}");
            }
            let a = if w == 0 { self } else { self.resolve(&ty)? };
            return if op == "/" { a.binary(">>", Self::number(n.trailing_zeros().into())) } else { a.binary("&", Self::number(n - 1)) };
        }
        if w == 0 {
            return Ok(make(0, op, self, rhs));
        }
        let (a, b) = (self.resolve(&ty)?, rhs.resolve(&ty)?);
        Ok(make(w, op, a, b))
    }
}

/// The value of an expression, or nothing if it traps. Box evaluates constants with it.
pub fn run(e: &Expr, env: &mut Vec<(usize, u64)>) -> Option<u64> {
    let Ty::Word(width @ 1..) = e.ty else { return None };
    let mask = u64::MAX >> (64 - width);
    Some(match &e.kind {
        Kind::Lit(x) => *x,
        Kind::Var(i) => env.iter().rev().find(|(slot, _)| slot == i)?.1,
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
        Kind::Let(slot, init, body) => {
            let init = run(init, env)?;
            env.push((*slot, init));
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
                "<<" if y < u64::from(width) => (x << y) & mask,
                ">>" if y < u64::from(width) => x >> y,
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
        _ => return None,
    })
}
